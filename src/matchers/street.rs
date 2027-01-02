//! Whether two street names are the same, allowing for abbreviations
//! and variant spellings: `Darmstädter Str.` and `Darmstädter Straße`,
//! `Nussdorferplatz` and `Nußdorfer Platz`, `N Main St` and `North Main
//! Street`, `Av. Paulista` and `Avenida Paulista`, `Rua Treze de Maio`
//! and `Rua 13 de Maio`, `Kurfuerstendamm` and `Kurfürstendamm`. The
//! abbreviations and number words come from the address dictionaries
//! of [libpostal](https://github.com/openvenues/libpostal), in all of
//! its languages; see `scripts/generate_street_abbreviations.py`.
//!
//! As libpostal does, a name is cut into phrases, longest first, and
//! each phrase stands for the set of its possible full forms: `st` for
//! `street` and `saint`, `n w` for `northwest`. Two names are the same
//! if they have as many phrases, and each pair of phrases shares a
//! form. This isn't transitive: `st` is the same as `street` and as
//! `saint`, but `street` and `saint` are different. See
//! `docs/notes/2026-12-08-address-splitting.md` and
//! [brawer/osmdiffs#1158](https://github.com/brawer/osmdiffs/issues/1158).

use std::collections::HashMap;

use crate::matchers::address::{is_arabic_letter, persian_fold_char};
use std::sync::LazyLock;

/// Suffixes shorter than this many characters aren't split off a word.
const MIN_SUFFIX_CHARS: usize = 2;

/// A word must keep at least this many characters when a suffix is
/// split off.
const MIN_STEM_CHARS: usize = 3;

/// Number words shorter than this many characters are left out, such
/// as the Croatian `st` for 100, which is more often short for street.
const MIN_NUMBER_WORD_CHARS: usize = 3;

struct Dictionary {
    /// For each phrase, as its [street_fold]ed words joined by a space,
    /// the full forms it may stand for, written the same way.
    phrases: HashMap<String, Vec<String>>,
    /// The most words in a phrase of [Dictionary::phrases].
    max_phrase_words: usize,
    /// Suffixes that may be joined to the word before, longest first.
    suffixes: Vec<String>,
    /// Number words and their values, such as `treze` and 13.
    numbers: HashMap<String, Vec<u32>>,
}

static DICTIONARY: LazyLock<Dictionary> = LazyLock::new(|| {
    Dictionary::parse(
        &[
            include_str!("street_abbreviations.txt"),
            include_str!("street_abbreviations_extra.txt"),
        ]
        .join("\n"),
    )
});

/// Street types that Russian, Ukrainian, Belarusian and Bulgarian put
/// before or after the name: `улица Ленина`, but `Коммунистическая
/// улица`, which addresses write as `ул. Коммунистическая`. Folded by
/// [street_fold].
static MOVABLE_TYPES: LazyLock<Vec<String>> = LazyLock::new(|| {
    [
        "алея",
        "аллея",
        "булевард",
        "бульвар",
        "вулиця",
        "вуліца",
        "линия",
        "набережна",
        "набережная",
        "переулок",
        "площа",
        "площад",
        "площадь",
        "провулок",
        "проезд",
        "проїзд",
        "проспект",
        "тупик",
        "улица",
        "шосе",
        "шоссе",
    ]
    .iter()
    .map(|w| street_fold(w))
    .collect()
});

