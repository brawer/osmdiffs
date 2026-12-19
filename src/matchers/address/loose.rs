//! US and Canadian street names that differ by their type or their
//! direction: `S Walnut` for `South Walnut Street`, `W Division St`
//! for `Division Street`, `N 12TH ST` for `12th Street North`
//! ([brawer/osmdiffs#1269](https://github.com/brawer/osmdiffs/issues/1269)).
//! Since `Main Street` and `West Main Street` can both exist, callers
//! take a match only when just one street nearby fits.

use crate::matchers::street::words;

/// Street types, by the type they stand for. Folded.
const TYPES: &[(&str, &str)] = &[
    ("ave", "avenue"),
    ("av", "avenue"),
    ("avenue", "avenue"),
    ("blvd", "boulevard"),
    ("boulevard", "boulevard"),
    ("cir", "circle"),
    ("circle", "circle"),
    ("court", "court"),
    ("ct", "court"),
    ("dr", "drive"),
    ("drive", "drive"),
    ("hwy", "highway"),
    ("highway", "highway"),
    ("lane", "lane"),
    ("ln", "lane"),
    ("parkway", "parkway"),
    ("pkwy", "parkway"),
    ("pl", "place"),
    ("place", "place"),
    ("rd", "road"),
    ("road", "road"),
    ("st", "street"),
    ("street", "street"),
    ("ter", "terrace"),
    ("terrace", "terrace"),
    ("tr", "trail"),
    ("trail", "trail"),
    ("trl", "trail"),
    ("way", "way"),
];

/// The direction that a folded word stands for.
fn direction(word: &str) -> Option<&'static str> {
    Some(match word {
        "n" | "north" => "n",
        "s" | "south" => "s",
        "e" | "east" => "e",
        "w" | "west" => "w",
        "ne" | "northeast" => "ne",
        "nw" | "northwest" => "nw",
        "se" | "southeast" => "se",
        "sw" | "southwest" => "sw",
        _ => return None,
    })
}

/// Number words for the first streets: `First Avenue` is `1st Avenue`.
fn number_word(word: &str) -> Option<&'static str> {
    Some(match word {
        "first" => "1",
        "second" => "2",
        "third" => "3",
        "fourth" => "4",
        "fifth" => "5",
        "sixth" => "6",
        "seventh" => "7",
        "eighth" => "8",
        "ninth" => "9",
        "tenth" => "10",
        "eleventh" => "11",
        "twelfth" => "12",
        _ => return None,
    })
}

/// A street name without its type and directions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LooseKey {
    /// The name's own words, folded, with ordinals as numbers: `12`
    /// for `12th`, `saint charles` for `St Charles`.
    name: Vec<String>,
    /// The type, if any: `street`.
    kind: Option<&'static str>,
    /// The directions at either end, sorted: `n` for `N 12th St` and
    /// for `12th Street North`.
    directions: Vec<&'static str>,
}

impl LooseKey {
    /// Whether `self`, a street as an address writes it, may be
    /// `osm`, a street as OSM names it: the same name, the same type
    /// unless one of them has none, and the same directions unless one
    /// of them has none.
    pub(crate) fn may_be(&self, osm: &LooseKey) -> bool {
        self.may_be_elsewhere(osm)
            && (self.directions == osm.directions
                || self.directions.is_empty()
                || osm.directions.is_empty())
    }

    /// Whether `self` and `osm` have the same directions.
    pub(crate) fn same_directions(&self, osm: &LooseKey) -> bool {
        self.directions == osm.directions
    }

    /// Whether `osm` is a street of the same name and type as `self`,
    /// with any directions: `West Main Street` for `E Main St`.
    pub(crate) fn may_be_elsewhere(&self, osm: &LooseKey) -> bool {
        self.name == osm.name
            && (self.kind == osm.kind || self.kind.is_none() || osm.kind.is_none())
    }
}

/// `street` as a [LooseKey]: a direction at the front (`S Walnut`), a
/// type and a direction at the end (`12th Street North`, `Lake
/// Bonavista Dr SE`), and the rest as its name. `None` if no name is
/// left, as for `North Street`, which is `North` with a type.
pub(crate) fn loose_key(street: &str) -> Option<LooseKey> {
    // `Boice's Lane`, whose `s` is no direction.
    let street = ["'s", "’s", "'S", "’S"]
        .iter()
        .fold(street.to_string(), |s, p| s.replace(p, ""));
    let mut w: Vec<String> = words(&street).collect();
    let mut directions = Vec::new();
    // Directions and the type at the end, in either order.
    let mut kind = None;
    loop {
        if w.len() < 2 {
            break;
        }
        let last = w.last()?.as_str();
        if let Some(d) = direction(last) {
            directions.push(d);
            w.pop();
        } else if kind.is_none()
            && let Some(t) = TYPES.iter().find(|(k, _)| *k == last).map(|(_, t)| *t)
        {
            kind = Some(t);
            w.pop();
        } else {
            break;
        }
    }
    if w.len() >= 2
        && let Some(d) = direction(&w[0])
    {
        directions.push(d);
        w.remove(0);
    }
    let name: Vec<String> = w
        .into_iter()
        .enumerate()
        .map(|(i, x)| {
            if i == 0 && x == "st" {
                return "saint".to_string();
            }
            if let Some(n) = number_word(&x) {
                return n.to_string();
            }
            let digits = x.bytes().take_while(u8::is_ascii_digit).count();
            if digits > 0 && matches!(&x[digits..], "st" | "nd" | "rd" | "th") {
                return x[..digits].to_string();
            }
            x
        })
        .collect();
    directions.sort_unstable();
    directions.dedup();
    (!name.is_empty()).then_some(LooseKey {
        name,
        kind,
        directions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn may_be(atp: &str, osm: &str) -> bool {
        match (loose_key(atp), loose_key(osm)) {
            (Some(a), Some(o)) => a.may_be(&o),
            _ => false,
        }
    }

    #[test]
    fn missing_or_moved() {
        // From the issue, AllThePlaces and OSM, 2026-12-09.
        for (atp, osm) in [
            ("S Walnut", "South Walnut Street"),
            ("W Memorial", "West Memorial Road"),
            ("W Division St", "Division Street"),
            ("Lake Bonavista Dr", "Lake Bonavista Drive SE"),
            ("N 12TH ST", "12th Street North"),
            ("Ridge Rd W", "West Ridge Road"),
            ("E Moore", "Moore Avenue"),
            ("First Ave", "1st Avenue"),
            ("St Charles", "Saint Charles Street"),
            ("Boice's Lane", "Boice Lane"),
        ] {
            assert!(may_be(atp, osm), "{atp} / {osm}");
        }
    }

    #[test]
    fn different() {
        assert!(!may_be("Main St", "Main Avenue"));
        assert!(!may_be("N Main St", "South Main Street"));
        assert!(!may_be("Main St", "Maine Street"));
        assert!(!may_be("12th St", "13th Street"));
        // `North Street` is a name, not a direction.
        assert!(loose_key("North St").is_some_and(|k| k.name == ["north"]));
        assert!(!may_be("North St", "Street"));
        // A possessive `s` is no direction.
        assert!(loose_key("Boice's Lane").is_some_and(|k| k.directions.is_empty()));
    }
}
