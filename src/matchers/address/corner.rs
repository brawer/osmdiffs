//! Addresses at a street corner, which name the cross street:
//! `Cnr Logan & Charles De Gaulle Crescent` (South Africa, Australia),
//! `BELGRANO ESQ. SARMIENTO` (Latin America, Spain), `Gurrea St cor
//! Yunque St` (Philippines), `623-631 FERNTREE GULLY RD (CNR SPRINGVALE
//! RD)`, and, without a corner word, `YALE ST AND W 26TH ST` or
//! `Hauptstr. 199/Leukersdorfer Str.`. OSM tags the cross street as
//! `addr:street:corner`. See `docs/notes/2026-12-11-address-formats.md`.

/// The two sides of a corner address, as written in the line. Neither
/// is checked yet: `side` may hold a house number (`NIEVES RAVELO 15`
/// in `NIEVES RAVELO 15 ESQ CUPIDO`), and `cross` may go on with a
/// district or city (`General Luna Ermita Manila`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Crossing<'a> {
    pub side: &'a str,
    pub cross: &'a str,
    /// The street between `side` and `cross` at a corner of three
    /// streets: `Boom` in `Cnr Bloed, Boom And Vd Walt Streets`.
    pub middle: Option<&'a str>,
    /// Whether the line says it has no house number, as in `DECIMA
    /// AVENIDA NTE. S/N ESQUINA CALLE 8 S/N`.
    pub no_number: bool,
}

use super::nonumber::strip_no_number;

/// Whether `word`, lowercase and without a trailing dot, says that a
/// corner follows: `cnr`, `esq.`, `esquina`, `cor.`, `@`. `corner`
/// counts only before a name, so not in `Corner Brook` or `Bailey's
/// Corner Rd`. `cor` without a dot doesn't count first in a line, for
/// Dutch streets named after a Cor, such as `Cor Ruysstraat`.
pub(super) fn is_corner_word(word: &str, next: Option<&str>, first: bool) -> bool {
    let w = word.to_lowercase();
    let bare = w.trim_end_matches('.');
    match bare {
        "cnr" | "crn" | "esq" | "esquina" | "@" => true,
        // French and Moroccan: `Angle rue André Maginot / Place André
        // Abbal`.
        "angle" => first,
        // `Intersection of Longmen Avenue and Yiren Road`.
        "intersection" => next.is_some_and(|n| n.eq_ignore_ascii_case("of")),
        "cor" => !first || bare.len() < w.len(),
        "corner" => next.is_some_and(|next| {
            let next = next.trim_end_matches('.').to_lowercase();
            !matches!(
                next.as_str(),
                "ave"
                    | "avenue"
                    | "blvd"
                    | "brook"
                    | "dr"
                    | "drive"
                    | "hwy"
                    | "lane"
                    | "ln"
                    | "market"
                    | "pike"
                    | "rd"
                    | "road"
                    | "shop"
                    | "shopping"
                    | "st"
                    | "store"
                    | "street"
                    | "way"
            )
        }),
        _ => false,
    }
}

/// Words that may follow a corner word: `Corner of`, `corner with`,
/// `esquina con`, `esquina com a` (Portuguese).
pub(super) const CORNER_TAIL_WORDS: &[&str] = &["of", "with", "con", "com", "a", "c/"];

/// Corner words that come before both streets, as in `Cnr Logan &
/// Kessels Rds`, even after other text: `SHOP 41 COSMO MALL Cnr
/// MALIBONGWE DR / DAWN RD`.
pub(super) const LEADING_CORNER_WORDS: &[&str] = &["angle", "cnr", "corner", "crn", "intersection"];

/// Words that join two streets: `Cnr Logan & Kessels Rds`, `Corner of
/// Queen and Marine Drive`, `RUTA 205 Y PEREYRA`, `Angle rue X / Place
/// Y`, `Cnr. Ascot + Lincoln Ave`.
pub(super) const JOIN_WORDS: &[&str] = &["&", "and", "y", "x", "at", "@", "with", "/", "et", "+"];

/// The parts of `line` between commas, semicolons and brackets, with
/// their byte offsets, trimmed and without empty ones.
fn parts(line: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, c) in line.char_indices().chain([(line.len(), ',')]) {
        if matches!(c, ',' | ';' | '(' | ')') {
            let raw = &line[start..i];
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                let lead = raw.len() - raw.trim_start().len();
                out.push((start + lead, trimmed));
            }
            start = i + c.len_utf8();
        }
    }
    out
}

