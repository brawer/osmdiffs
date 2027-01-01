//! One-line addresses in a microdistrict (*микрорайон*) or a numbered
//! quarter (*квартал*), which give a house number but no street:
//! `Алматы, Микрорайон Коктем-2 19`, `г Губкинский, мкр 12 36`,
//! `Ачинск, 3-й микрорайон, д.39`, `деревня Бабенки, Квартал № 16 2`.
//! Most come from `wildberries` and `fix_price`, in Russia and
//! Kazakhstan; see
//! [brawer/osmdiffs#1222](https://github.com/brawer/osmdiffs/issues/1222).
//!
//! OSM tags such addresses in several ways. Of the objects whose
//! address names a *микрорайон* (taginfo, December 2026), about 60,000
//! put it in `addr:place`, 27,000 in `addr:street` (mostly in
//! Kazakhstan), and 13,000 each in `addr:suburb` and `addr:quarter`,
//! next to a street. The microdistrict is often mapped as nothing but
//! these address tags: 164 objects have `addr:place=Аксай 4-й
//! микрорайон`, but no object has that name. So `conflate` looks for
//! the name among the streets nearby and among the `addr:place` of
//! OSM's addresses and the place names nearby; see
//! `pipeline::conflate::address`.
//!
//! OSM spells one microdistrict in many ways: `микрорайон Коктем-2`,
//! `Коктем 2-й микрорайон`, `Коктем-2`. [microdistrict_key] folds
//! these to one key.

use super::cyrillic::{
    NOTE_WORDS, STREET_TYPES, first_word, is_cyrillic, is_settlement, number_alone, segments,
};
use super::text::words_at;
use crate::matchers::street::match_key;

/// The kind of area that a [microdistrict_key] names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A microdistrict: `микрорайон`, `мкр`, `мкрн`, `мкр-н`, `м-н`,
    /// `мікрорайон`.
    Microdistrict,
    /// A quarter: `квартал`, `кв-л`.
    Quarter,
}

/// Words that say a name is a microdistrict or a quarter, lowercase,
/// without a trailing dot. `кв` is left out, since it also stands for a
/// flat (*квартира*) in Russia, and for a Bulgarian estate (*квартал*),
/// which [super::cyrillic::split_estate_block] handles.
const KIND_WORDS: &[(&str, Kind)] = &[
    ("кв-л", Kind::Quarter),
    ("квартал", Kind::Quarter),
    ("м-н", Kind::Microdistrict),
    ("мікрорайон", Kind::Microdistrict),
    ("мкр", Kind::Microdistrict),
    ("мкр-н", Kind::Microdistrict),
    ("мкрн", Kind::Microdistrict),
    ("микрорайон", Kind::Microdistrict),
];

/// The kind that `word` names, if it is one of the [KIND_WORDS]: `мкр.`,
/// `Микрорайон`, `3-Й` is none.
fn kind_of(word: &str) -> Option<Kind> {
    let word = word
        .trim_matches(|c: char| c == '.' || c == '"' || c == ',')
        .to_lowercase();
    KIND_WORDS.iter().find(|(w, _)| *w == word).map(|(_, k)| *k)
}

/// Endings of Russian ordinals after a number, as in `2-й`, `3-Й`, `5й`
/// or `1-я`, folded by [match_key], which writes `й` as `и`.
const ORDINAL_ENDINGS: &[&str] = &["ая", "е", "еи", "и", "ии", "ое", "ои", "ыи", "я"];

/// The key under which the microdistrict or quarter `name` is looked
/// up: its kind, if `name` says it, and its other words, folded by
/// [match_key], without the endings of ordinals, and sorted, so that
/// word order doesn't matter. `None` if `name` has no other words.
///
/// `микрорайон Коктем-2`, `Коктем 2-й микрорайон` and `мкр. Коктем 2`
/// all give a microdistrict and `2 коктем`; `Коктем-2` gives `2
/// коктем` without a kind.
pub(crate) fn microdistrict_key(name: &str) -> Option<(Option<Kind>, String)> {
    let mut kind = None;
    let mut rest = String::new();
    for word in name.split(|c: char| c.is_whitespace() || c == '.') {
        match kind_of(word) {
            Some(k) if kind.is_none() => kind = Some(k),
            Some(_) => {}
            None => {
                rest.push(' ');
                rest.push_str(word);
            }
        }
    }
    // `Квартал № 16`: `match_key` would write `№` as `no`.
    let key = match_key(&rest.replace('№', " "));
    let mut words: Vec<&str> = Vec::new();
    for word in key.split(' ').filter(|w| !w.is_empty()) {
        // `2 й`, as `match_key` splits `2-й`.
        if ORDINAL_ENDINGS.contains(&word)
            && words
                .last()
                .is_some_and(|w| w.bytes().all(|b| b.is_ascii_digit()))
        {
            continue;
        }
        // `5й`
        let digits = word.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && ORDINAL_ENDINGS.contains(&&word[digits..]) {
            words.push(&word[..digits]);
            continue;
        }
        words.push(word);
    }
    if words.is_empty() {
        return None;
    }
    words.sort_unstable();
    Some((kind, words.join(" ")))
}

