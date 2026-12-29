//! The spatial context of a feature's address, for `address.context` in
//! `conflated.parquet`: what a formatter needs to write the address
//! besides the feature's own `addr:*` tags. For now, that is the
//! country and the state, each with its code and Wikidata item, and for
//! the state its names and how OSM tags it; and the city, with its Wikidata item, its
//! names and how OSM spells it in `addr:city`; the neighbourhood, where
//! addresses name one; and the postcode.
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
//!
//! The city is the unit that OSM's own features name in `addr:city`, as
//! [CityNames] learned it: of the units around the point whose share is
//! high enough ([CityUnit::is_city]), the most local boundary, or else
//! place area. So it is Berlin in Charlottenburg, a state that OSM's
//! addresses use as their city, and the city of Zürich rather than its
//! canton. A unit with too few OSM features that have `addr:city` to
//! tell, such as a small village, counts if it is of the kind that
//! the country's `addr:city` usually names ([CityNames::city_kind]),
//! such as `admin_level=8` in Switzerland. If several units are found, such as two cities near their
//! common border, the feature's `addr:city` picks one, OSM's or else
//! ATP's; without it, the most local one if there is just one at that
//! level, else none. Unlike the country and state, the city has no
//! `near_border`.
//!
//! The neighbourhood is found the same way, from what [Neighbourhoods]
//! learned about the values of its key in the country, among the
//! units within the city, and only in the countries whose addresses
//! name one, such as Turkey.
//!
//! The postcode is the one that OSM's features around the point have
//! in `addr:postcode`, as [Postcodes] learned it, in the countries
//! where neighbouring features agree on it. Where they don't agree,
//! the feature's own `addr:postcode` picks one of theirs. Whether OSM's
//! addresses in the country usually have `addr:postcode` is learned
//! too, so the app can offer the tag where no postcode was found.

use super::city_names::{self, CityNames, CityUnit, named_unit};
use super::neighbourhoods::{self, Neighbourhoods};
use super::postcodes::{Postcode, Postcodes};
use super::state_table::{self, OsmTag};
use crate::matchers::street::match_key;
use crate::pipeline::osm::{decode_feature_id, osm_type_str};
use crate::tables::AdminUnit;
use crate::utils::countries::country;
use local_official_languages::{IsoCode, Place};
use std::cmp::Reverse;

/// What a feature's own tags say about its country and state, for
/// picking among the units near a border; see the module documentation.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Hints<'a> {
    /// `addr:country`, such as `CH`.
    pub(super) country: Option<&'a str>,
    /// `addr:state`, or else `addr:province`: a code such as `ZH` or
    /// `CH-ZH`, or a name such as `Zürich`.
    pub(super) state: Option<&'a str>,
    /// `addr:city`, such as `Zürich`.
    pub(super) city: Option<&'a str>,
    /// The value of each of [neighbourhoods::KEYS], such as
    /// `addr:neighbourhood=Kızılay Mahallesi`.
    pub(super) neighbourhoods: [Option<&'a str>; neighbourhoods::KEYS.len()],
    /// `addr:postcode`, such as `8001`.
    pub(super) postcode: Option<&'a str>,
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
            city: tag("addr:city"),
            neighbourhoods: neighbourhoods::KEYS.map(tag),
            postcode: tag("addr:postcode"),
        }
    }

    /// These hints, each one filled in from `other` if missing.
    pub(super) fn or(self, other: Hints<'a>) -> Hints<'a> {
        Hints {
            country: self.country.or(other.country),
            state: self.state.or(other.state),
            city: self.city.or(other.city),
            neighbourhoods: std::array::from_fn(|i| {
                self.neighbourhoods[i].or(other.neighbourhoods[i])
            }),
            postcode: self.postcode.or(other.postcode),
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
    /// The city, which OSM's addresses name in `addr:city`.
    pub(super) city: Option<Locality>,
    /// The neighbourhood, in countries whose addresses name one.
    pub(super) neighbourhood: Option<Locality>,
    /// The postcode, as OSM writes it, such as `8001` or `1234 AB`, if
    /// found, and whether OSM expects `addr:postcode` there.
    pub(super) postcode: Option<Postcode>,
    /// The official languages at the location, as BCP 47 tags, the
    /// most widely used first, such as `["de-CH", "fr-CH"]` in
    /// Biel/Bienne; see [official_languages].
    pub(super) official_languages: Vec<String>,
    /// Where OpenStreetMap records claims by several countries, as in
    /// Crimea, the context under each claim, by country code; then
    /// `country` and `state` are `None` and `official_languages` is
    /// empty. See [AddressContext::with_claims].
    pub(super) claims: Vec<Claim>,
}

/// The code of the warning on a row in a disputed area, with the
/// claiming countries' ISO 3166-1 codes as params; see
/// [AddressContext::with_claims].
pub(super) const DISPUTED_AREA: &str = "disputed_area";

/// The context of a location under one country's claim, in an
/// [AddressContext] where OpenStreetMap records several.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, deepsize::DeepSizeOf, serde::Deserialize, serde::Serialize,
)]
pub(super) struct Claim {
    /// The claiming country.
    pub(super) country: Region,
    /// The state, as for an [AddressContext], among the boundaries of
    /// this claim.
    pub(super) state: Option<State>,
    /// The official languages under this claim; see
    /// [official_languages].
    pub(super) official_languages: Vec<String>,
    /// The OpenStreetMap boundaries whose `claimed_by` names the
    /// country, such as `relation/3788485`.
    pub(super) boundaries: Vec<String>,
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
    /// Its names by language, as for a [Locality], but only in its
    /// official languages ([in_languages]); in Japan also their
    /// readings, such as `("ja-Hira", "しずおかけん")`.
    pub(super) names: Vec<(String, String)>,
    /// The tag that names it in OSM, if the [state_table] says.
    pub(super) osm_tag: Option<OsmTag>,
}

