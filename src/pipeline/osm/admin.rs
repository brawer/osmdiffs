//! Builds the admin-unit table, an [AdminTable] of OpenStreetMap's
//! administrative boundaries and place areas, for finding the city,
//! district or neighbourhood that an AllThePlaces feature lies in
//! ([brawer/osmdiffs#1188](https://github.com/brawer/osmdiffs/issues/1188);
//! see `docs/notes/2026-12-12-admin-units.md`).
//!
//! A *unit* is either
//!
//! - a relation tagged `boundary=administrative` with an `admin_level`
//!   and a `name`, of kind `admin_level=N`;
//! - a `type=multipolygon` or `type=boundary` relation with one of the
//!   [PLACE_KINDS] as `place`, and a `name`, of kind `place=…`; or
//! - a closed way with one of the [PLACE_KINDS] and a `name`.
//!
//! As for the street-name index, most of the reading rides along with
//! `prune.rs`, which decompresses every blob of the planet anyway:
//!
//! 1. While pruning relations, keep the IDs of the [is_ring_member]
//!    ways of every unit relation (`osm-prune.admin-ways`).
//! 2. While pruning ways, keep the IDs of the nodes of those ways, and
//!    of closed place ways (`osm-prune.admin-nodes`).
//! 3. While pruning nodes, keep the positions of those nodes
//!    (`osm-prune.admin-coords`).
//!
//! Then [build] makes two passes of its own:
//!
//! 4. Over the ways: store each member way as a line, simplified by
//!    [WAY_TOLERANCE_METERS] ([simplify_way]), and turn each closed
//!    place way into a unit.
//! 5. Over the relations: stitch the member lines of each unit relation
//!    into a polygon, with the same [GeometryBuilder] as the feature
//!    index.
//!
//! Every polygon is simplified ([simplify]), grown by a few meters
//! more than simplification may have moved its border ([grow]), and
//! covered by S2 cells ([covering]) before it goes into the table.

use super::prune::Prunings;
use super::streets::is_language_name_key;
use super::{BlobReader, encode_feature_id};
use crate::geometry::{GeometryBuilder, PolygonFill, build_line, build_ring};
use crate::make_progress_bar;
use crate::matchers::address::estate_key;
use crate::matchers::street::{MATCH_KEY_VERSION, match_key};
use crate::pipeline::{EXTERNAL_SORT_CHUNK_BYTES, earliest_modified};
use crate::tables::{AdminTable, AdminTableWriter, GeometryTable, NameKind, NewAdminUnit};
use anyhow::{Ok, Result};
use geo::algorithm::buffer::{BufferStyle, LineJoin};
use geo::{
    Area, BoundingRect, Buffer, ChamberlainDuquetteArea, Contains, CoordsIter, Geometry,
    Intersects, MultiPolygon, Polygon, Rect, Simplify, Translate, Validation, coord,
};
use indicatif::MultiProgress;
use osm_pbf_iter::{Blob, Primitive, PrimitiveBlock, RelationMemberType};
use rayon::prelude::*;
use s2::cell::Cell;
use s2::cellid::CellID;
use s2::cellunion::CellUnion;
use s2::region::RegionCoverer;
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::sync_channel;
use std::thread;

/// The values of `place` that make a named area a unit. Left out are
/// places that aren't settlements or parts of one, such as `island`,
/// `square` or `farm`.
pub(super) const PLACE_KINDS: &[&str] = &[
    "state",
    "province",
    "region",
    "county",
    "district",
    "municipality",
    "city",
    "town",
    "village",
    "hamlet",
    "borough",
    "suburb",
    "quarter",
    "neighbourhood",
];

/// At most this many S2 cells cover a unit of one polygon; see
/// [covering_budget].
const MAX_COVERING_CELLS: usize = 32;

/// How many more cells a unit may have for each polygon beyond its
/// first, so that a far-away island gets cells of its own instead of
/// one coarse cell that also spans the ocean and other countries.
const COVERING_CELLS_PER_EXTRA_POLYGON: usize = 4;

/// At most this many S2 cells cover any unit, however many polygons it
/// has.
const MAX_MULTIPOLYGON_COVERING_CELLS: usize = 256;

/// The finest S2 level of a covering cell, about 150 m across. A finer
/// border cell would save few polygon tests.
const MAX_COVERING_LEVEL: u64 = 16;

/// Bounds of the simplification tolerance, in meters; see [simplify].
const MIN_TOLERANCE_METERS: f64 = 5.0;
const MAX_TOLERANCE_METERS: f64 = 200.0;

/// How far simplifying a member way may move it, in meters; see
/// [simplify_way].
const WAY_TOLERANCE_METERS: f64 = 5.0;

/// How much farther than the two simplifications, of its member ways
/// and of itself, [grow] moves a polygon's border outwards, in meters.
const GROW_MARGIN_METERS: f64 = 5.0;

/// Tolerance of the clean-up after growing, in meters; see [grow].
/// Must be well below [GROW_MARGIN_METERS].
const REGROW_TOLERANCE_METERS: f64 = 1.0;

/// Meters per degree of latitude, roughly.
const METERS_PER_DEGREE: f64 = 111_320.0;

/// Path, within `workdir`, of the admin-unit table.
pub(crate) fn path(workdir: &Path) -> PathBuf {
    workdir.join("osm-admin-units.table")
}

/// Path, within `workdir`, of the lines of the member ways of unit
/// relations, which [build] writes in its way pass and reads in its
/// relation pass.
fn ways_path(workdir: &Path) -> PathBuf {
    workdir.join("osm-admin.ways.geometry")
}

/// The kind of unit that a relation with `tags` is, if it is one:
/// `admin_level=8` for a named `boundary=administrative` with
/// `admin_level=8`, `place=suburb` for a named multipolygon or boundary
/// relation with `place=suburb`.
pub(super) fn relation_kind<'t>(tags: impl Iterator<Item = (&'t str, &'t str)>) -> Option<String> {
    let (mut boundary, mut admin_level, mut place, mut rel_type, mut name) =
        (None, None, None, None, false);
    for (key, value) in tags {
        match key {
            "boundary" => boundary = Some(value),
            "admin_level" => admin_level = Some(value.trim()),
            "place" => place = Some(value),
            "type" => rel_type = Some(value),
            "name" => name = !value.trim().is_empty(),
            _ => {}
        }
    }
    if !name {
        return None;
    }
    if boundary == Some("administrative")
        && let Some(level) = admin_level
        && level.parse::<u8>().is_ok_and(|l| (1..=15).contains(&l))
    {
        return Some(format!("admin_level={level}"));
    }
    match (rel_type, place) {
        (Some("multipolygon" | "boundary"), Some(place)) if PLACE_KINDS.contains(&place) => {
            Some(format!("place={place}"))
        }
        _ => None,
    }
}

/// The kind of unit that a closed way with `tags` is, if it is one:
/// `place=suburb` for a named `place=suburb`.
pub(super) fn place_way_kind<'t>(tags: impl Iterator<Item = (&'t str, &'t str)>) -> Option<String> {
    let (mut place, mut name) = (None, false);
    for (key, value) in tags {
        match key {
            "place" => place = Some(value),
            "name" => name = !value.trim().is_empty(),
            _ => {}
        }
    }
    let place = place.filter(|p| name && PLACE_KINDS.contains(p))?;
    Some(format!("place={place}"))
}

/// Whether a way `refs` could be a ring: closed, with at least three
/// distinct nodes.
pub(super) fn is_closed(refs: &[i64]) -> bool {
    refs.len() >= 4 && refs.first() == refs.last()
}

/// Whether a relation member with `role` is part of the unit's border.
/// Boundary relations also have `subarea` members, the units inside,
/// and `admin_centre` or `label` nodes; those aren't part of the
/// polygon, and a `subarea` would otherwise become a hole.
pub(super) fn is_ring_member(role: &str) -> bool {
    matches!(role, "outer" | "inner" | "")
}

/// The kind of name that `key` holds, if a unit's name: `name`,
/// `official_name`, `int_name` and, for units at `admin_level` 6 or
/// lower (states, provinces, counties), `ref` and `ISO3166-2` (see
/// [unit_ref]) are current; `alt_name`, `short_name`, `loc_name`, `nat_name` and
/// `reg_name` are alternative; `old_name` is historic. Each may also
/// come in a single language, such as `name:fr` or `old_name:de`.
fn name_kind(key: &str, high: bool) -> Option<NameKind> {
    let (base, lang) = key.split_once(':').unwrap_or((key, ""));
    if !lang.is_empty() && !is_language_name_key(&format!("name:{lang}")) {
        return None;
    }
    match base {
        "name" | "official_name" | "int_name" => Some(NameKind::Current),
        "ref" | "ISO3166-2" if high && lang.is_empty() => Some(NameKind::Current),
        "alt_name" | "short_name" | "loc_name" | "nat_name" | "reg_name" => {
            Some(NameKind::Alternative)
        }
        "old_name" => Some(NameKind::Historic),
        _ => None,
    }
}

/// A name of a unit, for matching: the name, its kind, and the name
/// that a match on it should give, as OSM spells it; see [unit_names].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct UnitName<'t> {
    pub value: &'t str,
    pub kind: NameKind,
    pub output: &'t str,
}

/// The names of a unit with `tags`, its `name` first, with their kinds
/// (see [name_kind]) and outputs. A value with several names, separated
/// by `;` as in `alt_name=Bienne;Biel`, gives each of them. A name that
/// comes up again keeps its first kind and output. No names without a
/// `name`.
///
/// The output of a name is what a match on it should be written as: a
/// name in one language, such as `name:fr=Bienne`, gives itself; other
/// names give the `name` in their language, so `old_name:fr` gives
/// `name:fr` if there is one; all else gives the unit's `name`, so an
/// old name is written as the current one. A [unit_ref] gives itself.
pub(super) fn unit_names<'t>(
    kind: &str,
    tags: impl Iterator<Item = (&'t str, &'t str)> + Clone,
) -> Vec<UnitName<'t>> {
    let mut names: Vec<UnitName<'t>> = Vec::new();
    let mut push = |value: &'t str, kind: NameKind, output: &'t str| {
        for value in value.split(';').map(str::trim) {
            if !value.is_empty() && !names.iter().any(|n| n.value == value) {
                names.push(UnitName {
                    value,
                    kind,
                    output,
                });
            }
        }
    };
    let find = |key: &str| tags.clone().find(|(k, _)| *k == key).map(|(_, v)| v.trim());
    let Some(name) = find("name").filter(|n| !n.is_empty()) else {
        return Vec::new();
    };
    push(name, NameKind::Current, name);
    let high = kind
        .strip_prefix("admin_level=")
        .and_then(|l| l.parse::<u8>().ok())
        .is_some_and(|l| l <= 6);
    // Current names first, so that a name that is also an old name
    // counts as current.
    for wanted in [NameKind::Current, NameKind::Alternative, NameKind::Historic] {
        for (key, value) in tags.clone() {
            if key == "ref" || key == "ISO3166-2" || name_kind(key, high) != Some(wanted) {
                continue; // codes: see below
            }
            let output = match key.split_once(':') {
                Some(("name", _)) => value.trim(),
                Some((_, lang)) => find(&format!("name:{lang}"))
                    .filter(|n| !n.is_empty() && !n.contains(';'))
                    .unwrap_or(name),
                None => name,
            };
            push(value, wanted, output);
        }
    }
    if let Some(code) = unit_ref(kind, tags.clone()) {
        push(code, NameKind::Current, code);
    }
    names
}

/// The unit's names in single languages, such as `("fr", "Bienne")`
/// for `name:fr=Bienne`, for output.
pub(super) fn localized_names<'t>(
    tags: impl Iterator<Item = (&'t str, &'t str)>,
) -> Vec<(&'t str, &'t str)> {
    tags.filter(|(k, _)| is_language_name_key(k))
        .filter_map(|(k, v)| {
            let v = v.trim();
            (!v.is_empty()).then(|| (&k["name:".len()..], v))
        })
        .collect()
}

