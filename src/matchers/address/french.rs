//! French one-line addresses that the general rules split, but whose
//! street the lookup in `conflate` doesn't find as written: the
//! postcode and town after a dash (`1 Rue Jean Mermoz - 92500
//! Rueil-Malmaison`), `bis` or `ter` as a letter before the street (`52
//! B AVENUE DU MARECHAL FOCH`), the article or preposition left out
//! (`Boulevard Magenta` for `Boulevard de Magenta`), text before the
//! house number (`C Cial My Place Auchan 200 avenue de la Division
//! Leclerc`), lieux-dits (`50 Lieu-dit Trélidan`), two house numbers
//! (`19 et 21 rue du Mont Valérien`), and streets without a house
//! number (`PLACE DE LA MAIRIE`) or without their type (`de la
//! resistance`). See "France" in
//! `docs/notes/2026-12-11-address-formats.md`.

/// French street types, which start a street's name: `rue`, `avenue`,
/// `bd`. Lowercase, without accents or a trailing dot. Only words that
/// can't be anything else at the start of an address, so not `port`,
/// `centre` or `zone`.
const STREET_TYPES: &[&str] = &[
    "all",
    "allee",
    "allees",
    "av",
    "ave",
    "avenue",
    "bd",
    "bld",
    "blvd",
    "boulevard",
    "chaussee",
    "che",
    "chem",
    "chemin",
    "cite",
    "clos",
    "cours",
    "crs",
    "esplanade",
    "faubourg",
    "fbg",
    "hameau",
    "imp",
    "impasse",
    "lotissement",
    "mail",
    "montee",
    "parvis",
    "passage",
    "pl",
    "place",
    "promenade",
    "quai",
    "r",
    "rond-point",
    "route",
    "rte",
    "rue",
    "ruelle",
    "sente",
    "sentier",
    "sq",
    "square",
    "traverse",
    "venelle",
    "villa",
    "voie",
];

/// Articles and prepositions that French street names have after their
/// type, and that addresses often leave out or add: `Boulevard
/// Magenta` for `Boulevard de Magenta`, `Rue de la Boétie` for `Rue La
/// Boétie`. Lowercase; `d` and `l` stand for `d'` and `l'` without
/// their apostrophe, as in `RUE D ISLY`.
const PARTICLES: &[&str] = &["d", "de", "des", "du", "l", "la", "le", "les"];

/// Words before a road's number, as in `RN 10` or `D 7`: the number
/// after them is no house number. Lowercase, without a trailing dot.
const ROAD_WORDS: &[&str] = &[
    "a",
    "cd",
    "d",
    "km",
    "n",
    "nationale",
    "rd",
    "rn",
    "rte",
    "route",
];

/// Words before the number of a post box, shop or building, which is
/// no house number: `Boîte 1055`, `BP 21`, `Local 3`. Lowercase,
/// without accents.
const BOX_WORDS: &[&str] = &[
    "bat", "batiment", "boite", "bp", "case", "cellule", "cs", "local", "lot", "niveau",
];

/// Words between house numbers, as in `19 et 21` or `7 à 9`.
/// Lowercase, without accents.
const LIST_WORDS: &[&str] = &["a", "au", "et"];

