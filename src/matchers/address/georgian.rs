//! Addresses in Georgia. Georgian names a street by the genitive of a
//! person or place and a street type after it: `შოთა რუსთაველის ქუჩა`,
//! Shota Rustaveli Street, `ილია ჭავჭავაძის გამზირი`, Ilia Chavchavadze
//! Avenue. AllThePlaces' Georgian spiders (Bank of Georgia, Liberty
//! Bank, Wissol, Gulf, Rompetrol, Georgian Post) write addresses in
//! ways that the general rules of [super::split] don't know:
//!
//! - the type shortened, or left out: `რუსთაველის ქ. 28`, `ჭავჭავაძის
//!   გამზ. #7`, `ილია ჭავჭავაძის N43`;
//! - the person's first name left out, or shortened to an initial:
//!   `რუსთაველის ქ.` for `შოთა რუსთაველის ქუჩა`, `ი. ჭავჭავაძის` for
//!   `ილია ჭავჭავაძის`;
//! - the name in the nominative, with the type first: `ქუჩა თავისუფლება`
//!   for `თავისუფლების ქუჩა`, or after it: `კოსტავა ქ.` for `კოსტავას
//!   ქუჩა`;
//! - the number after `#`, `N` or `№`, sometimes glued to the street or
//!   in a part of its own: `ქ.#23`, `N 22`, `გულიას ქუჩა, N 22`;
//! - the town, district or municipality first: `ქალაქი თბილისი`,
//!   `ზესტაფონის მუნიციპალიტეტი`, `სამტრედიის რაიონი`.
//!
//! Spiders that write in English or Russian keep the genitive in their
//! transliteration (`Javakhetis Street` for OSM's `Javakheti Street`)
//! and leave out first names too (`Rustaveli str` for `Shota Rustaveli
//! Street`). See "Georgia" in `docs/notes/2026-12-11-address-formats.md`.

use crate::matchers::street::match_key;

/// Street types, by their canonical form, with the forms that
/// addresses write, as [match_key] folds them. Georgian, then the
/// English and Russian of OSM's `name:en` and `name:ru`, with the
/// Georgian words in Latin script of `name:ka-Latn` (`Rustavelis
/// Gamziri`).
const STREET_TYPES: &[(&str, &[&str])] = &[
    ("ქუჩა", &["ქუჩა", "ქ", "ქუჩ"]),
    ("გამზირი", &["გამზირი", "გამზ", "გამ"]),
    ("შესახვევი", &["შესახვევი", "შესახ", "შეს"]),
    ("ჩიხი", &["ჩიხი"]),
    ("გზატკეცილი", &["გზატკეცილი", "გზატკ"]),
    ("მოედანი", &["მოედანი", "მოედ"]),
    ("ხეივანი", &["ხეივანი", "ხეივ"]),
    ("სანაპირო", &["სანაპირო", "სანაპ"]),
    ("გასასვლელი", &["გასასვლელი"]),
    ("აღმართი", &["აღმართი"]),
    ("დაღმართი", &["დაღმართი"]),
    ("ბულვარი", &["ბულვარი"]),
    (
        "street",
        &["street", "st", "str", "stret", "k", "kucha", "qucha"],
    ),
    ("avenue", &["avenue", "ave", "av", "gamziri"]),
    ("lane", &["lane", "shesakhvevi"]),
    ("highway", &["highway", "hwy"]),
    ("square", &["square", "sq"]),
    ("embankment", &["embankment", "emb"]),
    ("alley", &["alley"]),
    ("улица", &["улица", "ул"]),
    ("проспект", &["проспект", "пр", "пр-т"]),
    ("переулок", &["переулок", "пер"]),
    ("шоссе", &["шоссе"]),
    ("набережная", &["набережная", "наб"]),
    ("площадь", &["площадь", "пл"]),
    ("тупик", &["тупик"]),
    ("аллея", &["аллея"]),
];

/// Words that name a settlement or an administrative unit before the
/// street: `ქალაქი თბილისი`, `სოფელი შრომა`, `ზესტაფონის რაიონი`,
/// `ახალციხის მუნიციპალიტეტი`, `დ. ჩოხატაური`, lowercase, without a
/// trailing dot. For [super::unparsed], which counts a part with
/// nothing but these and a place as understood.
pub(crate) const SETTLEMENT_WORDS: &[&str] = &[
    "ქალაქი",
    "ქ",
    "დაბა",
    "დ",
    "სოფელი",
    "სოფ",
    "სოფელ",
    "რაიონი",
    "რაიონის",
    "რ-ნი",
    "მუნიციპალიტეტი",
    "მუნიციპალიტეტის",
    "მუნ",
    "საქართველო",
];

/// The canonical form of `word`, a word of [match_key], if it is one of
/// the [STREET_TYPES].
fn street_type(word: &str) -> Option<&'static str> {
    STREET_TYPES
        .iter()
        .find(|(_, forms)| forms.contains(&word))
        .map(|(canonical, _)| *canonical)
}

/// Whether `c` is a letter of the Georgian Mkhedruli script.
fn is_georgian(c: char) -> bool {
    matches!(c, '\u{10D0}'..='\u{10FF}' | '\u{1C90}'..='\u{1CBF}')
}

/// Whether `s` has a letter of the Georgian Mkhedruli script.
fn has_georgian(s: &str) -> bool {
    s.chars().any(is_georgian)
}

