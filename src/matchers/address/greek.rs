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
    let key = greek_key_with(name, &TYPES)?;
    // `Λ. Κηφισίας`; but a street may be named after a letter alone.
    let named: Vec<GreekWord> = key
        .words
        .into_iter()
        .filter(|w| !(w.short && w.latin == "l"))
        .collect();
    if named.is_empty() {
        return None;
    }
    Some(GreekKey { words: named })
}

/// The words of `name` as a [GreekKey], without those in `types`.
fn greek_key_with(name: &str, types: &[String]) -> Option<GreekKey> {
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
    let named: Vec<GreekWord> = all
        .into_iter()
        .filter(|w| !types.contains(&w.latin))
        .collect();
    if named.is_empty() {
        return None;
    }
    Some(GreekKey { words: named })
}

/// Words that say what kind of road a road between towns is, in the
/// spelling of [latin]: `Εθνική Οδός` (national road), `Επαρχιακή
/// Οδός` (provincial road), `Λεωφόρος` (avenue), and their Latin
/// spellings and English translations. [greek_road_key] leaves them
/// out, as it does abbreviations such as `Ε.Ο.`, `Επ. Οδ.` and `N.R.`.
static ROAD_TYPES: LazyLock<Vec<String>> = LazyLock::new(|| {
    [
        "εθνικη",
        "εθνικης",
        "επαρχιακη",
        "επαρχιακης",
        "περιφερειακη",
        "περιφερειακης",
        "οδος",
        "οδου",
        "δρομος",
        "δρομου",
        "λεωφορος",
        "λεωφορου",
        "αυτοκινητοδρομος",
        "ethniki",
        "ethnikis",
        "eparchiaki",
        "eparhiaki",
        "periferiaki",
        "odos",
        "odou",
        "leoforos",
        "national",
        "provincial",
        "road",
        "highway",
        "avenue",
        "ave",
        "str",
        "street",
        "of",
        "the",
        // Abbreviations: `Εθν. Οδ.`, `Επ. Οδού`, `Επαρχ.`, `Λεωφ.`,
        // `Nat.Road`, `Eth.Odoy`, `Ep.Od.`, and acronyms in one word:
        // `ΕΟ`, `ΝΕΟ` (new national road), `NR`.
        "εο",
        "νεο",
        "eo",
        "neo",
        "nr",
        "εθν",
        "επ",
        "επαρχ",
        "οδ",
        "λεωφ",
        "nat",
        "eth",
        "ethn",
        "ep",
        "od",
        "leof",
    ]
    .iter()
    .map(|w| latin(w))
    .collect()
});

/// A road between towns, as Greek addresses on a road and kilometre
/// name it: `Ε.Ο. Καρδίτσας - Αθηνών`, `Π.Ε.Ο. Κορίνθου - Πατρών`,
/// `ΓΙΑΝΝΙΤΣΩΝ-ΘΕΣΣΑΛΟΝΙΚΗ`, `Nat.Road Karditsas-Athinon`. For
/// comparing with [same_greek_road] and [greek_road_within].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GreekRoadKey {
    /// The names of the towns, or of the road, as a [GreekKey] whose
    /// words have their case endings cut off (see [town_stem]), so
    /// that `Αθηνών` is `Αθήνα` and `Ιωαννίνων` is `Ιωάννινα`.
    towns: GreekKey,
    /// True for an old national road: `Π.Ε.Ο.`, `Παλαιά Εθνική Οδός`,
    /// `Old National Road`. It often runs next to the new one, which
    /// has the same towns.
    old: bool,
}

