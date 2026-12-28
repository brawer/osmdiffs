//! The context points of `edits-by-key.zip`: the AllThePlaces features
//! that led to no edit, and the OpenStreetMap features that may be
//! gone, so that a map of one spider shows all of its features. The map
//! of all edits, `edits.pmtiles`, leaves them out, since there is
//! nothing to do about them. See `docs/outputs/EDITS_TILES.md`.
//!
//! Each row of `conflated.parquet` with an AllThePlaces side that led
//! to no edit becomes one point:
//!
//! - `kind: "matched"`, at the OpenStreetMap feature, for a match
//!   whose OpenStreetMap feature got no modify;
//! - `kind: "unmatched"`, at the AllThePlaces feature, for one that
//!   OpenStreetMap lacks and that became no create.
//!
//! `details.zip` says why there's no edit (`no_edit`, see
//! `pipeline::no_edit`), and everything else that a click shows; each
//! point has `detail_offset` and `detail_length`, where the block with
//! its row is (see `pipeline::details`).
//!
//! Each row without an AllThePlaces side, an OpenStreetMap feature that
//! may be gone (see `conflate::deletion`), becomes a point of
//! `kind: "deletion_candidate"` at the OpenStreetMap feature. All of
//! them, until the edits step suggests deleting some
//! ([#1044](https://github.com/brawer/osmdiffs/issues/1044)).
//! A deletion candidate exists because some spider lacks the feature,
//! so it gets the spiders whose features made the rule apply, as
//! `spider_stats` counts them ([`SpiderIndex`]): a spider page can then
//! show where the spider may have lost places. Since that takes every
//! row's AllThePlaces side, the deletion candidates are written after
//! all the other points.
//!
//! The points go into a file of GeoJSON Lines that
//! `pipeline::edits_by_key` reads, each with the keys of
//! `edits-by-key.zip` that it is in: its `spider` and, for a deletion
//! candidate, its `wikidata`.

use super::conflate::deletion::{PlaceKind, atp_names, candidate_names, has_swiss_ifopt};
use super::details::{BlockRef, DetailBlocks, Details};
use super::edits::create::{self, CreateOutcomes};
use super::edits_tiles::wikidata_ids;
use super::id_presets::{Geometry, Presets};
use super::no_edit::{self, NoEdit, NoEditRules};
use super::spider_stats::wikidata_ids as wikidata_numbers;
use super::tiles::{geometry_to_geojson_line, round_importance};
use crate::make_progress_bar;
use crate::utils::countries::{Country, country};
use crate::utils::parquet::{
    get_binary, get_f32, get_optional_string, get_string, get_struct, get_tags,
};
use anyhow::{Context, Result};
use arrow::array::{Array, RecordBatch};
use geo::{Centroid, InteriorPoint};
use geo_traits::to_geo::ToGeoGeometry;
use indicatif::MultiProgress;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use rayon::prelude::*;
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap};
use std::fs::{File, rename};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;
use wkb::reader::read_wkb;

/// The OpenStreetMap side of a row.
struct OsmSide {
    osm_type: String,
    tags: Vec<(String, String)>,
    point: Option<geo::Point<f64>>,
}

/// What a context point stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// AllThePlaces matched an OpenStreetMap feature that got no modify.
    Matched,
    /// OpenStreetMap lacks the AllThePlaces feature, which became no
    /// create.
    Unmatched,
    /// An OpenStreetMap feature that nothing in AllThePlaces matched,
    /// but that may be gone.
    DeletionCandidate,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Matched => "matched",
            Kind::Unmatched => "unmatched",
            Kind::DeletionCandidate => "deletion_candidate",
        }
    }
}

