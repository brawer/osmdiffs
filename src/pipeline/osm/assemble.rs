use super::{BlobReader, Prunings, admin, decode_feature_id, encode_feature_id, osm_type_str};
use crate::{
    geometry::{GeometryBuilder, PolygonFill, build_line, build_ring},
    make_progress_bar,
    matchers::MatchMask,
    pipeline::osm::id_tagging_schema::is_area,
    pipeline::{EXTERNAL_SORT_CHUNK_BYTES, earliest_modified},
    tables::{
        BlobTable, CoordTable, FastU64Lookup, Feature, FeatureToIndex, GeometryStore,
        GeometryTable, RecordReader, RecordWriter, RelationMember, StringCounts, StringPool,
        U64Set,
    },
};
use anyhow::{Ok, Result};
use ext_sort::{ExternalSorter, ExternalSorterBuilder, buffer::mem::MemoryLimitedBufferBuilder};
use geo::{Centroid, Geometry, InterpolateLine, algorithm::line_measures::Haversine};
use indicatif::MultiProgress;
use osm_pbf_iter::{Blob, Primitive, PrimitiveBlock, RelationMemberType};
use prost::Message;
use rayon::prelude::*;
use s2::{cellid::CellID, cellunion::CellUnion};
use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::sync_channel,
    },
    thread,
};
use wkb::writer::{write_geometry, write_point};

pub struct Assembly<'a> {
    pub strings: StringPool<'a>,
    pub nodes: RecordReader,
    pub ways: RecordReader,
    pub leaf_relations: RecordReader,
    pub super_relations: RecordReader,

    /// Encoded feature IDs of kept nodes that are used by any way in
    /// OpenStreetMap, whether or not that way was kept. See [assemble_ways].
    pub way_nodes: U64Set,

    /// Encoded feature IDs of kept nodes, ways and relations that are
    /// members of any relation in OpenStreetMap, whether or not that
    /// relation was kept. See [assemble_leaf_relations].
    pub relation_members: U64Set,
}

pub fn assemble<'a>(
    osm: &mut BlobReader<File>,
    prunings: &Prunings,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<Assembly<'a>> {
    let strings = assemble_strings(&prunings.strings, progress, workdir)?;
    let nodes = assemble_nodes(osm, prunings, &strings, progress, workdir)?;
    let ways = assemble_ways(osm, prunings, &strings, progress, workdir)?;
    let leaf_relations =
        assemble_leaf_relations(osm, prunings, &strings, &ways, progress, workdir)?;
    let super_relations = assemble_super_relations(
        prunings,
        &strings,
        &ways,
        &leaf_relations,
        progress,
        workdir,
    )?;
    Ok(Assembly {
        strings,
        nodes,
        ways: ways.ways,
        leaf_relations: leaf_relations.leaf_relations,
        super_relations,
        way_nodes: ways.way_nodes,
        relation_members: leaf_relations.members,
    })
}

/// Where [assemble_strings] writes its `StringPool`. Exposed so callers
/// that need to reopen it later (e.g. `import_osm`'s memoized-shortcut
/// path, once it also needs to return a `StringPool`) don't have to
/// duplicate the literal path.
pub(super) fn strings_path(workdir: &Path) -> PathBuf {
    workdir.join("osm-assemble.strings")
}

fn assemble_strings<'a>(
    strings: &StringCounts,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<StringPool<'a>> {
    let string_pool_path = strings_path(workdir);
    if string_pool_path.exists() {
        let input_modified = strings.modified()?;
        let output_modified = std::fs::metadata(&string_pool_path)?.modified()?;
        if input_modified <= output_modified {
            return StringPool::open(&string_pool_path);
        }
    }

    let read_progress = make_progress_bar(
        progress,
        "osm.assemble.strings        ",
        strings.len() as u64,
        "strings",
    );
    // Not concurrent with any other external sort (unlike several of the
    // sorts in `prune.rs`), so it gets the full chunk-size budget; see
    // `crate::pipeline::EXTERNAL_SORT_CHUNK_BYTES`. Strings vary in
    // length, so this is measured in actual bytes
    // (`MemoryLimitedBufferBuilder`), not an item count.
    let sorter: ExternalSorter<(u64, String), std::io::Error, MemoryLimitedBufferBuilder> =
        ExternalSorterBuilder::new()
            .with_tmp_dir(workdir)
            .with_buffer(MemoryLimitedBufferBuilder::new(
                EXTERNAL_SORT_CHUNK_BYTES as u64,
            ))
            .build()?;
    let sorted = sorter.sort_by(
        strings.iter().map(|(text, count)| {
            read_progress.inc(1);
            std::io::Result::Ok((count, String::from(text)))
        }),
        |a, b| b.0.cmp(&a.0),
    )?;
    let write_progress = make_progress_bar(
        progress,
        "– write          ",
        strings.len() as u64,
        "strings",
    );

    let mut iter_result: Result<()> = Ok(());
    let pool = StringPool::create(
        sorted.map_while(|item| {
            if let std::result::Result::Ok((_count, text)) = item {
                write_progress.inc(1);
                Some(text)
            } else {
                iter_result = Err(anyhow::Error::new(item.unwrap_err()));
                None
            }
        }),
        workdir,
        &string_pool_path,
    )?;
    iter_result?;
    read_progress.finish();
    Ok(pool)
}

const WKB_WRITE_OPTIONS: wkb::writer::WriteOptions = wkb::writer::WriteOptions {
    endianness: wkb::Endianness::LittleEndian,
};

fn assemble_nodes(
    osm: &mut BlobReader<File>,
    prunings: &Prunings,
    strings: &StringPool,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<RecordReader> {
    let out_path = workdir.join("osm-assemble.nodes");
    if out_path.exists() {
        let input_modified = osm
            .modified()?
            .max(prunings.keep_nodes.modified()?)
            .max(strings.modified()?);
        let output_modified = std::fs::metadata(&out_path)?.modified()?;
        if output_modified >= input_modified {
            return RecordReader::open(&out_path);
        }
    }

    let progress_bar = make_progress_bar(
        progress,
        "osm.assemble.nodes          ",
        osm.count_node_blobs() as u64,
        "blobs → features",
    );
    thread::scope(|s| {
        let progress_bar = &progress_bar;
        let num_workers = usize::from(thread::available_parallelism()?);
        let (blob_tx, blob_rx) = sync_channel::<Blob>(num_workers);
        let (feature_tx, feature_rx) = sync_channel::<Vec<u8>>(1024);
        let producer = s.spawn(|| osm.send_node_blobs(blob_tx));

        let keep_nodes = &prunings.keep_nodes;
        let consumer = s.spawn(move || {
            blob_rx.into_iter().par_bridge().try_for_each(|blob| {
                let data = blob.into_data(); // decompress
                let block = PrimitiveBlock::parse(&data);
                for primitive in block.primitives() {
                    if let Primitive::Node(node) = primitive
                        && keep_nodes.contains(node.id)
                    {
                        let feature_id = encode_feature_id(RelationMemberType::Node, node.id);
                        let mut fti = assemble_feature(feature_id, &node.info);
                        let point = geo::Point::new(node.lon, node.lat); // x = longitude, y = latitude
                        if let Some(feature) = &mut fti.feature {
                            write_point(&mut feature.geometry_wkb, &point, &WKB_WRITE_OPTIONS)?;
                        }
                        assemble_geometry(&Geometry::Point(point), &mut fti);
                        if assemble_tags(node.tags.iter().cloned(), strings, &mut fti) {
                            feature_tx.send(fti.encode_to_vec())?;
                        }
                    }
                }
                progress_bar.inc(1);
                Ok(())
            })
        });

        let writer = s.spawn(|| {
            let mut out = RecordWriter::create(&out_path)?;
            for f in feature_rx {
                out.write(&f)?;
            }
            out.close()?;
            Ok(())
        });

        writer.join().expect("panic in writer")?;
        consumer.join().expect("panic in consumer")?;
        producer.join().expect("panic in producer")?;
        Ok(())
    })?;
    progress_bar.finish();
    RecordReader::open(&out_path)
}

/// The result of [assemble_ways].
struct AssembledWays<'a> {
    ways: RecordReader,
    ways_in_relations: GeometryTable<'a>,

    /// Encoded feature IDs of kept nodes that are used by any way,
    /// including ways that got pruned away.
    way_nodes: U64Set,
}