/// `word` without the ending of its case, so that the genitive and the
/// nominative give the same stem: `რუსთაველის` and `რუსთაველი` give
/// `რუსთაველ`, `კოსტავას` and `კოსტავა` give `კოსტავ`, `თავისუფლების`
/// and `თავისუფლება` give `თავისუფლებ`. The genitive adds `-ის` to a
/// stem, whose final `-ა`, `-ე` or `-ი` it drops, or `-ს` after `-ა`,
/// `-ე`, `-ო` or `-უ`. The same for the Latin transliteration, where
/// `gh` is also `g`, since `ღ` is written both ways: `Javakhetis` and
/// `Javakheti` give `javakhet`, `Aghmashenebeli` and `Agmashenebeli`
/// give `agmashenebel`. Other words, and words of three letters or
/// less, stay as they are.
fn stem(word: &str) -> String {
    let georgian = word.chars().all(is_georgian);
    let latin = word.bytes().all(|b| b.is_ascii_lowercase());
    let chars: Vec<char> = if latin {
        word.replace("gh", "g").chars().collect()
    } else {
        word.chars().collect()
    };
    let (is, vowels): (&[char], &[char]) = if georgian {
        (&['ი', 'ს'], &['ა', 'ე', 'ი', 'ო', 'უ'])
    } else if latin {
        (&['i', 's'], &['a', 'e', 'i', 'o', 'u'])
    } else {
        return word.to_string();
    };
    if chars.len() <= 3 {
        return chars.iter().collect();
    }
    let mut end = chars.len();
    if chars.ends_with(is) {
        end -= 2;
    } else if georgian && chars[end - 1] == 'ს' && vowels.contains(&chars[end - 2]) {
        end -= 1;
    }
    if end > 3 && vowels[..3].contains(&chars[end - 1]) {
        end -= 1;
    }
    let end = if end < 3 { chars.len() } else { end };
    chars[..end].iter().collect()
}

/// A street name as Georgian addresses are compared: its type, if it
/// has one of the [STREET_TYPES] at its end, or at its start a full
/// one or a shortened one that isn't Georgian (`ул.`), and the
/// [stem]s of its other words.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct GeorgianKey {
    kind: Option<&'static str>,
    words: Vec<String>,
}

/// The [GeorgianKey] of `name`: `ქუჩა` and `[შოთა, რუსთაველ]` for `შოთა
/// რუსთაველის ქუჩა`, `ქუჩა` and `[რუსთაველ]` for `რუსთაველის ქ.` or
/// `ქუჩა რუსთაველი`, and `street` and `[javakhet]` for `Javakhetis
/// Street`. A lone `ის`, as [match_key] splits `ერეკლე II-ის`, is left
/// out.
pub(crate) fn georgian_key(name: &str) -> GeorgianKey {
    let key = match_key(name);
    let mut words: Vec<&str> = key
        .split(' ')
        .filter(|w| !w.is_empty() && *w != "ის")
        .collect();
    let mut kind = None;
    if words.len() > 1 {
        if let Some(k) = street_type(words[words.len() - 1]) {
            kind = Some(k);
            words.pop();
        } else if let Some(k) = street_type(words[0]).filter(|k| {
            // `ул. Агмашенебели`, but not `ქ. წამებულის`, where `ქ.`
            // is the initial of `ქეთევან`.
            *k == words[0] || (!has_georgian(words[0]) && words[0].chars().count() > 1)
        }) {
            kind = Some(k);
            words.remove(0);
        }
    }
    GeorgianKey {
        kind,
        words: words.into_iter().map(stem).collect(),
    }
}

/// The most words that an address may leave out at the start of OSM's
/// name, such as a person's first name and title: `მარშალ გელოვანის`
/// for `მარშალ გელოვანის გამზირი` is none, `გელოვანის გამზ.` is two.
const MAX_LEFT_OUT: usize = 2;

/// Whether `written`, the street of a Georgian address, names the
/// street whose OSM name is `osm`, as Georgian addresses write names:
/// with the type shortened or left out, a first name shortened to its
/// initial or left out, and the name in the nominative or the
/// genitive: `რუსთაველის ქ.`, `შ. რუსთაველის ქუჩა` and `ქუჩა
/// რუსთაველი` for `შოთა რუსთაველის ქუჩა`. The last word must be the
/// same, and so must the type, if both give one. A left-out word has no
/// digit and is no street type, so that `აღმაშენებლის ქ.` is no `მე-3
/// აღმაშენებლის ქუჩა`, and `კორპუსი` no `დ ქუჩა, კორპუსი`.
pub(crate) fn same_georgian_street(written: &GeorgianKey, osm: &GeorgianKey) -> bool {
    if written.words.is_empty() || osm.words.is_empty() {
        return false;
    }
    if let (Some(a), Some(b)) = (written.kind, osm.kind)
        && a != b
    {
        return false;
    }
    let (w, o) = (&written.words, &osm.words);
    if w.len() > o.len() || o.len() - w.len() > MAX_LEFT_OUT {
        return false;
    }
    let left_out = &o[..o.len() - w.len()];
    if left_out
        .iter()
        .any(|x| x.chars().any(|c| c.is_ascii_digit()) || street_type(x).is_some())
    {
        return false;
    }
    let rest = &o[o.len() - w.len()..];
    let mut whole = 0;
    for (i, (a, b)) in w.iter().zip(rest).enumerate() {
        if a == b {
            whole += 1;
            continue;
        }
        let last = i + 1 == w.len();
        // `ი.`, `ალ.` for `ალექსანდრე`, `Zh.` for `Zhiuli`.
        let initial = a.chars().count() <= 2 && !a.chars().any(|c| c.is_ascii_digit());
        if last || !initial || !b.starts_with(a.as_str()) {
            return false;
        }
    }
    whole > 0
}

/// Signs before a house number: `#23`, `№4`, `N 22`, `No. 5`.
const NUMBER_SIGNS: &[&str] = &["#", "№", "N", "No", "No."];

/// Whether `s` is a Georgian house number: digits, maybe followed by a
/// letter (`2ა`, `60a`), by `/` or `-` and more digits (`84/86`,
/// `15/73`, `87/5`), or both (`39ბ`).
fn is_house_number(s: &str) -> bool {
    let mut chars = s.chars().peekable();
    let mut digits = 0;
    while chars.peek().is_some_and(char::is_ascii_digit) {
        chars.next();
        digits += 1;
    }
    if digits == 0 || digits > 4 {
        return false;
    }
    if let Some(&c) = chars.peek()
        && (c == '/' || c == '-')
    {
        chars.next();
        let mut more = 0;
        while chars.peek().is_some_and(char::is_ascii_digit) {
            chars.next();
            more += 1;
        }
        if more == 0 {
            return false;
        }
    }
    match (chars.next(), chars.next()) {
        (None, _) => true,
        (Some(c), None) => is_letter(c),
        _ => false,
    }
}

