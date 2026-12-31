//! Addresses in Malaysia, Singapore, Brunei and Indonesia that the
//! general rules of [super::split] don't take apart. See "Malaysia,
//! Singapore and Indonesia" in `docs/notes/2026-12-11-address-formats.md`.
//!
//! Malaysian and Singaporean lines put the house number before the
//! street, often as a part of its own, and the unit, the building and
//! the neighbourhood (*taman*) before or after them: `No. 5, Jalan
//! Sejambak 14, Taman Bukit Dahlia, 81700, Johor`, `Lot G-01, Ground
//! Floor, Wisma Lim Foo Yong, 86, Jalan Raja Chulan, 50200 Kuala
//! Lumpur`, `Blk 26 Teck Whye Lane, #01-180`. Many streets in Malaysia
//! end in a number of their own (`Jalan Sejambak 14`, `Jalan SS 2/24`),
//! which the general rules take for the house number. Indonesian lines
//! put the number after the street, with `No.` (*nomor*) before it, and
//! go on with the neighbourhood (`RT.5/RW.1`), the village, the
//! district (`Kec.`) and the town: `Jl. Wijaya II No. 3, RT.5/RW.1,
//! Pulo, Kby. Baru, Kota Jakarta Selatan`. Many lines in all four
//! countries name a street and no number: `Jalan Sambu, Pandau Hilir,
//! Medan Timur, Kota Medan`.
//!
//! [malay_splits] gives the ways of reading such a line, for `conflate`
//! to try one by one until OSM has the street nearby, and
//! [same_malay_street] compares a street as a line names it with one
//! in OSM, through titles (`Jenderal`, `KH`, `Ir.`), initials (`A.
//! Yani`), and the spelling before 1972 (`Soekarno`).

use super::street::match_key;

/// Words that start a street in Malay and Indonesian: *jalan* (road),
/// *lorong* (lane), *gang* (alley), *persiaran* (drive), *lebuh*
/// (street), *lebuhraya* (highway), and their abbreviations, as
/// [street_word] folds them: lowercase, without a trailing dot.
const STREET_WORDS: &[&str] = &[
    "cangkat",
    "changkat",
    "gang",
    "gg",
    "halaman",
    "jalan",
    "jl",
    "jln",
    "laluan",
    "lebuh",
    "lebuhraya",
    "lengkok",
    "lingkaran",
    "lintang",
    "lorong",
    "lrg",
    "persiaran",
    "psn",
    "solok",
    "tingkat",
];

/// English street types, as Singapore and Malaysia write them, last
/// in the street or before its number: `Bishan St 13`, `Toh Yi Dr`.
/// Lowercase, without a trailing dot.
const ENGLISH_TYPES: &[&str] = &[
    "ave",
    "avenue",
    "blvd",
    "boulevard",
    "central",
    "cir",
    "circle",
    "close",
    "cres",
    "crescent",
    "dr",
    "drive",
    "gdns",
    "gardens",
    "grove",
    "hill",
    "lane",
    "link",
    "ln",
    "pl",
    "place",
    "rd",
    "ring",
    "rise",
    "road",
    "st",
    "street",
    "terrace",
    "view",
    "walk",
    "way",
];

/// Words before a house number: `No. 5`, `NO.1`, `Nomor 12`, and
/// Singapore's `Blk 26` (the block of a public housing estate, which
/// OSM Singapore tags as the house number). Lowercase, without a
/// trailing dot or colon.
const NUMBER_WORDS: &[&str] = &["blk", "block", "no", "nomor", "nombor", "nr"];

/// Words that end the street within a part of the line: Indonesia's
/// neighbourhood (`RT 03`, `RW 01`), kilometre (`KM 4`), plot
/// (`Kav. 26`), block (`Blok A`), district (`Kec.`), village
/// (`Kel.`, `Desa`), regency (`Kab.`) and town (`Kota`); `off`, which
/// names the road a street branches from (`Jalan Tara off Jalan
/// Tampoi`); the deck of a car park in Singapore (`187 Marsiling Road
/// Deck 3B`, as Shell writes it); and the country, as Singapore
/// spiders add it.
const END_WORDS: &[&str] = &[
    "blok",
    "deck",
    "desa",
    "kab",
    "kav",
    "kec",
    "kel",
    "km",
    "kota",
    "off",
    "rt",
    "rw",
    "singapore",
];

