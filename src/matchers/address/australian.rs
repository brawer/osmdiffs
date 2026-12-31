//! One-line addresses in Australia that the general rules of
//! [super::split] don't take apart. See "Australia" in
//! `docs/notes/2026-12-11-address-formats.md`.
//!
//! Australian shops are mostly in shopping centres, and AllThePlaces
//! gives their shop, tenancy or kiosk first, often with the centre's
//! name: `Shop 1122, Westfield Shopping Centre 1151 Creek Rd`, `Shop
//! T40/533-555 High Street`, `Tenancy 1, 100 Miller Street`, `Kiosk
//! K118, Eastland Shopping Centre 171-175 Maroondah Highway`. A unit
//! and the house number are written with a slash: `Unit 7/24 Kent Way`,
//! `14a/32-40 Stockton Avenue`, `T1/ 18 John Oxley Drive`. And the
//! suburb, state and postcode follow the street, often without a comma:
//! `95 Murray St Gawler SA 5118 Australia`.

/// The street types of Australia, as OSM spells them out at the end of
/// a street's name, and the abbreviations that AllThePlaces uses for
/// them, lowercase and without a dot: the road types of Australia
/// Post's addressing standard (AS 4590) that OSM Australia's addresses
/// use. The street ends with one of these.
const STREET_TYPES: &[&str] = &[
    "alley",
    "approach",
    "app",
    "arcade",
    "av",
    "ave",
    "avenue",
    "bend",
    "blvd",
    "boulevard",
    "boulevarde",
    "bvd",
    "bypass",
    "broadway",
    "cct",
    "chase",
    "cir",
    "circle",
    "circuit",
    "cl",
    "close",
    "concourse",
    "court",
    "cr",
    "crt",
    "cres",
    "crescent",
    "crest",
    "ct",
    "deviation",
    "dr",
    "drive",
    "drv",
    "dve",
    "entrance",
    "esp",
    "esplanade",
    "fwy",
    "freeway",
    "gardens",
    "glade",
    "glen",
    "gr",
    "green",
    "grove",
    "gve",
    "highway",
    "hwy",
    "lane",
    "link",
    "ln",
    "loop",
    "mall",
    "mews",
    "motorway",
    "mwy",
    "outlook",
    "parade",
    "parkway",
    "pde",
    "pkwy",
    "pl",
    "place",
    "plaza",
    "promenade",
    "quay",
    "rd",
    "retreat",
    "ridge",
    "rise",
    "road",
    "row",
    "sq",
    "square",
    "st",
    "strand",
    "street",
    "tce",
    "terrace",
    "track",
    "vista",
    "walk",
    "way",
    "wy",
];

/// Words after a street type that are part of the street's name in
/// OSM: `Commercial Street West`, `Princes Highway East`.
const DIRECTIONS: &[&str] = &[
    "e", "east", "n", "north", "nth", "s", "south", "sth", "w", "west",
];

/// Words before a number that make it the number of a shop, unit or
/// lot, not of the building: `Shop 221 Sunshine Plaza`, `Lot 85
/// Deviation Road`. Lowercase, without a dot.
const UNIT_WORDS: &[&str] = &[
    "building",
    "bldg",
    "factory",
    "kiosk",
    "level",
    "lot",
    "lvl",
    "office",
    "sh",
    "shed",
    "shop",
    "shops",
    "site",
    "ste",
    "suite",
    "tenancy",
    "unit",
    "units",
    "warehouse",
];

/// Words that a street's name doesn't hold, ending the words before a
/// street type: `Cnr` in `Cnr Beach St`, `&` and `and` between two
/// streets, `at` and `near`.
const NOT_NAME_WORDS: &[&str] = &[
    "&", "and", "at", "c/-", "cnr", "corner", "near", "of", "off", "opposite", "via",
];

/// The states and territories of Australia, as addresses abbreviate
/// them, lowercase.
const STATES: &[&str] = &["act", "nsw", "nt", "qld", "sa", "tas", "vic", "wa"];

