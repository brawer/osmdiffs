//! The spatial context of a feature's address, for `address.context` in
//! `conflated.parquet`: what a formatter needs to write the address
//! besides the feature's own `addr:*` tags. For now, that is the
//! country and the state, each with its code and Wikidata item, and for
//! the state how OSM tags it; more is to come.
//!
//! It is looked up at the centroid of the matched OSM feature, or else
//! at the location of the AllThePlaces feature, which is usually less
//! accurate.
//!
//! The country's code comes from the country borders that the pipeline
//! has built in; its Wikidata item from the country's unit in the
//! admin-unit table, the `admin_level=2` unit with that ISO 3166-1 code.
//! The state is the unit around the point, with an ISO 3166-2 code of
//! that country, at the lowest `admin_level` that has one: the canton
//! in Switzerland (`CH-ZH`), the state in the United States (`US-CA`),
//! the region in France (`FR-ARA`), not the département (`FR-01`).
//! Where the [state_table] knows which units addresses name, it is one
//! of those instead: in the Philippines the province (`PH-CAV`), not the
//! region (`PH-40`). Such a unit counts even without a code of its
//! country, such as Puerto Rico, a state of its own in OSM's addresses.
//!
//! The admin units' polygons are grown by up to 200 m, so near a border
//! two units may be found. There, OSM asks mappers to set `addr:country`
//! and `addr:state` or `addr:province`, so these [Hints] pick one: the
//! OSM feature's, or else the AllThePlaces feature's. Without a hint
//! that picks one, the state, or the country's Wikidata item, is left
//! out rather than guessed.

use super::state_table::{self, OsmTag};
use crate::matchers::street::match_key;
use crate::tables::AdminUnit;
use crate::utils::countries::country;

/// What a feature's own tags say about its country and state, for
/// picking among the units near a border; see the module documentation.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Hints<'a> {
    /// `addr:country`, such as `CH`.
    pub(super) country: Option<&'a str>,
    /// `addr:state`, or else `addr:province`: a code such as `ZH` or
    /// `CH-ZH`, or a name such as `Zürich`.
    pub(super) state: Option<&'a str>,
}

impl<'a> Hints<'a> {
    /// The hints in `tags`.
    pub(super) fn from_tags(tags: &[(&'a str, &'a str)]) -> Hints<'a> {
        let tag = |key: &str| {
            tags.iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.trim())
                .filter(|v| !v.is_empty())
        };
        Hints {
            country: tag("addr:country"),
            state: tag("addr:state").or_else(|| tag("addr:province")),
        }
    }

    /// These hints, each one filled in from `other` if missing.
    pub(super) fn or(self, other: Hints<'a>) -> Hints<'a> {
        Hints {
            country: self.country.or(other.country),
            state: self.state.or(other.state),
        }
    }
}

/// The `address.context` of a row.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, deepsize::DeepSizeOf, serde::Deserialize, serde::Serialize,
)]
pub(super) struct AddressContext {
    /// The country, by its ISO 3166-1 alpha-2 code, such as `CH`.
    pub(super) country: Option<Region>,
    /// The state, by its ISO 3166-2 code, such as `CH-ZH`.
    pub(super) state: Option<State>,
}

/// A country in an [AddressContext].
#[derive(
    Clone, Debug, Default, PartialEq, Eq, deepsize::DeepSizeOf, serde::Deserialize, serde::Serialize,
)]
pub(super) struct Region {
    /// Its ISO 3166-1 alpha-2 code.
    pub(super) code: String,
    /// The number of its Wikidata item, such as 39 for `Q39`.
    pub(super) wikidata_id: Option<u64>,
    /// Whether the point lies within about 200 m of its border, where
    /// another country was found too; see [near_border].
    pub(super) near_border: bool,
}

