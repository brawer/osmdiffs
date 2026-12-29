//! Addresses in Brazil and Portugal whose street the general rules
//! don't find as written: without the prepositions that OSM keeps (`R
//! IGREJA` for `Rua da Igreja`), with abbreviated saints and titles
//! (`LG N SRA GRAÇA`), in an old spelling (`REGIS BITENCOURT`), with the
//! type twice (`Rua R BELO HORIZONTE`) or not at all (`MARIZA DE SOUZA
//! MENDES 31`), with text after the number (`Avenida Presidente
//! Kennedy, 3010 Campo da Aviação`), or without a number (`Rua Capitão
//! Afonso Pala`). See "Brazil and Portugal" in
//! `docs/notes/2026-12-11-address-formats.md`.

use crate::matchers::street::{StreetWords, match_key, same_words, street_key};

/// Words that start a street's name, by the type they stand for, as
/// [match_key] folds them. Only whole types and the abbreviations that
/// AllThePlaces uses in the two countries. `BR` is a *bairro* for the
/// Portuguese post office, but a federal road in Brazil; see
/// [street_type].
const STREET_TYPES: &[(&str, &str)] = &[
    ("al", "alameda"),
    ("alameda", "alameda"),
    ("av", "avenida"),
    ("ava", "avenida"),
    ("ave", "avenida"),
    ("avenida", "avenida"),
    ("azinhaga", "azinhaga"),
    ("bairro", "bairro"),
    ("bc", "beco"),
    ("beco", "beco"),
    ("br", "bairro"),
    ("calc", "calcada"),
    ("calcada", "calcada"),
    ("cam", "caminho"),
    ("caminho", "caminho"),
    ("cc", "calcada"),
    ("es", "estrada"),
    ("est", "estrada"),
    ("estr", "estrada"),
    ("estrada", "estrada"),
    ("ladeira", "ladeira"),
    ("largo", "largo"),
    ("lg", "largo"),
    ("lgo", "largo"),
    ("lugar", "lugar"),
    ("pc", "praca"),
    ("pca", "praca"),
    ("pct", "praceta"),
    ("pcta", "praceta"),
    ("praca", "praca"),
    ("praceta", "praceta"),
    ("r", "rua"),
    ("rdv", "rodovia"),
    ("rod", "rodovia"),
    ("rodovia", "rodovia"),
    ("rot", "rotunda"),
    ("rotunda", "rotunda"),
    ("ru", "rua"),
    ("rua", "rua"),
    ("tr", "travessa"),
    ("trav", "travessa"),
    ("travessa", "travessa"),
    ("tv", "travessa"),
    ("urb", "urbanizacao"),
    ("urbanizacao", "urbanizacao"),
    ("via", "via"),
    ("viela", "viela"),
];

/// Types that Brazilian spiders put before a street that has its type
/// already: `Rua R BELO HORIZONTE`, `AV AVENIDA JABAQUARA`.
const REPEATED_TYPES: &[&str] = &[
    "alameda", "avenida", "estrada", "largo", "praca", "rodovia", "rua", "travessa",
];

/// Prepositions, with their articles, that addresses leave out or add,
/// and `e` (*and*).
const PARTICLES: &[&str] = &["da", "das", "de", "do", "dos", "e"];

/// Titles that addresses leave out or add, and their abbreviations.
const TITLES: &[&str] = &[
    "almirante",
    "alm",
    "brigadeiro",
    "brig",
    "capitao",
    "cap",
    "comandante",
    "cmdt",
    "cdt",
    "comendador",
    "com",
    "conego",
    "conselheiro",
    "cons",
    "coronel",
    "cel",
    "deputado",
    "dep",
    "desembargador",
    "des",
    "dom",
    "dona",
    "doutor",
    "doutora",
    "dr",
    "dra",
    "dro",
    "engenheiro",
    "eng",
    "engo",
    "general",
    "gal",
    "gen",
    "governador",
    "gov",
    "major",
    "maj",
    "marechal",
    "mal",
    "monsenhor",
    "mons",
    "padre",
    "pe",
    "prefeito",
    "pref",
    "presidente",
    "pres",
    "professor",
    "prof",
    "professora",
    "profa",
    "senador",
    "sen",
    "tenente",
    "ten",
    "vereador",
    "ver",
];

