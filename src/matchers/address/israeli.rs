//! Addresses in Israel. Lines come in Hebrew (`רחוב הרצל 5`, `שד'
//! ירושלים 20`) and in Latin transliterations that spell the Hebrew in
//! many ways (`Sheinkin St 60` for OSM's `Shenkin`, `Jabotinski` and
//! `ZABUTINSKI ST.` for `Jabotinsky`, `HA-SATAT` for `HaSatat`). OSM
//! Israel names streets in Hebrew, mostly with a `name:en`, and
//! leaves out `רחוב` (street) but often keeps `שדרות` (boulevard) and
//! `דרך` (road), where addresses do as they please. See "Israel" in
//! `docs/notes/2026-12-11-address-formats.md`.

use super::SplitAddress;
use super::split_street_address;
use crate::matchers::street::match_key;

/// Hebrew street types at the start of a name, as [match_key] folds
/// them (`רח'` is `רח`), and the type each stands for.
const HEBREW_TYPES: &[(&str, &str)] = &[
    ("רחוב", "רחוב"),
    ("רח", "רחוב"),
    ("שדרות", "שדרות"),
    ("שדרת", "שדרות"),
    ("שדרה", "שדרות"),
    ("שד", "שדרות"),
    ("דרך", "דרך"),
    ("סמטת", "סמטה"),
    ("סמטה", "סמטה"),
    ("סמ", "סמטה"),
];

/// Street types of transliterated names, anywhere in the name, and
/// the Hebrew type each stands for: `Sderot`, `Blvd.` and `Ave` are
/// all `שדרות`, and `Derech` and `Road` are `דרך`.
const LATIN_TYPES: &[(&str, &str)] = &[
    ("st", "רחוב"),
    ("str", "רחוב"),
    ("street", "רחוב"),
    ("rehov", "רחוב"),
    ("rechov", "רחוב"),
    ("rh", "רחוב"),
    ("sderot", "שדרות"),
    ("sd", "שדרות"),
    ("blvd", "שדרות"),
    ("boulevard", "שדרות"),
    ("ave", "שדרות"),
    ("av", "שדרות"),
    ("avenue", "שדרות"),
    ("derech", "דרך"),
    ("derekh", "דרך"),
    ("drech", "דרך"),
    ("road", "דרך"),
    ("rd", "דרך"),
    ("simtat", "סמטה"),
    ("lane", "סמטה"),
];

/// A street name in Israel, folded so that the ways of writing it
/// compare equal; see [israeli_street].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IsraeliStreet {
    /// The street types the name gives, as [HEBREW_TYPES] and
    /// [LATIN_TYPES] write them, sorted.
    types: Vec<&'static str>,
    /// The other words, folded.
    words: Vec<String>,
    /// The other words, as [match_key] folds them, with single letters
    /// joined, and without an article in Hebrew, but with the vowel
    /// letters: for [IsraeliFit::Shortened] in Hebrew, where a single
    /// word without its vowels fits too many names.
    plain: Vec<String>,
    /// Whether the name is in Hebrew letters, rather than Latin ones.
    hebrew: bool,
}

/// How well two [IsraeliStreet]s fit; better fits compare greater.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum IsraeliFit {
    /// One name is the other's last words, without the first name or
    /// title of the person: `Jabotinsky` and `Zeev Jabotinsky`, `בן
    /// גוריון` and `דוד בן גוריון`.
    Shortened,
    /// The same words, but not the same street types: `הרצל` and
    /// `שדרות הרצל`.
    Untyped,
    /// The same words and street types: `שד' ירושלים` and `שדרות
    /// ירושלים`, `Derech HaRakevet` and `דרך הרכבת`'s `name:en`.
    Same,
}

/// The shortest of two names that [IsraeliFit::Shortened] may fit, in
/// folded letters, so that a single short word doesn't fit any name
/// that ends in it; one more when OSM's name is the shorter one.
const MIN_SHORTENED_CHARS: usize = 4;

