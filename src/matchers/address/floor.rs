//! Floors in a one-line address, for `addr:floor`: `2. OG` in `Hauptstrasse
//! 5, 2. OG`, `Ground Floor` in `Ground Floor, Yas Mall`, `Level 2` in
//! `Shop 264, Level 2 Westfield Liverpool`, `1er étage`, `2º andar`,
//! `Planta Baja`, `Kat: 2`, Finnish `2. krs` (*kerros*), Estonian `2.
//! korrus`, Swedish `vån 2` (*våning*). See
//! [brawer/osmdiffs#1196](https://github.com/brawer/osmdiffs/issues/1196)
//! and "Floors" in `docs/notes/2026-12-11-address-formats.md`.
//!
//! OSM's [`addr:floor`](https://wiki.openstreetmap.org/wiki/Key:addr:floor)
//! is the floor as the address writes it, not the indoor
//! [`level`](https://wiki.openstreetmap.org/wiki/Key:level): `2nd Floor`
//! is `addr:floor=2` in London and in New York, although New York's is
//! `level=1`. Ground floors (`Ground Floor`, `EG`, `G/F`, `RDC`,
//! `Térreo`) are `0`, and basements (`Basement`, `UG`, `B1F`) `-1`, the
//! most common values that OSM gives them.

/// A floor found in a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Floor<'a> {
    /// All of the floor in the line: `2. OG`, `Ground & 1st Floor`.
    pub(crate) text: &'a str,
    /// The floor's numbers, as written: `2` for `2. OG` or `2nd Floor`,
    /// `0` and `1` for `Ground & 1st Floor`, `-2` for `2. UG`.
    pub(crate) values: Vec<i32>,
}

/// What a word that names a floor says about the numbers around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// `Floor`, `Level`, `Piso`, `Andar`, `Piano`, `Étage`, `Kat`,
    /// `OG`: floors above ground.
    Above,
    /// `UG`, `Basement`, `Sótano`, `Subsolo`: counted downwards, `2.
    /// UG` is `-2`.
    Below,
}

/// Words that name a floor, after its number (`2nd Floor`, `2. OG`,
/// `1er étage`, `2º andar`, `3. Kat`) or before it (`Floor 3`, `Level
/// 2`, `Planta 1`, `Piso 3`, `Kat: 2`). Lowercase, without a trailing
/// dot.
const FLOOR_WORDS: &[(&str, Kind)] = &[
    ("andar", Kind::Above),
    ("andares", Kind::Above),
    ("etage", Kind::Above),
    ("fl", Kind::Above),
    ("floor", Kind::Above),
    ("floors", Kind::Above),
    ("flr", Kind::Above),
    ("kat", Kind::Above),
    ("katı", Kind::Above),
    ("kerros", Kind::Above),
    ("korrus", Kind::Above),
    ("krs", Kind::Above),
    ("level", Kind::Above),
    ("levels", Kind::Above),
    ("lvl", Kind::Above),
    ("pavimento", Kind::Above),
    ("piano", Kind::Above),
    ("piso", Kind::Above),
    ("planta", Kind::Above),
    ("stock", Kind::Above),
    ("vån", Kind::Above),
    ("våning", Kind::Above),
    ("étage", Kind::Above),
    ("og", Kind::Above),
    ("obergeschoss", Kind::Above),
    ("basement", Kind::Below),
    ("sotano", Kind::Below),
    ("subsolo", Kind::Below),
    ("sótano", Kind::Below),
    ("ug", Kind::Below),
    ("untergeschoss", Kind::Below),
];

/// Words of [FLOOR_WORDS] that are a floor on their own, without a
/// number: `Basement`, `Sótano`, `Untergeschoss` are `level=-1`.
const ALONE_BELOW: &[&str] = &["basement", "sotano", "subsolo", "sótano", "untergeschoss"];

/// Words of [FLOOR_WORDS] that name a floor before a number, as in
/// `Floor 3`, `Level 2`, `Planta 1`, `Kat: 2` or `Sótano 2`.
const BEFORE_NUMBER: &[&str] = &[
    "andar",
    "basement",
    "etage",
    "fl",
    "floor",
    "floors",
    "flr",
    "kat",
    "level",
    "levels",
    "lvl",
    "pavimento",
    "piano",
    "piso",
    "planta",
    "sotano",
    "subsolo",
    "sótano",
    "vån",
    "våning",
    "étage",
];

