//! How OSM writes the state-level unit of an address, by country and,
//! where a country is mixed, by unit: the key (`addr:state` or
//! `addr:province`), the form (the unit's `ref` or its `name`) and the
//! admin level of the units that the key names
//! ([brawer/osmdiffs#1185](https://github.com/brawer/osmdiffs/issues/1185);
//! see `docs/notes/2026-12-13-state-conventions.md`).
//!
//! The table is written by hand, so that what we write is predictable
//! and a wrong entry is easy to fix. It was seeded from what the
//! v0.9.10 run learned from OSM's own features
//! ([StateConventions](super::state_conventions::StateConventions)),
//! and taginfo. A country is listed only if OSM is consistent there:
//! a rule by country predicts at least 95% of the OSM values that name
//! a unit, and almost all of those name units of one admin level. A unit of a mixed country is listed
//! only if OSM is consistent for that unit. Everywhere else, ATP's
//! value stays as it is. The learning pass still runs, and logs where
//! OSM's features disagree with the table, so that drift shows.

use super::state_conventions::{
    Form, StateConventions, StateKey, classify, names_country, slot, slots_string,
};
use crate::tables::AdminUnit;

/// How a unit is written in addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Convention {
    pub(super) key: StateKey,
    /// [Form::Ref] or [Form::Name]; never a form whose value we can't
    /// know for sure.
    pub(super) form: Form,
    /// The kind of unit that the key names, such as `admin_level=4`.
    pub(super) kind: &'static str,
}

const fn convention(key: StateKey, form: Form) -> Convention {
    Convention {
        key,
        form,
        kind: "admin_level=4",
    }
}

const STATE_REF: Convention = convention(StateKey::State, Form::Ref);
const STATE_NAME: Convention = convention(StateKey::State, Form::Name);
const PROVINCE_REF: Convention = convention(StateKey::Province, Form::Ref);
const PROVINCE_NAME: Convention = convention(StateKey::Province, Form::Name);

/// Countries where OSM is consistent, with the share of the OSM values
/// that name a unit and follow the convention, in the v0.9.10 run
/// (`country_rule_share`).
pub(super) const COUNTRIES: &[([u8; 2], Convention)] = &[
    // 0.999: USPS codes such as `NY`.
    (*b"US", STATE_REF),
    // 1.0: such as `NSW`.
    (*b"AU", STATE_REF),
    // 1.0: `PR`.
    (*b"PR", STATE_REF),
    // 0.956; most others are `name:en` or other spellings of the same
    // name. ATP often writes it in capitals (`GUJARAT`).
    (*b"IN", STATE_NAME),
    // 1.0.
    (*b"UY", STATE_NAME),
    // 0.998: prefectures such as `東京都`.
    (*b"JP", PROVINCE_NAME),
    // 1.0: such as `서울특별시`.
    (*b"KR", PROVINCE_NAME),
    // 0.999: such as `Gauteng`.
    (*b"ZA", PROVINCE_NAME),
    // 0.965, and 0.997 by unit; most others are alternative or
    // historic names of the province.
    (*b"PH", PROVINCE_NAME),
];

/// Units of mixed countries where OSM is consistent, by country and
/// the unit's `ref` (or `ISO3166-2` code). In Canada, OSM uses
/// `addr:province` throughout, but the form differs by province, and is
/// mixed in Québec (`QC` 94% in all of OSM, but only 48% among the
/// features that ATP can match), Ontario, Alberta, Manitoba,
/// Saskatchewan, New Brunswick and Newfoundland and Labrador.
pub(super) const UNITS: &[([u8; 2], &str, Convention)] = &[
    // `BC` on 96,757 of 102,991 features in all of OSM (94%); not mixed
    // among the features of the v0.9.10 run.
    (*b"CA", "BC", PROVINCE_REF),
    // `Nova Scotia` on 221,696 of 221,709 (100%).
    (*b"CA", "NS", PROVINCE_NAME),
];

