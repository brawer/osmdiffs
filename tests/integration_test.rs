use anyhow::{Context, Ok, Result};
use assert_cmd::{Command, cargo_bin};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use tempfile::TempDir;

/// Sets up a workdir with the fixture inputs symlinked in (so the
/// pipeline uses them instead of fetching), runs `osmdiffs run` to
/// completion, and returns the workdir.
fn run_pipeline_on_fixtures(extra_args: &[&str]) -> Result<TempDir> {
    use std::os::unix::fs::symlink;

    let workdir = TempDir::new()?;
    let fixture = |name: &str| {
        let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        p.push("tests/test_data");
        p.push(name);
        p
    };

    symlink(
        fixture("alltheplaces.zip"),
        workdir.path().join("alltheplaces.zip"),
    )?;
    // fetch_atp() / fetch_planet() each require the metadata sidecar
    // alongside the pre-existing input file (see AtpMetadata /
    // OsmMetadata) -- otherwise they'd try to download a fresh copy.
    symlink(
        fixture("alltheplaces.meta.json"),
        workdir.path().join("alltheplaces.meta.json"),
    )?;
    symlink(
        fixture("alltheplaces.stats.json"),
        workdir.path().join("alltheplaces.stats.json"),
    )?;
    // No broken spiders, so that fetch_atp() doesn't look for any in
    // the older runs of history.json.
    symlink(
        fixture("alltheplaces.fallbacks.json"),
        workdir.path().join("alltheplaces.fallbacks.json"),
    )?;
    symlink(
        fixture("zugerland.osm.pbf"),
        workdir.path().join("planet-latest.osm.pbf"),
    )?;
    symlink(
        fixture("planet-latest.osm.pbf.meta.json"),
        workdir.path().join("planet-latest.osm.pbf.meta.json"),
    )?;
    for name in [
        "qrank.csv.gz",
        "qrank.meta.json",
        "osmviews.tiff",
        "osmviews.meta.json",
        "nsi.json",
        "nsi.meta.json",
        "id-presets.json",
        "id-presets.meta.json",
        // What the published manifest listed, so the run names a
        // previous spider-stats.parquet without asking the server.
        "previous-release.json",
    ] {
        symlink(fixture(name), workdir.path().join(name))?;
    }
    // The spider-stats.parquet that it names, so that the run compares
    // its spiders with it without downloading it.
    write_previous_spider_stats(
        &workdir
            .path()
            .join("spider-stats-20251229-a1b2c3d4.parquet"),
    )?;

    Command::new(cargo_bin!("osmdiffs"))
        .arg("run")
        .arg("--workdir")
        .arg(workdir.path())
        .args(extra_args)
        .assert()
        .success();

    Ok(workdir)
}

/// Writes last week's `spider-stats.parquet`, with just the columns
/// that `summarize_spider_churn` reads: compared with this week's,
/// `winterthur_ch` and `misenso_ch` lost more than half their
/// features, `removed_ch` is gone, and `misenso_ch` matched 90% of its
/// rows, but none this week.
fn write_previous_spider_stats(path: &Path) -> Result<()> {
    use arrow::array::{ArrayRef, RecordBatch, StringArray, UInt64Array};
    use std::sync::Arc;

    let spiders = [
        "denner_ch",
        "empty",
        "mediamarkt",
        "misenso_ch",
        "removed_ch",
        "tchibo",
        "winterthur_ch",
    ];
    let numbers = |v: [u64; 7]| Arc::new(UInt64Array::from(v.to_vec())) as ArrayRef;
    let batch = RecordBatch::try_from_iter([
        (
            "spider",
            Arc::new(StringArray::from(spiders.to_vec())) as ArrayRef,
        ),
        ("atp_features", numbers([1, 0, 1, 100, 150, 1, 400])),
        (
            "fallback_reason",
            Arc::new(StringArray::from(vec![None::<&str>; 7])) as ArrayRef,
        ),
        ("rows", numbers([1, 0, 1, 100, 150, 1, 0])),
        ("same", numbers([1, 0, 1, 90, 0, 1, 0])),
        ("located_in", numbers([0, 0, 0, 0, 0, 0, 0])),
    ])?;
    let mut writer =
        parquet::arrow::ArrowWriter::try_new(std::fs::File::create(path)?, batch.schema(), None)?;
    writer.write(&batch)?;
    writer.close()?;
    Ok(())
}

/// The records of `pipeline.log` with `message`.
fn log_records(workdir: &Path, message: &str) -> Result<Vec<serde_json::Value>> {
    let log = std::fs::read_to_string(workdir.join("pipeline.log"))?;
    let mut records = Vec::new();
    for line in log.lines() {
        let record: serde_json::Value = serde_json::from_str(line)?;
        if record["message"] == message {
            records.push(record);
        }
    }
    Ok(records)
}

/// Checks what `summarize_spider_churn` logged about the spiders that
/// [write_previous_spider_stats] set up to change.
fn assert_spider_churn(workdir: &Path) -> Result<()> {
    let summary = log_records(workdir, "spider_churn: spiders since last week")?;
    assert_eq!(summary.len(), 1, "{summary:?}");
    let fields = &summary[0]["fields"];
    assert_eq!(fields["spiders"], 6);
    assert_eq!(fields["new"], 0);
    assert_eq!(fields["gone"], 1);
    assert_eq!(fields["halved"], 2);
    assert_eq!(fields["to_zero"], 0);
    assert_eq!(fields["match_rate_drops"], 1);
    assert_eq!(fields["fallbacks"], 0);

    let losses: Vec<(String, String)> = log_records(
        workdir,
        "spider_churn: spider lost features since last week",
    )?
    .iter()
    .map(|r| {
        (
            r["fields"]["spider"].as_str().unwrap_or_default().into(),
            r["fields"]["change"].as_str().unwrap_or_default().into(),
        )
    })
    .collect();
    assert_eq!(
        losses,
        [
            ("winterthur_ch".to_string(), "halved".to_string()),
            ("removed_ch".to_string(), "gone".to_string()),
            ("misenso_ch".to_string(), "halved".to_string()),
        ]
    );
    let drops = log_records(
        workdir,
        "spider_churn: spider's match rate dropped since last week",
    )?;
    assert_eq!(drops.len(), 1, "{drops:?}");
    assert_eq!(drops[0]["fields"]["spider"], "misenso_ch");
    assert_eq!(drops[0]["fields"]["previous"], 0.9);
    // One of its three rows is `located_in` the Zugerland mall.
    assert_eq!(drops[0]["fields"]["current"], 0.333);
    Ok(())
}

#[test]
fn test_pipeline() -> Result<()> {
    let workdir = run_pipeline_on_fixtures(&[])?;

    assert_conflated_parquet(&workdir.path().join("conflated.parquet"))?;
    assert_edits_parquet(&workdir.path().join("edits.parquet"))?;
    assert_conflated_tile_layers(workdir.path())?;
    assert!(
        workdir.path().join("conflated.pmtiles").exists(),
        "conflated.pmtiles was not produced"
    );
    assert_edits_tile_layers(workdir.path())?;
    assert_edits_by_key(workdir.path())?;
    assert_details(workdir.path())?;
    assert!(
        workdir.path().join("edits.pmtiles").exists(),
        "edits.pmtiles was not produced"
    );
    for name in [
        "alltheplaces.nondescript-phones",
        "alltheplaces.nondescript-emails",
        "wikidata-ids",
        "qrank-quantiles",
        "osmviews-ranks",
    ] {
        assert!(
            workdir.path().join(name).exists(),
            "{name} was not produced"
        );
    }
    assert_publish_artifacts(workdir.path())?;
    assert_spider_stats(&workdir.path().join("spider-stats.parquet"))?;
    assert_spider_churn(workdir.path())?;

    Ok(())
}

/// With no `PUBLIC_S3_ENDPOINT`, the publish steps still write their
/// local artifacts (so an operator can inspect / `frictionless validate`
/// before a real upload). Checks `datapackage.json` and the standalone
/// BOM sidecar are well-formed and internally consistent.
fn assert_publish_artifacts(workdir: &Path) -> Result<()> {
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(workdir.join("datapackage.json"))?)
            .context("datapackage.json is not valid JSON")?;
    assert!(
        manifest["$schema"]
            .as_str()
            .unwrap_or_default()
            .starts_with("https://datapackage.org/profiles/2.0/"),
        "datapackage.json is not a Frictionless v2 profile: {manifest}"
    );
    assert_eq!(manifest["name"], "osmdiffs");

    let resources = manifest["resources"].as_array().context("no resources")?;
    // conflated + bom + conflated-tiles + spider-stats + edits + edits-tiles
    // + edits-by-key + details
    assert_eq!(resources.len(), 8, "manifest resources: {resources:#?}");
    // Resource name -> the workdir file it was uploaded from (the local
    // copies keep their undated names; only the S3 key and the manifest
    // path carry the date+hash).
    let local_name = |name: &str| match name {
        "conflated" => "conflated.parquet",
        "conflated-tiles" => "conflated.pmtiles",
        // The edits step adds its counts to the published copy.
        "spider-stats" => "spider-stats.published.parquet",
        "edits" => "edits.parquet",
        "edits-tiles" => "edits.pmtiles",
        "edits-by-key" => "edits-by-key.zip",
        "details" => "details.zip",
        "bom" => "", // exists under its manifest path
        other => panic!("unexpected resource {other}"),
    };
    for r in resources {
        let rel = r["path"].as_str().context("resource path")?;
        assert!(
            !rel.contains('/') && !rel.contains(':'),
            "resource path {rel:?} must be a bare relative basename"
        );
        let name = r["name"].as_str().context("resource name")?;
        let local = workdir.join(if name == "bom" { rel } else { local_name(name) });
        assert!(
            local.exists(),
            "resource {name}: {} not in workdir",
            local.display()
        );
        assert_eq!(
            std::fs::metadata(&local)?.len(),
            r["bytes"].as_u64().context("resource bytes")?,
            "byte size mismatch for resource {name}"
        );
        let hash = r["hash"].as_str().context("resource hash")?;
        assert!(
            hash.starts_with("sha256:") && hash.len() == "sha256:".len() + 64,
            "resource {name} hash {hash:?} must be sha256:<64 hex>"
        );
    }

    let bom_resource = resources
        .iter()
        .find(|r| r["name"] == "bom")
        .context("no bom resource")?;
    assert_eq!(bom_resource["describes"], "conflated");
    let bom: serde_json::Value = serde_json::from_slice(&std::fs::read(
        workdir.join(bom_resource["path"].as_str().unwrap()),
    )?)
    .context("the .cdx.json sidecar is not valid JSON")?;
    assert_eq!(bom["bomFormat"], "CycloneDX");
    // The standalone BOM carries the finished Parquet's own digests.
    assert_eq!(bom["metadata"]["component"]["hashes"][0]["alg"], "SHA-256");
    assert_eq!(bom["metadata"]["component"]["hashes"][1]["alg"], "SHA-512");
    Ok(())
}

