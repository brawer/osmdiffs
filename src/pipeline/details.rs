//! Writes `details.zip`: for every row of `conflated.parquet`, what the
//! map shows after a click on the place, packed into blocks of
//! neighbours that a browser fetches with one range request. See
//! `docs/outputs/DETAILS.md` for the format, and
//! `docs/notes/2026-12-23-feature-details.md` for why it looks the way
//! it does.
//!
//! Each row becomes one JSON record (see [`Record`]). The edit of
//! `edits.parquet` goes with the row of its first source, the source
//! with the lowest `fid`. Rows are packed in `fid` order into blocks of
//! up to [`BLOCK_ROWS`] rows, in groups that are never split: the
//! sources of one edit form a group, and every other row is a group of
//! its own. A block is closed when it has [`BLOCK_ROWS`] rows, or when
//! the next group would take it past [`BLOCK_MAX_BYTES`] of JSON; a
//! group over the cap gets a block of its own. Where an edit's sources
//! aren't consecutive in `fid` order, the sources after the first run
//! of consecutive ones are copied into the block of the first source,
//! so that one block has all of them; their own block still has them
//! too.
//!
//! The blocks become the deflated entries of an ordinary ZIP file,
//! named after the block's first `fid`, written by hand since the step
//! must know where each entry's data starts: the points of the map's
//! tiles and of `edits-by-key.zip` point to it with `detail_offset` and
//! `detail_length` ([brawer/osmdiffs#1322](https://github.com/brawer/osmdiffs/issues/1322)),
//! and a browser inflates it with `DecompressionStream('deflate-raw')`
//! without reading any ZIP structure. ZIP64, since there are far more
//! than 65,535 entries, with each entry's sizes in its local header.
//!
//! Two scans of `conflated.parquet`: the first serializes only the
//! rows that get copied, which the second needs before it reaches
//! them. The edits go through an external sort by their first source,
//! so that memory stays at the sort's buffer, a batch of records, and
//! the copied rows.

use super::edits::create::{self, CreateOutcomes};
use super::edits::spill::Spill;
use super::edits_by_key::DosDateTime;
use super::edits_context::round_point;
use super::no_edit::{self, NoEditRules};
use super::spider_stats::{SpiderName, read_spider_names};
use super::tiles::MIN_CONNECTOR_LENGTH_METERS;
use crate::make_progress_bar;
use crate::pipeline::warning::{self, Warning};
use crate::utils::parquet::{
    get_address_line, get_binary, get_optional_f32, get_optional_string, get_string,
    get_string_if_present, get_struct, get_tags, get_u32, get_u64,
};
use anyhow::{Context, Result, ensure};
use arrow::array::{
    Array, AsArray, BooleanArray, ListArray, RecordBatch, StringArray, StructArray,
    TimestampMillisecondArray, UInt64Array,
};
use arrow::datatypes::{
    DataType, Float32Type, Float64Type, Int32Type, Int64Type, UInt16Type, UInt32Type, UInt64Type,
};
use flate2::Compression;
use flate2::write::DeflateEncoder;
use geo::{Centroid, Distance, Haversine, InteriorPoint, MapCoords, Simplify};
use geo_traits::to_geo::ToGeoGeometry;
use indicatif::MultiProgress;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{File, rename};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;
use wkb::reader::read_wkb;

/// The most rows in a block, counting copies.
const BLOCK_ROWS: usize = 32;

/// The most bytes of JSON in a block, unless one group alone is larger.
/// Bounds what one click can cost: about 11 KB deflated. See "One
/// request per click" in `docs/notes/2026-12-23-feature-details.md`.
const BLOCK_MAX_BYTES: usize = 64 * 1024;

/// A shape longer than this, in bytes of JSON, is left out; the app
/// then fetches it from the OSM API. About 1.3% of the shapes of ways
/// and relations on the planet of 2026-12-09.
const SHAPE_MAX_BYTES: usize = 2048;

/// How far a simplified shape may stray from the original, in meters.
const SHAPE_TOLERANCE_M: f64 = 0.5;

/// Meters per degree of latitude, near enough for [`SHAPE_TOLERANCE_M`].
const METERS_PER_DEGREE: f64 = 111_320.0;

/// How many closed blocks are deflated together, in parallel, before
/// they are written.
const DEFLATE_BATCH: usize = 256;

/// How many bytes of edits the external sort buffers at a time.
const SPILL_BYTES: usize = super::EXTERNAL_SORT_CHUNK_BYTES / 4;

/// Where a block's deflated data is in `details.zip`: past the entry's
/// local header, so that a reader can inflate it as raw deflate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockRef {
    pub offset: u64,
    pub length: u32,
}

impl BlockRef {
    /// Adds `detail_offset` and `detail_length`, the properties of the
    /// map features that point to their block (#1322).
    pub fn insert_into(&self, properties: &mut Map<String, Value>) {
        properties.insert(DETAIL_OFFSET.to_string(), self.offset.into());
        properties.insert(DETAIL_LENGTH.to_string(), self.length.into());
    }
}

/// The property of a map feature with where its block's deflated data
/// starts in `details.zip`; see `docs/outputs/EDITS_TILES.md`.
pub const DETAIL_OFFSET: &str = "detail_offset";

/// The property of a map feature with the length of its block's
/// deflated data in `details.zip`.
pub const DETAIL_LENGTH: &str = "detail_length";

/// The blocks of `details.zip`, by the first `fid` of each. Since rows
/// are packed in `fid` order, a row is in the last block whose first
/// `fid` isn't above its own; an edit is in the block of its first
/// source.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct DetailBlocks {
    first_fids: Vec<u64>,
    refs: Vec<BlockRef>,
}

impl DetailBlocks {
    /// The number of blocks.
    pub fn len(&self) -> usize {
        self.refs.len()
    }

    /// The block with the row `fid` of `conflated.parquet`, or `None`
    /// if `fid` is below the first block.
    pub fn of_row(&self, fid: u64) -> Option<BlockRef> {
        let i = self.first_fids.partition_point(|&first| first <= fid);
        i.checked_sub(1).map(|i| self.refs[i])
    }

    /// The block with the edit whose sources are the rows `sources`:
    /// the block of the first of them.
    pub fn of_edit(&self, sources: &[u64]) -> Option<BlockRef> {
        self.of_row(*sources.iter().min()?)
    }

    /// Blocks starting at the given `fid`s, in order; for the tests of
    /// the layers that point to them.
    #[cfg(test)]
    pub(super) fn of(blocks: &[(u64, BlockRef)]) -> Self {
        let mut result = Self::default();
        for &(first, block) in blocks {
            result.push(first, block);
        }
        result
    }

    fn push(&mut self, first_fid: u64, block: BlockRef) {
        self.first_fids.push(first_fid);
        self.refs.push(block);
    }

    /// Length of one block in the file of [`Self::write`].
    const RECORD_LEN: usize = 8 + 8 + 4;

    /// Writes the blocks to `path`: per block, its first `fid`, offset
    /// and length, little-endian, so that a rerun on a kept workdir
    /// needn't write `details.zip` again.
    fn write(&self, path: &Path) -> Result<()> {
        let mut w = BufWriter::new(File::create(path)?);
        for (first, block) in self.first_fids.iter().zip(&self.refs) {
            w.write_all(&first.to_le_bytes())?;
            w.write_all(&block.offset.to_le_bytes())?;
            w.write_all(&block.length.to_le_bytes())?;
        }
        w.flush()?;
        Ok(())
    }