/// A part between the house number and the street that only gives the
/// floor: `Ground Floor`, `(Ground Floor)`, `GF`, `Level 1`.
fn is_floor_part(part: &str) -> bool {
    let lower = part
        .trim_matches(|c: char| c == '(' || c == ')' || c.is_whitespace())
        .to_lowercase();
    matches!(lower.as_str(), "gf" | "g/f" | "lg" | "ug")
        || lower.ends_with("floor")
        || ["level ", "lvl ", "aras ", "tingkat "]
            .iter()
            .any(|w| lower.starts_with(w))
}

/// `word` lowercased, without a trailing dot or colon.
fn fold(word: &str) -> String {
    word.trim_end_matches(['.', ':']).to_lowercase()
}

/// Whether `word` starts a street: one of [STREET_WORDS], or `Jl.`
/// joined to the name, as in `Jl.Gatot Subroto`.
fn street_word(word: &str) -> bool {
    let folded = fold(word);
    if STREET_WORDS.contains(&folded.as_str()) {
        return true;
    }
    let lower = word.to_lowercase();
    ["jl.", "jln."].iter().any(|p| {
        lower
            .strip_prefix(p)
            .and_then(|rest| rest.chars().next())
            .is_some_and(char::is_alphabetic)
    })
}

/// Whether `part` starts with a street word ([street_word]).
pub(crate) fn starts_with_street_word(part: &str) -> bool {
    part.split_whitespace().next().is_some_and(street_word)
}

/// Whether `street` has an English street type ([ENGLISH_TYPES]) as its
/// last word, or before a last word with a digit: `Toh Yi Dr`,
/// `Bishan St 13`, `Woodlands Ave 9`.
fn has_english_type(street: &str) -> bool {
    let words: Vec<&str> = street.split_whitespace().collect();
    let typed = |w: &str| ENGLISH_TYPES.contains(&fold(w).as_str());
    match words.as_slice() {
        [.., before, last] if last.chars().any(|c| c.is_ascii_digit()) => typed(before),
        [_, .., last] => typed(last),
        _ => false,
    }
}

/// The length in bytes of the house number at the start of `s`: a
/// number, a letter after it, and more numbers or letters after a dash
/// or slash (`5`, `3A`, `16G`, `95-G`, `49-B-G`, `612/620`), followed by
/// the end of `s`, a space, a comma or `(`. Not an ordinal (`1st`), not
/// a postcode (five digits or more without a letter), and not longer
/// than 12 bytes. 0 if `s` doesn't start with one.
fn house_number_len(s: &str) -> usize {
    let bytes = s.as_bytes();
    if !bytes.first().is_some_and(u8::is_ascii_digit) {
        return 0;
    }
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    let digits = i;
    // One letter after the number, but not `st`, `nd`, `rd` or `th`.
    if i < bytes.len()
        && bytes[i].is_ascii_alphabetic()
        && !bytes.get(i + 1).is_some_and(u8::is_ascii_alphanumeric)
    {
        i += 1;
    }
    while i + 1 < bytes.len()
        && matches!(bytes[i], b'-' | b'/')
        && bytes[i + 1].is_ascii_alphanumeric()
    {
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_alphanumeric() {
            i += 1;
        }
    }
    let ends = match bytes.get(i) {
        None => true,
        Some(b) => b.is_ascii_whitespace() || *b == b',' || *b == b'(',
    };
    let postcode = i == digits && digits >= 5;
    if !ends || postcode || i > 12 {
        return 0;
    }
    i
}

/// Words before the number of a land lot: `Lot 5211`, `PT 313` (*pajakan
/// tanah*), `PTD 66311`. Lowercase, without a trailing dot.
const LOT_WORDS: &[&str] = &["lot", "pt", "ptd"];

/// `s` without a land lot ([LOT_WORDS] and a number) at its start, and
/// the lot, as slices of `s`: `JALAN TUN FATIMAH` and `LOT 5211` for
/// `LOT 5211 JALAN TUN FATIMAH`. `s` and `None` if it doesn't start
/// with one.
fn strip_lot(s: &str) -> (Option<&str>, &str) {
    let mut words = word_offsets(s);
    let (Some((_, word)), Some((at, number))) = (words.next(), words.next()) else {
        return (None, s);
    };
    if !LOT_WORDS.contains(&fold(word).as_str()) || house_number_len(number) != number.len() {
        return (None, s);
    }
    let end = at + number.len();
    (Some(&s[..end]), s[end..].trim_start())
}

