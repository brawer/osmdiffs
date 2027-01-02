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
        const OTHER: &[&str] = &[
            "#",
            // Persian: `پلاک 12` (plaque, the house number), and the
            // start, end and middle of a street, `ابتدای خیابان ...`.
            "پلاک",
            "ابتدای",
            "انتهای",
            "اواسط",
            "-",
            "sin",
            "sem",
            "numero",
            // `n.º`, folded.
            "n.o",
            "kms",
            "mahallesi",
            // Before a postcode: `CEP 20765-000`, `C.P. 06600`.
            "cep",
            "cp",
            "c.p",
            // Before a barangay, in the Philippines: `Brgy. Poblacion`.
            "barangay",
            "bgy",
            "brgy",
        ];
        let lists: &[&[&str]] = &[
            super::nonumber::NO_NUMBER_WORDS,
            super::milestone::KM_WORDS,
            super::milestone::HUNGARIAN_KM_WORDS,
            super::milestone::HUNGARIAN_SIDE_WORDS,
            super::milestone::CYRILLIC_KM_WORDS,
            super::milestone::CYRILLIC_ROAD_WORDS,
            super::milestone::CORNER_WORDS,
            super::corner::CORNER_TAIL_WORDS,
            super::corner::LEADING_CORNER_WORDS,
            super::corner::JOIN_WORDS,
            super::split::NUMBER_SIGNS,
            super::parcel::PARCEL_WORDS,
            super::cyrillic::NUMBER_SIGNS,
            super::cyrillic::SETTLEMENT_WORDS,
            super::cyrillic::REGION_WORDS,
            super::georgian::SETTLEMENT_WORDS,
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
    "francia",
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
    matches!(c, ',' | ';' | '(' | ')' | '[' | ']' | '|' | '،' | '؛')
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
/// [is_understood]. `is_place` says whether some words of a part are
/// the name of a place around the feature, such as `Vereeniging`,
/// `Gauteng` or `SP`.
pub(crate) fn unparsed<'a>(
    line: &'a str,
    used: &[&str],
    known: &[&str],
    is_place: &mut dyn FnMut(&str) -> bool,
) -> Vec<Unparsed<'a>> {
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
        if is_understood(trimmed, known, is_place) {
            continue;
        }
        let to = s + (run.len() - rest.len()) + trimmed.len();
        // `Sector III` of `S/N Sector III`, once `Calle Mayor` is used.
        let trimmed = skip_syntax_words(trimmed);
        // `字山梨` of `静岡県袋井市字山梨`.
        let trimmed = skip_japanese_places(trimmed, known, is_place);
        let from = to - trimmed.len();
        let start = line[..from].chars().count();
        out.push(Unparsed {
            text: &line[from..to],
            start,
            end: start + trimmed.chars().count(),
        });
    }
    out
}

/// `part` without the [is_syntax_word]s at its start, if anything
/// else follows them: `Sector III` for `S/N Sector III`.
fn skip_syntax_words(part: &str) -> &str {
    let mut rest = part;
    while let Some((word, tail)) = rest.split_once(char::is_whitespace) {
        if !is_syntax_word(word) {
            break;
        }
        let tail = tail.trim_start();
        if tail.is_empty() {
            break;
        }
        rest = tail;
    }
    rest
}

/// The last characters of the names of Japan's prefectures, counties,
/// cities, wards, towns and villages: `静岡県`, `周智郡`, `袋井市`; and
/// of Taiwan's counties, districts, townships and villages: `彰化縣`,
/// `新店區`, `竹崎鄉`, `和美鎮`, `中平里`.
const JAPANESE_PLACE_ENDS: &str = "都道府県郡市区町村縣區鄉鎮里";

/// The most characters of a name that ends in one of
/// [JAPANESE_PLACE_ENDS]; `いちき串木野市` has 7.
const MAX_JAPANESE_PLACE_CHARS: usize = 10;

