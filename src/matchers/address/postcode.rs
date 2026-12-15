//! Postcodes in a one-line address, for `addr:postcode`: `8200` in
//! `Weiherweg 1, 8200 Schaffhausen`, `19013-380` in `Av. Brasil 5,
//! Presidente Prudente, SP 19013-380`, `SW1A 1AA` in London. See
//! [brawer/osmdiffs#1198](https://github.com/brawer/osmdiffs/issues/1198)
//! and "Postcodes and places" in `docs/notes/2026-12-11-address-formats.md`.
//!
//! Each country has its own formats ([FORMATS]), so a postcode is only
//! looked for in the country that the feature lies in. Four digits are
//! a postcode in Switzerland and South Africa, but not in Germany.

/// The postcode formats of a country, by ISO 3166-1 code. In a format,
/// `9` is a digit, `A` a Latin letter, `X` either, `_` an optional
/// hyphen, ` ` an optional space, `~` an optional space and `^` an
/// optional dot that the canonical form leaves out; anything else
/// stands for itself.
/// The first format that matches gives the canonical form
/// ([osm_postcode]): optional hyphens and spaces are written. Adapted
/// from the `zip` patterns of Google's address metadata
/// (libaddressinput), for the countries where AllThePlaces has most
/// one-line addresses. Countries without postcodes, such as the United
/// Arab Emirates or Hong Kong, are left out.
const FORMATS: &[(&str, &[&str])] = &[
    ("AL", &["9999"]),
    ("AM", &["9999"]),
    ("AR", &["A9999AAA", "9999"]),
    ("AT", &["9999"]),
    ("AU", &["9999"]),
    ("AZ", &["AZ 9999"]),
    ("BA", &["99999"]),
    ("BD", &["9999"]),
    ("BE", &["9999"]),
    ("BG", &["9999"]),
    ("BR", &["99^999_999"]),
    ("BY", &["999999"]),
    ("CA", &["A9A 9A9"]),
    ("CH", &["9999"]),
    ("CL", &["9999999", "999_9999"]),
    ("CN", &["999999"]),
    ("CO", &["999999"]),
    ("CR", &["99999"]),
    ("CY", &["9999"]),
    ("CZ", &["999 99"]),
    ("DE", &["99999"]),
    ("DK", &["9999"]),
    ("DO", &["99999"]),
    ("DZ", &["99999"]),
    ("EC", &["999999"]),
    ("EE", &["99999"]),
    ("EG", &["99999"]),
    ("ES", &["99999"]),
    ("FI", &["99999"]),
    ("FR", &["99999"]),
    (
        "GB",
        &[
            "A9 9AA", "A99 9AA", "AA9 9AA", "AA99 9AA", "A9A 9AA", "AA9A 9AA",
        ],
    ),
    ("GE", &["9999"]),
    ("GR", &["999 99"]),
    ("GT", &["99999"]),
    ("HR", &["99999"]),
    ("HU", &["9999"]),
    ("ID", &["99999"]),
    ("IE", &["A99 XXXX", "D6W XXXX"]),
    ("IL", &["9999999", "99999"]),
    ("IN", &["999~999"]),
    ("IS", &["999"]),
    ("IT", &["99999"]),
    ("JP", &["999_9999"]),
    ("KE", &["99999"]),
    ("KR", &["99999"]),
    ("KW", &["99999"]),
    ("KZ", &["999999"]),
    ("LK", &["99999"]),
    ("LT", &["LT_99999", "99999"]),
    ("LU", &["L_9999", "9999"]),
    ("LV", &["LV_9999"]),
    ("MA", &["99999"]),
    ("MD", &["MD_9999", "9999"]),
    ("MK", &["9999"]),
    ("MT", &["AAA 9999"]),
    ("MX", &["99999"]),
    ("MY", &["99999"]),
    ("NG", &["999999"]),
    ("NL", &["9999 AA"]),
    ("NO", &["9999"]),
    ("NZ", &["9999"]),
    ("PE", &["99999"]),
    ("PH", &["9999"]),
    ("PK", &["99999"]),
    ("PL", &["99_999"]),
    ("PR", &["99999_9999", "99999"]),
    ("PT", &["9999_999"]),
    ("RO", &["999999"]),
    ("RS", &["99999"]),
    ("RU", &["999999"]),
    ("SA", &["99999"]),
    ("SE", &["999 99"]),
    ("SG", &["999999"]),
    ("SI", &["SI_9999", "9999"]),
    ("SK", &["999 99"]),
    ("TH", &["99999"]),
    ("TN", &["9999"]),
    ("TR", &["99999"]),
    ("TW", &["999999", "99999", "999"]),
    ("UA", &["99999"]),
    ("US", &["99999_9999", "99999"]),
    ("UY", &["99999"]),
    ("VN", &["999999"]),
    ("ZA", &["9999"]),
];