/// The words of `s`, split at whitespace, with their byte offsets.
fn words(s: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in s.char_indices().chain([(s.len(), ' ')]) {
        match (c.is_whitespace(), start) {
            (true, Some(st)) => {
                out.push((st, &s[st..i]));
                start = None;
            }
            (false, None) => start = Some(i),
            _ => {}
        }
    }
    out
}

/// `s` without punctuation at its ends.
fn tidy(s: &str) -> &str {
    s.trim_matches(|c: char| {
        c.is_whitespace() || matches!(c, ',' | ';' | ':' | '-' | '–' | '&' | '/' | '.')
    })
}

/// Whether `s` may name a street: it has at least two letters, or is
/// a road number such as `R37`, `N2` or `M4`, as South African
/// corners give them: `Cnr R37 & R555`.
fn is_name(s: &str) -> bool {
    s.chars().filter(|c| c.is_alphabetic()).count() >= 2 || is_road_ref(s)
}

/// Whether `s` is a road number with one capital letter: `R37`, `N2`,
/// `M4`. Plain numbers, as in `CALLE 10 ESQ 11`, don't count, and
/// neither do shop units, which often have a dash or a leading zero:
/// `G-32 & F-30`, `L007 & L008`.
fn is_road_ref(s: &str) -> bool {
    let mut chars = s.trim().chars();
    let digits = chars.as_str().get(1..).unwrap_or("");
    chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && (1..=4).contains(&digits.len())
        && !digits.starts_with('0')
        && digits.bytes().all(|b| b.is_ascii_digit())
}

/// The street and cross street of a line with a corner word, such as
/// `Cnr Logan & Kessels Rds` or `BELGRANO ESQ. SARMIENTO`. `None` if
/// the line has no corner word, or no street on either side of it.
pub(super) fn split_corner(line: &str) -> Option<Crossing<'_>> {
    let parts = parts(line);
    for (p, &(offset, part)) in parts.iter().enumerate() {
        let ws = words(part);
        for (i, &(at, word)) in ws.iter().enumerate() {
            let next = ws.get(i + 1).map(|(_, w)| *w);
            if !is_corner_word(word, next, p == 0 && i == 0) {
                continue;
            }
            // Skip `of` in `Corner of`, `com a` in `esquina com a`.
            let mut after = at + word.len();
            for &(nat, nword) in &ws[i + 1..] {
                if !CORNER_TAIL_WORDS.contains(&nword.to_lowercase().as_str()) {
                    break;
                }
                after = nat + nword.len();
            }
            let rest = &part[after..];
            let next_part = parts.get(p + 1).map(|(_, s)| *s);
            let leading = LEADING_CORNER_WORDS.contains(&word.to_lowercase().trim_end_matches('.'));
            if i > 0
                && leading
                && let Some((side, cross)) = split_join(rest)
                && is_name(cross)
            {
                return crossing(side, cross);
            }
            if i == 0 {
                // `Cnr Logan & Kessels Rds`, `Cnr Thomas Rd &, Kardan Blvd`
                if let Some((side, cross)) = split_join(rest) {
                    let cross = if is_name(cross) { cross } else { next_part? };
                    return crossing(side, cross);
                }
                // Three streets, or a comma before the join word: `Cnr
                // Bloed, Boom And Vd Walt Streets` gives `Bloed`, `Boom`
                // and `Vd Walt Streets`, and `Cnr New England Highway,
                // And Dwyer Street` gives `New England Highway` and
                // `Dwyer Street`.
                if leading
                    && is_name(rest)
                    && let Some((middle, cross)) = next_part.and_then(after_join)
                {
                    let middle = middle.map(|m| tidy(strip_no_number(tidy(m))));
                    return crossing(rest, cross).map(|c| Crossing {
                        middle: middle.filter(|m| is_name(m)),
                        ..c
                    });
                }
                // `Rizal St., cor. Lacson St.`, `623-631 FERNTREE GULLY
                // RD (CNR SPRINGVALE RD)`
                // With the part before that if only a number is left:
                // `Avenida Lúcio Costa, 6200, esquina com a Rua São Régulo`.
                let &(prev_at, prev) = parts.get(p.checked_sub(1)?)?;
                let side = match p.checked_sub(2).map(|q| parts[q].0) {
                    Some(at) if !is_name(prev) => &line[at..prev_at + prev.len()],
                    _ => prev,
                };
                return crossing(side, rest);
            }
            // `BELGRANO ESQ. SARMIENTO`; with the part before if only a
            // number is left, as in `Avda. de España, 4 esquina Emilia
            // Pardo Bazan`.
            let mut side = &part[..at];
            if !is_name(side)
                && let Some(&(prev, _)) = p.checked_sub(1).and_then(|q| parts.get(q))
            {
                side = &line[prev..offset + at];
            }
            let cross = if is_name(rest) { rest } else { next_part? };
            return crossing(side, cross);
        }
    }
    None
}

