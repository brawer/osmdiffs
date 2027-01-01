//! Addresses in Denmark. Spiders spell Danish streets in several ways:
//! `ø`, `æ` and `å` as `oe`, `ae` and `aa` or without their marks
//! (`Oestergade`, `Industrivaenget`, `Alborgvej`), the older `aa` for
//! the `å` that OSM writes or the other way round (`Fåborgvej` for
//! `Faaborgvej`), with or without the genitive `s` (`Frederikssundvej`
//! for `Frederikssundsvej`), the street type with or without its
//! article (`Hovedgaden` for `Hovedgade`), apart or joined (`Gl.
//! Køgelandevej` for `Gammel Køge Landevej`), and with the usual
//! shortenings before the name: `Gl.` for `Gammel`, `Nr.` for `Nørre`,
//! `Sdr.` for `Søndre`, `Skt.` for `Sankt`. The postal district after
//! a postcode has a letter (`8000 Aarhus C`, `2450 København SV`), and
//! the floor and side of an office or flat follow the house number
//! (`Kingosgade 17 st tv`, `Bredgade 25, 1. sal`). See "Denmark" in
//! `docs/notes/2026-12-11-address-formats.md`.

use super::floor::Floor;
use crate::matchers::street::match_key;

/// The street types at the end of Danish street names, [match_key]ed,
/// without spaces and folded as in [danish_street_keys], each with the
/// kind of street it is, and whether it is a shortening that only
/// addresses write. Longest first, so that `vejen` wins over `vej`.
const TYPES: &[(&str, char, bool)] = &[
    ("boulevarden", 'B', false),
    ("boulevard", 'B', false),
    ("pladsen", 'P', false),
    ("kvarter", 'K', false),
    ("stradet", 'S', false),
    ("alleen", 'A', false),
    ("strade", 'S', false),
    ("torvet", 'T', false),
    ("vanget", 'W', false),
    ("plads", 'P', false),
    ("gaden", 'G', false),
    ("vejen", 'V', false),
    ("vange", 'W', false),
    ("allee", 'A', false),
    ("blvd", 'B', true),
    ("gade", 'G', false),
    ("torv", 'T', false),
    ("alle", 'A', false),
    ("kvt", 'K', true),
    ("str", 'S', true),
    ("vej", 'V', false),
    ("pl", 'P', true),
];

/// Words that Danish street names shorten before the name, and what
/// they stand for. `St.` is `Store` or `Sankt`, so it gives both.
const PREFIXES: &[(&str, &[&str])] = &[
    ("gl", &["gammel"]),
    ("gml", &["gammel"]),
    ("gamle", &["gammel"]),
    ("nr", &["norre"]),
    ("sdr", &["sondre"]),
    ("ndr", &["nordre"]),
    ("skt", &["sankt"]),
    ("sct", &["sankt"]),
    ("st", &["store", "sankt"]),
    ("kgs", &["kongens"]),
    ("ll", &["lille"]),
];

/// The name before a street type keeps at least this many letters, as
/// in [crate::matchers::address::scandinavian]; a name without a type
/// at least [MIN_UNTYPED_CHARS].
const MIN_STEM_CHARS: usize = 3;
const MIN_UNTYPED_CHARS: usize = 5;

/// `ae`, `oe` and `aa` as one letter, as [match_key] folds `æ` to `ae`,
/// `ø` to `o` and `å` to `a`.
fn fold_digraphs(s: &str) -> String {
    s.replace("aa", "a").replace("ae", "a").replace("oe", "o")
}