impl Dictionary {
    fn parse(text: &str) -> Dictionary {
        let mut phrases: HashMap<String, Vec<String>> = HashMap::new();
        let mut numbers: HashMap<String, Vec<u32>> = HashMap::new();
        let mut suffixes = Vec::new();
        for line in text.lines() {
            if line.starts_with('#') {
                continue;
            }
            let mut fields = line.split('\t');
            let (Some(kind), Some(_lang), Some(forms)) =
                (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            if kind == "number" {
                if let (Some(value), [word]) = (
                    fields.next().and_then(|v| v.parse().ok()),
                    &folded_words(forms)[..],
                ) && word.chars().count() >= MIN_NUMBER_WORD_CHARS
                {
                    let values = numbers.entry(word.clone()).or_default();
                    if !values.contains(&value) {
                        values.push(value);
                    }
                }
                continue;
            }
            let mut forms = forms.split('|').map(|f| folded_words(f).join(" "));
            let Some(canonical) = forms.next().filter(|c| !c.is_empty()) else {
                continue;
            };
            for form in std::iter::once(canonical.clone()).chain(forms) {
                if form.is_empty() {
                    continue;
                }
                if kind == "suffix"
                    && !form.contains(' ')
                    && form.chars().count() >= MIN_SUFFIX_CHARS
                {
                    suffixes.push(form.clone());
                }
                let full = phrases.entry(form).or_default();
                if !full.contains(&canonical) {
                    full.push(canonical.clone());
                }
            }
        }
        suffixes.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
        suffixes.dedup();
        let max_phrase_words = phrases
            .keys()
            .map(|p| p.split(' ').count())
            .max()
            .unwrap_or(1);
        Dictionary {
            phrases,
            max_phrase_words,
            suffixes,
            numbers,
        }
    }

    /// The values of a number word, such as 13 for `treze`, or 23 for
    /// the Italian `ventitre` (`venti` and `tre`). Several for a word
    /// of several languages, such as 3 and 60 (in Danish) for `tres`;
    /// none if the word isn't a number word.
    fn numbers(&self, word: &str) -> Vec<u32> {
        if let Some(values) = self.numbers.get(word) {
            return values.clone();
        }
        let mut out = Vec::new();
        for (i, _) in word.char_indices().skip(2) {
            if let (Some(tens), Some(ones)) =
                (self.numbers.get(&word[..i]), self.numbers.get(&word[i..]))
            {
                out.extend(tens_and_ones(tens, ones));
            }
        }
        out
    }
}

/// The sums of a multiple of ten from 20 to 90 in `tens` and a number
/// below ten in `ones`: 23 for `vinte e tres`.
fn tens_and_ones(tens: &[u32], ones: &[u32]) -> Vec<u32> {
    let mut out = Vec::new();
    for t in tens
        .iter()
        .filter(|t| (20..100).contains(*t) && *t % 10 == 0)
    {
        for o in ones.iter().filter(|o| **o < 10) {
            out.push(t + o);
        }
    }
    out
}

/// `s` lowercased, without accents, with `ß` as `ss`, and with the
/// Greek final sigma `ς` as `σ`: lowercasing letter by letter makes
/// `ΚΗΦΙΣΙΑΣ` into `κηφισιασ`, but OSM writes `Κηφισίας`.
///
/// The kana voicing marks ゛ and ゜ go too, like accents, although
/// `ガーデン` (garden) and `カーテン` (curtain) are other words. OSM
/// names in Japan often lack them by mistake: `ドラック` for `ドラッグ`
/// (drug store), `や台すし` for `や台ずし`. Keeping the marks lost 36
/// right matches between ATP and OSM in Japan and gained none.
fn fold(s: &str) -> String {
    use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
    let mut out = String::with_capacity(s.len());
    for c in s
        .nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
    {
        match c {
            'ß' => out.push_str("ss"),
            'ς' => out.push('σ'),
            c => out.push(c),
        }
    }
    out
}

/// Whether `c` is written without spaces between words, as Chinese
/// and Japanese are: a Han character, a kana, the iteration mark `々`
/// or the prolonged sound mark `ー`. Korean puts spaces between words,
/// so Hangul is not.
pub(crate) fn is_unspaced(c: char) -> bool {
    matches!(c,
        '\u{3005}'..='\u{3007}'
        | '\u{3041}'..='\u{30FF}'
        | '\u{31F0}'..='\u{31FF}'
        | '\u{3400}'..='\u{4DBF}'
        | '\u{4E00}'..='\u{9FFF}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{20000}'..='\u{3134F}')
}

/// Whether `c` is a Han character.
fn is_han(c: char) -> bool {
    matches!(c,
        '\u{3005}'
        | '\u{3400}'..='\u{4DBF}'
        | '\u{4E00}'..='\u{9FFF}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{20000}'..='\u{3134F}')
}

/// Old and variant forms of kanji, with the form that Japanese place
/// names now mostly use. Both forms appear in names of the same place,
/// such as `飛驒` and `飛騨`, `澤` and `沢`, `髙` and `高`.
const KANJI_VARIANTS: &[(char, char)] = &[
    ('亞', '亜'),
    ('圓', '円'),
    ('鹽', '塩'),
    ('櫻', '桜'),
    ('會', '会'),
    ('學', '学'),
    ('嶽', '岳'),
    ('舘', '館'),
    ('峽', '峡'),
    ('鄕', '郷'),
    ('惠', '恵'),
    ('縣', '県'),
    ('廣', '広'),
    ('國', '国'),
    ('黑', '黒'),
    ('碕', '崎'),
    ('嵜', '崎'),
    ('\u{FA11}', '崎'),
    ('齋', '斎'),
    ('齊', '斉'),
    ('澁', '渋'),
    ('澀', '渋'),
    ('壽', '寿'),
    ('條', '条'),
    ('眞', '真'),
    ('靜', '静'),
    ('瀨', '瀬'),
    ('淺', '浅'),
    ('曾', '曽'),
    ('藏', '蔵'),
    ('澤', '沢'),
    ('臺', '台'),
    ('\u{FA10}', '塚'),
    ('鐵', '鉄'),
    ('戶', '戸'),
    ('當', '当'),
    ('德', '徳'),
    ('驒', '騨'),
    ('稻', '稲'),
    ('濱', '浜'),
    ('檜', '桧'),
    ('冨', '富'),
    ('邊', '辺'),
    ('邉', '辺'),
    ('豐', '豊'),
    ('峯', '峰'),
    ('萬', '万'),
    ('槇', '槙'),
    ('彌', '弥'),
    ('埜', '野'),
    ('與', '与'),
    ('譽', '誉'),
    ('栁', '柳'),
    ('龍', '竜'),
    ('禮', '礼'),
    ('郞', '郎'),
    ('驛', '駅'),
    ('髙', '高'),
    ('嶋', '島'),
    ('嶌', '島'),
    ('榮', '栄'),
    ('營', '営'),
];

/// `c` in the form that [KANJI_VARIANTS] gives, or else `c`.
fn kanji_variant(c: char) -> char {
    KANJI_VARIANTS
        .iter()
        .find(|(old, _)| *old == c)
        .map_or(c, |(_, new)| *new)
}

/// Like [fold], but also with the Latin letters that have no accent to
/// remove written in ASCII, as CLDR's Latin-ASCII transliteration does:
/// `Łódzka` gives `lodzka`, `Sørlandet` gives `sorlandet`. Other
/// scripts stay as they are.
///
/// The Japanese `ケ` in place names, also written small as `ヶ` or `ヵ`
/// or between kanji as `が` or `か`, is always `ケ`: `霞ヶ関`, `霞ケ関`
/// and `霞が関` give `霞ケ関`, as `一ヶ所` and `一か所` give `一ケ所`. Old and variant forms of kanji are written
/// as in [KANJI_VARIANTS].
fn street_fold(s: &str) -> String {
    let folded: Vec<char> = fold(s).chars().collect();
    let mut out = String::with_capacity(s.len());
    for (i, &c) in folded.iter().enumerate() {
        // Persian and Arabic: `ي` and `ك` as `ی` and `ک`, the Persian
        // and Arabic digits as ASCII, without the tatweel, and with a
        // space between letters and digits, as in `کوچه۴` for `کوچه 4`.
        if is_arabic_letter(c) || ('\u{0660}'..='\u{06FF}').contains(&c) {
            let Some(f) = persian_fold_char(c) else {
                continue;
            };
            let prev_digit = out.chars().next_back().is_some_and(|p| p.is_ascii_digit());
            if f.is_ascii_digit() != prev_digit
                && out
                    .chars()
                    .next_back()
                    .is_some_and(|p| p.is_ascii_digit() || is_arabic_letter(p))
            {
                out.push(' ');
            }
            out.push(f);
            continue;
        }
        if c.is_ascii_digit() && out.chars().next_back().is_some_and(is_arabic_letter) {
            out.push(' ');
        }
        let between_han =
            || i > 0 && is_han(folded[i - 1]) && folded.get(i + 1).is_some_and(|&n| is_han(n));
        match c {
            'ヶ' | 'ヵ' => out.push('ケ'),
            // `が` has lost its voicing mark in [fold].
            'か' if between_han() => out.push('ケ'),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            'þ' => out.push_str("th"),
            'ø' => out.push('o'),
            'ł' | 'ƚ' => out.push('l'),
            'đ' | 'ð' => out.push('d'),
            'ħ' => out.push('h'),
            'ı' => out.push('i'),
            'ĸ' => out.push('k'),
            'ŋ' => out.push('n'),
            'ŧ' => out.push('t'),
            'ſ' => out.push('s'),
            'ƀ' => out.push('b'),
            'ǝ' | 'ə' => out.push('e'),
            c => out.push(kanji_variant(c)),
        }
    }
    out
}

/// The version of [match_key]. Bump it whenever [match_key] or
/// [street_fold] changes, so that the tables that store keys made by
/// it, such as the admin-unit table, get rebuilt.
pub(crate) const MATCH_KEY_VERSION: u64 = 4;

/// `s` as a key for matching names regardless of case, accents,
/// Latin-ASCII spelling and punctuation: its [street_fold]ed words,
/// joined by single spaces. `ZÜRICH`, `Zürich` and `Zurich` give
/// `zurich`; `Saint-Étienne` and `Saint Etienne` give `saint etienne`;
/// `Łódź` gives `lodz`.
///
/// Chinese and Japanese put no spaces between words, so words that
/// meet in such characters are joined without one: `東京都 千代田区`
/// and `東京都千代田区` give `東京都千代田区`.
pub(crate) fn match_key(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for word in folded_words(s) {
        let unspaced = out.chars().next_back().is_some_and(is_unspaced)
            && word.chars().next().is_some_and(is_unspaced);
        if !out.is_empty() && !unspaced {
            out.push(' ');
        }
        out.push_str(&word);
    }
    out
}

/// The [street_fold]ed words of `s`, split at anything not a letter or
/// digit.
fn folded_words(s: &str) -> Vec<String> {
    street_fold(s)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// The folded words of `s`, split at anything not a letter or digit.
pub(crate) fn words(s: &str) -> impl Iterator<Item = String> {
    fold(s)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>()
        .into_iter()
}

/// A word or phrase of a street name, and the full forms it may stand
/// for; see [street_words].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StreetWord {
    /// The word or phrase as written, folded: `str`, `n w`, `13`.
    pub(crate) text: String,
    /// `text` and its possible full forms, sorted: `str`, `straat`,
    /// `strasse`.
    forms: Vec<String>,
}

impl StreetWord {
    fn new(text: String, mut forms: Vec<String>) -> StreetWord {
        forms.push(text.clone());
        forms.sort();
        forms.dedup();
        StreetWord { text, forms }
    }

