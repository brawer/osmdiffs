//! The `address` column of `conflated.parquet`: the street and house
//! number of an AllThePlaces feature, spelled as OpenStreetMap spells
//! the street. Stage 4 of
//! [brawer/osmdiffs#1158](https://github.com/brawer/osmdiffs/issues/1158);
//! see `docs/notes/2026-12-08-address-splitting.md`.
//!
//! The ATP address is split into street and house number
//! ([split_street_address]), and the street is looked up among the
//! streets of OSM around the feature (the street-name index that
//! `import_osm` builds). The column is filled only when exactly one
//! nearby street has that name; it then holds `addr:street` as the
//! street's `name` in OSM, and `addr:housenumber` as ATP gives it.

use super::evidence::house_number;
use crate::matchers::address::{SplitAddress, split_street_address};
use crate::matchers::street::{StreetWords, same_words, street_key};
use crate::places::Place;
use crate::tables::StreetTable;
use s2::cellid::CellID;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

/// How many cut street names each thread keeps; see [Streets::key].
/// `conflate` works in spatial order, so nearby features ask for the
/// same streets, and a cache this size holds the streets of a few
/// cells. It is cleared when full. A cut name takes about 0.7 KB of
/// heap, so this costs about 3.5 MB per thread. With 200,000 names,
/// the caches of v0.9.8's six threads took about 1.2 GiB of heap.
/// Measured on Brazil Sudeste, the densest region we tried, 5,000
/// names hit 85.5% of lookups against 89.6% for 200,000, at the same
/// speed; below 1,000 names, the hit rate collapses, and without a
/// cache the street lookups take twice as long. See "Memory: the
/// street-name cache" in `docs/notes/2026-12-08-address-splitting.md`.
const KEY_CACHE_SIZE: usize = 5_000;

thread_local! {
    /// The [street_key] of names in the street table, by the address
    /// of the name in the memory-mapped table.
    static KEYS: RefCell<HashMap<usize, Rc<StreetWords>>> = RefCell::new(HashMap::new());
}

/// What became of the address of one ATP feature; see [Streets::lookup].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Lookup {
    /// The feature has no `addr:street`, `addr:street_address` or
    /// `addr:full`.
    NoAddress,
    /// The address names a street corner, not a house number.
    Corner,
    /// No street and house number were found in the address.
    Unsplit,
    /// No street nearby has the name of the address's street.
    NoStreet,
    /// Several streets nearby, with different names, match.
    Ambiguous,
    /// Exactly one street nearby matches: the address as OSM would
    /// tag it.
    Found(Vec<(String, String)>),
}

/// Counts of [Lookup] outcomes, and of how found addresses compare
/// with the address of the matched OSM feature, for the run log.
#[derive(Default)]
pub(super) struct Counts {
    no_address: AtomicU64,
    corner: AtomicU64,
    unsplit: AtomicU64,
    no_street: AtomicU64,
    ambiguous: AtomicU64,
    found: AtomicU64,
    /// Found, and the matched OSM feature has `addr:street` and
    /// `addr:housenumber` that are the same.
    osm_same: AtomicU64,
    /// ... where OSM's `addr:street` differs.
    osm_other_street: AtomicU64,
    /// ... where only OSM's `addr:housenumber` differs.
    osm_other_housenumber: AtomicU64,
}

/// The street-name index, if `import_osm` built one, and counts of
/// what lookups found.
pub(super) struct Streets<'a> {
    table: Option<StreetTable<'a>>,
    counts: Counts,
}

impl<'a> Streets<'a> {
    pub(super) fn new(table: Option<StreetTable<'a>>) -> Self {
        Streets {
            table,
            counts: Counts::default(),
        }
    }

