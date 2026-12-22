//! Addresses that say they have no house number: `RUA MARECHAL
//! DEODORO DA FONSECA, SN` (Brazil), `Calle Mayor S/N` (Spain), `Via
//! Roma Snc` (Italy, *senza numero civico*), `EN 125, S/N, PARQUE
//! CAMPISMO` (Portugal). OSM tags them `nohousenumber=yes`. See
//! `docs/notes/2026-12-11-address-formats.md`.

use super::corner::JOIN_WORDS;

/// Words that say a line has no house number, lowercase and without a
/// trailing dot: `S/N`, `SN`, `SNC`, `sin número`, `sem número`.
pub(super) const NO_NUMBER_WORDS: &[&str] = &[
    "s.n",
    "s/n",
    "s/nº",
    "s/n°",
    "s/no",
    "s/nr",
    "s/num",
    "s/nro",
    "sem numero",
    "sem número",
    "sin numero",
    "sin número",
    "sn",
    "snc",
];

/// Whether `word` says there is no house number: `S/N`, `s/n.`, `SNC`.
fn is_no_number(word: &str) -> bool {
    let w = word.trim_end_matches(['.', ',', ';', ':']).to_lowercase();
    NO_NUMBER_WORDS.contains(&w.as_str())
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

/// `s` without the words at its end that say there is no house number:
/// `CALLE 8` for `CALLE 8 S/N`, `Via Roma` for `Via Roma Snc`.
pub(super) fn strip_no_number(s: &str) -> &str {
    let mut s = s.trim_end();
    loop {
        let (head, last) = match s.rsplit_once(char::is_whitespace) {
            Some((head, last)) => (head.trim_end(), last),
            None => return s,
        };
        if is_no_number(last) {
            s = head;
        } else if let Some((head2, prev)) = head.rsplit_once(char::is_whitespace)
            && is_no_number(&format!("{prev} {last}"))
        {
            s = head2.trim_end();
        } else {
            return s;
        }
    }
}

/// What [split_no_number] makes of a line that says it has no house
/// number, as slices of the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NoNumber<'a> {
    /// The street: `Calle Mayor` for `Calle Mayor S/N`.
    pub(crate) street: &'a str,
    /// The part before the street, if the street is a part of its own
    /// before `S/N`, and the part before it may name a street too:
    /// `Estrada Nacional 204` for `Estrada Nacional 204, Lagoa, s/n`,
    /// where `Lagoa` is a village. Looked up if `street` isn't found.
    pub(crate) before: Option<&'a str>,
    /// The number of a post box after `Snc`: `1` for `Via Roma Snc 1`,
    /// as Poste Italiane writes it. OSM has no key for it, so a post
    /// box gets it in `post_box:ref`, a key of our own.
    pub(crate) post_box: Option<&'a str>,
}

/// The street of a line that says it has no house number: `RUA
/// MARECHAL DEODORO DA FONSECA` for `RUA MARECHAL DEODORO DA FONSECA,
/// SN`, `EN 125` for `EN 125, S/N, PARQUE CAMPISMO - ESPICHE`, `Avda.
/// Salobreña` for `Avda. Salobreña S/N-Pol. La Puchilla`, `Plaza Juan
/// Carlos I` for `Plaza Juan Carlos I s/n Sector III`. Poste Italiane
/// numbers its post boxes after `Snc` (`Via Roma Snc 1`), and that
/// number goes into [NoNumber::post_box]. `None` if the line doesn't
/// say it, or names no street before the words that say it.
pub(crate) fn split_no_number(line: &str) -> Option<NoNumber<'_>> {
    let parts: Vec<&str> = line.split([',', ';']).map(str::trim).collect();
    for (p, part) in parts.iter().enumerate() {
        let words: Vec<(usize, &str)> = part
            .split_whitespace()
            .map(|w| (w.as_ptr() as usize - part.as_ptr() as usize, w))
            .collect();
        for (i, &(at, word)) in words.iter().enumerate() {
            // `S/N-Pol.`
            let bare = word.split('-').next().unwrap_or(word);
            let two = words
                .get(i + 1)
                .is_some_and(|(_, next)| is_no_number(&format!("{word} {next}")));
            if !is_no_number(bare) && !two {
                continue;
            }
            // `Via Roma Snc 1`, but not `Via Roma Snc 00038 Valmontone`.
            let rest = &words[i + 1 + usize::from(two)..];
            let post_box = match rest {
                [(_, number)] if number.chars().all(|c| c.is_ascii_digit()) => Some(*number),
                _ => None,
            };
            let repeated = rest.iter().all(|(_, w)| is_no_number(w));
            if i == 0 && !repeated && post_box.is_none() && is_initials(word, rest[0].1) {
                return None;
            }
            let is_join = |w: &str| JOIN_WORDS.contains(&w.to_lowercase().as_str());
            // `Ruta 127 S/N y Coronel Antelo`, `Blvd. Luis Encinas y
            // Calzada García López S/N Col. La Quintas` name a corner;
            // see [super::corner].
            if !repeated
                && post_box.is_none()
                && (is_join(rest[0].1) || part[..at].split_whitespace().any(is_join))
            {
                return None;
            }
            let street = strip_number_sign(
                part[..at].trim_end_matches(|c: char| c.is_whitespace() || c == '.'),
            );
            let (street, before) = if street.is_empty() {
                // `RUA X, SN`, skipping another `SN` (`EST BARRA GRANDE, SN SN`).
                let mut earlier = parts[..p].iter().rev().filter(|s| !s.is_empty());
                let street = *earlier.next()?;
                let before = earlier
                    .next()
                    .map(|s| strip_no_number(s))
                    .filter(|s| is_street(s));
                (street, before)
            } else {
                (street, None)
            };
            let street = strip_no_number(street);
            return is_street(street).then_some(NoNumber {
                street,
                before,
                post_box,
            });
        }
    }
    None
}

