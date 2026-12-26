//! Learns from OSM's features which postcode is used where, for
//! `address.context.postcode`; see "Postcode" in
//! `docs/notes/2026-12-26-address-context.md`.
//!
//! Few countries map postcode areas as boundaries in OSM, but many
//! features have `addr:postcode`. So [Postcodes] counts, for every OSM
//! feature with a postcode in a format of its country
//! ([osm_postcode]), the postcode in the S2 cell at [LEAF_LEVEL] around
//! it. At a location, [Postcodes::at] looks at the cells around it,
//! from about 150 m to about 1.2 km ([LEVELS]), and takes the first one
//! with at least [MIN_FEATURES] postcodes. Its postcode is the one that
//! at least [MAJORITY] of them have; if none has, the feature's own
//! `addr:postcode` picks one of them, as for the city near a border;
//! otherwise there is none.
//!
//! Postcode areas are large in most countries, a few kilometres in
//! Switzerland or Germany, but in some a postcode is a street, a block
//! or even a building: a British postcode has about 15 addresses, a
//! Dutch one a side of a street, an Irish Eircode a single address. A
//! neighbouring feature's postcode is then likely wrong. Rather than
//! keep a table of such countries, [Postcodes] measures each country's
//! *agreement*: among the cells at [AGREEMENT_LEVEL] (about 600 m) with
//! at least two postcodes, the share of features whose postcode is the
//! most common one of their cell. A country gets postcodes only if its
//! agreement is at least [MIN_AGREEMENT], over at least
//! [MIN_COUNTRY_FEATURES] features.
//!
//! Whether OSM's addresses in a country usually have `addr:postcode`
//! at all is learned too: it is *expected* if at least
//! [EXPECTED_SHARE] of the OSM features with `addr:housenumber` there
//! have one, over at least [MIN_COUNTRY_FEATURES]. So the web app can
//! offer a postcode field where no postcode was found, as in Britain.
//!
//! A postcode is the same in every language, so unlike the city it has
//! no names. Its value is the canonical form of [osm_postcode], as OSM
//! writes it: `8001`, `1234 AB`, `20765-000`. In the United States and
//! Puerto Rico, a ZIP+4 code counts as its five-digit ZIP code, the
//! area that addresses name.

use crate::matchers::address::osm_postcode;
use s2::cellid::CellID;
use std::collections::HashMap;

/// The S2 level at which postcodes are counted, about 150 m.
const LEAF_LEVEL: u64 = 16;

/// The levels of the cells that [Postcodes::at] looks at, from the most
/// local, about 150 m, 300 m, 600 m and 1.2 km.
const LEVELS: [u64; 4] = [16, 15, 14, 13];

/// A cell gives a postcode only if at least this many OSM features with
/// a postcode lie in it.
const MIN_FEATURES: u32 = 3;

/// The postcode of a cell is one that at least this share of its
/// features have.
const MAJORITY: f64 = 0.75;

/// The S2 level of the cells over which a country's agreement is
/// measured, about 600 m.
const AGREEMENT_LEVEL: u64 = 14;

/// A country gets postcodes only if its agreement is at least this.
const MIN_AGREEMENT: f64 = 0.8;

/// ... over at least this many features, in cells with two or more.
const MIN_COUNTRY_FEATURES: u64 = 100;

/// OSM expects `addr:postcode` in a country if at least this share of
/// its features with `addr:housenumber` have one.
const EXPECTED_SHARE: f64 = 0.5;

/// The longest postcode that is learned, in bytes. The longest of
/// [osm_postcode]'s formats has ten, `12345-6789`, which is learned as
/// `12345`.
const MAX_LEN: usize = 12;

/// A postcode in [MAX_LEN] bytes, padded with zeros.
type Code = [u8; MAX_LEN];