    /// The address of `atp`, spelled as OSM spells the street, and
    /// counts the outcome. `osm_tags` are the tags of the matched OSM
    /// feature, if any, to count whether it agrees.
    pub(super) fn address<'t>(
        &self,
        atp: &Place,
        osm_tags: Option<impl Iterator<Item = (&'t str, &'t str)>>,
    ) -> Option<Vec<(String, String)>> {
        let lookup = self.lookup(atp);
        let c = &self.counts;
        let counter = match &lookup {
            Lookup::NoAddress => &c.no_address,
            Lookup::Corner => &c.corner,
            Lookup::Unsplit => &c.unsplit,
            Lookup::NoStreet => &c.no_street,
            Lookup::Ambiguous => &c.ambiguous,
            Lookup::Found(_) => &c.found,
        };
        counter.fetch_add(1, Ordering::Relaxed);
        let Lookup::Found(tags) = lookup else {
            return None;
        };
        if let Some(osm_tags) = osm_tags
            && let Some(agreement) = compare(&tags, osm_tags)
        {
            let counter = match agreement {
                Agreement::Same => &c.osm_same,
                Agreement::OtherStreet => &c.osm_other_street,
                Agreement::OtherHousenumber => &c.osm_other_housenumber,
            };
            counter.fetch_add(1, Ordering::Relaxed);
        }
        Some(tags)
    }

    /// Looks up the address of `atp`, without counting.
    pub(super) fn lookup(&self, atp: &Place) -> Lookup {
        let (street, housenumber) = match split(atp) {
            Ok(split) => split,
            Err(lookup) => return lookup,
        };
        let Some(table) = &self.table else {
            return Lookup::NoStreet;
        };
        let wanted = street_key(street);
        let cell = CellID(atp.s2_cell_id);
        let mut found: Option<&str> = None;
        for candidate in table.near_cell(cell) {
            if Some(candidate.name) == found {
                continue;
            }
            if !same_words(&wanted, &Self::key(candidate.match_name)) {
                continue;
            }
            if found.is_some() {
                return Lookup::Ambiguous;
            }
            found = Some(candidate.name);
        }
        match found {
            Some(name) => Lookup::Found(vec![
                (
                    "addr:housenumber".to_string(),
                    tidy_housenumber(housenumber),
                ),
                ("addr:street".to_string(), name.to_string()),
            ]),
            None => Lookup::NoStreet,
        }
    }

    /// The [street_key] of `name`, a string in the memory-mapped
    /// table, from this thread's cache.
    fn key(name: &str) -> Rc<StreetWords> {
        KEYS.with_borrow_mut(|keys| {
            let addr = name.as_ptr() as usize;
            if let Some(key) = keys.get(&addr) {
                return key.clone();
            }
            if keys.len() >= KEY_CACHE_SIZE {
                keys.clear();
            }
            let key = Rc::new(street_key(name));
            keys.insert(addr, key.clone());
            key
        })
    }

    /// Logs the counts, as one line of the run log.
    pub(super) fn log_counts(&self) {
        let c = &self.counts;
        let get = |a: &AtomicU64| a.load(Ordering::Relaxed);
        log::info!(
            no_address = get(&c.no_address),
            corner = get(&c.corner),
            unsplit = get(&c.unsplit),
            no_street = get(&c.no_street),
            ambiguous = get(&c.ambiguous),
            found = get(&c.found),
            osm_same = get(&c.osm_same),
            osm_other_street = get(&c.osm_other_street),
            osm_other_housenumber = get(&c.osm_other_housenumber),
            street_index = self.table.is_some();
            "conflate.address: street lookups"
        );
    }
}

/// The street and house number of `atp`: from `addr:street` and
/// `addr:housenumber` if it has both, or else split from
/// `addr:street`, `addr:street_address` or `addr:full`, the first of
/// these that it has. `Err` says why there are none.
fn split(atp: &Place) -> Result<(&str, &str), Lookup> {
    let tag = |key: &str| {
        atp.tags
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.trim())
            .filter(|v| !v.is_empty())
    };
    if let (Some(street), Some(housenumber)) = (tag("addr:street"), tag("addr:housenumber")) {
        // Some spiders give `addr:housenumber` and the whole first line
        // in `addr:street`, such as `Hauptstr. 5` and `5`.
        if let SplitAddress::Street {
            street: s,
            housenumber: h,
        } = split_street_address(street)
            && house_number(h) == house_number(housenumber)
        {
            return Ok((s, housenumber));
        }
        return Ok((street, housenumber));
    }
    let line = tag("addr:street")
        .or_else(|| tag("addr:street_address"))
        .or_else(|| tag("addr:full"))
        .ok_or(Lookup::NoAddress)?;
    match split_street_address(line) {
        SplitAddress::Street {
            street,
            housenumber,
        } => Ok((street, housenumber)),
        SplitAddress::Corner => Err(Lookup::Corner),
        SplitAddress::Unsplit => Err(Lookup::Unsplit),
    }
}

