//! One-line addresses in Cyrillic script, as in Russia, Ukraine,
//! Belarus, Kazakhstan and Bulgaria: `г. Москва, Варшавское шоссе, д.
//! 87`, `Москва, Родниковая улица 5А`, `вул. Космічна, 119 (біля
//! складу)`, `ул. "Витоша" №1`. The general rules of [super::split]
//! don't know the number signs (`д.`, `буд.`, `№`), the letters after
//! a house number (`5А`, `17к2`), or the settlement before the street
//! (`г. Москва`), so these lines get their own rule. See
//! `docs/notes/2026-12-11-address-formats.md`.

/// Words that start a settlement or region, lowercase, without a
/// trailing dot: `г. Москва`, `пгт Уразово`, `с. Лозно`, `м. Київ`,
/// `ж.к. Сердика`. `д` (деревня) counts only if no number follows it,
/// since `д. 87` is a house number.
pub(super) const SETTLEMENT_WORDS: &[&str] = &[
    "аг",
    "агрогородок",
    "аул",
    "г",
    "гор",
    "город",
    "городской",
    "гп",
    "гр",
    "д",
    "дер",
    "деревня",
    "ж",
    "жк",
    "кв",
    "м",
    "місто",
    "п",
    "пгт",
    "пос",
    "поселок",
    "посёлок",
    "рабочий",
    "рп",
    "с",
    "сел",
    "село",
    "селище",
    "слобода",
    "смт",
    "ст",
    "ст-ца",
    "станица",
    "х",
    "хутор",
];

/// Words that end a region or district: `Краснодарский край`, `Динской
/// р-н`, `Орловская обл.`. Lowercase, without a trailing dot.
pub(super) const REGION_WORDS: &[&str] = &[
    "край",
    "обл",
    "область",
    "округ",
    "р-н",
    "район",
    "республика",
];

/// Countries, which some lines start with: `Россия, 392000, Тамбовская
/// обл., …`. Lowercase.
pub(super) const COUNTRIES: &[&str] = &[
    "беларусь",
    "българия",
    "казахстан",
    "россия",
    "україна",
    "украина",
];

/// Words before a house number: `д. 87`, `дом 5`, `буд. 63 А`, `зд.
/// 212`, `№ 14`, and `No 43А`, as Bulgarian lines of `speedy_bg`
/// write it. Lowercase, without a trailing dot.
pub(super) const NUMBER_SIGNS: &[&str] = &[
    "буд",
    "будинок",
    "вл",
    "влд",
    "владение",
    "д",
    "дом",
    "зд",
    "здание",
    "no",
    "соор",
    "сооружение",
    "№",
];

/// Street types that stand before the name, lowercase and without a
/// trailing dot: `ул. Феникс`, `вул. Успенсько-Троїцька`, `бул.
/// България`. A part that starts with a settlement and goes on with
/// one of these, as in `гр. София ул. Феникс No 11` or `м.Конотоп
/// вул. Успенсько-Троїцька`, has its street from there on.
pub(super) const STREET_TYPES: &[&str] = &[
    "бул",
    "булевард",
    "бульв",
    "бульвар",
    "вул",
    "вулиця",
    "пер",
    "переулок",
    "пл",
    "площа",
    "площад",
    "площадь",
    "пр",
    "пр-кт",
    "пр-т",
    "пров",
    "провулок",
    "просп",
    "проспект",
    "ул",
    "улица",
];

/// Words of a building in a part of its own, as in `д. 8, корп. 2` or
/// `д. 3, стр. 1`, with the letter that OSM writes for them in Russia
/// (`8 к2`, `3 с1`). Lowercase, without a trailing dot.
const BUILDING_WORDS: &[(&str, char)] = &[
    ("к", 'к'),
    ("корп", 'к'),
    ("корпус", 'к'),
    ("с", 'с'),
    ("стр", 'с'),
    ("строение", 'с'),
];

/// Words that start something other than a street: an entrance, a
/// room, a floor, a military unit or a kilometre post. Lowercase,
/// without a trailing dot.
const NOT_STREET_WORDS: &[&str] = &[
    "бл",
    "блок",
    "в/ч",
    "км",
    "корп",
    "корпус",
    "кв",
    "литера",
    "лит",
    "оф",
    "офис",
    "під'їзд",
    "під’їзд",
    "под",
    "подъезд",
    "пом",
    "помещение",
    "прим",
    "приміщення",
    "секція",
    "стр",
    "строение",
    "этаж",
];

/// Whether `line` is written in Cyrillic script, as its letters are
/// mostly Cyrillic.
pub(super) fn is_cyrillic(line: &str) -> bool {
    let (mut cyrillic, mut other) = (0, 0);
    for c in line.chars().filter(|c| c.is_alphabetic()) {
        if matches!(c, '\u{0400}'..='\u{04FF}') {
            cyrillic += 1;
        } else {
            other += 1;
        }
    }
    cyrillic > other
}

/// Splits a Cyrillic one-line address into street and house number, or
/// `None` if this rule doesn't apply, so the general rules may try.
///
/// - Notes in brackets are dropped: `вул. Космічна, 119 (біля складу)`,
///   and so are postcodes in square brackets: `гр. Първомай [4270] ул.
///   Цариградска No 43А`.
/// - The line is cut at commas. Settlements and regions (`г. Москва`,
///   `Динской р-н`) are skipped, also when the street follows in the
///   same part (`гр. София ул. Феникс No 11`, `м.Конотоп вул.
///   Успенсько-Троїцька`), and so is a district in capitals before the
///   street (`ОРЛАНДОВЦИ Железопътна №43`).
/// - A part that ends in a house number gives both (`Родниковая улица
///   5А`, `ул. Смърч №20`). Otherwise a part with letters is the street
///   if the next part is a house number alone (`Варшавское шоссе, д.
///   87`, `пр. Академіка Глушкова, 13Б`). After a number sign, a note
///   may follow the number (`ул. Солун №31 до Била`); without one,
///   only words in capitals (`Суходолска 195 ТРИАДА МАРКЕТ АД`).
/// - A house number is digits, then optionally a letter (`5А`, `1 б`),
///   a second part after `/` or `-` (`38/1`, `28-В`), and a building
///   (`17к2`, `54 к3`), as Russian addresses write them in OSM. A
///   building in a part of its own, as in `д. 8, корп. 2`, goes with
///   the house number: `8, корп. 2`, which `conflate` writes `8 к2`
///   (see [osm_house_number]).
pub(super) fn split_cyrillic(line: &str) -> Option<(&str, &str)> {
    if !is_cyrillic(line) {
        return None;
    }
    let segs: Vec<&str> = segments(line)
        .into_iter()
        .map(|seg| {
            // `вул. Алмазна(Погребняка)`, `37 (біля будинку)`
            let seg = seg.find('(').map_or(seg, |open| &seg[..open]);
            seg.trim_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '.'))
        })
        .filter(|s| !s.is_empty())
        .collect();
    for (i, seg) in segs.iter().enumerate() {
        let seg = street_in_part(seg);
        if is_settlement(seg) {
            continue;
        }
        if let Some((street, number)) = street_and_number(seg) {
            return Some((street, with_building(line, number, segs.get(i + 1))));
        }
        if is_street(seg)
            && let Some(number) = segs.get(i + 1).and_then(|next| number_alone(next))
        {
            return Some((seg, with_building(line, number, segs.get(i + 2))));
        }
    }
    None
}

/// The house number at the start of `line[from..]`, as after a road and
/// kilometre: `1` in `МКАД, 106-й километр, 1`, `1, с.1` in `Р-217
/// Кавказ, 344-й километр, 1, с.1`, `1` in `км. 305-й, зд.1`, `4а` in
/// `45-Й Километр 4а`. Parts that are empty or one of `skip`, such as
/// the side of the road (`справа`), come first. `None` if the next
/// other part isn't a house number.
pub(super) fn house_number_from<'a>(line: &'a str, from: usize, skip: &[&str]) -> Option<&'a str> {
    let segs: Vec<&str> = segments(&line[from..])
        .into_iter()
        .map(|seg| {
            seg.trim_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '(' | ')' | '.'))
        })
        .filter(|seg| {
            let word = seg.trim_end_matches('.').to_lowercase();
            !seg.is_empty() && !skip.contains(&word.as_str())
        })
        .collect();
    let number = number_alone(segs.first()?)?;
    Some(with_building(line, number, segs.get(1)))
}

/// The house number `number`, a slice of `line`, together with the
/// building in `next` if that part is one, as in `д. 8, корп. 2` or
/// `д. 3, стр. 1`: then the slice of `line` from the number to the
/// end of the building, `8, корп. 2`.
fn with_building<'a>(line: &'a str, number: &'a str, next: Option<&&'a str>) -> &'a str {
    let Some(next) = next else {
        return number;
    };
    let word = first_word(next);
    let rest = next[next
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(next.len())..]
        .trim_end();
    let is_building = BUILDING_WORDS.iter().any(|(w, _)| *w == word)
        && !rest.is_empty()
        && house_number_len(rest) == rest.len()
        && next[..next.len() - rest.len()]
            .chars()
            .all(|c| c.is_alphabetic() || c == '.' || c.is_whitespace());
    let start = number.as_ptr() as usize - line.as_ptr() as usize;
    let end = next.as_ptr() as usize - line.as_ptr() as usize + next.len();
    if is_building && end > start && line.is_char_boundary(start) && line.is_char_boundary(end) {
        &line[start..end]
    } else {
        number
    }
}

