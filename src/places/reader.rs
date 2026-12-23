//! Sequentially reads a `Place`-typed Parquet file (`alltheplaces.parquet`
//! today -- the only caller is `conflate()`, reading ATP).
//!
//! No caching, no spatial index: `conflate()` scans every ATP feature
//! exactly once, in file order, so there's nothing worth caching --
//! there's no repeated access to a row that a cache would ever serve a
//! hit for.

use anyhow::{Context, Result};
use arrow::array::{Array, Int64Array, RecordBatch, StringArray};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::fs::File;
use std::path::{Path, PathBuf};

use crate::{
    matchers::MatchMask,
    places::Place,
    utils::{
        UtcTimestamp,
        parquet::{get_binary, get_string, get_tags, get_u16, get_u64},
    },
};

pub struct PlaceReader {
    file_path: PathBuf,
    total_rows: usize,
}

impl PlaceReader {
    /// Opens the file and reads its total row count from Parquet
    /// metadata -- cheap, no row I/O.
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        let total_rows = ParquetRecordBatchReaderBuilder::try_new(file)?
            .metadata()
            .file_metadata()
            .num_rows() as usize;
        Ok(Self {
            file_path: path.to_path_buf(),
            total_rows,
        })
    }

    pub fn total_rows(&self) -> usize {
        self.total_rows
    }

    /// Reads every row, batch by batch (Arrow's natural row-group-ish
    /// chunking). The caller processes each batch in parallel with
    /// Rayon -- exact order within a batch doesn't matter for that. But
    /// the *rough* spatial ordering across batches (the file is
    /// S2-sorted) matters a lot: for each ATP feature, the caller
    /// queries the mmap'd `OsmFeatureIndex` for nearby OSM candidates,
    /// so processing ATP features in roughly spatial order keeps those
    /// queries clustered in nearby regions of the mmap, which is what
    /// keeps the OS page cache effective. Without it, a full-planet run
    /// on a memory-constrained machine would thrash instead of relying
    /// on the page cache the way this pipeline's design depends on.
    pub fn read_all(&self) -> Result<impl Iterator<Item = Result<Vec<Place>>>> {
        let file = File::open(&self.file_path)?;
        let reader = ParquetRecordBatchReaderBuilder::try_new(file)?.build()?;
        Ok(reader.map(|batch| {
            let batch = batch?;
            (0..batch.num_rows())
                .map(|row| extract_place(&batch, row))
                .collect()
        }))
    }
}

fn extract_place(batch: &RecordBatch, row: usize) -> Result<Place> {
    Ok(Place {
        s2_cell_id: get_u64(batch, "s2_cell_id", row)?,
        spider: get_string(batch, "spider", row)?,
        mask: MatchMask(get_u16(batch, "mask", row)?),
        tags: get_tags(batch, "tags", row)?,
        shape_wkb: get_binary(batch, "shape", row)?,
        fetched: get_fetched(batch, row)?,
        source_uri: get_source_uri(batch, row)?,
        converted_from: get_converted_from(batch, row)?,
    })
}

/// The `converted_from` column; `None` for files written before it
/// existed.
fn get_converted_from(batch: &RecordBatch, row: usize) -> Result<Option<String>> {
    let Some(column) = batch.column_by_name("converted_from") else {
        return Ok(None);
    };
    let column = column
        .as_any()
        .downcast_ref::<StringArray>()
        .context("column 'converted_from' is not Utf8")?;
    Ok(column.is_valid(row).then(|| column.value(row).to_string()))
}

fn get_source_uri(batch: &RecordBatch, row: usize) -> Result<Option<String>> {
    let column = batch
        .column_by_name("source_uri")
        .context("missing column 'source_uri'")?
        .as_any()
        .downcast_ref::<StringArray>()
        .context("column 'source_uri' is not Utf8")?;
    Ok(column.is_valid(row).then(|| column.value(row).to_string()))
}

fn get_fetched(batch: &RecordBatch, row: usize) -> Result<UtcTimestamp> {
    let millis = batch
        .column_by_name("fetched")
        .context("missing column 'fetched'")?
        .as_any()
        .downcast_ref::<Int64Array>()
        .context("column 'fetched' is not Int64")?
        .value(row);
    let t = time::UtcDateTime::from_unix_timestamp_nanos(i128::from(millis) * 1_000_000)
        .with_context(|| format!("invalid 'fetched' timestamp: {millis} ms"))?;
    Ok(UtcTimestamp(t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Test file with 10 places -- produced by running the real
    /// `import_atp` pipeline stage against `tests/test_data/
    /// alltheplaces.zip` (see `tests/integration_test.rs`'s own use of
    /// that same zip), not hand-crafted; this only needs the total count
    /// and that every place decodes cleanly.
    fn test_file() -> PathBuf {
        let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        path.push("tests/test_data/alltheplaces.parquet");
        path
    }

    #[test]
    fn total_rows_matches_metadata() {
        let reader = PlaceReader::open(&test_file()).expect("open");
        assert_eq!(reader.total_rows(), 10);
    }

    #[test]
    fn read_all_yields_every_row_exactly_once() {
        let reader = PlaceReader::open(&test_file()).expect("open");
        let mut count = 0;
        for batch in reader.read_all().expect("read_all") {
            for place in batch.expect("batch decode") {
                assert_ne!(place.s2_cell_id, 0, "s2_cell_id should not be zero");
                assert!(!place.spider.is_empty(), "spider should not be empty");
                assert!(
                    place.fetched.unix_timestamp_millis() > 0,
                    "fetched should be a real, positive timestamp"
                );
                // Every place's shape should decode cleanly -- exact
                // values (and non-point geometry) are covered by
                // pipeline::atp's own unit tests and
                // tests/integration_test.rs, not needed again here.
                place.shape();
                for (k, v) in &place.tags {
                    assert!(!k.is_empty(), "tag key should not be empty");
                    assert!(!v.is_empty(), "tag value should not be empty");
                }
                count += 1;
            }
        }
        assert_eq!(count, reader.total_rows());
    }

    /// `converted_from` survives a round trip through the file; the
    /// test file above, written before the column existed, reads as
    /// `None`.
    #[test]
    fn converted_from_round_trip() {
        let dir = tempfile::TempDir::new().expect("tempdir");
        let path = dir.path().join("alltheplaces.parquet");
        let point = geo::Coord {
            x: 121.47,
            y: 31.23,
        };
        let place = |converted_from: Option<&str>| Place {
            converted_from: converted_from.map(str::to_string),
            ..Place::new(
                &point,
                "starbucks_cn".to_string(),
                MatchMask(1),
                Vec::new(),
                &geo::Geometry::from(geo::Point::from(point)),
                UtcTimestamp(time::UtcDateTime::from_unix_timestamp(1).unwrap()),
            )
            .expect("valid place")
        };
        let mut writer = crate::places::ParquetWriter::try_new(10, &path).expect("writer");
        writer.write(place(Some("gcj02"))).expect("write");
        writer.write(place(None)).expect("write");
        writer.close().expect("close");
        let read: Vec<Option<String>> = PlaceReader::open(&path)
            .expect("open")
            .read_all()
            .expect("read_all")
            .flat_map(|batch| batch.expect("batch"))
            .map(|p| p.converted_from)
            .collect();
        assert_eq!(read, [Some("gcj02".to_string()), None]);

        for place in PlaceReader::open(&test_file())
            .expect("open")
            .read_all()
            .expect("read_all")
            .flat_map(|batch| batch.expect("batch"))
        {
            assert_eq!(place.converted_from, None);
        }
    }
}
