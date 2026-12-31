//! Street names in Poland. Polish addresses often name a street
//! after a person by the surname alone, in the genitive, where OSM
//! has the full name: `ul. Sienkiewicza 14` for OSM's `Henryka
//! Sienkiewicza`, `Gen. Sikorskiego` for `Generała Władysława
//! Sikorskiego`, `3 Maja` for `Konstytucji 3 Maja`. They write the
//! street type (`ul.`, `al.`, `pl.`, `os.`) or leave it out, while OSM
//! leaves out `ulica` but keeps the others (`Aleja Wojska Polskiego`,
//! `plac Wolności`, `osiedle Jagiellońskie`), and either side may
//! give the street type as a plural (`Aleje Jerozolimskie`). Titles
//! (`gen.`, `ks.`, `abp`, `prof.`) are written out, cut short or left
//! out. See "Poland" in `docs/notes/2026-12-11-address-formats.md`.

use crate::matchers::street::{NameWord, name_words, same_shortened_words};

/// Street types that a Polish street name may have or leave out at its
/// start, as [crate::matchers::street::match_key] folds them. Not
/// `rynek`, `wybrzeże` or `bulwar`, which OSM's names keep as a part of
/// the name, and which addresses keep too.
const STREET_TYPES: &[&str] = &[
    "ul", "ulica", "al", "aleja", "aleje", "alei", "pl", "plac", "os", "osiedle", "rondo", "skwer",
];

/// Titles before a person's name, written out or cut short, folded.
/// A street may have or leave them out (`Sikorskiego` for `Generała
/// Władysława Sikorskiego`), and OSM may have a title where the
/// address has another (`Kardynała Stefana Wyszyńskiego` for `Prymasa
/// Wyszyńskiego`).
const TITLES: &[&str] = &[
    "abp",
    "arcybiskupa",
    "bp",
    "biskupa",
    "bl",
    "blogoslawionego",
    "blogoslawionej",
    "dr",
    "doktora",
    "gen",
    "generala",
    "hetm",
    "hetmana",
    "hm",
    "harcmistrza",
    "im",
    "imienia",
    "inz",
    "inzyniera",
    "kard",
    "kardynala",
    "kmdr",
    "komandora",
    "kpt",
    "kapitana",
    "krola",
    "krolowej",
    "ks",
    "ksiedza",
    "ksiecia",
    "ksieznej",
    "marsz",
    "marszalka",
    "mjr",
    "majora",
    "o",
    "ojca",
    "papieza",
    "plk",
    "pulkownika",
    "por",
    "porucznika",
    "ppor",
    "podporucznika",
    "prez",
    "prezydenta",
    "prof",
    "profesora",
    "prymasa",
    "rtm",
    "rotmistrza",
    "sw",
    "swietego",
    "swietej",
    "swietych",
];

/// The [NameWord]s of a Polish street name without a [STREET_TYPES]
/// word at its start and without [TITLES], words before a dot cut
/// short even without a space after it, with `1-go Maja` and
/// `3Maja` as `1 Maja` and `3 Maja`, if something is left; and
/// whether it had such a street type.
fn polish_street_words(name: &str) -> (Vec<NameWord>, bool) {
    let mut words: Vec<NameWord> = Vec::new();
    // `Powst.Wielkopolskich`: each word before a dot is cut short.
    for w in name_words(&name.replace('.', ". ")) {
        // `3Maja`, `11Listopada`: a number run into the next word.
        let digits = w.word.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && digits < w.word.len() && w.word.len() - digits >= 3 {
            let (number, rest) = w.word.split_at(digits);
            // `1go`, `3go`, `11go`: the ordinal ending.
            if rest == "go" {
                words.push(NameWord {
                    word: number.to_string(),
                    truncated: false,
                });
                continue;
            }
            words.push(NameWord {
                word: number.to_string(),
                truncated: false,
            });
            words.push(NameWord {
                word: rest.to_string(),
                truncated: w.truncated,
            });
            continue;
        }
        // `1-go Maja`, `3-go Maja`: `go` after a number.
        if w.word == "go"
            && words
                .last()
                .is_some_and(|p| p.word.bytes().all(|b| b.is_ascii_digit()))
        {
            continue;
        }
        words.push(w);
    }
    let typed = words.len() > 1 && STREET_TYPES.contains(&words[0].word.as_str());
    if typed {
        words.remove(0);
    }
    let without_titles: Vec<NameWord> = words
        .iter()
        .filter(|w| !TITLES.contains(&w.word.as_str()))
        .cloned()
        .collect();
    if without_titles.is_empty() {
        (words, typed)
    } else {
        (without_titles, typed)
    }
}

