//! Writes `spider-stats.parquet`: for each AllThePlaces spider, what
//! became of its features, how they matched OpenStreetMap, and how far
//! their tags agree, so that a dashboard can show where conflation goes
//! badly and why; see brawer/osmdiffs#924 and
//! [docs/outputs/SPIDER_STATS.md](../../docs/outputs/SPIDER_STATS.md).
//!
//! One row per spider, sorted by spider, in a single row group, so that
//! a web page can fetch a few columns with few HTTP range requests and a
//! small footer. All numbers are counts, so that a reader can add them
//! up across spiders, countries or brands before dividing.
//!
//! Reads `conflated.parquet` once, and the side files that earlier
//! steps wrote: `alltheplaces.spider-counts.tsv` and
//! `alltheplaces.stats.json` from `import_atp`, and `osm-brands.tsv` and
//! `brand-names.tsv` from `collect_wikidata_ids`.

use super::atp::{fallback, run_stats, spider_counts};
use super::brand_totals;
use super::conflate::deletion::{atp_names, candidate_names};
use super::conflate::diagnostics::{self, SpiderDiagnostics};
use super::conflate::evidence::{compared_tags, has_compared_tag};
use super::conflate::{Agreement, compare_address};
use super::edits::spill::Spill;
use super::wikidata_ids::WIKIDATA_KEYS;
use crate::make_progress_bar;
use crate::matchers::category::main_category;
use crate::matchers::contact::{normalize_email, normalize_url, parse_phone_number};
use crate::matchers::parse_wikidata_ids;
use crate::utils::countries::{Country, country};
use crate::utils::opening_hours;
use crate::utils::parquet::{
    AddressLine, get_address_line, get_binary, get_string, get_struct, get_tags, get_u64,
};
use anyhow::{Context, Result};
use arrow::array::{
    Array, ArrayBuilder, ArrayRef, Float32Array, Float32Builder, ListArray, ListBuilder,
    MapBuilder, MapFieldNames, RecordBatch, StringArray, StringBuilder, StructBuilder,
    TimestampMillisecondBuilder, UInt64Builder,
};
use arrow::datatypes::{DataType, Field, Fields, Schema, TimeUnit};
use geo::Centroid;
use geo_traits::to_geo::ToGeoGeometry;
use indicatif::MultiProgress;
use parquet::arrow::ArrowWriter;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::basic::{Compression, ZstdLevel};
use parquet::file::metadata::KeyValue;
use parquet::file::properties::WriterProperties;
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use wkb::reader::read_wkb;

/// Filename, within `workdir`, of the file [compute_spider_stats]
/// writes.
const FILENAME: &str = "spider-stats.parquet";

/// Filename, within `workdir`, of the side file that names the refs
/// each spider repeats; see [read_repeated_refs].
const REPEATED_REFS_FILENAME: &str = "spider-stats.repeated-refs.json";

/// Share of a spider's features with a repeated `ref` from which
/// [compute_spider_stats] warns: enough to flag a spider whose refs
/// aren't IDs, such as one that gives every store the URL of its store
/// list, but not one where two features out of a thousand share one.
const REPEATED_REFS_WARN_SHARE: f64 = 0.01;

/// The refs that each spider gives to more than one of its features,
/// by spider. Such a `ref` doesn't identify a feature, so the edits
/// take it for no `ref` at all; see brawer/osmdiffs#1121.
pub(in crate::pipeline) type RepeatedRefs = HashMap<String, HashSet<String>>;

/// Path, within `workdir`, of the side file that [compute_spider_stats]
/// writes with the refs that each spider repeats.
pub(in crate::pipeline) fn repeated_refs_path(workdir: &Path) -> PathBuf {
    workdir.join(REPEATED_REFS_FILENAME)
}

/// The refs that each spider repeats, from the side file at `path`
/// that [compute_spider_stats] writes.
pub(in crate::pipeline) fn read_repeated_refs(path: &Path) -> Result<RepeatedRefs> {
    let file = File::open(path).with_context(|| format!("could not open {path:?}"))?;
    let refs: std::collections::BTreeMap<String, Vec<String>> =
        serde_json::from_reader(std::io::BufReader::new(file))
            .with_context(|| format!("could not parse {path:?}"))?;
    Ok(refs
        .into_iter()
        .map(|(spider, refs)| (spider, refs.into_iter().collect()))
        .collect())
}

/// Writes the refs that each spider of `scanned` repeats to `path`, as
/// a JSON object from spider to sorted refs, leaving out spiders that
/// repeat none.
fn write_repeated_refs(scanned: &Scanned, path: &Path) -> Result<()> {
    let refs: std::collections::BTreeMap<&str, Vec<&str>> = scanned
        .spiders
        .iter()
        .filter(|(_, s)| !s.repeated_refs.is_empty())
        .map(|(spider, s)| {
            let refs: Vec<&str> = s.repeated_refs.iter().map(String::as_str).collect();
            (spider.as_str(), refs)
        })
        .collect();
    let tmp = path.with_extension("json.tmp");
    serde_json::to_writer(std::io::BufWriter::new(File::create(&tmp)?), &refs)
        .with_context(|| format!("could not write {tmp:?}"))?;
    std::fs::rename(&tmp, path).with_context(|| format!("could not rename {tmp:?}"))?;
    Ok(())
}

/// Warns about each spider that gives the same `ref` to many of its
/// features, so that the weekly review can report it to AllThePlaces.
fn warn_repeated_refs(scanned: &Scanned) {
    let mut spiders: Vec<(&String, &Spider)> = scanned
        .spiders
        .iter()
        .filter(|(_, s)| {
            s.duplicate_ref_rows() as f64 >= REPEATED_REFS_WARN_SHARE * s.rows as f64
                && s.duplicate_refs() > 0
        })
        .collect();
    spiders.sort_by_key(|(spider, _)| *spider);
    for (spider, s) in spiders {
        log::warn!(
            spider = spider.as_str(),
            rows = s.rows,
            duplicate_refs = s.duplicate_refs(),
            duplicate_ref_rows = s.duplicate_ref_rows();
            "compute_spider_stats: spider repeats refs"
        );
    }
}

/// The ATP tag keys whose values [Spider] checks, for the `values` of
/// `spider-stats.parquet`: the keys of [compared_tags], and dates.
/// Left out are keys whose values are unique to a feature by nature,
/// such as `addr:housenumber` and `ref`: we can't read them, nor does
/// their most common value say anything, and counting their values
/// would take memory for each feature.
const VALUE_KEYS: [&str; 11] = [
    "name",
    "brand",
    "phone",
    "email",
    "website",
    "opening_hours",
    "addr:street",
    "addr:postcode",
    "addr:city",
    "start_date",
    "end_date",
];

/// Whether `value` of `key` is one that we can't read, or `None` if we
/// have no reader for `key`. AllThePlaces writes phone numbers in
/// international format, and dates as `YYYY`, `YYYY-MM` or
/// `YYYY-MM-DD`, so a local number or a timestamp counts as unparsed.
fn unparsed(key: &str, value: &str) -> Option<bool> {
    let parts = || value.split(';').map(str::trim).filter(|p| !p.is_empty());
    Some(match key {
        "opening_hours" => opening_hours::parse(value).is_none(),
        "phone" => parts().any(|p| parse_phone_number(p).is_none()),
        "email" => parts().any(|p| normalize_email(p).is_none()),
        "website" => parts().any(|p| normalize_url(p).is_none()),
        "start_date" | "end_date" => !is_date(value.trim()),
        _ => return None,
    })
}