    /// True if `self` and `other` may stand for the same word. Two
    /// different single letters never do, although libpostal's
    /// dictionaries make `o` and `w` both short for `oeste` (in
    /// Portuguese and Spanish): `O St` and `W St` are different streets.
    fn same(&self, other: &StreetWord) -> bool {
        let single = |t: &str| t.chars().nth(1).is_none();
        if single(&self.text) && single(&other.text) {
            return self.text == other.text;
        }
        let (mut a, mut b) = (self.forms.iter(), other.forms.iter());
        let (mut x, mut y) = (a.next(), b.next());
        while let (Some(p), Some(q)) = (x, y) {
            match p.cmp(q) {
                std::cmp::Ordering::Equal => return true,
                std::cmp::Ordering::Less => x = a.next(),
                std::cmp::Ordering::Greater => y = b.next(),
            }
        }
        false
    }
}

/// A street name, cut into words and phrases; see [street_words].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StreetWords {
    /// With the longest phrases of libpostal's dictionaries taken
    /// together: `avenida carrera`, `n w`.
    phrases: Vec<StreetWord>,
    /// Word by word, if that differs from `phrases`: `Avenida Carrera`
    /// is one phrase, but `Av. Carrera` is two words, which match
    /// `avenida` and `carrera` one by one.
    words: Option<Vec<StreetWord>>,
}