impl IsraeliStreet {
    /// How `self`, as an address writes a street, fits `osm`, a name of
    /// a street in OSM, if at all. Only names in the same script fit.
    pub(crate) fn fit(&self, osm: &IsraeliStreet) -> Option<IsraeliFit> {
        if self.hebrew != osm.hebrew {
            return None;
        }
        if self.words.concat() == osm.words.concat() {
            return Some(if self.types == osm.types {
                IsraeliFit::Same
            } else {
                IsraeliFit::Untyped
            });
        }
        let (mine, theirs) = if self.hebrew {
            (&self.plain, &osm.plain)
        } else {
            (&self.words, &osm.words)
        };
        let (short, long) = if mine.len() < theirs.len() {
            (mine, theirs)
        } else {
            (theirs, mine)
        };
        let short = short.concat();
        // An address with more words than OSM's name may have a place
        // or a building before the street, as `Ramat HaSharon` before
        // `HaSharon`, so OSM's name must be longer then.
        let least = if mine.len() > theirs.len() {
            MIN_SHORTENED_CHARS + 1
        } else {
            MIN_SHORTENED_CHARS
        };
        if short.chars().count() >= least
            && long.len() > 1
            && (1..long.len()).any(|i| long[i..].concat() == short)
        {
            return Some(IsraeliFit::Shortened);
        }
        None
    }
}

/// Whether `word` is in Hebrew letters, possibly with digits.
fn is_hebrew(word: &str) -> bool {
    word.chars().any(|c| ('א'..='ת').contains(&c))
        && word
            .chars()
            .all(|c| ('א'..='ת').contains(&c) || c.is_ascii_digit())
}

/// `words` with each word of a single letter joined to the word before,
/// or the first to the word after, since [match_key] splits words at
/// the geresh and gershayim of `ז'בוטינסקי` and `קק"ל`, and at the
/// apostrophe of `Ze'ev`, which other spellings leave out.
fn join_single_letters(words: Vec<String>) -> Vec<String> {
    let is_letter =
        |w: &str| w.chars().count() == 1 && !w.starts_with(|c: char| c.is_ascii_digit());
    let mut out: Vec<String> = Vec::new();
    for word in words {
        match out.last_mut() {
            Some(last)
                if !last.starts_with(|c: char| c.is_ascii_digit())
                    && !word.starts_with(|c: char| c.is_ascii_digit())
                    && (is_letter(&word) || is_letter(last)) =>
            {
                last.push_str(&word)
            }
            _ => out.push(word),
        }
    }
    out
}

/// A Hebrew word, folded: without the article `ה` in front, and without
/// the letters `י` and `ו` after the first, which Hebrew writes or
/// leaves out as vowels (`התעשייה` and `התעשיה`, `דיזינגוף` and
/// `דיזנגוף`, `התקווה` and `התקוה`).
fn fold_hebrew(word: &str) -> String {
    let mut chars: Vec<char> = word.chars().collect();
    if chars.len() > 2 && chars[0] == 'ה' {
        chars.remove(0);
    }
    let mut out = String::with_capacity(word.len());
    for (i, c) in chars.into_iter().enumerate() {
        if i == 0 || !matches!(c, 'י' | 'ו') {
            out.push(c);
        }
    }
    out
}

/// A transliterated word, folded to its consonants, with the letters
/// that transliterate one Hebrew letter made one: `ch` and `kh` are
/// `h` (`Palmach`, `Palmakh`), `tz` and `ts` are `z` (`Tzahal`), `c`
/// and `q` are `k`, `w` is `v`, `ph` is `f`; an `ha` in front, the
/// article, is dropped (`HaRakevet`, `Harakevet`), and so is the `h`
/// of a final `ah` (`Yehudah`); doubled letters are one. What is left
/// is the first letter and the consonants after it: `Sheinkin` and
/// `Shenkin` are `shnkn`, `Jabotinski` and `Jabotinsky` are `jbtnsk`.
fn fold_latin(word: &str) -> String {
    let mut w = word.to_string();
    for (from, to) in [
        ("sch", "sh"),
        ("ch", "h"),
        ("kh", "h"),
        ("ck", "k"),
        ("q", "k"),
        ("ph", "f"),
        ("w", "v"),
        ("tz", "z"),
        ("ts", "z"),
        ("c", "k"),
    ] {
        w = w.replace(from, to);
    }
    if w.len() > 3
        && let Some(rest) = w.strip_prefix("ha")
    {
        w = rest.to_string();
    }
    if w.len() > 2 && w.ends_with("ah") {
        w.pop();
    }
    let mut out = String::with_capacity(w.len());
    for (i, c) in w.chars().enumerate() {
        if (i == 0 || !"aeiouy".contains(c)) && !out.ends_with(c) {
            out.push(c);
        }
    }
    out
}

