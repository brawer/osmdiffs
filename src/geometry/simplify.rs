//! How [`LineStitcher`](super::LineStitcher),
//! [`PolygonAssembler`](super::PolygonAssembler) and
//! [`PolygonUnion`](super::PolygonUnion) thin out a geometry that has more
//! coordinates than their budget allows.
//!
//! # Why Douglas–Peucker
//!
//! Each simplification pass uses the Douglas–Peucker algorithm, which
//! keeps every dropped vertex within the tolerance (`epsilon`, in
//! degrees) of the simplified line. The budget is met by passes of
//! growing tolerance, each pass at twice the one before, applied to the
//! result of the previous pass, so no point of the original geometry
//! ends up farther than twice the last tolerance from the result. That
//! bound matters because conflation measures how far an ATP point is
//! from a feature, and whether it lies inside.
//!
//! These builders used to simplify with `geo`'s topology-preserving
//! Visvalingam–Whyatt (`SimplifyVwPreserve`), which drops the vertices
//! that span the smallest triangles. That bounds no distance: a long,
//! thin part, such as a pier, a jetty or a narrow access road, spans
//! little area and could be cut off entirely, so a point on it would be
//! found outside the feature, by an unknown distance. The admin-unit
//! table, which promises that every point of a unit is found in it, ran
//! into exactly that (<https://github.com/brawer/osmdiffs/issues/1229>).
//!
//! Douglas–Peucker doesn't preserve topology: a simplified ring can
//! cross itself, or a hole can cross its shell. So a ring or polygon
//! whose simplified version is invalid keeps its previous shape for that
//! pass; the next pass, with a larger tolerance, tries again. Open lines
//! may cross themselves after simplifying; `LineStitcher::finish` cuts
//! them at their crossings anyway.
//!
//! Only geometries over the budget (2,000 coordinates by default) are
//! simplified at all, so small features keep every vertex.

use geo::algorithm::validation::Validation;
use geo::{Coord, Distance, Euclidean, Line, LineString, Polygon, Simplify};

/// The tolerance of the first simplification pass, in degrees: about
/// 1 cm. Each further pass doubles it.
pub(super) const INITIAL_EPSILON: f64 = 1e-7;

/// `line`, an open line, simplified by `epsilon` degrees. Its end points
/// stay where they are, so it still stitches to its neighbours.
pub(super) fn simplify_line(line: &LineString<f64>, epsilon: f64) -> LineString<f64> {
    line.simplify(epsilon)
}

/// `ring`, a closed ring, simplified by `epsilon` degrees; or `None` if
/// the simplified ring would cross itself.
///
/// Douglas–Peucker splits a closed ring at its first coordinate and the
/// point farthest from it, so once `epsilon` exceeds the ring's width it
/// would drop everything in between, leaving a degenerate line. In that
/// case the ring shrinks to the triangle of [`floor_triangle`] instead,
/// the smallest ring there is. A small ring therefore reaches its floor
/// of 4 coordinates rather than staying as it was; the distance bound
/// above doesn't hold for that last step, but such a ring is narrower
/// than `epsilon` anyway.
pub(super) fn simplify_ring(ring: &LineString<f64>, epsilon: f64) -> Option<LineString<f64>> {
    let simplified = shrink_ring(ring, epsilon);
    let polygon = Polygon::new(simplified, vec![]);
    polygon.is_valid().then(|| polygon.into_inner().0)
}

/// `polygon`, simplified by `epsilon` degrees, exterior and holes alike,
/// as in [`simplify_ring`]; or `None` if the result would not be a valid
/// polygon.
pub(super) fn simplify_polygon(polygon: &Polygon<f64>, epsilon: f64) -> Option<Polygon<f64>> {
    let exterior = shrink_ring(polygon.exterior(), epsilon);
    let interiors = polygon
        .interiors()
        .iter()
        .map(|r| shrink_ring(r, epsilon))
        .collect();
    let simplified = Polygon::new(exterior, interiors);
    simplified.is_valid().then_some(simplified)
}

/// `ring` simplified by Douglas–Peucker, or its [`floor_triangle`] if that
/// leaves fewer than 4 coordinates. Rings already at the floor, and
/// rings too degenerate for a triangle, come back as they were.
fn shrink_ring(ring: &LineString<f64>, epsilon: f64) -> LineString<f64> {
    if ring.0.len() <= 4 {
        return ring.clone();
    }
    let simplified = ring.simplify(epsilon);
    if simplified.0.len() >= 4 {
        return simplified;
    }
    floor_triangle(ring).unwrap_or_else(|| ring.clone())
}

