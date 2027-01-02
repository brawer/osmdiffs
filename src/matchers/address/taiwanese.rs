//! Taiwanese addresses, as in `新北市新店區安康路三段41號1樓`: written
//! from large to small and without spaces, with an optional postcode,
//! the city or county (`新北市`, `彰化縣`), the district (`新店區`, or a
//! `鄉`, `鎮` or `市`), optionally the village (`里`, `村`) and its
//! neighbourhood (`13鄰`), the street (`路`, `街`, `大道`) with its
//! section (`三段`), lane (`379巷`) and alley (`5弄`), the house number
//! (`41號`, `33之1號`) and the floor (`1樓`, `B1`).
//! See [brawer/osmdiffs#1362](https://github.com/brawer/osmdiffs/issues/1362).
//!
//! OSM Taiwan puts the lane and alley into `addr:street`
//! (`後港一路56巷14弄`), and the shops that OSM shares with ATP write
//! the house number without `號` (`165`) and the floor as a number
//! (`1`, `B1`), so that is how [taiwanese_addresses] gives them.
//!
//! Taiwan writes traditional characters, but not always the same ones:
//! OSM writes `臺北市` and `臺灣大道`, ATP mostly `台北市` and `台灣大道`.
//! [taiwanese_key] folds them, by the one-character rules of Unicode
//! CLDR's `Simplified-Traditional` transform (`traditional_simplified.tsv`,
//! made by `scripts/generate_traditional_simplified.py`). The fold is
//! only for Taiwanese streets: in the [match_key] of all names, it made
//! matching admin units in Japan and Taiwan slightly worse
//! ([brawer/osmdiffs#1212](https://github.com/brawer/osmdiffs/issues/1212)).
//!
//! [match_key]: crate::matchers::street::match_key

use super::text::ascii_digit as digit;
use std::collections::HashMap;
use std::sync::LazyLock;

/// The simplified forms of traditional Chinese characters, from
/// `traditional_simplified.tsv`.
static SIMPLIFIED: LazyLock<HashMap<char, char>> = LazyLock::new(|| {
    include_str!("../traditional_simplified.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut chars = line.chars();
            match (chars.next(), chars.next(), chars.next(), chars.next()) {
                (Some(trad), Some('\t'), Some(simp), None) => Some((trad, simp)),
                _ => None,
            }
        })
        .collect()
});

/// The parts of a Taiwanese address that [taiwanese_addresses] reads.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TaiwaneseAddress<'a> {
    /// The line before the house number, which ends with the street,
    /// as in `新北市新店區安康路三段`.
    pub(crate) head: &'a str,
    /// The house number as written, as in `41號` or `３３之１號`.
    pub(crate) number_text: &'a str,
    /// The house number in ASCII digits and without `號`, as in `41`,
    /// `33之1` or `209-1`, or several, separated by `;`, as in `85;87`.
    pub(crate) housenumber: String,
    /// The unit, as OSM's import writes it in `addr:unit`: `6` of
    /// `276號之6`, a part of number 276 (unlike `276之6號`, a number of
    /// its own), or `3` of `1樓之3`, a unit on the first floor.
    pub(crate) unit: Option<String>,
    /// The unit after the floor as written, as `之3` of `1樓之3`; `None`
    /// for the unit of `276號之6`, which is in [Self::number_text].
    pub(crate) unit_text: Option<&'a str>,
    /// The floor as written, as in `1樓` or `B1`, if the line gives it
    /// right after the house number.
    pub(crate) floor_text: Option<&'a str>,
    /// The floor as OSM Taiwan's shops write it, as in `1` or `B1`.
    pub(crate) floor: Option<String>,
}

/// The digits at the start of `s` in ASCII, and their length in bytes;
/// `None` if `s` doesn't start with a digit.
fn number(s: &str) -> Option<(String, usize)> {
    let mut digits = String::new();
    let mut len = 0;
    for c in s.chars() {
        let Some(d) = digit(c) else { break };
        digits.push(d);
        len += c.len_utf8();
    }
    (!digits.is_empty()).then_some((digits, len))
}

/// The value of a Chinese numeral from 1 to 99, as in `十二` for 12.
fn chinese_number(s: &str) -> Option<u32> {
    let value = |c: char| {
        "〇一二三四五六七八九"
            .chars()
            .position(|k| k == c)
            .map(|v| v as u32)
    };
    let chars: Vec<char> = s.chars().collect();
    let n = match chars.iter().position(|&c| c == '十') {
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
            tens * 10 + ones
        }
        None => match chars.as_slice() {
            [c] => value(*c)?,
            _ => return None,
        },
    };
    (n > 0).then_some(n)
}

/// A number at the start of `s`: digits, then optionally `之`, `附` or
/// a dash and more digits, as in `33之1`, `170附1` or `209-1`. The number in ASCII
/// digits, and its length in bytes.
fn one_number(s: &str) -> Option<(String, usize)> {
    let (mut out, mut len) = number(s)?;
    loop {
        let rest = &s[len..];
        let Some(sep) = rest.chars().next() else {
            break;
        };
        let sep_out = match sep {
            '之' => "之",
            // `170附1號`, as OSM's import writes it too.
            '附' => "附",
            '-' | '－' | '‐' | '–' => "-",
            _ => break,
        };
        let Some((more, more_len)) = number(&rest[sep.len_utf8()..]) else {
            break;
        };
        out.push_str(sep_out);
        out.push_str(&more);
        len += sep.len_utf8() + more_len;
    }
    Some((out, len))
}

/// Whether `c` separates house numbers, as in `85、87號`, `378.380號` or
/// `483, 485號`.
fn is_number_separator(c: char) -> bool {
    matches!(
        c,
        '、' | '.' | '．' | ',' | '，' | '及' | '&' | '＆' | ';' | '；'
    )
}