/// `name` with `"e;` and `&quot;` as `"`: entities that a spider
/// left in its lines, or broke, as in `רשב"e;י` for `רשב"י`.
fn without_broken_quotes(name: &str) -> std::borrow::Cow<'_, str> {
    if name.contains("\"e;") || name.contains("&quot;") {
        name.replace("\"e;", "\"").replace("&quot;", "\"").into()
    } else {
        name.into()
    }
}

/// `name`, a street name in Israel in Hebrew or in Latin letters, in a
/// form that compares spellings of it as equal; see [IsraeliStreet].
/// Hebrew names lose the street type in front ([HEBREW_TYPES]), the
/// article and the vowel letters ([fold_hebrew]); Latin names lose
/// their street types anywhere ([LATIN_TYPES]) and an `Ha` before a
/// word, and keep their consonants ([fold_latin]). `None` for a name
/// in both scripts or in another, or with nothing but a street type.
///
/// A gershayim that a spider wrote as a broken HTML entity counts as
/// one: `התרנ"e;א` is `התרנ"א`, from a `&quote;` that lost its
/// start.
pub(crate) fn israeli_street(name: &str) -> Option<IsraeliStreet> {
    let name = without_broken_quotes(name);
    let folded = match_key(&name);
    let mut words: Vec<&str> = folded.split(' ').filter(|w| !w.is_empty()).collect();
    let mut types = Vec::new();
    let hebrew = if words
        .iter()
        .all(|w| is_hebrew(w) || w.bytes().all(|b| b.is_ascii_digit()))
    {
        while let Some(&(_, ty)) = words
            .first()
            .and_then(|w| HEBREW_TYPES.iter().find(|(t, _)| t == w))
        {
            types.push(ty);
            words.remove(0);
        }
        true
    } else if words.iter().all(|w| w.is_ascii()) {
        words.retain(|w| match LATIN_TYPES.iter().find(|(t, _)| t == w) {
            Some(&(_, ty)) => {
                types.push(ty);
                false
            }
            None => *w != "ha",
        });
        false
    } else {
        return None;
    };
    let words = join_single_letters(words.into_iter().map(str::to_string).collect());
    let plain: Vec<String> = words
        .iter()
        .map(|w| match w.strip_prefix('ה') {
            Some(rest) if hebrew && rest.chars().count() >= 2 => rest.to_string(),
            _ => w.clone(),
        })
        .collect();
    let words: Vec<String> = words
        .iter()
        .map(|w| {
            if hebrew {
                fold_hebrew(w)
            } else {
                fold_latin(w)
            }
        })
        .collect();
    if words.is_empty() || (hebrew && !words.iter().any(|w| is_hebrew(w))) {
        return None;
    }
    if !hebrew
        && !words
            .iter()
            .any(|w| w.starts_with(|c: char| c.is_ascii_alphabetic()))
    {
        return None;
    }
    types.sort_unstable();
    types.dedup();
    Some(IsraeliStreet {
        types,
        words,
        plain,
        hebrew,
    })
}

/// Whether `part`, a comma-separated part of a line, is a country, a
/// postcode, or a postcode and a town: `Israel`, `ישראל`, `4440514`,
/// `4440514 Kfar Saba`, `Kfar Saba 4440514`. Israeli postcodes have
/// seven digits, and five before 2013.
fn is_postcode_or_country(part: &str) -> bool {
    let lower = part.to_lowercase();
    if matches!(lower.as_str(), "israel" | "ישראל" | "il") {
        return true;
    }
    let is_postcode =
        |w: &str| (w.len() == 7 || w.len() == 5) && w.bytes().all(|b| b.is_ascii_digit());
    let words: Vec<&str> = part.split_whitespace().collect();
    match words.as_slice() {
        [] => false,
        [only] => is_postcode(only),
        [first, .., last] => {
            (is_postcode(first) && !last.starts_with(|c: char| c.is_ascii_digit()))
                || (is_postcode(last) && !first.starts_with(|c: char| c.is_ascii_digit()))
        }
    }
}

