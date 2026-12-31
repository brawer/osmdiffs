//! Addresses in the Netherlands, Belgium and Luxembourg that the
//! general rules of [super::split] don't take apart, or whose street
//! AllThePlaces spells otherwise than OSM. See "The Netherlands,
//! Belgium and Luxembourg" in `docs/notes/2026-12-11-address-formats.md`.
//!
//! - [benelux_splits]: the street and house number of a line such as
//!   `Luikersteenweg 151 bus 25` (a Belgian box), `Dorpsstraat 37 37`
//!   (the number twice, as Zeeman writes it), `Stationsplein-138`,
//!   `Rijksweg A2 75` (a street with a number in its name) or
//!   `Kanariestraat 15 Zwart` (text after the number).
//! - [BeneluxKey]: a street name as Dutch and Belgian addresses vary
//!   it: `Burg. Keyzerweg` for `Burgemeester Keijzerweg`, `2e
//!   Nassaustraat` for `Tweede Nassaustraat`, `Colijnstraat` for
//!   `Burgemeester Colijnstraat`, `Stationstraat` for
//!   `Stationsstraat`, `Rue De Bailli` for `Rue du Bailli`.

use super::street::match_key;

/// Words that mark a Belgian box (*bus*, *boîte*) after the house
/// number: `Luikersteenweg 151 bus 25`, `Route de Florenville 1 Bte
/// 1`. Lowercase, without a trailing dot. The box goes to `addr:unit`.
pub(crate) const BELGIAN_BOX_WORDS: &[&str] = &["bus", "bte", "boîte", "boite", "bt"];

/// Words after a house number that say the place is near it, not at
/// it: `Kanariestraat 15 NABIJ`, `Walramplein 12 T.O.` (*tegenover*,
/// opposite), `Rue du Commerce 17 face`. A line with one of these
/// gives no house number here. Lowercase, without dots.
const NEAR_WORDS: &[&str] = &[
    "achter",
    "bij",
    "devant",
    "face",
    "naast",
    "nabij",
    "near",
    "opposite",
    "tegenover",
    "thv",
    "to",
    "tov",
];

/// Words between a street and its house number: `Rijksweg A59 NR. 5`.
/// Lowercase, without a trailing dot.
const NUMBER_WORDS: &[&str] = &["nr", "no", "n°", "nº", "nummer"];

/// One way of splitting a line into street and house number, as
/// [benelux_splits] gives them. All are slices of the line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BeneluxSplit<'a> {
    pub(crate) street: &'a str,
    /// The house number as written: `151`, `230 A`, `3-7`.
    pub(crate) housenumber: &'a str,
    /// Other slices that the split understood: the first number of
    /// `Dorpsstraat 37 37`, the `NR.` of `Rijksweg A59 NR. 5`.
    pub(crate) understood: Vec<&'a str>,
}

/// The words of `s` with their byte offsets.
fn words_at(s: &str) -> Vec<(usize, &str)> {
    s.split_whitespace()
        .map(|w| (w.as_ptr() as usize - s.as_ptr() as usize, w))
        .collect()
}

/// Whether `word` is a house number as Benelux addresses write one:
/// digits, maybe a letter (`16a`), maybe a suffix after a dash or slash
/// (`41C-1`, `116-H`, `22/1`), or a range (`3-7`, `50/52`).
fn is_house_number(word: &str) -> bool {
    let b = word.as_bytes();
    let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 || digits > 5 {
        return false;
    }
    let mut rest = &word[digits..];
    if rest.len() == 1 && rest.bytes().all(|c| c.is_ascii_alphabetic()) {
        return true;
    }
    if let Some(letter) = rest.chars().next()
        && letter.is_ascii_alphabetic()
        && rest[1..].starts_with(['-', '/'])
    {
        rest = &rest[1..];
    }
    if rest.is_empty() {
        return true;
    }
    let Some(suffix) = rest.strip_prefix(['-', '/']) else {
        return false;
    };
    !suffix.is_empty() && suffix.len() <= 4 && suffix.chars().all(|c| c.is_ascii_alphanumeric())
}

