//! Streets in the one-line addresses of Iran, which are written in
//! Persian and lead the way from a large street to a smaller one,
//! then give landmarks around, and rarely a house number (`پلاک`,
//! *plaque*): `میدان امام حسین، خیابان معلم، جنب آموزشگاه شاهد`
//! (Imam Hossein Square, Moallem Street, next to Shahed School),
//! `بلوار امام خمینی، بین خیابان 43 و 41، روبروی دبستان قدس`, `خیابان
//! گلبرگ غربی، نبش کوچه 7، پلاک 126`. The place is on the last street
//! of the way, unless a word before the street says that it is only
//! near it: `نبش` (at the corner of), `روبروی` (opposite), `جنب` (next
//! to), `بین` (between). See "Iran" in
//! `docs/notes/2026-12-11-address-formats.md`.

/// Words and phrases before a street or a landmark that the place is
/// only near, as [words] splits them: `نبش کوچه 7` (at the corner of
/// alley 7), `روبروی بانک ملت` (opposite Bank Mellat), `بعد از میدان`
/// (after the square). Longest first, so that `روبه روی` wins over
/// `روبه`.
const NEAR: &[&[&str]] = &[
    &["پایین", "تر", "از"],
    &["بالا", "تر", "از"],
    &["رو", "به", "روی"],
    &["نرسیده", "به"],
    &["پایینتر", "از"],
    &["بالاتر", "از"],
    &["حد", "فاصل"],
    &["روبه", "روی"],
    &["روبه", "رو"],
    &["بعد", "از"],
    &["قبل", "از"],
    &["به", "سمت"],
    &["نبش"],
    &["روبروی"],
    &["روبرو"],
    &["مقابل"],
    &["جنب"],
    &["کنار"],
    &["بین"],
    &["حدفاصل"],
    &["پشت"],
    &["داخل"],
    &["تقاطع"],
    &["نزدیک"],
    &["چهارراه"],
    &["سه", "راه"],
    &["سه", "راهی"],
    &["سهراه"],
];

/// Words before a street that put the place on it, at its start, end
/// or middle: `ابتدای بلوار نگارستان`, `انتهای خیابان دارایی`. Only
/// if a street type follows, since `اول` also means *first*.
const ON: &[&str] = &[
    "ابتدای",
    "ابتدا",
    "انتهای",
    "انتها",
    "اواسط",
    "اول",
    "اوایل",
    "اواخر",
];

/// Street types, as [words] splits them, and the kind of way each
/// names: `خیابان` (street) and `بلوار` (boulevard) are both streets,
/// as Iranian addresses and OSM often name the same street
/// differently; `کوچه` is an alley, `میدان` and `فلکه` squares and
/// roundabouts. `خ` and `ک` are short for `خیابان` and `کوچه`.
const TYPES: &[(&str, &str, Kind)] = &[
    ("خیابان", "خیابان", Kind::Street),
    ("خ", "خیابان", Kind::Street),
    ("بلوار", "بلوار", Kind::Street),
    ("بولوار", "بلوار", Kind::Street),
    ("کوچه", "کوچه", Kind::Alley),
    ("ک", "کوچه", Kind::Alley),
    ("میدان", "میدان", Kind::Square),
    ("فلکه", "فلکه", Kind::Square),
    ("بزرگراه", "بزرگراه", Kind::Highway),
    ("اتوبان", "اتوبان", Kind::Highway),
    ("آزادراه", "آزادراه", Kind::Highway),
    ("جاده", "جاده", Kind::Road),
    ("کوی", "کوی", Kind::Alley),
    ("کنارگذر", "کنارگذر", Kind::Highway),
];

/// Types that may be joined to the name without a space:
/// `بلوارفرحزادی` for `بلوار فرحزادی`.
const JOINED_TYPES: &[&str] = &["بلوار", "خیابان", "کوچه"];