fn assemble_ways<'a>(
    osm: &mut BlobReader<File>,
    prunings: &Prunings,
    strings: &StringPool,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<AssembledWays<'a>> {
    let out_path = workdir.join("osm-assemble.ways");
    let ways_in_relations_path = workdir.join("osm-assemble.ways.geometry");
    let way_nodes_path = workdir.join("osm-assemble.way-nodes");
    if out_path.exists() && ways_in_relations_path.exists() && way_nodes_path.exists() {
        let input_modified = osm
            .modified()?
            .max(prunings.keep_nodes.modified()?)
            .max(prunings.keep_ways.modified()?)
            .max(prunings.relation_members.modified()?)
            .max(prunings.coords.modified()?)
            .max(strings.modified()?);
        let output_paths: [&Path; 3] = [&out_path, &ways_in_relations_path, &way_nodes_path];
        if earliest_modified(&output_paths)? >= input_modified {
            return Ok(AssembledWays {
                ways: RecordReader::open(&out_path)?,
                ways_in_relations: GeometryTable::open(&ways_in_relations_path)?,
                way_nodes: U64Set::open(&way_nodes_path)?,
            });
        }
    }

    let progress_bar = make_progress_bar(
        progress,
        "osm.assemble.ways           ",
        osm.count_way_blobs() as u64,
        "blobs → features, geometries",
    );
    let feature_count = AtomicU64::new(0);
    // Every node reference of every way in the planet, about 11 billion,
    // gets looked up in this set, so it needs the faster lookup.
    let keep_nodes = prunings.keep_nodes.fast_lookup();
    let mut way_nodes: Option<U64Set> = None;
    thread::scope(|s| {
        let progress_bar = &progress_bar;
        let keep_nodes = &keep_nodes;
        let num_workers = usize::from(thread::available_parallelism()?);
        let (blob_tx, blob_rx) = sync_channel::<Blob>(num_workers);
        let (feature_tx, feature_rx) = sync_channel::<Vec<u8>>(1024);
        let (geometry_tx, geometry_rx) = sync_channel::<(u64, Geometry)>(1024);
        let (way_node_tx, way_node_rx) = sync_channel::<u64>(64 * 1024);
        let producer = s.spawn(|| osm.send_way_blobs(blob_tx));
        let consumer = s.spawn(move || {
            blob_rx.into_iter().par_bridge().try_for_each(|blob| {
                let data = blob.into_data(); // decompress
                let block = PrimitiveBlock::parse(&data);
                for primitive in block.primitives() {
                    if let Primitive::Way(way) = primitive {
                        // A kept node used by this way can't simply be
                        // deleted, even if the way itself gets pruned.
                        for node_id in way.refs() {
                            if node_id > 0 && keep_nodes.contains(node_id as u64) {
                                way_node_tx.send(encode_feature_id(
                                    RelationMemberType::Node,
                                    node_id as u64,
                                ))?;
                            }
                        }

                        let feature_id = encode_feature_id(RelationMemberType::Way, way.id);
                        let is_interesting = prunings.keep_ways.contains(way.id);
                        let is_relation_member = prunings.relation_members.contains(feature_id);
                        if !is_interesting && !is_relation_member {
                            continue;
                        }

                        let mut fti = assemble_feature(feature_id, &way.info);
                        let Some(feature) = &mut fti.feature else {
                            panic!("missing fti.feature");
                        };

                        // Handle way members, look up their coordinates.
                        let way_members_count = way.refs().count();
                        let way_members = &mut feature.way_members;
                        way_members.reserve(way_members_count);
                        let mut coords = Vec::<geo::Coord>::with_capacity(way_members_count);
                        for node_id in way.refs() {
                            if node_id > 0 {
                                let node_id: u64 = node_id as u64;
                                way_members.push(node_id);
                                if let Some(c) = prunings.coords.get(node_id) {
                                    coords.push(c);
                                }
                            }
                        }
                        let way_members_count = way_members.len();

                        // Construct the geometry, conforming to the OGC Simple Features model.
                        // We try to repair degenerate cases, so the resulting shape can be
                        // a Point, LineString, Polygon, MultiLineString, or MultiPolygon.
                        let is_closed = way_members_count >= 2
                            && way_members[0] == way_members[way_members_count - 1];
                        // `is_area()`'s tag heuristic can misfire on a closed way that's
                        // really a degenerate line -- e.g. a linear feature (like
                        // man_made=tunnel) whose start node got reused as its end node,
                        // "closing" a path with only one interior node and thus no
                        // possible area. Route those straight to `build_line` instead of
                        // calling `build_ring` just to watch it correctly reject an
                        // unbuildable ring (and drop the feature).
                        // See https://github.com/brawer/osmdiffs/issues/627.
                        let geometry = if is_area(is_closed, way.tags())
                            && ring_is_geometrically_possible(way_members_count)
                        {
                            build_ring(coords)
                        } else {
                            build_line(coords)
                        };
                        let Some(geometry) = geometry else {
                            log::warn!("could not build geometry for way/{}", way.id);
                            continue;
                        };

                        // Build a WKB (Well-Known Binary) representatino for the way’s
                        // geometry. If the way geometry is needed for a relation, send
                        // it to wkb_writer to build a lookup table from way_id -> WKB.
                        write_geometry(&mut feature.geometry_wkb, &geometry, &WKB_WRITE_OPTIONS)?;
                        if is_relation_member {
                            geometry_tx.send((way.id, geometry.clone()))?;
                        }

                        if is_interesting && assemble_tags(way.tags(), strings, &mut fti) {
                            assemble_geometry(&geometry, &mut fti);
                            feature_tx.send(fti.encode_to_vec())?;
                        }
                    }
                }
                progress_bar.inc(1);
                Ok(())
            })
        });

        let feature_writer = s.spawn(|| {
            let mut out = RecordWriter::create(&out_path)?;
            for f in feature_rx {
                feature_count.fetch_add(1, Ordering::SeqCst);
                out.write(&f)?;
            }
            out.close()?;
            Ok(())
        });

        // geometry_writer and way_nodes_writer each run their own external
        // sort concurrently in this scope (feature_writer above is a plain
        // RecordWriter) -- split the chunk-size budget between the two so
        // their combined peak memory stays within one
        // EXTERNAL_SORT_CHUNK_BYTES, not double it.
        const CONCURRENT_SORTS: usize = 2;
        let geometry_writer = s.spawn(|| {
            GeometryTable::create(
                geometry_rx.into_iter(),
                workdir,
                &ways_in_relations_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )
        });
        let way_nodes_writer = s.spawn(|| {
            way_nodes = Some(U64Set::create(
                way_node_rx.into_iter(),
                workdir,
                &way_nodes_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )?);
            Ok(())
        });

        feature_writer.join().expect("panic in feature_writer")?;
        geometry_writer.join().expect("panic in geometry_writer")?;
        way_nodes_writer
            .join()
            .expect("panic in way_nodes_writer")?;
        consumer.join().expect("panic in consumer")?;
        producer.join().expect("panic in producer")?;
        Ok(())
    })?;

    let result = AssembledWays {
        ways: RecordReader::open(&out_path)?,
        ways_in_relations: GeometryTable::open(&ways_in_relations_path)?,
        way_nodes: way_nodes.expect("way_nodes"),
    };
    progress_bar.finish_with_message(format!(
        "{} features, {} geometries, {} nodes in ways",
        feature_count.load(Ordering::SeqCst),
        result.ways_in_relations.len(),
        result.way_nodes.len(),
    ));
    Ok(result)
}

