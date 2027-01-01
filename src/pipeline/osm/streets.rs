//! Builds the street-name index, a [StreetTable] of the names of
//! OpenStreetMap streets by S2 cell, for confirming the street of an
//! AllThePlaces address
//! ([brawer/osmdiffs#1158](https://github.com/brawer/osmdiffs/issues/1158),
//! stage 3; see `docs/notes/2026-12-08-address-splitting.md`).
//!
//! Decompressing the planet's blobs is the expensive part of reading
//! it, so the first two steps ride along with passes that `prune.rs`
//! makes anyway:
//!
//! 1. While pruning ways, keep the IDs of the [kept_nodes] of every
//!    named street ([street_name]).
//! 2. While pruning nodes, keep the positions of those nodes.
//! 3. Here, in a pass of its own over the ways, write one row for each
//!    S2 cell that a street's kept nodes fall in, and each of its
//!    [match_names]. This needs the positions from step 2, so it can't
//!    ride along.
//!
//! Some streets are mapped as relations instead: `type=multipolygon`
//! relations with any `highway=*` that [street_name] takes, mostly town
//! squares and pedestrian areas (`highway=pedestrian`), or with
//! `place=square`
//! ([brawer/osmdiffs#1213](https://github.com/brawer/osmdiffs/issues/1213)).
//! The relation pass of pruning, which reads every relation anyway,
//! writes the names of such a [street_relation_name] by its outer
//! member ways ([StreetRelations]); the way pruning keeps the
//! [kept_nodes] of those ways as it does for streets; and the pass here
//! writes the relation's names for the cells of its member ways.
//!
//! A road without a name, such as a motorway, goes by its `ref`, and a
//! road with a name can also be found by its `ref`, so that `SS 16 KM
//! 309+314` finds `Strada Statale 16 Adriatica`; see
//! `matchers::address::milestone`.
//!
//! A street with `name:full`, as Utah tags its grid streets (`name=800
//! South`, `name:full=West 800 South`), can also be found by its full
//! name, which then is the name that `conflate` writes; see
//! [full_names].
//!
//! Many roads in the US have no `name`, only a `ref` (`US 70`), while
//! addresses, OSM's own too, use the postal name (`Highway 70 S`).
//! So the `addr:street` of OSM's nodes and ways goes into an index of
//! its own, the address-street index ([addr_streets_path]), which
//! `conflate` asks when no street nearby has the name
//! ([brawer/osmdiffs#1268](https://github.com/brawer/osmdiffs/issues/1268)).
//! OSM France keeps many addresses as the houses of `associatedStreet`
//! relations instead, without `addr:street`; for these, the street is
//! the relation's name. The relation pass of pruning writes the houses
//! ([AssociatedStreets]), the node pass of pruning and the way pass
//! here look up the addresses without `addr:street` in them
//! ([brawer/osmdiffs#1310](https://github.com/brawer/osmdiffs/issues/1310)).
//!
//! `conflate` looks streets up in the index for the `address` column of
//! `conflated.parquet`; see `pipeline::conflate::address`.

use super::BlobReader;
use super::prune::Prunings;
use super::{RelationMemberType, encode_feature_id};
use crate::make_progress_bar;
use crate::matchers::street::match_key;
use crate::pipeline::{EXTERNAL_SORT_CHUNK_BYTES, earliest_modified};
use crate::tables::{Edge, GraphTable, STREET_CELL_LEVEL, StreetTable};
use crate::utils::countries::country;
use anyhow::{Ok, Result};
use ext_sort::{ExternalSorter, ExternalSorterBuilder, buffer::mem::MemoryLimitedBufferBuilder};
use indicatif::MultiProgress;
use osm_pbf_iter::{Blob, Primitive, PrimitiveBlock};
use rayon::prelude::*;
use s2::cellid::CellID;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::sync_channel;
use std::thread;
use std::time::SystemTime;

/// Besides its first and last node, a street keeps every this many'th
/// node. The index only needs the cells of about 1 km that a street
/// passes through, and a lookup also takes the neighbouring cells, so
/// small gaps don't matter.
const KEEP_EVERY_NTH_NODE: usize = 8;

/// Path, within `workdir`, of the street-name index.
pub(crate) fn path(workdir: &Path) -> PathBuf {
    workdir.join("osm-streets.table")
}

/// Path, within `workdir`, of the neighbourhood-name index, a
/// [StreetTable] of the neighbourhood names that OSM uses, by S2 cell:
/// the `addr:neighbourhood` and `addr:place` of nodes and ways, and the
/// `name` of `place=neighbourhood`, `quarter` and `suburb` nodes.
/// `conflate` spells the neighbourhood of an address as OSM does
/// around it, and the microdistrict of an address without a street,
/// which OSM often maps by nothing but `addr:place`.
pub(crate) fn neighbourhoods_path(workdir: &Path) -> PathBuf {
    workdir.join("osm-neighbourhoods.table")
}

/// Path, within `workdir`, of the neighbourhood names of nodes, one
/// `cell\tname` line each, which `prune.rs` collects while it reads
/// the nodes anyway.
pub(super) fn neighbourhood_nodes_path(workdir: &Path) -> PathBuf {
    workdir.join("osm-prune.neighbourhood-nodes")
}

/// Path, within `workdir`, of the address-street index, a
/// [StreetTable] of the `addr:street` values of OSM's nodes and ways,
/// or the name of the `associatedStreet` relation that a node or way
/// without `addr:street` is a house of ([AssociatedStreets]), by S2
/// cell, each with itself as `match_name`. A name goes into a
/// cell only if at least [MIN_ADDRESSES_PER_STREET] addresses there
/// have it, so that a single typo doesn't become a street; see
/// [single_addr_streets_path] for the others. `conflate`
/// asks it for a street that the street-name index doesn't know, as
/// a road that OSM only knows by its `ref`
/// ([brawer/osmdiffs#1268](https://github.com/brawer/osmdiffs/issues/1268)).
pub(crate) fn addr_streets_path(workdir: &Path) -> PathBuf {
    workdir.join("osm-addr-streets.table")
}

/// Path, within `workdir`, of the single-address-street index, a
/// [StreetTable] as the address-street index ([addr_streets_path]),
/// but of the names that only one address in a cell has, and only in
/// [SINGLE_ADDRESS_COUNTRIES]. `conflate` asks it there when nothing
/// else finds a street, so that the spellings of single addresses
/// (`Avenida República` for `Avenida da República`) never stand in
/// for a road or for what several addresses agree on
/// ([brawer/osmdiffs#1400](https://github.com/brawer/osmdiffs/issues/1400)).
pub(crate) fn single_addr_streets_path(workdir: &Path) -> PathBuf {
    workdir.join("osm-single-addr-streets.table")
}

/// Path, within `workdir`, of the `addr:street` of nodes, one
/// `cell\tname` line each, which `prune.rs` collects while it reads
/// the nodes anyway.
pub(super) fn addr_street_nodes_path(workdir: &Path) -> PathBuf {
    workdir.join("osm-prune.addr-street-nodes")
}

/// Path, within `workdir`, of the house-number index, a [StreetTable]
/// of the addresses of OSM's nodes and ways in Czechia and Slovakia
/// that have both an `addr:conscriptionnumber` and an
/// `addr:streetnumber`, by S2 cell: `name` is the `addr:street`, and
/// `match_name` the two numbers as `1503/9`; see [house_number].
/// `conflate` asks it which of the two numbers a single number on that
/// street is, and gives the other one too: `Kláštorná ulica 5` where
/// OSM has `18/5` nearby
/// ([brawer/osmdiffs#1307](https://github.com/brawer/osmdiffs/issues/1307)).
/// It also holds the blocks of Japanese addresses: `name` is the
/// district and `match_name` the block number; see [block_address].
pub(crate) fn house_numbers_path(workdir: &Path) -> PathBuf {
    workdir.join("osm-house-numbers.table")
}

/// Path, within `workdir`, of the [house_number]s of nodes, one
/// `cell\tstreet\tnumbers` line each, which `prune.rs` collects while
/// it reads the nodes anyway.
pub(super) fn house_number_nodes_path(workdir: &Path) -> PathBuf {
    workdir.join("osm-prune.house-number-nodes")
}

/// The `addr:street` and the two numbers, as `1503/9`, of an OSM
/// element with `tags`, if it has an `addr:conscriptionnumber` of
/// digits, an `addr:streetnumber` of digits with at most one letter
/// after them, and no `addr:housenumber` other than the two together.
/// Only Czech and Slovak addresses are tagged so, and nothing else
/// needs checking for the country.
pub(super) fn house_number<'t>(
    tags: impl Iterator<Item = (&'t str, &'t str)>,
) -> Option<(&'t str, String)> {
    let (mut street, mut conscription, mut number, mut house) = (None, None, None, None);
    for (key, value) in tags {
        let value = value.trim();
        match key {
            "addr:street" => street = Some(value),
            "addr:conscriptionnumber" => conscription = Some(value),
            "addr:streetnumber" => number = Some(value),
            "addr:housenumber" => house = Some(value),
            _ => {}
        }
    }
    let (street, conscription, number) = (street?, conscription?, number?);
    let digits = |s: &str| !s.is_empty() && s.len() <= 6 && s.bytes().all(|b| b.is_ascii_digit());
    let letter = number.trim_start_matches(|c: char| c.is_ascii_digit());
    let numbers = format!("{conscription}/{number}");
    let ok = !street.is_empty()
        && !street.contains(['\t', '\n', '\r'])
        && digits(conscription)
        && !conscription.starts_with('0')
        && digits(&number[..number.len() - letter.len()])
        && letter.chars().count() <= 1
        && letter.chars().all(char::is_alphabetic)
        && house.is_none_or(|h| h.eq_ignore_ascii_case(&numbers));
    ok.then_some((street, numbers))
}