/// One context point.
struct ContextPoint {
    /// The row in `conflated.parquet`.
    fid: u64,
    kind: Kind,
    icon: String,
    class: &'static str,
    importance: f32,
    point: geo::Point<f64>,
    /// The spider that found the feature; for a deletion candidate, the
    /// spiders that it is attributed to, see [`SpiderIndex`].
    spiders: Vec<String>,
    /// For a deletion candidate, the Wikidata IDs of its keys in
    /// `edits-by-key.zip`, as for an edit; see `edits_tiles::wikidata_ids`.
    wikidata: Vec<String>,
    /// Where the block with the row is in `details.zip`.
    detail: Option<BlockRef>,
}

impl ContextPoint {
    /// The point as a line of GeoJSON for `pipeline::edits_by_key`:
    /// `fid`, `kind`, `class`, `icon`, `importance`, where its block of
    /// `details.zip` is, and its keys, `spider` and `wikidata`, each a
    /// list separated by `;`.
    fn to_geojson_line(&self) -> Result<String> {
        let mut p = Map::new();
        p.insert("fid".to_string(), Value::from(self.fid));
        p.insert("kind".to_string(), Value::from(self.kind.as_str()));
        p.insert("class".to_string(), Value::from(self.class));
        p.insert("icon".to_string(), Value::from(self.icon.as_str()));
        p.insert(
            "importance".to_string(),
            Value::from(round_importance(self.importance)),
        );
        if let Some(detail) = &self.detail {
            detail.insert_into(&mut p);
        }
        if !self.spiders.is_empty() {
            p.insert("spider".to_string(), Value::from(self.spiders.join(";")));
        }
        if !self.wikidata.is_empty() {
            p.insert("wikidata".to_string(), Value::from(self.wikidata.join(";")));
        }
        geometry_to_geojson_line(&geo::Geometry::Point(self.point), p)
    }
}

/// What it takes, beyond the row, to tell whether it's a context point.
struct RowContext<'a> {
    /// Why a row led to no edit, if it did.
    rules: &'a NoEditRules<'a>,
    presets: &'a Presets,
    /// The blocks of `details.zip`.
    blocks: &'a DetailBlocks,
}

/// The OpenStreetMap side of `row`, or `None` if it has none.
fn osm_side(batch: &RecordBatch, row: usize) -> Result<Option<OsmSide>> {
    let osm_struct = get_struct(batch, "osm")?;
    if osm_struct.is_null(row) {
        return Ok(None);
    }
    let wkb = get_binary(batch, "osm_geometry", row)?;
    Ok(Some(OsmSide {
        osm_type: get_string(osm_struct, "type", row)?,
        tags: get_tags(osm_struct, "tags", row)?,
        point: read_wkb(&wkb)
            .ok()
            .and_then(|g| g.to_geometry().interior_point()),
    }))
}

/// What a deletion candidate is attributed to spiders by, as
/// `spider_stats` counts it: the country of the OpenStreetMap feature
/// (of its centroid), and the Wikidata IDs or names that the rule went
/// by.
struct Attribution {
    country: Option<Country>,
    rule: Option<String>,
    wikidata: Vec<u64>,
    names: Vec<String>,
    kind: Option<PlaceKind>,
}

/// What an AllThePlaces feature tells about which deletion candidates
/// its spider is responsible for.
struct AtpKeys {
    spider: String,
    /// The country of the feature (of its centroid).
    country: Option<Country>,
    /// Its `brand:wikidata`, `operator:wikidata` and
    /// `network:wikidata`.
    wikidata: Vec<u64>,
    /// Its normalized `brand`, `operator` and `network`; see
    /// [`atp_names`].
    names: Vec<String>,
    /// Whether it is a stop of the Swiss register; see
    /// [`has_swiss_ifopt`].
    swiss: bool,
    kind: PlaceKind,
}