/// Whether `c` is a single letter that may follow a house number: a
/// Georgian, Latin or Cyrillic one.
fn is_letter(c: char) -> bool {
    is_georgian(c)
        || c.is_ascii_alphabetic()
        || ('а'..='я').contains(&c.to_lowercase().next().unwrap_or(c))
}

/// Words after a number that make it no house number: `20 კმ.`, `16
/// km`.
const KM_WORDS: &[&str] = &["კმ", "კმ.", "km", "km.", "კილომეტრი", "км", "км."];

/// `part` without trailing spaces and the punctuation that ends a
/// street before its number: `ქ.` stays, but `გულიას ქუჩა,` and
/// `Rustaveli str,` lose the comma.
fn trim_street(part: &str) -> &str {
    part.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ':' | ';' | '-'))
        .trim_start()
}

/// Words for a building or block, which with a number are no street
/// and house number: `კორპუსი 310`, `კორპ. 93`, `ბლოკი 2`.
const BUILDING_WORDS: &[&str] = &["კორპუსი", "კორპ", "ბლოკი", "корпус", "корп"];

/// Whether `street` can be a street: it has a letter, and isn't only a
/// street type, sign or [BUILDING_WORDS].
fn is_street(street: &str) -> bool {
    let key = match_key(street);
    !key.is_empty()
        && key.chars().any(char::is_alphabetic)
        && !(key.split(' ').count() == 1
            && (street_type(&key).is_some() || BUILDING_WORDS.contains(&key.as_str())))
}

/// Whether `number` is a Georgian postcode, four digits, as `0108` in
/// `Shota Rustaveli Avenue, 0108, Tbilisi` and `6000` in `Batumi 6000`.
/// No house number in Georgia has four digits and a leading zero, and
/// few have four digits.
fn is_postcode(number: &str) -> bool {
    number.len() == 4 && number.bytes().all(|b| b.is_ascii_digit())
}

/// The house number at the end of `part`, as a slice of it, and the
/// street before it: `რუსთაველის ქ.` and `28` for `რუსთაველის ქ. 28`;
/// `გამსახურდიას ქ.` and `23` for `გამსახურდიას ქ.#23`; `ყაზბეგის
/// გამზირი` and `24 გ` for `ყაზბეგის გამზირი #24 გ`; `ილია ჭავჭავაძის`
/// and `43` for `ილია ჭავჭავაძის N43`. The street is empty if `part` is
/// only a number, as in `N 22`.
fn number_at_end(part: &str) -> Option<(&str, &str)> {
    let part = part.trim().trim_end_matches(['.', ',', ';']).trim_end();
    // `24 გ`: a number and a letter apart.
    let (body, number) = match part.rsplit_once(char::is_whitespace) {
        Some((before, letter))
            if letter.chars().count() == 1
                && letter.chars().all(is_letter)
                && before
                    .trim_end()
                    .rsplit(char::is_whitespace)
                    .next()
                    .is_some_and(|n| {
                        // `#24`, `ქ.#15`, `N5`.
                        let n = n.rsplit(['#', '№']).next().unwrap_or(n);
                        is_house_number(n.trim_start_matches('N'))
                            && n.chars().last().is_some_and(|c| c.is_ascii_digit())
                    }) =>
        {
            let before = before.trim_end();
            let start = before.rfind(char::is_whitespace).map_or(0, |i| {
                i + before[i..].chars().next().map_or(1, char::len_utf8)
            });
            (&part[..start], &part[start..])
        }
        _ => {
            let start = part.rfind(char::is_whitespace).map_or(0, |i| {
                i + part[i..].chars().next().map_or(1, char::len_utf8)
            });
            (&part[..start], &part[start..])
        }
    };
    // `ქ.#23`, `ქ#88`, `ქ.№68`, `#77`, `№4`, `N5`, `N 22`.
    let (body, number) = match number.find(['#', '№']) {
        Some(i) => (&part[..body.len() + i], &number[i..]),
        None => (body, number),
    };
    let digits = number
        .trim_start_matches(['#', '№'])
        .trim_start_matches('N')
        .trim_start();
    let first = digits.split_whitespace().next()?;
    if !is_house_number(first) {
        return None;
    }
    let number = &part[part.len() - digits.len()..];
    let mut street = trim_street(body);
    // A sign on its own before the number: `N 22`, `№ 39ბ`, `No. 5`.
    if let Some((before, sign)) = street
        .rsplit_once(char::is_whitespace)
        .or(Some(("", street)))
        && NUMBER_SIGNS.contains(&sign)
    {
        street = trim_street(before);
    }
    // `მე-19`, an ordinal, and `N23-ის`, a genitive.
    if street.ends_with("მე") || number.contains("-ის") {
        return None;
    }
    Some((street, number))
}

/// The house number at the start of `part` and the street after it, as
/// English-language spiders write them: `Chovelidze Street` and `2` for
/// `2 Chovelidze Street`, `Rustaveli Str.` and `60a` for `60a Rustaveli
/// Str.`. Not for a street in Georgian, whose name may start with a
/// number (`26 მაისის ქუჩა`, 26 May Street), nor before `km`.
fn number_at_start(part: &str) -> Option<(&str, &str)> {
    let part = part.trim();
    let (number, rest) = part.split_once(char::is_whitespace)?;
    let rest = rest.trim_start();
    let first_word = rest.split_whitespace().next()?;
    if !is_house_number(number)
        || has_georgian(rest)
        || KM_WORDS.contains(&first_word.to_lowercase().as_str())
        || !is_street(rest)
    {
        return None;
    }
    Some((rest.trim_end_matches([',', ';']), number))
}

