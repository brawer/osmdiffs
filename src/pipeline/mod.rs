use anyhow::{Context, Ok, Result};
use std::{
    io::Write,
    path::Path,
    time::{Instant, SystemTime},
};
use time::UtcDateTime;

/// Target chunk size, in bytes, for external sorts that spill to disk
/// across this pipeline (see the `ext_sort` crate) -- a single, named
/// knob to bump if a chunk size ever turns out wrong, instead of hunting
/// down ad hoc magic numbers scattered across call sites (see
/// https://github.com/brawer/osmdiffs/issues/657, resolved by
/// consolidating every call site onto this constant). A chunk is also a
/// unit of concurrently-open file descriptors: `ext_sort` keeps every
/// spilled chunk's file open at once during its final merge, so a
/// smaller chunk size means more, smaller chunks and more open files for
/// the same input -- raise this if that ever runs into an OS file
/// descriptor limit again, as happened during the pr665 Hetzner shakedown.
///
/// This budget is shared among however many external sorts run
/// *concurrently*, not handed out per sorter: several call sites run
/// more than one external sort at the same time (e.g. `prune.rs`'s
/// per-stage producer/writer pipelines, each running a few sorts on
/// sibling threads within one `thread::scope` -- though not every thread
/// in such a scope runs a sort; some just move data between channels).
/// Each such call site divides this constant by however many sorts run
/// alongside it, so their combined peak memory stays within one
/// `EXTERNAL_SORT_CHUNK_BYTES` rather than multiplying it. A call site
/// that's the only external sort in its scope uses the full value.
pub(crate) const EXTERNAL_SORT_CHUNK_BYTES: usize = 512 * 1024 * 1024;

mod atp;
mod brand_totals;
mod conflate;
mod conflated_tiles;
mod cpustats;
mod datapackage;
mod details;
mod diskstats;
mod download;
mod edits;
mod edits_by_key;
mod edits_context;
mod edits_tiles;
mod gc;
mod held_back;
mod id_presets;
mod importance;
mod inputs;
mod logging;
mod memstats;
mod no_edit;
mod npm;
mod nsi;
mod osm;
mod osm_views;
mod packaged;
mod previous_release;
mod provenance;
mod qrank;
mod spider_churn;
mod spider_creates;
mod spider_hours_contacts;
mod spider_stats;

// Only these re-exported at the pipeline level (rather than making all
// of `atp`/`osm` pub(crate)): `provenance` needs them to assemble this
// pipeline's provenance BOM, nothing else needs the rest of atp's/osm's
// API (import_atp, BlobReader, Node/Way/Relation, import_osm, ...).
// atp's own `read_cached_metadata` is re-exported under a different
// name here since osm already has one of its own.
// decode_feature_id/osm_type_str are for pipeline::conflate::writer,
// which decodes the same `Feature.id` encoding osm::assemble/prune
// produce -- see decode_feature_id's own doc comment.
pub(crate) use atp::{AtpMetadata, read_cached_metadata as read_cached_atp_metadata};
pub(crate) use osm::{
    OsmMetadata, PLANET_PBF_FILENAME, decode_feature_id, osm_type_str, read_cached_metadata,
};
mod tiles;
mod upload;
mod warning;
mod wikidata_ids;

pub fn run_pipeline(http_client: &reqwest::Client, workdir: &Path, raw_run_id: &str) -> Result<()> {
    // Fallback identifier for this invocation, used only for
    // `pipeline.log`'s upload key when no `--run_id` was given (a
    // local/dev run). Everything that must be reproducible is anchored to
    // the inputs instead (see `pipeline::provenance`).
    let pipeline_start_time = UtcDateTime::now();

    // `--run_id` is scheduler-supplied and could contain anything;
    // normalise it once, here, to a filesystem/URL-safe form and use
    // *that* everywhere -- the log object key, the `workdir/run_id`
    // sentinel, and the provenance BOM's workflow `uid` -- so the three
    // always agree. See [`run_id_slug`].
    let pipeline_run_id = run_id_slug(raw_run_id);
    let pipeline_run_id = pipeline_run_id.as_str();

    if !workdir.exists() {
        std::fs::create_dir(workdir)?;
    }
    // Created before the logger, which needs it to keep its stderr
    // copy of each record from colliding with the progress bars.
    let progress = indicatif::MultiProgress::new();
    logging::init(workdir, &progress)?;
    diskstats::watch(workdir);

    // Before any step runs: pin this run's identity to the workdir, so a
    // restart can't quietly resume a workdir that belongs to a different
    // run. Returns early (nothing to upload) on a mismatch.
    reconcile_run_id(workdir, pipeline_run_id)?;

    let result = run_pipeline_steps(http_client, workdir, pipeline_run_id, &progress);

    // Upload the log regardless of whether the run above succeeded --
    // a failed run's log is exactly the one you want archived for
    // debugging, not just a successful one's. `run_step` (below) has
    // already logged whichever step failed and why, so that's already
    // in the uploaded file; this just adds one more line making the
    // overall outcome obvious without having to find that line first.
    if let Err(e) = &result {
        log::error!("pipeline run failed: {e:#}");
    }
    if let Err(upload_err) =
        upload::upload_logs(workdir, pipeline_run_id, pipeline_start_time, &progress)
    {
        log::error!("failed to upload pipeline.log: {upload_err:#}");
    }

    result
}

