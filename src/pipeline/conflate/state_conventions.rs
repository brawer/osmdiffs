//! Learns from OSM's own addresses how each state-level unit is written
//! in `addr:state` or `addr:province`
//! ([brawer/osmdiffs#1185](https://github.com/brawer/osmdiffs/issues/1185);
//! see `docs/notes/2026-12-13-state-conventions.md`).
//!
//! OSM has no single convention. The key is `addr:state` in the United
//! States, but `addr:province` in Canada and Japan. The value is a code
//! such as `NSW` in Australia, but a name such as `東京都` in Japan, and
//! in Canada it differs from one province to the next. So instead of a
//! table by country, this goes over the OSM features in the feature
//! index, looks up the units each one is in, and counts, for each unit,
//! which key and which form (its `ref`, its `name`, ...) the features
//! use.
//!
//! The output doesn't change yet. The logs are meant to tell us whether
//! the conventions learned this way are clear enough to rewrite ATP's
//! `addr:state`, and whether a rule by country would do as well as one
//! by unit.

use crate::make_progress_bar;
use crate::matchers::OsmCandidate;
use crate::matchers::street::match_key;
use crate::tables::{AdminLookupStats, AdminTable, AdminUnit, NameKind, OsmFeatures};
use anyhow::Result;
use geo::Centroid;
use indicatif::MultiProgress;
use rayon::prelude::*;
use std::collections::HashMap;
use std::time::Instant;

/// A unit's convention needs at least this many OSM features. Below,
/// the country's convention would apply.
pub(super) const MIN_SAMPLES: u64 = 10;

/// How many countries the log lists.
const TOP_COUNTRIES: usize = 60;

/// How many units with mixed conventions the log lists.
const TOP_MIXED_UNITS: usize = 100;

/// A unit counts as mixed if it has at least this many features...
const MIXED_MIN_SAMPLES: u64 = 20;

/// ... and its convention has less than this share of them.
const MIXED_MAX_SHARE: f64 = 0.9;

/// The keys that carry a state-level unit, in the order of [StateKey].
pub(super) const KEYS: [&str; 2] = ["addr:state", "addr:province"];

/// Which of [KEYS] a value came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum StateKey {
    State = 0,
    Province = 1,
}

impl StateKey {
    pub(super) const ALL: [StateKey; 2] = [StateKey::State, StateKey::Province];

    pub(super) fn tag(self) -> &'static str {
        KEYS[self as usize]
    }
}

/// How a value spells the unit it names, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Form {
    /// The unit's `ref`, or its `ISO3166-2` code without the country,
    /// exactly: `NSW`.
    Ref = 0,
    /// Its `name`, exactly: `New South Wales`.
    Name = 1,
    /// One of its `name:<lang>`, exactly: `Genève` for `name:fr`.
    Localized = 2,
    /// Another current name, or one of the above spelled differently,
    /// by match key: `nsw`, `Vic` for `VIC`, `official_name`.
    Folded = 3,
    /// An alternative name, such as `alt_name` or `short_name`.
    Alternative = 4,
    /// A historic name, `old_name`.
    Historic = 5,
}

impl Form {
    const ALL: [Form; 6] = [
        Form::Ref,
        Form::Name,
        Form::Localized,
        Form::Folded,
        Form::Alternative,
        Form::Historic,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Form::Ref => "ref",
            Form::Name => "name",
            Form::Localized => "localized",
            Form::Folded => "folded",
            Form::Alternative => "alternative",
            Form::Historic => "historic",
        }
    }
}

/// The number of (key, form) slots.
pub(super) const SLOTS: usize = StateKey::ALL.len() * Form::ALL.len();

pub(super) fn slot(key: StateKey, form: Form) -> usize {
    key as usize * Form::ALL.len() + form as usize
}

pub(super) fn slot_parts(slot: usize) -> (StateKey, Form) {
    (
        StateKey::ALL[slot / Form::ALL.len()],
        Form::ALL[slot % Form::ALL.len()],
    )
}

