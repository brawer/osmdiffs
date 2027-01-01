//! Writes `metrics-history.zip`, the history of the project metrics for
//! the dashboard ([brawer/osmdiffs#1438]), rebuilt with every run from
//! all the weekly metrics cubes ([brawer/osmdiffs#1437]). The app reads
//! it with range requests, as it reads `edits-by-key.zip`: the first
//! entry, `index.json`, has the releases, the series for the world,
//! every country and every class, which countries are in which region,
//! and where the other entries are; see
//! [docs/outputs/METRICS_HISTORY.md](../../docs/outputs/METRICS_HISTORY.md).
//!
//! Every series is columnar JSON: the dates of the releases in which
//! its key has a row of the cube, and one array per counter. A release
//! without a row counts 0 for every counter; a counter that a release's
//! cube doesn't have yet is `null`.
//!
//! [brawer/osmdiffs#1437]: https://github.com/brawer/osmdiffs/issues/1437
//! [brawer/osmdiffs#1438]: https://github.com/brawer/osmdiffs/issues/1438

use super::edits_by_key::{DosDateTime, PADDING_EXTRA_ID, common_header, deflate};
use super::metrics::{COUNTERS, Release, string_column};
use crate::utils::world_regions::world_region_of;
use anyhow::{Context, Result, ensure};
use arrow::array::{Array, UInt64Array};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::path::{Path, PathBuf};

/// Filename, within `workdir`, of the file [build_metrics_history]
/// writes.
const FILENAME: &str = "metrics-history.zip";

/// The name of the first entry of the archive.
const INDEX_NAME: &str = "index.json";

/// Length of a local file header without its name and extra field.
const LOCAL_HEADER_LEN: usize = 30;

/// The counters that the directories and the country and region files
/// give for a key's latest release, for list pages and sorting.
const HEADLINE: [&str; 5] = [
    "dump_features",
    "rows",
    "same",
    "located_in",
    "missing_in_osm",
];

/// The counters of a key's sparkline in the directories.
const SPARKLINE: [&str; 3] = ["rows", "same", "located_in"];

/// How many of the latest releases a sparkline spans.
const SPARKLINE_RELEASES: usize = 13;

const NUM_COUNTERS: usize = COUNTERS.len();

type Counts = [u64; NUM_COUNTERS];

/// One row of a cube.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    country: Option<String>,
    class: Option<String>,
    spider: String,
    wikidata: Option<String>,
    counts: Counts,
}

/// One release's cube.
#[derive(Clone, Debug)]
struct Cube {
    release: Release,
    /// Which of [COUNTERS] the cube has; older cubes lack those added
    /// later.
    has: [bool; NUM_COUNTERS],
    rows: Vec<Row>,
}

/// Reads the cube at `path`.
fn read_cube(path: &Path) -> Result<Cube> {
    let file = File::open(path).with_context(|| format!("could not open {path:?}"))?;
    let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
    let kv = builder
        .metadata()
        .file_metadata()
        .key_value_metadata()
        .cloned()
        .unwrap_or_default();
    let release = Release::from_metadata(&kv).with_context(|| format!("in {path:?}"))?;
    let fields = builder.schema().fields();
    let has: [bool; NUM_COUNTERS] =
        std::array::from_fn(|i| fields.iter().any(|f| f.name() == COUNTERS[i]));
    let mut rows = Vec::new();
    for batch in builder.build()? {
        let batch = batch?;
        let country = string_column(&batch, "country")?;
        let class = string_column(&batch, "class")?;
        let spider = string_column(&batch, "spider")?;
        let wikidata = string_column(&batch, "wikidata_id")?;
        let counters: Vec<Option<&UInt64Array>> = COUNTERS
            .iter()
            .map(|name| {
                batch
                    .column_by_name(name)
                    .and_then(|c| c.as_any().downcast_ref::<UInt64Array>())
            })
            .collect();
        let opt =
            |c: &arrow::array::StringArray, i: usize| c.is_valid(i).then(|| c.value(i).to_string());
        for i in 0..batch.num_rows() {
            rows.push(Row {
                country: opt(country, i),
                class: opt(class, i),
                spider: spider.value(i).to_string(),
                wikidata: opt(wikidata, i),
                counts: std::array::from_fn(|c| {
                    counters[c].map_or(0, |a| if a.is_valid(i) { a.value(i) } else { 0 })
                }),
            });
        }
    }
    Ok(Cube { release, has, rows })
}