/// The code that addresses use for a unit with `tags`, if it is at
/// `admin_level` 6 or lower: its `ref`, such as `CA` for California or
/// `ZH` for the canton of Zürich, or else the part of its `ISO3166-2`
/// after the country, such as `NSW` for `AU-NSW`. In many countries,
/// `addr:state` is this code rather than the name.
pub(super) fn unit_ref<'t>(
    kind: &str,
    tags: impl Iterator<Item = (&'t str, &'t str)> + Clone,
) -> Option<&'t str> {
    let high = kind
        .strip_prefix("admin_level=")
        .and_then(|l| l.parse::<u8>().ok())
        .is_some_and(|l| l <= 6);
    if !high {
        return None;
    }
    let find = |key: &str| {
        tags.clone()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.trim())
            .filter(|v| !v.is_empty() && !v.contains(';'))
    };
    find("ref").or_else(|| {
        find("ISO3166-2")
            .and_then(|iso| iso.split_once('-'))
            .map(|(_, code)| code)
            .filter(|c| !c.is_empty())
    })
}

/// Folded words that end a Turkish neighbourhood's name, as in
/// `Kiremitli Mahallesi`; see [match_keys].
const MAHALLE_WORDS: &[&str] = &["mahallesi", "mahalle", "mah", "mh"];

/// The match keys of a unit with `names`, with their kinds and outputs;
/// see [match_key]. A name that ends in one of the [MAHALLE_WORDS] also
/// gives a key without it, since addresses often leave it out. So does
/// a Bulgarian housing estate whose name starts with `ж.к.`, `жк` or
/// `кв.` ([estate_key]): `ж.к. Люлин 6` also gives `люлин 6`.
pub(super) fn match_keys(names: &[UnitName]) -> Vec<(String, NameKind, String)> {
    let mut keys: Vec<(String, NameKind, String)> = Vec::new();
    for n in names {
        let key = match_key(n.value);
        if key.is_empty() {
            continue;
        }
        if let Some((base, last)) = key.rsplit_once(' ')
            && MAHALLE_WORDS.contains(&last)
        {
            keys.push((base.to_string(), n.kind, n.output.to_string()));
        }
        if let Some(base) = estate_key(&key) {
            keys.push((base.to_string(), n.kind, n.output.to_string()));
        }
        keys.push((key, n.kind, n.output.to_string()));
    }
    keys
}

/// What a unit is called, ready for [make_unit].
#[derive(Clone, Debug, Default)]
pub(super) struct Names {
    /// The unit's `name`.
    name: String,
    /// See [unit_ref].
    reference: Option<String>,
    /// See [localized_names].
    localized: Vec<(String, String)>,
    /// See [match_keys].
    keys: Vec<(String, NameKind, String)>,
    /// See [wikidata_id].
    wikidata_id: Option<u64>,
    /// See [iso3166_1].
    iso3166_1: Option<String>,
    /// See [iso3166_2].
    iso3166_2: Option<String>,
    /// See [claimed_by].
    claimed_by: Vec<String>,
}

impl Names {
    /// Just a `name`, for tests.
    #[cfg(test)]
    pub(super) fn simple(name: &str) -> Names {
        Names::of("place=suburb", [("name", name)].into_iter()).expect("names")
    }

    /// The names of a unit of `kind` with `tags`, if it has a `name`.
    pub(super) fn of<'t>(
        kind: &str,
        tags: impl Iterator<Item = (&'t str, &'t str)> + Clone,
    ) -> Option<Names> {
        let names = unit_names(kind, tags.clone());
        let first = names.first()?;
        Some(Names {
            name: first.value.to_string(),
            reference: unit_ref(kind, tags.clone()).map(String::from),
            localized: localized_names(tags.clone())
                .into_iter()
                .map(|(l, n)| (l.to_string(), n.to_string()))
                .collect(),
            keys: match_keys(&names),
            wikidata_id: wikidata_id(tags.clone()),
            iso3166_1: iso3166_1(tags.clone()).map(String::from),
            iso3166_2: iso3166_2(tags.clone()).map(String::from),
            claimed_by: claimed_by(tags).map(String::from).collect(),
        })
    }
}

/// The unit's ISO 3166-1 alpha-2 code, such as `CH`, from its
/// `ISO3166-1:alpha2` tag, or else its `ISO3166-1` tag, if that is two
/// capital letters.
pub(super) fn iso3166_1<'t>(
    tags: impl Iterator<Item = (&'t str, &'t str)> + Clone,
) -> Option<&'t str> {
    let find = |key: &str| tags.clone().find(|(k, _)| *k == key).map(|(_, v)| v.trim());
    let value = find("ISO3166-1:alpha2").or_else(|| find("ISO3166-1"))?;
    (value.len() == 2 && value.bytes().all(|b| b.is_ascii_uppercase())).then_some(value)
}

/// The unit's ISO 3166-2 code, such as `CH-ZH`, from its `ISO3166-2`
/// tag, if that is one code: two capital letters for the country, a
/// hyphen, and one to three capital letters or digits.
pub(super) fn iso3166_2<'t>(mut tags: impl Iterator<Item = (&'t str, &'t str)>) -> Option<&'t str> {
    let (_, value) = tags.find(|(k, _)| *k == "ISO3166-2")?;
    let value = value.trim();
    let (country, code) = value.split_once('-')?;
    let valid = country.len() == 2
        && country.bytes().all(|b| b.is_ascii_uppercase())
        && (1..=3).contains(&code.len())
        && code
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
    valid.then_some(value)
}

/// The ISO 3166-1 codes of the countries that claim the unit, from its
/// `claimed_by` tag, such as `RU` or, for `UA;RU`, both; values that
/// are not two capital letters are skipped.
pub(super) fn claimed_by<'t>(
    mut tags: impl Iterator<Item = (&'t str, &'t str)>,
) -> impl Iterator<Item = &'t str> {
    let value = tags
        .find(|(k, _)| *k == "claimed_by")
        .map_or("", |(_, v)| v);
    value
        .split(';')
        .map(str::trim)
        .filter(|c| c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase()))
}

/// The number of the unit's Wikidata item, such as 39 for
/// `wikidata=Q39` (Switzerland), if its `wikidata` tag names exactly
/// one item.
pub(super) fn wikidata_id<'t>(mut tags: impl Iterator<Item = (&'t str, &'t str)>) -> Option<u64> {
    let (_, value) = tags.find(|(k, _)| *k == "wikidata")?;
    let digits = value.trim().strip_prefix('Q')?;
    if digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|id| *id > 0)
}

/// `geometry` simplified with the Douglas–Peucker algorithm, with a
/// tolerance of 1% of the square root of its area, but at least
/// [MIN_TOLERANCE_METERS] and at most [MAX_TOLERANCE_METERS]: about 7 m
/// for a neighbourhood of 0.5 km², 45 m for a municipality of 20 km²,
/// and 200 m for a canton. A polygon that would collapse, or become
/// invalid, stays as it was: Douglas–Peucker can make a small ring cross
/// itself, and [grow]'s buffer then drops it, as it did with an exclave
/// of Oberegg (#1238). Returns the simplified polygons and the
/// tolerance, in degrees.
///
/// Why Douglas–Peucker and not Visvalingam–Whyatt, which cartographers
/// tend to prefer: Douglas–Peucker bounds how far the border can move,
/// since every dropped vertex lies within the tolerance of the
/// simplified border, and [grow] relies on that bound to never miss a
/// feature inside the unit. Visvalingam–Whyatt drops vertices by the
/// area of the triangle they span, which bounds no distance: a long,
/// thin sliver has little area and would be cut off. Douglas–Peucker's
/// spiky look doesn't matter here, as nobody sees these polygons.
pub(super) fn simplify(geometry: &MultiPolygon) -> (MultiPolygon, f64) {
    let area = geometry.chamberlain_duquette_unsigned_area();
    let meters = (0.01 * area.sqrt()).clamp(MIN_TOLERANCE_METERS, MAX_TOLERANCE_METERS);
    let epsilon = meters / METERS_PER_DEGREE;
    let simplified = MultiPolygon::new(
        geometry
            .iter()
            .map(|polygon| {
                let simplified = polygon.simplify(epsilon);
                let ok = simplified.exterior().0.len() >= 4
                    && simplified.interiors().iter().all(|r| r.0.len() >= 4)
                    && simplified.is_valid();
                if ok { simplified } else { polygon.clone() }
            })
            .collect(),
    );
    (simplified, epsilon)
}

/// `line`, a member way as built by [build_line], simplified with the
/// Douglas–Peucker algorithm by [WAY_TOLERANCE_METERS]. Simplifying
/// each way once, before the relations stitch it, saves work: a way
/// belongs to 3.4 unit relations on average, and the Swiss extract
/// assembles 2.9 times faster (#1229). Douglas–Peucker keeps the end
/// points, where ways meet, so stitching works as before, and it keeps
/// every dropped vertex within the tolerance, which [grow] adds to its
/// distance. A closed way that would collapse stays as it was.
pub(super) fn simplify_way(line: Geometry) -> Geometry {
    let epsilon = WAY_TOLERANCE_METERS / METERS_PER_DEGREE;
    let simplify = |line: geo::LineString| {
        let simplified = line.simplify(epsilon);
        if line.is_closed() && simplified.0.len() < 4 {
            line
        } else {
            simplified
        }
    };
    match line {
        Geometry::LineString(l) => Geometry::LineString(simplify(l)),
        Geometry::MultiLineString(m) => {
            Geometry::MultiLineString(m.into_iter().map(simplify).collect())
        }
        other => other,
    }
}

/// `geometry` grown outwards by `tolerance` degrees, and then by
/// [WAY_TOLERANCE_METERS] and [GROW_MARGIN_METERS] more. Douglas–Peucker
/// keeps every dropped vertex within its tolerance of the simplified
/// line, both when [simplify_way] simplified the member ways and when
/// [simplify] simplified the polygon, so the original border is at most
/// the sum of both tolerances away, and the grown
/// polygon contains the whole original one: a feature inside the
/// original unit is never missed. The price is that a feature up to
/// that far outside the unit may be found in it too, as in the unit
/// next door. Both the tolerance and the buffer are measured in
/// degrees, as if longitude and latitude were the same, so they match.
///
/// Corners stay sharp (miter joins), but the buffer still cuts many
/// gentle corners into two points close together, which would double
/// the vertices. A second Douglas–Peucker pass with a tolerance of
/// [REGROW_TOLERANCE_METERS] merges them again; it moves the border by
/// less than the margin, so the guarantee holds.
pub(super) fn grow(geometry: &MultiPolygon, tolerance: f64) -> MultiPolygon {
    let distance = tolerance + (WAY_TOLERANCE_METERS + GROW_MARGIN_METERS) / METERS_PER_DEGREE;
    let style = BufferStyle::new(distance).line_join(LineJoin::Miter(0.0));
    let grown = geometry.buffer_with_style(style);
    if grown.0.is_empty() {
        return merge_parts(geometry.clone());
    }
    let epsilon = REGROW_TOLERANCE_METERS / METERS_PER_DEGREE;
    MultiPolygon::new(
        grown
            .into_iter()
            .map(|polygon| {
                let simplified = polygon.simplify(epsilon);
                let ok = simplified.exterior().0.len() >= 4
                    && simplified.interiors().iter().all(|r| r.0.len() >= 4)
                    && simplified.is_valid();
                if ok { simplified } else { polygon }
            })
            .collect(),
    )
}

/// `geometry` with overlapping parts merged, since the even–odd test of
/// [AdminTable] would cancel them out where they overlap. The buffer in
/// [grow] does this too.
pub(super) fn merge_parts(geometry: MultiPolygon) -> MultiPolygon {
    if geometry.0.len() < 2 {
        return geometry;
    }
    geo::unary_union(geometry.0.iter())
}