/// Such as `addr:province=ref`.
pub(super) fn slot_label(slot: usize) -> String {
    let (key, form) = slot_parts(slot);
    format!("{}={}", key.tag(), form.label())
}

/// The most used slot of `slots`, with its count; the first one on a
/// tie, so the result doesn't depend on hash order.
fn majority(slots: &[u64; SLOTS]) -> Option<(usize, u64)> {
    slots
        .iter()
        .enumerate()
        .filter(|(_, n)| **n > 0)
        .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(&a.0)))
        .map(|(i, n)| (i, *n))
}

/// Where a unit sits in the hierarchy for a tie between units that a
/// value names equally well: the canton of Zürich (`admin_level=4`)
/// over the city (`admin_level=8`), any boundary over a `place` area.
fn rank(kind: &str) -> u16 {
    kind.strip_prefix("admin_level=")
        .and_then(|l| l.parse::<u16>().ok())
        .unwrap_or(100)
}

/// Which of `units` the value names, and how; `None` if it names none.
/// If it names several, the best [Form] wins, then the highest unit.
pub(super) fn classify<'t>(value: &str, units: &[AdminUnit<'t>]) -> Option<(usize, Form)> {
    let mut key: Option<String> = None;
    let mut best: Option<(Form, u16, u64, usize)> = None;
    for (i, unit) in units.iter().enumerate() {
        let form = if unit.reference() == Some(value) {
            Some(Form::Ref)
        } else if unit.name() == value {
            Some(Form::Name)
        } else if unit.localized_names().any(|(_, n)| n == value) {
            Some(Form::Localized)
        } else {
            let key = key.get_or_insert_with(|| match_key(value));
            match unit.match_key(key) {
                Some((NameKind::Current, _)) => Some(Form::Folded),
                Some((NameKind::Alternative, _)) => Some(Form::Alternative),
                Some((NameKind::Historic, _)) => Some(Form::Historic),
                None => None,
            }
        };
        let Some(form) = form else {
            continue;
        };
        let candidate = (form, rank(unit.kind()), unit.feature_id(), i);
        if best.is_none_or(|b| candidate < b) {
            best = Some(candidate);
        }
    }
    best.map(|(form, _, _, i)| (i, form))
}

/// What OSM's features say about one unit.
#[derive(Clone, Debug, Default)]
pub(super) struct UnitCounts {
    pub(super) name: String,
    pub(super) kind: String,
    /// The country of the features, by the first one seen.
    pub(super) country: [u8; 2],
    /// Features by (key, form); see [slot].
    pub(super) slots: [u64; SLOTS],
}

impl UnitCounts {
    pub(super) fn total(&self) -> u64 {
        self.slots.iter().sum()
    }

    /// The unit's convention, if it has at least [MIN_SAMPLES]
    /// features: the (key, form) most of them use, and its share.
    pub(super) fn convention(&self) -> Option<(StateKey, Form, f64)> {
        let total = self.total();
        if total < MIN_SAMPLES {
            return None;
        }
        let (slot, n) = majority(&self.slots)?;
        let (key, form) = slot_parts(slot);
        Some((key, form, n as f64 / total as f64))
    }
}

/// What OSM's features say about one country.
#[derive(Clone, Debug, Default)]
struct CountryCounts {
    /// Values seen: a feature with both keys counts twice.
    values: u64,
    /// Values by key; see [StateKey].
    keys: [u64; 2],
    /// Values that name a unit, by (key, form).
    slots: [u64; SLOTS],
    /// Values that name none of the units around.
    no_match: u64,
    /// Values with no unit around at all.
    no_units: u64,
    /// Values that name a unit, by the unit's kind.
    kinds: HashMap<String, u64>,
}

/// The conventions learned from OSM, by unit and by country.
#[derive(Default)]
pub(super) struct StateConventions {
    /// By the unit's OSM feature id; see `AdminUnit::feature_id`.
    units: HashMap<u64, UnitCounts>,
    countries: HashMap<[u8; 2], CountryCounts>,
    /// OSM features looked at, and those with either key.
    features: u64,
    features_with_tag: u64,
    /// OSM features with either key whose position couldn't be found.
    no_position: u64,
}

