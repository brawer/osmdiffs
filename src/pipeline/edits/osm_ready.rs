//! AllThePlaces' tags as we would write them to OSM, as if the spider
//! had given them that way: for the `part: "atp"` features of
//! `conflated.pmtiles`, so that the web app can compare them with
//! OSM's by plain string equality and offer them as an edit
//! ([brawer/osmdiffs#1175](https://github.com/brawer/osmdiffs/issues/1175)).
//!
//! Each value is cleaned with the function that writes the `new` of a
//! change, so that whenever the edits suggest AllThePlaces' value for a
//! key, that `new` equals the cleaned value byte for byte. Whether a
//! value is suggested at all is not decided here: placeholders, values
//! that places far apart share and a brand's home page are cleaned like
//! any other.

use super::{Tags, collection_times, contact, opening_hours};
use crate::matchers::address::{is_understood_unit, osm_unit};
use crate::pipeline::warning::Warning;

/// The keys of the state-level unit. If the `address` column has
/// either, it replaces both of ATP's: ATP's `addr:state=東京都` becomes
/// `addr:province=東京都` ([brawer/osmdiffs#1185](https://github.com/brawer/osmdiffs/issues/1185)).
const STATE_KEYS: [&str; 2] = ["addr:state", "addr:province"];

/// The address keys that the `address` column replaces: it gives the
/// street and house number, which ATP may have written as one line in
/// `addr:street_address` or `addr:full`.
const REPLACED_ADDRESS_KEYS: [&str; 4] = [
    "addr:street",
    "addr:housenumber",
    "addr:street_address",
    "addr:full",
];

/// `atp`, the tags of an AllThePlaces feature, as we would write them
/// to OSM, sorted by key. `address` is the row's `address` column, if
/// any: its `addr:street` (spelled as in OSM) and `addr:housenumber`
/// then replace ATP's street, house number and one-line address, its
/// `addr:city` (as OSM spells the city around the feature) replaces
/// ATP's, its
/// `addr:state` or `addr:province` (ATP's own, as OSM writes it in the
/// country, or the Swiss canton of a city such as `Stalden (VS)`)
/// replaces ATP's `addr:state` and `addr:province`, and
/// its `addr:unit`, `addr:building`, `addr:floor` and `addr:postcode`, found in that line, are added
/// unless ATP has its own, and so is `addr:place`, the housing estate
/// of a Bulgarian block address such as `ж.к. Люлин 6, бл. 612`. ATP's own `addr:unit` loses its unit word
/// (`Suite 100` gives `100`), as in the `address` column, but where ATP's
/// `addr:country` is the US or Canada, it keeps it in one spelling (`Ste
/// 100` gives `Suite 100`).
/// Other address parts, such as `addr:postcode`, stay. Values are trimmed,
/// and empty ones dropped.
pub(crate) fn osm_ready_tags(atp: &Tags, address: Option<&Tags>) -> Tags {
    let us_or_canada = atp.iter().any(|(k, v)| {
        k == "addr:country" && matches!(v.trim().to_ascii_uppercase().as_str(), "US" | "CA")
    });
    let mut out: Tags = atp
        .iter()
        .filter(|(k, _)| address.is_none() || !REPLACED_ADDRESS_KEYS.contains(&k.as_str()))
        .filter(|(k, _)| {
            k != "addr:city" || !address.is_some_and(|a| a.iter().any(|(a, _)| a == k))
        })
        .filter(|(k, _)| {
            !STATE_KEYS.contains(&k.as_str())
                || !address.is_some_and(|a| a.iter().any(|(a, _)| STATE_KEYS.contains(&a.as_str())))
        })
        .filter_map(|(k, v)| Some((k.clone(), osm_ready_value(k, v, us_or_canada)?)))
        .collect();
    if let Some(address) = address {
        out.extend(
            address
                .iter()
                .filter(|(k, v)| {
                    (k == "addr:street"
                        || k == "addr:housenumber"
                        || k == "addr:city"
                        || STATE_KEYS.contains(&k.as_str())
                        || ((k == "addr:unit"
                            || k == "addr:building"
                            || k == "addr:floor"
                            || k == "addr:place"
                            || k == "addr:postcode")
                            && !atp.iter().any(|(a, _)| a == k)))
                        && !v.trim().is_empty()
                })
                .map(|(k, v)| (k.clone(), v.trim().to_string())),
        );
    }
    out.sort();
    out
}