/// The spider of each row of `conflated.parquet`, in row order;
/// `None` for a row without an AllThePlaces feature.
fn conflated_spiders(path: &Path) -> Result<Vec<Option<String>>> {
    use arrow::array::{Array, StringArray, StructArray};
    use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

    let reader = ParquetRecordBatchReaderBuilder::try_new(std::fs::File::open(path)?)?.build()?;
    let mut spiders = Vec::new();
    for batch in reader {
        let batch = batch?;
        let atp = batch
            .column_by_name("atp")
            .and_then(|c| c.as_any().downcast_ref::<StructArray>())
            .context("atp")?;
        let fetched = atp
            .column_by_name("fetched")
            .and_then(|c| c.as_any().downcast_ref::<StructArray>())
            .context("atp.fetched")?;
        let spider = fetched
            .column_by_name("spider")
            .and_then(|c| c.as_any().downcast_ref::<StringArray>())
            .context("atp.fetched.spider")?;
        spiders.extend(
            (0..batch.num_rows()).map(|i| atp.is_valid(i).then(|| spider.value(i).to_string())),
        );
    }
    Ok(spiders)
}

/// Checks `spider-stats.parquet` against the fixture: one row per
/// spider, in order, with the counts that `assert_conflated_parquet`
/// expects of `conflated.parquet`.
fn assert_spider_stats(path: &Path) -> Result<()> {
    use arrow::array::{Array, ListArray, StringArray, StructArray, UInt64Array};
    use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

    let builder = ParquetRecordBatchReaderBuilder::try_new(std::fs::File::open(path)?)?;
    let kv = builder
        .metadata()
        .file_metadata()
        .key_value_metadata()
        .context("no key-value metadata")?;
    assert!(
        kv.iter().any(|e| e.key == "osmdiffs:distance_bins_m"
            && e.value.as_deref() == Some("1,10,25,50,100,250,1000")),
        "distance bins missing from {kv:?}"
    );
    // The fixture's previous release is older than its inputs.
    assert!(
        kv.iter().any(|e| e.key == "osmdiffs:previous"
            && e.value.as_deref() == Some("spider-stats-20251229-a1b2c3d4.parquet")),
        "previous file missing from {kv:?}"
    );
    let batches = builder.build()?.collect::<Result<Vec<_>, _>>()?;
    let batch = arrow::compute::concat_batches(&batches[0].schema(), &batches)?;
    let column = |name: &str| batch.column_by_name(name).expect(name).clone();
    let strings = |name: &str| -> Vec<String> {
        let c = column(name);
        let a = c.as_any().downcast_ref::<StringArray>().expect(name);
        (0..a.len()).map(|i| a.value(i).to_string()).collect()
    };
    let numbers = |name: &str| -> Vec<u64> {
        let c = column(name);
        let a = c.as_any().downcast_ref::<UInt64Array>().expect(name);
        (0..a.len()).map(|i| a.value(i)).collect()
    };

    let spiders = strings("spider");
    assert_eq!(
        spiders,
        [
            "denner_ch",
            "empty",
            "mediamarkt",
            "misenso_ch",
            "tchibo",
            "winterthur_ch"
        ]
    );
    // 8 conflated rows, 3 of them matched; see assert_conflated_parquet.
    assert_eq!(numbers("rows"), [1, 0, 1, 3, 1, 2]);
    assert_eq!(numbers("same"), [1, 0, 1, 0, 1, 0]);
    // One Misenso shop is in the Zugerland mall.
    assert_eq!(numbers("missing_in_osm"), [0, 0, 0, 2, 0, 2]);
    assert_eq!(numbers("located_in"), [0, 0, 0, 1, 0, 0]);
    assert_eq!(numbers("atp_features"), [1, 0, 1, 3, 1, 4]);
    // Two Winterthur features have no matcher, so no conflated row.
    assert_eq!(numbers("no_matcher"), [0, 0, 0, 0, 0, 2]);

    // Every spider with conflated rows has a box around them, here all
    // in Switzerland; the crashed spider has none.
    let bbox = column("bbox");
    let bbox = bbox.as_any().downcast_ref::<StructArray>().unwrap();
    let coord = |name: &str, row: usize| {
        bbox.column_by_name(name)
            .unwrap()
            .as_any()
            .downcast_ref::<arrow::array::Float32Array>()
            .unwrap()
            .value(row)
    };
    for (row, &n) in numbers("rows").iter().enumerate() {
        assert_eq!(bbox.is_null(row), n == 0, "bbox of {}", spiders[row]);
        if n > 0 {
            assert!((5.9..=10.5).contains(&coord("xmin", row)));
            assert!(coord("xmin", row) <= coord("xmax", row));
            assert!((45.8..=47.9).contains(&coord("ymin", row)));
            assert!(coord("ymin", row) <= coord("ymax", row));
        }
    }

    // What became of each spider's addresses, summed over countries.
    let addresses = column("addresses");
    let addresses = addresses.as_any().downcast_ref::<ListArray>().unwrap();
    let address_counts: Vec<[u64; 5]> = (0..spiders.len())
        .map(|row| {
            let entries = addresses.value(row);
            let entries = entries.as_any().downcast_ref::<StructArray>().unwrap();
            [
                "no_address",
                "coarse",
                "fine_unparsed",
                "fine",
                "partly_parsed",
            ]
            .map(|name| {
                let c = entries.column_by_name(name).expect(name);
                let c = c.as_any().downcast_ref::<UInt64Array>().unwrap();
                (0..c.len()).map(|i| c.value(i)).sum::<u64>()
            })
        })
        .collect();
    // Denner, MediaMarkt and Tchibo give fine addresses that the
    // fixture's streets confirm; Misenso gives none, and Winterthur
    // only coarse ones.
    assert_eq!(
        address_counts,
        [
            [0, 0, 0, 1, 0],
            [0, 0, 0, 0, 0],
            [0, 0, 0, 1, 0],
            [3, 0, 0, 0, 0],
            [0, 0, 0, 1, 0],
            [0, 2, 0, 0, 0],
        ]
    );
    // They add up to the rows.
    let rows = numbers("rows");
    for (row, counts) in address_counts.iter().enumerate() {
        let total: u64 = counts[..4].iter().sum();
        assert_eq!(total, rows[row], "{}", spiders[row]);
    }

    // Why features are missing in OSM adds up to how many are.
    let missing = numbers("missing_in_osm");
    let (no_candidate, rejected, taken) = (
        numbers("missing_no_candidate"),
        numbers("missing_rejected"),
        numbers("missing_taken"),
    );
    for i in 0..spiders.len() {
        assert_eq!(no_candidate[i] + rejected[i] + taken[i], missing[i]);
    }
    // One Misenso shop has a shop of the same kind right next to it in
    // OSM, which the matcher rejected. It is in the Zugerland mall, so
    // its row is `located_in` the mall, not `missing_in_osm`.
    assert_eq!(rejected, [0, 0, 0, 0, 0, 0]);
    // Small spiders move all their features for chance pairs. For
    // Winterthur, that's two benches and two playgrounds, which have a
    // matcher because their operator can be found by name.
    assert_eq!(numbers("chance_sampled"), [1, 0, 1, 3, 1, 4]);

    // The dataset attributes of each spider's FeatureCollection; none
    // for the crashed spider, whose file is empty.
    let attributes = column("dataset_attributes");
    let attributes = attributes
        .as_any()
        .downcast_ref::<arrow::array::MapArray>()
        .unwrap();
    let attribute = |row: usize, key: &str| -> Option<String> {
        let entries = attributes.value(row);
        let keys = entries.column(0).as_any().downcast_ref::<StringArray>()?;
        let values = entries.column(1).as_any().downcast_ref::<StringArray>()?;
        (0..keys.len())
            .find(|&i| keys.value(i) == key)
            .map(|i| values.value(i).to_string())
    };
    assert_eq!(attributes.value(1).len(), 0);
    assert_eq!(attribute(0, "@spider").as_deref(), Some("denner_ch"));
    assert_eq!(
        attribute(0, "spider:lineage").as_deref(),
        Some("S_ATP_BRANDS")
    );
    assert_eq!(
        attribute(5, "license").as_deref(),
        Some("Creative Commons Zero")
    );
    assert_eq!(
        attribute(5, "attribution:name:en").as_deref(),
        Some("City of Winterthur")
    );

    let offset = column("offset_east_m");
    let offset = offset
        .as_any()
        .downcast_ref::<arrow::array::Float32Array>()
        .unwrap();
    let same = numbers("same");
    for (i, same) in same.iter().enumerate() {
        assert_eq!(offset.is_valid(i), *same > 0, "offset of {}", spiders[i]);
    }

    // denner_ch matched 13.8 m away: bin 2, from 10 to 25 meters.
    let distance = column("distance_m");
    let distance = distance.as_any().downcast_ref::<ListArray>().unwrap();
    let denner = distance.value(0);
    let denner = denner.as_any().downcast_ref::<UInt64Array>().unwrap();
    assert_eq!(denner.values().to_vec(), [0, 0, 1, 0, 0, 0, 0, 0]);

    let brands = column("brands");
    let brands = brands.as_any().downcast_ref::<ListArray>().unwrap();
    let denner = brands.value(0);
    let denner = denner.as_any().downcast_ref::<StructArray>().unwrap();
    assert_eq!(denner.len(), 1);
    let field = |name: &str| denner.column_by_name(name).expect(name).clone();
    let string_at = |name: &str| {
        field(name)
            .as_any()
            .downcast_ref::<StringArray>()
            .unwrap()
            .value(0)
            .to_string()
    };
    assert_eq!(string_at("country"), "CH");
    assert_eq!(string_at("wikidata_id"), "Q379911");
    assert_eq!(string_at("name"), "Denner");
    let osm_features = field("osm_features");
    let osm_features = osm_features.as_any().downcast_ref::<UInt64Array>().unwrap();
    // The matched Denner and the second one, a deletion candidate.
    assert_eq!(osm_features.value(0), 2);
    let deletion_candidates = field("deletion_candidates");
    let deletion_candidates = deletion_candidates
        .as_any()
        .downcast_ref::<UInt64Array>()
        .unwrap();
    assert_eq!(deletion_candidates.value(0), 1);
    // That one has `brand:wikidata`, so it counts by ID, not by name.
    let by_name = field("deletion_candidates_by_name");
    let by_name = by_name.as_any().downcast_ref::<UInt64Array>().unwrap();
    assert!(by_name.is_valid(0), "denner_ch has brand=Denner");
    assert_eq!(by_name.value(0), 0);
    Ok(())
}