/// The street and house number of `part`, where the house number ends
/// in a Hebrew letter after a space, as in `הדקל 52 א'` and `הרצל 63
/// א`, which the general rules leave unsplit. The house number is
/// `52 א'`; [israeli_house_number] writes it as OSM does.
fn street_letter_number(part: &str) -> Option<(&str, &str)> {
    let trimmed = part.trim_end_matches(['\'', '׳', '`', '’']).trim_end();
    let (head, letter) = trimmed.rsplit_once(' ')?;
    let mut letters = letter.chars();
    if !letters.next().is_some_and(|c| ('א'..='ת').contains(&c)) || letters.next().is_some() {
        return None;
    }
    let (street, number) = head.trim_end().rsplit_once(' ')?;
    if street.trim().is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let start = street.len() + 1;
    Some((street.trim(), part[start..].trim()))
}

/// Whether `words`, before a number, say that the number is a road's
/// or a post box's, not a house number: `כביש 35`, `כביש מס' 71`,
/// `Route 90`, `Box 996`.
fn is_road_word(words: &str) -> bool {
    let key = match_key(words);
    let last = key.rsplit(' ').next().unwrap_or_default();
    matches!(
        last,
        "כביש" | "מס" | "route" | "road" | "highway" | "hwy" | "box" | "ד" | "no" | "כניסה" | "שער"
    ) || key.starts_with("כביש")
}

/// The street and house number of `part` when the house number stands
/// between the street and something else, as the town or a place:
/// `ז'בוטינסקי 137 בני ברק`, `Yoseftal 92 Bat-Yam`, `HaAvoda 23
/// Street`. The first number of only digits, perhaps with a Hebrew
/// letter (`4א`), with no digits before it; the street lookup then
/// tells whether what comes before is a street.
fn street_number_middle(part: &str) -> Option<(&str, &str)> {
    let mut at = 0;
    for word in part.split(' ') {
        let start = at;
        at += word.len() + 1;
        if word.is_empty() {
            continue;
        }
        let digits = word.trim_end_matches(|c: char| ('א'..='ת').contains(&c));
        let is_number = !digits.is_empty()
            && digits.bytes().all(|b| b.is_ascii_digit())
            && word.len() - digits.len() <= 'א'.len_utf8();
        if is_number {
            let street = part[..start].trim();
            let rest = part.get(at..).unwrap_or_default().trim();
            if street.is_empty()
                || rest.is_empty()
                || street.contains(|c: char| c.is_ascii_digit())
                || is_road_word(street)
            {
                return None;
            }
            return Some((street, word));
        }
        if word.contains(|c: char| c.is_ascii_digit()) {
            return None;
        }
    }
    None
}

/// What [israeli_street_part] makes of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IsraeliSplit<'a> {
    /// A street and a house number, as written in the line.
    Street(&'a str, &'a str),
    /// No street and house number, only a postcode, a town or a place.
    NoStreet,
}

