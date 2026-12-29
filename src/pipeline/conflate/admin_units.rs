//! Looks up the admin units of every AllThePlaces feature in the
//! admin-unit table that `import_osm` builds, and logs what it finds
//! ([brawer/osmdiffs#1188](https://github.com/brawer/osmdiffs/issues/1188);
//! see `docs/notes/2026-12-12-admin-units.md`).
//!
//! With what [CityNames] learned from OSM's own addresses,
//! [AdminUnits::observe] also gives ATP's `addr:city` as OSM would
//! spell it, for the `address` column (#1188).
//!
//! Besides, it logs whether the table's assumptions hold: how often a
//! lookup needs a polygon test, how long a lookup takes, and which
//! kinds of unit carry the names that ATP gives as `addr:city` and
//! `addr:state`, country by country. With the conventions that
//! [StateConventions] learned from OSM, it also logs how ATP's
//! `addr:state` and `addr:province` compare to them (#1185).

use super::city_names::{CityNames, How, place_nodes, split_canton, strip_canton};
use super::neighbourhoods::Neighbourhoods;
use super::postcodes::Postcodes;
use super::state_conventions::{
    Form, SLOTS, StateConventions, StateKey, classify, names_country, slot, slot_parts,
    slots_string, top_string,
};
use super::state_table;
use crate::matchers::street::match_key;
use crate::places::Place;
use crate::tables::{AdminLookupStats, AdminTable, AdminUnit, NameKind, StreetTable};
use crate::utils::countries::country;
use s2::cellid::CellID;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

/// One lookup in this many gets timed. Reading the clock costs some
/// 20–40 ns, against an expected few microseconds per lookup, so
/// timing a sample keeps the measurement itself out of the way.
const TIME_EVERY: u64 = 64;

/// How many countries [AdminUnits::log_counts] lists per tag.
const TOP_COUNTRIES: usize = 40;

/// How many kinds it lists per country.
const TOP_KINDS: usize = 3;

/// How an ATP tag value compares to the names of the units found.
#[derive(Default)]
struct TagCounts {
    /// Features with the tag, and with at least one unit found.
    with_tag: AtomicU64,
    /// The value is the `name` or `ref` of a unit, exactly.
    exact: AtomicU64,
    /// Otherwise, the value's match key is that of a current name of a
    /// unit, such as `name:fr` or `official_name`, or of its `name`
    /// spelled differently.
    current: AtomicU64,
    /// Otherwise, that of an alternative name, such as `alt_name`.
    alternative: AtomicU64,
    /// Otherwise, that of a historic name, `old_name`.
    historic: AtomicU64,
    /// The value is no name of any unit found.
    none: AtomicU64,
    /// Features with the tag, but no unit found.
    no_units: AtomicU64,
    /// For each (country, kind index), the features whose value is a
    /// name of a unit of that kind, by any way of matching.
    kinds: Mutex<HashMap<([u8; 2], u16), u64>>,
    /// For each country, the features with the tag and some unit.
    countries: Mutex<HashMap<[u8; 2], u64>>,
}

/// How many rewrites of ATP's values [AdminUnits::log_counts] lists
/// per country.
const TOP_REWRITES: usize = 8;

/// How ATP's `addr:state` and `addr:province` compare to the
/// conventions learned from OSM, in one country.
#[derive(Default)]
struct AtpStateCounts {
    /// Values seen: a feature with both keys counts twice.
    values: u64,
    /// Values by key; see [StateKey].
    keys: [u64; 2],
    /// Values with no unit around.
    no_units: u64,
    /// Values that name none of the units around.
    no_match: u64,
    /// Values that name the country itself, such as
    /// `addr:state=Thailand`, which would rather be dropped.
    names_country: u64,
    /// Values that name a unit, by (key, form).
    slots: [u64; SLOTS],
    /// Values whose unit has too few OSM features for a convention of
    /// its own, so the country's applies.
    by_country: u64,
    /// Values for which neither the unit nor the country has one.
    no_convention: u64,
    /// Values that already follow the convention.
    agree: u64,
    /// Values with the convention's key, but another form.
    other_form: u64,
    /// Values with the convention's form, but the other key.
    other_key: u64,
    /// Values that differ in both.
    other_key_and_form: u64,
    /// Values that don't follow the convention, but whose unit is not
    /// of the kind that OSM's values of the convention's key name in
    /// the country, such as a region (`Lombardia`) where Italy's
    /// `addr:province` names the *provincia*. Not rewritten.
    other_level: u64,
    /// Values that don't follow the convention, but for which no value
    /// in its form is known: the unit has no `ref`, or OSM's features
    /// never spell it in that form. Not rewritten.
    no_value: u64,
    /// What a rewrite would do, such as
    /// `addr:state=Ontario→addr:province=ON`, and how often.
    rewrites: HashMap<String, u64>,
}

/// How ATP's `addr:state` and `addr:province` fared in
/// [state_table::normalize], in one country.
#[derive(Default)]
struct TableStateCounts {
    /// Values by [state_table::Outcome].
    outcomes: HashMap<&'static str, u64>,
    /// What the table rewrote, such as `addr:state=東京都→addr:province=東京都`,
    /// and how often.
    rewrites: HashMap<String, u64>,
}

/// How ATP's `addr:city` fared in [CityNames::normalize], in one
/// country.
#[derive(Default)]
struct AtpCityCounts {
    /// Values seen.
    values: u64,
    /// Values by [How].
    how: [u64; How::ALL.len()],
    /// Values of features whose matched OSM feature has `addr:city`.
    osm: u64,
    /// ... that equal it as ATP gives them,
    osm_same_before: u64,
    /// ... and after normalizing, or as ATP gives them if there is no
    /// result.
    osm_same_after: u64,
    /// What normalizing did, such as `ZURICH→Zürich`, and how often.
    rewrites: HashMap<String, u64>,
}

