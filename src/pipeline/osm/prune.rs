use super::{BlobReader, admin, decode_feature_id, encode_feature_id, streets};
use crate::{
    make_progress_bar,
    matchers::MatchMask,
    pipeline::{EXTERNAL_SORT_CHUNK_BYTES, earliest_modified},
    tables::{CoordTable, Edge, GraphTable, StringCounts, U64Set},
};
use anyhow::{Ok, Result};
use geo::Coord;
use indicatif::{MultiProgress, ProgressBar};
use osm_pbf_iter::{Blob, Primitive, PrimitiveBlock, RelationMemberType};
use rayon::prelude::*;
use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    sync::mpsc::{channel, sync_channel},
    thread,
};

/// Which parts of OpenStreetMap we need for conflation.
pub struct Prunings<'a> {
    pub coords: CoordTable<'a>,
    pub strings: StringCounts<'a>,
    pub keep_nodes: U64Set,
    pub keep_ways: U64Set,
    pub keep_relations: U64Set,
    pub relation_members: U64Set,
    pub relation_graph: GraphTable<'a>,
    /// The positions of the nodes that the street-name index keeps; see
    /// [streets].
    pub street_coords: CoordTable<'a>,
    /// The names of the streets mapped as relations, by their outer
    /// member ways; see [streets].
    pub street_relations: streets::StreetRelations,
    /// The houses of `associatedStreet` relations, and the relations'
    /// names; see [streets::AssociatedStreets].
    pub associated_streets: streets::AssociatedStreets<'a>,
    /// The IDs of the member ways of admin-unit relations; see [admin].
    pub admin_ways: U64Set,
    /// The positions of the nodes of those ways, and of closed place
    /// ways; see [admin].
    pub admin_coords: CoordTable<'a>,
}

/// Output of [prune_relations], the first  step of pruning.
struct PruneRelationsOutput<'a> {
    /// The IDs of OpenStreetMap relations we want to keep.
    ///
    /// For example, a
    /// [multipolygon](https://wiki.openstreetmap.org/wiki/Relation:multipolygon)
    /// tagged with `amenity=restaurant` becomes an element of this set,
    /// wherease a relation tagged with `boundary=administrative` gets omitted.
    ///
    /// As of July 2026, this set contains 0.9 million IDs, which is
    /// 6.2% of the 14.6 million relations in OpenStreetMap.
    keep_relations: U64Set,

    /// The IDs of OpenStreetMap features that are members of any relation we want to keep,
    /// either directly or [indirectly](https://wiki.openstreetmap.org/wiki/Super-relation).
    ///
    /// For example, when a
    /// [multipolygon](https://wiki.openstreetmap.org/wiki/Relation:multipolygon)
    /// is tagged with `amenity=restaurant`, the various ways forming its interior holes
    /// and exterior boundary all become be part of this set.
    ///
    /// As of July 2026, this set contains 5.8 million IDs, which is
    /// 0.05% of the 11.9 billion features in OpenStreetMap.
    relation_members: U64Set, // 2413085 nodes, 3368795 ways, 47213 relations

    /// The containment graph between OpenStreetMap relations: Which “child”
    /// relation is itself a member of another, “parent” or
    /// [“super“](https://wiki.openstreetmap.org/wiki/Super-relation),
    /// relation.
    relation_graph: GraphTable<'a>,

    /// The IDs of the ways that make up the border of an admin unit
    /// ([admin::relation_kind]): the members with a role that
    /// [admin::is_ring_member] accepts.
    admin_ways: U64Set,

    /// The names of the streets mapped as relations
    /// ([streets::street_relation_name]), by their outer member ways.
    street_relations: streets::StreetRelations,

    /// The houses of `associatedStreet` relations
    /// ([streets::associated_street_name]), and the relations' names.
    associated_streets: streets::AssociatedStreets<'a>,

    /// The strings that appear the ways and relations we want to keep, and how
    /// often each string gets used. Later down the pipeline, we need these
    /// counters to construct a string pool where more the most frequent strings
    /// get assigned lower numbers.
    ///
    /// For example, when a relation is tagged with `tourism=hotel`,
    /// the strings `"tourism"` and `"hotel"` get added to this counter.
    ///
    /// As of July 2026, this counter contains 1.03 million unique strings,
    /// which is 0.53% of the 194.3 million unique tags in OpenStreetMap.
    strings: StringCounts<'a>,
}

/// Output of [prune_ways], the second step of pruning.
struct PruneWaysOutput<'a> {
    /// The IDs of OpenStreetMap nodes whose coordinates we want to keep.
    ///
    /// For example, when a way is tagged with `tourism=hotel`, the IDs
    /// of its member nodes become part of this set. Likewise, when a relation
    /// or [super-relation](https://wiki.openstreetmap.org/wiki/Super-relation)
    /// is tagged as a hotel, the IDs of all its supporting nodes get included.
    ///
    /// As of July 2026, this set contains 286.7 million node IDs,
    /// which is 2.7% of the 10.7 billion nodes in OpenStreetMap.
    keep_coords: U64Set,

    /// The IDs of OpenStreetMap ways we want to keep.
    ///
    /// For example, when a way is tagged with `tourism=hotel`, it becomes part
    /// of this set, whereas a way tagged as `highway=residential` gets omitted.
    ///
    /// As of July 2026, this set contains 40.3 million way IDs, which is
    /// 3.3% of the 1.2 billion ways in OpenStreetMap.
    keep_ways: U64Set,

    /// The IDs of the nodes that the street-name index keeps: the first,
    /// the last, and every few nodes in between of each named
    /// `highway=*` way ([streets::kept_nodes]), and of each outer way of
    /// a street mapped as a relation. Collected here because
    /// this pass decompresses every way anyway.
    street_nodes: U64Set,

    /// The IDs of the nodes of [PruneRelationsOutput::admin_ways] and of
    /// closed place ways ([admin::place_way_kind]), for the admin-unit
    /// table.
    admin_nodes: U64Set,

    /// The strings that appear the ways and relations we want to keep, and how
    /// often each string gets used. Later down the pipeline, we need these
    /// counters to construct a string pool where more the most frequent strings
    /// get assigned lower numbers.
    ///
    /// For example, when a way or relation is tagged with `tourism=hotel`,
    /// the strings `"tourism"` and `"hotel"` get added to this counter.
    ///
    /// As of July 2026, this counter contains 9.3 million unique strings,
    /// which is 4.8% of the 194.3 million unique tags in OpenStreetMap.
    strings: StringCounts<'a>,
}