/// `seg` from its street on, if it starts with a settlement or a
/// district that the street follows without a comma: `ул. Феникс No
/// 11` for `гр. София ул. Феникс No 11`, `вул. Успенсько-Троїцька` for
/// `м.Конотоп вул. Успенсько-Троїцька`, and `Железопътна №43` for
/// `ОРЛАНДОВЦИ Железопътна №43`, where the district is in capitals
/// and the street isn't. Otherwise `seg` itself.
fn street_in_part(seg: &str) -> &str {
    let words: Vec<(usize, &str)> = words_at(seg).collect();
    // `гр. София жк Борово ул. Подуево No 1Г`
    // The type must be followed by a name: not `Рабочий пр-кт`, which
    // starts with `рабочий` (посёлок).
    let first = first_word(seg);
    if SETTLEMENT_WORDS.contains(&first.as_str())
        && !(first == "д" && sign_and_number(seg).is_some())
        && let Some(at) = (1..words.len().saturating_sub(1))
            .map(|i| words[i].0)
            .find(|at| STREET_TYPES.contains(&first_word(&seg[*at..]).as_str()))
    {
        return &seg[at..];
    }
    // `ЖК ХРИСТО СМИРНЕНСКИ Иван Димитров-Куклата`, but not `ЖК Дзен-Кварталы`
    // or `СТ Дарьял`, where the capitals are only a type.
    let capitals = words.iter().take_while(|(_, w)| is_capitals(w)).count();
    let letters: usize = words[..capitals]
        .iter()
        .map(|(_, w)| w.chars().filter(|c| c.is_alphabetic()).count())
        .sum();
    if capitals > 0
        && letters >= 4
        && let Some(&(at, word)) = words.get(capitals)
        && is_capitalized(word)
    {
        return &seg[at..];
    }
    seg
}

/// Whether `word` is in Cyrillic capitals, two letters or more, as in
/// `ОРЛАНДОВЦИ` or `ЖК`.
fn is_capitals(word: &str) -> bool {
    let letters = word.chars().filter(|c| c.is_alphabetic());
    letters.clone().count() >= 2
        && letters
            .clone()
            .all(|c| matches!(c, '\u{0400}'..='\u{04FF}'))
        && letters.clone().all(char::is_uppercase)
}

/// Whether `word` starts with a capital and goes on in small letters,
/// as in `Железопътна` or `Иван`.
fn is_capitalized(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next().is_some_and(char::is_uppercase) && chars.any(char::is_lowercase)
}

/// The parts of `line` between commas, except commas in brackets, as
/// in `25А (Перехрестя з Соборною, біля кафе)`. A postcode in square
/// brackets, as in `гр. Първомай [4270] ул. Цариградска`, separates
/// parts as well.
pub(super) fn segments(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0usize, 0);
    let mut square = false;
    for (i, c) in line.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            '[' if depth == 0 && !square => {
                out.push(&line[start..i]);
                square = true;
            }
            ']' if square => {
                square = false;
                start = i + 1;
            }
            ',' if depth == 0 && !square => {
                out.push(&line[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    if !square {
        out.push(&line[start..]);
    }
    out
}

/// The first word of `s`, lowercase and without a trailing dot; the
/// word ends at a dot too, as in `г.Минск`.
pub(super) fn first_word(s: &str) -> String {
    let word = s.split_whitespace().next().unwrap_or("");
    let word = match word.find('.') {
        Some(dot) if dot + 1 < word.len() => &word[..dot],
        _ => word,
    };
    word.trim_end_matches('.').to_lowercase()
}

/// Whether `seg` names a settlement or region, such as `г Курск`,
/// `станица Динская`, `Динской р-н` or `Краснодарский край`.
pub(super) fn is_settlement(seg: &str) -> bool {
    let first = first_word(seg);
    let last = seg
        .split_whitespace()
        .last()
        .unwrap_or("")
        .trim_end_matches('.')
        .to_lowercase();
    if REGION_WORDS.contains(&last.as_str()) || COUNTRIES.contains(&seg.to_lowercase().as_str()) {
        return true;
    }
    // `Рабочий пр-кт` is a street, though `рабочий` (посёлок) may
    // start a settlement.
    if !SETTLEMENT_WORDS.contains(&first.as_str())
        || (seg.split_whitespace().count() > 1 && STREET_TYPES.contains(&last.as_str()))
    {
        return false;
    }
    // `д. 87` is a house number, `д. Низино` a village.
    !(first == "д" && sign_and_number(seg).is_some())
}

/// Words of notes on where to find a place, such as `біля
/// відділення` (near the branch) or `до Била` (next to Billa).
/// Lowercase.
pub(super) const NOTE_WORDS: &[&str] = &[
    "біля",
    "возле",
    "до",
    "зад",
    "около",
    "напротив",
    "пред",
    "примерно",
    "срещу",
];

/// Whether `seg` may be a street: it has letters, doesn't start with a
/// word such as `під'їзд`, `пом.` or a number sign (`д. 141 к 1`), and
/// isn't a note (`біля відділення`).
fn is_street(seg: &str) -> bool {
    seg.chars().any(char::is_alphabetic)
        && !NOT_STREET_WORDS.contains(&first_word(seg).as_str())
        && !seg.contains("в/ч")
        && sign_and_number(seg).is_none()
        && !seg
            .split_whitespace()
            .any(|w| NOTE_WORDS.contains(&w.to_lowercase().as_str()))
}

/// Number signs that may be written without a space before the
/// number, as in `№14` or `вл41`.
const GLUED_SIGNS: &[&str] = &["№", "вл", "влд"];

/// `seg` without a number sign at its start, if one is there and a
/// digit follows: `87` for `д. 87`, `14` for `№14`.
fn sign_and_number(seg: &str) -> Option<&str> {
    let lower = seg.to_lowercase();
    let sign = NUMBER_SIGNS
        .iter()
        .filter(|sign| {
            lower.starts_with(**sign)
                && lower[sign.len()..]
                    .trim_start_matches(|c: char| c == '.' || c.is_whitespace())
                    .starts_with(|c: char| c.is_ascii_digit())
        })
        .max_by_key(|sign| sign.len())?;
    // `lower` has the same length as `seg` for these signs.
    let rest = seg.get(sign.len()..)?;
    let rest = rest.trim_start_matches(|c: char| c == '.' || c.is_whitespace());
    // A sign is a word of its own: `дом 5`, but not `домостроителей 5`.
    // `№` and `вл` (владение, holding) may touch the number: `№14`,
    // `вл41`.
    let gap = &seg[sign.len()..seg.len() - rest.len()];
    (GLUED_SIGNS.contains(sign) || !gap.is_empty()).then_some(rest)
}

/// `seg` as a house number alone, optionally after a number sign: `д.
/// 87`, `буд. 63 А`, `13Б`, `№ 2`.
pub(super) fn number_alone(seg: &str) -> Option<&str> {
    let number = sign_and_number(seg).unwrap_or(seg);
    // `8Б під'їзд №1`: the number, then an entrance or a note. But
    // `1024 км` is a kilometre post.
    let cut = words_at(number).skip(1).find_map(|(at, w)| {
        let w = w.trim_end_matches('.').to_lowercase();
        (NOT_STREET_WORDS.contains(&w.as_str()) || NOTE_WORDS.contains(&w.as_str()))
            .then_some((at, w))
    });
    let number = match cut {
        Some((_, w)) if w == "км" => return None,
        Some((at, _)) => number[..at].trim_end(),
        None => number,
    };
    // A postcode, as in `Россия, 392000, Тамбовская обл.`, has five or
    // six digits.
    let postcode = number.len() >= 5 && number.bytes().all(|b| b.is_ascii_digit());
    (house_number_len(number) == number.len() && !number.is_empty() && !postcode).then_some(number)
}

/// The words of `s`, split at whitespace, with their byte offsets.
pub(super) fn words_at(s: &str) -> impl Iterator<Item = (usize, &str)> {
    s.split_whitespace()
        .map(move |w| (w.as_ptr() as usize - s.as_ptr() as usize, w))
}

/// The street and house number of one part that ends in a number:
/// `Родниковая улица 5А`, `ул. Смърч №20`, `ул Сервантеса 1 к1`. After
/// a number sign, a note may follow the number, as in `ул. Солун №31
/// до Била`, `ул. Феникс No 11 ПЛАТЕН ПАРКИНГ` or `ул. Изгрев
/// №2/Детска градина/`; without a sign, only words in capitals, as in
/// `Суходолска 195 ТРИАДА МАРКЕТ АД`.
fn street_and_number(seg: &str) -> Option<(&str, &str)> {
    let starts = seg
        .char_indices()
        .filter(|&(i, c)| {
            i > 0
                && (c.is_ascii_digit() || c == '№')
                && (seg[..i].ends_with(|p: char| p.is_whitespace() || p == '.' || p == '№')
                    || glued_sign_before(&seg[..i]))
        })
        .map(|(i, _)| i);
    for at in starts {
        let mut street = seg[..at].trim_end();
        // The sign before the number: `д. 5`, `№ 20`, `№20`, `No 11`.
        let before = street.trim_end_matches(|c: char| c == '.' || c.is_whitespace());
        let mut signed = seg[at..].starts_with('№') || before.ends_with('№');
        if let Some(sign) = NUMBER_SIGNS.iter().find(|sign| {
            before.to_lowercase().ends_with(**sign)
                && before[..before.len() - sign.len()]
                    .ends_with(|c: char| c.is_whitespace() || c == ',' || c == '"')
        }) {
            street = &before[..before.len() - sign.len()];
            signed = true;
        }
        let number = seg[at..].trim_start_matches('№').trim_start();
        let number_start = seg.len() - number.len();
        let len = house_number_len(number);
        // Without a sign, a note in capitals tells only if the street
        // isn't in capitals too, as in `ГАЗИАНТЕП ЁЛУ УЗЕРИ 2 КМ.`.
        let lowercase = street.chars().any(char::is_lowercase);
        if len == 0
            || (len != number.len()
                && !((signed || lowercase) && is_note_after_number(&number[len..], signed)))
        {
            continue;
        }
        let number = number[..len].trim_end();
        let street = street.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '"'));
        let last = street
            .split_whitespace()
            .last()
            .unwrap_or("")
            .trim_end_matches('.')
            .to_lowercase();
        let postcode = number.len() >= 5 && number.bytes().all(|b| b.is_ascii_digit());
        let km = street
            .split_whitespace()
            .any(|w| w.trim_end_matches('.').to_lowercase() == "км");
        // `ул. 10 No 23` names its street by a number; without a sign,
        // `ул. 40 Лет Победы 5` could be cut anywhere.
        if is_street(street)
            && !postcode
            && !km
            && !is_settlement(street)
            && !NUMBER_SIGNS.contains(&street.trim_end_matches('.').to_lowercase().as_str())
            && !NOT_STREET_WORDS.contains(&last.as_str())
            && (signed
                || !street
                    .trim_end_matches('.')
                    .ends_with(|c: char| c.is_ascii_digit()))
            && !STREET_TYPES.contains(&street.trim_end_matches('.').to_lowercase().as_str())
        {
            return Some((street, &seg[number_start..number_start + number.len()]));
        }
        return None;
    }
    None
}