/// Words that start something other than the street or its number:
/// `Rua dos Lagoeiros Lote 10`, `AV ROBERTO KENNEDY BLOCO B`.
const DETAIL_WORDS: &[&str] = &[
    "anexo", "apartado", "bl", "bloco", "box", "ed", "edf", "edif", "edificio", "km", "kms", "lj",
    "loja", "lojas", "lote", "lotes", "lt", "qd", "quadra", "sala",
];

/// Signs of a house number: `Nº 5`, `N. 71`, `nº65`, `n7`, `nª485`.
const NUMBER_SIGNS: &[&str] = &["n", "na", "no", "nr", "num", "numero"];

/// Words before the number of a road, as in `Estrada Nacional 125`:
/// that number is no house number.
const ROAD_WORDS: &[&str] = &["nacional", "regional", "municipal"];

/// The type that `word` stands for at the start of a street, if any.
/// `next` is the word after it: `BR 101` is a road, and so is `ES 010`.
fn street_type(word: &str, next: Option<&String>) -> Option<&'static str> {
    if matches!(word, "br" | "es")
        && next.is_none_or(|n| n.starts_with(|c: char| c.is_ascii_digit()))
    {
        return None;
    }
    STREET_TYPES
        .iter()
        .find(|(w, _)| *w == word)
        .map(|(_, kind)| *kind)
}

/// The folded words of `s`: `1º` and `1.º` give `1`.
fn folded(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in match_key(s).split(' ').filter(|w| !w.is_empty()) {
        // `1.º de Maio`, whose sign is a word of its own.
        if matches!(word, "o" | "a")
            && out
                .last()
                .is_some_and(|w| w.bytes().all(|b| b.is_ascii_digit()))
        {
            continue;
        }
        let digits = word.trim_end_matches(['o', 'a']);
        if !digits.is_empty()
            && digits.len() + 1 == word.len()
            && digits.bytes().all(|b| b.is_ascii_digit())
        {
            out.push(digits.to_string());
        } else {
            out.push(word.to_string());
        }
    }
    out
}

/// A street name in Brazil or Portugal, taken apart for comparing.
#[derive(Clone, Debug)]
pub(crate) struct PortugueseName {
    /// The type, spelled out: `rua`. `None` if the name has none.
    kind: Option<&'static str>,
    /// The rest with saints alike, but with its [PARTICLES].
    whole: String,
    /// [Self::whole] without [PARTICLES].
    name: String,
    /// [Self::name] without [TITLES] and spelled as [simple_spelling]
    /// does, or empty if too little is left to tell streets apart.
    simple: String,
}

impl PortugueseName {
    /// `street` taken apart: `R N SRA GRAÇA` gives the type `rua` and
    /// the name `nossa senhora graca`. `None` if only a type is left.
    pub(crate) fn new(street: &str) -> Option<PortugueseName> {
        let words = folded(street);
        let kind = street_type(words.first()?, words.get(1));
        Self::from_words(kind, &words[usize::from(kind.is_some())..])
    }

    /// Like [Self::new], but without the first type of a `street` that
    /// has two: `rua` and `belo horizonte` for `Rua R BELO HORIZONTE`,
    /// `praca` and `sao roque` for `1ª Rua Praça São Roque`. `None` if
    /// it hasn't.
    pub(crate) fn with_repeated_type(street: &str) -> Option<PortugueseName> {
        let words = folded(street);
        let mut rest = words.as_slice();
        if let [first, tail @ ..] = rest
            && street.contains('ª')
            && first.bytes().all(|b| b.is_ascii_digit())
        {
            rest = tail;
        }
        let repeated = |rest: &[String]| {
            street_type(rest.first()?, rest.get(1)).filter(|k| REPEATED_TYPES.contains(k))
        };
        repeated(rest)?;
        rest = &rest[1..];
        let kind = repeated(rest)?;
        Self::from_words(Some(kind), &rest[1..])
    }