/// What a key counts in each release, by the release's place in the
/// history.
#[derive(Clone, Debug, Default)]
struct Series(BTreeMap<usize, Counts>);

impl Series {
    fn add(&mut self, release: usize, counts: &Counts) {
        let sum = self.0.entry(release).or_insert([0; NUM_COUNTERS]);
        for (s, c) in sum.iter_mut().zip(counts) {
            *s += c;
        }
    }

    /// Columnar JSON: `dates`, and an array for each counter, `null`
    /// where the release's cube lacks the counter.
    fn to_json(&self, history: &History) -> Map<String, Value> {
        let mut out = Map::new();
        out.insert(
            "dates".into(),
            self.0
                .keys()
                .map(|&r| json!(history.cubes[r].release.date))
                .collect(),
        );
        for (c, name) in COUNTERS.iter().enumerate() {
            out.insert(
                (*name).into(),
                self.0
                    .iter()
                    .map(|(&r, counts)| history.value(r, c, counts[c]))
                    .collect(),
            );
        }
        out
    }

    /// The headline counters of the key's latest release, and its date.
    fn latest(&self, history: &History) -> Value {
        let Some((&r, counts)) = self.0.last_key_value() else {
            return Value::Null;
        };
        let mut out = Map::new();
        out.insert("date".into(), json!(history.cubes[r].release.date));
        for name in HEADLINE {
            let c = counter_index(name);
            out.insert(name.into(), history.value(r, c, counts[c]));
        }
        Value::Object(out)
    }

    /// The sparkline counters over the latest releases of the history,
    /// 0 where the key has no row.
    fn sparkline(&self, history: &History) -> Value {
        let n = history.cubes.len();
        let releases = n.saturating_sub(SPARKLINE_RELEASES)..n;
        let mut out = Map::new();
        for name in SPARKLINE {
            let c = counter_index(name);
            out.insert(
                name.into(),
                releases
                    .clone()
                    .map(|r| history.value(r, c, self.0.get(&r).map_or(0, |counts| counts[c])))
                    .collect(),
            );
        }
        Value::Object(out)
    }
}

fn counter_index(name: &str) -> usize {
    COUNTERS
        .iter()
        .position(|c| *c == name)
        .expect("a counter of the cube")
}

/// A slice key's other dimensions.
type Dims = (Option<String>, Option<String>, Option<String>);

/// Everything the archive has, summed from the cubes.
#[derive(Default)]
struct History {
    /// By release date.
    cubes: Vec<Cube>,
    world: Series,
    /// By country, `""` for none.
    countries: BTreeMap<String, Series>,
    /// By class, `""` for none.
    classes: BTreeMap<String, Series>,
    /// By spider, then country, class and Wikidata ID.
    spider_slices: BTreeMap<String, BTreeMap<Dims, Series>>,
    /// By Wikidata ID, then country, class and spider.
    wikidata_slices: BTreeMap<String, BTreeMap<Dims, Series>>,
    /// The totals of each spider, without the Wikidata rows.
    spider_totals: BTreeMap<String, Series>,
    /// The totals of each Wikidata ID.
    wikidata_totals: BTreeMap<String, Series>,
    /// By country.
    country_breakdowns: BTreeMap<String, Breakdown>,
    /// By region, such as `419`; see [world_region_of].
    region_breakdowns: BTreeMap<String, Breakdown>,
    /// The countries in the history, by region.
    regions: BTreeMap<String, BTreeSet<String>>,
}

/// What a country or a region has, by each of the other dimensions.
#[derive(Default)]
struct Breakdown {
    /// By class, `""` for none.
    classes: BTreeMap<String, Series>,
    spiders: BTreeMap<String, Series>,
    wikidata: BTreeMap<String, Series>,
}

impl Breakdown {
    fn add(&mut self, r: usize, row: &Row) {
        let c = &row.counts;
        if let Some(qid) = &row.wikidata {
            self.wikidata.entry(qid.clone()).or_default().add(r, c);
            return;
        }
        // The rows without a Wikidata ID count every feature once.
        let class = row.class.clone().unwrap_or_default();
        self.classes.entry(class).or_default().add(r, c);
        self.spiders
            .entry(row.spider.clone())
            .or_default()
            .add(r, c);
    }