/// Titles before a person's name that streets are named after, which
/// Iranian addresses and OSM give or leave out: `خیابان بهشتی` for
/// `خیابان شهید بهشتی` (martyr), `بلوار چمران` for `بلوار شهید چمران`,
/// `آیت الله`, `دکتر`. `امام` stays, since `امام حسین` and `حسین` are
/// different names. Folded as [match_key] folds them.
///
/// [match_key]: crate::matchers::street::match_key
const TITLES: &[&[&str]] = &[
    &["ایت", "الله"],
    &["ایت", "اله"],
    &["ایت"],
    &["شهید"],
    &["دکتر"],
    &["استاد"],
    &["علامه"],
    &["سردار"],
    &["سرلشکر"],
    &["سپهبد"],
    &["تیمسار"],
    &["مهندس"],
    &["حاج"],
];

/// The kind of way that a street type names; see [TYPES].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Street,
    Alley,
    Square,
    Highway,
    Road,
}

/// The street that an Iranian address puts the place on, and its house
/// number if given, from [iranian_address].
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct IranianAddress<'a> {
    /// The street as written, a slice of the line: `خیابان معلم`,
    /// `بلوارفرحزادی`.
    pub(crate) text: &'a str,
    /// The street to look up: `text`, with a joined type split off and
    /// `خ` and `ک` written out, as in `بلوار فرحزادی`, `خیابان فجر` for
    /// `خ فجر`.
    pub(crate) street: String,
    /// The number after `پلاک`, a slice of the line.
    pub(crate) housenumber: Option<&'a str>,
}

/// A word of the line: its byte range, and the word folded as
/// [fold_char] folds its letters.
struct Word {
    start: usize,
    end: usize,
    folded: String,
}

/// `c` as Persian writes it: the Arabic `ي`, `ى` and `ك` as the
/// Persian `ی` and `ک`, and the Persian and Arabic digits as ASCII;
/// the tatweel `ـ` and the vowel marks dropped.
pub(crate) fn fold_char(c: char) -> Option<char> {
    match c {
        'ي' | 'ى' => Some('ی'),
        'ك' => Some('ک'),
        'ـ' => None,
        '\u{064B}'..='\u{065F}' | '\u{0670}' => None,
        '۰'..='۹' => char::from_digit(c as u32 - '۰' as u32, 10),
        '٠'..='٩' => char::from_digit(c as u32 - '٠' as u32, 10),
        _ => Some(c),
    }
}

/// Whether `c` is a letter of the Arabic script, which Persian uses.
pub(crate) fn is_arabic_letter(c: char) -> bool {
    matches!(c, '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
        && c.is_alphabetic()
}

/// Whether `line` has Arabic letters.
pub(crate) fn has_arabic(line: &str) -> bool {
    line.chars().any(is_arabic_letter)
}

/// The words of `text`, split at anything not a letter or digit, such
/// as a space or the zero-width non-joiner of `روبه‌روی`, and between
/// letters and digits: `کوچه۴` gives `کوچه` and `4`.
fn words(text: &str, offset: usize) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    let mut cur: Option<Word> = None;
    let mut last_digit = false;
    for (i, c) in text.char_indices() {
        let Some(f) = fold_char(c) else {
            if let Some(w) = &mut cur {
                w.end = offset + i + c.len_utf8();
            }
            continue;
        };
        if !f.is_alphanumeric() {
            out.extend(cur.take());
            continue;
        }
        let digit = f.is_ascii_digit();
        if cur.is_some() && digit != last_digit {
            out.extend(cur.take());
        }
        last_digit = digit;
        let w = cur.get_or_insert_with(|| Word {
            start: offset + i,
            end: offset + i,
            folded: String::new(),
        });
        w.folded.push(f);
        w.end = offset + i + c.len_utf8();
    }
    out.extend(cur);
    out
}

