//! House numbers in Czechia and Slovakia. A building there has a
//! *číslo popisné* (Slovak *súpisné číslo*), unique within a part of a
//! town, and on a street often also a *číslo orientační* (*orientačné
//! číslo*), counted along the street. Addresses write them as `1503/9`,
//! in that order. OSM tags the first as `addr:conscriptionnumber`, the
//! second as `addr:streetnumber`, and both together as
//! `addr:housenumber=1503/9`. A village without streets numbers its
//! houses by the first alone, and OSM tags them with `addr:place`, the
//! village or part of a town, instead of `addr:street`: `Stankovany
//! 133` is `addr:place=Stankovany`, `addr:conscriptionnumber=133` and
//! `addr:housenumber=133`. See
//! [Cs:Adresy](https://wiki.openstreetmap.org/wiki/Cs:Adresy),
//! [Sk:Adresy](https://wiki.openstreetmap.org/wiki/Sk:Adresy) and
//! "Czechia and Slovakia" in `docs/notes/2026-12-11-address-formats.md`.

use crate::matchers::street::match_key;

/// The words that mark a *číslo popisné* in a line, folded to
/// lowercase without spaces and dots: `č.p.`, `č. p.`, `čp.`, `čís.
/// pop.`, Slovak `s. č.` and `súp. č.`, and `CP.` without the háček.
const CONSCRIPTION_MARKERS: &[&str] = &["čp", "cp", "číspop", "čpop", "sč", "súpč", "súpisnéčíslo"];

/// `marker` folded as [CONSCRIPTION_MARKERS] are: lowercase, without
/// spaces and dots.
fn fold_marker(marker: &str) -> String {
    marker
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '.')
        .flat_map(char::to_lowercase)
        .collect()
}

/// `street` without a word at its end that marks a *číslo popisné*,
/// and whether it had one: `Nová Ves` for `Nová Ves č.p.`, as
/// [crate::matchers::address::split_street_address] splits `Nová Ves
/// č.p. 213`, and `Veleslavínova` for `Veleslavínova č. p.`.
pub(crate) fn strip_conscription_marker(street: &str) -> (&str, bool) {
    let street = street.trim_end();
    // The marker is at most three words, as in `čís. pop.` or `č. p.`.
    let mut cut = street.len();
    for _ in 0..3 {
        let Some(at) = street[..cut].trim_end().rfind(char::is_whitespace) else {
            break;
        };
        cut = at;
        let head = street[..cut].trim_end();
        if !head.is_empty() && CONSCRIPTION_MARKERS.contains(&fold_marker(&street[cut..]).as_str())
        {
            return (head.trim_end_matches(','), true);
        }
    }
    (street, false)
}

/// The tags of the house number `housenumber`, as written in Czechia
/// or Slovakia, for an address on a street or, if `village`, in a
/// village without streets.
///
/// - `1503/9` gives `addr:housenumber=1503/9`,
///   `addr:conscriptionnumber=1503` and `addr:streetnumber=9`. The
///   second number may have a letter (`3209/5f`), the first can't.
/// - In a village, or if the line marks it as such (`č.p. 213`,
///   `conscription`), a number alone is the *číslo popisné*:
///   `addr:housenumber=133` and `addr:conscriptionnumber=133`.
/// - On a street, a number alone may be either, so it only gives
///   `addr:housenumber`.
///
/// `housenumber` is as [crate::matchers::address::osm_house_number] or
/// the caller tidied it, without spaces around the `/`.
pub(crate) fn czech_numbers(
    housenumber: &str,
    village: bool,
    conscription: bool,
) -> Vec<(&'static str, String)> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let mut tags = vec![("addr:housenumber", housenumber.to_string())];
    if let Some((first, second)) = housenumber.split_once('/') {
        let letter = second.trim_start_matches(|c: char| c.is_ascii_digit());
        let second_digits = &second[..second.len() - letter.len()];
        if digits(first)
            && digits(second_digits)
            && letter.chars().count() <= 1
            && letter.chars().all(char::is_alphabetic)
            && !first.starts_with('0')
        {
            tags.push(("addr:conscriptionnumber", first.to_string()));
            tags.push(("addr:streetnumber", second.to_string()));
        }
    } else if (village || conscription) && digits(housenumber) && !housenumber.starts_with('0') {
        tags.push(("addr:conscriptionnumber", housenumber.to_string()));
    }
    tags
}