/// Output of [prune_nodes], the third step of pruning.
struct PruneNodesOutput<'a> {
    /// The IDs of OpenStreetMap nodes we want to keep, for example
    /// nodes tagged with `tourism=hotel`.
    ///
    /// As of July 2026, this set contains 122.5 million node IDs,
    /// which is 1.1% of the 10.7 billion nodes in OpenStreetMap,
    /// or 41.8% of the 292.9 million OSM nodes with at least one tag.
    keep_nodes: U64Set,

    /// The coordinates we want to keep, keyed by OpenStreetMap node ID.
    ///
    /// For example, when a way is tagged with `tourism=hotel`, the coordinates
    /// of its member nodes become part of this table. Likewise, when a relation
    /// or [super-relation](https://wiki.openstreetmap.org/wiki/Super-relation)
    /// is tagged as a hotel, the coordiantes of all its supporting nodes get
    /// included.
    ///
    /// As of July 2026, this map contains coordinates for 286.7 million nodes,
    /// which is 2.7% of the 10.7 billion node coordinates in OpenStreetMap.
    coords: CoordTable<'a>,

    /// The positions of [PruneWaysOutput::street_nodes], for the
    /// street-name index. Collected here because this pass decompresses
    /// every node anyway.
    street_coords: CoordTable<'a>,

    /// The positions of [PruneWaysOutput::admin_nodes], for the
    /// admin-unit table.
    admin_coords: CoordTable<'a>,

    /// The strings we want to keep, and how often each string gets used.
    /// Later down the pipeline, we need these counters to construct a string pool
    /// where more the most frequent strings get assigned lower numbers.
    ///
    /// For example, when a node, way or relation is tagged with `tourism=hotel`,
    /// the strings `"tourism"` and `"hotel"` get added to this counter.
    /// The strings also include relation roles such as `"inner"`.
    ///
    /// As of July 2026, this counter contains 30.8 million unique strings,
    /// which is 15.9% of the 194.3 million unique tags in OpenStreetMap.
    strings: StringCounts<'a>,
}

impl<'a> Prunings<'a> {
    pub fn create(
        osm_reader: &mut BlobReader<File>,
        progress: &MultiProgress,
        workdir: &Path,
    ) -> Result<Prunings<'a>> {
        let rels_output = prune_relations(osm_reader, progress, workdir)?;
        let ways_output = prune_ways(osm_reader, &rels_output, progress, workdir)?;
        let nodes_output = prune_nodes(
            osm_reader,
            &ways_output,
            &rels_output.associated_streets,
            progress,
            workdir,
        )?;
        Ok(Prunings {
            coords: nodes_output.coords,
            strings: nodes_output.strings,
            keep_nodes: nodes_output.keep_nodes,
            keep_ways: ways_output.keep_ways,
            keep_relations: rels_output.keep_relations,
            relation_members: rels_output.relation_members,
            relation_graph: rels_output.relation_graph,
            street_coords: nodes_output.street_coords,
            street_relations: rels_output.street_relations,
            associated_streets: rels_output.associated_streets,
            admin_ways: rels_output.admin_ways,
            admin_coords: nodes_output.admin_coords,
        })
    }
}

/// Runs the pipeline step `osm.prune.rels`.
fn prune_relations<'a>(
    reader: &mut BlobReader<File>,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<PruneRelationsOutput<'a>> {
    let progress_bar = make_progress_bar(
        progress,
        "osm.prune.rels  ",
        (reader.count_relation_blobs() as u64) * 2, // two passes
        "blobs",
    );

    let (relations, rel_graph, admin_ways, street_relations, associated_streets) =
        prune_relations_pass_1(reader, &progress_bar, workdir)?;
    let (rel_members, strings) =
        prune_relations_pass_2(reader, &relations, &rel_graph, &progress_bar, workdir)?;

    progress_bar.finish_with_message(format!(
        "blobs → {} relations with {} members, {} graph edges, {} strings",
        relations.len(),
        rel_members.len(),
        rel_graph.edge_count(),
        strings.len(),
    ));

    Ok(PruneRelationsOutput {
        keep_relations: relations,
        relation_members: rel_members,
        relation_graph: rel_graph,
        admin_ways,
        street_relations,
        associated_streets,
        strings,
    })
}

