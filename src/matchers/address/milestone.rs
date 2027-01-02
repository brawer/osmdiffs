//! Addresses on a road, at a kilometre: `SS 16 KM 309+314`, `N-630,
//! Km 177`, `Carretera Guadalajara - Chapala, Km 17.5`, `ROD BR 324,
//! SN KM 12`, `KM 14.5 CARRETERA AL PACIFICO`. OSM tags them with the
//! road in `addr:street` and the distance in `addr:milestone`, as the
//! [proposal](https://wiki.openstreetmap.org/wiki/Proposal:Addr:milestone)
//! describes. Lines in Cyrillic (`М2 (70 км, слева)`, `20км
//! Ялуторовского тракта`) have a rule of their own,
//! [split_cyrillic_milestone]; in Russia, Ukraine, Belarus and
//! Kazakhstan, OSM puts their kilometre into `addr:street`. See
//! `docs/notes/2026-12-11-address-formats.md`.

use super::nonumber::NO_NUMBER_WORDS;

/// Words for a kilometre, lowercase, without a trailing dot.
pub(super) const KM_WORDS: &[&str] = &[
    "k.m",
    "kilometro",
    "kilómetro",
    "km",
    "quilometro",
    "quilômetro",
];

/// The road and the kilometre of an address such as `SS 16 KM 309+314`,
/// with both as written in `line`: `SS 16` and `309+314`. `None` if
/// the line names no kilometre, or no road with letters next to it.
pub(super) fn split_milestone(line: &str) -> Option<(&str, &str)> {
    if super::cyrillic::is_cyrillic(line) {
        return split_cyrillic_milestone(line);
    }
    split_road_km(line).or_else(|| split_hungarian_milestone(line))
}

/// Words for a kilometre after its number in Hungarian lines,
/// lowercase, without a trailing dot: `km` and `kmsz`
/// (*kilométerszelvény*, the kilometre post).
pub(super) const HUNGARIAN_KM_WORDS: &[&str] = &["km", "kmsz"];

/// The side of the road, in Hungarian lines after the kilometre:
/// `bal` (left) and `jobb` (right), as in `M6 autópálya 166.km, bal`.
/// OSM has no key for it, so it only counts as understood.
pub(super) const HUNGARIAN_SIDE_WORDS: &[&str] = &["bal", "jobb"];

/// Last words of a Hungarian road, folded as [match_key] folds them:
/// `út` (road), `főút` (main road), `autópálya` (motorway), `autóút`
/// (expressway), `körgyűrű` (ring road), `elkerülő` (bypass).
///
/// [match_key]: crate::matchers::street::match_key
const HUNGARIAN_ROAD_WORDS: &[&str] = &[
    "ut",
    "utja",
    "fout",
    "autopalya",
    "autout",
    "korgyuru",
    "elkerulo",
];

/// The road and the kilometre of a Hungarian line, which puts the
/// number before `km`, with both as written: `11-es út` and `17` for
/// `11-es út 17. km`, `M1 autópálya` and `93` for `M1 autópálya 93.
/// kmsz`, `M6 autópálya` and `166` for `M6 autópálya 166.km hrsz:
/// 120/118, bal`. A carriageway in Roman numerals between the road and
/// the number is left out: `M7 autópálya` for `M7 autópálya I. 83 km`.
/// The road must end with one of [HUNGARIAN_ROAD_WORDS], or be a
/// motorway's number (`M0`). `None` otherwise.
pub(crate) fn split_hungarian_milestone(line: &str) -> Option<(&str, &str)> {
    let words: Vec<(usize, &str)> = super::text::words_at(line).collect();
    for (i, &(at, word)) in words.iter().enumerate() {
        let lower = word.trim_end_matches(['.', ',']).to_lowercase();
        // `17km`, `166.km`: the number glued to its word.
        let digits = lower.bytes().take_while(u8::is_ascii_digit).count();
        let (number_at, number) = if digits > 0
            && HUNGARIAN_KM_WORDS.contains(&lower[digits..].trim_start_matches('.'))
        {
            (at, &line[at..at + digits])
        } else if HUNGARIAN_KM_WORDS.contains(&lower.as_str()) && i > 0 {
            let (prev_at, prev) = words[i - 1];
            let n = prev.trim_end_matches('.');
            if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            (prev_at, &line[prev_at..prev_at + n.len()])
        } else {
            continue;
        };
        let mut road = line[..number_at].trim_end_matches(|c: char| c.is_whitespace() || is_sep(c));
        // `M7 autópálya I.`: the carriageway.
        if let Some((head, last)) = road.rsplit_once(' ')
            && roman(last.trim_end_matches('.')).is_some()
            && last.chars().all(|c| c == '.' || c.is_ascii_uppercase())
        {
            road = head.trim_end();
        }
        let road = road.rsplit(',').next().unwrap_or(road).trim();
        let last = crate::matchers::street::match_key(road.split_whitespace().last()?);
        let motorway = road.len() >= 2
            && road.starts_with(['M', 'm'])
            && road[1..].bytes().all(|b| b.is_ascii_digit());
        if motorway || HUNGARIAN_ROAD_WORDS.contains(&last.as_str()) {
            return Some((road, number));
        }
    }
    None
}

/// The number of a Hungarian main road as OSM's `ref` has it, from the
/// ways lines write it: `11` for `11-es út`, `8-as főút` or `11. sz.
/// főút`, `4` for `4.sz. fkl. út`. `None` for a road without such a
/// number in front, as `M1 autópálya`, whose `ref` [ref_keys] finds.
pub(crate) fn hungarian_road_ref(road: &str) -> Option<String> {
    let digits = road.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || digits > 3 {
        return None;
    }
    let rest = road[digits..].to_lowercase();
    // `-es`, `-as`, `-os`, `-ös`, `-ős`, `-s` (`1-es`, `8-as`, `6-os`,
    // `2-es`, `7-es`), or the ordinal dot (`11.`, `4.sz.`).
    let suffixed = rest
        .strip_prefix('-')
        .and_then(|r| r.split_whitespace().next())
        .is_some_and(|s| matches!(s, "es" | "as" | "os" | "ös" | "ős" | "s" | "ik"));
    let ordinal = rest.starts_with('.') || rest.starts_with(" sz");
    (suffixed || ordinal).then(|| road[..digits].trim_start_matches('0').to_string())
}

fn split_road_km(line: &str) -> Option<(&str, &str)> {
    let (km_start, number_start, number_end) = find_km(line)?;
    let number = &line[number_start..number_end];
    let before = line[..km_start].trim_end_matches(|c: char| c.is_whitespace() || is_sep(c));
    let road = last_part(before).or_else(|| {
        // `KM 14.5 CARRETERA AL PACIFICO`
        let after = line[number_end..].trim_start_matches(|c: char| c.is_whitespace() || is_sep(c));
        let end = after.find(',').unwrap_or(after.len());
        Some(after[..end].trim()).filter(|r| is_road(r))
    })?;
    let road = tidy_road(road);
    is_road(road).then_some((road, number))
}

/// Words for a corner, lowercase: `Esq. Av. 21`, `cor. Calle 5`.
pub(super) const CORNER_WORDS: &[&str] = &["cor", "esq", "esquina"];

/// `road` without what isn't part of its name: a leading corner word
/// (`Esq. Carr. #2`), the street it meets at a corner (`Autopista
/// Orizaba-Córdoba Esq. Av. 21`), a house number before a dash (`R.
/// Lagoa Nº 25 - E.N. 8`), and punctuation at its ends (`. CARR`).
fn tidy_road(road: &str) -> &str {
    let mut road = trim(road);
    // `862 - E.N. 201`, but not `Carretera Guadalajara - Chapala`
    // or `Rod Rj 124 - Via Lagos`.
    if let Some((head, tail)) = road.rsplit_once(" - ")
        && head.ends_with(|c: char| c.is_ascii_digit())
        && ref_keys(head).is_empty()
        && is_road(tail)
    {
        road = trim(tail);
    }
    let mut words = road.split_whitespace();
    if let Some(first) = words.next()
        && is_corner(first)
    {
        road = trim(&road[first.len()..]);
    }
    let corner = road
        .match_indices(char::is_whitespace)
        .map(|(i, _)| i + 1)
        .find(|&i| road[i..].split_whitespace().next().is_some_and(is_corner));
    if let Some(i) = corner {
        road = trim(&road[..i]);
    }
    road
}

/// `s` without punctuation at its ends, and without brackets there
/// that aren't closed: `(E.N. 247` gives `E.N. 247`, but `AUTOPISTA
/// TF-1 (AUTOPISTA SUR)` stays.
fn trim(s: &str) -> &str {
    let s = s.trim_matches(|c: char| {
        c.is_whitespace() || matches!(c, '.' | ',' | ';' | ':' | '-' | '–')
    });
    let s = if s.contains(')') {
        s
    } else {
        s.trim_start_matches('(')
    };
    let s = if s.contains('(') {
        s
    } else {
        s.trim_end_matches(')')
    };
    s.trim()
}

