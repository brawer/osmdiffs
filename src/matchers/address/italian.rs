//! Addresses in Italy. OSM Italy names streets as their signs do, with
//! the type first and first names and titles spelled out: `Via
//! Giuseppe Garibaldi`, `Corso Camillo Benso Conte di Cavour`, `Via Papa
//! Giovanni XXIII`, `Viale della Resistenza`. Spiders mostly write them
//! as people say them, with the surname alone (`VIA GARIBALDI 193`,
//! `Via Crispi, 43`, `VIA GIOVANNI XXIII, 1`), without the particle
//! (`Viale Resistenza, 25`, `Piazza Mercato 46/C`), with an initial
//! (`VIA D. ROOSEVELT`), with a short form for the type (`P.zza
//! Stazione`, `V.le Monastir`, `C.so Garibaldi`, `C.da Montalbano`),
//! and sometimes with a first name that OSM leaves out (`VIA ALCESTE
//! COLITTA` for `Via Colitta`). Banks write some names surname first
//! (`VIA LOMBROSO CESARE` for `Via Cesare Lombroso`).
//!
//! Many lines also give the street alone (`Via dei Musicisti`, `PIAZZA
//! DUOMO`, `Loc. Pancole`), or the town after the number (`Via Ginori
//! 77 Roma`). See "Italy" in `docs/notes/2026-12-11-address-formats.md`.

use super::text::words_at;
use crate::matchers::street::match_key;

/// Italian street types, as [match_key] folds them, which come first in
/// the name. Each abbreviation stands for the type after it; an
/// abbreviation with a dot inside (`P.zza`, `V.le`) folds to two words.
const TYPES: &[(&[&str], &str)] = &[
    (&["via"], "via"),
    (&["v"], "via"),
    (&["viale"], "viale"),
    (&["vle"], "viale"),
    (&["v", "le"], "viale"),
    (&["piazza"], "piazza"),
    (&["pzza"], "piazza"),
    (&["pza"], "piazza"),
    (&["p", "zza"], "piazza"),
    (&["p", "za"], "piazza"),
    (&["piazzale"], "piazzale"),
    (&["ple"], "piazzale"),
    (&["p", "le"], "piazzale"),
    (&["piazzetta"], "piazzetta"),
    (&["p", "tta"], "piazzetta"),
    (&["corso"], "corso"),
    (&["cso"], "corso"),
    (&["c", "so"], "corso"),
    (&["largo"], "largo"),
    (&["lgo"], "largo"),
    (&["l", "go"], "largo"),
    (&["vicolo"], "vicolo"),
    (&["vic"], "vicolo"),
    (&["vico"], "vico"),
    (&["strada"], "strada"),
    (&["str"], "strada"),
    (&["stradella"], "stradella"),
    (&["stradone"], "stradone"),
    (&["contrada"], "contrada"),
    (&["cda"], "contrada"),
    (&["c", "da"], "contrada"),
    (&["contra"], "contra"),
    (&["localita"], "localita"),
    (&["loc"], "localita"),
    (&["frazione"], "frazione"),
    (&["fraz"], "frazione"),
    (&["borgo"], "borgo"),
    (&["borgata"], "borgata"),
    (&["lungomare"], "lungomare"),
    (&["lungolago"], "lungolago"),
    (&["lungarno"], "lungarno"),
    (&["lungotevere"], "lungotevere"),
    (&["salita"], "salita"),
    (&["discesa"], "discesa"),
    (&["traversa"], "traversa"),
    (&["rampa"], "rampa"),
    (&["calle"], "calle"),
    (&["campo"], "campo"),
    (&["fondamenta"], "fondamenta"),
    (&["galleria"], "galleria"),
    (&["circonvallazione"], "circonvallazione"),
    (&["passeggiata"], "passeggiata"),
    (&["regione"], "regione"),
    (&["rione"], "rione"),
    (&["vialetto"], "vialetto"),
    (&["villaggio"], "villaggio"),
    (&["quartiere"], "quartiere"),
    (&["riviera"], "riviera"),
    (&["calata"], "calata"),
    (&["banchina"], "banchina"),
];

