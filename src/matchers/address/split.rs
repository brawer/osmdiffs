//! Splits a one-line address, such as AllThePlaces gives in
//! `addr:street_address` or `addr:full`, into street and house number.
//! Stage 1 of
//! [brawer/osmdiffs#1158](https://github.com/brawer/osmdiffs/issues/1158);
//! the reasoning and measurements are in
//! `docs/notes/2026-12-08-address-splitting.md`.

use super::Crossing;
use super::text::words_at;

/// What [split_street_address] makes of a one-line address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SplitAddress<'a> {
    /// The line names a street and a house number, as written in the
    /// line: `Hauptstr.` and `5`, `Via Roma` and `3-5`, `Main St` and
    /// `12B`. Neither is normalized yet.
    Street {
        street: &'a str,
        housenumber: &'a str,
    },
    /// The line names a road and a kilometre along it, instead of a
    /// house number: `SS 16 KM 309+314` gives `SS 16` and `309+314`, as
    /// written in the line; see [super::milestone]. `no_number` tells
    /// whether the line says it has no house number, as `SNC` does here.
    Milestone {
        road: &'a str,
        km: &'a str,
        no_number: bool,
        /// The house number after the kilometre, as Russian lines
        /// give it: `1` in `МКАД, 106-й километр, 1`.
        housenumber: Option<&'a str>,
        /// The cross street, as written: `ACCESO A DERQUI` in `RUTA 8
        /// KM 50 ESQ. ACCESO A DERQUI`; see
        /// [super::milestone::milestone_corner].
        cross: Option<&'a str>,
    },
    /// The line names a street corner, with or without a house number:
    /// `Cnr Logan & Charles De Gaulle Crescent`, `NIEVES RAVELO 15 ESQ
    /// CUPIDO`, `YALE ST AND W 26TH ST`; see [super::corner].
    Crossing(Crossing<'a>),
    /// The line names a block in a Bulgarian housing estate, which
    /// has no street: `ж.к. Люлин 4, бл. 417` gives `ж.к. Люлин 4` and
    /// `417`, as written; see [super::cyrillic::split_estate_block].
    Block { estate: &'a str, block: &'a str },
    /// The line names a block on a street in Bulgaria, without a house
    /// number: `ул. Петко Каравелов, бл.20` gives `ул. Петко Каравелов`
    /// and `бл.20`, as written; see
    /// [super::cyrillic::split_street_block].
    StreetBlock { street: &'a str, block: &'a str },
    /// The line names a microdistrict or quarter and a house number,
    /// but no street: `Алматы, Микрорайон Коктем-2 19` gives
    /// `Микрорайон Коктем-2` and `19`, as written; see
    /// [super::microdistrict].
    Microdistrict {
        microdistrict: &'a str,
        housenumber: &'a str,
    },
    /// The line names a village and a house number, but no street, as
    /// villages in Russia number their houses: `деревня Мотяково,
    /// Деревня Мотяково 6а` gives `Деревня Мотяково` and `6а`, as
    /// written; see [super::cyrillic::split_village_number].
    Place {
        place: &'a str,
        housenumber: &'a str,
    },
    /// The line names a street and says it has no house number:
    /// `RUA MARECHAL DEODORO DA FONSECA, SN` gives `RUA MARECHAL
    /// DEODORO DA FONSECA`, as written; see [super::nonumber].
    NoNumber(super::nonumber::NoNumber<'a>),
    /// The line names a street but no house number, and doesn't say
    /// that it has none: `Cumhuriyet Mh. Karlıdere Cd.` gives
    /// `Karlıdere Cd.`, as written. Only Turkish lines give this so
    /// far; see [super::turkish::split_turkish_street].
    StreetOnly { street: &'a str },
    /// The line gives a Hungarian cadastral parcel number instead of a
    /// house number, with or without a street: `Rákóczi út hrsz 483.`
    /// gives `Rákóczi út` and `483`, as written; see [super::parcel].
    Parcel(super::parcel::Parcel<'a>),
    /// The line names a street corner, but its streets couldn't be
    /// told apart, as in `calle 76 49C esquina`. We suggest nothing for
    /// these; see `docs/notes/2026-12-08-address-splitting.md`.
    Corner,
    /// No street and house number could be found, as in `The Mall`,
    /// `Shop 27 Ipswich Riverlink Shopping Centre` or a Japanese block
    /// address.
    Unsplit,
}

/// Splits a one-line address, such as AllThePlaces gives in
/// `addr:street_address` or `addr:full`, into street and house number,
/// for suggesting `addr:street` and `addr:housenumber`
/// ([brawer/osmdiffs#1158](https://github.com/brawer/osmdiffs/issues/1158)).
///
/// Simple rules, after the Python prototype that found the house number
/// 91–99% of the time in the regions we measured, as well as
/// libpostal's parser did:
///
/// - The number comes first (`123 Main St`, `12 bis rue X`, `45-47
///   High Street`) or last (`Hauptstr. 5`, `Ruhlebener Str. 1 a`,
///   `ul. Długa 12/3`, `Via Roma n. 6`).
/// - The line is cut at commas. A number on its own after the street
///   (`Via Roma, 6`, `Av. Paulista, 1000 - Bela Vista`) or before it
///   (`439, avenue Jean Jaurès`, `No. 12, Jalan Ampang`) goes with it.
///   Otherwise the first part that splits wins, so postcode and city
///   (`Bahnhofstrasse 1, 8001 Zürich`) and units (`Suite 100, 123 Main
///   St`) are skipped.
/// - Units and floors before or after the address are dropped (`Unit
///   5`, `Ste 100`, `#5`, `lok. U1`, `Level 2`, `Manzana 054`), and so
///   are notes in brackets (`[CLOSED] …`, `… (in de Bijenkorf)`).
/// - Numbers that aren't house numbers are left alone: road numbers
///   (`Highway 101`, `S.s. 7 Appia Km 236`), post boxes, and streets
///   named after dates (`25 de Mayo`, `3 Maja`, `4 Novembre`).
/// - Street corners (`Cnr A & B`, `A esq. B`, `A cor. B`, `A corner B`,
///   `A @ B`) give [SplitAddress::Crossing], even when a house number
///   is there too, so that the second street is never taken for the
///   first. Lines that split no other way and join two streets (`A
///   and B`, `A y B`, `A / B`) give it as well.
///
/// Lines in Chinese, Japanese, Korean or Thai script are left
/// [SplitAddress::Unsplit]: their addresses work differently.
///
/// A street without a house number (`Calle Mayor S/N`) gives
/// [SplitAddress::NoNumber].
///
/// A village and a house number without a street (`деревня Мотяково,
/// Деревня Мотяково 6а`) gives [SplitAddress::Place].
///
/// A road and kilometre (`SS 16 KM 309+314`, `М2 (70 км, слева)`)
/// gives [SplitAddress::Milestone]. Turkish lines (`Kiremitli Mah. Atatürk
/// Cad. No:12`) and lines in
/// Cyrillic script (`г. Москва, Варшавское шоссе, д. 87`) have rules of
/// their own, in [super::turkish] and [super::cyrillic].
///
/// The result is only a guess of how the line divides. A later stage
/// of the plan confirms the street against the names of nearby OSM
/// streets, and takes OSM's spelling, so a city or a mall name taken
/// for a street finds no match there.
pub(crate) fn split_street_address(line: &str) -> SplitAddress<'_> {
    let mut line = line.trim();
    // Notes such as `[CLOSED]` or `[OPEN, ATM available]`.
    while let Some(rest) = line.strip_prefix('[')
        && let Some(end) = rest.find(']')
    {
        line = rest[end + 1..].trim_start();
    }
    if line.chars().any(is_unsupported_script) {
        return SplitAddress::Unsplit;
    }
    // `Jamatie 1 -`, as Toyota writes its dealers in Finland.
    if let Some(rest) = line.strip_suffix(['-', '–'])
        && rest.ends_with(char::is_whitespace)
    {
        line = rest.trim_end();
    }
    // `UL. ZIEMOWITA 75 .`, as Żabka writes many of its addresses in
    // Poland.
    if let Some(rest) = line.strip_suffix('.')
        && rest.ends_with(char::is_whitespace)
    {
        line = rest.trim_end();
    }
    // `SS 16 KM 309+314`, `N-630, Km 177`; see [super::milestone].
    if let Some((road, km)) = super::milestone::split_milestone(line) {
        return SplitAddress::Milestone {
            road,
            km,
            no_number: super::nonumber::says_no_number(line),
            housenumber: super::milestone::milestone_house_number(line, road, km),
            cross: super::milestone::milestone_corner(line, road),
        };
    }
    // `Rákóczi út hrsz 483.`; see [super::parcel]. A house number
    // before the parcel number wins, since OSM Hungary leaves the
    // parcel number out then: `Promontor utca 95. 222633 hrsz.`
    if let Some(parcel) = super::parcel::split_parcel(line) {
        // Only a house number at the end, so that neither a district
        // (`08 Teleki László tér 1429 hrsz.`) nor a postcode counts.
        if let Some(part) = parcel.street
            && let Some((street, housenumber)) = split_segments(part)
            && part.trim_end_matches('.').ends_with(housenumber)
        {
            return SplitAddress::Street {
                street,
                housenumber,
            };
        }
        return SplitAddress::Parcel(parcel);
    }
    // `Kiremitli Mah. Atatürk Cad. No:12-D`; see [super::turkish].
    if let Some((street, housenumber)) = super::turkish::split_turkish(line) {
        return SplitAddress::Street {
            street,
            housenumber,
        };
    }
    // `Cumhuriyet Mh. Karlıdere Cd.`; see [super::turkish].
    if let Some(street) = super::turkish::split_turkish_street(line) {
        return SplitAddress::StreetOnly { street };
    }
    // `Алматы, Микрорайон Коктем-2 19`; see [super::microdistrict].
    if let Some((microdistrict, housenumber)) = super::microdistrict::split_microdistrict(line) {
        return SplitAddress::Microdistrict {
            microdistrict,
            housenumber,
        };
    }
    // `г. Москва, Варшавское шоссе, д. 87`; see [super::cyrillic].
    if let Some((street, housenumber)) = super::cyrillic::split_cyrillic(line) {
        return SplitAddress::Street {
            street,
            housenumber,
        };
    }
    // `ж.к. Люлин 4, бл. 417`; see [super::cyrillic].
    if let Some((estate, block)) = super::cyrillic::split_estate_block(line) {
        return SplitAddress::Block { estate, block };
    }
    // `ул. Петко Каравелов, бл.20`; see [super::cyrillic].
    if let Some((street, block)) = super::cyrillic::split_street_block(line) {
        return SplitAddress::StreetBlock { street, block };
    }
    // `деревня Мотяково, Деревня Мотяково 6а`; see [super::cyrillic].
    if let Some((place, housenumber)) = super::cyrillic::split_village_number(line) {
        return SplitAddress::Place { place, housenumber };
    }
    // `96. LAVRIOU Ave.`, `107-109. MAIANDROU STR.`, as BP writes its
    // Greek stations.
    if let Some((street, housenumber)) = split_dotted_number_first(line) {
        return SplitAddress::Street {
            street,
            housenumber,
        };
    }
    let no_number = super::nonumber::says_no_number(line);
    if is_corner(line) {
        return match super::corner::split_corner(line) {
            Some(crossing) => SplitAddress::Crossing(Crossing {
                no_number,
                ..crossing
            }),
            None => SplitAddress::Corner,
        };
    }
    // `RUA MARECHAL DEODORO DA FONSECA, SN`; see [super::nonumber].
    if no_number && let Some(parts) = super::nonumber::split_no_number(line) {
        return SplitAddress::NoNumber(parts);
    }
    match split_segments(line).or_else(|| split_glued(line)) {
        Some((street, housenumber)) => SplitAddress::Street {
            street,
            housenumber,
        },
        // `YALE ST AND W 26TH ST`; see [super::corner].
        None => match super::corner::split_two_streets(line) {
            Some(crossing) => SplitAddress::Crossing(Crossing {
                no_number,
                ..crossing
            }),
            None => SplitAddress::Unsplit,
        },
    }
}

/// A house number with a dot, then a street with an English street type
/// and no digits: `96. LAVRIOU Ave.` gives `LAVRIOU Ave.` and `96`. The
/// type must be there, so that `1. Mai Str.` is the only kind of
/// date that could pass, and it has no house number anyway. A French
/// street type in front does too, as Caisse d'Epargne writes `27.
/// AVENUE DU MARECHAL FOCH` and `98. AVENUE DU 18 JUIN 1940`; then the
/// street may have digits, and ends at a comma.
fn split_dotted_number_first(line: &str) -> Option<(&str, &str)> {
    let n = house_number_len(line, false);
    if n == 0 || line.as_bytes().get(n) != Some(&b'.') {
        return None;
    }
    let street = line[n + 1..].trim();
    if street
        .split_whitespace()
        .next()
        .is_some_and(|w| w.len() > 2 && super::french::is_street_type(w))
    {
        let street = street.split(',').next().unwrap_or(street).trim_end();
        return (street.split_whitespace().count() >= 2).then_some((street, &line[..n]));
    }
    let last = street.split_whitespace().last()?.trim_end_matches('.');
    let typed = ["ave", "avenue", "rd", "road", "st", "str", "street"]
        .iter()
        .any(|t| last.eq_ignore_ascii_case(t));
    (typed && street.split_whitespace().count() >= 2 && !has_digit(street))
        .then_some((street, &line[..n]))
}

/// Words that start a unit, floor, lot or block, before its number:
/// `Suite 100`, `lok. U1`, `Manzana 054`. Lowercase, without a trailing dot.
const UNIT_WORDS: &[&str] = &[
    "apartment",
    "apt",
    "bldg",
    "blk",
    "block",
    "box",
    "building",
    "fl",
    "flat",
    "floor",
    "int",
    "level",
    "lj",
    "local",
    "locales",
    "loja",
    "lok",
    "lokal",
    "lot",
    "lote",
    "lvl",
    "manzana",
    "mz",
    "mza",
    "parcela",
    "piso",
    "purok",
    "qd",
    "quadra",
    "rm",
    "room",
    "sala",
    "sh",
    "shop",
    "shops",
    "space",
    "spc",
    "ste",
    "store",
    "suite",
    "unit",
];

/// Words before a number that make it something other than a house
/// number: `Highway 101`, `Ruta 9 Km 45`, `P.O. Box 12`. Lowercase,
/// without a trailing dot.
const NOT_HOUSE_NUMBER_WORDS: &[&str] = &[
    "autoroute",
    // Hungarian, before a cadastral parcel number: `Rákóczi út hrsz
    // 483.`
    "helyrajzi",
    "highway",
    "hrsz",
    "hwy",
    "interstate",
    "km",
    "postfach",
    "route",
    "rodovia",
    "rt",
    "rte",
    "ruta",
];

/// Months in Polish (in the genitive), Italian and French, for streets
/// named after a date, such as `3 Maja`, `4 Novembre` or `8 Mai 1945`.
/// Lowercase. Spanish and Portuguese ones go with `de`.
const MONTHS: &[&str] = &[
    "stycznia",
    "lutego",
    "marca",
    "kwietnia",
    "maja",
    "czerwca",
    "lipca",
    "sierpnia",
    "września",
    "października",
    "listopada",
    "grudnia",
    "gennaio",
    "febbraio",
    "marzo",
    "aprile",
    "maggio",
    "giugno",
    "luglio",
    "agosto",
    "settembre",
    "ottobre",
    "novembre",
    "dicembre",
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "décembre",
];

/// Months in Hungarian, for streets named after a date, such as
/// `Március 15.` or `Október 23.` A Hungarian ordinal ends in a dot,
/// as a Hungarian house number does, so `Május 1.` gives no house
/// number. Lowercase.
const HUNGARIAN_MONTHS: &[&str] = &[
    "január",
    "február",
    "március",
    "április",
    "május",
    "június",
    "július",
    "augusztus",
    "szeptember",
    "október",
    "november",
    "december",
];

/// Hungarian words for a building, staircase, floor, door or shop,
/// which follow a house number: `Andrássy út 18. A épület fszt.`,
/// `Ferenc krt. 38. fszt. 4.`. Lowercase, without a trailing dot.
const HUNGARIAN_UNIT_WORDS: &[&str] = &[
    "ajtó",
    "em",
    "emelet",
    "ép",
    "épület",
    "földszint",
    "fsz",
    "fszt",
    "lh",
    "lph",
    "lépcsőház",
    "üzlet",
    "üzlethelyiség",
];

/// Hungarian street types that addresses may write with the house
/// number joined to them: `Határ út30`. Lowercase. A type that ends in
/// a dot, as `u.82/A`, needs no list; see [number_last].
const HUNGARIAN_STREET_TYPES: &[&str] = &[
    "fasor", "krt", "köz", "körút", "sor", "sétány", "tér", "ut", "utca", "út",
];

/// Words between a street and its house number: `Via Roma n. 6`,
/// `Rua X nº 12`. Lowercase.
pub(super) const NUMBER_SIGNS: &[&str] = &[
    "n", "n.", "n°", "nº", "no", "no.", "nr", "nr.", "nro", "nro.", "num", "num.", "núm", "núm.",
];

/// True for characters of scripts whose addresses don't name a
/// street and house number in this way: Chinese, Japanese, Korean and
/// Thai, including full-width forms.
fn is_unsupported_script(c: char) -> bool {
    matches!(c,
        '\u{0E00}'..='\u{0E7F}' // Thai
        | '\u{1100}'..='\u{11FF}' // Hangul Jamo
        | '\u{3040}'..='\u{30FF}' // Hiragana, Katakana
        | '\u{3400}'..='\u{4DBF}' // CJK Extension A
        | '\u{4E00}'..='\u{9FFF}' // CJK
        | '\u{AC00}'..='\u{D7AF}' // Hangul
        | '\u{FF00}'..='\u{FFEF}' // full-width forms
    )
}

/// Whether `line` names a street corner: `Cnr Logan & Charles De
/// Gaulle Crescent` (South Africa, Australia), `BELGRANO ESQ.
/// SARMIENTO`, `PSI esquina Miguel Angel de Quevedo 5` (Latin America,
/// Spain), `45 Polaris cor. Badajos St.`, `Shaw Boulevard corner Torres
/// Street` (Philippines), `99 Smithe Street @ Beatty` (Canada). A
/// word is followed only by the words of its own part, so `Corner` at
/// the end of a part names a place, as in `Shop 53, Kyalami Corner,
/// Chestnut Road`.
fn is_corner(line: &str) -> bool {
    let mut first = true;
    line.split([',', ';', '(', ')']).any(|part| {
        let words: Vec<&str> = part.split_whitespace().collect();
        let found = words.iter().enumerate().any(|(i, word)| {
            super::corner::is_corner_word(word, words.get(i + 1).copied(), first && i == 0)
        });
        first &= words.is_empty();
        found
    })
}

fn has_letter(s: &str) -> bool {
    s.chars().any(char::is_alphabetic)
}

/// True if `s` has a word of two or more letters, unlike `R.` or `B`.
fn has_word(s: &str) -> bool {
    s.split(|c: char| !c.is_alphabetic())
        .any(|w| w.chars().nth(1).is_some())
}

fn has_digit(s: &str) -> bool {
    s.bytes().any(|b| b.is_ascii_digit())
}

/// True if `s` ends at `pos`, or continues there with a character that
/// isn't a letter or digit.
fn ends_word(s: &str, pos: usize) -> bool {
    s[pos..].chars().next().is_none_or(|c| !c.is_alphanumeric())
}

/// The length in bytes of the letter at `at` in `s`, a Latin one or,
/// as Greek house numbers have them (`76Α`, `31β`), a Greek one. Not
/// `ο` or `η`, which make a Greek ordinal: `10ο χλμ.` (10th km),
/// `25η Μαρτίου`.
fn letter_len(s: &str, at: usize) -> Option<usize> {
    let c = s.get(at..)?.chars().next()?;
    let greek = c.is_alphabetic()
        && ('\u{0370}'..='\u{03ff}').contains(&c)
        && !matches!(c, 'ο' | 'Ο' | 'ό' | 'η' | 'ή');
    (c.is_ascii_alphabetic() || greek).then(|| c.len_utf8())
}

/// The length in bytes of the house number at the start of `s`, or 0
/// if there is none. A house number is digits, then optionally a
/// letter (`12a`, or Greek `12α`) or `bis`, `ter` or `quater` (`12 bis`, `12bis`),
/// then optionally `-`, `/` or `–` and digits with an optional letter,
/// or a single letter (`3-5`, `12/3`, `349-B`, `6/A`). If
/// `spaced_letter`, the letter may also stand apart, as the last word
/// of `s` or before a space (`1 a`); otherwise `12 A Street` would
/// lose its `A`.
fn house_number_len(s: &str, spaced_letter: bool) -> usize {
    let b = s.as_bytes();
    let digits = |from: usize| b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    // The length of a single letter at `at`, if it ends a word.
    let single_letter = |at: usize| letter_len(s, at).filter(|n| ends_word(s, at + n));
    let mut pos = digits(0);
    if pos == 0 {
        return 0;
    }
    let suffix = |at: usize| {
        ["quater", "bis", "ter"].iter().find_map(|w| {
            let end = at + w.len();
            (s.get(at..end).is_some_and(|t| t.eq_ignore_ascii_case(w)) && ends_word(s, end))
                .then_some(end)
        })
    };
    if let Some(end) = suffix(pos).or_else(|| {
        (b.get(pos) == Some(&b' '))
            .then(|| suffix(pos + 1))
            .flatten()
    }) {
        pos = end;
    } else if let Some(n) = single_letter(pos) {
        pos += n;
    } else if spaced_letter
        && b.get(pos) == Some(&b' ')
        && let Some(n) = letter_len(s, pos + 1)
        && (pos + 1 + n == b.len() || matches!(b[pos + 1 + n], b' ' | b'-'))
    {
        pos += 1 + n;
    }
    // A range or second part: `3-5`, `3 - 5`, `12/3`, `349-B`, `3–5`,
    // `5+7`.
    let mut i = pos + b[pos..].iter().take_while(|&&c| c == b' ').count();
    let dash = ["-", "/", "–", "+"]
        .iter()
        .find(|d| s[i..].starts_with(**d));
    if let Some(dash) = dash {
        i += dash.len();
        i += b[i..].iter().take_while(|&&c| c == b' ').count();
        let n = digits(i);
        if n > 0 {
            let mut end = i + n;
            if let Some(l) = single_letter(end) {
                end += l;
            }
            if ends_word(s, end) {
                pos = end;
            }
        } else if let Some(end) = suffix(i) {
            pos = end;
        } else if let Some(l) = single_letter(i) {
            pos = i + l;
        }
    }
    if ends_word(s, pos) { pos } else { 0 }
}

/// `seg` if it is a house number alone, optionally after a number sign
/// (`6`, `6/A`, `No. 12`, `nº 6`), as the house number.
fn number_alone(seg: &str) -> Option<&str> {
    let mut s = seg.trim();
    let lower = s.to_lowercase();
    // The longest sign that matches, so `nr.` wins over `n`.
    let sign = NUMBER_SIGNS
        .iter()
        .filter(|sign| lower.starts_with(**sign))
        .max_by_key(|sign| sign.len());
    if let Some(sign) = sign
        && let Some(rest) = s.get(sign.len()..).map(str::trim_start)
        && rest.starts_with(|c: char| c.is_ascii_digit())
    {
        s = rest;
    }
    // `89.`, as Hungary writes it.
    if let Some(body) = s.strip_suffix('.')
        && body.ends_with(|c: char| c.is_ascii_alphanumeric())
    {
        s = body;
    }
    (house_number_len(s, true) == s.len() && !s.is_empty()).then_some(s)
}

/// If `s` starts with a unit or floor and its number (`Suite 100`,
/// `#5`, `# 5`, `Unit B`), the byte offset where that ends.
fn unit_end(s: &str) -> Option<usize> {
    let is_unit_number =
        |t: &str| has_digit(t) || (t.chars().count() == 1 && t.chars().all(char::is_alphabetic));
    let mut words = words_at(s);
    let (_, first) = words.next()?;
    if let Some(number) = first.strip_prefix('#')
        && !number.is_empty()
    {
        return is_unit_number(number).then_some(first.len());
    }
    // `lok.65`, the Polish *lokal* with its number glued to it.
    if let Some(number) = first
        .get(..4)
        .filter(|w| w.eq_ignore_ascii_case("lok."))
        .map(|_| &first[4..])
        && !number.is_empty()
    {
        return is_unit_number(number).then_some(first.len());
    }
    let word = first.trim_end_matches('.').to_lowercase();
    if first != "#" && !UNIT_WORDS.contains(&word.as_str()) {
        return None;
    }
    let (mut at, mut number) = words.next()?;
    // `lok. użytk. 1`, `lok. uż. 1`: a *lokal użytkowy*, a commercial
    // unit, in Poland.
    if matches!(word.as_str(), "lok" | "lokal")
        && POLISH_UNIT_KINDS.contains(&number.trim_end_matches('.').to_lowercase().as_str())
    {
        (at, number) = words.next()?;
    }
    is_unit_number(number).then_some(at + number.len())
}

/// Where the word of a Polish unit starts in `s`, after its first
/// word: `lok.`, or `lok` or `lokal` before a number, as in `UL.
/// STAROWIEJSKA 93 LOK 2 I` and `UL. TRAMWAJOWA 7 LOK. U.`, where the
/// unit's number follows, but not the `Lok` of `Sushant Lok Phase 1`
/// in India or the `Lokal` of `V Central Lokal Mall`.
fn polish_unit_at(s: &str) -> Option<usize> {
    let words: Vec<(usize, &str)> = words_at(s).collect();
    words.iter().enumerate().skip(1).find_map(|(i, &(at, w))| {
        let w = w.to_lowercase();
        let next_digit = words.get(i + 1).is_some_and(|(_, n)| has_digit(n));
        (w.starts_with("lok.") || (matches!(w.as_str(), "lok" | "lokal") && next_digit))
            .then_some(at)
    })
}

/// Whether `s` has the word of a Polish unit; see [polish_unit_at].
fn has_polish_unit(s: &str) -> bool {
    polish_unit_at(s).is_some()
}

/// Words after the Polish `lok.` (*lokal*) that say what kind of unit
/// it is, before its number: `lok. użytk. 1`, `lok. uż. 1`, `lok.
/// usł. 2`. Lowercase, without a trailing dot.
const POLISH_UNIT_KINDS: &[&str] = &[
    "uż",
    "użyt",
    "użytk",
    "użytkowy",
    "użytkowe",
    "usł",
    "usługowy",
    "usługowe",
];

/// `s` without units and floors at its start: `Unit 5 123 Main St`
/// becomes `123 Main St`.
fn strip_leading_unit(mut s: &str) -> &str {
    while let Some(end) = unit_end(s) {
        s = s[end..]
            .trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '-' | '/'));
    }
    s
}