/// The cross street of a line on a road and kilometre, as written in
/// `line`: `ACCESO A DERQUI` in `RUTA 8 KM 50 ESQ. ACCESO A DERQUI`,
/// `Av. 21` in `Km. 1 Autopista Orizaba-Córdoba Esq. Av. 21 S/N`,
/// `CARRETERA #956` in `CARRETERA #3 ESQUINA CARRETERA #956 KM. 28.0`.
/// The cross street ends at a comma or a kilometre, and loses words at
/// its end that say there is no house number. `None` if the line has
/// no corner word, or the road itself follows it, as in `Calle Rossy,
/// Esq. Carr. #2, Km 14.5`.
pub(super) fn milestone_corner<'a>(line: &'a str, road: &str) -> Option<&'a str> {
    let offset = |s: &str| s.as_ptr() as usize - line.as_ptr() as usize;
    let road_at = offset(road);
    let words: Vec<(usize, &str)> = line.split_whitespace().map(|w| (offset(w), w)).collect();
    let (i, &(at, word)) = words
        .iter()
        .enumerate()
        .find(|(_, (_, w))| is_corner(w.trim_end_matches([',', ';'])))?;
    let mut start = at + word.len();
    for &(nat, nword) in &words[i + 1..] {
        let bare = nword.trim_end_matches([',', ';']).to_lowercase();
        if !super::corner::CORNER_TAIL_WORDS.contains(&bare.as_str()) {
            break;
        }
        start = nat + nword.len();
    }
    let rest = &line[start..];
    let rest = &rest[..rest.find([',', ';', '(']).unwrap_or(rest.len())];
    let end = rest
        .split_whitespace()
        .find(|w| {
            let w = w.trim_end_matches('.').to_lowercase();
            KM_WORDS.contains(&w.as_str())
                || w.strip_prefix("km")
                    .is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
        })
        .map_or(rest.len(), |w| offset(w) - start);
    let cross = trim(super::nonumber::strip_no_number(trim(&rest[..end])));
    let letters = cross.chars().filter(|c| c.is_alphabetic()).count();
    let road_follows = (at..start + rest.len()).contains(&road_at);
    (letters >= 2 && !road_follows && !cross.eq_ignore_ascii_case(road)).then_some(cross)
}

fn is_corner(word: &str) -> bool {
    CORNER_WORDS.contains(&word.trim_end_matches('.').to_lowercase().as_str())
}

fn is_sep(c: char) -> bool {
    matches!(c, ',' | '-' | '–' | '/' | '(' | ':')
}

/// Whether `s` may name a road: it has a letter, and isn't a note
/// such as `SN` or a house number such as `N 500`.
fn is_road(s: &str) -> bool {
    s.chars().any(char::is_alphabetic)
        && !NO_NUMBER_WORDS.contains(&s.trim_end_matches('.').to_lowercase().as_str())
        && !is_house_number(s)
}

/// Whether `s` is a house number such as `N 500`, `Nº 25` or `nr. 7`.
fn is_house_number(s: &str) -> bool {
    let Some((word, number)) = s.split_once(|c: char| c.is_whitespace() || c == '.') else {
        return false;
    };
    let number = number.trim_start_matches(['.', ' ']);
    matches!(
        word.to_lowercase().as_str(),
        "n" | "nº" | "n°" | "no" | "nr" | "num"
    ) && !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit())
}

/// The last comma-separated part of `s` that may name a road, skipping
/// a `SN` (no number) between it and the kilometre: `ROD BR 324` in
/// `ROD BR 324, SN`. `None` if that part is a house number, as in `Rod
/// Rio Santos, 2424`, so the general rules may take that instead.
fn last_part(s: &str) -> Option<&str> {
    let mut rest = s;
    loop {
        let (head, part) = match rest.rfind(',') {
            Some(comma) => (&rest[..comma], rest[comma + 1..].trim()),
            None => ("", rest.trim()),
        };
        // `ROD BR 324 SN` without a comma
        let part = strip_no_number(part);
        if is_road(part) {
            return Some(part);
        }
        if part.is_empty()
            || NO_NUMBER_WORDS.contains(&part.trim_end_matches('.').to_lowercase().as_str())
        {
            if head.is_empty() {
                return None;
            }
            rest = head.trim_end();
            continue;
        }
        return None;
    }
}

/// `s` without a trailing `SN` or `S/N`.
fn strip_no_number(s: &str) -> &str {
    let s = s.trim();
    match s.rsplit_once(char::is_whitespace) {
        Some((head, last))
            if NO_NUMBER_WORDS.contains(&last.trim_end_matches('.').to_lowercase().as_str()) =>
        {
            head.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '.'))
        }
        _ => s,
    }
}

/// Where the kilometre word starts, and where its number starts and
/// ends: `KM 309+314`, `Km. 13.13`, `KM12`, `km 63.500`, `Km 29, 685`.
fn find_km(line: &str) -> Option<(usize, usize, usize)> {
    // Lowercase, char by char where that keeps the byte offsets.
    let lower: String = line
        .chars()
        .map(|c| match c.to_lowercase().collect::<Vec<_>>()[..] {
            [l] if l.len_utf8() == c.len_utf8() => l,
            _ => c,
        })
        .collect();
    for (start, _) in line.char_indices() {
        if start > 0 && line[..start].ends_with(char::is_alphanumeric) {
            continue;
        }
        let Some(word) = KM_WORDS
            .iter()
            .filter(|w| lower[start..].starts_with(**w))
            .max_by_key(|w| w.len())
        else {
            continue;
        };
        let mut i = start + word.len();
        let rest = &line[i..];
        let skipped = rest.len() - rest.trim_start_matches(['.', ' ', ':']).len();
        i += skipped;
        let digits =
            |from: usize| from + line[from..].bytes().take_while(u8::is_ascii_digit).count();
        let end = digits(i);
        if end == i {
            continue;
        }
        // The word must end where the number starts, or at a dot or a
        // space: not `kmart 5`.
        if skipped == 0 && line[start + word.len()..].starts_with(char::is_alphabetic) {
            continue;
        }
        let mut number_end = end;
        // A fraction: `13.13`, `309+314`, `29, 685`, `22 + 260`.
        let after = &line[end..];
        let sep_len = after.len()
            - after
                .trim_start_matches(' ')
                .trim_start_matches(['.', ',', '+'])
                .trim_start_matches(' ')
                .len();
        let sep = after[..sep_len].trim();
        if matches!(sep, "." | "," | "+") {
            let frac_end = digits(end + sep_len);
            // At most three digits, metres: not the house number in
            // `Km 5, 1234`.
            if frac_end > end + sep_len
                && frac_end - (end + sep_len) <= 3
                && !line[frac_end..].starts_with(|c: char| c.is_alphanumeric())
            {
                number_end = frac_end;
            }
        }
        if line[number_end..].starts_with(|c: char| c.is_alphabetic()) {
            continue;
        }
        return Some((start, i, number_end));
    }
    None
}

/// Words for a kilometre in Greek lines, lowercase, without a
/// trailing dot: `χλμ`, `χιλ.`, `ΧΜ`, and in Latin letters `Xlm` and
/// `km`.
const GREEK_KM_WORDS: &[&str] = &[
    "χιλιόμετρο",
    "χιλιομετρο",
    "χιλιόμετρου",
    "χιλιομέτρου",
    "χιλ",
    "χλμ",
    "χμ",
    "k.m",
    "klm",
    "km",
    "xlm",
];

/// Ordinal endings after the number of a kilometre, lowercase: `5ο`,
/// `17o`, `1ου`, `2ης`, `5th`, `1st`, `2nd`, `3rd`, `4°`. The longest
/// first.
const GREEK_ORDINALS: &[&str] = &[
    "ου", "ος", "ης", "th", "st", "nd", "rd", "ο", "o", "η", "°", "º",
];

/// The road and the kilometre of a Greek line, both as written: `ΕΟ
/// Καρδίτσας - Αθηνών` and `5` for `5ο χλμ ΕΟ Καρδίτσας - Αθηνών`,
/// `Λεωφόρος Κ. Καραμανλή` and `4` for `Λεωφόρος Κ. Καραμανλή 4ο
/// χλμ.`, `Nat.Road Karditsas-Athinon` and `5` for `5th Km Nat.Road
/// Karditsas-Athinon`. Greek addresses give the kilometre as an
/// ordinal before `χλμ` (or `χιλ`, `km`, see [GREEK_KM_WORDS]), and
/// the road after it, up to a comma or a bracket, or else before the
/// number, from the comma before it. `None` if the line has no such
/// kilometre, or no road with three letters or more. Called only for
/// lines in Greece and Cyprus, where `2 km` before a road is a
/// kilometre, not a distance.
pub(crate) fn split_greek_milestone(line: &str) -> Option<(&str, &str)> {
    let (start, number_end, word_end) = find_greek_km(line)?;
    let after = line[word_end..].trim_start_matches(['.', ' ']);
    let after = &after[..after.find([',', '(', ';']).unwrap_or(after.len())];
    let after = greek_road_trim(after);
    let road = if has_letters(after) {
        after
    } else {
        let before = &line[..start];
        let before = &before[before.rfind([',', ';']).map_or(0, |i| i + 1)..];
        greek_road_trim(before)
    };
    // `15ο χλμ Αθηνών-Λαμίας & Θηβαίδος 3` is at a corner, with a
    // house number on the other street.
    let corner = road.contains('&')
        || road
            .split_whitespace()
            .any(|w| w.eq_ignore_ascii_case("και"));
    (has_letters(road) && !corner).then_some((road, &line[start..number_end]))
}