    /// Reads what [`Self::write`] wrote.
    fn read(path: &Path) -> Result<DetailBlocks> {
        let mut data = Vec::new();
        File::open(path)
            .with_context(|| format!("could not open {path:?}"))?
            .read_to_end(&mut data)?;
        ensure!(
            data.len().is_multiple_of(Self::RECORD_LEN),
            "{path:?} is not a list of blocks"
        );
        let mut blocks = DetailBlocks::default();
        for record in data.as_chunks::<{ Self::RECORD_LEN }>().0 {
            let u64_at = |at: usize| u64::from_le_bytes(record[at..at + 8].try_into().unwrap());
            blocks.push(
                u64_at(0),
                BlockRef {
                    offset: u64_at(8),
                    length: u32::from_le_bytes(record[16..20].try_into().unwrap()),
                },
            );
        }
        Ok(blocks)
    }
}

/// What [`write_details`] returns.
pub struct Details {
    /// `details.zip` in the workdir.
    pub path: PathBuf,
    /// Where the blocks are, for the tiles and `edits-by-key.zip`.
    pub blocks: DetailBlocks,
}

/// Where [`write_details`] keeps the [`DetailBlocks`] of `details.zip`.
pub fn blocks_path(workdir: &Path) -> PathBuf {
    workdir.join("details.blocks")
}

/// One line of an entry: a row of `conflated.parquet`. Fields that a
/// row doesn't have are left out. Readers must ignore fields they
/// don't know.
#[derive(Debug, Serialize)]
struct Record {
    fid: u64,
    #[serde(rename = "match")]
    matching: Match,
    #[serde(skip_serializing_if = "Option::is_none")]
    atp: Option<Atp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    osm: Option<Osm>,
    #[serde(skip_serializing_if = "Option::is_none")]
    address: Option<Address>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    warnings: Vec<Warning>,
    #[serde(skip_serializing_if = "Option::is_none")]
    edit: Option<Edit>,
    /// Why the row led to no edit, as a code with `params`, the shape
    /// of a warning; see `pipeline::no_edit`.
    #[serde(skip_serializing_if = "Option::is_none")]
    no_edit: Option<Warning>,
}

#[derive(Debug, Serialize)]
struct Match {
    relation: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    rule: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    distance_m: Option<f64>,
}

#[derive(Debug, Serialize)]
struct Atp {
    spider: String,
    /// A name to show for the spider, from `spider-stats.parquet`; see
    /// `spider_stats::read_spider_names`.
    #[serde(skip_serializing_if = "Option::is_none")]
    spider_name: Option<SpiderName>,
    /// The date the spider fetched the feature, `YYYY-MM-DD`.
    fetched: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_uri: Option<String>,
    tags: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    address_line: Option<AddressLine>,
    /// For a match that led to no edit, where AllThePlaces put the
    /// feature, `[longitude, latitude]`, if that is at least
    /// [`MIN_CONNECTOR_LENGTH_METERS`] from the OpenStreetMap feature.
    /// For an edit, the tiles have it.
    #[serde(skip_serializing_if = "Option::is_none")]
    position: Option<[f64; 2]>,
}

#[derive(Debug, Serialize)]
struct AddressLine {
    text: String,
    unparsed: Vec<u32>,
}

#[derive(Debug, Serialize)]
struct Osm {
    #[serde(rename = "type")]
    osm_type: String,
    id: u64,
    version: u32,
    tags: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shape: Option<Value>,
}

#[derive(Debug, Serialize)]
struct Address {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    tags: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    context: Option<Value>,
}

/// An edit of `edits.parquet`, as the row of its first source carries
/// it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Edit {
    id: String,
    action: String,
    /// The `fid`s of its sources, in the order of `edits.parquet`.
    sources: Vec<u64>,
    proposed: Vec<Proposed>,
    /// The edit's own warnings, such as `sources_disagree`, which the
    /// rows don't have.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    warnings: Vec<Warning>,
}

/// A change of an edit, without `old` (in `osm.tags`) and `atp` (in
/// `atp.tags`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Proposed {
    key: String,
    /// The new value; null removes the tag.
    value: Option<String>,
    approved: bool,
    reason: String,
}

/// What the scans counted, for the log.
#[derive(Debug, Default)]
struct Stats {
    rows: u64,
    copies: u64,
    edits: u64,
    /// Edits whose first source already carries another edit, left out.
    edits_dropped: u64,
    shapes: u64,
    shapes_too_large: u64,
}

/// Writes `details.zip` into `workdir` from `conflated` and `edits`,
/// with names for the spiders from `spider_stats`
/// (`spider-stats.parquet`), every entry dated `modified`, the
/// pipeline's anchor timestamp; see the module docs. Says why a row
/// led to no edit by the create outcomes that `edits::make_edits`
/// wrote and the spiders it left out as `unhealthy`. Returns where the
/// blocks are, so that the tiles can point to them.
#[allow(clippy::too_many_arguments)]
pub fn write_details(
    conflated: &Path,
    edits: &Path,
    spider_stats: &Path,
    unhealthy: &BTreeSet<String>,
    modified: time::UtcDateTime,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<Details> {
    let path = workdir.join("details.zip");
    let blocks_path = blocks_path(workdir);
    let outcomes_path = create::outcomes_path(workdir);
    if super::is_current(
        &[&path, &blocks_path],
        &[conflated, edits, spider_stats, &outcomes_path],
    )? {
        return Ok(Details {
            blocks: DetailBlocks::read(&blocks_path)?,
            path,
        });
    }
    let start = Instant::now();
    let mut stats = Stats::default();
    let names = read_spider_names(spider_stats)?;
    let outcomes = CreateOutcomes::read(&outcomes_path)?;
    let modified_features = no_edit::modified_features(edits)?;
    let rules = NoEditRules {
        modified: &modified_features,
        outcomes: &outcomes,
        unhealthy,
    };
    let ctx = RecordContext {
        names: &names,
        rules: &rules,
    };

    let (sorted_edits, copied) = sort_edits(edits, workdir)?;
    let mut copies = read_copies(conflated, &copied, &ctx)?;
    stats.copies = copies.len() as u64;

    let file = File::open(conflated).with_context(|| format!("could not open {conflated:?}"))?;
    let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
    let num_rows = builder.metadata().file_metadata().num_rows() as u64;
    let progress_bar = make_progress_bar(progress, "details", num_rows, "rows");

    let mut tmp = path.clone();
    tmp.add_extension("tmp");
    let out = BufWriter::with_capacity(1 << 20, File::create(&tmp)?);
    let mut writer = BlockWriter::new(ZipWriter::new(out, DosDateTime::of(modified)));
    let mut sorted_edits = sorted_edits.peekable();
    let mut base = 0u64;
    for batch in builder.build()? {
        let batch = batch?;
        let end = base + batch.num_rows() as u64;
        // The edits whose first source is in this batch.
        let mut batch_edits: HashMap<u64, Edit> = HashMap::new();
        while let Some(next) = sorted_edits.peek() {
            match next {
                Ok(((fid, _), _)) if *fid >= end => break,
                _ => {}
            }
            let ((fid, _), edit) = sorted_edits.next().expect("peeked")?;
            ensure!(fid >= base, "edit {} has no source row {fid}", edit.id);
            match batch_edits.entry(fid) {
                std::collections::hash_map::Entry::Occupied(_) => {
                    stats.edits_dropped += 1;
                    log::warn!(
                        fid = fid,
                        edit = edit.id.as_str();
                        "details: row is the first source of more than one edit"
                    );
                }
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert(edit);
                }
            }
        }
        let rows: Vec<(String, Vec<u64>, bool, bool)> = (0..batch.num_rows())
            .into_par_iter()
            .map(|row| {
                let fid = base + row as u64;
                let edit = batch_edits.get(&fid).cloned();
                let sources = edit.as_ref().map(|e| e.sources.clone()).unwrap_or_default();
                let record = record(&batch, row, fid, edit, &ctx)
                    .with_context(|| format!("could not read row {fid}"))?;
                let shape = record.osm.as_ref().is_some_and(|o| o.shape.is_some());
                let too_large =
                    record.osm.as_ref().is_some_and(|o| o.shape.is_none()) && is_shaped(&record);
                Ok((to_line(&record)?, sources, shape, too_large))
            })
            .collect::<Result<_>>()?;
        for (i, (line, sources, shape, too_large)) in rows.into_iter().enumerate() {
            stats.shapes += u64::from(shape);
            stats.shapes_too_large += u64::from(too_large);
            stats.edits += u64::from(!sources.is_empty());
            writer.add_row(base + i as u64, line, &sources, &mut copies)?;
        }
        stats.rows += batch.num_rows() as u64;
        progress_bar.inc(batch.num_rows() as u64);
        base = end;
    }
    if let Some(next) = sorted_edits.next() {
        let ((fid, _), edit) = next?;
        anyhow::bail!("edit {} has no source row {fid}", edit.id);
    }
    let (zip, blocks, block_stats) = writer.finish()?;
    let mut out = zip.finish()?;
    out.flush()?;
    drop(out);
    blocks.write(&blocks_path)?;
    rename(&tmp, &path)?;

    progress_bar.finish_with_message(format!(
        "{} rows in {} blocks, {} edits",
        stats.rows,
        blocks.len(),
        stats.edits
    ));
    log::info!(
        elapsed_seconds = start.elapsed().as_secs_f64(),
        rows = stats.rows,
        blocks = blocks.len(),
        copies = stats.copies,
        edits = stats.edits,
        edits_dropped = stats.edits_dropped,
        shapes = stats.shapes,
        shapes_too_large = stats.shapes_too_large,
        bytes = std::fs::metadata(&path)?.len(),
        max_block_json_bytes = block_stats.max_json_bytes,
        blocks_over_cap = block_stats.over_cap;
        "details: done"
    );
    Ok(Details { path, blocks })
}

