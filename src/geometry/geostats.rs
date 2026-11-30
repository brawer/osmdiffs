use anyhow::{Ok, Result};
use parquet::{
    basic::LogicalType,
    geospatial::accumulator::{
        GeoStatsAccumulator, GeoStatsAccumulatorFactory, ParquetGeoStatsAccumulator,
        VoidGeoStatsAccumulator, init_geo_stats_accumulator_factory,
    },
    schema::types::ColumnDescPtr,
};
use std::sync::Arc;

use geo::CoordsIter;
use geo_traits::to_geo::ToGeoGeometry;
use parquet::geospatial::statistics::GeospatialStatistics;

use super::bbox::BoundsBuilder;

// As of Apache Parquet version 60, geospatial statistics only get
// computed for GEOMETRY fields, whose coordinates are in a projected,
// rectangular reference system. For GEOGRAPHY fields, whose
// coordinates are longitudes and latitudes, Parquet computes none.
// Its bounding box for GEOMETRY takes the min/max of every x and y,
// which for a shape on both sides of the antimeridian, as on Fiji or
// the Aleutians, gives a box around nearly the whole globe (#701).
//
// So for GEOGRAPHY fields, [`GeographyStatsAccumulator`] lets
// Parquet's accumulator compute everything but the longitudes, and
// takes those from a [`BoundsBuilder`], which gives the narrowest
// range and says `xmin > xmax` where it wraps around the antimeridian,
// as the Parquet format defines. Latitudes stay a min/max over the
// vertices; neither AllThePlaces nor OpenStreetMap has any shops or
// hotels whose shapes reach over a pole, so the edges' bulge towards
// the poles doesn't matter to us.
//
// Apache Parquet was originally written in Java, and it clearly shows
// also in its Rust interface. Well, the API of Apache Parquet is
// what it is; greetings from Java land. For a proposal to remove
// this global state, which would require an API change to Apache
// Parquet, see https://github.com/apache/arrow-rs/issues/10312.
struct CustomGeoStatsAccumulatorFactory {}

impl GeoStatsAccumulatorFactory for CustomGeoStatsAccumulatorFactory {
    fn new_accumulator(&self, desc: &ColumnDescPtr) -> Box<dyn GeoStatsAccumulator> {
        match desc.logical_type_ref() {
            Some(LogicalType::Geography { .. }) => Box::new(GeographyStatsAccumulator::default()),
            Some(LogicalType::Geometry { .. }) => Box::new(ParquetGeoStatsAccumulator::default()),
            _ => Box::new(VoidGeoStatsAccumulator::default()),
        }
    }
}

/// Statistics for a GEOGRAPHY column: those of Parquet's own
/// accumulator, with the longitude range from a [`BoundsBuilder`], so
/// that a row group near the antimeridian gets a narrow range that
/// wraps around it rather than one over nearly the whole globe.
#[derive(Default)]
struct GeographyStatsAccumulator {
    parquet: ParquetGeoStatsAccumulator,
    bounds: BoundsBuilder,
    invalid: bool,
}

impl GeoStatsAccumulator for GeographyStatsAccumulator {
    fn is_valid(&self) -> bool {
        !self.invalid && self.parquet.is_valid()
    }

    fn update_wkb(&mut self, wkb: &[u8]) {
        self.parquet.update_wkb(wkb);
        match wkb::reader::read_wkb(wkb) {
            std::result::Result::Ok(geometry) => {
                for coord in geometry.to_geometry().coords_iter() {
                    self.bounds.add(coord.x, coord.y);
                }
            }
            Err(_) => self.invalid = true,
        }
    }

    fn finish(&mut self) -> Option<Box<GeospatialStatistics>> {
        let stats = self.parquet.finish();
        let bounds = self.bounds.take();
        if std::mem::take(&mut self.invalid) {
            return None;
        }
        let stats = stats?;
        let bbox = match (stats.bounding_box(), bounds) {
            (Some(bbox), Some(bounds)) => Some(bbox.clone().with_xrange(bounds.west, bounds.east)),
            (bbox, _) => bbox.cloned(),
        };
        Some(Box::new(GeospatialStatistics::new(
            bbox,
            stats.geospatial_types().cloned(),
        )))
    }
}