/// The number of a kilometre that `housenumber` is, as Greek addresses
/// with the road in `addr:street` give it: `5` for `80ο χλμ`, `5th
/// km.` or `23,1 χλμ.`. `None` if `housenumber` has more than that.
pub(crate) fn greek_km_number(housenumber: &str) -> Option<&str> {
    let s = housenumber.trim();
    let (start, number_end, word_end) = find_greek_km(s)?;
    (start == 0 && s[word_end..].trim_matches(['.', ' ']).is_empty()).then(|| &s[..number_end])
}

/// Where the first kilometre of a Greek line starts, where its number
/// ends, and where the word for a kilometre after it ends: an ordinal
/// or a number, then `χλμ` or another of [GREEK_KM_WORDS].
fn find_greek_km(line: &str) -> Option<(usize, usize, usize)> {
    let digits = |from: usize| from + line[from..].bytes().take_while(u8::is_ascii_digit).count();
    for (start, c) in line.char_indices() {
        if !c.is_ascii_digit() || line[..start].ends_with(char::is_alphanumeric) {
            continue;
        }
        // `5.5 KM`, `23,1 χλμ.`, and `41, 5 KM` but not `10, 2ND KM`.
        let whole_end = digits(start);
        let mut number_end = whole_end;
        for sep in [".", ",", ", "] {
            if !line[whole_end..].starts_with(sep) {
                continue;
            }
            let from = whole_end + sep.len();
            let frac_end = digits(from);
            if frac_end > from
                && frac_end - from <= 3
                && (sep != ", " || starts_with_any(&line[frac_end..], GREEK_ORDINALS).is_none())
            {
                number_end = frac_end;
                break;
            }
        }
        let mut i = number_end;
        if let Some(ordinal) = starts_with_any(&line[i..], GREEK_ORDINALS) {
            i += ordinal;
        }
        // `2-χλμ`, `16οΧΛΜ`, `5th. km`
        let rest = &line[i..];
        i += rest.len() - rest.trim_start_matches(['-', ' ', '.']).len();
        let Some(word) = starts_with_any(&line[i..], GREEK_KM_WORDS) else {
            continue;
        };
        let word_end = i + word;
        if line[word_end..].starts_with(char::is_alphanumeric) {
            continue;
        }
        return Some((start, number_end, word_end));
    }
    None
}

/// `road` without punctuation at its ends: `ΕΟ Καρδίτσας - Αθηνών.`
/// gives `ΕΟ Καρδίτσας - Αθηνών`.
fn greek_road_trim(road: &str) -> &str {
    road.trim_matches(|c: char| {
        c.is_whitespace() || matches!(c, '.' | ',' | ';' | ':' | '-' | '–' | '(' | ')')
    })
}

/// Whether `s` has three letters or more.
fn has_letters(s: &str) -> bool {
    s.chars().filter(|c| c.is_alphabetic()).count() >= 3
}

/// The length in bytes of the start of `s` that is one of `words`,
/// ignoring case, the longest if several are.
fn starts_with_any(s: &str, words: &[&str]) -> Option<usize> {
    words
        .iter()
        .filter_map(|w| {
            let n = w.chars().count();
            let len: usize = s.chars().take(n).map(char::len_utf8).sum();
            (s[..len].to_lowercase() == *w).then_some(len)
        })
        .max()
}

/// The house number after the road and kilometre of a Cyrillic line,
/// as `split_milestone` gave them: `1` in `МКАД, 106-й километр, 1`.
/// `None` for lines in other scripts, whose kilometre is their number.
pub(super) fn milestone_house_number<'a>(line: &'a str, road: &str, km: &str) -> Option<&'a str> {
    if !super::cyrillic::is_cyrillic(line) {
        return None;
    }
    let end = |s: &str| s.as_ptr() as usize - line.as_ptr() as usize + s.len();
    let from = end(km).max(end(road));
    super::cyrillic::house_number_from(line, from, SIDE_WORDS)
}

/// Words for a kilometre in Russian, Ukrainian and Belarusian,
/// lowercase. The long ones may be inflected: `километре`, `кілометрі`.
pub(super) const CYRILLIC_KM_WORDS: &[&str] = &["км", "километр", "кілометр", "кіламетр"];

/// Words before a road that say what it is, lowercase, without a
/// trailing dot: `а/д Москва-Челябинск`, `трасса М-4 "Дон"`, `тер.
/// автодороги Выборгское шоссе`, `автошлях Київ-Одеса`, `вдоль а/д`.
pub(super) const CYRILLIC_ROAD_WORDS: &[&str] = &[
    "а.д",
    "а/д",
    "а/м",
    "автодорога",
    "автодороги",
    "автомагистраль",
    "автомагистрали",
    "автомобильная",
    "автомобильной",
    "автотраса",
    "автотрасса",
    "автотрассы",
    "автошлях",
    "автошляху",
    "вдоль",
    "вздовж",
    "дорога",
    "дороги",
    "магистраль",
    "магистрали",
    "на",
    "тер",
    "территория",
    "тр",
    "траса",
    "траси",
    "трасса",
    "трассы",
    "фад",
    "федеральная",
    "федеральной",
];

/// Words for the side of the road, lowercase: `(70 км, слева)`,
/// `(ліворуч)`, `(16 км внутренняя сторона)`.
const SIDE_WORDS: &[&str] = &[
    "внешняя",
    "внутренняя",
    "зліва",
    "левая",
    "ліворуч",
    "правая",
    "праворуч",
    "слева",
    "справа",
    "сторона",
];

/// Street types before a kilometre that make it part of a street's
/// name, as in `ул. 117 км КАД` or `вул. 6-й км Овідіопольської
/// дороги, 10/2`, lowercase.
const STREET_WORDS: &[&str] = &["вул", "вулиця", "пер", "провулок", "ул", "улица"];

/// Words that start a building, a plot or a village rather than a
/// road, lowercase: `д.Гурлёво`, `зд.1`, `соор.60`, `з/у 1`, `вл20с1`.
const BUILDING_WORDS: &[&str] = &[
    "вл",
    "д",
    "дом",
    "з/у",
    "зд",
    "здание",
    "к",
    "корп",
    "лит",
    "с",
    "соор",
    "сооружение",
    "стр",
    "строение",
    "уч",
];

