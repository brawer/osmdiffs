//! Turns `edits.parquet` into `edits-by-key.zip`, every edit of one
//! AllThePlaces spider or one Wikidata ID as a file of its own, for the
//! filtered mode of the webapp's map. A spider's file also has the
//! spider's features that led to no edit, the context points of
//! `pipeline::edits_context`, which `edits.pmtiles` leaves out, so that a
//! spider page shows all of the spider's features at every zoom, and the
//! deletion candidates that the spider's omissions make; a Wikidata
//! ID's file has the deletion candidates that refer to it. See
//! `docs/outputs/EDITS_TILES.md` and the plan in
//! `docs/notes/2026-11-28-edits-map.md`.
//!
//! The archive is a standard ZIP that a browser reads without its
//! central directory. Its first entry, `index.json`, gives for each key
//! the offset and length of that key's data in the file, so that the
//! webapp needs one range request for the index and one per key, and
//! inflates the data with `DecompressionStream('deflate-raw')`. A key
//! with more than [`TILES_MIN_FEATURES`] features is too large for a
//! browser to draw at once; it gets a PMTiles archive instead, stored
//! without compression, so that the webapp can fetch single tiles from
//! it with range requests.
//!
//! An edit is in the key of each spider among its `sources`, and in the
//! key of each Wikidata ID in `brand:wikidata`, `operator:wikidata` or
//! `network:wikidata` before or after the edit. A matched or unmatched
//! context point is in the key of its spider, and a deletion candidate
//! in the keys of the spiders it is attributed to (see
//! `edits_context::SpiderIndex`) and of each Wikidata ID in its
//! `brand:wikidata`, `operator:wikidata` or `network:wikidata`.
//!
//! Memory doesn't grow with the edits. The scan writes one compact
//! record per feature and key to an external sort, keyed by the
//! entry's path and the feature's place in the input, so that the
//! records of each entry come out together: first the edits, in the
//! order of `edits.parquet`, which is sorted along a Hilbert curve,
//! then the context points, in the order of `conflated.parquet`. The
//! scan also counts each key's features and bounds its points with a
//! [`BoundsBuilder`], so that each entry can start with its `bbox` and
//! be deflated as its records come out of the sort, then appended to a
//! temporary data file. A key whose data comes out the same as an
//! earlier key's, as for a spider that is the only one with edits for
//! its brand, isn't stored again: the index points it at the earlier
//! key's data.
//!
//! The ZIP is written here rather than with a crate, since the index
//! must know where every other entry's data starts. Its own length
//! depends on those offsets, so [`write_archive`] pads the local header
//! of `index.json` until the two agree, and then copies the data file
//! behind it.

use super::details::{BlockRef, Details};
use super::edits::spill::Spill;
use super::edits_tiles::{
    EDIT_COUNT_CELL_ZOOM_ATTR, EDIT_COUNT_CELLS_LAYER_NAME, EDIT_COUNT_CELLS_MAX_ZOOM,
    EditCountCells, EditTileRow, read_edit,
};
use super::id_presets::Presets;
use super::tiles::{self, DETAIL_MIN_ZOOM, geometry_to_geojson_line, round_importance};
use crate::TileLayer;
use crate::geometry::bbox::{Bounds, BoundsBuilder};
use crate::make_progress_bar;
use anyhow::{Context, Result, bail, ensure};
use flate2::Compression;
use flate2::write::DeflateEncoder;
use indicatif::MultiProgress;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::fs::{File, rename};
use std::io::{BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The name of the first entry of the archive.
const INDEX_NAME: &str = "index.json";

/// The ID of the local extra field that pads the header of
/// `index.json`. ZIP readers skip extra fields they don't know.
pub(super) const PADDING_EXTRA_ID: u16 = 0x6450;

/// When an entry was last modified, in the MS-DOS form of ZIP headers:
/// local time, which we take as UTC, to two seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DosDateTime {
    pub(super) time: u16,
    pub(super) date: u16,
}

impl DosDateTime {
    /// The DOS form of `t`, clamped to the years a ZIP can say,
    /// 1980 to 2107.
    pub(super) fn of(t: time::UtcDateTime) -> Self {
        let year = t.year().clamp(1980, 2107);
        let date =
            ((year - 1980) as u16) << 9 | u16::from(u8::from(t.month())) << 5 | u16::from(t.day());
        let time =
            u16::from(t.hour()) << 11 | u16::from(t.minute()) << 5 | u16::from(t.second() / 2);
        Self { time, date }
    }
}

/// The last zoom of a key's tiles, that of the overview of
/// `edits.pmtiles`. Its context points have all their properties, since
/// no other tiles have them; see [`TileInput::render`].
const KEY_TILES_MAX_ZOOM: u8 = DETAIL_MIN_ZOOM - 1;

/// Length of a local file header without its name and extra field.
const LOCAL_HEADER_LEN: usize = 30;

/// How many bytes of records the external sort buffers at a time.
const SPILL_BYTES: usize = super::EXTERNAL_SORT_CHUNK_BYTES / 8;

/// A key with more features (edits and context points) than this gets
/// a PMTiles archive rather than GeoJSON. The plan expects the browser
/// to render a key of up to about 200,000 points, and a key past that
/// to need tiles of its own; on the 2026-11-23 planet, six spiders are
/// past this. See `docs/notes/2026-12-03-edits-by-key-context.md`.
const TILES_MIN_FEATURES: u64 = 100_000;

/// The two kinds of keys, as named in `index.json` and in the entries'
/// paths.
const KINDS: [&str; 2] = ["spider", "wikidata"];

/// How a key's data is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    /// A GeoJSON FeatureCollection, deflated.
    GeoJson,
    /// A PMTiles archive, stored as it is: its tiles are already
    /// compressed, and a reader fetches them with range requests.
    PmTiles,
}

impl Format {
    fn as_str(self) -> &'static str {
        match self {
            Format::GeoJson => "geojson",
            Format::PmTiles => "pmtiles",
        }
    }

    /// The ZIP compression method: 8 (deflate) or 0 (stored).
    fn method(self) -> u16 {
        match self {
            Format::GeoJson => 8,
            Format::PmTiles => 0,
        }
    }
}

/// What the external sort holds for an edit in one key: just what goes
/// into the key's feature.
#[derive(Debug, Serialize, Deserialize)]
struct KeyEdit {
    id: String,
    action: String,
    icon: String,
    class: String,
    importance: f64,
    x: f64,
    y: f64,
    /// Where the block with the edit is in `details.zip`.
    detail: Option<BlockRef>,
}

impl KeyEdit {
    fn of(edit: &EditTileRow) -> Self {
        Self {
            id: edit.id.clone(),
            action: edit.action.clone(),
            icon: edit.icon.clone(),
            class: edit.class.to_string(),
            importance: round_importance(edit.importance),
            x: edit.point.x(),
            y: edit.point.y(),
            detail: edit.detail,
        }
    }
}

/// What the external sort holds for a context point in one key.
#[derive(Debug, Serialize, Deserialize)]
struct KeyContext {
    fid: u64,
    kind: String,
    icon: String,
    class: String,
    importance: f64,
    x: f64,
    y: f64,
    /// Where the block with the point's row is in `details.zip`.
    detail: Option<BlockRef>,
}

/// A line of the file of `edits_context::extract_context_points`.
#[derive(Deserialize)]
struct ContextLine {
    geometry: ContextGeometry,
    properties: ContextProperties,
}

#[derive(Deserialize)]
struct ContextGeometry {
    coordinates: (f64, f64),
}