/// Words that are the ground floor before a floor word: `Ground Floor`,
/// `Gr Floor`, `Grd. Flr`, `Zemin Kat`, and those that are the first
/// floor below it: `Lower Ground Floor`, `Bodrum Kat`.
const GROUND_BEFORE: &[(&str, i32)] = &[
    ("gnd", 0),
    ("gr", 0),
    ("grd", 0),
    ("ground", 0),
    ("zemin", 0),
    ("bodrum", -1),
];

/// Words that are the ground floor after a floor word: `Level G`,
/// `Planta Baja`, `Piso Térreo`, `Piano Terra`, `Piano Terreno`.
const GROUND_AFTER: &[&str] = &["baja", "g", "terra", "terreno", "terreo", "térreo"];

/// Words that are the ground floor on their own: `G/F`, `EG`
/// (*Erdgeschoss*), `RDC` (*rez-de-chaussée*), `R/C` (*rés-do-chão*), `Térreo`.
const GROUND_ALONE: &[&str] = &[
    "erdgeschoss",
    "g/f",
    "parterre",
    "r/c",
    "rdc",
    "terreo",
    "térreo",
];

/// Ordinals in words, before a floor word: `First Floor`, `Segundo
/// Piso`, `Primo Piano`, `Premier étage`. Lowercase.
const ORDINAL_WORDS: &[(&str, i32)] = &[
    ("first", 1),
    ("second", 2),
    ("third", 3),
    ("fourth", 4),
    ("fifth", 5),
    ("sixth", 6),
    ("seventh", 7),
    ("eighth", 8),
    ("ninth", 9),
    ("tenth", 10),
    ("primer", 1),
    ("primero", 1),
    ("primeiro", 1),
    ("primo", 1),
    ("premier", 1),
    ("première", 1),
    ("segundo", 2),
    ("secondo", 2),
    ("deuxième", 2),
    ("tercer", 3),
    ("tercero", 3),
    ("terceiro", 3),
    ("terzo", 3),
    ("troisième", 3),
];

/// Endings of ordinal numbers: `1st`, `2nd`, `2º`, `1er`, `2ème`, `2e`,
/// `2do`, `3.`. Lowercase.
const ORDINAL_ENDINGS: &[&str] = &[
    "st", "nd", "rd", "th", "º", "ª", "°", "o", "a", "er", "re", "ère", "ème", "eme", "e", "do",
    "ro", "to", "vo", "no", "mo",
];

/// Words between the numbers of several floors: `Ground & 1st Floor`,
/// `1st and 2nd Floors`, Finnish `3. ja 4. krs`. Lowercase.
const JOIN_WORDS: &[&str] = &["&", "+", "and", "e", "et", "ja", "och", "y"];

/// Characters that end a word in addition to whitespace.
fn is_separator(c: char) -> bool {
    matches!(c, ',' | ';' | '(' | ')' | '[' | ']' | '|')
}

/// A word of the line, as a byte range. `glued` is whether the next
/// word follows without a space, as `Kat` in `1.Kat` or `2` in `Kat:2`.
#[derive(Clone, Copy, Debug)]
struct Word {
    start: usize,
    end: usize,
    glued: bool,
}

/// The words of `line`, split at whitespace and [is_separator]; after
/// a `.` or `:` that a letter or digit follows (`1.Kat`, `3.OG`,
/// `Kat:2`); after a `-` that a letter follows (`3-bajo`,
/// `Rez-de-chaussée`), and after a `/` that a digit follows (`82/3.OG`),
/// as byte ranges.
fn words(line: &str) -> Vec<Word> {
    let mut out = Vec::new();
    let mut start = None;
    let mut chars = line.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c.is_whitespace() || is_separator(c) {
            if let Some(s) = start.take() {
                out.push(Word {
                    start: s,
                    end: i,
                    glued: false,
                });
            }
            continue;
        }
        if start.is_none() {
            start = Some(i);
        }
        let next = chars.peek().map(|&(_, n)| n);
        let splits = match c {
            '.' | ':' => next.is_some_and(char::is_alphanumeric),
            '-' => next.is_some_and(char::is_alphabetic),
            '/' => next.is_some_and(|n| n.is_ascii_digit()),
            _ => false,
        };
        if splits && let Some(s) = start.take() {
            out.push(Word {
                start: s,
                end: i + c.len_utf8(),
                glued: true,
            });
        }
    }
    if let Some(s) = start {
        out.push(Word {
            start: s,
            end: line.len(),
            glued: false,
        });
    }
    out
}