/// Whether `before` ends with a number sign that may touch its number,
/// as `вл` does in `Осташковское Шоссе вл22с1/1`, written as a word of
/// its own.
fn glued_sign_before(before: &str) -> bool {
    let lower = before.to_lowercase();
    GLUED_SIGNS.iter().any(|sign| {
        *sign != "№"
            && lower.ends_with(sign)
            && lower[..lower.len() - sign.len()].ends_with(|c: char| c.is_whitespace() || c == ',')
    })
}

/// Whether `tail`, what follows a house number in the same part, is a
/// note that may be cut off: after a number sign, a note in words (`
/// до Била`, ` ПЛАТЕН ПАРКИНГ`, ` - Лидл`, `/Детска градина/`, ` ет.
/// -2`); without one, only words in capitals (` ТРИАДА МАРКЕТ АД`).
/// Never another number, as in `19/2-12` or `5 6`, or a kilometre.
fn is_note_after_number(tail: &str, signed: bool) -> bool {
    let words: Vec<&str> = tail.split_whitespace().collect();
    let Some(first) = words.first() else {
        return true;
    };
    if words
        .iter()
        .any(|w| w.trim_end_matches('.').to_lowercase() == "км")
    {
        return false;
    }
    if !signed {
        return tail.starts_with(char::is_whitespace) && words.iter().all(|w| is_capitals(w));
    }
    match tail.chars().next() {
        // `№2/Детска градина/`, but not `16/1` or `2/Б`.
        Some('/') => tail[1..].chars().take_while(|c| c.is_alphabetic()).count() >= 2,
        Some(c) if c.is_whitespace() => {
            let first = first.trim_start_matches(['-', '–', '/', '(']);
            first.is_empty() || first.starts_with(|c: char| c.is_alphabetic())
        }
        _ => false,
    }
}

/// Words that start a housing estate in Bulgaria, lowercase: `ж.к.
/// Люлин 4`, `жк Борово`, `кв. Обеля`, `к-с "Златен рог"`. Longer
/// spellings come first.
const ESTATE_PREFIXES: &[&str] = &[
    "жилищен комплекс",
    "комплекс",
    "квартал",
    "ж.к.",
    "ж.к",
    "жк.",
    "жк",
    "кв.",
    "кв",
    "к-с",
];

/// The folded first words of an estate's name that [estate_key] drops:
/// the [ESTATE_PREFIXES] as [crate::matchers::street::match_key] folds
/// them.
const ESTATE_KEY_PREFIXES: &[&str] = &[
    "жилищен комплекс ",
    "комплекс ",
    "квартал ",
    "ж к ",
    "жк ",
    "кв ",
    "к с ",
];

/// The match key `key` of an estate's name without the word that says
/// it is an estate: `люлин 4` for `ж к люлин 4`, the key of `ж.к.
/// Люлин 4`. `None` if `key` doesn't start with such a word.
/// Addresses write the word in many ways, or leave it out, and so do
/// OSM's names: `ж.к. Младост 1`, `жк. Люлин 4`, `Люлин 4`.
pub(crate) fn estate_key(key: &str) -> Option<&str> {
    ESTATE_KEY_PREFIXES
        .iter()
        .find_map(|p| key.strip_prefix(p))
        .filter(|rest| !rest.is_empty())
}

/// Splits a line that names a block in a Bulgarian housing estate
/// (*жилищен комплекс*), such as `ж.к. Люлин 4, бл. 417` or `гр. София
/// жк Младост 4 бл. 488 вх. Б`, into the estate as written (`ж.к. Люлин
/// 4`) and the block as written (`бл. 417`; see [block_number]). These addresses have no street:
/// OSM puts the estate in `addr:place` and the block in
/// `addr:housenumber`, as `бл. 417`.
///
/// The estate starts with one of the [ESTATE_PREFIXES], after any
/// settlement, and the block follows it, in the same part or the next,
/// after `бл.` or `блок`. Entrances, floors and notes after the block
/// (`вх. Б`, `партер`) are left out. A line with a street between the
/// estate and the block, as in `жк Левски ул. Могилите бл. 2Б`, gives
/// `None`.
pub(super) fn split_estate_block(line: &str) -> Option<(&str, &str)> {
    if !is_cyrillic(line) {
        return None;
    }
    let segs = bare_segments(line);
    for (i, seg) in segs.iter().enumerate() {
        let Some(start) = estate_start(seg) else {
            continue;
        };
        let estate = &seg[start..];
        // The block in the same part, as in `ж.к. Обеля 2 бл. 208 вх. А`.
        if let Some((at, block)) = block_in(estate) {
            let name = estate[..at].trim_end_matches(|c: char| {
                c.is_whitespace() || matches!(c, ',' | '"' | '„' | '“' | '”')
            });
            return estate_name_ok(name).then_some((name, block));
        }
        let next = segs.get(i + 1)?;
        let (at, block) = block_in(next)?;
        return (at == 0 && estate_name_ok(estate)).then_some((estate, block));
    }
    None
}

/// The [segments] of `line` without notes in brackets and without the
/// quotes around them, leaving out empty ones.
fn bare_segments(line: &str) -> Vec<&str> {
    segments(line)
        .into_iter()
        .map(|seg| {
            let seg = seg.find('(').map_or(seg, |open| &seg[..open]);
            seg.trim_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '„' | '“' | '”'))
        })
        .filter(|s| !s.is_empty())
        .collect()
}

/// Splits a Bulgarian line that names a block on a street, such as
/// `ул. Петко Каравелов, бл.20` or `бул. Македония бл.51`, into the
/// street as written (`ул. Петко Каравелов`) and the block as written
/// (`бл.20`; see [block_number]). OSM Bulgaria tags these with the
/// street in `addr:street` and the block in `addr:housenumber`, as
/// `бл. 20`; see "Blocks on a street" in
/// `docs/notes/2026-12-11-address-formats.md`.
///
/// The street starts with one of the [STREET_TYPES], maybe after a
/// settlement or a housing estate (`ж.к. "Борово", ул. "Ген. Ст.
/// Тошев", бл.223А`), and the block follows it, in the same part or
/// the next. Entrances and notes after the block (`вх. В`) are left
/// out. A street that ends in a number, as in `бул. Тодор Каблешков 18,
/// бл. 5`, gives `None`: such a line has a house number and a block,
/// which OSM tags in several ways. So does a line with two streets (`ул.
/// Бригадирска и ул. Млада гвардия, бл.214`), two blocks (`бл. 46 и
/// бл.44`) or a note (`до бл. 19`).
pub(super) fn split_street_block(line: &str) -> Option<(&str, &str)> {
    if !is_cyrillic(line) {
        return None;
    }
    let segs = bare_segments(line);
    for (i, seg) in segs.iter().enumerate() {
        let Some((at, block)) = block_in(seg) else {
            continue;
        };
        let tail = &seg[at + block.len()..];
        if block_in(tail).is_some() || first_word(tail) == "и" {
            return None;
        }
        let part = match at {
            0 => segs.get(i.checked_sub(1)?)?,
            _ => &seg[..at],
        };
        // `А1; ул. Млада гвардия`, as `ecopack_bg` writes its zones.
        let part = part.rsplit(';').next().unwrap_or(part);
        let street = street_from(part)?.trim_end_matches(|c: char| {
            c.is_whitespace() || matches!(c, ',' | '"' | '„' | '“' | '”')
        });
        return street_name_ok(street).then_some((street, block));
    }
    None
}

/// `part` from the first of its first four words that is one of the
/// [STREET_TYPES] on: `ул. Ген. Асен Николов` for `ЖК ЛЮЛИН 9 ул. Ген.
/// Асен Николов`.
fn street_from(part: &str) -> Option<&str> {
    words_at(part)
        .take(4)
        .find(|&(at, _)| STREET_TYPES.contains(&first_word(&part[at..]).as_str()))
        .map(|(at, _)| &part[at..])
}

/// Whether `street`, which starts with one of the [STREET_TYPES],
/// names a single street with no house number: letters after the
/// type, no number at the end (`бул. Тодор Каблешков 18`, `ул.
/// Антим1`), and no number sign, block, note or second street in it.
/// An `и` may be in the name, as in `ул. Св. Св. Кирил и Методий`.
fn street_name_ok(street: &str) -> bool {
    let rest: Vec<&str> = street.split_whitespace().skip(1).collect();
    let name_letters = street
        .split_once(|c: char| c.is_whitespace() || c == '.')
        .map_or(0, |(_, name)| {
            name.chars().filter(|c| c.is_alphabetic()).count()
        });
    name_letters > 2
        && !street
            .split_whitespace()
            .last()
            .is_some_and(|w| w.chars().any(|c| c.is_ascii_digit()))
        && !rest.iter().any(|w| {
            let w = first_word(w);
            STREET_TYPES.contains(&w.as_str())
                || NUMBER_SIGNS.contains(&w.as_str())
                || NOTE_WORDS.contains(&w.as_str())
                || w.starts_with('№')
                || matches!(w.as_str(), "между" | "бл" | "блок")
        })
}

/// The byte offset in `seg` where an estate starts: at its start, or
/// after a settlement, as in `гр. София жк Борово`.
fn estate_start(seg: &str) -> Option<usize> {
    let words: Vec<(usize, &str)> = words_at(seg).collect();
    for (n, &(at, _)) in words.iter().enumerate() {
        let lower = seg[at..].to_lowercase();
        let prefix = ESTATE_PREFIXES.iter().find(|p| {
            lower.starts_with(**p)
                && lower[p.len()..].chars().next().is_some_and(|c| {
                    c.is_whitespace() || matches!(c, '"' | '„' | '“') || c.is_uppercase()
                })
        });
        if prefix.is_some() {
            return Some(at);
        }
        // Only a settlement may come before the estate.
        if n == 0 && !SETTLEMENT_WORDS.contains(&first_word(seg).as_str()) {
            return None;
        }
        if n > 2 {
            return None;
        }
    }
    None
}

