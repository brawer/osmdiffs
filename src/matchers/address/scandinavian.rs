//! Street names in Sweden and Norway. Both write the street type at
//! the end of the name, mostly joined to it (`Storgatan`, `Kirkeveien`),
//! and spell the same street in several ways. Norwegian has two written
//! standards and an older spelling, so one street is `Industriveien`,
//! `Industrivegen` or `Industrivei`, and `Torvgata`, `Torvgaten` or
//! `Torvgate`; signs and spiders shorten the type (`Aslak Boltsgt.`,
//! `Skøyenv`, `Göteborgsv.`, `Kvartettg`), join what OSM writes apart
//! (`Lagergrensgatan` for `Lagergrens gata`), drop or add the
//! genitive `s` (`Hässleholmvägen` for `Hässleholmsvägen`), and write
//! `ø` and `å` as `oe` and `aa` (`Kjoepmannsgata`, `Maaltrostveien`).
//! Some join the house number to the street: `Hjulhamnsg.6`. See "Sweden and Norway" in `docs/notes/2026-12-11-address-formats.md`.

use crate::matchers::street::match_key;

/// The street types at the end of Swedish and Norwegian street names,
/// [match_key]ed and without spaces, each with the kind of street it
/// is, and whether it is a shortening that only addresses write.
/// Longest first, so that `gatan` wins over `gata`.
const TYPES: &[(&str, char, bool)] = &[
    ("plassen", 'P', false),
    ("platsen", 'P', false),
    ("alleen", 'A', false),
    ("torget", 'T', false),
    ("gatan", 'G', false),
    ("gaten", 'G', false),
    ("vagen", 'V', false),
    ("veien", 'V', false),
    ("vegen", 'V', false),
    ("plass", 'P', false),
    ("plats", 'P', false),
    ("allen", 'A', false),
    ("gata", 'G', false),
    ("gate", 'G', false),
    ("alle", 'A', false),
    ("torg", 'T', false),
    ("vag", 'V', false),
    ("vei", 'V', false),
    ("veg", 'V', false),
    ("gt", 'G', true),
    ("vn", 'V', true),
    ("pl", 'P', true),
    ("g", 'G', true),
    ("v", 'V', true),
];

/// The name before a street type keeps at least this many letters, so
/// that `Bygatan` is no `Bygata` of another town's `By`; a single
/// letter's shortening (`Skøyenv`) needs one more.
const MIN_STEM_CHARS: usize = 3;

/// A key under which Swedish and Norwegian spellings of one street are
/// the same, or `None` if `name` doesn't end in a street type: the
/// name before the type, without spaces or punctuation, with `aa` for
/// `å` and `oe` for `ø` written as one letter and without a genitive
/// `s` at its end, and the kind of street. `Industriveien`,
/// `Industrivegen` and `Industrivei` all give `industri#V`; `Aslak
/// Bolts gate` and `Aslak Boltsgt.` give `aslakbolt#G`; `Kjoepmannsgata`
/// and `Kjøpmannsgata` give `kjopmann#G`. Only if `shortened` may the
/// type be shortened, as in `Aslak Boltsgt.`; OSM's names spell it out.
/// A shortening to `g` needs a dot.
pub(crate) fn scandinavian_street_key(name: &str, shortened: bool) -> Option<String> {
    let joined: String = match_key(name)
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    let joined = joined.replace("aa", "a").replace("oe", "o");
    let dot = name.trim_end().ends_with('.');
    let (stem, kind) = TYPES.iter().find_map(|&(ending, kind, short)| {
        let stem = joined.strip_suffix(ending)?;
        let min = MIN_STEM_CHARS + usize::from(ending.len() == 1);
        // Many places end in `g` (`Solberg`, `Kungsäng`), so a bare `g`
        // is a shortening only with a dot: `V Järnvägsg.`.
        let bare_g = ending == "g" && !dot;
        (stem.chars().count() >= min
            && (shortened || !short)
            && !bare_g
            && stem.chars().any(char::is_alphabetic))
        .then_some((stem, kind))
    })?;
    // `Hässleholmvägen` for `Hässleholmsvägen`, `Kong Oscar gate` for
    // `Kong Oscars gate`.
    let stem = match stem.strip_suffix('s') {
        Some(base) if base.chars().count() >= MIN_STEM_CHARS => base,
        _ => stem,
    };
    Some(format!("{stem}#{kind}"))
}

