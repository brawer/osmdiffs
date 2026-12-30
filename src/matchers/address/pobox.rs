//! Post office boxes in a one-line address: `P.O. Box 26`, `BP 82`,
//! `CS 60169`, `Postfach 115`, `Private Bag X5890`, `Apartado 366`,
//! `Caixa Postal 15`, `Postboks 118`. See
//! [brawer/osmdiffs#1365](https://github.com/brawer/osmdiffs/issues/1365).
//!
//! `conflate` counts them for the run log and keeps them out of
//! `address.unparsed`. OSM puts the box of a feature in
//! [`contact:pobox`](https://wiki.openstreetmap.org/wiki/Key:contact:pobox),
//! as the bare number, which `make_edits` suggests.
//!
//! Some words only look like a box, and are counted apart
//! ([LookAlike]): `CP 41500` is the postcode (*código postal*) in
//! Mexico and Spain, `BOX 09` a shop stall in Brazil, and `Perumpilly
//! P.O` names the post office of a locality in India.

/// The kind of a [PostBox], by the word that the line writes for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// `P.O. Box 26`, `PO Box 12`, `Post Office Box 5`, `POB 70`,
    /// `ص.ب 600`, `私書箱 12`.
    PoBox,
    /// `Box 300`, without `P.O.`.
    Box,
    /// `Private Bag X5890`, `Private Mail Bag`, `PMB 36`.
    PrivateBag,
    /// `PMB 36` in the US and Canada: a private mailbox, rented at a
    /// shipping store, which the US Postal Service writes as a unit of
    /// the store's street address
    /// ([Publication 28](https://pe.usps.com/text/pub28/28c2_040.htm)).
    PrivateMailbox,
    /// `BP 82`, `B.P. 8229` (*boîte postale*), and `01 BP 232`, with a
    /// zone, in Côte d'Ivoire, Benin, Burkina Faso and Togo.
    Bp,
    /// `CS 60169` (*course spéciale*), in France.
    Cs,
    /// `Postfach 115`, `PF 1403`.
    Postfach,
    /// `Case postale 630`, `Casella postale 12`, `Casilla 45`, and `CP
    /// 123` in Switzerland and Italy.
    CasePostale,
    /// `Apartado 366`, `Apdo. 12`, `Apartado Postal 5`.
    Apartado,
    /// `Caixa Postal 15`, `CX.P. 13`.
    CaixaPostal,
    /// `Postboks 118`, in Norway and Denmark.
    Postboks,
    /// `Postbus 14069`, in the Netherlands and Belgium.
    Postbus,
    /// `PL 2231` (*postilokero*), in Finland.
    Postilokero,
    /// `skr. poczt. 322` (*skrytka pocztowa*), in Poland.
    Skrytka,
}

impl Kind {
    /// The name of the kind in the run log.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Kind::PoBox => "po_box",
            Kind::Box => "box",
            Kind::PrivateBag => "private_bag",
            Kind::PrivateMailbox => "private_mailbox",
            Kind::Bp => "bp",
            Kind::Cs => "cs",
            Kind::Postfach => "postfach",
            Kind::CasePostale => "case_postale",
            Kind::Apartado => "apartado",
            Kind::CaixaPostal => "caixa_postal",
            Kind::Postboks => "postboks",
            Kind::Postbus => "postbus",
            Kind::Postilokero => "postilokero",
            Kind::Skrytka => "skrytka",
        }
    }
}

/// A word that looks like a post box, but is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum LookAlike {
    /// `CP 41500`, `C.P. 10.300` outside Switzerland and Italy: mostly
    /// the postcode (*código postal*), and in Czechia the house number
    /// (*číslo popisné*).
    Postcode,
    /// `BOX 09` in Brazil, Portugal, Italy and Poland: a shop stall.
    Stall,
    /// `Perumpilly P.O`: the post office of a locality.
    PostOffice,
}

impl LookAlike {
    /// The name of the look-alike in the run log.
    pub(crate) fn name(self) -> &'static str {
        match self {
            LookAlike::Postcode => "cp_postcode",
            LookAlike::Stall => "box_stall",
            LookAlike::PostOffice => "post_office",
        }
    }
}

