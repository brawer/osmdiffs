//! One-line addresses in Colombia, as AllThePlaces gives them: `Calle
//! 5 # 10-20`, `Cra. 17 No. 122 -05`, `CR 8 10 06`, `Av. Carrera 68 No.
//! 90-88, Centro Comercial Cafam Floresta`, `Transversal 71D #29-94 Sur
//! Local 1002`. A Colombian address names the street it is on (`Calle
//! 5`), then, after `#` or `No.`, the cross street nearest to the
//! building (`10`) and the distance to it (`20`). OSM keeps the first
//! part as `addr:street` and the rest as `addr:housenumber`, without the
//! sign: `addr:street=Calle 5`, `addr:housenumber=10-20`. The general
//! rules take the `#` for a unit, as in the US, or the number of the
//! street for its house number. See "Colombia" in
//! `docs/notes/2026-12-11-address-formats.md`.

use crate::matchers::street::match_key;

/// What [split_colombian] finds in a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ColombianLine<'a> {
    /// The street, spelled out and tidied, as OSM names them: `Calle
    /// 5`, `Carrera 43A Sur`, `Avenida Carrera 68`, `Calle 3A Bis`,
    /// `Avenida Boyacá`.
    pub(crate) street: String,
    /// The street's kind, spelled out: `Calle`, `Avenida Carrera`, or
    /// `Avenida` for a named avenue or one with a number only.
    pub(crate) kind: &'static str,
    /// The street's number and what follows it, as in [Self::street]:
    /// `43A Sur`. Empty for a named street.
    pub(crate) number: String,
    /// The house number, tidied as OSM mostly writes it: `10-20`,
    /// `1A Sur-45`, `3-115 Este`, `151C-84`.
    pub(crate) housenumber: String,
    /// The part of the line from the street to the house number.
    pub(crate) used: &'a str,
}

/// The kinds of streets, folded, with their abbreviations. Two words
/// come before one, so that `Av. Calle` isn't `Av.`.
const KINDS: &[(&str, &str)] = &[
    ("avenida calle", "Avenida Calle"),
    ("avenida cl", "Avenida Calle"),
    ("avenida cll", "Avenida Calle"),
    ("av calle", "Avenida Calle"),
    ("av cl", "Avenida Calle"),
    ("av cll", "Avenida Calle"),
    ("avda calle", "Avenida Calle"),
    ("avenida carrera", "Avenida Carrera"),
    ("avenida cra", "Avenida Carrera"),
    ("avenida kr", "Avenida Carrera"),
    ("av carrera", "Avenida Carrera"),
    ("av cra", "Avenida Carrera"),
    ("av cr", "Avenida Carrera"),
    ("av kr", "Avenida Carrera"),
    ("av kra", "Avenida Carrera"),
    ("avda carrera", "Avenida Carrera"),
    ("ave carrera", "Avenida Carrera"),
    ("ave cra", "Avenida Carrera"),
    ("ave calle", "Avenida Calle"),
    ("ac", "Avenida Calle"),
    ("ak", "Avenida Carrera"),
    ("calle", "Calle"),
    ("cl", "Calle"),
    ("cll", "Calle"),
    ("clle", "Calle"),
    ("call", "Calle"),
    ("carrera", "Carrera"),
    ("cra", "Carrera"),
    ("cr", "Carrera"),
    ("crr", "Carrera"),
    ("carr", "Carrera"),
    ("kra", "Carrera"),
    ("kr", "Carrera"),
    ("k", "Carrera"),
    ("diagonal", "Diagonal"),
    ("diag", "Diagonal"),
    ("dg", "Diagonal"),
    ("transversal", "Transversal"),
    ("transv", "Transversal"),
    ("trans", "Transversal"),
    ("tv", "Transversal"),
    ("tr", "Transversal"),
    ("circular", "Circular"),
    ("cq", "Circular"),
    ("avenida", "Avenida"),
    ("av", "Avenida"),
    ("avda", "Avenida"),
    ("ave", "Avenida"),
];

/// Signs before the house number, folded: `#`, `No.`, `Nº`, `N°`,
/// `Nro.`, `Núm.`, `número`.
const SIGNS: &[&str] = &[
    "#", "no", "n", "nº", "n°", "no°", "nro", "num", "numero", "number", "n o",
];

