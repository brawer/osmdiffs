//! Turns `edits.parquet` (produced by `crate::pipeline::edits`) into
//! the GeoJSON Lines layers of `edits.pmtiles`, for reviewing the
//! suggested edits on a map. See `docs/outputs/EDITS_TILES.md` and
//! the plan in `docs/notes/2026-11-28-edits-map.md`.
//!
//! Built in two passes with different zoom ranges, joined into one
//! layer called `edits`:
//!
//! - the coarse **overview** (z0 to `DETAIL_MIN_ZOOM - 1`): one point
//!   per edit, with only `icon`, `class`, `action` and `importance`.
//!   `icon` and `class` come from the id-tagging-schema preset that
//!   best matches the element's tags after the edit; see
//!   `pipeline::id_presets`.
//!   No `id`, since a unique value per feature defeats the vector
//!   tile's value dedup and thins the coarse zooms to a fraction.
//! - the **detail** (`DETAIL_MIN_ZOOM` to `DETAIL_MAX_ZOOM`): one point
//!   per edit with what the map draws before anyone clicks, plus `id`
//!   and `detail_offset` and `detail_length`, where the block with the
//!   edit is in `details.zip` (see `pipeline::details`), so that a
//!   click needs one range request for everything the panel shows;
//!   and a line from the AllThePlaces position to the point
//!   (`part: "link"`) where the two are at least
//!   `MIN_CONNECTOR_LENGTH_METERS` apart. Every byte in a tile is paid
//!   for by every pan of the map, so the tags, changes, sources and
//!   warnings are only in `details.zip`; see
//!   `docs/notes/2026-12-23-feature-details.md`.
//!
//! - the **edit count cells** (`edit_count_cells`, z0 to `DETAIL_MIN_ZOOM - 1`):
//!   for each cell of a grid [`EDIT_COUNT_CELL_ZOOM_OFFSET`] zooms finer than
//!   the tile, one point at the centroid of the edits in the cell, with
//!   how many there are of each `class`. Built in its own tippecanoe
//!   pass that never drops anything, so that a map can count the edits
//!   in view at zooms where the overview is thinned out.
//!
//! Every edit yields exactly one point per pass, so a sequential scan,
//! parallel per batch, is enough.

use super::details::{BlockRef, DetailBlocks, Details};
use super::id_presets::{Geometry, Presets};
use super::tiles::{
    DETAIL_MIN_ZOOM, FILTER_IMPORTANCE_ATTR, MIN_CONNECTOR_LENGTH_METERS, filter_importance,
    geometry_to_geojson_line, round_importance, tile_of,
};
use crate::utils::parquet::get_tags;
use crate::{TileLayer, make_progress_bar};
use anyhow::{Context, Result};
use arrow::array::{
    Array, BinaryArray, Float32Array, ListArray, RecordBatch, StringArray, StructArray, UInt64Array,
};
use geo::{Centroid, Distance, Haversine, InteriorPoint};
use geo_traits::to_geo::ToGeoGeometry;
use indicatif::MultiProgress;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use rayon::prelude::*;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs::{File, rename};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;
use wkb::reader::read_wkb;

/// The one layer of `edits.pmtiles`. Both passes name it, so that
/// `tile-join` merges them into one layer over all zooms.
const EDITS_LAYER_NAME: &str = "edits";

/// The tippecanoe layer name of [`EditsLayers::cells`].
pub(super) const EDIT_COUNT_CELLS_LAYER_NAME: &str = "edit_count_cells";

/// Highest zoom level of the `edit_count_cells` layer: the last zoom of the
/// overview. From `DETAIL_MIN_ZOOM` on, the tiles hold every edit, so a
/// map can count the edits themselves.
pub(crate) const EDIT_COUNT_CELLS_MAX_ZOOM: u8 = DETAIL_MIN_ZOOM - 1;

/// At zoom `z`, the `edit_count_cells` layer has one point in each tile of
/// zoom `z + EDIT_COUNT_CELL_ZOOM_OFFSET` that holds any edit, so at most 256
/// in a tile: on a 512-pixel tile, a cell is 32 pixels wide.
const EDIT_COUNT_CELL_ZOOM_OFFSET: u8 = 4;