/// The streets and house numbers that a Georgian one-line address may
/// give, as slices of `line`, in the order to try them: for each
/// comma-separated part, the street and the number at its end, or the
/// street in it and the number in the next part, or the number at its
/// start and the street after it. Towns, districts and villages before
/// the street have no number, so they are skipped: `ქალაქი თბილისი,
/// დიმიტრი გულიას ქუჩა, N 22` gives `დიმიტრი გულიას ქუჩა` and `22`;
/// `ბათუმი, რუსთაველის ქ. 28` gives `რუსთაველის ქ.` and `28`. A note in
/// parentheses is left out: `ნუცუბიძის ქ. #19 (გაჩერება)`. Empty if no
/// part has a street and a number, as `სოფელი შინდისი` or `მეტრო
/// "ავლაბარი"`.
pub(crate) fn georgian_streets(line: &str) -> Vec<(&str, &str)> {
    let line = match line.find('(') {
        Some(i) => &line[..i],
        None => line,
    };
    let parts: Vec<&str> = line.split([',', ';']).collect();
    let mut found = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let km_after = |number: &str| {
            let after = &part[part.find(number).map_or(part.len(), |s| s + number.len())..];
            after
                .split_whitespace()
                .next()
                .is_some_and(|w| KM_WORDS.contains(&w.to_lowercase().as_str()))
        };
        if let Some((street, number)) = number_at_end(part) {
            if is_street(street) && !km_after(number) && !is_postcode(number) {
                found.push((street, number));
            }
            // `31, Shota Rustaveli Avenue`: a number, then the street.
            if street.is_empty()
                && !is_postcode(number)
                && let Some(next) = parts.get(i + 1)
                && is_street(next)
                && number_at_end(next).is_none()
                && number_at_start(next).is_none()
            {
                found.push((next.trim(), number));
            }
            continue;
        }
        if let Some((street, number)) = number_at_start(part) {
            found.push((street, number));
            continue;
        }
        // `დიმიტრი გულიას ქუჩა, N 22`, `მშვიდობის ქუჩა, 26`.
        if is_street(part)
            && let Some(next) = parts.get(i + 1)
            && let Some(("", number)) = number_at_end(next)
            && !is_postcode(number)
        {
            found.push((trim_street(part), number));
        }
    }
    found
}

/// `housenumber` as OSM Georgia writes it, without a space before its
/// letter: `24გ` for `24 გ`, `148g` for `148 g`. `None` if it has no
/// such space.
pub(crate) fn georgian_house_number(housenumber: &str) -> Option<String> {
    let (number, letter) = housenumber.trim().rsplit_once(char::is_whitespace)?;
    let number = number.trim_end();
    (letter.chars().count() == 1 && letter.chars().all(is_letter) && is_house_number(number))
        .then(|| format!("{number}{letter}"))
}

/// Whether `part` names a street, by a street type at its start or
/// end: `ქუჩა ვარძია`, `მე-2 ქუჩის I ჩიხი`, `რუსთაველის ქ.`.
pub(crate) fn is_georgian_street(part: &str) -> bool {
    georgian_key(part).kind.is_some() && is_street(part)
}

/// Words before the name of a village or settlement: `სოფელი შრომა`,
/// `სოფ. ბაში`, `ახმეტის რაიონის სოფელ ქვემო ალვანი`, `დაბა ჩაქვი`,
/// `დასახლება ორხევი`, and Lukoil's Russian `с. Квитири`. Lowercase,
/// without a trailing dot.
const VILLAGE_WORDS: &[&str] = &[
    "სოფელი",
    "სოფელ",
    "სოფ",
    "დაბა",
    "დასახლება",
    "с",
    "село",
    "пос",
    "поселок",
    "посёлок",
];

/// Words of a district or municipality: `ქარელის რაიონი`, `რაიონი
/// ხონი`, `საჩხერის მუნიციპალიტეტი`. Lowercase, without a trailing dot.
const DISTRICT_WORDS: &[&str] = &[
    "რაიონი",
    "რაიონის",
    "რ-ნი",
    "მუნიციპალიტეტი",
    "მუნიციპალიტეტის",
    "მუნ",
    "район",
];

/// A village of a Georgian one-line address without a street: see
/// [georgian_village].
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct GeorgianVillage<'a> {
    /// The names to look up, in order, as slices of the line: the name
    /// without its [VILLAGE_WORDS], then the whole part with them
    /// (`აეროპორტის დასახლება`, as OSM's addresses name it).
    pub(crate) names: Vec<&'a str>,
    /// The part of the line that names the village.
    pub(crate) part: &'a str,
    /// The parts of the line that name its district or municipality.
    pub(crate) districts: Vec<&'a str>,
}

/// The lowercase form of `word` without a trailing dot.
fn bare(word: &str) -> String {
    word.trim_end_matches('.').to_lowercase()
}