/// A post office box found in a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PostBox<'a> {
    /// All of the box in the line: `P.O. Box 26`, `BP 82`, `Postfach`.
    pub(crate) text: &'a str,
    pub(crate) kind: Kind,
    /// The box's number, as written: `26`, `X5890`, `AN 5256`. `None`
    /// for `Postfach` or `Private Bag` alone.
    pub(crate) number: Option<&'a str>,
    /// The two-digit zone before a `BP` in [ZONE_COUNTRIES]: `01` in
    /// `01 BP 232 Abidjan 01`, which names the post office that holds
    /// the box. The box number alone is only unique in its zone.
    pub(crate) zone: Option<&'a str>,
}

/// Countries that write a two-digit zone before `BP`, the post office
/// of the box, as in `01 BP 232 Abidjan 01` or `03 BP 1000 Cotonou`.
const ZONE_COUNTRIES: &[&str] = &["BF", "BJ", "CI", "TG"];

/// Countries whose `PMB` is a [Kind::PrivateMailbox]: the US, its
/// territories, and Canada. Elsewhere, as in Nigeria and Ghana, `PMB`
/// is a *Private Mail Bag*.
const MAILBOX_COUNTRIES: &[&str] = &["US", "CA", "PR", "VI", "GU", "AS", "MP", "UM"];

/// What [post_boxes] finds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Found<'a> {
    Box(PostBox<'a>),
    LookAlike(LookAlike),
}

/// A word of the line, as a byte range, and in lowercase without dots
/// and without a trailing `:` or `#`.
#[derive(Debug)]
struct Word<'a> {
    start: usize,
    end: usize,
    text: &'a str,
    norm: String,
}

/// Characters that end a word in addition to whitespace.
fn is_separator(c: char) -> bool {
    matches!(c, ',' | ';' | '(' | ')' | '[' | ']' | '|' | '/' | '–' | '—')
}

/// The words of `line`, split at whitespace and [is_separator]. Words
/// that are only punctuation, as the dots in `P . O . Box`, are left
/// out.
fn words(line: &str) -> Vec<Word<'_>> {
    let mut out = Vec::new();
    let mut start = None;
    let mut push = |s: usize, e: usize| {
        let text = &line[s..e];
        let norm: String = text
            .trim_end_matches([':', '#', '.', '-'])
            .chars()
            .filter(|c| *c != '.')
            .flat_map(char::to_lowercase)
            .collect();
        if !norm.is_empty() {
            out.push(Word {
                start: s,
                end: e,
                text,
                norm,
            });
        }
    };
    for (i, c) in line.char_indices() {
        if c.is_whitespace() || is_separator(c) {
            if let Some(s) = start.take() {
                push(s, i);
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(s) = start {
        push(s, line.len());
    }
    out
}

/// Words before a box number that say it is a number: `No.`, `Nr.`,
/// `#`. Lowercase, without dots.
const NUMBER_WORDS: &[&str] = &["n", "no", "nº", "n°", "nr", "num", "number"];

/// Words that a box number may be glued to: `BP126`, `CS60169`,
/// `P.O.Box12`, `Box190`, `PF1403`, `CP3861`, `PMB36`.
const GLUED: &[&str] = &[
    "pobox", "box", "bp", "cs", "pf", "cp", "pmb", "pl", "cxp", "ap",
];

/// Whether `s` is a box number: digits, maybe with letters, `-` or
/// `/`, as in `26`, `X5890`, `10-1045`, `175R`, but with at most two
/// letters before the digits, unlike `Box190`.
fn is_number(s: &str) -> bool {
    let s = s.trim_end_matches(['.', ',', ':']);
    s.chars().take_while(|c| c.is_alphabetic()).count() <= 2
        && s.chars().any(|c| c.is_ascii_digit())
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '/' | '.'))
}

/// Whether `s` is the short letter code before a box number, as `AN`
/// in Ghana's `P.O. Box AN 5256`: one to three capitals.
fn is_letter_code(s: &str) -> bool {
    (1..=3).contains(&s.chars().count()) && s.chars().all(|c| c.is_ascii_uppercase())
}

struct Parser<'l, 'w> {
    line: &'l str,
    words: &'w [Word<'l>],
}