/// Where a city comes from; see [AdminUnits::normalize_city].
#[derive(Clone, Copy)]
enum CitySource<'v> {
    /// ATP's `addr:city`.
    Tag(&'v str),
    /// A one-line address, for a feature without `addr:city`.
    Line(&'v str),
}

/// The admin-unit table, and counts of what [AdminUnits::observe]
/// found in it.
pub(super) struct AdminUnits<'a> {
    table: Option<AdminTable<'a>>,
    lookups: AtomicU64,
    lookups_with_units: AtomicU64,
    units_found: AtomicU64,
    rows: AtomicU64,
    interior_hits: AtomicU64,
    polygon_tests: AtomicU64,
    polygon_hits: AtomicU64,
    edge_tests: AtomicU64,
    timed_lookups: AtomicU64,
    timed_ns: AtomicU64,
    max_ns: AtomicU64,
    /// Timed lookups by duration: bucket `i` counts lookups of
    /// 2<sup>i</sup> to 2<sup>i+1</sup> − 1 ns.
    histogram: [AtomicU64; 40],
    city: TagCounts,
    state: TagCounts,
    /// Learned from OSM; see [AdminUnits::set_state_conventions].
    conventions: Option<StateConventions>,
    atp_states: Mutex<HashMap<[u8; 2], AtpStateCounts>>,
    /// See [state_table].
    table_states: Mutex<HashMap<[u8; 2], TableStateCounts>>,
    /// Learned from OSM; see [AdminUnits::set_city_names].
    cities: Option<CityNames>,
    /// Learned from OSM; see [AdminUnits::set_neighbourhoods].
    neighbourhoods: Option<Neighbourhoods>,
    /// Learned from OSM; see [AdminUnits::set_postcodes].
    postcodes: Option<Postcodes>,
    /// The place-name index, for city names that OSM maps only as
    /// place nodes.
    places: Option<StreetTable<'a>>,
    atp_cities: Mutex<HashMap<[u8; 2], AtpCityCounts>>,
    /// The same for cities found in one-line addresses, for features
    /// without `addr:city`.
    line_cities: Mutex<HashMap<[u8; 2], AtpCityCounts>>,
    /// Swiss `addr:city` values that name a canton, which the feature
    /// lies in, and so gave `addr:state`; see [AdminUnits::swiss_canton].
    canton_state: AtomicU64,
    /// ... or which it doesn't lie in, so they gave none.
    canton_elsewhere: AtomicU64,
}

impl<'a> AdminUnits<'a> {
    /// Without a table, as in some tests, nothing is looked up.
    pub(super) fn new(table: Option<AdminTable<'a>>) -> AdminUnits<'a> {
        AdminUnits {
            table,
            lookups: AtomicU64::new(0),
            lookups_with_units: AtomicU64::new(0),
            units_found: AtomicU64::new(0),
            rows: AtomicU64::new(0),
            interior_hits: AtomicU64::new(0),
            polygon_tests: AtomicU64::new(0),
            polygon_hits: AtomicU64::new(0),
            edge_tests: AtomicU64::new(0),
            timed_lookups: AtomicU64::new(0),
            timed_ns: AtomicU64::new(0),
            max_ns: AtomicU64::new(0),
            histogram: std::array::from_fn(|_| AtomicU64::new(0)),
            city: TagCounts::default(),
            state: TagCounts::default(),
            conventions: None,
            atp_states: Mutex::new(HashMap::new()),
            table_states: Mutex::new(HashMap::new()),
            cities: None,
            neighbourhoods: None,
            postcodes: None,
            places: None,
            atp_cities: Mutex::new(HashMap::new()),
            line_cities: Mutex::new(HashMap::new()),
            canton_state: AtomicU64::new(0),
            canton_elsewhere: AtomicU64::new(0),
        }
    }

    /// The table, if there is one.
    pub(super) fn table(&self) -> Option<&AdminTable<'a>> {
        self.table.as_ref()
    }

    /// What OSM's own `addr:city` values say, if learned; see
    /// [Self::set_city_names].
    pub(super) fn city_names(&self) -> Option<&CityNames> {
        self.cities.as_ref()
    }

    /// For `address.context`, what OSM's features say about
    /// neighbourhoods.
    pub(super) fn set_neighbourhoods(&mut self, neighbourhoods: Neighbourhoods) {
        self.neighbourhoods = Some(neighbourhoods);
    }

    /// What OSM's features say about neighbourhoods, if learned.
    pub(super) fn neighbourhoods(&self) -> Option<&Neighbourhoods> {
        self.neighbourhoods.as_ref()
    }

    /// Sets what OSM's features say about postcodes.
    pub(super) fn set_postcodes(&mut self, postcodes: Postcodes) {
        self.postcodes = Some(postcodes);
    }

    /// What OSM's features say about postcodes, if learned.
    pub(super) fn postcodes(&self) -> Option<&Postcodes> {
        self.postcodes.as_ref()
    }

    /// From now on, [Self::observe] compares ATP's `addr:state` and
    /// `addr:province` to `conventions`.
    pub(super) fn set_state_conventions(&mut self, conventions: StateConventions) {
        self.conventions = Some(conventions);
    }

    /// From now on, [Self::observe] normalizes ATP's `addr:city` by
    /// what `cities` learned.
    pub(super) fn set_city_names(&mut self, cities: CityNames) {
        self.cities = Some(cities);
    }

    /// With `places`, the place-name index of `import_osm`, for the
    /// city names that OSM maps only as place nodes.
    pub(super) fn with_places(mut self, places: Option<StreetTable<'a>>) -> Self {
        self.places = places;
        self
    }