/// Whether `name`, an estate with its prefix, names one: a word with a
/// letter after the prefix, and no street type (`жк Левски ул.
/// Могилите`), number sign or note (`жк. Чародейка Юг до бл.211`, next
/// to block 211) in it. Nor a name in capitals that goes on in small
/// letters, as in `ЖК ЗОНА Б-5 Александър Стамболийски`, where a street
/// follows the estate.
fn estate_name_ok(name: &str) -> bool {
    let rest: Vec<&str> = name.split_whitespace().skip(1).collect();
    let capitals = rest.iter().any(|w| is_capitals(w));
    let small = rest.iter().any(|w| is_capitalized(w));
    name.chars().filter(|c| c.is_alphabetic()).count() > 3
        && !(capitals && small)
        && !rest.iter().any(|w| {
            let w = first_word(w);
            STREET_TYPES.contains(&w.as_str())
                || NUMBER_SIGNS.contains(&w.as_str())
                || NOTE_WORDS.contains(&w.as_str())
                || matches!(w.as_str(), "между" | "и")
        })
}

/// The block in `s`, after `бл.`, `бл`, `блок` or `блок.`, maybe with
/// `№`: the byte offset in `s` where the block word starts, and the
/// block from that word to the end of its number, such as `бл. 417` or
/// `бл.15А`.
fn block_in(s: &str) -> Option<(usize, &str)> {
    for (at, word) in words_at(s) {
        let lower = word.to_lowercase();
        let Some(rest) = ["блок", "бл"].iter().find_map(|w| lower.strip_prefix(w)) else {
            continue;
        };
        // `блок.64`, `бл.129`, `бл. 15`, `бл. №16`
        if !rest.is_empty()
            && !rest.starts_with(['.', '№'])
            && !rest.starts_with(|c: char| c.is_ascii_digit())
        {
            continue;
        }
        let word_len = word.len() - rest.len();
        let after = s[at + word_len..]
            .trim_start_matches(|c: char| c == '.' || c == '№' || c.is_whitespace());
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        // `бл.15А`, `бл. 23 А`, `бл.1 В,`, and `бл. 80Б.` at the end.
        let mut end = digits;
        let rest = &after[digits..];
        let spaced = rest.strip_prefix(' ').unwrap_or(rest);
        let mut chars = spaced.chars();
        if let Some(c) = chars.next()
            && c.is_alphabetic()
            && !(spaced.len() < rest.len() && c == 'и')
            && !chars.next().is_some_and(|n| {
                n.is_alphabetic() || (n == '.' && !chars.as_str().trim().is_empty())
            })
        {
            end += rest.len() - spaced.len() + c.len_utf8();
        }
        let tail = &after[end..];
        // `бл. 15-17`, `бл. 2/3`: not one block.
        if tail.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '/')) {
            return None;
        }
        // `бл.38 и 39`, `БЛ. 5 И 6`: two blocks, not block `38и`.
        if is_and_number(&after[digits..]) {
            return None;
        }
        let end = s.len() - after.len() + end;
        return Some((at, &s[at..end]));
    }
    None
}

/// Whether `s`, what follows the digits of a block, joins another
/// number with "and": ` и 39` in `бл.38 и 39`, ` И 6` in `БЛ. 5 И 6`.
fn is_and_number(s: &str) -> bool {
    let mut words = s.split_whitespace();
    s.starts_with(char::is_whitespace)
        && words.next().is_some_and(|w| w == "и" || w == "И")
        && words
            .next()
            .is_some_and(|w| w.starts_with(|c: char| c.is_ascii_digit()))
}

/// The number of a block as [split_estate_block] gives it: `417` for
/// `бл. 417`, `129` for `бл.129`, `16` for `бл. №16`.
pub(crate) fn block_number(block: &str) -> &str {
    block.trim_start_matches(|c: char| !c.is_ascii_digit())
}

/// Words and phrases that name a rural settlement in Russia, Belarus,
/// Ukraine and Kazakhstan, lowercase, without a trailing dot: `деревня
/// Мотяково`, `посёлок Углово`, `село Еганово`, `пгт Балтаси`. Longer
/// phrases come first. Cities (`г.`) and housing estates (`ж.к.`)
/// are not among them: their addresses have streets.
const VILLAGE_WORDS: &[&str] = &[
    "посёлок городского типа",
    "поселок городского типа",
    "рабочий посёлок",
    "рабочий поселок",
    "городской посёлок",
    "городской поселок",
    "агрогородок",
    "деревня",
    "п.г.т",
    "посёлок",
    "поселок",
    "селище",
    "слобода",
    "станица",
    "хутор",
    "село",
    "ст-ца",
    "аул",
    "дер",
    "пгт",
    "пос",
    "сел",
    "смт",
    "аг",
    "гп",
    "рп",
    "д",
    "п",
    "с",
    "х",
];

/// The folded first words of a settlement's name that [village_key]
/// drops: the [VILLAGE_WORDS] as [crate::matchers::street::match_key]
/// folds them, with `ё` as `е` and `й` as `и`.
const VILLAGE_KEY_PREFIXES: &[&str] = &[
    "поселок городского типа ",
    "рабочии поселок ",
    "городскои поселок ",
    "агрогородок ",
    "деревня ",
    "п г т ",
    "поселок ",
    "селище ",
    "слобода ",
    "станица ",
    "хутор ",
    "село ",
    "ст ца ",
    "аул ",
    "дер ",
    "пгт ",
    "пос ",
    "сел ",
    "смт ",
    "аг ",
    "гп ",
    "рп ",
    "д ",
    "п ",
    "с ",
    "х ",
];

/// The match key `key` of a settlement's name without the word that
/// says what kind of settlement it is: `мотяково` for `деревня
/// мотяково`, the key of `Деревня Мотяково`. `None` if `key` doesn't
/// start with such a word. OSM names villages without it (`Мотяково`),
/// and so does `addr:place` there, but some names keep it (`посёлок
/// Калинина`).
pub(crate) fn village_key(key: &str) -> Option<&str> {
    VILLAGE_KEY_PREFIXES
        .iter()
        .find_map(|p| key.strip_prefix(p))
        .filter(|rest| !rest.is_empty())
}

/// Words in a settlement's name that say it isn't one, but a street,
/// a microdistrict, a garden association or a road: `Посёлок Спартак
/// улица`, `посёлок Малиновка, Квартал № 1 4`. Lowercase, without a
/// trailing dot.
const NOT_VILLAGE_WORDS: &[&str] = &[
    "бульвар",
    "вулиця",
    "днп",
    "квартал",
    "км",
    "линия",
    "м-н",
    "микрорайон",
    "мкр",
    "набережная",
    "переулок",
    "площадь",
    "проезд",
    "проспект",
    "снт",
    "территория",
    "тер",
    "тупик",
    "улица",
    "ул",
    "шоссе",
];

/// Splits a line that names a village and a house number, but no
/// street, into the village as written (`Деревня Мотяково`) and the
/// house number as written (`6а`). In Russia, villages without streets
/// number their houses directly, and OSM tags the village in
/// `addr:place` with `addr:housenumber`
/// ([brawer/osmdiffs#1221](https://github.com/brawer/osmdiffs/issues/1221)):
///
/// - `деревня Мотяково, Деревня Мотяково 6а`: the village and the
///   number in one part, after the same village or a region.
/// - `деревня Троицкое, 2Ас1`, `Щеглово, посёлок Щеглово, 35.`,
///   `поселок Развилка, д 1/2`: the village, then the number alone.
/// - `Село Дубна с19`, `деревня Шарапово, уч22`: a structure or plot
///   instead of a house number, as OSM writes it there.
///
/// The village starts with one of the [VILLAGE_WORDS], and its name
/// has a word with letters, and none of the [NOT_VILLAGE_WORDS]. The
/// number must end the line. `None` if the line has a street before
/// the village, as in `вул. Спортивна, с. Чагор, 12-А`, or anything
/// else after it, so the general rules may try.
pub(super) fn split_village_number(line: &str) -> Option<(&str, &str)> {
    if !is_cyrillic(line) {
        return None;
    }
    let segs: Vec<&str> = segments(line)
        .into_iter()
        .map(|seg| {
            // `д Боталово (Ситниковский с/с)`
            let seg = seg.find('(').map_or(seg, |open| &seg[..open]);
            seg.trim_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '.' | '«' | '»'))
        })
        .filter(|s| !s.is_empty())
        .collect();
    let (last, before) = segs.split_last()?;
    // `вул. Спортивна, с. Чагор, 12-А`: the village is the
    // settlement of a street.
    let street_before = |parts: &[&str]| {
        parts.iter().any(|seg| {
            seg.split_whitespace().any(|w| {
                let w = first_word(w);
                STREET_TYPES.contains(&w.as_str()) || NOT_VILLAGE_WORDS.contains(&w.as_str())
            })
        })
    };
    // `Деревня Мотяково 6а`
    if let Some((village, number)) = village_and_number(last) {
        return (!street_before(before)).then_some((village, number));
    }
    // `посёлок Щеглово, 35`, `деревня Шарапово, уч22`
    let number = number_alone(last).or_else(|| structure_number(last).then_some(*last))?;
    let (village, before) = before.split_last()?;
    (village_name(village) && !street_before(before)).then_some((village, number))
}

/// Words that OSM writes before the number of a structure or plot
/// without a house number of its own, as in `с1`, `вл4` or `уч22`
/// (in Moscow Oblast, about a thousand `addr:housenumber` values with
/// `addr:place`). Lowercase; `с` (строение) last.
const STRUCTURE_SIGNS: &[&str] = &["соор", "вл", "уч", "с"];