/// A filesystem- and URL-safe rendering of `--run_id`, used verbatim as
/// this run's identity everywhere it's written down: `pipeline.log`'s
/// object key, the `workdir/run_id` sentinel, and the provenance BOM's
/// workflow `uid`.
///
/// Empty stays empty (a local run with no `--run_id`). Otherwise every
/// maximal run of characters outside `[A-Za-z0-9._-]` collapses to a
/// single `_`, and leading/trailing `_ . -` are trimmed. If any of that
/// changed the string (or it collapsed to nothing), an 8-hex-character
/// SHA-256 prefix of the *original* is appended -- so two distinct
/// `--run_id`s can never collide on the same key, while a value that was
/// already safe (a Kubernetes Job name, a UUID, a colon-free timestamp)
/// passes through untouched.
fn run_id_slug(raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let mut s = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
            s.push(ch);
        } else if !s.ends_with('_') {
            s.push('_');
        }
    }
    let trimmed = s.trim_matches(|c| matches!(c, '_' | '.' | '-'));
    if trimmed == raw {
        return trimmed.to_string();
    }
    let hash = &crate::utils::sha256_hex(raw.as_bytes())[..8];
    if trimmed.is_empty() {
        hash.to_string()
    } else {
        format!("{trimmed}-{hash}")
    }
}

/// Filename, in the workdir, of the run-ID sentinel [`reconcile_run_id`]
/// writes and checks.
const RUN_ID_FILENAME: &str = "run_id";

/// Reconciles `run_id` (already normalised by [`run_id_slug`]) with
/// `workdir/run_id`, so a restarted job can't quietly resume a workdir
/// that belongs to a different run.
///
/// - `run_id` empty (a local/interactive run): nothing to pin, and
///   re-running in place is expected -- do nothing.
/// - `workdir/run_id` absent: written (temp file, flushed, atomically
///   renamed), marking the workdir as this run's.
/// - present and equal: a restart of the same run -- proceed, reusing
///   whatever completed steps already left behind.
/// - present and different: refuse, rather than mix two runs'
///   intermediate files in one workdir.
///
/// Kubernetes ephemeral CSI volumes start empty, so a first start always
/// takes the "absent" branch and a same-volume restart takes "equal".
fn reconcile_run_id(workdir: &Path, run_id: &str) -> Result<()> {
    if run_id.is_empty() {
        return Ok(());
    }
    let path = workdir.join(RUN_ID_FILENAME);
    match std::fs::read_to_string(&path) {
        std::result::Result::Ok(existing) if existing == run_id => Ok(()),
        std::result::Result::Ok(existing) => anyhow::bail!(
            "workdir {} belongs to run {existing:?}, but --run_id is {run_id:?}; \
             use a fresh workdir",
            workdir.display()
        ),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let tmp = path.with_extension("tmp");
            let mut file = std::fs::File::create(&tmp)
                .with_context(|| format!("failed to create {}", tmp.display()))?;
            file.write_all(run_id.as_bytes())
                .with_context(|| format!("failed to write {}", tmp.display()))?;
            file.sync_all()
                .with_context(|| format!("failed to flush {}", tmp.display()))?;
            drop(file);
            std::fs::rename(&tmp, &path).with_context(|| {
                format!("failed to rename {} to {}", tmp.display(), path.display())
            })?;
            Ok(())
        }
        Err(e) => Err(e).with_context(|| format!("failed to read {}", path.display())),
    }
}

