//! Why a row of `conflated.parquet` led to no edit. Both `details.zip`
//! (`no_edit` of a record, see `pipeline::details`) and the `context`
//! layer of `edits.pmtiles` (`reason`, see `pipeline::edits_context`)
//! say it, and both ask [`NoEditRules`], so that they agree.
//!
//! Only rows with an AllThePlaces side get a reason: a matched one
//! (`same` or `located_in`) whose OpenStreetMap feature got no modify,
//! and one that OpenStreetMap lacks (`missing_in_osm`) that became no
//! create. Deletion candidates get none yet: the edits step doesn't
//! suggest deleting anything
//! ([#1044](https://github.com/brawer/osmdiffs/issues/1044)).

use super::edits::create::{self, CreateOutcomes, Outcome};
use crate::utils::parquet::{
    get_f32, get_optional_string, get_string, get_struct, get_tags, get_u64,
};
use anyhow::{Context, Result};
use arrow::array::{Array, ListArray, RecordBatch, StructArray};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::collections::{BTreeSet, HashSet};
use std::fs::File;
use std::path::Path;

/// Why a row of `conflated.parquet` led to no edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    /// Matched, and the rules found nothing to change in OpenStreetMap.
    NoChange,
    /// The spider looked broken this week, so the edits step left out
    /// all its features.
    UnhealthySpider,
    /// Charge points get no edits for now.
    ChargingStation,
    /// Not matched, and of no kind that we create.
    NoKind,
    /// Not matched, without a position.
    NoPosition,
    /// Not matched, and the create rules left it out.
    Skip(create::Skip),
}

impl Reason {
    /// The code, as `details.zip` and the tiles write it.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Reason::NoChange => "no_change",
            Reason::UnhealthySpider => "unhealthy_spider",
            Reason::ChargingStation => "charging_station",
            Reason::NoKind => "no_kind",
            Reason::NoPosition => "no_position",
            Reason::Skip(skip) => skip.as_str(),
        }
    }
}

/// Why a row led to no edit, and where a map draws it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NoEdit {
    pub(crate) reason: Reason,
    /// Details of the reason. For `similar_nearby`, the OpenStreetMap
    /// features that made the create rules take the place for one OSM
    /// already has, such as `way/123`, nearest first; see
    /// [`similar_params`]. Empty for the other reasons.
    pub(crate) params: Vec<String>,
    /// Whether the map draws it at the OpenStreetMap feature it
    /// matched, rather than where AllThePlaces put it. A tenant
    /// (`located_in`) that became no create is drawn where it would
    /// go, like a feature that OpenStreetMap lacks.
    pub(crate) matched: bool,
}

/// What it takes, beyond the row, to tell why a row led to no edit.
pub(crate) struct NoEditRules<'a> {
    /// The OpenStreetMap features that `edits.parquet` modifies; see
    /// [`modified_features`].
    pub(crate) modified: &'a HashSet<(String, u64)>,
    /// What the edits step did with each create candidate.
    pub(crate) outcomes: &'a CreateOutcomes,
    /// The spiders that the edits step left out.
    pub(crate) unhealthy: &'a BTreeSet<String>,
}

impl NoEditRules<'_> {
    /// Why `row` of a batch of `conflated.parquet`, at `fid`, led to no
    /// edit, or `None` if it led to one or has no AllThePlaces side.
    pub(crate) fn of_row(
        &self,
        batch: &RecordBatch,
        row: usize,
        fid: u64,
    ) -> Result<Option<NoEdit>> {
        let atp = get_struct(batch, "atp")?;
        if atp.is_null(row) {
            return Ok(None);
        }
        let matching = get_struct(batch, "match")?;
        let relation = get_string(matching, "relation", row)?;
        if !matches!(relation.as_str(), "same" | "located_in" | "missing_in_osm") {
            return Ok(None);
        }
        let outcome = self.outcomes.get(fid);
        if outcome == Outcome::Created {
            return Ok(None);
        }
        let osm = get_struct(batch, "osm")?;
        let has_osm = osm.is_valid(row);
        if has_osm
            && relation != "missing_in_osm"
            && !matches!(outcome, Outcome::Skipped(_))
            && self
                .modified
                .contains(&(get_string(osm, "type", row)?, get_u64(osm, "id", row)?))
        {
            return Ok(None);
        }

        let spider = get_string(get_struct(atp, "fetched")?, "spider", row)?;
        let rule = get_optional_string(get_struct(matching, "evidence")?, "rule", row)?;
        let tags = get_tags(atp, "tags", row)?;
        let matched = match outcome {
            Outcome::Skipped(_) => false,
            _ => relation != "missing_in_osm" && has_osm,
        };
        let reason = if self.unhealthy.contains(&spider) {
            Reason::UnhealthySpider
        } else if rule.as_deref() == Some("charging_station")
            || tags
                .iter()
                .any(|(k, v)| k == "amenity" && v == "charging_station")
        {
            Reason::ChargingStation
        } else if let Outcome::Skipped(skip) = outcome {
            Reason::Skip(skip)
        } else if matched {
            Reason::NoChange
        } else if create::create_category(&tags).is_none() {
            Reason::NoKind
        } else {
            Reason::NoPosition
        };
        let params = match reason {
            Reason::Skip(create::Skip::Similar) => similar_params(
                get_struct(matching, "evidence")?,
                row,
                create::create_category(&tags).as_deref(),
            )?,
            _ => Vec::new(),
        };
        Ok(Some(NoEdit {
            reason,
            params,
            matched,
        }))
    }
}

