//! Korean road-name addresses (도로명주소), as in `경기도 안산시 단원구
//! 선부로 223 101호` or `서울특별시 서초구 반포대로 58 1층 (서초동)`:
//! written from large to small, with spaces between words, the province
//! or metropolitan city (`경기도`, `서울특별시`, often shortened to
//! `경기` or `서울`), the city, county or district (`안산시`, `강남구`),
//! sometimes a town (`읍`, `면`), then the road and the building number,
//! and after them the floor (`1층`), the unit (`101호`), and in brackets
//! the legal neighbourhood and the building (`(주교동, 원광빌딩)`).
//!
//! A road's name ends in `대로`, `로` or `길`; a side road is named
//! after its main road and a number (`무심서로413번길`, `범안로15길`),
//! which some lines write with a space (`효령로 55길`). The building
//! number is a number, maybe with a second one (`13-8`). OSM Korea
//! tags the road in `addr:street`, without spaces (`효령로55길`), and
//! the building number in `addr:housenumber` (`13-8`).
//!
//! Older lot-number addresses (지번주소), as in `경기도 시흥시 신천동
//! 712-7`, name a neighbourhood and a lot instead, and are left alone.

/// Whether `s` holds a Hangul syllable.
pub(crate) fn has_hangul(s: &str) -> bool {
    s.chars().any(is_hangul)
}

/// Whether `c` is a Hangul syllable.
fn is_hangul(c: char) -> bool {
    matches!(c, '\u{AC00}'..='\u{D7A3}')
}

/// A road and building number in a Korean line, as [korean_addresses]
/// finds them.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct KoreanAddress<'a> {
    /// The road as written, as in `선부로` or `효령로 55길`.
    pub(crate) road_text: &'a str,
    /// The road without spaces, as OSM Korea writes it: `효령로55길`.
    pub(crate) road: String,
    /// The building number as written, as in `13-8`.
    pub(crate) number_text: &'a str,
    /// The building number in ASCII digits, as in `13-8`.
    pub(crate) housenumber: String,
    /// The floor right after the number as written, as in `1층`,
    /// `지하1층` or `B1`.
    pub(crate) floor_text: Option<&'a str>,
    /// The floor as OSM Korea writes it in `addr:floor`: `1` or `B1`.
    pub(crate) floor: Option<String>,
}

/// A word of a line, and where it starts.
#[derive(Clone, Copy)]
struct Word<'a> {
    start: usize,
    text: &'a str,
}

/// The words of `line`, separated by spaces, commas and brackets.
fn words(line: &str) -> Vec<Word<'_>> {
    let is_break = |c: char| c.is_whitespace() || matches!(c, ',' | '(' | ')' | '[' | ']' | '，');
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in line.char_indices() {
        match (is_break(c), start) {
            (true, Some(s)) => {
                out.push(Word {
                    start: s,
                    text: &line[s..i],
                });
                start = None;
            }
            (false, None) => start = Some(i),
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push(Word {
            start: s,
            text: &line[s..],
        });
    }
    out
}

/// The ASCII digit of `c`, which may be a full-width digit.
fn digit(c: char) -> Option<char> {
    match c {
        '0'..='9' => Some(c),
        '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32),
        _ => None,
    }
}

/// `s` in ASCII if it is a building number, as in `223`, `13-8` or
/// `１３－８`: a number not starting with 0, maybe with a second one
/// after `-`.
fn building_number(s: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut part_len = 0;
    let mut parts = 1;
    for c in s.chars() {
        if let Some(d) = digit(c) {
            if part_len == 0 && d == '0' {
                return None;
            }
            out.push(d);
            part_len += 1;
        } else if matches!(c, '-' | '－' | '‐' | '–') && part_len > 0 && parts == 1 {
            out.push('-');
            part_len = 0;
            parts += 1;
        } else {
            return None;
        }
    }
    (part_len > 0 && part_len <= 5).then_some(out)
}