/// The most name words before a street type.
const MAX_NAME_WORDS: usize = 4;

/// One way of splitting an Australian line into a street and house
/// number, as [australian_splits] gives them. All are slices of the
/// line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AustralianSplit<'a> {
    pub(crate) street: &'a str,
    /// The house number as written: `151`, `32-40`, `40 to 42`. None
    /// for a street alone, or a street after a lot (`Lot 85 Deviation
    /// Road`).
    pub(crate) housenumber: Option<&'a str>,
    /// Other slices that the split understood: the state, the postcode
    /// and `Australia` after the street.
    pub(crate) understood: Vec<&'a str>,
}

/// A word of a line, with its byte offset, and whether a comma or
/// bracket comes before it.
#[derive(Clone, Copy, Debug)]
struct Word<'a> {
    at: usize,
    text: &'a str,
    after_break: bool,
}

/// The words of `line` with their byte offsets: runs of characters
/// other than whitespace, commas and brackets, which break the line
/// into parts.
fn words(line: &str) -> Vec<Word<'_>> {
    let mut out = Vec::new();
    let mut start = None;
    let mut after_break = true;
    let mut pending_break = true;
    for (i, c) in line.char_indices().chain([(line.len(), ' ')]) {
        let breaks = matches!(c, ',' | '(' | ')' | ';');
        if c.is_whitespace() || breaks {
            if let Some(s) = start.take() {
                out.push(Word {
                    at: s,
                    text: &line[s..i],
                    after_break,
                });
                pending_break = false;
            }
            if breaks {
                pending_break = true;
            }
        } else if start.is_none() {
            start = Some(i);
            after_break = pending_break;
        }
    }
    out
}

/// `word` in lowercase, without a dot at its end.
fn lower(word: &str) -> String {
    word.trim_end_matches('.').to_lowercase()
}

fn is_street_type(word: &str) -> bool {
    STREET_TYPES.contains(&lower(word).as_str())
}

/// Whether `word` is a house number: digits, maybe with a letter after
/// them (`54a`), or a range of these (`32-40`, `1–3`).
fn is_number(word: &str) -> bool {
    let one = |s: &str| {
        let core = s.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        !core.is_empty() && core.bytes().all(|b| b.is_ascii_digit()) && s.len() - core.len() <= 1
    };
    match word.split_once(['-', '–']) {
        Some((a, b)) => one(a) && one(b),
        None => one(word),
    }
}

/// Whether `word` is a unit before a slash: `7`, `14a`, `T1`, `G023Q`,
/// `MM1`, `SH`.
fn is_unit(word: &str) -> bool {
    !word.is_empty()
        && word.len() <= 8
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'&')
}

/// Whether `word` may be part of a street's name: letters, maybe with
/// an apostrophe, hyphen or dot (`O'Callaghans`, `Kingston-Beenleigh`,
/// `Mt.`), and no digit.
fn is_name_word(word: &str) -> bool {
    word.chars().any(char::is_alphabetic)
        && word
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, '\'' | '’' | '-' | '.'))
        && !NOT_NAME_WORDS.contains(&lower(word).as_str())
}

