//! Bounding boxes in longitude and latitude that know about the
//! antimeridian.
//!
//! A plain min/max over longitudes gives a box around nearly the whole
//! globe for points on both sides of ±180°, as on Fiji or the Aleutians.
//! [`BoundsBuilder`] gives the narrowest box instead: it leaves out the
//! widest gap between neighboring longitudes, going around the globe.
//! Where that box crosses the antimeridian, `west` is greater than
//! `east`, the convention of both
//! [RFC 7946](https://www.rfc-editor.org/rfc/rfc7946#section-5.2) and
//! [Parquet](https://github.com/apache/parquet-format/blob/master/Geospatial.md#bounding-box).
//!
//! The widest gap usually needs every longitude, but the builder keeps
//! only the lowest and highest longitude within each 1° band that has
//! any points. That's exact: if any band is empty, the widest gap spans
//! it and is at least 1° wide, wider than any gap within one band, so it
//! lies between two occupied bands and their stored values give its
//! exact ends. If every band is occupied, no gap is as wide as 2°, and
//! the box spans all longitudes. So memory grows with the number of
//! occupied bands, at most 360, not with the number of points.
//!
//! Latitudes are a plain min/max. The box bounds the vertices, not the
//! great-circle edges between them, which may bulge towards a pole;
//! like Parquet's own bounding boxes for planar geometries.

use std::collections::BTreeMap;

/// A bounding box in degrees. `west > east` if the box crosses the
/// antimeridian.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

/// Collects points and gives the narrowest [`Bounds`] around them; see
/// the module docs.
#[derive(Clone, Debug)]
pub struct BoundsBuilder {
    /// For each 1° band of longitude with points, counted from -180°,
    /// the lowest and highest longitude in it.
    bands: BTreeMap<u16, (f64, f64)>,
    south: f64,
    north: f64,
}

// Not derived: a derived `Default` would start `south` and `north` at
// 0, so that every box would reach the equator.
impl Default for BoundsBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl BoundsBuilder {
    pub fn new() -> Self {
        Self {
            bands: BTreeMap::new(),
            south: f64::INFINITY,
            north: f64::NEG_INFINITY,
        }
    }

    /// Adds a point. A longitude outside `[-180, 180]`, as in a ring
    /// unwrapped across the antimeridian, is wrapped into it first.
    /// Points with a coordinate that isn't finite are ignored.
    pub fn add(&mut self, lon: f64, lat: f64) {
        if !lon.is_finite() || !lat.is_finite() {
            return;
        }
        let lon = if (-180.0..=180.0).contains(&lon) {
            lon
        } else {
            (lon + 180.0).rem_euclid(360.0) - 180.0
        };
        // 180° itself goes into the last band.
        let band = ((lon + 180.0).floor() as u16).min(359);
        let entry = self.bands.entry(band).or_insert((lon, lon));
        entry.0 = entry.0.min(lon);
        entry.1 = entry.1.max(lon);
        self.south = self.south.min(lat);
        self.north = self.north.max(lat);
    }

    /// The narrowest box around the points, or `None` if there are none.
    pub fn bounds(&self) -> Option<Bounds> {
        let (&first, &(first_lo, _)) = self.bands.first_key_value()?;
        let (_, &(_, last_hi)) = self.bands.last_key_value()?;
        let (south, north) = (self.south, self.north);
        if first == 0 && self.bands.len() == 360 {
            return Some(Bounds {
                west: -180.0,
                south,
                east: 180.0,
                north,
            });
        }
        // Start with the gap over the antimeridian, so that a box that
        // doesn't need to cross it doesn't.
        let (mut west, mut east) = (first_lo, last_hi);
        let mut widest = first_lo + 360.0 - last_hi;
        let mut prev_hi = None;
        for &(lo, hi) in self.bands.values() {
            if let Some(prev_hi) = prev_hi
                && lo - prev_hi > widest
            {
                (west, east, widest) = (lo, prev_hi, lo - prev_hi);
            }
            prev_hi = Some(hi);
        }
        Some(Bounds {
            west,
            south,
            east,
            north,
        })
    }

    /// The bounds so far, leaving the builder empty.
    pub fn take(&mut self) -> Option<Bounds> {
        let bounds = self.bounds();
        *self = Self::new();
        bounds
    }
}

impl Extend<(f64, f64)> for BoundsBuilder {
    fn extend<I: IntoIterator<Item = (f64, f64)>>(&mut self, points: I) {
        for (lon, lat) in points {
            self.add(lon, lat);
        }
    }
}

