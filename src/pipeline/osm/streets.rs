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
//! `conflate` looks streets up in the index for the `address` column of
//! `conflated.parquet`; see `pipeline::conflate::address`.

use super::BlobReader;
use super::prune::Prunings;
use crate::make_progress_bar;
use crate::pipeline::{EXTERNAL_SORT_CHUNK_BYTES, earliest_modified};
use crate::tables::{STREET_CELL_LEVEL, StreetTable};
use anyhow::{Ok, Result};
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
/// the `addr:neighbourhood` of nodes and ways, and the `name` of
/// `place=neighbourhood`, `quarter` and `suburb` nodes. `conflate`
/// spells the neighbourhood of an address as OSM does around it.
pub(crate) fn neighbourhoods_path(workdir: &Path) -> PathBuf {
    workdir.join("osm-neighbourhoods.table")
}

/// Path, within `workdir`, of the neighbourhood names of nodes, one
/// `cell\tname` line each, which `prune.rs` collects while it reads
/// the nodes anyway.
pub(super) fn neighbourhood_nodes_path(workdir: &Path) -> PathBuf {
    workdir.join("osm-prune.neighbourhood-nodes")
}

/// The neighbourhood names of an OSM element with `tags`: its
/// `addr:neighbourhood`, and the `name` of a `place=neighbourhood`,
/// `quarter` or `suburb`.
pub(super) fn neighbourhood_names<'t>(
    tags: impl Iterator<Item = (&'t str, &'t str)>,
) -> Vec<&'t str> {
    let mut addr = None;
    let mut place = None;
    let mut name = None;
    for (key, value) in tags {
        match key {
            "addr:neighbourhood" => addr = Some(value),
            "place" => place = Some(value),
            "name" => name = Some(value),
            _ => {}
        }
    }
    let place_name = name.filter(|_| matches!(place, Some("neighbourhood" | "quarter" | "suburb")));
    let mut names: Vec<&str> = [addr, place_name]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .collect();
    names.dedup();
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
/// for each way, the `(name, match_name)` pairs of [index_names] of the
/// relations it outlines. The planet has some 58,000 such relations
/// (December 2026), so this fits in memory.
pub struct StreetRelations {
    path: PathBuf,
    relations: u64,
    ways: HashMap<u64, Vec<(String, String)>>,
}

