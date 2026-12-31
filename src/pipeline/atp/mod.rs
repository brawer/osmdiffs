use anyhow::{Context, Ok, Result};
use ext_sort::{ExternalSorter, ExternalSorterBuilder, buffer::mem::MemoryLimitedBufferBuilder};
use geo::algorithm::line_measures::Haversine;
use geo::{InteriorPoint, InterpolateLine, Point};
use geojson::GeoJson;
use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use memmap2::Mmap;
use piz::ZipArchive;
use rayon::prelude::*;
use std::fs::{File, rename};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use time::{
    OffsetDateTime, UtcDateTime,
    format_description::well_known::{Iso8601, Rfc3339},
};

use super::id_presets::{self, Presets};
use super::inputs::Input;
use crate::matchers::brand_domains::{self, BrandDomainsBuilder};
use crate::places::{ParquetWriter, Place};
use crate::tables::OsmFeatures;
use crate::{PROGRESS_BAR_STYLE, matchers::MatchMask};

pub(in crate::pipeline) mod breakdown;
pub(super) mod camera;
mod datum;
pub(super) mod fallback;
mod fetch;
pub(super) mod nondescript;
mod remote_zip;
pub(super) mod run_stats;
pub(super) mod spider_counts;

// Only these two re-exported crate-wide (rather than making all of
// `fetch` pub(crate)): provenance needs them to assemble this
// pipeline's provenance BOM.
pub(crate) use fetch::{AtpMetadata, read_cached_metadata};

// For `pipeline::inputs`, which fetches every pipeline input up front;
// nothing else outside `atp` needs the rest of fetch's API.
pub(super) use fetch::{ATP_RUN_HISTORY_URL, fetch_atp};

/// Filename, within `workdir`, of the AllThePlaces dump `fetch_atp`
/// downloads.
const ATP_ZIP_FILENAME: &str = "alltheplaces.zip";

/// Filename, within `workdir`, of the file `import_atp` builds from
/// [`ATP_ZIP_FILENAME`].
const ATP_PARQUET_FILENAME: &str = "alltheplaces.parquet";

/// Filename, within `workdir`, of the website domains that belong to one
/// brand, which `import_atp` writes on the side; see
/// [crate::matchers::brand_domains].
const BRAND_DOMAINS_FILENAME: &str = "alltheplaces.brand-domains.tsv";

/// Path of the website domains that belong to one brand, as written by
/// [import_atp].
pub(super) fn brand_domains_path(workdir: &Path) -> PathBuf {
    workdir.join(BRAND_DOMAINS_FILENAME)
}

