//! Deletes old files from the public bucket, without breaking the web
//! app for people who still have an older release open (#1164).
//!
//! Every run uploads a new set of dated files under `data/` and then
//! points `data/datapackage.json` at them. Nothing ever deleted the old
//! sets, so the bucket kept growing by a whole release every week.
//!
//! Deleting everything that the new manifest doesn't list would be wrong,
//! though. The web app (`brawer/osmdiffs-app`) reads the manifest once
//! when a tab opens, then keeps reading that release's files with range
//! requests for as long as the tab stays open. It rechecks the manifest
//! only about once a day, and when it finds a new release while someone
//! is in the middle of something, it shows a banner instead of reloading,
//! so the tab may keep using the old release for days. Its spider page
//! also compares each spider with the `spider-stats.parquet` that the
//! current file names as its predecessor.
//!
//! So the pipeline keeps a history of the releases it replaced in
//! [`HISTORY_KEY`], adding the release it is about to replace just
//! before the new manifest goes up (see [`record_superseded`]). After
//! the new manifest is published, [`collect_garbage`] keeps
//!
//! - every file that the live manifest lists, and the
//!   `spider-stats.parquet` that this run's file names as its
//!   predecessor;
//! - every file of the release that was replaced last, however long ago
//!   that was, so that a tab opened just before a release keeps working;
//! - every file of any release that was still live within the last
//!   [`RETENTION`], so that a test run or a quick re-run doesn't push the
//!   release that people actually have open out of the history;
//! - for each kept release, the `spider-stats.parquet` of the release
//!   before it, which that release's spider page compares with;
//! - and anything uploaded within the last [`MIN_AGE`], which may belong
//!   to a run that is still uploading and hasn't published its manifest.
//!
//! It deletes the files of the releases that drop out of the history,
//! and, if the bucket can be listed, anything else directly under
//! `data/` that nothing keeps, such as the files of failed or abandoned
//! runs. Deletes go one object at a time, since Bunny's S3 API has no
//! batch delete. Listing is best effort: Bunny documents no
//! `encoding-type=url` for ListObjectsV2, which our S3 client insists on,
//! so if listing fails, only the files that the history names are
//! deleted. A failed run never gets here: this runs only after the
//! manifest is up.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use time::format_description::well_known::Rfc3339;
use time::{Duration, UtcDateTime};

/// The manifest, the one object at a stable key.
pub(crate) const MANIFEST_KEY: &str = "data/datapackage.json";

/// Where the dated files live.
const DATA_PREFIX: &str = "data/";

/// The history of replaced releases. Outside `data/`, so that nothing
/// that reads `data/` mistakes it for part of a release.
pub(crate) const HISTORY_KEY: &str = "gc/superseded.json";

/// How long a replaced release is kept after it was replaced. A week
/// covers the app's daily recheck many times over, and with weekly
/// releases it means that the release before the current one is kept
/// until the next one comes out.
pub(crate) const RETENTION: Duration = Duration::days(7);

/// Files uploaded within this long are never deleted, whatever lists
/// them. A full run takes about six hours, so a run that is still
/// uploading its files (and hasn't published its manifest yet) is safe.
pub(crate) const MIN_AGE: Duration = Duration::days(2);

/// Basename prefix of `spider-stats.parquet`, whose predecessor a release
/// still needs.
const SPIDER_STATS_PREFIX: &str = "spider-stats-";

/// A file that a manifest lists.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct File {
    /// Bare basename, relative to `data/`.
    pub path: String,
    /// Its size, as the manifest gave it; 0 if it gave none.
    #[serde(default)]
    pub bytes: u64,
}

/// A release that a newer manifest replaced.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Record {
    /// The replaced manifest's `version`.
    pub version: String,
    /// When it was replaced, in RFC 3339.
    pub superseded: String,
    /// The files it listed.
    pub files: Vec<File>,
}

/// What [`HISTORY_KEY`] holds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct History {
    /// Newest first.
    pub releases: Vec<Record>,
}