/// `word` lowercase, without dots, as [NEAR_WORDS] and the like are.
fn fold_word(word: &str) -> String {
    word.chars()
        .filter(|c| *c != '.' && *c != ':')
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether `street` can be a street: it has a word of at least two
/// letters, and doesn't start with a digit unless that is an ordinal,
/// as in `1e Middellandstraat`.
fn street_like(street: &str) -> bool {
    let has_word = street
        .split(|c: char| !c.is_alphabetic())
        .any(|w| w.chars().count() >= 2);
    let first = street.split_whitespace().next().unwrap_or_default();
    let ordinal = first.trim_end_matches(['e', 'E']).len() < first.len()
        || first.to_lowercase().ends_with("ste")
        || first.to_lowercase().ends_with("de");
    has_word && (!first.starts_with(|c: char| c.is_ascii_digit()) || ordinal)
}

/// The ways that the first comma-separated part of `line` may name a
/// street and house number, as the general rules don't take them
/// apart, most specific first. The lookup tries them in order, once the
/// general rules have found nothing, and only in the Netherlands,
/// Belgium and Luxembourg:
///
/// - `Luikersteenweg 151 bus 25`, `Luikersteenweg 151/bus 27`: a
///   Belgian box after the number, which [BELGIAN_BOX_WORDS] mark. The
///   box is left to the units of the line.
/// - `Dorpsstraat 37 37`, `Walstraat 3 3-7`, `Hoofdstraat 230 230 A`:
///   the number twice, the second time in full, as Zeeman writes its
///   shops. The second one is the house number.
/// - `Rijksweg A2 75`, `Plein 1969 1`, `1e Middellandstraat 115`,
///   `RIJKSWEG A59 NR. 5`: a street with a number in its name, then the
///   house number.
/// - `Stationsplein-138`, `Zandberg14`: the number joined to the
///   street.
/// - `Kanariestraat 15 Zwart`, `Zijlstraat 68 ZW`: other text after the
///   number, left unparsed.
///
/// None if the number is followed by a word that says the place is
/// near it ([NEAR_WORDS]), as `Kanariestraat 15 NABIJ`.
pub(crate) fn benelux_splits(line: &str) -> Vec<BeneluxSplit<'_>> {
    let mut seg = line.split(',').next().unwrap_or_default().trim();
    // `Rijksweg A1 nr 11 (ZZ)`
    if seg.ends_with(')')
        && let Some(open) = seg.rfind('(')
    {
        seg = seg[..open].trim_end();
    }
    let words = words_at(seg);
    let mut out = Vec::new();
    if words.len() < 2 && !seg.contains(|c: char| c.is_ascii_digit()) {
        return out;
    }
    let text = |i: usize| words[i].1;
    let street_before = |i: usize| seg[..words[i].0].trim_end();
    // A box: `151 bus 25`, `151/bus 27`, `1 Bte 1`.
    for i in 1..words.len() {
        let word = text(i);
        let (number, glued) = match word.split_once('/') {
            Some((n, rest)) if BELGIAN_BOX_WORDS.contains(&fold_word(rest).as_str()) => (n, true),
            _ => (word, false),
        };
        let boxed = glued
            || words
                .get(i + 1)
                .is_some_and(|&(_, w)| BELGIAN_BOX_WORDS.contains(&fold_word(w).as_str()));
        if boxed && is_house_number(number) && street_like(street_before(i)) {
            let at = words[i].0;
            out.push(BeneluxSplit {
                street: street_before(i),
                housenumber: &seg[at..at + number.len()],
                understood: Vec::new(),
            });
            break;
        }
    }
    // `Kanariestraat 15 NABIJ`, `Walramplein 12 T.O.`: `to` only
    // counts written with dots.
    let near = |w: &str| {
        let f = fold_word(w);
        NEAR_WORDS.contains(&f.as_str()) && (f != "to" || w.contains('.'))
    };
    if words.iter().skip(1).any(|&(_, w)| near(w)) {
        return out;
    }
    // The number twice: `37 37`, `3 3-7`, `230 230 A`, `97 97-C`.
    for i in 1..words.len().saturating_sub(1) {
        let first = text(i);
        if first.is_empty() || !first.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let start = words[i + 1].0;
        let rest = &seg[start..];
        let compact: String = rest.split_whitespace().collect();
        let same_start = compact
            .strip_prefix(first)
            .is_some_and(|after| !after.starts_with(|c: char| c.is_ascii_digit()))
            && words.len() - i - 1 <= 2;
        let letter = |s: &str| s.len() == 1 && s.bytes().all(|b| b.is_ascii_alphabetic());
        let full = is_house_number(&compact)
            || (words.len() - i - 1 == 2 && is_house_number(text(i + 1)) && letter(text(i + 2)));
        if same_start && full && street_like(street_before(i)) {
            out.push(BeneluxSplit {
                street: street_before(i),
                housenumber: rest,
                understood: vec![first],
            });
            break;
        }
    }
    // A street with a number in its name: `Rijksweg A2 75`, `Plein
    // 1969 1`, `RIJKSWEG A59 NR. 5`.
    if words.len() >= 3 && is_house_number(text(words.len() - 1)) {
        let last = words.len() - 1;
        let sign = NUMBER_WORDS.contains(&fold_word(text(last - 1)).as_str());
        let end = if sign { last - 1 } else { last };
        let street = street_before(end);
        if street.contains(|c: char| c.is_ascii_digit()) && street_like(street) {
            out.push(BeneluxSplit {
                street,
                housenumber: text(last),
                understood: if sign {
                    vec![text(last - 1)]
                } else {
                    Vec::new()
                },
            });
        }
    }
    // `Stationsplein-138`, `Henegouwenlaan-2-A`, `Zandberg14`.
    if let Some(at) = seg.find(|c: char| c.is_ascii_digit()) {
        let street = seg[..at].trim_end_matches('-');
        let number = &seg[at..];
        // After a word of three letters or more, so that `Rijksweg A2`
        // is no street `Rijksweg A` at number 2.
        let last_word = seg[..at]
            .trim_end_matches('-')
            .rsplit(char::is_whitespace)
            .next()
            .unwrap_or_default();
        let glued = !seg[..at].ends_with(char::is_whitespace)
            && last_word.chars().filter(|c| c.is_alphabetic()).count() >= 3;
        if glued
            && street_like(street)
            && street.split_whitespace().count() <= 4
            && is_house_number(&number.replace(['-', ' '], ""))
            && !number.contains(' ')
        {
            out.push(BeneluxSplit {
                street,
                housenumber: number,
                understood: Vec::new(),
            });
        }
    }
    // Text after the number: `Kanariestraat 15 Zwart`. Not after a
    // letter alone, as in `RIJKSWEG A 58 NZ`, and not before a road's
    // number, as in `RIJKSWEG 7 E10`.
    let road_ref = |w: &str| {
        let letters = w.bytes().take_while(u8::is_ascii_uppercase).count();
        (1..=2).contains(&letters)
            && w.len() > letters
            && w[letters..].bytes().all(|b| b.is_ascii_digit())
    };
    for i in 1..words.len().saturating_sub(1) {
        let street = street_before(i);
        if street.contains(|c: char| c.is_ascii_digit()) {
            break;
        }
        let last = text(i - 1).trim_end_matches('.');
        if is_house_number(text(i))
            && street_like(street)
            && last.chars().count() >= 2
            && !words[i + 1..].iter().any(|&(_, w)| road_ref(w))
        {
            out.push(BeneluxSplit {
                street,
                housenumber: text(i),
                understood: Vec::new(),
            });
            break;
        }
    }
    out
}