/// Whether `record` is of a way or relation, which gets a shape unless
/// it's too large.
fn is_shaped(record: &Record) -> bool {
    record.osm.as_ref().is_some_and(|o| o.osm_type != "node")
}

/// `record` as a line of JSON.
fn to_line(record: &Record) -> Result<String> {
    let mut line = serde_json::to_string(record)?;
    line.push('\n');
    Ok(line)
}

/// Reads `edits` into an external sort by first source and row, and
/// returns it, with the `fid`s of the sources to copy into their
/// first source's block: those after the first run of consecutive
/// `fid`s.
#[allow(clippy::type_complexity)]
fn sort_edits(
    edits: &Path,
    workdir: &Path,
) -> Result<(super::edits::spill::Sorted<(u64, u64), Edit>, HashSet<u64>)> {
    let file = File::open(edits).with_context(|| format!("could not open {edits:?}"))?;
    let mut spill: Spill<(u64, u64), Edit> = Spill::new(workdir, "details", SPILL_BYTES)?;
    let mut copied = HashSet::new();
    let mut seq = 0u64;
    for batch in ParquetRecordBatchReaderBuilder::try_new(file)?.build()? {
        let batch = batch?;
        let edits: Vec<Edit> = (0..batch.num_rows())
            .into_par_iter()
            .map(|row| read_edit(&batch, row).with_context(|| format!("could not read edit {row}")))
            .collect::<Result<_>>()?;
        for edit in edits {
            let mut fids: Vec<u64> = edit.sources.clone();
            fids.sort_unstable();
            fids.dedup();
            let Some(&first) = fids.first() else {
                anyhow::bail!("edit {} has no sources", edit.id);
            };
            let run = fids
                .iter()
                .enumerate()
                .take_while(|&(i, &fid)| fid == first + i as u64)
                .count();
            copied.extend(&fids[run..]);
            spill.push((first, seq), &edit)?;
            seq += 1;
        }
    }
    Ok((spill.sorted()?, copied))
}

/// The edit in `row` of a batch of `edits.parquet`.
fn read_edit(batch: &RecordBatch, row: usize) -> Result<Edit> {
    let list = |name: &str| -> Result<StructArray> {
        let list = batch
            .column_by_name(name)
            .and_then(|c| c.as_any().downcast_ref::<ListArray>())
            .with_context(|| format!("{name} is not a list"))?;
        let values = list.value(row);
        Ok(values
            .as_any()
            .downcast_ref::<StructArray>()
            .with_context(|| format!("{name} is not a list of structs"))?
            .clone())
    };
    let sources = list("sources")?;
    let fids = sources
        .column_by_name("fid")
        .and_then(|c| c.as_any().downcast_ref::<UInt64Array>())
        .context("sources.fid is not UInt64")?;
    let changes = list("changes")?;
    let strings = |name: &str| -> Result<&StringArray> {
        changes
            .column_by_name(name)
            .and_then(|c| c.as_any().downcast_ref::<StringArray>())
            .with_context(|| format!("changes.{name} is not a string"))
    };
    let (key, new, reason) = (strings("key")?, strings("new")?, strings("reason")?);
    let approved = changes
        .column_by_name("approved")
        .and_then(|c| c.as_any().downcast_ref::<BooleanArray>());
    let proposed = (0..changes.len())
        .map(|i| Proposed {
            key: key.value(i).to_string(),
            value: new.is_valid(i).then(|| new.value(i).to_string()),
            // As the app takes a file from before `approved`.
            approved: approved.is_none_or(|a| a.is_null(i) || a.value(i)),
            reason: reason.value(i).to_string(),
        })
        .collect();
    Ok(Edit {
        id: get_string(batch, "id", row)?,
        action: get_string(batch, "action", row)?,
        sources: fids.values().to_vec(),
        proposed,
        warnings: warning::read_if_present(batch, row)?,
    })
}

/// The lines of the rows `fids` of `conflated`, without edits.
fn read_copies(
    conflated: &Path,
    fids: &HashSet<u64>,
    ctx: &RecordContext,
) -> Result<HashMap<u64, String>> {
    let mut copies = HashMap::new();
    if fids.is_empty() {
        return Ok(copies);
    }
    let file = File::open(conflated).with_context(|| format!("could not open {conflated:?}"))?;
    let mut base = 0u64;
    for batch in ParquetRecordBatchReaderBuilder::try_new(file)?.build()? {
        let batch = batch?;
        let end = base + batch.num_rows() as u64;
        let lines: Vec<(u64, String)> = (base..end)
            .into_par_iter()
            .filter(|fid| fids.contains(fid))
            .map(|fid| {
                let record = record(&batch, (fid - base) as usize, fid, None, ctx)
                    .with_context(|| format!("could not read row {fid}"))?;
                Ok((fid, to_line(&record)?))
            })
            .collect::<Result<_>>()?;
        copies.extend(lines);
        base = end;
    }
    Ok(copies)
}

/// What a record needs beyond its row.
struct RecordContext<'a> {
    /// Names for the spiders.
    names: &'a HashMap<String, SpiderName>,
    /// Why a row led to no edit.
    rules: &'a NoEditRules<'a>,
}