/// What OSM's features say about postcodes; see the module
/// documentation.
#[derive(Default)]
pub(super) struct Postcodes {
    /// While learning: how many features in a cell at [LEAF_LEVEL], in
    /// a country, have a postcode.
    counts: HashMap<(u64, [u8; 2], Code), u32>,
    /// After [Postcodes::finish]: the same, sorted.
    cells: Vec<(u64, [u8; 2], Code, u32)>,
    /// After [Postcodes::finish]: what was measured in each country.
    countries: HashMap<[u8; 2], Country>,
    /// Values of `addr:postcode` that have none of the formats of their
    /// country, or are of a country whose formats we don't know.
    unparsed: u64,
}

/// What [Postcodes] measured in a country.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Country {
    /// OSM features with `addr:housenumber`.
    addresses: u64,
    /// ... of which have `addr:postcode`.
    addresses_with_postcode: u64,
    /// OSM features with a postcode.
    features: u64,
    /// ... of which lie in a cell at [AGREEMENT_LEVEL] with another one.
    shared: u64,
    /// ... of which have the most common postcode of that cell.
    agreeing: u64,
}

impl Country {
    /// The share of features that agree with their cell; `None` if
    /// there are too few to tell.
    fn agreement(&self) -> Option<f64> {
        (self.shared >= MIN_COUNTRY_FEATURES).then(|| self.agreeing as f64 / self.shared as f64)
    }

    /// Whether the country gets postcodes.
    fn has_postcodes(&self) -> bool {
        self.agreement().is_some_and(|a| a >= MIN_AGREEMENT)
    }

    /// Whether OSM's addresses in the country usually have
    /// `addr:postcode`; `None` if there are too few to tell.
    fn expected(&self) -> Option<bool> {
        (self.addresses >= MIN_COUNTRY_FEATURES).then_some(
            self.addresses_with_postcode as f64 >= EXPECTED_SHARE * self.addresses as f64,
        )
    }
}

/// The postcode of a place, for `address.context.postcode`.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, deepsize::DeepSizeOf, serde::Deserialize, serde::Serialize,
)]
pub(super) struct Postcode {
    /// As OSM writes it in `addr:postcode`, such as `8001`, if found.
    pub(super) value: Option<String>,
    /// Whether OSM's addresses in the country usually have
    /// `addr:postcode`.
    pub(super) expected: bool,
}

/// `value` as the postcode of an area in the country `country`: its
/// canonical form ([osm_postcode]), as a ZIP code without its four
/// extra digits in the United States and Puerto Rico. `None` if it has
/// none of the country's formats.
pub(super) fn area_postcode(value: &str, country: &str) -> Option<String> {
    let mut postcode = osm_postcode(value, country)?;
    if matches!(country, "US" | "PR") {
        postcode.truncate(5);
    }
    Some(postcode)
}

fn pack(postcode: &str) -> Option<Code> {
    let bytes = postcode.as_bytes();
    if bytes.is_empty() || bytes.len() > MAX_LEN {
        return None;
    }
    let mut code = [0; MAX_LEN];
    code[..bytes.len()].copy_from_slice(bytes);
    Some(code)
}

fn unpack(code: &Code) -> &str {
    let len = code.iter().position(|b| *b == 0).unwrap_or(MAX_LEN);
    std::str::from_utf8(&code[..len]).unwrap_or_default()
}

fn leaf(lat: f64, lng: f64) -> CellID {
    CellID::from(s2::latlng::LatLng::from_degrees(lat, lng)).parent(LEAF_LEVEL)
}

impl Postcodes {
    /// Counts an OSM feature with `addr:housenumber` in `country`, and
    /// whether it has `addr:postcode`.
    pub(super) fn add_address(&mut self, country: [u8; 2], has_postcode: bool) {
        let c = self.countries.entry(country).or_default();
        c.addresses += 1;
        c.addresses_with_postcode += u64::from(has_postcode);
    }