/// Whether `word` is the number of a structure or plot, glued to its
/// sign as OSM writes it: `с19`, `вл1`, `уч24`, `с233/2`.
fn structure_number(word: &str) -> bool {
    let lower = word.to_lowercase();
    STRUCTURE_SIGNS.iter().any(|sign| {
        lower.strip_prefix(sign).is_some_and(|rest| {
            rest.starts_with(|c: char| c.is_ascii_digit()) && house_number_len(rest) == rest.len()
        })
    })
}

/// The village and house number of one part, as in `Деревня Мотяково
/// 6а` or `п Горки-10 30а`: the number is the last word, or the last
/// two (`1 б`), or a structure (`Село Дубна с19`; see
/// [structure_number]).
fn village_and_number(seg: &str) -> Option<(&str, &str)> {
    let words: Vec<(usize, &str)> = words_at(seg).collect();
    let n = words.len();
    for take in [1, 2] {
        let Some(&(at, first)) = n.checked_sub(take).and_then(|i| words.get(i)) else {
            continue;
        };
        let number = &seg[at..];
        let numbered = first.starts_with(|c: char| c.is_ascii_digit())
            && house_number_len(number) == number.len();
        if !numbered && !(take == 1 && structure_number(number)) {
            continue;
        }
        let village = seg[..at].trim_end_matches(|c: char| c.is_whitespace() || c == ',');
        if village_name(village) {
            return Some((village, number));
        }
    }
    None
}

/// Whether `seg` names a village: one of the [VILLAGE_WORDS], then a
/// name with letters and none of the [NOT_VILLAGE_WORDS], as in
/// `Деревня Мотяково`, `посёлок городского типа Балтаси` or `п.
/// Горки-10`.
fn village_name(seg: &str) -> bool {
    let lower = seg.to_lowercase();
    let Some(word) = VILLAGE_WORDS.iter().find(|w| {
        lower.starts_with(**w)
            && lower[w.len()..]
                .chars()
                .next()
                .is_some_and(|c| c.is_whitespace() || c == '.')
    }) else {
        return false;
    };
    let name = seg[word.len()..].trim_start_matches(|c: char| c.is_whitespace() || c == '.');
    // `д. Низино`, but not the initial of `С.Волкова` (S. Volkova
    // Street), nor `с лев. стор.` (on the left side).
    if word.chars().count() == 1
        && (seg.starts_with(char::is_uppercase)
            || !name.starts_with(|c: char| c.is_uppercase() || c.is_ascii_digit()))
    {
        return false;
    }
    let has_letters = name.split_whitespace().any(|w| {
        w.chars().filter(|c| c.is_alphabetic()).count() > 1
            && w.starts_with(|c: char| c.is_alphabetic() || c == '«' || c == '"')
    });
    // `Посёлок Сосны 20 2`, `деревня Бунчиха 10Г, 1`: which number is
    // the house's?
    let ends_in_number = name
        .split_whitespace()
        .last()
        .is_some_and(|w| w.starts_with(|c: char| c.is_ascii_digit()));
    has_letters
        && !ends_in_number
        && !name.contains(['/', '"', '«', '»'])
        && name.split_whitespace().count() <= 5
        && !name.split_whitespace().any(|w| {
            let w = first_word(w);
            NOT_VILLAGE_WORDS.contains(&w.as_str())
                || STREET_TYPES.contains(&w.as_str())
                // `село Боршева Раменского Района МО`
                || REGION_WORDS.contains(&w.as_str())
                || matches!(w.as_str(), "р-на" | "района")
                || NUMBER_SIGNS.contains(&w.as_str())
        })
}

/// Countries whose house numbers [osm_house_number] writes as OSM
/// does there.
const HOUSE_NUMBER_COUNTRIES: &[&str] = &["BG", "BY", "KZ", "RU", "UA"];

/// `housenumber` as OSM mostly writes house numbers in `country`, or
/// `None` if it isn't one we know how to write, or `country` isn't
/// one of [HOUSE_NUMBER_COUNTRIES]. Of the house numbers of OSM
/// features that matched an ATP feature in release 2026-12-09:
///
/// - A Cyrillic letter is a capital, written right after the number:
///   `53Б`, not `53б` or `53 б` (3,157 against 28 and 3 in Russia).
///   In Ukraine, a hyphen goes before it: `57-Г` (864 against 153).
/// - A building is ` к` or ` с` and its number, after a space: `46
///   к1`, `3 с1` (758 against 18 in Russia), also when the line wrote
///   `корп.`, `корпус`, `стр.` or `строение`, or put the building in
///   a part of its own: `8, корп. 2` becomes `8 к2`.
///
/// Numbers with a second part, such as `38/1` or `16-Г/1`, keep it as
/// written.
pub(crate) fn osm_house_number(housenumber: &str, country: &str) -> Option<String> {
    if !HOUSE_NUMBER_COUNTRIES.contains(&country) {
        return None;
    }
    let chars: Vec<char> = housenumber.trim().trim_end_matches('.').chars().collect();
    let at = |i: usize| chars.get(i).copied();
    let digits = |mut i: usize| {
        while at(i).is_some_and(|c| c.is_ascii_digit()) {
            i += 1;
        }
        i
    };
    let cyrillic = |c: char| matches!(c, '\u{0400}'..='\u{04FF}');
    let mut out = String::new();
    let mut i = digits(0);
    if i == 0 {
        return None;
    }
    out.extend(&chars[..i]);
    // `38/1`, `16-Г/1`; `5\5` is a mistyped `5/5`.
    let slash = |c: char| if c == '\\' { '/' } else { c };
    let mut second = false;
    if matches!(at(i), Some('/' | '\\' | '-')) && digits(i + 1) > i + 1 {
        let end = digits(i + 1);
        out.extend(chars[i..end].iter().copied().map(slash));
        i = end;
        second = true;
    }
    // The letter: `53б`, `53 б`, `57-г`.
    let mut j = i;
    if matches!(at(j), Some(' ' | '-')) {
        j += 1;
    }
    // A building word with its number, as in `12с1` or `46 к1`, is no
    // letter; `12 с` is.
    let building_here = |j: usize| {
        building_at(&chars, j).is_some_and(|(_, mut k)| {
            while matches!(at(k), Some(' ' | '.')) {
                k += 1;
            }
            at(k).is_some_and(|c| c.is_ascii_digit())
        })
    };
    if let Some(letter) = at(j).filter(|&c| cyrillic(c) && c.is_alphabetic())
        && (!at(j + 1).is_some_and(char::is_alphabetic) || building_here(j + 1))
        && !building_here(j)
    {
        let separator = if country == "UA" && !second { "-" } else { "" };
        out.push_str(separator);
        out.extend(letter.to_uppercase());
        i = j + 1;
        // `16-Г/1`
        if matches!(at(i), Some('/' | '\\')) && digits(i + 1) > i + 1 {
            let end = digits(i + 1);
            out.extend(chars[i..end].iter().copied().map(slash));
            i = end;
        }
    } else if j == i + 1 && at(i) == Some('-') {
        return None;
    }
    // Buildings: `к2`, ` корп. 2`, `, стр. 1`, ` к 1Б`.
    while i < chars.len() {
        while matches!(at(i), Some(' ' | ',' | '.')) {
            i += 1;
        }
        let (kind, end) = building_at(&chars, i)?;
        let mut k = end;
        while matches!(at(k), Some(' ' | '.')) {
            k += 1;
        }
        let number_end = digits(k);
        if number_end == k {
            return None;
        }
        out.push(' ');
        out.push(kind);
        out.extend(&chars[k..number_end]);
        i = number_end;
        // `к2А`, but not the `с` of `к5с2`.
        if let Some(letter) = at(i).filter(|&c| cyrillic(c) && c.is_alphabetic())
            && !at(i + 1).is_some_and(|c| c.is_alphabetic() || c.is_ascii_digit())
        {
            out.extend(letter.to_uppercase());
            i += 1;
        }
        while matches!(at(i), Some(' ' | '.')) && i + 1 >= chars.len() {
            i += 1;
        }
    }
    Some(out)
}

/// The building word at `chars[i..]`, as [BUILDING_WORDS] has it, and
/// the index after it; `None` if there is none, or it goes on with
/// more letters (`корпусе`).
fn building_at(chars: &[char], i: usize) -> Option<(char, usize)> {
    let word: String = chars[i.min(chars.len())..]
        .iter()
        .take_while(|c| c.is_alphabetic())
        .flat_map(|c| c.to_lowercase())
        .collect();
    let (w, kind) = BUILDING_WORDS.iter().find(|(w, _)| *w == word)?;
    Some((*kind, i + w.chars().count()))
}