/// The triangle that a closed `ring` shrinks to at its floor: its first
/// coordinate `a`, the coordinate `b` farthest from `a`, and the
/// coordinate farthest from the line `a`–`b`, in ring order so that the
/// triangle keeps the ring's orientation. `None` if all coordinates lie
/// on one line.
fn floor_triangle(ring: &LineString<f64>) -> Option<LineString<f64>> {
    let coords = &ring.0;
    let a = *coords.first()?;
    let dist2 = |c: &Coord<f64>| (c.x - a.x).powi(2) + (c.y - a.y).powi(2);
    let (ib, b) = coords
        .iter()
        .enumerate()
        .max_by(|(_, p), (_, q)| dist2(p).total_cmp(&dist2(q)))?;
    let line = Line::new(a, *b);
    let (ic, _) = coords
        .iter()
        .enumerate()
        .map(|(i, c)| (i, Euclidean.distance(*c, &line)))
        .max_by(|(_, p), (_, q)| p.total_cmp(q))?;
    if ic == 0 || ib == 0 || ic == ib || Euclidean.distance(coords[ic], &line) <= 0.0 {
        return None;
    }
    let (i, j) = (ib.min(ic), ib.max(ic));
    Some(LineString::new(vec![a, coords[i], coords[j], a]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::{Contains, Point};

    /// A pier 2 km long and 10 m wide sticks out of a square harbour
    /// with a wiggly shore. Visvalingam–Whyatt would drop the pier's
    /// tip first, since its triangles are the thinnest; Douglas–Peucker
    /// keeps every point within the tolerance.
    #[test]
    fn simplify_ring_keeps_thin_pier() {
        let w = 10.0 / 111_320.0;
        let mut coords: Vec<(f64, f64)> = Vec::new();
        // The shore wiggles by 1 m every 10 m along 1 km.
        for i in 0..100 {
            let x = i as f64 * 1e-4;
            coords.push((x, if i % 2 == 0 { 0.0 } else { 1e-5 }));
        }
        coords.extend([(0.01, 0.0), (0.01, 0.01)]);
        // The pier, pointing north from the middle of the top side.
        coords.extend([
            (0.005 + w, 0.01),
            (0.005 + w, 0.03),
            (0.005, 0.03),
            (0.005, 0.01),
        ]);
        coords.extend([(0.0, 0.01), (0.0, 0.0)]);
        let ring = LineString::from(coords);
        let epsilon = 2e-5;
        let simplified = simplify_ring(&ring, epsilon).expect("valid");
        assert!(simplified.0.len() < ring.0.len() / 4);
        let polygon = Polygon::new(simplified, vec![]);
        let tip = Point::new(0.005 + w / 2.0, 0.0299);
        assert!(polygon.contains(&tip), "pier tip cut off");
        for c in ring.coords() {
            let d = Euclidean.distance(&Point::from(*c), polygon.exterior());
            assert!(d <= epsilon * 1.000_001, "{c:?} moved by {d}");
        }
    }

    /// A ring that Douglas–Peucker would make cross itself is refused.
    #[test]
    fn simplify_ring_refuses_self_crossing() {
        // A square whose east side bulges out, with a spike from the
        // west side reaching into the bulge. Dropping the bulge's tip
        // straightens the east side right across the spike.
        let ring = LineString::from(vec![
            (0.0, 0.0),
            (10.0, 0.0),
            (11.0, 5.0),
            (10.0, 10.0),
            (0.0, 10.0),
            (0.0, 5.2),
            (10.5, 5.0),
            (0.0, 4.8),
            (0.0, 0.0),
        ]);
        assert!(Polygon::new(ring.clone(), vec![]).is_valid());
        let epsilon = 2.0;
        let simplified = ring.simplify(epsilon);
        assert_eq!(simplified.0.len(), 8);
        assert!(!Polygon::new(simplified, vec![]).is_valid());
        assert_eq!(simplify_ring(&ring, epsilon), None);
    }

    /// Once the tolerance exceeds a ring's size, it becomes a triangle
    /// with its orientation, rather than staying as it was.
    #[test]
    fn simplify_ring_shrinks_to_triangle() {
        use geo::Winding;
        let mut coords: Vec<(f64, f64)> = (0..50)
            .map(|i| {
                let t = i as f64 / 50.0 * std::f64::consts::TAU;
                (1e-4 * t.cos(), 1e-4 * t.sin())
            })
            .collect();
        coords.push(coords[0]);
        let ring = LineString::from(coords);
        assert!(ring.is_ccw());
        let simplified = simplify_ring(&ring, 1.0).expect("valid triangle");
        assert_eq!(simplified.0.len(), 4);
        assert!(simplified.is_ccw());

        // A ring at its floor stays as it is.
        assert_eq!(simplify_ring(&simplified, 1.0), Some(simplified.clone()));
    }
}
