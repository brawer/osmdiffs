//! The `context` layer of `edits.pmtiles`: the AllThePlaces features
//! that led to no edit, so that a map of the edits also shows where
//! AllThePlaces and OpenStreetMap already agree, and which AllThePlaces
//! features we left alone, and the OpenStreetMap features that may be
//! gone. See `docs/outputs/EDITS_TILES.md`.
//!
//! Each row of `conflated.parquet` with an AllThePlaces side that led
//! to no edit becomes one point:
//!
//! - `kind: "matched"`, at the OpenStreetMap feature, for a match
//!   whose OpenStreetMap feature got no modify;
//! - `kind: "unmatched"`, at the AllThePlaces feature, for one that
//!   OpenStreetMap lacks and that became no create.
//!
//! with `reason` saying why there's no edit. For create candidates, the
//! edits step records the reason per row (`edits::create::Outcome`).
//!
//! Each row without an AllThePlaces side, an OpenStreetMap feature that
//! may be gone (see `conflate::deletion`), becomes a point of
//! `kind: "deletion_candidate"` at the OpenStreetMap feature, with the
//! `rule` that flagged it. All of them, until the edits step suggests
//! deleting some ([#1044](https://github.com/brawer/osmdiffs/issues/1044)).
//! A deletion candidate exists because some spider lacks the feature,
//! so it gets the spiders whose features made the rule apply, as
//! `spider_stats` counts them ([`SpiderIndex`]): a spider page can then
//! show where the spider may have lost places. Since that takes every
//! row's AllThePlaces side, the deletion candidates are written after
//! all the other points.
//!
//! In the detail, a matched point whose AllThePlaces position is
//! [`MIN_CONNECTOR_LENGTH_METERS`] or more away also gets a line from
//! there (`part: "link"`), as an edit does, and a point whose
//! AllThePlaces position was corrected before matching carries
//! `position` and `position_shift_deg`, as the `part: "atp"` features
//! of `conflated.pmtiles` do, so that a viewer can draw where
//! AllThePlaces put the place. An unmatched point that OpenStreetMap
//! lacks (`missing_in_osm`) stays where AllThePlaces put it, but if its
//! spider gives Google Maps camera centers, it carries
//! `likely_shift_deg`, the spider's offset turned around, so that a
//! viewer can warn that the place is likely east of the point
//! ([#1296](https://github.com/brawer/osmdiffs/issues/1296)).
//!
//! Every detail point has `detail_offset` and `detail_length`, where
//! the block with its row is in `details.zip` (see `pipeline::details`),
//! so that a click needs one range request.
//!
//! There are about twice as many of these points as edits, so they
//! start at [`CONTEXT_MIN_ZOOM`], in passes of their own: sharing the
//! edits' tiles, they would make tippecanoe drop edits at coarse zooms
//! to keep tiles small.

use super::atp::camera::looks_like_google_camera_coords;
use super::conflate::deletion::{PlaceKind, atp_names, candidate_names, has_swiss_ifopt};
use super::conflated_tiles::{MIN_CONNECTOR_LENGTH_METERS, geometry_to_geojson_line};
use super::details::{BlockRef, DetailBlocks, Details};
use super::edits::create::{self, CreateOutcomes, Outcome};
use super::edits_tiles::{round_shift, wikidata_ids};
use super::id_presets::{Geometry, Presets};
use super::spider_stats::wikidata_ids as wikidata_numbers;
use super::tiles::round_importance;
use crate::utils::countries::{Country, country};
use crate::utils::parquet::{
    get_binary, get_f32, get_f32_if_present, get_optional_f32, get_optional_string, get_string,
    get_string_if_present, get_struct, get_tags, get_u32, get_u64,
};
use crate::{TileLayer, make_progress_bar};
use anyhow::{Context, Result};
use arrow::array::{
    Array, Float32Array, RecordBatch, StringArray, StructArray, TimestampMillisecondArray,
    UInt64Array,
};
use geo::{Centroid, Distance, Haversine, InteriorPoint};
use geo_traits::to_geo::ToGeoGeometry;
use indicatif::MultiProgress;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use rayon::prelude::*;
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::{File, rename};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;
use wkb::reader::read_wkb;

/// The layer's name, in both passes.
const CONTEXT_LAYER_NAME: &str = "context";