/// `s` cut before the first unit or floor after its first word: `Main
/// St Ste 100` becomes `Main St`, and `ul. Długa 12 lok. U1` becomes
/// `ul. Długa 12`. A unit word needs a number after it, so `Rue Ste
/// Catherine` and `Box Hill Rd` stay as they are.
fn strip_trailing_unit(s: &str) -> &str {
    let cut = cut_unit(s);
    if has_letter(cut) { cut } else { s }
}

/// `s` cut before the first unit or floor after its first word, like
/// [strip_trailing_unit], but even if no letters are left: `4 Local
/// 1A` becomes `4`.
fn cut_unit(s: &str) -> &str {
    words_at(s)
        .skip(1)
        .find(|(at, _)| unit_end(&s[*at..]).is_some())
        .map_or(s, |(at, _)| {
            s[..at].trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '-'))
        })
}

/// Like `postcode city`, such as `8001 Zürich`, `CH-8001 Zürich` or
/// `01310-100 São Paulo`. Without a country prefix, only `true` if
/// `prev`, the part before, has no digits, and at most two words
/// follow the postcode, the last of which isn't an English street type;
/// otherwise it may be a street with a four- to six-digit house number,
/// as in `Suite 5, 1234 Main St` or `Eastwood Towne Centre, 3018 Towne
/// Centre Blvd`. If a city slips through, the street lookup in `conflate`
/// finds no street of that name.
fn is_postcode_city(seg: &str, prev: &str) -> bool {
    let b = seg.as_bytes();
    let letters = b
        .iter()
        .take(3)
        .take_while(|c| c.is_ascii_uppercase())
        .count();
    let dash = letters > 0 && b.get(letters) == Some(&b'-');
    let start = letters + usize::from(dash);
    if letters > 0 && !dash {
        return false;
    }
    let digits = b[start..].iter().take_while(|c| c.is_ascii_digit()).count();
    if !(4..=6).contains(&digits)
        || b.get(start + digits)
            .is_some_and(|c| c.is_ascii_alphanumeric())
    {
        return false;
    }
    if dash {
        return true;
    }
    let words: Vec<&str> = seg[start + digits..].split_whitespace().collect();
    let street_type = words.last().is_some_and(|w| {
        matches!(
            w.trim_end_matches('.').to_lowercase().as_str(),
            "ave"
                | "avenue"
                | "blvd"
                | "ct"
                | "dr"
                | "drive"
                | "hwy"
                | "ln"
                | "pkwy"
                | "rd"
                | "road"
                | "st"
                | "street"
                | "way"
        )
    });
    !has_digit(prev) && words.len() <= 2 && !street_type
}

