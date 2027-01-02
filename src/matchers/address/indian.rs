//! Streets in the one-line addresses of India, which mostly give no
//! house number, and put the street among a shop, a building, a
//! landmark, a locality and the town, in any order: `Ground Floor,
//! Navalgund Ron Road`, `Shop No. 1, Espee Tower, Dattapada Road,
//! Borivali East`, `485, Sri Krishna Complex, Amruthahalli Main Road,
//! Betrayanapura`. See "India" in `docs/notes/2026-12-11-address-formats.md`.
//!
//! Nigeria and Ghana write their addresses in much the same way, with
//! landmarks in the middle of a part and words such as `Along` in
//! front of the street: `Along Oron Road, Opposite Water Board, Uyo`,
//! `Kachia Road Opposite Deeper Life Church`, `Plot 206 Bende Street,
//! Port Harcourt`, `Spintex Road, Accra`. The same rules take them, in
//! the [Style::WestAfrican] style; see "Nigeria and Ghana" in the same
//! notes.

/// How a country writes its one-line addresses, for [landmark_streets]
/// and [landmark_localities].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Style {
    /// India: [STREET_WORDS] and [LANDMARK_WORDS].
    Indian,
    /// Nigeria and Ghana: [WEST_AFRICAN_STREET_WORDS] and
    /// [WEST_AFRICAN_LANDMARK_WORDS]. A landmark may also follow the
    /// street within its part (`Ojo Street Off Uwasota Road`), and so
    /// may a post office box (`Graphic Road PO Box KN 501`); `Along`
    /// and `On the` before the street are left out; and a plot number
    /// in front of it (`Plot 206 Bende Street`) is no house number,
    /// but doesn't hide the street.
    WestAfrican,
}

impl Style {
    fn street_words(self) -> &'static [&'static str] {
        match self {
            Style::Indian => STREET_WORDS,
            Style::WestAfrican => WEST_AFRICAN_STREET_WORDS,
        }
    }

    fn landmark_words(self) -> &'static [&'static str] {
        match self {
            Style::Indian => LANDMARK_WORDS,
            Style::WestAfrican => WEST_AFRICAN_LANDMARK_WORDS,
        }
    }

    fn is_street_word(self, word: &str) -> bool {
        self.street_words().contains(&word)
    }
}

/// The last words of Indian street names, lowercase and without a dot:
/// `Tilak Road`, `LBS Marg`, `Anna Salai`, `Gali No 9` is left out
/// since its number ends it. A locality, such as `Lohia Nagar`,
/// `Sector 43` or `Civil Lines`, never ends so, although OSM India has
/// many of them in `addr:street`. `Chowk` and `Circle` name a square or
/// a junction, and `Bazar` a market, so they aren't here either.
const STREET_WORDS: &[&str] = &[
    "avenue",
    "ave",
    "bypass",
    "cross",
    "expressway",
    "gali",
    "highway",
    "hwy",
    "lane",
    "ln",
    "main",
    "marg",
    "path",
    "rd",
    "road",
    "salai",
    "sarak",
    "sarani",
    "st",
    "street",
];

/// The last words of street names in Nigeria and Ghana, lowercase and
/// without a dot: `Bala Sokoto Way`, `Adjuma Crescent`, `Degema Close`,
/// `Tombia Str`, `Lekki-Epe Expressway`. Not `Main` and `Cross`, which
/// only Bengaluru uses so, and not `Estate`, `Junction` or
/// `Roundabout`, which name places along a road.
const WEST_AFRICAN_STREET_WORDS: &[&str] = &[
    "av",
    "ave",
    "avenue",
    "boulevard",
    "blvd",
    "bypass",
    "cl",
    "close",
    "cres",
    "crescent",
    "expressway",
    "highway",
    "hwy",
    "lane",
    "link",
    "ln",
    "loop",
    "rd",
    "road",
    "st",
    "str",
    "street",
    "way",
];

/// Words that start a landmark in Nigeria and Ghana, lowercase, as
/// [LANDMARK_WORDS] and also `By`, `After`, `Before`, `Btw`,
/// `Between`, `Inside` and `Within`: `By Union Bank Junction`, `After
/// Kpone police barrier`, `Btw Okhoro & Medical Stores Road`.
const WEST_AFRICAN_LANDMARK_WORDS: &[&str] = &[
    "above",
    "adj",
    "adjacent",
    "adjoining",
    "after",
    "before",
    "behind",
    "beside",
    "besides",
    "between",
    "btw",
    "by",
    "facing",
    "inside",
    "near",
    "next",
    "nr",
    "off",
    "opp",
    "opposite",
    "within",
];