/// Whether `word`, at the start of a part, is more likely someone's
/// initials or a survey number than `S/N`, given the `next` word: `SN
/// Chetty Street`, `S.N. Banerjee Rd`, `SN 199 to 202`, `SN NO 80/3A2`,
/// as in India. But not `SN LT 9` or `s.n Centro`, as in Brazil.
fn is_initials(word: &str, next: &str) -> bool {
    let next_lower = next.to_lowercase();
    matches!(word, "SN" | "S.N" | "S.N.")
        && (next.starts_with(|c: char| c.is_ascii_digit())
            || super::split::NUMBER_SIGNS.contains(&next_lower.as_str())
            || (next.starts_with(char::is_uppercase)
                && next.chars().skip(1).any(char::is_lowercase)))
}

/// `s` without a number sign at its end, which some lines put before
/// `S/N`: `CAR.CENTRAL` for `CAR.CENTRAL NRO.`, `Calle Mayor` for
/// `Calle Mayor Nº`.
fn strip_number_sign(s: &str) -> &str {
    match s.rsplit_once(char::is_whitespace) {
        // Not a bare `N`, which may be *norte*: `CALLE 5 N S/N`.
        Some((head, last))
            if last.len() > 1
                && super::split::NUMBER_SIGNS.contains(&last.to_lowercase().as_str()) =>
        {
            head.trim_end_matches(|c: char| c.is_whitespace() || c == ',')
        }
        _ => s,
    }
}

/// Whether `s` may name a street: it has at least two letters, so not
/// the `3` of `QUADRA G/H, LOTE 1, 2, 3, S/N`, and isn't a kilometre
/// word, as in `ROD BR 101, KM SN`.
fn is_street(s: &str) -> bool {
    s.chars().filter(|c| c.is_alphabetic()).count() >= 2
        && !matches!(
            s.trim_end_matches('.').to_lowercase().as_str(),
            "km" | "k.m"
        )
}

#[cfg(test)]
mod tests {
    use super::*;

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

    // From AllThePlaces, run 2026-11-28.
    #[test]
    fn streets() {
        let s = |line| split_no_number(line).map(|n| n.street);
        assert_eq!(
            s("RUA MARECHAL DEODORO DA FONSECA, SN"),
            Some("RUA MARECHAL DEODORO DA FONSECA")
        );
        assert_eq!(s("AV PRINCIPAL SN"), Some("AV PRINCIPAL"));
        assert_eq!(s("Calle Mayor S/N"), Some("Calle Mayor"));
        assert_eq!(s("RUA JOAO JULIO RAMOS. S/N"), Some("RUA JOAO JULIO RAMOS"));
        assert_eq!(
            s("EN 125, S/N, PARQUE CAMPISMO - ESPICHE, ESPICHE"),
            Some("EN 125")
        );
        assert_eq!(
            s("AV MILTON DOS SANTOS S/N, CAMPUS DA UFBA"),
            Some("AV MILTON DOS SANTOS")
        );
        assert_eq!(
            s("Avda. Salobreña S/N-Pol. La Puchilla. Motril - Granada 18600"),
            Some("Avda. Salobreña")
        );
        assert_eq!(s("EST BARRA GRANDE, SN SN"), Some("EST BARRA GRANDE"));
        assert_eq!(s("Via Roma Snc 1"), Some("Via Roma"));
        assert_eq!(
            s("Via Ventiquattro Maggio Snc 11"),
            Some("Via Ventiquattro Maggio")
        );
        assert_eq!(s("ROD BR 116 SN"), Some("ROD BR 116"));
        assert_eq!(
            s("Calle de la Paz s/n, 28001 Madrid"),
            Some("Calle de la Paz")
        );
        assert_eq!(s("QUADRA G/H, LOTE 1, 2, 3, S/N"), None);
        assert_eq!(s("Hauptstrasse 5"), None);
        assert_eq!(s("SNCF Gare"), None);
        assert_eq!(s("PRA DA BOA VISTA ROD BR 101, KM SN"), None);
    }

