//! Learns, in the countries whose addresses name a neighbourhood, which
//! `addr:*` key OSM's features use for it and which units it names, for
//! `address.context.neighbourhood`.
//!
//! A Turkish address names its *mahalle* first, a Brazilian one its
//! *bairro*, a Mexican one its *colonia*, a Philippine one its
//! *barangay*. Elsewhere, addresses name no unit below the city, and
//! the context has no neighbourhood. [COUNTRIES] are those whose
//! address format has a line for it in Google's libaddressinput and in
//! OpenCage's address-formatting templates, and Turkey, which neither
//! has but whose addresses do name it.
//!
//! The key differs by country: `addr:neighbourhood` in Turkey, mostly
//! `addr:suburb` elsewhere. So for each of [KEYS], [Neighbourhoods]
//! learns from OSM's features what [CityNames] learns for `addr:city`:
//! which units the values name, and how they spell them. In a country,
//! the key is the one most features there have, except where
//! [FIXED_KEYS] says: in Turkey and Thailand, `addr:district` is a
//! larger unit (the *ilçe*, the *amphoe*), which may be tagged more
//! often than the neighbourhood.

use super::city_names::{CityNames, MIN_FEATURES};
use crate::tables::AdminUnit;

/// The countries whose addresses name a neighbourhood; see the module
/// documentation.
pub(super) const COUNTRIES: [&[u8; 2]; 14] = [
    b"BR", b"CN", b"CO", b"IE", b"IR", b"KR", b"MX", b"MY", b"NZ", b"PH", b"PK", b"TH", b"TR",
    b"ZA",
];

/// The keys that OSM's addresses use for a neighbourhood.
pub(super) const KEYS: [&str; 6] = [
    "addr:neighbourhood",
    "addr:suburb",
    "addr:quarter",
    "addr:district",
    "addr:subdistrict",
    "addr:townland",
];

/// The key of the neighbourhood in countries where the one that most
/// features have may be another unit; see the module documentation.
const FIXED_KEYS: [(&[u8; 2], &str); 2] =
    [(b"TR", "addr:neighbourhood"), (b"TH", "addr:subdistrict")];

/// Whether addresses in `country` name a neighbourhood.
pub(super) fn named_in(country: [u8; 2]) -> bool {
    COUNTRIES.contains(&&country)
}

/// What OSM's features say about the values of each of [KEYS], in
/// [COUNTRIES].
#[derive(Default)]
pub(super) struct Neighbourhoods {
    by_key: [CityNames; KEYS.len()],
}

impl Neighbourhoods {
    /// Counts `value`, the value of `KEYS[key]` of an OSM feature in
    /// `country` that lies in `units`, if addresses there name a
    /// neighbourhood.
    pub(super) fn add(&mut self, country: [u8; 2], key: usize, value: &str, units: &[AdminUnit]) {
        if named_in(country) {
            self.by_key[key].add(country, value, units);
        }
    }

    pub(super) fn merge(self, other: Neighbourhoods) -> Neighbourhoods {
        let mut theirs = other.by_key.into_iter();
        Neighbourhoods {
            by_key: self
                .by_key
                .map(|mine| mine.merge(theirs.next().unwrap_or_default())),
        }
    }

    /// The key for the neighbourhood in `country`, and what was learned
    /// about it: of [KEYS], the one that most OSM features there have,
    /// if at least [MIN_FEATURES] do; the first of [KEYS] on a tie; or
    /// the one of [FIXED_KEYS]. `None` if addresses there name no
    /// neighbourhood.
    pub(super) fn key(&self, country: [u8; 2]) -> Option<(usize, &CityNames)> {
        if !named_in(country) {
            return None;
        }
        if let Some((_, key)) = FIXED_KEYS.iter().find(|(c, _)| **c == country) {
            let i = KEYS.iter().position(|k| k == key)?;
            return Some((i, &self.by_key[i]));
        }
        let values = |names: &CityNames| names.countries.get(&country).map_or(0, |c| c.values);
        let (i, names) = self
            .by_key
            .iter()
            .enumerate()
            .max_by(|(i, a), (j, b)| values(a).cmp(&values(b)).then(j.cmp(i)))?;
        (values(names) >= MIN_FEATURES).then_some((i, names))
    }

    /// Logs, for each of [COUNTRIES], how many OSM features have each
    /// key, and which key it picked.
    pub(super) fn log(&self) {
        for country in COUNTRIES {
            let code = String::from_utf8_lossy(country).into_owned();
            let counts: Vec<String> = KEYS
                .iter()
                .zip(&self.by_key)
                .filter_map(|(key, names)| {
                    let c = names.countries.get(country)?;
                    Some(format!(
                        "{key}:{}:{}",
                        c.values,
                        c.values - c.no_units - c.no_match
                    ))
                })
                .collect();
            let key = self.key(*country).map_or("none", |(i, _)| KEYS[i]);
            let kind = self
                .key(*country)
                .and_then(|(_, names)| names.city_kind(*country))
                .unwrap_or("none");
            log::info!(
                country = code.as_str(),
                key = key,
                kind = kind,
                values_matched = counts.join(",").as_str();
                "admin units: OSM neighbourhoods in {code}"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_key() {
        let mut learned = Neighbourhoods::default();
        // No units around, but the values count.
        for _ in 0..MIN_FEATURES {
            learned.add(*b"TR", 0, "Kızılay Mahallesi", &[]);
            learned.add(*b"BR", 1, "Copacabana", &[]);
            learned.add(*b"DE", 1, "Kreuzberg", &[]);
        }
        // More Turkish features have `addr:district`, the ilçe.
        for _ in 0..2 * MIN_FEATURES {
            learned.add(*b"TR", 3, "Çankaya", &[]);
        }
        learned.add(*b"MX", 1, "Centro", &[]);
        let learned = learned.merge(Neighbourhoods::default());
        assert_eq!(
            learned.key(*b"TR").map(|(i, _)| KEYS[i]),
            Some("addr:neighbourhood")
        );
        assert_eq!(
            learned.key(*b"BR").map(|(i, _)| KEYS[i]),
            Some("addr:suburb")
        );
        // In Thailand, the subdistrict, even without features.
        assert_eq!(
            learned.key(*b"TH").map(|(i, _)| KEYS[i]),
            Some("addr:subdistrict")
        );
        // Too few features, or a country whose addresses name none.
        assert!(learned.key(*b"MX").is_none());
        assert!(learned.key(*b"DE").is_none());
    }
}