/// The district and block of a Japanese address of an OSM element with
/// `tags`, for the house-number index: the `addr:quarter` and
/// `addr:neighbourhood` together, as in `上山梨` and `四丁目` or just
/// `上山梨四丁目`, and the `addr:block_number` in ASCII digits without
/// leading zeros, from `１２` or `12番`. `None` unless both are there,
/// the district has no tab or line break, and the block is a number of
/// at most four digits. `conflate` asks for these to confirm that a
/// short form such as `4-1-1` is a block that OSM knows in that
/// district; see `Streets::lookup_japanese` in `conflate/address/japanese.rs`.
pub(super) fn block_address<'t>(
    tags: impl Iterator<Item = (&'t str, &'t str)>,
) -> Option<(String, String)> {
    let (mut quarter, mut neighbourhood, mut block) = (None, None, None);
    for (key, value) in tags {
        let value = value.trim();
        match key {
            "addr:quarter" => quarter = Some(value),
            "addr:neighbourhood" => neighbourhood = Some(value),
            "addr:block_number" => block = Some(value),
            _ => {}
        }
    }
    let district = format!(
        "{}{}",
        quarter.unwrap_or_default(),
        neighbourhood.unwrap_or_default()
    );
    let block = crate::matchers::address::japanese_key(block?);
    let block = block.strip_suffix('番').unwrap_or(&block);
    let block = block.trim_start_matches('0');
    let ok = !district.is_empty()
        && !district.contains(['\t', '\n', '\r'])
        && (1..=4).contains(&block.len())
        && block.bytes().all(|b| b.is_ascii_digit());
    ok.then(|| (district, block.to_string()))
}

/// How many of OSM's addresses in a cell of the address-street index
/// need to have an `addr:street` for it to go into the index.
pub(crate) const MIN_ADDRESSES_PER_STREET: usize = 2;

/// Countries where the `addr:street` of a single address in a cell
/// goes into the single-address-street index
/// ([single_addr_streets_path]). OSM
/// Brazil and Portugal have few addresses, and many streets there are
/// in OSM only as the `addr:street` of one: of the lines that named
/// such a street within 1 km but weren't found, 244 of 264 in Portugal
/// and 105 of 124 in southeast Brazil had only one OSM address of that
/// name nearby (2026-12-31,
/// [brawer/osmdiffs#1400](https://github.com/brawer/osmdiffs/issues/1400)).
/// The same goes for Romania: of 401 such lines, 131 had only one OSM
/// address of that name within 1 km and no road (geo2day, 2026-12-30).
const SINGLE_ADDRESS_COUNTRIES: &[&str] = &["BR", "PT", "RO"];

/// Whether `line`, a `cell\tname` line of [count_addr_streets] that
/// only one address has, goes into the single-address-street index,
/// as its cell is in one of [SINGLE_ADDRESS_COUNTRIES].
fn single_address_counts(line: &str) -> bool {
    let Some(cell) = line.split('\t').next().and_then(|c| c.parse::<u64>().ok()) else {
        return false;
    };
    let ll = s2::latlng::LatLng::from(CellID(cell));
    country(ll.lng.deg(), ll.lat.deg())
        .is_some_and(|c| SINGLE_ADDRESS_COUNTRIES.contains(&c.code()))
}

/// The `addr:street` of an OSM element with `tags`, trimmed, if it
/// has one; `None` if it is empty or has a tab or line break.
pub(super) fn addr_street<'t>(tags: impl Iterator<Item = (&'t str, &'t str)>) -> Option<&'t str> {
    for (key, value) in tags {
        if key == "addr:street" {
            let value = value.trim();
            return (!value.is_empty() && !value.contains(['\t', '\n', '\r'])).then_some(value);
        }
    }
    None
}

/// Path, within `workdir`, of the place-name index, a [StreetTable] of
/// the names of OSM's place nodes (`place=city`, `town`, `village`,
/// `suburb` and such), by S2 cell: the cell that holds the node, at
/// [PLACE_COARSE_LEVEL] for cities and towns and [PLACE_FINE_LEVEL] for
/// smaller places. A row's `match_name` is already folded by
/// [match_key]. `conflate` recognises the names of places around a
/// feature in its one-line address, such as `Pretoria` or `Sandton`
/// ([brawer/osmdiffs#1198](https://github.com/brawer/osmdiffs/issues/1198)).
pub(crate) fn places_path(workdir: &Path) -> PathBuf {
    workdir.join("osm-places.table")
}

/// Path, within `workdir`, of the names of place nodes, one
/// `cell\tname\tmatch_name` line each, which `prune.rs` collects while
/// it reads the nodes anyway.
pub(super) fn place_nodes_path(workdir: &Path) -> PathBuf {
    workdir.join("osm-prune.place-nodes")
}

/// The S2 level at which the place-name index keeps cities and towns.
/// A cell at level 9 is about 18 km across, so the cell of a point and
/// the eight around it reach at least that far in every direction.
pub(crate) const PLACE_COARSE_LEVEL: u64 = 9;

/// The S2 level at which it keeps other places: about 2 km across.
pub(crate) const PLACE_FINE_LEVEL: u64 = 12;

/// The `place` values of nodes that go into the place-name index, and
/// their level. `locality`, often a field or a pass, and
/// `isolated_dwelling` are left out.
const PLACE_LEVELS: &[(&str, u64)] = &[
    ("city", PLACE_COARSE_LEVEL),
    ("town", PLACE_COARSE_LEVEL),
    ("borough", PLACE_FINE_LEVEL),
    ("hamlet", PLACE_FINE_LEVEL),
    ("neighbourhood", PLACE_FINE_LEVEL),
    ("quarter", PLACE_FINE_LEVEL),
    ("suburb", PLACE_FINE_LEVEL),
    ("village", PLACE_FINE_LEVEL),
];

/// The place-name index rows of a node at `lat`, `lng` with `tags`:
/// its cell, its `name`, and the [match_key] of each of its names
/// (`name`, `name:<lang>`, `official_name`, `alt_name`, `short_name`,
/// `loc_name`; several may be separated by `;`), without repeats.
/// Empty unless the node is a named place of [PLACE_LEVELS].
pub(super) fn place_rows<'t>(
    lat: f64,
    lng: f64,
    tags: impl Iterator<Item = (&'t str, &'t str)>,
) -> Vec<(u64, &'t str, String)> {
    let tags: Vec<(&str, &str)> = tags.collect();
    let Some(level) = tags
        .iter()
        .find(|(k, _)| *k == "place")
        .and_then(|(_, v)| PLACE_LEVELS.iter().find(|(p, _)| p == v))
        .map(|(_, level)| *level)
    else {
        return Vec::new();
    };
    let Some(name) = tags
        .iter()
        .find(|(k, _)| *k == "name")
        .map(|(_, v)| v.trim())
        .filter(|v| !v.is_empty())
    else {
        return Vec::new();
    };
    let is_name_key = |key: &str| {
        let base = key.split_once(':').map_or(key, |(base, _)| base);
        matches!(
            base,
            "name" | "official_name" | "alt_name" | "short_name" | "loc_name"
        )
    };
    let mut keys: Vec<String> = tags
        .iter()
        .filter(|(k, _)| is_name_key(k))
        .flat_map(|(_, v)| v.split(';'))
        .map(match_key)
        .filter(|k| !k.is_empty())
        .collect();
    keys.sort_unstable();
    keys.dedup();
    let cell = CellID::from(s2::latlng::LatLng::from_degrees(lat, lng))
        .parent(level)
        .0;
    keys.into_iter().map(|key| (cell, name, key)).collect()
}

/// The neighbourhood names of an OSM element with `tags`: its
/// `addr:neighbourhood` and `addr:place`, and the `name` of a
/// `place=neighbourhood`, `quarter` or `suburb`. Many microdistricts
/// (*микрорайон*) are mapped by nothing but the `addr:place` of their
/// buildings, as in `addr:place=Аксай 4-й микрорайон`
/// ([brawer/osmdiffs#1222](https://github.com/brawer/osmdiffs/issues/1222)).
pub(super) fn neighbourhood_names<'t>(
    tags: impl Iterator<Item = (&'t str, &'t str)>,
) -> Vec<&'t str> {
    let mut addr = None;
    let mut addr_place = None;
    let mut place = None;
    let mut name = None;
    for (key, value) in tags {
        match key {
            "addr:neighbourhood" => addr = Some(value),
            "addr:place" => addr_place = Some(value),
            "place" => place = Some(value),
            "name" => name = Some(value),
            _ => {}
        }
    }
    let place_name = name.filter(|_| matches!(place, Some("neighbourhood" | "quarter" | "suburb")));
    let mut names: Vec<&str> = [addr, addr_place, place_name]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .collect();
    let mut seen = Vec::with_capacity(names.len());
    names.retain(|n| {
        let new = !seen.contains(n);
        seen.push(*n);
        new
    });
    names
}

