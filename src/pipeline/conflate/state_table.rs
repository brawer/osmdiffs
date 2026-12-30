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
//! a unit, and almost all of those name units of one admin level.
//! Canada is the exception: OSM agrees on the key there, but not on
//! the form, so we picked one. Everywhere else, ATP's value stays as it
//! is. The learning pass still runs, and logs where OSM's features
//! disagree with the table, so that drift shows.
//!
//! The table also says whether OSM's addresses usually have the tag at
//! all ([Convention::expected]), for `address.context.state.osm_tag` in
//! `conflated.parquet`; see [osm_tag].

use super::state_conventions::{
    Form, StateConventions, StateKey, classify, names_country, slot, slots_string,
};
use crate::tables::AdminUnit;

/// How a unit is written in addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Convention {
    pub(super) key: StateKey,
    /// [Form::Ref], [Form::Name] or [Form::Localized]; never a form
    /// whose value we can't know for sure.
    pub(super) form: Form,
    /// For [Form::Localized], the language of the unit's `name:<lang>`
    /// to write, such as `en`; `None` for the other forms.
    pub(super) lang: Option<&'static str>,
    /// The kind of unit that the key names, such as `admin_level=4`.
    pub(super) kind: &'static str,
    /// Whether an address in OSM usually has the tag. A country can
    /// spell its states consistently and still rarely tag them.
    pub(super) expected: bool,
}

const fn convention(key: StateKey, form: Form) -> Convention {
    Convention {
        key,
        form,
        lang: None,
        kind: "admin_level=4",
        expected: true,
    }
}

/// `addr:province` and such by the unit's `name:<lang>`, for units
/// whose `name` is in several languages, such as New Brunswick's
/// `New Brunswick / Nouveau-Brunswick`, but whose addresses use one.
const fn localized(key: StateKey, lang: &'static str) -> Convention {
    Convention {
        lang: Some(lang),
        ..convention(key, Form::Localized)
    }
}

/// `convention` where OSM's addresses rarely have the tag.
const fn rarely(convention: Convention) -> Convention {
    Convention {
        expected: false,
        ..convention
    }
}

const STATE_REF: Convention = convention(StateKey::State, Form::Ref);
const STATE_NAME: Convention = convention(StateKey::State, Form::Name);
const PROVINCE_REF: Convention = convention(StateKey::Province, Form::Ref);
const PROVINCE_NAME: Convention = convention(StateKey::Province, Form::Name);

/// Countries where OSM is consistent, with the share of the OSM values
/// that name a unit and follow the convention, in the v0.9.10 run
/// (`country_rule_share`). Whether the tag is [rarely] there is from the
/// release of 2026-12-21: the share of the matched OSM features with
/// `addr:city` that have `addr:state` or `addr:province` too was 96% in
/// the United States and Japan, 94% in Puerto Rico, 56% in Canada, 44%
/// in South Africa, 39% in Korea and 33% in the Philippines, but 2% in
/// India and 0% in Uruguay. Australia rarely has `addr:city`; there, it
/// was 36% of those with `addr:street`.
pub(super) const COUNTRIES: &[([u8; 2], Convention)] = &[
    // 0.999: USPS codes such as `NY`.
    (*b"US", STATE_REF),
    // 1.0: such as `NSW`.
    (*b"AU", STATE_REF),
    // 1.0: `PR`.
    (*b"PR", STATE_REF),
    // 0.956; most others are `name:en` or other spellings of the same
    // name. ATP often writes it in capitals (`GUJARAT`).
    (*b"IN", rarely(STATE_NAME)),
    // 1.0.
    (*b"UY", rarely(STATE_NAME)),
    // 0.998: prefectures such as `東京都`.
    (*b"JP", PROVINCE_NAME),
    // 1.0: such as `서울특별시`.
    (*b"KR", PROVINCE_NAME),
    // 0.999: such as `Gauteng`.
    (*b"ZA", PROVINCE_NAME),
    // 0.965, and 0.997 by unit; most others are alternative or
    // historic names of the province.
    (*b"PH", PROVINCE_NAME),
    // OSM uses `addr:province` throughout, but is split between code and
    // name in many provinces, such as Ontario (1,044 `ON`, 1,569
    // `Ontario` in the release of 2026-12-21) and Québec (757 `QC`, 725
    // `Québec`). We follow the OSM wiki, which asks for Canada Post's
    // codes, except in the provinces in [UNITS].
    (*b"CA", PROVINCE_REF),
];

