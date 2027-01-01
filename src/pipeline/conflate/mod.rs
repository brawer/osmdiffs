use super::atp::breakdown::Classifier;
use super::atp::camera;
use super::atp::nondescript::Signal;
use super::atp::spider_counts;
use super::id_presets::Presets;
use super::importance::{Quantiles, Signals};
use super::last_modified;
use crate::{
    make_progress_bar,
    matchers::{
        OsmCandidate, Rules, brand_domains::BrandDomains, brand_names::NsiNames,
        contact::Nondescript, create_matcher, match_distance,
    },
    pipeline::EXTERNAL_SORT_CHUNK_BYTES,
    places::{Place, PlaceReader},
    tables::{AdminTable, Feature, LocalFeatureRef, OsmFeatures, StreetTable},
};
use anyhow::{Context, Ok, Result};
use ext_sort::{ExternalSorter, ExternalSorterBuilder, buffer::mem::MemoryLimitedBufferBuilder};
use geo::Centroid;
use indicatif::{MultiProgress, ProgressBar};
use rayon::prelude::*;
use s2::s1::ChordAngle;
use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

/// How often [produce_rows] logs a progress/memory snapshot while
/// running -- a wall-clock interval, not a feature count, since what
/// matters here is watching RSS/page-cache behavior *over time* as this
/// repeatedly queries and decodes from `OsmFeatureIndex`'s mmap'd
/// tables, not RSS at a fixed fraction of progress.
const PROGRESS_LOG_INTERVAL: Duration = Duration::from_secs(30);

/// Like `log::info!` with key-value pairs, but adds the fields of a
/// `pipeline::memstats` snapshot, so the memory usage between the
/// step's start and end lines shows up in the log: the sub-steps of
/// `conflate` hold large structures (the exclusive-match candidates,
/// the local coverage counts) that are gone again by `conflate: end`.
macro_rules! info_with_memory {
    ($($key:ident = $value:expr),* ; $message:literal) => {{
        let stats = crate::pipeline::memstats::snapshot();
        log::info!(
            $($key = $value,)*
            rss_bytes = stats.rss_bytes,
            rss_peak_bytes = stats.rss_peak_bytes,
            rss_anon_bytes = stats.rss_anon_bytes,
            rss_file_bytes = stats.rss_file_bytes,
            rss_shmem_bytes = stats.rss_shmem_bytes,
            cgroup_current_bytes = stats.cgroup_current_bytes,
            cgroup_max_bytes = stats.cgroup_max_bytes,
            cgroup_peak_bytes = stats.cgroup_peak_bytes;
            $message
        )
    }};
}

mod address;
pub(super) use address::{Agreement, compare as compare_address};
mod address_context;
mod admin_units;
mod city_names;
pub(super) mod deletion;
pub(super) mod diagnostics;
pub(super) mod evidence;
mod local_coverage;
mod located_in;
mod neighbourhoods;
mod osm_addresses;
mod post_boxes;
mod postcodes;
mod s2_util;
mod similar;
mod state_conventions;
mod state_table;
mod warning;
mod writer;
use address::Streets;
use admin_units::AdminUnits;
use deletion::{AtpCoverage, Candidate, Reason, deletion_reason, local_keys, place_country};
use diagnostics::{Diagnostics, Missing};
use local_coverage::{LocalCoverage, LocalKey, MIN_LOCAL_SHARE};
use located_in::{
    Host, address_host, atm_bank_host, charging_station_host, counter_host, department_brands,
    department_store_host, enclosing_host, find_departments, located_in_tag, mall_host, mapped_atm,
    post_partner_host, service_host,
};
use s2_util::MergedCellRanges;
use writer::{MatchInfo, ParquetRow, ParquetWriter};

/// The files that the `importance` column is computed from; see
/// `pipeline::importance`.
pub struct ImportanceInputs<'a> {
    pub osmviews: &'a Path,
    pub osmviews_ranks: &'a Path,
    pub qrank_quantiles: &'a Path,
}

pub fn conflate(
    atp: &Path,
    osm: &OsmFeatures,
    importance: &ImportanceInputs,
    progress: &MultiProgress,
    workdir: &Path,
    pipeline_run_id: &str,
) -> Result<PathBuf> {
    let nondescript_phones = Signal::Phone.path(workdir);
    let nondescript_emails = Signal::Email.path(workdir);
    let nondescript_websites = Signal::Website.path(workdir);
    let brand_domains_path = super::atp::brand_domains_path(workdir);
    // Which spiders get a corrected position; see [read_camera_spiders].
    let spider_counts_path = spider_counts::path(workdir);
    let mut inputs: Vec<&Path> = vec![
        atp,
        &nondescript_phones,
        &nondescript_emails,
        &nondescript_websites,
        &brand_domains_path,
        importance.osmviews,
        importance.osmviews_ranks,
        importance.qrank_quantiles,
    ];
    if spider_counts_path.exists() {
        inputs.push(&spider_counts_path);
    }
    let nsi_path = super::nsi::path(workdir);
    if nsi_path.exists() {
        inputs.push(&nsi_path);
    }
    // Without the street-name index, as in some tests, no street is
    // found, and the `address` column stays empty.
    let streets_path = super::osm::streets_path(workdir);
    if streets_path.exists() {
        inputs.push(&streets_path);
    }
    let neighbourhoods_path = super::osm::neighbourhoods_path(workdir);
    if neighbourhoods_path.exists() {
        inputs.push(&neighbourhoods_path);
    }
    let places_path = super::osm::places_path(workdir);
    if places_path.exists() {
        inputs.push(&places_path);
    }
    let addr_streets_path = super::osm::addr_streets_path(workdir);
    if addr_streets_path.exists() {
        inputs.push(&addr_streets_path);
    }
    let single_addr_streets_path = super::osm::single_addr_streets_path(workdir);
    if single_addr_streets_path.exists() {
        inputs.push(&single_addr_streets_path);
    }
    let house_numbers_path = super::osm::house_numbers_path(workdir);
    if house_numbers_path.exists() {
        inputs.push(&house_numbers_path);
    }
    // Without the admin-unit table, as in some tests, nothing is looked up.
    let admin_units_path = super::osm::admin_units_path(workdir);
    if admin_units_path.exists() {
        inputs.push(&admin_units_path);
    }
    // The classes of the breakdown of missing features, as in
    // `import_atp`; without the presets, as in some tests, every feature
    // is classless.
    let presets_path = super::id_presets::path(workdir);
    if presets_path.exists() {
        inputs.push(&presets_path);
    }
    let input_modified = last_modified(&inputs)?.max(osm.modified()?);
    let out_path = workdir.join("conflated.parquet");
    let diagnostics_path = diagnostics::path(workdir);
    let missing_breakdown_path = diagnostics::missing_breakdown_path(workdir);
    if out_path.exists()
        && diagnostics_path.exists()
        && missing_breakdown_path.exists()
        && last_modified(&[&out_path])? >= input_modified
    {
        return Ok(out_path);
    }

    let nondescript = Nondescript::open(
        &nondescript_phones,
        &nondescript_emails,
        &nondescript_websites,
    )?;
    let brand_domains = BrandDomains::open(&brand_domains_path)?;
    log::info!(count = brand_domains.len(); "conflate: read brand domains");
    // Without NSI, as in some tests, names come from ATP's tags alone.
    let nsi = if nsi_path.exists() {
        NsiNames::open(&nsi_path)?
    } else {
        NsiNames::default()
    };
    log::info!(
        wikidata_ids = nsi.len(), version = nsi.version.as_str();
        "conflate: read name-suggestion-index"
    );
    let camera_spiders = read_camera_spiders(&spider_counts_path)?;
    log::info!(
        spiders = camera_spiders.len();
        "conflate: spiders whose positions look like Google Maps camera centers"
    );
    let signals = Signals::open(
        importance.osmviews,
        importance.osmviews_ranks,
        importance.qrank_quantiles,
    )?;
    let open_table = |path: &Path| -> Result<Option<StreetTable>> {
        Ok(if path.exists() {
            Some(StreetTable::open(path)?)
        } else {
            None
        })
    };
    // Opened a second time, for the estates of Bulgarian block
    // addresses; the table is memory-mapped, so this costs little.
    let streets = Streets::new(
        open_table(&streets_path)?,
        open_table(&neighbourhoods_path)?,
    )
    .with_admin(if admin_units_path.exists() {
        Some(AdminTable::open(&admin_units_path)?)
    } else {
        None
    })
    .with_places(open_table(&places_path)?)
    .with_addr_streets(open_table(&addr_streets_path)?)
    .with_single_addr_streets(open_table(&single_addr_streets_path)?)
    .with_house_numbers(open_table(&house_numbers_path)?);
    let mut admin_units = AdminUnits::new(if admin_units_path.exists() {
        Some(AdminTable::open(&admin_units_path)?)
    } else {
        None
    })
    .with_places(open_table(&places_path)?);
    // The learned state conventions are for logging only, as a check
    // of the hand-written `state_table` (#1185); the city names
    // normalize `addr:city` (#1188).
    if let Some(table) = admin_units.table() {
        let learned = osm_addresses::learn(table, osm, progress)?;
        admin_units.set_state_conventions(learned.states);
        admin_units.set_city_names(learned.cities);
        admin_units.set_neighbourhoods(learned.neighbourhoods);
        admin_units.set_postcodes(learned.postcodes);
    }
    let presets = if presets_path.exists() {
        Some(Presets::open(&presets_path)?)
    } else {
        None
    };
    let atp_reader = PlaceReader::open(atp)?;
    let num_atp_features = atp_reader.total_rows() as u64;
    let producer_progress =
        make_progress_bar(progress, "conflate.match", num_atp_features, "ATP features");
    let writer_progress = make_progress_bar(progress, "conflate.write", 0, "parquet rows");

    let mut producer_result = Ok(Diagnostics::default());
    let mut writer_result = Ok(());
    thread::scope(|s| {
        let (tx, rx) = sync_channel::<ParquetRow>(8192);
        s.spawn(|| {
            producer_result = produce_rows(
                &atp_reader,
                osm,
                Lookups {
                    nondescript: &nondescript,
                    brand_domains: &brand_domains,
                    nsi: &nsi,
                    camera_spiders: &camera_spiders,
                    presets: presets.as_ref(),
                },
                &RowInputs {
                    signals: &signals,
                    streets: &streets,
                    admin_units: &admin_units,
                },
                producer_progress,
                tx,
            );
        });
        s.spawn(|| {
            writer_result =
                write_conflated(rx, writer_progress, workdir, &out_path, pipeline_run_id);
        });
    });
    writer_result?;
    streets.log_counts();
    admin_units.log_counts();
    let diagnostics = producer_result?;
    diagnostics.write(&diagnostics_path)?;
    diagnostics.write_missing_breakdown(&missing_breakdown_path)?;

    Ok(out_path)
}

