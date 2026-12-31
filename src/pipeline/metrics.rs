//! Writes `metrics-cube.parquet`, the weekly record of the project
//! metrics ([brawer/osmdiffs#1437]): what became of the AllThePlaces
//! features, by country, class, spider and Wikidata ID. The pipeline
//! uploads it to the internal bucket as
//! `metrics/cube-<YYYYMMDD>-<hash8>.parquet`, where the cubes are kept
//! for good, since the dashboard's history is rebuilt from them; see
//! [docs/outputs/METRICS_CUBE.md](../../docs/outputs/METRICS_CUBE.md).
//!
//! One row per (country, class, spider, Wikidata ID) that has any
//! features. As in `import_atp`'s breakdown, the rows without a
//! Wikidata ID count every feature once, and add up to spider-stats'
//! totals; a feature counts once more for each of its brand, operator
//! and network Wikidata IDs.
//!
//! The top of the funnel comes from `import_atp`'s breakdown, why
//! features are missing from conflate's, and the rest from
//! `conflated.parquet`. A feature's country is the one at the position
//! that AllThePlaces gave (after converting its datum), as in
//! `import_atp`: for a row whose position conflate corrected for a
//! Google Maps camera center, that is the position before the
//! correction, so that a feature never changes country between stages.
//!
//! [brawer/osmdiffs#1437]: https://github.com/brawer/osmdiffs/issues/1437

use super::atp::breakdown::{self, Classifier, Key};
use super::conflate::diagnostics::{self, MissingCounts};
use super::id_presets::{self, Presets};
use super::spider_stats::{AddressState, address_state, wikidata_ids, wkb_centroid};
use crate::make_progress_bar;
use crate::utils::countries::{Country, country};
use crate::utils::parquet::{get_address_line, get_binary, get_string, get_struct, get_tags};
use anyhow::{Context, Result};
use arrow::array::{
    Array, ArrayRef, Float32Array, ListArray, RecordBatch, StringArray, StringBuilder, StructArray,
    UInt64Array, UInt64Builder,
};
use arrow::datatypes::{DataType, Field, Schema};
use indicatif::MultiProgress;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::arrow::{ArrowWriter, ProjectionMask};
use parquet::basic::{Compression, ZstdLevel};
use parquet::file::metadata::KeyValue;
use parquet::file::properties::WriterProperties;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Filename, within `workdir`, of the file [compute_metrics] writes.
const FILENAME: &str = "metrics-cube.parquet";

/// The counters of the cube, in the order of its columns.
pub(in crate::pipeline) const COUNTERS: [&str; 19] = [
    "dump_features",
    "not_for_osm",
    "held_back",
    "no_geometry",
    "bad_geometry",
    "no_kind",
    "no_matcher",
    "rows",
    "same",
    "located_in",
    "missing_in_osm",
    "missing_no_candidate",
    "missing_rejected",
    "missing_taken",
    "no_address",
    "coarse",
    "fine_unparsed",
    "fine",
    "partly_parsed",
];

/// What the cube's key-value metadata says about the release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// The release date, `YYYY-MM-DD`, as in `datapackage.json`.
    pub date: String,
    /// When the AllThePlaces run started, `YYYY-MM-DD`.
    pub atp_run: String,
    /// The planet's replication timestamp, `YYYY-MM-DD`.
    pub planet: String,
    /// The version of this pipeline, as in its release tags.
    pub pipeline_version: String,
}

impl Release {
    /// The cube's key-value metadata.
    fn metadata(&self) -> Vec<KeyValue> {
        [
            ("osmdiffs:release_date", &self.date),
            ("osmdiffs:atp_run_date", &self.atp_run),
            ("osmdiffs:planet_date", &self.planet),
            ("osmdiffs:pipeline_version", &self.pipeline_version),
        ]
        .into_iter()
        .map(|(k, v)| KeyValue::new(k.to_string(), v.clone()))
        .collect()
    }

    /// The release that the key-value metadata `kv` of a cube names.
    /// Fails without a release date; the other fields are empty where
    /// the metadata lacks them.
    pub(in crate::pipeline) fn from_metadata(kv: &[KeyValue]) -> Result<Release> {
        let get = |key: &str| {
            kv.iter()
                .find(|e| e.key == key)
                .and_then(|e| e.value.clone())
                .unwrap_or_default()
        };
        let release = Release {
            date: get("osmdiffs:release_date"),
            atp_run: get("osmdiffs:atp_run_date"),
            planet: get("osmdiffs:planet_date"),
            pipeline_version: get("osmdiffs:pipeline_version"),
        };
        anyhow::ensure!(!release.date.is_empty(), "cube without a release date");
        Ok(release)
    }
}