/// The village and house number of a line that gives the number before
/// a postcode and the village, as Slovenská pošta writes its post
/// boxes: `85, 04417 Slanská Huta` gives `Slanská Huta` and `85`, and so
/// does `85, Slanská Huta`. `None` for any other line.
pub(crate) fn number_then_village(line: &str) -> Option<(&str, &str)> {
    let (number, rest) = line.split_once(',')?;
    let number = number.trim();
    if number.is_empty()
        || number.len() > 5
        || !number.bytes().all(|b| b.is_ascii_digit())
        || number.starts_with('0')
    {
        return None;
    }
    let rest = rest.trim();
    // `04417 Slanská Huta`, `044 17 Slanská Huta`
    let village = match rest.split_once(' ') {
        Some((a, b)) if a.len() == 5 && a.bytes().all(|c| c.is_ascii_digit()) => b,
        Some((a, b))
            if a.len() == 3
                && a.bytes().all(|c| c.is_ascii_digit())
                && b.len() > 3
                && b.as_bytes()[..2].iter().all(u8::is_ascii_digit)
                && b.as_bytes()[2] == b' ' =>
        {
            &b[3..]
        }
        _ => rest,
    }
    .trim();
    let ok = !village.is_empty()
        && !village.contains(',')
        && village.chars().next().is_some_and(char::is_alphabetic)
        && !village.chars().any(|c| c.is_ascii_digit());
    ok.then_some((village, number))
}

/// Words for a street that Czech and Slovak names may have or leave
/// out, at their start or end: `Sklárska ul.` and `Kostolná ulica` for
/// OSM's `Sklárska` and `Kostolná`, or `Hlavná` for OSM's `Hlavná
/// ulica`. As [crate::matchers::street::match_key] folds them.
const STREET_WORDS: &[&str] = &["ul", "ulica", "ulice", "trieda"];

/// Titles that a street named after a person may have or leave out:
/// `Námestie M. R. Štefánika` for OSM's `Námestie gen. M. R.
/// Štefánika`. Folded.
const TITLES: &[&str] = &[
    "gen",
    "generala",
    "dr",
    "doktora",
    "mudr",
    "judr",
    "ing",
    "prof",
    "profesora",
    "kpt",
    "mjr",
    "plk",
    "pplk",
    "por",
    "arm",
];

/// A word cut short, as signs do with long names, keeps at least this
/// many letters: `Osvoboz.` for `Osvobozených`, `Vít.` for
/// `Vítězslava`.
const MIN_TRUNCATED_CHARS: usize = 3;

/// A folded word of a street name, and whether the name cut it short:
/// `pol` of `Osvoboz. pol. vězňů`, written with a dot after at least
/// [MIN_TRUNCATED_CHARS] letters. A [TITLES] word is no such word.
struct StreetWord {
    word: String,
    truncated: bool,
}

/// The folded words of a street name without the [STREET_WORDS] at its
/// start or end and without [TITLES], if something is left.
fn czech_street_words(name: &str) -> Vec<StreetWord> {
    let mut words: Vec<StreetWord> = Vec::new();
    for token in name.split_whitespace() {
        let folded = match_key(token);
        let mut parts: Vec<&str> = folded.split(' ').filter(|w| !w.is_empty()).collect();
        let last = parts.pop();
        let dot = token.trim_end_matches([',', ';']).ends_with('.');
        for word in parts.into_iter().chain(last) {
            let truncated =
                dot && Some(word) == last && word.chars().count() >= MIN_TRUNCATED_CHARS;
            words.push(StreetWord {
                word: word.to_string(),
                truncated,
            });
        }
    }
    words.retain(|w| !TITLES.contains(&w.word.as_str()));
    if words.len() > 1 && STREET_WORDS.contains(&words[0].word.as_str()) {
        words.remove(0);
    }
    if words.len() > 1 && STREET_WORDS.contains(&words[words.len() - 1].word.as_str()) {
        words.pop();
    }
    words
}