    /// The series by class, and the latest numbers of the spiders and
    /// Wikidata IDs.
    fn to_json(&self, history: &History) -> String {
        let latest = |m: &BTreeMap<String, Series>| -> Value {
            m.iter()
                .map(|(k, s)| (k.clone(), json!({ "latest": s.latest(history) })))
                .collect::<Map<_, _>>()
                .into()
        };
        json!({
            "classes": history.series_map(&self.classes),
            "spiders": latest(&self.spiders),
            "wikidata": latest(&self.wikidata),
        })
        .to_string()
    }
}

impl History {
    /// The history of `cubes`, one per release: where several have the
    /// same release date, the last one wins.
    fn of(cubes: Vec<Cube>) -> History {
        let mut by_date: BTreeMap<String, Cube> = BTreeMap::new();
        for cube in cubes {
            by_date.insert(cube.release.date.clone(), cube);
        }
        let mut h = History {
            cubes: by_date.into_values().collect(),
            ..Default::default()
        };
        for r in 0..h.cubes.len() {
            for row in std::mem::take(&mut h.cubes[r].rows) {
                h.add(r, &row);
            }
        }
        h
    }

    fn add(&mut self, r: usize, row: &Row) {
        let c = &row.counts;
        let spider_dims = (row.country.clone(), row.class.clone(), row.wikidata.clone());
        self.spider_slices
            .entry(row.spider.clone())
            .or_default()
            .entry(spider_dims)
            .or_default()
            .add(r, c);
        if let Some(country) = &row.country {
            self.country_breakdowns
                .entry(country.clone())
                .or_default()
                .add(r, row);
            if let Some(region) = world_region_of(country) {
                self.region_breakdowns
                    .entry(region.to_string())
                    .or_default()
                    .add(r, row);
                self.regions
                    .entry(region.to_string())
                    .or_default()
                    .insert(country.clone());
            }
        }
        let country = row.country.clone().unwrap_or_default();
        let class = row.class.clone().unwrap_or_default();
        let Some(qid) = &row.wikidata else {
            // The rows without a Wikidata ID count every feature once.
            self.world.add(r, c);
            self.countries.entry(country).or_default().add(r, c);
            self.classes.entry(class).or_default().add(r, c);
            self.spider_totals
                .entry(row.spider.clone())
                .or_default()
                .add(r, c);
            return;
        };
        let wikidata_dims = (
            row.country.clone(),
            row.class.clone(),
            Some(row.spider.clone()),
        );
        self.wikidata_slices
            .entry(qid.clone())
            .or_default()
            .entry(wikidata_dims)
            .or_default()
            .add(r, c);
        self.wikidata_totals
            .entry(qid.clone())
            .or_default()
            .add(r, c);
    }

    /// The JSON value of counter `c` in release `r`, `null` if that
    /// release's cube lacks the counter.
    fn value(&self, r: usize, c: usize, n: u64) -> Value {
        if self.cubes[r].has[c] {
            json!(n)
        } else {
            Value::Null
        }
    }

    fn series_map(&self, series: &BTreeMap<String, Series>) -> Value {
        series
            .iter()
            .map(|(k, s)| (k.clone(), Value::Object(s.to_json(self))))
            .collect::<Map<_, _>>()
            .into()
    }

    /// A slice's series, each with its other dimensions.
    fn slice_json(&self, slice: &BTreeMap<Dims, Series>, names: [&str; 3]) -> String {
        let series: Vec<Value> = slice
            .iter()
            .map(|((a, b, c), s)| {
                let mut m = Map::new();
                for (name, v) in names.iter().zip([a, b, c]) {
                    m.insert((*name).into(), json!(v));
                }
                m.extend(s.to_json(self));
                Value::Object(m)
            })
            .collect();
        json!({ "series": series }).to_string()
    }
}

/// A deflated entry of the archive.
struct Entry {
    name: String,
    data: Vec<u8>,
    crc32: u32,
    inflated_len: usize,
}

impl Entry {
    fn of(name: String, text: &str) -> Result<Entry> {
        let mut crc = flate2::Crc::new();
        crc.update(text.as_bytes());
        Ok(Entry {
            name,
            data: deflate(text.as_bytes())?,
            crc32: crc.sum(),
            inflated_len: text.len(),
        })
    }

    /// The bytes that the entry takes in the archive, from its local
    /// header to the end of its data, without any padding.
    fn span(&self) -> usize {
        LOCAL_HEADER_LEN + self.name.len() + self.data.len()
    }
}