/// The house numbers at the start of `s`, each a [one_number] with
/// `號` after it, as in `41號`, `33之1號`, `276號之6` or `209-1號`, or
/// several, as in `74號76號`, `85、87號` or `483, 485號`: in ASCII
/// digits and without `號` (`41`, `33之1`), but `276號之6` as it is,
/// and their length in bytes. A number without `號` counts only before another one, so
/// `1` of `41號1樓` doesn't.
fn house_numbers(s: &str) -> Option<(Vec<String>, usize)> {
    let mut numbers = Vec::new();
    // The numbers up to the last with `號`, and where that one ends.
    let mut kept = (0, 0);
    let mut at = 0;
    while let Some((mut value, len)) = one_number(&s[at..]) {
        at += len;
        let spaces = s[at..].len() - s[at..].trim_start().len();
        let marked = s[at + spaces..].starts_with(['號', '号']);
        if marked {
            at += spaces + '號'.len_utf8();
            // `276號之6`, a part of number 276, unlike `276之6號`, which
            // is a number of its own; also `52號附1`.
            for (sep, mark) in [('之', "號之"), ('附', "號附")] {
                if let Some(rest) = s[at..].strip_prefix(sep)
                    && let Some((more, more_len)) = number(rest)
                {
                    value.push_str(mark);
                    value.push_str(&more);
                    at += sep.len_utf8() + more_len;
                    break;
                }
            }
        }
        numbers.push(value);
        if marked {
            kept = (numbers.len(), at);
        }
        // The next number, right after `號` or after a separator.
        let rest = &s[at..];
        let after_sep = rest.strip_prefix(is_number_separator).map(str::trim_start);
        match after_sep {
            Some(next) if next.starts_with(|c| digit(c).is_some()) => at = s.len() - next.len(),
            _ if marked && rest.starts_with(|c| digit(c).is_some()) => {}
            _ => break,
        }
    }
    let (count, end) = kept;
    if count == 0 {
        return None;
    }
    numbers.truncate(count);
    Some((numbers, end))
}

/// The value of the Chinese numeral at the start of `s`, as in `十二`
/// or the financial `壹`, and its length in bytes.
fn leading_chinese_number(s: &str) -> Option<(u32, usize)> {
    let numeral: String = s
        .chars()
        .take_while(|c| "一二三四五六七八九十壹貳參叁".contains(*c))
        .collect();
    let plain: String = numeral
        .chars()
        .map(|c| match c {
            '壹' => '一',
            '貳' => '二',
            '參' | '叁' => '三',
            c => c,
        })
        .collect();
    Some((chinese_number(&plain)?, numeral.len()))
}

/// One floor at the start of `s`, as in `1樓`, `一樓`, `壹樓`, `十二樓`,
/// mainland China's `1层` and `一层`, `1F`, `B1`, `B1樓`, `地下1樓` or a bare `1`, after spaces: as OSM
/// Taiwan's shops write it in `addr:floor` (`1`, `12`, `B1`), its
/// length in bytes, and whether it says that it is a floor (with `樓`,
/// `F` or as a basement), which a bare `1` doesn't.
fn one_floor(s: &str) -> Option<(String, usize, bool)> {
    let trimmed = s.trim_start();
    let skipped = s.len() - trimmed.len();
    let s = trimmed;
    let value = |s: &str| {
        number(s)
            .map(|(n, len)| (n.trim_start_matches('0').to_string(), len))
            .or_else(|| leading_chinese_number(s).map(|(n, len)| (n.to_string(), len)))
            .filter(|(n, _)| !n.is_empty())
    };
    let unit_len = |rest: &str| {
        let rest_trimmed = rest.trim_start();
        rest_trimmed
            .chars()
            .next()
            .filter(|c| matches!(c, '樓' | '楼' | '层' | '層' | 'F' | 'f' | 'Ｆ'))
            .map(|c| rest.len() - rest_trimmed.len() + c.len_utf8())
    };
    // `B1`, `B1樓`, `B1F`, `地下1樓`, `地下一樓`.
    let basement = s
        .strip_prefix(['B', 'b', 'Ｂ'])
        .map(|rest| (rest, s.len() - rest.len(), false))
        .or_else(|| {
            s.strip_prefix("地下")
                .map(|rest| (rest, "地下".len(), true))
        });
    let (n, end, marked) = match basement {
        Some((rest, prefix, needs_unit)) => {
            let (n, len) = value(rest)?;
            let unit = unit_len(&rest[len..]);
            if needs_unit && unit.is_none() {
                return None;
            }
            (format!("B{n}"), prefix + len + unit.unwrap_or(0), true)
        }
        None => {
            let (n, len) = value(s)?;
            match unit_len(&s[len..]) {
                Some(unit) => (n, len + unit, true),
                None => (n, len, false),
            }
        }
    };
    // Not `1樓A` or `12F3`, but `1樓2樓`.
    let after_letter = s[..end].ends_with(|c: char| c.is_ascii_alphanumeric() || c == 'Ｆ');
    if s[end..]
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || (after_letter && digit(c).is_some()))
    {
        return None;
    }
    Some((n, skipped + end, marked))
}

/// The floors at the start of `s`, each a [one_floor], as in `1樓` or
/// `B1`, or several, as in `1、2樓`, `1.2樓`, `1樓2樓` or `1樓及2樓`,
/// as OSM Taiwan's shops write them in `addr:floor`, separated by `;`
/// (`1`, `1;2`), and their length in bytes. A bare number counts only
/// before a floor that says it is one, so `2` of `1樓2` doesn't.
fn floors(s: &str) -> Option<(String, usize)> {
    let mut values: Vec<String> = Vec::new();
    let mut kept = (0, 0);
    let mut at = 0;
    while let Some((value, len, marked)) = one_floor(&s[at..]) {
        at += len;
        if !values.contains(&value) {
            values.push(value);
        }
        if marked {
            kept = (values.len(), at);
        }
        let rest = &s[at..];
        let after_sep = rest
            .strip_prefix(['、', '.', '．', ',', '，', '及', '和', '。'])
            .map(str::trim_start);
        match after_sep {
            Some(next) => at = s.len() - next.len(),
            None if marked => {}
            None => break,
        }
    }
    let (count, end) = kept;
    if count == 0 {
        return None;
    }
    values.truncate(count);
    Some((values.join(";"), end))
}