/// What the cube counts for one spider and [Key].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Cell {
    /// From `import_atp`'s breakdown.
    atp: breakdown::Counts,
    rows: u64,
    same: u64,
    located_in: u64,
    missing_in_osm: u64,
    /// From conflate's breakdown.
    missing: MissingCounts,
    /// As [AddressState::counts] says.
    addresses: [u64; AddressState::NAMES.len()],
}

impl Cell {
    /// The counters, in the order of [COUNTERS].
    fn counters(&self) -> [u64; COUNTERS.len()] {
        let a = &self.atp;
        let written = a.features.saturating_sub(
            a.not_for_osm
                + a.held_back
                + a.no_geometry
                + a.bad_geometry
                + a.no_kind
                + a.unknown_kind,
        );
        // As in spider-stats: every feature that a matcher handles gets
        // exactly one row. The others are of a kind that no matcher
        // handles, left out by `import_atp` already, or written but
        // without a row.
        let no_matcher = a.unknown_kind + written.saturating_sub(self.rows);
        let [no_address, coarse, fine_unparsed, fine, partly_parsed, ..] = self.addresses;
        [
            a.features,
            a.not_for_osm,
            a.held_back,
            a.no_geometry,
            a.bad_geometry,
            a.no_kind,
            no_matcher,
            self.rows,
            self.same,
            self.located_in,
            self.missing_in_osm,
            self.missing[0],
            self.missing[1],
            self.missing[2],
            no_address,
            coarse,
            fine_unparsed,
            fine,
            partly_parsed,
        ]
    }

    fn is_empty(&self) -> bool {
        self.counters().iter().all(|&n| n == 0)
    }
}

/// The cube, by spider and [Key].
type Cube = BTreeMap<(String, Key), Cell>;