/// The street and cross street of a line that joins two streets
/// without a corner word: `YALE ST AND W 26TH ST`, `5TH AVE &
/// BRIGHTWELL`, `RUTA 205 Y PEREYRA`, `Main St. at 2nd St.`,
/// `Hauptstr. 199/Leukersdorfer Str.`. Only the first part of the line
/// counts, so a city after a comma is never the cross street. Many
/// lines read like this but aren't, such as `Av. de Ramón y Cajal` or
/// `Piazza Trieste E Trento`, so the caller tries this only for lines
/// that split no other way, and needs OSM to have both streets nearby.
pub(crate) fn split_two_streets(line: &str) -> Option<Crossing<'_>> {
    let &(_, part) = parts(line).first()?;
    let (side, cross) = split_join(part).or_else(|| split_slash(part))?;
    crossing(side, cross)
}

/// `s` cut at its first join word, if there is a name before it:
/// `Logan` and `Kessels Rds` for `Logan & Kessels Rds`.
fn split_join(s: &str) -> Option<(&str, &str)> {
    let ws = words(s);
    ws.iter().enumerate().skip(1).find_map(|(i, &(at, word))| {
        let w = word.to_lowercase();
        let w = w.trim_end_matches('.');
        if !JOIN_WORDS.contains(&w) {
            return None;
        }
        let side = &s[..at];
        let cross = ws.get(i + 1).map_or("", |&(nat, _)| &s[nat..]);
        is_name(side).then_some((side, cross))
    })
}

/// What comes before and after the join word in `s`, which may start
/// with it: `Boom` and `Vd Walt Streets` for `Boom And Vd Walt
/// Streets`, nothing and `Dwyer Street` for `And Dwyer Street`. `None`
/// if `s` has no join word, or nothing that may name a street follows
/// it.
fn after_join(s: &str) -> Option<(Option<&str>, &str)> {
    let (before, cross) = match split_join(s) {
        Some((before, cross)) => (Some(before), cross),
        None => {
            let (first, rest) = s.split_once(char::is_whitespace)?;
            let first = first.to_lowercase();
            if !JOIN_WORDS.contains(&first.trim_end_matches('.')) {
                return None;
            }
            (None, rest)
        }
    };
    is_name(cross).then_some((before, cross))
}

/// `s` cut at a slash between two names: `Hauptstr. 199` and
/// `Leukersdorfer Str.` for `Hauptstr. 199/Leukersdorfer Str.`, but
/// not `Viale Leonardo Sciascia 180 d/e/f`, `47/49 R`, or a slash in
/// an abbreviation: `S/N` (no number), `C/ Ojén` (calle), `C/O`.
fn split_slash(s: &str) -> Option<(&str, &str)> {
    let (side, cross) = s.split_once('/')?;
    let last_word = side.split_whitespace().last().unwrap_or("");
    let last_word = last_word.trim_start_matches(['-', '.']);
    if last_word.chars().count() < 3 && !last_word.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let cross = cross.trim();
    let starts_with_letter = cross.starts_with(|c: char| c.is_alphabetic());
    let enough_letters = cross.chars().filter(|c| c.is_alphabetic()).count() >= 3;
    (!cross.contains('/') && starts_with_letter && enough_letters && is_name(side))
        .then_some((side, cross))
}

