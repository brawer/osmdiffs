//! Units and floors after a US or Canadian street, without a comma:
//! `200` in `401 Main St 200`, `A` in `145 Main St A`, `Ste104` in
//! `1982 Main St Ste104`, `STE B` in `2424 Main St.STE B`, `SUITE` in
//! `2424 Main St SUITE`, `2nd Floor` in `3663 Main St 2nd Floor`
//! ([brawer/osmdiffs#1294](https://github.com/brawer/osmdiffs/issues/1294)).
//!
//! The splitter keeps these in the street, since a number after a
//! street is a house number in much of the world (`Hauptstr. 5`) and a
//! road number in North America (`Highway 198 198`, `County Rd 462`).
//! So [unit_tail] only takes a tail off a street that ends in a street
//! type or a direction and isn't a numbered road, and the lookup only
//! asks for it in the US and Canada, once the street as written isn't
//! found.

use super::highway;
use super::unit::Unit;

/// What the tail after a street is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TailKind<'a> {
    /// A unit, for `addr:unit`, with its value as written: `200` in
    /// `200`, `B` in `STE B`, `104` in `Ste104`. `bare` if nothing but
    /// its place says that it is a unit, as for `200` or `A`.
    Unit { value: &'a str, bare: bool },
    /// A floor or building, which other rules take: `2nd Floor`, `Bldg
    /// 2`.
    Other,
    /// A unit word without a number, which says nothing: `SUITE`,
    /// `Space`.
    Word,
}

/// A street and the tail after it, both slices of the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UnitTail<'a> {
    /// The street without the tail: `Main St` for `Main St 200`, `Main
    /// St.` for `Main St.STE B`.
    pub(crate) street: &'a str,
    /// The tail, as written: `200`, `STE B`.
    pub(crate) text: &'a str,
    pub(crate) kind: TailKind<'a>,
}

/// Street types after which a tail may follow. Lowercase, without a
/// trailing dot. Highways and routes are left out, since a number after
/// them is their own (`Highway 198 198`).
const STREET_TYPES: &[&str] = &[
    "alley",
    "ave",
    "av",
    "avenue",
    "blvd",
    "boulevard",
    "cir",
    "circle",
    "court",
    "cove",
    "ct",
    "cv",
    "dr",
    "drive",
    "expressway",
    "expy",
    "freeway",
    "fwy",
    "lane",
    "ln",
    "loop",
    "parkway",
    "pike",
    "pkwy",
    "pky",
    "pl",
    "place",
    "plaza",
    "plz",
    "rd",
    "road",
    "sq",
    "square",
    "st",
    "street",
    "ter",
    "terrace",
    "tpke",
    "trail",
    "trl",
    "turnpike",
    "way",
];

/// Directions after a street, as in `16 NW 13th Ave` or `Main St N`.
/// Lowercase, without a trailing dot.
const DIRECTIONS: &[&str] = &[
    "e",
    "east",
    "n",
    "ne",
    "north",
    "northeast",
    "northwest",
    "nw",
    "s",
    "se",
    "south",
    "southeast",
    "southwest",
    "sw",
    "w",
    "west",
];

/// Words that make a road a numbered one, so that a number after it is
/// the road's: `US Highway 202 206`, `Nys Route 12F`, `E COUNTRY RD
/// 462`, `W ST RD 10`. Lowercase, without a trailing dot.
const NUMBERED_ROAD_WORDS: &[&str] = &[
    "co",
    "country",
    "county",
    "cr",
    "cty",
    "farm",
    "fm",
    "highway",
    "hwy",
    "interstate",
    "market",
    "ranch",
    "rm",
    "route",
    "rt",
    "rte",
    "sr",
    "state",
    "us",
];

/// Words before the number of a unit: `Ste 104`, `Suite# B`, `Ut F`.
/// Lowercase, without a trailing `.`, `#` or `:`.
const UNIT_WORDS: &[&str] = &[
    "apartment",
    "apt",
    "room",
    "rm",
    "space",
    "spc",
    "ste",
    "suite",
    "unit",
    "ut",
];

/// Words of floors and buildings, which [super::floors] and
/// [super::buildings] take: `Floor 2`, `2nd Fl`, `Bldg.# 2446`.
const OTHER_WORDS: &[&str] = &[
    "bld", "bldg", "building", "fl", "floor", "flr", "level", "lvl",
];

