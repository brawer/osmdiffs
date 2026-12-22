//! Greek street names as AllThePlaces writes them, against OSM's:
//! with or without `Λεωφόρος` (`Λεωφ. Κηφισίας`, `Λ. Κηφισίας` for
//! `Κηφισίας`, and the other way round), in another case (`Εγνατίας`
//! for `Εγνατία`, `Αγνώστου Στρατιώτη` for `Αγνώστου Στρατιώτου`),
//! with a first name as an initial or left out (`Μ. Καραολή` and
//! `Καραολή` for `Μιχαήλ Καραολή`), in another order (`Ιακώβου Ράλλη`
//! for `Ράλλη Ιάκωβου`), and in Latin letters (`OMIROU`,
//! `Panepistimiou` for `Ομήρου`, `Πανεπιστημίου`). Since the rules
//! are loose, callers take a match only when just one street nearby
//! fits. See "Greece" in `docs/notes/2026-12-11-address-formats.md`.

use crate::matchers::street::words;
use std::sync::LazyLock;

/// A word of a [GreekKey].
#[derive(Clone, Debug, PartialEq, Eq)]
struct GreekWord {
    /// The word in Latin letters, spelled as [latin] does.
    latin: String,
    /// `latin` without a final `s`, as [stem] makes it.
    stem: String,
    /// True for an abbreviation or initial (`Μ.`, `Ελ.`, `Βασ.`), which
    /// stands for any word that it starts.
    short: bool,
    /// For an abbreviation with a slash, such as `Κων/λεως` or
    /// `Θεσ/νίκης`, the end of the word that it stands for, in the
    /// spelling of [latin]: `leos` for `Κωνσταντινουπόλεως`.
    end: Option<String>,
}

/// A Greek street name, for comparing with [same_greek_street] and
/// [greek_street_within].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GreekKey {
    words: Vec<GreekWord>,
}

/// Street types that addresses and OSM give or leave out, in the
/// spelling of [latin]: `Λεωφόρος` (avenue), `Οδός` (street), and
/// their Latin spellings and English translations.
static TYPES: LazyLock<Vec<String>> = LazyLock::new(|| {
    [
        "λεωφορος",
        "λεωφ",
        "οδος",
        "οδου",
        "leoforos",
        "leof",
        "odos",
        "odou",
        "avenue",
        "ave",
        "str",
        "street",
        "st",
        "road",
    ]
    .iter()
    .map(|w| latin(w))
    .collect()
});

/// Words that an OSM name may have beyond those of an address only
/// if the address has them too, in the spelling of [latin]: `Πάροδος`
/// (side street) and `Παράδρομος Λεωφόρου` (service road of an
/// avenue), since `Πάροδος Ούλαφ Πάλμε` is not `Ούλαφ Πάλμε`.
static OTHER_STREET: LazyLock<Vec<String>> = LazyLock::new(|| {
    ["παροδος", "παραδρομος", "λεωφορου"]
        .iter()
        .map(|w| latin(w))
        .collect()
});