/// A house number as OSM writes it in the Netherlands, Belgium and
/// Luxembourg, which join a letter to the number: `230A` for `230 A`,
/// `13-15` for `13 - 15`. A suffix after a dash stays, since `116-H`
/// (*huis*) is not `116H` in Amsterdam. `None` if `written` isn't such a
/// number once its spaces are gone.
pub(crate) fn benelux_house_number(written: &str) -> Option<String> {
    let compact: String = written.split_whitespace().collect();
    is_house_number(&compact).then_some(compact)
}

/// Articles and prepositions that addresses add or leave out: `De
/// Markt` for `Markt`, `Beethovenlaan` for `Van Beethovenlaan`, `Rue
/// De Bailli` for `Rue du Bailli`, `Het Loo` for `'t Loo`.
const PARTICLES: &[&str] = &[
    "d", "de", "del", "den", "der", "des", "du", "het", "l", "la", "le", "les", "t", "te", "ten",
    "ter", "van", "von",
];

/// Titles before a name, which addresses add or leave out:
/// `Colijnstraat` for `Burgemeester Colijnstraat`, `Place Albert` for
/// `Place Roi Albert`. Folded, after [ABBREVIATIONS].
const TITLES: &[&str] = &[
    "abbe",
    "baron",
    "broeder",
    "burgemeester",
    "commandant",
    "docteur",
    "dokter",
    "dominee",
    "general",
    "generaal",
    "graaf",
    "gravin",
    "hertog",
    "hertogin",
    "ingenieur",
    "jonkheer",
    "kanunnik",
    "kapitein",
    "kardinaal",
    "kolonel",
    "koning",
    "koningin",
    "luitenant",
    "meester",
    "minister",
    "monseigneur",
    "pastoor",
    "pater",
    "president",
    "prince",
    "princesse",
    "prins",
    "prinses",
    "professeur",
    "professor",
    "reine",
    "roi",
    "wethouder",
    "zuster",
];