/// Pipeline step `osm.prune.rels`, pass 1 of 2.
fn prune_relations_pass_1<'a>(
    reader: &mut BlobReader<File>,
    progress_bar: &ProgressBar,
    workdir: &Path,
) -> Result<(
    U64Set,
    GraphTable<'a>,
    U64Set,
    streets::StreetRelations,
    streets::AssociatedStreets<'a>,
)> {
    let keep_relations_path = workdir.join("osm-prune.keep-relations");
    let relation_graph_path = workdir.join("osm-prune.relation-graph");
    let admin_ways_path = workdir.join("osm-prune.admin-ways");
    let street_relations_path = streets::relations_path(workdir);
    let associated_houses_path = streets::associated_houses_path(workdir);
    let associated_names_path = streets::associated_names_path(workdir);
    let output_paths: [&Path; 6] = [
        &keep_relations_path,
        &relation_graph_path,
        &admin_ways_path,
        &street_relations_path,
        &associated_houses_path,
        &associated_names_path,
    ];
    if output_paths.iter().all(|p| p.exists())
        && earliest_modified(&output_paths)? >= reader.modified()?
    {
        let keep_relations = U64Set::open(&keep_relations_path)?;
        let relations_graph = GraphTable::open(&relation_graph_path)?;
        let admin_ways = U64Set::open(&admin_ways_path)?;
        let street_relations = streets::StreetRelations::open(&street_relations_path)?;
        let associated_streets =
            streets::AssociatedStreets::open(&associated_houses_path, &associated_names_path)?;
        return Ok((
            keep_relations,
            relations_graph,
            admin_ways,
            street_relations,
            associated_streets,
        ));
    }

    let mut relations_graph: Option<GraphTable<'_>> = None;
    let mut admin_ways: Option<U64Set> = None;
    let mut street_relations: Option<streets::StreetRelations> = None;
    let mut associated_streets: Option<streets::AssociatedStreets> = None;
    let street_relation_count = AtomicU64::new(0);
    thread::scope(|s| {
        let progress_bar = &progress_bar;
        let num_workers = usize::from(thread::available_parallelism()?);
        let (blob_tx, blob_rx) = sync_channel::<Blob>(num_workers);
        let (keep_tx, keep_rx) = sync_channel::<u64>(1024);
        let (edge_tx, edge_rx) = sync_channel::<Edge>(1024);
        let (admin_tx, admin_rx) = sync_channel::<u64>(64 * 1024);
        let (street_tx, street_rx) = sync_channel::<(u64, u64, String, String)>(64 * 1024);
        let (house_tx, house_rx) = sync_channel::<(u64, u64)>(64 * 1024);
        // Unbounded, since its receiver only reads once the houses
        // are all sorted; there are some 580,000 names.
        let (associated_tx, associated_rx) = channel::<(u64, String)>();
        let street_relation_count = &street_relation_count;
        let blob_producer = s.spawn(|| reader.send_relation_blobs(blob_tx));
        let blob_consumer = s.spawn(move || {
            blob_rx.into_iter().par_bridge().try_for_each(|blob| {
                let data = blob.into_data(); // decompress
                let block = PrimitiveBlock::parse(&data);
                for primitive in block.primitives() {
                    if let Primitive::Relation(rel) = primitive {
                        // Build table of relations worth keeping.
                        let mut mask = MatchMask::default();
                        for (key, value) in rel.tags() {
                            mask.add_tag(key, value);
                        }
                        if !mask.is_empty() {
                            keep_tx.send(rel.id)?;
                        }

                        // The border ways of admin units; see [admin].
                        if admin::relation_kind(rel.tags()).is_some() {
                            for (role, member_id, member_type) in rel.members() {
                                if member_type == RelationMemberType::Way
                                    && admin::is_ring_member(role)
                                {
                                    admin_tx.send(member_id)?;
                                }
                            }
                        }

                        // Streets mapped as relations, such as squares;
                        // see [streets].
                        let tags: Vec<(&str, &str)> = rel.tags().collect();
                        if let Some(name) = streets::street_relation_name(&tags) {
                            street_relation_count.fetch_add(1, Ordering::Relaxed);
                            let names = streets::index_names(name, &tags);
                            for (role, member_id, member_type) in rel.members() {
                                if member_type == RelationMemberType::Way
                                    && streets::is_street_relation_way(role)
                                {
                                    for match_name in &names {
                                        street_tx.send((
                                            member_id,
                                            rel.id,
                                            name.to_string(),
                                            match_name.to_string(),
                                        ))?;
                                    }
                                }
                            }
                        }

                        // Addresses kept as houses of a street; see
                        // [streets::AssociatedStreets].
                        if let Some(name) = streets::associated_street_name(&tags) {
                            associated_tx.send((rel.id, name.to_string()))?;
                            for (role, member_id, member_type) in rel.members() {
                                if member_type != RelationMemberType::Relation
                                    && streets::is_associated_house(role)
                                {
                                    let house = encode_feature_id(member_type, member_id);
                                    house_tx.send((house, rel.id))?;
                                }
                            }
                        }

                        // Build relations graph.
                        for (_, member_id, member_type) in rel.members() {
                            if member_type == RelationMemberType::Relation {
                                edge_tx.send(Edge {
                                    child: member_id,
                                    parent: rel.id,
                                })?;
                            }
                        }
                    };
                }
                progress_bar.inc(1);
                Ok(())
            })
        });
        // keep_writer, graph_writer, admin_writer and associated_writer
        // each run their own external sort concurrently in this scope --
        // split the chunk-size budget between them so their combined
        // peak memory stays within one EXTERNAL_SORT_CHUNK_BYTES, not
        // four times it.
        const CONCURRENT_SORTS: usize = 4;
        let street_writer = s.spawn(|| {
            // The channel closes once the consumer is done, so by then
            // the count is final. The rows are few enough to hold.
            let rows: Vec<_> = street_rx.into_iter().collect();
            street_relations = Some(streets::StreetRelations::create(
                rows.into_iter(),
                street_relation_count.load(Ordering::Relaxed),
                &street_relations_path,
            )?);
            Ok(())
        });
        let associated_writer = s.spawn(|| {
            associated_streets = Some(streets::AssociatedStreets::create(
                house_rx.into_iter(),
                associated_rx.into_iter(),
                workdir,
                &associated_houses_path,
                &associated_names_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )?);
            Ok(())
        });
        let admin_writer = s.spawn(|| {
            admin_ways = Some(U64Set::create(
                admin_rx.into_iter(),
                workdir,
                &admin_ways_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )?);
            Ok(())
        });
        let keep_writer = s.spawn(|| {
            U64Set::create(
                keep_rx.into_iter(),
                workdir,
                &keep_relations_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )
        });
        let graph_writer = s.spawn(|| {
            relations_graph = Some(GraphTable::create(
                edge_rx.into_iter(),
                workdir,
                &relation_graph_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )?);
            Ok(())
        });
        keep_writer.join().expect("panic in keep_writer")?;
        graph_writer.join().expect("panic in graph_writer")?;
        admin_writer.join().expect("panic in admin_writer")?;
        street_writer.join().expect("panic in street_writer")?;
        associated_writer
            .join()
            .expect("panic in associated_writer")?;
        blob_consumer.join().expect("panic in consumer")?;
        blob_producer.join().expect("panic in producer")?;
        Ok(())
    })?;

    let keep_relations = U64Set::open(&keep_relations_path)?;
    let admin_ways = admin_ways.expect("admin_ways");
    log::info!(
        admin_ways = admin_ways.len();
        "collected the border ways of admin units"
    );
    let street_relations = street_relations.expect("street_relations");
    log::info!(
        street_relations = street_relations.relations(),
        street_relation_ways = street_relations.way_count();
        "collected the streets mapped as relations"
    );
    let associated_streets = associated_streets.expect("associated_streets");
    log::info!(
        associated_streets = associated_streets.relations(),
        associated_street_houses = associated_streets.house_count();
        "collected the houses of associatedStreet relations"
    );
    Ok((
        keep_relations,
        relations_graph.expect("graph"),
        admin_ways,
        street_relations,
        associated_streets,
    ))
}

