//! Normalizes AllThePlaces' `addr:city` to the name that OpenStreetMap
//! uses around the feature
//! ([brawer/osmdiffs#1188](https://github.com/brawer/osmdiffs/issues/1188);
//! see "Normalizing `addr:city`" in `docs/notes/2026-12-12-admin-units.md`).
//!
//! Which kind of unit gives `addr:city` differs by country, and even
//! within one: in Germany it is the municipality (`admin_level=8`), but
//! Berlin is a state (`admin_level=4`); in Great Britain, OSM's
//! `addr:city` is the post town, which is often no unit at all. So
//! instead of a table by country, [CityNames] learns from OSM's own
//! features, unit by unit:
//!
//! - how many OSM features with `addr:city` lie in the unit, and how many
//!   of them name the unit itself: its *share*. Berlin's is high, the
//!   share of its district Charlottenburg is close to zero, since
//!   OSM's features there say `addr:city=Berlin`;
//! - and how they spell the unit's name: `Biel/Bienne`, `Zürich`.
//!
//! [CityNames::normalize] then finds the unit that ATP's value names,
//! and gives OSM's spelling of it. If OSM rarely uses that unit for
//! `addr:city`, as for Charlottenburg, but a larger unit around the
//! feature has a clear share, it gives that unit's name instead. If the
//! value names no unit, a place node of that name nearby confirms it,
//! as for `Johannesburg`, which OSM maps only as a node, and fixes its
//! case and accents.

use super::state_conventions::top_string;
use crate::matchers::street::match_key;
use crate::pipeline::osm::{PLACE_COARSE_LEVEL, PLACE_FINE_LEVEL};
use crate::tables::{AdminUnit, NameKind, StreetTable};
use s2::cellid::CellID;
use std::cmp::Reverse;
use std::collections::HashMap;

/// A unit's share is trusted only if at least this many OSM features
/// with `addr:city` lie in it.
pub(super) const MIN_FEATURES: u64 = 10;

/// A spelling is learned only if at least this many OSM features use it.
pub(super) const MIN_SPELLING: u64 = 3;

/// ATP's own spelling stays if OSM uses it for at least this share of
/// the features that name the unit (and [MIN_SPELLING] of them):
/// `Bruxelles` and `Brussel` both stay in Brussels.
const KEEP_SHARE: f64 = 0.1;

/// A unit whose share is below this is one that OSM doesn't use for
/// `addr:city`, such as a Berlin district, or a country.
const RARE_SHARE: f64 = 0.05;

/// A unit around the feature replaces a rare one only if its share is
/// at least this.
const CITY_SHARE: f64 = 0.5;

/// How many countries the logs list.
pub(super) const TOP_COUNTRIES: usize = 40;

/// How many kinds of unit they list per country.
const TOP_KINDS: usize = 4;

/// How a value names a unit, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Naming {
    /// The unit's `name`, one of its `name:<lang>`, or its `ref`,
    /// exactly.
    Exact = 0,
    /// Another current name, or one of the above spelled differently,
    /// by match key: `ZURICH`, `Zurich`.
    Current = 1,
    /// An alternative name, such as `alt_name` or `short_name`.
    Alternative = 2,
    /// A historic name, `old_name`.
    Historic = 3,
}

/// The `admin_level` of a unit of kind `kind`, or `None` for a place
/// area.
fn admin_level(kind: &str) -> Option<u16> {
    kind.strip_prefix("admin_level=")?.parse().ok()
}

/// Which of `units` the value names, and how; `None` if it names none.
/// If it names several, the best [Naming] wins, then any boundary over
/// a place area, then the most local boundary: for `Zürich`, the city
/// (`admin_level=8`) over the canton (`admin_level=4`), since a city's
/// name is what `addr:city` is about.
pub(super) fn named_unit(value: &str, units: &[AdminUnit]) -> Option<(usize, Naming)> {
    named_unit_by(value, &match_key(value), units).or_else(|| {
        let key = umlaut_key(value)?;
        named_unit_by(value, &key, units).map(|(i, naming)| (i, naming.max(Naming::Current)))
    })
}

