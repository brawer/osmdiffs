//! What `import_atp` did with each spider's features: how many it read,
//! and how many it left out and why. Written to
//! `alltheplaces.spider-counts.tsv` in the workdir, since the features
//! left out aren't in `alltheplaces.parquet` to count again later.

use anyhow::{Context, Result};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use super::run_stats::SpiderRunStats;

/// Filename, within `workdir`, of the counts that `import_atp` writes.
const FILENAME: &str = "alltheplaces.spider-counts.tsv";

const HEADER: &str = "spider\tfeatures\tnot_for_osm\tno_geometry\tbad_geometry\tno_kind\tunknown_kind\tin_china\tdatum\tdataset_attributes\texact_coords_hits\tgoogle_camera_coords_hits\tgoogle_camera_coords_control\tgoogle_camera_coords_offset\theld_back";

/// The header before `held_back`, which [read] reads as zero.
const HEADER_14: &str = "spider\tfeatures\tnot_for_osm\tno_geometry\tbad_geometry\tno_kind\tunknown_kind\tin_china\tdatum\tdataset_attributes\texact_coords_hits\tgoogle_camera_coords_hits\tgoogle_camera_coords_control\tgoogle_camera_coords_offset";

/// The headers of earlier versions: before `invalid` was split into
/// `no_geometry`, `bad_geometry`, `no_kind` and `unknown_kind`, before the file had the
/// camera counts, and before it had `dataset_attributes`. [read] still
/// reads such files, with what they lack as zero or empty, and
/// [is_current] tells `import_atp` to count again where it can. Their
/// `invalid` column, which also counted the features without a kind we
/// know, is read as `bad_geometry`.
const HEADER_11: &str = "spider\tfeatures\tnot_for_osm\tinvalid\tin_china\tdatum\tdataset_attributes\texact_coords_hits\tgoogle_camera_coords_hits\tgoogle_camera_coords_control\tgoogle_camera_coords_offset";
const HEADER_7: &str =
    "spider\tfeatures\tnot_for_osm\tinvalid\tin_china\tdatum\tdataset_attributes";
const OLD_HEADER: &str = "spider\tfeatures\tnot_for_osm\tinvalid\tin_china\tdatum";

/// Path of the counts that `import_atp` writes in `workdir`.
pub(in crate::pipeline) fn path(workdir: &Path) -> PathBuf {
    workdir.join(FILENAME)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::pipeline) struct SpiderCounts {
    pub spider: String,

    /// Features in the spider's file of the dump. A spider that crashed
    /// has an empty file, and none.
    pub features: u64,

    /// Features left out because their license doesn't allow using them
    /// in OpenStreetMap.
    pub not_for_osm: u64,

    /// Features left out because their spider is held back until
    /// AllThePlaces fixes its data; see `pipeline::held_back`.
    pub held_back: u64,

    /// Features left out because AllThePlaces gives no geometry for
    /// them (`"geometry": null`, or none at all).
    pub no_geometry: u64,

    /// Features left out because their geometry is bad: it doesn't
    /// parse, or its coordinates are out of range. Also counts feature
    /// lines that aren't valid GeoJSON.
    pub bad_geometry: u64,

    /// Features left out because none of their tags says what kind of
    /// place they are (see [crate::matchers::is_kind_key]), such as
    /// address lists with only `ref` and `addr:*` tags.
    pub no_kind: u64,

    /// Features left out because they have a kind, but no matcher
    /// handles it, such as `amenity=payment_centre`. `spider-stats` counts them
    /// under `no_matcher`, together with the features that are written
    /// but don't get a row.
    pub unknown_kind: u64,

    /// Features in mainland China.
    pub in_china: u64,

    /// The datum we found for the features in mainland China (`wgs84`,
    /// `gcj02` or `bd09`), or empty if there are none or we didn't
    /// look, as in tests without OSM data. The other two are converted
    /// to WGS-84.
    pub datum: String,

    /// The `dataset_attributes` of the spider's FeatureCollection, such
    /// as `license` or `attribution:name`, sorted by key. Values that
    /// aren't JSON strings are kept as JSON text. Empty for a spider
    /// that crashed, since its file is empty.
    pub dataset_attributes: Vec<(String, String)>,

    /// Features within a few meters of an OSM feature with the same
    /// brand, operator or network Wikidata ID; see `atp::camera`.
    pub exact_coords_hits: u64,

    /// Features without such an OSM feature at their position, but
    /// with one about 0.0022° of longitude east, where it is if the
    /// position is a Google Maps camera centre; see `atp::camera`.
    pub google_camera_coords_hits: u64,

    /// The same as [Self::google_camera_coords_hits], but to the west,
    /// where no copied position puts a feature: the control.
    pub google_camera_coords_control: u64,

    /// The median offset of the hits of
    /// [Self::google_camera_coords_hits], in degrees of longitude: the
    /// ATP position minus the OSM feature's, so negative. `conflate`
    /// corrects by it. `None` without hits.
    pub google_camera_coords_offset: Option<f64>,

    /// The same counts by country, class and Wikidata ID. Not in the
    /// file that [write] writes, but in [super::breakdown]'s, and empty
    /// after [read].
    pub breakdown: super::breakdown::Breakdown,
}