/// The `No.` of a number at the start of `s`, as Chinese addresses in
/// English write it (`No.379`, `No. 505`, `No 32`, `NO.1`), and its
/// length in bytes with the spaces after it.
fn numero_mark(s: &str) -> Option<usize> {
    let rest = s
        .strip_prefix("No")
        .or_else(|| s.strip_prefix("NO"))
        .or_else(|| s.strip_prefix("no"))?;
    let rest = rest.strip_prefix(['.', '．']).unwrap_or(rest);
    let trimmed = rest.trim_start();
    trimmed
        .starts_with(|c: char| c.is_ascii_digit())
        .then_some(s.len() - trimmed.len())
}

/// A house number at the start of `s` after [numero_mark], as `379`,
/// `1-3` or `18A`: its length in bytes, if a space, a comma or the end
/// follows it.
fn numero_number(s: &str) -> Option<usize> {
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let mut end = digits;
    if let Some(rest) = s[end..].strip_prefix('-') {
        let more = rest.bytes().take_while(u8::is_ascii_digit).count();
        if more > 0 {
            end += 1 + more;
        }
    }
    if s[end..].starts_with(|c: char| c.is_ascii_uppercase())
        && !s[end + 1..].starts_with(|c: char| c.is_ascii_alphabetic())
    {
        end += 1;
    }
    s[end..]
        .chars()
        .next()
        .is_none_or(|c| c.is_whitespace() || matches!(c, ',' | '，'))
        .then_some(end)
}

/// The streets and house numbers that the mainland Chinese `line`
/// writes in English with `No.`, as hotels and shops there do, in their
/// order: `Huabei Road` and `379` of `No.379 Huabei Road, Shahekou
/// District`, of `No. 245, Zhongzhouzhong Road` (the street in the next
/// part), and of `Jingyuan road no.15`. Parts are separated by commas.
/// A street must be Latin text of two words or more, without digits
/// but in ordinals (`Chengnan 1st Road`), so that `No. 3777 Block A1`
/// isn't read as a street.
pub(crate) fn numbered_english_streets(line: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    if line.chars().any(is_han) {
        return found;
    }
    let parts: Vec<&str> = line.split([',', '，']).map(str::trim).collect();
    // Digits only in ordinals, as `1st` of `Chengnan 1st Road`.
    let is_ordinal = |w: &str| {
        let digits = w.bytes().take_while(u8::is_ascii_digit).count();
        digits > 0
            && ["st", "nd", "rd", "th"]
                .iter()
                .any(|s| w[digits..].eq_ignore_ascii_case(s))
    };
    let is_street = |s: &str| {
        s.chars().any(|c| c.is_ascii_alphabetic())
            && s.chars().all(|c| {
                c.is_ascii_alphanumeric()
                    || c.is_whitespace()
                    || matches!(c, '.' | '\'' | '’' | '-')
            })
            && s.split_whitespace()
                .all(|w| !w.contains(|c: char| c.is_ascii_digit()) || is_ordinal(w))
            && s.split_whitespace().count() >= 2
    };
    for (i, part) in parts.iter().enumerate() {
        // `No.379 Huabei Road`, `No. 245` and the next part.
        if let Some(mark) = numero_mark(part)
            && let Some(len) = numero_number(&part[mark..])
        {
            let number = &part[mark..mark + len];
            let rest = part[mark + len..].trim();
            if rest.is_empty() {
                if let Some(next) = parts.get(i + 1).filter(|n| is_street(n)) {
                    found.push((*next, number));
                }
            } else if is_street(rest) {
                found.push((rest, number));
            }
            continue;
        }
        // `Jingyuan road no.15`.
        if let Some(at) = part.rfind([' ']).map(|at| at + 1)
            && let Some(mark) = numero_mark(&part[at..])
            && let Some(len) = numero_number(&part[at + mark..])
            && at + mark + len == part.len()
        {
            let street = part[..at].trim();
            if is_street(street) {
                found.push((street, &part[at + mark..]));
            }
        }
    }
    found
}

/// Whether `c` is a Han character, as Chinese addresses write them.
fn is_han(c: char) -> bool {
    matches!(c,
        '\u{3400}'..='\u{4DBF}'
        | '\u{4E00}'..='\u{9FFF}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{20000}'..='\u{3FFFF}')
}

/// The parts of the Taiwanese address `line`, as in
/// `新北市新店區安康路三段41號1樓`: the line before the house number, the
/// house number with `號` (`41號`, `33之1號`, `209-1號`, the temporary
/// `臨528號`), in ASCII or full-width digits, and the floor right after
/// it. `None` if `line` has no Han character, no such house number, or
/// more than one; see [taiwanese_addresses] for those.
#[cfg(test)]
fn taiwanese_address(line: &str) -> Option<TaiwaneseAddress<'_>> {
    let mut found = taiwanese_addresses(line);
    if found.len() == 1 { found.pop() } else { None }
}