/// How well a value names a unit, best first: by [Naming], then
/// boundaries before place areas, then the most local boundary, then
/// the OSM feature id, so that the result doesn't depend on order.
type Rank = (Naming, bool, Reverse<u16>, u64);

/// [named_unit], with `key` as the value's match key.
fn named_unit_by(value: &str, key: &str, units: &[AdminUnit]) -> Option<(usize, Naming)> {
    let mut best: Option<(Rank, usize)> = None;
    for (i, unit) in units.iter().enumerate() {
        let naming = if unit.name() == value
            || unit.reference() == Some(value)
            || unit.localized_names().any(|(_, n)| n == value)
        {
            Naming::Exact
        } else if key.is_empty() {
            continue;
        } else {
            match unit.match_key(key) {
                Some((NameKind::Current, _)) => Naming::Current,
                Some((NameKind::Alternative, _)) => Naming::Alternative,
                Some((NameKind::Historic, _)) => Naming::Historic,
                None => continue,
            }
        };
        let level = admin_level(unit.kind());
        let rank = (
            naming,
            level.is_none(),
            Reverse(level.unwrap_or(0)),
            unit.feature_id(),
        );
        if best.as_ref().is_none_or(|(b, _)| rank < *b) {
            best = Some((rank, i));
        }
    }
    best.map(|((naming, ..), i)| (i, naming))
}

/// The match key of `value` with `ae`, `oe` and `ue` read as the
/// German umlauts that they often stand for when written without them:
/// `zurich` for `ZUERICH`, `dudingen` for `Duedingen`. `None` if the
/// value has none of them.
fn umlaut_key(value: &str) -> Option<String> {
    let lower = value.to_lowercase();
    if !["ae", "oe", "ue"].iter().any(|d| lower.contains(d)) {
        return None;
    }
    Some(match_key(
        &lower
            .replace("ae", "a")
            .replace("oe", "o")
            .replace("ue", "u"),
    ))
}

/// What OSM's features say about one unit.
#[derive(Clone, Debug, Default)]
pub(super) struct CityUnit {
    /// OSM features with `addr:city` that lie in the unit.
    pub(super) inside: u64,
    /// ... and whose `addr:city` names the unit; see [named_unit].
    pub(super) named: u64,
    /// How those features spell it, with counts.
    pub(super) spellings: HashMap<String, u64>,
}

impl CityUnit {
    /// The share of the features in the unit that name it, if there
    /// are at least [MIN_FEATURES] of them.
    pub(super) fn share(&self) -> Option<f64> {
        (self.inside >= MIN_FEATURES).then(|| self.named as f64 / self.inside as f64)
    }

    /// The spelling most features use, if at least [MIN_SPELLING] do;
    /// the smallest string on a tie, so it doesn't depend on hash order.
    pub(super) fn spelling(&self) -> Option<&str> {
        self.spellings
            .iter()
            .filter(|(_, n)| **n >= MIN_SPELLING)
            .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
            .map(|(s, _)| s.as_str())
    }

    /// Whether OSM uses `value` itself for this unit, often enough to
    /// keep it.
    fn uses(&self, value: &str) -> bool {
        self.spellings.get(value).is_some_and(|n| {
            *n >= MIN_SPELLING && *n as f64 >= KEEP_SHARE * self.named.max(1) as f64
        })
    }

    fn is_rare(&self) -> bool {
        self.share().is_some_and(|s| s < RARE_SHARE)
    }
}

/// What OSM's features say about the `addr:city` of one country, for
/// the log.
#[derive(Clone, Debug, Default)]
pub(super) struct CountryCities {
    /// OSM features with `addr:city`.
    pub(super) values: u64,
    /// ... with no unit around.
    pub(super) no_units: u64,
    /// ... whose value names none of the units around.
    pub(super) no_match: u64,
    /// Values that name a unit, by the unit's kind.
    pub(super) kinds: HashMap<String, u64>,
}