/// The parts of the city, after a street's number (`Calle 36 Sur`) or
/// after the first part of a house number (`25 Sur - 81`).
const SIDES: &[(&str, &str)] = &[
    ("sur", "Sur"),
    ("este", "Este"),
    ("norte", "Norte"),
    ("oeste", "Oeste"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Digits,
    Letters,
    Hash,
    Dash,
    Comma,
}

/// A token of the line: a run of digits or of letters, `#`, a dash or
/// a comma. Other punctuation only separates.
#[derive(Clone, Copy, Debug)]
struct Token<'a> {
    kind: Kind,
    text: &'a str,
    start: usize,
    end: usize,
    /// Whether a space or punctuation comes right before it, and not
    /// another token.
    apart: bool,
}

fn tokens(line: &str) -> Vec<Token<'_>> {
    let mut out: Vec<Token> = Vec::new();
    let mut apart = true;
    let mut chars = line.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let kind = if c.is_ascii_digit() {
            Kind::Digits
        } else if c.is_alphabetic() {
            Kind::Letters
        } else if c == '#' {
            Kind::Hash
        } else if matches!(c, '-' | '–' | '—') {
            Kind::Dash
        } else if c == ',' || c == ';' {
            Kind::Comma
        } else {
            // `º` and `°` are part of `Nº`, `N°`.
            if matches!(c, 'º' | '°')
                && let Some(last) = out.last_mut()
                && last.end == i
                && last.kind == Kind::Letters
            {
                last.end = i + c.len_utf8();
                last.text = &line[last.start..last.end];
                continue;
            }
            apart = true;
            continue;
        };
        let mut end = i + c.len_utf8();
        if matches!(kind, Kind::Digits | Kind::Letters) {
            while let Some(&(j, d)) = chars.peek() {
                let same = match kind {
                    Kind::Digits => d.is_ascii_digit(),
                    _ => d.is_alphabetic(),
                };
                if !same {
                    break;
                }
                end = j + d.len_utf8();
                chars.next();
            }
        }
        out.push(Token {
            kind,
            text: &line[i..end],
            start: i,
            end,
            apart,
        });
        apart = false;
    }
    out
}

fn fold(t: &Token) -> String {
    match_key(t.text)
}

/// The street kind at `tokens[i..]`, and how many tokens it took.
fn kind_at(tokens: &[Token], i: usize) -> Option<(&'static str, usize)> {
    let word = |k: usize| {
        tokens
            .get(k)
            .filter(|t| t.kind == Kind::Letters && (k == i || t.apart))
            .map(fold)
    };
    let first = word(i)?;
    // A kind starts a word: not `BLOCK` in `IRRA`.
    if !tokens[i].apart {
        return None;
    }
    if let Some(second) = word(i + 1) {
        let two = format!("{first} {second}");
        if let Some((_, kind)) = KINDS.iter().find(|(k, _)| *k == two) {
            return Some((kind, 2));
        }
    }
    KINDS
        .iter()
        .find(|(k, _)| *k == first)
        .map(|(_, kind)| (*kind, 1))
}

/// Whether `t` is the letter of a street or cross street: `A` of
/// `19A`, `BB` of `79BB`, `K` of `78k`, not `Y` of `Calle 10 Y 11`.
/// Apart from the number, only `A` to `H`, since `N` and `E` may be
/// `No.` or a side, except that Cali writes `N` for *norte* in house
/// numbers (`18 N - 06`), where no sign can follow.
fn is_letter(t: &Token, in_housenumber: bool) -> bool {
    if t.kind != Kind::Letters || t.text.chars().count() > 2 {
        return false;
    }
    let f = t.text.to_lowercase();
    let mut cs = f.chars();
    let first = cs.next().unwrap_or(' ');
    let ok = |c: char| {
        c.is_ascii_lowercase()
            && (!t.apart || ('a'..='h').contains(&c) || (in_housenumber && c == 'n'))
    };
    ok(first) && cs.all(|c| c == first)
}

fn side(t: &Token) -> Option<&'static str> {
    if t.kind != Kind::Letters {
        return None;
    }
    let f = fold(t);
    SIDES.iter().find(|(k, _)| *k == f).map(|(_, v)| *v)
}