/// The features of `match.evidence.similar_osm` that make a row
/// `similar_nearby` (see `edits::create`), as `type/id`, nearest
/// first: the nearest one of an agreeing kind, if it is within
/// `similar_radius_m` of the AllThePlaces feature's `category`, and
/// the nearest one whose name shares a distinctive word.
fn similar_params(
    evidence: &StructArray,
    row: usize,
    category: Option<&str>,
) -> Result<Vec<String>> {
    let Some(list) = evidence
        .column_by_name("similar_osm")
        .and_then(|c| c.as_any().downcast_ref::<ListArray>())
    else {
        return Ok(Vec::new());
    };
    if list.is_null(row) {
        return Ok(Vec::new());
    }
    let values = list.value(row);
    let entries = values
        .as_any()
        .downcast_ref::<StructArray>()
        .context("match.evidence.similar_osm items are not structs")?;
    let radius = category.map(create::similar_radius_m);
    // The nearest of each `by`, as (distance, `type/id`).
    let (mut by_category, mut by_name) = (None, None);
    for i in 0..entries.len() {
        let d = get_f32(entries, "distance_m", i)?;
        let slot: &mut Option<(f32, String)> = match get_string(entries, "by", i)?.as_str() {
            "category" if radius.is_some_and(|r| d <= r) => &mut by_category,
            "name" => &mut by_name,
            _ => continue,
        };
        if slot.as_ref().is_none_or(|(best, _)| d < *best) {
            let id = format!(
                "{}/{}",
                get_string(entries, "type", i)?,
                get_u64(entries, "id", i)?
            );
            *slot = Some((d, id));
        }
    }
    let mut found: Vec<(f32, String)> = by_category.into_iter().chain(by_name).collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.dedup_by(|a, b| a.1 == b.1);
    Ok(found.into_iter().map(|(_, id)| id).collect())
}

/// The OpenStreetMap features that `edits` modifies.
pub(crate) fn modified_features(edits: &Path) -> Result<HashSet<(String, u64)>> {
    let file = File::open(edits).with_context(|| format!("could not open {edits:?}"))?;
    let mut modified = HashSet::new();
    for batch in ParquetRecordBatchReaderBuilder::try_new(file)?.build()? {
        let batch = batch?;
        let osm: &StructArray = get_struct(&batch, "osm")?;
        for row in 0..batch.num_rows() {
            if osm.is_valid(row) {
                modified.insert((get_string(osm, "type", row)?, get_u64(osm, "id", row)?));
            }
        }
    }
    Ok(modified)
}

#[cfg(test)]
mod tests {
    use super::*;
    use arrow::array::{
        ArrayRef, Float32Builder, ListBuilder, StringBuilder, StructBuilder, UInt64Builder,
    };
    use arrow::datatypes::{DataType, Field, Fields};
    use std::sync::Arc;

    /// `match.evidence` with one row whose `similar_osm` is `similar`,
    /// as (type, id, distance_m, by).
    fn evidence(similar: &[(&str, u64, f32, &str)]) -> StructArray {
        let fields = Fields::from(vec![
            Field::new("type", DataType::Utf8, false),
            Field::new("id", DataType::UInt64, false),
            Field::new("distance_m", DataType::Float32, false),
            Field::new("by", DataType::Utf8, false),
        ]);
        let mut builder = ListBuilder::new(StructBuilder::new(
            fields.clone(),
            vec![
                Box::new(StringBuilder::new()),
                Box::new(UInt64Builder::new()),
                Box::new(Float32Builder::new()),
                Box::new(StringBuilder::new()),
            ],
        ))
        .with_field(Field::new("item", DataType::Struct(fields), false));
        let entries = builder.values();
        for (t, id, d, by) in similar {
            entries
                .field_builder::<StringBuilder>(0)
                .unwrap()
                .append_value(t);
            entries
                .field_builder::<UInt64Builder>(1)
                .unwrap()
                .append_value(*id);
            entries
                .field_builder::<Float32Builder>(2)
                .unwrap()
                .append_value(*d);
            entries
                .field_builder::<StringBuilder>(3)
                .unwrap()
                .append_value(by);
            entries.append(true);
        }
        builder.append(!similar.is_empty());
        let list: ArrayRef = Arc::new(builder.finish());
        StructArray::from(vec![(
            Arc::new(Field::new("similar_osm", list.data_type().clone(), true)),
            list,
        )])
    }

    #[test]
    fn similar_params_name_the_features_that_count() -> Result<()> {
        let category = Some("shop=bakery");
        // Nearest first, each `by` once.
        let ev = evidence(&[
            ("way", 2, 40.0, "category"),
            ("node", 1, 20.0, "name"),
            ("node", 3, 30.0, "category"),
            ("node", 4, 80.0, "name"),
        ]);
        assert_eq!(similar_params(&ev, 0, category)?, ["node/1", "node/3"]);

        // A feature of an agreeing kind counts only within the radius.
        let ev = evidence(&[("way", 2, 70.0, "category"), ("node", 1, 90.0, "name")]);
        assert_eq!(similar_params(&ev, 0, category)?, ["node/1"]);
        let fuel = Some("amenity=fuel");
        assert_eq!(similar_params(&ev, 0, fuel)?, ["way/2", "node/1"]);

        // One feature that is both is listed once.
        let ev = evidence(&[("way", 2, 10.0, "category"), ("way", 2, 10.0, "name")]);
        assert_eq!(similar_params(&ev, 0, category)?, ["way/2"]);

        assert!(similar_params(&evidence(&[]), 0, category)?.is_empty());
        Ok(())
    }
}