    /// Looks up the units of `atp`, and counts what was found. Returns
    /// tags for the `address` column: ATP's `addr:city` as OSM would
    /// spell it, if it can tell (see [CityNames::normalize]); in
    /// Switzerland the canton that ATP's city names, as `addr:state`
    /// (see [AdminUnits::swiss_canton]); and ATP's `addr:state` or
    /// `addr:province` as OSM writes it in the country, if the table
    /// says (see [state_table::normalize]). `osm_tags` are the tags of the
    /// matched OSM feature, if any, to count whether they agree.
    pub(super) fn observe(
        &self,
        atp: &Place,
        osm_tags: Option<&[(&str, &str)]>,
    ) -> Vec<(String, String)> {
        let Some(table) = self.table.as_ref() else {
            return Vec::new();
        };
        let ll = s2::latlng::LatLng::from(CellID(atp.s2_cell_id));
        let (lat, lng) = (ll.lat.deg(), ll.lng.deg());
        let n = self.lookups.fetch_add(1, Ordering::Relaxed);
        let start = n.is_multiple_of(TIME_EVERY).then(Instant::now);
        let mut stats = AdminLookupStats::default();
        let units = table.units_at(lat, lng, &mut stats);
        if let Some(start) = start {
            let ns = start.elapsed().as_nanos() as u64;
            self.timed_lookups.fetch_add(1, Ordering::Relaxed);
            self.timed_ns.fetch_add(ns, Ordering::Relaxed);
            self.max_ns.fetch_max(ns, Ordering::Relaxed);
            let bucket = (63 - ns.max(1).leading_zeros() as usize).min(self.histogram.len() - 1);
            self.histogram[bucket].fetch_add(1, Ordering::Relaxed);
        }
        self.rows.fetch_add(stats.rows as u64, Ordering::Relaxed);
        self.interior_hits
            .fetch_add(stats.interior_hits as u64, Ordering::Relaxed);
        self.polygon_tests
            .fetch_add(stats.polygon_tests as u64, Ordering::Relaxed);
        self.polygon_hits
            .fetch_add(stats.polygon_hits as u64, Ordering::Relaxed);
        self.edge_tests
            .fetch_add(stats.edge_tests as u64, Ordering::Relaxed);
        self.units_found
            .fetch_add(units.len() as u64, Ordering::Relaxed);
        if !units.is_empty() {
            self.lookups_with_units.fetch_add(1, Ordering::Relaxed);
        }

        let tag = |key: &str| {
            atp.tags
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.trim())
                .filter(|v| !v.is_empty())
        };
        let country = || country(lng, lat).map(|c| c.code_bytes()).unwrap_or(*b"--");
        let mut out = Vec::new();
        if let Some(city) = tag("addr:city") {
            count_tag(&self.city, city, &units, country);
        }
        let source = match tag("addr:city") {
            Some(city) => Some(CitySource::Tag(city)),
            // A one-line address with more than a street.
            None => tag("addr:street")
                .or_else(|| tag("addr:street_address"))
                .or_else(|| tag("addr:full"))
                .filter(|line| line.contains([',', ';']))
                .map(CitySource::Line),
        };
        if let Some(cities) = &self.cities
            && let Some(source) = source
        {
            let country = country();
            if let Some((normalized, named_by)) =
                self.normalize_city(cities, atp, source, &units, country, osm_tags)
            {
                out.push(("addr:city".to_string(), normalized));
                if &country == b"CH"
                    && tag("addr:state").is_none()
                    && tag("addr:province").is_none()
                    && let Some(canton) = self.swiss_canton(named_by, &units)
                {
                    out.push(("addr:state".to_string(), canton.to_string()));
                }
            }
        }
        if let Some(state) = tag("addr:state").or_else(|| tag("addr:province")) {
            count_tag(&self.state, state, &units, country);
        }
        // ATP's `addr:state`, else its `addr:province`, as the table
        // says OSM writes it.
        if let Some((key, value)) = StateKey::ALL
            .into_iter()
            .find_map(|key| tag(key.tag()).map(|v| (key, v)))
        {
            let country = country();
            if let Some((to_key, to_value)) = self.normalize_state(country, key, value, &units) {
                out.push((to_key.tag().to_string(), to_value));
            }
        }
        if let Some(conventions) = &self.conventions {
            for key in StateKey::ALL {
                if let Some(value) = tag(key.tag()) {
                    self.count_atp_state(conventions, country(), key, value, &units);
                }
            }
        }
        out
    }

    /// The canton that `city`, ATP's `addr:city` in Switzerland, names
    /// after the place, as in `Stalden (VS)` or `Wil SG`, if the
    /// feature lies in that canton; counts how it went. `None` for a
    /// city without a canton, such as `Stalden`.
    fn swiss_canton<'v>(&self, city: &'v str, units: &[AdminUnit]) -> Option<&'v str> {
        let canton = split_canton(city).1?;
        let inside = units
            .iter()
            .any(|u| u.kind() == "admin_level=4" && u.reference() == Some(canton));
        let counter = if inside {
            &self.canton_state
        } else {
            &self.canton_elsewhere
        };
        counter.fetch_add(1, Ordering::Relaxed);
        inside.then_some(canton)
    }

    /// ATP's `addr:city` as OSM would spell it, or for a feature
    /// without one, the city that its one-line address names, and in
    /// Switzerland without the canton; counts how it went. Also gives
    /// the text that named the city: ATP's `addr:city`, or the piece of
    /// the line, such as `9500 Wil SG`.
    fn normalize_city<'v>(
        &self,
        cities: &CityNames,
        atp: &Place,
        source: CitySource<'v>,
        units: &[AdminUnit],
        country: [u8; 2],
        osm_tags: Option<&[(&str, &str)]>,
    ) -> Option<(String, &'v str)> {
        let cell = CellID(atp.s2_cell_id);
        let places = |towns_only: bool| {
            move |v: &str| match &self.places {
                Some(places) => place_nodes(places, cell, &match_key(v), towns_only),
                None => Vec::new(),
            }
        };
        let (value, named_by, normalized, mut how) = match source {
            CitySource::Tag(value) => {
                let (n, how) = cities.normalize(value, units, places(false));
                (Some(value), value, n, how)
            }
            CitySource::Line(line) => match cities.city_in_line(line, units, places(true)) {
                Some((city, how, piece)) => (None, piece, Some(city), how),
                None => (None, line, None, How::Unknown),
            },
        };
        // In Switzerland, without the canton: `Stalden` for `Stalden VS`.
        let normalized = normalized.map(|n| {
            if &country == b"CH" {
                strip_canton(&n).to_string()
            } else {
                n
            }
        });
        if value.is_some() && how == How::Same && normalized.as_deref() != value {
            how = How::Respelled;
        }
        let all = match source {
            CitySource::Tag(_) => &self.atp_cities,
            CitySource::Line(_) => &self.line_cities,
        };
        let mut all = all.lock().expect("city counts lock");
        let counts = all.entry(country).or_default();
        counts.values += 1;
        counts.how[how as usize] += 1;
        if let Some(n) = &normalized
            && Some(n.as_str()) != value
        {
            *counts
                .rewrites
                .entry(format!("{}:{}→{n}", how.label(), value.unwrap_or(named_by)))
                .or_default() += 1;
        }
        let osm_city = osm_tags
            .and_then(|tags| tags.iter().find(|(k, _)| *k == "addr:city"))
            .map(|(_, v)| v.trim());
        if let Some(osm_city) = osm_city {
            counts.osm += 1;
            if Some(osm_city) == value {
                counts.osm_same_before += 1;
            }
            if Some(osm_city) == normalized.as_deref().or(value) {
                counts.osm_same_after += 1;
            }
        }
        normalized.map(|n| (n, named_by))
    }

    /// ATP's `value` for `key` as the table says that OSM writes it, if
    /// it says; counts what happened. See [state_table::normalize].
    fn normalize_state(
        &self,
        country: [u8; 2],
        key: StateKey,
        value: &str,
        units: &[AdminUnit],
    ) -> Option<(StateKey, String)> {
        let (normalized, outcome) = state_table::normalize(country, key, value, units);
        let mut all = self.table_states.lock().expect("table_states lock");
        let counts = all.entry(country).or_default();
        *counts.outcomes.entry(outcome.label()).or_default() += 1;
        if outcome == state_table::Outcome::Rewritten
            && let Some((to_key, to_value)) = &normalized
        {
            *counts
                .rewrites
                .entry(format!("{}={value}→{}={to_value}", key.tag(), to_key.tag()))
                .or_default() += 1;
        }
        normalized
    }

    /// Counts how `value`, ATP's `key`, compares to the convention of
    /// the unit it names.
    fn count_atp_state(
        &self,
        conventions: &StateConventions,
        country: [u8; 2],
        key: StateKey,
        value: &str,
        units: &[AdminUnit],
    ) {
        let mut all = self.atp_states.lock().expect("atp_states lock");
        let counts = all.entry(country).or_default();
        counts.values += 1;
        counts.keys[key as usize] += 1;
        if units.is_empty() {
            counts.no_units += 1;
            return;
        }
        let Some((i, form)) = classify(value, units) else {
            if names_country(value, units) {
                counts.names_country += 1;
            } else {
                counts.no_match += 1;
            }
            return;
        };
        counts.slots[slot(key, form)] += 1;
        let unit = &units[i];
        let learned = conventions.unit(unit.feature_id());
        let convention = match learned.and_then(|u| u.convention()) {
            Some((key, form, _)) => Some((key, form)),
            None => {
                let by_country = conventions.country_convention(country).map(slot_parts);
                if by_country.is_some() {
                    counts.by_country += 1;
                }
                by_country
            }
        };
        let Some((to_key, to_form)) = convention else {
            counts.no_convention += 1;
            return;
        };
        if (to_key, to_form) == (key, form) {
            counts.agree += 1;
            return;
        }
        if conventions.key_kind(country, to_key) != Some(unit.kind()) {
            counts.other_level += 1;
            return;
        }
        // As OSM's own features spell the unit in that form, else its
        // `ref` or `name`.
        let to_value = learned
            .and_then(|u| u.spelling(slot(to_key, to_form)))
            .or(match to_form {
                Form::Ref => unit.reference(),
                Form::Name => Some(unit.name()),
                _ => None,
            });
        let Some(to_value) = to_value else {
            counts.no_value += 1;
            return;
        };
        if to_key == key {
            counts.other_form += 1;
        } else if to_form == form {
            counts.other_key += 1;
        } else {
            counts.other_key_and_form += 1;
        }
        let rewrite = format!("{}={value}→{}={to_value}", key.tag(), to_key.tag());
        *counts.rewrites.entry(rewrite).or_default() += 1;
    }

    /// Logs the counts, and the duration of the timed lookups.
    pub(super) fn log_counts(&self) {
        let Some(table) = &self.table else {
            return;
        };
        let get = |a: &AtomicU64| a.load(Ordering::Relaxed);
        let timed = get(&self.timed_lookups);
        let percentile = |p: f64| -> u64 {
            let target = (timed as f64 * p).ceil() as u64;
            let mut seen = 0;
            for (i, bucket) in self.histogram.iter().enumerate() {
                seen += get(bucket);
                if seen >= target.max(1) {
                    return (1_u64 << (i + 1)) - 1; // the bucket's upper bound
                }
            }
            0
        };
        log::info!(
            units = table.len(),
            lookups = get(&self.lookups),
            lookups_with_units = get(&self.lookups_with_units),
            units_found = get(&self.units_found),
            rows = get(&self.rows),
            interior_hits = get(&self.interior_hits),
            polygon_tests = get(&self.polygon_tests),
            polygon_hits = get(&self.polygon_hits),
            edge_tests = get(&self.edge_tests),
            timed_lookups = timed,
            lookup_ns_mean = get(&self.timed_ns).checked_div(timed).unwrap_or(0),
            lookup_ns_p50 = percentile(0.5),
            lookup_ns_p90 = percentile(0.9),
            lookup_ns_p99 = percentile(0.99),
            lookup_ns_max = get(&self.max_ns);
            "admin units: lookups"
        );
        let kinds: Vec<&str> = table.kinds().collect();
        for (name, counts) in [("addr:city", &self.city), ("addr:state", &self.state)] {
            log::info!(
                tag = name,
                with_tag = get(&counts.with_tag),
                exact = get(&counts.exact),
                current = get(&counts.current),
                alternative = get(&counts.alternative),
                historic = get(&counts.historic),
                none = get(&counts.none),
                no_units = get(&counts.no_units),
                top_kinds_by_country = top_kinds_by_country(counts, &kinds).as_str();
                "admin units: {name}"
            );
        }
        self.log_atp_states();
        self.log_table_states();
        self.log_atp_cities();
    }

    /// Logs how ATP's `addr:city` fared, in all and for the countries
    /// with the most values.
    fn log_atp_cities(&self) {
        if self.cities.is_none() {
            return;
        }
        self.log_cities(&self.atp_cities, "ATP addr:city");
        self.log_cities(&self.line_cities, "city from one-line address");
    }

    /// Logs `counts`, in all as `admin units: {what} normalized` and
    /// for the countries with the most values.
    fn log_cities(&self, counts: &Mutex<HashMap<[u8; 2], AtpCityCounts>>, what: &str) {
        let all = counts.lock().expect("city counts lock");
        let sum = |f: &dyn Fn(&AtpCityCounts) -> u64| all.values().map(f).sum::<u64>();
        let hows = |how: &dyn Fn(How) -> u64| {
            How::ALL
                .iter()
                .map(|h| format!("{}:{}", h.label(), how(*h)))
                .collect::<Vec<_>>()
                .join(",")
        };
        log::info!(
            values = sum(&|c| c.values),
            how = hows(&|h| sum(&|c| c.how[h as usize])).as_str(),
            osm = sum(&|c| c.osm),
            osm_same_before = sum(&|c| c.osm_same_before),
            osm_same_after = sum(&|c| c.osm_same_after),
            canton_state = self.canton_state.load(Ordering::Relaxed),
            canton_elsewhere = self.canton_elsewhere.load(Ordering::Relaxed);
            "admin units: {what} normalized"
        );
        let mut countries: Vec<(&[u8; 2], &AtpCityCounts)> = all.iter().collect();
        countries.sort_by(|a, b| b.1.values.cmp(&a.1.values).then(a.0.cmp(b.0)));
        for (country, c) in countries.into_iter().take(TOP_COUNTRIES) {
            let code = String::from_utf8_lossy(country).into_owned();
            log::info!(
                country = code.as_str(),
                values = c.values,
                how = hows(&|h| c.how[h as usize]).as_str(),
                osm = c.osm,
                osm_same_before = c.osm_same_before,
                osm_same_after = c.osm_same_after,
                top_rewrites = top_string(
                    c.rewrites.iter().map(|(r, n)| (r.clone(), *n)),
                    TOP_REWRITES
                )
                .as_str();
                "admin units: {what} in {code}"
            );
        }
    }

    /// Logs what [state_table::normalize] did with ATP's `addr:state`
    /// and `addr:province`, in all and for each country of the table.
    fn log_table_states(&self) {
        let all = self.table_states.lock().expect("table_states lock");
        let mut total: HashMap<&'static str, u64> = HashMap::new();
        for counts in all.values() {
            for (outcome, n) in &counts.outcomes {
                *total.entry(outcome).or_default() += n;
            }
        }
        let outcomes = |o: &HashMap<&'static str, u64>| {
            top_string(o.iter().map(|(k, n)| (k.to_string(), *n)), usize::MAX)
        };
        log::info!(
            values = total.values().sum::<u64>(),
            outcomes = outcomes(&total).as_str();
            "admin units: ATP addr:state by the convention table"
        );
        let mut countries: Vec<(&[u8; 2], &TableStateCounts)> = all
            .iter()
            .filter(|(c, _)| state_table::covers(**c))
            .collect();
        countries.sort_by(|a, b| a.0.cmp(b.0));
        for (country, c) in countries {
            let code = String::from_utf8_lossy(country).into_owned();
            log::info!(
                country = code.as_str(),
                values = c.outcomes.values().sum::<u64>(),
                outcomes = outcomes(&c.outcomes).as_str(),
                top_rewrites = top_string(
                    c.rewrites.iter().map(|(r, n)| (r.clone(), *n)),
                    TOP_REWRITES
                )
                .as_str();
                "admin units: ATP addr:state by the convention table in {code}"
            );
        }
    }

    /// Logs how ATP's `addr:state` and `addr:province` compare to the
    /// learned conventions, for the countries with the most values.
    fn log_atp_states(&self) {
        if self.conventions.is_none() {
            return;
        }
        let all = self.atp_states.lock().expect("atp_states lock");
        let sum = |f: fn(&AtpStateCounts) -> u64| all.values().map(f).sum::<u64>();
        log::info!(
            values = sum(|c| c.values),
            addr_state = sum(|c| c.keys[StateKey::State as usize]),
            addr_province = sum(|c| c.keys[StateKey::Province as usize]),
            no_units = sum(|c| c.no_units),
            no_match = sum(|c| c.no_match),
            names_country = sum(|c| c.names_country),
            no_convention = sum(|c| c.no_convention),
            by_country = sum(|c| c.by_country),
            agree = sum(|c| c.agree),
            other_form = sum(|c| c.other_form),
            other_key = sum(|c| c.other_key),
            other_key_and_form = sum(|c| c.other_key_and_form),
            other_level = sum(|c| c.other_level),
            no_value = sum(|c| c.no_value);
            "admin units: ATP addr:state against OSM conventions"
        );
        let mut countries: Vec<(&[u8; 2], &AtpStateCounts)> = all.iter().collect();
        countries.sort_by(|a, b| b.1.values.cmp(&a.1.values).then(a.0.cmp(b.0)));
        for (country, c) in countries.into_iter().take(TOP_COUNTRIES) {
            let code = String::from_utf8_lossy(country).into_owned();
            log::info!(
                country = code.as_str(),
                values = c.values,
                addr_state = c.keys[StateKey::State as usize],
                addr_province = c.keys[StateKey::Province as usize],
                no_units = c.no_units,
                no_match = c.no_match,
                names_country = c.names_country,
                no_convention = c.no_convention,
                by_country = c.by_country,
                agree = c.agree,
                other_form = c.other_form,
                other_key = c.other_key,
                other_key_and_form = c.other_key_and_form,
                other_level = c.other_level,
                no_value = c.no_value,
                forms = slots_string(&c.slots).as_str(),
                top_rewrites = top_string(
                    c.rewrites.iter().map(|(r, n)| (r.clone(), *n)),
                    TOP_REWRITES
                )
                .as_str();
                "admin units: ATP addr:state in {code}"
            );
        }
    }
}

