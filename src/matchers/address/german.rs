//! Addresses in Germany, Austria, Switzerland and Liechtenstein that
//! the general rules of [super::split] don't take apart
//! ([brawer/osmdiffs#1306](https://github.com/brawer/osmdiffs/issues/1306)):
//! text after the house number, without a comma ([street_number_head]),
//! and compound street names written apart or together
//! ([compound_key]). See "Germany, Austria and Switzerland" in
//! `docs/notes/2026-12-11-address-formats.md`.

use super::unit::{Unit, is_unit_number};
use crate::matchers::street::match_key;

/// German street types, lowercase and without a trailing dot, that end
/// a street name, as a word of their own (`Wiener Straße`) or joined
/// to it (`Schadowstrasse`, `Weblingergürtel`).
const STREET_TYPES: &[&str] = &[
    "straße",
    "strasse",
    "str",
    "gasse",
    "weg",
    "platz",
    "allee",
    "ring",
    "damm",
    "ufer",
    "chaussee",
    "gürtel",
    "zeile",
    "steig",
    "pfad",
    "promenade",
    "lände",
    "kai",
    "graben",
    "markt",
];

/// Whether `street` ends in a German street type of [STREET_TYPES],
/// as `Wiener Straße`, `Schadowstrasse` or `Hauptstr.` do.
fn ends_in_street_type(street: &str) -> bool {
    let Some(last) = street.split_whitespace().last() else {
        return false;
    };
    let last = last.trim_end_matches('.').to_lowercase();
    STREET_TYPES.iter().any(|t| last.ends_with(t))
}

/// Whether `word` is a house number as a whole: digits, then maybe one
/// letter (`16a`) or a range (`189-193`, `5-7a`).
fn house_number(word: &str) -> bool {
    let b = word.as_bytes();
    let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 || digits > 4 {
        return false;
    }
    let mut rest = &word[digits..];
    if let Some(range) = rest.strip_prefix('-') {
        let n = range.bytes().take_while(u8::is_ascii_digit).count();
        if n == 0 || n > 4 {
            return false;
        }
        rest = &range[n..];
    }
    rest.is_empty() || (rest.chars().count() == 1 && rest.chars().all(char::is_alphabetic))
}

/// A street with a German street type and its house number at the
/// start of a line, with other text after them but no comma between:
/// `Wiener Straße` and `3` for `Wiener Straße 3 Top 16A`, `Wittener
/// Straße` and `301` for `Wittener Straße 301 Rockers Bikeshop`,
/// `BADENERSTRASSE` and `330` for `BADENERSTRASSE 330 POSTFACH`,
/// `Schadowstrasse` and `84` for `Schadowstrasse 84 40212 Duesseldorf`,
/// `Wiener Straße` and `3` for `Wiener Straße 3/Top 4`.
/// The text after is left unparsed. Only the first comma-separated part
/// counts, and the street must have no digit, so that numbered roads
/// (`B 27`) are left alone. `None` if nothing follows the number,
/// since the general rules split such lines already.
///
/// The general rules read `Wiener Straße 3 Top 16A` as the street
/// `Wiener Straße 3 Top` and the number `16A`, so the lookup asks for
/// this split only once that street isn't found, and only in Germany,
/// Austria, Switzerland and Liechtenstein.
pub(crate) fn street_number_head(line: &str) -> Option<(&str, &str)> {
    let seg = line.split(',').next()?.trim();
    let words: Vec<(usize, &str)> = seg
        .split_whitespace()
        .map(|w| (w.as_ptr() as usize - seg.as_ptr() as usize, w))
        .collect();
    for (i, &(at, word)) in words.iter().enumerate().skip(1) {
        let street = seg[..at].trim_end();
        if street.bytes().any(|b| b.is_ascii_digit()) {
            return None;
        }
        // `3/Top 4`, as Austrian addresses join the door.
        let number = word
            .split_once('/')
            .filter(|(_, rest)| rest.starts_with(char::is_alphabetic))
            .map_or(word, |(number, _)| number);
        if !house_number(number) {
            continue;
        }
        let more = i + 1 < words.len() || number.len() < word.len();
        if !more || !ends_in_street_type(street) {
            return None;
        }
        return Some((street, number));
    }
    None
}