/// Dutch and French abbreviations of titles and other words, folded:
/// `Burg.` and `Bgm.` for `Burgemeester`, `Nw.` for `Nieuwe`.
const ABBREVIATIONS: &[(&str, &str)] = &[
    ("bgm", "burgemeester"),
    ("br", "broeder"),
    ("burg", "burgemeester"),
    ("burgem", "burgemeester"),
    ("burgermeester", "burgemeester"),
    ("cmdt", "commandant"),
    ("dr", "dokter"),
    ("ds", "dominee"),
    ("gebr", "gebroeders"),
    ("gen", "generaal"),
    ("ing", "ingenieur"),
    ("ir", "ingenieur"),
    ("jhr", "jonkheer"),
    ("kap", "kapitein"),
    ("kapt", "kapitein"),
    ("kard", "kardinaal"),
    ("kol", "kolonel"),
    ("kon", "koning"),
    ("luit", "luitenant"),
    ("mgr", "monseigneur"),
    ("min", "minister"),
    ("mr", "meester"),
    ("mvr", "mevrouw"),
    ("nw", "nieuwe"),
    ("nwe", "nieuwe"),
    ("past", "pastoor"),
    ("pr", "prins"),
    ("prof", "professor"),
    ("sint", "saint"),
    ("st", "saint"),
    ("ste", "sainte"),
    ("weth", "wethouder"),
];

/// Ordinals in Dutch and French, as streets are numbered: `Tweede`,
/// `2e`, `2de`; `1er`.
const ORDINALS: &[&str] = &[
    "eerste", "tweede", "derde", "vierde", "vijfde", "zesde", "zevende", "achtste", "negende",
    "tiende",
];

/// Words that make one street out of another, which may not be left
/// out of a name: `Kerkstraat` is not `Nieuwe Kerkstraat`.
const QUALIFIERS: &[&str] = &[
    "achter", "beneden", "binnen", "boven", "buiten", "grand", "grande", "groot", "grote", "haute",
    "hoge", "kleine", "klein", "korte", "lage", "lange", "nieuw", "nieuwe", "noord", "nouvelle",
    "oost", "oud", "oude", "petite", "vieille", "west", "zuid",
];

/// French street types at the start of a name, which
/// [BeneluxKey::same_but_one] doesn't leave out: `Gasperich` is no `Rue
/// de Gasperich`. Folded.
const FRENCH_STREET_TYPES: &[&str] = &[
    "allee",
    "avenue",
    "boulevard",
    "chaussee",
    "chemin",
    "cite",
    "clos",
    "dreve",
    "impasse",
    "place",
    "quai",
    "route",
    "rue",
    "ruelle",
    "sentier",
    "square",
    "voie",
];

