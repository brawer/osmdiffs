//! Québec's French street names in English word order, or with English
//! street types: `Lemire Blvd.` for `Boulevard Lemire`, `Saint-Denis
//! Street` for `Rue Saint-Denis`, `Sherbrooke W` for `Rue Sherbrooke
//! Ouest`
//! ([brawer/osmdiffs#1273](https://github.com/brawer/osmdiffs/issues/1273)).
//! French puts the type before the name and the direction after it,
//! English puts both after the name; [french_keys] reads either into
//! the same key.

use crate::matchers::street::words;

/// Street types, French and English, by the French type they stand
/// for in Québec: `Blvd` and `Boul` are `boulevard`, `Street` is `rue`,
/// `Road` is `chemin`. Folded.
const TYPES: &[(&str, &str)] = &[
    ("av", "avenue"),
    ("ave", "avenue"),
    ("avenue", "avenue"),
    ("bd", "boulevard"),
    ("blvd", "boulevard"),
    ("boul", "boulevard"),
    ("boulevard", "boulevard"),
    ("ch", "chemin"),
    ("chemin", "chemin"),
    ("cote", "cote"),
    ("cres", "croissant"),
    ("crescent", "croissant"),
    ("croissant", "croissant"),
    ("montee", "montee"),
    ("pl", "place"),
    ("place", "place"),
    ("rd", "chemin"),
    ("road", "chemin"),
    ("route", "route"),
    ("rte", "route"),
    ("rue", "rue"),
    ("st", "rue"),
    ("street", "rue"),
];

/// Directions after a street name, French and English, by the
/// French one: `E`, `East` and `Est` are `est`. Folded.
const DIRECTIONS: &[(&str, &str)] = &[
    ("e", "est"),
    ("east", "est"),
    ("est", "est"),
    ("n", "nord"),
    ("nord", "nord"),
    ("north", "nord"),
    ("o", "ouest"),
    ("ouest", "ouest"),
    ("s", "sud"),
    ("south", "sud"),
    ("sud", "sud"),
    ("w", "ouest"),
    ("west", "ouest"),
];

/// A street name read in either order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FrenchKey {
    /// The French type, if the name has one: `boulevard`.
    kind: Option<&'static str>,
    /// The name's own words, folded, with `St` and `Ste` written out,
    /// and without articles in front: `saint denis`, `cote vertu` for
    /// `de la Côte-Vertu`.
    name: Vec<String>,
    /// The French direction after the name, if any: `ouest`.
    direction: Option<&'static str>,
}

impl FrenchKey {
    /// Whether `self` and `other` name the same street. A type that
    /// one of them leaves out, as in `Sherbrooke W` for `Rue Sherbrooke
    /// Ouest`, doesn't count against it.
    pub(crate) fn same(&self, other: &FrenchKey) -> bool {
        self.name == other.name
            && self.direction == other.direction
            && (self.kind == other.kind || self.kind.is_none() || other.kind.is_none())
    }
}

fn lookup(table: &[(&str, &'static str)], word: &str) -> Option<&'static str> {
    table.iter().find(|(w, _)| *w == word).map(|(_, f)| *f)
}

/// `street` as [FrenchKey]s, one for each way to read it: with its
/// type at the front (`Boulevard Lemire`) or the end (`Lemire Blvd.`),
/// or with none, and a direction at the end (`Rue Sherbrooke Ouest`,
/// `Sherbrooke St W`). `Côte-Vertu Blvd` is read both as `Côte Vertu
/// Blvd` and as `Boulevard Côte-Vertu`.
pub(crate) fn french_keys(street: &str) -> Vec<FrenchKey> {
    let mut w: Vec<String> = words(street).collect();
    let direction = (w.len() >= 2)
        .then(|| lookup(DIRECTIONS, w.last()?))
        .flatten();
    if direction.is_some() {
        w.pop();
    }
    let mut readings: Vec<(Option<&'static str>, &[String])> = vec![(None, &w[..])];
    if w.len() >= 2 {
        // `St` in front is `Saint`, as in `St-Denis`.
        if w[0] != "st"
            && let Some(t) = lookup(TYPES, &w[0])
        {
            readings.push((Some(t), &w[1..]));
        }
        if let Some(t) = lookup(TYPES, &w[w.len() - 1]) {
            readings.push((Some(t), &w[..w.len() - 1]));
        }
    }
    readings
        .into_iter()
        .filter_map(|(kind, words)| {
            // `Côte-Vertu Blvd` for `Boulevard de la Côte-Vertu`.
            let articles = words
                .iter()
                .take_while(|x| {
                    matches!(
                        x.as_str(),
                        "de" | "des" | "du" | "d" | "l" | "la" | "le" | "les"
                    )
                })
                .count();
            let name: Vec<String> = words[articles..]
                .iter()
                .map(|x| match x.as_str() {
                    "st" => "saint".to_string(),
                    "ste" => "sainte".to_string(),
                    _ => x.clone(),
                })
                .collect();
            (!name.is_empty()).then_some(FrenchKey {
                kind,
                name,
                direction,
            })
        })
        .collect()
}

/// Whether `atp`, a street as an address writes it, names `osm`, a
/// street as OSM does, in either word order: `Lemire Blvd.` and
/// `Boulevard Lemire`. The address may leave the type out, so that
/// `Sherbrooke W` is `Rue Sherbrooke Ouest`, but OSM's name must have
/// one, so that `rue Papineau` isn't a street that OSM calls just
/// `Papineau`.
pub(crate) fn same_french_street(atp: &str, osm: &str) -> bool {
    let (a, b) = (french_keys(atp), french_keys(osm));
    a.iter()
        .any(|x| b.iter().any(|y| y.kind.is_some() && x.same(y)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_in_either_order() {
        // From AllThePlaces and OSM, 2026-12-09.
        for (atp, osm) in [
            ("Lemire Blvd.", "Boulevard Lemire"),
            ("Lacordaire Blvd.", "Boulevard Lacordaire"),
            ("Saint-Denis Street", "Rue Saint-Denis"),
            ("St-Denis Street", "Rue Saint-Denis"),
            ("Sainte-Catherine Street East", "Rue Sainte-Catherine Est"),
            ("Ste-Catherine St E", "Rue Sainte-Catherine Est"),
            ("Sherbrooke W", "Rue Sherbrooke Ouest"),
            ("Sherbrooke St. West", "Rue Sherbrooke Ouest"),
            ("De la Montagne Street", "Rue de la Montagne"),
            ("Côte-Vertu Blvd", "Boulevard de la Côte-Vertu"),
        ] {
            assert!(same_french_street(atp, osm), "{atp} / {osm}");
        }
    }

    #[test]
    fn different() {
        assert!(!same_french_street(
            "Sherbrooke St E",
            "Rue Sherbrooke Ouest"
        ));
        assert!(!same_french_street("Lemire Blvd", "Rue Lemire"));
        assert!(!same_french_street("Lemire Blvd", "Boulevard Lemieux"));
        assert!(!same_french_street("Street", "Rue"));
        // OSM's name needs a type.
        assert!(!same_french_street("rue Papineau", "Papineau"));
        // `St` in front is `Saint`, not a type.
        assert!(!same_french_street("St Laurent", "Rue Laurent"));
        assert!(same_french_street(
            "St Laurent Blvd",
            "Boulevard Saint-Laurent"
        ));
    }
}