/// The road and the kilometre of a Cyrillic line, both as written:
/// `М2` and `70 км` for `М2 (70 км, слева)`, `Ялуторовского тракта`
/// and `20км` for `20км Ялуторовского тракта`, `автошлях Київ-Харків`
/// and `45км+20м` for `автошлях Київ-Харків 45км+20м (ліворуч)`.
///
/// The kilometre is a number before `км` (`70 км`, `448-й км`, `7км+300м`)
/// or after it (`км 20-й`, `км32+900`). The road is the rest of its
/// part of the line, cut at commas and brackets: first what comes
/// before the kilometre, then what comes after it, then the text
/// before the bracket that the kilometre is in (`М2 (70 км)`) or the
/// part before it (`Автошлях Київ-Одеса, 226км+310м`). Words such as
/// `а/д` and `трасса` (see [CYRILLIC_ROAD_WORDS]) and the side of the
/// road are dropped. A distance from a place (`2 км от с.
/// Новопичугово`) is no kilometre, and a kilometre after a street
/// type (`ул. 117 км КАД`) is part of a street's name, so neither
/// gives a road.
fn split_cyrillic_milestone(line: &str) -> Option<(&str, &str)> {
    let (start, end) = find_cyrillic_km(line)?;
    let km = &line[start..end];
    let head = &line[..start];
    let open = unclosed_bracket(head);
    let clause_start = head
        .rfind([',', ';'])
        .map(|i| i + 1)
        .into_iter()
        .chain(open.map(|i| i + 1))
        .max()
        .unwrap_or(0);
    let rest = &line[end..];
    let after_end = end
        + rest
            .find(|c: char| matches!(c, ',' | ';') || (open.is_some() && c == ')'))
            .unwrap_or(rest.len());
    let before = &line[clause_start..start];
    if before
        .split_whitespace()
        .next()
        .is_some_and(|w| STREET_WORDS.contains(&w.trim_end_matches('.').to_lowercase().as_str()))
    {
        return None;
    }
    // `на 247 км ФАД "Москва-Уфа"`: the road comes after.
    let before = if last_word(before.trim_end()).eq_ignore_ascii_case("на")
        || last_word(before.trim_end()) == "НА"
    {
        ""
    } else {
        before
    };
    // The part before, `Автошлях Київ-Одеса` in `Автошлях Київ-Одеса,
    // 226км+310м`, and the text before the bracket, `М2` in `М2 (70 км,
    // слева)` and `М-2 (слева, 151-й км)`.
    let part_before = |head: &'_ str| -> &str {
        let from = top_level_comma(head)
            .into_iter()
            .chain(unclosed_bracket(head))
            .max()
            .map_or(0, |i| i + 1);
        &line[from..head.len()]
    };
    // `а/д М-4 Дон, справа, 1074 км` skips `справа`.
    let mut previous = (clause_start > 0 && open.is_none_or(|open| clause_start > open + 1))
        .then(|| part_before(&line[..clause_start - 1]));
    while let Some(part) = previous
        && tidy_cyrillic_road(part).is_empty()
        && part.as_ptr() as usize > line.as_ptr() as usize
    {
        let at = part.as_ptr() as usize - line.as_ptr() as usize;
        previous = line[..at]
            .ends_with([',', ';'])
            .then(|| part_before(&line[..at - 1]));
    }
    let outer = [previous, open.map(|open| part_before(&line[..open]))];
    let road = [Some(before), Some(&line[end..after_end])]
        .into_iter()
        .chain(outer)
        .flatten()
        .map(tidy_cyrillic_road)
        .find(|r| is_cyrillic_road(r))?;
    // `ул. Придорожная 1а, (М5 Урал 647км справа)` has a street and
    // house number besides: these win, and the road is a note.
    let span = |s: &str| {
        let at = s.as_ptr() as usize - line.as_ptr() as usize;
        at..at + s.len()
    };
    if let Some((street, _)) = super::cyrillic::split_cyrillic(line) {
        let (street_at, km_at, road_at) = (span(street), span(km), span(road));
        let apart = |a: &std::ops::Range<usize>, b: &std::ops::Range<usize>| {
            a.end <= b.start || b.end <= a.start
        };
        if apart(&street_at, &km_at)
            && apart(&street_at, &road_at)
            && !word_in(first_word(street), BUILDING_WORDS)
        {
            return None;
        }
    }
    Some((road, km))
}

/// Where the kilometre of a Cyrillic line starts and ends, with its
/// number, ordinal ending, word and metres: `70 км`, `448-й км`,
/// `7км+300м`, `297 км + 250`, `км. 305-й`, `км 997+008 м`.
fn find_cyrillic_km(line: &str) -> Option<(usize, usize)> {
    // Lowercase, char by char where that keeps the byte offsets.
    let lower: String = line
        .chars()
        .map(|c| match c.to_lowercase().collect::<Vec<_>>()[..] {
            [l] if l.len_utf8() == c.len_utf8() => l,
            _ => c,
        })
        .collect();
    for (start, _) in line.char_indices() {
        if line[..start].ends_with(char::is_alphabetic) {
            continue;
        }
        let Some(word) = CYRILLIC_KM_WORDS
            .iter()
            .filter(|w| lower[start..].starts_with(**w))
            .max_by_key(|w| w.len())
        else {
            continue;
        };
        let mut word_end = start + word.len();
        if *word == "км" {
            if line[word_end..].starts_with(char::is_alphabetic) {
                continue;
            }
        } else {
            // `километре`, `кілометрі`
            word_end += line[word_end..]
                .chars()
                .take_while(|c| c.is_alphabetic())
                .map(char::len_utf8)
                .sum::<usize>();
        }
        let span = match number_before(line, start) {
            Some(number_start) => Some((number_start, metres_after(line, word_end))),
            None => number_after(line, word_end).map(|end| (start, metres_after(line, end))),
        };
        let Some((from, to)) = span else {
            continue;
        };
        if is_distance(&lower[to..]) {
            continue;
        }
        return Some((from, to));
    }
    None
}

/// Where the number before a kilometre word at `word_start` starts:
/// `70` in `70 км`, `448-й` in `448-й км`, `167,6` in `167,6 км`.
fn number_before(line: &str, word_start: usize) -> Option<usize> {
    let head = line[..word_start].trim_end_matches(' ');
    // An ordinal ending of up to three letters: `448-й`, `40й`, `183-м`.
    let letters = head.len() - head.trim_end_matches(char::is_alphabetic).len();
    let head = if letters > 0 {
        let ending = &head[head.len() - letters..];
        if ending.chars().count() > 3 {
            return None;
        }
        head[..head.len() - letters]
            .trim_end_matches(' ')
            .trim_end_matches('-')
            .trim_end_matches(' ')
    } else {
        head
    };
    let digits = |s: &str| s.len() - s.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let n = digits(head);
    if n == 0 {
        return None;
    }
    let mut start = head.len() - n;
    // `167,6`
    if letters == 0
        && n <= 3
        && let Some(whole) = head[..start].strip_suffix([',', '.'])
        && digits(whole) > 0
    {
        start = whole.len() - digits(whole);
    }
    // `111+050 км`
    if letters == 0
        && let Some(whole) = head[..start].trim_end().strip_suffix('+')
        && digits(whole.trim_end()) > 0
    {
        let whole = whole.trim_end();
        start = whole.len() - digits(whole);
    }
    let prev = line[..start].chars().next_back();
    if prev.is_some_and(|c| c.is_alphanumeric() || matches!(c, '+' | '-' | '/' | '.' | ',')) {
        return None;
    }
    Some(start)
}

/// Where the number after a kilometre word ending at `word_end` ends:
/// `км 20-й`, `км. 305`, `км32`. `None` if there is none.
fn number_after(line: &str, word_end: usize) -> Option<usize> {
    let rest = &line[word_end..];
    let skipped = rest.len() - rest.trim_start_matches(['.', ' ', ':']).len();
    let at = word_end + skipped;
    let n = line[at..].bytes().take_while(u8::is_ascii_digit).count();
    if n == 0 {
        return None;
    }
    let mut end = at + n;
    // `20-й`, `305-й`
    let rest = &line[end..];
    let ending = rest.trim_start_matches('-');
    let letters: usize = ending
        .chars()
        .take_while(|c| c.is_alphabetic())
        .map(char::len_utf8)
        .sum();
    if (1..=6).contains(&letters) {
        end += rest.len() - ending.len() + letters;
    } else if letters > 0 {
        return None;
    }
    Some(end)
}

/// The end of the metres after a kilometre that ends at `end`, if any:
/// `+300м` in `7км+300м`, ` + 250` in `297 км + 250`, `+008 м` in `км
/// 997+008 м`. `end` if there are none.
fn metres_after(line: &str, end: usize) -> usize {
    let rest = &line[end..];
    let Some(plus) = rest.trim_start_matches(['.', ' ']).strip_prefix('+') else {
        return end;
    };
    let digits_at = plus.trim_start_matches(' ');
    let n = digits_at.bytes().take_while(u8::is_ascii_digit).count();
    if n == 0 || n > 3 {
        return end;
    }
    let mut at = line.len() - digits_at.len() + n;
    let unit = line[at..].trim_start_matches(' ');
    // `м`, `м.`, `метров`
    let after = unit
        .strip_prefix("метр")
        .map(|a| a.trim_start_matches(char::is_alphabetic))
        .or_else(|| unit.strip_prefix('м'));
    if let Some(after) = after
        && !after.starts_with(char::is_alphabetic)
    {
        at = line.len() - after.len();
        if line[at..].starts_with('.') {
            at += 1;
        }
    }
    at
}

/// Whether `rest`, in lowercase, after a number of kilometres makes it
/// a distance from a place: `от с. Новопичугово`, `к северу`, `на
/// Юго-Восток`. But `в сторону Воронежа` is the direction of travel.
fn is_distance(rest: &str) -> bool {
    let mut words = rest
        .split(|c: char| !c.is_alphabetic() && c != '-')
        .filter(|w| !w.is_empty());
    match words.next() {
        Some("от" | "до" | "к" | "від") => true,
        Some("на") => words.next().is_some_and(|w| {
            [
                "север",
                "юг",
                "восток",
                "запад",
                "північ",
                "південь",
                "схід",
                "захід",
            ]
            .iter()
            .any(|d| w.starts_with(d))
        }),
        _ => false,
    }
}

/// The byte offset of the last `,` or `;` in `s` outside brackets.
fn top_level_comma(s: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut found = None;
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' | ';' if depth == 0 => found = Some(i),
            _ => {}
        }
    }
    found
}

/// The byte offset of the last `(` in `s` that isn't closed in `s`.
fn unclosed_bracket(s: &str) -> Option<usize> {
    let mut open = Vec::new();
    for (i, c) in s.char_indices() {
        match c {
            '(' => open.push(i),
            ')' => {
                open.pop();
            }
            _ => {}
        }
    }
    open.pop()
}