/// One object in the bucket, as a listing returns it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Object {
    pub key: String,
    pub bytes: u64,
    /// `None` if the listing gave no time, or one we couldn't read.
    pub last_modified: Option<UtcDateTime>,
}

/// What [`plan`] decided.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Plan {
    /// Files under `data/` to delete, by basename, with their sizes.
    pub delete: Vec<File>,
    /// The history to write back: the releases that are still kept, and
    /// the one before the oldest of them, whose spider-stats it needs.
    pub history: History,
    /// Basenames that are kept because a release still needs them.
    pub keep: BTreeSet<String>,
}

/// The files that a manifest lists, or an error if it makes no sense.
pub(crate) fn manifest_files(manifest: &serde_json::Value) -> Result<Vec<File>> {
    let resources = manifest["resources"]
        .as_array()
        .context("manifest has no resources")?;
    resources
        .iter()
        .map(|r| {
            let path = r["path"]
                .as_str()
                .filter(|p| !p.is_empty() && !p.contains('/'))
                .context("manifest resource has no bare path")?;
            Ok(File {
                path: path.to_string(),
                bytes: r["bytes"].as_u64().unwrap_or(0),
            })
        })
        .collect()
}

fn paths(files: &[File]) -> Vec<&str> {
    files.iter().map(|f| f.path.as_str()).collect()
}

/// Decides what to delete. `live` is what the live manifest lists,
/// `predecessor` the `spider-stats.parquet` that its own file names,
/// `history` the releases it replaced, and `listed` everything under
/// `data/`, if the bucket could be listed.
pub(crate) fn plan(
    live: &[File],
    predecessor: Option<&str>,
    history: &History,
    listed: Option<&[Object]>,
    now: UtcDateTime,
) -> Plan {
    let mut keep: BTreeSet<String> = live.iter().map(|f| f.path.clone()).collect();
    keep.extend(predecessor.map(str::to_string));

    // Newest first. A record whose time we can't read is always kept:
    // better to keep a release too long than to break one that people
    // have open.
    let (mut sorted, unreadable): (Vec<_>, Vec<_>) = history
        .releases
        .iter()
        .map(|r| (r, UtcDateTime::parse(&r.superseded, &Rfc3339).ok()))
        .partition(|(_, t)| t.is_some());
    sorted.sort_by_key(|a| std::cmp::Reverse(a.1));
    for (record, _) in &unreadable {
        keep.extend(record.files.iter().map(|f| f.path.clone()));
    }

    // The newest replaced release is kept however old, and so is any
    // other that was live within the retention period.
    let kept = sorted
        .iter()
        .enumerate()
        .take_while(|(i, (_, t))| *i == 0 || t.is_some_and(|t| t >= now - RETENTION))
        .count();
    for (record, _) in &sorted[..kept] {
        keep.extend(record.files.iter().map(|f| f.path.clone()));
    }
    // The spider page of each kept release compares with the
    // spider-stats.parquet of the release before it.
    if let Some((older, _)) = sorted.get(kept) {
        keep.extend(
            older
                .files
                .iter()
                .filter(|f| f.path.starts_with(SPIDER_STATS_PREFIX))
                .map(|f| f.path.clone()),
        );
    }
    // Of the release before the oldest kept one, the history only needs
    // to remember the spider-stats.parquet, which is all that is left.
    let mut releases: Vec<Record> = sorted[..kept].iter().map(|(r, _)| (*r).clone()).collect();
    releases.extend(unreadable.iter().map(|(r, _)| (*r).clone()));
    if let Some((older, _)) = sorted.get(kept) {
        let mut older = (*older).clone();
        older
            .files
            .retain(|f| f.path.starts_with(SPIDER_STATS_PREFIX));
        releases.push(older);
    }
    let history = History { releases };

    // What to delete: the files of the releases that dropped out of the
    // history, and whatever else the listing found directly under data/,
    // except for the manifest, anything a release needs, and anything too
    // new to tell.
    let listed_at: Option<BTreeMap<&str, &Object>> = listed.map(|objects| {
        objects
            .iter()
            .filter_map(|o| Some((o.key.strip_prefix(DATA_PREFIX)?, o)))
            .collect()
    });
    let mut delete: BTreeMap<String, u64> = BTreeMap::new();
    for (record, _) in sorted.iter().skip(kept) {
        for f in &record.files {
            delete.insert(f.path.clone(), f.bytes);
        }
    }
    if let Some(listed_at) = &listed_at {
        for (name, o) in listed_at {
            delete.insert(name.to_string(), o.bytes);
        }
    }
    let delete = delete
        .into_iter()
        .filter(|(name, _)| {
            format!("{DATA_PREFIX}{name}") != MANIFEST_KEY
                && !name.is_empty()
                && !name.contains('/')
                && !keep.contains(name)
                // Too new to tell? Only a listing knows; the history only
                // names files of releases that were replaced long ago.
                && listed_at.as_ref().is_none_or(|l| match l.get(name.as_str()) {
                    Some(o) => o.last_modified.is_some_and(|t| t < now - MIN_AGE),
                    None => true,
                })
        })
        .map(|(path, bytes)| File { path, bytes })
        .collect();
    Plan {
        delete,
        history,
        keep,
    }
}