    fn from_words(kind: Option<&'static str>, words: &[String]) -> Option<PortugueseName> {
        let mut whole: Vec<&str> = Vec::new();
        for (i, word) in words.iter().enumerate() {
            let next = words.get(i + 1).map(String::as_str);
            whole.push(match word.as_str() {
                // `N SRA`, `NOSSA SRA`, `N S`
                "n" if matches!(next, Some("sra" | "sa" | "s" | "senhora")) => "nossa",
                "s" if i > 0 && words[i - 1] == "n" => "senhora",
                "sra" | "sa" if i > 0 => "senhora",
                "s" | "santa" | "santo" | "sao" | "sta" | "sto" if next.is_some() => "sao",
                w => w,
            });
        }
        let is_particle = |w: &&str| PARTICLES.contains(w);
        let out: Vec<&str> = whole.iter().copied().filter(|w| !is_particle(w)).collect();
        if out.is_empty() {
            return None;
        }
        let simple: Vec<String> = out
            .iter()
            .filter(|w| !TITLES.contains(*w))
            .map(|w| simple_spelling(w))
            .collect();
        // `Rua Doutor Silva` isn't any `Rua Silva`.
        let enough = simple.len() == out.len() || simple.len() >= 2;
        Some(PortugueseName {
            kind,
            whole: whole.join(" "),
            name: out.join(" "),
            simple: if enough {
                simple.join(" ")
            } else {
                String::new()
            },
        })
    }

    /// Whether the name starts with a street type.
    pub(crate) fn has_type(&self) -> bool {
        self.kind.is_some()
    }

    /// The name without its type, to compare with [same_words].
    pub(crate) fn key(&self) -> StreetWords {
        street_key(&self.name)
    }

    /// Whether `self` is `osm` with the same prepositions too: `AV N
    /// SENHORA DA PENHA` for `Avenida Nossa Senhora da Penha`, but not
    /// for `Avenida Nossa Senhora Penha`.
    pub(crate) fn same_particles(&self, osm: &PortugueseName) -> bool {
        self.same_type(osm) && self.whole == osm.whole
    }

    /// Whether `self`, with its [Self::key], is `osm`, a street of
    /// OSM: the same type, and the same words but for prepositions and
    /// the abbreviations of the dictionaries. Without a type, `self` may
    /// be of any.
    pub(crate) fn same(&self, key: &StreetWords, osm: &PortugueseName) -> bool {
        self.same_type(osm) && (self.name == osm.name || same_words(key, &osm.key()))
    }

    /// Whether `self` is `osm` but for titles and old or misspelled
    /// letters: `Avenida Doutor Affonso Vergueiro` for `Avenida Afonso
    /// Vergueiro`.
    pub(crate) fn alike(&self, osm: &PortugueseName) -> bool {
        self.same_type(osm) && !self.simple.is_empty() && self.simple == osm.simple
    }

    fn same_type(&self, osm: &PortugueseName) -> bool {
        self.kind.is_none() || self.kind == osm.kind
    }
}

/// `word`, folded, as Portuguese could spell it more simply: `afonso`
/// for `affonso`, `luis` for `luiz`, `teofilo` for `theophilo`, `rui`
/// for `ruy`. Spelling reforms left names in several spellings.
fn simple_spelling(word: &str) -> String {
    let word = word.replace("ph", "f").replace("th", "t");
    let mut out = String::with_capacity(word.len());
    for c in word.chars() {
        let c = match c {
            'y' => 'i',
            'z' => 's',
            c => c,
        };
        if c.is_ascii_digit() || !out.ends_with(c) {
            out.push(c);
        }
    }
    out
}