/// The property of an `edit_count_cells` feature that holds the one zoom
/// level at which it is shown; see `tiles::Thinning::Never`.
pub(crate) const EDIT_COUNT_CELL_ZOOM_ATTR: &str = "z";

/// The property of an `edit_count_cells` feature that counts the edits
/// without a `class`.
const OTHER_CLASS: &str = "other";

/// The GeoJSON Lines layers [`extract_edits_layers`] writes.
pub struct EditsLayers {
    /// Fed to the overview pass, z0 to `DETAIL_MIN_ZOOM - 1`.
    pub overview: TileLayer,
    /// Fed to the detail pass, `DETAIL_MIN_ZOOM` to `DETAIL_MAX_ZOOM`.
    pub detail: TileLayer,
    /// Fed to its own pass, z0 to [`EDIT_COUNT_CELLS_MAX_ZOOM`], that never
    /// drops anything: per grid cell, one point with the number of
    /// edits of each class; see [`EditCountCells`].
    pub cells: TileLayer,
}

/// The `edit_count_cells` layer, accumulated edit by edit at the finest grid,
/// and summed up into the coarser ones when written.
#[derive(Default)]
pub(super) struct EditCountCells {
    /// By the x and y of the cell at the finest grid, the cells of
    /// [`EDIT_COUNT_CELLS_MAX_ZOOM`].
    cells: HashMap<(u32, u32), EditCountCell>,
}

#[derive(Debug, Default)]
struct EditCountCell {
    /// Edits by `class`, with [`OTHER_CLASS`] for those without one.
    counts: BTreeMap<String, u64>,
    n: u64,
    sum_lon: f64,
    sum_lat: f64,
}

impl EditCountCell {
    fn merge(&mut self, other: &EditCountCell) {
        for (class, count) in &other.counts {
            *self.counts.entry(class.clone()).or_default() += count;
        }
        self.n += other.n;
        self.sum_lon += other.sum_lon;
        self.sum_lat += other.sum_lat;
    }
}

impl EditCountCells {
    /// Whether no edit has been added.
    pub(super) fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Adds an edit of `class` (empty for none) at `point`.
    pub(super) fn add(&mut self, class: &str, point: geo::Point<f64>) {
        let finest = EDIT_COUNT_CELLS_MAX_ZOOM + EDIT_COUNT_CELL_ZOOM_OFFSET;
        let cell = self
            .cells
            .entry(tile_of(point.x(), point.y(), finest))
            .or_default();
        let class = if class.is_empty() { OTHER_CLASS } else { class };
        match cell.counts.get_mut(class) {
            Some(count) => *count += 1,
            None => {
                cell.counts.insert(class.to_string(), 1);
            }
        }
        cell.n += 1;
        cell.sum_lon += point.x();
        cell.sum_lat += point.y();
    }

    /// Writes one GeoJSON Lines feature per cell and zoom, sorted by
    /// zoom and cell, so that the output is reproducible: at the
    /// centroid of its edits, with a count for each class that has
    /// any, and its zoom as [`EDIT_COUNT_CELL_ZOOM_ATTR`], so that tippecanoe
    /// shows it at that zoom only. Returns how many it wrote.
    pub(super) fn write(&self, out: &mut dyn Write) -> Result<u64> {
        let mut written = 0;
        for zoom in 0..=EDIT_COUNT_CELLS_MAX_ZOOM {
            let shift = EDIT_COUNT_CELLS_MAX_ZOOM - zoom;
            let mut cells: BTreeMap<(u32, u32), EditCountCell> = BTreeMap::new();
            for (&(x, y), cell) in &self.cells {
                cells
                    .entry((x >> shift, y >> shift))
                    .or_default()
                    .merge(cell);
            }
            for cell in cells.values() {
                let round = |v: f64| (v * 1e7).round() / 1e7;
                let n = cell.n as f64;
                let point = geo::Geometry::Point(geo::point!(
                    x: round(cell.sum_lon / n),
                    y: round(cell.sum_lat / n)
                ));
                let mut properties = Map::new();
                for (class, count) in &cell.counts {
                    properties.insert(class.clone(), Value::from(*count));
                }
                properties.insert(EDIT_COUNT_CELL_ZOOM_ATTR.to_string(), Value::from(zoom));
                out.write_all(geometry_to_geojson_line(&point, properties)?.as_bytes())?;
                written += 1;
            }
        }
        Ok(written)
    }
}