/// The last word of `s`: its trailing letters, dots and slashes.
fn last_word(s: &str) -> &str {
    let word = s.trim_end_matches(|c: char| c.is_alphabetic() || matches!(c, '.' | '/'));
    &s[word.len()..]
}

/// The first word of `s`: its leading letters, dots and slashes, as in
/// `а/д` before `"Кола"`. Empty if a digit or a dash follows them, as
/// in the road numbers `М2` and `М-4`.
fn first_word(s: &str) -> &str {
    let rest = s.trim_start_matches(|c: char| c.is_alphabetic() || matches!(c, '.' | '/'));
    if rest.starts_with(|c: char| c.is_ascii_digit() || c == '-') {
        return "";
    }
    &s[..s.len() - rest.len()]
}

fn word_in(word: &str, list: &[&str]) -> bool {
    !word.is_empty() && list.contains(&word.trim_end_matches('.').to_lowercase().as_str())
}

/// `road` without the words around it that aren't its name: `а/д`,
/// `трасса` and the like (see [CYRILLIC_ROAD_WORDS]), the side of the
/// road, a trailing `территория`, notes in brackets without a digit
/// (`(в сторону Санкт-Петербурга)`, but not `(М-8)`), and punctuation.
fn tidy_cyrillic_road(road: &str) -> &str {
    let mut road = trim(road);
    loop {
        let before = road;
        if road.ends_with(')')
            && let Some(open) = road.rfind('(')
            && !road[open..].contains(|c: char| c.is_ascii_digit())
        {
            road = trim(&road[..open]);
        }
        let mut first = first_word(road);
        // `тер.автодорога М5 Урал`
        if let Some(dot) = first.find('.')
            && dot + 1 < first.len()
            && word_in(&first[..dot], CYRILLIC_ROAD_WORDS)
        {
            first = &first[..dot + 1];
        }
        if (word_in(first, CYRILLIC_ROAD_WORDS) || word_in(first, SIDE_WORDS))
            && (first.ends_with('.')
                || !road[first.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '-'))
        {
            road = trim(&road[first.len()..]);
        }
        let last = last_word(road);
        let head = &road[..road.len() - last.len()];
        if (word_in(last, SIDE_WORDS) || word_in(last, &["тер", "территория"]))
            && (head.is_empty() || head.ends_with(char::is_whitespace))
        {
            road = trim(head);
        }
        if road == before {
            return road;
        }
    }
}

/// Whether `road` may name a road: it has a letter, and isn't a
/// building or plot such as `д. 5`, `соор.60` or `4а`, a settlement
/// such as `с. Пичугино` or a district such as `Сальский р-н`.
fn is_cyrillic_road(road: &str) -> bool {
    use super::cyrillic::{REGION_WORDS, SETTLEMENT_WORDS};
    let first = first_word(road);
    let last = road.split_whitespace().next_back().unwrap_or_default();
    road.chars().any(char::is_alphabetic)
        && !road.starts_with(|c: char| c.is_ascii_digit())
        && !word_in(first, BUILDING_WORDS)
        && !word_in(first, SIDE_WORDS)
        && !word_in(first, SETTLEMENT_WORDS)
        && !word_in(last, REGION_WORDS)
}

/// The names under which to look up `road`, a road of a Cyrillic line:
/// `road` itself, its name in the nominative if the line gives it in
/// the genitive (`Ялуторовский тракт` for `Ялуторовского тракта`,
/// `Житомирське шосе` for `Житомирського шосе`), and `Каширское шоссе`
/// for `Каширское`, as the stations along Moscow's radial roads give it.
pub(crate) fn road_names(road: &str) -> Vec<String> {
    let mut names = vec![road.to_string()];
    if let Some(nominative) = nominative(road) {
        names.push(nominative);
    }
    let lower = road.to_lowercase();
    if !road.contains(char::is_whitespace)
        && road.chars().all(|c| matches!(c, '\u{0400}'..='\u{04FF}'))
        && (lower.ends_with("кое") || lower.ends_with("ное") || lower.ends_with("вое"))
    {
        names.push(format!("{road} шоссе"));
    }
    names
}

/// `road` in the nominative, if it ends in a road type in the genitive
/// (`тракта`, `шоссе`, `дороги`, `трассы`, `кольца`, `шосе`, `шляху`),
/// with the adjectives before it: `Старый Тобольский тракт` for `Старого
/// Тобольского тракта`.
fn nominative(road: &str) -> Option<String> {
    use Gender::*;
    // The genitive, the ending it has, the ending of the nominative,
    // the gender, and whether the word is Ukrainian.
    const NOUNS: &[(&str, &str, &str, Gender, bool)] = &[
        ("тракта", "а", "", Masculine, false),
        ("шоссе", "", "", Neuter, false),
        ("дороги", "и", "а", Feminine, false),
        ("трассы", "ы", "а", Feminine, false),
        ("кольца", "а", "о", Neuter, false),
        ("шосе", "", "", Neuter, true),
        ("шляху", "у", "", Masculine, true),
    ];
    let words: Vec<&str> = road.split_whitespace().collect();
    let (last, before) = words.split_last()?;
    let (_, genitive, ending, gender, ukrainian) = *NOUNS
        .iter()
        .find(|(noun, ..)| last.to_lowercase() == *noun)?;
    // The adjectives right before the noun.
    let mut first_adjective = before.len();
    while first_adjective > 0
        && adjective_nominative(before[first_adjective - 1], gender, ukrainian).is_some()
    {
        first_adjective -= 1;
    }
    if first_adjective == before.len() && genitive.is_empty() {
        return None;
    }
    let mut out: Vec<String> = before[..first_adjective]
        .iter()
        .map(|w| w.to_string())
        .collect();
    out.extend(
        before[first_adjective..]
            .iter()
            .filter_map(|w| adjective_nominative(w, gender, ukrainian)),
    );
    out.push(format!("{}{ending}", &last[..last.len() - genitive.len()]));
    Some(out.join(" "))
}

#[derive(Clone, Copy, PartialEq)]
enum Gender {
    Masculine,
    Neuter,
    Feminine,
}

/// The nominative of the genitive adjective `word`, for a noun of
/// `gender`: `Ялуторовский` for `Ялуторовского` (masculine), `Киевское`
/// for `Киевского` (neuter), `Минская` for `Минской` (feminine), and in
/// Ukrainian `Житомирське` for `Житомирського` (neuter). `None` if
/// `word` doesn't end as a genitive adjective.
fn adjective_nominative(word: &str, gender: Gender, ukrainian: bool) -> Option<String> {
    use Gender::*;
    let ends = |e: &str| word.ends_with(e) && word.chars().count() > e.chars().count() + 1;
    let (genitive, nominative) = match (gender, ukrainian) {
        (Masculine, false) if ends("его") => ("его", "ий"),
        (Masculine, false) if ends("ого") => {
            let stem = word.strip_suffix("ого")?;
            // `Тобольского` gives `Тобольский`, `Старого` gives `Старый`.
            let hard = !stem.ends_with(['к', 'г', 'х', 'ж', 'ш', 'ч', 'щ']);
            ("ого", if hard { "ый" } else { "ий" })
        }
        (Masculine, true) if ends("ого") => ("ого", "ий"),
        (Neuter, false) if ends("ого") => ("ого", "ое"),
        (Neuter, false) if ends("его") => ("его", "ее"),
        (Neuter, true) if ends("ого") => ("ого", "е"),
        (Feminine, _) if ends("ої") => ("ої", "а"),
        (Feminine, false) if ends("ой") => ("ой", "ая"),
        (Feminine, false) if ends("ей") => ("ей", "яя"),
        _ => return None,
    };
    Some(format!(
        "{}{nominative}",
        &word[..word.len() - genitive.len()]
    ))
}

/// The kilometre as `addr:milestone` gives it: a number in kilometres,
/// with a dot before any fraction, and without trailing zeros. `309+314`
/// (309 km and 314 m) gives `309.314`, `63.500` and `63, 5` give
/// `63.5`, `9+5` gives `9.005`. A kilometre written in Cyrillic loses
/// its words and ordinal endings: `7км+300м` gives `7.3`, `448-й км`
/// gives `448`. `None` if `km` isn't such a number.
pub(crate) fn tidy_milestone(km: &str) -> Option<String> {
    let cyrillic;
    let km = if km.contains(|c: char| matches!(c, '\u{0400}'..='\u{04FF}')) {
        // `376км.+700м` is `376+700`.
        let plus = km.contains('+');
        cyrillic = km
            .chars()
            .filter(|c| !c.is_alphabetic() && *c != '-' && !(plus && *c == '.'))
            .collect::<String>();
        cyrillic.trim_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ','))
    } else {
        km.trim()
    };
    let (whole, frac, metres) = match km.find(['.', ',', '+']) {
        Some(at) => (
            km[..at].trim(),
            km[at + 1..].trim(),
            km[at..].starts_with('+'),
        ),
        None => (km, "", false),
    };
    let all_digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || !all_digits(whole) || !all_digits(frac) || frac.len() > 3 {
        return None;
    }
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let frac = if metres {
        format!("{frac:0>3}")
    } else {
        frac.to_string()
    };
    let frac = frac.trim_end_matches('0');
    Some(if frac.is_empty() {
        whole.to_string()
    } else {
        format!("{whole}.{frac}")
    })
}