/// `name` as a [GreekKey], or None if it has no word but a street type.
pub(crate) fn greek_key(name: &str) -> Option<GreekKey> {
    let mut all = Vec::new();
    let mut rest = name;
    while let Some(start) = rest.find(char::is_alphanumeric) {
        rest = &rest[start..];
        let end = rest
            .find(|c: char| !c.is_alphanumeric())
            .unwrap_or(rest.len());
        let (word, mut after) = rest.split_at(end);
        rest = after;
        let word = greek_lookalikes(word);
        let Some(folded) = words(&word).next() else {
            continue;
        };
        // `Κων/λεως`: the start and the end of a long word.
        let mut ending = None;
        if let Some(tail) = after.strip_prefix('/')
            && tail.starts_with(|c: char| c.is_alphabetic())
            && !folded.chars().any(|c| c.is_ascii_digit())
        {
            let n = tail
                .find(|c: char| !c.is_alphanumeric())
                .unwrap_or(tail.len());
            ending = words(&tail[..n]).next().map(|e| latin(&e));
            after = &tail[n..];
            rest = after;
        }
        if folded.chars().any(|c| c.is_ascii_digit()) {
            // `25ης Μαρτίου`, `28ης Οκτωβρίου`: the number alone.
            let digits: String = folded.chars().filter(char::is_ascii_digit).collect();
            all.push(GreekWord {
                latin: digits.clone(),
                stem: digits,
                short: false,
                end: None,
            });
            continue;
        }
        let latin = latin(&folded);
        let short = ending.is_some() || after.starts_with('.') || latin.chars().count() <= 2;
        all.push(GreekWord {
            stem: stem(&latin),
            latin,
            short,
            end: ending,
        });
    }
    // `Λ. Κηφισίας`; but a street may be named after a letter alone.
    let named: Vec<GreekWord> = all
        .into_iter()
        .filter(|w| !TYPES.contains(&w.latin) && !(w.short && w.latin == "l"))
        .collect();
    if named.is_empty() {
        return None;
    }
    Some(GreekKey { words: named })
}

/// `word` with the Latin capitals that look like Greek ones written as
/// Greek, if it has Greek letters too: `EIPHNHΣ` gives `ΕΙΡΗΝΗΣ`, so
/// that its `P` is a rho and its `H` an eta.
fn greek_lookalikes(word: &str) -> std::borrow::Cow<'_, str> {
    let is_greek = |c: char| c.is_alphabetic() && ('\u{0370}'..='\u{03ff}').contains(&c);
    if !word.chars().any(is_greek) || word.is_ascii() {
        return word.into();
    }
    word.chars()
        .map(|c| match c {
            'A' => 'Α',
            'B' => 'Β',
            'E' => 'Ε',
            'H' => 'Η',
            'I' => 'Ι',
            'K' => 'Κ',
            'M' => 'Μ',
            'N' => 'Ν',
            'O' => 'Ο',
            'P' => 'Ρ',
            'T' => 'Τ',
            'X' => 'Χ',
            'Y' => 'Υ',
            'Z' => 'Ζ',
            'o' => 'ο',
            c => c,
        })
        .collect::<String>()
        .into()
}

/// Whether `a` and `b` name the same street, with as many words: each
/// word of one is a word of the other, in another case or in Latin
/// letters, or an abbreviation of it, in any order, and at least one
/// word of four letters or more is written out in both. `Λ. Κηφισίας`
/// and `Κηφισίας`, `Μ. Καραολή` and `Μιχαήλ Καραολή`, `Εγνατίας` and
/// `Εγνατία`, `Ιακώβου Ράλλη` and `Ράλλη Ιάκωβου`, `OMIROU` and
/// `Ομήρου`.
pub(crate) fn same_greek_street(a: &GreekKey, b: &GreekKey) -> bool {
    a.words.len() == b.words.len() && fits(&a.words, &b.words).is_some()
}

/// Whether `osm`, a street's name in OSM, may be the street that an
/// address names as `atp` with fewer words, or with more: with a first
/// name left out (`Τσιμισκή` for `Ιωάννη Τσιμισκή`, `Συγγρού` for
/// `Ανδρέα Συγγρού`), or with an abbreviation that OSM leaves out
/// (`Πλ. Κοραή` for `Κοραή`). Not with more words in the address than
/// abbreviations (`Μαρασλή και Νεμέας` is two streets), nor with a
/// number or an [OTHER_STREET] word in OSM's name alone.
pub(crate) fn greek_street_within(atp: &GreekKey, osm: &GreekKey) -> bool {
    if let Some(used) = fits(&atp.words, &osm.words) {
        return osm.words.iter().zip(&used).all(|(w, used)| {
            *used
                || !(OTHER_STREET.contains(&w.latin) || w.latin.chars().any(|c| c.is_ascii_digit()))
        });
    }
    if let Some(used) = fits(&osm.words, &atp.words) {
        return atp
            .words
            .iter()
            .zip(&used)
            .all(|(w, used)| *used || w.short);
    }
    false
}