/// `spider` is `None` for a deletion candidate if no spider is
/// responsible for it; a deletion candidate's `spider` may list
/// several, separated by `;`. `wikidata` is set only for a deletion
/// candidate.
#[derive(Deserialize)]
struct ContextProperties {
    fid: u64,
    kind: String,
    icon: String,
    class: String,
    importance: f64,
    spider: Option<String>,
    wikidata: Option<String>,
    detail_offset: Option<u64>,
    detail_length: Option<u32>,
}

impl ContextLine {
    /// The keys and the point of `line`: a point is in the keys of its
    /// spiders, and a deletion candidate also in the keys of its
    /// Wikidata IDs.
    fn parse(line: &str) -> Result<(Vec<String>, KeyContext)> {
        let parsed: ContextLine = serde_json::from_str(line)?;
        let p = parsed.properties;
        let (x, y) = parsed.geometry.coordinates;
        let spiders = p
            .spider
            .iter()
            .flat_map(|spiders| spiders.split(';'))
            .filter(|spider| is_spider_name(spider))
            .map(|spider| format!("{}/{spider}", KINDS[0]));
        let wikidata = p
            .wikidata
            .iter()
            .flat_map(|ids| ids.split(';'))
            .filter(|id| !id.is_empty() && is_spider_name(id))
            .map(|id| format!("{}/{id}", KINDS[1]));
        Ok((
            spiders.chain(wikidata).collect(),
            KeyContext {
                fid: p.fid,
                kind: p.kind,
                icon: p.icon,
                class: p.class,
                importance: p.importance,
                x,
                y,
                detail: p
                    .detail_offset
                    .zip(p.detail_length)
                    .map(|(offset, length)| BlockRef { offset, length }),
            },
        ))
    }
}

/// A feature of a key: an edit, or a context point.
#[derive(Debug, Serialize, Deserialize)]
enum KeyFeature {
    Edit(KeyEdit),
    Context(KeyContext),
}

impl KeyFeature {
    fn xy(&self) -> (f64, f64) {
        match self {
            KeyFeature::Edit(e) => (e.x, e.y),
            KeyFeature::Context(c) => (c.x, c.y),
        }
    }

    fn point(&self) -> geo::Geometry<f64> {
        let (x, y) = self.xy();
        geo::Geometry::Point(geo::point!(x: x, y: y))
    }

    /// The feature in its key's FeatureCollection. An edit has `id`,
    /// `action`, `icon`, `class` and `importance` (rounded to one
    /// decimal), as in the detail of `edits.pmtiles`; a context point
    /// has `fid`, `kind`, `icon`, `class` and `importance`. Both have
    /// `detail_offset` and `detail_length`, where their block is in
    /// `details.zip`, which has everything else that the map shows after
    /// a click.
    fn feature_json(&self) -> String {
        let mut properties = match self {
            KeyFeature::Edit(e) => json!({
                "id": e.id,
                "action": e.action,
                "icon": e.icon,
                "class": e.class,
                "importance": e.importance,
            }),
            KeyFeature::Context(c) => json!({
                "fid": c.fid,
                "kind": c.kind,
                "icon": c.icon,
                "class": c.class,
                "importance": c.importance,
            }),
        };
        let detail = match self {
            KeyFeature::Edit(e) => e.detail,
            KeyFeature::Context(c) => c.detail,
        };
        if let (Some(detail), Some(p)) = (detail, properties.as_object_mut()) {
            detail.insert_into(p);
        }
        let (x, y) = self.xy();
        json!({
            "type": "Feature",
            "geometry": {"type": "Point", "coordinates": [x, y]},
            "properties": properties,
        })
        .to_string()
    }

    /// The feature for a key's tiles, with only the properties of the
    /// overview of `edits.pmtiles`: `icon`, `class`, `action` and
    /// `importance` for an edit, `kind`, `class` and `importance` for a
    /// context point.
    fn overview_line(&self) -> Result<String> {
        let properties = match self {
            KeyFeature::Edit(e) => json!({
                "icon": e.icon,
                "class": e.class,
                "action": e.action,
                "importance": e.importance,
            }),
            KeyFeature::Context(c) => json!({
                "kind": c.kind,
                "class": c.class,
                "importance": c.importance,
            }),
        };
        let Value::Object(properties) = properties else {
            unreachable!("json! of an object");
        };
        geometry_to_geojson_line(&self.point(), properties)
    }
}

/// What the scan learns about a key before its features come out of
/// the sort.
#[derive(Debug, Default)]
struct KeyStats {
    bounds: BoundsBuilder,
    edits: u64,
    context: u64,
}

impl KeyStats {
    fn add(&mut self, feature: &KeyFeature) {
        let (x, y) = feature.xy();
        self.bounds.add(x, y);
        match feature {
            KeyFeature::Edit(_) => self.edits += 1,
            KeyFeature::Context(_) => self.context += 1,
        }
    }

    fn features(&self) -> u64 {
        self.edits + self.context
    }
}

/// One key of the archive, for `index.json`.
#[derive(Debug)]
struct IndexedKey {
    /// One of [`KINDS`].
    kind: &'static str,
    /// The spider or Wikidata ID.
    name: String,
    /// A name to show for the key: for a Wikidata ID, from
    /// OpenStreetMap or AllThePlaces (see `brand_totals::read_names`);
    /// for a spider, its attribution or the name of its one brand (see
    /// `spider_stats::read_display_names`).
    display_name: Option<String>,
    edits: u64,
    /// The number of context points.
    context: u64,
    /// Which of the stored entries holds the key's data; another key's,
    /// if the data came out the same.
    entry: usize,
}

/// An entry whose data is in the data file, in the order of the
/// entries.
#[derive(Debug)]
struct StoredEntry {
    name: String,
    format: Format,
    crc32: u32,
    /// The length of the data in the file: deflated for GeoJSON.
    data_len: usize,
    inflated_len: usize,
}