/// Words between a unit word and its number: `Suite No. 5`, `Ste # 5`.
const NUMBER_SIGNS: &[&str] = &["#", "no", "no.", "number"];

/// `word` in lowercase, without a trailing `.`, `#` or `:`.
fn bare_word(word: &str) -> String {
    word.trim_end_matches(['.', '#', ':']).to_lowercase()
}

/// Whether `word` ends a street: a street type or a direction, as in
/// `St`, `Pkwy.`, `NW` or `Ave;`.
fn ends_street(word: &str) -> bool {
    let word = word
        .trim_end_matches([';', ','])
        .trim_end_matches('.')
        .to_lowercase();
    STREET_TYPES.contains(&word.as_str()) || DIRECTIONS.contains(&word.as_str())
}

/// Whether `value` may be the number of a unit after its word: `104`,
/// `B`, `EF`, `A-B`, `07B`, `101`.
fn is_unit_value(value: &str) -> bool {
    let Some(first) = value.chars().next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric()
        || value.len() > 8
        || !value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return false;
    }
    if value.bytes().any(|b| b.is_ascii_digit()) {
        // Not an ordinal, which is a floor: `2nd`.
        let lower = value.to_lowercase();
        let digits = lower.bytes().take_while(u8::is_ascii_digit).count();
        return !matches!(&lower[digits..], "st" | "nd" | "rd" | "th");
    }
    let letters = value.chars().filter(char::is_ascii_alphabetic).count();
    letters <= 3 && value.chars().all(|c| c.is_ascii_uppercase() || c == '-')
}

/// Whether `word` is a unit on its own: a number of at most four
/// digits with at most one letter (`200`, `2260`, `07B`, `12-A`), or a
/// capital letter that isn't a direction (`A`). Not five digits, which
/// would be a ZIP code.
fn is_bare_unit(word: &str) -> bool {
    let b = word.as_bytes();
    let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 {
        return b.len() == 1
            && b[0].is_ascii_uppercase()
            && !matches!(b[0], b'N' | b'S' | b'E' | b'W');
    }
    let rest = word[digits..].strip_prefix('-').unwrap_or(&word[digits..]);
    digits <= 4 && (rest.is_empty() || rest.len() == 1 && rest.as_bytes()[0].is_ascii_alphabetic())
}

/// Whether `word` is an ordinal or a number, as before a floor word:
/// `2nd`, `3`.
fn is_floor_number(word: &str) -> bool {
    let lower = word.to_lowercase();
    let digits = lower.bytes().take_while(u8::is_ascii_digit).count();
    digits > 0 && matches!(&lower[digits..], "" | "st" | "nd" | "rd" | "th")
}

/// What `tail`, the words after a street, is, if it is a unit or floor.
fn tail_kind(tail: &str) -> Option<TailKind<'_>> {
    let words: Vec<&str> = tail.split_whitespace().collect();
    let first = *words.first()?;
    if words.len() > 3 {
        return None;
    }
    let lower = if first == "#" {
        String::from("#")
    } else {
        bare_word(first)
    };
    if words.len() == 1 {
        if is_bare_unit(first) {
            return Some(TailKind::Unit {
                value: first,
                bare: true,
            });
        }
        if let Some(value) = first.strip_prefix('#')
            && is_unit_value(value)
        {
            return Some(TailKind::Unit { value, bare: false });
        }
        if UNIT_WORDS.contains(&lower.as_str()) || OTHER_WORDS.contains(&lower.as_str()) {
            return Some(TailKind::Word);
        }
        // `Ste104`, `Unit6`, `STE#5`: a unit word glued to its number,
        // which must start with a digit without a sign between them,
        // so that `Stevens` is no unit.
        return UNIT_WORDS.iter().find_map(|w| {
            let head = first.get(..w.len())?;
            if !head.eq_ignore_ascii_case(w) {
                return None;
            }
            let rest = &first[w.len()..];
            let value = rest.trim_start_matches(['.', '#', ':']);
            let ok = is_unit_value(value)
                && (value.len() < rest.len() || value.starts_with(|c: char| c.is_ascii_digit()));
            ok.then_some(TailKind::Unit { value, bare: false })
        });
    }
    // `2nd Floor`, `3 Fl`
    if words.len() == 2
        && is_floor_number(first)
        && OTHER_WORDS.contains(&bare_word(words[1]).as_str())
    {
        return Some(TailKind::Other);
    }
    // `Bldg.# 2446`, `Floor 2`, `Building Number 101`
    if OTHER_WORDS.contains(&lower.as_str()) {
        return Some(TailKind::Other);
    }
    // `Ste 104`, `Suite# B`, `Ste No. 5`, `# 101`
    if lower == "#" || UNIT_WORDS.contains(&lower.as_str()) {
        let mut rest = &words[1..];
        if rest.len() == 2 && NUMBER_SIGNS.contains(&rest[0].to_lowercase().as_str()) {
            rest = &rest[1..];
        }
        if let [value] = rest {
            let value = value.trim_start_matches('#');
            if is_unit_value(value) {
                return Some(TailKind::Unit { value, bare: false });
            }
        }
    }
    None
}

