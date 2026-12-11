//! Addresses on a road, at a kilometre: `SS 16 KM 309+314`, `N-630,
//! Km 177`, `Carretera Guadalajara - Chapala, Km 17.5`, `ROD BR 324,
//! SN KM 12`, `KM 14.5 CARRETERA AL PACIFICO`. OSM tags them with the
//! road in `addr:street` and the distance in `addr:milestone`, as the
//! [proposal](https://wiki.openstreetmap.org/wiki/Proposal:Addr:milestone)
//! describes. See `docs/notes/2026-12-11-address-formats.md`.

/// Words for a kilometre, lowercase, without a trailing dot.
const KM_WORDS: &[&str] = &[
    "k.m",
    "kilometro",
    "kilómetro",
    "km",
    "quilometro",
    "quilômetro",
];

/// Words that say a line has no house number, such as Brazil's `SN`
/// in `ROD BR 324, SN KM 12`. Lowercase.
const NO_NUMBER_WORDS: &[&str] = &[
    "s/n",
    "s/nº",
    "s/n°",
    "s/no",
    "sin numero",
    "sin número",
    "sn",
    "snc",
];

/// The road and the kilometre of an address such as `SS 16 KM 309+314`,
/// with both as written in `line`: `SS 16` and `309+314`. `None` if
/// the line names no kilometre, or no road with letters next to it.
pub(super) fn split_milestone(line: &str) -> Option<(&str, &str)> {
    split_road_km(line)
}

/// Whether `line` says that it has no house number, with `S/N`, `SN`,
/// `SNC` (*senza numero civico*) or `sin número`, as in `SS 16 KM
/// 309+314 SNC`. OSM tags that `nohousenumber=yes`.
pub(super) fn says_no_number(line: &str) -> bool {
    let lower = line.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')' | '-'))
        .map(|w| w.trim_end_matches('.'))
        .filter(|w| !w.is_empty())
        .collect();
    words.iter().any(|w| NO_NUMBER_WORDS.contains(w))
        || words
            .windows(2)
            .any(|w| NO_NUMBER_WORDS.contains(&format!("{} {}", w[0], w[1]).as_str()))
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
const CORNER_WORDS: &[&str] = &["cor", "esq", "esquina"];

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

/// The kilometre as `addr:milestone` gives it: a number in kilometres,
/// with a dot before any fraction, and without trailing zeros. `309+314`
/// (309 km and 314 m) gives `309.314`, `63.500` and `63, 5` give
/// `63.5`, `9+5` gives `9.005`. `None` if `km` isn't such a number.
pub(crate) fn tidy_milestone(km: &str) -> Option<String> {
    let km = km.trim();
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
        // An optional letter after the digits, as in `N-4A`.
        let suffix = match chars.get(i) {
            Some(c)
                if c.is_ascii_alphabetic()
                    && !chars.get(i + 1).is_some_and(|n| n.is_alphanumeric()) =>
            {
                c.to_ascii_lowercase().to_string()
            }
            _ => String::new(),
        };
        // The letters before, over dots, spaces and a dash: `S.S. `,
        // `N-`, `BR `.
        let mut j = start;
        while j > 0 && matches!(chars[j - 1], ' ' | '-' | '.') {
            j -= 1;
        }
        let mut letters = String::new();
        while j > 0 && (chars[j - 1].is_ascii_alphabetic() || chars[j - 1] == '.') {
            j -= 1;
            if chars[j] != '.' {
                letters.insert(0, chars[j].to_ascii_lowercase());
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

/// `osm_ref`, an OSM `ref` such as `SS16`, `N-340` or `A 4`, as a
/// compact key like [ref_keys] makes.
pub(crate) fn ref_key(osm_ref: &str) -> String {
    national_roads(osm_ref)
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn no_number() {
        assert!(says_no_number("SS 16 KM 309+314 SNC"));
        assert!(says_no_number("RODOVIA MG 260. S/N. KM 18"));
        assert!(says_no_number("ROD BR 324, SN KM 12"));
        assert!(says_no_number("CARR. MIGUEL ALEMAN KM. 13.5 S/N"));
        assert!(says_no_number("Ctra. de Ronda km 5 sin número"));
        assert!(says_no_number("ROD.BR 101, S/NO., KM 8"));
        assert!(!says_no_number("N-630, Km 177"));
        assert!(!says_no_number("SNCF, Km 3"));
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
    }
}
