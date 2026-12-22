//! Hungarian addresses that give a cadastral parcel number
//! (*helyrajzi szám*, `hrsz.`) instead of a house number: `Rákóczi út
//! hrsz 483.`, `Dózsa György út 3010/9 hrsz.`, `0116/12 hrsz.`. OSM
//! Hungary tags the parcel number as `addr:conscriptionnumber`, with
//! any leading zero kept, since `051/2` (outskirts) and `51/2` (in
//! town) are different parcels; see
//! [Hungary/Jelölési példák](https://wiki.openstreetmap.org/wiki/Hungary/Jel%C3%B6l%C3%A9si_p%C3%A9ld%C3%A1k)
//! and "Hungary" in `docs/notes/2026-12-11-address-formats.md`.

/// Words that only mark a parcel number: `hrsz.`, `helyrajzi szám`.
/// Lowercase, without a trailing dot.
pub(super) const PARCEL_WORDS: &[&str] = &["hrsz", "helyrajzi", "szám", "számú"];

/// Words that name the outskirts or the inner area of a town, not a
/// street: `Külterület 0107/2 helyrajzi szám`, `Belterület hrsz
/// 1437/54`. Lowercase.
const AREA_WORDS: &[&str] = &["belterület", "külterület"];

/// A parcel number and the street before it, if any, as written in a
/// line; see [split_parcel].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Parcel<'a> {
    /// The street, as written: `Rákóczi út` in `Rákóczi út hrsz 483.`.
    /// `None` if the line names none, or only the outskirts.
    pub(crate) street: Option<&'a str>,
    /// The parcel number, as written but for a trailing dot: `483`,
    /// `3010/9`, `0116/12`.
    pub(crate) parcel: &'a str,
}

/// The parts of `line` between whitespace, commas and brackets, with
/// their byte offsets.
fn tokens(line: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in line.char_indices() {
        let sep = c.is_whitespace() || matches!(c, ',' | '(' | ')' | ';');
        match (sep, start) {
            (true, Some(s)) => {
                out.push((s, &line[s..i]));
                start = None;
            }
            (false, None) => start = Some(i),
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push((s, &line[s..]));
    }
    out
}

/// `token` without a trailing dot or colon, if it is a parcel number:
/// digits, optionally `/` and digits (`483`, `3010/9`, `0116/12`).
fn parcel_number(token: &str) -> Option<&str> {
    let t = token.trim_end_matches(['.', ':']);
    let mut parts = t.split('/');
    let first = parts.next()?;
    let ok = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    let rest: Vec<&str> = parts.collect();
    (ok(first) && rest.len() <= 1 && rest.iter().all(|p| ok(p))).then_some(t)
}

/// If `token` has a word that marks a parcel number (`hrsz`, `HRSZ.`,
/// `hrsz:`, `Hrsz034/22`, `3437/87hrsz.`, `helyrajzi`), what precedes
/// that word in it, without a `/`, and what follows it, without a dot
/// or colon.
fn marker(token: &str) -> Option<(&str, &str)> {
    // ASCII lowercase keeps the byte offsets.
    let lower = token.to_ascii_lowercase();
    let (start, end) = match lower.find("hrsz") {
        Some(at) => (at, at + "hrsz".len()),
        None if lower == "helyrajzi" => (0, token.len()),
        None => return None,
    };
    let before = token[..start].trim_end_matches('/');
    let rest = &token[end..];
    // `hrsz-ú` (with a parcel number) gives nothing after the word.
    let after = if rest.starts_with('-') {
        ""
    } else {
        rest.trim_start_matches(['.', ':'])
    };
    Some((before, after))
}

/// The parcel number of a Hungarian line, and the street before it:
/// `Rákóczi út hrsz 483.` gives `Rákóczi út` and `483`, `Dózsa György
/// út 3010/9 hrsz.` gives `Dózsa György út` and `3010/9`, `Zámori út
/// Hrsz034/22` gives `Zámori út` and `034/22`, and `0116/12 hrsz.` or
/// `Külterület 0107/2 helyrajzi szám` give no street. The number may
/// follow `hrsz` or come before it. The street is the comma-separated
/// part of the line before both, so a town before it (`Budapest,
/// Rákóczi út hrsz 483.`) is left out. What follows is left out too, as
/// in `Erzsébet utca 566/1 hrsz. (Sportpálya)`. `None` if the line has
/// no such word, or no parcel number beside it.
pub(crate) fn split_parcel(line: &str) -> Option<Parcel<'_>> {
    let tokens = tokens(line);
    let (i, (marker_at, glued_before, glued_after)) = tokens
        .iter()
        .enumerate()
        .find_map(|(i, (at, t))| marker(t).map(|(b, a)| (i, (*at, b, a))))?;
    let before = i
        .checked_sub(1)
        .and_then(|j| parcel_number(tokens[j].1).map(|p| (tokens[j].0, p)));
    let (parcel, end) = if !glued_before.is_empty() {
        (parcel_number(glued_before)?, marker_at)
    } else if !glued_after.is_empty() {
        (parcel_number(glued_after)?, marker_at)
    } else if let Some((at, parcel)) = before {
        (parcel, at)
    } else {
        let (_, next) = tokens.get(i + 1)?;
        (parcel_number(next)?, marker_at)
    };
    let street = line[..end]
        .rsplit(',')
        .map(|s| s.trim_matches(|c: char| c.is_whitespace() || matches!(c, '(' | '-')))
        .find(|s| !s.is_empty())
        .map(without_district)
        .filter(|s| {
            s.chars().filter(|c| c.is_alphabetic()).nth(1).is_some()
                && !AREA_WORDS.contains(&s.to_lowercase().as_str())
        });
    Some(Parcel { street, parcel })
}