/// Whether `street` may have a unit after it: it has two words or more,
/// ends in a street type or a direction, and isn't a numbered road.
fn takes_tail(street: &str) -> bool {
    let words: Vec<&str> = street.split_whitespace().collect();
    words.len() >= 2
        && words.last().is_some_and(|w| ends_street(w))
        && !words.iter().any(|w| {
            let w = w.trim_end_matches([';', ',', '.']).to_lowercase();
            NUMBERED_ROAD_WORDS.contains(&w.as_str()) || w.starts_with("i-")
        })
        && highway(street).is_none()
        && !is_state_road(&words)
}

/// Whether `words` end in `St Rd`, a state road, as in `W ST RD 10`.
fn is_state_road(words: &[&str]) -> bool {
    let bare = |w: &str| w.trim_end_matches([';', ',', '.']).to_lowercase();
    matches!(words, [.., st, rd] if bare(st) == "st" && matches!(bare(rd).as_str(), "rd" | "road"))
}

/// `street` without a unit or floor after it, as US and Canadian lines
/// write them without a comma, or `None` if it has none: `Main St` and
/// `200` for `Main St 200`; `Main St.` and `STE B` for `Main St.STE B`.
/// The street before the tail must end in a street type or direction,
/// and not be a numbered road, so that `US Highway 202 206`, `E
/// COUNTRY RD 462` and `W ST RD 10` keep their numbers. Of the places
/// where `street` could be cut, the last one wins.
pub(crate) fn unit_tail(street: &str) -> Option<UnitTail<'_>> {
    let street = street.trim_end();
    // Where the tail may start, and where the street before it ends.
    let mut cuts = Vec::new();
    let mut words = street
        .split_whitespace()
        .map(|w| (w.as_ptr() as usize - street.as_ptr() as usize, w))
        .peekable();
    while let Some((at, word)) = words.next() {
        let end = at + word.len();
        if let Some(&(next, _)) = words.peek() {
            cuts.push((end, next));
        }
        // `St.STE B`: no space after the street type's dot.
        if let Some(dot) = word.find('.')
            && dot + 1 < word.len()
            && word[dot + 1..].starts_with(|c: char| c.is_ascii_alphabetic())
        {
            cuts.push((at + dot + 1, at + dot + 1));
        }
    }
    cuts.sort_unstable();
    cuts.into_iter().rev().find_map(|(end, start)| {
        let before = street[..end].trim_end_matches([' ', ';', ',']);
        let text = street[start..].trim_start_matches([';', ',', ' ']);
        if text.is_empty() || !takes_tail(before) {
            return None;
        }
        let kind = tail_kind(text)?;
        Some(UnitTail {
            street: before,
            text,
            kind,
        })
    })
}