/// The coarsest zoom that shows the layer. A z10 tile covers about
/// 40 km, where a dot per place is still readable in a city. Starting
/// at z4 or z6 was measured in
/// `docs/notes/2026-12-03-context-min-zoom.md`: it would keep only 8%
/// to 51% of the points below z7, and the tiles joined with the edits
/// would grow to 868 KB from z4 to z8. z9 is the earliest start whose
/// joined tiles stay under 500 KB, with little room to spare.
pub const CONTEXT_MIN_ZOOM: u8 = 10;

/// The GeoJSON Lines layers [`extract_context_layers`] writes.
pub struct ContextLayers {
    /// Fed to the overview pass, `CONTEXT_MIN_ZOOM` to
    /// `DETAIL_MIN_ZOOM - 1`.
    pub overview: TileLayer,
    /// Fed to the detail pass, `DETAIL_MIN_ZOOM` to `DETAIL_MAX_ZOOM`.
    pub detail: TileLayer,
}

/// The AllThePlaces tags in the detail, enough to label a clicked
/// point. A viewer finds the others under the same `fid` in the z14
/// tile of `conflated.pmtiles`: on the 2026-11-23 planet, all tags
/// would have made the detail 1.24 GB instead of 548 MB.
const ATP_KEYS: [&str; 2] = ["name", "brand"];

/// Why a row of `conflated.parquet` led to no edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reason {
    /// Matched, and the rules found nothing to change in OpenStreetMap.
    NoChange,
    /// The spider looked broken this week, so the edits step left out
    /// all its features.
    UnhealthySpider,
    /// Charge points get no edits for now.
    ChargingStation,
    /// Not matched, and of no kind that we create.
    NoKind,
    /// Not matched, without a position.
    NoPosition,
    /// Not matched, and the create rules left it out.
    Skip(create::Skip),
}

impl Reason {
    fn as_str(self) -> &'static str {
        match self {
            Reason::NoChange => "no_change",
            Reason::UnhealthySpider => "unhealthy_spider",
            Reason::ChargingStation => "charging_station",
            Reason::NoKind => "no_kind",
            Reason::NoPosition => "no_position",
            Reason::Skip(skip) => skip.as_str(),
        }
    }
}

/// The OpenStreetMap side of a row.
struct OsmSide {
    osm_type: String,
    osm_id: u64,
    version: u32,
    tags: Vec<(String, String)>,
    point: Option<geo::Point<f64>>,
}

/// What a point of the layer stands for.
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

/// The AllThePlaces side of a point, `None` for a deletion candidate.
struct AtpSide {
    reason: Reason,
    spider: String,
    fetched: Option<String>,
    relation: String,
    distance_m: Option<f32>,
    /// `match.evidence.position`: how the AllThePlaces position was
    /// corrected before matching, today only `google_camera_coords`.
    position: Option<String>,
    /// `match.evidence.position_shift_deg`: degrees of longitude the
    /// AllThePlaces position was moved east by [`Self::position`].
    position_shift_deg: Option<f32>,
    /// For a feature that OpenStreetMap lacks, degrees of longitude to
    /// add to its position to get where the place likely is, if its
    /// spider gives Google Maps camera centers; see [`LikelyShifts`].
    likely_shift_deg: Option<f32>,
    /// The centroid of `atp_geometry`, rounded to 1e-7 degrees: where
    /// a matched point's link starts.
    point: Option<geo::Point<f64>>,
    tags: Vec<(String, String)>,
}

/// One point of the layer.
struct ContextPoint {
    /// The row in `conflated.parquet`.
    fid: u64,
    kind: Kind,
    icon: String,
    class: &'static str,
    importance: f32,
    /// `match.evidence.rule`.
    rule: Option<String>,
    /// `match.evidence.local_share`, for a deletion candidate of the
    /// brand rules: the share of OpenStreetMap features of the brand
    /// nearby that AllThePlaces matched.
    local_share: Option<f32>,
    atp: Option<AtpSide>,
    osm: Option<OsmSide>,
    point: geo::Point<f64>,
    /// For a deletion candidate, the spiders that it is attributed to;
    /// see [`SpiderIndex`].
    spiders: Vec<String>,
    /// Where the block with the row is in `details.zip`.
    detail: Option<BlockRef>,
}

