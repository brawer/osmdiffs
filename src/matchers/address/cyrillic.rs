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
/// 212`, `№ 14`. Lowercase, without a trailing dot.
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
    "соор",
    "сооружение",
    "№",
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
/// - Notes in brackets are dropped: `вул. Космічна, 119 (біля складу)`.
/// - The line is cut at commas. Settlements and regions (`г. Москва`,
///   `Динской р-н`) are skipped.
/// - A part that ends in a house number gives both (`Родниковая улица
///   5А`, `ул. Смърч №20`). Otherwise a part with letters is the street
///   if the next part is a house number alone (`Варшавское шоссе, д.
///   87`, `пр. Академіка Глушкова, 13Б`).
/// - A house number is digits, then optionally a letter (`5А`, `1 б`),
///   a second part after `/` or `-` (`38/1`, `28-В`), and a building
///   (`17к2`, `54 к3`), as Russian addresses write them in OSM.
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
        if is_settlement(seg) {
            continue;
        }
        if let Some(split) = street_and_number(seg) {
            return Some(split);
        }
        if is_street(seg)
            && let Some(number) = segs.get(i + 1).and_then(|next| number_alone(next))
        {
            return Some((seg, number));
        }
    }
    None
}

/// The parts of `line` between commas, except commas in brackets, as
/// in `25А (Перехрестя з Соборною, біля кафе)`.
fn segments(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0usize, 0);
    for (i, c) in line.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                out.push(&line[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&line[start..]);
    out
}

/// The first word of `s`, lowercase and without a trailing dot; the
/// word ends at a dot too, as in `г.Минск`.
fn first_word(s: &str) -> String {
    let word = s.split_whitespace().next().unwrap_or("");
    let word = match word.find('.') {
        Some(dot) if dot + 1 < word.len() => &word[..dot],
        _ => word,
    };
    word.trim_end_matches('.').to_lowercase()
}

/// Whether `seg` names a settlement or region, such as `г Курск`,
/// `станица Динская`, `Динской р-н` or `Краснодарский край`.
fn is_settlement(seg: &str) -> bool {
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
    if !SETTLEMENT_WORDS.contains(&first.as_str()) {
        return false;
    }
    // `д. 87` is a house number, `д. Низино` a village.
    !(first == "д" && sign_and_number(seg).is_some())
}

/// Words of notes on where to find a place, such as `біля
/// відділення` (near the branch). Lowercase.
const NOTE_WORDS: &[&str] = &["біля", "возле", "около", "напротив", "срещу"];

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
    let gap = &seg[sign.len()..seg.len() - rest.len()];
    (*sign == "№" || !gap.is_empty()).then_some(rest)
}

/// `seg` as a house number alone, optionally after a number sign: `д.
/// 87`, `буд. 63 А`, `13Б`, `№ 2`.
fn number_alone(seg: &str) -> Option<&str> {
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
fn words_at(s: &str) -> impl Iterator<Item = (usize, &str)> {
    s.split_whitespace()
        .map(move |w| (w.as_ptr() as usize - s.as_ptr() as usize, w))
}

/// The street and house number of one part that ends in a number:
/// `Родниковая улица 5А`, `ул. Смърч №20`, `ул Сервантеса 1 к1`.
fn street_and_number(seg: &str) -> Option<(&str, &str)> {
    let starts = seg
        .char_indices()
        .filter(|&(i, c)| {
            i > 0
                && (c.is_ascii_digit() || c == '№')
                && seg[..i].ends_with(|p: char| p.is_whitespace() || p == '.' || p == '№')
        })
        .map(|(i, _)| i);
    for at in starts {
        let mut number_start = at;
        let mut street = seg[..at].trim_end();
        // The sign before the number: `д. 5`, `№ 20`, `№20`.
        let before = street.trim_end_matches(|c: char| c == '.' || c.is_whitespace());
        if let Some(sign) = NUMBER_SIGNS.iter().find(|sign| {
            before.to_lowercase().ends_with(**sign)
                && before[..before.len() - sign.len()]
                    .ends_with(|c: char| c.is_whitespace() || c == ',' || c == '"')
        }) {
            street = &before[..before.len() - sign.len()];
        }
        let number = &seg[number_start..];
        let number = number.trim_start_matches('№').trim_start();
        number_start = seg.len() - number.len();
        if house_number_len(number) != number.len() {
            continue;
        }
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
            .any(|w| w.trim_end_matches('.').eq_ignore_ascii_case("км"));
        if is_street(street)
            && !postcode
            && !km
            && !is_settlement(street)
            && !NUMBER_SIGNS.contains(&street.trim_end_matches('.').to_lowercase().as_str())
            && !NOT_STREET_WORDS.contains(&last.as_str())
            && !street.ends_with(|c: char| c.is_ascii_digit())
        {
            return Some((street, &seg[number_start..]));
        }
        return None;
    }
    None
}

/// The length in bytes of the house number at the start of `s`, or 0:
/// digits, then optionally a letter, written with or without a space
/// (`5А`, `1 б`), then optionally `/` or `-` and digits or a letter
/// (`38/1`, `28-В`, `2/1Б`, `16-Г/1`), then up to two buildings after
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
        match (lower(j), lower(j + 1), lower(j + 2)) {
            (Some('с'), Some('т'), Some('р')) => j += 3,
            (Some('к' | 'с'), _, _) => j += 1,
            _ => return None,
        }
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
        // `1 б`, but not `105 з-п`.
        return match at(i + 2) {
            None | Some(' ') => byte(i + 2),
            _ => 0,
        };
    }
    if building(i).is_none() && letter(i) {
        i += 1;
    }
    if matches!(at(i), Some('/' | '-')) {
        let j = digits(i + 1);
        if j > i + 1 {
            i = j;
            if building(i).is_none() && letter(i) {
                i += 1;
            }
        } else if letter(i + 1) {
            i += 2;
            if at(i) == Some('/') && digits(i + 1) > i + 1 {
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
    if at(i) == Some('/') && digits(i + 1) > i + 1 {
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
        assert_eq!(s("вул. Панаса Мирного, 16\\1, під'їзд №1"), None);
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
        assert_eq!(s("м.Конотоп вул. Успенсько-Троїцька, буд. 102"), None);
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
            ("16\\1", "16"),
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
        ] {
            assert_eq!(&s[..house_number_len(s)], n, "{s}");
        }
    }
}