/// Whether OSM's name `candidate` names the microdistrict or quarter
/// whose [microdistrict_key] is `wanted`: the same words, and the same
/// kind. A `candidate` that doesn't say its kind, as `Самал-2` or
/// `Степной-1`, counts too if `strict` is false, and only for a key
/// with a word besides numbers, so that `мкр 12` never finds a place
/// that OSM calls just `12`.
pub(crate) fn same_microdistrict(
    wanted: &(Option<Kind>, String),
    candidate: &str,
    strict: bool,
) -> bool {
    let Some((kind, words)) = microdistrict_key(candidate) else {
        return false;
    };
    if words != wanted.1 {
        return false;
    }
    match kind {
        Some(kind) => Some(kind) == wanted.0,
        None => {
            !strict
                && words
                    .split(' ')
                    .any(|w| !w.bytes().all(|b| b.is_ascii_digit()))
        }
    }
}

/// Splits a Cyrillic line that names a microdistrict or a quarter and a
/// house number, but no street, into the microdistrict and the house
/// number, both as written: `Микрорайон Коктем-2` and `19` for
/// `Алматы, Микрорайон Коктем-2 19`; `мкр 12` and `36` for `г
/// Губкинский, мкр 12 36`; `3-й микрорайон` and `39` for `Ачинск, 3-й
/// микрорайон, д.39`. `None` if the line names a street, as in `мкр
/// Железнодорожный, ул Маяковского, д 14`, or no house number.
///
/// - The microdistrict is a part that starts with one of the
///   [KIND_WORDS] and goes on with its name (`Микрорайон Коктем-2`,
///   `мкрн.Химки`, `Квартал № 1`), or that ends with one after up to
///   two words of its name (`3-Й Микрорайон`, `Северный мкр`). A name
///   with a street type or a note in it is none (`ул. Струма м-н РПК`,
///   where `м-н` is a shop, *магазин*, in Bulgarian).
/// - The house number follows in the same part, as its last word or
///   words (`Микрорайон 7А 41а`, `Микрорайон Серебрянка 48к2`), maybe
///   after a number sign (`2-й микрорайон д. 17Е`), or alone in the
///   next part (`мкр. Макаренко, д. 38`). A name of just a number, as
///   in `Микрорайон 15Б`, takes no house number from its own part,
///   since `15Б` may be the microdistrict as well.
/// - A line with a street type or a note anywhere gives `None`: `ул
///   Московская 338А, ТЦ Торговый квартал 1 этаж` names a street, and a
///   mall.
/// - Settlements, regions and other parts before the microdistrict are
///   skipped, and so is a microdistrict without a house number that
///   another one follows, as `микрорайон Тырган` in `Прокопьевск,
///   микрорайон Тырган, 10-й микрорайон, 12А`.
pub(super) fn split_microdistrict(line: &str) -> Option<(&str, &str)> {
    if !is_cyrillic(line) {
        return None;
    }
    let segs: Vec<&str> = segments(line)
        .into_iter()
        .map(|seg| {
            let seg = seg.find('(').map_or(seg, |open| &seg[..open]);
            seg.trim_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '«' | '»'))
        })
        .filter(|s| !s.is_empty())
        .collect();
    // `мкр Железнодорожный, ул Маяковского, д 14`, `ул Московская 338А,
    // ТЦ Торговый квартал 1 этаж`
    if segs
        .iter()
        .any(|seg| words_at(seg).any(|(_, w)| is_street_word(w)))
    {
        return None;
    }
    for (i, seg) in segs.iter().enumerate() {
        let words: Vec<(usize, &str)> = words_at(seg).collect();
        if is_settlement(seg) {
            continue;
        }
        let Some(name_end) = name_end(seg, &words) else {
            continue;
        };
        // The house number in the same part, after the name, and
        // nothing after it: not `ТЦ Торговый квартал 1 этаж`.
        for &(at, _) in words.iter().filter(|(at, _)| *at >= name_end) {
            let rest = &seg[at..];
            if let Some(number) = number_alone(rest).filter(|n| rest.ends_with(*n)) {
                let name = seg[..at].trim_end_matches(|c: char| c.is_whitespace() || c == ',');
                return Some((name, number));
            }
        }
        // The house number in the next part: `мкр. Макаренко, д. 38`.
        if let Some(number) = segs.get(i + 1).and_then(|next| number_alone(next)) {
            return Some((seg.trim_end_matches('.'), number));
        }
    }
    None
}

