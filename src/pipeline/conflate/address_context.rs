//! The spatial context of a feature's address, for `address.context` in
//! `conflated.parquet`: what a formatter needs to write the address
//! even where the feature's own `addr:*` tags leave it out, such as the
//! city when there is no `addr:city`.
//!
//! For now, that is the country's code and the city's names. The city
//! is the most local unit around the feature that OSM's own features
//! name as their `addr:city` at least half of the time (see
//! [CityNames::city_unit]); so Berlin, not its district Neukölln.
//!
//! Its names are given in the languages that are official where it
//! lies, plus a Latin version where OSM has one. Instead of a table of
//! official languages by country, those are read off OSM's names: a
//! language is official if the country's `name` is, or holds, its
//! `name:xx`. `Schweiz/Suisse/Svizzera/Svizra` gives `de`, `fr`, `it`
//! and `rm`, and `日本` gives `ja`. Of these, the city gets the
//! languages whose `name:xx` is, or is part of, its own `name`:
//! `Biel/Bienne` gives `de` and `fr`, but `Zürich` only `de`, although
//! OSM also has `name:fr=Zurich`, since that is an exonym. Then, for
//! each language `xx` it has, a name in `xx-Latn`, if OSM has one:
//! `name:ja_rm`, which `import_osm` keeps as `ja-Latn`, for Japan.

use super::city_names::CityNames;
use crate::tables::AdminUnit;

/// The country's `admin_level`.
const COUNTRY_LEVEL: &str = "admin_level=2";

/// The language tag of a name whose language we can't tell.
const UNDETERMINED: &str = "und";

/// The `address.context` of a row.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, deepsize::DeepSizeOf, serde::Deserialize, serde::Serialize,
)]
pub(super) struct AddressContext {
    /// The ISO 3166-1 code of the country, such as `CH`.
    pub(super) country_code: Option<String>,
    /// The city's names, as `(BCP 47 language tag, name)`; empty if
    /// there is no city. See the module documentation.
    pub(super) city_names: Vec<(String, String)>,
}

impl AddressContext {
    /// The context of a point in the country `country_code` (if any),
    /// where the admin-unit table found `units`. `None` if neither the
    /// country nor a city is known.
    pub(super) fn new(
        country_code: Option<&str>,
        units: &[AdminUnit],
        cities: Option<&CityNames>,
    ) -> Option<AddressContext> {
        let city_names = cities
            .and_then(|c| c.city_unit(units))
            .map(|city| {
                let languages = units
                    .iter()
                    .find(|u| u.kind() == COUNTRY_LEVEL)
                    .map(|c| official_languages(c.name(), c.localized_names()))
                    .unwrap_or_default();
                city_names(
                    city.name(),
                    &city.localized_names().collect::<Vec<_>>(),
                    &languages,
                )
            })
            .unwrap_or_default();
        if country_code.is_none() && city_names.is_empty() {
            return None;
        }
        Some(AddressContext {
            country_code: country_code.map(String::from),
            city_names,
        })
    }
}

/// The parts of a multilingual name, such as `Biel` and `Bienne` for
/// `Biel/Bienne`, or `Bolzano` and `Bozen` for `Bolzano - Bozen`, and
/// the name itself.
fn name_parts(name: &str) -> Vec<&str> {
    let mut parts = vec![name.trim()];
    for part in name.split(['/', ';']).flat_map(|p| p.split(" - ")) {
        let part = part.trim();
        if !part.is_empty() && !parts.contains(&part) {
            parts.push(part);
        }
    }
    parts
}

/// The official languages of a country whose `name` is `name`, and
/// whose names in single languages are `localized`: those whose name
/// is, or is a part of, `name`. See the module documentation.
fn official_languages<'a>(
    name: &str,
    localized: impl Iterator<Item = (&'a str, &'a str)>,
) -> Vec<&'a str> {
    let parts = name_parts(name);
    let mut languages = Vec::new();
    for (lang, value) in localized {
        if parts.contains(&value.trim()) && !languages.contains(&lang) {
            languages.push(lang);
        }
    }
    languages
}