/// The units after the slices of `used` that are streets, as
/// [unit_tail] finds them, outside the slices of `used`: `200` in `401
/// Main St 200`, with `true` because only its place says that it is a
/// unit; `B` in `2424 Main St.STE B`, with `false`. A street's tail
/// runs to the next comma. Only for the US and Canada, and only after
/// the lookup took the tail off the street.
pub(crate) fn tail_units<'a>(line: &'a str, used: &[&str]) -> Vec<(Unit<'a>, bool)> {
    let base = line.as_ptr() as usize;
    let spans: Vec<(usize, usize)> = used
        .iter()
        .map(|u| {
            let at = (u.as_ptr() as usize).wrapping_sub(base);
            (at, at + u.len())
        })
        .filter(|&(s, e)| e <= line.len() && s < e)
        .collect();
    let mut out = Vec::new();
    for &(start, end) in &spans {
        let part_end = line[end..].find(',').map_or(line.len(), |i| end + i);
        let Some(tail) = unit_tail(&line[start..part_end]) else {
            continue;
        };
        let TailKind::Unit { value, bare } = tail.kind else {
            continue;
        };
        let at = tail.text.as_ptr() as usize - base;
        let text_end = at + tail.text.len();
        if tail.street.len() != end - start || spans.iter().any(|&(s, e)| at < e && s < text_end) {
            continue;
        }
        out.push((
            Unit {
                text: tail.text,
                values: vec![value],
            },
            bare,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tail(street: &str) -> Option<(&str, &str, TailKind<'_>)> {
        unit_tail(street).map(|t| (t.street, t.text, t.kind))
    }

    fn bare(value: &str) -> TailKind<'_> {
        TailKind::Unit { value, bare: true }
    }

    fn unit(value: &str) -> TailKind<'_> {
        TailKind::Unit { value, bare: false }
    }

    #[test]
    fn test_unit_tail() {
        assert_eq!(tail("Main St 200"), Some(("Main St", "200", bare("200"))));
        assert_eq!(
            tail("Polaris Pkwy. 2260"),
            Some(("Polaris Pkwy.", "2260", bare("2260")))
        );
        assert_eq!(tail("Main St A"), Some(("Main St", "A", bare("A"))));
        assert_eq!(
            tail("NW 13th Ave 101"),
            Some(("NW 13th Ave", "101", bare("101")))
        );
        assert_eq!(
            tail("East Williams Field Road 112"),
            Some(("East Williams Field Road", "112", bare("112")))
        );
        assert_eq!(
            tail("Main St N 07B"),
            Some(("Main St N", "07B", bare("07B")))
        );
        assert_eq!(
            tail("Main St Ste104"),
            Some(("Main St", "Ste104", unit("104")))
        );
        assert_eq!(tail("Main St Unit6"), Some(("Main St", "Unit6", unit("6"))));
        assert_eq!(
            tail("Main St.STE B"),
            Some(("Main St.", "STE B", unit("B")))
        );
        assert_eq!(
            tail("Main St SUITE"),
            Some(("Main St", "SUITE", TailKind::Word))
        );
        assert_eq!(
            tail("Main St Space"),
            Some(("Main St", "Space", TailKind::Word))
        );
        assert_eq!(
            tail("Main St 2nd Floor"),
            Some(("Main St", "2nd Floor", TailKind::Other))
        );
        assert_eq!(
            tail("Bemiss Rd Suite# B"),
            Some(("Bemiss Rd", "Suite# B", unit("B")))
        );
        assert_eq!(
            tail("N Azusa Ave Ste EF"),
            Some(("N Azusa Ave", "Ste EF", unit("EF")))
        );
        assert_eq!(
            tail("Joe B Jackson Pkwy Ste A-B"),
            Some(("Joe B Jackson Pkwy", "Ste A-B", unit("A-B")))
        );
        assert_eq!(
            tail("Grand Ave Ut F"),
            Some(("Grand Ave", "Ut F", unit("F")))
        );
        assert_eq!(
            tail("S. Craycroft Rd. Bldg.# 2446"),
            Some(("S. Craycroft Rd.", "Bldg.# 2446", TailKind::Other))
        );
        assert_eq!(
            tail("Barrington Way Building Number 101"),
            Some(("Barrington Way", "Building Number 101", TailKind::Other))
        );
        assert_eq!(
            tail("Main St; Ste 150"),
            Some(("Main St", "Ste 150", unit("150")))
        );
    }

    #[test]
    fn test_unit_tail_none() {
        for street in [
            "Main St",
            "Main St N",
            "Main Street West",
            // Numbered roads keep their numbers.
            "US Highway 202 206",
            "Highway 198 198",
            "E COUNTRY RD 462",
            "W ST RD 10",
            "Nys Route 12F",
            "County Road 5 N 12",
            "State Rd 7 200",
            "I-95 N 12",
            // Not a street type before the number.
            "Broadway 200",
            "Avenue 42",
            // A ZIP code, not a unit.
            "Main St 20001",
            // Not a unit word.
            "Main St Stevens",
            "Main St Springfield",
            // `St` as the only word.
            "St 200",
        ] {
            assert_eq!(unit_tail(street), None, "{street}");
        }
    }
}