/// What [split_portuguese] finds in a line, as slices of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PortugueseLine<'a> {
    pub(crate) street: &'a str,
    /// The house number: `3010`, `112/122`, `3.370`.
    pub(crate) housenumber: Option<&'a str>,
}

/// The words of `s`, split at whitespace, with their byte offsets.
fn words_at(s: &str) -> impl Iterator<Item = (usize, &str)> {
    s.split_whitespace()
        .map(move |w| (w.as_ptr() as usize - s.as_ptr() as usize, w))
}

/// `word` folded and without punctuation, as [DETAIL_WORDS] are.
fn plain(word: &str) -> String {
    match_key(word).replace(' ', "")
}

/// Whether `word` starts something other than street and number:
/// `Lote`, `LT.114`, `KM430`.
fn is_detail(word: &str) -> bool {
    let word = plain(word);
    let letters = word.trim_end_matches(|c: char| c.is_ascii_digit());
    DETAIL_WORDS.contains(&letters)
}

/// The house number at the start of `s`: `3010` of `3010 Campo da
/// Aviação`, `83 A` of `83 A/B`, `800/824`, `3.370`. `None` for a
/// postcode, a floor (`4 ANDAR`), an ordinal or a date.
fn number_at_start(s: &str) -> Option<&str> {
    let end = s
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '.')))
        .unwrap_or(s.len());
    let word = s[..end].trim_end_matches(['/', '-', '.']);
    // `668-CENTRO`, `278-TERREO`, `668-SL.2389`
    let word = word
        .split_once('-')
        .filter(|(_, b)| b.bytes().take_while(u8::is_ascii_alphabetic).count() >= 2)
        .map_or(word, |(a, _)| a);
    let digits = word.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || digits > 5 || s[end..].starts_with(['º', 'ª', '°']) {
        return None;
    }
    // Each part is digits and at most one letter, or a letter alone.
    let ok = word.split(['/', '-', '.']).all(|part| {
        let n = part.bytes().take_while(u8::is_ascii_digit).count();
        n <= 5 && part.len() - n <= 1 && !part.is_empty()
    });
    // `4450-312`, `01310-100`
    let postcode = word
        .split_once('-')
        .is_some_and(|(a, b)| matches!(a.len(), 4 | 5) && b.len() == 3);
    if !ok || postcode {
        return None;
    }
    let next = s[end..].split_whitespace().next().map(plain);
    if next.as_deref().is_some_and(|n| {
        matches!(
            n,
            "andar" | "andares" | "piso" | "pavimento" | "km" | "de" | "do"
        )
    }) {
        return None;
    }
    // `18 B`, but not `6 A 10`, `22 E 24` or `5 E`, `e` being *and*.
    let rest = &s[end..];
    if word.len() == digits
        && let Some(letter) = rest.strip_prefix(' ')
        && let Some(c) = letter.chars().next().filter(|c| matches!(c, 'A'..='D'))
        && !letter[c.len_utf8()..].starts_with(|c: char| c.is_alphanumeric())
        && !letter[c.len_utf8()..]
            .trim_start()
            .starts_with(|c: char| c.is_ascii_digit())
    {
        return Some(&s[..end + 2]);
    }
    Some(word)
}

/// The house number of `s` after a sign: `65` of `nº65`, `3` of `n.º 3
/// - Loja R`, `7` of `n7`. `None` without a sign or a number.
fn signed_number(s: &str) -> Option<&str> {
    let at = s.find(|c: char| c.is_ascii_digit())?;
    let sign = plain(&s[..at]);
    NUMBER_SIGNS
        .contains(&sign.as_str())
        .then(|| number_at_start(&s[at..]))?
}