/// The byte offset in `seg` at which a house number may start, if `seg`
/// starts with a microdistrict as [split_microdistrict] describes it,
/// at its start (`Микрорайон Коктем-2 19`, `мкрн.Химки`) or after up
/// to two words of its name (`3-Й Микрорайон 48а`). A name that is
/// only a number, as in `Микрорайон 15Б` or `мкр 12`, needs one more
/// word after it for the house number.
fn name_end(seg: &str, words: &[(usize, &str)]) -> Option<usize> {
    // `мкрн.Химки`: the kind word and the name in one word.
    let first = first_word(seg);
    let glued = KIND_WORDS.iter().any(|(w, _)| *w == first)
        && words.first().is_some_and(|(_, w)| {
            w.trim_end_matches('.').len() > first.len()
                && w[first.len()..].starts_with('.')
                && w.trim_end_matches('.').contains('.')
        });
    if glued {
        return Some(words.get(1).map_or(seg.len(), |(at, _)| *at));
    }
    let t = words.iter().position(|(_, w)| kind_of(w).is_some())?;
    if t > 2
        || words[..t]
            .iter()
            .any(|(_, w)| is_settlement(w) || NOTE_WORDS.contains(&w.to_lowercase().as_str()))
    {
        return None;
    }
    if t > 0 {
        return Some(words.get(t + 1).map_or(seg.len(), |(at, _)| *at));
    }
    // The name after the kind word: `№ 1` counts as one word.
    let mut n = 1;
    if words.get(n).is_some_and(|(_, w)| *w == "№") {
        n += 1;
    }
    words.get(n)?;
    Some(words.get(n + 1).map_or(seg.len(), |(at, _)| *at))
}

