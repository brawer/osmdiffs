//! Turkish one-line addresses, such as `Kiremitli Mah. Atatürk Cad.
//! No:12-D` or `Kazım Dirik Mh. 2. SokakN:93`: a neighbourhood
//! (`Mahallesi`, `Mah.`, `Mh.`), then the street with its type
//! (`Caddesi`, `Cad.`, `Sokak`, `Sk.`, `Bulvarı`, …), then the house
//! number after `No:`, often followed by the district and province.
//! The general rules of [super::split] take the neighbourhood for part
//! of the street, or its name for a house number in `19 Mayıs Mah.`,
//! so these lines get their own rule. Lines with a street but no
//! house number, as in `Cumhuriyet Mh. Karlıdere Cd.`, give the street
//! alone ([split_turkish_street]). See
//! `docs/notes/2026-12-11-address-formats.md`.

/// Street types, folded by [fold], without a trailing dot. A Turkish
/// street name ends in one of them: `Atatürk Caddesi`, `2059. Sokak`,
/// `Gürpınar Yolu`.
const STREET_TYPES: &[&str] = &[
    "asfalti", "bulvari", "bulvar", "bulv", "bul", "blv", "cadde", "caddesi", "cad", "cd",
    "karayolu", "meydani", "sokagi", "sokak", "sok", "sk", "sosesi", "yokusu", "yolu",
];

/// Street types that are only Turkish. Abbreviations such as `Cd`
/// or `Blv` are also used elsewhere, as in France's `CD 673` (a
/// departmental road), so a line needs one of these, a neighbourhood
/// from [AREA_WORDS] or a `No:` sign before the rule applies.
const TURKISH_TYPES: &[&str] = &[
    "asfalti", "bulvari", "cadde", "caddesi", "karayolu", "meydani", "sokagi", "sokak", "sosesi",
    "yokusu", "yolu",
];

/// Words that end a neighbourhood or village name, folded by [fold],
/// without a trailing dot: `Kiremitli Mah.`, `Umurbey Beldesi`.
const AREA_WORDS: &[&str] = &[
    "beldesi",
    "koyu",
    "mah",
    "mahalle",
    "mahallesi",
    "mh",
    "mahh",
    "mevkii",
    "mevki",
];

/// `c` lowercased and without Turkish diacritics, as one char, so
/// that `İ`, `I`, `ı` and `i` compare alike and positions stay
/// aligned with the original: `CADDESİ` and `Caddesi` both fold to
/// `caddesi`, `Sokağı` to `sokagi`.
fn fold(c: char) -> char {
    match c {
        'İ' | 'I' | 'ı' | 'î' | 'Î' => 'i',
        'Ş' | 'ş' => 's',
        'Ğ' | 'ğ' => 'g',
        'Ç' | 'ç' => 'c',
        'Ö' | 'ö' => 'o',
        'Ü' | 'ü' | 'û' | 'Û' => 'u',
        'â' | 'Â' => 'a',
        _ => c.to_lowercase().next().unwrap_or(c),
    }
}

/// A run of letters and digits in the line: its byte range, and its
/// text folded by [fold].
struct Word {
    start: usize,
    end: usize,
    folded: String,
}

fn words(line: &str) -> Vec<Word> {
    let mut out = Vec::new();
    let mut cur: Option<Word> = None;
    for (i, c) in line.char_indices() {
        // U+0307, the dot that `İ` leaves when lowercased elsewhere.
        if c.is_alphanumeric() || c == '\u{0307}' {
            let w = cur.get_or_insert_with(|| Word {
                start: i,
                end: i,
                folded: String::new(),
            });
            if c != '\u{0307}' {
                w.folded.push(fold(c));
            }
            w.end = i + c.len_utf8();
        } else if let Some(w) = cur.take() {
            out.push(w);
        }
    }
    out.extend(cur);
    out
}

/// A street type in a line: the index of its last word, where it ends
/// in the line, its text folded by [fold] without a sign stuck to it,
/// and whether a `No` sign is stuck to it, as in `SokakN:93`.
struct StreetType {
    last: usize,
    end: usize,
    kind: String,
    glued_sign: bool,
}

/// The street type that starts at `words[i]`, if any. Some lines,
/// mostly from `sok_tr`, break a word with a space, as in `BARBAROS
/// CADDE Sİ`, `TAŞKÖPRÜ C ADDESİ` or `Kuvayi Milliye Bul varı`; two
/// words that make a type together count as that type.
fn street_type_at(line: &str, words: &[Word], i: usize) -> Option<StreetType> {
    let w = &words[i];
    if let Some(next) = words.get(i + 1)
        && &line[w.end..next.start] == " "
    {
        let joined = format!("{}{}", w.folded, next.folded);
        if STREET_TYPES.contains(&joined.as_str()) {
            return Some(StreetType {
                last: i + 1,
                end: next.end,
                kind: joined,
                glued_sign: false,
            });
        }
    }
    // A sign stuck to the type needs a `:` or `.` after it, so that
    // `Cadden Rd` is no `Cadde` with a sign.
    let signed = line[w.end..].starts_with([':', '.']);
    let (kind, glued_sign) = STREET_TYPES.iter().find_map(|t| {
        let rest = w.folded.strip_prefix(t)?;
        (rest.is_empty() || (signed && matches!(rest, "n" | "no")))
            .then_some((*t, !rest.is_empty()))
    })?;
    let end = w.start
        + line[w.start..]
            .char_indices()
            .filter(|(_, c)| *c != '\u{0307}')
            .nth(kind.chars().count())
            .map_or(w.end - w.start, |(at, _)| at);
    Some(StreetType {
        last: i,
        end,
        kind: kind.to_string(),
        glued_sign,
    })
}

/// The street types of a line, by the index of their first word. The
/// second word of a broken type (`Sİ` in `CADDE Sİ`) has none.
fn street_types(line: &str, words: &[Word]) -> Vec<Option<StreetType>> {
    let mut out: Vec<Option<StreetType>> = Vec::with_capacity(words.len());
    let mut skip_until = 0;
    for i in 0..words.len() {
        if i < skip_until {
            out.push(None);
            continue;
        }
        let t = street_type_at(line, words, i);
        if let Some(t) = &t {
            skip_until = t.last + 1;
        }
        out.push(t);
    }
    out
}