/// Country prefixes that some lines write before a postcode, as in
/// `CH-8001 Zürich`, `D-10115 Berlin` or `B-9150 Kruibeke`. They are
/// part of the postcode's text, but not of its value: OSM writes
/// `8001`.
const PREFIXES: &[(&str, &[&str])] = &[
    ("AT", &["A"]),
    ("BE", &["B"]),
    ("CH", &["CH"]),
    ("CZ", &["CZ"]),
    ("DE", &["D"]),
    ("DK", &["DK"]),
    ("ES", &["E"]),
    ("FI", &["FI", "SF"]),
    ("FR", &["F"]),
    ("HR", &["HR"]),
    ("HU", &["H"]),
    ("IT", &["I"]),
    ("NL", &["NL"]),
    ("NO", &["N"]),
    ("PL", &["PL"]),
    ("PT", &["P"]),
    ("SE", &["S", "SE"]),
    ("SK", &["SK"]),
];

/// Words after which a number is not a postcode, but a post box
/// (`PF 1403`, `Postfach`, `P.O. Box`, `BP`, `Case postale`, `Cx`,
/// `Apartado`), a plot (`Erf 5219` in South Africa, `Lot`,
/// `Stand`, `Portion`) or a house or unit number (`No.`, `Nos.`, `Nr.`).
/// Lowercase, without a trailing dot.
const NOT_AFTER: &[&str] = &[
    "apartado", "apdo", "box", "bp", "caixa", "cx", "erf", "lot", "no", "nos", "nr", "pf", "plot",
    "portion", "postale", "postfach", "ptn", "stand",
];

/// Whether the word that ends `before`, the text of a line before a
/// postcode, is one of [NOT_AFTER].
fn after_excluded_word(before: &str) -> bool {
    let before = before.trim_end_matches(|c: char| c.is_whitespace() || c == ':' || c == '.');
    let word = before
        .rsplit(|c: char| !c.is_alphanumeric() && c != '.')
        .next()
        .unwrap_or("")
        .trim_end_matches('.')
        .to_lowercase();
    // `P.O. Box`: the last word is enough.
    NOT_AFTER.contains(&word.as_str())
}

/// The postcode formats of the country with ISO 3166-1 code `country`.
fn formats(country: &str) -> &'static [&'static str] {
    FORMATS
        .iter()
        .find(|(c, _)| *c == country)
        .map_or(&[], |(_, f)| f)
}

/// The length in bytes of the start of `s` that `format` matches, and
/// the postcode in its canonical form.
fn match_format(s: &str, format: &str) -> Option<(usize, String)> {
    let bytes = s.as_bytes();
    let mut at = 0;
    let mut out = String::new();
    for f in format.chars() {
        let c = bytes.get(at).map(|b| *b as char);
        match f {
            '9' | 'A' | 'X' => {
                let c = c?;
                let ok = match f {
                    '9' => c.is_ascii_digit(),
                    'A' => c.is_ascii_alphabetic(),
                    _ => c.is_ascii_alphanumeric(),
                };
                if !ok {
                    return None;
                }
                out.push(c.to_ascii_uppercase());
                at += 1;
            }
            '~' | '^' => {
                if c == Some(if f == '~' { ' ' } else { '.' }) {
                    at += 1;
                }
            }
            '_' | ' ' => {
                let sep = if f == '_' { '-' } else { ' ' };
                // `8001`, `80-01`: a hyphen may be written as `-` or a
                // dash, or left out; a space may also be left out.
                if f == '_' && matches!(c, Some('-')) {
                    at += 1;
                } else if f == '_' && s[at..].starts_with('–') {
                    at += '–'.len_utf8();
                } else if f == ' ' && matches!(c, Some(' ')) {
                    at += 1;
                }
                out.push(sep);
            }
            literal => {
                if !c?.eq_ignore_ascii_case(&literal) {
                    return None;
                }
                out.push(literal);
                at += 1;
            }
        }
    }
    Some((at, out))
}