impl<'l> Parser<'l, '_> {
    fn norm(&self, k: usize) -> &str {
        self.words.get(k).map_or("", |w| w.norm.as_str())
    }

    /// Whether words `from..from + seq.len()` are `seq`.
    fn is_seq(&self, from: usize, seq: &[&str]) -> bool {
        seq.iter()
            .enumerate()
            .all(|(j, s)| self.norm(from + j) == *s)
    }

    /// Whether word `k` follows word `k - 1` within the same part of the
    /// line, apart only by whitespace, dots or a `#`, as in `P . O`.
    fn same_part(&self, k: usize) -> bool {
        let (Some(prev), Some(next)) = (self.words.get(k.wrapping_sub(1)), self.words.get(k))
        else {
            return false;
        };
        self.line[prev.end..next.start]
            .chars()
            .all(|c| c.is_whitespace() || matches!(c, '#' | '.'))
    }

    /// The box number from word `k` on: the byte range of the number,
    /// and the index of its last word. `AN 5256` in Ghana; `No. 12`.
    fn number_at(&self, mut k: usize) -> Option<(usize, usize, usize)> {
        if k < self.words.len() && !self.same_part(k) {
            return None;
        }
        if NUMBER_WORDS.contains(&self.norm(k)) && self.words.get(k + 1).is_some() {
            k += 1;
        }
        let w = self.words.get(k)?;
        // `#12`.
        let text = w.text.trim_start_matches('#');
        if is_number(text) {
            let start = w.end - text.len();
            let end = start + text.trim_end_matches(['.', ',', ':']).len();
            return Some((start, end, k));
        }
        if is_letter_code(w.text)
            && let Some(n) = self.words.get(k + 1)
            && self.same_part(k + 1)
            && n.text.chars().next().is_some_and(|c| c.is_ascii_digit())
            && is_number(n.text)
        {
            let end = n.start + n.text.trim_end_matches(['.', ',', ':']).len();
            return Some((w.start, end, k + 1));
        }
        None
    }

    /// The byte range of the two-digit zone right before the `BP` at
    /// word `i`, as `01` in `01 BP 232`, if `code` is one of
    /// [ZONE_COUNTRIES].
    fn zone_before(&self, i: usize, code: &str) -> Option<(usize, usize)> {
        if !ZONE_COUNTRIES.contains(&code) || i == 0 {
            return None;
        }
        let w = &self.words[i - 1];
        let between = &self.line[w.end..self.words[i].start];
        (w.text.len() == 2
            && w.text.bytes().all(|b| b.is_ascii_digit())
            && !between.is_empty()
            && between.chars().all(char::is_whitespace))
        .then_some((w.start, w.end))
    }

    /// The box word at word `i`, and how many words it has. `None` if
    /// word `i` starts none.
    fn box_word(&self, i: usize) -> Option<(Word2, usize)> {
        let n = self.norm(i);
        let w = &self.words[i];
        let seqs: &[(&[&str], Word2)] = &[
            (&["post", "office", "box"], Word2::Kind(Kind::PoBox)),
            (&["p", "o", "box"], Word2::Kind(Kind::PoBox)),
            (&["po", "box"], Word2::Kind(Kind::PoBox)),
            (&["post", "box"], Word2::Kind(Kind::PoBox)),
            (&["private", "mail", "bag"], Word2::Kind(Kind::PrivateBag)),
            (&["private", "bag"], Word2::Kind(Kind::PrivateBag)),
            (&["case", "postale"], Word2::Kind(Kind::CasePostale)),
            (&["casella", "postale"], Word2::Kind(Kind::CasePostale)),
            (
                &["casilla", "de", "correos"],
                Word2::Kind(Kind::CasePostale),
            ),
            (&["casilla", "de", "correo"], Word2::Kind(Kind::CasePostale)),
            (&["apartado", "de", "correos"], Word2::Kind(Kind::Apartado)),
            (&["apartado", "postal"], Word2::Kind(Kind::Apartado)),
            (&["caixa", "postal"], Word2::Kind(Kind::CaixaPostal)),
            (&["caixa", "posta"], Word2::Kind(Kind::CaixaPostal)),
            (&["cx", "postal"], Word2::Kind(Kind::CaixaPostal)),
            (&["cx", "p"], Word2::Kind(Kind::CaixaPostal)),
            (&["skr", "poczt"], Word2::Kind(Kind::Skrytka)),
            (&["skrytka", "pocztowa"], Word2::Kind(Kind::Skrytka)),
            (&["ص", "ب"], Word2::Kind(Kind::PoBox)),
        ];
        for (seq, word) in seqs {
            if self.is_seq(i, seq) && (1..seq.len()).all(|j| self.same_part(i + j)) {
                return Some((*word, seq.len()));
            }
        }
        let word = match n {
            "pobox" | "ص‌ب" | "صب" | "私書箱" => Word2::Kind(Kind::PoBox),
            // Not `Pob.` alone, *Población* in the Philippines.
            "pob" => Word2::NeedsNumber(Kind::PoBox),
            "box" => Word2::Box,
            "pmb" => Word2::Pmb,
            "bp" => Word2::NeedsNumber(Kind::Bp),
            "cs" => Word2::Cs,
            "postfach" => Word2::Kind(Kind::Postfach),
            "pf" => Word2::Pf,
            "casilla" => Word2::NeedsNumber(Kind::CasePostale),
            "cp" => Word2::Cp,
            "apartado" | "apdo" => Word2::NeedsNumber(Kind::Apartado),
            "ap" => Word2::Ap,
            "cxp" => Word2::NeedsNumber(Kind::CaixaPostal),
            "postboks" => Word2::Kind(Kind::Postboks),
            "postbus" => Word2::Kind(Kind::Postbus),
            "postilokero" => Word2::Kind(Kind::Postilokero),
            "pl" => Word2::Pl,
            // `P.O`, `P. O.` in capitals, but not Spanish `Po.` for
            // *Paseo*, nor `PO`, the province of Prato or the river.
            "po" if w.text.starts_with("P.O") => Word2::Po,
            "p" if w.text.starts_with("P.") && self.norm(i + 1) == "o" => {
                return self
                    .words
                    .get(i + 1)
                    .filter(|o| o.text.starts_with('O') && self.same_part(i + 1))
                    .map(|_| (Word2::Po, 2));
            }
            _ => return None,
        };
        Some((word, 1))
    }
}

