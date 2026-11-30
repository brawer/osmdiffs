//! Edits for the OSM feature that an AllThePlaces ATM or money transfer
//! agent matched: the host it is `located_in`, or a feature whose
//! `money_transfer` already names the agent's network (`same`); see
//! [crate::matchers::host_service]. The host gets `atm=yes` or the
//! agent's `money_transfer` value, and for another bank's ATM in a
//! store, whose ATM it is (`atm:operator`, `atm:network`). Nothing
//! else: the service's opening hours or phone may be the counter's,
//! not the store's. An
//! ATP service that is `same` as an OSM `amenity=atm` or
//! `amenity=money_transfer` is that feature, and gets the ordinary
//! edits of a business; a bitcoin ATM also gets `currency:XBT=yes`,
//! `cash_in` and `cash_out` ([bitcoin_atm_tags]).

use super::Tags;
use crate::matchers::host_service::{
    Service, ServiceBrand, money_transfer_value, normalize_money_transfer, service_of,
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
    // A bitcoin ATM pays out no cash, mostly, so its host gets no
    // `atm=yes`; matched as `same`, it gets the edits of a business and
    // [bitcoin_atm_tags].
    if service == Service::BitcoinAtm {
        return false;
    }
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

/// The tags that the ATP service with `atp_tags`, matched by `rule`,
/// would set on its host with `osm_tags`, if any are missing:
///
/// - For an ATM, `atm=yes` if the host has no `atm` tag. A host with
///   `atm=no` or `atm=separate` keeps it: either OSM knows better, or a
///   human should look.
/// - For an ATM in a store or other host that ATP names (rule
///   `service`), also whose ATM it is; see [atm_owner_tags].
/// - For an agent, its network's `money_transfer` value, such as
///   `western_union`, if the host has none; or appended with `;` to the
///   host's other networks, as in `moneygram;western_union`. A host
///   with `money_transfer=yes` or `no` keeps it.
pub(crate) fn service_tags(
    spider: &str,
    atp_tags: &[(String, String)],
    rule: Option<&str>,
    osm_tags: &[(String, String)],
) -> Tags {
    let atp = || atp_tags.iter().map(|(k, v)| (k.as_str(), v.as_str()));
    let osm = |key: &str| {
        osm_tags
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.trim())
    };
    match service_of(atp()) {
        Some(Service::Atm) => {
            if osm("amenity") == Some("atm") {
                return Vec::new();
            }
            let mut tags = Vec::new();
            match osm("atm") {
                None => tags.push(("atm".to_string(), "yes".to_string())),
                Some("yes") => {}
                Some(_) => return Vec::new(),
            }
            if rule == Some("service") && !PARTNER_ATM_SPIDERS.contains(&spider) {
                tags.extend(atm_owner_tags(atp_tags, osm_tags));
            }
            tags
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
        Some(Service::BitcoinAtm) | None => Vec::new(),
    }
}

/// Keys that a bitcoin ATM takes from AllThePlaces; see
/// [bitcoin_atm_tags].
pub(crate) const BITCOIN_ATM_KEYS: &[&str] = &["currency:XBT", "cash_in", "cash_out"];

/// The tags that a bitcoin ATM with `atp_tags`, matched as `same` to
/// the OSM ATM with `osm_tags`, would set: `currency:XBT=yes` if OSM
/// has no value, and ATP's `cash_in` and `cash_out` if OSM has none or
/// another; see [CASH_DIFFERS] for the latter. The
/// OSM wiki's [Key:cash_out](https://wiki.openstreetmap.org/wiki/Key:cash_out)
/// takes `yes` as the default of an ATM, and asks for `cash_out=no` on
/// one that takes cash only, as most bitcoin ATMs do. Of the 2,097 OSM
/// ATMs with `currency:XBT=yes` on 2026-11-30, about 1,900 had
/// `cash_in` and 1,700 `cash_out` (taginfo). No other currencies: we
/// match bitcoin ATMs only. Nothing for any other ATP feature, or for
/// an OSM feature that isn't `amenity=atm`.
///
/// Most spiders set `cash_out=no` for every ATM of the brand, though
/// some machines may sell: Unbank's own API had one of 798 selling on
/// 2026-11-30 ([alltheplaces#20910](https://github.com/alltheplaces/alltheplaces/issues/20910)).
pub(crate) fn bitcoin_atm_tags(
    atp_tags: &[(String, String)],
    osm_tags: &[(String, String)],
) -> Tags {
    fn value<'a>(tags: &'a [(String, String)], key: &str) -> Option<&'a str> {
        tags.iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.trim())
            .filter(|v| !v.is_empty())
    }
    if service_of(atp_tags.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        != Some(Service::BitcoinAtm)
        || value(osm_tags, "amenity") != Some("atm")
    {
        return Vec::new();
    }
    BITCOIN_ATM_KEYS
        .iter()
        .filter(|key| *key != &"currency:XBT" || value(osm_tags, key).is_none())
        .filter_map(|key| {
            let v = value(atp_tags, key).filter(|v| matches!(*v, "yes" | "no"))?;
            Some((key.to_string(), v.to_string()))
        })
        .collect()
}