/// Whether `word` is a street type or a note word, as `ул.`, `пр-кт`
/// or `возле`.
fn is_street_word(word: &str) -> bool {
    let lower = first_word(word);
    STREET_TYPES.contains(&lower.as_str()) || NOTE_WORDS.contains(&lower.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_microdistrict() {
        let s = split_microdistrict;
        assert_eq!(
            s("Алматы, Микрорайон Коктем-2 19"),
            Some(("Микрорайон Коктем-2", "19"))
        );
        assert_eq!(
            s("Караганда, микрорайон Степной-1 17"),
            Some(("микрорайон Степной-1", "17"))
        );
        assert_eq!(
            s("Караганда, микрорайон Степной-1 6/44"),
            Some(("микрорайон Степной-1", "6/44"))
        );
        assert_eq!(s("г Губкинский, мкр 12 36"), Some(("мкр 12", "36")));
        assert_eq!(
            s("Гомельская обл., Жлобинский р-н, г. Жлобин, м-н. 16 8"),
            Some(("м-н. 16", "8"))
        );
        assert_eq!(
            s("Ачинск, 3-й микрорайон, д.39"),
            Some(("3-й микрорайон", "39"))
        );
        assert_eq!(
            s("г. Элиста, 2-й микрорайон д. 17Е"),
            Some(("2-й микрорайон", "17Е"))
        );
        assert_eq!(
            s("посёлок городского типа Пойковский, 3-Й Микрорайон 48а"),
            Some(("3-Й Микрорайон", "48а"))
        );
        assert_eq!(
            s("г Старый Оскол, Звездный мкр, д 1"),
            Some(("Звездный мкр", "1"))
        );
        assert_eq!(
            s("Белгородская область, г. Старый Оскол, мкр. Макаренко, д. 38"),
            Some(("мкр. Макаренко", "38"))
        );
        assert_eq!(
            s("п.Новая Игирма, мкрн.Химки, д.34/2"),
            Some(("мкрн.Химки", "34/2"))
        );
        assert_eq!(
            s("Пушкино, Микрорайон Серебрянка 48к2"),
            Some(("Микрорайон Серебрянка", "48к2"))
        );
        assert_eq!(
            s("г Тобольск, Микрорайон 7А 41а"),
            Some(("Микрорайон 7А", "41а"))
        );
        assert_eq!(
            s("Московская область, г. Балашиха, мкр. 1 Мая, д. 25"),
            Some(("мкр. 1 Мая", "25"))
        );
        assert_eq!(
            s("деревня Бабенки, Квартал № 16 2"),
            Some(("Квартал № 16", "2"))
        );
        assert_eq!(
            s("деревня Косякино, Квартал 24/1 140"),
            Some(("Квартал 24/1", "140"))
        );
        assert_eq!(s("8-й квартал, д. 2"), Some(("8-й квартал", "2")));
        assert_eq!(
            s(
                "Кемеровская область — Кузбасс, Прокопьевск, микрорайон Тырган, 10-й микрорайон, 12А"
            ),
            Some(("10-й микрорайон", "12А"))
        );
        assert_eq!(
            s("Бишкек, микрорайон Джал-29 4/1"),
            Some(("микрорайон Джал-29", "4/1"))
        );
        assert_eq!(s("Бердск, Микрорайон 15Б"), None, "15Б may be the name");
        assert_eq!(s("мкр Солнечный"), None, "no house number");
        assert_eq!(s("Дзержинский, микрорайон 5А к4"), None);
        assert_eq!(
            s("мкр Железнодорожный, ул Маяковского, д 14"),
            None,
            "a street"
        );
        assert_eq!(
            s("Краснодарский край, г. Сочи, мкр. Блиново, ул. Лесная, д. 9"),
            None
        );
        assert_eq!(s("ул. Струма м-н РПК"), None);
        assert_eq!(
            s("Калуга, ул Московская 338А, ТЦ Торговый квартал 1 этаж"),
            None
        );
        assert_eq!(s("ТЦ Торговый квартал 1 этаж"), None);
        assert_eq!(s("ул. 5-й Квартал"), None);
        assert_eq!(s("село Берёзовка, Улица Квартал-2 7"), None);
        assert_eq!(s("Москва, ул. Тверская, д. 7"), None);
        assert_eq!(s("Hauptstrasse 5"), None);
    }

    #[test]
    fn test_microdistrict_key() {
        let k = microdistrict_key;
        let m = Some(Kind::Microdistrict);
        assert_eq!(k("Микрорайон Коктем-2"), Some((m, "2 коктем".into())));
        assert_eq!(k("Коктем 2-й микрорайон"), Some((m, "2 коктем".into())));
        assert_eq!(k("мкр. Коктем 2"), Some((m, "2 коктем".into())));
        assert_eq!(k("Коктем-2"), Some((None, "2 коктем".into())));
        assert_eq!(k("мкр 12"), Some((m, "12".into())));
        assert_eq!(k("12-й микрорайон"), Some((m, "12".into())));
        assert_eq!(k("3-Й Микрорайон"), Some((m, "3".into())));
        assert_eq!(k("м-н 5й Зарічний"), Some((m, "5 зарічнии".into())));
        assert_eq!(k("мкрн.Химки"), Some((m, "химки".into())));
        assert_eq!(k("Квартал № 16"), Some((Some(Kind::Quarter), "16".into())));
        assert_eq!(k("микрорайон"), None);
    }

    #[test]
    fn test_ordinal_endings_folded() {
        for ending in ORDINAL_ENDINGS {
            assert_eq!(match_key(ending), *ending);
        }
        for ending in ["ая", "е", "ей", "ий", "й", "ое", "ой", "ый", "я"] {
            assert!(ORDINAL_ENDINGS.contains(&match_key(ending).as_str()));
        }
    }

    #[test]
    fn test_same_microdistrict() {
        let wanted = microdistrict_key("Микрорайон Коктем-2").unwrap();
        assert!(same_microdistrict(&wanted, "Коктем 2-й микрорайон", true));
        assert!(same_microdistrict(&wanted, "микрорайон Коктем-2", true));
        assert!(!same_microdistrict(&wanted, "Коктем-2", true));
        assert!(same_microdistrict(&wanted, "Коктем-2", false));
        assert!(!same_microdistrict(&wanted, "Коктем 2-й квартал", false));
        assert!(!same_microdistrict(&wanted, "Коктем-3", false));
        let wanted = microdistrict_key("мкр 12").unwrap();
        assert!(same_microdistrict(&wanted, "12-й микрорайон", true));
        assert!(!same_microdistrict(&wanted, "12", false));
        assert!(!same_microdistrict(&wanted, "12-й квартал", false));
    }
}