/// A city or neighbourhood in an [AddressContext].
#[derive(
    Clone, Debug, Default, PartialEq, Eq, deepsize::DeepSizeOf, serde::Deserialize, serde::Serialize,
)]
pub(super) struct Locality {
    /// The number of its Wikidata item, such as 72 for `Q72`.
    pub(super) wikidata_id: Option<u64>,
    /// Its names by BCP 47 language tag, sorted by tag: from OSM's
    /// `name:<lang>` tags, such as `("fr", "Bienne")`, or if it has
    /// none, its `name` as `und`, the tag for an undetermined language.
    pub(super) names: Vec<(String, String)>,
    /// How OSM's features spell it in `addr:city`, such as
    /// `Biel/Bienne`, or in the key for a neighbourhood, if a spelling
    /// was learned.
    pub(super) osm_tag: Option<LocalityTag>,
}

/// How OSM tags a [Locality].
#[derive(
    Clone, Debug, Default, PartialEq, Eq, deepsize::DeepSizeOf, serde::Deserialize, serde::Serialize,
)]
pub(super) struct LocalityTag {
    /// `addr:city`, or for a neighbourhood the key of its country, such
    /// as `addr:neighbourhood` or `addr:suburb`.
    pub(super) key: String,
    /// Such as `Biel/Bienne`.
    pub(super) value: String,
}

impl AddressContext {
    /// The context of a feature at `lat`, `lng`, where the admin-unit
    /// table found `units`, or `None` if nothing is known there, such
    /// as out at sea. Without what was `learned`, there is no city,
    /// neighbourhood nor postcode.
    pub(super) fn at(
        lat: f64,
        lng: f64,
        units: &[AdminUnit],
        learned: Learned,
        hints: Hints,
    ) -> Option<AddressContext> {
        let code = country(lng, lat);
        let mut context =
            AddressContext::new(code.as_ref().map(|c| c.code()), units, learned, hints)?;
        if let (Some(postcodes), Some(country)) = (learned.postcodes, &context.country) {
            context.postcode = postcodes.at(lat, lng, &country.code, hints.postcode);
        }
        Some(context.with_claims(units, learned, hints))
    }

    /// This context, or where the boundaries among `units` are claimed
    /// by several countries (`claimed_by`), the context under each
    /// claim: OpenStreetMap records the claims of both sides in
    /// disputed areas such as Crimea, and so do we, without picking
    /// one. `country`, `state` and `official_languages` then move into
    /// [Claim]s, ordered by country code; the city, neighbourhood and
    /// postcode stay. A claim sees the boundaries that no other
    /// country claims, without the other claimants' countries.
    fn with_claims(mut self, units: &[AdminUnit], learned: Learned, hints: Hints) -> Self {
        let mut claimants: Vec<&str> = units.iter().flat_map(|u| u.claimed_by()).collect();
        claimants.sort_unstable();
        claimants.dedup();
        if claimants.len() < 2 {
            return self;
        }
        self.claims = claimants
            .iter()
            .filter_map(|&claimant| {
                let other = |c: &str| c != claimant && claimants.contains(&c);
                let units: Vec<AdminUnit> = units
                    .iter()
                    .filter(|u| {
                        u.claimed_by().next().is_none() || u.claimed_by().any(|c| c == claimant)
                    })
                    .filter(|u| !u.iso3166_1().is_some_and(other))
                    .copied()
                    .collect();
                let hints = Hints {
                    country: None,
                    ..hints
                };
                let context = AddressContext::new(Some(claimant), &units, learned, hints)?;
                let state = context.state.or_else(|| claimed_state(claimant, &units));
                let boundaries = units
                    .iter()
                    .filter(|u| u.claimed_by().any(|c| c == claimant))
                    .filter_map(|u| decode_feature_id(u.feature_id()))
                    .map(|(t, id)| format!("{}/{id}", osm_type_str(t)))
                    .collect();
                Some(Claim {
                    country: context.country?,
                    state,
                    official_languages: context.official_languages,
                    boundaries,
                })
            })
            .collect();
        self.country = None;
        self.state = None;
        self.official_languages = Vec::new();
        self
    }

    /// The context in the country with the ISO 3166-1 code `code`, if
    /// known, where the admin-unit table found `units`. A hinted
    /// country wins if one of `units` is that country, as near a
    /// border, where the built-in borders are coarse.
    fn new(
        code: Option<&str>,
        units: &[AdminUnit],
        learned: Learned,
        hints: Hints,
    ) -> Option<AddressContext> {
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
        let city = learned
            .cities
            .and_then(|cities| locality(code, units, cities, "addr:city", hints.city, None));
        let neighbourhood = learned
            .neighbourhoods
            .zip(code.as_bytes().try_into().ok())
            .and_then(|(learned, country)| learned.key(country))
            .and_then(|(key, names)| {
                let hint = hints.neighbourhoods[key];
                let city = city.as_ref().map(|(_, unit)| unit);
                locality(code, units, names, neighbourhoods::KEYS[key], hint, city)
            })
            .map(|(neighbourhood, _)| neighbourhood);
        let mut state = state(code, units, hints.state);
        if let Some(state) = &mut state {
            state.near_border |= country_near_border;
        }
        let official_languages = official_languages(
            code,
            units,
            city.as_ref().map(|(_, unit)| unit),
            state.as_ref(),
        );
        Some(AddressContext {
            country: Some(country),
            state,
            city: city.map(|(city, _)| city),
            neighbourhood,
            postcode: None,
            official_languages,
            claims: Vec::new(),
        })
    }
}

/// What was learned from OSM's features, for [AddressContext::at].
#[derive(Clone, Copy, Default)]
pub(super) struct Learned<'l> {
    pub(super) cities: Option<&'l CityNames>,
    pub(super) neighbourhoods: Option<&'l Neighbourhoods>,
    pub(super) postcodes: Option<&'l Postcodes>,
}