/// A state in an [AddressContext].
#[derive(
    Clone, Debug, Default, PartialEq, Eq, deepsize::DeepSizeOf, serde::Deserialize, serde::Serialize,
)]
pub(super) struct State {
    /// Its ISO 3166-2 code, if its boundary in OSM has one.
    pub(super) code: Option<String>,
    /// The number of its Wikidata item, such as 11943 for `Q11943`.
    pub(super) wikidata_id: Option<u64>,
    /// Whether the point lies within about 200 m of its border, where
    /// another state was found too; see [near_border].
    pub(super) near_border: bool,
    /// The tag that names it in OSM, if the [state_table] says.
    pub(super) osm_tag: Option<OsmTag>,
}

impl AddressContext {
    /// The context of a feature at `lat`, `lng`, where the admin-unit
    /// table found `units`, or `None` if nothing is known there, such
    /// as out at sea.
    pub(super) fn at(
        lat: f64,
        lng: f64,
        units: &[AdminUnit],
        hints: Hints,
    ) -> Option<AddressContext> {
        let code = country(lng, lat);
        AddressContext::new(code.as_ref().map(|c| c.code()), units, hints)
    }

    /// The context in the country with the ISO 3166-1 code `code`, if
    /// known, where the admin-unit table found `units`. A hinted
    /// country wins if one of `units` is that country, as near a
    /// border, where the built-in borders are coarse.
    fn new(code: Option<&str>, units: &[AdminUnit], hints: Hints) -> Option<AddressContext> {
        let hinted = hints.country.filter(|hint| {
            units
                .iter()
                .any(|u| u.admin_level() == Some(2) && u.iso3166_1() == Some(*hint))
        });
        let code = hinted.or(code)?;
        let country_near_border = near_border(units, 2);
        let country = Region {
            code: code.to_string(),
            wikidata_id: country_wikidata_id(code, units),
            near_border: country_near_border,
        };
        let mut state = state(code, units, hints.state);
        if let Some(state) = &mut state {
            state.near_border |= country_near_border;
        }
        Some(AddressContext {
            country: Some(country),
            state,
        })
    }
}

/// The Wikidata item of the country `code`: that of its unit among
/// `units`, the `admin_level=2` unit with that ISO 3166-1 code, or the
/// only `admin_level=2` unit if none has a code. `None` if this gives
/// no item, or several.
fn country_wikidata_id(code: &str, units: &[AdminUnit]) -> Option<u64> {
    let countries: Vec<&AdminUnit> = units
        .iter()
        .filter(|u| u.admin_level() == Some(2))
        .collect();
    let coded: Vec<&AdminUnit> = countries
        .iter()
        .copied()
        .filter(|u| u.iso3166_1() == Some(code))
        .collect();
    let candidates = match (coded.as_slice(), countries.as_slice()) {
        ([], [only]) if only.iso3166_1().is_none() => vec![*only],
        _ => coded,
    };
    unique(candidates.iter().filter_map(|u| u.wikidata_id()))
}

/// The state among `units` in the country `code`, if need be the one
/// that `hint` names; see the module documentation.
fn state(code: &str, units: &[AdminUnit], hint: Option<&str>) -> Option<State> {
    let country: Option<[u8; 2]> = code.as_bytes().try_into().ok();
    let mut found = states(code, country.and_then(state_table::kind), units);
    // Two units with the same code are the same state.
    let id = |u: &&AdminUnit| {
        (
            u.iso3166_2().map(str::to_string),
            u.iso3166_2().is_none().then(|| u.feature_id()),
        )
    };
    if unique(found.iter().map(id)).is_none()
        && let Some(hint) = hint
    {
        found.retain(|unit| names(hint, unit));
    }
    let (iso, _) = unique(found.iter().map(id))?;
    Some(State {
        code: iso,
        wikidata_id: unique(found.iter().filter_map(|u| u.wikidata_id())),
        near_border: near_border(units, found.first()?.admin_level()?),
        osm_tag: unique(
            found
                .iter()
                .filter_map(|u| state_table::osm_tag(country?, u)),
        ),
    })
}