/// `road` as a [GreekRoadKey]: without its type (`Εθνικής Οδού`,
/// `Λεωφ.`, see [ROAD_TYPES]) and acronyms (`Ε.Ο.`, `N.R.`), but with
/// abbreviations of towns (`ΑΓ.ΝΙΚΟΛ.`, `Θεσ/νίκης`). None if no town
/// is left.
pub(crate) fn greek_road_key(road: &str) -> Option<GreekRoadKey> {
    // `Α/Δ` (αυτοκινητόδρομος, motorway) isn't an abbreviation of a town.
    let road = road.replace("Α/Δ", " ").replace("α/δ", " ");
    let key = greek_key_with(&road, &[])?;
    let mut old = false;
    let mut words = Vec::new();
    // Runs of single letters make an acronym: `Π.Ε.Ο.`, `N.R.`, or
    // `π ε ο` as OSM's names are folded.
    let mut acronym = String::new();
    let flush = |acronym: &mut String, old: &mut bool| {
        *old |= acronym.starts_with("peo");
        acronym.clear();
    };
    for w in key.words {
        if w.latin.chars().count() == 1 && w.end.is_none() {
            acronym.push_str(&w.latin);
            continue;
        }
        flush(&mut acronym, &mut old);
        // `ΠΕΟ` as one word, `Παλαιά`, `Old`.
        if matches!(w.latin.as_str(), "peo" | "palea" | "paleas" | "old") {
            old = true;
            continue;
        }
        if ROAD_TYPES.contains(&w.latin) || w.latin.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        words.push(GreekWord {
            stem: town_stem(&w.latin),
            ..w
        });
    }
    flush(&mut acronym, &mut old);
    if words.is_empty() {
        return None;
    }
    Some(GreekRoadKey {
        towns: GreekKey { words },
        old,
    })
}

/// `latin` without a case ending, for town names on roads, where the
/// genitive is the rule (`Αθηνών`, `Λαρίσης`) but OSM may have the
/// nominative (`Αθήνα`, `Λάρισα`): `athinon` and `athina` both give
/// `athin`. At least four letters stay.
fn town_stem(latin: &str) -> String {
    const ENDINGS: &[&str] = &[
        "on", "as", "is", "us", "os", "es", "a", "i", "o", "e", "u", "s",
    ];
    ENDINGS
        .iter()
        .find_map(|e| latin.strip_suffix(e).filter(|s| s.chars().count() >= 4))
        .unwrap_or(latin)
        .to_string()
}

/// Whether `a` and `b` are the same road between towns: the same
/// towns, in any order, and both old national roads or neither.
pub(crate) fn same_greek_road(a: &GreekRoadKey, b: &GreekRoadKey) -> bool {
    a.old == b.old && same_greek_street(&a.towns, &b.towns)
}

/// Whether `osm`, a road's name in OSM, may be the road that an
/// address names as `atp`: each town of `atp` is in `osm`, which may
/// have more, so that `Αθηνών - Θεσσαλονίκης` is on `Αθήνα -
/// Θεσσαλονίκη - Εύζωνοι` and `Λεωφ. Σουνίου` on `Αθηνών - Σουνίου`.
/// An old national road may be the new one, or the other way round,
/// since OSM doesn't always say which is which.
pub(crate) fn greek_road_within(atp: &GreekRoadKey, osm: &GreekRoadKey) -> bool {
    fits(&atp.towns.words, &osm.towns.words).is_some_and(|used| {
        osm.towns.words.iter().zip(&used).all(|(w, used)| {
            *used
                || !(OTHER_STREET.contains(&w.latin) || w.latin.chars().any(|c| c.is_ascii_digit()))
        })
    })
}