fn is_bis(t: &Token) -> bool {
    t.kind == Kind::Letters && fold(t) == "bis"
}

/// A street's or cross street's number with its letters and side, at
/// `tokens[i..]`: `19 A`, `43A Sur`, `3A Bis`, `35F Bis B`. The text,
/// tidied, and the index after it.
fn numbered(tokens: &[Token], mut i: usize, in_housenumber: bool) -> Option<(String, usize)> {
    let t = tokens.get(i)?;
    if t.kind != Kind::Digits || t.text.len() > 3 {
        return None;
    }
    let mut out = t.text.to_string();
    i += 1;
    if let Some(t) = tokens.get(i)
        && is_letter(t, in_housenumber)
    {
        out.push_str(&t.text.to_uppercase());
        i += 1;
    } else if in_housenumber
        && tokens.get(i).is_some_and(|t| t.kind == Kind::Dash)
        && let Some(t) = tokens.get(i + 1)
        && t.kind == Kind::Letters
        && t.text.chars().count() == 1
        && tokens.get(i + 2).is_some_and(|t| t.kind == Kind::Dash)
    {
        // `46-B-120`.
        out.push_str(&t.text.to_uppercase());
        i += 2;
    }
    if let Some(t) = tokens.get(i)
        && is_bis(t)
    {
        out.push_str(" Bis");
        i += 1;
        if let Some(t) = tokens.get(i)
            && is_letter(t, false)
        {
            out.push(' ');
            out.push_str(&t.text.to_uppercase());
            i += 1;
        }
    }
    if let Some(t) = tokens.get(i)
        && let Some(side) = side(t)
    {
        out.push(' ');
        out.push_str(side);
        i += 1;
    }
    Some((out, i))
}

/// The sign before a house number at `tokens[i..]`, if any, with the
/// commas around it: `#`, `, No.`, `numero`. The index after it, and
/// whether there was a sign, not only a comma.
fn sign(tokens: &[Token], mut i: usize) -> (usize, bool) {
    let mut signed = false;
    if tokens.get(i).is_some_and(|t| t.kind == Kind::Comma) {
        i += 1;
    }
    if let Some(t) = tokens.get(i) {
        let f = fold(t);
        if t.kind == Kind::Hash {
            signed = true;
            i += 1;
        } else if t.kind == Kind::Letters && SIGNS.contains(&f.as_str()) {
            // `N` alone only before a number: not `N` of a name.
            signed = true;
            i += 1;
            // `N.º`, `Nº.` folded to two words.
            if tokens
                .get(i)
                .is_some_and(|t| t.kind == Kind::Letters && matches!(fold(t).as_str(), "o" | "º"))
            {
                i += 1;
            }
        }
    }
    if signed && tokens.get(i).is_some_and(|t| t.kind == Kind::Hash) {
        i += 1;
    }
    (i, signed)
}

/// The house number at `tokens[i..]`: `10-20`, `27A - 9`, `1a sur-184`,
/// `3 -115 Este`, and, if `spaced`, `10 06` without a dash. The text,
/// tidied, and the index after it.
fn housenumber(tokens: &[Token], i: usize, spaced: bool) -> Option<(String, usize)> {
    let (cross, mut j) = numbered(tokens, i, true)?;
    let dash = tokens.get(j).is_some_and(|t| t.kind == Kind::Dash);
    if dash {
        j += 1;
    } else if !spaced || !tokens.get(j).is_some_and(|t| t.apart) {
        return None;
    }
    let t = tokens.get(j)?;
    if t.kind != Kind::Digits || t.text.len() > 3 {
        return None;
    }
    // Not a postcode or a phone number glued on: `29-94 Sur`, not
    // `29-9411`.
    let mut out = format!("{cross}-{}", t.text);
    j += 1;
    // `Calle 45 # 93 - 36 A`: a letter after the distance is rare and
    // mostly a unit, so it stays out; a side counts.
    if let Some(t) = tokens.get(j)
        && let Some(side) = side(t)
    {
        out.push(' ');
        out.push_str(side);
        j += 1;
    }
    // `14-60-12` is two numbers, or a range: leave the line alone.
    if tokens.get(j).is_some_and(|t| t.kind == Kind::Dash)
        && tokens
            .get(j + 1)
            .is_some_and(|t| t.kind == Kind::Digits && !t.apart)
    {
        return None;
    }
    // `10 06 45` without a dash is a phone number or a postcode, not a
    // house number; `#45-03 1-168` has a unit after it.
    if tokens
        .get(j)
        .is_some_and(|t| (t.kind == Kind::Digits && !dash) || (t.kind == Kind::Letters && !t.apart))
    {
        return None;
    }
    Some((out, j))
}