/// GETs `key`, or `None` if there is no such object.
pub(crate) fn get_object(
    client: &s3::BlockingClient,
    bucket: &str,
    key: &str,
) -> Result<Option<Vec<u8>>> {
    match client.objects().get(bucket, key).send() {
        Ok(out) => {
            let mut body = Vec::new();
            let mut reader = out.body;
            reader
                .read_to_end(&mut body)
                .with_context(|| format!("could not read s3://{bucket}/{key}"))?;
            Ok(Some(body))
        }
        Err(err) if err.status().is_some_and(|s| s.as_u16() == 404) => Ok(None),
        Err(err) => Err(err).with_context(|| format!("could not GET s3://{bucket}/{key}")),
    }
}

/// The manifest in the bucket, or `None` if there is none yet.
fn fetch_manifest(client: &s3::BlockingClient, bucket: &str) -> Result<Option<serde_json::Value>> {
    let Some(body) = get_object(client, bucket, MANIFEST_KEY)? else {
        return Ok(None);
    };
    Ok(Some(
        serde_json::from_slice(&body).context("could not parse the live manifest")?,
    ))
}

/// The history in the bucket; empty if there is none yet, an error if
/// it can't be read (better to stop than to forget which releases
/// people may still have open).
fn fetch_history(client: &s3::BlockingClient, bucket: &str) -> Result<History> {
    let Some(body) = get_object(client, bucket, HISTORY_KEY)? else {
        return Ok(History::default());
    };
    serde_json::from_slice(&body)
        .with_context(|| format!("could not parse s3://{bucket}/{HISTORY_KEY}"))
}

fn put_history(client: &s3::BlockingClient, bucket: &str, history: &History) -> Result<()> {
    client
        .objects()
        .put(bucket, HISTORY_KEY)
        .content_type("application/json")?
        .body_bytes(serde_json::to_vec_pretty(history)?)
        .send()
        .with_context(|| format!("could not PUT s3://{bucket}/{HISTORY_KEY}"))?;
    Ok(())
}