/// Byte-identical across independent runs on the same inputs -- the
/// guarantee a Kubernetes retry (fresh volume, or a crash that re-runs a
/// step) depends on. Covers `conflated.parquet` (embedded BOM +
/// total-order sort) and its standalone `.cdx.json` sidecar. The PMTiles
/// archives, `datapackage.json` (which lists their per-run hashes), and
/// `pipeline.log` are deliberately out of scope.
#[test]
fn test_reproducible_artifacts() -> Result<()> {
    let a = run_pipeline_on_fixtures(&[])?;
    let b = run_pipeline_on_fixtures(&[])?;

    let read = |dir: &Path, name: &str| std::fs::read(dir.join(name));
    assert_eq!(
        read(a.path(), "conflated.parquet")?,
        read(b.path(), "conflated.parquet")?,
        "conflated.parquet is not byte-reproducible across runs"
    );

    // The .cdx.json name embeds the Parquet's content hash, so a
    // reproducible Parquet gives it a stable name too.
    let cdx_name = |dir: &TempDir| -> Result<String> {
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.path().join("datapackage.json"))?)?;
        Ok(manifest["resources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == "bom")
            .unwrap()["path"]
            .as_str()
            .unwrap()
            .to_string())
    };
    let (na, nb) = (cdx_name(&a)?, cdx_name(&b)?);
    assert_eq!(
        read(a.path(), "details.zip")?,
        read(b.path(), "details.zip")?,
        "details.zip is not byte-reproducible across runs"
    );
    assert_eq!(na, nb, "the .cdx.json sidecar name is not reproducible");
    assert_eq!(
        read(a.path(), &na)?,
        read(b.path(), &nb)?,
        "the .cdx.json sidecar is not byte-reproducible across runs"
    );
    Ok(())
}

/// The workdir run-ID guard: a restart with the same `--run_id` resumes;
/// a different `--run_id` against the same workdir is refused.
#[test]
fn test_workdir_run_id_guard() -> Result<()> {
    let workdir = run_pipeline_on_fixtures(&["--run_id", "run-A"])?;

    // Same run id, same workdir: a restart -- succeeds (steps are cached).
    Command::new(cargo_bin!("osmdiffs"))
        .arg("run")
        .arg("--workdir")
        .arg(workdir.path())
        .args(["--run_id", "run-A"])
        .assert()
        .success();

    // Different run id, same workdir: refused.
    Command::new(cargo_bin!("osmdiffs"))
        .arg("run")
        .arg("--workdir")
        .arg(workdir.path())
        .args(["--run_id", "run-B"])
        .assert()
        .failure()
        .stderr(predicates::str::contains("run-A"));

    Ok(())
}

/// Modification times of the files a pipeline run built in `workdir`,
/// leaving out its inputs (symlinks to the fixtures, and the copied
/// planet) and what gets written again on every run: the log, and the
/// local publish artifacts.
fn built_files(workdir: &Path) -> Result<BTreeMap<String, SystemTime>> {
    let mut files = BTreeMap::new();
    for entry in std::fs::read_dir(workdir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let metadata = entry.path().symlink_metadata()?;
        if !metadata.is_file()
            || name == "planet-latest.osm.pbf"
            || name == "pipeline.log"
            || name == "datapackage.json"
            || name.ends_with(".cdx.json")
            // Last week's spider-stats.parquet, an input.
            || name.starts_with("spider-stats-")
        {
            continue;
        }
        files.insert(name, metadata.modified()?);
    }
    Ok(files)
}

fn rerun_pipeline(workdir: &Path) {
    Command::new(cargo_bin!("osmdiffs"))
        .arg("run")
        .arg("--workdir")
        .arg(workdir)
        .assert()
        .success();
}

/// brawer/osmdiffs#935: on a kept workdir, a run with a newer OSM
/// planet (and the same ATP run) rebuilds everything that depends on
/// OSM -- since `import_atp` converts Chinese positions using OSM, that
/// is `alltheplaces.parquet` and every step after it -- rather than
/// reusing outputs built from the old planet. And a run where neither
/// changed reuses everything.
#[test]
fn test_kept_workdir_rebuilds_after_newer_osm() -> Result<()> {
    let workdir = run_pipeline_on_fixtures(&[])?;
    let first = built_files(workdir.path())?;
    for name in [
        "osm-features.index",
        "alltheplaces.parquet",
        "alltheplaces.brand-domains.tsv",
        "osmviews-ranks",
        "wikidata-ids",
        "qrank-quantiles",
        "conflated.parquet",
        "matched.jsonl",
        "conflated.pmtiles",
        "spider-stats.parquet",
        "edits.parquet",
        "edits.jsonl",
        "edits.pmtiles",
        "edits-by-key.zip",
        "details.zip",
        "details.blocks",
    ] {
        assert!(first.contains_key(name), "{name} was not produced");
    }

    // Neither input changed: nothing is built again.
    rerun_pipeline(workdir.path());
    assert_eq!(built_files(workdir.path())?, first);

    // A newer planet: a copy, written just now, in place of the symlink
    // (whose target is older than everything built from it).
    let planet = workdir.path().join("planet-latest.osm.pbf");
    let fixture = std::fs::canonicalize(&planet)?;
    std::fs::remove_file(&planet)?;
    std::fs::copy(&fixture, &planet)?;
    rerun_pipeline(workdir.path());
    let rebuilt = built_files(workdir.path())?;
    assert_eq!(
        rebuilt.keys().collect::<Vec<_>>(),
        first.keys().collect::<Vec<_>>()
    );
    let stale: Vec<&String> = first
        .iter()
        .filter(|(name, modified)| rebuilt[*name] <= **modified)
        .map(|(name, _)| name)
        .collect();
    assert!(
        stale.is_empty(),
        "not rebuilt after a newer planet: {stale:?}"
    );

    // And then, with nothing changed again, everything is reused.
    rerun_pipeline(workdir.path());
    assert_eq!(built_files(workdir.path())?, rebuilt);
    Ok(())
}

/// One decoded `osm` side of a `conflated.parquet` row -- just the
/// fields this test needs, not a general-purpose reader (this is a
/// black-box integration test; it can't reach the pipeline's own
/// private column-extraction code, so this is a small, deliberately
/// narrow one of its own).
struct ConflatedOsmSide {
    id: u64,
    r#type: String,
    shop: Option<String>,
    is_polygon: bool,
    version: u32,
    modified_timestamp_millis: i64,
    way_members_count: usize,
    atp_spider: String,
    atp_fetched_millis: i64,
    atp_source_uri: Option<String>,
}