/// `s` without a number word ([NUMBER_WORDS]) at its start, and the
/// word, as slices of `s`: `5` and `No.` for `No. 5`, `70` and `No.`
/// for `No.70`. The word must be followed by a house number.
fn strip_number_word(s: &str) -> (Option<&str>, &str) {
    let end = s.find(|c: char| !c.is_alphabetic()).unwrap_or(s.len());
    if end == 0 || !NUMBER_WORDS.contains(&s[..end].to_lowercase().as_str()) {
        return (None, s);
    }
    let mut at = end;
    for c in s[end..].chars() {
        if c == '.' || c == ':' || c.is_whitespace() {
            at += c.len_utf8();
        } else {
            break;
        }
    }
    let rest = &s[at..];
    if at == end && !rest.is_empty() && !rest.starts_with(|c: char| c.is_ascii_digit()) {
        return (None, s);
    }
    if house_number_len(rest) == 0 {
        return (None, s);
    }
    (Some(s[..at].trim_end()), rest)
}

/// `street` up to the first of [END_WORDS], `#` (a unit, as
/// `#01-180`), or postcode (five or six digits), without the
/// punctuation at its end: `JL. VETERAN` for `JL. VETERAN RT. 21`,
/// `Teck Whye Lane` for `Teck Whye Lane #01-180`, `Jln Mawai` for `Jln
/// Mawai 81900 Kota Tinggi`. A slice of `street`.
fn cut_street(street: &str) -> &str {
    let mut end = street.len();
    if let Some(hash) = street.find('#') {
        end = hash;
    }
    let mut first = true;
    for (at, word) in word_offsets(&street[..end]) {
        if !first {
            let folded = fold(word);
            let digits = word.trim_end_matches([',', '.']);
            let postcode =
                (5..=6).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
            // `RT.5/RW.1`, `RT20`: the word, or the word and a number.
            let marker = END_WORDS.contains(&folded.as_str())
                || ["rt", "rw", "km", "kav"].iter().any(|w| {
                    folded.strip_prefix(w).is_some_and(|rest| {
                        rest.trim_start_matches('.')
                            .starts_with(|c: char| c.is_ascii_digit())
                    })
                });
            if marker || postcode {
                end = at;
                break;
            }
        }
        first = false;
    }
    street[..end]
        .trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '-' | '.' | '/'))
}

/// The words of `s` with their byte offsets.
fn word_offsets(s: &str) -> impl Iterator<Item = (usize, &str)> {
    s.split_whitespace()
        .map(move |w| (w.as_ptr() as usize - s.as_ptr() as usize, w))
}

/// The comma-separated parts of `line`, trimmed, as slices of it,
/// without the empty ones.
fn parts(line: &str) -> Vec<&str> {
    line.split(',')
        .map(|p| p.trim().trim_end_matches('.').trim_end())
        .filter(|p| !p.is_empty())
        .collect()
}

/// Whether `street` can be a street: it starts with a letter, has two
/// letters or more, and isn't a street word alone (`Jalan`).
fn plausible_street(street: &str) -> bool {
    street.starts_with(|c: char| c.is_alphabetic())
        && street.chars().filter(|c| c.is_alphabetic()).count() >= 2
        && !(street.split_whitespace().count() == 1
            && (STREET_WORDS.contains(&fold(street).as_str())
                || COUNTRIES.contains(&fold(street).as_str())))
}

/// The countries, as lines end with them: `..., 2011, Indonesia`.
const COUNTRIES: &[&str] = &["brunei", "indonesia", "malaysia", "singapore"];

/// One way of reading a line as a street and house number, as
/// [malay_splits] gives them. All are slices of the line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MalaySplit<'a> {
    pub(crate) street: &'a str,
    /// The house number as written, or `None` for a street alone.
    pub(crate) housenumber: Option<&'a str>,
    /// Other slices that the split understood: the `No.` of `No. 5`.
    pub(crate) understood: Vec<&'a str>,
}