/// The polygons of a unit relation whose ring members are `lines`, as
/// built by [build_line], and whether they had to be stitched by
/// [stitch_planar].
///
/// The [GeometryBuilder] keeps every coordinate. By default it would
/// simplify anything beyond 2,000 coordinates, in passes of doubling
/// tolerance that [grow] doesn't know about. When it still used
/// Visvalingam–Whyatt, which bounds no distance, units in the Swiss
/// extract missed points of their own border by up to 550 m, and
/// France lost 9 of its 91 polygons (#1229). Since [simplify_way] has
/// already thinned the member ways, keeping every coordinate is also
/// faster than simplifying them again.
///
/// [GeometryBuilder] unwraps lines across the antimeridian, which is
/// what most relations there need. But OSM maps some areas as rings in
/// plain longitude and latitude, with edges along the ±180° meridians:
/// Antarctica runs along 60° S from 180° to −180°, down the −180°
/// meridian, back along 85.05° S, and up the 180° meridian. Unwrapping
/// tears such a ring apart. So when the builder leaves lines that it
/// couldn't close, the lines are stitched again as they are; if that
/// closes them all, its result is used instead.
pub(super) fn assemble(lines: &[Geometry]) -> Option<(MultiPolygon, bool)> {
    let mut builder = GeometryBuilder::with_max_coordinates(PolygonFill::Containment, usize::MAX);
    for line in lines {
        builder.add(line);
    }
    let built = builder.finish()?;
    let open = has_lines(&built);
    let polygons = polygons(built);
    if !open {
        return polygons.map(|p| (p, false));
    }
    match stitch_planar(lines) {
        Some(stitched) => Some((stitched, true)),
        None => polygons.map(|p| (p, false)),
    }
}

/// Whether `geometry` has any lines.
pub(super) fn has_lines(geometry: &Geometry) -> bool {
    match geometry {
        Geometry::LineString(_) | Geometry::MultiLineString(_) | Geometry::Line(_) => true,
        Geometry::GeometryCollection(gc) => gc.0.iter().any(has_lines),
        _ => false,
    }
}

/// `lines` joined into rings at shared end points, without moving any
/// line by 360°, and the rings nested into polygons: a ring inside an
/// odd number of others is a hole. None unless every line ends up in a
/// closed ring.
pub(super) fn stitch_planar(lines: &[Geometry]) -> Option<MultiPolygon> {
    let mut parts: Vec<Vec<geo::Coord>> = Vec::new();
    for line in lines {
        match line {
            Geometry::LineString(l) => parts.push(l.0.clone()),
            Geometry::MultiLineString(m) => parts.extend(m.0.iter().map(|l| l.0.clone())),
            _ => return None,
        }
    }
    let key = |c: &geo::Coord| (c.x.to_bits(), c.y.to_bits());
    let mut ends: HashMap<(u64, u64), Vec<usize>> = HashMap::new();
    for (i, part) in parts.iter().enumerate() {
        if part.len() < 2 {
            return None;
        }
        ends.entry(key(&part[0])).or_default().push(i);
        ends.entry(key(&part[part.len() - 1])).or_default().push(i);
    }
    let mut used = vec![false; parts.len()];
    let mut rings: Vec<geo::LineString> = Vec::new();
    for start in 0..parts.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let mut ring = parts[start].clone();
        while ring.first() != ring.last() {
            let end = *ring.last().expect("not empty");
            let next = ends.get(&key(&end))?.iter().copied().find(|i| !used[*i])?;
            used[next] = true;
            let mut part = parts[next].clone();
            if part[0] != end {
                part.reverse();
            }
            ring.extend_from_slice(&part[1..]);
        }
        if ring.len() >= 4 {
            rings.push(geo::LineString::new(ring));
        }
    }
    let polygons: Vec<Polygon> = rings.into_iter().map(|r| Polygon::new(r, vec![])).collect();
    let depth = |i: usize| {
        let point = geo::InteriorPoint::interior_point(&polygons[i]);
        polygons
            .iter()
            .enumerate()
            .filter(|(j, p)| *j != i && point.is_some_and(|q| p.contains(&q)))
            .count()
    };
    let depths: Vec<usize> = (0..polygons.len()).map(depth).collect();
    let mut outers: Vec<Polygon> = Vec::new();
    let mut outer_index: HashMap<usize, usize> = HashMap::new();
    for (i, polygon) in polygons.iter().enumerate() {
        if depths[i].is_multiple_of(2) {
            outer_index.insert(i, outers.len());
            outers.push(polygon.clone());
        }
    }
    for (i, polygon) in polygons.iter().enumerate() {
        if depths[i].is_multiple_of(2) {
            continue;
        }
        // The hole belongs to the smallest outer ring around it.
        let point = geo::InteriorPoint::interior_point(polygon)?;
        let owner = (0..polygons.len())
            .filter(|j| depths[*j] + 1 == depths[i] && polygons[*j].contains(&point))
            .min_by(|a, b| {
                polygons[*a]
                    .unsigned_area()
                    .total_cmp(&polygons[*b].unsigned_area())
            })?;
        let ring = polygon.exterior().clone();
        outers[outer_index[&owner]].interiors_push(ring);
    }
    (!outers.is_empty()).then(|| MultiPolygon::new(outers))
}

/// The polygons in `geometry`, the result of a [GeometryBuilder]: its
/// polygon area, without any lines or points that could not be closed
/// into rings.
fn polygons(geometry: Geometry) -> Option<MultiPolygon> {
    let polygons: Vec<Polygon> = match geometry {
        Geometry::Polygon(p) => vec![p],
        Geometry::MultiPolygon(mp) => mp.0,
        Geometry::GeometryCollection(gc) => {
            gc.0.into_iter()
                .filter_map(polygons)
                .flat_map(|mp| mp.0)
                .collect()
        }
        _ => Vec::new(),
    };
    (!polygons.is_empty()).then(|| MultiPolygon::new(polygons))
}

/// How a cell relates to a unit's polygon, judged by the cell's
/// bounding rectangle in degrees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Relation {
    /// The rectangle doesn't touch the polygon, so neither does the cell.
    Outside,
    /// The rectangle lies inside the polygon, so the cell does too.
    Inside,
    /// Anything else.
    Border,
}

/// A unit's polygons, with the bounding box of each, so that [relate]
/// can skip the polygons far from a cell.
struct Prepared<'a> {
    geometry: &'a MultiPolygon,
    boxes: Vec<Option<Rect>>,
}

impl<'a> Prepared<'a> {
    fn new(geometry: &'a MultiPolygon) -> Self {
        let boxes = geometry.iter().map(|p| p.bounding_rect()).collect();
        Prepared { geometry, boxes }
    }

    /// Whether any edge of the polygons touches `rect`, boundary included.
    fn edge_touches(&self, rect: &Rect) -> bool {
        self.geometry
            .iter()
            .zip(&self.boxes)
            .any(|(polygon, bbox)| {
                bbox.is_some_and(|b| b.intersects(rect))
                    && std::iter::once(polygon.exterior())
                        .chain(polygon.interiors())
                        .any(|ring| ring.lines().any(|line| line.intersects(rect)))
            })
    }
}

/// How the cell `cell` relates to `geometry`, judged by the cell's
/// bounding rectangle. If no edge of the polygons touches the rectangle,
/// it lies wholly inside or wholly outside them, and its center tells
/// which. This takes one pass over the edges, which is much cheaper than
/// `geo`'s general `contains` between two polygons.
fn relate(cell: CellID, geometry: &Prepared) -> Relation {
    let bound = Cell::from(cell).rect_bound();
    let (lng_lo, lng_hi) = (bound.lng_lo().deg(), bound.lng_hi().deg());
    let (lat_lo, lat_hi) = (bound.lat_lo().deg(), bound.lat_hi().deg());
    if lng_lo > lng_hi {
        return Relation::Border; // across the antimeridian
    }
    let mut inside = false;
    // A polygon across the antimeridian may have longitudes beyond ±180°.
    for dx in [0.0, 360.0, -360.0] {
        let rect = Rect::new(
            coord! { x: lng_lo + dx, y: lat_lo },
            coord! { x: lng_hi + dx, y: lat_hi },
        );
        if geometry.edge_touches(&rect) {
            return Relation::Border;
        }
        inside |= geometry.geometry.contains(&rect.center());
    }
    if inside {
        Relation::Inside
    } else {
        Relation::Outside
    }
}

/// How many cells may cover a unit of `polygons` polygons.
fn covering_budget(polygons: usize) -> usize {
    let extra = polygons.saturating_sub(1) * COVERING_CELLS_PER_EXTRA_POLYGON;
    (MAX_COVERING_CELLS + extra).min(MAX_MULTIPOLYGON_COVERING_CELLS)
}

/// The S2 cells covering the bounding box of `polygon`, a few of them.
fn cover_bounding_box(polygon: &Polygon) -> Vec<CellID> {
    let Some(bbox) = polygon.bounding_rect() else {
        return Vec::new();
    };
    let wrap = |x: f64| (x + 180.0).rem_euclid(360.0) - 180.0;
    let (lng_lo, lng_hi) = if bbox.width() >= 360.0 {
        (-180.0, 180.0)
    } else if bbox.min().x < -180.0 || bbox.max().x > 180.0 {
        (wrap(bbox.min().x), wrap(bbox.max().x))
    } else {
        (bbox.min().x, bbox.max().x)
    };
    let rect = s2::rect::Rect::from_degrees(
        bbox.min().y.max(-90.0),
        lng_lo,
        bbox.max().y.min(90.0),
        lng_hi,
    );
    let coverer = RegionCoverer {
        min_level: 0,
        max_level: MAX_COVERING_LEVEL as u8,
        level_mod: 1,
        max_cells: 4,
    };
    coverer.covering(&rect).0
}

/// `cells` normalized, and then coarsened until there are at most
/// `max_cells`: each round replaces the finest cells by their parents.
fn coarsen(cells: Vec<CellID>, max_cells: usize) -> Vec<CellID> {
    let mut union = CellUnion(cells);
    union.normalize();
    while union.0.len() > max_cells {
        let Some(finest) = union.0.iter().map(|c| c.level()).max() else {
            break;
        };
        if finest == 0 {
            break;
        }
        for cell in union.0.iter_mut() {
            if cell.level() == finest {
                *cell = cell.parent(finest - 1);
            }
        }
        union.normalize();
    }
    union.0
}

/// The S2 cells covering `geometry`, at most [covering_budget], and for
/// each whether it is interior, i.e. inside the polygon.
///
/// Starts from the cells covering the bounding box of each polygon on
/// its own, merged with S2's cell-union normalization and coarsened to
/// half the budget. Covering the bounding box of the whole unit instead
/// gave the United States and France, whose islands span the globe,
/// about 30 cells of level 2 or 3, none of them interior: a lookup in
/// Mexico or the Philippines had to test the polygon edges of both
/// (#1229). Then it drops the cells outside the polygons, and splits the
/// largest border cells while the budget allows.
pub(super) fn covering(geometry: &MultiPolygon) -> Vec<(CellID, bool)> {
    let budget = covering_budget(geometry.0.len());
    let start = coarsen(
        geometry.iter().flat_map(cover_bounding_box).collect(),
        budget / 2,
    );
    let prepared = Prepared::new(geometry);
    let mut inside: Vec<CellID> = Vec::new();
    let mut border: Vec<CellID> = Vec::new();
    for cell in start {
        match relate(cell, &prepared) {
            Relation::Outside => {}
            Relation::Inside => inside.push(cell),
            Relation::Border => border.push(cell),
        }
    }
    // Split the largest border cell while its children fit the budget.
    while inside.len() + border.len() + 3 <= budget
        && let Some((i, cell)) = border
            .iter()
            .enumerate()
            .filter(|(_, c)| c.level() < MAX_COVERING_LEVEL)
            .min_by_key(|(_, c)| c.level())
            .map(|(i, c)| (i, *c))
    {
        border.swap_remove(i);
        for child in cell.children() {
            match relate(child, &prepared) {
                Relation::Outside => {}
                Relation::Inside => inside.push(child),
                Relation::Border => border.push(child),
            }
        }
    }
    let mut cells: Vec<(CellID, bool)> = inside
        .into_iter()
        .map(|c| (c, true))
        .chain(border.into_iter().map(|c| (c, false)))
        .collect();
    cells.sort_unstable_by_key(|(c, _)| c.0);
    cells
}

/// A unit ready to be written: see [NewAdminUnit].
struct Unit {
    feature_id: u64,
    kind: String,
    names: Names,
    geometry: MultiPolygon,
    covering: Vec<(CellID, bool)>,
    /// Vertices before and after [simplify], and after [grow].
    vertices: (usize, usize, usize),
    /// Whether the longitudes fit the table; see [fit_longitudes].
    fits: bool,
    /// Whether the unit spans all longitudes, as a ring around a pole
    /// does.
    around_pole: bool,
}

/// The largest longitude, east or west, that an [AdminTable] can store:
/// it keeps degrees times 10⁷ as `i32`, up to 214.7°.
const MAX_LONGITUDE: f64 = 214.0;