/// Units that differ from their country's convention in [COUNTRIES], or
/// whose country has none, by country and the unit's `ref` (or
/// `ISO3166-2` code).
pub(super) const UNITS: &[([u8; 2], &str, Convention)] = &[
    // `Nova Scotia` on 221,696 of 221,709 features in all of OSM (100%).
    (*b"CA", "NS", PROVINCE_NAME),
    // `New Brunswick`, its `name:en`. Its `name` is bilingual, `New
    // Brunswick / Nouveau-Brunswick`, and no address in OSM uses that.
    // In the release of 2026-12-21, OSM's 889 matched features in the
    // province had a `name:<lang>` on 837 (94%), its code on 41 and
    // `addr:state` on 10 (#1369).
    (*b"CA", "NB", localized(StateKey::Province, "en")),
    // `Prince Edward Island` on 206 of 387 matched features (53%), and
    // `PE` on 157, in the release of 2026-12-21.
    (*b"CA", "PE", PROVINCE_NAME),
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

/// The kind of unit that addresses in `country` name as their state or
/// province, such as `admin_level=4`, if the table has the country.
pub(super) fn kind(country: [u8; 2]) -> Option<&'static str> {
    COUNTRIES
        .iter()
        .find(|(c, _)| *c == country)
        .map(|(_, conv)| conv.kind)
}

/// How `conv` writes `unit`; `None` if that is a `ref` or a
/// `name:<lang>`, and the unit has none.
fn value_of<'t>(conv: &Convention, unit: &AdminUnit<'t>) -> Option<&'t str> {
    match conv.form {
        Form::Ref => unit.reference(),
        Form::Localized => {
            let lang = conv.lang?;
            unit.localized_names()
                .find(|(l, _)| *l == lang)
                .map(|(_, name)| name)
        }
        _ => Some(unit.name()),
    }
}

/// The tag that names a place's state or province in OSM, for
/// `address.context.state.osm_tag`.
#[derive(
    Clone, Debug, PartialEq, Eq, deepsize::DeepSizeOf, serde::Deserialize, serde::Serialize,
)]
pub(super) struct OsmTag {
    /// `addr:state` or `addr:province`.
    pub(super) key: String,
    pub(super) value: String,
    /// See [Convention::expected].
    pub(super) expected: bool,
}