    // From AllThePlaces, run 2026-11-28.
    #[test]
    fn more_after() {
        let s = |line| split_no_number(line).map(|n| n.street);
        assert_eq!(
            s("Plaza Juan Carlos I s/n Sector III"),
            Some("Plaza Juan Carlos I")
        );
        assert_eq!(
            s("AV DE LA ILUSTRACION S/N (BARRIO DE PUNTALES)"),
            Some("AV DE LA ILUSTRACION")
        );
        assert_eq!(
            s("Via della Pace snc 00038 Valmontone RM"),
            Some("Via della Pace")
        );
        assert_eq!(s("AVDA. SEVILLA, S/N SEVILLA"), Some("AVDA. SEVILLA"));
        assert_eq!(
            s("PLAZA DE LA IGLESIA, S/N BAJO"),
            Some("PLAZA DE LA IGLESIA")
        );
        assert_eq!(
            s("CAR.CENTRAL NRO. S/N C.P. SAN MIGUEL DE OPAYACO"),
            Some("CAR.CENTRAL")
        );
        assert_eq!(s("CALLE 5 N S/N"), Some("CALLE 5 N"));
        assert_eq!(
            s("Calle Los Ligustros S/N entre calles Los Tilos y Los Fresnos"),
            Some("Calle Los Ligustros")
        );
        assert_eq!(s("Ruta 127 S/N y Coronel Antelo"), None);
        assert_eq!(
            s("ROD AMARAL PEIXOTO, SN QD 8 LT 3A5"),
            Some("ROD AMARAL PEIXOTO")
        );
        assert_eq!(
            s("Avenida Otto Renaux, s.n Centro"),
            Some("Avenida Otto Renaux")
        );
        assert_eq!(s("Unit No 124, SN Chetty Street, Royapuram"), None);
        assert_eq!(s("Town Square Building, S.N. Banerjee Rd"), None);
        assert_eq!(s("Marvel Vista, SN 599A 598 593A, Lulla Nagar"), None);
        assert_eq!(
            s("Blvd. Luis Encinas y Calzada García López S/N Col. La Quintas"),
            None
        );
    }

    #[test]
    fn before() {
        let b = |line| split_no_number(line).and_then(|n| n.before);
        assert_eq!(
            b("Estrada Nacional 204, Lagoa, s/n"),
            Some("Estrada Nacional 204")
        );
        assert_eq!(
            b("Rua Aleixo da Mota, Edificio Clube Fluvial Portuense, S/N"),
            Some("Rua Aleixo da Mota")
        );
        assert_eq!(b("Calle Mayor S/N, Local 3"), None);
        assert_eq!(b("RUA X, SN"), None);
        assert_eq!(b("QUADRA G/H, LOTE 1, 2, 3, S/N"), None);
    }

    #[test]
    fn post_box() {
        let p = |line| split_no_number(line).and_then(|n| n.post_box);
        assert_eq!(p("Via Roma Snc 1"), Some("1"));
        assert_eq!(p("Via Del Corallo Snc 27"), Some("27"));
        assert_eq!(p("Via Roma Snc"), None);
        assert_eq!(p("Via della Pace snc 00038 Valmontone RM"), None);
    }

    #[test]
    fn strip() {
        assert_eq!(strip_no_number("CALLE 8 S/N"), "CALLE 8");
        assert_eq!(strip_no_number("Via Roma Snc"), "Via Roma");
        assert_eq!(strip_no_number("Calle Mayor sin número"), "Calle Mayor");
        assert_eq!(strip_no_number("Calle Mayor"), "Calle Mayor");
    }
}