/// The S2 cell of the street-name index that contains `lat`, `lng`.
pub(super) fn cell(lat: f64, lng: f64) -> u64 {
    CellID::from(s2::latlng::LatLng::from_degrees(lat, lng))
        .parent(STREET_CELL_LEVEL)
        .0
}

/// Path, within `workdir`, of the [StreetRelations], which the
/// relation pass of `prune.rs` writes.
pub(super) fn relations_path(workdir: &Path) -> PathBuf {
    workdir.join("osm-prune.street-relations")
}

/// The `name` of a way if it is a named street: a `highway=*` way,
/// other than one that doesn't exist on the ground (`proposed`,
/// `abandoned`, `razed`) or isn't a street (`platform`, `bus_stop`,
/// `services`, `rest_area`, `elevator`), or a `place=square` without
/// a `highway` tag. A road without a `name` but with a `ref`, such as
/// `N-630`, goes by its first `ref`, so that an address on a road and
/// kilometre (`N-630, Km 177`) can find it.
pub(super) fn street_name<'t>(tags: impl Iterator<Item = (&'t str, &'t str)>) -> Option<&'t str> {
    let mut highway = None;
    let mut place = None;
    let mut name = None;
    let mut road_ref = None;
    for (key, value) in tags {
        match key {
            "highway" => highway = Some(value),
            "place" => place = Some(value),
            "name" => name = Some(value),
            "ref" => road_ref = road_refs(value).into_iter().next(),
            _ => {}
        }
    }
    let name = name.filter(|n| !n.trim().is_empty()).or(road_ref);
    let street = match highway {
        Some(highway) => !matches!(
            highway,
            "proposed"
                | "abandoned"
                | "razed"
                | "platform"
                | "bus_stop"
                | "services"
                | "rest_area"
                | "elevator"
        ),
        None => place == Some("square"),
    };
    name.filter(|n| street && !n.trim().is_empty())
}

/// The `name` of a relation if it is a street mapped as a relation: a
/// `type=multipolygon` whose tags make it a [street_name], with any
/// `highway=*` that ways may have, such as a town square with
/// `highway=pedestrian`, or with `place=square`.
pub(super) fn street_relation_name<'t>(tags: &[(&'t str, &'t str)]) -> Option<&'t str> {
    if !tags.contains(&("type", "multipolygon")) {
        return None;
    }
    street_name(tags.iter().copied())
}

/// Whether a member of a street relation with `role` outlines it. The
/// `inner` rings of a square are holes, such as a fountain or a
/// building in its middle.
pub(super) fn is_street_relation_way(role: &str) -> bool {
    matches!(role, "outer" | "")
}

/// The names under which the index files a street with `name` and
/// `tags`: its [match_names], and the numbers in its `ref`, as in
/// `SS16`, for addresses on a road and kilometre (`SS 16 KM 309+314`).
pub(super) fn index_names<'t>(name: &'t str, tags: &[(&'t str, &'t str)]) -> Vec<&'t str> {
    let mut names = match_names(name, tags.iter().copied());
    for (key, value) in tags {
        if *key == "ref" {
            for road_ref in road_refs(value) {
                if !names.contains(&road_ref) {
                    names.push(road_ref);
                }
            }
        }
    }
    names
}

/// The names of the streets that OSM maps as relations
/// ([street_relation_name]), by the IDs of their outer member ways:
/// for each way, the `(relation, name, match_name)` triples of
/// [index_names] of the relations it outlines, where `relation` is the
/// relation's feature ID ([encode_feature_id]). The planet has some
/// 58,000 such relations (December 2026), so this fits in memory.
pub struct StreetRelations {
    path: PathBuf,
    relations: u64,
    ways: HashMap<u64, Vec<(u64, String, String)>>,
}

/// The first line of a [StreetRelations] file, before the count of
/// relations. Files from before the relation IDs start with
/// `# relations\t` and have no relation column.
const STREET_RELATIONS_HEADER: &str = "# street-relations\t";

impl StreetRelations {
    /// Writes `rows`, of `(way_id, relation_id, name, match_name)`, to
    /// `path` as lines `way_id\trelation\tname\tmatch_name`, where
    /// `relation` is the relation's feature ID ([encode_feature_id]),
    /// and opens the result. `relations` is how many relations the rows
    /// come from, for logging. Names with a tab or a line break are
    /// left out.
    pub(super) fn create(
        rows: impl Iterator<Item = (u64, u64, String, String)>,
        relations: u64,
        path: &Path,
    ) -> Result<StreetRelations> {
        let tmp = path.with_extension("tmp");
        let mut writer = BufWriter::new(File::create(&tmp)?);
        writeln!(writer, "{STREET_RELATIONS_HEADER}{relations}")?;
        let bad = |s: &str| s.contains(['\t', '\n', '\r']);
        for (way, relation, name, match_name) in rows {
            if !bad(&name) && !bad(&match_name) {
                let relation = encode_feature_id(RelationMemberType::Relation, relation);
                writeln!(writer, "{way}\t{relation}\t{name}\t{match_name}")?;
            }
        }
        writer.flush()?;
        drop(writer);
        std::fs::rename(&tmp, path)?;
        Self::open(path)
    }

    /// Opens a file written by [StreetRelations::create].
    pub(super) fn open(path: &Path) -> Result<StreetRelations> {
        let mut relations = 0;
        let mut with_ids = false;
        let mut ways: HashMap<u64, Vec<(u64, String, String)>> = HashMap::new();
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            if let Some(count) = line.strip_prefix(STREET_RELATIONS_HEADER) {
                relations = count.parse()?;
                with_ids = true;
                continue;
            }
            if let Some(count) = line.strip_prefix("# relations\t") {
                relations = count.parse()?;
                continue;
            }
            let (way, rest) = line.split_once('\t').unwrap_or_default();
            let (relation, rest) = if with_ids {
                let (relation, rest) = rest.split_once('\t').unwrap_or_default();
                (relation.parse()?, rest)
            } else {
                (0, rest)
            };
            if let Some((name, match_name)) = rest.split_once('\t') {
                let triple = (relation, name.to_string(), match_name.to_string());
                let names = ways.entry(way.parse()?).or_default();
                if !names.contains(&triple) {
                    names.push(triple);
                }
            }
        }
        Ok(StreetRelations {
            path: path.to_path_buf(),
            relations,
            ways,
        })
    }

    /// How many street relations there are.
    pub fn relations(&self) -> u64 {
        self.relations
    }

    /// How many ways outline them.
    pub fn way_count(&self) -> usize {
        self.ways.len()
    }

    /// Whether `way` outlines a street relation.
    pub(super) fn contains(&self, way: u64) -> bool {
        self.ways.contains_key(&way)
    }

    /// The `(relation, name, match_name)` triples of the street
    /// relations that `way` outlines, with `relation` as a feature ID
    /// ([encode_feature_id]); empty if it outlines none.
    pub(super) fn names(&self, way: u64) -> &[(u64, String, String)] {
        self.ways.get(&way).map(Vec::as_slice).unwrap_or_default()
    }

    /// When the file was last written.
    pub(super) fn modified(&self) -> Result<SystemTime> {
        Ok(std::fs::metadata(&self.path)?.modified()?)
    }
}

/// Path, within `workdir`, of the houses of the [AssociatedStreets],
/// which the relation pass of `prune.rs` writes.
pub(super) fn associated_houses_path(workdir: &Path) -> PathBuf {
    workdir.join("osm-prune.associated-street-houses")
}

/// Path, within `workdir`, of the names of the [AssociatedStreets],
/// which the relation pass of `prune.rs` writes.
pub(super) fn associated_names_path(workdir: &Path) -> PathBuf {
    workdir.join("osm-prune.associated-street-names")
}

/// The `name` of a relation if it is a `type=associatedStreet`, the
/// way OSM France keeps many of its addresses: the houses are members
/// with no `addr:street` of their own, and the street is the
/// relation's `name`
/// ([brawer/osmdiffs#1310](https://github.com/brawer/osmdiffs/issues/1310)).
/// A relation without a `name` may have the street as `addr:street`,
/// as 364 of Brittany's 23,431 do (December 2026). `None` if the name
/// is empty or has a tab or line break.
pub(super) fn associated_street_name<'t>(tags: &[(&'t str, &'t str)]) -> Option<&'t str> {
    if !tags.contains(&("type", "associatedStreet")) {
        return None;
    }
    let value = |wanted: &str| {
        tags.iter()
            .find(|(key, _)| *key == wanted)
            .map(|(_, value)| value.trim())
            .filter(|value| !value.is_empty())
    };
    let name = value("name").or_else(|| value("addr:street"))?;
    (!name.contains(['\t', '\n', '\r'])).then_some(name)
}

/// Whether a member of an `associatedStreet` relation with `role` is a
/// house on the street. Mappers use `house`, and a few `address`.
pub(super) fn is_associated_house(role: &str) -> bool {
    matches!(role, "house" | "address")
}

/// Whether an OSM element with `tags` is an address that may get its
/// street from an `associatedStreet` relation: it has an
/// `addr:housenumber` but no `addr:street`. Looking up only these keeps
/// the lookups in [AssociatedStreets] few.
pub(super) fn lacks_addr_street<'t>(tags: impl Iterator<Item = (&'t str, &'t str)>) -> bool {
    let (mut number, mut street) = (false, false);
    for (key, _) in tags {
        match key {
            "addr:housenumber" => number = true,
            "addr:street" => street = true,
            _ => {}
        }
    }
    number && !street
}