/// The length of the phrase of `phrases` that `words` start with.
fn starts_with(words: &[Word], phrases: &[&[&str]]) -> Option<usize> {
    phrases
        .iter()
        .filter(|p| p.len() <= words.len() && p.iter().zip(words).all(|(a, w)| *a == w.folded))
        .map(|p| p.len())
        .max()
}

/// The parts of `line`, split at `،`, `,`, `؛`, `;` and ` - `, as byte
/// ranges.
fn parts(line: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    let bytes = line.as_bytes();
    for (i, c) in line.char_indices() {
        let cut = match c {
            '،' | ',' | '؛' | ';' => Some(c.len_utf8()),
            '-' if i > 0 && bytes[i - 1] == b' ' && bytes.get(i + 1) == Some(&b' ') => Some(1),
            _ => None,
        };
        if let Some(len) = cut {
            out.push((start, i));
            start = i + len;
        }
    }
    out.push((start, line.len()));
    out
}

/// The street that the Iranian one-line address `line` puts the place
/// on, with the house number after `پلاک` if any; see the module
/// comment. `None` if no part is a street with a type, or the last is
/// only near the place.
pub(crate) fn iranian_address(line: &str) -> Option<IranianAddress<'_>> {
    let mut street: Option<IranianAddress> = None;
    let mut housenumber = None;
    for (start, end) in parts(line) {
        let mut ws = words(&line[start..end], start);
        // `پلاک 126`, `پ 12`, anywhere in the part; the street ends
        // before it.
        if let Some(i) = ws.iter().position(|w| w.folded == "پلاک" || w.folded == "پ")
            && let Some(number) = ws
                .get(i + 1)
                .filter(|w| w.folded.starts_with(|c: char| c.is_ascii_digit()))
        {
            let mut number_end = number.end;
            // `پلاک 12/1`
            if let (Some(b'/'), Some(next)) = (line.as_bytes().get(number_end), ws.get(i + 2))
                && next.start == number_end + 1
                && next.folded.starts_with(|c: char| c.is_ascii_digit())
            {
                number_end = next.end;
            }
            // `پلاک 125.1`: not a house number as OSM writes them.
            let dotted = line.as_bytes().get(number_end) == Some(&b'.')
                && line
                    .as_bytes()
                    .get(number_end + 1)
                    .is_some_and(u8::is_ascii_digit);
            if !dotted {
                housenumber = Some(&line[number.start..number_end]);
            }
            ws.truncate(i);
        }
        // `بلوار امام خمینی بعد از مصلی امام`: a landmark after the
        // street in the same part.
        if let Some(i) = (1..ws.len()).find(|&i| starts_with(&ws[i..], NEAR).is_some()) {
            ws.truncate(i);
        }
        if ws.is_empty() {
            continue;
        }
        if starts_with(&ws, NEAR).is_some() {
            continue;
        }
        let mut first = 0;
        if ON.contains(&ws[0].folded.as_str()) && ws.len() > 1 {
            first = 1;
        }
        let Some(found) = street_in(line, &ws[first..]) else {
            continue;
        };
        street = Some(found);
    }
    let mut street = street?;
    street.housenumber = housenumber;
    Some(street)
}

/// The street that `ws` are, if they start with a street type and
/// have a name after it.
fn street_in<'a>(line: &'a str, ws: &[Word]) -> Option<IranianAddress<'a>> {
    let first = ws.first()?;
    let last = ws.last()?;
    let text = &line[first.start..last.end];
    if let Some((_, full, _)) = TYPES.iter().find(|(t, _, _)| *t == first.folded) {
        if ws.len() < 2 {
            return None;
        }
        let name = &line[ws[1].start..last.end];
        return Some(IranianAddress {
            text,
            street: format!("{full} {name}"),
            housenumber: None,
        });
    }
    let joined = JOINED_TYPES.iter().find(|t| {
        first.folded.starts_with(**t) && first.folded.chars().count() > t.chars().count() + 2
    })?;
    let rest = &line[first.start..last.end];
    let cut = rest.char_indices().nth(joined.chars().count())?.0;
    Some(IranianAddress {
        text,
        street: format!("{joined} {}", &rest[cut..]),
        housenumber: None,
    })
}

