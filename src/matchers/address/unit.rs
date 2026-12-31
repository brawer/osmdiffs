//! Units in a one-line address, for `addr:unit`: `Shop 22` in `Cnr
//! Easton Rd & Golden Hwy, Shop 22, Evaton Mall`, `Ste 100` in `123
//! Main St Ste 100`, `LOJA 01` in `Av. Paulista, 1000, LOJA 01`. See
//! [brawer/osmdiffs#1197](https://github.com/brawer/osmdiffs/issues/1197)
//! and "Units" in `docs/notes/2026-12-11-address-formats.md`.

use super::portuguese::FLOOR_WORDS;

/// Words that start a unit, before its number: `Shop 22`, `Suite 100`,
/// `LOJA 01`, `Local 3`, `lok. U1`. Lowercase, without a trailing dot.
///
/// This is the part of `split::UNIT_WORDS` that names a unit in the
/// sense of `addr:unit`. Floors and levels (`Level 2`, `piso`) would go
/// to `addr:floor`, and blocks and lots (`Manzana 054`, `Quadra 07`,
/// `Lot 5`) are parts of the address of their own. `Box` is mostly a
/// post box, `Store 1234` the number of a store in its chain, `SH 7`
/// a state highway, `RM 1431` a Texas ranch-to-market road (and `RM13`
/// a British postcode), and `Apt` an airport in Spain or an apartment
/// building in Turkey. `Bureau` is Québec's suite (`bureau 8`), and
/// `Un.` takes its dot, since `un` is a word in French and Spanish.
const UNIT_WORDS: &[&str] = &[
    "apartment",
    "bureau",
    "flat",
    "kiosk",
    "lj",
    "local",
    "locales",
    "loja",
    "lojas",
    "lok",
    "lokal",
    "room",
    "sala",
    "salas",
    "shop",
    "shops",
    "space",
    "spc",
    "ste",
    "suite",
    "suites",
    "tenancy",
    "unit",
    "units",
];

/// Words between a unit word and its number: `Shop No. 5`, `Suite #
/// 100`, `Loja nº 01`. Lowercase.
const NUMBER_SIGNS: &[&str] = &[
    "#", "n°", "nº", "no", "no.", "nr", "nr.", "num", "num.", "number",
];

/// Signs of a number with nothing between them and the number: `Suite
/// #100`, `Loja nº1`.
const GLUED_SIGNS: &[&str] = &["#", "nº", "n°", "Nº", "N°", "n.º", "n.°", "N.º", "N.°"];

/// Words between the numbers of several units: `Shop 4 & 5`, `LOJA
/// 2013 E 2014`, `Locales 3 y 4`, `lok. U25 i U26`. Lowercase.
const JOIN_WORDS: &[&str] = &["&", "+", "/", "and", "e", "et", "i", "y"];

/// A unit found in a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Unit<'a> {
    /// All of the unit in the line, with its word: `Shop No. 7 & 8`.
    pub(crate) text: &'a str,
    /// The unit's numbers as written, without its word: `L48`, or `7`
    /// and `8` for `Shop No. 7 & 8`.
    pub(crate) values: Vec<&'a str>,
}

/// Characters that end a word in addition to whitespace.
fn is_separator(c: char) -> bool {
    matches!(c, ',' | ';' | '(' | ')' | '[' | ']' | '|')
}

/// Whether `word`, without a trailing `.` or `:`, is a unit number:
/// `22`, `L48`, `22D`, `100-B`, `L47-L47A`, `0.13A`, `217/219`, `5&6`,
/// `B29+30+31`, or a
/// single capital letter (`Unit B`). Ordinals (`2nd`) are floors.
pub(super) fn is_unit_number(word: &str) -> bool {
    let word = word.trim_end_matches(['.', ':', '/', '-']);
    let Some(first) = word.chars().next() else {
        return false;
    };
    if !first.is_alphanumeric()
        || !word
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '/' | '.' | '&' | '+'))
    {
        return false;
    }
    if word.chars().count() == 1 {
        return first.is_ascii_digit() || first.is_uppercase();
    }
    // `D&E`, `A+B`: several units by their letters.
    if word.contains(['&', '+'])
        && word
            .split(['&', '+'])
            .all(|p| p.chars().count() == 1 && p.chars().all(|c| c.is_ascii_uppercase()))
    {
        return true;
    }
    let lower = word.to_lowercase();
    let digits = lower.bytes().take_while(u8::is_ascii_digit).count();
    let ordinal = digits > 0 && matches!(&lower[digits..], "st" | "nd" | "rd" | "th" | "º" | "ª");
    word.bytes().any(|b| b.is_ascii_digit()) && !ordinal
}

/// If `word` is a unit word with its number glued to it, as in `LJ14`,
/// `Loja3`, `lok.10U`, `Lj.131` or `Unit#004`, the byte offset of the
/// number. Without a `.`, `:` or `#` between them, the number must
/// start with a digit, so that `UNITY` is no unit.
fn glued_number(word: &str, base_words: &[&str], more_words: &[&str]) -> Option<usize> {
    base_words
        .iter()
        .chain(more_words)
        .filter(|u| {
            word.get(..u.len())
                .is_some_and(|w| w.eq_ignore_ascii_case(u))
        })
        .filter_map(|u| {
            let rest = &word[u.len()..];
            let number = rest.trim_start_matches(['.', ':', '#']);
            let ok = is_unit_number(number)
                && (number.len() < rest.len() || number.starts_with(|c: char| c.is_ascii_digit()));
            ok.then_some(word.len() - number.len())
        })
        .min()
}

/// The numbers in `value`, the numbers of a unit as written: `7`
/// and `8` for `7 & 8`, `2013 E 2014` or `192/ 193`; `B29`, `30` and
/// `31` for `B29+30+31`. A `/` inside a word stays, as in `217/219`,
/// which may be one unit or two.
fn numbers(value: &str) -> Vec<&str> {
    value
        .split_whitespace()
        .filter(|w| !JOIN_WORDS.contains(&w.to_lowercase().as_str()))
        .flat_map(|w| w.trim_end_matches('/').split(['&', '+']))
        .filter(|n| !n.is_empty())
        .collect()
}

/// The words of `line`, split at whitespace and [is_separator], as
/// byte ranges.
fn words(line: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in line.char_indices() {
        if c.is_whitespace() || is_separator(c) {
            if let Some(s) = start.take() {
                out.push((s, i));
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(s) = start {
        out.push((s, line.len()));
    }
    out
}

/// The units in `line`, outside the slices of `used` (the street and
/// house number that the line was split into): `Shop 22` gives `22`,
/// `Shop L48` gives `L48`, `Shop No. 7 & 8` gives `7 & 8`. A unit word
/// needs a number after it, so `Rue Ste Catherine` and `Unit Road`
/// have none. If the numbers of a unit run into `used`, as `Unit 5 E
/// 5th St` might, only those before it are taken.
pub(crate) fn units<'a>(line: &'a str, used: &[&str]) -> Vec<Unit<'a>> {
    units_with(line, used, &[])
}

/// Like [units], but with the unit words `more_words` of some country
/// too, lowercase and without a trailing dot, such as Brazil's `box`.
pub(crate) fn units_with<'a>(line: &'a str, used: &[&str], more_words: &[&str]) -> Vec<Unit<'a>> {
    find_units(line, used, UNIT_WORDS, more_words, false)
}

