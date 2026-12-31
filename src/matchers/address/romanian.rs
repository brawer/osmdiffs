//! One-line addresses in Romania, as AllThePlaces gives them: `Str.
//! Henri Ford, Nr. 29`, `Bd. 1 Decembrie 1918, Nr. 56`, `Str. Calea lui
//! Traian 82, Ramnicul Valcea, Jud. Valcea`, `Moisei, Principala 397,
//! Nr., Cod postal. 437195`, `Prahova, Comuna Sângeru, Sat Sângeru, nr.
//! 369A, județul Prahova`, `Str. Scolii FN`. The general rules take a
//! date in a street's name for the house number (`Bd. 1 Decembrie` and
//! `1918`), the number sign after a comma for the street (`Nr.` and
//! `25`), and stop at a block of flats (`Bl. R1, Sc. A, Ap.2`) or at
//! `FN` (*fără număr*, without a number). And AllThePlaces often gives a
//! street another type than OSM (`Str. Tudor Vladimirescu` for
//! `Bulevardul Tudor Vladimirescu`), two types (`Str. Calea lui
//! Traian`), or none (`Aurel Vlaicu nr 218`). See "Romania" in
//! `docs/notes/2026-12-11-address-formats.md`.

use crate::matchers::street::match_key;

/// Words that start a street's name in Romania, folded as
/// [match_key] folds them, without their dot: the types of OSM's
/// streets and the abbreviations that AllThePlaces uses for them.
/// `B-dul` folds to `b dul`, so `b` stands for it when `dul` follows.
const STREET_TYPES: &[&str] = &[
    "al",
    "alea",
    "alee",
    "aleea",
    "bd",
    "bdul",
    "bld",
    "blv",
    "blvd",
    "bul",
    "bulev",
    "bulevard",
    "bulevardul",
    "bv",
    "cal",
    "calea",
    "drum",
    "drumul",
    "fundac",
    "fundacul",
    "fundatura",
    "int",
    "intr",
    "intrarea",
    "p ta",
    "pasaj",
    "pasajul",
    "piata",
    "piateta",
    "pta",
    "sos",
    "sosea",
    "soseaua",
    "spl",
    "splai",
    "splaiul",
    "str",
    "strada",
    "stradela",
    "ulita",
];

/// Words that start a part of the line about the building, not the
/// street: a block of flats (`Bl. R1`, `bloc 24B`), its staircase
/// (`Sc. A`), floor (`Et. 1`, `Parter`), flat (`Ap. 2`), a unit
/// (`Spatiu Comercial G22`, `Corp C3`), a shopping centre (`Complex
/// Comercial Kaufland`), a plot (`Lot 21A`, `Tarla 122`, `parcela
/// 1332`, `T26`), or what it is near (`langa biserica`, *near the
/// church*).
const DETAIL_WORDS: &[&str] = &[
    "ap",
    "bl",
    "bloc",
    "blocul",
    "boc",
    "c f",
    "camera",
    "centrul",
    "complex",
    "complexul",
    "corp",
    "cvartal",
    "demisol",
    "et",
    "etaj",
    "etajul",
    "in",
    "incinta",
    "langa",
    "lot",
    "mall",
    "nr cadastral",
    "parcela",
    "parter",
    "parterul",
    "sc",
    "scara",
    "sp",
    "spatiu",
    "spatiul",
    "tarla",
    "tarlaua",
    "tronson",
];

/// Words that start a part of the line naming an administrative unit
/// or a postcode, not the street: the county (`Jud. Valcea`, `județul
/// Prahova`), the commune (`Comuna Sângeru`, `Com. Marca`), a town
/// (`Oraș Salcea`, `Municipiul Arad`), Bucharest's sector (`Sector 3`)
/// and `Cod postal`.
const ADMIN_WORDS: &[&str] = &[
    "cod",
    "codul",
    "com",
    "comuna",
    "jud",
    "judet",
    "judetul",
    "mun",
    "municipiul",
    "oras",
    "orasul",
    "sect",
    "sector",
    "sectorul",
];

/// Words that start a part of the line naming the village or town:
/// `Sat Sângeru`, `loc. Cajvana`.
const VILLAGE_WORDS: &[&str] = &["loc", "localitatea", "sat", "satul"];

/// Signs before a house number, folded: `Nr. 17`, `nr.56`, `n.r 46`,
/// `numarul 1a`, `no. 116-118`, `N°64`.
const NUMBER_SIGNS: &[&str] = &[
    "n", "n r", "no", "nr", "nrr", "numar", "numarul", "număr", "numărul",
];