impl StateConventions {
    /// Goes over every feature of `osm`, and counts how its
    /// `addr:state` or `addr:province` names the units of `table`
    /// around it. Logs what it learned.
    pub(super) fn learn(
        table: &AdminTable,
        osm: &OsmFeatures,
        progress: &MultiProgress,
    ) -> Result<StateConventions> {
        let start = Instant::now();
        let bar = make_progress_bar(
            progress,
            "conflate.states",
            osm.index.len() as u64,
            "OSM features",
        );
        let learned = osm
            .index
            .all_refs()
            .try_fold(StateConventions::default, |mut acc, r| -> Result<_> {
                bar.inc(1);
                acc.features += 1;
                let feature = osm.index.get_feature(r)?;
                let candidate = OsmCandidate {
                    feature: &feature,
                    strings: &osm.strings,
                };
                let values: Vec<(StateKey, &str)> = candidate
                    .tags()
                    .filter_map(|(k, v)| {
                        let key = StateKey::ALL.into_iter().find(|key| key.tag() == k)?;
                        let v = v.trim();
                        (!v.is_empty()).then_some((key, v))
                    })
                    .collect();
                if values.is_empty() {
                    return Ok(acc);
                }
                acc.features_with_tag += 1;
                let Some(centroid) = candidate.geometry().ok().and_then(|g| g.centroid()) else {
                    acc.no_position += 1;
                    return Ok(acc);
                };
                let country = osm
                    .index
                    .country(r)
                    .map(|c| c.code_bytes())
                    .unwrap_or(*b"--");
                let units =
                    table.units_at(centroid.y(), centroid.x(), &mut AdminLookupStats::default());
                for (key, value) in values {
                    acc.add(country, key, value, &units);
                }
                Ok(acc)
            })
            .try_reduce(StateConventions::default, |a, b| Ok(a.merge(b)))?;
        bar.finish();
        learned.log(start.elapsed().as_millis() as u64);
        Ok(learned)
    }

    /// Counts one value of an OSM feature in `country`, with the units
    /// it is in.
    pub(super) fn add(
        &mut self,
        country: [u8; 2],
        key: StateKey,
        value: &str,
        units: &[AdminUnit],
    ) {
        let counts = self.countries.entry(country).or_default();
        counts.values += 1;
        counts.keys[key as usize] += 1;
        if units.is_empty() {
            counts.no_units += 1;
            return;
        }
        let Some((i, form)) = classify(value, units) else {
            counts.no_match += 1;
            return;
        };
        let unit = &units[i];
        let slot = slot(key, form);
        counts.slots[slot] += 1;
        *counts.kinds.entry(unit.kind().to_string()).or_default() += 1;
        let u = self
            .units
            .entry(unit.feature_id())
            .or_insert_with(|| UnitCounts {
                name: unit.name().to_string(),
                kind: unit.kind().to_string(),
                country,
                slots: [0; SLOTS],
            });
        u.slots[slot] += 1;
    }