/// `word` without the punctuation that may follow it: `Floor` for
/// `Floor,` `Kat` for `Kat:`, `3` for `3-`.
fn bare(word: &str) -> &str {
    word.trim_end_matches(['.', ':', '-'])
}

/// The number of an ordinal (`2nd`, `2º`, `1er`, `3.`, `2ème`) or, if
/// `plain`, also of a bare number (`2`). Always between 1 and 199.
fn ordinal(word: &str, plain: bool) -> Option<i32> {
    let lower = word.to_lowercase();
    let digits = lower.bytes().take_while(u8::is_ascii_digit).count();
    let number: i32 = lower[..digits].parse().ok()?;
    let rest = &lower[digits..];
    let ok = if rest.is_empty() {
        plain
    } else {
        let rest = rest.strip_suffix('.').unwrap_or(rest);
        rest.is_empty() || ORDINAL_ENDINGS.contains(&rest)
    };
    (ok && (1..200).contains(&number)).then_some(number)
}

/// A signed number after a floor word, as in `Floor 3`, `Planta -1` or
/// `Floor 7th`.
fn signed(word: &str) -> Option<i32> {
    let word = word.trim_end_matches(['.', ':']);
    if let Some(n) = word.strip_prefix('-') {
        return n
            .parse::<i32>()
            .ok()
            .filter(|n| (1..20).contains(n))
            .map(|n| -n);
    }
    if word == "0" {
        return Some(0);
    }
    ordinal(word, true)
}

/// Short words for a floor after its number, as Brazil writes them:
/// `1 AND` (*andar*), `2 PAV` (*pavimento*). Elsewhere, `and` is
/// English, and `Pav.` in Portugal may be a *pavilhão*. Lowercase.
pub(crate) const BRAZILIAN_FLOOR_WORDS: &[&str] = &["and", "pav"];

/// The floors in `line`, outside the slices of `used` (the street,
/// house number and units that the line was split into).
pub(crate) fn floors<'a>(line: &'a str, used: &[&str]) -> Vec<Floor<'a>> {
    floors_with(line, used, &[])
}

/// Like [floors], but `short` words, such as [BRAZILIAN_FLOOR_WORDS],
/// also name a floor after a number: `1 AND`, `2º PAV`.
pub(crate) fn floors_with<'a>(line: &'a str, used: &[&str], short: &[&str]) -> Vec<Floor<'a>> {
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
    let parser = Parser {
        line,
        words: &words,
        short,
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let Some((last, found)) = parser.floor_at(i) else {
            i += 1;
            continue;
        };
        let start = words[i].start;
        let end = words[last].start + bare(parser.text(last)).len();
        if overlaps(start, end) {
            i += 1;
            continue;
        }
        let mut values = Vec::new();
        for value in found {
            if !values.contains(&value) {
                values.push(value);
            }
        }
        out.push(Floor {
            text: &line[start..end],
            values,
        });
        i = last + 1;
    }
    out
}

/// What comes before a floor word.
#[derive(Clone, Copy, Debug)]
enum Before {
    /// `2nd`, `2.`, `First`: a floor above ground, or below it before
    /// `UG` or `Basement`.
    Ordinal(i32),
    /// `Ground`, `Zemin` (`0`), `Lower Ground`, `Bodrum` (`-1`).
    Ground(i32),
}

struct Parser<'l, 'w> {
    line: &'l str,
    words: &'w [Word],
    /// Words that name a floor after a number only: `AND` in `1 AND`.
    short: &'w [&'w str],
}

