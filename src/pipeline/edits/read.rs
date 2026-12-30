//! The two passes over `conflated.parquet`; see the module doc of
//! [super].

use super::create::{
    self, Candidate, CountryPositions, DeletionCandidates, HostFeature, MatchedSites, Positions,
};
use super::host_service::{self, has_service_edits};
use super::post_partner::{PostPartnerEditSuggester, has_partner_edits};
use super::spill::Spill;
use super::writer::{Edit, OsmSide, RelationMember};
use super::{Decision, Element, Source, Tags};
use crate::matchers::address::osm_postcode;
use crate::pipeline::spider_stats::RepeatedRefs;
use crate::tables::{RecordReader, RecordWriter};
use crate::utils::countries::Country;
use crate::utils::parquet::{
    get_address_line, get_binary, get_f32, get_f32_if_present, get_optional_f32,
    get_optional_string, get_string, get_string_if_present, get_struct, get_tags, get_u32, get_u64,
    with_address_line,
};
use anyhow::{Context, Result};
use arrow::array::{
    Array, ListArray, RecordBatch, StringArray, StructArray, TimestampMillisecondArray, UInt64Array,
};
use geo::Centroid;
use geo_traits::to_geo::ToGeoGeometry;
use indicatif::ProgressBar;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::fs::File;
use std::path::Path;

/// Whether the edit rules read tag `key`, of either side. The first
/// pass keeps only these, so that it needs little memory.
pub(super) fn is_rule_key(key: &str) -> bool {
    let base = key.strip_prefix("contact:").unwrap_or(key);
    let base = base.strip_suffix(":wikidata").unwrap_or(base);
    matches!(
        base,
        "phone"
            | "fax"
            | "email"
            | "website"
            | "mobile"
            | "url"
            | "brand"
            | "operator"
            | "network"
            | "amenity"
            | "shop"
            | "name"
            | "ref"
            | "addr:country"
    ) || key == "post_office"
        || key == "atm"
        || key == "atm:operator"
        || key == "atm:network"
        || key == "money_transfer"
        || super::host_service::BITCOIN_ATM_KEYS.contains(&key)
        || key.starts_with("post_office:")
        || key == "heritage:website"
        || key == "opening_hours"
        || key == "collection_times"
        || super::fuel::is_fuel_key(key)
        || super::fountain::is_fountain_key(key)
        || super::recycling::is_recycling_key(key)
        || super::rebrand::is_rebrand_key(key)
        || super::address::is_address_key(key)
        || super::pobox::is_pobox_key(key)
}

fn rule_tags(tags: &[(String, String)]) -> Tags {
    tags.iter()
        .filter(|(k, _)| is_rule_key(k))
        .cloned()
        .collect()
}

fn get_tag<'a>(tags: &'a [(String, String)], key: &str) -> Option<&'a str> {
    tags.iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
        .filter(|v| !v.trim().is_empty())
}

/// A page a person can check for an AllThePlaces feature: its `website`,
/// else its `contact:website`. Never `atp.fetched.source_uri`: in the
/// 2026-11-28 AllThePlaces run, 99.4% of the features without a website
/// shared their `@source_uri` with other features of the same spider, as
/// an API endpoint or a store list, and most of the rest were API calls
/// too (osmdiffs-app#90).
fn source_url(atp_tags: &[(String, String)]) -> Option<String> {
    get_tag(atp_tags, "website")
        .or_else(|| get_tag(atp_tags, "contact:website"))
        .map(str::to_string)
}

/// Whether `spider` gives the `ref` of `atp_tags` to other features
/// too, as [crate::pipeline::spider_stats] found.
fn ref_repeats(spider: &str, atp_tags: &[(String, String)], repeated_refs: &RepeatedRefs) -> bool {
    get_tag(atp_tags, "ref").is_some_and(|r| {
        repeated_refs
            .get(spider)
            .is_some_and(|refs| refs.contains(r))
    })
}

/// The centroid of a WKB geometry, as (longitude, latitude).
fn centroid(wkb: &[u8]) -> Option<(f64, f64)> {
    let geometry = wkb::reader::read_wkb(wkb).ok()?.to_geometry();
    geometry.centroid().map(|p| (p.x(), p.y()))
}

