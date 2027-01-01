//! Cheap street address agreement check between AllThePlaces and
//! OpenStreetMap, used to confirm far-away match candidates. No
//! address parsing: OSM's split `addr:street`/`addr:housenumber` are
//! looked up in whatever address text the ATP feature carries.

use super::street;

// Splitting one-line addresses into street and house number, for
// [brawer/osmdiffs#1158](https://github.com/brawer/osmdiffs/issues/1158).
mod australian;
mod benelux;
mod colombian;
mod corner;
mod cyrillic;
mod czech;
mod danish;
mod finnish;
mod floor;
mod french;
mod georgian;
mod german;
mod greek;
mod highway;
mod host;
mod hungarian;
mod icelandic;
mod indian;
mod iranian;
mod irish;
mod israeli;
mod japanese;
mod korean;
mod latvian;
mod loose;
mod malay;
mod microdistrict;
mod milestone;
mod nonumber;
mod parcel;
mod pobox;
mod polish;
mod portuguese;
mod postcode;
mod quebec;
mod romanian;
mod scandinavian;
mod side;
mod split;
mod tail;
mod taiwanese;
mod turkish;
mod unit;
mod unparsed;
pub(crate) use australian::{
    AustralianSplit, australian_house_number, australian_splits, australian_unit_number,
};
pub(crate) use benelux::{
    BELGIAN_BOX_WORDS, BeneluxKey, benelux_house_number, benelux_splits, bilingual_names,
};
pub(crate) use colombian::{colombian_street_names, split_colombian};
pub(crate) use corner::{Crossing, split_two_streets};
pub(crate) use cyrillic::{block_number, estate_key, osm_house_number, village_key};
pub(crate) use czech::{
    czech_numbers, number_then_village, same_czech_street, strip_conscription_marker,
};
pub(crate) use danish::{
    danish_floor, danish_house_number_floor, danish_post_towns, danish_street_keys,
    same_danish_street,
};
pub(crate) use finnish::{
    finnish_apartment, street_without_number as nordic_street_without_number, two_streets,
    without_estonian_street_type,
};
pub(crate) use floor::{BRAZILIAN_FLOOR_WORDS, floors, floors_with, named_floors};
pub(crate) use french::{
    bare_name, letter_before_street, number_and_street, several_numbers, street_before_tail,
    street_without_number, untyped_street, with_letter, without_city, without_lieu_dit,
    without_particles, without_street_type,
};
pub(crate) use georgian::{
    georgian_house_number, georgian_key, georgian_streets, same_georgian_street,
};
pub(crate) use german::{austrian_door, austrian_doors, compound_key, street_number_head};
pub(crate) use greek::{
    greek_key, greek_road_key, greek_road_within, greek_street_parts, greek_street_within,
    same_greek_road, same_greek_street, split_greek_line,
};
pub(crate) use highway::highway;
pub(crate) use host::host_before_street;
pub(crate) use hungarian::{
    MAX_EXTRA_WORDS as HUNGARIAN_EXTRA_WORDS, hungarian_tails, other_hungarian_type,
    same_hungarian_street, same_hungarian_type,
};
pub(crate) use icelandic::{icelandic_dative, icelandic_street_part};
pub(crate) use indian::{indian_localities, indian_streets, is_indian_postcode};
pub(crate) use iranian::{
    fold_char as persian_fold_char, has_arabic, iranian_address, iranian_street_distance,
    is_arabic_letter,
};
pub(crate) use irish::{IrishSplit, irish_splits};
pub(crate) use israeli::{
    IsraeliFit, IsraeliSplit, israeli_house_number, israeli_street, israeli_street_part,
};
pub(crate) use japanese::{district_start, explicit_numbers, japanese_key, short_numbers};
pub(crate) use korean::{has_hangul, korean_addresses};
pub(crate) use latvian::same_latvian_street;
pub(crate) use loose::loose_key;
pub(crate) use malay::{malay_splits, same_malay_street};
pub(crate) use microdistrict::{microdistrict_key, same_microdistrict};
pub(crate) use milestone::{
    greek_km_number, ref_key, ref_keys, road_names, split_greek_milestone, tidy_milestone,
};
pub(crate) use nonumber::{NoNumber, split_no_number};
pub(crate) use parcel::Parcel;
pub(crate) use pobox::{Found as PostBoxFound, Kind as PostBoxKind, PostBox, post_boxes};
pub(crate) use polish::{polish_flat, polish_postcode, polish_street_head, same_polish_street};
pub(crate) use portuguese::{
    PORTUGUESE_BLOCK_WORDS, PORTUGUESE_BUILDING_WORDS, PORTUGUESE_PLOT_WORDS,
    PORTUGUESE_UNIT_WORDS, PortugueseLine, PortugueseName, after_short_postcode, is_town_centre,
    later_streets, number_after_km, number_after_street_number, numbered_road,
    portuguese_numbered_road, portuguese_ref_key, second_number, split_portuguese,
    without_thousands_dot,
};
pub(crate) use postcode::{osm_postcode, postcodes};
pub(crate) use quebec::same_french_street;
pub(crate) use romanian::{
    romanian_house_number, romanian_street_core, romanian_street_type, romanian_street_types,
    split_romanian,
};
pub(crate) use scandinavian::{
    glued_house_number, same_scandinavian_street, scandinavian_street_key,
};
pub(crate) use side::{base as street_base, directions, only_directions, side as street_side};
pub(crate) use split::{SplitAddress, split_street_address};
pub(crate) use tail::{TailKind, tail_units, unit_tail};
pub(crate) use taiwanese::{
    ascii_number, taiwanese_addresses, taiwanese_key, taiwanese_neighbourhood, taiwanese_place_in,
    taiwanese_street_in,
};
pub(crate) use turkish::{
    mend_turkish_street, neighbourhood_base, neighbourhood_key, turkish_neighbourhood,
    turkish_title_case,
};
pub(crate) use unit::{
    Unit, bare_units, buildings, canadian_unit_civic, hash_units, numbered, osm_unit, unit_labels,
    units, units_in_sequence, units_with,
};
pub(crate) use unparsed::unparsed;

