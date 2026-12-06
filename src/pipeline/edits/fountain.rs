//! Edits of fountains and drinking water points: what their trough,
//! column and sculpture are made of, and their number. See
//! `docs/notes/2026-12-06-fountains.md`.
//!
//! So far only Zürich's register of fountains (`stadt_zuerich_ch`)
//! gives such details; the other fountain spiders give a position, a
//! ref and an operator. Zürich's `artist_name` and `drinking_water`
//! are left out: its artist names are abbreviated and carry the
//! artist's trade (`H. Markwalder,Bildh.`), and its `drinking_water`
//! agrees with OSM's on only 56 of 78 matched fountains. Edits only
//! fill in keys that OSM lacks, and
//! always carry the warning
//! [super::NEEDS_STREET_LEVEL_VERIFICATION]: the keys for parts of a
//! fountain are rare in OSM, and aerial imagery doesn't show them.

use super::{Change, Reason, Tags};
use crate::matchers::{fountain_osm_ref, is_fountain};
use std::collections::BTreeMap;

/// The topic of these edits in `edits.parquet`.
pub(super) const TOPIC: &str = "fountain";

/// The parts of a fountain whose `<part>:material` and
/// `<part>:material:wikidata` we edit. The wiki's `amenity=fountain`
/// page lists `trough:material`; the others follow its pattern.
const PARTS: &[&str] = &["trough", "column", "sculpture"];

/// Whether the rules need `key`, on either side, to decide these
/// edits. `ref` and `amenity` are rule keys anyway.
pub(super) fn is_fountain_key(key: &str) -> bool {
    if key == "man_made" {
        return true;
    }
    let part = key
        .strip_suffix(":material:wikidata")
        .or_else(|| key.strip_suffix(":material"));
    part.is_some_and(|p| PARTS.contains(&p))
}

fn get<'a>(tags: &'a Tags, key: &str) -> Option<&'a str> {
    tags.iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.trim())
        .filter(|v| !v.is_empty())
}

fn has(tags: &Tags, key: &str) -> bool {
    tags.iter().any(|(k, _)| k == key)
}

fn is_fountain_tags(tags: &Tags) -> bool {
    is_fountain(tags.iter().map(|(k, v)| (k.as_str(), v.as_str())))
}

/// Whether `value` looks like a Wikidata item ID, such as `Q27321006`.
fn is_qid(value: &str) -> bool {
    value
        .strip_prefix('Q')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The tags that one AllThePlaces fountain, of `spider`, would add to
/// the OSM fountain with `osm` tags.
fn proposals(osm: &Tags, spider: &str, atp: &Tags) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let osm_ref = get(atp, "ref").and_then(|r| fountain_osm_ref(spider, r));
    // OSM has another number: likely another fountain that the matcher
    // took for ours by distance, such as OSM's `644` for Zürich's
    // `wvz-236`.
    if let Some((key, value)) = &osm_ref
        && get(osm, key).is_some_and(|theirs| theirs != value)
    {
        return out;
    }
    for part in PARTS {
        let key = format!("{part}:material");
        let qid_key = format!("{key}:wikidata");
        let Some(material) = get(atp, &key) else {
            continue;
        };
        let qid = get(atp, &qid_key).filter(|q| is_qid(q));
        match get(osm, &key) {
            // Where OSM has another material, a mapper may have been
            // there; its Wikidata ID wouldn't fit ours either.
            Some(theirs) if theirs != material => continue,
            Some(_) => {}
            None if has(osm, &key) => continue,
            None => out.push((key, material.to_string())),
        }
        if let Some(qid) = qid
            && !has(osm, &qid_key)
        {
            out.push((qid_key, qid.to_string()));
        }
    }
    if let Some((key, value)) = osm_ref
        && !has(osm, key)
    {
        out.push((key.to_string(), value));
    }
    out
}