/// The houses of OSM's `associatedStreet` relations
/// ([associated_street_name]), for the address-street index: which
/// relations each house is in, as a [GraphTable] from the house's
/// feature ID ([encode_feature_id]) to the relation ID, and the
/// relations' names. The planet has some 580,000 such relations with
/// 8.5 million houses (December 2026), mostly in France, so the houses
/// stay on disk and only the names are held in memory.
pub struct AssociatedStreets<'a> {
    houses: GraphTable<'a>,
    names: HashMap<u64, String>,
    names_path: PathBuf,
}

impl<'a> AssociatedStreets<'a> {
    /// Writes `houses`, of `(feature_id, relation_id)`, and `names`, of
    /// `(relation_id, name)`, to `houses_path` and `names_path`, and
    /// opens the result.
    pub(super) fn create(
        houses: impl Iterator<Item = (u64, u64)>,
        names: impl Iterator<Item = (u64, String)>,
        workdir: &Path,
        houses_path: &Path,
        names_path: &Path,
        chunk_bytes: usize,
    ) -> Result<AssociatedStreets<'a>> {
        // The houses first: in `prune.rs`, `names` only ends once the
        // relations have all been read.
        let edges = houses.map(|(child, parent)| Edge { child, parent });
        GraphTable::create(edges, workdir, houses_path, chunk_bytes)?;
        let mut tmp = names_path.to_path_buf();
        tmp.add_extension("tmp");
        let mut writer = BufWriter::new(File::create(&tmp)?);
        for (relation, name) in names {
            writeln!(writer, "{relation}\t{name}")?;
        }
        writer.into_inner()?.sync_all()?;
        std::fs::rename(&tmp, names_path)?;
        Self::open(houses_path, names_path)
    }

    /// Opens the files written by [AssociatedStreets::create].
    pub(super) fn open(houses_path: &Path, names_path: &Path) -> Result<AssociatedStreets<'a>> {
        let mut names = HashMap::new();
        for line in BufReader::new(File::open(names_path)?).lines() {
            let line = line?;
            if let Some((relation, name)) = line.split_once('\t') {
                names.insert(relation.parse()?, name.to_string());
            }
        }
        Ok(AssociatedStreets {
            houses: GraphTable::open(houses_path)?,
            names,
            names_path: names_path.to_path_buf(),
        })
    }

    /// How many `associatedStreet` relations there are.
    pub fn relations(&self) -> usize {
        self.names.len()
    }

    /// How many house memberships there are; a house in two relations
    /// counts twice.
    pub fn house_count(&self) -> usize {
        self.houses.edge_count()
    }

    /// The names of the `associatedStreet` relations that the element
    /// with `feature_id` ([encode_feature_id]) is a house of, each once.
    pub(super) fn names(&self, feature_id: u64) -> Vec<&str> {
        let mut names: Vec<&str> = Vec::new();
        for relation in self.houses.parents(feature_id) {
            if let Some(name) = self.names.get(&relation)
                && !names.contains(&name.as_str())
            {
                names.push(name);
            }
        }
        names
    }

    /// When the files were last written.
    pub(super) fn modified(&self) -> Result<SystemTime> {
        let houses = self.houses.modified()?;
        let names = std::fs::metadata(&self.names_path)?.modified()?;
        Ok(houses.max(names))
    }
}

/// The road numbers in a `ref` value: `SS16` and `E55` for `SS16;E55`.
pub(super) fn road_refs(value: &str) -> Vec<&str> {
    value
        .split(';')
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .collect()
}

/// The names by which a street with `name` may be found: `name` itself,
/// and each of its names in one language or script (`name:fr`,
/// `name:sr-Latn`, `name:zh-Hant-TW`) that differs from it. So ATP's
/// Latin `Ulica Kralja Petra` finds the Serbian `Улица Краља Петра`,
/// and `Rue de Boujean` finds `Rue de Boujean / Bözingenstrasse` in
/// Biel/Bienne.
pub(super) fn match_names<'t>(
    name: &'t str,
    tags: impl Iterator<Item = (&'t str, &'t str)>,
) -> Vec<&'t str> {
    let mut names = vec![name];
    for (key, value) in tags {
        if is_language_name_key(key) && !value.trim().is_empty() && !names.contains(&value) {
            names.push(value);
        }
    }
    names
}

/// The full names of a street, as Utah tags its grid streets: `name`
/// is `800 South`, and `name:full` is `West 800 South`, as addresses
/// write it, with the `name:prefix` that tells the street's east and
/// west parts apart. The index files a full name under itself, so
/// that `conflate` spells the street as the address does, as OSM's own
/// addresses there do too.
pub(super) fn full_names<'t>(tags: &[(&'t str, &'t str)]) -> Vec<&'t str> {
    let mut names = Vec::new();
    for (key, value) in tags {
        if *key == "name:full" {
            for full in value.split(';').map(str::trim) {
                if !full.is_empty() && !names.contains(&full) {
                    names.push(full);
                }
            }
        }
    }
    names
}

/// Whether `key` is `name:` and a language tag, such as `name:fr`,
/// `name:sr-Latn` or `name:zh-Hant-TW`, unlike `name:etymology` or
/// `name:left`.
pub(super) fn is_language_name_key(key: &str) -> bool {
    let Some(tag) = key.strip_prefix("name:") else {
        return false;
    };
    let mut parts = tag.split('-');
    let lang = parts.next().unwrap_or_default();
    (2..=3).contains(&lang.len())
        && lang.bytes().all(|b| b.is_ascii_lowercase())
        && parts.all(|p| (2..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// The nodes of a street that the index keeps: the first, the last, and
/// every [KEEP_EVERY_NTH_NODE]th in between.
pub(super) fn kept_nodes(refs: &[i64]) -> impl Iterator<Item = u64> + '_ {
    let last = refs.len().saturating_sub(1);
    refs.iter()
        .enumerate()
        .filter(move |(i, _)| i % KEEP_EVERY_NTH_NODE == 0 || *i == last)
        .filter(|(_, id)| **id > 0)
        .map(|(_, id)| *id as u64)
}

/// Counts the `(cell, addr:street)` pairs of `rows`, one for each of
/// OSM's addresses, and writes those that at least
/// [MIN_ADDRESSES_PER_STREET] addresses have to `out`, one
/// `cell\tname` line each, sorted, and those that only one has in
/// [SINGLE_ADDRESS_COUNTRIES] to `single_out`. `chunk_bytes` bounds
/// the memory of the external sort, which spills to `workdir`.
fn count_addr_streets(
    rows: impl Iterator<Item = (u64, String)>,
    workdir: &Path,
    out: &Path,
    single_out: &Path,
    chunk_bytes: usize,
) -> Result<()> {
    let sorter: ExternalSorter<String, std::io::Error, MemoryLimitedBufferBuilder> =
        ExternalSorterBuilder::new()
            .with_tmp_dir(workdir)
            .with_buffer(MemoryLimitedBufferBuilder::new(chunk_bytes as u64))
            .build()?;
    let lines = rows.map(|(cell, name)| std::io::Result::Ok(format!("{cell}\t{name}")));
    let mut tmp = out.to_path_buf();
    tmp.add_extension("tmp");
    let mut single_tmp = single_out.to_path_buf();
    single_tmp.add_extension("tmp");
    let mut writer = BufWriter::new(File::create(&tmp)?);
    let mut single_writer = BufWriter::new(File::create(&single_tmp)?);
    let mut last: Option<(String, usize)> = None;
    let mut flush = |last: Option<(String, usize)>| -> Result<()> {
        match last {
            Some((line, count)) if count >= MIN_ADDRESSES_PER_STREET => {
                writeln!(writer, "{line}")?;
            }
            Some((line, _)) if single_address_counts(&line) => {
                writeln!(single_writer, "{line}")?;
            }
            _ => {}
        }
        Ok(())
    };
    for line in sorter.sort(lines)? {
        let line = line?;
        match &mut last {
            Some((l, count)) if *l == line => *count += 1,
            _ => flush(last.replace((line, 1)))?,
        }
    }
    flush(last)?;
    drop(flush);
    writer.flush()?;
    single_writer.flush()?;
    drop(writer);
    drop(single_writer);
    std::fs::rename(&tmp, out)?;
    std::fs::rename(&single_tmp, single_out)?;
    Ok(())
}

/// Writes the address-street index to `out` from `counted`, as
/// written by [count_addr_streets], leaving out the names that
/// `streets`, the street-name index, already has in the same cell, by
/// `name` or `match_name`: `conflate` only asks the address-street
/// index when the street-name index has no street of that name nearby.
fn write_addr_streets<'a>(
    counted: &Path,
    streets: &StreetTable,
    workdir: &Path,
    out: &Path,
    chunk_bytes: usize,
) -> Result<StreetTable<'a>> {
    let mut error = None;
    let rows = BufReader::new(File::open(counted)?)
        .lines()
        .map_while(|line| match line {
            std::result::Result::Ok(line) => Some(line),
            Err(err) => {
                error.get_or_insert(err);
                None
            }
        })
        .filter_map(|line| {
            let (cell, name) = line.split_once('\t')?;
            let cell = cell.parse::<u64>().ok()?;
            let known = streets
                .in_cell(cell)
                .any(|s| s.name == name || s.match_name == name);
            (!known).then(|| (cell, name.to_string(), name.to_string()))
        });
    let table = StreetTable::create(rows, workdir, out, chunk_bytes)?;
    if let Some(err) = error {
        return Err(err.into());
    }
    Ok(table)
}