/// The street and house number of a one-line address, trying its
/// comma-separated parts; see [split_street_address].
fn split_segments(line: &str) -> Option<(&str, &str)> {
    let segs: Vec<&str> = line
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let street_like = |seg: &str| has_word(seg) && !has_digit(seg) && unit_end(seg).is_none();
    // The first part that is more than a unit, as `Via Roma` in `Shop
    // 3, Via Roma, 6`. Only it and the part after it can be a street
    // and a number apart, or a postcode would pass for a house number
    // in `Voortrekker Street, Citrusdal, Western Cape, 7340`.
    let first = segs
        .iter()
        .position(|s| !strip_leading_unit(s).is_empty())?;
    // `Via Roma, 6`, `Av. Paulista, 1000 - Bela Vista`, `Av.
    // Bandeirantes, Quadra 07, N° 1979`, `Calle Ancha, 4 Local 1A`.
    // After the first part, as in `im Depot-Areal, Hügelstraße, 7`,
    // only up to three digits, since a postcode has more.
    for i in first + 1..segs.len() {
        let mut j = i;
        while j < segs.len() && strip_leading_unit(segs[j]).is_empty() {
            j += 1;
        }
        if let Some(next) = segs.get(j)
            && street_like(segs[i - 1])
            && let Some(number) = number_alone(cut_unit(before_dash(next)))
            && (i == first + 1 || number.bytes().take_while(u8::is_ascii_digit).count() <= 3)
        {
            return Some((segs[i - 1], number));
        }
    }
    // `439, avenue Jean Jaurès`, `10, Rue Albert 1er`
    if let Some(next) = segs.get(first + 1)
        && let Some(number) = number_alone(segs[first])
    {
        let street = before_dash(next);
        if has_word(street)
            && !street.starts_with(|c: char| c.is_ascii_digit())
            && unit_end(street).is_none()
        {
            return Some((street, number));
        }
    }
    for (i, seg) in segs.iter().enumerate() {
        if i > 0 && is_postcode_city(seg, segs[i - 1]) {
            continue;
        }
        if let Some(split) = split_segment(strip_leading_unit(seg)) {
            return Some(split);
        }
    }
    None
}

