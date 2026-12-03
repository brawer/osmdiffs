//! The `context` layer of `edits.pmtiles`: the AllThePlaces features
//! that led to no edit, so that a map of the edits also shows where
//! AllThePlaces and OpenStreetMap already agree, and which AllThePlaces
//! features we left alone. See `docs/outputs/EDITS_TILES.md`.
//!
//! Each row of `conflated.parquet` with an AllThePlaces side that led
//! to no edit becomes one point:
//!
//! - `kind: "matched"`, at the OpenStreetMap feature, for a match
//!   whose OpenStreetMap feature got no modify;
//! - `kind: "unmatched"`, at the AllThePlaces feature, for one that
//!   OpenStreetMap lacks and that became no create.
//!
//! with `reason` saying why there's no edit. For create candidates, the
//! edits step records the reason per row (`edits::create::Outcome`).
//!
//! There are about twice as many of these points as edits, so they
//! start at [`CONTEXT_MIN_ZOOM`], in passes of their own: sharing the
//! edits' tiles, they would make tippecanoe drop edits at coarse zooms
//! to keep tiles small.

use super::conflated_tiles::geometry_to_geojson_line;
use super::edits::create::{self, CreateOutcomes, Outcome};
use super::id_presets::{Geometry, Presets};
use super::tiles::round_importance;
use crate::utils::parquet::{
    get_binary, get_f32, get_optional_f32, get_optional_string, get_string, get_struct, get_tags,
    get_u32, get_u64,
};
use crate::{TileLayer, make_progress_bar};
use anyhow::{Context, Result};
use arrow::array::{Array, RecordBatch, StructArray, TimestampMillisecondArray};
use geo::{Centroid, InteriorPoint};
use geo_traits::to_geo::ToGeoGeometry;
use indicatif::MultiProgress;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use rayon::prelude::*;
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashSet};
use std::fs::{File, rename};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;
use wkb::reader::read_wkb;

/// The layer's name, in both passes.
const CONTEXT_LAYER_NAME: &str = "context";

/// The coarsest zoom that shows the layer. A z10 tile covers about
/// 40 km, where a dot per place is still readable in a city. Starting
/// at z4 or z6 was measured in
/// `docs/notes/2026-12-03-context-min-zoom.md`: it would keep only 8%
/// to 51% of the points below z7, and the tiles joined with the edits
/// would grow to 868 KB from z4 to z8. z9 is the earliest start whose
/// joined tiles stay under 500 KB, with little room to spare.
pub const CONTEXT_MIN_ZOOM: u8 = 10;

/// The GeoJSON Lines layers [`extract_context_layers`] writes.
pub struct ContextLayers {
    /// Fed to the overview pass, `CONTEXT_MIN_ZOOM` to
    /// `DETAIL_MIN_ZOOM - 1`.
    pub overview: TileLayer,
    /// Fed to the detail pass, `DETAIL_MIN_ZOOM` to `DETAIL_MAX_ZOOM`.
    pub detail: TileLayer,
}

/// The AllThePlaces tags in the detail, enough to label a clicked
/// point. A viewer finds the others under the same `fid` in the z14
/// tile of `conflated.pmtiles`: on the 2026-11-23 planet, all tags
/// would have made the detail 1.24 GB instead of 548 MB.
const ATP_KEYS: [&str; 2] = ["name", "brand"];

/// Why a row of `conflated.parquet` led to no edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reason {
    /// Matched, and the rules found nothing to change in OpenStreetMap.
    NoChange,
    /// The spider looked broken this week, so the edits step left out
    /// all its features.
    UnhealthySpider,
    /// Charge points get no edits for now.
    ChargingStation,
    /// Not matched, and of no kind that we create.
    NoKind,
    /// Not matched, without a position.
    NoPosition,
    /// Not matched, and the create rules left it out.
    Skip(create::Skip),
}

impl Reason {
    fn as_str(self) -> &'static str {
        match self {
            Reason::NoChange => "no_change",
            Reason::UnhealthySpider => "unhealthy_spider",
            Reason::ChargingStation => "charging_station",
            Reason::NoKind => "no_kind",
            Reason::NoPosition => "no_position",
            Reason::Skip(skip) => skip.as_str(),
        }
    }
}

