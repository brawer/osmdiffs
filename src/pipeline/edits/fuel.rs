//! Edits of what a fuel station offers: the fuels it sells
//! (`fuel:diesel`, `fuel:lpg` and so on) and its amenities
//! (`car_wash`, `compressed_air`, `toilets`). See
//! `docs/notes/2026-12-01-fuel-stations.md`.
//!
//! Many fuel spiders give these per station, from the chain's station
//! finder or a government price register; others give one value for
//! the whole brand. So a spider edits a key only if its values for that
//! key agree with OSM's on the stations that both have, as
//! `opening_hours` does; see [Gate]. Edits only fill in keys that OSM
//! lacks: where OSM has a value, a mapper may have been there.

use super::{Change, Reason, Tags};
use std::collections::{BTreeMap, HashSet};

/// The topic of these edits in `edits.parquet`.
pub(super) const TOPIC: &str = "fuel";

/// The fuels whose `fuel:*` key we edit: those that OSM uses widely
/// and that mean the same in every country. Left out are fuels that
/// spiders rarely give per station, such as `fuel:electricity`, which
/// is about charging stations, and keys that aren't fuels, such as
/// `fuel:discount:chevron` or `fuel:adblue:canister`.
const FUELS: &[&str] = &[
    "diesel",
    "HGV_diesel",
    "GTL_diesel",
    "biodiesel",
    "octane_80",
    "octane_87",
    "octane_89",
    "octane_91",
    "octane_92",
    "octane_93",
    "octane_95",
    "octane_97",
    "octane_98",
    "octane_100",
    "octane_102",
    "e5",
    "e10",
    "e15",
    "e20",
    "e85",
    "lpg",
    "cng",
    "lng",
    "propane",
    "adblue",
    "kerosene",
];

/// The other keys of a fuel station that we edit.
const AMENITIES: &[&str] = &["car_wash", "compressed_air", "toilets"];

/// Whether `key` is one that these edits set.
pub(super) fn is_fuel_key(key: &str) -> bool {
    match key.strip_prefix("fuel:") {
        Some(fuel) => FUELS.contains(&fuel),
        None => AMENITIES.contains(&key),
    }
}

fn get<'a>(tags: &'a Tags, key: &str) -> Option<&'a str> {
    tags.iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.trim())
        .filter(|v| !v.is_empty())
}

/// Whether `tags` say this is a fuel station.
pub(super) fn is_fuel_station(tags: &Tags) -> bool {
    get(tags, "amenity") == Some("fuel")
}

/// `yes` or `no`, the only values we compare or set.
fn yes_no(value: &str) -> Option<&'static str> {
    match value {
        "yes" => Some("yes"),
        "no" => Some("no"),
        _ => None,
    }
}

/// The fewest stations on which a spider's value for a key must be
/// compared with OSM's before the spider may edit that key. Twice the
/// number for `opening_hours`, since one value fits many stations: in
/// Thailand, 9 of 10 compared Shell stations agreed on
/// `compressed_air=yes`, which would have put it on 290 more.
pub(super) const MIN_COMPARED: u64 = 20;

/// The smallest share of compared stations that must agree.
pub(super) const MIN_AGREEMENT: f64 = 0.9;

/// The largest share of a spider's matched stations in a country that
/// may have the same value for a key, counting stations without the
/// key as a value of their own. A spider above it gives one value for
/// the whole brand, such as `car_wash=yes` for every Sunoco station in
/// Massachusetts, which says nothing about the one station, even where
/// it agrees with OSM's few values.
pub(super) const MAX_TOP_SHARE: f64 = 0.98;

/// How many of our fuels an OSM station must list before a fuel it
/// doesn't list counts as `no` for the [Gate]. OSM rarely says
/// `fuel:*=no`, so without this a spider that claims a fuel for most
/// of its stations would hardly ever disagree with OSM. A mapper who
/// listed three fuels most likely listed all of them: at matched PTT
/// stations in Thailand that list three or more, OSM lacks half of the
/// `fuel:e20=yes` that PTT gives, but only 5% of its `fuel:diesel=yes`.
pub(super) const MIN_LISTED_FUELS: usize = 3;

/// What the [Gate] counts for one spider and key in one country.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Counts {
    /// Stations where both sides say `yes` or `no`, and agree.
    pub agreeing: u64,
    /// Stations where both sides say `yes` or `no`, and differ.
    pub differing: u64,
    /// Stations where the spider says `yes`, or `no`.
    pub yes: u64,
    pub no: u64,
}