/// What one row of `conflated.parquet` adds to the cube.
#[derive(Debug, PartialEq)]
struct RowInfo {
    spider: String,
    relation: Relation,
    country: Option<Country>,
    class: id_presets::Class,
    wikidata: Vec<u64>,
    address: Option<AddressState>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Relation {
    Same,
    LocatedIn,
    MissingInOsm,
}

/// Adds `row` to `cube`.
fn add_row(cube: &mut Cube, row: RowInfo) {
    let ids = std::iter::once(None).chain(row.wikidata.iter().copied().map(Some));
    for wikidata_id in ids {
        let key = Key {
            country: row.country,
            class: row.class,
            wikidata_id,
        };
        let cell = cube.entry((row.spider.clone(), key)).or_default();
        cell.rows += 1;
        match row.relation {
            Relation::Same => cell.same += 1,
            Relation::LocatedIn => cell.located_in += 1,
            Relation::MissingInOsm => cell.missing_in_osm += 1,
        }
        if let Some(state) = row.address {
            for &i in state.counts() {
                cell.addresses[i] += 1;
            }
        }
    }
}

/// Path of the cube that [compute_metrics] writes in `workdir`.
pub(in crate::pipeline) fn path(workdir: &Path) -> PathBuf {
    workdir.join(FILENAME)
}

/// Computes the metrics cube from `conflated` and the breakdowns that
/// `import_atp` and conflate wrote in `workdir`, and writes it to
/// `workdir/metrics-cube.parquet`, unless that is already newer than
/// its inputs. Fails if the cube doesn't add up to the totals of
/// `spider_stats` for every spider.
pub fn compute_metrics(
    conflated: &Path,
    spider_stats: &Path,
    release: &Release,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<PathBuf> {
    let out = path(workdir);
    let atp_breakdown = breakdown::path(workdir);
    let missing_breakdown = diagnostics::missing_breakdown_path(workdir);
    let inputs = [
        conflated,
        spider_stats,
        atp_breakdown.as_path(),
        missing_breakdown.as_path(),
    ];
    if super::is_current(&[&out], &inputs)? {
        return Ok(out);
    }

    let presets_path = id_presets::path(workdir);
    let presets = if presets_path.exists() {
        Some(Presets::open(&presets_path)?)
    } else {
        log::warn!("compute_metrics: no iD presets, so the cube has no classes");
        None
    };

    let mut cube = Cube::new();
    for (spider, b) in breakdown::read(&atp_breakdown)? {
        for (key, counts) in b.0 {
            cube.entry((spider.clone(), key)).or_default().atp = counts;
        }
    }
    for (spider, by_key) in diagnostics::read_missing_breakdown(&missing_breakdown)? {
        for (key, counts) in by_key {
            cube.entry((spider.clone(), key)).or_default().missing = counts;
        }
    }
    scan_conflated(conflated, presets.as_ref(), progress, &mut cube)?;
    cube.retain(|_, cell| !cell.is_empty());

    write(&cube, release, &out)?;
    let mismatches = compare_with_spider_stats(&out, spider_stats)?;
    if !mismatches.is_empty() {
        for m in mismatches.iter().take(20) {
            log::error!(mismatch = m.as_str(); "compute_metrics: cube disagrees with spider-stats");
        }
        anyhow::bail!(
            "metrics cube disagrees with spider-stats in {} totals, such as {}",
            mismatches.len(),
            mismatches[0]
        );
    }
    log::info!(
        rows = cube.len(),
        spiders = cube
            .keys()
            .map(|(s, _)| s)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        bytes = std::fs::metadata(&out)?.len();
        "compute_metrics: done"
    );
    Ok(out)
}

/// Adds every ATP row of `conflated` to `cube`.
fn scan_conflated(
    conflated: &Path,
    presets: Option<&Presets>,
    progress: &MultiProgress,
    cube: &mut Cube,
) -> Result<()> {
    let builder = ParquetRecordBatchReaderBuilder::try_new(File::open(conflated)?)?;
    let num_rows = builder.metadata().file_metadata().num_rows() as u64;
    // Only the columns we need; the OSM side is most of the file.
    let wanted = ["atp", "atp_geometry", "match", "address"];
    let roots: Vec<usize> = builder
        .schema()
        .fields()
        .iter()
        .enumerate()
        .filter(|(_, f)| wanted.contains(&f.name().as_str()))
        .map(|(i, _)| i)
        .collect();
    let mask = ProjectionMask::roots(builder.parquet_schema(), roots);
    let bar = make_progress_bar(progress, "metrics", num_rows, "conflated rows");
    for batch in builder.with_projection(mask).build()? {
        let batch = batch?;
        let rows: Vec<Option<RowInfo>> = (0..batch.num_rows())
            .into_par_iter()
            .map_init(
                || Classifier::new(presets),
                |classifier, i| row_info(&batch, i, classifier),
            )
            .collect::<Result<_>>()?;
        bar.inc(rows.len() as u64);
        for row in rows.into_iter().flatten() {
            add_row(cube, row);
        }
    }
    bar.finish();
    Ok(())
}

/// What row `row` of `batch` adds to the cube, or `None` for a
/// deletion candidate, which has no ATP side.
fn row_info(
    batch: &RecordBatch,
    row: usize,
    classifier: &mut Classifier,
) -> Result<Option<RowInfo>> {
    let m = get_struct(batch, "match")?;
    let relation = match get_string(m, "relation", row)?.as_str() {
        "same" => Relation::Same,
        "located_in" => Relation::LocatedIn,
        "missing_in_osm" => Relation::MissingInOsm,
        // Deletion candidates, or a relation added later; see
        // CONFLATED_PARQUET.md.
        _ => return Ok(None),
    };
    let atp = get_struct(batch, "atp")?;
    if atp.is_null(row) {
        return Ok(None);
    }
    let tags = get_tags(atp, "tags", row)?;
    let spider = get_string(get_struct(atp, "fetched")?, "spider", row)?;
    let geometry = get_binary(batch, "atp_geometry", row)?;
    // Where AllThePlaces put the feature, before any correction for a
    // Google Maps camera center.
    let shift = position_shift(get_struct(m, "evidence")?, row);
    let country = wkb_centroid(&geometry).and_then(|(x, y)| country(x - shift, y));
    Ok(Some(RowInfo {
        spider,
        relation,
        country,
        class: classifier.class(&tags),
        wikidata: wikidata_ids(tags.iter().map(|(k, v)| (k.as_str(), v.as_str()))),
        address: address_state(batch, row, &tags, get_address_line(atp, row)?.as_ref())?,
    }))
}

/// How far conflate moved the ATP position east, in degrees, from
/// `match.evidence.position_shift_deg`; 0 if it didn't, or for files
/// from before that column.
fn position_shift(evidence: &StructArray, row: usize) -> f64 {
    evidence
        .column_by_name("position_shift_deg")
        .and_then(|c| c.as_any().downcast_ref::<Float32Array>())
        .filter(|c| c.is_valid(row))
        .map_or(0.0, |c| f64::from(c.value(row)))
}

fn schema() -> Schema {
    let mut fields = vec![
        Field::new("country", DataType::Utf8, true),
        Field::new("class", DataType::Utf8, true),
        Field::new("spider", DataType::Utf8, false),
        Field::new("wikidata_id", DataType::Utf8, true),
    ];
    fields.extend(
        COUNTERS
            .iter()
            .map(|name| Field::new(*name, DataType::UInt64, false)),
    );
    Schema::new(fields)
}

/// Writes `cube` to `out`, sorted by country, class, spider and
/// Wikidata ID, in one row group.
fn write(cube: &Cube, release: &Release, out: &Path) -> Result<()> {
    let mut cells: Vec<(&String, &Key, &Cell)> = cube.iter().map(|((s, k), c)| (s, k, c)).collect();
    cells.sort_by(|a, b| {
        (a.1.country, a.1.class, a.0, a.1.wikidata_id).cmp(&(
            b.1.country,
            b.1.class,
            b.0,
            b.1.wikidata_id,
        ))
    });

    let mut country = StringBuilder::new();
    let mut class = StringBuilder::new();
    let mut spider = StringBuilder::new();
    let mut wikidata_id = StringBuilder::new();
    let mut counters: Vec<UInt64Builder> = COUNTERS.iter().map(|_| UInt64Builder::new()).collect();
    for (s, key, cell) in &cells {
        country.append_option(key.country.as_ref().map(Country::code));
        class.append_option(Some(key.class.as_str()).filter(|c| !c.is_empty()));
        spider.append_value(s);
        wikidata_id.append_option(key.wikidata_id.map(|id| format!("Q{id}")));
        for (b, n) in counters.iter_mut().zip(cell.counters()) {
            b.append_value(n);
        }
    }
    let mut columns: Vec<ArrayRef> = vec![
        Arc::new(country.finish()),
        Arc::new(class.finish()),
        Arc::new(spider.finish()),
        Arc::new(wikidata_id.finish()),
    ];
    columns.extend(
        counters
            .iter_mut()
            .map(|b| Arc::new(b.finish()) as ArrayRef),
    );
    let schema = Arc::new(schema());
    let batch = RecordBatch::try_new(schema.clone(), columns)?;

    let properties = WriterProperties::builder()
        .set_compression(Compression::ZSTD(ZstdLevel::try_new(9)?))
        .set_max_row_group_row_count(None)
        .set_key_value_metadata(Some(release.metadata()))
        .build();
    let mut tmp = out.to_path_buf();
    tmp.add_extension("tmp");
    let mut writer = ArrowWriter::try_new(File::create(&tmp)?, schema, Some(properties))?;
    writer.write(&batch)?;
    writer.close()?;
    std::fs::rename(&tmp, out).with_context(|| format!("could not rename {tmp:?}"))?;
    Ok(())
}

/// The totals of each spider by counter, from the rows without a
/// Wikidata ID of the cube at `path`.
fn cube_totals(path: &Path) -> Result<BTreeMap<String, BTreeMap<&'static str, u64>>> {
    let reader = ParquetRecordBatchReaderBuilder::try_new(File::open(path)?)?.build()?;
    let mut totals: BTreeMap<String, BTreeMap<&'static str, u64>> = BTreeMap::new();
    for batch in reader {
        let batch = batch?;
        let spiders = string_column(&batch, "spider")?;
        let ids = string_column(&batch, "wikidata_id")?;
        for name in COUNTERS {
            let values = u64_column(&batch, name)?;
            for row in 0..batch.num_rows() {
                if ids.is_valid(row) {
                    continue;
                }
                *totals
                    .entry(spiders.value(row).to_string())
                    .or_default()
                    .entry(name)
                    .or_default() += values.value(row);
            }
        }
    }
    Ok(totals)
}

/// The totals of each spider by counter of [COUNTERS], from
/// `spider-stats.parquet` at `path`. A null counts as 0.
fn spider_stats_totals(path: &Path) -> Result<BTreeMap<String, BTreeMap<&'static str, u64>>> {
    let reader = ParquetRecordBatchReaderBuilder::try_new(File::open(path)?)?.build()?;
    let mut totals: BTreeMap<String, BTreeMap<&'static str, u64>> = BTreeMap::new();
    for batch in reader {
        let batch = batch?;
        let spiders = string_column(&batch, "spider")?;
        let addresses = batch
            .column_by_name("addresses")
            .and_then(|c| c.as_any().downcast_ref::<ListArray>())
            .context("spider-stats has no addresses list")?;
        for row in 0..batch.num_rows() {
            let t = totals.entry(spiders.value(row).to_string()).or_default();
            for name in &COUNTERS[..14] {
                let values = u64_column(&batch, name)?;
                let v = if values.is_valid(row) {
                    values.value(row)
                } else {
                    0
                };
                *t.entry(name).or_default() += v;
            }
            let by_country = addresses.value(row);
            let by_country = by_country
                .as_any()
                .downcast_ref::<StructArray>()
                .context("addresses is not a list of structs")?;
            for name in &COUNTERS[14..] {
                let values = by_country
                    .column_by_name(name)
                    .and_then(|c| c.as_any().downcast_ref::<UInt64Array>())
                    .with_context(|| format!("addresses has no {name}"))?;
                *t.entry(name).or_default() += values.iter().flatten().sum::<u64>();
            }
        }
    }
    Ok(totals)
}