/// The OpenStreetMap side of a row.
struct OsmSide {
    osm_type: String,
    osm_id: u64,
    version: u32,
    tags: Vec<(String, String)>,
    point: Option<geo::Point<f64>>,
}

/// One point of the layer.
struct ContextPoint {
    /// The row in `conflated.parquet`.
    fid: u64,
    matched: bool,
    reason: Reason,
    icon: String,
    class: &'static str,
    importance: f32,
    spider: String,
    fetched: Option<String>,
    relation: String,
    rule: Option<String>,
    distance_m: Option<f32>,
    atp_tags: Vec<(String, String)>,
    osm: Option<OsmSide>,
    point: geo::Point<f64>,
}

impl ContextPoint {
    fn kind(&self) -> &'static str {
        if self.matched { "matched" } else { "unmatched" }
    }

    /// The overview feature: only `kind`, `class` and `importance`.
    fn to_overview_geojson_line(&self) -> Result<String> {
        let mut properties = Map::new();
        properties.insert("kind".to_string(), Value::from(self.kind()));
        properties.insert("class".to_string(), Value::from(self.class));
        properties.insert(
            "importance".to_string(),
            Value::from(round_importance(self.importance)),
        );
        geometry_to_geojson_line(&geo::Geometry::Point(self.point), properties)
    }

    /// The detail feature, with what a viewer shows for a click.
    fn to_detail_geojson_line(&self) -> Result<String> {
        let mut p = Map::new();
        p.insert("fid".to_string(), Value::from(self.fid));
        p.insert("kind".to_string(), Value::from(self.kind()));
        p.insert("reason".to_string(), Value::from(self.reason.as_str()));
        p.insert("class".to_string(), Value::from(self.class));
        p.insert("icon".to_string(), Value::from(self.icon.as_str()));
        p.insert(
            "importance".to_string(),
            Value::from(round_importance(self.importance)),
        );
        p.insert("spider".to_string(), Value::from(self.spider.as_str()));
        if let Some(fetched) = &self.fetched {
            p.insert("fetched".to_string(), Value::from(fetched.as_str()));
        }
        p.insert("relation".to_string(), Value::from(self.relation.as_str()));
        if let Some(rule) = &self.rule {
            p.insert("rule".to_string(), Value::from(rule.as_str()));
        }
        if let Some(d) = self.distance_m {
            let d = (f64::from(d) * 10.0).round() / 10.0;
            p.insert("distance_m".to_string(), Value::from(d));
        }
        if let Some(osm) = &self.osm {
            // The matched feature, or a tenant's host.
            let prefix = if self.matched { "osm" } else { "host" };
            p.insert(format!("{prefix}:type"), Value::from(osm.osm_type.as_str()));
            p.insert(format!("{prefix}:id"), Value::from(osm.osm_id));
            if self.matched {
                p.insert("osm:version".to_string(), Value::from(osm.version));
            } else if let Some((_, name)) = osm.tags.iter().find(|(k, _)| k == "name") {
                p.insert("host:name".to_string(), Value::from(name.as_str()));
            }
        }
        for (k, v) in &self.atp_tags {
            if ATP_KEYS.contains(&k.as_str()) {
                p.insert(format!("atp:{k}"), Value::from(v.as_str()));
            }
        }
        geometry_to_geojson_line(&geo::Geometry::Point(self.point), p)
    }
}

/// What a row needs to decide whether it's in the layer, beyond itself.
struct RowContext<'a> {
    /// The OpenStreetMap features that `edits.parquet` modifies.
    modified: &'a HashSet<(String, u64)>,
    outcomes: &'a CreateOutcomes,
    unhealthy: &'a BTreeSet<String>,
    presets: &'a Presets,
}