/// One decoded row of `edits.parquet`, with what the tiles and
/// `edits-by-key.zip` (see `pipeline::edits_by_key`) need.
#[derive(Debug)]
pub(super) struct EditTileRow {
    pub(super) id: String,
    pub(super) action: String,
    /// The Maki or Temaki icon of the place after the edit; see
    /// `pipeline::id_presets`. Empty if no preset with one matches.
    pub(super) icon: String,
    /// The broad kind of place after the edit, such as `food` or
    /// `infrastructure`, for coloring it; see `id_presets::Class`.
    /// Empty if no preset matches.
    pub(super) class: &'static str,
    pub(super) importance: f32,
    pub(super) sources: Vec<EditSource>,
    /// The Wikidata IDs in `brand:wikidata`, `operator:wikidata` or
    /// `network:wikidata` before or after the edit, sorted and without
    /// duplicates; see [`wikidata_ids`].
    pub(super) wikidata: Vec<String>,
    /// Where the edit is drawn: the node, or a point on the surface of
    /// the way or relation, rounded to 1e-7 degrees.
    pub(super) point: geo::Point<f64>,
    /// The centroid of `atp_geometry`, if any.
    atp_point: Option<geo::Point<f64>>,
    /// Where the block with this edit is in `details.zip`; set by
    /// [`Self::locate_detail`].
    pub(super) detail: Option<BlockRef>,
}

/// Of a source of an edit, what the tiles and `edits-by-key.zip` need.
#[derive(Debug)]
pub(super) struct EditSource {
    /// The source's row in `conflated.parquet`; `None` in files from
    /// before the edits linked their sources.
    pub(super) fid: Option<u64>,
    pub(super) spider: String,
}

impl EditTileRow {
    /// Sets [`Self::detail`] to the block of the edit in `blocks`: the
    /// block of its first source. Left unset for an edit whose sources
    /// have no `fid`, as in files from before the edits linked them.
    pub(super) fn locate_detail(&mut self, blocks: &DetailBlocks) {
        let fids: Vec<u64> = self.sources.iter().filter_map(|s| s.fid).collect();
        self.detail = blocks.of_edit(&fids);
    }

    /// The overview feature: the point with only `icon`, `class`,
    /// `action` and `importance`, and the finer importance that
    /// `tiles::render_tiles` chooses the edits of the coarse zooms by,
    /// and leaves out of the tiles.
    fn to_overview_geojson_line(&self) -> Result<String> {
        let mut properties = Map::new();
        properties.insert("icon".to_string(), Value::String(self.icon.clone()));
        properties.insert("class".to_string(), Value::String(self.class.to_string()));
        properties.insert("action".to_string(), Value::String(self.action.clone()));
        properties.insert(
            "importance".to_string(),
            Value::from(round_importance(self.importance)),
        );
        properties.insert(
            FILTER_IMPORTANCE_ATTR.to_string(),
            Value::from(filter_importance(self.importance)),
        );
        geometry_to_geojson_line(&geo::Geometry::Point(self.point), properties)
    }

    /// The detail features: the point with `id`, `action`, `icon`,
    /// `class`, `importance` and where its block of `details.zip` is,
    /// and a `part: "link"` line from the AllThePlaces position, if
    /// that is at least `MIN_CONNECTOR_LENGTH_METERS` away.
    fn to_detail_geojson_lines(&self) -> Result<Vec<String>> {
        let mut properties = Map::new();
        properties.insert("id".to_string(), Value::String(self.id.clone()));
        properties.insert("action".to_string(), Value::String(self.action.clone()));
        properties.insert("icon".to_string(), Value::String(self.icon.clone()));
        properties.insert("class".to_string(), Value::String(self.class.to_string()));
        properties.insert(
            "importance".to_string(),
            Value::from(round_importance(self.importance)),
        );
        if let Some(detail) = &self.detail {
            detail.insert_into(&mut properties);
        }
        let mut lines = vec![geometry_to_geojson_line(
            &geo::Geometry::Point(self.point),
            properties,
        )?];

        if let Some(atp_point) = self.atp_point
            && Haversine.distance(atp_point, self.point) >= MIN_CONNECTOR_LENGTH_METERS
        {
            let link = geo::Geometry::LineString(geo::LineString::new(vec![
                atp_point.into(),
                self.point.into(),
            ]));
            let mut link_properties = Map::new();
            link_properties.insert("id".to_string(), Value::String(self.id.clone()));
            link_properties.insert("action".to_string(), Value::String(self.action.clone()));
            link_properties.insert("part".to_string(), Value::String("link".to_string()));
            lines.push(geometry_to_geojson_line(&link, link_properties)?);
        }
        Ok(lines)
    }
}