pub(super) fn s2_cell_id((lng, lat): (f64, f64)) -> u64 {
    s2::cellid::CellID::from(s2::latlng::LatLng::from_degrees(lat, lng)).0
}

fn batches(path: &Path) -> Result<impl Iterator<Item = Result<RecordBatch>>> {
    let file = File::open(path).with_context(|| format!("could not open {path:?}"))?;
    let reader = ParquetRecordBatchReaderBuilder::try_new(file)?.build()?;
    Ok(reader.map(|batch| Ok(batch?)))
}

/// One row as the first pass needs it.
enum FirstPassRow {
    /// A source for a modify of an OSM feature.
    Modify(Box<ModifyRow>),
    /// An ATP feature without an OSM feature of its own.
    Create(Box<Candidate>),
    /// A deletion candidate, and its `brand:wikidata` and position if
    /// it has both.
    Deletion((String, u64), Option<(String, (f64, f64))>),
}

/// A row that matched an OSM feature, as the first pass needs it.
struct ModifyRow {
    key: (String, u64),
    osm_tags: Tags,
    position: Option<(f64, f64)>,
    source: Source,
    /// For a `same` row, the country of the ATP feature; see
    /// [create::feature_country].
    country: Option<Country>,
}

/// Rows that matched an OSM feature, by the S2 cell of the feature's
/// position ([modify_cell]), OSM type, OSM ID and row in
/// `conflated.parquet`; the item is `(osm_tags, position, source)`.
pub(super) type ModifySpill = Spill<(u64, String, u64, u64), (Tags, Option<(f64, f64)>, Source)>;

/// The first part of the [ModifySpill] key: the S2 leaf cell of the
/// OSM feature's `position`, or `u64::MAX` without one. All rows of a
/// feature have its position, so they stay together; the features
/// come in spatial order, so the threads that decide them see the
/// phone numbers of one country after another, and the phone number
/// patterns of a few countries at a time fit the cache of
/// [crate::utils::phone]
/// ([brawer/osmdiffs#1334](https://github.com/brawer/osmdiffs/issues/1334)).
fn modify_cell(position: Option<(f64, f64)>) -> u64 {
    position.map_or(u64::MAX, s2_cell_id)
}

/// Create candidates, by latitude ([ordered]) and row.
pub(super) type CandidateSpill = Spill<(u64, u64), Candidate>;

/// The bits of `x`, in the order of the numbers; for sorting by a
/// coordinate.
fn ordered(x: f64) -> u64 {
    let bits = x.to_bits();
    if bits >> 63 == 1 {
        !bits
    } else {
        bits | (1 << 63)
    }
}

/// What the first pass finds: the rows that may become edits, on disk,
/// and the statistics over all rows that the rules need, in memory.
pub(super) struct FirstPass {
    /// The rows that matched OSM features.
    pub modifies: ModifySpill,
    /// The ATP features that may become creates.
    pub candidates: CandidateSpill,
    pub deletion_candidates: DeletionCandidates,
    /// The OSM features that are deletion candidates. A bank can be one
    /// and still have a `located_in` row of an ATM of its brand, which
    /// ATP lists after the branch has closed; it gets no edits.
    pub deleted: HashSet<(String, u64)>,
    pub positions: Positions,
    pub matched_sites: MatchedSites,
    /// The `same` rows by spider and country, for the position gate of
    /// the creates; see [create::SpiderGate::check].
    pub country_positions: CountryPositions,
    /// Candidates left out in the first pass, counted with the others;
    /// see [create::early_skip].
    pub early_skips: create::CreateStats,
    /// What became of the candidates left out in the first pass.
    pub outcomes: create::CreateOutcomes,
}