/// Checks `conflate()`'s output against the fixture data's known shops
/// (see `tests/test_data/zugerland.osm.pbf` / `alltheplaces.zip`).
fn assert_conflated_parquet(path: &Path) -> Result<()> {
    use arrow::array::{
        Array, BinaryArray, ListArray, MapArray, RecordBatch, StringArray, StructArray,
        TimestampMillisecondArray, UInt32Array, UInt64Array,
    };
    use geo_traits::to_geo::ToGeoGeometry;
    use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

    let file = std::fs::File::open(path).with_context(|| format!("could not open {path:?}"))?;
    let reader = ParquetRecordBatchReaderBuilder::try_new(file)?.build()?;

    let get_child_struct = |s: &StructArray, name: &str| -> Result<StructArray> {
        Ok(s.column_by_name(name)
            .with_context(|| format!("missing field '{name}'"))?
            .as_any()
            .downcast_ref::<StructArray>()
            .with_context(|| format!("field '{name}' is not a struct"))?
            .clone())
    };

    let mut total_rows = 0;
    let mut matched = Vec::new();
    // (osm id, match.relation, match.evidence.rule) of rows without an
    // ATP side.
    let mut deletion_candidates = Vec::new();
    let mut located_in = Vec::new();
    for batch in reader {
        let batch: RecordBatch = batch?;
        total_rows += batch.num_rows();

        let atp = batch
            .column_by_name("atp")
            .context("missing 'atp' column")?
            .as_any()
            .downcast_ref::<StructArray>()
            .context("'atp' is not a struct")?;
        let osm = batch
            .column_by_name("osm")
            .context("missing 'osm' column")?
            .as_any()
            .downcast_ref::<StructArray>()
            .context("'osm' is not a struct")?;
        // Top-level, not nested inside `osm` -- GeoParquet 2.0 requires
        // geometry columns to live at the schema root (see
        // `pipeline::conflate::writer::GEO_METADATA_KEY`'s doc comment).
        let osm_geometry = batch
            .column_by_name("osm_geometry")
            .context("missing 'osm_geometry' column")?
            .as_any()
            .downcast_ref::<BinaryArray>()
            .context("'osm_geometry' is not binary")?;
        let importance = batch
            .column_by_name("importance")
            .context("missing 'importance' column")?
            .as_any()
            .downcast_ref::<arrow::array::Float32Array>()
            .context("'importance' is not float32")?;
        assert_eq!(importance.null_count(), 0);
        for value in importance.values() {
            assert!((0.0..=1.0).contains(value), "importance {value}");
        }
        let matching = batch
            .column_by_name("match")
            .context("missing 'match' column")?
            .as_any()
            .downcast_ref::<StructArray>()
            .context("'match' is not a struct")?;
        let relations = matching
            .column_by_name("relation")
            .context("match has no 'relation' field")?
            .as_any()
            .downcast_ref::<StringArray>()
            .context("'relation' is not a string")?
            .clone();
        let rules = get_child_struct(matching, "evidence")?
            .column_by_name("rule")
            .context("evidence has no 'rule' field")?
            .as_any()
            .downcast_ref::<StringArray>()
            .context("'rule' is not a string")?
            .clone();
        // `match.evidence.rules` holds the deciding rule, and
        // `disagreeing_tags` no tag that `agreeing_tags` has.
        let evidence = get_child_struct(matching, "evidence")?;
        let list = |name: &str, row: usize| -> Result<Vec<String>> {
            let values = evidence
                .column_by_name(name)
                .with_context(|| format!("evidence has no '{name}' field"))?
                .as_any()
                .downcast_ref::<ListArray>()
                .with_context(|| format!("'{name}' is not a list"))?
                .value(row);
            let values = values
                .as_any()
                .downcast_ref::<StringArray>()
                .with_context(|| format!("'{name}' is not a list of strings"))?;
            Ok(values.iter().flatten().map(str::to_string).collect())
        };
        for row in 0..batch.num_rows() {
            let all_rules = list("rules", row)?;
            if rules.is_null(row) {
                assert!(all_rules.is_empty(), "{all_rules:?}");
            } else {
                assert!(
                    all_rules.iter().any(|r| r == rules.value(row)),
                    "{all_rules:?}"
                );
            }
            let agreeing = list("agreeing_tags", row)?;
            let disagreeing = list("disagreeing_tags", row)?;
            assert!(
                disagreeing.iter().all(|t| !agreeing.contains(t)),
                "{agreeing:?} {disagreeing:?}"
            );
        }
        for row in 0..batch.num_rows() {
            if osm.is_null(row) {
                continue;
            }
            let get = |name: &str| osm.column_by_name(name).context("missing field");
            if atp.is_null(row) {
                let id = get("id")?
                    .as_any()
                    .downcast_ref::<UInt64Array>()
                    .context("'id' is not UInt64")?
                    .value(row);
                deletion_candidates.push((
                    id,
                    relations.value(row).to_string(),
                    rules.value(row).to_string(),
                ));
                continue;
            }
            let id = get("id")?
                .as_any()
                .downcast_ref::<UInt64Array>()
                .context("'id' is not UInt64")?
                .value(row);
            if relations.value(row) == "located_in" {
                located_in.push((id, rules.value(row).to_string()));
                continue;
            }
            let r#type = get("type")?
                .as_any()
                .downcast_ref::<StringArray>()
                .context("'type' is not a string")?
                .value(row)
                .to_string();
            let wkb = osm_geometry.value(row);
            let is_polygon = matches!(
                wkb::reader::read_wkb(wkb)?.to_geometry(),
                geo::Geometry::Polygon(_)
            );
            let tags = get("tags")?
                .as_any()
                .downcast_ref::<MapArray>()
                .context("'tags' is not a map")?
                .value(row);
            let keys = tags
                .column_by_name("key")
                .context("map has no 'key' field")?
                .as_any()
                .downcast_ref::<StringArray>()
                .context("map keys are not strings")?;
            let values = tags
                .column_by_name("value")
                .context("map has no 'value' field")?
                .as_any()
                .downcast_ref::<StringArray>()
                .context("map values are not strings")?;
            let shop = (0..keys.len())
                .find(|&i| keys.value(i) == "shop")
                .map(|i| values.value(i).to_string());

            let modified = get_child_struct(osm, "modified")?;
            let version = modified
                .column_by_name("version")
                .context("modified has no 'version' field")?
                .as_any()
                .downcast_ref::<UInt32Array>()
                .context("'version' is not UInt32")?
                .value(row);
            let modified_timestamp_millis = modified
                .column_by_name("timestamp")
                .context("modified has no 'timestamp' field")?
                .as_any()
                .downcast_ref::<TimestampMillisecondArray>()
                .context("'timestamp' is not a millisecond timestamp")?
                .value(row);

            let way_members_count = osm
                .column_by_name("way_members")
                .context("missing 'way_members' field")?
                .as_any()
                .downcast_ref::<ListArray>()
                .context("'way_members' is not a list")?
                .value(row)
                .len();

            let fetched = get_child_struct(atp, "fetched")?;
            let atp_spider = fetched
                .column_by_name("spider")
                .context("fetched has no 'spider' field")?
                .as_any()
                .downcast_ref::<StringArray>()
                .context("'spider' is not a string")?
                .value(row)
                .to_string();
            let atp_fetched_millis = fetched
                .column_by_name("timestamp")
                .context("fetched has no 'timestamp' field")?
                .as_any()
                .downcast_ref::<TimestampMillisecondArray>()
                .context("'timestamp' is not a millisecond timestamp")?
                .value(row);
            let source_uris = fetched
                .column_by_name("source_uri")
                .context("fetched has no 'source_uri' field")?
                .as_any()
                .downcast_ref::<StringArray>()
                .context("'source_uri' is not a string")?;
            let atp_source_uri = source_uris
                .is_valid(row)
                .then(|| source_uris.value(row).to_string());

            matched.push(ConflatedOsmSide {
                id,
                r#type,
                shop,
                is_polygon,
                version,
                modified_timestamp_millis,
                way_members_count,
                atp_spider,
                atp_fetched_millis,
                atp_source_uri,
            });
        }
    }

    assert_eq!(
        total_rows, 9,
        "expected 9 conflated rows (matched + unmatched + deletion candidate)"
    );
    // A second Denner in OSM, about 1.6 km from the one that the Denner
    // spider matched, that the spider doesn't list.
    assert_eq!(
        deletion_candidates,
        vec![(
            13426824598,
            "deletion_candidate".to_string(),
            "wikidata".to_string()
        )]
    );
    // An ATP feature that OSM lacks, inside the Einkaufszentrum
    // Zugerland, way/25432556; see
    // https://github.com/brawer/osmdiffs/issues/1067.
    assert_eq!(located_in, vec![(25432556, "mall".to_string())]);
    assert_eq!(
        matched.len(),
        3,
        "expected 3 ATP features matched to an OSM feature"
    );

    // (osm_id, shop, version, modified timestamp (Unix seconds -- OSM's
    // own edit timestamps never carry sub-second precision), way_members
    // count, atp spider, atp fetched (Unix *milliseconds* -- unlike
    // modified, AllThePlaces' own spider:collection_time does carry
    // sub-second precision, e.g. Denner's below is really
    // ...952.804399 in the source GeoJSON, so this pins genuine
    // sub-second digits, not just a round number)) -- pinned via a real
    // run's output, cross-checked with DuckDB against the fixture data
    // directly, not just re-derived from this same code.
    for (osm_id, expected_shop, version, ts_secs, way_members, spider, fetched_millis) in [
        (
            608979139,
            "coffee",
            3,
            1674832913,
            5,
            "tchibo",
            1780317635860,
        ), // Tchibo
        (
            737021556,
            "electronics",
            10,
            1740858960,
            7,
            "mediamarkt",
            1779653420273,
        ), // MediaMarkt
        (
            737021557,
            "supermarket",
            5,
            1740858960,
            5,
            "denner_ch",
            1780209952804,
        ), // Denner
    ] {
        let row = matched
            .iter()
            .find(|r| r.id == osm_id)
            .unwrap_or_else(|| panic!("expected a conflated row for OSM way/{osm_id}"));
        assert_eq!(row.r#type, "way");
        assert_eq!(row.shop.as_deref(), Some(expected_shop));
        assert!(
            row.is_polygon,
            "expected way/{osm_id} to carry real polygon geometry, not a synthetic point"
        );
        assert_eq!(row.version, version, "way/{osm_id} osm.modified.version");
        assert_eq!(
            row.modified_timestamp_millis,
            ts_secs * 1000,
            "way/{osm_id} osm.modified.timestamp"
        );
        assert_eq!(
            row.way_members_count, way_members,
            "way/{osm_id} osm.way_members length"
        );
        assert_eq!(row.atp_spider, spider, "way/{osm_id} atp.fetched.spider");
        assert_eq!(
            row.atp_fetched_millis, fetched_millis,
            "way/{osm_id} atp.fetched.timestamp"
        );
        // AllThePlaces' `@source_uri`, as the spider gives it: a store
        // page for MediaMarkt, an API for the others.
        let source_uri = row.atp_source_uri.as_deref().unwrap_or_default();
        let expected_prefix = match spider {
            "tchibo" => "https://www.tchibo.de/service/storefinder/api/",
            "mediamarkt" => "https://www.mediamarkt.ch/de/store/steinhausen-zugerland-6198",
            _ => "https://www.denner.ch/api/store/list",
        };
        assert!(
            source_uri.starts_with(expected_prefix),
            "way/{osm_id} atp.fetched.source_uri: {source_uri:?}"
        );
    }

    Ok(())
}

/// Checks `make_edits`'s output against the fixture data: the three
/// matched shops each get one contact tag that OSM lacks.
fn assert_edits_parquet(path: &Path) -> Result<()> {
    use arrow::array::{Array, ListArray, RecordBatch, StringArray, StructArray, UInt64Array};
    use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

    let builder = ParquetRecordBatchReaderBuilder::try_new(std::fs::File::open(path)?)?;
    let metadata: BTreeMap<String, Option<String>> = builder
        .metadata()
        .file_metadata()
        .key_value_metadata()
        .into_iter()
        .flatten()
        .map(|kv| (kv.key.clone(), kv.value.clone()))
        .collect();
    assert_eq!(
        metadata.get("format_status").cloned().flatten().as_deref(),
        Some("experimental")
    );
    assert!(metadata.contains_key("org.cyclonedx.bom"));
    let mut edits = Vec::new();
    for batch in builder.build()? {
        let batch: RecordBatch = batch?;
        let column = |name: &str| batch.column_by_name(name).expect(name).clone();
        let action = column("action");
        let action = action.as_any().downcast_ref::<StringArray>().unwrap();
        let osm = column("osm");
        let osm = osm.as_any().downcast_ref::<StructArray>().unwrap();
        let ids = osm.column_by_name("id").unwrap();
        let ids = ids.as_any().downcast_ref::<UInt64Array>().unwrap();
        let changes = column("changes");
        let changes = changes.as_any().downcast_ref::<ListArray>().unwrap();
        for row in 0..batch.num_rows() {
            let change = changes.value(row);
            let change = change.as_any().downcast_ref::<StructArray>().unwrap();
            let strings = |name: &str| -> Vec<Option<String>> {
                let c = change.column_by_name(name).unwrap();
                let c = c.as_any().downcast_ref::<StringArray>().unwrap();
                (0..c.len())
                    .map(|i| c.is_valid(i).then(|| c.value(i).to_string()))
                    .collect()
            };
            edits.push((
                action.value(row).to_string(),
                ids.value(row),
                strings("key"),
                strings("old"),
                strings("new"),
            ));
        }
    }
    assert_eq!(edits.len(), 3, "{edits:#?}");
    let media_markt = edits
        .iter()
        .find(|e| e.1 == 737021556)
        .expect("an edit of MediaMarkt, way/737021556");
    assert_eq!(media_markt.0, "modify");
    assert_eq!(media_markt.2, [Some("phone".to_string())]);
    assert_eq!(media_markt.3, [None]);
    assert_eq!(media_markt.4, [Some("+41 848 544 455".to_string())]);
    Ok(())
}

/// Checks `extract_conflated_layers`'s output layers against the
/// same fixture data `assert_conflated_parquet` checks: 3 matched + 5
/// unmatched ATP features and one deletion candidate, a Denner in OSM
/// that the Denner spider doesn't list. Two of the unmatched are
/// Winterthur benches that the Zugerland extract can't match (see
/// `assert_conflated_parquet`'s own "expected 9 conflated rows" /
/// "expected 3 ATP features matched" assertions above). The overview layers are deliberately minimal
/// (no tags); the detail layers carry the full ATP tag set and a few
/// OSM tags, keyed back to the overview by `fid`.
/// One overview point per edit in `edits.parquet`, with few
/// properties, and one detail point per edit with everything a mapper
/// needs, plus `link` lines.
/// Checks `details.zip`: that a ZIP reader accepts it and finds every
/// entry's CRC-32 right, that `unzip -t` does too where it is
/// installed, and that the blocks the step reports (in
/// `details.blocks`: per block, its first `fid`, offset and length,
/// little-endian) inflate as raw deflate to the blocks with every row
/// of `conflated.parquet` and every edit of `edits.parquet`.
fn assert_details(workdir: &Path) -> Result<()> {
    use arrow::array::{Array, ListArray, StringArray, StructArray, UInt64Array};
    use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
    use std::io::Read;

    let zip = std::fs::read(workdir.join("details.zip"))?;
    let archive = piz::ZipArchive::new(&zip)?;
    let mut names = Vec::new();
    for entry in archive.entries() {
        let mut text = String::new();
        archive.read(entry)?.read_to_string(&mut text)?;
        let name = entry.path.as_str().to_string();
        let first: u64 = name.strip_suffix(".jsonl").context("name")?.parse()?;
        assert_eq!(name.len(), "0000000000.jsonl".len(), "{name}");
        let line = text.lines().next().context("empty entry")?;
        let record: serde_json::Value = serde_json::from_str(line)?;
        assert_eq!(record["fid"], first, "{name} starts with another row");
        names.push(name);
    }
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted, "entries not in fid order");
    if let std::result::Result::Ok(output) = std::process::Command::new("unzip")
        .arg("-t")
        .arg(workdir.join("details.zip"))
        .output()
    {
        assert!(
            output.status.success(),
            "unzip -t: {}",
            String::from_utf8_lossy(&output.stdout)
        );
    }

    let blocks: Vec<(u64, usize, usize)> = std::fs::read(workdir.join("details.blocks"))?
        .as_chunks::<20>()
        .0
        .iter()
        .map(|b| {
            let u64_at = |at: usize| u64::from_le_bytes(b[at..at + 8].try_into().unwrap());
            let len = u32::from_le_bytes(b[16..20].try_into().unwrap());
            (u64_at(0), u64_at(8) as usize, len as usize)
        })
        .collect();
    assert_eq!(blocks.len(), names.len());
    let block_of = |fid: u64| -> Result<Vec<serde_json::Value>> {
        let i = blocks.partition_point(|&(first, _, _)| first <= fid) - 1;
        let (_, offset, len) = blocks[i];
        let mut text = String::new();
        flate2::read::DeflateDecoder::new(&zip[offset..offset + len]).read_to_string(&mut text)?;
        text.lines()
            .map(|line| Ok(serde_json::from_str(line)?))
            .collect()
    };

    let file = std::fs::File::open(workdir.join("conflated.parquet"))?;
    let num_rows = ParquetRecordBatchReaderBuilder::try_new(file)?
        .metadata()
        .file_metadata()
        .num_rows() as u64;
    assert!(num_rows > 0);
    let (mut with_atp, mut with_osm, mut with_shape, mut with_no_edit) = (0, 0, 0, 0);
    for fid in 0..num_rows {
        let records = block_of(fid)?;
        let record = records
            .iter()
            .find(|r| r["fid"] == fid)
            .with_context(|| format!("row {fid} not in its block"))?;
        let relation = record["match"]["relation"].as_str().context("relation")?;
        assert!(
            ["same", "located_in", "missing_in_osm", "deletion_candidate"].contains(&relation),
            "{record}"
        );
        if record.get("atp").is_none() {
            assert!(record.get("no_edit").is_none(), "{record}");
        }
        if let Some(atp) = record.get("atp") {
            with_atp += 1;
            assert!(
                atp["spider"].is_string() && atp["tags"].is_object(),
                "{record}"
            );
            let fetched = atp["fetched"].as_str().context("fetched")?;
            assert_eq!(fetched.len(), "2026-12-09".len(), "{record}");
        }
        if let Some(no_edit) = record.get("no_edit") {
            with_no_edit += 1;
            assert!(no_edit["code"].is_string(), "{record}");
        }
        if let Some(osm) = record.get("osm") {
            with_osm += 1;
            assert!(osm["id"].is_u64() && osm["version"].is_u64(), "{record}");
            if let Some(shape) = osm.get("shape") {
                with_shape += 1;
                assert_ne!(osm["type"], "node", "{record}");
                assert!(shape.to_string().len() <= 2048, "{record}");
                assert!(shape["coordinates"].is_array(), "{record}");
            }
        }
    }
    assert!(with_atp > 0 && with_osm > 0 && with_shape > 0 && with_no_edit > 0);

    let file = std::fs::File::open(workdir.join("edits.parquet"))?;
    let mut num_edits = 0;
    for batch in ParquetRecordBatchReaderBuilder::try_new(file)?.build()? {
        let batch = batch?;
        let ids = batch
            .column_by_name("id")
            .and_then(|c| c.as_any().downcast_ref::<StringArray>())
            .context("id")?;
        let sources = batch
            .column_by_name("sources")
            .and_then(|c| c.as_any().downcast_ref::<ListArray>())
            .context("sources")?;
        for row in 0..batch.num_rows() {
            let row_sources = sources.value(row);
            let fids: Vec<u64> = row_sources
                .as_any()
                .downcast_ref::<StructArray>()
                .and_then(|s| s.column_by_name("fid"))
                .and_then(|c| c.as_any().downcast_ref::<UInt64Array>())
                .context("sources.fid")?
                .values()
                .to_vec();
            let first = *fids.iter().min().context("no sources")?;
            let records = block_of(first)?;
            let id = ids.value(row);
            let record = records
                .iter()
                .find(|r| r["edit"]["id"] == id)
                .with_context(|| format!("edit {id} not in the block of row {first}"))?;
            assert_eq!(record["fid"], first, "{record}");
            assert_eq!(
                record["edit"]["sources"],
                serde_json::json!(fids),
                "{record}"
            );
            assert!(record["edit"]["proposed"].is_array(), "{record}");
            // A source of an edit led to one, so it says no reason why not.
            for r in records
                .iter()
                .filter(|r| fids.contains(&r["fid"].as_u64().unwrap()))
            {
                assert!(r.get("no_edit").is_none(), "{r}");
            }
            for fid in &fids {
                assert!(
                    records.iter().any(|r| r["fid"] == *fid),
                    "source {fid} of edit {id} not in its block"
                );
            }
            num_edits += 1;
        }
    }
    assert!(num_edits > 0);
    Ok(())
}

