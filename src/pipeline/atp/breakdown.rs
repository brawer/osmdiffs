//! What `import_atp` did with each spider's features, broken down by
//! country, class and Wikidata ID: the top of the funnel of fate for the
//! project metrics ([brawer/osmdiffs#1436]). Written to
//! `alltheplaces.breakdown.tsv` in the workdir, next to the per-spider
//! totals of [super::spider_counts], since the features left out aren't
//! in `alltheplaces.parquet` to count again later.
//!
//! Every feature counts once in the row of its spider, country and
//! class with an empty Wikidata ID, so that these rows add up to the
//! spider's totals. A feature with brand, operator or network Wikidata
//! IDs counts once more for each of them, as in spider-stats' `brands`;
//! those rows come on top.
//!
//! [brawer/osmdiffs#1436]: https://github.com/brawer/osmdiffs/issues/1436

use anyhow::{Context, Result};
use geo::Centroid;
use geojson::GeoJson;
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use super::spider_counts::SpiderCounts;
use crate::pipeline::id_presets::{Class, Geometry, Presets};
use crate::places::Place;
use crate::utils::countries::{self, Country};

/// Filename, within `workdir`, of the breakdown that `import_atp` writes.
const FILENAME: &str = "alltheplaces.breakdown.tsv";

const HEADER: &str = "spider\tcountry\tclass\twikidata_id\tfeatures\tnot_for_osm\theld_back\tno_geometry\tbad_geometry\tno_kind\tunknown_kind";

/// Path of the breakdown that `import_atp` writes in `workdir`.
pub(in crate::pipeline) fn path(workdir: &Path) -> PathBuf {
    workdir.join(FILENAME)
}

/// The country of an AllThePlaces feature with geometry `shape`: the
/// country at its centroid. Every stage that breaks ATP features down
/// by country must use this lookup, so that a feature never changes
/// country between stages; `spider_stats` does the same from the
/// geometry's WKB.
pub(in crate::pipeline) fn country_of(shape: &geo::Geometry<f64>) -> Option<Country> {
    let c = shape.centroid()?;
    countries::country(c.x(), c.y())
}

/// What became of a feature in `import_atp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fate {
    /// Written to `alltheplaces.parquet`.
    Written,
    NotForOsm,
    HeldBack,
    NoGeometry,
    BadGeometry,
    NoKind,
    UnknownKind,
}

/// The dimensions of one feature.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::pipeline) struct Dims {
    /// `None` without a usable geometry, or in the open sea.
    pub country: Option<Country>,
    /// [Class::None] if no preset matches, mostly for features
    /// without a kind.
    pub class: Class,
    /// The distinct brand, operator and network Wikidata IDs.
    pub wikidata: Vec<u64>,
}

/// Classifies places by iD's presets, remembering the class of the tags
/// that matter to them, since a spider's places mostly have the same few
/// kinds. Without presets, as in some tests, every place is classless.
pub(in crate::pipeline) struct Classifier<'a> {
    presets: Option<&'a Presets>,
    cache: HashMap<Vec<(String, String)>, Class>,
}

impl<'a> Classifier<'a> {
    pub fn new(presets: Option<&'a Presets>) -> Classifier<'a> {
        Classifier {
            presets,
            cache: HashMap::new(),
        }
    }

    pub fn class(&mut self, tags: &[(String, String)]) -> Class {
        let Some(presets) = self.presets else {
            return Class::None;
        };
        let mut key: Vec<(String, String)> = tags
            .iter()
            .filter(|(k, _)| presets.is_relevant_key(k))
            .cloned()
            .collect();
        key.sort_unstable();
        if let Some(class) = self.cache.get(&key) {
            return *class;
        }
        // ATP gives places as points, so they are classed like
        // creates; see `edits_tiles`.
        let class = presets.place(&key, Geometry::Point).class;
        self.cache.insert(key, class);
        class
    }
}

impl Dims {
    /// The dimensions of a place that goes into `alltheplaces.parquet`,
    /// after its datum was converted.
    pub fn of_place(place: &Place, classifier: &mut Classifier) -> Dims {
        Dims::of(country_of(&place.shape()), &place.tags, classifier)
    }

