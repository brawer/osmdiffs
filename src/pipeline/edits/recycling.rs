//! Edits of recycling containers: what they take (`recycling:*`) and
//! who runs them (`operator`). See
//! `docs/notes/2026-12-07-recycling-containers.md`.
//!
//! The container spiders read an operator's list of its containers,
//! such as Rinki's eco points in Finland or TexCycle's clothes banks
//! in Bulgaria, and most give the materials per container. Where OSM
//! has a value for one of them, it is nearly always `yes` too: on the
//! Rinki eco points within 20 m of an OSM container, 1,154 of 1,170
//! values agree. Edits only fill in what OSM lacks: a mapper who was
//! there may know that a container no longer takes paper. A spider
//! edits only if its materials agree with OSM's often enough
//! ([Gate]).

use super::{Change, Reason, Tags};
use crate::matchers::{is_recycling_container, recycling_materials};
use std::collections::{BTreeMap, HashSet};

/// The topic of these edits in `edits.parquet`.
pub(super) const TOPIC: &str = "recycling";

/// A spider needs at least this many matched containers on which OSM
/// has a value for one of its materials before [Gate] judges it.
const MIN_COMPARED: u64 = 10;

/// Of those containers, at least this share must have no `no` in OSM
/// for the materials that the spider gives. Rinki has 0.96, and the
/// clothes banks of TexCycle and M-Texx in Bulgaria all agree.
const MIN_AGREEMENT: f64 = 0.9;

/// Whether the rules need `key`, on either side, to decide these
/// edits. `amenity`, `operator` and `operator:wikidata` are rule keys
/// anyway.
pub(super) fn is_recycling_key(key: &str) -> bool {
    key == "recycling_type" || key.starts_with("recycling:")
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

fn pairs(tags: &Tags) -> impl Iterator<Item = (&str, &str)> + '_ {
    tags.iter().map(|(k, v)| (k.as_str(), v.as_str()))
}

fn is_container(tags: &Tags) -> bool {
    is_recycling_container(pairs(tags))
}

/// The materials that an AllThePlaces container takes, from its
/// `recycling:<material>=yes` tags, such as `clothes`.
fn atp_materials(atp: &Tags) -> Vec<&str> {
    atp.iter()
        .filter(|(_, v)| v.trim() == "yes")
        .filter_map(|(k, _)| k.strip_prefix("recycling:"))
        .filter(|m| !m.is_empty())
        .collect()
}

/// Whether OSM says that the container doesn't take `material`. Only
/// the same key counts: a `no` for much the same material often means
/// something else. Of the 527 Rinki eco points matched in Finland, 46
/// have `recycling:glass=no` with `recycling:glass_bottles=yes` (no
/// window glass), and 31 `recycling:plastic=no` with
/// `recycling:plastic_packaging=yes`.
fn osm_refuses(osm: &Tags, material: &str) -> bool {
    get(osm, &format!("recycling:{material}")) == Some("no")
}

/// Whether the materials of the two containers overlap
/// ([recycling_materials]), which tells that they are the same kind of
/// container.
fn materials_overlap(osm: &Tags, atp: &Tags) -> bool {
    let theirs = recycling_materials(pairs(osm));
    recycling_materials(pairs(atp))
        .iter()
        .any(|m| theirs.contains(m))
}

/// The tags that one AllThePlaces container would add to the OSM
/// container with `osm` tags.
fn proposals(osm: &Tags, atp: &Tags) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for material in atp_materials(atp) {
        let key = format!("recycling:{material}");
        if has(osm, &key) || osm_refuses(osm, material) {
            continue;
        }
        out.push((key, "yes".to_string()));
    }
    // The operator, only where OSM names none and the container takes
    // what ours takes: a bare OSM container next to a clothes bank may
    // be the glass container beside it.
    let osm_has_operator = has(osm, "operator") || has(osm, "operator:wikidata");
    if !osm_has_operator
        && materials_overlap(osm, atp)
        && let Some(operator) = get(atp, "operator")
    {
        out.push(("operator".to_string(), operator.to_string()));
        if let Some(qid) = get(atp, "operator:wikidata") {
            out.push(("operator:wikidata".to_string(), qid.to_string()));
        }
    }
    out
}