/// The village that a Georgian one-line address names, if it names
/// one by a word of [VILLAGE_WORDS]: `კაზრეთი` of `ბოლნისის რაიონი,
/// სოფელი კაზრეთი`, `ქვემო ალვანი` of `ახმეტის რაიონის სოფელ ქვემო
/// ალვანი`, `ორხევი` of `ქალაქი თბილისი, დასახლება ორხევი`, `Квитири`
/// of `с. Квитири`. A note in parentheses is left out, and so are the
/// parts after the village, such as `საბაჟო გამშვები პუნქტი` (the
/// customs post). For a line that gives no street with a house
/// number, as [georgian_streets] tells. `None` if no part names a
/// village.
pub(crate) fn georgian_village(line: &str) -> Option<GeorgianVillage<'_>> {
    let line = match line.find('(') {
        Some(i) => &line[..i],
        None => line,
    };
    let mut districts = Vec::new();
    let mut village = None;
    for part in line.split([',', ';']).map(str::trim) {
        if part.is_empty() {
            continue;
        }
        let words: Vec<&str> = part.split_whitespace().collect();
        let marker = words[..words.len() - 1]
            .iter()
            .position(|w| VILLAGE_WORDS.contains(&bare(w).as_str()))
            // `с.Мисакциели`, glued.
            .or_else(|| (words.first()?.starts_with("с.") && words[0].len() > 3).then_some(0));
        if let Some(at) = marker
            && village.is_none()
        {
            let start = if words[at].starts_with("с.") && words[at].len() > 3 {
                words[at].as_ptr() as usize - part.as_ptr() as usize + "с.".len()
            } else {
                words[at + 1].as_ptr() as usize - part.as_ptr() as usize
            };
            let name = part[start..].trim();
            if !name.chars().any(char::is_alphabetic) || name.chars().any(|c| c.is_ascii_digit()) {
                continue;
            }
            // `ახმეტის რაიონის სოფელ ...`: the district first.
            if at > 0
                && words[..at]
                    .iter()
                    .any(|w| DISTRICT_WORDS.contains(&bare(w).as_str()))
            {
                districts.push(part);
            }
            let mut names = vec![name];
            if at == 0 && !words[at].starts_with("с.") {
                names.push(part);
            }
            village = Some((names, part));
            continue;
        }
        if words
            .iter()
            .any(|w| DISTRICT_WORDS.contains(&bare(w).as_str()))
            && village.is_none()
        {
            districts.push(part);
        }
        // `აეროპორტის დასახლება`: the word after the name.
        if village.is_none() && words.len() > 1 && bare(words[words.len() - 1]) == "დასახლება"
        {
            village = Some((vec![part], part));
        }
    }
    let (names, part) = village?;
    Some(GeorgianVillage {
        names,
        part,
        districts,
    })
}

/// Words for a microdistrict (`მ/რ`, `მკრ.`, `მიკრორაიონი`, `მიკრო
/// რაიონი`) and for a quarter (`კვ.`, `კვარტალი`), lowercase, without a
/// trailing dot: see [georgian_microdistrict].
const MICRODISTRICT_WORDS: &[&str] = &[
    "მ/რ",
    "მკრ",
    "მიკრორაიონი",
    "მიკრორაიონის",
    "მიკრო",
    "microdistrict",
    "mikroraioni",
    "мкр",
    "микрорайон",
];
const QUARTER_WORDS: &[&str] = &[
    "კვ",
    "კვარტალი",
    "კვარტალის",
    "kvartali",
    "kvartalshi",
    "kvartal",
    "квартал",
];

/// The ordinal that `word` writes, as digits and maybe a letter: `4`
/// for `IV`, `მე-4`, `მე–4-ე`, `4-ე` or `4`; `1` for `1-ლი`; `3ა` for
/// `IIIა` or `3ა`; `4ბ` for `4B`. `None` if it isn't one.
fn ordinal(word: &str) -> Option<String> {
    let word = word.replace('–', "-").to_lowercase();
    let word = word.trim_matches(|c: char| matches!(c, '.' | ',' | '#' | '№'));
    let word = word.strip_prefix("მე-").unwrap_or(word);
    let word = ["-ე", "-ლი", "-ის", "-ი"]
        .iter()
        .find_map(|end| word.strip_suffix(end))
        .unwrap_or(word);
    let mut chars: Vec<char> = word.chars().collect();
    let letter = match chars.last() {
        Some(&c) if chars.len() > 1 && (is_georgian(c) || c == 'a' || c == 'b') => {
            chars.pop();
            Some(match c {
                'a' => 'ა',
                'b' => 'ბ',
                c => c,
            })
        }
        _ => None,
    };
    let body: String = chars.iter().collect();
    let number = if !body.is_empty() && body.bytes().all(|b| b.is_ascii_digit()) {
        body.parse::<u32>().ok()?
    } else {
        roman(&body)?
    };
    if number == 0 || number > 40 {
        return None;
    }
    Some(match letter {
        Some(l) => format!("{number}{l}"),
        None => number.to_string(),
    })
}

/// The value of the Roman numeral `s`, in lowercase, from `i` to `xl`.
fn roman(s: &str) -> Option<u32> {
    if s.is_empty() || !s.chars().all(|c| matches!(c, 'i' | 'v' | 'x' | 'l')) {
        return None;
    }
    let value = |c| match c {
        'i' => 1,
        'v' => 5,
        'x' => 10,
        _ => 50,
    };
    let digits: Vec<u32> = s.chars().map(value).collect();
    let mut total = 0;
    for (i, &d) in digits.iter().enumerate() {
        if digits.get(i + 1).is_some_and(|&n| n > d) {
            total -= d as i64;
        } else {
            total += d as i64;
        }
    }
    u32::try_from(total).ok()
}

/// A microdistrict or quarter as Georgian addresses and OSM's
/// `addr:place` name it: its number, the number of its quarter, and
/// the stems of the other words, such as the district (`გლდან` of
/// `გლდანის მე-7 მიკრო რაიონი`).
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MicrodistrictKey {
    micro: Option<String>,
    quarter: Option<String>,
    words: Vec<String>,
}

/// The words of `s` for [microdistrict_key]: split at spaces, commas
/// and `-` between letters, lowercase, without the dots at their ends.
fn micro_words(s: &str) -> Vec<String> {
    s.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')' | '"' | '\''))
        .map(|w| w.trim_matches('.').to_lowercase())
        .filter(|w| !w.is_empty())
        .collect()
}