impl<'l> Parser<'l, '_> {
    fn text(&self, k: usize) -> &'l str {
        let w = self.words[k];
        &self.line[w.start..w.end]
    }

    /// Word `k`, in lowercase and without trailing punctuation, or
    /// empty past the end.
    fn lower(&self, k: usize) -> String {
        if k < self.words.len() {
            bare(self.text(k)).to_lowercase()
        } else {
            String::new()
        }
    }

    /// Whether words `k` and `k + 1` are apart by whitespace only.
    fn adjacent(&self, k: usize) -> bool {
        let Some(next) = self.words.get(k + 1) else {
            return false;
        };
        let w = self.words[k];
        w.glued
            || self.line[w.end..next.start]
                .chars()
                .all(char::is_whitespace)
    }

    /// Whether word `k` is one of [Self::short].
    fn is_short(&self, k: usize) -> bool {
        k < self.words.len() && self.short.contains(&self.lower(k).as_str())
    }

    fn kind(&self, k: usize) -> Option<Kind> {
        if self.is_short(k) {
            return Some(Kind::Above);
        }
        let word = self.lower(k);
        FLOOR_WORDS
            .iter()
            .find(|(w, _)| *w == word)
            .map(|&(_, kind)| kind)
    }

    /// The floor that starts at word `i`, as its last word and values.
    fn floor_at(&self, i: usize) -> Option<(usize, Vec<i32>)> {
        self.numbers_then_word(i)
            .or_else(|| self.word_then_numbers(i))
            .or_else(|| self.alone(i))
    }

    /// A value before a floor word, and the last word it takes: `2nd`,
    /// `2.`, `First`; or, as [Ground], `Ground`, `Lower Ground`, `Zemin`.
    fn value_before(&self, k: usize) -> Option<(usize, Before)> {
        let word = self.lower(k);
        if let Some(n) = ordinal(self.text(k), false) {
            return Some((k, Before::Ordinal(n)));
        }
        // `2 krs.`, which Finnish writes `2. krs.`; `4 ANDAR`, which
        // Portuguese writes `4º andar`; and `3 E 4 ANDARES`.
        let is_plain = |k: usize| {
            matches!(
                self.lower(k).as_str(),
                "krs" | "kerros" | "andar" | "andares" | "pavimento"
            ) || self.is_short(k)
        };
        let joined = self.adjacent(k)
            && self.adjacent(k + 1)
            && self.adjacent(k + 2)
            && self.lower(k + 1) == "e"
            && is_plain(k + 3);
        if self.adjacent(k)
            && (is_plain(k + 1) || joined)
            && let Some(n) = ordinal(self.text(k), true)
        {
            return Some((k, Before::Ordinal(n)));
        }
        if let Some(&(_, n)) = ORDINAL_WORDS.iter().find(|(w, _)| *w == word) {
            return Some((k, Before::Ordinal(n)));
        }
        if word == "lower" && self.adjacent(k) && self.lower(k + 1) == "ground" {
            return Some((k + 1, Before::Ground(-1)));
        }
        GROUND_BEFORE
            .iter()
            .find(|(w, _)| *w == word)
            .map(|&(_, l)| (k, Before::Ground(l)))
    }

    /// `2nd Floor`, `Ground & 1st Floor`, `2. OG`, `1er étage`, `2º
    /// andar`, `3.Kat`, `Zemin Kat`, `Lower Ground Floor`.
    fn numbers_then_word(&self, i: usize) -> Option<(usize, Vec<i32>)> {
        // `Upper Ground Floor` in India is above a `Lower Ground
        // Floor`, but which number it is varies.
        if i > 0 && self.adjacent(i - 1) && self.lower(i - 1) == "upper" {
            return None;
        }
        let mut found = Vec::new();
        let mut k = i;
        loop {
            let (last, value) = self.value_before(k)?;
            found.push(value);
            if !self.adjacent(last) {
                return None;
            }
            let next = self.lower(last + 1);
            // `1 AND` in Brazil is a floor, `1st and 2nd Floor` two.
            let short = self.is_short(last + 1)
                && (last + 2 >= self.words.len() || self.value_before(last + 2).is_none());
            if !short && JOIN_WORDS.contains(&next.as_str()) && self.adjacent(last + 1) {
                k = last + 2;
                continue;
            }
            k = last + 1;
            break;
        }
        let kind = self.kind(k)?;
        let word = self.lower(k);
        let english = matches!(
            word.as_str(),
            "floor" | "floors" | "flr" | "fl" | "level" | "levels"
        );
        let turkish = matches!(word.as_str(), "kat" | "katı");
        let first = self.lower(i);
        let grounds = found.iter().any(|v| matches!(v, Before::Ground(_)));
        // `Ground` goes with English words, `Zemin` and `Bodrum` with
        // Turkish ones.
        let fits = !grounds
            || (english && !matches!(first.as_str(), "zemin" | "bodrum"))
            || (turkish && matches!(first.as_str(), "zemin" | "bodrum"));
        if !fits {
            return None;
        }
        let values = found
            .into_iter()
            .map(|v| match (v, kind) {
                (Before::Ordinal(n), Kind::Above) => n,
                (Before::Ordinal(n), Kind::Below) => -n,
                (Before::Ground(l), _) => l,
            })
            .collect();
        Some((k, values))
    }

    /// `Floor 3`, `Level 2`, `Level G`, `Planta Baja`, `Piso Térreo`,
    /// `Piano Terra`, `Planta -1`, `Kat: 2`, `Sótano 2`, `Floors 1 & 2`.
    fn word_then_numbers(&self, i: usize) -> Option<(usize, Vec<i32>)> {
        let word = self.lower(i);
        if !BEFORE_NUMBER.contains(&word.as_str()) || !self.adjacent(i) {
            return None;
        }
        let kind = self.kind(i)?;
        let mut values = Vec::new();
        let mut k = i + 1;
        loop {
            if k >= self.words.len() {
                return None;
            }
            let next = self.lower(k);
            let value = if GROUND_AFTER.contains(&next.as_str()) && kind == Kind::Above {
                // `Level G`, but not `Floor G` or `Planta G`.
                let fits = match next.as_str() {
                    "g" => matches!(word.as_str(), "level" | "lvl"),
                    "baja" => word == "planta",
                    "terra" | "terreno" => word == "piano",
                    _ => matches!(word.as_str(), "piso" | "andar" | "pavimento"),
                };
                if !fits {
                    return None;
                }
                0
            } else {
                match (signed(self.text(k))?, kind) {
                    (n, Kind::Below) if n > 0 => -n,
                    (n, _) => n,
                }
            };
            values.push(value);
            // `Level 2 & 3`, but not `Level 2 E 5th St`.
            if self.adjacent(k)
                && JOIN_WORDS.contains(&self.lower(k + 1).as_str())
                && self.adjacent(k + 1)
                && signed(self.text(k + 2)).is_some()
            {
                k += 2;
                continue;
            }
            break;
        }
        Some((k, values))
    }

    /// `G/F`, `2/F`, `4F`, `B1F`, `EG`, `RDC`, `Rez-de-chaussée`,
    /// `Sous-sol`, `Térreo`, `Basement`, `Bajo` after a house number.
    fn alone(&self, i: usize) -> Option<(usize, Vec<i32>)> {
        let text = bare(self.text(i));
        let word = text.to_lowercase();
        if text == "EG" || GROUND_ALONE.contains(&word.as_str()) {
            return Some((i, vec![0]));
        }
        if ALONE_BELOW.contains(&word.as_str()) {
            return Some((i, vec![-1]));
        }
        // `2/F` in Hong Kong, `4F` in China and Japan, `B1F` in Japan,
        // but not the house number `No:55F` or `No:4/54F` in Turkey.
        let house_number = i > 0
            && (self.words[i - 1].glued
                || super::split::NUMBER_SIGNS.contains(&self.lower(i - 1).as_str())
                || self.lower(i - 1) == "#");
        let glued = text.strip_suffix('F').filter(|_| !house_number);
        if let Some(n) = word.strip_suffix("/f").or(glued) {
            let (below, n) = match n.strip_prefix(['b', 'B']) {
                Some(n) if text.ends_with('F') => (true, n),
                _ => (false, n),
            };
            if !n.is_empty() && n.len() <= 2 && n.bytes().all(|b| b.is_ascii_digit()) {
                let n: i32 = n.parse().ok()?;
                return match (below, n) {
                    (true, 1..) => Some((i, vec![-n])),
                    (false, 1..) => Some((i, vec![n])),
                    _ => None,
                };
            }
        }
        let next = |k: usize, w: &str| self.adjacent(k - 1) && fold(&self.lower(k)) == w;
        if word == "rez" && next(i + 1, "de") && next(i + 2, "chaussee") {
            return Some((i + 2, vec![0]));
        }
        if word == "sous" && next(i + 1, "sol") {
            return Some((i + 1, vec![-1]));
        }
        // `Calle Uria 13 Bajo`, `34- Bajo`, `3-bajo`, `S/N BAJO`, but not
        // the place `Zabal Bajo`.
        if word == "bajo" && i > 0 {
            let before = self.text(i - 1).trim_end_matches(['.', '-', ',']);
            if before.ends_with(|c: char| c.is_ascii_digit()) || before.eq_ignore_ascii_case("s/n")
            {
                return Some((i, vec![0]));
            }
        }
        None
    }
}