impl ContextPoint {
    fn kind(&self) -> &'static str {
        self.kind.as_str()
    }

    /// The overview feature: only `kind`, `class` and `importance`.
    fn to_overview_geojson_line(&self) -> Result<String> {
        let mut properties = Map::new();
        properties.insert("kind".to_string(), Value::from(self.kind()));
        properties.insert("class".to_string(), Value::from(self.class));
        properties.insert(
            "importance".to_string(),
            Value::from(round_importance(self.importance)),
        );
        geometry_to_geojson_line(&geo::Geometry::Point(self.point), properties)
    }

    /// The detail features: the point, with what a viewer shows for a
    /// click, and for a matched point, a `part: "link"` line from the
    /// AllThePlaces position if that is at least
    /// [`MIN_CONNECTOR_LENGTH_METERS`] away.
    fn to_detail_geojson_lines(&self) -> Result<Vec<String>> {
        let mut lines = vec![self.to_detail_point_geojson_line()?];
        if self.kind == Kind::Matched
            && let Some(atp_point) = self.atp.as_ref().and_then(|atp| atp.point)
            && Haversine.distance(atp_point, self.point) >= MIN_CONNECTOR_LENGTH_METERS
        {
            let link = geo::Geometry::LineString(geo::LineString::new(vec![
                atp_point.into(),
                self.point.into(),
            ]));
            let mut p = Map::new();
            p.insert("fid".to_string(), Value::from(self.fid));
            p.insert("kind".to_string(), Value::from(self.kind()));
            p.insert("part".to_string(), Value::from("link"));
            lines.push(geometry_to_geojson_line(&link, p)?);
        }
        Ok(lines)
    }

    /// The detail point, with what a viewer shows for a click.
    fn to_detail_point_geojson_line(&self) -> Result<String> {
        let mut p = Map::new();
        p.insert("fid".to_string(), Value::from(self.fid));
        p.insert("kind".to_string(), Value::from(self.kind()));
        if let Some(atp) = &self.atp {
            p.insert("reason".to_string(), Value::from(atp.reason.as_str()));
        }
        p.insert("class".to_string(), Value::from(self.class));
        p.insert("icon".to_string(), Value::from(self.icon.as_str()));
        p.insert(
            "importance".to_string(),
            Value::from(round_importance(self.importance)),
        );
        if let Some(atp) = &self.atp {
            p.insert("spider".to_string(), Value::from(atp.spider.as_str()));
            if let Some(fetched) = &atp.fetched {
                p.insert("fetched".to_string(), Value::from(fetched.as_str()));
            }
            p.insert("relation".to_string(), Value::from(atp.relation.as_str()));
        }
        if !self.spiders.is_empty() {
            p.insert("spider".to_string(), Value::from(self.spiders.join(";")));
        }
        if let Some(rule) = &self.rule {
            p.insert("rule".to_string(), Value::from(rule.as_str()));
        }
        if let Some(d) = self.atp.as_ref().and_then(|atp| atp.distance_m) {
            let d = (f64::from(d) * 10.0).round() / 10.0;
            p.insert("distance_m".to_string(), Value::from(d));
        }
        if let Some(atp) = &self.atp {
            if let Some(position) = &atp.position {
                p.insert("position".to_string(), Value::from(position.as_str()));
            }
            if let Some(shift) = atp.position_shift_deg {
                p.insert(
                    "position_shift_deg".to_string(),
                    Value::from(round_shift(shift)),
                );
            }
            if let Some(shift) = atp.likely_shift_deg {
                p.insert(
                    "likely_shift_deg".to_string(),
                    Value::from(round_shift(shift)),
                );
            }
        }
        if let Some(share) = self.local_share {
            p.insert(
                "local_share".to_string(),
                Value::from(round_importance(share)),
            );
        }
        if let Some(osm) = &self.osm {
            // The matched feature or deletion candidate, or a tenant's
            // host.
            let own = self.kind != Kind::Unmatched;
            let prefix = if own { "osm" } else { "host" };
            p.insert(format!("{prefix}:type"), Value::from(osm.osm_type.as_str()));
            p.insert(format!("{prefix}:id"), Value::from(osm.osm_id));
            if own {
                p.insert("osm:version".to_string(), Value::from(osm.version));
            }
            let name = osm.tags.iter().find(|(k, _)| k == "name");
            match (self.kind, name) {
                // A deletion candidate has no AllThePlaces name to
                // label it.
                (Kind::DeletionCandidate, Some((_, name))) => {
                    p.insert("osm:name".to_string(), Value::from(name.as_str()));
                }
                (Kind::Unmatched, Some((_, name))) => {
                    p.insert("host:name".to_string(), Value::from(name.as_str()));
                }
                _ => {}
            }
        }
        if let Some(detail) = &self.detail {
            detail.insert_into(&mut p);
        }
        if self.kind == Kind::DeletionCandidate
            && let Some(osm) = &self.osm
        {
            // The keys of `edits-by-key.zip` that the deletion candidate
            // is in, as for an edit.
            let ids = wikidata_ids(&osm.tags, &[]);
            if !ids.is_empty() {
                p.insert("wikidata".to_string(), Value::from(ids.join(";")));
            }
        }
        if let Some(atp) = &self.atp {
            for (k, v) in &atp.tags {
                if ATP_KEYS.contains(&k.as_str()) {
                    p.insert(format!("atp:{k}"), Value::from(v.as_str()));
                }
            }
        }
        geometry_to_geojson_line(&geo::Geometry::Point(self.point), p)
    }
}

