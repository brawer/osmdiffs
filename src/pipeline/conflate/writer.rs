use anyhow::{Context, Ok, Result};
use arrow::array::{
    ArrayRef, RecordBatch, StructArray,
    builder::{
        BinaryBuilder, BooleanBuilder, Float32Builder, ListBuilder, MapBuilder, MapFieldNames,
        StringBuilder, StructBuilder, TimestampMillisecondBuilder, UInt32Builder, UInt64Builder,
    },
};
use arrow_buffer::builder::NullBufferBuilder;
use arrow_schema::{DataType, Field, SchemaRef};
use deepsize::DeepSizeOf;
use parquet::{
    arrow::{ArrowWriter, arrow_writer::ArrowWriterOptions},
    basic::{Compression, ZstdLevel},
    file::{metadata::KeyValue, properties::WriterProperties},
    schema::types::ColumnPath,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    fs::File,
    num::{NonZeroU32, NonZeroU64},
    path::{Path, PathBuf},
    sync::Arc,
};

use super::ConflatedFeature;
use super::address::{Address, address_line};
use super::address_context::{AddressContext, Claim, DISPUTED_AREA, Locality, Region, State};
use super::postcodes::Postcode;
use super::similar::Similar;
use super::warning::Warning;
use crate::{
    geometry::GeometryTally,
    matchers::{OsmCandidate, Rules},
    pipeline::{decode_feature_id, osm_type_str},
    tables::StringPool,
    utils::UtcTimestamp,
};
use osm_pbf_iter::RelationMemberType;

pub struct ParquetWriter {
    path: PathBuf,
    tmp_path: PathBuf,
    schema: SchemaRef,
    writer: ArrowWriter<File>,
    last_s2_cell_id: u64,
    rows_in_group: usize,
    max_rows_per_group: usize,
    // Set aside in `create()`, written out (together with `geo`) only in
    // `close()` -- see `close()`'s doc comment.
    provenance_bom: String,

    atp_present: NullBufferBuilder,
    atp_tags: MapBuilder<StringBuilder, StringBuilder>,
    // atp.fetched -- who fetched this feature and when, mirroring
    // osm.modified's shape.
    atp_fetched_timestamps: TimestampMillisecondBuilder,
    atp_fetched_spiders: StringBuilder,
    atp_fetched_source_uris: StringBuilder,
    atp_address_line_present: NullBufferBuilder,
    atp_address_line_texts: StringBuilder,
    atp_address_line_unparsed: ListBuilder<UInt32Builder>,
    atp_geometries: BinaryBuilder,
    // Per-type counts and largest-geometry tracking for this column,
    // across the whole file -- becomes this column's `geometry_types` in
    // the GeoParquet `geo` metadata, and an INFO summary, both written
    // in `close()`.
    atp_geometry_tally: GeometryTally,

    osm_present: NullBufferBuilder,
    osm_types: StringBuilder,
    osm_ids: UInt64Builder,
    osm_tags: MapBuilder<StringBuilder, StringBuilder>,
    osm_modified_timestamps: TimestampMillisecondBuilder,
    osm_modified_versions: UInt32Builder,
    osm_way_members: ListBuilder<UInt64Builder>,
    osm_relation_members: ListBuilder<StructBuilder>,
    osm_geometries: BinaryBuilder,
    // See `atp_geometry_tally` above.
    osm_geometry_tally: GeometryTally,

    match_relations: StringBuilder,
    match_scores: Float32Builder,
    match_rules: StringBuilder,
    match_rule_lists: ListBuilder<StringBuilder>,
    match_distances: Float32Builder,
    match_agreeing: ListBuilder<StringBuilder>,
    match_disagreeing: ListBuilder<StringBuilder>,
    match_local_shares: Float32Builder,
    match_positions: StringBuilder,
    match_position_shifts: Float32Builder,
    match_similar: ListBuilder<StructBuilder>,

    importance: Float32Builder,

    address_present: NullBufferBuilder,
    address_tags: MapBuilder<StringBuilder, StringBuilder>,
    context_present: NullBufferBuilder,
    context_country: RegionBuilder,
    context_state: StateBuilder,
    context_city: LocalityBuilder,
    context_neighbourhood: LocalityBuilder,
    context_postcode: PostcodeBuilder,
    context_official_languages: ListBuilder<StringBuilder>,
    context_claims: ClaimsBuilder,

    warnings: ListBuilder<StructBuilder>,
}

/// A builder for a list of non-null strings, such as
/// `match.evidence.agreeing_tags`.
fn list_of_strings() -> ListBuilder<StringBuilder> {
    ListBuilder::new(StringBuilder::new()).with_field(Field::new(
        "item",
        DataType::Utf8,
        /* nullable */ false,
    ))
}

/// What a row of `conflated.parquet` says about its features, for its
/// `match.relation` column.
#[derive(Clone, Copy, Debug, DeepSizeOf, Deserialize, Eq, PartialEq, Serialize)]
pub(super) enum Relation {
    /// The ATP and OSM features are the same thing.
    Same,
    /// ATP has a feature that we could match, but found none in OSM.
    MissingInOsm,
    /// The ATP feature is inside the OSM feature, such as a pharmacy
    /// inside a supermarket, and OSM has no feature of its own for it;
    /// see `conflate::located_in`.
    LocatedIn,
    /// No ATP feature matched the OSM feature, and something suggests
    /// that it is gone; see `conflate::deletion`.
    DeletionCandidate,
}

impl Relation {
    fn as_str(self) -> &'static str {
        match self {
            Relation::Same => "same",
            Relation::MissingInOsm => "missing_in_osm",
            Relation::LocatedIn => "located_in",
            Relation::DeletionCandidate => "deletion_candidate",
        }
    }
}

/// What conflate decided about a row, and why, for its `match` column.
/// The distance and the agreeing tags are computed from the features
/// themselves, in [ParquetRow::from_conflated].
#[derive(Clone, Debug, DeepSizeOf, Deserialize, PartialEq, Serialize)]
pub(super) struct MatchInfo {
    pub(super) relation: Relation,
    /// The matcher's score, from 0 to 1; `None` without a match.
    pub(super) score: Option<f32>,
    /// The rule that decided: a matcher's [crate::matchers::Matcher::rule],
    /// or for deletion candidates, the reason.
    pub(super) rule: Option<String>,
    /// [Self::rule], and every other rule that agrees for the matched
    /// candidate ([crate::matchers::Matcher::rules]), in the order of
    /// [crate::matchers::Rules::NAMES]. Empty without a rule.
    pub(super) rules: Vec<String>,
    /// For deletion candidates by brand, the share of matched OSM
    /// features of the brand nearby; see `conflate::local_coverage`.
    pub(super) local_share: Option<f32>,
    /// Why the ATP position in the row isn't the one AllThePlaces gave,
    /// if it isn't: `google_camera_coords` when the feature matched at
    /// the position corrected for a Google Maps camera center; see
    /// `atp::camera`.
    pub(super) position: Option<String>,
    /// How far the ATP position was moved east for [Self::position], in
    /// degrees of longitude. Subtract it to get AllThePlaces' own.
    pub(super) position_shift_deg: Option<f32>,
    /// For a `missing_in_osm` row of a spider whose positions look like
    /// Google Maps camera centers, how many degrees of longitude east
    /// the place likely is. The row keeps the position AllThePlaces
    /// gave, since nothing matched at either; see `atp::camera`. Not a
    /// column: it becomes the warning `position_suspect`.
    pub(super) likely_shift_deg: Option<f32>,
    /// For `missing_in_osm` and `located_in` rows, the OSM features
    /// nearby that are most like the ATP feature; see
    /// `conflate::similar`.
    pub(super) similar: Vec<Similar>,
}

impl MatchInfo {
    pub(super) fn same(score: f64, rule: &str, rules: Rules) -> Self {
        let mut names: Vec<String> = rules.names().map(str::to_string).collect();
        if !rules.contains(rule) {
            names.insert(0, rule.to_string());
        }
        MatchInfo {
            relation: Relation::Same,
            score: Some(score as f32),
            rule: Some(rule.to_string()),
            rules: names,
            local_share: None,
            position: None,
            position_shift_deg: None,
            likely_shift_deg: None,
            similar: Vec::new(),
        }
    }

    /// This match, made at the position corrected for a Google Maps
    /// camera center, which moved the ATP feature `shift_deg` east.
    pub(super) fn at_camera_corrected(self, shift_deg: f64) -> Self {
        MatchInfo {
            position: Some("google_camera_coords".to_string()),
            position_shift_deg: Some(shift_deg as f32),
            likely_shift_deg: None,
            ..self
        }
    }

    pub(super) fn missing_in_osm() -> Self {
        MatchInfo {
            relation: Relation::MissingInOsm,
            score: None,
            rule: None,
            rules: Vec::new(),
            local_share: None,
            position: None,
            position_shift_deg: None,
            likely_shift_deg: None,
            similar: Vec::new(),
        }
    }

    /// This row, with `similar` for `match.evidence.similar_osm`.
    pub(super) fn with_similar(self, similar: Vec<Similar>) -> Self {
        MatchInfo { similar, ..self }
    }

    /// This row, whose place is likely `shift_deg` east of where
    /// AllThePlaces put it; see [Self::likely_shift_deg].
    pub(super) fn with_likely_shift(self, shift_deg: Option<f64>) -> Self {
        MatchInfo {
            likely_shift_deg: shift_deg.map(|s| s as f32),
            ..self
        }
    }

    pub(super) fn located_in(rule: &str) -> Self {
        MatchInfo {
            relation: Relation::LocatedIn,
            score: None,
            rule: Some(rule.to_string()),
            rules: vec![rule.to_string()],
            local_share: None,
            position: None,
            position_shift_deg: None,
            likely_shift_deg: None,
            similar: Vec::new(),
        }
    }

    pub(super) fn deletion_candidate(rule: &str, local_share: Option<f64>) -> Self {
        MatchInfo {
            relation: Relation::DeletionCandidate,
            score: None,
            rule: Some(rule.to_string()),
            rules: vec![rule.to_string()],
            local_share: local_share.map(|s| s as f32),
            position: None,
            position_shift_deg: None,
            likely_shift_deg: None,
            similar: Vec::new(),
        }
    }
}

/// Builds the country of `address.context`: its `code`, and its
/// `wikidata_id` as a Wikidata item id, such as `Q39`.
struct RegionBuilder {
    present: NullBufferBuilder,
    codes: StringBuilder,
    wikidata_ids: StringBuilder,
    near_border: BooleanBuilder,
}

impl RegionBuilder {
    fn new(capacity: usize) -> RegionBuilder {
        RegionBuilder {
            present: NullBufferBuilder::new(capacity),
            codes: StringBuilder::with_capacity(capacity, 0),
            wikidata_ids: StringBuilder::with_capacity(capacity, 0),
            near_border: BooleanBuilder::with_capacity(capacity),
        }
    }

    fn append(&mut self, region: Option<&Region>) {
        self.present.append(region.is_some());
        self.codes
            .append_value(region.map(|r| r.code.as_str()).unwrap_or_default());
        self.wikidata_ids.append_option(
            region
                .and_then(|r| r.wikidata_id)
                .map(|id| format!("Q{id}")),
        );
        self.near_border
            .append_value(region.is_some_and(|r| r.near_border));
    }

    fn finish(&mut self, fields: arrow_schema::Fields) -> Result<StructArray> {
        Ok(StructArray::try_new(
            fields,
            vec![
                Arc::new(self.codes.finish()) as ArrayRef,
                Arc::new(self.wikidata_ids.finish()) as ArrayRef,
                Arc::new(self.near_border.finish()) as ArrayRef,
            ],
            self.present.finish(),
        )?)
    }
}

/// Builds the state of `address.context`, with its `names` by language
/// and its `osm_tag`; else like
/// [RegionBuilder].
struct StateBuilder {
    present: NullBufferBuilder,
    codes: StringBuilder,
    wikidata_ids: StringBuilder,
    near_border: BooleanBuilder,
    names: MapBuilder<StringBuilder, StringBuilder>,
    osm_tag_present: NullBufferBuilder,
    osm_tag_keys: StringBuilder,
    osm_tag_values: StringBuilder,
    osm_tag_expected: BooleanBuilder,
}