/// Whether a line with these words and street types looks Turkish: it
/// has a neighbourhood or village word, an unabbreviated Turkish street
/// type, or, if `sign` is set, a `No:` sign.
fn is_turkish(line: &str, words: &[Word], types: &[Option<StreetType>], sign: bool) -> bool {
    words
        .iter()
        .any(|w| AREA_WORDS.contains(&w.folded.as_str()))
        || types
            .iter()
            .flatten()
            .any(|t| TURKISH_TYPES.contains(&t.kind.as_str()))
        || (sign
            && words
                .iter()
                .any(|w| matches!(w.folded.as_str(), "no" | "n") && line[w.end..].starts_with(':')))
}

/// The street and house number of a Turkish one-line address, if it
/// has a street type followed by a house number, with or without a
/// `No:` sign.
pub(super) fn split_turkish(line: &str) -> Option<(&str, &str)> {
    let words = words(line);
    let types = street_types(line, &words);
    if !is_turkish(line, &words, &types, true) {
        return None;
    }
    for (i, t) in types.iter().enumerate() {
        let Some(t) = t else {
            continue;
        };
        if i == 0 {
            continue;
        }
        let Some(street) = street_until(line, &words, &types, i) else {
            continue;
        };
        let leading = leading_number(street);
        let Some(number_at) = number_after(line, &words, t.last, t.glued_sign)
            .or_else(|| number_after_building(line, &words, &types, t.last))
        else {
            // `Kuştepe Mh. 12 Mesut Cemil Sokak`
            if let Some((number, street)) = leading {
                return Some((street, number));
            }
            continue;
        };
        let street = leading.map_or(street, |(_, street)| street);
        let number = house_number(&line[number_at..])?;
        // `No:0`, `No:000`: no number.
        if number
            .bytes()
            .take_while(u8::is_ascii_digit)
            .all(|c| c == b'0')
        {
            return None;
        }
        // `Bakı-Quba yolu 30-cu kilometr`: a distance on a road.
        let after = line[number_at + number.len()..].trim_start().to_lowercase();
        if after.starts_with("km") || after.starts_with("kilomet") {
            return None;
        }
        return Some((street, number));
    }
    None
}

/// The street that ends in the type that starts at `words[i]`: from
/// [street_start], or from the end of an earlier street type that
/// isn't part of this street's name (`33. Sk.` in `Prof.Dr.N.Erbakan
/// Cd.33. Sk.`), to the end of the type, with the dot of an
/// abbreviation such as `Cad.`. `None` if that is only the type, as
/// in `Mah. Cad. No:5`.
fn street_until<'a>(
    line: &'a str,
    words: &[Word],
    types: &[Option<StreetType>],
    i: usize,
) -> Option<&'a str> {
    let t = types[i].as_ref()?;
    let mut start = street_start(line, &words[..i]);
    // A run of types, as in `Gürpınar Yolu Caddesi`, is one name.
    let mut first = i;
    while let Some(k) = types[..first].iter().rposition(Option::is_some)
        && types[k].as_ref().is_some_and(|p| p.last + 1 == first)
    {
        first = k;
    }
    if let Some(prev) = types[..first].iter().flatten().last() {
        let mut after = prev.end + usize::from(line[prev.end..].starts_with('.'));
        // `E5 Kara Yolu Üzeri 1. Saray Sokak`: on the road.
        for w in &words[prev.last + 1..i] {
            if !PLACE_WORDS.contains(&w.folded.as_str()) {
                break;
            }
            after = w.end;
        }
        start = start.max(after);
    }
    let street_end = if line[t.end..].starts_with('.') {
        t.end + 1
    } else {
        t.end
    };
    let street = line[start..street_end]
        .trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '.'));
    let street = street.trim();
    // `Karaova Sokak (Davutlar Yolu Cad`: an old name in brackets.
    (street.len() > line[words[i].start..street_end].trim().len() && !street.contains(['(', ')']))
        .then_some(street)
}

/// Words that say where a place is along a street before it, folded by
/// [fold]: `Üzeri` (on), `Yanı` (beside), `Karşısı` (opposite), `Köşesi`
/// (corner).
const PLACE_WORDS: &[&str] = &["uzeri", "uzerinde", "yani", "karsisi", "kosesi"];

/// Turkish months, folded by [fold], for streets named after a date,
/// such as `15 Temmuz Caddesi` or `23 Nisan Bulvarı`.
const MONTHS: &[&str] = &[
    "ocak", "subat", "mart", "nisan", "mayis", "haziran", "temmuz", "agustos", "eylul", "ekim",
    "kasim", "aralik",
];

/// The house number before the name of `street`, and the street
/// without it, as `a101_tr` writes its lines: `12` and `Mesut Cemil
/// Sokak` for `12 Mesut Cemil Sokak`, `17/1` and `Sanayi Caddesi` for
/// `17/1 Sanayi Caddesi`. Not for a number that names the street, as
/// in `2148/9 Sk.`, `100. Yıl Caddesi`, `400 NOLU CADDE`, `60 Meter
/// Cad.` or `15 Temmuz Caddesi`. A `No` sign before the number is skipped, as in
/// `No 50 Rize Caddesi`.
fn leading_number(street: &str) -> Option<(&str, &str)> {
    // `No 50 Rize Caddesi`
    let unsigned = street
        .get(..2)
        .filter(|s| s.eq_ignore_ascii_case("no"))
        .map(|_| street[2..].trim_start_matches([':', '.', ' ']))
        .filter(|s| s.len() + 2 < street.len())
        .unwrap_or(street);
    let number = house_number(unsigned)?;
    let rest = &unsigned[number.len()..];
    let postcode = number.len() == 5 && number.bytes().all(|c| c.is_ascii_digit());
    if !rest.starts_with(char::is_whitespace) || postcode {
        return None;
    }
    let rest = rest.trim_start();
    let rest_words = words(rest);
    let first = rest_words.first()?;
    // `400 NOLU CADDE`, street number 400; `60 Meter Cad.` in Erbil.
    if MONTHS.contains(&first.folded.as_str())
        || matches!(
            first.folded.as_str(),
            "nolu" | "numarali" | "metre" | "meter"
        )
    {
        return None;
    }
    // `2148/9 Sk.`: only a type after the number.
    let types = street_types(rest, &rest_words);
    if types.first().is_some_and(Option::is_some) {
        return None;
    }
    Some((number, rest))
}