/// Words that say a line has no house number: `FN`, `F.N.`, `f/n`
/// (*fără număr*, without a number).
const NO_NUMBER: &[&str] = &["f n", "fn"];

/// The months, as dates name streets with them: `Bd. 1 Decembrie 1918`,
/// `Str. 9 Mai`, `Calea 13 Septembrie`.
const MONTHS: &[&str] = &[
    "ianuarie",
    "februarie",
    "martie",
    "aprilie",
    "mai",
    "iunie",
    "iulie",
    "august",
    "septembrie",
    "octombrie",
    "noiembrie",
    "decembrie",
];

/// What [split_romanian] finds in a line, as slices of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RomanianLine<'a> {
    /// The street as written, with its type if it has one: `Str.
    /// Calea lui Traian`, `Principala`. `None` for a village address,
    /// such as `Sat Sânzieni, nr.637`.
    pub(crate) street: Option<&'a str>,
    /// Whether [Self::street] starts with a street type.
    pub(crate) typed: bool,
    /// The village or town of the line, after `Sat` or `loc.`:
    /// `Sânzieni` of `Sat Sânzieni`.
    pub(crate) village: Option<&'a str>,
    /// The house number as written: `29`, `39-41`, `47 A`.
    pub(crate) housenumber: Option<&'a str>,
    /// The words that say that there is no house number, such as `FN`.
    pub(crate) no_number: Option<&'a str>,
}

/// `word` folded, as [match_key] folds it, but with `.` and `/`
/// dropped: `F.N.` and `f/n` give `f n`, `Str.` gives `str`.
fn plain(word: &str) -> String {
    match_key(word)
}

/// Whether the folded `words` start with one of `list`, which may
/// hold two words. The number of words it took, if so.
fn starts_with(words: &[String], list: &[&str]) -> Option<usize> {
    let first = words.first()?;
    if let Some(second) = words.get(1)
        && list.contains(&format!("{first} {second}").as_str())
    {
        return Some(2);
    }
    list.contains(&first.as_str()).then_some(1)
}

/// How many of the folded `words` are street types at their start:
/// one for `Str.`, two for `Str. Calea` or `B-dul`, none for
/// `Principala`. A type must be followed by a name.
fn street_types(words: &[String]) -> usize {
    let mut n = 0;
    while n + 1 < words.len() {
        // `B-dul`, `Bd-ul`, `B.dul`
        let dul = matches!(words[n].as_str(), "b" | "bd") && words[n + 1] == "dul"
            || words[n] == "bd" && words[n + 1] == "ul";
        if dul && n + 2 < words.len() {
            n += 2;
            continue;
        }
        match starts_with(&words[n..], STREET_TYPES) {
            Some(k) if n + k < words.len() => n += k,
            _ => break,
        }
    }
    n
}

/// Whether `s` starts with one of [DETAIL_WORDS]: `Bl. R1`, `bloc
/// 24B`, `Ap.2`.
fn is_detail(s: &str) -> bool {
    let folded = plain(s);
    let words: Vec<String> = folded.split(' ').take(2).map(str::to_string).collect();
    !folded.is_empty() && starts_with(&words, DETAIL_WORDS).is_some()
}

/// The folded words of `s`, one for each word that [match_key] finds.
fn folded_words(s: &str) -> Vec<String> {
    let folded = plain(s);
    if folded.is_empty() {
        return Vec::new();
    }
    folded.split(' ').map(str::to_string).collect()
}

/// The index of the first word of `s`, split at whitespace, that
/// isn't one of its `types` street types: `1` for `Str. Henri Ford`,
/// `2` for `B-dul. 22 Decembrie`, `0` for `Str.Ghermanesti`, whose
/// first word holds the name too.
fn first_name_word(s: &str, types: usize) -> usize {
    let mut seen = 0;
    for (i, word) in s.split_whitespace().enumerate() {
        let n = folded_words(word).len();
        if seen + n > types {
            return i;
        }
        seen += n;
    }
    0
}

/// The words of `s`, split at whitespace, with their byte offsets.
fn words_at(s: &str) -> Vec<(usize, &str)> {
    s.split_whitespace()
        .map(|w| (w.as_ptr() as usize - s.as_ptr() as usize, w))
        .collect()
}