/// The ways of reading `line`, an address in Malaysia, Singapore,
/// Brunei or Indonesia, as a street and house number, in the order to
/// try them. First those with a house number, part by part from the
/// left:
///
/// - a number, then the street, in one part: `No. 128 Jalan Suria 2`,
///   `Blk 26 Teck Whye Lane #01-180`, `2 JALAN TARA OFF JALAN TAMPOI`;
/// - a number as a part of its own, then the street in the next part,
///   or the one after a floor (`Ground Floor`): `No. 5, Jalan Sejambak
///   14`, `86, Jalan Raja Chulan`, `No 45, Ground Floor, Jalan Molek
///   3/10`, `Blk 354, Clementi Ave 2`;
/// - the street, then `No.` and the number, in one part: `Jl. Sunset
///   Road No. 99X`, `JL. VETERAN RT. 21 NO.393`;
/// - a street, then `No.` and the number in the next part: `Jl. Sunset
///   Road, No. 99X Kuta`.
///
/// Then a part that is a street alone: one that starts with a Malay
/// street word (`Jalan Sambu`, `JLN MERAK 2 PUCHONG`) or ends in an
/// English street type (`Bishan St 13`, `Toh Yi Dr`).
///
/// The street, in each, ends before a unit (`#01-180`), a postcode, the
/// country (`Singapore`), or a word of Indonesia's divisions (`RT`,
/// `Kec.`, `Kota`; see [END_WORDS]). The streets of Malaysia often end
/// in a number, which stays: `Jalan Sejambak 14`.
pub(crate) fn malay_splits<'a>(line: &'a str) -> Vec<MalaySplit<'a>> {
    let parts = parts(line);
    let mut splits = Vec::new();
    let mut push = |street: &'a str, housenumber: Option<&'a str>, understood: Vec<&'a str>| {
        let street = cut_street(street);
        if plausible_street(street) {
            let split = MalaySplit {
                street,
                housenumber,
                understood,
            };
            if !splits.contains(&split) {
                splits.push(split);
            }
        }
    };
    for (i, part) in parts.iter().copied().enumerate() {
        let (word, rest) = strip_number_word(part);
        let n = house_number_len(rest);
        if n > 0 {
            let number = &rest[..n];
            let after = rest[n..].trim_start();
            let understood: Vec<&str> = word.into_iter().collect();
            // `Jl. Sunset Road, No. 99X Kuta`
            if word.is_some_and(|w| !fold(w).starts_with("bl"))
                && i > 0
                && starts_with_street_word(parts[i - 1])
            {
                push(parts[i - 1], Some(number), understood.clone());
            }
            if !after.is_empty() && !after.starts_with('(') {
                // `No. 128 Jalan Suria 2`
                push(after, Some(number), understood.clone());
            } else {
                // `No. 5, Jalan Sejambak 14`, `No 45, Ground Floor, ...`
                let next = parts[i + 1..].iter().copied().find(|p| !is_floor_part(p));
                if let Some(next) = next {
                    push(next, Some(number), understood);
                }
            }
        }
        // `Jl. Sunset Road No. 99X`, `JL. VETERAN RT. 21 NO.393`
        for (at, _) in word_offsets(part).skip(1) {
            let (word, rest) = strip_number_word(&part[at..]);
            if let Some(word) = word
                && !fold(word).starts_with("bl")
            {
                let n = house_number_len(rest);
                push(&part[..at], Some(&rest[..n]), vec![word]);
                break;
            }
        }
    }
    for part in parts.iter().copied() {
        // `LOT 5211 JALAN TUN FATIMAH`, `PT 313 Jalan Pantai Kok`: a
        // land lot, which OSM doesn't take for the house number.
        let (lot, part) = strip_lot(part);
        let street = cut_street(part);
        if starts_with_street_word(street) || has_english_type(street) {
            push(part, None, lot.into_iter().collect());
        }
    }
    drop(push);
    splits
}