    fn merge(mut self, other: StateConventions) -> StateConventions {
        for (id, unit) in other.units {
            match self.units.entry(id) {
                std::collections::hash_map::Entry::Occupied(mut e) => {
                    let mine = e.get_mut();
                    for (a, b) in mine.slots.iter_mut().zip(unit.slots) {
                        *a += b;
                    }
                }
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert(unit);
                }
            }
        }
        for (country, theirs) in other.countries {
            let mine = self.countries.entry(country).or_default();
            mine.values += theirs.values;
            mine.no_match += theirs.no_match;
            mine.no_units += theirs.no_units;
            for (a, b) in mine.keys.iter_mut().zip(theirs.keys) {
                *a += b;
            }
            for (a, b) in mine.slots.iter_mut().zip(theirs.slots) {
                *a += b;
            }
            for (kind, n) in theirs.kinds {
                *mine.kinds.entry(kind).or_default() += n;
            }
        }
        self.features += other.features;
        self.features_with_tag += other.features_with_tag;
        self.no_position += other.no_position;
        self
    }

    /// What OSM's features say about the unit with OSM feature id `id`.
    pub(super) fn unit(&self, id: u64) -> Option<&UnitCounts> {
        self.units.get(&id)
    }

    /// The convention of `country`: the (key, form) slot that most of
    /// its values use.
    pub(super) fn country_convention(&self, country: [u8; 2]) -> Option<usize> {
        majority(&self.countries.get(&country)?.slots).map(|(slot, _)| slot)
    }

    /// How well each rule would predict the (key, form) of the values
    /// of `country` that name a unit: the share that the country's
    /// convention predicts, and the share that the unit's convention
    /// predicts, falling back to the country's for units with fewer
    /// than [MIN_SAMPLES] features.
    fn rule_shares(&self, country: [u8; 2]) -> (f64, f64) {
        let Some(counts) = self.countries.get(&country) else {
            return (0.0, 0.0);
        };
        let matched: u64 = counts.slots.iter().sum();
        let Some((country_slot, country_n)) = majority(&counts.slots) else {
            return (0.0, 0.0);
        };
        let by_unit: u64 = self
            .units
            .values()
            .filter(|u| u.country == country)
            .map(|u| match u.convention() {
                Some(_) => majority(&u.slots).map(|(_, n)| n).unwrap_or(0),
                None => u.slots[country_slot],
            })
            .sum();
        (
            country_n as f64 / matched as f64,
            by_unit as f64 / matched as f64,
        )
    }

    /// Logs a summary, a line for each of the [TOP_COUNTRIES]
    /// countries with the most values, and the [TOP_MIXED_UNITS] units
    /// with the most features that have no clear convention.
    fn log(&self, elapsed_ms: u64) {
        let units_with_convention = self
            .units
            .values()
            .filter(|u| u.convention().is_some())
            .count();
        let sum = |f: fn(&CountryCounts) -> u64| self.countries.values().map(f).sum::<u64>();
        log::info!(
            features = self.features,
            features_with_tag = self.features_with_tag,
            no_position = self.no_position,
            values = sum(|c| c.values),
            addr_state = sum(|c| c.keys[StateKey::State as usize]),
            addr_province = sum(|c| c.keys[StateKey::Province as usize]),
            matched = sum(|c| c.slots.iter().sum()),
            no_match = sum(|c| c.no_match),
            no_units = sum(|c| c.no_units),
            units = self.units.len(),
            units_with_convention = units_with_convention,
            min_samples = MIN_SAMPLES,
            elapsed_ms = elapsed_ms;
            "admin units: learned addr:state conventions from OSM"
        );

        let mut countries: Vec<(&[u8; 2], &CountryCounts)> = self.countries.iter().collect();
        countries.sort_by(|a, b| b.1.values.cmp(&a.1.values).then(a.0.cmp(b.0)));
        for (country, counts) in countries.into_iter().take(TOP_COUNTRIES) {
            let code = String::from_utf8_lossy(country).into_owned();
            let units: Vec<&UnitCounts> = self
                .units
                .values()
                .filter(|u| u.country == *country)
                .collect();
            let mut by_convention: HashMap<usize, u64> = HashMap::new();
            for u in &units {
                if let Some((key, form, _)) = u.convention() {
                    *by_convention.entry(slot(key, form)).or_default() += 1;
                }
            }
            let (country_rule_share, unit_rule_share) = self.rule_shares(*country);
            log::info!(
                country = code.as_str(),
                values = counts.values,
                addr_state = counts.keys[StateKey::State as usize],
                addr_province = counts.keys[StateKey::Province as usize],
                matched = counts.slots.iter().sum::<u64>(),
                no_match = counts.no_match,
                no_units = counts.no_units,
                forms = slots_string(&counts.slots).as_str(),
                kinds = top_string(counts.kinds.iter().map(|(k, n)| (k.clone(), *n)), 3).as_str(),
                country_convention = self
                    .country_convention(*country)
                    .map(slot_label)
                    .unwrap_or_default()
                    .as_str(),
                country_rule_share = round3(country_rule_share),
                unit_rule_share = round3(unit_rule_share),
                units = units.len(),
                units_with_convention = by_convention.values().sum::<u64>(),
                units_by_convention = top_string(
                    by_convention.into_iter().map(|(s, n)| (slot_label(s), n)),
                    SLOTS
                )
                .as_str();
                "admin units: addr:state conventions in {code}"
            );
        }

        let mut mixed: Vec<&UnitCounts> = self
            .units
            .values()
            .filter(|u| u.total() >= MIXED_MIN_SAMPLES)
            .filter(|u| u.convention().is_some_and(|(_, _, s)| s < MIXED_MAX_SHARE))
            .collect();
        log::info!(
            mixed_units = mixed.len(),
            min_samples = MIXED_MIN_SAMPLES,
            max_share = MIXED_MAX_SHARE;
            "admin units: units with mixed addr:state conventions"
        );
        mixed.sort_by(|a, b| b.total().cmp(&a.total()).then(a.name.cmp(&b.name)));
        for u in mixed.into_iter().take(TOP_MIXED_UNITS) {
            let share = u.convention().map(|(_, _, s)| s).unwrap_or_default();
            log::info!(
                country = String::from_utf8_lossy(&u.country).as_ref(),
                name = u.name.as_str(),
                kind = u.kind.as_str(),
                features = u.total(),
                share = round3(share),
                forms = slots_string(&u.slots).as_str();
                "admin units: mixed addr:state convention in {}",
                u.name
            );
        }
    }
}

fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// The non-zero slots of `slots`, most used first, as
/// `addr:state=ref:120,addr:state=name:3`.
pub(super) fn slots_string(slots: &[u64; SLOTS]) -> String {
    top_string(
        slots
            .iter()
            .enumerate()
            .filter(|(_, n)| **n > 0)
            .map(|(i, n)| (slot_label(i), *n)),
        SLOTS,
    )
}

/// The `limit` items with the highest counts, as `a:3,b:1`.
pub(super) fn top_string(items: impl Iterator<Item = (String, u64)>, limit: usize) -> String {
    let mut items: Vec<(String, u64)> = items.collect();
    items.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    items
        .iter()
        .take(limit)
        .map(|(s, n)| format!("{s}:{n}"))
        .collect::<Vec<_>>()
        .join(",")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::{AdminTableWriter, NewAdminUnit};
    use geo::{LineString, MultiPolygon, Polygon};
    use s2::cellid::CellID;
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

    /// Ontario and Nova Scotia, far apart, and Toronto in Ontario.
    fn table(dir: &TempDir) -> anyhow::Result<AdminTable<'static>> {
        let path = dir.path().join("admin.table");
        let mut writer = AdminTableWriter::create(&path, 1)?;
        let cell =
            |lat: f64, lng: f64| CellID::from(s2::latlng::LatLng::from_degrees(lat, lng)).parent(6);
        let ontario = [(cell(44.0, -80.0), false)];
        writer.add(&NewAdminUnit {
            feature_id: 1,
            kind: "admin_level=4",
            name: "Ontario",
            reference: Some("ON"),
            localized: &[("fr", "Ontario")],
            keys: &[
                ("ontario", NameKind::Current, "Ontario"),
                ("on", NameKind::Current, "ON"),
            ],
            geometry: &square(-81.0, 43.0, 2.0),
            covering: &ontario,
        })?;
        writer.add(&NewAdminUnit {
            feature_id: 2,
            kind: "admin_level=8",
            name: "Toronto",
            reference: None,
            localized: &[],
            keys: &[("toronto", NameKind::Current, "Toronto")],
            geometry: &square(-80.5, 43.5, 1.0),
            covering: &ontario,
        })?;
        writer.add(&NewAdminUnit {
            feature_id: 3,
            kind: "admin_level=4",
            name: "Nova Scotia",
            reference: Some("NS"),
            localized: &[("fr", "Nouvelle-Écosse")],
            keys: &[
                ("nova scotia", NameKind::Current, "Nova Scotia"),
                ("nouvelle ecosse", NameKind::Current, "Nouvelle-Écosse"),
                ("ns", NameKind::Current, "NS"),
                ("acadia", NameKind::Historic, "Nova Scotia"),
            ],
            geometry: &square(-64.0, 44.0, 2.0),
            covering: &[(cell(45.0, -63.0), false)],
        })?;
        writer.finish()
    }

    #[test]
    fn test_classify() -> anyhow::Result<()> {
        let dir = TempDir::new()?;
        let table = table(&dir)?;
        let stats = &mut AdminLookupStats::default();
        let on = table.units_at(44.0, -80.0, stats);
        assert_eq!(on.len(), 2);
        let named = |v: &str| classify(v, &on).map(|(i, f)| (on[i].name(), f));
        assert_eq!(named("ON"), Some(("Ontario", Form::Ref)));
        assert_eq!(named("Ontario"), Some(("Ontario", Form::Name)));
        assert_eq!(named("on"), Some(("Ontario", Form::Folded)));
        assert_eq!(named("Toronto"), Some(("Toronto", Form::Name)));
        assert_eq!(named("Quebec"), None);
        let ns = table.units_at(45.0, -63.0, stats);
        let named = |v: &str| classify(v, &ns).map(|(i, f)| (ns[i].name(), f));
        assert_eq!(
            named("Nouvelle-Écosse"),
            Some(("Nova Scotia", Form::Localized))
        );
        assert_eq!(named("Acadia"), Some(("Nova Scotia", Form::Historic)));
        Ok(())
    }

    #[test]
    fn test_learn() -> anyhow::Result<()> {
        let dir = TempDir::new()?;
        let table = table(&dir)?;
        let stats = &mut AdminLookupStats::default();
        let on = table.units_at(44.0, -80.0, stats);
        let ns = table.units_at(45.0, -63.0, stats);
        let mut learned = StateConventions::default();
        let ca = *b"CA";
        for _ in 0..12 {
            learned.add(ca, StateKey::Province, "ON", &on);
        }
        learned.add(ca, StateKey::Province, "Ontario", &on);
        learned.add(ca, StateKey::State, "ON", &on);
        for _ in 0..20 {
            learned.add(ca, StateKey::Province, "Nova Scotia", &ns);
        }
        learned.add(ca, StateKey::Province, "NS", &ns);
        learned.add(ca, StateKey::Province, "Atlantis", &ns);
        learned.add(ca, StateKey::Province, "ON", &[]);

        let ontario = learned.unit(1).expect("Ontario");
        assert_eq!(ontario.total(), 14);
        let (key, form, share) = ontario.convention().expect("convention");
        assert_eq!((key, form), (StateKey::Province, Form::Ref));
        assert_eq!(round3(share), 0.857);
        let (key, form, _) = learned
            .unit(3)
            .expect("Nova Scotia")
            .convention()
            .expect("convention");
        assert_eq!((key, form), (StateKey::Province, Form::Name));

        // Nova Scotia has more features, so the country goes by names,
        // which fits 21 of 35 matched values; by unit, 12 + 20 fit.
        assert_eq!(
            learned.country_convention(ca).map(slot_label).as_deref(),
            Some("addr:province=name")
        );
        let (by_country, by_unit) = learned.rule_shares(ca);
        assert_eq!(round3(by_country), round3(21.0 / 35.0));
        assert_eq!(round3(by_unit), round3(32.0 / 35.0));

        let counts = &learned.countries[&ca];
        assert_eq!(counts.values, 37);
        assert_eq!(counts.no_match, 1);
        assert_eq!(counts.no_units, 1);
        assert_eq!(
            slots_string(&counts.slots),
            "addr:province=name:21,addr:province=ref:13,addr:state=ref:1"
        );

        // Merging two halves gives the same counts.
        let mut other = StateConventions::default();
        other.add(ca, StateKey::Province, "ON", &on);
        let merged = learned.merge(other);
        assert_eq!(merged.unit(1).expect("Ontario").total(), 15);
        assert_eq!(merged.countries[&ca].values, 38);
        merged.log(1);
        Ok(())
    }
}