impl StreetWords {
    /// The texts of the phrases, such as `nussdorfer`, `platz`.
    #[cfg(test)]
    fn texts(&self) -> Vec<&str> {
        self.phrases.iter().map(|w| w.text.as_str()).collect()
    }

    /// The ways to cut the name: by phrases, and word by word.
    fn cuts(&self) -> impl Iterator<Item = &[StreetWord]> {
        std::iter::once(self.phrases.as_slice()).chain(self.words.as_deref())
    }

    /// `self` without its first word, if it is one of `words`, such as
    /// a Polish `ul.`, and something is left.
    fn without_first(mut self, words: &[&str]) -> StreetWords {
        let drop = |cut: &mut Vec<StreetWord>| {
            if cut.len() > 1 && words.contains(&cut[0].text.as_str()) {
                cut.remove(0);
            }
        };
        drop(&mut self.phrases);
        if let Some(cut) = self.words.as_mut() {
            drop(cut);
        }
        self
    }
}

/// The words and phrases of a street name, each with the full forms it
/// may stand for. A joined suffix is split off (`Nussdorferplatz` gives
/// `nussdorfer`, `platz`). The longest phrase of libpostal's
/// dictionaries wins (`N.W.` gives one phrase, `n w`, which may stand
/// for `northwest`), but the name is also kept word by word. Number
/// words may stand for their digits (`treze` for `13`, `vinte e tres`
/// for `23`), and a word with `ä`, `ö` or `ü` also for its spelling
/// with `ae`, `oe` or `ue` (`kurfürsten` for `kurfuersten`).
pub(crate) fn street_words(s: &str) -> StreetWords {
    let tokens = tokens(s);
    let phrases = cut(&tokens, true);
    let words = Some(cut(&tokens, false)).filter(|w| *w != phrases);
    StreetWords { phrases, words }
}

/// The [folded_words] of `s`, with joined suffixes split off, each with
/// its spelling with `ae`, `oe` or `ue` if it had an umlaut.
fn tokens(s: &str) -> Vec<(String, Option<String>)> {
    let dict = &*DICTIONARY;
    let words = folded_words(s);
    // German umlauts written as `ae`, `oe`, `ue`, word by word.
    use unicode_normalization::UnicodeNormalization;
    let composed: String = s.nfc().collect();
    let umlauts: Option<Vec<String>> = composed
        .chars()
        .any(|c| matches!(c, 'ä' | 'ö' | 'ü' | 'Ä' | 'Ö' | 'Ü'))
        .then(|| {
            let expanded: String = composed
                .chars()
                .flat_map(|c| match c {
                    'ä' | 'Ä' => vec!['a', 'e'],
                    'ö' | 'Ö' => vec!['o', 'e'],
                    'ü' | 'Ü' => vec!['u', 'e'],
                    c => vec![c],
                })
                .collect();
            folded_words(&expanded)
        })
        .filter(|alt| alt.len() == words.len());

    // Split joined suffixes off, in the umlaut spelling too.
    let mut tokens: Vec<(String, Option<String>)> = Vec::new();
    for (i, word) in words.into_iter().enumerate() {
        let alt = umlauts
            .as_ref()
            .map(|u| u[i].clone())
            .filter(|a| *a != word);
        let stem_len = word.chars().count();
        // Not off a word of the dictionaries: `northwest` isn't
        // `northwe` and the Swedish `st` for `stig`, and `first` isn't
        // `fir` and `st`.
        let suffix = dict.suffixes.iter().find(|sx| {
            word.ends_with(sx.as_str())
                && stem_len >= sx.chars().count() + MIN_STEM_CHARS
                && !dict.phrases.contains_key(&word)
                && !dict.numbers.contains_key(&word)
        });
        match suffix {
            Some(sx) if !word.chars().all(|c| c.is_numeric()) => {
                let alt = alt
                    .filter(|a| a.ends_with(sx.as_str()))
                    .map(|a| a[..a.len() - sx.len()].to_string());
                tokens.push((word[..word.len() - sx.len()].to_string(), alt));
                tokens.push((sx.clone(), None));
            }
            _ => tokens.push((word, alt)),
        }
    }

    tokens
}

/// `tokens` as [StreetWord]s, taking the longest phrases of the
/// dictionaries together if `phrases`.
fn cut(tokens: &[(String, Option<String>)], phrases: bool) -> Vec<StreetWord> {
    let dict = &*DICTIONARY;
    let max_words = if phrases { dict.max_phrase_words } else { 1 };
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        // `vinte e tres`, `twenty and three`
        if let [(tens, _), (and, _), (ones, _), ..] = &tokens[i..]
            && matches!(and.as_str(), "e" | "y" | "et" | "and" | "i")
        {
            let sums = tens_and_ones(&dict.numbers(tens), &dict.numbers(ones));
            if !sums.is_empty() {
                let text = format!("{tens} {and} {ones}");
                out.push(StreetWord::new(
                    text,
                    sums.iter().map(u32::to_string).collect(),
                ));
                i += 3;
                continue;
            }
        }
        let longest = (2..=max_words.min(tokens.len() - i)).rev().find_map(|n| {
            let phrase = tokens[i..i + n]
                .iter()
                .map(|(t, _)| t.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            dict.phrases.get(&phrase).map(|full| (n, phrase, full))
        });
        if let Some((n, phrase, full)) = longest {
            out.push(StreetWord::new(phrase, full.clone()));
            i += n;
            continue;
        }
        let (word, alt) = &tokens[i];
        let mut forms = dict.phrases.get(word).cloned().unwrap_or_default();
        forms.extend(dict.numbers(word).iter().map(u32::to_string));
        // `37th` for `37`, as in `37th St SW` for `37 Street SW` in
        // Calgary; and `1st` for `first`, a number word for 1.
        if let Some(digits) = english_ordinal(word) {
            forms.push(digits.to_string());
        }
        if let Some(alt) = alt {
            forms.push(alt.clone());
        }
        out.push(StreetWord::new(word.clone(), forms));
        i += 1;
    }
    out
}