/// Words that start a landmark that the place is near, opposite or
/// behind, lowercase: `Near Lazarus Hospital`, `Opp. Matunga Railway
/// Station`, `Off Sindhu Bhavan Road`. A street after them is not the
/// place's own.
const LANDMARK_WORDS: &[&str] = &[
    "above",
    "adj",
    "adjacent",
    "adjoining",
    "behind",
    "beside",
    "besides",
    "facing",
    "near",
    "next",
    "nr",
    "off",
    "opp",
    "opposite",
];

/// Words before a number that make it something other than a house
/// number, lowercase: `Shop No. 5`, `Plot No 44`, `Survey No 28/A`,
/// `Khasra No 707`, `Ward No 1`.
const NOT_HOUSE_WORDS: &[&str] = &[
    "block", "counter", "cts", "flat", "gat", "gut", "holding", "khasra", "khata", "khesra", "kh",
    "office", "plot", "s", "sector", "shop", "showroom", "sn", "sr", "survey", "sy", "unit",
    "ward",
];

/// A street that an Indian one-line address names, as slices of the
/// line, for [landmark_streets].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct IndianStreet<'a> {
    /// The street, as written: `Dattapada Road`, `16th Main`.
    pub(crate) street: &'a str,
    /// The house number, as written, if the line gives one with the
    /// street: `126` in `126 Senapati Bapat Marg`, `96/3` in `No
    /// 96/3, Bangalore Mysore Road`.
    pub(crate) housenumber: Option<&'a str>,
    /// Whether the street ends in `Main` or `Cross`, as Bengaluru
    /// writes its numbered roads (`16th Main`, `2nd Cross`), which OSM
    /// names `16th Main Road` and `2nd Cross Road`.
    pub(crate) needs_road: bool,
}

/// The streets that the one-line address `line`, written in `style`,
/// may name, in the order they come: each part between commas,
/// semicolons or `|` whose last word is a street word of the style
/// ([STREET_WORDS]), with a house number in front of it or alone in the
/// part before, and a postcode after it left out. Where the line gives
/// several numbers, as in `112, 113, Commercial Street`, the street
/// comes without one. Parts that start with a landmark word
/// ([LANDMARK_WORDS]) are skipped, since `Near Bus Stand Road` isn't
/// on that road. The caller takes the first that OSM has nearby.
pub(crate) fn landmark_streets(line: &str, style: Style) -> Vec<IndianStreet<'_>> {
    let parts: Vec<&str> = line
        .split([',', ';', '|'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let mut found = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        if starts_with_landmark(part, style) {
            continue;
        }
        let mut part = without_postcode(part);
        if style == Style::WestAfrican {
            part = without_tail(without_along(part));
        }
        let (housenumber, street) = match number_head(part) {
            Some((number, rest)) => (Some(number), rest),
            None if style == Style::WestAfrican => (None, without_plot(part)),
            None => (None, part),
        };
        let Some(last) = last_word(street) else {
            continue;
        };
        if !style.is_street_word(&last) || !has_name(street, style) {
            continue;
        }
        // `112, 113, Commercial Street` and `No 49, 50 Whites Road`
        // give several numbers, which we leave alone.
        let number_at = |back: usize| {
            i.checked_sub(back)
                .and_then(|j| bare_house_number(parts[j]))
        };
        let housenumber = match housenumber {
            Some(number) => number_at(1).is_none().then_some(number),
            None => number_at(1).filter(|_| number_at(2).is_none()),
        };
        found.push(IndianStreet {
            street,
            housenumber,
            needs_road: style == Style::Indian && (last == "main" || last == "cross"),
        });
    }
    found
}

/// `part` without `Along`, `Alongside` or `On the` in front, as Nigeria
/// and Ghana write a place on a road: `Oron Road` for `Along Oron
/// Road`, `NKAWKAW ROAD` for `ON THE NKAWKAW ROAD`.
fn without_along(part: &str) -> &str {
    for prefix in ["along ", "alongside ", "on the "] {
        if part.len() > prefix.len()
            && part.is_char_boundary(prefix.len())
            && part[..prefix.len()].eq_ignore_ascii_case(prefix)
        {
            return part[prefix.len()..].trim_start();
        }
    }
    part
}