/// The record of `row` of a batch of `conflated.parquet`, at `fid`.
fn record(
    batch: &RecordBatch,
    row: usize,
    fid: u64,
    edit: Option<Edit>,
    ctx: &RecordContext,
) -> Result<Record> {
    let no_edit = match edit {
        Some(_) => None,
        None => ctx.rules.of_row(batch, row, fid)?,
    };
    let matching = get_struct(batch, "match")?;
    let evidence = get_struct(matching, "evidence")?;
    let round_dm = |d: f32| (f64::from(d) * 10.0).round() / 10.0;
    let mut atp = atp(batch, row, ctx.names)?;
    if let (Some(atp), Some(no_edit)) = (&mut atp, &no_edit)
        && no_edit.matched
    {
        atp.position = distant_atp_position(batch, row)?;
    }
    Ok(Record {
        fid,
        matching: Match {
            relation: get_string(matching, "relation", row)?,
            rule: get_optional_string(evidence, "rule", row)?,
            distance_m: get_optional_f32(evidence, "distance_m", row)?.map(round_dm),
        },
        atp,
        osm: osm(batch, row)?,
        address: address(batch, row)?,
        warnings: warning::read_if_present(batch, row)?,
        edit,
        no_edit: no_edit.map(|n| Warning::new(n.reason.as_str(), n.params)),
    })
}

/// Where AllThePlaces put the feature of a matched `row` (the centroid
/// of `atp_geometry`), if that is at least
/// [`MIN_CONNECTOR_LENGTH_METERS`] from where the map draws it, on the
/// OpenStreetMap feature.
fn distant_atp_position(batch: &RecordBatch, row: usize) -> Result<Option<[f64; 2]>> {
    let geometry = |name: &str| -> Result<Option<geo::Geometry<f64>>> {
        Ok(read_wkb(&get_binary(batch, name, row)?)
            .ok()
            .map(|g| g.to_geometry()))
    };
    let atp = geometry("atp_geometry")?.and_then(|g| g.centroid());
    let osm = geometry("osm_geometry")?.and_then(|g| g.interior_point());
    Ok(atp
        .map(round_point)
        .zip(osm.map(round_point))
        .filter(|&(atp, osm)| Haversine.distance(atp, osm) >= MIN_CONNECTOR_LENGTH_METERS)
        .map(|(atp, _)| [atp.x(), atp.y()]))
}

fn atp(
    batch: &RecordBatch,
    row: usize,
    names: &HashMap<String, SpiderName>,
) -> Result<Option<Atp>> {
    let atp = get_struct(batch, "atp")?;
    if atp.is_null(row) {
        return Ok(None);
    }
    let fetched = get_struct(atp, "fetched")?;
    let millis = fetched
        .column_by_name("timestamp")
        .and_then(|c| c.as_any().downcast_ref::<TimestampMillisecondArray>())
        .context("atp.fetched.timestamp is not a timestamp")?
        .value(row);
    let date = time::UtcDateTime::from_unix_timestamp(millis.div_euclid(1000))
        .with_context(|| format!("timestamp {millis} out of range"))?
        .date()
        .to_string();
    let spider = get_string(fetched, "spider", row)?;
    Ok(Some(Atp {
        spider_name: names.get(&spider).cloned(),
        spider,
        fetched: date,
        source_uri: get_string_if_present(fetched, "source_uri", row)?,
        tags: get_tags(atp, "tags", row)?.into_iter().collect(),
        address_line: get_address_line(atp, row)?.map(|line| AddressLine {
            text: line.text,
            unparsed: line.unparsed,
        }),
        position: None,
    }))
}

fn osm(batch: &RecordBatch, row: usize) -> Result<Option<Osm>> {
    let osm = get_struct(batch, "osm")?;
    if osm.is_null(row) {
        return Ok(None);
    }
    let osm_type = get_string(osm, "type", row)?;
    let shape = if osm_type == "node" {
        None
    } else {
        shape(&get_binary(batch, "osm_geometry", row)?)?
    };
    Ok(Some(Osm {
        id: get_u64(osm, "id", row)?,
        version: get_u32(get_struct(osm, "modified")?, "version", row)?,
        tags: get_tags(osm, "tags", row)?.into_iter().collect(),
        osm_type,
        shape,
    }))
}

fn address(batch: &RecordBatch, row: usize) -> Result<Option<Address>> {
    let Some(address) = batch.column_by_name("address") else {
        return Ok(None);
    };
    let address = address
        .as_any()
        .downcast_ref::<StructArray>()
        .context("address is not a struct")?;
    if address.is_null(row) {
        return Ok(None);
    }
    let tags: BTreeMap<String, String> = get_tags(address, "tags", row)?.into_iter().collect();
    let context = address
        .column_by_name("context")
        .and_then(|c| to_json(c.as_ref(), row));
    if tags.is_empty() && context.is_none() {
        return Ok(None);
    }
    Ok(Some(Address { tags, context }))
}

/// The value at `row` of `array` as JSON, for the address context,
/// which will grow
/// ([brawer/osmdiffs#1324](https://github.com/brawer/osmdiffs/issues/1324)):
/// a struct as an object without its null fields, a map with string
/// keys as an object, `None` if null or of a type it doesn't know.
fn to_json(array: &dyn Array, row: usize) -> Option<Value> {
    if array.is_null(row) {
        return None;
    }
    Some(match array.data_type() {
        DataType::Struct(fields) => {
            let array = array.as_struct();
            let mut object = Map::new();
            for (field, column) in fields.iter().zip(array.columns()) {
                if let Some(value) = to_json(column.as_ref(), row) {
                    object.insert(field.name().clone(), value);
                }
            }
            Value::Object(object)
        }
        DataType::Map(..) => {
            let entries = array.as_map().value(row);
            let keys = entries.column(0).as_string_opt::<i32>()?;
            let mut object = Map::new();
            for (i, key) in keys.iter().enumerate() {
                if let (Some(key), Some(value)) = (key, to_json(entries.column(1).as_ref(), i)) {
                    object.insert(key.to_string(), value);
                }
            }
            Value::Object(object)
        }
        DataType::List(..) => {
            let items = array.as_list::<i32>().value(row);
            Value::Array(
                (0..items.len())
                    .filter_map(|i| to_json(items.as_ref(), i))
                    .collect(),
            )
        }
        DataType::Utf8 => Value::from(array.as_string::<i32>().value(row)),
        DataType::Boolean => Value::from(array.as_boolean().value(row)),
        DataType::UInt16 => Value::from(array.as_primitive::<UInt16Type>().value(row)),
        DataType::UInt32 => Value::from(array.as_primitive::<UInt32Type>().value(row)),
        DataType::UInt64 => Value::from(array.as_primitive::<UInt64Type>().value(row)),
        DataType::Int32 => Value::from(array.as_primitive::<Int32Type>().value(row)),
        DataType::Int64 => Value::from(array.as_primitive::<Int64Type>().value(row)),
        DataType::Float32 => Value::from(f64::from(array.as_primitive::<Float32Type>().value(row))),
        DataType::Float64 => Value::from(array.as_primitive::<Float64Type>().value(row)),
        _ => return None,
    })
}

/// The GeoJSON of `wkb`, a way's or relation's shape, simplified to
/// [`SHAPE_TOLERANCE_M`] and rounded to 1e-7 degrees; `None` if longer
/// than [`SHAPE_MAX_BYTES`] of JSON, or empty.
fn shape(wkb: &[u8]) -> Result<Option<Value>> {
    let geometry = read_wkb(wkb)
        .context("could not decode osm_geometry")?
        .to_geometry();
    let Some(geometry) = simplify(&geometry) else {
        return Ok(None);
    };
    let geometry = geometry.map_coords(|c| geo::Coord {
        x: (c.x * 1e7).round() / 1e7,
        y: (c.y * 1e7).round() / 1e7,
    });
    let json = serde_json::to_value(geojson::Geometry::from(&geometry))?;
    if json.to_string().len() > SHAPE_MAX_BYTES {
        return Ok(None);
    }
    Ok(Some(json))
}