/// The records of the block of `details.zip` (`zip`) that a feature
/// with `properties` points to with `detail_offset` and
/// `detail_length`, inflated as raw deflate, the way the webapp reads
/// them after a click (#1322).
fn detail_block(zip: &[u8], properties: &serde_json::Value) -> Result<Vec<serde_json::Value>> {
    use std::io::Read;
    let offset = properties["detail_offset"]
        .as_u64()
        .with_context(|| format!("no detail_offset: {properties}"))? as usize;
    let len = properties["detail_length"]
        .as_u64()
        .with_context(|| format!("no detail_length: {properties}"))? as usize;
    let mut text = String::new();
    flate2::read::DeflateDecoder::new(&zip[offset..offset + len]).read_to_string(&mut text)?;
    text.lines()
        .map(|line| Ok(serde_json::from_str(line)?))
        .collect()
}

/// Checks that `properties` (of an edit, with `id`, or of a context
/// point, with `fid`) point to the block of `details.zip` (`zip`) that
/// has the edit or the row.
fn assert_points_to_detail(zip: &[u8], properties: &serde_json::Value) -> Result<()> {
    let records = detail_block(zip, properties)?;
    let found = if let Some(id) = properties.get("id") {
        records.iter().any(|r| r["edit"]["id"] == *id)
    } else {
        records.iter().any(|r| r["fid"] == properties["fid"])
    };
    assert!(found, "not in the block it points to: {properties}");
    Ok(())
}