impl StateBuilder {
    fn new(capacity: usize) -> StateBuilder {
        StateBuilder {
            present: NullBufferBuilder::new(capacity),
            codes: StringBuilder::with_capacity(capacity, 0),
            wikidata_ids: StringBuilder::with_capacity(capacity, 0),
            near_border: BooleanBuilder::with_capacity(capacity),
            names: ParquetWriter::new_key_value_map_builder(capacity),
            osm_tag_present: NullBufferBuilder::new(capacity),
            osm_tag_keys: StringBuilder::with_capacity(capacity, 0),
            osm_tag_values: StringBuilder::with_capacity(capacity, 0),
            osm_tag_expected: BooleanBuilder::with_capacity(capacity),
        }
    }

    fn append(&mut self, state: Option<&State>) -> Result<()> {
        self.present.append(state.is_some());
        self.codes
            .append_option(state.and_then(|s| s.code.as_deref()));
        self.wikidata_ids
            .append_option(state.and_then(|s| s.wikidata_id).map(|id| format!("Q{id}")));
        self.near_border
            .append_value(state.is_some_and(|s| s.near_border));
        append_names(&mut self.names, state.map(|s| s.names.as_slice()))?;
        let tag = state.and_then(|s| s.osm_tag.as_ref());
        self.osm_tag_present.append(tag.is_some());
        self.osm_tag_keys
            .append_value(tag.map(|t| t.key.as_str()).unwrap_or_default());
        self.osm_tag_values
            .append_value(tag.map(|t| t.value.as_str()).unwrap_or_default());
        self.osm_tag_expected
            .append_value(tag.is_some_and(|t| t.expected));
        Ok(())
    }

    fn finish(&mut self, fields: arrow_schema::Fields) -> Result<StructArray> {
        let osm_tag = StructArray::try_new(
            osm_tag_fields(),
            vec![
                Arc::new(self.osm_tag_keys.finish()) as ArrayRef,
                Arc::new(self.osm_tag_values.finish()) as ArrayRef,
                Arc::new(self.osm_tag_expected.finish()) as ArrayRef,
            ],
            self.osm_tag_present.finish(),
        )?;
        Ok(StructArray::try_new(
            fields,
            vec![
                Arc::new(self.codes.finish()) as ArrayRef,
                Arc::new(self.wikidata_ids.finish()) as ArrayRef,
                Arc::new(self.near_border.finish()) as ArrayRef,
                Arc::new(self.names.finish()) as ArrayRef,
                Arc::new(osm_tag) as ArrayRef,
            ],
            self.present.finish(),
        )?)
    }
}

/// Builds `address.context.claims`: for each row, a list of [Claim]s,
/// each with its `country`, `state`, `official_languages` and
/// `boundaries`.
struct ClaimsBuilder {
    offsets: Vec<i32>,
    countries: RegionBuilder,
    states: StateBuilder,
    official_languages: ListBuilder<StringBuilder>,
    boundaries: ListBuilder<StringBuilder>,
}

impl ClaimsBuilder {
    fn new(capacity: usize) -> ClaimsBuilder {
        let mut offsets = Vec::with_capacity(capacity + 1);
        offsets.push(0);
        ClaimsBuilder {
            offsets,
            countries: RegionBuilder::new(0),
            states: StateBuilder::new(0),
            official_languages: list_of_strings(),
            boundaries: list_of_strings(),
        }
    }

    fn append(&mut self, claims: &[Claim]) -> Result<()> {
        for claim in claims {
            self.countries.append(Some(&claim.country));
            self.states.append(claim.state.as_ref())?;
            for language in &claim.official_languages {
                self.official_languages.values().append_value(language);
            }
            self.official_languages.append(true);
            for boundary in &claim.boundaries {
                self.boundaries.values().append_value(boundary);
            }
            self.boundaries.append(true);
        }
        let last = *self.offsets.last().expect("offsets start with 0");
        self.offsets.push(last + i32::try_from(claims.len())?);
        Ok(())
    }

    /// The list column, for `field`, the `claims` field of the schema.
    fn finish(&mut self, field: Option<(usize, &Arc<Field>)>) -> Result<arrow::array::ListArray> {
        let Some((_, field)) = field else {
            anyhow::bail!("field \"address.context\" must have \"claims\"");
        };
        let DataType::List(item) = field.data_type() else {
            anyhow::bail!("field \"address.context.claims\" must be a list");
        };
        let DataType::Struct(fields) = item.data_type() else {
            anyhow::bail!("items of \"address.context.claims\" must be structs");
        };
        let child = |name: &str| match fields.find(name).map(|(_, f)| f.data_type()) {
            Some(DataType::Struct(fields)) => Ok(fields.clone()),
            _ => Err(anyhow::anyhow!("claims must have a struct \"{name}\"")),
        };
        let values = StructArray::try_new(
            fields.clone(),
            vec![
                Arc::new(self.countries.finish(child("country")?)?) as ArrayRef,
                Arc::new(self.states.finish(child("state")?)?) as ArrayRef,
                Arc::new(self.official_languages.finish()) as ArrayRef,
                Arc::new(self.boundaries.finish()) as ArrayRef,
            ],
            None,
        )?;
        let offsets = std::mem::replace(&mut self.offsets, vec![0]);
        Ok(arrow::array::ListArray::try_new(
            item.clone(),
            arrow_buffer::OffsetBuffer::new(offsets.into()),
            Arc::new(values),
            None,
        )?)
    }
}

/// Appends the `names` of a state or locality by language to `builder`.
/// Without one, that is an empty map, as the field is not nullable.
fn append_names(
    builder: &mut MapBuilder<StringBuilder, StringBuilder>,
    names: Option<&[(String, String)]>,
) -> Result<()> {
    for (lang, name) in names.unwrap_or_default() {
        builder.keys().append_value(lang);
        builder.values().append_value(name);
    }
    builder.append(true)?;
    Ok(())
}

/// The fields of `address.context.state.osm_tag`.
fn osm_tag_fields() -> arrow_schema::Fields {
    vec![
        Field::new("key", DataType::Utf8, false),
        Field::new("value", DataType::Utf8, false),
        Field::new("expected", DataType::Boolean, false),
    ]
    .into()
}

/// Builds the city or neighbourhood of `address.context`: its `wikidata_id`, its
/// `names` by language, and its `osm_tag`.
struct LocalityBuilder {
    present: NullBufferBuilder,
    wikidata_ids: StringBuilder,
    names: MapBuilder<StringBuilder, StringBuilder>,
    osm_tag_present: NullBufferBuilder,
    osm_tag_keys: StringBuilder,
    osm_tag_values: StringBuilder,
}

impl LocalityBuilder {
    fn new(capacity: usize) -> LocalityBuilder {
        LocalityBuilder {
            present: NullBufferBuilder::new(capacity),
            wikidata_ids: StringBuilder::with_capacity(capacity, 0),
            names: ParquetWriter::new_key_value_map_builder(capacity),
            osm_tag_present: NullBufferBuilder::new(capacity),
            osm_tag_keys: StringBuilder::with_capacity(capacity, 0),
            osm_tag_values: StringBuilder::with_capacity(capacity, 0),
        }
    }

    fn append(&mut self, city: Option<&Locality>) -> Result<()> {
        self.present.append(city.is_some());
        self.wikidata_ids
            .append_option(city.and_then(|c| c.wikidata_id).map(|id| format!("Q{id}")));
        append_names(&mut self.names, city.map(|c| c.names.as_slice()))?;
        let tag = city.and_then(|c| c.osm_tag.as_ref());
        self.osm_tag_present.append(tag.is_some());
        self.osm_tag_keys
            .append_value(tag.map(|t| t.key.as_str()).unwrap_or_default());
        self.osm_tag_values
            .append_value(tag.map(|t| t.value.as_str()).unwrap_or_default());
        Ok(())
    }

    fn finish(&mut self, fields: arrow_schema::Fields) -> Result<StructArray> {
        let osm_tag = StructArray::try_new(
            locality_osm_tag_fields(),
            vec![
                Arc::new(self.osm_tag_keys.finish()) as ArrayRef,
                Arc::new(self.osm_tag_values.finish()) as ArrayRef,
            ],
            self.osm_tag_present.finish(),
        )?;
        Ok(StructArray::try_new(
            fields,
            vec![
                Arc::new(self.wikidata_ids.finish()) as ArrayRef,
                Arc::new(self.names.finish()) as ArrayRef,
                Arc::new(osm_tag) as ArrayRef,
            ],
            self.present.finish(),
        )?)
    }
}

/// The fields of `address.context.postcode.osm_tag`: those of the
/// state's, but `value` is null where no postcode was found.
fn postcode_osm_tag_fields() -> arrow_schema::Fields {
    vec![
        Field::new("key", DataType::Utf8, false),
        Field::new("value", DataType::Utf8, true),
        Field::new("expected", DataType::Boolean, false),
    ]
    .into()
}

/// Builds `address.context.postcode`.
struct PostcodeBuilder {
    present: NullBufferBuilder,
    keys: StringBuilder,
    values: StringBuilder,
    expected: BooleanBuilder,
}

impl PostcodeBuilder {
    fn new(capacity: usize) -> PostcodeBuilder {
        PostcodeBuilder {
            present: NullBufferBuilder::new(capacity),
            keys: StringBuilder::with_capacity(capacity, 0),
            values: StringBuilder::with_capacity(capacity, 0),
            expected: BooleanBuilder::with_capacity(capacity),
        }
    }

    fn append(&mut self, postcode: Option<&Postcode>) {
        self.present.append(postcode.is_some());
        self.keys.append_value(if postcode.is_some() {
            "addr:postcode"
        } else {
            ""
        });
        self.values
            .append_option(postcode.and_then(|p| p.value.as_deref()));
        self.expected
            .append_value(postcode.is_some_and(|p| p.expected));
    }

    fn finish(&mut self, fields: arrow_schema::Fields) -> Result<StructArray> {
        let presence = self.present.finish();
        let osm_tag = StructArray::try_new(
            postcode_osm_tag_fields(),
            vec![
                Arc::new(self.keys.finish()) as ArrayRef,
                Arc::new(self.values.finish()) as ArrayRef,
                Arc::new(self.expected.finish()) as ArrayRef,
            ],
            None,
        )?;
        Ok(StructArray::try_new(
            fields,
            vec![Arc::new(osm_tag) as ArrayRef],
            presence,
        )?)
    }
}

/// The fields of `address.context.city.osm_tag`.
fn locality_osm_tag_fields() -> arrow_schema::Fields {
    vec![
        Field::new("key", DataType::Utf8, false),
        Field::new("value", DataType::Utf8, false),
    ]
    .into()
}

/// Whether ATP's tag `key=value` is the unsplit address line that
/// `atp.address_line` carries, so that `atp.tags` leaves it out.
/// `addr:street` is a tag that OSM has too, so it stays, even when it
/// is the line.
fn is_carried_address_line(key: &str, value: &str, address_line: Option<&str>) -> bool {
    matches!(key, "addr:street_address" | "addr:full") && address_line == Some(value.trim())
}

/// `atp.address_line.unparsed` for `line`, given the row's `address`:
/// the runs of [Address::unparsed_runs] if the address was split from
/// the line, or else `[0]`, the whole line as one unparsed run, since
/// no street matched and nothing of it went into a tag.
fn unparsed_runs(line: &str, address: Option<&Address>) -> Vec<u32> {
    match address {
        Some(address) if address.line.as_deref() == Some(line) => address.unparsed_runs(),
        _ => vec![0],
    }
}

/// Appends `similar` to `builder`, a null if there is none.
fn append_similar(builder: &mut ListBuilder<StructBuilder>, similar: &[Similar]) {
    if similar.is_empty() {
        builder.append(false);
        return;
    }
    let entries = builder.values();
    for s in similar {
        entries
            .field_builder::<StringBuilder>(0)
            .expect("similar_osm.type")
            .append_value(&s.osm_type);
        entries
            .field_builder::<UInt64Builder>(1)
            .expect("similar_osm.id")
            .append_value(s.osm_id);
        entries
            .field_builder::<Float32Builder>(2)
            .expect("similar_osm.distance_m")
            .append_value(s.distance_m);
        entries
            .field_builder::<StringBuilder>(3)
            .expect("similar_osm.by")
            .append_value(s.by.as_str());
        entries.append(true);
    }
    builder.append(true);
}

