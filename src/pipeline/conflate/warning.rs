//! The `warnings` column of `conflated.parquet`: what a human reviewer
//! should check before taking a row's data into OSM, such as an address
//! whose street may be on another side of town
//! ([brawer/osmdiffs#1271](https://github.com/brawer/osmdiffs/issues/1271)).
//! Most rows have none. See [crate::pipeline::warning] for the shape,
//! which `edits.parquet` shares.

use crate::pipeline::osm::{decode_feature_id, osm_type_str};
pub(super) use crate::pipeline::warning::Warning;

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
}