/// Whether `s` is the name of a road: Hangul, maybe with digits, and
/// ending in `로` or `길` (which covers `대로`, `번길` and `가길`), as in
/// `선부로`, `범안로15길` or `한보라1로`, or a number and `로`, as in
/// Jeju's `1100로` and `516로`. Not a bare side road (`55길`).
fn is_road(s: &str) -> bool {
    if let Some(number) = s.strip_suffix('로')
        && !number.is_empty()
        && !number.starts_with('0')
        && number.chars().all(|c| c.is_ascii_digit())
    {
        return true;
    }
    if !(s.ends_with('로') || s.ends_with('길')) {
        return false;
    }
    if !s
        .chars()
        .all(|c| is_hangul(c) || c.is_ascii_digit() || c == '.' || c == '·')
    {
        return false;
    }
    let head = s.trim_end_matches(['로', '길']);
    let head = head.trim_end_matches(['번', '가']);
    head.chars().any(is_hangul) && s.chars().filter(|c| is_hangul(*c)).count() >= 2
}

/// Whether `s` names a side road by its number alone, as `55길` and
/// `197번길` do in `효령로 55길` and `아리랑로 197번길`.
fn is_side_road(s: &str) -> bool {
    let rest = s.trim_start_matches(|c: char| c.is_ascii_digit());
    rest.len() < s.len() && matches!(rest, "길" | "번길" | "가길" | "번가길" | "로")
}

/// The floor in `s` as OSM Korea writes it in `addr:floor`, if `s` is
/// a floor: `1층`, `지상1층` and `1F` give `1`; `지하1층`, `B1` and
/// `B1층` give `B1`.
fn floor(s: &str) -> Option<String> {
    let (basement, rest) = if let Some(rest) = s.strip_prefix("지하") {
        (true, rest)
    } else if let Some(rest) = s.strip_prefix("지상") {
        (false, rest)
    } else if let Some(rest) = s.strip_prefix(['B', 'b']) {
        (true, rest)
    } else {
        (false, s)
    };
    let digits = rest.trim_end_matches(|c: char| !c.is_ascii_digit());
    let unit = &rest[digits.len()..];
    let marked = matches!(unit, "층" | "F" | "f");
    if digits.is_empty()
        || digits.len() > 3
        || digits.starts_with('0')
        || !digits.chars().all(|c| c.is_ascii_digit())
        || !(marked || (basement && unit.is_empty() && !s.starts_with("지하")))
    {
        return None;
    }
    Some(if basement {
        format!("B{digits}")
    } else {
        digits.to_string()
    })
}