/// What a box word says, before the country and the number are known.
#[derive(Clone, Copy, Debug)]
enum Word2 {
    /// A box, with or without a number.
    Kind(Kind),
    /// A box only with a number: `BP 82`, but not the brand `BP`.
    NeedsNumber(Kind),
    /// `Box`: a box with a number, but a stall in Brazil and Portugal.
    Box,
    /// `CS`: a box with five digits.
    Cs,
    /// `PF`: a Postfach with a number, in Germany, Austria and
    /// Switzerland.
    Pf,
    /// `CP`: a box with a number in Switzerland and Italy, else a
    /// postcode.
    Cp,
    /// `PL`: a box with a number in Finland.
    Pl,
    /// `P.O`: a box before a number, else a post office.
    Po,
    /// `AP.149`: an *apartado* with a number in Portugal, else mostly
    /// an apartment.
    Ap,
    /// `PMB`: a private mailbox in the US and Canada, else a private
    /// mail bag.
    Pmb,
}

/// The post office boxes in `line`, and the words that only look like
/// one. `country` gives the ISO 3166-1 code of the feature's country;
/// it is only called if the line has a box word.
pub(crate) fn post_boxes<'a>(line: &'a str, country: impl FnOnce() -> String) -> Vec<Found<'a>> {
    if !may_have_box(line) {
        return Vec::new();
    }
    let words = words(line);
    let parser = Parser {
        line,
        words: &words,
    };
    let mut country = Some(country);
    let mut code = String::new();
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let (word, len, glued) = match parser.box_word(i) {
            Some((word, len)) => (word, len, None),
            None => match glued_number(&words[i]) {
                Some((prefix, at)) => {
                    let one = Parser {
                        line: prefix,
                        words: &[Word {
                            start: 0,
                            end: prefix.len(),
                            text: prefix,
                            norm: prefix
                                .chars()
                                .filter(|c| *c != '.')
                                .collect::<String>()
                                .to_lowercase(),
                        }],
                    };
                    match one.box_word(0) {
                        Some((word, 1)) => (word, 1, Some(at)),
                        _ => {
                            i += 1;
                            continue;
                        }
                    }
                }
                None => {
                    i += 1;
                    continue;
                }
            },
        };
        if let Some(f) = country.take() {
            code = f().to_ascii_uppercase();
        }
        let start = words[i].start;
        let last_word = i + len - 1;
        let number = match glued {
            Some(at) => {
                let w = &words[i];
                let end = w.start + w.text.trim_end_matches(['.', ',', ':']).len();
                Some((w.start + at, end, i))
            }
            None => parser.number_at(i + len),
        };
        let digits = |n: Option<(usize, usize, usize)>| n.map(|(s, e, _)| &line[s..e]);
        let kind = match word {
            Word2::Kind(kind) => Ok(kind),
            Word2::Pmb if MAILBOX_COUNTRIES.contains(&code.as_str()) => Ok(Kind::PrivateMailbox),
            Word2::Pmb => Ok(Kind::PrivateBag),
            // `BP 82`, but not the brand's `BP A15`.
            Word2::NeedsNumber(kind)
                if digits(number).is_some_and(|d| d.starts_with(|c: char| c.is_ascii_digit())) =>
            {
                Ok(kind)
            }
            Word2::Box if number.is_some() => match code.as_str() {
                "BR" | "IT" | "PL" | "PT" => Err(LookAlike::Stall),
                _ => Ok(Kind::Box),
            },
            Word2::Cs
                if digits(number)
                    .is_some_and(|d| d.len() == 5 && d.bytes().all(|b| b.is_ascii_digit())) =>
            {
                Ok(Kind::Cs)
            }
            Word2::Pf if number.is_some() && matches!(code.as_str(), "DE" | "AT" | "CH" | "LI") => {
                Ok(Kind::Postfach)
            }
            Word2::Cp if number.is_some() => match code.as_str() {
                "CH" | "IT" | "LI" | "SM" | "VA" => Ok(Kind::CasePostale),
                // Not `CP4` in India, a block or plot.
                _ if glued.is_none() => Err(LookAlike::Postcode),
                _ => {
                    i += 1;
                    continue;
                }
            },
            Word2::Pl if number.is_some() && code == "FI" => Ok(Kind::Postilokero),
            Word2::Ap
                if code == "PT"
                    && digits(number).is_some_and(|d| d.bytes().all(|b| b.is_ascii_digit())) =>
            {
                Ok(Kind::Apartado)
            }
            Word2::Po if number.is_some() => Ok(Kind::PoBox),
            // `Perumpilly P.O`, at the end of a part.
            Word2::Po
                if i > 0
                    && parser.same_part(i)
                    && (last_word + 1 >= words.len() || !parser.same_part(last_word + 1)) =>
            {
                Err(LookAlike::PostOffice)
            }
            _ => {
                i += 1;
                continue;
            }
        };
        match kind {
            Ok(kind) => {
                let end = number.map_or(
                    words[last_word].start + words[last_word].norm_end(),
                    |(_, e, _)| e,
                );
                let zone = (kind == Kind::Bp && number.is_some())
                    .then(|| parser.zone_before(i, &code))
                    .flatten();
                let start = zone.map_or(start, |(s, _)| s);
                out.push(Found::Box(PostBox {
                    text: &line[start..end],
                    kind,
                    number: digits(number),
                    zone: zone.map(|(s, e)| &line[s..e]),
                }));
            }
            Err(look_alike) => out.push(Found::LookAlike(look_alike)),
        }
        i = number.map_or(last_word, |(_, _, k)| k) + 1;
    }
    out
}

