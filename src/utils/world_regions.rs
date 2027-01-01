//! Which region of the world a country is in, such as Latin America for
//! Colombia, for the project metrics. Not to be confused with
//! `countries::regions`, which are subdivisions of countries.

use std::collections::HashMap;
use std::sync::LazyLock;

/// The regions of the world that the project metrics are also summed
/// by, as UN M49 codes, with the ISO 3166-1 alpha-2 codes of their
/// countries and territories. Every country is in exactly one. From
/// Unicode CLDR 49's territory containment, which also places the codes
/// that M49 lacks, such as `XK`. Mexico, Central America, the Caribbean
/// and South America are `419`, so `021` is the rest of North America.
const REGIONS: [(&str, &str); 6] = [
    // Africa
    (
        "002",
        "AO BF BI BJ BW CD CF CG CI CM CV DJ DZ EA EG EH ER ET GA GH GM GN \
         GQ GW IC IO KE KM LR LS LY MA MG ML MR MU MW MZ NA NE NG RE RW SC \
         SD SH SL SN SO SS ST SZ TD TF TG TN TZ UG YT ZA ZM ZW",
    ),
    // Oceania
    (
        "009",
        "AC AQ AS AU CC CK CP CX DG FJ FM GU HM KI MH MP NC NF NR NU NZ PF \
         PG PN PW SB TA TK TO TV UM VU WF WS",
    ),
    // Northern America
    ("021", "BM CA GL PM US"),
    // Asia
    (
        "142",
        "AE AF AM AZ BD BH BN BT CN CY GE HK ID IL IN IQ IR JO JP KG KH KP \
         KR KW KZ LA LB LK MM MN MO MV MY NP OM PH PK PS QA SA SG SY TH TJ \
         TL TM TR TW UZ VN YE",
    ),
    // Europe
    (
        "150",
        "AD AL AT AX BA BE BG BY CH CQ CZ DE DK EE ES FI FO FR GB GG GI GR \
         HR HU IE IM IS IT JE LI LT LU LV MC MD ME MK MT NL NO PL PT RO RS \
         RU SE SI SJ SK SM UA VA XK",
    ),
    // Latin America and the Caribbean
    (
        "419",
        "AG AI AR AW BB BL BO BQ BR BS BV BZ CL CO CR CU CW DM DO EC FK GD \
         GF GP GS GT GY HN HT JM KN KY LC MF MQ MS MX NI PA PE PR PY SR SV \
         SX TC TT UY VC VE VG VI",
    ),
];

static WORLD_REGION_OF: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    REGIONS
        .iter()
        .flat_map(|(region, countries)| countries.split(' ').map(|c| (c, *region)))
        .collect()
});

/// The region, such as `419`, of the country with the ISO 3166-1 alpha-2
/// code `country`, such as `CO`; `None` for codes we don't know.
pub fn world_region_of(country: &str) -> Option<&'static str> {
    WORLD_REGION_OF.get(country).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::countries;

    #[test]
    fn test_world_region_of() {
        assert_eq!(world_region_of("CO"), Some("419"));
        assert_eq!(world_region_of("MX"), Some("419"));
        assert_eq!(world_region_of("US"), Some("021"));
        assert_eq!(world_region_of("CH"), Some("150"));
        assert_eq!(world_region_of("XK"), Some("150"));
        assert_eq!(world_region_of(""), None);
        assert_eq!(world_region_of("US-TX"), None);
    }

    #[test]
    fn test_every_country_in_one_region() {
        for country in countries::all() {
            let code = country.code();
            assert!(world_region_of(code).is_some(), "{code} is in no region");
        }
        let listed: usize = REGIONS.iter().map(|(_, c)| c.split(' ').count()).sum();
        assert_eq!(listed, WORLD_REGION_OF.len(), "a country is in two regions");
    }
}