/// Like [units_with], but as units are written in Brazil and Portugal,
/// where the numbers of several units may also follow one another with
/// only spaces between them: `LOJA 02 04`, `LOJA 20 21 36 E 37`, `LJS
/// 01 02 03 E 04`. Each such number must have as many digits as the
/// one before it, and be larger, so that `Loja 5 2750 Cascais`, with
/// an old postcode after it, is only shop 5.
pub(crate) fn units_in_sequence<'a>(
    line: &'a str,
    used: &[&str],
    more_words: &[&str],
) -> Vec<Unit<'a>> {
    find_units(line, used, UNIT_WORDS, more_words, true)
}

/// Like [units_in_sequence], but for `words` alone and none of
/// [UNIT_WORDS]: the blocks (`QD 5`) and plots (`LT 12`, `Lotes 3 e
/// 4`) of Brazil and Portugal.
pub(crate) fn numbered<'a>(line: &'a str, used: &[&str], words: &[&str]) -> Vec<Unit<'a>> {
    find_units(line, used, &[], words, true)
}

/// The units of [units_with] and [units_in_sequence], by the words in
/// `base` and `more_words`. If `in_sequence`, numbers with only
/// spaces between them may be several units, as [units_in_sequence]
/// says.
fn find_units<'a>(
    line: &'a str,
    used: &[&str],
    base_words: &[&str],
    more_words: &[&str],
    in_sequence: bool,
) -> Vec<Unit<'a>> {
    let base = line.as_ptr() as usize;
    let used: Vec<(usize, usize)> = used
        .iter()
        .map(|u| {
            let at = (u.as_ptr() as usize).wrapping_sub(base);
            (at, at + u.len())
        })
        .filter(|&(s, e)| e <= line.len() && s <= e)
        .collect();
    let overlaps = |s: usize, e: usize| used.iter().any(|&(us, ue)| s < ue && us < e);
    let words = words(line);
    let text = |k: usize| &line[words[k].0..words[k].1];
    let lower = |k: usize| text(k).to_lowercase();
    // Whether words `k` and `k + 1` are apart by whitespace only.
    let adjacent = |k: usize| {
        words
            .get(k + 1)
            .is_some_and(|&(next, _)| line[words[k].1..next].chars().all(char::is_whitespace))
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let word = lower(i);
        // `Suite# 105`, `Un. 113`
        let word = word.trim_end_matches(['.', ':', '#']);
        let is_word = base_words.contains(&word)
            || more_words.contains(&word)
            || (word == "un" && text(i).ends_with('.') && base_words.contains(&"unit"));
        // The word with the unit's number, and where that starts.
        let (first, value_start) = if is_word && adjacent(i) {
            let mut first = i + 1;
            // `LOJA N. 104`, but `Shop N, 104`
            let is_sign = NUMBER_SIGNS.contains(&lower(first).as_str())
                || (matches!(lower(first).as_str(), "n." | "n.º" | "n.°")
                    && words.get(first + 1).is_some_and(|&(s, _)| {
                        line[s..].starts_with(|c: char| c.is_ascii_digit())
                    }));
            if is_sign && adjacent(first) {
                first += 1;
            }
            // `Suite #100`, `Loja nº1`
            let number = GLUED_SIGNS
                .iter()
                .find_map(|sign| {
                    text(first)
                        .strip_prefix(sign)
                        .filter(|n| *sign == "#" || n.starts_with(|c: char| c.is_ascii_digit()))
                })
                .unwrap_or(text(first));
            if !is_unit_number(number) {
                i += 1;
                continue;
            }
            (first, words[first].1 - number.len())
        } else if let Some(at) = glued_number(text(i), base_words, more_words) {
            (i, words[i].0 + at)
        } else {
            i += 1;
            continue;
        };
        // The last word of each way the unit may end, longest last:
        // `7`, `7 & 8`.
        let mut ends = vec![first];
        let mut k = first;
        loop {
            let joined_by_word = adjacent(k)
                && JOIN_WORDS.contains(&lower(k + 1).as_str())
                && adjacent(k + 1)
                && is_unit_number(text(k + 2))
                && text(k + 2).bytes().any(|b| b.is_ascii_digit());
            // `Local 192/ 193`
            let joined_by_sign = text(k).ends_with(['/', '&', '+'])
                && adjacent(k)
                && is_unit_number(text(k + 1))
                && text(k + 1).bytes().any(|b| b.is_ascii_digit());
            // `LOJA 20 21`: as many digits, and larger.
            let digits = |w: &str| !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit());
            let joined_by_space = in_sequence
                && adjacent(k)
                && digits(text(k))
                && digits(text(k + 1))
                && text(k + 1).len() == text(k).len()
                && text(k + 1).parse::<u32>().ok() > text(k).parse::<u32>().ok()
                // Not the floor of `LOJA 1 2 ANDAR`.
                && !(adjacent(k + 1)
                    && FLOOR_WORDS.contains(&lower(k + 2).trim_end_matches('.')));
            if joined_by_word {
                k += 2;
            } else if joined_by_sign || joined_by_space {
                k += 1;
            } else {
                break;
            }
            ends.push(k);
        }
        let start = words[i].0;
        let found = ends.iter().rev().find_map(|&last| {
            let mut end = words[last].0 + text(last).trim_end_matches(['.', ':', '/', '-']).len();
            // Australia's `Unit 1/89 Norseman Approach` is unit 1 at
            // number 89 (and `Shop T40/533-555 High Street` shop T40 at
            // numbers 533 to 555), unlike `Shop 217/219` at the end of
            // a part or `Lj.213/214 Coimbra Shopping` in Portugal.
            if last == first
                && matches!(word, "unit" | "shop" | "suite")
                && adjacent(last)
                && text(last + 1).starts_with(char::is_alphabetic)
                && let Some((unit, number)) = line[value_start..end].split_once('/')
                && !unit.is_empty()
                && !number.is_empty()
                && number.starts_with(|c: char| c.is_ascii_digit())
                && number.bytes().all(|b| b.is_ascii_digit() || b == b'-')
            {
                end = value_start + unit.len();
            }
            (!overlaps(start, end)).then_some((last, end))
        });
        match found {
            Some((last, end)) => {
                out.push(Unit {
                    text: &line[start..end],
                    values: numbers(&line[value_start..end]),
                });
                i = last + 1;
            }
            None => i += 1,
        }
    }
    out
}