    /// The dimensions of a feature line of a spider's file that
    /// doesn't go into `alltheplaces.parquet`. A line that isn't a
    /// GeoJSON feature has none.
    pub fn of_line(geojson: &str, classifier: &mut Classifier) -> Dims {
        let Ok(GeoJson::Feature(feature)) = geojson.parse::<GeoJson>() else {
            return Dims {
                country: None,
                class: Class::None,
                wikidata: Vec::new(),
            };
        };
        let country = feature
            .geometry
            .as_ref()
            .and_then(|g| geo::Geometry::<f64>::try_from(g).ok())
            .and_then(|shape| country_of(&shape));
        // The tags as `make_place` takes them, without the `@`
        // properties, which no preset or Wikidata key has.
        let tags: Vec<(String, String)> = feature
            .properties
            .unwrap_or_default()
            .into_iter()
            .filter(|(k, _)| !k.starts_with('@') && k != "nsi_id")
            .filter_map(|(k, v)| {
                let v = match v {
                    serde_json::Value::String(v) => v,
                    serde_json::Value::Bool(v) => v.to_string(),
                    serde_json::Value::Number(v) => v.to_string(),
                    _ => return None,
                };
                (!v.is_empty()).then_some((k, v))
            })
            .collect();
        Dims::of(country, &tags, classifier)
    }

    fn of(
        country: Option<Country>,
        tags: &[(String, String)],
        classifier: &mut Classifier,
    ) -> Dims {
        Dims {
            country,
            class: classifier.class(tags),
            wikidata: crate::pipeline::spider_stats::wikidata_ids(
                tags.iter().map(|(k, v)| (k.as_str(), v.as_str())),
            ),
        }
    }
}

/// One row of the breakdown, without its spider.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(in crate::pipeline) struct Key {
    pub country: Option<Country>,
    pub class: Class,
    /// `None` for the row that counts every feature once.
    pub wikidata_id: Option<u64>,
}

/// The counts of one row, as in [SpiderCounts].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::pipeline) struct Counts {
    pub features: u64,
    pub not_for_osm: u64,
    pub held_back: u64,
    pub no_geometry: u64,
    pub bad_geometry: u64,
    pub no_kind: u64,
    pub unknown_kind: u64,
}

impl Counts {
    fn add(&mut self, fate: Fate) {
        self.features += 1;
        match fate {
            Fate::Written => {}
            Fate::NotForOsm => self.not_for_osm += 1,
            Fate::HeldBack => self.held_back += 1,
            Fate::NoGeometry => self.no_geometry += 1,
            Fate::BadGeometry => self.bad_geometry += 1,
            Fate::NoKind => self.no_kind += 1,
            Fate::UnknownKind => self.unknown_kind += 1,
        }
    }

    fn values(&self) -> [u64; 7] {
        [
            self.features,
            self.not_for_osm,
            self.held_back,
            self.no_geometry,
            self.bad_geometry,
            self.no_kind,
            self.unknown_kind,
        ]
    }

    /// The counts of `counts`, which [Counts] mirrors.
    pub fn of_spider(counts: &SpiderCounts) -> Counts {
        Counts {
            features: counts.features,
            not_for_osm: counts.not_for_osm,
            held_back: counts.held_back,
            no_geometry: counts.no_geometry,
            bad_geometry: counts.bad_geometry,
            no_kind: counts.no_kind,
            unknown_kind: counts.unknown_kind,
        }
    }

    pub fn merge(&mut self, other: &Counts) {
        self.features += other.features;
        self.not_for_osm += other.not_for_osm;
        self.held_back += other.held_back;
        self.no_geometry += other.no_geometry;
        self.bad_geometry += other.bad_geometry;
        self.no_kind += other.no_kind;
        self.unknown_kind += other.unknown_kind;
    }
}

