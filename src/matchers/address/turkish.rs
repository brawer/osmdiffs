//! Turkish one-line addresses, such as `Kiremitli Mah. Atatürk Cad.
//! No:12-D` or `Kazım Dirik Mh. 2. SokakN:93`: a neighbourhood
//! (`Mahallesi`, `Mah.`, `Mh.`), then the street with its type
//! (`Caddesi`, `Cad.`, `Sokak`, `Sk.`, `Bulvarı`, …), then the house
//! number after `No:`, often followed by the district and province.
//! The general rules of [super::split] take the neighbourhood for part
//! of the street, or its name for a house number in `19 Mayıs Mah.`,
//! so these lines get their own rule. See
//! `docs/notes/2026-12-11-address-formats.md`.

/// Street types, folded by [fold], without a trailing dot. A Turkish
/// street name ends in one of them: `Atatürk Caddesi`, `2059. Sokak`,
/// `Gürpınar Yolu`.
const STREET_TYPES: &[&str] = &[
    "bulvari", "bulvar", "bulv", "blv", "cadde", "caddesi", "cad", "cd", "karayolu", "meydani",
    "sokagi", "sokak", "sok", "sk", "sosesi", "yolu",
];

/// Street types that are only Turkish. Abbreviations such as `Cd`
/// or `Blv` are also used elsewhere, as in France's `CD 673` (a
/// departmental road), so a line needs one of these, a neighbourhood
/// from [AREA_WORDS] or a `No:` sign before the rule applies.
const TURKISH_TYPES: &[&str] = &[
    "bulvari", "cadde", "caddesi", "karayolu", "meydani", "sokagi", "sokak", "sosesi", "yolu",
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

/// The street and house number of a Turkish one-line address, if it
/// has a street type followed by a house number, with or without a
/// `No:` sign.
pub(super) fn split_turkish(line: &str) -> Option<(&str, &str)> {
    let words = words(line);
    let turkish = words.iter().any(|w| {
        let f = w.folded.as_str();
        AREA_WORDS.contains(&f)
            || TURKISH_TYPES.iter().any(|t| {
                f.strip_prefix(t)
                    .is_some_and(|r| matches!(r, "" | "n" | "no"))
            })
            || (matches!(f, "no" | "n") && line[w.end..].starts_with(':'))
    });
    if !turkish {
        return None;
    }
    for (i, w) in words.iter().enumerate() {
        // `SokakN:93`, `CaddesiNo:5`: the sign stuck to the type.
        let (type_end, glued_sign) = match STREET_TYPES.iter().find_map(|t| {
            let rest = w.folded.strip_prefix(t)?;
            matches!(rest, "" | "n" | "no").then_some((t.chars().count(), !rest.is_empty()))
        }) {
            Some(found) => found,
            None => continue,
        };
        let type_end = w.start
            + line[w.start..]
                .char_indices()
                .filter(|(_, c)| *c != '\u{0307}')
                .nth(type_end)
                .map_or(w.end - w.start, |(at, _)| at);
        if i == 0 {
            continue;
        }
        let Some(number_at) = number_after(line, &words, i, glued_sign) else {
            continue;
        };
        let number = house_number(&line[number_at..])?;
        // `Bakı-Quba yolu 30-cu kilometr`: a distance on a road.
        let after = line[number_at + number.len()..].trim_start().to_lowercase();
        if after.starts_with("km") || after.starts_with("kilomet") {
            return None;
        }
        let start = street_start(line, &words[..i]);
        // Keep the dot of `Cad.`, which tells an abbreviation.
        let street_end = if line[type_end..].starts_with('.') {
            type_end + 1
        } else {
            type_end
        };
        let street = line[start..street_end].trim();
        if street.len() <= line[w.start..street_end].trim().len() {
            // Only the type, as in `Mah. Cad. No:5`.
            return None;
        }
        return Some((street, number));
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
/// BELDESİ/HÜRRİYET MAHALLESİ`.
pub(crate) fn turkish_neighbourhood(line: &str) -> Option<&str> {
    let words = words(line);
    let marker = words
        .iter()
        .find(|w| MAHALLE_WORDS.contains(&w.folded.as_str()))?;
    let before = &line[..marker.start];
    let start = before.rfind([',', '/', ')']).map_or(0, |at| at + 1);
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
        assert_eq!(n("Adnan Kahveci, Atakent Cd. No: 27A"), None);
        assert_eq!(n("Mah. Cad. No:5"), None);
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
    }
}