/// Keys under which Danish spellings of one street are the same: the
/// name, without spaces or punctuation, with the shortenings of
/// [PREFIXES] written out, `æ`, `ø` and `å` as one letter each however
/// written, and, if it ends in a street type, without a genitive `s`
/// before the type and with the kind of street in place of the type.
/// `Nr. Viumvej` and `Nørre Viumvej` give `norrevium#V`; `Gl. Køgelandevej` and `Gammel Køge Landevej` give
/// `gammelkogelande#V`; `Oestergade`, `Østergade` and `Østergaden`
/// give `oster#G`; `Broloekken` and `Broløkken` give `brolokken`. Only
/// if `shortened` may the type be shortened, as in `Christmas Møllers
/// Pl.`; OSM's names spell it out. Several keys if a shortening stands
/// for several words (`St.`), none if too little of the name is left.
pub(crate) fn danish_street_keys(name: &str, shortened: bool) -> Vec<String> {
    let key = match_key(name);
    let words: Vec<&str> = key.split(' ').filter(|w| !w.is_empty()).collect();
    // Only a word before others is a shortening: `Sdr. Boulevard`, but
    // not the `st` of `Bygade St`.
    let mut variants: Vec<String> = vec![String::new()];
    for (i, word) in words.iter().enumerate() {
        let full: &[&str] = match PREFIXES.iter().find(|(p, _)| p == word) {
            Some((_, full)) if i + 1 < words.len() => full,
            _ => &[],
        };
        if full.is_empty() {
            for v in &mut variants {
                v.push_str(word);
            }
        } else {
            variants = variants
                .iter()
                .flat_map(|v| full.iter().map(move |f| format!("{v}{f}")))
                .collect();
        }
    }
    let mut keys: Vec<String> = variants
        .into_iter()
        .filter_map(|joined| typed_key(&fold_digraphs(&joined), shortened))
        .collect();
    keys.dedup();
    keys
}

/// The key of [danish_street_keys] for `joined`, the folded name
/// without spaces.
fn typed_key(joined: &str, shortened: bool) -> Option<String> {
    if !joined.chars().any(char::is_alphabetic) {
        return None;
    }
    let typed = TYPES.iter().find_map(|&(ending, kind, short)| {
        let stem = joined.strip_suffix(ending)?;
        (stem.chars().count() >= MIN_STEM_CHARS
            && (shortened || !short)
            && stem.chars().any(char::is_alphabetic))
        .then_some((stem, kind))
    });
    match typed {
        Some((stem, kind)) => {
            // `Frederikssundvej` for `Frederikssundsvej`, `Gunnar
            // Clausen Vej` for `Gunnar Clausens Vej`.
            let stem = match stem.strip_suffix('s') {
                Some(base) if base.chars().count() >= MIN_STEM_CHARS => base,
                _ => stem,
            };
            Some(format!("{stem}#{kind}"))
        }
        None => (joined.chars().count() >= MIN_UNTYPED_CHARS).then(|| joined.to_string()),
    }
}

/// Whether `written`, a street as an address in Denmark writes it, may
/// be `osm`, the name of a street in OSM, by [danish_street_keys].
pub(crate) fn same_danish_street(written: &str, osm: &str) -> bool {
    let a = danish_street_keys(written, true);
    if a.is_empty() {
        return false;
    }
    let b = danish_street_keys(osm, false);
    a.iter().any(|k| b.contains(k))
}

/// The towns of Danish postal districts after their postcode in
/// `line`, as slices of it: `Aarhus C` in `Mindet 6, 8000 Aarhus C`,
/// `Rødekro` in `Kirkegade 59, Hjordkær, 6230 Rødekro`, `Karup J` in
/// `Søndergade 3, Frederiks, 7470 Karup J`. A postal district has a
/// name of its own, often of a village far away, or of a town with a
/// letter for its part (`C` for the centre, `SV` for the south-west,
/// `J` for Jutland, `F` for Falster), which OSM names no place, so the
/// name after a postcode of four digits counts as understood. It is
/// the rest of its comma-separated part, of at most four words
/// without digits.
pub(crate) fn danish_post_towns(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for part in line.split(',') {
        let part = part.trim();
        let Some((code, town)) = part.split_once(char::is_whitespace) else {
            continue;
        };
        let town = town.trim();
        let words = town.split_whitespace().count();
        if code.len() == 4
            && code.chars().all(|c| c.is_ascii_digit())
            && !code.starts_with('0')
            && (1..=4).contains(&words)
            && town.chars().any(char::is_alphabetic)
            && town
                .chars()
                .all(|c| c.is_alphabetic() || c.is_whitespace() || matches!(c, '.' | '-'))
        {
            out.push(town);
        }
    }
    out
}