/// The point of `row` in `conflated.parquet` (at `fid`), or `None` if
/// the row led to an edit or has no AllThePlaces side.
fn context_point(
    batch: &RecordBatch,
    row: usize,
    fid: u64,
    ctx: &RowContext,
) -> Result<Option<ContextPoint>> {
    let atp = get_struct(batch, "atp")?;
    if atp.is_null(row) {
        return Ok(None);
    }
    let matching = get_struct(batch, "match")?;
    let relation = get_string(matching, "relation", row)?;
    if !matches!(relation.as_str(), "same" | "located_in" | "missing_in_osm") {
        return Ok(None);
    }
    let osm_struct = get_struct(batch, "osm")?;
    let osm = if osm_struct.is_null(row) {
        None
    } else {
        let wkb = get_binary(batch, "osm_geometry", row)?;
        Some(OsmSide {
            osm_type: get_string(osm_struct, "type", row)?,
            osm_id: get_u64(osm_struct, "id", row)?,
            version: get_u32(get_struct(osm_struct, "modified")?, "version", row)?,
            tags: get_tags(osm_struct, "tags", row)?,
            point: read_wkb(&wkb)
                .ok()
                .and_then(|g| g.to_geometry().interior_point()),
        })
    };
    let outcome = ctx.outcomes.get(fid);
    if outcome == Outcome::Created {
        return Ok(None);
    }
    if let Some(osm) = &osm
        && relation != "missing_in_osm"
        && ctx.modified.contains(&(osm.osm_type.clone(), osm.osm_id))
        && !matches!(outcome, Outcome::Skipped(_))
    {
        return Ok(None);
    }

    let fetched_struct = get_struct(atp, "fetched")?;
    let spider = get_string(fetched_struct, "spider", row)?;
    let evidence = get_struct(matching, "evidence")?;
    let rule = get_optional_string(evidence, "rule", row)?;
    let atp_tags = get_tags(atp, "tags", row)?;
    let atp_point = read_wkb(&get_binary(batch, "atp_geometry", row)?)
        .ok()
        .and_then(|g| g.to_geometry().centroid());

    // A tenant that became no create is drawn where it would go, like a
    // feature that OSM lacks; any other `located_in` row is a service
    // or partner of its host, drawn at the host.
    let matched = match outcome {
        Outcome::Skipped(_) => false,
        _ => relation != "missing_in_osm" && osm.is_some(),
    };
    let reason = if ctx.unhealthy.contains(&spider) {
        Reason::UnhealthySpider
    } else if rule.as_deref() == Some("charging_station")
        || atp_tags
            .iter()
            .any(|(k, v)| k == "amenity" && v == "charging_station")
    {
        Reason::ChargingStation
    } else if let Outcome::Skipped(skip) = outcome {
        Reason::Skip(skip)
    } else if matched {
        Reason::NoChange
    } else if create::create_category(&atp_tags).is_none() {
        Reason::NoKind
    } else {
        Reason::NoPosition
    };

    let (point, place) = if matched {
        let osm = osm.as_ref().expect("matched rows have an osm side");
        let geometry = Geometry::of_osm_type(&osm.osm_type);
        (osm.point, ctx.presets.place(&osm.tags, geometry))
    } else {
        (atp_point, ctx.presets.place(&atp_tags, Geometry::Point))
    };
    let Some(point) = point else {
        return Ok(None);
    };
    let fetched = fetched_struct
        .column_by_name("timestamp")
        .and_then(|c| c.as_any().downcast_ref::<TimestampMillisecondArray>())
        .filter(|c| c.is_valid(row))
        .and_then(|c| time::UtcDateTime::from_unix_timestamp(c.value(row).div_euclid(1000)).ok())
        .map(|t| t.date().to_string());
    Ok(Some(ContextPoint {
        fid,
        matched,
        reason,
        icon: place.icon.to_string(),
        class: place.class.as_str(),
        importance: get_f32(batch, "importance", row)?,
        spider,
        fetched,
        relation,
        rule,
        distance_m: get_optional_f32(evidence, "distance_m", row)?,
        atp_tags,
        osm,
        point: round_point(point),
    }))
}

/// Rounds to 1e-7 degrees, about 1 cm, like the edits.
fn round_point(p: geo::Point<f64>) -> geo::Point<f64> {
    let round = |v: f64| (v * 1e7).round() / 1e7;
    geo::point!(x: round(p.x()), y: round(p.y()))
}