/// The city or neighbourhood among `units` in the country `code`, by
/// what `cities` learned about the values of `key`, if need be the one
/// that `hint`, a value of `key`, names; see the module documentation.
/// A neighbourhood must lie within `city`, the city's unit: be more
/// local than it.
fn locality<'t>(
    code: &str,
    units: &[AdminUnit<'t>],
    cities: &CityNames,
    key: &str,
    hint: Option<&str>,
    city: Option<&AdminUnit>,
) -> Option<(Locality, AdminUnit<'t>)> {
    let country: Option<[u8; 2]> = code.as_bytes().try_into().ok();
    let kind = country.and_then(|c| cities.city_kind(c));
    let learned = |u: &AdminUnit| cities.unit(u.feature_id());
    let is_city = |u: &AdminUnit| match learned(u) {
        Some(c) if c.share().is_some() => c.is_city(),
        // Too few features to tell.
        _ => Some(u.kind()) == kind,
    };
    // Boundaries before place areas, then the most local boundary.
    let rank = |u: &AdminUnit| {
        let level = city_names::admin_level(u.kind());
        (level.is_none(), Reverse(level.unwrap_or(0)))
    };
    // A place area counts as within any other unit, a boundary only
    // within a boundary at a lower level.
    let within = |u: &AdminUnit| {
        city.is_none_or(|c| {
            let level = |u: &AdminUnit| city_names::admin_level(u.kind());
            u.feature_id() != c.feature_id()
                && match (level(u), level(c)) {
                    (None, _) => true,
                    (Some(l), Some(city_level)) => l > city_level,
                    (Some(_), None) => false,
                }
        })
    };
    let found: Vec<AdminUnit> = units
        .iter()
        .copied()
        .filter(|u| is_city(u) && within(u))
        .collect();
    let hinted = match found.as_slice() {
        [_, _, ..] => hint.and_then(|hint| named_unit(hint, &found)),
        _ => None,
    };
    let unit = match hinted {
        Some((i, _)) => found[i],
        None => {
            let best = found.iter().map(rank).min()?;
            let mut most_local = found.iter().filter(|u| rank(u) == best);
            let first = *most_local.next()?;
            if most_local.any(|u| u.feature_id() != first.feature_id()) {
                return None;
            }
            first
        }
    };
    let locality = Locality {
        wikidata_id: unit.wikidata_id(),
        names: localized_names(&unit, |_| true),
        osm_tag: learned(&unit)
            .and_then(CityUnit::spelling)
            .map(|spelling| LocalityTag {
                key: key.to_string(),
                value: spelling.to_string(),
            }),
    };
    Some((locality, unit))
}

/// The names of `unit` by BCP 47 language tag, sorted by tag: from its
/// `name:<lang>` tags whose language tag passes `keep`, or if none
/// does, its `name` as `und`.
fn localized_names(unit: &AdminUnit, keep: impl Fn(&str) -> bool) -> Vec<(String, String)> {
    let mut names: Vec<(String, String)> = unit
        .localized_names()
        .filter(|(lang, _)| keep(lang))
        .map(|(lang, name)| (lang.to_string(), name.to_string()))
        .collect();
    names.sort();
    names.dedup_by(|a, b| a.0 == b.0);
    if names.is_empty() && !unit.name().is_empty() {
        names.push(("und".to_string(), unit.name().to_string()));
    }
    names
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
    let first = found.first()?;
    let wikidata_id = unique(found.iter().filter_map(|u| u.wikidata_id()));
    let languages = state_languages(code, iso.as_deref(), wikidata_id);
    Some(State {
        code: iso,
        wikidata_id,
        near_border: near_border(units, first.admin_level()?),
        names: localized_names(first, |lang| in_languages(lang, languages)),
        osm_tag: unique(
            found
                .iter()
                .filter_map(|u| state_table::osm_tag(country?, u)),
        ),
    })
}