/// The street of a Turkish line that names a street but no house
/// number: `Karlıdere Cd.` in `Cumhuriyet Mh. Karlıdere Cd.`, `ATATÜRK
/// CADDESI` in `MITHATPAŞA MAHALLESI ATATÜRK CADDESI`, `Yalı Caddesi`
/// in `Fatih Mh. Yalı Caddesi No:-`.
///
/// Only for lines with a neighbourhood or village word or an
/// unabbreviated Turkish street type, so not for `Selimiye Cad.`
/// alone. The line must name just one street, so not `RECEP PEKER
/// CADDESİ SİNAN MAH.1257 SK`, and have no number after it but a
/// postcode or a zero (`No:0`), for a line with a number that
/// [split_turkish] can't read might give it to another street.
pub(super) fn split_turkish_street(line: &str) -> Option<&str> {
    let words = words(line);
    let types = street_types(line, &words);
    if !is_turkish(line, &words, &types, false) {
        return None;
    }
    // Runs of types, as in `Gürpınar Yolu Caddesi`, count as one.
    let mut found: Option<(usize, &StreetType)> = None;
    let mut runs = 0;
    for (i, t) in types.iter().enumerate() {
        let Some(t) = t else {
            continue;
        };
        if found.is_none_or(|(_, prev)| prev.last + 1 != i) {
            runs += 1;
        }
        found = Some((i, t));
    }
    let (i, t) = found?;
    if runs != 1 || i == 0 {
        return None;
    }
    let number_after = words[t.last + 1..].iter().any(|w| {
        let digits = w.folded.bytes().take_while(u8::is_ascii_digit).count();
        let postcode = digits == 5 && w.folded.len() == 5;
        let zero = digits > 0 && w.folded.bytes().take(digits).all(|c| c == b'0');
        digits > 0 && !postcode && !zero
    });
    if number_after {
        return None;
    }
    let street = street_until(line, &words, &types, i)?;
    leading_number(street).is_none().then_some(street)
}

/// `street` with a street type that a space broke mended, as in
/// `BARBAROS CADDESİ` for `BARBAROS CADDE Sİ` or `Kuvayi Milliye
/// Bulvarı` for `Kuvayi Milliye Bul varı`, for looking it up among the
/// OSM streets. Other streets are returned as they are.
pub(crate) fn mend_turkish_street(street: &str) -> std::borrow::Cow<'_, str> {
    let words = words(street);
    if words.len() < 3 {
        return street.into();
    }
    let i = words.len() - 2;
    match street_type_at(street, &words, i) {
        Some(t) if t.last == i + 1 => format!(
            "{}{}",
            &street[..words[i].end],
            &street[words[i + 1].start..]
        )
        .into(),
        _ => street.into(),
    }
}

/// A Turkish street name without its spaces and its type, and the
/// type, for comparing an ATP street with the OSM streets nearby:
/// `nenehatun` and `cadde` for `NENEHATUN CAD.`, `Nene Hatun Caddesi`
/// and `MUSTAFA KE RİMOĞLU CADDESİ` alike, as `sok_tr` breaks words
/// inside the name too. The type is the last of the name, in one form
/// for all its spellings (`cadde` for `Cad.`, `Cd`, `Cadde` and
/// `Caddesi`). A type before it stays in the name, so that `İpekyolu
/// Cad.` is `İpek Yolu Caddesi`. Leading zeros of a numbered street
/// are dropped (`09081.CADDE` for `9081. Cadde`). `None` for a name
/// without a type, or only a type.
pub(crate) fn turkish_street_key(name: &str) -> Option<(String, &'static str)> {
    let words = words(name);
    let types = street_types(name, &words);
    let (i, t) = types
        .iter()
        .enumerate()
        .rev()
        .find_map(|(i, t)| Some((i, t.as_ref()?)))?;
    if i == 0 || t.last + 1 != words.len() {
        return None;
    }
    let kind = match t.kind.as_str() {
        "bulvari" | "bulvar" | "bulv" | "bul" | "blv" => "bulvar",
        "cadde" | "caddesi" | "cad" | "cd" => "cadde",
        "sokagi" | "sokak" | "sok" | "sk" => "sokak",
        "meydani" => "meydan",
        "yolu" => "yolu",
        "karayolu" => "karayolu",
        "asfalti" => "asfalt",
        "sosesi" => "sose",
        "yokusu" => "yokus",
        _ => return None,
    };
    // Numbers stay apart, so that `1202/6 Sokak` isn't `12026 Sokak`.
    let mut key = String::new();
    for w in &words[..i] {
        let digit_first = w.folded.starts_with(|c: char| c.is_ascii_digit());
        if digit_first && key.ends_with(|c: char| c.is_ascii_digit()) {
            key.push('/');
        }
        key.push_str(&w.folded);
    }
    if key.bytes().all(|c| c.is_ascii_digit()) {
        let digits = key.trim_start_matches('0');
        key = if digits.is_empty() { "0" } else { digits }.to_string();
    }
    Some((key, kind))
}

/// At most this many words may come between a street and a `No:` sign
/// for [number_after_building].
const MAX_BUILDING_WORDS: usize = 8;