/// How [CityNames::normalize] got its result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum How {
    /// The value is the name of a unit, as OSM spells it there, or of a
    /// place node nearby.
    Same = 0,
    /// The value names a unit, which OSM spells differently: `ZURICH`
    /// as `Zürich`.
    Respelled = 1,
    /// The value names a unit that OSM rarely uses for `addr:city`,
    /// such as a district; a larger unit around, which OSM does use,
    /// gives the name.
    LargerUnit = 2,
    /// The value names no unit, but a place node nearby, which spells
    /// it with other case or accents: `BASEL` as `Basel`.
    PlaceNode = 3,
    /// The value names a unit that OSM rarely uses, and nothing could
    /// replace it. No result.
    RareUnit = 4,
    /// The value names nothing around. No result.
    Unknown = 5,
    /// No unit around at all. No result.
    NoUnits = 6,
}

impl How {
    pub(super) const ALL: [How; 7] = [
        How::Same,
        How::Respelled,
        How::LargerUnit,
        How::PlaceNode,
        How::RareUnit,
        How::Unknown,
        How::NoUnits,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            How::Same => "same",
            How::Respelled => "respelled",
            How::LargerUnit => "larger_unit",
            How::PlaceNode => "place_node",
            How::RareUnit => "rare_unit",
            How::Unknown => "unknown",
            How::NoUnits => "no_units",
        }
    }
}

/// What OSM's own `addr:city` values say, by unit and by country.
#[derive(Default)]
pub(super) struct CityNames {
    /// By the unit's OSM feature id; see `AdminUnit::feature_id`.
    pub(super) units: HashMap<u64, CityUnit>,
    pub(super) countries: HashMap<[u8; 2], CountryCities>,
}

impl CityNames {
    /// Counts `value`, the `addr:city` of an OSM feature in `country`
    /// that lies in `units`.
    pub(super) fn add(&mut self, country: [u8; 2], value: &str, units: &[AdminUnit]) {
        let counts = self.countries.entry(country).or_default();
        counts.values += 1;
        if units.is_empty() {
            counts.no_units += 1;
            return;
        }
        for unit in units {
            self.units.entry(unit.feature_id()).or_default().inside += 1;
        }
        let Some((i, _)) = named_unit(value, units) else {
            counts.no_match += 1;
            return;
        };
        let unit = &units[i];
        *counts.kinds.entry(unit.kind().to_string()).or_default() += 1;
        let u = self.units.entry(unit.feature_id()).or_default();
        u.named += 1;
        *u.spellings.entry(value.to_string()).or_default() += 1;
    }

    pub(super) fn merge(mut self, other: CityNames) -> CityNames {
        for (id, theirs) in other.units {
            let mine = self.units.entry(id).or_default();
            mine.inside += theirs.inside;
            mine.named += theirs.named;
            for (s, n) in theirs.spellings {
                *mine.spellings.entry(s).or_default() += n;
            }
        }
        for (country, theirs) in other.countries {
            let mine = self.countries.entry(country).or_default();
            mine.values += theirs.values;
            mine.no_units += theirs.no_units;
            mine.no_match += theirs.no_match;
            for (kind, n) in theirs.kinds {
                *mine.kinds.entry(kind).or_default() += n;
            }
        }
        self
    }

    /// What OSM's features say about the unit with OSM feature id `id`.
    pub(super) fn unit(&self, id: u64) -> Option<&CityUnit> {
        self.units.get(&id)
    }

