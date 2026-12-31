//! Addresses in Finland and Estonia. Finnish addresses put the
//! staircase (*porras*) and the apartment (*asunto*) after the house
//! number, as in `Pengerkatu 11 A 2` or `Asematie 6 as 4`; Swedish ones
//! in Finland write `bst` (*bostad*) for the apartment, and shops write
//! `LH` (*liikehuoneisto*). Estonian addresses, as the state's address
//! register (ADS) writes them, add `tn` (*tänav*, street) to street
//! names that OSM gives without it, as in `Pikk tn 18a, Toila alevik,
//! Toila vald, Ida-Viru maakond` for OSM's `Pikk`. Both countries'
//! spiders join two streets at a corner with `/`, and bilingual towns
//! in Finland give the Swedish and the Finnish name of a street with
//! `-` or `/`: `Vasavägen 1 - Vaasantie 1`. See "Finland and Estonia"
//! in `docs/notes/2026-12-11-address-formats.md`.

/// Words that mark the apartment after the house number and before
/// its number: `as` (*asunto*) in `Asematie 6 as 4`, `bst` (*bostad*)
/// in `Kyrkobyvägen 59 bst 1`, `lh` (*liikehuoneisto*, business
/// premises) in `Kansankatu 3 LH 3`. Lowercase, without a dot.
const APARTMENT_WORDS: &[&str] = &["as", "bst", "lh"];

/// Whether `word` is a house number as Finnish addresses write it: `6`,
/// `18b`, `4-6`, `27-29`.
fn is_house_number(word: &str) -> bool {
    word.split('-').count() <= 2
        && word.split('-').all(|part| {
            let digits = part.bytes().take_while(u8::is_ascii_digit).count();
            let rest = &part[digits..];
            digits > 0
                && (rest.is_empty()
                    || (rest.chars().count() == 1 && rest.chars().all(char::is_lowercase)))
        })
}

/// Whether `word` is the number of an apartment: `2`, `126`, `4a`.
fn is_apartment_number(word: &str) -> bool {
    let digits = word.bytes().take_while(u8::is_ascii_digit).count();
    let rest = &word[digits..];
    digits > 0
        && (rest.is_empty() || (rest.chars().count() == 1 && rest.chars().all(char::is_alphabetic)))
}

/// Whether `word` marks a staircase or apartment before the apartment
/// number: a single letter (`A` in `Pengerkatu 11 A 2`, `Å` in
/// `Jyrkkälänkatu 2 Å 549`), or one of [APARTMENT_WORDS], with or
/// without a dot.
fn is_marker(word: &str) -> bool {
    let mut chars = word.chars();
    let single = chars.next().is_some_and(char::is_alphabetic) && chars.next().is_none();
    single || APARTMENT_WORDS.contains(&word.trim_end_matches('.').to_lowercase().as_str())
}

/// The street, house number and apartment of a Finnish address with a
/// staircase or apartment after the house number, as slices of `line`:
/// `Pengerkatu`, `11` and `A 2` for `Pengerkatu 11 A 2`; `Asematie`,
/// `6` and `as 4` for `Asematie 6 as 4`; `Kauppakatu`, `4-6` and `as 1`
/// for `Kauppakatu 4-6 as 1`. Only the first part of `line`, up to a
/// comma, counts; it must end with the apartment number, and the
/// street before the house number must have a letter.
pub(crate) fn finnish_apartment(line: &str) -> Option<(&str, &str, &str)> {
    let head = line.split(',').next()?.trim_end();
    let words: Vec<(usize, &str)> = head
        .split_whitespace()
        .map(|w| (w.as_ptr() as usize - head.as_ptr() as usize, w))
        .collect();
    let [
        ..,
        (number_at, number),
        (marker_at, marker),
        (apartment_at, apartment),
    ] = words.as_slice()
    else {
        return None;
    };
    if words.len() < 4
        || !is_house_number(number)
        || !is_marker(marker)
        || !is_apartment_number(apartment)
    {
        return None;
    }
    let street = head[..*number_at].trim_end();
    if !street.chars().any(char::is_alphabetic) || street.ends_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let number = &head[*number_at..number_at + number.len()];
    let unit = &head[*marker_at..apartment_at + apartment.len()];
    Some((street, number, unit))
}