/// Whether a word is a surname or other word that may stand on its own
/// for the whole name: not a number, nor an initial, and at least four
/// letters long, so that `Maja` may stand for `Konstytucji 3 Maja`, but
/// `II` doesn't stand for `Jana Pawła II`.
fn may_stand_alone(word: &NameWord) -> bool {
    !word.truncated
        && word.word.chars().count() >= 4
        && !word.word.chars().all(|c| c.is_ascii_digit())
}

/// Whether `written`, a street as a Polish address writes it, may be
/// the OSM street `osm`, as a fallback when the usual street matching
/// found none: with or without a street type at the start (`ul.`,
/// `al.`, `Aleje`, `plac`), with or without titles, with words
/// shortened as [same_shortened_words] allows (`Powst. Wielkopolskich`
/// for `Powstańców Wielkopolskich`, `J. Pawła II` for `Jana Pawła II`),
/// and with or without the first names before a surname: the shorter
/// name must be the end of the longer one, as `Sienkiewicza` is of
/// `Henryka Sienkiewicza` and `3 Maja` of `Konstytucji 3 Maja`. A
/// name cut so must end in a word that [may_stand_alone], and an OSM
/// name cut so must have no street type. Since
/// `Sienkiewicza` might be another street than `Henryka Sienkiewicza`,
/// the caller must make sure that just one street nearby fits.
pub(crate) fn same_polish_street(written: &str, osm: &str) -> bool {
    let (w, _) = polish_street_words(written);
    let (o, osm_typed) = polish_street_words(osm);
    if w.is_empty() || o.is_empty() {
        return false;
    }
    if same_shortened_words(&w, &o, true) {
        return true;
    }
    let (short, long) = if w.len() < o.len() {
        (&w, &o)
    } else {
        (&o, &w)
    };
    if short.len() == long.len() || !short.last().is_some_and(may_stand_alone) {
        return false;
    }
    // `Walki Młodych` isn't `Osiedle Młodych`: an OSM name cut to its
    // end must be a person's name in OSM too, not a type and a word.
    if short.len() == o.len() && osm_typed {
        return false;
    }
    // The last word of both must be the same, not cut short: the
    // surname, or `Maja` in `3 Maja`.
    if short.last().map(|x| &x.word) != long.last().map(|x| &x.word) {
        return false;
    }
    same_shortened_words(short, &long[long.len() - short.len()..], true)
}

/// The street and house number at the start of a Polish line that
/// gives the town after the number, without a comma, as Odido does:
/// `Legnicka` and `49` for `Legnicka 49 Chorzów`, `3 Maja` and `48`
/// for `3 Maja 48 Kraków`. Only the first comma-separated part counts;
/// the number is the last word that is a house number (`12`, `12a`,
/// `12-14`), and the words after it, at most four, have no digit, so
/// that `1 Maja 310 Ruda Śląska Plaza poziom 1` and `Grochowska 304
/// lok.65` are left to other rules. The words after the number stay
/// unparsed. `None` if nothing follows the number, since the general
/// rules split such lines already.
pub(crate) fn polish_street_head(line: &str) -> Option<(&str, &str)> {
    let seg = line.split(',').next()?.trim();
    let words: Vec<(usize, &str)> = seg
        .split_whitespace()
        .map(|w| (w.as_ptr() as usize - seg.as_ptr() as usize, w))
        .collect();
    let at = words.iter().rposition(|(_, w)| house_number(w))?;
    let tail = &words[at + 1..];
    if at == 0
        || tail.is_empty()
        || tail.len() > 4
        || tail.iter().any(|(_, w)| {
            w.bytes().any(|b| b.is_ascii_digit()) || !w.starts_with(char::is_alphabetic)
        })
    {
        return None;
    }
    let street = seg[..words[at].0].trim_end();
    if !street.chars().any(char::is_alphabetic) {
        return None;
    }
    Some((street, words[at].1))
}