fn run_pipeline_steps(
    http_client: &reqwest::Client,
    workdir: &Path,
    pipeline_run_id: &str,
    progress: &indicatif::MultiProgress,
) -> Result<()> {
    crate::geometry::init_geospatial_stats()?;

    // Every external input first, in parallel, so a run that can't get
    // its inputs fails within minutes, before any processing; every
    // later step only reads local files. See `inputs`.
    let inputs = run_step("fetch_inputs", || {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?;
        let result = runtime.block_on(inputs::fetch_inputs(
            http_client,
            progress,
            workdir,
            &inputs::Sources::default(),
        ));
        // A fetch cancelled because another one failed might still have
        // blocking work (hashing) running; don't wait for it.
        runtime.shutdown_background();
        result
    })?;

    // The input-anchored release timestamp (see `provenance`): its
    // calendar date names every published `data/` object
    // (`<stem>-<YYYYMMDD>-<hash8>.<ext>`), and it becomes the manifest's
    // `version`. Depends only on the inputs' metadata.
    let anchor = provenance::anchor_timestamp(&inputs.atp.metadata, &inputs.osm.metadata);
    let date = anchor.date().to_string().replace('-', "");

    // `osm_features` is scoped to just these steps, not bound at
    // this function's top level: it's an `OsmFeatureIndex`, holding the
    // pipeline's largest mmap'd tables (coordinates, features, the
    // inverted index -- tens of GB on a full-planet run). Nothing after
    // `conflate()` needs it, so it should drop -- unmapping those tables
    // -- right here, instead of pinning that address space for the rest
    // of the pipeline's steps (tiles, spider statistics, uploads) for
    // no reason.
    let conflated = {
        let osm_features = run_step("import_osm", || {
            osm::import_osm(&inputs.osm, progress, workdir)
        })?;
        // After `import_osm`: positions that some spiders give in
        // Chinese coordinate systems are converted to WGS-84 by
        // comparing them with OSM; see `atp::datum`.
        let atp = run_step("import_atp", || {
            atp::import_atp(&inputs.atp, Some(&osm_features), progress, workdir)
        })?;
        let osmviews_ranks = run_step("compute_osmviews_ranks", || {
            osm_views::compute_osmviews_ranks(&atp, &inputs.osmviews.path, workdir)
        })?;
        // Only consumed by compute_qrank_quantiles, just below.
        let wikidata_ids = run_step("collect_wikidata_ids", || {
            wikidata_ids::collect_wikidata_ids(&atp, &osm_features, progress, workdir)
        })?;
        let qrank_quantiles = run_step("compute_qrank_quantiles", || {
            qrank::compute_qrank_quantiles(&inputs.qrank.path, &wikidata_ids, workdir)
        })?;
        let importance = conflate::ImportanceInputs {
            osmviews: &inputs.osmviews.path,
            osmviews_ranks: &osmviews_ranks,
            qrank_quantiles: &qrank_quantiles,
        };
        run_step("conflate", || {
            conflate::conflate(
                &atp,
                &osm_features,
                &importance,
                progress,
                workdir,
                pipeline_run_id,
            )
        })?
    };

    // Each published file's manifest entry, collected as it's uploaded;
    // `datapackage.json` is built from these and uploaded last.
    let mut published = Vec::new();
    published.push(run_step("upload_conflated", || {
        upload::upload_conflated(&conflated, &date, progress)
    })?);

    // `conflated.pmtiles` shows every ATP feature, matched or not (see
    // conflated_tiles's own doc comment), to visualize the matching step.
    //
    // It is built in two zoom-bounded passes, joined together, rather
    // than one -zg/auto-zoom build: an overview pass (one minimal
    // feature per row -- no tags -- up to DETAIL_MIN_ZOOM - 1) and a
    // detail pass (full-tag features, DETAIL_MIN_ZOOM..DETAIL_MAX_ZOOM;
    // matched rows up to three each, unmatched rows one). See
    // conflated_tiles::DETAIL_MAX_ZOOM's doc comment for why the detail
    // pass can't use tippecanoe's automatic zoom selection, and the
    // conflated_tiles module doc comment for why the overview carries
    // no tags. Both passes' input layers come from one
    // extract_conflated_layers scan, not two.
    let conflated_layers = run_step("extract_conflated_layers", || {
        conflated_tiles::extract_conflated_layers(&conflated, progress, workdir)
    })?;
    let conflated_overview = run_step("render_conflated_overview", || {
        tiles::render_tiles(
            &[
                conflated_layers.overview_matched.clone(),
                conflated_layers.overview_unmatched.clone(),
                conflated_layers.overview_deletion_candidates.clone(),
            ],
            progress,
            workdir,
            "conflated-overview.pmtiles",
            tiles::ZoomRange {
                min: 0,
                max: conflated_tiles::DETAIL_MIN_ZOOM - 1,
            },
            tiles::Thinning::DropDensest {
                importance_attr: Some("importance"),
            },
        )
    })?;
    let conflated_detail = run_step("render_conflated_detail", || {
        tiles::render_tiles(
            &[
                conflated_layers.detail_matched.clone(),
                conflated_layers.detail_unmatched.clone(),
                conflated_layers.detail_deletion_candidates.clone(),
            ],
            progress,
            workdir,
            "conflated-detail.pmtiles",
            tiles::ZoomRange {
                min: conflated_tiles::DETAIL_MIN_ZOOM,
                max: conflated_tiles::DETAIL_MAX_ZOOM,
            },
            tiles::Thinning::DropDensest {
                importance_attr: None,
            },
        )
    })?;
    // Per spider and grid cell, one point with counts, never dropped,
    // so that a map filtered to one spider shows where it is at zooms
    // where the overview is thinned out (#949).
    let conflated_spider_cells = run_step("render_conflated_spider_cells", || {
        tiles::render_tiles(
            std::slice::from_ref(&conflated_layers.spider_cells),
            progress,
            workdir,
            "conflated-spider-cells.pmtiles",
            tiles::ZoomRange {
                min: 0,
                max: conflated_tiles::SPIDER_CELLS_MAX_ZOOM,
            },
            tiles::Thinning::Never {
                zoom_attr: Some(conflated_tiles::SPIDER_CELL_ZOOM_ATTR),
                max_zoom: conflated_tiles::SPIDER_CELLS_MAX_ZOOM,
            },
        )
    })?;
    let conflated_tiles_out = run_step("join_conflated_tiles", || {
        tiles::join_tiles(
            &[conflated_overview, conflated_detail, conflated_spider_cells],
            workdir,
            "conflated.pmtiles",
        )
    })?;
    published.push(run_step("upload_conflated_tiles", || {
        upload::upload_conflated_tiles(&conflated_tiles_out, &date, progress)
    })?);

    // Named in the file's metadata, so that a page can show the change
    // from last week (#999).
    let previous_spider_stats = inputs
        .previous
        .as_ref()
        .and_then(|p| p.spider_stats_before(&anchor.date().to_string()));
    let spider_stats = run_step("compute_spider_stats", || {
        spider_stats::compute_spider_stats(&conflated, previous_spider_stats, progress, workdir)
    })?;
    // What changed since last week, for whoever reviews the run (#1020).
    run_step("summarize_spider_churn", || {
        spider_churn::summarize(&spider_stats, previous_spider_stats, workdir);
        Ok(())
    })?;
    // Opening hours and contacts that changed as in a broken spider
    // (#1042).
    run_step("review_spider_hours_contacts", || {
        spider_hours_contacts::review(&spider_stats, previous_spider_stats, workdir);
        Ok(())
    })?;
    // Proposed edits, leaving out spiders that look broken this week.
    // Without last week to compare with, no spider gets left out, so
    // say so where the weekly review looks (#1124).
    let unhealthy = spider_churn::unhealthy_spiders(&spider_stats, previous_spider_stats, workdir)
        .unwrap_or_else(|err| {
            log::warn!(
                error = format!("{err:#}").as_str();
                "make_edits: not checking spider health"
            );
            Default::default()
        });
    let edits = run_step("make_edits", || {
        if !unhealthy.is_empty() {
            log::info!(
                spiders = unhealthy.iter().cloned().collect::<Vec<_>>().join(",").as_str();
                "make_edits: leaving out unhealthy spiders"
            );
        }
        let bom = provenance::build_bom_for_edits_parquet(workdir, pipeline_run_id)
            .context("could not assemble provenance BOM for edits.parquet")?
            .to_string();
        edits::make_edits(
            &conflated,
            &spider_stats,
            &unhealthy,
            &bom,
            progress,
            workdir,
        )
    })?;
    published.push(run_step("upload_edits", || {
        upload::upload_edits(&edits, &date, progress)
    })?);

    // `details.zip` has, for every row of `conflated.parquet`, what the
    // map shows after a click, in blocks of neighbours that the app
    // fetches with one range request. Before the tiles and
    // `edits-by-key.zip`, whose points carry `detail_offset` and
    // `detail_length`, where their block is (#1322).
    // See `details` and docs/notes/2026-12-23-feature-details.md.
    let details = run_step("write_details", || {
        details::write_details(
            &conflated,
            &edits,
            &spider_stats,
            &unhealthy,
            anchor,
            progress,
            workdir,
        )
    })?;
    published.push(run_step("upload_details", || {
        upload::upload_details(&details.path, &date, progress)
    })?);

    // `edits.pmtiles` shows the suggested edits on a map, built like
    // `conflated.pmtiles`: an overview pass with few properties per
    // edit, and a detail pass with everything a mapper needs, joined
    // into one layer. See `edits_tiles` and
    // docs/notes/2026-11-28-edits-map.md.
    let edits_layers = run_step("extract_edits_layers", || {
        edits_tiles::extract_edits_layers(
            &edits,
            &details,
            &id_presets::path(workdir),
            progress,
            workdir,
        )
    })?;
    let edits_overview = run_step("render_edits_overview", || {
        tiles::render_tiles(
            std::slice::from_ref(&edits_layers.overview),
            progress,
            workdir,
            "edits-overview.pmtiles",
            tiles::ZoomRange {
                min: 0,
                max: conflated_tiles::DETAIL_MIN_ZOOM - 1,
            },
            tiles::Thinning::DropDensest {
                importance_attr: Some("importance"),
            },
        )
    })?;
    let edits_detail = run_step("render_edits_detail", || {
        tiles::render_tiles(
            std::slice::from_ref(&edits_layers.detail),
            progress,
            workdir,
            "edits-detail.pmtiles",
            tiles::ZoomRange {
                min: conflated_tiles::DETAIL_MIN_ZOOM,
                max: conflated_tiles::DETAIL_MAX_ZOOM,
            },
            tiles::Thinning::DropDensest {
                importance_attr: None,
            },
        )
    })?;
    // Per grid cell, one point with the number of edits of each class,
    // never dropped, so that the map can count the edits in view at
    // zooms where the overview is thinned out. See `edits_tiles`.
    let edit_count_cells = run_step("render_edit_count_cells", || {
        tiles::render_tiles(
            std::slice::from_ref(&edits_layers.cells),
            progress,
            workdir,
            "edit-count-cells.pmtiles",
            tiles::ZoomRange {
                min: 0,
                max: edits_tiles::EDIT_COUNT_CELLS_MAX_ZOOM,
            },
            tiles::Thinning::Never {
                zoom_attr: Some(edits_tiles::EDIT_COUNT_CELL_ZOOM_ATTR),
                max_zoom: edits_tiles::EDIT_COUNT_CELLS_MAX_ZOOM,
            },
        )
    })?;
    // The matches and unmatched AllThePlaces features that led to no
    // edit, and the deletion candidates, in a `context` layer of their own from
    // `edits_context::CONTEXT_MIN_ZOOM` on, built in passes of their own
    // so that they never crowd out edits. See `edits_context`.
    let context_layers = run_step("extract_edits_context", || {
        edits_context::extract_context_layers(
            &conflated,
            &edits,
            &details,
            &spider_stats,
            &unhealthy,
            &id_presets::path(workdir),
            progress,
            workdir,
        )
    })?;
    let context_overview = run_step("render_edits_context_overview", || {
        tiles::render_tiles(
            std::slice::from_ref(&context_layers.overview),
            progress,
            workdir,
            "edits-context-overview.pmtiles",
            tiles::ZoomRange {
                min: edits_context::CONTEXT_MIN_ZOOM,
                max: conflated_tiles::DETAIL_MIN_ZOOM - 1,
            },
            tiles::Thinning::DropDensest {
                importance_attr: None,
            },
        )
    })?;
    let context_detail = run_step("render_edits_context_detail", || {
        tiles::render_tiles(
            std::slice::from_ref(&context_layers.detail),
            progress,
            workdir,
            "edits-context-detail.pmtiles",
            tiles::ZoomRange {
                min: conflated_tiles::DETAIL_MIN_ZOOM,
                max: conflated_tiles::DETAIL_MAX_ZOOM,
            },
            tiles::Thinning::DropDensest {
                importance_attr: None,
            },
        )
    })?;
    let edits_tiles_out = run_step("join_edits_tiles", || {
        tiles::join_tiles(
            &[
                edits_overview,
                edits_detail,
                edit_count_cells,
                context_overview,
                context_detail,
            ],
            workdir,
            "edits.pmtiles",
        )
    })?;
    published.push(run_step("upload_edits_tiles", || {
        upload::upload_edits_tiles(&edits_tiles_out, &date, progress)
    })?);

    // `edits-by-key.zip` has every edit of one spider or Wikidata ID,
    // and a spider's context points, for the map's filtered mode, which
    // draws them all in the browser since the coarse zooms of
    // `edits.pmtiles` have only some of them (or, for a key too large
    // for that, fetches tiles of its own from the archive).
    // See `edits_by_key` and docs/notes/2026-11-28-edits-map.md.
    let edits_by_key = run_step("build_edits_by_key", || {
        edits_by_key::build_edits_by_key(
            &edits,
            &details,
            &context_layers.detail.path,
            &id_presets::path(workdir),
            &spider_stats,
            anchor,
            progress,
            workdir,
        )
    })?;
    published.push(run_step("upload_edits_by_key", || {
        upload::upload_edits_by_key(&edits_by_key, &date, progress)
    })?);

    // Published after the edits step, which adds its per-spider counts
    // of new places to the file it read.
    let published_spider_stats = run_step("add_spider_creates", || {
        spider_creates::publishable(
            &spider_stats,
            &spider_creates::sidecar_path(workdir),
            workdir,
        )
    })?;
    published.push(run_step("upload_spider_stats", || {
        upload::upload_spider_stats(&published_spider_stats, &date, progress)
    })?);
    // Brand IDs in the wrong country, twins, and jumps since last week.
    run_step("review_spider_creates", || {
        spider_creates::review(&published_spider_stats, previous_spider_stats, workdir);
        Ok(())
    })?;

    // Standalone provenance BOM for conflated.parquet (paired to it by
    // content hash), then the manifest -- both after every dated file is
    // up, so a partial run never advertises a file that isn't there.
    // `published[0]` is `upload_conflated`'s entry.
    let conflated_entry = published[0].clone();
    published.push(run_step("upload_conflated_bom", || {
        upload::upload_conflated_bom(workdir, pipeline_run_id, &conflated_entry, &date, progress)
    })?);
    // What the release being replaced compares its spiders with, so that
    // garbage collection keeps it as long as that release (#1164). Read
    // from the copy that `fetch_inputs` downloaded; if that failed, the
    // file is only kept for a shorter while.
    let replaced_predecessor = inputs
        .previous
        .as_ref()
        .and_then(|p| p.spider_stats.as_deref())
        .map(|name| workdir.join(name))
        .filter(|path| path.exists())
        .and_then(|path| {
            spider_stats::read_previous(&path)
                .inspect_err(|err| {
                    log::warn!(
                        file = path.display().to_string(),
                        error = format!("{err:#}");
                        "could not read which file the previous spider-stats.parquet names"
                    )
                })
                .ok()
                .flatten()
        });
    run_step("upload_datapackage", || {
        upload::upload_datapackage(
            workdir,
            anchor,
            &published,
            replaced_predecessor.as_deref(),
            progress,
        )
    })?;

    // Delete the files of older releases that nobody can still be
    // reading (#1164). The release is out by now, so a failure here is
    // logged (by `run_step`) but doesn't fail the run: the next run
    // tries again.
    let _ = run_step("collect_garbage", || {
        upload::collect_garbage(&published, previous_spider_stats)
    });

    Ok(())
}