/// Builds the street-name index from `prunings.street_coords`, or opens
/// it if it is newer than its inputs.
pub(super) fn build<'a>(
    reader: &mut BlobReader<File>,
    prunings: &Prunings,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<StreetTable<'a>> {
    let out = path(workdir);
    let nb_out = neighbourhoods_path(workdir);
    let nb_nodes = neighbourhood_nodes_path(workdir);
    let places_out = places_path(workdir);
    let place_nodes = place_nodes_path(workdir);
    let addr_out = addr_streets_path(workdir);
    let single_out = single_addr_streets_path(workdir);
    let addr_nodes = addr_street_nodes_path(workdir);
    let hn_out = house_numbers_path(workdir);
    let hn_nodes = house_number_nodes_path(workdir);
    let mut addr_counted = addr_out.clone();
    addr_counted.add_extension("counted");
    let mut single_counted = single_out.clone();
    single_counted.add_extension("counted");
    let coords = &prunings.street_coords;
    let relations = &prunings.street_relations;
    let associated = &prunings.associated_streets;
    if out.exists()
        && nb_out.exists()
        && places_out.exists()
        && addr_out.exists()
        && single_out.exists()
        && hn_out.exists()
        && earliest_modified(&[&out, &nb_out, &places_out, &addr_out, &single_out, &hn_out])?
            >= reader
                .modified()?
                .max(coords.modified()?)
                .max(relations.modified()?)
                .max(associated.modified()?)
                .max(earliest_modified(&[&nb_nodes])?)
                .max(earliest_modified(&[&place_nodes])?)
                .max(earliest_modified(&[&addr_nodes])?)
                .max(earliest_modified(&[&hn_nodes])?)
    {
        return StreetTable::open(&out);
    }

    let progress_bar = make_progress_bar(
        progress,
        "osm.streets     ",
        reader.count_way_blobs() as u64,
        "blobs",
    );
    let mut table: Option<StreetTable> = None;
    let mut nb_table: Option<StreetTable> = None;
    let mut places_table: Option<StreetTable> = None;
    let mut hn_table: Option<StreetTable> = None;
    thread::scope(|s| {
        let progress_bar = &progress_bar;
        let num_workers = usize::from(thread::available_parallelism()?);
        let (blob_tx, blob_rx) = sync_channel::<Blob>(num_workers);
        let (rows_tx, rows_rx) = sync_channel::<(u64, String, String, u64)>(64 * 1024);
        let (nb_tx, nb_rx) = sync_channel::<(u64, String, String)>(64 * 1024);
        let (places_tx, places_rx) = sync_channel::<(u64, String, String)>(64 * 1024);
        let (addr_tx, addr_rx) = sync_channel::<(u64, String)>(64 * 1024);
        let (hn_tx, hn_rx) = sync_channel::<(u64, String, String)>(64 * 1024);
        let producer = s.spawn(|| reader.send_way_blobs(blob_tx));
        // The place nodes, from the node pass of prune.
        let place_nodes_reader = s.spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(File::open(&place_nodes)?).lines() {
                let line = line?;
                let mut fields = line.splitn(3, '\t');
                if let (Some(cell), Some(name), Some(key)) =
                    (fields.next(), fields.next(), fields.next())
                    && let std::result::Result::Ok(cell) = cell.parse::<u64>()
                {
                    places_tx.send((cell, name.to_string(), key.to_string()))?;
                }
            }
            Ok(())
        });
        // The neighbourhood names of nodes, from the node pass of prune.
        let nb_tx_nodes = nb_tx.clone();
        let nb_nodes_reader = s.spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(File::open(&nb_nodes)?).lines() {
                let line = line?;
                if let Some((cell, name)) = line.split_once('\t')
                    && let std::result::Result::Ok(cell) = cell.parse::<u64>()
                {
                    nb_tx_nodes.send((cell, name.to_string(), name.to_string()))?;
                }
            }
            Ok(())
        });
        // The `addr:street` of nodes, from the node pass of prune.
        let addr_tx_nodes = addr_tx.clone();
        let addr_nodes_reader = s.spawn(move || {
            for line in BufReader::new(File::open(&addr_nodes)?).lines() {
                let line = line?;
                if let Some((cell, name)) = line.split_once('\t')
                    && let std::result::Result::Ok(cell) = cell.parse::<u64>()
                {
                    addr_tx_nodes.send((cell, name.to_string()))?;
                }
            }
            Ok(())
        });
        // The house numbers of nodes, from the node pass of prune.
        let hn_tx_nodes = hn_tx.clone();
        let hn_nodes_reader = s.spawn(move || {
            for line in BufReader::new(File::open(&hn_nodes)?).lines() {
                let line = line?;
                let mut fields = line.splitn(3, '\t');
                if let (Some(cell), Some(street), Some(numbers)) =
                    (fields.next(), fields.next(), fields.next())
                    && let std::result::Result::Ok(cell) = cell.parse::<u64>()
                {
                    hn_tx_nodes.send((cell, street.to_string(), numbers.to_string()))?;
                }
            }
            Ok(())
        });
        let consumer = s.spawn(move || {
            blob_rx.into_iter().par_bridge().try_for_each(|blob| {
                let data = blob.into_data(); // decompress
                let block = PrimitiveBlock::parse(&data);
                for primitive in block.primitives() {
                    let Primitive::Way(way) = primitive else {
                        continue;
                    };
                    let neighbourhoods = neighbourhood_names(way.tags());
                    if !neighbourhoods.is_empty()
                        && let Some(c) = way
                            .refs()
                            .find(|id| *id > 0)
                            .and_then(|id| coords.get(id as u64))
                    {
                        for name in neighbourhoods {
                            nb_tx.send((cell(c.y, c.x), name.to_string(), name.to_string()))?;
                        }
                    }
                    // A building with an address, at its first node.
                    if let Some(street) = addr_street(way.tags())
                        && let Some(c) = way
                            .refs()
                            .find(|id| *id > 0)
                            .and_then(|id| coords.get(id as u64))
                    {
                        addr_tx.send((cell(c.y, c.x), street.to_string()))?;
                        if let Some((street, numbers)) = house_number(way.tags()) {
                            hn_tx.send((cell(c.y, c.x), street.to_string(), numbers))?;
                        }
                    } else if lacks_addr_street(way.tags()) {
                        // A house of an `associatedStreet` relation.
                        let way_id = encode_feature_id(RelationMemberType::Way, way.id);
                        let streets = associated.names(way_id);
                        if !streets.is_empty()
                            && let Some(c) = way
                                .refs()
                                .find(|id| *id > 0)
                                .and_then(|id| coords.get(id as u64))
                        {
                            for street in streets {
                                addr_tx.send((cell(c.y, c.x), street.to_string()))?;
                            }
                        }
                    }
                    // A Japanese address, which has no street.
                    if let Some((district, block)) = block_address(way.tags())
                        && let Some(c) = way
                            .refs()
                            .find(|id| *id > 0)
                            .and_then(|id| coords.get(id as u64))
                    {
                        hn_tx.send((cell(c.y, c.x), district, block))?;
                    }
                    let name = street_name(way.tags());
                    let relation_names = relations.names(way.id);
                    if name.is_none() && relation_names.is_empty() {
                        continue;
                    }
                    let refs: Vec<i64> = way.refs().collect();
                    let mut cells: Vec<u64> = kept_nodes(&refs)
                        .filter_map(|id| coords.get(id))
                        .map(|c| cell(c.y, c.x))
                        .collect();
                    cells.sort_unstable();
                    cells.dedup();
                    let tags: Vec<(&str, &str)> = way.tags().collect();
                    let way_id = encode_feature_id(RelationMemberType::Way, way.id);
                    let way_names = name
                        .map(|name| index_names(name, &tags))
                        .unwrap_or_default()
                        .into_iter()
                        .map(|match_name| (name.unwrap_or_default(), match_name, way_id));
                    // `West 800 South` for a street named `800 South`.
                    let full_names = name
                        .map(|_| full_names(&tags))
                        .unwrap_or_default()
                        .into_iter()
                        .map(|full| (full, full, way_id));
                    // A way that outlines a street relation, such as a
                    // square, also carries the relation's names.
                    let names: Vec<(&str, &str, u64)> = way_names
                        .chain(full_names)
                        .chain(
                            relation_names
                                .iter()
                                .map(|(r, n, m)| (n.as_str(), m.as_str(), *r)),
                        )
                        .collect();
                    for cell in cells {
                        for (name, match_name, element) in &names {
                            rows_tx.send((
                                cell,
                                name.to_string(),
                                match_name.to_string(),
                                *element,
                            ))?;
                        }
                    }
                }
                progress_bar.inc(1);
                Ok(())
            })
        });
        // The tables sort concurrently, so they split the chunk
        // budget; the street names are by far the largest. The
        // address streets are counted here, and filed in a table once
        // the street-name index is done; see [write_addr_streets].
        let addr_counter = s.spawn(|| {
            count_addr_streets(
                addr_rx.into_iter(),
                workdir,
                &addr_counted,
                &single_counted,
                EXTERNAL_SORT_CHUNK_BYTES / 4,
            )
        });
        let writer = s.spawn(|| {
            table = Some(StreetTable::create_with_elements(
                rows_rx.into_iter(),
                workdir,
                &out,
                EXTERNAL_SORT_CHUNK_BYTES / 2,
            )?);
            Ok(())
        });
        let nb_writer = s.spawn(|| {
            nb_table = Some(StreetTable::create(
                nb_rx.into_iter(),
                workdir,
                &nb_out,
                EXTERNAL_SORT_CHUNK_BYTES / 8,
            )?);
            Ok(())
        });
        let hn_writer = s.spawn(|| {
            hn_table = Some(StreetTable::create(
                hn_rx.into_iter(),
                workdir,
                &hn_out,
                EXTERNAL_SORT_CHUNK_BYTES / 8,
            )?);
            Ok(())
        });
        let places_writer = s.spawn(|| {
            places_table = Some(StreetTable::create(
                places_rx.into_iter(),
                workdir,
                &places_out,
                EXTERNAL_SORT_CHUNK_BYTES / 8,
            )?);
            Ok(())
        });
        writer.join().expect("panic in writer")?;
        nb_writer.join().expect("panic in neighbourhood writer")?;
        places_writer.join().expect("panic in place writer")?;
        hn_writer.join().expect("panic in house-number writer")?;
        hn_nodes_reader
            .join()
            .expect("panic in house-number nodes reader")?;
        addr_counter
            .join()
            .expect("panic in address-street counter")?;
        addr_nodes_reader
            .join()
            .expect("panic in address-street nodes reader")?;
        place_nodes_reader
            .join()
            .expect("panic in place nodes reader")?;
        nb_nodes_reader
            .join()
            .expect("panic in neighbourhood nodes reader")?;
        consumer.join().expect("panic in consumer")?;
        producer.join().expect("panic in producer")?;
        Ok(())
    })?;

    let table = table.expect("table");
    let addr_table = write_addr_streets(
        &addr_counted,
        &table,
        workdir,
        &addr_out,
        EXTERNAL_SORT_CHUNK_BYTES,
    )?;
    std::fs::remove_file(&addr_counted)?;
    let single_table = write_addr_streets(
        &single_counted,
        &table,
        workdir,
        &single_out,
        EXTERNAL_SORT_CHUNK_BYTES,
    )?;
    std::fs::remove_file(&single_counted)?;
    let bytes = std::fs::metadata(&out)?.len();
    progress_bar.finish_with_message(format!(
        "blobs → {} rows, {} names, {} bytes",
        table.len(),
        table.string_count(),
        bytes
    ));
    log::info!(
        rows = table.len(),
        names = table.string_count(),
        street_nodes = coords.len(),
        street_relations = relations.relations(),
        street_relation_ways = relations.way_count(),
        bytes = bytes;
        "built street-name index"
    );
    let nb_table = nb_table.expect("neighbourhood table");
    log::info!(
        rows = nb_table.len(),
        names = nb_table.string_count(),
        bytes = std::fs::metadata(&nb_out)?.len();
        "built neighbourhood-name index"
    );
    let places_table = places_table.expect("place table");
    log::info!(
        rows = places_table.len(),
        names = places_table.string_count(),
        bytes = std::fs::metadata(&places_out)?.len();
        "built place-name index"
    );
    log::info!(
        rows = addr_table.len(),
        names = addr_table.string_count(),
        bytes = std::fs::metadata(&addr_out)?.len();
        "built address-street index"
    );
    log::info!(
        rows = single_table.len(),
        names = single_table.string_count(),
        bytes = std::fs::metadata(&single_out)?.len();
        "built single-address-street index"
    );
    let hn_table = hn_table.expect("house-number table");
    log::info!(
        rows = hn_table.len(),
        names = hn_table.string_count(),
        bytes = std::fs::metadata(&hn_out)?.len();
        "built house-number index"
    );
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_build() -> Result<()> {
        let workdir = TempDir::new()?;
        let pbf =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/test_data/zugerland.osm.pbf");
        let mut file = File::open(&pbf)?;
        let mut reader = BlobReader::open(&mut file)?;
        let progress = MultiProgress::new();
        let prunings = Prunings::create(&mut reader, &progress, workdir.path())?;
        let table = build(&mut reader, &prunings, &progress, workdir.path())?;
        // The test extract, around Rotkreuz ZG, has five named streets
        // and the motorway A14, known by its `ref`, with 30 kept nodes;
        // the other 46 are the first nodes of buildings with addresses.
        // Hinterbergstrasse also has `ref=F`.
        assert_eq!(prunings.street_coords.len(), 76);
        assert_eq!(table.len(), 14);
        assert_eq!(table.string_count(), 7);
        // The extract has no neighbourhood names, but the empty index
        // is built. The Turkey run in
        // `docs/notes/2026-12-11-address-formats.md` exercises it.
        let neighbourhoods = StreetTable::open(&neighbourhoods_path(workdir.path()))?;
        assert_eq!(neighbourhoods.len(), 0);
        // Nor any place nodes.
        let places = StreetTable::open(&places_path(workdir.path()))?;
        assert_eq!(places.len(), 0);
        // The extract cuts off the ways of two streets that its
        // buildings have as `addr:street`.
        let addr_streets = StreetTable::open(&addr_streets_path(workdir.path()))?;
        let names: Vec<_> = addr_streets.near(47.1890, 8.4800).map(|s| s.name).collect();
        assert_eq!(names, ["Riedstrasse", "Schlossbergstrasse"]);
        let near: std::collections::BTreeSet<_> =
            table.near(47.1890, 8.4800).map(|s| s.name).collect();
        assert_eq!(
            near,
            [
                "A14",
                "Beim Bahnhof",
                "Gleisweg",
                "Hinterbergstrasse",
                "Rigiweg",
                "Sennweidstrasse"
            ]
            .into()
        );
        // Built once, then reused.
        let modified = std::fs::metadata(path(workdir.path()))?.modified()?;
        let again = build(&mut reader, &prunings, &progress, workdir.path())?;
        assert_eq!(again.len(), 14);
        assert_eq!(
            std::fs::metadata(path(workdir.path()))?.modified()?,
            modified
        );
        Ok(())
    }

    #[test]
    fn test_build_street_relations() -> Result<()> {
        // Made-up squares and areas, written by
        // `tests/test_data/street-relations.py`.
        let workdir = TempDir::new()?;
        let pbf = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/test_data/street-relations.osm.pbf");
        let mut file = File::open(&pbf)?;
        let mut reader = BlobReader::open(&mut file)?;
        let progress = MultiProgress::new();
        let prunings = Prunings::create(&mut reader, &progress, workdir.path())?;
        // Piazza Grande by its two outer ways, not its fountain, and
        // Marktplatz; not the proposed square, the building or the
        // hiking route.
        let relations = &prunings.street_relations;
        assert_eq!(relations.relations(), 2);
        assert_eq!(relations.way_count(), 3);
        assert!(relations.contains(101) && relations.contains(102));
        assert!(!relations.contains(103));
        assert_eq!(
            relations.names(101),
            [
                (
                    2013,
                    "Piazza Grande".to_string(),
                    "Piazza Grande".to_string()
                ),
                (
                    2013,
                    "Piazza Grande".to_string(),
                    "Grosser Platz".to_string()
                )
            ]
        );
        let table = build(&mut reader, &prunings, &progress, workdir.path())?;
        // Each row knows its OSM element: the square is relation 201.
        let mut elements: Vec<u64> = table.near(46.001, 8.001).map(|s| s.osm).collect();
        elements.sort_unstable();
        elements.dedup();
        assert_eq!(elements, [2013]);
        let near = |lat, lng| {
            let mut found: Vec<(String, String)> = table
                .near(lat, lng)
                .map(|s| (s.name.to_string(), s.match_name.to_string()))
                .collect();
            found.sort();
            found.dedup();
            found
        };
        assert_eq!(
            near(46.001, 8.001),
            [
                ("Piazza Grande".to_string(), "Grosser Platz".to_string()),
                ("Piazza Grande".to_string(), "Piazza Grande".to_string())
            ]
        );
        assert_eq!(
            near(46.001, 8.101),
            [("Marktplatz".to_string(), "Marktplatz".to_string())]
        );
        assert!(near(46.101, 8.006).is_empty());
        Ok(())
    }

    #[test]
    fn test_build_associated_streets() -> Result<()> {
        // Made-up houses of `associatedStreet` relations, written by
        // `tests/test_data/associated-streets.py`.
        let workdir = TempDir::new()?;
        let pbf = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/test_data/associated-streets.osm.pbf");
        let mut file = File::open(&pbf)?;
        let mut reader = BlobReader::open(&mut file)?;
        let progress = MultiProgress::new();
        let prunings = Prunings::create(&mut reader, &progress, workdir.path())?;
        // The two named relations, with the houses of both: Rue de la
        // Paix has nodes 1, 2, 4 and 9 and way 101, but not its street.
        let associated = &prunings.associated_streets;
        assert_eq!(associated.relations(), 2);
        assert_eq!(associated.house_count(), 6);
        let node = |id| encode_feature_id(RelationMemberType::Node, id);
        assert_eq!(associated.names(node(1)), ["Rue de la Paix"]);
        assert_eq!(associated.names(node(6)), ["Impasse Seule"]);
        assert!(associated.names(node(7)).is_empty());
        let way = |id| encode_feature_id(RelationMemberType::Way, id);
        assert_eq!(associated.names(way(101)), ["Rue de la Paix"]);
        assert!(associated.names(way(102)).is_empty());

        build(&mut reader, &prunings, &progress, workdir.path())?;
        // Rue de la Paix by its two house nodes and its house way, and
        // Rue Autre by the two nodes that have it as `addr:street`,
        // one of them a house of Rue de la Paix. Impasse Seule has
        // too few houses.
        let addr_streets = StreetTable::open(&addr_streets_path(workdir.path()))?;
        let mut names: Vec<_> = addr_streets.near(48.85, 2.3505).map(|s| s.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names, ["Rue Autre", "Rue de la Paix"]);
        Ok(())
    }

    #[test]
    fn test_associated_street_name() {
        let name = |tags: &[(&'static str, &'static str)]| associated_street_name(tags);
        assert_eq!(
            name(&[("type", "associatedStreet"), ("name", " Rue Jean Macé ")]),
            Some("Rue Jean Macé")
        );
        assert_eq!(
            name(&[("type", "associatedStreet"), ("addr:street", "Rue Basse")]),
            Some("Rue Basse")
        );
        assert_eq!(
            name(&[
                ("type", "associatedStreet"),
                ("name", "Rue Haute"),
                ("addr:street", "Rue Basse")
            ]),
            Some("Rue Haute")
        );
        assert_eq!(name(&[("type", "associatedStreet")]), None);
        assert_eq!(name(&[("type", "associatedStreet"), ("name", " ")]), None);
        assert_eq!(
            name(&[("type", "associatedStreet"), ("name", "A\tB")]),
            None
        );
        assert_eq!(name(&[("type", "street"), ("name", "Rue Haute")]), None);
    }

    #[test]
    fn test_is_associated_house() {
        assert!(is_associated_house("house"));
        assert!(is_associated_house("address"));
        assert!(!is_associated_house("street"));
        assert!(!is_associated_house(""));
    }

    #[test]
    fn test_lacks_addr_street() {
        let lacks = |tags: &[(&'static str, &'static str)]| lacks_addr_street(tags.iter().copied());
        assert!(lacks(&[("addr:housenumber", "3"), ("building", "yes")]));
        assert!(!lacks(&[
            ("addr:housenumber", "3"),
            ("addr:street", "Rue Haute")
        ]));
        assert!(!lacks(&[("building", "yes")]));
    }

    #[test]
    fn test_associated_streets_file() -> Result<()> {
        let workdir = TempDir::new()?;
        let houses_path = associated_houses_path(workdir.path());
        let names_path = associated_names_path(workdir.path());
        // House 7 is in two relations, and twice in one of them.
        let houses = [(7, 70), (8, 70), (7, 71), (7, 70), (9, 72)].into_iter();
        let names = [
            (70, "Rue Haute".to_string()),
            (71, "Place du Marché".to_string()),
            (72, "Rue Haute".to_string()),
        ]
        .into_iter();
        let created = AssociatedStreets::create(
            houses,
            names,
            workdir.path(),
            &houses_path,
            &names_path,
            1 << 20,
        )?;
        assert_eq!(created.relations(), 3);
        assert_eq!(created.house_count(), 5);
        let again = AssociatedStreets::open(&houses_path, &names_path)?;
        assert_eq!(again.names(7), ["Rue Haute", "Place du Marché"]);
        assert_eq!(again.names(9), ["Rue Haute"]);
        assert!(again.names(6).is_empty());
        Ok(())
    }

    #[test]
    fn test_street_relations_file() -> Result<()> {
        let workdir = TempDir::new()?;
        let path = relations_path(workdir.path());
        let rows = [
            (7, 70, "Plaza Mayor", "Plaza Mayor"),
            (7, 70, "Plaza Mayor", "Plaza Mayor"),
            (8, 70, "Plaza Mayor", "Plaza Mayor"),
            (8, 71, "Tab\tSquare", "Tab\tSquare"),
            (8, 72, "Rynek", "Rynek"),
        ]
        .into_iter()
        .map(|(w, r, n, m)| (w, r, n.to_string(), m.to_string()));
        let relations = StreetRelations::create(rows, 2, &path)?;
        assert_eq!(relations.relations(), 2);
        assert_eq!(relations.way_count(), 2);
        assert_eq!(relations.names(7).len(), 1);
        assert_eq!(relations.names(8).len(), 2);
        assert!(relations.names(9).is_empty());
        assert!(!path.with_extension("tmp").exists());
        let again = StreetRelations::open(&path)?;
        assert_eq!(again.names(8), relations.names(8));
        assert_eq!(again.names(7)[0].0, 703);

        // A file from before the relation IDs has none.
        std::fs::write(&path, "# relations\t1\n7\tRynek\tRynek\n")?;
        let old = StreetRelations::open(&path)?;
        assert_eq!(
            old.names(7),
            [(0, "Rynek".to_string(), "Rynek".to_string())]
        );
        Ok(())
    }

    #[test]
    fn test_street_relation_name() {
        assert_eq!(
            street_relation_name(&[
                ("type", "multipolygon"),
                ("highway", "pedestrian"),
                ("name", "Piazza San Marco")
            ]),
            Some("Piazza San Marco")
        );
        assert_eq!(
            street_relation_name(&[
                ("type", "multipolygon"),
                ("highway", "service"),
                ("name", "Tankstellenplatz")
            ]),
            Some("Tankstellenplatz")
        );
        assert_eq!(
            street_relation_name(&[
                ("type", "multipolygon"),
                ("place", "square"),
                ("name", "Marktplatz")
            ]),
            Some("Marktplatz")
        );
        assert_eq!(
            street_relation_name(&[("highway", "pedestrian"), ("name", "Piazza")]),
            None
        );
        assert_eq!(
            street_relation_name(&[
                ("type", "route"),
                ("highway", "path"),
                ("name", "Wanderweg")
            ]),
            None
        );
        assert_eq!(
            street_relation_name(&[
                ("type", "multipolygon"),
                ("highway", "proposed"),
                ("name", "Neuer Platz")
            ]),
            None
        );
        assert_eq!(
            street_relation_name(&[
                ("type", "multipolygon"),
                ("building", "yes"),
                ("name", "Stadthaus")
            ]),
            None
        );
    }

    #[test]
    fn test_is_street_relation_way() {
        assert!(is_street_relation_way("outer"));
        assert!(is_street_relation_way(""));
        assert!(!is_street_relation_way("inner"));
    }

    #[test]
    fn test_index_names() {
        assert_eq!(
            index_names(
                "Strada Statale 16 Adriatica",
                &[
                    ("highway", "primary"),
                    ("name", "Strada Statale 16 Adriatica"),
                    ("ref", "SS16;E55")
                ]
            ),
            ["Strada Statale 16 Adriatica", "SS16", "E55"]
        );
    }

    #[test]
    fn test_full_names() {
        let tags = [
            ("highway", "residential"),
            ("name", "800 South"),
            ("name:prefix", "West"),
            ("name:full", "West 800 South"),
        ];
        assert_eq!(full_names(&tags), ["West 800 South"]);
        assert_eq!(index_names("800 South", &tags), ["800 South"]);
        assert!(full_names(&[("name", "Main Street")]).is_empty());
        assert_eq!(
            full_names(&[("name:full", "South 300 West; South 3rd West")]),
            ["South 300 West", "South 3rd West"]
        );
    }

    #[test]
    fn test_addr_street() {
        let street = |tags: &[(&'static str, &'static str)]| addr_street(tags.iter().copied());
        assert_eq!(
            street(&[("addr:street", " Highway 70 S "), ("building", "yes")]),
            Some("Highway 70 S")
        );
        assert_eq!(street(&[("addr:street", " ")]), None);
        assert_eq!(street(&[("addr:street", "Main\tSt")]), None);
        assert_eq!(street(&[("addr:place", "Aksai")]), None);
    }

    #[test]
    fn test_block_address() {
        let block = |tags: &[(&'static str, &'static str)]| block_address(tags.iter().copied());
        let found = |d: &str, b: &str| Some((d.to_string(), b.to_string()));
        assert_eq!(
            block(&[
                ("addr:neighbourhood", "上山梨四丁目"),
                ("addr:block_number", "1"),
                ("addr:housenumber", "1"),
            ]),
            found("上山梨四丁目", "1")
        );
        assert_eq!(
            block(&[
                ("addr:quarter", "上山梨"),
                ("addr:neighbourhood", "4丁目"),
                ("addr:block_number", "１２番"),
            ]),
            found("上山梨4丁目", "12")
        );
        assert_eq!(
            block(&[("addr:quarter", "平賀"), ("addr:block_number", "02386")]),
            found("平賀", "2386")
        );
        assert_eq!(
            block(&[
                ("addr:neighbourhood", "平賀"),
                ("addr:block_number", "23861")
            ]),
            None
        );
        assert_eq!(
            block(&[("addr:neighbourhood", "本町"), ("addr:block_number", "1-2")]),
            None
        );
        assert_eq!(block(&[("addr:block_number", "1")]), None);
        assert_eq!(block(&[("addr:neighbourhood", "本町")]), None);
    }

    #[test]
    fn test_house_number() {
        let hn = |tags: &[(&'static str, &'static str)]| house_number(tags.iter().copied());
        let both = [
            ("addr:street", "Kláštorná ulica"),
            ("addr:conscriptionnumber", "18"),
            ("addr:streetnumber", "5"),
        ];
        assert_eq!(hn(&both), Some(("Kláštorná ulica", "18/5".to_string())));
        let mut with_house = both.to_vec();
        with_house.push(("addr:housenumber", "18/5"));
        assert_eq!(
            hn(&with_house),
            Some(("Kláštorná ulica", "18/5".to_string()))
        );
        assert_eq!(
            hn(&[
                ("addr:street", "Nepomucká"),
                ("addr:conscriptionnumber", "3209"),
                ("addr:streetnumber", "5f"),
            ]),
            Some(("Nepomucká", "3209/5f".to_string()))
        );
        // A house number other than the two together.
        let mut other = both.to_vec();
        other.push(("addr:housenumber", "7"));
        assert_eq!(hn(&other), None);
        // Not both numbers, or not of the Czech kind.
        assert_eq!(hn(&both[..2]), None);
        assert_eq!(hn(&[both[1], both[2]]), None);
        assert_eq!(
            hn(&[
                ("addr:street", "Nepomucká"),
                ("addr:conscriptionnumber", "12a"),
                ("addr:streetnumber", "5"),
            ]),
            None
        );
        assert_eq!(
            hn(&[
                ("addr:street", "Nepomucká"),
                ("addr:conscriptionnumber", "12"),
                ("addr:streetnumber", "5/1"),
            ]),
            None
        );
    }

    #[test]
    fn test_addr_streets() -> Result<()> {
        let workdir = TempDir::new()?;
        let dir = workdir.path();
        let (a, b) = (cell(35.3871, -78.0055), cell(35.5, -78.0));
        // In Portugal, where one address is enough.
        let pt = cell(38.7139, -9.1394);
        let streets = StreetTable::create(
            [(a, "US 70".to_string(), "US 70".to_string())].into_iter(),
            dir,
            &dir.join("streets.table"),
            1 << 20,
        )?;
        let row = |c: u64, name: &str| (c, name.to_string());
        let rows = vec![
            row(a, "Highway 70 South"),
            row(b, "Highway 70 South"),
            row(a, "Highway 70 South"),
            // A typo, at one address only.
            row(a, "Higway 70 South"),
            // Known to the street-name index.
            row(a, "US 70"),
            row(a, "US 70"),
            row(b, "US 70"),
            row(b, "US 70"),
            row(pt, "Rua da Juventude"),
        ];
        let counted = dir.join("counted");
        let single_counted = dir.join("single-counted");
        count_addr_streets(rows.into_iter(), dir, &counted, &single_counted, 1 << 20)?;
        let out = dir.join("addr-streets.table");
        let table = write_addr_streets(&counted, &streets, dir, &out, 1 << 20)?;
        let single_out = dir.join("single-addr-streets.table");
        let single = write_addr_streets(&single_counted, &streets, dir, &single_out, 1 << 20)?;
        // A single address only in Portugal, not with the typo in the US.
        let singles: Vec<(u64, &str)> = [a, b, pt]
            .into_iter()
            .flat_map(|c| single.in_cell(c).map(move |s| (c, s.name)))
            .collect();
        assert_eq!(singles, [(pt, "Rua da Juventude")]);
        let rows: Vec<(u64, &str, &str)> = [a, b]
            .into_iter()
            .flat_map(|c| table.in_cell(c).map(move |s| (c, s.name, s.match_name)))
            .collect();
        assert_eq!(
            rows,
            [
                (a, "Highway 70 South", "Highway 70 South"),
                (b, "US 70", "US 70")
            ]
        );
        Ok(())
    }

    #[test]
    fn test_neighbourhood_names() {
        let names =
            |tags: &[(&'static str, &'static str)]| neighbourhood_names(tags.iter().copied());
        assert_eq!(
            names(&[
                ("addr:neighbourhood", " Kiremitli Mah. "),
                ("addr:street", "Atatürk Caddesi")
            ]),
            ["Kiremitli Mah."]
        );
        assert_eq!(
            names(&[("place", "neighbourhood"), ("name", "Sarıgazi Mahallesi")]),
            ["Sarıgazi Mahallesi"]
        );
        assert_eq!(
            names(&[
                ("place", "quarter"),
                ("name", "Merkez"),
                ("addr:neighbourhood", "Merkez")
            ]),
            ["Merkez"]
        );
        assert_eq!(
            names(&[
                ("addr:place", "Аксай 4-й микрорайон"),
                ("addr:housenumber", "164")
            ]),
            ["Аксай 4-й микрорайон"]
        );
        assert!(names(&[("place", "city"), ("name", "Ankara")]).is_empty());
        assert!(names(&[("addr:neighbourhood", " ")]).is_empty());
    }

    #[test]
    fn test_place_rows() {
        let rows = |tags: &[(&'static str, &'static str)]| {
            place_rows(-25.7459, 28.1879, tags.iter().copied())
        };
        let coarse = CellID::from(s2::latlng::LatLng::from_degrees(-25.7459, 28.1879))
            .parent(PLACE_COARSE_LEVEL)
            .0;
        let fine = CellID::from(s2::latlng::LatLng::from_degrees(-25.7459, 28.1879))
            .parent(PLACE_FINE_LEVEL)
            .0;
        // Names in several languages that fold alike are kept once.
        assert_eq!(
            rows(&[
                ("place", "city"),
                ("name", "Pretoria"),
                ("name:de", "Pretoria"),
                ("name:ru", "Претория"),
                ("alt_name", "Tshwane;Pitori"),
                ("population", "741651"),
            ]),
            [
                (coarse, "Pretoria", "pitori".to_string()),
                (coarse, "Pretoria", "pretoria".to_string()),
                (coarse, "Pretoria", "tshwane".to_string()),
                (coarse, "Pretoria", "претория".to_string()),
            ]
        );
        assert_eq!(
            rows(&[("place", "suburb"), ("name", "Sandton")]),
            [(fine, "Sandton", "sandton".to_string())]
        );
        assert!(rows(&[("place", "locality"), ("name", "Hoogland")]).is_empty());
        assert!(rows(&[("place", "town")]).is_empty());
        assert!(rows(&[("name", "Pretoria")]).is_empty());
    }

    #[test]
    fn test_street_name() {
        let name = |tags: &[(&'static str, &'static str)]| street_name(tags.iter().copied());
        assert_eq!(
            name(&[("highway", "residential"), ("name", "Baarerstrasse")]),
            Some("Baarerstrasse")
        );
        assert_eq!(name(&[("highway", "residential")]), None);
        assert_eq!(
            name(&[("highway", "primary"), ("ref", "N-630;E-803")]),
            Some("N-630")
        );
        assert_eq!(
            name(&[
                ("highway", "primary"),
                ("ref", "SS16"),
                ("name", "Strada Statale 16 Adriatica")
            ]),
            Some("Strada Statale 16 Adriatica")
        );
        assert_eq!(name(&[("highway", "residential"), ("name", " ")]), None);
        assert_eq!(name(&[("building", "yes"), ("name", "Metalli")]), None);
        assert_eq!(name(&[("highway", "platform"), ("name", "Zug")]), None);
        assert_eq!(
            name(&[("place", "square"), ("name", "Marktplatz")]),
            Some("Marktplatz")
        );
        assert_eq!(
            name(&[
                ("place", "square"),
                ("highway", "proposed"),
                ("name", "Neuer Platz")
            ]),
            None
        );
        assert_eq!(name(&[("place", "locality"), ("name", "Ried")]), None);
        assert_eq!(
            name(&[("highway", "proposed"), ("name", "Neue Strasse")]),
            None
        );
    }

    #[test]
    fn test_match_names() {
        let tags = [
            ("name", "Rue de Boujean / Bözingenstrasse"),
            ("name:fr", "Rue de Boujean"),
            ("name:de", "Bözingenstrasse"),
            ("name:etymology:wikidata", "Q123"),
            ("name:left", "Rue de Boujean"),
            ("name:it", "Rue de Boujean / Bözingenstrasse"),
            ("highway", "secondary"),
        ];
        assert_eq!(
            match_names(tags[0].1, tags.iter().copied()),
            [
                "Rue de Boujean / Bözingenstrasse",
                "Rue de Boujean",
                "Bözingenstrasse"
            ]
        );
    }

    #[test]
    fn test_is_language_name_key() {
        for key in ["name:fr", "name:sr-Latn", "name:zh-Hant-TW", "name:gsw"] {
            assert!(is_language_name_key(key), "{key}");
        }
        for key in [
            "name",
            "name:etymology",
            "name:left",
            "name:Fr",
            "old_name:fr",
            "name:fr-",
            "name:etymology:wikidata",
        ] {
            assert!(!is_language_name_key(key), "{key}");
        }
    }

    #[test]
    fn test_kept_nodes() {
        let refs: Vec<i64> = (1..=20).collect();
        assert_eq!(kept_nodes(&refs).collect::<Vec<_>>(), [1, 9, 17, 20]);
        assert_eq!(kept_nodes(&[5]).collect::<Vec<_>>(), [5]);
        assert_eq!(kept_nodes(&[5, 6]).collect::<Vec<_>>(), [5, 6]);
        assert_eq!(kept_nodes(&[]).count(), 0);
    }
}