    /// ATP's `addr:city` `value`, for a feature in `units`, as OSM
    /// would spell it; see the module documentation. `places` gives the
    /// place nodes around the feature, and is called only if needed.
    pub(super) fn normalize<'n>(
        &self,
        value: &str,
        units: &[AdminUnit],
        places: impl FnOnce(&str) -> Vec<&'n str>,
    ) -> (Option<String>, How) {
        let named = named_unit(value, units);
        let mut how = if units.is_empty() {
            How::NoUnits
        } else {
            How::Unknown
        };
        if let Some((i, naming)) = named {
            let unit = &units[i];
            let learned = self.unit(unit.feature_id());
            match learned {
                Some(u) if u.is_rare() => {
                    how = How::RareUnit;
                    if let Some(name) = self.larger_unit(unit, units) {
                        return (Some(name.to_string()), How::LargerUnit);
                    }
                }
                _ => {
                    let spelling = match learned {
                        Some(u) if u.uses(value) => value,
                        Some(u) => match u.spelling() {
                            Some(s) => s,
                            None => fallback(unit, value, naming),
                        },
                        None => fallback(unit, value, naming),
                    };
                    let how = if spelling == value {
                        How::Same
                    } else {
                        How::Respelled
                    };
                    return (Some(spelling.to_string()), how);
                }
            }
        }
        // Place nodes give no OSM features to learn from, so their
        // names only fix case and accents: `BASEL` gives `Basel`, but
        // `Haute-Nendaz` stays, although the node says `Haute Nendaz`.
        let names = places(value);
        let respelled: Vec<&str> = names
            .iter()
            .copied()
            .filter(|n| respellable(value, n))
            .collect();
        match respelled.as_slice() {
            [name] if *name == value => (Some(value.to_string()), How::Same),
            [name] => (Some(name.to_string()), How::PlaceNode),
            [] if !names.is_empty() => (Some(value.to_string()), How::Same),
            _ => (None, how),
        }
    }

    /// The spelling of the most local unit of `units` that is larger
    /// than `rare` (a boundary at a lower `admin_level`, or any boundary
    /// if `rare` is a place area) and has a share of at least
    /// [CITY_SHARE]; the highest share on a tie. Most local, because a
    /// unit's polygon is grown by up to 200 m, so a village just outside
    /// Berlin is found in Berlin too. The other way round, a city for a
    /// value that names its state, is left alone: ATP's value may then
    /// be a postal town.
    fn larger_unit<'s>(&'s self, rare: &AdminUnit, units: &[AdminUnit]) -> Option<&'s str> {
        let rare_level = admin_level(rare.kind()).unwrap_or(u16::MAX);
        units
            .iter()
            .filter_map(|u| {
                let level = admin_level(u.kind()).filter(|l| *l < rare_level)?;
                let learned = self.unit(u.feature_id())?;
                let share = learned.share().filter(|s| *s >= CITY_SHARE)?;
                Some((level, share, u.feature_id(), learned.spelling()?))
            })
            .max_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(b.2.cmp(&a.2)))
            .map(|(.., spelling)| spelling)
    }
}

impl CityNames {
    /// Logs a summary, and a line for each of the [TOP_COUNTRIES]
    /// countries with the most values.
    pub(super) fn log(&self, elapsed_ms: u64) {
        let sum = |f: fn(&CountryCities) -> u64| self.countries.values().map(f).sum::<u64>();
        let values = sum(|c| c.values);
        let (no_units, no_match) = (sum(|c| c.no_units), sum(|c| c.no_match));
        let (mut cities, mut rare) = (0, 0);
        for u in self.units.values() {
            if u.share().is_some_and(|s| s >= CITY_SHARE) {
                cities += 1;
            } else if u.is_rare() {
                rare += 1;
            }
        }
        log::info!(
            values = values,
            matched = values - no_units - no_match,
            no_match = no_match,
            no_units = no_units,
            units = self.units.len(),
            units_named = self.units.values().filter(|u| u.named > 0).count(),
            units_with_spelling = self.units.values().filter(|u| u.spelling().is_some()).count(),
            units_city = cities,
            units_rare = rare,
            min_features = MIN_FEATURES,
            elapsed_ms = elapsed_ms;
            "admin units: learned addr:city from OSM"
        );
        let mut countries: Vec<(&[u8; 2], &CountryCities)> = self.countries.iter().collect();
        countries.sort_by(|a, b| b.1.values.cmp(&a.1.values).then(a.0.cmp(b.0)));
        for (country, c) in countries.into_iter().take(TOP_COUNTRIES) {
            let code = String::from_utf8_lossy(country).into_owned();
            log::info!(
                country = code.as_str(),
                values = c.values,
                matched = c.values - c.no_units - c.no_match,
                no_match = c.no_match,
                no_units = c.no_units,
                kinds = top_string(c.kinds.iter().map(|(k, n)| (k.clone(), *n)), TOP_KINDS)
                    .as_str();
                "admin units: OSM addr:city in {code}"
            );
        }
    }
}

