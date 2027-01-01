//! Addresses in Latvia. OSM Latvia names streets as the state address
//! register (VZD's Valsts adrešu reģistrs) does, with their type at the
//! end and first names spelled out: `Krišjāņa Barona iela`, `Brīvības
//! gatve`, `Andreja Saharova iela`. Spiders write them otherwise: without
//! the type (`Maskavas 240`, `Rigas 107`), with an English type
//! (`Stacijas Street 13B`, `DURBES STR 10`, `Brivibas av. 372`), with an
//! initial or a short form for the first name (`Kr. Barona iela 4`,
//! `A. Saharova iela 20a`), or without it (`Saharova iela 23a`). See
//! "Latvia" in `docs/notes/2026-12-11-address-formats.md`.

use crate::matchers::street::match_key;

/// The types of Latvian streets, as OSM writes them at the end of the
/// name, as [match_key] folds them: *iela* (street), *gatve* (avenue),
/// *šoseja* (highway), *ceļš* (road), and so on.
const TYPES: &[&str] = &[
    "iela",
    "gatve",
    "prospekts",
    "bulvaris",
    "soseja",
    "aleja",
    "dambis",
    "cels",
    "laukums",
    "krastmala",
    "linija",
    "skersiela",
    "taka",
];

/// Street types in English, and abbreviations, as spiders write them,
/// and the Latvian types that they may stand for.
const OTHER_TYPES: &[(&str, &[&str])] = &[
    ("street", &["iela"]),
    ("str", &["iela"]),
    ("st", &["iela"]),
    ("ie", &["iela"]),
    ("avenue", &["gatve", "prospekts", "bulvaris", "aleja"]),
    ("ave", &["gatve", "prospekts", "bulvaris", "aleja"]),
    ("av", &["gatve", "prospekts", "bulvaris", "aleja"]),
    ("pr", &["prospekts"]),
    ("prosp", &["prospekts"]),
    ("boulevard", &["bulvaris"]),
    ("blvd", &["bulvaris"]),
    ("bulv", &["bulvaris"]),
    ("highway", &["soseja"]),
    ("road", &["cels", "soseja"]),
    ("square", &["laukums"]),
];

/// A word of a street name, as [match_key] folds it, and whether a dot
/// followed it, as after a short form: `kr` and `true` for `Kr.`.
struct Word {
    word: String,
    dot: bool,
}

fn words(name: &str) -> Vec<Word> {
    let mut out = Vec::new();
    // `Kr.Barona` is `Kr.` and `Barona`.
    for token in name.split_inclusive(['.', ' ']) {
        let dot = token.trim_end().ends_with('.');
        for word in match_key(token).split(' ').filter(|w| !w.is_empty()) {
            out.push(Word {
                word: word.to_string(),
                dot: false,
            });
        }
        if let Some(last) = out.last_mut()
            && dot
        {
            last.dot = true;
        }
    }
    out
}

/// Whether `word` may be a short form of a first name: a word with a
/// dot after it (`Kr.`, `Fr.`), or one or two letters (`A`, `Kr`).
fn is_short(word: &Word) -> bool {
    word.word.chars().all(char::is_alphabetic)
        && (word.dot || word.word.chars().count() <= 2)
        && word.word.chars().count() <= 4
}