/// Titles and honorifics in the names of Indonesian and Malaysian
/// streets, which addresses and OSM give or leave out, write in full or
/// shorten: `Jl. A. Yani` and `Jalan Jenderal Ahmad Yani`, `Jl. KH
/// Wahid Hasyim` and `Jalan Wahid Hasyim`, `Jalan Tun Razak` and `Jalan
/// Tun Abdul Razak`. As [match_key] folds them.
const TITLES: &[&str] = &[
    "brigjen",
    "brigjend",
    "datin",
    "dato",
    "datok",
    "datuk",
    "dokter",
    "dr",
    "h",
    "haji",
    "hajah",
    "hj",
    "hjh",
    "ir",
    "insinyur",
    "jend",
    "jendral",
    "jenderal",
    "kapt",
    "kapten",
    "kh",
    "kiai",
    "kol",
    "kolonel",
    "laks",
    "laksamana",
    "letjen",
    "letjend",
    "letkol",
    "mayjen",
    "mayjend",
    "mayor",
    "prof",
    "profesor",
    "raden",
    "sri",
    "tan",
    "tuan",
    "tun",
    "tunku",
    "tengku",
];

/// The street words of [STREET_WORDS] in full, by their abbreviation.
fn full_street_word(word: &str) -> &str {
    match word {
        "jl" | "jln" => "jalan",
        "lrg" => "lorong",
        "gg" => "gang",
        "psn" => "persiaran",
        _ => word,
    }
}

/// `word`, a word of [match_key], in the spelling of 1972: `u` for the
/// Dutch `oe` (`Soekarno`, `Sukarno`), `j` for `dj` (`Djuanda`), `c`
/// for `tj` (`Tjilik Riwut`).
fn modern_spelling(word: &str) -> String {
    word.replace("oe", "u")
        .replace("dj", "j")
        .replace("tj", "c")
}

/// The key of a street in Malaysia, Singapore, Brunei or Indonesia for
/// [same_malay_street]: its [match_key] words, with single letters run
/// together (`m h thamrin` as `mh thamrin`), without titles ([TITLES])
/// and `raya` (*main*), in today's spelling ([modern_spelling]). The
/// street word in full (`jl` as `jalan`), if the name starts with one,
/// and the other words.
pub(crate) fn malay_key(name: &str) -> (Option<String>, Vec<String>) {
    let key = match_key(name);
    let mut words: Vec<String> = Vec::new();
    let mut joining = false;
    for word in key.split(' ').filter(|w| !w.is_empty()) {
        let letter = word.chars().count() == 1 && word.chars().all(char::is_alphabetic);
        match words.last_mut() {
            Some(last) if letter && joining => last.push_str(word),
            _ => words.push(word.to_string()),
        }
        joining = letter;
    }
    let street_word = match words.first() {
        Some(w) if STREET_WORDS.contains(&w.as_str()) => {
            Some(full_street_word(&words.remove(0)).to_string())
        }
        _ => None,
    };
    let words = words
        .into_iter()
        .filter(|w| !TITLES.contains(&w.as_str()) && w != "raya")
        .map(|w| modern_spelling(&w))
        .collect();
    (street_word, words)
}

/// Whether `word`, a word of [malay_key], may be initials: one letter,
/// or up to three without a vowel (`mh`, `hr`).
fn initials(word: &str) -> bool {
    let n = word.chars().count();
    word.chars().all(char::is_alphabetic)
        && (n == 1 || (n <= 3 && !word.chars().any(|c| "aeiou".contains(c))))
}

/// Whether `short`, the words of a street name, are `long` with some
/// words as initials ([initials]): each letter of such a word starts a
/// word of `long`, in order, or the word is in `long` as it is.
fn same_with_initials(short: &[String], long: &[String]) -> bool {
    let mut at = 0;
    for word in short {
        if long.get(at) == Some(word) {
            at += 1;
        } else if initials(word) {
            for c in word.chars() {
                if !long.get(at).is_some_and(|w| w.starts_with(c)) {
                    return false;
                }
                at += 1;
            }
        } else {
            return false;
        }
    }
    at == long.len()
}

