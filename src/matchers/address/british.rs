//! One-line addresses in the United Kingdom that the general rules of
//! [super::split] don't take apart. See "United Kingdom" in
//! `docs/notes/2026-12-11-address-formats.md`.
//!
//! Most of them have no house number: a school on `Church Road`, a
//! supermarket on `Craven Way`, a charge point on `Hewitt Avenue`. Where
//! there are more parts, the street is among a unit, a retail park or
//! shopping centre, the village, the town, the county and the postcode:
//! `Unit 39, Liverpool Shopping Park, Edge Lane`, `Station Road,
//! Magherafelt, County Derry, BT45 5EY`, `Welby Street, Welby, Melton
//! Mowbray`. They take apart as Irish addresses do, with the
//! postcode, the counties and the country as understood; see
//! [super::irish].

use super::irish::{IrishSplit, Rules, is_office_name, lower, splits_by};
use super::postcode::osm_postcode;

/// Last words of British street names that Irish ones don't end with,
/// lowercase: `Kings Mews`, `Moor Gate`, `Bell Wynd`, `Hill Brae`,
/// `Dolphin Approach`.
const STREET_TYPES: &[&str] = &[
    "approach",
    "brae",
    "causeway",
    "chase",
    "circus",
    "croft",
    "drove",
    "embankment",
    "gate",
    "loan",
    "meadow",
    "meadows",
    "mews",
    "path",
    "promenade",
    "vale",
    "wharf",
    "wynd",
    "yard",
];

/// Counties of England, Wales, Scotland and Northern Ireland, as
/// AllThePlaces gives them after the town, lowercase: the ceremonial
/// counties of England and their abbreviations, the principal areas of
/// Wales and the council areas of Scotland, with the former counties
/// and regions that addresses still name. Names that are also of a
/// town (`Falkirk`, `Antrim`, `Swansea`) aren't here, since the town
/// may be the only part with a street's name; NI's counties come as
/// `County Down` and `Co. Antrim`.
const COUNTIES: &[&str] = &[
    "aberdeenshire",
    "angus",
    "anglesey",
    "argyll",
    "argyll and bute",
    "avon",
    "ayrshire",
    "beds",
    "bedfordshire",
    "berks",
    "berkshire",
    "blaenau gwent",
    "bucks",
    "buckinghamshire",
    "caerphilly",
    "cambs",
    "cambridgeshire",
    "carmarthenshire",
    "ceredigion",
    "cheshire",
    "clackmannanshire",
    "cleveland",
    "clwyd",
    "conwy",
    "cornwall",
    "county durham",
    "cumbria",
    "denbighshire",
    "derbyshire",
    "devon",
    "dorset",
    "dumfries and galloway",
    "dumfriesshire",
    "dunbartonshire",
    "dyfed",
    "east ayrshire",
    "east dunbartonshire",
    "east lothian",
    "east renfrewshire",
    "east riding of yorkshire",
    "east sussex",
    "east yorkshire",
    "essex",
    "fife",
    "flintshire",
    "glamorgan",
    "glos",
    "gloucestershire",
    "grampian",
    "greater london",
    "greater manchester",
    "gwent",
    "gwynedd",
    "hants",
    "hampshire",
    "herefordshire",
    "herts",
    "hertfordshire",
    "highland",
    "humberside",
    "inverclyde",
    "isle of anglesey",
    "isle of wight",
    "kent",
    "lanarkshire",
    "lancs",
    "lancashire",
    "leics",
    "leicestershire",
    "lincs",
    "lincolnshire",
    "lothian",
    "merseyside",
    "mid glamorgan",
    "middlesex",
    "midlothian",
    "monmouthshire",
    "moray",
    "neath port talbot",
    "norfolk",
    "north ayrshire",
    "north humberside",
    "north lanarkshire",
    "north yorkshire",
    "northants",
    "northamptonshire",
    "northumberland",
    "notts",
    "nottinghamshire",
    "orkney",
    "orkney islands",
    "oxon",
    "oxfordshire",
    "pembrokeshire",
    "perth and kinross",
    "perthshire",
    "powys",
    "renfrewshire",
    "rhondda cynon taf",
    "rutland",
    "scottish borders",
    "shetland",
    "shetland islands",
    "shropshire",
    "somerset",
    "south ayrshire",
    "south glamorgan",
    "south humberside",
    "south lanarkshire",
    "south yorkshire",
    "staffs",
    "staffordshire",
    "stirlingshire",
    "strathclyde",
    "suffolk",
    "surrey",
    "tayside",
    "torfaen",
    "tyne and wear",
    "vale of glamorgan",
    "warks",
    "warwickshire",
    "west dunbartonshire",
    "west glamorgan",
    "west lothian",
    "west midlands",
    "west sussex",
    "west yorkshire",
    "western isles",
    "wilts",
    "wiltshire",
    "worcs",
    "worcestershire",
    "yorkshire",
];