/// `geometry` simplified so that no point moves more than
/// [`SHAPE_TOLERANCE_M`], with Douglas–Peucker on coordinates whose
/// longitude is scaled by the cosine of the latitude, so that the
/// tolerance is about the same in all directions. A shape whose rings
/// would collapse keeps every point. `None` if it has no coordinates.
fn simplify(geometry: &geo::Geometry<f64>) -> Option<geo::Geometry<f64>> {
    use geo::{CoordsIter, Geometry};
    let lat = geometry.coords_iter().next()?.y;
    let scale = lat.to_radians().cos().max(0.01);
    let to_local = |c: geo::Coord<f64>| geo::Coord {
        x: c.x * scale,
        y: c.y,
    };
    let to_degrees = |c: geo::Coord<f64>| geo::Coord {
        x: c.x / scale,
        y: c.y,
    };
    let epsilon = SHAPE_TOLERANCE_M / METERS_PER_DEGREE;
    let rings_ok = |polygon: &geo::Polygon<f64>| {
        std::iter::once(polygon.exterior())
            .chain(polygon.interiors())
            .all(|ring| ring.0.len() >= 4)
    };
    let local = geometry.map_coords(to_local);
    let simplified = match &local {
        Geometry::LineString(g) => Geometry::LineString(g.simplify(epsilon)),
        Geometry::MultiLineString(g) => Geometry::MultiLineString(g.simplify(epsilon)),
        Geometry::Polygon(g) => {
            let s = g.simplify(epsilon);
            if !rings_ok(&s) {
                return Some(geometry.clone());
            }
            Geometry::Polygon(s)
        }
        Geometry::MultiPolygon(g) => {
            let s = g.simplify(epsilon);
            if s.0.len() != g.0.len() || !s.0.iter().all(rings_ok) {
                return Some(geometry.clone());
            }
            Geometry::MultiPolygon(s)
        }
        _ => return Some(geometry.clone()),
    };
    Some(simplified.map_coords(to_degrees))
}

/// Rows in `fid` order that are never split: an edit's sources, or a
/// row of its own.
struct Group {
    /// The first `fid`.
    first: u64,
    /// The `fid` after the last row of the run.
    next: u64,
    lines: Vec<String>,
    /// The sources of the edits of the group's rows.
    members: BTreeSet<u64>,
}

/// What [`BlockWriter`] measured.
#[derive(Debug, Default)]
struct BlockStats {
    max_json_bytes: usize,
    /// Blocks over [`BLOCK_MAX_BYTES`], with a group that alone is.
    over_cap: u64,
}

/// Packs rows into blocks and writes them to a [`ZipWriter`].
struct BlockWriter<W: Write> {
    zip: ZipWriter<W>,
    group: Option<Group>,
    /// The block being filled: its first `fid`, lines and bytes.
    block: Option<(u64, Vec<String>, usize)>,
    /// Closed blocks, waiting to be deflated.
    closed: Vec<(u64, Vec<String>)>,
    blocks: DetailBlocks,
    stats: BlockStats,
}

impl<W: Write> BlockWriter<W> {
    fn new(zip: ZipWriter<W>) -> Self {
        BlockWriter {
            zip,
            group: None,
            block: None,
            closed: Vec::new(),
            blocks: DetailBlocks::default(),
            stats: BlockStats::default(),
        }
    }

    /// Adds the row `fid`, the next in `fid` order, as JSON `line`.
    /// `sources` are those of the edit in `line`, if any; `copies` the
    /// lines of the rows to copy into the block of their edit's first
    /// source, which it takes from there.
    fn add_row(
        &mut self,
        fid: u64,
        line: String,
        sources: &[u64],
        copies: &mut HashMap<u64, String>,
    ) -> Result<()> {
        if let Some(group) = &mut self.group {
            if group.next == fid && group.members.contains(&fid) {
                group.lines.push(line);
                group.members.extend(sources);
                group.next += 1;
                return Ok(());
            }
            let group = self.group.take().expect("checked");
            self.add_group(group, copies)?;
        }
        self.group = Some(Group {
            first: fid,
            next: fid + 1,
            lines: vec![line],
            members: sources.iter().copied().collect(),
        });
        Ok(())
    }

    /// Adds `group`, with copies of the sources outside its run.
    fn add_group(&mut self, mut group: Group, copies: &mut HashMap<u64, String>) -> Result<()> {
        for &fid in &group.members {
            if (group.first..group.next).contains(&fid) {
                continue;
            }
            ensure!(fid > group.first, "source {fid} comes before its group");
            let line = copies
                .remove(&fid)
                .with_context(|| format!("no copy of row {fid}"))?;
            group.lines.push(line);
        }
        let bytes: usize = group.lines.iter().map(String::len).sum();
        if let Some((_, lines, block_bytes)) = &self.block
            && (lines.len() + group.lines.len() > BLOCK_ROWS
                || *block_bytes + bytes > BLOCK_MAX_BYTES)
        {
            self.close_block()?;
        }
        let (_, lines, block_bytes) = self
            .block
            .get_or_insert_with(|| (group.first, Vec::new(), 0));
        lines.append(&mut group.lines);
        *block_bytes += bytes;
        if lines.len() >= BLOCK_ROWS {
            self.close_block()?;
        }
        Ok(())
    }

    fn close_block(&mut self) -> Result<()> {
        let Some((first, lines, bytes)) = self.block.take() else {
            return Ok(());
        };
        self.stats.max_json_bytes = self.stats.max_json_bytes.max(bytes);
        self.stats.over_cap += u64::from(bytes > BLOCK_MAX_BYTES);
        self.closed.push((first, lines));
        if self.closed.len() >= DEFLATE_BATCH {
            self.flush()?;
        }
        Ok(())
    }

    /// Deflates the closed blocks in parallel, and writes them.
    fn flush(&mut self) -> Result<()> {
        let deflated: Vec<(u64, Deflated)> = std::mem::take(&mut self.closed)
            .into_par_iter()
            .map(|(first, lines)| Ok((first, Deflated::of(&lines.concat())?)))
            .collect::<Result<_>>()?;
        for (first, block) in deflated {
            let name = entry_name(first);
            let offset = self.zip.add(&name, &block)?;
            let length = u32::try_from(block.data.len()).context("block too large")?;
            self.blocks.push(first, BlockRef { offset, length });
        }
        Ok(())
    }

    /// Writes what's left, and returns the ZIP writer to finish, with
    /// the blocks.
    fn finish(mut self) -> Result<(ZipWriter<W>, DetailBlocks, BlockStats)> {
        let mut copies = HashMap::new();
        if let Some(group) = self.group.take() {
            // Copies come after their group, so none can be left.
            ensure!(
                group.members.iter().all(|&m| m < group.next),
                "the last group has sources after the last row"
            );
            self.add_group(group, &mut copies)?;
        }
        self.close_block()?;
        self.flush()?;
        Ok((self.zip, self.blocks, self.stats))
    }
}

/// The name of the entry of the block whose first row is `fid`: the
/// `fid` in ten digits, so that the entries list in `fid` order.
fn entry_name(fid: u64) -> String {
    format!("{fid:010}.jsonl")
}

/// A deflated entry.
struct Deflated {
    data: Vec<u8>,
    crc32: u32,
    inflated_len: u64,
}

impl Deflated {
    fn of(text: &str) -> Result<Deflated> {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
        encoder.write_all(text.as_bytes())?;
        let mut crc = flate2::Crc::new();
        crc.update(text.as_bytes());
        Ok(Deflated {
            data: encoder.finish()?,
            crc32: crc.sum(),
            inflated_len: text.len() as u64,
        })
    }
}