/// Units written as `#` and a number, without a unit word, as in the
/// US and Canada: `#100` in `121 Cheshire Ln #100`, `# B` in `2957
/// Santa Patricia Ct # B`, `#2` in `#2, 1140 Richmond Ave`. Outside
/// the slices of `used`, the street, house number and units already
/// found. So that a store number such as `Wal-Mart #1866` isn't taken
/// for a unit, the unit must come right after a slice of `used`, with
/// nothing but spaces, commas or dots between them, or start the line
/// right before one, with nothing but spaces, commas or hyphens
/// between them. Callers use this only where `#` marks units; in
/// Colombia, `Calle 5 # 10-20` is a house number.
pub(crate) fn hash_units<'a>(line: &'a str, used: &[&str]) -> Vec<Unit<'a>> {
    let base = line.as_ptr() as usize;
    let mut used: Vec<(usize, usize)> = used
        .iter()
        .map(|u| {
            let at = (u.as_ptr() as usize).wrapping_sub(base);
            (at, at + u.len())
        })
        .filter(|&(s, e)| e <= line.len() && s < e)
        .collect();
    let words = words(line);
    let text = |k: usize| &line[words[k].0..words[k].1];
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let start = words[i].0;
        // `#100`, or `# 100` as two words.
        let (last, number) = match text(i).strip_prefix('#') {
            Some("")
                if i + 1 < words.len()
                    && line[words[i].1..words[i + 1].0]
                        .chars()
                        .all(char::is_whitespace) =>
            {
                (i + 1, text(i + 1))
            }
            Some(rest) if !rest.is_empty() => (i, rest),
            _ => {
                i += 1;
                continue;
            }
        };
        let number_len = number.trim_end_matches(['.', ':', '/', '-']).len();
        let end = words[last].1 - (number.len() - number_len);
        let number = &line[end - number_len..end];
        let overlaps = used.iter().any(|&(s, e)| start < e && s < end);
        let after_used = used
            .iter()
            .filter(|&&(_, e)| e <= start)
            .max_by_key(|&&(_, e)| e)
            .is_some_and(|&(_, e)| {
                line[e..start]
                    .chars()
                    .all(|c| c.is_whitespace() || matches!(c, ',' | '.'))
            });
        let before_used = line[..start].trim().is_empty()
            && used
                .iter()
                .filter(|&&(s, _)| s >= end)
                .min_by_key(|&&(s, _)| s)
                .is_some_and(|&(s, _)| {
                    line[end..s]
                        .chars()
                        .all(|c| c.is_whitespace() || matches!(c, ',' | '-'))
                });
        if !overlaps && is_unit_number(number) && (after_used || before_used) {
            out.push(Unit {
                text: &line[start..end],
                values: numbers(number),
            });
            used.push((start, end));
        }
        i = last + 1;
    }
    out
}

/// Units written as nothing but their number or letter, as a comma
/// part of their own, as in the US and Canada: `105` in `1501 50 Ave,
/// 105`, `202` in `202, 2960 Dunmore Road SE`, `B` in `1330 Wayzata
/// Blvd, B`. Outside the slices of `used`, the street, house number
/// and units already found. Like [hash_units], the part must come
/// right after a slice of `used`, with nothing but spaces and a comma
/// between them, or start the line right before one; and it must be a
/// [unit number](is_unit_number) of at most four characters, so that a
/// ZIP code (`55305`) isn't taken for a unit; and not `0`, nor a
/// direction (`S`). Since nothing says that
/// it is a unit, callers should flag it for a reviewer
/// ([brawer/osmdiffs#1272](https://github.com/brawer/osmdiffs/issues/1272)).
pub(crate) fn bare_units<'a>(line: &'a str, used: &[&str]) -> Vec<Unit<'a>> {
    let base = line.as_ptr() as usize;
    let mut used: Vec<(usize, usize)> = used
        .iter()
        .map(|u| {
            let at = (u.as_ptr() as usize).wrapping_sub(base);
            (at, at + u.len())
        })
        .filter(|&(s, e)| e <= line.len() && s < e)
        .collect();
    let mut out = Vec::new();
    let mut at = 0;
    for part in line.split(',') {
        let part_start = at;
        at += part.len() + 1;
        let text = part.trim();
        if text.is_empty() {
            continue;
        }
        let start = part_start + (part.len() - part.trim_start().len());
        let end = start + text.len();
        let number = text.trim_end_matches('.');
        // Not `0`, nor a direction such as `S` in `1880 Winton Road, S.`
        let is_unit = number.chars().count() <= 4
            && !matches!(number, "0" | "N" | "S" | "E" | "W")
            && !number.contains(char::is_whitespace)
            && is_unit_number(number)
            && !number.contains(['/', '&', '+', '.']);
        if !is_unit || used.iter().any(|&(s, e)| start < e && s < end) {
            continue;
        }
        let after_used = used
            .iter()
            .filter(|&&(_, e)| e <= start)
            .max_by_key(|&&(_, e)| e)
            .is_some_and(|&(_, e)| {
                let between = &line[e..start];
                between.contains(',')
                    && between
                        .chars()
                        .all(|c| c.is_whitespace() || matches!(c, ',' | '.'))
            });
        let before_used = line[..start].trim().is_empty()
            && used
                .iter()
                .filter(|&&(s, _)| s >= end)
                .min_by_key(|&&(s, _)| s)
                .is_some_and(|&(s, _)| {
                    let between = &line[end..s];
                    between.contains(',') && between.chars().all(|c| c.is_whitespace() || c == ',')
                });
        if after_used || before_used {
            out.push(Unit {
                text: &line[start..start + number.len()],
                values: vec![number],
            });
            used.push((start, end));
        }
    }
    out
}

/// Words that name a building of a site, before its number or letter:
/// `Bldg B`, `Building 2`, `BLDG 1300`, `Tower U`. Lowercase, without
/// a trailing dot.
const BUILDING_WORDS: &[&str] = &["bldg", "bld", "building", "tower", "twr"];

/// The buildings in `line`, outside the slices of `used`, for
/// `addr:building`: `Bldg B` gives `B`, `Building #3` gives `3`, and
/// `Bldg. E305` gives `E305`. The word needs a [unit
/// number](is_unit_number) after it, so `Tower Road` and `Trump Tower`
/// have none
/// ([brawer/osmdiffs#1272](https://github.com/brawer/osmdiffs/issues/1272)).
/// `more_words` are the words of some country besides [BUILDING_WORDS],
/// such as Brazil's `bloco`.
pub(crate) fn buildings<'a>(line: &'a str, used: &[&str], more_words: &[&str]) -> Vec<Unit<'a>> {
    let base = line.as_ptr() as usize;
    let used: Vec<(usize, usize)> = used
        .iter()
        .map(|u| {
            let at = (u.as_ptr() as usize).wrapping_sub(base);
            (at, at + u.len())
        })
        .filter(|&(s, e)| e <= line.len() && s <= e)
        .collect();
    let words = words(line);
    let text = |k: usize| &line[words[k].0..words[k].1];
    let adjacent = |k: usize| {
        words
            .get(k + 1)
            .is_some_and(|&(next, _)| line[words[k].1..next].chars().all(char::is_whitespace))
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let word = text(i).to_lowercase();
        let word = word.trim_end_matches('.');
        if !(BUILDING_WORDS.contains(&word) || more_words.contains(&word)) || !adjacent(i) {
            i += 1;
            continue;
        }
        let mut k = i + 1;
        if NUMBER_SIGNS.contains(&text(k).to_lowercase().as_str()) && adjacent(k) {
            k += 1;
        }
        let number = text(k).strip_prefix('#').unwrap_or(text(k));
        let number = number.trim_end_matches(['.', ':']);
        let start = words[i].0;
        let end = words[k].0 + text(k).len()
            - (text(k).len() - text(k).trim_end_matches(['.', ':']).len());
        let overlaps = used.iter().any(|&(s, e)| start < e && s < end);
        if is_unit_number(number) && !number.contains(['/', '&', '+']) && !overlaps {
            out.push(Unit {
                text: &line[start..end],
                values: vec![number],
            });
            i = k + 1;
        } else {
            i += 1;
        }
    }
    out
}