impl SpiderCounts {
    /// Features that went into `alltheplaces.parquet`.
    pub fn written(&self) -> u64 {
        self.features
            - self.not_for_osm
            - self.held_back
            - self.no_geometry
            - self.bad_geometry
            - self.no_kind
            - self.unknown_kind
    }
}

/// Writes `counts`, sorted by spider, to `out` via a temporary file.
pub(super) fn write(counts: &mut [SpiderCounts], out: &Path) -> Result<()> {
    counts.sort_by(|a, b| a.spider.cmp(&b.spider));
    let mut tmp = out.to_path_buf();
    tmp.add_extension("tmp");
    let mut w = BufWriter::new(
        std::fs::File::create(&tmp).with_context(|| format!("could not create {tmp:?}"))?,
    );
    writeln!(w, "{HEADER}")?;
    for c in counts.iter() {
        // As a JSON object, which escapes any tabs and newlines.
        let attrs: serde_json::Map<String, serde_json::Value> = c
            .dataset_attributes
            .iter()
            .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
            .collect();
        writeln!(
            w,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            c.spider,
            c.features,
            c.not_for_osm,
            c.no_geometry,
            c.bad_geometry,
            c.no_kind,
            c.unknown_kind,
            c.in_china,
            c.datum,
            serde_json::Value::Object(attrs),
            c.exact_coords_hits,
            c.google_camera_coords_hits,
            c.google_camera_coords_control,
            c.google_camera_coords_offset
                .map(|o| format!("{o:.7}"))
                .unwrap_or_default(),
            c.held_back,
        )?;
    }
    w.into_inner()?.sync_all()?;
    std::fs::rename(&tmp, out)?;
    Ok(())
}