/// German street types that a house number may follow without a space,
/// as in `Kirchstr.4` or `KÖNIGSTRASSE46`. Lowercase.
const GLUED_STREET_TYPES: &[&str] = &[
    "str.", "str", "straße", "strasse", "gasse", "weg", "platz", "allee", "ring", "damm", "ufer",
    "chaussee",
];

/// A German street and its house number without a space between them,
/// in the first part of `line`: `Kirchstr.` and `4` for `Kirchstr.4`,
/// `Pragerstr.` and `145` for `Pragerstr.145, Wien, 1210`,
/// `KÖNIGSTRASSE` and `46` for `KÖNIGSTRASSE46`, `Schanzenstr.` and
/// `6-20` for `Schanzenstr.6-20`. Only after a street type of
/// [GLUED_STREET_TYPES], so that road numbers such as `A6` and parcels
/// such as `C89` stay whole.
fn split_glued(line: &str) -> Option<(&str, &str)> {
    let seg = line.split(',').next()?.trim();
    let mut prev = None;
    let mut at = None;
    for (i, c) in seg.char_indices() {
        if c.is_ascii_digit()
            && prev.is_some_and(|p: char| p.is_alphabetic() || p == '.' || p == '-')
            && is_glued_number(&seg[i..])
        {
            at = Some(i);
            break;
        }
        prev = Some(c);
    }
    let at = at?;
    let street = seg[..at].trim_end_matches('-');
    let lower = street.to_lowercase();
    if !GLUED_STREET_TYPES.iter().any(|t| lower.ends_with(t)) {
        return None;
    }
    Some((street, &seg[at..]))
}

/// Whether `s` is a house number that may be glued to its street: digits,
/// then maybe one letter (`94b`, `94 b`) or a range (`6-20`, `50-52`).
fn is_glued_number(s: &str) -> bool {
    let s = s.trim();
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || digits > 4 {
        return false;
    }
    let rest = s[digits..].trim_start();
    if rest.is_empty() {
        return true;
    }
    if let Some(range) = rest.strip_prefix('-') {
        let range = range.trim_start();
        let n = range.bytes().take_while(u8::is_ascii_digit).count();
        return n > 0
            && n <= 4
            && range[n..].chars().all(|c| c.is_ascii_alphabetic())
            && range[n..].len() <= 1;
    }
    rest.chars().count() == 1 && rest.chars().all(|c| c.is_alphabetic())
}

/// `seg` up to a dash between spaces that isn't part of a house number
/// range: `1000` in Brazil's `1000 - Bela Vista`, where the
/// neighbourhood follows the dash, but all of `200 - 204 Murray St`.
fn before_dash(seg: &str) -> &str {
    for (i, _) in seg.match_indices(' ') {
        let rest = &seg[i + 1..];
        if let Some(after) = rest.strip_prefix('-').or_else(|| rest.strip_prefix('–'))
            && after.starts_with(' ')
            && !after.trim_start().starts_with(|c: char| c.is_ascii_digit())
        {
            return seg[..i].trim_end();
        }
    }
    seg
}

/// The street and house number of one comma-separated part of an
/// address.
fn split_segment(seg: &str) -> Option<(&str, &str)> {
    let mut seg = seg.trim();
    // `Wagenstraat 32 (in de Bijenkorf)`
    if seg.ends_with(')')
        && let Some(open) = seg.rfind('(')
    {
        seg = seg[..open].trim_end();
    }
    if seg.is_empty() {
        return None;
    }
    // A Hungarian house number, which ends in a dot, comes last, even
    // after a Budapest district: `02 Fő utca 49.`.
    let split = if without_number_dot(seg).is_some() {
        number_last(seg).or_else(|| number_first(seg))
    } else {
        number_first(seg).or_else(|| number_last(seg))
    };
    if split.is_some() {
        return split;
    }
    // `Solothurnstrasse 10 - Herzogenbuchsee`, `Lindenhof 7 / Im
    // Lindenhof Center`
    if [" - ", " – ", " / "].iter().any(|d| seg.contains(d)) {
        return seg
            .split(" - ")
            .flat_map(|part| part.split(" – "))
            .flat_map(|part| part.split(" / "))
            .find_map(split_segment);
    }
    // `ul. Długa 12 lok. U1`
    let cut = strip_trailing_unit(seg);
    if cut.len() < seg.len() {
        return split_segment(cut);
    }
    // `Jana Kazimierza 11 lok. LU 6`, `UL. RYNEK 27 lok. niem. 1`: a
    // Polish unit whose number has a word before it.
    if let Some(at) = polish_unit_at(seg) {
        let cut = seg[..at].trim_end_matches(|c: char| c.is_whitespace() || c == ',');
        if has_letter(cut) && has_digit(cut) {
            return split_segment(cut);
        }
    }
    None
}

/// Street types that follow a numbered street, as in `69 St NW` in
/// Calgary or `100 Avenue` in Edmonton: a number before one of these
/// names the street, not a unit or a second house number. Lowercase,
/// without a trailing dot. Highways are left out, since `2813 325 HWY`
/// may be a highway's number.
const NUMBERED_STREET_TYPES: &[&str] = &[
    "av",
    "ave",
    "avenue",
    "blvd",
    "boulevard",
    "cl",
    "close",
    "cres",
    "crescent",
    "dr",
    "drive",
    "line",
    "rd",
    "road",
    "st",
    "street",
    "tr",
    "trail",
    "way",
];