/// The convention for `unit` in `country`, if the table has one: the
/// unit's own, else the country's.
pub(super) fn lookup(country: [u8; 2], unit: &AdminUnit) -> Option<Convention> {
    let reference = unit.reference();
    UNITS
        .iter()
        .find(|(c, r, _)| *c == country && Some(*r) == reference)
        .map(|(_, _, conv)| *conv)
        .or_else(|| {
            COUNTRIES
                .iter()
                .find(|(c, _)| *c == country)
                .map(|(_, conv)| *conv)
        })
}

/// Whether the table has anything for `country`.
pub(super) fn covers(country: [u8; 2]) -> bool {
    COUNTRIES.iter().any(|(c, _)| *c == country) || UNITS.iter().any(|(c, _, _)| *c == country)
}

/// What [normalize] did with a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    /// Already as the table says.
    Same,
    /// Rewritten to another key, value or both.
    Rewritten,
    /// The country isn't in the table.
    NotCovered,
    /// No unit found around the feature.
    NoUnits,
    /// The value names the country itself, such as `Thailand`.
    NamesCountry,
    /// The value names no unit around the feature.
    NoMatch,
    /// The unit it names has no entry: a unit of a mixed country.
    NoConvention,
    /// The unit is of another kind than the key names, such as a city.
    OtherLevel,
    /// The convention wants a `ref`, and the unit has none.
    NoRef,
}

impl Outcome {
    pub(super) fn label(self) -> &'static str {
        match self {
            Outcome::Same => "same",
            Outcome::Rewritten => "rewritten",
            Outcome::NotCovered => "not_covered",
            Outcome::NoUnits => "no_units",
            Outcome::NamesCountry => "names_country",
            Outcome::NoMatch => "no_match",
            Outcome::NoConvention => "no_convention",
            Outcome::OtherLevel => "other_level",
            Outcome::NoRef => "no_ref",
        }
    }
}

/// ATP's `value` for `key`, as OSM would write it according to the
/// table: the key and value to write instead, with what happened. The
/// key and value are `None` unless the outcome is [Outcome::Same] or
/// [Outcome::Rewritten].
pub(super) fn normalize(
    country: [u8; 2],
    key: StateKey,
    value: &str,
    units: &[AdminUnit],
) -> (Option<(StateKey, String)>, Outcome) {
    if !covers(country) {
        return (None, Outcome::NotCovered);
    }
    if units.is_empty() {
        return (None, Outcome::NoUnits);
    }
    let Some((i, _)) = classify(value, units) else {
        let outcome = if names_country(value, units) {
            Outcome::NamesCountry
        } else {
            Outcome::NoMatch
        };
        return (None, outcome);
    };
    let unit = &units[i];
    let Some(conv) = lookup(country, unit) else {
        return (None, Outcome::NoConvention);
    };
    if unit.kind() != conv.kind {
        return (None, Outcome::OtherLevel);
    }
    let to_value = match conv.form {
        Form::Ref => unit.reference(),
        _ => Some(unit.name()),
    };
    let Some(to_value) = to_value else {
        return (None, Outcome::NoRef);
    };
    let outcome = if conv.key == key && to_value == value {
        Outcome::Same
    } else {
        Outcome::Rewritten
    };
    (Some((conv.key, to_value.to_string())), outcome)
}