/// From `match.evidence.similar_osm`, the distance to the nearest OSM
/// feature like the ATP one by category, and the distance to the
/// nearest one by name.
fn similar_m(evidence: &StructArray, row: usize) -> Result<(Option<f32>, Option<f32>)> {
    let list = evidence
        .column_by_name("similar_osm")
        .context("missing match.evidence.similar_osm")?
        .as_any()
        .downcast_ref::<ListArray>()
        .context("match.evidence.similar_osm is not a list")?;
    if list.is_null(row) {
        return Ok((None, None));
    }
    let values = list.value(row);
    let entries = values
        .as_any()
        .downcast_ref::<StructArray>()
        .context("match.evidence.similar_osm items are not structs")?;
    let mut found = (None, None);
    for i in 0..entries.len() {
        let d = get_f32(entries, "distance_m", i)?;
        let slot = match get_string(entries, "by", i)?.as_str() {
            "category" => &mut found.0,
            "name" => &mut found.1,
            _ => continue,
        };
        if slot.is_none_or(|b: f32| d < b) {
            *slot = Some(d);
        }
    }
    Ok(found)
}

/// The deletion candidate in `row`.
fn deletion_row(
    batch: &RecordBatch,
    osm: &StructArray,
    row: usize,
) -> Result<Option<FirstPassRow>> {
    let key = (get_string(osm, "type", row)?, get_u64(osm, "id", row)?);
    let tags = get_tags(osm, "tags", row)?;
    let brand = match get_tag(&tags, "brand:wikidata") {
        Some(brand) => centroid(&get_binary(batch, "osm_geometry", row)?)
            .map(|position| (brand.to_string(), position)),
        None => None,
    };
    Ok(Some(FirstPassRow::Deletion(key, brand)))
}

fn first_pass_row(
    batch: &RecordBatch,
    row: usize,
    unhealthy: &BTreeSet<String>,
    repeated_refs: &RepeatedRefs,
) -> Result<Option<FirstPassRow>> {
    let atp = get_struct(batch, "atp")?;
    let osm = get_struct(batch, "osm")?;
    let matching = get_struct(batch, "match")?;
    let relation = get_string(matching, "relation", row)?;
    if atp.is_null(row) {
        if relation == "deletion_candidate" && osm.is_valid(row) {
            return deletion_row(batch, osm, row);
        }
        return Ok(None);
    }
    if relation != "same" && relation != "located_in" && relation != "missing_in_osm" {
        return Ok(None);
    }
    let fetched = get_struct(atp, "fetched")?;
    let spider = get_string(fetched, "spider", row)?;
    if unhealthy.contains(&spider) {
        return Ok(None);
    }
    let evidence = get_struct(matching, "evidence")?;
    let rule = get_optional_string(evidence, "rule", row)?;
    let atp_tags = get_tags(atp, "tags", row)?;
    // No charge point edits for now; see the plan's decisions.
    if rule.as_deref() == Some("charging_station")
        || get_tag(&atp_tags, "amenity") == Some("charging_station")
    {
        return Ok(None);
    }
    let osm_tags = if osm.is_valid(row) {
        Some(get_tags(osm, "tags", row)?)
    } else {
        None
    };
    let partner = has_partner_edits(&atp_tags, &relation);
    // An ATM or money transfer agent, in its host: service tags only.
    let service = has_service_edits(&atp_tags, &relation, osm_tags.as_deref());
    if relation == "missing_in_osm" || (relation == "located_in" && !partner && !service) {
        // A tenant inside its host becomes a create, never an edit of
        // the host.
        return create_row(batch, row, spider, relation, rule, atp_tags, repeated_refs);
    }
    let Some(osm_tags) = osm_tags else {
        return Ok(None);
    };
    let service_tags = if partner {
        Some(
            PostPartnerEditSuggester::new(&spider, &atp_tags)
                .suggest_edit(&osm_tags)
                .unwrap_or_default(),
        )
    } else if service {
        Some(host_service::service_tags(
            &spider,
            &atp_tags,
            rule.as_deref(),
            &osm_tags,
        ))
    } else {
        None
    };
    let source_url = source_url(&atp_tags);
    let ref_repeats = ref_repeats(&spider, &atp_tags, repeated_refs);
    let source = Source {
        fid: 0, // The row ordinal, set by first_pass.
        spider,
        fetched_millis: fetched_millis(fetched, row)?,
        atp_ref: get_tag(&atp_tags, "ref").map(str::to_string),
        ref_repeats,
        source_url,
        relation,
        rule,
        score: get_optional_f32(matching, "score", row)?,
        distance_m: get_optional_f32(evidence, "distance_m", row)?,
        position: get_string_if_present(evidence, "position", row)?,
        position_shift_deg: get_f32_if_present(evidence, "position_shift_deg", row)?,
        importance: get_f32(batch, "importance", row)?,
        atp_point: centroid(&get_binary(batch, "atp_geometry", row)?),
        tags: rule_tags(&atp_tags),
        service_tags,
        address: address_tags(batch, row)?,
        post_box: None,
        post_box_address: None,
        warnings: crate::pipeline::warning::read_if_present(batch, row)?,
    };
    let country = match (source.relation.as_str(), source.atp_point) {
        ("same", Some(point)) => create::feature_country(&source.tags, point),
        _ => None,
    };
    let mut source = source;
    if let Some(country) = country
        && let Some(line) = get_address_line(atp, row)?
    {
        let code = country.code();
        source.post_box = super::pobox::box_number(&line.text, code);
        if source.post_box.is_some() {
            let context_postcode = context_value(batch, "postcode", row)?;
            let context_city = context_value(batch, "city", row)?;
            let canonical = |p: &str| osm_postcode(p, code).unwrap_or_else(|| p.trim().to_string());
            let place_postcode = get_tag(&osm_tags, "addr:postcode")
                .or(context_postcode.as_deref())
                .map(canonical);
            let place_cities: Vec<&str> = get_tag(&osm_tags, "addr:city")
                .into_iter()
                .chain(context_city.as_deref())
                .collect();
            let atp_postcode = get_tag(&atp_tags, "addr:postcode").map(canonical);
            source.post_box_address = super::pobox::box_address(
                &line.text,
                code,
                atp_postcode.as_deref(),
                get_tag(&atp_tags, "addr:city"),
                place_postcode.as_deref(),
                &place_cities,
            );
        }
    }
    Ok(Some(FirstPassRow::Modify(Box::new(ModifyRow {
        key: (get_string(osm, "type", row)?, get_u64(osm, "id", row)?),
        osm_tags: rule_tags(&osm_tags),
        position: centroid(&get_binary(batch, "osm_geometry", row)?),
        source,
        country,
    }))))
}