/// What a row needs to decide whether it's in the layer, beyond itself.
struct RowContext<'a> {
    /// The OpenStreetMap features that `edits.parquet` modifies.
    modified: &'a HashSet<(String, u64)>,
    outcomes: &'a CreateOutcomes,
    unhealthy: &'a BTreeSet<String>,
    presets: &'a Presets,
    likely_shifts: &'a LikelyShifts,
    /// The blocks of `details.zip`.
    blocks: &'a DetailBlocks,
}

/// By spider, for the spiders whose positions look like Google Maps
/// camera centers (`atp::camera::looks_like_google_camera_coords`), how
/// many degrees of longitude to add to a position to get where the
/// place likely is: the negative of `google_camera_coords_offset_deg`
/// in `spider-stats.parquet`, which is AllThePlaces minus
/// OpenStreetMap. `conflate` corrects a feature of such a spider only
/// if it matches at the corrected position; one that matches nowhere
/// stays where AllThePlaces put it, likely 120–300 m west of the place.
#[derive(Debug, Default)]
struct LikelyShifts(HashMap<String, f32>);

impl LikelyShifts {
    fn read(spider_stats: &Path) -> Result<LikelyShifts> {
        let file =
            File::open(spider_stats).with_context(|| format!("could not open {spider_stats:?}"))?;
        let mut shifts = HashMap::new();
        for batch in ParquetRecordBatchReaderBuilder::try_new(file)?.build()? {
            let batch = batch?;
            let column = |name: &str| {
                batch
                    .column_by_name(name)
                    .with_context(|| format!("no column {name} in {spider_stats:?}"))
            };
            let spiders = column("spider")?
                .as_any()
                .downcast_ref::<StringArray>()
                .context("spider is not a string")?;
            let u64s = |name: &str| -> Result<&UInt64Array> {
                column(name)?
                    .as_any()
                    .downcast_ref::<UInt64Array>()
                    .with_context(|| format!("{name} is not UInt64"))
            };
            let exact = u64s("exact_coords_hits")?;
            let hits = u64s("google_camera_coords_hits")?;
            let control = u64s("google_camera_coords_control")?;
            let offset = column("google_camera_coords_offset_deg")?
                .as_any()
                .downcast_ref::<Float32Array>()
                .context("google_camera_coords_offset_deg is not Float32")?;
            for row in 0..batch.num_rows() {
                let value = |a: &UInt64Array| if a.is_valid(row) { a.value(row) } else { 0 };
                if offset.is_valid(row)
                    && looks_like_google_camera_coords(value(exact), value(hits), value(control))
                {
                    shifts.insert(spiders.value(row).to_string(), -offset.value(row));
                }
            }
        }
        Ok(LikelyShifts(shifts))
    }

    /// The likely shift of a feature of `spider` in a row of
    /// `relation`: only one that OpenStreetMap lacks has one. A
    /// `located_in` tenant is where its host matched.
    fn get(&self, spider: &str, relation: &str) -> Option<f32> {
        if relation != "missing_in_osm" {
            return None;
        }
        self.0.get(spider).copied()
    }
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
        osm_id: get_u64(osm_struct, "id", row)?,
        version: get_u32(get_struct(osm_struct, "modified")?, "version", row)?,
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
        rule: rule.clone(),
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
        rule,
        local_share: get_optional_f32(evidence, "local_share", row)?,
        atp: None,
        osm: Some(osm),
        point: round_point(point),
        spiders: Vec::new(),
        detail: ctx.blocks.of_row(fid),
    };
    Ok(Some((point, attribution)))
}