/// The street and house number of an Israeli one-line address, where
/// the general rules of [split_street_address] get them wrong or find
/// none, as slices of `line`:
///
/// - A part of a postcode, a postcode and a town, or the country, is
///   left out: `Berel Kazanelson` and `14` for `14 Berel Kazanelson,
///   4440514 Kfar Saba, Israel`, which the general rules take for the
///   street `Kfar Saba` and the house number `4440514`.
/// - A house number with a Hebrew letter after a space: `הדקל` and `52
///   א'` for `הדקל 52 א'`.
/// - A house number between the street and the town: `ז'בוטינסקי` and
///   `137` for `ז'בוטינסקי 137 בני ברק`.
///
/// [IsraeliSplit::NoStreet] if the line has a postcode or the country,
/// but no other part is a street and a house number, as in `New Beer
/// Sheba, 8400711 Beer Sheba, Israel`; `None` if none of these apply,
/// so that the general rules decide.
pub(crate) fn israeli_street_part(line: &str) -> Option<IsraeliSplit<'_>> {
    let parts: Vec<&str> = line
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let kept: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|p| !is_postcode_or_country(p))
        .collect();
    let dropped = kept.len() < parts.len();
    for part in &kept {
        if let Some((street, housenumber)) = street_letter_number(part) {
            return Some(IsraeliSplit::Street(street, housenumber));
        }
        match split_street_address(part) {
            SplitAddress::Street {
                street,
                housenumber,
            } if dropped => return Some(IsraeliSplit::Street(street, housenumber)),
            SplitAddress::Street { .. } => return None,
            _ => {}
        }
        if let Some((street, housenumber)) = street_number_middle(part) {
            return Some(IsraeliSplit::Street(street, housenumber));
        }
    }
    // Only where the general rules would take the postcode for the
    // house number, so that corners such as `Weizmann/Reines,
    // Giv'atayim, Israel` are left to them.
    let postcode_number =
        |n: &str| (n.len() == 5 || n.len() == 7) && n.bytes().all(|b| b.is_ascii_digit());
    match split_street_address(line) {
        SplitAddress::Street { housenumber, .. } if dropped && postcode_number(housenumber) => {
            Some(IsraeliSplit::NoStreet)
        }
        _ => None,
    }
}