/// Checks `edits-by-key.zip` the way the webapp reads it: `index.json`
/// from the local header at the start of the file, and each key's
/// deflated data at the offset the index gives. A spider's key has its
/// edits, then its context points; the fixture has no key large
/// enough for tiles.
fn assert_edits_by_key(workdir: &Path) -> Result<()> {
    use std::io::Read;
    let zip = std::fs::read(workdir.join("edits-by-key.zip"))?;
    let details = std::fs::read(workdir.join("details.zip"))?;
    let u16_at = |at: usize| usize::from(u16::from_le_bytes([zip[at], zip[at + 1]]));
    let u32_at = |at: usize| u32::from_le_bytes(zip[at..at + 4].try_into().unwrap()) as usize;
    let inflate = |data: &[u8]| -> Result<serde_json::Value> {
        let mut out = Vec::new();
        flate2::read::DeflateDecoder::new(data).read_to_end(&mut out)?;
        Ok(serde_json::from_slice(&out)?)
    };
    assert_eq!(u32_at(0), 0x0403_4b50, "not a ZIP");
    assert_eq!(&zip[30..30 + u16_at(26)], b"index.json");
    let start = 30 + u16_at(26) + u16_at(28);
    let index = inflate(&zip[start..start + u32_at(18)])?;

    let mut edits_in_spiders = std::collections::BTreeSet::new();
    let mut num_context = 0;
    let mut wikidata_context = Vec::new();
    let mut spider_deletions = Vec::new();
    for (kind, keys) in index.as_object().context("index")? {
        for (key, entry) in keys.as_object().context("keys")? {
            let offset = entry["offset"].as_u64().context("offset")? as usize;
            let len = entry["length"].as_u64().context("length")? as usize;
            let collection =
                inflate(&zip[offset..offset + len]).with_context(|| format!("{kind}/{key}"))?;
            assert_eq!(collection["type"], "FeatureCollection");
            let features = collection["features"].as_array().context("features")?;
            assert_eq!(entry["format"], "geojson", "{kind}/{key}");
            let num_key_edits = entry["edits"].as_u64().context("edits")?;
            let num_key_context = entry["context"].as_u64().unwrap_or(0);
            // A Wikidata ID has `context` only for its deletion
            // candidates.
            assert_eq!(
                entry.get("context").is_some(),
                kind == "spider" || num_key_context > 0,
                "{kind}/{key}"
            );
            assert_eq!(
                features.len() as u64,
                num_key_edits + num_key_context,
                "{kind}/{key}"
            );
            if kind == "spider" {
                num_context += num_key_context;
            }
            assert!(entry.get("bbox").is_none(), "{entry}");
            let mut south = f64::INFINITY;
            let mut north = f64::NEG_INFINITY;
            for (i, f) in features.iter().enumerate() {
                let is_edit = (i as u64) < num_key_edits;
                let mut props: Vec<&str> = f["properties"]
                    .as_object()
                    .context("properties")?
                    .keys()
                    .map(String::as_str)
                    .collect();
                props.sort();
                let expected: &[&str] = if is_edit {
                    &[
                        "action",
                        "class",
                        "detail_length",
                        "detail_offset",
                        "icon",
                        "id",
                        "importance",
                        "topics",
                    ]
                } else if kind == "wikidata" {
                    // Only deletion candidates, which have no reason.
                    assert_eq!(f["properties"]["kind"], "deletion_candidate", "{f}");
                    wikidata_context.push(key.clone());
                    &[
                        "class",
                        "detail_length",
                        "detail_offset",
                        "fid",
                        "importance",
                        "kind",
                    ]
                } else if f["properties"]["kind"] == "deletion_candidate" {
                    spider_deletions.push(key.clone());
                    &[
                        "class",
                        "detail_length",
                        "detail_offset",
                        "fid",
                        "importance",
                        "kind",
                    ]
                } else {
                    &[
                        "class",
                        "detail_length",
                        "detail_offset",
                        "fid",
                        "importance",
                        "kind",
                        "reason",
                    ]
                };
                assert_eq!(props, expected, "{f}");
                assert_points_to_detail(&details, &f["properties"])?;
                let [x, y] = [0, 1].map(|i| f["geometry"]["coordinates"][i].as_f64().unwrap());
                let bbox = &collection["bbox"];
                assert!(bbox[0].as_f64().unwrap() <= x && x <= bbox[2].as_f64().unwrap());
                assert!(bbox[1].as_f64().unwrap() <= y && y <= bbox[3].as_f64().unwrap());
                (south, north) = (south.min(y), north.max(y));
                if kind == "spider" && is_edit {
                    edits_in_spiders.insert(f["properties"]["id"].as_str().unwrap().to_string());
                }
            }
            // The box is tight in latitude, not stretched to the equator.
            assert_eq!(
                [
                    collection["bbox"][1].as_f64(),
                    collection["bbox"][3].as_f64()
                ],
                [Some(south), Some(north)],
                "{kind}/{key}"
            );
        }
    }
    // Every edit has a source, so every edit is in a spider's key.
    let num_edits = {
        use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
        let file = std::fs::File::open(workdir.join("edits.parquet"))?;
        ParquetRecordBatchReaderBuilder::try_new(file)?
            .metadata()
            .file_metadata()
            .num_rows() as usize
    };
    assert_eq!(edits_in_spiders.len(), num_edits);
    // Every context point is in the key of each of its spiders.
    let num_context_points = std::fs::read_to_string(workdir.join("edits-context-detail.jsonl"))?
        .lines()
        .map(|line| -> Result<u64> {
            let feature: serde_json::Value = serde_json::from_str(line)?;
            Ok(feature["properties"]["spider"]
                .as_str()
                .map_or(0, |s| s.split(';').count() as u64))
        })
        .sum::<Result<u64>>()?;
    assert!(num_context_points > 0);
    assert_eq!(num_context, num_context_points);
    // The deletion candidate is in the key of the spider that lacks it.
    assert_eq!(spider_deletions, ["denner_ch"]);
    // The deletion candidate is in the key of its brand's Wikidata ID.
    let deletion_wikidata = context_wikidata(workdir)?;
    assert!(!deletion_wikidata.is_empty());
    assert_eq!(wikidata_context, deletion_wikidata);
    assert!(
        !index["wikidata"]
            .as_object()
            .context("wikidata")?
            .is_empty(),
        "{index}"
    );
    // Wikidata IDs have names, from OSM or AllThePlaces.
    assert!(
        index["wikidata"]
            .as_object()
            .context("wikidata")?
            .values()
            .any(|key| key["name"].is_string()),
        "{index}"
    );
    // Spiders have names too: from the attribution in their dataset
    // attributes, or else from the one brand of all their features.
    let spider_name = |spider: &str| index["spider"][spider]["name"].as_str();
    assert_eq!(
        spider_name("winterthur_ch"),
        Some("City of Winterthur"),
        "{index}"
    );
    assert_eq!(spider_name("denner_ch"), Some("Denner"), "{index}");
    // Dated with the pipeline's anchor timestamp, not 1980.
    let dos_date = u16_at(12);
    assert!(dos_date >> 9 > 0, "DOS date {dos_date:#x}");
    Ok(())
}