/// What a row of `conflated.parquet` adds to the layer.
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
    let osm = osm_side(batch, row)?;
    let outcome = ctx.outcomes.get(fid);
    if outcome == Outcome::Created {
        return Ok(None);
    }
    if let Some(osm) = &osm
        && relation != "missing_in_osm"
        && ctx.modified.contains(&(osm.osm_type.clone(), osm.osm_id))
        && !matches!(outcome, Outcome::Skipped(_))
    {
        return Ok(None);
    }

    let fetched_struct = get_struct(atp, "fetched")?;
    let spider = get_string(fetched_struct, "spider", row)?;
    let evidence = get_struct(matching, "evidence")?;
    let rule = get_optional_string(evidence, "rule", row)?;
    let atp_tags = get_tags(atp, "tags", row)?;
    let atp_point = read_wkb(&get_binary(batch, "atp_geometry", row)?)
        .ok()
        .and_then(|g| g.to_geometry().centroid());

    // A tenant that became no create is drawn where it would go, like a
    // feature that OSM lacks; any other `located_in` row is a service
    // or partner of its host, drawn at the host.
    let matched = match outcome {
        Outcome::Skipped(_) => false,
        _ => relation != "missing_in_osm" && osm.is_some(),
    };
    let reason = if ctx.unhealthy.contains(&spider) {
        Reason::UnhealthySpider
    } else if rule.as_deref() == Some("charging_station")
        || atp_tags
            .iter()
            .any(|(k, v)| k == "amenity" && v == "charging_station")
    {
        Reason::ChargingStation
    } else if let Outcome::Skipped(skip) = outcome {
        Reason::Skip(skip)
    } else if matched {
        Reason::NoChange
    } else if create::create_category(&atp_tags).is_none() {
        Reason::NoKind
    } else {
        Reason::NoPosition
    };

    let (point, place) = if matched {
        let osm = osm.as_ref().expect("matched rows have an osm side");
        let geometry = Geometry::of_osm_type(&osm.osm_type);
        (osm.point, ctx.presets.place(&osm.tags, geometry))
    } else {
        (atp_point, ctx.presets.place(&atp_tags, Geometry::Point))
    };
    let Some(point) = point else {
        return Ok(None);
    };
    let fetched = fetched_struct
        .column_by_name("timestamp")
        .and_then(|c| c.as_any().downcast_ref::<TimestampMillisecondArray>())
        .filter(|c| c.is_valid(row))
        .and_then(|c| time::UtcDateTime::from_unix_timestamp(c.value(row).div_euclid(1000)).ok())
        .map(|t| t.date().to_string());
    let likely_shift_deg = ctx.likely_shifts.get(&spider, &relation);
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
        rule,
        local_share: None,
        atp: Some(AtpSide {
            reason,
            spider,
            fetched,
            relation,
            distance_m: get_optional_f32(evidence, "distance_m", row)?,
            // Not in files from before the camera correction.
            position: get_string_if_present(evidence, "position", row)?,
            position_shift_deg: get_f32_if_present(evidence, "position_shift_deg", row)?,
            likely_shift_deg,
            point: atp_point.map(round_point),
            tags: atp_tags,
        }),
        osm,
        point: round_point(point),
        spiders: Vec::new(),
        detail: ctx.blocks.of_row(fid),
    })))
}

/// Rounds to 1e-7 degrees, about 1 cm, like the edits.
fn round_point(p: geo::Point<f64>) -> geo::Point<f64> {
    let round = |v: f64| (v * 1e7).round() / 1e7;
    geo::point!(x: round(p.x()), y: round(p.y()))
}

/// The OpenStreetMap features that `edits` modifies.
fn modified_features(edits: &Path) -> Result<HashSet<(String, u64)>> {
    let file = File::open(edits).with_context(|| format!("could not open {edits:?}"))?;
    let mut modified = HashSet::new();
    for batch in ParquetRecordBatchReaderBuilder::try_new(file)?.build()? {
        let batch = batch?;
        let osm: &StructArray = get_struct(&batch, "osm")?;
        for row in 0..batch.num_rows() {
            if osm.is_valid(row) {
                modified.insert((get_string(osm, "type", row)?, get_u64(osm, "id", row)?));
            }
        }
    }
    Ok(modified)
}

