//! Edits of the brand of an OSM feature that still has a brand that
//! AllThePlaces' brand replaced, such as an OSM `出光` (Idemitsu)
//! fuel station that AllThePlaces lists as apollostation, or a bank
//! branch of 三重銀行 that is now 三十三銀行; see
//! [crate::matchers::former_brands] and
//! `docs/notes/2026-12-01-rebranded-fuel-stations.md`.
//!
//! The feature gets AllThePlaces' `brand`, `brand:wikidata` and
//! `brand:<language>`, and loses the `brand:<language>` that only
//! AllThePlaces lacks, since they name the old brand. Its `name` and
//! `name:<language>` change only where they are just the old brand,
//! as `出光` or `Idemitsu`; a name such as `出光 下長尾SS` is left for a
//! person. A `short_name` or `short_name:<language>` that is just the
//! old brand, as `シェル`, is removed. The edits carry the warning [WARNING], since a station may
//! keep the old signs for a while after its company changed the brand.

use super::{Change, Reason, Tags};
use crate::matchers::brand_names::{NsiNames, name_key};
use crate::matchers::category::main_category;
use crate::matchers::former_brands::{former_brands, has_former_brands};
use crate::matchers::parse_wikidata_ids;
use crate::utils::countries::Country;
use std::collections::BTreeMap;

/// The topic of these edits in `edits.parquet`.
pub(super) const TOPIC: &str = "brand";

/// The warning on every rebranding edit.
pub(super) const WARNING: &str = "former_brand";

fn get<'a>(tags: &'a Tags, key: &str) -> Option<&'a str> {
    tags.iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.trim())
        .filter(|v| !v.is_empty())
}

/// The language of a key such as `brand:ja` or `name:zh-Hant`, for
/// `prefix` `brand` or `name`; `None` for keys such as
/// `brand:wikidata` or `name:etymology`.
pub(super) fn language<'a>(key: &'a str, prefix: &str) -> Option<&'a str> {
    let lang = key.strip_prefix(prefix)?.strip_prefix(':')?;
    let (base, _) = lang.split_once('-').unwrap_or((lang, ""));
    (base.len() >= 2 && base.len() <= 3 && base.bytes().all(|b| b.is_ascii_lowercase()))
        .then_some(lang)
}

/// Whether `key` is a short name: `short_name` or
/// `short_name:<language>`.
fn is_short_name(key: &str) -> bool {
    key == "short_name" || language(key, "short_name").is_some()
}

/// Whether `key` is one that these edits read or set, besides `brand`,
/// `brand:wikidata` and `name`: `brand:<language>`, `name:<language>`
/// and the short names.
pub(super) fn is_rebrand_key(key: &str) -> bool {
    language(key, "brand").is_some() || language(key, "name").is_some() || is_short_name(key)
}

/// The changes for an OSM feature with `osm` tags, from the tags of the
/// AllThePlaces features that matched it as `same`: from the first
/// whose brand replaced OSM's in the AllThePlaces feature's country.
/// The names of the old brand are OSM's `brand` and `brand:<language>`,
/// and those that NSI gives at `position` for any brand that
/// AllThePlaces' brand replaced there, such as `昭和シェル` for Shell
/// (`Q110716465`) in Japan: NSI has no fuel stations for Showa Shell
/// Sekiyu (`Q277115`), which OSM still uses.
pub(super) fn rebrand_changes(
    osm: &Tags,
    sources: &[&Tags],
    nsi: &NsiNames,
    position: Option<(f64, f64)>,
) -> Vec<Change> {
    let Some(osm_ids) = get(osm, "brand:wikidata") else {
        return Vec::new();
    };
    let osm_ids: Vec<u64> = parse_wikidata_ids(osm_ids).collect();
    for atp in sources {
        let Some(atp_ids) = get(atp, "brand:wikidata") else {
            continue;
        };
        let atp_ids: Vec<u64> = parse_wikidata_ids(atp_ids).collect();
        if !has_former_brands(&atp_ids) || osm_ids.iter().any(|id| atp_ids.contains(id)) {
            continue;
        }
        let country = get(atp, "addr:country")
            .and_then(|c| <[u8; 2]>::try_from(c.as_bytes()).ok())
            .and_then(Country::from_code);
        let former = former_brands(&atp_ids, country);
        if osm_ids.is_empty() || !osm_ids.iter().all(|id| former.contains(id)) {
            continue;
        }
        let mut old_names = Vec::new();
        if let Some((lng, lat)) = position {
            let category = main_category(atp.iter().map(|(k, v)| (k.as_str(), v.as_str())));
            nsi.add_names(&former, category.as_deref(), lng, lat, &mut old_names);
        }
        return changes(osm, atp, old_names);
    }
    Vec::new()
}