/// The digits of an English ordinal such as `37th`, `1st`, `2nd` or
/// `3rd`.
fn english_ordinal(word: &str) -> Option<&str> {
    let digits = word.bytes().take_while(u8::is_ascii_digit).count();
    (digits > 0 && matches!(&word[digits..], "st" | "nd" | "rd" | "th")).then(|| &word[..digits])
}

/// Whether two cuts of street names are the same, word by word.
fn same_cut(a: &[StreetWord], b: &[StreetWord]) -> bool {
    !a.is_empty() && a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.same(b))
}

/// Whether `a` and `b` have the same words in any order, if one of
/// them is a [MOVABLE_TYPES] word: `улица Коммунистическая` and
/// `Коммунистическая улица`, or `вул. Павлова Академіка` and `вулиця
/// Академіка Павлова`, since Ukrainian addresses often put the surname
/// first. Only for these Cyrillic street types, so that `Main Street`
/// and `Street Main` stay different.
fn same_cut_any_order(a: &[StreetWord], b: &[StreetWord]) -> bool {
    if a.len() < 2 || a.len() != b.len() {
        return false;
    }
    let movable = |w: &StreetWord| w.forms.iter().any(|f| MOVABLE_TYPES.contains(f));
    if !a.iter().any(movable) {
        return false;
    }
    let mut used = vec![false; b.len()];
    a.iter().all(|a| {
        let found = (0..b.len()).find(|&k| !used[k] && a.same(&b[k]));
        if let Some(k) = found {
            used[k] = true;
        }
        found.is_some()
    })
}

/// Whether two [street_words] are the same, word by word, cut either
/// way. A street with a Cyrillic street type may have its words in
/// any order; see [same_cut_any_order].
pub(crate) fn same_words(a: &StreetWords, b: &StreetWords) -> bool {
    a.cuts()
        .any(|a| b.cuts().any(|b| same_cut(a, b) || same_cut_any_order(a, b)))
}

/// Whether `a` is `b` without the direction at its end: `South Lewis
/// Avenue` for `South Lewis Avenue East` in Tulsa, which puts the side
/// of town after the street type, or `Lake Bonavista Dr` for `Lake
/// Bonavista Drive SE` in Calgary, which puts the quadrant there.
pub(crate) fn same_but_trailing_direction(a: &StreetWords, b: &StreetWords) -> bool {
    const DIRECTIONS: &[&str] = &[
        "n",
        "s",
        "e",
        "w",
        "ne",
        "nw",
        "se",
        "sw",
        "n e",
        "n w",
        "s e",
        "s w",
        "north",
        "south",
        "east",
        "west",
        "northeast",
        "northwest",
        "southeast",
        "southwest",
    ];
    a.cuts().any(|a| {
        b.cuts().any(|b| {
            b.len() == a.len() + 1
                && DIRECTIONS.contains(&b[a.len()].text.as_str())
                && same_cut(a, &b[..a.len()])
        })
    })
}

/// Whether `a` and `b` name the same street. A leading `ul.` or
/// `ulica` is ignored, because Polish street names in OSM leave it
/// out: `ul. Tucholska` is `Tucholska`.
pub(crate) fn same_street(a: &str, b: &str) -> bool {
    same_words(&street_key(a), &street_key(b))
}

/// The [street_words] that [same_street] compares, for callers that
/// compare one street with many and want to cut each name only once:
/// `same_street(a, b)` is `same_words(&street_key(a), &street_key(b))`.
pub(crate) fn street_key(s: &str) -> StreetWords {
    street_words(s).without_first(&["ul", "ulica"])
}

/// A word cut short, as signs do with long names, keeps at least this
/// many letters: `Osvoboz.` for `Osvobozených`, `Vít.` for
/// `Vítězslava`.
const MIN_TRUNCATED_CHARS: usize = 3;

/// A [match_key]ed word of a street name, and whether the name cut it
/// short: `pol` of `Osvoboz. pol. vězňů`, written with a dot after at
/// least [MIN_TRUNCATED_CHARS] letters; see [name_words].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NameWord {
    pub(crate) word: String,
    pub(crate) truncated: bool,
}