/// Whether `written`, a street as an address in Sweden or Norway writes
/// it, may be `osm`, the name of a street in OSM, by
/// [scandinavian_street_key].
pub(crate) fn same_scandinavian_street(written: &str, osm: &str) -> bool {
    match (
        scandinavian_street_key(written, true),
        scandinavian_street_key(osm, false),
    ) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// The street and house number of a line whose house number is joined
/// to the street, as slices of `line`: `Hjulhamnsg.` and `6` for
/// `Hjulhamnsg.6`, `Storetveitvn.` and `58` for `Storetveitvn.58`,
/// `Nybrogatan` and `74` for `Nybrogatan74`. Only the first part of
/// `line`, up to a comma, counts; it must end with the number, which
/// may have one letter after it (`Handskerydsv.1A`), right after a
/// letter or a dot, and the street before must end in a word of at
/// least three letters, so that roads such as `Rv72` or `E4` don't
/// pass.
pub(crate) fn glued_house_number(line: &str) -> Option<(&str, &str)> {
    let head = line.split(',').next()?.trim();
    let body = head.strip_suffix(|c: char| c.is_ascii_alphabetic());
    let body = match body {
        Some(b) if b.ends_with(|c: char| c.is_ascii_digit()) => b,
        _ => head,
    };
    let digits = body.len() - body.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 || digits > 4 {
        return None;
    }
    let at = body.len() - digits;
    let street = &head[..at];
    let word = street.rsplit(char::is_whitespace).next()?;
    let letters = word.trim_end_matches('.').chars();
    let last_ok = street.ends_with(|c: char| c == '.' || c.is_alphabetic());
    (last_ok && letters.clone().count() >= 3 && letters.into_iter().all(char::is_alphabetic))
        .then_some((street, &head[at..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_glued_house_number() {
        assert_eq!(
            glued_house_number("Hjulhamnsg.6"),
            Some(("Hjulhamnsg.", "6"))
        );
        assert_eq!(
            glued_house_number("Storetveitvn.58"),
            Some(("Storetveitvn.", "58"))
        );
        assert_eq!(
            glued_house_number("Handskerydsv.1A"),
            Some(("Handskerydsv.", "1A"))
        );
        assert_eq!(
            glued_house_number("Spikgatan2, Boländerna Ind. Omr."),
            Some(("Spikgatan", "2"))
        );
        assert_eq!(
            glued_house_number("V Järnvägsg.2"),
            Some(("V Järnvägsg.", "2"))
        );
        assert_eq!(glued_house_number("Rv72"), None);
        assert_eq!(glued_house_number("E4"), None);
        assert_eq!(glued_house_number("Storgatan 5"), None);
        assert_eq!(glued_house_number("Storgatan"), None);
        assert_eq!(glued_house_number("O-ring12"), None);
    }

    #[test]
    fn test_scandinavian_street_key() {
        let key = |s| scandinavian_street_key(s, true);
        assert_eq!(key("Industriveien").as_deref(), Some("industri#V"));
        assert_eq!(key("Industrivegen"), key("Industriveien"));
        assert_eq!(key("Industrivei"), key("Industriveien"));
        assert_eq!(key("Industriv."), key("Industriveien"));
        assert_eq!(key("Torvgaten"), key("Torvgata"));
        assert_eq!(key("Aslak Boltsgt.").as_deref(), Some("aslakbolt#G"));
        assert_eq!(key("Aslak Bolts gate"), key("Aslak Boltsgt."));
        assert_eq!(key("Kjoepmannsgata"), key("Kjøpmannsgata"));
        assert_eq!(key("Maaltrostveien"), key("Måltrostveien"));
        assert_eq!(key("Göteborgsv."), key("Göteborgsvägen"));
        assert_eq!(key("Kung Oscars väg"), key("Kung Oscarsvägen"));
        assert_eq!(key("Lagergrensgatan"), key("Lagergrens gata"));
        assert_eq!(key("Hässleholmvägen"), key("Hässleholmsvägen"));
        assert_eq!(key("C.O. Lunds gate"), key("CO Lunds gate"));
        assert_eq!(key("Nygt."), key("Nygata"));
        // A street type of a kind of its own.
        assert_ne!(key("Stortorget"), key("Storgatan"));
        assert_ne!(key("Kirkeveien"), key("Kirkegata"));
        // No street type, or too little before it.
        assert_eq!(key("Ottenby"), None);
        assert_eq!(key("Bygatan"), None);
        assert_eq!(key("Berg"), None);
        assert_eq!(key("12 gate"), None);
    }

    #[test]
    fn test_same_scandinavian_street() {
        assert!(same_scandinavian_street("Smedgaten", "Smedgata"));
        assert!(same_scandinavian_street("Skøyenv", "Skøyenveien"));
        assert!(same_scandinavian_street("Kvartettg.", "Kvartettgatan"));
        assert!(!same_scandinavian_street("Solberg", "Solbergata"));
        assert!(same_scandinavian_street(
            "Kong Oscar Gate",
            "Kong Oscars gate"
        ));
        assert!(same_scandinavian_street(
            "MATTJOHANSSONS VAG",
            "Mått Johanssons väg"
        ));
        // OSM spells the type out.
        assert!(!same_scandinavian_street("Skøyenveien", "Skøyenv"));
        assert!(!same_scandinavian_street("Solbergata", "Solberg"));
        assert!(!same_scandinavian_street("Storgata", "Storveien"));
    }
}