/// Whether `written`, a street as a Latvian address writes it, may be
/// the OSM street `osm`, allowing what [the module](self) describes:
///
/// - `written` may leave out the type, or give it in English (`street`,
///   `str`, `st`, `avenue`, `av`, `highway`, ...), or as a short form;
///   `osm` must end with a Latvian type that fits;
/// - a first name may be a short form of the one in `osm` (`Kr.` for
///   `Krišjāņa`, `A.` for `Andreja`), or be left out on either side
///   (`Saharova iela` for `Andreja Saharova iela`, `Kr. Valdemāra iela`
///   for `Valdemāra iela`), up to two words in `osm` and only short
///   forms in `written`;
/// - the last word of the name, before the type, must be the same.
///
/// Only with `drop_first_names` may `osm` have first names that
/// `written` leaves out, so that a caller can first try without, and
/// find `Lāčplēša iela` for `Lāčplēša`, not `Mazā Lāčplēša iela` too.
///
/// Letter case and accents don't count, as [match_key] folds them:
/// `Brivibas` is `Brīvības`. As a fallback, for a street that wasn't
/// found as written, and only if just one street nearby fits.
pub(crate) fn same_latvian_street(written: &str, osm: &str, drop_first_names: bool) -> bool {
    let mut written = words(written);
    let mut osm = words(osm);
    let Some(osm_type) = osm.pop() else {
        return false;
    };
    if !TYPES.contains(&osm_type.word.as_str()) {
        return false;
    }
    let Some(last) = written.last() else {
        return false;
    };
    let allowed: Option<&[&str]> = if TYPES.contains(&last.word.as_str()) {
        Some(std::slice::from_ref(
            TYPES.iter().find(|t| **t == last.word).unwrap(),
        ))
    } else {
        OTHER_TYPES
            .iter()
            .find(|(w, _)| *w == last.word)
            .map(|(_, types)| *types)
    };
    if allowed.is_some() {
        written.pop();
    }
    if allowed.is_some_and(|types| !types.contains(&osm_type.word.as_str())) {
        return false;
    }
    // The name, from its end.
    let (Some(w_last), Some(o_last)) = (written.last(), osm.last()) else {
        return false;
    };
    if w_last.word != o_last.word || is_short(w_last) || w_last.word.chars().count() < 3 {
        return false;
    }
    let mut w = written.len() - 1;
    let mut o = osm.len() - 1;
    while w > 0 && o > 0 {
        let (x, y) = (&written[w - 1], &osm[o - 1]);
        let fits = x.word == y.word
            || (is_short(x)
                && y.word.chars().count() > x.word.chars().count()
                && y.word.starts_with(x.word.as_str()));
        if !fits {
            return false;
        }
        w -= 1;
        o -= 1;
    }
    // What is left of either side: short forms in `written`, at most
    // two first names in `osm`.
    written[..w].iter().all(is_short) && (o == 0 || drop_first_names && o <= 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_same_latvian_street() {
        let same = |a: &str, b: &str| same_latvian_street(a, b, true);
        assert!(same("Maskavas", "Maskavas iela"));
        assert!(same("Rigas", "Rīgas iela"));
        assert!(same("Brivibas av.", "Brīvības gatve"));
        assert!(same("Stacijas Street", "Stacijas iela"));
        assert!(same("DURBES STR", "Durbes iela"));
        assert!(same("Lielirbes st.", "Lielirbes iela"));
        assert!(same("Kr. Barona iela", "Krišjāņa Barona iela"));
        assert!(same("Kr.Barona", "Krišjāņa Barona iela"));
        assert!(same("Barona", "Krišjāņa Barona iela"));
        assert!(same("A. Saharova iela", "Andreja Saharova iela"));
        assert!(same("Saharova iela", "Andreja Saharova iela"));
        assert!(same("Kr. Valdemāra iela", "Valdemāra iela"));
        assert!(same("K. Ulmana Ave", "Kārļa Ulmaņa gatve"));
        assert!(same("Siguldas Soseja", "Siguldas šoseja"));
        // The type must fit.
        assert!(!same("Brivibas iela", "Brīvības gatve"));
        assert!(!same("Stacijas Street", "Stacijas laukums"));
        // The last word of the name must be the same, and in full.
        assert!(!same("Barona", "Barona"));
        assert!(!same("Rigas", "Vecrīgas iela"));
        assert!(!same("Kr.", "Krišjāņa iela"));
        assert!(!same("Jauna Barona", "Krišjāņa Barona iela"));
        // No more than two first names left out.
        assert!(!same("Iela", "Iela"));
        assert!(!same("Barona", "Viens Divi Trīs Barona iela"));
        assert!(!same_latvian_street(
            "Barona",
            "Krišjāņa Barona iela",
            false
        ));
        assert!(same_latvian_street(
            "Kr. Barona",
            "Krišjāņa Barona iela",
            false
        ));
    }
}