fn assert_edits_tile_layers(workdir: &Path) -> Result<()> {
    let read_features = |name: &str| -> Result<Vec<serde_json::Value>> {
        let path = workdir.join(name);
        let content =
            std::fs::read_to_string(&path).with_context(|| format!("could not read {path:?}"))?;
        content
            .lines()
            .map(|line| Ok(serde_json::from_str(line)?))
            .collect()
    };
    let num_edits = {
        use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
        let file = std::fs::File::open(workdir.join("edits.parquet"))?;
        ParquetRecordBatchReaderBuilder::try_new(file)?
            .metadata()
            .file_metadata()
            .num_rows() as usize
    };
    assert!(num_edits > 0);

    let overview = read_features("edits.jsonl")?;
    assert_eq!(overview.len(), num_edits);

    // The edit count cells count every edit once at each zoom of the
    // overview, by class, so that a map can count the edits in view
    // where the overview is thinned out.
    let edit_count_cells = read_features("edit-count-cells.jsonl")?;
    let mut by_class = std::collections::BTreeMap::<String, u64>::new();
    for feature in &overview {
        let class = feature["properties"]["class"].as_str().context("class")?;
        let class = if class.is_empty() { "other" } else { class };
        *by_class.entry(class.to_string()).or_default() += 1;
    }
    for zoom in 0..=12u64 {
        let mut counted = std::collections::BTreeMap::<String, u64>::new();
        for feature in edit_count_cells
            .iter()
            .filter(|f| f["properties"]["z"] == zoom)
        {
            assert_eq!(feature["geometry"]["type"], "Point", "{feature}");
            for (key, value) in feature["properties"].as_object().context("properties")? {
                if key != "z" {
                    *counted.entry(key.clone()).or_default() += value.as_u64().context("count")?;
                }
            }
        }
        assert_eq!(counted, by_class, "zoom {zoom}");
    }
    for feature in &overview {
        assert_eq!(feature["geometry"]["type"], "Point", "{feature}");
        let mut keys: Vec<&str> = feature["properties"]
            .as_object()
            .context("properties")?
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort();
        assert_eq!(
            keys,
            ["action", "class", "icon", "importance", "topic"],
            "{feature}"
        );
        // Every edit in the test data matches a preset, so it has a class.
        let class = feature["properties"]["class"].as_str().unwrap_or_default();
        assert!(
            [
                "food",
                "shopping",
                "lodging",
                "health",
                "leisure",
                "services",
                "infrastructure",
                "tree"
            ]
            .contains(&class),
            "{feature}"
        );
    }
    // Icons from the id-tagging-schema presets in tests/test_data, such
    // as `maki-grocery` for a supermarket; only Maki and Temaki ones.
    let icons: BTreeMap<&str, usize> = overview.iter().fold(BTreeMap::new(), |mut m, f| {
        *m.entry(f["properties"]["icon"].as_str().unwrap_or_default())
            .or_default() += 1;
        m
    });
    assert!(
        icons.keys().any(|icon| icon.starts_with("maki-")),
        "{icons:?}"
    );
    for icon in icons.keys() {
        assert!(
            icon.is_empty() || icon.starts_with("maki-") || icon.starts_with("temaki-"),
            "{icons:?}"
        );
    }

    let details = std::fs::read(workdir.join("details.zip"))?;
    let detail = read_features("edits-detail.jsonl")?;
    let conflated_spiders = conflated_spiders(&workdir.join("conflated.parquet"))?;
    let (points, links): (Vec<_>, Vec<_>) = detail
        .iter()
        .partition(|f| f["properties"].get("part").is_none());
    assert_eq!(points.len(), num_edits);
    for link in &links {
        assert_eq!(link["properties"]["part"], "link", "{link}");
        assert_eq!(link["geometry"]["type"], "LineString", "{link}");
        assert!(link["properties"].get("detail_offset").is_none(), "{link}");
    }
    for point in &points {
        let props = &point["properties"];
        assert_eq!(point["geometry"]["type"], "Point", "{point}");
        assert!(props["id"].is_string(), "{props}");
        // A click fetches the block with the edit in one request.
        assert_points_to_detail(&details, props)?;
        let changes: serde_json::Value =
            serde_json::from_str(props["changes"].as_str().context("changes")?)?;
        assert!(
            !changes.as_array().context("changes")?.is_empty(),
            "{props}"
        );
        let sources: serde_json::Value =
            serde_json::from_str(props["sources"].as_str().context("sources")?)?;
        assert!(sources[0]["spider"].is_string(), "{props}");
        // No spider in the fixtures has Google camera positions, so no
        // source was matched at a corrected position.
        for source in sources.as_array().context("sources")? {
            assert!(source.get("position").is_none(), "{source}");
            assert!(source.get("position_shift_deg").is_none(), "{source}");
            // `fid` is the source's row in conflated.parquet.
            let fid = source["fid"].as_u64().context("fid")? as usize;
            assert_eq!(
                conflated_spiders.get(fid).cloned().flatten().as_deref(),
                source["spider"].as_str(),
                "{source}"
            );
        }
        match props["action"].as_str() {
            Some("modify") => assert!(props["osm:version"].is_u64(), "{props}"),
            Some("create") => {
                assert!(props.get("osm:id").is_none(), "{props}");
                // Every create is named, after the place or its brand.
                assert!(props["name"].is_string(), "{props}");
            }
            other => panic!("unexpected action {other:?}"),
        }
        if let Some(name) = props.get("name") {
            assert!(!name.as_str().context("name")?.is_empty(), "{props}");
        }
    }

    // The `context` layer: what led to no edit. In the fixtures, the
    // Misenso and Winterthur spiders lost features since the previous
    // week, so the edits step leaves them out; the other matches each
    // got a modify, so they aren't here. The second Denner, which the
    // Denner spider doesn't list, is a deletion candidate.
    let context = read_features("edits-context.jsonl")?;
    let (context_detail, context_links): (Vec<_>, Vec<_>) =
        read_features("edits-context-detail.jsonl")?
            .into_iter()
            .partition(|f| f["properties"].get("part").is_none());
    assert_eq!(context.len(), context_detail.len());
    assert_eq!(context.len(), 6, "{context_detail:#?}");
    for feature in &context {
        assert_eq!(feature["geometry"]["type"], "Point", "{feature}");
        let mut keys: Vec<&str> = feature["properties"]
            .as_object()
            .context("properties")?
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort();
        assert_eq!(keys, ["class", "importance", "kind"], "{feature}");
    }
    // The matched Misenso shop is drawn at its host, so a line leads
    // there from where AllThePlaces put it, as for an edit.
    assert_eq!(context_links.len(), 1, "{context_links:#?}");
    for link in &context_links {
        assert_eq!(link["geometry"]["type"], "LineString", "{link}");
        let props = &link["properties"];
        let mut keys: Vec<&str> = props
            .as_object()
            .context("properties")?
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort();
        assert_eq!(keys, ["fid", "kind", "part"], "{link}");
        assert_eq!(props["kind"], "matched", "{link}");
        assert_eq!(props["part"], "link", "{link}");
        let point = context_detail
            .iter()
            .find(|f| f["properties"]["fid"] == props["fid"])
            .context("a point for the link")?;
        // The line ends at the point.
        assert_eq!(
            link["geometry"]["coordinates"][1], point["geometry"]["coordinates"],
            "{link}"
        );
    }
    let mut kinds = BTreeMap::new();
    for feature in &context_detail {
        let props = &feature["properties"];
        assert!(props["fid"].is_u64(), "{props}");
        assert_points_to_detail(&details, props)?;
        // `details.zip` says why there's no edit, as the tiles do
        // (#1335); a deletion candidate has no reason yet.
        let record = detail_block(&details, props)?
            .into_iter()
            .find(|r| r["fid"] == props["fid"])
            .context("the point's record")?;
        match props.get("reason") {
            Some(reason) => {
                assert_eq!(record["no_edit"]["code"], *reason, "{record}");
                // Only `similar_nearby`, which the fixture lacks, has
                // params.
                assert_ne!(reason, "similar_nearby", "{record}");
                assert_eq!(
                    record["no_edit"]["params"],
                    serde_json::json!([]),
                    "{record}"
                );
            }
            None => assert!(record.get("no_edit").is_none(), "{record}"),
        }
        // No position in the fixtures was corrected.
        assert!(props.get("position").is_none(), "{props}");
        assert!(props.get("position_shift_deg").is_none(), "{props}");
        assert!(props["class"].is_string(), "{props}");
        let kind = props["kind"].as_str().context("kind")?;
        *kinds.entry(kind.to_string()).or_insert(0) += 1;
        if kind == "deletion_candidate" {
            // At the OpenStreetMap node, with the rule that flagged it,
            // and no AllThePlaces side.
            assert_eq!(props["osm:type"], "node", "{props}");
            assert_eq!(props["osm:id"], 13426824598_u64, "{props}");
            assert_eq!(props["osm:version"], 1, "{props}");
            assert_eq!(props["osm:name"], "Denner", "{props}");
            assert_eq!(props["rule"], "wikidata", "{props}");
            assert_eq!(props["local_share"], 0.5, "{props}");
            // Its brand's Wikidata ID, and the spider that lists the
            // brand's other shops but not this one: its keys in
            // `edits-by-key.zip`.
            assert!(props["wikidata"].is_string(), "{props}");
            assert_eq!(props["spider"], "denner_ch", "{props}");
            assert_eq!(props["class"], "shopping", "{props}");
            assert!(props["icon"].is_string(), "{props}");
            for key in ["reason", "relation", "fetched"] {
                assert!(props.get(key).is_none(), "{props}");
            }
            assert!(
                !props
                    .as_object()
                    .context("properties")?
                    .keys()
                    .any(|k| k.starts_with("atp:")),
                "{props}"
            );
            continue;
        }
        assert_eq!(props["reason"], "unhealthy_spider", "{props}");
        assert!(props["spider"].is_string(), "{props}");
        // Only the AllThePlaces tags that label the point; a viewer
        // finds the others in `conflated.pmtiles` by `fid`.
        for key in props.as_object().context("properties")?.keys() {
            if let Some(tag) = key.strip_prefix("atp:") {
                assert!(["name", "brand"].contains(&tag), "{props}");
            }
        }
        match kind {
            // The Misenso shop inside its host: drawn at the host, a
            // modify that the edits step left out.
            "matched" => {
                assert_eq!(props["relation"], "located_in", "{props}");
                assert_eq!(props["osm:type"], "way", "{props}");
                assert_eq!(props["osm:id"], 25432556, "{props}");
                assert!(props["osm:version"].is_u64(), "{props}");
            }
            "unmatched" => {
                assert_eq!(props["relation"], "missing_in_osm", "{props}");
                assert!(props.get("osm:id").is_none(), "{props}");
            }
            other => panic!("unexpected kind {other}"),
        }
    }
    assert_eq!(
        kinds,
        BTreeMap::from([
            ("deletion_candidate".to_string(), 1),
            ("matched".to_string(), 1),
            ("unmatched".to_string(), 4)
        ])
    );
    Ok(())
}