/// How to spell `unit` for `value` without OSM's features to go by.
/// A historic name gives the current one, and a current name spelled
/// with other case or accents (`ZURICH`, `Geneve`) gives the name as
/// OSM spells it. Anything else stays as written: an alternative name
/// may be how addresses spell the place, and so may other punctuation,
/// as in the Swiss postal name `Stalden VS` for the municipality
/// `Stalden (VS)`.
fn fallback<'a>(unit: &AdminUnit<'a>, value: &'a str, naming: Naming) -> &'a str {
    let name = match naming {
        Naming::Exact | Naming::Alternative => return value,
        Naming::Current | Naming::Historic => unit.match_key(&match_key(value)).map(|(_, n)| n),
    };
    match name {
        Some(name) if naming == Naming::Historic || respellable(value, name) => name,
        _ => value,
    }
}

/// Whether `name` spells `value` with nothing but other case or
/// accents: `ZÜRICH` and `Zurich` for `Zürich`, but not `St-Imier` for
/// `St. Imier` nor `Haute Nendaz` for `Haute-Nendaz`.
fn respellable(value: &str, name: &str) -> bool {
    let separators = |s: &str| -> String { s.chars().filter(|c| !c.is_alphanumeric()).collect() };
    separators(value) == separators(name) && match_key(value) == match_key(name)
}

/// The distinct names of the place nodes in `places` that `key`, a
/// match key, names, around the cell `cell`: cities and towns within
/// about 18 km, other places within about 2 km.
pub(super) fn place_nodes<'t>(
    places: &'t StreetTable<'t>,
    cell: CellID,
    key: &str,
) -> Vec<&'t str> {
    let mut names: Vec<&str> = Vec::new();
    if key.is_empty() {
        return names;
    }
    for level in [PLACE_COARSE_LEVEL, PLACE_FINE_LEVEL] {
        let at = cell.parent(level);
        let mut cells = at.all_neighbors(level);
        cells.push(at);
        cells.sort_unstable_by_key(|c| c.0);
        cells.dedup();
        for c in cells {
            for place in places.in_cell(c.0) {
                if place.match_name == key && !names.contains(&place.name) {
                    names.push(place.name);
                }
            }
        }
    }
    names
}

/// The codes of the Swiss cantons.
const CANTONS: [&str; 26] = [
    "AG", "AI", "AR", "BE", "BL", "BS", "FR", "GE", "GL", "GR", "JU", "LU", "NE", "NW", "OW", "SG",
    "SH", "SO", "SZ", "TG", "TI", "UR", "VD", "VS", "ZG", "ZH",
];

/// A Swiss place name without the canton that tells it apart from
/// others of the same name: `Stalden` for `Stalden VS`, `Stalden (VS)`
/// or `Stalden/VS`, `Pfäffikon` for `Pfäffikon (SZ)`. Other names stay
/// as they are.
pub(super) fn strip_canton(name: &str) -> &str {
    split_canton(name).0
}