/// `word` in lowercase, without accents and a trailing dot.
fn plain(word: &str) -> String {
    use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
    word.trim_end_matches('.')
        .nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether `word` is a French street type of [STREET_TYPES].
pub(super) fn is_street_type(word: &str) -> bool {
    STREET_TYPES.contains(&plain(word).as_str())
}

/// `name` without the articles and prepositions of [PARTICLES], and
/// with `d'` and `l'` cut off the words they are elided to: `Rue Boétie`
/// for `Rue de la Boétie`, `Rue La Boétie` or `RUE LA BOETIE`, `Avenue
/// Europe` for `Avenue de l'Europe`. Words are kept as they are
/// otherwise, for the usual comparison of street names to follow.
/// `None` if `name` has none of these, or if nothing but its first word
/// would be left.
pub(crate) fn without_particles(name: &str) -> Option<String> {
    let mut words = Vec::new();
    let mut changed = false;
    for word in name.split_whitespace() {
        let elided = ["d'", "l'", "d’", "l’", "dʼ", "lʼ"].iter().find_map(|p| {
            word.get(..p.len())
                .filter(|head| head.eq_ignore_ascii_case(p))
                .map(|_| &word[p.len()..])
        });
        let word = match elided {
            Some(rest) => {
                changed = true;
                rest
            }
            None => word,
        };
        if word.is_empty() || PARTICLES.contains(&plain(word).as_str()) {
            changed = true;
            continue;
        }
        words.push(word);
    }
    (changed && words.len() >= 2).then(|| words.join(" "))
}

/// Words that start a building, floor or staircase after a French
/// street: `Bât B`, `RDC`, `Escalier C`. Lowercase, without accents or
/// a trailing dot.
const BUILDING_WORDS: &[&str] = &[
    "bat", "batiment", "escalier", "esc", "etage", "immeuble", "niveau", "rdc",
];

/// `street` up to what follows it in many French lines without a
/// comma: a dash between spaces (`Rue Jean Mermoz - 92500
/// Rueil-Malmaison`, `rue du Perray - ZAC de Coquerive`), a postcode
/// (`Rue Vivienne 75002 Paris`), a post box (`rue du Canal BP
/// 57374`, `CS 41037`), or a building or floor (`Avenue du Prado 1er
/// étage`, `avenue Jules Isaac Bât B`). `None` if there is none of these, or if no
/// word would be left before it.
pub(crate) fn street_before_tail(street: &str) -> Option<&str> {
    let mut cut = None;
    for dash in [" - ", " – ", " — "] {
        if let Some(at) = street.find(dash) {
            cut = Some(cut.map_or(at, |c: usize| c.min(at)));
        }
    }
    let words: Vec<(usize, &str)> = street
        .split_whitespace()
        .scan(0, |pos, word| {
            let at = street[*pos..].find(word).map(|i| *pos + i)?;
            *pos = at + word.len();
            Some((at, word))
        })
        .collect();
    for (i, &(at, word)) in words.iter().enumerate().skip(1) {
        let w = plain(word.trim_matches(|c: char| matches!(c, ',' | '-' | '(' | ')')));
        let postcode = w.len() == 5 && w.bytes().all(|b| b.is_ascii_digit());
        let post_box = matches!(w.as_str(), "bp" | "b.p" | "cs" | "cedex");
        // `Avenue du Prado 1er étage`, `rue Rastègue 2 étage`, `Bât B`.
        let next = words.get(i + 1).map(|(_, w)| plain(w));
        let floor = next.as_deref() == Some("etage")
            && w.trim_end_matches(|c: char| c.is_alphabetic())
                .bytes()
                .all(|b| b.is_ascii_digit());
        let building = BUILDING_WORDS.contains(&w.as_str());
        if postcode || post_box || floor || building {
            cut = Some(cut.map_or(at, |c| c.min(at)));
            break;
        }
    }
    let head =
        street[..cut?].trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '-'));
    (head.chars().any(char::is_alphabetic) && head.split_whitespace().count() >= 2).then_some(head)
}

/// `street` without the town `city` at its end, and the postcode
/// after it: `Rue de Sevres` for `Rue de Sevres Boulogne-Billancourt`,
/// `avenue Volta` for `avenue Volta Montigny le Bretonneux 78180`, with
/// the town as AllThePlaces gives it in `addr:city`, compared without
/// case, accents and punctuation. `None` if `street` doesn't end so, or
/// if fewer than two words would be left.
pub(crate) fn without_city<'s>(street: &'s str, city: &str) -> Option<&'s str> {
    use crate::matchers::street::match_key;
    let city = match_key(city);
    if city.is_empty() {
        return None;
    }
    let mut street = street.trim_end();
    if let Some((head, last)) = street.rsplit_once(char::is_whitespace)
        && last.len() == 5
        && last.bytes().all(|b| b.is_ascii_digit())
    {
        street = head.trim_end();
    }
    // Cut before each word in turn, from the end.
    let starts: Vec<usize> = street
        .char_indices()
        .filter(|(i, c)| {
            *i > 0
                && c.is_whitespace()
                && !street[i + c.len_utf8()..].starts_with(char::is_whitespace)
        })
        .map(|(i, _)| i)
        .collect();
    for &at in starts.iter().rev() {
        let (head, tail) = (street[..at].trim_end(), &street[at..]);
        if match_key(tail) == city {
            let head = head.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '-'));
            let names = head
                .split_whitespace()
                .filter(|w| !PARTICLES.contains(&plain(w).as_str()))
                .count();
            let ends_in_particle = head.split_whitespace().last().is_some_and(|w| {
                PARTICLES.contains(&plain(w).as_str()) || w.ends_with(['\'', '’'])
            });
            let words = head.split_whitespace().count();
            return (words >= 2 && names >= 1 && !ends_in_particle).then_some(head);
        }
    }
    None
}

