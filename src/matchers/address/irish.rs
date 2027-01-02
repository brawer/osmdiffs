//! One-line addresses in Ireland that the general rules of
//! [super::split] don't take apart. See "Ireland" in
//! `docs/notes/2026-12-11-address-formats.md`.
//!
//! Most Irish addresses have no house number: a shop is on `Main
//! Street` of its town, a filling station on the `Dublin Road` out of
//! it. AllThePlaces gives them as comma-separated parts, often with the
//! business, a shopping centre, the townland, the town, the county and
//! the Eircode around the street: `LISTOWEL POST OFFICE, SUPERVALU
//! SHOPPING CENTRE, CONVENT STREET, LISTOWEL, CO. KERRY`, `Costa
//! Coffee, Lakelands Retail Park, Dublin Road, Cavan, Co. Cavan, H12
//! FW70`, `Tralee Road, Killarney, Kerry, V93 HNN1`. Where there is a
//! number, it comes before the street, maybe after a unit: `8 Lower
//! Castle Street`, `Unit 13 Opera Lane`.

/// The last words of Irish street names, lowercase, as OSM Ireland
/// spells them, and the abbreviations that AllThePlaces uses for them
/// without a dot. A part of the line that ends with one of these, or
/// with one of these and a [DIRECTIONS] word, is tried as a street
/// before the parts that don't.
const STREET_TYPES: &[&str] = &[
    "ave",
    "avenue",
    "bypass",
    "by-pass",
    "boulevard",
    "close",
    "court",
    "cres",
    "crescent",
    "ct",
    "dr",
    "drive",
    "estate",
    "gardens",
    "gdns",
    "green",
    "grove",
    "heights",
    "hill",
    "lane",
    "lawn",
    "lawns",
    "ln",
    "mall",
    "parade",
    "park",
    "pde",
    "pl",
    "place",
    "quay",
    "rd",
    "rise",
    "road",
    "row",
    "sq",
    "square",
    "st",
    "street",
    "tce",
    "terrace",
    "view",
    "walk",
    "way",
];

/// Words after a street's type that tell apart streets of one name:
/// `Leinster Street South`, `Baggot Street Upper`, as OSM Ireland
/// writes them, where AllThePlaces mostly puts them first (`South
/// Leinster Street`).
const DIRECTIONS: &[&str] = &[
    "east", "lower", "lwr", "middle", "north", "south", "upper", "upr", "west",
];

/// Words that make a street's name with the words after them, and
/// that [Rules::suffixes] doesn't cut off: `North Station Road`, `Old
/// Kent Road`, `St Mary Street`, `The Green Lane`.
const MODIFIERS: &[&str] = &[
    "east", "great", "high", "little", "lower", "lwr", "middle", "new", "north", "old", "saint",
    "south", "st", "the", "upper", "upr", "west",
];

/// Words that start the ends of sites' names, which [Rules::suffixes]
/// doesn't try as streets: `Retail Park`, `Shopping Centre`.
const SITE_WORDS: &[&str] = &[
    "business",
    "industrial",
    "leisure",
    "retail",
    "shopping",
    "trading",
];

/// Words that give a unit before its code: `Unit 4`, `Units 23-25`,
/// `Shop 2`. The number after them is the unit's, not the house's.
const UNIT_WORDS: &[&str] = &["block", "kiosk", "shop", "store", "suite", "unit", "units"];

/// What [irish_splits] finds in a line, as slices of it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct IrishSplit<'a> {
    /// The street: `Main Street`, `CONVENT STREET`, `Lower Castle
    /// Street`.
    pub(crate) street: &'a str,
    /// The house number before the street, if any: `8` for `8 Lower
    /// Castle Street`, but not `13` for `Unit 13 Opera Lane`.
    pub(crate) housenumber: Option<&'a str>,
    /// The parts of the line that need no tag: the county, the
    /// Eircode, the Dublin postal district and `Ireland`.
    pub(crate) understood: Vec<&'a str>,
}

/// The ways to read `line` as an Irish address, the likeliest first:
/// every part between commas (and every start of a part up to a street
/// type, as in `Gort Road Ennis`) that ends with a [STREET_TYPES] word,
/// with the house number before it, if any; then the same without a
/// type (`Cois Cairn`, `KILCRUTTIN`), except for the county, the
/// Eircode and the like. Whether the street exists is up to the
/// caller's lookup.
pub(crate) fn irish_splits(line: &str) -> Vec<IrishSplit<'_>> {
    splits_by(line, &IRISH)
}