/// `address.context.<part>.osm_tag.value` of `row`, such as the
/// postcode or the city as the OSM addresses around write it, or
/// `None` if any of it is missing or null.
fn context_value(batch: &RecordBatch, part: &str, row: usize) -> Result<Option<String>> {
    let Some(mut src) = batch
        .column_by_name("address")
        .and_then(|c| c.as_any().downcast_ref::<StructArray>())
    else {
        return Ok(None);
    };
    for name in ["context", part, "osm_tag"] {
        if src.is_null(row) {
            return Ok(None);
        }
        let Some(next) = src
            .column_by_name(name)
            .and_then(|c| c.as_any().downcast_ref::<StructArray>())
        else {
            return Ok(None);
        };
        src = next;
    }
    if src.is_null(row) {
        return Ok(None);
    }
    get_string_if_present(src, "value", row)
}

/// The `address.tags` of `row`, or `None` if the row has no address
/// tags, or the file no `address` column.
fn address_tags(batch: &RecordBatch, row: usize) -> Result<Option<Tags>> {
    let Some(address) = batch.column_by_name("address") else {
        return Ok(None);
    };
    let address = address
        .as_any()
        .downcast_ref::<StructArray>()
        .context("address is not a struct")?;
    if address.is_null(row) {
        return Ok(None);
    }
    // An address with only a `context` has no tags, and counts as none.
    let tags = get_tags(address, "tags", row)?;
    Ok((!tags.is_empty()).then_some(tags))
}

/// `atp.fetched.timestamp` of `row`, in Unix milliseconds.
fn fetched_millis(fetched: &StructArray, row: usize) -> Result<i64> {
    Ok(fetched
        .column_by_name("timestamp")
        .context("missing atp.fetched.timestamp")?
        .as_any()
        .downcast_ref::<TimestampMillisecondArray>()
        .context("atp.fetched.timestamp is not a millisecond timestamp")?
        .value(row))
}