/// The spiders whose positions look like Google Maps camera centers,
/// by the counts that `import_atp` wrote to `path`, with the median
/// offset of their hits in degrees of longitude; see
/// [camera::is_google_camera_coords]. For their features, matching also
/// tries the position corrected by that offset. Without the file, as in
/// some tests, there are none.
fn read_camera_spiders(path: &Path) -> Result<HashMap<String, f64>> {
    if !path.exists() {
        return Ok(HashMap::new());
    }
    Ok(spider_counts::read(path)?
        .into_iter()
        .filter(camera::is_google_camera_coords)
        .filter_map(|c| Some((c.spider, c.google_camera_coords_offset?)))
        .collect())
}

/// Sends the row of `atp`, which matched `r`. When the match was made
/// at the position corrected for a Google Maps camera center (`shift`,
/// in degrees of longitude east), the row gives the corrected position,
/// and its evidence says so; otherwise the position as AllThePlaces
/// gave it.
fn send_match(
    atp: &Place,
    r: LocalFeatureRef,
    info: MatchInfo,
    shift: Option<f64>,
    osm: &OsmFeatures,
    rows: &RowInputs,
    out: &SyncSender<ParquetRow>,
) -> Result<()> {
    match shift {
        Some(shift) => send_row(
            &camera::corrected(atp, -shift),
            Some(r),
            info.at_camera_corrected(shift),
            osm,
            rows,
            out,
        ),
        None => send_row(atp, Some(r), info, osm, rows, out),
    }
}

struct ConflatedFeature {
    atp: Option<Place>,
    osm: Option<Feature>,
    /// See `pipeline::importance::score`.
    score: f32,
    matching: MatchInfo,
    /// The `address` column; see [address].
    address: Option<address::Address>,
    /// Its `context`; see [address_context].
    address_context: Option<address_context::AddressContext>,
}

/// What [send_row] needs besides the features themselves.
struct RowInputs<'a> {
    signals: &'a Signals<'a>,
    streets: &'a Streets<'a>,
    /// Looked up for every row, for `addr:city` and for logging; see
    /// [admin_units].
    admin_units: &'a AdminUnits<'a>,
}

/// How many candidates we keep for an ATP feature with an exclusive
/// matcher, so it can fall back when a better-scoring feature of the
/// same spider takes its first choice.
const EXCLUSIVE_CANDIDATES: usize = 4;