/// The house number that `words[i]` (and maybe the words after it)
/// give, as a slice of `line`, the index of the word after it, and
/// whether a unit came before it with a slash: `24` in `7/24`, `32-40`
/// in `14a/32-40`, `18` in `T1/ 18`, `634` in `1 / 634`, `40 to 42`,
/// `102 - 110`, `391 395`. None if `words[i]` gives no number.
fn number_at<'a>(line: &'a str, words: &[Word<'a>], i: usize) -> Option<(&'a str, usize, bool)> {
    let w = words[i];
    let text = w.text;
    let next = |k: usize| words.get(k).filter(|n| !n.after_break);
    // `1 / 634`
    if is_unit(text)
        && next(i + 1).is_some_and(|n| n.text == "/")
        && let Some(n) = next(i + 2)
        && is_number(n.text)
    {
        return Some((n.text, i + 3, true));
    }
    // `7/24`, `T1/ 18`
    let (offset, number) = match text.rsplit_once('/') {
        Some((unit, "")) if is_unit(unit) => {
            let n = next(i + 1)?;
            return is_number(n.text).then_some((n.text, i + 2, true));
        }
        Some((unit, number)) if is_unit(unit.split('/').next_back().unwrap_or(unit)) => {
            (text.len() - number.len(), number)
        }
        Some(_) => return None,
        None => (0, text),
    };
    if !is_number(number) {
        return None;
    }
    let start = w.at + offset;
    let slashed = offset > 0;
    let plain = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !slashed && !text.contains(['-', '–']) {
        // `40 to 42`, `102 - 110`
        if let (Some(sep), Some(end)) = (next(i + 1), next(i + 2))
            && matches!(lower(sep.text).as_str(), "to" | "-" | "–")
            && is_number(end.text)
            && !end.text.contains(['-', '–'])
        {
            return Some((&line[start..end.at + end.text.len()], i + 3, false));
        }
        // `391 395 Princes Highway`: two numbers of as many digits, the
        // second larger.
        if let Some(end) = next(i + 1)
            && plain(text)
            && plain(end.text)
            && end.text.len() == text.len()
            && end.text.parse::<u32>().ok() > text.parse::<u32>().ok()
        {
            return Some((&line[start..end.at + end.text.len()], i + 2, false));
        }
    }
    Some((&line[start..w.at + text.len()], i + 1, slashed))
}

/// The streets that start at `words[i]`, shortest first: the words up
/// to a street type, and up to a direction after it, as slices of
/// `line`, with the index of the word after each.
fn streets_at<'a>(line: &'a str, words: &[Word<'a>], i: usize) -> Vec<(&'a str, usize)> {
    let mut out = Vec::new();
    for end in i + 1..(i + 1 + MAX_NAME_WORDS).min(words.len()) {
        let w = words[end];
        if w.after_break || !is_name_word(words[end - 1].text) {
            break;
        }
        if !is_street_type(w.text) || !is_name_word(w.text) {
            continue;
        }
        let start = words[i].at;
        let street = &line[start..w.at + w.text.trim_end_matches('.').len()];
        // `Commercial St W`, `Princes Highway East`
        if let Some(d) = words.get(end + 1)
            && !d.after_break
            && DIRECTIONS.contains(&lower(d.text).as_str())
            && words.get(end + 2).is_none_or(|n| n.after_break)
        {
            out.push((&line[start..d.at + d.text.len()], end + 2));
        }
        out.push((street, end + 1));
    }
    // `The Strand`, `The Esplanade`: a type alone after `The`.
    if lower(words[i].text) == "the"
        && let Some(w) = words.get(i + 1)
        && !w.after_break
        && is_street_type(w.text)
        && out.is_empty()
    {
        out.push((&line[words[i].at..w.at + w.text.len()], i + 2));
    }
    out
}

/// The state, postcode and `Australia` among `words` from `from` on,
/// as slices of the line.
fn understood_tail<'a>(words: &[Word<'a>], from: usize) -> Vec<&'a str> {
    words[from.min(words.len())..]
        .iter()
        .filter(|w| {
            let l = lower(w.text);
            STATES.contains(&l.as_str())
                || matches!(l.as_str(), "australia" | "au")
                || (w.text.len() == 4 && w.text.bytes().all(|b| b.is_ascii_digit()))
        })
        .map(|w| w.text)
        .collect()
}

/// Adds `street` without a house number to `bare`, unless it is there.
fn push_bare<'a>(bare: &mut Vec<AustralianSplit<'a>>, street: &'a str) {
    if !bare.iter().any(|s| s.street == street) {
        bare.push(AustralianSplit {
            street,
            housenumber: None,
            understood: Vec::new(),
        });
    }
}