/// The create candidate of a `missing_in_osm` row, or of a tenant's
/// `located_in` row, with its host.
fn create_row(
    batch: &RecordBatch,
    row: usize,
    spider: String,
    relation: String,
    rule: Option<String>,
    atp_tags: Tags,
    repeated_refs: &RepeatedRefs,
) -> Result<Option<FirstPassRow>> {
    let Some(category) = super::create::create_category(&atp_tags) else {
        return Ok(None);
    };
    let Some(point) = centroid(&get_binary(batch, "atp_geometry", row)?) else {
        return Ok(None);
    };
    let atp = get_struct(batch, "atp")?;
    let fetched = get_struct(atp, "fetched")?;
    let matching = get_struct(batch, "match")?;
    let evidence = get_struct(matching, "evidence")?;
    let osm = get_struct(batch, "osm")?;
    let host = if relation == "located_in" && osm.is_valid(row) {
        let osm_tags = get_tags(osm, "tags", row)?;
        let wkb = get_binary(batch, "osm_geometry", row)?;
        let Ok(geometry) = wkb::reader::read_wkb(&wkb).map(|g| g.to_geometry()) else {
            return Ok(None);
        };
        Some(HostFeature {
            osm_type: get_string(osm, "type", row)?,
            osm_id: get_u64(osm, "id", row)?,
            name: get_tag(&osm_tags, "name").map(str::to_string),
            opening_hours: get_tag(&osm_tags, "opening_hours").map(str::to_string),
            geometry,
        })
    } else {
        None
    };
    // Without `address` tags, the one-line address goes back among
    // AllThePlaces' tags, where it was before brawer/osmdiffs#1318, so
    // that an office with one counts as having an address; see
    // [super::create::excluded_kind].
    let address = address_tags(batch, row)?;
    let atp_tags = match address {
        Some(_) => atp_tags,
        None => with_address_line(atp_tags, get_address_line(atp, row)?.as_ref()),
    };
    let source_url = source_url(&atp_tags);
    let ref_repeats = ref_repeats(&spider, &atp_tags, repeated_refs);
    let source = Source {
        fid: 0, // The row ordinal, set by first_pass.
        spider,
        fetched_millis: fetched_millis(fetched, row)?,
        atp_ref: get_tag(&atp_tags, "ref").map(str::to_string),
        ref_repeats,
        source_url,
        relation,
        rule,
        score: None,
        distance_m: get_optional_f32(evidence, "distance_m", row)?,
        position: get_string_if_present(evidence, "position", row)?,
        position_shift_deg: get_f32_if_present(evidence, "position_shift_deg", row)?,
        importance: get_f32(batch, "importance", row)?,
        atp_point: Some(point),
        tags: atp_tags,
        service_tags: None,
        address,
        post_box: None,
        post_box_address: None,
        warnings: crate::pipeline::warning::read_if_present(batch, row)?,
    };
    let (similar_m, similar_name_m) = similar_m(evidence, row)?;
    Ok(Some(FirstPassRow::Create(Box::new(Candidate {
        source,
        category,
        point,
        similar_m,
        similar_name_m,
        host,
    }))))
}