fn assert_conflated_tile_layers(workdir: &Path) -> Result<()> {
    let read_features = |name: &str| -> Result<Vec<serde_json::Value>> {
        let path = workdir.join(name);
        let content =
            std::fs::read_to_string(&path).with_context(|| format!("could not read {path:?}"))?;
        content
            .lines()
            .map(|line| Ok(serde_json::from_str(line)?))
            .collect()
    };

    let overview_matched = read_features("matched.jsonl")?;
    let overview_unmatched = read_features("unmatched.jsonl")?;
    let detail_matched = read_features("matched-detail.jsonl")?;
    let detail_unmatched = read_features("unmatched-detail.jsonl")?;
    // The second Denner, which the Denner spider doesn't list: the OSM
    // node, with the rule that flagged it, at every zoom.
    let overview_deletion = read_features("deletion-candidates.jsonl")?;
    let detail_deletion = read_features("deletion-candidates-detail.jsonl")?;
    assert_eq!(overview_deletion.len(), 1, "{overview_deletion:#?}");
    assert_eq!(detail_deletion.len(), 1, "{detail_deletion:#?}");
    for feature in overview_deletion.iter().chain(&detail_deletion) {
        let props = &feature["properties"];
        assert_eq!(feature["geometry"]["type"], "Point");
        assert_eq!(props["relation"], "deletion_candidate");
        assert_eq!(props["rule"], "wikidata");
        assert_eq!(props["osm:type"], "node");
        assert_eq!(props["osm:id"], 13426824598_u64);
        assert!(props.get("spider").is_none(), "{feature}");
    }
    let overview = &overview_deletion[0]["properties"];
    assert!(overview.get("osm:brand").is_none(), "{overview}");
    assert!(overview.get("fid").is_none(), "{overview}");
    assert!(overview["importance"].is_f64(), "{overview}");
    let detail = &detail_deletion[0]["properties"];
    assert_eq!(detail["part"], "osm");
    // Only the name and the kind of place: the web app fetches the
    // other tags from the OSM API (#1026).
    assert_eq!(detail["osm:name"], "Denner");
    assert_eq!(detail["osm:shop"], "supermarket");
    assert_eq!(detail["osm:version"], 1);
    assert!(detail.get("osm:brand").is_none(), "{detail}");
    assert!(detail["fid"].is_u64(), "{detail}");
    // One matched Denner and this one, within the radius.
    assert_eq!(detail["local_share"], 0.5);

    // The spider cells count every conflated row once at each zoom, so
    // a map filtered to one spider can show all of it at coarse zooms.
    let spider_cells = read_features("spider-cells.jsonl")?;
    for zoom in 0..=8 {
        let at_zoom = || {
            spider_cells
                .iter()
                .filter(move |f| f["properties"]["z"] == zoom)
        };
        let sum = |key: &str| -> u64 {
            at_zoom()
                .map(|f| f["properties"][key].as_u64().expect(key))
                .sum()
        };
        // One of the unmatched is `located_in` the Zugerland mall.
        assert_eq!(
            (
                sum("n"),
                sum("same"),
                sum("missing_in_osm"),
                sum("located_in")
            ),
            (8, 3, 4, 1)
        );
        // At z0, each of the five spiders with rows has one cell.
        if zoom == 0 {
            assert_eq!(at_zoom().count(), 5, "{spider_cells:#?}");
        }
    }
    assert_eq!(
        overview_matched.len(),
        3,
        "expected 3 overview-matched features, got:\n{overview_matched:#?}"
    );
    assert_eq!(
        overview_unmatched.len(),
        5,
        "expected 5 overview-unmatched features, got:\n{overview_unmatched:#?}"
    );

    // Overview features are minimal: spider + matched, plus
    // osm:type/osm:id when matched, and *no* tags and *no* fid (every
    // low-zoom byte counts).
    for feature in overview_matched.iter().chain(&overview_unmatched) {
        assert_eq!(feature["type"], "Feature");
        assert!(
            feature["properties"].get("fid").is_none(),
            "overview feature must not carry fid: {feature}"
        );
        assert!(
            feature["properties"]["spider"].is_string(),
            "overview feature has no spider: {feature}"
        );
        let taglike: Vec<&String> = feature["properties"]
            .as_object()
            .expect("properties should be an object")
            .keys()
            .filter(|k| {
                (k.starts_with("atp:") || k.starts_with("osm:"))
                    && k.as_str() != "osm:type"
                    && k.as_str() != "osm:id"
            })
            .collect();
        assert!(
            taglike.is_empty(),
            "overview feature must carry no tags, found {taglike:?}: {feature}"
        );
    }
    for feature in &overview_matched {
        assert_eq!(feature["properties"]["relation"], "same");
    }
    // The ATP feature in the Zugerland mall is `located_in` it.
    let relation = |f: &&serde_json::Value| f["properties"]["relation"].clone();
    assert_eq!(
        overview_unmatched
            .iter()
            .filter(|f| relation(f) == "located_in")
            .count(),
        1,
        "{overview_unmatched:#?}"
    );
    for feature in &overview_unmatched {
        if relation(&feature) == "located_in" {
            continue;
        }
        assert_eq!(feature["properties"]["relation"], "missing_in_osm");
        assert!(
            feature["properties"].get("osm:type").is_none(),
            "unmatched overview feature should carry no osm:* properties: {feature}"
        );
    }

    // The detail layers carry the tags the overview drops. Matched rows
    // contribute 2-3 features each (atp / osm / optional link); unmatched
    // rows one.
    assert!(
        detail_matched.len() >= 6 && detail_matched.len() <= 9,
        "expected 2-3 matched-detail features per matched row, got {}:\n{detail_matched:#?}",
        detail_matched.len()
    );
    // Four `missing_in_osm` rows with one feature each, and the
    // `located_in` one with its atp, host and link features.
    assert_eq!(
        detail_unmatched.len(),
        7,
        "expected 7 unmatched-detail features, got:\n{detail_unmatched:#?}"
    );
    for feature in detail_matched.iter().chain(&detail_unmatched) {
        assert!(
            ["atp", "osm", "host", "link"]
                .contains(&feature["properties"]["part"].as_str().unwrap_or("")),
            "detail feature has no valid part: {feature}"
        );
        assert!(
            feature["properties"]["fid"].is_u64(),
            "detail feature has no fid: {feature}"
        );
    }

    // MediaMarkt, matched to OSM way/737021556, a polygon. Its overview feature is
    // the bare OSM shape; the tags live on the detail features. The
    // overview carries no fid, so the join to detail is on osm:id (the
    // matched-feature join key a viewer would use too).
    let media_markt = overview_matched
        .iter()
        .find(|f| f["properties"]["osm:id"] == 737021556)
        .expect("expected an overview feature for OSM feature 737021556");
    assert_eq!(media_markt["properties"]["osm:type"], "way");
    assert_eq!(media_markt["geometry"]["type"], "Polygon");
    let media_markt_osm = detail_matched
        .iter()
        .find(|f| f["properties"]["osm:id"] == 737021556 && f["properties"]["part"] == "osm")
        .expect("expected a matched-detail osm feature for OSM way/737021556");
    let fid = &media_markt_osm["properties"]["fid"];
    assert!(
        fid.is_u64(),
        "detail feature must carry an fid: {media_markt_osm}"
    );
    // The atp side of the same match shares that fid.
    let media_markt_atp = detail_matched
        .iter()
        .find(|f| &f["properties"]["fid"] == fid && f["properties"]["part"] == "atp")
        .expect("expected the matched-detail atp feature sharing MediaMarkt's fid");
    assert_eq!(media_markt_atp["properties"]["atp:shop"], "electronics");

    Ok(())
}

#[test]
fn test_no_subcommand() {
    Command::new(cargo_bin!("osmdiffs"))
        .assert()
        .failure()
        .stderr(predicates::str::contains("no subcommand given"));
}

#[test]
fn test_version_flag() {
    // Asserts against CARGO_PKG_VERSION (rather than a hardcoded string) so
    // this doesn't need updating every time release-please bumps the version.
    Command::new(cargo_bin!("osmdiffs"))
        .arg("--version")
        .assert()
        .success()
        .stdout(predicates::str::contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn test_help_flag() {
    Command::new(cargo_bin!("osmdiffs"))
        .arg("--help")
        .assert()
        .success()
        .stdout(predicates::str::contains("run"))
        .stdout(predicates::str::contains("--version"));
}

/// The Wikidata IDs of the deletion candidates in the detail of the
/// `context` layer, in order.
fn context_wikidata(workdir: &Path) -> Result<Vec<String>> {
    let mut ids = Vec::new();
    for line in std::fs::read_to_string(workdir.join("edits-context-detail.jsonl"))?.lines() {
        let feature: serde_json::Value = serde_json::from_str(line)?;
        let props = &feature["properties"];
        if props["kind"] == "deletion_candidate"
            && let Some(wikidata) = props["wikidata"].as_str()
        {
            ids.extend(wikidata.split(';').map(str::to_string));
        }
    }
    Ok(ids)
}
