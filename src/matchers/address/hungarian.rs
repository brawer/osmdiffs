//! Hungarian street names as addresses write them, against OSM's. A
//! Hungarian street is a name followed by its type: `Kossuth Lajos
//! utca`, `Fő tér`, `Hungária körút`. Addresses write the same street
//! in several ways that the usual matching doesn't see as one:
//!
//! - `utca`, `út` and `útja` for one another (`Szent Imre utca` for
//!   OSM's `Szent Imre út`, `Mártírok út` for `Mártírok útja`), since
//!   all three are a street or road.
//! - Without the type: `Áchim András 4`, `Bajcsy Zsilinszky 11`.
//! - With a first name shortened or left out, since many streets are
//!   named after people, family name first: `Kossuth u.` and `Kossuth
//!   L. u.` for `Kossuth Lajos utca`, `Arany J. u.` for `Arany János
//!   utca`, `Bajcsy Zs. tér` for `Bajcsy-Zsilinszky tér`; or the other
//!   way round, `Kandó Kálmán u.` for OSM's `Kandó utca`.
//!
//! See "Hungary" in `docs/notes/2026-12-11-address-formats.md`.

use crate::matchers::street::match_key;

/// Hungarian street types, folded as [match_key] folds them: each
/// as written, the type it stands for, and its kind. A written type
/// matches OSM's if both are of one kind. `utca`, `út` and `útja` are
/// one kind, since addresses write them for one another.
const TYPES: &[(&str, &str, &str)] = &[
    ("utca", "utca", "ut"),
    ("u", "utca", "ut"),
    ("ucca", "utca", "ut"),
    ("uca", "utca", "ut"),
    ("utcza", "utca", "ut"),
    ("ut", "ut", "ut"),
    ("utja", "utja", "ut"),
    ("ter", "ter", "ter"),
    ("tere", "tere", "ter"),
    ("korut", "korut", "korut"),
    ("krt", "korut", "korut"),
    ("koz", "koz", "koz"),
    ("sor", "sor", "sor"),
    ("setany", "setany", "setany"),
    ("stny", "setany", "setany"),
    ("sugarut", "sugarut", "sugarut"),
    ("sgt", "sugarut", "sugarut"),
    ("fasor", "fasor", "fasor"),
    ("rakpart", "rakpart", "rakpart"),
    ("rkp", "rakpart", "rakpart"),
    ("dulo", "dulo", "dulo"),
    ("park", "park", "park"),
    ("liget", "liget", "liget"),
    ("lakotelep", "lakotelep", "lakotelep"),
    ("ltp", "lakotelep", "lakotelep"),
    ("lejto", "lejto", "lejto"),
    ("lepcso", "lepcso", "lepcso"),
    ("kert", "kert", "kert"),
    ("telep", "telep", "telep"),
    ("udvar", "udvar", "udvar"),
    ("part", "part", "part"),
    ("tanya", "tanya", "tanya"),
    ("kapu", "kapu", "kapu"),
];

/// A street type of [TYPES]: the type it stands for, and its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Type {
    name: &'static str,
    kind: &'static str,
}

/// A word of a Hungarian street name, folded, and whether the name
/// shortens it: written with a dot (`kir.`, `Zs.`) or a single letter.
#[derive(Debug)]
struct Word {
    word: String,
    short: bool,
}

/// The words of `name` without its type, and its type, if its last
/// word is one of [TYPES] and something is left before it.
fn street_words(name: &str) -> (Vec<Word>, Option<Type>) {
    let mut words = Vec::new();
    for token in name.split_whitespace() {
        let dot = token.trim_end_matches([',', ';']).ends_with('.');
        let folded = match_key(token);
        let parts: Vec<&str> = folded.split(' ').filter(|w| !w.is_empty()).collect();
        let n = parts.len();
        for (i, part) in parts.into_iter().enumerate() {
            let single = part.chars().count() == 1 && part.chars().all(char::is_alphabetic);
            words.push(Word {
                word: part.to_string(),
                short: single || (dot && i + 1 == n),
            });
        }
    }
    let kind = match words.last() {
        Some(last) if words.len() > 1 => TYPES
            .iter()
            .find(|(t, _, _)| *t == last.word)
            .map(|&(_, name, kind)| Type { name, kind }),
        _ => None,
    };
    if kind.is_some() {
        words.pop();
    }
    (words, kind)
}