/// The street and house number of a `line` in Brazil or Portugal that
/// the general rules split wrongly or not at all: `Avenida Presidente
/// Kennedy` and `3010` for `Avenida Presidente Kennedy, 3010 Campo da
/// Aviação`, `RUA MARE` without a number for `Rua Maré, Escola`. The
/// street is what comes before the first comma, dash, bracket, number
/// sign, house number or word such as `Lote`. The number may also come
/// right after the comma or dash, but nothing further on counts, as in
/// `Rua James Watt, oposto ao número 84` (*opposite*). `None` if the
/// line doesn't start with a name.
pub(crate) fn split_portuguese(line: &str) -> Option<PortugueseLine<'_>> {
    let cut = [",", ";", "(", " - ", " – ", "- "]
        .iter()
        .filter_map(|d| line.find(d))
        .min()
        .unwrap_or(line.len());
    let head = line[..cut].trim_end();
    let tail = line[cut..].trim_start_matches(|c: char| {
        c.is_whitespace() || matches!(c, ',' | ';' | '(' | '-' | '–')
    });
    let first_is_type = {
        let words = folded(head);
        words
            .first()
            .is_some_and(|w| street_type(w, words.get(1)).is_some())
    };
    let trim = |s: &'_ str| {
        s.trim_end_matches(|c: char| c.is_whitespace() || c == ':')
            .len()
    };
    let words: Vec<(usize, &str)> = words_at(head).collect();
    for (i, &(at, word)) in words.iter().enumerate() {
        // The name needs a word besides its type: `Rua 25`.
        if i == 0 || (i == 1 && first_is_type) {
            continue;
        }
        let street = &head[..trim(&head[..at])];
        if let Some(number) = signed_number(&head[at..]) {
            return Some(PortugueseLine {
                street,
                housenumber: Some(number),
            });
        }
        if is_detail(word) {
            return Some(PortugueseLine {
                street,
                housenumber: None,
            });
        }
        let before = plain(words[i - 1].1);
        if !ROAD_WORDS.contains(&before.as_str())
            && !PARTICLES.contains(&before.as_str())
            && let Some(number) = number_at_start(&head[at..])
        {
            return Some(PortugueseLine {
                street,
                housenumber: Some(number),
            });
        }
    }
    if !head.chars().any(char::is_alphabetic) {
        return None;
    }
    Some(PortugueseLine {
        street: &head[..trim(head)],
        housenumber: signed_number(tail).or_else(|| number_at_start(tail)),
    })
}

/// The road and house number of a `line` such as `ESTR REGIONAL 222,
/// 151, JUNTA FREGUESIA`, where the road's own number comes first.
/// `None` for other lines.
pub(crate) fn numbered_road(line: &str) -> Option<(&str, &str)> {
    let (road, rest) = line.split_once(',')?;
    let words = folded(road);
    let [first, second, number] = words.as_slice() else {
        return None;
    };
    if street_type(first, Some(second)) != Some("estrada")
        || !ROAD_WORDS.contains(&second.as_str())
        || !number.starts_with(|c: char| c.is_ascii_digit())
    {
        return None;
    }
    let rest = rest.trim_start();
    let number = signed_number(rest).or_else(|| number_at_start(rest))?;
    Some((road.trim(), number))
}

/// The house number after the kilometre `km`, a slice of `line`: `3200`
/// in `RODOVIA BR 101 KM 116, N. 3200`, `7751` in `KM 41, 7751, LOJA
/// 3`. Without a sign, only after a comma and with three digits or more:
/// `KM 254 8` and `KM 103, 0.5` go on with the kilometre's metres.
pub(crate) fn number_after_km<'a>(line: &'a str, km: &str) -> Option<&'a str> {
    let end = (km.as_ptr() as usize + km.len()).checked_sub(line.as_ptr() as usize)?;
    let rest = line.get(end..)?;
    let tail = rest.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '-'));
    signed_number(tail).or_else(|| {
        number_at_start(tail)
            .filter(|n| rest.starts_with(',') && n.len() >= 3 && !n.contains(['.', '/', '-']))
    })
}