/// Where an entry's data is, past its local header.
fn location(offset: usize, entry: &Entry) -> Value {
    json!({"offset": offset + LOCAL_HEADER_LEN + entry.name.len(), "length": entry.data.len()})
}

/// Names to show for keys.
#[derive(Debug, Default)]
struct Names {
    /// By Wikidata ID, without the `Q`, from `brand_totals::read_names`.
    wikidata: HashMap<u64, String>,
    /// By spider, from `spider_stats::read_display_names`.
    spiders: HashMap<String, String>,
}

impl Names {
    fn of_wikidata(&self, qid: &str) -> Option<&String> {
        let id = qid.strip_prefix('Q')?.parse::<u64>().ok()?;
        self.wikidata.get(&id)
    }
}

/// A directory: for each key, where its slice is, its name, and its
/// latest numbers and sparkline.
fn directory_json(
    history: &History,
    totals: &BTreeMap<String, Series>,
    slices: &BTreeMap<String, Value>,
    name: impl Fn(&str) -> Option<String>,
) -> String {
    let mut out = Map::new();
    for (key, location) in slices {
        let mut entry = location.as_object().cloned().unwrap_or_default();
        if let Some(n) = name(key) {
            entry.insert("name".into(), json!(n));
        }
        let series = totals.get(key).cloned().unwrap_or_default();
        entry.insert("latest".into(), series.latest(history));
        entry.insert("sparkline".into(), series.sparkline(history));
        out.insert(key.clone(), Value::Object(entry));
    }
    Value::Object(out).to_string()
}

/// Builds the archive from `cubes`, dated `modified`.
fn build_archive(cubes: Vec<Cube>, names: &Names, modified: DosDateTime) -> Result<Vec<u8>> {
    let history = History::of(cubes);

    // Every entry but the index and the two directories, which say
    // where the others are; they come last, after the slices.
    let mut body: Vec<Entry> = Vec::new();
    for (kind, breakdowns) in [
        ("country", &history.country_breakdowns),
        ("region", &history.region_breakdowns),
    ] {
        for (key, breakdown) in breakdowns {
            body.push(Entry::of(
                format!("{kind}/{key}.json"),
                &breakdown.to_json(&history),
            )?);
        }
    }
    let num_places = body.len();
    for (spider, slice) in &history.spider_slices {
        body.push(Entry::of(
            format!("spider/{spider}.json"),
            &history.slice_json(slice, ["country", "class", "wikidata"]),
        )?);
    }
    let num_spiders = history.spider_slices.len();
    for (qid, slice) in &history.wikidata_slices {
        body.push(Entry::of(
            format!("wikidata/{qid}.json"),
            &history.slice_json(slice, ["country", "class", "spider"]),
        )?);
    }
    ensure!(
        body.len() + 3 < usize::from(u16::MAX),
        "{} entries are too many for a ZIP without ZIP64",
        body.len() + 3
    );

    // Where the first entry after the index starts depends on the length
    // of the deflated index, which depends on where the entries after it
    // start. Guess, deflate, and pad the index's local header with an
    // extra field where the index came out shorter than guessed, as in
    // `edits_by_key`.
    let index_header_len = LOCAL_HEADER_LEN + INDEX_NAME.len();
    let mut guess = 0;
    let (index, directories, padding) = loop {
        let mut offset = index_header_len + guess;
        let mut locations = Vec::with_capacity(body.len());
        for entry in &body {
            locations.push(location(offset, entry));
            offset += entry.span();
        }
        let keyed = |range: std::ops::Range<usize>, prefix: &str| -> BTreeMap<String, Value> {
            body[range.clone()]
                .iter()
                .zip(&locations[range])
                .map(|(e, l)| {
                    let key = e.name[prefix.len()..].trim_end_matches(".json");
                    (key.to_string(), l.clone())
                })
                .collect()
        };
        let spiders = keyed(num_places..num_places + num_spiders, "spider/");
        let wikidata = keyed(num_places + num_spiders..body.len(), "wikidata/");
        let spider_dir = Entry::of(
            "spider.json".into(),
            &directory_json(&history, &history.spider_totals, &spiders, |s| {
                names.spiders.get(s).cloned()
            }),
        )?;
        let wikidata_dir = Entry::of(
            "wikidata.json".into(),
            &directory_json(&history, &history.wikidata_totals, &wikidata, |q| {
                names.of_wikidata(q).cloned()
            }),
        )?;
        let mut files = Map::new();
        for (entry, l) in body[..num_places].iter().zip(&locations) {
            files.insert(entry.name.clone(), l.clone());
        }
        files.insert("spider.json".into(), location(offset, &spider_dir));
        offset += spider_dir.span();
        files.insert("wikidata.json".into(), location(offset, &wikidata_dir));

        let releases: Vec<Value> = history
            .cubes
            .iter()
            .map(|c| {
                json!({
                    "date": c.release.date,
                    "atp_run": c.release.atp_run,
                    "planet": c.release.planet,
                    "pipeline_version": c.release.pipeline_version,
                })
            })
            .collect();
        let text = json!({
            "counters": COUNTERS,
            "releases": releases,
            "world": Value::Object(history.world.to_json(&history)),
            "countries": history.series_map(&history.countries),
            "classes": history.series_map(&history.classes),
            "regions": history.regions,
            "files": files,
        })
        .to_string();
        let index = Entry::of(INDEX_NAME.into(), &text)?;
        let len = index.data.len();
        // An extra field takes at least its 4 header bytes.
        if len == guess || len + 4 <= guess {
            break (index, [spider_dir, wikidata_dir], guess - len);
        }
        // The guess grows with every round, and the index's length
        // only by a digit now and then, so the guess catches up.
        guess = len + 4;
    };

    let mut zip = ZipBuilder::new(modified);
    zip.add(&index, padding)?;
    for entry in body.iter().chain(&directories) {
        zip.add(entry, 0)?;
    }
    zip.finish()
}