/// A postcode found in a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Postcode<'a> {
    /// The postcode as written in the line: `8200`, `19013-380`.
    pub(crate) text: &'a str,
    /// In its canonical form: `19013-380` for `19013380`, `1234 AB`
    /// for `1234ab`.
    pub(crate) value: String,
}

/// The postcodes in `line`, in the formats of the country with ISO
/// 3166-1 code `country`, outside the slices of `used` (which must be
/// slices of `line`; others are ignored). A postcode is a whole token:
/// no letter or digit may touch it, so `8001` isn't found in `18001`
/// or `8001a`.
pub(crate) fn postcodes<'a>(line: &'a str, used: &[&str], country: &str) -> Vec<Postcode<'a>> {
    let formats = formats(country);
    if formats.is_empty() {
        return Vec::new();
    }
    let mut masked = vec![false; line.len()];
    let base = line.as_ptr() as usize;
    for part in used {
        let at = (part.as_ptr() as usize).wrapping_sub(base);
        if at <= line.len() && at + part.len() <= line.len() {
            masked[at..at + part.len()].fill(true);
        }
    }
    let mut found = Vec::new();
    let mut prev: Option<char> = None;
    let mut skip_to = 0;
    for (i, c) in line.char_indices() {
        let starts =
            i >= skip_to && c.is_alphanumeric() && !prev.is_some_and(char::is_alphanumeric);
        prev = Some(c);
        if !starts || masked[i] {
            continue;
        }
        // `CH-8001`: the prefix, if any, and where the postcode starts.
        let prefixed = PREFIXES
            .iter()
            .find(|(c, _)| *c == country)
            .into_iter()
            .flat_map(|(_, prefixes)| prefixes.iter())
            .find_map(|prefix| {
                let at = i + prefix.len();
                let head = line.get(i..at)?;
                (head.eq_ignore_ascii_case(prefix) && line[at..].starts_with('-')).then_some(at + 1)
            });
        let candidates = [Some(i), prefixed];
        for (at, format) in candidates
            .iter()
            .flatten()
            .flat_map(|at| formats.iter().map(move |f| (*at, f)))
        {
            let Some((len, value)) = match_format(&line[at..], format) else {
                continue;
            };
            let end = at + len;
            let touches = line[end..]
                .chars()
                .next()
                .is_some_and(char::is_alphanumeric);
            if touches || masked[i..end].iter().any(|m| *m) || after_excluded_word(&line[..i]) {
                continue;
            }
            found.push(Postcode {
                text: &line[i..end],
                value,
            });
            skip_to = end;
            break;
        }
    }
    found
}