/// The road numbers in `road`, as compact keys for comparing with an
/// OSM `ref`: `ss106` for `S.S. 106`, `SS. 106` or `Loc. Marina SS
/// 106`, `n340` for `Ctra. N-340`, `br101` for `ROD BR 101 SUL`.
/// Spain's national roads come in more spellings: `n4` for `N-IV`,
/// `Carretera Nacional IV` and `Cr Nac Iv`, `n432` for `CN-432`. So
/// do Italy's: `ss96` for `Strada Statale 96`, `sp206` for `Strada
/// Provinciale 206`.
pub(crate) fn ref_keys(road: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = national_roads(road).chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        let digits: String = chars[start..i].iter().collect();
        // `М-06` in Ukraine is `М-6` elsewhere.
        let digits = match digits.trim_start_matches('0') {
            "" => "0",
            d => d,
        };
        // An optional letter after the digits, as in `N-4A`.
        let suffix = match chars.get(i).copied().and_then(ref_letter) {
            Some(c) if !chars.get(i + 1).is_some_and(|n| n.is_alphanumeric()) => c.to_string(),
            _ => String::new(),
        };
        // The letters before, over dots, spaces and a dash: `S.S. `,
        // `N-`, `BR `.
        let mut j = start;
        while j > 0 && matches!(chars[j - 1], ' ' | '-' | '.') {
            j -= 1;
        }
        let mut letters = String::new();
        while j > 0 && (ref_letter(chars[j - 1]).is_some() || chars[j - 1] == '.') {
            j -= 1;
            if let Some(letter) = ref_letter(chars[j]) {
                letters.insert(0, letter);
            }
        }
        if (1..=4).contains(&letters.len()) && (j == 0 || !chars[j - 1].is_alphanumeric()) {
            out.push(format!("{letters}{digits}{suffix}"));
        }
    }
    out
}

/// `road` with Spain's national roads and Italy's road kinds spelled
/// as their refs are: `N 4` for `Nacional IV`, `N-432` for `CN-432`,
/// `A-4` for `A-IV`, `SS 96` for `Strada Statale 96`.
fn national_roads(road: &str) -> String {
    let road = italian_roads(road);
    let road = road.as_str();
    let is_sep = |c: char| matches!(c, ' ' | '-' | '.');
    let pieces: Vec<&str> = road.split_inclusive(is_sep).collect();
    let core = |i: usize| pieces[i].trim_end_matches(is_sep);
    let next_core = |i: usize| (i + 1..pieces.len()).map(core).find(|c| !c.is_empty());
    let prev_core = |i: usize| (0..i).rev().map(core).find(|c| !c.is_empty());
    let is_national = |c: &str| matches!(c.to_lowercase().as_str(), "nacional" | "nac" | "cn");
    let mut out = String::with_capacity(road.len());
    for (i, piece) in pieces.iter().enumerate() {
        let c = core(i);
        let sep = &piece[c.len()..];
        let number = |c: Option<&str>| {
            c.is_some_and(|c| c.starts_with(|d: char| d.is_ascii_digit()) || roman(c).is_some())
        };
        if is_national(c) && number(next_core(i)) {
            out.push('N');
        } else if let Some(n) = roman(c)
            && prev_core(i).is_some_and(|p| is_national(p) || matches!(p, "N" | "A" | "n" | "a"))
        {
            out.push_str(&n.to_string());
        } else {
            out.push_str(c);
        }
        out.push_str(sep);
    }
    out
}

/// `road` with `Strada Statale` as `SS`, `Strada Provinciale` as `SP`
/// and `Strada Regionale` as `SR`, the way Italy's refs spell them.
fn italian_roads(road: &str) -> String {
    const KINDS: &[(&str, &str)] = &[
        ("strada statale ", "SS "),
        ("strada provinciale ", "SP "),
        ("strada regionale ", "SR "),
    ];
    let mut out = road.to_string();
    for (long, short) in KINDS {
        // ASCII lowercasing keeps the byte offsets.
        while let Some(i) = out.to_ascii_lowercase().find(long) {
            out.replace_range(i..i + long.len(), short);
        }
    }
    out
}

/// The value of a Roman numeral up to `L`, such as `IV` or `Iv`.
fn roman(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 6 {
        return None;
    }
    let digit = |c: char| match c.to_ascii_uppercase() {
        'I' => Some(1),
        'V' => Some(5),
        'X' => Some(10),
        'L' => Some(50),
        _ => None,
    };
    let values: Vec<u32> = s.chars().map(digit).collect::<Option<_>>()?;
    let mut total = 0;
    for (i, v) in values.iter().enumerate() {
        if values.get(i + 1).is_some_and(|next| next > v) {
            total -= *v as i64;
        } else {
            total += *v as i64;
        }
    }
    u32::try_from(total).ok().filter(|t| *t > 0)
}

/// `osm_ref`, an OSM `ref` such as `SS16`, `N-340`, `A 4` or `М-06`,
/// as a compact key like [ref_keys] makes.
pub(crate) fn ref_key(osm_ref: &str) -> String {
    let mut key = String::with_capacity(osm_ref.len());
    let chars: Vec<char> = national_roads(osm_ref)
        .chars()
        .filter_map(|c| ref_letter(c).or(c.is_ascii_digit().then_some(c)))
        .collect();
    for (i, &c) in chars.iter().enumerate() {
        // A leading zero: `М-06` is `m6`.
        let after_letter = i > 0 && !chars[i - 1].is_ascii_digit();
        if c == '0' && after_letter && chars.get(i + 1).is_some_and(char::is_ascii_digit) {
            continue;
        }
        key.push(c);
    }
    key
}