/// Whether `written`, a street as a Czech or Slovak address writes it,
/// may be the OSM street `osm`, as a fallback when the usual street
/// matching found none: with or without `ul.` or `ulica` (`Sklárska
/// ul.` for `Sklárska`), with or without a title (`gen.`, `Dr.`), and
/// with the first names as initials (`A. Bernoláka` for `Antona
/// Bernoláka`, `M.R.Štefánika` for `Milana Rastislava Štefánika`). At
/// least one word that is no initial must be the same, so that `A. B.`
/// matches nothing. Either name may also cut words short, as OSM's
/// `Osvoboz. pol. vězňů` for `Osvobozených politických vězňů` and
/// `Vít. Nezvala` for `Vítězslava Nezvala`, with a dot after at least
/// three letters; here too, one word that is no initial must be the
/// same.
pub(crate) fn same_czech_street(written: &str, osm: &str) -> bool {
    let (a, b) = (czech_street_words(written), czech_street_words(osm));
    if a.is_empty() || a.len() != b.len() {
        return false;
    }
    let initial = |w: &str| w.chars().count() == 1 && w.chars().all(char::is_alphabetic);
    // `short`, cut short, is the start of `long`.
    let cut = |short: &StreetWord, long: &StreetWord| {
        short.truncated
            && long.word.chars().count() > short.word.chars().count()
            && long.word.starts_with(short.word.as_str())
    };
    let mut full_word = false;
    for (x, y) in a.iter().zip(&b) {
        if x.word == y.word {
            full_word |= !initial(&x.word);
        } else if !(initial(&x.word)
            && y.word.chars().count() > 1
            && y.word.starts_with(x.word.as_str()))
            && !cut(x, y)
            && !cut(y, x)
        {
            return false;
        }
    }
    full_word
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(t: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
        t.iter().map(|(k, v)| (*k, v.to_string())).collect()
    }

    #[test]
    fn test_czech_numbers() {
        assert_eq!(
            czech_numbers("1503/9", false, false),
            owned(&[
                ("addr:housenumber", "1503/9"),
                ("addr:conscriptionnumber", "1503"),
                ("addr:streetnumber", "9"),
            ])
        );
        assert_eq!(
            czech_numbers("3209/5f", false, false),
            owned(&[
                ("addr:housenumber", "3209/5f"),
                ("addr:conscriptionnumber", "3209"),
                ("addr:streetnumber", "5f"),
            ])
        );
        assert_eq!(
            czech_numbers("133", true, false),
            owned(&[
                ("addr:housenumber", "133"),
                ("addr:conscriptionnumber", "133"),
            ])
        );
        assert_eq!(
            czech_numbers("293", false, true),
            owned(&[
                ("addr:housenumber", "293"),
                ("addr:conscriptionnumber", "293"),
            ])
        );
        // On a street, a number alone may be either.
        assert_eq!(
            czech_numbers("12", false, false),
            owned(&[("addr:housenumber", "12")])
        );
        // Not numbers of the Czech kind.
        assert_eq!(
            czech_numbers("2056/48/A", false, false),
            owned(&[("addr:housenumber", "2056/48/A")])
        );
        assert_eq!(
            czech_numbers("12a/3", false, false),
            owned(&[("addr:housenumber", "12a/3")])
        );
        assert_eq!(
            czech_numbers("12a", true, false),
            owned(&[("addr:housenumber", "12a")])
        );
    }

    #[test]
    fn test_strip_conscription_marker() {
        assert_eq!(
            strip_conscription_marker("Nová Ves č.p."),
            ("Nová Ves", true)
        );
        assert_eq!(
            strip_conscription_marker("Veleslavínova č. p."),
            ("Veleslavínova", true)
        );
        assert_eq!(strip_conscription_marker("Krnsko čp."), ("Krnsko", true));
        assert_eq!(
            strip_conscription_marker("NOVA HOSPODA CP."),
            ("NOVA HOSPODA", true)
        );
        assert_eq!(strip_conscription_marker("Hlavná s. č."), ("Hlavná", true));
        assert_eq!(strip_conscription_marker("Hlavná"), ("Hlavná", false));
        assert_eq!(strip_conscription_marker("č.p."), ("č.p.", false));
    }

    #[test]
    fn test_same_czech_street() {
        assert!(same_czech_street("Sklárska ul.", "Sklárska"));
        assert!(same_czech_street("Kostolná ulica", "Kostolná"));
        assert!(same_czech_street("Hlavná", "Hlavná ulica"));
        assert!(same_czech_street("ul. Hlavná", "Hlavná"));
        assert!(same_czech_street("A. Bernoláka", "Antona Bernoláka"));
        assert!(same_czech_street(
            "Námestie M.R.Štefánika",
            "Námestie gen. M. R. Štefánika"
        ));
        assert!(same_czech_street("Š. Moyzesa", "Štefana Moyzesa"));
        assert!(!same_czech_street("A. Bernoláka", "Bernoláka"));
        assert!(!same_czech_street("B. Bernoláka", "Antona Bernoláka"));
        assert!(!same_czech_street("A. B.", "Antona Bernoláka"));
        assert!(!same_czech_street("Hlavná", "Hlavná trieda 2"));
        assert!(!same_czech_street("ulica", "Hlavná"));
        // Words that OSM's name, or the address, cuts short.
        assert!(same_czech_street(
            "Osvobozených politických vězňů",
            "Osvoboz. pol. vězňů"
        ));
        assert!(same_czech_street("Vítězslava Nezvala", "Vít. Nezvala"));
        assert!(same_czech_street("Vít. Nezvala", "Vítězslava Nezvala"));
        assert!(same_czech_street("Ul. Vítězslava Nezvala", "Vít. Nezvala"));
        // Not without a dot, nor with fewer than three letters, nor
        // with another start, nor with no whole word the same.
        assert!(!same_czech_street("Vítězslava Nezvala", "Vít Nezvala"));
        assert!(!same_czech_street("Vítězslava Nezvala", "Vi. Nezvala"));
        assert!(!same_czech_street("Vítězslava Nezvala", "Vác. Nezvala"));
        assert!(!same_czech_street("Vítězslava Nezvala", "Vít. Nezv."));
        assert!(!same_czech_street("Nezvalova", "Nezv."));
        // `nám.` is cut short, but the same on both sides.
        assert!(same_czech_street("Nám. T. G. M.", "nám. T. G. Masaryka"));
    }

    #[test]
    fn test_number_then_village() {
        assert_eq!(
            number_then_village("85, 04417 Slanská Huta"),
            Some(("Slanská Huta", "85"))
        );
        assert_eq!(
            number_then_village("85, 044 17 Slanská Huta"),
            Some(("Slanská Huta", "85"))
        );
        assert_eq!(number_then_village("271, Záhor"), Some(("Záhor", "271")));
        assert_eq!(
            number_then_village("765, Velká Bíteš"),
            Some(("Velká Bíteš", "765"))
        );
        assert_eq!(number_then_village("0265, 0496"), None);
        assert_eq!(number_then_village("266, 533"), None);
        assert_eq!(number_then_village("12, Hlavná 5"), None);
        assert_eq!(number_then_village("Hlavná 5, Záhor"), None);
    }
}
