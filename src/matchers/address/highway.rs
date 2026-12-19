//! Numbered highways of the United States and Canada, which addresses
//! and OSM write in many ways: `US HWY 27`, `US 27` and `U.S. Route
//! 27`; `SR-33`, `State Route 33`, `NY 33` and `Vermont Route 33`;
//! `FM 487` and `Farm to Market Road 487`; `Cty Rd 43` and `County
//! Road 43`
//! ([brawer/osmdiffs#1270](https://github.com/brawer/osmdiffs/issues/1270)).
//! A bare `Route 33` or `Highway 33` may be either a US or a state
//! highway.

use crate::matchers::street::words;

/// The kind of a numbered highway.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    /// `I-95`, `Interstate 95`.
    Interstate,
    /// `US 27`, `US Hwy 27`, `U.S. Route 27`, `United States Highway 27`.
    Us,
    /// `SR 33`, `State Route 33`, `NY 33`, `NYS Route 33`, `Vermont
    /// Route 33`, and in Canada `ON-401` or `NB-10`.
    State,
    /// `Route 33`, `Highway 33`: a US or a state highway.
    Any,
    /// `FM 487`, `Farm to Market Road 487`.
    FarmToMarket,
    /// `RM 12`, `Ranch to Market Road 12`.
    RanchToMarket,
    /// `CR 43`, `County Road 43`, `Cty Rd 43`.
    County,
}

impl Class {
    fn compatible(self, other: Class) -> bool {
        self == other
            || matches!(
                (self, other),
                (Class::Any, Class::Us | Class::State) | (Class::Us | Class::State, Class::Any)
            )
    }
}

/// A numbered highway, as [highway] reads it from a street name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Highway {
    class: Class,
    /// The number with any letters joined to it, folded: `27`, `9w`,
    /// `25a`.
    number: String,
    /// `business`, `bypass`, `alternate`, `spur`, `truck` or `loop`,
    /// which make a road of its own.
    qualifier: Option<&'static str>,
}

impl Highway {
    /// Whether `self` and `other` may be the same highway: the same
    /// number and qualifier, and the same class, where a bare `Route`
    /// or `Highway` may be a US or a state highway.
    pub(crate) fn same(&self, other: &Highway) -> bool {
        self.number == other.number
            && self.qualifier == other.qualifier
            && self.class.compatible(other.class)
    }
}

/// The two-letter codes of the US states, territories and Canadian
/// provinces, as in `NY 25A` or `NB-10`.
const STATE_CODES: &[&str] = &[
    "al", "ak", "az", "ar", "ca", "co", "ct", "de", "dc", "fl", "ga", "hi", "id", "il", "in", "ia",
    "ks", "ky", "la", "me", "md", "ma", "mi", "mn", "ms", "mo", "mt", "ne", "nv", "nh", "nj", "nm",
    "ny", "nc", "nd", "oh", "ok", "or", "pa", "ri", "sc", "sd", "tn", "tx", "ut", "vt", "va", "wa",
    "wv", "wi", "wy", "pr", "gu", "vi", // Canada
    "ab", "bc", "mb", "nb", "nl", "ns", "nt", "nu", "on", "pe", "qc", "sk", "yt",
];

/// The names of the US states and Canadian provinces, folded, as in
/// `Vermont Route 253` or `New York State Route 7`.
const STATE_NAMES: &[&str] = &[
    "alabama",
    "alaska",
    "arizona",
    "arkansas",
    "california",
    "colorado",
    "connecticut",
    "delaware",
    "florida",
    "georgia",
    "hawaii",
    "idaho",
    "illinois",
    "indiana",
    "iowa",
    "kansas",
    "kentucky",
    "louisiana",
    "maine",
    "maryland",
    "massachusetts",
    "michigan",
    "minnesota",
    "mississippi",
    "missouri",
    "montana",
    "nebraska",
    "nevada",
    "new hampshire",
    "new jersey",
    "new mexico",
    "new york",
    "north carolina",
    "north dakota",
    "ohio",
    "oklahoma",
    "oregon",
    "pennsylvania",
    "rhode island",
    "south carolina",
    "south dakota",
    "tennessee",
    "texas",
    "utah",
    "vermont",
    "virginia",
    "washington",
    "west virginia",
    "wisconsin",
    "wyoming",
    "puerto rico",
    "alberta",
    "british columbia",
    "manitoba",
    "new brunswick",
    "newfoundland and labrador",
    "nova scotia",
    "ontario",
    "prince edward island",
    "quebec",
    "saskatchewan",
];