/// Pipeline step `osm.prune.rels`, pass 2 of 2.
fn prune_relations_pass_2<'a>(
    reader: &mut BlobReader<File>,
    keep_1: &U64Set,
    graph: &GraphTable<'_>,
    progress_bar: &ProgressBar,
    workdir: &Path,
) -> Result<(U64Set, StringCounts<'a>)> {
    let rel_members_path = workdir.join("osm-prune.relation-members");
    let strings_path = workdir.join("osm-prune-rels.strings");
    if rel_members_path.exists() && strings_path.exists() {
        let input_modified = reader
            .modified()?
            .max(keep_1.modified()?)
            .max(graph.modified()?);
        if earliest_modified(&[&rel_members_path, &strings_path])? >= input_modified {
            let rel_members = U64Set::open(&rel_members_path)?;
            let strings = StringCounts::open(&strings_path)?;
            return Ok((rel_members, strings));
        }
    }

    let mut rel_members: Option<U64Set> = None;
    thread::scope(|s| {
        let progress_bar = &progress_bar;
        let num_workers = usize::from(thread::available_parallelism()?);
        let (blob_tx, blob_rx) = sync_channel::<Blob>(num_workers);
        let (strings_tx, strings_rx) = sync_channel::<(String, u64)>(1024);
        let (keep_tx, keep_rx) = sync_channel::<u64>(1024);
        let blob_producer = s.spawn(|| reader.send_relation_blobs(blob_tx));
        let blob_consumer = s.spawn(move || {
            blob_rx.into_iter().par_bridge().try_for_each(|blob| {
                let data = blob.into_data(); // decompress
                let block = PrimitiveBlock::parse(&data);
                for primitive in block.primitives() {
                    if let Primitive::Relation(rel) = primitive
                        && graph.ancestors(rel.id).any(|id| keep_1.contains(id))
                    {
                        keep_tx.send(encode_feature_id(RelationMemberType::Relation, rel.id))?;
                        for (role_name, member_id, member_type) in rel.members() {
                            strings_tx.send((String::from(role_name), 1))?;
                            keep_tx.send(encode_feature_id(member_type, member_id))?;
                        }
                        for (tag_key, tag_value) in rel.tags() {
                            strings_tx.send((String::from(tag_key), 1))?;
                            strings_tx.send((String::from(tag_value), 1))?;
                        }
                    }
                }
                progress_bar.inc(1);
                Ok(())
            })
        });

        // keep_writer and strings_writer each run their own external sort
        // concurrently in this scope -- split the chunk-size budget
        // between the two so their combined peak memory stays within one
        // EXTERNAL_SORT_CHUNK_BYTES, not double it.
        const CONCURRENT_SORTS: usize = 2;
        let keep_writer = s.spawn(|| {
            rel_members = Some(U64Set::create(
                keep_rx.into_iter(),
                workdir,
                &rel_members_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )?);
            Ok(())
        });

        let strings_writer = s.spawn(|| {
            StringCounts::create(
                strings_rx.into_iter(),
                workdir,
                &strings_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )
        });

        strings_writer.join().expect("panic in strings_writer")?;
        keep_writer.join().expect("panic in keep_writer")?;
        blob_consumer.join().expect("panic in blob_consumer")?;
        blob_producer.join().expect("panic in blob_producer")?;
        Ok(())
    })?;

    let strings = StringCounts::open(&strings_path)?;
    Ok((rel_members.expect("rel_members"), strings))
}