/// Length of a local file header without its name and extra field.
const LOCAL_HEADER_LEN: u64 = 30;

/// ZIP's marker for a size, offset or count that is in the ZIP64 fields
/// instead.
const ZIP64_U32: u32 = u32::MAX;
const ZIP64_U16: u16 = u16::MAX;

/// "Version needed to extract" for ZIP64 (4.5), and for deflate (2.0).
const VERSION_ZIP64: u16 = 45;
const VERSION_DEFLATE: u16 = 20;

/// Writes a ZIP64 archive of deflated entries, each with its sizes in
/// its local header, as `docs/outputs/DETAILS.md` describes.
struct ZipWriter<W: Write> {
    w: W,
    offset: u64,
    central: Vec<u8>,
    entries: u64,
    modified: DosDateTime,
}

impl<W: Write> ZipWriter<W> {
    fn new(w: W, modified: DosDateTime) -> Self {
        ZipWriter {
            w,
            offset: 0,
            central: Vec::new(),
            entries: 0,
            modified,
        }
    }

    /// Writes an entry, and returns where its data starts.
    fn add(&mut self, name: &str, entry: &Deflated) -> Result<u64> {
        let data_len = u32::try_from(entry.data.len()).context("entry too large")?;
        let inflated_len = u32::try_from(entry.inflated_len).context("entry too large")?;
        ensure!(
            data_len < ZIP64_U32 && inflated_len < ZIP64_U32,
            "entry too large"
        );
        let name_len = u16::try_from(name.len())?;
        let header_offset = self.offset;

        let mut local = Vec::with_capacity(LOCAL_HEADER_LEN as usize + name.len());
        local.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        local.extend_from_slice(&VERSION_DEFLATE.to_le_bytes());
        self.common(&mut local, entry.crc32, data_len, inflated_len, name_len);
        local.extend_from_slice(&0u16.to_le_bytes()); // extra field length
        local.extend_from_slice(name.as_bytes());
        self.w.write_all(&local)?;
        self.w.write_all(&entry.data)?;
        let data_offset = header_offset + local.len() as u64;
        self.offset = data_offset + u64::from(data_len);

        // Past 4 GiB, the header's offset goes into a ZIP64 extra field.
        let zip64 = header_offset >= u64::from(ZIP64_U32);
        let c = &mut self.central;
        c.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        c.extend_from_slice(&VERSION_ZIP64.to_le_bytes()); // version made by
        let version = if zip64 {
            VERSION_ZIP64
        } else {
            VERSION_DEFLATE
        };
        c.extend_from_slice(&version.to_le_bytes());
        let mut common = Vec::new();
        self.common(&mut common, entry.crc32, data_len, inflated_len, name_len);
        let c = &mut self.central;
        c.extend_from_slice(&common);
        c.extend_from_slice(&(if zip64 { 12u16 } else { 0 }).to_le_bytes()); // extra
        c.extend_from_slice(&0u16.to_le_bytes()); // comment length
        c.extend_from_slice(&0u16.to_le_bytes()); // disk number
        c.extend_from_slice(&0u16.to_le_bytes()); // internal attributes
        c.extend_from_slice(&0u32.to_le_bytes()); // external attributes
        let offset32 = if zip64 {
            ZIP64_U32
        } else {
            header_offset as u32
        };
        c.extend_from_slice(&offset32.to_le_bytes());
        c.extend_from_slice(name.as_bytes());
        if zip64 {
            c.extend_from_slice(&1u16.to_le_bytes()); // ZIP64 extended information
            c.extend_from_slice(&8u16.to_le_bytes());
            c.extend_from_slice(&header_offset.to_le_bytes());
        }
        self.entries += 1;
        Ok(data_offset)
    }

    /// The fields that local and central headers share, from the flags
    /// to the file name length.
    fn common(&self, buf: &mut Vec<u8>, crc32: u32, data_len: u32, inflated: u32, name_len: u16) {
        buf.extend_from_slice(&0x0800u16.to_le_bytes()); // flags: UTF-8 names
        buf.extend_from_slice(&8u16.to_le_bytes()); // deflate
        buf.extend_from_slice(&self.modified.time.to_le_bytes());
        buf.extend_from_slice(&self.modified.date.to_le_bytes());
        buf.extend_from_slice(&crc32.to_le_bytes());
        buf.extend_from_slice(&data_len.to_le_bytes());
        buf.extend_from_slice(&inflated.to_le_bytes());
        buf.extend_from_slice(&name_len.to_le_bytes());
    }