/// `name` folded as [match_key] folds it, without spaces, hyphens and
/// dots, and with a final `str` written out as `strasse`: the same for
/// `Kaiserebersdorferstrasse` and `Kaiser-Ebersdorfer Straße`, for
/// `Weblingergürtel` and `Weblinger Gürtel`, for `Humboldt Ring` and
/// `Humboldtring`, and for `Hauptstr.` and `Hauptstraße`. Compound
/// names are written together or apart in German, and AllThePlaces and
/// OSM don't always agree; the lookup compares these keys only once
/// nothing else fits, and only in Germany, Austria, Switzerland and
/// Liechtenstein. `None` if `name` has no letter.
pub(crate) fn compound_key(name: &str) -> Option<String> {
    let mut key: String = match_key(name)
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    if !key.chars().any(char::is_alphabetic) {
        return None;
    }
    // `ß` folds to `s` or `ss`, depending on the folding; take both
    // `ss` and `s` to one letter.
    key = key.replace("ss", "s");
    if key.ends_with("str") {
        key.push_str("ase");
    }
    Some(key)
}

/// Austrian door numbers, *Top* in an Austrian address, outside the
/// slices of `used`: `16A` for `Top 16A`, `1` for `(TOP 1)`, `4` for
/// `12/Top 4` or `Top4`. In Austria, OSM tags them as `addr:door`,
/// with the number only, and keeps `addr:unit` for the *Stiege* or
/// *Haus* (`17a/5/3` is `addr:housenumber=17a`, `addr:unit=5`,
/// `addr:door=3`), as
/// [DE:Adressen in Österreich](https://wiki.openstreetmap.org/wiki/DE:Adressen_in_%C3%96sterreich)
/// says. OSM Austria had 2,050 `addr:door`, mostly bare numbers, and
/// 140,590 `addr:unit`, mostly the bare numbers of *Stiegen* on
/// buildings (2026-12-27). `Top` needs a number after it, so that
/// `Top OG` and `Topfmarkt` have none.
pub(crate) fn austrian_doors<'a>(line: &'a str, used: &[&str]) -> Vec<Unit<'a>> {
    let base = line.as_ptr() as usize;
    let used: Vec<(usize, usize)> = used
        .iter()
        .map(|u| {
            let at = (u.as_ptr() as usize).wrapping_sub(base);
            (at, at + u.len())
        })
        .filter(|&(s, e)| e <= line.len() && s <= e)
        .collect();
    let overlaps = |s: usize, e: usize| used.iter().any(|&(us, ue)| s < ue && us < e);
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(found) = line[from..]
        .char_indices()
        .find(|&(i, _)| {
            let at = from + i;
            line[at..]
                .get(..3)
                .is_some_and(|w| w.eq_ignore_ascii_case("top"))
                && !line[..at].ends_with(char::is_alphanumeric)
        })
        .map(|(i, _)| from + i)
    {
        let start = found;
        from = start + 3;
        let rest = &line[from..];
        let after = rest.trim_start_matches(['.', ':']).trim_start();
        let value_start = line.len() - after.len();
        let len = after
            .find(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')'))
            .unwrap_or(after.len());
        let value = after[..len].trim_end_matches(['.', ':', '/', '-']);
        // `Top4`, but not `Topfmarkt`: a glued number starts with a
        // digit.
        let glued = value_start == from;
        if value.is_empty()
            || !is_unit_number(value)
            || !value.bytes().any(|b| b.is_ascii_digit())
            || (glued && !value.starts_with(|c: char| c.is_ascii_digit()))
        {
            continue;
        }
        let end = value_start + value.len();
        if overlaps(start, end) {
            continue;
        }
        out.push(Unit {
            text: &line[start..end],
            values: vec![value],
        });
        from = end;
    }
    out
}