/// The sides of a flat or office on its floor: `tv` (*til venstre*,
/// on the left), `th` (*til højre*, on the right), `mf` (*midt for*,
/// in the middle).
const SIDES: &[&str] = &["tv", "th", "mf"];

/// A word of a line, as a slice of it with its position.
#[derive(Clone, Copy, Debug)]
struct Word<'a> {
    text: &'a str,
    start: usize,
    /// Whether a comma comes before the word.
    after_comma: bool,
}

fn words(line: &str) -> Vec<Word<'_>> {
    let mut out = Vec::new();
    let mut start = None;
    let mut comma = false;
    for (i, c) in line.char_indices() {
        if c.is_whitespace() || c == ',' {
            if let Some(s) = start.take() {
                out.push(Word {
                    text: &line[s..i],
                    start: s,
                    after_comma: comma,
                });
                comma = false;
            }
            comma |= c == ',';
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(s) = start {
        out.push(Word {
            text: &line[s..],
            start: s,
            after_comma: comma,
        });
    }
    out
}

/// The floor that `word` is on its own, folded and without a dot:
/// `st` and `stuen` (the ground floor) are `0`, `kld` and `kælder`
/// (the cellar) `-1`. A side may be joined to it: `st.tv.`.
fn floor_word(word: &str) -> Option<i32> {
    let lower = word.trim_end_matches('.').to_lowercase();
    let lower = match lower.split_once('.') {
        Some((floor, side)) if SIDES.contains(&side) => floor.to_string(),
        _ => lower,
    };
    match lower.as_str() {
        "st" | "stuen" => Some(0),
        "kld" | "kl" | "kælder" | "kaelder" => Some(-1),
        _ => None,
    }
}

/// The number of `1.` or `1`, the floor before `sal` or `etage`.
fn floor_number(word: &str) -> Option<i32> {
    let digits = word.strip_suffix('.').unwrap_or(word);
    if digits.is_empty() || digits.len() > 2 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// A floor at word `i` of `words`: its last word and its value. `st`,
/// `st.`, `stuen`, `kld.`, `1. sal`, `1.sal`, `2. etage`; and `1.` alone
/// if `bare_number` (right after the house number or as a part of
/// its own).
fn floor_at(words: &[Word], i: usize, bare_number: bool) -> Option<(usize, i32)> {
    let w = words.get(i)?.text;
    if let Some(v) = floor_word(w) {
        return Some((i, v));
    }
    let lower = w.to_lowercase();
    for unit in ["sal", "etage"] {
        // `1.sal`
        if let Some(n) = lower.strip_suffix(unit)
            && n.ends_with('.')
            && let Some(v) = floor_number(n)
        {
            return Some((i, v));
        }
    }
    let n = floor_number(w)?;
    if let Some(next) = words.get(i + 1)
        && !next.after_comma
        && matches!(
            next.text.trim_end_matches('.').to_lowercase().as_str(),
            "sal" | "etage"
        )
    {
        return Some((i + 1, n));
    }
    // A bare `1.` is a floor only with its dot, and only if nothing but
    // a side follows in its part.
    let ends_part = words
        .get(i + 1)
        .is_none_or(|n| n.after_comma || is_side(n.text));
    (bare_number && w.ends_with('.') && ends_part).then_some((i, n))
}

fn is_side(word: &str) -> bool {
    SIDES.contains(&word.trim_end_matches('.').to_lowercase().as_str())
}

/// A Danish floor and side found in a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DanishFloor<'a> {
    /// The floor: `st.` in `Algade 6, st. tv.`, `1. sal` in `Bredgade
    /// 25, 1. sal`; none in `Søndre Stationsvej 21, tv.`.
    pub(crate) floor: Option<Floor<'a>>,
    /// The side, folded: `tv` and the `tv.` that writes it.
    pub(crate) side: Option<(&'a str, &'static str)>,
}

/// The floor and side in a Danish line, outside the slices of `used`
/// (the street and house number it was split into): `st. tv.` in
/// `Algade 6, st. tv.`, `1. sal` in `Bredgade 25, 1. sal`, `st` and
/// `th.` in `Sortedam Dosseringen 9 st, th.`. A floor must come right
/// after the house number, or start a part of the line after it; so
/// must a side without a floor. `St 41` and `Tommerup St` (a station)
/// are no floor, since more follows or precedes in their part.
pub(crate) fn danish_floor<'a>(line: &'a str, used: &[&str]) -> Option<DanishFloor<'a>> {
    let base = line.as_ptr() as usize;
    let used: Vec<(usize, usize)> = used
        .iter()
        .map(|u| {
            let at = (u.as_ptr() as usize).wrapping_sub(base);
            (at, at + u.len())
        })
        .filter(|&(s, e)| e <= line.len() && s <= e)
        .collect();
    let words = words(line);
    let is_used = |w: &Word| {
        let end = w.start + w.text.len();
        used.iter().any(|&(s, e)| w.start < e && s < end)
    };
    // The house number: the last used word.
    let last_used = words.iter().rposition(is_used)?;
    let i = last_used + 1;
    let side_at = |k: usize| -> Option<(&'a str, &'static str)> {
        let w = words.get(k)?;
        let folded = w.text.trim_end_matches('.').to_lowercase();
        let side = SIDES.iter().find(|s| **s == folded)?;
        // After the floor, or in a part of its own right after it.
        let ends = words.get(k + 1).is_none_or(|n| n.after_comma);
        ends.then_some((w.text, *side))
    };
    // `Vesterbrogade 167st. tv`: the floor glued to the house number,
    // which the general rules split off.
    let number = &words[last_used];
    let number_end = number.start + number.text.len();
    if let Some(used_end) = used
        .iter()
        .filter(|&&(s, e)| number.start < e && s < number_end)
        .map(|&(_, e)| e)
        .max()
        && used_end < number_end
        && let Some(value) = floor_word(&line[used_end..number_end])
    {
        let side = side_at(i);
        let next = if side.is_some() { i + 1 } else { i };
        if words.get(next).is_some_and(|n| !n.after_comma) {
            return None;
        }
        return Some(DanishFloor {
            floor: Some(Floor {
                text: &line[used_end..number_end],
                values: vec![value],
            }),
            side,
        });
    }
    let first = words.get(i)?;
    // `Søndre Stationsvej 21, tv.`: a side alone, as a part of its own.
    let Some((end, value)) = floor_at(&words, i, true) else {
        return (first.after_comma)
            .then(|| side_at(i))
            .flatten()
            .map(|side| DanishFloor {
                floor: None,
                side: Some(side),
            });
    };
    // The floor ends its part, or a side follows.
    let side = side_at(end + 1);
    let next = if side.is_some() { end + 2 } else { end + 1 };
    if words.get(next).is_some_and(|n| !n.after_comma) {
        return None;
    }
    let last = &words[end];
    let text = &line[first.start..last.start + last.text.len()];
    Some(DanishFloor {
        floor: Some(Floor {
            text,
            values: vec![value],
        }),
        side,
    })
}