/// The units among `units` that may be the state in the country `code`:
/// those of `kind`, the kind that its addresses name, if known. If there
/// are none, those with an ISO 3166-2 code of the country, at the lowest
/// `admin_level` that has one.
fn states<'a, 't>(
    code: &str,
    kind: Option<&str>,
    units: &'a [AdminUnit<'t>],
) -> Vec<&'a AdminUnit<'t>> {
    let has_code = |u: &AdminUnit| {
        u.iso3166_2()
            .and_then(|iso| iso.split_once('-'))
            .is_some_and(|(country, _)| country == code)
    };
    // Puerto Rico is `US-PR`, in the United States.
    let is_country = |u: &AdminUnit| {
        u.iso3166_2()
            .and_then(|iso| iso.split_once('-'))
            .is_some_and(|(_, subdivision)| subdivision == code)
    };
    if let Some(kind) = kind {
        let of_kind = |wanted: &dyn Fn(&AdminUnit) -> bool| -> Vec<&'a AdminUnit<'t>> {
            units
                .iter()
                .filter(|u| u.kind() == kind && wanted(u))
                .collect()
        };
        for wanted in [
            &has_code as &dyn Fn(&AdminUnit) -> bool,
            &is_country,
            &|u: &AdminUnit| u.iso3166_2().is_none(),
        ] {
            let found = of_kind(wanted);
            if !found.is_empty() {
                return found;
            }
        }
    }
    let coded = || {
        units
            .iter()
            .filter_map(|u| Some((u.admin_level().filter(|l| *l > 2)?, u)))
            .filter(|(_, u)| has_code(u))
    };
    let level = coded().map(|(level, _)| level).min();
    coded()
        .filter(|(l, _)| Some(*l) == level)
        .map(|(_, u)| u)
        .collect()
}

/// Whether `units` has several units at `admin_level` that might be the
/// country (at level 2) or state around the point. A unit's polygon is
/// grown by up to 200 m, so two of them are found within about 200 m of
/// their common border, but not further away. A state needs an
/// ISO 3166-2 code to count, of any country, since the border of a
/// state with one of another country is a state border too; so is the
/// country's border, which [AddressContext::new] adds.
fn near_border(units: &[AdminUnit], admin_level: u8) -> bool {
    let mut ids = units
        .iter()
        .filter(|u| u.admin_level() == Some(admin_level))
        .filter(|u| admin_level == 2 || u.iso3166_2().is_some())
        .map(|u| u.feature_id());
    let Some(first) = ids.next() else {
        return false;
    };
    ids.any(|id| id != first)
}

/// Whether `hint`, a value of `addr:state` or `addr:province`, names the
/// state `unit`: as its ISO 3166-2 code (`CH-ZH`), the part after the
/// country (`ZH`), or one of the unit's names.
fn names(hint: &str, unit: &AdminUnit) -> bool {
    unit.iso3166_2().is_some_and(|iso| {
        let subdivision = iso.split_once('-').map_or(iso, |(_, s)| s);
        hint.eq_ignore_ascii_case(iso) || hint.eq_ignore_ascii_case(subdivision)
    }) || unit.match_key(&match_key(hint)).is_some()
}