/// The roads with a building number in the Korean line `line`, in the
/// order they appear: `선부로` and `223` in `경기도 안산시 단원구 선부로 223
/// 101호`. The road may be written with a space before the number of a
/// side road (`효령로 55길 65` for `효령로55길`), and without a space
/// before the building number (`남문로523`). Several, if the line
/// holds more than one road with a number after it; a later stage
/// takes the first that OSM has nearby.
pub(crate) fn korean_addresses(line: &str) -> Vec<KoreanAddress<'_>> {
    let words = words(line);
    let mut out = Vec::new();
    let span = |a: &Word, b: &Word| &line[a.start..b.start + b.text.len()];
    let mut i = 0;
    while i < words.len() {
        let word = words[i];
        // `남문로523`: the road and its number in one word.
        let fused = word
            .text
            .char_indices()
            .rev()
            .take_while(|(_, c)| c.is_ascii_digit() || *c == '-')
            .last()
            .map(|(at, _)| at)
            .filter(|&at| at > 0 && at < word.text.len());
        if let Some(at) = fused
            && is_road(&word.text[..at])
            && let Some(housenumber) = building_number(&word.text[at..])
        {
            let floor_word = words.get(i + 1).filter(|w| floor(w.text).is_some());
            out.push(KoreanAddress {
                road_text: &word.text[..at],
                road: word.text[..at].to_string(),
                number_text: &word.text[at..],
                housenumber,
                floor_text: floor_word.map(|w| w.text),
                floor: floor_word.and_then(|w| floor(w.text)),
            });
            i += 1;
            continue;
        }
        if !is_road(word.text) {
            i += 1;
            continue;
        }
        let (last, road) = match words.get(i + 1) {
            Some(next) if is_side_road(next.text) => (i + 1, format!("{}{}", word.text, next.text)),
            _ => (i, word.text.to_string()),
        };
        let Some(number) = words.get(last + 1) else {
            break;
        };
        let Some(housenumber) = building_number(number.text) else {
            i = last + 1;
            continue;
        };
        let floor_word = words.get(last + 2).filter(|w| floor(w.text).is_some());
        out.push(KoreanAddress {
            road_text: span(&word, &words[last]),
            road,
            number_text: number.text,
            housenumber,
            floor_text: floor_word.map(|w| w.text),
            floor: floor_word.and_then(|w| floor(w.text)),
        });
        i = last + 2;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Vec<(String, String, Option<String>)> {
        korean_addresses(line)
            .into_iter()
            .map(|a| (a.road, a.housenumber, a.floor))
            .collect()
    }

    fn one(road: &str, number: &str, floor: Option<&str>) -> Vec<(String, String, Option<String>)> {
        vec![(
            road.to_string(),
            number.to_string(),
            floor.map(str::to_string),
        )]
    }

    #[test]
    fn test_korean_addresses() {
        assert_eq!(
            parse("경기도 안산시 단원구 선부로 223 101호"),
            one("선부로", "223", None)
        );
        assert_eq!(
            parse("인천광역시 미추홀구 장고개로42번길 49"),
            one("장고개로42번길", "49", None)
        );
        assert_eq!(
            parse("경기 고양시 덕양구 고양시청로 13-8 (주교동, 원광빌딩)"),
            one("고양시청로", "13-8", None)
        );
        assert_eq!(
            parse("서울특별시 서초구 반포대로 58 1층 현대자동차 서초남부지점 (06652)"),
            one("반포대로", "58", Some("1"))
        );
        assert_eq!(
            parse("서울시 광진구 능동로 300, 1층"),
            one("능동로", "300", Some("1"))
        );
        assert_eq!(
            parse("북유성대로 51(노은동)"),
            one("북유성대로", "51", None)
        );
        assert_eq!(parse("남문로523"), one("남문로", "523", None));
        assert_eq!(
            parse("서초구 효령로 55길 65"),
            one("효령로55길", "65", None)
        );
        assert_eq!(
            parse("아리랑로 197번길 5 지하1층"),
            one("아리랑로197번길", "5", Some("B1"))
        );
        assert_eq!(parse("세종로 2141 B2"), one("세종로", "2141", Some("B2")));
        assert_eq!(parse("대학로 149 3F"), one("대학로", "149", Some("3")));
        assert_eq!(
            parse("한보라1로 132 1층 (공세동)"),
            one("한보라1로", "132", Some("1"))
        );
        assert_eq!(
            parse("제주특별자치도 제주시 1100로 3348, 이마트신제주점 1층"),
            one("1100로", "3348", None)
        );
        assert_eq!(
            parse("경상북도 경주시 내남면 이조1길 3 우체통"),
            one("이조1길", "3", None)
        );
    }

    #[test]
    fn test_not_road_addresses() {
        // Lot numbers.
        assert_eq!(parse("경기도 시흥시 신천동 712-7"), vec![]);
        assert_eq!(parse("충청남도 천안시 서북구 성환읍 성환리 449-98"), vec![]);
        // `1431층`: number 143 and floor 1, or 14 and 31?
        assert_eq!(parse("전라남도 광양시 광장로 1431층(중동)"), vec![]);
        // A side road alone, or a road with no number.
        assert_eq!(parse("63길 12"), vec![]);
        assert_eq!(parse("강원특별자치도 강릉시 월호평길"), vec![]);
        // Leading zero, as in a postcode.
        assert_eq!(parse("중앙로 06652"), vec![]);
        // English.
        assert_eq!(parse("86, Sindo 3-gil"), vec![]);
    }

    #[test]
    fn test_spans() {
        let line = "서초구 효령로 55길 65, 지하1층";
        let a = &korean_addresses(line)[0];
        assert_eq!(a.road_text, "효령로 55길");
        assert_eq!(a.number_text, "65");
        assert_eq!(a.floor_text, Some("지하1층"));
    }

    #[test]
    fn test_floor() {
        assert_eq!(floor("1층"), Some("1".to_string()));
        assert_eq!(floor("지상2층"), Some("2".to_string()));
        assert_eq!(floor("지하1층"), Some("B1".to_string()));
        assert_eq!(floor("B1"), Some("B1".to_string()));
        assert_eq!(floor("B1층"), Some("B1".to_string()));
        assert_eq!(floor("2F"), Some("2".to_string()));
        assert_eq!(floor("101호"), None);
        assert_eq!(floor("1"), None);
        assert_eq!(floor("지하1"), None);
    }

    #[test]
    fn test_has_hangul() {
        assert!(has_hangul("선부로 223"));
        assert!(!has_hangul("86, Sindo 3-gil"));
    }
}