/// A single row in the conflated parquet file.
#[derive(Debug, DeepSizeOf, Deserialize, Serialize)]
pub struct ParquetRow {
    /// Internal sort key. Intentionally not written to our output
    /// parquet file because we don’t want to expose S2 cells to
    /// external clients. For point geometries, this would not be a
    /// big issue, but the algorithm to compute a single S2 cell for
    /// polylines and polygons may change in the future. (At the
    /// moment, we take the centroid, but we should rather leave this
    /// to the S2 library; but the Rust version of S2 does not
    /// implement this yet). We still sort the output by S2 because
    /// spatial sorting gives better compression and higher query
    /// performance with geographic Parquet files.
    s2_cell_id: NonZeroU64,

    pub osm_id: Option<NonZeroU64>,
    osm_modified_timestamp: Option<UtcTimestamp>,
    osm_modified_version: Option<NonZeroU32>,
    osm_tags: Vec<(String, String)>,
    /// `Some` only when `osm_id` is a way -- a way's node references, in
    /// OSM's declared order. `None` for a node/relation, or when there's
    /// no OSM match at all.
    osm_way_members: Option<Vec<u64>>,
    /// `Some` only when `osm_id` is a relation -- `(member_type, member_id,
    /// role)` triples, in OSM's declared order. `None` for a node/way, or
    /// when there's no OSM match at all. `member_type` is `String`, not
    /// `&'static str`, even though `decode_member_id` only ever returns
    /// one of three static strings -- `ParquetRow` derives `Deserialize`
    /// for its external-sort round trip, and a `'static` reference can't
    /// satisfy that derive's implied `'de: 'static` bound.
    osm_relation_members: Option<Vec<(String, u64, String)>>,
    osm_shape_wkb: Vec<u8>,

    atp_spider: Option<String>,
    atp_fetched: Option<UtcTimestamp>,
    atp_source_uri: Option<String>,
    atp_tags: Vec<(String, String)>,
    atp_shape_wkb: Vec<u8>,

    /// Internal, like `s2_cell_id`: the published `importance` is this
    /// score's quantile among all rows, which the writer computes once
    /// every row is known. See `pipeline::importance`.
    score: f32,

    matching: MatchInfo,
    /// See [super::evidence::distance_meters].
    distance_m: Option<f32>,
    /// See [super::evidence::agreeing].
    agreeing: Vec<String>,
    /// See [super::evidence::disagreeing].
    disagreeing: Vec<String>,
    /// The `address` column: `addr:*` tags sorted by key, and what of
    /// the line wasn't understood; see `conflate::address`.
    address: Option<Address>,
    /// `address.context`; see `conflate::address_context`.
    address_context: Option<AddressContext>,
    /// The `warnings` column; see `conflate::warning`.
    warnings: Vec<Warning>,
}

/// Key under which the CycloneDX provenance BOM (see `pipeline::provenance`)
/// is stored in this file's Parquet key-value metadata.
///
/// Neither CycloneDX nor Parquet defines a convention for this: CycloneDX
/// is transport-agnostic (a BOM is normally a sibling file, an OCI
/// artifact, or an in-toto/SLSA attestation, none of which map to a
/// Parquet key), and Parquet's `key_value_metadata` is just a flat list
/// of arbitrary strings that tools namespace themselves (e.g. GeoParquet
/// uses `geo`, GDAL `gdal:schema`, Spark
/// `org.apache.spark.sql.parquet.row.metadata`, Arrow `ARROW:schema`).
/// `org.cyclonedx.bom` follows that same reverse-DNS-style namespacing.
const PROVENANCE_KEY: &str = "org.cyclonedx.bom";

/// Key under which this file's [GeoParquet](https://geoparquet.org/)
/// metadata is stored -- required by the spec to be named exactly
/// `geo`. Targets [GeoParquet 2.0-rc.1](https://github.com/opengeospatial/geoparquet/blob/v2.0.0-rc.1/format-specs/geoparquet.md),
/// the newest available at the time this was written (2.0.0 hasn't
/// had a final release yet, but the RC's on-disk format is what the
/// eventual 2.0.0 will also expect -- the `version` field itself is a
/// fixed `"2.0.0"` string in both). Unlike `PROVENANCE_KEY` above,
/// this can't be built until every row has been written -- see
/// `close()` -- because `geometry_types` below depends on what
/// geometries actually ended up in the file.
const GEO_METADATA_KEY: &str = "geo";

impl ParquetWriter {
    /// `provenance_bom` is the CycloneDX document from `pipeline::provenance`,
    /// already serialized to a JSON string -- embedded verbatim as this
    /// file's `PROVENANCE_KEY` key-value metadata once `close()` writes
    /// it out (see `close()`'s own doc comment for why this is deferred
    /// rather than passed to `WriterProperties` here, even though the
    /// value itself is already known at this point).
    pub fn create(
        path: &Path,
        max_rows_per_group: usize,
        provenance_bom: &str,
    ) -> Result<ParquetWriter> {
        let mut tmp_path = PathBuf::from(path);
        tmp_path.add_extension("tmp");
        let schema = SchemaRef::new(schema::build_schema());
        let properties = WriterProperties::builder()
            .set_compression(Compression::ZSTD(ZstdLevel::try_new(22)?))
            .set_max_row_group_row_count(Some(max_rows_per_group))
            .set_column_bloom_filter_enabled(Self::column_path("atp.fetched.spider"), true)
            .set_column_bloom_filter_enabled(Self::column_path("atp.tags.key_value.key"), true)
            .set_column_bloom_filter_enabled(Self::column_path("atp.tags.key_value.value"), true)
            .set_column_bloom_filter_enabled(Self::column_path("osm.id"), true)
            .set_column_bloom_filter_enabled(Self::column_path("osm.tags.key_value.key"), true)
            .set_column_bloom_filter_enabled(Self::column_path("osm.tags.key_value.value"), true)
            .set_column_bloom_filter_enabled(Self::column_path("osm.type"), true)
            .build();
        let options = ArrowWriterOptions::new().with_properties(properties);
        let file = File::create(&tmp_path)?;
        let writer = ArrowWriter::try_new_with_options(file, schema.clone(), options)?;
        Ok(ParquetWriter {
            path: PathBuf::from(path),
            tmp_path,
            schema,
            writer,
            last_s2_cell_id: 0,
            rows_in_group: 0,
            max_rows_per_group,
            provenance_bom: provenance_bom.to_string(),

            atp_present: NullBufferBuilder::new(max_rows_per_group),
            atp_tags: Self::new_key_value_map_builder(max_rows_per_group),
            atp_fetched_timestamps: Self::new_timestamp_builder(max_rows_per_group),
            atp_fetched_spiders: StringBuilder::with_capacity(
                /* item_capacity */ max_rows_per_group,
                /* data_capacity */ 16 * 1024,
            ),
            atp_fetched_source_uris: StringBuilder::with_capacity(
                /* item_capacity */ max_rows_per_group,
                /* data_capacity */ 64 * 1024,
            ),
            atp_address_line_present: NullBufferBuilder::new(max_rows_per_group),
            atp_address_line_texts: StringBuilder::with_capacity(
                /* item_capacity */ max_rows_per_group,
                /* data_capacity */ 32 * 1024,
            ),
            atp_address_line_unparsed: ListBuilder::new(UInt32Builder::new()).with_field(
                Field::new("item", DataType::UInt32, /* nullable */ false),
            ),

            // Most ATP geometries are points, which need 21 bytes in WKB encoding.
            atp_geometries: BinaryBuilder::with_capacity(
                /* item_capacity */ max_rows_per_group,
                /* data_capacity */ max_rows_per_group * 21,
            ),
            atp_geometry_tally: GeometryTally::default(),

            osm_present: NullBufferBuilder::new(max_rows_per_group),
            // TODO: Use dictionary instead of string for osm_types?
            osm_types: StringBuilder::with_capacity(
                /* item_capacity */
                max_rows_per_group,
                /* data_capacity */ 1024,
            ),
            osm_ids: UInt64Builder::with_capacity(max_rows_per_group),
            osm_tags: Self::new_key_value_map_builder(max_rows_per_group),
            osm_modified_timestamps: Self::new_timestamp_builder(max_rows_per_group),
            osm_modified_versions: UInt32Builder::with_capacity(max_rows_per_group),
            osm_way_members: ListBuilder::new(UInt64Builder::new()).with_field(Field::new(
                "item",
                DataType::UInt64,
                /* nullable */ false,
            )),
            osm_relation_members: ListBuilder::new(Self::new_relation_member_struct_builder())
                .with_field(Field::new(
                    "item",
                    DataType::Struct(schema::relation_member_fields()),
                    /* nullable */ false,
                )),

            // Many OSM geometries are points, which need 21 bytes in WKB encoding.
            osm_geometries: BinaryBuilder::with_capacity(
                /* item_capacity */ max_rows_per_group,
                /* data_capacity */ max_rows_per_group * 21,
            ),
            osm_geometry_tally: GeometryTally::default(),

            match_relations: StringBuilder::with_capacity(max_rows_per_group, 1024),
            match_scores: Float32Builder::with_capacity(max_rows_per_group),
            match_rules: StringBuilder::with_capacity(max_rows_per_group, 1024),
            match_rule_lists: list_of_strings(),
            match_distances: Float32Builder::with_capacity(max_rows_per_group),
            match_agreeing: list_of_strings(),
            match_disagreeing: list_of_strings(),
            match_local_shares: Float32Builder::with_capacity(max_rows_per_group),
            match_positions: StringBuilder::with_capacity(max_rows_per_group, 0),
            match_position_shifts: Float32Builder::with_capacity(max_rows_per_group),
            match_similar: ListBuilder::new(StructBuilder::new(
                schema::similar_fields(),
                vec![
                    Box::new(StringBuilder::new()),  // type
                    Box::new(UInt64Builder::new()),  // id
                    Box::new(Float32Builder::new()), // distance_m
                    Box::new(StringBuilder::new()),  // by
                ],
            ))
            .with_field(Field::new(
                "item",
                DataType::Struct(schema::similar_fields()),
                /* nullable */ false,
            )),

            importance: Float32Builder::with_capacity(max_rows_per_group),

            address_present: NullBufferBuilder::new(max_rows_per_group),
            address_tags: Self::new_key_value_map_builder(max_rows_per_group),
            context_present: NullBufferBuilder::new(max_rows_per_group),
            context_country: RegionBuilder::new(max_rows_per_group),
            context_state: StateBuilder::new(max_rows_per_group),
            context_city: LocalityBuilder::new(max_rows_per_group),
            context_neighbourhood: LocalityBuilder::new(max_rows_per_group),
            context_postcode: PostcodeBuilder::new(max_rows_per_group),
            context_official_languages: list_of_strings(),
            context_claims: ClaimsBuilder::new(max_rows_per_group),
            warnings: crate::pipeline::warning::list_builder(),
        })
    }

    fn column_path(name: &str) -> ColumnPath {
        let parts: Vec<String> = name.split('.').map(String::from).collect();
        ColumnPath::from(parts)
    }

    /// Appends `atp.address_line`: null without a `line`, else its
    /// text and which parts of it weren't understood, given the row's
    /// `address`; see [unparsed_runs].
    fn append_address_line(&mut self, line: Option<&str>, address: Option<&Address>) {
        match line {
            Some(line) => {
                self.atp_address_line_present.append_non_null();
                self.atp_address_line_texts.append_value(line);
                let runs = unparsed_runs(line, address);
                self.atp_address_line_unparsed.values().append_slice(&runs);
            }
            None => {
                self.atp_address_line_present.append_null();
                // Non-null fields, masked by the null of `address_line`.
                self.atp_address_line_texts.append_value("");
            }
        }
        self.atp_address_line_unparsed.append(true);
    }

    /// Appends `address.context`: null without a context, and in it
    /// `country`, `state`, `city`, `neighbourhood` and `postcode` null
    /// if unknown, and `official_languages` empty.
    fn append_context(&mut self, context: Option<&AddressContext>) -> Result<()> {
        self.context_present.append(context.is_some());
        self.context_country
            .append(context.and_then(|c| c.country.as_ref()));
        self.context_state
            .append(context.and_then(|c| c.state.as_ref()))?;
        self.context_city
            .append(context.and_then(|c| c.city.as_ref()))?;
        self.context_neighbourhood
            .append(context.and_then(|c| c.neighbourhood.as_ref()))?;
        self.context_postcode
            .append(context.and_then(|c| c.postcode.as_ref()));
        for language in context.map_or(&[][..], |c| c.official_languages.as_slice()) {
            self.context_official_languages
                .values()
                .append_value(language);
        }
        self.context_official_languages.append(true);
        self.context_claims
            .append(context.map_or(&[][..], |c| c.claims.as_slice()))?;
        Ok(())
    }