/// The [MicrodistrictKey] of `s`, a whole line or OSM's name, or
/// `None` if it names no numbered microdistrict or quarter: the number
/// is the [ordinal] just before the word (`IV მ/რ`, `მე-3 კვარტალი`), or
/// else a Roman or Georgian ordinal just after it (`მ/რ I`).
/// `გლდანის მე-7 მიკრო რაიონი` gives `7` and `[გლდან]`; `დიღმის მასივი,
/// III კვარტალი` gives quarter `3` and `[დიღმ, მასივ]`; `ვაზისუბნის 3
/// მ/რ, 2 კვ, კორპ #16` gives `3`, quarter `2`, and the stems of the
/// words that are no number, type or building.
pub(crate) fn microdistrict_key(s: &str) -> Option<MicrodistrictKey> {
    let words = micro_words(s);
    let mut key = MicrodistrictKey {
        micro: None,
        quarter: None,
        words: Vec::new(),
    };
    let mut taken = vec![false; words.len()];
    for (i, w) in words.iter().enumerate() {
        let micro = MICRODISTRICT_WORDS.contains(&w.as_str());
        let quarter = QUARTER_WORDS.contains(&w.as_str());
        if !micro && !quarter {
            continue;
        }
        taken[i] = true;
        // `მიკრო რაიონი`
        if w == "მიკრო"
            && let Some(next) = words.get(i + 1)
            && (next == "რაიონი" || next == "რაიონის")
        {
            taken[i + 1] = true;
        }
        let before = i.checked_sub(1).filter(|&j| !taken[j]).and_then(|j| {
            let n = ordinal(&words[j])?;
            Some((j, n))
        });
        let after = || {
            let j = i + 1 + usize::from(taken.get(i + 1) == Some(&true));
            let w = words.get(j)?;
            let n = ordinal(w)?;
            // A Roman or Georgian ordinal, not a building's number.
            (!w.chars().next()?.is_ascii_digit()).then_some((j, n))
        };
        let Some((j, n)) = before.or_else(after) else {
            continue;
        };
        taken[j] = true;
        let slot = if micro {
            &mut key.micro
        } else {
            &mut key.quarter
        };
        if slot.is_none() {
            *slot = Some(n);
        }
    }
    if key.micro.is_none() && key.quarter.is_none() {
        return None;
    }
    let mut skip_next = false;
    for (i, w) in words.iter().enumerate() {
        if taken[i] || std::mem::take(&mut skip_next) {
            continue;
        }
        if BUILDING_WORDS.contains(&w.as_str()) {
            skip_next = true;
            continue;
        }
        for piece in w.split('-') {
            if piece.chars().count() > 2 && piece.chars().all(char::is_alphabetic) {
                key.words.push(stem(piece));
            }
        }
    }
    Some(key)
}

/// Whether `written`, the [MicrodistrictKey] of a line, names the
/// microdistrict or quarter `osm`, OSM's: the same numbers, and each
/// other word of OSM's name, such as its district, in the line, by
/// its first four letters (`ვაზისუბნის` and `ვაზისუბანი`). Words of
/// the line that OSM's name doesn't have are the town and such.
pub(crate) fn same_microdistrict(written: &MicrodistrictKey, osm: &MicrodistrictKey) -> bool {
    let head = |w: &str| w.chars().take(4).collect::<String>();
    written.micro == osm.micro
        && written.quarter == osm.quarter
        && osm
            .words
            .iter()
            .all(|o| written.words.iter().any(|w| head(w) == head(o)))
}

/// Whether `part`, a part of a line, only names the district of `osm`,
/// as `გლდანი` in `გლდანი, IV მ/რ, კორპუსი #99` for `გლდანის მე-4 მიკრო
/// რაიონი`: it has words, and each is one of OSM's other words, by its
/// first four letters.
pub(crate) fn names_district(part: &str, osm: &MicrodistrictKey) -> bool {
    let head = |w: &str| w.chars().take(4).collect::<String>();
    let words: Vec<String> = micro_words(part).iter().map(|w| stem(w)).collect();
    !words.is_empty()
        && words
            .iter()
            .all(|w| osm.words.iter().any(|o| head(o) == head(w)))
}