/// Words that a spider may leave out of an Italian street name, or put
/// in where OSM has none: the articles and prepositions before a name
/// (`Viale della Resistenza`, `Via Duca degli Abruzzi`, `Via
/// D'Azeglio`).
const PARTICLES: &[&str] = &[
    "di", "d", "del", "dello", "della", "dell", "dei", "degli", "delle", "de", "da", "dal",
    "dalla", "il", "lo", "la", "l", "i", "gli", "le",
];

/// Words before a name that aren't a first name or a title, so that
/// `Via Roma` doesn't stand for `Via Porta Roma` or `Via Nuova Roma`,
/// nor `Via Giovanni` for `Via San Giovanni`, nor one of two streets
/// joined by `e` (`Via Milano e Don Antonio Villoresi`).
const NOT_FIRST_NAMES: &[&str] = &[
    "nuova",
    "nuovo",
    "vecchia",
    "vecchio",
    "antica",
    "antico",
    "alta",
    "alto",
    "bassa",
    "basso",
    "porta",
    "ponte",
    "borgo",
    "monte",
    "colle",
    "piano",
    "pian",
    "e",
    "ed",
    "corte",
    "villa",
    "valle",
    "val",
    "lago",
    "torre",
    "case",
    "casa",
    "cascina",
    "fonte",
    "fontana",
    "prima",
    "seconda",
    "terza",
    "quarta",
    "traversa",
    "superiore",
    "inferiore",
    "provinciale",
    "comunale",
    "statale",
    "nazionale",
    "vicinale",
    "interna",
    "esterna",
    "privata",
    "madonna",
    "san",
    "via",
    "viale",
    "piazza",
    "strada",
    "vicolo",
    "largo",
    "corso",
];

/// A street name cut into its type and the words after it, as [match_key]
/// folds them, without [PARTICLES], and with `s`, `santo`, `santa` and
/// `sant` as `san`: `Via S. Giovanni` and `Via San Giovanni` are the
/// same.
struct Name {
    kind: Option<&'static str>,
    words: Vec<String>,
}

fn name(s: &str) -> Name {
    let folded = match_key(s);
    let all: Vec<&str> = folded.split(' ').filter(|w| !w.is_empty()).collect();
    let mut kind = None;
    let mut rest: &[&str] = &all;
    // `V.le` before `V.`.
    let by_length = TYPES
        .iter()
        .filter(|(abbr, _)| abbr.len() == 2)
        .chain(TYPES.iter().filter(|(abbr, _)| abbr.len() == 1));
    for (abbr, full) in by_length {
        if all.len() > abbr.len() && all[..abbr.len()] == **abbr {
            kind = Some(*full);
            rest = &all[abbr.len()..];
            break;
        }
    }
    let words = rest
        .iter()
        .filter(|w| !PARTICLES.contains(w))
        .map(|w| match *w {
            "s" | "santo" | "santa" | "sant" => "san".to_string(),
            w => w.to_string(),
        })
        .collect();
    Name { kind, words }
}

/// The Italian street type that `street` starts with, folded and
/// written out (`piazza` for `P.zza Stazione`), if there is a name
/// after it.
pub(crate) fn italian_street_type(street: &str) -> Option<&'static str> {
    let n = name(street);
    n.kind.filter(|_| !n.words.is_empty())
}

/// Whether `word` may stand for a first name or title by its initial:
/// one letter (`D` in `VIA D. ROOSEVELT`).
fn is_initial(word: &str) -> bool {
    word.chars().count() == 1 && word.chars().all(char::is_alphabetic)
}

/// Whether `word` may be a first name or a title that a street name
/// leaves out: not a word of [NOT_FIRST_NAMES], nor a street type or its
/// short form (`loc` in `Via Gardesana Loc. Praleor`), nor with a digit.
fn is_first_name(word: &str) -> bool {
    !NOT_FIRST_NAMES.contains(&word)
        && !TYPES
            .iter()
            .any(|(abbr, _)| abbr.len() == 1 && abbr[0] == word)
        && !word.chars().any(|c| c.is_ascii_digit())
}