/// Parts of the words of [Parser::box_word] and [GLUED], in
/// lowercase: a line without any of them has no box.
const NEEDLES: &[&str] = &[
    "ap",
    "apartado",
    "apdo",
    "b.p",
    "bag",
    "box",
    "bp",
    "c.p",
    "caixa",
    "case",
    "casella",
    "casilla",
    "cp",
    "cs",
    "cx",
    "p.",
    "pf",
    "pl",
    "pmb",
    "po",
    "skr",
    "ص",
    "私書箱",
];

/// Whether `line` has any of [NEEDLES], a cheap test before splitting
/// it into words, since most lines have no box.
fn may_have_box(line: &str) -> bool {
    let lower = line.to_lowercase();
    NEEDLES.iter().any(|n| lower.contains(n))
}

impl Word<'_> {
    /// The length of the word without the punctuation that may follow
    /// it: `Postfach` for `Postfach,` or `Postfach:`.
    fn norm_end(&self) -> usize {
        self.text.trim_end_matches([':', '#', '.', ',']).len()
    }
}

/// A word with a box number glued to its end, as `BP126`, `CS60169`,
/// `P.O.Box12` or `Box190`: the word before the number, and the byte
/// offset of the number in the word.
fn glued_number<'a>(w: &Word<'a>) -> Option<(&'a str, usize)> {
    let at = w.text.find(|c: char| c.is_ascii_digit())?;
    let prefix = &w.text[..at];
    let norm: String = prefix
        .chars()
        .filter(|c| *c != '.')
        .flat_map(char::to_lowercase)
        .collect();
    (GLUED.contains(&norm.as_str()) && is_number(&w.text[at..])).then_some((prefix, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxes(line: &str, country: &str) -> Vec<(Kind, Option<String>, String)> {
        post_boxes(line, || country.to_string())
            .into_iter()
            .filter_map(|f| match f {
                Found::Box(b) => Some((b.kind, b.number.map(str::to_string), b.text.to_string())),
                Found::LookAlike(_) => None,
            })
            .collect()
    }

    fn one(line: &str, country: &str) -> Option<(Kind, Option<String>, String)> {
        let mut found = boxes(line, country);
        assert!(found.len() <= 1, "{line}: {found:?}");
        found.pop()
    }

    fn look_alikes(line: &str, country: &str) -> Vec<LookAlike> {
        post_boxes(line, || country.to_string())
            .into_iter()
            .filter_map(|f| match f {
                Found::LookAlike(l) => Some(l),
                Found::Box(_) => None,
            })
            .collect()
    }

    fn check(line: &str, country: &str, kind: Kind, number: Option<&str>, text: &str) {
        assert_eq!(
            one(line, country),
            Some((kind, number.map(str::to_string), text.to_string())),
            "{line}"
        );
    }

    #[test]
    fn test_english() {
        use Kind::*;
        check("P.O. Box 26", "CA", PoBox, Some("26"), "P.O. Box 26");
        check(
            "P. O. Box 274, Bolgatanga",
            "GH",
            PoBox,
            Some("274"),
            "P. O. Box 274",
        );
        check(
            "P . O . Box OF 594, Ofankor",
            "GH",
            PoBox,
            Some("OF 594"),
            "P . O . Box OF 594",
        );
        check(
            "PO Box 1234, Pretoria 0001",
            "ZA",
            PoBox,
            Some("1234"),
            "PO Box 1234",
        );
        check(
            "P.O.Box 38, Bolgatanga",
            "GH",
            PoBox,
            Some("38"),
            "P.O.Box 38",
        );
        check(
            "PO BOX 642, Coweta, OK 74429",
            "US",
            PoBox,
            Some("642"),
            "PO BOX 642",
        );
        check(
            "Post Office Box 63 Dormaa Ahenkro",
            "GH",
            PoBox,
            Some("63"),
            "Post Office Box 63",
        );
        check(
            "P.O. Box KS 14556, Kumasi",
            "GH",
            PoBox,
            Some("KS 14556"),
            "P.O. Box KS 14556",
        );
        check(
            "Clara Town, Bushrod island PO Box 10-1045",
            "LR",
            PoBox,
            Some("10-1045"),
            "PO Box 10-1045",
        );
        // Rare enough to count as `Box`.
        check("PO Box190", "AU", Box, Some("190"), "Box190");
        check("Pob. 70", "US", PoBox, Some("70"), "Pob. 70");
        check(
            "P.O. Box 526 (mail)",
            "US",
            PoBox,
            Some("526"),
            "P.O. Box 526",
        );
        check(
            "North Industrial Area P. O. AN 5256 Accra North",
            "GH",
            PoBox,
            Some("AN 5256"),
            "P. O. AN 5256",
        );
        check("Box 300", "CA", Box, Some("300"), "Box 300");
        check("Box 404, 331 24 Värnamo", "SE", Box, Some("404"), "Box 404");
        check("Box #12", "US", Box, Some("12"), "Box #12");
        check(
            "Post Box 163, Obuasi",
            "GH",
            PoBox,
            Some("163"),
            "Post Box 163",
        );
        check(
            "TWEE RIVIEREN, PRIVATE BAG X5890, UPINGTON",
            "ZA",
            PrivateBag,
            Some("X5890"),
            "PRIVATE BAG X5890",
        );
        check(
            "Private Mail Bag, TUC, Accra",
            "GH",
            PrivateBag,
            None,
            "Private Mail Bag",
        );
        check("KA PMB 36 KIA", "GH", PrivateBag, Some("36"), "PMB 36");
        check(
            "123 Main St PMB 36",
            "US",
            PrivateMailbox,
            Some("36"),
            "PMB 36",
        );
        check(
            "PMB 263 UU-1 C/39",
            "PR",
            PrivateMailbox,
            Some("263"),
            "PMB 263",
        );
        check("PMB456", "CA", PrivateMailbox, Some("456"), "PMB456");
        check("ص.ب 600", "AE", PoBox, Some("600"), "ص.ب 600");
    }

    #[test]
    fn test_other_languages() {
        use Kind::*;
        check("PLACE MARSAN B.P.82", "FR", Bp, Some("82"), "B.P.82");
        check(
            "RUE DES BALLETIERES BP 8229",
            "FR",
            Bp,
            Some("8229"),
            "BP 8229",
        );
        check(
            "Km 12 Route D Amizmiz, BP2470 MARRAKECH",
            "MA",
            Bp,
            Some("2470"),
            "BP2470",
        );
        check("01 BP 232 Abidjan 01", "CI", Bp, Some("232"), "01 BP 232");
        check(
            "Lot 12, 03 BP 1000 Cotonou",
            "BJ",
            Bp,
            Some("1000"),
            "03 BP 1000",
        );
        check(
            "Rue 12.34, 01 BP1945 Lomé 01",
            "TG",
            Bp,
            Some("1945"),
            "01 BP1945",
        );
        // No zone in France, where a house number may come before.
        check("12 BP 82, Lyon", "FR", Bp, Some("82"), "BP 82");
        // Nor after a comma.
        check("Abidjan 01, BP 232", "CI", Bp, Some("232"), "BP 232");
        check("Le Mas, CS60169", "FR", Cs, Some("60169"), "CS60169");
        check("ZI Nord CS 41037", "FR", Cs, Some("41037"), "CS 41037");
        check(
            "ERLENSTRASSE 4 POSTFACH 115",
            "CH",
            Postfach,
            Some("115"),
            "POSTFACH 115",
        );
        check(
            "VIA SURSILVANA 4/ Postfach 43",
            "CH",
            Postfach,
            Some("43"),
            "Postfach 43",
        );
        check(
            "BADENERSTRASSE 330 POSTFACH",
            "CH",
            Postfach,
            None,
            "POSTFACH",
        );
        check(
            "Postfach: 1403, 8001 Zürich",
            "CH",
            Postfach,
            Some("1403"),
            "Postfach: 1403",
        );
        check(
            "PF 1403, 8001 Zürich",
            "CH",
            Postfach,
            Some("1403"),
            "PF 1403",
        );
        check(
            "Case postale 630",
            "CH",
            CasePostale,
            Some("630"),
            "Case postale 630",
        );
        check(
            "VIA DELTA 11 CASELLA POSTALE",
            "CH",
            CasePostale,
            None,
            "CASELLA POSTALE",
        );
        check(
            "Via Roma 1, CP 123",
            "IT",
            CasePostale,
            Some("123"),
            "CP 123",
        );
        check(
            "Casilla 45, Santiago",
            "CL",
            CasePostale,
            Some("45"),
            "Casilla 45",
        );
        check(
            "Ctra. Cales de Mallorca (Apartado 366)",
            "ES",
            Apartado,
            Some("366"),
            "Apartado 366",
        );
        check("Apdo. 12", "CR", Apartado, Some("12"), "Apdo. 12");
        // `AP.` for *apartado*, only in Portugal.
        check(
            "AV.ESTREMADURA ESPANHOLA - AP.149",
            "PT",
            Apartado,
            Some("149"),
            "AP.149",
        );
        check(
            "SITIO DOS SALGADOS AP. 426",
            "PT",
            Apartado,
            Some("426"),
            "AP. 426",
        );
        check(
            "R. da Calçada, Lugar de Mariz Ap591",
            "PT",
            Apartado,
            Some("591"),
            "Ap591",
        );
        check(
            "Apartado Postal 5",
            "MX",
            Apartado,
            Some("5"),
            "Apartado Postal 5",
        );
        check(
            "Caixa Postal 1107",
            "BR",
            CaixaPostal,
            Some("1107"),
            "Caixa Postal 1107",
        );
        check(
            "Caixa Posta n.º 15",
            "PT",
            CaixaPostal,
            Some("15"),
            "Caixa Posta n.º 15",
        );
        check(
            "Postboks 118 Straume",
            "NO",
            Postboks,
            Some("118"),
            "Postboks 118",
        );
        check(
            "Postbus 30007 9400 RA Assen",
            "NL",
            Postbus,
            Some("30007"),
            "Postbus 30007",
        );
        check(
            "PL 2231, 00101 Helsinki",
            "FI",
            Postilokero,
            Some("2231"),
            "PL 2231",
        );
        check(
            "skr. poczt. 322",
            "PL",
            Skrytka,
            Some("322"),
            "skr. poczt. 322",
        );
    }

    #[test]
    fn test_zone() {
        let zone =
            |line: &str, country: &str| match post_boxes(line, || country.to_string()).as_slice() {
                [Found::Box(b)] => b.zone.map(str::to_string),
                other => panic!("{line}: {other:?}"),
            };
        assert_eq!(zone("01 BP 232 Abidjan 01", "CI").as_deref(), Some("01"));
        assert_eq!(zone("08 B.P. 2032 Abidjan 08", "CI").as_deref(), Some("08"));
        assert_eq!(
            zone("01 BP 6000 Ouagadougou 01", "BF").as_deref(),
            Some("01")
        );
        assert_eq!(zone("BP 232 Abidjan", "CI"), None);
        assert_eq!(zone("12 BP 82", "FR"), None);
        assert_eq!(zone("12 BP 82", "SN"), None);
        // A house number of three digits is no zone.
        assert_eq!(zone("123 BP 82", "CI"), None);
    }

    #[test]
    fn test_none() {
        for (line, country) in [
            ("Bahnhofstrasse 1", "CH"),
            ("TKA BP Hägendorf", "CH"),
            ("BP Klosters", "CH"),
            ("Box Hill Central, 1 Main St", "AU"),
            ("Po. de la Castellana 12", "ES"),
            ("Paseo del Prado 8", "ES"),
            ("HFJP+PF3 International Finalcial Hub", "IN"),
            ("PL 1ERE ARMEE FR RHIN DANUBE", "FR"),
            ("Pl 1Ere Armee Du Rhin Et Danube", "FR"),
            ("RUE PIERRE MENDES FRANCE BOE CEDEX", "FR"),
            ("Centra, Togher Cross, Cork, T12 CX39", "IE"),
            ("CS 123", "FR"),
            ("PF 1403", "IN"),
            ("Área de Serviço BP A15 Km 23, 4 - Boiças", "PT"),
            ("S.P.26 VIA VALLE PO", "IT"),
            ("Via Livorno, 59013 Montemurlo PO", "IT"),
            ("BRGY POB ZONE II STA TERESITA", "PH"),
            ("Pob. East National Road Calasiao Pangasinan", "PH"),
            (
                "Upper Ground Floor ShopNo 8 CrystalCityCenter CP4 2RatanKhand",
                "IN",
            ),
            ("Postfachanlage", "CH"),
            // An apartment outside Portugal.
            ("Rua Augusta 12, AP 31", "BR"),
            ("Calle Mayor 5, Ap. 3", "ES"),
            ("Rua Augusta 12, AP. B", "PT"),
        ] {
            assert_eq!(boxes(line, country), [], "{line}");
            assert_eq!(look_alikes(line, country), [], "{line}");
        }
    }

    #[test]
    fn test_look_alikes() {
        use LookAlike::*;
        assert_eq!(
            look_alikes("Autovía A-92 Km 8, 8 C.P 41500", "ES"),
            [Postcode]
        );
        assert_eq!(
            look_alikes("Av. Insurgentes Sur 1, CP 03100", "MX"),
            [Postcode]
        );
        assert_eq!(
            look_alikes("LOTISSEMENT CHACHOUA - CP 92252 CENTRE", "MA"),
            [Postcode]
        );
        assert_eq!(
            look_alikes("RUA CENTRO COMERCIAL DE XINGO S/N, BOX 09/10", "BR"),
            [Stall]
        );
        assert_eq!(look_alikes("Hall Box 07 Br 235 Km 11", "BR"), [Stall]);
        assert_eq!(look_alikes("C.C. LE SERRE (box 10)", "IT"), [Stall]);
        assert_eq!(
            look_alikes("Near Bus Stand, Perumpilly P.O", "IN"),
            [PostOffice]
        );
        assert_eq!(look_alikes("Thumboor P.O, Thrissur", "IN"), [PostOffice]);
        assert_eq!(boxes("Thumboor P.O, Thrissur", "IN"), []);
    }

    #[test]
    fn test_several() {
        assert_eq!(
            boxes("Z.I.sud BP 107 MONTELIMAR Cedex, CS 30667", "FR")
                .into_iter()
                .map(|(k, n, _)| (k, n.unwrap_or_default()))
                .collect::<Vec<_>>(),
            [
                (Kind::Bp, "107".to_string()),
                (Kind::Cs, "30667".to_string())
            ]
        );
    }

    #[test]
    fn test_country_only_when_needed() {
        let mut called = false;
        assert_eq!(
            post_boxes("Bahnhofstrasse 1", || {
                called = true;
                "CH".to_string()
            }),
            []
        );
        assert!(!called);
    }
}