/// Where the house number starts in a line that names a building, a
/// site or a mall between the street type `words[last]` and the `No:`
/// sign: `Gazi Bulvarı Ziya Sarı İş Merkezi No:66/A`, `Ziya Gökalp
/// Cad. Birlik Apt. No:125/A`, `FATİH CAD BELEDİYE SARAYI GİRİŞİ
/// NO32E`. Turkish addresses give the door number on the street this
/// way. A note in brackets is skipped, as in `3071. Sokak (Çiftlik
/// Caddesi) No:1-A`. `None` if a number, a street type or a
/// neighbourhood comes first, as in `Atatürk Cad. 17 Burda AVM No:
/// 207`, where the number may be the street's or the mall's.
fn number_after_building(
    line: &str,
    words: &[Word],
    types: &[Option<StreetType>],
    last: usize,
) -> Option<usize> {
    let mut depth = 0usize;
    let mut from = words[last].end;
    let end = words.len().min(last + 1 + MAX_BUILDING_WORDS);
    for k in last + 1..end {
        let w = &words[k];
        for c in line[from..w.start].chars() {
            match c {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        from = w.end;
        if depth > 0 {
            continue;
        }
        let f = w.folded.as_str();
        // `NO32E`
        if let Some(rest) = f.strip_prefix("no")
            && rest.starts_with(|c: char| c.is_ascii_digit())
            && line[w.start..]
                .get(..2)
                .is_some_and(|s| s.eq_ignore_ascii_case("no"))
        {
            return Some(w.start + 2);
        }
        if matches!(f, "no" | "n" | "numara") {
            let next = words.get(k + 1)?;
            let gap = &line[w.end..next.start];
            let signed = gap.contains([':', '.']) || (f != "n" && !gap.is_empty());
            let gap_ok = gap
                .chars()
                .all(|c| c.is_whitespace() || matches!(c, '.' | ':'));
            return (signed && gap_ok && next.folded.starts_with(|c: char| c.is_ascii_digit()))
                .then_some(next.start);
        }
        if types[k].is_some()
            || AREA_WORDS.contains(&f)
            || f.starts_with(|c: char| c.is_ascii_digit())
        {
            return None;
        }
    }
    None
}

/// Where the house number after the street type `words[i]` starts:
/// after `No:`, `No.`, `No`, `N:` or `B.No:`, or right after the type
/// if only spaces and punctuation come between.
fn number_after(line: &str, words: &[Word], i: usize, glued_sign: bool) -> Option<usize> {
    let gap = |from: usize, to: usize| {
        line[from..to]
            .chars()
            .all(|c| c.is_whitespace() || matches!(c, '.' | ':' | ','))
    };
    let mut j = i + 1;
    let mut from = words[i].end;
    if !glued_sign {
        // `B.No:` (building number), `N O:` and `No`/`N`.
        let sign = |k: usize, from: usize| {
            words
                .get(k)
                .is_some_and(|w| matches!(w.folded.as_str(), "no" | "n") && gap(from, w.start))
        };
        if let Some(b) = words.get(j)
            && b.folded == "b"
            && gap(from, b.start)
            && sign(j + 1, b.end)
        {
            from = b.end;
            j += 1;
        }
        if words.get(j).is_some_and(|w| w.folded == "n")
            && words.get(j + 1).is_some_and(|w| w.folded == "o")
        {
            from = words[j + 1].end;
            j += 2;
        } else if sign(j, from) {
            from = words[j].end;
            j += 1;
        }
    }
    let next = words.get(j)?;
    // `Atatürk Cad. 17 Burda AVM No: 207`: without a sign, a number
    // after the street may be part of a name, so a sign further on
    // wins.
    let signed = glued_sign || j > i + 1;
    if !signed
        && words[j + 1..]
            .iter()
            .any(|w| matches!(w.folded.as_str(), "no" | "n") && line[w.end..].starts_with(':'))
    {
        return None;
    }
    // `Şehit Teğmen Yavuzer Cd., 59860`: a postcode, not a number.
    let postcode = next.folded.len() == 5 && next.folded.bytes().all(|c| c.is_ascii_digit());
    if !signed && postcode {
        return None;
    }
    (next.folded.starts_with(|c: char| c.is_ascii_digit()) && gap(from, next.start))
        .then_some(next.start)
}

/// The house number at the start of `s`: digits with an optional
/// letter, then any `/` or `-` parts, as in `12-D`, `16/A`,
/// `22/J-K-L`, `19/11A`, `18/ 1`, or a single letter after a space,
/// as in `35 A`.
fn house_number(s: &str) -> Option<&str> {
    let b = s.as_bytes();
    let mut pos = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if pos == 0 {
        return None;
    }
    // `12A`, but not the `N` of a repeated `No:5N:5`.
    let letters = |at: usize| {
        let n = b[at..]
            .iter()
            .take_while(|c| c.is_ascii_alphabetic())
            .count();
        let after = b.get(at + n);
        (n <= 2 && !matches!(after, Some(b':' | b'.'))).then_some(n)
    };
    pos += letters(pos).unwrap_or(0);
    loop {
        let rest = &s[pos..];
        let trimmed = rest.trim_start();
        let Some(after_sep) = trimmed.strip_prefix(['/', '-']) else {
            break;
        };
        let part = after_sep.trim_start();
        let mut n = part.bytes().take_while(u8::is_ascii_alphanumeric).count();
        // `82/1N:82A`: the `N` of a repeated sign.
        if part.as_bytes().get(n) == Some(&b':') {
            n = part.bytes().take_while(u8::is_ascii_digit).count();
        }
        if n == 0 || n > 4 {
            break;
        }
        pos = s.len() - part.len() + n;
    }
    // `No 35 A`: a single capital after a space, at the end or before
    // another word.
    let rest = &s[pos..];
    if let Some(letter) = rest.strip_prefix(' ')
        && letter.starts_with(|c: char| c.is_ascii_uppercase())
        && letter[1..].chars().next().is_none_or(|c| c.is_whitespace())
        && letter[1..].trim().is_empty()
    {
        pos += 2;
    }
    Some(&s[..pos])
}

/// Where the street starts, given the words before its type: after
/// the last neighbourhood or village (`… Mah.`), and any note in
/// brackets after it (`(Kepez Bld.)`), or else after the last comma
/// or at the start of the line. Not after a slash, which is part of
/// street names such as `1/1. Sokak`.
fn street_start(line: &str, before: &[Word]) -> usize {
    let mut start = match before
        .iter()
        .rposition(|w| AREA_WORDS.contains(&w.folded.as_str()))
    {
        Some(k) => before[k].end,
        None => {
            let type_start = before.last().map_or(0, |w| w.end);
            line[..type_start].rfind(',').map_or(0, |at| at + 1)
        }
    };
    loop {
        let rest = &line[start..];
        let trimmed =
            rest.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ','));
        start = line.len() - trimmed.len();
        if trimmed.starts_with('(')
            && let Some(close) = trimmed.find(')')
        {
            start += close + 1;
            continue;
        }
        return start;
    }
}