/// Scans `edits.parquet` once and writes the overview and detail
/// layers of `edits.pmtiles`, with icons from the id-tagging-schema
/// presets in `presets`, and the detail points pointing to their block
/// in `details.zip`; see [`EditsLayers`].
pub fn extract_edits_layers(
    edits: &Path,
    details: &Details,
    presets: &Path,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<EditsLayers> {
    let layers = EditsLayers {
        overview: TileLayer {
            name: String::from(EDITS_LAYER_NAME),
            path: workdir.join("edits.jsonl"),
        },
        detail: TileLayer {
            name: String::from(EDITS_LAYER_NAME),
            path: workdir.join("edits-detail.jsonl"),
        },
        cells: TileLayer {
            name: String::from(EDIT_COUNT_CELLS_LAYER_NAME),
            path: workdir.join("edit-count-cells.jsonl"),
        },
    };
    if super::is_current(
        &[
            &layers.overview.path,
            &layers.detail.path,
            &layers.cells.path,
        ],
        &[edits, &details.path, presets],
    )? {
        return Ok(layers);
    }
    let presets = Presets::open(presets)?;

    let start = Instant::now();
    let file = File::open(edits).with_context(|| format!("could not open {edits:?}"))?;
    let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
    let num_rows = builder.metadata().file_metadata().num_rows() as u64;
    let progress_bar = make_progress_bar(progress, "edits-tiles", num_rows, "edits");

    // Written to `.tmp` siblings and renamed once the scan succeeds, so
    // that a crash can't leave a half-written layer that the check
    // above would trust.
    let tmp = |layer: &TileLayer| {
        let mut path = PathBuf::from(&layer.path);
        path.add_extension("tmp");
        path
    };
    let (overview_tmp, detail_tmp) = (tmp(&layers.overview), tmp(&layers.detail));
    let cells_tmp = tmp(&layers.cells);
    let mut overview_w = BufWriter::with_capacity(32768, File::create(&overview_tmp)?);
    let mut detail_w = BufWriter::with_capacity(32768, File::create(&detail_tmp)?);
    let mut cells = EditCountCells::default();

    let (mut num_edits, mut num_links, mut num_without_icon) = (0u64, 0u64, 0u64);
    for batch in builder.build()? {
        let batch = batch?;
        type Lines = (bool, &'static str, geo::Point<f64>, String, Vec<String>);
        let lines: Vec<Lines> = (0..batch.num_rows())
            .into_par_iter()
            .map(|row| {
                let mut edit = read_edit(&batch, row, &presets)
                    .with_context(|| format!("could not read edit in row {row} of batch"))?;
                edit.locate_detail(&details.blocks);
                Ok((
                    edit.icon.is_empty(),
                    edit.class,
                    edit.point,
                    edit.to_overview_geojson_line()?,
                    edit.to_detail_geojson_lines()?,
                ))
            })
            .collect::<Result<_>>()?;
        for (without_icon, class, point, overview, detail) in lines {
            num_without_icon += u64::from(without_icon);
            cells.add(class, point);
            overview_w.write_all(overview.as_bytes())?;
            num_links += detail.len() as u64 - 1;
            for line in detail {
                detail_w.write_all(line.as_bytes())?;
            }
            num_edits += 1;
        }
        progress_bar.inc(batch.num_rows() as u64);
    }
    overview_w.flush()?;
    detail_w.flush()?;
    drop((overview_w, detail_w));
    let mut cells_w = BufWriter::with_capacity(32768, File::create(&cells_tmp)?);
    let num_cells = cells.write(&mut cells_w)?;
    cells_w.flush()?;
    drop(cells_w);
    rename(&overview_tmp, &layers.overview.path)?;
    rename(&detail_tmp, &layers.detail.path)?;
    rename(&cells_tmp, &layers.cells.path)?;

    progress_bar.finish_with_message(format!(
        "{num_edits} edits, {num_links} links, {num_without_icon} without icon, {num_cells} cells"
    ));
    log::info!(
        elapsed_seconds = start.elapsed().as_secs_f64(),
        edits = num_edits,
        links = num_links,
        without_icon = num_without_icon,
        cells = num_cells;
        "extract_edits_layers: done"
    );
    Ok(layers)
}

/// Decodes `row` of a batch of `edits.parquet`.
pub(super) fn read_edit(batch: &RecordBatch, row: usize, presets: &Presets) -> Result<EditTileRow> {
    let osm_struct = column::<StructArray>(batch, "osm")?;
    let (geometry_kind, osm_tags) = if osm_struct.is_null(row) {
        (Geometry::Point, Vec::new())
    } else {
        let osm_type = field::<StringArray>(osm_struct, "type")?.value(row);
        (
            Geometry::of_osm_type(osm_type),
            get_tags(osm_struct, "tags", row)?,
        )
    };
    let changes = read_changes(column::<ListArray>(batch, "changes")?, row)?;
    let after = tags_after(osm_tags.clone(), &changes);
    let place = presets.place(&after, geometry_kind);
    let (icon, class) = (place.icon.to_string(), place.class.as_str());
    let wikidata = wikidata_ids(&osm_tags, &after);

    let geometry = read_wkb(column::<BinaryArray>(batch, "geometry")?.value(row))
        .context("could not decode geometry")?
        .to_geometry();
    let point = match geometry {
        geo::Geometry::Point(point) => point,
        other => other
            .interior_point()
            .context("geometry has no interior point")?,
    };
    let atp_geometry = column::<BinaryArray>(batch, "atp_geometry")?;
    let atp_point = if atp_geometry.is_null(row) {
        None
    } else {
        read_wkb(atp_geometry.value(row))
            .context("could not decode atp_geometry")?
            .to_geometry()
            .centroid()
    };

    Ok(EditTileRow {
        id: column::<StringArray>(batch, "id")?.value(row).to_string(),
        action: column::<StringArray>(batch, "action")?
            .value(row)
            .to_string(),
        icon,
        class,
        importance: column::<Float32Array>(batch, "importance")?.value(row),
        sources: read_sources(column::<ListArray>(batch, "sources")?, row)?,
        wikidata,
        point: round_point(point),
        atp_point: atp_point.map(round_point),
        detail: None,
    })
}

/// The tags of an element after the edit: `tags` with each of
/// `changes` (as [`read_changes`] gives them) applied.
fn tags_after(
    mut tags: Vec<(String, String)>,
    changes: &[(String, Option<String>)],
) -> Vec<(String, String)> {
    for (key, new) in changes {
        tags.retain(|(k, _)| k != key);
        if let Some(new) = new {
            tags.push((key.clone(), new.clone()));
        }
    }
    tags
}

/// The tag keys whose Wikidata IDs make an edit part of a key in
/// `edits-by-key.zip`.
const WIKIDATA_KEYS: [&str; 3] = ["brand:wikidata", "operator:wikidata", "network:wikidata"];

/// The Wikidata IDs in [`WIKIDATA_KEYS`] of `before` or `after`, sorted
/// and without duplicates. A list like `Q1;Q2` counts for each ID, and
/// values that aren't Q-IDs are left out.
pub(super) fn wikidata_ids(before: &[(String, String)], after: &[(String, String)]) -> Vec<String> {
    let mut ids: Vec<String> = before
        .iter()
        .chain(after)
        .filter(|(key, _)| WIKIDATA_KEYS.contains(&key.as_str()))
        .flat_map(|(_, value)| value.split(';'))
        .map(str::trim)
        .filter(|id| is_qid(id))
        .map(str::to_string)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Whether `s` is a Wikidata item ID, such as `Q42`.
fn is_qid(s: &str) -> bool {
    s.strip_prefix('Q').is_some_and(|digits| {
        !digits.is_empty() && !digits.starts_with('0') && digits.bytes().all(|b| b.is_ascii_digit())
    })
}

/// The `changes` of `row`, each as its `key` and `new`, which is `None`
/// for a tag that the edit removes.
fn read_changes(changes: &ListArray, row: usize) -> Result<Vec<(String, Option<String>)>> {
    let values = changes.value(row);
    let changes = downcast::<StructArray>(values.as_ref(), "changes")?;
    let key = field::<StringArray>(changes, "key")?;
    let new = field::<StringArray>(changes, "new")?;
    Ok((0..changes.len())
        .map(|i| (key.value(i).to_string(), optional_string(new, i)))
        .collect())
}

/// The `sources` of `row`, with their `spider` and `fid`.
fn read_sources(sources: &ListArray, row: usize) -> Result<Vec<EditSource>> {
    let values = sources.value(row);
    let sources = downcast::<StructArray>(values.as_ref(), "sources")?;
    let spider = field::<StringArray>(sources, "spider")?;
    // Not in files from before the edits linked their sources.
    let fid = optional_field::<UInt64Array>(sources, "fid")?;
    Ok((0..sources.len())
        .map(|i| EditSource {
            fid: fid.map(|fid| fid.value(i)),
            spider: spider.value(i).to_string(),
        })
        .collect())
}

/// Rounds to 1e-7 degrees, about 1 cm.
fn round_point(p: geo::Point<f64>) -> geo::Point<f64> {
    let round = |v: f64| (v * 1e7).round() / 1e7;
    geo::point!(x: round(p.x()), y: round(p.y()))
}

fn optional_string(array: &StringArray, i: usize) -> Option<String> {
    (!array.is_null(i)).then(|| array.value(i).to_string())
}

fn downcast<'a, T: 'static>(array: &'a dyn Array, name: &str) -> Result<&'a T> {
    array
        .as_any()
        .downcast_ref::<T>()
        .with_context(|| format!("column '{name}' has an unexpected type"))
}

fn column<'a, T: 'static>(batch: &'a RecordBatch, name: &str) -> Result<&'a T> {
    let array = batch
        .column_by_name(name)
        .with_context(|| format!("no column '{name}'"))?;
    downcast(array.as_ref(), name)
}

/// Rounds a shift in degrees of longitude to 1e-7 degrees, about 1 cm,
/// so that the tiles hold no float32 noise.
pub(super) fn round_shift(shift: f32) -> f64 {
    (f64::from(shift) * 1e7).round() / 1e7
}

/// The field `name` of `src`, or `None` if it has none.
fn optional_field<'a, T: 'static>(src: &'a StructArray, name: &str) -> Result<Option<&'a T>> {
    src.column_by_name(name)
        .map(|array| downcast(array.as_ref(), name))
        .transpose()
}

fn field<'a, T: 'static>(src: &'a StructArray, name: &str) -> Result<&'a T> {
    let array = src
        .column_by_name(name)
        .with_context(|| format!("no field '{name}'"))?;
    downcast(array.as_ref(), name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> EditTileRow {
        EditTileRow {
            id: "m-abc".to_string(),
            action: "modify".to_string(),
            icon: String::new(),
            class: "food",
            importance: 0.98765,
            sources: vec![EditSource {
                fid: None,
                spider: "denner_ch".to_string(),
            }],
            wikidata: Vec::new(),
            point: geo::point!(x: 8.5, y: 47.4),
            atp_point: Some(geo::point!(x: 8.5, y: 47.4001)),
            detail: None,
        }
    }

    fn parse(line: &str) -> Value {
        serde_json::from_str(line).expect("valid GeoJSON")
    }

    #[test]
    fn overview_is_minimal() -> Result<()> {
        let feature = parse(&sample().to_overview_geojson_line()?);
        assert_eq!(
            feature["properties"],
            serde_json::json!({
                "icon": "", "class": "food", "action": "modify", "importance": 1.0,
                "filter_importance": 0.99
            })
        );
        assert_eq!(feature["geometry"]["type"], "Point");
        Ok(())
    }

    #[test]
    fn detail_points_to_block_of_first_source() -> Result<()> {
        let blocks = DetailBlocks::of(&[
            (
                0,
                BlockRef {
                    offset: 50,
                    length: 700,
                },
            ),
            (
                32,
                BlockRef {
                    offset: 750,
                    length: 900,
                },
            ),
            (
                64,
                BlockRef {
                    offset: 1650,
                    length: 800,
                },
            ),
        ]);
        let source = |fid: u64, spider: &str| EditSource {
            fid: Some(fid),
            spider: spider.to_string(),
        };
        let mut edit = sample();
        edit.sources = vec![source(70, "a"), source(40, "b")];
        edit.locate_detail(&blocks);
        let lines = edit.to_detail_geojson_lines()?;
        let point = &parse(&lines[0])["properties"];
        assert_eq!(point["detail_offset"], 750, "{point}");
        assert_eq!(point["detail_length"], 900, "{point}");
        // Only on the point, not on the link.
        let link = &parse(&lines[1])["properties"];
        assert!(link.get("detail_offset").is_none(), "{link}");
        // Not in the overview, which has no per-feature values.
        let overview = &parse(&edit.to_overview_geojson_line()?)["properties"];
        assert!(overview.get("detail_offset").is_none(), "{overview}");

        // Sources without `fid`, as in older files: no block.
        let mut edit = sample();
        edit.locate_detail(&blocks);
        let point = &parse(&edit.to_detail_geojson_lines()?[0])["properties"];
        assert!(point.get("detail_offset").is_none(), "{point}");
        assert!(point.get("detail_length").is_none(), "{point}");
        Ok(())
    }

    #[test]
    fn detail_has_only_what_the_map_draws() -> Result<()> {
        let mut edit = sample();
        edit.detail = Some(BlockRef {
            offset: 50,
            length: 700,
        });
        let lines = edit.to_detail_geojson_lines()?;
        assert_eq!(lines.len(), 2);
        let point = parse(&lines[0]);
        assert_eq!(point["geometry"]["type"], "Point");
        // What a click shows is in `details.zip`.
        assert_eq!(
            point["properties"],
            serde_json::json!({
                "id": "m-abc", "action": "modify", "icon": "", "class": "food",
                "importance": 1.0, "detail_offset": 50, "detail_length": 700
            })
        );

        let link = parse(&lines[1]);
        assert_eq!(link["geometry"]["type"], "LineString");
        assert_eq!(
            link["properties"],
            serde_json::json!({"id": "m-abc", "action": "modify", "part": "link"})
        );
        Ok(())
    }

    #[test]
    fn no_link_for_a_point_at_the_same_spot() -> Result<()> {
        let mut edit = sample();
        edit.action = "create".to_string();
        edit.atp_point = Some(edit.point);
        assert_eq!(edit.to_detail_geojson_lines()?.len(), 1);
        Ok(())
    }

    #[test]
    fn edit_count_cells_count_classes_per_cell_and_zoom() -> Result<()> {
        let mut cells = EditCountCells::default();
        // Two edits in Zürich, one in Geneva, and one without a class.
        cells.add("food", geo::point!(x: 8.54, y: 47.37));
        cells.add("food", geo::point!(x: 8.56, y: 47.39));
        cells.add("shopping", geo::point!(x: 6.14, y: 46.20));
        cells.add("", geo::point!(x: 8.54, y: 47.37));
        let mut out = Vec::new();
        let written = cells.write(&mut out)?;
        let features: Vec<Value> = String::from_utf8(out)?.lines().map(parse).collect();
        assert_eq!(written, features.len() as u64);
        let at = |zoom: u8| -> Vec<&Value> {
            features
                .iter()
                .filter(|f| f["properties"][EDIT_COUNT_CELL_ZOOM_ATTR] == zoom)
                .collect()
        };

        // At z0 the cells are z4 tiles, so all of Switzerland is one.
        let z0 = at(0);
        assert_eq!(z0.len(), 1);
        assert_eq!(
            z0[0]["properties"],
            serde_json::json!({"food": 2, "shopping": 1, "other": 1, "z": 0})
        );
        // The centroid of the edits, not the middle of the cell.
        assert_eq!(
            z0[0]["geometry"]["coordinates"],
            Value::from(vec![7.945, 47.0825])
        );

        // At the last zoom, Zürich and Geneva are separate cells, and
        // only the classes that a cell has are in it.
        let last = at(EDIT_COUNT_CELLS_MAX_ZOOM);
        assert_eq!(last.len(), 3, "{last:?}");
        let geneva: Vec<_> = last
            .iter()
            .filter(|f| f["properties"].get("shopping").is_some())
            .collect();
        assert_eq!(
            geneva[0]["properties"],
            serde_json::json!({"shopping": 1, "z": EDIT_COUNT_CELLS_MAX_ZOOM})
        );

        // Every zoom counts every edit.
        for zoom in 0..=EDIT_COUNT_CELLS_MAX_ZOOM {
            let total: u64 = at(zoom)
                .iter()
                .flat_map(|f| f["properties"].as_object().expect("object").iter())
                .filter(|(k, _)| k.as_str() != EDIT_COUNT_CELL_ZOOM_ATTR)
                .map(|(_, v)| v.as_u64().expect("count"))
                .sum();
            assert_eq!(total, 4, "zoom {zoom}");
        }
        // Sorted by zoom.
        assert_eq!(features[0]["properties"][EDIT_COUNT_CELL_ZOOM_ATTR], 0);
        Ok(())
    }

    #[test]
    fn test_tags_after() {
        let tags = vec![
            ("shop".to_string(), "kiosk".to_string()),
            ("fax".to_string(), "+41 1".to_string()),
        ];
        let changes = [
            ("fax".to_string(), None),
            ("shop".to_string(), Some("convenience".to_string())),
            ("name".to_string(), Some("Avec".to_string())),
        ];
        assert_eq!(
            tags_after(tags, &changes),
            [
                ("shop".to_string(), "convenience".to_string()),
                ("name".to_string(), "Avec".to_string()),
            ]
        );
    }

    #[test]
    fn test_wikidata_ids() {
        let tag = |k: &str, v: &str| (k.to_string(), v.to_string());
        let before = [
            tag("brand:wikidata", "Q2;Q1"),
            tag("operator:wikidata", " Q7 "),
            tag("subject:wikidata", "Q9"),
        ];
        let after = [
            tag("brand:wikidata", "Q1"),
            tag("network:wikidata", "Q3;Q03;X;Q"),
        ];
        assert_eq!(wikidata_ids(&before, &after), ["Q1", "Q2", "Q3", "Q7"]);
        assert!(wikidata_ids(&[], &[]).is_empty());
    }

    /// A `sources` column of one row with two sources; `with_fid` adds
    /// the column that older files lack.
    fn sources_column(with_fid: bool) -> ListArray {
        use arrow::buffer::OffsetBuffer;
        use arrow_schema::{DataType, Field};
        use std::sync::Arc;
        let mut fields = vec![Field::new("spider", DataType::Utf8, false)];
        let mut columns: Vec<Arc<dyn Array>> = vec![Arc::new(StringArray::from(vec![
            "mcdonalds",
            "burger_king",
        ]))];
        if with_fid {
            fields.push(Field::new("fid", DataType::UInt64, false));
            columns.push(Arc::new(UInt64Array::from(vec![7, 9])));
        }
        let values = StructArray::new(fields.clone().into(), columns, None);
        ListArray::new(
            Arc::new(Field::new("item", DataType::Struct(fields.into()), false)),
            OffsetBuffer::from_lengths([2]),
            Arc::new(values),
            None,
        )
    }

    #[test]
    fn sources_have_spider_and_fid() -> Result<()> {
        let sources = read_sources(&sources_column(true), 0)?;
        assert_eq!(sources[0].spider, "mcdonalds");
        assert_eq!(sources[0].fid, Some(7));
        assert_eq!(sources[1].spider, "burger_king");
        assert_eq!(sources[1].fid, Some(9));
        Ok(())
    }

    #[test]
    fn sources_of_older_files_have_no_fid() -> Result<()> {
        let sources = read_sources(&sources_column(false), 0)?;
        assert_eq!(sources[0].spider, "mcdonalds");
        assert!(sources.iter().all(|source| source.fid.is_none()));
        Ok(())
    }
}