/// The spiders whose omissions make deletion candidates, by what their
/// features carry. As `conflate::deletion` decides, a candidate by
/// `wikidata` is attributed to every spider with a feature of one of
/// its Wikidata IDs in the same country and of the same kind
/// ([`PlaceKind::covers`]), and one by `name` to every spider with
/// such a feature of one of its names; if no spider has a feature of
/// the same kind, as when the kinds of several spiders' features only
/// together made the rule apply, to every spider with the ID or name
/// in the country. A candidate by a Swiss transit rule goes to the
/// spiders of the Swiss register.
/// The spiders, and the kinds of their features, that have a Wikidata
/// ID or name in a country, as indices into [`SpiderIndex`].
type SpiderKinds = BTreeSet<(u32, u32)>;

#[derive(Default)]
struct SpiderIndex {
    spiders: Vec<String>,
    spider_ids: HashMap<String, u32>,
    kinds: Vec<PlaceKind>,
    kind_ids: HashMap<PlaceKind, u32>,
    /// By country and Wikidata ID, the spiders and kinds of features.
    by_wikidata: HashMap<(Option<Country>, u64), SpiderKinds>,
    /// By country and name, the spiders and kinds of features.
    by_name: HashMap<(Option<Country>, String), SpiderKinds>,
    swiss: BTreeSet<u32>,
}

impl SpiderIndex {
    fn add(&mut self, keys: AtpKeys) {
        let id = match self.spider_ids.get(&keys.spider) {
            Some(&id) => id,
            None => {
                let id = self.spiders.len() as u32;
                self.spider_ids.insert(keys.spider.clone(), id);
                self.spiders.push(keys.spider);
                id
            }
        };
        let kind = match self.kind_ids.get(&keys.kind) {
            Some(&kind) => kind,
            None => {
                let kind = self.kinds.len() as u32;
                self.kind_ids.insert(keys.kind.clone(), kind);
                self.kinds.push(keys.kind);
                kind
            }
        };
        for qid in keys.wikidata {
            self.by_wikidata
                .entry((keys.country, qid))
                .or_default()
                .insert((id, kind));
        }
        for name in keys.names {
            self.by_name
                .entry((keys.country, name))
                .or_default()
                .insert((id, kind));
        }
        if keys.swiss {
            self.swiss.insert(id);
        }
    }

    /// The spiders that a candidate is attributed to, sorted.
    fn spiders_of(&self, a: &Attribution) -> Vec<String> {
        let found: Vec<&SpiderKinds> = match a.rule.as_deref() {
            Some("wikidata") => a
                .wikidata
                .iter()
                .filter_map(|&qid| self.by_wikidata.get(&(a.country, qid)))
                .collect(),
            Some("name") => a
                .names
                .iter()
                .filter_map(|name| self.by_name.get(&(a.country, name.clone())))
                .collect(),
            Some("swiss_transit_id" | "swiss_transit_stop") => {
                return self.names_of(self.swiss.iter().copied());
            }
            _ => Vec::new(),
        };
        let all = || found.iter().copied().flatten();
        let same_kind: BTreeSet<u32> = all()
            .filter(|&&(_, kind)| {
                a.kind
                    .as_ref()
                    .is_some_and(|osm| self.kinds[kind as usize].covers(osm))
            })
            .map(|&(spider, _)| spider)
            .collect();
        if same_kind.is_empty() {
            self.names_of(all().map(|&(spider, _)| spider))
        } else {
            self.names_of(same_kind.into_iter())
        }
    }

    /// The names of the spiders `ids`, sorted and without duplicates.
    fn names_of(&self, ids: impl Iterator<Item = u32>) -> Vec<String> {
        let ids: BTreeSet<u32> = ids.collect();
        let mut spiders: Vec<String> = ids
            .into_iter()
            .map(|id| self.spiders[id as usize].clone())
            .collect();
        spiders.sort_unstable();
        spiders
    }
}