/// A letter before a French street type, which belongs to the house
/// number before it: `B` and `AVENUE DU MARECHAL FOCH` for `52 B
/// AVENUE DU MARECHAL FOCH`, `T` and `RUE LEGENDRE` for `22 T RUE
/// LEGENDRE`. `None` if `street` doesn't start so.
pub(crate) fn letter_before_street(street: &str) -> Option<(char, &str)> {
    let (first, rest) = street.split_once(' ')?;
    let mut chars = first.chars();
    let letter = chars.next().filter(char::is_ascii_alphabetic)?;
    if chars.next().is_some() {
        return None;
    }
    let rest = rest.trim_start();
    let next = rest.split_whitespace().next()?;
    (is_street_type(next) && rest.split_whitespace().count() >= 2).then_some((letter, rest))
}

/// `housenumber` with the `letter` that [letter_before_street] found,
/// as OSM France writes it: `B` and `T` are `bis` and `ter`, as banks
/// and La Poste abbreviate them (`52 bis` for `52 B`), and other
/// letters follow the number after a space (`2 A`).
pub(crate) fn with_letter(housenumber: &str, letter: char) -> String {
    match letter.to_ascii_lowercase() {
        'b' => format!("{housenumber} bis"),
        't' => format!("{housenumber} ter"),
        _ => format!("{housenumber} {letter}"),
    }
}

/// The street and house number of a French line whose house number
/// and street come after other text, without a comma between: `Avenue
/// de la Division Leclerc` and `200` for `C Cial My Place Auchan 200
/// avenue de la Division Leclerc`, `Boulevard Haussmann` and `40` for
/// `Galeries Lafayette Haussmann 40, boulevard Haussmann`. The house
/// number has up to four digits, and maybe `bis`, `ter` or a letter;
/// a street type of [STREET_TYPES] follows it, and the street ends at
/// the next comma or [street_before_tail]. The first such number in
/// the line wins.
pub(crate) fn number_and_street(line: &str) -> Option<(&str, &str)> {
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let starts_word = i == 0 || !b[i - 1].is_ascii_alphanumeric();
        let n = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
        if n == 0 {
            i += 1;
            continue;
        }
        // `RN 10 Route de Chartres`: a road's number, not a house number;
        // `19 et 21 rue du Mont Valérien`, `7-8-9 PLACE DE LA
        // REPUBLIQUE`: the last of several numbers.
        let before = line[..i].trim_end_matches(|c: char| c.is_whitespace() || c == ',');
        let last = before.split_whitespace().last().map(plain);
        let skip = last.as_deref().is_some_and(|w| {
            ROAD_WORDS.contains(&w) || LIST_WORDS.contains(&w) || BOX_WORDS.contains(&w)
        }) || before.ends_with(|c: char| {
            c.is_ascii_digit() || matches!(c, '-' | '/' | '&' | '+' | '–' | '.')
        });
        if !starts_word || n > 4 || skip {
            i += n;
            continue;
        }
        let mut end = i + n;
        let rest = &line[end..];
        for suffix in [" bis", " ter", "bis", "ter"] {
            if rest
                .get(..suffix.len())
                .is_some_and(|s| s.eq_ignore_ascii_case(suffix))
                && !line[end + suffix.len()..].starts_with(char::is_alphanumeric)
            {
                end += suffix.len();
                break;
            }
        }
        let after = line[end..].trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        if after.len() < line.len() - end
            && let Some(word) = after.split_whitespace().next()
            && is_street_type(word)
        {
            let street = after.split(',').next().unwrap_or(after).trim_end();
            let street = street_before_tail(street).unwrap_or(street);
            if street.split_whitespace().count() >= 2 {
                return Some((street, &line[i..end]));
            }
        }
        i = end;
    }
    None
}

