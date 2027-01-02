//! Streets in Spain that the general rules don't find as written.
//! AllThePlaces writes most Spanish lines in Spanish and with or without
//! the prepositions and articles that OSM keeps or drops (`Calle de la
//! Iglesia` for `Calle la Iglesia`, `PZ. CONSTITUCION` for `Plaza de la
//! Constitución`), often without the street's type (`SANTA CLARA, 10`),
//! and with the Spanish type where OSM has the Catalan, Galician or
//! Basque one (`CL VILADOMAT` for `Carrer de Viladomat`, `Calle
//! Principal` for `Rúa Principal`, `Calle Aralar` for `Aralar kalea`).
//! See "Spain" in `docs/notes/2026-12-11-address-formats.md`.

use crate::matchers::street::match_key;

/// Words that start a street's name, by the type they stand for, as
/// [match_key] folds them: the Spanish types, their Catalan, Galician
/// and Basque names, and the abbreviations that AllThePlaces and OSM
/// use in Spain. Each language's word for a type stands for the same
/// type, so that `Calle` is `Carrer`, `Rúa` and `Kalea`.
const STREET_TYPES: &[(&str, &str)] = &[
    ("alameda", "alameda"),
    ("alda", "alameda"),
    ("autovia", "autovia"),
    ("av", "avenida"),
    ("avd", "avenida"),
    ("avda", "avenida"),
    ("avenida", "avenida"),
    ("avgda", "avenida"),
    ("avinguda", "avenida"),
    ("avnda", "avenida"),
    ("barri", "barrio"),
    ("barrio", "barrio"),
    ("bo", "barrio"),
    ("bulevar", "bulevar"),
    ("bulevard", "bulevar"),
    ("c", "calle"),
    ("call", "calle"),
    ("calle", "calle"),
    ("callejon", "callejon"),
    ("cami", "camino"),
    ("camino", "camino"),
    ("carrer", "calle"),
    ("carrero", "callejon"),
    ("carretera", "carretera"),
    ("cjon", "callejon"),
    ("cl", "calle"),
    ("cll", "calle"),
    ("clle", "calle"),
    ("cmno", "camino"),
    ("cno", "camino"),
    ("costanilla", "costanilla"),
    ("crta", "carretera"),
    ("ctra", "carretera"),
    ("cuesta", "cuesta"),
    ("estrada", "carretera"),
    ("glorieta", "glorieta"),
    ("gta", "glorieta"),
    ("kalea", "calle"),
    ("lg", "lugar"),
    ("lugar", "lugar"),
    ("pasaje", "pasaje"),
    ("pasaxe", "pasaje"),
    ("paseo", "paseo"),
    ("passatge", "pasaje"),
    ("passeig", "paseo"),
    ("pg", "paseo"),
    ("pje", "pasaje"),
    ("pl", "plaza"),
    ("placa", "plaza"),
    ("plaza", "plaza"),
    ("plz", "plaza"),
    ("po", "paseo"),
    ("praza", "plaza"),
    ("ps", "paseo"),
    ("pso", "paseo"),
    ("ptge", "pasaje"),
    ("pz", "plaza"),
    ("pza", "plaza"),
    ("rambla", "rambla"),
    ("rbla", "rambla"),
    ("rda", "ronda"),
    ("rolda", "ronda"),
    ("ronda", "ronda"),
    ("rua", "calle"),
    ("travesia", "travesia"),
    ("travessera", "travesia"),
    ("travessia", "travesia"),
    ("trv", "travesia"),
    ("urb", "urbanizacion"),
    ("urbanitzacio", "urbanizacion"),
    ("urbanizacion", "urbanizacion"),
];

/// Basque types, which follow the name: `Aralar kalea`, `Camino
/// Labiano bidea`.
const BASQUE_TYPES: &[(&str, &str)] = &[
    ("bidea", "camino"),
    ("enparantza", "plaza"),
    ("errepidea", "carretera"),
    ("etorbidea", "avenida"),
    ("kalea", "calle"),
    ("pasealekua", "paseo"),
    ("plaza", "plaza"),
];

/// Prepositions and articles that addresses leave out or add, in
/// Spanish, Catalan and Galician, and *and*: `de la`, `d'en`, `dels`,
/// `sa`, `da`, `y`, `i`.
const PARTICLES: &[&str] = &[
    "a", "d", "da", "das", "de", "del", "dels", "do", "dos", "e", "el", "en", "es", "i", "l", "la",
    "las", "les", "lo", "los", "na", "o", "os", "s", "sa", "ses", "y",
];

/// The title that `word`, folded, stands for, spelled out: `doctor` for
/// `dr` and Galician `doutor`, `santa` for `sta`. `word` itself if it
/// is no abbreviation of one.
fn full_title(word: &str) -> &str {
    match word {
        "dr" | "dtor" | "doutor" => "doctor",
        "dra" | "doutora" => "doctora",
        "sta" => "santa",
        "sto" => "santo",
        "gral" | "gnral" => "general",
        "ing" => "ingeniero",
        "prof" => "profesor",
        "hnos" => "hermanos",
        "ntra" => "nuestra",
        "sra" => "senora",
        "sr" => "senor",
        "dna" => "dona",
        "mtro" => "maestro",
        "pte" => "presidente",
        "cap" | "capt" => "capitan",
        "cmdte" | "cte" => "comandante",
        "tte" => "teniente",
        "cnel" | "cor" => "coronel",
        "mons" => "monsenor",
        "arq" => "arquitecto",
        "pdre" | "pe" => "padre",
        "card" => "cardenal",
        w => w,
    }
}