/// `value`, a postcode of the country with ISO 3166-1 code `country`,
/// in its canonical form if it has one of the country's formats:
/// `1234 AB` for `1234ab`. Otherwise `None`.
pub(crate) fn osm_postcode(value: &str, country: &str) -> Option<String> {
    let value = value.trim();
    formats(country).iter().find_map(|format| {
        match_format(value, format)
            .filter(|(len, _)| *len == value.len())
            .map(|(_, canonical)| canonical)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found<'a>(line: &'a str, used: &[&str], country: &str) -> Vec<(&'a str, String)> {
        postcodes(line, used, country)
            .into_iter()
            .map(|p| (p.text, p.value))
            .collect()
    }

    fn values(line: &str, country: &str) -> Vec<String> {
        postcodes(line, &[], country)
            .into_iter()
            .map(|p| p.value)
            .collect()
    }

    #[test]
    fn four_digits() {
        let line = "Weiherweg 1, 8200 Schaffhausen, Switzerland";
        let used = [&line[0..9], &line[10..11]];
        assert_eq!(found(line, &used, "CH"), [("8200", "8200".into())]);
        // The house number is used, so it isn't a postcode.
        let line = "Bahnhofstrasse 1234";
        assert_eq!(found(line, &[&line[15..]], "CH"), []);
        assert_eq!(
            values("Bedworth Park, Vereeniging, Gauteng, 1939", "ZA"),
            ["1939"]
        );
        // Four digits are no German postcode.
        assert_eq!(
            values("Hauptstr. 5, 1234 Berlin", "DE"),
            Vec::<String>::new()
        );
        // Whole tokens only.
        assert_eq!(values("18001 Zürich", "CH"), Vec::<String>::new());
        assert_eq!(values("8001a", "CH"), Vec::<String>::new());
        assert_eq!(
            found("CH-8001 Zürich", &[], "CH"),
            [("CH-8001", "8001".into())]
        );
        assert_eq!(
            found("B-9150 Kruibeke", &[], "BE"),
            [("B-9150", "9150".into())]
        );
        assert_eq!(
            found("A-3830 Waidhofen", &[], "AT"),
            [("A-3830", "3830".into())]
        );
        // Not another country's prefix.
        assert_eq!(
            found("F-3830 Waidhofen", &[], "AT"),
            [("3830", "3830".into())]
        );
    }

    #[test]
    fn post_boxes_and_plots() {
        assert_eq!(values("Hauptstr. 42, PF 1403", "CH"), Vec::<String>::new());
        assert_eq!(values("Postfach: 1403, 8001 Zürich", "CH"), ["8001"]);
        assert_eq!(values("Case postale 1234", "CH"), Vec::<String>::new());
        assert_eq!(values("ERF 5219, HILLBROW", "ZA"), Vec::<String>::new());
        assert_eq!(values("P.O. Box 1234, Pretoria 0001", "ZA"), ["0001"]);
        assert_eq!(values("CX 12345678", "BR"), Vec::<String>::new());
    }

    #[test]
    fn brazil() {
        assert_eq!(
            values("Presidente Prudente, SP 19013-380", "BR"),
            ["19013-380"]
        );
        assert_eq!(values("Rio de Janeiro - RJ, 20765000", "BR"), ["20765-000"]);
        assert_eq!(values("CEP 20765–000", "BR"), ["20765-000"]);
        assert_eq!(values("Centro, 04.559-000", "BR"), ["04559-000"]);
        assert_eq!(values("Rua X, 123", "BR"), Vec::<String>::new());
    }

    #[test]
    fn letters() {
        assert_eq!(values("London SW1A 1AA", "GB"), ["SW1A 1AA"]);
        assert_eq!(values("London sw1a1aa", "GB"), ["SW1A 1AA"]);
        assert_eq!(values("Manchester M1 1AE", "GB"), ["M1 1AE"]);
        assert_eq!(values("Toronto, ON M5V 2T6", "CA"), ["M5V 2T6"]);
        assert_eq!(values("1234ab Amsterdam", "NL"), ["1234 AB"]);
        assert_eq!(values("Riga, LV-1050", "LV"), ["LV-1050"]);
        assert_eq!(values("Dublin 2, D02 X285", "IE"), ["D02 X285"]);
    }

    #[test]
    fn separators() {
        assert_eq!(values("00-950 Warszawa", "PL"), ["00-950"]);
        assert_eq!(values("1000-001 Lisboa", "PT"), ["1000-001"]);
        assert_eq!(values("110 00 Praha 1", "CZ"), ["110 00"]);
        assert_eq!(values("11000 Praha", "CZ"), ["110 00"]);
        assert_eq!(values("75015 Paris", "FR"), ["75015"]);
        assert_eq!(values("Bengaluru 560 001", "IN"), ["560001"]);
        assert_eq!(values("Cambridge, MA 02139-4307", "US"), ["02139-4307"]);
        assert_eq!(values("Cambridge, MA 02139", "US"), ["02139"]);
        assert_eq!(values("東京都 100-0005", "JP"), ["100-0005"]);
    }

    #[test]
    fn canonical() {
        assert_eq!(osm_postcode("20765000", "BR").as_deref(), Some("20765-000"));
        assert_eq!(osm_postcode("8001", "CH").as_deref(), Some("8001"));
        assert_eq!(osm_postcode("80011", "CH"), None);
        assert_eq!(osm_postcode("8001", "AE"), None);
    }
}