/// Dutch street types that end a name, written together with it, for
/// the stem of [BeneluxKey]. Folded, `ij` as `y`, longest first.
const STREET_TYPES: &[&str] = &[
    "plantsoen",
    "steenweg",
    "strjitte",
    "straat",
    "gracht",
    "singel",
    "dreef",
    "plein",
    "markt",
    "kade",
    "kaai",
    "laan",
    "baan",
    "park",
    "veld",
    "ring",
    "dyk",
    "weg",
    "pad",
    "hof",
    "lei",
    "wal",
];

/// The folded words of a Dutch or Belgian street name that count for
/// comparing it with another, as [BeneluxKey] keeps them.
fn key_words(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut first = true;
    for raw in name.split(|c: char| c.is_whitespace() || matches!(c, '-' | '\'' | '’')) {
        // `P.J.`: two initials; `Burg.`: a word cut short.
        let pieces: Vec<&str> = raw.split('.').collect();
        let dotted = pieces.len() > 1;
        for piece in pieces {
            let leading = first;
            first = first && piece.is_empty();
            // `Th.`, `Tj.`, but not `PL.`, short for `Place`.
            let initial = piece.chars().count() == 1
                || (dotted
                    && piece.chars().count() == 2
                    && piece.starts_with(char::is_uppercase)
                    && piece.chars().nth(1).is_some_and(char::is_lowercase));
            for word in match_key(piece).split(' ').filter(|w| !w.is_empty()) {
                let word = word.replace("ij", "y");
                if PARTICLES.contains(&word.as_str()) {
                    continue;
                }
                let lower = word.as_str();
                // `2e`, `2de`, `1ste`, `1er`; `Tweede`.
                let digits = lower.bytes().take_while(u8::is_ascii_digit).count();
                if digits > 0 && matches!(&lower[digits..], "e" | "de" | "ste" | "er" | "eme") {
                    out.push(format!("#{}", &lower[..digits]));
                    continue;
                }
                if let Some(n) = ORDINALS.iter().position(|o| o.replace("ij", "y") == lower) {
                    out.push(format!("#{}", n + 1));
                    continue;
                }
                let word = ABBREVIATIONS
                    .iter()
                    .find(|(a, _)| *a == lower)
                    .map_or(lower, |(_, full)| full)
                    .to_string();
                if TITLES.contains(&word.as_str()) {
                    continue;
                }
                // Initials: `P.J. Troelstralaan`, `Weg naar W Mozart`. A
                // letter without a dot at the start, as in `97 a Route
                // d'Esch`, belongs to the number, and `I`, `V` and `X`
                // may be Roman numerals, as in `Rue Philippe II`.
                let roman = !dotted && matches!(word.as_str(), "i" | "v" | "x");
                if initial
                    && word.chars().all(char::is_alphabetic)
                    && (dotted || !leading)
                    && !roman
                {
                    continue;
                }
                out.push(word);
            }
        }
    }
    out
}

/// A Dutch or Belgian street name as [Self::same], [Self::same_stem]
/// and [Self::same_but_first] compare it: its words folded, with `ij`
/// as `y`, ordinals as numbers (`2e` and `Tweede`), abbreviations
/// written out (`Burg.`), and without articles, prepositions
/// ([PARTICLES]), titles ([TITLES]) and initials.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BeneluxKey {
    words: Vec<String>,
}

impl BeneluxKey {
    /// `None` if `name` has fewer than three letters left once the
    /// words that don't count are left out, as `De Ir.`.
    /// Nor for a name with a `/`, which names two streets, as `RUE
    /// PASTEUR/PL.BRILL`.
    pub(crate) fn new(name: &str) -> Option<BeneluxKey> {
        if name.contains('/') {
            return None;
        }
        let words = key_words(name);
        let letters: usize = words
            .iter()
            .map(|w| w.chars().filter(|c| c.is_alphabetic()).count())
            .sum();
        (letters >= 3).then_some(BeneluxKey { words })
    }