    /// Counts `value`, the `addr:postcode` of an OSM feature at `lat`,
    /// `lng` in `country`.
    pub(super) fn add(&mut self, country: [u8; 2], value: &str, lat: f64, lng: f64) {
        let code = std::str::from_utf8(&country).unwrap_or_default();
        let Some(postcode) = area_postcode(value, code).as_deref().and_then(pack) else {
            self.unparsed += 1;
            return;
        };
        *self
            .counts
            .entry((leaf(lat, lng).0, country, postcode))
            .or_default() += 1;
    }

    pub(super) fn merge(mut self, other: Postcodes) -> Postcodes {
        if self.counts.len() < other.counts.len() {
            return other.merge(self);
        }
        for (key, n) in other.counts {
            *self.counts.entry(key).or_default() += n;
        }
        for (country, c) in other.countries {
            let mine = self.countries.entry(country).or_default();
            mine.addresses += c.addresses;
            mine.addresses_with_postcode += c.addresses_with_postcode;
        }
        self.unparsed += other.unparsed;
        self
    }

    /// Sorts what was counted, and measures each country's agreement.
    pub(super) fn finish(mut self) -> Postcodes {
        let mut cells: Vec<(u64, [u8; 2], Code, u32)> = self
            .counts
            .drain()
            .map(|((cell, country, code), n)| (cell, country, code, n))
            .collect();
        cells.sort_unstable();
        let mut countries = std::mem::take(&mut self.countries);
        // The cells at the agreement level, by country.
        let mut groups: HashMap<(u64, [u8; 2]), HashMap<Code, u64>> = HashMap::new();
        for (cell, country, code, n) in &cells {
            countries.entry(*country).or_default().features += u64::from(*n);
            let parent = CellID(*cell).parent(AGREEMENT_LEVEL).0;
            *groups
                .entry((parent, *country))
                .or_default()
                .entry(*code)
                .or_default() += u64::from(*n);
        }
        for ((_, country), codes) in groups {
            let total: u64 = codes.values().sum();
            if total < 2 {
                continue;
            }
            let c = countries.entry(country).or_default();
            c.shared += total;
            c.agreeing += codes.values().max().copied().unwrap_or_default();
        }
        Postcodes {
            counts: HashMap::new(),
            cells,
            countries,
            unparsed: self.unparsed,
        }
    }

    /// The postcode at `lat`, `lng` in the country with the ISO 3166-1
    /// code `country`: whether OSM expects one there, and its value, if
    /// need be the one that `hint`, the feature's own `addr:postcode`,
    /// names; see the module documentation. `None` if too few OSM
    /// addresses there tell whether one is expected.
    pub(super) fn at(
        &self,
        lat: f64,
        lng: f64,
        country: &str,
        hint: Option<&str>,
    ) -> Option<Postcode> {
        let country_bytes: [u8; 2] = country.as_bytes().try_into().ok()?;
        let c = self.countries.get(&country_bytes)?;
        let expected = c.expected()?;
        let value = c
            .has_postcodes()
            .then(|| self.value(lat, lng, country, country_bytes, hint))
            .flatten();
        Some(Postcode { value, expected })
    }