/// The words of the street name `name`, as [match_key] folds them,
/// each marked if the name cut it short; see [NameWord]. `J.Macé`
/// gives `j` and `mace`, `Vaillant-Couturier` gives `vaillant` and
/// `couturier`.
pub(crate) fn name_words(name: &str) -> Vec<NameWord> {
    let mut words = Vec::new();
    for token in name.split_whitespace() {
        let folded = match_key(token);
        let mut parts: Vec<&str> = folded.split(' ').filter(|w| !w.is_empty()).collect();
        let last = parts.pop();
        let dot = token.trim_end_matches([',', ';']).ends_with('.');
        for word in parts.into_iter().chain(last) {
            let truncated =
                dot && Some(word) == last && word.chars().count() >= MIN_TRUNCATED_CHARS;
            words.push(NameWord {
                word: word.to_string(),
                truncated,
            });
        }
    }
    words
}

/// Whether a [NameWord] is a single letter, as an initial is.
pub(crate) fn is_initial(word: &NameWord) -> bool {
    let mut chars = word.word.chars();
    chars.next().is_some_and(char::is_alphabetic) && chars.next().is_none()
}

/// Whether `written`, the [name_words] of a street as an address
/// writes it, may be the words `osm` of a street in OSM, word by word,
/// where words may be shortened: an initial of `written` stands for a
/// word that it starts (`J.` for `Jean`, `P.V.` for `Paul Vaillant`),
/// and a word that either side cut short for a longer word that it
/// starts (`Vít.` for `Vítězslava`, `Osvoboz.` for `Osvobozených`). At
/// least one word that is no initial must be the same on both sides,
/// so that `A. B.` matches nothing; unless `types_count`, a word of
/// libpostal's dictionaries, such as `rue`, doesn't count for that.
pub(crate) fn same_shortened_words(
    written: &[NameWord],
    osm: &[NameWord],
    types_count: bool,
) -> bool {
    if written.is_empty() || written.len() != osm.len() {
        return false;
    }
    // `short` is the start of the longer `long`.
    let starts = |short: &NameWord, long: &NameWord| {
        long.word.chars().count() > short.word.chars().count()
            && long.word.starts_with(short.word.as_str())
    };
    let mut full_word = false;
    for (x, y) in written.iter().zip(osm) {
        if x.word == y.word {
            full_word |=
                !is_initial(x) && (types_count || !DICTIONARY.phrases.contains_key(&x.word));
        } else if !((is_initial(x) || x.truncated) && starts(x, y))
            && !(y.truncated && starts(y, x))
        {
            return false;
        }
    }
    full_word
}

/// Whether `written`, a street as an address writes it, is the OSM
/// street `osm` with some words shortened, as [same_shortened_words]
/// allows, as a fallback when the usual matching found none: `Avenue
/// P.V. Couturier` for `Avenue Paul Vaillant-Couturier`, `Rue J.Macé`
/// for `Rue Jean Macé`. A street type that libpostal's dictionaries
/// abbreviate may be so on either side: `R P VAILLANT COUTURIER`,
/// `Av. J. Jaurès`. Only if `written` has an initial or a word cut
/// short at all, which [has_shortened_words] tells more cheaply.
pub(crate) fn same_shortened_street(written: &[NameWord], osm: &str) -> bool {
    let osm = name_words(osm);
    if same_shortened_words(written, &osm, false) {
        return true;
    }
    // The street type, at the start or the end, as the dictionaries
    // spell it out: `r` and `av` for `rue` and `avenue`.
    if written.len() != osm.len() || written.len() < 2 {
        return false;
    }
    let same_type = |a: &NameWord, b: &NameWord| a.word == b.word || same_street(&a.word, &b.word);
    let mut alike: Vec<NameWord> = written.to_vec();
    let mut changed = false;
    for i in [0, written.len() - 1] {
        if written[i].word != osm[i].word && same_type(&written[i], &osm[i]) {
            alike[i] = osm[i].clone();
            changed = true;
        }
    }
    changed && same_shortened_words(&alike, &osm, false)
}

/// Whether `written` has a word that [same_shortened_words] may take
/// as shortened: an initial or a word cut short.
pub(crate) fn has_shortened_words(written: &[NameWord]) -> bool {
    written.iter().any(|w| w.truncated || is_initial(w))
}