/// `housenumber` without spaces around `-` and `/`, as OSM writes
/// ranges and fractions: `2 - 4` becomes `2-4`, `7 / 9` becomes `7/9`.
/// Other spaces, as in `1 a`, and letter case are kept.
fn tidy_housenumber(housenumber: &str) -> String {
    let mut out = String::with_capacity(housenumber.len());
    for part in housenumber.split_inclusive(['-', '/']) {
        let (body, sep) = match part.strip_suffix(['-', '/']) {
            Some(body) => (body, &part[body.len()..]),
            None => (part, ""),
        };
        let body = if out.is_empty() {
            body
        } else {
            body.trim_start()
        };
        out.push_str(if sep.is_empty() {
            body
        } else {
            body.trim_end()
        });
        out.push_str(sep);
    }
    out.trim().to_string()
}

/// How a found address compares with the matched OSM feature's.
#[derive(Debug, PartialEq, Eq)]
enum Agreement {
    Same,
    OtherStreet,
    OtherHousenumber,
}

/// Compares `found` with `osm`'s `addr:street` and `addr:housenumber`;
/// `None` if OSM lacks either.
fn compare<'t>(
    found: &[(String, String)],
    osm: impl Iterator<Item = (&'t str, &'t str)>,
) -> Option<Agreement> {
    let (mut street, mut housenumber) = (None, None);
    for (k, v) in osm {
        match k {
            "addr:street" => street = Some(v),
            "addr:housenumber" => housenumber = Some(v),
            _ => {}
        }
    }
    let (street, housenumber) = (street?, housenumber?);
    let get = |key: &str| {
        found
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    };
    if get("addr:street") != Some(street) {
        return Some(Agreement::OtherStreet);
    }
    if get("addr:housenumber").and_then(house_number) != house_number(housenumber) {
        return Some(Agreement::OtherHousenumber);
    }
    Some(Agreement::Same)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::STREET_CELL_LEVEL;

    fn place(lat: f64, lng: f64, tags: &[(&str, &str)]) -> Place {
        let coord = geo::Coord { x: lng, y: lat };
        Place::new(
            &coord,
            "test".to_string(),
            crate::matchers::MatchMask::SHOP,
            tags.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            &geo::Point::from(coord).into(),
            crate::utils::UtcTimestamp(
                time::UtcDateTime::from_unix_timestamp(1_770_000_000).unwrap(),
            ),
        )
        .unwrap()
    }

    fn table(dir: &std::path::Path, rows: &[(f64, f64, &str, &str)]) -> StreetTable<'static> {
        let rows: Vec<(u64, String, String)> = rows
            .iter()
            .map(|&(lat, lng, name, match_name)| {
                let cell = CellID::from(s2::latlng::LatLng::from_degrees(lat, lng))
                    .parent(STREET_CELL_LEVEL);
                (cell.0, name.to_string(), match_name.to_string())
            })
            .collect();
        let out = dir.join("streets.table");
        StreetTable::create(rows.into_iter(), dir, &out, 1 << 20).unwrap()
    }

    fn tags(found: &[(&str, &str)]) -> Lookup {
        Lookup::Found(
            found
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        )
    }

    #[test]
    fn test_lookup() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (47.1665, 8.5155);
        let streets = Streets::new(Some(table(
            dir.path(),
            &[
                (lat, lng, "Bahnhofstrasse", "Bahnhofstrasse"),
                (lat, lng, "Industriestrasse", "Industriestrasse"),
                (lat + 0.001, lng, "Industriestrasse", "Industriestrasse"),
                (
                    lat,
                    lng,
                    "Rue de Boujean / Bözingenstrasse",
                    "Rue de Boujean",
                ),
                (lat, lng, "Poststrasse", "Poststrasse"),
                (lat, lng, "Postweg", "Poststrasse"),
                // Too far away.
                (lat + 0.1, lng, "Seestrasse", "Seestrasse"),
            ],
        )));
        let lookup = |t: &[(&str, &str)]| streets.lookup(&place(lat, lng, t));
        assert_eq!(
            lookup(&[("addr:street", "Bahnhofstr. 12")]),
            tags(&[
                ("addr:housenumber", "12"),
                ("addr:street", "Bahnhofstrasse")
            ])
        );
        assert_eq!(
            lookup(&[("addr:street", "Industriestr."), ("addr:housenumber", "3a")]),
            tags(&[
                ("addr:housenumber", "3a"),
                ("addr:street", "Industriestrasse")
            ])
        );
        assert_eq!(
            lookup(&[
                ("addr:street", "Industriestr. 3a"),
                ("addr:housenumber", "3A")
            ]),
            tags(&[
                ("addr:housenumber", "3A"),
                ("addr:street", "Industriestrasse")
            ])
        );
        assert_eq!(
            lookup(&[("addr:street_address", "Rue de Boujean 88")]),
            tags(&[
                ("addr:housenumber", "88"),
                ("addr:street", "Rue de Boujean / Bözingenstrasse")
            ])
        );
        assert_eq!(
            lookup(&[("addr:full", "Poststrasse 1, 6300 Zug")]),
            Lookup::Ambiguous
        );
        assert_eq!(lookup(&[("addr:street", "Seestrasse 4")]), Lookup::NoStreet);
        assert_eq!(
            lookup(&[("addr:street", "Bahnhofstrasse")]),
            Lookup::Unsplit
        );
        assert_eq!(
            lookup(&[("addr:street", "Cnr Bahnhofstrasse & Poststrasse")]),
            Lookup::Corner
        );
        assert_eq!(lookup(&[("name", "Migros")]), Lookup::NoAddress);
    }

    #[test]
    fn test_tidy_housenumber() {
        assert_eq!(tidy_housenumber("2 - 4"), "2-4");
        assert_eq!(tidy_housenumber("7 / 9"), "7/9");
        assert_eq!(tidy_housenumber("15-17"), "15-17");
        assert_eq!(tidy_housenumber("1 a"), "1 a");
        assert_eq!(tidy_housenumber("12B"), "12B");
    }

    #[test]
    fn test_lookup_without_table() {
        let streets = Streets::new(None);
        let p = place(47.0, 8.0, &[("addr:street", "Bahnhofstr. 12")]);
        assert_eq!(streets.lookup(&p), Lookup::NoStreet);
    }

    #[test]
    fn test_address_counts_agreement() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (47.1665, 8.5155);
        let streets = Streets::new(Some(table(
            dir.path(),
            &[(lat, lng, "Bahnhofstrasse", "Bahnhofstrasse")],
        )));
        let p = place(lat, lng, &[("addr:street", "Bahnhofstr. 12")]);
        let osm = |t: &'static [(&'static str, &'static str)]| Some(t.iter().copied());
        streets.address(
            &p,
            osm(&[
                ("addr:street", "Bahnhofstrasse"),
                ("addr:housenumber", "12"),
            ]),
        );
        streets.address(
            &p,
            osm(&[("addr:street", "Poststrasse"), ("addr:housenumber", "12")]),
        );
        streets.address(
            &p,
            osm(&[
                ("addr:street", "Bahnhofstrasse"),
                ("addr:housenumber", "14"),
            ]),
        );
        streets.address(&p, osm(&[("addr:street", "Bahnhofstrasse")]));
        let c = &streets.counts;
        assert_eq!(c.found.load(Ordering::Relaxed), 4);
        assert_eq!(c.osm_same.load(Ordering::Relaxed), 1);
        assert_eq!(c.osm_other_street.load(Ordering::Relaxed), 1);
        assert_eq!(c.osm_other_housenumber.load(Ordering::Relaxed), 1);
    }
}