/// `part` up to a landmark word ([WEST_AFRICAN_LANDMARK_WORDS]),
/// `Along`, or a post office box (`PO Box`, `P.O. Box`, `P. O. Box`,
/// `PMB`) after its first word: `Kachia Road` for `Kachia Road
/// Opposite Deeper Life Church`, `Ojo Street` for `Ojo Street Off
/// Uwasota Road`, `Graphic Road` for `Graphic Road PO Box KN 501`.
fn without_tail(part: &str) -> &str {
    let words: Vec<(usize, &str)> = part
        .split_whitespace()
        .map(|w| (w.as_ptr() as usize - part.as_ptr() as usize, w))
        .collect();
    for (i, &(at, word)) in words.iter().enumerate().skip(1) {
        let lower = word.trim_matches('.').to_lowercase();
        let next = words
            .get(i + 1)
            .map(|(_, w)| w.trim_matches('.').to_lowercase());
        let pobox = lower == "pmb"
            || lower.replace('.', "") == "po" && next.as_deref().is_some_and(|n| n == "box")
            || lower == "p" && next.as_deref() == Some("o")
            || lower == "p.o.box";
        if WEST_AFRICAN_LANDMARK_WORDS.contains(&lower.as_str()) || lower == "along" || pobox {
            return part[..at].trim_end();
        }
    }
    part
}

/// `part` without a plot number in front, as Nigeria writes it: `Bende
/// Street` for `Plot 206 Bende Street`, `CONSTITUTION AVENUE` for
/// `PLOT 388 CONSTITUTION AVENUE`. The plot is no house number.
fn without_plot(part: &str) -> &str {
    let mut words = part.splitn(3, char::is_whitespace);
    let (Some(word), Some(number), Some(rest)) = (words.next(), words.next(), words.next()) else {
        return part;
    };
    if !word.trim_end_matches('.').eq_ignore_ascii_case("plot")
        || !number.starts_with(|c: char| c.is_ascii_digit())
    {
        return part;
    }
    rest.trim_start()
}

/// Words that start an Indian village's name in a line, lowercase:
/// `Village Kuthipara`, `Vill. Rampur`, `VPO Bungal` (*village and post
/// office*). The name after them is the village.
const VILLAGE_WORDS: &[&str] = &["village", "vill", "vpo"];

/// The parts of the one-line address `line`, written in `style`, that
/// may name a locality, a suburb or a village, as slices of the line,
/// in the order they come: `Saket` in `IGNOU Road, Vishal Mega Mart,
/// Saket, Delhi`, `Kuthipara` in `Village Kuthipara, Post Office
/// Bagula`, `Airport City` in `Airport City, Accra, Ghana`. A part is
/// left out if it names a street ([landmark_streets]) or a landmark,
/// starts with a digit, a shop, plot or floor word, or `No`, ends in
/// `Block` (`C Block, Anna Nagar`), or has fewer than three letters. A
/// postcode at its end is dropped. The caller looks them up among
/// OSM's places nearby, which most of these parts, such as `Hdfc Bank
/// Ltd` or `Espee Tower`, aren't.
pub(crate) fn landmark_localities(line: &str, style: Style) -> Vec<&str> {
    line.split([',', ';', '|'])
        .map(str::trim)
        .filter(|p| !p.is_empty() && !starts_with_landmark(p, style))
        .map(without_postcode)
        .map(without_village_word)
        .filter(|part| {
            let letters = part.chars().filter(|c| c.is_alphabetic()).count();
            let first = part
                .split(|c: char| !c.is_alphanumeric())
                .find(|w| !w.is_empty())
                .unwrap_or("")
                .to_lowercase();
            letters >= 3
                && !part.starts_with(|c: char| c.is_ascii_digit() || c == '#')
                && !NOT_HOUSE_WORDS.contains(&first.as_str())
                && !matches!(first.as_str(), "no" | "ground" | "first" | "floor" | "gf")
                && !part.to_lowercase().contains("floor")
                && last_word(part).is_none_or(|w| !style.is_street_word(&w) && w != "block")
        })
        .collect()
}