    fn new_key_value_map_builder(capacity: usize) -> MapBuilder<StringBuilder, StringBuilder> {
        MapBuilder::with_capacity(
            Some(MapFieldNames {
                entry: String::from("key_value"),
                key: String::from("key"),
                value: String::from("value"),
            }),
            StringBuilder::with_capacity(
                /* item_capacity */ capacity, /* data_capacity */ capacity,
            ),
            StringBuilder::with_capacity(
                /* item_capacity */ capacity, /* data_capacity */ capacity,
            ),
            capacity,
        )
        // MapBuilder defaults to a nullable "value" field; nothing here
        // ever actually appends a null value (see `write()` below), so
        // this matches that in the schema too, matching alltheplaces.parquet's
        // "tags" column (see places/writer.rs), which was already
        // non-nullable there.
        .with_values_field(Field::new(
            "value",
            DataType::Utf8,
            /* nullable */ false,
        ))
    }

    fn new_timestamp_builder(capacity: usize) -> TimestampMillisecondBuilder {
        TimestampMillisecondBuilder::with_capacity(capacity).with_timezone("UTC")
    }

    fn new_relation_member_struct_builder() -> StructBuilder {
        StructBuilder::new(
            schema::relation_member_fields(),
            vec![
                Box::new(StringBuilder::new()), // type
                Box::new(UInt64Builder::new()), // id
                Box::new(StringBuilder::new()), // role
            ],
        )
    }

    /// Appends `row`, whose published `importance` (see
    /// `pipeline::importance`) is `importance`.
    pub fn write(&mut self, row: ParquetRow, importance: f32) -> Result<()> {
        let row_s2_cell_id = row.s2_cell_id.get();
        assert!(row_s2_cell_id >= self.last_s2_cell_id);
        self.last_s2_cell_id = row_s2_cell_id;
        if self.rows_in_group >= self.max_rows_per_group {
            self.write_row_group()?;
        }

        if let Some(atp_spider) = row.atp_spider {
            self.atp_present.append_non_null();
            let address_line = address_line(&row.atp_tags);
            self.append_address_line(address_line, row.address.as_ref());
            for (key, value) in row.atp_tags.iter() {
                if is_carried_address_line(key, value, address_line) {
                    continue;
                }
                self.atp_tags.keys().append_value(key);
                self.atp_tags.values().append_value(value);
            }
            self.atp_tags.append(true)?;
            self.atp_fetched_timestamps.append_value(
                row.atp_fetched
                    .expect("atp_fetched")
                    .unix_timestamp_millis(),
            );
            self.atp_geometries.append_value(&row.atp_shape_wkb);
            // ATP doesn't have stable feature IDs (unlike OSM), so the
            // spider is the best clue we can log if this geometry turns
            // out to be the largest one written -- borrow it for that
            // before handing it to `append_value` below.
            self.atp_geometry_tally
                .record(&row.atp_shape_wkb, || atp_spider.clone());
            self.atp_fetched_spiders.append_value(atp_spider);
            self.atp_fetched_source_uris
                .append_option(row.atp_source_uri.as_deref());
        } else {
            self.atp_present.append_null();
            self.atp_tags.append(false)?;
            self.atp_fetched_timestamps.append_value(0);
            self.atp_fetched_spiders.append_value("");
            self.atp_fetched_source_uris.append_null();
            self.append_address_line(None, None);
            self.atp_geometries.append_null();
        }

        if let Some(osm_id) = row.osm_id {
            self.osm_present.append_non_null();
            let (osm_member_type, osm_plain_id) = decode_feature_id(osm_id.get())
                .unwrap_or_else(|| panic!("osm_id {} with unexpected last digit", osm_id.get()));
            let osm_type = osm_type_str(osm_member_type);
            self.osm_types.append_value(osm_type);
            self.osm_ids.append_value(osm_plain_id);

            for (key, value) in row.osm_tags.iter() {
                self.osm_tags.keys().append_value(key);
                self.osm_tags.values().append_value(value);
            }
            self.osm_tags.append(true)?;

            self.osm_modified_timestamps.append_value(
                row.osm_modified_timestamp
                    .expect("osm_modified_timestamp")
                    .unix_timestamp_millis(),
            );
            self.osm_modified_versions.append_value(
                row.osm_modified_version
                    .expect("osm_modified_version")
                    .get(),
            );

            match row.osm_way_members {
                Some(way_members) => {
                    for node_id in way_members {
                        self.osm_way_members.values().append_value(node_id);
                    }
                    self.osm_way_members.append(true);
                }
                None => self.osm_way_members.append(false),
            }

            match row.osm_relation_members {
                Some(relation_members) => {
                    for (member_type, member_id, role) in relation_members {
                        let member_builder = self.osm_relation_members.values();
                        member_builder
                            .field_builder::<StringBuilder>(0)
                            .expect("type field builder")
                            .append_value(member_type);
                        member_builder
                            .field_builder::<UInt64Builder>(1)
                            .expect("id field builder")
                            .append_value(member_id);
                        let role_builder = member_builder
                            .field_builder::<StringBuilder>(2)
                            .expect("role field builder");
                        // OSM itself only has an empty string for "no
                        // role", not a separate null concept -- but the
                        // public schema draws that distinction, so an
                        // empty role becomes an actual null here.
                        if role.is_empty() {
                            role_builder.append_null();
                        } else {
                            role_builder.append_value(role);
                        }
                        member_builder.append(true);
                    }
                    self.osm_relation_members.append(true);
                }
                None => self.osm_relation_members.append(false),
            }

            self.osm_geometries.append_value(&row.osm_shape_wkb);
            self.osm_geometry_tally
                .record(&row.osm_shape_wkb, || format!("{osm_type}/{osm_plain_id}"));
        } else {
            self.osm_present.append_null();
            self.osm_types.append_value("");
            self.osm_ids.append_value(0);
            self.osm_tags.append(false)?;
            self.osm_modified_timestamps.append_value(0);
            self.osm_modified_versions.append_value(0);
            self.osm_way_members.append(false);
            self.osm_relation_members.append(false);
            self.osm_geometries.append_null();
        }

        self.match_relations
            .append_value(row.matching.relation.as_str());
        self.match_scores.append_option(row.matching.score);
        self.match_rules.append_option(row.matching.rule);
        for rule in row.matching.rules {
            self.match_rule_lists.values().append_value(rule);
        }
        self.match_rule_lists.append(true);
        self.match_distances.append_option(row.distance_m);
        for tag in row.agreeing {
            self.match_agreeing.values().append_value(tag);
        }
        self.match_agreeing.append(true);
        for tag in row.disagreeing {
            self.match_disagreeing.values().append_value(tag);
        }
        self.match_disagreeing.append(true);
        self.match_local_shares
            .append_option(row.matching.local_share);
        self.match_positions
            .append_option(row.matching.position.as_deref());
        self.match_position_shifts
            .append_option(row.matching.position_shift_deg);
        append_similar(&mut self.match_similar, &row.matching.similar);

        self.importance.append_value(importance);

        // An address with only a context has no tags.
        match (row.address, &row.address_context) {
            (Some(address), _) => {
                self.address_present.append_non_null();
                for (key, value) in &address.tags {
                    self.address_tags.keys().append_value(key);
                    self.address_tags.values().append_value(value);
                }
                self.address_tags.append(true)?;
            }
            (None, Some(_)) => {
                self.address_present.append_non_null();
                self.address_tags.append(true)?;
            }
            (None, None) => {
                self.address_present.append_null();
                self.address_tags.append(false)?;
            }
        }
        self.append_context(row.address_context.as_ref())?;

        crate::pipeline::warning::append(&mut self.warnings, &row.warnings);

        self.rows_in_group += 1;
        Ok(())
    }

    pub fn close(mut self) -> Result<()> {
        if self.rows_in_group > 0 {
            self.write_row_group()?;
        }

        self.atp_geometry_tally.log(
            module_path!(),
            "conflate.write: atp_geometry geometry types",
        );
        self.osm_geometry_tally.log(
            module_path!(),
            "conflate.write: osm_geometry geometry types",
        );

        // Both of this file's key-value metadata entries are set here,
        // uniformly, via `append_key_value_metadata` -- rather than
        // `provenance_bom` going through `WriterProperties` up front and
        // only `geo` being added here -- even though `provenance_bom`
        // itself is known before the first row is written. `geo` has to
        // be added late regardless (see `GEO_METADATA_KEY`: its
        // `geometry_types` isn't known until every row has been
        // written), so setting both the same way keeps there from being
        // two different places in this file where output metadata gets
        // set, which would otherwise force a reader to know which one
        // applies to which key.
        self.writer.append_key_value_metadata(KeyValue::new(
            PROVENANCE_KEY.to_string(),
            self.provenance_bom.clone(),
        ));
        self.writer.append_key_value_metadata(KeyValue::new(
            GEO_METADATA_KEY.to_string(),
            self.geo_metadata_json(),
        ));
        self.writer.close()?;
        std::fs::rename(self.tmp_path, self.path)?;
        Ok(())
    }

    /// Builds this file's [GeoParquet `geo`
    /// metadata](https://github.com/opengeospatial/geoparquet/blob/v2.0.0-rc.1/format-specs/geoparquet.md#metadata),
    /// naming `osm_geometry` as the `primary_column` -- OpenStreetMap is
    /// the dataset a reader is actually meant to correct, so it's the
    /// more natural default geometry for a GeoParquet-aware tool to
    /// display. `crs` is deliberately omitted on both columns: it
    /// defaults to OGC:CRS84 per spec, which is the same CRS
    /// `new_geo_field` requests for the columns' native Parquet
    /// `GEOGRAPHY` logical type -- so the two stay consistent (both
    /// resolving to OGC:CRS84) without having to spell out a PROJJSON
    /// object here.
    ///
    /// (`parquet-tools meta`/DuckDB show the native logical type's own
    /// `crs`/`algorithm` sub-fields as unset, which looked like a
    /// `parquet`-rs bug at first glance -- but it isn't: per
    /// `parquet::arrow::schema::extension::logical_type_for_binary`
    /// (`parquet` 59.2), a lon/lat CRS and `Spherical` edges are each
    /// canonicalized to `None` *because* those are themselves the
    /// Parquet spec's own defaults for `GEOGRAPHY` -- the same
    /// omit-if-default encoding GeoParquet's own `geo` metadata uses
    /// for `crs`. Confirmed with an isolated repro against plain
    /// `arrow`/`parquet`/`parquet-geospatial`, independent of this
    /// pipeline, before concluding that -- no bug to report upstream.)
    fn geo_metadata_json(&self) -> String {
        let column_metadata = |tally: &GeometryTally| {
            json!({
                "encoding": "WKB",
                "geometry_types": tally.geoparquet_types(),
                "edges": "spherical",
            })
        };
        json!({
            "version": "2.0.0",
            "primary_column": "osm_geometry",
            "columns": {
                "osm_geometry": column_metadata(&self.osm_geometry_tally),
                "atp_geometry": column_metadata(&self.atp_geometry_tally),
            },
        })
        .to_string()
    }