/// What sets apart the addresses of one country for [splits_by].
pub(super) struct Rules {
    /// Whether a part between commas needs no tag: a county, a
    /// postcode, the country.
    pub(super) understood: fn(&str) -> bool,
    /// Whether a part names a place whose street may not be the one
    /// it's on, and isn't tried as a street: `BRIDGE STREET POST
    /// OFFICE`.
    pub(super) skipped: fn(&str) -> bool,
    /// Last words of street names besides [STREET_TYPES], lowercase.
    pub(super) street_types: &'static [&'static str],
    /// Whether to try, once all else has been tried, the ends of a part
    /// from a word on that end with a street type: `Lombard Street` of
    /// `Tannery Retail Park Lombard Street`.
    pub(super) suffixes: bool,
}

const IRISH: Rules = Rules {
    understood: is_understood,
    skipped: is_office_name,
    street_types: &[],
    suffixes: false,
};

/// The ways to read `line` under `rules`, as [irish_splits] gives them
/// for Ireland.
pub(super) fn splits_by<'a>(line: &'a str, rules: &Rules) -> Vec<IrishSplit<'a>> {
    let is_understood = rules.understood;
    let is_street_type =
        |w: &str| is_street_type(w) || rules.street_types.contains(&lower(w).trim_end_matches('.'));
    let parts: Vec<&str> = line
        .split([',', ';'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let understood: Vec<&str> = parts.iter().copied().filter(|p| is_understood(p)).collect();
    let mut typed = Vec::new();
    let mut prefixes = Vec::new();
    let mut untyped = Vec::new();
    let mut suffixes = Vec::new();
    // The last part that needs a tag is mostly the town: `Ennis` in
    // `CLONROADMORE POST OFFICE, CLONROAD MORE, ENNIS, CO. CLARE`.
    let town = parts
        .iter()
        .rposition(|p| !is_understood(p))
        .filter(|_| parts.iter().filter(|p| !is_understood(p)).count() >= 2);
    for (i, &part) in parts.iter().enumerate() {
        if is_understood(part) || (rules.skipped)(part) {
            continue;
        }
        let (number, rest) = strip_head(part);
        // `8, Main Street`: a number alone in its part, for the next.
        if rest.is_empty() {
            continue;
        }
        let number = number.or_else(|| {
            i.checked_sub(1)
                .map(|j| parts[j])
                .filter(|p| is_house_number(p))
        });
        let words: Vec<(usize, &str)> = word_spans(rest);
        let mut whole_typed = false;
        for (j, &(_, w)) in words.iter().enumerate() {
            if !is_street_type(w) {
                continue;
            }
            let mut end = j;
            // `Leinster Street Lower`
            if let Some(&(_, next)) = words.get(j + 1)
                && DIRECTIONS.contains(&lower(next).as_str())
            {
                end = j + 1;
            }
            // A street needs a name before its type: not `Road` alone.
            if j == 0 {
                continue;
            }
            let (at, last) = words[end];
            let street = rest[..at + last.len()].trim_end_matches('.');
            if end + 1 == words.len() {
                whole_typed = true;
                typed.push((street, number));
            } else {
                // `Gort Road Ennis`: the start of the part.
                prefixes.push((street, number));
            }
        }
        // `Tannery Retail Park Lombard Street`: `Lombard Street`, and
        // any other end of the part from its second word on.
        if rules.suffixes
            && let Some(&(_, last)) = words.last()
            && is_street_type(last)
        {
            for k in 1..words.len().saturating_sub(1) {
                // Not `Station Road` of `North Station Road`, nor `Mary
                // Street` of `St Mary Street`.
                // Nor `Shopping Park` of `Liverpool Shopping Park`.
                if !MODIFIERS.contains(&lower(words[k - 1].1).trim_end_matches('.'))
                    && !SITE_WORDS.contains(&lower(words[k].1).as_str())
                {
                    suffixes.push((&rest[words[k].0..], number));
                }
            }
        }
        // `The Square`, `The Mall`, `The Diamond`.
        if !whole_typed && words.len() == 2 && lower(words[0].1) == "the" {
            typed.push((rest, number));
            whole_typed = true;
        }
        if !whole_typed
            && town != Some(i)
            && words.len() <= 4
            && !(words.len() == 1 && is_street_type(words[0].1))
            && !rest.bytes().any(|b| b.is_ascii_digit())
        {
            untyped.push((rest, number));
        }
    }
    let mut splits = Vec::new();
    // Typed streets with a number, then without, then the starts of
    // parts up to a type, then untyped parts.
    let numbered = typed.iter().filter(|(_, n)| n.is_some());
    let bare = typed.iter().filter(|(_, n)| n.is_none());
    let numbered_prefixes = prefixes.iter().filter(|(_, n)| n.is_some());
    let bare_prefixes = prefixes.iter().filter(|(_, n)| n.is_none());
    for &(street, housenumber) in numbered
        .chain(bare)
        .chain(numbered_prefixes)
        .chain(bare_prefixes)
        .chain(suffixes.iter())
        .chain(untyped.iter())
    {
        if splits
            .iter()
            .any(|s: &IrishSplit| s.street == street && s.housenumber == housenumber)
        {
            continue;
        }
        splits.push(IrishSplit {
            street,
            housenumber,
            understood: understood.clone(),
        });
    }
    splits
}

/// `part` without a unit or a house number at its start: the house
/// number, if any, and the rest. `Unit 13 Opera Lane` is `(None, "Opera
/// Lane")`, `8 Lower Castle Street` is `(Some("8"), "Lower Castle
/// Street")`, `Units 1 + 2` is `(None, "")`.
pub(super) fn strip_head(part: &str) -> (Option<&str>, &str) {
    let mut rest = part.trim();
    let mut unit = false;
    while let Some((first, tail)) = split_first_word(rest)
        && UNIT_WORDS.contains(&lower(first).trim_end_matches('.'))
    {
        unit = true;
        rest = tail;
        // `Unit 4`, `Units 23-25`, `Unit 3 & 4`, `Units 1 + 2`.
        if let Some((code, tail)) = split_first_word(rest)
            && is_unit_code(code)
        {
            rest = tail;
            while let Some((join, tail)) = split_first_word(rest)
                && matches!(join, "&" | "+" | "and" | "-")
                && let Some((code, tail)) = split_first_word(tail)
                && is_unit_code(code)
            {
                rest = tail;
            }
        }
    }
    if !unit
        && let Some((first, tail)) = split_first_word(rest)
        && is_house_number(first)
        && !tail.is_empty()
    {
        return (Some(first), tail);
    }
    (None, rest)
}

/// Whether `part` names a post office or a delivery office, as An
/// Post gives them first: `BRIDGE STREET POST OFFICE`, `CLONAKILTY
/// DELIVERY SERVICE UNIT`. Its street may not be the one it's on.
pub(super) fn is_office_name(part: &str) -> bool {
    let l = lower(part);
    l.ends_with("post office")
        || l.ends_with("delivery service unit")
        || l.ends_with("garda station")
}

/// The first word of `s`, and the rest without leading spaces.
fn split_first_word(s: &str) -> Option<(&str, &str)> {
    let s = s.trim_start();
    if s.is_empty() {
        return None;
    }
    Some(match s.find(char::is_whitespace) {
        Some(i) => (&s[..i], s[i..].trim_start()),
        None => (s, ""),
    })
}

/// The words of `s` with their byte offsets.
fn word_spans(s: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in s.char_indices() {
        if c.is_whitespace() {
            if let Some(st) = start.take() {
                out.push((st, &s[st..i]));
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(st) = start {
        out.push((st, &s[st..]));
    }
    out
}

pub(super) fn lower(s: &str) -> String {
    s.to_lowercase()
}

/// Whether `word` is one of the [STREET_TYPES], maybe with a dot.
fn is_street_type(word: &str) -> bool {
    STREET_TYPES.contains(&lower(word).trim_end_matches('.'))
}

/// Whether `word` is a unit's code: `4`, `23-25`, `1b`, `K`, `T40`.
fn is_unit_code(word: &str) -> bool {
    let w = word.trim_end_matches([',', '.']);
    !w.is_empty()
        && w.len() <= 8
        && w.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '/' | '&' | '+'))
        && (w.bytes().any(|b| b.is_ascii_digit()) || w.len() == 1)
}

/// Whether `word` is an Irish house number: `8`, `21A`, `48-49`, `1/2`.
pub(super) fn is_house_number(word: &str) -> bool {
    let w = word.trim();
    let mut pieces = w.split(['-', '/']);
    let ok = |p: &str| {
        let digits = p.bytes().take_while(u8::is_ascii_digit).count();
        (1..=4).contains(&digits) && p.len() <= digits + 1
    };
    let n = w.split(['-', '/']).count();
    n <= 2 && pieces.all(ok)
}

/// Whether `part` needs no tag of its own here: an Eircode (`D02
/// Y062`, `H12 FW70`), a county (`Co. Cork`, `County Kerry`), a Dublin
/// postal district (`Dublin 15`, `D6W`), `Ireland`, `N/A`.
fn is_understood(part: &str) -> bool {
    let l = lower(part.trim());
    let l = l.trim_end_matches('.');
    if is_eircode(l)
        || matches!(
            l,
            "ireland" | "éire" | "eire" | "republic of ireland" | "n/a"
        )
    {
        return true;
    }
    if let Some(rest) = l
        .strip_prefix("co. ")
        .or_else(|| l.strip_prefix("co "))
        .or_else(|| l.strip_prefix("county "))
    {
        return !rest.is_empty() && !rest.bytes().any(|b| b.is_ascii_digit());
    }
    // `Dublin 15`, `Dublin 6W`, and with the Eircode after it.
    if let Some(rest) = l.strip_prefix("dublin ") {
        let mut words = rest.split_whitespace();
        let district = words.next().unwrap_or("");
        let after: Vec<&str> = words.collect();
        return is_house_number(district) && (after.is_empty() || is_eircode(&after.join(" ")));
    }
    false
}

/// Whether `s` is an Eircode, lowercase: a routing key (a letter and
/// two digits, or `d6w`) and a unique identifier of four letters and
/// digits, with or without a space between.
fn is_eircode(s: &str) -> bool {
    let c: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let b = c.as_bytes();
    b.len() == 7
        && b[0].is_ascii_alphabetic()
        && b[1].is_ascii_digit()
        && (b[2].is_ascii_digit() || b[2] == b'w')
        && b[3..].iter().all(u8::is_ascii_alphanumeric)
        && s.split_whitespace().count() <= 2
}

#[cfg(test)]
mod tests {
    use super::*;

    fn splits(line: &str) -> Vec<(&str, Option<&str>)> {
        irish_splits(line)
            .into_iter()
            .map(|s| (s.street, s.housenumber))
            .collect()
    }

    #[test]
    fn test_irish_splits() {
        assert_eq!(
            splits(
                "LISTOWEL POST OFFICE, SUPERVALU SHOPPING CENTRE, CONVENT STREET, LISTOWEL, CO. KERRY"
            )[0],
            ("CONVENT STREET", None)
        );
        assert_eq!(
            splits("Costa Coffee, Lakelands Retail Park, Dublin Road, Cavan, Co. Cavan, H12 FW70"),
            [
                ("Lakelands Retail Park", None),
                ("Dublin Road", None),
                ("Costa Coffee", None),
            ]
        );
        assert_eq!(
            splits("Bank of Ireland, 8 Lower Castle Street, Tralee, Co Kerry V92 XC66")[0],
            ("Lower Castle Street", Some("8"))
        );
        assert_eq!(
            splits("Unit 13 Opera Lane, Cork, T12 XH98")[0],
            ("Opera Lane", None)
        );
        assert_eq!(splits("Gort Road Ennis")[0], ("Gort Road", None));
        assert_eq!(splits("Galway Rd.")[0], ("Galway Rd", None));
        assert_eq!(
            splits("Bank of Ireland, The Diamond, Donegal, F94 RX06")[0],
            ("The Diamond", None)
        );
        assert_eq!(
            splits("Belmont, Gardiner Street Middle, Dublin, D01 Y3C7")[0],
            ("Gardiner Street Middle", None)
        );
        assert_eq!(splits("12, Main Street")[0], ("Main Street", Some("12")));
        assert_eq!(
            splits("Units 1 + 2, Leopardstown Shopping Centre, Ballyogan Avenue, Dublin, D18 E2N8")
                [0],
            ("Ballyogan Avenue", None)
        );
        // Untyped parts come after the typed ones.
        assert_eq!(
            splits("KILCRUTTIN, TULLAMORE, CO. OFFALY"),
            [("KILCRUTTIN", None)]
        );
        assert_eq!(splits("Road"), []);
        assert_eq!(
            splits("BRIDGE STREET POST OFFICE, MARY STREET, LIMERICK")[0],
            ("MARY STREET", None)
        );
        assert_eq!(
            splits("Units 1&2 Malahide Road, Coolock Village")[0],
            ("Malahide Road", None)
        );
        // A street before the town in one part comes after whole parts.
        assert_eq!(
            splits("Swords Road Santry, Magenta Crescent"),
            [
                ("Magenta Crescent", None),
                ("Swords Road", None),
                ("Swords Road Santry", None)
            ]
        );
    }

    #[test]
    fn test_understood() {
        let s = &irish_splits("Main Street, Ballymun, Dublin 9, D09 Y8X4, Ireland")[0];
        assert_eq!(s.understood, ["Dublin 9", "D09 Y8X4", "Ireland"]);
        assert!(is_understood("Co. Cork"));
        assert!(is_understood("D6W XY12"));
        assert!(is_understood("Dublin 6W"));
        assert!(!is_understood("Dublin Road"));
        assert!(!is_understood("Cork"));
    }
}