/// `housenumber` as OSM Israel writes a number with a letter, if it is
/// one: `52 א'`, `52א'`, `52-א` and `52 א` are `52א`.
pub(crate) fn israeli_house_number(housenumber: &str) -> Option<String> {
    let trimmed = housenumber.trim().trim_end_matches(['\'', '׳', '`', '’']);
    let letter = trimmed.chars().next_back()?;
    if !('א'..='ת').contains(&letter) {
        return None;
    }
    let number = trimmed[..trimmed.len() - letter.len_utf8()].trim_end_matches([' ', '-']);
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(format!("{number}{letter}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fit(written: &str, osm: &str) -> Option<IsraeliFit> {
        israeli_street(written)?.fit(&israeli_street(osm)?)
    }

    #[test]
    fn hebrew_streets() {
        use IsraeliFit::*;
        assert_eq!(fit("רחוב הרצל", "הרצל"), Some(Untyped));
        assert_eq!(fit("רח' שאול המלך", "שאול המלך"), Some(Untyped));
        assert_eq!(fit("שד' ירושלים", "שדרות ירושלים"), Some(Same));
        assert_eq!(fit("שד‘ יגאל אלון", "שדרות יגאל אלון"), Some(Same));
        assert_eq!(fit("יגאל אלון", "שדרות יגאל אלון"), Some(Untyped));
        assert_eq!(fit("זבוטינסקי", "ז'בוטינסקי"), Some(Same));
        assert_eq!(fit("התעשייה", "התעשיה"), Some(Same));
        assert_eq!(fit("התקווה", "התקוה"), Some(Same));
        assert_eq!(fit("האשל\"ג", "האשלג"), Some(Same));
        assert_eq!(fit("החיטה", "חיטה"), Some(Same));
        assert_eq!(fit("בילו", "ביל\"ו"), Some(Same));
        // A gershayim as a broken HTML entity.
        assert_eq!(fit("התרנ\"e;א", "התרנ\"א"), Some(Same));
        assert_eq!(fit("רשב&quot;י", "רשב\"י"), Some(Same));
        assert_eq!(
            fit("שדרות בן גוריון", "שדרות דוד בן גוריון"),
            Some(Shortened)
        );
        assert_eq!(fit("אחימאיר", "אבא אחימאיר"), Some(Shortened));
        // Afikim is no Ofakim, although both are `אפקם` without vowels.
        assert_eq!(fit("אפיקים", "נחל אופקים"), None);
        assert_eq!(fit("הרצל", "הנשיא"), None);
        // Too short to stand for a longer name.
        assert_eq!(fit("גן", "שער הגן"), None);
        // Different scripts.
        assert_eq!(fit("Herzl", "הרצל"), None);
    }

    #[test]
    fn latin_streets() {
        use IsraeliFit::*;
        assert_eq!(fit("Sheinkin St", "Shenkin"), Some(Untyped));
        assert_eq!(fit("Jabotinski St", "Jabotinsky"), Some(Untyped));
        assert_eq!(fit("HA-SATAT ST", "HaSatat"), Some(Untyped));
        assert_eq!(fit("Ha'Satat", "HaSatat"), Some(Same));
        assert_eq!(fit("Derech HaRakevet", "Derekh HaRakevet"), Some(Same));
        assert_eq!(fit("DERECH HARAKEVET", "Derekh HaRakevet"), Some(Same));
        assert_eq!(fit("Ha-Palmakh St", "HaPalmach"), Some(Untyped));
        assert_eq!(fit("Tzahal St.", "Tsahal"), Some(Untyped));
        assert_eq!(
            fit("David Tuviyahu Ave", "Sderot David Tuviyahu"),
            Some(Same)
        );
        assert_eq!(fit("Zeev Jabotinsky St", "Jabotinsky"), Some(Shortened));
        assert_eq!(fit("Ze'ev Jabotinsky", "Jabotinsky"), Some(Shortened));
        assert_eq!(fit("Kaplan", "Eliezer Kaplan"), Some(Shortened));
        // A town before a street that is its last word.
        assert_eq!(fit("RAMAT HASHARON", "HaSharon"), None);
        assert_eq!(fit("Herzl", "Hertsl"), Some(Same));
        assert_eq!(fit("Herzl", "Herzog"), None);
        assert_eq!(fit("Herzl", "Weizmann"), None);
    }

    #[test]
    fn no_street() {
        assert_eq!(israeli_street("רחוב"), None);
        assert_eq!(israeli_street("Street"), None);
        assert_eq!(israeli_street("אמות MAX - חיל הנדסה"), None);
    }

    #[test]
    fn street_parts() {
        assert_eq!(
            israeli_street_part("14 Berel Kazanelson, 4440514 Kfar Saba, Israel"),
            Some(IsraeliSplit::Street("Berel Kazanelson", "14"))
        );
        assert_eq!(
            israeli_street_part("72 Yoseftal st., 5950747 Bat Yam, Israel"),
            Some(IsraeliSplit::Street("Yoseftal st.", "72"))
        );
        assert_eq!(
            israeli_street_part("הדקל 52 א'"),
            Some(IsraeliSplit::Street("הדקל", "52 א'"))
        );
        assert_eq!(
            israeli_street_part("הרצל 63 א"),
            Some(IsraeliSplit::Street("הרצל", "63 א"))
        );
        assert_eq!(
            israeli_street_part("ז'בוטינסקי 137 בני ברק"),
            Some(IsraeliSplit::Street("ז'בוטינסקי", "137"))
        );
        assert_eq!(
            israeli_street_part("Yoseftal 92 Bat-Yam"),
            Some(IsraeliSplit::Street("Yoseftal", "92"))
        );
        assert_eq!(
            israeli_street_part("Agripas St 4, Jerusalem, 9430102"),
            Some(IsraeliSplit::Street("Agripas St", "4"))
        );
        // The general rules split these right.
        assert_eq!(israeli_street_part("הרצל 5"), None);
        assert_eq!(
            israeli_street_part("New Beer Sheba, 8400711 Beer Sheba, Israel"),
            Some(IsraeliSplit::NoStreet)
        );
        assert_eq!(
            israeli_street_part("Weizmann/Reines, Giv'atayim, Israel"),
            None
        );
        assert_eq!(israeli_street_part("התעשייה 65, ערד"), None);
        assert_eq!(israeli_street_part("צומת עין המפרץ"), None);
        assert_eq!(israeli_street_part("כביש 35 פלוגות 7"), None);
    }

    #[test]
    fn house_numbers() {
        assert_eq!(israeli_house_number("52 א'").as_deref(), Some("52א"));
        assert_eq!(israeli_house_number("52א'").as_deref(), Some("52א"));
        assert_eq!(israeli_house_number("52-ב").as_deref(), Some("52ב"));
        assert_eq!(israeli_house_number("52א").as_deref(), Some("52א"));
        assert_eq!(israeli_house_number("52"), None);
        assert_eq!(israeli_house_number("8/16"), None);
    }
}