    fn write_row_group(&mut self) -> Result<()> {
        let atp_fields = match self.schema.field_with_name("atp")?.data_type() {
            DataType::Struct(fields) => fields,
            _ => panic!("field \"atp\" must be DataType::Struct"),
        };

        let atp_fetched_fields = match atp_fields
            .iter()
            .find(|f| f.name() == "fetched")
            .expect("atp.fetched field")
            .data_type()
        {
            DataType::Struct(fields) => fields.clone(),
            _ => panic!("field \"atp.fetched\" must be DataType::Struct"),
        };
        let atp_fetched_struct = StructArray::new(
            atp_fetched_fields,
            vec![
                Arc::new(self.atp_fetched_timestamps.finish()) as ArrayRef,
                Arc::new(self.atp_fetched_spiders.finish()) as ArrayRef,
                Arc::new(self.atp_fetched_source_uris.finish()) as ArrayRef,
            ],
            None, // atp.fetched is never null when atp itself is present
        );

        let address_line_fields = match atp_fields
            .iter()
            .find(|f| f.name() == "address_line")
            .expect("atp.address_line field")
            .data_type()
        {
            DataType::Struct(fields) => fields.clone(),
            _ => panic!("field \"atp.address_line\" must be DataType::Struct"),
        };
        let address_line_struct = StructArray::try_new(
            address_line_fields,
            vec![
                Arc::new(self.atp_address_line_texts.finish()) as ArrayRef,
                Arc::new(self.atp_address_line_unparsed.finish()) as ArrayRef,
            ],
            self.atp_address_line_present.finish(),
        )?;

        let atp_struct = StructArray::try_new(
            atp_fields.clone(),
            vec![
                Arc::new(self.atp_tags.finish()) as ArrayRef,
                Arc::new(atp_fetched_struct) as ArrayRef,
                Arc::new(address_line_struct) as ArrayRef,
            ],
            self.atp_present.finish(),
        )?;
        // Top-level, not nested inside `atp_struct` -- GeoParquet
        // requires geometry columns to live at the schema root (see
        // `GEO_METADATA_KEY`'s doc comment). Its own null buffer
        // already mirrors "ATP present on this row" -- `write()` calls
        // `append_null()`/`append_value()` on this builder in lockstep
        // with `atp_present` above, so no null buffer needs to be
        // shared between the two.
        let atp_geometry = self.atp_geometries.finish();

        let osm_fields = match self.schema.field_with_name("osm")?.data_type() {
            DataType::Struct(fields) => fields,
            _ => panic!("field \"osm\" must be DataType::Struct"),
        };

        let modified_fields = match osm_fields
            .iter()
            .find(|f| f.name() == "modified")
            .expect("osm.modified field")
            .data_type()
        {
            DataType::Struct(fields) => fields.clone(),
            _ => panic!("field \"osm.modified\" must be DataType::Struct"),
        };
        let modified_struct = StructArray::new(
            modified_fields,
            vec![
                Arc::new(self.osm_modified_timestamps.finish()) as ArrayRef,
                Arc::new(self.osm_modified_versions.finish()) as ArrayRef,
            ],
            None, // osm.modified is never null when osm itself is present
        );

        let osm_struct = StructArray::try_new(
            osm_fields.clone(),
            vec![
                Arc::new(self.osm_types.finish()) as ArrayRef,
                Arc::new(self.osm_ids.finish()) as ArrayRef,
                Arc::new(self.osm_tags.finish()) as ArrayRef,
                Arc::new(modified_struct) as ArrayRef,
                Arc::new(self.osm_way_members.finish()) as ArrayRef,
                Arc::new(self.osm_relation_members.finish()) as ArrayRef,
            ],
            self.osm_present.finish(),
        )?;
        // See `atp_geometry` above.
        let osm_geometry = self.osm_geometries.finish();

        let match_fields = match self.schema.field_with_name("match")?.data_type() {
            DataType::Struct(fields) => fields,
            _ => panic!("field \"match\" must be DataType::Struct"),
        };
        let evidence_fields = match match_fields
            .iter()
            .find(|f| f.name() == "evidence")
            .expect("match.evidence field")
            .data_type()
        {
            DataType::Struct(fields) => fields.clone(),
            _ => panic!("field \"match.evidence\" must be DataType::Struct"),
        };
        let evidence_struct = StructArray::try_new(
            evidence_fields,
            vec![
                Arc::new(self.match_rules.finish()) as ArrayRef,
                Arc::new(self.match_rule_lists.finish()) as ArrayRef,
                Arc::new(self.match_distances.finish()) as ArrayRef,
                Arc::new(self.match_agreeing.finish()) as ArrayRef,
                Arc::new(self.match_disagreeing.finish()) as ArrayRef,
                Arc::new(self.match_local_shares.finish()) as ArrayRef,
                Arc::new(self.match_positions.finish()) as ArrayRef,
                Arc::new(self.match_position_shifts.finish()) as ArrayRef,
                Arc::new(self.match_similar.finish()) as ArrayRef,
            ],
            None,
        )?;
        let match_struct = StructArray::try_new(
            match_fields.clone(),
            vec![
                Arc::new(self.match_relations.finish()) as ArrayRef,
                Arc::new(self.match_scores.finish()) as ArrayRef,
                Arc::new(evidence_struct) as ArrayRef,
            ],
            None,
        )?;

        let address_fields = match self.schema.field_with_name("address")?.data_type() {
            DataType::Struct(fields) => fields,
            _ => panic!("field \"address\" must be DataType::Struct"),
        };
        let context_fields = match address_fields.find("context") {
            Some((_, field)) => match field.data_type() {
                DataType::Struct(fields) => fields,
                _ => panic!("field \"address.context\" must be DataType::Struct"),
            },
            None => panic!("field \"address\" must have \"context\""),
        };
        let child_fields = |name: &str| match context_fields.find(name) {
            Some((_, field)) => match field.data_type() {
                DataType::Struct(fields) => fields.clone(),
                _ => panic!("field \"address.context.{name}\" must be DataType::Struct"),
            },
            None => panic!("field \"address.context\" must have \"{name}\""),
        };
        let country_struct = self.context_country.finish(child_fields("country"))?;
        let state_struct = self.context_state.finish(child_fields("state"))?;
        let city_struct = self.context_city.finish(child_fields("city"))?;
        let neighbourhood_struct = self
            .context_neighbourhood
            .finish(child_fields("neighbourhood"))?;
        let context_struct = StructArray::try_new(
            context_fields.clone(),
            vec![
                Arc::new(country_struct) as ArrayRef,
                Arc::new(state_struct) as ArrayRef,
                Arc::new(city_struct) as ArrayRef,
                Arc::new(neighbourhood_struct) as ArrayRef,
                Arc::new(self.context_postcode.finish(child_fields("postcode"))?) as ArrayRef,
                Arc::new(self.context_official_languages.finish()) as ArrayRef,
                Arc::new(self.context_claims.finish(context_fields.find("claims"))?) as ArrayRef,
            ],
            self.context_present.finish(),
        )?;
        let address_struct = StructArray::try_new(
            address_fields.clone(),
            vec![
                Arc::new(self.address_tags.finish()) as ArrayRef,
                Arc::new(context_struct) as ArrayRef,
            ],
            self.address_present.finish(),
        )?;

        let batch = RecordBatch::try_new(
            self.schema.clone(),
            vec![
                Arc::new(atp_struct) as ArrayRef,
                Arc::new(atp_geometry) as ArrayRef,
                Arc::new(osm_struct) as ArrayRef,
                Arc::new(osm_geometry) as ArrayRef,
                Arc::new(match_struct) as ArrayRef,
                Arc::new(self.importance.finish()) as ArrayRef,
                Arc::new(address_struct) as ArrayRef,
                Arc::new(self.warnings.finish()) as ArrayRef,
            ],
        )?;

        self.writer.write(&batch)?;
        self.rows_in_group = 0;
        Ok(())
    }
}

/// Decodes a relation member's `Feature.id`-encoded `id` into
/// `(type, osm_id)`, as `&'static str`/`u64` -- the shape
/// `osm_relation_members` (below) needs for its `member_type` column.
/// A thin wrapper around `pipeline::osm`'s shared
/// `decode_feature_id`/`osm_type_str` (which operate on the OSM-domain
/// `RelationMemberType`, not a string), kept as its own function mainly
/// so this call site's `unwrap_or_else` panic message can say "relation
/// member id" specifically.
fn decode_member_id(id: u64) -> (&'static str, u64) {
    let (member_type, osm_id) = decode_feature_id(id)
        .unwrap_or_else(|| panic!("relation member id {id} with unexpected last digit"));
    (osm_type_str(member_type), osm_id)
}

impl ParquetRow {
    /// Builds a `ParquetRow` from a matched (or unmatched) ATP/OSM pair.
    /// An inherent function rather than a `TryFrom` impl so it can take
    /// `osm_strings`, needed to resolve an OSM `Feature`'s tag ids into
    /// actual strings.
    pub(super) fn from_conflated(
        cf: ConflatedFeature,
        osm_strings: &StringPool,
    ) -> Result<ParquetRow> {
        let atp = cf.atp;
        let osm = cf.osm;
        let score = cf.score;
        let matching = cf.matching;
        let mut warnings: Vec<Warning> = cf
            .address
            .as_ref()
            .map(|a| a.warnings.clone())
            .unwrap_or_default();
        warnings.extend(super::warning::position_warnings(atp.as_ref(), &matching));
        if let Some(context) = &cf.address_context
            && !context.claims.is_empty()
        {
            let codes = context.claims.iter().map(|c| c.country.code.clone());
            warnings.push(Warning::new(DISPUTED_AREA, codes.collect()));
        }

        let mut distance_m = None;
        let mut agreeing = Vec::new();
        let mut disagreeing = Vec::new();
        if let (Some(atp), Some(feature)) = (&atp, &osm) {
            let candidate = OsmCandidate {
                feature,
                strings: osm_strings,
            };
            if let Result::Ok(osm_geometry) = candidate.geometry() {
                distance_m =
                    super::evidence::distance_meters(&atp.shape(), &osm_geometry).map(|d| d as f32);
            }
            agreeing = super::evidence::agreeing(
                atp.tags.iter().map(|(k, v)| (k.as_str(), v.as_str())),
                candidate.tags(),
                Some({
                    let ll = s2::latlng::LatLng::from(s2::cellid::CellID(atp.s2_cell_id));
                    (ll.lng.deg(), ll.lat.deg())
                }),
            );
            disagreeing = super::evidence::disagreeing(
                atp.tags.iter().map(|(k, v)| (k.as_str(), v.as_str())),
                candidate.tags(),
                &agreeing,
            );
        }

        // Internal sort key: the OSM element's centroid, else the ATP
        // position. Sorting by the OSM position first keeps all rows
        // of one OSM element next to each other, so that the sources
        // of an edit get consecutive `fid`s (#1317). Both positions
        // come for free: `OsmFeatureIndex` stores the centroid it
        // computed for its own sort with each feature, and a `Place`
        // carries its cell. A feature with no centroid (0) falls back
        // to the ATP position.
        let osm_s2_cell_id = osm.as_ref().map_or(0, |f| f.centroid_s2_cell_id);
        let s2_cell_id = if osm_s2_cell_id != 0 {
            osm_s2_cell_id
        } else if let Some(ref atp) = atp {
            atp.s2_cell_id
        } else if let Some(ref feature) = osm {
            let (osm_type, osm_id) = decode_member_id(feature.id);
            anyhow::bail!("OSM feature {osm_type}/{osm_id} geometry has no centroid")
        } else {
            anyhow::bail!("ConflatedRow must not have atp and osm both None")
        };
        let Some(s2_cell_id) = NonZeroU64::new(s2_cell_id) else {
            anyhow::bail!("s2_cell_id must not be zero");
        };

        let atp_spider;
        let atp_fetched;
        let atp_source_uri;
        let atp_shape_wkb;
        let atp_tags;
        if let Some(atp) = atp {
            atp_shape_wkb = crate::geometry::encode_wkb(&atp.shape());
            atp_spider = Some(atp.spider);
            atp_fetched = Some(atp.fetched);
            atp_source_uri = atp.source_uri;
            atp_tags = atp.tags;
        } else {
            atp_shape_wkb = Vec::with_capacity(0);
            atp_spider = None;
            atp_fetched = None;
            atp_source_uri = None;
            atp_tags = Vec::with_capacity(0);
        };

        let osm_id;
        let osm_modified_timestamp;
        let osm_modified_version;
        let osm_way_members;
        let osm_relation_members;
        let osm_shape_wkb;
        let osm_tags;
        if let Some(feature) = osm {
            osm_id = NonZeroU64::new(feature.id);
            osm_modified_timestamp = Some(
                UtcTimestamp::from_unix_timestamp_millis(i64::try_from(feature.timestamp)?)
                    .with_context(|| {
                        // feature.id is Feature.id-encoded (see
                        // encode_feature_id) -- printing it raw is
                        // useless for tracking an anomaly down by hand
                        // (see #749, where this cost real time). Decode
                        // it back to what actually shows up on
                        // openstreetmap.org.
                        let (osm_type, osm_id) = decode_member_id(feature.id);
                        format!(
                            "OSM feature {osm_type}/{osm_id} has an out-of-range timestamp {}",
                            feature.timestamp
                        )
                    })?,
            );
            osm_modified_version = NonZeroU32::new(feature.version);
            osm_tags = feature
                .tags
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[k, v]| {
                    (
                        osm_strings.get(*k as usize).to_owned(),
                        osm_strings.get(*v as usize).to_owned(),
                    )
                })
                .collect();

            let (feature_type, _) = decode_feature_id(feature.id)
                .unwrap_or_else(|| panic!("feature id {} with unexpected last digit", feature.id));
            osm_way_members =
                (feature_type == RelationMemberType::Way).then(|| feature.way_members.clone());
            osm_relation_members = (feature_type == RelationMemberType::Relation).then(|| {
                feature
                    .relation_members
                    .iter()
                    .map(|m| {
                        let (member_type, member_id) = decode_member_id(m.id);
                        let role = osm_strings.get(m.role as usize).to_owned();
                        (member_type.to_owned(), member_id, role)
                    })
                    .collect()
            });

            // Already valid OGC Simple Features WKB -- no reconstruction
            // from a synthetic point needed, unlike the old Place path.
            osm_shape_wkb = feature.geometry_wkb;
        } else {
            osm_id = None;
            osm_modified_timestamp = None;
            osm_modified_version = None;
            osm_way_members = None;
            osm_relation_members = None;
            osm_shape_wkb = Vec::with_capacity(0);
            osm_tags = Vec::with_capacity(0);
        };

