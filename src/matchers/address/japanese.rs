//! Japanese block addresses, as in `静岡県袋井市上山梨４丁目１番１号`:
//! a district (町字, here `上山梨四丁目`), a block (街区符号, `1`) and a
//! house number (住居番号, `1`), with no street. OSM tags them as
//! `addr:neighbourhood`, `addr:block_number` and `addr:housenumber`
//! ([JA:Key:addr:*](https://wiki.openstreetmap.org/wiki/JA:Key:addr:*)).
//! See `docs/notes/2026-12-26-japanese-addresses.md`.
//!
//! The explicit form `N番N号` ([explicit_numbers]) is always written
//! in towns that number their houses by 住居表示 (residence
//! indication). A short form such as `1-9-1` ([short_numbers]) may be
//! that, or a land-lot number (地番), which can't be told apart from
//! the text alone.

use unicode_normalization::UnicodeNormalization;

/// The numbers of a Japanese address in the explicit form `N番N号`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct JapaneseNumbers<'a> {
    /// The line before the block number, which ends with the district,
    /// as in `静岡県袋井市上山梨４丁目`.
    pub(crate) head: &'a str,
    /// The numbers as written, as in `１番１号`.
    pub(crate) text: &'a str,
    /// The block number in ASCII digits, as in `1`.
    pub(crate) block: String,
    /// The house number in ASCII digits, as in `1`.
    pub(crate) house: String,
}

/// The ASCII digit of `c`, which may be a full-width digit.
fn digit(c: char) -> Option<char> {
    match c {
        '0'..='9' => Some(c),
        '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32),
        _ => None,
    }
}

/// The digits at the start of `s`, in ASCII without leading zeros, and
/// their length in bytes; `None` if `s` doesn't start with a digit.
fn number(s: &str) -> Option<(String, usize)> {
    let mut digits = String::new();
    let mut len = 0;
    for c in s.chars() {
        let Some(d) = digit(c) else { break };
        digits.push(d);
        len += c.len_utf8();
    }
    if digits.is_empty() {
        return None;
    }
    let trimmed = digits.trim_start_matches('0');
    let value = if trimmed.is_empty() { "0" } else { trimmed };
    Some((value.to_string(), len))
}

/// The numbers of the Japanese address `line`, if it writes them in
/// the explicit form `N番N号`, as in `東京都渋谷区神宮前一丁目5番3号`,
/// with ASCII or full-width digits. `None` for land-lot numbers
/// (`123番地4`), the short forms (`1-5-3`), or more than one `番…号`.
pub(crate) fn explicit_numbers(line: &str) -> Option<JapaneseNumbers<'_>> {
    let mut found = None;
    for (at, c) in line.char_indices() {
        if digit(c).is_none() {
            continue;
        }
        // Only at the start of a number.
        if line[..at].chars().next_back().and_then(digit).is_some() {
            continue;
        }
        let (block, len) = number(&line[at..])?;
        let rest = &line[at + len..];
        let Some(rest) = rest.strip_prefix('番') else {
            continue;
        };
        if rest.starts_with('地') {
            return None;
        }
        let Some((house, house_len)) = number(rest) else {
            continue;
        };
        let after = &rest[house_len..];
        if !after.starts_with('号') {
            continue;
        }
        if found.is_some() {
            return None;
        }
        let end = line.len() - after.len() + '号'.len_utf8();
        found = Some(JapaneseNumbers {
            head: &line[..at],
            text: &line[at..end],
            block,
            house,
        });
    }
    found
}

/// Whether `c` is a dash between numbers, as Japanese addresses write
/// it: `-`, `－`, `‐`, `−`, `ー`, `―`, `–` or `—`.
fn is_dash(c: char) -> bool {
    matches!(
        c,
        '-' | '－' | '‐' | '‑' | '‒' | '–' | '—' | '―' | '−' | 'ー' | 'ｰ'
    )
}