/// The ways that `line` may name a street and house number in
/// Australia, as the general rules don't take them apart, in the order
/// to try them. The lookup tries them once the general rules have
/// found nothing, and only in Australia:
///
/// - A house number and a street anywhere in the line, after a shop,
///   unit or shopping centre: `Shop 1122, Westfield Shopping Centre
///   1151 Creek Rd`, `Unit 7/24 Kent Way` (unit 7 at number 24), `Shop
///   T40/533-555 High Street`, `T1/ 18 John Oxley Drive`, `Shop 47/48
///   Port Central S/C 40 to 42 Horton Street`. The street ends with a
///   [STREET_TYPES] word, maybe followed by a direction (`Commercial St
///   W`), and other text may follow, as the suburb, state and postcode
///   in `95 Murray St Gawler SA 5118 Australia`.
/// - A street without a number, as a whole part of the line, or after a
///   lot: `Shop 39A, Benjamin Way`, `Turner Drive`, `Lot 85 Deviation
///   Road`. A lot number is no house number.
///
/// A number right after a shop, unit or level word ([UNIT_WORDS]), as
/// in `Shop 221 Sunshine Plaza` or `Tenancy 1, 100 Miller Street`, is
/// the unit's, not the building's.
pub(crate) fn australian_splits(line: &str) -> Vec<AustralianSplit<'_>> {
    let words = words(line);
    let mut numbered = Vec::new();
    // Streets alone: first those that are a whole part of the line,
    // then those after a shop or its number.
    let mut bare = Vec::new();
    let mut after_unit = Vec::new();
    for i in 0..words.len() {
        let after_unit_word = i > 0
            && !words[i].after_break
            && UNIT_WORDS.contains(&lower(words[i - 1].text).as_str());
        if let Some((number, next, slashed)) = number_at(line, &words, i)
            && next < words.len()
        {
            // `260A, Liverpool Rd`, `3/332-338, Centre Road`: the number
            // alone in its part, and the street in the next.
            let alone = words[i].after_break || slashed;
            if !words[next].after_break || alone {
                let unit_number = after_unit_word && !slashed;
                // `2/621-623`, without a unit word: the unit stays with
                // the number, for `addr:unit` (see
                // [australian_unit_number]).
                let number = if slashed && !after_unit_word && !words[i].text.ends_with('/') {
                    let end = number.as_ptr() as usize - line.as_ptr() as usize + number.len();
                    &line[words[i].at..end]
                } else {
                    number
                };
                for (street, after) in streets_at(line, &words, next) {
                    if unit_number || words[next].after_break && !alone {
                        // `Shop 100 Hamilton Road`, `Lot 85 Deviation
                        // Road`: the street, without the unit's number.
                        if !words[next].after_break {
                            push_bare(&mut after_unit, street);
                        }
                        continue;
                    }
                    numbered.push(AustralianSplit {
                        street,
                        housenumber: Some(number),
                        understood: understood_tail(&words, after),
                    });
                }
            }
        }
        // `Shop G157A Pascoe Vale Rd`, `T219 Syren St`: a shop's code,
        // then the street.
        let code = words[i].text;
        if code.starts_with(|c: char| c.is_ascii_alphabetic())
            && code.bytes().any(|b| b.is_ascii_digit())
            && is_unit(code)
            && words.get(i + 1).is_some_and(|w| !w.after_break)
        {
            for (street, _) in streets_at(line, &words, i + 1) {
                push_bare(&mut after_unit, street);
            }
        }
        // A whole part of the line: `Benjamin Way`.
        if words[i].after_break {
            for (street, after) in streets_at(line, &words, i) {
                if words.get(after).is_none_or(|w| w.after_break) {
                    push_bare(&mut bare, street);
                }
            }
        }
    }
    for split in after_unit {
        push_bare(&mut bare, split.street);
    }
    numbered.extend(bare);
    numbered
}

/// The house number `number` as OSM Australia writes it: a range
/// with a hyphen and no spaces (`40-42` for `40 to 42`, `102 - 110`
/// or `172–176`).
pub(crate) fn australian_house_number(number: &str) -> String {
    let parts: Vec<&str> = number
        .split(|c: char| c.is_whitespace() || c == '-' || c == '–')
        .filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case("to"))
        .collect();
    if parts.len() == 2 && parts.iter().all(|p| is_number(p)) {
        return format!("{}-{}", parts[0], parts[1]);
    }
    number.trim().to_string()
}