/// The [`AtpKeys`] of `row`, or `None` if it has no AllThePlaces side.
fn atp_keys(batch: &RecordBatch, row: usize) -> Result<Option<AtpKeys>> {
    let atp = get_struct(batch, "atp")?;
    if atp.is_null(row) {
        return Ok(None);
    }
    let tags = get_tags(atp, "tags", row)?;
    let refs = || tags.iter().map(|(k, v)| (k.as_str(), v.as_str()));
    let country = read_wkb(&get_binary(batch, "atp_geometry", row)?)
        .ok()
        .and_then(|g| g.to_geometry().centroid())
        .and_then(|c| country(c.x(), c.y()));
    let swiss = has_swiss_ifopt(refs());
    // Outside Switzerland and Liechtenstein, the Swiss register's
    // features don't count for the Wikidata and name signals.
    let abroad = swiss
        && !country.is_some_and(|c| [Country::SWITZERLAND, Country::LIECHTENSTEIN].contains(&c));
    let (wikidata, names) = if abroad {
        (Vec::new(), Vec::new())
    } else {
        (wikidata_numbers(refs()), atp_names(refs()))
    };
    Ok(Some(AtpKeys {
        spider: get_string(get_struct(atp, "fetched")?, "spider", row)?,
        country,
        wikidata,
        names,
        swiss,
        kind: PlaceKind::of_atp(refs()),
    }))
}

/// The point of a deletion candidate, `row` in `conflated.parquet` (at
/// `fid`), at the OpenStreetMap feature, with the rule that flagged it,
/// and what to attribute it to spiders by. `None` if the feature has
/// no position.
fn deletion_point(
    batch: &RecordBatch,
    row: usize,
    fid: u64,
    ctx: &RowContext,
) -> Result<Option<(ContextPoint, Attribution)>> {
    let Some(osm) = osm_side(batch, row)? else {
        return Ok(None);
    };
    let Some(point) = osm.point else {
        return Ok(None);
    };
    let evidence = get_struct(get_struct(batch, "match")?, "evidence")?;
    let rule = get_optional_string(evidence, "rule", row)?;
    let refs = || osm.tags.iter().map(|(k, v)| (k.as_str(), v.as_str()));
    let attribution = Attribution {
        country: read_wkb(&get_binary(batch, "osm_geometry", row)?)
            .ok()
            .and_then(|g| g.to_geometry().centroid())
            .and_then(|c| country(c.x(), c.y())),
        rule,
        wikidata: wikidata_numbers(refs()),
        names: candidate_names(refs()),
        kind: PlaceKind::of_osm(refs()),
    };
    let place = ctx
        .presets
        .place(&osm.tags, Geometry::of_osm_type(&osm.osm_type));
    let point = ContextPoint {
        fid,
        kind: Kind::DeletionCandidate,
        icon: place.icon.to_string(),
        class: place.class.as_str(),
        importance: get_f32(batch, "importance", row)?,
        point: round_point(point),
        spiders: Vec::new(),
        wikidata: wikidata_ids(&osm.tags, &[]),
        detail: ctx.blocks.of_row(fid),
    };
    Ok(Some((point, attribution)))
}

/// What a row of `conflated.parquet` adds.
enum RowPoint {
    /// A matched or unmatched point, ready to write.
    Atp(ContextPoint),
    /// A deletion candidate, written once the spiders are known.
    Deletion(ContextPoint, Attribution),
}