        Ok(ParquetRow {
            s2_cell_id,
            atp_spider,
            atp_fetched,
            atp_source_uri,
            atp_tags,
            atp_shape_wkb,
            osm_id,
            osm_modified_timestamp,
            osm_modified_version,
            osm_tags,
            osm_way_members,
            osm_relation_members,
            osm_shape_wkb,
            score,
            matching,
            distance_m,
            agreeing,
            disagreeing,
            warnings,
            address: cf.address,
            address_context: cf.address_context,
        })
    }

    pub(super) fn score(&self) -> f32 {
        self.score
    }
}

impl Ord for ParquetRow {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.s2_cell_id
            .cmp(&other.s2_cell_id)
            // We do not need to look at other OSM properties since OSM IDs are unique.
            .then(self.osm_id.cmp(&other.osm_id))
            .then(self.atp_spider.cmp(&other.atp_spider))
            .then(self.atp_tags.cmp(&other.atp_tags))
            // Final tie-break so the sort is a total order and the
            // output file is byte-reproducible: without it, two ATP
            // features at the same S2 cell with the same spider and tags
            // (e.g. a source that lists a place twice) would order
            // however the parallel producer and external merge happened
            // to interleave them. The geometry bytes settle any such
            // pair; anything still equal after this is a genuine
            // duplicate row and identical on disk either way.
            .then(self.atp_shape_wkb.cmp(&other.atp_shape_wkb))
            .then(self.osm_shape_wkb.cmp(&other.osm_shape_wkb))
    }
}

impl PartialOrd for ParquetRow {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for ParquetRow {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == std::cmp::Ordering::Equal
    }
}

impl Eq for ParquetRow {}

mod schema {
    use arrow_schema::{DataType, Field, Fields, Schema, TimeUnit};
    use parquet_geospatial::{WkbEdges, WkbMetadata, WkbType};

    const NOT_NULLABLE: bool = false;
    const NULLABLE: bool = true;
    const UNSORTED: bool = false;

    pub fn build_schema() -> Schema {
        let fetched = Field::new_struct(
            "fetched",
            vec![
                new_timestamp_field("timestamp", NOT_NULLABLE),
                Field::new("spider", DataType::Utf8, NOT_NULLABLE),
                Field::new("source_uri", DataType::Utf8, NULLABLE),
            ],
            NOT_NULLABLE,
        );

        // The one-line address that AllThePlaces gave, if any, and the
        // parts of it that went into no tag of `address`, as run
        // lengths; see `conflate::address`.
        let address_line = Field::new_struct(
            "address_line",
            vec![
                Field::new("text", DataType::Utf8, NOT_NULLABLE),
                Field::new_list(
                    "unparsed",
                    Field::new("item", DataType::UInt32, NOT_NULLABLE),
                    NOT_NULLABLE,
                ),
            ],
            NULLABLE,
        );

        let atp = Field::new_struct(
            "atp",
            vec![new_key_value_field("tags"), fetched, address_line],
            NULLABLE,
        );

        // Top-level, not nested inside `atp`/`osm` -- GeoParquet
        // requires geometry columns to live at the schema root (a
        // geometry MUST NOT be a group field or nested in a group).
        // Nullable, mirroring `atp`/`osm`'s own nullability: a row with
        // no OSM match leaves `osm_geometry` null, and vice versa.
        let atp_geometry = new_geo_field("atp_geometry", NULLABLE);

        let modified = Field::new_struct(
            "modified",
            vec![
                new_timestamp_field("timestamp", NOT_NULLABLE),
                Field::new("version", DataType::UInt32, NOT_NULLABLE),
            ],
            NOT_NULLABLE,
        );

        let osm = Field::new_struct(
            "osm",
            vec![
                Field::new("type", DataType::Utf8, NOT_NULLABLE),
                Field::new("id", DataType::UInt64, NOT_NULLABLE),
                new_key_value_field("tags"),
                modified,
                Field::new_list(
                    "way_members",
                    Field::new("item", DataType::UInt64, NOT_NULLABLE),
                    NULLABLE,
                ),
                Field::new_list(
                    "relation_members",
                    Field::new(
                        "item",
                        DataType::Struct(relation_member_fields()),
                        NOT_NULLABLE,
                    ),
                    NULLABLE,
                ),
            ],
            NULLABLE,
        );
        let osm_geometry = new_geo_field("osm_geometry", NULLABLE);

        // How much this feature matters to map users, from 0.0 to 1.0;
        // see `pipeline::importance`.
        let importance = Field::new("importance", DataType::Float32, NOT_NULLABLE);

        // What conflate decided about the row, and why; see
        // `conflate::writer::MatchInfo`.
        let evidence = Field::new_struct(
            "evidence",
            vec![
                Field::new("rule", DataType::Utf8, NULLABLE),
                Field::new_list(
                    "rules",
                    Field::new("item", DataType::Utf8, NOT_NULLABLE),
                    NOT_NULLABLE,
                ),
                Field::new("distance_m", DataType::Float32, NULLABLE),
                Field::new_list(
                    "agreeing_tags",
                    Field::new("item", DataType::Utf8, NOT_NULLABLE),
                    NOT_NULLABLE,
                ),
                Field::new_list(
                    "disagreeing_tags",
                    Field::new("item", DataType::Utf8, NOT_NULLABLE),
                    NOT_NULLABLE,
                ),
                Field::new("local_share", DataType::Float32, NULLABLE),
                Field::new("position", DataType::Utf8, NULLABLE),
                Field::new("position_shift_deg", DataType::Float32, NULLABLE),
                Field::new_list(
                    "similar_osm",
                    Field::new("item", DataType::Struct(similar_fields()), NOT_NULLABLE),
                    NULLABLE,
                ),
            ],
            NOT_NULLABLE,
        );
        let matching = Field::new_struct(
            "match",
            vec![
                Field::new("relation", DataType::Utf8, NOT_NULLABLE),
                Field::new("score", DataType::Float32, NULLABLE),
                evidence,
            ],
            NOT_NULLABLE,
        );

        // The street and house number of the ATP feature, as OSM would
        // tag them; empty unless OSM confirmed the street. The one-line
        // address they came from is in `atp.address_line`. See
        // `conflate::address`.
        // `context` is what a formatter needs besides, looked up at the
        // feature's location: the country and the state, by ISO 3166
        // code and Wikidata item, the city, the neighbourhood, the
        // postcode and the official languages. See `conflate::address_context`.
        // `address` is null if there is neither.
        let country = Field::new_struct(
            "country",
            vec![
                Field::new("code", DataType::Utf8, NOT_NULLABLE),
                Field::new("wikidata_id", DataType::Utf8, NULLABLE),
                Field::new("near_border", DataType::Boolean, NOT_NULLABLE),
            ],
            NULLABLE,
        );
        // A few states have no ISO 3166-2 code. `names` are those of its
        // boundary in the state's official languages, by BCP 47
        // language tag. `osm_tag` is how OSM tags
        // the state, if `conflate::state_table` says.
        let state = Field::new_struct(
            "state",
            vec![
                Field::new("code", DataType::Utf8, NULLABLE),
                Field::new("wikidata_id", DataType::Utf8, NULLABLE),
                Field::new("near_border", DataType::Boolean, NOT_NULLABLE),
                new_key_value_field("names"),
                Field::new_struct("osm_tag", super::osm_tag_fields(), NULLABLE),
            ],
            NULLABLE,
        );
        // The unit that OSM's features name in `addr:city`, with its
        // names by BCP 47 language tag, and `osm_tag`, how OSM spells
        // it there, if learned. See `conflate::address_context`.
        // `neighbourhood` is the same, in the countries whose addresses
        // name one, with the key that OSM uses there in `osm_tag`.
        let locality = |name: &str| {
            Field::new_struct(
                name,
                vec![
                    Field::new("wikidata_id", DataType::Utf8, NULLABLE),
                    new_key_value_field("names"),
                    Field::new_struct("osm_tag", super::locality_osm_tag_fields(), NULLABLE),
                ],
                NULLABLE,
            )
        };
        // The official languages at the location, as BCP 47 tags, the
        // most widely used first. See
        // `conflate::address_context::official_languages`.
        let official_languages = Field::new_list(
            "official_languages",
            Field::new("item", DataType::Utf8, NOT_NULLABLE),
            NOT_NULLABLE,
        );
        let context = Field::new_struct(
            "context",
            vec![
                country.clone(),
                state.clone(),
                locality("city"),
                locality("neighbourhood"),
                // `osm_tag` as for the state: `value` as OSM writes it in
                // `addr:postcode`, where OSM's features around agree on
                // it, and whether OSM's addresses in the country usually
                // have the tag. See `conflate::postcodes`.
                Field::new_struct(
                    "postcode",
                    vec![Field::new_struct(
                        "osm_tag",
                        super::postcode_osm_tag_fields(),
                        NOT_NULLABLE,
                    )],
                    NULLABLE,
                ),
                official_languages.clone(),
                // Where OSM records several countries' claims, the
                // context under each. See
                // `conflate::address_context::AddressContext::with_claims`.
                Field::new_list(
                    "claims",
                    Field::new_struct(
                        "item",
                        vec![
                            country.clone().with_nullable(NOT_NULLABLE),
                            state.clone(),
                            official_languages,
                            Field::new_list(
                                "boundaries",
                                Field::new("item", DataType::Utf8, NOT_NULLABLE),
                                NOT_NULLABLE,
                            ),
                        ],
                        NOT_NULLABLE,
                    ),
                    NOT_NULLABLE,
                ),
            ],
            NULLABLE,
        );
        let address = Field::new_struct(
            "address",
            vec![new_key_value_field("tags"), context],
            NULLABLE,
        );

        // What a human reviewer should check before taking the row's
        // data into OSM; mostly empty. See `conflate::warning`.
        let warnings = crate::pipeline::warning::list_field("warnings");

        Schema::new(vec![
            atp,
            atp_geometry,
            osm,
            osm_geometry,
            matching,
            importance,
            address,
            warnings,
        ])
    }

    /// Fields of one `osm.relation_members` list entry: the member's own
    /// `type`/`id` (same encoding as the top-level `osm.type`/`osm.id`,
    /// but describing the *member*, not the relation itself) and its
    /// `role` within the relation (e.g. "outer", "inner", or `null` if
    /// OSM gave the member no role -- OSM itself only has an empty
    /// string for that, not a null of its own, but the public schema
    /// draws the distinction).
    /// The fields of one `match.evidence.similar_osm` list entry.
    pub fn similar_fields() -> Fields {
        vec![
            Field::new("type", DataType::Utf8, NOT_NULLABLE),
            Field::new("id", DataType::UInt64, NOT_NULLABLE),
            Field::new("distance_m", DataType::Float32, NOT_NULLABLE),
            Field::new("by", DataType::Utf8, NOT_NULLABLE),
        ]
        .into()
    }

    pub fn relation_member_fields() -> Fields {
        vec![
            Field::new("type", DataType::Utf8, NOT_NULLABLE),
            Field::new("id", DataType::UInt64, NOT_NULLABLE),
            Field::new("role", DataType::Utf8, NULLABLE),
        ]
        .into()
    }

    fn new_key_value_field(name: &str) -> Field {
        Field::new_map(
            name,
            "key_value",
            Field::new("key", DataType::Utf8, NOT_NULLABLE),
            Field::new("value", DataType::Utf8, NOT_NULLABLE),
            UNSORTED,
            NOT_NULLABLE,
        )
    }