impl Counts {
    /// Whether these counts let the spider edit the key, given that it
    /// matched `stations` stations in the country.
    fn passes(&self, stations: u64) -> bool {
        let compared = self.agreeing + self.differing;
        let without = stations.saturating_sub(self.yes + self.no);
        let top = self.yes.max(self.no).max(without);
        compared >= MIN_COMPARED
            && self.agreeing as f64 >= MIN_AGREEMENT * compared as f64
            && (top as f64) <= MAX_TOP_SHARE * stations as f64
    }
}

/// A spider, a country (ATP's `addr:country`) and a key.
type GateKey = (String, String, String);

/// Which spiders may edit which keys in which country, from how their
/// values agree with OSM's on the fuel stations that they matched as
/// `same`. Built from the matched features of the same run, since
/// `spider-stats` compares only names, contacts, hours and addresses.
/// By country, since one spider may cover many: `shell` gives
/// `fuel:octane_95` for stations in the US, which sell octane 87 to 93
/// by another measure.
#[derive(Debug, Default)]
pub(crate) struct Gate {
    counts: BTreeMap<GateKey, Counts>,
    /// Matched stations, by spider and country.
    stations: BTreeMap<(String, String), u64>,
    trusted: HashSet<GateKey>,
}

impl Gate {
    /// Counts the keys of one OSM feature with `osm` tags against those
    /// of `sources`, the (spider, tags) of the ATP features that
    /// matched it as `same`.
    pub(super) fn add(&mut self, osm: &Tags, sources: &[(&str, &Tags)]) {
        if !is_fuel_station(osm) {
            return;
        }
        for (spider, atp) in sources {
            if !is_fuel_station(atp) {
                continue;
            }
            let Some(country) = get(atp, "addr:country") else {
                continue;
            };
            let listed = osm
                .iter()
                .filter(|(k, _)| k.starts_with("fuel:") && is_fuel_key(k))
                .count();
            *self
                .stations
                .entry((spider.to_string(), country.to_string()))
                .or_default() += 1;
            for (key, value) in atp.iter() {
                if !is_fuel_key(key) {
                    continue;
                }
                let Some(ours) = yes_no(value.trim()) else {
                    continue;
                };
                let counts = self
                    .counts
                    .entry((spider.to_string(), country.to_string(), key.clone()))
                    .or_default();
                if ours == "yes" {
                    counts.yes += 1;
                } else {
                    counts.no += 1;
                }
                let theirs = match get(osm, key) {
                    Some(value) => yes_no(value),
                    None if listed >= MIN_LISTED_FUELS && key.starts_with("fuel:") => Some("no"),
                    None => None,
                };
                match theirs {
                    Some(theirs) if theirs == ours => counts.agreeing += 1,
                    Some(_) => counts.differing += 1,
                    None => {}
                }
            }
        }
    }

    /// Decides which spiders may edit which keys, after all features
    /// were added.
    pub(super) fn finish(&mut self) {
        self.trusted = self
            .counts
            .iter()
            .filter(|((spider, country, _), c)| {
                let stations = self
                    .stations
                    .get(&(spider.clone(), country.clone()))
                    .copied()
                    .unwrap_or_default();
                c.passes(stations)
            })
            .map(|(k, _)| k.clone())
            .collect();
        log::info!(
            compared = self.counts.len(),
            passed = self.trusted.len();
            "make_edits: spider keys allowed to edit fuel stations"
        );
    }

    pub(super) fn allows(&self, spider: &str, country: &str, key: &str) -> bool {
        self.trusted
            .contains(&(spider.to_string(), country.to_string(), key.to_string()))
    }

    #[cfg(test)]
    pub(crate) fn trusting(entries: &[(&str, &str, &str)]) -> Gate {
        Gate {
            trusted: entries
                .iter()
                .map(|(s, c, k)| (s.to_string(), c.to_string(), k.to_string()))
                .collect(),
            ..Gate::default()
        }
    }
}