/// A Canadian house number with its unit in front, as Canada Post
/// writes them: `250-1765` in `250-1765 Sprucewood Ave` is unit `250`
/// at number `1765`, and `5A-2401` is unit `5A` at `2401`. Returns the
/// unit and the number. A range of house numbers, such as `469-471`
/// or `1865-1871` (as many digits, the same parity, at most 100
/// apart), is no unit; neither is a value in any other form. In the
/// 2026-12-09 run, OSM's number was the second one for 567 of 632
/// such Canadian addresses whose matched OSM feature has a number.
pub(crate) fn canadian_unit_civic(housenumber: &str) -> Option<(&str, &str)> {
    let (unit, number) = housenumber.split_once('-')?;
    let (unit, number) = (unit.trim(), number.trim());
    let digits = |s: &str| s.bytes().filter(u8::is_ascii_digit).count();
    let is_unit = |s: &str| {
        let core = s.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        let core = core.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        !core.is_empty() && core.bytes().all(|b| b.is_ascii_digit()) && s.len() - core.len() <= 1
    };
    let is_number = |s: &str| {
        let core = s.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        !core.is_empty() && core.bytes().all(|b| b.is_ascii_digit()) && s.len() - core.len() <= 1
    };
    if !is_unit(unit) || !is_number(number) {
        return None;
    }
    if let (Ok(a), Ok(b)) = (unit.parse::<u32>(), number.parse::<u32>())
        && digits(unit) == digits(number)
        && a % 2 == b % 2
        && a.abs_diff(b) <= 100
    {
        return None;
    }
    Some((unit, number))
}

/// ATP's own `addr:unit`, as OSM would write it: its units with their
/// word in the one spelling of [DESIGNATORS], joined by `;` and without
/// repeats, as [unit_labels] gives them for a line
/// ([brawer/osmdiffs#1301](https://github.com/brawer/osmdiffs/issues/1301)).
/// `Ste. 100` gives `Suite 100`, `Shop No. 7 & 8` gives `Shop 7;Shop
/// 8`, `LOJA 01` gives `Loja 01`, and a bare `#4` gives `4`.
/// Otherwise, as when there is no unit word (`100`, `7;8`), or when
/// the value has more than its units (`Level 2, Shop 5`, `Suite 100
/// Westfield`), the value is kept, trimmed, so that a floor or a
/// building's name isn't lost
/// ([brawer/osmdiffs#1207](https://github.com/brawer/osmdiffs/issues/1207)).
pub(crate) fn osm_unit(value: &str) -> String {
    parse_unit(value, true).unwrap_or_else(|| value.trim().to_string())
}

/// The words of units, with the one spelling that they get in
/// `addr:unit`, per word and language: `Ste 104` and `Suite# 104` are
/// `Suite 104`, `LOJA 01` and `Lj.01` are `Loja 01`, and `lokal 5` is
/// `lok. 5`. The
/// [addr:unit](https://wiki.openstreetmap.org/wiki/Key:addr:unit) wiki
/// page allows the value as written locally, and with only the number
/// a data user can't tell a suite from a shop or a room when
/// formatting the address
/// ([brawer/osmdiffs#1294](https://github.com/brawer/osmdiffs/issues/1294),
/// [brawer/osmdiffs#1301](https://github.com/brawer/osmdiffs/issues/1301)).
/// The spellings are the most common ones of `addr:unit` in taginfo,
/// 2026-12-28: `Loja` 1,525 against `loja` 35, `Sala` 262 against 16,
/// `Local` 583 against 108 and `LOCAL` 26, `Flat` 368 against 22.
/// Québec writes `bureau` in lowercase, as French writes `rue`, and
/// Polish addresses `lok.`, as the lines of AllThePlaces do. Lowercase.
const DESIGNATORS: &[(&str, &str)] = &[
    ("apartment", "Apartment"),
    ("apt", "Apartment"),
    ("box", "Box"),
    ("boxes", "Box"),
    ("bureau", "bureau"),
    ("cj", "Conjunto"),
    ("conj", "Conjunto"),
    ("flat", "Flat"),
    ("fracao", "Fração"),
    ("fraccao", "Fração"),
    ("fracção", "Fração"),
    ("fração", "Fração"),
    ("kiosk", "Kiosk"),
    ("lj", "Loja"),
    ("ljs", "Loja"),
    ("local", "Local"),
    ("locales", "Local"),
    ("loj", "Loja"),
    ("loja", "Loja"),
    ("lojas", "Loja"),
    ("lok", "lok."),
    ("lokal", "lok."),
    ("luc", "LUC"),
    ("quiosque", "Quiosque"),
    ("rm", "Room"),
    ("room", "Room"),
    ("sala", "Sala"),
    ("salas", "Sala"),
    ("shop", "Shop"),
    ("shops", "Shop"),
    ("sl", "Sala"),
    ("space", "Space"),
    ("spc", "Space"),
    ("ste", "Suite"),
    ("suc", "SUC"),
    ("suite", "Suite"),
    ("suites", "Suite"),
    ("tenancy", "Tenancy"),
    ("un.", "Unit"),
    ("unit", "Unit"),
    ("units", "Unit"),
    ("ut", "Unit"),
];

/// The word that `text`, a unit as written, starts with, in the one
/// spelling of [DESIGNATORS]: `Suite` for `Ste 104`, `STE B`, `Ste104`
/// or `Suite# 5`, `Loja` for `LJ14`. `None` for a bare unit, such as
/// `#100` or `200`.
pub(crate) fn designator(text: &str) -> Option<&'static str> {
    DESIGNATORS
        .iter()
        .filter(|(word, _)| {
            text.get(..word.len())
                .is_some_and(|t| t.eq_ignore_ascii_case(word))
                && !text[word.len()..].starts_with(char::is_alphabetic)
        })
        .max_by_key(|(word, _)| word.len())
        .map(|(_, spelling)| *spelling)
}

/// The values of `found` for `addr:unit`, each once: the numbers as
/// written, with the unit's word before them if it has one of
/// [DESIGNATORS] (`Suite 104`, `Shop 7` and `Shop 8` for `Shop 7 & 8`).
/// A number given twice, as in `Ste 100, #100`, is kept once, with its
/// word if one of them has it.
pub(crate) fn unit_labels(found: &[Unit]) -> Vec<String> {
    labels(found, true)
}

