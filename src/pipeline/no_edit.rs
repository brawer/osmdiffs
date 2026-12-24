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
use crate::utils::parquet::{get_optional_string, get_string, get_struct, get_tags, get_u64};
use anyhow::{Context, Result};
use arrow::array::{Array, RecordBatch, StructArray};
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NoEdit {
    pub(crate) reason: Reason,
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
        Ok(Some(NoEdit { reason, matched }))
    }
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