/// `part` without the names of places at its start that Japanese
/// addresses write one after the other, from the prefecture down:
/// nothing for `静岡県袋井市`, `字山梨` for `静岡県袋井市字山梨`. Each
/// must end in one of [JAPANESE_PLACE_ENDS], and be a value of `known`
/// or a place that `is_place` knows, so `袋井市` stays in Tokyo. A name
/// may hold such a character inside, as in `四日市市` or `京都府`, so
/// this tries all ways to cut them and takes the one that goes
/// furthest.
fn skip_japanese_places<'a>(
    part: &'a str,
    known: &[&str],
    is_place: &mut dyn FnMut(&str) -> bool,
) -> &'a str {
    // Ends of names found, which are also where the next can start.
    let mut starts = vec![0];
    let mut furthest = 0;
    while let Some(start) = starts.pop() {
        let rest = part[start..].trim_start();
        let start = part.len() - rest.len();
        for (i, c) in rest.char_indices().take(MAX_JAPANESE_PLACE_CHARS) {
            if c.is_whitespace() {
                break;
            }
            let end = i + c.len_utf8();
            if i == 0 || !JAPANESE_PLACE_ENDS.contains(c) || starts.contains(&(start + end)) {
                continue;
            }
            let name = &rest[..end];
            if known.iter().any(|k| k.trim() == name) || is_place(name) {
                starts.push(start + end);
                furthest = furthest.max(start + end);
            }
        }
    }
    part[furthest..].trim_start()
}

/// The most words that [is_understood] tries as one place name:
/// `Santa Cruz de la Sierra`, `Ростов-на-Дону` is one word.
const MAX_PLACE_WORDS: usize = 6;

/// Abbreviated words that end the name of a place, and the word that
/// OSM spells out: `Московская обл` is `Московская область`. In Latvia,
/// `Ogres nov.` is `Ogres novads` (municipality) and `Valles pag.` is
/// `Valles pagasts` (parish), which Latvijas Pasts writes after the
/// town; Virši writes them in English, as `Valles parish` and `Bauskas
/// district`.
const PLACE_WORDS: &[(&str, &str)] = &[
    ("обл", "область"),
    ("р-н", "район"),
    ("nov", "novads"),
    ("pag", "pagasts"),
    ("pagast", "pagasts"),
    ("parish", "pagasts"),
    ("district", "novads"),
];

/// The administrative districts of Riga (*priekšpilsēta*, suburb, and
/// *rajons*, district), which addresses in Riga write after the street
/// (`Gaiļezera iela 8, Vidzemes priekšpilsēta, Rīga`), and which OSM
/// has no boundaries for. Lowercase, without accents, as [fold] gives
/// them; a part that is one of these counts as understood.
const RIGA_DISTRICTS: &[&str] = &[
    "centra rajons",
    "kurzemes rajons",
    "ziemelu rajons",
    "latgales priekspilseta",
    "vidzemes priekspilseta",
    "zemgales priekspilseta",
    "latgale suburb",
    "vidzeme suburb",
    "zemgale suburb",
];

/// Abbreviated words that start the name of a place, and the word that
/// OSM spells out: Brazilian neighbourhoods (*bairros*) such as `Jd
/// Atlântico` for `Jardim Atlântico` or `Pq Paulistano`.
const PLACE_PREFIXES: &[(&str, &str)] = &[
    ("conj", "conjunto"),
    ("jd", "jardim"),
    ("jdm", "jardim"),
    ("pq", "parque"),
    ("res", "residencial"),
    ("vl", "vila"),
];