/// The names of a city whose `name` is `name`, and whose names in
/// single languages are `localized`, in the `languages` that are
/// official there, plus their Latin versions; see the module
/// documentation. A `name` that is in none of them is given in the
/// only official language, or else as [UNDETERMINED].
fn city_names(name: &str, localized: &[(&str, &str)], languages: &[&str]) -> Vec<(String, String)> {
    let parts = name_parts(name);
    let mut out: Vec<(String, String)> = Vec::new();
    for lang in languages {
        if let Some((_, value)) = localized
            .iter()
            .find(|(l, v)| l == lang && parts.contains(&v.trim()))
        {
            out.push((lang.to_string(), value.to_string()));
        }
    }
    if out.is_empty() && !name.trim().is_empty() {
        let lang = match languages {
            [lang] => lang,
            _ => UNDETERMINED,
        };
        out.push((lang.to_string(), name.trim().to_string()));
    }
    let latin: Vec<(String, String)> = out
        .iter()
        .filter_map(|(lang, _)| {
            let tag = format!("{lang}-Latn");
            let (_, value) = localized.iter().find(|(l, _)| *l == tag)?;
            Some((tag, value.to_string()))
        })
        .collect();
    for (tag, value) in latin {
        if !out.iter().any(|(l, _)| *l == tag) {
            out.push((tag, value));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(l, n)| (l.to_string(), n.to_string()))
            .collect()
    }

    #[test]
    fn test_name_parts() {
        assert_eq!(name_parts("Zürich"), ["Zürich"]);
        assert_eq!(name_parts("Biel/Bienne"), ["Biel/Bienne", "Biel", "Bienne"]);
        assert_eq!(
            name_parts("Bolzano - Bozen"),
            ["Bolzano - Bozen", "Bolzano", "Bozen"]
        );
        assert_eq!(
            name_parts("België / Belgique / Belgien"),
            [
                "België / Belgique / Belgien",
                "België",
                "Belgique",
                "Belgien"
            ]
        );
    }

    #[test]
    fn test_official_languages() {
        let ch = [
            ("de", "Schweiz"),
            ("en", "Switzerland"),
            ("fr", "Suisse"),
            ("it", "Svizzera"),
            ("rm", "Svizra"),
        ];
        assert_eq!(
            official_languages("Schweiz/Suisse/Svizzera/Svizra", ch.into_iter()),
            ["de", "fr", "it", "rm"]
        );
        let jp = [("en", "Japan"), ("ja", "日本"), ("ja-Latn", "Nippon")];
        assert_eq!(official_languages("日本", jp.into_iter()), ["ja"]);
        let de = [("de", "Deutschland"), ("en", "Germany")];
        assert_eq!(official_languages("Deutschland", de.into_iter()), ["de"]);
    }

    #[test]
    fn test_city_names() {
        let ch = ["de", "fr", "it", "rm"];
        // An exonym, such as `name:fr=Zurich`, is no official name.
        let zurich = [("de", "Zürich"), ("fr", "Zurich"), ("it", "Zurigo")];
        assert_eq!(
            city_names("Zürich", &zurich, &ch),
            names(&[("de", "Zürich")])
        );
        let biel = [("de", "Biel"), ("fr", "Bienne"), ("it", "Bienna")];
        assert_eq!(
            city_names("Biel/Bienne", &biel, &ch),
            names(&[("de", "Biel"), ("fr", "Bienne")])
        );
        // Without names in single languages, in a country with several.
        assert_eq!(city_names("Sedrun", &[], &ch), names(&[("und", "Sedrun")]));
        // ... and in a country with one.
        assert_eq!(
            city_names("Wolfsburg", &[("en", "Wolfsburg")], &["de"]),
            names(&[("de", "Wolfsburg")])
        );
        // Berlin is `Berlin` in English too, but English isn't official.
        assert_eq!(
            city_names("Berlin", &[("de", "Berlin"), ("en", "Berlin")], &["de"]),
            names(&[("de", "Berlin")])
        );
        // A Latin version, where the official names aren't Latin.
        let chiyoda = [
            ("en", "Chiyoda"),
            ("ja", "千代田区"),
            ("ja-Latn", "Chiyoda-ku"),
        ];
        assert_eq!(
            city_names("千代田区", &chiyoda, &["ja"]),
            names(&[("ja", "千代田区"), ("ja-Latn", "Chiyoda-ku")])
        );
        // Without a country, the name has no language.
        assert_eq!(
            city_names("Zürich", &zurich, &[]),
            names(&[("und", "Zürich")])
        );
    }
}