/// First pass: the rows that matched OSM features, and the ATP
/// features that may become creates, leaving out the rows of
/// `unhealthy` spiders, spilled to disk below `workdir`; and the
/// statistics that the create rules need. A `ref` in `repeated_refs`
/// counts as none where we key on refs; see [Source::unique_ref].
pub(super) fn first_pass(
    conflated: &Path,
    unhealthy: &BTreeSet<String>,
    repeated_refs: &RepeatedRefs,
    workdir: &Path,
    bar: &ProgressBar,
) -> Result<FirstPass> {
    // Both spills fill at the same time.
    let budget = super::SPILL_BYTES / 2;
    let mut pass = FirstPass {
        modifies: Spill::new(workdir, "modifies", budget)?,
        candidates: Spill::new(workdir, "candidates", budget)?,
        deletion_candidates: Default::default(),
        deleted: Default::default(),
        positions: Default::default(),
        matched_sites: Default::default(),
        country_positions: Default::default(),
        early_skips: Default::default(),
        outcomes: Default::default(),
    };
    let mut base = 0u64;
    for batch in batches(conflated)? {
        let batch = batch?;
        bar.inc_length(batch.num_rows() as u64);
        let rows: Vec<Option<FirstPassRow>> = (0..batch.num_rows())
            .into_par_iter()
            .map(|row| first_pass_row(&batch, row, unhealthy, repeated_refs))
            .collect::<Result<_>>()?;
        for (i, row) in rows.into_iter().enumerate() {
            let Some(row) = row else {
                continue;
            };
            let row_index = base + i as u64;
            match row {
                FirstPassRow::Modify(m) => {
                    let ModifyRow {
                        key,
                        osm_tags,
                        position,
                        mut source,
                        country,
                    } = *m;
                    source.fid = row_index;
                    if let Some(country) = country {
                        pass.country_positions
                            .add(&source.spider, country, source.distance_m);
                    }
                    // An ATM or agent that OSM maps says nothing about
                    // whether its bank or host is mapped: in Berlin, a
                    // matched Sparkasse ATM held back the create of the
                    // Sparkasse office next to it.
                    if source.relation == "same"
                        && crate::matchers::host_service::service_of(
                            source.tags.iter().map(|(k, v)| (k.as_str(), v.as_str())),
                        )
                        .is_none()
                        && let Some(point) = source.atp_point
                        && let Some(category) = super::create::create_category(&source.tags)
                    {
                        pass.matched_sites.add(&source.spider, category, point);
                    }
                    let (osm_type, osm_id) = key;
                    pass.modifies.push(
                        (modify_cell(position), osm_type, osm_id, row_index),
                        &(osm_tags, position, source),
                    )?;
                }
                FirstPassRow::Create(mut candidate) => {
                    candidate.source.fid = row_index;
                    pass.positions.add(
                        &candidate.source.spider,
                        candidate.point,
                        candidate.source.unique_ref(),
                    );
                    // Kinds we never create, and places that OSM
                    // likely has, are only counted, to save disk.
                    match create::early_skip(&candidate) {
                        Some(skip) => {
                            pass.early_skips.count_candidate(&candidate);
                            pass.early_skips.count_skip(&candidate.source.spider, skip);
                            pass.outcomes.set(row_index, Some(skip));
                        }
                        None => pass
                            .candidates
                            .push((ordered(candidate.point.1), row_index), &candidate)?,
                    }
                }
                FirstPassRow::Deletion(key, brand) => {
                    if let Some((brand, position)) = brand {
                        pass.deletion_candidates.add(&brand, position);
                    }
                    pass.deleted.insert(key);
                }
            }
        }
        base += batch.num_rows() as u64;
        bar.inc(batch.num_rows() as u64);
    }
    Ok(pass)
}

/// An OSM feature that AllThePlaces matched, with all the rows that
/// matched it, in the order of the rows, and the first of these rows.
#[derive(Serialize, Deserialize)]
pub(super) struct GroupedElement {
    pub key: (String, u64),
    pub first_row: u64,
    pub element: Element,
}

/// The rows of `modifies`, grouped by OSM feature, in a spool file at
/// `path`, which [grouped_elements] reads.
pub(super) fn group_elements(modifies: ModifySpill, path: &Path) -> Result<RecordReader> {
    let mut writer = RecordWriter::create(path)?;
    let mut current: Option<GroupedElement> = None;
    for item in modifies.sorted()? {
        let ((_, osm_type, osm_id, row), (tags, position, source)) = item?;
        if let Some(c) = &mut current
            && c.key.0 == osm_type
            && c.key.1 == osm_id
        {
            c.element.sources.push(source);
            continue;
        }
        if let Some(done) = current.take() {
            writer.write(&rmp_serde::to_vec(&done)?)?;
        }
        current = Some(GroupedElement {
            key: (osm_type, osm_id),
            first_row: row,
            element: Element {
                tags,
                position,
                sources: vec![source],
            },
        });
    }
    if let Some(done) = current.take() {
        writer.write(&rmp_serde::to_vec(&done)?)?;
    }
    writer.close()?;
    RecordReader::open(path)
}