impl StreetRelations {
    /// Writes `rows`, of `(way_id, name, match_name)`, to `path` as
    /// lines `way_id\tname\tmatch_name`, and opens the result.
    /// `relations` is how many relations the rows come from, for
    /// logging. Names with a tab or a line break are left out.
    pub(super) fn create(
        rows: impl Iterator<Item = (u64, String, String)>,
        relations: u64,
        path: &Path,
    ) -> Result<StreetRelations> {
        let tmp = path.with_extension("tmp");
        let mut writer = BufWriter::new(File::create(&tmp)?);
        writeln!(writer, "# relations\t{relations}")?;
        let bad = |s: &str| s.contains(['\t', '\n', '\r']);
        for (way, name, match_name) in rows {
            if !bad(&name) && !bad(&match_name) {
                writeln!(writer, "{way}\t{name}\t{match_name}")?;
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
        let mut ways: HashMap<u64, Vec<(String, String)>> = HashMap::new();
        for line in BufReader::new(File::open(path)?).lines() {
            let line = line?;
            if let Some(count) = line.strip_prefix("# relations\t") {
                relations = count.parse()?;
                continue;
            }
            let mut fields = line.splitn(3, '\t');
            if let (Some(way), Some(name), Some(match_name)) =
                (fields.next(), fields.next(), fields.next())
            {
                let pair = (name.to_string(), match_name.to_string());
                let names = ways.entry(way.parse()?).or_default();
                if !names.contains(&pair) {
                    names.push(pair);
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

    /// The `(name, match_name)` pairs of the street relations that
    /// `way` outlines; empty if it outlines none.
    pub(super) fn names(&self, way: u64) -> &[(String, String)] {
        self.ways.get(&way).map(Vec::as_slice).unwrap_or_default()
    }

    /// When the file was last written.
    pub(super) fn modified(&self) -> Result<SystemTime> {
        Ok(std::fs::metadata(&self.path)?.modified()?)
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
    let coords = &prunings.street_coords;
    let relations = &prunings.street_relations;
    if out.exists()
        && nb_out.exists()
        && earliest_modified(&[&out, &nb_out])?
            >= reader
                .modified()?
                .max(coords.modified()?)
                .max(relations.modified()?)
                .max(earliest_modified(&[&nb_nodes])?)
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
    thread::scope(|s| {
        let progress_bar = &progress_bar;
        let num_workers = usize::from(thread::available_parallelism()?);
        let (blob_tx, blob_rx) = sync_channel::<Blob>(num_workers);
        let (rows_tx, rows_rx) = sync_channel::<(u64, String, String)>(64 * 1024);
        let (nb_tx, nb_rx) = sync_channel::<(u64, String, String)>(64 * 1024);
        let producer = s.spawn(|| reader.send_way_blobs(blob_tx));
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
                    let way_names = name
                        .map(|name| index_names(name, &tags))
                        .unwrap_or_default()
                        .into_iter()
                        .map(|match_name| (name.unwrap_or_default(), match_name));
                    // A way that outlines a street relation, such as a
                    // square, also carries the relation's names.
                    let names: Vec<(&str, &str)> = way_names
                        .chain(relation_names.iter().map(|(n, m)| (n.as_str(), m.as_str())))
                        .collect();
                    for cell in cells {
                        for (name, match_name) in &names {
                            rows_tx.send((cell, name.to_string(), match_name.to_string()))?;
                        }
                    }
                }
                progress_bar.inc(1);
                Ok(())
            })
        });
        // Both tables sort concurrently, so they split the chunk budget.
        let writer = s.spawn(|| {
            table = Some(StreetTable::create(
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
                EXTERNAL_SORT_CHUNK_BYTES / 2,
            )?);
            Ok(())
        });
        writer.join().expect("panic in writer")?;
        nb_writer.join().expect("panic in neighbourhood writer")?;
        nb_nodes_reader
            .join()
            .expect("panic in neighbourhood nodes reader")?;
        consumer.join().expect("panic in consumer")?;
        producer.join().expect("panic in producer")?;
        Ok(())
    })?;

    let table = table.expect("table");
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
        // and the motorway A14, known by its `ref`, with 30 kept nodes.
        // Hinterbergstrasse also has `ref=F`.
        assert_eq!(prunings.street_coords.len(), 30);
        assert_eq!(table.len(), 14);
        assert_eq!(table.string_count(), 7);
        // The extract has no neighbourhood names, but the empty index
        // is built. The Turkey run in
        // `docs/notes/2026-12-11-address-formats.md` exercises it.
        let neighbourhoods = StreetTable::open(&neighbourhoods_path(workdir.path()))?;
        assert_eq!(neighbourhoods.len(), 0);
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
                ("Piazza Grande".to_string(), "Piazza Grande".to_string()),
                ("Piazza Grande".to_string(), "Grosser Platz".to_string())
            ]
        );
        let table = build(&mut reader, &prunings, &progress, workdir.path())?;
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
    fn test_street_relations_file() -> Result<()> {
        let workdir = TempDir::new()?;
        let path = relations_path(workdir.path());
        let rows = [
            (7, "Plaza Mayor", "Plaza Mayor"),
            (7, "Plaza Mayor", "Plaza Mayor"),
            (8, "Plaza Mayor", "Plaza Mayor"),
            (8, "Tab\tSquare", "Tab\tSquare"),
            (8, "Rynek", "Rynek"),
        ]
        .into_iter()
        .map(|(w, n, m)| (w, n.to_string(), m.to_string()));
        let relations = StreetRelations::create(rows, 2, &path)?;
        assert_eq!(relations.relations(), 2);
        assert_eq!(relations.way_count(), 2);
        assert_eq!(relations.names(7).len(), 1);
        assert_eq!(relations.names(8).len(), 2);
        assert!(relations.names(9).is_empty());
        assert!(!path.with_extension("tmp").exists());
        let again = StreetRelations::open(&path)?;
        assert_eq!(again.names(8), relations.names(8));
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
        assert!(names(&[("place", "city"), ("name", "Ankara")]).is_empty());
        assert!(names(&[("addr:neighbourhood", " ")]).is_empty());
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