/// Words for units in Brazil and Portugal, besides `Loja` and `Sala`: a
/// stall (`BOX 04`) or kiosk (`Quiosque 209`) in a mall, a mall's lots
/// for shops (`LUC 113`, *loja de uso comercial*, or `SUC`), `SL 9` for
/// `Sala 9`, an office (`CJ 12`, *conjunto*), and Portugal's *fração*.
/// Lowercase. Elsewhere, `Box` is mostly a post box.
pub(crate) const PORTUGUESE_UNIT_WORDS: &[&str] = &[
    "box",
    "boxes",
    "cj",
    "conj",
    "fracao",
    "fraccao",
    "fracção",
    "fração",
    "loj",
    "ljs",
    "luc",
    "quiosque",
    "sl",
    "suc",
];

/// Words for one building of several in Brazil and Portugal: `BLOCO 3`,
/// `Torre B`. Lowercase.
pub(crate) const PORTUGUESE_BUILDING_WORDS: &[&str] = &["bl", "blc", "bloco", "torre"];

/// Whether `name` is only how Brazil calls a town's centre, a
/// neighbourhood that OSM mostly has no name for nearby, or *bairro*
/// (neighbourhood) with nothing else: `CENTRO`, `CTO`.
pub(crate) fn is_town_centre(name: &str) -> bool {
    matches!(plain(name).as_str(), "centro" | "cto" | "bairrocentro")
}

/// The place in `1234 Custóias`, after the four digits that Portugal's
/// postcodes had until 1998 and addresses still use alone.
pub(crate) fn after_short_postcode(name: &str) -> Option<&str> {
    let (code, place) = name.split_once(' ')?;
    (code.len() == 4 && code.bytes().all(|b| b.is_ascii_digit())).then_some(place)
}