/// Writes a ZIP of deflated entries, in memory: the archive is small.
struct ZipBuilder {
    out: Vec<u8>,
    central: Vec<u8>,
    entries: u16,
    modified: DosDateTime,
}

impl ZipBuilder {
    fn new(modified: DosDateTime) -> Self {
        ZipBuilder {
            out: Vec::new(),
            central: Vec::new(),
            entries: 0,
            modified,
        }
    }

    /// Adds `entry`, with `padding` bytes of an extra field in its local
    /// header.
    fn add(&mut self, entry: &Entry, padding: usize) -> Result<()> {
        let mut extra = Vec::new();
        if padding > 0 {
            extra.extend_from_slice(&PADDING_EXTRA_ID.to_le_bytes());
            extra.extend_from_slice(&u16::try_from(padding - 4)?.to_le_bytes());
            extra.resize(padding, 0);
        }
        let header_offset = u32::try_from(self.out.len()).context("archive too large")?;
        let data_len = u32::try_from(entry.data.len()).context("entry too large")?;
        let inflated_len = u32::try_from(entry.inflated_len).context("entry too large")?;
        let name_len = u16::try_from(entry.name.len())?;
        let header = |buf: &mut Vec<u8>| {
            common_header(
                buf,
                8, // deflate
                self.modified,
                entry.crc32,
                data_len,
                inflated_len,
                name_len,
            )
        };

        self.out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        header(&mut self.out);
        self.out
            .extend_from_slice(&u16::try_from(extra.len())?.to_le_bytes());
        self.out.extend_from_slice(entry.name.as_bytes());
        self.out.extend_from_slice(&extra);
        self.out.extend_from_slice(&entry.data);

        let c = &mut self.central;
        c.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        c.extend_from_slice(&20u16.to_le_bytes()); // version made by
        header(c);
        c.extend_from_slice(&0u16.to_le_bytes()); // extra field length
        c.extend_from_slice(&0u16.to_le_bytes()); // comment length
        c.extend_from_slice(&0u16.to_le_bytes()); // disk number
        c.extend_from_slice(&0u16.to_le_bytes()); // internal attributes
        c.extend_from_slice(&0u32.to_le_bytes()); // external attributes
        c.extend_from_slice(&header_offset.to_le_bytes());
        c.extend_from_slice(entry.name.as_bytes());
        self.entries += 1;
        Ok(())
    }

    fn finish(mut self) -> Result<Vec<u8>> {
        let central_offset = u32::try_from(self.out.len()).context("archive too large")?;
        let central_len = u32::try_from(self.central.len()).context("archive too large")?;
        self.out.append(&mut self.central);
        let end = &mut self.out;
        end.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        end.extend_from_slice(&0u16.to_le_bytes()); // this disk
        end.extend_from_slice(&0u16.to_le_bytes()); // disk of central directory
        end.extend_from_slice(&self.entries.to_le_bytes());
        end.extend_from_slice(&self.entries.to_le_bytes());
        end.extend_from_slice(&central_len.to_le_bytes());
        end.extend_from_slice(&central_offset.to_le_bytes());
        end.extend_from_slice(&0u16.to_le_bytes()); // comment length
        ensure!(
            u32::try_from(self.out.len()).is_ok(),
            "archive too large for a ZIP"
        );
        Ok(self.out)
    }
}