/// Counts how `value`, the feature's `addr:city` or `addr:state`,
/// compares to the names of `units`.
fn count_tag(
    counts: &TagCounts,
    value: &str,
    units: &[AdminUnit],
    country: impl FnOnce() -> [u8; 2],
) {
    if units.is_empty() {
        counts.no_units.fetch_add(1, Ordering::Relaxed);
        return;
    }
    counts.with_tag.fetch_add(1, Ordering::Relaxed);
    let mut matching: Vec<u16> = units
        .iter()
        .filter(|u| u.name() == value || u.reference() == Some(value))
        .map(|u| u.kind_index())
        .collect();
    if matching.is_empty() {
        let key = match_key(value);
        let found: Vec<(u16, NameKind)> = units
            .iter()
            .filter_map(|u| u.match_key(&key).map(|(k, _)| (u.kind_index(), k)))
            .collect();
        match found.iter().map(|(_, k)| *k).min() {
            None => counts.none.fetch_add(1, Ordering::Relaxed),
            Some(NameKind::Current) => counts.current.fetch_add(1, Ordering::Relaxed),
            Some(NameKind::Alternative) => counts.alternative.fetch_add(1, Ordering::Relaxed),
            Some(NameKind::Historic) => counts.historic.fetch_add(1, Ordering::Relaxed),
        };
        matching = found.into_iter().map(|(kind, _)| kind).collect();
    } else {
        counts.exact.fetch_add(1, Ordering::Relaxed);
    }
    let country = country();
    *counts
        .countries
        .lock()
        .expect("countries lock")
        .entry(country)
        .or_default() += 1;
    if matching.is_empty() {
        return;
    }
    matching.sort_unstable();
    matching.dedup();
    let mut kinds = counts.kinds.lock().expect("kinds lock");
    for kind in matching {
        *kinds.entry((country, kind)).or_default() += 1;
    }
}