/// [unit_labels], or only the numbers if not `keep_words`.
fn labels(found: &[Unit], keep_words: bool) -> Vec<String> {
    let mut out: Vec<(&str, String)> = Vec::new();
    for unit in found {
        let word = designator(unit.text).filter(|_| keep_words);
        for value in &unit.values {
            let label = word.map_or_else(|| value.to_string(), |w| format!("{w} {value}"));
            match out.iter_mut().find(|(v, _)| v.eq_ignore_ascii_case(value)) {
                Some((_, l)) if word.is_some() && l.as_str() == *value => *l = label,
                Some(_) => {}
                None => out.push((value, label)),
            }
        }
    }
    out.into_iter().map(|(_, label)| label).collect()
}

/// ATP's `addr:unit` as [osm_unit] writes it, or `None` if it isn't
/// understood: if it is neither only unit numbers (`100`, `L48`, `7;8`,
/// `#4`) nor only units with their word (`Suite 100`, `Shop 7 & 8`), as
/// `Level 2`, `Westfield` and `Level 2, Shop 5`. If `keep_words`, units
/// keep their word, as [unit_labels] writes them.
fn parse_unit(value: &str, keep_words: bool) -> Option<String> {
    let value = value.trim();
    // `#160`, `#5 & 6`, as `Unit #160` would be read, but bare.
    if let Some(rest) = value.strip_prefix('#') {
        return parse_unit(&format!("Unit {}", rest.trim_start()), false);
    }
    let found = units(value, &[]);
    if found.is_empty() {
        let numbers = value
            .split(';')
            .map(str::trim)
            .all(|v| !v.contains(char::is_whitespace) && is_unit_number(v));
        return numbers.then(|| value.to_string());
    }
    let base = value.as_ptr() as usize;
    let mut rest = String::new();
    let mut at = 0;
    for unit in &found {
        let start = unit.text.as_ptr() as usize - base;
        rest.push_str(&value[at..start]);
        rest.push(' ');
        at = start + unit.text.len();
    }
    rest.push_str(&value[at..]);
    let only_units = rest
        .split(|c: char| c.is_whitespace() || is_separator(c))
        .all(|w| w.is_empty() || JOIN_WORDS.contains(&w.to_lowercase().as_str()));
    if !only_units {
        return None;
    }
    Some(labels(&found, keep_words).join(";"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The units of `line`, each with its numbers joined by `;`.
    fn values(line: &str, used: &[&str]) -> Vec<String> {
        units(line, used)
            .into_iter()
            .map(|u| u.values.join(";"))
            .collect()
    }

    // The test addresses below are from AllThePlaces, run 2026-12-09.

    #[test]
    fn units_as_written() {
        let line = "Cnr Easton Rd & Golden Hwy, Shop 22, Evaton Mall";
        assert_eq!(
            units(line, &[]),
            [Unit {
                text: "Shop 22",
                values: vec!["22"]
            }]
        );
        assert_eq!(values("Shop L48, Mall of Africa", &[]), ["L48"]);
        assert_eq!(values("SHOP 23A, SHOPRITE CENTRE", &[]), ["23A"]);
        assert_eq!(values("123 Main St Ste 100", &[]), ["100"]);
        assert_eq!(values("123 Main St Ste. 100", &[]), ["100"]);
        assert_eq!(values("123 Main St, Suite #100", &[]), ["100"]);
        assert_eq!(values("123 Main St Suite # 100", &[]), ["100"]);
        assert_eq!(values("Unit 4a Bradley Park", &[]), ["4a"]);
        assert_eq!(values("Unit B, Deacon Road", &[]), ["B"]);
        assert_eq!(values("Shop 217/219", &[]), ["217/219"]);
        assert_eq!(values("Shop 217/219, Main Mall", &[]), ["217/219"]);
        assert_eq!(values("Unit 1/89 Norseman Approach", &[]), ["1"]);
        assert_eq!(values("Lj.213/214 Coimbra Shopping", &[]), ["213/214"]);
        assert_eq!(values("Shop L47-L47A", &[]), ["L47-L47A"]);
        assert_eq!(values("Av. Algarve Loja 0.13A", &[]), ["0.13A"]);
        assert_eq!(values("Sala 02 - Av. Gustavo Paiva, 5395", &[]), ["02"]);
        assert_eq!(values("Calle Mayor S/N, Local 3", &[]), ["3"]);
        assert_eq!(values("ul. Długa 12 lok. U1", &[]), ["U1"]);
        // https://github.com/brawer/osmdiffs/issues/1272
        assert_eq!(values("12 Main St, Suite# 105", &[]), ["105"]);
        assert_eq!(values("Unit# 140, 1 Iron Gate Drive", &[]), ["140"]);
        assert_eq!(values("3292 Dunmore Rd. Se., Un. 113", &[]), ["113"]);
        assert_eq!(values("1000 rue Sherbrooke, bureau 8", &[]), ["8"]);
        assert_eq!(values("12 Main St, Ste D&E", &[]), ["D;E"]);
        assert!(values("Un 5 de Mayo", &[]).is_empty());
    }

    #[test]
    fn number_signs() {
        assert_eq!(values("Shop No 2, Clara Anna Square", &[]), ["2"]);
        assert_eq!(values("Shop no. 19 South City", &[]), ["19"]);
        assert_eq!(values("Loja nº 01, Rua X, 5", &[]), ["01"]);
    }

    #[test]
    fn several_units() {
        assert_eq!(values("Shop no. 7 & 8, Defense Road", &[]), ["7;8"]);
        assert_eq!(values("Unit No 14 & 23, Ground Floor", &[]), ["14;23"]);
        assert_eq!(
            values("AL. DOS ROUXINOIS, LOJA 2013 E 2014", &[]),
            ["2013;2014"]
        );
        assert_eq!(values("Rue Lumiere, Local 192/ 193", &[]), ["192;193"]);
        assert_eq!(values("Locales 3 y 4", &[]), ["3;4"]);
        assert_eq!(values("SHOP U2 U3, LAKESIDE MALL", &[]), ["U2"]);
        assert_eq!(values("Unit 5, Suite 3", &[]), ["5", "3"]);
        assert_eq!(values("Unit 5&6 Horniman House", &[]), ["5;6"]);
        assert_eq!(
            values("C.C. MAX CENTER, local B29+30+31", &[]),
            ["B29;30;31"]
        );
        assert_eq!(values("UL. TUKANÓW 10 LOK.U25 i U26.", &[]), ["U25;U26"]);
    }

    #[test]
    fn glued_numbers() {
        assert_eq!(values("Rua Fernão Magalhães, Piso1, LJ14", &[]), ["14"]);
        assert_eq!(values("Rua Do Municipio Lote 31 Loja3", &[]), ["3"]);
        assert_eq!(values("Av.Andres Bello 2465 Local2145", &[]), ["2145"]);
        assert_eq!(values("Lirowa 26 lok.10U", &[]), ["10U"]);
        assert_eq!(values("Coimbra Shopping, Lj.213/214", &[]), ["213/214"]);
        assert_eq!(values("Princess Elizabeth Avenue, Unit#004", &[]), ["004"]);
        assert_eq!(
            units("Av. Guajajaras 1100-LJ.1/2", &[]),
            Vec::<Unit>::new(),
            "glued to the house number"
        );
        assert!(values("UNITY PLAZA, Localidad 5", &[]).is_empty());
    }

    #[test]
    fn not_units() {
        assert!(values("Rue Ste Catherine 5", &[]).is_empty());
        assert!(values("Unit Road 5", &[]).is_empty());
        assert!(values("Box Hill Rd 5", &[]).is_empty());
        assert!(values("Suite 2nd Floor", &[]).is_empty());
        assert!(values("Shop, 5 Main St", &[]).is_empty());
        assert!(values("Local a la vuelta", &[]).is_empty());
        assert!(values("Level 2, Store 1234, Lot 5", &[]).is_empty());
        assert!(values("Unit 1, ROMFORD, RM13 9BH", &[]) == ["1"]);
        assert!(values("2101 RM 1431", &[]).is_empty());
        assert!(values("Madrid Apt T1 Hall Service", &[]).is_empty());
    }

    #[test]
    fn used_parts_win() {
        // The split took `50` for the house number of `HOOF STREET`.
        let line = "SHOP 50 HOOF STREET";
        assert!(values(line, &[&line[5..7], &line[8..]]).is_empty());
        // `12 Main St` is the address, so the unit is only `3`.
        let line = "Unit 3 & 12 Main St";
        assert_eq!(values(line, &[&line[9..11], &line[12..]]), ["3"]);
        let line = "Calle Ancha, 4 Local 1A";
        assert_eq!(values(line, &[&line[0..11], &line[13..14]]), ["1A"]);
    }

    #[test]
    fn hash_units_after_the_address() {
        let hash = |line: &str, used: &[&str]| -> Vec<String> {
            hash_units(line, used)
                .into_iter()
                .map(|u| format!("{}={}", u.text, u.values.join(";")))
                .collect()
        };
        let line = "121 Cheshire Ln #100, Hopkins, MN 55305";
        assert_eq!(hash(line, &[&line[0..3], &line[4..15]]), ["#100=100"]);
        let line = "16820 Smokey Point Blvd., #101";
        assert_eq!(hash(line, &[&line[0..5], &line[6..23]]), ["#101=101"]);
        let line = "2957 Santa Patricia Ct # B";
        assert_eq!(hash(line, &[&line[0..4], &line[5..22]]), ["# B=B"]);
        let line = "1917 S 72nd St, #B29";
        assert_eq!(hash(line, &[&line[0..4], &line[5..14]]), ["#B29=B29"]);
        let line = "#2, 1140 Richmond Ave";
        assert_eq!(hash(line, &[&line[4..8], &line[9..]]), ["#2=2"]);
        let line = "# 119 - 1800 Market St";
        assert_eq!(hash(line, &[&line[8..12], &line[13..]]), ["# 119=119"]);
        // The same unit twice.
        let line = "2520 NE University Vlg St #120, #120";
        assert_eq!(
            hash(line, &[&line[0..4], &line[5..25]]),
            ["#120=120", "#120=120"]
        );
    }

    #[test]
    fn hash_not_units() {
        let hash = |line: &str, used: &[&str]| hash_units(line, used).len();
        // A store number, not after the address.
        let line = "615 Wilton Rd, Wal-Mart #1866";
        assert_eq!(hash(line, &[&line[0..3], &line[4..13]]), 0);
        let line = "3220 39th St S, Love's Travel Stop, #353";
        assert_eq!(hash(line, &[&line[0..4], &line[5..14]]), 0);
        // Inside the street or house number that the split used.
        let line = "Calle 5 # 10-20";
        assert_eq!(hash(line, &[&line[0..7], &line[8..]]), 0);
        // Not a unit number.
        let line = "12 Main St #";
        assert_eq!(hash(line, &[&line[0..2], &line[3..10]]), 0);
        let line = "12 Main St #2nd";
        assert_eq!(hash(line, &[&line[0..2], &line[3..10]]), 0);
        assert_eq!(hash("#5 Main St", &[]), 0);
    }

    #[test]
    fn bare_units_after_the_address() {
        let bare = |line: &str, used: &[&str]| -> Vec<String> {
            bare_units(line, used)
                .into_iter()
                .map(|u| u.text.to_string())
                .collect()
        };
        let line = "1501 50 Ave, 105";
        assert_eq!(bare(line, &[&line[0..4], &line[5..11]]), ["105"]);
        let line = "1330 Wayzata Blvd, B";
        assert_eq!(bare(line, &[&line[0..4], &line[5..17]]), ["B"]);
        let line = "202, 2960 Dunmore Road SE";
        assert_eq!(bare(line, &[&line[5..9], &line[10..]]), ["202"]);
        let line = "U4, 6200 46th Ave";
        assert_eq!(bare(line, &[&line[4..8], &line[9..]]), ["U4"]);
        let line = "1941 Strachan Road, 101, Southland Crossing";
        assert_eq!(bare(line, &[&line[0..4], &line[5..18]]), ["101"]);
        let line = "805 E Lake Blvd NE, 1A, Airdrie, AB";
        assert_eq!(bare(line, &[&line[0..3], &line[4..18]]), ["1A"]);
    }

    #[test]
    fn bare_not_units() {
        let bare = |line: &str, used: &[&str]| bare_units(line, used).len();
        // A ZIP code.
        let line = "121 Cheshire Ln, 55305";
        assert_eq!(bare(line, &[&line[0..3], &line[4..15]]), 0);
        // Not right after the address.
        let line = "121 Cheshire Ln, Hopkins, 12";
        assert_eq!(bare(line, &[&line[0..3], &line[4..15]]), 0);
        // Not a part of its own.
        let line = "121 Cheshire Ln 100";
        assert_eq!(bare(line, &[&line[0..3], &line[4..15]]), 0);
        // Zero, or a direction.
        let line = "818 3rd Ave, 0";
        assert_eq!(bare(line, &[&line[0..3], &line[4..12]]), 0);
        let line = "1880 Winton Road, S.";
        assert_eq!(bare(line, &[&line[0..4], &line[5..16]]), 0);
        // An ordinal, or a word.
        let line = "121 Cheshire Ln, 2nd";
        assert_eq!(bare(line, &[&line[0..3], &line[4..15]]), 0);
        let line = "121 Cheshire Ln, Mall";
        assert_eq!(bare(line, &[&line[0..3], &line[4..15]]), 0);
        // The house number itself.
        let line = "7, Main St";
        assert_eq!(bare(line, &[&line[0..1], &line[3..]]), 0);
    }

    #[test]
    fn portuguese_words() {
        use crate::matchers::address::{PORTUGUESE_BUILDING_WORDS, PORTUGUESE_UNIT_WORDS};
        let labels = |line| unit_labels(&units_with(line, &[], PORTUGUESE_UNIT_WORDS));
        assert_eq!(
            labels("Rua Carlos Gomes, 229, BOX 1 e 2"),
            ["Box 1", "Box 2"]
        );
        assert_eq!(labels("Avenida do Contorno, 6061, LUC 113"), ["LUC 113"]);
        assert_eq!(labels("RDV PE 75 KM 28, S/N SL 01"), ["Sala 01"]);
        assert_eq!(labels("Av. X, 3600, Quiosque 209"), ["Quiosque 209"]);
        assert_eq!(labels("Rua X, nº 39, Fracção A"), ["Fração A"]);
        assert_eq!(labels("Av. Europa, Loja nº1"), ["Loja 1"]);
        assert_eq!(labels("C.C. CIDADE LOJA N. 104, RUA X 350"), ["Loja 104"]);
        assert_eq!(labels("Rua X 350, Loja n.º 2"), ["Loja 2"]);
        assert_eq!(labels("Rua X 350, Loja N"), ["Loja N"]);
        assert!(units("Rua X, 229, BOX 1", &[]).is_empty());
        // Several shops with only spaces between them.
        let seq = |line| unit_labels(&units_in_sequence(line, &[], PORTUGUESE_UNIT_WORDS));
        assert_eq!(
            seq("Rua Lindolfo Collor, 144, LOJA 02 04"),
            ["Loja 02", "Loja 04"]
        );
        assert_eq!(
            seq("Avenida Nossa Senhora da Penha, 2150, LOJA 20 21 36 E 37"),
            ["Loja 20", "Loja 21", "Loja 36", "Loja 37"]
        );
        assert_eq!(
            seq("Avenida John Boyd Dunlop, 3900, LOJA 3045 3046 3047"),
            ["Loja 3045", "Loja 3046", "Loja 3047"]
        );
        assert_eq!(
            seq("R.JOAQUIM MURTINHO, 238 LJS 01 02 03 E 04"),
            ["Loja 01", "Loja 02", "Loja 03", "Loja 04"]
        );
        assert_eq!(
            seq("RUA JOAO DE DEUS RAMOS Nº 146 LOJA 32 33 34, COIMBRA"),
            ["Loja 32", "Loja 33", "Loja 34"]
        );
        // Not an old postcode, a smaller number or a floor.
        assert_eq!(seq("Rua X 5, Loja 5 2750 Cascais"), ["Loja 5"]);
        assert_eq!(seq("Rua X, 12, LOJA 14 03"), ["Loja 14"]);
        assert_eq!(seq("Rua X, 12, LOJA 1 2 ANDAR"), ["Loja 1"]);
        // Only for Brazil and Portugal.
        assert_eq!(labels("Rua X, 144, LOJA 02 04"), ["Loja 02"]);
        let line = "PRACA SAO LAZARO, 86, BLOCO A";
        assert_eq!(
            buildings(line, &[], PORTUGUESE_BUILDING_WORDS)[0].values,
            ["A"]
        );
        assert!(buildings(line, &[], &[]).is_empty());
    }

    #[test]
    fn blocks_and_plots() {
        use crate::matchers::address::{PORTUGUESE_BLOCK_WORDS, PORTUGUESE_PLOT_WORDS};
        let values = |line, words| -> Vec<String> {
            numbered(line, &[], words)
                .into_iter()
                .map(|u| format!("{}={}", u.text, u.values.join(";")))
                .collect()
        };
        let line = "AV ALCEBIADES SABINO, SN QD 15 LT 9";
        assert_eq!(values(line, PORTUGUESE_BLOCK_WORDS), ["QD 15=15"]);
        assert_eq!(values(line, PORTUGUESE_PLOT_WORDS), ["LT 9=9"]);
        assert_eq!(
            values("Rua dos Lagoeiros, Lote 10", PORTUGUESE_PLOT_WORDS),
            ["Lote 10=10"]
        );
        assert_eq!(
            values("Rua X, Lotes 3 e 4", PORTUGUESE_PLOT_WORDS),
            ["Lotes 3 e 4=3;4"]
        );
        assert_eq!(
            values("RUA X, QUADRA 07, LT.12A", PORTUGUESE_BLOCK_WORDS),
            ["QUADRA 07=07"]
        );
        assert_eq!(
            values("RUA X, QUADRA 07, LT.12A", PORTUGUESE_PLOT_WORDS),
            ["LT.12A=12A"]
        );
        // No unit word counts, and a word needs a number.
        assert!(values("Rua X, LOJA 5", PORTUGUESE_PLOT_WORDS).is_empty());
        assert!(values("Rua do Lote, 5", PORTUGUESE_PLOT_WORDS).is_empty());
    }

    #[test]
    fn buildings_as_written() {
        let b = |line: &str| -> Vec<String> {
            buildings(line, &[], &[])
                .into_iter()
                .map(|u| format!("{}={}", u.text, u.values.join(";")))
                .collect()
        };
        assert_eq!(b("11501 BUFFALO RUN BLVD BLDG B"), ["BLDG B=B"]);
        assert_eq!(
            b("2967 Main Street South Building B Unit 102"),
            ["Building B=B"]
        );
        assert_eq!(
            b("11658 Sarcee Trail NW Bldg. E305, Unit No. 120"),
            ["Bldg. E305=E305"]
        );
        assert_eq!(
            b("6004 COUNTRY HILLS BLVD NE BLDG 1300"),
            ["BLDG 1300=1300"]
        );
        assert_eq!(b("Bldg 7, 12712 167 Avenue"), ["Bldg 7=7"]);
        assert_eq!(b("12 Main St, Building #3."), ["Building #3=3"]);
        assert_eq!(b("12 Main St, Tower U"), ["Tower U=U"]);
        assert!(b("12 Tower Road").is_empty());
        assert!(b("Trump Tower, 725 5th Ave").is_empty());
        assert!(b("Bldg Cru 3").is_empty());
        assert!(b("Tower 2nd Floor").is_empty());
    }

    #[test]
    fn canadian_units_before_numbers() {
        assert_eq!(canadian_unit_civic("250-1765"), Some(("250", "1765")));
        assert_eq!(canadian_unit_civic("2101-650"), Some(("2101", "650")));
        assert_eq!(canadian_unit_civic("1 - 715"), Some(("1", "715")));
        assert_eq!(canadian_unit_civic("5A-2401"), Some(("5A", "2401")));
        assert_eq!(canadian_unit_civic("B5-2514"), Some(("B5", "2514")));
        assert_eq!(canadian_unit_civic("200-350"), Some(("200", "350")));
        assert_eq!(canadian_unit_civic("101-8075B"), Some(("101", "8075B")));
        // Ranges.
        assert_eq!(canadian_unit_civic("469-471"), None);
        assert_eq!(canadian_unit_civic("1865-1871"), None);
        assert_eq!(canadian_unit_civic("4700-4800"), None);
        // Other forms.
        assert_eq!(canadian_unit_civic("1765"), None);
        assert_eq!(canadian_unit_civic("12A"), None);
        assert_eq!(canadian_unit_civic("1-2-3"), None);
        assert_eq!(canadian_unit_civic("ABC-12"), None);
        assert_eq!(canadian_unit_civic("12/14"), None);
    }

    #[test]
    fn atp_units() {
        // With the word in one spelling (#1294, #1301).
        assert_eq!(osm_unit("Suite 100"), "Suite 100");
        assert_eq!(osm_unit("Ste. 100"), "Suite 100");
        assert_eq!(osm_unit(" Ste. 100 "), "Suite 100");
        assert_eq!(osm_unit("Shop 4"), "Shop 4");
        assert_eq!(osm_unit("Shop No. 7 & 8"), "Shop 7;Shop 8");
        assert_eq!(osm_unit("Unit 5, Suite 3"), "Unit 5;Suite 3");
        assert_eq!(osm_unit("Unit 5 and Unit 6"), "Unit 5;Unit 6");
        assert_eq!(osm_unit("Unit 1, Unit 1"), "Unit 1");
        assert_eq!(osm_unit("Loja 3"), "Loja 3");
        assert_eq!(osm_unit("LOJA 01"), "Loja 01");
        assert_eq!(osm_unit("Loja3"), "Loja 3");
        assert_eq!(osm_unit("Lj.213"), "Loja 213");
        assert_eq!(osm_unit("SALA 07"), "Sala 07");
        assert_eq!(osm_unit("Locales 3 y 4"), "Local 3;Local 4");
        assert_eq!(osm_unit("lok. U1"), "lok. U1");
        assert_eq!(osm_unit("Lokal 6"), "lok. 6");
        assert_eq!(osm_unit("Bureau 8"), "bureau 8");
        assert_eq!(osm_unit("Flat 2"), "Flat 2");
        // No unit word: kept as is, or bare.
        assert_eq!(osm_unit("100"), "100");
        assert_eq!(osm_unit("160"), "160");
        assert_eq!(osm_unit("L48"), "L48");
        assert_eq!(osm_unit("7;8"), "7;8");
        assert_eq!(osm_unit("#4"), "4");
        assert_eq!(osm_unit("#160"), "160");
        assert_eq!(osm_unit("#5 & 6"), "5;6");
        assert_eq!(osm_unit("#I-J"), "#I-J");
        assert_eq!(osm_unit("Level 2"), "Level 2");
        // More than units: kept, so that nothing is lost.
        assert_eq!(osm_unit("Level 2, Shop 5"), "Level 2, Shop 5");
        assert_eq!(osm_unit("Suite 100 Westfield"), "Suite 100 Westfield");
        assert_eq!(osm_unit(""), "");
    }

    #[test]
    fn understood_atp_units() {
        for unit in [
            "100",
            "L48",
            "7;8",
            "7; 8",
            "100-B",
            "Suite 100",
            "Shop 7 & 8",
        ] {
            assert!(parse_unit(unit, false).is_some(), "{unit}");
        }
        for unit in [
            "",
            "#",
            "Level 2",
            "Westfield",
            "Level 2, Shop 5",
            "Suite 100 Westfield",
            "Ground Floor",
            "2nd",
        ] {
            assert!(parse_unit(unit, false).is_none(), "{unit}");
        }
    }

    #[test]
    fn designators() {
        assert_eq!(designator("Ste 104"), Some("Suite"));
        assert_eq!(designator("STE B"), Some("Suite"));
        assert_eq!(designator("Ste104"), Some("Suite"));
        assert_eq!(designator("Suite# 5"), Some("Suite"));
        assert_eq!(designator("Suites 3 & 4"), Some("Suite"));
        assert_eq!(designator("Unit6"), Some("Unit"));
        assert_eq!(designator("Un. 113"), Some("Unit"));
        assert_eq!(designator("Ut F"), Some("Unit"));
        assert_eq!(designator("Apt 3"), Some("Apartment"));
        assert_eq!(designator("Rm 12"), Some("Room"));
        assert_eq!(designator("Spc 7"), Some("Space"));
        assert_eq!(designator("#100"), None);
        assert_eq!(designator("200"), None);
        assert_eq!(designator("Loja 3"), Some("Loja"));
        assert_eq!(designator("LJ14"), Some("Loja"));
        assert_eq!(designator("Lj.213/214"), Some("Loja"));
        assert_eq!(designator("SALA 07"), Some("Sala"));
        assert_eq!(designator("Locales 3 y 4"), Some("Local"));
        assert_eq!(designator("Local2145"), Some("Local"));
        assert_eq!(designator("lok. U1"), Some("lok."));
        assert_eq!(designator("LOK.U25 i U26"), Some("lok."));
        assert_eq!(designator("Lokal 6"), Some("lok."));
        assert_eq!(designator("bureau 8"), Some("bureau"));
        assert_eq!(designator("Flat 4"), Some("Flat"));
        assert_eq!(designator("Localidad 5"), None);
        assert_eq!(designator("Stevens"), None);
    }

    #[test]
    fn labels() {
        let labels = |line: &str| unit_labels(&units(line, &[]));
        assert_eq!(labels("123 Main St Ste 100"), ["Suite 100"]);
        assert_eq!(labels("Shop no. 7 & 8"), ["Shop 7", "Shop 8"]);
        assert_eq!(labels("Unit 5, Suite 3"), ["Unit 5", "Suite 3"]);
        // Outside the US and Canada too (#1301).
        assert_eq!(
            labels("Cnr Easton Rd & Golden Hwy, Shop 22, Evaton Mall"),
            ["Shop 22"]
        );
        assert_eq!(labels("Unit 4a Bradley Park"), ["Unit 4a"]);
        assert_eq!(labels("Av. Paulista, 1000, LOJA 01"), ["Loja 01"]);
        assert_eq!(labels("Lj.213 Coimbra Shopping"), ["Loja 213"]);
        assert_eq!(labels("Sala 02 - Av. Gustavo Paiva, 5395"), ["Sala 02"]);
        assert_eq!(labels("Locales 3 y 4"), ["Local 3", "Local 4"]);
        assert_eq!(labels("ul. Długa 12 lok. U1"), ["lok. U1"]);
        assert_eq!(
            labels("UL. TUKANÓW 10 LOK.U25 i U26."),
            ["lok. U25", "lok. U26"]
        );
        assert_eq!(labels("1000 rue Sherbrooke, bureau 8"), ["bureau 8"]);
        // The same unit twice.
        assert_eq!(
            labels("Unit 1 Wycombe Trade Park, Lincoln Road Unit 1"),
            ["Unit 1"]
        );
        let found = [
            Unit {
                text: "#100",
                values: vec!["100"],
            },
            Unit {
                text: "Ste 100",
                values: vec!["100"],
            },
        ];
        assert_eq!(unit_labels(&found), ["Suite 100"]);
        let found = [Unit {
            text: "#100",
            values: vec!["100"],
        }];
        assert_eq!(unit_labels(&found), ["100"]);
    }
}