/// The features of a spool file written by [group_elements].
pub(super) fn grouped_elements(
    spool: &RecordReader,
) -> Result<impl Iterator<Item = Result<GroupedElement>> + use<>> {
    Ok(spool
        .iter()?
        .map(|record| Ok(rmp_serde::from_slice(&record?)?)))
}

/// What a decided feature needs for its edit, besides its OSM side.
#[derive(Serialize, Deserialize)]
pub(super) struct DecidedElement {
    pub position: Option<(f64, f64)>,
    pub sources: Vec<Source>,
    pub decision: Decision,
}

/// The key that `edits.parquet` is sorted by: along the Hilbert curve
/// of S2 cells, as `conflated.parquet`, then by OSM feature (none for a
/// create) and ID, and last by a sequence number that keeps equal keys
/// in the order they came.
pub(super) type EditKey = (u64, Option<(String, u64)>, String, u64);

pub(super) fn edit_key(edit: &Edit, seq: u64) -> EditKey {
    let osm = edit.osm.as_ref().map(|o| (o.osm_type.clone(), o.osm_id));
    (edit.s2_cell_id, osm, edit.id.clone(), seq)
}

fn way_members(osm: &StructArray, row: usize) -> Result<Option<Vec<u64>>> {
    let list = osm
        .column_by_name("way_members")
        .context("missing osm.way_members")?
        .as_any()
        .downcast_ref::<ListArray>()
        .context("osm.way_members is not a list")?;
    if list.is_null(row) {
        return Ok(None);
    }
    let values = list.value(row);
    let ids = values
        .as_any()
        .downcast_ref::<UInt64Array>()
        .context("osm.way_members items are not UInt64")?;
    Ok(Some(ids.values().to_vec()))
}

fn relation_members(osm: &StructArray, row: usize) -> Result<Option<Vec<RelationMember>>> {
    let list = osm
        .column_by_name("relation_members")
        .context("missing osm.relation_members")?
        .as_any()
        .downcast_ref::<ListArray>()
        .context("osm.relation_members is not a list")?;
    if list.is_null(row) {
        return Ok(None);
    }
    let values = list.value(row);
    let members = values
        .as_any()
        .downcast_ref::<StructArray>()
        .context("osm.relation_members items are not structs")?;
    let strings = |name: &str| -> Result<&StringArray> {
        members
            .column_by_name(name)
            .and_then(|c| c.as_any().downcast_ref::<StringArray>())
            .with_context(|| format!("osm.relation_members.{name} is not a string"))
    };
    let (types, roles) = (strings("type")?, strings("role")?);
    let ids = members
        .column_by_name("id")
        .and_then(|c| c.as_any().downcast_ref::<UInt64Array>())
        .context("osm.relation_members.id is not UInt64")?;
    Ok(Some(
        (0..members.len())
            .map(|i| RelationMember {
                member_type: types.value(i).to_string(),
                id: ids.value(i),
                role: roles.is_valid(i).then(|| roles.value(i).to_string()),
            })
            .collect(),
    ))
}

fn osm_side(osm: &StructArray, row: usize) -> Result<OsmSide> {
    let modified = get_struct(osm, "modified")?;
    let timestamp_millis = modified
        .column_by_name("timestamp")
        .context("missing osm.modified.timestamp")?
        .as_any()
        .downcast_ref::<TimestampMillisecondArray>()
        .context("osm.modified.timestamp is not a millisecond timestamp")?
        .value(row);
    Ok(OsmSide {
        osm_type: get_string(osm, "type", row)?,
        osm_id: get_u64(osm, "id", row)?,
        tags: get_tags(osm, "tags", row)?,
        timestamp_millis,
        version: get_u32(modified, "version", row)?,
        way_members: way_members(osm, row)?,
        relation_members: relation_members(osm, row)?,
    })
}

