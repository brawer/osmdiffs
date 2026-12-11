//! Addresses that say they have no house number: `RUA MARECHAL
//! DEODORO DA FONSECA, SN` (Brazil), `Calle Mayor S/N` (Spain), `Via
//! Roma Snc` (Italy, *senza numero civico*), `EN 125, S/N, PARQUE
//! CAMPISMO` (Portugal). OSM tags them `nohousenumber=yes`. See
//! `docs/notes/2026-12-11-address-formats.md`.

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

/// The street of a line that says it has no house number: `RUA
/// MARECHAL DEODORO DA FONSECA` for `RUA MARECHAL DEODORO DA FONSECA,
/// SN`, `EN 125` for `EN 125, S/N, PARQUE CAMPISMO - ESPICHE`, `Avda.
/// Salobreña` for `Avda. Salobreña S/N-Pol. La Puchilla`. Poste
/// Italiane numbers its post boxes after `Snc` (`Via Roma Snc 1`), and
/// that number is dropped. `None` if the line doesn't say it, or names
/// no street before the words that say it.
pub(super) fn split_no_number(line: &str) -> Option<&str> {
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
            // Only a post box number may follow, in the same part.
            let rest = &words[i + 1 + usize::from(two)..];
            let box_number = rest.len() == 1 && rest[0].1.chars().all(|c| c.is_ascii_digit());
            let repeated = rest.iter().all(|(_, w)| is_no_number(w));
            if !repeated && !box_number && bare.len() == word.len() {
                return None;
            }
            let street = part[..at].trim_end_matches(|c: char| c.is_whitespace() || c == '.');
            let street = if street.is_empty() {
                // `RUA X, SN`, skipping another `SN` (`EST BARRA GRANDE, SN SN`).
                parts[..p].iter().rev().find(|s| !s.is_empty())?
            } else {
                street
            };
            let street = strip_no_number(street);
            return is_street(street).then_some(street);
        }
    }
    None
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
        let s = split_no_number;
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
        assert_eq!(s("Plaza Juan Carlos I s/n Sector III"), None);
        assert_eq!(s("QUADRA G/H, LOTE 1, 2, 3, S/N"), None);
        assert_eq!(s("Hauptstrasse 5"), None);
        assert_eq!(s("SNCF Gare"), None);
        assert_eq!(s("PRA DA BOA VISTA ROD BR 101, KM SN"), None);
    }

    #[test]
    fn strip() {
        assert_eq!(strip_no_number("CALLE 8 S/N"), "CALLE 8");
        assert_eq!(strip_no_number("Via Roma Snc"), "Via Roma");
        assert_eq!(strip_no_number("Calle Mayor sin número"), "Calle Mayor");
        assert_eq!(strip_no_number("Calle Mayor"), "Calle Mayor");
    }
}