/// `word` without accents: `chaussee` for `chaussée`.
fn fold(word: &str) -> String {
    use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
    word.nfd().filter(|c| !is_combining_mark(*c)).collect()
}

/// Names of floors that go before `Level` or `Floor`: `Lower Level`,
/// `Mezzanine Level`, `Concourse Level`, `Main Floor`. Lowercase.
const FLOOR_NAMES: &[&str] = &[
    "concourse",
    "lobby",
    "lower",
    "main",
    "mezzanine",
    "plaza",
    "promenade",
    "street",
    "upper",
];

/// The floors in `line` that have a name and no number, outside the
/// slices of `used`: `Lower Level`, `Mezzanine Level`, `Main Floor`,
/// and `Mezzanine` alone; capitalized, so that `take the stairs to the
/// lower level` has none. OSM writes these in `addr:floor` as the
/// address does, since they have no number to give
/// ([brawer/osmdiffs#1272](https://github.com/brawer/osmdiffs/issues/1272)).
pub(crate) fn named_floors<'a>(line: &'a str, used: &[&str]) -> Vec<&'a str> {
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
    let lower = |k: usize| bare(&line[words[k].start..words[k].end]).to_lowercase();
    let adjacent = |k: usize| {
        words
            .get(k + 1)
            .is_some_and(|w| line[words[k].end..w.start].chars().all(char::is_whitespace))
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let name = lower(i);
        let floor_word = |k: usize| {
            k < words.len() && matches!(lower(k).as_str(), "level" | "floor" | "lvl" | "flr")
        };
        // Capitalized, as a name: not `the lower level` in a sentence.
        let capital = line[words[i].start..].starts_with(char::is_uppercase);
        let last = if !capital {
            None
        } else if FLOOR_NAMES.contains(&name.as_str()) && adjacent(i) && floor_word(i + 1) {
            Some(i + 1)
        } else if name == "mezzanine" {
            Some(i)
        } else {
            None
        };
        let Some(last) = last else {
            i += 1;
            continue;
        };
        let start = words[i].start;
        let end = words[last].start + bare(&line[words[last].start..words[last].end]).len();
        if !used.iter().any(|&(s, e)| start < e && s < end) {
            out.push(&line[start..end]);
        }
        i = last + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values of each floor in `line`, joined by `;`.
    fn values(line: &str) -> Vec<String> {
        floors(line, &[])
            .into_iter()
            .map(|f| {
                f.values
                    .iter()
                    .map(i32::to_string)
                    .collect::<Vec<_>>()
                    .join(";")
            })
            .collect()
    }

    /// The text of each floor in `line`.
    fn texts(line: &str) -> Vec<&str> {
        floors(line, &[]).into_iter().map(|f| f.text).collect()
    }

    // The test addresses below are from AllThePlaces, run 2026-12-09,
    // unless they are made up to test a rule.

    #[test]
    fn german() {
        assert_eq!(texts("Hauptstrasse 5, 2. OG"), ["2. OG"]);
        assert_eq!(values("Hauptstrasse 5, 2. OG"), ["2"]);
        assert_eq!(values("Haratzmüllerstraße 82/3.OG"), ["3"]);
        assert_eq!(values("Pluskaufstrasse 7, 1. OG"), ["1"]);
        assert_eq!(values("Bahnhofstrasse 1, EG"), ["0"]);
        assert_eq!(values("Bahnhofstrasse 1, 1. UG"), ["-1"]);
        assert_eq!(values("Bahnhofstrasse 1, Untergeschoss"), ["-1"]);
        assert_eq!(values("Bahnhofstrasse 1, 2. Stock"), ["2"]);
        assert!(values("Hauptstrasse 5, eg").is_empty());
        assert!(values("Units UG 32 & 33 Victoria Square").is_empty());
    }

    #[test]
    fn english() {
        assert_eq!(
            texts("Ground Floor, Yas Mall, Yas Island"),
            ["Ground Floor"]
        );
        assert_eq!(values("Ground Floor, Yas Mall, Yas Island"), ["0"]);
        assert_eq!(values("Shop No 88, Gr Floor, Global Foyer Mall"), ["0"]);
        assert_eq!(values("GROUND FLOOR, PARK HOUSE"), ["0"]);
        assert_eq!(values("1st Floor University Centre"), ["1"]);
        assert_eq!(values("Dubai Mall, 2nd Floor"), ["2"]);
        assert_eq!(values("Shop 264, Level 2 Westfield Liverpool"), ["2"]);
        assert_eq!(values("Level G, Westfield"), ["0"]);
        assert_eq!(values("3rd Floor Robinson Place"), ["3"]);
        assert_eq!(values("G/F SM City Clark, Manuel A Roxas Avenue"), ["0"]);
        assert_eq!(values("Shop 3, G/F, Block D, Town Centre"), ["0"]);
        assert_eq!(values("Shop 7, 2/F, Block D"), ["2"]);
        assert_eq!(values("Butler Centre, Second Floor, 20421 Route 19"), ["2"]);
        assert_eq!(values("NAU Student Union First Floor"), ["1"]);
        assert_eq!(values("Floor 7th, Zhubao building"), ["7"]);
        assert_eq!(values("Lower Ground Floor, Gurney Paragon Mall"), ["-1"]);
        assert_eq!(values("Basement, 12 Main St"), ["-1"]);
        assert_eq!(values("Tokyu Plaza 9th floor, 5-2-1"), ["9"]);
        assert_eq!(values("1F, Fukuoka"), ["1"]);
        assert_eq!(values("Magasin Kyodo B1F"), ["-1"]);
    }

    #[test]
    fn nordic() {
        assert_eq!(texts("Yliopistonkatu 16 C, 2. krs"), ["2. krs"]);
        assert_eq!(values("Länsiranta 10, 2.krs"), ["2"]);
        assert_eq!(values("Linnoitustie 5, 3. krs."), ["3"]);
        assert_eq!(values("Lönnrotinkatu 14, 2 krs."), ["2"]);
        assert_eq!(values("Kalevantie 2 A-talo, 6 krs."), ["6"]);
        assert_eq!(values("Mannerheimintie 5, 4. kerros"), ["4"]);
        assert_eq!(values("Pärnu mnt 15, 2. korrus"), ["2"]);
        assert_eq!(values("Storgatan 5, vån 2"), ["2"]);
        assert_eq!(values("Hammareninkatu 2 B, 3. ja 4. krs"), ["3;4"]);
    }

    #[test]
    fn several_floors() {
        assert_eq!(values("Shops A&B Ground & 1st Floor"), ["0;1"]);
        assert_eq!(
            texts("Shops A&B Ground & 1st Floor"),
            ["Ground & 1st Floor"]
        );
        assert_eq!(values("1st and 2nd Floors, Main St"), ["1;2"]);
        assert_eq!(values("Levels 1 & 2, Main St"), ["1;2"]);
    }

    #[test]
    fn romance() {
        assert_eq!(values("Calle Mayor 5, Planta 2"), ["2"]);
        assert_eq!(values("Calle Mayor 5, Planta -1"), ["-1"]);
        assert_eq!(values("Calle Mayor 5, Planta Baja"), ["0"]);
        assert_eq!(values("Av. Providencia 1234, Piso 3"), ["3"]);
        assert_eq!(values("Av. Larco 345, Segundo Piso"), ["2"]);
        assert_eq!(values("Av. Larco 345, 2do piso"), ["2"]);
        assert_eq!(values("Calle Uria 13 Bajo"), ["0"]);
        assert_eq!(values("Cl. Rua De Galicia, 34- Bajo"), ["0"]);
        assert_eq!(values("Calle Dario Bugallal 3-bajo"), ["0"]);
        assert_eq!(values("CTRA MATANZAS - ENCINAL, S/N BAJO"), ["0"]);
        assert!(values("POLIGONO INDUSTRIAL ZABAL BAJO, CA-233").is_empty());
        assert_eq!(values("Calle Mayor 5, Sótano 2"), ["-2"]);
        assert_eq!(values("Av. Paulista, 1000, 2º andar"), ["2"]);
        assert_eq!(values("Av. Paulista, 1000, Piso Térreo"), ["0"]);
        assert_eq!(values("Av. Paulista, 1000, Térreo"), ["0"]);
        assert_eq!(values("Av. Paulista, 1000, Subsolo"), ["-1"]);
        assert_eq!(values("Via Roma 5, Piano Terra"), ["0"]);
        assert_eq!(values("Via Roma 5, 1° piano"), ["1"]);
        assert_eq!(values("Via Roma 5, Primo Piano"), ["1"]);
        assert_eq!(values("Printemps - 1er Étage"), ["1"]);
        assert_eq!(values("Bat B 2eme Etage 73 Rue D Aguesseau"), ["2"]);
        assert_eq!(values("2 Rue de la Paix, RDC"), ["0"]);
        assert_eq!(values("2 Rue de la Paix, Rez-de-chaussée"), ["0"]);
        assert_eq!(values("2 Rue de la Paix, rez de chaussee"), ["0"]);
        assert_eq!(values("2 Rue de la Paix, Sous-sol"), ["-1"]);
    }

    #[test]
    fn portuguese() {
        assert_eq!(values("AV BRIGADEIRO FARIA LIMA, 100, 4 ANDAR"), ["4"]);
        assert_eq!(values("AV PAULISTA, 1000, 3 E 4 ANDARES"), ["3;4"]);
        assert_eq!(values("Rua X, 5, 2 PAVIMENTO"), ["2"]);
        assert_eq!(values("Rua X, 5, R/C"), ["0"]);
        // `AND` and `PAV` only where they are asked for.
        assert!(values("AV PAULISTA, 1000, 1 AND").is_empty());
        let brazil = |line| -> Vec<String> {
            floors_with(line, &[], BRAZILIAN_FLOOR_WORDS)
                .into_iter()
                .map(|f| {
                    let v: Vec<String> = f.values.iter().map(i32::to_string).collect();
                    format!("{}={}", f.text, v.join(";"))
                })
                .collect()
        };
        assert_eq!(brazil("AV PAULISTA, 1000, 1 AND"), ["1 AND=1"]);
        assert_eq!(brazil("RUA AUGUSTA, 50, 2 PAV."), ["2 PAV=2"]);
        assert_eq!(brazil("RUA AUGUSTA, 50 - 3º AND, SALA 31"), ["3º AND=3"]);
        assert_eq!(brazil("AV PAULISTA, 1000, 1 E 2 AND"), ["1 E 2 AND=1;2"]);
        assert_eq!(brazil("AV PAULISTA, 1000, 4 ANDAR"), ["4 ANDAR=4"]);
        assert!(brazil("RUA DO PAVAO, 12").is_empty());
        assert!(brazil("AND 2, RUA AUGUSTA").is_empty());
    }

    #[test]
    fn turkish() {
        assert_eq!(values("Cumhuriyet Bulvarı 66 Kat:2"), ["2"]);
        assert_eq!(
            values("Seyit Ahmet Mahallesi 787 Sokak No: 2 Kat: 1 R08"),
            ["1"]
        );
        assert_eq!(values("Pelican Mall Avm 1.Kat No:102-103"), ["1"]);
        assert_eq!(texts("Pelican Mall Avm 1.Kat No:102-103"), ["1.Kat"]);
        assert_eq!(values("Atatürk Cad. Zemin Kat. No: 18-D"), ["0"]);
        assert_eq!(values("Atatürk Cad. Bodrum Kat"), ["-1"]);
    }

    #[test]
    fn not_floors() {
        assert!(values("Upper Ground Floor, Meera Complex").is_empty());
        assert!(values("Unit 5 Floor").is_empty());
        assert!(values("Building 5 Level").is_empty());
        assert!(values("Shop Level L01, Charlestown Square").is_empty());
        assert!(values("Piano di Sorrento").is_empty());
        assert!(values("Mezzanine Floor, Main St").is_empty());
        assert!(values("Ground Station Road 5").is_empty());
        assert!(values("BARAJ CAD. E BLOK NO:55F SEYHAN").is_empty());
        assert!(values("Merkez Çarşı No:4/54F A Blok").is_empty());
        assert!(values("Merkez Çarşı No 54F A Blok").is_empty());
    }

    #[test]
    fn used_parts_win() {
        // The split took `Level` for the street and `2` for its number.
        let line = "Level 2, Main St";
        assert!(floors(line, &[&line[0..5], &line[6..7]]).is_empty());
        let line = "Floor Street 3, 2nd Floor";
        assert_eq!(
            floors(line, &[&line[0..12], &line[13..14]])
                .into_iter()
                .map(|f| f.text)
                .collect::<Vec<_>>(),
            ["2nd Floor"]
        );
    }

    #[test]
    fn floors_by_name() {
        assert_eq!(
            named_floors("726 58th St, Lower Level", &[]),
            ["Lower Level"]
        );
        assert_eq!(
            named_floors("24 West 40th Street, Mezzanine Level", &[]),
            ["Mezzanine Level"]
        );
        assert_eq!(
            named_floors("30 Rockefeller Plaza, Concourse Level", &[]),
            ["Concourse Level"]
        );
        assert_eq!(named_floors("12 Main St, Main Floor", &[]), ["Main Floor"]);
        assert_eq!(named_floors("12 Main St, Mezzanine", &[]), ["Mezzanine"]);
        assert_eq!(
            named_floors("12 Main St, Lbby Level", &[]),
            Vec::<&str>::new()
        );
        assert!(named_floors("12 Main Street", &[]).is_empty());
        assert!(named_floors("take the stairs to the lower level, 12 Main St", &[]).is_empty());
        assert!(named_floors("12 Upper Street", &[]).is_empty());
        // The street's own words.
        let line = "12 Lower Level Road";
        assert!(named_floors(line, &[&line[3..]]).is_empty());
    }
}