/// Reads counts that [write] wrote.
pub(in crate::pipeline) fn read(path: &Path) -> Result<Vec<SpiderCounts>> {
    let file = std::fs::File::open(path).with_context(|| format!("could not open {path:?}"))?;
    let mut lines = BufReader::new(file).lines();
    let (num_cols, split) = match lines.next().transpose()?.as_deref() {
        Some(HEADER) => (15, true),
        Some(HEADER_14) => (14, true),
        Some(HEADER_11) => (11, false),
        Some(HEADER_7) => (7, false),
        Some(OLD_HEADER) => (6, false),
        _ => anyhow::bail!("{path:?} doesn't start with the expected header"),
    };
    let mut counts = Vec::new();
    for line in lines {
        let line = line?;
        let mut cols: Vec<&str> = line.split('\t').collect();
        if cols.len() != num_cols {
            anyhow::bail!("bad line in {path:?}: {line:?}");
        }
        // The columns of the split counts, taken out so that the rest
        // are where the older versions had them.
        // The old `invalid` column, where `no_geometry` is now, is read
        // as `bad_geometry`.
        let (bad_geometry, no_kind, unknown_kind) = if split {
            let unknown_kind = cols.remove(6);
            let no_kind = cols.remove(5);
            (Some(cols.remove(4)), Some(no_kind), Some(unknown_kind))
        } else {
            (None, None, None)
        };
        let [spider, features, not_for_osm, no_geometry, in_china, datum] = cols[..6] else {
            unreachable!("checked the number of columns");
        };
        let dataset_attributes = match cols.get(6) {
            Some(json) => parse_attributes(json)
                .with_context(|| format!("bad dataset_attributes in {path:?}: {line:?}"))?,
            None => Vec::new(),
        };
        let num = |s: &str| -> Result<u64> {
            s.parse()
                .with_context(|| format!("bad number in {path:?}: {line:?}"))
        };
        let camera = |i: usize| -> Result<u64> { cols.get(i).map_or(Ok(0), |s| num(s)) };
        counts.push(SpiderCounts {
            spider: spider.to_string(),
            features: num(features)?,
            not_for_osm: num(not_for_osm)?,
            no_geometry: if split { num(no_geometry)? } else { 0 },
            bad_geometry: num(bad_geometry.unwrap_or(no_geometry))?,
            no_kind: no_kind.map_or(Ok(0), num)?,
            unknown_kind: unknown_kind.map_or(Ok(0), num)?,
            in_china: num(in_china)?,
            datum: datum.to_string(),
            dataset_attributes,
            exact_coords_hits: camera(7)?,
            google_camera_coords_hits: camera(8)?,
            google_camera_coords_control: camera(9)?,
            google_camera_coords_offset: match cols.get(10) {
                None | Some(&"") => None,
                Some(s) => Some(
                    s.parse()
                        .with_context(|| format!("bad offset in {path:?}: {line:?}"))?,
                ),
            },
            held_back: camera(11)?,
            breakdown: Default::default(),
        });
    }
    Ok(counts)
}

/// Whether the counts at `path` were written by this version, with the
/// dataset attributes and the camera counts, rather than by an earlier
/// one.
pub(super) fn is_current(path: &Path) -> Result<bool> {
    let file = std::fs::File::open(path).with_context(|| format!("could not open {path:?}"))?;
    let first = BufReader::new(file).lines().next().transpose()?;
    Ok(first.as_deref() == Some(HEADER))
}