/// Shifts `geometry` by 360° east or west where that brings its
/// longitudes closer to zero, and returns whether they now fit an
/// [AdminTable], i.e. lie within ±[MAX_LONGITUDE].
///
/// [GeometryBuilder] unwraps a polygon across the antimeridian, so that
/// its longitudes run on beyond ±180° instead of jumping, and it lines
/// up every part with the first member way it got. Fiji becomes 177° to
/// 182°; but the United States, if its first way were in the Aleutians
/// at 172° E, would reach 294° in the east. Shifting the whole unit
/// helps that case. If the unit still doesn't fit, each of its polygons
/// is shifted on its own; a lookup tries the point at its longitude and
/// 360° east and west, so this is still correct.
pub(super) fn fit_longitudes(geometry: &mut MultiPolygon) -> bool {
    fn reach(rect: Option<Rect>, shift: f64) -> f64 {
        rect.map_or(0.0, |r| {
            (r.min().x + shift).abs().max((r.max().x + shift).abs())
        })
    }
    fn best_shift(rect: Option<Rect>) -> f64 {
        [0.0, 360.0, -360.0]
            .into_iter()
            .min_by(|a, b| reach(rect, *a).total_cmp(&reach(rect, *b)))
            .unwrap_or(0.0)
    }
    let shift = best_shift(geometry.bounding_rect());
    if shift != 0.0 {
        geometry.translate_mut(shift, 0.0);
    }
    if reach(geometry.bounding_rect(), 0.0) <= MAX_LONGITUDE {
        return true;
    }
    let mut fits = true;
    for polygon in geometry.iter_mut() {
        let shift = best_shift(polygon.bounding_rect());
        if shift != 0.0 {
            polygon.translate_mut(shift, 0.0);
        }
        fits &= reach(polygon.bounding_rect(), 0.0) <= MAX_LONGITUDE;
    }
    fits
}

/// Simplifies, grows and covers `polygons`; see [simplify], [grow] and
/// [covering].
fn make_unit(feature_id: u64, kind: String, names: Names, polygons: MultiPolygon) -> Unit {
    let before = polygons.coords_count();
    let (simplified, tolerance) = simplify(&polygons);
    let after = simplified.coords_count();
    let mut geometry = grow(&simplified, tolerance);
    let around_pole = geometry.bounding_rect().is_some_and(|r| r.width() >= 359.0);
    let fits = fit_longitudes(&mut geometry);
    let covering = if fits {
        covering(&geometry)
    } else {
        Vec::new()
    };
    Unit {
        feature_id,
        kind,
        names,
        vertices: (before, after, geometry.coords_count()),
        geometry,
        covering,
        fits,
        around_pole,
    }
}

/// What [build] counts, for the log.
#[derive(Default)]
struct Counts {
    units_by_kind: HashMap<String, u64>,
    rows: u64,
    interior_rows: u64,
    geometry_bytes: u64,
    vertices_before: u64,
    vertices_after: u64,
    vertices_grown: u64,
    units_without_covering: u64,
    units_beyond_max_longitude: u64,
    units_around_pole: u64,
}

impl Counts {
    fn add(&mut self, unit: &Unit, geometry_bytes: usize) {
        *self.units_by_kind.entry(unit.kind.clone()).or_default() += 1;
        self.rows += unit.covering.len() as u64;
        self.interior_rows += unit.covering.iter().filter(|(_, i)| *i).count() as u64;
        self.geometry_bytes += geometry_bytes as u64;
        self.vertices_before += unit.vertices.0 as u64;
        self.vertices_after += unit.vertices.1 as u64;
        self.vertices_grown += unit.vertices.2 as u64;
        if unit.covering.is_empty() {
            self.units_without_covering += 1;
        }
    }

    /// The kinds with the most units, most first, as `kind:count`
    /// separated by commas.
    fn by_kind(&self) -> String {
        let mut kinds: Vec<(&String, &u64)> = self.units_by_kind.iter().collect();
        kinds.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        kinds
            .iter()
            .take(40)
            .map(|(k, n)| format!("{k}:{n}"))
            .collect::<Vec<_>>()
            .join(",")
    }
}

/// Writes `unit` to `writer`, and counts it. A unit whose longitudes
/// don't fit the table is left out; see [fit_longitudes].
fn write_unit(writer: &mut AdminTableWriter, counts: &mut Counts, unit: Unit) -> Result<()> {
    if unit.around_pole {
        counts.units_around_pole += 1;
    }
    if !unit.fits {
        counts.units_beyond_max_longitude += 1;
        if counts.units_beyond_max_longitude <= 20 {
            log::warn!(
                feature_id = unit.feature_id,
                kind = unit.kind.as_str(),
                name = unit.names.name.as_str();
                "admin unit reaches beyond ±214° longitude, left out"
            );
        }
        return Ok(());
    }
    let n = &unit.names;
    let keys: Vec<(&str, NameKind, &str)> = n
        .keys
        .iter()
        .map(|(key, kind, out)| (key.as_str(), *kind, out.as_str()))
        .collect();
    let localized: Vec<(&str, &str)> = n
        .localized
        .iter()
        .map(|(l, v)| (l.as_str(), v.as_str()))
        .collect();
    let claimed_by: Vec<&str> = n.claimed_by.iter().map(String::as_str).collect();
    let bytes = writer.add(&NewAdminUnit {
        feature_id: unit.feature_id,
        kind: &unit.kind,
        name: &n.name,
        reference: n.reference.as_deref(),
        localized: &localized,
        keys: &keys,
        wikidata_id: n.wikidata_id,
        iso3166_1: n.iso3166_1.as_deref(),
        iso3166_2: n.iso3166_2.as_deref(),
        claimed_by: &claimed_by,
        geometry: &unit.geometry,
        covering: &unit.covering,
    })?;
    counts.add(&unit, bytes);
    Ok(())
}

