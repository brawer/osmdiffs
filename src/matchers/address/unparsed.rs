//! The parts of a one-line address that the splitting didn't use:
//! `2. OG` in `Hauptstrasse 5, 2. OG`, or `Ermita` in `Cnr Taft Avenue
//! & General Luna Ermita` once `Taft Avenue` and `General Luna` are
//! found. `conflate` writes them to `address.unparsed`, so that one can
//! count and show addresses that had more than we understood. See "What
//! we didn't parse" in `docs/notes/2026-12-11-address-formats.md`.

use std::collections::HashSet;
use std::sync::LazyLock;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// A part of a line that wasn't used, as a slice of the line and its
/// offsets in Unicode code points, so a webapp can highlight it in
/// `Array.from(line)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unparsed<'a> {
    pub(crate) text: &'a str,
    /// The first code point of `text` in the line.
    pub(crate) start: usize,
    /// The code point after `text` in the line.
    pub(crate) end: usize,
}

/// Words that only mark what the parts around them are: `No.` before
/// a house number, `S/N`, `Km`, `Cnr`, `&`, `Mah.`, `г.`. A part with
/// nothing but these and punctuation counts as understood. Lowercase,
/// without accents.
fn is_syntax_word(word: &str) -> bool {
    static WORDS: LazyLock<HashSet<String>> = LazyLock::new(|| {
        const OTHER: &[&str] = &["#", "-", "sin", "sem", "numero", "kms", "mahallesi"];
        let lists: &[&[&str]] = &[
            super::nonumber::NO_NUMBER_WORDS,
            super::milestone::KM_WORDS,
            super::milestone::CYRILLIC_KM_WORDS,
            super::milestone::CYRILLIC_ROAD_WORDS,
            super::milestone::CORNER_WORDS,
            super::corner::CORNER_TAIL_WORDS,
            super::corner::LEADING_CORNER_WORDS,
            super::corner::JOIN_WORDS,
            super::split::NUMBER_SIGNS,
            super::cyrillic::NUMBER_SIGNS,
            super::cyrillic::SETTLEMENT_WORDS,
            super::cyrillic::REGION_WORDS,
            super::cyrillic::COUNTRIES,
            super::turkish::MAHALLE_WORDS,
            OTHER,
        ];
        lists
            .iter()
            .flat_map(|list| list.iter())
            .map(|w| fold(w))
            .collect()
    });
    let folded = fold(word);
    WORDS.contains(&folded) || WORDS.contains(folded.trim_end_matches('.'))
}

/// Country names that end addresses, in lowercase: `South Africa`,
/// `Suisse`, `USA`. A part that is just one of these counts as
/// understood, since spiders give the country in `addr:country` as a
/// code that the line doesn't repeat.
const COUNTRY_NAMES: &[&str] = &[
    "argentina",
    "australia",
    "austria",
    "bangladesh",
    "belgie",
    "belgique",
    "belgium",
    "belgië",
    "bolivia",
    "bosnia and herzegovina",
    "brasil",
    "brazil",
    "bulgaria",
    "canada",
    "chile",
    "china",
    "colombia",
    "costa rica",
    "croatia",
    "cyprus",
    "czech republic",
    "czechia",
    "danmark",
    "denmark",
    "deutschland",
    "dominican republic",
    "ecuador",
    "eesti",
    "egypt",
    "el salvador",
    "espana",
    "españa",
    "estonia",
    "finland",
    "france",
    "gb",
    "germany",
    "ghana",
    "great britain",
    "greece",
    "guatemala",
    "honduras",
    "hong kong",
    "hrvatska",
    "hungary",
    "india",
    "indonesia",
    "ireland",
    "israel",
    "italia",
    "italy",
    "japan",
    "jordan",
    "kenya",
    "kuwait",
    "latvia",
    "latvija",
    "lietuva",
    "lithuania",
    "luxembourg",
    "magyarország",
    "malaysia",
    "malta",
    "maroc",
    "mexico",
    "morocco",
    "méxico",
    "nederland",
    "netherlands",
    "new zealand",
    "nigeria",
    "norge",
    "north macedonia",
    "norway",
    "oman",
    "pakistan",
    "panama",
    "panamá",
    "paraguay",
    "peru",
    "perú",
    "philippines",
    "pilipinas",
    "poland",
    "polska",
    "portugal",
    "puerto rico",
    "qatar",
    "república dominicana",
    "romania",
    "românia",
    "saudi arabia",
    "schweiz",
    "serbia",
    "singapore",
    "slovakia",
    "slovenia",
    "slovenija",
    "slovensko",
    "south africa",
    "south korea",
    "spain",
    "srbija",
    "sri lanka",
    "suisse",
    "suomi",
    "sverige",
    "svizzera",
    "sweden",
    "switzerland",
    "taiwan",
    "thailand",
    "tunisia",
    "tunisie",
    "turkey",
    "turkiye",
    "türkiye",
    "uae",
    "uk",
    "united arab emirates",
    "united kingdom",
    "united states",
    "united states of america",
    "uruguay",
    "us",
    "usa",
    "venezuela",
    "vietnam",
    "éire",
    "österreich",
    "česko",
    "ελλάδα",
];