/// The result of [assemble_leaf_relations].
struct AssembledLeafRelations<'a> {
    /// FeatureToIndex protos for leaf relations, ready to index.
    leaf_relations: RecordReader,

    /// Geometry of leaf relations that are members in super relations,
    /// keyed by osm_id of the relation.
    leaf_relations_geometry: GeometryTable<'a>,

    /// FeatureToIndex protos for super relations, *not* yet ready
    /// to index because at this stage of the pipeline they do not
    /// have geometry (or anything derived from geometry, such as
    /// s2 cell coverage). Keyed by osm_id of the relation.
    super_relations: BlobTable<'a>,

    /// Encoded feature IDs of kept nodes, ways and relations that are
    /// members of any relation, including relations that got pruned away.
    members: U64Set,
}

/// Whether a closed way with `way_members_count` raw node refs (counting
/// the repeated closing one) could possibly enclose any area at all.
///
/// A ring needs at least 3 distinct vertices to be non-degenerate, which
/// takes at least 4 raw refs once closed (e.g. `A, B, C, A`). Below that
/// -- e.g. `A, B, A`, a path that goes out and immediately doubles back
/// on itself -- `build_ring` is guaranteed to return `None`, no matter
/// what `is_area()`'s tag heuristic says. See
/// <https://github.com/brawer/osmdiffs/issues/627>.
fn ring_is_geometrically_possible(way_members_count: usize) -> bool {
    way_members_count >= 4
}

fn assemble_leaf_relations<'a>(
    osm: &mut BlobReader<File>,
    prunings: &Prunings,
    strings: &StringPool,
    ways: &AssembledWays,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<AssembledLeafRelations<'a>> {
    let leaf_relations_path = workdir.join("osm-assemble.leaf-relations");
    let leaf_relations_geometry_path = workdir.join("osm-assemble.leaf-relations.geometry");
    let super_relations_path = workdir.join("osm-assemble.leaf-relations.super-relations");
    let members_path = workdir.join("osm-assemble.relation-members");
    if leaf_relations_path.exists()
        && leaf_relations_geometry_path.exists()
        && super_relations_path.exists()
        && members_path.exists()
    {
        let input_modified = osm
            .modified()?
            .max(prunings.keep_nodes.modified()?)
            .max(prunings.keep_ways.modified()?)
            .max(prunings.keep_relations.modified()?)
            .max(prunings.relation_members.modified()?)
            .max(prunings.coords.modified()?)
            .max(strings.modified()?)
            .max(ways.ways_in_relations.modified()?);
        let output_paths: [&Path; 4] = [
            &leaf_relations_path,
            &leaf_relations_geometry_path,
            &super_relations_path,
            &members_path,
        ];
        if earliest_modified(&output_paths)? >= input_modified {
            return Ok(AssembledLeafRelations {
                leaf_relations: RecordReader::open(&leaf_relations_path)?,
                leaf_relations_geometry: GeometryTable::open(&leaf_relations_geometry_path)?,
                super_relations: BlobTable::open(&super_relations_path)?,
                members: U64Set::open(&members_path)?,
            });
        }
    }

    let coords = &prunings.coords;
    let leaf_relations_count = AtomicU64::new(0);
    let progress_bar = make_progress_bar(
        progress,
        "osm.assemble.leaf-relations ",
        osm.count_relation_blobs() as u64,
        "blobs → features, geometries, super-rels",
    );

    let mut leaf_geometry: Option<GeometryTable> = None;
    let mut super_relations: Option<BlobTable> = None;
    let mut members: Option<U64Set> = None;
    let keep_nodes = prunings.keep_nodes.fast_lookup();
    thread::scope(|s| {
        let progress_bar = &progress_bar;
        let keep_nodes = &keep_nodes;
        let num_workers = usize::from(thread::available_parallelism()?);
        let (blob_tx, blob_rx) = sync_channel::<Blob>(num_workers);
        let (feature_tx, feature_rx) = sync_channel::<Vec<u8>>(1024);
        let (geometry_tx, geometry_rx) = sync_channel::<(u64, Geometry)>(512);
        let (super_rel_tx, super_rel_rx) = sync_channel::<(u64, Vec<u8>)>(512);
        let (member_tx, member_rx) = sync_channel::<u64>(64 * 1024);
        let producer = s.spawn(|| osm.send_relation_blobs(blob_tx));

        let consumer = s.spawn(move || {
            blob_rx.into_iter().par_bridge().try_for_each(|blob| {
                let data = blob.into_data(); // decompress
                let block = PrimitiveBlock::parse(&data);
                for primitive in block.primitives() {
                    if let Primitive::Relation(relation) = primitive {
                        // A kept feature in this relation can't simply be
                        // deleted, even if the relation itself gets pruned.
                        for (_role, member_id, member_type) in relation.members() {
                            if let Some(id) =
                                kept_feature_id(prunings, keep_nodes, member_type, member_id)
                            {
                                member_tx.send(id)?;
                            }
                        }

                        let feature_id =
                            encode_feature_id(RelationMemberType::Relation, relation.id);
                        let is_interesting = prunings.keep_relations.contains(relation.id);
                        let is_relation_member = prunings.relation_members.contains(feature_id);
                        if !is_interesting && !is_relation_member {
                            continue;
                        }

                        let mut fti = assemble_feature(feature_id, &relation.info);
                        let got_tags = assemble_tags(relation.tags(), strings, &mut fti);
                        assemble_relation_members(&relation, strings, &mut fti);

                        if is_super_relation(&relation) {
                            super_rel_tx.send((relation.id, fti.encode_to_vec()))?;
                            continue;
                        }

                        let members: Vec<(RelationMemberType, u64, &str)> = relation
                            .members()
                            .map(|(role, member_id, member_type)| (member_type, member_id, role))
                            .collect();
                        let relation_type = relation_type_tag(relation.tags());
                        let Some(geometry) = assemble_relation_geometry(
                            relation_type,
                            &members,
                            coords,
                            &ways.ways_in_relations,
                            /* leaf_relations */ None,
                            /* super_relations */ None,
                        )?
                        else {
                            log::warn!("could not build geometry for relation/{}", relation.id);
                            continue;
                        };

                        if let Some(feature) = &mut fti.feature {
                            write_geometry(
                                &mut feature.geometry_wkb,
                                &geometry,
                                &WKB_WRITE_OPTIONS,
                            )?;
                            if is_relation_member {
                                geometry_tx.send((relation.id, geometry.clone()))?;
                            }
                        }

                        if is_interesting && got_tags {
                            assemble_geometry(&geometry, &mut fti);
                            feature_tx.send(fti.encode_to_vec())?;
                        }
                    }
                }
                progress_bar.inc(1);
                Ok(())
            })
        });

        let leaf_rel_writer = s.spawn(|| {
            let mut out = RecordWriter::create(&leaf_relations_path)?;
            for f in feature_rx {
                leaf_relations_count.fetch_add(1, Ordering::SeqCst);
                out.write(&f)?;
            }
            out.close()?;
            Ok(())
        });

        // super_rel_writer, leaf_geometry_writer and members_writer each
        // run their own external sort concurrently in this scope
        // (leaf_rel_writer above is a plain RecordWriter, not a sort) --
        // split the chunk-size budget three ways so their combined peak
        // memory stays within one EXTERNAL_SORT_CHUNK_BYTES, not triple it.
        const CONCURRENT_SORTS: usize = 3;
        let super_rel_writer = s.spawn(|| {
            super_relations = Some(BlobTable::create(
                super_rel_rx.into_iter(),
                workdir,
                &super_relations_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )?);
            Ok(())
        });

        let leaf_geometry_writer = s.spawn(|| {
            leaf_geometry = Some(GeometryTable::create(
                geometry_rx.into_iter(),
                workdir,
                &leaf_relations_geometry_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )?);
            Ok(())
        });

        let members_writer = s.spawn(|| {
            members = Some(U64Set::create(
                member_rx.into_iter(),
                workdir,
                &members_path,
                EXTERNAL_SORT_CHUNK_BYTES / CONCURRENT_SORTS,
            )?);
            Ok(())
        });

        leaf_rel_writer.join().expect("panic in leaf_rel_writer")?;
        members_writer.join().expect("panic in members_writer")?;
        super_rel_writer
            .join()
            .expect("panic in super_rel_writer")?;
        leaf_geometry_writer
            .join()
            .expect("panic in leaf_geometry_writer")?;
        consumer.join().expect("panic in consumer")?;
        producer.join().expect("panic in producer")?;
        Ok(())
    })?;

    let leaf_relations = RecordReader::open(&leaf_relations_path)?;
    let leaf_relations_geometry = leaf_geometry.expect("leaf_relations_geometry");
    let super_relations = super_relations.expect("super_relations");
    let members = members.expect("members");

    progress_bar.finish_with_message(format!(
        "{} leaf-rels, {} leaf-rel geometries, {} super-rels, {} relation members",
        leaf_relations_count.load(Ordering::SeqCst),
        leaf_relations_geometry.len(),
        super_relations.len(),
        members.len(),
    ));

    Ok(AssembledLeafRelations {
        leaf_relations,
        leaf_relations_geometry,
        super_relations,
        members,
    })
}