/// The addresses in the Taiwanese `line`, as [taiwanese_addresses] reads
/// them, in their order: usually one, but two for a corner shop, as in
/// `高雄市鳳山區維新路97號光明路111號`. The head of each is the line
/// before its house number, so the head of the second one holds the
/// first address.
pub(crate) fn taiwanese_addresses(line: &str) -> Vec<TaiwaneseAddress<'_>> {
    let mut found = Vec::new();
    if !line.chars().any(is_han) {
        return found;
    }
    // The end of the last house number, whose parts, as the `1` of
    // `33之1號`, don't start house numbers of their own.
    let mut seen = 0;
    // The end of the last address, after its floor and unit.
    let mut end_of_last = 0;
    for (at, c) in line.char_indices() {
        if at < seen || digit(c).is_none() {
            continue;
        }
        // Only at the start of a number, after the street, as in
        // `忠孝東路七段 371 號`, or after `臨` of a temporary number,
        // as in `彰興路一段臨528號`, which OSM's import writes as
        // `臨528號`.
        let before = line[..at].trim_end();
        let (start, temporary) = match before.strip_suffix('臨') {
            Some(street) => (street.len(), true),
            None => (at, false),
        };
        match line[..start].trim_end().chars().next_back() {
            Some(prev) if is_han(prev) => {}
            _ => continue,
        }
        let Some((numbers, len)) = house_numbers(&line[at..]) else {
            continue;
        };
        // `276號之6`, a part of number 276, goes to `addr:unit`, as OSM's
        // import has it: `276` and `6`; `52號附1` as `52` and `附1`.
        let (mut housenumber, unit) = match numbers.as_slice() {
            [one] => {
                if let Some((number, unit)) = one.split_once("號之") {
                    (number.to_string(), Some(unit.to_string()))
                } else if let Some((number, unit)) = one.split_once("號附") {
                    (number.to_string(), Some(format!("附{unit}")))
                } else {
                    (one.clone(), None)
                }
            }
            _ => (numbers.join(";"), None),
        };
        if temporary {
            housenumber.insert(0, '臨');
        }
        let end = at + len;
        let (floor, floor_text, floor_end) = match floors(&line[end..]) {
            Some((floor, floor_len)) => (
                Some(floor),
                Some(line[end..end + floor_len].trim_start()),
                end + floor_len,
            ),
            None => (None, None, end),
        };
        // `3` of `1樓之3`, a unit on the floor, which OSM's import has in
        // `addr:unit` too; only one unit, and only after one floor.
        let mut unit = unit;
        let mut unit_text = None;
        let mut last = floor_end;
        if unit.is_none()
            && floor.as_deref().is_some_and(|f| !f.contains(';'))
            && let Some(rest) = line[floor_end..].strip_prefix('之')
            && let Some((n, len)) = number(rest)
        {
            unit = Some(n);
            last = floor_end + '之'.len_utf8() + len;
            unit_text = Some(&line[floor_end..last]);
        }
        // `48號1樓50號1樓` and `82號84號`, more numbers on the same street
        // right after the floor: `48;50`, on floor 1 if the floors agree.
        // Not the digits of a floor or unit, as `2` of `1F2F`.
        seen = last;
        if let Some(prev) = found.last_mut()
            && end_of_last <= start
            && line[end_of_last..start]
                .chars()
                .all(|c| c.is_whitespace() || is_number_separator(c) || matches!(c, '和' | '與'))
            && prev.unit.is_none()
            && unit.is_none()
        {
            let prev_start = prev.number_text.as_ptr() as usize - line.as_ptr() as usize;
            prev.number_text = &line[prev_start..end];
            if !prev.housenumber.split(';').any(|n| n == housenumber) {
                prev.housenumber.push(';');
                prev.housenumber.push_str(&housenumber);
            }
            if floor.is_some() && floor != prev.floor {
                prev.floor = None;
                prev.floor_text = None;
            }
            end_of_last = last;
            continue;
        }
        end_of_last = last;
        found.push(TaiwaneseAddress {
            head: &line[..start],
            number_text: &line[start..end],
            housenumber,
            unit,
            unit_text,
            floor_text,
            floor,
        });
    }
    found
}

/// `c` in the form that [taiwanese_key] compares: ASCII for full-width
/// digits and letters, simplified for traditional characters.
fn fold_char(c: char) -> char {
    if let Some(d) = digit(c) {
        return d;
    }
    // `建國路ㄧ段`, with the Bopomofo `ㄧ` for `一`.
    if c == 'ㄧ' {
        return '一';
    }
    if ('Ａ'..='Ｚ').contains(&c) || ('ａ'..='ｚ').contains(&c) {
        return char::from_u32(c as u32 - 'Ａ' as u32 + 'A' as u32).unwrap_or(c);
    }
    SIMPLIFIED.get(&c).copied().unwrap_or(c)
}

/// The Chinese numeral for `n` from 1 to 99, as `十二` for 12.
fn chinese_numeral(n: u32) -> Option<String> {
    let ones = |d: u32| "一二三四五六七八九".chars().nth(d as usize - 1);
    let (tens, one) = (n / 10, n % 10);
    let mut out = String::new();
    match tens {
        0 => {}
        1 => out.push('十'),
        2..=9 => {
            out.push(ones(tens)?);
            out.push('十');
        }
        _ => return None,
    }
    if one > 0 {
        out.push(ones(one)?);
    }
    (!out.is_empty()).then_some(out)
}

/// The [taiwanese_key] of `s`, each of its characters with the byte
/// offset in `s` of the character it comes from.
fn keyed(s: &str) -> Vec<(char, usize)> {
    let chars: Vec<(usize, char)> = s
        .char_indices()
        .filter(|(_, c)| !c.is_whitespace())
        .collect();
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let (at, c) = chars[i];
        let prev = i.checked_sub(1).map(|p| chars[p].1);
        // `大墩10街` and `東橋5路` are `大墩十街` and `東橋五路`, as OSM
        // names them; not lanes (`379巷`) or house numbers.
        if digit(c).is_some() && prev.is_some_and(|p| is_han(p) && p != '臨') {
            let run = chars[i..]
                .iter()
                .take_while(|(_, c)| digit(*c).is_some())
                .count();
            let next = chars.get(i + run).map(|&(_, n)| n);
            let value: Option<u32> = chars[i..i + run]
                .iter()
                .filter_map(|&(_, c)| digit(c))
                .collect::<String>()
                .parse()
                .ok();
            if matches!(next, Some('路' | '街'))
                && let Some(numeral) = value.and_then(chinese_numeral)
            {
                out.extend(numeral.chars().map(|n| (n, at)));
                i += run;
                continue;
            }
        }
        let mut folded = fold_char(c);
        // `安康路3段` is `安康路三段`.
        let next_is_section = chars.get(i + 1).is_some_and(|&(_, n)| n == '段');
        let prev_is_digit = prev.is_some_and(|p| digit(p).is_some());
        if next_is_section && !prev_is_digit && ('1'..='9').contains(&folded) {
            folded = "一二三四五六七八九"
                .chars()
                .nth(folded as usize - '1' as usize)
                .unwrap_or(folded);
        }
        out.push((folded, at));
        i += 1;
    }
    out
}