impl FromIterator<(f64, f64)> for BoundsBuilder {
    fn from_iter<I: IntoIterator<Item = (f64, f64)>>(points: I) -> Self {
        let mut builder = Self::new();
        builder.extend(points);
        builder
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(points: &[(f64, f64)]) -> Option<[f64; 4]> {
        points
            .iter()
            .copied()
            .collect::<BoundsBuilder>()
            .bounds()
            .map(|b| [b.west, b.south, b.east, b.north])
    }

    #[test]
    fn empty() {
        assert_eq!(bounds(&[]), None);
    }

    #[test]
    fn plain() {
        assert_eq!(bounds(&[(8.5, 47.4)]), Some([8.5, 47.4, 8.5, 47.4]));
        assert_eq!(
            bounds(&[(8.5, 47.4), (-3.0, 40.0), (7.4, 46.9)]),
            Some([-3.0, 40.0, 8.5, 47.4])
        );
        // San Francisco, New York, Zurich: the widest gap is over the
        // Pacific.
        assert_eq!(
            bounds(&[(-122.4, 37.8), (8.5, 47.4), (-74.0, 40.7)]),
            Some([-122.4, 37.8, 8.5, 47.4])
        );
    }

    #[test]
    fn crosses_antimeridian() {
        // Fiji.
        let fiji = bounds(&[(178.4, -18.1), (-179.9, -16.5), (179.3, -17.0)]);
        assert_eq!(fiji, Some([178.4, -18.1, -179.9, -16.5]));
        // San Francisco, Zurich and Tokyo: the widest gap is between
        // Zurich and Tokyo, so the box goes from Tokyo east to Zurich.
        assert_eq!(
            bounds(&[(-122.4, 37.8), (139.7, 35.7), (8.5, 47.4)]),
            Some([139.7, 35.7, 8.5, 47.4])
        );
    }

    #[test]
    fn exact_within_bands() {
        // Two points in the same band as the widest gap's ends: the box
        // uses their exact longitudes, not the bands' edges.
        assert_eq!(
            bounds(&[(179.25, 0.0), (179.75, 1.0), (-179.6, 2.0), (-179.1, 3.0)]),
            Some([179.25, 0.0, -179.1, 3.0])
        );
    }

    #[test]
    fn whole_world() {
        let points: Vec<(f64, f64)> = (0..720)
            .map(|i| (-180.0 + f64::from(i) * 0.5, 0.0))
            .collect();
        assert_eq!(bounds(&points), Some([-180.0, 0.0, 180.0, 0.0]));
    }

    #[test]
    fn unwrapped_longitudes() {
        // A ring unwrapped across the antimeridian, as by
        // `geometry::unwrap_antimeridian`.
        assert_eq!(
            bounds(&[(179.0, 0.0), (181.0, 0.0), (182.0, 1.0)]),
            Some([179.0, 0.0, -178.0, 1.0])
        );
        // The same spot, written two ways: a box of no width on the
        // antimeridian.
        assert_eq!(
            bounds(&[(180.0, 0.0), (-180.0, 0.0)]),
            Some([180.0, 0.0, -180.0, 0.0])
        );
    }

    #[test]
    fn ignores_non_finite() {
        assert_eq!(
            bounds(&[(f64::NAN, 1.0), (1.0, f64::INFINITY), (2.0, 3.0)]),
            Some([2.0, 3.0, 2.0, 3.0])
        );
    }

    #[test]
    fn default_is_empty() {
        // Points north or south of the equator only: the box must not
        // reach the equator.
        let mut builder = BoundsBuilder::default();
        assert_eq!(builder.bounds(), None);
        builder.add(8.5, 47.4);
        builder.add(7.4, 46.9);
        let b = builder.bounds().expect("bounds");
        assert_eq!([b.west, b.south, b.east, b.north], [7.4, 46.9, 8.5, 47.4]);
        let mut builder = BoundsBuilder::default();
        builder.add(18.5, -34.0);
        builder.add(31.0, -25.7);
        let b = builder.bounds().expect("bounds");
        assert_eq!(
            [b.west, b.south, b.east, b.north],
            [18.5, -34.0, 31.0, -25.7]
        );
    }

    #[test]
    fn take_empties() {
        let mut builder: BoundsBuilder = [(178.0, 1.0), (-178.0, 2.0)].into_iter().collect();
        let b = builder.take().expect("bounds");
        assert_eq!(
            [b.west, b.south, b.east, b.north],
            [178.0, 1.0, -178.0, 2.0]
        );
        assert_eq!(builder.take(), None);
    }
}