/// Words between two house numbers that give both, other than a dash
/// or slash, which the general rules already take as a range: `19 et
/// 21`, `7 à 9`, `4 au 8`, `12 & 14`. Lowercase, without accents.
const BOTH_WORDS: &[&str] = &["a", "au", "et", "&"];

/// Those of [BOTH_WORDS] that mean *and*: `19 et 21` is `19;21`, not
/// a range.
const AND_WORDS: &[&str] = &["et", "&"];

/// Two house numbers before a French street, joined in a way that the
/// general rules don't split: `19 et 21 rue du Mont Valérien`, `7 à 9
/// Rue Amélie Evrard`, `20 22 avenue Roger Salengro`, `33, 35 Rue Jean
/// Jaurès`. Gives the street, the first number as written, the part of
/// the line with both numbers, and the value of `addr:housenumber`:
/// both numbers for `et`, `&` (*and*) or a comma, `19;21` and `33;35`,
/// as the Portuguese `828 e 840` gives `828;840`; a range for `à`,
/// `au` (*to*) or a space, as the general rules give `45-47`: `7-9`,
/// `20-22`. Where OSM's addresses nearby have both numbers in one,
/// they have `20-22` for a space; see "France" in
/// `docs/notes/2026-12-11-address-formats.md`. Only for numbers of up to
/// four digits without `bis` or `ter`, the second one larger than the
/// first, by at most 20; and the street ends at the next comma or
/// [street_before_tail].
pub(crate) fn several_numbers(line: &str) -> Option<(&str, &str, &str, String)> {
    let line = line.trim_start();
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let n = digits(line);
    if n == 0 || n > 4 {
        return None;
    }
    let first = &line[..n];
    let mut rest = line[n..].trim_start_matches(' ');
    let mut joined = false;
    // `19 et 21` and `33, 35` name both numbers, `7 à 9` and `20 22`
    // the ones in between too.
    let mut and = false;
    if let Some(after) = rest.strip_prefix(',') {
        rest = after.trim_start();
        joined = true;
        and = true;
    } else if let Some((word, after)) = rest.split_once(' ')
        && BOTH_WORDS.contains(&plain(word).as_str())
    {
        rest = after.trim_start();
        joined = true;
        and = AND_WORDS.contains(&plain(word).as_str());
    }
    // `20 22 avenue`: a space alone joins them too.
    if !joined && line[n..].starts_with(' ') {
        joined = true;
    }
    let m = digits(rest);
    if !joined || m == 0 || m > 4 {
        return None;
    }
    let second = &rest[..m];
    let after = &rest[m..];
    if !after.starts_with([' ', ',']) {
        return None;
    }
    let (a, b): (u32, u32) = (first.parse().ok()?, second.parse().ok()?);
    if b <= a || b - a > 20 {
        return None;
    }
    let street = after.trim_start_matches([' ', ',']);
    if !street.split_whitespace().next().is_some_and(is_street_type) {
        return None;
    }
    let street = street.split(',').next().unwrap_or(street).trim_end();
    let street = street_before_tail(street).unwrap_or(street);
    if street.split_whitespace().count() < 2 {
        return None;
    }
    let span_end = line.len() - after.len();
    let sep = if and { ';' } else { '-' };
    Some((street, first, &line[..span_end], format!("{a}{sep}{b}")))
}