/// Runs one pipeline step, logging a [`memstats`]
/// snapshot and the step's wall-clock run time -- to help diagnose
/// out-of-memory kills and resource misconfigurations, since each step
/// here (import, build tables, conflate, ...) tends to be where a
/// memory or time blowup would show up first. Logging happens whether
/// the step succeeds or fails, so a step that errors out (e.g. due to
/// an actual OOM) still gets its "end" snapshot, with an elapsed time,
/// on the way out.
///
/// Not just for the top-level steps `run_pipeline_steps` itself calls
/// this with (`import_atp`, `conflate`, ...): `pipeline::osm::import_osm`
/// also calls this directly (via plain Rust module-tree visibility --
/// this function isn't `pub`, but `osm` is a descendant module of
/// `pipeline`, so it can see it) for its own internal sub-steps
/// (`import_osm.open`, `.prune`, `.assemble`, `.index`), as does
/// `inputs::fetch_inputs` via [`run_step_async`] (`fetch_inputs.atp`,
/// `.osm`),
/// dotted-named to stay visually distinct from top-level steps in
/// `pipeline.log` while sharing the exact same logging shape -- one
/// mechanism, not two, and no separate parsing convention needed for
/// sub-step timings. Added after a real case (#711) where only having
/// `import_osm`'s own start/end pair wasn't enough resolution to tell
/// which of its internal phases actually needed the memory a tight
/// `--mem-limit` run ran short on.
///
/// A step that returns `Err` also gets its error logged here, at ERROR
/// level, with the full `anyhow` context chain -- this is the single
/// place that does so, rather than every fallible call site logging its
/// own error on top of returning it. Without this, an error would only
/// ever surface via `main()`'s default unwind on the way out of the
/// process, never in `pipeline.log` itself.
fn run_step<T>(name: &str, step: impl FnOnce() -> Result<T>) -> Result<T> {
    let guard = StepLog::start(name);
    let result = step();
    guard.finish(&result);
    result
}