/// The name of a named avenue at `tokens[i..]`, up to the sign before
/// the house number: `Boyacá` of `Avenida Boyacá # 74B-31`, `Las
/// Américas` of `Av. De Las Americas No 23N-44`. The text, as written,
/// and the index of the sign.
fn avenue_name<'a>(line: &'a str, tokens: &[Token], i: usize) -> Option<(&'a str, usize)> {
    let mut j = i;
    while let Some(t) = tokens.get(j) {
        if t.kind != Kind::Letters || j - i >= 5 {
            break;
        }
        if j > i && SIGNS.contains(&fold(t).as_str()) {
            break;
        }
        j += 1;
    }
    if j == i {
        return None;
    }
    Some((line[tokens[i].start..tokens[j - 1].end].trim(), j))
}

/// The Colombian addresses in `line`, best first: the street with its
/// number, a sign, and the house number with a dash (`Calle 5 # 10-20`,
/// `Carrera 7 6-13`), or three numbers (`CR 8 10 06`, `CRA 3 # 3 59
/// ESTE`). A named avenue (`Avenida Boyacá # 74B-31`) needs the sign.
/// The street may follow a name (`MANGO TESORO Cra 25A # 1A Sur-45`)
/// and be followed by anything (`, Local 3006`).
pub(crate) fn split_colombian(line: &str) -> Vec<ColombianLine<'_>> {
    let tokens = tokens(line);
    let mut out = Vec::new();
    for i in 0..tokens.len() {
        let Some((kind, n)) = kind_at(&tokens, i) else {
            continue;
        };
        let j = i + n;
        if let Some((number, k)) = numbered(&tokens, j, false) {
            // `CR 8 10 06`, `CRA 3 # 3 59 ESTE`, `Calle 50 50A-50`.
            // Without a sign or a dash, three numbers: `CL 18 18 143`,
            // not `Calle 49 11`.
            let (h, _) = sign(&tokens, k);
            let Some((hn, end)) = housenumber(&tokens, h, true) else {
                continue;
            };
            out.push(ColombianLine {
                street: format!("{kind} {number}"),
                kind,
                number,
                housenumber: hn,
                used: &line[tokens[i].start..tokens[end - 1].end],
            });
        } else if kind == "Avenida"
            && let Some((name, k)) = avenue_name(line, &tokens, j)
        {
            let (h, signed) = sign(&tokens, k);
            if !signed {
                continue;
            }
            let Some((hn, end)) = housenumber(&tokens, h, false) else {
                continue;
            };
            out.push(ColombianLine {
                street: format!("Avenida {name}"),
                kind,
                number: String::new(),
                housenumber: hn,
                used: &line[tokens[i].start..tokens[end - 1].end],
            });
        }
    }
    out
}

