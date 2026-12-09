//! Edits of `addr:street` and `addr:housenumber`: the address of an
//! OSM feature that has none, from the `address` column of
//! `conflated.parquet`, which spells the street as OSM does. Stage 4 of
//! [brawer/osmdiffs#1158](https://github.com/brawer/osmdiffs/issues/1158);
//! see `docs/notes/2026-12-08-address-splitting.md`.
//!
//! - Only for an OSM feature matched as `same`, and only if it has no
//!   address at all: we never overwrite or complete an address.
//! - Not for street furniture, such as post boxes, parcel lockers,
//!   vending machines or standalone ATMs, whose address in AllThePlaces
//!   is that of a nearby building ("Street furniture" in the note).
//! - Every source with an address must give the same one.
//! - Only in the countries of [COUNTRIES], which is empty until a
//!   labelled sample shows that a country's suggestions are right
//!   often enough. Until then, [Gate] counts what would be suggested,
//!   by country, for the run log.

use super::{Change, Reason, Source, Tags};
use crate::utils::countries::Country;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// The topic of these edits in `edits.parquet`.
pub(super) const TOPIC: &str = "address";

/// The countries, by ISO 3166-1 alpha-2 code, in which we suggest
/// addresses. Empty until a labelled sample per country says that the
/// suggestions are right often enough.
const COUNTRIES: &[&str] = &[];

/// Keys that make an OSM feature count as having an address. A
/// feature with any of them gets no suggestion, so that we never
/// overwrite an address or mix ours into it.
const ADDRESS_KEYS: &[&str] = &[
    "addr:street",
    "addr:housenumber",
    "addr:place",
    "addr:full",
    "addr:conscriptionnumber",
    "addr:block_number",
];

/// `amenity` values of street furniture, which gets no address.
const FURNITURE_AMENITIES: &[&str] = &[
    "atm",
    "bench",
    "bicycle_parking",
    "bicycle_rental",
    "charging_station",
    "drinking_water",
    "fountain",
    "letter_box",
    "parcel_locker",
    "post_box",
    "recycling",
    "telephone",
    "ticket_validator",
    "vending_machine",
    "waste_basket",
];

/// Whether the rules need `key`, on either side, to decide these
/// edits. `amenity` is a rule key anyway.
pub(super) fn is_address_key(key: &str) -> bool {
    ADDRESS_KEYS.contains(&key) || key == "highway" || key == "public_transport"
}

fn get<'a>(tags: &'a Tags, key: &str) -> Option<&'a str> {
    tags.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// Whether `tags` describe street furniture or a stop, which gets no
/// address.
fn is_furniture(tags: &Tags) -> bool {
    get(tags, "amenity").is_some_and(|a| FURNITURE_AMENITIES.contains(&a))
        || get(tags, "highway") == Some("bus_stop")
        || get(tags, "public_transport") == Some("platform")
}

/// Where address suggestions are on, and how many there would be in
/// each country, for the run log.
#[derive(Debug, Default)]
pub(crate) struct Gate {
    countries: Vec<String>,
    /// Features that would get an address, by country code, and
    /// whether the country is on.
    counts: Mutex<BTreeMap<String, u64>>,
}

impl Gate {
    /// The gate of production runs, with the countries of [COUNTRIES].
    pub(crate) fn new() -> Gate {
        Gate::trusting(COUNTRIES)
    }

    /// A gate that suggests addresses in `countries`.
    pub(crate) fn trusting(countries: &[&str]) -> Gate {
        Gate {
            countries: countries.iter().map(|c| c.to_string()).collect(),
            counts: Mutex::new(BTreeMap::new()),
        }
    }

    fn allows(&self, country: &str) -> bool {
        self.countries.iter().any(|c| c == country)
    }

    fn count(&self, country: &str) {
        *self
            .counts
            .lock()
            .expect("address counts lock")
            .entry(country.to_string())
            .or_default() += 1;
    }

    /// Logs how many features would get an address, in all countries
    /// and in the five with the most, and how many do.
    pub(crate) fn log_counts(&self) {
        let counts = self.counts.lock().expect("address counts lock");
        let total: u64 = counts.values().sum();
        let suggested: u64 = counts
            .iter()
            .filter(|(c, _)| self.allows(c))
            .map(|(_, n)| n)
            .sum();
        let mut top: Vec<(&String, &u64)> = counts.iter().collect();
        top.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let top = top
            .iter()
            .take(5)
            .map(|(c, n)| format!("{c}:{n}"))
            .collect::<Vec<_>>()
            .join(",");
        log::info!(
            would_suggest = total,
            suggested = suggested,
            countries = self.countries.join(",").as_str(),
            top_countries = top.as_str();
            "make_edits: address suggestions"
        );
    }
}