/// Scans `edits.parquet` and the context points (`context`, from
/// `edits_context::extract_context_points`) once each, and writes
/// `edits-by-key.zip` into `workdir`, with icons from the
/// id-tagging-schema presets in `presets`, names for the Wikidata IDs
/// from `brand-names.tsv` in `workdir`, names for the spiders from
/// `spider_stats` (`spider-stats.parquet`), and every entry dated
/// `modified`, the pipeline's anchor timestamp; see the module docs.
#[allow(clippy::too_many_arguments)]
pub fn build_edits_by_key(
    edits: &Path,
    details: &Details,
    context: &Path,
    presets: &Path,
    spider_stats: &Path,
    modified: time::UtcDateTime,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<PathBuf> {
    let out = workdir.join("edits-by-key.zip");
    let names_path = super::brand_totals::names_path(workdir);
    if super::is_current(
        &[&out],
        &[
            edits,
            &details.path,
            context,
            presets,
            spider_stats,
            &names_path,
        ],
    )? {
        return Ok(out);
    }
    let presets = Presets::open(presets)?;
    let names = Names {
        wikidata: super::brand_totals::read_names(workdir)?,
        spiders: super::spider_stats::read_display_names(spider_stats)?,
    };

    let start = Instant::now();
    let file = File::open(edits).with_context(|| format!("could not open {edits:?}"))?;
    let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
    let num_rows = builder.metadata().file_metadata().num_rows() as u64;
    let progress_bar = make_progress_bar(progress, "edits-by-key", num_rows, "edits");

    // One record per feature and key, sorted by the key's entry and
    // then the feature's place in the input: edits by row, then the
    // context points by line, after every edit.
    let mut spill: Spill<(String, u64), KeyFeature> = Spill::new(workdir, "by-key", SPILL_BYTES)?;
    let mut stats: HashMap<String, KeyStats> = HashMap::new();
    let mut push = |name: String, seq: u64, feature: &KeyFeature| -> Result<()> {
        stats.entry(name.clone()).or_default().add(feature);
        spill.push((name, seq), feature)
    };
    let mut row_number = 0u64;
    for batch in builder.build()? {
        let batch = batch?;
        let rows: Vec<(Vec<String>, KeyFeature)> = (0..batch.num_rows())
            .into_par_iter()
            .map(|row| {
                let mut edit = read_edit(&batch, row, &presets)
                    .with_context(|| format!("could not read edit in row {row} of batch"))?;
                edit.locate_detail(&details.blocks);
                Ok((entry_keys(&edit), KeyFeature::Edit(KeyEdit::of(&edit))))
            })
            .collect::<Result<_>>()?;
        for (names, feature) in rows {
            for name in names {
                push(name, row_number, &feature)?;
            }
            row_number += 1;
        }
        progress_bar.inc(batch.num_rows() as u64);
    }

    let reader = BufReader::with_capacity(
        1 << 20,
        File::open(context).with_context(|| format!("could not open {context:?}"))?,
    );
    let mut lines = reader.lines();
    let mut seq = num_rows;
    let mut num_context = 0u64;
    loop {
        let chunk: Vec<String> = lines.by_ref().take(1 << 16).collect::<Result<_, _>>()?;
        if chunk.is_empty() {
            break;
        }
        let points: Vec<(Vec<String>, KeyFeature)> = chunk
            .par_iter()
            .map(|line| {
                let (keys, point) = ContextLine::parse(line)
                    .with_context(|| format!("could not parse {context:?}: {line}"))?;
                Ok((keys, KeyFeature::Context(point)))
            })
            .collect::<Result<_>>()?;
        for (keys, feature) in points {
            if !keys.is_empty() {
                num_context += 1;
            }
            for key in keys {
                push(key, seq, &feature)?;
            }
            seq += 1;
        }
    }
    let num_key_features = spill.len();

    let mut data_file = tempfile::Builder::new()
        .prefix("edits-by-key-data-")
        .tempfile_in(workdir)?;
    let mut data = BufWriter::with_capacity(1 << 20, data_file.as_file_mut());
    let (keys, stored) = write_keys(
        spill.sorted()?,
        stats,
        &names,
        TILES_MIN_FEATURES,
        progress,
        workdir,
        &mut data,
    )?;
    data.flush()?;
    drop(data);

    let mut tmp = out.clone();
    tmp.add_extension("tmp");
    let mut writer = BufWriter::with_capacity(1 << 20, File::create(&tmp)?);
    let data_file = data_file.as_file_mut();
    data_file.seek(SeekFrom::Start(0))?;
    let num_bytes = write_archive(
        &mut writer,
        &keys,
        &stored,
        &mut BufReader::with_capacity(1 << 20, data_file),
        DosDateTime::of(modified),
    )?;
    writer.flush()?;
    drop(writer);
    rename(&tmp, &out)?;

    let num_shared = keys.len() - stored.len();
    let num_tiled = stored
        .iter()
        .filter(|s| s.format == Format::PmTiles)
        .count();
    progress_bar.finish_with_message(format!(
        "{} keys, {num_shared} sharing data, {num_tiled} as tiles, {num_bytes} bytes",
        keys.len()
    ));
    log::info!(
        elapsed_seconds = start.elapsed().as_secs_f64(),
        edits = num_rows,
        context_points = num_context,
        keys = keys.len(),
        spiders = keys.iter().filter(|k| k.kind == KINDS[0]).count(),
        keys_sharing_data = num_shared,
        tiled_entries = num_tiled,
        key_features = num_key_features,
        bytes = num_bytes;
        "build_edits_by_key: done"
    );
    Ok(out)
}

/// Writes the data of each key, as its `features` come out of the sort
/// (keyed by `kind/key` and place), into `data`: a deflated GeoJSON
/// collection, or for a key with more than `tiles_min_features`
/// features, a PMTiles archive built in `workdir`. Data that came out
/// the same as an earlier key's is written once. `stats` has each
/// key's counts and bounds, and `names` the names to show for keys.
fn write_keys(
    mut features: impl Iterator<Item = Result<((String, u64), KeyFeature)>>,
    mut stats: HashMap<String, KeyStats>,
    names: &Names,
    tiles_min_features: u64,
    progress: &MultiProgress,
    workdir: &Path,
    data: &mut impl Write,
) -> Result<(Vec<IndexedKey>, Vec<StoredEntry>)> {
    let mut keys: Vec<IndexedKey> = Vec::new();
    let mut stored: Vec<StoredEntry> = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut pending = features.next().transpose()?;
    while let Some(((name, _), first)) = pending.take() {
        let key_stats = stats.remove(&name).unwrap_or_default();
        let (kind, key) = split_key(&name)?;
        let format = if key_stats.features() > tiles_min_features {
            Format::PmTiles
        } else {
            Format::GeoJson
        };
        let mut sink = match format {
            Format::GeoJson => Sink::Collection(Collection::new(key_stats.bounds.bounds())?),
            Format::PmTiles => Sink::Tiles(TileInput::new(workdir)?),
        };
        sink.add(&first)?;
        pending = loop {
            match features.next().transpose()? {
                Some(((next, _), feature)) if next == name => sink.add(&feature)?,
                other => break other,
            }
        };

        let entry_name = format!("{name}.{}", format.as_str());
        let entry = match sink {
            Sink::Collection(collection) => {
                let (deflated, crc32, inflated_len) = collection.finish()?;
                let digest = crate::utils::sha256_hex(&deflated);
                match seen.get(&digest) {
                    Some(&entry) => entry,
                    None => {
                        data.write_all(&deflated)?;
                        stored.push(StoredEntry {
                            name: entry_name,
                            format,
                            crc32,
                            data_len: deflated.len(),
                            inflated_len,
                        });
                        seen.insert(digest, stored.len() - 1);
                        stored.len() - 1
                    }
                }
            }
            Sink::Tiles(tiles) => {
                let digest = format!("tiles:{}", tiles.digest());
                match seen.get(&digest) {
                    Some(&entry) => entry,
                    None => {
                        let started = Instant::now();
                        let (crc32, len) = tiles.render(progress, data)?;
                        log::info!(
                            kind = kind,
                            key = key,
                            edits = key_stats.edits,
                            context_points = key_stats.context,
                            bytes = len,
                            elapsed_seconds = started.elapsed().as_secs_f64();
                            "build_edits_by_key: too many features for GeoJSON, built tiles"
                        );
                        stored.push(StoredEntry {
                            name: entry_name,
                            format,
                            crc32,
                            data_len: len,
                            inflated_len: len,
                        });
                        seen.insert(digest, stored.len() - 1);
                        stored.len() - 1
                    }
                }
            }
        };
        let display_name = names.of(kind, key);
        keys.push(IndexedKey {
            kind,
            name: key.to_string(),
            display_name,
            edits: key_stats.edits,
            context: key_stats.context,
            entry,
        });
    }
    Ok((keys, stored))
}

/// Names to show for keys.
#[derive(Debug, Default)]
struct Names {
    /// By Wikidata ID, from `brand_totals::read_names`.
    wikidata: HashMap<u64, String>,
    /// By spider, from `spider_stats::read_display_names`.
    spiders: HashMap<String, String>,
}

impl Names {
    /// The name of `key`, a key of `kind`, if there is one.
    fn of(&self, kind: &str, key: &str) -> Option<String> {
        if kind == KINDS[0] {
            return self.spiders.get(key).cloned();
        }
        let id = key.strip_prefix('Q')?.parse::<u64>().ok()?;
        self.wikidata.get(&id).cloned()
    }
}

/// Where the features of one key go.
enum Sink {
    Collection(Collection),
    Tiles(TileInput),
}

impl Sink {
    fn add(&mut self, feature: &KeyFeature) -> Result<()> {
        match self {
            Sink::Collection(c) => c.add(feature),
            Sink::Tiles(t) => t.add(feature),
        }
    }
}

/// One FeatureCollection, deflated as its features come in. Like the
/// GeoJSON of AllThePlaces, it has one feature per line; the first line
/// has its `type` and `bbox`.
struct Collection {
    encoder: DeflateEncoder<Vec<u8>>,
    crc: flate2::Crc,
    features: u64,
}

impl Collection {
    /// A collection around `bounds`, the box of the features to come.
    fn new(bounds: Option<Bounds>) -> Result<Self> {
        let mut collection = Self {
            encoder: DeflateEncoder::new(Vec::new(), Compression::best()),
            crc: flate2::Crc::new(),
            features: 0,
        };
        let bbox: Vec<f64> =
            bounds.map_or_else(Vec::new, |b| vec![b.west, b.south, b.east, b.north]);
        collection.write(
            format!(
                "{{\"type\":\"FeatureCollection\",\"bbox\":{},\"features\":[\n",
                json!(bbox)
            )
            .as_bytes(),
        )?;
        Ok(collection)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.crc.update(bytes);
        Ok(self.encoder.write_all(bytes)?)
    }

    fn add(&mut self, feature: &KeyFeature) -> Result<()> {
        if self.features > 0 {
            self.write(b",\n")?;
        }
        self.write(feature.feature_json().as_bytes())?;
        self.features += 1;
        Ok(())
    }

    /// The deflated data, its CRC-32 and its inflated length.
    fn finish(mut self) -> Result<(Vec<u8>, u32, usize)> {
        self.write(if self.features > 0 {
            b"\n]}\n"
        } else {
            b"]}\n"
        })?;
        let (crc32, len) = (self.crc.sum(), self.crc.amount() as usize);
        Ok((self.encoder.finish()?, crc32, len))
    }
}

/// The GeoJSON Lines layers of a key's tiles in a temporary directory:
/// `edits`, and `context` for the last zoom and for those before it.
/// With a digest of all, so that a key whose tiles would come out the same isn't rendered again, and
/// the counts of the key's edits per grid cell, for its
/// `edit_count_cells` layer.
struct TileInput {
    dir: tempfile::TempDir,
    edits: BufWriter<File>,
    context: BufWriter<File>,
    context_detail: BufWriter<File>,
    cells: EditCountCells,
    digest: aws_lc_rs::digest::Context,
}

impl TileInput {
    const EDITS: &str = "edits";
    const CONTEXT: &str = "context";
    const CONTEXT_DETAIL: &str = "context-detail";

    fn new(workdir: &Path) -> Result<Self> {
        let dir = tempfile::Builder::new()
            .prefix("edits-by-key-tiles-")
            .tempdir_in(workdir)?;
        let layer = |name: &str| -> Result<BufWriter<File>> {
            let path = dir.path().join(format!("{name}.jsonl"));
            Ok(BufWriter::with_capacity(1 << 16, File::create(path)?))
        };
        Ok(Self {
            edits: layer(Self::EDITS)?,
            context: layer(Self::CONTEXT)?,
            context_detail: layer(Self::CONTEXT_DETAIL)?,
            cells: EditCountCells::default(),
            dir,
            digest: aws_lc_rs::digest::Context::new(&aws_lc_rs::digest::SHA256),
        })
    }

    fn add(&mut self, feature: &KeyFeature) -> Result<()> {
        let line = feature.overview_line()?;
        match feature {
            KeyFeature::Edit(e) => {
                self.cells.add(&e.class, geo::point!(x: e.x, y: e.y));
                self.digest.update(b"e");
                self.edits.write_all(line.as_bytes())?;
            }
            KeyFeature::Context(_) => {
                let detail = feature.feature_json() + "\n";
                self.digest.update(b"c");
                self.digest.update(detail.as_bytes());
                self.context.write_all(line.as_bytes())?;
                self.context_detail.write_all(detail.as_bytes())?;
            }
        }
        self.digest.update(line.as_bytes());
        Ok(())
    }

    fn digest(&self) -> String {
        crate::utils::to_hex(self.digest.clone().finish().as_ref())
    }

    /// Renders both layers into one PMTiles archive, from z0 to the
    /// last zoom of the overviews of `edits.pmtiles`, and appends it to
    /// `data`. Returns its CRC-32 and length.
    ///
    /// Up to the zoom before the last, both layers share a pass with
    /// `--drop-densest-as-needed` and no importance filter: for a single
    /// key, every zoom is meant to show where its features are. The last
    /// zoom, which a map overzooms, gets a pass of its own that never
    /// drops anything. There, the context points also have `fid`, `icon`,
    /// `detail_offset` and `detail_length`, so that a viewer finds a point
    /// and its block in `details.zip`; at coarser zooms, such values would
    /// thin out the tiles. The edits don't need them, since the detail of
    /// `edits.pmtiles` has them. Since the first pass may leave out edits,
    /// the key's `edit_count_cells` get a pass of their own that drops
    /// nothing, so that a map can count the key's edits in view.
    /// `tile-join` joins them all.
    fn render(mut self, progress: &MultiProgress, data: &mut impl Write) -> Result<(u32, usize)> {
        self.edits.flush()?;
        self.context.flush()?;
        self.context_detail.flush()?;
        let render = |context: &str, out: &str, min: u8, max: u8, thinning: tiles::Thinning| {
            let layers =
                [(Self::EDITS, Self::EDITS), (Self::CONTEXT, context)].map(|(name, file)| {
                    TileLayer {
                        name: name.to_string(),
                        path: self.dir.path().join(format!("{file}.jsonl")),
                    }
                });
            tiles::render_tiles(
                &layers,
                progress,
                self.dir.path(),
                out,
                tiles::ZoomRange { min, max },
                thinning,
            )
        };
        let last = KEY_TILES_MAX_ZOOM;
        let thinned = tiles::Thinning::DropDensest {
            importance_attr: None,
        };
        let whole = tiles::Thinning::Never {
            zoom_attr: None,
            max_zoom: last,
        };
        let mut parts = vec![
            render(Self::CONTEXT, "key-overview.pmtiles", 0, last - 1, thinned)?,
            render(
                Self::CONTEXT_DETAIL,
                "key-detail.pmtiles",
                last,
                last,
                whole,
            )?,
        ];
        // A key of context points only, such as a spider whose every
        // feature led to no edit, has no cells.
        if !self.cells.is_empty() {
            let cells_layer = TileLayer {
                name: EDIT_COUNT_CELLS_LAYER_NAME.to_string(),
                path: self.dir.path().join("edit-count-cells.jsonl"),
            };
            let mut cells_w = BufWriter::with_capacity(1 << 16, File::create(&cells_layer.path)?);
            self.cells.write(&mut cells_w)?;
            cells_w.flush()?;
            drop(cells_w);
            parts.push(tiles::render_tiles(
                std::slice::from_ref(&cells_layer),
                progress,
                self.dir.path(),
                "key-edit-count-cells.pmtiles",
                tiles::ZoomRange {
                    min: 0,
                    max: EDIT_COUNT_CELLS_MAX_ZOOM,
                },
                tiles::Thinning::Never {
                    zoom_attr: Some(EDIT_COUNT_CELL_ZOOM_ATTR),
                    max_zoom: EDIT_COUNT_CELLS_MAX_ZOOM,
                },
            )?);
        }
        let path = tiles::join_tiles(&parts, self.dir.path(), "key.pmtiles")?;
        let mut reader = BufReader::with_capacity(1 << 20, File::open(&path)?);
        let mut crc = flate2::Crc::new();
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            crc.update(&buf[..n]);
            data.write_all(&buf[..n])?;
        }
        Ok((crc.sum(), crc.amount() as usize))
    }
}