/// ATP's points of `sources`: one point, or a multipoint for several.
fn atp_geometry(sources: &[Source]) -> Option<Vec<u8>> {
    let points: Vec<geo::Point<f64>> = sources
        .iter()
        .filter_map(|s| s.atp_point)
        .map(|(x, y)| geo::Point::new(x, y))
        .collect();
    let geometry = match points.len() {
        0 => return None,
        1 => geo::Geometry::Point(points[0]),
        _ => geo::Geometry::MultiPoint(geo::MultiPoint(points)),
    };
    Some(crate::geometry::encode_wkb(&geometry))
}

/// Last pass: the full OSM side of every feature with a decision,
/// taken from the first row that matched the feature. `decided` comes
/// sorted by that row; each edit goes to `emit`, with its row.
pub(super) fn complete_edits(
    conflated: &Path,
    decided: impl Iterator<Item = Result<(u64, DecidedElement)>>,
    bar: &ProgressBar,
    mut emit: impl FnMut(u64, Edit) -> Result<()>,
) -> Result<()> {
    let mut decided = decided.peekable();
    let mut base = 0u64;
    for batch in batches(conflated)? {
        if decided.peek().is_none() {
            break;
        }
        let batch = batch?;
        bar.inc_length(batch.num_rows() as u64);
        let osm = get_struct(&batch, "osm")?;
        let end = base + batch.num_rows() as u64;
        while let Some(next) = decided.peek() {
            let row_index = match next {
                Ok((row, _)) => *row,
                Err(_) => {
                    return Err(match decided.next() {
                        Some(Err(e)) => e,
                        _ => unreachable!("peeked an error"),
                    });
                }
            };
            if row_index >= end {
                break;
            }
            let (_, element) = decided.next().expect("peeked")?;
            let row = (row_index - base) as usize;
            anyhow::ensure!(osm.is_valid(row), "row {row_index} has no OSM feature");
            let DecidedElement {
                position,
                sources,
                decision,
            } = element;
            let osm_side = osm_side(osm, row)?;
            let geometry_wkb = get_binary(&batch, "osm_geometry", row)?;
            let position = position.or_else(|| centroid(&geometry_wkb));
            let edit = Edit {
                id: super::modify_id(&osm_side.osm_type, osm_side.osm_id, &decision.changes),
                action: "modify",
                topics: decision.topics,
                osm: Some(osm_side),
                changes: decision.changes,
                atp_geometry_wkb: atp_geometry(&sources),
                importance: sources.iter().map(|s| s.importance).fold(0.0, f32::max),
                sources,
                geometry_wkb,
                host: None,
                warnings: decision.warnings,
                s2_cell_id: position.map(s2_cell_id).unwrap_or(0),
            };
            emit(row_index, edit)?;
        }
        base = end;
        bar.inc(batch.num_rows() as u64);
    }
    anyhow::ensure!(
        decided.peek().is_none(),
        "edited OSM features not found in the last pass"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_rule_key() {
        for key in [
            "phone",
            "contact:phone",
            "brand:wikidata",
            "post_office:brand:wikidata",
            "addr:country",
            "url",
            "opening_hours",
            "collection_times",
            "fuel:diesel",
            "car_wash",
            "trough:material",
            "column:material:wikidata",
            "recycling_type",
            "recycling:clothes",
            "brand:ja",
            "name:en",
            "short_name",
            "addr:street",
            "addr:housenumber",
        ] {
            assert!(is_rule_key(key), "{key}");
        }
        for key in [
            "opening_hours:covid19",
            "addr:city",
            "building",
            "name:etymology",
        ] {
            assert!(!is_rule_key(key), "{key}");
        }
    }

    #[test]
    fn test_source_url() {
        let tags = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        assert_eq!(
            source_url(&tags(&[
                ("website", "https://a.example/store/1"),
                ("contact:website", "https://b.example/"),
            ]))
            .as_deref(),
            Some("https://a.example/store/1")
        );
        assert_eq!(
            source_url(&tags(&[
                ("website", " "),
                ("contact:website", "https://b.example/")
            ]))
            .as_deref(),
            Some("https://b.example/")
        );
        // ATP's `@source_uri` is not a tag here, so a feature without a
        // website has no `source_url` (osmdiffs-app#90).
        assert_eq!(source_url(&tags(&[("shop", "bakery")])), None);
    }
}