/// The warning on an edit that changes a bitcoin ATM's `cash_in` or
/// `cash_out` from a value OSM already has: a mapper who was there may
/// know better than a spider that gives one value for the whole brand.
pub(crate) const CASH_DIFFERS: &str = "cash_differs";

/// Whether the bitcoin ATM tags `tags` change a `cash_in` or
/// `cash_out` that OSM, with `osm_tags`, already has; see
/// [CASH_DIFFERS].
pub(crate) fn changes_cash(tags: &Tags, osm_tags: &[(String, String)]) -> bool {
    tags.iter().any(|(k, v)| {
        (k == "cash_in" || k == "cash_out")
            && osm_tags
                .iter()
                .any(|(ok, ov)| ok == k && !ov.trim().is_empty() && ov.trim() != v)
    })
}

/// The `atm` tag that a business with `atp_tags`, matched as `same`
/// to the OSM feature with `osm_tags`, would set from its own `atm`
/// tag, as many spiders of shops, fuel stations and banks give it:
/// `atm=yes` if OSM has no `atm` tag; see
/// <https://github.com/brawer/osmdiffs/issues/1086>. A host with any
/// `atm` value keeps it, as in [service_tags]. No `atm=no`: some
/// spiders mix `yes` and `no`, and we haven't checked whether their
/// `no` is right. Nothing for an ATM or money transfer agent, whose
/// edits are [service_tags], or for an OSM `amenity=atm`.
pub(crate) fn own_atm_tags(atp_tags: &[(String, String)], osm_tags: &[(String, String)]) -> Tags {
    let value = |tags: &[(String, String)], key: &str| {
        tags.iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.trim().to_string())
    };
    if is_service(atp_tags)
        || value(atp_tags, "atm").as_deref() != Some("yes")
        || value(osm_tags, "amenity").as_deref() == Some("atm")
        || value(osm_tags, "atm").is_some()
    {
        return Vec::new();
    }
    vec![("atm".to_string(), "yes".to_string())]
}

/// Spiders whose ATMs in stores are mostly the partner ATMs where the
/// bank's customers pay no fee, not the bank's own, so they say
/// nothing about whose ATM it is. Of the 37,411 `bmo_us` ATMs with a
/// `located_in` in ATP of 2026-11-14, 28,837 are at the same position
/// (to 4 decimals) as a `citi` ATM, and 23,613 as an `allpoint` ATM;
/// so are 22,287 of the 39,414 `citi` ones. In Massachusetts, both
/// spiders put exactly 333 ATMs in a CVS, 173 in a 7-Eleven and 78 in
/// a Speedway, and `citi` names some `ATM 7ELEVEN-FCTI`, after the
/// company that runs them. `atm=yes` from them is still right.
const PARTNER_ATM_SPIDERS: &[&str] = &["bmo_us", "citi"];

/// Leaves out `atm:operator` or `atm:network` from all of `edits`, the
/// service tags of the ATP features in one host, if they don't give
/// the same value. Two banks rarely both have an ATM in one store:
/// mostly, both list the same partner ATM, and then neither operates
/// it. A human should look.
pub(crate) fn drop_disagreeing_owners(edits: &mut [Tags]) {
    for key in ["atm:operator", "atm:network"] {
        let mut values = edits
            .iter()
            .flat_map(|tags| tags.iter())
            .filter(|(k, _)| k == key)
            .map(|(_, v)| v.as_str());
        let first = values.next();
        if first.is_some_and(|first| values.any(|v| v != first)) {
            for tags in edits.iter_mut() {
                tags.retain(|(k, _)| k != key);
            }
        }
    }
}