/// The changes for an OSM fuel station with `osm` tags, from the
/// (spider, tags) of the ATP fuel stations that matched it as `same`:
/// each key that OSM lacks and that a spider the [Gate] trusts gives as
/// `yes` or `no`. A key that two sources give differently is left out.
pub(super) fn fuel_changes(osm: &Tags, sources: &[(&str, &Tags)], gate: &Gate) -> Vec<Change> {
    if !is_fuel_station(osm) {
        return Vec::new();
    }
    let mut values: BTreeMap<&str, Option<&'static str>> = BTreeMap::new();
    for (spider, atp) in sources {
        if !is_fuel_station(atp) {
            continue;
        }
        let Some(country) = get(atp, "addr:country") else {
            continue;
        };
        for (key, value) in atp.iter() {
            if !is_fuel_key(key) || osm.iter().any(|(k, _)| k == key) {
                continue;
            }
            let Some(value) = yes_no(value.trim()) else {
                continue;
            };
            if !gate.allows(spider, country, key) {
                continue;
            }
            values
                .entry(key.as_str())
                .and_modify(|v| {
                    if *v != Some(value) {
                        *v = None;
                    }
                })
                .or_insert(Some(value));
        }
    }
    values
        .into_iter()
        .filter_map(|(key, value)| {
            Some(Change::new(
                key,
                None,
                Some(value?.to_string()),
                Reason::MissingInOsm,
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(t: &[(&str, &str)]) -> Tags {
        t.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn added(key: &str, value: &str) -> Change {
        Change::new(key, None, Some(value.to_string()), Reason::MissingInOsm)
    }

    fn station(country: &str, t: &[(&str, &str)]) -> Tags {
        let mut tags = tags(&[("amenity", "fuel"), ("addr:country", country)]);
        tags.extend(t.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        tags
    }

    #[test]
    fn test_is_fuel_key() {
        assert!(is_fuel_key("fuel:diesel"));
        assert!(is_fuel_key("fuel:octane_95"));
        assert!(is_fuel_key("car_wash"));
        assert!(!is_fuel_key("fuel:electricity"));
        assert!(!is_fuel_key("fuel:discount:chevron"));
        assert!(!is_fuel_key("fuel"));
        assert!(!is_fuel_key("shop"));
    }

    #[test]
    fn gate_counts_agreement() {
        let mut gate = Gate::default();
        for i in 0..20 {
            // LPG at half the stations, as the spider says.
            let lpg = if i % 2 == 0 { "yes" } else { "no" };
            let atp = station("IT", &[("fuel:lpg", lpg), ("car_wash", lpg)]);
            // OSM disagrees about LPG at 3 stations, never about car washes.
            let osm_lpg = if i < 3 {
                "maybe"
            } else if i < 6 {
                if lpg == "yes" { "no" } else { "yes" }
            } else {
                lpg
            };
            let osm = tags(&[
                ("amenity", "fuel"),
                ("fuel:lpg", osm_lpg),
                ("car_wash", lpg),
            ]);
            gate.add(&osm, &[("eni", &atp)]);
        }
        // Not a fuel station in OSM.
        for _ in 0..20 {
            let osm = tags(&[("shop", "convenience"), ("fuel:lpg", "no")]);
            gate.add(&osm, &[("eni", &station("IT", &[("fuel:lpg", "yes")]))]);
        }
        gate.finish();
        assert_eq!(
            gate.counts[&("eni".to_string(), "IT".to_string(), "fuel:lpg".to_string())],
            Counts {
                agreeing: 14,
                differing: 3,
                yes: 10,
                no: 10,
            }
        );
        assert!(gate.allows("eni", "IT", "car_wash"));
        assert!(!gate.allows("eni", "IT", "fuel:lpg")); // 14 of 17
        assert!(!gate.allows("eni", "FR", "car_wash"));
        assert!(!gate.allows("shell", "IT", "car_wash"));
    }

    #[test]
    fn gate_needs_enough_pairs() {
        let mut gate = Gate::default();
        let add = |gate: &mut Gate, wash: &str| {
            let osm = tags(&[("amenity", "fuel"), ("car_wash", wash)]);
            gate.add(&osm, &[("eni", &station("IT", &[("car_wash", wash)]))]);
        };
        for i in 0..MIN_COMPARED - 1 {
            add(&mut gate, if i % 2 == 0 { "yes" } else { "no" });
        }
        gate.finish();
        assert!(!gate.allows("eni", "IT", "car_wash"));
        add(&mut gate, "yes");
        gate.finish();
        assert!(gate.allows("eni", "IT", "car_wash"));
    }

    #[test]
    fn gate_rejects_one_value_for_the_brand() {
        let mut gate = Gate::default();
        for _ in 0..50 {
            let osm = tags(&[("amenity", "fuel"), ("car_wash", "yes")]);
            gate.add(
                &osm,
                &[("sunoco_us", &station("US", &[("car_wash", "yes")]))],
            );
        }
        gate.finish();
        assert!(!gate.allows("sunoco_us", "US", "car_wash"));

        // A spider that gives the key only for some stations.
        let mut gate = Gate::default();
        for i in 0..50 {
            let osm = tags(&[("amenity", "fuel"), ("fuel:lpg", "yes")]);
            let atp = if i < 20 {
                station("IT", &[("fuel:lpg", "yes")])
            } else {
                station("IT", &[])
            };
            gate.add(&osm, &[("eni", &atp)]);
        }
        gate.finish();
        assert!(gate.allows("eni", "IT", "fuel:lpg"));
    }

    #[test]
    fn listed_fuels_count_as_no() {
        let mut gate = Gate::default();
        for i in 0..20 {
            let atp = station(
                "TH",
                &[
                    ("fuel:diesel", "yes"),
                    ("fuel:e20", if i < 15 { "yes" } else { "no" }),
                ],
            );
            // The mapper listed three fuels, but not E20.
            let osm = tags(&[
                ("amenity", "fuel"),
                ("fuel:diesel", "yes"),
                ("fuel:octane_91", "yes"),
                ("fuel:octane_95", "yes"),
            ]);
            gate.add(&osm, &[("ptt_th", &atp)]);
        }
        gate.finish();
        let counts =
            |key: &str| gate.counts[&("ptt_th".to_string(), "TH".to_string(), key.to_string())];
        assert_eq!(counts("fuel:e20").agreeing, 5);
        assert_eq!(counts("fuel:e20").differing, 15);
        assert_eq!(counts("fuel:diesel").agreeing, 20);
        assert!(!gate.allows("ptt_th", "TH", "fuel:e20"));
    }

    #[test]
    fn fills_in_missing_keys() {
        let gate = Gate::trusting(&[
            ("eni", "IT", "fuel:diesel"),
            ("eni", "IT", "fuel:lpg"),
            ("eni", "IT", "car_wash"),
        ]);
        let atp = station(
            "IT",
            &[
                ("fuel:diesel", "yes"),
                ("fuel:lpg", "no"),
                ("car_wash", "yes"),
                ("fuel:octane_95", "yes"), // not trusted
                ("fuel:electricity", "yes"),
            ],
        );
        let osm = tags(&[("amenity", "fuel"), ("car_wash", "no")]);
        assert_eq!(
            fuel_changes(&osm, &[("eni", &atp)], &gate),
            [added("fuel:diesel", "yes"), added("fuel:lpg", "no")]
        );
        // Trusted in Italy only.
        let atp = station("SM", &[("fuel:diesel", "yes")]);
        assert!(fuel_changes(&osm, &[("eni", &atp)], &gate).is_empty());
    }

    #[test]
    fn only_on_fuel_stations() {
        let gate = Gate::trusting(&[("eni", "IT", "car_wash")]);
        let atp = station("IT", &[("car_wash", "yes")]);
        let osm = tags(&[("shop", "convenience")]);
        assert!(fuel_changes(&osm, &[("eni", &atp)], &gate).is_empty());
        let atp = tags(&[
            ("shop", "convenience"),
            ("addr:country", "IT"),
            ("car_wash", "yes"),
        ]);
        let osm = tags(&[("amenity", "fuel")]);
        assert!(fuel_changes(&osm, &[("eni", &atp)], &gate).is_empty());
    }

    #[test]
    fn disagreeing_sources_drop_the_key() {
        let gate = Gate::trusting(&[
            ("eni", "IT", "fuel:lpg"),
            ("osservaprezzi", "IT", "fuel:lpg"),
        ]);
        let a = station("IT", &[("fuel:lpg", "yes")]);
        let b = station("IT", &[("fuel:lpg", "no")]);
        let osm = tags(&[("amenity", "fuel")]);
        assert!(fuel_changes(&osm, &[("eni", &a), ("osservaprezzi", &b)], &gate).is_empty());
        assert_eq!(
            fuel_changes(&osm, &[("eni", &a), ("osservaprezzi", &a)], &gate),
            [added("fuel:lpg", "yes")]
        );
    }

    #[test]
    fn other_values_are_left_alone() {
        let gate = Gate::trusting(&[("eni", "IT", "toilets")]);
        let atp = station("IT", &[("toilets", "customers")]);
        let osm = tags(&[("amenity", "fuel")]);
        assert!(fuel_changes(&osm, &[("eni", &atp)], &gate).is_empty());
    }
}