/// Candidates of an ATP feature whose matcher is exclusive, see
/// [crate::matchers::Matcher::is_exclusive], best first.
struct ExclusiveCandidates {
    /// Position of the ATP feature in [PlaceReader::read_all].
    ordinal: u64,
    /// Hash of the spider name: conflicts only count within a spider,
    /// so two feeds for the same station can both match it.
    spider: u64,
    /// Score, OSM feature, whether the matcher allows other ATP
    /// features to match it too ([crate::matchers::Matcher::may_share]),
    /// the rule that matched ([crate::matchers::Matcher::rule]), and
    /// all rules that agree ([crate::matchers::Matcher::rules]).
    candidates: Vec<(f64, LocalFeatureRef, bool, &'static str, Rules)>,
    /// The ATP feature's position, for [Self::colocated_radius].
    s2_cell_id: u64,
    /// See [crate::matchers::Matcher::colocated_radius].
    colocated_radius: Option<ChordAngle>,
}

fn count_spider(counts: &mut HashMap<String, u64>, spider: &str) {
    match counts.get_mut(spider) {
        Some(n) => *n += 1,
        None => {
            counts.insert(spider.to_string(), 1);
        }
    }
}

/// The spiders with the most features that no matcher handles, most
/// first, as `spider:count` separated by commas.
fn top_spiders(counts: &HashMap<String, u64>, n: usize) -> String {
    let mut top: Vec<(&String, &u64)> = counts.iter().collect();
    top.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    top.iter()
        .take(n)
        .map(|(spider, count)| format!("{spider}:{count}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn log_no_matcher(counts: &HashMap<String, u64>) {
    log::info!(
        features = counts.values().sum::<u64>(),
        spiders = counts.len(),
        top_spiders = top_spiders(counts, 20).as_str();
        "conflate.match: ATP features without a matcher"
    );
}

/// What [produce_rows] looks up about features and spiders, besides
/// the OSM features themselves.
struct Lookups<'a> {
    nondescript: &'a Nondescript,
    brand_domains: &'a BrandDomains,
    /// Names of brands, operators and networks; see
    /// [crate::matchers::brand_names].
    nsi: &'a NsiNames,
    /// Spiders whose positions look like Google Maps camera centers,
    /// with their median offset; see [read_camera_spiders].
    camera_spiders: &'a HashMap<String, f64>,
    /// iD's presets, to class missing features for the metrics.
    presets: Option<&'a Presets>,
}

/// Matches every ATP feature, in two passes. The first pass matches
/// features whose matcher isn't exclusive, or that have no candidate,
/// and sends their rows right away; for the others, it keeps the best
/// few candidates. Then
/// [assign_exclusive] gives each OSM feature to at most one ATP feature
/// per spider. The second pass sends the rows of the exclusive ones.
/// Finally, [send_deletion_candidates] sends rows for the OSM features
/// that nothing matched, if there is a strong signal that they are
/// gone.
fn produce_rows(
    atp_reader: &PlaceReader,
    osm: &OsmFeatures,
    lookups: Lookups,
    rows: &RowInputs,
    progress_bar: ProgressBar,
    out: SyncSender<ParquetRow>,
) -> Result<Diagnostics> {
    let Lookups {
        nondescript,
        brand_domains,
        nsi,
        camera_spiders,
        presets,
    } = lookups;
    let mut classifier = Classifier::new(presets);
    let coverer = s2::region::RegionCoverer {
        max_cells: 16,
        min_level: 12,
        max_level: s2::cellid::MAX_LEVEL as u8,
        level_mod: 1,
    };

    let start = Instant::now();
    let atp_features_processed = AtomicU64::new(0);
    let osm_candidates_decoded = AtomicU64::new(0);
    // Wall-clock timestamp (millis since `start`) of the last progress
    // log line, so concurrent workers can race on a compare_exchange to
    // decide who logs next -- occasionally missing or double-logging a
    // snapshot at the boundary is fine for a diagnostic like this.
    let last_progress_log_ms = AtomicU64::new(0);
    let exclusive = Mutex::new(Vec::new());
    // Exclusive candidates, by ATP ordinal and OSM feature, that
    // matched better at the position corrected for a Google Maps camera
    // center; see `atp::camera`.
    let corrected_candidates: Mutex<HashSet<(u64, LocalFeatureRef)>> = Mutex::new(HashSet::new());
    // Exclusive candidates, by ATP ordinal, whose matcher doesn't
    // report a feature it can't match as missing; see
    // [crate::matchers::Matcher::reports_missing].
    let silent_when_unmatched: Mutex<HashSet<u64>> = Mutex::new(HashSet::new());
    // Exclusive candidates, by ATP ordinal, whose matcher reports a
    // feature it can't match as `located_in` its host, but not as
    // missing.
    let missing_silenced: Mutex<HashSet<u64>> = Mutex::new(HashSet::new());
    let matched = MatchedSet::new(osm.index.len());
    // Shopping malls, and convenience stores or fuel stations with a
    // counter, that some ATP feature is `located_in`. The mall
    // exists, so it is no deletion candidate, but no ATP feature
    // matched it, so it doesn't count as matched for local coverage:
    // an AEON mall hosting a shop says nothing about whether ATP covers
    // AEON's other features nearby.
    let mall_hosts = MatchedSet::new(osm.index.len());
    let mut coverage = AtpCoverage::default();
    // ATP features per spider that no matcher handles, and that get no
    // row in conflated.parquet.
    let mut no_matcher_by_spider: HashMap<String, u64> = HashMap::new();
    let mut features_by_spider: HashMap<String, u64> = HashMap::new();
    let mut diagnostics = Diagnostics::default();
    let departments = find_departments(atp_reader)?;
    log::info!(
        departments = departments.len(),
        elapsed_seconds = start.elapsed().as_secs_f64();
        "conflate.departments: done"
    );
    // Departments that [find_departments] missed, but whose position is
    // inside an OSM store of their brand, by ordinal; see
    // [enclosing_host].
    let enclosing_hosts: Mutex<HashMap<u64, Host>> = Mutex::new(HashMap::new());
    let host_of = |ordinal: u64, atp: &Place| {
        // A partner's `located_in` is for its own rules.
        post_partner_host(atp)
            // Likewise an ATM's or agent's.
            .or_else(|| service_host(atp))
            .or_else(|| located_in_tag(atp))
            .or_else(|| departments.get(&ordinal).cloned())
            .or_else(|| {
                enclosing_hosts
                    .lock()
                    .expect("enclosing_hosts lock")
                    .get(&ordinal)
                    .cloned()
            })
            .or_else(|| charging_station_host(atp))
            // `Staples, 89 Union St`
            .or_else(|| address_host(atp))
    };
    let located_in_rows = AtomicU64::new(0);
    let mapped_atms = AtomicU64::new(0);
    // Sends the row of an ATP feature without a match, and returns
    // whether it is `missing_in_osm`, rather than `located_in`. With
    // `report_missing` false, only a `located_in` row goes out; see
    // [crate::matchers::Matcher::reports_located_in].
    let send_unmatched = |atp: &Place, host: Option<&Host>, report_missing: bool| -> Result<bool> {
        // An ATM that OSM maps a little farther away has no host.
        if let Some(probe) = mapped_atm(atp)
            && find_host(atp, &probe, osm)?.is_some()
        {
            mapped_atms.fetch_add(1, Ordering::Relaxed);
            return Ok(false);
        }
        let mut found = None;
        if let Some(host) = host {
            found = find_host(atp, host, osm)?.map(|r| (r, host.clone()));
        }
        // An ATM without another host may be in a bank of its brand.
        if found.is_none()
            && let Some(bank) = atm_bank_host(atp)
        {
            found = find_host(atp, &bank, osm)?.map(|r| (r, bank));
        }
        // A feature that would be missing may still be a counter in a
        // convenience store or fuel station, or in a mall or department
        // store. The mall goes first: ATP often puts a mall's tenants
        // at one point of the mall, which may lie in a department
        // store inside it, such as 18 shops of the South Shore Plaza in
        // Braintree, MA, in its Target.
        if found.is_none() && report_missing {
            let fallbacks = [
                counter_host(atp),
                mall_host(atp),
                department_store_host(atp),
            ];
            for fallback in fallbacks.into_iter().flatten() {
                if let Some(r) = find_host(atp, &fallback, osm)? {
                    found = Some((r, fallback));
                    break;
                }
            }
        }
        if let Some((r, host)) = found {
            let rule = host.rule();
            // The host exists, whether or not ATP has it.
            if host.counts_as_matched() {
                matched.insert(r);
            } else if host.keeps_from_deletion() {
                mall_hosts.insert(r);
            }
            located_in_rows.fetch_add(1, Ordering::Relaxed);
            let similar = similar::nearest_similar(atp, Some(r), osm)?;
            send_row(
                atp,
                Some(r),
                MatchInfo::located_in(rule).with_similar(similar),
                osm,
                rows,
                &out,
            )?;
            return Ok(false);
        }
        if !report_missing {
            return Ok(false);
        }
        let similar = similar::nearest_similar(atp, None, osm)?;
        // A feature of a camera spider that matched nowhere stays put,
        // but may well be further east.
        let likely_shift = camera_spiders.get(&atp.spider).map(|offset| -offset);
        let matching = MatchInfo::missing_in_osm()
            .with_similar(similar)
            .with_likely_shift(likely_shift);
        send_row(atp, None, matching, osm, rows, &out)?;
        Ok(true)
    };

    let mut batch_start: u64 = 0;
    for batch in atp_reader.read_all()? {
        let batch = batch?;
        // Which ATP features of this batch have a matcher that
        // [crate::matchers::Matcher::counts_for_coverage]: only these
        // count for `coverage`, since ATP features of a kind that we
        // don't match say nothing about unmatched OSM features.
        let has_matcher: Vec<AtomicBool> = batch.iter().map(|_| AtomicBool::new(false)).collect();
        let no_matcher: Vec<AtomicBool> = batch.iter().map(|_| AtomicBool::new(false)).collect();
        // Why each ATP feature of this batch that is missing in OSM
        // found no match, for the diagnostics.
        let missing: Vec<OnceLock<Missing>> = batch.iter().map(|_| OnceLock::new()).collect();
        // Each batch is processed by the Rayon thread pool in parallel,
        // but the outer loop is sequential — so nearby places (within a
        // batch) always go to nearby workers, preserving spatial locality.
        batch.par_iter().enumerate().try_for_each(|(i, atp)| {
            progress_bar.inc(1);
            atp_features_processed.fetch_add(1, Ordering::Relaxed);
            maybe_log_progress(start, &last_progress_log_ms, || {
                (
                    atp_features_processed.load(Ordering::Relaxed),
                    osm_candidates_decoded.load(Ordering::Relaxed),
                )
            });

            let Some(matcher) = create_matcher(atp, nondescript, brand_domains, nsi) else {
                no_matcher[i].store(true, Ordering::Relaxed);
                return Ok(());
            };
            has_matcher[i].store(matcher.counts_for_coverage(), Ordering::Relaxed);
            // For a spider whose positions look like Google Maps camera
            // centers, the corrected position competes with the given
            // one; see `atp::camera`. `shift` is how far east it lies.
            let shift = camera_spiders.get(&atp.spider).map(|offset| -offset);
            let corrected = shift.map(|shift| camera::corrected(atp, -shift));
            let corrected_matcher = corrected
                .as_ref()
                .and_then(|c| create_matcher(c, nondescript, brand_domains, nsi));
            // The OSM features that matched better at the corrected
            // position.
            let mut via_corrected = HashSet::new();
            let mut host = host_of(batch_start + i as u64, atp);
            let keep = if matcher.is_exclusive() {
                EXCLUSIVE_CANDIDATES
            } else {
                1
            };
            let radius = matcher
                .max_distance()
                .unwrap_or_else(|| match_distance(&atp.mask));
            let cover = |place: &Place| {
                let s2_cell = s2::cell::Cell::from(s2::cellid::CellID(place.s2_cell_id));
                let cap = s2::cap::Cap::from_center_chordangle(&s2_cell.center(), &radius);
                coverer.covering(&cap)
            };
            let covering = match &corrected {
                Some(corrected) => s2::cellunion::CellUnion::union(&cover(atp), &cover(corrected)),
                None => cover(atp),
            };
            let mut best = Vec::<(f64, LocalFeatureRef)>::new();
            // OSM features of the kind that the matcher found no
            // evidence for, for the diagnostics.
            let mut rejected = Vec::new();
            // A department-category feature that isn't known to be in a
            // host yet may still be inside an OSM store of its brand, so
            // its candidates are held and scored only once all have been
            // seen, when the host is known; see [enclosing_host].
            let maybe_enclosed = match host {
                None => department_brands(atp),
                Some(_) => None,
            };
            let point = maybe_enclosed.as_ref().map(|_| {
                let ll = s2::latlng::LatLng::from(s2::cellid::CellID(atp.s2_cell_id));
                geo::Point::new(ll.lng.deg(), ll.lat.deg())
            });
            let mut held = Vec::new();
            let mut score_candidate =
                |r: LocalFeatureRef, feature: &Feature, host: Option<&Host>| -> Result<()> {
                    let candidate = OsmCandidate {
                        feature,
                        strings: &osm.strings,
                    };
                    if host.is_some_and(|h| h.excludes(candidate.tags())) {
                        return Ok(());
                    }
                    let mut score = matcher.score_osm_candidate(&candidate);
                    if let Some(m) = &corrected_matcher {
                        let s = m.score_osm_candidate(&candidate);
                        if s > score {
                            score = s;
                            via_corrected.insert(r);
                        }
                    }
                    if score <= 0.0 && rejected.len() < diagnostics::MAX_REJECTED {
                        rejected.push(r);
                    }
                    keep_best(&mut best, keep, score, r);
                    Ok(())
                };
            for (lo, hi) in MergedCellRanges::new(covering) {
                for r in osm
                    .index
                    .query(lo..=hi, matcher.query_mask().unwrap_or(atp.mask))
                {
                    let feature = osm.index.get_feature(r)?;
                    osm_candidates_decoded.fetch_add(1, Ordering::Relaxed);
                    let (Some((own, brands)), Some(point)) = (&maybe_enclosed, &point) else {
                        score_candidate(r, &feature, host.as_ref())?;
                        continue;
                    };
                    if host.is_none() {
                        let candidate = OsmCandidate {
                            feature: &feature,
                            strings: &osm.strings,
                        };
                        host = enclosing_host(
                            own,
                            brands,
                            candidate.tags(),
                            || candidate.geometry().ok(),
                            point,
                        );
                    }
                    held.push((r, feature));
                }
            }
            for (r, feature) in &held {
                score_candidate(*r, feature, host.as_ref())?;
            }
            if maybe_enclosed.is_some()
                && let Some(host) = &host
            {
                enclosing_hosts
                    .lock()
                    .expect("enclosing_hosts lock")
                    .insert(batch_start + i as u64, host.clone());
            }

            // An exclusive matcher without candidates has nothing to
            // compete for, so its row can go out right away; that keeps
            // the many unmatched ATP features out of `exclusive`.
            if matcher.is_exclusive() && !best.is_empty() {
                let mut candidates = Vec::with_capacity(best.len());
                for (score, r) in best {
                    let feature = osm.index.get_feature(r)?;
                    let candidate = OsmCandidate {
                        feature: &feature,
                        strings: &osm.strings,
                    };
                    let m = match &corrected_matcher {
                        Some(m) if via_corrected.contains(&r) => m,
                        _ => &matcher,
                    };
                    candidates.push((
                        score,
                        r,
                        m.may_share(&candidate),
                        m.rule(&candidate),
                        m.rules(&candidate),
                    ));
                }
                let mut hasher = std::hash::DefaultHasher::new();
                atp.spider.hash(&mut hasher);
                if !matcher.reports_located_in() {
                    silent_when_unmatched
                        .lock()
                        .expect("silent_when_unmatched lock")
                        .insert(batch_start + i as u64);
                } else if !matcher.reports_missing() {
                    missing_silenced
                        .lock()
                        .expect("missing_silenced lock")
                        .insert(batch_start + i as u64);
                }
                if !via_corrected.is_empty() {
                    corrected_candidates
                        .lock()
                        .expect("corrected_candidates lock")
                        .extend(via_corrected.iter().map(|&r| (batch_start + i as u64, r)));
                }
                exclusive
                    .lock()
                    .expect("exclusive lock")
                    .push(ExclusiveCandidates {
                        ordinal: batch_start + i as u64,
                        spider: hasher.finish(),
                        candidates,
                        s2_cell_id: atp.s2_cell_id,
                        colocated_radius: matcher.colocated_radius(),
                    });
                return Ok(());
            }
            let Some(&(score, r)) = best.first() else {
                if !matcher.reports_located_in() {
                    return Ok(());
                }
                if send_unmatched(atp, host.as_ref(), matcher.reports_missing())? {
                    let why = if rejected.is_empty() {
                        Missing::NoCandidate
                    } else {
                        Missing::Rejected(diagnostics::nearest(atp, &rejected, osm)?)
                    };
                    missing[i].set(why).expect("set once");
                }
                return Ok(());
            };
            matched.insert(r);
            let feature = osm.index.get_feature(r)?;
            let candidate = OsmCandidate {
                feature: &feature,
                strings: &osm.strings,
            };
            let shift = shift.filter(|_| via_corrected.contains(&r));
            let m = match (&corrected_matcher, shift) {
                (Some(m), Some(_)) => m,
                _ => &matcher,
            };
            let (rule, rules) = (m.rule(&candidate), m.rules(&candidate));
            send_match(
                atp,
                r,
                MatchInfo::same(score, rule, rules),
                shift,
                osm,
                rows,
                &out,
            )
        })?;
        let countries: Vec<_> = batch
            .par_iter()
            .zip(&has_matcher)
            .map(|(atp, has_matcher)| {
                has_matcher
                    .load(Ordering::Relaxed)
                    .then(|| place_country(atp))
            })
            .collect();
        for (atp, country) in batch.iter().zip(countries) {
            if let Some(country) = country {
                coverage.add(atp, country);
            }
        }
        for (atp, no_matcher) in batch.iter().zip(&no_matcher) {
            if no_matcher.load(Ordering::Relaxed) {
                count_spider(&mut no_matcher_by_spider, &atp.spider);
            }
            count_spider(&mut features_by_spider, &atp.spider);
        }
        for (atp, why) in batch.iter().zip(missing) {
            if let Some(why) = why.into_inner() {
                diagnostics.add_missing_place(atp, why, &mut classifier);
            }
        }
        batch_start += batch.len() as u64;
    }

    log_no_matcher(&no_matcher_by_spider);
    let spacing_bytes = coverage.finish();
    info_with_memory!(
        spacing_bytes = spacing_bytes,
        coverage_bytes = coverage.bytes(),
        radii = coverage.num_radii();
        "conflate.coverage: done"
    );

    let exclusive = exclusive.into_inner().expect("exclusive lock");
    let num_exclusive = exclusive.len();
    let exclusive_bytes = exclusive.capacity() * size_of::<ExclusiveCandidates>()
        + exclusive
            .iter()
            .map(|e| {
                e.candidates.capacity()
                    * size_of::<(f64, LocalFeatureRef, bool, &'static str, Rules)>()
            })
            .sum::<usize>();
    let assigned = assign_exclusive(&exclusive);
    // The score and rules of each assigned match.
    let assigned: HashMap<u64, Option<(LocalFeatureRef, f64, &'static str, Rules)>> = exclusive
        .iter()
        .map(|e| {
            let found = assigned[&e.ordinal].and_then(|r| {
                e.candidates
                    .iter()
                    .find(|c| c.1 == r)
                    .map(|&(score, r, _, rule, rules)| (r, score, rule, rules))
            });
            (e.ordinal, found)
        })
        .collect();
    drop(exclusive);
    let corrected_candidates = corrected_candidates
        .into_inner()
        .expect("corrected_candidates lock");
    let silent_when_unmatched = silent_when_unmatched
        .into_inner()
        .expect("silent_when_unmatched lock");
    let missing_silenced = missing_silenced
        .into_inner()
        .expect("missing_silenced lock");
    let mut ordinal: u64 = 0;
    for batch in atp_reader.read_all()? {
        for atp in batch? {
            if let Some(&osm_match) = assigned.get(&ordinal) {
                match osm_match {
                    Some((r, score, rule, rules)) => {
                        matched.insert(r);
                        let shift = camera_spiders
                            .get(&atp.spider)
                            .map(|offset| -offset)
                            .filter(|_| corrected_candidates.contains(&(ordinal, r)));
                        send_match(
                            &atp,
                            r,
                            MatchInfo::same(score, rule, rules),
                            shift,
                            osm,
                            rows,
                            &out,
                        )?;
                    }
                    None if silent_when_unmatched.contains(&ordinal) => {}
                    None => {
                        let report_missing = !missing_silenced.contains(&ordinal);
                        if send_unmatched(&atp, host_of(ordinal, &atp).as_ref(), report_missing)? {
                            diagnostics.add_missing_place(&atp, Missing::Taken, &mut classifier);
                        }
                    }
                }
            }
            ordinal += 1;
        }
    }

    send_deletion_candidates(osm, &coverage, &matched, &mall_hosts, rows.signals, &out)?;

    let chance_start = Instant::now();
    diagnostics::chance_pairs(
        atp_reader,
        &features_by_spider,
        osm,
        nondescript,
        brand_domains,
        nsi,
        &mut diagnostics,
    )?;
    log::info!(
        elapsed_seconds = chance_start.elapsed().as_secs_f64();
        "conflate.chance_pairs: done"
    );

    progress_bar.finish();
    info_with_memory!(
        elapsed_seconds = start.elapsed().as_secs_f64(),
        atp_features_processed = atp_features_processed.load(Ordering::Relaxed),
        osm_candidates_decoded = osm_candidates_decoded.load(Ordering::Relaxed),
        exclusive_atp_features = num_exclusive,
        exclusive_bytes = exclusive_bytes,
        located_in_rows = located_in_rows.load(Ordering::Relaxed),
        mapped_atms = mapped_atms.load(Ordering::Relaxed),
        exclusive_matched = assigned.values().filter(|m| m.is_some()).count();
        "conflate.match: done"
    );
    Ok(diagnostics)
}

/// The OSM features that some ATP feature matched, as one bit per
/// feature in the index.
struct MatchedSet(Vec<AtomicU64>);

impl MatchedSet {
    fn new(num_features: usize) -> Self {
        MatchedSet(
            (0..num_features.div_ceil(64))
                .map(|_| AtomicU64::new(0))
                .collect(),
        )
    }

    fn insert(&self, r: LocalFeatureRef) {
        let i = r.ordinal();
        self.0[i / 64].fetch_or(1 << (i % 64), Ordering::Relaxed);
    }

    fn contains(&self, r: LocalFeatureRef) -> bool {
        let i = r.ordinal();
        self.0[i / 64].load(Ordering::Relaxed) & (1 << (i % 64)) != 0
    }
}

/// Sends an OSM-only row for every OSM feature that no ATP feature
/// matched, but that [deletion_reason] considers a candidate for
/// deletion. See the [deletion] module for the signals.
///
/// Candidates by [Reason::Wikidata] and [Reason::Name] must also pass
/// [local_coverage]: enough OSM features of their brand nearby must
/// have been matched. That takes three steps: find the candidates,
/// count the matched OSM features of their brands, and then send the
/// candidates that pass. The `hosts`, malls that an ATP feature is
/// `located_in`, are never sent, but count as unmatched candidates for
/// local coverage, as without their tenants.
fn send_deletion_candidates(
    osm: &OsmFeatures,
    coverage: &AtpCoverage,
    matched: &MatchedSet,
    hosts: &MatchedSet,
    signals: &Signals,
    out: &SyncSender<ParquetRow>,
) -> Result<()> {
    let start = Instant::now();
    let counts: Mutex<HashMap<Reason, u64>> = Mutex::new(HashMap::new());
    let count_reason = |reason| {
        *counts
            .lock()
            .expect("counts lock")
            .entry(reason)
            .or_default() += 1;
    };
    let send = |feature: Feature, lng: f64, lat: f64, matching: MatchInfo| -> Result<()> {
        let candidate = OsmCandidate {
            feature: &feature,
            strings: &osm.strings,
        };
        let score = signals.score_osm(lng, lat, candidate.tags());
        let conflated = ConflatedFeature {
            atp: None,
            osm: Some(feature),
            score,
            matching,
            address: None,
            address_context: None,
        };
        out.send(ParquetRow::from_conflated(conflated, &osm.strings)?)?;
        Ok(())
    };
    let centroid = |candidate: &OsmCandidate| {
        let centroid = candidate.geometry().ok()?.centroid()?;
        Some((centroid.x(), centroid.y()))
    };

    // Find the candidates. The Swiss ones go out right away.
    let found: Vec<(LocalFeatureRef, Candidate, f64, f64)> = osm
        .index
        .all_refs()
        .filter(|&r| !matched.contains(r))
        .map(|r| -> Result<Option<_>> {
            let feature = osm.index.get_feature(r)?;
            let candidate = OsmCandidate {
                feature: &feature,
                strings: &osm.strings,
            };
            let location = || centroid(&candidate);
            let country = osm.index.country(r);
            let Some(found) = deletion_reason(candidate.tags(), coverage, country, location) else {
                return Ok(None);
            };
            // A feature without a location can't be put on a map, nor
            // sorted into the output file.
            let Some((lng, lat)) = location() else {
                return Ok(None);
            };
            if found.keys.is_empty() {
                if hosts.contains(r) {
                    return Ok(None);
                }
                count_reason(found.reason);
                let matching = MatchInfo::deletion_candidate(found.reason.as_str(), None);
                send(feature, lng, lat, matching)?;
                return Ok(None);
            }
            Ok(Some((r, found, lng, lat)))
        })
        .filter_map(Result::transpose)
        .collect::<Result<_>>()?;

    let mut local = LocalCoverage::default();
    for (_, candidate, lng, lat) in &found {
        for &key in &candidate.keys {
            local.add_candidate(key, *lng, *lat);
        }
    }

    // Count the matched OSM features of the candidates' brands.
    let wanted: HashSet<LocalKey> = found
        .iter()
        .flat_map(|(_, c, _, _)| c.keys.iter().copied())
        .collect();
    let matched_keys: Vec<(LocalKey, f64, f64)> = osm
        .index
        .all_refs()
        .filter(|&r| matched.contains(r))
        .map(|r| -> Result<Vec<_>> {
            let feature = osm.index.get_feature(r)?;
            let candidate = OsmCandidate {
                feature: &feature,
                strings: &osm.strings,
            };
            let mut keys = local_keys(candidate.tags());
            keys.retain(|k| wanted.contains(k));
            if keys.is_empty() {
                return Ok(Vec::new());
            }
            let Some((lng, lat)) = centroid(&candidate) else {
                return Ok(Vec::new());
            };
            Ok(keys.into_iter().map(|k| (k, lng, lat)).collect())
        })
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect();
    for (key, lng, lat) in &matched_keys {
        local.add_matched(*key, *lng, *lat);
    }

    // Send the candidates whose brand ATP covers around them.
    let dropped: Mutex<HashMap<Reason, u64>> = Mutex::new(HashMap::new());
    let thin = AtomicU64::new(0);
    found
        .par_iter()
        .try_for_each(|(r, candidate, lng, lat)| -> Result<()> {
            let best = candidate
                .keys
                .iter()
                .map(|&key| {
                    let radius = coverage.radius(key, candidate.country);
                    local.around(key, *lng, *lat, radius)
                })
                .max_by(|a, b| a.share().total_cmp(&b.share()))
                .unwrap_or_default();
            if hosts.contains(*r) {
                return Ok(());
            }
            if best.share() < MIN_LOCAL_SHARE {
                *dropped
                    .lock()
                    .expect("dropped lock")
                    .entry(candidate.reason)
                    .or_default() += 1;
                return Ok(());
            }
            // Besides the candidate itself, fewer than three OSM
            // features of its brand nearby: thin evidence.
            if best.matched + best.candidates < 4 {
                thin.fetch_add(1, Ordering::Relaxed);
            }
            count_reason(candidate.reason);
            let matching =
                MatchInfo::deletion_candidate(candidate.reason.as_str(), Some(best.share()));
            send(osm.index.get_feature(*r)?, *lng, *lat, matching)
        })?;

    let counts = counts.into_inner().expect("counts lock");
    let count = |reason| counts.get(&reason).copied().unwrap_or(0);
    let dropped = dropped.into_inner().expect("dropped lock");
    let num_dropped = |reason| dropped.get(&reason).copied().unwrap_or(0);
    info_with_memory!(
        elapsed_seconds = start.elapsed().as_secs_f64(),
        atp_wikidata_countries = coverage.num_wikidata_countries(),
        atp_name_countries = coverage.num_name_countries(),
        atp_has_swiss_transit = coverage.has_swiss_transit(),
        wikidata = count(Reason::Wikidata),
        name = count(Reason::Name),
        swiss_transit_id = count(Reason::SwissTransitId),
        swiss_transit_stop = count(Reason::SwissTransitStop),
        wikidata_not_local = num_dropped(Reason::Wikidata),
        name_not_local = num_dropped(Reason::Name),
        thin_local_evidence = thin.load(Ordering::Relaxed),
        local_coverage_entries = local.len(),
        local_coverage_bytes = local.bytes(),
        local_matched_keys = matched_keys.len();
        "conflate.deletion_candidates: done"
    );
    Ok(())
}

/// Adds the candidate `r` with `score` to `best`, which holds at most
/// `keep` candidates with positive scores, best first. Among equal
/// scores, the one seen first stays ahead; a candidate already in
/// `best` (an OSM feature can come up in several cell ranges) keeps
/// its place.
fn keep_best(best: &mut Vec<(f64, LocalFeatureRef)>, keep: usize, score: f64, r: LocalFeatureRef) {
    if score <= 0.0 || best.iter().any(|&(_, b)| b == r) {
        return;
    }
    let pos = best.partition_point(|&(s, _)| s >= score);
    if pos < keep {
        best.insert(pos, (score, r));
        best.truncate(keep);
    }
}

/// Assigns OSM features to ATP features with exclusive matchers, so
/// that no OSM feature goes to two ATP features of the same spider.
/// Greedy: the best-scoring pairs go first, and an ATP feature whose
/// candidates are all taken stays unmatched. A candidate that the
/// matcher allows to share is never taken away, but it does block it
/// for others that would not share it. An ATP feature also gets a
/// taken candidate if it lies within its
/// [crate::matchers::Matcher::colocated_radius] of the ATP feature
/// that took it first. Returns the OSM match (or none) of every ATP
/// feature, by its ordinal.
fn assign_exclusive(exclusive: &[ExclusiveCandidates]) -> HashMap<u64, Option<LocalFeatureRef>> {
    let mut assigned: HashMap<u64, Option<LocalFeatureRef>> =
        exclusive.iter().map(|e| (e.ordinal, None)).collect();
    let mut pairs: Vec<(f64, usize, LocalFeatureRef, bool)> = exclusive
        .iter()
        .enumerate()
        .flat_map(|(i, e)| {
            e.candidates
                .iter()
                .map(move |&(score, r, share, _, _)| (score, i, r, share))
        })
        .collect();
    // Best score first; ties by ordinal and feature, so that runs are
    // reproducible.
    pairs.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then(exclusive[a.1].ordinal.cmp(&exclusive[b.1].ordinal))
            .then(a.2.cmp(&b.2))
    });
    // For each taken (spider, OSM feature), the position of the ATP
    // feature that took it first.
    let mut taken: HashMap<(u64, LocalFeatureRef), u64> = HashMap::new();
    for (_, i, r, share) in pairs {
        let e = &exclusive[i];
        let slot = assigned
            .get_mut(&e.ordinal)
            .expect("every ordinal is in assigned");
        if slot.is_some() {
            continue;
        }
        let ok = match taken.entry((e.spider, r)) {
            Entry::Vacant(v) => {
                v.insert(e.s2_cell_id);
                true
            }
            Entry::Occupied(o) => share || is_colocated(e, *o.get()),
        };
        if ok {
            *slot = Some(r);
        }
    }
    assigned
}

/// Whether `e` lies within its colocated radius of the ATP feature at
/// `s2_cell_id`.
fn is_colocated(e: &ExclusiveCandidates, s2_cell_id: u64) -> bool {
    let Some(radius) = e.colocated_radius else {
        return false;
    };
    let center = |id| s2::cell::Cell::from(s2::cellid::CellID(id)).center();
    ChordAngle::from(center(e.s2_cell_id).distance(&center(s2_cell_id))) <= radius
}

/// The OSM feature of `host` nearest to `atp`, within
/// [Host::search_meters]. One whose outline contains `atp` counts as at
/// distance 0 if [Host::prefers_enclosing] or
/// [Host::enclosing_or_node_meters]; with the latter, only an area that
/// contains `atp`, or a node that close, counts.
/// Whether a postal partner, ATM or money transfer agent would be
/// `located_in` an OSM host, as in `send_unmatched`; for
/// [diagnostics::chance_pairs].
fn has_service_host(atp: &Place, osm: &OsmFeatures) -> Result<bool> {
    if let Some(probe) = mapped_atm(atp)
        && find_host(atp, &probe, osm)?.is_some()
    {
        return Ok(false);
    }
    for host in [
        post_partner_host(atp),
        service_host(atp),
        atm_bank_host(atp),
    ]
    .into_iter()
    .flatten()
    {
        if find_host(atp, &host, osm)?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn find_host(atp: &Place, host: &Host, osm: &OsmFeatures) -> Result<Option<LocalFeatureRef>> {
    let coverer = s2::region::RegionCoverer {
        max_cells: 16,
        min_level: 12,
        max_level: s2::cellid::MAX_LEVEL as u8,
        level_mod: 1,
    };
    let center = s2::cell::Cell::from(s2::cellid::CellID(atp.s2_cell_id)).center();
    let radius = crate::matchers::meters_to_chord_angle(host.search_meters());
    let max_rad = host.search_meters() / 6_371_000.0;
    let point = {
        let ll = s2::latlng::LatLng::from(s2::cellid::CellID(atp.s2_cell_id));
        geo::Point::new(ll.lng.deg(), ll.lat.deg())
    };
    let cap = s2::cap::Cap::from_center_chordangle(&center, &radius);
    let mut best: Option<(f64, LocalFeatureRef)> = None;
    for (lo, hi) in MergedCellRanges::new(coverer.covering(&cap)) {
        for r in osm.index.query(lo..=hi, host.mask()) {
            let feature = osm.index.get_feature(r)?;
            let candidate = OsmCandidate {
                feature: &feature,
                strings: &osm.strings,
            };
            if !host.is_host(candidate.tags()) {
                continue;
            }
            let Result::Ok(geometry) = candidate.geometry() else {
                continue;
            };
            let Some(centroid) = geometry.centroid() else {
                continue;
            };
            let ll = s2::latlng::LatLng::from_degrees(centroid.y(), centroid.x());
            // A counter's host must contain it, or its outline or node
            // be very close.
            if let Some(outline_meters) = host.outline_meters() {
                let meters = meters_to_geometry(&point, &geometry);
                if meters.is_none_or(|m| m > outline_meters) {
                    continue;
                }
                let d = meters.unwrap_or_default() / 6_371_000.0;
                if best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, r));
                }
                continue;
            }
            let node_meters = host.enclosing_or_node_meters();
            let encloses = (host.prefers_enclosing() || node_meters.is_some())
                && geo::Contains::contains(&geometry, &point);
            let d = if encloses {
                0.0
            } else {
                center.distance(&s2::point::Point::from(ll)).rad()
            };
            // A mall or department store must contain the feature, or
            // be a node close by.
            if let Some(node_meters) = node_meters
                && !encloses
                && (!matches!(geometry, geo::Geometry::Point(_)) || d > node_meters / 6_371_000.0)
            {
                continue;
            }
            // The covering reaches farther than the search radius, and
            // a charge point's station must really be close.
            if host.is_strict_radius() && d > max_rad {
                continue;
            }
            if best.is_none_or(|(b, _)| d < b) {
                best = Some((d, r));
            }
        }
    }
    Ok(best.map(|(_, r)| r))
}

/// The distance from `point` to `geometry` in meters: 0 inside an area,
/// else to the closest point of its outline, or of a line or node.
fn meters_to_geometry(point: &geo::Point, geometry: &geo::Geometry) -> Option<f64> {
    use geo::{ClosestPoint, Contains, Distance, Haversine};
    if geometry.contains(point) {
        return Some(0.0);
    }
    match geometry.closest_point(point) {
        geo::Closest::Intersection(q) | geo::Closest::SinglePoint(q) => {
            Some(Haversine.distance(*point, q))
        }
        geo::Closest::Indeterminate => None,
    }
}

fn send_row(
    atp: &Place,
    osm_match: Option<LocalFeatureRef>,
    matching: MatchInfo,
    osm: &OsmFeatures,
    rows: &RowInputs,
    out: &SyncSender<ParquetRow>,
) -> Result<()> {
    let feature = osm_match.map(|r| osm.index.get_feature(r)).transpose()?;
    let score = match &feature {
        Some(feature) => {
            let candidate = OsmCandidate {
                feature,
                strings: &osm.strings,
            };
            rows.signals.score(atp, candidate.tags())
        }
        None => rows.signals.score(atp, std::iter::empty()),
    };
    let osm_tags = feature.as_ref().map(|feature| {
        OsmCandidate {
            feature,
            strings: &osm.strings,
        }
        .tags()
        .collect::<Vec<_>>()
    });
    let mut address = rows
        .streets
        .address(atp, osm_tags.as_ref().map(|t| t.iter().copied()));
    let tags = rows.admin_units.observe(atp, osm_tags.as_deref());
    if let Some(address) = &mut address
        && !tags.is_empty()
    {
        // Not a key that the address has already, such as the
        // `addr:city` of a Taiwanese line.
        for (key, value) in tags {
            if !address.tags.iter().any(|(k, _)| *k == key) {
                address.tags.push((key, value));
            }
        }
        address.tags.sort();
    }
    // The OSM feature's centroid, or else the ATP feature's, which is
    // usually less accurate.
    let osm_centroid = feature.as_ref().and_then(|feature| {
        let candidate = OsmCandidate {
            feature,
            strings: &osm.strings,
        };
        let centroid = candidate.geometry().ok()?.centroid()?;
        Some((centroid.y(), centroid.x()))
    });
    let atp_centroid = || {
        let centroid = atp.shape().centroid()?;
        Some((centroid.y(), centroid.x()))
    };
    let (lat, lng) = osm_centroid.or_else(atp_centroid).unwrap_or_else(|| {
        let ll = s2::latlng::LatLng::from(s2::cellid::CellID(atp.s2_cell_id));
        (ll.lat.deg(), ll.lng.deg())
    });
    let units = match rows.admin_units.table() {
        Some(table) => table.units_at(lat, lng, &mut crate::tables::AdminLookupStats::default()),
        None => Vec::new(),
    };
    // Near a border, the feature's own `addr:country`, `addr:state`,
    // `addr:city`, neighbourhood and `addr:postcode` pick among the
    // units found: OSM's, or else ATP's.
    let atp_tags: Vec<(&str, &str)> = atp
        .tags
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let hints = osm_tags
        .as_deref()
        .map(address_context::Hints::from_tags)
        .unwrap_or_default()
        .or(address_context::Hints::from_tags(&atp_tags));
    let address_context = address_context::AddressContext::at(
        lat,
        lng,
        &units,
        address_context::Learned {
            cities: rows.admin_units.city_names(),
            neighbourhoods: rows.admin_units.neighbourhoods(),
            postcodes: rows.admin_units.postcodes(),
        },
        hints,
    );
    let conflated = ConflatedFeature {
        atp: Some(atp.deep_clone()),
        osm: feature,
        score,
        matching,
        address,
        address_context,
    };
    out.send(ParquetRow::from_conflated(conflated, &osm.strings)?)?;
    Ok(())
}

/// Logs a `conflate.match: progress` snapshot (elapsed time, the two
/// counts from `counts`, and a `pipeline::memstats` snapshot -- `rss_bytes`/
/// `rss_file_bytes` in particular, since that's where resident pages of
/// `OsmFeatureIndex`'s mmap'd tables are expected to show up) at most
/// once per [PROGRESS_LOG_INTERVAL], across however many parallel
/// callers race to call this. `counts` is a closure, not plain
/// arguments, so the (relaxed, so individually cheap) atomic loads to
/// build it only happen on the rare call that actually ends up logging.
fn maybe_log_progress(
    start: Instant,
    last_log_ms: &AtomicU64,
    counts: impl FnOnce() -> (u64, u64),
) {
    let now_ms = start.elapsed().as_millis() as u64;
    let last = last_log_ms.load(Ordering::Relaxed);
    let interval_ms = PROGRESS_LOG_INTERVAL.as_millis() as u64;
    if now_ms.saturating_sub(last) < interval_ms {
        return;
    }
    if last_log_ms
        .compare_exchange(last, now_ms, Ordering::Relaxed, Ordering::Relaxed)
        .is_err()
    {
        return; // another thread already logged this interval
    }

    let (atp_features_processed, osm_candidates_decoded) = counts();
    info_with_memory!(
        elapsed_seconds = start.elapsed().as_secs_f64(),
        atp_features_processed = atp_features_processed,
        osm_candidates_decoded = osm_candidates_decoded;
        "conflate.match: progress"
    );
}

fn write_conflated(
    cf: Receiver<ParquetRow>,
    progress: ProgressBar,
    workdir: &Path,
    out: &Path,
    pipeline_run_id: &str,
) -> Result<()> {
    let start = Instant::now();
    let row_count = AtomicU64::new(0);
    // write_conflated's only caller (conflate()) doesn't run any other
    // external sort concurrently with it, so this gets the full
    // chunk-size budget; see EXTERNAL_SORT_CHUNK_BYTES.
    let sorter: ExternalSorter<ParquetRow, std::io::Error, MemoryLimitedBufferBuilder> =
        ExternalSorterBuilder::new()
            .with_tmp_dir(workdir)
            .with_buffer(MemoryLimitedBufferBuilder::new(
                EXTERNAL_SORT_CHUNK_BYTES as u64,
            ))
            .build()?;
    // Every row's importance score, collected on the way into the sort:
    // `importance` is a score's quantile among all of them, which is
    // only known once every row has been produced.
    let scores = std::sync::Mutex::new(Vec::new());
    let sorted = sorter.sort(cf.iter().map(|row| {
        progress.set_length(row_count.fetch_add(1, Ordering::SeqCst));
        scores.lock().expect("scores lock").push(row.score());
        std::io::Result::Ok(row)
    }))?;
    // `sort` has consumed every row by now. Taken rather than
    // `into_inner`, since `sorted` still borrows `scores`.
    let quantiles = Quantiles::new(std::mem::take(&mut *scores.lock().expect("scores lock")));
    progress.set_length(row_count.load(Ordering::SeqCst));
    let provenance_bom = crate::pipeline::provenance::build_bom_for_conflated_parquet(
        workdir,
        pipeline_run_id,
        None, // the standalone sidecar BOM carries the file's own hashes; this embedded copy can't
    )
    .context("could not assemble provenance BOM")?
    .to_string();
    let mut writer =
        ParquetWriter::create(out, /* max_rows_per_group */ 200_000, &provenance_bom)?;
    for row in sorted {
        let row = row?;
        let importance = quantiles.get(row.score());
        writer.write(row, importance)?;
        progress.inc(1);
    }
    writer.close()?;
    progress.finish();
    info_with_memory!(
        elapsed_seconds = start.elapsed().as_secs_f64(),
        rows_written = row_count.load(Ordering::SeqCst),
        bytes_written = std::fs::metadata(out)?.len();
        "conflate.write: done"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(i: u32) -> LocalFeatureRef {
        LocalFeatureRef::for_test(i)
    }

    #[test]
    fn test_top_spiders() {
        let mut counts = HashMap::new();
        for spider in ["b", "a", "c", "a", "b", "a"] {
            count_spider(&mut counts, spider);
        }
        count_spider(&mut counts, "d");
        assert_eq!(top_spiders(&counts, 3), "a:3,b:2,c:1");
        assert_eq!(top_spiders(&HashMap::new(), 3), "");
    }

    #[test]
    fn test_keep_best() {
        let mut best = Vec::new();
        keep_best(&mut best, 3, 0.5, r(1));
        keep_best(&mut best, 3, 0.0, r(2)); // no evidence
        keep_best(&mut best, 3, 0.9, r(3));
        keep_best(&mut best, 3, 0.5, r(4)); // tie: first seen stays ahead
        keep_best(&mut best, 3, 0.9, r(3)); // seen again in another cell range
        keep_best(&mut best, 3, 0.1, r(5)); // too low to keep
        assert_eq!(best, vec![(0.9, r(3)), (0.5, r(1)), (0.5, r(4))]);

        // With room for one, behaves like keeping the first best.
        let mut one = Vec::new();
        keep_best(&mut one, 1, 0.5, r(1));
        keep_best(&mut one, 1, 0.5, r(2));
        keep_best(&mut one, 1, 0.7, r(3));
        assert_eq!(one, vec![(0.7, r(3))]);
    }

    fn candidates(ordinal: u64, spider: u64, c: &[(f64, u32)]) -> ExclusiveCandidates {
        ExclusiveCandidates {
            ordinal,
            spider,
            candidates: c
                .iter()
                .map(|&(s, i)| (s, r(i), false, "test", Rules::default()))
                .collect(),
            s2_cell_id: cell_at(0.0),
            colocated_radius: None,
        }
    }

    /// The S2 cell of a point `meters` north of Zürich HB.
    fn cell_at(meters: f64) -> u64 {
        let ll = s2::latlng::LatLng::from_degrees(47.3782 + meters / 111_195.0, 8.5402);
        s2::cellid::CellID::from(ll).0
    }

    #[test]
    fn test_assign_exclusive() {
        let assigned = assign_exclusive(&[
            // Two platforms of one stop both like OSM feature 1 best.
            // The better one keeps it; the other falls back to 2.
            candidates(0, 7, &[(0.6, 1), (0.5, 2)]),
            candidates(1, 7, &[(0.8, 1)]),
            // A third one only likes 1, which is taken: unmatched.
            candidates(2, 7, &[(0.4, 1)]),
            // Another spider's feature may take 1 as well.
            candidates(3, 8, &[(0.3, 1)]),
            // No candidates at all.
            candidates(4, 7, &[]),
        ]);
        assert_eq!(assigned[&0], Some(r(2)));
        assert_eq!(assigned[&1], Some(r(1)));
        assert_eq!(assigned[&2], None);
        assert_eq!(assigned[&3], Some(r(1)));
        assert_eq!(assigned[&4], None);
        assert_eq!(assigned.len(), 5);
    }

    #[test]
    fn test_assign_exclusive_shared() {
        let shared = |ordinal, score| ExclusiveCandidates {
            ordinal,
            spider: 7,
            candidates: vec![(score, r(1), true, "test", Rules::default())],
            s2_cell_id: cell_at(0.0),
            colocated_radius: None,
        };
        let assigned = assign_exclusive(&[
            // Three quays whose IDs are all on OSM feature 1.
            shared(0, 0.95),
            shared(1, 0.93),
            shared(2, 0.91),
            // A platform that is only in the same stop doesn't get it.
            candidates(3, 7, &[(0.7, 1), (0.6, 2)]),
        ]);
        assert_eq!(assigned[&0], Some(r(1)));
        assert_eq!(assigned[&1], Some(r(1)));
        assert_eq!(assigned[&2], Some(r(1)));
        assert_eq!(assigned[&3], Some(r(2)));
    }

    #[test]
    fn test_assign_exclusive_colocated() {
        let radius = Some(crate::matchers::meters_to_chord_angle(25.0));
        let at = |ordinal, spider, meters, c: &[(f64, u32)]| ExclusiveCandidates {
            s2_cell_id: cell_at(meters),
            colocated_radius: radius,
            ..candidates(ordinal, spider, c)
        };
        let assigned = assign_exclusive(&[
            // A car dealer's sales, and its service 10 m away: both
            // get the dealer's one OSM feature.
            at(0, 7, 0.0, &[(0.9, 1)]),
            at(1, 7, 10.0, &[(0.8, 1)]),
            // Another branch 300 m away falls back to its own feature,
            // a third one with nothing else stays unmatched.
            at(2, 7, 300.0, &[(0.5, 1), (0.4, 2)]),
            at(3, 7, 350.0, &[(0.3, 1)]),
            // Close to the second one, but not to the first one, which
            // took the feature: unmatched.
            at(4, 7, 30.0, &[(0.7, 1)]),
            // Without a colocated radius, even the same point can't share.
            candidates(5, 7, &[(0.6, 1)]),
        ]);
        assert_eq!(assigned[&0], Some(r(1)));
        assert_eq!(assigned[&1], Some(r(1)));
        assert_eq!(assigned[&2], Some(r(2)));
        assert_eq!(assigned[&3], None);
        assert_eq!(assigned[&4], None);
        assert_eq!(assigned[&5], None);
    }

    #[test]
    fn test_assign_exclusive_ties_are_reproducible() {
        let run = |order: &[u64]| {
            let all = [
                candidates(10, 7, &[(0.5, 1), (0.4, 2)]),
                candidates(11, 7, &[(0.5, 1), (0.4, 3)]),
            ];
            let input: Vec<_> = order
                .iter()
                .map(|&o| {
                    let e = &all[(o - 10) as usize];
                    ExclusiveCandidates {
                        ordinal: e.ordinal,
                        spider: e.spider,
                        candidates: e.candidates.clone(),
                        s2_cell_id: e.s2_cell_id,
                        colocated_radius: e.colocated_radius,
                    }
                })
                .collect();
            assign_exclusive(&input)
        };
        let a = run(&[10, 11]);
        let b = run(&[11, 10]);
        assert_eq!(a, b);
        assert_eq!(a[&10], Some(r(1)));
        assert_eq!(a[&11], Some(r(3)));
    }
}

#[cfg(test)]
mod find_host_tests {
    use super::*;
    use crate::matchers::MatchMask;
    use crate::tables::{Feature, FeatureToIndex, OsmFeatureIndex, StringPool};

    /// Zürich HB, moved `east` and `north` meters.
    fn at(east: f64, north: f64) -> (f64, f64) {
        (8.5402 + east / 75_000.0, 47.3782 + north / 111_195.0)
    }

    /// An [OsmFeatures] with one feature per entry of `features`, each
    /// with its tags and geometry.
    fn build_osm(
        dir: &std::path::Path,
        features: &[(&[(&str, &str)], geo::Geometry)],
    ) -> Result<OsmFeatures<'static>> {
        let mut strings: Vec<String> = features
            .iter()
            .flat_map(|(tags, _)| tags.iter())
            .flat_map(|(k, v)| [k.to_string(), v.to_string()])
            .collect();
        strings.sort();
        strings.dedup();
        let pool = StringPool::create(strings.into_iter(), dir, &dir.join("strings"))?;
        let mut fti: Vec<FeatureToIndex> = features
            .iter()
            .enumerate()
            .map(|(i, (tags, geometry))| {
                let mut mask = MatchMask::default();
                for (k, v) in tags.iter() {
                    mask.add_tag(k, v);
                }
                let c = geo::Centroid::centroid(geometry).expect("a centroid");
                let cell =
                    s2::cellid::CellID::from(s2::latlng::LatLng::from_degrees(c.y(), c.x())).0;
                FeatureToIndex {
                    centroid_s2_cell_id: cell,
                    feature: Some(Feature {
                        id: i as u64 * 10 + 2,
                        tags: tags
                            .iter()
                            .flat_map(|(k, v)| {
                                [
                                    pool.lookup(k).unwrap() as u32,
                                    pool.lookup(v).unwrap() as u32,
                                ]
                            })
                            .collect(),
                        geometry_wkb: crate::geometry::encode_wkb(geometry),
                        ..Default::default()
                    }),
                    match_mask: mask.0 as u32,
                    coverage_s2_cell_id: vec![cell],
                }
            })
            .collect();
        fti.sort_by_key(|f| f.centroid_s2_cell_id);
        let index = OsmFeatureIndex::create(fti.into_iter(), dir, &dir.join("osm-features.index"))?;
        Ok(OsmFeatures {
            index,
            strings: pool,
        })
    }

    fn place(tags: &[(&str, &str)], (lng, lat): (f64, f64)) -> Place {
        let coord = geo::Coord { x: lng, y: lat };
        Place::new(
            &coord,
            "newyorker".to_string(),
            MatchMask::SHOP,
            tags.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            &geo::Point::from(coord).into(),
            crate::utils::UtcTimestamp(
                time::UtcDateTime::from_unix_timestamp(1_770_000_000).unwrap(),
            ),
        )
        .unwrap()
    }

    /// A square of `size` meters with its south-west corner at
    /// `(east, north)`.
    fn square(east: f64, north: f64, size: f64) -> geo::Geometry {
        let p = |e, n| geo::Coord::from(at(e, n));
        geo::Polygon::new(
            geo::LineString::from(vec![
                p(east, north),
                p(east + size, north),
                p(east + size, north + size),
                p(east, north + size),
                p(east, north),
            ]),
            vec![],
        )
        .into()
    }

    fn osm_id(osm: &OsmFeatures, r: Option<LocalFeatureRef>) -> Option<u64> {
        r.map(|r| osm.index.feature_id(r))
    }

    #[test]
    fn test_find_mall() -> Result<()> {
        // https://github.com/brawer/osmdiffs/issues/1067
        let dir = tempfile::tempdir()?;
        let mall: &[(&str, &str)] = &[("shop", "mall"), ("name", "Lyssach Center")];
        let osm = build_osm(
            dir.path(),
            &[
                // A large mall, whose centroid is 400 m from the shop.
                (mall, square(-100.0, -100.0, 800.0)),
                // A clothes shop, which is no mall.
                (&[("shop", "clothes")], square(-10.0, -10.0, 20.0)),
                // A mall node 25 m away, and one 50 m away.
                (mall, geo::Point::from(at(1000.0, 25.0)).into()),
                (mall, geo::Point::from(at(2000.0, 50.0)).into()),
                // A mall polygon close by, but not around the shop.
                (mall, square(3005.0, 0.0, 50.0)),
            ],
        )?;
        let shop = |east| {
            place(
                &[("shop", "clothes"), ("brand:wikidata", "Q706421")],
                at(east, 0.0),
            )
        };
        let find = |east| -> Result<Option<u64>> {
            let atp = shop(east);
            let host = mall_host(&atp).expect("a mall host");
            Ok(osm_id(&osm, find_host(&atp, &host, &osm)?))
        };
        assert_eq!(find(0.0)?, Some(2));
        assert_eq!(find(1000.0)?, Some(22));
        assert_eq!(find(2000.0)?, None);
        assert_eq!(find(3000.0)?, None);
        Ok(())
    }

    #[test]
    fn test_find_department_store() -> Result<()> {
        // https://github.com/brawer/osmdiffs/issues/992
        let dir = tempfile::tempdir()?;
        let store: &[(&str, &str)] = &[("shop", "department_store"), ("name", "鶴屋百貨店")];
        let mall: &[(&str, &str)] = &[("shop", "mall"), ("name", "イオンモール")];
        let osm = build_osm(
            dir.path(),
            &[
                // A department store inside a mall, both around the shop.
                (mall, square(-200.0, -200.0, 400.0)),
                (store, square(-50.0, -50.0, 100.0)),
                // A department store close by, but not around the shop.
                (store, square(1005.0, 0.0, 50.0)),
                // A department store node 10 m away, such as a TK Maxx
                // inside a mall, and a mall around both.
                (store, geo::Point::from(at(2000.0, 10.0)).into()),
                (mall, square(1900.0, -100.0, 200.0)),
            ],
        )?;
        let find = |east, host: fn(&Place) -> Option<Host>| -> Result<Option<u64>> {
            let atp = place(&[("shop", "cosmetics"), ("name", "LUSH")], at(east, 0.0));
            let host = host(&atp).expect("a host");
            Ok(osm_id(&osm, find_host(&atp, &host, &osm)?))
        };
        assert_eq!(find(0.0, department_store_host)?, Some(12));
        assert_eq!(find(0.0, mall_host)?, Some(2));
        assert_eq!(find(1000.0, department_store_host)?, None);
        assert_eq!(find(2000.0, department_store_host)?, None);
        assert_eq!(find(2000.0, mall_host)?, Some(42));
        Ok(())
    }

    #[test]
    fn test_find_counter() -> Result<()> {
        // https://github.com/brawer/osmdiffs/issues/1074
        let dir = tempfile::tempdir()?;
        let fuel: &[(&str, &str)] = &[("amenity", "fuel"), ("name", "Exxon")];
        let shop: &[(&str, &str)] = &[("shop", "convenience"), ("name", "Poppy Market")];
        let osm = build_osm(
            dir.path(),
            &[
                // A fuel station whose centroid is 60 m from the counter.
                (fuel, square(-60.0, -60.0, 120.0)),
                // A convenience store 4 m east of the counter.
                (shop, square(1004.0, -10.0, 20.0)),
                // One 10 m east, and a node 3 m away.
                (shop, square(2010.0, -10.0, 20.0)),
                (shop, geo::Point::from(at(3000.0, 3.0)).into()),
                // A supermarket around the counter, which is no host.
                (&[("shop", "supermarket")], square(3990.0, -10.0, 20.0)),
                // A fuel station of the counter's own brand.
                (
                    &[("amenity", "fuel"), ("name", "Krispy Krunchy Chicken")],
                    square(4990.0, -10.0, 20.0),
                ),
            ],
        )?;
        let find = |east| -> Result<Option<u64>> {
            let atp = place(
                &[
                    ("amenity", "fast_food"),
                    ("name", "Krispy Krunchy Chicken"),
                    ("brand:wikidata", "Q65087447"),
                ],
                at(east, 0.0),
            );
            let host = counter_host(&atp).expect("a counter host");
            assert!(!host.counts_as_matched());
            Ok(osm_id(&osm, find_host(&atp, &host, &osm)?))
        };
        assert_eq!(find(0.0)?, Some(2));
        assert_eq!(find(1000.0)?, Some(12));
        assert_eq!(find(2000.0)?, None);
        assert_eq!(find(3000.0)?, Some(32));
        assert_eq!(find(4000.0)?, None);
        assert_eq!(find(5000.0)?, None);
        Ok(())
    }
}