/// A French street without a house number, as La Poste, schools and
/// libraries give many: `PLACE DE LA MAIRIE`, `Rue Eugène Mesquite`,
/// `RUE DU CHATEAU, CS 21037`. The line has no digit before its first
/// comma, starts with a street type of [STREET_TYPES], and has at least
/// two words up to that comma or [street_before_tail].
pub(crate) fn street_without_number(line: &str) -> Option<&str> {
    let head = line.split(',').next()?.trim();
    let head = street_before_tail(head).unwrap_or(head);
    let typed = head.split_whitespace().next().is_some_and(is_street_type);
    (typed && head.split_whitespace().count() >= 2 && !head.contains(|c: char| c.is_ascii_digit()))
        .then_some(head)
}

/// A name without its street type, as Renault's dealers give their
/// streets: `de la resistance`, `jean moulin`. The whole line, which
/// has one to five words, no digit, no comma and no street type of
/// [STREET_TYPES] in front. A street nearby that has this name after
/// its type, as [without_street_type] gives it, is the street.
pub(crate) fn untyped_street(line: &str) -> Option<&str> {
    let line = line.trim();
    let words = line.split_whitespace().count();
    let ok = (1..=5).contains(&words)
        && line
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, ' ' | '-' | '\'' | '’'))
        && !line.split_whitespace().next().is_some_and(is_street_type);
    ok.then_some(line)
}

/// `name` without the articles and prepositions of [PARTICLES], and
/// with `d'` and `l'` cut off, like [without_particles], but also when
/// a single word is left: `verdun` for `de verdun`.
pub(crate) fn bare_name(name: &str) -> String {
    let mut words = Vec::new();
    for word in name.split_whitespace() {
        let word = ["d'", "l'", "d’", "l’"]
            .iter()
            .find_map(|p| {
                word.get(..p.len())
                    .filter(|head| head.eq_ignore_ascii_case(p))
                    .map(|_| &word[p.len()..])
            })
            .unwrap_or(word);
        if !word.is_empty() && !PARTICLES.contains(&plain(word).as_str()) {
            words.push(word);
        }
    }
    words.join(" ")
}

/// `name` without the French street type it starts with: `de la
/// Résistance` for `Rue de la Résistance`, `Jean Moulin` for `Avenue
/// Jean Moulin`. `None` if it starts with none, or nothing would be
/// left.
pub(crate) fn without_street_type(name: &str) -> Option<&str> {
    let (first, rest) = name.trim().split_once(' ')?;
    let rest = rest.trim_start();
    (is_street_type(first) && !rest.is_empty()).then_some(rest)
}