/// Words for a road, as in `US Hwy 27` or `State Route 33`.
const ROAD_WORDS: &[&str] = &["route", "rte", "rt", "highway", "hwy", "hy", "road", "rd"];

/// Directions, which may come before or after the highway as the side
/// of the road: `W FM 487`, `Highway 70 S`.
const DIRECTIONS: &[&str] = &[
    "n",
    "s",
    "e",
    "w",
    "ne",
    "nw",
    "se",
    "sw",
    "north",
    "south",
    "east",
    "west",
    "northeast",
    "northwest",
    "southeast",
    "southwest",
];

/// Words after the number that make a road of its own, and their
/// canonical form.
const QUALIFIERS: &[(&str, &str)] = &[
    ("business", "business"),
    ("bus", "business"),
    ("bypass", "bypass"),
    ("byp", "bypass"),
    ("alternate", "alternate"),
    ("alt", "alternate"),
    ("spur", "spur"),
    ("truck", "truck"),
    ("loop", "loop"),
];

/// The class that the words before a highway's number give, or `None`
/// if they don't name a highway.
fn class(prefix: &[String]) -> Option<Class> {
    let p: Vec<&str> = prefix.iter().map(String::as_str).collect();
    let road =
        |rest: &[&str]| rest.is_empty() || (rest.len() == 1 && ROAD_WORDS.contains(&rest[0]));
    let state_road = |rest: &[&str]| match rest {
        ["state", rest @ ..] => road(rest) && !rest.is_empty(),
        rest => road(rest),
    };
    Some(match p.as_slice() {
        ["interstate"] | ["interstate", "highway" | "hwy"] | ["i"] | ["ih"] => Class::Interstate,
        ["united", "states", rest @ ..] | ["u", "s", rest @ ..] | ["us", rest @ ..]
            if road(rest) =>
        {
            Class::Us
        }
        ["state", rest @ ..] | ["st", rest @ ..] if road(rest) && !rest.is_empty() => Class::State,
        ["sr" | "sh" | "srt"] => Class::State,
        ["nys", rest @ ..] if road(rest) => Class::State,
        // Before the state codes: `CO` is Colorado, but `Co Rd` a
        // county road.
        ["cr"]
        | [
            "county" | "cty" | "co",
            "road" | "rd" | "route" | "rte" | "rt" | "highway" | "hwy",
        ] => Class::County,
        [code, rest @ ..] if STATE_CODES.contains(code) && road(rest) => Class::State,
        ["fm"]
        | ["fm" | "farm", "road" | "rd"]
        | ["farm", "to", "market"]
        | ["farm", "to", "market", "road" | "rd"] => Class::FarmToMarket,
        ["rm"]
        | ["rm" | "ranch", "road" | "rd"]
        | ["ranch", "to", "market"]
        | ["ranch", "to", "market", "road" | "rd"] => Class::RanchToMarket,
        [word] if ROAD_WORDS.contains(word) && !matches!(*word, "road" | "rd") => Class::Any,
        _ => {
            // `Vermont Route 253`, `New York State Route 7`.
            let rest = STATE_NAMES.iter().find_map(|name| {
                let n: Vec<&str> = name.split(' ').collect();
                p.starts_with(&n).then(|| &p[n.len()..])
            })?;
            if rest.is_empty() || !state_road(rest) {
                return None;
            }
            Class::State
        }
    })
}

