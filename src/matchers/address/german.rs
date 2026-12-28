//! Addresses in Germany, Austria, Switzerland and Liechtenstein that
//! the general rules of [super::split] don't take apart
//! ([brawer/osmdiffs#1306](https://github.com/brawer/osmdiffs/issues/1306)):
//! text after the house number, without a comma ([street_number_head]),
//! and compound street names written apart or together
//! ([compound_key]). See "Germany, Austria and Switzerland" in
//! `docs/notes/2026-12-11-address-formats.md`.

use super::street::match_key;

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
/// `Schadowstrasse` and `84` for `Schadowstrasse 84 40212 Duesseldorf`.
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
        if !house_number(word) {
            continue;
        }
        if i + 1 >= words.len() || !ends_in_street_type(street) {
            return None;
        }
        return Some((street, word));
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
}