/// `s`, a Taiwanese street or line, in a form to compare by: without
/// spaces, with full-width digits and letters in ASCII, a section in
/// Chinese numerals (`三段` for `3段`, also for the Bopomofo `ㄧ段`),
/// the number of a numbered street too (`大墩十街` for `大墩10街`),
/// and traditional characters in their simplified form (`台北市` for
/// `臺北市`, `台湾大道` for `臺灣大道`).
pub(crate) fn taiwanese_key(s: &str) -> String {
    keyed(s).into_iter().map(|(c, _)| c).collect()
}

/// Whether the key `rest` is a lane, an alley, or both, as in `379巷`,
/// `5弄` or `379巷5弄`, in ASCII digits.
fn is_lane(rest: &[char]) -> bool {
    let mut rest = rest;
    let mut parts = 0;
    for unit in ['巷', '弄'] {
        let digits = rest.iter().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 && rest.get(digits) == Some(&unit) {
            rest = &rest[digits + 1..];
            parts += 1;
        }
    }
    parts > 0 && rest.is_empty()
}

/// Whether a street may start right after `c`: after the end of a city
/// or county, a district, a village or its neighbourhood (`13鄰`), a
/// postcode (also in parentheses, as in `(24149)`), a comma, or another
/// address (`維新路97號光明路111號`, `光明路258號1樓旭光二路1號`). In
/// mainland China also after a province (`省`), an autonomous
/// prefecture (`州`) or a banner (`旗`); see [is_subdistrict_end] for
/// a subdistrict (`街道`).
fn is_street_boundary(c: char) -> bool {
    matches!(
        c,
        '市' | '縣'
            | '省'
            | '州'
            | '旗'
            | '县'
            | '區'
            | '区'
            | '鄉'
            | '乡'
            | '鎮'
            | '镇'
            | '里'
            | '村'
            | '鄰'
            | '邻'
            | '湾'
            | '號'
            | '号'
            | '樓'
            | '楼'
            | ','
            | '，'
            | '、'
            | ')'
            | '）'
    ) || c.is_ascii_digit()
}

/// Whether the key `before` ends with a subdistrict of mainland China,
/// as `巴川街道` or `巴川街道办事处` (its office), after which a street
/// may start: `道` alone ends many streets (`江湾道`).
fn is_subdistrict_end(before: &[char]) -> bool {
    let s: String = before.iter().collect();
    s.ends_with("街道") || s.ends_with("街道办事处") || s.ends_with("街道办")
}

/// Where the street `name` lies in `head`, the line before the house
/// number, as [taiwanese_key] compares them, and what follows it there:
/// `head` must end with `name`, or with `name` and a lane or alley that
/// OSM doesn't have as a street of its own (`379巷`, `5弄`); and the
/// street must start `head` or follow the end of a city, district,
/// village or postcode ([is_street_boundary]). So `安康路三段` lies in
/// `新北市新店區安康路3段`, `暖暖街` in `基隆市暖暖區暖暖街379巷`, with
/// `379巷` after it, but `康路` doesn't lie in `新店區安康路`. Gives the
/// street's start in `head` and the lane in ASCII digits, which is
/// empty if there is none.
pub(crate) fn taiwanese_street_in(head: &str, name: &str) -> Option<(usize, String)> {
    let wanted: Vec<char> = taiwanese_key(name).chars().collect();
    // A street needs a name and a type: not `路` alone.
    if wanted.len() < 2 {
        return None;
    }
    let head = keyed(head);
    let chars: Vec<char> = head.iter().map(|(c, _)| *c).collect();
    for start in (0..chars.len()).rev() {
        if !chars[start..].starts_with(&wanted) {
            continue;
        }
        let rest = &chars[start + wanted.len()..];
        if !rest.is_empty() && !is_lane(rest) {
            continue;
        }
        if start > 0
            && !is_street_boundary(chars[start - 1])
            && !is_subdistrict_end(&chars[..start])
        {
            continue;
        }
        return Some((head[start].1, rest.iter().collect()));
    }
    None
}

/// Where the place `name`, such as the district `新店區`, lies in
/// `prefix`, the line before the street, as [taiwanese_key] compares
/// them: its start and end in `prefix`. The place must start `prefix`
/// or follow the end of a city, county, postcode or comma. Unless
/// `more` (for a city or county, which a district follows), it must
/// end `prefix` or be followed by a village or neighbourhood. So
/// `新店區` lies in `新北市新店區` and `新北市新店區安康里`, but `店區`
/// doesn't.
pub(crate) fn taiwanese_place_in(prefix: &str, name: &str, more: bool) -> Option<(usize, usize)> {
    let wanted: Vec<char> = taiwanese_key(name).chars().collect();
    if wanted.len() < 2 {
        return None;
    }
    let keyed = keyed(prefix);
    let chars: Vec<char> = keyed.iter().map(|(c, _)| *c).collect();
    for start in 0..chars.len() {
        if !chars[start..].starts_with(&wanted) {
            continue;
        }
        if start > 0
            && !is_street_boundary(chars[start - 1])
            && !is_subdistrict_end(&chars[..start])
        {
            continue;
        }
        let end = start + wanted.len();
        // A village (`安康里`) or neighbourhood (`15鄰`) may follow.
        if let Some(&(_, at)) = keyed.get(end).filter(|_| !more) {
            let rest = &chars[end..];
            let village = rest
                .iter()
                .position(|c| matches!(c, '里' | '村'))
                .is_some_and(|at| at > 0);
            if !village && taiwanese_neighbourhood(&prefix[at..]).is_none() {
                continue;
            }
        }
        let (_, start_byte) = keyed[start];
        let last = keyed[end - 1].1;
        let last_end = last + prefix[last..].chars().next().map_or(0, char::len_utf8);
        return Some((start_byte, last_end));
    }
    None
}

