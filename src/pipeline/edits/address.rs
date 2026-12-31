//! Edits of `addr:street` and `addr:housenumber`: the address of an
//! OSM feature, from the `address` column of `conflated.parquet`,
//! which spells the street as OSM does. Stage 4 of
//! [brawer/osmdiffs#1158](https://github.com/brawer/osmdiffs/issues/1158);
//! see `docs/notes/2026-12-08-address-splitting.md`.
//!
//! - Only for an OSM feature matched as `same`.
//! - A tag that OSM lacks is pre-approved only if OSM has no address
//!   at all, neither `addr:*` nor `object:*`. A tag whose OSM value
//!   differs, or any tag on a feature that already has some address,
//!   is suggested unapproved, for a mapper to decide in the web app.
//!   A tag that OSM already has, with the same value, is left alone.
//! - Every source with an address must give the same one.
//! - Street furniture, such as post boxes, parcel lockers, vending
//!   machines, fountains or standalone ATMs, gets `object:street` and
//!   `object:housenumber` instead: AllThePlaces gives it the address
//!   of a nearby building, which is what `object:*` means ("Street
//!   furniture" in the note). These are suggested everywhere, but
//!   pre-approved only in Germany, where mappers use `object:*` most;
//!   elsewhere a mapper decides ([Change::unapproved]).
//! - Other features get `addr:street` and `addr:housenumber`, only in
//!   the countries of [COUNTRIES], where a labelled sample showed that
//!   the suggestions are right often enough; see
//!   `docs/notes/2026-12-31-address-suggestion-precision.md`.
//!   Elsewhere, [Gate] counts what would be suggested, by country, for
//!   the run log.
//! - An address without a house number, or with a placeholder such as
//!   `0` or `99999`, is suggested unapproved.

use super::{Change, Reason, Source, Tags};
use crate::pipeline::warning::Warning;
use crate::utils::countries::Country;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// The topic of these edits in `edits.parquet`.
pub(super) const TOPIC: &str = "address";

/// The codes of the warnings in `conflated.parquet` that are about its
/// `address`, which go with the address changes: the street may be on
/// another side of town
/// ([brawer/osmdiffs#1271](https://github.com/brawer/osmdiffs/issues/1271)),
/// or another street of the name
/// ([brawer/osmdiffs#1269](https://github.com/brawer/osmdiffs/issues/1269)).
const ADDRESS_WARNINGS: [&str; 3] = ["direction_differs", "side_conflict", "side_nearby"];

/// Whether `warning`, such as `side_nearby`, is about the address.
pub(super) fn is_address_warning(warning: &Warning) -> bool {
    ADDRESS_WARNINGS.contains(&warning.code.as_str())
}

/// The country, by ISO 3166-1 alpha-2 code, in which `object:street`
/// and `object:housenumber` of street furniture are pre-approved.
const OBJECT_APPROVED_COUNTRY: &str = "DE";

/// The countries, by ISO 3166-1 alpha-2 code, in which we suggest
/// `addr:*` addresses: those where a labelled sample said that the
/// suggestions are right often enough, at least 94%. See
/// `docs/notes/2026-12-31-address-suggestion-precision.md` for why
/// Italy, Brazil and the US aren't on yet.
const COUNTRIES: &[&str] = &["CH", "DE", "FR", "GB"];

/// Keys that make an OSM feature count as having an address. On a
/// feature with any of them, our suggestions are never pre-approved,
/// so that a mapper decides before we overwrite an address or mix
/// ours into it.
const ADDRESS_KEYS: &[&str] = &[
    "addr:street",
    "addr:housenumber",
    "addr:place",
    "addr:full",
    "addr:conscriptionnumber",
    "addr:block_number",
    "object:street",
    "object:housenumber",
    "object:place",
    "object:full",
];