    /// `"OGC:CRS84"`, not `"EPSG:4326"`: the two describe the same
    /// datum, but `OGC:CRS84` is also GeoParquet's own default CRS when
    /// a column's `geo` metadata omits `crs` (see `geo_metadata_json`)
    /// -- using it here too means the native Parquet `GEOGRAPHY`
    /// logical type and the GeoParquet metadata agree without having to
    /// spell out a PROJJSON object in the latter.
    fn new_geo_field(name: &str, nullable: bool) -> Field {
        let metadata = WkbMetadata::new(Some("OGC:CRS84"), Some(WkbEdges::Spherical));
        Field::new(name, DataType::Binary, nullable)
            .with_extension_type(WkbType::new(Some(metadata)))
    }

    /// Millisecond, not `Second`: Parquet's TIMESTAMP logical type has
    /// no representation for a "seconds" unit at all (see
    /// `arrow_to_parquet_type` in the `parquet` crate --
    /// `DataType::Timestamp(TimeUnit::Second, _)` silently produces a
    /// bare, unannotated `INT64` column instead, not a real logical-typed
    /// timestamp). Millisecond is also the finest granularity actually
    /// worth writing: OSM's own edit timestamps never carry sub-second
    /// precision, and while AllThePlaces' `spider:collection_time` does
    /// (see `crate::utils::UtcTimestamp::unix_timestamp_millis`), nothing
    /// upstream of this pipeline promises sub-millisecond precision either.
    fn new_timestamp_field(name: &str, nullable: bool) -> Field {
        Field::new(
            name,
            DataType::Timestamp(TimeUnit::Millisecond, Some("UTC".into())),
            nullable,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{matchers::MatchMask, places::Place, tables::Feature, utils::UtcTimestamp};
    use tempfile::TempDir;

    /// A `ConflatedFeature` pairing an arbitrary `atp` placeholder (only
    /// `from_conflated`'s OSM-side handling is under test here) with one
    /// OSM feature, id-encoded as `node/687015806` (see
    /// `encode_feature_id`) with the given raw `timestamp`.
    fn conflated_node_687015806(timestamp: u64) -> ConflatedFeature {
        let atp = Place {
            s2_cell_id: 1,
            spider: String::new(),
            mask: MatchMask(0),
            tags: Vec::new(),
            shape_wkb: crate::geometry::encode_wkb(&geo::Geometry::from(geo::Point::new(0.0, 0.0))),
            fetched: UtcTimestamp(time::UtcDateTime::from_unix_timestamp(0).expect("epoch")),
            source_uri: None,
            converted_from: None,
        };
        let osm = Feature {
            id: 6_870_158_061, // node/687015806, Feature.id-encoded
            timestamp,
            ..Default::default()
        };
        ConflatedFeature {
            atp: Some(atp),
            osm: Some(osm),
            score: 0.0,
            matching: super::MatchInfo::same(1.0, "test", Rules::default()),
            address: None,
            address_context: None,
        }
    }

    /// A row whose ATP position we converted from another datum, and
    /// matched at the position corrected for a Google Maps camera
    /// center, carries both warnings.
    #[test]
    fn from_conflated_warns_about_moved_positions() {
        let dir = TempDir::new().expect("tempdir");
        let pool = new_string_pool(&dir);
        let mut cf = conflated_node_687015806(0);
        let row = ParquetRow::from_conflated(cf, &pool).expect("row");
        assert!(row.warnings.is_empty());

        cf = conflated_node_687015806(0);
        if let Some(atp) = cf.atp.as_mut() {
            atp.converted_from = Some("bd09".to_string());
        }
        cf.matching = cf.matching.at_camera_corrected(0.000_123_4);
        let row = ParquetRow::from_conflated(cf, &pool).expect("row");
        assert_eq!(
            row.warnings,
            [
                Warning::with_param("datum_converted", "bd09"),
                Warning::new(
                    "position_corrected",
                    vec!["google_camera".to_string(), "0.0001234".to_string()]
                ),
            ]
        );
        // Kept until #1323.
        assert_eq!(
            row.matching.position.as_deref(),
            Some("google_camera_coords")
        );
    }

    /// A `missing_in_osm` row of a camera spider keeps its position and
    /// warns that the place is likely further east.
    #[test]
    fn from_conflated_warns_about_suspect_positions() {
        let dir = TempDir::new().expect("tempdir");
        let pool = new_string_pool(&dir);
        let mut cf = conflated_node_687015806(0);
        cf.osm = None;
        cf.matching = super::MatchInfo::missing_in_osm().with_likely_shift(Some(0.002_211_6));
        let row = ParquetRow::from_conflated(cf, &pool).expect("row");
        assert_eq!(
            row.warnings,
            [Warning::new(
                "position_suspect",
                vec!["google_camera".to_string(), "0.0022116".to_string()]
            )]
        );
        assert_eq!(row.matching.position, None);
    }

    /// A row with only an `address.context` gets an `address` with
    /// empty tags; a row with neither gets none.
    #[test]
    fn writes_address_context() -> Result<()> {
        use super::super::address_context::LocalityTag;
        use super::super::state_table::OsmTag;
        use arrow::array::{Array, AsArray, MapArray};
        use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
        let dir = TempDir::new()?;
        let pool = new_string_pool(&dir);
        let path = dir.path().join("conflated.parquet");
        let mut writer = ParquetWriter::create(&path, 10, "{}")?;
        let mut ch = conflated_node_687015806(0);
        let region = |code: &str, wikidata_id, near_border| Region {
            code: code.to_string(),
            wikidata_id,
            near_border,
        };
        ch.address_context = Some(AddressContext {
            country: Some(region("CH", Some(39), false)),
            state: Some(State {
                code: Some("CH-ZH".to_string()),
                wikidata_id: Some(11943),
                near_border: true,
                names: vec![("de".to_string(), "Kanton Zürich".to_string())],
                osm_tag: None,
            }),
            city: Some(Locality {
                wikidata_id: Some(72),
                names: vec![
                    ("de".to_string(), "Zürich".to_string()),
                    ("fr".to_string(), "Zurich".to_string()),
                ],
                osm_tag: Some(LocalityTag {
                    key: "addr:city".to_string(),
                    value: "Zürich".to_string(),
                }),
            }),
            neighbourhood: None,
            postcode: Some(Postcode {
                value: Some("8001".to_string()),
                expected: true,
            }),
            official_languages: vec!["de-CH".to_string()],
            claims: Vec::new(),
        });
        let mut gb = conflated_node_687015806(0);
        gb.address_context = Some(AddressContext {
            country: Some(region("GB", None, false)),
            state: None,
            city: None,
            neighbourhood: None,
            postcode: None,
            official_languages: vec![],
            claims: Vec::new(),
        });
        let mut kr = conflated_node_687015806(0);
        kr.address_context = Some(AddressContext {
            country: Some(region("KR", Some(884), false)),
            state: Some(State {
                code: None,
                wikidata_id: None,
                near_border: false,
                names: vec![],
                osm_tag: Some(OsmTag {
                    key: "addr:province".to_string(),
                    value: "광주광역시".to_string(),
                    expected: true,
                }),
            }),
            city: Some(Locality {
                wikidata_id: None,
                names: vec![("und".to_string(), "광산구".to_string())],
                osm_tag: None,
            }),
            neighbourhood: Some(Locality {
                wikidata_id: Some(12345),
                names: vec![("ko".to_string(), "신가동".to_string())],
                osm_tag: Some(LocalityTag {
                    key: "addr:district".to_string(),
                    value: "신가동".to_string(),
                }),
            }),
            postcode: Some(Postcode {
                value: None,
                expected: true,
            }),
            official_languages: vec!["ko-KR".to_string()],
            claims: Vec::new(),
        });
        let mut disputed = conflated_node_687015806(0);
        disputed.address_context = Some(AddressContext {
            claims: vec![
                Claim {
                    country: region("RU", Some(159), false),
                    state: None,
                    official_languages: vec!["ru-RU".to_string()],
                    boundaries: vec!["relation/3788485".to_string()],
                },
                Claim {
                    country: region("UA", Some(212), false),
                    state: Some(State {
                        code: Some("UA-40".to_string()),
                        ..State::default()
                    }),
                    official_languages: vec!["uk-UA".to_string()],
                    boundaries: vec!["relation/1574364".to_string()],
                },
            ],
            ..AddressContext::default()
        });
        for mut cf in [ch, gb, conflated_node_687015806(0), kr, disputed] {
            cf.osm = None; // an ATP-only row
            writer.write(ParquetRow::from_conflated(cf, &pool)?, 0.5)?;
        }
        writer.close()?;

        let file = File::open(&path)?;
        let batch = ParquetRecordBatchReaderBuilder::try_new(file)?
            .build()?
            .next()
            .expect("a batch")?;
        let address = batch.column_by_name("address").expect("address");
        let address = address.as_struct();
        assert_eq!(
            (0..3).map(|i| address.is_valid(i)).collect::<Vec<_>>(),
            [true, true, false]
        );
        let tags = address.column_by_name("tags").expect("tags").as_map();
        assert_eq!((tags.value_length(0), tags.value_length(1)), (0, 0));
        let context = address.column_by_name("context").expect("context");
        let context = context.as_struct();
        assert!(context.is_valid(0) && context.is_valid(1) && context.is_null(2));
        let country = context.column_by_name("country").expect("country");
        let code = country.as_struct().column_by_name("code").expect("code");
        assert_eq!(code.as_string::<i32>().value(0), "CH");
        assert_eq!(code.as_string::<i32>().value(1), "GB");
        let wikidata = country.as_struct().column_by_name("wikidata_id");
        let wikidata = wikidata.expect("wikidata_id").as_string::<i32>();
        assert_eq!(wikidata.value(0), "Q39");
        assert!(wikidata.is_null(1));
        let state = context.column_by_name("state").expect("state").as_struct();
        assert!(state.is_valid(0) && state.is_null(1) && state.is_null(2));
        let code = state.column_by_name("code").expect("code");
        assert_eq!(code.as_string::<i32>().value(0), "CH-ZH");
        let wikidata = state.column_by_name("wikidata_id");
        assert_eq!(
            wikidata.expect("wikidata_id").as_string::<i32>().value(0),
            "Q11943"
        );
        let near_border = |region: &StructArray| {
            let column = region.column_by_name("near_border");
            let column = column.expect("near_border").as_boolean().clone();
            (0..3).map(move |i| column.value(i))
        };
        assert_eq!(
            near_border(country.as_struct()).take(2).collect::<Vec<_>>(),
            [false, false]
        );
        assert!(near_border(state).next().expect("row 0"));
        assert!(state.is_valid(3) && code.is_null(3));
        let osm_tag = state.column_by_name("osm_tag").expect("osm_tag");
        let osm_tag = osm_tag.as_struct();
        assert!(osm_tag.is_null(0) && osm_tag.is_valid(3));
        let column = |name| osm_tag.column_by_name(name).expect("column of osm_tag");
        assert_eq!(column("key").as_string::<i32>().value(3), "addr:province");
        assert_eq!(column("value").as_string::<i32>().value(3), "광주광역시");
        assert!(column("expected").as_boolean().value(3));
        let city = context.column_by_name("city").expect("city").as_struct();
        assert!(city.is_valid(0) && city.is_null(1) && city.is_null(2) && city.is_valid(3));
        let column = |name| city.column_by_name(name).expect("column of city");
        let wikidata = column("wikidata_id");
        let wikidata = wikidata.as_string::<i32>();
        assert_eq!(wikidata.value(0), "Q72");
        assert!(wikidata.is_null(3));
        let names = column("names");
        let names = names.as_map();
        let entries_of = |names: &MapArray, row: usize| {
            let entries = names.value(row);
            let keys = entries.column(0).as_string::<i32>().clone();
            let values = entries.column(1).as_string::<i32>().clone();
            (0..keys.len())
                .map(|i| (keys.value(i).to_string(), values.value(i).to_string()))
                .collect::<Vec<_>>()
        };
        let entries = |row| entries_of(names, row);
        let pair = |k: &str, v: &str| (k.to_string(), v.to_string());
        let state_names = state.column_by_name("names").expect("names").as_map();
        assert_eq!(entries_of(state_names, 0), [pair("de", "Kanton Zürich")]);
        assert_eq!(entries_of(state_names, 1), []);
        assert_eq!(entries_of(state_names, 3), []);
        assert_eq!(entries(0), [pair("de", "Zürich"), pair("fr", "Zurich")]);
        assert_eq!(entries(1), []);
        assert_eq!(entries(3), [pair("und", "광산구")]);
        let osm_tag = column("osm_tag");
        let osm_tag = osm_tag.as_struct();
        assert!(osm_tag.is_valid(0) && osm_tag.is_null(3));
        let column = |name| osm_tag.column_by_name(name).expect("column of osm_tag");
        assert_eq!(column("key").as_string::<i32>().value(0), "addr:city");
        assert_eq!(column("value").as_string::<i32>().value(0), "Zürich");
        let neighbourhood = context.column_by_name("neighbourhood");
        let neighbourhood = neighbourhood.expect("neighbourhood").as_struct();
        assert!(neighbourhood.is_null(0) && neighbourhood.is_valid(3));
        let column = |name| neighbourhood.column_by_name(name).expect("column");
        assert_eq!(column("wikidata_id").as_string::<i32>().value(3), "Q12345");
        let osm_tag = column("osm_tag");
        let key = osm_tag.as_struct().column_by_name("key").expect("key");
        assert_eq!(key.as_string::<i32>().value(3), "addr:district");
        let postcode = context.column_by_name("postcode").expect("postcode");
        let postcode = postcode.as_struct();
        assert!(postcode.is_valid(0) && postcode.is_null(1) && postcode.is_valid(3));
        let osm_tag = postcode.column_by_name("osm_tag").expect("osm_tag");
        let column = |name| {
            osm_tag
                .as_struct()
                .column_by_name(name)
                .expect("column")
                .clone()
        };
        assert_eq!(column("key").as_string::<i32>().value(0), "addr:postcode");
        let value = column("value");
        let value = value.as_string::<i32>();
        assert_eq!(value.value(0), "8001");
        assert!(value.is_null(3));
        assert!(column("expected").as_boolean().value(3));
        let languages = context.column_by_name("official_languages");
        let languages = languages.expect("official_languages").as_list::<i32>();
        let languages_of = |row| {
            let items = languages.value(row);
            let items = items.as_string::<i32>();
            (0..items.len())
                .map(|i| items.value(i).to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(languages_of(0), ["de-CH"]);
        assert!(languages_of(1).is_empty());
        assert_eq!(languages_of(3), ["ko-KR"]);
        // In a disputed area, the claims, and a warning.
        let claims = context.column_by_name("claims").expect("claims");
        let claims = claims.as_list::<i32>();
        assert_eq!(
            (0..5)
                .map(|row| claims.value_length(row))
                .collect::<Vec<_>>(),
            [0, 0, 0, 0, 2]
        );
        let claim = claims.value(4);
        let claim = claim.as_struct();
        let country = claim
            .column_by_name("country")
            .expect("country")
            .as_struct();
        let code = country
            .column_by_name("code")
            .expect("code")
            .as_string::<i32>();
        assert_eq!((code.value(0), code.value(1)), ("RU", "UA"));
        let state = claim.column_by_name("state").expect("state").as_struct();
        assert!(state.is_null(0) && state.is_valid(1));
        let boundaries = claim.column_by_name("boundaries").expect("boundaries");
        let boundaries = boundaries.as_list::<i32>().value(1);
        assert_eq!(boundaries.as_string::<i32>().value(0), "relation/1574364");
        assert!(
            context
                .column_by_name("country")
                .expect("country")
                .is_null(4)
        );
        let warnings = batch.column_by_name("warnings").expect("warnings");
        let warnings = warnings.as_list::<i32>().value(4);
        let warning_codes = warnings.as_struct().column_by_name("code").expect("code");
        assert_eq!(warning_codes.as_string::<i32>().value(0), DISPUTED_AREA);
        Ok(())
    }

    /// `atp.address_line` carries the one-line address, with or
    /// without an `address`, and `atp.tags` leave it out.
    #[test]
    fn writes_atp_address_line() -> Result<()> {
        use super::super::address::UnparsedPart;
        use arrow::array::{Array, AsArray};
        use arrow::datatypes::UInt32Type;
        use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
        let dir = TempDir::new()?;
        let pool = new_string_pool(&dir);
        let path = dir.path().join("conflated.parquet");
        let mut writer = ParquetWriter::create(&path, 10, "{}")?;
        let with_tags = |tags: &[(&str, &str)]| {
            let mut cf = conflated_node_687015806(0);
            cf.osm = None;
            cf.atp.as_mut().expect("atp").tags = tags
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            cf
        };
        // Split, with `Halle 3` unparsed; ATP's other line stays.
        let mut split = with_tags(&[
            ("addr:full", "Müllerstr. 10, 13353 Berlin"),
            ("addr:street_address", "Müllerstr. 10, Halle 3"),
        ]);
        split.address = Some(Address {
            tags: vec![
                ("addr:housenumber".to_string(), "10".to_string()),
                ("addr:street".to_string(), "Müllerstraße".to_string()),
            ],
            line: Some("Müllerstr. 10, Halle 3".to_string()),
            unparsed: vec![UnparsedPart {
                text: "Halle 3".to_string(),
                start: 15,
                end: 22,
            }],
            warnings: Vec::new(),
        });
        // No street matched: all of the line is unparsed.
        let unmatched = with_tags(&[("addr:full", " The Mall "), ("shop", "bakery")]);
        // Street and house number apart: no line.
        let apart = with_tags(&[("addr:housenumber", "5"), ("addr:street", "Hauptstrasse")]);
        for cf in [split, unmatched, apart] {
            writer.write(ParquetRow::from_conflated(cf, &pool)?, 0.5)?;
        }
        writer.close()?;

        let file = File::open(&path)?;
        let batch = ParquetRecordBatchReaderBuilder::try_new(file)?
            .build()?
            .next()
            .expect("a batch")?;
        let atp = batch.column_by_name("atp").expect("atp").as_struct();
        let line = atp.column_by_name("address_line").expect("address_line");
        let line = line.as_struct();
        assert_eq!(
            (0..3).map(|i| line.is_valid(i)).collect::<Vec<_>>(),
            [true, true, false]
        );
        let text = line
            .column_by_name("text")
            .expect("text")
            .as_string::<i32>();
        assert_eq!(
            (text.value(0), text.value(1)),
            ("Müllerstr. 10, Halle 3", "The Mall")
        );
        let unparsed = line
            .column_by_name("unparsed")
            .expect("unparsed")
            .as_list::<i32>();
        let runs = |i: usize| -> Vec<u32> {
            unparsed
                .value(i)
                .as_primitive::<UInt32Type>()
                .values()
                .to_vec()
        };
        assert_eq!((runs(0), runs(1)), (vec![15], vec![0]));
        let tags = atp.column_by_name("tags").expect("tags").as_map();
        let keys = |i: usize| -> Vec<String> {
            let entry = tags.value(i);
            let keys = entry.column(0).as_string::<i32>();
            (0..keys.len()).map(|j| keys.value(j).to_string()).collect()
        };
        assert_eq!(keys(0), ["addr:full"]);
        assert_eq!(keys(1), ["shop"]);
        assert_eq!(keys(2), ["addr:housenumber", "addr:street"]);
        let address = batch
            .column_by_name("address")
            .expect("address")
            .as_struct();
        assert!(address.column_by_name("line").is_none());
        assert!(address.column_by_name("unparsed").is_none());
        Ok(())
    }

    #[test]
    fn atp_tags_leave_out_address_line() {
        let line = Some("Müllerstr. 10");
        assert!(is_carried_address_line(
            "addr:street_address",
            "Müllerstr. 10",
            line
        ));
        assert!(is_carried_address_line("addr:full", "Müllerstr. 10", line));
        assert!(is_carried_address_line(
            "addr:full",
            " Müllerstr. 10 ",
            line
        ));
        // Another line than the one `address` was split from stays.
        assert!(!is_carried_address_line(
            "addr:full",
            "Müllerstr. 10, 13353 Berlin",
            line
        ));
        // `addr:street` is a tag OSM has too, so it stays.
        assert!(!is_carried_address_line(
            "addr:street",
            "Müllerstr. 10",
            line
        ));
        // Without a line, nothing is left out.
        assert!(!is_carried_address_line(
            "addr:street_address",
            "Müllerstr. 10",
            None
        ));
    }

    #[test]
    fn match_info_same_lists_deciding_rule() {
        let mut rules = Rules::default();
        rules.insert("brand_name");
        rules.insert("contact");
        assert_eq!(
            MatchInfo::same(0.9, "contact", rules).rules,
            ["contact", "brand_name"]
        );
        // A matcher without [crate::matchers::Matcher::rules].
        assert_eq!(
            MatchInfo::same(0.9, "same_id", Rules::default()).rules,
            ["same_id"]
        );
        assert!(MatchInfo::missing_in_osm().rules.is_empty());
    }

    fn new_string_pool(dir: &TempDir) -> StringPool<'static> {
        StringPool::create(std::iter::empty(), dir.path(), &dir.path().join("strings"))
            .expect("StringPool::create")
    }

    /// Regression test for #749: a real OSM node (a Volg supermarket in
    /// Müstair, `node/687015806`) whose edit timestamp, 2025-03-19
    /// 11:09:02 UTC, crashed the pipeline outright. `Feature.timestamp`
    /// is milliseconds since the epoch (`1_742_382_542_000`) -- not
    /// seconds, as `from_unix_timestamp` used to assume -- because
    /// `osm_pbf_iter`'s `Info.timestamp` is already `date_granularity`
    /// -scaled to milliseconds for a `DenseNodes`-encoded node (nearly
    /// every node in a real extract), per the OSM PBF format spec. This
    /// asserts the real incident's exact value now parses to the exact
    /// real edit time, rather than erroring.
    #[test]
    fn from_conflated_parses_millisecond_osm_timestamp() {
        let dir = TempDir::new().expect("tempdir");
        let pool = new_string_pool(&dir);
        let cf = conflated_node_687015806(1_742_382_542_000);

        let row = ParquetRow::from_conflated(cf, &pool).expect("valid timestamp");
        assert_eq!(
            row.osm_modified_timestamp,
            Some(UtcTimestamp(
                time::UtcDateTime::from_unix_timestamp(1_742_382_542).unwrap()
            ))
        );
    }

    /// A genuinely out-of-range value (not just off by a factor of
    /// 1000 -- `i64::MAX` milliseconds is far beyond any representable
    /// year either way) still needs to fail, with a useful error
    /// message: the raw `Feature.id`-encoded value (`6870158061`)
    /// doesn't resolve to anything on openstreetmap.org, which cost
    /// real time to untangle while investigating #749 -- checks the
    /// decoded `node/687015806` form shows up instead.
    #[test]
    fn from_conflated_reports_decoded_osm_id_on_bad_timestamp() {
        let dir = TempDir::new().expect("tempdir");
        let pool = new_string_pool(&dir);
        let cf = conflated_node_687015806(i64::MAX as u64);

        let err = ParquetRow::from_conflated(cf, &pool).unwrap_err();
        let message = format!("{err:#}");
        assert!(message.contains("node/687015806"), "{message}");
        assert!(!message.contains("6870158061"), "{message}");
    }

    /// The sort key is the OSM element's centroid when it has one, so
    /// that all rows of one OSM element sort next to each other (#1317),
    /// and the ATP position otherwise.
    #[test]
    fn from_conflated_sorts_by_osm_centroid_first() {
        let dir = TempDir::new().expect("tempdir");
        let pool = new_string_pool(&dir);

        let mut cf = conflated_node_687015806(0);
        cf.osm.as_mut().unwrap().centroid_s2_cell_id = 42;
        let row = ParquetRow::from_conflated(cf, &pool).expect("row");
        assert_eq!(row.s2_cell_id.get(), 42);

        // No OSM centroid: fall back to the ATP position.
        let cf = conflated_node_687015806(0);
        let row = ParquetRow::from_conflated(cf, &pool).expect("row");
        assert_eq!(row.s2_cell_id.get(), 1);

        // No OSM match at all: the ATP position.
        let mut cf = conflated_node_687015806(0);
        cf.osm = None;
        let row = ParquetRow::from_conflated(cf, &pool).expect("row");
        assert_eq!(row.s2_cell_id.get(), 1);

        // OSM only, with no centroid: an error naming the element.
        let mut cf = conflated_node_687015806(0);
        cf.atp = None;
        let err = ParquetRow::from_conflated(cf, &pool).unwrap_err();
        let message = format!("{err:#}");
        assert!(message.contains("node/687015806"), "{message}");
    }
}