/// The street and the house number of a Greek line that the general
/// rules leave unsplit, both as written:
///
/// - A town after the house number, without a comma, and maybe a
///   postcode after it: `ΛΕΡΟΥ 9 ΠΕΡΙΣΤΕΡΙ`, `Μητροπόλεως 12
///   Θεσσαλονίκη 546 24` give `ΛΕΡΟΥ` and `9`, `Μητροπόλεως` and `12`.
/// - A corner after the house number, with `&` or `και`: `Αγίου
///   Γεωργίου 9 και Σπάρτης` gives the whole line and `9`, for the
///   rules of corners to split.
/// - A house number glued to the street: `ΚΩΝ/ΝΟΥ ΚΑΡΑΜΑΝΛΗ146` gives
///   `ΚΩΝ/ΝΟΥ ΚΑΡΑΜΑΝΛΗ` and `146`.
///
/// `None` for other lines. The street needs three letters or more,
/// and so does the town.
pub(crate) fn split_greek_line(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    let letters = |s: &str| s.chars().filter(|c| c.is_alphabetic()).count();
    let is_greek =
        |c: char| ('\u{0370}'..='\u{03ff}').contains(&c) || ('\u{1f00}'..='\u{1fff}').contains(&c);
    // `ΚΑΡΑΜΑΝΛΗ146`
    let last = line.rsplit(char::is_whitespace).next()?;
    if let Some(at) = last.find(|c: char| c.is_ascii_digit())
        && at > 0
        && last[..at].ends_with(is_greek)
        && last[at..].bytes().all(|b| b.is_ascii_digit())
    {
        let street = line[..line.len() - last.len() + at].trim_end();
        if letters(street) >= 3 {
            return Some((street, &last[at..]));
        }
    }
    // The first number on its own, with a letter or not: `9`, `62Α`.
    let words: Vec<(usize, &str)> = line
        .split_whitespace()
        .map(|w| (w.as_ptr() as usize - line.as_ptr() as usize, w))
        .collect();
    let (i, &(at, number)) = words.iter().enumerate().find(|(_, (_, w))| {
        let digits = w.bytes().take_while(u8::is_ascii_digit).count();
        digits > 0
            && w[digits..].chars().count() <= 1
            && w[digits..].chars().all(char::is_alphabetic)
    })?;
    let street = line[..at].trim_end();
    if letters(street) < 3 || street.ends_with([',', '-', '–', '&']) {
        return None;
    }
    let rest = line[at + number.len()..].trim();
    if let Some(cross) = rest.strip_prefix('&').or_else(|| {
        ["και ", "ΚΑΙ ", "Και "]
            .iter()
            .find_map(|j| rest.strip_prefix(j))
    }) {
        return (letters(cross) >= 3).then_some((line, number));
    }
    // The town, maybe with a postcode after it: `546 24`, `54624`.
    let mut town: Vec<&str> = words[i + 1..].iter().map(|(_, w)| *w).collect();
    match town.as_slice() {
        [.., a, b]
            if a.len() == 3
                && b.len() == 2
                && (a.to_string() + b).bytes().all(|c| c.is_ascii_digit()) =>
        {
            town.truncate(town.len() - 2)
        }
        [.., a] if a.len() == 5 && a.bytes().all(|c| c.is_ascii_digit()) => {
            town.truncate(town.len() - 1)
        }
        _ => {}
    }
    // Not `EGNATIA MOTORWAY I/C 5A TZOUMERKA-KATSIKA`, an interchange.
    let town_ok = !town.is_empty()
        && town.iter().all(|w| {
            *w == "-"
                || !w.contains(|c: char| {
                    c.is_ascii_digit() || matches!(c, ',' | '(' | ')' | '&' | '/' | '-')
                })
        })
        && letters(&town.concat()) >= 3;
    town_ok.then_some((street, number))
}