/// Builds `workdir/metrics-history.zip` from `cubes`, the metrics cubes
/// of all releases so far, and `current`, this run's, if there is one.
/// Where several cubes are of the same release, the last one wins, and
/// `current` comes last. Names for spiders come from `spider_stats`,
/// and for Wikidata IDs from the brand names in `workdir`. Every entry
/// is dated `anchor`, the release's timestamp, so the same cubes always
/// give the same bytes. Nothing is built if the archive is newer than
/// all of these.
pub fn build_metrics_history(
    cubes: &[PathBuf],
    current: Option<&Path>,
    spider_stats: &Path,
    anchor: time::UtcDateTime,
    workdir: &Path,
) -> Result<PathBuf> {
    let out = workdir.join(FILENAME);
    let names_path = super::brand_totals::names_path(workdir);
    let mut inputs: Vec<&Path> = cubes.iter().map(PathBuf::as_path).chain(current).collect();
    inputs.push(spider_stats);
    inputs.push(&names_path);
    if super::is_current(&[&out], &inputs)? {
        return Ok(out);
    }
    let names = Names {
        wikidata: super::brand_totals::read_names(workdir)?,
        spiders: super::spider_stats::read_display_names(spider_stats)?,
    };
    let mut read = Vec::new();
    for path in cubes.iter().map(PathBuf::as_path).chain(current) {
        match read_cube(path) {
            Ok(cube) => read.push(cube),
            // One broken cube shouldn't cost the dashboard its history.
            Err(err) => log::warn!(
                file = path.display().to_string(),
                error = format!("{err:#}");
                "build_metrics_history: could not read a cube, leaving it out"
            ),
        }
    }
    ensure!(!read.is_empty(), "no metrics cube to build a history from");
    let num_cubes = read.len();
    let zip = build_archive(read, &names, DosDateTime::of(anchor))?;
    let mut tmp = out.clone();
    tmp.add_extension("tmp");
    std::fs::write(&tmp, &zip).with_context(|| format!("could not write {tmp:?}"))?;
    std::fs::rename(&tmp, &out).with_context(|| format!("could not rename {tmp:?}"))?;
    log::info!(
        cubes = num_cubes,
        bytes = zip.len();
        "build_metrics_history: done"
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::DeflateDecoder;
    use std::io::Read;

    fn inflate(data: &[u8]) -> Result<Value> {
        let mut out = Vec::new();
        DeflateDecoder::new(data).read_to_end(&mut out)?;
        Ok(serde_json::from_slice(&out)?)
    }

    fn u16_at(data: &[u8], at: usize) -> usize {
        usize::from(u16::from_le_bytes([data[at], data[at + 1]]))
    }

    fn u32_at(data: &[u8], at: usize) -> usize {
        u32::from_le_bytes(data[at..at + 4].try_into().expect("4 bytes")) as usize
    }

    /// Reads `index.json` the way the app does: from the local header
    /// at the start of the file.
    fn read_index(zip: &[u8]) -> Result<Value> {
        assert_eq!(u32_at(zip, 0), 0x0403_4b50);
        let name_len = u16_at(zip, 26);
        assert_eq!(&zip[30..30 + name_len], INDEX_NAME.as_bytes());
        let start = 30 + name_len + u16_at(zip, 28);
        let len = u32_at(zip, 18);
        inflate(&zip[start..start + len])
    }

    fn read_at(zip: &[u8], location: &Value) -> Result<Value> {
        let offset = location["offset"].as_u64().expect("offset") as usize;
        let len = location["length"].as_u64().expect("length") as usize;
        inflate(&zip[offset..offset + len])
    }

    fn release(date: &str) -> Release {
        Release {
            date: date.into(),
            atp_run: "2026-12-27".into(),
            planet: "2026-12-28".into(),
            pipeline_version: "0.10.2".into(),
        }
    }

    fn row(country: Option<&str>, class: Option<&str>, spider: &str, q: Option<&str>) -> Row {
        let mut counts = [0; NUM_COUNTERS];
        counts[counter_index("dump_features")] = 10;
        counts[counter_index("rows")] = 8;
        counts[counter_index("same")] = 5;
        Row {
            country: country.map(Into::into),
            class: class.map(Into::into),
            spider: spider.into(),
            wikidata: q.map(Into::into),
            counts,
        }
    }

    fn cube(date: &str, rows: Vec<Row>) -> Cube {
        Cube {
            release: release(date),
            has: [true; NUM_COUNTERS],
            rows,
        }
    }

    fn modified() -> DosDateTime {
        DosDateTime::of(time::UtcDateTime::from_unix_timestamp(1_795_395_723).unwrap())
    }

    #[test]
    fn test_build_archive() -> Result<()> {
        let mut old = cube("2026-12-23", vec![row(Some("CH"), Some("food"), "a", None)]);
        // An older cube, before `partly_parsed` existed.
        old.has[counter_index("partly_parsed")] = false;
        let cubes = vec![
            old,
            cube(
                "2026-12-30",
                vec![
                    row(Some("CH"), Some("food"), "a", None),
                    row(Some("CH"), Some("food"), "a", Some("Q1")),
                    row(Some("DE"), None, "b", None),
                    row(None, None, "b", None),
                ],
            ),
            // A rerun of the first release: replaces the cube above.
            cube("2026-12-23", vec![row(Some("CH"), Some("food"), "a", None)]),
        ];
        let names = Names {
            wikidata: HashMap::from([(1, "One".to_string())]),
            spiders: HashMap::from([("a".to_string(), "Spider A".to_string())]),
        };
        let zip = build_archive(cubes, &names, modified())?;

        let index = read_index(&zip)?;
        assert_eq!(
            index["counters"].as_array().map(Vec::len),
            Some(COUNTERS.len())
        );
        assert_eq!(index["releases"][0]["date"], "2026-12-23");
        assert_eq!(index["releases"][1]["date"], "2026-12-30");
        assert_eq!(index["releases"][1]["pipeline_version"], "0.10.2");
        // The Wikidata row comes on top, so it is not in the world.
        assert_eq!(index["world"]["dates"], json!(["2026-12-23", "2026-12-30"]));
        assert_eq!(index["world"]["same"], json!([5, 15]));
        assert_eq!(index["world"]["partly_parsed"], json!([0, 0]));
        assert_eq!(index["countries"]["CH"]["same"], json!([5, 5]));
        assert_eq!(index["countries"]["DE"]["dates"], json!(["2026-12-30"]));
        assert_eq!(index["countries"][""]["same"], json!([5]));
        assert_eq!(index["classes"]["food"]["rows"], json!([8, 8]));
        assert_eq!(index["classes"][""]["rows"], json!([16]));

        let spiders = read_at(&zip, &index["files"]["spider.json"])?;
        let a = &spiders["a"];
        assert_eq!(a["name"], "Spider A");
        assert_eq!(a["latest"]["date"], "2026-12-30");
        assert_eq!(a["latest"]["same"], 5);
        assert_eq!(a["sparkline"]["rows"], json!([8, 8]));
        assert_eq!(a["sparkline"]["located_in"], json!([0, 0]));
        assert!(spiders["b"].get("name").is_none());
        assert_eq!(spiders["b"]["sparkline"]["same"], json!([0, 10]));
        let slice = read_at(&zip, a)?;
        let series = slice["series"].as_array().expect("series");
        assert_eq!(series.len(), 2);
        assert_eq!(series[0]["country"], "CH");
        assert_eq!(series[0]["wikidata"], Value::Null);
        assert_eq!(series[0]["same"], json!([5, 5]));
        assert_eq!(series[1]["wikidata"], "Q1");
        assert_eq!(series[1]["dates"], json!(["2026-12-30"]));

        let wikidata = read_at(&zip, &index["files"]["wikidata.json"])?;
        assert_eq!(wikidata["Q1"]["name"], "One");
        assert_eq!(wikidata["Q1"]["latest"]["rows"], 8);
        let q1 = read_at(&zip, &wikidata["Q1"])?;
        assert_eq!(q1["series"][0]["spider"], "a");

        let ch = read_at(&zip, &index["files"]["country/CH.json"])?;
        assert_eq!(ch["classes"]["food"]["same"], json!([5, 5]));
        assert_eq!(ch["spiders"]["a"]["latest"]["same"], 5);
        assert_eq!(ch["wikidata"]["Q1"]["latest"]["same"], 5);
        let de = read_at(&zip, &index["files"]["country/DE.json"])?;
        assert_eq!(de["classes"][""]["rows"], json!([8]));
        assert!(index["files"].get("country/.json").is_none());

        // A standard ZIP: the end of central directory lists every entry,
        // and the central directory starts where it says.
        let end = zip.len() - 22;
        assert_eq!(u32_at(&zip, end), 0x0605_4b50);
        assert_eq!(u16_at(&zip, end + 10), 1 + 2 + 1 + 2 + 1 + 2);
        assert_eq!(u32_at(&zip, u32_at(&zip, end + 16)), 0x0201_4b50);
        Ok(())
    }

    #[test]
    fn test_regions() -> Result<()> {
        let zip = build_archive(
            vec![
                cube("2026-12-23", vec![row(Some("PE"), Some("food"), "a", None)]),
                cube(
                    "2026-12-30",
                    vec![
                        row(Some("CO"), Some("food"), "a", None),
                        row(Some("CO"), Some("food"), "a", Some("Q1")),
                        row(Some("PE"), Some("food"), "a", None),
                        row(Some("PE"), Some("food"), "a", Some("Q1")),
                        row(Some("CH"), Some("food"), "a", None),
                        row(None, Some("food"), "a", None),
                    ],
                ),
            ],
            &Names::default(),
            modified(),
        )?;
        let index = read_index(&zip)?;
        assert_eq!(
            index["regions"],
            json!({"150": ["CH"], "419": ["CO", "PE"]})
        );
        let latam = read_at(&zip, &index["files"]["region/419.json"])?;
        // The Wikidata rows come on top, so they are not in the classes.
        assert_eq!(
            latam["classes"]["food"]["dates"],
            json!(["2026-12-23", "2026-12-30"])
        );
        assert_eq!(latam["classes"]["food"]["same"], json!([5, 10]));
        assert_eq!(latam["spiders"]["a"]["latest"]["same"], 10);
        assert_eq!(latam["wikidata"]["Q1"]["latest"]["same"], 10);
        let europe = read_at(&zip, &index["files"]["region/150.json"])?;
        assert_eq!(europe["spiders"]["a"]["latest"]["same"], 5);
        assert_eq!(europe["wikidata"], json!({}));
        Ok(())
    }

    #[test]
    fn test_counter_missing_in_old_cube() -> Result<()> {
        let mut old = cube("2026-12-23", vec![row(Some("CH"), None, "a", None)]);
        old.has[counter_index("partly_parsed")] = false;
        let new = cube("2026-12-30", vec![row(Some("CH"), None, "a", None)]);
        let zip = build_archive(vec![old, new], &Names::default(), modified())?;
        let index = read_index(&zip)?;
        assert_eq!(index["world"]["partly_parsed"], json!([null, 0]));
        assert_eq!(index["world"]["same"], json!([5, 5]));
        Ok(())
    }

    #[test]
    fn test_padding() -> Result<()> {
        // Enough keys that the index's offsets take a few rounds.
        let rows: Vec<Row> = (0..300)
            .map(|i| row(Some("CH"), Some("food"), &format!("spider_{i}"), None))
            .collect();
        let zip = build_archive(
            vec![cube("2026-12-30", rows)],
            &Names::default(),
            modified(),
        )?;
        let index = read_index(&zip)?;
        let spiders = read_at(&zip, &index["files"]["spider.json"])?;
        for i in [0, 150, 299] {
            let slice = read_at(&zip, &spiders[format!("spider_{i}")])?;
            assert_eq!(slice["series"][0]["same"], json!([5]));
        }
        Ok(())
    }

    #[test]
    fn test_read_cube_and_build() -> Result<()> {
        // A cube as `compute_metrics` writes it.
        let dir = tempfile::tempdir()?;
        let path = super::super::metrics::write_test_cube(dir.path(), "2026-12-30")?;
        let cube = read_cube(&path)?;
        assert_eq!(cube.release.date, "2026-12-30");
        assert!(cube.has.iter().all(|&h| h));
        assert!(!cube.rows.is_empty());
        let zip = build_archive(vec![cube], &Names::default(), modified())?;
        assert_eq!(read_index(&zip)?["releases"][0]["date"], "2026-12-30");
        Ok(())
    }
}