    /// The words joined, so that compounds written apart or together
    /// are the same: `Zevenkampse Ring` and `Zevenkampsering`.
    fn joined(words: &[String]) -> String {
        words.concat()
    }

    /// The words joined, with a joining `s`, `e`, `n` or `sche` before a
    /// final street type left out: `Stationstraat` and
    /// `Stationsstraat`, `Kapellenstraat` and `Kapellestraat`,
    /// `Olsenesteenweg` and `Olsensesteenweg`.
    fn stem(words: &[String]) -> String {
        let joined = Self::joined(words);
        for t in STREET_TYPES {
            if let Some(head) = joined.strip_suffix(t)
                && head.chars().count() >= 3
            {
                let head = head.trim_end_matches(['s', 'e', 'n', 'c', 'h']);
                return format!("{head}#{t}");
            }
        }
        joined
    }

    /// The same name: `Burg. Keyzerweg` for `Burgemeester Keijzerweg`.
    pub(crate) fn same(&self, osm: &BeneluxKey) -> bool {
        Self::joined(&self.words) == Self::joined(&osm.words)
    }

    /// The same name, but for a joining letter before the street type:
    /// `Stationstraat` for `Stationsstraat`.
    pub(crate) fn same_stem(&self, osm: &BeneluxKey) -> bool {
        Self::stem(&self.words) == Self::stem(&osm.words)
    }

    /// The same name but for a first name that one of them leaves out,
    /// as [Self::same_stem] compares them: `Dansaertlaan` for `Robert
    /// Dansaertlaan`, `Chaussée Winston Churchill` for `Chaussée
    /// Churchill`, but neither `Kerkstraat` for `Nieuwe Kerkstraat`
    /// ([QUALIFIERS]) nor `Nassaustraat` for `2e Nassaustraat`. At
    /// least six letters must be left.
    pub(crate) fn same_but_one(&self, osm: &BeneluxKey) -> bool {
        let (long, short) = if self.words.len() > osm.words.len() {
            (&self.words, &osm.words)
        } else {
            (&osm.words, &self.words)
        };
        if long.len() != short.len() + 1 || short.is_empty() {
            return false;
        }
        let stem = Self::stem(short);
        if stem.chars().filter(|c| c.is_alphabetic()).count() < 6 {
            return false;
        }
        // A single word must be a street of its own, as `Dansaertlaan`
        // is, and not only a name, as `Gasperich` for `Rue de Gasperich`.
        if short.len() == 1 && !stem.contains('#') {
            return false;
        }
        // The word left out may be anywhere but last, as in `Rue
        // Zéphirin Fontaine` for `Rue Fontaine`.
        (0..long.len() - 1).any(|skip| {
            let word = &long[skip];
            // Nor a street of its own, as `Kontichstraat` in
            // `Kontichstraat-Boniverlei`.
            let street = STREET_TYPES.iter().any(|t| word.ends_with(t));
            // Nor a letter, as in `24 A avenue de la Porte Neuve`,
            // which belongs to the number.
            if street
                || word.chars().count() < 2
                || QUALIFIERS.contains(&word.as_str())
                || FRENCH_STREET_TYPES.contains(&word.as_str())
                || word.starts_with(|c: char| c.is_ascii_digit() || c == '#')
            {
                return false;
            }
            let rest: Vec<String> = long
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != skip)
                .map(|(_, w)| w.clone())
                .collect();
            Self::stem(&rest) == stem
        })
    }
}