/// Titles that addresses leave out or add, as [full_title] spells them.
const TITLES: &[&str] = &[
    "alcalde",
    "almirante",
    "arquitecto",
    "beato",
    "capitan",
    "cardenal",
    "comandante",
    "coronel",
    "doctor",
    "doctora",
    "don",
    "dona",
    "escultor",
    "fray",
    "general",
    "ingeniero",
    "maestro",
    "medico",
    "monsenor",
    "musico",
    "padre",
    "periodista",
    "pintor",
    "poeta",
    "presidente",
    "profesor",
    "sor",
    "teniente",
];

/// The type that `word` stands for at the start of a street, if any.
fn street_type(word: &str) -> Option<&'static str> {
    STREET_TYPES
        .iter()
        .find(|(w, _)| *w == word)
        .map(|(_, kind)| *kind)
}

/// A street name in Spain, taken apart for comparing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SpanishName {
    /// The type, as [STREET_TYPES] gives it: `calle` for `Carrer`.
    /// `None` if the name has none.
    kind: Option<&'static str>,
    /// The rest, folded, with titles spelled out but without
    /// [PARTICLES]: `doctor garcia casas`.
    name: String,
    /// [Self::name] without [TITLES], or empty if too little is left to
    /// tell streets apart.
    simple: String,
}

impl SpanishName {
    /// `street` taken apart: `CL. STA ISABEL` gives the type `calle`
    /// and the name `santa isabel`. A second type right after the first
    /// wins, as in `CL AVENIDA VALENCIA`. `None` if only a type and
    /// particles are left, or if the name is a number alone, as in
    /// `Carretera 340`.
    pub(crate) fn new(street: &str) -> Option<SpanishName> {
        // `Col·legi`, `Paral.lel`: the Catalan `l·l` as one word.
        let street = street
            .replace("l·l", "ll")
            .replace("L·L", "LL")
            .replace("l.l", "ll")
            .replace("L.L", "LL")
            .replace('ŀ', "l")
            .replace('Ŀ', "L");
        let key = match_key(&street);
        let mut words: Vec<&str> = key.split(' ').filter(|w| !w.is_empty()).collect();
        // `C.C. Itaroa`, a shopping centre (*centro comercial*).
        if words.starts_with(&["c", "c"]) {
            return None;
        }
        let mut kind = None;
        if let Some(k) = words.first().and_then(|w| street_type(w)) {
            kind = Some(k);
            words.remove(0);
            if words.len() >= 2
                && let Some(k) = street_type(words[0])
            {
                kind = Some(k);
                words.remove(0);
            }
        }
        if words.len() >= 2
            && let Some(last) = words.last()
            && let Some((_, k)) = BASQUE_TYPES.iter().find(|(w, _)| w == last)
            && kind.is_none_or(|kind| kind == *k)
        {
            kind = Some(k);
            words.pop();
        }
        // A letter at the end is the street's, not an article: `Rúa da
        // Devesa A` is no `Rúa A Devesa`.
        let last = words.len().saturating_sub(1);
        let name: Vec<&str> = words
            .iter()
            .enumerate()
            .map(|(i, w)| (i, full_title(w)))
            .filter(|(i, w)| !PARTICLES.contains(w) || (*i == last && *i > 0 && w.len() == 1))
            .map(|(_, w)| w)
            .collect();
        if name.is_empty() || name.iter().all(|w| w.bytes().all(|b| b.is_ascii_digit())) {
            return None;
        }
        let simple: Vec<&str> = name
            .iter()
            .copied()
            .filter(|w| !TITLES.contains(w))
            .collect();
        // `Calle Doctor Ruiz` isn't any `Calle Ruiz`.
        let enough = simple.len() == name.len() || simple.len() >= 2;
        Some(SpanishName {
            kind,
            name: name.join(" "),
            simple: if enough {
                simple.join(" ")
            } else {
                String::new()
            },
        })
    }

    /// The name without its type, as compared: `santa isabel`.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// Whether the name has a street type.
    pub(crate) fn has_type(&self) -> bool {
        self.kind.is_some()
    }

    /// Whether `self` is `osm`, a street of OSM: the same type, in any
    /// of the languages, and the same words but for prepositions and
    /// articles. Without a type, `self` may be of any.
    pub(crate) fn same(&self, osm: &SpanishName) -> bool {
        self.same_type(osm) && self.name == osm.name
    }

    /// Whether `self` is `osm` but for titles: `Calle Doctor Fleming`
    /// for `Calle Fleming`, `AVENIDA DEL INGENIERO JOSÉ ALEGRÍA` for
    /// `Avenida José Alegría`.
    pub(crate) fn alike(&self, osm: &SpanishName) -> bool {
        self.same_type(osm) && !self.simple.is_empty() && self.simple == osm.simple
    }