fn changes(osm: &Tags, atp: &Tags, mut old_names: Vec<String>) -> Vec<Change> {
    let Some(brand) = get(atp, "brand") else {
        return Vec::new();
    };
    // The new value of each key, `None` to remove it.
    let mut new: BTreeMap<String, Option<String>> = BTreeMap::new();
    new.insert("brand".to_string(), Some(brand.to_string()));
    new.insert(
        "brand:wikidata".to_string(),
        get(atp, "brand:wikidata").map(str::to_string),
    );
    for (key, value) in atp {
        if language(key, "brand").is_some() && !value.trim().is_empty() {
            new.insert(key.clone(), Some(value.trim().to_string()));
        }
    }
    for (key, _) in osm {
        if language(key, "brand").is_some() && !new.contains_key(key) {
            new.insert(key.clone(), None);
        }
    }

    // The names of the old brand, in any language.
    old_names.extend(
        osm.iter()
            .filter(|(k, _)| k == "brand" || language(k, "brand").is_some())
            .map(|(_, v)| name_key(v)),
    );
    old_names.retain(|v| !v.is_empty());
    let is_old = |value: &str| old_names.contains(&name_key(value));
    if let Some(name) = get(osm, "name")
        && is_old(name)
    {
        new.insert("name".to_string(), Some(brand.to_string()));
    }
    for (key, value) in osm {
        let Some(lang) = language(key, "name") else {
            continue;
        };
        if !is_old(value) {
            continue;
        }
        let ours = get(atp, &format!("brand:{lang}"));
        new.insert(key.clone(), ours.map(str::to_string));
    }
    for (key, value) in osm {
        if is_short_name(key) && is_old(value) {
            new.insert(key.clone(), None);
        }
    }

    new.into_iter()
        .filter_map(|(key, value)| {
            let old = get(osm, &key);
            if old == value.as_deref() {
                return None;
            }
            let reason = if old.is_none() {
                Reason::MissingInOsm
            } else {
                Reason::Differs
            };
            Some(Change::new(&key, old, value, reason))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(t: &[(&str, &str)]) -> Tags {
        t.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    const APOLLO: &[(&str, &str)] = &[
        ("amenity", "fuel"),
        ("addr:country", "JP"),
        ("name", "apollostation"),
        ("brand", "apollostation"),
        ("brand:en", "apollostation"),
        ("brand:ja", "アポロステーション"),
        ("brand:wikidata", "Q114731101"),
    ];

    fn change(key: &str, old: Option<&str>, new: Option<&str>) -> Change {
        let reason = if old.is_none() {
            Reason::MissingInOsm
        } else {
            Reason::Differs
        };
        Change::new(key, old, new.map(str::to_string), reason)
    }

    #[test]
    fn test_language() {
        assert_eq!(language("brand:ja", "brand"), Some("ja"));
        assert_eq!(language("name:zh-Hant", "name"), Some("zh-Hant"));
        assert_eq!(language("brand:wikidata", "brand"), None);
        assert_eq!(language("name:etymology", "name"), None);
        assert_eq!(language("name", "name"), None);
        assert_eq!(language("brandy:ja", "brand"), None);
    }

    #[test]
    fn rebrands_idemitsu() {
        let osm = tags(&[
            ("amenity", "fuel"),
            ("name", "出光"),
            ("name:en", "Idemitsu"),
            ("name:ja", "出光"),
            ("brand", "出光"),
            ("brand:en", "Idemitsu"),
            ("brand:ja", "出光"),
            ("brand:wikidata", "Q2216770"),
        ]);
        assert_eq!(
            rebrand_changes(&osm, &[&tags(APOLLO)], &NsiNames::default(), None),
            [
                change("brand", Some("出光"), Some("apollostation")),
                change("brand:en", Some("Idemitsu"), Some("apollostation")),
                change("brand:ja", Some("出光"), Some("アポロステーション")),
                change("brand:wikidata", Some("Q2216770"), Some("Q114731101")),
                change("name", Some("出光"), Some("apollostation")),
                change("name:en", Some("Idemitsu"), Some("apollostation")),
                change("name:ja", Some("出光"), Some("アポロステーション")),
            ]
        );
    }

    #[test]
    fn keeps_names_of_the_place() {
        let osm = tags(&[
            ("amenity", "fuel"),
            ("name", "昭和シェル石油 下長尾SS"),
            ("name:ko", "쇼와셸"),
            ("brand", "昭和シェル石油"),
            ("brand:ko", "쇼와셸"),
            ("brand:wikidata", "Q277115"),
        ]);
        assert_eq!(
            rebrand_changes(&osm, &[&tags(APOLLO)], &NsiNames::default(), None),
            [
                change("brand", Some("昭和シェル石油"), Some("apollostation")),
                change("brand:en", None, Some("apollostation")),
                change("brand:ja", None, Some("アポロステーション")),
                change("brand:ko", Some("쇼와셸"), None),
                change("brand:wikidata", Some("Q277115"), Some("Q114731101")),
                change("name:ko", Some("쇼와셸"), None),
            ]
        );
    }

    #[test]
    fn names_of_former_brands_from_nsi() {
        // NSI has Showa Shell stations under Shell, not Showa Shell Sekiyu.
        let nsi = NsiNames::from_json(&serde_json::json!({
            "nsi": {"brands/amenity/fuel": {"items": [{
                "id": "showashell-fbe2e4",
                "locationSet": {"include": ["jp"]},
                "matchNames": ["昭和シェル石油"],
                "tags": {
                    "brand": "シェル",
                    "brand:wikidata": "Q110716465",
                    "name": "昭和シェル"
                }
            }]}}
        }));
        let osm = tags(&[
            ("amenity", "fuel"),
            ("name", "昭和シェル石油"),
            ("short_name", "シェル"),
            ("short_name:en", "Shell"),
            ("brand", "昭和シェル"),
            ("brand:wikidata", "Q277115"),
        ]);
        let tokyo = Some((139.69, 35.69));
        assert_eq!(
            rebrand_changes(&osm, &[&tags(APOLLO)], &nsi, tokyo),
            [
                change("brand", Some("昭和シェル"), Some("apollostation")),
                change("brand:en", None, Some("apollostation")),
                change("brand:ja", None, Some("アポロステーション")),
                change("brand:wikidata", Some("Q277115"), Some("Q114731101")),
                change("name", Some("昭和シェル石油"), Some("apollostation")),
                change("short_name", Some("シェル"), None),
            ]
        );
    }

    #[test]
    fn only_former_brands_in_their_country() {
        let idemitsu = tags(&[
            ("amenity", "fuel"),
            ("brand", "出光"),
            ("brand:wikidata", "Q2216770"),
        ]);
        // Shell is still Shell outside Japan.
        let mut abroad = tags(APOLLO);
        abroad[1].1 = "KR".to_string();
        assert!(rebrand_changes(&idemitsu, &[&abroad], &NsiNames::default(), None).is_empty());
        // Another brand altogether.
        let eneos = tags(&[
            ("amenity", "fuel"),
            ("brand", "ENEOS"),
            ("brand:wikidata", "Q1640041"),
        ]);
        assert!(rebrand_changes(&eneos, &[&tags(APOLLO)], &NsiNames::default(), None).is_empty());
        // Already the new brand.
        let apollo = tags(&[("brand", "apollostation"), ("brand:wikidata", "Q114731101")]);
        assert!(rebrand_changes(&apollo, &[&tags(APOLLO)], &NsiNames::default(), None).is_empty());
        // Both brands at once.
        let both = tags(&[
            ("brand", "出光;ENEOS"),
            ("brand:wikidata", "Q2216770;Q1640041"),
        ]);
        assert!(rebrand_changes(&both, &[&tags(APOLLO)], &NsiNames::default(), None).is_empty());
        // No country.
        let mut nowhere = tags(APOLLO);
        nowhere.remove(1);
        assert!(rebrand_changes(&idemitsu, &[&nowhere], &NsiNames::default(), None).is_empty());
    }

    #[test]
    fn test_is_rebrand_key() {
        assert!(is_rebrand_key("brand:ja"));
        assert!(is_rebrand_key("name:en"));
        assert!(is_rebrand_key("short_name"));
        assert!(is_rebrand_key("short_name:ja"));
        assert!(!is_rebrand_key("brand:wikidata"));
        assert!(!is_rebrand_key("name"));
    }
}