/// The encoded feature ID of `(member_type, id)` if pruning kept that
/// feature, so that it may end up in the index; `None` otherwise. Kept is
/// a superset of indexed (a kept feature can still be dropped, e.g. for
/// lack of geometry), which is fine for the membership sets: they only
/// get asked about indexed features.
fn kept_feature_id(
    prunings: &Prunings,
    keep_nodes: &FastU64Lookup<'_>,
    member_type: RelationMemberType,
    id: u64,
) -> Option<u64> {
    let kept = match member_type {
        RelationMemberType::Node => keep_nodes.contains(id),
        RelationMemberType::Way => prunings.keep_ways.contains(id),
        RelationMemberType::Relation => prunings.keep_relations.contains(id),
    };
    let feature_id = encode_feature_id(member_type, id);
    (kept || prunings.relation_members.contains(feature_id)).then_some(feature_id)
}

fn assemble_super_relations(
    prunings: &Prunings,
    strings: &StringPool,
    ways: &AssembledWays,
    leaf_relations: &AssembledLeafRelations,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<RecordReader> {
    let super_relations_path = workdir.join("osm-assemble.super-relations");
    if super_relations_path.exists() {
        let input_modified = prunings
            .relation_graph
            .modified()?
            .max(prunings.coords.modified()?)
            .max(strings.modified()?)
            .max(ways.ways_in_relations.modified()?)
            .max(leaf_relations.leaf_relations_geometry.modified()?)
            .max(leaf_relations.super_relations.modified()?);
        let output_modified = std::fs::metadata(&super_relations_path)?.modified()?;
        if output_modified >= input_modified {
            return RecordReader::open(&super_relations_path);
        }
    }

    let coords = &prunings.coords;
    let ways_geometry = &ways.ways_in_relations;
    let leaf_relations_geometry = &leaf_relations.leaf_relations_geometry;
    let relation_graph = &prunings.relation_graph;

    // We already extracted super-relations in [assemble_leaf_relations],
    // but at this stage we don’t have any geometry yet.
    let super_relations_without_geometry = &leaf_relations.super_relations;

    let progress_bar = make_progress_bar(
        progress,
        "osm.assemble.super-relations",
        relation_graph.node_count() as u64,
        "relations → relations",
    );
    let geometry_store_path = workdir.join("osm-assemble.super-relations.geometry");
    let mut geometry_store = GeometryStore::create(&geometry_store_path)?;

    thread::scope(|s| {
        let progress_bar = &progress_bar;
        let (feature_tx, feature_rx) = sync_channel::<Vec<u8>>(128);

        let producer = s.spawn(move || {
            // We traverse the relation graph in breath-first order, children to parents.
            // Therefore, by the time we visit a parent, we've alread seen all its children,
            // and could insert the children's geometry into geometry_store.
            for rel_id in relation_graph.nodes() {
                progress_bar.inc(1);
                let Some(blob) = super_relations_without_geometry.lookup(rel_id) else {
                    // For the vast majority of relations in OpenStreetMap, which are
                    // *not* super-relations, `super_relations_without_geometry.lookup()`
                    // returns None, and we continue with the next node in the relation
                    // graph.
                    continue;
                };

                let mut fti = FeatureToIndex::decode(blob)?;
                let rel_geometry = {
                    let feature = fti.feature.as_ref().expect("feature");
                    let relation_type = relation_type_from_feature_tags(&feature.tags, strings);
                    let rel_members: Vec<(RelationMemberType, u64, &str)> = feature
                        .relation_members
                        .iter()
                        .map(|m| {
                            let (member_type, id) = decode_feature_id(m.id).unwrap_or_else(|| {
                                panic!("unexpected osm_type for feature_id={}", m.id)
                            });
                            (member_type, id, strings.get(m.role as usize))
                        })
                        .collect();
                    assemble_relation_geometry(
                        relation_type,
                        &rel_members,
                        coords,
                        ways_geometry,
                        Some(leaf_relations_geometry),
                        Some(&geometry_store),
                    )?
                };

                let Some(rel_geometry) = rel_geometry else {
                    log::warn!("could not build geometry for relation/{}", rel_id);
                    continue;
                };

                // Store this relation’s geometry, so we can access it when traversing
                // the parents.
                geometry_store.insert(rel_id, &rel_geometry)?;

                // Modify fti: store rel_geometry, s2 cells, and the centroid sort key.
                let feature = fti.feature.as_mut().expect("feature");
                write_geometry(&mut feature.geometry_wkb, &rel_geometry, &WKB_WRITE_OPTIONS)?;
                assemble_geometry(&rel_geometry, &mut fti);
                feature_tx.send(fti.encode_to_vec())?;
            }
            drop(feature_tx);
            Ok(())
        });

        let writer = s.spawn(|| {
            let mut out = RecordWriter::create(&super_relations_path)?;
            for f in feature_rx {
                out.write(&f)?;
            }
            out.close()?;
            Ok(())
        });

        writer.join().expect("panic in writer")?;
        producer.join().expect("panic in producer")?;
        Ok(())
    })?;

    let result = RecordReader::open(&super_relations_path)?;
    progress_bar.finish_with_message(format!("relations → {} relations", result.len()));
    Ok(result)
}

fn assemble_feature(id: u64, info: &Option<osm_pbf_iter::info::Info<'_>>) -> FeatureToIndex {
    let mut fti = FeatureToIndex::default();
    let feature = fti.feature.get_or_insert_with(Feature::default);
    feature.id = id;
    if let Some(info) = info {
        if let Some(version) = info.version {
            feature.version = version;
        }
        if let Some(timestamp) = info.timestamp {
            feature.timestamp = timestamp;
        }
    }
    fti
}

// TODO: Replace this by proper s2 cell coverage once polygons and polylines
// are supported in the Rust port of the S2 geometry library. However, note
// that AllThePlaces only cares about small features, so our current approach
// to approximate LineStrings and Polygons as Points is actually not as bad
// as it may seem; when looking for OpenStreetMap features near an AllThePlaces
// feature, we construct an S2 cap (search circle) for several hundred meters
// to a few kilometers depending on the tags in ATP.
//
// Also sets `fti.centroid_s2_cell_id`, the spatial sort key, from the same
// centroid computation used below for geometry kinds that don't already
// compute one of their own (Point, MultiPoint, LineString, ...) -- so
// callers get both in one pass over the geometry.
fn assemble_geometry(g: &Geometry, fti: &mut FeatureToIndex) {
    let centroid = g.centroid();
    fti.centroid_s2_cell_id = centroid.map_or(0, |c| s2_cell_id_for_point(&c).0);

    let s2_cell_ids = &mut fti.coverage_s2_cell_id;
    s2_cell_ids.clear();
    match g {
        Geometry::Point(p) => {
            s2_cell_ids.reserve(1);
            s2_cell_ids.push(s2_cell_id_for_point(p).0)
        }

        Geometry::MultiPoint(multipoint) => {
            s2_cell_ids.reserve(multipoint.len());
            for p in multipoint.iter() {
                s2_cell_ids.push(s2_cell_id_for_point(p).0);
            }
        }

        Geometry::LineString(line) => {
            s2_cell_ids.reserve(1);
            if let Some(p) = Haversine.point_at_ratio_from_start(line, 0.5) {
                s2_cell_ids.push(s2_cell_id_for_point(&p).0);
            }
        }

        Geometry::MultiLineString(mls) => {
            let mut cell_ids = Vec::<CellID>::with_capacity(mls.0.len());
            for line in mls.iter() {
                if let Some(p) = Haversine.point_at_ratio_from_start(line, 0.5) {
                    cell_ids.push(s2_cell_id_for_point(&p));
                }
            }
            let mut cu = CellUnion(cell_ids);
            cu.normalize();
            s2_cell_ids.reserve(cu.0.len());
            for cell_id in cu.0 {
                s2_cell_ids.push(cell_id.0);
            }
        }

        Geometry::MultiPolygon(mp) => {
            let mut cell_ids = Vec::<CellID>::with_capacity(mp.0.len());
            for poly in mp.iter() {
                if let Some(p) = poly.centroid() {
                    cell_ids.push(s2_cell_id_for_point(&p));
                }
            }
            let mut cu = CellUnion(cell_ids);
            cu.normalize();
            s2_cell_ids.reserve(cu.0.len());
            for cell_id in cu.0 {
                s2_cell_ids.push(cell_id.0);
            }
        }

        _ => {
            if let Some(centroid) = centroid {
                s2_cell_ids.reserve(1);
                s2_cell_ids.push(s2_cell_id_for_point(&centroid).0);
            };
        }
    };
}

/// Helper for [assemble_geometry].
fn s2_cell_id_for_point(p: &geo::Point) -> CellID {
    let s2_lat_lng = s2::latlng::LatLng::from_degrees(p.y(), p.x());
    s2::cellid::CellID::from(s2_lat_lng)
}

/// Helper for [assemble_tags]. Doesn't panic on a malformed `id` (unlike
/// [`decode_feature_id`]) -- this exists specifically to build a
/// message for a *different* panic, so it must never itself panic and
/// obscure that original message.
fn debug_id_str(id: u64) -> String {
    match decode_feature_id(id) {
        Some((member_type, osm_id)) => format!("{}/{}", osm_type_str(member_type), osm_id),
        None => format!("unknown-feature-type/{id}"),
    }
}

fn assemble_tags<'a, I>(tags: I, strings: &StringPool, fti: &mut FeatureToIndex) -> bool
where
    I: Iterator<Item = (&'a str, &'a str)> + Clone,
{
    let Some(feature) = &mut fti.feature else {
        panic!("missing fti.feature");
    };
    let mut mask = MatchMask::default();
    feature.tags.reserve(tags.clone().count() * 2);
    for (key, value) in tags {
        mask.add_tag(key, value);
        let key_id = strings.lookup(key).unwrap_or_else(|| {
            panic!(
                "tag \"{}\" of {} not in StringPool",
                key,
                debug_id_str(feature.id),
            )
        });
        feature.tags.push(key_id as u32);

        let value_id = strings.lookup(value).unwrap_or_else(|| {
            panic!(
                "value \"{}\" for tag \"{}\" of {} not in StringPool",
                value,
                key,
                debug_id_str(feature.id),
            )
        });

        feature.tags.push(value_id as u32);
    }

    fti.match_mask = mask.0 as u32;
    !mask.is_empty()
}

fn is_super_relation(rel: &osm_pbf_iter::Relation<'_>) -> bool {
    for (_role, _id, member_type) in rel.members() {
        if member_type == RelationMemberType::Relation {
            return true;
        }
    }
    false
}

fn assemble_relation_members(
    rel: &osm_pbf_iter::Relation<'_>,
    strings: &StringPool,
    fti: &mut FeatureToIndex,
) {
    let Some(feature) = &mut fti.feature else {
        panic!("missing fti.feature");
    };
    feature.relation_members.reserve(rel.members().count());
    for (role, id, member_type) in rel.members() {
        let role_id = strings.lookup(role).unwrap_or_else(|| {
            panic!(
                "OpenStreetMap relation/{} has a member \
                 whose role \"{}\" is not in StringPool",
                rel.id, role
            );
        });
        let member = RelationMember {
            role: role_id as u32,
            id: encode_feature_id(member_type, id),
        };
        feature.relation_members.push(member);
    }
}

/// The value of a relation's `type` tag, if any -- e.g. `Some("multipolygon")`
/// for `type=multipolygon` -- read straight from a PBF block's raw
/// `(key, value)` tag pairs (as `osm_pbf_iter::Relation::tags()` yields).
fn relation_type_tag<'a>(tags: impl Iterator<Item = (&'a str, &'a str)>) -> Option<&'a str> {
    tags.into_iter()
        .find(|&(key, _)| key == "type")
        .map(|(_, value)| value)
}

/// Same as [`relation_type_tag`], but for a relation whose tags have
/// already been resolved into `Feature.tags`' flat `[key_id, value_id,
/// ...]` string-pool-id pairs (as they are for a super-relation, which by
/// the time [`assemble_super_relations`] runs has already gone through
/// [`assemble_tags`] once, in [`assemble_leaf_relations`]).
fn relation_type_from_feature_tags<'a>(tags: &[u32], strings: &'a StringPool) -> Option<&'a str> {
    tags.as_chunks::<2>()
        .0
        .iter()
        .find(|[k, _]| strings.get(*k as usize) == "type")
        .map(|[_, v]| strings.get(*v as usize))
}