/// Runs the pipeline step `osm.prune.rels`.
fn prune_ways<'a>(
    reader: &mut BlobReader<File>,
    rels_output: &PruneRelationsOutput,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<PruneWaysOutput<'a>> {
    let relation_members = &rels_output.relation_members;

    let keep_ways_path = PathBuf::from(workdir).join("osm-prune.keep-ways");
    let keep_coords_path = PathBuf::from(workdir).join("osm-prune.keep-coords");
    let strings_path = PathBuf::from(workdir).join("osm-prune-ways.strings");
    let street_nodes_path = PathBuf::from(workdir).join("osm-prune.street-nodes");
    let admin_nodes_path = PathBuf::from(workdir).join("osm-prune.admin-nodes");
    let admin_ways = &rels_output.admin_ways;
    let street_relations = &rels_output.street_relations;
    let associated_streets = &rels_output.associated_streets;
    let output_paths: [&Path; 5] = [
        &keep_ways_path,
        &keep_coords_path,
        &strings_path,
        &street_nodes_path,
        &admin_nodes_path,
    ];
    if output_paths.iter().all(|p| p.exists()) {
        let input_modified = reader
            .modified()?
            .max(relation_members.modified()?)
            .max(admin_ways.modified()?)
            .max(street_relations.modified()?)
            .max(associated_streets.modified()?)
            .max(rels_output.strings.modified()?);
        if earliest_modified(&output_paths)? >= input_modified {
            return Ok(PruneWaysOutput {
                keep_ways: U64Set::open(&keep_ways_path)?,
                keep_coords: U64Set::open(&keep_coords_path)?,
                street_nodes: U64Set::open(&street_nodes_path)?,
                admin_nodes: U64Set::open(&admin_nodes_path)?,
                strings: StringCounts::open(&strings_path)?,
            });
        }
    }

    let progress_bar = make_progress_bar(
        progress,
        "osm.prune.ways  ",
        reader.count_way_blobs() as u64,
        "blobs",
    );

    let mut keep_coords: Option<U64Set> = None;
    let mut keep_ways: Option<U64Set> = None;
    let mut street_nodes: Option<U64Set> = None;
    let mut admin_nodes: Option<U64Set> = None;
    thread::scope(|s| {
        let progress_bar = &progress_bar;
        let num_workers = usize::from(thread::available_parallelism()?);
        let (blob_tx, blob_rx) = sync_channel::<Blob>(num_workers);
        let (coords_tx, coords_rx) = sync_channel::<u64>(64 * 1024);
        let (strings_tx, strings_rx) = sync_channel::<(String, u64)>(64 * 1024);
        let (ways_tx, ways_rx) = sync_channel::<u64>(64 * 1024);
        let (street_nodes_tx, street_nodes_rx) = sync_channel::<u64>(64 * 1024);
        let (admin_nodes_tx, admin_nodes_rx) = sync_channel::<u64>(64 * 1024);
        let blob_producer = s.spawn(|| reader.send_way_blobs(blob_tx));

        let coords_tx_1 = coords_tx.clone(); // ownership moved into blob_consumer
        let strings_tx_1 = strings_tx.clone(); // ownership moved into blob_consumer
        let blob_consumer = s.spawn(move || {
            blob_rx.into_iter().par_bridge().try_for_each(|blob| {
                let data = blob.into_data(); // decompress
                let block = PrimitiveBlock::parse(&data);
                for primitive in block.primitives() {
                    if let Primitive::Way(way) = primitive {
                        let mut mask = MatchMask::default();
                        for (key, value) in way.tags() {
                            mask.add_tag(key, value);
                        }

                        let way_feature_id = encode_feature_id(RelationMemberType::Way, way.id);
                        if !mask.is_empty() || relation_members.contains(way_feature_id) {
                            ways_tx.send(way.id)?;
                            for node_id in way.refs() {
                                if node_id > 0 {
                                    coords_tx_1.send(node_id as u64)?;
                                }
                            }
                            for (tag_key, tag_value) in way.tags() {
                                strings_tx_1.send((String::from(tag_key), 1))?;
                                strings_tx_1.send((String::from(tag_value), 1))?;
                            }
                        }
                        if streets::street_name(way.tags()).is_some()
                            || street_relations.contains(way.id)
                        {
                            let refs: Vec<i64> = way.refs().collect();
                            for node_id in streets::kept_nodes(&refs) {
                                street_nodes_tx.send(node_id)?;
                            }
                        }
                        // The admin-unit table needs every node of the
                        // border ways of units, and of closed place ways.
                        if admin_ways.contains(way.id)
                            || admin::place_way_kind(way.tags())
                                .is_some_and(|_| admin::is_closed(&way.refs().collect::<Vec<_>>()))
                        {
                            for node_id in way.refs() {
                                if node_id > 0 {
                                    admin_nodes_tx.send(node_id as u64)?;
                                }
                            }
                        }
                        // The neighbourhood-name, address-street and
                        // house-number indices place a way at its first
                        // node.
                        if (!streets::neighbourhood_names(way.tags()).is_empty()
                            || streets::addr_street(way.tags()).is_some()
                            || streets::block_address(way.tags()).is_some()
                            || (streets::lacks_addr_street(way.tags())
                                && !associated_streets.names(way_feature_id).is_empty()))
                            && let Some(node_id) = way.refs().find(|id| *id > 0)
                        {
                            street_nodes_tx.send(node_id as u64)?;
                        }
                    }
                }
                progress_bar.inc(1);
                Ok(())
            })
        });

        // We need the coordinates of all nodes that participate in any relation.
        let rel_member_collector = s.spawn(move || {
            for member_id in rels_output.relation_members.iter() {
                if let Some((RelationMemberType::Node, node_id)) = decode_feature_id(member_id) {
                    coords_tx.send(node_id)?;
                }
            }
            Ok(())
        });
        // keep_ways_writer, keep_coords_writer, street_nodes_writer,
        // admin_nodes_writer and strings_writer (below) each run their
        // own external sort concurrently in this scope -- split the
        // chunk-size budget five ways so their combined peak memory
        // stays within one EXTERNAL_SORT_CHUNK_BYTES, not five times it.
        const CONCURRENT_SORTS: usize = 5;
        let admin_nodes_writer = s.spawn(|| {
            admin_nodes = Some(U64Set::create(
                admin_nodes_rx.into_iter(),
                workdir,
                &admin_nodes_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )?);
            Ok(())
        });
        let street_nodes_writer = s.spawn(|| {
            street_nodes = Some(U64Set::create(
                street_nodes_rx.into_iter(),
                workdir,
                &street_nodes_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )?);
            Ok(())
        });
        let keep_ways_writer = s.spawn(|| {
            keep_ways = Some(U64Set::create(
                ways_rx.into_iter(),
                workdir,
                &keep_ways_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )?);
            Ok(())
        });
        let keep_coords_writer = s.spawn(|| {
            keep_coords = Some(U64Set::create(
                coords_rx.into_iter(),
                workdir,
                &keep_coords_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )?);
            Ok(())
        });

        // Merge [PruneRelationsOutput.strings] into our own string counts.
        let rel_strings_reader = s.spawn(move || {
            for (s, count) in rels_output.strings.iter() {
                strings_tx.send((String::from(s), count))?;
            }
            Ok(())
        });

        let strings_writer = s.spawn(|| {
            StringCounts::create(
                strings_rx.into_iter(),
                workdir,
                &strings_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )
        });

        strings_writer.join().expect("panic in strings_writer")?;
        keep_coords_writer
            .join()
            .expect("panic in keep_coords_writer")?;
        keep_ways_writer
            .join()
            .expect("panic in keep_ways_writer")?;
        street_nodes_writer
            .join()
            .expect("panic in street_nodes_writer")?;
        admin_nodes_writer
            .join()
            .expect("panic in admin_nodes_writer")?;
        rel_strings_reader
            .join()
            .expect("panic in rel_strings_reader")?;
        rel_member_collector
            .join()
            .expect("panic in rel_member_collector")?;
        blob_consumer.join().expect("panic in blob_consumer")?;
        blob_producer.join().expect("panic in blob_producer")?;
        Ok(())
    })?;

    let keep_ways = keep_ways.expect("keep_ways");
    let keep_coords = keep_coords.expect("keep_coords");
    let street_nodes = street_nodes.expect("street_nodes");
    let admin_nodes = admin_nodes.expect("admin_nodes");
    let strings = StringCounts::open(&strings_path)?;
    progress_bar.finish_with_message(format!(
        "blobs → {} ways, {} coords, {} street nodes, {} strings",
        keep_ways.len(),
        keep_coords.len(),
        street_nodes.len(),
        strings.len()
    ));
    log::info!(
        street_nodes = street_nodes.len(),
        street_nodes_bytes = std::fs::metadata(&street_nodes_path)?.len();
        "collected street nodes"
    );
    log::info!(
        admin_nodes = admin_nodes.len(),
        admin_nodes_bytes = std::fs::metadata(&admin_nodes_path)?.len();
        "collected admin nodes"
    );

    Ok(PruneWaysOutput {
        keep_ways,
        keep_coords,
        street_nodes,
        admin_nodes,
        strings,
    })
}