    /// Whether `self` and `other`, two streets of OSM, are one street
    /// as [Self::same] and [Self::alike] compare them: of the same type
    /// and with the same name. `Calle Mayor` and `Plaza Mayor` are two.
    pub(crate) fn one_street(&self, other: &SpanishName) -> bool {
        self.kind.is_some()
            && self.kind == other.kind
            && (self.name == other.name || (!self.simple.is_empty() && self.simple == other.simple))
    }

    fn same_type(&self, osm: &SpanishName) -> bool {
        self.kind.is_none() || self.kind == osm.kind
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> SpanishName {
        SpanishName::new(s).unwrap_or_else(|| panic!("{s}"))
    }

    fn same(atp: &str, osm: &str) -> bool {
        n(atp).same(&n(osm))
    }

    fn alike(atp: &str, osm: &str) -> bool {
        n(atp).alike(&n(osm))
    }

    #[test]
    fn test_new() {
        assert_eq!(
            SpanishName::new("CL. STA ISABEL"),
            Some(SpanishName {
                kind: Some("calle"),
                name: "santa isabel".into(),
                simple: "santa isabel".into(),
            })
        );
        assert_eq!(n("CL AVENIDA VALENCIA").kind, Some("avenida"));
        assert_eq!(n("Aralar kalea").kind, Some("calle"));
        assert_eq!(n("Aralar kalea").name, "aralar");
        assert_eq!(n("Camino Labiano bidea").name, "labiano");
        assert_eq!(n("SANTA CLARA").kind, None);
        assert_eq!(n("Calle Plaza").name, "plaza");
        assert_eq!(n("Carrer del Col·legi").name, "collegi");
        assert_eq!(n("Avinguda del Paral.lel").name, "parallel");
        assert_eq!(SpanishName::new("Calle de la"), None);
        assert_eq!(SpanishName::new("C.C. Itaroa"), None);
        assert_eq!(n("Rúa da Devesa A").name, "devesa a");
        assert_eq!(n("CL A DEVESA").name, "devesa");
        assert_eq!(SpanishName::new("Carretera 340"), None);
        assert_eq!(n("Calle Doctor Ruiz").simple, "");
        assert_eq!(n("Calle Doctor Ruiz Pérez").simple, "ruiz perez");
    }

    #[test]
    fn test_same() {
        assert!(same("Calle de la Iglesia", "Calle la Iglesia"));
        assert!(same("CALLE DEL SOL", "Calle El Sol"));
        assert!(same("PZ. CONSTITUCION", "Plaza de la Constitución"));
        assert!(same("CL VILADOMAT", "Carrer de Viladomat"));
        assert!(same("C/ Roger de Llúria", "carrer Roger de Lluria"));
        assert!(same("Calle de Roquetes", "Carrer Roquetes"));
        assert!(same("Av. Monelos", "Avenida de Monelos"));
        assert!(same("Paseo de L´Albereda", "Passeig de l'Albereda"));
        assert!(same("Avenida S´Agaró", "Avinguda s'Agaró"));
        assert!(same("CL PRINCIPAL", "Rúa Principal"));
        assert!(same("Calle Aralar", "Aralar kalea"));
        assert!(same("PZ DE LA CONSTITUCIÓ", "Plaça de la Constitució"));
        assert!(same(
            "CALLE DEL DOCTOR GARCÍA CASAS",
            "Calle Dr García Casas"
        ));
        assert!(same("CALLE DEL DOCTOR FERRANT", "Rúa Doutor Ferrant"));
        assert!(same("Ausias March", "Carrer d'Ausiàs March"));
        assert!(same("SANTA CLARA", "Calle de Santa Clara"));
        assert!(same("Real", "Calle Real"));
        assert!(same("CL AVENIDA VALENCIA", "Avinguda de València"));
        assert!(!same("Plaza Mayor", "Calle Mayor"));
        assert!(!same("Carretera de Pinto", "Calle de Pinto"));
        assert!(!same("Calle de San Lorenzo", "Calle Lorenzo"));
        assert!(!same("Calle Mayor", "Mayor"));
    }

    #[test]
    fn test_alike() {
        assert!(alike(
            "AVENIDA DEL INGENIERO JOSÉ ALEGRÍA",
            "Avenida José Alegría"
        ));
        assert!(alike(
            "Calle Poeta Hernández Amador",
            "Calle Hernández Amador"
        ));
        assert!(!alike("Calle Doctor Ruiz", "Calle Ruiz"));
        assert!(!alike("Calle Doctor Ruiz Pérez", "Avenida Ruiz Pérez"));
    }

    #[test]
    fn test_one_street() {
        let one = |a: &str, b: &str| n(a).one_street(&n(b));
        assert!(one("Carrer de Balmes", "Calle Balmes"));
        assert!(!one("Calle Mayor", "Plaza Mayor"));
        assert!(!one("Real", "Calle Real"));
    }
}