/// The street names to look for in OSM for `split`, best first: the
/// street as written, then with its letter apart (`Calle 19 A` for
/// `Calle 19A`), then as an avenue or not (`Avenida Carrera 7` for
/// `Carrera 7`, `Calle 26` for `Avenida Calle 26`), as OSM names the
/// main roads of Bogotá, Cali and Medellín both ways.
pub(crate) fn colombian_street_names(split: &ColombianLine) -> Vec<String> {
    let mut numbers = vec![split.number.clone()];
    // `73N` for `73 Norte`, as Cali writes both.
    if let Some(n) = split.number.strip_suffix('N')
        && n.ends_with(|c: char| c.is_ascii_digit())
    {
        numbers.push(format!("{n} Norte"));
    } else if let Some(n) = split.number.strip_suffix(" Norte")
        && n.ends_with(|c: char| c.is_ascii_digit())
    {
        numbers.push(format!("{n}N"));
    }
    // `19A` → `19 A`; `3A Bis` → `3 A Bis`.
    let digits = split
        .number
        .chars()
        .take_while(char::is_ascii_digit)
        .count();
    if digits > 0 && split.number[digits..].starts_with(|c: char| c.is_ascii_uppercase()) {
        numbers.push(format!(
            "{} {}",
            &split.number[..digits],
            &split.number[digits..]
        ));
    }
    if split.number.is_empty() {
        return vec![split.street.clone()];
    }
    let kinds: &[&str] = match split.kind {
        "Calle" => &["Calle", "Avenida Calle"],
        "Carrera" => &["Carrera", "Avenida Carrera"],
        "Avenida Calle" => &["Avenida Calle", "Calle"],
        "Avenida Carrera" => &["Avenida Carrera", "Carrera"],
        "Avenida" => &["Avenida", "Avenida Calle", "Avenida Carrera"],
        _ => std::slice::from_ref(&split.kind),
    };
    let mut out = Vec::new();
    for kind in kinds {
        for number in &numbers {
            out.push(format!("{kind} {number}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(line: &str) -> Option<(String, String, &str)> {
        split_colombian(line)
            .into_iter()
            .next()
            .map(|s| (s.street, s.housenumber, s.used))
    }

    fn pair(line: &str) -> Option<(String, String)> {
        first(line).map(|(s, h, _)| (s, h))
    }

    fn p(s: &str, h: &str) -> Option<(String, String)> {
        Some((s.to_string(), h.to_string()))
    }

    #[test]
    fn test_split_colombian() {
        assert_eq!(pair("Calle 53 # 8-25"), p("Calle 53", "8-25"));
        assert_eq!(pair("Calle 10 # 6-17"), p("Calle 10", "6-17"));
        assert_eq!(pair("Carrera 2, No. 15-84"), p("Carrera 2", "15-84"));
        assert_eq!(pair("Cra. 17 No. 122 -05"), p("Carrera 17", "122-05"));
        assert_eq!(pair("Carrera 6 No 3 -18"), p("Carrera 6", "3-18"));
        assert_eq!(pair("calle 45b, Nº 4-14"), p("Calle 45B", "4-14"));
        assert_eq!(pair("calle 4, N° 40-00"), p("Calle 4", "40-00"));
        assert_eq!(
            pair("Calle 30 numero 18A-104 Pie del cerro"),
            p("Calle 30", "18A-104")
        );
        assert_eq!(pair("Calle 50 50A-50"), p("Calle 50", "50A-50"));
        assert_eq!(pair("Carrera 7 6-13"), p("Carrera 7", "6-13"));
        assert_eq!(pair("CR 8 10 06"), p("Carrera 8", "10-06"));
        assert_eq!(pair("CL 18 18 143"), p("Calle 18", "18-143"));
        assert_eq!(
            pair("cr 54 45 07 TRONCAL DEL CAFE"),
            p("Carrera 54", "45-07")
        );
        assert_eq!(pair("CRA 3 # 3 59 ESTE"), p("Carrera 3", "3-59 Este"));
        assert_eq!(
            pair("Calle 16 No. 3 -115 Este"),
            p("Calle 16", "3-115 Este")
        );
        assert_eq!(
            pair("CRA 43 A SUR # 7 - 170"),
            p("Carrera 43A Sur", "7-170")
        );
        assert_eq!(
            pair("Transversal 71D #29-94 Sur Local 1002"),
            p("Transversal 71D", "29-94 Sur")
        );
        assert_eq!(
            pair("Carrera 43b No 1a sur-184"),
            p("Carrera 43B", "1A Sur-184")
        );
        assert_eq!(
            pair("MANGO TESORO Cra 25A # 1A Sur-45 Local 3006"),
            p("Carrera 25A", "1A Sur-45")
        );
        assert_eq!(
            pair("Carrera 104, No. 151 C-84 (Suba)"),
            p("Carrera 104", "151C-84")
        );
        assert_eq!(pair("Carrera 50a # 27a - 9"), p("Carrera 50A", "27A-9"));
        assert_eq!(
            pair("Calle 19 A # 72 - 57 Avenida Boyacá con Calle 13"),
            p("Calle 19A", "72-57")
        );
        assert_eq!(
            pair("Av. Carrera 68 No. 90-88, CENTRO COMERCIAL CAFAM FLORESTA"),
            p("Avenida Carrera 68", "90-88")
        );
        assert_eq!(pair("Ak. 68, No. 1A-84"), p("Avenida Carrera 68", "1A-84"));
        assert_eq!(pair("AV CALLE 6 # 34-90"), p("Avenida Calle 6", "34-90"));
        assert_eq!(pair("Avenida 19 # 147 - 86"), p("Avenida 19", "147-86"));
        assert_eq!(
            pair("Avenida boyaca #74b- 31"),
            p("Avenida boyaca", "74B-31")
        );
        assert_eq!(pair("Carrera 3A bis 21A-14"), p("Carrera 3A Bis", "21A-14"));
        assert_eq!(
            pair("Calle 12f #02-09 la candelaria"),
            p("Calle 12F", "02-09")
        );
        assert_eq!(
            pair("Avenida 4 Norte No. 18 N - 06"),
            p("Avenida 4 Norte", "18N-06")
        );
        assert_eq!(pair("Dg 40A Sur # 20-15"), p("Diagonal 40A Sur", "20-15"));
        assert_eq!(
            pair("Cll. 99 No. 52-79 Centro Comercial Buenavista II Piso 2"),
            p("Calle 99", "52-79")
        );
        assert_eq!(
            pair("Calle 183 #45-03 1-168, Local 154"),
            p("Calle 183", "45-03")
        );
        assert_eq!(pair("Carrera 78k, Nº 36 - 65"), p("Carrera 78K", "36-65"));
        assert_eq!(pair("Calle 73N, No. 20-530"), p("Calle 73N", "20-530"));
        assert_eq!(
            pair("Calle 77 Sur, No .46-B-120"),
            p("Calle 77 Sur", "46B-120")
        );
        assert_eq!(pair("Calle 113 Number 7-65"), p("Calle 113", "7-65"));
        assert_eq!(pair("Ave Cra 30 # 19-20"), p("Avenida Carrera 30", "19-20"));
        // `N` apart is `No.`, not *norte*.
        assert_eq!(pair("CL 6 N 43 27 BRR VILLANUEVA"), p("Calle 6", "43-27"));
        assert_eq!(
            first("Cra. 14 #5-20, Pereira Local 314B").map(|f| f.2),
            Some("Cra. 14 #5-20")
        );
    }

    #[test]
    fn test_split_colombian_none() {
        // Two streets, not an address.
        assert_eq!(pair("Carrera 9 entre Calle 82 y Calle 84A"), None);
        assert_eq!(pair("Calle 10 Y 11 Diagonal, Santander Local 2-101"), None);
        // No house number.
        assert_eq!(pair("Calle 49 11"), None);
        assert_eq!(pair("Carrera 3, Barrio Boston"), None);
        // A kilometre.
        assert_eq!(pair("Vía al Mar Cartagena-Barranquilla, Km. 82"), None);
        assert_eq!(
            pair("C IRRA CR 5 3 98 VIA PANAMERICANA"),
            p("Carrera 5", "3-98")
        );
        // A named avenue needs a sign.
        assert_eq!(pair("Avenida Panamericana 11-50"), None);
        // A phone number, not a house number.
        assert_eq!(pair("Calle 5 # 3204567890"), None);
    }

    #[test]
    fn test_colombian_street_names() {
        let names = |line: &str| colombian_street_names(&split_colombian(line)[0]);
        assert_eq!(
            names("Calle 19A # 72-57"),
            [
                "Calle 19A",
                "Calle 19 A",
                "Avenida Calle 19A",
                "Avenida Calle 19 A"
            ]
        );
        assert_eq!(names("Ak 68 # 1-84"), ["Avenida Carrera 68", "Carrera 68"]);
        assert_eq!(
            names("Avenida 19 # 147-86"),
            ["Avenida 19", "Avenida Calle 19", "Avenida Carrera 19"]
        );
        assert_eq!(names("Avenida Boyacá # 74B-31"), ["Avenida Boyacá"]);
        assert_eq!(
            names("Calle 73N # 20-53"),
            [
                "Calle 73N",
                "Calle 73 Norte",
                "Calle 73 N",
                "Avenida Calle 73N",
                "Avenida Calle 73 Norte",
                "Avenida Calle 73 N"
            ]
        );
    }
}