/// Words that end the name of a neighbourhood (*mahalle*), folded by
/// [fold], without a trailing dot.
pub(super) const MAHALLE_WORDS: &[&str] =
    &["mah", "mahalle", "mahallesi", "mahellesi", "mh", "mahh"];

/// The name of the neighbourhood (*mahalle*) in a Turkish one-line
/// address, without the word `Mahallesi`, `Mah.` or `Mh.` after it:
/// `Kiremitli` in `Kiremitli Mah. Atatürk Cad. No:12-D`, `19 Mayıs`
/// in `19 Mayıs Mahallesi Nutuk Caddesi No:48a/1`. The name starts
/// after the last comma, slash or bracket before it, as in `GEYİKLİ
/// BELDESİ/HÜRRİYET MAHALLESİ`, or after a town or village, as in
/// `Görükle Beldesi Sakarya Mahallesi`.
pub(crate) fn turkish_neighbourhood(line: &str) -> Option<&str> {
    let words = words(line);
    let marker = words
        .iter()
        .find(|w| MAHALLE_WORDS.contains(&w.folded.as_str()))?;
    let before = &line[..marker.start];
    // `Görükle Beldesi Sakarya Mahallesi`: after a town or village.
    let town = words
        .iter()
        .take_while(|w| w.start < marker.start)
        .filter(|w| AREA_WORDS.contains(&w.folded.as_str()))
        .map(|w| w.end)
        .max();
    let start = before
        .rfind([',', '/', ')'])
        .map_or(0, |at| at + 1)
        .max(town.unwrap_or(0));
    let name =
        before[start..].trim_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ',' | '-'));
    name.chars().any(char::is_alphabetic).then_some(name)
}

/// `name` as a key that compares Turkish neighbourhood names: folded
/// by [fold], without a trailing `Mahallesi`, `Mah.` or `Mh.`, and with
/// only letters and digits, without spaces. `KİREMİTLİ MAH.`,
/// `Kiremitli Mahallesi` and `Kiremitli` have the same key, as do
/// `Sarigazi` and `Sarıgazi`, and `Fevzi Çakmak` and `Fevziçakmak`,
/// which OSM spells both ways.
pub(crate) fn neighbourhood_key(name: &str) -> String {
    let mut words: Vec<String> = words(name).into_iter().map(|w| w.folded).collect();
    if words.len() > 1
        && words
            .last()
            .is_some_and(|w| MAHALLE_WORDS.contains(&w.as_str()))
    {
        words.pop();
    }
    words.concat()
}

/// `name` in title case by Turkish rules, for a name that OSM spells
/// only in capitals: `KAZIM DİRİK` becomes `Kazım Dirik`, and
/// `IŞIKLAR` becomes `Işıklar`. A Persian *izafet* stays small, as in
/// `İbn-i Sina` and `Kuva-i Milliye`.
pub(crate) fn turkish_title_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut word_start = true;
    let chars: Vec<char> = name.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let izafet = i > 0
            && chars[i - 1] == '-'
            && !chars
                .get(i + 1)
                .is_some_and(|n| n.is_alphanumeric() || *n == '\u{0307}');
        if izafet {
            word_start = false;
        }
        if c == '\u{0307}' {
            // `I` and a combining dot above: a decomposed `İ`.
            if out.ends_with('ı') {
                out.pop();
                out.push('i');
            } else if out.ends_with('I') {
                out.pop();
                out.push('İ');
            }
            continue;
        }
        if word_start {
            match c {
                'i' => out.push('İ'),
                'ı' => out.push('I'),
                _ => out.extend(c.to_uppercase()),
            }
        } else {
            match c {
                'I' => out.push('ı'),
                'İ' => out.push('i'),
                _ => out.extend(c.to_lowercase()),
            }
        }
        word_start = !c.is_alphanumeric() && c != '\'';
    }
    out
}

