//! Learns from the addresses of OSM's own features, in one pass over
//! the feature index: how each state-level unit is written in
//! `addr:state` or `addr:province` ([StateConventions], #1185), and
//! which units `addr:city` names and how it spells them ([CityNames],
//! #1188), and the same for the keys of neighbourhoods
//! ([Neighbourhoods]); and which postcodes `addr:postcode` gives where
//! ([Postcodes]).

use super::city_names::CityNames;
use super::neighbourhoods::{self, Neighbourhoods};
use super::postcodes::Postcodes;
use super::state_conventions::{StateConventions, StateKey};
use crate::make_progress_bar;
use crate::matchers::OsmCandidate;
use crate::tables::{AdminLookupStats, AdminTable, OsmFeatures};
use anyhow::Result;
use geo::Centroid;
use indicatif::MultiProgress;
use rayon::prelude::*;
use std::time::Instant;

/// What [learn] learned.
#[derive(Default)]
pub(super) struct Learned {
    pub(super) states: StateConventions,
    pub(super) cities: CityNames,
    pub(super) neighbourhoods: Neighbourhoods,
    pub(super) postcodes: Postcodes,
}

impl Learned {
    fn merge(self, other: Learned) -> Learned {
        Learned {
            states: self.states.merge(other.states),
            cities: self.cities.merge(other.cities),
            neighbourhoods: self.neighbourhoods.merge(other.neighbourhoods),
            postcodes: self.postcodes.merge(other.postcodes),
        }
    }
}

/// Goes over every feature of `osm`, and counts how its `addr:state`,
/// `addr:province`, `addr:city` and the keys of neighbourhoods name
/// the units of `table` around it, and where its `addr:postcode` lies.
/// Logs what it learned.
pub(super) fn learn(
    table: &AdminTable,
    osm: &OsmFeatures,
    progress: &MultiProgress,
) -> Result<Learned> {
    let start = Instant::now();
    let bar = make_progress_bar(
        progress,
        "conflate.addresses",
        osm.index.len() as u64,
        "OSM features",
    );
    let learned = osm
        .index
        .all_refs()
        .try_fold(Learned::default, |mut acc, r| -> Result<_> {
            bar.inc(1);
            acc.states.features += 1;
            let feature = osm.index.get_feature(r)?;
            let candidate = OsmCandidate {
                feature: &feature,
                strings: &osm.strings,
            };
            let mut states: Vec<(StateKey, &str)> = Vec::new();
            let mut city: Option<&str> = None;
            let mut neighbourhoods: Vec<(usize, &str)> = Vec::new();
            let mut postcode: Option<&str> = None;
            let mut house_number = false;
            for (k, v) in candidate.tags() {
                let v = v.trim();
                if v.is_empty() {
                    continue;
                }
                if k == "addr:housenumber" {
                    house_number = true;
                } else if k == "addr:postcode" {
                    postcode = Some(v);
                } else if k == "addr:city" {
                    city = Some(v);
                } else if let Some(i) = neighbourhoods::KEYS.iter().position(|key| *key == k) {
                    neighbourhoods.push((i, v));
                } else if let Some(key) = StateKey::ALL.into_iter().find(|key| key.tag() == k) {
                    states.push((key, v));
                }
            }
            if states.is_empty()
                && city.is_none()
                && neighbourhoods.is_empty()
                && postcode.is_none()
                && !house_number
            {
                return Ok(acc);
            }
            if !states.is_empty() {
                acc.states.features_with_tag += 1;
            }
            let Some(centroid) = candidate.geometry().ok().and_then(|g| g.centroid()) else {
                if !states.is_empty() {
                    acc.states.no_position += 1;
                }
                return Ok(acc);
            };
            let country = osm
                .index
                .country(r)
                .map(|c| c.code_bytes())
                .unwrap_or(*b"--");
            if house_number {
                acc.postcodes.add_address(country, postcode.is_some());
            }
            if let Some(postcode) = postcode {
                acc.postcodes
                    .add(country, postcode, centroid.y(), centroid.x());
            }
            if states.is_empty()
                && city.is_none()
                && (neighbourhoods.is_empty() || !neighbourhoods::named_in(country))
            {
                return Ok(acc);
            }
            let units =
                table.units_at(centroid.y(), centroid.x(), &mut AdminLookupStats::default());
            for (key, value) in states {
                acc.states.add(country, key, value, &units);
            }
            if let Some(city) = city {
                acc.cities.add(country, city, &units);
            }
            for (key, value) in neighbourhoods {
                acc.neighbourhoods.add(country, key, value, &units);
            }
            Ok(acc)
        })
        .try_reduce(Learned::default, |a, b| Ok(a.merge(b)))?;
    bar.finish();
    let learned = Learned {
        postcodes: learned.postcodes.finish(),
        ..learned
    };
    let elapsed_ms = start.elapsed().as_millis() as u64;
    learned.states.log(elapsed_ms);
    super::state_table::log_check(&learned.states);
    learned.cities.log(elapsed_ms);
    learned.neighbourhoods.log();
    learned.postcodes.log(20);
    Ok(learned)
}