/// Whether `word` is a house number: digits, maybe a letter or two
/// after them (`35A`, `4H1`), or a range or list of them (`39-41`,
/// `99-101`, `118-118bis-120`, `158/F`). At most four digits each, so
/// that a postcode (`200440`) isn't one.
fn is_house_number(word: &str) -> bool {
    let word = word.trim_end_matches(['.', ',', '/', '-', '–']);
    if !word.starts_with(|c: char| c.is_ascii_digit()) {
        return false;
    }
    word.split(['-', '–', '/']).all(|part| {
        let digits = part.bytes().take_while(u8::is_ascii_digit).count();
        let rest = &part[digits..];
        (1..=4).contains(&digits)
            && !part[..digits].bytes().all(|b| b == b'0')
            && (rest.len() <= 3 && rest.chars().all(|c| c.is_alphanumeric()))
            // `158/F`, `1/IX`
            || (digits == 0
                && (part.len() == 1 && part.chars().all(char::is_alphabetic)
                    || (1..=4).contains(&part.len())
                        && part.chars().all(|c| matches!(c, 'I' | 'V' | 'X'))))
    })
}

/// The house number at the start of `s`, as a slice of it: `29` of
/// `29`, `47 A` of `47 A`, `2-4` of `2-4, Ap 14`, `60 - 64`, `9 bis`.
/// `None` if `s` doesn't start with one.
fn number_at_start(s: &str) -> Option<&str> {
    let s = s.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '.'));
    let words = words_at(s);
    let &(_, first) = words.first()?;
    let first = first.trim_end_matches([',', ';', ')', '(']);
    // `39/Pod Grant`, `7A.Palas`, `3Bloc`: the number and a word.
    let first = if is_house_number(first) {
        first
    } else {
        let cut = first.find(['/', '.']).unwrap_or(first.len());
        let digits = first.bytes().take_while(u8::is_ascii_digit).count();
        let head = &first[..cut];
        if is_house_number(head) {
            head
        } else if digits > 0 && is_house_number(&first[..digits]) {
            &first[..digits]
        } else {
            return None;
        }
    };
    let dashed = first.trim_end_matches(['.', '/']).ends_with(['-', '–']);
    let first = first.trim_end_matches(['.', '/', '-', '–']);
    let mut end = first.len();
    let mut i = 1;
    // `210- 210B`
    if dashed && let Some(&(at, second)) = words.get(1) {
        let second = second.trim_end_matches([',', ';', ')', '(', '.', '-']);
        if is_house_number(second) {
            end = at + second.len();
            i = 2;
        }
    }
    // `60 - 64`, `1B - 1C`, `301 -303`
    if !dashed
        && let Some(&(_, dash)) = words.get(1)
        && let Some(rest) = dash.strip_prefix(['-', '–'])
    {
        let (at, second) = if rest.is_empty() {
            match words.get(2) {
                Some(&(at, w)) => (at, w),
                None => return Some(&s[..end]),
            }
        } else {
            (words[1].0 + dash.len() - rest.len(), rest)
        };
        let second = second.trim_end_matches([',', ';', ')', '.', '-']);
        if is_house_number(second) {
            end = at + second.len();
            i = if rest.is_empty() { 3 } else { 2 };
        }
    }
    // `47 A`, `2 A-B`, `9 bis`, but not `25 Sector`.
    if let Some(&(at, next)) = words.get(i) {
        let next = next.trim_end_matches([',', ';', ')', '.']);
        let letter = next
            .split(['-', '–'])
            .all(|l| l.len() == 1 && l.chars().all(|c| c.is_ascii_alphabetic()));
        if (letter && s[..end].bytes().last().is_some_and(|b| b.is_ascii_digit()))
            || next.eq_ignore_ascii_case("bis")
        {
            end = at + next.len();
        }
    }
    Some(&s[..end])
}

/// How a part of a line starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Street,
    Village,
    Admin,
    Detail,
    /// A number, a number sign or `FN`, maybe all three: `Nr. 17`,
    /// `213`, `Nr. FN`.
    Number,
    Other,
}

/// A part of a line between commas.
#[derive(Clone, Copy, Debug)]
struct Part<'a> {
    text: &'a str,
    kind: Kind,
}