/// Directions of the street grids of Utah and Idaho, as in `288 S 100
/// E`, `1375 North 400 West`. Lowercase, without a trailing dot.
const GRID_DIRECTIONS: &[&str] = &["e", "east", "n", "north", "s", "south", "w", "west"];

/// Directions after a street's type, as in `69 St NW` or `100 Avenue
/// North West`. Lowercase, without a trailing dot.
const STREET_DIRECTIONS: &[&str] = &[
    "e", "east", "n", "ne", "north", "nw", "s", "se", "south", "sw", "w", "west",
];

/// Whether `words` start with a number and a street type that ends the
/// street, but for directions: `69 St NW`, `100 Street`, `46th St`,
/// but not `1225 St Marys Rd`, where `St` is a saint, or `491 Avenue
/// 42`. A unit or a comma may follow.
fn is_numbered_street<'a>(mut words: impl Iterator<Item = &'a str>, ordinal: bool) -> bool {
    let Some(number) = words.next().map(str::to_lowercase) else {
        return false;
    };
    let digits = number.bytes().take_while(u8::is_ascii_digit).count();
    let suffix = number[digits..].trim_end_matches('.');
    if digits == 0 || !(suffix.is_empty() || ordinal && matches!(suffix, "st" | "nd" | "rd" | "th"))
    {
        return false;
    }
    let Some(kind) = words.next() else {
        return false;
    };
    if !is_one_of(kind.trim_end_matches(','), NUMBERED_STREET_TYPES) {
        return false;
    }
    if kind.ends_with(',') {
        return true;
    }
    for word in words {
        if is_one_of(word.trim_end_matches(','), STREET_DIRECTIONS) {
            if word.ends_with(',') {
                return true;
            }
            continue;
        }
        return unit_end(word).is_some()
            || UNIT_WORDS.contains(&word.trim_end_matches('.').to_lowercase().as_str());
    }
    true
}

/// Whether `word`, without a trailing dot and in any case, is one of
/// `words`.
fn is_one_of(word: &str, words: &[&str]) -> bool {
    words.contains(&word.trim_end_matches('.').to_lowercase().as_str())
}

/// Whether `street` is a street of a Utah-style grid, a direction, a
/// number and a direction, as in `S 100 E` or `West 800 South`, which
/// may have no word of two letters.
fn is_grid_street(street: &str) -> bool {
    let words: Vec<&str> = street.split_whitespace().collect();
    matches!(
        words.as_slice(),
        [from, number, to] if is_one_of(from, GRID_DIRECTIONS)
            && is_one_of(to, GRID_DIRECTIONS)
            && number.bytes().all(|b| b.is_ascii_digit())
    )
}

/// The length of a house number of the grids of Wisconsin and Upper
/// Michigan, which start with a direction: `N64W24678`, `W12742`,
/// `E21815`. At least three digits, so that a British postcode such
/// as `N1` or `E14` isn't taken for one; 0 if there is none.
fn grid_house_number_len(s: &str) -> usize {
    let b = s.as_bytes();
    let mut pos = 0;
    let mut digits = 0;
    for part in 0..2 {
        if !b.get(pos).is_some_and(|c| b"NSEW".contains(c)) {
            if part == 0 {
                return 0;
            }
            break;
        }
        let n = b[pos + 1..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        if n == 0 {
            if part == 0 {
                return 0;
            }
            break;
        }
        pos += 1 + n;
        digits += n;
    }
    if digits >= 3 && ends_word(s, pos) {
        pos
    } else {
        0
    }
}

/// A house number, a dash and a numbered street, as Edmonton and
/// Calgary write them: `9123 - 100 Street`, `5520-46th St`, `2338 -
/// 23 Avenue NW`. Not `250-1765 Sprucewood Ave`, a unit in front of a
/// Canadian house number, since `Sprucewood` is no street type.
fn number_dash_numbered_street(seg: &str) -> Option<(&str, &str)> {
    let b = seg.as_bytes();
    let mut n = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if n == 0 {
        return None;
    }
    if b.get(n).is_some_and(u8::is_ascii_alphabetic) && ends_word(seg, n + 1) {
        n += 1;
    }
    let rest = seg[n..].trim_start();
    let rest = rest
        .strip_prefix('-')
        .or_else(|| rest.strip_prefix('–'))?
        .trim_start();
    if !is_numbered_street(rest.split_whitespace(), true) {
        return None;
    }
    let street =
        strip_trailing_unit(rest).trim_end_matches(|c: char| c.is_whitespace() || c == ',');
    Some((street, &seg[..n]))
}

/// `123 Main St`, `12 bis rue X`, `45-47 High Street`, `123 Main St
/// Ste 100`, `100 5th Ave`, `11808 69 St NW`, `288 S 100 E`,
/// `N64W24678 Main St`, `9123 - 100 Street`.
fn number_first(seg: &str) -> Option<(&str, &str)> {
    if let Some(split) = number_dash_numbered_street(seg) {
        return Some(split);
    }
    let n = match grid_house_number_len(seg) {
        0 => house_number_len(seg, false),
        n => n,
    };
    if n == 0 || !seg[n..].starts_with(char::is_whitespace) {
        return None;
    }
    let rest = seg[n..].trim_start();
    let first_word = rest.split_whitespace().next()?.to_lowercase();
    // Streets named after a date, such as `25 de Mayo`, `3 Maja` or
    // `4 Novembre`.
    if matches!(first_word.as_str(), "de" | "del") || MONTHS.contains(&first_word.as_str()) {
        return None;
    }
    // A Hungarian parcel number, not a house number: `5734/4 hrsz.`,
    // `257/1 hrsz-ú kivett közterület`.
    if first_word.starts_with("hrsz") || first_word.starts_with("helyrajzi") {
        return None;
    }
    let digits = first_word.bytes().take_while(u8::is_ascii_digit).count();
    let starts_ok = rest.starts_with(char::is_alphabetic)
        // An ordinal, as in `5th Ave`.
        || (digits > 0
            && matches!(
                first_word[digits..].trim_end_matches('.'),
                "st" | "nd" | "rd" | "th"
            ))
        // A numbered street, as in `69 St NW`.
        || is_numbered_street(rest.split_whitespace(), false);
    if !starts_ok {
        return None;
    }
    let street =
        strip_trailing_unit(rest).trim_end_matches(|c: char| c.is_whitespace() || c == ',');
    ((has_word(street) || is_grid_street(street)) && unit_end(street).is_none())
        .then_some((street, &seg[..n]))
}

/// `Hauptstr. 5`, `Ruhlebener Str. 1 a`, `ul. Długa 12/3`, `Via Roma
/// n. 6`, `Via Roma 3 - 5`. Also the forms of Hungary, where a house
/// number ends in a dot (`Körmendi út 89.`, `Andrássy út 18. A épület
/// fszt.`) and may be joined to the street type (`Csengery u.82/A`,
/// `Határ út30`); the house number is given without the dot, as OSM
/// tags it.
fn number_last(seg: &str) -> Option<(&str, &str)> {
    let dotted = without_number_dot(seg);
    let seg = dotted.unwrap_or(seg);
    let at = words_at(seg)
        .skip(1)
        .find(|(at, w)| {
            w.starts_with(|c: char| c.is_ascii_digit())
                && (house_number_len(&seg[*at..], true) == seg.len() - at
                    || is_dotted_letter(&seg[*at..]))
        })
        .map(|(at, _)| at)
        .or_else(|| joined_number_at(seg))?;
    let mut street = seg[..at].trim_end();
    if let Some((before, sign)) = street.rsplit_once(char::is_whitespace)
        && NUMBER_SIGNS.contains(&sign.to_lowercase().as_str())
    {
        street = before.trim_end();
    }
    let mut street = street.trim_end_matches(|c: char| c.is_whitespace() || c == ',');
    // `02 Fő utca 49.`: a Budapest district, 01 to 23, before the
    // street.
    if dotted.is_some()
        && let Some((district, rest)) = street.split_once(' ')
        && district.len() == 2
        && district.parse::<u8>().is_ok_and(|d| (1..=23).contains(&d))
        && has_word(rest)
    {
        street = rest.trim_start();
    }
    let last_word = street
        .split_whitespace()
        .last()?
        .trim_end_matches(['.', ':'])
        .to_lowercase();
    // `salidas 6 y 7`: a list, not a street.
    let list = matches!(last_word.as_str(), "y" | "e" | "et" | "and" | "und" | "&");
    // `Március 15.`: a Hungarian street named after a date.
    let date = dotted.is_some() && HUNGARIAN_MONTHS.contains(&last_word.as_str());
    // `Place du 19 Mars 1962`, `Rue du 8 Mai 1945`: a street named
    // after a date, with its year, not a house number.
    let year = MONTHS.contains(&last_word.as_str()) && is_year_after_day(street, &seg[at..]);
    let ok = has_word(street)
        && !list
        && !date
        && !year
        && !street.ends_with(|c: char| c.is_ascii_digit() || c == '#')
        && !NOT_HOUSE_NUMBER_WORDS.contains(&last_word.as_str())
        && !UNIT_WORDS.contains(&last_word.as_str())
        && !POLISH_UNIT_KINDS.contains(&last_word.as_str())
        // `UL. STAROWIEJSKA 93 LOK 2 I 1`: the number of a Polish unit.
        && !has_polish_unit(street);
    ok.then_some((street, &seg[at..]))
}

/// Whether `number` is a year, from 1700 to 2099, and `street`, which
/// ends in a month, has a day before it: `19` in `Place du 19 Mars`,
/// `1er` in `Rue du 1er Mai`.
fn is_year_after_day(street: &str, number: &str) -> bool {
    let year = number.len() == 4
        && number
            .parse::<u16>()
            .is_ok_and(|y| (1700..2100).contains(&y));
    let day = street
        .split_whitespace()
        .rev()
        .nth(1)
        .map(|w| w.to_lowercase())
        .is_some_and(|w| {
            let w = w.strip_suffix("er").unwrap_or(&w);
            (1..=2).contains(&w.len()) && w.parse::<u8>().is_ok_and(|d| (1..=31).contains(&d))
        });
    year && day
}

/// `seg` up to the dot after its house number, if the house number is
/// written in the Hungarian way, as an ordinal: `Körmendi út 89` for
/// `Körmendi út 89.`, `Örs vezér tere 25/a` for `Örs vezér tere 25/a.`.
/// After the dot, a building, floor or door may follow, which is left
/// out: `Andrássy út 18` for `Andrássy út 18. A épület fszt.`, `Ferenc
/// krt. 38` for `Ferenc krt. 38. fszt. 4.`. `None` if there is no such
/// dot.
fn without_number_dot(seg: &str) -> Option<&str> {
    // A dot after a house number, then a building, floor or door.
    let words: Vec<(usize, &str)> = words_at(seg).collect();
    let tail = words.iter().enumerate().skip(1).find_map(|(i, &(at, w))| {
        let number = w.strip_suffix('.')?;
        if !number.starts_with(|c: char| c.is_ascii_digit())
            || house_number_len(number, false) != number.len()
        {
            return None;
        }
        let tail = &words[i + 1..];
        let is_unit_word = |t: &str| {
            HUNGARIAN_UNIT_WORDS.contains(&t.trim_end_matches('.').to_lowercase().as_str())
        };
        let is_label = |t: &str| {
            let t = t.trim_end_matches('.');
            t.chars().count() == 1 || (!t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()))
        };
        (tail.iter().any(|(_, t)| is_unit_word(t))
            && tail.iter().all(|(_, t)| is_unit_word(t) || is_label(t)))
        .then(|| &seg[..at + number.len()])
    });
    if tail.is_some() {
        return tail;
    }
    // A dot at the end, after a word with a digit.
    if let Some(body) = seg.strip_suffix('.')
        && body.ends_with(|c: char| c.is_ascii_alphanumeric())
        && body.split_whitespace().last().is_some_and(has_digit)
    {
        return Some(body);
    }
    None
}