/// Whether the [street_words] of `street` occur, in order and next to
/// each other, in `text`, such as `Hauptstrasse` in `Hauptstr. 4, 8000
/// Zürich`.
pub(crate) fn contains_street(text: &StreetWords, street: &StreetWords) -> bool {
    text.cuts().any(|text| {
        street.cuts().any(|street| {
            !street.is_empty() && text.windows(street.len()).any(|w| same_cut(w, street))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_same_but_trailing_direction() {
        let same = |a: &str, b: &str| same_but_trailing_direction(&street_key(a), &street_key(b));
        assert!(same("S Lewis Ave", "South Lewis Avenue East"));
        assert!(same("E 41st St", "East 41st Street South"));
        assert!(same("Lake Bonavista Dr", "Lake Bonavista Drive SE"));
        assert!(same("Macleod Trail", "Macleod Trail S.E."));
        assert!(!same("South Lewis Avenue East", "S Lewis Ave"));
        assert!(!same("Lewis Ave", "Lewis Avenue Extension"));
        assert!(!same("Lewis Ave", "South Lewis Avenue"));
        assert!(!same("Lewis Ave", "Lewis Avenue"));
    }

    /// Pins what [match_key] does. If this fails because the folding
    /// changed on purpose, update it and bump [MATCH_KEY_VERSION].
    #[test]
    fn test_match_key() {
        let cases = [
            ("Zürich", "zurich"),
            ("ZÜRICH", "zurich"),
            ("Saint-Étienne", "saint etienne"),
            ("Łódź", "lodz"),
            ("Straße", "strasse"),
            ("KİREMİTLİ Mah.", "kiremitli mah"),
            ("Sarıgazi", "sarigazi"),
            ("Ærøskøbing", "aeroskobing"),
            ("São Paulo", "sao paulo"),
            ("東京都", "東京都"),
            // Half-width kana, Hangul and full-width Latin.
            ("ｶﾞｰﾃﾞﾝ", "カーテン"),
            ("ガーデン", "カーテン"),
            ("カーテン", "カーテン"),
            ("ﾊﾟﾝ", "ハン"),
            ("서울", "\u{1109}\u{1165}\u{110B}\u{116E}\u{11AF}"),
            (
                "서울 종로구",
                "\u{1109}\u{1165}\u{110B}\u{116E}\u{11AF} \u{110C}\u{1169}\u{11BC}\u{1105}\u{1169}\u{1100}\u{116E}",
            ),
            ("Ｔｏｋｙｏ１２", "tokyo12"),
            // No spaces between Chinese or Japanese words.
            ("東京都 千代田区", "東京都千代田区"),
            ("東京都　千代田区", "東京都千代田区"),
            ("東京都千代田区", "東京都千代田区"),
            ("イオン 堺北花田店", "イオン堺北花田店"),
            ("AEON 堺北花田店", "aeon 堺北花田店"),
            ("渋谷 Mark City", "渋谷 mark city"),
            // ケ in place names.
            ("霞ヶ関", "霞ケ関"),
            ("霞ヵ関", "霞ケ関"),
            ("霞が関", "霞ケ関"),
            ("霞ケ関", "霞ケ関"),
            ("ながの", "なかの"),
            ("自由が丘", "自由ケ丘"),
            ("一か所", "一ケ所"),
            // Old and variant kanji.
            ("飛驒", "飛騨"),
            ("髙島屋", "高島屋"),
            ("渡邊", "渡辺"),
            ("渡邉", "渡辺"),
            ("長﨑", "長崎"),
            ("澤", "沢"),
            ("  --  ", ""),
            ("ΚΗΦΙΣΙΑΣ", "κηφισιασ"),
            ("Λεωφόρος Κηφισίας", "λεωφοροσ κηφισιασ"),
            // Persian, with Arabic letters and Persian digits.
            ("خیابان ۱۷ شهریور", "خیابان 17 شهریور"),
            ("كوچه۴", "کوچه 4"),
            ("امام خمینی47", "امام خمینی 47"),
            ("آیت‌الله خامنه‌ای", "ایت الله خامنه ای"),
            ("هـلال احمر علي", "هلال احمر علی"),
        ];
        for (name, key) in cases {
            assert_eq!(match_key(name), key, "{name}");
        }
        assert_eq!(MATCH_KEY_VERSION, 4);
    }

    #[test]
    fn test_same_shortened_street() {
        let same = |a: &str, b: &str| same_shortened_street(&name_words(a), b);
        for (a, b) in [
            ("Avenue P.V. Couturier", "Avenue Paul Vaillant-Couturier"),
            ("R P VAILLANT COUTURIER", "Rue Paul Vaillant-Couturier"),
            ("Rue J.Macé", "Rue Jean Macé"),
            ("Av. J. Jaurès", "Avenue Jean Jaurès"),
            ("Bd J. Jaurès", "Boulevard Jean Jaurès"),
            ("A. Bernoláka", "Antona Bernoláka"),
            ("Vítězslava Nezvala", "Vít. Nezvala"),
        ] {
            assert!(same(a, b), "{a} = {b}");
        }
        for (a, b) in [
            // An initial on OSM's side only, or another one.
            ("Rue Jean Macé", "Rue J. Macé"),
            ("Rue J. Macé", "Rue Paul Macé"),
            // No word that is no initial or street type the same.
            ("Rue J. M.", "Rue Jean Macé"),
            ("R. J. Macé", "Rue Jean Macé Prolongée"),
            // Without a dot, `Vít` is no word cut short.
            ("Vítězslava Nezvala", "Vít Nezvala"),
        ] {
            assert!(!same(a, b), "{a} ≠ {b}");
        }
        assert!(has_shortened_words(&name_words("Rue J.Macé")));
        assert!(!has_shortened_words(&name_words("Rue Jean Macé")));
    }

    #[test]
    fn test_same_street() {
        for (a, b) in [
            ("Čsl. armády", "Československé armády"),
            ("Třída Čs. armády", "třída Československé armády"),
            ("Nám. Čsl. legií", "Náměstí Československých legií"),
            ("Darmstädter Str.", "Darmstädter Straße"),
            ("İSTİKLAL CADDE", "İstiklal Caddesi"),
            ("Çeçen Sokak", "Çeçen Sokağı"),
            ("ATATÜRK BULVAR", "Atatürk Bulvarı"),
            ("Süleyman Demirel Bulv", "Süleyman Demirel Bulvarı"),
            ("Cumhuriyet Meydan", "Cumhuriyet Meydanı"),
            ("SZÉCHENYI U.", "Széchenyi utca"),
            ("KÖRMENDI ÚT", "Körmendi út"),
            ("TISZAVASVARI UT", "Tiszavasvári út"),
            ("Ferenc krt.", "Ferenc körút"),
            ("Gyöngyösi stny.", "Gyöngyösi sétány"),
            ("Andrássy sgt.", "Andrássy sugárút"),
            ("Hauptstr.", "Hauptstrasse"),
            ("Nussdorferplatz", "Nußdorfer Platz"),
            ("Raabserstr.", "Raabser Straße"),
            ("Main Rd", "Main Road"),
            ("N Main St", "North Main Street"),
            ("S. Archer Avenue", "South Archer Avenue"),
            ("Av. Paulista", "Avenida Paulista"),
            ("R JOAQUIM NABUCO", "Rua Joaquim Nabuco"),
            ("BD DE L'EUROPE", "Boulevard de l'Europe"),
            ("Al. Jana Pawła II", "Aleja Jana Pawła II"),
            ("Dozsa György ut.", "Dózsa György út"),
            ("ул. Ларина", "улица Ларина"),
            ("ул. Коммунистическая", "Коммунистическая улица"),
            ("Каслинская Улица", "Каслинская улица"),
            ("пр-т Мира", "проспект Мира"),
            ("Московский пр-кт", "Московский проспект"),
            ("б-р Умберто Нобиле", "бульвар Умберто Нобиле"),
            ("вул. Космічна", "Космічна вулиця"),
            ("бульв. Миколи Міхновського", "бульвар Миколи Міхновського"),
            ("ул. \"Витоша\"", "улица „Витоша“"),
            ("Варшавское шоссе", "Варшавское ш."),
            ("вул. Павлова Академіка", "вулиця Академіка Павлова"),
            ("вул. Онікієнка Олега", "вулиця Олега Онікієнка"),
            ("Gustav-Ree-Anlage", "Gustav-Rée-Anlage"),
            ("ul. Tucholska", "Tucholska"),
            ("ulica Kościuszki", "Kościuszki"),
            // Phrases, and the same names word by word.
            ("N.W. 5th Street", "Northwest 5th Street"),
            ("NW 5th St", "N.W. 5th Street"),
            (
                "Av. Nossa Sra. de Lourdes",
                "Avenida Nossa Senhora de Lourdes",
            ),
            ("Av. Carrera 7", "Avenida Carrera 7"),
            ("SS 7", "Strada Statale 7"),
            ("V.le Rimembranze", "Viale Rimembranze"),
            ("RN 7", "Route Nationale 7"),
            // Number words.
            ("Rua Treze de Maio", "Rua 13 de Maio"),
            ("Rua Vinte e Três de Maio", "Rua 23 de Maio"),
            ("Via Ventitré Marzo", "Via 23 Marzo"),
            ("Av. 1° de Mayo", "Av. Primero De Mayo"),
            // German umlauts, and Latin letters written in ASCII.
            ("Kurfuerstendamm", "Kurfürstendamm"),
            ("Kurfurstendamm", "Kurfürstendamm"),
            ("Brückenstr.", "Brueckenstrasse"),
            ("Łódzka", "Lodzka"),
            ("Sørkedalsveien", "Sorkedalsveien"),
            ("Đure Đakovića", "Dure Dakovica"),
        ] {
            assert!(same_street(a, b), "{a} | {b}");
            assert!(same_street(b, a), "{b} | {a}");
        }
        for (a, b) in [
            ("Main St", "Main Ave"),
            ("Bergweg", "Bergstrasse"),
            ("Bahnhofstrasse", "Löwenstrasse"),
            // "st" is short for both, but these differ.
            ("Saint Street", "Street Street"),
            ("Main Street", "Main"),
            ("", ""),
            // `o` and `w` are both short for `oeste`, but these differ.
            ("O St", "W St"),
            ("N Main St", "S Main St"),
            ("Rua 13 de Maio", "Rua 14 de Maio"),
            ("Kurfürstendamm", "Kurfürstenstraße"),
            ("улица Ленина", "Ленина"),
            ("Main Street", "Street Main"),
            ("Садовая улица", "Садовый переулок"),
            ("улица Ленина", "улица Ленина Ленина"),
            ("Главная улица Малая", "Малая Главная Главная"),
        ] {
            assert!(!same_street(a, b), "{a} | {b}");
        }
    }

    #[test]
    fn test_ordinals() {
        assert!(same_street("37TH ST SW", "37 Street SW"));
        assert!(same_street("120th St", "120 Street"));
        assert!(same_street("23rd St NE", "23 Street NE"));
        assert!(same_street("1st St", "First Street"));
        assert!(same_street("N Fifth St", "North 5th Street"));
        assert!(!same_street("37th St SW", "38 Street SW"));
        assert!(!same_street("1st St", "Second Street"));
    }

    #[test]
    fn test_street_words() {
        assert_eq!(
            street_words("Nussdorferplatz 7").texts(),
            ["nussdorfer", "platz", "7"]
        );
        assert_eq!(street_words("Straße").texts(), ["strasse"]);
        assert_eq!(street_words("Weg").texts(), ["weg"]);
        assert_eq!(street_words("N.W. 5th St").texts(), ["n w", "5th", "st"]);
        assert_eq!(street_words("Łódzka").texts(), ["lodzka"]);
    }

    #[test]
    fn test_contains_street() {
        let text = street_words("Zürcherstr. 4, 8640 Rapperswil");
        assert!(contains_street(&text, &street_words("Zürcherstrasse")));
        assert!(!contains_street(&text, &street_words("Bahnhofstrasse")));
        let text = street_words("4850 W Lloyd Expy");
        assert!(contains_street(
            &text,
            &street_words("West Lloyd Expressway")
        ));
        assert!(!contains_street(&text, &street_words("")));
    }
}