/// Endings of the last word of Finnish street names, for
/// [street_without_number]: `Aittatie`, `Kauppakatu`, `Koulukuja`,
/// `Lapinlahden puistikko`; of Swedish ones, in Finland and Sweden:
/// `Strandvägen`, `Storgatan`, `Kung Oscars väg`; and of Norwegian
/// ones: `Kirkeveien`, `Hemnevegen`, `Torvgata`, `Rådhusplassen`.
/// Lowercase.
const FINNISH_STREET_ENDS: &[&str] = &[
    "aukio",
    "kaari",
    "katu",
    "kierto",
    "kuja",
    "käytävä",
    "linja",
    "piha",
    "polku",
    "puistikko",
    "raitti",
    "rinne",
    "tie",
    "tori",
    "väylä",
    "allén",
    "gata",
    "gatan",
    "gränd",
    "gången",
    "leden",
    "plats",
    "platsen",
    "stigen",
    "torg",
    "torget",
    "väg",
    "vägen",
    "alleen",
    "bakken",
    "gate",
    "gaten",
    "plass",
    "plassen",
    "stien",
    "vei",
    "veien",
    "veg",
    "vegen",
];

/// The last words of Estonian street names, for
/// [street_without_number]: `Rakvere mnt`, `Merivälja tee`, `Mäe
/// põik`, and `tn` or `tänav`, which OSM leaves out. Lowercase, without
/// a dot.
const ESTONIAN_STREET_WORDS: &[&str] = &[
    "allee", "maantee", "mnt", "plats", "puiestee", "pst", "põik", "ringtee", "tee", "tn", "tänav",
    "väljak",
];

/// A street without a house number, as Finnish, Estonian, Swedish and
/// Norwegian spiders give many: `Aittatie`, `Lapinlahden puistikko`,
/// `Rakvere mnt`, `Kasaajankatu, Lotila`, `Horsensgatan, 654 65
/// Karlstad`, `Hemnevegen`. The line has no digit up to its first comma,
/// and one to four words there, the last of which ends as Finnish,
/// Swedish or Norwegian street names do ([FINNISH_STREET_ENDS]) or is an Estonian
/// street word ([ESTONIAN_STREET_WORDS]), so that a shop or a mall,
/// such as `Asematunneli` or `Mall of Tripla`, doesn't pass.
pub(crate) fn street_without_number(line: &str) -> Option<&str> {
    let head = line.split(',').next()?.trim();
    let words: Vec<&str> = head.split_whitespace().collect();
    if !(1..=4).contains(&words.len()) || head.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let last = words.last()?.trim_end_matches('.').to_lowercase();
    let typed = FINNISH_STREET_ENDS.iter().any(|end| last.ends_with(end))
        || ESTONIAN_STREET_WORDS.contains(&last.as_str());
    typed.then_some(head)
}

/// The two halves of a line that joins two streets, or two names of
/// one street, with `/` or ` - `, up to its first comma, as slices of
/// `line`: `Utintie 88` and `Lennostontie 2` for `Utintie 88 /
/// Lennostontie 2`, `Tuottajantie` and `Yrittäjäntie 1`, `Vasavägen 1`
/// and `Vaasantie 1` for `Vasavägen 1 - Vaasantie 1`. A `/` between
/// two digits, as in `13/15`, joins house numbers instead. Each half
/// must have at least three letters, so that `c/o` doesn't pass.
pub(crate) fn two_streets(line: &str) -> Option<(&str, &str)> {
    let head = line.split(',').next()?;
    let cut = head
        .char_indices()
        .find(|&(i, c)| {
            let before = head[..i].trim_end().chars().next_back();
            let after = head[i + c.len_utf8()..].trim_start().chars().next();
            match c {
                '/' => {
                    !(before.is_some_and(|b| b.is_ascii_digit())
                        && after.is_some_and(|a| a.is_ascii_digit()))
                }
                '-' | '–' => {
                    head[..i].ends_with(' ') && head[i + c.len_utf8()..].starts_with(' ')
                }
                _ => false,
            }
        })
        .map(|(i, c)| (i, i + c.len_utf8()))?;
    let first = head[..cut.0].trim();
    let second = head[cut.1..].trim();
    let letters = |s: &str| s.chars().filter(|c| c.is_alphabetic()).count();
    (letters(first) >= 3 && letters(second) >= 3).then_some((first, second))
}