/// Whether `written`, a street as an address in Malaysia, Singapore,
/// Brunei or Indonesia writes it, is `osm`, a street name in OSM, by
/// [malay_key]: the same street word, if both have one, and the same
/// other words, but that a word of one letter, or of initials run
/// together, may stand for words that start with them (`A. Yani` for
/// `Ahmad Yani`, `MH Thamrin` for `Muhammad Husni Thamrin`). The last
/// word must be the same on both sides and have three letters or
/// more, so that `Jalan 1` isn't `Jalan 1A`.
pub(crate) fn same_malay_street(written: &str, osm: &str) -> bool {
    let (w_type, w) = malay_key(written);
    let (o_type, o) = malay_key(osm);
    if let (Some(a), Some(b)) = (&w_type, &o_type)
        && a != b
    {
        return false;
    }
    match (w.last(), o.last()) {
        (Some(a), Some(b)) if a == b && a.chars().count() >= 3 => {}
        _ => return false,
    }
    w == o || same_with_initials(&w, &o) || same_with_initials(&o, &w)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(line: &str) -> Option<(&str, Option<&str>)> {
        malay_splits(line)
            .first()
            .map(|s| (s.street, s.housenumber))
    }

    fn all(line: &str) -> Vec<(&str, Option<&str>)> {
        malay_splits(line)
            .iter()
            .map(|s| (s.street, s.housenumber))
            .collect()
    }

    #[test]
    fn number_part_then_street() {
        assert_eq!(
            first("No. 5, Jalan Sejambak 14, Taman Bukit Dahlia, 81700, Johor"),
            Some(("Jalan Sejambak 14", Some("5")))
        );
        assert_eq!(
            first("170, JLN BUKIT BINTANG"),
            Some(("JLN BUKIT BINTANG", Some("170")))
        );
        assert_eq!(
            first("No.11, Jalan Selat Harimau 21, Taman Industri Jaya"),
            Some(("Jalan Selat Harimau 21", Some("11")))
        );
        assert_eq!(
            first("Blk 354, Clementi Ave 2, #01-183, Singapore 120354"),
            Some(("Clementi Ave 2", Some("354")))
        );
    }

    #[test]
    fn floor_between() {
        assert_eq!(
            first("No 45, Ground Floor, Jalan Molek 3/10, Taman Molek, 81100 Johor Bahru, Johor"),
            Some(("Jalan Molek 3/10", Some("45")))
        );
        assert_eq!(
            first("No 20 (GF), Jalan PU 7/2, Pusat Bandar Puchong Utama 47140 Puchong"),
            Some(("Jalan PU 7/2", Some("20")))
        );
    }

    #[test]
    fn number_part_later() {
        let line =
            "Lot G-01, Ground Floor, Wisma Lim Foo Yong, 86, Jalan Raja Chulan, 50200 Kuala Lumpur";
        assert!(all(line).contains(&("Jalan Raja Chulan", Some("86"))));
        let line = "Lot 3.59, Level 3, Pavilion Kuala Lumpur, No. 168, Jalan Bukit Bintang";
        assert!(all(line).contains(&("Jalan Bukit Bintang", Some("168"))));
    }

    #[test]
    fn number_then_street_in_one_part() {
        assert_eq!(
            first("No. 128 Jalan Suria 2, Taman Malim Jaya, Melaka"),
            Some(("Jalan Suria 2", Some("128")))
        );
        assert_eq!(
            first("Blk 26 Teck Whye Lane, #01-180 & #01-182"),
            Some(("Teck Whye Lane", Some("26")))
        );
        assert_eq!(
            first("BLK 871 WOODLANDS STREET 81 #01-292"),
            Some(("WOODLANDS STREET 81", Some("871")))
        );
        assert_eq!(
            first("2 JALAN TARA OFF JALAN TAMPOI"),
            Some(("JALAN TARA", Some("2")))
        );
        assert_eq!(
            first("31 Choa Chu Kang Way Singapore"),
            Some(("Choa Chu Kang Way", Some("31")))
        );
        assert_eq!(
            first("No 37, Jln Mawai Ground & First Floor 81900 Kota Tinggi"),
            Some(("Jln Mawai Ground & First Floor", Some("37")))
        );
    }

    #[test]
    fn indonesian_number_after_street() {
        assert_eq!(
            first("JL. VETERAN RT. 21 NO.393"),
            Some(("JL. VETERAN", Some("393")))
        );
        assert_eq!(
            first("JL. KH WAKHID HASYIM NO. 101 RT20 RW03"),
            Some(("JL. KH WAKHID HASYIM", Some("101")))
        );
        assert_eq!(
            first("Tamansari The Hive, Jl. Raya Bogor No. 12, Kramat Jati"),
            Some(("Jl. Raya Bogor", Some("12")))
        );
        assert_eq!(
            first("Jl. Sunset Road, No. 99X Kuta, Kec. Kuta"),
            Some(("Jl. Sunset Road", Some("99X")))
        );
        assert_eq!(
            first("JL DI PANJAITAN KM 09 NOMOR 12"),
            Some(("JL DI PANJAITAN", Some("12")))
        );
    }

    #[test]
    fn street_alone() {
        assert_eq!(
            first(
                "Jalan Sambu, Pandau Hilir, Medan Timur, Kota Medan, Sumatera Utara, 2011, Indonesia"
            ),
            Some(("Jalan Sambu", None))
        );
        assert_eq!(
            first("JLN MERAK 2 PUCHONG"),
            Some(("JLN MERAK 2 PUCHONG", None))
        );
        assert_eq!(first("Toh Yi Dr, Hdb"), Some(("Toh Yi Dr", None)));
        assert_eq!(first("BISHAN ST 13"), Some(("BISHAN ST 13", None)));
        assert_eq!(
            first("Jl. Moh. Toha, Pd. Cabe Udik, Kec. Pamulang, Banten 15314"),
            Some(("Jl. Moh. Toha", None))
        );
        assert_eq!(
            first("JL.Soekarno Hatta, Tangkerang Barat"),
            Some(("JL.Soekarno Hatta", None))
        );
    }

    #[test]
    fn not_a_street() {
        assert_eq!(first("Lot 900, Mukim 7, Permatang Rawa"), None);
        assert_eq!(first("Lot 27105, Jalan"), None);
        assert_eq!(first("DAMANSARA HEIGHTS"), None);
        assert_eq!(first("Joo Koon, Singapore"), None);
        assert_eq!(
            first("No 1st Floor, Jalan Ampang"),
            Some(("Jalan Ampang", None))
        );
    }

    #[test]
    fn lot_before_street() {
        let split = &malay_splits("LOT 5211 JALAN TUN FATIMAH")[0];
        assert_eq!(
            (split.street, split.housenumber),
            ("JALAN TUN FATIMAH", None)
        );
        assert_eq!(split.understood, vec!["LOT 5211"]);
        assert_eq!(
            first("PT 313 Jalan Pantai Kok, Teluk Nibung"),
            Some(("Jalan Pantai Kok", None))
        );
        assert_eq!(
            first("187 MARSILING ROAD DECK 3B"),
            Some(("MARSILING ROAD", Some("187")))
        );
    }

    #[test]
    fn same_streets() {
        assert!(same_malay_street(
            "JL. A. YANI",
            "Jalan Jenderal Ahmad Yani"
        ));
        assert!(same_malay_street(
            "Jl. Jend Sudirman",
            "Jalan Jenderal Sudirman"
        ));
        assert!(same_malay_street(
            "JL. KH WAKHID HASYIM",
            "Jalan K.H. Wakhid Hasyim"
        ));
        assert!(same_malay_street("Jl MH Thamrin", "Jalan M.H. Thamrin"));
        assert!(same_malay_street(
            "Jl. Raden Saleh",
            "Jalan Raden Saleh Raya"
        ));
        assert!(same_malay_street(
            "Jl. Soekarno Hatta",
            "Jalan Sukarno Hatta"
        ));
        assert!(same_malay_street(
            "Jl.brigjend sudiarto",
            "Jalan Brigjen Sudiarto"
        ));
        assert!(same_malay_street("Jln Tun Razak", "Jalan Tun Razak"));
        assert!(!same_malay_street("Jalan Ahmad Yani", "Jalan Ahmad"));
        assert!(!same_malay_street("Lorong Ahmad Yani", "Jalan Ahmad Yani"));
        assert!(!same_malay_street("Jalan 1", "Jalan 1A"));
        assert!(!same_malay_street("Jalan Merdeka", "Jalan Merdeka Baru"));
        assert!(!same_malay_street("Jalan B. Yani", "Jalan Ahmad Yani"));
    }

    #[test]
    fn house_numbers() {
        assert_eq!(house_number_len("95-G, x"), 4);
        assert_eq!(house_number_len("49-B-G"), 6);
        assert_eq!(house_number_len("3A Jalan"), 2);
        assert_eq!(house_number_len("612/620 Geylang"), 7);
        assert_eq!(house_number_len("1st Floor"), 0);
        assert_eq!(house_number_len("81700"), 0);
        assert_eq!(house_number_len("21(G)"), 2);
        assert_eq!(house_number_len("Jalan"), 0);
    }
}