/// The numbers of a Japanese address in a short form, which
/// [short_numbers] reads.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ShortNumbers<'a> {
    /// The line before the numbers, which ends with the district, as in
    /// `静岡県袋井市上山梨４丁目` or `静岡県袋井市上山梨`.
    pub(crate) head: &'a str,
    /// The numbers as written, as in `１－１` or `４－１－１`.
    pub(crate) text: &'a str,
    /// The chōme, in ASCII digits, if the numbers give it as their
    /// first part (`4` in `上山梨4-1-1`); `None` if `head` ends with it
    /// (`上山梨4丁目1-1`).
    pub(crate) chome: Option<String>,
    /// The block number in ASCII digits.
    pub(crate) block: String,
    /// The house number in ASCII digits.
    pub(crate) house: String,
}

/// The numbers of the Japanese address `line` in a short form: a
/// chōme, block and house as `4-1-1`, or a block and house after the
/// chōme as `4丁目1-1` or `4丁目1番1`. These are residence indication
/// (住居表示) only if the district uses it; otherwise they may be
/// land-lot numbers, so a caller must confirm them, as against OSM's
/// own addresses. `None` for other forms, for `番地`, for more than
/// three numbers (`1-2-3-101`), or if the line has more than one such
/// group of numbers.
pub(crate) fn short_numbers(line: &str) -> Option<ShortNumbers<'_>> {
    if line.contains("番地") {
        return None;
    }
    let mut found = None;
    // The end of the last group of numbers, whose parts don't start
    // groups of their own.
    let mut seen = 0;
    for (at, c) in line.char_indices() {
        if at < seen
            || digit(c).is_none()
            || line[..at].chars().next_back().and_then(digit).is_some()
        {
            continue;
        }
        // The numbers, each followed by a dash or `番` before the next.
        let mut numbers = Vec::new();
        let mut end = at;
        let mut rest = &line[at..];
        while let Some((n, len)) = number(rest) {
            numbers.push(n);
            end = line.len() - rest.len() + len;
            rest = &rest[len..];
            let Some(sep) = rest.chars().next() else {
                break;
            };
            let after = &rest[sep.len_utf8()..];
            if (is_dash(sep) || sep == '番') && after.chars().next().and_then(digit).is_some() {
                rest = after;
            } else {
                break;
            }
        }
        seen = end;
        let after_chome = line[..at].trim_end().ends_with("丁目");
        let (chome, block, house) = match (after_chome, numbers.as_slice()) {
            (true, [block, house]) => (None, block, house),
            (false, [chome, block, house]) => (Some(chome.clone()), block, house),
            // A postcode such as `780-0056`, or `1-2-3-101`.
            _ => continue,
        };
        if found.is_some() {
            return None;
        }
        found = Some(ShortNumbers {
            head: &line[..at],
            text: &line[at..end],
            chome,
            block: block.clone(),
            house: house.clone(),
        });
    }
    found
}

/// The value of a kanji numeral up to 99, as in `十一` for 11.
fn kanji_number(s: &str) -> Option<u32> {
    let value = |c: char| "〇一二三四五六七八九".chars().position(|k| k == c);
    let chars: Vec<char> = s.chars().collect();
    match chars.iter().position(|&c| c == '十') {
        Some(at) => {
            let tens = match &chars[..at] {
                [] => 1,
                [c] => value(*c)?,
                _ => return None,
            };
            let ones = match &chars[at + 1..] {
                [] => 0,
                [c] => value(*c)?,
                _ => return None,
            };
            Some((tens * 10 + ones) as u32)
        }
        None if chars.len() == 1 => value(chars[0]).map(|v| v as u32),
        None => None,
    }
}

/// `name`, a Japanese district or a line, in a form to compare by:
/// NFKC, so that `４` is `4`; without spaces; with the chōme in ASCII
/// digits, so that `一丁目` is `1丁目`; with `ヶ`, `ヵ` and `が` as
/// `ケ`, and `ノ` and `之` as `の`, which are spelled either way, as in
/// `松が谷` and `松ケ谷`.
pub(crate) fn japanese_key(name: &str) -> String {
    let folded: String = name
        .nfkc()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            'ヶ' | 'ヵ' | 'が' => 'ケ',
            'ノ' | '之' => 'の',
            c => c,
        })
        .collect();
    let mut key = String::with_capacity(folded.len());
    let mut rest = folded.as_str();
    while let Some(at) = rest.find("丁目") {
        let before = &rest[..at];
        let start = before
            .char_indices()
            .rev()
            .take_while(|(_, c)| "〇一二三四五六七八九十".contains(*c))
            .last()
            .map(|(i, _)| i);
        match start.and_then(|s| kanji_number(&before[s..]).map(|n| (s, n))) {
            Some((s, n)) => {
                key.push_str(&before[..s]);
                key.push_str(&n.to_string());
            }
            None => key.push_str(before),
        }
        key.push_str("丁目");
        rest = &rest[at + "丁目".len()..];
    }
    key.push_str(rest);
    key
}