fn crossing<'a>(side: &'a str, cross: &'a str) -> Option<Crossing<'a>> {
    // `DECIMA AVENIDA NTE. S/N ESQUINA CALLE 8 S/N`
    let side = tidy(strip_no_number(tidy(side)));
    let cross = tidy(strip_no_number(tidy(cross)));
    (is_name(side) && is_name(cross) && !side.eq_ignore_ascii_case(cross)).then_some(Crossing {
        side,
        cross,
        middle: None,
        no_number: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(line: &str) -> Option<(&str, &str)> {
        split_corner(line).map(|c| (c.side, c.cross))
    }

    fn middle(line: &str) -> Option<&str> {
        split_corner(line).and_then(|c| c.middle)
    }

    fn t(line: &str) -> Option<(&str, &str)> {
        split_two_streets(line).map(|c| (c.side, c.cross))
    }

    // From AllThePlaces, run 2026-11-28.
    #[test]
    fn corners() {
        assert_eq!(
            c("Cnr Logan & Charles De Gaulle Crescent"),
            Some(("Logan", "Charles De Gaulle Crescent"))
        );
        assert_eq!(
            c("Cnr De Beers Avenue and Forsyth Road"),
            Some(("De Beers Avenue", "Forsyth Road"))
        );
        assert_eq!(
            c("Corner of Queen & Marine Drive"),
            Some(("Queen", "Marine Drive"))
        );
        assert_eq!(
            c("Woolworths, Cnr Christiaan De Wet Rd & Hendrik Potgieter Rd, Strubens Valley"),
            Some(("Christiaan De Wet Rd", "Hendrik Potgieter Rd"))
        );
        assert_eq!(
            c("Byford, Cnr Thomas Rd &, Kardan Blvd"),
            Some(("Thomas Rd", "Kardan Blvd"))
        );
        assert_eq!(
            c("623-631 FERNTREE GULLY RD (CNR SPRINGVALE RD)"),
            Some(("623-631 FERNTREE GULLY RD", "SPRINGVALE RD"))
        );
        assert_eq!(
            c("BELGRANO ESQ. SARMIENTO"),
            Some(("BELGRANO", "SARMIENTO"))
        );
        assert_eq!(
            c("BLVR. VERSALLES #127 ESQUINA CON MONTECARLO, VILLAFONTANA"),
            Some(("BLVR. VERSALLES #127", "MONTECARLO"))
        );
        assert_eq!(
            c("NIEVES RAVELO 15 ESQ CUPIDO"),
            Some(("NIEVES RAVELO 15", "CUPIDO"))
        );
        assert_eq!(
            c("Gurrea St cor Yunque St, Brgy 3"),
            Some(("Gurrea St", "Yunque St"))
        );
        assert_eq!(
            c("Rizal St., cor. Lacson St."),
            Some(("Rizal St", "Lacson St"))
        );
        assert_eq!(
            c("General Fullon Corner Zaldivar Streets"),
            Some(("General Fullon", "Zaldivar Streets"))
        );
        assert_eq!(
            c("625 Larkin Street @ Willow St."),
            Some(("625 Larkin Street", "Willow St"))
        );
        assert_eq!(
            c("Avda. de España, 4 esquina Emilia Pardo Bazan"),
            Some(("Avda. de España, 4", "Emilia Pardo Bazan"))
        );
        assert_eq!(c("calle 76 49C esquina"), None);
        assert_eq!(c("12 Corner Brook Rd"), None);
        assert_eq!(c("Cor Ruysstraat 5"), None);
        assert_eq!(
            c("DECIMA AVENIDA NTE. S/N ESQUINA CALLE 8 S/N, CENTRO"),
            Some(("DECIMA AVENIDA NTE", "CALLE 8"))
        );
        assert_eq!(
            c("SHOP 41 COSMO MALL Cnr MALIBONGWE DR / DAWN RD COSMO CITY Gauteng"),
            Some(("MALIBONGWE DR", "DAWN RD COSMO CITY Gauteng"))
        );
        assert_eq!(
            c("No. 395 Intersection of Longmen Avenue and Yiren Road"),
            Some(("Longmen Avenue", "Yiren Road"))
        );
        assert_eq!(
            c("Crosslet Street, corner with Townsend Street"),
            Some(("Crosslet Street", "Townsend Street"))
        );
        assert_eq!(
            c("Avenida Lúcio Costa, 6200, esquina com a Rua São Régulo"),
            Some(("Avenida Lúcio Costa, 6200", "Rua São Régulo"))
        );
        assert_eq!(
            c("Angle rue André Maginot / Place André Abbal"),
            Some(("rue André Maginot", "Place André Abbal"))
        );
        assert_eq!(
            c("Angle Rue Magali & Av.St Exupery"),
            Some(("Rue Magali", "Av.St Exupery"))
        );
    }

    // From AllThePlaces, in the planet lines of release 2026-12-21.
    #[test]
    fn corners_1200() {
        assert_eq!(
            c("Cnr Bloed, Boom And Vd Walt Streets"),
            Some(("Bloed", "Vd Walt Streets"))
        );
        assert_eq!(
            c("Cnr Queen, Croucher and Talbo St"),
            Some(("Queen", "Talbo St"))
        );
        assert_eq!(
            c("Cnr New England Highway, And Dwyer Street, 2320 MAITLAND"),
            Some(("New England Highway", "Dwyer Street"))
        );
        assert_eq!(middle("Cnr Bloed, Boom And Vd Walt Streets"), Some("Boom"));
        assert_eq!(
            middle("SHOP 5, CORNER KERK, ELLOF & RAHIMA MOOSA STREETS, JOHANNESBURG CBD"),
            Some("ELLOF")
        );
        assert_eq!(middle("Cnr New England Highway, And Dwyer Street"), None);
        assert_eq!(middle("Cnr Logan & Charles De Gaulle Crescent"), None);
        assert_eq!(c("Cnr of De Beers Avenue, Somerset West"), None);
        assert_eq!(
            c("Cnr R37 & R555, Shop L36-37, Tubatse Crossing Mall"),
            Some(("R37", "R555"))
        );
        assert_eq!(
            c("Cnr R511 & Beethoven Street"),
            Some(("R511", "Beethoven Street"))
        );
        assert_eq!(
            c("Cnr. Ascot + Lincoln Ave, Newmarket Park, Alberton, 1448"),
            Some(("Ascot", "Lincoln Ave"))
        );
        assert_eq!(c("Cnr Camden&Amersfoort Rd"), None);
        assert_eq!(c("URB VILLAS DE CASTRO CALLE 10 ESQ 11"), None);
    }

    #[test]
    fn road_refs() {
        assert!(is_road_ref("R37"));
        assert!(is_road_ref("N2"));
        assert!(!is_road_ref("G-32"));
        assert!(!is_road_ref("L007"));
        assert!(!is_road_ref("11"));
        assert!(!is_road_ref("RS150"));
        assert!(!is_road_ref("r37"));
        assert!(!is_road_ref("R"));
    }

    #[test]
    fn two_streets() {
        assert_eq!(t("YALE ST AND W 26TH ST"), Some(("YALE ST", "W 26TH ST")));
        assert_eq!(t("5TH AVE & BRIGHTWELL"), Some(("5TH AVE", "BRIGHTWELL")));
        assert_eq!(t("RUTA 205 Y PEREYRA"), Some(("RUTA 205", "PEREYRA")));
        assert_eq!(
            t("AV. LURO 2601 Y CÓRDOBA"),
            Some(("AV. LURO 2601", "CÓRDOBA"))
        );
        assert_eq!(t("Main St. at 2nd St."), Some(("Main St", "2nd St")));
        assert_eq!(
            t("Hauptstr. 199/Leukersdorfer Str."),
            Some(("Hauptstr. 199", "Leukersdorfer Str"))
        );
        assert_eq!(
            t("O'Connor / Sparks, Ottawa, ON K1P 5B9, Canada"),
            Some(("O'Connor", "Sparks"))
        );
        assert_eq!(t("Viale Leonardo Sciascia 180 d/e/f"), None);
        assert_eq!(t("Sacharowa 28/18 A"), None);
        assert_eq!(t("VIA ROMA, 47/49 R"), None);
        assert_eq!(t("Calle Mayor S/N"), None);
        assert_eq!(t("CALLE ENRAMADILLA - Aprox. C/ Barrau"), None);
        assert_eq!(t("via Guido Martino C/O Gallerie Big"), None);
        assert_eq!(
            t("Avda. Duquesa Villahermosa -C/ Franco y López"),
            Some(("Avda. Duquesa Villahermosa -C/ Franco", "López"))
        );
        assert_eq!(
            t("Rua Conde Almoster/Barjona Freitas"),
            Some(("Rua Conde Almoster", "Barjona Freitas"))
        );
    }
}