    /// The postcode at `lat`, `lng`; see [Postcodes::at].
    fn value(
        &self,
        lat: f64,
        lng: f64,
        country: &str,
        country_bytes: [u8; 2],
        hint: Option<&str>,
    ) -> Option<String> {
        let leaf = leaf(lat, lng);
        for level in LEVELS {
            let cell = leaf.parent(level);
            let (lo, hi) = (cell.range_min().0, cell.range_max().0);
            let start = self.cells.partition_point(|(c, ..)| *c < lo);
            let mut codes: Vec<(&Code, u32)> = Vec::new();
            for (_, _, code, n) in self.cells[start..]
                .iter()
                .take_while(|(c, ..)| *c <= hi)
                .filter(|(_, c, ..)| *c == country_bytes)
            {
                match codes.iter_mut().find(|(k, _)| *k == code) {
                    Some((_, count)) => *count += n,
                    None => codes.push((code, *n)),
                }
            }
            let total: u32 = codes.iter().map(|(_, n)| n).sum();
            if total < MIN_FEATURES {
                continue;
            }
            let (top, n) = codes
                .iter()
                .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0)))?;
            if f64::from(*n) >= MAJORITY * f64::from(total) {
                return Some(unpack(top).to_string());
            }
            let hint = hint.and_then(|h| area_postcode(h, country))?;
            return codes
                .iter()
                .find(|(code, _)| unpack(code) == hint)
                .map(|_| hint);
        }
        None
    }

    /// Logs a summary, and a line for each of the `top` countries with
    /// the most postcodes.
    pub(super) fn log(&self, top: usize) {
        let with = self
            .countries
            .values()
            .filter(|c| c.has_postcodes())
            .count();
        log::info!(
            features = self.countries.values().map(|c| c.features).sum::<u64>(),
            unparsed = self.unparsed,
            cells = self.cells.len(),
            countries = self.countries.len(),
            countries_with_postcodes = with,
            countries_expected = self
                .countries
                .values()
                .filter(|c| c.expected() == Some(true))
                .count(),
            min_agreement = MIN_AGREEMENT;
            "admin units: learned addr:postcode from OSM"
        );
        let mut countries: Vec<(&[u8; 2], &Country)> = self.countries.iter().collect();
        countries.sort_by(|a, b| b.1.addresses.cmp(&a.1.addresses).then(a.0.cmp(b.0)));
        for (country, c) in countries.into_iter().take(top) {
            let code = String::from_utf8_lossy(country).into_owned();
            log::info!(
                country = code.as_str(),
                addresses = c.addresses,
                addresses_with_postcode = c.addresses_with_postcode,
                expected = c.expected().map_or("unknown", |e| if e { "yes" } else { "no" }),
                features = c.features,
                shared = c.shared,
                agreeing = c.agreeing,
                agreement = c.agreement().map_or(-1.0, |a| (a * 1000.0).round() / 1000.0),
                has_postcodes = c.has_postcodes();
                "admin units: OSM addr:postcode in {code}"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A point `meters` east of 47.37° N, 8.54° E, in Zürich.
    fn east(meters: f64) -> (f64, f64) {
        (47.37, 8.54 + meters / 75_000.0)
    }

    /// Enough features elsewhere in `country` that agree, for it to
    /// count; far from the points of the tests.
    fn agreeing(postcodes: &mut Postcodes, country: [u8; 2]) {
        for i in 0..MIN_COUNTRY_FEATURES {
            postcodes.add(country, "3000", 46.0 + (i / 10) as f64 * 0.1, 7.0);
            postcodes.add_address(country, true);
        }
    }

    /// The value of [Postcodes::at].
    fn value_at(
        p: &Postcodes,
        lat: f64,
        lng: f64,
        country: &str,
        hint: Option<&str>,
    ) -> Option<String> {
        p.at(lat, lng, country, hint).and_then(|p| p.value)
    }

    #[test]
    fn test_area_postcode() {
        assert_eq!(area_postcode("8001", "CH").as_deref(), Some("8001"));
        assert_eq!(area_postcode("1234ab", "NL").as_deref(), Some("1234 AB"));
        assert_eq!(area_postcode("94043-1351", "US").as_deref(), Some("94043"));
        assert_eq!(area_postcode("8001;8002", "CH"), None);
        assert_eq!(area_postcode("8001", "XX"), None);
    }

    #[test]
    fn test_at() {
        let mut p = Postcodes::default();
        agreeing(&mut p, *b"CH");
        let (lat, lng) = east(0.0);
        for _ in 0..4 {
            p.add(*b"CH", "8001", lat, lng);
        }
        p.add(*b"CH", "8002", lat, lng);
        p.add(*b"CH", "80O1", lat, lng);
        // About 1 km further: the next cells have both, half and half.
        let (lat2, lng2) = east(5_000.0);
        for code in ["8003", "8003", "8004", "8004"] {
            p.add(*b"CH", code, lat2, lng2);
        }
        let p = p.finish();
        assert_eq!(p.unparsed, 1);
        assert_eq!(value_at(&p, lat, lng, "CH", None).as_deref(), Some("8001"));
        // Not in another country.
        assert_eq!(value_at(&p, lat, lng, "LI", None), None);
        // Half and half: the feature's own postcode picks one of them.
        assert_eq!(value_at(&p, lat2, lng2, "CH", None), None);
        assert_eq!(
            value_at(&p, lat2, lng2, "CH", Some(" 8004 ")).as_deref(),
            Some("8004")
        );
        assert_eq!(value_at(&p, lat2, lng2, "CH", Some("8005")), None);
        // Far from any feature, none.
        assert_eq!(value_at(&p, -30.0, 20.0, "CH", None), None);
    }

    /// A cell with too few features gives way to the larger one around.
    #[test]
    fn test_larger_cell() {
        let mut p = Postcodes::default();
        agreeing(&mut p, *b"CH");
        // Four of the cells at the leaf level in one at level 14.
        let (lat, lng) = east(0.0);
        let parent = leaf(lat, lng).parent(14);
        let mut cell = parent.child_begin_at_level(LEAF_LEVEL);
        let mut points = Vec::new();
        for _ in 0..4 {
            let ll = s2::latlng::LatLng::from(cell);
            points.push((ll.lat.deg(), ll.lng.deg()));
            cell = cell.next().next().next();
        }
        for (lat, lng) in &points {
            p.add(*b"CH", "8001", *lat, *lng);
        }
        let p = p.finish();
        let (lat, lng) = points[0];
        assert_eq!(leaf(lat, lng).parent(14), parent);
        assert_eq!(value_at(&p, lat, lng, "CH", None).as_deref(), Some("8001"));
    }

    /// A country whose neighbouring features rarely agree gets none.
    #[test]
    fn test_agreement() {
        let mut p = Postcodes::default();
        let (lat, lng) = east(0.0);
        for i in 0..MIN_COUNTRY_FEATURES {
            // Each cell has postcodes of different streets.
            let code = format!("{:04} A{}", 1000 + i / 2, ["A", "B"][(i % 2) as usize]);
            p.add(*b"NL", &code, 52.0 + (i / 2) as f64 * 0.1, 5.0);
        }
        for _ in 0..3 {
            p.add(*b"NL", "1011 AB", lat, lng);
        }
        let p = p.finish();
        let nl = p.countries[b"NL"];
        assert!(nl.agreement().expect("agreement") < MIN_AGREEMENT, "{nl:?}");
        assert_eq!(value_at(&p, lat, lng, "NL", None), None);
        // Too few features to tell: none either.
        let mut few = Postcodes::default();
        for _ in 0..3 {
            few.add(*b"CH", "8001", lat, lng);
        }
        assert_eq!(few.finish().at(lat, lng, "CH", None), None);
    }

    /// Whether OSM expects `addr:postcode`, even where none is found.
    #[test]
    fn test_expected() {
        let mut p = Postcodes::default();
        for i in 0..MIN_COUNTRY_FEATURES {
            p.add_address(*b"GB", i % 4 != 0);
            p.add_address(*b"IN", i % 4 == 0);
        }
        for _ in 0..MIN_COUNTRY_FEATURES - 1 {
            p.add_address(*b"LI", true);
        }
        let p = p.finish();
        let at = |country| p.at(51.5, -0.12, country, None);
        let expect = |expected| {
            Some(Postcode {
                value: None,
                expected,
            })
        };
        assert_eq!(at("GB"), expect(true));
        assert_eq!(at("IN"), expect(false));
        assert_eq!(at("LI"), None);
    }
}