/// OSM documents `type=multipolygon` and `type=boundary` relations as
/// using containment (nesting) to decide shell vs. hole, irrespective of
/// declared member roles -- see [`PolygonFill::Containment`]. Every other
/// relation type's polygon-typed members should instead just be unioned
/// (see [`PolygonFill::Union`]): e.g. a `type=building` relation's
/// `outline` member is the exact union of its `part` members, and
/// containment fill would wrongly punch the parts out as holes. Applies
/// equally to untagged relations, since containment fill isn't correct
/// for a relation whose members weren't authored with that convention in
/// mind.
///
/// See the OSM wiki: <https://wiki.openstreetmap.org/wiki/Relation:multipolygon>
/// ("outer" role: "the ways ... making up the required outer ring(s)
/// delimiting the area"; "inner" role: "the ways ... making up the
/// optional inner ring(s) delimiting the excluded holes that must be
/// fully inside the area delimited by outer ring(s)") and
/// <https://wiki.openstreetmap.org/wiki/Relation:boundary> ("They are
/// defined in a similar manner as multipolygons: they must contain at
/// least one outer way, and additional ways can be used to define
/// enclaves or exclaves"). See also
/// <https://github.com/brawer/osmdiffs/issues/533> and
/// <https://github.com/brawer/osmdiffs/issues/534> for the bug this
/// function fixes.
fn polygon_fill_for_relation_type(relation_type: Option<&str>) -> PolygonFill {
    match relation_type {
        Some("multipolygon") | Some("boundary") => PolygonFill::Containment,
        _ => PolygonFill::Union,
    }
}