/// `part` without a word for a village in front ([VILLAGE_WORDS]):
/// `Kuthipara` for `Village Kuthipara`, `Rampur` for `VILL.- RAMPUR`.
fn without_village_word(part: &str) -> &str {
    let word: String = part
        .chars()
        .take_while(|c| c.is_alphabetic())
        .collect::<String>()
        .to_lowercase();
    if !VILLAGE_WORDS.contains(&word.as_str()) {
        return part;
    }
    let rest = part[word.len()..].trim_start_matches(['.', '-', ':', ' ', '–']);
    if rest.is_empty() { part } else { rest }
}

/// Whether `housenumber`, as a split gave it from an Indian line, is
/// really the postcode, or a part of it: `682011` in `M.G.Road,
/// Ernakulam - 682011`, `678 092` or a postcode cut short, as some
/// spiders give it (`Palakkad - 67`). Indian house numbers never
/// follow a dash at the end of the line.
pub(crate) fn is_indian_postcode(line: &str, housenumber: &str) -> bool {
    let digits = housenumber.replace(' ', "");
    if digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    let line = line.trim_end().trim_end_matches('.');
    line.ends_with(housenumber)
        && housenumber.bytes().all(|b| b.is_ascii_digit())
        && line[..line.len() - housenumber.len()]
            .trim_end()
            .ends_with(['-', '–', ':'])
}

/// Whether `part` starts with a landmark word of `style`, such as
/// `Near`, `Opp.` or `B/H` (*behind*), or with `Close to`.
fn starts_with_landmark(part: &str, style: Style) -> bool {
    let lower = part.to_lowercase();
    if lower.starts_with("b/h ") || lower.starts_with("in front of ") {
        return true;
    }
    if style == Style::WestAfrican && lower.starts_with("close to ") {
        return true;
    }
    let first: String = lower.chars().take_while(|c| c.is_alphabetic()).collect();
    style.landmark_words().contains(&first.as_str())
}

/// `part` without a postcode at its end: `Kamarajar Salai` for
/// `Kamarajar Salai -625009`, `Rajpur Road` for `Rajpur Road 248001`.
fn without_postcode(part: &str) -> &str {
    let trimmed = part.trim_end_matches(['.', ' ']);
    let digits: Vec<(usize, char)> = trimmed
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_ascii_digit() || *c == ' ')
        .collect();
    let Some(&(start, _)) = digits.last() else {
        return part;
    };
    let number: String = trimmed[start..].chars().filter(|c| *c != ' ').collect();
    if number.len() != 6 {
        return part;
    }
    trimmed[..start].trim_end_matches(['-', '–', ' ', ':'])
}

/// The house number at the start of `part` and the rest, as slices of
/// it: `126` and `Senapati Bapat Marg` for `126 Senapati Bapat Marg`,
/// `14A` and `Netaji Subhash Chandra Bose Rd` for `No 14A, …`. An
/// ordinal (`16th Main`) or a width (`80 Feet Road`) is part of the
/// name, so neither gives a number.
fn number_head(part: &str) -> Option<(&str, &str)> {
    let rest = without_number_word(part);
    let end = rest.find(char::is_whitespace)?;
    let (number, name) = (&rest[..end], rest[end..].trim_start());
    if !is_house_number(number) {
        return None;
    }
    let next = name
        .split_whitespace()
        .next()?
        .trim_end_matches('.')
        .to_lowercase();
    if matches!(next.as_str(), "feet" | "ft" | "foot") {
        return None;
    }
    Some((number, name))
}

/// `part` when it is a house number alone, with `No.`, `Door No.` or
/// `#` in front or not: `485`, `No. 12`, `Door No 4/48`, `10-50-83`.
/// Not a shop or plot number (`Shop No. 1`), which starts with a word
/// of [NOT_HOUSE_WORDS].
fn bare_house_number(part: &str) -> Option<&str> {
    let number = without_number_word(part).trim();
    is_house_number(number).then_some(number)
}