/// Whether `value` is a date as `YYYY`, `YYYY-MM` or `YYYY-MM-DD`.
fn is_date(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    parts.len() <= 3
        && parts
            .iter()
            .zip([4, 2, 2])
            .all(|(p, len)| p.len() == len && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Upper bounds, in meters, of the bins of the `distance_m` histogram;
/// the last bin has no upper bound.
pub(in crate::pipeline) const DISTANCE_BINS_M: [f32; 7] =
    [1.0, 10.0, 25.0, 50.0, 100.0, 250.0, 1000.0];

/// Computes the stats of every spider from `conflated` and the side
/// files in `workdir`, and writes them to `workdir/spider-stats.parquet`,
/// unless that is already newer than `conflated`. `previous` is the
/// basename of the last published file, if any, which the new file
/// names in its key-value metadata ([PREVIOUS_KEY]).
pub fn compute_spider_stats(
    conflated: &Path,
    previous: Option<&str>,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<PathBuf> {
    let out = workdir.join(FILENAME);
    let repeated_refs = repeated_refs_path(workdir);
    if super::is_current(&[&out, &repeated_refs], &[conflated])? {
        return Ok(out);
    }

    let counts: HashMap<String, spider_counts::SpiderCounts> =
        spider_counts::read(&spider_counts::path(workdir))?
            .into_iter()
            .map(|c| (c.spider.clone(), c))
            .collect();
    let mut run_stats = run_stats::read(workdir)?.unwrap_or_default();
    let fallbacks = fallback::read(workdir)?.unwrap_or_default();
    let fallbacks = fallbacks.by_spider();
    // A spider whose features come from an older run gets that run's
    // statistics, which describe its features. Its source file is still
    // the one the latest run names, since that is where it lives now.
    for f in fallbacks.values() {
        let mut stats = f.run_stats();
        stats.filename = run_stats.get(&f.spider).and_then(|s| s.filename.clone());
        run_stats.insert(f.spider.clone(), stats);
    }
    let latest_run = super::read_cached_atp_metadata(workdir)
        .map(|m| m.start_time)
        .ok();
    let osm_brands = brand_totals::read_features(workdir)?;
    let names = brand_totals::read_names(workdir)?;
    let diagnostics = diagnostics::read(&diagnostics::path(workdir))?;

    let stats = scan_conflated(conflated, progress, workdir)?;
    warn_repeated_refs(&stats);
    write_repeated_refs(&stats, &repeated_refs)?;

    let mut spiders: BTreeSet<&str> = counts.keys().map(String::as_str).collect();
    spiders.extend(run_stats.keys().map(String::as_str));
    spiders.extend(stats.spiders.keys().map(String::as_str));
    let empty = Spider::default();
    let rows: Vec<Row> = spiders
        .into_iter()
        .map(|spider| Row {
            spider,
            counts: counts.get(spider),
            run_stats: run_stats.get(spider),
            fallback: fallbacks.get(spider).copied(),
            atp_run: fallbacks.get(spider).map(|f| f.start_time).or(latest_run),
            diagnostics: diagnostics.get(spider),
            stats: stats.spiders.get(spider).unwrap_or(&empty),
        })
        .collect();
    let lookups = Lookups {
        osm_brands: &osm_brands,
        names: &names,
        deletions: &stats.deletions,
        name_deletions: &stats.name_deletions,
    };
    write(&rows, &lookups, previous, &out)?;
    log::info!(
        spiders = rows.len(),
        previous,
        conflated_rows = stats.rows,
        deletion_candidates = stats.deletions.values().sum::<u64>(),
        name_deletion_candidates = stats.name_candidates,
        spiders_repeating_refs = stats
            .spiders
            .values()
            .filter(|s| s.duplicate_refs() > 0)
            .count(),
        distinct_values = stats
            .spiders
            .values()
            .flat_map(|s| &s.values)
            .map(|v| v.counts.len())
            .sum::<usize>(),
        bytes = std::fs::metadata(&out)?.len();
        "compute_spider_stats: done"
    );
    Ok(out)
}

/// What one row of `conflated.parquet` contributes to the stats.
#[derive(Debug, Default)]
struct RowInfo {
    /// `None` for a deletion candidate, which has no ATP side.
    spider: Option<String>,
    relation: Relation,
    rule: Option<String>,
    distance_m: Option<f32>,
    /// Whether a `same` row matched at the position corrected for a
    /// Google Maps camera center (`match.evidence.position`).
    camera_corrected: bool,
    /// Of the ATP feature, or for a deletion candidate, of the OSM one.
    country: Option<Country>,
    /// The brand, operator and network IDs of the ATP feature, or for a
    /// deletion candidate, of the OSM one.
    wikidata: Vec<u64>,
    /// The normalized brand, operator and network names of the ATP
    /// feature, or for a deletion candidate by name, of the OSM one;
    /// see [atp_names] and [candidate_names].
    names: Vec<String>,
    category: Option<String>,
    /// For each tag of [compared_tags] that the ATP feature has, its
    /// position there, how it compares with OSM, and for some tags,
    /// the kind of agreement or difference, such as `small`.
    tags: Vec<(usize, TagState, Option<&'static str>)>,
    /// For each key of [VALUE_KEYS] that the ATP feature has, its
    /// position there, a hash of the value, and whether it is
    /// [unparsed].
    values: Vec<(usize, u64, Option<bool>)>,
    opening_hours: Option<String>,
    /// The OSM feature of a `same` row, as `id * 4 + type`.
    osm_ref: Option<u64>,
    /// For a `same` row, how far the ATP feature lies east and north of
    /// the OSM one, in meters, from centroid to centroid.
    offset: Option<(f32, f32)>,
    /// Hash of the ATP geometry, to find features at the same position.
    position: Option<u64>,
    /// The centroid of the ATP geometry, as longitude and latitude.
    location: Option<(f64, f64)>,
    /// ATP's `ref`, the spider's own ID for the feature, unless blank.
    atp_ref: Option<String>,
    /// What became of the ATP address, or `None` if `conflated.parquet`
    /// is from before its `address` column.
    address: Option<AddressState>,
    /// For a `same` row with an `address` that has `addr:street`, how
    /// it compares with the OSM feature's `addr:street` and
    /// `addr:housenumber`, or `None` if OSM lacks either.
    address_agreement: Option<Agreement>,
}

/// What became of the address of an ATP feature in `conflated.parquet`,
/// for the `addresses` of `spider-stats.parquet`; see
/// brawer/osmdiffs#1158 and `docs/outputs/SPIDER_STATS.md`.
///
/// An address is *fine* if it locates the building, as needed to send
/// a letter: a house number, a block or a kilometre, or a line that
/// says there is no house number, along with what it belongs to, such
/// as a street, a place or a housing estate. It is *coarse* if it
/// names only an area, such as a city, a postcode or a street.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AddressState {
    /// No address at all, or only the country.
    NoAddress,
    /// Only areas: a city, postcode, suburb, state and such, but none
    /// of [FINE_ATP_KEYS]. Or an `address` was found, but it names
    /// only a street, as some Turkish lines do.
    Coarse,
    /// A fine address, with one of [FINE_ATP_KEYS], that we couldn't
    /// turn into OSM tags: no street and house number were found in
    /// it, or no street of that name is unique nearby in OSM.
    FineUnparsed,
    /// A fine `address` was found, but some of the one-line address
    /// went into none of its tags: `atp.address_line.unparsed` isn't
    /// empty.
    PartlyParsed,
    /// A fine `address` was found, and all of the one-line address was
    /// understood, or ATP gave street and house number apart.
    Parsed,
}

impl AddressState {
    /// The names of the counts in `addresses`. The first four add up
    /// to the rows; `partly_parsed` counts some of `fine` again, and
    /// the last three count `same` rows whose OSM feature already has
    /// `addr:street` and `addr:housenumber`, by how ours compares; see
    /// [AGREEMENT_OFFSET].
    pub(super) const NAMES: [&str; 8] = [
        "no_address",
        "coarse",
        "fine_unparsed",
        "fine",
        "partly_parsed",
        "osm_same",
        "osm_other_street",
        "osm_other_housenumber",
    ];

    /// The positions in [AddressState::NAMES] of the counts that a row
    /// in this state adds to.
    pub(super) fn counts(self) -> &'static [usize] {
        match self {
            AddressState::NoAddress => &[0],
            AddressState::Coarse => &[1],
            AddressState::FineUnparsed => &[2],
            AddressState::PartlyParsed => &[3, 4],
            AddressState::Parsed => &[3],
        }
    }
}

/// The position in [AddressState::NAMES] of `osm_same`, followed by
/// `osm_other_street` and `osm_other_housenumber`.
const AGREEMENT_OFFSET: usize = 5;

/// The position in [AddressState::NAMES] of the count for `agreement`.
fn agreement_index(agreement: Agreement) -> usize {
    AGREEMENT_OFFSET
        + match agreement {
            Agreement::Same => 0,
            Agreement::OtherStreet => 1,
            Agreement::OtherHousenumber => 2,
        }
}

/// Keys of ATP or `address` tags that name an area, not a building;
/// see [AddressState::Coarse].
const COARSE_KEYS: [&str; 12] = [
    "addr:city",
    "addr:postcode",
    "addr:suburb",
    "addr:district",
    "addr:subdistrict",
    "addr:neighbourhood",
    "addr:quarter",
    "addr:hamlet",
    "addr:place",
    "addr:county",
    "addr:province",
    "addr:state",
];

/// Keys of `address` tags that locate a building on its street, place
/// or estate; see [AddressState].
const FINE_KEYS: [&str; 5] = [
    "addr:housenumber",
    "nohousenumber",
    "addr:milestone",
    "addr:street:corner",
    "addr:conscriptionnumber",
];

/// Keys of ATP tags that give a fine address, whether or not we can
/// turn it into OSM tags; see [AddressState::FineUnparsed]. The first
/// three may hold a one-line address, which conflate splits.
const FINE_ATP_KEYS: [&str; 6] = [
    "addr:street",
    "addr:street_address",
    "addr:full",
    "addr:housenumber",
    "addr:block_number",
    "addr:conscriptionnumber",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Relation {
    #[default]
    Same,
    LocatedIn,
    MissingInOsm,
    DeletionCandidate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TagState {
    Agreeing,
    Differing,
    MissingInOsm,
}

/// What we count for one brand, operator or network of a spider in one
/// country.
#[derive(Debug, Default)]
struct Brand {
    atp_features: u64,
    same: u64,
    located_in: u64,
    missing_in_osm: u64,
    /// The main categories of the ATP features, so that the OSM total
    /// counts features of the same kinds only.
    categories: HashSet<String>,
    /// The normalized brand, operator and network names of the ATP
    /// features, to attribute deletion candidates by name.
    names: HashSet<String>,
    offsets: Vec<(f32, f32)>,
    locations: Vec<(f64, f64)>,
}

/// What we count for one key of [VALUE_KEYS] of a spider.
#[derive(Debug, Default)]
struct Values {
    features: u64,
    /// `None` if we can't tell for the key.
    unparsed: Option<u64>,
    /// Features by the hash of their value.
    counts: HashMap<u64, u32>,
}

impl Values {
    /// The features with the most common value.
    fn top(&self) -> u64 {
        self.counts.values().copied().max().map_or(0, u64::from)
    }
}

/// What we count for one spider from `conflated.parquet`.
#[derive(Debug, Default)]
struct Spider {
    rows: u64,
    same: u64,
    /// `same` rows matched at the position corrected for a Google Maps
    /// camera center.
    same_camera_corrected: u64,
    located_in: u64,
    missing_in_osm: u64,
    rules: HashMap<String, u64>,
    distance_m: [u64; DISTANCE_BINS_M.len() + 1],
    /// Per tag of [compared_tags]: ATP features with the tag, and how
    /// many of them agree, differ, or have no such tag in OSM.
    tags: Vec<[u64; 4]>,
    /// Rows by tag of [compared_tags] and kind of agreement or
    /// difference.
    tag_kinds: HashMap<(usize, &'static str), u64>,
    /// Per key of [VALUE_KEYS], over all rows.
    values: Vec<Values>,
    opening_hours: HashMap<String, u64>,
    osm_refs: HashMap<u64, u64>,
    /// Like `osm_refs` and `positions`, but per [kind]: features of
    /// different kinds or brands at one spot, such as a car dealer's
    /// sales and service, or Renault and Dacia at one dealer, are what
    /// OpenStreetMap expects; see brawer/osmdiffs#975.
    osm_refs_same_kind: HashMap<(u64, u64), u64>,
    offsets: Vec<(f32, f32)>,
    positions: HashMap<u64, u64>,
    positions_same_kind: HashMap<(u64, u64), u64>,
    locations: Vec<(f64, f64)>,
    /// By country and Wikidata ID; 0 for features without one.
    brands: HashMap<(Option<Country>, u64), Brand>,
    /// Rows by country, counted as [AddressState::counts] says.
    addresses: HashMap<Option<Country>, [u64; AddressState::NAMES.len()]>,
    /// Refs that more than one row has; see [add_repeated_refs].
    duplicate_refs: u64,
    /// Rows whose `ref` another row has too.
    duplicate_ref_rows: u64,
    /// The refs that more than one row has, sorted; see
    /// brawer/osmdiffs#1121.
    repeated_refs: Vec<String>,
}

impl Spider {
    fn add(&mut self, row: RowInfo) {
        self.rows += 1;
        match row.relation {
            Relation::Same => self.same += 1,
            Relation::LocatedIn => self.located_in += 1,
            Relation::MissingInOsm => self.missing_in_osm += 1,
            Relation::DeletionCandidate => {}
        }
        if row.relation == Relation::Same && row.camera_corrected {
            self.same_camera_corrected += 1;
        }
        if let Some(rule) = row.rule {
            *self.rules.entry(rule).or_default() += 1;
        }
        if row.relation == Relation::Same
            && let Some(d) = row.distance_m
        {
            let bin = DISTANCE_BINS_M.partition_point(|&upper| upper <= d);
            self.distance_m[bin] += 1;
        }
        if self.tags.is_empty() {
            self.tags = vec![[0; 4]; compared_tags().count()];
        }
        for (i, state, kind) in row.tags {
            if let Some(kind) = kind {
                *self.tag_kinds.entry((i, kind)).or_default() += 1;
            }
            let t = &mut self.tags[i];
            t[0] += 1;
            match state {
                TagState::Agreeing => t[1] += 1,
                TagState::Differing => t[2] += 1,
                TagState::MissingInOsm => t[3] += 1,
            }
        }
        if self.values.is_empty() {
            self.values = (0..VALUE_KEYS.len()).map(|_| Values::default()).collect();
        }
        for (i, hash, unparsed) in row.values {
            let v = &mut self.values[i];
            v.features += 1;
            if let Some(unparsed) = unparsed {
                *v.unparsed.get_or_insert(0) += u64::from(unparsed);
            }
            *v.counts.entry(hash).or_default() += 1;
        }
        if let Some(oh) = row.opening_hours {
            *self.opening_hours.entry(oh).or_default() += 1;
        }
        let kind = kind(row.category.as_deref(), &row.wikidata);
        if let Some(r) = row.osm_ref {
            *self.osm_refs.entry(r).or_default() += 1;
            *self.osm_refs_same_kind.entry((r, kind)).or_default() += 1;
        }
        if let Some(offset) = row.offset {
            self.offsets.push(offset);
        }
        if let Some(p) = row.position {
            *self.positions.entry(p).or_default() += 1;
            *self.positions_same_kind.entry((p, kind)).or_default() += 1;
        }
        if let Some(l) = row.location {
            self.locations.push(l);
        }
        if let Some(state) = row.address {
            let counts = self.addresses.entry(row.country).or_default();
            for &i in state.counts() {
                counts[i] += 1;
            }
            if let Some(agreement) = row.address_agreement {
                counts[agreement_index(agreement)] += 1;
            }
        }
        let ids = if row.wikidata.is_empty() {
            vec![0]
        } else {
            row.wikidata
        };
        for id in ids {
            let brand = self.brands.entry((row.country, id)).or_default();
            brand.atp_features += 1;
            match row.relation {
                Relation::Same => brand.same += 1,
                Relation::LocatedIn => brand.located_in += 1,
                Relation::MissingInOsm => brand.missing_in_osm += 1,
                Relation::DeletionCandidate => {}
            }
            if let Some(c) = &row.category
                && !brand.categories.contains(c)
            {
                brand.categories.insert(c.clone());
            }
            for name in &row.names {
                if !brand.names.contains(name) {
                    brand.names.insert(name.clone());
                }
            }
            if let Some(offset) = row.offset {
                brand.offsets.push(offset);
            }
            if let Some(l) = row.location {
                brand.locations.push(l);
            }
        }
    }

    /// ATP features whose OSM feature also matched another feature of
    /// this spider.
    fn shared_osm_features(&self) -> u64 {
        self.osm_refs.values().filter(|&&n| n > 1).sum()
    }

    /// ATP features at the same position as another feature of this
    /// spider.
    fn shared_positions(&self) -> u64 {
        self.positions.values().filter(|&&n| n > 1).sum()
    }

    /// Like [Spider::shared_osm_features], but only among features of
    /// the same [kind].
    fn shared_osm_features_same_kind(&self) -> u64 {
        self.osm_refs_same_kind.values().filter(|&&n| n > 1).sum()
    }

    /// Like [Spider::shared_positions], but only among features of the
    /// same [kind].
    fn shared_positions_same_kind(&self) -> u64 {
        self.positions_same_kind.values().filter(|&&n| n > 1).sum()
    }

    /// Refs that more than one feature of this spider has.
    fn duplicate_refs(&self) -> u64 {
        self.duplicate_refs
    }

    /// ATP features whose `ref` another feature of this spider has too.
    fn duplicate_ref_rows(&self) -> u64 {
        self.duplicate_ref_rows
    }

    /// The most common `opening_hours` of the ATP features, or `None`
    /// if none have any. Of several equally common values, the
    /// smallest, so that the result doesn't depend on hashing.
    fn opening_hours_top(&self) -> Option<(&str, u64)> {
        self.opening_hours
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
            .map(|(v, n)| (v.as_str(), *n))
    }

    /// The share of ATP features with `opening_hours` that have the
    /// most common value, or `None` if none have any.
    fn opening_hours_top_share(&self) -> Option<f32> {
        let total: u64 = self.opening_hours.values().sum();
        let (_, top) = self.opening_hours_top()?;
        Some(top as f32 / total as f32)
    }
}

/// A hash of what kind of feature this is: its main category, such as
/// `shop=car`, and its brand, operator and network Wikidata IDs, so
/// that features at one spot count as stacked only if they are the same
/// kind of thing of the same brand.
fn kind(category: Option<&str>, wikidata: &[u64]) -> u64 {
    let mut ids = wikidata.to_vec();
    ids.sort_unstable();
    ids.dedup();
    let mut hasher = std::hash::DefaultHasher::new();
    category.hash(&mut hasher);
    ids.hash(&mut hasher);
    hasher.finish()
}

/// The median of the east and north components of `offsets`, each
/// on its own, or `None` if there are none.
fn median_offset(offsets: &[(f32, f32)]) -> Option<(f32, f32)> {
    if offsets.is_empty() {
        return None;
    }
    let median = |mut values: Vec<f32>| {
        let mid = values.len() / 2;
        let (_, m, _) = values.select_nth_unstable_by(mid, f32::total_cmp);
        *m
    };
    Some((
        median(offsets.iter().map(|o| o.0).collect()),
        median(offsets.iter().map(|o| o.1).collect()),
    ))
}

/// A box in degrees of longitude and latitude, in the GeoParquet
/// `bbox` convention: `xmin > xmax` for one that crosses the
/// antimeridian.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct BBox {
    xmin: f32,
    ymin: f32,
    xmax: f32,
    ymax: f32,
}

/// [trimmed_bbox] may leave out one in this many locations as
/// outliers, such as a feature that a spider put on Null Island.
const BBOX_TRIM: usize = 50;

/// The smallest box that holds all but one in [BBOX_TRIM] of
/// `locations` along each axis, or `None` if there are none. Along
/// longitude, the box may cross the antimeridian, if that makes it
/// narrower. The box is rounded outward to `f32`, so it holds the
/// locations it covers.
fn trimmed_bbox(locations: &[(f64, f64)]) -> Option<BBox> {
    if locations.is_empty() {
        return None;
    }
    let keep = locations.len() - locations.len() / BBOX_TRIM;
    let sorted = |f: fn(&(f64, f64)) -> f64| {
        let mut v: Vec<f64> = locations.iter().map(f).collect();
        v.sort_unstable_by(f64::total_cmp);
        v
    };
    let (xmin, xmax) = shortest_arc(&sorted(|l| l.0), keep);
    let (ymin, ymax) = shortest_interval(&sorted(|l| l.1), keep);
    Some(BBox {
        xmin: round_down(xmin),
        ymin: round_down(ymin),
        xmax: round_up(xmax),
        ymax: round_up(ymax),
    })
}

/// The narrowest interval that holds `keep` of the `sorted` values;
/// the first one, if several are as narrow.
fn shortest_interval(sorted: &[f64], keep: usize) -> (f64, f64) {
    (0..=sorted.len() - keep)
        .map(|i| (sorted[i], sorted[i + keep - 1]))
        .min_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
        .expect("keep <= sorted.len()")
}

/// Like [shortest_interval] for `sorted` longitudes, which may wrap
/// around the antimeridian: then the start is greater than the end. An
/// arc that doesn't wrap wins over an equally narrow one that does.
fn shortest_arc(sorted: &[f64], keep: usize) -> (f64, f64) {
    let n = sorted.len();
    (0..n)
        .map(|i| {
            let j = i + keep - 1;
            if j < n {
                (sorted[j] - sorted[i], (sorted[i], sorted[j]))
            } else {
                (
                    sorted[j - n] + 360.0 - sorted[i],
                    (sorted[i], sorted[j - n]),
                )
            }
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .expect("keep >= 1")
        .1
}

/// The greatest `f32` that is no greater than `v`.
fn round_down(v: f64) -> f32 {
    let f = v as f32;
    if f64::from(f) > v { f.next_down() } else { f }
}

/// The least `f32` that is no less than `v`.
fn round_up(v: f64) -> f32 {
    let f = v as f32;
    if f64::from(f) < v { f.next_up() } else { f }
}

/// Deletion candidates by name, as numbers from 0, by country and
/// normalized name. A candidate with several names appears under each.
type NameDeletions = HashMap<Option<Country>, HashMap<String, Vec<u32>>>;

#[derive(Debug, Default)]
struct Scanned {
    rows: u64,
    spiders: HashMap<String, Spider>,
    /// Deletion candidates by country and Wikidata ID.
    deletions: HashMap<(Option<Country>, u64), u64>,
    /// How many deletion candidates by name there are.
    name_candidates: u32,
    name_deletions: NameDeletions,
}

impl Scanned {
    fn add(&mut self, row: RowInfo) {
        self.rows += 1;
        if row.relation == Relation::DeletionCandidate {
            for &id in &row.wikidata {
                *self.deletions.entry((row.country, id)).or_default() += 1;
            }
            if !row.names.is_empty() {
                let by_name = self.name_deletions.entry(row.country).or_default();
                for name in row.names {
                    by_name.entry(name).or_default().push(self.name_candidates);
                }
                self.name_candidates += 1;
            }
            return;
        }
        let Some(spider) = &row.spider else { return };
        if !self.spiders.contains_key(spider) {
            self.spiders.insert(spider.clone(), Spider::default());
        }
        self.spiders.get_mut(spider).expect("inserted").add(row);
    }
}

/// Bytes of `(spider, ref)` pairs that [scan_conflated] buffers before
/// it sorts them and writes them to disk; see [Spill].
const REFS_SPILL_BYTES: usize = super::EXTERNAL_SORT_CHUNK_BYTES / 8;

/// Reads `conflated`, spilling the refs of its features to a temporary
/// file in `workdir` to find those that repeat, so that the heap never
/// holds the refs of all features.
fn scan_conflated(conflated: &Path, progress: &MultiProgress, workdir: &Path) -> Result<Scanned> {
    let builder = ParquetRecordBatchReaderBuilder::try_new(File::open(conflated)?)?;
    let num_rows = builder.metadata().file_metadata().num_rows() as u64;
    let bar = make_progress_bar(progress, "spider_stats", num_rows, "conflated rows");
    let mut scanned = Scanned::default();
    let mut refs: Spill<(String, String), ()> = Spill::new(workdir, "refs", REFS_SPILL_BYTES)?;
    for batch in builder.build()? {
        let batch = batch?;
        let rows: Vec<RowInfo> = (0..batch.num_rows())
            .into_par_iter()
            .map(|i| row_info(&batch, i))
            .collect::<Result<_>>()?;
        bar.inc(rows.len() as u64);
        for mut row in rows {
            if let (Some(spider), Some(r)) = (&row.spider, row.atp_ref.take()) {
                refs.push((spider.clone(), r), &())?;
            }
            scanned.add(row);
        }
    }
    add_repeated_refs(&mut scanned, refs.sorted()?.map(|r| r.map(|(key, ())| key)))?;
    bar.finish();
    Ok(scanned)
}

/// Counts the refs that each spider repeats from `refs`, the
/// `(spider, ref)` of every feature that has a ref, sorted.
fn add_repeated_refs(
    scanned: &mut Scanned,
    refs: impl Iterator<Item = Result<(String, String)>>,
) -> Result<()> {
    let mut finish = |key: Option<(String, String)>, n: u64| {
        if let Some((spider, r)) = key
            && n > 1
            && let Some(s) = scanned.spiders.get_mut(&spider)
        {
            s.duplicate_refs += 1;
            s.duplicate_ref_rows += n;
            s.repeated_refs.push(r);
        }
    };
    let mut current: Option<(String, String)> = None;
    let mut n = 0u64;
    for key in refs {
        let key = key?;
        if current.as_ref() == Some(&key) {
            n += 1;
        } else {
            finish(current.replace(key), n);
            n = 1;
        }
    }
    finish(current, n);
    Ok(())
}

fn row_info(batch: &RecordBatch, row: usize) -> Result<RowInfo> {
    let m = get_struct(batch, "match")?;
    let relation = match get_string(m, "relation", row)?.as_str() {
        "same" => Relation::Same,
        "located_in" => Relation::LocatedIn,
        "missing_in_osm" => Relation::MissingInOsm,
        "deletion_candidate" => Relation::DeletionCandidate,
        // A relation added later; see CONFLATED_PARQUET.md.
        _ => return Ok(RowInfo::default()),
    };
    let evidence = get_struct(m, "evidence")?;
    let rule = string_or_null(evidence, "rule", row)?;
    let distance_m = f32_or_null(evidence, "distance_m", row)?;
    let agreeing = string_list(evidence, "agreeing_tags", row)?;
    // Not in files from before the camera correction.
    let camera_corrected = evidence.column_by_name("position").is_some()
        && string_or_null(evidence, "position", row)?.as_deref() == Some("google_camera_coords");

    let atp = get_struct(batch, "atp")?;
    let osm = get_struct(batch, "osm")?;
    let osm_tags = if osm.is_null(row) {
        Vec::new()
    } else {
        get_tags(osm, "tags", row)?
    };
    let osm_tag_refs = || osm_tags.iter().map(|(k, v)| (k.as_str(), v.as_str()));

    if relation == Relation::DeletionCandidate {
        let geometry = get_binary(batch, "osm_geometry", row)?;
        // Only candidates by name: the Swiss transit signals don't go
        // by name, though their stops often have an operator.
        let names = if rule.as_deref() == Some("name") {
            candidate_names(osm_tag_refs())
        } else {
            Vec::new()
        };
        return Ok(RowInfo {
            relation,
            country: wkb_country(&geometry),
            wikidata: wikidata_ids(osm_tag_refs()),
            names,
            ..Default::default()
        });
    }
    if atp.is_null(row) {
        return Ok(RowInfo::default());
    }
    let atp_tags = get_tags(atp, "tags", row)?;
    let atp_tag_refs = || atp_tags.iter().map(|(k, v)| (k.as_str(), v.as_str()));
    let spider = get_string(get_struct(atp, "fetched")?, "spider", row)?;
    let geometry = get_binary(batch, "atp_geometry", row)?;
    let location = wkb_centroid(&geometry);
    let position = {
        let mut hasher = std::hash::DefaultHasher::new();
        geometry.hash(&mut hasher);
        hasher.finish()
    };

    // An ATM's or money transfer agent's hours don't count for its
    // spider's opening hours: they differ from the bank's or store's
    // they belong to, and the edits suggest none for them; see
    // [crate::matchers::host_service].
    let service = crate::matchers::host_service::service_of(atp_tag_refs()).is_some();
    let mut tags = Vec::new();
    if relation == Relation::Same {
        for (i, name) in compared_tags().enumerate() {
            if !has_compared_tag(name, atp_tag_refs()) || (service && name == "opening_hours") {
                continue;
            }
            let state = if agreeing.iter().any(|a| a == name) {
                TagState::Agreeing
            } else if has_compared_tag(name, osm_tag_refs()) {
                TagState::Differing
            } else {
                TagState::MissingInOsm
            };
            let kind = if name == "opening_hours" && state != TagState::MissingInOsm {
                opening_hours_kind(&atp_tags, &osm_tags)
            } else {
                None
            };
            tags.push((i, state, kind));
        }
    }
    let values = VALUE_KEYS
        .iter()
        .enumerate()
        .filter_map(|(i, key)| {
            let (_, value) = atp_tags.iter().find(|(k, _)| k == key)?;
            if value.trim().is_empty() {
                return None;
            }
            let mut hasher = std::hash::DefaultHasher::new();
            value.hash(&mut hasher);
            Some((i, hasher.finish(), unparsed(key, value)))
        })
        .collect();
    let (osm_ref, offset) = if relation == Relation::Same {
        let kind = match get_string(osm, "type", row)?.as_str() {
            "node" => 1,
            "way" => 2,
            _ => 3,
        };
        let osm_geometry = get_binary(batch, "osm_geometry", row)?;
        (
            Some(get_u64(osm, "id", row)? * 4 + kind),
            wkb_offset(&geometry, &osm_geometry),
        )
    } else {
        (None, None)
    };
    Ok(RowInfo {
        spider: Some(spider),
        relation,
        rule,
        distance_m,
        camera_corrected,
        country: location.and_then(|(x, y)| country(x, y)),
        wikidata: wikidata_ids(atp_tag_refs()),
        names: atp_names(atp_tag_refs()),
        category: main_category(atp_tag_refs()),
        tags,
        values,
        opening_hours: atp_tag_refs()
            .find(|(k, _)| *k == "opening_hours" && !service)
            .map(|(_, v)| v.to_string()),
        osm_ref,
        offset,
        position: Some(position),
        location,
        atp_ref: atp_tag_refs()
            .find(|(k, v)| *k == "ref" && !v.trim().is_empty())
            .map(|(_, v)| v.to_string()),
        address: address_state(batch, row, &atp_tags, get_address_line(atp, row)?.as_ref())?,
        address_agreement: match relation {
            Relation::Same => address_agreement(batch, row, osm_tag_refs())?,
            _ => None,
        },
    })
}

/// How the `address` of `row`, if it has `addr:street`, compares with
/// `osm`, the tags of the matched OSM feature; `None` if either lacks
/// a street and house number, or `batch` has no `address` column.
fn address_agreement<'t>(
    batch: &RecordBatch,
    row: usize,
    osm: impl Iterator<Item = (&'t str, &'t str)>,
) -> Result<Option<Agreement>> {
    let Some(address) = batch.column_by_name("address") else {
        return Ok(None);
    };
    let address = address
        .as_any()
        .downcast_ref::<arrow::array::StructArray>()
        .context("address is not a struct")?;
    if address.is_null(row) {
        return Ok(None);
    }
    let tags = get_tags(address, "tags", row)?;
    let has = |key: &str| tags.iter().any(|(k, v)| k == key && !v.trim().is_empty());
    if !has("addr:street") || !has("addr:housenumber") {
        return Ok(None);
    }
    Ok(compare_address(&tags, osm))
}

/// What became of the address of the ATP feature of `row`, whose tags
/// are `atp_tags` and whose one-line address is `line`
/// (`atp.address_line`), or `None` if `batch` has no `address` column,
/// as in files from before brawer/osmdiffs#1158.
pub(super) fn address_state(
    batch: &RecordBatch,
    row: usize,
    atp_tags: &[(String, String)],
    line: Option<&AddressLine>,
) -> Result<Option<AddressState>> {
    let Some(address) = batch.column_by_name("address") else {
        return Ok(None);
    };
    let address = address
        .as_any()
        .downcast_ref::<arrow::array::StructArray>()
        .context("address is not a struct")?;
    let has = |tags: &[(String, String)], keys: &[&str]| {
        tags.iter()
            .any(|(k, v)| keys.contains(&k.as_str()) && !v.trim().is_empty())
    };
    // An address with only a `context`, and no tags, is none either.
    let tags = match address.is_null(row) {
        true => Vec::new(),
        false => get_tags(address, "tags", row)?,
    };
    if tags.is_empty() {
        return Ok(Some(if line.is_some() || has(atp_tags, &FINE_ATP_KEYS) {
            AddressState::FineUnparsed
        } else if has(atp_tags, &COARSE_KEYS) {
            AddressState::Coarse
        } else {
            AddressState::NoAddress
        }));
    }
    if !has(&tags, &FINE_KEYS) {
        return Ok(Some(AddressState::Coarse));
    }
    // Files from before brawer/osmdiffs#1318 have the unparsed runs
    // in `address.unparsed`, not in `atp.address_line.unparsed`.
    let partly = match address.column_by_name("unparsed") {
        Some(unparsed) => {
            unparsed
                .as_any()
                .downcast_ref::<ListArray>()
                .context("address.unparsed is not a list")?
                .value_length(row)
                > 0
        }
        None => line.is_some_and(|l| !l.unparsed.is_empty()),
    };
    Ok(Some(if partly {
        AddressState::PartlyParsed
    } else {
        AddressState::Parsed
    }))
}

/// How the `opening_hours` of `atp` and `osm` agree or differ, as
/// [opening_hours::difference] says, or `None` if they are the same
/// text or one of them has none.
fn opening_hours_kind(atp: &[(String, String)], osm: &[(String, String)]) -> Option<&'static str> {
    let value = |tags: &[(String, String)]| {
        tags.iter()
            .find(|(k, _)| k == "opening_hours")
            .map(|(_, v)| v.clone())
    };
    let (a, o) = (value(atp)?, value(osm)?);
    opening_hours::difference(&a, &o).map(opening_hours::Difference::as_str)
}

/// How far the centroid of `atp` lies east and north of the centroid
/// of `osm`, in meters.
fn wkb_offset(atp: &[u8], osm: &[u8]) -> Option<(f32, f32)> {
    let a = read_wkb(atp).ok()?.to_geometry().centroid()?;
    let o = read_wkb(osm).ok()?.to_geometry().centroid()?;
    const METERS_PER_DEGREE: f64 = 111_320.0;
    let east = (a.x() - o.x()) * METERS_PER_DEGREE * o.y().to_radians().cos();
    let north = (a.y() - o.y()) * METERS_PER_DEGREE;
    Some((east as f32, north as f32))
}

/// The distinct brand, operator and network Wikidata IDs in `tags`.
pub(super) fn wikidata_ids<'a>(tags: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<u64> {
    let mut ids: Vec<u64> = tags
        .filter(|(k, _)| WIKIDATA_KEYS.contains(k))
        .flat_map(|(_, v)| parse_wikidata_ids(v))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// The centroid of a WKB geometry, as longitude and latitude.
pub(super) fn wkb_centroid(wkb: &[u8]) -> Option<(f64, f64)> {
    let c = read_wkb(wkb).ok()?.to_geometry().centroid()?;
    Some((c.x(), c.y()))
}

/// The country at the centroid of a WKB geometry.
fn wkb_country(wkb: &[u8]) -> Option<Country> {
    let (x, y) = wkb_centroid(wkb)?;
    country(x, y)
}

fn string_or_null(
    src: &arrow::array::StructArray,
    name: &str,
    row: usize,
) -> Result<Option<String>> {
    let col = src
        .column_by_name(name)
        .with_context(|| format!("missing column '{name}'"))?
        .as_any()
        .downcast_ref::<StringArray>()
        .with_context(|| format!("column '{name}' is not a string"))?;
    Ok((!col.is_null(row)).then(|| col.value(row).to_string()))
}

fn f32_or_null(src: &arrow::array::StructArray, name: &str, row: usize) -> Result<Option<f32>> {
    let col = src
        .column_by_name(name)
        .with_context(|| format!("missing column '{name}'"))?
        .as_any()
        .downcast_ref::<Float32Array>()
        .with_context(|| format!("column '{name}' is not Float32"))?;
    Ok((!col.is_null(row)).then(|| col.value(row)))
}

fn string_list(src: &arrow::array::StructArray, name: &str, row: usize) -> Result<Vec<String>> {
    let col = src
        .column_by_name(name)
        .with_context(|| format!("missing column '{name}'"))?
        .as_any()
        .downcast_ref::<ListArray>()
        .with_context(|| format!("column '{name}' is not a list"))?;
    let values = col.value(row);
    let values = values
        .as_any()
        .downcast_ref::<StringArray>()
        .with_context(|| format!("column '{name}' is not a list of strings"))?;
    Ok((0..values.len())
        .map(|i| values.value(i).to_string())
        .collect())
}

/// One spider's row, from everything we know about it.
struct Row<'a> {
    spider: &'a str,
    counts: Option<&'a spider_counts::SpiderCounts>,
    run_stats: Option<&'a run_stats::SpiderRunStats>,
    /// Set if the spider's features come from an older run.
    fallback: Option<&'a fallback::Fallback>,
    /// The start of the AllThePlaces run that the spider's features
    /// come from.
    atp_run: Option<time::UtcDateTime>,
    diagnostics: Option<&'a SpiderDiagnostics>,
    stats: &'a Spider,
}

/// What a spider's brands are compared with.
struct Lookups<'a> {
    osm_brands: &'a brand_totals::OsmFeatureCounts,
    names: &'a HashMap<u64, String>,
    deletions: &'a HashMap<(Option<Country>, u64), u64>,
    name_deletions: &'a NameDeletions,
}

impl Lookups<'_> {
    /// The deletion candidates by name in `country` that have any of
    /// `names`, each counted once; `None` if there are no `names`.
    fn name_deletions(&self, country: Option<Country>, names: &HashSet<String>) -> Option<u64> {
        if names.is_empty() {
            return None;
        }
        let Some(by_name) = self.name_deletions.get(&country) else {
            return Some(0);
        };
        let lists: Vec<&Vec<u32>> = names.iter().filter_map(|n| by_name.get(n)).collect();
        Some(match lists.as_slice() {
            [] => 0,
            [list] => list.len() as u64,
            _ => lists
                .iter()
                .copied()
                .flatten()
                .collect::<HashSet<_>>()
                .len() as u64,
        })
    }
}

fn u64_field(name: &str) -> Field {
    Field::new(name, DataType::UInt64, false)
}

fn brand_fields() -> Fields {
    Fields::from(vec![
        Field::new("country", DataType::Utf8, true),
        Field::new("wikidata_id", DataType::Utf8, true),
        Field::new("name", DataType::Utf8, true),
        u64_field("atp_features"),
        u64_field("same"),
        u64_field("located_in"),
        u64_field("missing_in_osm"),
        Field::new("osm_features", DataType::UInt64, true),
        Field::new("deletion_candidates", DataType::UInt64, true),
        Field::new("deletion_candidates_by_name", DataType::UInt64, true),
        Field::new("offset_east_m", DataType::Float32, true),
        Field::new("offset_north_m", DataType::Float32, true),
        bbox_field(),
    ])
}

/// Named like the `bbox` covering column of GeoParquet 1.1.
fn bbox_field() -> Field {
    let fields = ["xmin", "ymin", "xmax", "ymax"]
        .map(|name| Field::new(name, DataType::Float32, false))
        .to_vec();
    Field::new("bbox", DataType::Struct(Fields::from(fields)), true)
}

fn append_bbox(b: &mut StructBuilder, bbox: Option<BBox>) {
    let v = bbox.unwrap_or_default();
    for (i, x) in [v.xmin, v.ymin, v.xmax, v.ymax].into_iter().enumerate() {
        b.field_builder::<Float32Builder>(i)
            .unwrap()
            .append_value(x);
    }
    b.append(bbox.is_some());
}

fn tag_fields() -> Fields {
    Fields::from(vec![
        Field::new("tag", DataType::Utf8, false),
        u64_field("atp"),
        u64_field("agreeing"),
        u64_field("differing"),
        u64_field("missing_in_osm"),
        Field::new("kinds", list_of(kind_fields()), false),
    ])
}

fn kind_fields() -> Fields {
    Fields::from(vec![
        Field::new("kind", DataType::Utf8, false),
        u64_field("rows"),
    ])
}

fn value_fields() -> Fields {
    Fields::from(vec![
        Field::new("key", DataType::Utf8, false),
        u64_field("atp"),
        Field::new("unparsed", DataType::UInt64, true),
        u64_field("top_value_atp"),
    ])
}

fn address_fields() -> Fields {
    let mut fields = vec![Field::new("country", DataType::Utf8, true)];
    fields.extend(AddressState::NAMES.map(u64_field));
    Fields::from(fields)
}

fn rule_fields() -> Fields {
    Fields::from(vec![
        Field::new("rule", DataType::Utf8, false),
        u64_field("rows"),
    ])
}

fn histogram_field(name: &str) -> Field {
    Field::new(
        name,
        DataType::List(Arc::new(Field::new("item", DataType::UInt64, false))),
        false,
    )
}

/// `MAP<UTF8, UTF8>`, like the `tags` of `conflated.parquet`. The
/// entries are sorted by key, but like there, the type doesn't say so,
/// since `MapBuilder` can't.
fn attributes_type() -> DataType {
    DataType::Map(Arc::new(attributes_entries()), /* sorted */ false)
}

fn attributes_entries() -> Field {
    Field::new(
        "key_value",
        DataType::Struct(Fields::from(vec![
            Field::new("key", DataType::Utf8, false),
            Field::new("value", DataType::Utf8, false),
        ])),
        false,
    )
}

fn list_of(fields: Fields) -> DataType {
    DataType::List(Arc::new(Field::new(
        "item",
        DataType::Struct(fields),
        false,
    )))
}

pub(super) fn schema() -> Schema {
    Schema::new(vec![
        Field::new("spider", DataType::Utf8, false),
        Field::new("atp_features", DataType::UInt64, true),
        Field::new("atp_errors", DataType::UInt64, true),
        // Millisecond, since Parquet has no timestamp in seconds; see
        // `conflate::writer`.
        Field::new(
            "atp_run",
            DataType::Timestamp(TimeUnit::Millisecond, Some("UTC".into())),
            true,
        ),
        Field::new("fallback_reason", DataType::Utf8, true),
        Field::new("atp_source_file", DataType::Utf8, true),
        Field::new("dump_features", DataType::UInt64, true),
        Field::new("not_for_osm", DataType::UInt64, true),
        Field::new("held_back", DataType::UInt64, true),
        Field::new("no_geometry", DataType::UInt64, true),
        Field::new("bad_geometry", DataType::UInt64, true),
        Field::new("no_kind", DataType::UInt64, true),
        Field::new("no_matcher", DataType::UInt64, true),
        Field::new("in_china", DataType::UInt64, true),
        Field::new("datum", DataType::Utf8, true),
        Field::new("dataset_attributes", attributes_type(), true),
        Field::new("exact_coords_hits", DataType::UInt64, true),
        Field::new("google_camera_coords_hits", DataType::UInt64, true),
        Field::new("google_camera_coords_control", DataType::UInt64, true),
        Field::new("google_camera_coords_offset_deg", DataType::Float32, true),
        u64_field("rows"),
        u64_field("same"),
        u64_field("located_in"),
        u64_field("missing_in_osm"),
        u64_field("same_google_camera_coords"),
        u64_field("shared_osm_features"),
        u64_field("shared_positions"),
        u64_field("shared_osm_features_same_kind"),
        u64_field("shared_positions_same_kind"),
        u64_field("duplicate_refs"),
        u64_field("duplicate_ref_rows"),
        Field::new("offset_east_m", DataType::Float32, true),
        Field::new("offset_north_m", DataType::Float32, true),
        bbox_field(),
        histogram_field("distance_m"),
        u64_field("missing_no_candidate"),
        u64_field("missing_rejected"),
        u64_field("missing_taken"),
        histogram_field("rejected_distance_m"),
        u64_field("chance_sampled"),
        u64_field("chance_matched"),
        Field::new("opening_hours_top_share", DataType::Float32, true),
        Field::new("opening_hours_top_value", DataType::Utf8, true),
        Field::new("rules", list_of(rule_fields()), false),
        Field::new("tags", list_of(tag_fields()), false),
        Field::new("values", list_of(value_fields()), false),
        Field::new("brands", list_of(brand_fields()), false),
        Field::new("addresses", list_of(address_fields()), false),
    ])
}

/// Key-value metadata naming the previous week's file: a basename, which
/// resolves next to this one in `data/`. Missing in the first file.
pub(in crate::pipeline) const PREVIOUS_KEY: &str = "osmdiffs:previous";

/// The previous week's file that the spider-stats file at `path` names
/// in its metadata ([PREVIOUS_KEY]), if any.
pub(in crate::pipeline) fn read_previous(path: &Path) -> Result<Option<String>> {
    let file = File::open(path).with_context(|| format!("could not open {path:?}"))?;
    let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
    Ok(builder
        .metadata()
        .file_metadata()
        .key_value_metadata()
        .and_then(|kv| kv.iter().find(|e| e.key == PREVIOUS_KEY))
        .and_then(|e| e.value.clone()))
}

/// Writes all rows as one row group. The footer describes every column
/// of every row group, so with this many columns, small row groups would
/// make it larger than the columns that a web page reads.
fn write(rows: &[Row], lookups: &Lookups, previous: Option<&str>, out: &Path) -> Result<()> {
    let schema = Arc::new(schema());
    let bins = DISTANCE_BINS_M
        .iter()
        .map(|b| b.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let mut metadata = vec![KeyValue::new("osmdiffs:distance_bins_m".to_string(), bins)];
    if let Some(previous) = previous {
        metadata.push(KeyValue::new(
            PREVIOUS_KEY.to_string(),
            previous.to_string(),
        ));
    }
    let properties = WriterProperties::builder()
        .set_compression(Compression::ZSTD(ZstdLevel::try_new(9)?))
        .set_max_row_group_row_count(None)
        .set_key_value_metadata(Some(metadata))
        .build();
    let mut tmp = out.to_path_buf();
    tmp.add_extension("tmp");
    let mut writer = ArrowWriter::try_new(File::create(&tmp)?, schema.clone(), Some(properties))?;
    writer.write(&batch(rows, lookups, &schema)?)?;
    writer.close()?;
    std::fs::rename(&tmp, out)?;
    Ok(())
}

fn batch(rows: &[Row], lookups: &Lookups, schema: &Arc<Schema>) -> Result<RecordBatch> {
    let tag_names: Vec<&str> = compared_tags().collect();
    let mut spider = StringBuilder::new();
    let mut atp_features = UInt64Builder::new();
    let mut atp_errors = UInt64Builder::new();
    let mut atp_run = TimestampMillisecondBuilder::new().with_timezone("UTC");
    let mut fallback_reason = StringBuilder::new();
    let mut atp_source_file = StringBuilder::new();
    let mut dump_features = UInt64Builder::new();
    let mut not_for_osm = UInt64Builder::new();
    let mut held_back = UInt64Builder::new();
    let mut no_geometry = UInt64Builder::new();
    let mut bad_geometry = UInt64Builder::new();
    let mut no_kind = UInt64Builder::new();
    let mut no_matcher = UInt64Builder::new();
    let mut in_china = UInt64Builder::new();
    let mut datum = StringBuilder::new();
    let mut attributes = MapBuilder::new(
        Some(MapFieldNames {
            entry: "key_value".into(),
            key: "key".into(),
            value: "value".into(),
        }),
        StringBuilder::new(),
        StringBuilder::new(),
    )
    .with_values_field(Arc::new(Field::new("value", DataType::Utf8, false)));
    let mut exact_coords = UInt64Builder::new();
    let mut camera_hits = UInt64Builder::new();
    let mut camera_control = UInt64Builder::new();
    let mut camera_offset = Float32Builder::new();
    let mut num_rows = UInt64Builder::new();
    let mut same = UInt64Builder::new();
    let mut same_camera = UInt64Builder::new();
    let mut located_in = UInt64Builder::new();
    let mut missing_in_osm = UInt64Builder::new();
    let mut shared = UInt64Builder::new();
    let mut shared_positions = UInt64Builder::new();
    let mut shared_same_kind = UInt64Builder::new();
    let mut shared_positions_same_kind = UInt64Builder::new();
    let mut duplicate_refs = UInt64Builder::new();
    let mut duplicate_ref_rows = UInt64Builder::new();
    let mut offset_east = Float32Builder::new();
    let mut offset_north = Float32Builder::new();
    let DataType::Struct(bbox_fields) = bbox_field().data_type().clone() else {
        unreachable!("bbox is a struct");
    };
    let mut bbox = StructBuilder::from_fields(bbox_fields, rows.len());
    let histogram = || {
        ListBuilder::new(UInt64Builder::new()).with_field(Arc::new(Field::new(
            "item",
            DataType::UInt64,
            false,
        )))
    };
    let mut distance = histogram();
    let mut no_candidate = UInt64Builder::new();
    let mut rejected = UInt64Builder::new();
    let mut taken = UInt64Builder::new();
    let mut rejected_distance = histogram();
    let mut chance_sampled = UInt64Builder::new();
    let mut chance_matched = UInt64Builder::new();
    let mut oh_share = Float32Builder::new();
    let mut oh_value = StringBuilder::new();
    let struct_list = |fields: Fields| {
        ListBuilder::new(StructBuilder::from_fields(fields.clone(), 0)).with_field(Arc::new(
            Field::new("item", DataType::Struct(fields), false),
        ))
    };
    let mut rules = struct_list(rule_fields());
    let mut tags = struct_list(tag_fields());
    let mut values = struct_list(value_fields());
    let mut brands = struct_list(brand_fields());
    let mut addresses = struct_list(address_fields());

    for row in rows {
        let s = row.stats;
        spider.append_value(row.spider);
        atp_features.append_option(row.run_stats.map(|r| r.features));
        atp_errors.append_option(row.run_stats.map(|r| r.errors));
        atp_run.append_option(
            row.atp_run
                .map(|t| (t.unix_timestamp_nanos() / 1_000_000) as i64),
        );
        fallback_reason.append_option(row.fallback.map(|f| f.breakage.as_str()));
        atp_source_file.append_option(row.run_stats.and_then(|r| r.filename.as_deref()));
        dump_features.append_option(row.counts.map(|c| c.features));
        not_for_osm.append_option(row.counts.map(|c| c.not_for_osm));
        held_back.append_option(row.counts.map(|c| c.held_back));
        no_geometry.append_option(row.counts.map(|c| c.no_geometry));
        bad_geometry.append_option(row.counts.map(|c| c.bad_geometry));
        no_kind.append_option(row.counts.map(|c| c.no_kind));
        // Every feature that a matcher handles gets exactly one row.
        // The others are of a kind that no matcher handles: left out
        // by `import_atp` already, or written but without a row.
        no_matcher.append_option(
            row.counts
                .map(|c| c.unknown_kind + c.written().saturating_sub(s.rows)),
        );
        in_china.append_option(row.counts.map(|c| c.in_china));
        datum.append_option(
            row.counts
                .map(|c| c.datum.as_str())
                .filter(|d| !d.is_empty()),
        );
        match row.counts {
            Some(c) => {
                for (k, v) in &c.dataset_attributes {
                    attributes.keys().append_value(k);
                    attributes.values().append_value(v);
                }
                attributes.append(true)?;
            }
            None => attributes.append(false)?,
        }
        exact_coords.append_option(row.counts.map(|c| c.exact_coords_hits));
        camera_hits.append_option(row.counts.map(|c| c.google_camera_coords_hits));
        camera_control.append_option(row.counts.map(|c| c.google_camera_coords_control));
        camera_offset.append_option(
            row.counts
                .and_then(|c| c.google_camera_coords_offset)
                .map(|o| o as f32),
        );
        num_rows.append_value(s.rows);
        same.append_value(s.same);
        located_in.append_value(s.located_in);
        missing_in_osm.append_value(s.missing_in_osm);
        same_camera.append_value(s.same_camera_corrected);
        shared.append_value(s.shared_osm_features());
        shared_positions.append_value(s.shared_positions());
        shared_same_kind.append_value(s.shared_osm_features_same_kind());
        shared_positions_same_kind.append_value(s.shared_positions_same_kind());
        duplicate_refs.append_value(s.duplicate_refs());
        duplicate_ref_rows.append_value(s.duplicate_ref_rows());
        let offset = median_offset(&s.offsets);
        offset_east.append_option(offset.map(|o| o.0));
        offset_north.append_option(offset.map(|o| o.1));
        append_bbox(&mut bbox, trimmed_bbox(&s.locations));
        distance.values().append_slice(&s.distance_m);
        distance.append(true);
        let d = row
            .diagnostics
            .cloned()
            .unwrap_or_else(|| SpiderDiagnostics {
                rejected_distance_m: vec![0; DISTANCE_BINS_M.len() + 1],
                ..Default::default()
            });
        no_candidate.append_value(d.no_candidate);
        rejected.append_value(d.rejected);
        taken.append_value(d.taken);
        rejected_distance
            .values()
            .append_slice(&d.rejected_distance_m);
        rejected_distance.append(true);
        chance_sampled.append_value(d.chance_sampled);
        chance_matched.append_value(d.chance_matched);
        oh_share.append_option(s.opening_hours_top_share());
        oh_value.append_option(s.opening_hours_top().map(|(v, _)| v));

        let mut rule_counts: Vec<(&String, &u64)> = s.rules.iter().collect();
        rule_counts.sort();
        let b = rules.values();
        for (rule, n) in rule_counts {
            b.field_builder::<StringBuilder>(0)
                .unwrap()
                .append_value(rule);
            b.field_builder::<UInt64Builder>(1)
                .unwrap()
                .append_value(*n);
            b.append(true);
        }
        rules.append(true);

        let b = tags.values();
        for (i, t) in s.tags.iter().enumerate() {
            if t[0] == 0 {
                continue;
            }
            b.field_builder::<StringBuilder>(0)
                .unwrap()
                .append_value(tag_names[i]);
            for (j, n) in t.iter().enumerate() {
                b.field_builder::<UInt64Builder>(j + 1)
                    .unwrap()
                    .append_value(*n);
            }
            let mut kinds: Vec<(&str, u64)> = s
                .tag_kinds
                .iter()
                .filter(|((tag, _), _)| *tag == i)
                .map(|((_, kind), n)| (*kind, *n))
                .collect();
            kinds.sort_unstable();
            let k = b
                .field_builder::<ListBuilder<Box<dyn ArrayBuilder>>>(5)
                .unwrap();
            let kb = k
                .values()
                .as_any_mut()
                .downcast_mut::<StructBuilder>()
                .unwrap();
            for (kind, n) in kinds {
                kb.field_builder::<StringBuilder>(0)
                    .unwrap()
                    .append_value(kind);
                kb.field_builder::<UInt64Builder>(1)
                    .unwrap()
                    .append_value(n);
                kb.append(true);
            }
            k.append(true);
            b.append(true);
        }
        tags.append(true);

        let b = values.values();
        for (i, v) in s.values.iter().enumerate() {
            if v.features == 0 {
                continue;
            }
            b.field_builder::<StringBuilder>(0)
                .unwrap()
                .append_value(VALUE_KEYS[i]);
            b.field_builder::<UInt64Builder>(1)
                .unwrap()
                .append_value(v.features);
            b.field_builder::<UInt64Builder>(2)
                .unwrap()
                .append_option(v.unparsed);
            b.field_builder::<UInt64Builder>(3)
                .unwrap()
                .append_value(v.top());
            b.append(true);
        }
        values.append(true);

        let mut keys: Vec<&(Option<Country>, u64)> = s.brands.keys().collect();
        keys.sort_by_key(|(c, id)| (c.map(|c| c.code_bytes()), *id));
        let b = brands.values();
        for key in keys {
            let (country, id) = *key;
            let brand = &s.brands[key];
            b.field_builder::<StringBuilder>(0)
                .unwrap()
                .append_option(country.map(|c| c.code().to_string()));
            b.field_builder::<StringBuilder>(1)
                .unwrap()
                .append_option((id != 0).then(|| format!("Q{id}")));
            b.field_builder::<StringBuilder>(2)
                .unwrap()
                .append_option(lookups.names.get(&id));
            let counts = [
                brand.atp_features,
                brand.same,
                brand.located_in,
                brand.missing_in_osm,
            ];
            for (j, n) in counts.iter().enumerate() {
                b.field_builder::<UInt64Builder>(3 + j)
                    .unwrap()
                    .append_value(*n);
            }
            // Only for a Wikidata ID: features without one have nothing
            // to compare with.
            let osm = (id != 0).then(|| {
                brand
                    .categories
                    .iter()
                    .map(|c| {
                        lookups
                            .osm_brands
                            .get(&(id, country, c.clone()))
                            .copied()
                            .unwrap_or(0)
                    })
                    .sum::<u64>()
            });
            b.field_builder::<UInt64Builder>(7)
                .unwrap()
                .append_option(osm);
            let deletions =
                (id != 0).then(|| lookups.deletions.get(&(country, id)).copied().unwrap_or(0));
            b.field_builder::<UInt64Builder>(8)
                .unwrap()
                .append_option(deletions);
            b.field_builder::<UInt64Builder>(9)
                .unwrap()
                .append_option(lookups.name_deletions(country, &brand.names));
            let offset = median_offset(&brand.offsets);
            b.field_builder::<Float32Builder>(10)
                .unwrap()
                .append_option(offset.map(|o| o.0));
            b.field_builder::<Float32Builder>(11)
                .unwrap()
                .append_option(offset.map(|o| o.1));
            append_bbox(
                b.field_builder::<StructBuilder>(12).unwrap(),
                trimmed_bbox(&brand.locations),
            );
            b.append(true);
        }
        brands.append(true);

        let mut countries: Vec<&Option<Country>> = s.addresses.keys().collect();
        countries.sort_by_key(|c| c.map(|c| c.code_bytes()));
        let b = addresses.values();
        for country in countries {
            b.field_builder::<StringBuilder>(0)
                .unwrap()
                .append_option(country.map(|c| c.code().to_string()));
            for (j, n) in s.addresses[country].iter().enumerate() {
                b.field_builder::<UInt64Builder>(1 + j)
                    .unwrap()
                    .append_value(*n);
            }
            b.append(true);
        }
        addresses.append(true);
    }

    let columns: Vec<ArrayRef> = vec![
        Arc::new(spider.finish()),
        Arc::new(atp_features.finish()),
        Arc::new(atp_errors.finish()),
        Arc::new(atp_run.finish()),
        Arc::new(fallback_reason.finish()),
        Arc::new(atp_source_file.finish()),
        Arc::new(dump_features.finish()),
        Arc::new(not_for_osm.finish()),
        Arc::new(held_back.finish()),
        Arc::new(no_geometry.finish()),
        Arc::new(bad_geometry.finish()),
        Arc::new(no_kind.finish()),
        Arc::new(no_matcher.finish()),
        Arc::new(in_china.finish()),
        Arc::new(datum.finish()),
        Arc::new(attributes.finish()),
        Arc::new(exact_coords.finish()),
        Arc::new(camera_hits.finish()),
        Arc::new(camera_control.finish()),
        Arc::new(camera_offset.finish()),
        Arc::new(num_rows.finish()),
        Arc::new(same.finish()),
        Arc::new(located_in.finish()),
        Arc::new(missing_in_osm.finish()),
        Arc::new(same_camera.finish()),
        Arc::new(shared.finish()),
        Arc::new(shared_positions.finish()),
        Arc::new(shared_same_kind.finish()),
        Arc::new(shared_positions_same_kind.finish()),
        Arc::new(duplicate_refs.finish()),
        Arc::new(duplicate_ref_rows.finish()),
        Arc::new(offset_east.finish()),
        Arc::new(offset_north.finish()),
        Arc::new(bbox.finish()),
        Arc::new(distance.finish()),
        Arc::new(no_candidate.finish()),
        Arc::new(rejected.finish()),
        Arc::new(taken.finish()),
        Arc::new(rejected_distance.finish()),
        Arc::new(chance_sampled.finish()),
        Arc::new(chance_matched.finish()),
        Arc::new(oh_share.finish()),
        Arc::new(oh_value.finish()),
        Arc::new(rules.finish()),
        Arc::new(tags.finish()),
        Arc::new(values.finish()),
        Arc::new(brands.finish()),
        Arc::new(addresses.finish()),
    ];
    Ok(RecordBatch::try_new(schema.clone(), columns)?)
}

/// A name to show for each spider in `spider_stats`, a file that
/// [compute_spider_stats] wrote, where there is one, as one string: the
/// [SpiderName::preferred] of [read_spider_names].
pub(super) fn read_display_names(spider_stats: &Path) -> Result<HashMap<String, String>> {
    Ok(read_spider_names(spider_stats)?
        .into_iter()
        .map(|(spider, name)| (spider, name.preferred().to_string()))
        .collect())
}

/// The name of each spider in `spider_stats`, a file that
/// [compute_spider_stats] wrote, where there is one; see
/// [spider_display_name].
pub(super) fn read_spider_names(spider_stats: &Path) -> Result<HashMap<String, SpiderName>> {
    let file =
        File::open(spider_stats).with_context(|| format!("could not open {spider_stats:?}"))?;
    let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
    let roots: Vec<usize> = ["spider", "dataset_attributes", "brands"]
        .iter()
        .map(|name| {
            builder
                .parquet_schema()
                .root_schema()
                .get_fields()
                .iter()
                .position(|f| f.name() == *name)
                .with_context(|| format!("{spider_stats:?} has no column {name}"))
        })
        .collect::<Result<_>>()?;
    let mask = parquet::arrow::ProjectionMask::roots(builder.parquet_schema(), roots);
    let mut out = HashMap::new();
    for batch in builder.with_projection(mask).build()? {
        let batch = batch?;
        let brands = batch
            .column_by_name("brands")
            .and_then(|c| c.as_any().downcast_ref::<ListArray>())
            .context("column 'brands' is not a list")?;
        for row in 0..batch.num_rows() {
            let spider = get_string(&batch, "spider", row)?;
            let attributes = get_tags(&batch, "dataset_attributes", row)?;
            let brand = brands.value(row);
            let brand = brand
                .as_any()
                .downcast_ref::<arrow::array::StructArray>()
                .context("'brands' items are not structs")?;
            let string_field = |name: &str| -> Result<&StringArray> {
                brand
                    .column_by_name(name)
                    .and_then(|c| c.as_any().downcast_ref::<StringArray>())
                    .with_context(|| format!("'brands' has no string field {name}"))
            };
            let (ids, names) = (string_field("wikidata_id")?, string_field("name")?);
            let brands: Vec<(Option<&str>, Option<&str>)> = (0..brand.len())
                .map(|i| {
                    (
                        (!ids.is_null(i)).then(|| ids.value(i)),
                        (!names.is_null(i)).then(|| names.value(i)),
                    )
                })
                .collect();
            if let Some(name) = spider_display_name(&attributes, &brands) {
                out.insert(spider, name);
            }
        }
    }
    Ok(out)
}

/// The name of a spider, to show for it: one for readers of any
/// language, or one per language, by BCP 47 language tag, such as
/// `de` and `en` for `stadt_zuerich_ch`. Serializes as a string or as
/// an object with sorted keys, as `details.zip` has it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(untagged)]
pub(super) enum SpiderName {
    One(String),
    /// Never empty.
    ByLanguage(BTreeMap<String, String>),
}

impl SpiderName {
    /// The one name to show where there is room for only one, as in the
    /// index of `edits-by-key.zip`: the English name, or else the first
    /// by language tag.
    pub(super) fn preferred(&self) -> &str {
        match self {
            SpiderName::One(name) => name,
            SpiderName::ByLanguage(names) => names
                .get("en")
                .or_else(|| names.values().next())
                .map_or("", String::as_str),
        }
    }
}

/// A name to show for a spider with dataset attributes `attributes`
/// and features of `brands`, its per-country entries of Wikidata ID
/// and name (`None` for the features without an ID).
///
/// The first of these that is there and looks like a name (see
/// [is_attribution_name]):
///
/// 1. `attribution:name` among the attributes, whom AllThePlaces asks
///    its users to credit for the data, such as `OurAirports Data`;
/// 2. every `attribution:name:*` whose suffix is a language tag (see
///    [is_language_tag]), one name per language, for spiders that only
///    give the name in some languages, such as `stadt_zuerich_ch` in
///    German and English;
/// 3. the name of the one brand, operator or network that every
///    feature of the spider refers to, as for `denner_ch`. A spider
///    with any feature that refers to another ID, or to none, gets no
///    name this way: a register of fuel stations that sets
///    `brand:wikidata` only for the brands it knows isn't the one brand
///    it happens to know. Such a name is in one language only.
fn spider_display_name(
    attributes: &[(String, String)],
    brands: &[(Option<&str>, Option<&str>)],
) -> Option<SpiderName> {
    if let Some((_, name)) = attributes
        .iter()
        .find(|(k, v)| k == "attribution:name" && is_attribution_name(v))
    {
        return Some(SpiderName::One(name.trim().to_string()));
    }
    let mut localized: Vec<(&str, &str)> = attributes
        .iter()
        .filter_map(|(k, v)| {
            let language = k.strip_prefix("attribution:name:")?;
            (is_language_tag(language) && is_attribution_name(v)).then_some((language, v.trim()))
        })
        .collect();
    localized.sort();
    let mut by_language = BTreeMap::new();
    for (language, name) in localized {
        by_language
            .entry(language.to_string())
            .or_insert_with(|| name.to_string());
    }
    if !by_language.is_empty() {
        return Some(SpiderName::ByLanguage(by_language));
    }
    let (first_id, name) = brands.first()?;
    let id = (*first_id)?;
    if brands.iter().any(|(other, _)| *other != Some(id)) {
        return None;
    }
    // The same ID has the same name in every country.
    name.map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| SpiderName::One(name.to_string()))
}

/// Whether `s` reads as a BCP 47 language tag, such as `en`, `de-CH`
/// or `zh-Hant`: a language subtag of two or three letters, then
/// subtags of one to eight letters or digits, separated by hyphens.
/// Loose, but enough to keep keys such as `attribution:name:short`
/// apart from languages.
fn is_language_tag(s: &str) -> bool {
    let mut subtags = s.split('-');
    let language = subtags.next().unwrap_or_default();
    (2..=3).contains(&language.len())
        && language.bytes().all(|b| b.is_ascii_alphabetic())
        && subtags
            .all(|t| (1..=8).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// Whether an `attribution:name` reads as the name of whom to credit,
/// rather than a whole credit line: not blank, at most
/// [MAX_ATTRIBUTION_NAME_CHARS] characters, and not starting the way
/// credit lines do. On the 2026-12-02 planet, 26 of the 62 spiders
/// with an attribution name have a credit line there, such as
/// "Contains public sector information licensed under the Open
/// Government Licence v3.0." or "Source: Urban tree database of the
/// City of Helsinki"; the first would show the same text for a dozen
/// unrelated spiders, and three run to over 390 characters.
fn is_attribution_name(value: &str) -> bool {
    let value = value.trim();
    let lower = value.to_lowercase();
    !value.is_empty()
        && value.chars().count() <= MAX_ATTRIBUTION_NAME_CHARS
        && !["contains ", "source:", "©", "(c)"]
            .iter()
            .any(|prefix| lower.starts_with(prefix))
}

/// The longest `attribution:name` that [is_attribution_name] takes;
/// the longest real names on the 2026-12-02 planet, such as
/// `Istituto Centrale per il Catalogo Unico delle Biblioteche Italiane
/// e per le Informazioni Bibliografiche`, have about 100.
const MAX_ATTRIBUTION_NAME_CHARS: usize = 120;

#[cfg(test)]
mod tests {
    use super::*;
    use arrow::array::{StructArray, UInt64Array};

    fn same(spider: &str, distance_m: f32, osm_ref: u64) -> RowInfo {
        RowInfo {
            spider: Some(spider.into()),
            relation: Relation::Same,
            rule: Some("brand_wikidata".into()),
            distance_m: Some(distance_m),
            camera_corrected: false,
            country: Country::from_code(*b"CH"),
            wikidata: vec![379911],
            names: vec!["denner".into()],
            category: Some("shop=supermarket".into()),
            tags: vec![
                (0, TagState::Agreeing, None),
                (1, TagState::Differing, None),
            ],
            values: vec![(0, 1, None), (2, osm_ref, Some(false))],
            opening_hours: Some("Mo-Sa 08:00-20:00".into()),
            osm_ref: Some(osm_ref),
            offset: Some((distance_m, -1.0)),
            position: Some(osm_ref),
            location: Some((8.5 + f64::from(distance_m) / 1024.0, 47.375)),
            atp_ref: None,
            address: Some(AddressState::Parsed),
            address_agreement: match osm_ref {
                1 => Some(Agreement::Same),
                2 => Some(Agreement::OtherStreet),
                _ => None,
            },
        }
    }

    #[test]
    fn test_repeated_refs() {
        let row = |spider: &str, r: Option<&str>| RowInfo {
            spider: Some(spider.into()),
            relation: Relation::MissingInOsm,
            atp_ref: r.map(str::to_string),
            ..Default::default()
        };
        let dir = tempfile::tempdir().unwrap();
        let mut scanned = Scanned::default();
        // A tiny budget, so that the refs go to disk in many runs.
        let mut refs: Spill<(String, String), ()> = Spill::new(dir.path(), "refs", 64).unwrap();
        let mut add = |mut row: RowInfo| {
            if let (Some(spider), Some(r)) = (&row.spider, row.atp_ref.take()) {
                refs.push((spider.clone(), r), &()).unwrap();
            }
            scanned.add(row);
        };
        // As united_dairy_farmers_us: every store has the URL of the
        // store list as its ref.
        let list = "https://www.udfinc.com/our-stores";
        for r in [Some("1"), Some("2")] {
            add(row("fine", r));
        }
        for _ in 0..3 {
            add(row("udf", Some(list)));
        }
        for r in [Some("A587"), Some("A1"), None, Some("A587"), None] {
            add(row("croma", r));
        }
        // Another spider's ref is not a repeat.
        add(row("fine", Some("A587")));
        add_repeated_refs(
            &mut scanned,
            refs.sorted().unwrap().map(|r| r.map(|(k, ())| k)),
        )
        .unwrap();
        let udf = &scanned.spiders["udf"];
        assert_eq!((udf.duplicate_refs(), udf.duplicate_ref_rows()), (1, 3));
        let croma = &scanned.spiders["croma"];
        assert_eq!((croma.duplicate_refs(), croma.duplicate_ref_rows()), (1, 2));
        let fine = &scanned.spiders["fine"];
        assert_eq!((fine.duplicate_refs(), fine.duplicate_ref_rows()), (0, 0));

        let path = repeated_refs_path(dir.path());
        write_repeated_refs(&scanned, &path).unwrap();
        let refs = read_repeated_refs(&path).unwrap();
        assert_eq!(refs.len(), 2);
        assert!(refs["udf"].contains(list));
        assert_eq!(refs["croma"], HashSet::from(["A587".to_string()]));
    }

    #[test]
    fn test_spider_add() {
        let mut s = Spider::default();
        // A distance on a bin's upper bound goes into the next bin.
        for (d, osm) in [(0.0, 1), (1.0, 2), (24.9, 3), (5000.0, 3)] {
            s.add(same("x", d, osm));
        }
        s.add(RowInfo {
            spider: Some("x".into()),
            relation: Relation::MissingInOsm,
            opening_hours: Some("24/7".into()),
            address: Some(AddressState::NoAddress),
            ..Default::default()
        });
        // From a `conflated.parquet` without addresses.
        s.add(RowInfo {
            spider: Some("x".into()),
            relation: Relation::MissingInOsm,
            ..Default::default()
        });
        assert_eq!((s.rows, s.same, s.missing_in_osm), (6, 4, 2));
        assert_eq!(s.distance_m, [1, 1, 1, 0, 0, 0, 0, 1]);
        assert_eq!(s.rules["brand_wikidata"], 4);
        assert_eq!(s.tags[0], [4, 4, 0, 0]);
        assert_eq!(s.tags[1], [4, 0, 4, 0]);
        // All four have the same name, and phones by OSM feature.
        assert_eq!((s.values[0].features, s.values[0].top()), (4, 4));
        assert_eq!(s.values[0].unparsed, None);
        assert_eq!((s.values[2].features, s.values[2].top()), (4, 2));
        assert_eq!(s.values[2].unparsed, Some(0));
        assert_eq!(s.values[3].features, 0);
        assert_eq!(s.shared_osm_features(), 2);
        assert_eq!(s.shared_positions(), 2);
        assert_eq!(median_offset(&s.offsets), Some((24.9, -1.0)));
        assert_eq!(median_offset(&[]), None);
        assert_eq!(s.opening_hours_top_share(), Some(0.8));
        let ch = Country::from_code(*b"CH");
        assert_eq!(s.brands[&(ch, 379911)].same, 4);
        assert_eq!(s.brands[&(None, 0)].missing_in_osm, 2);
        assert_eq!(s.addresses.len(), 2);
        // Of the four, OSM has the same address for one, and another
        // street for one.
        assert_eq!(s.addresses[&ch], [0, 0, 0, 4, 0, 1, 1, 0]);
        assert_eq!(s.addresses[&None], [1, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(Spider::default().opening_hours_top_share(), None);
        // Four features at positions 1, 2, 3, 3 all of one kind and
        // brand: the two at 3 stack.
        assert_eq!(s.shared_osm_features_same_kind(), 2);
        assert_eq!(s.shared_positions_same_kind(), 2);
        assert_eq!(s.opening_hours_top(), Some(("Mo-Sa 08:00-20:00", 4)));
        assert_eq!(Spider::default().opening_hours_top(), None);
    }

    #[test]
    fn test_address_state() -> Result<()> {
        use arrow::array::{ListBuilder, StructArray, UInt32Builder};
        use arrow::buffer::NullBuffer;
        // The found tags of the `address` of each row, or `None` for
        // none.
        let found = [("addr:housenumber", "5"), ("addr:street", "Hauptstrasse")];
        let rows: [Option<&[(&str, &str)]>; 5] = [
            Some(&found),
            Some(&found),
            // Only a street, as from `Cumhuriyet Mh. Karlıdere Cd.`.
            Some(&[("addr:street", "Karlıdere Caddesi")]),
            None,
            None,
        ];
        // `with_unparsed` gives the file `address.unparsed`, as before
        // brawer/osmdiffs#1318, with `[4]` in row 1.
        let batch = |with_unparsed: bool| -> Result<RecordBatch> {
            let mut tags_builder =
                MapBuilder::new(None, StringBuilder::new(), StringBuilder::new());
            let mut unparsed = ListBuilder::new(UInt32Builder::new());
            for (i, row) in rows.iter().enumerate() {
                for (k, v) in row.unwrap_or(&[]) {
                    tags_builder.keys().append_value(k);
                    tags_builder.values().append_value(v);
                }
                tags_builder.append(row.is_some())?;
                if i == 1 {
                    unparsed.values().append_value(4);
                }
                unparsed.append(true);
            }
            let tags_array: ArrayRef = Arc::new(tags_builder.finish());
            let unparsed: ArrayRef = Arc::new(unparsed.finish());
            let mut fields = vec![Field::new("tags", tags_array.data_type().clone(), true)];
            let mut columns = vec![tags_array];
            if with_unparsed {
                fields.push(Field::new("unparsed", unparsed.data_type().clone(), false));
                columns.push(unparsed);
            }
            let address = StructArray::try_new(
                Fields::from(fields),
                columns,
                Some(NullBuffer::from(
                    rows.iter().map(Option::is_some).collect::<Vec<_>>(),
                )),
            )?;
            Ok(RecordBatch::try_from_iter([(
                "address",
                Arc::new(address) as ArrayRef,
            )])?)
        };
        let (batch, old_batch) = (batch(false)?, batch(true)?);
        let tags = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        let line = |text: &str, unparsed: &[u32]| AddressLine {
            text: text.to_string(),
            unparsed: unparsed.to_vec(),
        };
        let state = |row: usize, atp: &[(&str, &str)], line: Option<AddressLine>| {
            address_state(&batch, row, &tags(atp), line.as_ref())
        };
        let parsed = Some(line("Hauptstrasse 5", &[]));
        let partly = Some(line("Hauptstrasse 5, Halle 3", &[16]));
        assert_eq!(state(0, &[], parsed.clone())?, Some(AddressState::Parsed));
        assert_eq!(
            state(0, &[], partly.clone())?,
            Some(AddressState::PartlyParsed)
        );
        // Split from `addr:street` and `addr:housenumber`: no line.
        assert_eq!(state(0, &found, None)?, Some(AddressState::Parsed));
        let turkish = Some(line("Cumhuriyet Mh. Karlıdere Cd.", &[]));
        assert_eq!(state(2, &[], turkish)?, Some(AddressState::Coarse));
        // Rows 3 and 4 have no `address`.
        let none = Some(AddressState::NoAddress);
        assert_eq!(state(3, &[("name", "Migros")], None)?, none);
        assert_eq!(state(3, &[("addr:country", "CH")], None)?, none);
        let city = [("addr:city", "Zürich"), ("addr:postcode", "8001")];
        assert_eq!(state(3, &city, None)?, Some(AddressState::Coarse));
        let unparsed = Some(AddressState::FineUnparsed);
        assert_eq!(state(3, &city, Some(line("The Mall", &[0])))?, unparsed);
        assert_eq!(state(3, &[("addr:housenumber", "5")], None)?, unparsed);
        assert_eq!(state(4, &[], parsed.clone())?, unparsed);
        // How the `address` compares with the OSM feature's.
        let agreement =
            |row: usize, osm: &[(&str, &str)]| address_agreement(&batch, row, osm.iter().copied());
        assert_eq!(agreement(0, &found)?, Some(Agreement::Same));
        let other_street = [("addr:housenumber", "5"), ("addr:street", "Bahnhofstrasse")];
        assert_eq!(agreement(0, &other_street)?, Some(Agreement::OtherStreet));
        let other_number = [("addr:housenumber", "7"), ("addr:street", "Hauptstrasse")];
        assert_eq!(
            agreement(0, &other_number)?,
            Some(Agreement::OtherHousenumber)
        );
        // OSM has no house number, ours names only a street, or we
        // found no address.
        assert_eq!(agreement(0, &[("addr:street", "Hauptstrasse")])?, None);
        assert_eq!(agreement(2, &found)?, None);
        assert_eq!(agreement(3, &found)?, None);
        // Before brawer/osmdiffs#1318: the runs in `address.unparsed`,
        // and the line in `atp.tags` where no street matched.
        let old =
            |row: usize, atp: &[(&str, &str)]| address_state(&old_batch, row, &tags(atp), None);
        assert_eq!(old(0, &[])?, Some(AddressState::Parsed));
        assert_eq!(old(1, &[])?, Some(AddressState::PartlyParsed));
        let line = [("addr:street_address", "Hauptstrasse 5")];
        assert_eq!(old(4, &line)?, unparsed);
        // A `conflated.parquet` from before its `address` column.
        let old = RecordBatch::try_from_iter([(
            "x",
            Arc::new(StringArray::from(vec!["a"])) as ArrayRef,
        )])?;
        assert_eq!(address_state(&old, 0, &tags(&line), None)?, None);
        Ok(())
    }

    #[test]
    fn test_opening_hours_kind() {
        let tags = |v: &str| vec![("opening_hours".to_string(), v.to_string())];
        let kind = |a, o| opening_hours_kind(&tags(a), &tags(o));
        assert_eq!(kind("24/7", "24/7"), None);
        assert_eq!(kind("24/7", "Mo-Su 00:00-24:00"), Some("same_schedule"));
        assert_eq!(
            kind("Mo-Fr 08:00-18:00", "Mo-Fr 08:00-20:00"),
            Some("over_60_min")
        );
        assert_eq!(opening_hours_kind(&tags("24/7"), &[]), None);
    }

    #[test]
    fn test_unparsed() {
        let cases = [
            ("opening_hours", "Mo-Fr 08:00-18:00", Some(false)),
            ("opening_hours", "Até 22:00 hs", Some(true)),
            ("phone", "+41 44 417 77 77; +41 44 417 77 78", Some(false)),
            ("phone", "+41 44 417 77 77; 044 417 77 78", Some(true)),
            ("email", "info@example.ch", Some(false)),
            ("email", "info at example.ch", Some(true)),
            ("website", "https://www.denner.ch/de/filialen/", Some(false)),
            ("website", "not a url", Some(true)),
            ("start_date", "2015", Some(false)),
            ("start_date", "2015-12-10", Some(false)),
            // Kaufland, tigota_it and cutters write timestamps.
            ("start_date", "2015-12-10T00:00:00.000Z", Some(true)),
            ("end_date", "next spring", Some(true)),
            ("name", "Denner", None),
        ];
        for (key, value, want) in cases {
            assert_eq!(unparsed(key, value), want, "{key}={value}");
        }
    }

    #[test]
    fn test_opening_hours_kinds() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let out = dir.path().join(FILENAME);
        let oh = compared_tags()
            .position(|t| t == "opening_hours")
            .context("opening_hours")?;
        let mut stats = Spider::default();
        for (state, kind) in [
            (TagState::Agreeing, None),
            (TagState::Agreeing, Some("same_schedule")),
            (TagState::Differing, Some("small")),
            (TagState::Differing, Some("small")),
            (TagState::Differing, Some("other_days")),
            (TagState::MissingInOsm, None),
        ] {
            stats.add(RowInfo {
                tags: vec![(oh, state, kind)],
                ..same("x", 3.0, 1)
            });
        }
        assert_eq!(stats.tags[oh], [6, 2, 3, 1]);
        let rows = [Row {
            spider: "x",
            counts: None,
            run_stats: None,
            fallback: None,
            atp_run: None,
            diagnostics: None,
            stats: &stats,
        }];
        let (osm_brands, names, deletions, name_deletions) = Default::default();
        let lookups = Lookups {
            osm_brands: &osm_brands,
            names: &names,
            deletions: &deletions,
            name_deletions: &name_deletions,
        };
        write(&rows, &lookups, None, &out)?;
        let reader = ParquetRecordBatchReaderBuilder::try_new(File::open(&out)?)?.build()?;
        let batch = reader.into_iter().next().context("no batch")??;
        let tags = batch.column_by_name("tags").unwrap();
        let tags = tags.as_any().downcast_ref::<ListArray>().unwrap().value(0);
        let tags = tags.as_any().downcast_ref::<StructArray>().unwrap();
        assert_eq!(tags.len(), 1);
        let kinds = tags.column_by_name("kinds").unwrap();
        let kinds = kinds.as_any().downcast_ref::<ListArray>().unwrap().value(0);
        let kinds = kinds.as_any().downcast_ref::<StructArray>().unwrap();
        let kind = kinds
            .column(0)
            .as_any()
            .downcast_ref::<StringArray>()
            .unwrap();
        let n = kinds
            .column(1)
            .as_any()
            .downcast_ref::<UInt64Array>()
            .unwrap();
        let got: Vec<(&str, u64)> = (0..kinds.len())
            .map(|i| (kind.value(i), n.value(i)))
            .collect();
        assert_eq!(got, [("other_days", 1), ("same_schedule", 1), ("small", 2)]);
        Ok(())
    }

    #[test]
    fn test_spider_same_kind() {
        // A car dealer: sales and service of Renault, sales of Dacia,
        // all at one point and matching one OSM feature. Only a second
        // Renault sales feature there stacks.
        let mut s = Spider::default();
        let renault = 6686;
        let dacia = 27460;
        for (category, brand) in [
            ("shop=car", renault),
            ("shop=car_repair", renault),
            ("shop=car", dacia),
            ("shop=car", renault),
        ] {
            s.add(RowInfo {
                category: Some(category.into()),
                wikidata: vec![brand],
                ..same("renault", 3.0, 7)
            });
        }
        assert_eq!(s.shared_positions(), 4);
        assert_eq!(s.shared_osm_features(), 4);
        assert_eq!(s.shared_positions_same_kind(), 2);
        assert_eq!(s.shared_osm_features_same_kind(), 2);
        // The order of Wikidata IDs doesn't matter.
        assert_eq!(
            kind(Some("shop=car"), &[1, 2]),
            kind(Some("shop=car"), &[2, 1])
        );
        assert_ne!(kind(Some("shop=car"), &[1]), kind(None, &[1]));
    }

    #[test]
    fn test_opening_hours_top_tie() {
        let mut s = Spider::default();
        for oh in ["Mo-Fr 08:00-17:00", "24/7", "24/7", "Mo-Fr 08:00-17:00"] {
            *s.opening_hours.entry(oh.into()).or_default() += 1;
        }
        assert_eq!(s.opening_hours_top(), Some(("24/7", 2)));
        assert_eq!(s.opening_hours_top_share(), Some(0.5));
    }

    #[test]
    fn test_trimmed_bbox() {
        assert_eq!(trimmed_bbox(&[]), None);
        let bbox = |xmin, ymin, xmax, ymax| {
            Some(BBox {
                xmin,
                ymin,
                xmax,
                ymax,
            })
        };
        assert_eq!(
            trimmed_bbox(&[(8.5, 47.375)]),
            bbox(8.5, 47.375, 8.5, 47.375)
        );
        // Rounded outward to f32.
        let b = trimmed_bbox(&[(0.1, -0.1), (0.3, 0.2)]).unwrap();
        assert!(f64::from(b.xmin) <= 0.1 && f64::from(b.xmax) >= 0.3);
        assert!(f64::from(b.ymin) <= -0.1 && f64::from(b.ymax) >= 0.2);
        // Fiji spans the antimeridian, so its box wraps around.
        assert_eq!(
            trimmed_bbox(&[(178.0, -18.0), (-179.0, -16.0), (177.5, -17.5)]),
            bbox(177.5, -18.0, -179.0, -16.0)
        );
        // With 50 features, one outlier on Null Island is left out.
        let mut dutch: Vec<(f64, f64)> = (0..49)
            .map(|i| (4.0 + f64::from(i) / 16.0, 52.0 + f64::from(i) / 128.0))
            .collect();
        dutch.push((0.0, 0.0));
        assert_eq!(trimmed_bbox(&dutch), bbox(4.0, 52.0, 7.0, 52.375));
        // With fewer features, none are left out.
        assert_eq!(trimmed_bbox(&dutch[40..]), bbox(0.0, 0.0, 7.0, 52.375));
    }

    #[test]
    fn test_scanned_add() {
        let mut scanned = Scanned::default();
        scanned.add(same("a", 3.0, 1));
        scanned.add(RowInfo {
            relation: Relation::DeletionCandidate,
            country: Country::from_code(*b"CH"),
            wikidata: vec![1, 2],
            ..Default::default()
        });
        let ch = Country::from_code(*b"CH");
        for names in [vec!["denner"], vec!["denner", "denner satellit"], vec![]] {
            scanned.add(RowInfo {
                relation: Relation::DeletionCandidate,
                country: ch,
                names: names.into_iter().map(String::from).collect(),
                ..Default::default()
            });
        }
        assert_eq!(scanned.rows, 5);
        assert_eq!(scanned.spiders["a"].rows, 1);
        assert_eq!(scanned.deletions.len(), 2);
        // The candidate without names is by Wikidata ID or a Swiss
        // signal, so it has no number.
        assert_eq!(scanned.name_candidates, 2);
        assert_eq!(scanned.name_deletions[&ch]["denner"], [0, 1]);
        assert_eq!(scanned.name_deletions[&ch]["denner satellit"], [1]);
    }

    #[test]
    fn test_lookups_name_deletions() {
        let ch = Country::from_code(*b"CH");
        let de = Country::from_code(*b"DE");
        let name_deletions = NameDeletions::from([(
            ch,
            HashMap::from([
                ("denner".to_string(), vec![0, 1]),
                ("denner satellit".to_string(), vec![1, 2]),
            ]),
        )]);
        let (osm_brands, names, deletions) = Default::default();
        let lookups = Lookups {
            osm_brands: &osm_brands,
            names: &names,
            deletions: &deletions,
            name_deletions: &name_deletions,
        };
        let set = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<HashSet<_>>();
        assert_eq!(lookups.name_deletions(ch, &set(&[])), None);
        assert_eq!(lookups.name_deletions(ch, &set(&["denner"])), Some(2));
        // Candidate 1 has both names, but counts once.
        assert_eq!(
            lookups.name_deletions(ch, &set(&["denner", "denner satellit"])),
            Some(3)
        );
        assert_eq!(lookups.name_deletions(ch, &set(&["migros"])), Some(0));
        assert_eq!(lookups.name_deletions(de, &set(&["denner"])), Some(0));
    }

    #[test]
    fn test_write() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let out = dir.path().join(FILENAME);
        let ch = Country::from_code(*b"CH");
        let mut stats = Spider::default();
        stats.add(same("denner", 3.0, 1));
        stats.add(RowInfo {
            camera_corrected: true,
            address: Some(AddressState::FineUnparsed),
            address_agreement: None,
            ..same("denner", 3.0, 2)
        });
        let counts = spider_counts::SpiderCounts {
            spider: "denner".into(),
            features: 7,
            no_geometry: 1,
            bad_geometry: 1,
            no_kind: 1,
            unknown_kind: 2,
            exact_coords_hits: 4,
            google_camera_coords_hits: 9,
            google_camera_coords_offset: Some(-0.0022),
            dataset_attributes: vec![
                ("@spider".into(), "denner".into()),
                ("license".into(), "Creative Commons Zero".into()),
            ],
            ..Default::default()
        };
        let empty = Spider::default();
        let fallback = fallback::Fallback {
            spider: "denner".into(),
            breakage: fallback::Breakage::Unfinished,
            latest_features: None,
            run_id: "2026-11-07-13-32-34".into(),
            start_time: time::UtcDateTime::from_unix_timestamp(1_794_058_354)?,
            output_url: "https://example.org/output.zip".into(),
            features: 7,
            errors: 0,
        };
        let run_stats = run_stats::SpiderRunStats {
            spider: "denner".into(),
            features: 7,
            errors: 0,
            filename: Some("locations/spiders/denner_ch.py".into()),
        };
        let rows = [
            Row {
                spider: "denner",
                counts: Some(&counts),
                run_stats: Some(&run_stats),
                fallback: Some(&fallback),
                atp_run: Some(fallback.start_time),
                diagnostics: None,
                stats: &stats,
            },
            Row {
                spider: "unknown",
                counts: None,
                run_stats: None,
                fallback: None,
                atp_run: None,
                diagnostics: None,
                stats: &empty,
            },
        ];
        let osm_brands = HashMap::from([
            ((379911, ch, "shop=supermarket".to_string()), 7),
            ((379911, ch, "amenity=cafe".to_string()), 100),
        ]);
        let names = HashMap::from([(379911, "Denner".to_string())]);
        let deletions = HashMap::from([((ch, 379911), 2)]);
        let name_deletions =
            NameDeletions::from([(ch, HashMap::from([("denner".to_string(), vec![0, 1, 2])]))]);
        let lookups = Lookups {
            osm_brands: &osm_brands,
            names: &names,
            deletions: &deletions,
            name_deletions: &name_deletions,
        };
        write(
            &rows,
            &lookups,
            Some("spider-stats-20261109-a1b2c3d4.parquet"),
            &out,
        )?;

        let builder = ParquetRecordBatchReaderBuilder::try_new(File::open(&out)?)?;
        let kv = builder
            .metadata()
            .file_metadata()
            .key_value_metadata()
            .context("no key-value metadata")?;
        assert!(
            kv.iter().any(|e| e.key == PREVIOUS_KEY
                && e.value.as_deref() == Some("spider-stats-20261109-a1b2c3d4.parquet")),
            "{kv:?}"
        );
        assert_eq!(
            read_previous(&out)?.as_deref(),
            Some("spider-stats-20261109-a1b2c3d4.parquet")
        );
        let reader = builder.build()?;
        let batch = reader.into_iter().next().context("no batch")??;
        assert_eq!(batch.schema().as_ref(), &schema());
        assert_eq!(batch.num_rows(), 2);
        let u64s = |name: &str| {
            batch
                .column_by_name(name)
                .unwrap()
                .as_any()
                .downcast_ref::<UInt64Array>()
                .unwrap()
                .clone()
        };
        // 7 features: 1 without geometry, 1 with bad geometry, 1 without
        // a kind, 2 of an unknown kind, and 2 conflated rows.
        assert_eq!(
            (
                u64s("no_geometry").value(0),
                u64s("bad_geometry").value(0),
                u64s("no_kind").value(0),
                u64s("no_matcher").value(0),
            ),
            (1, 1, 1, 2)
        );
        assert_eq!(
            (
                u64s("exact_coords_hits").value(0),
                u64s("google_camera_coords_hits").value(0),
                u64s("google_camera_coords_control").value(0),
                u64s("same_google_camera_coords").value(0),
            ),
            (4, 9, 0, 1)
        );
        assert!(u64s("google_camera_coords_hits").is_null(1));
        let offset = batch
            .column_by_name("google_camera_coords_offset_deg")
            .unwrap()
            .as_any()
            .downcast_ref::<Float32Array>()
            .unwrap()
            .clone();
        assert!((offset.value(0) - -0.0022).abs() < 1e-7);
        assert!(offset.is_null(1));
        assert!(u64s("no_matcher").is_null(1));
        assert_eq!(u64s("atp_features").value(0), 7);
        assert_eq!(u64s("missing_taken").value(1), 0);
        assert_eq!(u64s("shared_positions_same_kind").value(0), 0);
        assert_eq!(u64s("shared_osm_features_same_kind").value(1), 0);
        let oh = batch
            .column_by_name("opening_hours_top_value")
            .unwrap()
            .as_any()
            .downcast_ref::<StringArray>()
            .unwrap()
            .clone();
        assert_eq!(oh.value(0), "Mo-Sa 08:00-20:00");
        assert!(oh.is_null(1));
        let strings = |name: &str| {
            let column = batch.column_by_name(name).unwrap();
            let column = column.as_any().downcast_ref::<StringArray>().unwrap();
            (0..2)
                .map(|i| (!column.is_null(i)).then(|| column.value(i).to_string()))
                .collect::<Vec<_>>()
        };
        let atp_run = batch
            .column_by_name("atp_run")
            .unwrap()
            .as_any()
            .downcast_ref::<arrow::array::TimestampMillisecondArray>()
            .unwrap()
            .clone();
        assert_eq!(atp_run.value(0), 1_794_058_354_000);
        assert!(atp_run.is_null(1));
        assert_eq!(
            strings("fallback_reason"),
            [Some("unfinished".to_string()), None]
        );
        assert_eq!(
            strings("atp_source_file"),
            [Some("locations/spiders/denner_ch.py".to_string()), None]
        );

        let attributes = get_tags(&batch, "dataset_attributes", 0)?;
        assert_eq!(attributes, counts.dataset_attributes);
        assert!(
            batch
                .column_by_name("dataset_attributes")
                .unwrap()
                .is_null(1)
        );

        let brands = batch.column_by_name("brands").unwrap();
        let brands = brands.as_any().downcast_ref::<ListArray>().unwrap();
        let brand = brands.value(0);
        let brand = brand.as_any().downcast_ref::<StructArray>().unwrap();
        let field = |name: &str| {
            brand
                .column_by_name(name)
                .unwrap()
                .as_any()
                .downcast_ref::<UInt64Array>()
                .unwrap()
                .value(0)
        };
        let values = batch.column_by_name("values").unwrap();
        let values = values.as_any().downcast_ref::<ListArray>().unwrap();
        let denner = values.value(0);
        let denner = denner.as_any().downcast_ref::<StructArray>().unwrap();
        let key = denner
            .column(0)
            .as_any()
            .downcast_ref::<StringArray>()
            .unwrap();
        assert_eq!((key.value(0), key.value(1)), ("name", "phone"));
        let column = |i: usize| {
            denner
                .column(i)
                .as_any()
                .downcast_ref::<UInt64Array>()
                .unwrap()
                .clone()
        };
        // Two features with the same name, and different phones.
        assert_eq!((column(1).value(0), column(3).value(0)), (2, 2));
        assert_eq!((column(1).value(1), column(3).value(1)), (2, 1));
        assert!(column(2).is_null(0));
        assert_eq!(column(2).value(1), 0);
        assert_eq!(values.value(1).len(), 0);

        // Only the supermarkets count, since the spider has no cafes.
        assert_eq!(field("osm_features"), 7);
        assert_eq!(field("deletion_candidates"), 2);
        assert_eq!(field("deletion_candidates_by_name"), 3);
        assert_eq!(brands.value(1).len(), 0);

        let bbox_of = |array: &dyn Array, row: usize| {
            let b = array.as_any().downcast_ref::<StructArray>().unwrap();
            (!b.is_null(row)).then(|| {
                ["xmin", "ymin", "xmax", "ymax"].map(|name| {
                    b.column_by_name(name)
                        .unwrap()
                        .as_any()
                        .downcast_ref::<Float32Array>()
                        .unwrap()
                        .value(row)
                })
            })
        };
        // The fixture's feature lies at 8.5 + 3 / 1024 degrees east.
        let x = 8.5 + 3.0 / 1024.0;
        let bbox = batch.column_by_name("bbox").unwrap();
        assert_eq!(bbox_of(bbox, 0), Some([x, 47.375, x, 47.375]));
        assert_eq!(bbox_of(bbox, 1), None);
        let brand_bbox = brand.column_by_name("bbox").unwrap();
        assert_eq!(bbox_of(brand_bbox, 0), Some([x, 47.375, x, 47.375]));

        let addresses = batch.column_by_name("addresses").unwrap();
        let addresses = addresses.as_any().downcast_ref::<ListArray>().unwrap();
        let denner = addresses.value(0);
        let denner = denner.as_any().downcast_ref::<StructArray>().unwrap();
        assert_eq!(denner.len(), 1);
        let country = denner
            .column_by_name("country")
            .unwrap()
            .as_any()
            .downcast_ref::<StringArray>()
            .unwrap();
        assert_eq!(country.value(0), "CH");
        let counts = AddressState::NAMES.map(|name| {
            denner
                .column_by_name(name)
                .unwrap()
                .as_any()
                .downcast_ref::<UInt64Array>()
                .unwrap()
                .value(0)
        });
        // One fine and parsed, whose address OSM has too, and one fine
        // but unparsed.
        assert_eq!(counts, [0, 0, 1, 1, 0, 1, 0, 0]);
        assert_eq!(addresses.value(1).len(), 0);

        // The only brand of denner's features names it; `unknown` has
        // no features, and no name.
        assert_eq!(
            read_display_names(&out)?,
            HashMap::from([("denner".to_string(), "Denner".to_string())])
        );
        Ok(())
    }

    #[test]
    fn test_write_one_row_group() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let out = dir.path().join("spider-stats.parquet");
        let stats = Spider::default();
        let rows: Vec<Row> = (0..1000)
            .map(|_| Row {
                spider: "unknown",
                counts: None,
                run_stats: None,
                fallback: None,
                atp_run: None,
                diagnostics: None,
                stats: &stats,
            })
            .collect();
        let lookups = Lookups {
            osm_brands: &HashMap::new(),
            names: &HashMap::new(),
            deletions: &HashMap::new(),
            name_deletions: &NameDeletions::new(),
        };
        write(&rows, &lookups, None, &out)?;
        let builder = ParquetRecordBatchReaderBuilder::try_new(File::open(&out)?)?;
        assert_eq!(builder.metadata().num_row_groups(), 1);
        assert_eq!(builder.metadata().file_metadata().num_rows(), 1000);
        Ok(())
    }

    #[test]
    fn test_is_language_tag() {
        for tag in [
            "en",
            "de",
            "ja",
            "gsw",
            "de-CH",
            "zh-Hant",
            "zh-Hant-TW",
            "es-419",
        ] {
            assert!(is_language_tag(tag), "{tag}");
        }
        for tag in [
            "",
            "e",
            "short",
            "de-",
            "-de",
            "de_CH",
            "12",
            "de-toolongtag",
        ] {
            assert!(!is_language_tag(tag), "{tag}");
        }
    }

    #[test]
    fn test_spider_name_to_json() -> Result<()> {
        let one = SpiderName::One("OpenTransportData.swiss".to_string());
        assert_eq!(serde_json::to_string(&one)?, r#""OpenTransportData.swiss""#);
        let zurich = SpiderName::ByLanguage(BTreeMap::from([
            ("en".to_string(), "City of Zurich".to_string()),
            ("de".to_string(), "Stadt Zürich".to_string()),
        ]));
        assert_eq!(
            serde_json::to_string(&zurich)?,
            r#"{"de":"Stadt Zürich","en":"City of Zurich"}"#
        );
        Ok(())
    }

    #[test]
    fn test_spider_display_name() {
        let attrs = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        let denner = [(Some("Q379911"), Some("Denner"))];
        let full_name = |a: &[(&str, &str)], b: &[(Option<&str>, Option<&str>)]| {
            spider_display_name(&attrs(a), b)
        };
        let name = |a: &[(&str, &str)], b: &[(Option<&str>, Option<&str>)]| {
            full_name(a, b).map(|n| n.preferred().to_string())
        };
        let by_language = |pairs: &[(&str, &str)]| {
            SpiderName::ByLanguage(
                pairs
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
            )
        };

        // The attribution comes first, then English, then any language.
        let all = [
            ("attribution", "required"),
            ("attribution:name", " OurAirports Data "),
            ("attribution:name:en", "City of Zurich"),
        ];
        assert_eq!(
            full_name(&all, &denner),
            Some(SpiderName::One("OurAirports Data".to_string()))
        );
        assert_eq!(name(&all[2..], &denner).as_deref(), Some("City of Zurich"));
        let localized = [
            ("attribution:name:fr", "Ville de Zurich"),
            ("attribution:name:de", " Stadt Zürich"),
        ];
        assert_eq!(name(&localized, &[]).as_deref(), Some("Stadt Zürich"));

        // All the languages are kept, but not keys that aren't one.
        let zurich = [
            ("attribution:name:en", "City of Zurich"),
            ("attribution:name:de", "Stadt Zürich"),
            ("attribution:name:short", "Zürich"),
            ("attribution:name:de-CH", "© Stadt Zürich"),
        ];
        assert_eq!(
            full_name(&zurich, &denner),
            Some(by_language(&[
                ("de", "Stadt Zürich"),
                ("en", "City of Zurich")
            ]))
        );
        assert_eq!(name(&zurich, &denner).as_deref(), Some("City of Zurich"));
        assert_eq!(
            full_name(&[("attribution:name:short", "Zürich")], &denner),
            Some(SpiderName::One("Denner".to_string()))
        );
        assert_eq!(
            name(&[("attribution:name", " "), ("license", "CC0")], &denner).as_deref(),
            Some("Denner")
        );

        // Credit lines aren't names.
        let ogl =
            "Contains public sector information licensed under the Open Government Licence v3.0.";
        assert_eq!(name(&[("attribution:name", ogl)], &[]), None);
        assert_eq!(
            name(
                &[
                    ("attribution:name", "© City"),
                    ("attribution:name:en", "City")
                ],
                &[]
            )
            .as_deref(),
            Some("City")
        );
        let long = "x".repeat(MAX_ATTRIBUTION_NAME_CHARS + 1);
        assert_eq!(
            name(&[("attribution:name", &long)], &denner).as_deref(),
            Some("Denner")
        );

        // One brand, also in several countries.
        let two_countries = [denner[0], denner[0]];
        assert_eq!(name(&[], &two_countries).as_deref(), Some("Denner"));

        // Several IDs, or some features without one, or no name.
        assert_eq!(name(&[], &[denner[0], (Some("Q2"), Some("Other"))]), None);
        assert_eq!(name(&[], &[denner[0], (None, None)]), None);
        assert_eq!(name(&[], &[(None, None)]), None);
        assert_eq!(name(&[], &[(Some("Q379911"), None)]), None);
        assert_eq!(name(&[], &[]), None);
    }
}