/// Whether `short` may stand for `long`: the same word, or its start
/// written with a dot or as a single letter (`kir.` for `király`, `L.`
/// for `Lajos`).
fn same_word(short: &Word, long: &Word) -> bool {
    short.word == long.word
        || (short.short
            && long.word.chars().count() > short.word.chars().count()
            && long.word.starts_with(short.word.as_str()))
}

/// The most words that one name may have after those it shares with
/// the other, as first names are left out: `Bajcsy-Zsilinszky Endre`
/// for `Bajcsy Zsilinszky`.
pub(crate) const MAX_EXTRA_WORDS: usize = 2;

/// Whether `written`, a street as a Hungarian address writes it, may be
/// the OSM street `osm`, as a fallback when the usual street matching
/// found none; see the module documentation. The types must be of the
/// same kind, unless one name has none. The words of one name must
/// start the other, each the same or shortened, with at most `extra`
/// left over; at least one word that isn't shortened must be the same.
pub(crate) fn same_hungarian_street(written: &str, osm: &str, extra: usize) -> bool {
    let (w, w_kind) = street_words(written);
    let (o, o_kind) = street_words(osm);
    if let (Some(a), Some(b)) = (w_kind, o_kind)
        && a.kind != b.kind
    {
        return false;
    }
    if w.is_empty() || o.is_empty() {
        return false;
    }
    let (short, long) = if w.len() <= o.len() {
        (&w, &o)
    } else {
        (&o, &w)
    };
    if long.len() - short.len() > extra {
        return false;
    }
    let mut full_word = false;
    for (a, b) in short.iter().zip(long.iter()) {
        if a.word == b.word {
            full_word |= !a.short || !b.short;
        } else if !same_word(a, b) && !same_word(b, a) {
            return false;
        }
    }
    // A name left with numbers only, such as `Május 1.` against
    // `Május 1. utca`, has its words in full, so this holds.
    full_word
        && short
            .iter()
            .any(|x| x.word.chars().any(char::is_alphabetic))
}

/// Whether `written` and the OSM street `osm` have the same words and
/// the same type, where `u.` is `utca` and `krt.` is `körút`. The usual
/// matching takes `u.` for `út` as well, so that `Petőfi u.` may find
/// OSM's `Petőfi út` beside its `Petőfi utca`.
pub(crate) fn same_hungarian_type(written: &str, osm: &str) -> bool {
    let (w, w_type) = street_words(written);
    let (o, o_type) = street_words(osm);
    w_type.is_some()
        && w_type == o_type
        && w.len() == o.len()
        && w.iter().zip(&o).all(|(a, b)| a.word == b.word)
}

/// Whether `written` and the OSM street `osm` both have a type of
/// [TYPES], but not the same: `Petőfi u.` and `Petőfi út`.
pub(crate) fn other_hungarian_type(written: &str, osm: &str) -> bool {
    match (street_words(written).1, street_words(osm).1) {
        (Some(a), Some(b)) => a.name != b.name,
        _ => false,
    }
}

/// Whether `word` is a Hungarian postcode: four digits.
fn is_postcode(word: &str) -> bool {
    word.len() == 4 && word.bytes().all(|b| b.is_ascii_digit())
}

/// Budapest's districts in Roman numerals, as lines write them before
/// the street: `XIII. Váci út 201.`, `XVII, 17 Pesti út 237/P`.
const DISTRICTS: &[&str] = &[
    "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII", "XIII", "XIV", "XV",
    "XVI", "XVII", "XVIII", "XIX", "XX", "XXI", "XXII", "XXIII",
];