fn prune_nodes<'a>(
    reader: &mut BlobReader<File>,
    ways_output: &PruneWaysOutput,
    associated_streets: &streets::AssociatedStreets,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<PruneNodesOutput<'a>> {
    let keep_coords = &ways_output.keep_coords;
    let keep_nodes_path = PathBuf::from(workdir).join("osm-prune.keep-nodes");
    let coords_path = PathBuf::from(workdir).join("osm-prune.coords");
    let strings_path = PathBuf::from(workdir).join("osm-prune.strings");
    let street_nodes = &ways_output.street_nodes;
    let street_coords_path = PathBuf::from(workdir).join("osm-prune.street-coords");
    let admin_nodes = &ways_output.admin_nodes;
    let admin_coords_path = PathBuf::from(workdir).join("osm-prune.admin-coords");
    let neighbourhood_nodes_path = streets::neighbourhood_nodes_path(workdir);
    let place_nodes_path = streets::place_nodes_path(workdir);
    let addr_street_nodes_path = streets::addr_street_nodes_path(workdir);
    let house_number_nodes_path = streets::house_number_nodes_path(workdir);
    let output_paths: [&Path; 9] = [
        &keep_nodes_path,
        &coords_path,
        &strings_path,
        &street_coords_path,
        &admin_coords_path,
        &neighbourhood_nodes_path,
        &place_nodes_path,
        &addr_street_nodes_path,
        &house_number_nodes_path,
    ];
    if output_paths.iter().all(|p| p.exists()) {
        let input_modified = reader
            .modified()?
            .max(keep_coords.modified()?)
            .max(street_nodes.modified()?)
            .max(admin_nodes.modified()?)
            .max(associated_streets.modified()?)
            .max(ways_output.strings.modified()?);
        if earliest_modified(&output_paths)? >= input_modified {
            let keep_nodes = U64Set::open(&keep_nodes_path)?;
            let coords = CoordTable::open(&coords_path)?;
            let street_coords = CoordTable::open(&street_coords_path)?;
            let admin_coords = CoordTable::open(&admin_coords_path)?;
            let strings = StringCounts::open(&strings_path)?;
            return Ok(PruneNodesOutput {
                keep_nodes,
                coords,
                street_coords,
                admin_coords,
                strings,
            });
        }
    }

    let progress_bar = make_progress_bar(
        progress,
        "osm.prune.nodes ",
        reader.count_node_blobs() as u64,
        "blobs",
    );

    let mut keep_nodes: Option<U64Set> = None;
    thread::scope(|s| {
        let progress_bar = &progress_bar;
        let num_workers = usize::from(thread::available_parallelism()?);
        let (blob_tx, blob_rx) = sync_channel::<Blob>(num_workers);
        let (keep_tx, keep_rx) = sync_channel::<u64>(64 * 1024);
        let (coords_tx, coords_rx) = sync_channel::<(u64, Coord)>(64 * 1024);
        let (street_coords_tx, street_coords_rx) = sync_channel::<(u64, Coord)>(64 * 1024);
        let (admin_coords_tx, admin_coords_rx) = sync_channel::<(u64, Coord)>(64 * 1024);
        let (strings_tx, strings_rx) = sync_channel::<(String, u64)>(64 * 1024);
        let (neighbourhood_tx, neighbourhood_rx) = sync_channel::<(u64, String)>(64 * 1024);
        let (place_tx, place_rx) = sync_channel::<(u64, String, String)>(64 * 1024);
        let (addr_street_tx, addr_street_rx) = sync_channel::<(u64, String)>(64 * 1024);
        let (house_number_tx, house_number_rx) = sync_channel::<(u64, String, String)>(64 * 1024);
        let producer = s.spawn(|| reader.send_node_blobs(blob_tx));

        let strings_tx_1 = strings_tx.clone(); // ownership moved into consumer
        let consumer = s.spawn(move || {
            blob_rx.into_iter().par_bridge().try_for_each(|blob| {
                let data = blob.into_data(); // decompress
                let block = PrimitiveBlock::parse(&data);
                for primitive in block.primitives() {
                    if let Primitive::Node(node) = primitive {
                        let node_id = node.id;
                        let coord = Coord {
                            x: node.lon,
                            y: node.lat,
                        };
                        if keep_coords.contains(node_id) {
                            coords_tx.send((node_id, coord))?;
                        }
                        if street_nodes.contains(node_id) {
                            street_coords_tx.send((node_id, coord))?;
                        }
                        if admin_nodes.contains(node_id) {
                            admin_coords_tx.send((node_id, coord))?;
                        }
                        for name in streets::neighbourhood_names(node.tags.iter().copied()) {
                            let cell = streets::cell(node.lat, node.lon);
                            neighbourhood_tx.send((cell, name.to_string()))?;
                        }
                        if let Some(street) = streets::addr_street(node.tags.iter().copied()) {
                            let cell = streets::cell(node.lat, node.lon);
                            addr_street_tx.send((cell, street.to_string()))?;
                            if let Some((street, numbers)) =
                                streets::house_number(node.tags.iter().copied())
                            {
                                house_number_tx.send((cell, street.to_string(), numbers))?;
                            }
                        } else if streets::lacks_addr_street(node.tags.iter().copied()) {
                            // A house of an `associatedStreet` relation.
                            let node_feature_id =
                                encode_feature_id(RelationMemberType::Node, node_id);
                            for street in associated_streets.names(node_feature_id) {
                                let cell = streets::cell(node.lat, node.lon);
                                addr_street_tx.send((cell, street.to_string()))?;
                            }
                        }
                        if let Some((district, block)) =
                            streets::block_address(node.tags.iter().copied())
                        {
                            let cell = streets::cell(node.lat, node.lon);
                            house_number_tx.send((cell, district, block))?;
                        }
                        for (cell, name, key) in
                            streets::place_rows(node.lat, node.lon, node.tags.iter().copied())
                        {
                            place_tx.send((cell, name.to_string(), key))?;
                        }

                        let keep_node = {
                            let mut mask = MatchMask::default();
                            for (key, value) in node.tags.iter() {
                                mask.add_tag(key, value);
                            }
                            !mask.is_empty()
                        };
                        if keep_node {
                            keep_tx.send(node.id)?;
                            for (key, value) in node.tags {
                                strings_tx_1.send((String::from(key), 1))?;
                                strings_tx_1.send((String::from(value), 1))?;
                            }
                        }
                    }
                }
                progress_bar.inc(1);
                Ok(())
            })
        });

        // Merge [PruneWaysOutput.strings] (which already contain the counts
        // for relations) into our own string counts.
        let way_strings_reader = s.spawn(move || {
            for (s, count) in ways_output.strings.iter() {
                strings_tx.send((String::from(s), count))?;
            }
            Ok(())
        });

        // strings_writer, coords_writer, street_coords_writer,
        // admin_coords_writer and keep_nodes_writer each run their own
        // external sort concurrently in this scope -- split the
        // chunk-size budget five ways so their combined peak memory
        // stays within one EXTERNAL_SORT_CHUNK_BYTES, not five times it.
        const CONCURRENT_SORTS: usize = 5;
        let admin_coords_writer = s.spawn(|| {
            CoordTable::create(
                admin_coords_rx.into_iter(),
                workdir,
                &admin_coords_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )
        });
        let neighbourhood_writer = s.spawn(|| {
            use std::io::Write;
            let tmp = neighbourhood_nodes_path.with_extension("tmp");
            let mut out = std::io::BufWriter::new(File::create(&tmp)?);
            // Nodes come in id order, and imports give neighbouring
            // ids neighbouring positions, so many repeats are adjacent.
            let mut last: Option<(u64, String)> = None;
            for (cell, name) in neighbourhood_rx {
                let name = name.replace(['\t', '\n'], " ");
                if last.as_ref().is_some_and(|(c, n)| *c == cell && *n == name) {
                    continue;
                }
                writeln!(out, "{cell}\t{name}")?;
                last = Some((cell, name));
            }
            out.flush()?;
            drop(out);
            std::fs::rename(&tmp, &neighbourhood_nodes_path)?;
            Ok(())
        });
        let place_writer = s.spawn(|| {
            use std::io::Write;
            // `with_extension` would give `osm-prune.tmp`, which the
            // neighbourhood writer uses.
            let mut tmp = place_nodes_path.clone();
            tmp.add_extension("tmp");
            let mut out = std::io::BufWriter::new(File::create(&tmp)?);
            for (cell, name, key) in place_rx {
                let name = name.replace(['\t', '\n'], " ");
                writeln!(out, "{cell}\t{name}\t{key}")?;
            }
            out.flush()?;
            drop(out);
            std::fs::rename(&tmp, &place_nodes_path)?;
            Ok(())
        });
        // Not deduplicated: the address-street index counts how many
        // addresses have each street.
        let addr_street_writer = s.spawn(|| {
            use std::io::Write;
            let mut tmp = addr_street_nodes_path.clone();
            tmp.add_extension("tmp");
            let mut out = std::io::BufWriter::new(File::create(&tmp)?);
            for (cell, name) in addr_street_rx {
                writeln!(out, "{cell}\t{name}")?;
            }
            out.flush()?;
            drop(out);
            std::fs::rename(&tmp, &addr_street_nodes_path)?;
            Ok(())
        });
        let house_number_writer = s.spawn(|| {
            use std::io::Write;
            let mut tmp = house_number_nodes_path.clone();
            tmp.add_extension("tmp");
            let mut out = std::io::BufWriter::new(File::create(&tmp)?);
            for (cell, street, numbers) in house_number_rx {
                writeln!(out, "{cell}\t{street}\t{numbers}")?;
            }
            out.flush()?;
            drop(out);
            std::fs::rename(&tmp, &house_number_nodes_path)?;
            Ok(())
        });
        let street_coords_writer = s.spawn(|| {
            CoordTable::create(
                street_coords_rx.into_iter(),
                workdir,
                &street_coords_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )
        });
        let strings_writer = s.spawn(|| {
            StringCounts::create(
                strings_rx.into_iter(),
                workdir,
                &strings_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )
        });
        let coords_writer = s.spawn(|| {
            CoordTable::create(
                coords_rx.into_iter(),
                workdir,
                &coords_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )
        });
        let keep_nodes_writer = s.spawn(|| {
            keep_nodes = Some(U64Set::create(
                keep_rx.into_iter(),
                workdir,
                &keep_nodes_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )?);
            Ok(())
        });

        strings_writer.join().expect("panic in strings_writer")?;
        coords_writer.join().expect("panic in coords_writer")?;
        street_coords_writer
            .join()
            .expect("panic in street_coords_writer")?;
        admin_coords_writer
            .join()
            .expect("panic in admin_coords_writer")?;
        neighbourhood_writer
            .join()
            .expect("panic in neighbourhood_writer")?;
        place_writer.join().expect("panic in place_writer")?;
        addr_street_writer
            .join()
            .expect("panic in addr_street_writer")?;
        house_number_writer
            .join()
            .expect("panic in house_number_writer")?;
        keep_nodes_writer
            .join()
            .expect("panic in keep_nodes_writer")?;
        way_strings_reader
            .join()
            .expect("panic in way_strings_reader")?;
        consumer.join().expect("panic in consumer")?;
        producer.join().expect("panic in producer")?;

        Ok(())
    })?;

    let keep_nodes = keep_nodes.expect("keep_nodes");
    let coords = CoordTable::open(&coords_path)?;
    let street_coords = CoordTable::open(&street_coords_path)?;
    let admin_coords = CoordTable::open(&admin_coords_path)?;
    let strings = StringCounts::open(&strings_path)?;
    progress_bar.finish_with_message(format!(
        "blobs → {} nodes, {} coords, {} street coords, {} strings",
        keep_nodes.len(),
        coords.len(),
        street_coords.len(),
        strings.len()
    ));
    log::info!(
        street_coords = street_coords.len(),
        street_coords_bytes = std::fs::metadata(&street_coords_path)?.len();
        "collected street coordinates"
    );
    log::info!(
        admin_coords = admin_coords.len(),
        admin_coords_bytes = std::fs::metadata(&admin_coords_path)?.len();
        "collected admin coordinates"
    );
    Ok(PruneNodesOutput {
        keep_nodes,
        coords,
        street_coords,
        admin_coords,
        strings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};
    use tempfile::TempDir;

    fn test_data_path(filename: &str) -> PathBuf {
        let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        path.push("tests");
        path.push("test_data");
        path.push(filename);
        path
    }

    /// Regression test for https://github.com/brawer/osmdiffs/issues/704:
    /// before the fix, this function's cache-skip check only asked
    /// whether its output files exist, never whether the planet file
    /// they were built from has changed since -- so a workdir reused
    /// against a newer planet file would silently keep serving output
    /// built from the old one. Simulated here by backdating a corrupted
    /// cached output below the (freshly touched) planet file's mtime:
    /// under the old check the corrupted file would just get reopened
    /// (and fail), under the fix it gets detected as stale and rebuilt.
    #[test]
    fn prune_relations_pass_1_rebuilds_when_the_planet_file_gets_newer() -> Result<()> {
        let workdir = TempDir::new()?;
        let pbf_path = workdir.path().join("planet.osm.pbf");
        std::fs::copy(test_data_path("zugerland.osm.pbf"), &pbf_path)?;

        let mut file = File::open(&pbf_path)?;
        let mut reader = BlobReader::open(&mut file)?;
        let progress = MultiProgress::new();
        let progress_bar = make_progress_bar(
            &progress,
            "test",
            reader.count_relation_blobs() as u64,
            "blobs",
        );

        let (keep_relations, _graph, _admin_ways, _street_relations, _associated) =
            prune_relations_pass_1(&mut reader, &progress_bar, workdir.path())?;
        let real_count = keep_relations.len();

        let keep_relations_path = workdir.path().join("osm-prune.keep-relations");
        std::fs::write(&keep_relations_path, b"not a valid U64Set file")?;
        let past = SystemTime::now() - Duration::from_secs(3600);
        File::open(&keep_relations_path)?.set_modified(past)?;
        File::open(&pbf_path)?.set_modified(SystemTime::now())?;

        let (keep_relations, _graph, _admin_ways, _street_relations, _associated) =
            prune_relations_pass_1(&mut reader, &progress_bar, workdir.path())?;
        assert_eq!(keep_relations.len(), real_count);

        Ok(())
    }
}