    /// Writes the central directory, the ZIP64 end of central directory
    /// record and its locator, and the end of central directory record,
    /// and returns the writer.
    fn finish(mut self) -> Result<W> {
        let central_offset = self.offset;
        let central_len = self.central.len() as u64;
        self.w.write_all(&self.central)?;
        let zip64_end_offset = central_offset + central_len;

        let mut end = Vec::with_capacity(56 + 20 + 22);
        end.extend_from_slice(&0x0606_4b50u32.to_le_bytes());
        end.extend_from_slice(&44u64.to_le_bytes()); // size of the rest
        end.extend_from_slice(&VERSION_ZIP64.to_le_bytes()); // made by
        end.extend_from_slice(&VERSION_ZIP64.to_le_bytes()); // needed
        end.extend_from_slice(&0u32.to_le_bytes()); // this disk
        end.extend_from_slice(&0u32.to_le_bytes()); // disk of central directory
        end.extend_from_slice(&self.entries.to_le_bytes());
        end.extend_from_slice(&self.entries.to_le_bytes());
        end.extend_from_slice(&central_len.to_le_bytes());
        end.extend_from_slice(&central_offset.to_le_bytes());

        end.extend_from_slice(&0x0706_4b50u32.to_le_bytes());
        end.extend_from_slice(&0u32.to_le_bytes()); // disk of the ZIP64 record
        end.extend_from_slice(&zip64_end_offset.to_le_bytes());
        end.extend_from_slice(&1u32.to_le_bytes()); // number of disks

        let entries16 = u16::try_from(self.entries).unwrap_or(ZIP64_U16);
        let clamp32 = |v: u64| u32::try_from(v).unwrap_or(ZIP64_U32);
        end.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        end.extend_from_slice(&0u16.to_le_bytes()); // this disk
        end.extend_from_slice(&0u16.to_le_bytes()); // disk of central directory
        end.extend_from_slice(&entries16.to_le_bytes());
        end.extend_from_slice(&entries16.to_le_bytes());
        end.extend_from_slice(&clamp32(central_len).to_le_bytes());
        end.extend_from_slice(&clamp32(central_offset).to_le_bytes());
        end.extend_from_slice(&0u16.to_le_bytes()); // comment length
        self.w.write_all(&end)?;
        Ok(self.w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::DeflateDecoder;

    fn inflate(data: &[u8]) -> Result<String> {
        let mut out = String::new();
        DeflateDecoder::new(data).read_to_string(&mut out)?;
        Ok(out)
    }

    fn modified() -> DosDateTime {
        DosDateTime::of(time::UtcDateTime::from_unix_timestamp(1_795_395_723).unwrap())
    }

    fn line(fid: u64, edit: Option<&str>, padding: usize) -> String {
        let mut value = serde_json::json!({"fid": fid, "pad": "x".repeat(padding)});
        if let Some(id) = edit {
            value["edit"] = serde_json::json!({"id": id});
        }
        format!("{value}\n")
    }

    /// Packs rows `0..n` into a ZIP, where `edits` gives the sources of
    /// each edit, and `padding` the bytes of a row; returns the ZIP and
    /// its blocks.
    fn pack(
        n: u64,
        edits: &[&[u64]],
        padding: impl Fn(u64) -> usize,
    ) -> Result<(Vec<u8>, DetailBlocks)> {
        let first: HashMap<u64, &[u64]> = edits
            .iter()
            .map(|sources| (*sources.iter().min().unwrap(), *sources))
            .collect();
        let mut copies = HashMap::new();
        for sources in edits {
            let mut fids = sources.to_vec();
            fids.sort_unstable();
            let run = fids
                .iter()
                .enumerate()
                .take_while(|&(i, &f)| f == fids[0] + i as u64)
                .count();
            for &fid in &fids[run..] {
                copies.insert(fid, line(fid, None, padding(fid)));
            }
        }
        let mut writer = BlockWriter::new(ZipWriter::new(Vec::new(), modified()));
        for fid in 0..n {
            let sources = first.get(&fid).copied().unwrap_or(&[]);
            let edit = (!sources.is_empty()).then(|| format!("e{fid}"));
            writer.add_row(
                fid,
                line(fid, edit.as_deref(), padding(fid)),
                sources,
                &mut copies,
            )?;
        }
        let (zip, blocks, _) = writer.finish()?;
        Ok((zip.finish()?, blocks))
    }

    /// The `fid`s and edits in the block at `block`, inflated as raw
    /// deflate.
    fn block(zip: &[u8], block: BlockRef) -> Result<(Vec<u64>, Vec<String>)> {
        let start = block.offset as usize;
        let text = inflate(&zip[start..start + block.length as usize])?;
        let mut fids = Vec::new();
        let mut edits = Vec::new();
        for line in text.lines() {
            let value: Value = serde_json::from_str(line)?;
            fids.push(value["fid"].as_u64().unwrap());
            if let Some(id) = value["edit"]["id"].as_str() {
                edits.push(id.to_string());
            }
        }
        Ok((fids, edits))
    }

    /// Reads `zip` with `piz`, which checks the CRC-32 of every entry,
    /// and returns the names and texts of its entries.
    fn read_zip(zip: &[u8]) -> Result<Vec<(String, String)>> {
        let archive = piz::ZipArchive::new(zip)?;
        archive
            .entries()
            .iter()
            .map(|entry| {
                let mut text = String::new();
                archive.read(entry)?.read_to_string(&mut text)?;
                Ok((entry.path.to_string(), text))
            })
            .collect()
    }

    #[test]
    fn packs_rows_into_blocks_of_32() -> Result<()> {
        let (zip, blocks) = pack(70, &[], |_| 10)?;
        assert_eq!(blocks.len(), 3);
        let entries = read_zip(&zip)?;
        let names: Vec<&str> = entries.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            ["0000000000.jsonl", "0000000032.jsonl", "0000000064.jsonl"]
        );
        for fid in 0..70 {
            let (fids, _) = block(&zip, blocks.of_row(fid).unwrap())?;
            assert!(fids.contains(&fid), "{fid} not in {fids:?}");
        }
        let (fids, _) = block(&zip, blocks.of_row(69).unwrap())?;
        assert_eq!(fids, (64..70).collect::<Vec<_>>());
        // What `piz` read is what the offsets point to.
        for (i, (_, text)) in entries.iter().enumerate() {
            let b = blocks.refs[i];
            let start = b.offset as usize;
            assert_eq!(&inflate(&zip[start..start + b.length as usize])?, text);
        }
        Ok(())
    }

    #[test]
    fn never_splits_an_edit() -> Result<()> {
        // Rows 30 to 33 are the sources of one edit, which would cross
        // the boundary at 32.
        let (zip, blocks) = pack(40, &[&[31, 30, 32, 33]], |_| 10)?;
        let (fids, edits) = block(&zip, blocks.of_edit(&[31, 30, 32, 33]).unwrap())?;
        assert_eq!(fids, (30..40).collect::<Vec<_>>());
        assert_eq!(edits, ["e30"]);
        let (fids, _) = block(&zip, blocks.of_row(29).unwrap())?;
        assert_eq!(fids, (0..30).collect::<Vec<_>>());
        for fid in 30..34 {
            assert_eq!(blocks.of_row(fid), blocks.of_edit(&[30]));
        }
        Ok(())
    }

    #[test]
    fn copies_sources_that_are_not_consecutive() -> Result<()> {
        // An edit of rows 3, 4 and 50: 50 is copied into the block of 3.
        let (zip, blocks) = pack(60, &[&[3, 50, 4]], |_| 10)?;
        let (fids, edits) = block(&zip, blocks.of_edit(&[3, 50, 4]).unwrap())?;
        assert_eq!(edits, ["e3"]);
        assert!(
            fids.contains(&3) && fids.contains(&4) && fids.contains(&50),
            "{fids:?}"
        );
        // The copy counts as a row of the block.
        assert_eq!(fids.len(), 32);
        assert!(!fids.contains(&31), "{fids:?}");
        // Row 50 is in its own block too.
        let (fids, _) = block(&zip, blocks.of_row(50).unwrap())?;
        assert!(fids.contains(&50));
        assert_ne!(blocks.of_row(50), blocks.of_row(3));
        for fid in 0..60 {
            let (fids, _) = block(&zip, blocks.of_row(fid).unwrap())?;
            assert!(fids.contains(&fid), "{fid} not in {fids:?}");
        }
        Ok(())
    }

    #[test]
    fn closes_blocks_at_the_byte_cap() -> Result<()> {
        // Rows of 20 KB: three fit under 64 KB, a fourth doesn't. Row
        // 20 alone is over the cap and gets a block of its own.
        let (zip, blocks) = pack(30, &[], |fid| if fid == 20 { 70_000 } else { 20_000 })?;
        let (fids, _) = block(&zip, blocks.of_row(0).unwrap())?;
        assert_eq!(fids, (0..3).collect::<Vec<_>>());
        let (fids, _) = block(&zip, blocks.of_row(20).unwrap())?;
        assert_eq!(fids, [20]);
        let (fids, _) = block(&zip, blocks.of_row(21).unwrap())?;
        assert_eq!(fids[0], 21);
        read_zip(&zip)?;
        Ok(())
    }

    #[test]
    fn writes_zip64_for_many_entries() -> Result<()> {
        // More entries than plain ZIP can count.
        let mut zip = ZipWriter::new(Vec::new(), modified());
        let entry = Deflated::of("{}\n")?;
        let n = u64::from(u16::MAX) + 10;
        for i in 0..n {
            zip.add(&entry_name(i), &entry)?;
        }
        let zip = zip.finish()?;
        let end = zip.len() - 22;
        assert_eq!(u16::from_le_bytes([zip[end + 10], zip[end + 11]]), u16::MAX);
        let archive = piz::ZipArchive::new(&zip)?;
        assert_eq!(archive.entries().len() as u64, n);
        // The sizes are in the local header, not in a data descriptor.
        assert_eq!(u16::from_le_bytes([zip[6], zip[7]]) & 0x0008, 0);
        assert_eq!(
            u32::from_le_bytes(zip[18..22].try_into()?) as usize,
            entry.data.len()
        );
        Ok(())
    }

    #[test]
    fn unzip_accepts_the_archive() -> Result<()> {
        let Ok(output) = std::process::Command::new("unzip").arg("-v").output() else {
            return Ok(()); // no unzip here; `piz` checks the archive above
        };
        if !output.status.success() {
            return Ok(());
        }
        let dir = tempfile::tempdir()?;
        let (zip, _) = pack(100, &[&[3, 50, 4]], |_| 10)?;
        let path = dir.path().join("details.zip");
        std::fs::write(&path, zip)?;
        let output = std::process::Command::new("unzip")
            .arg("-t")
            .arg(&path)
            .output()?;
        assert!(
            output.status.success(),
            "unzip -t: {}",
            String::from_utf8_lossy(&output.stdout)
        );
        Ok(())
    }

    #[test]
    fn blocks_round_trip() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (_, blocks) = pack(70, &[], |_| 10)?;
        let path = blocks_path(dir.path());
        blocks.write(&path)?;
        assert_eq!(DetailBlocks::read(&path)?, blocks);
        Ok(())
    }

