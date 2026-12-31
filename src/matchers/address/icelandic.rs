//! Addresses in Iceland. Icelandic declines street names, and many
//! addresses give the street in the dative case, as in "at the
//! street": `Kringlunni 4-12` for OSM's `Kringlan`, `Bjarkargötu 4`
//! for `Bjarkargata`, `Hagasmára 1` for `Hagasmári`, `Dalvegi 18` for
//! `Dalvegur`, `Kauptúni 6` for `Kauptún`. OSM Iceland names streets in
//! the nominative, as the national address register (Staðfangaskrá)
//! does. Spiders also write the names in ASCII, as in `Saevarhofda 2`
//! for `Sævarhöfði`, which [match_key] already folds. See "Iceland" in
//! `docs/notes/2026-12-11-address-formats.md`.

use super::SplitAddress;
use super::split_street_address;
use crate::matchers::street::match_key;

/// The street and house number of the first comma-separated part of
/// `line` that is a street and a house number, as slices of `line`:
/// `Hunabraut` and `2` for `Hunabraut 2, Blonduos, 540`; `Ketilsbraut`
/// and `7` for `Huasavik, Ketilsbraut 7, Husavik, 640`; `Laugavegur`
/// and `66-68` for `Laugavegur 66-68, 101 Reykjavik, Iceland, 68`.
/// Icelandic lines put the postcode, of three digits, after the town,
/// and the general rules of [split_street_address] take a town and a
/// number in the next part for a street and its house number, as in
/// `Via Roma, 6`. A part of a postcode and a town, as `101 Reykjavik`,
/// is skipped. Only for lines of three parts or more, since the
/// general rules handle the others.
pub(crate) fn icelandic_street_part(line: &str) -> Option<(&str, &str)> {
    if line.split(',').count() < 3 {
        return None;
    }
    for part in line.split(',').map(str::trim) {
        let bytes = part.as_bytes();
        let postcode_town = bytes.len() > 4
            && bytes[..3].iter().all(u8::is_ascii_digit)
            && bytes[3] == b' '
            && !bytes[4].is_ascii_digit();
        if postcode_town {
            continue;
        }
        if let SplitAddress::Street {
            street,
            housenumber,
        } = split_street_address(part)
        {
            return Some((street, housenumber));
        }
    }
    None
}

/// The dative forms of `word`, the last word of a street name in the
/// nominative, as [match_key] folds it, by the ending of the word:
///
/// - `-gata` gives `-gotu` (*gata*, street: `Bjarkargata`,
///   `Bjarkargötu`), and another `-a` gives `-u` (`Brekka`, `Brekku`);
/// - `-an` and `-in`, a feminine noun with its article, give `-unni`
///   and `-inni` (`Kringlan`, `Kringlunni`; `Grófin`, `Grófinni`);
/// - `-i` gives `-a` (`Hagasmári`, `Hagasmára`; `Sævarhöfði`,
///   `Sævarhöfða`);
/// - `-ur` gives the stem, with or without `-i` (`Dalvegur`, `Dalvegi`;
///   `Þórsstígur`, `Þórsstíg`);
/// - `-ar` and `-ir`, a plural, give `-um` (`Gleráreyrar`,
///   `Gleráreyrum`), and `-vellir` gives `-vollum` (`Sólvellir`,
///   `Sólvöllum`);
/// - another consonant gives `-i` (`Kauptún`, `Kauptúni`; `Fossnes`,
///   `Fossnesi`; `Flatahraun`, `Flatahrauni`).
///
/// Many feminine nouns keep their form (`Breiðamörk`, `Hlíð`,
/// `Hringbraut`), and so does `stræti`; those need no other form.
fn dative_forms(word: &str) -> Vec<String> {
    let cut = |end: &str| {
        word.strip_suffix(end)
            .filter(|stem| stem.chars().count() >= 2)
    };
    let mut forms = Vec::new();
    if let Some(stem) = word.strip_suffix("gata") {
        forms.push(format!("{stem}gotu"));
    } else if let Some(stem) = cut("vellir") {
        forms.push(format!("{stem}vollum"));
    } else if let Some(stem) = cut("an") {
        forms.push(format!("{stem}unni"));
    } else if let Some(stem) = cut("in") {
        forms.push(format!("{stem}inni"));
    } else if let Some(stem) = cut("ur") {
        forms.push(stem.to_string());
        forms.push(format!("{stem}i"));
    } else if let Some(stem) = cut("ar").or_else(|| cut("ir")) {
        forms.push(format!("{stem}um"));
    } else if let Some(stem) = cut("a") {
        forms.push(format!("{stem}u"));
    } else if let Some(stem) = cut("i") {
        forms.push(format!("{stem}a"));
    } else if word.chars().count() >= 2
        && word
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphabetic() && !"aeiouy".contains(c))
    {
        forms.push(format!("{word}i"));
    }
    forms
}