/// Warnings about `atp`'s tags that [osm_ready_tags] couldn't clean,
/// for an editor to look at before taking them: `unparsed_unit` where
/// ATP's own `addr:unit` is more than unit numbers, such as `Level 2`,
/// `Westfield` or `Level 2, Shop 5`, and so stays as written
/// ([brawer/osmdiffs#1207](https://github.com/brawer/osmdiffs/issues/1207)),
/// and `invalid_phone` or `phone_without_country` for a phone or fax
/// number that isn't valid and so stays as written
/// ([brawer/osmdiffs#1177](https://github.com/brawer/osmdiffs/issues/1177)).
pub(crate) fn osm_ready_warnings(atp: &Tags) -> Vec<Warning> {
    let mut out = Vec::new();
    if atp
        .iter()
        .any(|(k, v)| k == "addr:unit" && !v.trim().is_empty() && !is_understood_unit(v))
    {
        out.push(Warning::bare(UNPARSED_UNIT));
    }
    let country = atp
        .iter()
        .find(|(k, _)| k == "addr:country")
        .map(|(_, v)| v.as_str());
    for (k, v) in atp {
        if matches!(
            k.as_str(),
            "phone" | "fax" | "contact:phone" | "contact:fax"
        ) {
            out.extend(super::contact::invalid_number_warnings(k, v, country));
        }
    }
    out
}

/// See [osm_ready_warnings].
pub(crate) const UNPARSED_UNIT: &str = "unparsed_unit";

