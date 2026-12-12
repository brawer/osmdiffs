//! Units in a one-line address, for `addr:unit`: `Shop 22` in `Cnr
//! Easton Rd & Golden Hwy, Shop 22, Evaton Mall`, `Ste 100` in `123
//! Main St Ste 100`, `LOJA 01` in `Av. Paulista, 1000, LOJA 01`. See
//! [brawer/osmdiffs#1197](https://github.com/brawer/osmdiffs/issues/1197)
//! and "Units" in `docs/notes/2026-12-11-address-formats.md`.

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
/// building in Turkey.
const UNIT_WORDS: &[&str] = &[
    "apartment",
    "flat",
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
    "unit",
    "units",
];

/// Words between a unit word and its number: `Shop No. 5`, `Suite #
/// 100`, `Loja nº 01`. Lowercase.
const NUMBER_SIGNS: &[&str] = &[
    "#", "n°", "nº", "no", "no.", "nr", "nr.", "num", "num.", "number",
];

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
fn is_unit_number(word: &str) -> bool {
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
    let lower = word.to_lowercase();
    let digits = lower.bytes().take_while(u8::is_ascii_digit).count();
    let ordinal = digits > 0 && matches!(&lower[digits..], "st" | "nd" | "rd" | "th" | "º" | "ª");
    word.bytes().any(|b| b.is_ascii_digit()) && !ordinal
}

/// If `word` is a unit word with its number glued to it, as in `LJ14`,
/// `Loja3`, `lok.10U`, `Lj.131` or `Unit#004`, the byte offset of the
/// number. Without a `.`, `:` or `#` between them, the number must
/// start with a digit, so that `UNITY` is no unit.
fn glued_number(word: &str) -> Option<usize> {
    UNIT_WORDS
        .iter()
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
        let word = word.trim_end_matches(['.', ':']);
        // The word with the unit's number, and where that starts.
        let (first, value_start) = if UNIT_WORDS.contains(&word) && adjacent(i) {
            let mut first = i + 1;
            if NUMBER_SIGNS.contains(&lower(first).as_str()) && adjacent(first) {
                first += 1;
            }
            // `Suite #100`
            let number = text(first).strip_prefix('#').unwrap_or(text(first));
            if !is_unit_number(number) {
                i += 1;
                continue;
            }
            (first, words[first].1 - number.len())
        } else if let Some(at) = glued_number(text(i)) {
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
            if joined_by_word {
                k += 2;
            } else if joined_by_sign {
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
            // number 89, unlike `Shop 217/219` at the end of a part or
            // `Lj.213/214 Coimbra Shopping` in Portugal.
            if last == first
                && matches!(word, "unit" | "shop" | "suite")
                && adjacent(last)
                && text(last + 1).starts_with(char::is_alphabetic)
                && let Some((unit, number)) = line[value_start..end].split_once('/')
                && !unit.is_empty()
                && !number.is_empty()
                && number.bytes().all(|b| b.is_ascii_digit())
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

/// ATP's own `addr:unit`, as OSM would write it: the numbers of its
/// units without the unit word, joined by `;` and without repeats,
/// as [units] gives them for a line. `Suite 100` gives `100`, `Shop
/// No. 7 & 8` gives `7;8`, `Unit 5, Suite 3` gives `5;3`, and `#4`
/// gives `4`.
/// Otherwise, as when there is no unit word (`100`, `7;8`), or when
/// the value has more than its units (`Level 2, Shop 5`, `Suite 100
/// Westfield`), the value is kept, trimmed, so that a floor or a
/// building's name isn't lost
/// ([brawer/osmdiffs#1207](https://github.com/brawer/osmdiffs/issues/1207)).
pub(crate) fn osm_unit(value: &str) -> String {
    parse_unit(value).unwrap_or_else(|| value.trim().to_string())
}

/// Whether ATP's `addr:unit` is understood: it is only unit numbers
/// (`100`, `L48`, `7;8`, `#4`), or only units with their word (`Suite
/// 100`, `Shop 7 & 8`). `Level 2`, `Westfield` and `Level 2, Shop 5`
/// are not.
pub(crate) fn is_understood_unit(value: &str) -> bool {
    parse_unit(value).is_some()
}

/// ATP's `addr:unit` as [osm_unit] writes it, or `None` if it isn't
/// understood ([is_understood_unit]).
fn parse_unit(value: &str) -> Option<String> {
    let value = value.trim();
    // `#160`, `#5 & 6`, as `Unit #160` would be read.
    if let Some(rest) = value.strip_prefix('#') {
        return parse_unit(&format!("Unit {}", rest.trim_start()));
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
    let mut values: Vec<&str> = Vec::new();
    for v in found.iter().flat_map(|u| &u.values) {
        if !values.contains(v) {
            values.push(v);
        }
    }
    Some(values.join(";"))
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
    fn atp_units() {
        assert_eq!(osm_unit("Suite 100"), "100");
        assert_eq!(osm_unit(" Ste. 100 "), "100");
        assert_eq!(osm_unit("Shop 4"), "4");
        assert_eq!(osm_unit("Shop No. 7 & 8"), "7;8");
        assert_eq!(osm_unit("Unit 5, Suite 3"), "5;3");
        assert_eq!(osm_unit("Unit 5 and Unit 6"), "5;6");
        assert_eq!(osm_unit("Unit 1, Unit 1"), "1");
        assert_eq!(osm_unit("LOJA 01"), "01");
        assert_eq!(osm_unit("Loja3"), "3");
        // No unit word: kept as is.
        assert_eq!(osm_unit("100"), "100");
        assert_eq!(osm_unit("L48"), "L48");
        assert_eq!(osm_unit("7;8"), "7;8");
        assert_eq!(osm_unit("#4"), "4");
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
            assert!(is_understood_unit(unit), "{unit}");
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
            assert!(!is_understood_unit(unit), "{unit}");
        }
    }
}