impl<'a> Part<'a> {
    fn new(text: &'a str) -> Part<'a> {
        let words = folded_words(text);
        let folded = plain(text);
        let kind = if words.is_empty() {
            Kind::Other
        } else if street_types(&words) > 0 {
            Kind::Street
        } else if starts_with(&words, VILLAGE_WORDS).is_some() && words.len() > 1 {
            Kind::Village
        } else if starts_with(&words, ADMIN_WORDS).is_some() {
            Kind::Admin
        } else if is_detail(text) {
            Kind::Detail
        } else if number_after_sign(text).is_some()
            || no_number(text).is_some()
            || number_at_start(text)
                .is_some_and(|n| n.len() == text.trim_end_matches(['.', ')']).len())
            || NUMBER_SIGNS.contains(&folded.as_str())
        {
            Kind::Number
        } else {
            Kind::Other
        };
        Part { text, kind }
    }
}

/// The house number after a number sign at the start of `s`: `17` of
/// `Nr. 17`, `56` of `nr.56`, `46` of `n.r 46`, `64` of `N°64`. `None`
/// if `s` doesn't start with a sign, or the sign is followed by no
/// number, as in `Nr. 0` and `Nr.`, which Ship & Go writes after the
/// street and number.
fn number_after_sign(s: &str) -> Option<&str> {
    let at = s.find(|c: char| c.is_ascii_digit())?;
    let sign = plain(&s[..at]).replace(['°', 'º'], "");
    let sign = sign.trim();
    if !NUMBER_SIGNS.contains(&sign) {
        return None;
    }
    let number = number_at_start(&s[at..])?;
    (!number.trim_start_matches('0').is_empty()).then_some(number)
}

/// The words at the start of `s` that say that there is no house
/// number, maybe after a number sign: `FN` of `FN`, `F.N.` of `Nr.
/// F.N.`, `fn.` of `fn., Lugoj`. `None` if it doesn't say so.
fn no_number(s: &str) -> Option<&str> {
    let words = words_at(s);
    let mut i = 0;
    if let Some(&(_, w)) = words.first()
        && NUMBER_SIGNS.contains(&plain(w).as_str())
    {
        i = 1;
    }
    let &(at, word) = words.get(i)?;
    let word = word.trim_end_matches([',', ';', ')']);
    NO_NUMBER
        .contains(&plain(word).as_str())
        .then(|| &s[at..at + word.len()])
}

/// A part of the line that names a street, a village or something else,
/// split into its name, house number or `FN`, as slices of it. The
/// number comes after a sign anywhere in it (`Str. 9 Mai nr. 25`), or
/// ends it (`Victoriei 353`), but not after a month or `Km` (`Bd. 1
/// Decembrie 1918`, `DN1 Km 23`). The name ends where a detail starts
/// (`Str. Libertatii Bl. L7`).
fn split_part(text: &str, skip: usize) -> (&str, Option<&str>, Option<&str>) {
    let words = words_at(text);
    let folded: Vec<String> = words.iter().map(|(_, w)| plain(w)).collect();
    let trim = |s: &'_ str| -> usize {
        s.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '-' | '(' | ','))
            .len()
    };
    for i in skip.max(1)..words.len() {
        let (at, _) = words[i];
        let name = &text[..trim(&text[..at])];
        if let Some(n) = number_after_sign(&text[at..]) {
            return (name, Some(n), None);
        }
        if let Some(n) = no_number(&text[at..]) {
            return (name, None, Some(n));
        }
        // `Nr.56` glued to the sign, `NR` alone and the number after.
        if NUMBER_SIGNS.contains(&folded[i].as_str()) && i + 1 == words.len() {
            return (name, None, None);
        }
        if is_detail(&text[at..]) {
            return (name, None, None);
        }
        let before = folded[i - 1].as_str();
        if let Some(n) = number_at_start(&text[at..])
            && !matches!(before, "km" | "dn" | "dj" | "dc")
            && !(MONTHS.contains(&before) && n.len() == 4)
            // `Str. 9 Mai`, `Calea 13 Septembrie`: a day before a month.
            && !folded
                .get(i + 1)
                .is_some_and(|next| MONTHS.contains(&next.as_str()))
            // The number ends the part, or a detail follows: `Str.
            // Gradinarilor 1 A`, `Str. Muncii 5 bl. 2`.
            && {
                let after = text[at + n.len()..].trim_start();
                after.is_empty()
                    || is_detail(after)
                    || after.starts_with(['(', ','])
                    || plain(after).starts_with("bis")
            }
        {
            return (name, Some(n), None);
        }
    }
    (&text[..trim(text)], None, None)
}