/// `c` as a letter of a road number, in lowercase: Latin letters as
/// they are, and Cyrillic ones as the Latin letters they look like, so
/// that `М-2` and `Р-254` in Cyrillic, as Russia writes its refs, match
/// `M2` and `P254` typed in Latin. `None` for other characters.
fn ref_letter(c: char) -> Option<char> {
    if c.is_ascii_alphabetic() {
        return Some(c.to_ascii_lowercase());
    }
    let latin = match c.to_lowercase().next()? {
        'а' => 'a',
        'в' => 'b',
        'е' => 'e',
        'і' => 'i',
        'к' => 'k',
        'м' => 'm',
        'н' => 'h',
        'о' => 'o',
        'р' => 'p',
        'с' => 'c',
        'т' => 't',
        'у' => 'y',
        'х' => 'x',
        _ => return None,
    };
    Some(latin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greek_milestones() {
        let s = split_greek_milestone;
        assert_eq!(
            s("5ο χλμ ΕΟ Καρδίτσας - Αθηνών"),
            Some(("ΕΟ Καρδίτσας - Αθηνών", "5"))
        );
        assert_eq!(
            s("2ο ΧΛΜ ΓΙΑΝΝΙΤΣΩΝ-ΘΕΣΣΑΛΟΝΙΚΗ"),
            Some(("ΓΙΑΝΝΙΤΣΩΝ-ΘΕΣΣΑΛΟΝΙΚΗ", "2"))
        );
        assert_eq!(
            s("17o χλμ. Λεωφόρος Λαυρίου"),
            Some(("Λεωφόρος Λαυρίου", "17"))
        );
        assert_eq!(
            s("Λεωφόρος Κ. Καραμανλή 4ο χλμ."),
            Some(("Λεωφόρος Κ. Καραμανλή", "4"))
        );
        assert_eq!(
            s("12 Xlm Eth.Odoy Thes/Nikis-Edessas"),
            Some(("Eth.Odoy Thes/Nikis-Edessas", "12"))
        );
        assert_eq!(
            s("16οΧΛΜ ΘΕΣΣΑΛΟΝΙΚΗΣ-ΠΟΛΥΓΥΡΟΥ"),
            Some(("ΘΕΣΣΑΛΟΝΙΚΗΣ-ΠΟΛΥΓΥΡΟΥ", "16"))
        );
        assert_eq!(
            s("5th Km Nat.Road Karditsas-Athinon"),
            Some(("Nat.Road Karditsas-Athinon", "5"))
        );
        assert_eq!(
            s("5.5 KM N.R.LARISSA-TRIKALA"),
            Some(("N.R.LARISSA-TRIKALA", "5.5"))
        );
        assert_eq!(
            s("Ε.Ο. Αθηνών-Λαμίας 14ο χλμ, Μεταμόρφωση, 14452"),
            Some(("Ε.Ο. Αθηνών-Λαμίας", "14"))
        );
        assert_eq!(
            s("62ο χλμ Αθηνών - Λαμίας (Αριστερός Παράδρομος), Σχηματάρι, 32009"),
            Some(("Αθηνών - Λαμίας", "62"))
        );
        assert_eq!(
            s("δρόμος Μεγάρων-Αλεποχωρίου 2-χλμ, Μέγαρα"),
            Some(("δρόμος Μεγάρων-Αλεποχωρίου", "2"))
        );
        assert_eq!(
            s("40,5 χλμ ΝΕΟ Αθηνών-Κορίνθου"),
            Some(("ΝΕΟ Αθηνών-Κορίνθου", "40,5"))
        );
        assert_eq!(
            s("41, 5 KM N.N.R.PATRAS-PIRGOS (LEFT)"),
            Some(("N.N.R.PATRAS-PIRGOS", "41, 5"))
        );
        assert_eq!(s("10, 2ND KM ATTIKI ODOS"), Some(("ATTIKI ODOS", "2")));
        assert_eq!(s("15ο χλμ Αθηνών-Λαμίας & Θηβαίδος 3"), None);
        assert_eq!(s("ΚΑΡΑΜΑΝΛΗ 146"), None);
        assert_eq!(s("Kmart 5"), None);
        assert_eq!(s("5ο χλμ"), None);
        assert_eq!(greek_km_number("80ο χλμ"), Some("80"));
        assert_eq!(greek_km_number("5th km."), Some("5"));
        assert_eq!(greek_km_number("23,1 χλμ."), Some("23,1"));
        assert_eq!(greek_km_number("15km Marathonos"), None);
        assert_eq!(greek_km_number("12"), None);
    }

    #[test]
    fn hungarian_milestones() {
        let s = split_milestone;
        assert_eq!(s("11-es út 17. km"), Some(("11-es út", "17")));
        assert_eq!(s("M1 autópálya 93. kmsz"), Some(("M1 autópálya", "93")));
        assert_eq!(s("M7 autópálya I. 83 km"), Some(("M7 autópálya", "83")));
        assert_eq!(
            s("M6 autópálya 166.km hrsz: 120/118, bal"),
            Some(("M6 autópálya", "166"))
        );
        assert_eq!(s("M0 körgyűrű 6 km"), Some(("M0 körgyűrű", "6")));
        assert_eq!(s("Pécs, 6-os főút 12 km"), Some(("6-os főút", "12")));
        assert_eq!(s("M0 12 km"), Some(("M0", "12")));
        // Not a road, or no number before `km`.
        assert_eq!(s("Fő utca 5 km"), None);
        assert_eq!(s("11-es út km"), None);
    }

    #[test]
    fn hungarian_road_refs() {
        assert_eq!(hungarian_road_ref("11-es út").as_deref(), Some("11"));
        assert_eq!(hungarian_road_ref("8-as főút").as_deref(), Some("8"));
        assert_eq!(hungarian_road_ref("6-os főút").as_deref(), Some("6"));
        assert_eq!(hungarian_road_ref("4.sz. fkl. út").as_deref(), Some("4"));
        assert_eq!(hungarian_road_ref("26. sz. főút").as_deref(), Some("26"));
        assert_eq!(hungarian_road_ref("M1 autópálya"), None);
        assert_eq!(hungarian_road_ref("Budaörsi út"), None);
    }

    #[test]
    fn milestones() {
        let s = split_milestone;
        assert_eq!(s("SS 16 KM 309+314 SNC"), Some(("SS 16", "309+314")));
        assert_eq!(s("N-630, Km 177"), Some(("N-630", "177")));
        assert_eq!(
            s("Carretera Guadalajara - Chapala, Km 17.5"),
            Some(("Carretera Guadalajara - Chapala", "17.5"))
        );
        assert_eq!(s("ROD BR 324, SN KM 12"), Some(("ROD BR 324", "12")));
        assert_eq!(
            s("ROD LIMEIRA/MOGI MIRIM SN KM 87"),
            Some(("ROD LIMEIRA/MOGI MIRIM", "87"))
        );
        assert_eq!(
            s("KM 14.5 CARRETERA AL PACIFICO"),
            Some(("CARRETERA AL PACIFICO", "14.5"))
        );
        assert_eq!(
            s("SS 148 Pontina, km 63.500"),
            Some(("SS 148 Pontina", "63.500"))
        );
        assert_eq!(
            s("S.S. QUATER DOMITIANA KM 29, 685"),
            Some(("S.S. QUATER DOMITIANA", "29, 685"))
        );
        assert_eq!(s("S.S. 75 Km 22 + 260"), Some(("S.S. 75", "22 + 260")));
        assert_eq!(
            s("Ctra. N-340, Km. 1229, 7"),
            Some(("Ctra. N-340", "1229, 7"))
        );
        assert_eq!(s("A13 - KM. 43"), Some(("A13", "43")));
        assert_eq!(s("Carretera Queretaro, Celaya Km.7"), Some(("Celaya", "7")));
        assert_eq!(
            s("RUTA NACIONAL 5 KM 263 ASCENDENTE"),
            Some(("RUTA NACIONAL 5", "263"))
        );
        assert_eq!(
            s("Bo. Hato Tejas, Calle Rossy, Esq. Carr. #2, Km 14.5"),
            Some(("Carr. #2", "14.5"))
        );
        assert_eq!(
            s("Km. 1 Autopista Orizaba-Córdoba Esq. Av. 21 S/N"),
            Some(("Autopista Orizaba-Córdoba", "1"))
        );
        assert_eq!(
            s("RUTA 8 KM 50 ESQ. ACCESO A DERQUI"),
            Some(("RUTA 8", "50"))
        );
        assert_eq!(s("3 KM. 141. CARR"), Some(("CARR", "141")));
        let corner =
            |line| split_milestone(line).and_then(|(road, _)| milestone_corner(line, road));
        assert_eq!(
            corner("RUTA 8 KM 50 ESQ. ACCESO A DERQUI"),
            Some("ACCESO A DERQUI")
        );
        assert_eq!(
            corner("Km. 1 Autopista Orizaba-Córdoba Esq. Av. 21 S/N"),
            Some("Av. 21")
        );
        assert_eq!(
            corner("Bo. Hato Tejas, Calle Rossy, Esq. Carr. #2, Km 14.5"),
            None
        );
        assert_eq!(corner("Carr 462 Esquina Carr 122 Km 0.5"), Some("Carr 122"));
        assert_eq!(
            corner("RN 38 Km 582 esq. Av. Padre José Segura"),
            Some("Av. Padre José Segura")
        );
        assert_eq!(
            corner(
                "Carretera Transpeninsular a Todos Santos (Blvd Miguel Hidalgo) km 1.5, Esquina con Blvd Puerto Chileno S/N, Col. Arcos del Sol"
            ),
            Some("Blvd Puerto Chileno")
        );
        assert_eq!(corner("ROD GO 330, SN MARGEM ESQ KM82"), None);
        assert_eq!(corner("SS 16 KM 309+314 SNC"), None);
        assert_eq!(s("862 - E.N. 201, Km 3"), Some(("E.N. 201", "3")));
        assert_eq!(s("R. Lagoa Nº 25 - E.N. 8 Km 2"), Some(("E.N. 8", "2")));
        assert_eq!(
            s("Rod Rj 124 - Via Lagos Sn Km 22, 5 - Latino Melo"),
            Some(("Rod Rj 124 - Via Lagos", "22, 5"))
        );
        assert_eq!(
            s("RODOVIA MG 260. S/N. KM 18"),
            Some(("RODOVIA MG 260", "18"))
        );
        assert_eq!(s("ROD.BR 101, S/NO., KM 8"), Some(("ROD.BR 101", "8")));
        assert_eq!(
            s("ROD BR 470 - 7000, KM 141"),
            Some(("ROD BR 470 - 7000", "141"))
        );
        assert_eq!(
            s("Estrada Do Guincho, (E.N. 247 Km 102, 8)"),
            Some(("E.N. 247", "102, 8"))
        );
        assert_eq!(s("ROD RJ 140, N 500, KM 05"), None);
        assert_eq!(
            s("AUTOPISTA TF-1 (AUTOPISTA SUR) KM 39"),
            Some(("AUTOPISTA TF-1 (AUTOPISTA SUR)", "39"))
        );
        assert_eq!(s("Rod Rio Santos, 2424, Km 8"), None);
        assert_eq!(s("Kmart Plaza 5"), None);
        assert_eq!(s("Hauptstrasse 5"), None);
        assert_eq!(s("Km 5"), None);
        assert_eq!(s("CARRETERA ANTIGUA A MINATITLAN KM"), None);
    }

    #[test]
    fn cyrillic_milestones() {
        let s = split_milestone;
        // The lines of brawer/osmdiffs#1223.
        assert_eq!(s("М2 (70 км, слева)"), Some(("М2", "70 км")));
        assert_eq!(
            s("М8 Москва-Холмогоры (226 км, слева)"),
            Some(("М8 Москва-Холмогоры", "226 км"))
        );
        assert_eq!(
            s("1109 км автомагистрали \"Дон\""),
            Some(("\"Дон\"", "1109 км"))
        );
        assert_eq!(
            s("вдоль а/д Отрадно-Ольгинское-Новокубанск-Армавир км32+900, слева"),
            Some(("Отрадно-Ольгинское-Новокубанск-Армавир", "км32+900"))
        );
        assert_eq!(
            s("автошлях Київ-Харків 45км+20м (ліворуч)"),
            Some(("Київ-Харків", "45км+20м"))
        );
        assert_eq!(
            s("20км Ялуторовского тракта"),
            Some(("Ялуторовского тракта", "20км"))
        );
        // Ordinals, the word after the number, and metres.
        assert_eq!(
            s("тер. Магистраль М-4 Дон, 448-й км (в сторону Воронежа)"),
            Some(("М-4 Дон", "448-й км"))
        );
        assert_eq!(
            s("тер. автодорога Москва-Самара, км. 305-й, зд.1"),
            Some(("Москва-Самара", "км. 305-й"))
        );
        assert_eq!(
            s("а/д «Байкал» 297 км + 250 справа, с. Пичугино"),
            Some(("«Байкал»", "297 км + 250"))
        );
        assert_eq!(
            s("Новопокровский (а/д Р-254 «Иртыш» км 997+008 м)"),
            Some(("Р-254 «Иртыш»", "км 997+008 м"))
        );
        assert_eq!(
            s("Челябинский тракт (слева, 18-й км)"),
            Some(("Челябинский тракт", "18-й км"))
        );
        assert_eq!(s("М-2 (слева, 151-й км)"), Some(("М-2", "151-й км")));
        assert_eq!(
            s("78-й км МКАД (внешняя сторона)"),
            Some(("МКАД", "78-й км"))
        );
        assert_eq!(
            s("Ростовская обл., р-н Аксайский, а/д М-4 Дон, справа, 1074 км"),
            Some(("М-4 Дон", "1074 км"))
        );
        assert_eq!(
            s("Москва, Калужское Шоссе, 45-Й Километр 4а"),
            Some(("Калужское Шоссе", "45-Й Километр"))
        );
        assert_eq!(
            s("д.Сенинские Дворики на 247 км ФАД \"Москва-Уфа\""),
            Some(("\"Москва-Уфа\"", "247 км"))
        );
        assert_eq!(
            s("Московская область, г.о.Коломна, д.Санино, тер.автодорога М5 Урал, 94-й км., зд.2"),
            Some(("М5 Урал", "94-й км"))
        );
        // A distance from a place is no kilometre.
        assert_eq!(s("Р380 (2 км от с.Новопичугово на запад, справа)"), None);
        assert_eq!(s("Шанда (5км. на Юго-Восток)"), None);
        // A street named after a kilometre, or a street and house
        // number besides the road, go to the other rules.
        assert_eq!(
            s("деревня Порошкино, ул. 117 км КАД (внешнее кольцо)"),
            None
        );
        assert_eq!(
            s("Пензенская обл., с. Трофимовка, ул. Придорожная 1а, (М5 Урал 647км справа)"),
            None
        );
        assert_eq!(s("МКАД, 4 (16 км внутренняя сторона)"), None);
        assert_eq!(s("Ярославское, 1 (40й км)"), None);
        // `КМ` for котеджне містечко, without a number.
        assert_eq!(s("вул. Озерна, 17 (біля заїзду на територію КМ)"), None);
        assert_eq!(s("г. Москва, Варшавское шоссе, д. 87"), None);
    }

    #[test]
    fn cyrillic_house_numbers() {
        let h = |line| {
            let (road, km) = split_milestone(line).unwrap();
            milestone_house_number(line, road, km)
        };
        assert_eq!(h("Москва, МКАД, 106-й километр, 1"), Some("1"));
        assert_eq!(h("Р-217 Кавказ, 344-й километр, 1, с.1"), Some("1, с.1"));
        assert_eq!(
            h("тер. автодорога Москва-Самара, км. 305-й, зд.1"),
            Some("1")
        );
        assert_eq!(h("Москва, Калужское Шоссе, 45-Й Километр 4а"), Some("4а"));
        assert_eq!(h("Краснодар-Кропоткин (4 км), 14"), Some("14"));
        assert_eq!(h("М2 (70 км, слева)"), None);
        assert_eq!(h("М8 (106 км, з/у №1)"), None);
        assert_eq!(h("SS 16 KM 309+314 SNC"), None);
    }

    #[test]
    fn cyrillic_road_names() {
        assert_eq!(
            road_names("Ялуторовского тракта"),
            ["Ялуторовского тракта", "Ялуторовский тракт"]
        );
        assert_eq!(
            road_names("Старого Тобольского тракта"),
            ["Старого Тобольского тракта", "Старый Тобольский тракт"]
        );
        assert_eq!(
            road_names("Киевского шоссе"),
            ["Киевского шоссе", "Киевское шоссе"]
        );
        assert_eq!(
            road_names("Житомирського шосе"),
            ["Житомирського шосе", "Житомирське шосе"]
        );
        assert_eq!(
            road_names("Минской трассы"),
            ["Минской трассы", "Минская трасса"]
        );
        assert_eq!(road_names("Каширское"), ["Каширское", "Каширское шоссе"]);
        assert_eq!(road_names("Каширское шоссе"), ["Каширское шоссе"]);
        assert_eq!(road_names("М-4 Дон"), ["М-4 Дон"]);
        assert_eq!(road_names("N-630"), ["N-630"]);
    }

    #[test]
    fn tidy() {
        let t = |s| tidy_milestone(s);
        assert_eq!(t("309+314").as_deref(), Some("309.314"));
        assert_eq!(t("63.500").as_deref(), Some("63.5"));
        assert_eq!(t("29, 685").as_deref(), Some("29.685"));
        assert_eq!(t("22 + 260").as_deref(), Some("22.26"));
        assert_eq!(t("9+5").as_deref(), Some("9.005"));
        assert_eq!(t("1148, 00").as_deref(), Some("1148"));
        assert_eq!(t("012").as_deref(), Some("12"));
        assert_eq!(t("0.8").as_deref(), Some("0.8"));
        assert_eq!(t("12a"), None);
        assert_eq!(t("70 км").as_deref(), Some("70"));
        assert_eq!(t("448-й км").as_deref(), Some("448"));
        assert_eq!(t("км. 305-й").as_deref(), Some("305"));
        assert_eq!(t("7км+300м").as_deref(), Some("7.3"));
        assert_eq!(t("297 км + 250").as_deref(), Some("297.25"));
        assert_eq!(t("км 997+008 м").as_deref(), Some("997.008"));
        assert_eq!(t("376км.+700м").as_deref(), Some("376.7"));
        assert_eq!(t("167,6 км").as_deref(), Some("167.6"));
    }

    #[test]
    fn refs() {
        assert_eq!(ref_keys("S.S. 106"), ["ss106"]);
        assert_eq!(ref_keys("Loc. Marina SS 106"), ["ss106"]);
        assert_eq!(ref_keys("Ctra. N-340"), ["n340"]);
        assert_eq!(ref_keys("ROD BR 101 SUL"), ["br101"]);
        assert_eq!(ref_keys("N-4A"), ["n4a"]);
        assert_eq!(ref_keys("N-IV"), ["n4"]);
        assert_eq!(ref_keys("Carretera Nacional IV"), ["n4"]);
        assert_eq!(ref_keys("Cr Nac Iv"), ["n4"]);
        assert_eq!(ref_keys("Ctra. Nac. 550"), ["n550"]);
        assert_eq!(ref_keys("CR CN-432"), ["n432"]);
        assert_eq!(ref_keys("Carretera A-IV"), ["a4"]);
        assert_eq!(ref_keys("N-I"), ["n1"]);
        assert!(ref_keys("Via Vittorio Emanuele II").is_empty());
        assert_eq!(ref_keys("Strada Statale 96"), ["ss96"]);
        assert_eq!(ref_keys("strada provinciale 206"), ["sp206"]);
        assert_eq!(ref_key("N-IV"), "n4");
        assert_eq!(ref_keys("A13"), ["a13"]);
        assert!(ref_keys("Carretera Guadalajara").is_empty());
        assert_eq!(ref_key("SS16"), "ss16");
        assert_eq!(ref_key("N-340"), "n340");
        assert_eq!(ref_key("A 4"), "a4");
        // Cyrillic refs, as Russia and Ukraine write them, match refs
        // in Latin letters.
        assert_eq!(ref_keys("М2"), ["m2"]);
        assert_eq!(ref_keys("ФАД М-11"), ["m11"]);
        assert_eq!(ref_keys("а/д Р297(б.М58) 'Амур'"), ["p297"]);
        assert_eq!(ref_key("М-2"), "m2");
        assert_eq!(ref_key("M2"), "m2");
        assert_eq!(ref_key("Р-254"), "p254");
        assert_eq!(ref_key("М-06"), "m6");
        assert_eq!(ref_keys("М6"), ["m6"]);
        assert!(ref_keys("Дон-1").is_empty());
    }
}