/// The geometry of a relation whose members are `(type, id, role)`.
///
/// For `type=multipolygon` and `type=boundary` relations, whose fill
/// comes from nesting ([PolygonFill::Containment]), only the members
/// that [admin::is_ring_member] accepts make up the area. A boundary's
/// `subarea` members, such as a canton's municipalities, would
/// otherwise become holes; its `admin_centre` and `label` members are
/// not part of the border either. Should none of those border members
/// give any geometry, as for a relation that only lists its subareas,
/// all members are used, as for every other relation type. See
/// <https://github.com/brawer/osmdiffs/issues/1214>.
fn assemble_relation_geometry<'a>(
    relation_type: Option<&str>,
    members: &[(RelationMemberType, u64, &str)],
    coords: &CoordTable,
    ways: &GeometryTable<'a>,
    leaf_relations_geometry: Option<&GeometryTable<'a>>,
    super_relations_geometry: Option<&GeometryStore>,
) -> Result<Option<Geometry>> {
    let lookup = |member_type: RelationMemberType, id: u64| {
        lookup_relation_member_geometry(
            member_type,
            id,
            coords,
            ways,
            leaf_relations_geometry,
            super_relations_geometry,
        )
    };
    let all = members.iter().map(|(t, id, _role)| (t.clone(), *id));
    let fill = polygon_fill_for_relation_type(relation_type);
    if !matches!(fill, PolygonFill::Containment) {
        return build_relation_geometry(fill, all, lookup);
    }

    let border = members
        .iter()
        .filter(|(_t, _id, role)| admin::is_ring_member(role))
        .map(|(t, id, _role)| (t.clone(), *id));
    if let Some(built) = build_relation_geometry(PolygonFill::Containment, border.clone(), lookup)?
    {
        if !admin::has_lines(&built) {
            return Ok(Some(built));
        }
        // Some lines could not be closed into rings. Perhaps OSM maps
        // the area along the ±180° meridians, as for Antarctica, which
        // GeometryBuilder tears apart by unwrapping; see [planar_rings].
        let mut parts = Vec::new();
        for (member_type, id) in border {
            if let Some(g) = lookup(member_type, id)? {
                parts.push(g);
            }
        }
        return Ok(Some(planar_rings(&parts).unwrap_or(built)));
    }
    build_relation_geometry(PolygonFill::Containment, all, lookup)
}

/// The geometries of `members`, combined by a [GeometryBuilder] with
/// `fill`.
fn build_relation_geometry(
    fill: PolygonFill,
    members: impl Iterator<Item = (RelationMemberType, u64)>,
    lookup: impl Fn(RelationMemberType, u64) -> Result<Option<Geometry>>,
) -> Result<Option<Geometry>> {
    let mut geom_builder = GeometryBuilder::new(fill);
    for (member_type, id) in members {
        if let Some(g) = lookup(member_type, id)? {
            geom_builder.add(&g);
        }
    }
    Ok(geom_builder.finish())
}