/// [`run_step`] for an async step, e.g. one of several input fetches
/// running concurrently (see `inputs::fetch_inputs`), with the same
/// logging. A step whose future gets dropped before completing -- i.e.
/// cancelled, because a sibling step failed -- still gets its "end"
/// snapshot, plus a warning saying it was cancelled.
async fn run_step_async<T>(
    name: &str,
    step: impl std::future::Future<Output = Result<T>>,
) -> Result<T> {
    let guard = StepLog::start(name);
    let result = step.await;
    guard.finish(&result);
    result
}

/// The start/end logging shared by [`run_step`] and [`run_step_async`].
/// Dropped without [`StepLog::finish`] means the step was cancelled.
struct StepLog<'a> {
    name: &'a str,
    start: Instant,
    cpu_start: cpustats::Sample,
    finished: bool,
}

impl<'a> StepLog<'a> {
    fn start(name: &'a str) -> Self {
        log_snapshot(name, "start", None, None);
        StepLog {
            name,
            start: Instant::now(),
            cpu_start: cpustats::Sample::now(),
            finished: false,
        }
    }

    fn finish<T>(mut self, result: &Result<T>) {
        self.finished = true;
        let name = self.name;
        self.log_end();
        if let Err(e) = result {
            log::error!(step = name; "{name} failed: {e:#}");
        }
    }
}

