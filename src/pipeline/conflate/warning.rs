//! The `warnings` column of `conflated.parquet`: what a human reviewer
//! should check before taking a row's data into OSM, such as an address
//! whose street may be on another side of town
//! ([brawer/osmdiffs#1271](https://github.com/brawer/osmdiffs/issues/1271)).
//! Most rows have none. See [crate::pipeline::warning] for the shape,
//! which `edits.parquet` shares.

use super::writer::MatchInfo;
use crate::pipeline::osm::{decode_feature_id, osm_type_str};
pub(super) use crate::pipeline::warning::Warning;
use crate::places::Place;

/// We moved the ATP position before matching. Its params are the cause,
/// today only [GOOGLE_CAMERA], and the shift in degrees of longitude
/// east, such as `["google_camera", "0.0001234"]`.
pub(super) const POSITION_CORRECTED: &str = "position_corrected";

/// The place is likely not where AllThePlaces put it, but we left it
/// there, since it matched nothing in OSM at either position. Today only
/// for a spider whose positions are often Google Maps camera centers.
/// Its params are those of [POSITION_CORRECTED]: the cause, and by how
/// many degrees of longitude east the place likely is
/// ([brawer/osmdiffs#1343](https://github.com/brawer/osmdiffs/issues/1343)).
pub(super) const POSITION_SUSPECT: &str = "position_suspect";

/// The cause of [POSITION_CORRECTED] and [POSITION_SUSPECT] for a position that the spider
/// took from a Google Maps camera center; see `atp::camera`.
const GOOGLE_CAMERA: &str = "google_camera";

/// We converted the ATP position from a Chinese coordinate system to
/// WGS-84. Its param is the system the spider used, `gcj02` or `bd09`;
/// see `atp::datum`.
pub(super) const DATUM_CONVERTED: &str = "datum_converted";

/// The warnings about where the ATP position of a row came from:
/// [DATUM_CONVERTED] if `atp` was converted from another datum at
/// import, [POSITION_CORRECTED] if `matching` was made at a corrected
/// position, and [POSITION_SUSPECT] if the place likely is elsewhere.
pub(super) fn position_warnings(atp: Option<&Place>, matching: &MatchInfo) -> Vec<Warning> {
    let mut warnings = Vec::new();
    if let Some(datum) = atp.and_then(|a| a.converted_from.as_deref()) {
        warnings.push(Warning::with_param(DATUM_CONVERTED, datum));
    }
    if matching.position.as_deref() == Some("google_camera_coords")
        && let Some(shift) = matching.position_shift_deg
    {
        warnings.push(Warning::new(
            POSITION_CORRECTED,
            vec![GOOGLE_CAMERA.to_string(), format_shift(shift)],
        ));
    }
    if let Some(shift) = matching.likely_shift_deg {
        warnings.push(Warning::new(
            POSITION_SUSPECT,
            vec![GOOGLE_CAMERA.to_string(), format_shift(shift)],
        ));
    }
    warnings
}

/// `shift`, in degrees, rounded to 1e-7 degrees, about 1 cm, so that
/// the param holds no float32 noise, as `position_shift_deg` in the
/// tiles.
fn format_shift(shift: f32) -> String {
    let rounded = (f64::from(shift) * 1e7).round() / 1e7;
    format!("{rounded}")
}

/// An OSM element by its feature ID (`encode_feature_id`) as people
/// write it, such as `way/123` or `relation/456`; `None` for 0, which
/// stands for no element.
pub(super) fn osm_element(feature_id: u64) -> Option<String> {
    let (member_type, id) = decode_feature_id(feature_id)?;
    Some(format!("{}/{id}", osm_type_str(member_type)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::osm::encode_feature_id;
    use osm_pbf_iter::RelationMemberType;

    #[test]
    fn test_osm_element() {
        let way = encode_feature_id(RelationMemberType::Way, 123);
        assert_eq!(osm_element(way).as_deref(), Some("way/123"));
        let rel = encode_feature_id(RelationMemberType::Relation, 456);
        assert_eq!(osm_element(rel).as_deref(), Some("relation/456"));
        assert_eq!(osm_element(0), None);
    }

    fn place(converted_from: Option<&str>) -> Place {
        let point = geo::Coord { x: 116.4, y: 39.9 };
        let mut place = Place::new(
            &point,
            "starbucks_cn".to_string(),
            crate::matchers::MatchMask(1),
            Vec::new(),
            &geo::Geometry::Point(point.into()),
            crate::utils::UtcTimestamp(time::UtcDateTime::from_unix_timestamp(0).unwrap()),
        )
        .expect("valid place");
        place.converted_from = converted_from.map(str::to_string);
        place
    }

    #[test]
    fn test_position_warnings() {
        let same = MatchInfo::same(0.9, "brand", crate::matchers::Rules::default());
        assert!(position_warnings(Some(&place(None)), &same).is_empty());
        assert!(position_warnings(None, &same).is_empty());
        assert_eq!(
            position_warnings(Some(&place(Some("gcj02"))), &same),
            [Warning::with_param(DATUM_CONVERTED, "gcj02")]
        );
        let camera = same.at_camera_corrected(0.002_211_6);
        assert_eq!(
            position_warnings(Some(&place(None)), &camera),
            [Warning::new(
                POSITION_CORRECTED,
                vec!["google_camera".to_string(), "0.0022116".to_string()]
            )]
        );
        let both = position_warnings(Some(&place(Some("bd09"))), &camera);
        let codes: Vec<&str> = both.iter().map(|w| w.code.as_str()).collect();
        assert_eq!(codes, [DATUM_CONVERTED, POSITION_CORRECTED]);
    }

    #[test]
    fn test_position_suspect() {
        let missing = MatchInfo::missing_in_osm();
        assert!(position_warnings(Some(&place(None)), &missing).is_empty());
        let suspect = MatchInfo::missing_in_osm().with_likely_shift(Some(0.002_211_6));
        assert_eq!(
            position_warnings(Some(&place(None)), &suspect),
            [Warning::new(
                POSITION_SUSPECT,
                vec!["google_camera".to_string(), "0.0022116".to_string()]
            )]
        );
        let none = MatchInfo::missing_in_osm().with_likely_shift(None);
        assert!(position_warnings(Some(&place(None)), &none).is_empty());
    }

    #[test]
    fn test_format_shift() {
        assert_eq!(format_shift(0.000_123_4), "0.0001234");
        assert_eq!(format_shift(-0.0022), "-0.0022");
    }
}