/// The OpenStreetMap features that `edits` modifies.
fn modified_features(edits: &Path) -> Result<HashSet<(String, u64)>> {
    let file = File::open(edits).with_context(|| format!("could not open {edits:?}"))?;
    let mut modified = HashSet::new();
    for batch in ParquetRecordBatchReaderBuilder::try_new(file)?.build()? {
        let batch = batch?;
        let osm: &StructArray = get_struct(&batch, "osm")?;
        for row in 0..batch.num_rows() {
            if osm.is_valid(row) {
                modified.insert((get_string(osm, "type", row)?, get_u64(osm, "id", row)?));
            }
        }
    }
    Ok(modified)
}

/// Scans `conflated` once and writes the overview and detail of the
/// `context` layer, leaving out what led to an edit in `edits`. Reads
/// the create outcomes that `edits::make_edits` wrote, and takes the
/// spiders it left out as `unhealthy` (which `spider_stats` decides).
pub fn extract_context_layers(
    conflated: &Path,
    edits: &Path,
    spider_stats: &Path,
    unhealthy: &BTreeSet<String>,
    presets: &Path,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<ContextLayers> {
    let layers = ContextLayers {
        overview: TileLayer {
            name: String::from(CONTEXT_LAYER_NAME),
            path: workdir.join("edits-context.jsonl"),
        },
        detail: TileLayer {
            name: String::from(CONTEXT_LAYER_NAME),
            path: workdir.join("edits-context-detail.jsonl"),
        },
    };
    let outcomes_path = create::outcomes_path(workdir);
    if super::is_current(
        &[&layers.overview.path, &layers.detail.path],
        &[conflated, edits, spider_stats, &outcomes_path, presets],
    )? {
        return Ok(layers);
    }
    let start = Instant::now();
    let presets = Presets::open(presets)?;
    let outcomes = CreateOutcomes::read(&outcomes_path)?;
    let modified = modified_features(edits)?;
    let ctx = RowContext {
        modified: &modified,
        outcomes: &outcomes,
        unhealthy,
        presets: &presets,
    };

    let file = File::open(conflated).with_context(|| format!("could not open {conflated:?}"))?;
    let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
    let num_rows = builder.metadata().file_metadata().num_rows() as u64;
    let progress_bar = make_progress_bar(progress, "edits-context", num_rows, "rows");

    let tmp = |layer: &TileLayer| {
        let mut path = PathBuf::from(&layer.path);
        path.add_extension("tmp");
        path
    };
    let (overview_tmp, detail_tmp) = (tmp(&layers.overview), tmp(&layers.detail));
    let mut overview_w = BufWriter::with_capacity(32768, File::create(&overview_tmp)?);
    let mut detail_w = BufWriter::with_capacity(32768, File::create(&detail_tmp)?);

    let (mut base, mut num_matched, mut num_unmatched) = (0u64, 0u64, 0u64);
    for batch in builder.build()? {
        let batch = batch?;
        let lines: Vec<Option<(bool, String, String)>> = (0..batch.num_rows())
            .into_par_iter()
            .map(|row| {
                let fid = base + row as u64;
                let Some(point) = context_point(&batch, row, fid, &ctx)
                    .with_context(|| format!("could not read row {fid}"))?
                else {
                    return Ok(None);
                };
                Ok(Some((
                    point.matched,
                    point.to_overview_geojson_line()?,
                    point.to_detail_geojson_line()?,
                )))
            })
            .collect::<Result<_>>()?;
        for (matched, overview, detail) in lines.into_iter().flatten() {
            if matched {
                num_matched += 1;
            } else {
                num_unmatched += 1;
            }
            overview_w.write_all(overview.as_bytes())?;
            detail_w.write_all(detail.as_bytes())?;
        }
        base += batch.num_rows() as u64;
        progress_bar.inc(batch.num_rows() as u64);
    }
    overview_w.flush()?;
    detail_w.flush()?;
    drop((overview_w, detail_w));
    rename(&overview_tmp, &layers.overview.path)?;
    rename(&detail_tmp, &layers.detail.path)?;
    progress_bar.finish_with_message(format!(
        "{num_matched} matched, {num_unmatched} unmatched without an edit"
    ));
    log::info!(
        elapsed_seconds = start.elapsed().as_secs_f64(),
        matched = num_matched,
        unmatched = num_unmatched;
        "edits_context: done"
    );
    Ok(layers)
}