/// The street, village and house number of a one-line address in
/// Romania, in the order to try them: first the part of the line that
/// starts with a street type, then, if none does, each other part that
/// has a house number after its name (`Principala 397` of `Moisei,
/// Principala 397`), then a village with a number (`Sat Sânzieni,
/// nr.637`). The house number is in the street's part, or in the part
/// right after it (`Str. Henri Ford, Nr. 29`, `Str. Racoteanu, 213`).
/// Empty for a line in Cyrillic, which Lukoil gives, or with nothing
/// that names a street or village.
pub(crate) fn split_romanian(line: &str) -> Vec<RomanianLine<'_>> {
    if line.chars().any(|c| matches!(c, '\u{0400}'..='\u{04ff}')) {
        return Vec::new();
    }
    // `Sos. Bucuresti Constanta, Km 110`: a road and kilometre, which
    // [super::milestone] reads.
    let folded = plain(line);
    if folded.split(' ').enumerate().any(|(i, w)| {
        w == "km"
            && folded
                .split(' ')
                .nth(i + 1)
                .is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
            || w.strip_prefix("km")
                .is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
    }) {
        return Vec::new();
    }
    let parts: Vec<Part> = line
        .split([',', ';'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(Part::new)
        .collect();
    let village = parts.iter().find(|p| p.kind == Kind::Village).map(|p| {
        let words = words_at(p.text);
        let (name, _, _) = split_part(p.text, 1);
        let start = words.get(1).map_or(0, |(at, _)| *at);
        name.get(start..)
            .unwrap_or(name)
            .trim_start_matches(['.', ' '])
    });
    // The number in the part after `i`: `Nr. 29`, `213`, `FN`. After
    // a detail only with a sign, as in `Str Unirii, Complex B1, Nr. 48`,
    // since `Bl. 4A, 12` may number a flat.
    let next_number = |i: usize| -> (Option<&str>, Option<&str>) {
        let mut j = i + 1;
        while parts.get(j).is_some_and(|p| p.kind == Kind::Detail) {
            j += 1;
        }
        match parts.get(j) {
            Some(p) if p.kind == Kind::Number && j == i + 1 => (
                number_after_sign(p.text).or_else(|| number_at_start(p.text)),
                no_number(p.text),
            ),
            Some(p) if p.kind == Kind::Number => (number_after_sign(p.text), None),
            _ => (None, None),
        }
    };
    let mut found = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        if part.kind != Kind::Street {
            continue;
        }
        let types = street_types(&folded_words(part.text));
        let skip = first_name_word(part.text, types) + 1;
        let (street, mut number, mut none) = split_part(part.text, skip);
        if number.is_none() && none.is_none() {
            (number, none) = next_number(i);
        }
        // `121a, Strada Mihai Viteazu`, `nr. 140/B, Calea Șagului`: the
        // number first, alone.
        if number.is_none() && none.is_none() && i > 0 && parts[i - 1].kind == Kind::Number {
            number =
                number_after_sign(parts[i - 1].text).or_else(|| number_at_start(parts[i - 1].text));
        }
        found.push(RomanianLine {
            street: Some(street),
            typed: true,
            village,
            housenumber: number,
            no_number: none,
        });
        break;
    }
    if found.is_empty() {
        for (i, part) in parts.iter().enumerate().take(4) {
            if part.kind != Kind::Other || !part.text.chars().any(char::is_alphabetic) {
                continue;
            }
            let (street, mut number, mut none) = split_part(part.text, 1);
            if number.is_none() && none.is_none() {
                (number, none) = next_number(i);
            }
            if number.is_some() && street.chars().any(char::is_alphabetic) {
                found.push(RomanianLine {
                    street: Some(street),
                    typed: false,
                    village,
                    housenumber: number,
                    no_number: none,
                });
            }
        }
    }
    // `Sat Sânzieni, nr.637`, `SAT PETEA 9A`.
    if let Some(i) = parts.iter().position(|p| p.kind == Kind::Village) {
        let (_, mut number, mut none) = split_part(parts[i].text, 2);
        if number.is_none() && none.is_none() {
            (number, none) = next_number(i);
        }
        if number.is_some() {
            found.push(RomanianLine {
                street: None,
                typed: false,
                village,
                housenumber: number,
                no_number: none,
            });
        }
    }
    found
}