/// One spider's breakdown.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::pipeline) struct Breakdown(pub BTreeMap<Key, Counts>);

impl Breakdown {
    /// Counts a feature with `dims` whose fate was `fate`.
    pub(super) fn add(&mut self, dims: &Dims, fate: Fate) {
        let ids = std::iter::once(None).chain(dims.wikidata.iter().copied().map(Some));
        for wikidata_id in ids {
            let key = Key {
                country: dims.country,
                class: dims.class,
                wikidata_id,
            };
            self.0.entry(key).or_default().add(fate);
        }
    }

    /// The sum of the rows that count every feature once, which equals
    /// the spider's [Counts::of_spider].
    pub fn total(&self) -> Counts {
        let mut total = Counts::default();
        for (_, c) in self.0.iter().filter(|(k, _)| k.wikidata_id.is_none()) {
            total.merge(c);
        }
        total
    }
}

/// Writes the breakdowns of `counts`, in their order, to `out` via a
/// temporary file.
pub(super) fn write(counts: &[SpiderCounts], out: &Path) -> Result<()> {
    let mut tmp = out.to_path_buf();
    tmp.add_extension("tmp");
    let mut w = BufWriter::new(
        std::fs::File::create(&tmp).with_context(|| format!("could not create {tmp:?}"))?,
    );
    writeln!(w, "{HEADER}")?;
    for c in counts {
        for (key, row) in &c.breakdown.0 {
            write_key(&mut w, &c.spider, key)?;
            for v in row.values() {
                write!(w, "\t{v}")?;
            }
            writeln!(w)?;
        }
    }
    w.into_inner()?.sync_all()?;
    std::fs::rename(&tmp, out)?;
    Ok(())
}

/// Writes the spider and `key` of a row as the first four columns of
/// a breakdown.
pub(in crate::pipeline) fn write_key(w: &mut impl Write, spider: &str, key: &Key) -> Result<()> {
    write!(
        w,
        "{}\t{}\t{}\t{}",
        spider,
        key.country.as_ref().map_or("", Country::code),
        key.class.as_str(),
        key.wikidata_id
            .map(|id| format!("Q{id}"))
            .unwrap_or_default(),
    )?;
    Ok(())
}

/// Parses the first four columns of a breakdown line that [write_key]
/// wrote into its spider and key, and the numbers after them. `None`
/// if the line is malformed.
pub(in crate::pipeline) fn parse_line(line: &str) -> Option<(&str, Key, Vec<u64>)> {
    let cols: Vec<&str> = line.split('\t').collect();
    let [spider, country, class, wikidata_id, numbers @ ..] = &cols[..] else {
        return None;
    };
    let country = match country.as_bytes() {
        [] => None,
        &[a, b] => Some(Country::from_code([a, b])?),
        _ => return None,
    };
    let class = Class::parse(class)?;
    let wikidata_id = match *wikidata_id {
        "" => None,
        id => Some(id.strip_prefix('Q')?.parse().ok()?),
    };
    let numbers = numbers
        .iter()
        .map(|s| s.parse().ok())
        .collect::<Option<Vec<u64>>>()?;
    let key = Key {
        country,
        class,
        wikidata_id,
    };
    Some((spider, key, numbers))
}