/// How OSM's addresses name `unit`, a state or province of `country`,
/// if the table says.
pub(super) fn osm_tag(country: [u8; 2], unit: &AdminUnit) -> Option<OsmTag> {
    let conv = lookup(country, unit).filter(|conv| conv.kind == unit.kind())?;
    Some(OsmTag {
        key: conv.key.tag().to_string(),
        value: value_of(&conv, unit)?.to_string(),
        expected: conv.expected,
    })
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
    /// The convention wants a `name:<lang>`, and the unit has none.
    NoLocalized,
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
            Outcome::NoLocalized => "no_localized",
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
    let Some(to_value) = value_of(&conv, unit) else {
        let outcome = if conv.form == Form::Ref {
            Outcome::NoRef
        } else {
            Outcome::NoLocalized
        };
        return (None, outcome);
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
        let localized = vec![&[][..]; units.len()];
        table_localized(dir, units, &localized)
    }

    /// [table], with each unit's `name:<lang>` as (lang, name).
    fn table_localized(
        dir: &TempDir,
        units: &[(&str, &str, Option<&str>, &[&str])],
        localized: &[&[(&str, &str)]],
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
                localized: localized[i],
                keys: &keys,
                wikidata_id: None,
                iso3166_1: None,
                iso3166_2: None,
                claimed_by: &[],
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
        // Mixed in OSM, so the code, as the wiki says.
        assert_eq!(
            run(&table, ca, StateKey::State, "Quebec"),
            (Some(("addr:province", "QC".into())), Outcome::Rewritten)
        );
        Ok(())
    }

    /// New Brunswick's `name` is bilingual; its addresses use the
    /// English name (#1369).
    #[test]
    fn test_new_brunswick() -> anyhow::Result<()> {
        let dir = TempDir::new()?;
        let bilingual = table_localized(
            &dir,
            &[(
                "admin_level=4",
                "New Brunswick / Nouveau-Brunswick",
                Some("NB"),
                &["new brunswick", "nouveau brunswick", "nb"],
            )],
            &[&[("en", "New Brunswick"), ("fr", "Nouveau-Brunswick")]],
        )?;
        let ca = b"CA";
        let new_brunswick = || Some(("addr:province", "New Brunswick".to_string()));
        assert_eq!(
            run(&bilingual, ca, StateKey::State, "NB"),
            (new_brunswick(), Outcome::Rewritten)
        );
        assert_eq!(
            run(&bilingual, ca, StateKey::Province, "Nouveau-Brunswick"),
            (new_brunswick(), Outcome::Rewritten)
        );
        assert_eq!(
            run(&bilingual, ca, StateKey::Province, "New Brunswick"),
            (new_brunswick(), Outcome::Same)
        );
        let units = bilingual.units_at(0.5, 0.5, &mut AdminLookupStats::default());
        assert_eq!(
            osm_tag(*ca, &units[0]),
            Some(OsmTag {
                key: "addr:province".into(),
                value: "New Brunswick".into(),
                expected: true,
            })
        );

        // Without `name:en`, nothing rather than the bilingual `name`.
        let dir = TempDir::new()?;
        let no_en = table(
            &dir,
            &[(
                "admin_level=4",
                "New Brunswick / Nouveau-Brunswick",
                Some("NB"),
                &["new brunswick", "nb"],
            )],
        )?;
        assert_eq!(
            run(&no_en, ca, StateKey::State, "NB"),
            (None, Outcome::NoLocalized)
        );
        let units = no_en.units_at(0.5, 0.5, &mut AdminLookupStats::default());
        assert_eq!(osm_tag(*ca, &units[0]), None);
        Ok(())
    }

    #[test]
    fn test_osm_tag() -> anyhow::Result<()> {
        let dir = TempDir::new()?;
        let table = table(
            &dir,
            &[
                ("admin_level=4", "Ontario", Some("ON"), &["ontario"]),
                ("admin_level=8", "Toronto", None, &["toronto"]),
            ],
        )?;
        let units = table.units_at(0.5, 0.5, &mut AdminLookupStats::default());
        let find = |name| units.iter().find(|u| u.name() == name).expect("unit");
        let tag = |key: &str, value: &str, expected| {
            Some(OsmTag {
                key: key.into(),
                value: value.into(),
                expected,
            })
        };
        let ontario = find("Ontario");
        assert_eq!(osm_tag(*b"CA", ontario), tag("addr:province", "ON", true));
        assert_eq!(
            osm_tag(*b"JP", ontario),
            tag("addr:province", "Ontario", true)
        );
        assert_eq!(
            osm_tag(*b"IN", ontario),
            tag("addr:state", "Ontario", false)
        );
        // Not in the table; and of another kind than the table's.
        assert_eq!(osm_tag(*b"FR", ontario), None);
        assert_eq!(osm_tag(*b"CA", find("Toronto")), None);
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
        let units = table.units_at(0.5, 0.5, &mut AdminLookupStats::default());
        assert_eq!(osm_tag(*b"AU", &units[0]), None);
        Ok(())
    }

    #[test]
    fn test_table_is_well_formed() {
        // A language exactly for the localized form.
        let well_formed = |conv: &Convention| match conv.form {
            Form::Ref | Form::Name => conv.lang.is_none(),
            Form::Localized => conv.lang.is_some(),
            _ => false,
        };
        for (country, conv) in COUNTRIES {
            assert!(well_formed(conv), "{country:?}");
            assert_eq!(
                COUNTRIES.iter().filter(|(c, _)| c == country).count(),
                1,
                "{country:?} twice"
            );
        }
        for (country, unit, conv) in UNITS {
            assert!(well_formed(conv), "{unit}");
            assert!(
                !COUNTRIES.iter().any(|(c, v)| c == country && v == conv),
                "{unit}: same as for {country:?}"
            );
        }
    }
}