    #[test]
    fn simplifies_shapes() -> Result<()> {
        // A way along a parallel at 60° north, with a point 0.2 m off
        // the line, which goes, and one 2 m off, which stays.
        let off = |m: f64| m / METERS_PER_DEGREE;
        let line = geo::Geometry::LineString(geo::LineString::from(vec![
            (8.0, 60.0),
            (8.001, 60.0 + off(0.2)),
            (8.002, 60.0),
            (8.003, 60.0 + off(2.0)),
            (8.004, 60.0),
        ]));
        let simplified = simplify(&line).unwrap();
        let geo::Geometry::LineString(simplified) = simplified else {
            panic!("not a line");
        };
        assert_eq!(simplified.0.len(), 4);

        // A tiny square keeps its corners rather than collapsing.
        let square = geo::Geometry::Polygon(geo::Polygon::new(
            geo::LineString::from(vec![
                (8.0, 47.0),
                (8.000001, 47.0),
                (8.000001, 47.000001),
                (8.0, 47.0),
            ]),
            vec![],
        ));
        assert_eq!(simplify(&square).unwrap(), square);
        Ok(())
    }

    #[test]
    fn leaves_out_large_shapes() -> Result<()> {
        let wkb = |geometry: &geo::Geometry<f64>| -> Result<Vec<u8>> {
            let mut out = Vec::new();
            wkb::writer::write_geometry(&mut out, geometry, &Default::default())?;
            Ok(out)
        };
        let small = geo::Geometry::LineString(geo::LineString::from(vec![
            (8.123456789, 47.1),
            (8.2, 47.2),
        ]));
        assert_eq!(
            shape(&wkb(&small)?)?,
            Some(serde_json::json!({
                "type": "LineString",
                "coordinates": [[8.1234568, 47.1], [8.2, 47.2]]
            }))
        );
        // A zigzag that no simplification thins out.
        let zigzag: Vec<(f64, f64)> = (0..200)
            .map(|i| (8.0 + f64::from(i) * 1e-4, 47.0 + f64::from(i % 2) * 1e-4))
            .collect();
        let large = geo::Geometry::LineString(geo::LineString::from(zigzag));
        assert_eq!(shape(&wkb(&large)?)?, None);
        Ok(())
    }

    #[test]
    fn context_to_json() -> Result<()> {
        use arrow::array::{ArrayRef, BooleanArray, StringArray};
        use arrow::datatypes::Field;
        use std::sync::Arc;
        let code: ArrayRef = Arc::new(StringArray::from(vec![Some("CH"), None]));
        let qid: ArrayRef = Arc::new(StringArray::from(vec![None, Some("Q39")]));
        let near: ArrayRef = Arc::new(BooleanArray::from(vec![false, true]));
        let country = StructArray::from(vec![
            (Arc::new(Field::new("code", DataType::Utf8, true)), code),
            (
                Arc::new(Field::new("wikidata_id", DataType::Utf8, true)),
                qid,
            ),
            (
                Arc::new(Field::new("near_border", DataType::Boolean, false)),
                near,
            ),
        ]);
        let context = StructArray::from(vec![(
            Arc::new(Field::new("country", country.data_type().clone(), true)),
            Arc::new(country) as ArrayRef,
        )]);
        assert_eq!(
            to_json(&context, 0),
            Some(serde_json::json!({"country": {"code": "CH", "near_border": false}}))
        );
        assert_eq!(
            to_json(&context, 1),
            Some(serde_json::json!({"country": {"wikidata_id": "Q39", "near_border": true}}))
        );
        // A map, such as a city's names, is an object.
        let mut names = arrow::array::MapBuilder::new(
            None,
            arrow::array::StringBuilder::new(),
            arrow::array::StringBuilder::new(),
        );
        for (lang, name) in [("de", "Biel"), ("fr", "Bienne")] {
            names.keys().append_value(lang);
            names.values().append_value(name);
        }
        names.append(true)?;
        names.append(true)?;
        names.append(false)?;
        let names = names.finish();
        assert_eq!(
            to_json(&names, 0),
            Some(serde_json::json!({"de": "Biel", "fr": "Bienne"}))
        );
        assert_eq!(to_json(&names, 1), Some(serde_json::json!({})));
        assert_eq!(to_json(&names, 2), None);
        // A list, such as the official languages, is an array.
        let mut languages = arrow::array::ListBuilder::new(arrow::array::StringBuilder::new());
        languages.values().append_value("de-CH");
        languages.values().append_value("fr-CH");
        languages.append(true);
        languages.append(true);
        let languages = languages.finish();
        assert_eq!(
            to_json(&languages, 0),
            Some(serde_json::json!(["de-CH", "fr-CH"]))
        );
        assert_eq!(to_json(&languages, 1), Some(serde_json::json!([])));
        Ok(())
    }

    #[test]
    fn records_have_the_documented_fields() -> Result<()> {
        let record = Record {
            fid: 7,
            matching: Match {
                relation: "same".to_string(),
                rule: Some("brand_name".to_string()),
                distance_m: Some(12.3),
            },
            atp: Some(Atp {
                spider: "shell".to_string(),
                spider_name: Some(SpiderName::One("Shell".to_string())),
                fetched: "2026-11-20".to_string(),
                source_uri: None,
                tags: [("name", "Shell"), ("brand", "Shell")]
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .into(),
                address_line: Some(AddressLine {
                    text: "Bahnhofstr. 1".to_string(),
                    unparsed: vec![],
                }),
                position: Some([8.4780629, 47.1920018]),
            }),
            osm: None,
            address: None,
            warnings: vec![Warning::bare("replaces_email")],
            edit: Some(Edit {
                id: "c-1".to_string(),
                action: "create".to_string(),
                sources: vec![7],
                proposed: vec![Proposed {
                    key: "fax".to_string(),
                    value: None,
                    approved: false,
                    reason: "differs".to_string(),
                }],
                warnings: vec![Warning::with_param("sources_disagree", "email")],
            }),
            no_edit: None,
        };
        assert_eq!(
            to_line(&record)?,
            concat!(
                r#"{"fid":7,"match":{"relation":"same","rule":"brand_name","distance_m":12.3},"#,
                r#""atp":{"spider":"shell","spider_name":"Shell","fetched":"2026-11-20","tags":{"brand":"Shell","name":"Shell"},"#,
                r#""address_line":{"text":"Bahnhofstr. 1","unparsed":[]},"#,
                r#""position":[8.4780629,47.1920018]},"#,
                r#""warnings":[{"code":"replaces_email","params":[]}],"#,
                r#""edit":{"id":"c-1","action":"create","sources":[7],"#,
                r#""proposed":[{"key":"fax","value":null,"approved":false,"reason":"differs"}],"#,
                r#""warnings":[{"code":"sources_disagree","params":["email"]}]}}"#,
                "\n"
            )
        );

        // A row that led to no edit says why.
        let record = Record {
            edit: None,
            no_edit: Some(Warning::bare("similar_nearby")),
            ..record
        };
        assert!(
            to_line(&record)?.ends_with(
                r#""warnings":[{"code":"replaces_email","params":[]}],"no_edit":{"code":"similar_nearby","params":[]}}
"#
            ),
            "{record:?}"
        );
        Ok(())
    }
}