/// Where the cube at `cube` doesn't add up to the totals of the
/// spider-stats at `spider_stats`, as `spider/counter: cube != stats`.
/// A spider that only spider-stats has counts if any of its totals
/// isn't 0, since the cube leaves out rows without features.
fn compare_with_spider_stats(cube: &Path, spider_stats: &Path) -> Result<Vec<String>> {
    let cube = cube_totals(cube)?;
    let stats = spider_stats_totals(spider_stats)?;
    let mut mismatches = Vec::new();
    let empty = BTreeMap::new();
    let mut spiders: Vec<&String> = cube.keys().chain(stats.keys()).collect();
    spiders.sort();
    spiders.dedup();
    for spider in spiders {
        let c = cube.get(spider).unwrap_or(&empty);
        let s = stats.get(spider).unwrap_or(&empty);
        for name in COUNTERS {
            let (c, s) = (c.get(name).copied(), s.get(name).copied());
            if c.unwrap_or(0) != s.unwrap_or(0) {
                mismatches.push(format!(
                    "{spider}/{name}: {} != {}",
                    c.unwrap_or(0),
                    s.unwrap_or(0)
                ));
            }
        }
    }
    Ok(mismatches)
}

pub(in crate::pipeline) fn string_column<'a>(
    batch: &'a RecordBatch,
    name: &str,
) -> Result<&'a StringArray> {
    batch
        .column_by_name(name)
        .and_then(|c| c.as_any().downcast_ref::<StringArray>())
        .with_context(|| format!("no string column {name}"))
}