impl StepLog<'_> {
    fn log_end(&self) {
        let elapsed_seconds = self.start.elapsed().as_secs_f64();
        let cpu = cpustats::Sample::now().usage_since(&self.cpu_start);
        log_snapshot(self.name, "end", Some(elapsed_seconds), Some(&cpu));
    }
}

impl Drop for StepLog<'_> {
    fn drop(&mut self) {
        if !self.finished {
            let name = self.name;
            self.log_end();
            log::warn!(step = name; "{name} cancelled");
        }
    }
}

/// Above this fraction of the cgroup memory limit, not counting page
/// cache the kernel can reclaim ([`memstats::MemStats::cgroup_unreclaimable_fraction`]),
/// [`log_snapshot`] logs a warning in addition to its usual info-level
/// snapshot -- an early signal ahead of an actual OOM-kill. 85% leaves a
/// little margin for noise while still catching a real problem before
/// it turns into a kill. The whole usage, page cache included, sits at
/// the limit for most of a healthy run, so it would warn all the time.
const CGROUP_WARN_THRESHOLD: f64 = 0.85;

/// Logs one [`memstats`] snapshot for a pipeline step, as
/// structured fields (see `logging`) rather than baked into the
/// message text, so a log consumer can query/aggregate on them directly
/// (e.g. `jq '.fields.elapsed_seconds'`) instead of parsing a string.
/// `elapsed_seconds` is `None` for the "start" record -- there's no
/// elapsed time to report yet -- and the step's wall-clock run time for
/// "end". Likewise `cpu`, what the step used in CPU time, CPU steal
/// and page faults ([`cpustats`]), which tells whether a step that took
/// longer did more work or ran on a slower machine.
fn log_snapshot(
    name: &str,
    phase: &str,
    elapsed_seconds: Option<f64>,
    cpu: Option<&cpustats::Usage>,
) {
    let stats = memstats::snapshot();
    let disk = diskstats::snapshot();
    let cpu = cpu.copied().unwrap_or_default();
    log::info!(
        step = name,
        phase = phase,
        elapsed_seconds = elapsed_seconds,
        cpu_user_seconds = cpu.cpu_user_seconds,
        cpu_system_seconds = cpu.cpu_system_seconds,
        children_cpu_seconds = cpu.children_cpu_seconds,
        cgroup_cpu_seconds = cpu.cgroup_cpu_seconds,
        cgroup_throttled_seconds = cpu.cgroup_throttled_seconds,
        host_steal_fraction = cpu.host_steal_fraction,
        host_iowait_fraction = cpu.host_iowait_fraction,
        host_busy_fraction = cpu.host_busy_fraction,
        major_page_faults = cpu.major_page_faults,
        rss_bytes = stats.rss_bytes,
        rss_peak_bytes = stats.rss_peak_bytes,
        rss_anon_bytes = stats.rss_anon_bytes,
        rss_file_bytes = stats.rss_file_bytes,
        rss_shmem_bytes = stats.rss_shmem_bytes,
        cgroup_current_bytes = stats.cgroup_current_bytes,
        cgroup_max_bytes = stats.cgroup_max_bytes,
        cgroup_peak_bytes = stats.cgroup_peak_bytes,
        cgroup_file_bytes = stats.cgroup_file_bytes,
        cgroup_shmem_bytes = stats.cgroup_shmem_bytes,
        children_rss_peak_bytes = stats.children_rss_peak_bytes,
        disk_used_bytes = disk.used_bytes,
        disk_used_peak_bytes = disk.used_peak_bytes,
        disk_total_bytes = disk.total_bytes;
        "{name}: {phase}"
    );
    if let Some(fraction) = stats.cgroup_unreclaimable_fraction()
        && fraction >= CGROUP_WARN_THRESHOLD
    {
        log::warn!(
            step = name,
            phase = phase,
            cgroup_unreclaimable_fraction = fraction,
            cgroup_usage_fraction = stats.cgroup_usage_fraction(),
            cgroup_current_bytes = stats.cgroup_current_bytes,
            cgroup_file_bytes = stats.cgroup_file_bytes,
            cgroup_shmem_bytes = stats.cgroup_shmem_bytes,
            cgroup_max_bytes = stats.cgroup_max_bytes;
            "{name}: {phase}: memory usage, not counting reclaimable page \
             cache, at {:.0}% of the cgroup limit -- at risk of being OOM-killed",
            fraction * 100.0,
        );
    }
}