/// Called just before `data/datapackage.json` is replaced by one that
/// lists `new_files`: adds the release it replaces to the history, so
/// that [`collect_garbage`] keeps that release for a while. Fails if it
/// can't tell what it replaces, or can't record it, since a release
/// that people may have open must not drop out of the history.
///
/// `replaced_predecessor` is the `spider-stats.parquet` that the replaced
/// release's own file names, if known; it is kept with that release,
/// since its spider page compares with it.
pub(crate) fn record_superseded(
    client: &s3::BlockingClient,
    bucket: &str,
    new_files: &[String],
    replaced_predecessor: Option<&str>,
    now: UtcDateTime,
) -> Result<()> {
    let Some(manifest) = fetch_manifest(client, bucket)? else {
        log::info!("gc: no manifest to replace yet, nothing to record");
        return Ok(());
    };
    let mut files =
        manifest_files(&manifest).context("could not read the manifest being replaced")?;
    // A retry of this run, after the manifest went up: nothing replaced.
    if paths(&files) == new_files {
        return Ok(());
    }
    if let Some(p) = replaced_predecessor
        && !files.iter().any(|f| f.path == p)
    {
        files.push(File {
            path: p.to_string(),
            bytes: 0,
        });
    }
    let mut history = fetch_history(client, bucket)?;
    let version = manifest["version"]
        .as_str()
        .unwrap_or("unknown")
        .to_string();
    history.releases.insert(
        0,
        Record {
            version: version.clone(),
            superseded: now.format(&Rfc3339)?,
            files,
        },
    );
    put_history(client, bucket, &history)?;
    log::info!(
        version = version.as_str();
        "gc: recorded the release being replaced"
    );
    Ok(())
}

/// Lists every object under `prefix`.
pub(crate) fn list(client: &s3::BlockingClient, bucket: &str, prefix: &str) -> Result<Vec<Object>> {
    let mut objects = Vec::new();
    for page in client.objects().list_v2(bucket).prefix(prefix).pager() {
        let page = page.with_context(|| format!("could not list s3://{bucket}/{prefix}"))?;
        objects.extend(page.contents.into_iter().map(|o| {
            Object {
                last_modified: o
                    .last_modified
                    .as_deref()
                    .and_then(|t| UtcDateTime::parse(t, &Rfc3339).ok()),
                key: o.key,
                bytes: o.size,
            }
        }));
    }
    Ok(objects)
}