/// Builds the admin-unit table from `prunings.admin_coords`, or opens
/// it if it is newer than its inputs.
pub(super) fn build<'a>(
    reader: &mut BlobReader<File>,
    prunings: &Prunings,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<AdminTable<'a>> {
    let out = path(workdir);
    let coords = &prunings.admin_coords;
    let admin_ways = &prunings.admin_ways;
    if out.exists()
        && AdminTable::open(&out).is_ok_and(|t| t.key_version() == MATCH_KEY_VERSION)
        && earliest_modified(&[&out])?
            >= reader
                .modified()?
                .max(coords.modified()?)
                .max(admin_ways.modified()?)
    {
        return AdminTable::open(&out);
    }

    let mut writer = AdminTableWriter::create(&out, MATCH_KEY_VERSION)?;
    let mut counts = Counts::default();

    // Pass 1: member ways to lines, closed place ways to units.
    let progress_bar = make_progress_bar(
        progress,
        "osm.admin.ways  ",
        reader.count_way_blobs() as u64,
        "blobs",
    );
    let missing_nodes = AtomicU64::new(0);
    let place_ways = AtomicU64::new(0);
    let mut way_lines: Option<GeometryTable> = None;
    thread::scope(|s| {
        let progress_bar = &progress_bar;
        let (missing_nodes, place_ways) = (&missing_nodes, &place_ways);
        let num_workers = usize::from(thread::available_parallelism()?);
        let (blob_tx, blob_rx) = sync_channel::<Blob>(num_workers);
        let (line_tx, line_rx) = sync_channel::<(u64, Geometry)>(1024);
        let (unit_tx, unit_rx) = sync_channel::<Unit>(1024);
        let producer = s.spawn(|| reader.send_way_blobs(blob_tx));
        let consumer = s.spawn(move || {
            blob_rx.into_iter().par_bridge().try_for_each(|blob| {
                let data = blob.into_data(); // decompress
                let block = PrimitiveBlock::parse(&data);
                for primitive in block.primitives() {
                    let Primitive::Way(way) = primitive else {
                        continue;
                    };
                    let member = admin_ways.contains(way.id);
                    let kind = place_way_kind(way.tags());
                    if !member && kind.is_none() {
                        continue;
                    }
                    let refs: Vec<i64> = way.refs().collect();
                    let points: Vec<geo::Coord> = refs
                        .iter()
                        .filter_map(|id| u64::try_from(*id).ok().and_then(|id| coords.get(id)))
                        .collect();
                    if points.len() < refs.len() {
                        missing_nodes
                            .fetch_add((refs.len() - points.len()) as u64, Ordering::Relaxed);
                    }
                    if member && let Some(line) = build_line(points.clone()) {
                        line_tx.send((way.id, simplify_way(line)))?;
                    }
                    if let Some(kind) = kind
                        && is_closed(&refs)
                        && let Some(polygons) = build_ring(points).and_then(polygons)
                    {
                        let Some(names) = Names::of(&kind, way.tags()) else {
                            continue;
                        };
                        let id = encode_feature_id(RelationMemberType::Way, way.id);
                        place_ways.fetch_add(1, Ordering::Relaxed);
                        unit_tx.send(make_unit(id, kind, names, polygons))?;
                    }
                }
                progress_bar.inc(1);
                Ok(())
            })
        });
        let lines_writer = s.spawn(|| {
            way_lines = Some(GeometryTable::create(
                line_rx.into_iter(),
                workdir,
                &ways_path(workdir),
                EXTERNAL_SORT_CHUNK_BYTES,
            )?);
            Ok(())
        });
        let (writer, counts) = (&mut writer, &mut counts);
        let units_writer = s.spawn(move || {
            for unit in unit_rx {
                write_unit(writer, counts, unit)?;
            }
            Ok(())
        });
        units_writer.join().expect("panic in units writer")?;
        lines_writer.join().expect("panic in lines writer")?;
        consumer.join().expect("panic in consumer")?;
        producer.join().expect("panic in producer")?;
        Ok(())
    })?;
    let way_lines = way_lines.expect("way lines");
    progress_bar.finish_with_message(format!(
        "blobs → {} member ways, {} place ways",
        way_lines.len(),
        place_ways.load(Ordering::Relaxed)
    ));

    // Pass 2: unit relations to units.
    let progress_bar = make_progress_bar(
        progress,
        "osm.admin.rels  ",
        reader.count_relation_blobs() as u64,
        "blobs",
    );
    let relations = AtomicU64::new(0);
    let without_geometry = AtomicU64::new(0);
    let stitched_planar = AtomicU64::new(0);
    let missing_ways = AtomicU64::new(0);
    thread::scope(|s| {
        let progress_bar = &progress_bar;
        let way_lines = &way_lines;
        let (relations, without_geometry, missing_ways, stitched_planar) = (
            &relations,
            &without_geometry,
            &missing_ways,
            &stitched_planar,
        );
        let num_workers = usize::from(thread::available_parallelism()?);
        let (blob_tx, blob_rx) = sync_channel::<Blob>(num_workers);
        let (unit_tx, unit_rx) = sync_channel::<Unit>(1024);
        let producer = s.spawn(|| reader.send_relation_blobs(blob_tx));
        let consumer = s.spawn(move || {
            blob_rx.into_iter().par_bridge().try_for_each(|blob| {
                let data = blob.into_data(); // decompress
                let block = PrimitiveBlock::parse(&data);
                for primitive in block.primitives() {
                    let Primitive::Relation(relation) = primitive else {
                        continue;
                    };
                    let Some(kind) = relation_kind(relation.tags()) else {
                        continue;
                    };
                    relations.fetch_add(1, Ordering::Relaxed);
                    let mut lines: Vec<Geometry> = Vec::new();
                    for (role, id, member_type) in relation.members() {
                        if member_type != RelationMemberType::Way || !is_ring_member(role) {
                            continue;
                        }
                        match way_lines.lookup(id) {
                            Some(line) => lines.push(line),
                            None => {
                                missing_ways.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                    }
                    let Some((polygons, planar)) = assemble(&lines) else {
                        let n = without_geometry.fetch_add(1, Ordering::Relaxed);
                        if n < 20 {
                            log::warn!(
                                "admin units: could not build a polygon for relation/{}",
                                relation.id
                            );
                        }
                        continue;
                    };
                    if planar {
                        stitched_planar.fetch_add(1, Ordering::Relaxed);
                    }
                    let Some(names) = Names::of(&kind, relation.tags()) else {
                        continue;
                    };
                    let id = encode_feature_id(RelationMemberType::Relation, relation.id);
                    unit_tx.send(make_unit(id, kind, names, polygons))?;
                }
                progress_bar.inc(1);
                Ok(())
            })
        });
        let (writer, counts) = (&mut writer, &mut counts);
        let units_writer = s.spawn(move || {
            for unit in unit_rx {
                write_unit(writer, counts, unit)?;
            }
            Ok(())
        });
        units_writer.join().expect("panic in units writer")?;
        consumer.join().expect("panic in consumer")?;
        producer.join().expect("panic in producer")?;
        Ok(())
    })?;
    let member_ways_bytes = std::fs::metadata(ways_path(workdir))?.len();
    drop(way_lines);
    std::fs::remove_file(ways_path(workdir))?;

    let table = writer.finish()?;
    let bytes = std::fs::metadata(&out)?.len();
    progress_bar.finish_with_message(format!(
        "blobs → {} units, {} rows, {} bytes",
        table.len(),
        table.row_count(),
        bytes
    ));
    log::info!(
        units = table.len(),
        units_by_kind = counts.by_kind().as_str(),
        unit_relations = relations.load(Ordering::Relaxed),
        relations_without_geometry = without_geometry.load(Ordering::Relaxed),
        relations_stitched_planar = stitched_planar.load(Ordering::Relaxed),
        place_ways = place_ways.load(Ordering::Relaxed),
        missing_member_ways = missing_ways.load(Ordering::Relaxed),
        missing_nodes = missing_nodes.load(Ordering::Relaxed),
        member_ways_bytes = member_ways_bytes,
        rows = counts.rows,
        interior_rows = counts.interior_rows,
        units_without_covering = counts.units_without_covering,
        units_beyond_max_longitude = counts.units_beyond_max_longitude,
        units_around_pole = counts.units_around_pole,
        strings = table.string_count(),
        vertices_before_simplify = counts.vertices_before,
        vertices_after_simplify = counts.vertices_after,
        vertices_after_grow = counts.vertices_grown,
        geometry_bytes = counts.geometry_bytes,
        bytes = bytes;
        "built admin-unit table"
    );
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::{LineString, polygon};
    use tempfile::TempDir;

    fn tags(
        pairs: &[(&'static str, &'static str)],
    ) -> impl Iterator<Item = (&'static str, &'static str)> + Clone {
        pairs.iter().copied()
    }

    #[test]
    fn test_relation_kind() {
        let kind = |pairs: &[(&'static str, &'static str)]| relation_kind(tags(pairs));
        assert_eq!(
            kind(&[
                ("type", "boundary"),
                ("boundary", "administrative"),
                ("admin_level", "8"),
                ("name", "Cham")
            ]),
            Some("admin_level=8".into())
        );
        assert_eq!(
            kind(&[("boundary", "administrative"), ("admin_level", "8")]),
            None
        );
        assert_eq!(
            kind(&[
                ("boundary", "administrative"),
                ("admin_level", "x"),
                ("name", "Cham")
            ]),
            None
        );
        assert_eq!(
            kind(&[
                ("type", "multipolygon"),
                ("place", "suburb"),
                ("name", "Wiedikon")
            ]),
            Some("place=suburb".into())
        );
        assert_eq!(
            kind(&[
                ("type", "multipolygon"),
                ("place", "island"),
                ("name", "Ufenau")
            ]),
            None
        );
        assert_eq!(
            kind(&[("type", "route"), ("place", "suburb"), ("name", "Wiedikon")]),
            None
        );
    }

    #[test]
    fn test_place_way_kind() {
        let kind = |pairs: &[(&'static str, &'static str)]| place_way_kind(tags(pairs));
        assert_eq!(
            kind(&[("place", "neighbourhood"), ("name", "Kiremitli")]),
            Some("place=neighbourhood".into())
        );
        assert_eq!(kind(&[("place", "neighbourhood")]), None);
        assert_eq!(kind(&[("place", "square"), ("name", "Paradeplatz")]), None);
    }

    #[test]
    fn test_is_ring_member() {
        assert!(is_ring_member("outer"));
        assert!(is_ring_member("inner"));
        assert!(is_ring_member(""));
        assert!(!is_ring_member("subarea"));
        assert!(!is_ring_member("admin_centre"));
        assert!(!is_ring_member("label"));
    }

    #[test]
    fn test_is_closed() {
        assert!(is_closed(&[1, 2, 3, 1]));
        assert!(!is_closed(&[1, 2, 1]));
        assert!(!is_closed(&[1, 2, 3, 4]));
    }

    #[test]
    fn test_unit_names() {
        use NameKind::*;
        let names =
            |kind: &str, t: &[(&'static str, &'static str)]| -> Vec<(&str, NameKind, &str)> {
                unit_names(kind, tags(t))
                    .into_iter()
                    .map(|n| (n.value, n.kind, n.output))
                    .collect()
            };
        let canton = [
            ("name", "Zug"),
            ("name:fr", "Zoug"),
            ("name:de", "Zug"),
            ("ref", "ZG"),
            ("official_name", "Kanton Zug"),
            ("name:etymology", "x"),
        ];
        assert_eq!(
            names("admin_level=4", &canton),
            [
                ("Zug", Current, "Zug"),
                ("Zoug", Current, "Zoug"),
                ("Kanton Zug", Current, "Zug"),
                ("ZG", Current, "ZG"),
            ]
        );
        let town = [("name", "Cham"), ("ref", "1702")];
        assert_eq!(names("admin_level=8", &town), [("Cham", Current, "Cham")]);
        assert!(names("place=suburb", &[("ref", "1")]).is_empty());
        // Alternative and historic names, also in single languages and
        // as lists; a name that is also current stays current.
        let biel = [
            ("old_name", "Biel;Bienne"),
            ("name", "Biel/Bienne"),
            ("alt_name", "Bienne; Biel"),
            ("name:de", "Biel"),
            ("name:fr", "Bienne"),
            ("old_name:fr", "Bienne"),
            ("old_name:etymology", "x"),
            ("loc_name", "Bielle"),
            ("old_name:1950-2000", "y"),
        ];
        assert_eq!(
            names("admin_level=8", &biel),
            [
                ("Biel/Bienne", Current, "Biel/Bienne"),
                ("Biel", Current, "Biel"),
                ("Bienne", Current, "Bienne"),
                ("Bielle", Alternative, "Biel/Bienne"),
            ]
        );
        // An old name in a language gives the current name in it.
        let place = [
            ("name", "Lisboa"),
            ("name:en", "Lisbon"),
            ("old_name:en", "Lisbone"),
            ("old_name", "Olissipo"),
        ];
        assert_eq!(
            names("place=city", &place),
            [
                ("Lisboa", Current, "Lisboa"),
                ("Lisbon", Current, "Lisbon"),
                ("Lisbone", Historic, "Lisbon"),
                ("Olissipo", Historic, "Lisboa"),
            ]
        );
        // A state's code from ISO 3166-2, without a `ref`.
        let state = [("name", "New South Wales"), ("ISO3166-2", "AU-NSW")];
        assert_eq!(unit_ref("admin_level=4", tags(&state)), Some("NSW"));
        assert_eq!(unit_ref("admin_level=8", tags(&state)), None);
        assert_eq!(
            localized_names(tags(&biel)),
            [("de", "Biel"), ("fr", "Bienne")]
        );
        let wikidata = |value: &'static str| wikidata_id([("wikidata", value)].into_iter());
        assert_eq!(wikidata("Q39"), Some(39));
        assert_eq!(wikidata(" Q11933 "), Some(11933));
        assert_eq!(wikidata("Q1;Q2"), None);
        assert_eq!(wikidata("39"), None);
        assert_eq!(wikidata("Q0"), None);
        assert_eq!(wikidata("Q039"), None);
        assert_eq!(wikidata("Q99999999999"), Some(99999999999));
        assert_eq!(wikidata("Q99999999999999999999"), None);
        assert_eq!(wikidata_id(tags(&biel)), None);
        let iso = |value: &'static str| iso3166_2([("ISO3166-2", value)].into_iter());
        assert_eq!(iso("CH-ZH"), Some("CH-ZH"));
        assert_eq!(iso(" FR-01 "), Some("FR-01"));
        assert_eq!(iso("US-CA;US-NV"), None);
        assert_eq!(iso("ch-zh"), None);
        assert_eq!(iso("CH"), None);
        assert_eq!(iso("CH-ZHXX"), None);
        assert_eq!(iso3166_2(tags(&biel)), None);
        assert_eq!(iso3166_1(tags(&[("ISO3166-1:alpha2", "CH")])), Some("CH"));
        assert_eq!(iso3166_1(tags(&[("ISO3166-1", "PR")])), Some("PR"));
        assert_eq!(iso3166_1(tags(&[("ISO3166-1", "che")])), None);
        assert_eq!(iso3166_1(tags(&biel)), None);
        let claims = |value: &'static str| -> Vec<&str> {
            claimed_by([("claimed_by", value)].into_iter()).collect()
        };
        assert_eq!(claims("RU"), ["RU"]);
        assert_eq!(claims("UA; RU"), ["UA", "RU"]);
        assert_eq!(claims("ukr;"), Vec::<&str>::new());
        assert_eq!(claimed_by(tags(&biel)).count(), 0);
    }

    #[test]
    fn test_match_keys() {
        use NameKind::*;
        let names = [
            UnitName {
                value: "KİREMİTLİ MAH.",
                kind: Current,
                output: "Kiremitli",
            },
            UnitName {
                value: "Saint-Étienne",
                kind: Historic,
                output: "Saint-Étienne-de-Tinée",
            },
            UnitName {
                value: "--",
                kind: Current,
                output: "x",
            },
            UnitName {
                value: "ж.к. Люлин 6",
                kind: Current,
                output: "ж.к. Люлин 6",
            },
        ];
        let s = |x: &str| x.to_string();
        assert_eq!(
            match_keys(&names),
            [
                (s("kiremitli"), Current, s("Kiremitli")),
                (s("kiremitli mah"), Current, s("Kiremitli")),
                (s("saint etienne"), Historic, s("Saint-Étienne-de-Tinée")),
                (s("люлин 6"), Current, s("ж.к. Люлин 6")),
                (s("ж к люлин 6"), Current, s("ж.к. Люлин 6")),
            ]
        );
    }

    #[test]
    fn test_simplify() {
        // A square of about 1.1 km, with a 0.5 m kink on one side: the
        // tolerance is about 11 m, so the kink goes.
        let square = MultiPolygon::new(vec![polygon![
            (x: 8.0, y: 47.0),
            (x: 8.005, y: 47.000005),
            (x: 8.01, y: 47.0),
            (x: 8.01, y: 47.01),
            (x: 8.0, y: 47.01),
            (x: 8.0, y: 47.0),
        ]]);
        let (simplified, tolerance) = simplify(&square);
        assert_eq!(simplified.coords_count(), 5);
        assert!(
            (tolerance * METERS_PER_DEGREE - 9.4).abs() < 0.5,
            "{tolerance}"
        );
        // A triangle too small to simplify further stays as it is.
        let tiny = MultiPolygon::new(vec![Polygon::new(
            LineString::from(vec![
                (8.0, 47.0),
                (8.00001, 47.0),
                (8.0, 47.00001),
                (8.0, 47.0),
            ]),
            vec![],
        )]);
        assert_eq!(simplify(&tiny).0, tiny);
    }

    /// A way that zigzags by up to 4 m, less than [WAY_TOLERANCE_METERS].
    fn zigzag(from: (f64, f64), to: (f64, f64), n: usize) -> Vec<geo::Coord> {
        let amplitude = 4.0 / METERS_PER_DEGREE;
        (0..=n)
            .map(|i| {
                let t = i as f64 / n as f64;
                let (x, y) = (from.0 + t * (to.0 - from.0), from.1 + t * (to.1 - from.1));
                // Perpendicular to the way, alternating sides; not at the ends.
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                let len = (dx * dx + dy * dy).sqrt();
                let side = if i == 0 || i == n {
                    0.0
                } else if i % 2 == 0 {
                    1.0
                } else {
                    -1.0
                };
                coord! { x: x - side * amplitude * dy / len, y: y + side * amplitude * dx / len }
            })
            .collect()
    }

    /// [assemble] keeps every coordinate, also beyond the 2,000 that
    /// [GeometryBuilder] keeps by default.
    #[test]
    fn test_assemble_keeps_every_coordinate() {
        // A circle of about 11 km across, in two ways of 2,500 points.
        let n = 5000;
        let point = |i: usize| {
            let a = std::f64::consts::TAU * (i % n) as f64 / n as f64;
            coord! { x: 8.0 + 0.05 * a.cos(), y: 47.0 + 0.05 * a.sin() }
        };
        let lines: Vec<Geometry> = [(0, n / 2), (n / 2, n)]
            .iter()
            .map(|(a, b)| build_line((*a..=*b).map(point).collect()).expect("line"))
            .collect();
        let (polygons, _) = assemble(&lines).expect("polygons");
        assert_eq!(polygons.0.len(), 1);
        assert_eq!(polygons.coords_count(), n + 1);
    }

    #[test]
    fn test_simplify_way() {
        let points = zigzag((8.0, 47.0), (8.01, 47.0), 50);
        let line = build_line(points.clone()).expect("line");
        let Geometry::LineString(simplified) = simplify_way(line) else {
            panic!("not a line");
        };
        // The wiggles are gone, the end points are kept.
        assert_eq!(simplified.0, vec![points[0], points[50]]);

        // A tiny closed way, 3 m across, doesn't collapse.
        let d = 3.0 / METERS_PER_DEGREE;
        let ring = vec![
            coord! { x: 8.0, y: 47.0 },
            coord! { x: 8.0 + d, y: 47.0 },
            coord! { x: 8.0 + d, y: 47.0 + d },
            coord! { x: 8.0, y: 47.0 },
        ];
        let line = build_line(ring.clone()).expect("line");
        assert_eq!(
            simplify_way(line),
            Geometry::LineString(LineString::new(ring))
        );
    }

    /// A unit whose member ways zigzag by 4 m: the ways lose their
    /// wiggles before stitching, but [grow] makes up for it, so every
    /// point of the original border is still found in the unit.
    #[test]
    fn test_unit_of_simplified_ways() -> Result<()> {
        let corners = [
            (8.0, 47.0),
            (8.01, 47.0),
            (8.01, 47.01),
            (8.0, 47.01),
            (8.0, 47.0),
        ];
        let ways: Vec<Vec<geo::Coord>> =
            corners.windows(2).map(|w| zigzag(w[0], w[1], 60)).collect();
        let lines: Vec<Geometry> = ways
            .iter()
            .map(|w| build_line(w.clone()).map(simplify_way))
            .collect::<Option<_>>()
            .expect("lines");
        let (polygons, _) = assemble(&lines).expect("polygons");
        assert!(polygons.coords_count() < 10, "{polygons:?}");
        let (_workdir, table) = table_of(polygons)?;
        for point in ways.iter().flatten() {
            assert!(found(&table, point.y, point.x), "{point:?}");
        }
        Ok(())
    }

    #[test]
    fn test_grow() {
        // A square of about 1.1 km with a hole; grown by 11 m + 5 m + 5 m.
        let square = MultiPolygon::new(vec![Polygon::new(
            LineString::from(vec![
                (8.0, 47.0),
                (8.01, 47.0),
                (8.01, 47.01),
                (8.0, 47.01),
                (8.0, 47.0),
            ]),
            vec![LineString::from(vec![
                (8.004, 47.004),
                (8.006, 47.004),
                (8.006, 47.006),
                (8.004, 47.006),
                (8.004, 47.004),
            ])],
        )]);
        let tolerance = 11.0 / METERS_PER_DEGREE;
        let grown = grow(&square, tolerance);
        let d = 21.0 / METERS_PER_DEGREE;
        let bbox = grown.bounding_rect().expect("bbox");
        assert!((bbox.min().x - (8.0 - d)).abs() < 1e-7, "{bbox:?}");
        assert!((bbox.max().y - (47.01 + d)).abs() < 1e-7, "{bbox:?}");
        // Sharp corners: no more vertices than before.
        assert_eq!(grown.coords_count(), square.coords_count());
        assert_eq!(grown.0[0].interiors().len(), 1);
        assert!(grown.contains(&geo::Point::new(8.0 - 0.9 * d, 47.0 - 0.9 * d)));
        assert!(!grown.contains(&geo::Point::new(8.005, 47.005)));
    }

    #[test]
    fn test_covering() {
        // A square of about 11 km around Zug.
        let square = MultiPolygon::new(vec![polygon![
            (x: 8.45, y: 47.10),
            (x: 8.60, y: 47.10),
            (x: 8.60, y: 47.20),
            (x: 8.45, y: 47.20),
            (x: 8.45, y: 47.10),
        ]]);
        let cells = covering(&square);
        assert!(!cells.is_empty() && cells.len() <= MAX_COVERING_CELLS);
        // Every point of the square is in one of the cells.
        for (lat, lng) in [(47.1, 8.45), (47.15, 8.5), (47.2, 8.6), (47.199, 8.451)] {
            let leaf = CellID::from(s2::latlng::LatLng::from_degrees(lat, lng));
            assert!(
                cells.iter().any(|(c, _)| c.contains(&leaf)),
                "{lat},{lng} not covered"
            );
        }
        // Interior cells are inside the square.
        assert!(cells.iter().any(|(_, interior)| *interior));
        for (cell, interior) in &cells {
            if *interior {
                let c = s2::latlng::LatLng::from(Cell::from(*cell).center());
                assert!(square.contains(&geo::Point::new(c.lng.deg(), c.lat.deg())));
            }
        }
        assert!(covering(&MultiPolygon::new(vec![])).is_empty());
    }

    #[test]
    fn test_fit_longitudes() {
        let rect = |x0: f64, x1: f64| {
            Polygon::new(
                LineString::from(vec![(x0, 0.0), (x1, 0.0), (x1, 1.0), (x0, 1.0), (x0, 0.0)]),
                vec![],
            )
        };
        let bbox = |g: &MultiPolygon| {
            let r = g.bounding_rect().expect("bbox");
            (r.min().x, r.max().x)
        };
        // Already fine: Fiji, unwrapped east of the antimeridian.
        let mut fiji = MultiPolygon::new(vec![rect(177.0, 182.0)]);
        assert!(fit_longitudes(&mut fiji));
        assert_eq!(bbox(&fiji), (177.0, 182.0));
        // The United States, lined up with a first way in the Aleutians.
        let mut usa = MultiPolygon::new(vec![rect(172.0, 230.0), rect(235.0, 294.0)]);
        assert!(fit_longitudes(&mut usa));
        assert_eq!(bbox(&usa), (-188.0, -66.0));
        // Too wide as a whole, but each part fits on its own.
        let mut wide = MultiPolygon::new(vec![rect(-200.0, -150.0), rect(150.0, 200.0)]);
        assert!(fit_longitudes(&mut wide));
        assert_eq!(
            bbox(&MultiPolygon::new(vec![wide.0[0].clone()])),
            (-200.0, -150.0)
        );
        // A part that can't fit anywhere, such as a ring around a pole.
        let mut pole = MultiPolygon::new(vec![rect(-180.0, 250.0)]);
        assert!(!fit_longitudes(&mut pole));
    }

    #[test]
    fn test_covering_far_apart_polygons() {
        // Squares of about 0.2° around Paris, Tahiti and Réunion. The
        // bounding box of all three spans most of the globe.
        let square = |lng: f64, lat: f64| {
            polygon![
                (x: lng - 0.1, y: lat - 0.1),
                (x: lng + 0.1, y: lat - 0.1),
                (x: lng + 0.1, y: lat + 0.1),
                (x: lng - 0.1, y: lat + 0.1),
                (x: lng - 0.1, y: lat - 0.1),
            ]
        };
        let places = [(2.35, 48.86), (-149.43, -17.65), (55.53, -21.11)];
        let unit = MultiPolygon::new(places.iter().map(|(x, y)| square(*x, *y)).collect());
        let cells = covering(&unit);
        assert!(cells.len() <= covering_budget(3));
        for (lng, lat) in places {
            let leaf = CellID::from(s2::latlng::LatLng::from_degrees(lat, lng));
            assert!(
                cells.iter().any(|(c, _)| c.contains(&leaf)),
                "{lat},{lng} not covered"
            );
        }
        // Mexico City, Manila and the middle of the Atlantic are far from
        // every square, so no cell may reach them.
        for (lat, lng) in [(19.43, -99.13), (14.6, 120.98), (20.0, -40.0)] {
            let leaf = CellID::from(s2::latlng::LatLng::from_degrees(lat, lng));
            assert!(
                !cells.iter().any(|(c, _)| c.contains(&leaf)),
                "{lat},{lng} covered"
            );
        }
        // Each square is covered by cells about its own size.
        assert!(cells.iter().all(|(c, _)| c.level() >= 7), "{cells:?}");
    }

    #[test]
    fn test_covering_budget() {
        assert_eq!(covering_budget(0), MAX_COVERING_CELLS);
        assert_eq!(covering_budget(1), MAX_COVERING_CELLS);
        assert_eq!(covering_budget(3), MAX_COVERING_CELLS + 8);
        assert_eq!(covering_budget(10_000), MAX_MULTIPOLYGON_COVERING_CELLS);
    }

    #[test]
    fn test_covering_across_antimeridian() {
        let fiji = MultiPolygon::new(vec![polygon![
            (x: 179.0, y: -17.0),
            (x: 181.0, y: -17.0),
            (x: 181.0, y: -16.0),
            (x: 179.0, y: -16.0),
            (x: 179.0, y: -17.0),
        ]]);
        let cells = covering(&fiji);
        for (lat, lng) in [(-16.5, 179.5), (-16.5, -179.5)] {
            let leaf = CellID::from(s2::latlng::LatLng::from_degrees(lat, lng));
            assert!(
                cells.iter().any(|(c, _)| c.contains(&leaf)),
                "{lat},{lng} not covered"
            );
        }
    }

    fn names_at(table: &AdminTable, lat: f64, lng: f64) -> Vec<String> {
        let mut stats = crate::tables::AdminLookupStats::default();
        let mut names: Vec<String> = table
            .units_at(lat, lng, &mut stats)
            .iter()
            .map(|u| format!("{} {}", u.kind(), u.name()))
            .collect();
        names.sort();
        names
    }

    /// The polygons of the United States around the places in
    /// [test_usa], very coarsely: from OSM relation 148838 as assembled
    /// by polygons.openstreetmap.fr, with the pieces it cuts at the
    /// antimeridian put together again, simplified to 0.5° or less, and
    /// rounded to 0.01°. Data © OpenStreetMap contributors, ODbL 1.0.
    const USA: &str = "
    MULTIPOLYGON (
        ((-124.73 48.49, -95.15 49.38, -91.57 48.04, -88.37 48.31, -82.52 45.34, -82.68 41.68,
          -78.94 42.83, -78.69 43.63, -76.80 43.63, -74.99 44.98, -70.84 45.23, -69.22 47.46,
          -67.79 47.07, -67.82 45.69, -66.89 44.79, -70.23 43.21, -69.79 41.10, -73.71 40.38,
          -75.74 36.92, -75.33 35.10, -80.89 31.62, -79.93 25.46, -81.89 24.25, -82.37 24.64,
          -81.38 25.37, -84.05 29.86, -85.06 29.39, -86.37 30.17, -88.60 30.02, -89.42 28.70,
          -93.99 29.48, -96.78 27.84, -96.92 25.98, -97.41 25.84, -99.08 26.40, -101.40 29.77,
          -103.29 28.98, -106.45 31.76, -111.07 31.33, -114.72 32.72, -117.46 32.59, -117.55 33.05,
          -118.15 33.50, -118.28 32.63, -118.82 33.38, -119.68 33.07, -118.66 33.83, -120.64 33.91,
          -124.72 40.40, -124.73 48.49)),
        ((-171.64 52.50, -158.08 57.75, -158.20 58.38, -162.39 58.48, -162.72 59.64, -167.65 59.94,
          -165.46 60.78, -166.60 61.61, -165.48 63.13, -161.25 63.80, -166.41 64.30, -169.05 65.47,
          -165.02 66.71, -162.39 66.44, -167.35 68.27, -166.67 69.00, -156.64 71.58, -140.75 69.83,
          -141.00 60.31, -139.07 60.35, -137.53 58.91, -135.48 59.80, -131.84 56.60, -130.00 56.01,
          -130.66 54.65, -133.65 54.56, -138.48 58.88, -145.99 60.18, -151.57 58.90, -151.92 57.29,
          -153.79 56.33, -155.14 56.36, -154.72 57.80, -156.63 56.60, -156.43 55.85, -157.37 56.32,
          -159.25 55.53, -159.37 54.58, -161.11 54.96, -162.45 54.11, -164.01 54.42, -169.11 52.58,
          -171.64 52.50)),
        ((-178.98 52.01, -174.17 52.62, -171.97 52.33, -173.08 51.81, -179.45 51.17, -178.98 52.01)),
        ((-67.29 17.75, -67.66 18.50, -67.12 18.72, -64.64 18.36, -64.78 18.04, -66.52 17.68,
          -67.29 17.75)),
        ((-157.52 21.14, -158.22 21.13, -158.47 21.67, -157.88 21.90, -157.44 21.33, -156.66 21.36,
          -155.77 20.68, -156.73 20.31, -157.52 21.14)),
        ((173.63 52.15, 172.13 53.01, 172.79 53.21, 174.85 52.63, 173.63 52.15)),
        ((144.41 13.44, 144.90 13.85, 145.16 13.60, 144.89 13.11, 144.65 13.03, 144.46 13.14,
          144.41 13.44)),
        ((179.98 51.78, 179.39 51.73, 179.18 52.04, 179.46 52.22, 179.82 52.22, 180.11 52.02,
          179.98 51.78)),
        ((-170.35 -14.35, -170.76 -14.58, -170.96 -14.50, -171.02 -14.21, -170.72 -14.03, -170.45 -14.08,
          -170.35 -14.35))
    )
    ";

    /// [USA], with each of its polygons lined up with `reference`
    /// longitude, as [GeometryBuilder] lines them up with its first
    /// member way.
    fn usa(reference: f64) -> Result<MultiPolygon> {
        use wkt::TryFromWkt;
        let mut usa = MultiPolygon::<f64>::try_from_wkt_str(USA)
            .map_err(|e| anyhow::anyhow!("bad WKT: {e}"))?;
        for polygon in usa.iter_mut() {
            let r = polygon.bounding_rect().expect("bbox");
            let center = (r.min().x + r.max().x) / 2.0;
            if center - reference > 180.0 {
                polygon.translate_mut(-360.0, 0.0);
            } else if reference - center > 180.0 {
                polygon.translate_mut(360.0, 0.0);
            }
        }
        Ok(usa)
    }

    /// The United States reach from Guam at 144° E across the
    /// antimeridian to Puerto Rico at 65° W, and the islands around
    /// Semisopochnoi lie on the antimeridian itself. Wherever the
    /// geometry builder started, a lookup should find the country.
    #[test]
    fn test_usa() -> Result<()> {
        let inside = [
            ("Washington", 38.8977, -77.0365),
            ("Anchorage", 61.2181, -149.9003),
            ("Honolulu", 21.3069, -157.8583),
            ("Hagåtña, Guam", 13.4757, 144.7489),
            ("San Juan, Puerto Rico", 18.4655, -66.1057),
            ("Pago Pago, American Samoa", -14.2756, -170.7020),
            ("Attu Island", 52.88, 173.00),
            ("Semisopochnoi Island", 51.96, 179.60),
            ("Adak", 51.88, -176.65),
        ];
        let outside = [
            ("Ottawa", 45.4215, -75.6972),
            ("Mexico City", 19.4326, -99.1332),
            ("Havana", 23.1136, -82.3666),
            ("Tokyo", 35.6762, 139.6503),
            ("Petropavlovsk-Kamchatsky", 53.0245, 158.6433),
            ("North Pacific", 30.0, -150.0),
            ("Bering Sea, west of the antimeridian", 56.0, 175.0),
        ];
        // As assembled by polygons.openstreetmap.fr and put together
        // again; starting from Guam; from Attu; and from Puerto Rico.
        for reference in [0.0, 144.75, 173.0, -66.1] {
            let usa = usa(reference)?;
            let unit = make_unit(
                1,
                "admin_level=2".into(),
                Names::simple("United States"),
                usa,
            );
            assert!(unit.fits, "reference {reference}");
            let bbox = unit.geometry.bounding_rect().expect("bbox");
            assert!(bbox.min().x >= -MAX_LONGITUDE && bbox.max().x <= MAX_LONGITUDE);
            let workdir = TempDir::new()?;
            let mut writer = AdminTableWriter::create(&path(workdir.path()), MATCH_KEY_VERSION)?;
            write_unit(&mut writer, &mut Counts::default(), unit)?;
            let table = writer.finish()?;
            for (place, lat, lng) in inside {
                assert_eq!(
                    names_at(&table, lat, lng),
                    ["admin_level=2 United States"],
                    "{place}, reference {reference}"
                );
            }
            for (place, lat, lng) in outside {
                assert!(
                    names_at(&table, lat, lng).is_empty(),
                    "{place}, reference {reference}"
                );
            }
        }
        Ok(())
    }

    /// Antarctica as OSM maps it (relation 2186646), very coarsely: a
    /// ring in plain longitude and latitude, along 60° S from 180° to
    /// −180°, down the −180° meridian, back along 85.05° S, and up the
    /// 180° meridian, in member ways running the same way as OSM's.
    /// The geometry builder can't close this ring, so [assemble] has to
    /// fall back to [stitch_planar].
    #[test]
    fn test_antarctica() -> Result<()> {
        let ways: &[&[(f64, f64)]] = &[
            &[(180.0, -60.0), (90.0, -60.0), (0.0, -60.0)],
            &[(0.0, -60.0), (-90.0, -60.0), (-180.0, -60.0)],
            &[(-180.0, -60.0), (-180.0, -77.7)],
            &[(-180.0, -77.7), (-180.0, -85.05)],
            &[(-180.0, -85.05), (-90.0, -85.05), (0.0, -85.05)],
            &[(0.0, -85.05), (90.0, -85.05), (180.0, -85.05)],
            &[(180.0, -85.05), (180.0, -77.7)],
            &[(180.0, -77.7), (180.0, -60.0)],
        ];
        let lines: Vec<Geometry> = ways
            .iter()
            .map(|w| build_line(w.iter().map(|(x, y)| coord! { x: *x, y: *y }).collect()))
            .collect::<Option<_>>()
            .expect("lines");
        let (polygons, planar) = assemble(&lines).expect("polygons");
        assert!(planar);
        assert_eq!(polygons.0.len(), 1);
        let unit = make_unit(
            1,
            "admin_level=2".into(),
            Names::simple("Antarctica"),
            polygons,
        );
        assert!(unit.fits && unit.around_pole);
        let workdir = TempDir::new()?;
        let mut writer = AdminTableWriter::create(&path(workdir.path()), MATCH_KEY_VERSION)?;
        write_unit(&mut writer, &mut Counts::default(), unit)?;
        let table = writer.finish()?;
        let inside = [
            ("McMurdo Station", -77.85, 166.67),
            ("Vostok Station", -78.46, 106.84),
            ("Palmer Station", -64.77, -64.05),
            ("Dumont d'Urville Station", -66.66, 140.0),
            ("just east of the antimeridian", -70.0, -179.99),
            ("just west of the antimeridian", -70.0, 179.99),
        ];
        for (place, lat, lng) in inside {
            assert_eq!(
                names_at(&table, lat, lng),
                ["admin_level=2 Antarctica"],
                "{place}"
            );
        }
        // OSM's ring stops at 85.05° S, the edge of the Web Mercator
        // map, so the South Pole itself is not in it.
        let outside = [
            ("Ushuaia", -54.8, -68.3),
            ("Hobart", -42.88, 147.33),
            ("Cape Town", -33.92, 18.42),
            ("South Georgia", -54.28, -36.5),
            ("South Pole", -89.99, 0.0),
        ];
        for (place, lat, lng) in outside {
            assert!(names_at(&table, lat, lng).is_empty(), "{place}");
        }
        Ok(())
    }

    /// A table with one unit made from `polygons` by [make_unit], so
    /// simplified, grown and covered as in a real build.
    fn table_of(polygons: MultiPolygon) -> Result<(TempDir, AdminTable<'static>)> {
        let unit = make_unit(1, "admin_level=8".into(), Names::simple("Test"), polygons);
        assert!(unit.fits);
        assert!(!unit.covering.is_empty());
        let workdir = TempDir::new()?;
        let mut writer = AdminTableWriter::create(&path(workdir.path()), MATCH_KEY_VERSION)?;
        write_unit(&mut writer, &mut Counts::default(), unit)?;
        let table = writer.finish()?;
        Ok((workdir, table))
    }

    fn found(table: &AdminTable, lat: f64, lng: f64) -> bool {
        !names_at(table, lat, lng).is_empty()
    }

    /// Oberegg (relation 1683915) has an exclave about 90 m across.
    /// With the 38 m tolerance of the whole municipality, Douglas–Peucker
    /// turned it into a ring that crosses itself, and the buffer in
    /// [grow] then dropped it (#1238). Every point of the exclave must
    /// still be found. The exclave is the closed member way of relation
    /// 1683915 as of December 2026; the square stands in for the rest of
    /// the municipality.
    /// Data © OpenStreetMap contributors, ODbL 1.0.
    #[test]
    fn test_simplify_keeps_small_exclave() -> Result<()> {
        // As assembled, after the way pass simplified it by 5 m.
        let exclave = polygon![
            (x: 9.6122365, y: 47.4435004),
            (x: 9.6121009, y: 47.4433832),
            (x: 9.6122154, y: 47.4432829),
            (x: 9.6129801, y: 47.4431656),
            (x: 9.6130426, y: 47.4433713),
            (x: 9.6132776, y: 47.4434349),
            (x: 9.6131129, y: 47.4436904),
            (x: 9.6126247, y: 47.4435831),
            (x: 9.6123495, y: 47.4434344),
            (x: 9.6122365, y: 47.4435004),
        ];
        let main = polygon![
            (x: 9.51, y: 47.39),
            (x: 9.562, y: 47.39),
            (x: 9.562, y: 47.423),
            (x: 9.51, y: 47.423),
            (x: 9.51, y: 47.39),
        ];
        let unit = MultiPolygon::new(vec![main, exclave.clone()]);
        let (simplified, tolerance) = simplify(&unit);
        assert!((tolerance * METERS_PER_DEGREE - 38.0).abs() < 2.0);
        assert!(simplified.is_valid());
        assert_eq!(grow(&simplified, tolerance).0.len(), 2);
        let (_workdir, table) = table_of(unit)?;
        for c in exclave.exterior().coords() {
            assert!(found(&table, c.y, c.x), "{c:?}");
        }
        Ok(())
    }

    /// Douglas–Peucker doesn't preserve topology: here, it would
    /// straighten a bump in the outer ring so that a hole near it ends up
    /// outside. That polygon would be invalid, so [simplify] keeps the
    /// original one (#1238). Every point of the original unit must still
    /// be found.
    #[test]
    fn test_simplify_moves_hole_outside() -> Result<()> {
        // About 1.1 km wide, so the tolerance is about 9 m (8e-5°); the
        // bump is 7.8 m deep, and the hole 2 m tall, inside the bump.
        let polygon = Polygon::new(
            LineString::from(vec![
                (8.0, 47.0),
                (8.005, 46.99993),
                (8.01, 47.0),
                (8.01, 47.01),
                (8.0, 47.01),
                (8.0, 47.0),
            ]),
            vec![LineString::from(vec![
                (8.004, 46.99996),
                (8.006, 46.99996),
                (8.006, 46.99998),
                (8.004, 46.99998),
                (8.004, 46.99996),
            ])],
        );
        let (simplified, _) = simplify(&MultiPolygon::new(vec![polygon.clone()]));
        assert_eq!(simplified.0[0], polygon, "kept as it was");
        let (_dir, table) = table_of(MultiPolygon::new(vec![polygon]))?;
        assert!(found(&table, 47.005, 8.005));
        assert!(
            found(&table, 46.99994, 8.005),
            "in the bump, below the hole"
        );
        assert!(
            found(&table, 46.99999, 8.005),
            "in the bump, above the hole"
        );
        assert!(found(&table, 47.0001, 8.0001));
        assert!(!found(&table, 46.999, 8.005));
        Ok(())
    }

    /// A ring that crosses itself, as broken OSM data or simplification
    /// can make: a bow tie. Both of its lobes count.
    #[test]
    fn test_self_crossing_ring() -> Result<()> {
        let bow_tie = Polygon::new(
            LineString::from(vec![
                (8.0, 47.0),
                (8.01, 47.01),
                (8.01, 47.0),
                (8.0, 47.01),
                (8.0, 47.0),
            ]),
            vec![],
        );
        let (_dir, table) = table_of(MultiPolygon::new(vec![bow_tie]))?;
        assert!(found(&table, 47.005, 8.001), "left lobe");
        assert!(found(&table, 47.005, 8.009), "right lobe");
        assert!(!found(&table, 47.009, 8.005), "above the crossing");
        assert!(!found(&table, 47.02, 8.005));
        Ok(())
    }

    /// Broken OSM data going through the whole build: a way that lists
    /// the same node twice in a row, and two nodes 1 mm apart.
    #[test]
    fn test_repeated_and_near_nodes() -> Result<()> {
        let ways: &[&[(f64, f64)]] = &[
            &[(8.0, 47.0), (8.0, 47.0), (8.01, 47.0), (8.01, 47.00000001)],
            &[
                (8.01, 47.00000001),
                (8.01, 47.01),
                (8.01, 47.01),
                (8.0, 47.01),
            ],
            &[(8.0, 47.01), (8.0, 47.0)],
        ];
        let lines: Vec<Geometry> = ways
            .iter()
            .map(|w| build_line(w.iter().map(|(x, y)| coord! { x: *x, y: *y }).collect()))
            .collect::<Option<_>>()
            .expect("lines");
        let (polygons, _) = assemble(&lines).expect("polygons");
        let (_dir, table) = table_of(polygons)?;
        assert!(found(&table, 47.005, 8.005));
        assert!(found(&table, 47.00001, 8.00999));
        assert!(!found(&table, 47.02, 8.005));
        Ok(())
    }

    /// Parts of a unit that overlap: the even–odd test would cancel
    /// them out where they overlap, so they must be merged first.
    #[test]
    fn test_overlapping_parts() -> Result<()> {
        let square = |x: f64, y: f64| {
            Polygon::new(
                LineString::from(vec![
                    (x, y),
                    (x + 0.01, y),
                    (x + 0.01, y + 0.01),
                    (x, y + 0.01),
                    (x, y),
                ]),
                vec![],
            )
        };
        let parts = MultiPolygon::new(vec![square(8.0, 47.0), square(8.005, 47.005)]);
        let (_dir, table) = table_of(parts.clone())?;
        assert!(found(&table, 47.0075, 8.0075), "where both overlap");
        assert!(found(&table, 47.002, 8.002));
        assert!(found(&table, 47.013, 8.013));
        assert!(!found(&table, 47.013, 8.002));
        // Also when the parts don't get grown.
        let merged = merge_parts(parts);
        assert_eq!(merged.0.len(), 1);
        Ok(())
    }

    /// A unit right at the South Pole grows beyond 90° S.
    #[test]
    fn test_grow_beyond_pole() -> Result<()> {
        let polygon = Polygon::new(
            LineString::from(vec![
                (0.0, -89.99999),
                (10.0, -89.99999),
                (10.0, -89.99),
                (0.0, -89.99),
                (0.0, -89.99999),
            ]),
            vec![],
        );
        let unit = make_unit(
            1,
            "admin_level=8".into(),
            Names::simple("Pole"),
            MultiPolygon::new(vec![polygon.clone()]),
        );
        let bbox = unit.geometry.bounding_rect().expect("bbox");
        assert!(bbox.min().y < -90.0, "{bbox:?}");
        let (_dir, table) = table_of(MultiPolygon::new(vec![polygon]))?;
        assert!(found(&table, -89.995, 5.0));
        assert!(!found(&table, -89.95, 5.0));
        Ok(())
    }

    #[test]
    fn test_stitch_planar() {
        let line = |c: &[(f64, f64)]| Geometry::LineString(LineString::from(c.to_vec()));
        // A square with a square hole, each ring in two halves, one of
        // them reversed.
        let lines = [
            line(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0)]),
            line(&[(0.0, 0.0), (0.0, 4.0), (4.0, 4.0)]),
            line(&[(1.0, 1.0), (2.0, 1.0), (2.0, 2.0)]),
            line(&[(2.0, 2.0), (1.0, 2.0), (1.0, 1.0)]),
        ];
        let stitched = stitch_planar(&lines).expect("polygons");
        assert_eq!(stitched.0.len(), 1);
        assert_eq!(stitched.0[0].interiors().len(), 1);
        // A ring that doesn't close.
        assert_eq!(stitch_planar(&lines[..3]), None);
    }

    #[test]
    fn test_build() -> Result<()> {
        // A made-up canton with two municipalities, which share a
        // border way, and a neighbourhood; written by
        // `tests/test_data/admin-units.py`.
        let workdir = TempDir::new()?;
        let pbf =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/test_data/admin-units.osm.pbf");
        let mut file = File::open(&pbf)?;
        let mut reader = BlobReader::open(&mut file)?;
        let progress = MultiProgress::new();
        let prunings = Prunings::create(&mut reader, &progress, workdir.path())?;
        // Seven border ways, and the missing way of `Nirgendwo`.
        assert_eq!(prunings.admin_ways.len(), 8);
        let table = build(&mut reader, &prunings, &progress, workdir.path())?;
        let mut units: Vec<String> = (0..table.len() as u32)
            .map(|i| table.unit(i))
            .map(|u| format!("{} {} {:?}", u.kind(), u.name(), u.reference()))
            .collect();
        units.sort();
        assert_eq!(
            units,
            [
                "admin_level=4 Musterkanton Some(\"MK\")",
                "admin_level=8 Ostdorf None",
                "admin_level=8 Westdorf None",
                "place=neighbourhood Dorfmatt None",
            ]
        );
        let westdorf = (0..table.len() as u32)
            .map(|i| table.unit(i))
            .find(|u| u.name() == "Westdorf")
            .expect("Westdorf");
        assert_eq!(
            westdorf.match_key(&match_key("VILLAGE OUEST")),
            Some((NameKind::Current, "Village-Ouest"))
        );
        assert_eq!(
            westdorf.localized_names().collect::<Vec<_>>(),
            [("fr", "Village-Ouest")]
        );
        assert_eq!(table.key_version(), MATCH_KEY_VERSION);
        assert_eq!(
            names_at(&table, 47.03, 8.03),
            [
                "admin_level=4 Musterkanton",
                "admin_level=8 Westdorf",
                "place=neighbourhood Dorfmatt"
            ]
        );
        assert_eq!(
            names_at(&table, 47.05, 8.15),
            ["admin_level=4 Musterkanton", "admin_level=8 Ostdorf"]
        );
        assert!(names_at(&table, 47.2, 8.15).is_empty());
        // The `subarea` members did not punch holes into the canton.
        let canton = (0..table.len() as u32)
            .map(|i| table.unit(i))
            .find(|u| u.name() == "Musterkanton")
            .expect("canton");
        assert!(canton.contains(47.03, 8.03));
        assert!(canton.contains(47.05, 8.15));
        assert!(!ways_path(workdir.path()).exists());

        // Built once, then reused.
        let modified = std::fs::metadata(path(workdir.path()))?.modified()?;
        let again = build(&mut reader, &prunings, &progress, workdir.path())?;
        assert_eq!(again.len(), table.len());
        assert_eq!(
            std::fs::metadata(path(workdir.path()))?.modified()?,
            modified
        );
        Ok(())
    }

    /// Builds the table from the extract at `$OSMDIFFS_ADMIN_PBF`, and
    /// times lookups on a grid of points over its units. Not run by
    /// default; for trying the table on a regional extract:
    ///
    /// ```sh
    /// OSMDIFFS_ADMIN_PBF=switzerland.osm.pbf \
    ///     cargo test --release -- --ignored admin_extract --nocapture
    /// ```
    #[test]
    #[ignore]
    fn admin_extract() -> Result<()> {
        let Some(pbf) = std::env::var_os("OSMDIFFS_ADMIN_PBF") else {
            return Ok(());
        };
        let workdir = TempDir::new_in(".")?;
        let mut file = File::open(&pbf)?;
        let mut reader = BlobReader::open(&mut file)?;
        let progress = MultiProgress::new();
        let start = std::time::Instant::now();
        let prunings = Prunings::create(&mut reader, &progress, workdir.path())?;
        let prune_secs = start.elapsed().as_secs_f64();
        let start = std::time::Instant::now();
        let table = build(&mut reader, &prunings, &progress, workdir.path())?;
        let build_secs = start.elapsed().as_secs_f64();
        let mut kinds: HashMap<&str, u64> = HashMap::new();
        let mut bbox: Option<Rect> = None;
        for i in 0..table.len() as u32 {
            let unit = table.unit(i);
            *kinds.entry(unit.kind()).or_default() += 1;
            if let Some(r) = unit.bounding_rect() {
                bbox = Some(match bbox {
                    None => r,
                    Some(b) => Rect::new(
                        coord! { x: b.min().x.min(r.min().x), y: b.min().y.min(r.min().y) },
                        coord! { x: b.max().x.max(r.max().x), y: b.max().y.max(r.max().y) },
                    ),
                });
            }
        }
        let mut sizes = [0_usize; 5];
        let mut wide = 0;
        for i in 0..table.len() as u32 {
            let s = table.unit(i).polygon_sizes();
            for k in 0..4 {
                sizes[k] += s[k];
            }
            wide += usize::from(s[4] == 4);
        }
        println!(
            "polygons: {} bytes, {} vertices, {} bands, {} listed edges, {wide} with 4-byte indices",
            sizes[0], sizes[1], sizes[2], sizes[3]
        );
        let mut kinds: Vec<_> = kinds.into_iter().collect();
        kinds.sort_by_key(|k| std::cmp::Reverse(k.1));
        println!(
            "prune {prune_secs:.1}s, build {build_secs:.1}s, {} units, {} rows, {} bytes, admin coords {}",
            table.len(),
            table.row_count(),
            std::fs::metadata(path(workdir.path()))?.len(),
            prunings.admin_coords.len(),
        );
        println!("kinds: {kinds:?}");
        let Some(bbox) = bbox else {
            return Ok(());
        };
        let mut stats = crate::tables::AdminLookupStats::default();
        let (mut lookups, mut found, mut hits) = (0_u64, 0_u64, 0_u64);
        let mut times: Vec<u64> = Vec::new();
        let n = 400;
        for i in 0..n {
            for j in 0..n {
                let lng = bbox.min().x + bbox.width() * (i as f64 + 0.5) / n as f64;
                let lat = bbox.min().y + bbox.height() * (j as f64 + 0.5) / n as f64;
                let t = std::time::Instant::now();
                let units = table.units_at(lat, lng, &mut stats);
                times.push(t.elapsed().as_nanos() as u64);
                lookups += 1;
                found += units.len() as u64;
                hits += u64::from(!units.is_empty());
            }
        }
        times.sort_unstable();
        let pct = |p: f64| times[((times.len() - 1) as f64 * p) as usize];
        println!(
            "{lookups} lookups, {hits} with units, {found} units; rows {}, interior hits {}, polygon tests {}, polygon hits {}, edge tests {}",
            stats.rows,
            stats.interior_hits,
            stats.polygon_tests,
            stats.polygon_hits,
            stats.edge_tests
        );
        println!(
            "lookup ns: mean {}, p50 {}, p90 {}, p99 {}, max {}",
            times.iter().sum::<u64>() / times.len() as u64,
            pct(0.5),
            pct(0.9),
            pct(0.99),
            times[times.len() - 1]
        );
        for (lat, lng) in [
            (47.3769, 8.5417),
            (46.9480, 7.4474),
            (46.2044, 6.1432),
            (46.0037, 8.9511),
        ] {
            let units = table.units_at(lat, lng, &mut stats);
            let names: Vec<String> = units
                .iter()
                .map(|u| format!("{} {}", u.kind(), u.name()))
                .collect();
            println!("{lat},{lng}: {names:?}");
        }
        Ok(())
    }
}
