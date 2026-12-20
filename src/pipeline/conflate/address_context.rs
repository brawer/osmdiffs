//! The spatial context of a feature's address, for `address.context` in
//! `conflated.parquet`: what a formatter needs to write the address
//! besides the feature's own `addr:*` tags. For now, that is the
//! country's code; more is to come.
//!
//! It is looked up at the centroid of the matched OSM feature, or else
//! at the location of the AllThePlaces feature, which is usually less
//! accurate.

use crate::utils::countries::country;

/// The `address.context` of a row.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, deepsize::DeepSizeOf, serde::Deserialize, serde::Serialize,
)]
pub(super) struct AddressContext {
    /// The ISO 3166-1 alpha-2 code of the country, such as `CH`.
    pub(super) country_code: Option<String>,
}

impl AddressContext {
    /// The context of a feature at `lat`, `lng`, or `None` if nothing
    /// is known there, such as out at sea.
    pub(super) fn at(lat: f64, lng: f64) -> Option<AddressContext> {
        let country_code = country(lng, lat).map(|c| c.code().to_string());
        country_code
            .is_some()
            .then_some(AddressContext { country_code })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_at() {
        let code = |lat, lng| AddressContext::at(lat, lng).and_then(|c| c.country_code);
        assert_eq!(code(47.37, 8.54).as_deref(), Some("CH"));
        assert_eq!(code(35.68, 139.69).as_deref(), Some("JP"));
        assert_eq!(AddressContext::at(40.0, -30.0), None); // Atlantic
    }
}