/// `part` without `No.`, `No:`, `Door No.`, `D.No.`, `H.No.`, `New
/// No` or `#` at its start, if it has one. A word of
/// [NOT_HOUSE_WORDS] before `No` keeps it, so that the number isn't
/// taken.
fn without_number_word(part: &str) -> &str {
    let lower = part.to_ascii_lowercase();
    if let Some(rest) = part.strip_prefix('#') {
        return rest.trim_start();
    }
    let Some(at) = lower.find("no") else {
        return part;
    };
    let before = &lower[..at];
    let words: Vec<&str> = before
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|w| !w.is_empty())
        .collect();
    let allowed = |w: &&str| matches!(*w, "door" | "d" | "h" | "house" | "new");
    if !words.iter().all(allowed) || before.chars().any(|c| c.is_ascii_digit()) {
        return part;
    }
    let after = &part[at + 2..];
    // `No.`, `No:`, `No -`, `No` followed by a space or digit.
    let after = after.strip_prefix(['.', ':']).unwrap_or(after);
    let after = after.trim_start();
    let after = after
        .strip_prefix(['-', ':', '.'])
        .unwrap_or(after)
        .trim_start();
    if !after.starts_with(|c: char| c.is_ascii_alphanumeric()) || after.len() == part.len() {
        return part;
    }
    // `North Street` must not lose its `No`.
    if !part[at + 2..].starts_with(|c: char| !c.is_alphabetic()) {
        return part;
    }
    after
}

/// Whether `number` is written as an Indian house number: digits, with
/// letters, `/` and `-` among or after them (`485`, `55/2`, `102-B`,
/// `10-50-83`, `1/1268-A1`), or one or two letters and a dash before
/// them (`C-6`, `B-6/22`). Not an ordinal, such as `16th`, nor a
/// postcode of six digits.
fn is_house_number(number: &str) -> bool {
    let number = number.trim_end_matches(['.', ':']);
    let Some(first) = number.chars().next() else {
        return false;
    };
    if !number
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '/' || c == '-')
    {
        return false;
    }
    if first.is_ascii_alphabetic() {
        let letters = number.chars().take_while(char::is_ascii_alphabetic).count();
        return letters <= 2
            && number[letters..].starts_with('-')
            && number[letters + 1..].starts_with(|c: char| c.is_ascii_digit());
    }
    let lower = number.to_ascii_lowercase();
    let digits = lower.trim_start_matches(|c: char| c.is_ascii_digit());
    if matches!(digits, "st" | "nd" | "rd" | "th") {
        return false;
    }
    !(number.len() == 6 && number.bytes().all(|b| b.is_ascii_digit()))
}

/// The last word of `street`, lowercase, without dots: `road` for
/// `M.G.Road`, `rd` for `Lowther Rd.`.
fn last_word(street: &str) -> Option<String> {
    let word = street
        .rsplit(|c: char| !c.is_alphabetic())
        .find(|w| !w.is_empty())?;
    street
        .trim_end_matches(|c: char| !c.is_alphabetic())
        .ends_with(word)
        .then(|| word.to_lowercase())
}