/// Whether `part` has nothing but punctuation, [is_syntax_word]s,
/// values of `known` and places that `is_place` knows, or is the name
/// of a country. `Evaton Mall` is not understood with
/// `addr:city=Evaton`, but `8001 Zürich` is with `addr:postcode=8001`
/// and `addr:city=Zürich`. Places are tried from the longest run of
/// words: `Rio de Janeiro RJ` is `Rio de Janeiro` and `RJ`.
fn is_understood(part: &str, known: &[&str], is_place: &mut dyn FnMut(&str) -> bool) -> bool {
    if is_syntax_word(part) || is_country(part) {
        return true;
    }
    if RIGA_DISTRICTS.contains(&fold(part.trim_end_matches([' ', '.'])).as_str()) {
        return true;
    }
    let chars: Vec<(usize, char)> = part.char_indices().collect();
    let mut masked = vec![false; part.len()];
    for value in known {
        mask_occurrences(&chars, part.len(), value.trim(), &mut masked);
    }
    // Each occurrence of a known value becomes one [KNOWN] word, so
    // that what qualifies it can follow it as it would a place: `Praha
    // 4` with `addr:state=Praha`.
    let mut rest = String::with_capacity(part.len());
    for &(i, c) in &chars {
        if !masked[i] {
            rest.push(c);
        } else if i == 0 || !masked[i - 1] {
            rest.push(' ');
            rest.push(KNOWN);
            rest.push(' ');
        }
    }
    // `São Paulo/SP` is `São`, `Paulo` and `SP`, but `S/N` stays.
    let words: Vec<&str> = rest
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| c == ',' || c == ':'))
        .flat_map(|w| {
            if is_syntax_word(w) {
                vec![w]
            } else {
                w.split('/').collect()
            }
        })
        .filter(|w| *w == KNOWN_WORD || w.chars().any(char::is_alphanumeric))
        .collect();
    let mut i = 0;
    'words: while i < words.len() {
        if words[i] == KNOWN_WORD {
            i = after_place(&words, i + 1);
            continue;
        }
        // A place name stops before a known value.
        let end = words[i..]
            .iter()
            .position(|w| *w == KNOWN_WORD)
            .map_or(words.len(), |k| i + k);
        for j in (i + 1..=end.min(i + MAX_PLACE_WORDS)).rev() {
            let span = words[i..j].join(" ");
            if is_place(&span) {
                i = after_place(&words, j);
                continue 'words;
            }
            if let Some((_, full)) = PLACE_PREFIXES
                .iter()
                .find(|(short, _)| *short == fold(words[i]).trim_end_matches('.'))
                && is_place(&format!("{full} {}", words[i + 1..j].join(" ")))
            {
                i = j;
                continue 'words;
            }
            // `Makati City`, `Davao City` for OSM's `Makati`, `Davao`.
            if j > i + 1 && fold(words[j - 1]) == "city" && is_place(&words[i..j - 1].join(" ")) {
                i = j;
                continue 'words;
            }
            let abbreviated = words.get(j).map(|w| fold(w)).and_then(|w| {
                let w = w.trim_end_matches('.');
                PLACE_WORDS.iter().find(|(short, _)| *short == w)
            });
            if let Some((_, full)) = abbreviated
                && is_place(&format!("{span} {full}"))
            {
                i = j + 1;
                continue 'words;
            }
        }
        if is_syntax_word(words[i]) || skip_japanese_places(words[i], known, is_place).is_empty() {
            i += 1;
            continue;
        }
        return false;
    }
    true
}

/// Stands for a value of `known` in the words of a part; see
/// [is_understood]. Not alphanumeric, so no place name can contain it.
const KNOWN: char = '\u{FFFC}';

/// [KNOWN] as a word.
const KNOWN_WORD: &str = "\u{FFFC}";

/// Words after the name of a place that say what kind of place it is,
/// as Estonian addresses write them (`Tartu linn`, `Harku vald`, `Harju
/// maakond`), where OSM and AllThePlaces' `addr:state` or `addr:city`
/// often leave them out: county, rural municipality, town, district
/// of a town, small towns, village. Lowercase, without accents.
const ESTONIAN_PLACE_WORDS: &[&str] = &[
    "maakond", "vald", "linn", "linnaosa", "alev", "alevik", "kula",
];

/// Words after the name of a Latvian place that say what kind of
/// place it is, in full or abbreviated: municipality (*novads*) and
/// parish (*pagasts*). Mostly the name is in the genitive, as in `Ogres
/// nov.` for Ogre, which [PLACE_WORDS] handles; but some names are
/// their own genitive, as in `Jēkabpils nov.`.
const LATVIAN_PLACE_WORDS: &[&str] = &["nov", "novads", "pag", "pagasts"];

/// Words after the name of a place in Nigeria and Ghana that say what
/// kind of place it is, lowercase and without dots: `Lagos State`,
/// `Udu LGA` and `Obingwa L.G.A.` (local government area), `Ashanti
/// Region`, `Atiwa District`, `Presteahuni Valley Municipal District`.
/// OSM names most of these places without the word.
const WEST_AFRICAN_PLACE_WORDS: &[&str] = &["state", "lga", "region", "district", "municipal"];