/// Scans `conflated` once and writes the overview and detail of the
/// `context` layer, leaving out what led to an edit in `edits`. Reads
/// the create outcomes that `edits::make_edits` wrote, and takes the
/// spiders it left out as `unhealthy` (which `spider_stats` decides).
/// The detail points point to their block in `details.zip`.
#[allow(clippy::too_many_arguments)]
pub fn extract_context_layers(
    conflated: &Path,
    edits: &Path,
    details: &Details,
    spider_stats: &Path,
    unhealthy: &BTreeSet<String>,
    presets: &Path,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<ContextLayers> {
    let layers = ContextLayers {
        overview: TileLayer {
            name: String::from(CONTEXT_LAYER_NAME),
            path: workdir.join("edits-context.jsonl"),
        },
        detail: TileLayer {
            name: String::from(CONTEXT_LAYER_NAME),
            path: workdir.join("edits-context-detail.jsonl"),
        },
    };
    let outcomes_path = create::outcomes_path(workdir);
    if super::is_current(
        &[&layers.overview.path, &layers.detail.path],
        &[
            conflated,
            edits,
            &details.path,
            spider_stats,
            &outcomes_path,
            presets,
        ],
    )? {
        return Ok(layers);
    }
    let start = Instant::now();
    let presets = Presets::open(presets)?;
    let outcomes = CreateOutcomes::read(&outcomes_path)?;
    let modified = modified_features(edits)?;
    let likely_shifts = LikelyShifts::read(spider_stats)?;
    let ctx = RowContext {
        modified: &modified,
        outcomes: &outcomes,
        unhealthy,
        presets: &presets,
        likely_shifts: &likely_shifts,
        blocks: &details.blocks,
    };

    let file = File::open(conflated).with_context(|| format!("could not open {conflated:?}"))?;
    let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
    let num_rows = builder.metadata().file_metadata().num_rows() as u64;
    let progress_bar = make_progress_bar(progress, "edits-context", num_rows, "rows");

    let tmp = |layer: &TileLayer| {
        let mut path = PathBuf::from(&layer.path);
        path.add_extension("tmp");
        path
    };
    let (overview_tmp, detail_tmp) = (tmp(&layers.overview), tmp(&layers.detail));
    let mut overview_w = BufWriter::with_capacity(32768, File::create(&overview_tmp)?);
    let mut detail_w = BufWriter::with_capacity(32768, File::create(&detail_tmp)?);

    let (mut base, mut num_matched, mut num_unmatched) = (0u64, 0u64, 0u64);
    let mut num_links = 0u64;
    let mut index = SpiderIndex::default();
    let mut deletions = Vec::new();
    for batch in builder.build()? {
        let batch = batch?;
        type Lines = (Option<AtpKeys>, Option<(Kind, String, Vec<String>)>);
        let rows: Vec<(Lines, Option<(ContextPoint, Attribution)>)> = (0..batch.num_rows())
            .into_par_iter()
            .map(|row| {
                let fid = base + row as u64;
                let keys = atp_keys(&batch, row)?;
                let point = context_point(&batch, row, fid, &ctx)
                    .with_context(|| format!("could not read row {fid}"))?;
                Ok(match point {
                    None => ((keys, None), None),
                    Some(RowPoint::Deletion(point, attribution)) => {
                        ((keys, None), Some((point, attribution)))
                    }
                    Some(RowPoint::Atp(point)) => (
                        (
                            keys,
                            Some((
                                point.kind,
                                point.to_overview_geojson_line()?,
                                point.to_detail_geojson_lines()?,
                            )),
                        ),
                        None,
                    ),
                })
            })
            .collect::<Result<_>>()?;
        for ((keys, lines), deletion) in rows {
            if let Some(keys) = keys {
                index.add(keys);
            }
            deletions.extend(deletion);
            let Some((kind, overview, detail)) = lines else {
                continue;
            };
            if kind == Kind::Matched {
                num_matched += 1;
            } else {
                num_unmatched += 1;
            }
            overview_w.write_all(overview.as_bytes())?;
            num_links += detail.len() as u64 - 1;
            for line in detail {
                detail_w.write_all(line.as_bytes())?;
            }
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
        overview_w.write_all(point.to_overview_geojson_line()?.as_bytes())?;
        for line in point.to_detail_geojson_lines()? {
            detail_w.write_all(line.as_bytes())?;
        }
    }
    overview_w.flush()?;
    detail_w.flush()?;
    drop((overview_w, detail_w));
    rename(&overview_tmp, &layers.overview.path)?;
    rename(&detail_tmp, &layers.detail.path)?;
    progress_bar.finish_with_message(format!(
        "{num_matched} matched, {num_unmatched} unmatched without an edit, \
         {num_deletion} deletion candidates, {num_links} links"
    ));
    log::info!(
        elapsed_seconds = start.elapsed().as_secs_f64(),
        matched = num_matched,
        unmatched = num_unmatched,
        deletion_candidates = num_deletion,
        deletion_candidates_with_spider = num_attributed,
        links = num_links;
        "edits_context: done"
    );
    Ok(layers)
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

    /// A matched point at a supermarket in Zurich, whose AllThePlaces
    /// position is `atp_point`.
    fn matched(atp_point: Option<geo::Point<f64>>) -> ContextPoint {
        ContextPoint {
            fid: 7,
            kind: Kind::Matched,
            icon: "maki-grocery".to_string(),
            class: "shopping",
            importance: 0.5,
            rule: Some("brand".to_string()),
            local_share: None,
            atp: Some(AtpSide {
                reason: Reason::NoChange,
                spider: "denner_ch".to_string(),
                fetched: None,
                relation: "same".to_string(),
                distance_m: Some(12.0),
                position: None,
                position_shift_deg: None,
                likely_shift_deg: None,
                point: atp_point,
                tags: Vec::new(),
            }),
            osm: None,
            point: geo::point!(x: 8.54, y: 47.37),
            spiders: Vec::new(),
            detail: None,
        }
    }

    fn parse(line: &str) -> Value {
        serde_json::from_str(line).expect("valid GeoJSON")
    }

    #[test]
    fn matched_point_has_link() -> Result<()> {
        let lines = matched(Some(geo::point!(x: 8.5401, y: 47.37))).to_detail_geojson_lines()?;
        assert_eq!(lines.len(), 2);
        let point = parse(&lines[0]);
        assert_eq!(point["geometry"]["type"], "Point");
        assert!(point["properties"].get("part").is_none());
        let link = parse(&lines[1]);
        assert_eq!(link["geometry"]["type"], "LineString");
        assert_eq!(
            link["geometry"]["coordinates"],
            serde_json::json!([[8.5401, 47.37], [8.54, 47.37]])
        );
        assert_eq!(
            link["properties"],
            serde_json::json!({"fid": 7, "kind": "matched", "part": "link"})
        );
        Ok(())
    }

    #[test]
    fn detail_point_points_to_block() -> Result<()> {
        let point = ContextPoint {
            detail: Some(BlockRef {
                offset: 123_456_789_012,
                length: 4321,
            }),
            ..matched(Some(geo::point!(x: 8.5401, y: 47.37)))
        };
        let lines = point.to_detail_geojson_lines()?;
        let props = &parse(&lines[0])["properties"];
        assert_eq!(props["detail_offset"], 123_456_789_012_u64, "{props}");
        assert_eq!(props["detail_length"], 4321, "{props}");
        // Not on the link, nor in the overview.
        let link = &parse(&lines[1])["properties"];
        assert!(link.get("detail_offset").is_none(), "{link}");
        let overview = &parse(&point.to_overview_geojson_line()?)["properties"];
        assert!(overview.get("detail_offset").is_none(), "{overview}");
        Ok(())
    }

    #[test]
    fn no_link_when_close_or_unmatched() -> Result<()> {
        // Under 5 m apart.
        let close = matched(Some(geo::point!(x: 8.54001, y: 47.37)));
        assert_eq!(close.to_detail_geojson_lines()?.len(), 1);
        assert_eq!(matched(None).to_detail_geojson_lines()?.len(), 1);
        // An unmatched point is at the AllThePlaces position already.
        let unmatched = ContextPoint {
            kind: Kind::Unmatched,
            ..matched(Some(geo::point!(x: 8.5401, y: 47.37)))
        };
        assert_eq!(unmatched.to_detail_geojson_lines()?.len(), 1);
        Ok(())
    }

    #[test]
    fn corrected_position() -> Result<()> {
        let mut point = matched(Some(geo::point!(x: 8.5401, y: 47.37)));
        let lines = point.to_detail_geojson_lines()?;
        for line in &lines {
            let props = &parse(line)["properties"];
            assert!(props.get("position").is_none(), "{props}");
            assert!(props.get("position_shift_deg").is_none(), "{props}");
        }
        let atp = point.atp.as_mut().expect("atp side");
        atp.position = Some("google_camera_coords".to_string());
        atp.position_shift_deg = Some(0.002_211_6);
        let lines = point.to_detail_geojson_lines()?;
        let props = &parse(&lines[0])["properties"];
        assert_eq!(props["position"], "google_camera_coords");
        assert_eq!(props["position_shift_deg"], Value::from(0.0022116));
        // Only the point carries them, as only the `part: "atp"`
        // feature does in `conflated.pmtiles`.
        let link = &parse(&lines[1])["properties"];
        assert!(link.get("position").is_none(), "{link}");
        // Never in the overview.
        let overview = parse(&point.to_overview_geojson_line()?);
        assert!(overview["properties"].get("position").is_none());
        Ok(())
    }

    /// Writes a `spider-stats.parquet` with only the columns that
    /// [`LikelyShifts::read`] needs: per spider, `exact_coords_hits`,
    /// `google_camera_coords_hits`, `google_camera_coords_control` and
    /// `google_camera_coords_offset_deg`.
    #[allow(clippy::type_complexity)]
    fn write_spider_stats(
        path: &Path,
        rows: &[(&str, Option<(u64, u64, u64)>, Option<f32>)],
    ) -> Result<()> {
        use arrow::datatypes::{DataType, Field, Schema};
        use parquet::arrow::ArrowWriter;
        use std::sync::Arc;
        let counts = |i: usize| -> UInt64Array {
            rows.iter()
                .map(|(_, c, _)| c.map(|c| [c.0, c.1, c.2][i]))
                .collect()
        };
        let schema = Arc::new(Schema::new(vec![
            Field::new("spider", DataType::Utf8, false),
            Field::new("exact_coords_hits", DataType::UInt64, true),
            Field::new("google_camera_coords_hits", DataType::UInt64, true),
            Field::new("google_camera_coords_control", DataType::UInt64, true),
            Field::new("google_camera_coords_offset_deg", DataType::Float32, true),
        ]));
        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(rows.iter().map(|r| Some(r.0)).collect::<StringArray>()),
                Arc::new(counts(0)),
                Arc::new(counts(1)),
                Arc::new(counts(2)),
                Arc::new(rows.iter().map(|r| r.2).collect::<Float32Array>()),
            ],
        )?;
        let mut writer = ArrowWriter::try_new(File::create(path)?, schema, None)?;
        writer.write(&batch)?;
        writer.close()?;
        Ok(())
    }

    #[test]
    fn likely_shifts() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("spider-stats.parquet");
        write_spider_stats(
            &path,
            &[
                // Counts from the production run of 2026-11-15, as in
                // `atp::camera`.
                ("aspen_dental_us", Some((379, 85, 0)), Some(-0.0022)),
                ("pepco", Some((1089, 81, 11)), Some(-0.0021)),
                // Flagged, but without an offset.
                ("no_offset", Some((0, 16, 3)), None),
                // Not in `spider-counts.tsv`.
                ("no_counts", None, None),
            ],
        )?;
        let shifts = LikelyShifts::read(&path)?;
        assert_eq!(shifts.0.len(), 1);
        assert_eq!(
            shifts.get("aspen_dental_us", "missing_in_osm"),
            Some(0.0022)
        );
        assert_eq!(shifts.get("aspen_dental_us", "located_in"), None);
        assert_eq!(shifts.get("aspen_dental_us", "same"), None);
        assert_eq!(shifts.get("pepco", "missing_in_osm"), None);
        assert_eq!(shifts.get("no_offset", "missing_in_osm"), None);
        assert_eq!(shifts.get("no_counts", "missing_in_osm"), None);
        Ok(())
    }

    #[test]
    fn likely_shift_on_unmatched_point() -> Result<()> {
        let mut point = ContextPoint {
            kind: Kind::Unmatched,
            ..matched(None)
        };
        let atp = point.atp.as_mut().expect("atp side");
        atp.relation = "missing_in_osm".to_string();
        atp.spider = "aspen_dental_us".to_string();
        let props = &parse(&point.to_detail_geojson_lines()?[0])["properties"];
        assert!(props.get("likely_shift_deg").is_none(), "{props}");

        let atp = point.atp.as_mut().expect("atp side");
        atp.likely_shift_deg = Some(0.002_211_64);
        let lines = point.to_detail_geojson_lines()?;
        assert_eq!(lines.len(), 1);
        let props = &parse(&lines[0])["properties"];
        assert_eq!(props["likely_shift_deg"], Value::from(0.0022116));
        // Unlike a corrected position, the point wasn't moved.
        assert!(props.get("position").is_none(), "{props}");
        assert!(props.get("position_shift_deg").is_none(), "{props}");
        let overview = parse(&point.to_overview_geojson_line()?);
        assert!(overview["properties"].get("likely_shift_deg").is_none());
        Ok(())
    }
}