/// Whether each word of `few` matches a word of its own in `many`,
/// with at least one written-out word of four letters or more the
/// same in both, or an abbreviation with a slash; if so, which words of `many` they matched.
fn fits(few: &[GreekWord], many: &[GreekWord]) -> Option<Vec<bool>> {
    if few.len() > many.len() {
        return None;
    }
    let mut used = vec![false; many.len()];
    let mut full = false;
    for w in few {
        // A written-out word first, so that an initial doesn't take
        // the word that another word needs.
        let exact = (0..many.len())
            .find(|&i| !used[i] && !w.short && !many[i].short && same_stem(&w.stem, &many[i].stem));
        let i = match exact {
            Some(i) => {
                full |= w.stem.chars().count() >= 4;
                i
            }
            None => {
                let i = (0..many.len()).find(|&i| !used[i] && abbreviates(w, &many[i]))?;
                // `Κων/λεως` gives the start and the end of the word.
                full |= w.end.is_some() || many[i].end.is_some();
                i
            }
        };
        used[i] = true;
    }
    full.then_some(used)
}

/// Whether `a` or `b` is short for the other, or both are the same
/// abbreviation.
fn abbreviates(a: &GreekWord, b: &GreekWord) -> bool {
    let short_for = |short: &GreekWord, full: &GreekWord| {
        full.latin.starts_with(&short.latin)
            && short.end.as_ref().is_none_or(|e| {
                full.latin.ends_with(e.as_str()) && full.latin.len() >= short.latin.len() + e.len()
            })
    };
    match (a.short, b.short) {
        (true, true) => a.latin == b.latin && a.end == b.end,
        (true, false) => short_for(a, b),
        (false, true) => short_for(b, a),
        (false, false) => false,
    }
}

/// `word`, folded by [words], in Latin letters, in one spelling for the
/// several that Greek names have in Latin: `Βουλιαγμένης`,
/// `Vouliagmenis` and `Vuliagmenis` all give `vuliagmenis`. Letters
/// that sound alike are taken together (`ει`, `οι`, `η`, `υ` and `ι`
/// as `i`; `μπ` and `b` as `v`; `ντ` and `δ` as `d`), so this is for
/// comparing, not for writing.
fn latin(word: &str) -> String {
    let chars: Vec<char> = word.chars().collect();
    let mut out = String::with_capacity(word.len());
    let mut i = 0;
    while i < chars.len() {
        let pair = chars.get(i + 1).map(|n| (chars[i], *n));
        let digraph = match pair {
            Some(('ο', 'υ')) => Some("u"),
            Some(('α', 'ι')) => Some("e"),
            Some(('ε' | 'ο' | 'υ', 'ι')) => Some("i"),
            Some(('α', 'υ')) => Some("av"),
            Some(('ε', 'υ')) => Some("ev"),
            Some(('μ', 'π')) => Some("b"),
            Some(('ν', 'τ')) => Some("d"),
            Some(('γ', 'κ' | 'γ')) => Some("g"),
            _ => None,
        };
        if let Some(d) = digraph {
            out.push_str(d);
            i += 2;
            continue;
        }
        match chars[i] {
            'α' => out.push('a'),
            'β' => out.push('v'),
            'γ' => out.push('g'),
            'δ' => out.push('d'),
            'ε' => out.push('e'),
            'ζ' => out.push('z'),
            'η' | 'ι' | 'υ' => out.push('i'),
            'θ' => out.push_str("th"),
            'κ' => out.push('k'),
            'λ' => out.push('l'),
            'μ' => out.push('m'),
            'ν' => out.push('n'),
            'ξ' => out.push_str("ks"),
            'ο' | 'ω' => out.push('o'),
            'π' => out.push('p'),
            'ρ' => out.push('r'),
            'σ' | 'ς' => out.push('s'),
            'τ' => out.push('t'),
            'φ' => out.push('f'),
            'χ' => out.push_str("ch"),
            'ψ' => out.push_str("ps"),
            c => out.push(c),
        }
        i += 1;
    }
    // Latin spellings, of the Greek above or as written: `mp` and `b`
    // for `μπ`, `ch`, `kh` and `h` for `χ`, `ou` for `ου`.
    const SPELLINGS: &[(&str, &str)] = &[
        ("mp", "b"),
        ("nt", "d"),
        ("gk", "g"),
        ("gg", "g"),
        ("ks", "x"),
        ("ph", "f"),
        ("kh", "h"),
        ("ch", "h"),
        ("dh", "d"),
        ("ou", "u"),
        ("oy", "u"),
        ("ei", "i"),
        ("oi", "i"),
        ("ai", "e"),
        ("af", "av"),
        ("ef", "ev"),
        ("y", "i"),
        ("w", "o"),
        ("b", "v"),
    ];
    for (from, to) in SPELLINGS {
        if out.contains(from) {
            out = out.replace(from, to);
        }
    }
    // `Φιλύρων` and `Φιλλύρων`.
    let mut deduped = String::with_capacity(out.len());
    for c in out.chars() {
        if !deduped.ends_with(c) {
            deduped.push(c);
        }
    }
    deduped
}