/// The changes for an OSM recycling container with `osm` tags, from
/// the (spider, tags) of the AllThePlaces containers that matched it
/// as `same` and whose spider `gate` trusts: each material that OSM
/// lacks, and the operator. A key that two sources give differently
/// is left out, and the operator's Wikidata ID with its name.
pub(super) fn recycling_changes(osm: &Tags, sources: &[(&str, &Tags)], gate: &Gate) -> Vec<Change> {
    if !is_container(osm) {
        return Vec::new();
    }
    let mut values: BTreeMap<String, Option<String>> = BTreeMap::new();
    for (spider, atp) in sources {
        if !is_container(atp) || !gate.allows(spider) {
            continue;
        }
        for (key, value) in proposals(osm, atp) {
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
    if values.get("operator").is_some_and(Option::is_none) {
        values.remove("operator:wikidata");
    }
    if values.get("operator:wikidata").is_some_and(Option::is_none) {
        values.remove("operator");
    }
    values
        .into_iter()
        .filter_map(|(key, value)| {
            Some(Change::new(&key, None, Some(value?), Reason::MissingInOsm))
        })
        .collect()
}

/// What the [Gate] counts for one spider: matched containers on which
/// OSM has a value for one of the spider's materials, and how many of
/// those have no `no` for any of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counts {
    compared: u64,
    agreeing: u64,
}

/// Which spiders may edit recycling containers, from how their
/// materials agree with OSM's on the containers that they matched as
/// `same`. Built from the matched features of the same run, like
/// [super::fuel::Gate], since `spider-stats` doesn't compare
/// materials.
#[derive(Debug, Default)]
pub(crate) struct Gate {
    counts: BTreeMap<String, Counts>,
    trusted: HashSet<String>,
}

impl Gate {
    /// Counts the materials of one OSM feature with `osm` tags against
    /// those of `sources`, the (spider, tags) of the ATP features that
    /// matched it as `same`.
    pub(super) fn add(&mut self, osm: &Tags, sources: &[(&str, &Tags)]) {
        if !is_container(osm) {
            return;
        }
        for (spider, atp) in sources {
            if !is_container(atp) {
                continue;
            }
            let materials = atp_materials(atp);
            let compared = materials
                .iter()
                .any(|m| has(osm, &format!("recycling:{m}")) || osm_refuses(osm, m));
            if !compared {
                continue;
            }
            let counts = self.counts.entry(spider.to_string()).or_default();
            counts.compared += 1;
            if !materials.iter().any(|m| osm_refuses(osm, m)) {
                counts.agreeing += 1;
            }
        }
    }

    /// Decides which spiders pass, once every feature is counted.
    pub(super) fn finish(&mut self) {
        let (mut passed, mut failed, mut too_few) = (0u64, 0u64, 0u64);
        for (spider, counts) in &self.counts {
            if counts.compared < MIN_COMPARED {
                too_few += 1;
            } else if counts.agreeing as f64 >= MIN_AGREEMENT * counts.compared as f64 {
                passed += 1;
                self.trusted.insert(spider.clone());
            } else {
                failed += 1;
            }
        }
        log::info!(
            passed = passed,
            failed = failed,
            too_few = too_few;
            "make_edits: spiders allowed to edit recycling containers"
        );
    }

    pub(super) fn allows(&self, spider: &str) -> bool {
        self.trusted.contains(spider)
    }

    #[cfg(test)]
    pub(crate) fn trusting(spiders: &[&str]) -> Gate {
        Gate {
            counts: BTreeMap::new(),
            trusted: spiders.iter().map(|s| s.to_string()).collect(),
        }
    }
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

    const RINKI: &str = "rinki_fi";

    /// ATP's Rinki eco point `02-10004` in Akaa.
    fn rinki_point() -> Tags {
        tags(&[
            ("amenity", "recycling"),
            ("recycling_type", "container"),
            ("ref", "02-10004"),
            ("recycling:cardboard", "yes"),
            ("recycling:glass_bottles", "yes"),
            ("recycling:cans", "yes"),
            ("recycling:plastic_packaging", "yes"),
            ("recycling:paper", "yes"),
            ("operator", "Suomen Pakkauskierrätys Rinki"),
            ("operator:wikidata", "Q11886224"),
            ("name", "Rinki-ekopiste"),
        ])
    }

    fn container(extra: &[(&str, &str)]) -> Tags {
        let mut t = tags(&[("amenity", "recycling"), ("recycling_type", "container")]);
        t.extend(tags(extra));
        t
    }

    fn rinki_gate() -> Gate {
        Gate::trusting(&[RINKI])
    }

    #[test]
    fn test_is_recycling_key() {
        for key in [
            "recycling_type",
            "recycling:paper",
            "recycling:glass_bottles",
        ] {
            assert!(is_recycling_key(key), "{key}");
        }
        for key in ["recycling", "material", "waste"] {
            assert!(!is_recycling_key(key), "{key}");
        }
    }

    #[test]
    fn fills_in_materials_and_operator() {
        let osm = container(&[("recycling:paper", "yes"), ("recycling:glass", "yes")]);
        assert_eq!(
            recycling_changes(&osm, &[(RINKI, &rinki_point())], &rinki_gate()),
            vec![
                added("operator", "Suomen Pakkauskierrätys Rinki"),
                added("operator:wikidata", "Q11886224"),
                added("recycling:cans", "yes"),
                added("recycling:cardboard", "yes"),
                added("recycling:glass_bottles", "yes"),
                added("recycling:plastic_packaging", "yes"),
            ]
        );
    }

    #[test]
    fn keeps_what_osm_says() {
        // A `no` wins, but not one for much the same material, which
        // mappers use for flat glass or for plastic that isn't
        // packaging. An operator of OSM's own wins too.
        let osm = container(&[
            ("recycling:paper", "yes"),
            ("recycling:cardboard", "no"),
            ("recycling:glass", "no"),
            ("recycling:plastic", "no"),
            ("operator", "Rinki Oy"),
        ]);
        assert_eq!(
            recycling_changes(&osm, &[(RINKI, &rinki_point())], &rinki_gate()),
            vec![
                added("recycling:cans", "yes"),
                added("recycling:glass_bottles", "yes"),
                added("recycling:plastic_packaging", "yes"),
            ]
        );
    }

    #[test]
    fn no_operator_on_a_bare_container() {
        // Nothing tells that a container without materials is ours.
        let osm = container(&[]);
        let changes = recycling_changes(&osm, &[(RINKI, &rinki_point())], &rinki_gate());
        assert!(changes.iter().all(|c| c.key.starts_with("recycling:")));
        assert_eq!(changes.len(), 5);
    }

    #[test]
    fn only_containers_and_trusted_spiders() {
        let centre = tags(&[("amenity", "recycling"), ("recycling_type", "centre")]);
        let point = rinki_point();
        assert!(recycling_changes(&centre, &[(RINKI, &point)], &rinki_gate()).is_empty());
        let osm = container(&[]);
        assert!(recycling_changes(&osm, &[(RINKI, &point)], &Gate::default()).is_empty());
        let post_box = tags(&[("amenity", "post_box")]);
        assert!(recycling_changes(&post_box, &[(RINKI, &point)], &rinki_gate()).is_empty());
    }

    #[test]
    fn disagreeing_sources() {
        let osm = container(&[("recycling:clothes", "yes")]);
        let a = container(&[
            ("recycling:clothes", "yes"),
            ("recycling:shoes", "yes"),
            ("operator", "TexCycle"),
            ("operator:wikidata", "Q85614408"),
        ]);
        let b = container(&[
            ("recycling:clothes", "yes"),
            ("operator", "M-Texx"),
            ("operator:wikidata", "Q122947768"),
        ]);
        let gate = Gate::trusting(&["texcycle_bg", "mtexx_bg"]);
        assert_eq!(
            recycling_changes(&osm, &[("texcycle_bg", &a), ("mtexx_bg", &b)], &gate),
            vec![added("recycling:shoes", "yes")]
        );
    }

    #[test]
    fn test_gate() {
        let mut gate = Gate::default();
        let point = rinki_point();
        let agreeing = container(&[("recycling:paper", "yes")]);
        let refusing = container(&[("recycling:glass_bottles", "no")]);
        let unknown = container(&[("recycling:batteries", "yes")]);
        for _ in 0..9 {
            gate.add(&agreeing, &[(RINKI, &point), ("few", &point)]);
            gate.add(&unknown, &[(RINKI, &point), ("bad", &point)]);
            gate.add(&refusing, &[("bad", &point)]);
        }
        gate.add(&refusing, &[(RINKI, &point)]);
        for _ in 0..10 {
            gate.add(&agreeing, &[("bad", &point)]);
        }
        gate.finish();
        // Rinki: 9 of 10 agree. `bad`: 10 of 19. `few`: only 9.
        assert_eq!(
            gate.counts[RINKI],
            Counts {
                compared: 10,
                agreeing: 9
            }
        );
        assert!(gate.allows(RINKI));
        assert!(!gate.allows("bad"));
        assert!(!gate.allows("few"));
    }
}