/// Whether `long` is `short` with up to three first names or titles
/// put in, of which `short` may give some as initials: `giuseppe
/// garibaldi` for `garibaldi`, `don giovanni minzoni` for `don
/// minzoni`, `franklin delano roosevelt` for `d roosevelt`, `papa
/// giovanni xxiii` for `giovanni xxiii`. The last word must be the
/// same, `short` must keep a word of at least three letters that isn't
/// an initial, and the words it leaves out must be names
/// ([NOT_FIRST_NAMES]), without digits.
fn with_first_names(short: &[String], long: &[String]) -> bool {
    if long.len() <= short.len()
        || short.last() != long.last()
        || !short
            .iter()
            .any(|w| !is_initial(w) && w.chars().count() >= 3)
    {
        return false;
    }
    // Match `short` in `long` from the end, word by word or an initial
    // for a word; the words of `long` skipped on the way are the extra
    // names.
    let mut extra = 0;
    let mut long = long.iter().rev();
    for word in short.iter().rev() {
        loop {
            let Some(other) = long.next() else {
                return false;
            };
            if other == word || (is_initial(word) && other.starts_with(word.as_str())) {
                break;
            }
            if !is_first_name(other) {
                return false;
            }
            extra += 1;
        }
    }
    for other in long {
        if !is_first_name(other) {
            return false;
        }
        extra += 1;
    }
    (1..=3).contains(&extra)
}

/// Whether `written`, a street as an Italian address writes it, may be
/// the OSM street `osm`, allowing what [the module](self) describes:
///
/// - the type may be a short form (`P.zza`, `V.le`, `C.so`, `Loc.`);
///   both must have the same type;
/// - articles and prepositions don't count (`Viale Resistenza` for
///   `Viale della Resistenza`), nor do `S.` and `San`;
/// - `osm` may have up to three first names or titles before the last
///   words of `written` (`Via Giuseppe Garibaldi` for `Via Garibaldi`,
///   `Via Papa Giovanni XXIII` for `Via Giovanni XXIII`), which
///   `written` may give as initials (`Via D. Roosevelt`).
///
/// Only with `drop_first_names` may `written` have first names that
/// `osm` lacks (`Via Alceste Colitta` for `Via Colitta`), give a name
/// of two words surname first (`Via Lombroso Cesare` for `Via Cesare
/// Lombroso`), or have no type at all (`Della Repubblica` for `Via
/// della Repubblica`), so that a caller can try these last.
///
/// Letter case and accents don't count, as [match_key] folds them. As
/// a fallback, for a street that wasn't found as written, and only if
/// just one street nearby fits.
pub(crate) fn same_italian_street(written: &str, osm: &str, drop_first_names: bool) -> bool {
    let w = name(written);
    let o = name(osm);
    if o.kind.is_none() || o.words.is_empty() || w.words.is_empty() {
        return false;
    }
    if w.kind.is_none() {
        return drop_first_names && w.words.len() >= 2 && w.words == o.words;
    }
    if w.kind != o.kind {
        return false;
    }
    if w.words == o.words || with_first_names(&w.words, &o.words) {
        return true;
    }
    // `Via G. Garibaldi` names a first name, which OSM should have too.
    if !drop_first_names || w.words.iter().any(|w| is_initial(w)) {
        return false;
    }
    if let [a, b] = w.words.as_slice()
        && let [c, d] = o.words.as_slice()
        && a == d
        && b == c
    {
        return true;
    }
    with_first_names(&o.words, &w.words)
}

/// Whether `word` is an Italian house number as a whole: digits, then
/// maybe a letter, a slash and a letter or number, or a range (`12`,
/// `12A`, `13/c`, `178/5`, `32-34`).
fn is_house_number(word: &str) -> bool {
    let word = word.trim_end_matches(',');
    let b = word.as_bytes();
    let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 || digits > 4 {
        return false;
    }
    let rest = &word[digits..];
    let rest = rest.strip_prefix(['/', '-']).unwrap_or(rest);
    rest.chars().count() <= 3 && rest.chars().all(char::is_alphanumeric)
}