/// The number in `s`, as `15` in `１５鄰`: its digits, ASCII or
/// full-width, in ASCII without leading zeros; empty if it has none
/// but zeros.
pub(crate) fn ascii_number(s: &str) -> String {
    let digits: String = s.chars().filter_map(digit).collect();
    digits.trim_start_matches('0').to_string()
}

/// The neighbourhood of a village at the end of `prefix`, the line
/// before the street, as in `15鄰` of `桃園市桃園區中平里15鄰`.
pub(crate) fn taiwanese_neighbourhood(prefix: &str) -> Option<&str> {
    let prefix = prefix.trim_end();
    let rest = prefix.strip_suffix(['鄰', '邻'])?;
    let digits = rest
        .chars()
        .rev()
        .take_while(|c| digit(*c).is_some())
        .map(char::len_utf8)
        .sum::<usize>();
    (digits > 0).then(|| &prefix[rest.len() - digits..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_numbered_english_streets() {
        let streets = numbered_english_streets;
        assert_eq!(
            streets("No.379 Huabei Road, Shahekou District, Dalian City, 116000 DALIAN"),
            [("Huabei Road", "379")]
        );
        assert_eq!(
            streets("No. 505 East Nanjing Road, Huangpu District"),
            [("East Nanjing Road", "505")]
        );
        assert_eq!(
            streets("No 32 Dongcheng Middle Road, Dongcheng District"),
            [("Dongcheng Middle Road", "32")]
        );
        assert_eq!(
            streets("No. 245, Zhongzhouzhong Road"),
            [("Zhongzhouzhong Road", "245")]
        );
        assert_eq!(
            streets("Floor 7th, Zhubao building, Jingyuan road no.15, Jida avenue"),
            [("Jingyuan road", "15")]
        );
        assert_eq!(
            streets("Shop L156, No. 1881 Baoan South Road, Luohu District"),
            [("Baoan South Road", "1881")]
        );
        assert!(streets("No. 3777 Block A1, Minyoun Financial Plaza").is_empty());
        assert_eq!(
            streets("No.1 Chengnan 1st Road, South District"),
            [("Chengnan 1st Road", "1")]
        );
        assert_eq!(streets("No.18A Xinhua Road"), [("Xinhua Road", "18A")]);
        assert_eq!(streets("No.1-3 Xinhua Road"), [("Xinhua Road", "1-3")]);
        // Not `Nottingham`, nor Chinese lines.
        assert!(streets("Nottingham Road 5").is_empty());
        assert!(streets("上海市黄浦区南京东路505号, No. 505 East Nanjing Road").is_empty());
    }

    #[test]
    fn test_taiwanese_address() {
        let a = taiwanese_address("新北市新店區安康路三段41號1樓").unwrap();
        assert_eq!(a.head, "新北市新店區安康路三段");
        assert_eq!(a.number_text, "41號");
        assert_eq!(a.housenumber, "41");
        assert_eq!(a.floor_text, Some("1樓"));
        assert_eq!(a.floor.as_deref(), Some("1"));

        let a = taiwanese_address("台中市霧峰區六股路２９２號").unwrap();
        assert_eq!(a.head, "台中市霧峰區六股路");
        assert_eq!(a.number_text, "２９２號");
        assert_eq!(a.housenumber, "292");
        assert_eq!(a.floor, None);

        let a = taiwanese_address("429014台中市神岡區中山路33之1號B1").unwrap();
        assert_eq!(a.head, "429014台中市神岡區中山路");
        assert_eq!(a.housenumber, "33之1");
        assert_eq!(a.floor_text, Some("B1"));
        assert_eq!(a.floor.as_deref(), Some("B1"));

        let a = taiwanese_address("臺北市大安區復興南路一段209-1號十二樓").unwrap();
        assert_eq!(a.housenumber, "209-1");
        assert_eq!(a.floor.as_deref(), Some("12"));

        let a = taiwanese_address("基隆市暖暖區暖暖街379巷5弄2號 地下1樓").unwrap();
        assert_eq!(a.head, "基隆市暖暖區暖暖街379巷5弄");
        assert_eq!(a.floor_text, Some("地下1樓"));
        assert_eq!(a.floor.as_deref(), Some("B1"));

        let a = taiwanese_address("高雄市前金區中正四路2號1F").unwrap();
        assert_eq!(a.floor.as_deref(), Some("1"));

        // `1樓之3`, unit 3 on the first floor.
        let a = taiwanese_address("台北市中山區南京東路二段8號1樓之3").unwrap();
        assert_eq!(a.floor.as_deref(), Some("1"));
        assert_eq!(a.unit.as_deref(), Some("3"));
        assert_eq!(a.unit_text, Some("之3"));

        // The `13` of `13鄰` is not a house number.
        let a = taiwanese_address("桃園市桃園區中平里15鄰中山路685巷82弄1號").unwrap();
        assert_eq!(a.head, "桃園市桃園區中平里15鄰中山路685巷82弄");

        // Several house numbers.
        let numbers = |line| taiwanese_address(line).map(|a| a.housenumber);
        assert_eq!(
            numbers("台北市大同區酒泉街58號60號").as_deref(),
            Some("58;60")
        );
        assert_eq!(
            numbers("臺南市北區忠義路３段85、87號").as_deref(),
            Some("85;87")
        );
        assert_eq!(
            numbers("高雄市左營區博愛三路378.380號").as_deref(),
            Some("378;380")
        );
        assert_eq!(
            numbers("彰化縣和美鎮美寮路一段483, 485號").as_deref(),
            Some("483;485")
        );
        assert_eq!(
            numbers("新北市五股區工商路153號153-1號1樓").as_deref(),
            Some("153;153-1")
        );
        let a = taiwanese_address("嘉義縣大埔鄉大埔村大埔276號之6壹樓").unwrap();
        assert_eq!(a.housenumber, "276");
        assert_eq!(a.unit.as_deref(), Some("6"));
        assert_eq!(a.number_text, "276號之6");
        let a = taiwanese_address("彰化縣埤頭鄉斗苑東路２之５號").unwrap();
        assert_eq!(a.housenumber, "2之5");
        assert_eq!(a.unit, None);
        assert_eq!(
            numbers("中山路179號之8、179號之9").as_deref(),
            Some("179號之8;179號之9")
        );
        // `, 893` is a postcode, not a house number.
        let a = taiwanese_address("金門縣金城鎮民族路31號, 893 金門縣金城鎮").unwrap();
        assert_eq!(a.housenumber, "31");
        assert_eq!(a.number_text, "31號");
        let a = taiwanese_address("高雄市鳳山區鳳北路６３號１樓。２樓").unwrap();
        assert_eq!(a.housenumber, "63");
        assert_eq!(a.floor.as_deref(), Some("1;2"));

        // Temporary and appended numbers, as OSM's import writes them.
        let a = taiwanese_address("彰化縣彰化市彰興路一段臨528號").unwrap();
        assert_eq!(a.head, "彰化縣彰化市彰興路一段");
        assert_eq!(a.number_text, "臨528號");
        assert_eq!(a.housenumber, "臨528");
        let a = taiwanese_address("臺北市大安區新生南路一段 臨12之1號2樓").unwrap();
        assert_eq!(a.head, "臺北市大安區新生南路一段 ");
        assert_eq!(a.housenumber, "臨12之1");
        assert_eq!(a.floor.as_deref(), Some("2"));
        let a = taiwanese_address("高雄市苓雅區四維路170附1號").unwrap();
        assert_eq!(a.housenumber, "170附1");
        assert_eq!(a.unit, None);
        let a = taiwanese_address("新竹市東區光明路52號附3").unwrap();
        assert_eq!(a.housenumber, "52");
        assert_eq!(a.unit.as_deref(), Some("附3"));
        assert_eq!(a.number_text, "52號附3");

        // More numbers on the same street, after a floor.
        let a = taiwanese_address("新北市鶯歌區鶯桃路二段48號1樓50號1樓").unwrap();
        assert_eq!(a.housenumber, "48;50");
        assert_eq!(a.floor.as_deref(), Some("1"));
        assert_eq!(a.number_text, "48號1樓50號");
        let a = taiwanese_address("高雄市大寮區八德路197號1樓2樓199號").unwrap();
        assert_eq!(a.housenumber, "197;199");
        assert_eq!(a.floor.as_deref(), Some("1;2"));
        let a = taiwanese_address("台東縣台東市中華路二段272號1樓274號2樓").unwrap();
        assert_eq!(a.housenumber, "272;274");
        assert_eq!(a.floor, None);
        let a = taiwanese_address("台東縣台東市中華路一段169.171號1樓及169號2樓").unwrap();
        assert_eq!(a.housenumber, "169;171");

        // `2` of `1F2F` starts no number.
        let found = taiwanese_addresses("金門縣金城鎮民權路73號1F2F75號1F2F");
        assert_eq!(found[0].housenumber, "73");

        // Two addresses, for a corner shop.
        let two = taiwanese_addresses("新竹縣竹東鎮光明路258號1樓旭光二路1號1樓");
        assert_eq!(two.len(), 2);
        assert_eq!(two[0].head, "新竹縣竹東鎮光明路");
        assert_eq!(two[0].housenumber, "258");
        assert_eq!(two[0].floor.as_deref(), Some("1"));
        assert_eq!(two[1].head, "新竹縣竹東鎮光明路258號1樓旭光二路");
        assert_eq!(two[1].housenumber, "1");

        // No house number, two, or no Chinese at all.
        assert_eq!(taiwanese_address("新北市新店區安康路三段"), None);
        assert_eq!(taiwanese_address("中山路1號、中正路2號"), None);
        assert_eq!(taiwanese_address("No. 9, Hangzhan South Road"), None);
        // A bare number is no floor.
        let a = taiwanese_address("中山路10號2").unwrap();
        assert_eq!(a.floor, None);

        // Spaces, as some spiders write them.
        let a = taiwanese_address("臺北市南港區忠孝東路七段 371 號 B1").unwrap();
        assert_eq!(a.head, "臺北市南港區忠孝東路七段 ");
        assert_eq!(a.number_text, "371 號");
        assert_eq!(a.floor_text, Some("B1"));
        let a = taiwanese_address("忠孝東路 445 號 1 樓").unwrap();
        assert_eq!(a.housenumber, "445");
        assert_eq!(a.floor_text, Some("1 樓"));
        assert_eq!(a.floor.as_deref(), Some("1"));

        // Several floors.
        let floors = |line| taiwanese_address(line).and_then(|a| a.floor);
        assert_eq!(floors("中山路66號1.2樓").as_deref(), Some("1;2"));
        assert_eq!(floors("中山路66號1樓2樓").as_deref(), Some("1;2"));
        assert_eq!(floors("中山路66號１、２樓").as_deref(), Some("1;2"));
        assert_eq!(floors("中山路66號1樓及2樓").as_deref(), Some("1;2"));
        assert_eq!(floors("中山路66號壹樓").as_deref(), Some("1"));
        assert_eq!(floors("中山路66號B1F").as_deref(), Some("B1"));
        assert_eq!(floors("中山路66號1樓及地下室").as_deref(), Some("1"));
        assert_eq!(floors("中山路66號1樓A").as_deref(), None);
    }

    #[test]
    fn test_taiwanese_place_in() {
        fn place<'p>(prefix: &'p str, name: &str) -> Option<&'p str> {
            taiwanese_place_in(prefix, name, false).map(|(s, e)| &prefix[s..e])
        }
        assert_eq!(place("新北市新店區", "新店區"), Some("新店區"));
        assert_eq!(place("(231)新北市 新店區 ", "新店區"), Some("新店區"));
        assert_eq!(place("新北市新店區安康里", "新店區"), Some("新店區"));
        assert_eq!(place("桃園市桃園區中平里15鄰", "桃園區"), Some("桃園區"));
        assert_eq!(place("台北市大安區", "臺北市大安區"), Some("台北市大安區"));
        assert_eq!(place("臺北市大安區", "台北市"), None);
        let city = taiwanese_place_in("(231)臺北市大安區", "台北市", true);
        assert_eq!(city, Some(("(231)".len(), "(231)臺北市".len())));
        assert_eq!(place("新店區", "新店區"), Some("新店區"));
        assert_eq!(place("新北市新店區", "店區"), None);
        assert_eq!(place("新北市新店區某大樓", "新店區"), None);
    }

    #[test]
    fn test_taiwanese_neighbourhood() {
        assert_eq!(
            taiwanese_neighbourhood("桃園市桃園區中平里15鄰"),
            Some("15鄰")
        );
        assert_eq!(taiwanese_neighbourhood("中平里１５鄰 "), Some("１５鄰"));
        assert_eq!(taiwanese_neighbourhood("桃園市桃園區"), None);
        assert_eq!(taiwanese_neighbourhood("鄰"), None);
        assert_eq!(ascii_number("１５鄰"), "15");
        assert_eq!(ascii_number("05鄰"), "5");
        assert_eq!(ascii_number("0鄰"), "");
    }

    #[test]
    fn test_taiwanese_key() {
        assert_eq!(taiwanese_key("臺灣大道"), taiwanese_key("台灣大道"));
        assert_eq!(taiwanese_key("臺北市"), "台北市");
        assert_eq!(taiwanese_key("新莊區"), "新庄区");
        assert_eq!(taiwanese_key("安康路3段"), taiwanese_key("安康路三段"));
        assert_eq!(taiwanese_key("安康路 ３段"), taiwanese_key("安康路三段"));
        assert_eq!(taiwanese_key("中山路13段"), "中山路13段");
        assert_eq!(taiwanese_key("建國路ㄧ段"), taiwanese_key("建國路一段"));
        assert_eq!(taiwanese_key("暖暖街３７９巷"), "暖暖街379巷");
        // Numbered streets.
        assert_eq!(taiwanese_key("大墩10街"), taiwanese_key("大墩十街"));
        assert_eq!(taiwanese_key("東橋5路"), taiwanese_key("東橋五路"));
        assert_eq!(taiwanese_key("工業區７路"), taiwanese_key("工業區七路"));
        assert_eq!(taiwanese_key("工業區38路"), taiwanese_key("工業區三十八路"));
        assert_eq!(taiwanese_key("大墩12街"), taiwanese_key("大墩十二街"));
        assert_eq!(taiwanese_key("大墩20街"), taiwanese_key("大墩二十街"));
        assert_eq!(taiwanese_key("中山路10號"), "中山路10号");
    }

    #[test]
    fn test_chinese_numeral() {
        assert_eq!(chinese_numeral(7).as_deref(), Some("七"));
        assert_eq!(chinese_numeral(10).as_deref(), Some("十"));
        assert_eq!(chinese_numeral(15).as_deref(), Some("十五"));
        assert_eq!(chinese_numeral(30).as_deref(), Some("三十"));
        assert_eq!(chinese_numeral(38).as_deref(), Some("三十八"));
        assert_eq!(chinese_numeral(0), None);
        assert_eq!(chinese_numeral(100), None);
    }

    #[test]
    fn test_taiwanese_street_in() {
        assert_eq!(
            taiwanese_street_in("新北市新店區安康路3段", "安康路三段"),
            Some(("新北市新店區".len(), String::new()))
        );
        assert_eq!(
            taiwanese_street_in("臺中市西屯區台灣大道三段", "臺灣大道三段"),
            Some(("臺中市西屯區".len(), String::new()))
        );
        assert_eq!(
            taiwanese_street_in("基隆市暖暖區暖暖街３７９巷５弄", "暖暖街"),
            Some(("基隆市暖暖區".len(), "379巷5弄".to_string()))
        );
        assert_eq!(
            taiwanese_street_in("基隆市暖暖區暖暖街379巷", "暖暖街379巷"),
            Some(("基隆市暖暖區".len(), String::new()))
        );
        assert_eq!(
            taiwanese_street_in("桃園市桃園區中平里15鄰中山路", "中山路"),
            Some(("桃園市桃園區中平里15鄰".len(), String::new()))
        );
        assert_eq!(
            taiwanese_street_in("中山路", "中山路"),
            Some((0, String::new()))
        );
        assert_eq!(
            taiwanese_street_in("臺中市南屯區大墩10街", "大墩十街"),
            Some(("臺中市南屯區".len(), String::new()))
        );
        // The second address of a corner shop.
        assert_eq!(
            taiwanese_street_in("高雄市鳳山區維新路97號光明路", "光明路"),
            Some(("高雄市鳳山區維新路97號".len(), String::new()))
        );
        // Not inside another street's name.
        assert_eq!(taiwanese_street_in("新北市新店區安康路", "康路"), None);
        // Not a street with more after it.
        assert_eq!(taiwanese_street_in("新店區安康路三段", "安康路"), None);
        assert_eq!(taiwanese_street_in("新店區安康路", "路"), None);
    }
}