/// Reads a breakdown that [write] wrote, by spider.
pub(in crate::pipeline) fn read(path: &Path) -> Result<BTreeMap<String, Breakdown>> {
    let file = std::fs::File::open(path).with_context(|| format!("could not open {path:?}"))?;
    let mut lines = BufReader::new(file).lines();
    if lines.next().transpose()?.as_deref() != Some(HEADER) {
        anyhow::bail!("{path:?} doesn't start with the expected header");
    }
    let mut result: BTreeMap<String, Breakdown> = BTreeMap::new();
    for line in lines {
        let line = line?;
        let Some((spider, key, n)) = parse_line(&line).filter(|(_, _, n)| n.len() == 7) else {
            anyhow::bail!("bad line in {path:?}: {line:?}");
        };
        let counts = Counts {
            features: n[0],
            not_for_osm: n[1],
            held_back: n[2],
            no_geometry: n[3],
            bad_geometry: n[4],
            no_kind: n[5],
            unknown_kind: n[6],
        };
        result
            .entry(spider.to_string())
            .or_default()
            .0
            .insert(key, counts);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn presets() -> Presets {
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/test_data/id-presets.json");
        Presets::open(&path).expect("test presets")
    }

    #[test]
    fn test_of_line() {
        let presets = presets();
        let line = r#"{"type":"Feature","geometry":{"type":"Point","coordinates":[8.5402,47.3782]},"properties":{"@spider":"s","amenity":"cafe","brand:wikidata":"Q1;Q2","operator:wikidata":"Q2","@source_uri":"Q3"}}"#;
        let dims = Dims::of_line(line, &mut Classifier::new(Some(&presets)));
        assert_eq!(
            dims.country.map(|c| c.code().to_string()),
            Some("CH".into())
        );
        assert_eq!(dims.class, Class::Food);
        assert_eq!(dims.wikidata, vec![1, 2]);

        let no_geometry =
            r#"{"type":"Feature","geometry":null,"properties":{"amenity":"post_box"}}"#;
        let dims = Dims::of_line(no_geometry, &mut Classifier::new(Some(&presets)));
        assert_eq!((dims.country, dims.class), (None, Class::Infrastructure));

        let garbage = Dims::of_line("foo", &mut Classifier::new(Some(&presets)));
        assert_eq!(
            garbage,
            Dims {
                country: None,
                class: Class::None,
                wikidata: vec![]
            }
        );
    }

    #[test]
    fn test_add_and_total() {
        let mut b = Breakdown::default();
        let dims = Dims {
            country: Some(Country::SWITZERLAND),
            class: Class::Food,
            wikidata: vec![1, 2],
        };
        b.add(&dims, Fate::NotForOsm);
        b.add(&dims, Fate::Written);
        b.add(
            &Dims {
                country: None,
                class: Class::None,
                wikidata: vec![],
            },
            Fate::BadGeometry,
        );
        assert_eq!(b.0.len(), 4);
        let one = Key {
            country: Some(Country::SWITZERLAND),
            class: Class::Food,
            wikidata_id: Some(1),
        };
        assert_eq!(
            b.0[&one],
            Counts {
                features: 2,
                not_for_osm: 1,
                ..Default::default()
            }
        );
        assert_eq!(
            b.total(),
            Counts {
                features: 3,
                not_for_osm: 1,
                bad_geometry: 1,
                ..Default::default()
            }
        );
    }

    #[test]
    fn test_write_read() -> Result<()> {
        let mut b = Breakdown::default();
        b.add(
            &Dims {
                country: Some(Country::GERMANY),
                class: Class::Shopping,
                wikidata: vec![42],
            },
            Fate::HeldBack,
        );
        b.add(
            &Dims {
                country: None,
                class: Class::None,
                wikidata: vec![],
            },
            Fate::NoKind,
        );
        let counts = vec![SpiderCounts {
            spider: "s".into(),
            breakdown: b.clone(),
            ..Default::default()
        }];
        let dir = tempfile::tempdir()?;
        let out = path(dir.path());
        write(&counts, &out)?;
        assert_eq!(
            std::fs::read_to_string(&out)?,
            format!(
                "{HEADER}\ns\t\t\t\t1\t0\t0\t0\t0\t1\t0\ns\tDE\tshopping\t\t1\t0\t1\t0\t0\t0\t0\ns\tDE\tshopping\tQ42\t1\t0\t1\t0\t0\t0\t0\n"
            )
        );
        let read = read(&out)?;
        assert_eq!(read.len(), 1);
        assert_eq!(read["s"], b);
        Ok(())
    }
}