/// The keys an edit belongs to, as `kind/key`: one for each spider of
/// its `sources`, and one for each of its Wikidata IDs. Spiders whose
/// names couldn't be a file name are left out; AllThePlaces names
/// spiders with lowercase letters, digits and `_`.
fn entry_keys(edit: &EditTileRow) -> Vec<String> {
    let mut spiders: Vec<&str> = edit
        .sources
        .iter()
        .map(|source| source.spider.as_str())
        .filter(|spider| is_spider_name(spider))
        .collect();
    spiders.sort_unstable();
    spiders.dedup();
    spiders
        .into_iter()
        .map(|spider| format!("{}/{spider}", KINDS[0]))
        .chain(
            edit.wikidata
                .iter()
                .map(|qid| format!("{}/{qid}", KINDS[1])),
        )
        .collect()
}

/// The kind and key of `kind/key`, such as `("spider", "denner_ch")`
/// for `spider/denner_ch`.
fn split_key(name: &str) -> Result<(&'static str, &str)> {
    for kind in KINDS {
        if let Some(key) = name
            .strip_prefix(kind)
            .and_then(|rest| rest.strip_prefix('/'))
            .filter(|key| !key.is_empty() && !key.contains('/'))
        {
            return Ok((kind, key));
        }
    }
    bail!("unexpected key {name:?}")
}