/// Keys of an `address` that locate the building on its street or
/// place. An address with none of them names only a street, as
/// `Rue du Stade` or `VIA PAPA GIOVANNI PAOLO II snc` do, and is
/// suggested unapproved, for a mapper to decide
/// ([brawer/osmdiffs#1203](https://github.com/brawer/osmdiffs/issues/1203)).
const NUMBER_KEYS: &[&str] = &[
    "addr:housenumber",
    "addr:conscriptionnumber",
    "addr:streetnumber",
];

/// `amenity` values of street furniture, which gets `object:*` tags
/// rather than `addr:*`.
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

/// Whether `tags` describe street furniture or a stop, which gets
/// `object:*` tags rather than `addr:*`.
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
    /// Features that would get an `addr:*` address, by country code.
    counts: Mutex<BTreeMap<String, u64>>,
    /// Street furniture that gets `object:*` tags, by whether they are
    /// pre-approved.
    objects: Mutex<[u64; 2]>,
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
            objects: Mutex::new([0; 2]),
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
        let [objects, objects_approved] = *self.objects.lock().expect("address objects lock");
        log::info!(
            would_suggest = total,
            objects = objects + objects_approved,
            objects_approved = objects_approved,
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
    let has_address = ADDRESS_KEYS.iter().any(|k| get(osm, k).is_some());
    let mut furniture = is_furniture(osm);
    let mut found: Option<(&Tags, Country)> = None;
    for source in sources {
        let Some(address) = &source.address else {
            continue;
        };
        furniture |= is_furniture(&source.tags);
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
    let street_only = !NUMBER_KEYS
        .iter()
        .any(|k| get(address, k).is_some_and(|v| !is_placeholder(v)));
    if furniture {
        let approved = code == OBJECT_APPROVED_COUNTRY;
        gate.objects.lock().expect("address objects lock")[usize::from(approved)] += 1;
        return changes(
            osm,
            address,
            "object:",
            !approved || has_address || street_only,
        );
    }
    gate.count(code);
    if !gate.allows(code) {
        return Vec::new();
    }
    changes(osm, address, "addr:", has_address || street_only)
}

/// The changes that set `address`, whose keys start with `addr:`, on
/// `osm`, with keys that start with `prefix` instead. A tag that OSM
/// lacks is unapproved if `unapproved` is; a tag whose OSM value
/// differs always is.
fn changes(osm: &Tags, address: &Tags, prefix: &str, unapproved: bool) -> Vec<Change> {
    // `place`, `conscriptionnumber` and `streetnumber` for addresses in
    // Czechia and Slovakia, and parcel numbers in Hungary.
    [
        "conscriptionnumber",
        "housenumber",
        "place",
        "street",
        "streetnumber",
    ]
    .into_iter()
    .filter_map(|key| {
        let value = get(address, &format!("addr:{key}"))?;
        if key == "housenumber" && is_placeholder(value) {
            return None;
        }
        let key = format!("{prefix}{key}");
        let old = get(osm, &key);
        let (reason, unapproved) = match old {
            None => (Reason::MissingInOsm, unapproved),
            Some(old) if same_value(&key, old, value) => return None,
            Some(_) => (Reason::Differs, true),
        };
        let mut change = Change::new(&key, old, Some(value.to_string()), reason);
        change.unapproved = unapproved;
        Some(change)
    })
    .collect()
}

/// Whether `housenumber` stands for an unknown number rather than a
/// real one: `0`, or four or more nines, as `gov_geodae_fr` writes
/// `99999`. We suggest no house number for these.
fn is_placeholder(housenumber: &str) -> bool {
    let n = housenumber.trim();
    n.chars().all(|c| c == '0') || (n.len() >= 4 && n.chars().all(|c| c == '9'))
}

/// Whether OSM's value `old` of `key` already says `new`. A house
/// number compares without case, and matches any one of several
/// numbers in OSM (`28;30`).
fn same_value(key: &str, old: &str, new: &str) -> bool {
    if key.ends_with("housenumber") {
        old.split(';').any(|n| n.trim().eq_ignore_ascii_case(new))
    } else {
        old == new
    }
}

/// Whether two `address` columns give the same street or place and
/// house number, or parcel number. The street is OSM's spelling in
/// both, so it compares as is; the house numbers compare without case.
fn same_address(a: &Tags, b: &Tags) -> bool {
    get(a, "addr:street") == get(b, "addr:street")
        && get(a, "addr:place") == get(b, "addr:place")
        && get(a, "addr:streetnumber") == get(b, "addr:streetnumber")
        && get(a, "addr:housenumber").map(str::to_lowercase)
            == get(b, "addr:housenumber").map(str::to_lowercase)
        && get(a, "addr:conscriptionnumber") == get(b, "addr:conscriptionnumber")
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

    fn changes_in(
        country: &[u8; 2],
        osm: &[(&str, &str)],
        sources: &[Source],
        gate: &Gate,
    ) -> Vec<Change> {
        let sources: Vec<&Source> = sources.iter().collect();
        let country = Country::from_code(*country);
        address_changes(&tags(osm), &sources, |_| country, gate)
    }

    fn changes(osm: &[(&str, &str)], sources: &[Source], gate: &Gate) -> Vec<(String, String)> {
        changes_in(b"CH", osm, sources, gate)
            .into_iter()
            .map(|c| (c.key, c.new.unwrap()))
            .collect()
    }

    #[test]
    fn test_furniture() {
        let gate = Gate::trusting(&[]);
        let post_box = [("amenity", "post_box")];
        let box_de = source(&post_box, Some(("Hauptstraße", "5")));
        // Pre-approved in Germany, whatever the gate says about `addr:*`.
        let de = changes_in(b"DE", &post_box, std::slice::from_ref(&box_de), &gate);
        assert_eq!(de.len(), 2);
        assert!(de.iter().all(|c| c.approved()));
        assert_eq!(de[1].key, "object:street");
        // Elsewhere, for a mapper to decide.
        let fr = changes_in(b"FR", &post_box, std::slice::from_ref(&box_de), &gate);
        assert_eq!(fr.len(), 2);
        assert!(fr.iter().all(|c| !c.approved()));
        // OSM's kind counts, even if the ATP feature has another.
        let fountain = [("amenity", "fountain")];
        let register = source(&[("historic", "fountain")], Some(("Marktplatz", "1")));
        assert_eq!(
            changes_in(b"DE", &fountain, &[register], &gate)[0].key,
            "object:housenumber"
        );
        // The same `object:street` already there: only the house
        // number, and not pre-approved, since OSM has some address.
        let tagged = [("amenity", "post_box"), ("object:street", "Hauptstraße")];
        let c = changes_in(b"DE", &tagged, std::slice::from_ref(&box_de), &gate);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].key, "object:housenumber");
        assert!(!c[0].approved());
        // An `addr:*` already there: suggested, for a mapper to decide.
        let tagged = [("amenity", "post_box"), ("addr:housenumber", "5")];
        let c = changes_in(b"DE", &tagged, std::slice::from_ref(&box_de), &gate);
        assert_eq!(c.len(), 2);
        assert!(c.iter().all(|c| !c.approved()));
        // Another `object:street`: replaced, but not pre-approved.
        let tagged = [("amenity", "post_box"), ("object:street", "Bahnhofstraße")];
        let c = changes_in(b"DE", &tagged, &[box_de], &gate);
        assert_eq!(c[1].reason, Reason::Differs);
        assert_eq!(c[1].old.as_deref(), Some("Bahnhofstraße"));
        assert!(!c[1].approved());
        assert_eq!(*gate.objects.lock().unwrap(), [1, 5]);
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
        // The same address already there: nothing. House numbers
        // compare without case, and any one of several counts.
        for (number, expected) in [("12a", 0), ("10; 12a", 0), ("12", 1)] {
            let mut osm = vec![("shop", "supermarket"), ("addr:street", "Bahnhofstrasse")];
            osm.push(("addr:housenumber", number));
            let a = source(&shop, Some(("Bahnhofstrasse", "12A")));
            assert_eq!(changes(&osm, &[a], &gate).len(), expected, "{number}");
        }
        // Complete a partial address, but leave it to a mapper.
        let osm = [("shop", "supermarket"), ("addr:housenumber", "12")];
        let c = changes_in(b"CH", &osm, std::slice::from_ref(&migros), &gate);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].key, "addr:street");
        assert!(!c[0].approved());
        // Another value in OSM: suggested, but never pre-approved.
        let osm = [("shop", "supermarket"), ("addr:housenumber", "10")];
        let c = changes_in(b"CH", &osm, std::slice::from_ref(&migros), &gate);
        assert_eq!(c[0].reason, Reason::Differs);
        assert_eq!(c[0].old.as_deref(), Some("10"));
        assert!(c.iter().all(|c| !c.approved()));
        // `object:*` for street furniture; see [test_furniture].
        let post_box = [("amenity", "post_box")];
        let swiss_post = source(&post_box, Some(("Bahnhofstrasse", "12")));
        assert_eq!(
            changes(&post_box, &[swiss_post], &gate),
            vec![
                ("object:housenumber".to_string(), "12".to_string()),
                ("object:street".to_string(), "Bahnhofstrasse".to_string()),
            ]
        );
        // Only a street, as from `Rue du Stade`: suggested, but left
        // to a mapper.
        let mut stade = source(&shop, None);
        stade.address = Some(tags(&[("addr:street", "Rue du Stade")]));
        let c = changes_in(b"CH", &shop, &[stade], &gate);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].key, "addr:street");
        assert!(!c[0].approved());
        // A placeholder number: only the street, left to a mapper.
        for number in ["0", "99999"] {
            let a = source(&shop, Some(("Bahnhofstrasse", number)));
            let c = changes_in(b"CH", &shop, &[a], &gate);
            assert_eq!(c.len(), 1, "{number}");
            assert_eq!(c[0].key, "addr:street");
            assert!(!c[0].approved());
        }
        assert!(!is_placeholder("999"));
        assert!(!is_placeholder("10"));
        // Sources must agree.
        let other = source(&shop, Some(("Bahnhofstrasse", "14")));
        assert!(changes(&shop, &[migros.clone(), other], &gate).is_empty());
        let same = source(&shop, Some(("Bahnhofstrasse", "12")));
        assert_eq!(changes(&shop, &[migros.clone(), same], &gate).len(), 2);
        // A source without an address doesn't count.
        let none = source(&shop, None);
        assert_eq!(changes(&shop, &[none, migros.clone()], &gate).len(), 2);
        // A Czech village address, with its place and conscription
        // number; see `czech.rs`.
        let gate = Gate::trusting(&["CZ"]);
        let mut coop = source(&shop, None);
        coop.address = Some(tags(&[
            ("addr:conscriptionnumber", "133"),
            ("addr:housenumber", "133"),
            ("addr:place", "Stankovany"),
        ]));
        let c: Vec<(String, String)> = changes_in(b"CZ", &shop, &[coop], &gate)
            .into_iter()
            .map(|c| (c.key, c.new.unwrap()))
            .collect();
        assert_eq!(
            c,
            vec![
                ("addr:conscriptionnumber".to_string(), "133".to_string()),
                ("addr:housenumber".to_string(), "133".to_string()),
                ("addr:place".to_string(), "Stankovany".to_string()),
            ]
        );
    }

    #[test]
    fn test_gate() {
        let shop = [("shop", "supermarket")];
        let migros = source(&shop, Some(("Bahnhofstrasse", "12")));
        let off = Gate::trusting(&[]);
        assert!(changes(&shop, std::slice::from_ref(&migros), &off).is_empty());
        assert_eq!(off.counts.lock().unwrap().get("CH"), Some(&1));
        let on = Gate::new();
        assert!(on.allows("DE") && on.allows("CH") && !on.allows("US"));
    }
}