/// The door number of ATP's `addr:unit` in Austria, if that is nothing
/// but a door number: `3` for `Top 3` or `TOP 3`. See [austrian_doors].
pub(crate) fn austrian_door(unit: &str) -> Option<&str> {
    let unit = unit.trim();
    match austrian_doors(unit, &[]).as_slice() {
        [door] if door.text == unit => Some(door.values[0]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_street_number_head() {
        let h = street_number_head;
        assert_eq!(h("Wiener Straße 3 Top 16A"), Some(("Wiener Straße", "3")));
        assert_eq!(
            h("Wittener Straße 301 Rockers Bikeshop"),
            Some(("Wittener Straße", "301"))
        );
        assert_eq!(
            h("BADENERSTRASSE 330 POSTFACH"),
            Some(("BADENERSTRASSE", "330"))
        );
        assert_eq!(
            h("Schadowstrasse 84 40212 Duesseldorf"),
            Some(("Schadowstrasse", "84"))
        );
        assert_eq!(
            h("Erdbergstraße 189-193 Halle 2, 1030 Wien"),
            Some(("Erdbergstraße", "189-193"))
        );
        assert_eq!(h("Hauptstr. 5a EG"), Some(("Hauptstr.", "5a")));
        assert_eq!(
            h("Wiener Straße 3/Top 4, Wien"),
            Some(("Wiener Straße", "3"))
        );
        assert_eq!(h("Wiener Straße 3/5"), None);
        assert_eq!(
            h("Weblinger Gürtel 25 Shop 3"),
            Some(("Weblinger Gürtel", "25"))
        );
        // Nothing after the number: the general rules split these.
        assert_eq!(h("Wiener Straße 3"), None);
        assert_eq!(h("Wiener Straße 3, 1010 Wien"), None);
        // No German street type before the number.
        assert_eq!(h("Route Principale 9 GARAGE"), None);
        assert_eq!(h("Bahnhof 3 Gleis 4"), None);
        // A numbered road, or a number in the street.
        assert_eq!(h("B 27 Ring 5 Halle"), None);
        assert_eq!(h("Straße des 17. Juni 135 Berlin"), None);
        // No number at all.
        assert_eq!(h("Kantstr. (Bushaltestelle)"), None);
        assert_eq!(h(""), None);
    }

    #[test]
    fn test_compound_key() {
        let same = |a: &str, b: &str| compound_key(a) == compound_key(b);
        assert!(same(
            "Kaiserebersdorferstrasse",
            "Kaiser-Ebersdorfer Straße"
        ));
        assert!(same("Weblingergürtel", "Weblinger Gürtel"));
        assert!(same("Humboldt Ring", "Humboldtring"));
        assert!(same("Hauptstr.", "Hauptstraße"));
        assert!(same("Zürcher Strasse", "Zürcherstrasse"));
        assert!(!same("Wiener Straße", "Wiener Gasse"));
        assert!(!same("Alte Landstraße", "Landstraße"));
        assert_eq!(compound_key("12"), None);
    }

    #[test]
    fn test_austrian_doors() {
        let doors = |line: &str| -> Vec<(String, Vec<String>)> {
            austrian_doors(line, &[])
                .into_iter()
                .map(|u| {
                    (
                        u.text.to_string(),
                        u.values.iter().map(|v| v.to_string()).collect(),
                    )
                })
                .collect()
        };
        let one = |text: &str, value: &str| vec![(text.to_string(), vec![value.to_string()])];
        assert_eq!(doors("Wiener Straße 3 Top 16A"), one("Top 16A", "16A"));
        assert_eq!(doors("Mariahilfer Straße 1 (TOP 12)"), one("TOP 12", "12"));
        assert_eq!(doors("Thürnlhofstraße 30/Top 6, Wien"), one("Top 6", "6"));
        assert_eq!(doors("Schottenpassage Top4"), one("Top4", "4"));
        assert_eq!(doors("Hauptplatz 1 Top. 3"), one("Top. 3", "3"));
        assert_eq!(doors("Ringstraße 5 TOP E.03"), one("TOP E.03", "E.03"));
        assert_eq!(doors("Ringstraße 5 Top 1/4b"), one("Top 1/4b", "1/4b"));
        assert!(doors("Ringstraße 5 Top OG").is_empty());
        assert!(doors("Topfmarkt 3").is_empty());
        assert!(doors("Stoptafelgasse 3").is_empty());
        assert!(doors("Laptop 3").is_empty());
        // Not inside what the street and number took.
        let line = "Top 3";
        assert!(austrian_doors(line, &[&line[4..]]).is_empty());
        assert_eq!(austrian_door("Top 3"), Some("3"));
        assert_eq!(austrian_door(" TOP 12A "), Some("12A"));
        assert_eq!(austrian_door("3"), None);
        assert_eq!(austrian_door("Top 3, EG"), None);
    }
}