/// Whether `street` has a name besides the street words of `style`, so
/// that `Road` or `Main Road` alone doesn't pass, and doesn't start
/// with a word for a shop or plot, as `Shop No 1 Main Road` does.
fn has_name(street: &str, style: Style) -> bool {
    let words: Vec<String> = street
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let Some(first) = words.first() else {
        return false;
    };
    !NOT_HOUSE_WORDS.contains(&first.as_str())
        && first != "no"
        && words.iter().any(|w| !style.is_street_word(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn indian_streets(line: &str) -> Vec<IndianStreet<'_>> {
        landmark_streets(line, Style::Indian)
    }

    fn indian_localities(line: &str) -> Vec<&str> {
        landmark_localities(line, Style::Indian)
    }

    fn streets(line: &str) -> Vec<(&str, Option<&str>)> {
        indian_streets(line)
            .into_iter()
            .map(|s| (s.street, s.housenumber))
            .collect()
    }

    #[test]
    fn test_indian_streets() {
        assert_eq!(
            streets("Ground Floor, Navalgund Ron Road"),
            [("Navalgund Ron Road", None)]
        );
        assert_eq!(
            streets("Shop No. 1, Espee Tower, Dattapada Road, Borivali East"),
            [("Dattapada Road", None)]
        );
        assert_eq!(
            streets("485, Sri Krishna Complex, Amruthahalli Main Road, Betrayanapura"),
            [("Amruthahalli Main Road", None)]
        );
        assert_eq!(
            streets("No 96/3, Bangalore Mysore Road"),
            [("Bangalore Mysore Road", Some("96/3"))]
        );
        assert_eq!(
            streets("Door No 4/48, Kumarapuram, Annur Road, Mettupalayam"),
            [("Annur Road", None)]
        );
        assert_eq!(
            streets("10-50-83, Waltair Main Road, Near Lazarus Hospital"),
            [("Waltair Main Road", Some("10-50-83"))]
        );
        assert_eq!(
            streets("HDFC Bank, 126 Senapati Bapat Marg, Opp. Matunga Railway Station"),
            [("Senapati Bapat Marg", Some("126"))]
        );
        assert_eq!(
            streets("KARTHIK COMPLEX, KAMARAJAR SALAI -625009"),
            [("KAMARAJAR SALAI", None)]
        );
        assert_eq!(
            streets("Cosmo Hotel, M.G.Road, Ernakulam - 682011"),
            [("M.G.Road", None)]
        );
        assert_eq!(
            streets("953, 16th Main, BTM, 2nd Stage"),
            [("16th Main", Some("953"))]
        );
        assert_eq!(
            streets("No. 13, 80 Feet Road, Koramangala"),
            [("80 Feet Road", Some("13"))]
        );
        assert_eq!(
            streets("#577, Link Road, Model Town"),
            [("Link Road", Some("577"))]
        );
        // Several numbers.
        assert_eq!(
            streets("112, 113, Commercial Street"),
            [("Commercial Street", None)]
        );
        assert_eq!(
            streets("Express Avenue Mall, NO 49, 50 WHITES ROAD, ROYAPETTAH"),
            [("WHITES ROAD", None)]
        );
    }

    #[test]
    fn test_indian_streets_skipped() {
        // Landmarks.
        assert_eq!(streets("Ground Floor, Near Bus Stand Road, Kollam"), []);
        assert_eq!(streets("Opp. Sindhu Bhavan Road, Thaltej"), []);
        assert_eq!(streets("B/H Station Road, Vapi"), []);
        assert_eq!(streets("Off Sindhu Bhavan Road, Thaltej"), []);
        // Localities and squares.
        assert_eq!(streets("C-6, Lohia Nagar"), []);
        assert_eq!(
            streets("Hdfc Bank Ltd, Karan Market, Indira Chowk, Jammu"),
            []
        );
        // No name before the street word.
        assert_eq!(streets("Ground Floor, Main Road, Kollam"), []);
        assert_eq!(streets("Shop No 1 Main Road"), []);
        // A shop or plot number is no house number.
        assert_eq!(
            streets("Shop No. 5, Porwal Road, Lohegaon"),
            [("Porwal Road", None)]
        );
        assert_eq!(
            streets("Plot No 44, Hadapsar Road"),
            [("Hadapsar Road", None)]
        );
        assert_eq!(
            streets("Survey No 28/A, Inner Ring Road, Attapur"),
            [("Inner Ring Road", None)]
        );
    }

    fn west_african(line: &str) -> Vec<(&str, Option<&str>)> {
        landmark_streets(line, Style::WestAfrican)
            .into_iter()
            .map(|s| (s.street, s.housenumber))
            .collect()
    }

    #[test]
    fn test_west_african_streets() {
        assert_eq!(
            west_african("Spintex Road, Accra, Ghana"),
            [("Spintex Road", None)]
        );
        assert_eq!(
            west_african("Along Oron Road, Opposite Water Board, IFA ATAI, UYO L.G.A."),
            [("Oron Road", None)]
        );
        assert_eq!(
            west_african("ON THE NKAWKAW ROAD"),
            [("NKAWKAW ROAD", None)]
        );
        assert_eq!(
            west_african("11B Kachia Road Opposite Deeper Life Church, Kaduna State"),
            [("Kachia Road", Some("11B"))]
        );
        assert_eq!(
            west_african("53 Ojo Street Off Uwasota Road, Benin City"),
            [("Ojo Street", Some("53"))]
        );
        assert_eq!(
            west_african("Graphic Road PO Box KN 501, Kaneshie"),
            [("Graphic Road", None)]
        );
        assert_eq!(
            west_african("Ground Floor, Opeibea House Liberation Road P.O. Box KIA 9031"),
            [("Opeibea House Liberation Road", None)]
        );
        assert_eq!(
            west_african("Plot 206 Bende Street, Port Harcourt"),
            [("Bende Street", None)]
        );
        assert_eq!(
            west_african("Plot 97B, Ahmadu Bello Way"),
            [("Ahmadu Bello Way", None)]
        );
        assert_eq!(
            west_african("#5 Freetown Street, Port Harcourt Township"),
            [("Freetown Street", Some("5"))]
        );
        assert_eq!(
            west_african("56, Seriki Aro Avenue, Box 6762"),
            [("Seriki Aro Avenue", Some("56"))]
        );
        assert_eq!(
            west_african("13 Abimbola Okulaja Cl, Lekki Phase I"),
            [("Abimbola Okulaja Cl", Some("13"))]
        );
        assert_eq!(
            west_african("Murtala Mohammed Express Way"),
            [("Murtala Mohammed Express Way", None)]
        );
        // Landmarks, in front or as a part of their own.
        assert_eq!(west_african("Off Lekki Express Way, Lekki"), []);
        assert_eq!(west_african("By Nike Lake Road, Enugu"), []);
        assert_eq!(west_african("Close to Gateway Street, Accra"), []);
        // `Main` and `Cross` end no street here.
        assert_eq!(west_african("Cross River, Calabar"), []);
    }

    #[test]
    fn test_west_african_localities() {
        assert_eq!(
            landmark_localities("Liberation Road, Airport City, Accra", Style::WestAfrican),
            ["Airport City", "Accra"]
        );
        assert_eq!(
            landmark_localities("Opposite Abidjan Hotel, DICHEMSO", Style::WestAfrican),
            ["DICHEMSO"]
        );
    }

    #[test]
    fn test_needs_road() {
        let found = indian_streets("953, 16th Main, BTM");
        assert!(found[0].needs_road);
        let found = indian_streets("Tilak Road, Ghatkopar East");
        assert!(!found[0].needs_road);
    }

    #[test]
    fn test_indian_localities() {
        assert_eq!(
            indian_localities("IGNOU Road, Vishal Mega Mart, Saket, Delhi"),
            ["Vishal Mega Mart", "Saket", "Delhi"]
        );
        assert_eq!(
            indian_localities("Village Kuthipara, Post Office Bagula, Police Station Hanskhali"),
            [
                "Kuthipara",
                "Post Office Bagula",
                "Police Station Hanskhali"
            ]
        );
        assert_eq!(indian_localities("C-6, Lohia Nagar"), ["Lohia Nagar"]);
        assert_eq!(
            indian_localities(
                "Shop No 2, 85, Ground Floor, Near Bus Stand, Okhla Phase II - 110020"
            ),
            ["Okhla Phase II"]
        );
        assert_eq!(
            indian_localities("VPO Bungal, Badhani Square"),
            ["Bungal", "Badhani Square"]
        );
        // A block of a colony, not the colony.
        assert_eq!(indian_localities("C Block, Anna Nagar"), ["Anna Nagar"]);
        assert_eq!(without_village_word("VILL.- RAMPUR"), "RAMPUR");
        assert_eq!(without_village_word("Villa Park"), "Villa Park");
    }

    #[test]
    fn test_is_indian_postcode() {
        assert!(is_indian_postcode("M.G.Road, Ernakulam - 682011", "682011"));
        assert!(is_indian_postcode(
            "Koramangala, Bangalore 560095",
            "560095"
        ));
        assert!(is_indian_postcode("Hospital Road, Palakkad - 67", "67"));
        assert!(!is_indian_postcode("No 28, Bukkathurai Road", "28"));
        assert!(!is_indian_postcode("Lavelle Road 55/2", "55/2"));
    }

    #[test]
    fn test_number_words() {
        assert_eq!(without_number_word("No. 12"), "12");
        assert_eq!(without_number_word("No:12"), "12");
        assert_eq!(without_number_word("No -315"), "315");
        assert_eq!(without_number_word("Door No. 196"), "196");
        assert_eq!(without_number_word("D.No. 2-17/1"), "2-17/1");
        assert_eq!(without_number_word("North Street"), "North Street");
        assert_eq!(without_number_word("Shop No. 1"), "Shop No. 1");
        assert_eq!(bare_house_number("Shop No. 1"), None);
        assert_eq!(bare_house_number("Plot No: 7"), None);
        assert_eq!(bare_house_number("B-6/22"), Some("B-6/22"));
        assert_eq!(bare_house_number("16th"), None);
        assert_eq!(bare_house_number("400076"), None);
    }
}