/// The area of a multipolygon or boundary relation whose border
/// members have the geometries `parts`, stitched in plain longitude
/// and latitude by [admin::stitch_planar], for rings that OSM maps
/// along the ±180° meridians. Rings that are already closed, such as
/// islands, take part as they are; their nesting decides what is a
/// hole. None unless every part is a line or polygon, and every line
/// ends up in a closed ring.
fn planar_rings(parts: &[Geometry]) -> Option<Geometry> {
    fn rings_of(polygon: &geo::Polygon, lines: &mut Vec<Geometry>) {
        lines.push(Geometry::LineString(polygon.exterior().clone()));
        for interior in polygon.interiors() {
            lines.push(Geometry::LineString(interior.clone()));
        }
    }
    let mut lines: Vec<Geometry> = Vec::with_capacity(parts.len());
    for part in parts {
        match part {
            Geometry::LineString(_) | Geometry::MultiLineString(_) => lines.push(part.clone()),
            Geometry::Polygon(p) => rings_of(p, &mut lines),
            Geometry::MultiPolygon(mp) => mp.0.iter().for_each(|p| rings_of(p, &mut lines)),
            _ => return None,
        }
    }
    let mut polygons = admin::stitch_planar(&lines)?;
    Some(if polygons.0.len() == 1 {
        Geometry::Polygon(polygons.0.remove(0))
    } else {
        Geometry::MultiPolygon(polygons)
    })
}