/// Whether `s` is a house number with a letter after a dot, as
/// Hungarian lines write it: `66.H`, `119./C`, and `1.a` and `27.B`
/// after [without_number_dot] took the last dot of `1.a.` and `27.B.`.
/// OSM Hungary writes these `66/H`, `119/C`, `1/a`; see
/// the conflate step's `osm_housenumber`.
pub(crate) fn is_dotted_letter(s: &str) -> bool {
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    let Some(rest) = s[digits..].strip_prefix('.') else {
        return false;
    };
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    digits > 0 && rest.len() == 1 && rest.bytes().all(|b| b.is_ascii_alphabetic())
}

/// The byte offset of a house number joined to the last word of `seg`,
/// after a dot (`Csengery u.82/A`, `HARSALJA U.5`) or a Hungarian
/// street type (`Határ út30`). Something must come before that word.
fn joined_number_at(seg: &str) -> Option<usize> {
    let (at, word) = words_at(seg).skip(1).last()?;
    let is_number = |s: &str| {
        s.starts_with(|c: char| c.is_ascii_digit()) && house_number_len(s, true) == s.len()
    };
    if let Some(dot) = word.rfind('.')
        && dot > 0
        && is_number(&word[dot + 1..])
    {
        return Some(at + dot + 1);
    }
    let kind = word
        .find(|c: char| !c.is_alphabetic())
        .filter(|&end| end > 0)?;
    (HUNGARIAN_STREET_TYPES.contains(&word[..kind].to_lowercase().as_str())
        && is_number(&word[kind..]))
    .then_some(at + kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Splits `line`, giving `None` for anything but a street.
    fn split(line: &str) -> Option<(&str, &str)> {
        match split_street_address(line) {
            SplitAddress::Street {
                street,
                housenumber,
            } => Some((street, housenumber)),
            _ => None,
        }
    }

    fn is_corner(line: &str) -> bool {
        matches!(
            split_street_address(line),
            SplitAddress::Corner | SplitAddress::Crossing(_)
        )
    }

    // The test addresses below are from AllThePlaces, run 2026-11-28.

    #[test]
    fn number_first() {
        assert_eq!(split("451 GEYSER RD"), Some(("GEYSER RD", "451")));
        assert_eq!(
            split("2555 W Centennial Pkwy"),
            Some(("W Centennial Pkwy", "2555"))
        );
        assert_eq!(split("106 S 3Rd St"), Some(("S 3Rd St", "106")));
        assert_eq!(split("9650 ROUTE 422"), Some(("ROUTE 422", "9650")));
        assert_eq!(split("64A High Street"), Some(("High Street", "64A")));
        assert_eq!(
            split("135-137 London Road"),
            Some(("London Road", "135-137"))
        );
        assert_eq!(
            split("12 bis rue de la Paix"),
            Some(("rue de la Paix", "12 bis"))
        );
        assert_eq!(
            split("12bis rue de la Paix"),
            Some(("rue de la Paix", "12bis"))
        );
        assert_eq!(
            split("351 avenue du Grand Verger"),
            Some(("avenue du Grand Verger", "351"))
        );
        assert_eq!(
            split("3a Lynton Pde, Cromwell Road, Grimsby"),
            Some(("Lynton Pde", "3a"))
        );
        assert_eq!(split("1st Avenue"), None);
        assert_eq!(split("42"), None);
    }

    // The test addresses below are from AllThePlaces, run 2026-12-09.

    #[test]
    fn grids() {
        // Utah and Idaho.
        assert_eq!(split("288 S 100 E"), Some(("S 100 E", "288")));
        assert_eq!(split("1519 W 5400 S"), Some(("W 5400 S", "1519")));
        assert_eq!(
            split("1375 North 400 West"),
            Some(("North 400 West", "1375"))
        );
        assert_eq!(
            split("3505 East 105 North, Ucon, ID 83401"),
            Some(("East 105 North", "3505"))
        );
        // Wisconsin and Upper Michigan.
        assert_eq!(split("N64W24678 Main St"), Some(("Main St", "N64W24678")));
        assert_eq!(
            split("W12742 COUNTY ROAD M"),
            Some(("COUNTY ROAD M", "W12742"))
        );
        assert_eq!(
            split("E21815 GRAND MARAIS AVE"),
            Some(("GRAND MARAIS AVE", "E21815"))
        );
        // Not a British postcode.
        assert_eq!(split("N1 Centre"), None);
        assert_eq!(split("N12 Main St"), None);
    }

    #[test]
    fn numbered_streets() {
        assert_eq!(split("11808 69 St NW"), Some(("69 St NW", "11808")));
        assert_eq!(split("2203 110 STREET"), Some(("110 STREET", "2203")));
        assert_eq!(split("1920 4 St Sw"), Some(("4 St Sw", "1920")));
        assert_eq!(split("6708 137 Avenue NW"), Some(("137 Avenue NW", "6708")));
        assert_eq!(
            split("5015 111 St NW Unit 460"),
            Some(("111 St NW", "5015"))
        );
        assert_eq!(split("9123-100 Street"), Some(("100 Street", "9123")));
        assert_eq!(
            split("2338 - 23 Avenue NW, Edmonton, AB T6T 0R1, Canada"),
            Some(("23 Avenue NW", "2338"))
        );
        assert_eq!(split("5520-46th St, Box 640"), Some(("46th St", "5520")));
        assert_eq!(
            split("6675 - 50th Street N"),
            Some(("50th Street N", "6675"))
        );
        // A unit in front of a Canadian house number, and ranges.
        assert_eq!(
            split("250-1765 Sprucewood Ave"),
            Some(("Sprucewood Ave", "250-1765"))
        );
        assert_eq!(split("101-5016 50TH AVE"), Some(("50TH AVE", "101-5016")));
        assert_eq!(
            split("1865-1871 100 Street"),
            Some(("100 Street", "1865-1871"))
        );
        assert_eq!(
            split("200 - 204 Murray St"),
            Some(("Murray St", "200 - 204"))
        );
        // A highway's number is left alone, and so is a saint.
        assert_eq!(split("2813 325 HWY"), None);
        assert_eq!(
            split("86-1225 St Marys Rd"),
            Some(("St Marys Rd", "86-1225"))
        );
        assert_eq!(
            split("82-491 Avenue 42, Indio"),
            Some(("Avenue 42", "82-491"))
        );
        assert_eq!(split("12 100 St Albert Trail"), None);
    }

    #[test]
    fn number_last() {
        assert_eq!(
            split("Hans-Urmiller-Ring 44"),
            Some(("Hans-Urmiller-Ring", "44"))
        );
        assert_eq!(split("Horwerstrasse 24a"), Some(("Horwerstrasse", "24a")));
        assert_eq!(split("Via G. B. Pioda 14"), Some(("Via G. B. Pioda", "14")));
        assert_eq!(
            split("Ruhlebener Str. 1 a"),
            Some(("Ruhlebener Str.", "1 a"))
        );
        assert_eq!(split("ul. Modrzewiowa 21"), Some(("ul. Modrzewiowa", "21")));
        assert_eq!(split("Via Roma 3 - 5"), Some(("Via Roma", "3 - 5")));
        assert_eq!(split("Via Roma n. 6"), Some(("Via Roma", "6")));
        // A dash at the end, as Toyota writes its dealers in Finland.
        assert_eq!(split("Jamatie 1 -"), Some(("Jamatie", "1")));
        assert_eq!(split("Jamatie 1-"), None);
        assert_eq!(split("Mythenquai 349-B"), Some(("Mythenquai", "349-B")));
        assert_eq!(
            split("Harburger Straße 25 b-e"),
            Some(("Harburger Straße", "25 b-e"))
        );
        assert_eq!(
            split("Therwilerstrasse 5+7"),
            Some(("Therwilerstrasse", "5+7"))
        );
        assert_eq!(
            split("Av. El Sauz 1502-B, Imperial"),
            Some(("Av. El Sauz", "1502-B"))
        );
        assert_eq!(
            split("AV. GRAL. SAN MARTIN 551"),
            Some(("AV. GRAL. SAN MARTIN", "551"))
        );
        assert_eq!(split("Via XX Settembre 5"), Some(("Via XX Settembre", "5")));
        assert_eq!(
            split("Wagenstraat 32 (in de Bijenkorf)"),
            Some(("Wagenstraat", "32"))
        );
        assert_eq!(
            split("Lindenhof 7 / Im Lindenhof Center"),
            Some(("Lindenhof", "7"))
        );
        assert_eq!(
            split("Solothurnstrasse 10 - Herzogenbuchsee"),
            Some(("Solothurnstrasse", "10"))
        );
        assert_eq!(split("Avenue 12ab"), None);
        assert_eq!(split("Bahnhofstrasse"), None);
    }

    #[test]
    fn not_a_house_number() {
        assert_eq!(split("Calle 3 40"), None);
        assert_eq!(split("S.s. 7 Appia Km 236"), None);
        assert_eq!(split("Highway 101"), None);
        assert_eq!(split("P.O. Box 12"), None);
        assert_eq!(split("Pista de Ademuz salidas 6 y 7"), None);
        assert_eq!(split("Avenue A"), None);
        // `S/N`, sin número
        assert_eq!(split("Calle Barcelona 5 S/N"), None);
    }

    #[test]
    fn dates() {
        assert_eq!(split("25 DE MAYO S/N"), None);
        assert_eq!(split("3 Maja 25 Zabrze"), None);
        assert_eq!(split("3 Maja 25"), Some(("3 Maja", "25")));
        assert_eq!(split("Corso 22 Marzo 5"), Some(("Corso 22 Marzo", "5")));
        // A year after the date is part of the name.
        assert_eq!(split("PLACE DU 19 MARS 1962"), None);
        assert_eq!(split("Rue du 1er Mai 1945"), None);
        assert_eq!(
            split("12 Rue du 8 Mai 1945"),
            Some(("Rue du 8 Mai 1945", "12"))
        );
        assert_eq!(split("Rue de Mars 1962"), Some(("Rue de Mars", "1962")));
    }

    #[test]
    fn commas() {
        assert_eq!(split("Kieferstraße, 31"), Some(("Kieferstraße", "31")));
        assert_eq!(
            split("Via Cibrario, 32/BIS, 10144 Torino, TO, Italia"),
            Some(("Via Cibrario", "32/BIS"))
        );
        assert_eq!(
            split("Rua Jair Zanette, Nº 111 - Nossa Senhora de Fatima"),
            Some(("Rua Jair Zanette", "111"))
        );
        assert_eq!(
            split("R. Barreto Leme, 2346 – Cambuí, Campinas – SP, 13010-200"),
            Some(("R. Barreto Leme", "2346"))
        );
        assert_eq!(
            split("Av. Bandeirantes, Quadra 07, N° 1979 - Zona Central"),
            Some(("Av. Bandeirantes", "1979"))
        );
        assert_eq!(
            split("C/ San Aquilino, 4 Local 1A"),
            Some(("C/ San Aquilino", "4"))
        );
        assert_eq!(
            split("im Depot-Areal, Hügelstraße, 7"),
            Some(("Hügelstraße", "7"))
        );
        assert_eq!(
            split("Centro Comercial Rincón de la Victoria C, Calle Arroyo Totalán, 36"),
            Some(("Calle Arroyo Totalán", "36"))
        );
        assert_eq!(split("33, Rue Gambetta"), Some(("Rue Gambetta", "33")));
        assert_eq!(split("10, Rue Albert 1er"), Some(("Rue Albert 1er", "10")));
        assert_eq!(split("No. 12, Jalan Ampang"), Some(("Jalan Ampang", "12")));
    }

    #[test]
    fn postcode_and_city() {
        assert_eq!(
            split("Stockacher Straße 146, Tuttlingen, 78532"),
            Some(("Stockacher Straße", "146"))
        );
        assert_eq!(
            split("51 Boulevard de la Liberté, 92320 Châtillon"),
            Some(("Boulevard de la Liberté", "51"))
        );
        assert_eq!(split("Rue Thomas Edison, 60230 Chambly"), None);
        assert_eq!(split("Bahnhofstrasse, CH-8001 Zürich"), None);
        assert_eq!(
            split("Voortrekker Street, Citrusdal, Western Cape, 7340, South Africa"),
            None
        );
        assert_eq!(
            split(
                "Shop 45, Broadwalk Inkwazi Shopping Center, Krugerrand Street, Richards Bay, KwaZulu-Natal, 3900, South Africa"
            ),
            None
        );
        assert_eq!(
            split("EASTWOOD TOWNE CENTRE, 3018 TOWNE CENTRE BLVD"),
            Some(("TOWNE CENTRE BLVD", "3018"))
        );
        assert_eq!(
            split("The Cottage Inn, Kenilworth, 36 Stoneleigh Road"),
            Some(("Stoneleigh Road", "36"))
        );
    }

    #[test]
    fn units_and_floors() {
        assert_eq!(
            split("Shop 1, 80-90 Evans Street"),
            Some(("Evans Street", "80-90"))
        );
        assert_eq!(
            split("Shops 3 - 5, 11 Murray Rose Avenue"),
            Some(("Murray Rose Avenue", "11"))
        );
        assert_eq!(
            split("THE STREETS AT SOUTHPOINT, 6910 FAYETTEVILLE RD SUITE 142"),
            Some(("FAYETTEVILLE RD", "6910"))
        );
        assert_eq!(split("123 Main St #5"), Some(("Main St", "123")));
        assert_eq!(split("Unit 5 123 Main St"), Some(("Main St", "123")));
        assert_eq!(split("Sikorskiego 8A Lok. 1"), Some(("Sikorskiego", "8A")));
        assert_eq!(split("ul. Długa 12 lok. U1"), Some(("ul. Długa", "12")));
        assert_eq!(split("Grochowska 304 lok.65"), Some(("Grochowska", "304")));
        assert_eq!(
            split("Ul. Karłowicza 14 lok. użytk. 1 ."),
            Some(("Ul. Karłowicza", "14"))
        );
        assert_eq!(
            split("Kunickiego 55 lok. uż. 1"),
            Some(("Kunickiego", "55"))
        );
        assert_eq!(split("UL. ZIEMOWITA 75 ."), Some(("UL. ZIEMOWITA", "75")));
        assert_eq!(
            split("UL. STAROWIEJSKA 93 LOK 2 I 1 ."),
            Some(("UL. STAROWIEJSKA", "93"))
        );
        assert_eq!(
            split("UL. TRAMWAJOWA 7 LOK. U.3 ."),
            Some(("UL. TRAMWAJOWA", "7"))
        );
        assert_eq!(
            split("Jana Kazimierza 11 lok. LU 6"),
            Some(("Jana Kazimierza", "11"))
        );
        assert_eq!(
            split("UL. RYNEK 27 lok. niem. 1"),
            Some(("UL. RYNEK", "27"))
        );
        assert_eq!(split("Level 2, 123 George St"), Some(("George St", "123")));
        assert_eq!(
            split("Av. Pascual Orozco 912 Int 6, Parques de San Felipe"),
            Some(("Av. Pascual Orozco", "912"))
        );
        assert_eq!(
            split("Av. Pedro Loyola 673 Lote 194 Manzana 054"),
            Some(("Av. Pedro Loyola", "673"))
        );
        assert_eq!(split("Muelle Uno locales 009 - 012"), None);
        assert_eq!(split("Shop 27 Ipswich Riverlink Shopping Centre"), None);
        assert_eq!(split("Suite 100"), None);
        // `Ste` without a number is Sainte, `Box Hill` a place.
        assert_eq!(
            split("12 Rue Ste Catherine"),
            Some(("Rue Ste Catherine", "12"))
        );
        assert_eq!(split("4 Box Hill Rd"), Some(("Box Hill Rd", "4")));
    }

    // The test addresses below are from AllThePlaces, run
    // 2026-12-19-13-33-01 (#1293).

    #[test]
    fn hungary() {
        assert_eq!(split("KÖRMENDI ÚT 89."), Some(("KÖRMENDI ÚT", "89")));
        assert_eq!(split("SZÉCHENYI U. 49."), Some(("SZÉCHENYI U.", "49")));
        assert_eq!(split("KÖZDŰLŐ U. 46-50."), Some(("KÖZDŰLŐ U.", "46-50")));
        assert_eq!(split("RÁCVÁROSI ÚT 10/2."), Some(("RÁCVÁROSI ÚT", "10/2")));
        assert_eq!(
            split("TISZAVASVARI UT 35A."),
            Some(("TISZAVASVARI UT", "35A"))
        );
        assert_eq!(
            split("Örs vezér tere 25/a."),
            Some(("Örs vezér tere", "25/a"))
        );
        assert_eq!(split("Üllői út 303. (XIX.)"), Some(("Üllői út", "303")));
        assert_eq!(
            split("Mosonszentjanosi ut 2., INDUSTRIAL AREA"),
            Some(("Mosonszentjanosi ut", "2"))
        );
        assert_eq!(split("Március 15. tér 5."), Some(("Március 15. tér", "5")));
        // A letter after the dot.
        assert_eq!(split("SOPRONI UT 66.H"), Some(("SOPRONI UT", "66.H")));
        assert_eq!(split("Váci út 119./C"), Some(("Váci út", "119./C")));
        assert_eq!(split("Király utca 1.a."), Some(("Király utca", "1.a")));
        assert_eq!(
            split("Dózsa György utca 27.B."),
            Some(("Dózsa György utca", "27.B"))
        );
        assert_eq!(split("Fő utca 12.AB"), None);
        // Joined to the street type.
        assert_eq!(split("Csengery u.82/A"), Some(("Csengery u.", "82/A")));
        assert_eq!(split("Rokolya u.1."), Some(("Rokolya u.", "1")));
        assert_eq!(split("HARSALJA U.5"), Some(("HARSALJA U.", "5")));
        assert_eq!(split("Határ út30"), Some(("Határ út", "30")));
        // A building, floor or door after the house number.
        assert_eq!(
            split("Bethlen u. 6-8. D épület"),
            Some(("Bethlen u.", "6-8"))
        );
        assert_eq!(
            split("Andrássy út 18. A épület fszt. 1"),
            Some(("Andrássy út", "18"))
        );
        assert_eq!(
            split("Ferenc krt. 38. fszt. 4."),
            Some(("Ferenc krt.", "38"))
        );
        // A Budapest district before the street.
        assert_eq!(split("02 Fő utca 49."), Some(("Fő utca", "49")));
        assert_eq!(
            split("XV, 15 Késmárk utca 10."),
            Some(("Késmárk utca", "10"))
        );
        // Streets named after a date, without a house number.
        assert_eq!(split("Március 15."), None);
        assert_eq!(split("Május 1. utca"), None);
        // Parcel numbers, and roads with a kilometre.
        assert_eq!(split("Rákóczi út hrsz 483."), None);
        assert_eq!(split("Maklári út hrsz.: 012/51"), None);
        assert_eq!(split("5734/4 hrsz."), None);
        assert_eq!(split("Külterület 0107/2 helyrajzi szám"), None);
        assert_eq!(split("11-es út 17. km"), None);
        assert_eq!(split("M0 körgyűrű 6 km"), None);
    }

    #[test]
    fn number_dot_elsewhere() {
        assert_eq!(split("Berliner Str.5"), Some(("Berliner Str.", "5")));
        assert_eq!(split("Kieferstraße, 31."), Some(("Kieferstraße", "31")));
        assert_eq!(split("St.5"), None);
        assert_eq!(split("Via Roma Nr.5"), Some(("Via Roma", "5")));
    }

    #[test]
    fn notes() {
        assert_eq!(
            split("[CLOSED] 64 Stella Mariz St"),
            Some(("Stella Mariz St", "64"))
        );
    }

    #[test]
    fn corners() {
        assert!(is_corner("Cnr Logan & Charles De Gaulle Crescent"));
        assert!(is_corner(
            "Shop 27 Ipswich Riverlink Shopping Centre, Cnr Downs Road & The Terrace"
        ));
        assert!(is_corner("Sh 25 Crn Victoria Rd and Brooks Street Lot 103"));
        assert!(is_corner("BELGRANO ESQ. SARMIENTO"));
        assert!(is_corner(
            "Av Dolores Prats 1973 Esq Presidente Peron, HAEDO, BUENOS AIRES"
        ));
        assert!(is_corner("Avda. de España, 4 esquina Emilia Pardo Bazan"));
        assert!(is_corner("calle 76 49C esquina"));
        assert!(is_corner("45 Polaris cor. Badajos St."));
        assert!(is_corner("Magsaysay cor Pablo Dela Cruz"));
        assert!(is_corner("Shaw Boulevard corner Torres Street"));
        assert!(is_corner("[CLOSED] Rizal St., cor. Lacson St."));
        assert!(is_corner("99 Smithe Street @ Beatty"));

        assert!(!is_corner("Cor Ruysstraat 5"));
        assert!(!is_corner("12 Corner Brook Rd"));
        assert!(!is_corner("1 Bailey's Corner Rd"));
        assert!(!is_corner("12 High St, Westfield Corner"));
        assert_eq!(split("Cor Ruysstraat 5"), Some(("Cor Ruysstraat", "5")));
        // A place named `… Corner`, from the planet lines of release
        // 2026-12-21.
        assert!(!is_corner(
            "Shop 53, Kyalami Corner, Chestnut Road, Witpoort, Midrand"
        ));
        assert_eq!(
            split("Shop 1, Arcon Corner, 4 Johannesburg East Road, Arcon Park"),
            Some(("Johannesburg East Road", "4"))
        );
        assert!(!is_corner("Clemson Corner; 7820 Wormans Mill Road"));
    }

    #[test]
    fn other_scripts() {
        assert_eq!(
            split_street_address("札幌市中央区北1条西2丁目1-1"),
            SplitAddress::Unsplit
        );
        assert_eq!(
            split_street_address("東京都中央区銀座 4-6-16"),
            SplitAddress::Unsplit
        );
        assert_eq!(split("ул. Ленина 5"), Some(("ул. Ленина", "5")));
    }

    #[test]
    fn house_number_len() {
        let len = |s| super::house_number_len(s, true);
        assert_eq!(len("12"), 2);
        assert_eq!(len("12a"), 3);
        assert_eq!(len("12 a"), 4);
        assert_eq!(super::house_number_len("12 a", false), 2);
        assert_eq!(len("12 bis"), 6);
        assert_eq!(len("3–5"), "3–5".len());
        assert_eq!(len("6/A"), 3);
        assert_eq!(len("1st"), 0);
        assert_eq!(len("12ab"), 0);
        assert_eq!(len("5 S/N"), 1);
        assert_eq!(len("a1"), 0);
        assert_eq!(len("76Α"), "76Α".len());
        assert_eq!(len("31β"), "31β".len());
        assert_eq!(len("12αβ"), 0);
        assert_eq!(len("10ο"), 0);
    }
}

#[cfg(test)]
mod glued_tests {
    use super::{SplitAddress, split_street_address};

    // The test addresses below are from AllThePlaces, run 2026-12-19.
    #[test]
    fn test_glued_house_numbers() {
        let split = |line| match split_street_address(line) {
            SplitAddress::Street {
                street,
                housenumber,
            } => Some((street, housenumber)),
            _ => None,
        };
        assert_eq!(split("Kirchstr.4"), Some(("Kirchstr.", "4")));
        assert_eq!(split("96. LAVRIOU Ave."), Some(("LAVRIOU Ave.", "96")));
        assert_eq!(
            split("107-109. MAIANDROU STR."),
            Some(("MAIANDROU STR.", "107-109"))
        );
        assert_eq!(split("38A. PATRON Str."), Some(("PATRON Str.", "38A")));
        assert_eq!(
            split("632. AVENUE DE PROVENCE"),
            Some(("AVENUE DE PROVENCE", "632"))
        );
        assert_eq!(
            split("98. AVENUE DU 18 JUIN 1940"),
            Some(("AVENUE DU 18 JUIN 1940", "98"))
        );
        assert_eq!(
            split("2. RUE DE L'ARCADE, 75008 PARIS"),
            Some(("RUE DE L'ARCADE", "2"))
        );
        assert_eq!(split("Πειραιώς 76Α"), Some(("Πειραιώς", "76Α")));
        assert_eq!(split("KÖNIGSTRASSE46"), Some(("KÖNIGSTRASSE", "46")));
        assert_eq!(split("Schäferweg73"), Some(("Schäferweg", "73")));
        assert_eq!(
            split("Pragerstr.145, Wien, 1210"),
            Some(("Pragerstr.", "145"))
        );
        assert_eq!(split("Schanzenstr.6-20"), Some(("Schanzenstr.", "6-20")));
        assert_eq!(split("CENTROALLEE56-57"), Some(("CENTROALLEE", "56-57")));
        assert_eq!(
            split("Asterlagerstr.94 b"),
            Some(("Asterlagerstr.", "94 b"))
        );
        assert_eq!(split("Seetalstr-50"), Some(("Seetalstr", "50")));
        assert_eq!(split("Plaz142"), None);
        assert_eq!(split("Raststätte West a6"), None);
        assert_eq!(split("ZONE INDUSTRIELLE C89"), None);
    }
}
