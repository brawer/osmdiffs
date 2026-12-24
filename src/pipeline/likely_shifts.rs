//! How far a place that matched nothing likely is from where
//! AllThePlaces put it, for the spiders that give Google Maps camera
//! centers. `details.zip` has it as `atp.likely_shift_deg`, so that a
//! viewer can warn that the place is likely east of its point
//! ([#1296](https://github.com/brawer/osmdiffs/issues/1296)).

use super::atp::camera::looks_like_google_camera_coords;
use anyhow::{Context, Result};
use arrow::array::{Array, Float32Array, StringArray, UInt64Array};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

/// By spider, for the spiders whose positions look like Google Maps
/// camera centers (`atp::camera::looks_like_google_camera_coords`), how
/// many degrees of longitude to add to a position to get where the
/// place likely is: the negative of `google_camera_coords_offset_deg`
/// in `spider-stats.parquet`, which is AllThePlaces minus
/// OpenStreetMap. `conflate` corrects a feature of such a spider only
/// if it matches at the corrected position; one that matches nowhere
/// stays where AllThePlaces put it, likely 120–300 m west of the place.
#[derive(Debug, Default)]
pub(super) struct LikelyShifts(HashMap<String, f32>);

impl LikelyShifts {
    pub(super) fn read(spider_stats: &Path) -> Result<LikelyShifts> {
        let file =
            File::open(spider_stats).with_context(|| format!("could not open {spider_stats:?}"))?;
        let mut shifts = HashMap::new();
        for batch in ParquetRecordBatchReaderBuilder::try_new(file)?.build()? {
            let batch = batch?;
            let column = |name: &str| {
                batch
                    .column_by_name(name)
                    .with_context(|| format!("no column {name} in {spider_stats:?}"))
            };
            let spiders = column("spider")?
                .as_any()
                .downcast_ref::<StringArray>()
                .context("spider is not a string")?;
            let u64s = |name: &str| -> Result<&UInt64Array> {
                column(name)?
                    .as_any()
                    .downcast_ref::<UInt64Array>()
                    .with_context(|| format!("{name} is not UInt64"))
            };
            let exact = u64s("exact_coords_hits")?;
            let hits = u64s("google_camera_coords_hits")?;
            let control = u64s("google_camera_coords_control")?;
            let offset = column("google_camera_coords_offset_deg")?
                .as_any()
                .downcast_ref::<Float32Array>()
                .context("google_camera_coords_offset_deg is not Float32")?;
            for row in 0..batch.num_rows() {
                let value = |a: &UInt64Array| if a.is_valid(row) { a.value(row) } else { 0 };
                if offset.is_valid(row)
                    && looks_like_google_camera_coords(value(exact), value(hits), value(control))
                {
                    shifts.insert(spiders.value(row).to_string(), -offset.value(row));
                }
            }
        }
        Ok(LikelyShifts(shifts))
    }

    /// The likely shift of a feature of `spider` in a row of
    /// `relation`: only one that OpenStreetMap lacks has one. A
    /// `located_in` tenant is where its host matched.
    pub(super) fn get(&self, spider: &str, relation: &str) -> Option<f32> {
        if relation != "missing_in_osm" {
            return None;
        }
        self.0.get(spider).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arrow::array::RecordBatch;

    /// Writes a `spider-stats.parquet` with only the columns that
    /// [`LikelyShifts::read`] needs: per spider, `exact_coords_hits`,
    /// `google_camera_coords_hits`, `google_camera_coords_control` and
    /// `google_camera_coords_offset_deg`.
    #[allow(clippy::type_complexity)]
    fn write_spider_stats(
        path: &Path,
        rows: &[(&str, Option<(u64, u64, u64)>, Option<f32>)],
    ) -> Result<()> {
        use arrow::datatypes::{DataType, Field, Schema};
        use parquet::arrow::ArrowWriter;
        use std::sync::Arc;
        let counts = |i: usize| -> UInt64Array {
            rows.iter()
                .map(|(_, c, _)| c.map(|c| [c.0, c.1, c.2][i]))
                .collect()
        };
        let schema = Arc::new(Schema::new(vec![
            Field::new("spider", DataType::Utf8, false),
            Field::new("exact_coords_hits", DataType::UInt64, true),
            Field::new("google_camera_coords_hits", DataType::UInt64, true),
            Field::new("google_camera_coords_control", DataType::UInt64, true),
            Field::new("google_camera_coords_offset_deg", DataType::Float32, true),
        ]));
        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(rows.iter().map(|r| Some(r.0)).collect::<StringArray>()),
                Arc::new(counts(0)),
                Arc::new(counts(1)),
                Arc::new(counts(2)),
                Arc::new(rows.iter().map(|r| r.2).collect::<Float32Array>()),
            ],
        )?;
        let mut writer = ArrowWriter::try_new(File::create(path)?, schema, None)?;
        writer.write(&batch)?;
        writer.close()?;
        Ok(())
    }

    #[test]
    fn likely_shifts() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("spider-stats.parquet");
        write_spider_stats(
            &path,
            &[
                // Counts from the production run of 2026-11-15, as in
                // `atp::camera`.
                ("aspen_dental_us", Some((379, 85, 0)), Some(-0.0022)),
                ("pepco", Some((1089, 81, 11)), Some(-0.0021)),
                // Flagged, but without an offset.
                ("no_offset", Some((0, 16, 3)), None),
                // Not in `spider-counts.tsv`.
                ("no_counts", None, None),
            ],
        )?;
        let shifts = LikelyShifts::read(&path)?;
        assert_eq!(shifts.0.len(), 1);
        assert_eq!(
            shifts.get("aspen_dental_us", "missing_in_osm"),
            Some(0.0022)
        );
        assert_eq!(shifts.get("aspen_dental_us", "located_in"), None);
        assert_eq!(shifts.get("aspen_dental_us", "same"), None);
        assert_eq!(shifts.get("pepco", "missing_in_osm"), None);
        assert_eq!(shifts.get("no_offset", "missing_in_osm"), None);
        assert_eq!(shifts.get("no_counts", "missing_in_osm"), None);
        Ok(())
    }
}
