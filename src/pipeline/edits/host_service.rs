//! Edits for the OSM feature that an AllThePlaces ATM or money transfer
//! agent matched: the host it is `located_in`, or a feature whose
//! `money_transfer` already names the agent's network (`same`); see
//! [crate::matchers::host_service]. The host gets `atm=yes` or the
//! agent's `money_transfer` value, and nothing else: the service's
//! opening hours or phone may be the counter's, not the store's. An
//! ATP service that is `same` as an OSM `amenity=atm` or
//! `amenity=money_transfer` is that feature, and gets the ordinary
//! edits of a business.

use super::Tags;
use crate::matchers::host_service::{
    Service, money_transfer_value, normalize_money_transfer, service_of,
};

/// Whether an AllThePlaces feature with `atp_tags` is an ATM or a
/// money transfer agent.
pub(crate) fn is_service(atp_tags: &[(String, String)]) -> bool {
    service_of(atp_tags.iter().map(|(k, v)| (k.as_str(), v.as_str()))).is_some()
}

/// Whether an AllThePlaces feature with `atp_tags`, matched with
/// `match.relation` = `relation` to the OSM feature with `osm_tags`,
/// gets host-service edits: an ATM or agent `located_in` its host, or
/// `same` as a host that OSM already tags with the service.
pub(crate) fn has_service_edits(
    atp_tags: &[(String, String)],
    relation: &str,
    osm_tags: Option<&[(String, String)]>,
) -> bool {
    let Some(service) = service_of(atp_tags.iter().map(|(k, v)| (k.as_str(), v.as_str()))) else {
        return false;
    };
    match relation {
        "located_in" => true,
        "same" => osm_tags.is_some_and(|tags| {
            !tags
                .iter()
                .any(|(k, v)| k == "amenity" && v == service.amenity())
        }),
        _ => false,
    }
}

/// The tags that the ATP service with `atp_tags` would set on its host
/// with `osm_tags`, if any are missing:
///
/// - For an ATM, `atm=yes` if the host has no `atm` tag. A host with
///   `atm=no` or `atm=separate` keeps it: either OSM knows better, or a
///   human should look.
/// - For an agent, its network's `money_transfer` value, such as
///   `western_union`, if the host has none; or appended with `;` to the
///   host's other networks, as in `moneygram;western_union`. A host
///   with `money_transfer=yes` or `no` keeps it.
pub(crate) fn service_tags(atp_tags: &[(String, String)], osm_tags: &[(String, String)]) -> Tags {
    let atp = || atp_tags.iter().map(|(k, v)| (k.as_str(), v.as_str()));
    let osm = |key: &str| {
        osm_tags
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.trim())
    };
    match service_of(atp()) {
        Some(Service::Atm) => {
            if osm("atm").is_some() || osm("amenity") == Some("atm") {
                return Vec::new();
            }
            vec![("atm".to_string(), "yes".to_string())]
        }
        Some(Service::MoneyTransfer) => {
            let Some(value) = money_transfer_value(atp()) else {
                return Vec::new();
            };
            match osm("money_transfer").filter(|v| !v.is_empty()) {
                None => vec![("money_transfer".to_string(), value)],
                Some("yes" | "no") => Vec::new(),
                Some(old) if old.split(';').any(|v| normalize_money_transfer(v) == value) => {
                    Vec::new()
                }
                Some(old) => vec![("money_transfer".to_string(), format!("{old};{value}"))],
            }
        }
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(t: &[(&str, &str)]) -> Vec<(String, String)> {
        t.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    const SEVEN_BANK: &[(&str, &str)] = &[
        ("amenity", "atm"),
        ("brand", "セブン銀行"),
        ("brand:wikidata", "Q7457182"),
        ("branch", "セブン-イレブン\u{3000}府中白糸台店"),
    ];

    const WESTERN_UNION: &[(&str, &str)] = &[
        ("amenity", "money_transfer"),
        ("money_transfer", "western_union"),
        ("brand", "Western Union"),
        ("brand:wikidata", "Q861042"),
        ("name", "WALGREENS #5024"),
    ];

    const MONEYGRAM: &[(&str, &str)] = &[
        ("amenity", "money_transfer"),
        ("brand", "MoneyGram"),
        ("brand:wikidata", "Q1944412"),
        ("name", "MoneyGram"),
        ("branch", "FORTUNA-LEBENSMITTEL - WEIMAR"),
    ];

    #[test]
    fn test_has_service_edits() {
        let atm = tags(SEVEN_BANK);
        let store = tags(&[("shop", "convenience")]);
        assert!(has_service_edits(&atm, "located_in", Some(&store)));
        assert!(has_service_edits(&atm, "located_in", None));
        assert!(!has_service_edits(
            &atm,
            "same",
            Some(&tags(&[("amenity", "atm")]))
        ));
        assert!(!has_service_edits(&atm, "missing_in_osm", None));
        let agent = tags(WESTERN_UNION);
        let host = tags(&[("shop", "chemist"), ("money_transfer", "western_union")]);
        assert!(has_service_edits(&agent, "same", Some(&host)));
        assert!(!has_service_edits(
            &agent,
            "same",
            Some(&tags(&[("amenity", "money_transfer")]))
        ));
        assert!(!has_service_edits(
            &tags(&[("shop", "kiosk")]),
            "located_in",
            None
        ));
    }

    #[test]
    fn test_atm() {
        let atm = tags(SEVEN_BANK);
        assert_eq!(
            service_tags(&atm, &tags(&[("shop", "convenience")])),
            tags(&[("atm", "yes")])
        );
        for value in ["yes", "no", "separate"] {
            let osm = tags(&[("shop", "convenience"), ("atm", value)]);
            assert!(service_tags(&atm, &osm).is_empty());
        }
    }

    #[test]
    fn test_money_transfer() {
        let wu = tags(WESTERN_UNION);
        let mg = tags(MONEYGRAM);
        let store = |v: Option<&str>| {
            let mut t = tags(&[("shop", "supermarket")]);
            if let Some(v) = v {
                t.push(("money_transfer".to_string(), v.to_string()));
            }
            t
        };
        assert_eq!(
            service_tags(&wu, &store(None)),
            tags(&[("money_transfer", "western_union")])
        );
        // MoneyGram's spider gives no `money_transfer`.
        assert_eq!(
            service_tags(&mg, &store(None)),
            tags(&[("money_transfer", "moneygram")])
        );
        assert_eq!(
            service_tags(&mg, &store(Some("western_union"))),
            tags(&[("money_transfer", "western_union;moneygram")])
        );
        assert!(service_tags(&wu, &store(Some("Western Union"))).is_empty());
        assert!(service_tags(&mg, &store(Some("ria;money_gram"))).is_empty());
        assert!(service_tags(&wu, &store(Some("yes"))).is_empty());
        let unknown = tags(&[("amenity", "money_transfer"), ("brand", "Ria")]);
        assert!(service_tags(&unknown, &store(None)).is_empty());
    }
}