/// The point of `row` in `conflated.parquet` (at `fid`), or `None` if
/// the row led to an edit.
fn context_point(
    batch: &RecordBatch,
    row: usize,
    fid: u64,
    ctx: &RowContext,
) -> Result<Option<RowPoint>> {
    let matching = get_struct(batch, "match")?;
    let relation = get_string(matching, "relation", row)?;
    let atp = get_struct(batch, "atp")?;
    if atp.is_null(row) {
        return match relation.as_str() {
            "deletion_candidate" => Ok(deletion_point(batch, row, fid, ctx)?
                .map(|(point, attribution)| RowPoint::Deletion(point, attribution))),
            _ => Ok(None),
        };
    }
    if !matches!(relation.as_str(), "same" | "located_in" | "missing_in_osm") {
        return Ok(None);
    }
    let Some(NoEdit { matched, .. }) = ctx.rules.of_row(batch, row, fid)? else {
        return Ok(None);
    };
    let (point, place) = if matched {
        let osm = osm_side(batch, row)?.context("matched row without an osm side")?;
        let geometry = Geometry::of_osm_type(&osm.osm_type);
        (osm.point, ctx.presets.place(&osm.tags, geometry))
    } else {
        let atp_point = read_wkb(&get_binary(batch, "atp_geometry", row)?)
            .ok()
            .and_then(|g| g.to_geometry().centroid());
        let atp_tags = get_tags(atp, "tags", row)?;
        (atp_point, ctx.presets.place(&atp_tags, Geometry::Point))
    };
    let Some(point) = point else {
        return Ok(None);
    };
    Ok(Some(RowPoint::Atp(ContextPoint {
        fid,
        kind: if matched {
            Kind::Matched
        } else {
            Kind::Unmatched
        },
        icon: place.icon.to_string(),
        class: place.class.as_str(),
        importance: get_f32(batch, "importance", row)?,
        point: round_point(point),
        spiders: vec![get_string(get_struct(atp, "fetched")?, "spider", row)?],
        wikidata: Vec::new(),
        detail: ctx.blocks.of_row(fid),
    })))
}

/// Rounds to 1e-7 degrees, about 1 cm, like the edits.
pub(super) fn round_point(p: geo::Point<f64>) -> geo::Point<f64> {
    let round = |v: f64| (v * 1e7).round() / 1e7;
    geo::point!(x: round(p.x()), y: round(p.y()))
}