/// The number of the building of a Georgian microdistrict address, as
/// a slice of `line`: `99` of `გლდანი, IV მ/რ, კორპუსი #99`, `93` of
/// `გლდანი, მე-4 მკრ. კორპ. 93`, `17/5` of `გლდანი, ა მ/რ, 17/5`, `310` of
/// `Тбилиси, 3А Микрорайон 310`. `None` if no number follows a
/// [BUILDING_WORDS] word or stands alone at the end, or if the line
/// says the place is only near it (`მიმდებარედ`, `მიმდ.`), or the
/// number is a plot's (`ნაკვეთი 14/430`).
pub(crate) fn microdistrict_building(line: &str) -> Option<&str> {
    let line = match line.find('(') {
        Some(i) => &line[..i],
        None => line,
    };
    if line.contains("მიმდ") || line.contains("ნაკვეთ") {
        return None;
    }
    let tokens: Vec<&str> = line
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .collect();
    fn number(t: &str) -> Option<&str> {
        let n = t
            .trim_end_matches('.')
            .trim_start_matches(['#', '№'])
            .trim_start_matches('N');
        is_house_number(n).then_some(n)
    }
    for (i, t) in tokens.iter().enumerate() {
        let word = bare(t);
        if BUILDING_WORDS.contains(&word.as_str()) {
            let next = tokens.get(i + 1)?;
            let next = if NUMBER_SIGNS.contains(next) {
                tokens.get(i + 2)?
            } else {
                next
            };
            return number(next);
        }
    }
    // A number at the end, after the microdistrict.
    let last = tokens.last()?;
    let n = number(last)?;
    let before = tokens.get(tokens.len().checked_sub(2)?)?;
    let after_type = |w: &str| {
        MICRODISTRICT_WORDS.contains(&w) || QUARTER_WORDS.contains(&w) || ordinal(w).is_some()
    };
    (after_type(&bare(before))
        || bare(before).ends_with("microdistrict")
        || NUMBER_SIGNS.contains(before))
    .then_some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(written: &str, osm: &str) -> bool {
        same_georgian_street(&georgian_key(written), &georgian_key(osm))
    }

    #[test]
    fn test_stem() {
        assert_eq!(stem("რუსთაველის"), "რუსთაველ");
        assert_eq!(stem("რუსთაველი"), "რუსთაველ");
        assert_eq!(stem("კოსტავას"), "კოსტავ");
        assert_eq!(stem("კოსტავა"), "კოსტავ");
        assert_eq!(stem("თავისუფლების"), "თავისუფლებ");
        assert_eq!(stem("თავისუფლება"), "თავისუფლებ");
        assert_eq!(stem("javakhetis"), "javakhet");
        assert_eq!(stem("javakheti"), "javakhet");
        assert_eq!(stem("ii"), "ii");
    }

    #[test]
    fn test_same_georgian_street() {
        assert!(same("რუსთაველის ქ.", "შოთა რუსთაველის ქუჩა"));
        assert!(same("ჭავჭავაძის გამზ.", "ილია ჭავჭავაძის გამზირი"));
        assert!(same("ი. ჭავჭავაძის გამზ.", "ილია ჭავჭავაძის გამზირი"));
        assert!(same("ილია ჭავჭავაძის", "ილია ჭავჭავაძის გამზირი"));
        assert!(same("კოსტავა ქ.", "კოსტავას ქუჩა"));
        assert!(same("ქუჩა თავისუფლება", "თავისუფლების ქუჩა"));
        assert!(same("ერეკლე II ქუჩა", "ერეკლე II-ის ქუჩა"));
        assert!(same("ქ. წამებულის გამზ.", "ქეთევან წამებულის გამზირი"));
        assert!(same("Javakhetis Street", "Javakheti Street"));
        assert!(same("Rustaveli str", "Shota Rustaveli Street"));
        assert!(same("Agmashenebeli Alley", "David Aghmashenebeli Alley"));
        assert!(same("ალ. ლობჟანიძის ქ.", "ალექსანდრე ლობჟანიძის ქუჩა"));
        assert!(same("ул. Агмашенебели", "улица Давида Агмашенебели"));
        assert!(!same("რუსთაველის ქ.", "შოთა რუსთაველის გამზირი"));
        assert!(!same("რუსთაველის ქ.", "რუსთაველის II შესახვევი"));
        assert!(!same("აღმაშენებლის ქ.", "მე-3 აღმაშენებლის ქუჩა"));
        assert!(!same("ქ.", "შოთა რუსთაველის ქუჩა"));
        assert!(!same("კორპუსი", "დ ქუჩა, კორპუსი"));
        assert!(!same("ჭავჭავაძის გამზ.", "ილია ჭავჭავაძის II ჩიხი"));
    }

    #[test]
    fn test_georgian_streets() {
        let cases: &[(&str, &[(&str, &str)])] = &[
            ("რუსთაველის ქ. 28", &[("რუსთაველის ქ.", "28")]),
            ("ბათუმი, რუსთაველის ქ. 28", &[("რუსთაველის ქ.", "28")]),
            ("ჭავჭავაძის გამზ. #7", &[("ჭავჭავაძის გამზ.", "7")]),
            ("გამსახურდიას ქ.#23", &[("გამსახურდიას ქ.", "23")]),
            ("ჭავჭავაძის ქ#88", &[("ჭავჭავაძის ქ", "88")]),
            ("ყაზბეგის გამზირი #24 გ", &[("ყაზბეგის გამზირი", "24 გ")]),
            ("კოსტავა ქ.#15 გ", &[("კოსტავა ქ.", "15 გ")]),
            ("ილია ჭავჭავაძის N43", &[("ილია ჭავჭავაძის", "43")]),
            ("თბილისი, შეშელიძის ქუჩა N 25", &[("შეშელიძის ქუჩა", "25")]),
            ("თერჯოლა, რუსთაველის ქ.№68", &[("რუსთაველის ქ.", "68")]),
            (
                "ქალაქი თბილისი, დიმიტრი გულიას ქუჩა, N 22",
                &[("დიმიტრი გულიას ქუჩა", "22")],
            ),
            ("მარტვილი, მშვიდობის ქუჩა, 26", &[("მშვიდობის ქუჩა", "26")]),
            ("ნუცუბიძის ქ. #19 (გაჩერება)", &[("ნუცუბიძის ქ.", "19")]),
            (
                "თბილისი, წმინდა ქეთევან დედოფლის გამზირი №84/86",
                &[("წმინდა ქეთევან დედოფლის გამზირი", "84/86")],
            ),
            ("26 მაისის ქ. 99", &[("26 მაისის ქ.", "99")]),
            ("2 Chovelidze Street", &[("Chovelidze Street", "2")]),
            ("60a Rustaveli Str.", &[("Rustaveli Str.", "60a")]),
            (
                "Tbilisi, Javakhetis Street 122",
                &[("Javakhetis Street", "122")],
            ),
            ("Rustaveli str, 42", &[("Rustaveli str", "42")]),
            (
                "31, Shota Rustaveli Avenue, 0108, Tbilisi, Georgia",
                &[("Shota Rustaveli Avenue", "31")],
            ),
            (
                "29 Sherif Khimshiashvili St, Batumi 6000",
                &[("Sherif Khimshiashvili St", "29")],
            ),
            ("თბილისი, ვარკეთილის 3 მ/რ, კორპუსი 310", &[]),
            ("სოფელი შინდისი", &[]),
            ("რუსთავი, წითელი ხიდის გზატკეცილი 20 კმ.", &[]),
            ("16 km Agmashenebeli Avenue", &[]),
            ("დავით აღმაშენებლის გზატკეცილი, მე-19 კილომეტრი", &[]),
            ("ქობულეთი, ქუჩა თავისუფლების, N23-ის მიმდებარედ", &[]),
        ];
        for (line, want) in cases {
            assert_eq!(georgian_streets(line), *want, "{line}");
        }
    }

    #[test]
    fn test_georgian_house_number() {
        assert_eq!(georgian_house_number("24 გ"), Some("24გ".to_string()));
        assert_eq!(georgian_house_number("148 g"), Some("148g".to_string()));
        assert_eq!(georgian_house_number("24"), None);
    }

    #[test]
    fn test_georgian_village() {
        let village = |line| georgian_village(line).map(|v| (v.names, v.districts));
        assert_eq!(
            village("ბოლნისის რაიონი, სოფელი კაზრეთი"),
            Some((vec!["კაზრეთი", "სოფელი კაზრეთი"], vec!["ბოლნისის რაიონი"]))
        );
        assert_eq!(
            village("რაიონი ხონი, სოფელი კონტუათი"),
            Some((vec!["კონტუათი", "სოფელი კონტუათი"], vec!["რაიონი ხონი"]))
        );
        assert_eq!(
            village("ახმეტის რაიონის სოფელ ქვემო ალვანი"),
            Some((
                vec!["ქვემო ალვანი"],
                vec!["ახმეტის რაიონის სოფელ ქვემო ალვანი"]
            ))
        );
        assert_eq!(
            village(
                "დმანისის რაიონი, სოფელი გუგუთი, საბაჟო გამშვები პუნქტი (საქართველო-სომხეთის საზღვარი)"
            ),
            Some((vec!["გუგუთი", "სოფელი გუგუთი"], vec!["დმანისის რაიონი"]))
        );
        assert_eq!(
            village("თბილისი, აეროპორტის დასახლება"),
            Some((vec!["აეროპორტის დასახლება"], vec![]))
        );
        assert_eq!(village("с. Квитири"), Some((vec!["Квитири"], vec![])));
        assert_eq!(village("с.Мисакциели"), Some((vec!["Мисакциели"], vec![])));
        assert_eq!(village("რუსთაველის ქ. 28"), None);
        assert!(is_georgian_street("ქუჩა ვარძია"));
        assert!(is_georgian_street("მე-2 ქუჩის I ჩიხი"));
        assert!(!is_georgian_street("სოფელი ჭალა"));
        assert_eq!(village("სოფელი"), None);
    }

    #[test]
    fn test_ordinal() {
        assert_eq!(ordinal("IV").as_deref(), Some("4"));
        assert_eq!(ordinal("მე-4").as_deref(), Some("4"));
        assert_eq!(ordinal("მე–5").as_deref(), Some("5"));
        assert_eq!(ordinal("მე-4-ე").as_deref(), Some("4"));
        assert_eq!(ordinal("1-ლი").as_deref(), Some("1"));
        assert_eq!(ordinal("IIIა").as_deref(), Some("3ა"));
        assert_eq!(ordinal("4B").as_deref(), Some("4ბ"));
        assert_eq!(ordinal("XII").as_deref(), Some("12"));
        assert_eq!(ordinal("მე-4ბ").as_deref(), Some("4ბ"));
        assert_eq!(ordinal("გლდანი"), None);
    }

    #[test]
    fn test_microdistrict() {
        let same = |line: &str, osm: &str| {
            same_microdistrict(
                &microdistrict_key(line).unwrap(),
                &microdistrict_key(osm).unwrap(),
            )
        };
        assert!(same(
            "გლდანი, IV მ/რ, კორპუსი #99",
            "გლდანის მე-4 მიკრო რაიონი"
        ));
        assert!(same(
            "გლდანი, მ/რ I, კორპუსი #20ა",
            "გლდანის 1-ლი მიკრო რაიონი"
        ));
        assert!(same("გლდანის 1-ლი მ/რ", "გლდანის 1-ლი მიკრო რაიონი"));
        assert!(same(
            "დიღმის მასივი, მე–5 კვ, კორპ. N1ა",
            "დიღმის მასივი, V კვარტალი"
        ));
        assert!(same(
            "თბილისი, დასახლება ვარკეთილი 3, IV მ/რ",
            "ვარკეთილი-3 IV მიკრო რაიონი"
        ));
        assert!(same("ვაზისუბანი, მე-3 მ/რ", "ვაზისუბნის III მიკრორაიონი"));
        assert!(same("XII მ/რ. #23", "მე-12 მიკრორაიონი"));
        assert!(!same("გლდანი, IV მ/რ", "გლდანის მე-5 მიკრო რაიონი"));
        assert!(!same("გლდანი, IV მ/რ", "მუხიანის მე-4 მიკრო რაიონი"));
        assert!(!same(
            "ვაზისუბნის 3 მ/რ, 2 კვ, კორპ #16",
            "ვაზისუბნის III მიკრორაიონი"
        ));
        assert_eq!(microdistrict_key("რუსთაველის ქ. 28"), None);
        assert_eq!(
            microdistrict_key("თბილისი, მოსკოვის გამზირი, კორპუსი №44"),
            None
        );
    }

    #[test]
    fn test_microdistrict_building() {
        assert_eq!(
            microdistrict_building("გლდანი, IV მ/რ, კორპუსი #99"),
            Some("99")
        );
        assert_eq!(
            microdistrict_building("გლდანი, მე-4 მკრ. კორპ. 93"),
            Some("93")
        );
        assert_eq!(
            microdistrict_building("მუხიანი, მე-2 მ/რ, კორპუსი 8"),
            Some("8")
        );
        assert_eq!(microdistrict_building("გლდანი, ა მ/რ, 17/5"), Some("17/5"));
        assert_eq!(
            microdistrict_building("Tbilisi, III Microdistrict 10"),
            Some("10")
        );
        assert_eq!(
            microdistrict_building("დიღმის მასივი, მე–5 კვ, კორპ. N1ა"),
            Some("1ა")
        );
        assert_eq!(microdistrict_building("ვაზისუბანი, მე-3 მ/რ"), None);
        assert_eq!(
            microdistrict_building("გლდანის 1-ლი მ/რ, მე-13 და მე-14 კორპ. მიმდ."),
            None
        );
        assert_eq!(
            microdistrict_building("XII მ/რ. #23 სკოლის მიმდ. ტერ."),
            None
        );
    }
}