fn lookup_relation_member_geometry<'a>(
    member_type: RelationMemberType,
    id: u64,
    coords: &CoordTable,
    ways: &GeometryTable<'a>,
    leaf_relations: Option<&GeometryTable<'a>>,
    super_relations: Option<&GeometryStore>,
) -> Result<Option<Geometry>> {
    match member_type {
        RelationMemberType::Node => {
            if let Some(c) = coords.get(id) {
                return Ok(Some(Geometry::Point(geo::Point::from(c))));
            }
        }

        RelationMemberType::Way => {
            if let Some(way_geometry) = ways.lookup(id) {
                return Ok(Some(way_geometry));
            }
        }

        RelationMemberType::Relation => {
            if let Some(leaf_relations) = leaf_relations
                && let Some(rel_geometry) = leaf_relations.lookup(id)
            {
                return Ok(Some(rel_geometry));
            }

            if let Some(super_relations) = super_relations
                && let Some(rel_geometry) = super_relations.lookup(id)?
            {
                return Ok(Some(rel_geometry));
            }
        }
    }

    Ok(None)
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
    /// whether `osm-assemble.nodes` exists, never whether any of its
    /// real inputs (the planet file, `prunings.keep_nodes`, `strings`)
    /// have changed since -- so a workdir reused against a newer planet
    /// file would silently keep serving output built from the old one.
    /// Simulated here by backdating a corrupted cached output below the
    /// (freshly touched) planet file's mtime: under the old check the
    /// corrupted file would just get reopened (and fail to parse), under
    /// the fix it gets detected as stale and rebuilt.
    #[test]
    fn assemble_nodes_rebuilds_when_the_planet_file_gets_newer() -> Result<()> {
        let workdir = TempDir::new()?;
        let pbf_path = workdir.path().join("planet.osm.pbf");
        std::fs::copy(test_data_path("zugerland.osm.pbf"), &pbf_path)?;

        let mut file = File::open(&pbf_path)?;
        let mut reader = BlobReader::open(&mut file)?;
        let progress = MultiProgress::new();
        let prunings = Prunings::create(&mut reader, &progress, workdir.path())?;
        let strings = assemble_strings(&prunings.strings, &progress, workdir.path())?;

        let nodes = assemble_nodes(&mut reader, &prunings, &strings, &progress, workdir.path())?;
        let real_count = nodes.len();

        let nodes_path = workdir.path().join("osm-assemble.nodes");
        std::fs::write(&nodes_path, b"not a valid RecordReader file")?;
        let past = SystemTime::now() - Duration::from_secs(3600);
        File::open(&nodes_path)?.set_modified(past)?;
        File::open(&pbf_path)?.set_modified(SystemTime::now())?;

        let nodes = assemble_nodes(&mut reader, &prunings, &strings, &progress, workdir.path())?;
        assert_eq!(nodes.len(), real_count);

        Ok(())
    }

    /// Reads every way (`ways = true`) or relation of `reader`, in a
    /// single thread, and calls `f` on each.
    fn for_each_primitive(
        reader: &mut BlobReader<File>,
        ways: bool,
        mut f: impl FnMut(&Primitive<'_>),
    ) -> Result<()> {
        let (tx, rx) = sync_channel::<Blob>(16);
        thread::scope(|s| {
            let producer = s.spawn(|| {
                if ways {
                    reader.send_way_blobs(tx)
                } else {
                    reader.send_relation_blobs(tx)
                }
            });
            for blob in rx {
                let data = blob.into_data();
                for primitive in PrimitiveBlock::parse(&data).primitives() {
                    f(&primitive);
                }
            }
            producer.join().expect("panic in producer")
        })
    }

    /// Checks the membership sets of [Assembly] against a brute-force
    /// computation over every way and relation in the test extract.
    #[test]
    fn assemble_finds_members_of_pruned_containers() -> Result<()> {
        let workdir = TempDir::new()?;
        let mut file = File::open(test_data_path("zugerland.osm.pbf"))?;
        let mut reader = BlobReader::open(&mut file)?;
        let progress = MultiProgress::new();
        let prunings = Prunings::create(&mut reader, &progress, workdir.path())?;
        let assembly = assemble(&mut reader, &prunings, &progress, workdir.path())?;

        let mut way_nodes = std::collections::BTreeSet::new();
        let mut nodes_of_pruned_ways = 0;
        for_each_primitive(&mut reader, true, |p| {
            if let Primitive::Way(way) = p {
                let way_pruned = !prunings.keep_ways.contains(way.id);
                for node_id in way.refs().filter(|&n| n > 0).map(|n| n as u64) {
                    if prunings.keep_nodes.contains(node_id) {
                        way_nodes.insert(encode_feature_id(RelationMemberType::Node, node_id));
                        if way_pruned {
                            nodes_of_pruned_ways += 1;
                        }
                    }
                }
            }
        })?;
        assert_eq!(
            assembly.way_nodes.iter().collect::<Vec<u64>>(),
            way_nodes.into_iter().collect::<Vec<u64>>()
        );
        assert!(nodes_of_pruned_ways > 0, "test data should exercise this");

        let mut members = std::collections::BTreeSet::new();
        for_each_primitive(&mut reader, false, |p| {
            if let Primitive::Relation(rel) = p {
                for (_role, id, member_type) in rel.members() {
                    let feature_id = encode_feature_id(member_type.clone(), id);
                    let kept = match member_type {
                        RelationMemberType::Node => prunings.keep_nodes.contains(id),
                        RelationMemberType::Way => prunings.keep_ways.contains(id),
                        RelationMemberType::Relation => prunings.keep_relations.contains(id),
                    };
                    if kept || prunings.relation_members.contains(feature_id) {
                        members.insert(feature_id);
                    }
                }
            }
        })?;
        assert_eq!(
            assembly.relation_members.iter().collect::<Vec<u64>>(),
            members.into_iter().collect::<Vec<u64>>()
        );
        for t in [RelationMemberType::Node, RelationMemberType::Way] {
            let found = assembly
                .relation_members
                .iter()
                .filter_map(decode_feature_id)
                .any(|(member_type, _)| member_type == t);
            assert!(found, "test data should have a {t:?} in a relation");
        }

        Ok(())
    }

    /// A made-up canton, like the one of `tests/test_data/admin-units.py`:
    /// a square of six border ways, 8.0..8.2 E and 47.0..47.1 N, that
    /// lists its two municipalities and a neighbourhood as `subarea`
    /// members, and its town hall as `admin_centre`. None of them may
    /// punch holes into the area, or end up as extra parts of it; see
    /// <https://github.com/brawer/osmdiffs/issues/1214>.
    #[test]
    fn relation_geometry_uses_border_members_only() -> Result<()> {
        use RelationMemberType::{Node, Relation, Way};
        use geo::{Area, Contains, LineString, Point, Polygon};
        let workdir = TempDir::new()?;
        let dir = workdir.path();
        let square = |x0: f64, y0: f64, x1: f64, y1: f64| {
            Geometry::Polygon(Polygon::new(
                LineString::from(vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)]),
                vec![],
            ))
        };
        let line = |c: &[(f64, f64)]| Geometry::LineString(LineString::from(c.to_vec()));
        let ways = vec![
            (101, line(&[(8.0, 47.0), (8.1, 47.0)])),
            (102, line(&[(8.1, 47.0), (8.2, 47.0)])),
            (103, line(&[(8.2, 47.0), (8.2, 47.1)])),
            (104, line(&[(8.2, 47.1), (8.1, 47.1)])),
            (105, line(&[(8.1, 47.1), (8.0, 47.1)])),
            (106, line(&[(8.0, 47.1), (8.0, 47.0)])),
        ];
        let ways = GeometryTable::create(ways.into_iter(), dir, &dir.join("ways"), 1 << 20)?;
        let subareas = vec![
            (301, square(8.0, 47.0, 8.1, 47.1)),
            (302, square(8.1, 47.0, 8.2, 47.1)),
            (303, square(8.02, 47.02, 8.04, 47.04)),
        ];
        let subareas =
            GeometryTable::create(subareas.into_iter(), dir, &dir.join("rels"), 1 << 20)?;
        let town_hall = geo::coord! { x: 8.05, y: 47.05 };
        let coords = CoordTable::create(
            std::iter::once((20, town_hall)),
            dir,
            &dir.join("coords"),
            1 << 20,
        )?;
        let build = |relation_type, members: &[(RelationMemberType, u64, &str)]| {
            assemble_relation_geometry(
                relation_type,
                members,
                &coords,
                &ways,
                Some(&subareas),
                None,
            )
        };

        let mut canton: Vec<(RelationMemberType, u64, &str)> =
            (101..=106).map(|id| (Way, id, "outer")).collect();
        canton.extend([
            (Relation, 301, "subarea"),
            (Relation, 302, "subarea"),
            (Relation, 303, "subarea"),
            (Node, 20, "admin_centre"),
        ]);
        let geometry = build(Some("boundary"), &canton)?.expect("geometry");
        let Geometry::Polygon(polygon) = &geometry else {
            panic!("expected a polygon, got {geometry:?}");
        };
        assert!(polygon.interiors().is_empty(), "{polygon:?}");
        assert!((polygon.unsigned_area() - 0.02).abs() < 1e-9);
        assert!(polygon.contains(&Point::new(8.03, 47.03)));

        // Before #1214, with every member, the neighbourhood would have
        // become a hole, had the canton listed it as its only subarea.
        let all = canton
            .iter()
            .filter(|(_t, id, _role)| *id != 301 && *id != 302)
            .map(|(t, id, _role)| (t.clone(), *id));
        let lookup =
            |t, id| lookup_relation_member_geometry(t, id, &coords, &ways, Some(&subareas), None);
        let unfiltered =
            build_relation_geometry(PolygonFill::Containment, all, lookup)?.expect("geometry");
        assert!(!unfiltered.contains(&Point::new(8.03, 47.03)));

        // A relation of only subareas still gets the geometry of all
        // its members.
        let only_subareas = [(Relation, 301, "subarea"), (Relation, 302, "subarea")];
        let geometry = build(Some("boundary"), &only_subareas)?.expect("geometry");
        assert!((geometry.unsigned_area() - 0.02).abs() < 1e-9);

        // Other relation types keep members of any role.
        let route = [(Way, 101, "forward"), (Way, 102, "backward")];
        let geometry = build(Some("route"), &route)?.expect("geometry");
        assert!(matches!(geometry, Geometry::LineString(ref l) if l.0.len() == 3));
        Ok(())
    }

    /// Antarctica as OSM maps it (relation 2186646), very coarsely: a
    /// ring along 60° S from 180° to −180°, down the −180° meridian,
    /// back along 85.05° S, and up the 180° meridian; with an island,
    /// already closed. [GeometryBuilder] can't close the ring, so
    /// [planar_rings] has to.
    #[test]
    fn planar_rings_closes_rings_along_the_antimeridian() {
        use geo::{Area, LineString, Polygon};
        let ways: &[&[(f64, f64)]] = &[
            &[(180.0, -60.0), (90.0, -60.0), (0.0, -60.0)],
            &[(0.0, -60.0), (-90.0, -60.0), (-180.0, -60.0)],
            &[(-180.0, -60.0), (-180.0, -85.05)],
            &[(-180.0, -85.05), (-90.0, -85.05), (0.0, -85.05)],
            &[(0.0, -85.05), (90.0, -85.05), (180.0, -85.05)],
            &[(180.0, -85.05), (180.0, -60.0)],
        ];
        let mut parts: Vec<Geometry> = ways
            .iter()
            .map(|w| Geometry::LineString(LineString::from(w.to_vec())))
            .collect();
        let island = Polygon::new(
            LineString::from(vec![
                (10.0, -55.0),
                (11.0, -55.0),
                (11.0, -54.0),
                (10.0, -55.0),
            ]),
            vec![],
        );
        parts.push(Geometry::Polygon(island));

        let mut builder = GeometryBuilder::new(PolygonFill::Containment);
        for part in &parts {
            builder.add(part);
        }
        let built = builder.finish().expect("geometry");
        assert!(admin::has_lines(&built), "test needs an unclosed ring");

        let Some(Geometry::MultiPolygon(stitched)) = planar_rings(&parts) else {
            panic!("expected a multipolygon");
        };
        assert_eq!(stitched.0.len(), 2);
        let area = stitched.unsigned_area();
        assert!((area - (360.0 * 25.05 + 0.5)).abs() < 1e-6, "{area}");

        // A ring that stays open, and a point, are not stitched.
        assert_eq!(planar_rings(&parts[1..]), None);
        let point = Geometry::Point(geo::Point::new(0.0, -70.0));
        assert_eq!(planar_rings(&[parts.clone(), vec![point]].concat()), None);
    }

    #[test]
    fn ring_is_geometrically_possible_requires_at_least_four_refs() {
        // 0/1: not even a valid way. 2: e.g. `A, A` -- a single distinct
        // point. 3: e.g. `A, B, A` -- way/1464457914's case, only 2
        // distinct points. None of these can enclose area.
        for n in 0..=3 {
            assert!(
                !ring_is_geometrically_possible(n),
                "{n} raw refs should not be considered a possible ring"
            );
        }
        // 4: e.g. `A, B, C, A` -- 3 distinct points, a triangle at minimum.
        for n in 4..=6 {
            assert!(
                ring_is_geometrically_possible(n),
                "{n} raw refs should be considered a possible ring"
            );
        }
    }
}