/// The one value of `values`, or `None` if there are none or several
/// different ones.
fn unique<T: PartialEq>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let first = values.next()?;
    values.all(|v| v == first).then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::{AdminLookupStats, AdminTable, AdminTableWriter, NameKind, NewAdminUnit};
    use geo::{LineString, MultiPolygon, Polygon};
    use s2::cellid::CellID;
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

    /// Switzerland, and Liechtenstein, which overlaps it; the cantons
    /// of Zürich and Aargau, which overlap at their border; and the
    /// city of Zürich, which has a code too. The cantons are at
    /// `admin_level=4`, so that's the state.
    fn table(dir: &TempDir) -> anyhow::Result<AdminTable<'static>> {
        let path = dir.path().join("admin.table");
        let mut writer = AdminTableWriter::create(&path, 1)?;
        let covering: Vec<(CellID, bool)> = (0..6)
            .map(|face| (CellID::from_face(face), false))
            .collect();
        let mut add = |id: u64,
                       name: &str,
                       kind: &str,
                       wikidata: u64,
                       iso: (Option<&str>, Option<&str>),
                       geometry: MultiPolygon| {
            writer.add(&NewAdminUnit {
                feature_id: id,
                kind,
                name,
                reference: None,
                localized: &[],
                keys: &[(&match_key(name), NameKind::Current, name)],
                wikidata_id: Some(wikidata),
                iso3166_1: iso.0,
                iso3166_2: iso.1,
                geometry: &geometry,
                covering: &covering,
            })
        };
        add(
            1,
            "Schweiz",
            "admin_level=2",
            39,
            (Some("CH"), None),
            square(8.0, 47.0, 1.0),
        )?;
        add(
            2,
            "Zürich",
            "admin_level=4",
            11943,
            (None, Some("CH-ZH")),
            square(8.3, 47.2, 0.5),
        )?;
        add(
            3,
            "Aargau",
            "admin_level=4",
            11972,
            (None, Some("CH-AG")),
            square(8.0, 47.2, 0.31),
        )?;
        add(
            4,
            "Zürich",
            "admin_level=8",
            72,
            (None, Some("CH-ZHX")),
            square(8.45, 47.32, 0.15),
        )?;
        add(
            5,
            "Liechtenstein",
            "admin_level=2",
            347,
            (Some("LI"), None),
            square(7.9, 47.0, 0.15),
        )?;
        writer.finish()
    }

    #[test]
    fn test_context() -> anyhow::Result<()> {
        let dir = TempDir::new()?;
        let table = table(&dir)?;
        let context = |lat, lng| {
            let units = table.units_at(lat, lng, &mut AdminLookupStats::default());
            AddressContext::new(Some("CH"), &units, Hints::default()).expect("context")
        };
        let ch = Some(Region {
            code: "CH".into(),
            wikidata_id: Some(39),
            near_border: false,
        });
        // In the city of Zürich: the canton, not the city.
        assert_eq!(
            context(47.37, 8.54),
            AddressContext {
                country: ch.clone(),
                state: Some(State {
                    code: Some("CH-ZH".into()),
                    wikidata_id: Some(11943),
                    near_border: false,
                    osm_tag: None,
                }),
            }
        );
        // Where two cantons overlap, no state.
        assert_eq!(
            context(47.3, 8.305),
            AddressContext {
                country: ch.clone(),
                state: None,
            }
        );
        // ... unless the feature's tags say which.
        let hinted = |state: &'static str| {
            let units = table.units_at(47.3, 8.305, &mut AdminLookupStats::default());
            let hints = Hints {
                country: None,
                state: Some(state),
            };
            let context = AddressContext::new(Some("CH"), &units, hints);
            context.and_then(|c| c.state)
        };
        let code = |state| hinted(state).and_then(|s| s.code);
        assert_eq!(code("AG").as_deref(), Some("CH-AG"));
        assert_eq!(code("ch-zh").as_deref(), Some("CH-ZH"));
        assert_eq!(code("ZÜRICH").as_deref(), Some("CH-ZH"));
        assert_eq!(code("Bern"), None);
        // That's near the cantons' border, but not the country's.
        assert!(hinted("AG").expect("state").near_border);
        let country = context(47.3, 8.305).country.expect("country");
        assert!(!country.near_border);
        // Where two countries overlap, the hinted one, if it is there.
        let units = table.units_at(47.1, 8.02, &mut AdminLookupStats::default());
        let tags = [("addr:country", "LI")];
        let li = AddressContext::new(Some("CH"), &units, Hints::from_tags(&tags));
        let li = li.and_then(|c| c.country).expect("country");
        assert_eq!((li.code.as_str(), li.wikidata_id), ("LI", Some(347)));
        assert!(li.near_border);
        let tags = [("addr:country", "AT")];
        let ch = AddressContext::new(Some("CH"), &units, Hints::from_tags(&tags));
        let ch = ch.and_then(|c| c.country).expect("country");
        assert_eq!((ch.code.as_str(), ch.wikidata_id), ("CH", Some(39)));
        // A code of another country is no state here.
        let units = table.units_at(47.37, 8.54, &mut AdminLookupStats::default());
        let li = AddressContext::new(Some("LI"), &units, Hints::default()).expect("context");
        assert_eq!(li.state, None);
        assert_eq!(li.country.and_then(|c| c.wikidata_id), None);
        // Without units, just the code.
        assert_eq!(
            AddressContext::new(Some("CH"), &[], Hints::default()),
            Some(AddressContext {
                country: Some(Region {
                    code: "CH".into(),
                    wikidata_id: None,
                    near_border: false,
                }),
                state: None,
            })
        );
        Ok(())
    }

    /// Where the state table has the country, the state is the unit that
    /// its addresses name, with the tag.
    #[test]
    fn test_osm_tag() -> anyhow::Result<()> {
        type Unit = (
            &'static str,
            &'static str,
            Option<&'static str>,
            Option<&'static str>,
        );
        let state = |country: &str, units: &[Unit]| -> anyhow::Result<Option<State>> {
            let dir = TempDir::new()?;
            let mut writer = AdminTableWriter::create(&dir.path().join("admin.table"), 1)?;
            for (i, (kind, name, reference, iso)) in units.iter().enumerate() {
                writer.add(&NewAdminUnit {
                    feature_id: i as u64 + 1,
                    kind,
                    name,
                    reference: *reference,
                    localized: &[],
                    keys: &[(&match_key(name), NameKind::Current, name)],
                    wikidata_id: Some(i as u64 + 1),
                    iso3166_1: None,
                    iso3166_2: *iso,
                    geometry: &square(0.0, 0.0, 1.0),
                    covering: &[(CellID::from_face(0), false)],
                })?;
            }
            let table = writer.finish()?;
            let units = table.units_at(0.5, 0.5, &mut AdminLookupStats::default());
            Ok(AddressContext::new(Some(country), &units, Hints::default()).and_then(|c| c.state))
        };
        let expect = |code: Option<&str>, wikidata_id, key: &str, value: &str| {
            Some(State {
                code: code.map(str::to_string),
                wikidata_id: Some(wikidata_id),
                near_border: false,
                osm_tag: Some(OsmTag {
                    key: key.to_string(),
                    value: value.to_string(),
                    expected: true,
                }),
            })
        };
        assert_eq!(
            state("JP", &[("admin_level=4", "東京都", None, Some("JP-13"))])?,
            expect(Some("JP-13"), 1, "addr:province", "東京都")
        );
        // The province, not the region, although both have a code.
        let region = ("admin_level=3", "Calabarzon", None, Some("PH-40"));
        assert_eq!(
            state(
                "PH",
                &[region, ("admin_level=4", "Cavite", None, Some("PH-CAV"))]
            )?,
            expect(Some("PH-CAV"), 2, "addr:province", "Cavite")
        );
        // Without a province, the region, but no tag.
        let only_region = state("PH", &[region])?.expect("state");
        assert_eq!(only_region.code.as_deref(), Some("PH-40"));
        assert_eq!(only_region.osm_tag, None);
        // Coded as a part of another country, or not at all.
        assert_eq!(
            state(
                "PR",
                &[("admin_level=4", "Puerto Rico", Some("PR"), Some("US-PR"))]
            )?,
            expect(Some("US-PR"), 1, "addr:state", "PR")
        );
        assert_eq!(
            state("KR", &[("admin_level=4", "광주광역시", None, None)])?,
            expect(None, 1, "addr:province", "광주광역시")
        );
        // A state across the border, and one where the table has nothing.
        assert_eq!(
            state(
                "US",
                &[("admin_level=4", "Ontario", Some("ON"), Some("CA-ON"))]
            )?,
            None
        );
        assert_eq!(
            state("FR", &[("admin_level=4", "Bretagne", None, None)])?,
            None
        );
        Ok(())
    }

    #[test]
    fn test_at() {
        let code = |lat, lng| {
            AddressContext::at(lat, lng, &[], Hints::default())
                .and_then(|c| c.country)
                .map(|c| c.code)
        };
        assert_eq!(code(47.37, 8.54).as_deref(), Some("CH"));
        assert_eq!(code(35.68, 139.69).as_deref(), Some("JP"));
        assert_eq!(AddressContext::at(40.0, -30.0, &[], Hints::default()), None); // Atlantic
    }
}