/// The unit and house number of `housenumber` if it gives a unit before
/// a slash, as Australian addresses write them: `4/70` is unit 4 at
/// number 70, `14a/32-40` unit 14a at numbers 32 to 40, `G023Q/28` unit
/// G023Q at number 28. OSM Australia gives the number alone in
/// `addr:housenumber`: of its 97,522 house numbers in the extract of
/// 2026-12-31, 5 have a slash.
///
/// Not two numbers of two digits or more, of as many digits and the
/// same parity, the second larger by at most 20, which are rather a
/// range: `163/165 Hampton Street`.
pub(crate) fn australian_unit_number(housenumber: &str) -> Option<(&str, &str)> {
    let (unit, number) = housenumber.rsplit_once('/')?;
    let (unit, number) = (unit.trim(), number.trim());
    let unit = unit.rsplit('/').next().unwrap_or(unit);
    if !(is_unit(unit) && unit.bytes().any(|b| b.is_ascii_digit()) && is_number(number)) {
        return None;
    }
    if let (Ok(a), Ok(b)) = (unit.parse::<u32>(), number.parse::<u32>())
        && unit.len() >= 2
        && unit.len() == number.len()
        && a % 2 == b % 2
        && a < b
        && b - a <= 20
    {
        return None;
    }
    Some((unit, number))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(line: &str) -> Option<(&str, Option<&str>)> {
        australian_splits(line)
            .into_iter()
            .next()
            .map(|s| (s.street, s.housenumber))
    }

    #[test]
    fn test_after_shop() {
        assert_eq!(
            first("Shop 1122, Westfield Shopping Centre 1151 Creek Rd"),
            Some(("Creek Rd", Some("1151")))
        );
        assert_eq!(
            first("Shop 3 Rose City Shopping World 81 Palmerin St"),
            Some(("Palmerin St", Some("81")))
        );
        assert_eq!(
            first("Tenancy 1, 100 Miller Street"),
            Some(("Miller Street", Some("100")))
        );
        assert_eq!(
            first(
                "Kiosk K118, Eastland Shopping Centre 171-175 Maroondah Highway, RINGWOOD VIC 3134"
            ),
            Some(("Maroondah Highway", Some("171-175")))
        );
        assert_eq!(
            first("Shop 47/48 Port Central S/C 40 to 42 Horton Street"),
            Some(("Horton Street", Some("40 to 42")))
        );
    }

    #[test]
    fn test_unit_slash() {
        assert_eq!(first("Unit 7/24 Kent Way"), Some(("Kent Way", Some("24"))));
        assert_eq!(
            first("Shop T40/533-555 High Street"),
            Some(("High Street", Some("533-555")))
        );
        assert_eq!(
            first("14a/32-40 Stockton Avenue"),
            Some(("Stockton Avenue", Some("14a/32-40")))
        );
        assert_eq!(
            first("T1/ 18 John Oxley Drive"),
            Some(("John Oxley Drive", Some("18")))
        );
        assert_eq!(
            first("Westfield Plenty Valley, MM1/415 McDonalds Rd, Mill Park VIC 3082"),
            Some(("McDonalds Rd", Some("MM1/415")))
        );
        assert_eq!(
            first("Shop 3A/385/379 Yaamba Road"),
            Some(("Yaamba Road", Some("379")))
        );
    }

    #[test]
    fn test_tail() {
        let split = &australian_splits("95 Murray St Gawler SA 5118 Australia")[0];
        assert_eq!(split.street, "Murray St");
        assert_eq!(split.housenumber, Some("95"));
        assert_eq!(split.understood, vec!["SA", "5118", "Australia"]);
        assert_eq!(
            first("1110 Chung Wah Terrace, Palmerston, NT, 830"),
            Some(("Chung Wah Terrace", Some("1110")))
        );
        assert_eq!(
            first("143 NEWMARKET ROAD TENANCY 1"),
            Some(("NEWMARKET ROAD", Some("143")))
        );
    }

    #[test]
    fn test_shortest_first() {
        let streets: Vec<_> = australian_splits("54a Marine Parade St Kilda Marina, ELWOOD")
            .into_iter()
            .map(|s| s.street)
            .collect();
        assert_eq!(streets[0], "Marine Parade");
        assert_eq!(
            first("23 St Quentin Ave"),
            Some(("St Quentin Ave", Some("23")))
        );
        assert_eq!(
            first("3 Commercial St W Mount Gambier SA 5290"),
            Some(("Commercial St", Some("3")))
        );
        assert_eq!(
            first("3 Commercial St W"),
            Some(("Commercial St W", Some("3")))
        );
        assert_eq!(
            first("221 The Esplanade"),
            Some(("The Esplanade", Some("221")))
        );
    }

    #[test]
    fn test_unit_number_is_no_house_number() {
        assert_eq!(
            first("Shop 221 Sunshine Plaza, Horton Parade"),
            Some(("Horton Parade", None))
        );
        assert_eq!(
            first("Lot 85 Deviation Road"),
            Some(("Deviation Road", None))
        );
        assert_eq!(
            first("Shop 39A, Benjamin Way"),
            Some(("Benjamin Way", None))
        );
        assert_eq!(first("Turner Drive"), Some(("Turner Drive", None)));
        assert_eq!(first("Shop 22 Narellan Town Centre"), None);
        assert_eq!(first("Cnr Beach St & Dandenong Rd"), None);
    }

    #[test]
    fn test_more_numbers() {
        assert_eq!(
            first("391 395 Princes Highway"),
            Some(("Princes Highway", Some("391 395")))
        );
        assert_eq!(
            first("Shop 1 / 634, Gympie Road"),
            Some(("Gympie Road", Some("634")))
        );
        assert_eq!(
            first("Shop 5, Level 3 Ashfield Mall, 260A, Liverpool Rd, Ashfield, NSW, 2131"),
            Some(("Liverpool Rd", Some("260A")))
        );
        assert_eq!(
            first("3/332-338, Centre Road"),
            Some(("Centre Road", Some("3/332-338")))
        );
        assert_eq!(
            first("Shop 100 Hamilton Road"),
            Some(("Hamilton Road", None))
        );
        assert_eq!(
            first("Shop G157A Pascoe Vale Rd"),
            Some(("Pascoe Vale Rd", None))
        );
        assert_eq!(first("T219 Syren St"), Some(("Syren St", None)));
        assert_eq!(first("2 Symonds Wy"), Some(("Symonds Wy", Some("2"))));
        // Not `Main Street`, a part of its own after a number that
        // isn't.
        assert_eq!(first("Shop 2, Main Street"), Some(("Main Street", None)));
    }

    #[test]
    fn test_house_number() {
        assert_eq!(australian_house_number("391 395"), "391-395");
        assert_eq!(australian_house_number("40 to 42"), "40-42");
        assert_eq!(australian_house_number("102 - 110"), "102-110");
        assert_eq!(australian_house_number("172–176"), "172-176");
        assert_eq!(australian_house_number("54a"), "54a");
    }

    #[test]
    fn test_unit_number() {
        assert_eq!(australian_unit_number("4/70"), Some(("4", "70")));
        assert_eq!(australian_unit_number("14a/32-40"), Some(("14a", "32-40")));
        assert_eq!(australian_unit_number("G023Q/28"), Some(("G023Q", "28")));
        assert_eq!(australian_unit_number("3A/385/379"), Some(("385", "379")));
        assert_eq!(australian_unit_number("70"), None);
        assert_eq!(australian_unit_number("163/165"), None);
        assert_eq!(australian_unit_number("12/25"), Some(("12", "25")));
        assert_eq!(australian_unit_number("1/7"), Some(("1", "7")));
        assert_eq!(australian_unit_number("1/2/3/"), None);
    }
}