/// `number` as OSM writes it: `3370` for `3.370`, whose dot separates
/// the thousands.
pub(crate) fn without_thousands_dot(number: &str) -> Option<String> {
    let (thousands, rest) = number.split_once('.')?;
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    (matches!(thousands.len(), 1 | 2) && rest.len() == 3 && digits(thousands) && digits(rest))
        .then(|| format!("{thousands}{rest}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(a: &str, b: &str) -> bool {
        let (a, b) = (
            PortugueseName::new(a).unwrap(),
            PortugueseName::new(b).unwrap(),
        );
        a.same(&a.key(), &b)
    }

    fn alike(a: &str, b: &str) -> bool {
        PortugueseName::new(a)
            .unwrap()
            .alike(&PortugueseName::new(b).unwrap())
    }

    #[test]
    fn names() {
        assert!(same("R IGREJA", "Rua da Igreja"));
        assert!(same("PC ORDEM DE CRISTO", "Praça da Ordem de Cristo"));
        assert!(same("LG N SRA GRAÇA", "Largo de Nossa Senhora da Graça"));
        assert!(same("LG NOSSA SRA GRAÇA", "Largo Nossa Senhora da Graça"));
        assert!(same("R S JOÃO", "Rua de São João"));
        assert!(same("R STO ANTÓNIO", "Rua de Santo António"));
        assert!(same("R 1º DE MAIO", "Rua 1.º de Maio"));
        assert!(same("PCA.DR.GOUVEIA", "Praça Doutor Gouveia"));
        assert!(same("AV : ALVARO MAIA", "Avenida Álvaro Maia"));
        assert!(same(
            "MARIZA DE SOUZA MENDES",
            "Avenida Mariza de Souza Mendes"
        ));
        // Another type, or another name.
        assert!(!same("R IGREJA", "Travessa da Igreja"));
        assert!(!same("PC FEIRA", "Praceta da Feira"));
        assert!(!same("R IGREJA", "Rua da Igreja Velha"));
        assert!(!same("BR 101", "Bairro 101"));
        assert!(PortugueseName::new("Rua").is_none());
        assert!(PortugueseName::new("R DA").is_none());
    }

    #[test]
    fn particles() {
        let same = |a: &str, b: &str| {
            PortugueseName::new(a)
                .unwrap()
                .same_particles(&PortugueseName::new(b).unwrap())
        };
        let penha = "AV N SENHORA DA PENHA";
        assert!(same(penha, "Avenida Nossa Senhora da Penha"));
        assert!(!same(penha, "Avenida Nossa Senhora Penha"));
        assert!(!same(penha, "Rua Nossa Senhora da Penha"));
    }

    #[test]
    fn spellings() {
        assert!(alike(
            "Avenida Regis Bitencourt",
            "Avenida Régis Bittencourt"
        ));
        assert!(alike(
            "AV DR RAUL NELSON GUARAGNA",
            "Avenida Raul Nélson Guaragna"
        ));
        assert!(alike("AV WASHINGTON LUIS", "Avenida Washington Luiz"));
        assert!(alike("R THEOPHILO MANSOR", "Rua Teófilo Mansor"));
        // Too little is left without the title.
        assert!(!alike("Rua Doutor Silva", "Rua Silva"));
        assert!(!alike("Rua Doutor Silva", "Rua Professor Silva"));
        // Digits aren't letters: 11 is not 1.
        assert!(!alike("Rua 11", "Rua 1"));
    }

    #[test]
    fn repeated_types() {
        let is = |a: &str, b: &str| {
            let a = PortugueseName::with_repeated_type(a).unwrap();
            a.same(&a.key(), &PortugueseName::new(b).unwrap())
        };
        assert!(is("Rua R BELO HORIZONTE", "Rua Belo Horizonte"));
        assert!(is("AV AVENIDA JABAQUARA", "Avenida Jabaquara"));
        assert!(is("Praça R OLAVO BILAC", "Rua Olavo Bilac"));
        assert!(is("1ª Rua Praça São Roque", "Praça São Roque"));
        assert!(PortugueseName::with_repeated_type("Rua da Praça").is_none());
        assert!(PortugueseName::with_repeated_type("Rua Belo Horizonte").is_none());
        assert!(PortugueseName::with_repeated_type("Rua").is_none());
    }

    #[test]
    fn lines() {
        let split = |line| {
            let l = split_portuguese(line).unwrap();
            (l.street, l.housenumber)
        };
        for (line, street, number) in [
            (
                "Avenida Presidente Kennedy, 3010 Campo da Aviacao",
                "Avenida Presidente Kennedy",
                Some("3010"),
            ),
            (
                "Es Estrada Do Campo Limpo 800/824 800",
                "Es Estrada Do Campo Limpo",
                Some("800/824"),
            ),
            (
                "AV.CENTRAL, 625/635 TERREO E SUBSOLO",
                "AV.CENTRAL",
                Some("625/635"),
            ),
            ("Avenida da Igreja nº65", "Avenida da Igreja", Some("65")),
            ("Estrada da Beira nª485", "Estrada da Beira", Some("485")),
            (
                "Rua 25 de Abril, n.º 3 - Loja R, Torres Vedras",
                "Rua 25 de Abril",
                Some("3"),
            ),
            (
                "Avenida General Gomes Freire, nº 83 A/B, Setúbal",
                "Avenida General Gomes Freire",
                Some("83 A"),
            ),
            (
                "Rua Lauro Sodre 445, Botafogo - Loja 201",
                "Rua Lauro Sodre",
                Some("445"),
            ),
            ("PRAÇA SÃO ROQUE, N. 71", "PRAÇA SÃO ROQUE", Some("71")),
            ("Av. das Américas, 1.690", "Av. das Américas", Some("1.690")),
            (
                "Av. Das Américas, 15500- Recreio dos Bandeirantes",
                "Av. Das Américas",
                Some("15500"),
            ),
            (
                "Rua Barão do Amazonas, 668-CENTRO",
                "Rua Barão do Amazonas",
                Some("668"),
            ),
            ("Rua 21, 194", "Rua 21", Some("194")),
            ("Rua Capitão Afonso Pala", "Rua Capitão Afonso Pala", None),
            ("Rua dos Lagoeiros, Lote 10", "Rua dos Lagoeiros", None),
            ("RUA DAS MIRANDAS LOTE E", "RUA DAS MIRANDAS", None),
            (
                "ROD ARMANDO SALLES OLIVEIRA KM430",
                "ROD ARMANDO SALLES OLIVEIRA",
                None,
            ),
            ("R 13 DE MAIO", "R 13 DE MAIO", None),
            (
                "Rua James Watt, oposto ao número 84",
                "Rua James Watt",
                None,
            ),
            (
                "Rua de Santa Cruz, 4450-312 Matosinhos",
                "Rua de Santa Cruz",
                None,
            ),
            (
                "AV BRIGADEIRO FARIA LIMA, 4 ANDAR",
                "AV BRIGADEIRO FARIA LIMA",
                None,
            ),
            ("Estrada Nacional 10 - Loja 15", "Estrada Nacional 10", None),
        ] {
            assert_eq!(split(line), (street, number), "{line}");
        }
        assert_eq!(split_portuguese("12, 34"), None);
        assert_eq!(split_portuguese(""), None);
    }

    #[test]
    fn roads() {
        assert_eq!(
            numbered_road("ESTR REGIONAL 222, 151, JUNTA FREGUESIA"),
            Some(("ESTR REGIONAL 222", "151"))
        );
        assert_eq!(
            numbered_road("ESTRADA NACIONAL 251, Nº 39, QUINTA"),
            Some(("ESTRADA NACIONAL 251", "39"))
        );
        assert_eq!(numbered_road("ESTRADA NACIONAL 125, KM 103"), None);
        assert_eq!(numbered_road("ESTR FÁTIMA, 131, ATOUGUIA"), None);
        assert_eq!(numbered_road("Estrada Nacional 10"), None);
    }

    #[test]
    fn numbers_after_km() {
        let after = |line: &str, km: &str| {
            let at = line.find(km).unwrap();
            number_after_km(line, &line[at..at + km.len()]).map(str::to_string)
        };
        let some = |s: &str| Some(s.to_string());
        assert_eq!(after("RODOVIA BR 101 KM 116, N. 3200", "116"), some("3200"));
        assert_eq!(after("EN 244, Km 111, nº 300, Avis", "111"), some("300"));
        assert_eq!(after("RODOVIA BR 174, KM288, 3649", "288"), some("3649"));
        assert_eq!(after("ROD BR 101 KM 254 8, S/N", "254"), None);
        assert_eq!(after("ROD BR 376 KM 13 12955", "13"), None);
        assert_eq!(after("ESTRADA NACIONAL 125 KM 103, 0.5", "103"), None);
    }

    #[test]
    fn places() {
        assert!(is_town_centre("CTO"));
        assert!(is_town_centre("Centro"));
        assert!(!is_town_centre("Centro Cívico"));
        assert_eq!(after_short_postcode("4460 Custóias"), Some("Custóias"));
        assert_eq!(after_short_postcode("44600 Custóias"), None);
        assert_eq!(after_short_postcode("Custóias"), None);
    }

    #[test]
    fn thousands() {
        assert_eq!(without_thousands_dot("3.370").as_deref(), Some("3370"));
        assert_eq!(without_thousands_dot("15.500").as_deref(), Some("15500"));
        assert_eq!(without_thousands_dot("3370"), None);
        assert_eq!(without_thousands_dot("1.27"), None);
    }
}