/// Whose ATM it is, for an ATP ATM with `atp_tags` in a host with
/// `osm_tags`, as OSM tags it on the host:
///
/// - `atm:operator`, from ATP's `brand`, or else `operator`. The brand
///   is the name that OSM uses, as in `Citibank` or `セブン銀行`, where
///   ATP's `operator` is sometimes a legal name, as in `ATM OPS, Inc.`
/// - `atm:network`, from ATP's `network`, as in `Allpoint` or
///   `MoneyPass`: a surcharge-free network whose ATMs another company
///   operates.
///
/// Each only if the host has none, since OSM may know better; and
/// only if all ATMs in the host agree, see [drop_disagreeing_owners]. Nothing
/// if the host has `atm` other than `yes`, or is of the ATM's own
/// brand, such as an Aeon Bank branch with an Aeon Bank ATM: there,
/// `atm:operator` would only repeat the host's `operator`. No
/// Wikidata IDs: OSM has no `atm:operator:wikidata` (taginfo,
/// 2026-11-29), and a new key needs the wiki or the tagging list
/// first; see <https://github.com/brawer/osmdiffs/issues/1085>.
pub(crate) fn atm_owner_tags(atp_tags: &[(String, String)], osm_tags: &[(String, String)]) -> Tags {
    fn value<'a>(tags: &'a [(String, String)], key: &str) -> Option<&'a str> {
        tags.iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.trim())
            .filter(|v| !v.is_empty())
    }
    if value(osm_tags, "atm").is_some_and(|v| v != "yes") {
        return Vec::new();
    }
    let atm = ServiceBrand::of_atp(atp_tags.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    let host = ServiceBrand::of_osm(osm_tags.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    if atm.shares(&host) {
        return Vec::new();
    }
    let operator = value(atp_tags, "brand").or_else(|| value(atp_tags, "operator"));
    let network = value(atp_tags, "network");
    [("atm:operator", operator), ("atm:network", network)]
        .into_iter()
        .filter(|(key, _)| value(osm_tags, key).is_none())
        .filter_map(|(key, v)| Some((key.to_string(), v?.to_string())))
        .collect()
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
            service_tags(
                "x",
                &atm,
                Some("atm_bank"),
                &tags(&[("shop", "convenience")])
            ),
            tags(&[("atm", "yes")])
        );
        for value in ["yes", "no", "separate"] {
            let osm = tags(&[("shop", "convenience"), ("atm", value)]);
            assert!(service_tags("x", &atm, Some("atm_bank"), &osm).is_empty());
        }
    }

    #[test]
    fn test_own_atm_tags() {
        let fuel = tags(&[("amenity", "fuel"), ("brand", "Shell"), ("atm", "yes")]);
        let osm = tags(&[("amenity", "fuel")]);
        assert_eq!(own_atm_tags(&fuel, &osm), tags(&[("atm", "yes")]));
        for value in ["yes", "no", "separate", ""] {
            let osm = tags(&[("amenity", "fuel"), ("atm", value)]);
            assert!(own_atm_tags(&fuel, &osm).is_empty(), "{value}");
        }
        // No `atm=no` from ATP, nor anything without an `atm` tag.
        let no = tags(&[("amenity", "pharmacy"), ("atm", "no")]);
        assert!(own_atm_tags(&no, &tags(&[("amenity", "pharmacy")])).is_empty());
        let none = tags(&[("amenity", "fuel")]);
        assert!(own_atm_tags(&none, &osm).is_empty());
        // An ATP ATM gets its edits from `service_tags`.
        let mut atm = tags(SEVEN_BANK);
        atm.push(("atm".to_string(), "yes".to_string()));
        assert!(own_atm_tags(&atm, &tags(&[("shop", "convenience")])).is_empty());
        assert!(own_atm_tags(&fuel, &tags(&[("amenity", "atm")])).is_empty());
    }

    #[test]
    fn test_atm_operator() {
        let atm = tags(SEVEN_BANK);
        let store = tags(&[
            ("shop", "convenience"),
            ("name", "セブン-イレブン 府中白糸台店"),
            ("brand", "セブン-イレブン"),
            ("brand:wikidata", "Q259340"),
        ]);
        assert_eq!(
            service_tags("x", &atm, Some("service"), &store),
            tags(&[("atm", "yes"), ("atm:operator", "セブン銀行")])
        );
        // A host with `atm=yes` but no operator.
        let mut with_atm = store.clone();
        with_atm.push(("atm".to_string(), "yes".to_string()));
        assert_eq!(
            service_tags("x", &atm, Some("service"), &with_atm),
            tags(&[("atm:operator", "セブン銀行")])
        );
        // OSM knows the operator already, or says there is no ATM.
        let mut known = with_atm.clone();
        known.push(("atm:operator".to_string(), "Seven Bank".to_string()));
        assert!(service_tags("x", &atm, Some("service"), &known).is_empty());
        for value in ["no", "separate"] {
            let mut osm = store.clone();
            osm.push(("atm".to_string(), value.to_string()));
            assert!(service_tags("x", &atm, Some("service"), &osm).is_empty());
        }
        // A bank's own ATM repeats the bank's operator.
        let bank = tags(&[("amenity", "bank"), ("brand", "セブン銀行")]);
        assert_eq!(
            service_tags("x", &atm, Some("atm_bank"), &bank),
            tags(&[("atm", "yes")])
        );
        assert_eq!(
            service_tags("x", &atm, Some("service"), &bank),
            tags(&[("atm", "yes")])
        );
        let aeon_bank = tags(&[
            ("amenity", "bank"),
            ("name", "イオン銀行 大村諏訪店"),
            ("brand:wikidata", "Q11286327"),
        ]);
        let aeon_atm = tags(&[
            ("amenity", "atm"),
            ("brand", "イオン銀行"),
            ("brand:wikidata", "Q11286327"),
        ]);
        assert_eq!(
            service_tags("x", &aeon_atm, Some("service"), &aeon_bank),
            tags(&[("atm", "yes")])
        );
    }

    #[test]
    fn test_partner_atm_spiders() {
        let citi = tags(&[
            ("amenity", "atm"),
            ("brand", "Citibank"),
            ("located_in", "CVS Pharmacy"),
        ]);
        let cvs = tags(&[("shop", "chemist"), ("brand", "CVS Pharmacy")]);
        assert_eq!(
            service_tags("citi", &citi, Some("service"), &cvs),
            tags(&[("atm", "yes")])
        );
        assert_eq!(
            service_tags("santander_us", &citi, Some("service"), &cvs),
            tags(&[("atm", "yes"), ("atm:operator", "Citibank")])
        );
    }

    #[test]
    fn test_drop_disagreeing_owners() {
        let santander = tags(&[("atm", "yes"), ("atm:operator", "Santander")]);
        let mut same = vec![
            santander.clone(),
            santander.clone(),
            tags(&[("atm", "yes")]),
        ];
        drop_disagreeing_owners(&mut same);
        assert_eq!(same[0], santander);
        assert_eq!(same[1], santander);
        let mut two = vec![
            santander.clone(),
            tags(&[("atm:operator", "TD Bank"), ("atm:network", "Allpoint")]),
        ];
        drop_disagreeing_owners(&mut two);
        assert_eq!(
            two,
            [
                tags(&[("atm", "yes")]),
                tags(&[("atm:network", "Allpoint")])
            ]
        );
    }

    #[test]
    fn test_atm_owner_tags() {
        let cvs = tags(&[("shop", "chemist"), ("brand", "CVS Pharmacy")]);
        // ATP's brand, not its legal operator.
        let atm = tags(&[
            ("amenity", "atm"),
            ("brand", "Bitstop"),
            ("operator", "ATM OPS, Inc."),
        ]);
        assert_eq!(
            atm_owner_tags(&atm, &cvs),
            tags(&[("atm:operator", "Bitstop")])
        );
        let atm = tags(&[("amenity", "atm"), ("operator", "Citibank")]);
        assert_eq!(
            atm_owner_tags(&atm, &cvs),
            tags(&[("atm:operator", "Citibank")])
        );
        // A network without an operator, and one with.
        let allpoint = tags(&[
            ("amenity", "atm"),
            ("network", "Allpoint"),
            ("network:wikidata", "Q4733264"),
        ]);
        assert_eq!(
            atm_owner_tags(&allpoint, &cvs),
            tags(&[("atm:network", "Allpoint")])
        );
        let pnc = tags(&[
            ("amenity", "atm"),
            ("brand", "PNC Bank"),
            ("operator", "PNC Bank"),
            ("network", "MoneyPass"),
        ]);
        assert_eq!(
            atm_owner_tags(&pnc, &cvs),
            tags(&[("atm:operator", "PNC Bank"), ("atm:network", "MoneyPass")])
        );
        let mut networked = cvs.clone();
        networked.push(("atm:network".to_string(), "MoneyPass".to_string()));
        assert_eq!(
            atm_owner_tags(&pnc, &networked),
            tags(&[("atm:operator", "PNC Bank")])
        );
        assert!(atm_owner_tags(&tags(&[("amenity", "atm")]), &cvs).is_empty());
    }

    const COINHUB: &[(&str, &str)] = &[
        ("amenity", "atm"),
        ("brand", "Coinhub"),
        ("brand:wikidata", "Q126195855"),
        ("currency:XBT", "yes"),
        ("currency:USD", "yes"),
        ("currency:ETH", "yes"),
        ("cash_in", "yes"),
        ("cash_out", "no"),
        ("located_in", "Mark's Liquor"),
    ];

    #[test]
    fn test_bitcoin_atm() {
        let atm = tags(COINHUB);
        let store = tags(&[("shop", "alcohol"), ("name", "Mark's Liquor")]);
        // Never `atm=yes` on its host.
        assert!(!has_service_edits(&atm, "located_in", Some(&store)));
        assert!(service_tags("coinhub_us", &atm, Some("service"), &store).is_empty());
        assert!(own_atm_tags(&atm, &store).is_empty());
        // A matched OSM ATM gets bitcoin and cash tags, but no other
        // currency.
        let osm = tags(&[("amenity", "atm"), ("name", "Bitcoin ATM")]);
        assert!(!has_service_edits(&atm, "same", Some(&osm)));
        assert_eq!(
            bitcoin_atm_tags(&atm, &osm),
            tags(&[
                ("currency:XBT", "yes"),
                ("cash_in", "yes"),
                ("cash_out", "no")
            ])
        );
        // OSM's currency stays; its other cash values get a warning.
        let known = tags(&[
            ("amenity", "atm"),
            ("currency:XBT", "no"),
            ("cash_in", "yes"),
            ("cash_out", "yes"),
        ]);
        let new = bitcoin_atm_tags(&atm, &known);
        assert_eq!(new, tags(&[("cash_in", "yes"), ("cash_out", "no")]));
        assert!(changes_cash(&new, &known));
        assert!(!changes_cash(&new, &tags(&[("cash_in", "yes")])));
        // Only ATP's `yes` and `no`.
        let athena = tags(&[
            ("amenity", "atm"),
            ("brand", "Athena Bitcoin"),
            ("currency:XBT", "yes"),
            ("cash_in", "yes"),
            ("cash_out", "maybe"),
        ]);
        assert_eq!(
            bitcoin_atm_tags(&athena, &osm),
            tags(&[("currency:XBT", "yes"), ("cash_in", "yes")])
        );
        // Not for a cash ATM, nor on anything but an OSM ATM.
        assert!(bitcoin_atm_tags(&tags(SEVEN_BANK), &osm).is_empty());
        assert!(bitcoin_atm_tags(&atm, &store).is_empty());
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
            service_tags("x", &wu, Some("service"), &store(None)),
            tags(&[("money_transfer", "western_union")])
        );
        // MoneyGram's spider gives no `money_transfer`.
        assert_eq!(
            service_tags("x", &mg, Some("service"), &store(None)),
            tags(&[("money_transfer", "moneygram")])
        );
        assert_eq!(
            service_tags("x", &mg, Some("service"), &store(Some("western_union"))),
            tags(&[("money_transfer", "western_union;moneygram")])
        );
        assert!(service_tags("x", &wu, Some("service"), &store(Some("Western Union"))).is_empty());
        assert!(service_tags("x", &mg, Some("service"), &store(Some("ria;money_gram"))).is_empty());
        assert!(service_tags("x", &wu, Some("service"), &store(Some("yes"))).is_empty());
        let unknown = tags(&[("amenity", "money_transfer"), ("brand", "Ria")]);
        assert!(service_tags("x", &unknown, Some("service"), &store(None)).is_empty());
    }
}