/// Parts of a Greek street that the lookup tries if the whole isn't
/// a street: the street after a town and a dash (`ΛΕΩΝΙΔΟΥ` for `ΛΑΜΙΑ
/// - ΛΕΩΝΙΔΟΥ`), the street without a note in brackets, and the note,
/// which often is the street's other name (`28ης Οκτωβρίου` and
/// `Πατησίων` for `28ης Οκτωβρίου (Πατησίων)`).
pub(crate) fn greek_street_parts(street: &str) -> Vec<&str> {
    let mut out = Vec::new();
    // Not `Λ. ΑΘΗΝΩΝ - ΚΟΡΙΝΘΟΥ` or `Ε.Ο. Τρικάλων - Ιωαννίνων`, a road
    // between two towns.
    let is_road = |town: &str| {
        town.contains('.')
            || words(town).any(|w| {
                let w = latin(&w);
                ROAD_TYPES.contains(&w) || TYPES.contains(&w) || w == "peo"
            })
    };
    for dash in [" - ", " – "] {
        if let Some((town, rest)) = street.split_once(dash)
            && !rest.contains(dash)
            && !town.contains(|c: char| c.is_ascii_digit())
            && !is_road(town)
        {
            out.push(rest.trim());
        }
    }
    if let Some(open) = street.find('(')
        && let Some(close) = street[open..].find(')').map(|i| open + i)
    {
        let outside = street[..open].trim();
        if street[close + 1..].trim().is_empty() && !outside.is_empty() {
            out.push(outside);
        }
        let inside = street[open + 1..close].trim();
        if inside.chars().filter(|c| c.is_alphabetic()).count() >= 3 {
            out.push(inside);
        }
    }
    out.retain(|p| p.chars().filter(|c| c.is_alphabetic()).count() >= 3);
    out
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

    fn road(atp: &str, osm: &str) -> bool {
        match (greek_road_key(atp), greek_road_key(osm)) {
            (Some(a), Some(b)) => same_greek_road(&a, &b),
            _ => false,
        }
    }

    fn road_within(atp: &str, osm: &str) -> bool {
        match (greek_road_key(atp), greek_road_key(osm)) {
            (Some(a), Some(b)) => greek_road_within(&a, &b),
            _ => false,
        }
    }

    #[test]
    fn roads() {
        assert!(road(
            "ΕΟ Καρδίτσας - Αθηνών",
            "Εθνική Οδός Καρδίτσας - Αθήνας"
        ));
        assert!(road("Ε.Ο. ΣΠΑΡΤΗΣ - ΓΥΘΕΙΟΥ", "Σπάρτης - Γυθείου"));
        assert!(road("ΓΙΑΝΝΙΤΣΩΝ-ΘΕΣΣΑΛΟΝΙΚΗ", "Γιαννιτσά - Θεσσαλονίκη"));
        assert!(road("ΛΑΜΙΑΣ-ΑΘΗΝΩΝ", "Αθηνών - Λαμίας"));
        assert!(road("ΕΘΝ.ΟΔ. ΗΡΑΚΛΕΙΟΥ - ΜΟΙΡΩΝ", "Ηρακλείου - Μοιρών"));
        assert!(road("Εθνικής Οδού Άργους-Ναυπλίου", "Άργους - Ναυπλίου"));
        assert!(road(
            "E.O. Alexandrupolis-Komotinis",
            "Αλεξανδρούπολης - Κομοτηνής"
        ));
        assert!(road("Nat.Road Karditsas-Athinon", "Καρδίτσας - Αθηνών"));
        assert!(road(
            "Α/Δ ΘΕΣΣΑΛΟΝΙΚΗΣ - ΜΟΥΔΑΝΙΩΝ",
            "Θεσσαλονίκης - Μουδανιών"
        ));
        assert!(road("ΔΡΑΜΑΣ-ΘΕΣ/ΚΗΣ", "Δράμας - Θεσσαλονίκης"));
        assert!(road("Λεωφ. Λαυρίου", "Λεωφόρος Λαυρίου"));
        // Old and new national roads.
        assert!(road(
            "Π.Ε.Ο. Κορίνθου - Πατρών",
            "Παλαιά Εθνική Οδός Κορίνθου - Πατρών"
        ));
        assert!(road(
            "ΠΕΟ ΚΟΡΙΝΘΟΥ-ΠΑΤΡΩΝ",
            "παλαια εθνικη οδοσ κορινθου πατρων"
        ));
        assert!(!road(
            "Π.Ε.Ο. Κορίνθου - Πατρών",
            "Εθνική Οδός Κορίνθου - Πατρών"
        ));
        assert!(!road(
            "Ε.Ο. Κορίνθου - Πατρών",
            "Παλαιά Εθνική Οδός Κορίνθου - Πατρών"
        ));
        assert!(road_within(
            "Ε.Ο. Κορίνθου - Πατρών",
            "Παλαιά Εθνική Οδός Κορίνθου - Πατρών"
        ));
        assert!(road_within(
            "P.E.O. Katerinis-Thessalonikis",
            "Κατερίνης - Θεσσαλονίκης"
        ));
        assert!(road("ΑΓ.ΝΙΚΟΛ.-ΗΡΑΚΛΕΙΟΥ", "Αγίου Νικολάου - Ηρακλείου"));
        assert!(!road_within("ΑΓ.ΝΙΚΟΛ.-ΗΡΑΚΛΕΙΟΥ", "Ηρακλείου"));
        assert!(road_within("Λεωφ. Σουνίου", "Αθηνών - Σουνίου"));
        assert!(road_within(
            "ΑΘΗΝΩΝ-ΘΕΣΣΑΛΟΝΙΚΗΣ",
            "Αθήνα - Θεσσαλονίκη - Εύζωνοι"
        ));
        assert!(!road("Καρδίτσας - Αθηνών", "Καρδίτσας - Τρικάλων"));
        assert!(!road_within("Καρδίτσας - Αθηνών", "Καρδίτσας - Τρικάλων"));
        assert!(greek_road_key("Ε.Ο.").is_none());
    }

    #[test]
    fn lines() {
        let s = split_greek_line;
        assert_eq!(s("ΛΕΡΟΥ 9 ΠΕΡΙΣΤΕΡΙ"), Some(("ΛΕΡΟΥ", "9")));
        assert_eq!(s("ΠΑΥΛΟΥ ΧΑΡΙΣΗ 13 ΚΟΖΑΝΗ"), Some(("ΠΑΥΛΟΥ ΧΑΡΙΣΗ", "13")));
        assert_eq!(
            s("Μητροπόλεως 12 Θεσσαλονίκη 546 24"),
            Some(("Μητροπόλεως", "12"))
        );
        assert_eq!(
            s("ΣΟΦΟΚΛΗ ΒΕΝΙΖΕΛΟΥ 62Α ΠΕΡΙΣΤΕΡΙ"),
            Some(("ΣΟΦΟΚΛΗ ΒΕΝΙΖΕΛΟΥ", "62Α"))
        );
        assert_eq!(
            s("ΝΑΥΠΛΙΟΥ 14 ΑΓ.ΔΗΜΗΤΡΙΟΣ ΑΤΤΙΚΗΣ"),
            Some(("ΝΑΥΠΛΙΟΥ", "14"))
        );
        assert_eq!(
            s("Αγίου Γεωργίου 9 και Σπάρτης"),
            Some(("Αγίου Γεωργίου 9 και Σπάρτης", "9"))
        );
        assert_eq!(
            s("ΚΩΝ/ΝΟΥ ΚΑΡΑΜΑΝΛΗ146"),
            Some(("ΚΩΝ/ΝΟΥ ΚΑΡΑΜΑΝΛΗ", "146"))
        );
        assert_eq!(s("Ερμού 28"), None);
        assert_eq!(s("EGNATIA MOTORWAY I/C 5A TZOUMERKA-KATSIKA"), None);
        assert_eq!(s("Ερμού 28 2ος όροφος"), None);
        assert_eq!(s("25ης Μαρτίου"), None);
        assert_eq!(
            s("Πλατεία Στάη 5 - Χώρα Κυθήρων"),
            Some(("Πλατεία Στάη", "5"))
        );
    }

    #[test]
    fn street_parts() {
        assert_eq!(greek_street_parts("ΛΑΜΙΑ - ΛΕΩΝΙΔΟΥ"), vec!["ΛΕΩΝΙΔΟΥ"]);
        assert!(greek_street_parts("Λ. ΑΘΗΝΩΝ - ΚΟΡΙΝΘΟΥ").is_empty());
        assert!(greek_street_parts("Ε.Ο. Τρικάλων - Ιωαννίνων").is_empty());
        assert!(greek_street_parts("Λεωφόρος Αθηνών - Πειραιώς").is_empty());
        assert!(greek_street_parts("Παραλιακής οδού Ναυπλίου - Νέας Κίου").is_empty());
        assert_eq!(
            greek_street_parts("28ης Οκτωβρίου (Πατησίων)"),
            vec!["28ης Οκτωβρίου", "Πατησίων"]
        );
        assert_eq!(
            greek_street_parts("Λ ΑΘΗΝΩΝ (ΚΑΒΑΛΑΣ)"),
            vec!["Λ ΑΘΗΝΩΝ", "ΚΑΒΑΛΑΣ"]
        );
        assert!(greek_street_parts("Ερμού").is_empty());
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