/// The address to give `osm`, from the `same` sources that have one,
/// if they agree. `country` gives each source's country.
pub(super) fn address_changes(
    osm: &Tags,
    sources: &[&Source],
    country: impl Fn(&Source) -> Option<Country>,
    gate: &Gate,
) -> Vec<Change> {
    if ADDRESS_KEYS.iter().any(|k| get(osm, k).is_some()) || is_furniture(osm) {
        return Vec::new();
    }
    let mut found: Option<(&Tags, Country)> = None;
    for source in sources {
        let Some(address) = &source.address else {
            continue;
        };
        if is_furniture(&source.tags) {
            return Vec::new();
        }
        let Some(c) = country(source) else {
            continue;
        };
        match found {
            None => found = Some((address, c)),
            Some((a, _)) if !same_address(a, address) => return Vec::new(),
            Some(_) => {}
        }
    }
    let Some((address, country)) = found else {
        return Vec::new();
    };
    let code = country.code();
    gate.count(code);
    if !gate.allows(code) {
        return Vec::new();
    }
    ["addr:housenumber", "addr:street"]
        .into_iter()
        .filter_map(|key| {
            let value = get(address, key)?;
            Some(Change::new(
                key,
                None,
                Some(value.to_string()),
                Reason::MissingInOsm,
            ))
        })
        .collect()
}

/// Whether two `address` columns give the same street and house
/// number. The street is OSM's spelling in both, so it compares as is;
/// the house numbers compare without case.
fn same_address(a: &Tags, b: &Tags) -> bool {
    get(a, "addr:street") == get(b, "addr:street")
        && get(a, "addr:housenumber").map(str::to_lowercase)
            == get(b, "addr:housenumber").map(str::to_lowercase)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(t: &[(&str, &str)]) -> Tags {
        t.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn source(t: &[(&str, &str)], address: Option<(&str, &str)>) -> Source {
        Source {
            spider: "migros_ch".to_string(),
            relation: "same".to_string(),
            tags: tags(t),
            address: address.map(|(street, number)| {
                tags(&[("addr:housenumber", number), ("addr:street", street)])
            }),
            ..Source::default()
        }
    }

    fn changes(osm: &[(&str, &str)], sources: &[Source], gate: &Gate) -> Vec<(String, String)> {
        let sources: Vec<&Source> = sources.iter().collect();
        let ch = Country::from_code(*b"CH");
        address_changes(&tags(osm), &sources, |_| ch, gate)
            .into_iter()
            .map(|c| (c.key, c.new.unwrap()))
            .collect()
    }

    #[test]
    fn test_address_changes() {
        let gate = Gate::trusting(&["CH"]);
        let shop = [("shop", "supermarket")];
        let migros = source(&shop, Some(("Bahnhofstrasse", "12")));
        assert_eq!(
            changes(&shop, std::slice::from_ref(&migros), &gate),
            vec![
                ("addr:housenumber".to_string(), "12".to_string()),
                ("addr:street".to_string(), "Bahnhofstrasse".to_string()),
            ]
        );
        // Never touch an existing address, even a partial one.
        let osm = [("shop", "supermarket"), ("addr:housenumber", "12")];
        assert!(changes(&osm, std::slice::from_ref(&migros), &gate).is_empty());
        // Not for street furniture.
        let post_box = [("amenity", "post_box")];
        let swiss_post = source(&post_box, Some(("Bahnhofstrasse", "12")));
        assert!(changes(&post_box, &[swiss_post], &gate).is_empty());
        // Sources must agree.
        let other = source(&shop, Some(("Bahnhofstrasse", "14")));
        assert!(changes(&shop, &[migros.clone(), other], &gate).is_empty());
        let same = source(&shop, Some(("Bahnhofstrasse", "12")));
        assert_eq!(changes(&shop, &[migros.clone(), same], &gate).len(), 2);
        // A source without an address doesn't count.
        let none = source(&shop, None);
        assert_eq!(changes(&shop, &[none, migros.clone()], &gate).len(), 2);
    }

    #[test]
    fn test_gate() {
        let shop = [("shop", "supermarket")];
        let migros = source(&shop, Some(("Bahnhofstrasse", "12")));
        let off = Gate::trusting(&[]);
        assert!(changes(&shop, std::slice::from_ref(&migros), &off).is_empty());
        assert_eq!(off.counts.lock().unwrap().get("CH"), Some(&1));
        assert!(Gate::new().countries.is_empty());
    }
}