/// A street without a house number, as many Italian spiders give it:
/// `Via dei Musicisti`, `PIAZZA DUOMO`, `Loc. Pancole`, `Via delle
/// Serre, Centro Commerciale Le Vele`. The line has no digit up to its
/// first comma, and there one to seven words that start with an
/// Italian street type ([italian_street_type]) and have a name after
/// it, so that a shop or a mall, such as `Centro Commerciale Le Gru`,
/// doesn't pass.
pub(crate) fn italian_street_without_number(line: &str) -> Option<&str> {
    let head = line.split(',').next()?.trim();
    let words = head.split_whitespace().count();
    if !(2..=7).contains(&words) || head.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    // `Via Bra angolo Via Cuneo`, `Via Ettore Gallo c/o Borgo Berga`.
    let lower = head.to_lowercase();
    if [" ang", " c/o", " - ", "/", "(", " presso "]
        .iter()
        .any(|w| lower.contains(w))
    {
        return None;
    }
    italian_street_type(head).map(|_| head)
}

/// The street and house number at the start of an Italian line, with
/// more text after them and no comma between, as slices of `line`:
/// `Via Ginori` and `77` for `Via Ginori 77 Roma`, `Viale Margherita`
/// and `30/32` for `Viale Margherita 30/32 Laureana Di Borrello`, `Via
/// Roma` and `33` for `Via Roma 33 Azzano San Paolo`. The street must
/// start with an Italian street type and have no digit. The text after
/// the number is left unparsed; it is mostly the town.
pub(crate) fn italian_street_number_head(line: &str) -> Option<(&str, &str)> {
    let seg = line.split(',').next()?.trim();
    let words: Vec<(usize, &str)> = words_at(seg).collect();
    for (i, &(at, word)) in words.iter().enumerate().skip(2) {
        let street = seg[..at].trim_end();
        if street.bytes().any(|b| b.is_ascii_digit()) {
            return None;
        }
        if !is_house_number(word) {
            continue;
        }
        if i + 1 >= words.len() || italian_street_type(street).is_none() {
            return None;
        }
        return Some((street, word));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_italian_street_type() {
        assert_eq!(italian_street_type("P.zza Stazione"), Some("piazza"));
        assert_eq!(italian_street_type("V.le Monastir"), Some("viale"));
        assert_eq!(italian_street_type("C.so Garibaldi"), Some("corso"));
        assert_eq!(italian_street_type("C.da Montalbano"), Some("contrada"));
        assert_eq!(italian_street_type("VIA ROMA"), Some("via"));
        assert_eq!(italian_street_type("v.Moschetti"), Some("via"));
        assert_eq!(italian_street_type("Loc. Pancole"), Some("localita"));
        assert_eq!(italian_street_type("Via"), None);
        assert_eq!(italian_street_type("Centro Commerciale"), None);
    }

    #[test]
    fn test_same_italian_street() {
        let same = |w, o| same_italian_street(w, o, false);
        let dropped = |w, o| same_italian_street(w, o, true);
        assert!(same("VIA GARIBALDI", "Via Giuseppe Garibaldi"));
        assert!(same("Via Crispi", "Via Francesco Crispi"));
        assert!(same("VIA CAVOUR", "Via Camillo Benso conte di Cavour"));
        assert!(same("VIA GIOVANNI XXIII", "Via Papa Giovanni XXIII"));
        assert!(same("VIA DON MINZONI", "Via Don Giovanni Minzoni"));
        assert!(same("VIA D. ROOSEVELT", "Via Franklin Delano Roosevelt"));
        assert!(same("Viale Resistenza", "Viale della Resistenza"));
        assert!(same("Piazza Mercato", "Piazza del Mercato"));
        assert!(same("VIA DUCA ABRUZZI", "Via Duca degli Abruzzi"));
        assert!(same("P.zza Stazione", "Piazza della Stazione"));
        assert!(same("C.so Mazzini", "Corso Giuseppe Mazzini"));
        assert!(same(
            "VIA S.GIOVANNI EVANGELISTA",
            "Via San Giovanni Evangelista"
        ));
        // Not two streets in one.
        assert!(!same("Via Kennedy", "Via John e Robert Kennedy"));
        assert!(!dropped(
            "Via Milano e Don Antonio Villoresi",
            "Via Don Antonio Villoresi"
        ));
        // Not another type, nor with words before that aren't names.
        assert!(!same("Via Garibaldi", "Piazza Giuseppe Garibaldi"));
        assert!(!same("Via Roma", "Via Nuova Roma"));
        assert!(!same("Via Roma", "Via Porta Roma"));
        assert!(!same("Via Giovanni", "Via San Giovanni"));
        assert!(!same("Via Verdi", "Via Giuseppe Verdini"));
        assert!(!same("Via XX", "Via Giuseppe XX"));
        // The initial must fit.
        assert!(!same("VIA F. ROOSEVELT", "Via Theodore Roosevelt"));
        // Only as a last resort.
        assert!(!same("VIA ALCESTE COLITTA", "Via Colitta"));
        assert!(dropped("VIA ALCESTE COLITTA", "Via Colitta"));
        assert!(dropped("VIA DON LUIGI ROSTIROLA", "Via Rostirola"));
        assert!(!dropped("VIA G. GARIBALDI", "Via Garibaldi"));
        assert!(!dropped("VIA GARDESANA LOC. PRALEOR", "Via Praleor"));
        assert!(!dropped("Località Pian di Rona", "Località Rona"));
        assert!(dropped("VIA LOMBROSO CESARE", "Via Cesare Lombroso"));
        assert!(!same("VIA LOMBROSO CESARE", "Via Cesare Lombroso"));
        assert!(!dropped("DELLA REPUBBLICA", "Via della Repubblica"));
        assert!(dropped("Martiri Libertà", "Via dei Martiri della Libertà"));
        assert!(!dropped("Libertà", "Via della Libertà"));
        assert!(!dropped("Via Roma Nord", "Via Roma"));
    }

    #[test]
    fn test_italian_street_without_number() {
        assert_eq!(
            italian_street_without_number("Via dei Musicisti"),
            Some("Via dei Musicisti")
        );
        assert_eq!(
            italian_street_without_number("PIAZZA DUOMO"),
            Some("PIAZZA DUOMO")
        );
        assert_eq!(
            italian_street_without_number("Via delle Serre, Centro Commerciale Le Vele"),
            Some("Via delle Serre")
        );
        assert_eq!(
            italian_street_without_number("Loc. Pancole"),
            Some("Loc. Pancole")
        );
        assert_eq!(italian_street_without_number("Via Roma 3"), None);
        assert_eq!(
            italian_street_without_number("Centro Commerciale Le Gru"),
            None
        );
        assert_eq!(italian_street_without_number("Nocchieto"), None);
        assert_eq!(
            italian_street_without_number("Via Bra angolo Via Cuneo"),
            None
        );
        assert_eq!(
            italian_street_without_number("Via Ettore Gallo c/o Borgo Berga"),
            None
        );
    }

    #[test]
    fn test_italian_street_number_head() {
        assert_eq!(
            italian_street_number_head("Via Ginori 77 Roma"),
            Some(("Via Ginori", "77"))
        );
        assert_eq!(
            italian_street_number_head("Viale Margherita 30/32 Laureana Di Borrello"),
            Some(("Viale Margherita", "30/32"))
        );
        assert_eq!(
            italian_street_number_head("Via Roma 33 Azzano San Paolo"),
            Some(("Via Roma", "33"))
        );
        // Nothing after the number: the general rules split it.
        assert_eq!(italian_street_number_head("Via Roma 33"), None);
        assert_eq!(italian_street_number_head("Centro Le Gru 3 Torino"), None);
        assert_eq!(italian_street_number_head("SS 16 km 3"), None);
    }
}