/// Scans `conflated` once and writes the context points, leaving out
/// what led to an edit in `edits`, as GeoJSON Lines for
/// `pipeline::edits_by_key`; returns the file. Reads the create
/// outcomes that `edits::make_edits` wrote, and takes the spiders it
/// left out as `unhealthy` (which `spider_stats` decides). The points
/// point to their block in `details.zip`.
#[allow(clippy::too_many_arguments)]
pub fn extract_context_points(
    conflated: &Path,
    edits: &Path,
    details: &Details,
    unhealthy: &BTreeSet<String>,
    presets: &Path,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<PathBuf> {
    let out = workdir.join("edits-context.jsonl");
    let outcomes_path = create::outcomes_path(workdir);
    if super::is_current(
        &[&out],
        &[conflated, edits, &details.path, &outcomes_path, presets],
    )? {
        return Ok(out);
    }
    let start = Instant::now();
    let presets = Presets::open(presets)?;
    let outcomes = CreateOutcomes::read(&outcomes_path)?;
    let modified = no_edit::modified_features(edits)?;
    let rules = NoEditRules {
        modified: &modified,
        outcomes: &outcomes,
        unhealthy,
    };
    let ctx = RowContext {
        rules: &rules,
        presets: &presets,
        blocks: &details.blocks,
    };

    let file = File::open(conflated).with_context(|| format!("could not open {conflated:?}"))?;
    let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
    let num_rows = builder.metadata().file_metadata().num_rows() as u64;
    let progress_bar = make_progress_bar(progress, "edits-context", num_rows, "rows");

    let tmp = out.with_extension("jsonl.tmp");
    let mut writer = BufWriter::with_capacity(32768, File::create(&tmp)?);

    let (mut base, mut num_matched, mut num_unmatched) = (0u64, 0u64, 0u64);
    let mut index = SpiderIndex::default();
    let mut deletions = Vec::new();
    for batch in builder.build()? {
        let batch = batch?;
        type Row = (
            Option<AtpKeys>,
            Option<(Kind, String)>,
            Option<(ContextPoint, Attribution)>,
        );
        let rows: Vec<Row> = (0..batch.num_rows())
            .into_par_iter()
            .map(|row| {
                let fid = base + row as u64;
                let keys = atp_keys(&batch, row)?;
                let point = context_point(&batch, row, fid, &ctx)
                    .with_context(|| format!("could not read row {fid}"))?;
                Ok(match point {
                    None => (keys, None, None),
                    Some(RowPoint::Deletion(point, attribution)) => {
                        (keys, None, Some((point, attribution)))
                    }
                    Some(RowPoint::Atp(point)) => {
                        (keys, Some((point.kind, point.to_geojson_line()?)), None)
                    }
                })
            })
            .collect::<Result<_>>()?;
        for (keys, line, deletion) in rows {
            if let Some(keys) = keys {
                index.add(keys);
            }
            deletions.extend(deletion);
            let Some((kind, line)) = line else {
                continue;
            };
            if kind == Kind::Matched {
                num_matched += 1;
            } else {
                num_unmatched += 1;
            }
            writer.write_all(line.as_bytes())?;
        }
        base += batch.num_rows() as u64;
        progress_bar.inc(batch.num_rows() as u64);
    }
    let num_deletion = deletions.len() as u64;
    let mut num_attributed = 0u64;
    for (mut point, attribution) in deletions {
        point.spiders = index.spiders_of(&attribution);
        if !point.spiders.is_empty() {
            num_attributed += 1;
        }
        writer.write_all(point.to_geojson_line()?.as_bytes())?;
    }
    writer.flush()?;
    drop(writer);
    rename(&tmp, &out)?;
    progress_bar.finish_with_message(format!(
        "{num_matched} matched, {num_unmatched} unmatched without an edit, \
         {num_deletion} deletion candidates"
    ));
    log::info!(
        elapsed_seconds = start.elapsed().as_secs_f64(),
        matched = num_matched,
        unmatched = num_unmatched,
        deletion_candidates = num_deletion,
        deletion_candidates_with_spider = num_attributed;
        "edits_context: done"
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUPERMARKET: &[(&str, &str)] = &[("shop", "supermarket")];
    const POST_OFFICE: &[(&str, &str)] = &[("amenity", "post_office")];
    const POST_BOX: &[(&str, &str)] = &[("amenity", "post_box")];

    fn refs<'a>(
        tags: &'a [(&'a str, &'a str)],
    ) -> impl Iterator<Item = (&'a str, &'a str)> + Clone {
        tags.iter().copied()
    }

    fn keys(
        spider: &str,
        country: Option<Country>,
        tags: &[(&str, &str)],
        wikidata: &[u64],
        names: &[&str],
    ) -> AtpKeys {
        AtpKeys {
            spider: spider.to_string(),
            country,
            wikidata: wikidata.to_vec(),
            names: names.iter().map(|n| n.to_string()).collect(),
            swiss: false,
            kind: PlaceKind::of_atp(refs(tags)),
        }
    }

    fn attribution(
        rule: &str,
        country: Option<Country>,
        tags: &[(&str, &str)],
        wikidata: &[u64],
        names: &[&str],
    ) -> Attribution {
        let mut osm_tags: Vec<(&str, &str)> = tags.to_vec();
        osm_tags.push(("brand", "X"));
        Attribution {
            country,
            rule: Some(rule.to_string()),
            wikidata: wikidata.to_vec(),
            names: names.iter().map(|n| n.to_string()).collect(),
            kind: PlaceKind::of_osm(osm_tags.iter().copied()),
        }
    }

    #[test]
    fn test_spider_index() {
        let (ch, de) = (Some(Country::SWITZERLAND), country(13.4, 52.5));
        let mut index = SpiderIndex::default();
        index.add(keys("denner_ch", ch, SUPERMARKET, &[379911], &["denner"]));
        index.add(keys("denner_ch", ch, SUPERMARKET, &[379911], &["denner"]));
        index.add(keys("migros_ch", ch, SUPERMARKET, &[680727], &["migros"]));
        index.add(keys("b_ch", ch, SUPERMARKET, &[379911], &[]));
        index.add(keys("denner_de", de, SUPERMARKET, &[379911], &["denner"]));
        index.add(keys("post_ch", ch, POST_OFFICE, &[614803], &["die post"]));
        index.add(keys(
            "post_boxes_ch",
            ch,
            POST_BOX,
            &[614803],
            &["die post"],
        ));
        index.add(AtpKeys {
            swiss: true,
            ..keys("opentransportdata_swiss", ch, &[], &[], &[])
        });

        // By Wikidata ID and country, every spider with the ID there.
        let a = attribution("wikidata", ch, SUPERMARKET, &[379911], &[]);
        assert_eq!(index.spiders_of(&a), ["b_ch", "denner_ch"]);
        let a = attribution("wikidata", de, SUPERMARKET, &[379911, 680727], &[]);
        assert_eq!(index.spiders_of(&a), ["denner_de"]);
        // Only the spiders with features of the same kind.
        let a = attribution("wikidata", ch, POST_OFFICE, &[614803], &[]);
        assert_eq!(index.spiders_of(&a), ["post_ch"]);
        let a = attribution("wikidata", ch, POST_BOX, &[614803], &[]);
        assert_eq!(index.spiders_of(&a), ["post_boxes_ch"]);
        // If none has, all of them.
        let a = attribution("wikidata", ch, &[("amenity", "atm")], &[614803], &[]);
        assert_eq!(index.spiders_of(&a), ["post_boxes_ch", "post_ch"]);
        // By name, only the spiders with the name in the country.
        let a = attribution("name", ch, SUPERMARKET, &[], &["denner"]);
        assert_eq!(index.spiders_of(&a), ["denner_ch"]);
        let a = attribution("name", ch, SUPERMARKET, &[], &["coop"]);
        assert!(index.spiders_of(&a).is_empty());
        // The Swiss rules, to the spiders of the register.
        for rule in ["swiss_transit_id", "swiss_transit_stop"] {
            let a = attribution(rule, ch, &[], &[], &[]);
            assert_eq!(index.spiders_of(&a), ["opentransportdata_swiss"]);
        }
        let a = attribution("some_future_rule", ch, SUPERMARKET, &[379911], &["denner"]);
        assert!(index.spiders_of(&a).is_empty());
    }

    /// A matched point at a supermarket in Zurich.
    fn matched() -> ContextPoint {
        ContextPoint {
            fid: 7,
            kind: Kind::Matched,
            icon: "maki-grocery".to_string(),
            class: "shopping",
            importance: 0.46,
            point: geo::point!(x: 8.54, y: 47.37),
            spiders: vec!["denner_ch".to_string()],
            wikidata: Vec::new(),
            detail: Some(BlockRef {
                offset: 123_456_789_012,
                length: 4321,
            }),
        }
    }

    #[test]
    fn point_has_its_block_and_keys() -> Result<()> {
        let feature: Value = serde_json::from_str(&matched().to_geojson_line()?)?;
        assert_eq!(
            feature["geometry"],
            serde_json::json!({"type": "Point", "coordinates": [8.54, 47.37]})
        );
        assert_eq!(
            feature["properties"],
            serde_json::json!({
                "fid": 7, "kind": "matched", "class": "shopping",
                "icon": "maki-grocery", "importance": 0.5,
                "detail_offset": 123_456_789_012_u64, "detail_length": 4321,
                "spider": "denner_ch"
            })
        );
        Ok(())
    }

    #[test]
    fn deletion_candidate_has_its_keys() -> Result<()> {
        let point = ContextPoint {
            kind: Kind::DeletionCandidate,
            spiders: vec!["denner_ch".to_string(), "denner_li".to_string()],
            wikidata: vec!["Q379911".to_string()],
            ..matched()
        };
        let feature: Value = serde_json::from_str(&point.to_geojson_line()?)?;
        let props = &feature["properties"];
        assert_eq!(props["kind"], "deletion_candidate");
        assert_eq!(props["spider"], "denner_ch;denner_li");
        assert_eq!(props["wikidata"], "Q379911");
        Ok(())
    }
}