/// Whether `part` is just the name of a country: `South Africa`,
/// `USA.`, `España`.
fn is_country(part: &str) -> bool {
    let part = part.trim_end_matches('.').to_lowercase();
    COUNTRY_NAMES.contains(&part.as_str())
}

/// `s` in lowercase, without accents.
fn fold(s: &str) -> String {
    s.nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Characters between the parts of an address.
fn is_separator(c: char) -> bool {
    matches!(c, ',' | ';' | '(' | ')' | '[' | ']' | '|')
}

/// Punctuation trimmed from both ends of a part. A trailing `.` stays,
/// since it ends abbreviations such as `Mah.`.
fn is_edge_punctuation(c: char) -> bool {
    matches!(
        c,
        ':' | '-' | '–' | '/' | '\\' | '"' | '\'' | '*' | '+' | '·'
    )
}

/// The parts of `line` outside the slices of `used` (which must be
/// slices of `line`; others are ignored) and outside any occurrence of
/// `known`, such as the feature's `addr:city` or `addr:postcode`.
/// Parts are split at commas, semicolons and brackets, and dropped if
/// [is_understood].
pub(crate) fn unparsed<'a>(line: &'a str, used: &[&str], known: &[&str]) -> Vec<Unparsed<'a>> {
    let mut masked = vec![false; line.len()];
    let base = line.as_ptr() as usize;
    for part in used {
        let at = (part.as_ptr() as usize).wrapping_sub(base);
        if at <= line.len() && at + part.len() <= line.len() {
            masked[at..at + part.len()].fill(true);
        }
    }
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    // Byte ranges of the unmasked runs between separators.
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut start: Option<usize> = None;
    for &(i, c) in &chars {
        if masked[i] || is_separator(c) {
            if let Some(s) = start.take() {
                runs.push((s, i));
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(s) = start {
        runs.push((s, line.len()));
    }
    let mut out = Vec::new();
    for (s, e) in runs {
        let run = &line[s..e];
        let lead = |c: char| c.is_whitespace() || c == '.' || is_edge_punctuation(c);
        let rest = run.trim_start_matches(lead);
        let trimmed = rest.trim_end_matches(|c: char| c.is_whitespace() || is_edge_punctuation(c));
        if !trimmed.chars().any(char::is_alphanumeric) {
            continue;
        }
        if is_understood(trimmed, known) {
            continue;
        }
        let from = s + (run.len() - rest.len());
        let to = from + trimmed.len();
        let start = line[..from].chars().count();
        out.push(Unparsed {
            text: &line[from..to],
            start,
            end: start + trimmed.chars().count(),
        });
    }
    out
}

/// Whether `part` has nothing but punctuation, [is_syntax_word]s and
/// values of `known`, or is the name of a country. `Evaton Mall` is
/// not understood with `addr:city=Evaton`, but `8001 Zürich` is with
/// `addr:postcode=8001` and `addr:city=Zürich`.
fn is_understood(part: &str, known: &[&str]) -> bool {
    if is_syntax_word(part) || is_country(part) {
        return true;
    }
    let chars: Vec<(usize, char)> = part.char_indices().collect();
    let mut masked = vec![false; part.len()];
    for value in known {
        mask_occurrences(&chars, part.len(), value.trim(), &mut masked);
    }
    let rest: String = chars
        .iter()
        .map(|&(i, c)| if masked[i] { ' ' } else { c })
        .collect();
    rest.split_whitespace()
        .map(|w| w.trim_matches(|c: char| c == ',' || c == ':'))
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .all(is_syntax_word)
}

/// Masks the bytes of each occurrence of `value` in the line of
/// `chars`, ignoring letter case, as whole words.
fn mask_occurrences(chars: &[(usize, char)], len: usize, value: &str, masked: &mut [bool]) {
    let wanted: Vec<char> = value.chars().flat_map(char::to_lowercase).collect();
    if wanted.is_empty() {
        return;
    }
    let lower: Vec<(usize, char)> = chars
        .iter()
        .flat_map(|&(i, c)| c.to_lowercase().map(move |l| (i, l)))
        .collect();
    let byte_at = |k: usize| lower.get(k).map_or(len, |(i, _)| *i);
    let mut k = 0;
    while k + wanted.len() <= lower.len() {
        let matches = lower[k..k + wanted.len()]
            .iter()
            .zip(&wanted)
            .all(|((_, a), b)| a == b);
        let before_ok = k == 0 || !lower[k - 1].1.is_alphanumeric();
        let after = k + wanted.len();
        let after_ok = after == lower.len() || !lower[after].1.is_alphanumeric();
        if matches && before_ok && after_ok {
            masked[byte_at(k)..byte_at(after)].fill(true);
            k = after;
        } else {
            k += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts<'a>(line: &'a str, used: &[&str], known: &[&str]) -> Vec<&'a str> {
        unparsed(line, used, known)
            .into_iter()
            .map(|u| u.text)
            .collect()
    }

    #[test]
    fn leftovers() {
        let line = "Hauptstrasse 5, 2. OG, 8001 Zürich";
        let used = [&line[0..12], &line[13..14]];
        assert_eq!(texts(line, &used, &["8001", "Zürich"]), ["2. OG"]);
        assert_eq!(texts(line, &used, &["8001", "ZÜRICH"]), ["2. OG"]);
        assert_eq!(texts(line, &used, &[]), ["2. OG", "8001 Zürich"]);
        assert_eq!(texts(line, &used, &["Zürich"]), ["2. OG", "8001 Zürich"]);
        let line = "Cnr Easton Rd & Golden Hwy, Shop 22, Evaton Mall";
        let used = [&line[4..13], &line[16..26]];
        assert_eq!(texts(line, &used, &["Evaton"]), ["Shop 22", "Evaton Mall"]);
        let line = "Hauptstrasse 5, 8001 Zürich, Suisse";
        let used = [&line[0..12], &line[13..14]];
        assert_eq!(texts(line, &used, &["8001", "Zürich"]), Vec::<&str>::new());
        assert_eq!(texts(line, &[line], &[]), Vec::<&str>::new());
    }

    #[test]
    fn syntax_words() {
        let line = "Calle Mayor S/N, Local 3";
        assert_eq!(texts(line, &[&line[0..11]], &[]), ["Local 3"]);
        let line = "Atatürk Cad. No:12 D:3";
        assert_eq!(texts(line, &[&line[0..13], &line[17..19]], &[]), ["D:3"]);
        let line = "Cnr Logan & Kessels Rds";
        assert_eq!(
            texts(line, &[&line[4..9], &line[12..]], &[]),
            Vec::<&str>::new()
        );
        let line = "Carretera A-7, Km 1148";
        assert_eq!(
            texts(line, &[&line[0..13], &line[18..]], &[]),
            Vec::<&str>::new()
        );
        let line = "г. Москва, ул. Тверская, д. 7";
        let street = line.find("ул.").unwrap();
        let used = [
            &line[street..street + "ул. Тверская".len()],
            &line[line.len() - 1..],
        ];
        assert_eq!(texts(line, &used, &["Москва"]), Vec::<&str>::new());
    }

    #[test]
    fn code_points() {
        let line = "Bahnhofstraße 1, Würth AG";
        let used = [&line[0..14], &line[15..16]];
        let found = unparsed(line, &used, &[]);
        assert_eq!(
            found,
            [Unparsed {
                text: "Würth AG",
                start: 17,
                end: 25
            }]
        );
        let chars: Vec<char> = line.chars().collect();
        assert_eq!(chars[17..25].iter().collect::<String>(), "Würth AG");
    }

    #[test]
    fn foreign_slices_are_ignored() {
        let line = String::from("Via Roma 1");
        assert_eq!(texts(&line, &["Via Roma 1"], &[]), ["Via Roma 1"]);
    }
}