/// Where the words of a part go on after a place that ends at `j`,
/// skipping what only qualifies the place: the number of a district
/// or post office, as in `Praha 12` or `Brno 2`, a word for its kind
/// in Estonia, as in `Harju maakond` ([ESTONIAN_PLACE_WORDS]), or in
/// Nigeria and Ghana, as in `Lagos State` ([WEST_AFRICAN_PLACE_WORDS]),
/// and a Czech or Slovak
/// post office's `u` (*near*) and the town it is near, at the end of
/// the part, as in `Hrádek u Rokycan` or `Ovčáry u Kostelce nad
/// Labem`, whose genitive names no place index has.
fn after_place(words: &[&str], j: usize) -> usize {
    let Some(next) = words.get(j) else {
        return j;
    };
    if next.len() <= 2 && next.bytes().all(|b| b.is_ascii_digit()) {
        return j + 1;
    }
    // `Harju maakond` with `addr:state=Harju`, `Tartu linn`.
    if ESTONIAN_PLACE_WORDS.contains(&fold(next).as_str()) {
        return j + 1;
    }
    // `Jēkabpils nov.`, `Salaspils novads`, `Mālpils pag.`: Latvian
    // places whose genitive is their name.
    if LATVIAN_PLACE_WORDS.contains(&fold(next).trim_end_matches('.')) {
        return j + 1;
    }
    // `Lagos State`, `Udu LGA`, `Obingwa L.G.A.`, `Ashanti Region`,
    // `Atiwa Municipal District`.
    let word = fold(next).replace('.', "");
    if WEST_AFRICAN_PLACE_WORDS.contains(&word.as_str()) {
        let then = words.get(j + 1).map(|w| fold(w).replace('.', ""));
        if word == "municipal" && then.as_deref() == Some("district") {
            return j + 2;
        }
        return j + 1;
    }
    let rest = &words[j + 1..];
    if *next == "u"
        && (1..=4).contains(&rest.len())
        && rest[0].chars().next().is_some_and(char::is_uppercase)
    {
        return words.len();
    }
    j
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
        unparsed(line, used, known, &mut |_| false)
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
    fn japanese_places() {
        let places = [
            "京都府",
            "京都市",
            "南区",
            "静岡県",
            "四日市市",
            "周智郡",
            "森町",
        ];
        let texts = |line: &'static str, known: &[&str]| {
            unparsed(line, &[], known, &mut |name| places.contains(&name))
                .into_iter()
                .map(|u| (u.text, u.start, u.end))
                .collect::<Vec<_>>()
        };
        for line in [
            "京都府京都市南区",
            "静岡県周智郡森町",
            "静岡県　周智郡 森町",
            "四日市市",
        ] {
            assert_eq!(texts(line, &[]), [], "{line}");
        }
        // Known values, before, between or after the names.
        assert_eq!(texts("〒437-0061 静岡県周智郡森町", &["437-0061"]), []);
        assert_eq!(texts("静岡県袋井市", &["袋井市"]), []);
        assert_eq!(texts("静岡県袋井市森町", &["袋井市"]), []);
        // What comes after them, from where it starts.
        assert_eq!(texts("静岡県森町字山梨", &[]), [("字山梨", 5, 8)]);
        assert_eq!(texts("静岡県袋井市字山梨", &["袋井市"]), [("字山梨", 6, 9)]);
        // A city that isn't around, and a name that isn't one's start.
        assert_eq!(texts("静岡県袋井市", &[]), [("袋井市", 3, 6)]);
        assert_eq!(texts("東静岡県", &[]), [("東静岡県", 0, 4)]);
    }

    #[test]
    fn code_points() {
        let line = "Bahnhofstraße 1, Würth AG";
        let used = [&line[0..14], &line[15..16]];
        let found = unparsed(line, &used, &[], &mut |_| false);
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
    fn places() {
        let mut places = |name: &str| {
            [
                "Vereeniging",
                "Gauteng",
                "Bedworth Park",
                "Rio de Janeiro",
                "RJ",
                "Московская область",
                "Evaton",
                "Mooca",
                "São Paulo",
                "SP",
                "Makati",
                "Jardim Atlântico",
                "Praha",
                "Hrádek",
            ]
            .iter()
            .any(|p| p.to_lowercase() == name.to_lowercase())
        };
        let line = "1 Main Rd, Bedworth Park, Vereeniging, Gauteng, 1939";
        let used = [&line[0..1], &line[2..9], &line[line.len() - 4..]];
        assert_eq!(
            unparsed(line, &used, &[], &mut places),
            Vec::<Unparsed>::new()
        );
        let line = "Rua X 5, Rio de Janeiro - RJ";
        let used = [&line[0..5], &line[6..7]];
        assert_eq!(
            unparsed(line, &used, &[], &mut places),
            Vec::<Unparsed>::new()
        );
        // A district or post office number, and a Czech post office's
        // `u` and the town it is near.
        for line in [
            "Praha 12, Komořanská 2391/45",
            "Hrádek u Rokycan, 1. máje 203",
        ] {
            let used = [&line[line.find(',').unwrap() + 2..]];
            assert_eq!(
                unparsed(line, &used, &[], &mut places),
                Vec::<Unparsed>::new(),
                "{line}"
            );
        }
        let line = "Hlavní 5, Praha 123";
        let used = [&line[..line.find(',').unwrap()]];
        assert_eq!(unparsed(line, &used, &[], &mut places).len(), 1);
        // The same after a known value, as Packeta gives
        // `addr:state=Praha`; brawer/osmdiffs#1307.
        let line = "Praha 4, Zelený pruh 1091/111";
        let used = [&line[line.find(',').unwrap() + 2..]];
        assert_eq!(texts(line, &used, &["Praha"]), Vec::<&str>::new());
        assert_eq!(texts(line, &used, &[]), vec!["Praha 4"]);
        let line = "Praha 123, Zelený pruh 1091/111";
        let used = [&line[line.find(',').unwrap() + 2..]];
        assert_eq!(texts(line, &used, &["Praha"]), vec!["Praha 123"]);
        // A place name doesn't reach across a known value.
        let line = "Hlavní 5, Krč Praha";
        let used = [&line[..line.find(',').unwrap()]];
        assert_eq!(
            unparsed(line, &used, &["Praha"], &mut |p| p == "Krč Praha").len(),
            1
        );
        // Only whole words: `Evaton Mall` is no place.
        let line = "Golden Hwy 1, Evaton Mall";
        let used = [&line[0..10], &line[11..12]];
        let found: Vec<&str> = unparsed(line, &used, &[], &mut places)
            .into_iter()
            .map(|u| u.text)
            .collect();
        assert_eq!(found, ["Evaton Mall"]);
        let line = "ул. Ленина 5, Московская обл.";
        let street = "ул. Ленина".len();
        let used = [&line[0..street], &line[street + 1..street + 2]];
        assert_eq!(
            unparsed(line, &used, &[], &mut places),
            Vec::<Unparsed>::new()
        );
        let line = "Rua X 5, Jd. Atlântico, São Paulo";
        let used = [&line[0..5], &line[6..7]];
        assert_eq!(
            unparsed(line, &used, &[], &mut places),
            Vec::<Unparsed>::new()
        );
        let line = "Rua X 5, Mooca - São Paulo/SP, Makati City";
        let used = [&line[0..5], &line[6..7]];
        assert_eq!(
            unparsed(line, &used, &[], &mut places),
            Vec::<Unparsed>::new()
        );
        let line = "Hauptstrasse 5, Rio de Janeiro Mall";
        let used = [&line[0..12], &line[13..14]];
        let found: Vec<&str> = unparsed(line, &used, &[], &mut places)
            .into_iter()
            .map(|u| u.text)
            .collect();
        assert_eq!(found, ["Rio de Janeiro Mall"]);
    }

    #[test]
    fn latvian_place_words() {
        let mut places =
            |name: &str| ["Jumprava", "Jumpravas pagasts", "Ogres novads", "Rīga"].contains(&name);
        // The street and number, which the splitting used.
        let mut texts = |line: &str, street: usize, known: &[&str]| -> Vec<String> {
            let number = line[street + 1..].split([',', ' ']).next().unwrap().len();
            let used = [&line[..street], &line[street + 1..street + 1 + number]];
            unparsed(line, &used, known, &mut places)
                .into_iter()
                .map(|u| u.text.to_string())
                .collect()
        };
        let none: Vec<String> = Vec::new();
        // As Latvijas Pasts writes its lines.
        let line = "Ceriņu iela 3, Jumprava, Jumpravas pag., Ogres nov., LV-5022";
        assert_eq!(texts(line, 12, &["LV-5022"]), none);
        // As Virši writes them.
        let line = "Ceriņu iela 3, Jumprava, Jumpravas parish, Ogres district";
        assert_eq!(texts(line, 12, &[]), none);
        // Only with a place of that name.
        let line = "Ceriņu iela 3, Valles pag., Bauskas nov.";
        assert_eq!(texts(line, 12, &[]), ["Valles pag.", "Bauskas nov."]);
        // Riga's districts, which OSM has no boundaries for.
        let line = "Gaiļezera iela 8, Vidzemes priekšpilsēta, Rīga";
        assert_eq!(texts(line, 15, &[]), none);
        // A place whose genitive is its name.
        let line = "Ceriņu iela 3, Rīga, Rīga nov.";
        assert_eq!(texts(line, 12, &[]), none);
        let line = "Gaiļezera iela 8, Kurzemes Rajons";
        assert_eq!(texts(line, 15, &[]), none);
    }

    #[test]
    fn estonian_place_words() {
        let mut places = |name: &str| ["Tallinn", "Kristiine", "Toila"].contains(&name);
        // As Omniva and uDrop write their lines, with `addr:state=Harju`.
        let line = "Endla tn 45, Kristiine linnaosa, Tallinn, Harju maakond";
        let used = [&line[..8], &line[9..11]];
        assert_eq!(
            unparsed(line, &used, &["Harju"], &mut places),
            Vec::<Unparsed>::new()
        );
        let line = "Merivälja tee 1, Tallinn, 11911 Harju maakond";
        let used = [&line[..14], &line[15..16]];
        assert_eq!(
            texts(line, &used, &["Tallinn", "Harju", "11911"]),
            Vec::<&str>::new()
        );
        // Only after a place.
        let line = "Pikk 18a, Toila alevik, Kuusiku küla";
        let used = [&line[..4], &line[5..8]];
        let found: Vec<&str> = unparsed(line, &used, &[], &mut places)
            .into_iter()
            .map(|u| u.text)
            .collect();
        assert_eq!(found, ["Kuusiku küla"]);
    }

    #[test]
    fn west_african_place_words() {
        let mut places =
            |name: &str| ["Udu", "Delta", "Atiwa", "Presteahuni Valley"].contains(&name);
        let line = "90 Udu Road, Udu LGA, Delta State";
        let used = [&line[..2], &line[3..11]];
        assert_eq!(
            unparsed(line, &used, &[], &mut places),
            Vec::<Unparsed>::new()
        );
        let line = "Mgboko Obete, Udu L.G.A., Delta State.";
        let found: Vec<&str> = unparsed(line, &[&line[..12]], &[], &mut places)
            .into_iter()
            .map(|u| u.text)
            .collect();
        assert_eq!(found, Vec::<&str>::new());
        let line = "Akyem Akrofufu, Atiwa District, Presteahuni Valley Municipal District";
        let found: Vec<&str> = unparsed(line, &[&line[..14]], &[], &mut places)
            .into_iter()
            .map(|u| u.text)
            .collect();
        assert_eq!(found, Vec::<&str>::new());
        // Only after a place.
        let line = "Mgboko Obete, Western Region";
        let found: Vec<&str> = unparsed(line, &[&line[..12]], &[], &mut places)
            .into_iter()
            .map(|u| u.text)
            .collect();
        assert_eq!(found, ["Western Region"]);
    }

    #[test]
    fn foreign_slices_are_ignored() {
        let line = String::from("Via Roma 1");
        assert_eq!(texts(&line, &["Via Roma 1"], &[]), ["Via Roma 1"]);
    }
}