pub(in crate::pipeline) fn u64_column<'a>(
    batch: &'a RecordBatch,
    name: &str,
) -> Result<&'a UInt64Array> {
    batch
        .column_by_name(name)
        .and_then(|c| c.as_any().downcast_ref::<UInt64Array>())
        .with_context(|| format!("no UInt64 column {name}"))
}

/// Writes a small cube of the release of `date` to `dir`, for the
/// tests of the modules that read cubes.
#[cfg(test)]
pub(in crate::pipeline) fn write_test_cube(dir: &Path, date: &str) -> Result<PathBuf> {
    let mut cube = Cube::new();
    let cell = Cell {
        atp: breakdown::Counts {
            features: 3,
            ..Default::default()
        },
        rows: 3,
        same: 2,
        missing_in_osm: 1,
        ..Default::default()
    };
    let key = Key {
        country: Some(Country::SWITZERLAND),
        class: id_presets::Class::Food,
        wikidata_id: None,
    };
    cube.insert(("a".into(), key), cell);
    let release = Release {
        date: date.into(),
        atp_run: date.into(),
        planet: date.into(),
        pipeline_version: "0.10.2".into(),
    };
    let out = dir.join(format!("cube-{}.parquet", date.replace('-', "")));
    write(&cube, &release, &out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::id_presets::Class;

    fn release() -> Release {
        Release {
            date: "2026-12-30".into(),
            atp_run: "2026-12-27".into(),
            planet: "2026-12-28".into(),
            pipeline_version: "0.10.2".into(),
        }
    }

    #[test]
    fn test_cell_counters() {
        let cell = Cell {
            atp: breakdown::Counts {
                features: 10,
                not_for_osm: 1,
                held_back: 1,
                no_geometry: 1,
                bad_geometry: 1,
                no_kind: 1,
                unknown_kind: 1,
            },
            rows: 3,
            same: 1,
            located_in: 1,
            missing_in_osm: 1,
            missing: [1, 0, 0],
            addresses: [1, 0, 0, 2, 1, 0, 0, 0],
        };
        // 4 written, 3 with a row: one written without a row, and one
        // of an unknown kind.
        assert_eq!(
            cell.counters(),
            [10, 1, 1, 1, 1, 1, 2, 3, 1, 1, 1, 1, 0, 0, 1, 0, 0, 2, 1]
        );
        assert!(!cell.is_empty());
        assert!(Cell::default().is_empty());
    }

    #[test]
    fn test_add_row() {
        let mut cube = Cube::new();
        add_row(
            &mut cube,
            RowInfo {
                spider: "s".into(),
                relation: Relation::Same,
                country: Some(Country::SWITZERLAND),
                class: Class::Food,
                wikidata: vec![5],
                address: Some(AddressState::PartlyParsed),
            },
        );
        add_row(
            &mut cube,
            RowInfo {
                spider: "s".into(),
                relation: Relation::MissingInOsm,
                country: Some(Country::SWITZERLAND),
                class: Class::Food,
                wikidata: vec![],
                address: None,
            },
        );
        assert_eq!(cube.len(), 2);
        let key = |wikidata_id| {
            (
                "s".to_string(),
                Key {
                    country: Some(Country::SWITZERLAND),
                    class: Class::Food,
                    wikidata_id,
                },
            )
        };
        let all = &cube[&key(None)];
        assert_eq!(
            (all.rows, all.same, all.missing_in_osm, all.addresses),
            (2, 1, 1, [0, 0, 0, 1, 1, 0, 0, 0])
        );
        let q5 = &cube[&key(Some(5))];
        assert_eq!((q5.rows, q5.same, q5.missing_in_osm), (1, 1, 0));
    }

    #[test]
    fn test_write() -> Result<()> {
        let mut cube = Cube::new();
        let key = |country, class, wikidata_id| Key {
            country,
            class,
            wikidata_id,
        };
        let one = Cell {
            atp: breakdown::Counts {
                features: 1,
                ..Default::default()
            },
            rows: 1,
            same: 1,
            ..Default::default()
        };
        cube.insert(
            ("b".into(), key(Some(Country::GERMANY), Class::None, None)),
            one,
        );
        cube.insert(
            (
                "a".into(),
                key(Some(Country::GERMANY), Class::Food, Some(42)),
            ),
            one,
        );
        cube.insert(("a".into(), key(None, Class::None, None)), one);
        let dir = tempfile::tempdir()?;
        let out = dir.path().join(FILENAME);
        write(&cube, &release(), &out)?;

        let builder = ParquetRecordBatchReaderBuilder::try_new(File::open(&out)?)?;
        let kv = builder
            .metadata()
            .file_metadata()
            .key_value_metadata()
            .cloned()
            .unwrap_or_default();
        let get = |k: &str| kv.iter().find(|e| e.key == k).and_then(|e| e.value.clone());
        assert_eq!(get("osmdiffs:release_date").as_deref(), Some("2026-12-30"));
        assert_eq!(get("osmdiffs:atp_run_date").as_deref(), Some("2026-12-27"));
        assert_eq!(get("osmdiffs:planet_date").as_deref(), Some("2026-12-28"));
        assert_eq!(get("osmdiffs:pipeline_version").as_deref(), Some("0.10.2"));
        assert_eq!(Release::from_metadata(&kv)?, release());
        assert!(Release::from_metadata(&[]).is_err());
        assert_eq!(builder.metadata().num_row_groups(), 1);
        let batch = builder.build()?.next().expect("a batch")?;
        let strings = |name| {
            let c = string_column(&batch, name).unwrap();
            (0..c.len())
                .map(|i| c.is_valid(i).then(|| c.value(i).to_string()))
                .collect::<Vec<_>>()
        };
        // Sorted by country, class, spider and Wikidata ID; no country
        // first, and the classless last.
        assert_eq!(
            strings("country"),
            [None, Some("DE".into()), Some("DE".into())]
        );
        assert_eq!(strings("class"), [None, Some("food".into()), None]);
        assert_eq!(
            strings("spider"),
            [Some("a".into()), Some("a".into()), Some("b".into())]
        );
        assert_eq!(strings("wikidata_id"), [None, Some("Q42".into()), None]);
        assert_eq!(u64_column(&batch, "same")?.values(), &[1, 1, 1]);
        assert_eq!(
            cube_totals(&out)?["a"]["dump_features"],
            1,
            "the Q42 row comes on top"
        );
        Ok(())
    }
}
