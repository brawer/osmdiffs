//! Address parsing for matching AllThePlaces features against
//! OpenStreetMap.
//!
//! Two things live here. [osm_address_in_atp_text] is a cheap,
//! format-agnostic check that OSM's `addr:street` and
//! `addr:housenumber` appear in the address text of an ATP feature;
//! it needs no parsing ([containment]). Everything else splits a
//! one-line address, as ATP gives in `addr:street_address` or
//! `addr:full`, into street, house number and the other parts of an
//! address, for
//! [brawer/osmdiffs#1158](https://github.com/brawer/osmdiffs/issues/1158).
//! The entry point is [split_street_address] ([split]); `conflate`
//! then calls the country-specific helpers below when it looks up the
//! street in OSM. See `docs/notes/2026-12-08-address-splitting.md` and
//! `docs/notes/2026-12-11-address-formats.md`.
//!
//! Each submodule handles one rule, one part of an address, or one
//! country, region or script; the helpers that several of them share
//! are in [text]. Only the items that code outside this module needs
//! are re-exported here, next to the module they come from.

mod containment;
mod text;
pub(crate) use containment::fold_tokens;
pub use containment::osm_address_in_atp_text;

// General splitting rules, tried for every line; see [split_street_address].
mod corner;
mod host;
mod milestone;
mod nonumber;
mod split;
mod unparsed;
pub(crate) use corner::{Crossing, split_two_streets};
pub(crate) use host::host_before_street;
pub(crate) use milestone::{
    greek_km_number, hungarian_road_ref, ref_key, ref_keys, road_names, split_greek_milestone,
    tidy_milestone,
};
pub(crate) use nonumber::{NoNumber, split_no_number};
pub(crate) use split::{SplitAddress, is_dotted_letter, split_street_address};
pub(crate) use unparsed::unparsed;

// Parts of an address besides street and house number.
mod floor;
mod pobox;
mod postcode;
mod tail;
mod unit;
pub(crate) use floor::{BRAZILIAN_FLOOR_WORDS, floors, floors_with, named_floors};
pub(crate) use pobox::{Found as PostBoxFound, Kind as PostBoxKind, PostBox, post_boxes};
pub(crate) use postcode::{osm_postcode, postcodes};
pub(crate) use tail::{TailKind, tail_units, unit_tail};
pub(crate) use unit::{
    Unit, bare_units, buildings, canadian_unit_civic, hash_units, numbered, osm_unit, unit_labels,
    units, units_in_sequence, units_with,
};

// Streets in the United States and Canada.
mod highway;
mod loose;
mod quebec;
mod side;
pub(crate) use highway::highway;
pub(crate) use loose::loose_key;
pub(crate) use quebec::same_french_street;
pub(crate) use side::{base as street_base, directions, only_directions, side as street_side};

// Countries, regions and scripts, in alphabetical order. Most of these
// handle lines the general rules don't take apart, or streets that
// AllThePlaces spells otherwise than OSM.
mod australian;
mod benelux;
mod colombian;
mod cyrillic;
mod czech;
mod danish;
mod finnish;
mod french;
mod georgian;
mod german;
mod greek;
mod hungarian;
mod icelandic;
mod indian;
mod iranian;
mod irish;
mod israeli;
mod italian;
mod japanese;
mod korean;
mod latvian;
mod malay;
mod microdistrict;
mod parcel;
mod polish;
mod portuguese;
mod romanian;
mod scandinavian;
mod taiwanese;
mod turkish;
pub(crate) use australian::{
    AustralianSplit, australian_house_number, australian_splits, australian_unit_number,
};
pub(crate) use benelux::{
    BELGIAN_BOX_WORDS, BeneluxKey, benelux_house_number, benelux_splits, bilingual_names,
};
pub(crate) use colombian::{colombian_street_names, split_colombian};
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
pub(crate) use french::{
    bare_name, letter_before_street, number_and_street, several_numbers, street_before_tail,
    street_without_number, untyped_street, with_letter, without_city, without_lieu_dit,
    without_particles, without_street_type,
};
pub(crate) use georgian::{
    georgian_house_number, georgian_key, georgian_streets, georgian_village, is_georgian_street,
    microdistrict_building as georgian_microdistrict_building,
    microdistrict_key as georgian_microdistrict_key, names_district as names_georgian_district,
    same_georgian_street, same_microdistrict as same_georgian_microdistrict,
};
pub(crate) use german::{austrian_door, austrian_doors, compound_key, street_number_head};
pub(crate) use greek::{
    greek_key, greek_road_key, greek_road_within, greek_street_parts, greek_street_within,
    same_greek_road, same_greek_street, split_greek_line,
};
pub(crate) use hungarian::{
    MAX_EXTRA_WORDS as HUNGARIAN_EXTRA_WORDS, hungarian_street_only, hungarian_tails,
    other_hungarian_type, same_hungarian_street, same_hungarian_type,
};
pub(crate) use icelandic::{icelandic_dative, icelandic_street_part};
pub(crate) use indian::{Style, is_indian_postcode, landmark_localities, landmark_streets};
pub(crate) use iranian::{
    fold_char as persian_fold_char, has_arabic, iranian_address, iranian_street_distance,
    is_arabic_letter,
};
pub(crate) use irish::{IrishSplit, irish_splits};
pub(crate) use israeli::{
    IsraeliFit, IsraeliSplit, israeli_house_number, israeli_street, israeli_street_part,
};
pub(crate) use italian::{
    italian_street_number_head, italian_street_without_number, same_italian_street,
};
pub(crate) use japanese::{district_start, explicit_numbers, japanese_key, short_numbers};
pub(crate) use korean::{has_hangul, korean_addresses};
pub(crate) use latvian::same_latvian_street;
pub(crate) use malay::{malay_splits, same_malay_street};
pub(crate) use microdistrict::{microdistrict_key, same_microdistrict};
pub(crate) use parcel::Parcel;
pub(crate) use polish::{polish_flat, polish_postcode, polish_street_head, same_polish_street};
pub(crate) use portuguese::{
    PORTUGUESE_BLOCK_WORDS, PORTUGUESE_BUILDING_WORDS, PORTUGUESE_PLOT_WORDS,
    PORTUGUESE_UNIT_WORDS, PortugueseLine, PortugueseName, after_short_postcode, is_town_centre,
    later_streets, number_after_km, number_after_street_number, numbered_road,
    portuguese_numbered_road, portuguese_ref_key, second_number, split_portuguese,
    without_thousands_dot,
};
pub(crate) use romanian::{
    romanian_house_number, romanian_street_core, romanian_street_type, romanian_street_types,
    split_romanian,
};
pub(crate) use scandinavian::{
    glued_house_number, same_scandinavian_street, scandinavian_street_key,
};
pub(crate) use taiwanese::{
    ascii_number, numbered_english_streets, taiwanese_addresses, taiwanese_key,
    taiwanese_neighbourhood, taiwanese_place_in, taiwanese_street_in,
};
pub(crate) use turkish::{
    mend_turkish_street, neighbourhood_base, neighbourhood_key, turkish_neighbourhood,
    turkish_street_key, turkish_title_case,
};