/// The street and house number of a line whose first part ends with a
/// Danish floor and side after the house number, as slices of `line`,
/// which the general rules leave unsplit: `Kingosgade` and `17` for
/// `Kingosgade 17 st tv`, `Amagerbrogade` and `55` for `Amagerbrogade
/// 55 st. th.`, `Classensgade` and `11 A` for `Classensgade 11 A. St.
/// Tv.`, `Øster Farimagsgade` and `32` for `Øster Farimagsgade 32st`.
pub(crate) fn danish_house_number_floor(line: &str) -> Option<(&str, &str)> {
    let head = line.split(',').next()?.trim_end();
    let ws = words(head);
    if ws.len() < 2 {
        return None;
    }
    // The house number is the last word that starts with a digit.
    let k = ws
        .iter()
        .rposition(|w| w.text.starts_with(|c: char| c.is_ascii_digit()))?;
    if k == 0 {
        return None;
    }
    let number_word = ws[k];
    let mut number_end = k;
    let mut number = number_word.text.trim_end_matches('.');
    let mut rest_at = k + 1;
    // `32st`: the ground floor glued to the number.
    if let Some(n) = number
        .to_lowercase()
        .strip_suffix("st")
        .map(str::len)
        .map(|l| &number[..l])
        && n.chars().all(|c| c.is_ascii_digit())
        && !n.is_empty()
    {
        if ws.len() > k + 1 {
            let next = ws[k + 1].text;
            if !is_side(next) || ws.len() > k + 2 {
                return None;
            }
        }
        let street = head[..number_word.start].trim_end();
        return street_ok(street).then_some((street, n));
    }
    if !number.chars().all(|c| c.is_ascii_alphanumeric())
        || !number.chars().next()?.is_ascii_digit()
        || number.chars().filter(char::is_ascii_alphabetic).count() > 1
    {
        return None;
    }
    // `11 A.`: a letter apart from the number.
    if let Some(letter) = ws.get(k + 1)
        && letter.text.trim_end_matches('.').len() == 1
        && letter.text.chars().next()?.is_ascii_alphabetic()
        && number.chars().all(|c| c.is_ascii_digit())
        && ws.len() > k + 2
    {
        number_end = k + 1;
        rest_at = k + 2;
    }
    let (end, _) = floor_at(&ws, rest_at, true)?;
    let after = if ws.get(end + 1).is_some_and(|w| is_side(w.text)) {
        end + 2
    } else {
        end + 1
    };
    if after != ws.len() {
        return None;
    }
    let last = ws[number_end];
    let text = &head[number_word.start..last.start + last.text.trim_end_matches('.').len()];
    number = text;
    let street = head[..number_word.start].trim_end();
    street_ok(street).then_some((street, number))
}