/// [strip_canton]'s result, and the canton it took off, if any: `VS`
/// for `Stalden (VS)`.
pub(super) fn split_canton(name: &str) -> (&str, Option<&str>) {
    let trimmed = name.trim_end();
    let (rest, code) = match trimmed.strip_suffix(')') {
        Some(inner) => match inner.rsplit_once('(') {
            Some((rest, code)) => (rest, code.trim()),
            None => return (name, None),
        },
        None => match trimmed.rfind([' ', '/']) {
            Some(i) => (&trimmed[..i], &trimmed[i + 1..]),
            None => return (name, None),
        },
    };
    let rest = rest.trim_end_matches([' ', '/']);
    match CANTONS.iter().find(|c| **c == code) {
        Some(canton) if !rest.is_empty() => (rest, Some(canton)),
        _ => (name, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::{AdminLookupStats, AdminTable, AdminTableWriter, NewAdminUnit};
    use geo::{LineString, MultiPolygon, Polygon};
    use tempfile::TempDir;

    fn square(x0: f64, y0: f64, size: f64) -> MultiPolygon {
        MultiPolygon::new(vec![Polygon::new(
            LineString::from(vec![
                (x0, y0),
                (x0 + size, y0),
                (x0 + size, y0 + size),
                (x0, y0 + size),
                (x0, y0),
            ]),
            vec![],
        )])
    }

    /// Berlin (a state), its district Charlottenburg, Germany, and far
    /// away the canton and city of Zürich.
    fn table(dir: &TempDir) -> anyhow::Result<AdminTable<'static>> {
        let path = dir.path().join("admin.table");
        let mut writer = AdminTableWriter::create(&path, 1)?;
        let cell =
            |lat: f64, lng: f64| CellID::from(s2::latlng::LatLng::from_degrees(lat, lng)).parent(6);
        let berlin = [(cell(52.5, 13.3), false)];
        writer.add(&NewAdminUnit {
            feature_id: 1,
            kind: "admin_level=2",
            name: "Deutschland",
            reference: None,
            localized: &[("en", "Germany")],
            keys: &[
                ("deutschland", NameKind::Current, "Deutschland"),
                ("germany", NameKind::Current, "Germany"),
            ],
            geometry: &square(12.0, 52.0, 2.0),
            covering: &berlin,
        })?;
        writer.add(&NewAdminUnit {
            feature_id: 2,
            kind: "admin_level=4",
            name: "Berlin",
            reference: Some("BE"),
            localized: &[],
            keys: &[("berlin", NameKind::Current, "Berlin")],
            geometry: &square(13.0, 52.3, 0.8),
            covering: &berlin,
        })?;
        writer.add(&NewAdminUnit {
            feature_id: 3,
            kind: "admin_level=10",
            name: "Charlottenburg",
            reference: None,
            localized: &[],
            keys: &[("charlottenburg", NameKind::Current, "Charlottenburg")],
            geometry: &square(13.2, 52.4, 0.2),
            covering: &berlin,
        })?;
        let zurich = [(cell(47.37, 8.54), false)];
        writer.add(&NewAdminUnit {
            feature_id: 4,
            kind: "admin_level=4",
            name: "Zürich",
            reference: Some("ZH"),
            localized: &[],
            keys: &[
                ("zurich", NameKind::Current, "Zürich"),
                ("zh", NameKind::Current, "ZH"),
            ],
            geometry: &square(8.3, 47.2, 0.5),
            covering: &zurich,
        })?;
        writer.add(&NewAdminUnit {
            feature_id: 5,
            kind: "admin_level=8",
            name: "Zürich",
            reference: None,
            localized: &[("fr", "Zurich")],
            keys: &[
                ("zurich", NameKind::Current, "Zürich"),
                ("zuerich", NameKind::Historic, "Zürich"),
            ],
            geometry: &square(8.45, 47.32, 0.15),
            covering: &zurich,
        })?;
        writer.add(&NewAdminUnit {
            feature_id: 6,
            kind: "place=suburb",
            name: "Oerlikon",
            reference: None,
            localized: &[],
            keys: &[("oerlikon", NameKind::Current, "Oerlikon")],
            geometry: &square(8.53, 47.40, 0.03),
            covering: &zurich,
        })?;
        writer.finish()
    }

    fn names<'a>(units: &[AdminUnit<'a>]) -> Vec<&'a str> {
        units.iter().map(|u| u.name()).collect()
    }

    #[test]
    fn test_named_unit() -> anyhow::Result<()> {
        let dir = TempDir::new()?;
        let table = table(&dir)?;
        let stats = &mut AdminLookupStats::default();
        let zh = table.units_at(47.41, 8.54, stats);
        assert_eq!(zh.len(), 3, "{:?}", names(&zh));
        let named = |v: &str| named_unit(v, &zh).map(|(i, n)| (zh[i].kind(), n));
        // The city, not the canton.
        assert_eq!(named("Zürich"), Some(("admin_level=8", Naming::Exact)));
        assert_eq!(named("Zurich"), Some(("admin_level=8", Naming::Exact)));
        assert_eq!(named("ZURICH"), Some(("admin_level=8", Naming::Current)));
        assert_eq!(named("Zuerich"), Some(("admin_level=8", Naming::Historic)));
        assert_eq!(named("ZUERICH"), Some(("admin_level=8", Naming::Historic)));
        assert_eq!(named("OERLIKON"), Some(("place=suburb", Naming::Current)));
        assert_eq!(named("ZH"), Some(("admin_level=4", Naming::Exact)));
        assert_eq!(named("Oerlikon"), Some(("place=suburb", Naming::Exact)));
        assert_eq!(named("Bern"), None);
        assert_eq!(named("--"), None);
        Ok(())
    }

    #[test]
    fn test_strip_canton() {
        assert_eq!(split_canton("Stalden (VS)"), ("Stalden", Some("VS")));
        assert_eq!(split_canton("Stalden"), ("Stalden", None));
        assert_eq!(split_canton("Le Mont XY"), ("Le Mont XY", None));
        assert_eq!(strip_canton("Stalden VS"), "Stalden");
        assert_eq!(strip_canton("Stalden (VS)"), "Stalden");
        assert_eq!(strip_canton("Pfäffikon (SZ)"), "Pfäffikon");
        assert_eq!(strip_canton("Abtwil/SG"), "Abtwil");
        assert_eq!(strip_canton("Wil SG "), "Wil");
        assert_eq!(strip_canton("Zürich"), "Zürich");
        assert_eq!(strip_canton("VS"), "VS");
        assert_eq!(strip_canton("Biel/Bienne"), "Biel/Bienne");
        assert_eq!(strip_canton("Muri (bei Bern)"), "Muri (bei Bern)");
        assert_eq!(strip_canton("Le Mont XY"), "Le Mont XY");
    }

    #[test]
    fn test_respellable() {
        assert!(respellable("ZÜRICH", "Zürich"));
        assert!(respellable("Geneve", "Genève"));
        assert!(respellable("ST.GALLEN", "St.Gallen"));
        assert!(!respellable("ST. GALLEN", "St.Gallen"));
        assert!(!respellable("Stalden VS", "Stalden (VS)"));
        assert!(!respellable("Haute-Nendaz", "Haute Nendaz"));
        assert!(!respellable("Bern", "Basel"));
    }

    #[test]
    fn test_normalize() -> anyhow::Result<()> {
        let dir = TempDir::new()?;
        let table = table(&dir)?;
        let stats = &mut AdminLookupStats::default();
        let charlottenburg = table.units_at(52.5, 13.3, stats);
        assert_eq!(charlottenburg.len(), 3);
        let elsewhere = table.units_at(52.35, 13.05, stats);
        assert_eq!(elsewhere.len(), 2);
        let zh = table.units_at(47.41, 8.54, stats);

        let mut cities = CityNames::default();
        let de = *b"DE";
        for _ in 0..20 {
            cities.add(de, "Berlin", &charlottenburg);
            cities.add(de, "Berlin", &elsewhere);
        }
        cities.add(de, "Charlottenburg", &charlottenburg);
        cities.add(de, "Atlantis", &elsewhere);
        cities.add(de, "Berlin", &[]);
        let ch = *b"CH";
        for _ in 0..8 {
            cities.add(ch, "Zürich", &zh);
        }
        for _ in 0..3 {
            cities.add(ch, "Zurich", &zh);
        }
        // A merge gives the same counts as adding.
        let mut more = CityNames::default();
        more.add(ch, "Zürich", &zh);
        let cities = cities.merge(more);

        let berlin = cities.unit(2).expect("Berlin");
        assert_eq!((berlin.inside, berlin.named), (42, 40));
        assert_eq!(berlin.spelling(), Some("Berlin"));
        let district = cities.unit(3).expect("Charlottenburg");
        assert_eq!((district.inside, district.named), (21, 1));
        assert!(district.is_rare());
        assert!(cities.unit(1).expect("Deutschland").is_rare());
        assert_eq!(cities.countries[&de].values, 43);
        assert_eq!(cities.countries[&de].no_match, 1);
        assert_eq!(cities.countries[&de].no_units, 1);
        assert_eq!(cities.countries[&ch].kinds["admin_level=8"], 12);

        let no_places = |_: &str| Vec::new();
        let norm = |v: &str, units: &[AdminUnit]| cities.normalize(v, units, no_places);
        let some = |s: &str, how: How| (Some(s.to_string()), how);
        assert_eq!(norm("Berlin", &charlottenburg), some("Berlin", How::Same));
        assert_eq!(
            norm("BERLIN", &charlottenburg),
            some("Berlin", How::Respelled)
        );
        // OSM says Berlin, not the district.
        assert_eq!(
            norm("Charlottenburg", &charlottenburg),
            some("Berlin", How::LargerUnit)
        );
        // A country is rare too, but nothing is larger.
        assert_eq!(norm("Germany", &charlottenburg), (None, How::RareUnit));
        assert_eq!(norm("Atlantis", &elsewhere), (None, How::Unknown));
        assert_eq!(norm("Berlin", &[]), (None, How::NoUnits));
        // OSM uses both spellings often enough.
        assert_eq!(norm("Zurich", &zh), some("Zurich", How::Same));
        assert_eq!(norm("ZÜRICH", &zh), some("Zürich", How::Respelled));
        assert_eq!(norm("Zuerich", &zh), some("Zürich", How::Respelled));
        // OSM's features in Oerlikon say Zürich.
        assert_eq!(norm("Oerlikon", &zh), some("Zürich", How::LargerUnit));
        // The most local of the larger units that OSM uses, even if a
        // larger one has a higher share.
        let canton = table.units_at(47.25, 8.35, stats);
        assert_eq!(names(&canton), vec!["Zürich"]);
        let mut two = CityNames::default();
        for _ in 0..10 {
            two.add(ch, "Zürich", &zh);
        }
        for _ in 0..9 {
            two.add(ch, "Atlantis", &zh);
        }
        for _ in 0..40 {
            two.add(ch, "ZH", &canton);
        }
        assert!(two.unit(4).and_then(CityUnit::share) > two.unit(5).and_then(CityUnit::share));
        assert_eq!(
            two.normalize("Oerlikon", &zh, no_places),
            some("Zürich", How::LargerUnit)
        );
        // Nothing learned: the unit's own name, or the one its match
        // key gives.
        let fresh = CityNames::default();
        assert_eq!(
            fresh.normalize("OERLIKON", &zh, no_places),
            some("Oerlikon", How::Respelled)
        );
        assert_eq!(
            fresh.normalize("Zuerich", &zh, no_places),
            some("Zürich", How::Respelled)
        );
        assert_eq!(
            fresh.normalize("Zürich-Oerlikon", &zh, no_places),
            (None, How::Unknown)
        );
        // A place node, if just one name fits, for case and accents.
        let nodes = |_: &str| vec!["Westend", "Haute Nendaz"];
        assert_eq!(
            cities.normalize("WESTEND", &charlottenburg, nodes),
            some("Westend", How::PlaceNode)
        );
        assert_eq!(
            cities.normalize("Westend", &charlottenburg, nodes),
            some("Westend", How::Same)
        );
        assert_eq!(
            cities.normalize("Haute-Nendaz", &charlottenburg, nodes),
            some("Haute-Nendaz", How::Same)
        );
        Ok(())
    }
}