/// Whether a memoized step can reuse its `outputs` as they are: they
/// all exist, and none is older than any of its `inputs`. A step that
/// reused its outputs whenever they merely existed would keep serving
/// results built from older inputs on a kept workdir, after an earlier
/// step was rebuilt from newer ones (brawer/osmdiffs#935).
pub(crate) fn is_current(outputs: &[&Path], inputs: &[&Path]) -> Result<bool> {
    if !outputs.iter().all(|path| path.exists()) {
        return Ok(false);
    }
    Ok(earliest_modified(outputs)? >= last_modified(inputs)?)
}

/// Returns the highest (most recent) last modification time among all paths.
/// If any path does not exist or cannot be accessed, an error is returned.
fn last_modified(paths: &[&Path]) -> Result<SystemTime> {
    if !paths.is_empty() {
        let mut last = modified(paths[0])?;
        for path in &paths[1..] {
            last = last.max(modified(path)?);
        }
        Ok(last)
    } else {
        anyhow::bail!("paths should not be empty")
    }
}

/// Returns the lowest (least recent) last modification time among all
/// paths. If any path does not exist or cannot be accessed, an error is
/// returned.
///
/// The output-side counterpart to [`last_modified`] (which takes the
/// *highest* of several *input* mtimes): a memoized stage with more than
/// one output file is only safe to reuse if *all* of them are at least
/// as fresh as the inputs -- one stale file among several would silently
/// reintroduce the gap tracked by
/// <https://github.com/brawer/osmdiffs/issues/704>.
pub(crate) fn earliest_modified(paths: &[&Path]) -> Result<SystemTime> {
    if !paths.is_empty() {
        let mut earliest = modified(paths[0])?;
        for path in &paths[1..] {
            earliest = earliest.min(modified(path)?);
        }
        Ok(earliest)
    } else {
        anyhow::bail!("paths should not be empty")
    }
}