/// `street` without `tn` or `tänav` (*street*) at its end, which OSM
/// Estonia leaves out of street names: `Pikk` for `Pikk tn`, `Viru tn.`
/// or `PIKK TANAV`. `None` if `street` has no such word, or nothing
/// before it.
pub(crate) fn without_estonian_street_type(street: &str) -> Option<&str> {
    let street = street.trim_end();
    let (name, word) = street.rsplit_once(char::is_whitespace)?;
    let word = word.trim_end_matches('.').to_lowercase();
    let name = name.trim_end();
    (matches!(word.as_str(), "tn" | "tänav" | "tanav") && !name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_finnish_apartment() {
        assert_eq!(
            finnish_apartment("Pengerkatu 11 A 2"),
            Some(("Pengerkatu", "11", "A 2"))
        );
        assert_eq!(
            finnish_apartment("Asematie 6 as 4"),
            Some(("Asematie", "6", "as 4"))
        );
        assert_eq!(
            finnish_apartment("Kauppakatu 4-6 as 1"),
            Some(("Kauppakatu", "4-6", "as 1"))
        );
        assert_eq!(
            finnish_apartment("Syväyksenkatu 18b A 1"),
            Some(("Syväyksenkatu", "18b", "A 1"))
        );
        assert_eq!(
            finnish_apartment("Vistantie 22 as 4a"),
            Some(("Vistantie", "22", "as 4a"))
        );
        assert_eq!(
            finnish_apartment("Kyrkobyvägen 59 bst 1"),
            Some(("Kyrkobyvägen", "59", "bst 1"))
        );
        assert_eq!(
            finnish_apartment("Kansankatu 3 LH 3, 00100 Helsinki"),
            Some(("Kansankatu", "3", "LH 3"))
        );
        assert_eq!(
            finnish_apartment("Vanha Kaarelantie 31 B 12"),
            Some(("Vanha Kaarelantie", "31", "B 12"))
        );
        assert_eq!(
            finnish_apartment("Jyrkkälänkatu 2 Å 549"),
            Some(("Jyrkkälänkatu", "2", "Å 549"))
        );
        // No apartment, or no house number before it.
        assert_eq!(finnish_apartment("Pengerkatu 11 A"), None);
        assert_eq!(finnish_apartment("Pengerkatu 11"), None);
        assert_eq!(finnish_apartment("Suomenlinna C 6"), None);
        assert_eq!(finnish_apartment("Hämeenkatu 18 2. krs"), None);
        assert_eq!(finnish_apartment("Valtatie 6 kerros 2"), None);
        assert_eq!(finnish_apartment("Tie 4 12 A 2"), None);
    }

    #[test]
    fn test_street_without_number() {
        assert_eq!(street_without_number("Aittatie"), Some("Aittatie"));
        assert_eq!(
            street_without_number("Lapinlahden puistikko"),
            Some("Lapinlahden puistikko")
        );
        assert_eq!(
            street_without_number("Kasaajankatu, Lotila"),
            Some("Kasaajankatu")
        );
        assert_eq!(street_without_number("Storgatan"), Some("Storgatan"));
        assert_eq!(street_without_number("Rakvere mnt"), Some("Rakvere mnt"));
        assert_eq!(street_without_number("Küüni tänav"), Some("Küüni tänav"));
        assert_eq!(street_without_number("Asematunneli"), None);
        assert_eq!(street_without_number("Mall of Tripla"), None);
        assert_eq!(street_without_number("Aittatie 5"), None);
        assert_eq!(street_without_number("Viti tankla"), None);
        assert_eq!(street_without_number(""), None);
    }

    #[test]
    fn test_two_streets() {
        assert_eq!(
            two_streets("Utintie 88 / Lennostontie 2"),
            Some(("Utintie 88", "Lennostontie 2"))
        );
        assert_eq!(
            two_streets("Tuottajantie / Yrittäjäntie 1"),
            Some(("Tuottajantie", "Yrittäjäntie 1"))
        );
        assert_eq!(
            two_streets("Museigatan 8/Museokatu 8"),
            Some(("Museigatan 8", "Museokatu 8"))
        );
        assert_eq!(
            two_streets("Vasavägen 1 - Vaasantie 1, Vaasa"),
            Some(("Vasavägen 1", "Vaasantie 1"))
        );
        assert_eq!(
            two_streets("Narva mnt 112/Peetri 26B"),
            Some(("Narva mnt 112", "Peetri 26B"))
        );
        assert_eq!(two_streets("Pühavaimu 13/15"), None);
        assert_eq!(two_streets("Ranta-Kastellin tie 2-4 A"), None);
        assert_eq!(two_streets("c/o Santeri Oikarainen"), None);
        assert_eq!(two_streets("Hämeenkatu 18"), None);
    }

    #[test]
    fn test_without_estonian_street_type() {
        assert_eq!(without_estonian_street_type("Pikk tn"), Some("Pikk"));
        assert_eq!(without_estonian_street_type("Viru tn."), Some("Viru"));
        assert_eq!(without_estonian_street_type("Pae Tn."), Some("Pae"));
        assert_eq!(
            without_estonian_street_type("Soldina tänav"),
            Some("Soldina")
        );
        assert_eq!(
            without_estonian_street_type("TALLINNA TANAV"),
            Some("TALLINNA")
        );
        assert_eq!(
            without_estonian_street_type("F. Tuglase tn"),
            Some("F. Tuglase")
        );
        assert_eq!(without_estonian_street_type("Rakvere mnt"), None);
        assert_eq!(without_estonian_street_type("tn"), None);
        assert_eq!(without_estonian_street_type("Pikk"), None);
    }
}