/// Installs [`CustomGeoStatsAccumulatorFactory`] as the process-wide
/// `GeoStatsAccumulatorFactory` (see the module doc comment above for
/// why this is needed at all). Global, `parquet`-crate-enforced state --
/// must run once, before any Parquet file with a `GEOMETRY`/`GEOGRAPHY`
/// column is written, which in practice means once at pipeline startup
/// (see `pipeline::run_pipeline_steps`).
pub fn init() -> Result<()> {
    let factory = Arc::new(CustomGeoStatsAccumulatorFactory {});
    init_geo_stats_accumulator_factory(factory)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::{LineString, Point, Polygon};

    fn wkb(geometry: impl Into<geo::Geometry<f64>>) -> Vec<u8> {
        crate::geometry::encode_wkb(&geometry.into())
    }

    fn x_range(stats: &GeospatialStatistics) -> (f64, f64) {
        let bbox = stats.bounding_box().expect("bounding box");
        (bbox.get_xmin(), bbox.get_xmax())
    }

    #[test]
    fn wraps_around_antimeridian() {
        // A small island on the antimeridian, as on Fiji, and a point
        // just east of it.
        let island = Polygon::new(
            LineString::from(vec![
                (179.9, -16.6),
                (-179.9, -16.6),
                (-179.9, -16.4),
                (179.9, -16.4),
                (179.9, -16.6),
            ]),
            vec![],
        );
        let mut acc = GeographyStatsAccumulator::default();
        acc.update_wkb(&wkb(island));
        acc.update_wkb(&wkb(Point::new(-179.5, -16.0)));
        assert!(acc.is_valid());
        let stats = acc.finish().expect("statistics");
        assert_eq!(x_range(&stats), (179.9, -179.5));
        let bbox = stats.bounding_box().expect("bounding box");
        assert_eq!((bbox.get_ymin(), bbox.get_ymax()), (-16.6, -16.0));
        assert_eq!(stats.geospatial_types(), Some(&vec![1, 3]));

        // `finish` starts over, as for the next row group.
        acc.update_wkb(&wkb(Point::new(8.5, 47.4)));
        acc.update_wkb(&wkb(Point::new(7.4, 46.9)));
        assert_eq!(x_range(&acc.finish().expect("statistics")), (7.4, 8.5));
    }

    /// Writes a GEOGRAPHY column to a real Parquet file and reads its
    /// statistics back. The accumulator factory is global to the
    /// process, so if another test got Parquet's default installed
    /// first, this test has nothing to check and says so.
    #[test]
    fn parquet_file_has_wrapped_bbox() -> Result<()> {
        use arrow::array::{BinaryArray, RecordBatch};
        use arrow_schema::{DataType, Field, Schema};
        use parquet::arrow::ArrowWriter;
        use parquet::file::reader::{FileReader, SerializedFileReader};
        use parquet_geospatial::{WkbEdges, WkbMetadata, WkbType};

        if init().is_err() {
            eprintln!("skipped: a GeoStatsAccumulatorFactory was installed before");
            return Ok(());
        }
        let metadata = WkbMetadata::new(Some("OGC:CRS84"), Some(WkbEdges::Spherical));
        let field = Field::new("geometry", DataType::Binary, false)
            .with_extension_type(WkbType::new(Some(metadata)));
        let schema = Arc::new(Schema::new(vec![field]));
        let points = [(179.8, -16.5), (-179.7, -16.2), (179.95, -17.0)];
        let wkbs: Vec<Vec<u8>> = points.iter().map(|&(x, y)| wkb(Point::new(x, y))).collect();
        let column = BinaryArray::from_iter_values(wkbs.iter());
        let batch = RecordBatch::try_new(schema.clone(), vec![Arc::new(column)])?;

        let file = tempfile::tempfile()?;
        let mut writer = ArrowWriter::try_new(file.try_clone()?, schema, None)?;
        writer.write(&batch)?;
        writer.close()?;

        let reader = SerializedFileReader::new(file)?;
        let column = reader.metadata().row_group(0).column(0);
        let stats = column.geo_statistics().expect("geospatial statistics");
        assert_eq!(x_range(stats), (179.8, -179.7));
        Ok(())
    }

    #[test]
    fn invalid_wkb_gives_no_statistics() {
        let mut acc = GeographyStatsAccumulator::default();
        acc.update_wkb(&wkb(Point::new(8.5, 47.4)));
        acc.update_wkb(b"not wkb");
        assert!(!acc.is_valid());
        assert!(acc.finish().is_none());
        // Valid again for the next row group.
        acc.update_wkb(&wkb(Point::new(8.5, 47.4)));
        assert!(acc.is_valid());
        assert!(acc.finish().is_some());
    }
}