/// Deletes what no release needs any more, after this run's manifest,
/// listing `published`, went live. `predecessor` is the
/// `spider-stats.parquet` that this run's file names. Does nothing if
/// the live manifest is not this run's, since then another run is
/// publishing at the same time.
pub(crate) fn collect_garbage(
    client: &s3::BlockingClient,
    bucket: &str,
    published: &[String],
    predecessor: Option<&str>,
    now: UtcDateTime,
) -> Result<()> {
    let manifest = fetch_manifest(client, bucket)?;
    let live = manifest
        .as_ref()
        .map(manifest_files)
        .transpose()
        .context("could not read the live manifest")?;
    if live.as_deref().map(paths) != Some(published.iter().map(String::as_str).collect()) {
        log::warn!("gc: the live manifest is not this run's, so nothing is deleted");
        return Ok(());
    }
    let live = live.unwrap_or_default();
    let history = fetch_history(client, bucket)?;
    let listed = match list(client, bucket, DATA_PREFIX) {
        Ok(objects) => Some(objects),
        Err(err) => {
            log::warn!(
                error = format!("{err:#}");
                "gc: could not list the bucket, so only files of old releases are deleted, \
                 not those of failed runs"
            );
            None
        }
    };
    let plan = plan(&live, predecessor, &history, listed.as_deref(), now);

    // Delete first, then shorten the history: if a delete fails, the
    // next run tries again.
    let mut freed = 0u64;
    for f in &plan.delete {
        let key = format!("{DATA_PREFIX}{}", f.path);
        match client.objects().delete(bucket, &key).send() {
            Ok(()) => {}
            // Already gone, say by hand or by an earlier attempt.
            Err(err) if err.status().is_some_and(|s| s.as_u16() == 404) => continue,
            Err(err) => {
                return Err(err).with_context(|| format!("could not DELETE s3://{bucket}/{key}"));
            }
        }
        freed += f.bytes;
        log::info!(
            s3_url = format!("s3://{bucket}/{key}"),
            bytes = f.bytes;
            "gc: deleted"
        );
    }
    if plan.history != history {
        put_history(client, bucket, &plan.history)?;
    }
    log::info!(
        deleted_files = plan.delete.len(),
        deleted_bytes = freed,
        kept_files = plan.keep.len(),
        kept_releases = plan.history.releases.len(),
        listed = listed.is_some();
        "gc: done"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> UtcDateTime {
        UtcDateTime::parse(s, &Rfc3339).unwrap()
    }

    fn files(names: &[&str]) -> Vec<File> {
        names
            .iter()
            .map(|s| File {
                path: s.to_string(),
                bytes: 100,
            })
            .collect()
    }

    fn record(superseded: &str, names: &[&str]) -> Record {
        Record {
            version: superseded[..10].to_string(),
            superseded: superseded.to_string(),
            files: files(names),
        }
    }

    fn object(name: &str, last_modified: &str) -> Object {
        Object {
            key: format!("data/{name}"),
            bytes: 100,
            last_modified: Some(t(last_modified)),
        }
    }

    fn deleted(plan: &Plan) -> Vec<&str> {
        paths(&plan.delete)
    }

    #[test]
    fn manifest_files_reads_paths() {
        let m = serde_json::json!({"resources": [
            {"path": "a-1.parquet", "bytes": 7},
            {"path": "b-2.zip"},
        ]});
        assert_eq!(
            manifest_files(&m).unwrap(),
            [
                File {
                    path: "a-1.parquet".into(),
                    bytes: 7
                },
                File {
                    path: "b-2.zip".into(),
                    bytes: 0
                },
            ]
        );
        let bad = serde_json::json!({"resources": [{"path": "../x"}]});
        assert!(manifest_files(&bad).is_err());
    }

    #[test]
    fn keeps_the_previous_release_however_old() {
        // The previous release was replaced a month ago (say, the
        // pipeline was paused), and is still kept, since tabs opened
        // before the current release may still read it.
        let now = t("2026-12-08T12:00:00Z");
        let history = History {
            releases: vec![
                record(
                    "2026-11-08T12:00:00Z",
                    &["c-1101.pmtiles", "spider-stats-1101.parquet"],
                ),
                record(
                    "2026-11-01T12:00:00Z",
                    &["c-1025.pmtiles", "spider-stats-1025.parquet"],
                ),
                record(
                    "2026-10-25T12:00:00Z",
                    &["c-1018.pmtiles", "spider-stats-1018.parquet"],
                ),
            ],
        };
        let live = files(&["c-1108.pmtiles", "spider-stats-1108.parquet"]);
        let plan = plan(
            &live,
            Some("spider-stats-1101.parquet"),
            &history,
            None,
            now,
        );
        // The previous release (1101) stays whole; the one before it
        // (1025) only keeps the spider-stats that 1101 compares with.
        assert_eq!(
            deleted(&plan),
            [
                "c-1018.pmtiles",
                "c-1025.pmtiles",
                "spider-stats-1018.parquet"
            ]
        );
        assert_eq!(
            plan.history.releases,
            [
                history.releases[0].clone(),
                record("2026-11-01T12:00:00Z", &["spider-stats-1025.parquet"]),
            ]
        );
        // Next week, 1101 drops out, and so does what is left of 1025.
        let next_live = files(&["c-1115.pmtiles", "spider-stats-1115.parquet"]);
        let mut next_history = plan.history.clone();
        next_history
            .releases
            .insert(0, record("2026-12-15T12:00:00Z", &paths(&live)));
        let next = super::plan(
            &next_live,
            Some("spider-stats-1108.parquet"),
            &next_history,
            None,
            t("2026-12-25T12:00:00Z"),
        );
        assert_eq!(
            deleted(&next),
            ["c-1101.pmtiles", "spider-stats-1025.parquet"]
        );
    }

    #[test]
    fn a_quick_rerun_does_not_push_out_the_release_people_have_open() {
        // 1130 was live for a week; a test run (1206a) replaced it, and an
        // hour later the real run (1206b) replaced that. Tabs opened before
        // still read 1130, so it is kept as well.
        let now = t("2026-12-06T13:00:00Z");
        let history = History {
            releases: vec![
                record("2026-12-06T13:00:00Z", &["c-1206a.pmtiles"]),
                record(
                    "2026-12-06T12:00:00Z",
                    &["c-1130.pmtiles", "spider-stats-1130.parquet"],
                ),
                record(
                    "2026-11-30T12:00:00Z",
                    &["c-1123.pmtiles", "spider-stats-1123.parquet"],
                ),
            ],
        };
        let objects = [
            object("c-1123.pmtiles", "2026-11-23T12:00:00Z"),
            object("spider-stats-1123.parquet", "2026-11-23T12:00:00Z"),
            object("c-1130.pmtiles", "2026-11-30T12:00:00Z"),
            object("spider-stats-1130.parquet", "2026-11-30T12:00:00Z"),
            object("test.txt", "2026-09-01T00:00:00Z"),
        ];
        let live = files(&["c-1206b.pmtiles", "spider-stats-1206b.parquet"]);
        let plan = plan(
            &live,
            Some("spider-stats-1130.parquet"),
            &history,
            Some(&objects),
            now,
        );
        // 1123 was replaced within the last week too, so it is still kept.
        assert_eq!(deleted(&plan), ["test.txt"]);
        assert_eq!(plan.history, history);
    }

    #[test]
    fn keeps_new_files_that_no_manifest_lists_yet() {
        // Another run that is still uploading: its files aren't listed
        // anywhere yet, but they are too new to delete.
        let now = t("2026-12-08T12:00:00Z");
        let objects = [
            object("c-orphan.pmtiles", "2026-12-07T12:00:00Z"),
            object("c-old-orphan.pmtiles", "2026-12-05T12:00:00Z"),
            Object {
                key: "data/no-time.pmtiles".to_string(),
                bytes: 1,
                last_modified: None,
            },
        ];
        let live = files(&["c-1208.pmtiles"]);
        let plan = plan(&live, None, &History::default(), Some(&objects), now);
        assert_eq!(deleted(&plan), ["c-old-orphan.pmtiles"]);
    }

    #[test]
    fn never_deletes_the_manifest_or_nested_keys() {
        let now = t("2026-12-08T12:00:00Z");
        let objects = [
            object("datapackage.json", "2026-01-01T00:00:00Z"),
            object("archive/c.pmtiles", "2026-01-01T00:00:00Z"),
            Object {
                key: "logs/x.log".to_string(),
                bytes: 1,
                last_modified: Some(t("2026-01-01T00:00:00Z")),
            },
        ];
        let plan = plan(&[], None, &History::default(), Some(&objects), now);
        assert!(plan.delete.is_empty());
    }

    #[test]
    fn keeps_a_release_whose_record_has_no_readable_time() {
        let now = t("2026-12-08T12:00:00Z");
        let mut broken = record("2026-01-01T00:00:00Z", &["c-broken.pmtiles"]);
        broken.superseded = "yesterday".to_string();
        let history = History {
            releases: vec![record("2026-12-01T00:00:00Z", &["c-1124.pmtiles"]), broken],
        };
        let objects = [object("c-broken.pmtiles", "2026-01-01T00:00:00Z")];
        let plan = plan(
            &files(&["c-1201.pmtiles"]),
            None,
            &history,
            Some(&objects),
            now,
        );
        assert!(plan.delete.is_empty());
    }

    #[test]
    fn listing_respects_min_age_for_history_files_too() {
        // An identical rebuild of an old release re-uploads its files
        // under the same names; the listing shows them as new.
        let now = t("2026-12-08T12:00:00Z");
        let history = History {
            releases: vec![
                record("2026-12-01T00:00:00Z", &["c-1124.pmtiles"]),
                record("2026-11-01T00:00:00Z", &["c-1025.pmtiles"]),
            ],
        };
        let objects = [object("c-1025.pmtiles", "2026-12-08T11:00:00Z")];
        let plan = plan(
            &files(&["c-1201.pmtiles"]),
            None,
            &history,
            Some(&objects),
            now,
        );
        assert!(plan.delete.is_empty());
    }

    fn mock_client(server: &mockito::Server) -> s3::BlockingClient {
        let auth = s3::Auth::Static(s3::Credentials::new("key", "secret").unwrap());
        s3::BlockingClient::builder(server.url())
            .unwrap()
            .region("test")
            .auth(auth)
            .addressing_style(s3::AddressingStyle::Path)
            .build()
            .unwrap()
    }

    fn list_body(keys: &[(&str, &str)]) -> String {
        let contents: String = keys
            .iter()
            .map(|(key, modified)| {
                format!(
                    "<Contents><Key>{key}</Key><LastModified>{modified}</LastModified>\
                     <Size>100</Size></Contents>"
                )
            })
            .collect();
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<ListBucketResult><Name>b</Name><EncodingType>url</EncodingType><IsTruncated>false</IsTruncated>{contents}</ListBucketResult>"#
        )
    }

    fn history_json(history: &History) -> String {
        serde_json::to_string(history).unwrap()
    }

    #[test]
    fn collect_garbage_against_s3() -> Result<()> {
        let mut server = mockito::Server::new();
        let client = mock_client(&server);
        let manifest = server
            .mock("GET", "/b/data/datapackage.json")
            .with_body(r#"{"version":"2026-12-08","resources":[{"path":"c-1208.pmtiles"}]}"#)
            .create();
        let history = History {
            releases: vec![
                record("2026-12-08T10:00:00Z", &["c-1201.pmtiles"]),
                record("2026-12-01T12:00:00Z", &["c-1124.pmtiles"]),
                record("2026-11-24T10:00:00Z", &["c-1117.pmtiles"]),
            ],
        };
        let get_history = server
            .mock("GET", "/b/gc/superseded.json")
            .with_body(history_json(&history))
            .create();
        let list_data = server
            .mock("GET", "/b")
            .match_query(mockito::Matcher::UrlEncoded(
                "prefix".into(),
                "data/".into(),
            ))
            .with_body(list_body(&[
                ("data/c-1124.pmtiles", "2026-11-24T10:00:00.000Z"),
                ("data/c-1201.pmtiles", "2026-12-01T10:00:00.000Z"),
                ("data/c-1208.pmtiles", "2026-12-08T09:00:00.000Z"),
                ("data/datapackage.json", "2026-12-08T10:00:00.000Z"),
                ("data/test.txt", "2026-09-01T10:00:00.000Z"),
            ]))
            .create();
        // c-1117 was deleted by hand already.
        let delete_1117 = server
            .mock("DELETE", "/b/data/c-1117.pmtiles")
            .with_status(404)
            .create();
        let delete_test = server
            .mock("DELETE", "/b/data/test.txt")
            .with_status(204)
            .create();
        let put_history = server
            .mock("PUT", "/b/gc/superseded.json")
            .match_body(mockito::Matcher::Json(serde_json::json!({"releases": [
                {"version": "2026-12-08", "superseded": "2026-12-08T10:00:00Z",
                 "files": [{"path": "c-1201.pmtiles", "bytes": 100}]},
                {"version": "2026-12-01", "superseded": "2026-12-01T12:00:00Z",
                 "files": [{"path": "c-1124.pmtiles", "bytes": 100}]},
                {"version": "2026-11-24", "superseded": "2026-11-24T10:00:00Z",
                 "files": []},
            ]})))
            .create();

        let published = ["c-1208.pmtiles".to_string()];
        collect_garbage(&client, "b", &published, None, t("2026-12-08T11:00:00Z"))?;
        manifest.assert();
        get_history.assert();
        list_data.assert();
        delete_1117.assert();
        delete_test.assert();
        put_history.assert();
        Ok(())
    }

    #[test]
    fn collect_garbage_without_listing() -> Result<()> {
        // What Bunny may do: refuse or garble the listing.
        let mut server = mockito::Server::new();
        let client = mock_client(&server);
        server
            .mock("GET", "/b/data/datapackage.json")
            .with_body(r#"{"version":"2026-12-08","resources":[{"path":"c-1208.pmtiles"}]}"#)
            .create();
        let history = History {
            releases: vec![
                record("2026-12-08T10:00:00Z", &["c-1201.pmtiles"]),
                record("2026-11-01T10:00:00Z", &["c-1124.pmtiles"]),
            ],
        };
        server
            .mock("GET", "/b/gc/superseded.json")
            .with_body(history_json(&history))
            .create();
        server
            .mock("GET", "/b")
            .match_query(mockito::Matcher::Any)
            .with_status(501)
            .create();
        let delete = server
            .mock("DELETE", "/b/data/c-1124.pmtiles")
            .with_status(204)
            .create();
        let put_history = server.mock("PUT", "/b/gc/superseded.json").create();
        let published = ["c-1208.pmtiles".to_string()];
        collect_garbage(&client, "b", &published, None, t("2026-12-08T11:00:00Z"))?;
        delete.assert();
        put_history.assert();
        Ok(())
    }

    #[test]
    fn collect_garbage_skips_when_another_run_published() -> Result<()> {
        let mut server = mockito::Server::new();
        let client = mock_client(&server);
        server
            .mock("GET", "/b/data/datapackage.json")
            .with_body(r#"{"version":"2026-12-09","resources":[{"path":"c-1209.pmtiles"}]}"#)
            .create();
        let history = server
            .mock("GET", "/b/gc/superseded.json")
            .expect(0)
            .create();
        let published = ["c-1208.pmtiles".to_string()];
        collect_garbage(&client, "b", &published, None, t("2026-12-08T11:00:00Z"))?;
        history.assert();
        Ok(())
    }

    #[test]
    fn record_superseded_adds_to_the_history_unless_rerun() -> Result<()> {
        let mut server = mockito::Server::new();
        let client = mock_client(&server);
        server
            .mock("GET", "/b/data/datapackage.json")
            .with_body(
                r#"{"version":"2026-12-01","resources":[{"path":"c-1201.pmtiles","bytes":5}]}"#,
            )
            .create();
        let old = History {
            releases: vec![record("2026-12-01T10:00:00Z", &["c-1124.pmtiles"])],
        };
        server
            .mock("GET", "/b/gc/superseded.json")
            .with_body(history_json(&old))
            .create();
        let put = server
            .mock("PUT", "/b/gc/superseded.json")
            .match_body(mockito::Matcher::Json(serde_json::json!({"releases": [
                {"version": "2026-12-01", "superseded": "2026-12-08T11:00:00Z",
                 "files": [{"path": "c-1201.pmtiles", "bytes": 5},
                           {"path": "spider-stats-1124.parquet", "bytes": 0}]},
                {"version": "2026-12-01", "superseded": "2026-12-01T10:00:00Z",
                 "files": [{"path": "c-1124.pmtiles", "bytes": 100}]},
            ]})))
            .expect(1)
            .create();
        let now = t("2026-12-08T11:00:00Z");
        let predecessor = Some("spider-stats-1124.parquet");
        record_superseded(
            &client,
            "b",
            &["c-1208.pmtiles".to_string()],
            predecessor,
            now,
        )?;
        // A retry after the manifest went up replaces nothing.
        record_superseded(
            &client,
            "b",
            &["c-1201.pmtiles".to_string()],
            predecessor,
            now,
        )?;
        put.assert();
        Ok(())
    }

    #[test]
    fn record_superseded_fails_if_it_cannot_tell_what_it_replaces() {
        let mut server = mockito::Server::new();
        let client = mock_client(&server);
        server
            .mock("GET", "/b/data/datapackage.json")
            .with_status(500)
            .create();
        let now = t("2026-12-08T11:00:00Z");
        let published = ["c-1208.pmtiles".to_string()];
        assert!(record_superseded(&client, "b", &published, None, now).is_err());
    }
}