fn is_spider_name(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Where the data of each of `stored` starts, if the first
/// local header after `index.json` starts at `first_header`.
fn data_offsets(stored: &[StoredEntry], first_header: usize) -> Vec<usize> {
    let mut header = first_header;
    stored
        .iter()
        .map(|entry| {
            let data = header + LOCAL_HEADER_LEN + entry.name.len();
            header = data + entry.data_len;
            data
        })
        .collect()
}

/// The text of `index.json`: for each key, the offset, length and
/// format of its data in the file, its number of edits, and its number
/// of context points, for a spider always and for a Wikidata ID when it
/// has some.
fn index_json(keys: &[IndexedKey], stored: &[StoredEntry], offsets: &[usize]) -> String {
    let mut kinds: [Map<String, serde_json::Value>; 2] = Default::default();
    for key in keys {
        let i = KINDS.iter().position(|k| *k == key.kind).unwrap_or(0);
        let stored = &stored[key.entry];
        let mut entry = json!({
            "offset": offsets[key.entry],
            "length": stored.data_len,
            "format": stored.format.as_str(),
            "edits": key.edits,
        });
        if key.kind == KINDS[0] || key.context > 0 {
            entry["context"] = json!(key.context);
        }
        if let Some(name) = &key.display_name {
            entry["name"] = json!(name);
        }
        kinds[i].insert(key.name.clone(), entry);
    }
    let [spiders, wikidata] = kinds;
    json!({"spider": spiders, "wikidata": wikidata}).to_string()
}

pub(super) fn deflate(data: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(data)?;
    Ok(encoder.finish()?)
}

/// Writes the archive: `index.json`, the `stored` entries in order with
/// their data from `data`, and the central directory, all
/// dated `modified`. Returns the number of bytes written.
fn write_archive(
    w: &mut impl Write,
    keys: &[IndexedKey],
    stored: &[StoredEntry],
    data: &mut impl Read,
    modified: DosDateTime,
) -> Result<u64> {
    if stored.len() + 1 > usize::from(u16::MAX) {
        bail!(
            "{} entries are too many for a ZIP without ZIP64",
            stored.len()
        );
    }

    // Where the first key's data starts depends on the length of the
    // deflated index, which depends on where the first key's data
    // starts. Guess, deflate, and pad the index's local header with an
    // extra field where the index came out shorter than guessed.
    let index_header_len = LOCAL_HEADER_LEN + INDEX_NAME.len();
    let mut guess = 0;
    let (index_text, index, padding) = loop {
        let offsets = data_offsets(stored, index_header_len + guess);
        let text = index_json(keys, stored, &offsets);
        let index = deflate(text.as_bytes())?;
        let len = index.len();
        // An extra field takes at least its 4 header bytes.
        if len == guess || len + 4 <= guess {
            break (text, index, guess - len);
        }
        // The guess grows with every round, and the index's length
        // only by a digit now and then, so the guess catches up.
        guess = len + 4;
    };

    let mut offset: u64 = 0;
    let mut central = Vec::new();
    let mut write_header = |w: &mut dyn Write,
                            name: &str,
                            format: Format,
                            crc32: u32,
                            data_len: usize,
                            inflated_len: usize,
                            padding: usize|
     -> Result<()> {
        let mut extra = Vec::new();
        if padding > 0 {
            extra.extend_from_slice(&PADDING_EXTRA_ID.to_le_bytes());
            extra.extend_from_slice(&u16::try_from(padding - 4)?.to_le_bytes());
            extra.resize(padding, 0);
        }
        let header_offset = u32::try_from(offset).context("archive too large for a ZIP")?;
        let data_len_u32 = u32::try_from(data_len).context("entry too large")?;
        let inflated_len = u32::try_from(inflated_len).context("entry too large")?;
        let name_len = u16::try_from(name.len())?;

        let mut local = Vec::with_capacity(LOCAL_HEADER_LEN + name.len() + extra.len());
        local.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        common_header(
            &mut local,
            format.method(),
            modified,
            crc32,
            data_len_u32,
            inflated_len,
            name_len,
        );
        local.extend_from_slice(&u16::try_from(extra.len())?.to_le_bytes());
        local.extend_from_slice(name.as_bytes());
        local.extend_from_slice(&extra);
        w.write_all(&local)?;
        offset += (local.len() + data_len) as u64;

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        common_header(
            &mut central,
            format.method(),
            modified,
            crc32,
            data_len_u32,
            inflated_len,
            name_len,
        );
        central.extend_from_slice(&0u16.to_le_bytes()); // extra field length
        central.extend_from_slice(&0u16.to_le_bytes()); // comment length
        central.extend_from_slice(&0u16.to_le_bytes()); // disk number
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attributes
        central.extend_from_slice(&0u32.to_le_bytes()); // external attributes
        central.extend_from_slice(&header_offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
        Ok(())
    };

    let mut crc = flate2::Crc::new();
    crc.update(index_text.as_bytes());
    write_header(
        w,
        INDEX_NAME,
        Format::GeoJson,
        crc.sum(),
        index.len(),
        index_text.len(),
        padding,
    )?;
    w.write_all(&index)?;
    for entry in stored {
        write_header(
            w,
            &entry.name,
            entry.format,
            entry.crc32,
            entry.data_len,
            entry.inflated_len,
            0,
        )?;
        let copied = std::io::copy(&mut data.take(entry.data_len as u64), w)?;
        ensure!(
            copied == entry.data_len as u64,
            "data file ended in {}",
            entry.name
        );
    }

    let central_offset = u32::try_from(offset).context("archive too large for a ZIP")?;
    let num_entries = u16::try_from(stored.len() + 1)?;
    w.write_all(&central)?;
    let mut end = Vec::with_capacity(22);
    end.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    end.extend_from_slice(&0u16.to_le_bytes()); // this disk
    end.extend_from_slice(&0u16.to_le_bytes()); // disk of central directory
    end.extend_from_slice(&num_entries.to_le_bytes());
    end.extend_from_slice(&num_entries.to_le_bytes());
    end.extend_from_slice(&u32::try_from(central.len())?.to_le_bytes());
    end.extend_from_slice(&central_offset.to_le_bytes());
    end.extend_from_slice(&0u16.to_le_bytes()); // comment length
    w.write_all(&end)?;
    let total = u64::from(central_offset) + (central.len() + end.len()) as u64;
    ensure!(total <= u64::from(u32::MAX), "archive too large for a ZIP");
    Ok(total)
}

/// The fields that local and central headers share, from "version
/// needed" to the file name length.
pub(super) fn common_header(
    buf: &mut Vec<u8>,
    method: u16,
    modified: DosDateTime,
    crc32: u32,
    data_len: u32,
    inflated: u32,
    name_len: u16,
) {
    buf.extend_from_slice(&20u16.to_le_bytes()); // version needed: 2.0
    buf.extend_from_slice(&0x0800u16.to_le_bytes()); // flags: UTF-8 names
    buf.extend_from_slice(&method.to_le_bytes()); // 8: deflate, 0: stored
    buf.extend_from_slice(&modified.time.to_le_bytes());
    buf.extend_from_slice(&modified.date.to_le_bytes());
    buf.extend_from_slice(&crc32.to_le_bytes());
    buf.extend_from_slice(&data_len.to_le_bytes());
    buf.extend_from_slice(&inflated.to_le_bytes());
    buf.extend_from_slice(&name_len.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::DeflateDecoder;
    use serde_json::Value;

    fn inflate(data: &[u8]) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        DeflateDecoder::new(data).read_to_end(&mut out)?;
        Ok(out)
    }

    fn u16_at(data: &[u8], at: usize) -> usize {
        usize::from(u16::from_le_bytes([data[at], data[at + 1]]))
    }

    fn u32_at(data: &[u8], at: usize) -> usize {
        u32::from_le_bytes(data[at..at + 4].try_into().expect("4 bytes")) as usize
    }

    /// Reads `index.json` the way the webapp does: from the local
    /// header at the start of the file.
    fn read_index(zip: &[u8]) -> Result<Value> {
        assert_eq!(u32_at(zip, 0), 0x0403_4b50);
        let name_len = u16_at(zip, 26);
        assert_eq!(&zip[30..30 + name_len], INDEX_NAME.as_bytes());
        let start = 30 + name_len + u16_at(zip, 28);
        let len = u32_at(zip, 18);
        Ok(serde_json::from_slice(&inflate(&zip[start..start + len])?)?)
    }

    /// The FeatureCollection of `key` in `index`.
    fn read_key(zip: &[u8], key: &Value) -> Result<Value> {
        let offset = key["offset"].as_u64().expect("offset") as usize;
        let len = key["length"].as_u64().expect("length") as usize;
        Ok(serde_json::from_slice(&inflate(
            &zip[offset..offset + len],
        )?)?)
    }

    fn edit(id: &str, x: f64, y: f64) -> KeyFeature {
        KeyFeature::Edit(KeyEdit {
            id: id.to_string(),
            action: "modify".to_string(),
            icon: String::new(),
            class: String::new(),
            importance: 0.5,
            x,
            y,
            detail: None,
        })
    }

    fn context(fid: u64, x: f64, y: f64) -> KeyFeature {
        KeyFeature::Context(KeyContext {
            fid,
            kind: "matched".to_string(),
            icon: "maki-cafe".to_string(),
            class: "food".to_string(),
            importance: 0.3,
            x,
            y,
            detail: None,
        })
    }

    #[test]
    fn features_point_to_their_block() -> Result<()> {
        let block = BlockRef {
            offset: 5_000_000_000,
            length: 6000,
        };
        let KeyFeature::Edit(mut e) = edit("a", 8.5, 47.4) else {
            unreachable!()
        };
        e.detail = Some(block);
        let feature: Value = serde_json::from_str(&KeyFeature::Edit(e).feature_json())?;
        assert_eq!(feature["properties"]["detail_offset"], 5_000_000_000_u64);
        assert_eq!(feature["properties"]["detail_length"], 6000);

        // A context point takes them from `edits_context`.
        let line = json!({
            "type": "Feature",
            "geometry": {"type": "Point", "coordinates": [8.5, 47.4]},
            "properties": {
                "fid": 7, "kind": "matched",
                "icon": "maki-cafe", "class": "food", "importance": 0.3, "spider": "denner_ch",
                "detail_offset": 5_000_000_000_u64, "detail_length": 6000,
            },
        })
        .to_string();
        let (keys, point) = ContextLine::parse(&line)?;
        assert_eq!(keys, ["spider/denner_ch"]);
        assert_eq!(point.detail, Some(block));
        let feature: Value = serde_json::from_str(&KeyFeature::Context(point).feature_json())?;
        assert_eq!(feature["properties"]["detail_offset"], 5_000_000_000_u64);
        assert_eq!(feature["properties"]["detail_length"], 6000);
        // Not on the edits in the tiles of a large key, which are in the
        // detail of `edits.pmtiles`.
        let overview: Value = serde_json::from_str(&edit("a", 8.5, 47.4).overview_line()?)?;
        assert!(overview["properties"].get("detail_offset").is_none());

        // Without a block, as for an edit whose sources have no `fid`,
        // the properties are left out.
        let feature: Value = serde_json::from_str(&edit("a", 8.5, 47.4).feature_json())?;
        assert!(feature["properties"].get("detail_offset").is_none());
        Ok(())
    }

    /// An archive of `entries`, each a key (`kind/key`) with its
    /// features, built the way [`build_edits_by_key`] does from the
    /// sorted records, with the same dedup.
    fn archive(entries: Vec<(&str, Vec<KeyFeature>)>) -> Result<Vec<u8>> {
        archive_with_tiles(entries, u64::MAX)
    }

    /// Like [`archive`], with tiles for keys of more than
    /// `tiles_min_features` features.
    fn archive_with_tiles(
        entries: Vec<(&str, Vec<KeyFeature>)>,
        tiles_min_features: u64,
    ) -> Result<Vec<u8>> {
        let workdir = tempfile::tempdir()?;
        let mut stats: HashMap<String, KeyStats> = HashMap::new();
        let mut sorted = Vec::new();
        for (name, features) in entries {
            for (i, feature) in features.into_iter().enumerate() {
                stats.entry(name.to_string()).or_default().add(&feature);
                sorted.push(Ok(((name.to_string(), i as u64), feature)));
            }
        }
        let names = Names {
            wikidata: HashMap::from([(680727, "Migros".to_string())]),
            spiders: HashMap::from([("denner_ch".to_string(), "Denner".to_string())]),
        };
        let mut data = Vec::new();
        let (keys, stored) = write_keys(
            sorted.into_iter(),
            stats,
            &names,
            tiles_min_features,
            &MultiProgress::with_draw_target(indicatif::ProgressDrawTarget::hidden()),
            workdir.path(),
            &mut data,
        )?;
        let mut zip = Vec::new();
        let modified = DosDateTime::of(time::UtcDateTime::from_unix_timestamp(1_795_395_723)?);
        let len = write_archive(&mut zip, &keys, &stored, &mut data.as_slice(), modified)?;
        assert_eq!(len as usize, zip.len());
        Ok(zip)
    }

    #[test]
    fn index_points_at_entries() -> Result<()> {
        let mut entries = vec![
            (
                "spider/denner_ch".to_string(),
                vec![edit("a", 8.5, 47.4), edit("b", 7.4, 46.9)],
            ),
            ("wikidata/Q680727".to_string(), vec![edit("c", 8.1, 47.0)]),
        ];
        // Enough keys that the offsets in the index take more digits
        // than a first guess allows for.
        for i in 0..300 {
            entries.push((
                format!("wikidata/Q{}", 1000 + i),
                vec![edit(&format!("e{i}"), f64::from(i) / 10.0, 1.0)],
            ));
        }
        let zip = archive(
            entries
                .into_iter()
                .map(|(name, edits)| (&*name.leak(), edits))
                .collect(),
        )?;
        let index = read_index(&zip)?;
        assert_eq!(index["wikidata"].as_object().map(Map::len), Some(301));

        let denner = &index["spider"]["denner_ch"];
        assert_eq!(denner["edits"], 2);
        assert!(denner.get("bbox").is_none(), "{denner}");
        let collection = read_key(&zip, denner)?;
        assert_eq!(collection["type"], "FeatureCollection");
        assert_eq!(collection["bbox"], json!([7.4, 46.9, 8.5, 47.4]));
        assert_eq!(
            collection["features"][1]["geometry"]["coordinates"],
            json!([7.4, 46.9])
        );
        assert_eq!(collection["features"][1]["properties"]["id"], "b");

        assert_eq!(index["wikidata"]["Q680727"]["name"], "Migros");
        assert!(index["wikidata"]["Q1000"].get("name").is_none());
        assert_eq!(denner["name"], "Denner");
        let migros = read_key(&zip, &index["wikidata"]["Q680727"])?;
        assert_eq!(migros["features"].as_array().map(Vec::len), Some(1));
        Ok(())
    }

    #[test]
    fn same_data_is_stored_once() -> Result<()> {
        let zip = archive(vec![
            ("spider/a", vec![edit("x", 1.0, 2.0)]),
            ("spider/b", vec![edit("y", 1.0, 2.0)]),
            ("wikidata/Q1", vec![edit("x", 1.0, 2.0)]),
        ])?;
        let index = read_index(&zip)?;
        let (a, q1) = (&index["spider"]["a"], &index["wikidata"]["Q1"]);
        assert_eq!(a["offset"], q1["offset"]);
        assert_eq!(a["length"], q1["length"]);
        assert_eq!(a["context"], 0);
        assert!(q1.get("context").is_none(), "{q1}");
        assert_ne!(a["offset"], index["spider"]["b"]["offset"]);
        assert_eq!(read_key(&zip, q1)?["features"][0]["properties"]["id"], "x");
        // Only the stored entries are in the central directory.
        let end = zip.len() - 22;
        assert_eq!(u16_at(&zip, end + 10), 3);
        Ok(())
    }

    #[test]
    fn spider_has_context_points_after_edits() -> Result<()> {
        let zip = archive(vec![(
            "spider/a",
            vec![edit("x", 1.0, 2.0), context(7, 3.0, 4.0)],
        )])?;
        let index = read_index(&zip)?;
        let a = &index["spider"]["a"];
        assert_eq!((&a["edits"], &a["context"]), (&json!(1), &json!(1)));
        assert_eq!(a["format"], "geojson");
        let collection = read_key(&zip, a)?;
        assert_eq!(collection["bbox"], json!([1.0, 2.0, 3.0, 4.0]));
        assert_eq!(collection["features"][0]["properties"]["id"], "x");
        assert_eq!(
            collection["features"][1],
            json!({
                "type": "Feature",
                "geometry": {"type": "Point", "coordinates": [3.0, 4.0]},
                "properties": {
                    "fid": 7,
                    "kind": "matched",
                    "icon": "maki-cafe",
                    "class": "food",
                    "importance": 0.3,
                },
            })
        );
        Ok(())
    }

    #[test]
    fn context_line_parses_detail() -> Result<()> {
        let line = r#"{"type":"Feature","geometry":{"type":"Point","coordinates":[8.5,47.4]},"properties":{"fid":3,"kind":"unmatched","class":"infrastructure","icon":"temaki-post_box","importance":0.12,"spider":"royal_mail_gb","relation":"missing_in_osm"}}"#;
        let (keys, point) = ContextLine::parse(line)?;
        assert_eq!(keys, ["spider/royal_mail_gb"]);
        assert_eq!((point.fid, point.x, point.y), (3, 8.5, 47.4));
        assert_eq!(point.kind, "unmatched");
        assert_eq!(point.icon, "temaki-post_box");
        Ok(())
    }

    #[test]
    fn context_line_puts_deletion_candidate_in_its_keys() -> Result<()> {
        let line = r#"{"type":"Feature","geometry":{"type":"Point","coordinates":[8.5,47.4]},"properties":{"fid":4,"kind":"deletion_candidate","class":"shopping","icon":"maki-shop","importance":0.3,"spider":"a_ch;b_ch","wikidata":"Q1;Q2"}}"#;
        let (keys, point) = ContextLine::parse(line)?;
        assert_eq!(
            keys,
            ["spider/a_ch", "spider/b_ch", "wikidata/Q1", "wikidata/Q2"]
        );
        let feature: Value = serde_json::from_str(&KeyFeature::Context(point).feature_json())?;
        assert_eq!(
            feature["properties"],
            json!({
                "fid": 4, "kind": "deletion_candidate", "icon": "maki-shop",
                "class": "shopping", "importance": 0.3
            })
        );
        // Without a spider or a Wikidata ID, it is in no key.
        let line = line.replace(r#","spider":"a_ch;b_ch","wikidata":"Q1;Q2""#, "");
        assert!(ContextLine::parse(&line)?.0.is_empty());
        Ok(())
    }

    #[test]
    fn overview_lines_match_edits_tiles() -> Result<()> {
        let parse = |line: String| -> Result<Value> { Ok(serde_json::from_str(&line)?) };
        let e = parse(edit("x", 1.0, 2.0).overview_line()?)?;
        assert_eq!(
            e["properties"],
            json!({"icon": "", "class": "", "action": "modify", "importance": 0.5})
        );
        let c = parse(context(7, 3.0, 4.0).overview_line()?)?;
        assert_eq!(
            c["properties"],
            json!({"kind": "matched", "class": "food", "importance": 0.3})
        );
        assert_eq!(c["geometry"]["coordinates"], json!([3.0, 4.0]));
        Ok(())
    }

    /// Needs `tippecanoe` on the `PATH`, as the pipeline does.
    #[test]
    fn large_key_gets_stored_pmtiles() -> Result<()> {
        let big: Vec<KeyFeature> = (0..4)
            .map(|i| edit(&format!("e{i}"), 8.0 + f64::from(i) / 100.0, 47.0))
            .chain([context(1, 8.5, 47.5)])
            .collect();
        let same: Vec<KeyFeature> = (0..4)
            .map(|i| edit(&format!("e{i}"), 8.0 + f64::from(i) / 100.0, 47.0))
            .chain([context(1, 8.5, 47.5)])
            .collect();
        let zip = archive_with_tiles(
            vec![
                ("spider/big", big),
                ("spider/small", vec![edit("s", 1.0, 2.0)]),
                ("wikidata/Q1", same),
            ],
            3,
        )?;
        let index = read_index(&zip)?;
        let big = &index["spider"]["big"];
        assert_eq!(big["format"], "pmtiles");
        assert_eq!((&big["edits"], &big["context"]), (&json!(4), &json!(1)));
        assert_eq!(index["spider"]["small"]["format"], "geojson");
        // A key whose tiles would come out the same shares them.
        assert_eq!(index["wikidata"]["Q1"]["offset"], big["offset"]);

        // The data is a PMTiles archive, stored as it is.
        let offset = big["offset"].as_u64().expect("offset") as usize;
        let len = big["length"].as_u64().expect("length") as usize;
        let pmtiles = &zip[offset..offset + len];
        assert_eq!(&pmtiles[..7], b"PMTiles");
        assert_eq!(pmtiles[7], 3, "spec version");
        assert_eq!((pmtiles[100], pmtiles[101]), (0, 12), "zooms");
        // Its metadata names the layers: the edit count cells too, so
        // that a map can count the key's edits in view where the
        // `edits` layer is thinned out.
        let u64_at =
            |at: usize| u64::from_le_bytes(pmtiles[at..at + 8].try_into().expect("8 bytes"));
        let (meta_offset, meta_len) = (u64_at(24) as usize, u64_at(32) as usize);
        assert_eq!(pmtiles[97], 2, "gzip-compressed metadata");
        let mut metadata = String::new();
        flate2::read::GzDecoder::new(&pmtiles[meta_offset..meta_offset + meta_len])
            .read_to_string(&mut metadata)?;
        let metadata: Value = serde_json::from_str(&metadata)?;
        let mut layers: Vec<&str> = metadata["vector_layers"]
            .as_array()
            .context("vector_layers")?
            .iter()
            .filter_map(|layer| layer["id"].as_str())
            .collect();
        layers.sort_unstable();
        assert_eq!(layers, ["context", "edit_count_cells", "edits"]);
        // The last zoom has the context point with its row, so that a
        // viewer can look it up without `edits.pmtiles`.
        let context = metadata["vector_layers"]
            .as_array()
            .context("vector_layers")?
            .iter()
            .find(|layer| layer["id"] == "context")
            .context("context layer")?;
        assert_eq!(context["fields"]["fid"], "Number", "{context}");
        let header = offset - 30 - "spider/big.pmtiles".len();
        assert_eq!(u32_at(&zip, header), 0x0403_4b50);
        assert_eq!(u16_at(&zip, header + 8), 0, "stored");
        assert_eq!(u32_at(&zip, header + 18), len);
        assert_eq!(u32_at(&zip, header + 22), len);
        let mut crc = flate2::Crc::new();
        crc.update(pmtiles);
        assert_eq!(u32_at(&zip, header + 14), crc.sum() as usize);
        assert_eq!(
            &zip[header + 30..offset],
            b"spider/big.pmtiles",
            "named for its format"
        );
        Ok(())
    }

    /// Needs `tippecanoe` on the `PATH`, as the pipeline does.
    #[test]
    fn large_key_without_edits_gets_tiles_without_cells() -> Result<()> {
        let only_context: Vec<KeyFeature> = (0..4)
            .map(|i| context(i, 8.0 + f64::from(i as u32) / 100.0, 47.0))
            .collect();
        let zip = archive_with_tiles(vec![("spider/quiet", only_context)], 3)?;
        let index = read_index(&zip)?;
        assert_eq!(index["spider"]["quiet"]["format"], "pmtiles");
        Ok(())
    }

    #[test]
    fn central_directory_lists_every_entry() -> Result<()> {
        let zip = archive(vec![
            ("spider/a", vec![edit("x", 1.0, 2.0)]),
            ("wikidata/Q1", vec![edit("y", 3.0, 4.0)]),
        ])?;
        let end = zip.len() - 22;
        assert_eq!(u32_at(&zip, end), 0x0605_4b50);
        assert_eq!(u16_at(&zip, end + 10), 3);
        let mut at = u32_at(&zip, end + 16);
        let mut names = Vec::new();
        for _ in 0..3 {
            assert_eq!(u32_at(&zip, at), 0x0201_4b50);
            let name_len = u16_at(&zip, at + 28);
            let name = std::str::from_utf8(&zip[at + 46..at + 46 + name_len])?;
            // Each local header is where the central directory says,
            // with the same name.
            let local = u32_at(&zip, at + 42);
            assert_eq!(u32_at(&zip, local), 0x0403_4b50);
            assert_eq!(&zip[local + 30..local + 30 + name_len], name.as_bytes());
            names.push(name.to_string());
            at += 46 + name_len;
        }
        assert_eq!(
            names,
            ["index.json", "spider/a.geojson", "wikidata/Q1.geojson"]
        );
        Ok(())
    }

    #[test]
    fn empty_archive() -> Result<()> {
        let zip = archive(Vec::new())?;
        assert_eq!(read_index(&zip)?, json!({"spider": {}, "wikidata": {}}));
        Ok(())
    }

    #[test]
    fn one_feature_per_line() -> Result<()> {
        let bounds: BoundsBuilder = [(179.5, 1.0), (-179.5, 2.0)].into_iter().collect();
        let mut collection = Collection::new(bounds.bounds())?;
        collection.add(&edit("a", 179.5, 1.0))?;
        collection.add(&edit("b", -179.5, 2.0))?;
        let (deflated, crc32, len) = collection.finish()?;
        let text = String::from_utf8(inflate(&deflated)?)?;
        assert_eq!(len, text.len());
        let mut crc = flate2::Crc::new();
        crc.update(text.as_bytes());
        assert_eq!(crc.sum(), crc32);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[0],
            r#"{"type":"FeatureCollection","bbox":[179.5,1.0,-179.5,2.0],"features":["#
        );
        assert_eq!(lines.len(), 4, "{text}");
        assert!(lines[1].ends_with("},"), "{}", lines[1]);
        assert!(lines[2].ends_with('}'), "{}", lines[2]);
        assert_eq!(lines[3], "]}");
        let parsed: Value = serde_json::from_str(&text)?;
        assert_eq!(parsed["features"][1]["properties"]["id"], "b");
        Ok(())
    }

    #[test]
    fn test_dos_date_time() -> Result<()> {
        // 2026-11-23 01:02:03 UTC.
        let t = time::UtcDateTime::from_unix_timestamp(1_795_395_723)?;
        assert_eq!(
            DosDateTime::of(t),
            DosDateTime {
                time: 1 << 11 | 2 << 5 | 1,
                date: 46 << 9 | 11 << 5 | 23,
            }
        );
        let early = time::UtcDateTime::from_unix_timestamp(0)?;
        assert_eq!(DosDateTime::of(early).date >> 9, 0, "clamped to 1980");
        Ok(())
    }

    #[test]
    fn test_split_key() -> Result<()> {
        assert_eq!(split_key("spider/denner_ch")?, ("spider", "denner_ch"));
        assert_eq!(split_key("wikidata/Q1")?, ("wikidata", "Q1"));
        assert!(split_key("other/x").is_err());
        assert!(split_key("spider/").is_err());
        assert!(split_key("spider/a/b").is_err());
        Ok(())
    }

    #[test]
    fn test_is_spider_name() {
        assert!(is_spider_name("denner_ch"));
        assert!(!is_spider_name(""));
        assert!(!is_spider_name("../x"));
        assert!(!is_spider_name("a b"));
    }
}