/// The name of a street without its types, folded, for comparing
/// streets whose type AllThePlaces and OSM give differently: `lui
/// traian` for `Calea lui Traian` and `Str. Calea lui Traian`, `tudor
/// vladimirescu` for `Bulevardul Tudor Vladimirescu`. `None` if
/// nothing but a type and numbers is left, since `Strada 1` and `Aleea
/// 1` are not one street.
pub(crate) fn romanian_street_core(name: &str) -> Option<String> {
    let mut words = folded_words(name);
    let types = street_types(&words);
    words.drain(..types);
    // `Grivitei Street`, as Sinsay writes it.
    if words.len() > 1 && matches!(words.last().map(String::as_str), Some("street" | "steet")) {
        words.pop();
    }
    if !words.iter().any(|w| w.chars().any(char::is_alphabetic)) {
        return None;
    }
    Some(words.join(" "))
}

/// The type of a street, folded and spelled out: `strada` for `Str.`,
/// `bulevardul` for `B-dul`. `None` if it has none.
pub(crate) fn romanian_street_type(name: &str) -> Option<&'static str> {
    romanian_street_types(name).first().copied()
}

/// The types at the start of a street's name, as [romanian_street_type]
/// spells them out: `strada` and `calea` for `Str. Calea lui Traian`.
pub(crate) fn romanian_street_types(name: &str) -> Vec<&'static str> {
    let words = folded_words(name);
    let n = street_types(&words);
    let mut types = Vec::new();
    let mut i = 0;
    while i < n {
        // `B-dul`
        if words[i] == "b"
            || (words[i] == "bd"
                && matches!(words.get(i + 1).map(String::as_str), Some("dul" | "ul")))
        {
            types.push("bulevardul");
            i += 2;
            continue;
        }
        if words[i] == "p" && words.get(i + 1).is_some_and(|w| w == "ta") {
            types.push("piata");
            i += 2;
            continue;
        }
        if let Some(t) = full_type(&words[i]) {
            types.push(t);
        }
        i += 1;
    }
    types
}

/// The street type that the folded `word` stands for, spelled out.
fn full_type(word: &str) -> Option<&'static str> {
    Some(match word {
        "str" | "strada" => "strada",
        "b" | "bd" | "bdul" | "bld" | "blv" | "blvd" | "bul" | "bulev" | "bulevard"
        | "bulevardul" | "bv" => "bulevardul",
        "cal" | "calea" => "calea",
        "sos" | "sosea" | "soseaua" => "soseaua",
        "al" | "alea" | "alee" | "aleea" => "aleea",
        "int" | "intr" | "intrarea" => "intrarea",
        "p" | "pta" | "piata" => "piata",
        "spl" | "splai" | "splaiul" => "splaiul",
        "drum" | "drumul" => "drumul",
        "fundatura" => "fundatura",
        "fundac" | "fundacul" => "fundacul",
        "pasaj" | "pasajul" => "pasajul",
        "piateta" => "piateta",
        "stradela" => "stradela",
        "ulita" => "ulita",
        _ => return None,
    })
}

/// `housenumber` as OSM Romania writes it, without spaces: `47A` for
/// `47 A`, `9bis` for `9 bis`, `60-64` for `60 - 64`. Of OSM's house
/// numbers in Romania (geo2day, 2026-12-30), 105,036 have a letter
/// right after the number and 589 after a space, 1,906 have `bis`
/// right after it and 220 after a space, and 8,589 have a range
/// without spaces and 88 with.
pub(crate) fn romanian_house_number(housenumber: &str) -> String {
    let mut out = String::with_capacity(housenumber.len());
    for word in housenumber.split_whitespace() {
        out.push_str(word);
    }
    out.replace('–', "-")
}

#[cfg(test)]
mod tests {
    use super::*;