/// `line` without what Hungarian lines put before the street, if it
/// has any: a Budapest district in Roman numerals, with or without its
/// number (`XIII. Váci út 201.`, `XXI, 21 Széchenyi István utca 92/B`),
/// a part of town in brackets (`(Kispest) Attila utca 36-38.`), or
/// Magyar Posta's `kiállási hely` (*place where the van stands*), with
/// the notes after its street.
fn without_prefix(line: &str) -> Option<&str> {
    // `kiállási hely Árpád utca 4. (10:00)*, felvétel a címhelyen is**`:
    // the time the van stands there, and that letters are also picked
    // up at the address, follow the street.
    if let Some(rest) = line.strip_prefix("kiállási hely ") {
        let rest = rest.trim_start();
        return Some(rest.split_once(" (").map_or(rest, |(street, _)| street));
    }
    if line.starts_with('(')
        && let Some((_, rest)) = line.split_once(')')
        && !rest.trim().is_empty()
    {
        return Some(rest.trim_start());
    }
    let (first, rest) = line.split_once(' ')?;
    let district = first.strip_suffix(['.', ','])?;
    if !DISTRICTS.contains(&district) {
        return None;
    }
    let rest = rest.trim_start();
    // `XXI, 21 Széchenyi István utca`, `II, 02 Máriaremeti út 72.`
    if let Some((number, after)) = rest.split_once(' ')
        && let number = number.trim_end_matches(',')
        && (1..=2).contains(&number.len())
        && number.bytes().all(|b| b.is_ascii_digit())
    {
        return Some(after.trim_start());
    }
    Some(rest)
}

/// The ends of the Hungarian one-line address `line` that may hold the
/// street, once what comes before it is left out, from the longest:
/// without a district or other prefix ([without_prefix]); without its
/// first part, then its first two, cut at commas (`8000
/// Székesfehérvár, Farkasvermi köz 1.`, `Budapest, 1085, József krt.
/// 59-61`); and without a postcode at the start of the line or of one
/// of these, or a postcode and the word after it (`Budapest, 1204 Tátra
/// tér 16`, `6000 Kecskemét Trombita utca 2.`). Tried once the whole
/// line gave no street, since `II. Rákóczi Ferenc utca` is a street.
pub(crate) fn hungarian_tails(line: &str) -> Vec<&str> {
    fn push<'a>(tails: &mut Vec<&'a str>, line: &str, tail: &'a str) {
        let tail = tail.trim_start();
        if !tail.is_empty() && tail != line && !tails.iter().any(|t| std::ptr::eq(*t, tail)) {
            tails.push(tail);
        }
    }
    let mut tails: Vec<&str> = Vec::new();
    let starts = [without_prefix(line), Some(line)];
    let mut heads = Vec::new();
    for start in starts.into_iter().flatten() {
        heads.push(start);
        let mut rest = start;
        for _ in 0..2 {
            let Some((_, tail)) = rest.split_once(',') else {
                break;
            };
            rest = tail.trim_start();
            heads.push(rest);
        }
    }
    for head in heads {
        push(&mut tails, line, head);
        let Some((first, after)) = head.split_once(' ') else {
            continue;
        };
        if !is_postcode(first) {
            continue;
        }
        let after = after.trim_start();
        push(&mut tails, line, after);
        if let Some((_, town_after)) = after.split_once(' ')
            && town_after.trim_start().contains(' ')
        {
            push(&mut tails, line, town_after);
        }
    }
    tails
}