/// Whether `written`, a street as an Icelandic address writes it, is
/// `osm`, a street name in OSM, in the dative case: its last word is a
/// dative form of OSM's last word ([dative_forms]), and the words
/// before are the same, as [match_key] folds them. `Kringlunni` and
/// `KRINGLUNNI` are `Kringlan`, `Saevarhofda` is `Sævarhöfði`; but
/// `Kringlan` is not `Kringlan` here, since that needs no declension.
pub(crate) fn icelandic_dative(written: &str, osm: &str) -> bool {
    let written = match_key(written);
    let osm = match_key(osm);
    let (Some((w_head, w_last)), Some((o_head, o_last))) = (split_last(&written), split_last(&osm))
    else {
        return false;
    };
    w_head == o_head
        && !w_last.chars().any(|c| c.is_ascii_digit())
        && dative_forms(o_last).iter().any(|f| f == w_last)
}

/// The words before the last one, and the last one, of a [match_key].
fn split_last(key: &str) -> Option<(&str, &str)> {
    if key.is_empty() {
        return None;
    }
    Some(key.rsplit_once(' ').unwrap_or(("", key)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dative() {
        for (written, osm) in [
            ("Kringlunni", "Kringlan"),
            ("Skeifunni", "Skeifan"),
            ("Grófinni", "Grófin"),
            ("Bjarkargötu", "Bjarkargata"),
            ("BJARKARGOTU", "Bjarkargata"),
            ("Brekku", "Brekka"),
            ("Hagasmára", "Hagasmári"),
            ("Saevarhofda", "Sævarhöfði"),
            ("Dalvegi", "Dalvegur"),
            ("Þórsstíg", "Þórsstígur"),
            ("Gleráreyrum", "Gleráreyrar"),
            ("Sólvöllum", "Sólvellir"),
            ("Kauptúni", "Kauptún"),
            ("Fossnesi", "Fossnes"),
            ("Flatahrauni", "Flatahraun"),
            ("Miðási", "Miðás"),
            ("Vallholti", "Vallholt"),
        ] {
            assert!(icelandic_dative(written, osm), "{written} for {osm}");
        }
        for (written, osm) in [
            ("Kringlan", "Kringlan"),
            ("Hringbraut", "Hringbraut"),
            ("Bjarkargötu", "Bjarkarbraut"),
            ("Dalvegi", "Dalbraut"),
            ("Skeifunni", "Kringlan"),
            ("Túni", "Tún 2"),
            ("", "Tún"),
        ] {
            assert!(!icelandic_dative(written, osm), "{written} for {osm}");
        }
    }

    #[test]
    fn test_street_part() {
        assert_eq!(
            icelandic_street_part("Hunabraut 2, Blonduos, 540"),
            Some(("Hunabraut", "2"))
        );
        assert_eq!(
            icelandic_street_part("Huasavik, Ketilsbraut 7, Husavik, 640"),
            Some(("Ketilsbraut", "7"))
        );
        assert_eq!(
            icelandic_street_part("Laekjargata 2A, Reykjavik, 101, IS"),
            Some(("Laekjargata", "2A"))
        );
        assert_eq!(
            icelandic_street_part("Laugavegur 66-68, 101 Reykjavik, Iceland, 68"),
            Some(("Laugavegur", "66-68"))
        );
        assert_eq!(icelandic_street_part("4-12, 103 Reykjavík, Iceland"), None);
        assert_eq!(icelandic_street_part("Hunabraut 2, Blonduos"), None);
        assert_eq!(
            icelandic_street_part("Bjarnabúð Convenience Store, Reykholt, 806"),
            None
        );
    }

    #[test]
    fn test_dative_forms() {
        assert_eq!(dative_forms("gata"), ["gotu"]);
        assert_eq!(dative_forms("laugavegur"), ["laugaveg", "laugavegi"]);
        assert_eq!(dative_forms("hlid"), ["hlidi"]);
        assert_eq!(dative_forms("straeti"), ["straeta"]);
    }
}