/// Builds (or reuses) `alltheplaces.parquet` from the AllThePlaces
/// `input` that `pipeline::inputs::fetch_inputs` already made available
/// locally -- this step itself never touches the network. On the side,
/// it also writes `alltheplaces.nondescript-phones` and
/// `alltheplaces.nondescript-emails`, the phone numbers and email
/// addresses ATP lists for places far apart (see `nondescript`), and
/// `alltheplaces.brand-domains.tsv`, the website domains that belong to
/// one brand (see [crate::matchers::brand_domains]).
///
/// Positions in mainland China are converted to WGS-84 for spiders
/// that give them in GCJ-02 or BD-09, which `osm` tells apart; see
/// [datum]. With no `osm`, as in some tests, they are left as given.
/// With `osm`, it also counts, for each spider, how many features look
/// like Google Maps camera centres; see [camera].
///
/// An existing `alltheplaces.parquet` is reused unless the zip is there
/// and newer than it (i.e. was fetched again after the parquet file was
/// built), or `osm` is newer than it, since the conversion depends on
/// OSM. With the zip gone, there's nothing to compare against, and
/// `fetch_atp` deliberately didn't download it again: the parquet file
/// is reused as is. When the parquet file is reused but a nondescript
/// or brand domains file is missing or older than the zip, those files
/// alone are rebuilt from the parquet file, which doesn't need the zip.
pub fn import_atp(
    input: &Input<AtpMetadata>,
    osm: Option<&OsmFeatures>,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<PathBuf> {
    let out = workdir.join(ATP_PARQUET_FILENAME);
    let osm_is_newer = match osm {
        Some(osm) => out.exists() && super::modified(&out)? < osm.modified()?,
        None => false,
    };
    let fallbacks = read_fallbacks(workdir);
    if out.exists() && !osm_is_newer {
        // The fallback files are an input too, though only with the zip
        // to read the other spiders from.
        let zip_modified = std::fs::metadata(&input.path)
            .and_then(|m| m.modified())
            .ok()
            .map(|zip| {
                let manifest = std::fs::metadata(fallback::manifest_path(workdir))
                    .and_then(|m| m.modified())
                    .ok()
                    .filter(|_| !fallbacks.is_empty());
                manifest.map_or(zip, |m| m.max(zip))
            });
        let is_stale = |path: &Path| -> Result<bool> {
            Ok(match zip_modified {
                Some(zip_modified) => super::modified(path)? < zip_modified,
                None => false,
            })
        };
        if !is_stale(&out)? {
            let mut rebuild = false;
            for path in nondescript::paths(workdir) {
                rebuild |= !path.exists() || is_stale(&path)?;
            }
            if rebuild {
                nondescript::build_from_parquet(&out, workdir)?;
            }
            let brand_domains = brand_domains_path(workdir);
            if !brand_domains.exists() || is_stale(&brand_domains)? {
                build_brand_domains_from_parquet(&out, &brand_domains)?;
            }
            // The spider counts need the zip, since the features left
            // out aren't in the parquet file; without it, they stay
            // missing.
            let counts = spider_counts::path(workdir);
            // Counts from a version without dataset attributes count
            // as missing.
            let breakdown = breakdown::path(workdir);
            let counts_missing = !counts.exists()
                || is_stale(&counts)?
                || !spider_counts::is_current(&counts)?
                || !breakdown.exists()
                || is_stale(&breakdown)?;
            if !counts_missing || zip_modified.is_none() {
                if counts_missing {
                    log::warn!("import_atp: no spider counts, and no zip to count from");
                }
                return Ok(out);
            }
        }
    }

    let input_zip = &input.path;
    let atp_metadata = &input.metadata;
    let atp_start_time = atp_metadata
        .start_time
        .format(&Rfc3339)
        .expect("UtcDateTime should always format as RFC3339");
    let atp_end_time = atp_metadata
        .end_time
        .format(&Rfc3339)
        .expect("UtcDateTime should always format as RFC3339");
    log::info!(
        run_id = atp_metadata.run_id.as_str(),
        output_url = atp_metadata.output_url.as_str(),
        history_url = atp_metadata.history_url.as_str(),
        start_time = atp_start_time.as_str(),
        end_time = atp_end_time.as_str(),
        spiders = atp_metadata.spiders,
        total_lines = atp_metadata.total_lines,
        size_bytes = atp_metadata.size_bytes,
        sha256 = atp_metadata.sha256.as_deref();
        "fetched AllThePlaces dump"
    );

    // The classes of the breakdown come from iD's presets, which
    // `fetch_inputs` fetched; without them, as in some tests, every
    // feature is classless.
    let presets_path = id_presets::path(workdir);
    let presets = if presets_path.exists() {
        Some(Presets::open(&presets_path)?)
    } else {
        log::warn!("import_atp: no iD presets, so the breakdown has no classes");
        None
    };
    let presets = presets.as_ref();

    // To avoid deadlock, we must not use Rayon threads here.
    // https://dev.to/sgchris/scoped-threads-with-stdthreadscope-in-rust-163-48f9
    super::held_back::log();
    let (tx, rx) = sync_channel(50_000);
    let (ra, rb) = std::thread::scope(|s| {
        let r1 = s.spawn(|| process_places(rx, progress, workdir, &out));
        let r2 =
            s.spawn(|| process_zip(input_zip, &fallbacks, workdir, osm, presets, progress, tx));
        (r1.join().unwrap(), r2.join().unwrap())
    });
    ra?;
    let mut counts = rb?;
    spider_counts::write(&mut counts, &spider_counts::path(workdir))?;
    for c in &counts {
        if c.breakdown.total() != breakdown::Counts::of_spider(c) {
            anyhow::bail!("import_atp: breakdown of {} doesn't add up", c.spider);
        }
    }
    breakdown::write(&counts, &breakdown::path(workdir))?;
    let run_stats = run_stats::read(workdir)
        .unwrap_or_else(|err| {
            log::warn!(error = format!("{err:#}").as_str(); "import_atp: could not read run stats");
            None
        })
        .map(|mut stats| {
            // A spider from an older run is compared with what that
            // run's statistics say about it.
            for f in &fallbacks {
                stats.insert(f.spider.clone(), f.run_stats());
            }
            stats
        });
    let summary = spider_counts::summarize(&counts, run_stats.as_ref());
    spider_counts::log_summary(&summary, run_stats.is_some());

    Ok(out)
}

/// The spiders whose features `import_atp` takes from an older run
/// (see [fallback]), as far as their files are there.
fn read_fallbacks(workdir: &Path) -> Vec<fallback::Fallback> {
    let manifest = match fallback::read(workdir) {
        std::result::Result::Ok(manifest) => manifest.unwrap_or_default(),
        Err(err) => {
            log::warn!(
                error = format!("{err:#}").as_str();
                "import_atp: could not read the fallbacks, using the latest data"
            );
            return Vec::new();
        }
    };
    manifest
        .fallbacks
        .into_iter()
        .filter(|f| {
            let exists = f.path(workdir).exists();
            if !exists {
                log::warn!(
                    spider = f.spider.as_str();
                    "import_atp: file from older run is gone, using the latest data"
                );
            }
            exists
        })
        .collect()
}

/// The spider whose file is at `path` in the dump, such as `sdek` for
/// `output/sdek.geojson`, or `None` if it isn't a spider's file.
pub(super) fn spider_of_entry(path: &str) -> Option<&str> {
    path.rsplit('/').next()?.strip_suffix(".geojson")
}

/// The spiders with a file in the dump at `zip`.
pub(super) fn dump_spiders(zip: &Path) -> Result<std::collections::HashSet<String>> {
    let file = File::open(zip).with_context(|| format!("could not open file `{:?}`", zip))?;
    let mapping = unsafe { Mmap::map(&file).context("Couldn't mmap zip file")? };
    let archive = ZipArchive::with_prepended_data(&mapping)
        .context("Couldn't load archive")?
        .0;
    Ok(archive
        .entries()
        .iter()
        .filter_map(|e| spider_of_entry(e.path.as_str()))
        .map(String::from)
        .collect())
}

/// Builds the website domains that belong to one brand from an existing
/// `alltheplaces.parquet`, for a workdir where that file is reused but
/// the domains are missing or stale, such as one from before they
/// existed. `import_atp` otherwise builds them while writing the
/// parquet file, without this extra read.
fn build_brand_domains_from_parquet(parquet: &Path, out: &Path) -> Result<()> {
    let reader = crate::places::PlaceReader::open(parquet)?;
    let mut builder = BrandDomainsBuilder::default();
    for batch in reader.read_all()? {
        for place in batch? {
            builder.add(place.tags.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        }
    }
    write_brand_domains(builder, out)
}

fn write_brand_domains(builder: BrandDomainsBuilder, out: &Path) -> Result<()> {
    let domains = builder.build();
    brand_domains::write(&domains, out)?;
    log::info!(
        count = domains.len(),
        path = out.display().to_string();
        "import_atp: wrote brand domains"
    );
    Ok(())
}

fn process_places(
    places: Receiver<Place>,
    progress: &MultiProgress,
    workdir: &Path,
    out: &Path,
) -> Result<()> {
    let mut tmp = PathBuf::from(out);
    tmp.add_extension("tmp");
    let mut writer = ParquetWriter::try_new(/* batch size, in records */ 4 * 1024, &tmp)?;
    // process_places's only sibling thread (process_zip) doesn't run any
    // external sort of its own, so this gets the full chunk-size budget;
    // see crate::pipeline::EXTERNAL_SORT_CHUNK_BYTES.
    let sorter: ExternalSorter<Place, std::io::Error, MemoryLimitedBufferBuilder> =
        ExternalSorterBuilder::new()
            .with_tmp_dir(workdir)
            .with_buffer(MemoryLimitedBufferBuilder::new(
                crate::pipeline::EXTERNAL_SORT_CHUNK_BYTES as u64,
            ))
            .build()?;

    let num_features = AtomicU64::new(0);
    let sorted = sorter.sort(places.iter().map(|x| {
        num_features.fetch_add(1, Ordering::SeqCst);
        std::io::Result::Ok(x)
    }))?;
    let num_features = num_features.load(Ordering::SeqCst);

    let bar = progress.add(ProgressBar::new(num_features));
    bar.set_style(ProgressStyle::with_template(PROGRESS_BAR_STYLE)?);
    bar.set_prefix("atp.write     ");
    bar.set_message("features");

    // While writing the places, feed their phone numbers and email
    // addresses into a second external sort, for the nondescript values.
    // The first sort is merging by now and holds no chunk buffer of its
    // own, so this one gets the full budget too.
    let nondescript_sorter =
        nondescript::sorter(workdir, crate::pipeline::EXTERNAL_SORT_CHUNK_BYTES)?;
    let mut write_result: Result<()> = Ok(());
    let mut brand_domains = BrandDomainsBuilder::default();
    let sightings = sorted
        .map_while(|place| {
            let place = match place {
                std::result::Result::Ok(place) => place,
                Err(err) => {
                    write_result = Err(err.into());
                    return None;
                }
            };
            let sightings = nondescript::sightings(&place);
            brand_domains.add(place.tags.iter().map(|(k, v)| (k.as_str(), v.as_str())));
            if let Err(err) = writer.write(place) {
                write_result = Err(err);
                return None;
            }
            bar.inc(1);
            Some(sightings)
        })
        .flatten()
        .map(std::io::Result::Ok);
    // `sort_by` with a named comparison, not `sort`: the latter's return
    // type captures the input iterator's type, and with it the borrows
    // of `writer` and `write_result` that we need back right below.
    let sorted_sightings = nondescript_sorter.sort_by(sightings, nondescript::Sighting::cmp)?;
    write_result?;
    writer.close()?;
    rename(&tmp, out)?;
    bar.finish_with_message(format!("{} features", num_features));

    let found = nondescript::find_nondescript(sorted_sightings)?;
    nondescript::write(&found, workdir)?;
    write_brand_domains(brand_domains, &brand_domains_path(workdir))?;

    log::info!(
        path = out.display().to_string(),
        num_features = num_features,
        bytes_written = std::fs::metadata(out)?.len();
        "import_atp: finished writing alltheplaces.parquet"
    );
    Ok(())
}

/// Sends the features of the dump at `path` to `channel`, and returns
/// what happened to each spider's features. The spiders of `fallbacks`
/// are read from their files in `workdir` instead.
fn process_zip(
    path: &Path,
    fallbacks: &[fallback::Fallback],
    workdir: &Path,
    osm: Option<&OsmFeatures>,
    presets: Option<&Presets>,
    progress: &MultiProgress,
    channel: SyncSender<Place>,
) -> Result<Vec<spider_counts::SpiderCounts>> {
    let file = File::open(path).with_context(|| format!("could not open file `{:?}`", path))?;
    let mapping = unsafe { Mmap::map(&file).context("Couldn't mmap zip file")? };
    let archive = ZipArchive::with_prepended_data(&mapping)
        .context("Couldn't load archive")?
        .0;
    let bar = progress.add(ProgressBar::new(
        (archive.entries().len() + fallbacks.len()) as u64,
    ));
    bar.set_prefix("atp.read      ");
    bar.set_style(ProgressStyle::with_template(PROGRESS_BAR_STYLE)?);
    bar.set_message("feature collections");

    let replaced: std::collections::HashSet<&str> =
        fallbacks.iter().map(|f| f.spider.as_str()).collect();
    let counts = Mutex::new(Vec::with_capacity(archive.entries().len()));
    archive.entries().par_iter().try_for_each(|entry| {
        let path = entry.path.as_str();
        let is_replaced = spider_of_entry(path).is_some_and(|s| replaced.contains(s));
        if path.ends_with(".geojson") && !is_replaced {
            let reader = archive.read(entry)?;
            let c = process_geojson(reader, path, osm, presets, Some(channel.clone()))?;
            counts.lock().expect("counts lock").push(c);
        }
        bar.inc(1);
        Ok(())
    })?;
    fallbacks.par_iter().try_for_each(|f| {
        let path = f.path(workdir);
        let reader = File::open(&path).with_context(|| format!("could not open {path:?}"))?;
        let name = path.to_string_lossy();
        let c = process_geojson(reader, &name, osm, presets, Some(channel.clone()))
            .with_context(|| format!("could not read {name}"))?;
        counts.lock().expect("counts lock").push(c);
        bar.inc(1);
        Ok(())
    })?;
    bar.finish();
    Ok(counts.into_inner().expect("counts lock"))
}

/// Sends the features of one spider's file to `channel`, and returns
/// what happened to them, also broken down by country, class (from
/// `presets`) and Wikidata ID.
fn process_geojson<T: Read>(
    reader: T,
    path: &str,
    osm: Option<&OsmFeatures>,
    presets: Option<&Presets>,
    channel: Option<SyncSender<Place>>,
) -> Result<spider_counts::SpiderCounts> {
    let buffer = BufReader::new(reader);
    let mut lines = buffer.lines();
    // Until the file names its spider, the file name stands in.
    let stem = path.rsplit('/').next().unwrap_or(path);
    let mut counts = spider_counts::SpiderCounts {
        spider: stem.strip_suffix(".geojson").unwrap_or(stem).to_string(),
        ..Default::default()
    };
    let is_feature = |line: &str| !line.is_empty() && line != "]}";
    let mut classifier = breakdown::Classifier::new(presets);
    // Removes any trailing comma.
    fn trim(line: &str) -> &str {
        line.strip_suffix(',').unwrap_or(line)
    }

    let collection_time: Option<UtcDateTime>;
    if let Some(first_line) = lines.next() {
        let mut json = first_line?;
        json.push_str("]}");
        let parsed = json.parse::<geojson::FeatureCollection>()?;
        let attrs = parsed
            .foreign_members
            .as_ref()
            .and_then(|m| m.get("dataset_attributes"));
        if let Some(spider) = attrs
            .and_then(|a| a.get("@spider"))
            .and_then(|s| s.as_str())
        {
            counts.spider = spider.to_string();
        }
        if let Some(attrs) = attrs {
            counts.dataset_attributes = spider_counts::attribute_pairs(attrs);
        }
        if !is_usable_for_osm(&parsed) {
            // Ignore FeatureCollections that can't be conflated with OSM
            // according to the AllThePlaces metadata.
            for line in lines {
                let line = line?;
                if is_feature(&line) {
                    counts.features += 1;
                    counts.not_for_osm += 1;
                    let dims = breakdown::Dims::of_line(trim(&line), &mut classifier);
                    counts.breakdown.add(&dims, breakdown::Fate::NotForOsm);
                }
            }
            return Ok(counts);
        }
        if super::held_back::is_held_back(&counts.spider) {
            for line in lines {
                let line = line?;
                if is_feature(&line) {
                    counts.features += 1;
                    counts.held_back += 1;
                    let dims = breakdown::Dims::of_line(trim(&line), &mut classifier);
                    counts.breakdown.add(&dims, breakdown::Fate::HeldBack);
                }
            }
            return Ok(counts);
        }
        collection_time = parse_spider_collection_time(&parsed);
    } else {
        // If a spider has crashed, for example due to a network
        // problem or unexpected content on the website, we get an
        // empty file in alltheplaces.zip. We intentionally ignore
        // this; a crashing spider is not a reason to stop the entire
        // conflation pipeline.
        return Ok(counts);
    }

    let Some(collection_time) = collection_time else {
        anyhow::bail!("missing spider:collection_time in {}", path);
    };

    // This spider's features in mainland China, held back until the
    // spider is read, so that we can find their datum.
    let mut in_china = Vec::new();
    let mut camera = camera::Tally::default();
    for line in lines {
        let line = line?;

        // Handle end of FeatureCollection, last line in file.
        if !is_feature(&line) {
            continue;
        }
        counts.features += 1;

        // Remove any trailing commas.
        let trimmed = if line.ends_with(',') {
            &line[..line.len() - 1]
        } else {
            &line
        };

        // Handle individual features.
        let place = match make_place(trimmed, &counts.spider, collection_time) {
            std::result::Result::Ok(place) => place,
            Err(skip) => {
                let fate = match skip {
                    Skip::NoGeometry => {
                        counts.no_geometry += 1;
                        breakdown::Fate::NoGeometry
                    }
                    Skip::BadGeometry => {
                        counts.bad_geometry += 1;
                        breakdown::Fate::BadGeometry
                    }
                    Skip::NoKind => {
                        counts.no_kind += 1;
                        breakdown::Fate::NoKind
                    }
                    Skip::UnknownKind => {
                        counts.unknown_kind += 1;
                        breakdown::Fate::UnknownKind
                    }
                };
                let dims = breakdown::Dims::of_line(trimmed, &mut classifier);
                counts.breakdown.add(&dims, fate);
                continue;
            }
        };
        if osm.is_some() && datum::place_in_mainland_china(&place) {
            in_china.push(place);
            continue;
        }
        // Counted by its position as written, which for places in
        // mainland China is after the datum conversion below.
        let dims = breakdown::Dims::of_place(&place, &mut classifier);
        counts.breakdown.add(&dims, breakdown::Fate::Written);
        if let Some(osm) = osm {
            camera.add(camera::probe(&place, osm)?);
        }
        if let Some(ref channel) = channel {
            channel.send(place)?;
        };
    }

    counts.in_china = in_china.len() as u64;
    if let Some(osm) = osm
        && !in_china.is_empty()
    {
        let (datum, hits) = datum::detect(&in_china, osm)?;
        counts.datum = datum.as_str().to_string();
        log::info!(
            spider = in_china[0].spider.as_str(),
            features = in_china.len(),
            wgs84 = hits[0],
            gcj02 = hits[1],
            bd09 = hits[2],
            datum = datum.as_str();
            "import_atp: datum in mainland China"
        );
        if datum != datum::Datum::Wgs84 {
            in_china = in_china
                .into_iter()
                .map(|place| datum::convert(place, datum))
                .collect();
        }
    }
    if let Some(osm) = osm {
        // After the conversion, so that positions in mainland China
        // are probed in WGS-84 like all others.
        for place in &in_china {
            camera.add(camera::probe(place, osm)?);
        }
    }
    for place in &in_china {
        let dims = breakdown::Dims::of_place(place, &mut classifier);
        counts.breakdown.add(&dims, breakdown::Fate::Written);
    }
    camera.finish(&mut counts);
    if let Some(ref channel) = channel {
        for place in in_china {
            channel.send(place)?;
        }
    }
    if camera::is_google_camera_coords(&counts) {
        log::info!(
            spider = counts.spider.as_str(),
            exact = counts.exact_coords_hits,
            hits = counts.google_camera_coords_hits,
            control = counts.google_camera_coords_control,
            offset_deg = counts.google_camera_coords_offset;
            "import_atp: positions look like Google Maps camera centres"
        );
    }
    Ok(counts)
}

fn parse_spider_collection_time(fc: &geojson::FeatureCollection) -> Option<UtcDateTime> {
    if let Some(members) = &fc.foreign_members
        && let Some(attrs) = members.get("dataset_attributes")
        && let Some(s) = attrs.get("spider:collection_time")?.as_str()
    {
        // First, handle timestamps that have an explicit timezone indication.
        if let std::result::Result::Ok(parsed) = OffsetDateTime::parse(s, &Iso8601::PARSING) {
            return Some(parsed.to_utc());
        };

        // Second, handle timestamps without timeyone, by appendinga 'Z' suffix.
        // As of July 2026, AllThePlaces does not emit a timezone designator,
        // but we happen to know that these timestamps are in UTC time.
        let mut with_suffix = String::from(s);
        with_suffix.push('Z');
        if let std::result::Result::Ok(parsed) =
            OffsetDateTime::parse(&with_suffix, &Iso8601::PARSING)
        {
            return Some(parsed.to_utc());
        };
    };
    None
}

fn is_usable_for_osm(fc: &geojson::FeatureCollection) -> bool {
    let Some(members) = &fc.foreign_members else {
        return false;
    };
    let Some(attrs) = members.get("dataset_attributes") else {
        return false;
    };

    // If AllThePlaces explicitly marks a dataset as OK or Not-OK for OSM,
    // that takes precedence. This is used when a data source has explicitly
    // signed a waiver for OSM, or if negotiations were unsuccessful.
    let use_osm = attrs
        .get("use:openstreetmap")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    match use_osm {
        "yes" => return true,
        "no" => return false,
        _ => {}
    }

    // Otherwise, look at the license of the AllThePlaces dataset.
    // https://osmfoundation.org/wiki/Licence/Licence_Compatibility
    let license_wikidata = attrs
        .get("license:wikidata")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    match license_wikidata {
        "Q6938433" => return true,    // CC0
        "Q14947546" => return false,  // CC-BY-3.0
        "Q18199165" => return false,  // CC-BY-SA-4.0
        "Q20007257" => return false,  // CC-BY-4.0
        "Q21659044" => return true,   // Unlicense
        "Q26805818" => return true,   // Italian Open Data License 2.0
        "Q52555753" => return false,  // CC-BY-3.0-AU
        "Q80939351" => return true,   // etalab-2.0
        "Q99891702" => return true,   // OGL-UK-3.0
        "Q106835855" => return false, // NLOD-2.0
        "Q115716001" => return false, // opendata.swiss BY-ASK
        "Q133462062" => return true,  // opendata.swiss OPEN
        "Q133802534" => return false, // opendata.swiss BY
        // Public domain: a work of the US federal government, such as
        // the National Register of Historic Places, which shares
        // `ref:nrhp` with OSM.
        "Q60671452" => return true,
        _ => {}
    }

    // https://github.com/alltheplaces/alltheplaces/blob/master/docs/SPIDER_LINEAGE.md
    let lineage = attrs
        .get("spider:lineage")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    match lineage {
        "S_ATP_BRANDS" => true, // first-party data
        _ => false,
    }
}

/// Why [make_place] left a feature out; counted in [spider_counts::SpiderCounts].
#[derive(Clone, Copy, Debug, PartialEq)]
enum Skip {
    /// No geometry at all.
    NoGeometry,
    /// A geometry we can't use, or not a GeoJSON feature at all.
    BadGeometry,
    /// No tag that says what kind of place it is.
    NoKind,
    /// A kind that no matcher handles.
    UnknownKind,
}

/// Makes a [Place] from one GeoJSON feature of `spider_name`'s file. A
/// feature without `@spider` gets `spider_name`, the name its file gives.
fn make_place(
    geojson: &str,
    spider_name: &str,
    timestamp: time::UtcDateTime,
) -> std::result::Result<Place, Skip> {
    let parsed = geojson.parse::<GeoJson>().map_err(|_| Skip::BadGeometry)?;
    if matches!(&parsed, GeoJson::Feature(f) if f.geometry.is_none()) {
        return Err(Skip::NoGeometry);
    }
    // Borrows `parsed`, so it's still available for the by-value
    // destructure below.
    let shape = parse_geometry(&parsed).ok_or(Skip::BadGeometry)?;
    let coord = find_point(&shape).ok_or(Skip::BadGeometry)?.0;
    let GeoJson::Feature(feature) = parsed else {
        return Err(Skip::BadGeometry);
    };
    let properties = feature.properties.unwrap_or_default();

    let mut spider: Option<String> = None;
    let mut source_uri: Option<String> = None;

    // We strip three properties ("nsi_id", "@spider", "@source_uri") from tags,
    // so we do not need to reserve space for them. `@source_uri` goes to
    // `Place::source_uri` instead; other `@` properties are dropped.
    let num_tags = properties.len();
    let mut tags =
        Vec::<(String, String)>::with_capacity(if num_tags > 3 { num_tags - 3 } else { num_tags });
    let mut mask = MatchMask::default();
    let mut has_kind = false;
    // `@addr:street_address` and `@addr:full`, without their `@`.
    let mut address_lines = Vec::<(String, String)>::new();
    // Whether ATP filled `addr:street` and friends by libpostal.
    let mut parsed_by_atp = false;

    for (key, val) in properties {
        // All The Places inserts an "nsi_id" for any features
        // that are matches for the OSM Name Suggestion Index.
        // Since this is purely internal to debugging All The Places,
        // we strip off this property here.
        if key == "nsi_id" || key.is_empty() {
            continue;
        }

        let value = match val {
            serde_json::Value::String(v) => Some(v),
            serde_json::Value::Bool(v) => Some(v.to_string()),
            serde_json::Value::Number(v) => Some(v.to_string()),
            _ => None,
        };
        let Some(value) = value else {
            continue;
        };

        if key == "@spider" {
            spider = Some(value);
            continue;
        }
        if key == "@source_uri" {
            source_uri = Some(value).filter(|v| !v.is_empty());
            continue;
        }

        if value.is_empty() {
            continue;
        }
        if let Some(plain) = key
            .strip_prefix('@')
            .filter(|k| ADDRESS_LINE_KEYS.contains(k))
        {
            address_lines.push((plain.to_string(), value));
            continue;
        }
        if key == "@addr:parsed_by" {
            parsed_by_atp = true;
            continue;
        }
        if key.starts_with('@') {
            continue;
        }

        mask.add_tag(&key, &value);
        has_kind |= crate::matchers::is_kind_key(&key);
        tags.push((key, value));
    }
    // ATP is moving its unsplit address lines from `addr:street_address`
    // and `addr:full` to `@addr:street_address` and `@addr:full`, and
    // gives both during the move. We keep them under the old keys, and
    // the `@` form wins where both are given.
    for (key, value) in address_lines {
        tags.retain(|(k, _)| *k != key);
        tags.push((key, value));
    }
    // Since run `2026-12-19-13-33-01`, ATP fills `addr:street`,
    // `addr:housenumber` and `addr:unit` from `addr:street_address`
    // by libpostal, and marks this with `@addr:parsed_by`. libpostal's
    // split is often wrong, as `Via San Filippo Neri Snc 1` into
    // `Via San Filippo Neri Snc` and `1`, so we drop its fields and
    // split the line by our own rules, as before that run
    // ([brawer/osmdiffs#1290](https://github.com/brawer/osmdiffs/issues/1290)).
    // Without a line to split, we keep them.
    if parsed_by_atp
        && tags
            .iter()
            .any(|(k, _)| ADDRESS_LINE_KEYS.contains(&k.as_str()))
    {
        tags.retain(|(k, _)| !PARSED_ADDRESS_KEYS.contains(&k.as_str()));
    }
    let spider = spider.unwrap_or_else(|| spider_name.to_string());
    // ATMs we don't match yet, such as lottery booths and cryptocurrency
    // ATMs that don't sell bitcoin.
    if crate::matchers::host_service::is_skipped_atm(
        &spider,
        tags.iter().map(|(k, v)| (k.as_str(), v.as_str())),
    ) {
        mask = MatchMask::default();
    }
    if mask.is_empty() {
        return Err(if has_kind {
            Skip::UnknownKind
        } else {
            Skip::NoKind
        });
    }
    // With a non-empty mask, only coordinates out of range are left
    // for `Place::new` to reject.
    Place::new(
        &coord,
        spider,
        mask,
        tags,
        &shape,
        crate::utils::UtcTimestamp(timestamp),
    )
    .map(|place| Place {
        source_uri,
        ..place
    })
    .ok_or(Skip::BadGeometry)
}

/// The keys of ATP's unsplit address lines, which ATP is moving to
/// `@`-prefixed keys: `@addr:street_address` and `@addr:full`.
const ADDRESS_LINE_KEYS: [&str; 2] = ["addr:street_address", "addr:full"];

/// The keys that ATP fills by libpostal from `addr:street_address`
/// when it marks a feature with `@addr:parsed_by`.
const PARSED_ADDRESS_KEYS: [&str; 3] = ["addr:street", "addr:housenumber", "addr:unit"];

/// Parses a GeoJSON Feature's geometry, as given -- `None` if `geojson`
/// isn't a Feature, has no geometry, or has a geometry type `geo`
/// doesn't understand. This is `Place`'s actual shape (see
/// `Place::shape_wkb`'s doc comment) -- unlike `find_point` below, this
/// does not reduce a line/polygon down to a single point.
fn parse_geometry(geojson: &GeoJson) -> Option<geo::Geometry<f64>> {
    let GeoJson::Feature(f) = geojson else {
        return None;
    };
    let geometry = f.geometry.as_ref()?;
    TryInto::<geo::Geometry<f64>>::try_into(geometry).ok()
}

/// Finds a representative point for a geometry -- used only to compute
/// `Place::s2_cell_id`, the spatial-index sort/query key. Not the same
/// as `Place`'s actual stored shape (see `parse_geometry` above): a
/// line/polygon's real shape is preserved as-is, this is just where its
/// single point goes for spatial indexing purposes. A workaround, not a
/// design choice -- the `s2` crate this pipeline uses can't yet compute
/// real S2 coverage for a line/polygon, only a point, so
/// `pipeline::conflate` searches a radius around this point instead of
/// querying by actual coverage the way it does for OSM features (see
/// `tables::feature_index`'s module doc comment); see
/// [brawer/osmdiffs#700](https://github.com/brawer/osmdiffs/issues/700).
fn find_point(geom: &geo::Geometry<f64>) -> Option<Point> {
    match geom {
        geo::Geometry::LineString(line_string) => {
            Haversine.point_at_ratio_from_start(line_string, 0.5)
        }
        geo::Geometry::MultiLineString(mls) => {
            if !mls.0.is_empty() {
                Haversine.point_at_ratio_from_start(&mls.0[0], 0.5)
            } else {
                None
            }
        }
        _ => geom.interior_point(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use indicatif::ProgressDrawTarget;
    use std::collections::HashMap;
    use time::format_description::well_known::Rfc3339;

    // A point feature for testing.
    const PLAYGROUND: &str = r#"{
       "type": "Feature",
       "properties": {
           "leisure": "playground",
           "addr:street": "Hermann-G\u00f6tz-Strasse",
           "addr:city": "Winterthur",
           "operator": "Stadtgr\u00fcn Winterthur",
           "operator:wikidata": "Q56825906",
           "@spider": "winterthur_ch"
       },
       "geometry": {
           "type": "Point",
           "coordinates": [8.7339982, 47.5039168]
        }
    }"#;

    const BICYCLE_ROAD: &str = r#"{
       "type": "Feature",
       "properties": {
           "@spider": "bern_ch",
           "highway": "residential",
           "bicycle_road": "yes",
           "@source_uri": "https://map.bern.ch/ogd/poi_velo/poi_velo_json.zip"
       },
       "geometry": {
           "type": "LineString",
           "coordinates": [
               [7.458535, 46.940702],
               [7.458746, 46.941164],
               [7.458778, 46.941229],
               [7.459291, 46.942315],
               [7.459298, 46.942329],
               [7.459647, 46.943080],
               [7.460838, 46.943692]
           ]
       }
    }"#;

    fn find_point(geojson: &str) -> Option<Point> {
        let parsed = geojson.parse::<GeoJson>().unwrap();
        let shape = super::parse_geometry(&parsed)?;
        super::find_point(&shape)
    }

    #[test]
    fn test_find_point_for_point() {
        let pt = find_point(PLAYGROUND).unwrap();
        assert!((pt.x() - 8.7339982).abs() < 1e-7);
        assert!((pt.y() - 47.5039168).abs() < 1e-7);
    }

    #[test]
    fn test_find_point_for_line_string() {
        let pt = find_point(BICYCLE_ROAD).unwrap();
        assert!((pt.x() - 7.4593195).abs() < 1e-6);
        assert!((pt.y() - 46.9423753).abs() < 1e-6);
    }

    #[test]
    fn test_find_point_for_polygon() {
        let geojson = r#"{
           "type": "Feature",
           "geometry": {
               "type": "Polygon",
               "coordinates": [
                   [
                       [-80.190, 25.774],
                       [-66.118, 18.466],
                       [-64.757, 32.321]
                   ],
                   [
                       [-70.579, 28.745],
                       [-67.514, 29.570],
                       [-66.668, 27.339]
                   ]
               ]
           }
        }"#;
        let pt = find_point(geojson).unwrap();
        assert!((pt.x() - -72.4474).abs() < 1e-3);
        assert!((pt.y() - 25.3935).abs() < 1e-3);
    }

    fn tags(place: &Place) -> Vec<(&str, &str)> {
        place
            .tags
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect()
    }

    #[test]
    fn test_make_place() {
        let timestamp =
            UtcDateTime::parse("2026-07-01T13:14:14Z", &Iso8601::PARSING).expect("timestamp");
        let place = super::make_place(PLAYGROUND, "file_name", timestamp).expect("place");
        assert_eq!(place.spider, "winterthur_ch");
        assert_eq!(place.fetched.0, timestamp);
        assert_eq!(
            tags(&place),
            [
                ("addr:city", "Winterthur"),
                ("addr:street", "Hermann-Götz-Strasse"),
                ("leisure", "playground"),
                ("operator", "Stadtgrün Winterthur"),
                ("operator:wikidata", "Q56825906"),
            ]
        );
        assert_eq!(place.shape(), point_shape(8.7339982, 47.5039168));
        assert_eq!(place.source_uri, None);
    }

    #[test]
    fn test_make_place_keeps_source_uri() {
        let json = r#"{"type":"Feature","geometry":{"type":"Point","coordinates":[8.5,47.4]},
            "properties":{"@spider":"s","shop":"bakery","@source_uri":"https://example.ch/store/7"}}"#;
        let place = super::make_place(json, "s", UtcDateTime::now()).expect("place");
        assert_eq!(
            place.source_uri.as_deref(),
            Some("https://example.ch/store/7")
        );
        assert_eq!(tags(&place), [("shop", "bakery")]);
        let empty = json.replace("https://example.ch/store/7", "");
        let place = super::make_place(&empty, "s", UtcDateTime::now()).expect("place");
        assert_eq!(place.source_uri, None);
    }

    /// ATP is moving its address lines to `@addr:street_address` and
    /// `@addr:full`, giving both forms for a while; the `@` form wins.
    #[test]
    fn test_make_place_reads_at_address_lines() {
        let make = |properties: &str| {
            let json = format!(
                r#"{{"type":"Feature","geometry":{{"type":"Point","coordinates":[8.5,47.4]}},"properties":{properties}}}"#
            );
            let place = super::make_place(&json, "s", UtcDateTime::now()).expect("place");
            let mut tags = tags(&place)
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<Vec<_>>();
            tags.sort();
            tags
        };
        let t = |pairs: &[(&str, &str)]| {
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            make(r#"{"shop":"bakery","@addr:street_address":"Müllerstr. 10"}"#),
            t(&[("addr:street_address", "Müllerstr. 10"), ("shop", "bakery")])
        );
        assert_eq!(
            make(r#"{"shop":"bakery","@addr:full":"Bahnhofstr. 12a, 8001 Zürich"}"#),
            t(&[
                ("addr:full", "Bahnhofstr. 12a, 8001 Zürich"),
                ("shop", "bakery")
            ])
        );
        // Both forms, during ATP's move: the `@` form wins.
        assert_eq!(
            make(
                r#"{"shop":"bakery","addr:street_address":"Müllerstr. 1O","@addr:street_address":"Müllerstr. 10","addr:full":"Müllerstr. 10, Berlin","@addr:full":"Müllerstr. 10, 13353 Berlin"}"#
            ),
            t(&[
                ("addr:full", "Müllerstr. 10, 13353 Berlin"),
                ("addr:street_address", "Müllerstr. 10"),
                ("shop", "bakery"),
            ])
        );
        // An empty `@` form doesn't hide the plain one.
        assert_eq!(
            make(r#"{"shop":"bakery","addr:full":"Müllerstr. 10","@addr:full":""}"#),
            t(&[("addr:full", "Müllerstr. 10"), ("shop", "bakery")])
        );
        // Other `@` properties are still dropped.
        assert_eq!(
            make(r#"{"shop":"bakery","@addr:street":"Müllerstr."}"#),
            t(&[("shop", "bakery")])
        );
    }

    /// ATP's libpostal split, marked by `@addr:parsed_by`, is dropped
    /// so that we split the line ourselves (#1290).
    #[test]
    fn test_make_place_drops_parsed_address() {
        let make = |properties: &str| {
            let json = format!(
                r#"{{"type":"Feature","geometry":{{"type":"Point","coordinates":[12.5,41.9]}},"properties":{properties}}}"#
            );
            let place = super::make_place(&json, "s", UtcDateTime::now()).expect("place");
            let mut tags = tags(&place)
                .into_iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>();
            tags.sort();
            tags
        };
        assert_eq!(
            make(
                r#"{"amenity":"post_box","@addr:street_address":"Via San Filippo Neri Snc 1","addr:street":"Via San Filippo Neri Snc","addr:housenumber":"1","addr:unit":"1","addr:city":"Roma","@addr:parsed_by":"libpostal"}"#
            ),
            [
                "addr:city=Roma",
                "addr:street_address=Via San Filippo Neri Snc 1",
                "amenity=post_box",
            ]
        );
        // Without `@addr:parsed_by`, the source gave the fields itself.
        assert_eq!(
            make(
                r#"{"amenity":"post_box","addr:street_address":"Via Roma 1","addr:street":"Via Roma","addr:housenumber":"1"}"#
            ),
            [
                "addr:housenumber=1",
                "addr:street=Via Roma",
                "addr:street_address=Via Roma 1",
                "amenity=post_box",
            ]
        );
        // Without a line to split, libpostal's fields are all we have.
        assert_eq!(
            make(
                r#"{"amenity":"post_box","addr:street":"Via Roma","addr:housenumber":"1","@addr:parsed_by":"libpostal"}"#
            ),
            [
                "addr:housenumber=1",
                "addr:street=Via Roma",
                "amenity=post_box"
            ]
        );
    }

    #[test]
    fn test_make_place_for_road() {
        assert_eq!(
            super::make_place(BICYCLE_ROAD, "s", UtcDateTime::now()).err(),
            Some(Skip::UnknownKind)
        );
    }

    #[test]
    fn test_make_place_skips() {
        let make = |geometry: &str, properties: &str| {
            let json =
                format!(r#"{{"type":"Feature","geometry":{geometry},"properties":{properties}}}"#);
            super::make_place(&json, "file_name", UtcDateTime::now())
        };
        let point = r#"{"type":"Point","coordinates":[8.5,47.4]}"#;
        assert_eq!(
            make("null", r#"{"shop":"bakery"}"#).err(),
            Some(Skip::NoGeometry)
        );
        assert_eq!(
            super::make_place(
                r#"{"type":"Feature","properties":{"shop":"bakery"}}"#,
                "s",
                UtcDateTime::now()
            )
            .err(),
            Some(Skip::NoGeometry)
        );
        assert_eq!(
            make(
                r#"{"type":"Point","coordinates":[]}"#,
                r#"{"shop":"bakery"}"#
            )
            .err(),
            Some(Skip::BadGeometry)
        );
        assert_eq!(
            make(
                r#"{"type":"Point","coordinates":[8.5,95.0]}"#,
                r#"{"shop":"bakery"}"#
            )
            .err(),
            Some(Skip::BadGeometry)
        );
        assert_eq!(
            super::make_place("{not json", "s", UtcDateTime::now()).err(),
            Some(Skip::BadGeometry)
        );
        assert_eq!(
            make(point, r#"{"ref":"1","addr:city":"Leeds"}"#).err(),
            Some(Skip::NoKind)
        );
        assert_eq!(make(point, "null").err(), Some(Skip::NoKind));
        assert_eq!(
            make(point, r#"{"amenity":"payment_centre"}"#).err(),
            Some(Skip::UnknownKind)
        );
        // Without `@spider`, the file names the spider.
        let place = make(point, r#"{"shop":"bakery"}"#).expect("place");
        assert_eq!(place.spider, "file_name");
    }

    fn point_shape(x: f64, y: f64) -> geo::Geometry<f64> {
        geo::Geometry::from(Point::new(x, y))
    }

    /// Regression test for brawer/osmdiffs#690: `find_point`
    /// reduces a line/polygon down to a single point for
    /// `Place::s2_cell_id`, but `Place::shape()` must return the
    /// feature's real (non-point) geometry, not that reduced point.
    #[test]
    fn test_make_place_preserves_non_point_geometry() {
        const SHOP_LINESTRING: &str = r#"{
           "type": "Feature",
           "properties": {
               "shop": "bakery",
               "@spider": "test_spider"
           },
           "geometry": {
               "type": "LineString",
               "coordinates": [
                   [7.458535, 46.940702],
                   [7.460838, 46.943692]
               ]
           }
        }"#;
        let place = super::make_place(SHOP_LINESTRING, "s", UtcDateTime::now())
            .expect("place with shop tag");
        let geo::Geometry::LineString(line_string) = place.shape() else {
            panic!("expected a LineString shape, got {:?}", place.shape());
        };
        assert_eq!(
            line_string,
            geo::LineString::from(vec![(7.458535, 46.940702), (7.460838, 46.943692)])
        );
    }

    #[test]
    fn test_process_zip() -> Result<()> {
        let mut path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        path.push("tests/test_data/alltheplaces.zip");
        let progress = MultiProgress::with_draw_target(ProgressDrawTarget::hidden());
        let (tx, rx) = sync_channel(1000);
        let mut spiders = process_zip(&path, &[], Path::new("."), None, None, &progress, tx)?;
        let mut counts: HashMap<String, usize> = HashMap::new();
        for place in rx {
            *counts.entry(place.spider).or_insert(0) += 1;
        }
        assert_eq!(counts["misenso_ch"], 3);
        assert_eq!(counts["tchibo"], 1);
        assert_eq!(counts["winterthur_ch"], 4);

        spiders.sort_by(|a, b| a.spider.cmp(&b.spider));
        let got: Vec<(&str, u64, u64)> = spiders
            .iter()
            .map(|c| (c.spider.as_str(), c.features, c.written()))
            .collect();
        assert_eq!(
            got,
            vec![
                ("denner_ch", 1, 1),
                ("empty", 0, 0),
                ("mediamarkt", 1, 1),
                ("misenso_ch", 3, 3),
                ("tchibo", 1, 1),
                ("winterthur_ch", 4, 4),
            ]
        );
        Ok(())
    }

    #[test]
    fn test_process_zip_with_fallbacks() -> Result<()> {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/test_data/alltheplaces.zip");
        let workdir = tempfile::tempdir()?;
        let fallback = fallback::Fallback {
            spider: "empty".into(),
            breakage: fallback::Breakage::Dropped,
            latest_features: Some(0),
            run_id: "2025-12-25-00-00-00".into(),
            start_time: UtcDateTime::UNIX_EPOCH,
            output_url: "https://example.org/output.zip".into(),
            features: 25,
            errors: 0,
        };
        std::fs::create_dir_all(fallback.path(workdir.path()).parent().unwrap())?;
        std::fs::write(
            fallback.path(workdir.path()),
            fallback::tests::geojson("empty", 25),
        )?;
        let progress = MultiProgress::with_draw_target(ProgressDrawTarget::hidden());
        let (tx, rx) = sync_channel(1000);
        let spiders = process_zip(
            &path,
            &[fallback],
            workdir.path(),
            None,
            None,
            &progress,
            tx,
        )?;
        let from_fallback = rx.iter().filter(|p| p.spider == "empty").count();
        assert_eq!(from_fallback, 25);
        let empty: Vec<u64> = spiders
            .iter()
            .filter(|c| c.spider == "empty")
            .map(|c| c.features)
            .collect();
        assert_eq!(empty, [25]);
        assert_eq!(spiders.len(), 6);
        Ok(())
    }

    #[test]
    fn test_import_atp_rebuilds_missing_side_files() -> Result<()> {
        let testdata = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/test_data");
        let workdir = tempfile::tempdir()?;
        let zip = workdir.path().join(ATP_ZIP_FILENAME);
        std::fs::copy(testdata.join(ATP_ZIP_FILENAME), &zip)?;
        let input = Input {
            path: zip.clone(),
            metadata: read_cached_metadata(&testdata)?,
        };
        let progress = MultiProgress::with_draw_target(ProgressDrawTarget::hidden());
        let phones = nondescript::Signal::Phone.path(workdir.path());
        let emails = nondescript::Signal::Email.path(workdir.path());
        let domains = brand_domains_path(workdir.path());

        std::fs::copy(
            testdata.join("id-presets.json"),
            id_presets::path(workdir.path()),
        )?;

        let parquet = import_atp(&input, None, &progress, workdir.path())?;
        assert!(parquet.exists());
        let counts = spider_counts::path(workdir.path());
        assert_eq!(spider_counts::read(&counts)?.len(), 6);
        assert_breakdown_adds_up(workdir.path())?;

        // A workdir from before the breakdown existed: it is counted
        // again from the zip.
        let breakdown_path = breakdown::path(workdir.path());
        std::fs::remove_file(&breakdown_path)?;
        import_atp(&input, None, &progress, workdir.path())?;
        assert_breakdown_adds_up(workdir.path())?;

        // A workdir from before the spider counts existed, with the zip
        // still there: everything is built again, since the counts need
        // the zip.
        std::fs::remove_file(&counts)?;
        import_atp(&input, None, &progress, workdir.path())?;
        assert_eq!(spider_counts::read(&counts)?.len(), 6);

        assert!(phones.exists());
        assert!(emails.exists());
        let built = std::fs::read_to_string(&domains)?;
        assert_eq!(built, "misenso.ch\tQ116151325\t3\n");

        // A workdir from before the nondescript emails existed, whose zip
        // was deleted after the parquet file was built: they get rebuilt
        // from the parquet file, without the zip.
        std::fs::remove_file(&emails)?;
        std::fs::remove_file(&domains)?;
        std::fs::remove_file(&zip)?;
        let parquet_modified = super::super::modified(&parquet)?;
        assert_eq!(
            import_atp(&input, None, &progress, workdir.path())?,
            parquet
        );
        assert!(phones.exists());
        assert!(emails.exists());
        assert_eq!(std::fs::read_to_string(&domains)?, built);
        assert_eq!(super::super::modified(&parquet)?, parquet_modified);
        Ok(())
    }

    /// A tiny OSM index with a single feature, for tests that only care
    /// about its modification time.
    fn build_osm(dir: &Path) -> Result<OsmFeatures<'static>> {
        use crate::tables::{Feature, FeatureToIndex, OsmFeatureIndex, StringPool};
        let strings_path = dir.join("strings");
        let strings = ["amenity".to_string(), "cafe".to_string()];
        let pool = StringPool::create(strings.into_iter(), dir, &strings_path)?;
        let feature = FeatureToIndex {
            centroid_s2_cell_id: 1,
            feature: Some(Feature {
                id: 1,
                tags: vec![
                    pool.lookup("amenity").unwrap() as u32,
                    pool.lookup("cafe").unwrap() as u32,
                ],
                ..Default::default()
            }),
            match_mask: 1,
            coverage_s2_cell_id: vec![1],
        };
        let index_path = dir.join("osm-features.index");
        let index = OsmFeatureIndex::create(std::iter::once(feature), dir, &index_path)?;
        Ok(OsmFeatures {
            index,
            strings: pool,
        })
    }

    fn set_modified(path: &Path, time: std::time::SystemTime) -> Result<()> {
        File::options().write(true).open(path)?.set_modified(time)?;
        Ok(())
    }

    /// Regression test for brawer/osmdiffs#935: since the conversion of
    /// Chinese GCJ-02 and BD-09 positions depends on OSM, `import_atp`
    /// rebuilds `alltheplaces.parquet` (and its side files) when the OSM
    /// index is newer, even though the ATP zip hasn't changed; and with
    /// neither changed, it reuses the parquet file.
    #[test]
    fn test_import_atp_rebuilds_when_osm_is_newer() -> Result<()> {
        use std::time::Duration;
        let testdata = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/test_data");
        let workdir = tempfile::tempdir()?;
        let osm_dir = tempfile::tempdir()?;
        let zip = workdir.path().join(ATP_ZIP_FILENAME);
        std::fs::copy(testdata.join(ATP_ZIP_FILENAME), &zip)?;
        let input = Input {
            path: zip.clone(),
            metadata: read_cached_metadata(&testdata)?,
        };
        let progress = MultiProgress::with_draw_target(ProgressDrawTarget::hidden());
        let osm = build_osm(osm_dir.path())?;
        let osm_modified = osm.modified()?;

        let parquet = import_atp(&input, Some(&osm), &progress, workdir.path())?;
        let side_files: Vec<PathBuf> = nondescript::paths(workdir.path())
            .into_iter()
            .chain([
                brand_domains_path(workdir.path()),
                spider_counts::path(workdir.path()),
            ])
            .collect();

        // A kept workdir from an earlier run, before OSM was imported
        // again: the zip and everything built from it are older than
        // the OSM index.
        let zip_time = osm_modified - Duration::from_secs(7200);
        let built_time = osm_modified - Duration::from_secs(3600);
        set_modified(&zip, zip_time)?;
        for path in std::iter::once(&parquet).chain(&side_files) {
            set_modified(path, built_time)?;
        }

        assert_eq!(
            import_atp(&input, Some(&osm), &progress, workdir.path())?,
            parquet
        );
        let rebuilt = super::super::modified(&parquet)?;
        assert!(rebuilt >= osm_modified, "parquet file should be rebuilt");
        for path in &side_files {
            assert!(
                super::super::modified(path)? >= osm_modified,
                "{} should be rebuilt",
                path.display()
            );
        }

        // Neither OSM nor ATP changed since: the parquet file and its
        // side files are reused as they are.
        let side_modified: Vec<_> = side_files
            .iter()
            .map(|path| super::super::modified(path))
            .collect::<Result<_>>()?;
        assert_eq!(
            import_atp(&input, Some(&osm), &progress, workdir.path())?,
            parquet
        );
        assert_eq!(super::super::modified(&parquet)?, rebuilt);
        for (path, before) in side_files.iter().zip(side_modified) {
            assert_eq!(super::super::modified(path)?, before, "{}", path.display());
        }
        Ok(())
    }

    #[test]
    fn test_parse_spider_collection_time() {
        let parse = |key, value| {
            let dataset = make_dataset(&[(key, value)]);
            if let Some(t) = parse_spider_collection_time(&dataset) {
                t.format(&Rfc3339).ok()
            } else {
                None
            }
        };

        assert_eq!(parse("spider:collection_time", ""), None);
        assert_eq!(parse("spider:collection_time", "foo bar"), None);
        assert_eq!(parse("some:other:key", "2026-06-29T23:11:41Z"), None);

        // Z = UTC timezone
        assert_eq!(
            parse("spider:collection_time", "2026-06-29T23:11:41Z"),
            Some("2026-06-29T23:11:41Z".to_string())
        );
        assert_eq!(
            parse("spider:collection_time", "2026-06-29T11:20:01.579995Z"),
            Some("2026-06-29T11:20:01.579995Z".to_string())
        );

        // No timezone given, should assume UTC.
        assert_eq!(
            parse("spider:collection_time", "2026-06-29T23:11:41"),
            Some("2026-06-29T23:11:41Z".to_string())
        );
        assert_eq!(
            parse("spider:collection_time", "2026-06-29T11:20:01.579995"),
            Some("2026-06-29T11:20:01.579995Z".to_string())
        );
    }

    #[test]
    fn test_is_usable_for_osm() {
        assert!(is_usable_for_osm(&make_dataset(&[(
            "use:openstreetmap",
            "yes"
        )])));
        assert!(!is_usable_for_osm(&make_dataset(&[(
            "use:openstreetmap",
            "no"
        )])));
        assert!(is_usable_for_osm(&make_dataset(&[
            ("license", "Creative Commons Zero"),
            ("license:wikidata", "Q6938433"),
            ("spider:lineage", "S_ATP_AGGREGATORS"),
        ])));
        assert!(!is_usable_for_osm(&make_dataset(&[
            ("license", "Creative Commons Zero"),
            ("license:wikidata", "Q6938433"),
            ("use:openstreetmap", "no"),
        ])));
        assert!(is_usable_for_osm(&make_dataset(&[(
            "spider:lineage",
            "S_ATP_BRANDS"
        )])));
        assert!(!is_usable_for_osm(&make_dataset(&[
            ("license", "Creative Commons Attribution 4.0 International"),
            ("license:wikidata", "Q20007257"),
            ("spider:lineage", "S_ATP_BRANDS")
        ])));
        assert!(is_usable_for_osm(&make_dataset(&[
            ("license", "Etalab Open License 2.0"),
            ("license:wikidata", "Q80939351"),
            ("spider:lineage", "S_ATP_GOVERNMENT")
        ])));
        assert!(is_usable_for_osm(&make_dataset(&[
            ("license", "United States Government Work"),
            ("license:wikidata", "Q60671452"),
            ("spider:lineage", "S_ATP_GOVERNMENTS")
        ])));
        assert!(!is_usable_for_osm(&make_dataset(&[(
            "spider:lineage",
            "S_ATP_AGGREGATORS"
        )])));
    }

    /// Checks that for every spider, the breakdown in `workdir` sums
    /// to the spider counts, and that it has classes and countries.
    fn assert_breakdown_adds_up(workdir: &Path) -> Result<()> {
        let counts = spider_counts::read(&spider_counts::path(workdir))?;
        let breakdowns = breakdown::read(&breakdown::path(workdir))?;
        let mut features = 0;
        for c in &counts {
            let total = breakdowns
                .get(&c.spider)
                .map(|b| b.total())
                .unwrap_or_default();
            assert_eq!(total, breakdown::Counts::of_spider(c), "{}", c.spider);
            features += c.features;
        }
        assert!(features > 0);
        assert!(
            breakdowns
                .keys()
                .all(|s| counts.iter().any(|c| &c.spider == s))
        );
        let keys = || breakdowns.values().flat_map(|b| b.0.keys());
        assert!(keys().any(|k| k.country.is_some()));
        assert!(keys().any(|k| k.class != id_presets::Class::None));
        Ok(())
    }

    fn make_dataset(tags: &[(&str, &str)]) -> geojson::FeatureCollection {
        let dataset_attributes = tags
            .iter()
            .map(|(k, v)| (k.to_string(), serde_json::Value::String(v.to_string())))
            .collect::<serde_json::Map<_, _>>();
        let mut foreign_members = serde_json::Map::new();
        foreign_members.insert(
            "dataset_attributes".to_string(),
            serde_json::Value::Object(dataset_attributes),
        );
        geojson::FeatureCollection {
            bbox: None,
            features: vec![],
            foreign_members: Some(foreign_members),
        }
    }

    #[test]
    fn test_process_geojson_counts() -> Result<()> {
        use std::io::Cursor;
        let feature = r#"{"type":"Feature","geometry":{"type":"Point","coordinates":[8.5,47.4]},"properties":{"@spider":"s","shop":"bakery"}}"#;
        let no_geometry = r#"{"type":"Feature","geometry":null,"properties":{"@spider":"s"}}"#;
        let no_kind = r#"{"type":"Feature","geometry":{"type":"Point","coordinates":[8.5,47.4]},"properties":{"@spider":"s","ref":"7"}}"#;
        let atm = r#"{"type":"Feature","geometry":{"type":"Point","coordinates":[8.5,47.4]},"properties":{"@spider":"s","amenity":"payment_centre"}}"#;
        let file = |attrs: &str| {
            format!(
                "{{\"type\":\"FeatureCollection\",\"dataset_attributes\":{{\"@spider\":\"s\",\"spider:collection_time\":\"2026-11-01T00:00:00\",{attrs}}},\"features\":[\n{feature},\n{no_geometry},\n{no_kind},\n{atm},\n{feature}\n]}}\n"
            )
        };
        let (tx, rx) = sync_channel(10);
        let usable = file(r#""spider:lineage":"S_ATP_BRANDS""#);
        let c = process_geojson(
            Cursor::new(usable),
            "output/x.geojson",
            None,
            None,
            Some(tx),
        )?;
        assert_eq!(rx.iter().count(), 2);
        assert_eq!(
            (
                c.spider.as_str(),
                c.features,
                c.no_geometry,
                c.bad_geometry,
                c.no_kind,
                c.unknown_kind
            ),
            ("s", 5, 1, 0, 1, 1)
        );
        assert_eq!(c.written(), 2);
        assert_eq!(c.breakdown.total(), breakdown::Counts::of_spider(&c));

        let licensed = file(r#""license:wikidata":"Q20007257""#);
        let c = process_geojson(Cursor::new(licensed), "output/x.geojson", None, None, None)?;
        assert_eq!((c.features, c.not_for_osm, c.written()), (5, 5, 0));
        assert_eq!(c.breakdown.total(), breakdown::Counts::of_spider(&c));
        // Kept even for a spider whose features we leave out, since
        // the license says why.
        assert_eq!(
            c.dataset_attributes,
            vec![
                ("@spider".to_string(), "s".to_string()),
                ("license:wikidata".to_string(), "Q20007257".to_string()),
                (
                    "spider:collection_time".to_string(),
                    "2026-11-01T00:00:00".to_string()
                ),
            ]
        );

        let held_back =
            file(r#""spider:lineage":"S_ATP_BRANDS""#).replace("\"s\"", "\"chargepoint\"");
        let (tx, rx) = sync_channel(10);
        let c = process_geojson(
            Cursor::new(held_back),
            "output/x.geojson",
            None,
            None,
            Some(tx),
        )?;
        assert_eq!(rx.iter().count(), 0);
        assert_eq!(
            (c.spider.as_str(), c.features, c.held_back, c.written()),
            ("chargepoint", 5, 5, 0)
        );

        let c = process_geojson(Cursor::new(""), "output/crashed.geojson", None, None, None)?;
        assert_eq!((c.spider.as_str(), c.features), ("crashed", 0));
        assert!(c.dataset_attributes.is_empty());
        Ok(())
    }

    #[test]
    fn test_process_geojson_does_not_panic_on_garbage() {
        use std::io::Cursor;

        // Regression test: process_geojson() must return an error rather
        // than panic when handed input that isn't valid GeoJSON.
        assert!(process_geojson(Cursor::new(b"foo"), "test.json", None, None, None).is_err());
    }
}