const BRITISH: Rules = Rules {
    understood: is_understood,
    skipped: is_office_name,
    street_types: STREET_TYPES,
    suffixes: true,
};

/// The ways to read `line` as an address in the United Kingdom, the
/// likeliest first, as [super::irish_splits] reads Irish ones: whole
/// parts with a street type, with the house number before them, if any;
/// the starts of parts up to a type; then the ends of parts with a type
/// (`Lombard Street` of `Unit 4 Tannery Retail Park Lombard Street`);
/// then untyped parts. Whether the street exists is up to the caller's
/// lookup.
pub(crate) fn british_splits(line: &str) -> Vec<IrishSplit<'_>> {
    splits_by(line, &BRITISH)
}

/// Whether `part` needs no tag of its own in the UK: a postcode (`NE61
/// 1PA`), a county (`Kent`, `County Derry`, `Co. Antrim`), the country
/// (`United Kingdom`, `England`, `GB`), or `Unknown`, as `yeep_gb`
/// gives it for the county it doesn't know.
fn is_understood(part: &str) -> bool {
    let l = lower(part.trim());
    let l = l.trim_end_matches('.');
    if osm_postcode(l, "GB").is_some() || COUNTIES.contains(&l) {
        return true;
    }
    if matches!(
        l,
        "united kingdom"
            | "uk"
            | "u.k"
            | "gb"
            | "great britain"
            | "england"
            | "scotland"
            | "wales"
            | "northern ireland"
            | "unknown"
            | "n/a"
    ) {
        return true;
    }
    if let Some(rest) = l
        .strip_prefix("co. ")
        .or_else(|| l.strip_prefix("co "))
        .or_else(|| l.strip_prefix("county "))
    {
        return !rest.is_empty() && !rest.bytes().any(|b| b.is_ascii_digit());
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn splits(line: &str) -> Vec<(&str, Option<&str>)> {
        british_splits(line)
            .into_iter()
            .map(|s| (s.street, s.housenumber))
            .collect()
    }

    #[test]
    fn test_british_splits() {
        assert_eq!(splits("Church Road"), [("Church Road", None)]);
        assert_eq!(
            splits("Station Road, Magherafelt, County Derry, BT45 5EY"),
            [("Station Road", None)]
        );
        assert_eq!(
            splits("Unit 39, Liverpool Shopping Park, Edge Lane"),
            [("Liverpool Shopping Park", None), ("Edge Lane", None)]
        );
        assert_eq!(
            splits("Unit 4 Tannery Retail Park Lombard Street"),
            [
                ("Tannery Retail Park Lombard Street", None),
                ("Tannery Retail Park", None),
                ("Park Lombard Street", None),
                ("Lombard Street", None),
            ]
        );
        assert_eq!(splits("Kings Mews, Ripon")[0], ("Kings Mews", None));
        assert_eq!(
            splits("Esso, 47 London Road, Deal, Kent, Unknown, CT14 9TF")[0],
            ("London Road", Some("47"))
        );
        // The town, last, isn't tried as a street.
        assert_eq!(
            splits("Welby Street, Welby, Melton Mowbray"),
            [("Welby Street", None), ("Welby", None)]
        );
    }

    #[test]
    fn test_understood() {
        let s =
            &british_splits("Springbank Road, Renfrewshire, Paisley, PA3 2PA, United Kingdom")[0];
        assert_eq!(s.understood, ["Renfrewshire", "PA3 2PA", "United Kingdom"]);
        assert!(is_understood("Co. Antrim"));
        assert!(is_understood("sw1a 1aa"));
        assert!(is_understood("West Midlands"));
        assert!(!is_understood("London"));
        assert!(!is_understood("Kent Road"));
    }
}