/// Logs how well OSM's own features, as `learned`, agree with the
/// table: for each country, the share of its values that the country's
/// convention predicts, and the units whose features mostly follow
/// another convention; for each unit entry, the share of its features
/// that follow it. The table is written by hand, so this is how we
/// notice that OSM has moved on, or that an entry was wrong.
pub(super) fn log_check(learned: &StateConventions) {
    for (country, conv) in COUNTRIES {
        let code = String::from_utf8_lossy(country).into_owned();
        let (matched, share) = learned.country_share(*country, slot(conv.key, conv.form));
        let mut disagreeing: Vec<(String, u64)> = learned
            .units_in(*country)
            .filter_map(|u| {
                let (key, form, _) = u.convention()?;
                ((key, form) != (conv.key, conv.form)).then(|| {
                    (
                        format!("{}={}={}", u.name, key.tag(), form.label()),
                        u.total(),
                    )
                })
            })
            .collect();
        disagreeing.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        log::info!(
            country = code.as_str(),
            convention = format!("{}={}", conv.key.tag(), conv.form.label()).as_str(),
            kind = conv.kind,
            matched = matched,
            share = (share * 1000.0).round() / 1000.0,
            key_kind = learned.key_kind(*country, conv.key).unwrap_or_default(),
            disagreeing_units = disagreeing.len(),
            top_disagreeing = disagreeing
                .iter()
                .take(10)
                .map(|(s, n)| format!("{s}:{n}"))
                .collect::<Vec<_>>()
                .join(",")
                .as_str();
            "admin units: addr:state table against OSM in {code}"
        );
    }
    for (country, reference, conv) in UNITS {
        let code = String::from_utf8_lossy(country).into_owned();
        let unit = learned
            .units_in(*country)
            .find(|u| u.reference.as_deref() == Some(*reference));
        let total = unit.map(|u| u.total()).unwrap_or(0);
        let share = unit
            .filter(|_| total > 0)
            .map(|u| u.slots[slot(conv.key, conv.form)] as f64 / total as f64)
            .unwrap_or(0.0);
        log::info!(
            country = code.as_str(),
            unit = *reference,
            convention = format!("{}={}", conv.key.tag(), conv.form.label()).as_str(),
            features = total,
            share = (share * 1000.0).round() / 1000.0,
            forms = unit.map(|u| slots_string(&u.slots)).unwrap_or_default().as_str();
            "admin units: addr:state table against OSM in {code}-{reference}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::tables::{AdminLookupStats, AdminTable, AdminTableWriter, NameKind, NewAdminUnit};
    use geo::{LineString, MultiPolygon, Polygon};
    use s2::cellid::CellID;
    use tempfile::TempDir;

    /// Units that all cover the same square around (0.5, 0.5): a
    /// country, its states and a city, each as (kind, name, ref, match
    /// keys).
    fn table(
        dir: &TempDir,
        units: &[(&str, &str, Option<&str>, &[&str])],
    ) -> anyhow::Result<AdminTable<'static>> {
        let mut writer = AdminTableWriter::create(&dir.path().join("admin.table"), 1)?;
        let square = MultiPolygon::new(vec![Polygon::new(
            LineString::from(vec![
                (0.0, 0.0),
                (1.0, 0.0),
                (1.0, 1.0),
                (0.0, 1.0),
                (0.0, 0.0),
            ]),
            vec![],
        )]);
        let covering = [(
            CellID::from(s2::latlng::LatLng::from_degrees(0.5, 0.5)).parent(6),
            false,
        )];
        for (i, (kind, name, reference, keys)) in units.iter().enumerate() {
            let keys: Vec<(&str, NameKind, &str)> = keys
                .iter()
                .map(|k| (*k, NameKind::Current, *name))
                .collect();
            writer.add(&NewAdminUnit {
                feature_id: i as u64 + 1,
                kind,
                name,
                reference: *reference,
                localized: &[],
                keys: &keys,
                wikidata_id: None,
                iso3166_1: None,
                iso3166_2: None,
                geometry: &square,
                covering: &covering,
            })?;
        }
        writer.finish()
    }

    fn run(
        table: &AdminTable,
        country: &[u8; 2],
        key: StateKey,
        value: &str,
    ) -> (Option<(&'static str, String)>, Outcome) {
        let units = table.units_at(0.5, 0.5, &mut AdminLookupStats::default());
        let (normalized, outcome) = normalize(*country, key, value, &units);
        (normalized.map(|(k, v)| (k.tag(), v)), outcome)
    }

    #[test]
    fn test_japan() -> anyhow::Result<()> {
        let dir = TempDir::new()?;
        let table = table(
            &dir,
            &[
                ("admin_level=2", "日本", None, &["日本", "japan"]),
                // The ref is the ISO3166-2 code, `JP-13`; never written,
                // as Japan goes by name.
                ("admin_level=4", "東京都", Some("13"), &["東京都", "tokyo"]),
                ("admin_level=7", "渋谷区", None, &["渋谷区"]),
            ],
        )?;
        let jp = b"JP";
        assert_eq!(
            run(&table, jp, StateKey::State, "東京都"),
            (Some(("addr:province", "東京都".into())), Outcome::Rewritten)
        );
        assert_eq!(
            run(&table, jp, StateKey::State, "Tokyo"),
            (Some(("addr:province", "東京都".into())), Outcome::Rewritten)
        );
        assert_eq!(
            run(&table, jp, StateKey::Province, "東京都"),
            (Some(("addr:province", "東京都".into())), Outcome::Same)
        );
        assert_eq!(
            run(&table, jp, StateKey::State, "渋谷区"),
            (None, Outcome::OtherLevel)
        );
        assert_eq!(
            run(&table, jp, StateKey::State, "Japan"),
            (None, Outcome::NamesCountry)
        );
        assert_eq!(
            run(&table, jp, StateKey::State, "大阪府"),
            (None, Outcome::NoMatch)
        );
        // Not in the table.
        assert_eq!(
            run(&table, b"FR", StateKey::State, "東京都"),
            (None, Outcome::NotCovered)
        );
        Ok(())
    }

    #[test]
    fn test_canada() -> anyhow::Result<()> {
        let dir = TempDir::new()?;
        let table = table(
            &dir,
            &[
                (
                    "admin_level=4",
                    "British Columbia",
                    Some("BC"),
                    &["british columbia", "bc"],
                ),
                (
                    "admin_level=4",
                    "Nova Scotia",
                    Some("NS"),
                    &["nova scotia", "ns"],
                ),
                ("admin_level=4", "Québec", Some("QC"), &["quebec", "qc"]),
            ],
        )?;
        let ca = b"CA";
        assert_eq!(
            run(&table, ca, StateKey::State, "British Columbia"),
            (Some(("addr:province", "BC".into())), Outcome::Rewritten)
        );
        assert_eq!(
            run(&table, ca, StateKey::State, "NS"),
            (
                Some(("addr:province", "Nova Scotia".into())),
                Outcome::Rewritten
            )
        );
        // Mixed in OSM, so ATP's value stays.
        assert_eq!(
            run(&table, ca, StateKey::State, "QC"),
            (None, Outcome::NoConvention)
        );
        Ok(())
    }

    #[test]
    fn test_no_ref() -> anyhow::Result<()> {
        let dir = TempDir::new()?;
        let table = table(&dir, &[("admin_level=4", "Victoria", None, &["victoria"])])?;
        assert_eq!(
            run(&table, b"AU", StateKey::State, "Victoria"),
            (None, Outcome::NoRef)
        );
        Ok(())
    }

    #[test]
    fn test_table_is_well_formed() {
        for (country, conv) in COUNTRIES {
            assert!(matches!(conv.form, Form::Ref | Form::Name), "{country:?}");
            assert_eq!(
                COUNTRIES.iter().filter(|(c, _)| c == country).count(),
                1,
                "{country:?} twice"
            );
        }
        for (country, unit, conv) in UNITS {
            assert!(matches!(conv.form, Form::Ref | Form::Name), "{unit}");
            assert!(
                !COUNTRIES.iter().any(|(c, _)| c == country),
                "{unit}: {country:?} already has a country entry"
            );
        }
    }
}