/// ATP's `value` for `key` as we would write it to OSM, or `None` if
/// it is empty. `us_or_canada` keeps the word of a unit.
fn osm_ready_value(key: &str, value: &str, us_or_canada: bool) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let cleaned = match key.strip_prefix("contact:").unwrap_or(key) {
        "phone" | "fax" => Some(contact::format_phone(value)),
        _ if key == "opening_hours" => opening_hours::osm_ready(value),
        _ if key == "collection_times" => collection_times::osm_ready(value),
        // `Suite 100` as `100`, as the `address` column writes it.
        _ if key == "addr:unit" => Some(osm_unit(value, us_or_canada)),
        _ => None,
    };
    Some(cleaned.unwrap_or_else(|| value.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(t: &[(&str, &str)]) -> Tags {
        t.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn state_from_the_address_column() {
        let atp = tags(&[
            ("addr:state", "東京都"),
            ("addr:housenumber", "1"),
            ("addr:street", "x"),
        ]);
        let address = tags(&[
            ("addr:housenumber", "1"),
            ("addr:province", "東京都"),
            ("addr:street", "x"),
        ]);
        assert_eq!(
            osm_ready_tags(&atp, Some(&address)),
            tags(&[
                ("addr:housenumber", "1"),
                ("addr:province", "東京都"),
                ("addr:street", "x"),
            ])
        );
        // Without a state in the column, ATP's stays.
        let address = tags(&[("addr:housenumber", "1"), ("addr:street", "x")]);
        assert_eq!(
            osm_ready_tags(&atp, Some(&address)),
            tags(&[
                ("addr:housenumber", "1"),
                ("addr:state", "東京都"),
                ("addr:street", "x"),
            ])
        );
    }

    #[test]
    fn city_from_the_address_column() {
        let atp = tags(&[
            ("addr:street", "Kaiserdamm"),
            ("addr:housenumber", "1"),
            ("addr:city", "Charlottenburg"),
        ]);
        let address = tags(&[
            ("addr:city", "Berlin"),
            ("addr:housenumber", "1"),
            ("addr:street", "Kaiserdamm"),
        ]);
        assert_eq!(
            osm_ready_tags(&atp, Some(&address)),
            tags(&[
                ("addr:city", "Berlin"),
                ("addr:housenumber", "1"),
                ("addr:street", "Kaiserdamm"),
            ])
        );
        // Without a city in the column, ATP's stays.
        let address = tags(&[("addr:housenumber", "1"), ("addr:street", "Kaiserdamm")]);
        assert_eq!(
            osm_ready_tags(&atp, Some(&address)),
            tags(&[
                ("addr:city", "Charlottenburg"),
                ("addr:housenumber", "1"),
                ("addr:street", "Kaiserdamm"),
            ])
        );
    }

    #[test]
    fn address_from_the_address_column() {
        let atp = tags(&[
            ("addr:street_address", "Müllerstr. 10"),
            ("addr:postcode", "13353"),
            ("addr:city", "Berlin"),
            ("phone", "030 4508 1234"),
            ("addr:country", "DE"),
        ]);
        let address = tags(&[("addr:housenumber", "10"), ("addr:street", "Müllerstraße")]);
        assert_eq!(
            osm_ready_tags(&atp, Some(&address)),
            tags(&[
                ("addr:city", "Berlin"),
                ("addr:country", "DE"),
                ("addr:housenumber", "10"),
                ("addr:postcode", "13353"),
                ("addr:street", "Müllerstraße"),
                // Without a country code, the number doesn't parse.
                ("phone", "030 4508 1234"),
            ])
        );
    }

    #[test]
    fn milestone_stays_in_the_address_column() {
        let atp = tags(&[
            ("addr:street_address", "М2 (70 км, слева)"),
            ("addr:country", "RU"),
        ]);
        let address = tags(&[
            ("addr:milestone", "70"),
            ("addr:street", "М-2 «Крым», 70-й километр"),
        ]);
        assert_eq!(
            osm_ready_tags(&atp, Some(&address)),
            tags(&[
                ("addr:country", "RU"),
                ("addr:street", "М-2 «Крым», 70-й километр"),
            ])
        );
    }

    #[test]
    fn estate_block() {
        let atp = tags(&[
            ("addr:street_address", "ж.к. Люлин 6, бл. 612"),
            ("addr:city", "София"),
        ]);
        let address = tags(&[
            ("addr:housenumber", "бл. 612"),
            ("addr:place", "ж.к. Люлин 6"),
        ]);
        assert_eq!(
            osm_ready_tags(&atp, Some(&address)),
            tags(&[
                ("addr:city", "София"),
                ("addr:housenumber", "бл. 612"),
                ("addr:place", "ж.к. Люлин 6"),
            ])
        );
    }

    #[test]
    fn address_replaces_street_and_full() {
        let atp = tags(&[
            ("addr:street", "Bahnhofstr."),
            ("addr:housenumber", "12a"),
            ("addr:full", "Bahnhofstr. 12a, 8001 Zürich"),
        ]);
        let address = tags(&[
            ("addr:housenumber", "12a"),
            ("addr:street", "Bahnhofstrasse"),
        ]);
        assert_eq!(
            osm_ready_tags(&atp, Some(&address)),
            tags(&[
                ("addr:housenumber", "12a"),
                ("addr:street", "Bahnhofstrasse")
            ])
        );
    }

    #[test]
    fn building_from_the_address_column() {
        let atp = tags(&[("addr:street_address", "6702 Main St Bldg B, Unit 204")]);
        let address = tags(&[
            ("addr:building", "B"),
            ("addr:housenumber", "6702"),
            ("addr:street", "Main Street"),
            ("addr:unit", "204"),
        ]);
        assert_eq!(osm_ready_tags(&atp, Some(&address)), address);
    }

    #[test]
    fn unit_from_the_address_column() {
        let atp = tags(&[("addr:street_address", "Shop 4, 12 Main St")]);
        let address = tags(&[
            ("addr:housenumber", "12"),
            ("addr:street", "Main Street"),
            ("addr:unit", "4"),
        ]);
        let expected = tags(&[
            ("addr:housenumber", "12"),
            ("addr:street", "Main Street"),
            ("addr:unit", "4"),
        ]);
        assert_eq!(osm_ready_tags(&atp, Some(&address)), expected);
        // ATP's own `addr:unit` wins.
        let atp = tags(&[("addr:street_address", "12 Main St"), ("addr:unit", "4")]);
        assert_eq!(osm_ready_tags(&atp, Some(&address)), expected);
        // ... without its unit word, as the `address` column has it.
        let atp = tags(&[
            ("addr:street_address", "12 Main St"),
            ("addr:unit", "Shop 4"),
        ]);
        assert_eq!(osm_ready_tags(&atp, Some(&address)), expected);
    }

    #[test]
    fn warns_about_unparsed_units() {
        let warnings = |unit| osm_ready_warnings(&tags(&[("shop", "bakery"), ("addr:unit", unit)]));
        assert!(warnings("Suite 100").is_empty());
        assert!(warnings("100").is_empty());
        assert!(warnings("7;8").is_empty());
        assert!(warnings(" ").is_empty());
        assert_eq!(warnings("Level 2"), [Warning::bare(UNPARSED_UNIT)]);
        assert_eq!(warnings("Level 2, Shop 5"), [Warning::bare(UNPARSED_UNIT)]);
        assert!(osm_ready_warnings(&tags(&[("shop", "bakery")])).is_empty());
        assert_eq!(
            osm_ready_warnings(&tags(&[
                ("shop", "bakery"),
                ("contact:phone", "0800 FLOWERS")
            ])),
            [Warning::new(
                "invalid_phone",
                vec!["contact:phone".to_string(), "0800 FLOWERS".to_string()]
            )]
        );
    }

    #[test]
    fn atp_unit_without_unit_word() {
        let atp = tags(&[("addr:unit", " Suite 100 ")]);
        assert_eq!(osm_ready_tags(&atp, None), tags(&[("addr:unit", "100")]));
        // In the US and Canada, with its word in one spelling (#1294).
        let atp = tags(&[("addr:country", "US"), ("addr:unit", "Ste 100")]);
        assert_eq!(
            osm_ready_tags(&atp, None),
            tags(&[("addr:country", "US"), ("addr:unit", "Suite 100")])
        );
        let atp = tags(&[("addr:unit", "Shop No. 7 & 8")]);
        assert_eq!(osm_ready_tags(&atp, None), tags(&[("addr:unit", "7;8")]));
        let atp = tags(&[("addr:unit", "Level 2, Shop 5")]);
        assert_eq!(
            osm_ready_tags(&atp, None),
            tags(&[("addr:unit", "Level 2, Shop 5")])
        );
    }

    #[test]
    fn floor_from_the_address_column() {
        let atp = tags(&[("addr:street_address", "Hauptstrasse 5, 2. OG")]);
        let address = tags(&[
            ("addr:floor", "2"),
            ("addr:housenumber", "5"),
            ("addr:street", "Hauptstrasse"),
        ]);
        assert_eq!(osm_ready_tags(&atp, Some(&address)), address);
        // ATP's own `addr:floor` wins.
        let atp = tags(&[
            ("addr:floor", "3"),
            ("addr:street_address", "Hauptstrasse 5"),
        ]);
        let expected = tags(&[
            ("addr:floor", "3"),
            ("addr:housenumber", "5"),
            ("addr:street", "Hauptstrasse"),
        ]);
        assert_eq!(osm_ready_tags(&atp, Some(&address)), expected);
    }

    #[test]
    fn postcode_from_the_address_column() {
        let atp = tags(&[("addr:full", "Weiherweg 1, 8200 Schaffhausen")]);
        let address = tags(&[
            ("addr:housenumber", "1"),
            ("addr:postcode", "8200"),
            ("addr:street", "Weiherweg"),
        ]);
        assert_eq!(osm_ready_tags(&atp, Some(&address)), address);
        // ATP's own `addr:postcode` wins.
        let atp = tags(&[
            ("addr:full", "Weiherweg 1, 8200 Schaffhausen"),
            ("addr:postcode", "8201"),
        ]);
        let expected = tags(&[
            ("addr:housenumber", "1"),
            ("addr:postcode", "8201"),
            ("addr:street", "Weiherweg"),
        ]);
        assert_eq!(osm_ready_tags(&atp, Some(&address)), expected);
    }

    #[test]
    fn without_address_column_the_address_stays() {
        let atp = tags(&[
            ("addr:street_address", "Corner of Main St and 1st Ave"),
            ("addr:city", "Springfield"),
        ]);
        assert_eq!(osm_ready_tags(&atp, None), {
            let mut t = atp.clone();
            t.sort();
            t
        });
    }

    #[test]
    fn phone_numbers_in_international_format() {
        let atp = tags(&[
            ("phone", "+49 30 4508 1234"),
            ("contact:fax", "+41441234567"),
            ("contact:mobile", "+41791234567"),
        ]);
        assert_eq!(
            osm_ready_tags(&atp, None),
            tags(&[
                ("contact:fax", "+41 44 123 45 67"),
                ("contact:mobile", "+41791234567"),
                ("phone", "+49 30 45081234"),
            ])
        );
    }

    #[test]
    fn invalid_phone_stays() {
        let atp = tags(&[("phone", "+41 44 123 45 67;0800 FLOWERS")]);
        assert_eq!(
            osm_ready_tags(&atp, None),
            tags(&[("phone", "+41 44 123 45 67;0800 FLOWERS")])
        );
    }

    #[test]
    fn website_and_email_are_trimmed() {
        let atp = tags(&[
            ("website", " https://example.ch/filiale/zuerich "),
            ("email", "Info@Example.ch"),
            ("name", ""),
        ]);
        assert_eq!(
            osm_ready_tags(&atp, None),
            tags(&[
                ("email", "Info@Example.ch"),
                ("website", "https://example.ch/filiale/zuerich"),
            ])
        );
    }

    #[test]
    fn opening_hours_in_osm_notation() {
        let atp = tags(&[(
            "opening_hours",
            "Mo 08:00-18:00; Tu 08:00-18:00; We-Fr 08:00-18:00",
        )]);
        assert_eq!(
            osm_ready_tags(&atp, None),
            tags(&[("opening_hours", "Mo-Fr 08:00-18:00")])
        );
        let unparsed = tags(&[("opening_hours", "Apr-Oct Mo-Fr 08:00-18:00")]);
        assert_eq!(osm_ready_tags(&unparsed, None), unparsed);
    }

    #[test]
    fn collection_times_in_osm_notation() {
        let atp = tags(&[("collection_times", "Mo 17:00; Tu-Fr 17:00; Sa 11:00")]);
        assert_eq!(
            osm_ready_tags(&atp, None),
            tags(&[("collection_times", "Mo-Fr 17:00; Sa 11:00")])
        );
    }

    /// Whenever the edits suggest ATP's value for a key, `new` equals
    /// the cleaned ATP value.
    #[test]
    fn matches_the_new_of_a_change() {
        use crate::matchers::contact::Nondescript;
        use std::collections::HashSet;
        let atp = tags(&[
            ("addr:country", "DE"),
            ("phone", "+49 30 4508 1234"),
            ("website", "https://example.de/filiale/wedding"),
        ]);
        let osm = tags(&[("shop", "bakery")]);
        let mut warnings = Vec::new();
        let changes = contact::contact_changes(
            &osm,
            &[contact::ContactSource { tags: &atp }],
            &Nondescript::none(),
            &HashSet::new(),
            None,
            &mut warnings,
        );
        assert_eq!(changes.len(), 2, "{changes:?}");
        let ready = osm_ready_tags(&atp, None);
        for change in changes {
            let value = ready.iter().find(|(k, _)| *k == change.key).map(|(_, v)| v);
            assert_eq!(value, change.new.as_ref(), "{}", change.key);
        }

        let gate = opening_hours::Gate::trusting(&["s"]);
        let hours = tags(&[("opening_hours", "Mo 08:00-18:00; Tu-Fr 08:00-18:00; PH off")]);
        let changes =
            opening_hours::opening_hours_changes(&osm, &[("s", &hours)], &gate, &mut warnings);
        let ready = osm_ready_tags(&hours, None);
        assert_eq!(changes[0].new.as_ref(), Some(&ready[0].1));
    }
}