/// The length in bytes of the house number at the start of `s`, or 0:
/// digits, then optionally a letter, written with or without a space
/// (`5А`, `1 б`), then optionally `/` or `-` and digits or a letter
/// (`38/1`, `28-В`, `2/1Б`, `16-Г/1`; `5\5` for `5/5`), then up to two buildings after
/// `к`, `с` or `стр` (`17к2`, `54 к3`, `25Ак1`, `13к5с2`, `д 3 стр
/// 1`), as Russian addresses write them in OSM. `6-я` is an ordinal, as
/// in `линия 6-я`, not a house number.
fn house_number_len(s: &str) -> usize {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let at = |i: usize| chars.get(i).map(|&(_, c)| c);
    let alpha = |i: usize| at(i).is_some_and(char::is_alphabetic);
    let digits = |mut i: usize| {
        while at(i).is_some_and(|c| c.is_ascii_digit()) {
            i += 1;
        }
        i
    };
    // A building after `i`: `к2`, ` к3`, `к 1`, `с1`, ` стр 1`, with an
    // optional letter; the index after it.
    let building = |i: usize| -> Option<usize> {
        let mut j = if at(i) == Some(' ') { i + 1 } else { i };
        let lower = |k: usize| at(k).map(|c| c.to_lowercase().next().unwrap_or(c));
        let word: String = (j..j + 8).map_while(lower).collect();
        let w = ["строение", "стр", "корпус", "корп", "к", "с"]
            .iter()
            .find(|w| word.starts_with(**w))?;
        j += w.chars().count();
        if at(j) == Some('.') {
            j += 1;
        }
        if at(j) == Some(' ') {
            j += 1;
        }
        let end = digits(j);
        // `к2А`, but not the `с` of `к5с2`.
        let letter_after =
            alpha(end) && !alpha(end + 1) && !at(end + 1).is_some_and(|c| c.is_ascii_digit());
        (end > j).then_some(if letter_after { end + 1 } else { end })
    };
    // A single letter, not followed by another letter unless that
    // starts a building, as in `25Ак1`.
    let letter = |i: usize| alpha(i) && (!alpha(i + 1) || building(i + 1).is_some());
    let byte = |i: usize| chars.get(i).map_or(s.len(), |&(b, _)| b);
    let mut i = digits(0);
    if i == 0 {
        return 0;
    }
    if at(i) == Some('-') && matches!(at(i + 1), Some('я' | 'й' | 'е' | 'Я' | 'Й')) {
        return 0;
    }
    if building(i).is_none() && at(i) == Some(' ') && letter(i + 1) {
        // `1 б`, but not `105 з-п`, `56 и ул. Кирил и Методий` (56 and
        // Kiril i Metodiy Street) or `19 с ул. Неофит Бозвели` (19 at
        // the corner with …).
        return match at(i + 2) {
            None => byte(i + 2),
            Some(' ') if !matches!(at(i + 1), Some('и' | 'И' | 'с' | 'С')) => byte(i + 2),
            Some(' ') => byte(i),
            _ => 0,
        };
    }
    if building(i).is_none() && letter(i) {
        i += 1;
    }
    if matches!(at(i), Some('/' | '\\' | '-')) {
        let j = digits(i + 1);
        if j > i + 1 {
            i = j;
            if building(i).is_none() && letter(i) {
                i += 1;
            }
        } else if letter(i + 1) {
            i += 2;
            if matches!(at(i), Some('/' | '\\')) && digits(i + 1) > i + 1 {
                i = digits(i + 1);
            }
        }
    }
    for _ in 0..2 {
        if let Some(end) = building(i) {
            i = end;
        }
    }
    // `72ак2/1`
    if matches!(at(i), Some('/' | '\\')) && digits(i + 1) > i + 1 {
        i = digits(i + 1);
    }
    byte(i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russian() {
        let s = split_cyrillic;
        assert_eq!(
            s("г. Москва, Варшавское шоссе, д. 87"),
            Some(("Варшавское шоссе", "87"))
        );
        assert_eq!(
            s("г Курск, ул Карла Маркса, д 68"),
            Some(("ул Карла Маркса", "68"))
        );
        assert_eq!(
            s("Москва, Родниковая улица 5А"),
            Some(("Родниковая улица", "5А"))
        );
        assert_eq!(
            s("Сыктывкар, ул. Коммунистическая, д.38/1"),
            Some(("ул. Коммунистическая", "38/1"))
        );
        assert_eq!(
            s("Краснодарский край, Динской р-н, станица Динская, ул. Железнодорожная, д. 121А"),
            Some(("ул. Железнодорожная", "121А"))
        );
        assert_eq!(
            s("Санкт-Петербург, Проспект Науки 17к2"),
            Some(("Проспект Науки", "17к2"))
        );
        assert_eq!(
            s("Санкт-Петербург, Проспект Авиаконструкторов 54 к3"),
            Some(("Проспект Авиаконструкторов", "54 к3"))
        );
        assert_eq!(
            s("ул. 40 Лет Победы, 1 б"),
            Some(("ул. 40 Лет Победы", "1 б"))
        );
        assert_eq!(
            s("ул. 30 лет Победы, д. 168"),
            Some(("ул. 30 лет Победы", "168"))
        );
        assert_eq!(
            s("г.Минск, ул.Михася Лынькова, д.19/2-12"),
            None,
            "a flat after the house number"
        );
        assert_eq!(
            s("г. Кировск, пр. Ленина, д. 3, пом. III."),
            Some(("пр. Ленина", "3"))
        );
        assert_eq!(s("Дружбы Народов, 15А"), Some(("Дружбы Народов", "15А")));
        assert_eq!(
            s("деревня Низино, Верхняя Улица 1к4"),
            Some(("Верхняя Улица", "1к4"))
        );
        assert_eq!(
            s("г.Шымкент, ул.Рыскулова, зд.212"),
            Some(("ул.Рыскулова", "212"))
        );
        assert_eq!(
            s("Ижевск, ул.Удмуртская, д.255Б, ТЦ Флагман ( 2 этаж )"),
            Some(("ул.Удмуртская", "255Б"))
        );
    }

    #[test]
    fn ukrainian() {
        let s = split_cyrillic;
        assert_eq!(
            s("вул. Космічна, 119 (біля складу)"),
            Some(("вул. Космічна", "119"))
        );
        assert_eq!(
            s("вул. Хоткевича Гната, буд. 63 А"),
            Some(("вул. Хоткевича Гната", "63 А"))
        );
        assert_eq!(
            s("бульв. Миколи Міхновського, 8а, під'їзд №1 (ТІЛЬКИ ДЛЯ МЕШКАНЦІВ)"),
            Some(("бульв. Миколи Міхновського", "8а"))
        );
        assert_eq!(
            s("вул. Запорізьке шосе, 28-В, Секція №4 (ТІЛЬКИ ДЛЯ МЕШКАНЦІВ)"),
            Some(("вул. Запорізьке шосе", "28-В"))
        );
        assert_eq!(
            s("\"вул. Покровська, 40 (біля магазину \"\"Делві\"\")\""),
            Some(("вул. Покровська", "40"))
        );
        assert_eq!(
            s("вул. Панаса Мирного, 16\\1, під'їзд №1"),
            Some(("вул. Панаса Мирного", "16\\1"))
        );
        assert_eq!(
            s("вул. Кармелюка, 5\\5, під'їзд №1 (ТІЛЬКИ ДЛЯ МЕШКАНЦІВ)"),
            Some(("вул. Кармелюка", "5\\5"))
        );
        assert_eq!(
            s("Москва, Шипиловская улица, вл41"),
            Some(("Шипиловская улица", "41"))
        );
        assert_eq!(
            s("Осташковское Шоссе вл22с1/1"),
            Some(("Осташковское Шоссе", "22с1/1"))
        );
        assert_eq!(
            s("Варшавское ш., вл206Ас1"),
            Some(("Варшавское ш", "206Ас1"))
        );
        assert_eq!(
            s("Москва, ул. Народного Ополчения, влд. 20с1"),
            Some(("ул. Народного Ополчения", "20с1"))
        );
        assert_eq!(
            s("вул. Грушевського, 2/2 біля відділення №4"),
            Some(("вул. Грушевського", "2/2"))
        );
        assert_eq!(
            s("вул. Алмазна(Погребняка), 37 (біля будинку)"),
            Some(("вул. Алмазна", "37"))
        );
        assert_eq!(
            s("вул. Різдвяна, 25А (Перехрестя з Соборною, біля кафе)"),
            Some(("вул. Різдвяна", "25А"))
        );
        assert_eq!(
            s("вул. Чубинського, 8Б під'їзд №1 (ТІЛЬКИ ДЛЯ МЕШКАНЦІВ)"),
            Some(("вул. Чубинського", "8Б"))
        );
        assert_eq!(
            s("Миколаївське шосе, 54."),
            Some(("Миколаївське шосе", "54"))
        );
    }

    #[test]
    fn bulgarian() {
        let s = split_cyrillic;
        assert_eq!(s("ул. Смърч №20"), Some(("ул. Смърч", "20")));
        assert_eq!(s("бул. Хр. Ботев №66"), Some(("бул. Хр. Ботев", "66")));
        assert_eq!(
            s("\"ул. \"\"Цар Освободител\"\" № 1Б\""),
            Some(("ул. \"\"Цар Освободител", "1Б"))
        );
        assert_eq!(s("ж.к. \"Сердика\", бл. 15"), None);
        assert_eq!(s("с. Лозно"), None);
        assert_eq!(s("ОРЛАНДОВЦИ Железопътна №43"), Some(("Железопътна", "43")));
        assert_eq!(
            s("ЖК ХРИСТО СМИРНЕНСКИ Иван Димитров-Куклата, № 116 Б"),
            Some(("Иван Димитров-Куклата", "116 Б"))
        );
        assert_eq!(
            s("гр. Първомай [4270] ул. Цариградска No 43А СУПЕРМАРКЕТ ОРЕХЧЕТО"),
            Some(("ул. Цариградска", "43А"))
        );
        assert_eq!(
            s("гр. София жк Борово ул. Подуево No 1Г"),
            Some(("ул. Подуево", "1Г"))
        );
        assert_eq!(
            s("гр. София бул. България No 69 ет. -2"),
            Some(("бул. България", "69"))
        );
        assert_eq!(s("с. Ведраре [4364] ул. 10 No 23"), Some(("ул. 10", "23")));
        assert_eq!(s("ул. Солун №31 до Била"), Some(("ул. Солун", "31")));
        assert_eq!(s("Ул. Чипровци №32 - Лидл"), Some(("Ул. Чипровци", "32")));
        assert_eq!(
            s("ул. Изгрев №2/Детска градина/"),
            Some(("ул. Изгрев", "2"))
        );
        assert_eq!(
            s("Суходолска 195 ТРИАДА МАРКЕТ АД"),
            Some(("Суходолска", "195"))
        );
        assert_eq!(s("ул. Константин Величков, срещу №71"), None);
        assert_eq!(s("ул. Иван Соколов срещу №25"), None);
        assert_eq!(s("ул. Гео Милев бл. №16"), None);
        assert_eq!(s("ул. Никола Вапцаров 1 /Джобата/"), None);
        assert_eq!(
            s("ул. Бачо Киро №56 и ул. Кирил и Методий"),
            Some(("ул. Бачо Киро", "56"))
        );
        assert_eq!(s("БОЯНА Александър С. Пушкин до 52 СОУ"), None);
    }

    #[test]
    fn settlement_and_street_in_one_part() {
        let s = split_cyrillic;
        assert_eq!(
            s("м.Конотоп вул. Успенсько-Троїцька, буд. 102"),
            Some(("вул. Успенсько-Троїцька", "102"))
        );
        assert_eq!(
            s("гр. София ул. Феникс No 11 ПЛАТЕН ПАРКИНГ"),
            Some(("ул. Феникс", "11"))
        );
    }

    #[test]
    fn not_split_in_capitals() {
        let s = split_cyrillic;
        // Turkish addresses in Cyrillic, from `lukoil`.
        assert_eq!(s("ГАЗИАНТЕП ЁЛУ УЗЕРИ 2 КМ."), None);
        assert_eq!(
            s("САРАДЖОГЛУ МАХАЛЛЕСИ АТАТЮРК ДЖАДДЕСИ НО.138 ГЁЛЬДЖУК"),
            None
        );
        assert_eq!(
            s("г. ВОРОНЕЖ УЛ. 9 ЯНВАРЯ, СТР. 223А/1"),
            None,
            "a street named after a date"
        );
        assert_eq!(s("Москва, ЖК Дзен-Кварталы 2.2"), None);
        assert_eq!(s("СТ Дарьял, СТ Дарьял 165в"), None);
        assert_eq!(
            s("Одеська обл.с.Барабой а/д Одеса-Білгород-Дністровський-Монаші 30 КМ"),
            None
        );
    }

    #[test]
    fn not_a_settlement() {
        let s = split_cyrillic;
        assert_eq!(
            s("г Воронеж, Рабочий пр-кт, д 45"),
            Some(("Рабочий пр-кт", "45"))
        );
        assert_eq!(
            s("Карелино с., Г.Ашрафзянова ул., зд. 1а"),
            Some(("Г.Ашрафзянова ул", "1а"))
        );
        assert_eq!(
            s("г. Краснодар, ул. Ленина, д.82/ ул. Суворова, д. 105"),
            None,
            "a corner"
        );
    }

    #[test]
    fn building_in_own_part() {
        let s = split_cyrillic;
        assert_eq!(
            s("г. Москва, ул. Ленина, д. 8, корп. 2"),
            Some(("ул. Ленина", "8, корп. 2"))
        );
        assert_eq!(
            s("г. Москва, ул. Ленина, д. 3, стр. 1"),
            Some(("ул. Ленина", "3, стр. 1"))
        );
        assert_eq!(
            s("г. Москва, ул. Ленина 12, корпус 3"),
            Some(("ул. Ленина", "12, корпус 3"))
        );
        assert_eq!(
            s("ул. Загорьевская д. 1 корп.1"),
            Some(("ул. Загорьевская", "1 корп.1"))
        );
        assert_eq!(
            s("г. Москва, ул. Ленина, д. 3, пом. 1"),
            Some(("ул. Ленина", "3"))
        );
    }

    #[test]
    fn not_split() {
        let s = split_cyrillic;
        assert_eq!(s("в/ч 97063"), None);
        assert_eq!(s("ул. имени Ленина"), None);
        assert_eq!(s("М-4 Дон, 1024 км"), None);
        assert_eq!(s("Hauptstrasse 5"), None);
        assert_eq!(s("г. Москва, д. 5"), None);
        assert_eq!(s("Пункт №52267 вул. Прощенка"), None);
        assert_eq!(s("Мытищи, ш Алтуфьевское 1 км вл 3 стр 1"), None);
        assert_eq!(
            s("Россия, 392000, Тамбовская обл., г. Тамбов, ул. Пролетарская, 174"),
            Some(("ул. Пролетарская", "174"))
        );
        assert_eq!(
            s("Россия, 111024, г. Москва, 1-я улица Энтузиастов, соор. 14"),
            Some(("1-я улица Энтузиастов", "14"))
        );
        assert_eq!(
            s("вул. Богдана Хмельницкого, 5 прим. 81"),
            Some(("вул. Богдана Хмельницкого", "5"))
        );
        assert_eq!(s("п Сусанино, линия 6-я"), None);
        assert_eq!(
            s("г Омск, ул Красный Путь, д 141 к 1"),
            Some(("ул Красный Путь", "141 к 1"))
        );
    }

    #[test]
    fn estate_blocks() {
        let s = split_estate_block;
        assert_eq!(
            s("ж.к. Люлин 4, бл. 417"),
            Some(("ж.к. Люлин 4", "бл. 417"))
        );
        assert_eq!(
            s("ж.к. \"Сердика\", бл. 15"),
            Some(("ж.к. \"Сердика", "бл. 15"))
        );
        assert_eq!(
            s("жк. Хиподрума, бл.129"),
            Some(("жк. Хиподрума", "бл.129"))
        );
        assert_eq!(
            s("ж.к. Обеля 2 бл. 208 вх. А"),
            Some(("ж.к. Обеля 2", "бл. 208"))
        );
        assert_eq!(
            s("гр. София жк Младост 4 бл. 488"),
            Some(("жк Младост 4", "бл. 488"))
        );
        assert_eq!(
            s("\"ж.к. \"\"Младост 2\"\", бл. 37\""),
            Some(("ж.к. \"\"Младост 2", "бл. 37"))
        );
        assert_eq!(
            s("София кв. Младост-4 блок.438 партер"),
            None,
            "`София` isn't known as a settlement word"
        );
        assert_eq!(
            s("кв. Манастирски ливади Изток блок.64 вх.А офис 2"),
            Some(("кв. Манастирски ливади Изток", "блок.64"))
        );
        assert_eq!(
            s("ж.к. Люлин 4, бл. 417, между вх.В и вх.Г"),
            Some(("ж.к. Люлин 4", "бл. 417"))
        );
        assert_eq!(
            s("ж.к. Дружба 2, бл. 304, вх. Б"),
            Some(("ж.к. Дружба 2", "бл. 304"))
        );
        assert_eq!(
            s("ж.к. Младост 1, бл. 109Б"),
            Some(("ж.к. Младост 1", "бл. 109Б"))
        );
        assert_eq!(s("гр. София жк Левски зона Г ул. Могилите бл. 2Б"), None);
        assert_eq!(s("ж.к. Люлин 4"), None);
        assert_eq!(s("ж.к. Люлин 4, до бл. 417"), None);
        assert_eq!(s("ул. Гео Милев бл. №16"), None);
        assert_eq!(s("ж.к. Изток, бл. 15-17"), None);
        assert_eq!(s("Hauptstrasse 5"), None);
        assert_eq!(s("жк. Чародейка Юг до бл.211"), None);
        assert_eq!(s("жк. Добротица между бл.23 и магазин Пеловска"), None);
        assert_eq!(s("ЖК ЗОНА Б-5 Александър Стамболийски бл.17"), None);
        assert_eq!(
            s("жк. Славейков, бл.1 В, бл.1 Б"),
            Some(("жк. Славейков", "бл.1 В"))
        );
        assert_eq!(
            s("ЖК СУХА РЕКА, бл. 23 А вх. Б"),
            Some(("ЖК СУХА РЕКА", "бл. 23 А"))
        );
        assert_eq!(s("жк. Изгрев, бл. 5 вх. А"), Some(("жк. Изгрев", "бл. 5")));
        assert_eq!(s("жк. Орфей, бл.38 и 39"), None, "blocks 38 and 39");
        assert_eq!(s("ЖК ОРФЕЙ, БЛ. 38 И 39"), None, "blocks 38 and 39");
        assert_eq!(
            s("жк. Орфей, бл.38 и магазин"),
            Some(("жк. Орфей", "бл.38")),
            "`и` after a space is a word, not a block letter"
        );
        assert_eq!(s("жк. Орфей, бл.38и"), Some(("жк. Орфей", "бл.38и")));
        assert_eq!(block_number("бл. 417"), "417");
        assert_eq!(block_number("блок.64"), "64");
        assert_eq!(block_number("бл. №16"), "16");
    }

    #[test]
    fn street_blocks() {
        let s = split_street_block;
        assert_eq!(
            s("ул. Петко Каравелов, бл.20"),
            Some(("ул. Петко Каравелов", "бл.20"))
        );
        assert_eq!(
            s("бул. П. Ю. Тодоров, бл.1"),
            Some(("бул. П. Ю. Тодоров", "бл.1"))
        );
        assert_eq!(
            s("\"ул. \"\"Софийско Шосе\"\", бл. 15\""),
            Some(("ул. \"\"Софийско Шосе", "бл. 15"))
        );
        assert_eq!(
            s("ж.к. \"Борово\", ул. \"Ген. Ст. Тошев\", бл.223А, вх.В"),
            Some(("ул. \"Ген. Ст. Тошев", "бл.223А"))
        );
        assert_eq!(s("бул. Македония бл.51"), Some(("бул. Македония", "бл.51")));
        assert_eq!(
            s("А1; ул. Млада гвардия, бл.217"),
            Some(("ул. Млада гвардия", "бл.217"))
        );
        assert_eq!(
            s("ЖК ЛЮЛИН 9 ул. Ген. Асен Николов бл. 917 А"),
            Some(("ул. Ген. Асен Николов", "бл. 917 А"))
        );
        assert_eq!(
            s("гр. София, ж.к. Западен парк, ул. Булина ливада, бл.12."),
            Some(("ул. Булина ливада", "бл.12"))
        );
        assert_eq!(
            s("ул. Хайдушка поляна, бл. 80Б."),
            Some(("ул. Хайдушка поляна", "бл. 80Б"))
        );
        assert_eq!(
            s("ул. Св. Св. Кирил и Методий, бл. 3"),
            Some(("ул. Св. Св. Кирил и Методий", "бл. 3"))
        );
        assert_eq!(
            s("ул. Колуша, бл.6, срещу поделението"),
            Some(("ул. Колуша", "бл.6"))
        );
        assert_eq!(s("бул. Тодор Каблешков 18, бл. 5"), None);
        assert_eq!(s("ул. Антим1 бл.131"), None);
        assert_eq!(s("ул. Бригадирска и ул. Млада гвардия, бл.214"), None);
        assert_eq!(s("ул. Бели мел бл. 46 и бл.44"), None);
        assert_eq!(s("ул. Бели мел бл. 46 и 44"), None);
        assert_eq!(s("ул. Петрохан до бл.87"), None);
        assert_eq!(s("ул. Сливница, Срещу бл. №22"), None);
        assert_eq!(s("ул. Изворите, розовия блок"), None);
        assert_eq!(s("ж.к. Люлин 4, бл. 417"), None);
        assert_eq!(s("Бели Дунав, бл.635"), None, "no street type");
        assert_eq!(s("Hauptstrasse 5"), None);
    }

    #[test]
    fn village_numbers() {
        let s = split_village_number;
        assert_eq!(
            s("деревня Мотяково, Деревня Мотяково 6а"),
            Some(("Деревня Мотяково", "6а"))
        );
        assert_eq!(
            s("посёлок Углово, Посёлок Углово 19а"),
            Some(("Посёлок Углово", "19а"))
        );
        assert_eq!(
            s("село Еганово, село Еганово 3М"),
            Some(("село Еганово", "3М"))
        );
        assert_eq!(
            s("деревня Степыгино, Деревня Степыгино 75с1"),
            Some(("Деревня Степыгино", "75с1"))
        );
        assert_eq!(
            s("д Боталово (Ситниковский с/с), Деревня Боталово 1в"),
            Some(("Деревня Боталово", "1в"))
        );
        assert_eq!(
            s("п Горки-10, Посёлок Горки-10 30а"),
            Some(("Посёлок Горки-10", "30а"))
        );
        assert_eq!(
            s("Смоленск, Посёлок Миловидово 3а"),
            Some(("Посёлок Миловидово", "3а"))
        );
        assert_eq!(
            s("деревня Троицкое, 2Ас1"),
            Some(("деревня Троицкое", "2Ас1"))
        );
        assert_eq!(
            s("Щеглово, посёлок Щеглово, 35."),
            Some(("посёлок Щеглово", "35"))
        );
        assert_eq!(
            s("поселок Развилка, д 1/2"),
            Some(("поселок Развилка", "1/2"))
        );
        assert_eq!(
            s("деревня Марфино, ., д.110"),
            Some(("деревня Марфино", "110"))
        );
        assert_eq!(
            s("Московская обл., Павлово-Посадский р-н, д.Сонино, д.100"),
            Some(("д.Сонино", "100"))
        );
        assert_eq!(
            s("Россия, Москва, поселение Рязановское, посёлок Фабрики имени 1 Мая, 12"),
            Some(("посёлок Фабрики имени 1 Мая", "12"))
        );
        assert_eq!(
            s(
                "Московская область, Одинцовский городской округ, посёлок городского типа Большие Вязёмы, 54с1"
            ),
            Some(("посёлок городского типа Большие Вязёмы", "54с1"))
        );
        assert_eq!(
            s("п.г.т. Рощинский, д. 5В"),
            Some(("п.г.т. Рощинский", "5В"))
        );
        assert_eq!(s("село Дубна, Село Дубна с19"), Some(("Село Дубна", "с19")));
        assert_eq!(
            s("деревня Борки, деревня Борки вл66"),
            Some(("деревня Борки", "вл66"))
        );
        assert_eq!(
            s("Московская область, Одинцовский городской округ, село Шарапово, уч22"),
            Some(("село Шарапово", "уч22"))
        );
    }

    #[test]
    fn not_village_numbers() {
        let s = split_village_number;
        // A street before the village.
        assert_eq!(s("вул. Спортивна, с. Чагор, 12-А (на торці будинку)"), None);
        // Streets named after people, with an initial.
        assert_eq!(s("Урус- Мартан, С.Бадуева 39а"), None);
        assert_eq!(s("С.Волкова, д. 6"), None);
        // A house number, not a village.
        assert_eq!(
            s("поселок Электроизолятор, д 81"),
            Some(("поселок Электроизолятор", "81"))
        );
        assert_eq!(s("г. Москва, д 81"), None);
        assert_eq!(s("Владикавказ, ул. Кирова, д.45/ Маркуса, д.22"), None);
        // Streets, microdistricts and other parts of a village.
        assert_eq!(s("посёлок Исток, Улица Механизаторов 58литв"), None);
        assert_eq!(s("посёлок Малиновка, Квартал № 1 4"), None);
        assert_eq!(s("деревня Бессоново, Территория Мещерино-1 101"), None);
        assert_eq!(s("село Нижняя Тавда, ул Первомайская"), None);
        // Which number is the house's?
        assert_eq!(s("п Сосны, Посёлок Сосны 20 2"), None);
        assert_eq!(s("деревня Бунчиха 10Г, 1"), None);
        assert_eq!(s("село Боршева Раменского Района МО, д.1/5"), None);
        assert_eq!(
            s("село Ново-Талицы, с лев. стор. ад Иваново Тейково, 4б"),
            None
        );
        // Something after the number.
        assert_eq!(s("деревня Часовенское, д 31, Архангельская обл"), None);
        assert_eq!(s("деревня Мотяково 6а"), Some(("деревня Мотяково", "6а")));
        assert_eq!(s("Hauptstrasse 5"), None);
    }

    #[test]
    fn village_keys() {
        use crate::matchers::street::match_key;
        let key = |s: &str| village_key(&match_key(s)).map(str::to_string);
        assert_eq!(key("Деревня Мотяково"), Some("мотяково".to_string()));
        assert_eq!(key("Посёлок Углово"), Some("углово".to_string()));
        assert_eq!(key("д. Сонино"), Some("сонино".to_string()));
        assert_eq!(key("рабочий посёлок Маркова"), Some("маркова".to_string()));
        assert_eq!(key("п.г.т. Рощинский"), Some("рощинскии".to_string()));
        assert_eq!(
            key("посёлок городского типа Большие Вязёмы"),
            Some("большие вяземы".to_string())
        );
        assert_eq!(key("Мотяково"), None);
        assert_eq!(key("деревня"), None);
    }

    #[test]
    fn estate_keys() {
        assert_eq!(estate_key("ж к люлин 4"), Some("люлин 4"));
        assert_eq!(estate_key("жк люлин 4"), Some("люлин 4"));
        assert_eq!(estate_key("кв христо ботев"), Some("христо ботев"));
        assert_eq!(estate_key("люлин 4"), None);
        assert_eq!(estate_key("жк "), None);
    }

    #[test]
    fn osm_house_numbers() {
        let o = |h| osm_house_number(h, "RU");
        assert_eq!(o("53б").as_deref(), Some("53Б"));
        assert_eq!(o("53 б").as_deref(), Some("53Б"));
        assert_eq!(o("46к1").as_deref(), Some("46 к1"));
        assert_eq!(o("54 к3").as_deref(), Some("54 к3"));
        assert_eq!(o("141 к 1").as_deref(), Some("141 к1"));
        assert_eq!(o("8, корп. 2").as_deref(), Some("8 к2"));
        assert_eq!(o("1 корп.1").as_deref(), Some("1 к1"));
        assert_eq!(o("3, стр. 1").as_deref(), Some("3 с1"));
        assert_eq!(o("13к5с2").as_deref(), Some("13 к5 с2"));
        assert_eq!(o("11, к.2 стр.1").as_deref(), Some("11 к2 с1"));
        assert_eq!(o("25Ак1").as_deref(), Some("25А к1"));
        assert_eq!(o("18 корп 2А").as_deref(), Some("18 к2А"));
        assert_eq!(o("38/1").as_deref(), Some("38/1"));
        assert_eq!(o("2/1б").as_deref(), Some("2/1Б"));
        assert_eq!(o("16-Г/1").as_deref(), Some("16Г/1"));
        assert_eq!(o("5\\5").as_deref(), Some("5/5"));
        assert_eq!(o("16-Г\\1").as_deref(), Some("16Г/1"));
        assert_eq!(o("206Ас1").as_deref(), Some("206А с1"));
        assert_eq!(o("8., с. 1").as_deref(), Some("8 с1"));
        assert_eq!(o("87").as_deref(), Some("87"));
        assert_eq!(o("12с1").as_deref(), Some("12 с1"));
        assert_eq!(o("12 с").as_deref(), Some("12С"));
        assert_eq!(o("101A"), None, "a Latin letter");
        assert_eq!(o("5 6"), None);
        assert_eq!(o("72ак2/1"), None);
        let ua = |h| osm_house_number(h, "UA");
        assert_eq!(ua("57г").as_deref(), Some("57-Г"));
        assert_eq!(ua("30-А").as_deref(), Some("30-А"));
        assert_eq!(ua("63 А").as_deref(), Some("63-А"));
        assert_eq!(ua("2/2").as_deref(), Some("2/2"));
        assert_eq!(ua("16\\1").as_deref(), Some("16/1"));
        assert_eq!(osm_house_number("53б", "DE"), None);
    }

    #[test]
    fn house_numbers() {
        for (s, n) in [
            ("5", "5"),
            ("5А", "5А"),
            ("1 б", "1 б"),
            ("38/1", "38/1"),
            ("2/1Б", "2/1Б"),
            ("28-В", "28-В"),
            ("17к2", "17к2"),
            ("54 к3", "54 к3"),
            ("12с1", "12с1"),
            ("5 этаж", "5"),
            ("16\\1", "16\\1"),
            ("5\\5", "5\\5"),
            ("ул", ""),
            ("6-я", ""),
            ("141 к 1", "141 к 1"),
            ("105 з-п", ""),
            ("25Ак1", "25Ак1"),
            ("13к5с2", "13к5с2"),
            ("3 стр 1", "3 стр 1"),
            ("40к2А", "40к2А"),
            ("72ак2/1", "72ак2/1"),
            ("14/19с8", "14/19с8"),
            ("16-Г/1", "16-Г/1"),
            ("5 корпус", "5"),
            ("1 корп.1", "1 корп.1"),
            ("14 корп4", "14 корп4"),
            ("3 строение 2", "3 строение 2"),
            ("56 и ул", "56"),
            ("19 с ул", "19"),
        ] {
            assert_eq!(&s[..house_number_len(s)], n, "{s}");
        }
    }
}