/// Whether a district may start right after `c`: after the end of a
/// prefecture, city, ward, town, village or county, after `字` as in
/// `大字`, or after a space or comma.
fn is_district_boundary(c: char) -> bool {
    matches!(
        c,
        '都' | '道' | '府' | '県' | '市' | '区' | '町' | '村' | '郡' | '字' | ',' | '、' | '，'
    ) || c.is_whitespace()
}

/// Where the district `name` starts in `head`, the line before the
/// numbers, if `head` ends with `name` as [japanese_key] compares them,
/// and the district starts `head` or follows a [is_district_boundary]:
/// so `上山梨四丁目` in `袋井市上山梨４丁目`, but not `山梨4丁目`.
pub(crate) fn district_start(head: &str, name: &str) -> Option<usize> {
    let wanted = japanese_key(name);
    // Not a bare chōme, such as `1丁目`, which some buildings have in
    // `addr:neighbourhood` beside the town in `addr:quarter`.
    if wanted.is_empty() || wanted.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let head = head.trim_end();
    for (at, _) in head.char_indices() {
        if japanese_key(&head[at..]) != wanted {
            continue;
        }
        let boundary = head[..at]
            .chars()
            .next_back()
            .is_none_or(is_district_boundary);
        if boundary {
            return Some(at);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_explicit_numbers() {
        let numbers = explicit_numbers("静岡県袋井市上山梨４丁目１番１号").unwrap();
        assert_eq!(numbers.head, "静岡県袋井市上山梨４丁目");
        assert_eq!(numbers.text, "１番１号");
        assert_eq!((numbers.block.as_str(), numbers.house.as_str()), ("1", "1"));

        let numbers =
            explicit_numbers("大阪府高槻市西真上１丁目３６番８号　ソレイユ西真上１階").unwrap();
        assert_eq!(numbers.head, "大阪府高槻市西真上１丁目");
        assert_eq!(numbers.text, "３６番８号");
        assert_eq!(
            (numbers.block.as_str(), numbers.house.as_str()),
            ("36", "8")
        );

        let numbers = explicit_numbers("東京都渋谷区神宮前1丁目05番03号").unwrap();
        assert_eq!((numbers.block.as_str(), numbers.house.as_str()), ("5", "3"));

        // Land-lot numbers, short forms and no numbers.
        assert_eq!(explicit_numbers("福岡県久留米市旭町６７番地"), None);
        assert_eq!(explicit_numbers("石川県白山市横江町5219番地1号"), None);
        assert_eq!(explicit_numbers("東京都台東区松が谷1-12-10"), None);
        assert_eq!(explicit_numbers("愛知県豊田市志賀町荒田５－１"), None);
        assert_eq!(explicit_numbers("北海道札幌市中央区北1条西2丁目"), None);
        // `番` without `号`.
        assert_eq!(explicit_numbers("宮城県仙台市青葉区一番町1番"), None);
        // Two addresses in one line.
        assert_eq!(explicit_numbers("本町1丁目2番3号・本町1丁目2番4号"), None);
    }

    #[test]
    fn test_short_numbers() {
        let n = short_numbers("静岡県袋井市上山梨４丁目１－１").unwrap();
        assert_eq!(n.head, "静岡県袋井市上山梨４丁目");
        assert_eq!(n.text, "１－１");
        assert_eq!(n.chome, None);
        assert_eq!((n.block.as_str(), n.house.as_str()), ("1", "1"));

        let n = short_numbers("東京都台東区松が谷1-12-10").unwrap();
        assert_eq!(n.head, "東京都台東区松が谷");
        assert_eq!(n.text, "1-12-10");
        assert_eq!(n.chome.as_deref(), Some("1"));
        assert_eq!((n.block.as_str(), n.house.as_str()), ("12", "10"));

        let n = short_numbers("高知県高知市北本町３－８－１５　市川ビル１Ｆ").unwrap();
        assert_eq!(n.text, "３－８－１５");
        assert_eq!(n.chome.as_deref(), Some("3"));

        let n = short_numbers("大阪府池田市城南3丁目1‐15 ザ・ライオンズ池田Ｉ棟 101").unwrap();
        assert_eq!(n.head, "大阪府池田市城南3丁目");
        assert_eq!((n.block.as_str(), n.house.as_str()), ("1", "15"));

        let n = short_numbers("埼玉県川口市芝西１丁目２７番２７").unwrap();
        assert_eq!((n.block.as_str(), n.house.as_str()), ("27", "27"));

        // Not a short form of three parts, or of two after the chōme.
        assert_eq!(short_numbers("愛知県豊田市志賀町荒田５－１"), None);
        assert_eq!(short_numbers("山梨県南巨摩郡身延町釜額４９４"), None);
        assert_eq!(short_numbers("福岡県久留米市旭町６７番地"), None);
        assert_eq!(
            short_numbers("東京都品川区西五反田３丁目６－２３－１Ａ"),
            None
        );
        assert_eq!(short_numbers("東京都練馬区高野台1-7-3-101"), None);
        // A postcode before the address.
        let n = short_numbers("〒780-0056 高知県高知市北本町３－８－１５").unwrap();
        assert_eq!(n.chome.as_deref(), Some("3"));
        // Two addresses.
        assert_eq!(short_numbers("本町1-2-3・本町1-2-4"), None);
    }

    #[test]
    fn test_japanese_key() {
        assert_eq!(japanese_key("上山梨四丁目"), "上山梨4丁目");
        assert_eq!(japanese_key("上山梨４丁目"), "上山梨4丁目");
        assert_eq!(japanese_key("西新宿十一丁目"), "西新宿11丁目");
        assert_eq!(japanese_key("北二十丁目"), "北20丁目");
        assert_eq!(japanese_key("一番町"), "一番町");
        assert_eq!(japanese_key("松が谷 二丁目"), "松ケ谷2丁目");
        assert_eq!(japanese_key("松ヶ谷2丁目"), "松ケ谷2丁目");
        assert_eq!(japanese_key("武庫之荘"), "武庫の荘");
        assert_eq!(japanese_key("樋ノ沖"), "樋の沖");
    }

    #[test]
    fn test_kanji_number() {
        assert_eq!(kanji_number("一"), Some(1));
        assert_eq!(kanji_number("十"), Some(10));
        assert_eq!(kanji_number("十一"), Some(11));
        assert_eq!(kanji_number("二十"), Some(20));
        assert_eq!(kanji_number("二十三"), Some(23));
        assert_eq!(kanji_number("一二"), None);
    }

    #[test]
    fn test_district_start() {
        let head = "静岡県袋井市上山梨４丁目";
        assert_eq!(
            district_start(head, "上山梨四丁目"),
            Some("静岡県袋井市".len())
        );
        assert_eq!(district_start(head, "山梨四丁目"), None);
        assert_eq!(district_start(head, "上山梨三丁目"), None);
        assert_eq!(district_start("上山梨４丁目", "上山梨四丁目"), Some(0));
        assert_eq!(
            district_start("東京都中央区銀座５丁目 ", "銀座五丁目"),
            Some("東京都中央区".len())
        );
        // A district without chōme.
        assert_eq!(
            district_start("東京都渋谷区大山町", "大山町"),
            Some("東京都渋谷区".len())
        );
        // `字` before the district.
        assert_eq!(
            district_start("秋田市広面字樋ノ沖", "樋の沖"),
            Some("秋田市広面字".len())
        );
        // A bare chōme, as some buildings have in `addr:neighbourhood`.
        assert_eq!(district_start("札幌市豊平区平岸3条9丁目", "9丁目"), None);
        assert_eq!(district_start("袋井市本町1丁目", "1丁目"), None);
    }
}