/// For the [TOP_COUNTRIES] countries with the most features with the
/// tag, the [TOP_KINDS] kinds whose names match it most often, as
/// `CH:4000:admin_level=8:3500:place=suburb:200`: the country, its
/// features with the tag, then each kind and its matches. Countries
/// are separated by `;`.
fn top_kinds_by_country(counts: &TagCounts, kinds: &[&str]) -> String {
    let countries = counts.countries.lock().expect("countries lock");
    let by_kind = counts.kinds.lock().expect("kinds lock");
    let mut top: Vec<(&[u8; 2], &u64)> = countries.iter().collect();
    top.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    top.iter()
        .take(TOP_COUNTRIES)
        .map(|(country, total)| {
            let mut matches: Vec<(&str, u64)> = by_kind
                .iter()
                .filter(|((c, _), _)| c == *country)
                .map(|((_, k), n)| (kinds.get(*k as usize).copied().unwrap_or("?"), *n))
                .collect();
            matches.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
            let mut parts = vec![
                String::from_utf8_lossy(*country).into_owned(),
                total.to_string(),
            ];
            parts.extend(
                matches
                    .iter()
                    .take(TOP_KINDS)
                    .map(|(kind, n)| format!("{kind}:{n}")),
            );
            parts.join(":")
        })
        .collect::<Vec<_>>()
        .join(";")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::{AdminTableWriter, NewAdminUnit};
    use geo::{LineString, MultiPolygon, Polygon};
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

    #[test]
    fn test_observe() -> anyhow::Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().join("admin.table");
        let mut writer = AdminTableWriter::create(&path, 1)?;
        let cell = |lat: f64, lng: f64, level: u64| {
            CellID::from(s2::latlng::LatLng::from_degrees(lat, lng)).parent(level)
        };
        // Zürich, its canton, both covered by one border cell.
        let covering = [(cell(47.37, 8.54, 8), false)];
        writer.add(&NewAdminUnit {
            feature_id: 1,
            kind: "admin_level=8",
            name: "Zürich",
            reference: None,
            localized: &[],
            keys: &[
                ("zurich", NameKind::Current, "Zürich"),
                ("zuerich", NameKind::Historic, "Zürich"),
            ],
            wikidata_id: None,
            iso3166_1: None,
            iso3166_2: None,
            claimed_by: &[],
            geometry: &square(8.4, 47.3, 0.2),
            covering: &covering,
        })?;
        writer.add(&NewAdminUnit {
            feature_id: 2,
            kind: "admin_level=4",
            name: "Zürich",
            reference: Some("ZH"),
            localized: &[],
            keys: &[
                ("zurich", NameKind::Current, "Zürich"),
                ("zh", NameKind::Current, "ZH"),
            ],
            wikidata_id: None,
            iso3166_1: None,
            iso3166_2: None,
            claimed_by: &[],
            geometry: &square(8.3, 47.2, 0.5),
            covering: &covering,
        })?;
        let units = AdminUnits::new(Some(writer.finish()?));
        units.observe(
            &place(
                47.37,
                8.54,
                &[("addr:city", "Zürich"), ("addr:state", "ZH")],
            ),
            None,
        );
        units.observe(&place(47.37, 8.54, &[("addr:city", "ZURICH")]), None);
        units.observe(&place(47.37, 8.54, &[("addr:city", "Oerlikon")]), None);
        units.observe(&place(47.37, 8.54, &[("addr:city", "Zuerich")]), None);
        units.observe(&place(10.0, 10.0, &[("addr:city", "Zürich")]), None);
        let get = |a: &AtomicU64| a.load(Ordering::Relaxed);
        assert_eq!(get(&units.lookups), 5);
        assert_eq!(get(&units.lookups_with_units), 4);
        assert_eq!(get(&units.polygon_tests), 8);
        assert_eq!(get(&units.timed_lookups), 1);
        assert_eq!(get(&units.city.with_tag), 4);
        assert_eq!(get(&units.city.exact), 1);
        assert_eq!(get(&units.city.current), 1);
        assert_eq!(get(&units.city.historic), 1);
        assert_eq!(get(&units.city.none), 1);
        assert_eq!(get(&units.city.no_units), 1);
        assert_eq!(get(&units.state.exact), 1);
        let kinds: Vec<&str> = units.table.as_ref().expect("table").kinds().collect();
        assert_eq!(
            top_kinds_by_country(&units.city, &kinds),
            "CH:4:admin_level=8:3:admin_level=4:2"
        );
        assert_eq!(
            top_kinds_by_country(&units.state, &kinds),
            "CH:1:admin_level=4:1"
        );
        units.log_counts();
        Ok(())
    }

    #[test]
    fn test_atp_states() -> anyhow::Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().join("admin.table");
        let mut writer = AdminTableWriter::create(&path, 1)?;
        let covering = [(
            CellID::from(s2::latlng::LatLng::from_degrees(47.37, 8.54)).parent(8),
            false,
        )];
        writer.add(&NewAdminUnit {
            feature_id: 2,
            kind: "admin_level=4",
            name: "Zürich",
            reference: Some("ZH"),
            localized: &[],
            keys: &[
                ("zurich", NameKind::Current, "Zürich"),
                ("zh", NameKind::Current, "ZH"),
            ],
            wikidata_id: None,
            iso3166_1: None,
            iso3166_2: None,
            claimed_by: &[],
            geometry: &square(8.3, 47.2, 0.5),
            covering: &covering,
        })?;
        let mut units = AdminUnits::new(Some(writer.finish()?));
        let mut learned = StateConventions::default();
        {
            let table = units.table().expect("table");
            let found = table.units_at(47.37, 8.54, &mut AdminLookupStats::default());
            for _ in 0..10 {
                learned.add(*b"CH", StateKey::State, "ZH", &found);
            }
        }
        units.set_state_conventions(learned);
        units.observe(&place(47.37, 8.54, &[("addr:state", "ZH")]), None);
        units.observe(&place(47.37, 8.54, &[("addr:state", "Zürich")]), None);
        units.observe(&place(47.37, 8.54, &[("addr:province", "ZH")]), None);
        units.observe(&place(47.37, 8.54, &[("addr:state", "Bern")]), None);
        let all = units.atp_states.lock().expect("lock");
        let ch = &all[b"CH"];
        assert_eq!(ch.values, 4);
        assert_eq!(ch.agree, 1);
        assert_eq!(ch.other_form, 1);
        assert_eq!(ch.other_key, 1);
        assert_eq!(ch.no_match, 1);
        assert_eq!(ch.rewrites["addr:state=Zürich→addr:state=ZH"], 1);
        assert_eq!(ch.rewrites["addr:province=ZH→addr:state=ZH"], 1);
        drop(all);
        units.log_counts();
        Ok(())
    }

    /// Italy, where `addr:province` names the *provincia*, never the
    /// region or the country (#1185).
    #[test]
    fn test_atp_states_level() -> anyhow::Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().join("admin.table");
        let mut writer = AdminTableWriter::create(&path, 1)?;
        let covering = [(
            CellID::from(s2::latlng::LatLng::from_degrees(45.5, 9.2)).parent(6),
            false,
        )];
        let mut add = |id: u64, kind: &str, name: &str, reference: Option<&str>, key: &str| {
            writer.add(&NewAdminUnit {
                feature_id: id,
                kind,
                name,
                reference,
                localized: &[],
                keys: &[(key, NameKind::Current, name)],
                wikidata_id: None,
                iso3166_1: None,
                iso3166_2: None,
                claimed_by: &[],
                geometry: &square(9.0, 45.0, 1.0),
                covering: &covering,
            })
        };
        add(1, "admin_level=2", "Italia", None, "italia")?;
        add(2, "admin_level=4", "Lombardia", None, "lombardia")?;
        add(3, "admin_level=6", "Milano", Some("MI"), "milano")?;
        let mut units = AdminUnits::new(Some(writer.finish()?));
        let mut learned = StateConventions::default();
        {
            let table = units.table().expect("table");
            let found = table.units_at(45.5, 9.2, &mut AdminLookupStats::default());
            assert_eq!(found.len(), 3);
            for _ in 0..super::super::state_conventions::MIN_COUNTRY_SAMPLES {
                learned.add(*b"IT", StateKey::Province, "MI", &found);
            }
            learned.add(*b"IT", StateKey::Province, "Italia", &found);
        }
        units.set_state_conventions(learned);
        let atp = |key: &str, value: &str| place(45.5, 9.2, &[(key, value)]);
        units.observe(&atp("addr:state", "Italia"), None);
        units.observe(&atp("addr:state", "Lombardia"), None);
        units.observe(&atp("addr:state", "MI"), None);
        units.observe(&atp("addr:province", "Milano"), None);
        units.observe(&atp("addr:province", "MI"), None);
        let all = units.atp_states.lock().expect("lock");
        let it = &all[b"IT"];
        assert_eq!(it.values, 5);
        assert_eq!(it.names_country, 1);
        assert_eq!(it.no_match, 0);
        assert_eq!(it.other_level, 1);
        assert_eq!(it.agree, 1);
        assert_eq!(it.other_key, 1);
        assert_eq!(it.other_form, 1);
        assert_eq!(it.rewrites.len(), 2);
        assert_eq!(it.rewrites["addr:state=MI→addr:province=MI"], 1);
        assert_eq!(it.rewrites["addr:province=Milano→addr:province=MI"], 1);
        drop(all);
        units.log_counts();
        Ok(())
    }

    /// ATP's `addr:state` in Japan comes out as OSM's `addr:province`
    /// (#1185).
    #[test]
    fn test_state_table() -> anyhow::Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().join("admin.table");
        let mut writer = AdminTableWriter::create(&path, 1)?;
        let covering = [(
            CellID::from(s2::latlng::LatLng::from_degrees(35.68, 139.69)).parent(6),
            false,
        )];
        writer.add(&NewAdminUnit {
            feature_id: 1,
            kind: "admin_level=4",
            name: "東京都",
            reference: Some("13"),
            localized: &[],
            keys: &[("東京都", NameKind::Current, "東京都")],
            wikidata_id: None,
            iso3166_1: None,
            iso3166_2: None,
            claimed_by: &[],
            geometry: &square(139.0, 35.0, 1.0),
            covering: &covering,
        })?;
        let mut units = AdminUnits::new(Some(writer.finish()?));
        let mut learned = StateConventions::default();
        {
            let table = units.table().expect("table");
            let found = table.units_at(35.68, 139.69, &mut AdminLookupStats::default());
            for _ in 0..10 {
                learned.add(*b"JP", StateKey::Province, "東京都", &found);
            }
        }
        state_table::log_check(&learned);
        units.set_state_conventions(learned);
        let out = units.observe(&place(35.68, 139.69, &[("addr:state", "東京都")]), None);
        assert_eq!(
            out,
            vec![("addr:province".to_string(), "東京都".to_string())]
        );
        let out = units.observe(&place(35.68, 139.69, &[("addr:state", "Osaka")]), None);
        assert!(out.is_empty());
        let all = units.table_states.lock().expect("lock");
        let jp = &all[b"JP"];
        assert_eq!(jp.outcomes["rewritten"], 1);
        assert_eq!(jp.outcomes["no_match"], 1);
        assert_eq!(jp.rewrites["addr:state=東京都→addr:province=東京都"], 1);
        drop(all);
        units.log_counts();
        Ok(())
    }

    #[test]
    fn test_swiss_canton() -> anyhow::Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().join("admin.table");
        let mut writer = AdminTableWriter::create(&path, 1)?;
        let covering = [(
            CellID::from(s2::latlng::LatLng::from_degrees(46.23, 7.87)).parent(8),
            false,
        )];
        writer.add(&NewAdminUnit {
            feature_id: 1,
            kind: "admin_level=4",
            name: "Valais/Wallis",
            reference: Some("VS"),
            localized: &[],
            keys: &[("valais wallis", NameKind::Current, "Valais/Wallis")],
            wikidata_id: None,
            iso3166_1: None,
            iso3166_2: None,
            claimed_by: &[],
            geometry: &square(7.0, 46.0, 1.0),
            covering: &covering,
        })?;
        writer.add(&NewAdminUnit {
            feature_id: 2,
            kind: "admin_level=8",
            name: "Stalden (VS)",
            reference: None,
            localized: &[],
            keys: &[("stalden vs", NameKind::Current, "Stalden (VS)")],
            wikidata_id: None,
            iso3166_1: None,
            iso3166_2: None,
            claimed_by: &[],
            geometry: &square(7.8, 46.2, 0.1),
            covering: &covering,
        })?;
        let mut units = AdminUnits::new(Some(writer.finish()?));
        units.set_city_names(CityNames::default());
        let tags = |city: &str| units.observe(&place(46.23, 7.87, &[("addr:city", city)]), None);
        let city_state = |city: &str, state: &str| {
            vec![
                ("addr:city".to_string(), city.to_string()),
                ("addr:state".to_string(), state.to_string()),
            ]
        };
        assert_eq!(tags("Stalden (VS)"), city_state("Stalden", "VS"));
        assert_eq!(tags("Stalden VS"), city_state("Stalden", "VS"));
        assert_eq!(
            tags("Stalden"),
            Vec::<(String, String)>::new(),
            "names no unit, so no city either"
        );
        // ATP's own `addr:state` wins.
        assert_eq!(
            units.observe(
                &place(
                    46.23,
                    7.87,
                    &[("addr:city", "Stalden VS"), ("addr:state", "Wallis")]
                ),
                None
            ),
            vec![("addr:city".to_string(), "Stalden".to_string())]
        );
        assert_eq!(units.canton_state.load(Ordering::Relaxed), 2);

        // From a one-line address, once OSM's features say that the
        // municipality is what `addr:city` names.
        let mut learned = CityNames::default();
        {
            let table = units.table().expect("table");
            let found = table.units_at(46.23, 7.87, &mut AdminLookupStats::default());
            for _ in 0..12 {
                learned.add(*b"CH", "Stalden (VS)", &found);
            }
        }
        units.set_city_names(learned);
        let line = |l: &str| units.observe(&place(46.23, 7.87, &[("addr:street", l)]), None);
        assert_eq!(
            line("Bahnhofstrasse 1, 3922 Stalden VS"),
            city_state("Stalden", "VS")
        );
        // As for `addr:city=Stalden`: no unit has that name.
        assert_eq!(
            line("Bahnhofstrasse 1, 3922 Stalden"),
            Vec::<(String, String)>::new()
        );
        assert_eq!(line("Bahnhofstrasse 1"), Vec::<(String, String)>::new());
        Ok(())
    }

    #[test]
    fn test_without_table() {
        let units = AdminUnits::new(None);
        units.observe(&place(47.37, 8.54, &[("addr:city", "Zürich")]), None);
        assert_eq!(units.lookups.load(Ordering::Relaxed), 0);
        units.log_counts();
    }
}