/// The names that a Belgian OSM name stands for: itself, and each of
/// the two of a bilingual name, as Brussels names its streets (`Avenue
/// de Wezembeek` and `Wezembeeklaan` for `Wezembeeklaan - Avenue de
/// Wezembeek`).
pub(crate) fn bilingual_names(osm: &str) -> impl Iterator<Item = &str> {
    let halves = osm.split_once(" - ").map(|(a, b)| [a.trim(), b.trim()]);
    std::iter::once(osm).chain(halves.into_iter().flatten())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn splits(line: &str) -> Vec<(&str, &str)> {
        benelux_splits(line)
            .into_iter()
            .map(|s| (s.street, s.housenumber))
            .collect()
    }

    #[test]
    fn test_boxes() {
        assert_eq!(
            splits("Luikersteenweg 151 bus 25")[0],
            ("Luikersteenweg", "151")
        );
        assert_eq!(
            splits("Luikersteenweg 151/bus 27")[0],
            ("Luikersteenweg", "151")
        );
        assert_eq!(
            splits("Moleneindeweg 39A bus 1, 3520 Zonhoven")[0],
            ("Moleneindeweg", "39A")
        );
        assert_eq!(
            splits("Route de Florenville 1 Bte 1")[0],
            ("Route de Florenville", "1")
        );
        assert_eq!(splits("Astridlaan 278 BUS 2")[0], ("Astridlaan", "278"));
    }

    #[test]
    fn test_number_twice() {
        assert_eq!(splits("Dorpsstraat 37 37")[0], ("Dorpsstraat", "37"));
        let s = &benelux_splits("Walstraat 3 3-7")[0];
        assert_eq!(
            (s.street, s.housenumber, s.understood.clone()),
            ("Walstraat", "3-7", vec!["3"])
        );
        assert_eq!(splits("Hoofdstraat 230 230 A")[0], ("Hoofdstraat", "230 A"));
        assert_eq!(splits("Grotestraat 97 97-C")[0], ("Grotestraat", "97-C"));
        assert_eq!(splits("Veenslag 50 50/52")[0], ("Veenslag", "50/52"));
        // Not two numbers that differ, or a street with a number.
        assert!(!splits("Kapelstraat 100 127").contains(&("Kapelstraat", "127")));
    }

    #[test]
    fn test_numbered_streets() {
        assert_eq!(splits("Rijksweg A2 75")[0], ("Rijksweg A2", "75"));
        assert_eq!(splits("Plein 1969 1")[0], ("Plein 1969", "1"));
        assert_eq!(splits("RIJKSWEG A59 NR. 5")[0], ("RIJKSWEG A59", "5"));
        assert_eq!(splits("Rijksweg A1 nr 11 (ZZ)")[0], ("Rijksweg A1", "11"));
        assert_eq!(
            splits("1e Middellandstraat 115")[0],
            ("1e Middellandstraat", "115")
        );
        assert_eq!(splits("LAAN 1940-1945 NR 1")[0], ("LAAN 1940-1945", "1"));
    }

    #[test]
    fn test_glued() {
        assert_eq!(splits("Stationsplein-138")[0], ("Stationsplein", "138"));
        assert_eq!(splits("Henegouwenlaan-2-A")[0], ("Henegouwenlaan", "2-A"));
        assert_eq!(splits("Zandberg14")[0], ("Zandberg", "14"));
        assert!(splits("Rijksweg A2").is_empty());
    }

    #[test]
    fn test_text_after() {
        assert_eq!(splits("Acaciastraat 44 Zwart"), [("Acaciastraat", "44")]);
        assert_eq!(splits("Zijlstraat 68 ZW"), [("Zijlstraat", "68")]);
        // Near the number, not at it.
        assert!(splits("Kanariestraat 15 NABIJ").is_empty());
        assert!(splits("RIJKSWEG A 58 NZ").is_empty());
        assert!(splits("RIJKSWEG 7 E10").is_empty());
        assert!(splits("Walramplein 12 T.O.").is_empty());
        assert!(splits("Ouwe Raedthuysplein 24 BIJ").is_empty());
    }

    #[test]
    fn test_other_letters() {
        for line in [
            "Rue 1 n°5",
            "Rue 1 boîte 2",
            "Straat 2 °3",
            "° 1 °",
            "1 î 1",
            "ü1",
        ] {
            benelux_splits(line);
        }
    }

    #[test]
    fn test_benelux_house_number() {
        let number = |s| benelux_house_number(s).unwrap_or_default();
        assert_eq!(number("230 A"), "230A");
        assert_eq!(number("78 a"), "78a");
        assert_eq!(number("13 - 15"), "13-15");
        assert_eq!(number("2-A"), "2-A");
        assert_eq!(number("41C-1"), "41C-1");
        assert_eq!(benelux_house_number("24 A & B"), None);
    }

    fn key(name: &str) -> BeneluxKey {
        BeneluxKey::new(name).unwrap()
    }

    #[test]
    fn test_same() {
        let same = |a: &str, b: &str| key(a).same(&key(b));
        assert!(same("Burg. Keyzerweg", "Burgemeester Keijzerweg"));
        assert!(same("BURG VAN VEENLAAN", "Burgemeester Van Veenlaan"));
        assert!(same("2e Nassaustraat", "Tweede Nassaustraat"));
        assert!(same("2E V.D HELSTSTRAAT", "Tweede Van der Helststraat"));
        assert!(same("Colijnstraat", "Burgemeester Colijnstraat"));
        assert!(same("Troelstralaan", "Mr. P.J. Troelstralaan"));
        assert!(same("De Markt", "Markt"));
        assert!(same("Het Loo", "'t Loo"));
        assert!(same("Zevenkampsering", "Zevenkampse Ring"));
        assert!(same("24 Oktober Plein", "24 Oktoberplein"));
        assert!(same("Quinten Matsijslaan", "Quinten Matsyslaan"));
        assert!(same("Kapt. Nemostraat", "Kapitein Nemostraat"));
        assert!(same("NW.TIELSEWEG", "Nieuwe Tielseweg"));
        assert!(same("Rue De Bailli", "Rue du Bailli"));
        assert!(same("Place St-Lambert", "Place Saint-Lambert"));
        assert!(same("Place Albert", "Place Roi Albert"));
        assert!(!same("Kerkstraat", "Nieuwe Kerkstraat"));
        assert!(!same("Nassaustraat", "Tweede Nassaustraat"));
        assert!(!same("Molenstraat", "Molenweg"));
        assert!(same("Mr. P.J. Troelstralaan", "Troelstralaan"));
        assert!(!same("a Route d'Esch", "Route d'Esch"));
        assert!(!same("Rue Philippe I I", "Rue Philippe"));
        assert!(BeneluxKey::new("RUE PASTEUR/PL.BRILL").is_none());
        assert!(!same("Rue Taillis Prés", "Rue des Taillis"));
    }

    #[test]
    fn test_same_stem() {
        let same = |a: &str, b: &str| key(a).same_stem(&key(b));
        assert!(same("Stationstraat", "Stationsstraat"));
        assert!(same("Kapellenstraat", "Kapellestraat"));
        assert!(same("Olsenesteenweg", "Olsensesteenweg"));
        assert!(same("Izegemstraat", "Izegemsestraat"));
        assert!(same("Moerkerkse Steenweg", "Moerkerkesteenweg"));
        assert!(!same("Stationsstraat", "Stationsweg"));
    }

    #[test]
    fn test_same_but_one() {
        let same = |a: &str, b: &str| key(a).same_but_one(&key(b));
        assert!(same("Dansaertlaan", "Robert Dansaertlaan"));
        assert!(same("Chaussée Winston Churchill", "Chaussée Churchill"));
        assert!(same("Boulevard Tirou", "Boulevard Joseph Tirou"));
        assert!(!same("Kerkstraat", "Nieuwe Kerkstraat"));
        assert!(!same("Markt", "Oude Markt"));
        assert!(!same("Hoofdstraat", "Hoofdstraat Oost"));
        assert!(!same("Gasperich", "Rue de Gasperich"));
        assert!(!same("Kontichstraat-Boniverlei", "Boniverlei"));
        assert!(!same(
            "A avenue de la Porte Neuve",
            "Avenue de la Porte-Neuve"
        ));
        assert!(same("Avenue Salentiny", "Avenue Lucien Salentiny"));
    }

    #[test]
    fn test_bilingual_names() {
        assert_eq!(
            bilingual_names("Wezembeeklaan - Avenue de Wezembeek").collect::<Vec<_>>(),
            [
                "Wezembeeklaan - Avenue de Wezembeek",
                "Wezembeeklaan",
                "Avenue de Wezembeek"
            ]
        );
        assert_eq!(bilingual_names("Markt").collect::<Vec<_>>(), ["Markt"]);
    }
}