fn find<'a>(tags: &[(&'a str, &'a str)], key: &str) -> Option<&'a str> {
    tags.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

/// Case- and accent-folded alphanumeric tokens, split at
/// non-alphanumeric characters and at letter/digit boundaries, but
/// otherwise unsegmented: `Zürcherstr. 4` → `zurcherstr`, `4`;
/// `銀座4-6-16` → `銀座`, `4`, `6`, `16`. This needs no word
/// segmentation, so it works the same for scripts without spaces.
pub(crate) fn fold_tokens(s: &str) -> Vec<String> {
    use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut cur_numeric = false;
    for c in s
        .nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
    {
        let c = match c {
            'ß' => 's',
            'ς' => 'σ',
            c => c,
        };
        if !c.is_alphanumeric() {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            continue;
        }
        let numeric = c.is_numeric();
        if !cur.is_empty() && numeric != cur_numeric {
            tokens.push(std::mem::take(&mut cur));
        }
        cur_numeric = numeric;
        cur.push(c);
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

/// Format-agnostic check that needs no address parsing on the ATP
/// side: OSM's `addr:housenumber` tokens must appear in order in ATP's
/// address text (`349-B` in `Mythenquai 349b`), and OSM's
/// `addr:street` must appear in it with spaces and punctuation
/// removed, or start with one ATP word of 5+ letters (abbreviations
/// like `Zürcherstr.`), or occur in it as [street::contains_street]
/// finds it, allowing for abbreviations from libpostal's dictionaries
/// (`W Lloyd Expy` for `West Lloyd Expressway`). The ATP text is all of `addr:street_address`,
/// `addr:street`, `addr:housenumber` and `addr:full` that are present.
pub fn osm_address_in_atp_text(atp_tags: &[(&str, &str)], osm_tags: &[(&str, &str)]) -> bool {
    let (Some(street), Some(hn)) = (
        find(osm_tags, "addr:street"),
        find(osm_tags, "addr:housenumber"),
    ) else {
        return false;
    };
    let text: Vec<&str> = [
        "addr:street_address",
        "addr:street",
        "addr:housenumber",
        "addr:full",
    ]
    .iter()
    .filter_map(|k| find(atp_tags, k))
    .collect();
    if text.is_empty() {
        return false;
    }
    let atp = fold_tokens(&text.join(" "));
    let hn = fold_tokens(hn);
    let osm_street = street;
    let street: String = fold_tokens(street).concat();
    if hn.is_empty() || street.is_empty() {
        return false;
    }
    // OSM's house number tokens, in order, somewhere in ATP's text.
    let hn_ok = atp.windows(hn.len()).any(|w| w == hn.as_slice());
    let compact = atp.concat();
    let street_ok = compact.contains(&street)
        || atp.iter().any(|t| {
            t.chars().count() >= 5
                && !t.chars().any(|c| c.is_ascii_digit())
                && street.starts_with(t.as_str())
        });
    hn_ok
        && (street_ok
            || street::contains_street(
                &street::street_words(&text.join(" ")),
                &street::street_words(osm_street),
            ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn containment_check() {
        let osm = [("addr:street", "Zürcherstrasse"), ("addr:housenumber", "4")];
        let yes = |t: &[(&str, &str)]| osm_address_in_atp_text(t, &osm);
        assert!(yes(&[("addr:full", "Zürcherstrasse 4, 8640 Rapperswil")]));
        assert!(yes(&[("addr:street_address", "ZURCHERSTRASSE 4")]));
        assert!(yes(&[("addr:street_address", "Zürcherstr. 4")]));
        assert!(yes(&[
            ("addr:street", "Zürcherstrasse"),
            ("addr:housenumber", "4")
        ]));
        assert!(!yes(&[("addr:full", "Zürcherstrasse 6, 8640 Rapperswil")]));
        assert!(!yes(&[("addr:full", "Bahnhofstrasse 4, 8640 Rapperswil")]));
        let osm_b = [("addr:street", "Mythenquai"), ("addr:housenumber", "349-B")];
        assert!(osm_address_in_atp_text(
            &[("addr:street_address", "Mythenquai 349b")],
            &osm_b
        ));
    }

    #[test]
    fn abbreviations() {
        let osm = [
            ("addr:street", "West Lloyd Expressway"),
            ("addr:housenumber", "4850"),
        ];
        assert!(osm_address_in_atp_text(
            &[("addr:street_address", "4850 W Lloyd Expy")],
            &osm
        ));
        assert!(!osm_address_in_atp_text(
            &[("addr:street_address", "4850 E Lloyd Expy")],
            &osm
        ));
        let osm = [("addr:street", "Lange Straße"), ("addr:housenumber", "10")];
        assert!(osm_address_in_atp_text(
            &[("addr:street", "Lange Strasse"), ("addr:housenumber", "10")],
            &osm
        ));
    }
}