    type Fields<'a> = (Option<&'a str>, bool, Option<&'a str>, Option<&'a str>);

    /// The street, whether it has a type, the village and the house
    /// number of each way that [split_romanian] splits `l`.
    fn all(l: &str) -> Vec<Fields<'_>> {
        split_romanian(l)
            .iter()
            .map(|r| (r.street, r.typed, r.village, r.housenumber))
            .collect()
    }

    fn first(l: &str) -> Option<(Option<&str>, Option<&str>, Option<&str>)> {
        split_romanian(l)
            .first()
            .map(|r| (r.street, r.housenumber, r.no_number))
    }

    #[test]
    fn test_split_romanian() {
        assert_eq!(
            first("Str. Henri Ford, Nr. 29"),
            Some((Some("Str. Henri Ford"), Some("29"), None))
        );
        assert_eq!(
            first("Str. 9 Mai, Nr. 25, Parter"),
            Some((Some("Str. 9 Mai"), Some("25"), None))
        );
        assert_eq!(
            first("Bd. 1 Decembrie 1918, Nr. 56"),
            Some((Some("Bd. 1 Decembrie 1918"), Some("56"), None))
        );
        assert_eq!(
            first("Bd. 21 Decembrie 1989 75, Cluj-Napoca, Jud. Cluj"),
            Some((Some("Bd. 21 Decembrie 1989"), Some("75"), None))
        );
        assert_eq!(
            first("Bld. 1 Decembrie 1918 47 A"),
            Some((Some("Bld. 1 Decembrie 1918"), Some("47 A"), None))
        );
        assert_eq!(
            first("Str. Scolii FN"),
            Some((Some("Str. Scolii"), None, Some("FN")))
        );
        assert_eq!(
            first("Calea Turzii f.n."),
            Some((Some("Calea Turzii"), None, Some("f.n.")))
        );
        assert_eq!(
            first("STR. BARAJULUI, NR. F.N."),
            Some((Some("STR. BARAJULUI"), None, Some("F.N.")))
        );
        assert_eq!(
            first("Str. Gradinarilor, Bl. R1, Sc. A, Ap.2"),
            Some((Some("Str. Gradinarilor"), None, None))
        );
        assert_eq!(
            first("Str. Libertatii Bl. L7, Parter"),
            Some((Some("Str. Libertatii"), None, None))
        );
        assert_eq!(
            first("Str.Ghermanesti nr.56"),
            Some((Some("Str.Ghermanesti"), Some("56"), None))
        );
        assert_eq!(
            first("Str. Calea lui Traian 82, Ramnicul Valcea, Jud. Valcea"),
            Some((Some("Str. Calea lui Traian"), Some("82"), None))
        );
        assert_eq!(
            first("Str. Nicolae Balcescu, 60 - 64"),
            Some((Some("Str. Nicolae Balcescu"), Some("60 - 64"), None))
        );
        assert_eq!(
            first("Bulevardul Republicii, Nr. 1B - 1C"),
            Some((Some("Bulevardul Republicii"), Some("1B - 1C"), None))
        );
        assert_eq!(
            first("Str. Europa nr. 9 BIS, Corp K"),
            Some((Some("Str. Europa"), Some("9 BIS"), None))
        );
        assert_eq!(
            first("Calea Giulesti nr.39/Pod Grant, sect.6, Bucuresti"),
            Some((Some("Calea Giulesti"), Some("39"), None))
        );
        assert_eq!(
            first("Muncii Nr. 1 -15- Complex Comercial Auchan"),
            Some((Some("Muncii"), Some("1 -15"), None))
        );
        assert_eq!(
            first("Strada Diamantului nr. 172–176, Bragadiru"),
            Some((Some("Strada Diamantului"), Some("172–176"), None))
        );
        assert_eq!(
            first("Splaiul Independentei, nr. 210- 210B, Bucuresti"),
            Some((Some("Splaiul Independentei"), Some("210- 210B"), None))
        );
        assert_eq!(
            first("Str. Mihai Eminescu, Nr. 2 A-B"),
            Some((Some("Str. Mihai Eminescu"), Some("2 A-B"), None))
        );
        assert_eq!(
            first("Str. Alexandru Podoleanu Nr.1B( Parcare Profi)"),
            Some((Some("Str. Alexandru Podoleanu"), Some("1B"), None))
        );
        assert_eq!(
            first("București, Bucureşti, Str. Pucheni, 42."),
            Some((Some("Str. Pucheni"), Some("42"), None))
        );
        assert_eq!(
            first("nr. 140/B, Calea Șagului, Timișoara"),
            Some((Some("Calea Șagului"), Some("140/B"), None))
        );
        assert_eq!(
            first("Str Unirii, Complex B1, Nr. 48"),
            Some((Some("Str Unirii"), Some("48"), None))
        );
        assert_eq!(
            first("Str. Libertatii, Bl. E2 - E3, Moinesti"),
            Some((Some("Str. Libertatii"), None, None))
        );
        assert_eq!(first("Sos. Bucuresti Constanta, Km 110"), None);
        assert_eq!(first("Calea Torontalului, DN6, km5+600, Timișoara"), None);
        assert_eq!(
            first("Str. Racoteanu, 213"),
            Some((Some("Str. Racoteanu"), Some("213"), None))
        );
        assert_eq!(
            first("B-dul. 22 Decembrie, nr. 2D"),
            Some((Some("B-dul. 22 Decembrie"), Some("2D"), None))
        );
        assert_eq!(
            first("Strada Tudor Vladimirescu, numarul 1a 110046 Pitesti"),
            Some((Some("Strada Tudor Vladimirescu"), Some("1a"), None))
        );
        assert_eq!(
            first("Sos. Oltenitei, Nr. 208 ( Parcare demisol )"),
            Some((Some("Sos. Oltenitei"), Some("208"), None))
        );
        assert_eq!(
            first(
                "Brăila, Comuna Roșiori, Sat Roșiori, Str. Trandafirului, n.r 46, județul Brăila"
            ),
            Some((Some("Str. Trandafirului"), Some("46"), None))
        );
        assert_eq!(
            first("Plenita, STR VALEA MARE NR 37, Nr. 0, Cod postal. 600349"),
            Some((Some("STR VALEA MARE"), Some("37"), None))
        );
        // Untyped: the parts with a number after a name.
        assert_eq!(
            first("Moisei, Principala 397, Nr., Cod postal. 437195"),
            Some((Some("Principala"), Some("397"), None))
        );
        assert_eq!(
            first("Aurel Vlaicu nr 218"),
            Some((Some("Aurel Vlaicu"), Some("218"), None))
        );
        assert_eq!(
            first("Iuliu Maniu, nr 101"),
            Some((Some("Iuliu Maniu"), Some("101"), None))
        );
        assert_eq!(
            first("121a, Strada Mihai Viteazu"),
            Some((Some("Strada Mihai Viteazu"), Some("121a"), None))
        );
        assert_eq!(first("Sector 3, Bucuresti"), None);
        assert_eq!(first("Vergului"), None);
        assert_eq!(first("ул. Коралилор"), None);
        // A village and its number.
        assert_eq!(
            all("Covasna, Sat Sânzieni, nr.637, Comuna Sânzieni"),
            [(None, false, Some("Sânzieni"), Some("637"))]
        );
        assert_eq!(
            all("SAT PETEA 9A"),
            [(None, false, Some("PETEA"), Some("9A"))]
        );
        assert_eq!(
            all("Teleorman, Sat Beiu, Str. Vasile Racotta, nr. 2, Comuna Ştorobăneasa"),
            [(Some("Str. Vasile Racotta"), true, Some("Beiu"), Some("2"))]
        );
        // Only the parts with a number after a name.
        assert_eq!(
            all("Moisei, Principala 397, Nr., Cod postal. 437195"),
            [(Some("Principala"), false, None, Some("397"))]
        );
    }

    #[test]
    fn test_romanian_street_core() {
        let core = |s| romanian_street_core(s);
        assert_eq!(core("Str. Calea lui Traian").as_deref(), Some("lui traian"));
        assert_eq!(core("Calea lui Traian").as_deref(), Some("lui traian"));
        assert_eq!(core("B-dul. 22 Decembrie").as_deref(), Some("22 decembrie"));
        assert_eq!(
            core("Bulevardul 22 Decembrie").as_deref(),
            Some("22 decembrie")
        );
        assert_eq!(core("Șoseaua Bucureşti").as_deref(), Some("bucuresti"));
        assert_eq!(core("Grivitei Steet").as_deref(), Some("grivitei"));
        assert_eq!(core("Strada 1"), None);
        assert_eq!(core("Calea"), Some("calea".to_string()));
    }

    #[test]
    fn test_romanian_house_number() {
        assert_eq!(romanian_house_number("47 A"), "47A");
        assert_eq!(
            romanian_street_types("Str. Calea lui Traian"),
            ["strada", "calea"]
        );
        assert_eq!(romanian_street_types("B-dul. 22 Decembrie"), ["bulevardul"]);
        assert_eq!(romanian_street_types("Aurel Vlaicu"), Vec::<&str>::new());
        assert_eq!(romanian_house_number("39-41"), "39-41");
        assert_eq!(romanian_house_number("60 - 64"), "60-64");
        assert_eq!(romanian_house_number("9 BIS"), "9BIS");
        assert_eq!(romanian_house_number("172–176"), "172-176");
        assert_eq!(romanian_house_number("210- 210B"), "210-210B");
    }
}