/// Whether `street` has a word of at least three letters.
fn street_ok(street: &str) -> bool {
    street
        .split_whitespace()
        .any(|w| w.chars().filter(|c| c.is_alphabetic()).count() >= 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_danish_street_keys() {
        let key = |s| danish_street_keys(s, true);
        assert_eq!(key("Østergade"), vec!["oster#G".to_string()]);
        assert_eq!(key("Oestergade"), key("Østergade"));
        assert_eq!(key("Hovedgaden"), key("Hovedgade"));
        assert_eq!(key("Industrivaenget"), key("Industrivænget"));
        assert_eq!(key("Broloekken"), key("Broløkken"));
        assert_eq!(key("Norrevanget"), key("Nørrevænget"));
        assert_eq!(key("Fåborgvej"), key("Faaborgvej"));
        assert_eq!(key("Alborgvej"), key("Aalborgvej"));
        assert_eq!(key("Frederikssundvej"), key("Frederikssundsvej"));
        assert_eq!(key("Gunnar Clausen Vej"), key("Gunnar Clausens Vej"));
        assert_eq!(key("Nr. Viumvej"), key("Nørre Viumvej"));
        assert_eq!(key("Gl. Køgelandevej"), key("Gammel Køge Landevej"));
        assert_eq!(key("Gamle Århusvej"), key("Gammel Århusvej"));
        assert_eq!(key("Sdr. Boulevard"), key("Søndre Boulevard"));
        assert_eq!(key("Kongenskvarter"), key("Kongens Kvarter"));
        assert_eq!(key("Arne Jacobsen's Alle"), key("Arne Jacobsens Allé"));
        assert_eq!(key("Christmas Møllers Pl."), key("Christmas Møllers Plads"));
        assert_eq!(
            key("St. Graabroedrestræde"),
            vec![
                "storegrabrodre#S".to_string(),
                "sanktgrabrodre#S".to_string()
            ]
        );
        // Kinds of their own.
        assert_ne!(key("Kirkevej"), key("Kirkegade"));
        assert_ne!(key("Torvet"), key("Torvegade"));
        // Too little of the name.
        assert!(key("Vej").is_empty());
        assert!(key("E 45").is_empty());
    }

    #[test]
    fn test_same_danish_street() {
        assert!(same_danish_street("Oestergade", "Østergade"));
        assert!(same_danish_street("Rougsoevej", "Rougsøvej"));
        assert!(same_danish_street("ROSENHOLMSVEJ", "Rosenholmvej"));
        assert!(same_danish_street(
            "St. Graabroedrestræde",
            "Store Gråbrødrestræde"
        ));
        assert!(same_danish_street(
            "Skt. Gertruds Stræde",
            "Sankt Gertruds Stræde"
        ));
        // OSM spells the type out.
        assert!(!same_danish_street(
            "Christmas Møllers Plads",
            "Christmas Møllers Pl."
        ));
        assert!(!same_danish_street("Storegade", "Storevej"));
        assert!(!same_danish_street("Nybovej", "Nyborgvej"));
    }

    #[test]
    fn test_danish_post_towns() {
        let t = danish_post_towns;
        assert_eq!(t("Mindet 6, 8000 Aarhus C"), vec!["Aarhus C"]);
        assert_eq!(
            t("Willy Brandts Vej 1-25, 2450 København SV"),
            vec!["København SV"]
        );
        assert_eq!(t("Kirkegade 59, Hjordkær, 6230 Rødekro"), vec!["Rødekro"]);
        assert_eq!(t("Bredgade 90, 6940 Lem St"), vec!["Lem St"]);
        assert_eq!(t("Vejlevej 114 6000 Kolding"), Vec::<&str>::new());
        assert_eq!(t("Hovedgaden 12, 4600"), Vec::<&str>::new());
        assert_eq!(t("Hovedgaden 12, 4600 Køge 2"), Vec::<&str>::new());
    }

    fn floor_of(line: &str, used: &[&str]) -> Option<(String, Vec<i32>, Option<&'static str>)> {
        let used: Vec<&str> = used
            .iter()
            .map(|u| {
                let at = line.find(u).unwrap();
                &line[at..at + u.len()]
            })
            .collect();
        danish_floor(line, &used).map(|f| {
            let (text, values) = f
                .floor
                .map_or((String::new(), vec![]), |f| (f.text.to_string(), f.values));
            (text, values, f.side.map(|s| s.1))
        })
    }

    #[test]
    fn test_danish_floor() {
        let f = |line, s, n| floor_of(line, &[s, n]);
        assert_eq!(
            f("Algade 6, st. tv.", "Algade", "6"),
            Some(("st.".into(), vec![0], Some("tv")))
        );
        assert_eq!(
            f("Bredgade 25, 1. sal", "Bredgade", "25"),
            Some(("1. sal".into(), vec![1], None))
        );
        assert_eq!(
            f("Algade 16., 1.sal", "Algade", "16"),
            Some(("1.sal".into(), vec![1], None))
        );
        assert_eq!(
            f("Dalumvej 42, st.", "Dalumvej", "42"),
            Some(("st.".into(), vec![0], None))
        );
        assert_eq!(
            f("Kingosgade 17 st tv", "Kingosgade", "17"),
            Some(("st".into(), vec![0], Some("tv")))
        );
        assert_eq!(
            f(
                "Sortedam Dosseringen 9 st, th.",
                "Sortedam Dosseringen",
                "9"
            ),
            Some(("st".into(), vec![0], Some("th")))
        );
        assert_eq!(
            f("Havnepladsen 7, 1.", "Havnepladsen", "7"),
            Some(("1.".into(), vec![1], None))
        );
        assert_eq!(
            f("Reberbanen 7 st., Cimbria Parken", "Reberbanen", "7"),
            Some(("st.".into(), vec![0], None))
        );
        assert_eq!(
            f("Kastetvej 37, kld.", "Kastetvej", "37"),
            Some(("kld.".into(), vec![-1], None))
        );
        assert_eq!(
            f("Søndre Ringgade 28, st.tv.", "Søndre Ringgade", "28"),
            Some(("st.tv.".into(), vec![0], None))
        );
        // Glued to the house number.
        assert_eq!(
            f("Vesterbrogade 167st. tv", "Vesterbrogade", "167"),
            Some(("st.".into(), vec![0], Some("tv")))
        );
        assert_eq!(
            f("Vesterbrogade 167st.", "Vesterbrogade", "167"),
            Some(("st.".into(), vec![0], None))
        );
        assert_eq!(f("Vesterbrogade 167st. tv 5", "Vesterbrogade", "167"), None);
        assert_eq!(f("Vesterbrogade 11A", "Vesterbrogade", "11"), None);
        assert_eq!(
            f("Søndre Stationsvej 21, tv.", "Søndre Stationsvej", "21"),
            Some(("".into(), vec![], Some("tv")))
        );
        // Not floors.
        assert_eq!(f("Hovedgaden 21 tv", "Hovedgaden", "21"), None);
        assert_eq!(
            f("Herlev Hovedgade 25, St 1", "Herlev Hovedgade", "25"),
            None
        );
        assert_eq!(
            f("Vanløse Torv 1, St. 170 Kronen", "Vanløse Torv", "1"),
            None
        );
        assert_eq!(
            f("Bjelkevej 6, Tommerup St, 5690 Tommerup", "Bjelkevej", "6"),
            None
        );
        assert_eq!(f("Vestergade 2, 8000 Aarhus C", "Vestergade", "2"), None);
        assert_eq!(f("Bredgade 2, 2", "Bredgade", "2"), None);
    }

    #[test]
    fn test_danish_house_number_floor() {
        let s = danish_house_number_floor;
        assert_eq!(s("Kingosgade 17 st tv"), Some(("Kingosgade", "17")));
        assert_eq!(s("Amagerbrogade 55 st. th."), Some(("Amagerbrogade", "55")));
        assert_eq!(
            s("Frederikssundsvej 52 ST."),
            Some(("Frederikssundsvej", "52"))
        );
        assert_eq!(s("Haderslevvej 19A st."), Some(("Haderslevvej", "19A")));
        assert_eq!(
            s("Classensgade 11 A. St. Tv."),
            Some(("Classensgade", "11 A"))
        );
        assert_eq!(
            s("Øster Farimagsgade 32st"),
            Some(("Øster Farimagsgade", "32"))
        );
        assert_eq!(
            s("Reberbanen 7 st., Cimbria Parken"),
            Some(("Reberbanen", "7"))
        );
        assert_eq!(s("Hørsholm Midtpunkt 1.sal, 2970 Hørsholm"), None);
        assert_eq!(
            s("Sortedam Dosseringen 9 st, th."),
            Some(("Sortedam Dosseringen", "9"))
        );
        assert_eq!(s("Kongens Nytorv 21 st. 3"), None);
        assert_eq!(s("Storegade 3"), None);
        assert_eq!(s("Rødovre Centrum 198 1m, St"), None);
        assert_eq!(s("Bygade St"), None);
    }
}