/// `name` without a trailing `Mahallesi`, `Mah.` or `Mh.`: `Kiremitli`
/// for `Kiremitli Mah.`. A name that is only such a word is kept.
pub(crate) fn neighbourhood_base(name: &str) -> &str {
    let name = name.trim();
    let words = words(name);
    match words.as_slice() {
        [.., before, last] if MAHALLE_WORDS.contains(&last.folded.as_str()) => {
            name[..before.end].trim_end()
        }
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbourhood() {
        let n = turkish_neighbourhood;
        assert_eq!(n("Kiremitli Mah. Atatürk cad. No:12-D"), Some("Kiremitli"));
        assert_eq!(
            n("19 Mayıs Mahallesi Nutuk Caddesi No:48a/1"),
            Some("19 Mayıs")
        );
        assert_eq!(
            n("Kazım Dirik-Turan Mh. 2. SokakN:93"),
            Some("Kazım Dirik-Turan")
        );
        assert_eq!(
            n("GEYİKLİ BELDESİ/HÜRRİYET MAHALLESİ ATATÜRK CADDE No: 12"),
            Some("HÜRRİYET")
        );
        assert_eq!(n("Seferşah Mah.Seferşah Cad.No:10"), Some("Seferşah"));
        assert_eq!(
            n("Görükle Beldesi Sakarya Mahallesi Uludağ Cad. No:5"),
            Some("Sakarya")
        );
        assert_eq!(n("Adnan Kahveci, Atakent Cd. No: 27A"), None);
        assert_eq!(n("Mah. Cad. No:5"), None);
    }

    #[test]
    fn street_keys() {
        let k = turkish_street_key;
        let key = |name: &str, kind: &'static str| Some((name.to_string(), kind));
        assert_eq!(k("NENEHATUN CAD."), key("nenehatun", "cadde"));
        assert_eq!(k("Nene Hatun Caddesi"), key("nenehatun", "cadde"));
        assert_eq!(
            k("MUSTAFA KE RİMOĞLU CADDESİ"),
            key("mustafakerimoglu", "cadde")
        );
        assert_eq!(k("BARBAROS CADDE Sİ"), key("barbaros", "cadde"));
        assert_eq!(k("Reşit Paşa Cd"), key("resitpasa", "cadde"));
        assert_eq!(k("İpekyolu Bul."), key("ipekyolu", "bulvar"));
        assert_eq!(k("İpek Yolu Bulvarı"), key("ipekyolu", "bulvar"));
        assert_eq!(k("Çeçen Sokağı"), key("cecen", "sokak"));
        assert_eq!(k("09081.CADDE"), key("9081", "cadde"));
        assert_eq!(k("9081. Cadde"), key("9081", "cadde"));
        assert_eq!(k("1202/6 Sokak"), key("1202/6", "sokak"));
        assert_eq!(k("12026 Sokak"), key("12026", "sokak"));
        assert_eq!(k("Cumhuriyet Meydanı"), key("cumhuriyet", "meydan"));
        // No type, only a type, or something after the type.
        assert_eq!(k("Atatürk"), None);
        assert_eq!(k("Caddesi"), None);
        assert_eq!(k("Atatürk Cad. Burda AVM"), None);
    }

    #[test]
    fn neighbourhood_keys() {
        let k = neighbourhood_key;
        assert_eq!(k("KİREMİTLİ MAH."), "kiremitli");
        assert_eq!(k("Kiremitli Mahallesi"), "kiremitli");
        assert_eq!(k("Sarigazi"), k("Sarıgazi Mahallesi"));
        assert_eq!(k("100. Yıl Mh."), "100yil");
        assert_eq!(k("Fevzi Çakmak Mah."), k("Fevziçakmak Mahallesi"));
        assert_eq!(k("Mahalle"), "mahalle");
        assert_eq!(neighbourhood_base("Kiremitli Mah."), "Kiremitli");
        assert_eq!(neighbourhood_base("19 Mayıs Mahallesi"), "19 Mayıs");
        assert_eq!(neighbourhood_base("Sarıgazi"), "Sarıgazi");
        assert_eq!(neighbourhood_base("Mahalle"), "Mahalle");
        assert_eq!(turkish_title_case("KAZIM DİRİK"), "Kazım Dirik");
        assert_eq!(turkish_title_case("IŞIKLAR"), "Işıklar");
        assert_eq!(turkish_title_case("İSMET İNÖNÜ"), "İsmet İnönü");
        assert_eq!(turkish_title_case("19 MAYIS"), "19 Mayıs");
        assert_eq!(turkish_title_case("İBN-İ SİNA"), "İbn-i Sina");
        assert_eq!(turkish_title_case("KUVA-I MILLIYE"), "Kuva-ı Mıllıye");
        assert_eq!(
            turkish_title_case("FEVZİPAŞA-VEHBİBEY"),
            "Fevzipaşa-Vehbibey"
        );
        assert_eq!(turkish_title_case("I\u{0307}NÖNÜ"), "İnönü");
    }

    // The test addresses are from AllThePlaces, run 2026-11-28.

    #[test]
    fn neighbourhood_street_number() {
        let t = split_turkish;
        assert_eq!(
            t("Kiremitli Mah. Atatürk cad. No:12-D"),
            Some(("Atatürk cad.", "12-D"))
        );
        assert_eq!(
            t("Güzelyalı Mah. İzmir Cad. No:67"),
            Some(("İzmir Cad.", "67"))
        );
        assert_eq!(t("Uluoymak Mh. 161. Sokak No:3"), Some(("161. Sokak", "3")));
        assert_eq!(
            t("SABUNİ MAHALLESİ SARAÇLAR CADDE No: 17 MERKEZ EDİRNE"),
            Some(("SARAÇLAR CADDE", "17"))
        );
        assert_eq!(
            t("Akdeniz Mahallesi Atıf Zengin Caddesi No:22/J-K-L Belek"),
            Some(("Atıf Zengin Caddesi", "22/J-K-L"))
        );
        assert_eq!(
            t("Halkapınar Mahallesi Pakistan Bulvarı No:19/11A Konak/İzmir"),
            Some(("Pakistan Bulvarı", "19/11A"))
        );
        assert_eq!(
            t("Cumhuriyet Mahallesi Gürpınar Yolu Caddesi No:2-B B.Bölüm:14 BÜYÜKÇEKMECE"),
            Some(("Gürpınar Yolu Caddesi", "2-B"))
        );
        assert_eq!(
            t("İSHAKLI MAH TRABZON CAD NO 18/ 1"),
            Some(("TRABZON CAD", "18/ 1"))
        );
        assert_eq!(
            t("Küçükbakkalköy Mahallesi Kayışdağı Caddesi No 35 A"),
            Some(("Kayışdağı Caddesi", "35 A"))
        );
    }

    #[test]
    fn sign_stuck_to_street() {
        let t = split_turkish;
        assert_eq!(
            t("Kazım Dirik-Turan Mh. 2. SokakN:93"),
            Some(("2. Sokak", "93"))
        );
        assert_eq!(t("Fatih Mh. Edremit Cd.N:5"), Some(("Edremit Cd.", "5")));
        assert_eq!(
            t("İçmeler Mh. Menderes Caddesi No:2N:2"),
            Some(("Menderes Caddesi", "2"))
        );
        assert_eq!(
            t("Vodafone Seferşah Mah.Seferşah Cad.No:10 Ezine-Çanakkale"),
            Some(("Seferşah Cad.", "10"))
        );
        assert_eq!(
            t("YENİ MAH. HASAN SUBAŞI CAD. N O:32/13-14-15"),
            Some(("HASAN SUBAŞI CAD.", "32/13-14-15"))
        );
        assert_eq!(
            t("Osmangazi Mah. Hadımköy Yolu Cad. B.No: 38/1 İç Kapı No:2 ESENYURT"),
            Some(("Hadımköy Yolu Cad.", "38/1"))
        );
    }

    #[test]
    fn neighbourhood_named_after_a_date() {
        assert_eq!(
            split_turkish("19 Mayıs Mahallesi Nutuk Caddesi No:48a/1"),
            Some(("Nutuk Caddesi", "48a/1"))
        );
        assert_eq!(
            split_turkish("30 Ağustos Mh. 7118 Sk. No:4"),
            Some(("7118 Sk.", "4"))
        );
    }

    #[test]
    fn no_neighbourhood() {
        assert_eq!(
            split_turkish("Erler, Dumlupinar Blv. No: 408"),
            Some(("Dumlupinar Blv.", "408"))
        );
        assert_eq!(
            split_turkish("Boğazkent Mh. (Kepez Bld.) İncirli Sokak No:5"),
            Some(("İncirli Sokak", "5"))
        );
    }

    #[test]
    fn repeated_or_later_sign() {
        assert_eq!(
            split_turkish("Atatürk Mh. Aşıklar Sokak No:82/1N:82A-BN:82N:82/A"),
            Some(("Aşıklar Sokak", "82/1"))
        );
        assert_eq!(
            split_turkish("Barbaros Mah.Atatürk Cad.17 Burda AVM No: 207-1 Merkez-ÇANAKKALE"),
            None
        );
    }

    #[test]
    fn postcode_after_street() {
        assert_eq!(
            split_turkish("Cumhuriyet Meydanı, Reşadiye Mh., Şehit Teğmen Yavuzer Cd., 59860"),
            None
        );
    }

    #[test]
    fn slash_in_street_name() {
        assert_eq!(
            split_turkish("Gıda Sitesi 1202/6 Sokak No:20 KONAK/İZMİR"),
            Some(("Gıda Sitesi 1202/6 Sokak", "20"))
        );
        assert_eq!(
            split_turkish("Kazımdirik Mah. 1/1. Sokak No:7"),
            Some(("1/1. Sokak", "7"))
        );
    }

    // Lines of `sok_tr` break words at a fixed width.
    #[test]
    fn word_broken_by_a_space() {
        let t = split_turkish;
        assert_eq!(
            t("SAHİL MAHALLESİ BARBAROS CADDE Sİ A BLOK NO:28/13-14"),
            Some(("BARBAROS CADDE Sİ", "28/13-14"))
        );
        assert_eq!(
            t("PARSELLER MAHALLESİ TAŞKÖPRÜ C ADDESİ NO:19/A"),
            Some(("TAŞKÖPRÜ C ADDESİ", "19/A"))
        );
        assert_eq!(
            t("Hamidye Mah.Kuvayi Milliye Bul varı No:82/A, 82/B"),
            Some(("Kuvayi Milliye Bul varı", "82/A"))
        );
        assert_eq!(
            t("FEVZİÇAKMAK MAH GÜNDOĞMUŞ SOKA K NO:67/A"),
            Some(("GÜNDOĞMUŞ SOKA K", "67/A"))
        );
        assert_eq!(
            t("AKHAN MAHALLESİ ATATÜRK BULVAR I NO:48"),
            Some(("ATATÜRK BULVAR I", "48"))
        );
        assert_eq!(mend_turkish_street("BARBAROS CADDE Sİ"), "BARBAROS CADDESİ");
        assert_eq!(mend_turkish_street("TAŞKÖPRÜ C ADDESİ"), "TAŞKÖPRÜ CADDESİ");
        assert_eq!(
            mend_turkish_street("Kuvayi Milliye Bul varı"),
            "Kuvayi Milliye Bulvarı"
        );
        assert_eq!(mend_turkish_street("Bahnhofstrasse"), "Bahnhofstrasse");
        assert_eq!(mend_turkish_street("Atatürk Caddesi"), "Atatürk Caddesi");
    }

    #[test]
    fn more_street_types() {
        let t = split_turkish;
        assert_eq!(
            t("Fabrikalar Mah. Namık Kemal Bul. No:13 KEPEZ"),
            Some(("Namık Kemal Bul.", "13"))
        );
        assert_eq!(
            t("TOPÇULAR MAH. SULTAN ALPASLAN BUL. NO.96A"),
            Some(("SULTAN ALPASLAN BUL.", "96A"))
        );
        assert_eq!(
            t("ESKİ EDİRNE ASFALTI NO:646 SULTANGAZİ/İSTANBUL"),
            Some(("ESKİ EDİRNE ASFALTI", "646"))
        );
        assert_eq!(
            t("Ankara Cd.Cağaoğlu Yokuşu No:11/B D:4-5"),
            Some(("Cağaoğlu Yokuşu", "11/B"))
        );
    }

    #[test]
    fn building_before_number() {
        let t = split_turkish;
        assert_eq!(
            t("Memurevleri Mah. Güllük Cad. Birlik Apt. No:125/A"),
            Some(("Güllük Cad.", "125/A"))
        );
        assert_eq!(
            t("Güvenlik Mah. Gazi Bulvarı Ziya Sarı İş Merkezi No:66/A"),
            Some(("Gazi Bulvarı", "66/A"))
        );
        assert_eq!(
            t("HACI HASAN MAH FATİH CAD BELEDİYE SARAYI GİRİŞİ NO32E"),
            Some(("FATİH CAD", "32E"))
        );
        assert_eq!(
            t(
                "Fabrikalar Mahallesi Fikri Erten Caddesi Özdilek Alışveriş Merkezi Numara: 2 Kepez-ANTALYA"
            ),
            Some(("Fikri Erten Caddesi", "2"))
        );
        assert_eq!(
            t("Cumhuriyet Mh. 662 Sk. Dış Kapı No:25 İç Kapı No:"),
            Some(("662 Sk.", "25"))
        );
        assert_eq!(
            t("Altınkum Mh. 3071. Sokak (Çiftlik Caddesi) No:1-A"),
            Some(("3071. Sokak", "1-A"))
        );
        // A number first: the street's or the floor's.
        assert_eq!(
            t("Çınar Mah. Rıfkı Tongsir Cad. Nidakule 4. Kat No:115 İç Kapı No:25"),
            None
        );
    }

    #[test]
    fn number_before_street() {
        let t = split_turkish;
        assert_eq!(
            t("Kuştepe Mh. 12 Mesut Cemil Sokak"),
            Some(("Mesut Cemil Sokak", "12"))
        );
        assert_eq!(
            t("Uğurmumcu Mh. 43/1 Fatih Sultan Mehmet Cd."),
            Some(("Fatih Sultan Mehmet Cd.", "43/1"))
        );
        assert_eq!(
            t("Osmanağa Mh. 3 Halitağa Cd.N:16"),
            Some(("Halitağa Cd.", "16"))
        );
        assert_eq!(
            t("Yalincak Mah, No 50 Rize Caddesi Ortahisar, 0 TRABZON"),
            Some(("Rize Caddesi", "50"))
        );
        // The number names the street.
        assert_eq!(t("Kılıçarslan Mh. 15 Temmuz Caddesi"), None);
        assert_eq!(
            t("ŞAHİNTEPE MAHALLESİ 400 NOLU CADDE NO:12/R-S"),
            Some(("400 NOLU CADDE", "12/R-S"))
        );
        assert_eq!(
            t("R.Şevket İnce Mah. 2148/9 Sok. No:1/207"),
            Some(("2148/9 Sok.", "1/207"))
        );
        assert_eq!(
            t("60 Meter Cad. Setekan No: 36, 246, 062, Erbil, Irak"),
            Some(("60 Meter Cad.", "36"))
        );
    }

    #[test]
    fn street_after_another_street() {
        let t = split_turkish;
        assert_eq!(
            t("Başakşehir Mah. Mimar Kemalettin Blv. Gülbahçe Sok. No:1"),
            Some(("Gülbahçe Sok.", "1"))
        );
        assert_eq!(
            t("Osmangazi Mh. Prof.Dr.N.Erbakan Cd.33. Sk. Kat1-ZK-S02-No:71"),
            Some(("33. Sk.", "71"))
        );
        assert_eq!(
            t("Yeşilova Mah. E5 Kara Yolu Üzeri 1. Saray Sokak No: 2 34295 Küçükçekmece"),
            Some(("1. Saray Sokak", "2"))
        );
        assert_eq!(
            t("Cumhuriyet Mahallesi Gürpınar Yolu Caddesi No:2-B"),
            Some(("Gürpınar Yolu Caddesi", "2-B"))
        );
    }

    #[test]
    fn street_without_number() {
        let s = split_turkish_street;
        assert_eq!(s("Cumhuriyet Mh. Karlıdere Cd."), Some("Karlıdere Cd."));
        assert_eq!(
            s("MITHATPAŞA MAHALLESI ATATÜRK CADDESI"),
            Some("ATATÜRK CADDESI")
        );
        assert_eq!(
            s("KARAPINAR MAH KARAPINAR CADDES İ"),
            Some("KARAPINAR CADDES İ")
        );
        assert_eq!(s("Zeytinlik Mh. 1140. Sk."), Some("1140. Sk."));
        assert_eq!(s("Fatih Mh. Yalı Caddesi No:-"), Some("Yalı Caddesi"));
        assert_eq!(
            s("Yeşiltepe Mah.Ziya Gökalp Cad..Rabia Hatun Apt."),
            Some("Ziya Gökalp Cad.")
        );
        assert_eq!(
            s("Zafer Sk. Yalı Mh. 000000 ERDEK / BALIKESİR"),
            Some("Zafer Sk.")
        );
        assert_eq!(
            s("Cumhuriyet Mahallesi Gürpınar Yolu Caddesi"),
            Some("Gürpınar Yolu Caddesi")
        );
        // Abbreviations alone aren't Turkish enough.
        assert_eq!(s("Selimiye Cad."), None);
        // Two streets.
        assert_eq!(s("RECEP PEKER CADDESİ SİNAN MAH.1257 SK"), None);
        assert_eq!(s("Bozyokuş Mh. Cumhuriyet Caddesi (Gazi Caddesi"), None);
        // A number that the other rule couldn't read.
        assert_eq!(s("Mithat Paşa Cad. 2 Köksal No:113/A Kepez/Antalya"), None);
        assert_eq!(s("Avşa Mah. Avşa Adası"), None);
        assert_eq!(s("ÖĞRETMENLER MAHALLESİ MEYDANI"), None);
        assert_eq!(
            s("3309 Peach Orchard Rd Nwc Peach Orchard Rd & Cadden Rd"),
            None
        );
    }

    #[test]
    fn not_split() {
        let t = split_turkish;
        assert_eq!(t("Zeytinlik Mh. 1140. Sk."), None);
        assert_eq!(t("Selimiye Cad."), None);
        assert_eq!(t("Boğazkent Mh. İncirli Sokak No:C/2"), None);
        assert_eq!(t("Mah. Cad. No:5"), None);
        // Not Turkish.
        assert_eq!(t("123 Main St"), None);
        assert_eq!(t("Hauptstr. 5"), None);
        assert_eq!(t("Route de Fumelt, CD 673"), None);
        assert_eq!(
            t("Sumqayıt şəhəri, Bakı-Quba yolu 30-cu kilometr, AZ 5000"),
            None
        );
        assert_eq!(t("Str. Stefan Cel Mare, Bl. 15"), None);
        assert_eq!(t("Str. Moinesti, Nr. 7, Bl. 134A"), None);
        assert_eq!(
            t("3309 Peach Orchard Rd Nwc Peach Orchard Rd & Cadden Rd"),
            None
        );
    }
}