/// The state under the claim of the country `code` where [state] finds
/// none, as where the claimed boundaries have no ISO 3166-2 code: the
/// boundary among `units` that the country claims (`claimed_by`) at
/// the lowest `admin_level` above 2, such as the Republic of Crimea
/// that Russia claims. `None` if there is none, or several different
/// ones at that level.
fn claimed_state(code: &str, units: &[AdminUnit]) -> Option<State> {
    let claimed = || {
        units.iter().filter_map(|u| {
            let level = u.admin_level().filter(|l| *l > 2)?;
            u.claimed_by().any(|c| c == code).then_some((level, u))
        })
    };
    let level = claimed().map(|(level, _)| level).min()?;
    let found: Vec<&AdminUnit> = claimed()
        .filter(|(l, _)| *l == level)
        .map(|(_, u)| u)
        .collect();
    let first = *found.first()?;
    unique(found.iter().map(|u| u.feature_id()))?;
    let languages = state_languages(code, None, first.wikidata_id());
    Some(State {
        code: None,
        wikidata_id: first.wikidata_id(),
        near_border: false,
        names: localized_names(first, |lang| in_languages(lang, languages)),
        osm_tag: None,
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

/// Stands for the location in a chain for
/// [local_official_languages::official_languages]: an item that doesn't
/// exist, so the lookup gives the languages of a place within the areas
/// that follow, not the own languages of the innermost one. A canton
/// such as Bern has both French and German, but a place within it,
/// unless the dataset knows it, only German.
const LOCATION: Place = Place::Wikidata(0);

/// The ISO 3166 code `code` for a lookup, if well-formed.
fn iso(code: &str) -> Option<Place> {
    IsoCode::parse(code).map(Place::Iso)
}

/// What the dataset may know `unit` by: its Wikidata item and its
/// ISO 3166 codes.
fn places(unit: &AdminUnit) -> impl Iterator<Item = Place> {
    unit.wikidata_id()
        .map(Place::Wikidata)
        .into_iter()
        .chain(unit.iso3166_2().and_then(iso))
        .chain(unit.iso3166_1().and_then(iso))
}

/// The official languages of the state with the ISO 3166-2 code `iso`
/// or the Wikidata item `wikidata_id` in the country `country`, from
/// [local-official-languages](https://github.com/brawer/local-official-languages):
/// its own languages, such as `es-ES`, `ca-ES` and `oc-ES-aranes` for
/// Catalonia, or if the dataset doesn't know the state, those of the
/// places in its country.
fn state_languages(
    country: &str,
    iso: Option<&str>,
    wikidata_id: Option<u64>,
) -> &'static [&'static str] {
    let known = [iso.and_then(self::iso), wikidata_id.map(Place::Wikidata)]
        .into_iter()
        .flatten()
        .find(|place| !local_official_languages::official_languages(&[*place]).is_empty());
    let chain: Vec<Place> = [known.unwrap_or(LOCATION)]
        .into_iter()
        .chain(self::iso(country))
        .collect();
    local_official_languages::official_languages(&chain)
}

/// Whether the BCP 47 tag `lang`, such as `ja-Hira`, is in one of
/// `languages`, such as `ja-JP`: compared by language, the first
/// subtag, so that the readings of a Japanese name stay.
fn in_languages(lang: &str, languages: &[&str]) -> bool {
    let primary = |tag: &str| {
        let end = tag.find(['-', '_']).unwrap_or(tag.len());
        tag[..end].to_ascii_lowercase()
    };
    let lang = primary(lang);
    languages.iter().any(|l| primary(l) == lang)
}

/// The official languages at a location in the country `code`, where
/// the admin-unit table found `units`, from
/// [local-official-languages](https://github.com/brawer/local-official-languages).
/// The lookup takes the units around the location, from the most local
/// outwards, by their Wikidata items and ISO 3166 codes: so Biel/Bienne
/// gets French and German, but Pieterlen next to it, which the dataset
/// doesn't list, the German of the canton of Bern.
///
/// Near a border, several units may be found at one level. `city` and
/// `state`, if found, pick among them; units of another country don't
/// count. If those left at a level would give different languages,
/// such as two municipalities with different languages near their
/// common border, the level is skipped, so the units around both
/// decide.
fn official_languages(
    code: &str,
    units: &[AdminUnit],
    city: Option<&AdminUnit>,
    state: Option<&State>,
) -> Vec<String> {
    let foreign = |u: &AdminUnit| {
        u.iso3166_1().is_some_and(|c| c != code)
            || u.iso3166_2()
                .and_then(|iso| iso.split_once('-'))
                // Puerto Rico is `US-PR`, in the United States.
                .is_some_and(|(country, sub)| country != code && sub != code)
    };
    let mut units: Vec<&AdminUnit> = units.iter().filter(|u| !foreign(u)).collect();
    if let Some(city) = city {
        let level = city.admin_level();
        units.retain(|u| u.admin_level() != level || u.feature_id() == city.feature_id());
    }
    if let Some(iso) = state.and_then(|s| s.code.as_deref())
        && let Some(level) = units
            .iter()
            .find(|u| u.iso3166_2() == Some(iso))
            .map(|u| u.admin_level())
    {
        units.retain(|u| u.admin_level() != level || u.iso3166_2() == Some(iso));
    }
    // From the outermost level inwards; place areas, which have no
    // level, are the most local.
    units.sort_by_key(|u| (u.admin_level().unwrap_or(u8::MAX), u.feature_id()));
    let lookup = |chain: &[Place]| {
        let chain: Vec<Place> = [LOCATION]
            .into_iter()
            .chain(chain.iter().copied())
            .collect();
        local_official_languages::official_languages(&chain)
    };
    let mut chain: Vec<Place> = iso(code).into_iter().collect();
    for level in units.chunk_by(|a, b| a.admin_level() == b.admin_level()) {
        let with = |unit: &AdminUnit| -> Vec<Place> {
            places(unit).chain(chain.iter().copied()).collect()
        };
        let first = with(level[0]);
        let languages = lookup(&first);
        if level[1..].iter().all(|u| lookup(&with(u)) == languages) {
            chain = first;
        }
    }
    lookup(&chain).iter().map(|l| l.to_string()).collect()
}

/// The one value of `values`, or `None` if there are none or several
/// different ones.
fn unique<T: PartialEq>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let first = values.next()?;
    values.all(|v| v == first).then_some(first)
}

#[cfg(test)]
mod tests {
    use super::super::city_names::CountryCities;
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
                claimed_by: &[],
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
            AddressContext::new(Some("CH"), &units, Learned::default(), Hints::default())
                .expect("context")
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
                    names: vec![("und".into(), "Zürich".into())],
                    osm_tag: None,
                }),
                city: None,
                neighbourhood: None,
                postcode: None,
                official_languages: vec!["de-CH".into()],
                claims: Vec::new(),
            }
        );
        // Where two cantons overlap, no state.
        assert_eq!(
            context(47.3, 8.305),
            AddressContext {
                country: ch.clone(),
                state: None,
                city: None,
                neighbourhood: None,
                postcode: None,
                official_languages: vec!["de-CH".into()],
                claims: Vec::new(),
            }
        );
        // ... unless the feature's tags say which.
        let hinted = |state: &'static str| {
            let units = table.units_at(47.3, 8.305, &mut AdminLookupStats::default());
            let hints = Hints {
                country: None,
                state: Some(state),
                ..Hints::default()
            };
            let context = AddressContext::new(Some("CH"), &units, Learned::default(), hints);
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
        let li = AddressContext::new(
            Some("CH"),
            &units,
            Learned::default(),
            Hints::from_tags(&tags),
        );
        let li = li.and_then(|c| c.country).expect("country");
        assert_eq!((li.code.as_str(), li.wikidata_id), ("LI", Some(347)));
        assert!(li.near_border);
        let tags = [("addr:country", "AT")];
        let ch = AddressContext::new(
            Some("CH"),
            &units,
            Learned::default(),
            Hints::from_tags(&tags),
        );
        let ch = ch.and_then(|c| c.country).expect("country");
        assert_eq!((ch.code.as_str(), ch.wikidata_id), ("CH", Some(39)));
        // A code of another country is no state here.
        let units = table.units_at(47.37, 8.54, &mut AdminLookupStats::default());
        let li = AddressContext::new(Some("LI"), &units, Learned::default(), Hints::default())
            .expect("context");
        assert_eq!(li.state, None);
        assert_eq!(li.country.and_then(|c| c.wikidata_id), None);
        // Without units, just the code.
        assert_eq!(
            AddressContext::new(Some("CH"), &[], Learned::default(), Hints::default()),
            Some(AddressContext {
                country: Some(Region {
                    code: "CH".into(),
                    wikidata_id: None,
                    near_border: false,
                }),
                state: None,
                city: None,
                neighbourhood: None,
                postcode: None,
                official_languages: vec!["de-CH".into()],
                claims: Vec::new(),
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
                    claimed_by: &[],
                    geometry: &square(0.0, 0.0, 1.0),
                    covering: &[(CellID::from_face(0), false)],
                })?;
            }
            let table = writer.finish()?;
            let units = table.units_at(0.5, 0.5, &mut AdminLookupStats::default());
            Ok(
                AddressContext::new(Some(country), &units, Learned::default(), Hints::default())
                    .and_then(|c| c.state),
            )
        };
        let expect = |code: Option<&str>, wikidata_id, name: &str, key: &str, value: &str| {
            Some(State {
                code: code.map(str::to_string),
                wikidata_id: Some(wikidata_id),
                near_border: false,
                names: vec![("und".to_string(), name.to_string())],
                osm_tag: Some(OsmTag {
                    key: key.to_string(),
                    value: value.to_string(),
                    expected: true,
                }),
            })
        };
        assert_eq!(
            state("JP", &[("admin_level=4", "東京都", None, Some("JP-13"))])?,
            expect(Some("JP-13"), 1, "東京都", "addr:province", "東京都")
        );
        // The province, not the region, although both have a code.
        let region = ("admin_level=3", "Calabarzon", None, Some("PH-40"));
        assert_eq!(
            state(
                "PH",
                &[region, ("admin_level=4", "Cavite", None, Some("PH-CAV"))]
            )?,
            expect(Some("PH-CAV"), 2, "Cavite", "addr:province", "Cavite")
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
            expect(Some("US-PR"), 1, "Puerto Rico", "addr:state", "PR")
        );
        assert_eq!(
            state("KR", &[("admin_level=4", "광주광역시", None, None)])?,
            expect(None, 1, "광주광역시", "addr:province", "광주광역시")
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

    /// A state has its names in its official languages only: a Japanese
    /// prefecture its Japanese names and their readings, a Catalan
    /// state those in Spanish, Catalan and Aranese. Without such a
    /// name, its `name` as `und`.
    #[test]
    fn test_state_names() -> anyhow::Result<()> {
        let state_of = |country: &str,
                        name: &str,
                        localized: &[(&str, &str)],
                        wikidata_id: Option<u64>,
                        iso: Option<&str>|
         -> anyhow::Result<State> {
            let dir = TempDir::new()?;
            let mut writer = AdminTableWriter::create(&dir.path().join("admin.table"), 1)?;
            writer.add(&NewAdminUnit {
                feature_id: 1,
                kind: "admin_level=4",
                name,
                reference: None,
                localized,
                keys: &[(&match_key(name), NameKind::Current, name)],
                wikidata_id,
                iso3166_1: None,
                iso3166_2: iso,
                claimed_by: &[],
                geometry: &square(0.0, 0.0, 1.0),
                covering: &[(CellID::from_face(0), false)],
            })?;
            let table = writer.finish()?;
            let units = table.units_at(0.5, 0.5, &mut AdminLookupStats::default());
            Ok(state(country, &units, None).expect("state"))
        };
        let pair = |k: &str, v: &str| (k.to_string(), v.to_string());
        let shizuoka = state_of(
            "JP",
            "静岡県",
            &[
                ("ja-Latn", "Shizuoka-ken"),
                ("ja-Hira", "しずおかけん"),
                ("ja", "静岡県"),
                ("en", "Shizuoka Prefecture"),
                ("ko", "시즈오카현"),
            ],
            Some(131320),
            Some("JP-22"),
        )?;
        assert_eq!(
            shizuoka.names,
            [
                pair("ja", "静岡県"),
                pair("ja-Hira", "しずおかけん"),
                pair("ja-Latn", "Shizuoka-ken"),
            ]
        );
        let catalonia = [
            ("ca", "Catalunya"),
            ("de", "Katalonien"),
            ("es", "Cataluña"),
            ("fr", "Catalogne"),
            ("oc", "Catalonha"),
        ];
        let expected = [
            pair("ca", "Catalunya"),
            pair("es", "Cataluña"),
            pair("oc", "Catalonha"),
        ];
        let state = state_of("ES", "Catalunya", &catalonia, Some(5705), Some("ES-CT"))?;
        assert_eq!(state.names, expected);
        // Without a code, by its Wikidata item.
        assert_eq!(
            state_languages("ES", None, Some(5705)),
            ["es-ES", "ca-ES", "oc-ES-aranes"]
        );
        // A state that the dataset doesn't know has the languages of
        // its country.
        let state = state_of("ES", "Catalunya", &catalonia, None, Some("ES-XX"))?;
        assert_eq!(state.names, [pair("es", "Cataluña")]);
        let constanta = state_of(
            "RO",
            "Constanța",
            &[("en", "Constanța County"), ("tr", "Köstence")],
            Some(181947),
            Some("RO-CT"),
        )?;
        assert_eq!(constanta.names, [pair("und", "Constanța")]);
        Ok(())
    }

    /// Where OpenStreetMap records the claims of two countries, as in
    /// Sevastopol, the context under each; where it records one, as
    /// in Girne, just that.
    #[test]
    fn test_claims() -> anyhow::Result<()> {
        type Unit<'u> = (
            u64,
            &'u str,
            u64,
            Option<&'u str>,
            Option<&'u str>,
            &'u [&'u str],
        );
        let table = |dir: &TempDir, units: &[Unit]| -> anyhow::Result<AdminTable<'static>> {
            let mut writer = AdminTableWriter::create(&dir.path().join("admin.table"), 1)?;
            let covering: Vec<(CellID, bool)> = (0..6)
                .map(|face| (CellID::from_face(face), false))
                .collect();
            for (relation, kind, wikidata, iso1, iso2, claimed_by) in units {
                writer.add(&NewAdminUnit {
                    feature_id: relation * 10 + 3,
                    kind,
                    name: "x",
                    reference: None,
                    localized: &[],
                    keys: &[(&match_key("x"), NameKind::Current, "x")],
                    wikidata_id: Some(*wikidata),
                    iso3166_1: *iso1,
                    iso3166_2: *iso2,
                    claimed_by,
                    geometry: &square(30.0, 30.0, 20.0),
                    covering: &covering,
                })?;
            }
            writer.finish()
        };
        let dir = TempDir::new()?;
        let sevastopol = table(
            &dir,
            &[
                (60189, "admin_level=2", 159, Some("RU"), None, &[]),
                (60199, "admin_level=2", 212, Some("UA"), None, &[]),
                (1059500, "admin_level=3", 483599, None, None, &[]),
                (
                    1574364,
                    "admin_level=4",
                    2659239,
                    None,
                    Some("UA-40"),
                    &["UA"],
                ),
                (3788485, "admin_level=4", 17436425, None, None, &["RU"]),
                (3827420, "admin_level=8", 18409303, None, None, &[]),
            ],
        )?;
        let (lat, lng) = (44.6, 33.52);
        let units = sevastopol.units_at(lat, lng, &mut AdminLookupStats::default());
        let context = AddressContext::at(lat, lng, &units, Learned::default(), Hints::default())
            .expect("context");
        assert_eq!((&context.country, &context.state), (&None, &None));
        assert!(context.official_languages.is_empty());
        let claims: Vec<_> = context
            .claims
            .iter()
            .map(|c| {
                (
                    c.country.code.as_str(),
                    c.country.wikidata_id,
                    c.country.near_border,
                    c.state.as_ref().map(|s| (s.code.as_deref(), s.wikidata_id)),
                    c.official_languages.join(","),
                    c.boundaries.join(","),
                )
            })
            .collect();
        assert_eq!(
            claims,
            [
                (
                    "RU",
                    Some(159),
                    false,
                    // Russia's Sevastopol has no ISO 3166-2 code in OSM,
                    // but is the boundary that Russia claims.
                    Some((None, Some(17436425))),
                    "ru-RU".into(),
                    "relation/3788485".into()
                ),
                (
                    "UA",
                    Some(212),
                    false,
                    Some((Some("UA-40"), Some(2659239))),
                    "uk-UA".into(),
                    "relation/1574364".into()
                ),
            ]
        );
        // The feature's addr:country doesn't pick a claim.
        let tags = [("addr:country", "RU")];
        let hinted = AddressContext::at(
            lat,
            lng,
            &units,
            Learned::default(),
            Hints::from_tags(&tags),
        );
        assert_eq!(hinted.expect("context").claims.len(), 2);

        let dir = TempDir::new()?;
        let girne = table(
            &dir,
            &[
                (307787, "admin_level=2", 229, Some("CY"), None, &[]),
                (2514541, "admin_level=3", 23681, None, None, &[]),
                (3264494, "admin_level=5", 59146, None, Some("CY-06"), &[]),
                (16272388, "admin_level=8", 206760, None, None, &[]),
            ],
        )?;
        let (lat, lng) = (35.34, 33.32);
        let units = girne.units_at(lat, lng, &mut AdminLookupStats::default());
        let context = AddressContext::at(lat, lng, &units, Learned::default(), Hints::default())
            .expect("context");
        assert!(context.claims.is_empty());
        assert_eq!(context.country.map(|c| c.code), Some("CY".to_string()));
        assert_eq!(context.official_languages, ["tr"]);
        Ok(())
    }

    #[test]
    fn test_in_languages() {
        assert!(in_languages("ja-Hira", &["ja-JP"]));
        assert!(in_languages("ja", &["ja-JP"]));
        assert!(in_languages("OC", &["es-ES", "ca-ES", "oc-ES-aranes"]));
        assert!(in_languages("zh_Hant", &["zh-TW"]));
        assert!(!in_languages("en", &["ja-JP"]));
        assert!(!in_languages("jam", &["ja-JP"]));
        assert!(!in_languages("en", &[]));
    }

    /// The official languages at a location, from the units around it.
    #[test]
    fn test_official_languages() -> anyhow::Result<()> {
        let dir = TempDir::new()?;
        let mut writer = AdminTableWriter::create(&dir.path().join("admin.table"), 1)?;
        let covering = [(CellID::from_face(0), false)];
        // Switzerland; the canton of Bern; Biel/Bienne, which is
        // bilingual; Pieterlen, which the dataset doesn't list and
        // overlaps Biel at their border; a neighbourhood of Biel; and
        // a French municipality across the border.
        type Unit<'u> = (
            &'u str,
            Option<u64>,
            (Option<&'u str>, Option<&'u str>),
            MultiPolygon,
        );
        let units: [Unit; 6] = [
            (
                "admin_level=2",
                Some(39),
                (Some("CH"), None),
                square(0.0, 0.0, 1.0),
            ),
            (
                "admin_level=4",
                Some(11911),
                (None, Some("CH-BE")),
                square(0.0, 0.0, 1.0),
            ),
            (
                "admin_level=8",
                Some(1034),
                (None, None),
                square(0.0, 0.0, 0.5),
            ),
            (
                "admin_level=8",
                Some(67849),
                (None, None),
                square(0.49, 0.0, 0.3),
            ),
            ("place=suburb", Some(1), (None, None), square(0.0, 0.0, 0.2)),
            (
                "admin_level=8",
                Some(90),
                (Some("FR"), None),
                square(0.95, 0.95, 0.1),
            ),
        ];
        for (i, (kind, wikidata_id, (iso3166_1, iso3166_2), geometry)) in units.iter().enumerate() {
            writer.add(&NewAdminUnit {
                feature_id: i as u64 + 1,
                kind,
                name: "x",
                reference: None,
                localized: &[],
                keys: &[(&match_key("x"), NameKind::Current, "x")],
                wikidata_id: *wikidata_id,
                iso3166_1: *iso3166_1,
                iso3166_2: *iso3166_2,
                claimed_by: &[],
                geometry,
                covering: &covering,
            })?;
        }
        let table = writer.finish()?;
        let languages = |lat, lng| {
            let units = table.units_at(lat, lng, &mut AdminLookupStats::default());
            AddressContext::new(Some("CH"), &units, Learned::default(), Hints::default())
                .expect("context")
                .official_languages
        };
        // In Biel/Bienne, and in its neighbourhood.
        assert_eq!(languages(0.3, 0.3), ["de-CH", "fr-CH"]);
        assert_eq!(languages(0.1, 0.1), ["de-CH", "fr-CH"]);
        // In Pieterlen, the default of the canton of Bern, not its own
        // languages.
        assert_eq!(languages(0.15, 0.7), ["de-CH"]);
        // Where Biel and Pieterlen overlap, the canton decides.
        assert_eq!(languages(0.25, 0.495), ["de-CH"]);
        // Outside any municipality, too.
        assert_eq!(languages(0.9, 0.9), ["de-CH"]);
        // A unit of another country doesn't count.
        assert_eq!(languages(0.97, 0.97), ["de-CH"]);
        // Without units, the default of the country.
        let none = AddressContext::new(Some("CA"), &[], Learned::default(), Hints::default());
        assert_eq!(none.expect("context").official_languages, ["en-CA"]);
        Ok(())
    }

    /// The city is the most local unit that OSM's features name in
    /// `addr:city`, with its names by language.
    #[test]
    fn test_city() -> anyhow::Result<()> {
        let dir = TempDir::new()?;
        let mut writer = AdminTableWriter::create(&dir.path().join("admin.table"), 1)?;
        let covering = [(CellID::from_face(0), false)];
        // The canton of Zürich; the city of Zürich, and Kilchberg, which
        // overlap at their border; a place area in the city; and the
        // village of Hirzel.
        type Unit<'u> = (
            &'u str,
            &'u str,
            &'u [(&'u str, &'u str)],
            Option<u64>,
            MultiPolygon,
        );
        let units: [Unit; 5] = [
            (
                "admin_level=4",
                "Zürich",
                &[],
                Some(11943),
                square(0.0, 0.0, 1.0),
            ),
            (
                "admin_level=8",
                "Zürich",
                &[("fr", "Zurich"), ("de", "Zürich")],
                Some(72),
                square(0.0, 0.0, 0.51),
            ),
            (
                "admin_level=8",
                "Kilchberg (ZH)",
                &[],
                None,
                square(0.5, 0.0, 0.5),
            ),
            (
                "place=suburb",
                "Wollishofen",
                &[],
                None,
                square(0.2, 0.2, 0.1),
            ),
            ("admin_level=8", "Hirzel", &[], None, square(0.0, 0.7, 0.2)),
        ];
        for (i, (kind, name, localized, wikidata_id, geometry)) in units.iter().enumerate() {
            writer.add(&NewAdminUnit {
                feature_id: i as u64 + 1,
                kind,
                name,
                reference: None,
                localized,
                keys: &[(&match_key(name), NameKind::Current, name)],
                wikidata_id: *wikidata_id,
                iso3166_1: None,
                iso3166_2: None,
                claimed_by: &[],
                geometry,
                covering: &covering,
            })?;
        }
        let table = writer.finish()?;
        // OSM's features name the cities and the place area, rarely the
        // canton; Kilchberg's spell it in many ways, none often enough.
        let mut cities = CityNames::default();
        let learn = |inside, named, spellings: &[(&str, u64)]| CityUnit {
            inside,
            named,
            spellings: spellings.iter().map(|(s, n)| (s.to_string(), *n)).collect(),
        };
        cities.units.insert(1, learn(1000, 10, &[("Zürich", 10)]));
        cities
            .units
            .insert(2, learn(900, 850, &[("Zürich", 840), ("Zurich", 10)]));
        cities
            .units
            .insert(3, learn(40, 40, &[("Kilchberg", 2), ("Kilchberg ZH", 2)]));
        cities
            .units
            .insert(4, learn(20, 20, &[("Wollishofen", 20)]));
        // Hirzel has too few features to tell, but in Switzerland,
        // `addr:city` usually names a municipality.
        cities.units.insert(5, learn(3, 3, &[("Hirzel", 3)]));
        let mut ch = CountryCities::default();
        ch.kinds.insert("admin_level=8".to_string(), 900);
        ch.kinds.insert("place=suburb".to_string(), 20);
        cities.countries.insert(*b"CH", ch);
        let city_in = |country, lat, lng, hint: Option<&'static str>| {
            let units = table.units_at(lat, lng, &mut AdminLookupStats::default());
            locality(country, &units, &cities, "addr:city", hint, None).map(|(l, _)| l)
        };
        let city = |lat, lng, hint| city_in("CH", lat, lng, hint);
        let pair = |k: &str, v: &str| (k.to_string(), v.to_string());
        // In the city, the city with its names, not the canton or the
        // place area, which is no boundary.
        assert_eq!(
            city(0.25, 0.25, None),
            Some(Locality {
                wikidata_id: Some(72),
                names: vec![pair("de", "Zürich"), pair("fr", "Zurich")],
                osm_tag: Some(LocalityTag {
                    key: "addr:city".to_string(),
                    value: "Zürich".to_string(),
                }),
            })
        );
        // Without `name:<lang>`, the name as `und`; without a learned
        // spelling, no tag.
        assert_eq!(
            city(0.25, 0.75, None),
            Some(Locality {
                wikidata_id: None,
                names: vec![pair("und", "Kilchberg (ZH)")],
                osm_tag: None,
            })
        );
        // Where the two cities overlap, none, unless `addr:city` says.
        assert_eq!(city(0.25, 0.505, None), None);
        let named = |hint| city(0.25, 0.505, Some(hint)).map(|c| c.names);
        assert_eq!(
            named("ZURICH"),
            Some(vec![pair("de", "Zürich"), pair("fr", "Zurich")])
        );
        assert_eq!(
            named("Kilchberg (ZH)"),
            Some(vec![pair("und", "Kilchberg (ZH)")])
        );
        assert_eq!(named("Bern"), None);
        // `addr:city` picks a city even at another level, but not a unit
        // that OSM doesn't use for `addr:city`.
        assert_eq!(
            city(0.25, 0.25, Some("Wollishofen")).map(|c| c.names),
            Some(vec![pair("und", "Wollishofen")])
        );
        // A village with too few features, if of the country's kind.
        assert_eq!(
            city(0.8, 0.1, None),
            Some(Locality {
                wikidata_id: None,
                names: vec![pair("und", "Hirzel")],
                osm_tag: Some(LocalityTag {
                    key: "addr:city".to_string(),
                    value: "Hirzel".to_string(),
                }),
            })
        );
        assert_eq!(city_in("LI", 0.8, 0.1, None), None);
        // Outside any city, and without what OSM's features say, none.
        assert_eq!(city(0.75, 0.25, Some("Zürich")), None);
        let units = table.units_at(0.25, 0.25, &mut AdminLookupStats::default());
        let context = AddressContext::new(Some("CH"), &units, Learned::default(), Hints::default());
        assert_eq!(context.and_then(|c| c.city), None);
        let context = AddressContext::new(
            Some("CH"),
            &units,
            Learned {
                cities: Some(&cities),
                ..Learned::default()
            },
            Hints::default(),
        );
        assert_eq!(
            context.and_then(|c| c.city).and_then(|c| c.wikidata_id),
            Some(72)
        );
        Ok(())
    }

    /// In countries whose addresses name one, the neighbourhood is the
    /// most local unit within the city that OSM's features name in the
    /// country's key.
    #[test]
    fn test_neighbourhood() -> anyhow::Result<()> {
        let dir = TempDir::new()?;
        let mut writer = AdminTableWriter::create(&dir.path().join("admin.table"), 1)?;
        let covering = [(CellID::from_face(0), false)];
        // The district of Konak in İzmir, and two of its neighbourhoods,
        // which overlap at their border.
        let units = [
            ("admin_level=6", "Konak", square(0.0, 0.0, 1.0)),
            (
                "admin_level=8",
                "Halkapınar Mahallesi",
                square(0.0, 0.0, 0.51),
            ),
            ("admin_level=8", "Alsancak Mahallesi", square(0.5, 0.0, 0.5)),
        ];
        for (i, (kind, name, geometry)) in units.iter().enumerate() {
            writer.add(&NewAdminUnit {
                feature_id: i as u64 + 1,
                kind,
                name,
                reference: None,
                localized: &[],
                keys: &[(&match_key(name), NameKind::Current, name)],
                wikidata_id: None,
                iso3166_1: None,
                iso3166_2: None,
                claimed_by: &[],
                geometry,
                covering: &covering,
            })?;
        }
        let table = writer.finish()?;
        let at = |lat, lng| table.units_at(lat, lng, &mut AdminLookupStats::default());
        let mut cities = CityNames::default();
        let mut neighbourhoods = Neighbourhoods::default();
        let key = |name| {
            neighbourhoods::KEYS
                .iter()
                .position(|k| *k == name)
                .expect("key")
        };
        for _ in 0..20 {
            for (country, lat, lng) in [(*b"TR", 0.25, 0.25), (*b"CH", 0.25, 0.25)] {
                cities.add(country, "Konak", &at(lat, lng));
                let value = "Halkapınar Mahallesi";
                neighbourhoods.add(country, key("addr:neighbourhood"), value, &at(lat, lng));
            }
            let units = at(0.25, 0.75);
            cities.add(*b"TR", "Konak", &units);
            neighbourhoods.add(
                *b"TR",
                key("addr:neighbourhood"),
                "Alsancak Mahallesi",
                &units,
            );
        }
        neighbourhoods.add(*b"TR", key("addr:suburb"), "Alsancak", &at(0.25, 0.75));
        let learned = Learned {
            cities: Some(&cities),
            neighbourhoods: Some(&neighbourhoods),
            ..Learned::default()
        };
        let context = |country, lat, lng, hints| {
            AddressContext::new(Some(country), &at(lat, lng), learned, hints).expect("context")
        };
        let name = |l: Option<Locality>| l.and_then(|l| l.names.first().map(|(_, n)| n.clone()));
        let tr = context("TR", 0.25, 0.25, Hints::default());
        assert_eq!(name(tr.city).as_deref(), Some("Konak"));
        assert_eq!(
            tr.neighbourhood,
            Some(Locality {
                wikidata_id: None,
                names: vec![("und".to_string(), "Halkapınar Mahallesi".to_string())],
                osm_tag: Some(LocalityTag {
                    key: "addr:neighbourhood".to_string(),
                    value: "Halkapınar Mahallesi".to_string(),
                }),
            })
        );
        // Where two neighbourhoods overlap, the hinted one.
        assert_eq!(
            context("TR", 0.25, 0.505, Hints::default()).neighbourhood,
            None
        );
        let tags = [("addr:neighbourhood", "ALSANCAK MAHALLESI")];
        let hinted = context("TR", 0.25, 0.505, Hints::from_tags(&tags)).neighbourhood;
        assert_eq!(name(hinted).as_deref(), Some("Alsancak Mahallesi"));
        // Swiss addresses name no neighbourhood.
        let ch = context("CH", 0.25, 0.25, Hints::default());
        assert_eq!(name(ch.city).as_deref(), Some("Konak"));
        assert_eq!(ch.neighbourhood, None);
        Ok(())
    }

    #[test]
    fn test_at() {
        let code = |lat, lng| {
            AddressContext::at(lat, lng, &[], Learned::default(), Hints::default())
                .and_then(|c| c.country)
                .map(|c| c.code)
        };
        assert_eq!(code(47.37, 8.54).as_deref(), Some("CH"));
        assert_eq!(code(35.68, 139.69).as_deref(), Some("JP"));
        assert_eq!(
            AddressContext::at(40.0, -30.0, &[], Learned::default(), Hints::default()),
            None
        ); // Atlantic
    }

    /// The postcode that OSM's features around have, or else the one of
    /// theirs that the feature's own `addr:postcode` names.
    #[test]
    fn test_postcode() {
        let mut postcodes = Postcodes::default();
        for i in 0..100 {
            postcodes.add(*b"CH", "3000", 46.0 + f64::from(i / 10) * 0.1, 7.0);
            postcodes.add_address(*b"CH", true);
        }
        for code in ["8001", "8001", "8001", "8001", "8002"] {
            postcodes.add(*b"CH", code, 47.37, 8.54);
        }
        for code in ["8003", "8003", "8004", "8004"] {
            postcodes.add(*b"CH", code, 47.37, 8.6);
        }
        let postcodes = postcodes.finish();
        let learned = Learned {
            postcodes: Some(&postcodes),
            ..Learned::default()
        };
        let postcode = |lat, lng, tags: &[(&str, &str)]| {
            AddressContext::at(lat, lng, &[], learned, Hints::from_tags(tags))
                .and_then(|c| c.postcode)
                .and_then(|p| p.expected.then_some(p.value?))
        };
        assert_eq!(postcode(47.37, 8.54, &[]).as_deref(), Some("8001"));
        let tags = [("addr:postcode", "8002")];
        assert_eq!(postcode(47.37, 8.54, &tags).as_deref(), Some("8001"));
        assert_eq!(postcode(47.37, 8.6, &[]), None);
        let tags = [("addr:postcode", "8004")];
        assert_eq!(postcode(47.37, 8.6, &tags).as_deref(), Some("8004"));
        let at = AddressContext::at(47.37, 8.54, &[], Learned::default(), Hints::default());
        assert_eq!(at.and_then(|c| c.postcode), None);
    }
}