/// `latin` without a final `s`, which some case endings have and
/// others not: `egnatias` and `egnatia` (`Εγνατίας`, `Εγνατία`) both
/// give `egnatia`. Short words stay as they are.
fn stem(latin: &str) -> String {
    match latin.strip_suffix('s') {
        Some(s) if s.chars().count() >= 3 => s.to_string(),
        _ => latin.to_string(),
    }
}

/// Whether two [stem]s are one word in another case: the same, or the
/// same but for a final `i` for `u` (`Στρατιώτη` and `Στρατιώτου`,
/// `Ορφανίδης` and `Ορφανίδου`) or for `a` (`Λαρίσης` and `Λαρίσας`).
/// But `elevtheriu` and `elevtheria` (`Ελευθερίου`, `Ελευθερίας`)
/// stay apart.
fn same_stem(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let (mut x, mut y) = (a.chars(), b.chars());
    let (Some(p), Some(q)) = (x.next_back(), y.next_back()) else {
        return false;
    };
    x.as_str().chars().count() >= 3
        && x.as_str() == y.as_str()
        && matches!((p, q), ('i', 'u' | 'a') | ('u' | 'a', 'i'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(a: &str, b: &str) -> bool {
        match (greek_key(a), greek_key(b)) {
            (Some(a), Some(b)) => same_greek_street(&a, &b),
            _ => false,
        }
    }

    fn within(atp: &str, osm: &str) -> bool {
        match (greek_key(atp), greek_key(osm)) {
            (Some(a), Some(b)) => greek_street_within(&a, &b),
            _ => false,
        }
    }

    #[test]
    fn types() {
        assert!(same("Λεωφ. Κηφισίας", "Κηφισίας"));
        assert!(same("Λ.Βουλιαγμένης", "Βουλιαγμένης"));
        assert!(same("ΛΕΩΦΟΡΟΣ ΠΕΝΤΕΛΗΣ", "Λεωφόρος Πεντέλης"));
        assert!(same("Κηφισίας", "Λεωφόρος Κηφισίας"));
        assert!(same("Εγνατία Οδός", "Εγνατία"));
        assert!(greek_key("Λεωφόρος").is_none());
    }

    #[test]
    fn cases() {
        assert!(same("Εγνατίας", "Εγνατία"));
        assert!(same("Ακτής Μιαούλη", "Ακτή Μιαούλη"));
        assert!(same("ΑΓΝΩΣΤΟΥ ΣΤΡΑΤΙΩΤΗ", "Αγνώστου Στρατιώτου"));
        assert!(same("Π. Κουντουριώτου", "Κουντουριώτη Παύλου"));
        assert!(same("Ξενόπουλου", "Ξενοπούλου"));
        assert!(same("ΦΙΛΥΡΩΝ", "Φιλλύρων"));
        assert!(!same("Ερμού", "Ερμιόνης"));
        assert!(!same("Ελευθερίου", "Ελευθερίας"));
        assert!(same("ΛΑΡΙΣΑΣ", "Λαρίσης"));
        assert!(same("Ορφανίδου", "Ορφανίδης"));
        assert!(!same("Αγίας Τριάδος", "Αγίου Τριάδος"));
        assert!(!within("Ελευθερίου Βενιζέλου", "Ελευθερίας"));
    }

    #[test]
    fn first_names() {
        assert!(same("Μ. Καραολή", "Μιχαήλ Καραολή"));
        assert!(!same("Τσιμισκή", "Ιωάννη Τσιμισκή"));
        assert!(within("Τσιμισκή", "Ιωάννη Τσιμισκή"));
        assert!(within("ΣΥΓΓΡΟΥ", "Λεωφόρος Ανδρέα Συγγρού"));
        assert!(within("Πλ. Κοραή", "Κοραή"));
        assert!(!within("ΜΑΡΑΣΛΗ ΚΑΙ ΝΕΜΕΑΣ", "Μαρασλή"));
        assert!(!within("Ακτής Μιαούλη", "Μιαούλη"));
        assert!(!within("ΟΥΛΑΦ ΠΑΛΜΕ", "Πάροδος Ούλαφ Πάλμε"));
        assert!(!within("Βουλιαγμένης", "Παράδρομος Λεωφόρου Βουλιαγμένης"));
        assert!(!within("Μεραρχίας", "10ης Μεραρχίας"));
        assert!(same("Ελ. Βενιζέλου", "Ελευθερίου Βενιζέλου"));
        assert!(same("Ιακώβου Ράλλη", "Ράλλη Ιάκωβου"));
        assert!(same("Βας. Σμπωκου", "Σμπώκου Βασ."));
        assert!(same("Πάγκα Ιωάννη", "Πάγκα Ι."));
        assert!(same("ΚΩΝ/ΠΟΛΕΩΣ", "Κωνσταντινουπόλεως"));
        assert!(same("Λεωφ. Κων/λεως", "Κωνσταντινουπόλεως"));
        assert!(same("Θεσ/νίκης", "Θεσσαλονίκης"));
        assert!(!same("Κων/λεως", "Κωνσταντίνου"));
        assert!(within("Πάγκα Ιωάννη", "Πάγκα Ι."));
        assert!(same("25ης ΜΑΡΤΙΟΥ", "25ης Μαρτίου"));
        // An initial alone isn't enough.
        assert!(!same("Μ.", "Μιχαήλ Καραολή"));
        assert!(!same("Γ. Παπανδρέου", "Ανδρέα Παπανδρέου"));
        assert!(!same("Ιωάννου Μεταξά", "Ιωάννου Φωκά"));
    }

    #[test]
    fn latin_letters() {
        assert!(same("OMIROU", "Ομήρου"));
        assert!(same("Panepistimiou", "Πανεπιστημίου"));
        assert!(same("LEOFOROS VOULIAGMENIS", "Λεωφόρος Βουλιαγμένης"));
        assert!(same("Egnatia", "Εγνατία"));
        assert!(same("ETHN. ANTISTASEOS", "Εθνικής Αντιστάσεως"));
        assert!(same("Vizantiou", "Βυζαντίου"));
        assert!(same("Eleftheriou Venizelou", "Ελευθερίου Βενιζέλου"));
        assert!(same("ELEFTHERIOU VENIZELOY", "Ελευθερίου Βενιζέλου"));
        assert!(same("Omirou Street", "Ομήρου"));
        assert!(same("Odos Ermou", "Ερμού"));
        assert!(same("Mpotsari", "Μπότσαρη"));
        assert!(same("Kifisias Ave", "Λεωφόρος Κηφισίας"));
        // Latin letters among Greek ones, as in `Mαντείων`.
        assert!(same("Mαντείων", "Μαντείων"));
        assert!(same("ΛEΩΦΟPOΣ EIPHNHΣ", "Ειρήνης"));
        assert!(!same("Omirou", "Ομονοίας"));
    }
}