/// The dataset attributes of a spider's FeatureCollection, as string
/// key/value pairs sorted by key; see
/// [SpiderCounts::dataset_attributes].
pub(super) fn attribute_pairs(attrs: &serde_json::Value) -> Vec<(String, String)> {
    let Some(attrs) = attrs.as_object() else {
        return Vec::new();
    };
    let mut pairs: Vec<(String, String)> = attrs
        .iter()
        .filter(|(_, v)| !v.is_null())
        .map(|(k, v)| {
            let v = match v {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            (k.clone(), v)
        })
        .collect();
    pairs.sort();
    pairs
}

fn parse_attributes(json: &str) -> Result<Vec<(String, String)>> {
    let value: serde_json::Value = serde_json::from_str(json)?;
    if !value.is_object() {
        anyhow::bail!("not a JSON object");
    }
    Ok(attribute_pairs(&value))
}

/// Totals of `counts`, compared with what AllThePlaces says it wrote,
/// for the log.
#[derive(Debug, Default, Eq, PartialEq)]
pub(super) struct Summary {
    pub spiders: u64,
    pub features: u64,
    pub not_for_osm: u64,
    pub held_back: u64,
    pub no_geometry: u64,
    pub bad_geometry: u64,
    pub no_kind: u64,
    pub unknown_kind: u64,
    pub written: u64,
    pub converted: u64,
    /// Spiders whose positions look like Google Maps camera centres;
    /// see `atp::camera`.
    pub google_camera_coords: u64,
    /// Spiders with a file, but no features in it.
    pub empty: u64,
    /// Spiders for which AllThePlaces reports errors.
    pub with_errors: u64,
    /// Spiders for which AllThePlaces reports a different number of
    /// features than its dump has, and up to ten of them.
    pub miscounted: u64,
    pub miscounted_examples: Vec<String>,
    /// Spiders in AllThePlaces' statistics that aren't in the dump.
    pub missing: u64,
    /// Spiders in the dump that aren't in AllThePlaces' statistics.
    pub unlisted: u64,
}

pub(super) fn summarize(
    counts: &[SpiderCounts],
    run_stats: Option<&HashMap<String, SpiderRunStats>>,
) -> Summary {
    let mut s = Summary::default();
    for c in counts {
        s.spiders += 1;
        s.features += c.features;
        s.not_for_osm += c.not_for_osm;
        s.held_back += c.held_back;
        s.no_geometry += c.no_geometry;
        s.bad_geometry += c.bad_geometry;
        s.no_kind += c.no_kind;
        s.unknown_kind += c.unknown_kind;
        s.written += c.written();
        if c.datum == "gcj02" || c.datum == "bd09" {
            s.converted += c.in_china;
        }
        if c.features == 0 {
            s.empty += 1;
        }
        if super::camera::is_google_camera_coords(c) {
            s.google_camera_coords += 1;
        }
    }
    let Some(run_stats) = run_stats else {
        return s;
    };
    let by_spider: HashMap<&str, &SpiderCounts> =
        counts.iter().map(|c| (c.spider.as_str(), c)).collect();
    let mut miscounted = Vec::new();
    for stats in run_stats.values() {
        if stats.errors > 0 {
            s.with_errors += 1;
        }
        match by_spider.get(stats.spider.as_str()) {
            Some(c) if c.features != stats.features => miscounted.push(stats.spider.clone()),
            Some(_) => {}
            None => s.missing += 1,
        }
    }
    s.unlisted = counts
        .iter()
        .filter(|c| !run_stats.contains_key(&c.spider))
        .count() as u64;
    miscounted.sort();
    s.miscounted = miscounted.len() as u64;
    miscounted.truncate(10);
    s.miscounted_examples = miscounted;
    s
}

pub(super) fn log_summary(s: &Summary, has_run_stats: bool) {
    log::info!(
        spiders = s.spiders,
        features = s.features,
        not_for_osm = s.not_for_osm,
        held_back = s.held_back,
        no_geometry = s.no_geometry,
        bad_geometry = s.bad_geometry,
        no_kind = s.no_kind,
        unknown_kind = s.unknown_kind,
        written = s.written,
        converted_datum = s.converted,
        google_camera_coords_spiders = s.google_camera_coords,
        empty_spiders = s.empty,
        has_run_stats = has_run_stats,
        spiders_with_errors = s.with_errors,
        miscounted_spiders = s.miscounted,
        miscounted_examples = s.miscounted_examples.join(",").as_str(),
        missing_spiders = s.missing,
        unlisted_spiders = s.unlisted;
        "import_atp: spider counts"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(spider: &str, features: u64) -> SpiderCounts {
        SpiderCounts {
            spider: spider.into(),
            features,
            ..Default::default()
        }
    }

    #[test]
    fn test_write_read() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let out = path(dir.path());
        let mut written = vec![
            SpiderCounts {
                spider: "zara".into(),
                features: 10,
                not_for_osm: 0,
                held_back: 0,
                no_geometry: 1,
                bad_geometry: 1,
                no_kind: 2,
                unknown_kind: 3,
                in_china: 4,
                datum: "gcj02".into(),
                dataset_attributes: vec![
                    ("attribution:name".into(), "Zara\tSA\nLine 2".into()),
                    ("license".into(), "Creative Commons Zero".into()),
                ],
                exact_coords_hits: 3,
                google_camera_coords_hits: 2,
                google_camera_coords_control: 1,
                google_camera_coords_offset: Some(-0.0022),
                breakdown: Default::default(),
            },
            counts("crashed", 0),
        ];
        write(&mut written, &out)?;
        assert_eq!(written[0].spider, "crashed");
        assert_eq!(read(&out)?, written);
        assert!(is_current(&out)?);
        assert_eq!(written[1].written(), 3);
        Ok(())
    }

    #[test]
    fn test_read_old_header() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let out = path(dir.path());
        std::fs::write(&out, format!("{OLD_HEADER}\nzara\t10\t0\t1\t4\tgcj02\n"))?;
        let c = read(&out)?;
        assert_eq!((c[0].features, c[0].datum.as_str()), (10, "gcj02"));
        assert!(c[0].dataset_attributes.is_empty());
        assert!(!is_current(&out)?);
        Ok(())
    }

    #[test]
    fn test_read_header_before_split() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let out = path(dir.path());
        std::fs::write(
            &out,
            format!("{HEADER_11}\nzara\t10\t0\t1\t4\tgcj02\t{{}}\t3\t2\t1\t-0.0022000\n"),
        )?;
        let c = &read(&out)?[0];
        assert_eq!(
            (
                c.no_geometry,
                c.bad_geometry,
                c.no_kind,
                c.unknown_kind,
                c.in_china
            ),
            (0, 1, 0, 0, 4)
        );
        assert_eq!(
            (c.exact_coords_hits, c.google_camera_coords_control),
            (3, 1)
        );
        assert!(!is_current(&out)?);
        Ok(())
    }

    #[test]
    fn test_read_header_without_camera_counts() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let out = path(dir.path());
        std::fs::write(
            &out,
            format!("{HEADER_7}\nzara\t10\t0\t1\t4\tgcj02\t{{}}\n"),
        )?;
        let c = read(&out)?;
        assert_eq!((c[0].features, c[0].google_camera_coords_hits), (10, 0));
        assert!(!is_current(&out)?);
        Ok(())
    }

    #[test]
    fn test_attribute_pairs() {
        let attrs = serde_json::json!({
            "license": "CC0",
            "@spider": "x",
            "nsi_id": 42,
            "use:openstreetmap": true,
            "gone": null,
        });
        let pairs = attribute_pairs(&attrs);
        let pairs: Vec<(&str, &str)> = pairs
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        assert_eq!(
            pairs,
            vec![
                ("@spider", "x"),
                ("license", "CC0"),
                ("nsi_id", "42"),
                ("use:openstreetmap", "true"),
            ]
        );
        assert!(attribute_pairs(&serde_json::json!("x")).is_empty());
    }

    #[test]
    fn test_summarize() {
        let mut china = counts("china", 5);
        china.in_china = 5;
        china.datum = "bd09".into();
        let mut licensed = counts("licensed", 3);
        licensed.not_for_osm = 3;
        let all = [china, licensed, counts("crashed", 0), counts("ok", 7)];
        let stats = |spider: &str, features, errors| SpiderRunStats {
            spider: spider.into(),
            features,
            errors,
            filename: None,
        };
        let run_stats: HashMap<String, SpiderRunStats> = [
            stats("china", 5, 0),
            stats("licensed", 3, 0),
            stats("crashed", 0, 2),
            stats("ok", 8, 0),
            stats("gone", 1, 0),
        ]
        .into_iter()
        .map(|s| (s.spider.clone(), s))
        .collect();

        let s = summarize(&all, Some(&run_stats));
        assert_eq!(s.spiders, 4);
        assert_eq!(s.features, 15);
        assert_eq!(s.not_for_osm, 3);
        assert_eq!(s.written, 12);
        assert_eq!(s.converted, 5);
        assert_eq!(s.empty, 1);
        assert_eq!(s.with_errors, 1);
        assert_eq!(s.miscounted, 1);
        assert_eq!(s.miscounted_examples, vec!["ok".to_string()]);
        assert_eq!(s.missing, 1);
        assert_eq!(s.unlisted, 0);

        let s = summarize(&all, None);
        assert_eq!((s.spiders, s.with_errors, s.missing), (4, 0, 0));
    }
}