fn modified(path: &Path) -> Result<SystemTime> {
    std::fs::metadata(path)
        .with_context(|| format!("Failed to get metadata for path: {:?}", path))?
        .modified()
        .with_context(|| format!("Failed to get modification time for path: {:?}", path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        ops::{Add, Sub},
        time::Duration,
    };
    use tempfile::NamedTempFile;

    #[test]
    fn test_is_current() -> Result<()> {
        let input = NamedTempFile::new()?;
        let out_a = NamedTempFile::new()?;
        let out_b = NamedTempFile::new()?;
        let t0 = SystemTime::now();
        input.as_file().set_modified(t0)?;
        out_a.as_file().set_modified(t0.add(Duration::new(1, 0)))?;
        out_b.as_file().set_modified(t0.add(Duration::new(2, 0)))?;
        let outputs = [out_a.path(), out_b.path()];
        assert!(is_current(&outputs, &[input.path()])?);

        // One output older than the input is enough to rebuild.
        out_a.as_file().set_modified(t0.sub(Duration::new(1, 0)))?;
        assert!(!is_current(&outputs, &[input.path()])?);

        // So is a missing output.
        let missing = Path::new("/no/such/file");
        assert!(!is_current(&[out_b.path(), missing], &[input.path()])?);
        Ok(())
    }

    #[test]
    fn test_last_modified() -> Result<()> {
        let f0 = NamedTempFile::new()?;
        let f2 = NamedTempFile::new()?;
        let f7 = NamedTempFile::new()?;

        let t0 = SystemTime::now();
        let t2 = t0.add(Duration::new(2, 0));
        let t7 = t0.add(Duration::new(7, 0));

        f0.as_file().set_modified(t0)?;
        f2.as_file().set_modified(t2)?;
        f7.as_file().set_modified(t7)?;

        assert!(last_modified(&[]).is_err());
        assert!(last_modified(&[Path::new("/no/such/file")]).is_err());

        assert_eq!(last_modified(&[f0.path()])?, t0);
        assert_eq!(last_modified(&[f0.path(), f2.path()])?, t2);
        assert_eq!(last_modified(&[f2.path(), f0.path()])?, t2);
        assert_eq!(last_modified(&[f0.path(), f2.path(), f7.path()])?, t7);
        assert_eq!(last_modified(&[f0.path(), f7.path(), f2.path()])?, t7);
        assert_eq!(last_modified(&[f7.path(), f2.path(), f0.path()])?, t7);

        Ok(())
    }

    #[test]
    fn test_earliest_modified() -> Result<()> {
        let f0 = NamedTempFile::new()?;
        let f2 = NamedTempFile::new()?;
        let f7 = NamedTempFile::new()?;

        let t0 = SystemTime::now();
        let t2 = t0.add(Duration::new(2, 0));
        let t7 = t0.add(Duration::new(7, 0));

        f0.as_file().set_modified(t0)?;
        f2.as_file().set_modified(t2)?;
        f7.as_file().set_modified(t7)?;

        assert!(earliest_modified(&[]).is_err());
        assert!(earliest_modified(&[Path::new("/no/such/file")]).is_err());

        assert_eq!(earliest_modified(&[f0.path()])?, t0);
        assert_eq!(earliest_modified(&[f0.path(), f2.path()])?, t0);
        assert_eq!(earliest_modified(&[f2.path(), f0.path()])?, t0);
        assert_eq!(earliest_modified(&[f0.path(), f2.path(), f7.path()])?, t0);
        assert_eq!(earliest_modified(&[f7.path(), f2.path(), f0.path()])?, t0);
        assert_eq!(earliest_modified(&[f7.path(), f0.path(), f2.path()])?, t0);

        Ok(())
    }

    #[test]
    fn test_run_step_returns_the_closures_value() -> Result<()> {
        let value = run_step("test-step", || Ok(42))?;
        assert_eq!(value, 42);
        Ok(())
    }

    #[test]
    fn test_run_step_propagates_the_closures_error() {
        let result: Result<()> = run_step("test-step", || anyhow::bail!("boom"));
        assert!(result.is_err());
    }

    #[test]
    fn test_reconcile_run_id() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let wd = dir.path();
        let sentinel = wd.join(RUN_ID_FILENAME);

        // Empty --run_id: a no-op, writes nothing.
        reconcile_run_id(wd, "")?;
        assert!(!sentinel.exists());

        // First run with an id: writes the sentinel.
        reconcile_run_id(wd, "job-abc.1")?;
        assert_eq!(std::fs::read_to_string(&sentinel)?, "job-abc.1");

        // Restart of the same run: fine, sentinel unchanged.
        reconcile_run_id(wd, "job-abc.1")?;
        assert_eq!(std::fs::read_to_string(&sentinel)?, "job-abc.1");

        // A different run against the same workdir: refused.
        let err = reconcile_run_id(wd, "job-xyz").unwrap_err().to_string();
        assert!(
            err.contains("job-abc.1") && err.contains("job-xyz"),
            "{err}"
        );
        Ok(())
    }

    #[test]
    fn test_run_id_slug() {
        // Empty stays empty (a local run).
        assert_eq!(run_id_slug(""), "");

        // Already-safe values pass straight through.
        for safe in ["osmdiffs-28912345", "2026-09-09-14-30-00", "a.b_c-1"] {
            assert_eq!(run_id_slug(safe), safe);
        }

        // Unsafe characters collapse to a single '_', and a hash of the
        // original is appended so distinct inputs can't collide.
        let a = run_id_slug("2026-09-09T14:30:00+00:00");
        assert!(a.starts_with("2026-09-09T14_30_00_00_00-"), "{a}");
        assert_eq!(run_id_slug("run/1"), run_id_slug("run/1")); // deterministic
        assert_ne!(run_id_slug("run/1"), run_id_slug("run:1")); // no collision
        assert!(run_id_slug("run/1").starts_with("run_1-"));

        // All-unsafe input still yields a usable, non-empty key.
        let h = run_id_slug("///");
        assert_eq!(h.len(), 8);
        assert!(h.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