/// `name` without `Lieu-dit`, `Lieu dit`, `Lieudit` or `LD` before it,
/// as a lieu-dit's address may give it: `Trélidan` for `Lieu-dit
/// Trélidan`. `name` itself if it doesn't start so.
pub(crate) fn without_lieu_dit(name: &str) -> &str {
    let name = name.trim();
    for prefix in ["lieu-dit ", "lieu dit ", "lieudit ", "ld "] {
        if name
            .get(..prefix.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(prefix))
        {
            return name[prefix.len()..].trim_start();
        }
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particles() {
        let w = |s: &str| without_particles(s);
        assert_eq!(
            w("Boulevard de Magenta").as_deref(),
            Some("Boulevard Magenta")
        );
        assert_eq!(w("Rue de la Boétie").as_deref(), Some("Rue Boétie"));
        assert_eq!(w("RUE LA BOETIE").as_deref(), Some("RUE BOETIE"));
        assert_eq!(w("Avenue de l'Europe").as_deref(), Some("Avenue Europe"));
        assert_eq!(w("Rue d’Auteuil").as_deref(), Some("Rue Auteuil"));
        assert_eq!(w("RUE D ISLY").as_deref(), Some("RUE ISLY"));
        assert_eq!(w("Rue des Lys").as_deref(), Some("Rue Lys"));
        assert_eq!(w("Boulevard Magenta"), None);
        // Just one word would be left.
        assert_eq!(w("Le Bourg"), None);
    }

    #[test]
    fn tails() {
        let t = street_before_tail;
        assert_eq!(
            t("Rue Jean Mermoz - 92500 Rueil-Malmaison"),
            Some("Rue Jean Mermoz")
        );
        assert_eq!(t("rue du Perray - ZAC de Coquerive"), Some("rue du Perray"));
        assert_eq!(t("Rue Vivienne 75002 Paris"), Some("Rue Vivienne"));
        assert_eq!(t("Cours du Danube 77711"), Some("Cours du Danube"));
        assert_eq!(
            t("RUE DES BALLETIERES BP 8229"),
            Some("RUE DES BALLETIERES")
        );
        assert_eq!(t("AV.MAL FOCH BP 5250"), Some("AV.MAL FOCH"));
        assert_eq!(t("Rue du 8 Mai 1945"), None);
        assert_eq!(t("Rue Jean Mermoz"), None);
        assert_eq!(t("Avenue du Prado 1er étage"), Some("Avenue du Prado"));
        assert_eq!(t("rue Rastègue 2 étage"), Some("rue Rastègue"));
        assert_eq!(t("avenue Jules Isaac Bât B"), Some("avenue Jules Isaac"));
        assert_eq!(
            t("Rue De L' Alma Immeuble Urban Quartz"),
            Some("Rue De L' Alma")
        );
        assert_eq!(t("Rue - 92500 Rueil"), None);
    }

    #[test]
    fn cities() {
        let c = without_city;
        assert_eq!(
            c("Rue de Sevres Boulogne-Billancourt", "Boulogne-Billancourt"),
            Some("Rue de Sevres")
        );
        assert_eq!(
            c(
                "avenue Volta Montigny le Bretonneux 78180",
                "MONTIGNY-LE-BRETONNEUX"
            ),
            Some("avenue Volta")
        );
        assert_eq!(
            c("La Canebière Marseille", "Marseille"),
            Some("La Canebière")
        );
        assert_eq!(c("Rue de Paris", "Paris"), None);
        assert_eq!(c("Rue de Sevres", "Paris"), None);
    }

    #[test]
    fn letters() {
        assert_eq!(
            letter_before_street("B AVENUE DU MARECHAL FOCH"),
            Some(('B', "AVENUE DU MARECHAL FOCH"))
        );
        assert_eq!(
            letter_before_street("T RUE LEGENDRE"),
            Some(('T', "RUE LEGENDRE"))
        );
        assert_eq!(
            letter_before_street("b Pl. de la République"),
            Some(('b', "Pl. de la République"))
        );
        assert_eq!(letter_before_street("A Paris"), None);
        assert_eq!(letter_before_street("Rue Legendre"), None);
        assert_eq!(with_letter("52", 'B'), "52 bis");
        assert_eq!(with_letter("22", 't'), "22 ter");
        assert_eq!(with_letter("2", 'A'), "2 A");
    }

    #[test]
    fn number_inside() {
        let n = number_and_street;
        assert_eq!(
            n("C Cial My Place Auchan 200 avenue de la Division Leclerc"),
            Some(("avenue de la Division Leclerc", "200"))
        );
        assert_eq!(
            n("Galeries Lafayette Haussmann 40, boulevard Haussmann"),
            Some(("boulevard Haussmann", "40"))
        );
        assert_eq!(
            n("McDonald's 116 Boulevard Victor Bordier"),
            Some(("Boulevard Victor Bordier", "116"))
        );
        assert_eq!(
            n("ZAC de la haie PASSART 9 rue Gustave Eiffel - 77000 Melun"),
            Some(("rue Gustave Eiffel", "9"))
        );
        assert_eq!(
            n("Le Port 3 bis rue du Port, Brest"),
            Some(("rue du Port", "3 bis"))
        );
        assert_eq!(n("29490 Rue de Brest"), None);
        assert_eq!(n("Centre Commercial Grand Village"), None);
        assert_eq!(n("RN 10 Route de Chartres"), None);
        assert_eq!(n("19 et 21 rue du Mont Valérien"), None);
        assert_eq!(n("7-8-9 PLACE DE LA REPUBLIQUE"), None);
        assert_eq!(n("22 24 AVENUE DES ANGLAIS"), None);
        assert_eq!(n("33, 35 Rue Jean Jaurès"), None);
        assert_eq!(n("6.8, rue Paul Langevin"), None);
        assert_eq!(n("30 Boîte 1055 Avenue d'Italie"), None);
        assert_eq!(n("2-2 bis avenue Aristide Briand"), None);
    }

    #[test]
    fn several() {
        let s = several_numbers;
        assert_eq!(
            s("19 et 21 rue du Mont Valérien"),
            Some((
                "rue du Mont Valérien",
                "19",
                "19 et 21",
                "19;21".to_string()
            ))
        );
        assert_eq!(
            s("7 à 9 Rue Amélie Evrard"),
            Some(("Rue Amélie Evrard", "7", "7 à 9", "7-9".to_string()))
        );
        assert_eq!(
            s("20 22 avenue Roger Salengro"),
            Some(("avenue Roger Salengro", "20", "20 22", "20-22".to_string()))
        );
        assert_eq!(
            s("33, 35 Rue Jean Jaurès, 75019 Paris"),
            Some(("Rue Jean Jaurès", "33", "33, 35", "33;35".to_string()))
        );
        assert_eq!(
            s("2 ET 4 AV Z. GALLOIS"),
            Some(("AV Z. GALLOIS", "2", "2 ET 4", "2;4".to_string()))
        );
        assert_eq!(
            s("12 & 16 rue de la Gare"),
            Some(("rue de la Gare", "12", "12 & 16", "12;16".to_string()))
        );
        assert_eq!(
            s("4 au 8 Place du Marché"),
            Some(("Place du Marché", "4", "4 au 8", "4-8".to_string()))
        );
        // Left to the general rules, or not two house numbers.
        assert_eq!(s("15-17 RUE ARCHANGE"), None);
        assert_eq!(s("21 et 19 rue du Mont Valérien"), None);
        assert_eq!(s("2 et 200 rue Haute"), None);
        assert_eq!(s("10 bis et 12 rue Haute"), None);
        assert_eq!(s("12 RUE DU 8 MAI 1945"), None);
        assert_eq!(s("19 et 21 Centre Commercial"), None);
    }

    #[test]
    fn without_number() {
        let w = street_without_number;
        assert_eq!(w("PLACE DE LA MAIRIE"), Some("PLACE DE LA MAIRIE"));
        assert_eq!(w("RUE DU CHATEAU, CS 21037"), Some("RUE DU CHATEAU"));
        assert_eq!(w("Rue du Port - 29200 Brest"), Some("Rue du Port"));
        assert_eq!(w("Le Bourg"), None);
        assert_eq!(w("Rue du 8 Mai 1945"), None);
        assert_eq!(w("Place"), None);
    }

    #[test]
    fn untyped() {
        assert_eq!(untyped_street("de verdun"), Some("de verdun"));
        assert_eq!(untyped_street("jean moulin"), Some("jean moulin"));
        assert_eq!(
            untyped_street("Paul Emile Victor"),
            Some("Paul Emile Victor")
        );
        assert_eq!(untyped_street("rue de verdun"), None);
        assert_eq!(untyped_street("CC Leclerc, Route du Mans"), None);
        assert_eq!(untyped_street("ZA 2000"), None);
        assert_eq!(
            without_street_type("Rue de la Résistance"),
            Some("de la Résistance")
        );
        assert_eq!(without_street_type("Le Bourg"), None);
        assert_eq!(bare_name("de la resistance"), "resistance");
        assert_eq!(bare_name("de l'Europe"), "Europe");
        assert_eq!(bare_name("Jean Moulin"), "Jean Moulin");
        assert_eq!(without_street_type("Rue"), None);
    }

    #[test]
    fn lieu_dit() {
        assert_eq!(without_lieu_dit("Lieu-dit Trélidan"), "Trélidan");
        assert_eq!(
            without_lieu_dit("LIEU DIT LES HAUTES BERGERIES"),
            "LES HAUTES BERGERIES"
        );
        assert_eq!(without_lieu_dit("LD HENRI BARBUSSE"), "HENRI BARBUSSE");
        assert_eq!(without_lieu_dit("Le Bourg"), "Le Bourg");
    }
}