/// The numbered highway that `street` names, such as `US HWY 27 S`,
/// `SR-33`, `Farm to Market Road 487` or `Cty Rd 43`, or `None`. A
/// direction before or after it is the side of the road and doesn't
/// count, as doesn't a `Road` after the number (`Fm 1960 Rd W`).
pub(crate) fn highway(street: &str) -> Option<Highway> {
    let mut w: Vec<String> = words(street).collect();
    while w.first().is_some_and(|x| DIRECTIONS.contains(&x.as_str())) {
        w.remove(0);
    }
    let at = w
        .iter()
        .position(|x| x.starts_with(|c: char| c.is_ascii_digit()))?;
    let number = &w[at];
    let digits = number.bytes().take_while(u8::is_ascii_digit).count();
    let letters = &number[digits..];
    if letters.len() > 2 || !letters.bytes().all(|b| b.is_ascii_lowercase()) {
        return None;
    }
    let class = class(&w[..at])?;
    let mut qualifier = None;
    for word in &w[at + 1..] {
        let word = word.as_str();
        if DIRECTIONS.contains(&word) || matches!(word, "road" | "rd" | "hwy" | "highway") {
            continue;
        }
        match QUALIFIERS.iter().find(|(q, _)| *q == word) {
            Some((_, q)) if qualifier.is_none() => qualifier = Some(*q),
            _ => return None,
        }
    }
    Some(Highway {
        class,
        number: number.clone(),
        qualifier,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(a: &str, b: &str) -> bool {
        match (highway(a), highway(b)) {
            (Some(a), Some(b)) => a.same(&b),
            _ => false,
        }
    }

    #[test]
    fn test_highway() {
        let h = highway("US HWY 27 S").unwrap();
        assert_eq!(
            (h.class, h.number.as_str(), h.qualifier),
            (Class::Us, "27", None)
        );
        let h = highway("NY-19N").unwrap();
        assert_eq!((h.class, h.number.as_str()), (Class::State, "19n"));
        let h = highway("US 1 Business").unwrap();
        assert_eq!(h.qualifier, Some("business"));
        for not in [
            "Main Street",
            "1st Avenue",
            "Rue 12",
            "Yellowhead Hwy 16",
            "State Highway 30 Wallins Corners Road",
            "Road 12",
            "Farm to Market 12 Plaza",
            "Route 123456abc",
        ] {
            assert_eq!(highway(not), None, "{not}");
        }
    }

    #[test]
    fn test_same() {
        for (a, b) in [
            ("US HWY 27 S", "US 27 South"),
            ("US HWY 27", "U.S. Route 27"),
            ("Highway 11W", "US 11W"),
            ("West Highway 90", "United States Highway 90 West"),
            ("SR-33 S", "Highway 33 South"),
            ("State Route 31", "Route 31"),
            ("State Rte 17K", "NY 17K"),
            ("NYS ROUTE 9N", "NY-9N"),
            ("VT 253", "Vermont Route 253"),
            ("New York State Route 7", "NY 7"),
            ("W FM 487", "FM 487"),
            ("Fm 1960 Rd W", "FM 1960 East"),
            ("Farm to Market Road 1960", "FM 1960"),
            ("Ranch Road 12", "RM 12"),
            ("Cty Rd 43", "County Road 43"),
            ("CR 43", "Co Rd 43"),
            ("NB-10", "Route 10"),
            ("I-95", "Interstate 95"),
        ] {
            assert!(same(a, b), "{a} / {b}");
            assert!(same(b, a), "{b} / {a}");
        }
        for (a, b) in [
            ("US 27", "US 28"),
            ("US 9", "US 9W"),
            ("US 1", "US 1 Business"),
            ("County Road 43", "Route 43"),
            ("FM 487", "State Route 487"),
            ("I-95", "Route 95"),
            ("US 7", "NY 7"),
        ] {
            assert!(!same(a, b), "{a} / {b}");
        }
    }
}