/// The kind of way and the rest of a [match_key]ed Persian street name,
/// without its type and the titles at its start: `بلوار شهید چمران`
/// gives [Kind::Street] and `چمران`, `کوچه 7` gives [Kind::Alley] and
/// `7`, `حافظ` no kind and `حافظ`.
///
/// [match_key]: crate::matchers::street::match_key
fn kind_and_core(key: &str) -> (Option<Kind>, Vec<&str>) {
    let mut ws: Vec<&str> = key.split(' ').filter(|w| !w.is_empty()).collect();
    let mut kind = None;
    if let Some((_, _, k)) = ws
        .first()
        .and_then(|f| TYPES.iter().find(|(t, _, _)| t == f))
    {
        kind = Some(*k);
        ws.remove(0);
    }
    loop {
        let n = TITLES
            .iter()
            .filter(|t| t.len() < ws.len() && t.iter().zip(&ws).all(|(a, b)| a == b))
            .map(|t| t.len())
            .max();
        match n {
            Some(n) => {
                ws.drain(..n);
            }
            None => break,
        }
    }
    (kind, ws)
}

/// How close the [match_key]ed Persian street names `wanted` and `osm`
/// are, lower being closer, or `None` if they are different streets:
/// 0 if they are the same but for the titles at the start, as
/// `خیابان بهشتی` and `خیابان شهید بهشتی`; 1 if one has no type, as
/// `خیابان حجاب` and `حجاب`; 2 if one is a `خیابان` and the other a
/// `بلوار`, as `خیابان جام جم` and `بلوار جام جم`. A square is never an
/// alley or a street, nor a name without a type, and a name without a
/// letter, as `کوچه 7`, needs both types to be the same.
///
/// [match_key]: crate::matchers::street::match_key
pub(crate) fn iranian_street_distance(wanted: &str, osm: &str) -> Option<u8> {
    let (wk, wc) = kind_and_core(wanted);
    let (ok, oc) = kind_and_core(osm);
    if wc.is_empty() || wc != oc {
        return None;
    }
    let lettered = wc.iter().any(|w| w.chars().any(char::is_alphabetic));
    let wanted_type = wanted.split(' ').next();
    let osm_type = osm.split(' ').next();
    match (wk, ok) {
        (Some(a), Some(b)) if a == b => {
            let same_type = TYPES.iter().find(|t| Some(t.0) == wanted_type).map(|t| t.1)
                == TYPES.iter().find(|t| Some(t.0) == osm_type).map(|t| t.1);
            if same_type {
                Some(0)
            } else if lettered {
                Some(2)
            } else {
                None
            }
        }
        (None, None) => Some(0),
        _ if !lettered => None,
        // `میدان پارک` and `پارک`: a street of that name, maybe.
        (Some(Kind::Square), None) | (None, Some(Kind::Square)) => None,
        (Some(_), None) | (None, Some(_)) => Some(1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matchers::street::match_key;

    fn address(line: &str) -> Option<(String, Option<&str>)> {
        iranian_address(line).map(|a| (a.street, a.housenumber))
    }

    fn street(s: &str) -> Option<(String, Option<&'static str>)> {
        Some((s.to_string(), None))
    }

    #[test]
    fn test_iranian_address() {
        assert_eq!(
            address("میدان امام حسین، خیابان معلم، جنب آموزشگاه شاهد"),
            street("خیابان معلم")
        );
        assert_eq!(
            address("خیابان بهشتی، روبروی بانک توسعه و تعاون، نبش کوچه 7"),
            street("خیابان بهشتی")
        );
        assert_eq!(
            address("بلوار امام خمینی ، خیابان 17 شهریور ، جنب فرعی 13"),
            street("خیابان 17 شهریور")
        );
        assert_eq!(
            address(
                "بلوار امام خمینی، بین خیابان 43 و 41 ( نرسیده به بلوار پاسداران)، روبروی دبستان قدس"
            ),
            street("بلوار امام خمینی")
        );
        assert_eq!(
            address("میدان ساعت، ابتدای بلوار نگارستان"),
            street("بلوار نگارستان")
        );
        assert_eq!(
            address("انتهای خیابان دارایی، حدفاصل خیابان ملاصدرا و خیابان دارایی"),
            street("خیابان دارایی")
        );
        assert_eq!(
            address("بلوار امام خمینی بعد از مصلی امام،نبش خ فجر"),
            street("بلوار امام خمینی")
        );
        assert_eq!(
            address(
                "سعادت آباد، بلوارفرحزادی، ارغوان شرقی، خیابان عباس اناری، نبش خیابان شکوفان2، پلاک 126"
            ),
            Some(("خیابان عباس اناری".to_string(), Some("126")))
        );
        assert_eq!(
            address("سعادت آباد، بلوارفرحزادی، نبش کوچه ۱۶"),
            street("بلوار فرحزادی")
        );
        assert_eq!(
            address("خ فجر، پلاک ۱۲/۳"),
            Some(("خیابان فجر".to_string(), Some("۱۲/۳")))
        );
        assert_eq!(address("شهر صنعتی، بولوار الهیه"), street("بلوار الهیه"));
        assert_eq!(
            address("باغ ملی، خیابان شیخ بهایی، پلاک 125.1، طبقه همکف"),
            street("خیابان شیخ بهایی")
        );
        // Only near a street, or no street type.
        assert_eq!(address("چهارراه امام خمینی، جنب حسینیه علی اصغر"), None);
        assert_eq!(address("شهرک نسابه، نبش خیابان سید ضیا کمانه"), None);
        assert_eq!(address("اشکنان، کنار بانک تجارت"), None);
        assert_eq!(address("خیابان"), None);
        assert_eq!(address("Hemat Hyway, Persian golf lake"), None);
    }

    #[test]
    fn test_words() {
        let w: Vec<String> = words("روبه\u{200C}روی کوچه۴ هـلال كوي", 0)
            .into_iter()
            .map(|w| w.folded)
            .collect();
        assert_eq!(w, ["روبه", "روی", "کوچه", "4", "هلال", "کوی"]);
    }

    #[test]
    fn test_iranian_street_distance() {
        let d = |a: &str, b: &str| iranian_street_distance(&match_key(a), &match_key(b));
        assert_eq!(d("خیابان معلم", "خیابان معلم"), Some(0));
        assert_eq!(d("خیابان بهشتی", "خیابان شهید بهشتی"), Some(0));
        assert_eq!(
            d("بلوار ایت الله خامنه ای", "بلوار آیت‌الله خامنه‌ای"),
            Some(0)
        );
        assert_eq!(d("بلوار الهیه", "بولوار الهیه"), Some(0));
        assert_eq!(d("خیابان 17 شهریور", "خیابان ۱۷ شهریور"), Some(0));
        assert_eq!(d("خیابان حجاب", "حجاب"), Some(1));
        assert_eq!(d("خیابان بهشتی", "شهید بهشتی"), Some(1));
        assert_eq!(d("خیابان جام جم", "بلوار جام جم"), Some(2));
        assert_eq!(d("بلوار فرهنگیان", "میدان فرهنگیان"), None);
        assert_eq!(d("بلوار امام خمینی", "فلکه امام خمینی"), None);
        assert_eq!(d("خیابان امام حسین", "خیابان حسین"), None);
        assert_eq!(d("کوچه 7", "خیابان 7"), None);
        assert_eq!(d("کوچه 7", "7"), None);
        assert_eq!(d("خیابان شهید", "شهید"), Some(1));
        assert_eq!(d("میدان پارک", "پارک"), None);
    }
}