/// `street` without a Budapest district, `01` to `23`, before it:
/// `Teleki László tér` for `08 Teleki László tér`.
fn without_district(street: &str) -> &str {
    match street.split_once(' ') {
        Some((district, rest))
            if district.len() == 2
                && district.parse::<u8>().is_ok_and(|d| (1..=23).contains(&d)) =>
        {
            rest.trim_start()
        }
        _ => street,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(line: &str) -> Option<(Option<&str>, &str)> {
        split_parcel(line).map(|p| (p.street, p.parcel))
    }

    // The test addresses below are from AllThePlaces, run
    // 2026-12-19-13-33-01.

    #[test]
    fn number_after() {
        assert_eq!(
            split("Rákóczi út hrsz 483."),
            Some((Some("Rákóczi út"), "483"))
        );
        assert_eq!(
            split("Dózsa György út hrsz. 721/1"),
            Some((Some("Dózsa György út"), "721/1"))
        );
        assert_eq!(
            split("Maklári út hrsz.: 012/51"),
            Some((Some("Maklári út"), "012/51"))
        );
        assert_eq!(split("hrsz: 7096"), Some((None, "7096")));
        assert_eq!(split("HRSZ 0779/9"), Some((None, "0779/9")));
        assert_eq!(
            split("Zámori út Hrsz034/22."),
            Some((Some("Zámori út"), "034/22"))
        );
        assert_eq!(
            split("Kabai útfél (HRSZ 0228/2)"),
            Some((Some("Kabai útfél"), "0228/2"))
        );
        assert_eq!(split("Belterület hrsz 1437/54"), Some((None, "1437/54")));
        assert_eq!(
            split("08 Teleki László tér 1429 hrsz."),
            Some((Some("Teleki László tér"), "1429"))
        );
    }

    #[test]
    fn number_before() {
        assert_eq!(
            split("Dózsa György út 3010/9 hrsz."),
            Some((Some("Dózsa György út"), "3010/9"))
        );
        assert_eq!(
            split("Kossuth Lajos utca 1610 hrsz"),
            Some((Some("Kossuth Lajos utca"), "1610"))
        );
        assert_eq!(split("0116/12 hrsz."), Some((None, "0116/12")));
        assert_eq!(
            split("257/1 hrsz-ú kivett közterület"),
            Some((None, "257/1"))
        );
        assert_eq!(
            split("Szentgyörgyfalvi út 26420/1. hrsz."),
            Some((Some("Szentgyörgyfalvi út"), "26420/1"))
        );
        assert_eq!(
            split("Szabadság tér, 478 hrsz"),
            Some((Some("Szabadság tér"), "478"))
        );
        assert_eq!(
            split("Erzsébet utca 566/1 hrsz. (Sportpálya)"),
            Some((Some("Erzsébet utca"), "566/1"))
        );
        assert_eq!(
            split("Juhász Gyula utca 3437/87hrsz."),
            Some((Some("Juhász Gyula utca"), "3437/87"))
        );
        assert_eq!(
            split("Győri út 1480/hrsz."),
            Some((Some("Győri út"), "1480"))
        );
        assert_eq!(
            split("Külterület 0107/2 helyrajzi szám"),
            Some((None, "0107/2"))
        );
    }

    #[test]
    fn none() {
        assert_eq!(split("Rákóczi út 12."), None);
        assert_eq!(split("Jókai utca hrsz."), None);
        assert_eq!(split("hrsz"), None);
    }
}