/// The changes for an OSM fountain with `osm` tags, from the (spider,
/// tags) of the AllThePlaces fountains that matched it as `same`: each
/// key that OSM lacks and that a source gives. A key that two sources
/// give differently is left out.
pub(super) fn fountain_changes(osm: &Tags, sources: &[(&str, &Tags)]) -> Vec<Change> {
    if !is_fountain_tags(osm) {
        return Vec::new();
    }
    let mut values: BTreeMap<String, Option<String>> = BTreeMap::new();
    for (spider, atp) in sources {
        if !is_fountain_tags(atp) {
            continue;
        }
        for (key, value) in proposals(osm, spider, atp) {
            values
                .entry(key)
                .and_modify(|v| {
                    if v.as_deref() != Some(value.as_str()) {
                        *v = None;
                    }
                })
                .or_insert(Some(value));
        }
    }
    // A material's Wikidata ID goes only with that material.
    let dropped: Vec<String> = values
        .iter()
        .filter(|(k, v)| v.is_none() && k.ends_with(":material"))
        .map(|(k, _)| format!("{k}:wikidata"))
        .collect();
    for key in dropped {
        values.remove(&key);
    }
    values
        .into_iter()
        .filter_map(|(key, value)| {
            Some(Change::new(&key, None, Some(value?), Reason::MissingInOsm))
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

    fn added(key: &str, value: &str) -> Change {
        Change::new(key, None, Some(value.to_string()), Reason::MissingInOsm)
    }

    const ZURICH: &str = "stadt_zuerich_ch";

    /// ATP's fountain `wvz-322` at Steinwiesstrasse/Wilfriedstrasse.
    fn zurich_fountain() -> Tags {
        tags(&[
            ("amenity", "fountain"),
            ("ref", "wvz-322"),
            ("drinking_water", "yes"),
            ("column:material", "granite"),
            ("column:material:wikidata", "Q27321006"),
            ("trough:material", "granite"),
            ("trough:material:wikidata", "Q27321006"),
            ("addr:country", "CH"),
        ])
    }

    #[test]
    fn test_is_fountain_key() {
        for key in [
            "trough:material",
            "trough:material:wikidata",
            "column:material",
            "sculpture:material:wikidata",
            "man_made",
        ] {
            assert!(is_fountain_key(key), "{key}");
        }
        for key in [
            "material",
            "basin:material",
            "trough",
            "column:material:en",
            "artist_name",
        ] {
            assert!(!is_fountain_key(key), "{key}");
        }
    }

    #[test]
    fn fills_in_materials_and_ref() {
        let osm = tags(&[("amenity", "drinking_water")]);
        let atp = zurich_fountain();
        assert_eq!(
            fountain_changes(&osm, &[(ZURICH, &atp)]),
            vec![
                added("column:material", "granite"),
                added("column:material:wikidata", "Q27321006"),
                added("ref", "322"),
                added("trough:material", "granite"),
                added("trough:material:wikidata", "Q27321006"),
            ]
        );
    }

    #[test]
    fn nothing_if_osm_has_another_ref() {
        let osm = tags(&[("amenity", "drinking_water"), ("ref", "644")]);
        let atp = zurich_fountain();
        assert_eq!(fountain_changes(&osm, &[(ZURICH, &atp)]), vec![]);
    }

    #[test]
    fn no_artist_or_drinking_water() {
        let osm = tags(&[("amenity", "fountain"), ("ref", "1")]);
        let atp = tags(&[
            ("amenity", "fountain"),
            ("ref", "wvz-1"),
            ("drinking_water", "no"),
            ("artist_name", "H. Markwalder,Bildh."),
        ]);
        assert_eq!(fountain_changes(&osm, &[(ZURICH, &atp)]), vec![]);
    }

    #[test]
    fn keeps_osm_values() {
        let osm = tags(&[
            ("amenity", "drinking_water"),
            ("ref", "322"),
            ("trough:material", "stone"),
            ("column:material", "granite"),
        ]);
        let atp = zurich_fountain();
        // Another trough material: neither it nor its ID. The same
        // column material: its ID.
        assert_eq!(
            fountain_changes(&osm, &[(ZURICH, &atp)]),
            vec![added("column:material:wikidata", "Q27321006")]
        );
    }

    #[test]
    fn no_ref_from_other_spiders() {
        // OSM doesn't carry Melbourne's fountain IDs.
        let osm = tags(&[("amenity", "drinking_water")]);
        let atp = tags(&[("amenity", "drinking_water"), ("ref", "wvz-12")]);
        assert_eq!(
            fountain_changes(
                &osm,
                &[("melbourne_city_council_drinking_fountains_au", &atp)]
            ),
            vec![]
        );
    }

    #[test]
    fn only_fountains() {
        let atp = zurich_fountain();
        let osm = tags(&[("amenity", "bench")]);
        assert_eq!(fountain_changes(&osm, &[(ZURICH, &atp)]), vec![]);
        let osm = tags(&[("man_made", "drinking_fountain")]);
        assert_eq!(fountain_changes(&osm, &[(ZURICH, &atp)]).len(), 5);
        let toilets = tags(&[("amenity", "toilets"), ("ref", "wvz-1")]);
        let osm = tags(&[("amenity", "fountain")]);
        assert_eq!(fountain_changes(&osm, &[(ZURICH, &toilets)]), vec![]);
    }

    #[test]
    fn bad_wikidata_id() {
        let osm = tags(&[("amenity", "drinking_water"), ("ref", "1")]);
        let atp = tags(&[
            ("amenity", "fountain"),
            ("ref", "wvz-1"),
            ("trough:material", "granite"),
            ("trough:material:wikidata", "granite"),
        ]);
        assert_eq!(
            fountain_changes(&osm, &[(ZURICH, &atp)]),
            vec![added("trough:material", "granite")]
        );
    }

    #[test]
    fn sources_disagree() {
        let osm = tags(&[("amenity", "drinking_water"), ("ref", "1")]);
        let a = tags(&[
            ("amenity", "fountain"),
            ("trough:material", "granite"),
            ("trough:material:wikidata", "Q27321006"),
        ]);
        let b = tags(&[
            ("amenity", "fountain"),
            ("trough:material", "limestone"),
            ("trough:material:wikidata", "Q27321006"),
            ("column:material", "wood"),
        ]);
        assert_eq!(
            fountain_changes(&osm, &[(ZURICH, &a), (ZURICH, &b)]),
            vec![added("column:material", "wood")]
        );
    }
}