/// Whether `word` is a house number: up to four digits, maybe a range
/// (`12-14`), maybe with a letter (`12a`).
fn house_number(word: &str) -> bool {
    let digits = word.bytes().take_while(u8::is_ascii_digit).count();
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

/// Whether `housenumber` is rather a Polish postcode than a range of
/// house numbers: two digits, a hyphen and three digits, as in
/// `11-700` from `Nakomiady b/n, Nakomiady 11-700`, where the second
/// number is lower than the first or more than fifty higher. `99-101`
/// and `71-105` are ranges, which OSM's addresses have too.
pub(crate) fn polish_postcode(housenumber: &str) -> bool {
    let Some((a, b)) = housenumber.trim().split_once('-') else {
        return false;
    };
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|c| c.is_ascii_digit());
    if !digits(a, 2) || !digits(b, 3) {
        return false;
    }
    let (a, b): (u32, u32) = (a.parse().unwrap_or(0), b.parse().unwrap_or(0));
    b < a || b > a + 50
}

/// The house number and the flat of a Polish house number that
/// writes the flat after a slash, as `20/4` for flat 4 in house 20 or
/// `9F/1` for flat 1 in house 9F; `None` if it doesn't. A slash also
/// joins the numbers of a house on two lots or at a corner, as in
/// `48/50` or `3/4`, which OSM's addresses keep. So the second number
/// is taken for a flat only if the first has a letter, if it is no
/// larger than the first, or if it is more than twelve larger or of
/// the other parity, but not just one larger. In the AllThePlaces
/// lines of December 2026 with an OSM address nearby on the same
/// street, these rules give the OSM number 533 times against 135; the
/// others (`14/16`, `3/4`) keep it whole 515 times against 235.
pub(crate) fn polish_flat(housenumber: &str) -> Option<(&str, &str)> {
    let (house, flat) = housenumber.split_once('/')?;
    let (house, flat) = (house.trim(), flat.trim());
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let (hd, fd) = (digits(house), digits(flat));
    if hd == 0 || fd == 0 || flat.contains('/') {
        return None;
    }
    let letter = &house[hd..];
    let flat_letter = &flat[fd..];
    if !(letter.is_empty()
        || letter.chars().count() == 1 && letter.chars().all(char::is_alphabetic))
        || !(flat_letter.is_empty()
            || flat_letter.chars().count() == 1 && flat_letter.chars().all(char::is_alphabetic))
    {
        return None;
    }
    let (a, b): (u32, u32) = (house[..hd].parse().ok()?, flat[..fd].parse().ok()?);
    let is_flat = !letter.is_empty() || b <= a || (b != a + 1 && ((b - a) % 2 == 1 || b - a > 12));
    is_flat.then_some((house, flat))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_polish_street_head() {
        assert_eq!(
            polish_street_head("Legnicka 49 Chorzów"),
            Some(("Legnicka", "49"))
        );
        assert_eq!(polish_street_head("Włóki 68 Włóki"), Some(("Włóki", "68")));
        assert_eq!(
            polish_street_head("3 Maja 48 Kraków"),
            Some(("3 Maja", "48"))
        );
        assert_eq!(
            polish_street_head("Dębowa 25 Łochowo, 86-065"),
            Some(("Dębowa", "25"))
        );
        assert_eq!(polish_street_head("Legnicka 49"), None);
        assert_eq!(polish_street_head("Grochowska 304 lok.65"), None);
        assert_eq!(
            polish_street_head("ul. 1 Maja 310 Ruda Śląska Plaza poziom 1"),
            None
        );
        assert_eq!(polish_street_head("49 Chorzów"), None);
    }

    #[test]
    fn test_polish_postcode() {
        assert!(polish_postcode("11-700"));
        assert!(polish_postcode("10-088"));
        assert!(polish_postcode("91-348"));
        assert!(!polish_postcode("99-101"));
        assert!(!polish_postcode("71-105"));
        assert!(!polish_postcode("2-6"));
        assert!(!polish_postcode("120-132"));
        assert!(!polish_postcode("12"));
    }

    #[test]
    fn test_polish_flat() {
        assert_eq!(polish_flat("20/4"), Some(("20", "4")));
        assert_eq!(polish_flat("9F/1"), Some(("9F", "1")));
        assert_eq!(polish_flat("1/1"), Some(("1", "1")));
        assert_eq!(polish_flat("17/115"), Some(("17", "115")));
        assert_eq!(polish_flat("1/28"), Some(("1", "28")));
        assert_eq!(polish_flat("2/7"), Some(("2", "7")));
        assert_eq!(polish_flat("38f/17"), Some(("38f", "17")));
        // Two lots or a corner.
        assert_eq!(polish_flat("48/50"), None);
        assert_eq!(polish_flat("11/17"), None);
        assert_eq!(polish_flat("3/4"), None);
        assert_eq!(polish_flat("120/132"), None);
        // Not of this kind.
        assert_eq!(polish_flat("12"), None);
        assert_eq!(polish_flat("2a/2b"), Some(("2a", "2b")));
        assert_eq!(polish_flat("1/2/3"), None);
        assert_eq!(polish_flat("A/1"), None);
        assert_eq!(polish_flat("12 lok/1"), None);
    }

    #[test]
    fn test_same_polish_street() {
        // Surname only.
        assert!(same_polish_street("Sienkiewicza", "Henryka Sienkiewicza"));
        assert!(same_polish_street("ul. Prusa", "Bolesława Prusa"));
        assert!(same_polish_street(
            "Ul. Gen. Sikorskiego",
            "Generała Władysława Sikorskiego"
        ));
        assert!(same_polish_street(
            "Okulickiego",
            "Generała Leopolda Okulickiego"
        ));
        assert!(same_polish_street(
            "Wyszyńskiego",
            "Kardynała Stefana Wyszyńskiego"
        ));
        assert!(same_polish_street(
            "ABP.BARANIAKA",
            "Arcybiskupa Antoniego Baraniaka"
        ));
        assert!(same_polish_street(
            "Kaliskiego",
            "Aleje Profesora Sylwestra Kaliskiego"
        ));
        assert!(same_polish_street("3 Maja", "Konstytucji 3 Maja"));
        assert!(same_polish_street(
            "Bobrzyńskiego",
            "Profesora Michała Bobrzyńskiego"
        ));
        assert!(same_polish_street("Długosza", "Księdza Jana Długosza"));
        // The full name in the address, the surname in OSM.
        assert!(same_polish_street(
            "ul. Marszałka Józefa Piłsudskiego",
            "Józefa Piłsudskiego"
        ));
        assert!(same_polish_street("Henryka Sienkiewicza", "Sienkiewicza"));
        // Street types.
        assert!(same_polish_street(
            "Wojska Polskiego",
            "Aleja Wojska Polskiego"
        ));
        assert!(same_polish_street(
            "Al. Jerozolimskie",
            "Aleje Jerozolimskie"
        ));
        assert!(same_polish_street("ul. Grunwaldzka", "Aleja Grunwaldzka"));
        assert!(same_polish_street(
            "Al. Wojska Polskiego",
            "Wojska Polskiego"
        ));
        // Shortened words and initials.
        assert!(same_polish_street(
            "al. Powst.Wielkopolskich",
            "Aleja Powstańców Wielkopolskich"
        ));
        assert!(same_polish_street(
            "ul. Pow. Wielkopolskich",
            "Powstańców Wielkopolskich"
        ));
        assert!(same_polish_street(
            "ul. Boh. Warszawy",
            "Bohaterów Warszawy"
        ));
        assert!(same_polish_street(
            "Gen. S. Maczka",
            "Generała Stanisława Maczka"
        ));
        assert!(same_polish_street(
            "Ks. Jerzego II Piasta",
            "Księcia Jerzego II Piasta"
        ));
        // Ordinals.
        assert!(same_polish_street("1-go Maja", "1 Maja"));
        assert!(same_polish_street("ul. 3Maja", "3 Maja"));
        assert!(same_polish_street("3-go Maja", "Konstytucji 3 Maja"));
        // Other streets.
        assert!(!same_polish_street(
            "Sienkiewicza",
            "Henryka Sienkiewicza Bis"
        ));
        assert!(!same_polish_street("Chrobrego", "Władysława Łokietka"));
        assert!(!same_polish_street("1 Maja", "3 Maja"));
        assert!(!same_polish_street("Jana Pawła II", "Pawła II"));
        assert!(!same_polish_street("ul. Kopernika", "Kopernika Bis"));
        assert!(!same_polish_street("ul.", "Kopernika"));
        // A shortened last word can't stand for the name.
        assert!(!same_polish_street("Sienk.", "Henryka Sienkiewicza"));
        assert!(!same_polish_street("ul. Walki Młodych", "Osiedle Młodych"));
    }
}