/// The streets that a Hungarian line may name without a house number,
/// as slices of `line`, in the order to try them: `Kossuth Lajos utca`
/// in `Kossuth Lajos utca`, `Tópark u.` in `2045 Törökbálint, Tópark
/// u.`, `Fő tér` in `Fő tér, Szentendre`. Each is the whole line, one
/// of its [hungarian_tails], or the first part of one of these, cut at
/// a comma; it ends with a Hungarian street type and has a name before
/// it, and neither it nor anything after it in the line has a digit,
/// which might be its house number.
pub(crate) fn hungarian_street_only(line: &str) -> Vec<&str> {
    let line = line.trim();
    let mut out: Vec<&str> = Vec::new();
    let base = line.as_ptr() as usize;
    let mut starts = vec![line];
    starts.extend(hungarian_tails(line));
    for start in starts {
        let first = start.split(',').next().unwrap_or(start);
        for candidate in [first, start] {
            let candidate = candidate.trim();
            let end = candidate.as_ptr() as usize - base + candidate.len();
            let digit = |s: &str| s.bytes().any(|b| b.is_ascii_digit());
            if candidate.is_empty()
                || candidate.contains(',')
                || digit(candidate)
                || digit(&line[end..])
                || street_words(candidate).1.is_none()
                || out.iter().any(|c| std::ptr::eq(*c, candidate))
            {
                continue;
            }
            out.push(candidate);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hungarian_street_only() {
        assert_eq!(
            hungarian_street_only("Kossuth Lajos utca"),
            vec!["Kossuth Lajos utca"]
        );
        assert_eq!(hungarian_street_only("Tópark u."), vec!["Tópark u."]);
        assert_eq!(
            hungarian_street_only("2045 Törökbálint, Tópark u."),
            vec!["Tópark u."]
        );
        assert_eq!(hungarian_street_only("Fő tér, Szentendre"), vec!["Fő tér"]);
        assert_eq!(hungarian_street_only("Budapest, Váci út"), vec!["Váci út"]);
        // A number that may be the house number.
        assert!(hungarian_street_only("Váci út, 12").is_empty());
        assert!(hungarian_street_only("Váci út 12/A épület").is_empty());
        assert!(hungarian_street_only("Május 1. utca").is_empty());
        // No street type, or nothing but one.
        assert!(hungarian_street_only("Duna Pláza").is_empty());
        assert!(hungarian_street_only("utca").is_empty());
    }

    #[test]
    fn test_same_hungarian_street() {
        // `utca`, `út` and `útja` for one another.
        assert!(same_hungarian_street(
            "Szent Imre utca",
            "Szent Imre út",
            MAX_EXTRA_WORDS
        ));
        assert!(same_hungarian_street(
            "Martirok ut.",
            "Mártírok útja",
            MAX_EXTRA_WORDS
        ));
        assert!(same_hungarian_street(
            "Dózsa György utca",
            "Dózsa György út",
            MAX_EXTRA_WORDS
        ));
        assert!(same_hungarian_street("FO UT", "Fő utca", MAX_EXTRA_WORDS));
        // But not a square for a street.
        assert!(!same_hungarian_street(
            "Kossuth tér",
            "Kossuth utca",
            MAX_EXTRA_WORDS
        ));
        assert!(!same_hungarian_street("Fő utca", "Fő tér", MAX_EXTRA_WORDS));
        // Only the same number of words, if asked.
        assert!(!same_hungarian_street(
            "Tartsay Vilmos",
            "Tartsay lakótelep",
            0
        ));
        assert!(same_hungarian_street(
            "Tartsay Vilmos",
            "Tartsay Vilmos utca",
            0
        ));
        // Without the type.
        assert!(same_hungarian_street(
            "Áchim András",
            "Áchim András utca",
            MAX_EXTRA_WORDS
        ));
        assert!(same_hungarian_street(
            "Bajcsy Zsilinszky",
            "Bajcsy-Zsilinszky utca",
            MAX_EXTRA_WORDS
        ));
        // First names shortened or left out.
        assert!(same_hungarian_street(
            "Kossuth u.",
            "Kossuth Lajos utca",
            MAX_EXTRA_WORDS
        ));
        assert!(same_hungarian_street(
            "Kossuth L. u.",
            "Kossuth Lajos utca",
            MAX_EXTRA_WORDS
        ));
        assert!(same_hungarian_street(
            "Arany J. u.",
            "Arany János utca",
            MAX_EXTRA_WORDS
        ));
        assert!(same_hungarian_street(
            "Mátyás kir. U.",
            "Mátyás király utca",
            MAX_EXTRA_WORDS
        ));
        assert!(same_hungarian_street(
            "Bajcsy Zs. tér",
            "Bajcsy-Zsilinszky tér",
            MAX_EXTRA_WORDS
        ));
        assert!(same_hungarian_street(
            "Kőrösi Cs. sétány",
            "Kőrösi Csoma sétány",
            MAX_EXTRA_WORDS
        ));
        assert!(same_hungarian_street(
            "Bajcsy- Zsilinszky utca",
            "Bajcsy-Zsilinszky Endre utca",
            MAX_EXTRA_WORDS
        ));
        assert!(same_hungarian_street(
            "Kandó Kálmán u.",
            "Kandó utca",
            MAX_EXTRA_WORDS
        ));
        assert!(same_hungarian_street(
            "Kossuth Lajos út",
            "Kossuth út",
            MAX_EXTRA_WORDS
        ));
        assert!(same_hungarian_street(
            "Katona tér",
            "Katona István tér",
            MAX_EXTRA_WORDS
        ));
        // Not a different name, nor one that starts another but in
        // a different word.
        assert!(!same_hungarian_street(
            "Petőfi utca",
            "Arany János utca",
            MAX_EXTRA_WORDS
        ));
        assert!(!same_hungarian_street(
            "Lajos utca",
            "Kossuth Lajos utca",
            MAX_EXTRA_WORDS
        ));
        assert!(!same_hungarian_street(
            "Szabadság utca",
            "Szabadságharcos utca",
            MAX_EXTRA_WORDS
        ));
        // Initials alone aren't enough.
        assert!(!same_hungarian_street(
            "K. u.",
            "Kossuth utca",
            MAX_EXTRA_WORDS
        ));
        // Nor a type alone.
        assert!(!same_hungarian_street(
            "utca",
            "Kossuth utca",
            MAX_EXTRA_WORDS
        ));
        // At most two words left over.
        assert!(!same_hungarian_street(
            "Nagy utca",
            "Nagy Imre Lajos Béla utca",
            MAX_EXTRA_WORDS
        ));
    }

    #[test]
    fn test_hungarian_tails() {
        assert_eq!(
            hungarian_tails("8000 Székesfehérvár, Farkasvermi köz 1."),
            vec!["Székesfehérvár, Farkasvermi köz 1.", "Farkasvermi köz 1."]
        );
        assert_eq!(
            hungarian_tails("Budapest, 1085, József krt. 59-61"),
            vec!["1085, József krt. 59-61", "József krt. 59-61"]
        );
        assert_eq!(
            hungarian_tails("Budapest, 1204 Tátra tér 16"),
            vec!["1204 Tátra tér 16", "Tátra tér 16", "tér 16"]
        );
        assert_eq!(
            hungarian_tails("6000 Kecskemét Trombita utca 2."),
            vec!["Kecskemét Trombita utca 2.", "Trombita utca 2."]
        );
        assert!(hungarian_tails("Fő utca 5.").is_empty());
        assert_eq!(hungarian_tails("XIII. Váci út 201."), vec!["Váci út 201."]);
        assert_eq!(
            hungarian_tails("XXI, 21 Széchenyi István utca 92/B"),
            vec![
                "Széchenyi István utca 92/B",
                "21 Széchenyi István utca 92/B"
            ]
        );
        assert_eq!(
            hungarian_tails("(Kispest) Attila utca 36-38."),
            vec!["Attila utca 36-38."]
        );
        assert_eq!(
            hungarian_tails("kiállási hely Árpád utca 4. (10:00)*, felvétel a címhelyen is**"),
            vec!["Árpád utca 4.", "felvétel a címhelyen is**"]
        );
        // A street named after a king, and a district.
        assert_eq!(
            hungarian_tails("II. Rákóczi Ferenc u. 5."),
            vec!["Rákóczi Ferenc u. 5."]
        );
    }

    #[test]
    fn test_same_hungarian_type() {
        assert!(same_hungarian_type("Petőfi u.", "Petőfi utca"));
        assert!(same_hungarian_type("DÓZSA GYÖRGY U.", "Dózsa György utca"));
        assert!(!same_hungarian_type("Petőfi u.", "Petőfi út"));
        assert!(same_hungarian_type("Hungária krt.", "Hungária körút"));
        assert!(!same_hungarian_type("Petőfi", "Petőfi utca"));
        assert!(!same_hungarian_type("Kossuth u.", "Kossuth Lajos utca"));
    }

    #[test]
    fn test_other_hungarian_type() {
        assert!(other_hungarian_type("Petőfi u.", "Petőfi út"));
        assert!(!other_hungarian_type("Petőfi u.", "Petőfi utca"));
        assert!(!other_hungarian_type("Petőfi", "Petőfi út"));
    }
}
