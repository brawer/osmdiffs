//! The `address` column of `conflated.parquet`: the street and house
//! number of an AllThePlaces feature, spelled as OpenStreetMap spells
//! the street. Stage 4 of
//! [brawer/osmdiffs#1158](https://github.com/brawer/osmdiffs/issues/1158);
//! see `docs/notes/2026-12-08-address-splitting.md`.
//!
//! The ATP address is split into street and house number
//! ([split_street_address]), and the street is looked up among the
//! streets of OSM around the feature (the street-name index that
//! `import_osm` builds). The column is filled only when exactly one
//! nearby street has that name; it then holds `addr:street` as the
//! street's `name` in OSM, and `addr:housenumber` as ATP gives it.
//!
//! A Turkish address also names its neighbourhood (*mahalle*), as in
//! `Kiremitli Mah. Atatürk Cad. No:12`. If OSM knows a neighbourhood of
//! that name nearby (the neighbourhood-name index of `import_osm`), the
//! column also holds `addr:neighbourhood`, spelled as OSM spells it.
//!
//! A Bulgarian block address, as in `ж.к. Люлин 6, бл. 612`, has no
//! street. If the feature lies in an estate of that name in the
//! admin-unit table, or near a place node of that name, the column
//! holds `addr:place`, as OSM spells the estate, and `addr:housenumber`
//! as `бл. 612`; see [Streets::find_estate]. A block on a street, as in
//! `ул. Петко Каравелов, бл.20`, gives `addr:street` and the block in
//! `addr:housenumber`, as `бл. 20`.
//!
//! A microdistrict address, as in `Алматы, Микрорайон Коктем-2 19`,
//! has no street either. If a street of that name is nearby, the column
//! holds `addr:street`, as some mappers in Kazakhstan tag these; if
//! not, and the feature lies in a place of that name, or OSM's
//! addresses nearby have it as `addr:place`, the column holds
//! `addr:place`; see [Streets::find_microdistrict].
//! A Russian village without streets numbers its houses directly, as
//! in `деревня Мотяково, Деревня Мотяково 6а`. If the feature lies in
//! or near a village of that name, the column holds `addr:place`, as
//! OSM spells the village (mostly without `деревня`), and
//! `addr:housenumber`; see [Streets::find_village].
//!
//! A village in Germany, Austria or Switzerland may number its houses
//! without streets, as in `Rametzhofen 6`. If no street of that name is
//! nearby, but OSM's addresses nearby have it as `addr:place`, or a
//! place node or area has that name, the column holds `addr:place`, as
//! OSM spells it; see [Streets::find_numbered_village]. So may a
//! lieu-dit in France, as in `50 Lieu-dit Trélidan`, where only OSM's
//! addresses nearby count.
//!
//! In France, a street that isn't found as written is tried again
//! without what follows it without a comma (`1 Rue Jean Mermoz - 92500
//! Rueil-Malmaison`), with a letter before it given to the house number
//! (`52 B AVENUE DU MARECHAL FOCH` for `52 bis`), and without articles
//! and prepositions on both sides (`Boulevard Magenta` for `Boulevard
//! de Magenta`); a line that gives nothing is searched for a house
//! number and street after other text (`McDonald's 116 Boulevard Victor
//! Bordier`). See "France" in `docs/notes/2026-12-11-address-formats.md`.
//!
//! In Brazil and Portugal, a street that isn't found as written is tried
//! again without prepositions and titles and in simpler spelling (`R
//! IGREJA` for `Rua da Igreja`), and a line that gives nothing is split
//! again without a house number or with text after it; see
//! [Streets::find_portuguese] and [Streets::lookup_portuguese_rest].
//! If nothing else fits, the street may be one that only a single OSM
//! address names ([Streets::find_single_address_street]), or have
//! another type or a shortened name, if no other street nearby fits.
//! A block (*quadra*, `QD 15`) and plot (*lote*, `LT 9`) go to
//! `addr:block` and `addr:plot`
//! ([brawer/osmdiffs#1400](https://github.com/brawer/osmdiffs/issues/1400)).
//!
//! Units in a one-line address, such as `Shop 22` or `Ste 100`, go to
//! `addr:unit` ([units]), unless ATP gives `addr:unit` itself; then
//! ATP's goes there ([osm_unit]). Units keep their word, in one
//! spelling per word and language: `Ste 104` and ATP's `Suite 104` give
//! `Suite 104`, `LOJA 01` gives `Loja 01`, and `lokal 5` gives `lok. 5`
//! ([unit_labels]), so that the address can be formatted again
//! ([brawer/osmdiffs#1294](https://github.com/brawer/osmdiffs/issues/1294),
//! [brawer/osmdiffs#1301](https://github.com/brawer/osmdiffs/issues/1301)).
//! In the US and Canada, a bare `#100` right after the address goes
//! there too, as `100`
//! ([hash_units]), and in Canada the unit in front of a house number,
//! as in `250-1765 Sprucewood Ave` ([canadian_unit_civic]).
//! Several units, as in `Shop 7 & 8`, are separated by `;`. Floors,
//! such as `2. OG` or `Ground Floor`, go to `addr:floor` ([floors]),
//! as numbers written in the line, unless ATP gives `addr:floor`.
//!
//! A postcode in a one-line address, in a format of the country that
//! the feature lies in ([postcodes]), goes to `addr:postcode` unless
//! ATP gives `addr:postcode` itself. Names of places around the
//! feature, such as its city, suburb or state, count as understood
//! ([Streets::places_around]); see
//! [brawer/osmdiffs#1198](https://github.com/brawer/osmdiffs/issues/1198).
//!
//! A Japanese address, as in `静岡県袋井市上山梨４丁目１番１号`, has no
//! street but a district (町字), a block and a house number. If the
//! line writes the numbers in the explicit form `N番N号`, and ends
//! before them with the name of a district that OSM knows nearby
//! (the neighbourhood-name index), the column holds
//! `addr:neighbourhood` as OSM spells the district (`上山梨四丁目`),
//! `addr:block_number` and `addr:housenumber`. A short form, such as
//! `上山梨4-1-1` or `上山梨4丁目1-1`, may be land-lot numbers instead,
//! so it counts only if OSM has an address with that district and block
//! nearby (the house-number index); see [Streets::lookup_japanese] and
//! `docs/notes/2026-12-26-japanese-addresses.md`.
//!
//! A Taiwanese address, as in `新北市新店區安康路三段41號1樓`, is written
//! in Chinese order, from the city down, without spaces. If the line
//! before the house number ends with a street that OSM has nearby, in
//! the street-name or address-street index, possibly with a lane or
//! alley after it (`379巷`, `5弄`), the column holds `addr:street` as
//! OSM spells the street, with the lane and alley as OSM Taiwan writes
//! them (`暖暖街379巷`), `addr:housenumber` without `號` and `addr:floor`
//! (`1`, `B1`). If the line names the city or county and the district
//! that the feature lies in, by the admin-unit table, the column also
//! holds `addr:city` and `addr:district`, as OSM names the units
//! (`臺北市` for `台北市`). An address without a street, as in
//! `台東縣東河鄉都蘭村46鄰新社24號`, gets `addr:place` instead, if OSM's
//! addresses nearby have that place (`新社`) in `addr:place`.
//! Traditional characters are folded to simplified ones to
//! compare streets, so that ATP's `台灣大道` finds OSM's `臺灣大道`; see
//! [Streets::lookup_taiwanese] and
//! [brawer/osmdiffs#1362](https://github.com/brawer/osmdiffs/issues/1362).
//!
//! A Korean road-name address, as in `경기도 안산시 단원구 선부로 223
//! 1층`, is written from the province down, with spaces, and ends with
//! the road (`로`, `대로`, `길`, `번길`) and the building number (`223`,
//! `13-8`). If OSM has the road nearby, the column holds `addr:street`
//! as OSM spells it, without the space that some lines put before a
//! side road's number (`효령로55길` for `효령로 55길`), `addr:housenumber`,
//! and `addr:floor` (`1`, `B1`) for a floor right after the number.
//! Lot-number addresses (`신천동 712-7`) are left alone; see
//! [Streets::lookup_korean].
//!
//! `conflate` adds `addr:city` to a found address, spelled as OSM's own
//! addresses spell the city around the feature; see `city_names`.

use super::evidence::house_number;
use super::post_boxes::PostBoxCounts;
use super::warning::{Warning, osm_element};
use crate::matchers::address::same_latvian_street;
use crate::matchers::address::{
    AustralianSplit, IrishSplit, australian_house_number, australian_splits,
    australian_unit_number, irish_splits,
};
use crate::matchers::address::{
    BELGIAN_BOX_WORDS, BeneluxKey, benelux_house_number, benelux_splits, bilingual_names,
};
use crate::matchers::address::{
    BRAZILIAN_FLOOR_WORDS, Crossing, NoNumber, PORTUGUESE_BLOCK_WORDS, PORTUGUESE_BUILDING_WORDS,
    PORTUGUESE_PLOT_WORDS, PORTUGUESE_UNIT_WORDS, Parcel, PortugueseLine, PortugueseName,
    SplitAddress, TailKind, Unit, after_short_postcode, austrian_door, austrian_doors, bare_name,
    bare_units, block_number, buildings, canadian_unit_civic, compound_key, directions,
    district_start, estate_key, explicit_numbers, floors, floors_with, georgian_house_number,
    georgian_key, georgian_streets, greek_key, greek_km_number, greek_road_key, greek_road_within,
    greek_street_parts, greek_street_within, hash_units, highway, host_before_street,
    icelandic_dative, icelandic_street_part, is_town_centre, japanese_key, later_streets,
    letter_before_street, loose_key, malay_splits, mend_turkish_street, microdistrict_key,
    named_floors, neighbourhood_base, neighbourhood_key, number_after_km,
    number_after_street_number, number_and_street, numbered, numbered_road, only_directions,
    osm_house_number, osm_postcode, osm_unit, portuguese_numbered_road, portuguese_ref_key,
    postcodes, ref_key, ref_keys, road_names, same_french_street, same_georgian_street,
    same_greek_road, same_greek_street, same_malay_street, same_microdistrict, second_number,
    several_numbers, short_numbers, split_greek_line, split_greek_milestone, split_no_number,
    split_portuguese, split_street_address, split_two_streets, street_base, street_before_tail,
    street_number_head, street_side, street_without_number, tail_units, tidy_milestone,
    turkish_neighbourhood, turkish_title_case, unit_labels, unit_tail, units, units_in_sequence,
    units_with, unparsed, untyped_street, village_key, with_letter, without_city, without_lieu_dit,
    without_particles, without_street_type, without_thousands_dot,
};
use crate::matchers::address::{
    HUNGARIAN_EXTRA_WORDS, czech_numbers, hungarian_tails, number_then_village,
    other_hungarian_type, polish_flat, polish_postcode, polish_street_head, same_czech_street,
    same_hungarian_street, same_hungarian_type, same_polish_street, strip_conscription_marker,
};
use crate::matchers::address::{
    IsraeliFit, IsraeliSplit, israeli_house_number, israeli_street, israeli_street_part,
};
use crate::matchers::address::{PostBoxFound, post_boxes};
use crate::matchers::address::{
    ascii_number, taiwanese_addresses, taiwanese_neighbourhood, taiwanese_place_in,
    taiwanese_street_in,
};
use crate::matchers::address::{
    colombian_street_names, romanian_house_number, romanian_street_core, romanian_street_type,
    romanian_street_types, split_colombian, split_romanian,
};
use crate::matchers::address::{
    danish_floor, danish_house_number_floor, danish_post_towns, danish_street_keys,
    same_danish_street,
};
use crate::matchers::address::{
    finnish_apartment, nordic_street_without_number, two_streets, without_estonian_street_type,
};
use crate::matchers::address::{
    glued_house_number, same_scandinavian_street, scandinavian_street_key,
};
use crate::matchers::address::{has_arabic, iranian_address, iranian_street_distance};
use crate::matchers::address::{has_hangul, korean_addresses};
use crate::matchers::address::{indian_localities, indian_streets, is_indian_postcode};
use crate::matchers::street::{
    StreetWords, has_shortened_words, is_unspaced, match_key, name_words,
    same_but_trailing_direction, same_shortened_street, same_words, street_key,
};
use crate::pipeline::osm::{PLACE_COARSE_LEVEL, PLACE_FINE_LEVEL};
use crate::places::Place;
use crate::tables::{AdminLookupStats, AdminTable, AdminUnit, STREET_CELL_LEVEL, StreetTable};
use crate::utils::countries::country;
use s2::cellid::CellID;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

/// How many cut street names each thread keeps; see [Streets::key].
/// `conflate` works in spatial order, so nearby features ask for the
/// same streets, and a cache this size holds the streets of a few
/// cells. It is cleared when full. A cut name takes about 0.7 KB of
/// heap, so this costs about 3.5 MB per thread. With 200,000 names,
/// the caches of v0.9.8's six threads took about 1.2 GiB of heap.
/// Measured on Brazil Sudeste, the densest region we tried, 5,000
/// names hit 85.5% of lookups against 89.6% for 200,000, at the same
/// speed; below 1,000 names, the hit rate collapses, and without a
/// cache the street lookups take twice as long. See "Memory: the
/// street-name cache" in `docs/notes/2026-12-08-address-splitting.md`.
const KEY_CACHE_SIZE: usize = 5_000;

thread_local! {
    /// The [street_key] of names in the street table, by the address
    /// of the name in the memory-mapped table.
    static KEYS: RefCell<HashMap<usize, Rc<StreetWords>>> = RefCell::new(HashMap::new());
}

/// What became of the address of one ATP feature; see [Streets::lookup].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Lookup {
    /// The feature has no `addr:street`, `addr:street_address` or
    /// `addr:full`.
    NoAddress,
    /// The address names a street corner, but its two streets couldn't
    /// be told apart.
    Corner,
    /// No street and house number were found in the address.
    Unsplit,
    /// No street nearby has the name of the address's street.
    NoStreet,
    /// Several streets nearby, with different names, match.
    Ambiguous,
    /// Exactly one street nearby matches: the address as OSM would
    /// tag it.
    Found(Vec<(String, String)>),
}

/// The `address` of one ATP feature in `conflated.parquet`.
#[derive(
    Clone, Debug, PartialEq, Eq, deepsize::DeepSizeOf, serde::Deserialize, serde::Serialize,
)]
pub(super) struct Address {
    /// The address as OSM would tag it.
    pub(super) tags: Vec<(String, String)>,
    /// The one-line address that `tags` were split from, or `None` if
    /// ATP gave `addr:street` and `addr:housenumber` apart.
    pub(super) line: Option<String>,
    /// The parts of `line` that went into none of `tags`, and aren't
    /// the feature's city, postcode or such either; see [unparsed].
    pub(super) unparsed: Vec<UnparsedPart>,
    /// What a reviewer should check before taking `tags`, such as
    /// [SIDE_CONFLICT]; mostly empty. They go into the `warnings`
    /// column of the row.
    pub(super) warnings: Vec<Warning>,
}

/// Warning: the street's side, a direction after its type, isn't in
/// the address, and the address names another direction that went
/// into no tag, as `2836 Memorial Drive, SE` for `Memorial Drive NE`.
/// Its params are the directions that the address names, such as `SE`.
pub(super) const SIDE_CONFLICT: &str = "side_conflict";

/// Warning: the unit in `addr:unit` was a comma part of nothing but a
/// number or letter, as `105` in `1501 50 Ave, 105`, which is most
/// likely a unit but might be something else, such as a store number
/// ([bare_units]). Its params are the parts as written, such as `105`.
pub(super) const UNIT_GUESSED: &str = "unit_guessed";

/// Warning: the street was found by its name alone ([loose_key]), and
/// its directions differ from the address's: `Troy Road` for `594 N.
/// Troy Road`, or `North Franklin Street` for `600 Franklin St.`. It
/// may be another street of the name, one that OSM doesn't know or
/// that is farther away. Its params are the directions that the
/// address gives, such as `N`; none if it gives none.
pub(super) const DIRECTION_DIFFERS: &str = "direction_differs";

/// The key under which a lookup puts the code of a warning among the
/// tags that it found, for [Streets::lookup_used] to take out.
const WARNING_TAG: &str = "\u{0}warning";

/// Warning: the street's side isn't in the address, and a street of
/// the same name with another side, or with none, is within about 2
/// km, as `Main Street SE` near the `Main Street S` that we found for
/// `2700 Main Street`. Its params are the OSM elements of those
/// streets, one for each name, such as `way/123`, nearest first; none
/// if OSM knows them only from the `addr:street` of its addresses.
pub(super) const SIDE_NEARBY: &str = "side_nearby";

impl Address {
    /// [Address::unparsed] as run lengths in code points of `line`,
    /// alternating between understood and unparsed, starting with
    /// understood: `[4, 2, 5]` says that code points 4..6 and 11 to
    /// the end are unparsed. The last run is left out, so the list ends
    /// with an unparsed run unless that one goes to the end of the
    /// line. Empty if all of the line was understood.
    pub(super) fn unparsed_runs(&self) -> Vec<u32> {
        let len = self.line.as_deref().map_or(0, |l| l.chars().count() as u32);
        let mut runs = Vec::with_capacity(2 * self.unparsed.len());
        let mut at = 0;
        for part in &self.unparsed {
            runs.push(part.start - at);
            if part.end < len {
                runs.push(part.end - part.start);
            }
            at = part.end;
        }
        runs
    }
}

/// A part of [Address::line] that wasn't understood: a slice of the
/// line, and its offsets in Unicode code points.
#[derive(
    Clone, Debug, PartialEq, Eq, deepsize::DeepSizeOf, serde::Deserialize, serde::Serialize,
)]
pub(super) struct UnparsedPart {
    pub(super) text: String,
    pub(super) start: u32,
    pub(super) end: u32,
}

/// Tags of an ATP feature whose values, found in its one-line
/// address, count as understood: `8001 Zürich` in `Hauptstrasse 5,
/// 8001 Zürich` with `addr:postcode=8001` and `addr:city=Zürich`.
const KNOWN_KEYS: &[&str] = &[
    "addr:city",
    "addr:country",
    "addr:county",
    "addr:district",
    "addr:neighbourhood",
    "addr:postcode",
    "addr:province",
    "addr:state",
    "addr:suburb",
];

/// Codes of Canadian provinces that AllThePlaces' lines write
/// otherwise than Canada Post, and the codes of today, which OSM's
/// provinces have as `ref`: `PQ`, Québec's code before Canada Post
/// changed it to `QC` (`td_bank` still writes it), `NF`, Newfoundland's
/// before the province became Newfoundland and Labrador in 2001, and
/// `OT` for Ontario, which is no code at all, but which `gong_cha`
/// writes. One counts as understood in a line if the province around
/// the feature has the code of today, or if AllThePlaces gives it in
/// `addr:state` or `addr:province`; see
/// [brawer/osmdiffs#1274](https://github.com/brawer/osmdiffs/issues/1274).
const OLD_PROVINCE_CODES: &[(&str, &str)] = &[("PQ", "QC"), ("NF", "NL"), ("OT", "ON")];

/// The code of today for `name`, if it is one of the
/// [OLD_PROVINCE_CODES], in any letter case: `QC` for `PQ` and `P.Q.`.
fn current_province_code(name: &str) -> Option<&'static str> {
    let code: String = name.chars().filter(|c| *c != '.').collect();
    OLD_PROVINCE_CODES
        .iter()
        .find(|(old, _)| old.eq_ignore_ascii_case(&code))
        .map(|(_, current)| *current)
}

/// Counts of [Lookup] outcomes, and of how found addresses compare
/// with the address of the matched OSM feature, for the run log.
#[derive(Default)]
pub(super) struct Counts {
    no_address: AtomicU64,
    corner: AtomicU64,
    unsplit: AtomicU64,
    no_street: AtomicU64,
    ambiguous: AtomicU64,
    found: AtomicU64,
    /// Street lookups that found nothing in the street-name index, but
    /// one street in the address-street index. One address may count
    /// more than once, as for a corner.
    addr_street: AtomicU64,
    /// Street lookups that found a numbered highway written in another
    /// way; see [Streets::find_highway].
    highway: AtomicU64,
    /// Street lookups that found a street but for a direction after
    /// its type; see [Streets::find_without_side].
    without_side: AtomicU64,
    /// Street lookups that found a street in the other word order, as
    /// in Québec; see [Streets::find_french_order].
    french_order: AtomicU64,
    /// Street lookups in France that found a street once the articles
    /// and prepositions were left out on both sides (`Boulevard
    /// Magenta` for `Boulevard de Magenta`); see
    /// [Streets::find_without_particles].
    french_particles: AtomicU64,
    /// Found in France once what follows the street without a comma was
    /// cut off (`Rue Jean Mermoz - 92500 Rueil-Malmaison`); see
    /// [street_before_tail].
    french_tail: AtomicU64,
    /// Found in France with a letter before the street that belongs to
    /// the house number (`52 B AVENUE DU MARECHAL FOCH`); see
    /// [letter_before_street].
    french_letter: AtomicU64,
    /// Found in France from a house number and street after other text
    /// (`McDonald's 116 Boulevard Victor Bordier`); see
    /// [number_and_street].
    french_inside: AtomicU64,
    /// Found in Germany, Austria, Switzerland or Liechtenstein from a
    /// street and house number with other text after them, without a
    /// comma (`Wiener Straße 3 Top 16A`); see [street_number_head].
    german_head: AtomicU64,
    /// Found in the Netherlands, Belgium or Luxembourg from a line
    /// that the general rules don't take apart (`Luikersteenweg 151 bus
    /// 25`, `Dorpsstraat 37 37`, `Rijksweg A2 75`); see [benelux_splits].
    benelux_split: AtomicU64,
    /// Found in Australia from a line that the general rules don't
    /// take apart (`Shop 1122, Westfield Shopping Centre 1151 Creek
    /// Rd`, `Unit 7/24 Kent Way`, `95 Murray St Gawler SA 5118`); see
    /// [australian_splits].
    australian_split: AtomicU64,
    /// Of these, a street without a house number (`Shop 39A, Benjamin
    /// Way`, `Lot 85 Deviation Road`).
    australian_street_only: AtomicU64,
    /// Australian house numbers with a unit before a slash (`4/70`),
    /// split into `addr:unit` and `addr:housenumber`; see
    /// [australian_unit_number].
    australian_unit: AtomicU64,
    /// Found in Iran from a Persian line, as [iranian_address] takes it
    /// apart: the street the place is on, among the streets and
    /// landmarks around it (`میدان امام حسین، خیابان معلم، جنب
    /// آموزشگاه شاهد`).
    iranian_street: AtomicU64,
    /// Of these, with a house number after `پلاک` (`پلاک 126`).
    iranian_housenumber: AtomicU64,
    /// Of these, a street found only by [iranian_street_distance], with
    /// another type or without a title (`خیابان جام جم` for `بلوار جام
    /// جم`, `خیابان بهشتی` for `شهید بهشتی`).
    iranian_loose: AtomicU64,
    /// Addresses found in Ireland by [irish_splits].
    irish_split: AtomicU64,
    /// ... of these, those without a house number.
    irish_street_only: AtomicU64,
    /// Irish streets found by [Self::find_irish_street], without an
    /// apostrophe or with `Upper` or `Lower` first.
    irish_respelled: AtomicU64,
    /// Found in Malaysia, Singapore, Brunei or Indonesia from a line
    /// that the general rules don't take apart (`No. 5, Jalan Sejambak
    /// 14`, `Blk 26 Teck Whye Lane, #01-180`, `Jalan Sambu, Pandau
    /// Hilir`); see [malay_splits].
    malay: AtomicU64,
    /// Found in Malaysia, Singapore, Brunei or Indonesia with a street
    /// that OSM names with other titles or initials (`Jl. A. Yani` for
    /// `Jalan Jenderal Ahmad Yani`); see [same_malay_street].
    malay_street: AtomicU64,
    /// Found in the Netherlands, Belgium or Luxembourg with a street
    /// that OSM spells otherwise (`Burg. Keyzerweg` for `Burgemeester
    /// Keijzerweg`); see [Streets::find_benelux_street].
    benelux_street: AtomicU64,
    /// Found in Germany, Austria, Switzerland or Liechtenstein with a
    /// compound name written apart or together (`Weblinger Gürtel` for
    /// `Weblingergürtel`); see [Streets::find_compound_street].
    compound: AtomicU64,
    /// Found from two streets in ATP's `addr:street`, with its
    /// `addr:housenumber` given apart (`Thywissenstr./Ridderstr.` and
    /// `1`), as a corner; see [split_two_streets].
    street_tag_corner: AtomicU64,
    /// Found in France with two house numbers (`19 et 21 rue du Mont
    /// Valérien`), given as a list (`19;21`) or a range (`7-9` for `7 à
    /// 9`); see [several_numbers].
    french_several: AtomicU64,
    /// Found in France as a street without a house number (`PLACE DE
    /// LA MAIRIE`); see [street_without_number].
    french_no_number: AtomicU64,
    /// Found in France as a street without its type (`de la
    /// resistance`), and without a house number; see [untyped_street].
    french_untyped: AtomicU64,
    /// Streets in Brazil and Portugal found without prepositions, in
    /// another spelling, or with their type twice.
    portuguese: AtomicU64,
    /// Lines in Brazil and Portugal that only their own rules split.
    portuguese_rest: AtomicU64,
    /// Of these, the ones whose street lacks its type.
    portuguese_untyped: AtomicU64,
    /// Lines in Colombia that their own rules split; see
    /// [Streets::lookup_colombian].
    colombian: AtomicU64,
    /// Of these, the ones whose street OSM names otherwise than the
    /// line: `Carrera 7` for `Avenida Carrera 7`, `Calle 19 A` for
    /// `Calle 19A`.
    colombian_other_name: AtomicU64,
    /// Lines in Colombia that their own rules split, but whose street
    /// wasn't found near them.
    colombian_no_street: AtomicU64,
    /// Lines in Romania that only their own rules split; see
    /// [Streets::lookup_romanian].
    romanian: AtomicU64,
    /// Of these, the ones whose street lacks its type.
    romanian_untyped: AtomicU64,
    /// Of these, the ones with a village and no street.
    romanian_village: AtomicU64,
    /// Streets in Romania found with another type than written, or
    /// none; see [Streets::find_romanian].
    romanian_other_type: AtomicU64,
    /// Two house numbers in Brazil and Portugal, given as a range or
    /// both; see [second_number].
    portuguese_several: AtomicU64,
    /// Lines in India whose street only the Indian rule finds, among
    /// shops, landmarks and localities; see [indian_streets].
    indian_rest: AtomicU64,
    /// Of these, the ones with a house number too.
    indian_housenumber: AtomicU64,
    /// Lines in India without a street that name a village that OSM
    /// has nearby, which went into `addr:place`; see
    /// [indian_localities].
    indian_place: AtomicU64,
    /// Lines in India that name a suburb, quarter or neighbourhood that
    /// OSM has nearby, which went into `addr:suburb`, with a street or
    /// without.
    indian_suburb: AtomicU64,
    /// Of [Self::portuguese_rest], the lines in Portugal with a name
    /// before the street; see [later_streets].
    portuguese_after_name: AtomicU64,
    /// Streets in Brazil and Portugal whose name ends in what was taken
    /// for the house number; see [number_after_street_number].
    portuguese_street_number: AtomicU64,
    /// Lines in Portugal on a road named by its number, with a house
    /// number; see [portuguese_numbered_road].
    portuguese_road: AtomicU64,
    /// Streets in Brazil and Portugal found with another type, as
    /// [PortugueseName::other_type] compares them.
    portuguese_other_type: AtomicU64,
    /// Streets in Brazil and Portugal found from a shortened name, as
    /// [PortugueseName::shortened] compares them.
    portuguese_shortened: AtomicU64,
    /// Streets in Brazil and Portugal found only as the `addr:street`
    /// of a single OSM address; see
    /// [Streets::find_single_address_street].
    single_addr_street: AtomicU64,
    /// Street lookups in Greece that found a street with or without
    /// its type, in another case, with an initial for a first name, or
    /// in Latin letters; see [Streets::find_greek].
    greek: AtomicU64,
    /// Greek corner addresses found; see [Streets::lookup_greek_corner].
    greek_corner: AtomicU64,
    /// Greek roads between towns found for an address on a road and
    /// kilometre; see [Streets::find_greek_road].
    greek_road: AtomicU64,
    /// Greek streets found as a part of what was written, after a town
    /// and a dash or without a note in brackets; see [greek_street_parts].
    greek_part: AtomicU64,
    /// Street lookups that found a street with another type or
    /// direction, or without one; see [Streets::find_loose].
    loose: AtomicU64,
    /// Street lookups that found a street once a unit or floor after it
    /// was taken off, as in `401 Main St 200`; see [unit_tail].
    unit_tail: AtomicU64,
    /// Found addresses with the warning [DIRECTION_DIFFERS].
    direction_differs: AtomicU64,
    /// Found addresses with the warning [SIDE_CONFLICT].
    side_conflict: AtomicU64,
    /// Found addresses with the warning [SIDE_NEARBY].
    side_nearby: AtomicU64,
    /// Found, and the matched OSM feature has `addr:street` and
    /// `addr:housenumber` that are the same.
    osm_same: AtomicU64,
    /// ... where OSM's `addr:street` differs.
    osm_other_street: AtomicU64,
    /// ... where only OSM's `addr:housenumber` differs.
    osm_other_housenumber: AtomicU64,
    /// Found a block in a housing estate, with `addr:place`.
    block: AtomicU64,
    /// A block in a housing estate whose estate wasn't found.
    block_no_estate: AtomicU64,
    /// Found a block on a street, with `addr:street`.
    street_block: AtomicU64,
    /// A block on a street whose street wasn't found.
    street_block_no_street: AtomicU64,
    /// Found a Bulgarian street only without `ул.`, as OSM names it.
    bulgarian_untyped: AtomicU64,
    /// Found in a microdistrict, with `addr:street` for a street of
    /// its name nearby.
    microdistrict_street: AtomicU64,
    /// ... or with `addr:place`.
    microdistrict_place: AtomicU64,
    /// A microdistrict that wasn't found.
    microdistrict_not_found: AtomicU64,
    /// Found a village and house number without a street, with
    /// `addr:place`; see [Streets::find_village].
    place: AtomicU64,
    /// ... with `addr:street` instead, as no village of that name was
    /// found, but a street was.
    place_as_street: AtomicU64,
    /// A village and house number whose village wasn't found, nor a
    /// street of its name.
    place_unknown: AtomicU64,
    /// Found in Germany, Austria, Switzerland, Liechtenstein or France
    /// with `addr:place`, as a street that OSM doesn't know, but a village
    /// of its name: `Rametzhofen 6`; see [numbers_houses_by_place].
    village: AtomicU64,
    /// Found in Czechia or Slovakia with `addr:place`, for a line that
    /// names no street that OSM has nearby, but a village whose name
    /// OSM's addresses nearby give as `addr:place`; see
    /// [Streets::find_addr_place].
    czech_place: AtomicU64,
    /// Found in Czechia or Slovakia with `addr:conscriptionnumber` and
    /// `addr:streetnumber`, from a house number such as `1503/9`.
    czech_numbers: AtomicU64,
    /// Found in Czechia or Slovakia with or without `ul.` or a title,
    /// or with initials; see [Streets::find_czech_street].
    czech_street: AtomicU64,
    /// Streets found in Poland with or without a street type, titles
    /// or first names; see [Streets::find_polish_street].
    polish_street: AtomicU64,
    /// Polish house numbers with a flat after a slash; see [polish_flat].
    polish_flat: AtomicU64,
    /// Polish postcodes where a house number would be; see
    /// [polish_postcode].
    polish_postcode: AtomicU64,
    /// Polish lines with the town after the house number; see
    /// [Streets::lookup_polish_head].
    polish_head: AtomicU64,
    /// Found in Czechia or Slovakia once the first parts of the line,
    /// such as `Praha 10, Záběhlice`, were left out.
    czech_tail: AtomicU64,
    /// Found in Hungary with another type of the same kind, without a
    /// type, or with first names shortened or left out; see
    /// [Streets::find_hungarian_street].
    hungarian_street: AtomicU64,
    /// Found in Hungary with the very type of the line, where the usual
    /// matching found another or several; see
    /// [Streets::find_hungarian_type].
    hungarian_type: AtomicU64,
    /// Found in Hungary once the first parts of the line, such as
    /// `8000 Székesfehérvár`, were left out.
    hungarian_tail: AtomicU64,
    /// Found in Finland with a staircase or apartment after the house
    /// number, as in `Pengerkatu 11 A 2`; see [finnish_apartment].
    finnish_apartment: AtomicU64,
    /// Found in Finland, Estonia, Sweden or Norway from one half of a
    /// line that joins two streets, or two names of a street, as in
    /// `Utintie 88 / Lennostontie 2`; see [two_streets].
    two_streets: AtomicU64,
    /// Of these, the other half named another street nearby, which
    /// went into `addr:street:corner`.
    two_streets_corner: AtomicU64,
    /// Found in Finland, Estonia, Sweden or Norway as a street without
    /// a house number, as in `Aittatie`; see
    /// [nordic_street_without_number].
    nordic_no_number: AtomicU64,
    /// Found in Estonia once `tn` or `tänav` was left out, as in `Pikk
    /// tn 18a`; see [without_estonian_street_type].
    estonian_untyped: AtomicU64,
    /// Found in Sweden or Norway with another spelling of the street
    /// type or name, as in `Industrivegen` for `Industriveien` or
    /// `Aslak Boltsgt.` for `Aslak Bolts gate`; see
    /// [Streets::find_scandinavian_street].
    scandinavian_spelling: AtomicU64,
    /// Found in Denmark with another spelling of the street, as in
    /// `Oestergade` for `Østergade` or `Gl. Køgelandevej` for `Gammel
    /// Køge Landevej`; see [Streets::find_danish_street].
    danish_spelling: AtomicU64,
    /// Lines in Denmark with a floor after the house number, as in
    /// `Algade 6, st. tv.` or `Bredgade 25, 1. sal`; see [danish_floor].
    danish_floor: AtomicU64,
    /// Lines in Denmark with the town of a postal district after the
    /// postcode, as in `8000 Aarhus C`; see [danish_post_towns].
    danish_post_town: AtomicU64,
    /// Streets found in Iceland in the dative case, as in `Kringlunni
    /// 4-12` for `Kringlan`; see [icelandic_dative].
    icelandic_dative: AtomicU64,
    /// Lines in Georgia split by [georgian_streets], as in `ბათუმი,
    /// რუსთაველის ქ. 28` or `ილია ჭავჭავაძის N43`; see
    /// [Streets::lookup_georgian].
    georgian_line: AtomicU64,
    /// Streets found in Georgia with the type shortened or left out,
    /// the first name left out or shortened, or in another case, as in
    /// `რუსთაველის ქ.` for `შოთა რუსთაველის ქუჩა`; see
    /// [same_georgian_street].
    georgian_street: AtomicU64,
    /// Streets found in Israel or Palestine as [israeli_street] folds
    /// their names, as in `Sheinkin St` for `Shenkin` or `רחוב הרצל`
    /// for `הרצל`; see [Streets::find_israeli].
    israeli_street: AtomicU64,
    /// Streets found in Latvia without their type, with an English
    /// type or with a first name shortened or left out, as in `Maskavas
    /// 240`, `Stacijas Street 13B` or `Kr. Barona iela 4`; see
    /// [same_latvian_street].
    latvian_street: AtomicU64,
    /// Found outside Czechia and Slovakia with initials or words cut
    /// short; see [Streets::find_shortened_street].
    shortened: AtomicU64,
    /// Found in Czechia or Slovakia with a single house number, to which
    /// an OSM address on that street nearby gave the other number; see
    /// [Streets::find_house_number].
    czech_other_number: AtomicU64,
    /// ... or with a single number that OSM's addresses nearby have
    /// both as one's `addr:streetnumber` and another's
    /// `addr:conscriptionnumber`, so it stays alone.
    czech_number_ambiguous: AtomicU64,
    /// Found in Czechia or Slovakia with both numbers, in the order
    /// that OSM's addresses on that street nearby have them, which is
    /// the other way round: `218/669` for OSM's `669/218`.
    czech_swapped: AtomicU64,
    /// Found with `addr:place`, and the matched OSM feature has the
    /// same `addr:place`.
    osm_same_place: AtomicU64,
    /// ... or another `addr:place`.
    osm_other_place: AtomicU64,
    /// Found on a road and kilometre, with `addr:milestone`.
    milestone: AtomicU64,
    /// ... and the matched OSM feature has the same `addr:street`.
    milestone_osm_same_street: AtomicU64,
    /// ... or another `addr:street`.
    milestone_osm_other_street: AtomicU64,
    /// Found with `nohousenumber=yes`, as for `Calle Mayor S/N`.
    no_number: AtomicU64,
    /// Found with `addr:conscriptionnumber`, a Hungarian parcel number,
    /// as for `Rákóczi út hrsz 483.`
    parcel: AtomicU64,
    /// ... without a street, as for `0116/12 hrsz.`
    parcel_no_street: AtomicU64,
    /// ... on a street, not a road and kilometre or a corner, and the
    /// matched OSM feature has the same `addr:street`.
    no_number_osm_same_street: AtomicU64,
    /// ... or another `addr:street`.
    no_number_osm_other_street: AtomicU64,
    /// Found from a one-line address that names a unit, with
    /// `addr:unit` ([units]).
    unit: AtomicU64,
    /// Found in Austria from a one-line address that names a door
    /// (`Top 16A`), or with ATP's `addr:unit` or `addr:door` being one,
    /// with `addr:door` ([austrian_doors]).
    door: AtomicU64,
    /// ... where ATP gives an `addr:unit` of its own that doesn't name
    /// all of the line's units.
    unit_atp_other: AtomicU64,
    /// ... where the unit is nothing but a number after a comma, with
    /// a [UNIT_GUESSED] warning.
    unit_guessed: AtomicU64,
    /// Found from a one-line address that names a building, with
    /// `addr:building` ([buildings]).
    building: AtomicU64,
    /// Found from a one-line address in Brazil or Portugal that names a
    /// block or a plot, with `addr:block` or `addr:plot`
    /// ([PORTUGUESE_BLOCK_WORDS], [PORTUGUESE_PLOT_WORDS]).
    block_plot: AtomicU64,
    /// Found from a one-line address that names a floor, with
    /// `addr:floor` ([floors]).
    floor: AtomicU64,
    /// ... where ATP gives an `addr:floor` of its own that doesn't name
    /// all of the line's floors.
    floor_atp_other: AtomicU64,
    /// Found from a one-line address that has a postcode, with
    /// `addr:postcode` ([postcodes]).
    postcode: AtomicU64,
    /// ... where ATP gives an `addr:postcode` of its own that differs.
    postcode_atp_other: AtomicU64,
    /// Found from a one-line address in which a name of a place around
    /// the feature counts as understood ([Streets::places_around]).
    line_place: AtomicU64,
    /// Found from a one-line address that has no [unparsed] parts.
    line_clean: AtomicU64,
    /// ... or that has some.
    line_unparsed: AtomicU64,
    /// Found at a street corner, with `addr:street:corner`.
    cross_street: AtomicU64,
    /// ... without a house number, and the matched OSM feature has the
    /// same `addr:street`.
    cross_street_osm_same_street: AtomicU64,
    /// ... or another `addr:street`.
    cross_street_osm_other_street: AtomicU64,
    /// Corners of three streets whose middle street was found, as in
    /// `Cnr Bloed, Boom And Vd Walt Streets`; see
    /// [Streets::lookup_crossing].
    three_streets: AtomicU64,
    /// Roads at a kilometre whose cross street was found, as in `RUTA 8
    /// KM 50 ESQ. ACCESO A DERQUI`; see [Streets::find_cross_street].
    milestone_cross: AtomicU64,
    /// Found, and the address names a Turkish neighbourhood that OSM
    /// knows nearby.
    neighbourhood_found: AtomicU64,
    /// ... of which only the admin-unit table knows it, as the
    /// `admin_level=8` boundary that contains the feature.
    neighbourhood_from_admin: AtomicU64,
    /// Found, and the address names a Turkish neighbourhood that OSM
    /// doesn't know nearby.
    neighbourhood_unknown: AtomicU64,
    /// Found in Japan, with `addr:neighbourhood`, `addr:block_number`
    /// and `addr:housenumber`; see [Streets::lookup_japanese].
    japan_found: AtomicU64,
    /// A Japanese address that writes its numbers neither in the
    /// explicit form `N番N号` nor in a short form such as `4-1-1`, as
    /// in `123番地` or `5-1`.
    japan_no_numbers: AtomicU64,
    /// ... or that does, but whose district OSM doesn't know nearby.
    japan_no_district: AtomicU64,
    /// Found in Japan from a short form, such as `4-1-1`, as OSM has an
    /// address with that district and block nearby.
    japan_found_short: AtomicU64,
    /// A short form whose district OSM doesn't know nearby.
    japan_short_no_district: AtomicU64,
    /// ... or does, but without an address on that block.
    japan_short_unconfirmed: AtomicU64,
    /// Found in Japan, and the matched OSM feature has the same
    /// `addr:block_number` and `addr:housenumber`.
    osm_same_block: AtomicU64,
    /// ... or another `addr:block_number` or `addr:housenumber`.
    osm_other_block: AtomicU64,
    /// Found in Taiwan from a line in Chinese order; see
    /// [Streets::lookup_taiwanese].
    taiwan_found: AtomicU64,
    /// ... of which the street is one that OSM's addresses have with
    /// the lane or alley of the line (`暖暖街379巷`); the others add
    /// it to a street that OSM has without.
    taiwan_lane_added: AtomicU64,
    /// Found in Taiwan, in the second address of a line with two, whose
    /// first address names no street that OSM has.
    taiwan_second_address: AtomicU64,
    /// ... of which an address without a street, with `addr:place`
    /// from OSM's addresses nearby.
    taiwan_place: AtomicU64,
    /// A line in Chinese order whose street OSM doesn't have nearby,
    /// nor its place.
    taiwan_no_street: AtomicU64,
    /// Found in Taiwan, and the line names the city or county that the
    /// feature lies in.
    taiwan_city: AtomicU64,
    /// ... or the district.
    taiwan_district: AtomicU64,
    /// ... or the village.
    taiwan_hamlet: AtomicU64,
    /// ... and the neighbourhood (`鄰`) right after the village.
    taiwan_neighbourhood: AtomicU64,
    /// Found in Korea from a road-name address in Hangul; see
    /// [Streets::lookup_korean].
    korea_found: AtomicU64,
    /// ... of which with `addr:floor` from the line.
    korea_floor: AtomicU64,
    /// A Korean line with a road and building number, but OSM has none
    /// of its roads nearby.
    korea_no_street: AtomicU64,
    /// A Korean line in Hangul without a road and building number, such
    /// as a lot-number address (`신천동 712-7`).
    korea_unsplit: AtomicU64,
    /// A neighbourhood was found, and the matched OSM feature has the
    /// same `addr:neighbourhood`.
    osm_same_neighbourhood: AtomicU64,
    /// ... or another `addr:neighbourhood`.
    osm_other_neighbourhood: AtomicU64,
}

/// The street-name and neighbourhood-name indices, if `import_osm`
/// built them, and counts of what lookups found.
pub(super) struct Streets<'a> {
    table: Option<StreetTable<'a>>,
    neighbourhoods: Option<StreetTable<'a>>,
    /// The admin-unit table, for the housing estates of Bulgarian
    /// block addresses; see [Streets::find_estate].
    admin: Option<AdminTable<'a>>,
    /// The place-name index, for the cities, towns and villages that
    /// OSM maps as nodes; see [Streets::places_around].
    places: Option<StreetTable<'a>>,
    /// The address-street index, the `addr:street` of OSM's addresses,
    /// for streets that the street-name index doesn't know; see
    /// [Streets::find_street].
    addr_streets: Option<StreetTable<'a>>,
    /// The single-address-street index, the `addr:street` of single
    /// OSM addresses in Brazil and Portugal, for streets that nothing
    /// else finds there; see [Streets::find_single_address_street].
    single_addr_streets: Option<StreetTable<'a>>,
    /// The house-number index, the addresses of OSM's nodes and ways
    /// in Czechia and Slovakia with both numbers; see
    /// [Streets::find_house_number].
    house_numbers: Option<StreetTable<'a>>,
    counts: Counts,
    /// The post office boxes in one-line addresses, for the run log.
    post_boxes: PostBoxCounts,
}

impl<'a> Streets<'a> {
    pub(super) fn new(
        table: Option<StreetTable<'a>>,
        neighbourhoods: Option<StreetTable<'a>>,
    ) -> Self {
        Streets {
            table,
            neighbourhoods,
            admin: None,
            places: None,
            addr_streets: None,
            single_addr_streets: None,
            house_numbers: None,
            counts: Counts::default(),
            post_boxes: PostBoxCounts::default(),
        }
    }

    /// With `admin`, the admin-unit table, for finding the housing
    /// estate of a block address.
    pub(super) fn with_admin(mut self, admin: Option<AdminTable<'a>>) -> Self {
        self.admin = admin;
        self
    }

    /// With `places`, the place-name index of `import_osm`, for
    /// recognising the names of nearby places in one-line addresses.
    pub(super) fn with_places(mut self, places: Option<StreetTable<'a>>) -> Self {
        self.places = places;
        self
    }

    /// With `addr_streets`, the address-street index of `import_osm`,
    /// for streets that only OSM's addresses name.
    pub(super) fn with_addr_streets(mut self, addr_streets: Option<StreetTable<'a>>) -> Self {
        self.addr_streets = addr_streets;
        self
    }

    /// With `single_addr_streets`, the single-address-street index of
    /// `import_osm`, for streets in Brazil, Portugal and Romania that
    /// only one of OSM's addresses names.
    pub(super) fn with_single_addr_streets(
        mut self,
        single_addr_streets: Option<StreetTable<'a>>,
    ) -> Self {
        self.single_addr_streets = single_addr_streets;
        self
    }

    /// With `house_numbers`, the house-number index of `import_osm`,
    /// for the other number of a single number in Czechia and Slovakia.
    pub(super) fn with_house_numbers(mut self, house_numbers: Option<StreetTable<'a>>) -> Self {
        self.house_numbers = house_numbers;
        self
    }

    /// The address of `atp`, spelled as OSM spells the street, and
    /// counts the outcome. `osm_tags` are the tags of the matched OSM
    /// feature, if any, to count whether it agrees.
    pub(super) fn address<'t>(
        &self,
        atp: &Place,
        osm_tags: Option<impl Iterator<Item = (&'t str, &'t str)>>,
    ) -> Option<Address> {
        let mut used = Vec::new();
        let (lookup, line, lookup_warnings) = self.lookup_used(atp, &mut used);
        let c = &self.counts;
        let counter = match &lookup {
            Lookup::NoAddress => &c.no_address,
            Lookup::Corner => &c.corner,
            Lookup::Unsplit => &c.unsplit,
            Lookup::NoStreet => &c.no_street,
            Lookup::Ambiguous => &c.ambiguous,
            Lookup::Found(_) => &c.found,
        };
        counter.fetch_add(1, Ordering::Relaxed);
        if let Some(line) = one_line(atp) {
            let outcome = match &lookup {
                Lookup::NoAddress => "no_address",
                Lookup::Corner => "corner",
                Lookup::Unsplit => "unsplit",
                Lookup::NoStreet => "no_street",
                Lookup::Ambiguous => "ambiguous",
                Lookup::Found(_) => "found",
            };
            self.post_boxes
                .observe(line, &atp.spider, || country_code(atp), outcome);
        }
        let Lookup::Found(mut tags) = lookup else {
            return None;
        };
        if tags.iter().any(|(k, _)| k == "addr:milestone") {
            c.milestone.fetch_add(1, Ordering::Relaxed);
        }
        if tags.iter().any(|(k, _)| k == "addr:street:corner") {
            c.cross_street.fetch_add(1, Ordering::Relaxed);
        }
        if tags.iter().any(|(k, _)| k == "nohousenumber") {
            c.no_number.fetch_add(1, Ordering::Relaxed);
        }
        let neighbourhood_line = turkish_neighbourhood_line(atp);
        let neighbourhood = neighbourhood_line.map(|line| self.neighbourhood(atp, line));
        match &neighbourhood {
            Some(Some(name)) => {
                c.neighbourhood_found.fetch_add(1, Ordering::Relaxed);
                used.extend(neighbourhood_line.and_then(turkish_neighbourhood));
                tags.push(("addr:neighbourhood".to_string(), name.clone()));
                tags.sort();
            }
            Some(None) => {
                c.neighbourhood_unknown.fetch_add(1, Ordering::Relaxed);
            }
            None => {}
        }
        // `IGNOU Road, Vishal Mega Mart, Saket, Delhi`: a locality
        // after the street, in India, as `addr:suburb`.
        if in_country(atp, "IN")
            && let Some(line) = line
            && tags.iter().any(|(k, _)| k == "addr:street")
            && !tags
                .iter()
                .any(|(k, _)| k == "addr:suburb" || k == "addr:place")
        {
            let suburb = indian_localities(line)
                .into_iter()
                .filter(|part| !used.iter().any(|u| overlaps(u, part)))
                .find_map(|part| match self.find_indian_locality(atp, part)? {
                    ("addr:suburb", name) => Some((part, name)),
                    _ => None,
                });
            if let Some((part, name)) = suburb {
                c.indian_suburb.fetch_add(1, Ordering::Relaxed);
                used.push(part);
                tags.push(("addr:suburb".to_string(), name));
                tags.sort();
            }
        }
        let ll = s2::latlng::LatLng::from(CellID(atp.s2_cell_id));
        let code = country(ll.lng.deg(), ll.lat.deg());
        let code = code.as_ref().map_or("", |c| c.code());
        // `Av. do Regimento de Infantaria 13 40`: a street whose name
        // ends in a number, which the rules took for the house number.
        if matches!(code, "BR" | "PT")
            && let Some(line) = line
            && let Some(found) = self.street_with_number(atp, line, &tags, &used)
        {
            let (street, number, span) = found;
            for (key, value) in tags.iter_mut() {
                match key.as_str() {
                    "addr:street" => *value = street.to_string(),
                    "addr:housenumber" => *value = osm_housenumber(atp, number),
                    _ => {}
                }
            }
            used.push(span);
            c.portuguese_street_number.fetch_add(1, Ordering::Relaxed);
        }
        // `250-1765 Sprucewood Ave`: unit 250 at number 1765.
        let mut civic_unit = None;
        if code == "CA"
            && let Some((_, hn)) = tags.iter_mut().find(|(k, _)| k == "addr:housenumber")
            && let Some((unit, number)) = canadian_unit_civic(hn)
        {
            civic_unit = Some(unit.to_string());
            *hn = number.to_string();
        }
        // `4/70 Simpson Rd`: unit 4 at number 70, as Australian
        // addresses write them.
        if code == "AU"
            && let Some((_, hn)) = tags.iter_mut().find(|(k, _)| k == "addr:housenumber")
            && let Some((unit, number)) = australian_unit_number(hn)
        {
            c.australian_unit.fetch_add(1, Ordering::Relaxed);
            civic_unit = Some(unit.to_string());
            *hn = number.to_string();
        }
        // `20/4`: flat 4 in house 20, in Poland; see [polish_flat].
        if code == "PL"
            && let Some((_, hn)) = tags.iter_mut().find(|(k, _)| k == "addr:housenumber")
            && let Some((number, flat)) = polish_flat(hn)
        {
            c.polish_flat.fetch_add(1, Ordering::Relaxed);
            civic_unit = Some(flat.to_string());
            *hn = number.to_string();
        }
        // `Top 16A`: in Austria, the door, as `addr:door` with only its
        // number; see [austrian_doors]. ATP's own `addr:door`, or an
        // `addr:unit` that is a door (`Top 3`), wins, and a door of the
        // line that it doesn't name stays unparsed.
        let mut atp_unit_is_door = false;
        if code == "AT" {
            let atp_tag = |key: &str| {
                atp.tags
                    .iter()
                    .find(|(k, v)| k == key && !v.trim().is_empty())
                    .map(|(_, v)| v.trim())
            };
            let unit_door = atp_tag("addr:unit").and_then(austrian_door);
            atp_unit_is_door = unit_door.is_some();
            let given = atp_tag("addr:door").or(unit_door);
            let found = line.map_or_else(Vec::new, |line| austrian_doors(line, &used));
            let mut values: Vec<&str> = Vec::new();
            for door in &found {
                let value = door.values[0];
                if given.is_none_or(|g| g.eq_ignore_ascii_case(value)) {
                    used.push(door.text);
                    if !values.iter().any(|v| v.eq_ignore_ascii_case(value)) {
                        values.push(value);
                    }
                }
            }
            let door = given
                .map(str::to_string)
                .or_else(|| (!values.is_empty()).then(|| values.join(";")));
            if let Some(door) = door {
                c.door.fetch_add(1, Ordering::Relaxed);
                tags.push(("addr:door".to_string(), door));
                tags.sort();
            }
        }
        // `Shop 22`, `Ste 100`: with the word, in one spelling. In the
        // US and Canada also a bare `#100`.
        // `Bldg B`, `Tower 2`: the building of a site, without the word.
        if let Some(line) = line {
            let more_words = if matches!(code, "BR" | "PT") {
                PORTUGUESE_BUILDING_WORDS
            } else {
                &[]
            };
            let found = buildings(line, &used, more_words);
            let atp_building = atp
                .tags
                .iter()
                .any(|(k, v)| k == "addr:building" && !v.trim().is_empty());
            if !found.is_empty() && !atp_building {
                c.building.fetch_add(1, Ordering::Relaxed);
                used.extend(found.iter().map(|b| b.text));
                let mut values: Vec<&str> = Vec::new();
                for value in found.iter().flat_map(|b| &b.values) {
                    if !values.contains(value) {
                        values.push(value);
                    }
                }
                tags.push(("addr:building".to_string(), values.join(";")));
                tags.sort();
            }
        }
        // `QD 5 LT 12`, `Lote 10`: the block (*quadra*) and plot
        // (*lote*) in Brazil and Portugal, as numbers, unless ATP gives
        // them already.
        if matches!(code, "BR" | "PT")
            && let Some(line) = line
        {
            let mut any = false;
            for (key, words) in [
                ("addr:block", PORTUGUESE_BLOCK_WORDS),
                ("addr:plot", PORTUGUESE_PLOT_WORDS),
            ] {
                let given = atp
                    .tags
                    .iter()
                    .any(|(k, v)| k == key && !v.trim().is_empty());
                let found = numbered(line, &used, words);
                if found.is_empty() || given {
                    continue;
                }
                any = true;
                used.extend(found.iter().map(|u| u.text));
                let mut values: Vec<&str> = Vec::new();
                for value in found.iter().flat_map(|u| &u.values) {
                    if !values.contains(value) {
                        values.push(value);
                    }
                }
                tags.push((key.to_string(), values.join(";")));
            }
            if any {
                c.block_plot.fetch_add(1, Ordering::Relaxed);
                tags.sort();
            }
        }
        let mut warnings = Vec::new();
        for code in lookup_warnings {
            if code == DIRECTION_DIFFERS {
                c.direction_differs.fetch_add(1, Ordering::Relaxed);
                let written = line.or_else(|| {
                    atp.tags
                        .iter()
                        .find(|(k, _)| k == "addr:street")
                        .map(|(_, v)| v.as_str())
                });
                let params = directions(written.unwrap_or_default())
                    .into_iter()
                    .map(str::to_string)
                    .collect();
                warnings.push(Warning::new(code, params));
            }
        }
        if let Some(line) = line {
            let mut found = if matches!(code, "BR" | "PT") {
                units_in_sequence(line, &used, PORTUGUESE_UNIT_WORDS)
            } else if matches!(code, "BE" | "LU") {
                // `bus 25`, `Bte 1`: a Belgian box.
                units_with(line, &used, BELGIAN_BOX_WORDS)
            } else {
                units(line, &used)
            };
            // `A 2` in `Pengerkatu 11 A 2`, `as 4` in `Asematie 6 as 4`.
            if matches!(code, "FI" | "AX")
                && let Some((_, _, unit)) = finnish_apartment(line)
                && !used.iter().any(|u| overlaps(u, unit))
                && !found.iter().any(|f| overlaps(f.text, unit))
            {
                c.finnish_apartment.fetch_add(1, Ordering::Relaxed);
                found.push(Unit {
                    text: unit,
                    values: vec![unit],
                });
            }
            // `105` in `1501 50 Ave, 105`, which only might be a unit.
            let mut guessed = Vec::new();
            if matches!(code, "US" | "CA") {
                let mut taken = used.clone();
                taken.extend(found.iter().map(|u| u.text));
                found.extend(hash_units(line, &taken));
                // `B` in `2424 Main St.STE B`, and `200` in `401 Main St
                // 200`, which only might be a unit.
                taken.extend(found.iter().map(|u| u.text));
                let (bare, worded): (Vec<_>, Vec<_>) = tail_units(line, &taken)
                    .into_iter()
                    .partition(|(_, bare)| *bare);
                found.extend(worded.into_iter().map(|(u, _)| u));
                if found.is_empty() {
                    // Not `3167` in `3165 Broadway, 3167`, which is
                    // more likely the end of a range of house numbers.
                    let number = tags
                        .iter()
                        .find(|(k, _)| k == "addr:housenumber")
                        .and_then(|(_, v)| v.parse::<u32>().ok().map(|n| (n, v.len())));
                    guessed = bare_units(line, &taken);
                    guessed.extend(bare.into_iter().map(|(u, _)| u));
                    guessed.retain(|u| {
                        let text = u.text;
                        !number.is_some_and(|(n, len)| {
                            text.len() == len
                                && text.parse::<u32>().is_ok_and(|t| t.abs_diff(n) <= 20)
                        })
                    });
                    found.extend(guessed.iter().cloned());
                }
            }
            if !found.is_empty() {
                c.unit.fetch_add(1, Ordering::Relaxed);
                let atp_unit = atp
                    .tags
                    .iter()
                    .find(|(k, v)| k == "addr:unit" && !v.trim().is_empty())
                    .filter(|_| !atp_unit_is_door)
                    .map(|(_, v)| unit_values(v));
                match atp_unit {
                    // ATP's own `addr:unit` stays. A unit of the line
                    // that it doesn't name stays unparsed, to flag the
                    // mismatch.
                    Some(atp_values) => {
                        let mut agrees = true;
                        for unit in &found {
                            if unit
                                .values
                                .iter()
                                .all(|v| atp_values.contains(&v.to_lowercase()))
                            {
                                used.push(unit.text);
                            } else {
                                agrees = false;
                            }
                        }
                        if !agrees {
                            c.unit_atp_other.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    None => {
                        used.extend(found.iter().map(|u| u.text));
                        // `Unit 1 Wycombe Trade Park, Lincoln Road Unit 1`,
                        // with the unit's word: `Suite 104` for `Ste 104`.
                        let values = unit_labels(&found);
                        tags.push(("addr:unit".to_string(), values.join(";")));
                        tags.sort();
                        if !guessed.is_empty() {
                            c.unit_guessed.fetch_add(1, Ordering::Relaxed);
                            let params = guessed.iter().map(|u| u.text.to_string()).collect();
                            warnings.push(Warning::new(UNIT_GUESSED, params));
                        }
                    }
                }
            }
        }
        // ATP's own `addr:unit`, also without a line: `Ste. 100` as
        // `Suite 100`, as for the line's units.
        if let Some((_, v)) = atp
            .tags
            .iter()
            .find(|(k, v)| k == "addr:unit" && !v.trim().is_empty())
            && !atp_unit_is_door
        {
            tags.push(("addr:unit".to_string(), osm_unit(v)));
            tags.sort();
        }
        // The unit in front of a Canadian house number, or after a
        // Polish one, unless ATP or the line names units already.
        if let Some(unit) = civic_unit
            && !tags.iter().any(|(k, _)| k == "addr:unit")
        {
            c.unit.fetch_add(1, Ordering::Relaxed);
            tags.push(("addr:unit".to_string(), unit));
            tags.sort();
        }
        // `2. OG`, `Ground Floor`: as numbers, as the line writes them.
        if let Some(line) = line {
            // `1 AND`, `2 PAV` in Brazil.
            let short = if code == "BR" {
                BRAZILIAN_FLOOR_WORDS
            } else {
                &[]
            };
            let mut found = floors_with(line, &used, short);
            // `Algade 6, st. tv.`, `Bredgade 25, 1. sal`: the floor
            // and side after a Danish house number. The side (`tv`,
            // `th`, `mf`) counts as understood, but gets no tag, since
            // OSM in Denmark has no `addr:door`.
            if code == "DK"
                && found.is_empty()
                && let Some(danish) = danish_floor(line, &used)
            {
                if let Some((side, _)) = danish.side {
                    used.push(side);
                }
                if let Some(floor) = danish.floor {
                    c.danish_floor.fetch_add(1, Ordering::Relaxed);
                    found.push(floor);
                }
            }
            if !found.is_empty() {
                c.floor.fetch_add(1, Ordering::Relaxed);
                let atp_floor = atp
                    .tags
                    .iter()
                    .find(|(k, v)| k == "addr:floor" && !v.trim().is_empty())
                    .map(|(_, v)| floor_values(v));
                match atp_floor {
                    // As for units: ATP's own `addr:floor` stays, and a
                    // floor of the line that it doesn't name stays
                    // unparsed.
                    Some(atp_values) => {
                        let mut agrees = true;
                        for floor in &found {
                            if floor.values.iter().all(|v| atp_values.contains(v)) {
                                used.push(floor.text);
                            } else {
                                agrees = false;
                            }
                        }
                        if !agrees {
                            c.floor_atp_other.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    None => {
                        used.extend(found.iter().map(|f| f.text));
                        let mut values: Vec<i32> = Vec::new();
                        for value in found.iter().flat_map(|f| &f.values) {
                            if !values.contains(value) {
                                values.push(*value);
                            }
                        }
                        let values: Vec<String> = values.iter().map(i32::to_string).collect();
                        tags.push(("addr:floor".to_string(), values.join(";")));
                        tags.sort();
                    }
                }
            }
        }
        // `Lower Level`, `Mezzanine`: as written, since they have no
        // number, unless the line or ATP gives a floor already.
        if let Some(line) = line
            && !tags.iter().any(|(k, _)| k == "addr:floor")
            && !atp
                .tags
                .iter()
                .any(|(k, v)| k == "addr:floor" && !v.trim().is_empty())
        {
            let found = named_floors(line, &used);
            if !found.is_empty() {
                c.floor.fetch_add(1, Ordering::Relaxed);
                used.extend(found.iter().copied());
                let mut values: Vec<&str> = Vec::new();
                for value in found {
                    if !values.contains(&value) {
                        values.push(value);
                    }
                }
                tags.push(("addr:floor".to_string(), values.join(";")));
                tags.sort();
            }
        }
        // `8200` in `Weiherweg 1, 8200 Schaffhausen`.
        if let Some(line) = line {
            let found = postcodes(line, &used, code);
            if !found.is_empty() {
                let atp_postcode = atp
                    .tags
                    .iter()
                    .find(|(k, v)| k == "addr:postcode" && !v.trim().is_empty())
                    .map(|(_, v)| osm_postcode(v, code).unwrap_or_else(|| v.trim().to_string()));
                let mut values: Vec<&str> = Vec::new();
                for postcode in &found {
                    if !values.contains(&postcode.value.as_str()) {
                        values.push(&postcode.value);
                    }
                }
                match atp_postcode {
                    // As for units and floors: ATP's own postcode stays,
                    // and one of the line that differs stays unparsed.
                    Some(atp_value) => {
                        let mut agrees = true;
                        for postcode in &found {
                            if postcode.value == atp_value {
                                used.push(postcode.text);
                            } else {
                                agrees = false;
                            }
                        }
                        if !agrees {
                            c.postcode_atp_other.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    // Two different postcodes in one line: neither is
                    // trusted, and both stay unparsed.
                    None if values.len() == 1 => {
                        c.postcode.fetch_add(1, Ordering::Relaxed);
                        used.extend(found.iter().map(|p| p.text));
                        tags.push(("addr:postcode".to_string(), values[0].to_string()));
                        tags.sort();
                    }
                    None => {}
                }
            }
        }
        if let Some(osm_tags) = osm_tags {
            let osm_tags: Vec<(&str, &str)> = osm_tags.collect();
            let osm_street = osm_tags.iter().find(|(k, _)| *k == "addr:street");
            let has = |key: &str| tags.iter().any(|(k, _)| k == key);
            if let Some((_, osm_street)) = osm_street
                && let Some((_, street)) = tags.iter().find(|(k, _)| k == "addr:street")
                && !has("addr:housenumber")
            {
                let same = street == osm_street;
                let counter = match (has("addr:milestone"), has("addr:street:corner"), same) {
                    (true, _, true) => &c.milestone_osm_same_street,
                    (true, _, false) => &c.milestone_osm_other_street,
                    (false, true, true) => &c.cross_street_osm_same_street,
                    (false, true, false) => &c.cross_street_osm_other_street,
                    (false, false, true) => &c.no_number_osm_same_street,
                    (false, false, false) => &c.no_number_osm_other_street,
                };
                counter.fetch_add(1, Ordering::Relaxed);
            } else if let Some(agreement) = compare(&tags, osm_tags.iter().copied()) {
                let counter = match agreement {
                    Agreement::Same => &c.osm_same,
                    Agreement::OtherStreet => &c.osm_other_street,
                    Agreement::OtherHousenumber => &c.osm_other_housenumber,
                };
                counter.fetch_add(1, Ordering::Relaxed);
            }
            if let Some((_, place)) = tags.iter().find(|(k, _)| k == "addr:place")
                && let Some((_, osm)) = osm_tags.iter().find(|(k, _)| *k == "addr:place")
            {
                let counter = if match_key(osm) == match_key(place) {
                    &c.osm_same_place
                } else {
                    &c.osm_other_place
                };
                counter.fetch_add(1, Ordering::Relaxed);
            }
            let osm_get = |key: &str| osm_tags.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
            let get = |key: &str| tags.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
            if let Some(block) = get("addr:block_number")
                && let (Some(osm_block), Some(osm_house)) =
                    (osm_get("addr:block_number"), osm_get("addr:housenumber"))
            {
                // OSM sometimes writes `6番` and `1号`, or `-20`.
                let number = |v: &str| {
                    japanese_key(v)
                        .trim_start_matches('-')
                        .trim_end_matches(['番', '号'])
                        .to_string()
                };
                let same = number(osm_block) == block
                    && get("addr:housenumber").is_some_and(|h| number(osm_house) == h);
                let counter = if same {
                    &c.osm_same_block
                } else {
                    &c.osm_other_block
                };
                counter.fetch_add(1, Ordering::Relaxed);
            }
            if let Some(Some(name)) = &neighbourhood
                && let Some((_, osm)) = osm_tags.iter().find(|(k, _)| *k == "addr:neighbourhood")
            {
                let counter = if neighbourhood_key(osm) == neighbourhood_key(name) {
                    &c.osm_same_neighbourhood
                } else {
                    &c.osm_other_neighbourhood
                };
                counter.fetch_add(1, Ordering::Relaxed);
            }
        }
        // `RUA MANAUS 207, 207`: the house number again.
        if code == "BR"
            && let Some(line) = line
            && let Some((_, number)) = tags.iter().find(|(k, _)| k == "addr:housenumber")
        {
            let again = line
                .split(|c: char| c.is_whitespace() || c == ',')
                .filter(|w| w == number)
                .filter(|w| !used.iter().any(|u| overlaps(u, w)))
                .collect::<Vec<_>>();
            used.extend(again);
        }
        // `RUA VISCONDE DE INHAUMA, 849 851`, `828 e 840`, `10 a 16`:
        // two house numbers, as a range or both.
        if matches!(code, "BR" | "PT")
            && let Some(line) = line
            && let Some((_, number)) = tags.iter_mut().find(|(k, _)| k == "addr:housenumber")
            && let Some(written) = used.iter().find(|u| **u == number.as_str()).copied()
            && let Some((both, range)) = second_number(line, written)
        {
            *number = range;
            used.push(both);
            c.portuguese_several.fetch_add(1, Ordering::Relaxed);
        }
        let unparsed = match line {
            Some(line) => {
                let mut known: Vec<&str> = KNOWN_KEYS
                    .iter()
                    .filter_map(|key| atp.tags.iter().find(|(k, _)| k == key))
                    .map(|(_, v)| v.as_str())
                    .collect();
                // `ROUYN NORANDA, PQ` with `addr:state=QC`.
                if code == "CA" {
                    for (old, current) in OLD_PROVINCE_CODES {
                        if known.iter().any(|k| k.trim().eq_ignore_ascii_case(current)) {
                            known.push(old);
                        }
                    }
                }
                // `Staples, 89 Union St`: the store that the feature
                // is in, which goes to `located_in`.
                if matches!(code, "US" | "CA")
                    && let Some(host) = host_before_street(line)
                {
                    known.push(host);
                }
                let mut around: Option<PlacesAround> = None;
                let mut place_found = false;
                let mut is_place = |name: &str| {
                    if code == "BR" && is_town_centre(name) {
                        return true;
                    }
                    // `4460 Custóias`
                    let name = match after_short_postcode(name) {
                        Some(place) if code == "PT" => place,
                        _ => name,
                    };
                    // `ROUYN NORANDA, PQ, J9X4P5`
                    let name = match current_province_code(name) {
                        Some(current) if code == "CA" => current,
                        _ => name,
                    };
                    let key = match_key(name);
                    if key.is_empty() {
                        return false;
                    }
                    let around = around.get_or_insert_with(|| self.places_around(atp));
                    let found = around.units.iter().any(|u| u.match_key(&key).is_some())
                        || around.names.contains(key.as_str());
                    place_found |= found;
                    found
                };
                // `P.O. Box 26`, `Postfach 115`: understood, though no
                // `addr:*` tag takes it; `make_edits` suggests it as
                // `contact:pobox`.
                used.extend(
                    post_boxes(line, || country_code(atp))
                        .into_iter()
                        .filter_map(|f| match f {
                            PostBoxFound::Box(b) => Some(b.text),
                            PostBoxFound::LookAlike(_) => None,
                        }),
                );
                // `8000 Aarhus C`, `6230 Rødekro`: the postal district
                // after a Danish postcode. Where the line has it, not
                // as a name that may stand elsewhere in the line too
                // (`Ejby` of `Gl Ejby, 5592 Ejby`).
                if code == "DK" {
                    let towns = danish_post_towns(line);
                    if !towns.is_empty() {
                        c.danish_post_town.fetch_add(1, Ordering::Relaxed);
                    }
                    used.extend(towns);
                }
                let found = unparsed(line, &used, &known, &mut is_place);
                if place_found {
                    c.line_place.fetch_add(1, Ordering::Relaxed);
                }
                if found.is_empty() {
                    c.line_clean.fetch_add(1, Ordering::Relaxed);
                } else {
                    c.line_unparsed.fetch_add(1, Ordering::Relaxed);
                }
                found
                    .into_iter()
                    .map(|u| UnparsedPart {
                        text: u.text.to_string(),
                        start: u.start as u32,
                        end: u.end as u32,
                    })
                    .collect()
            }
            None => Vec::new(),
        };
        if matches!(code, "US" | "CA") {
            let written = line.or_else(|| {
                atp.tags
                    .iter()
                    .find(|(k, _)| k == "addr:street")
                    .map(|(_, v)| v.as_str())
            });
            let side =
                self.side_warnings(atp, &tags, written.unwrap_or_default(), &used, &unparsed);
            for warning in &side {
                let counter = match warning.code.as_str() {
                    SIDE_CONFLICT => &c.side_conflict,
                    _ => &c.side_nearby,
                };
                counter.fetch_add(1, Ordering::Relaxed);
            }
            warnings.extend(side);
        }
        Some(Address {
            tags,
            line: line.map(str::to_string),
            unparsed,
            warnings,
        })
    }

    /// The warnings about the side of the street in `tags`, a direction
    /// after its type, if `written`, the address as ATP gives it,
    /// doesn't name it: [SIDE_CONFLICT] if the `used` parts of the line
    /// name a direction that the street doesn't (`MAIN STREET N.E.` for
    /// `Main Street North`), or an `unparsed` part is nothing but
    /// another direction (`, SE`); and [SIDE_NEARBY] if a street of the
    /// same name with another side, or none, is within about 2 km of
    /// `atp`. Directions in other unparsed parts don't count, since
    /// they are mostly in names, as in `West Edmonton Mall`.
    /// Tulsa and Calgary have streets of the same name on several
    /// sides, and addresses often leave the side out
    /// ([brawer/osmdiffs#1271](https://github.com/brawer/osmdiffs/issues/1271)).
    fn side_warnings(
        &self,
        atp: &Place,
        tags: &[(String, String)],
        written: &str,
        used: &[&str],
        unparsed: &[UnparsedPart],
    ) -> Vec<Warning> {
        let Some((_, street)) = tags.iter().find(|(k, _)| k == "addr:street") else {
            return Vec::new();
        };
        let Some((side, base)) = street_side(street) else {
            return Vec::new();
        };
        if directions(written).contains(&side) {
            return Vec::new();
        }
        let mut warnings = Vec::new();
        let own = directions(street);
        let mut conflicting: Vec<&str> = used
            .iter()
            .flat_map(|u| directions(u))
            .filter(|d| !own.contains(d))
            .chain(
                unparsed
                    .iter()
                    .flat_map(|u| only_directions(&u.text))
                    .filter(|d| *d != side),
            )
            .collect();
        if !conflicting.is_empty() {
            conflicting.sort_unstable();
            conflicting.dedup();
            let params = conflicting.into_iter().map(str::to_string).collect();
            warnings.push(Warning::new(SIDE_CONFLICT, params));
        }
        // The 5 × 5 cells around the feature's, about 2 km each way,
        // nearest first.
        let cell = CellID(atp.s2_cell_id).parent(STREET_CELL_LEVEL);
        let mut cells = vec![cell];
        let mut ring = vec![cell];
        for _ in 0..2 {
            ring = ring
                .iter()
                .flat_map(|c| c.all_neighbors(STREET_CELL_LEVEL))
                .filter(|c| !cells.contains(c))
                .collect();
            ring.sort_unstable_by_key(|c| c.0);
            ring.dedup();
            cells.extend(&ring);
        }
        let other_side = |name: &str| match street_side(name) {
            Some((s, b)) => s != side && b == base,
            None => street_base(name) == base,
        };
        // The nearest element of each street on another side.
        let mut found = false;
        let mut elements: Vec<(&str, u64)> = Vec::new();
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            for s in cells.iter().flat_map(|c| table.in_cell(c.0)) {
                if other_side(s.name) {
                    found = true;
                    if s.osm != 0 && !elements.iter().any(|(n, _)| *n == s.name) {
                        elements.push((s.name, s.osm));
                    }
                }
            }
        }
        if found {
            let params = elements
                .into_iter()
                .filter_map(|(_, osm)| osm_element(osm))
                .collect();
            warnings.push(Warning::new(SIDE_NEARBY, params));
        }
        warnings
    }

    /// The places around `atp` whose names a one-line address may
    /// give, beside the street: the areas of the admin-unit table that
    /// contain `atp`, such as its municipality, district, state and
    /// country, with all their names (`Biel/Bienne`, `Bienne`, `BE`,
    /// `Suisse`); the place nodes of the place-name index, cities and
    /// towns within about 18 km and smaller places within about 2 km
    /// (`Pretoria`, `Sandton`); and the neighbourhood names of OSM
    /// within about 1 km, from `place=suburb`, `quarter` and
    /// `neighbourhood` nodes and from `addr:neighbourhood`.
    fn places_around(&self, atp: &Place) -> PlacesAround<'_> {
        let cell = CellID(atp.s2_cell_id);
        let units = match &self.admin {
            Some(admin) => {
                let ll = s2::latlng::LatLng::from(cell);
                let mut stats = AdminLookupStats::default();
                admin.units_at(ll.lat.deg(), ll.lng.deg(), &mut stats)
            }
            None => Vec::new(),
        };
        let mut names: HashSet<Cow<'_, str>> = HashSet::new();
        if let Some(table) = &self.places {
            for level in [PLACE_COARSE_LEVEL, PLACE_FINE_LEVEL] {
                let at = cell.parent(level);
                let mut cells = at.all_neighbors(level);
                cells.push(at);
                cells.sort_unstable_by_key(|c| c.0);
                cells.dedup();
                for c in cells {
                    names.extend(table.in_cell(c.0).map(|n| Cow::Borrowed(n.match_name)));
                }
            }
        }
        if let Some(table) = &self.neighbourhoods {
            names.extend(
                table
                    .near_cell(cell)
                    .map(|n| match_key(n.match_name))
                    .filter(|k| !k.is_empty())
                    .map(Cow::Owned),
            );
        }
        PlacesAround { units, names }
    }

    /// Looks up the address of `atp`, without counting.
    #[cfg(test)]
    pub(super) fn lookup(&self, atp: &Place) -> Lookup {
        self.lookup_used(atp, &mut Vec::new()).0
    }

    /// Takes the warnings that a lookup put among `lookup`'s tags, under
    /// [WARNING_TAG], out of them.
    fn take_warnings(lookup: &mut Lookup) -> Vec<&'static str> {
        let Lookup::Found(tags) = lookup else {
            return Vec::new();
        };
        let mut codes = Vec::new();
        tags.retain(|(k, v)| {
            if k != WARNING_TAG {
                return true;
            }
            if v == DIRECTION_DIFFERS {
                codes.push(DIRECTION_DIFFERS);
            }
            false
        });
        codes
    }

    /// Looks up the address of `atp`, without counting, the one-line
    /// address it was split from, if any, and the codes of the warnings
    /// about the lookup, such as [DIRECTION_DIFFERS]. If found, `used`
    /// gets the slices of the line that went into the tags.
    fn lookup_used<'p>(
        &self,
        atp: &'p Place,
        used: &mut Vec<&'p str>,
    ) -> (Lookup, Option<&'p str>, Vec<&'static str>) {
        if in_country(atp, "JP") {
            let line = one_line(atp);
            return (self.lookup_japanese(line, atp, used), line, Vec::new());
        }
        if in_country(atp, "TW")
            && let Some(line) = one_line(atp)
            && let Some(found) = self.lookup_taiwanese(line, atp, used)
        {
            return (found, Some(line), Vec::new());
        }
        if in_country(atp, "KR")
            && let Some(found) = self.lookup_korean(one_line(atp), atp, used)
        {
            return (found, one_line(atp), Vec::new());
        }
        // `میدان امام حسین، خیابان معلم، جنب آموزشگاه شاهد`
        if in_country(atp, "IR")
            && let Some(line) = one_line(atp)
            && let Some(found) = self.lookup_iranian(atp, line, used)
        {
            return (found, Some(line), Vec::new());
        }
        // `ბათუმი, რუსთაველის ქ. 28`, `ჭავჭავაძის გამზ. #7`.
        if in_country(atp, "GE")
            && let Some(line) = one_line(atp)
            && let Some(found) = self.lookup_georgian(atp, line, used)
        {
            return (found, Some(line), Vec::new());
        }
        // `Calle 5 # 10-20`, `CR 8 10 06`.
        if in_country(atp, "CO")
            && let Some(line) = one_line(atp)
            && let Some(found) = self.lookup_colombian(atp, line, used)
        {
            return (found, Some(line), Vec::new());
        }
        // `Str. Henri Ford, Nr. 29`, `Bd. 1 Decembrie 1918, Nr. 56`.
        if in_country(atp, "RO")
            && let Some(line) = one_line(atp)
            && let Some(found) = self.lookup_romanian(atp, line, used)
        {
            return (found, Some(line), Vec::new());
        }
        let (parts, line) = match split(atp) {
            Ok(split) => split,
            Err(lookup) => {
                // `XIII. Váci út 201.`, `kiállási hely Árpád utca 4.
                // (10:00)*, felvétel a címhelyen is**`
                if let Some(line) = one_line(atp)
                    && let Some(found) = self.lookup_hungarian_tail(atp, line, used)
                {
                    return (found, Some(line), Vec::new());
                }
                // `Wittener Straße 301 Rockers Bikeshop`
                if let Some(found) = self.lookup_german_head(atp, one_line(atp), used) {
                    return (found, one_line(atp), Vec::new());
                }
                // `Luikersteenweg 151/bus 27`, `Rijksweg A2 75`
                if let Some(found) = self.lookup_benelux(atp, one_line(atp), used) {
                    return (found, one_line(atp), Vec::new());
                }
                // `Shop 1122, Westfield Shopping Centre 1151 Creek Rd`
                if let Some(found) = self.lookup_australian(atp, one_line(atp), used) {
                    return (found, one_line(atp), Vec::new());
                }
                // `LISTOWEL POST OFFICE, CONVENT STREET, LISTOWEL, CO. KERRY`
                if let Some(found) = self.lookup_irish(atp, one_line(atp), used) {
                    return (found, one_line(atp), Vec::new());
                }
                // `Legnicka 49 Chorzów`
                if let Some(found) = self.lookup_polish_head(atp, one_line(atp), used) {
                    return (found, one_line(atp), Vec::new());
                }
                // `No. 5, Jalan Sejambak 14`, `Jalan Sambu, Pandau Hilir`
                if let Some(found) = self.lookup_malay(atp, one_line(atp), used) {
                    return (found, one_line(atp), Vec::new());
                }
                // `McDonald's 116 Boulevard Victor Bordier`
                if let Some(found) = self.lookup_french_rest(atp, one_line(atp), used) {
                    return (found, one_line(atp), Vec::new());
                }
                // `Rua Capitão Afonso Pala`
                if let Some(found) = self.lookup_portuguese_rest(atp, one_line(atp), used) {
                    return (found, one_line(atp), Vec::new());
                }
                // `Aittatie`, `Rakvere mnt`
                if let Some(line) = one_line(atp)
                    && let Some(found) = self.lookup_nordic_no_number(atp, line, used)
                {
                    return (found, Some(line), Vec::new());
                }
                // `Shop No. 1, Espee Tower, Dattapada Road, Borivali East`
                if let Some(line) = one_line(atp)
                    && let Some(found) = self.lookup_indian_rest(atp, line, used)
                {
                    return (found, Some(line), Vec::new());
                }
                return (lookup, None, Vec::new());
            }
        };
        let street_tags = match (line, &parts) {
            (None, &Parts::Street(street, housenumber)) => Some((street, housenumber)),
            _ => None,
        };
        let mut lookup = self.lookup_parts(atp, parts, used);
        // `Thywissenstr./Ridderstr.` and `1`, as Deutsche Post gives
        // its addresses: two streets at a corner in `addr:street`, with
        // the house number apart. The number goes with the second
        // street, where OSM's addresses mostly have it: of 139 such
        // lines in North Rhine-Westphalia, OSM had the number nearby
        // on the second street only for 62, on the first only for 25,
        // and on both for 43.
        if let (Lookup::NoStreet, Some((street, housenumber))) = (&lookup, street_tags)
            && let Some(crossing) = split_two_streets(street)
        {
            used.clear();
            let swapped = Crossing {
                side: crossing.cross,
                cross: crossing.side,
                ..crossing
            };
            let mut found = self.lookup_crossing(atp, swapped, used);
            // `Bültstiege/ Emsstraße 63` and `63`: the number may also
            // be written after the second street.
            let given = osm_housenumber(atp, housenumber);
            if let Lookup::Found(tags) = &mut found {
                match tags.iter().find(|(k, _)| k == "addr:housenumber") {
                    Some((_, number)) if *number != given => found = Lookup::NoStreet,
                    Some(_) => {}
                    None => {
                        tags.push(("addr:housenumber".to_string(), given));
                        tags.sort();
                        used.push(housenumber);
                    }
                }
            }
            if matches!(found, Lookup::Found(_)) {
                self.counts
                    .street_tag_corner
                    .fetch_add(1, Ordering::Relaxed);
                lookup = found;
            } else {
                used.clear();
            }
        }
        // `Praha 10, Záběhlice, Jesenická 3328/46`, as Packeta writes
        // its addresses in Czechia and Slovakia: the town and its
        // district before the street, where `Praha 10` would pass for
        // a street and a house number. Then the line without its first
        // parts, one by one.
        if let (Lookup::NoStreet | Lookup::Unsplit, Some(line)) = (&lookup, line)
            && in_czechia_or_slovakia(atp)
        {
            let mut rest = line;
            for _ in 0..2 {
                let Some((_, tail)) = rest.split_once(',') else {
                    break;
                };
                rest = tail.trim_start();
                used.clear();
                let Ok(parts) = split_line(rest) else {
                    continue;
                };
                let found = self.lookup_parts(atp, parts, used);
                if matches!(found, Lookup::Found(_)) {
                    self.counts.czech_tail.fetch_add(1, Ordering::Relaxed);
                    lookup = found;
                    break;
                }
            }
        }
        // `8000 Székesfehérvár, Farkasvermi köz 1.`, `Budapest, 1204
        // Tátra tér 16`, `6000 Kecskemét Trombita utca 2.`: the
        // postcode and town before the street in Hungary, where `8000
        // Székesfehérvár` would pass for a street and a house number.
        if let (Lookup::NoStreet | Lookup::Unsplit, Some(line)) = (&lookup, line)
            && let Some(found) = self.lookup_hungarian_tail(atp, line, used)
        {
            lookup = found;
        }
        // `Utintie 88 / Lennostontie 2`, `Vasavägen 1 - Vaasantie 1`.
        if let (Lookup::NoStreet | Lookup::Unsplit | Lookup::Corner, Some(line)) = (&lookup, line)
            && let Some(found) = self.lookup_two_streets(atp, line, used)
        {
            lookup = found;
        }
        if !matches!(lookup, Lookup::Found(_)) {
            used.clear();
            if let Some(found) = self.lookup_german_head(atp, line, used) {
                lookup = found;
            }
        }
        if !matches!(lookup, Lookup::Found(_)) {
            used.clear();
            if let Some(found) = self.lookup_benelux(atp, line, used) {
                lookup = found;
            }
        }
        // `Tenancy 1, 100 Miller Street`, `95 Murray St Gawler SA 5118`
        if !matches!(lookup, Lookup::Found(_)) {
            used.clear();
            if let Some(found) = self.lookup_australian(atp, line, used) {
                lookup = found;
            }
        }
        // `Costa Coffee, Lakelands Retail Park, Dublin Road, Cavan`
        if !matches!(lookup, Lookup::Found(_)) {
            used.clear();
            if let Some(found) = self.lookup_irish(atp, line, used) {
                lookup = found;
            }
        }
        if !matches!(lookup, Lookup::Found(_)) {
            used.clear();
            if let Some(found) = self.lookup_polish_head(atp, line, used) {
                lookup = found;
            }
        }
        if !matches!(lookup, Lookup::Found(_)) {
            used.clear();
            if let Some(found) = self.lookup_malay(atp, line, used) {
                lookup = found;
            }
        }
        if !matches!(lookup, Lookup::Found(_)) {
            used.clear();
            if let Some(found) = self.lookup_french_rest(atp, line, used) {
                lookup = found;
            }
        }
        if matches!(lookup, Lookup::NoStreet | Lookup::Unsplit | Lookup::Corner) {
            used.clear();
            if let Some(found) = self.lookup_portuguese_rest(atp, line, used) {
                lookup = found;
            }
        }
        if let (
            Lookup::NoStreet | Lookup::Unsplit | Lookup::Corner | Lookup::Ambiguous,
            Some(line),
        ) = (&lookup, line)
        {
            used.clear();
            if let Some(found) = self.lookup_indian_rest(atp, line, used) {
                lookup = found;
            }
        }
        // `Av Mario Brito Nr 5546, Estrada Nac 107 Km 8.1`: a street and
        // house number before the road and kilometre, on the same road,
        // which Portugal's addresses mostly give that way. The number
        // wins over the kilometre.
        if let Lookup::Found(tags) = &lookup
            && tags.iter().any(|(k, _)| k == "addr:milestone")
            && !tags.iter().any(|(k, _)| k == "addr:housenumber")
            && in_brazil_or_portugal(atp)
        {
            let mut before = Vec::new();
            let street = tags
                .iter()
                .find(|(k, _)| k == "addr:street")
                .map(|(_, v)| v);
            if let Some(Lookup::Found(found)) = self.lookup_portuguese_rest(atp, line, &mut before)
                && found.iter().any(|(k, _)| k == "addr:housenumber")
                && found
                    .iter()
                    .find(|(k, _)| k == "addr:street")
                    .map(|(_, v)| v)
                    == street
            {
                *used = before;
                lookup = Lookup::Found(found);
            }
        }
        let codes = Self::take_warnings(&mut lookup);
        (lookup, line, codes)
    }

    /// The address of `atp` in Hungary from one of the
    /// [hungarian_tails] of `line`, the first that is found: the line
    /// without the postcode and town, the Budapest district or other
    /// text before the street. `None` otherwise, with `used` left empty.
    fn lookup_hungarian_tail<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        if !is_hungary(atp) {
            return None;
        }
        for rest in hungarian_tails(line) {
            used.clear();
            let Ok(parts) = split_line(rest) else {
                continue;
            };
            let found = self.lookup_parts(atp, parts, used);
            if matches!(found, Lookup::Found(_)) {
                self.counts.hungarian_tail.fetch_add(1, Ordering::Relaxed);
                return Some(found);
            }
        }
        used.clear();
        None
    }

    /// The address of `atp` in Poland from a line that gives the town
    /// after the house number, without a comma, as
    /// [polish_street_head] splits it: `Legnicka 49 Chorzów`. The town
    /// stays unparsed. `None` if no street is found, with `used` left
    /// empty.
    fn lookup_polish_head<'p>(
        &self,
        atp: &Place,
        line: Option<&'p str>,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let (street, housenumber) = polish_street_head(line?)?;
        if !in_country(atp, "PL") {
            return None;
        }
        let lookup = self.lookup_parts(atp, Parts::Street(street, housenumber), used);
        if matches!(lookup, Lookup::Found(_)) {
            self.counts.polish_head.fetch_add(1, Ordering::Relaxed);
            Some(lookup)
        } else {
            used.clear();
            None
        }
    }

    /// The address of `atp` in Germany, Austria, Switzerland or
    /// Liechtenstein from a street and house number at the start of
    /// `line`, with other text after them and no comma between, as
    /// [street_number_head] finds them (`Wiener Straße 3 Top 16A`), if
    /// the street is found. The text after is left unparsed. `None`
    /// otherwise, with `used` left empty.
    fn lookup_german_head<'p>(
        &self,
        atp: &Place,
        line: Option<&'p str>,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let (street, housenumber) = street_number_head(line?)?;
        if !in_german_speaking_country(atp) {
            return None;
        }
        let lookup = self.lookup_parts(atp, Parts::Street(street, housenumber), used);
        if matches!(lookup, Lookup::Found(_)) {
            self.counts.german_head.fetch_add(1, Ordering::Relaxed);
            Some(lookup)
        } else {
            used.clear();
            None
        }
    }

    /// The address of `atp` in Australia from the first of
    /// [australian_splits] whose street is found: a street and house
    /// number after a shop, unit or shopping centre, or before the
    /// suburb, state and postcode, or a street alone. The state,
    /// postcode and `Australia` after the street go into `used`. `None`
    /// otherwise, with `used` left empty.
    fn lookup_australian<'p>(
        &self,
        atp: &Place,
        line: Option<&'p str>,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let line = line?;
        if !in_country(atp, "AU") {
            return None;
        }
        for split in australian_splits(line) {
            used.clear();
            let AustralianSplit {
                street,
                housenumber,
                understood,
            } = split;
            let parts = match housenumber {
                Some(housenumber) => Parts::Street(street, housenumber),
                None => Parts::StreetOnly(street),
            };
            let lookup = self.lookup_parts(atp, parts, used);
            if matches!(lookup, Lookup::Found(_)) {
                used.extend(understood);
                self.counts.australian_split.fetch_add(1, Ordering::Relaxed);
                if housenumber.is_none() {
                    self.counts
                        .australian_street_only
                        .fetch_add(1, Ordering::Relaxed);
                }
                return Some(lookup);
            }
        }
        used.clear();
        None
    }

    /// The address of `atp` in Ireland from the first of
    /// [irish_splits] whose street is found: a street, maybe with the
    /// house number before it, among the parts of the line. The county,
    /// Eircode and Dublin district go into `used`. `None` otherwise,
    /// with `used` left empty.
    fn lookup_irish<'p>(
        &self,
        atp: &Place,
        line: Option<&'p str>,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let line = line?;
        if !in_country(atp, "IE") {
            return None;
        }
        for split in irish_splits(line) {
            used.clear();
            let IrishSplit {
                street,
                housenumber,
                understood,
            } = split;
            let parts = match housenumber {
                Some(housenumber) => Parts::Street(street, housenumber),
                None => Parts::StreetOnly(street),
            };
            let mut lookup = self.lookup_parts(atp, parts, used);
            // `Harolds Cross Road` for `Harold's Cross Road`, `Lower Castle
            // Street` for `Castle Street Lower`.
            if matches!(lookup, Lookup::NoStreet)
                && let Ok(name) = self.find_irish_street(atp, street)
            {
                used.clear();
                used.push(street);
                let mut tags = vec![("addr:street".to_string(), name.to_string())];
                if let Some(housenumber) = housenumber {
                    used.push(housenumber);
                    tags.push((
                        "addr:housenumber".to_string(),
                        osm_housenumber(atp, housenumber),
                    ));
                }
                tags.sort();
                lookup = Lookup::Found(tags);
            }
            if matches!(lookup, Lookup::Found(_)) {
                used.extend(understood);
                self.counts.irish_split.fetch_add(1, Ordering::Relaxed);
                if housenumber.is_none() {
                    self.counts
                        .irish_street_only
                        .fetch_add(1, Ordering::Relaxed);
                }
                return Some(lookup);
            }
        }
        used.clear();
        None
    }

    /// The address of `atp` in the Netherlands, Belgium or Luxembourg
    /// from the first of [benelux_splits] whose street is found. The text that the split understood besides the street and number
    /// goes into `used`. `None` otherwise, with `used` left empty.
    fn lookup_benelux<'p>(
        &self,
        atp: &Place,
        line: Option<&'p str>,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let line = line?;
        if !in_benelux(atp) {
            return None;
        }
        for split in benelux_splits(line) {
            used.clear();
            let lookup =
                self.lookup_parts(atp, Parts::Street(split.street, split.housenumber), used);
            if matches!(lookup, Lookup::Found(_)) {
                used.extend(split.understood);
                self.counts.benelux_split.fetch_add(1, Ordering::Relaxed);
                return Some(lookup);
            }
        }
        used.clear();
        None
    }

    /// The address of `atp` in Malaysia, Singapore, Brunei or Indonesia
    /// from the first of [malay_splits] of `line` whose street is found:
    /// a street and house number, or a street alone. The text that the
    /// split understood besides them (`No.`, `Blk`) is understood too.
    /// `None` otherwise, with `used` left empty.
    fn lookup_malay<'p>(
        &self,
        atp: &Place,
        line: Option<&'p str>,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let line = line?;
        if !in_malay_country(atp) {
            return None;
        }
        for split in malay_splits(line) {
            used.clear();
            let parts = match split.housenumber {
                Some(housenumber) => Parts::Street(split.street, housenumber),
                None => Parts::StreetOnly(split.street),
            };
            let lookup = self.lookup_parts(atp, parts, used);
            if matches!(lookup, Lookup::Found(_)) {
                used.extend(split.understood);
                self.counts.malay.fetch_add(1, Ordering::Relaxed);
                return Some(lookup);
            }
        }
        used.clear();
        None
    }

    /// The address of `atp` in Finland, Estonia, Sweden, Norway or Belgium from
    /// a line that joins two streets, or two names of one street, with `/` or ` -
    /// `, as [two_streets] splits it: from the first half whose street
    /// OSM has nearby, then the second (`Tuottajantie / Yrittäjäntie
    /// 1`). If the other half names another street nearby, that street
    /// is `addr:street:corner`; if it names the same one, as Finland's
    /// bilingual towns do (`Vasavägen 1 - Vaasantie 1`), it is
    /// understood too. `None` if neither half is found, with `used`
    /// left empty.
    fn lookup_two_streets<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        if !(in_nordic_country(atp) || in_country(atp, "BE")) {
            return None;
        }
        let (first, second) = two_streets(line)?;
        for (half, other) in [(first, second), (second, first)] {
            used.clear();
            let Ok(parts) = split_line(half) else {
                continue;
            };
            let Lookup::Found(mut tags) = self.lookup_parts(atp, parts, used) else {
                continue;
            };
            self.counts.two_streets.fetch_add(1, Ordering::Relaxed);
            let street = tags
                .iter()
                .find(|(k, _)| k == "addr:street")
                .map(|(_, v)| v.clone());
            let other_street = match split_street_address(other) {
                SplitAddress::Street { street, .. } => street,
                _ => other,
            };
            if let Ok(name) = self.find_street(atp, other_street) {
                if street.as_deref() != Some(name) {
                    self.counts
                        .two_streets_corner
                        .fetch_add(1, Ordering::Relaxed);
                    tags.push(("addr:street:corner".to_string(), name.to_string()));
                    tags.sort();
                    used.push(other_street);
                } else {
                    used.push(other);
                }
            }
            return Some(Lookup::Found(tags));
        }
        used.clear();
        None
    }

    /// The street of a line in Finland, Estonia, Sweden or Norway
    /// without a house number, as [nordic_street_without_number] finds
    /// it (`Aittatie`, `Rakvere mnt`, `Hemnevegen`), if OSM has the street nearby. The tags have no
    /// `addr:housenumber`. `None` otherwise, with `used` left empty.
    fn lookup_nordic_no_number<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        if !in_nordic_country(atp) {
            return None;
        }
        let street = nordic_street_without_number(line)?;
        let name = self.find_street(atp, street).ok()?;
        used.push(street);
        self.counts.nordic_no_number.fetch_add(1, Ordering::Relaxed);
        Some(Lookup::Found(vec![(
            "addr:street".to_string(),
            name.to_string(),
        )]))
    }

    /// The address of `atp` in France from what the general rules
    /// don't split, or split into no street that OSM has: a house
    /// number and street after other text ([Self::lookup_french_inside]),
    /// two house numbers ([several_numbers]), or no house number at
    /// all ([Self::lookup_french_no_number]). `None` if none of these
    /// is found, with `used` left empty.
    fn lookup_french_rest<'p>(
        &self,
        atp: &Place,
        line: Option<&'p str>,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let line = line?;
        if !is_france(atp) {
            return None;
        }
        if let Some(found) = self.lookup_french_inside(atp, Some(line), used) {
            return Some(found);
        }
        // `19 et 21 rue du Mont Valérien`
        if let Some((street, first, numbers, housenumber)) = several_numbers(line) {
            let lookup = self.lookup_parts(atp, Parts::Street(street, first), used);
            if let Lookup::Found(mut tags) = lookup {
                for (key, value) in tags.iter_mut() {
                    if key == "addr:housenumber" {
                        *value = housenumber.clone();
                    }
                }
                used.push(numbers);
                self.counts.french_several.fetch_add(1, Ordering::Relaxed);
                return Some(Lookup::Found(tags));
            }
            used.clear();
        }
        self.lookup_french_no_number(atp, line, used)
    }

    /// The street of a French `line` without a house number: a street
    /// with its type (`PLACE DE LA MAIRIE`), or without it (`de la
    /// resistance`, as Renault's dealers write them). The tags have no
    /// `addr:housenumber`. Lieux-dits without a number (`Le Bourg`)
    /// are left alone: as `addr:place`, they agreed with the matched
    /// OSM feature too rarely; see "France" in
    /// `docs/notes/2026-12-11-address-formats.md`.
    fn lookup_french_no_number<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        if let Some(street) = street_without_number(line) {
            let name = self.find_street(atp, street).ok()?;
            used.push(street);
            self.counts.french_no_number.fetch_add(1, Ordering::Relaxed);
            return Some(Lookup::Found(vec![(
                "addr:street".to_string(),
                name.to_string(),
            )]));
        }
        let name = untyped_street(line)?;
        let street = self.find_untyped_french(atp, name).ok()?;
        used.push(name);
        self.counts.french_untyped.fetch_add(1, Ordering::Relaxed);
        Some(Lookup::Found(vec![(
            "addr:street".to_string(),
            street.to_string(),
        )]))
    }

    /// The one street near `atp` whose name, without its French street
    /// type, is `name`, both without articles and prepositions: `Rue de
    /// la Résistance` for `de la resistance`. [Lookup::Ambiguous] if
    /// `Rue de Verdun` and `Avenue de Verdun` both fit.
    fn find_untyped_french(&self, atp: &Place, name: &str) -> Result<&'a str, Lookup> {
        let bare = bare_name(name);
        if bare.is_empty() {
            return Err(Lookup::NoStreet);
        }
        let wanted = street_key(&bare);
        let same = |candidate: &str| {
            without_street_type(candidate)
                .is_some_and(|rest| same_words(&wanted, &street_key(&bare_name(rest))))
        };
        let cell = CellID(atp.s2_cell_id);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => return Ok(name),
                Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                Err(_) => {}
            }
        }
        result
    }

    /// The address of `atp` in France from a house number and street
    /// after other text in `line`, as [number_and_street] finds them
    /// (`McDonald's 116 Boulevard Victor Bordier`), if the street is
    /// found; `None` otherwise, with `used` left empty.
    fn lookup_french_inside<'p>(
        &self,
        atp: &Place,
        line: Option<&'p str>,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let (street, housenumber) = number_and_street(line?)?;
        if !is_france(atp) {
            return None;
        }
        let lookup = self.lookup_parts(atp, Parts::Street(street, housenumber), used);
        if matches!(lookup, Lookup::Found(_)) {
            self.counts.french_inside.fetch_add(1, Ordering::Relaxed);
            Some(lookup)
        } else {
            used.clear();
            None
        }
    }

    fn lookup_parts<'p>(&self, atp: &Place, parts: Parts<'p>, used: &mut Vec<&'p str>) -> Lookup {
        let (street, housenumber) = match parts {
            Parts::Street(street, housenumber) => (street, housenumber),
            Parts::Milestone(road, km, no_number, housenumber, cross) => {
                used.extend([road, km]);
                used.extend(housenumber);
                let mut lookup = self.lookup_milestone(atp, road, km, no_number, housenumber);
                // `RUTA 8 KM 50 ESQ. ACCESO A DERQUI`
                if let Lookup::Found(tags) = &mut lookup
                    && let Some(cross) = cross
                    && let Some((_, street)) = tags.iter().find(|(k, _)| k == "addr:street")
                    && let Some((written, name)) = self.find_cross_street(atp, cross, street)
                {
                    used.push(written);
                    tags.push(("addr:street:corner".to_string(), name.to_string()));
                    tags.sort();
                }
                return lookup;
            }
            Parts::Crossing(crossing) => return self.lookup_crossing(atp, crossing, used),
            // `ж.к. Люлин 4, бл. 417`
            Parts::Block(estate, block) => {
                let Some(place) = self.find_estate(atp, estate) else {
                    self.counts.block_no_estate.fetch_add(1, Ordering::Relaxed);
                    return Lookup::NoStreet;
                };
                self.counts.block.fetch_add(1, Ordering::Relaxed);
                used.extend([estate, block]);
                return Lookup::Found(vec![
                    ("addr:housenumber".to_string(), osm_block(block)),
                    ("addr:place".to_string(), place),
                ]);
            }
            // `ул. Петко Каравелов, бл.20`
            Parts::StreetBlock(street, block) => {
                let name = match self.find_street(atp, street) {
                    Ok(name) => name,
                    Err(lookup) => {
                        self.counts
                            .street_block_no_street
                            .fetch_add(1, Ordering::Relaxed);
                        return lookup;
                    }
                };
                self.counts.street_block.fetch_add(1, Ordering::Relaxed);
                used.extend([street, block]);
                return Lookup::Found(vec![
                    ("addr:housenumber".to_string(), osm_block(block)),
                    ("addr:street".to_string(), name.to_string()),
                ]);
            }
            // `Алматы, Микрорайон Коктем-2 19`
            Parts::Microdistrict(microdistrict, housenumber) => {
                let Some((key, name)) = self.find_microdistrict(atp, microdistrict) else {
                    self.counts
                        .microdistrict_not_found
                        .fetch_add(1, Ordering::Relaxed);
                    return Lookup::NoStreet;
                };
                let count = match key {
                    "addr:street" => &self.counts.microdistrict_street,
                    _ => &self.counts.microdistrict_place,
                };
                count.fetch_add(1, Ordering::Relaxed);
                used.extend([microdistrict, housenumber]);
                return Lookup::Found(vec![
                    (
                        "addr:housenumber".to_string(),
                        osm_housenumber(atp, housenumber),
                    ),
                    (key.to_string(), name),
                ]);
            }
            // `деревня Мотяково, Деревня Мотяково 6а`
            Parts::Place(place, housenumber) => {
                used.extend([place, housenumber]);
                let housenumber = (
                    "addr:housenumber".to_string(),
                    osm_housenumber(atp, housenumber),
                );
                if let Some(name) = self.find_village(atp, place) {
                    self.counts.place.fetch_add(1, Ordering::Relaxed);
                    return Lookup::Found(vec![housenumber, ("addr:place".to_string(), name)]);
                }
                // `Канск, Посёлок Мелькомбината 21а`: a part of a town
                // whose name OSM gives to a street.
                return match self.find_street(atp, place) {
                    Ok(name) => {
                        self.counts.place_as_street.fetch_add(1, Ordering::Relaxed);
                        Lookup::Found(vec![
                            housenumber,
                            ("addr:street".to_string(), name.to_string()),
                        ])
                    }
                    Err(lookup) => {
                        self.counts.place_unknown.fetch_add(1, Ordering::Relaxed);
                        lookup
                    }
                };
            }
            // `85, 04417 Slanská Huta`
            Parts::NumberThenVillage(village, number) => {
                let Some(name) = self.find_addr_place(atp, village) else {
                    return Lookup::NoStreet;
                };
                self.counts.czech_place.fetch_add(1, Ordering::Relaxed);
                used.extend([village, number]);
                return Lookup::Found(self.czech_tags(
                    atp,
                    ("addr:place", name),
                    number,
                    true,
                    false,
                ));
            }
            // `Cumhuriyet Mh. Karlıdere Cd.`
            Parts::StreetOnly(street) => {
                used.push(street);
                let found = match self.find_street(atp, street) {
                    Err(Lookup::NoStreet) => self.find_malay_street(atp, street),
                    found => found,
                };
                return match found {
                    Ok(name) => Lookup::Found(vec![("addr:street".to_string(), name.to_string())]),
                    Err(lookup) => lookup,
                };
            }
            // `Rákóczi út hrsz 483.`, `0116/12 hrsz.`
            Parts::Parcel(parcel) => return self.lookup_parcel(atp, parcel, used),
            // `Calle Mayor S/N`
            Parts::NoNumber(parts) => {
                // `Via Roma Snc 1`, as Poste Italiane writes its post boxes.
                used.extend(parts.post_box);
                let lookup = self.lookup_no_number(atp, parts.street, used);
                // `Estrada Nacional 204, Lagoa, s/n`, if `Lagoa` is no street.
                let mut lookup = match (lookup, parts.before) {
                    (Lookup::NoStreet, Some(before)) => self.lookup_no_number(atp, before, used),
                    (lookup, _) => lookup,
                };
                // OSM has no key for the number, so we made one up; see
                // "Post box numbers" in `docs/notes/2026-12-11-address-formats.md`.
                if let (Lookup::Found(tags), Some(number)) = (&mut lookup, parts.post_box)
                    && is_post_box(atp)
                {
                    tags.push(("post_box:ref".to_string(), number.to_string()));
                }
                return lookup;
            }
        };
        // `Nakomiady b/n, Nakomiady 11-400`: a Polish postcode, not a
        // house number.
        if polish_postcode(housenumber) && in_country(atp, "PL") {
            self.counts.polish_postcode.fetch_add(1, Ordering::Relaxed);
            return Lookup::NoStreet;
        }
        // Only for a plain street and house number: at a corner, the
        // other street may be on another side of the same name.
        let find = |street: &str| match self.find_street(atp, street) {
            Err(Lookup::NoStreet) => (self.find_loose(atp, street), true),
            found => (found, false),
        };
        // `Nová Ves č.p. 213`, `Veleslavínova č. p. 293`: the number is
        // a *číslo popisné*. The marker counts as understood.
        let czech = in_czechia_or_slovakia(atp);
        let written = street;
        let (street, conscription) = if czech {
            strip_conscription_marker(street)
        } else {
            (street, false)
        };
        let (mut found, mut loose) = find(street);
        if czech && matches!(found, Err(Lookup::NoStreet)) {
            found = self.find_czech_street(atp, street);
        } else if matches!(found, Err(Lookup::NoStreet)) {
            found = self.find_shortened_street(atp, street);
        }
        // `JL. A. YANI` for `Jalan Jenderal Ahmad Yani`.
        if matches!(found, Err(Lookup::NoStreet)) {
            found = self.find_malay_street(atp, street);
        }
        // `Petőfi u.`, which the usual matching takes for `Petőfi út`
        // as well as `Petőfi utca`; `u.` is `utca`.
        if is_hungary(atp)
            && match found {
                Err(Lookup::Ambiguous) => true,
                Ok(name) => other_hungarian_type(street, name),
                Err(_) => false,
            }
            && let Ok(name) = self.find_hungarian_type(atp, street)
        {
            found = Ok(name);
        }
        // `Szent Imre utca` for `Szent Imre út`, `Kossuth u.` for
        // `Kossuth Lajos utca`. Only with the number after the name, as
        // Hungarian addresses write it: in `6782 Mórahalom`, a postcode
        // and town, `Mórahalom` would pass for OSM's `Mórahalom északi
        // elkerülő`.
        if matches!(found, Err(Lookup::NoStreet))
            && is_hungary(atp)
            && number_after_name(atp, street, housenumber)
        {
            found = self.find_hungarian_street(atp, street);
        }
        // `Burg. Keyzerweg` for `Burgemeester Keijzerweg`.
        if matches!(found, Err(Lookup::NoStreet)) && in_benelux(atp) {
            found = self.find_benelux_street(atp, street);
        }
        // `Sienkiewicza` for `Henryka Sienkiewicza`.
        if matches!(found, Err(Lookup::NoStreet)) && in_country(atp, "PL") {
            found = self.find_polish_street(atp, street);
        }
        // `Weblingergürtel` for `Weblinger Gürtel`.
        if matches!(found, Err(Lookup::NoStreet)) && in_german_speaking_country(atp) {
            found = self.find_compound_street(atp, street);
        }
        let mut street = street;
        // `Ηρώων Πολυτεχνείου 59 & Γλάδστωνος 2`, `Σοφοκλέους & Βικέλα 1`.
        if matches!(found, Err(Lookup::NoStreet))
            && let Some(lookup) = self.lookup_greek_corner(atp, street, housenumber)
        {
            used.extend([street, housenumber]);
            return lookup;
        }
        // `ΛΑΜΙΑ - ΛΕΩΝΙΔΟΥ 9`, `28ης Οκτωβρίου (Πατησίων) 107`
        // `Ε.Ο. Τρικάλων - Ιωαννίνων 156`, a road between two towns.
        if matches!(found, Err(Lookup::NoStreet))
            && street.contains(['-', '–'])
            && let Ok(name) = self.find_greek_road(atp, street)
        {
            found = Ok(name);
        }
        if matches!(found, Err(Lookup::NoStreet)) && greek_rules(atp) {
            for part in greek_street_parts(street) {
                if let Ok(name) = self.find_street(atp, part) {
                    self.counts.greek_part.fetch_add(1, Ordering::Relaxed);
                    (found, street) = (Ok(name), part);
                    break;
                }
            }
        }
        // `401 Main St 200`, `2424 Main St SUITE`: a unit or floor
        // after the street, in the US and Canada; see [unit_tail].
        if matches!(found, Err(Lookup::NoStreet))
            && in_us_or_canada(atp)
            && let Some(tail) = unit_tail(street)
        {
            let (tail_found, tail_loose) = find(tail.street);
            if tail_found.is_ok() {
                self.counts.unit_tail.fetch_add(1, Ordering::Relaxed);
                (found, loose, street) = (tail_found, tail_loose, tail.street);
                // A unit word without a number says nothing.
                if tail.kind == TailKind::Word {
                    used.push(tail.text);
                }
            }
        }
        // The house number as OSM would write it, if not as written.
        let mut osm_number = None;
        if matches!(found, Err(Lookup::NoStreet)) && is_france(atp) {
            // `1 Rue Jean Mermoz - 92500 Rueil-Malmaison`, `14 Rue de
            // Sevres Boulogne-Billancourt`
            let city = atp
                .tags
                .iter()
                .find(|(k, _)| k == "addr:city")
                .map(|(_, v)| v.as_str());
            let head = street_before_tail(street);
            let heads = [
                head,
                city.and_then(|city| without_city(head.unwrap_or(street), city)),
            ];
            for head in heads.into_iter().flatten() {
                let (tail_found, tail_loose) = find(head);
                if tail_found.is_ok() {
                    self.counts.french_tail.fetch_add(1, Ordering::Relaxed);
                    (found, loose, street) = (tail_found, tail_loose, head);
                    break;
                }
            }
            // `52 B AVENUE DU MARECHAL FOCH`
            if matches!(found, Err(Lookup::NoStreet))
                && housenumber.bytes().all(|b| b.is_ascii_digit())
                && let Some((letter, rest)) = letter_before_street(street)
            {
                let rest = street_before_tail(rest).unwrap_or(rest);
                let (letter_found, letter_loose) = find(rest);
                if letter_found.is_ok() {
                    self.counts.french_letter.fetch_add(1, Ordering::Relaxed);
                    // The letter is a slice of the line, between the
                    // number and `rest`.
                    used.push(&street[..letter.len_utf8()]);
                    osm_number = Some(with_letter(housenumber, letter));
                    (found, loose, street) = (letter_found, letter_loose, rest);
                }
            }
        }
        // `Rametzhofen 6`: a village that numbers its houses without
        // streets, as many do in Austria, Germany and Switzerland, and
        // a lieu-dit in France (`3 LE HAUT BOIS`, `50 Lieu-dit
        // Trélidan`).
        if matches!(found, Err(Lookup::NoStreet))
            && numbers_houses_by_place(atp)
            && number_after_name(atp, street, housenumber)
            && !names_a_street(street)
            && let Some(name) = self.find_numbered_village(atp, street)
        {
            self.counts.village.fetch_add(1, Ordering::Relaxed);
            used.extend([street, housenumber]);
            return Lookup::Found(vec![
                (
                    "addr:housenumber".to_string(),
                    osm_housenumber(atp, housenumber),
                ),
                ("addr:place".to_string(), name),
            ]);
        }
        // `Stankovany 133`: a village without streets, which OSM's
        // addresses there name as `addr:place`. The number comes after
        // the village, or it is a postcode, as in `25301 Hostivice`.
        if czech
            && matches!(found, Err(Lookup::NoStreet))
            && housenumber.as_ptr() > street.as_ptr()
            && let Some(name) = self.find_addr_place(atp, street)
        {
            self.counts.czech_place.fetch_add(1, Ordering::Relaxed);
            used.extend([written, housenumber]);
            return Lookup::Found(self.czech_tags(
                atp,
                ("addr:place", name),
                housenumber,
                true,
                conscription,
            ));
        }
        used.extend([if czech { written } else { street }, housenumber]);
        match found {
            Ok(name) if czech => Lookup::Found(self.czech_tags(
                atp,
                ("addr:street", name.to_string()),
                housenumber,
                false,
                conscription,
            )),
            Ok(name) => {
                let mut tags = vec![
                    (
                        "addr:housenumber".to_string(),
                        osm_number.unwrap_or_else(|| osm_housenumber(atp, housenumber)),
                    ),
                    ("addr:street".to_string(), name.to_string()),
                ];
                // `Troy Road` for `N. Troy Road`: maybe another street.
                if loose
                    && let (Some(a), Some(b)) = (loose_key(street), loose_key(name))
                    && !a.same_directions(&b)
                {
                    tags.push((WARNING_TAG.to_string(), DIRECTION_DIFFERS.to_string()));
                }
                Lookup::Found(tags)
            }
            Err(lookup) => lookup,
        }
    }

    /// The address of a Greek line that names two streets at a corner,
    /// joined by `&` or `και` (*and*), split into `street` and
    /// `housenumber` as `Ηρώων Πολυτεχνείου 59 & Γλάδστωνος` and `2`,
    /// or `Σοφοκλέους & Βικέλα` and `1`. With a number on both
    /// streets, the address is on the first; with one number, on the
    /// street that it follows, as OSM's addresses mostly have it. The
    /// other street is `addr:street:corner` if OSM has it nearby. None
    /// if the line isn't in Greece or has no such join, or if OSM has
    /// no such street nearby. Tried only once the whole name isn't a
    /// street, since some are, such as `Καραολή και Δημητρίου`.
    fn lookup_greek_corner(&self, atp: &Place, street: &str, housenumber: &str) -> Option<Lookup> {
        if !greek_rules(atp) {
            return None;
        }
        let (left, right) = [
            " & ", "&", " και ", " ΚΑΙ ", " Και ", " kai ", " KAI ", " and ",
        ]
        .iter()
        .find_map(|j| street.split_once(j))
        .map(|(l, r)| (l.trim(), r.trim()))
        .filter(|(l, r)| !l.is_empty() && !r.is_empty())?;
        let (main, number, cross) = match split_street_address(left) {
            SplitAddress::Street {
                street: s,
                housenumber: h,
            } if left.ends_with(h) => (s, h, right),
            _ => (right, housenumber, left),
        };
        let name = self.find_street(atp, main).ok()?;
        self.counts.greek_corner.fetch_add(1, Ordering::Relaxed);
        let mut tags = vec![
            ("addr:housenumber".to_string(), osm_housenumber(atp, number)),
            ("addr:street".to_string(), name.to_string()),
        ];
        if let Ok(cross) = self.find_street(atp, cross)
            && cross != name
        {
            tags.push(("addr:street:corner".to_string(), cross.to_string()));
        }
        Some(Lookup::Found(tags))
    }

    /// The address of a Hungarian line with a parcel number instead of
    /// a house number, as OSM Hungary tags it: `addr:conscriptionnumber`
    /// as written, with any leading zero, and `addr:street` if the line
    /// names a street. Without a street, the parcel number alone, which
    /// is unique within the town. Only in Hungary: elsewhere, as in
    /// Czechia and Slovakia, `addr:conscriptionnumber` is something
    /// else. See "Hungary" in `docs/notes/2026-12-11-address-formats.md`.
    fn lookup_parcel<'p>(
        &self,
        atp: &Place,
        parcel: Parcel<'p>,
        used: &mut Vec<&'p str>,
    ) -> Lookup {
        if !is_hungary(atp) {
            return Lookup::Unsplit;
        }
        let number = (
            "addr:conscriptionnumber".to_string(),
            parcel.parcel.to_string(),
        );
        let Some(street) = parcel.street else {
            self.counts.parcel.fetch_add(1, Ordering::Relaxed);
            self.counts.parcel_no_street.fetch_add(1, Ordering::Relaxed);
            used.push(parcel.parcel);
            return Lookup::Found(vec![number]);
        };
        match self.find_street(atp, street) {
            Ok(name) => {
                self.counts.parcel.fetch_add(1, Ordering::Relaxed);
                used.extend([street, parcel.parcel]);
                Lookup::Found(vec![number, ("addr:street".to_string(), name.to_string())])
            }
            Err(lookup) => lookup,
        }
    }

    /// Looks up `street` of a line that says it has no house number,
    /// and adds it to `used`. If OSM has no such street, but it ends in
    /// a house number (`Carretera de Ojén 180, s/n`), the address gets
    /// that number.
    fn lookup_no_number<'p>(
        &self,
        atp: &Place,
        street: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Lookup {
        match self.find_street(atp, street) {
            Ok(name) => {
                used.push(street);
                Lookup::Found(vec![
                    ("addr:street".to_string(), name.to_string()),
                    ("nohousenumber".to_string(), "yes".to_string()),
                ])
            }
            Err(Lookup::NoStreet) => match split_street_address(street) {
                SplitAddress::Street {
                    street,
                    housenumber,
                } => match self.find_street(atp, street) {
                    Ok(name) => {
                        used.extend([street, housenumber]);
                        Lookup::Found(vec![
                            (
                                "addr:housenumber".to_string(),
                                osm_housenumber(atp, housenumber),
                            ),
                            ("addr:street".to_string(), name.to_string()),
                        ])
                    }
                    Err(lookup) => lookup,
                },
                _ => Lookup::NoStreet,
            },
            Err(lookup) => lookup,
        }
    }

    /// The tags of an address in Czechia or Slovakia: `name`, as
    /// `addr:street` or `addr:place`, and the house number as
    /// [czech_numbers] splits it, sorted by key as other found
    /// addresses are.
    fn czech_tags(
        &self,
        atp: &Place,
        name: (&str, String),
        housenumber: &str,
        village: bool,
        conscription: bool,
    ) -> Vec<(String, String)> {
        let mut housenumber = osm_housenumber(atp, housenumber);
        if name.0 == "addr:street"
            && let Some(found) =
                self.find_house_number(atp, &name.1, &housenumber, village, conscription)
        {
            housenumber = found;
        }
        let numbers = czech_numbers(&housenumber, village, conscription);
        if numbers.iter().any(|(k, _)| *k == "addr:streetnumber") {
            self.counts.czech_numbers.fetch_add(1, Ordering::Relaxed);
        }
        let mut tags: Vec<(String, String)> = numbers
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .chain(std::iter::once((name.0.to_string(), name.1)))
            .collect();
        tags.sort();
        tags
    }

    /// Both numbers of the house `housenumber` on `street` near `atp`, in
    /// Czechia or Slovakia, as OSM's addresses there have them (see
    /// [crate::pipeline::osm::house_numbers_path]), if they differ from
    /// `housenumber`:
    ///
    /// - A single number is OSM's `addr:streetnumber` or its
    ///   `addr:conscriptionnumber`, if just one address on the street
    ///   nearby has it so: `5` gives `18/5`, and `18` does too. If one
    ///   address has it as its street number and another as its
    ///   conscription number, it stays alone. After a marker such as
    ///   `č.p.` (`conscription`), only the conscription number counts.
    /// - Two numbers that OSM only has the other way round, and not as
    ///   written, are swapped: `218/669` gives `669/218`.
    fn find_house_number(
        &self,
        atp: &Place,
        street: &str,
        housenumber: &str,
        village: bool,
        conscription: bool,
    ) -> Option<String> {
        let table = self.house_numbers.as_ref()?;
        if village {
            return None;
        }
        let on_street = || {
            table
                .near_cell(CellID(atp.s2_cell_id))
                .filter(move |row| row.name == street)
                .filter_map(|row| row.match_name.split_once('/'))
        };
        if let Some((first, second)) = housenumber.split_once('/') {
            let mut as_written = false;
            let mut swapped = false;
            for (c, s) in on_street() {
                as_written |= c == first && s.eq_ignore_ascii_case(second);
                swapped |= c == second && s.eq_ignore_ascii_case(first);
            }
            if swapped && !as_written {
                self.counts.czech_swapped.fetch_add(1, Ordering::Relaxed);
                return Some(format!("{second}/{first}"));
            }
            return None;
        }
        let (mut by_street, mut by_conscription) = (None, None);
        let (mut several_street, mut several_conscription) = (false, false);
        for (c, s) in on_street() {
            let numbers = (c, s);
            if !conscription && s.eq_ignore_ascii_case(housenumber) {
                several_street |= by_street.is_some_and(|n| n != numbers);
                by_street = Some(numbers);
            }
            if c == housenumber {
                several_conscription |= by_conscription.is_some_and(|n| n != numbers);
                by_conscription = Some(numbers);
            }
        }
        let (c, s) = match (by_street, by_conscription) {
            // `5/5`
            (Some(a), Some(b)) if a == b && !several_street && !several_conscription => a,
            (Some(_), Some(_)) => {
                self.counts
                    .czech_number_ambiguous
                    .fetch_add(1, Ordering::Relaxed);
                return None;
            }
            (Some(n), None) if !several_street => n,
            (None, Some(n)) if !several_conscription => n,
            _ => return None,
        };
        self.counts
            .czech_other_number
            .fetch_add(1, Ordering::Relaxed);
        Some(format!("{c}/{s}"))
    }

    /// The `addr:place` that OSM's addresses near `atp` give to the
    /// village `village`, as written in a Czech or Slovak address
    /// without a street (`Stankovany 133`), if just one spelling
    /// nearby fits: from the neighbourhood-name index, which has the
    /// `addr:place` of OSM's addresses. Only these, not the admin
    /// units or place nodes, since a village with streets has its
    /// addresses on the streets in OSM, and `Holice 457` there is no
    /// address that OSM would write.
    fn find_addr_place(&self, atp: &Place, village: &str) -> Option<String> {
        let table = self.neighbourhoods.as_ref()?;
        let key = match_key(village);
        if key.is_empty() {
            return None;
        }
        let mut found: Option<&str> = None;
        for candidate in table.near_cell(CellID(atp.s2_cell_id)) {
            if match_key(candidate.match_name) != key || found == Some(candidate.name) {
                continue;
            }
            if found.is_some() {
                return None;
            }
            found = Some(candidate.name);
        }
        found.map(str::to_string)
    }

    /// The OSM name of the housing estate `estate`, as written in a
    /// Bulgarian block address (`ж.к. Люлин 4`, `жк. Люлин 4`), that
    /// `atp` lies in or near; see [estate_key].
    ///
    /// First the areas of the admin-unit table that contain `atp`:
    /// Sofia maps its estates as `admin_level=9` boundaries (`ж.к.
    /// Младост 1`) or `place=quarter` areas (`ж.к. Люлин 6`). Then the
    /// `place=suburb`, `quarter` and `neighbourhood` nodes of the
    /// neighbourhood-name index, as Varna maps them (`кв. Христо
    /// Ботев`), if just one name nearby fits. As OSM spells it, with
    /// its `ж.к.` or `кв.`.
    fn find_estate(&self, atp: &Place, estate: &str) -> Option<String> {
        self.find_place(atp, estate, estate_key, false)
    }

    /// The OSM name of the village `village`, as written in a Russian
    /// address without a street (`Деревня Мотяково`, `посёлок Углово`),
    /// that `atp` lies in or near; see [village_key]. As for
    /// [Streets::find_estate], first the areas of the admin-unit table
    /// that contain `atp`, such as `place=village` areas; then the
    /// place nodes of the place-name index within about 2 km (villages
    /// and hamlets) or 18 km (towns), if just one name there fits. As
    /// OSM spells it, mostly without `деревня` or `посёлок`.
    fn find_village(&self, atp: &Place, village: &str) -> Option<String> {
        self.find_place(atp, village, village_key, true)
    }

    /// The OSM name of the place `written` that `atp` lies in or near,
    /// comparing match keys with and without the word that `strip`
    /// drops (`ж.к.`, `деревня`): the areas of the admin-unit table
    /// that contain `atp`, then the neighbourhood-name index, then, if
    /// `place_nodes`, the place-name index. In an index, just one
    /// name nearby may fit.
    fn find_place(
        &self,
        atp: &Place,
        written: &str,
        strip: fn(&str) -> Option<&str>,
        place_nodes: bool,
    ) -> Option<String> {
        let key = match_key(written);
        let base = strip(&key).unwrap_or(&key).to_string();
        if let Some(name) = self.admin_place(atp, &key, &base, false) {
            return Some(name);
        }
        if let Some(found) = self.neighbourhood_place(atp, &base, strip) {
            return found;
        }
        if place_nodes && let Some(found) = self.place_node(atp, &base, strip) {
            return found;
        }
        None
    }

    /// The OSM name of the village `written` in Germany, Austria or
    /// Switzerland, whose houses are numbered without streets
    /// (`Rametzhofen 6`), as OSM's addresses spell it: first the
    /// `addr:place` of OSM's addresses nearby (in the
    /// neighbourhood-name index), then the place nodes nearby, then the
    /// areas of the admin-unit table that contain `atp`, but only by
    /// their `name`. In Austria, these areas include cadastral
    /// communities, such as `Katastralgemeinde Hart` with `short_name`
    /// `Hart`, which OSM's addresses call `Hart bei Gleisdorf` or
    /// `Hart`, but never by the name of the area.
    ///
    /// In France, a lieu-dit, maybe after `Lieu-dit` or `LD` (`50
    /// Lieu-dit Trélidan`), and only as OSM's addresses nearby spell it:
    /// place nodes and admin units there are mostly villages and towns
    /// with streets, and `15 PLOUGUERNEAU` names no address.
    fn find_numbered_village(&self, atp: &Place, written: &str) -> Option<String> {
        let france = is_france(atp);
        let key = match_key(if france {
            without_lieu_dit(written)
        } else {
            written
        });
        let none = |_: &str| None;
        if let Some(found) = self.neighbourhood_place(atp, &key, none) {
            return found;
        }
        if france {
            return None;
        }
        if let Some(found) = self.place_node(atp, &key, none) {
            return found;
        }
        self.admin_place(atp, &key, &key, true)
    }

    /// The name of an area of the admin-unit table that contains
    /// `atp`, and has a name with the match key `base` or `key`; if
    /// `by_name`, only its `name`.
    fn admin_place(&self, atp: &Place, key: &str, base: &str, by_name: bool) -> Option<String> {
        let admin = self.admin.as_ref()?;
        let ll = s2::latlng::LatLng::from(CellID(atp.s2_cell_id));
        let mut stats = AdminLookupStats::default();
        admin
            .units_at(ll.lat.deg(), ll.lng.deg(), &mut stats)
            .into_iter()
            .find_map(|unit| {
                if by_name {
                    let name = unit.name();
                    return (match_key(name) == key).then_some(name);
                }
                unit.match_key(base)
                    .or_else(|| unit.match_key(key))
                    .map(|(_, name)| name)
            })
            .map(str::to_string)
    }

    /// The one name of the neighbourhood-name index near `atp` whose
    /// match key, without the word that `strip` drops, is `base`.
    /// `None` if no name fits, `Some(None)` if several do.
    fn neighbourhood_place(
        &self,
        atp: &Place,
        base: &str,
        strip: fn(&str) -> Option<&str>,
    ) -> Option<Option<String>> {
        let table = self.neighbourhoods.as_ref()?;
        let fits = |match_name: &str| {
            let k = match_key(match_name);
            strip(&k).unwrap_or(&k) == base
        };
        let mut names = table
            .near_cell(CellID(atp.s2_cell_id))
            .filter(|c| fits(c.match_name))
            .map(|c| c.name);
        unique_name(&mut names)
    }

    /// The one place node of the place-name index near `atp` whose
    /// match key, without the word that `strip` drops, is `base`:
    /// within about 2 km for villages and hamlets, 18 km for towns.
    /// `None` if no name fits, `Some(None)` if several do.
    fn place_node(
        &self,
        atp: &Place,
        base: &str,
        strip: fn(&str) -> Option<&str>,
    ) -> Option<Option<String>> {
        let table = self.places.as_ref()?;
        let cell = CellID(atp.s2_cell_id);
        let mut cells = Vec::new();
        for level in [PLACE_COARSE_LEVEL, PLACE_FINE_LEVEL] {
            let at = cell.parent(level);
            cells.extend(at.all_neighbors(level));
            cells.push(at);
        }
        cells.sort_unstable_by_key(|c| c.0);
        cells.dedup();
        // The index's `match_name` is folded already.
        let mut names = cells
            .iter()
            .flat_map(|c| table.in_cell(c.0))
            .filter(|c| strip(c.match_name).unwrap_or(c.match_name) == base)
            .map(|c| c.name);
        unique_name(&mut names)
    }

    /// The tag and OSM name of the microdistrict or quarter
    /// `microdistrict`, as written in a one-line address (`Микрорайон
    /// Коктем-2`, `мкр 12`), that `atp` lies in or near; see
    /// [microdistrict_key].
    ///
    /// First a street of that name nearby, as some mappers in
    /// Kazakhstan name the roads of a microdistrict after it: then
    /// `addr:street`. Then the areas of the admin-unit table that
    /// contain `atp`, such as `place=quarter` areas. Then the names of
    /// the neighbourhood-name index nearby, which has the `addr:place`
    /// of OSM's addresses, as most microdistricts are mapped by nothing
    /// else, and place nodes. There, names that say they are a
    /// microdistrict or quarter go first, and of the spellings that
    /// fit, such as `Самал 2-й микрорайон` and `микрорайон Самал-2`,
    /// the one in the most cells wins. Then `addr:place`, as OSM spells
    /// it.
    fn find_microdistrict(
        &self,
        atp: &Place,
        microdistrict: &str,
    ) -> Option<(&'static str, String)> {
        match self.find_street(atp, microdistrict) {
            Ok(name) => return Some(("addr:street", name.to_string())),
            Err(Lookup::Ambiguous) => return None,
            Err(_) => {}
        }
        let wanted = microdistrict_key(microdistrict)?;
        if let Some(admin) = &self.admin {
            let ll = s2::latlng::LatLng::from(CellID(atp.s2_cell_id));
            let mut stats = AdminLookupStats::default();
            let found = admin
                .units_at(ll.lat.deg(), ll.lng.deg(), &mut stats)
                .into_iter()
                .map(|unit| unit.name())
                .find(|name| same_microdistrict(&wanted, name, false));
            if let Some(name) = found {
                return Some(("addr:place", name.to_string()));
            }
        }
        let table = self.neighbourhoods.as_ref()?;
        for strict in [true, false] {
            let mut spellings: HashMap<&str, usize> = HashMap::new();
            for candidate in table.near_cell(CellID(atp.s2_cell_id)) {
                if same_microdistrict(&wanted, candidate.name, strict) {
                    *spellings.entry(candidate.name).or_default() += 1;
                }
            }
            if let Some((name, _)) = spellings
                .into_iter()
                .max_by(|(a, m), (b, n)| m.cmp(n).then_with(|| b.cmp(a)))
            {
                return Some(("addr:place", name.to_string()));
            }
        }
        None
    }

    /// The OSM name of the one street near `atp` that `street` names, or
    /// [Lookup::NoStreet] or [Lookup::Ambiguous]. If the street-name
    /// index has no street of that name nearby, the `addr:street` of
    /// OSM's addresses nearby, as for a road that OSM only knows by its
    /// `ref` (`US 70`) while addresses on it say `Highway 70 S`
    /// ([brawer/osmdiffs#1268](https://github.com/brawer/osmdiffs/issues/1268)).
    fn find_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        let Some(table) = &self.table else {
            return Err(Lookup::NoStreet);
        };
        // `BARBAROS CADDE Sİ`, a word broken by a space.
        let wanted = street_key(&mend_turkish_street(street));
        let cell = CellID(atp.s2_cell_id);
        let same = |name: &str| same_words(&wanted, &Self::key(name));
        match Self::find_in(table, cell, same, self.addr_streets.as_ref()) {
            Err(Lookup::NoStreet) => {}
            found => return found,
        }
        if let Some(addr_streets) = &self.addr_streets {
            match Self::find_in(addr_streets, cell, same, None) {
                Err(Lookup::NoStreet) => {}
                found => {
                    if found.is_ok() {
                        self.counts.addr_street.fetch_add(1, Ordering::Relaxed);
                    }
                    return found;
                }
            }
        }
        // Before the guesses of other countries, which may find several
        // streets where the Georgian rules find one.
        match self.find_georgian(atp, street) {
            Err(Lookup::NoStreet) => {}
            found => return found,
        }
        match self.find_highway(atp, street) {
            Err(Lookup::NoStreet) => {}
            found => return found,
        }
        match self.find_without_side(atp, &wanted) {
            Err(Lookup::NoStreet) => {}
            found => return found,
        }
        match self.find_french_order(atp, street) {
            Err(Lookup::NoStreet) => {}
            found => return found,
        }
        match self.find_without_particles(atp, street) {
            Err(Lookup::NoStreet) => {}
            found => return found,
        }
        match self.find_greek(atp, street) {
            Err(Lookup::NoStreet) => {}
            found => return found,
        }
        match self.find_portuguese(atp, street) {
            Err(Lookup::NoStreet) => {}
            found => return found,
        }
        // Not ambiguous, so that the later guesses still run.
        if let Ok(name) = self.find_romanian(atp, street, true) {
            self.counts
                .romanian_other_type
                .fetch_add(1, Ordering::Relaxed);
            return Ok(name);
        }
        // `Pikk` for `Pikk tn`: OSM Estonia names streets without `tn`
        // or `tänav`, but keeps `mnt`, `pst` and `tee`.
        if let Some(name) = without_estonian_street_type(street)
            && in_country(atp, "EE")
        {
            let found = self.find_street(atp, name);
            if found.is_ok() {
                self.counts.estonian_untyped.fetch_add(1, Ordering::Relaxed);
            }
            return found;
        }
        // `Industriveien` for `Industrivegen`, `Aslak Bolts gate` for
        // `Aslak Boltsgt.`.
        if in_sweden_or_norway(atp) {
            match self.find_scandinavian_street(atp, street) {
                Err(Lookup::NoStreet) => {}
                found => return found,
            }
        }
        // `Østergade` for `Oestergade`, `Gammel Køge Landevej` for `Gl.
        // Køgelandevej`.
        if in_country(atp, "DK") {
            match self.find_danish_street(atp, street) {
                Err(Lookup::NoStreet) => {}
                found => return found,
            }
        }
        match self.find_icelandic(atp, street) {
            Err(Lookup::NoStreet) => {}
            found => return found,
        }
        match self.find_latvian(atp, street) {
            Err(Lookup::NoStreet) => {}
            found => return found,
        }
        match self.find_israeli(atp, street) {
            Err(Lookup::NoStreet) => {}
            found => return found,
        }
        // `Петко Каравелов` for `ул. Петко Каравелов`: OSM Bulgaria
        // names streets without `ул.`, but keeps `бул.` and the like.
        if let Some(name) = without_bulgarian_street_type(street)
            && is_bulgaria(atp)
        {
            let found = self.find_street(atp, name);
            if found.is_ok() {
                self.counts
                    .bulgarian_untyped
                    .fetch_add(1, Ordering::Relaxed);
            }
            return found;
        }
        Err(Lookup::NoStreet)
    }

    /// The OSM name of the one street near `atp` in Iceland that
    /// `street` names in the dative case, as many Icelandic addresses
    /// do: `Kringlan` for `Kringlunni`, `Bjarkargata` for `Bjarkargötu`,
    /// `Sævarhöfði` for `Saevarhofda`; see [icelandic_dative]. First
    /// among the roads, then among OSM's addresses. See "Iceland" in
    /// `docs/notes/2026-12-11-address-formats.md`.
    fn find_icelandic(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if !in_iceland(atp) {
            return Err(Lookup::NoStreet);
        }
        let cell = CellID(atp.s2_cell_id);
        let same = |name: &str| icelandic_dative(street, name);
        for (table, addresses) in [
            (self.table.as_ref(), self.addr_streets.as_ref()),
            (self.addr_streets.as_ref(), None),
        ] {
            let Some(table) = table else { continue };
            match Self::find_in(table, cell, same, addresses) {
                Err(Lookup::NoStreet) => {}
                found => {
                    if found.is_ok() {
                        self.counts.icelandic_dative.fetch_add(1, Ordering::Relaxed);
                    }
                    return found;
                }
            }
        }
        Err(Lookup::NoStreet)
    }

    /// The OSM name of the one street near `atp` in Georgia that
    /// `street` names as Georgian addresses write names, by
    /// [same_georgian_street]: `შოთა რუსთაველის ქუჩა` for `რუსთაველის
    /// ქ.`, `ილია ჭავჭავაძის გამზირი` for `ი. ჭავჭავაძის გამზ.`,
    /// `Javakheti Street` for `Javakhetis Street`. First among the roads,
    /// then among OSM's addresses. See "Georgia" in
    /// `docs/notes/2026-12-11-address-formats.md`.
    fn find_georgian(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if !in_country(atp, "GE") {
            return Err(Lookup::NoStreet);
        }
        let cell = CellID(atp.s2_cell_id);
        let wanted = georgian_key(street);
        let same = |name: &str| same_georgian_street(&wanted, &georgian_key(name));
        // `Shota Rustaveli Avenue` and `Rustavelis Gamziri`, the names
        // of two ways of one avenue in Tbilisi.
        let alike = |a: &str, b: &str| {
            let (a, b) = (georgian_key(a), georgian_key(b));
            same_georgian_street(&a, &b) || same_georgian_street(&b, &a)
        };
        for (table, addresses) in [
            (self.table.as_ref(), self.addr_streets.as_ref()),
            (self.addr_streets.as_ref(), None),
        ] {
            let Some(table) = table else { continue };
            match Self::find_in_by(table, cell, same, alike, addresses) {
                Err(Lookup::NoStreet) => {}
                found => {
                    if found.is_ok() {
                        self.counts.georgian_street.fetch_add(1, Ordering::Relaxed);
                    }
                    return found;
                }
            }
        }
        Err(Lookup::NoStreet)
    }

    /// The OSM name of the one street near `atp` in Israel or Palestine
    /// that `street` names, as [israeli_street] folds the names: without
    /// street types, the article and vowel letters in Hebrew, and by
    /// the consonants in Latin letters, so that `רחוב הרצל` is `הרצל`,
    /// `שד' ירושלים` is `שדרות ירושלים` and `Sheinkin St` is the
    /// `name:en` `Shenkin`. The better fits are tried first (see
    /// [IsraeliFit]): the same words and street types, then the same
    /// words, then a name without the first name of the person, as
    /// `Jabotinsky` for `Zeev Jabotinsky`. First among the roads, then
    /// among OSM's addresses. See "Israel" in
    /// `docs/notes/2026-12-11-address-formats.md`.
    fn find_israeli(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if !in_israel(atp) {
            return Err(Lookup::NoStreet);
        }
        let Some(wanted) = israeli_street(street) else {
            return Err(Lookup::NoStreet);
        };
        let cell = CellID(atp.s2_cell_id);
        for least in [IsraeliFit::Same, IsraeliFit::Untyped, IsraeliFit::Shortened] {
            let same = |name: &str| {
                israeli_street(name)
                    .and_then(|osm| wanted.fit(&osm))
                    .is_some_and(|fit| fit >= least)
            };
            for (table, addresses) in [
                (self.table.as_ref(), self.addr_streets.as_ref()),
                (self.addr_streets.as_ref(), None),
            ] {
                let Some(table) = table else { continue };
                match Self::find_in(table, cell, same, addresses) {
                    Err(Lookup::NoStreet) => {}
                    found => {
                        if found.is_ok() {
                            self.counts.israeli_street.fetch_add(1, Ordering::Relaxed);
                        }
                        return found;
                    }
                }
            }
        }
        Err(Lookup::NoStreet)
    }

    /// The address of `atp` in Georgia from the first of the
    /// [georgian_streets] of `line` whose street is found: `რუსთაველის
    /// ქ.` and `28` of `ბათუმი, რუსთაველის ქ. 28`, `დიმიტრი გულიას
    /// ქუჩა` and `22` of `ქალაქი თბილისი, დიმიტრი გულიას ქუჩა, N 22`.
    /// `None` otherwise, with `used` left empty, so that the general
    /// rules still run.
    fn lookup_georgian<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        for (street, housenumber) in georgian_streets(line) {
            used.clear();
            let found = self.lookup_parts(atp, Parts::Street(street, housenumber), used);
            if matches!(found, Lookup::Found(_)) {
                self.counts.georgian_line.fetch_add(1, Ordering::Relaxed);
                return Some(found);
            }
        }
        used.clear();
        None
    }

    /// The OSM name of the one street near `atp` in Latvia that
    /// `street` names without its type, with an English type or with a
    /// first name shortened or left out, as [same_latvian_street]
    /// allows: `Maskavas iela` for `Maskavas`, `Stacijas iela` for
    /// `Stacijas Street`, `Krišjāņa Barona iela` for `Kr. Barona iela`.
    /// First among the roads, then among OSM's addresses, and only then
    /// with first names left out (`Krišjāņa Barona iela` for `Barona`).
    /// See "Latvia" in `docs/notes/2026-12-11-address-formats.md`.
    fn find_latvian(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if !in_latvia(atp) {
            return Err(Lookup::NoStreet);
        }
        let cell = CellID(atp.s2_cell_id);
        for (table, addresses, drop) in [
            (self.table.as_ref(), self.addr_streets.as_ref(), false),
            (self.addr_streets.as_ref(), None, false),
            (self.table.as_ref(), self.addr_streets.as_ref(), true),
            (self.addr_streets.as_ref(), None, true),
        ] {
            let Some(table) = table else { continue };
            let same = |name: &str| same_latvian_street(street, name, drop);
            match Self::find_in(table, cell, same, addresses) {
                Err(Lookup::NoStreet) => {}
                found => {
                    if found.is_ok() {
                        self.counts.latvian_street.fetch_add(1, Ordering::Relaxed);
                    }
                    return found;
                }
            }
        }
        Err(Lookup::NoStreet)
    }

    /// The OSM name of the one street near `atp` in Brazil or Portugal
    /// that `name` is, as the `addr:street` of a single OSM address in
    /// the single-address-street index, as [PortugueseName] compares
    /// names, but not with another type or a shortened name. For
    /// [Self::find_portuguese_name], after the roads and the streets of
    /// several addresses, and before its guesses.
    /// Single addresses give many things as their street, so both
    /// names need a street type and the same one: `Almancil`, a town,
    /// is no street, and `Estrada Nacional`, without its number, is no
    /// `Estrada Nacional 125`. And since single addresses spell
    /// streets in many ways, a name that several of them fit is no
    /// answer ([brawer/osmdiffs#1400](https://github.com/brawer/osmdiffs/issues/1400)).
    fn find_single_address_street(
        &self,
        atp: &Place,
        name: &PortugueseName,
    ) -> Result<&'a str, Lookup> {
        let Some(table) = &self.single_addr_streets else {
            return Err(Lookup::NoStreet);
        };
        if !name.has_type() || name.is_unnumbered_road() {
            return Err(Lookup::NoStreet);
        }
        let cell = CellID(atp.s2_cell_id);
        let key = name.key();
        let one = |_: &str, _: &str| false;
        let fits: [&dyn Fn(&PortugueseName) -> bool; 3] = [
            &|osm| name.same_particles(osm),
            &|osm| name.same(&key, osm),
            &|osm| name.alike(osm),
        ];
        for fit in fits {
            let same =
                |osm: &str| PortugueseName::new(osm).is_some_and(|osm| osm.has_type() && fit(&osm));
            match Self::find_in_by(table, cell, same, one, None) {
                Ok(found) => {
                    self.counts
                        .single_addr_street
                        .fetch_add(1, Ordering::Relaxed);
                    return Ok(found);
                }
                Err(Lookup::NoStreet) => {}
                Err(_) => break,
            }
        }
        Err(Lookup::NoStreet)
    }

    /// The address of `atp` in Colombia from `line`, as
    /// [split_colombian] splits it: the first split whose street is
    /// near `atp` under one of the names of [colombian_street_names].
    /// [Lookup::NoStreet] if the line splits but no street is found, so
    /// that the general rules don't take `Calle` for the street and the
    /// street's number for the house number; `None` if it doesn't
    /// split.
    fn lookup_colombian<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let splits = split_colombian(line);
        if splits.is_empty() {
            return None;
        }
        let mut result = Lookup::NoStreet;
        for split in &splits {
            for (k, name) in colombian_street_names(split).iter().enumerate() {
                match self.find_street(atp, name) {
                    Ok(found) => {
                        self.counts.colombian.fetch_add(1, Ordering::Relaxed);
                        if k > 0 {
                            self.counts
                                .colombian_other_name
                                .fetch_add(1, Ordering::Relaxed);
                        }
                        used.push(split.used);
                        let mut tags = vec![
                            (
                                "addr:housenumber".to_string(),
                                osm_housenumber(atp, &split.housenumber),
                            ),
                            ("addr:street".to_string(), found.to_string()),
                        ];
                        tags.sort();
                        return Some(Lookup::Found(tags));
                    }
                    Err(Lookup::Ambiguous) => result = Lookup::Ambiguous,
                    Err(_) => {}
                }
            }
        }
        self.counts
            .colombian_no_street
            .fetch_add(1, Ordering::Relaxed);
        Some(result)
    }

    /// The OSM name of the one street near `atp` in the US or Canada
    /// that `street` names with another type or direction, or without
    /// one: `South Walnut Street` for `S Walnut`, `Division Street` for
    /// `W Division St`, `12th Street North` for `N 12TH ST`; see
    /// [loose_key]. Since `Main Street` and `West Main Street` can both
    /// exist, only if just one street nearby fits. First among the
    /// roads, then among OSM's addresses. Only for a street with a
    /// house number, not for corners, other lookups or the cross
    /// streets of corners
    /// ([brawer/osmdiffs#1269](https://github.com/brawer/osmdiffs/issues/1269)).
    fn find_loose(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        let Some(wanted) = loose_key(street) else {
            return Err(Lookup::NoStreet);
        };
        let cell = CellID(atp.s2_cell_id);
        let ll = s2::latlng::LatLng::from(cell);
        if !country(ll.lng.deg(), ll.lat.deg()).is_some_and(|c| matches!(c.code(), "US" | "CA")) {
            return Err(Lookup::NoStreet);
        }
        // First with the same directions, as `12th Street North` for
        // `N 12TH ST`; then with one side lacking them, as long as no
        // other street of the name has other directions: `E Main St`
        // isn't `Main Street` if `West Main Street` is nearby too.
        let same_directions = |name: &str| {
            loose_key(name).is_some_and(|k| wanted.may_be(&k) && wanted.same_directions(&k))
        };
        let any_directions =
            |name: &str| loose_key(name).is_some_and(|k| wanted.may_be_elsewhere(&k));
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            let found = match Self::find_in(table, cell, same_directions, None) {
                Err(Lookup::NoStreet) => {
                    Self::find_in(table, cell, any_directions, None).and_then(|name| {
                        if loose_key(name).is_some_and(|k| wanted.may_be(&k)) {
                            Ok(name)
                        } else {
                            Err(Lookup::NoStreet)
                        }
                    })
                }
                found => found,
            };
            match found {
                Ok(name) => {
                    self.counts.loose.fetch_add(1, Ordering::Relaxed);
                    return Ok(name);
                }
                Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                Err(_) => {}
            }
        }
        result
    }

    /// The OSM name of the one street near `atp` in Canada that
    /// `street` names in the other word order, or with an English
    /// street type, as in Québec: `Rue Sherbrooke Ouest` for
    /// `Sherbrooke St W` or `Sherbrooke W`, `Boulevard Lemire` for
    /// `Lemire Blvd.`; see [same_french_street]. First among the
    /// roads, then among OSM's addresses
    /// ([brawer/osmdiffs#1273](https://github.com/brawer/osmdiffs/issues/1273)).
    fn find_french_order(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        let cell = CellID(atp.s2_cell_id);
        let ll = s2::latlng::LatLng::from(cell);
        if !country(ll.lng.deg(), ll.lat.deg()).is_some_and(|c| c.code() == "CA") {
            return Err(Lookup::NoStreet);
        }
        let same = |name: &str| same_french_street(street, name);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => {
                    self.counts.french_order.fetch_add(1, Ordering::Relaxed);
                    return Ok(name);
                }
                Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                Err(_) => {}
            }
        }
        result
    }

    /// The OSM name of the one street near `atp` that `street` names
    /// with initials or words cut short, as [same_shortened_street]
    /// allows: `Avenue P.V. Couturier` for `Avenue Paul
    /// Vaillant-Couturier`. First among the roads, then among OSM's
    /// addresses. Only if `street` has such words at all; in Czechia and
    /// Slovakia, [Self::find_czech_street] does this and more
    /// ([brawer/osmdiffs#1310](https://github.com/brawer/osmdiffs/issues/1310)).
    fn find_shortened_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        let written = name_words(street);
        if !has_shortened_words(&written) {
            return Err(Lookup::NoStreet);
        }
        let cell = CellID(atp.s2_cell_id);
        let same = |name: &str| same_shortened_street(&written, name);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => {
                    self.counts.shortened.fetch_add(1, Ordering::Relaxed);
                    return Ok(name);
                }
                Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                Err(_) => {}
            }
        }
        result
    }

    /// The OSM name of the one street near `atp` in Malaysia, Singapore,
    /// Brunei or Indonesia that `street` names with other titles or
    /// initials, or in the spelling before 1972, as [same_malay_street]
    /// allows: `Jalan Jenderal Ahmad Yani` for `JL. A. YANI`. Only if
    /// just one street nearby fits, or several spellings of one; first
    /// among the roads, then among OSM's addresses. Only once the usual
    /// matching and [Self::find_shortened_street] found none.
    fn find_malay_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if !in_malay_country(atp) {
            return Err(Lookup::NoStreet);
        }
        let cell = CellID(atp.s2_cell_id);
        let same = |name: &str| same_malay_street(street, name);
        // `Jalan KH Wahid Hasyim` and `Jalan Kyai Haji Wahid Hasyim`,
        // two spellings of one street nearby, are one.
        let alike = |a: &str, b: &str| same_malay_street(a, b) || same_malay_street(b, a);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in_by(table, cell, same, alike, None) {
                Ok(name) => {
                    self.counts.malay_street.fetch_add(1, Ordering::Relaxed);
                    return Ok(name);
                }
                Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                Err(_) => {}
            }
        }
        result
    }

    /// The OSM name of the one street near `atp` whose [compound_key]
    /// is that of `street`, which writes a compound name apart where
    /// OSM writes it together, or the other way round:
    /// `Kaiser-Ebersdorfer Straße` for `Kaiserebersdorferstrasse`,
    /// `Humboldtring` for `Humboldt Ring`. First among the roads, then
    /// among OSM's addresses. Only for a street with a house number,
    /// once nothing else fits.
    fn find_compound_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        let Some(wanted) = compound_key(street) else {
            return Err(Lookup::NoStreet);
        };
        let cell = CellID(atp.s2_cell_id);
        let same = |name: &str| compound_key(name).is_some_and(|key| key == wanted);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => {
                    self.counts.compound.fetch_add(1, Ordering::Relaxed);
                    return Ok(name);
                }
                Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                Err(_) => {}
            }
        }
        result
    }

    /// The OSM name of the one street near `atp` in the Netherlands,
    /// Belgium or Luxembourg that `street` names in another way, as
    /// [BeneluxKey] compares names: first the same name
    /// ([BeneluxKey::same]: `Burg. Keyzerweg` for `Burgemeester
    /// Keijzerweg`, `2e Nassaustraat` for `Tweede Nassaustraat`,
    /// `Colijnstraat` for `Burgemeester Colijnstraat`), then with a
    /// joining letter before the street type ([BeneluxKey::same_stem]:
    /// `Stationstraat` for `Stationsstraat`), then without a first name
    /// ([BeneluxKey::same_but_one]: `Dansaertlaan` for `Robert
    /// Dansaertlaan`). A Belgian OSM name in two languages
    /// (`Wezembeeklaan - Avenue de Wezembeek`) fits if either half
    /// does. Each step only
    /// if just one street nearby fits; first among the roads, then
    /// among OSM's addresses.
    /// The street nearby that `street` names in Ireland, where one
    /// leaves out an apostrophe that the other has, or puts `Upper`,
    /// `Lower` or `Middle` first where OSM Ireland puts it last:
    /// `Harolds Cross Road` for `Harold's Cross Road`, `William OBrien
    /// Street` for `William O'Brien Street`, `Lower Castle Street` for
    /// `Castle Street Lower`.
    fn find_irish_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if !street.chars().any(char::is_alphanumeric) {
            return Err(Lookup::NoStreet);
        }
        let quotes = ['\'', '’', '‘'];
        let unquoted = |s: &str| s.replace(quotes, "");
        // `Castle Street Lower` for `Lower Castle Street`.
        let turned = |s: &str| -> Option<String> {
            let (first, rest) = s.trim().split_once(char::is_whitespace)?;
            let side = match first.to_lowercase().trim_end_matches('.') {
                "upper" | "upr" => "Upper",
                "lower" | "lwr" => "Lower",
                "middle" => "Middle",
                _ => return None,
            };
            Some(format!("{} {side}", rest.trim()))
        };
        let written = unquoted(street);
        let wanted = street_key(&turned(&written).unwrap_or_else(|| written.clone()));
        let reordered = turned(&written).is_some();
        let same = |name: &str| {
            (reordered || name.contains(quotes) || street.contains(quotes))
                && same_words(&wanted, &street_key(&unquoted(name)))
        };
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, CellID(atp.s2_cell_id), same, None) {
                Ok(name) => {
                    self.counts.irish_respelled.fetch_add(1, Ordering::Relaxed);
                    return Ok(name);
                }
                Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                Err(_) => {}
            }
        }
        result
    }

    fn find_benelux_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        let Some(wanted) = BeneluxKey::new(street) else {
            return Err(Lookup::NoStreet);
        };
        let cell = CellID(atp.s2_cell_id);
        let fits: [&dyn Fn(&BeneluxKey) -> bool; 3] = [
            &|osm| wanted.same(osm),
            &|osm| wanted.same_stem(osm),
            &|osm| wanted.same_but_one(osm),
        ];
        let mut result = Err(Lookup::NoStreet);
        for fit in fits {
            let same = |name: &str| {
                bilingual_names(name).any(|n| BeneluxKey::new(n).is_some_and(|k| fit(&k)))
            };
            for table in [self.table.as_ref(), self.addr_streets.as_ref()]
                .into_iter()
                .flatten()
            {
                match Self::find_in(table, cell, same, None) {
                    Ok(name) => {
                        self.counts.benelux_street.fetch_add(1, Ordering::Relaxed);
                        return Ok(name);
                    }
                    Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                    Err(_) => {}
                }
            }
            if matches!(result, Err(Lookup::Ambiguous)) {
                return result;
            }
        }
        result
    }

    /// The OSM name of the one street near `atp` in Sweden or Norway
    /// that `street` spells another way, by [same_scandinavian_street]:
    /// `Industriveien` for `Industrivegen`, `Torvgata` for `Torvgaten`,
    /// `Aslak Bolts gate` for `Aslak Boltsgt.`, `Kjøpmannsgata` for
    /// `Kjoepmannsgata`. First among the roads, then among OSM's
    /// addresses. If several streets nearby fit, as `Industriveien`
    /// and `Industrivegen` may, none is taken.
    fn find_scandinavian_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if scandinavian_street_key(street, true).is_none() {
            return Err(Lookup::NoStreet);
        }
        let cell = CellID(atp.s2_cell_id);
        let same = |name: &str| same_scandinavian_street(street, name);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => {
                    self.counts
                        .scandinavian_spelling
                        .fetch_add(1, Ordering::Relaxed);
                    return Ok(name);
                }
                Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                Err(_) => {}
            }
        }
        result
    }

    /// The OSM name of the one street near `atp` in Denmark that
    /// `street` spells another way, by [same_danish_street]:
    /// `Østergade` for `Oestergade`, `Faaborgvej` for `Fåborgvej`,
    /// `Frederikssundsvej` for `Frederikssundvej`, `Nørre Viumvej` for
    /// `Nr. Viumvej`. First among the roads, then among OSM's
    /// addresses. If several streets nearby fit, none is taken.
    fn find_danish_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if danish_street_keys(street, true).is_empty() {
            return Err(Lookup::NoStreet);
        }
        let cell = CellID(atp.s2_cell_id);
        let same = |name: &str| same_danish_street(street, name);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => {
                    self.counts.danish_spelling.fetch_add(1, Ordering::Relaxed);
                    return Ok(name);
                }
                Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                Err(_) => {}
            }
        }
        result
    }

    /// The OSM name of the one street near `atp` in Czechia or Slovakia
    /// that `street` names with or without `ul.`, `ulica` or a title,
    /// or with initials for first names; see [same_czech_street]. First
    /// among the roads, then among OSM's addresses.
    fn find_czech_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        let cell = CellID(atp.s2_cell_id);
        let same = |name: &str| same_czech_street(street, name);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => {
                    self.counts.czech_street.fetch_add(1, Ordering::Relaxed);
                    return Ok(name);
                }
                Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                Err(_) => {}
            }
        }
        result
    }

    /// The OSM name of the one street near `atp` in Hungary that
    /// `street` may be as [same_hungarian_street] allows: with `utca`,
    /// `út` or `útja` for one another, without a type, or with first
    /// names shortened or left out. First among the roads, then among
    /// OSM's addresses.
    /// A name with all its words comes first: `Tartsay Vilmos` is
    /// `Tartsay Vilmos utca` rather than `Tartsay lakótelep`.
    fn find_hungarian_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        let cell = CellID(atp.s2_cell_id);
        let mut result = Err(Lookup::NoStreet);
        for extra in [0, HUNGARIAN_EXTRA_WORDS] {
            let same = |name: &str| same_hungarian_street(street, name, extra);
            for table in [self.table.as_ref(), self.addr_streets.as_ref()]
                .into_iter()
                .flatten()
            {
                match Self::find_in(table, cell, same, None) {
                    Ok(name) => {
                        self.counts.hungarian_street.fetch_add(1, Ordering::Relaxed);
                        return Ok(name);
                    }
                    Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                    Err(_) => {}
                }
            }
            if matches!(result, Err(Lookup::Ambiguous)) {
                return result;
            }
        }
        result
    }

    /// The OSM name of the one street near `atp` in Hungary with the
    /// words of `street` and its very type, as [same_hungarian_type]
    /// tells: `Petőfi utca` for `Petőfi u.`, where the usual matching
    /// also takes OSM's `Petőfi út` nearby. First among the roads,
    /// then among OSM's addresses.
    fn find_hungarian_type(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        let cell = CellID(atp.s2_cell_id);
        let same = |name: &str| same_hungarian_type(street, name);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => {
                    self.counts.hungarian_type.fetch_add(1, Ordering::Relaxed);
                    return Ok(name);
                }
                Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                Err(_) => {}
            }
        }
        result
    }

    /// The OSM name of the one street near `atp` in Poland that
    /// `street` names with or without a street type, titles or first
    /// names, or with words cut short; see [same_polish_street]. Since
    /// `Sienkiewicza` may stand for `Henryka Sienkiewicza` or another
    /// street of that surname, only if just one street nearby fits.
    /// First among the roads, then among OSM's addresses.
    fn find_polish_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        // `Mrągowo` of `Os. Nikutowo b/n, Mrągowo 11-700` is the town,
        // not `Tor "MSM" Mrągowo`.
        let city = atp.tags.iter().find(|(k, _)| k == "addr:city");
        if city.is_some_and(|(_, city)| match_key(city) == match_key(street)) {
            return Err(Lookup::NoStreet);
        }
        let cell = CellID(atp.s2_cell_id);
        let same = |name: &str| same_polish_street(street, name);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => {
                    self.counts.polish_street.fetch_add(1, Ordering::Relaxed);
                    return Ok(name);
                }
                Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                Err(_) => {}
            }
        }
        result
    }

    /// The OSM name of the one street near `atp` in France that
    /// `street` names once the articles and prepositions after the
    /// type are left out on both sides, as addresses leave them out or
    /// add them: `Boulevard de Magenta` for `Boulevard Magenta`, `Rue La
    /// Boétie` for `RUE DE LA BOETIE`; see [without_particles]. First
    /// among the roads, then among OSM's addresses.
    fn find_without_particles(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if !is_france(atp) {
            return Err(Lookup::NoStreet);
        }
        let wanted = street_key(&without_particles(street).unwrap_or_else(|| street.to_string()));
        let same = |name: &str| {
            without_particles(name).is_some_and(|n| same_words(&wanted, &street_key(&n)))
                || same_words(&wanted, &Self::key(name))
        };
        let cell = CellID(atp.s2_cell_id);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => {
                    self.counts.french_particles.fetch_add(1, Ordering::Relaxed);
                    return Ok(name);
                }
                Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                Err(_) => {}
            }
        }
        result
    }

    /// The OSM name of the one street near `atp` in Greece that
    /// `street` names in another way, as AllThePlaces writes Greek
    /// addresses: with or without `Λεωφόρος` (`Λεωφ. Κηφισίας` for
    /// `Κηφισίας`), in another case (`Εγνατίας` for `Εγνατία`), with
    /// a first name as an initial or left out (`Μ. Καραολή` for
    /// `Μιχαήλ Καραολή`), or in Latin letters (`OMIROU` for `Ομήρου`);
    /// see [same_greek_street]. The names that fit must all be one
    /// street, as `Λεωφόρος Κηφισίας` and `Κηφισίας` are; then the
    /// spelling of OSM's addresses nearby wins, as in [Self::find_in].
    /// First among the roads, then among OSM's addresses. See "Greece"
    /// in `docs/notes/2026-12-11-address-formats.md`.
    fn find_greek(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if !greek_rules(atp) {
            return Err(Lookup::NoStreet);
        }
        let Some(wanted) = greek_key(street) else {
            return Err(Lookup::NoStreet);
        };
        let cell = CellID(atp.s2_cell_id);
        let alike = |a: &str, b: &str| match (greek_key(a), greek_key(b)) {
            (Some(a), Some(b)) => same_greek_street(&a, &b),
            _ => false,
        };
        // First the names with as many words, so that `Ακτής Μιαούλη`
        // is `Ακτή Μιαούλη` and not `Μιαούλη`; then those with words
        // left out on one side.
        let strict = |name: &str| greek_key(name).is_some_and(|k| same_greek_street(&wanted, &k));
        let within = |name: &str| greek_key(name).is_some_and(|k| greek_street_within(&wanted, &k));
        let tiers: [&dyn Fn(&str) -> bool; 2] = [&strict, &within];
        for same in tiers {
            let mut result = Err(Lookup::NoStreet);
            for (table, addresses) in [
                (self.table.as_ref(), self.addr_streets.as_ref()),
                (self.addr_streets.as_ref(), None),
            ] {
                let Some(table) = table else { continue };
                match Self::find_in_by(table, cell, same, alike, addresses) {
                    Ok(name) => {
                        self.counts.greek.fetch_add(1, Ordering::Relaxed);
                        return Ok(name);
                    }
                    Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                    Err(_) => {}
                }
            }
            if result.is_err() && !matches!(result, Err(Lookup::NoStreet)) {
                return result;
            }
        }
        Err(Lookup::NoStreet)
    }

    /// The OSM name of the one road near `atp` in Greece that `road`, a
    /// road between towns as an address on a road and kilometre names
    /// it, is: `ΕΟ Καρδίτσας - Αθηνών` for `Εθνική Οδός Καρδίτσας -
    /// Αθήνας`, `ΑΘΗΝΩΝ-ΘΕΣΣΑΛΟΝΙΚΗΣ` for `Αθήνα - Θεσσαλονίκη -
    /// Εύζωνοι`, `Π.Ε.Ο. Κορίνθου - Πατρών` for `Παλαιά Εθνική Οδός
    /// Πατρών - Κορίνθου`; see [greek_road_key]. As in
    /// [Self::find_greek], first the names with the same towns, then
    /// those with more; first among the roads, then among OSM's
    /// addresses.
    fn find_greek_road(&self, atp: &Place, road: &str) -> Result<&'a str, Lookup> {
        if !greek_rules(atp) {
            return Err(Lookup::NoStreet);
        }
        let Some(wanted) = greek_road_key(road) else {
            return Err(Lookup::NoStreet);
        };
        let cell = CellID(atp.s2_cell_id);
        let alike = |a: &str, b: &str| match (greek_road_key(a), greek_road_key(b)) {
            (Some(a), Some(b)) => same_greek_road(&a, &b),
            _ => false,
        };
        let strict =
            |name: &str| greek_road_key(name).is_some_and(|k| same_greek_road(&wanted, &k));
        let within =
            |name: &str| greek_road_key(name).is_some_and(|k| greek_road_within(&wanted, &k));
        let tiers: [&dyn Fn(&str) -> bool; 2] = [&strict, &within];
        for same in tiers {
            let mut result = Err(Lookup::NoStreet);
            for (table, addresses) in [
                (self.table.as_ref(), self.addr_streets.as_ref()),
                (self.addr_streets.as_ref(), None),
            ] {
                let Some(table) = table else { continue };
                match Self::find_in_by(table, cell, same, alike, addresses) {
                    Ok(name) => {
                        self.counts.greek_road.fetch_add(1, Ordering::Relaxed);
                        return Ok(name);
                    }
                    Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                    Err(_) => {}
                }
            }
            if result.is_err() && !matches!(result, Err(Lookup::NoStreet)) {
                return result;
            }
        }
        Err(Lookup::NoStreet)
    }

    /// The OSM name of the one street near `atp` in Brazil or Portugal
    /// that `street` names in another way, as [PortugueseName] compares
    /// them: without prepositions (`R IGREJA` for `Rua da Igreja`),
    /// without a title or in an old spelling (`Regis Bitencourt`), or,
    /// in Brazil, with its type twice (`Rua R BELO HORIZONTE`). First
    /// among the roads, then among OSM's addresses. See "Brazil and
    /// Portugal" in `docs/notes/2026-12-11-address-formats.md`.
    fn find_portuguese(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        let brazil = in_country(atp, "BR");
        if !brazil && !in_country(atp, "PT") {
            return Err(Lookup::NoStreet);
        }
        let written = PortugueseName::new(street).filter(PortugueseName::has_type);
        let repeated = PortugueseName::with_repeated_type(street).filter(|_| brazil);
        for name in [written, repeated].into_iter().flatten() {
            match self.find_portuguese_name(atp, &name) {
                Err(Lookup::NoStreet) => {}
                found => {
                    if found.is_ok() {
                        self.counts.portuguese.fetch_add(1, Ordering::Relaxed);
                    }
                    return found;
                }
            }
        }
        Err(Lookup::NoStreet)
    }

    /// The one street near `atp` that `name` is: first with the same
    /// prepositions, then without them, then also but for titles and
    /// spelling.
    fn find_portuguese_name(&self, atp: &Place, name: &PortugueseName) -> Result<&'a str, Lookup> {
        let cell = CellID(atp.s2_cell_id);
        let key = name.key();
        // Of the streets that fit, `Rua Amazonas` and `Avenida
        // Amazonas` are two, for a `name` without a type.
        let one = |a: &str, b: &str| match (PortugueseName::new(a), PortugueseName::new(b)) {
            (Some(a), Some(b)) => a.has_type() && a.alike(&b),
            _ => false,
        };
        // The last two only if no other street nearby fits, as `one`
        // makes sure: `Rua Agenor Caldas` for `Avenida Agenor Caldas`,
        // `AV ALCEBIADES SABINO` for `Avenida Alcebíades Sabino dos
        // Santos` ([brawer/osmdiffs#1400](https://github.com/brawer/osmdiffs/issues/1400)).
        let fits: [&dyn Fn(&PortugueseName) -> bool; 5] = [
            &|osm| name.same_particles(osm),
            &|osm| name.same(&key, osm),
            &|osm| name.alike(osm),
            &|osm| name.other_type(osm),
            &|osm| name.shortened(osm),
        ];
        // For each way, the roads and then the streets of OSM's
        // addresses. Before the last two ways, which only guess, the
        // streets of single addresses, and in those two, a name that
        // several streets fit is no answer.
        let tables = [self.table.as_ref(), self.addr_streets.as_ref()];
        for (i, fit) in fits.into_iter().enumerate() {
            if i == 3
                && let Ok(found) = self.find_single_address_street(atp, name)
            {
                return Ok(found);
            }
            let same = |osm: &str| PortugueseName::new(osm).is_some_and(|osm| fit(&osm));
            for table in tables.into_iter().flatten() {
                match Self::find_in_by(table, cell, same, one, self.addr_streets.as_ref()) {
                    Err(Lookup::NoStreet) => {}
                    Err(Lookup::Ambiguous) if i >= 3 => {}
                    found => {
                        let counter = match i {
                            3 => Some(&self.counts.portuguese_other_type),
                            4 => Some(&self.counts.portuguese_shortened),
                            _ => None,
                        };
                        if found.is_ok()
                            && let Some(counter) = counter
                        {
                            counter.fetch_add(1, Ordering::Relaxed);
                        }
                        return found;
                    }
                }
            }
        }
        Err(Lookup::NoStreet)
    }

    /// For a line in Brazil or Portugal whose house number in `tags`
    /// may end the street's name instead, as in `Rua de Infantaria 16,
    /// 106`: the OSM street with the number (`Rua de Infantaria 16`),
    /// the number after it as written (`106`), and the part of `line`
    /// from the street's start to that number. `None` if no number
    /// follows, or no street nearby has that name.
    fn street_with_number<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        tags: &[(String, String)],
        used: &[&'p str],
    ) -> Option<(&'a str, &'p str, &'p str)> {
        let (_, value) = tags.iter().find(|(k, _)| k == "addr:housenumber")?;
        let written = *used.iter().find(|u| **u == value.as_str())?;
        let (number, after) = number_after_street_number(line, written)?;
        let base = line.as_ptr() as usize;
        let at = written.as_ptr() as usize - base;
        // The street, right before the number.
        let street = used.iter().find(|u| {
            let end = (u.as_ptr() as usize).wrapping_sub(base) + u.len();
            end <= at
                && line
                    .get(end..at)
                    .is_some_and(|gap| gap.chars().all(|c| c.is_whitespace() || c == ','))
        })?;
        let start = street.as_ptr() as usize - base;
        let with_number = &line[start..at + written.len()];
        let name = self
            .find_street(atp, with_number)
            .ok()
            .filter(|name| name.ends_with(|c: char| c.is_ascii_digit()))?;
        let end = after.as_ptr() as usize - base + after.len();
        Some((name, number, &line[start..end]))
    }

    /// The address of `atp` in Brazil or Portugal from a line that the
    /// general rules don't split, or split into no street that OSM has,
    /// as [split_portuguese] splits it: with text after the number, or
    /// without a number. In Brazil, the street may lack its type
    /// (`MARIZA DE SOUZA MENDES 31`), if there is a house number and
    /// just one street of that name nearby. `None` if no street is
    /// found, with `used` left empty.
    fn lookup_portuguese_rest<'p>(
        &self,
        atp: &Place,
        line: Option<&'p str>,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let line = line?;
        let brazil = in_country(atp, "BR");
        if !brazil && !in_country(atp, "PT") {
            return None;
        }
        // `EN 18, 19, COXERRO`, `ESTRADA NACIONAL 124, N 77`: a road by
        // its number, as OSM Portugal has it in `ref` (`EN 18`).
        if !brazil
            && let Some((road, osm_ref, number)) = portuguese_numbered_road(line)
            && let Ok(street) = self
                .find_street(atp, &osm_ref)
                .or_else(|_| self.find_street(atp, road))
        {
            self.counts.portuguese_road.fetch_add(1, Ordering::Relaxed);
            used.extend([road, number]);
            return Some(Lookup::Found(vec![
                ("addr:housenumber".to_string(), osm_housenumber(atp, number)),
                ("addr:street".to_string(), street.to_string()),
            ]));
        }
        if let Some(found) = self.lookup_portuguese_line(atp, line, brazil, used) {
            return Some(found);
        }
        // `MAR SHOPPING MATOSINHOS, AV DR OSCAR LOPES LOJA 1034`, `Galp
        // Av. da Índia, 12`: a shop, mall or petrol station before the
        // street, in Portugal. The text before stays unparsed.
        if brazil {
            return None;
        }
        for rest in later_streets(line) {
            if let Some(found) = self.lookup_portuguese_line(atp, rest, false, used) {
                self.counts
                    .portuguese_after_name
                    .fetch_add(1, Ordering::Relaxed);
                return Some(found);
            }
        }
        None
    }

    /// The address of `atp` in India from the first street of `line`,
    /// by [indian_streets], that OSM has nearby, with its house number
    /// if the line gives one. A street written `16th Main` or `2nd
    /// Cross` is also looked for as `16th Main Road`. `None` outside
    /// India, or if no street is found, with `used` left empty.
    fn lookup_indian_rest<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        if !in_country(atp, "IN") {
            return None;
        }
        for candidate in indian_streets(line) {
            let found = self.find_street(atp, candidate.street).or_else(|err| {
                if candidate.needs_road {
                    self.find_street(atp, &format!("{} Road", candidate.street))
                } else {
                    Err(err)
                }
            });
            let Ok(street) = found else {
                continue;
            };
            self.counts.indian_rest.fetch_add(1, Ordering::Relaxed);
            used.push(candidate.street);
            let mut tags = Vec::new();
            if let Some(housenumber) = candidate.housenumber {
                self.counts
                    .indian_housenumber
                    .fetch_add(1, Ordering::Relaxed);
                used.push(housenumber);
                tags.push((
                    "addr:housenumber".to_string(),
                    osm_housenumber(atp, housenumber),
                ));
            }
            tags.push(("addr:street".to_string(), street.to_string()));
            return Some(Lookup::Found(tags));
        }
        // `C-6, Lohia Nagar`, `Village Kuthipara, Post Office Bagula`:
        // no street, but a locality, as `addr:suburb`, or a village, as
        // `addr:place`, without a house number.
        for part in indian_localities(line) {
            if let Some((key, name)) = self.find_indian_locality(atp, part) {
                let counter = if key == "addr:place" {
                    &self.counts.indian_place
                } else {
                    &self.counts.indian_suburb
                };
                counter.fetch_add(1, Ordering::Relaxed);
                used.push(part);
                return Some(Lookup::Found(vec![(key.to_string(), name)]));
            }
        }
        None
    }

    /// The key and OSM name of the locality or village `written` that
    /// `atp` in India lies in or near, for [indian_localities]: as
    /// `addr:suburb`, the one name that fits in the neighbourhood-name
    /// index nearby, which has OSM's suburbs, quarters and
    /// neighbourhoods; or else as `addr:place`, the one village or
    /// hamlet of the place-name index within about 2 km. `None` if none
    /// or several fit, or if a town or city of that name lies within
    /// about 18 km, since that is `addr:city`, or if ATP gives it as
    /// `addr:city`.
    fn find_indian_locality(&self, atp: &Place, written: &str) -> Option<(&'static str, String)> {
        let key = match_key(written);
        if key.is_empty() {
            return None;
        }
        let atp_city = atp
            .tags
            .iter()
            .any(|(k, v)| k == "addr:city" && match_key(v) == key);
        if atp_city || self.place_at_level(atp, &key, PLACE_COARSE_LEVEL).is_some() {
            return None;
        }
        match self.neighbourhood_place(atp, &key, |_| None) {
            Some(found) => found.map(|name| ("addr:suburb", name)),
            None => self
                .place_at_level(atp, &key, PLACE_FINE_LEVEL)?
                .map(|name| ("addr:place", name)),
        }
    }

    /// Like [Self::place_node], but only among the places that the
    /// place-name index keeps at `level`: towns and cities at
    /// [PLACE_COARSE_LEVEL], villages, hamlets and suburbs at
    /// [PLACE_FINE_LEVEL]. `None` if no name fits, `Some(None)` if
    /// several do.
    fn place_at_level(&self, atp: &Place, key: &str, level: u64) -> Option<Option<String>> {
        let table = self.places.as_ref()?;
        let at = CellID(atp.s2_cell_id).parent(level);
        let mut cells = at.all_neighbors(level);
        cells.push(at);
        cells.sort_unstable_by_key(|c| c.0);
        cells.dedup();
        let mut names = cells
            .iter()
            .flat_map(|c| table.in_cell(c.0))
            .filter(|c| c.match_name == key)
            .map(|c| c.name);
        unique_name(&mut names)
    }

    /// The address of `atp` from `line` as [split_portuguese] splits
    /// it, for [Self::lookup_portuguese_rest]. Without a street type,
    /// only in Brazil. `None` if no street is found, with `used` left
    /// empty.
    fn lookup_portuguese_line<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        brazil: bool,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        // `JULIA KUBITSCHEK S/N`
        let no_number = split_no_number(line).map(|n| n.street);
        let split = match no_number {
            Some(street) => PortugueseLine {
                street,
                housenumber: None,
            },
            None => split_portuguese(line)?,
        };
        let name = PortugueseName::new(split.street)?;
        let street = if name.has_type() {
            self.find_street(atp, split.street).ok()?
        } else {
            if !brazil || (split.housenumber.is_none() && no_number.is_none()) {
                return None;
            }
            let street = self.find_portuguese_name(atp, &name).ok()?;
            self.counts
                .portuguese_untyped
                .fetch_add(1, Ordering::Relaxed);
            street
        };
        self.counts.portuguese_rest.fetch_add(1, Ordering::Relaxed);
        used.push(split.street);
        let mut tags = Vec::new();
        if let Some(housenumber) = split.housenumber {
            used.push(housenumber);
            tags.push((
                "addr:housenumber".to_string(),
                osm_housenumber(atp, housenumber),
            ));
        }
        tags.push(("addr:street".to_string(), street.to_string()));
        if no_number.is_some() {
            tags.push(("nohousenumber".to_string(), "yes".to_string()));
        }
        Some(Lookup::Found(tags))
    }

    /// The OSM name of the one street near `atp` in Romania that
    /// `street` names with another street type, two types or none:
    /// `Bulevardul Tudor Vladimirescu` for `Str. Tudor Vladimirescu`,
    /// `Calea lui Traian` for `Str. Calea lui Traian`, `Strada Aurel
    /// Vlaicu` for `Aurel Vlaicu`. Of the streets nearby whose name but
    /// for its type is the same ([romanian_street_core]), two with
    /// different types are two streets, and then there is no answer.
    /// First among the roads, then among OSM's addresses. If `typed`,
    /// only streets with a type in OSM: `I. C. BRATIANU`, as some
    /// addresses spell it, should not stand in for `Bulevardul Ion C.
    /// Bratianu`, which [Self::find_shortened_street] finds. A name
    /// with two types (`Str. Calea lui Traian`) only fits a street of
    /// the second. A street of the type as written comes first.
    fn find_romanian(&self, atp: &Place, street: &str, typed: bool) -> Result<&'a str, Lookup> {
        if !in_country(atp, "RO") {
            return Err(Lookup::NoStreet);
        }
        let Some(core) = romanian_street_core(street) else {
            return Err(Lookup::NoStreet);
        };
        // `Str. Drumul Fermei` is a `Drumul`: with two types, the
        // first says what the second does.
        let types = romanian_street_types(street);
        let inner = (types.len() > 1).then(|| types[types.len() - 1]);
        let cell = CellID(atp.s2_cell_id);
        let alike = |a: &str, b: &str| {
            romanian_street_type(a) == romanian_street_type(b)
                && romanian_street_core(a) == romanian_street_core(b)
        };
        // First a street of the type as written (`Bulevardul Unirii`
        // for `Bd-ul Unirii`, though `Strada Unirii` is nearby too),
        // then of any.
        let written = types.last().copied();
        let tables = [self.table.as_ref(), self.addr_streets.as_ref()];
        for as_written in [true, false] {
            if as_written && written.is_none() {
                continue;
            }
            let same = |osm: &str| {
                let kind = romanian_street_type(osm);
                (!typed || kind.is_some())
                    && (inner.is_none() || kind == inner)
                    && (!as_written || kind == written)
                    && romanian_street_core(osm).is_some_and(|c| c == core)
            };
            for table in tables.into_iter().flatten() {
                match Self::find_in_by(table, cell, same, alike, self.addr_streets.as_ref()) {
                    Err(Lookup::NoStreet) => {}
                    found => return found,
                }
            }
        }
        Err(Lookup::NoStreet)
    }

    /// The OSM name of the one street near `atp` in Romania that
    /// `street` names, as the `addr:street` of a single OSM address in
    /// the single-address-street index, with the same name but for its
    /// types ([romanian_street_core]), and the type of `street`, or
    /// its second: `Strada Kossuth Lajos` for `Str. Kossuth Lajos`,
    /// `Drumul Fermei` for `Str. Drumul Fermei`, but not `Strada
    /// Principală` for `Principala`. As for
    /// [Self::find_single_address_street], a name that several of them
    /// fit is no answer.
    fn find_romanian_single_address(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        let Some(table) = &self.single_addr_streets else {
            return Err(Lookup::NoStreet);
        };
        let types = romanian_street_types(street);
        let Some(core) = romanian_street_core(street).filter(|_| !types.is_empty()) else {
            return Err(Lookup::NoStreet);
        };
        let kind = types.last().copied();
        let same = |osm: &str| {
            romanian_street_type(osm) == kind
                && romanian_street_core(osm).is_some_and(|c| c == core)
        };
        let one = |_: &str, _: &str| false;
        let found = Self::find_in_by(table, CellID(atp.s2_cell_id), same, one, None);
        if found.is_ok() {
            self.counts
                .single_addr_street
                .fetch_add(1, Ordering::Relaxed);
        }
        found
    }

    /// The address of `atp` in Iran from the Persian `line`, as
    /// [iranian_address] takes it apart: the street the place is on, as
    /// OSM names it nearby, with the house number after `پلاک` if any.
    /// `None` if no street is found, with `used` left empty.
    fn lookup_iranian<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        if !has_arabic(line) {
            return None;
        }
        let address = iranian_address(line)?;
        let street = self.find_iranian_street(atp, &address.street).ok()?;
        self.counts.iranian_street.fetch_add(1, Ordering::Relaxed);
        used.push(address.text);
        let mut tags = Vec::new();
        if let Some(housenumber) = address.housenumber {
            self.counts
                .iranian_housenumber
                .fetch_add(1, Ordering::Relaxed);
            used.push(housenumber);
            let ascii: String = housenumber
                .chars()
                .filter_map(crate::matchers::address::persian_fold_char)
                .collect();
            tags.push(("addr:housenumber".to_string(), osm_housenumber(atp, &ascii)));
        }
        tags.push(("addr:street".to_string(), street.to_string()));
        Some(Lookup::Found(tags))
    }

    /// The OSM street nearby that is the Persian `street`: as
    /// [Self::find_street] finds it, or else the one closest by
    /// [iranian_street_distance] among the streets and the
    /// `addr:street`s nearby, if no other is as close.
    fn find_iranian_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        match self.find_street(atp, street) {
            Err(Lookup::NoStreet) => {}
            found => return found,
        }
        let wanted = match_key(street);
        let cell = CellID(atp.s2_cell_id);
        // The closest distance, and the names at it, with their keys.
        let mut best: Option<(u8, Vec<(&'a str, &'a str)>)> = None;
        let tables = [self.table.as_ref(), self.addr_streets.as_ref()];
        for table in tables.into_iter().flatten() {
            for candidate in table.near_cell(cell) {
                let Some(d) = iranian_street_distance(&wanted, candidate.match_name) else {
                    continue;
                };
                match &mut best {
                    Some((b, _)) if d > *b => {}
                    Some((b, names)) if d == *b => {
                        if !names.iter().any(|(n, _)| *n == candidate.name) {
                            names.push((candidate.name, candidate.match_name));
                        }
                    }
                    _ => best = Some((d, vec![(candidate.name, candidate.match_name)])),
                }
            }
            // A street wins over the `addr:street`s.
            if best.is_some() {
                break;
            }
        }
        let Some((_, names)) = best else {
            return Err(Lookup::NoStreet);
        };
        let (first, first_key) = names[0];
        if names.iter().all(|(_, k)| *k == first_key) {
            self.counts.iranian_loose.fetch_add(1, Ordering::Relaxed);
            Ok(first)
        } else {
            Err(Lookup::Ambiguous)
        }
    }

    /// The address of `atp` in Romania from `line`, as [split_romanian]
    /// splits it: the first of its streets that OSM has nearby, with
    /// the house number after it, or with `nohousenumber=yes` after
    /// `FN`; or else a village whose name OSM's addresses nearby give as
    /// `addr:place`, with the number after it (`Sat Sânzieni,
    /// nr.637`). A street without a type only with a house number.
    /// `None` if nothing is found, with `used` left empty.
    fn lookup_romanian<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let city = atp
            .tags
            .iter()
            .find(|(k, _)| k == "addr:city")
            .map(|(_, v)| match_key(v));
        for split in split_romanian(line) {
            // `Joseni, 32`: the town, as Ship & Go starts its lines, and
            // no street.
            if !split.typed
                && let (Some(street), Some(city)) = (split.street, &city)
                && match_key(street) == *city
            {
                continue;
            }
            let number = |tags: &mut Vec<(String, String)>, used: &mut Vec<&'p str>| {
                if let Some(housenumber) = split.housenumber {
                    used.push(housenumber);
                    tags.push((
                        "addr:housenumber".to_string(),
                        osm_housenumber(atp, &romanian_house_number(housenumber)),
                    ));
                }
                if let Some(none) = split.no_number {
                    used.push(none);
                    tags.push(("nohousenumber".to_string(), "yes".to_string()));
                }
            };
            let Some(street) = split.street else {
                let Some(village) = split.village else {
                    continue;
                };
                let Some(place) = self.find_addr_place(atp, village) else {
                    continue;
                };
                self.counts.romanian.fetch_add(1, Ordering::Relaxed);
                self.counts.romanian_village.fetch_add(1, Ordering::Relaxed);
                let mut tags = Vec::new();
                used.push(village);
                number(&mut tags, used);
                tags.push(("addr:place".to_string(), place));
                tags.sort();
                return Some(Lookup::Found(tags));
            };
            let found = self.find_street(atp, street);
            // `Strada A.I.Cuza` for `Strada Alexandru Ioan Cuza`, as the
            // general rules would guess it.
            let found = match found {
                Err(Lookup::NoStreet) => self.find_shortened_street(atp, street),
                found => found,
            };
            // `Str. Constructorului` for `Constructorului`, a street
            // without a type in OSM.
            let found = match found {
                Err(Lookup::NoStreet) => self.find_romanian(atp, street, false),
                found => found,
            };
            // `Str. Kossuth Lajos`, a street that OSM has only as the
            // `addr:street` of one address nearby.
            let found = match found {
                Err(Lookup::NoStreet) if split.typed => {
                    self.find_romanian_single_address(atp, street)
                }
                found => found,
            };
            let Ok(name) = found else {
                continue;
            };
            self.counts.romanian.fetch_add(1, Ordering::Relaxed);
            if !split.typed {
                self.counts.romanian_untyped.fetch_add(1, Ordering::Relaxed);
            }
            let mut tags = Vec::new();
            used.push(street);
            number(&mut tags, used);
            tags.push(("addr:street".to_string(), name.to_string()));
            tags.sort();
            return Some(Lookup::Found(tags));
        }
        None
    }

    /// The OSM name of the one street near `atp` in the US or Canada
    /// that `wanted` names but for a direction after the street type,
    /// which one of them leaves out: Tulsa writes the side of town
    /// there (`South Lewis Avenue East`, `East 41st Street South`) and
    /// Calgary its quadrant (`Lake Bonavista Drive SE`), but addresses
    /// often leave it out (`S Lewis Ave`)
    /// ([brawer/osmdiffs#1271](https://github.com/brawer/osmdiffs/issues/1271)).
    /// First among the roads, then among OSM's addresses.
    fn find_without_side(&self, atp: &Place, wanted: &StreetWords) -> Result<&'a str, Lookup> {
        let cell = CellID(atp.s2_cell_id);
        let ll = s2::latlng::LatLng::from(cell);
        if !country(ll.lng.deg(), ll.lat.deg()).is_some_and(|c| matches!(c.code(), "US" | "CA")) {
            return Err(Lookup::NoStreet);
        }
        let same = |name: &str| {
            let key = Self::key(name);
            same_but_trailing_direction(wanted, &key) || same_but_trailing_direction(&key, wanted)
        };
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => {
                    self.counts.without_side.fetch_add(1, Ordering::Relaxed);
                    return Ok(name);
                }
                Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                Err(_) => {}
            }
        }
        result
    }

    /// The OSM name of the one numbered highway near `atp` in the US or
    /// Canada that `street` names in another way, such as `US 27 South`
    /// for `US HWY 27 S`, or `State Route 31` for `Route 31`; see
    /// [highway]. First as OSM's addresses nearby spell it, then as
    /// OSM's roads do, which may be a `ref` such as `NY 25A`
    /// ([brawer/osmdiffs#1270](https://github.com/brawer/osmdiffs/issues/1270)).
    fn find_highway(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        let Some(wanted) = highway(street) else {
            return Err(Lookup::NoStreet);
        };
        let cell = CellID(atp.s2_cell_id);
        let ll = s2::latlng::LatLng::from(cell);
        if !country(ll.lng.deg(), ll.lat.deg()).is_some_and(|c| matches!(c.code(), "US" | "CA")) {
            return Err(Lookup::NoStreet);
        }
        let same = |name: &str| highway(name).is_some_and(|h| h.same(&wanted));
        let mut result = Err(Lookup::NoStreet);
        for table in [self.addr_streets.as_ref(), self.table.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => {
                    self.counts.highway.fetch_add(1, Ordering::Relaxed);
                    return Ok(name);
                }
                Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                Err(_) => {}
            }
        }
        result
    }

    /// The name of the one street in `table` near `cell` whose
    /// `match_name` is `same`, or [Lookup::NoStreet] or
    /// [Lookup::Ambiguous].
    ///
    /// OSM sometimes spells one street in several ways, segment by
    /// segment or town by town: `Wiener Straße` and `Wienerstraße`,
    /// `Sankt Veiter Straße` and `St. Veiter Straße`, `Königstraße` and
    /// `Königstr`. If all the names that fit are the same words, the
    /// one in most cells around `cell` wins; if two are in as many
    /// cells, the street is ambiguous. But if just one of the names is
    /// also among the `addr:street` of OSM's addresses nearby, in
    /// `addresses`, that one wins, so that the address is spelled as
    /// its neighbours are. See "Germany, Austria and Switzerland" in
    /// `docs/notes/2026-12-11-address-formats.md`.
    fn find_in(
        table: &StreetTable<'a>,
        cell: CellID,
        same: impl Fn(&str) -> bool,
        addresses: Option<&StreetTable<'a>>,
    ) -> Result<&'a str, Lookup> {
        let alike = |a: &str, b: &str| same_words(&Self::key(a), &Self::key(b));
        Self::find_in_by(table, cell, same, alike, addresses)
    }

    /// Like [Self::find_in], but with `alike` telling whether two
    /// `match_name`s that fit are one street.
    fn find_in_by(
        table: &StreetTable<'a>,
        cell: CellID,
        same: impl Fn(&str) -> bool,
        alike: impl Fn(&str, &str) -> bool,
        addresses: Option<&StreetTable<'a>>,
    ) -> Result<&'a str, Lookup> {
        // Each name that fits, its `match_name`, and in how many cells.
        let mut found: Vec<(&'a str, &'a str, usize)> = Vec::new();
        for candidate in table.near_cell(cell) {
            if let Some(f) = found.iter_mut().find(|f| f.0 == candidate.name) {
                f.2 += 1;
                continue;
            }
            if !same(candidate.match_name) {
                continue;
            }
            found.push((candidate.name, candidate.match_name, 1));
        }
        match found.as_slice() {
            [] => Err(Lookup::NoStreet),
            [(name, _, _)] => Ok(name),
            [(_, first, _), rest @ ..] => {
                if !rest.iter().all(|(_, m, _)| alike(first, m)) {
                    return Err(Lookup::Ambiguous);
                }
                if let Some(addresses) = addresses {
                    let mut spelled: Vec<&'a str> = addresses
                        .near_cell(cell)
                        .filter_map(|a| found.iter().find(|f| f.0 == a.name))
                        .map(|f| f.0)
                        .collect();
                    spelled.sort_unstable();
                    spelled.dedup();
                    if let [name] = spelled.as_slice() {
                        return Ok(name);
                    }
                }
                found.sort_by_key(|f| std::cmp::Reverse(f.2));
                if found[0].2 == found[1].2 {
                    let most = found[0].2;
                    let tied: Vec<&'a str> =
                        found.iter().filter(|f| f.2 == most).map(|f| f.0).collect();
                    return Self::better_spelling(&tied).ok_or(Lookup::Ambiguous);
                }
                Ok(found[0].0)
            }
        }
    }

    /// Of `names`, spellings of one street that differ only in case,
    /// accents or punctuation, the one that OSM's mappers most likely
    /// meant: the only one that starts with a capital letter (`Rue du
    /// Plat d'Etain`, not `rue du plat d'etain`), or else the only one
    /// with the most letters outside ASCII (`Rue Kléber`, not `Rue
    /// Kleber`). `None` if `names` differ otherwise, or none stands out.
    fn better_spelling(names: &[&'a str]) -> Option<&'a str> {
        let first = match_key(names.first()?);
        if names.iter().any(|n| match_key(n) != first) {
            return None;
        }
        let only = |pick: Vec<&'a str>| match pick.as_slice() {
            [one] => Some(*one),
            _ => None,
        };
        let capital: Vec<&'a str> = names
            .iter()
            .copied()
            .filter(|n| n.chars().next().is_some_and(char::is_uppercase))
            .collect();
        if let Some(name) = only(capital.clone()) {
            return Some(name);
        }
        let candidates = if capital.is_empty() {
            names.to_vec()
        } else {
            capital
        };
        let accents = |n: &str| {
            n.chars()
                .filter(|c| c.is_alphabetic() && !c.is_ascii())
                .count()
        };
        let most = candidates.iter().map(|n| accents(n)).max()?;
        only(
            candidates
                .into_iter()
                .filter(|n| accents(n) == most)
                .collect(),
        )
    }

    /// The street near `atp` that `name` names without its type, as
    /// in `Moriones` for `Moriones Street` or `JUANA OSMENA` for `Juana
    /// Osmeña Street`: `name` with each common type, as long as just
    /// one of these is found. Only for corner addresses, where the
    /// other street confirms the place. For a cross street whose type
    /// OSM doesn't know, this also tries a shorter `name` with another
    /// type (`Hospital Street` for `Hospital Road`), which more often
    /// agreed with the matched OSM feature in the evaluation than not.
    fn find_untyped_street(&self, atp: &Place, name: &str) -> Option<&'a str> {
        const TYPES: &[&str] = &["Street", "Avenue", "Road", "Drive", "Boulevard"];
        let last = name
            .rsplit(' ')
            .next()?
            .trim_end_matches('.')
            .to_lowercase();
        if shared_street_type(&format!("x {last}")).1.is_some() {
            return None;
        }
        let mut found = TYPES
            .iter()
            .filter_map(|t| self.find_street(atp, &format!("{name} {t}")).ok());
        let first = found.next()?;
        found.all(|other| other == first).then_some(first)
    }

    /// Looks up both streets of a corner address near `atp`, such as
    /// `Cnr Logan & Kessels Rds` or `NIEVES RAVELO 15 ESQ CUPIDO`.
    ///
    /// The first street is tried as written (`Calle 5`), and then split
    /// into street and house number (`NIEVES RAVELO` and `15`). The
    /// cross street is tried as written, and then with words dropped
    /// from its end, since it may go on with a district or city
    /// (`General Luna Ermita Manila`).
    ///
    /// With both streets found, the tags have `addr:street` and
    /// `addr:street:corner`, and `addr:housenumber` if the line has
    /// one. Without the cross street, a line with a house number still
    /// gives `addr:street` and `addr:housenumber`.
    fn lookup_crossing<'p>(
        &self,
        atp: &Place,
        crossing: Crossing<'p>,
        used: &mut Vec<&'p str>,
    ) -> Lookup {
        // `Cnr Lawes & High Streets`: the type is shared, and plural.
        let (cross, shared_type) = shared_street_type(crossing.cross);
        let cross = cross.as_ref();
        let side_typed = shared_type.map(|t| format!("{} {t}", crossing.side));
        let (street, housenumber) = match self.find_street(atp, crossing.side) {
            Ok(name) => (name, None),
            Err(Lookup::NoStreet) => match split_street_address(crossing.side) {
                SplitAddress::Street {
                    street,
                    housenumber,
                } => match self.find_street(atp, street) {
                    Ok(name) => (name, Some(housenumber)),
                    Err(lookup) => return lookup,
                },
                _ => {
                    let typed = side_typed.as_deref().map(|s| self.find_street(atp, s));
                    match typed {
                        Some(Ok(name)) => (name, None),
                        _ => match self.find_untyped_street(atp, crossing.side) {
                            Some(name) => (name, None),
                            None => return Lookup::NoStreet,
                        },
                    }
                }
            },
            Err(lookup) => return lookup,
        };
        let found = self
            .find_street_prefix(atp, cross)
            .filter(|(_, name)| *name != street);
        used.push(crossing.side);
        if let Some((n, _)) = found {
            // The same words of the cross street as written, since
            // `cross` may have a singular type: `High Street` for
            // `High Streets`.
            used.extend(word_prefix(crossing.cross, n));
        }
        // `Cnr Bloed, Boom And Vd Walt Streets`: the street between,
        // typed as the others if it has no type of its own.
        let middle = crossing.middle.and_then(|middle| {
            let typed = shared_type.map(|t| format!("{middle} {t}"));
            let name = self
                .find_street(atp, middle)
                .ok()
                .or_else(|| self.find_street(atp, typed.as_deref()?).ok())
                .or_else(|| self.find_untyped_street(atp, middle))
                .filter(|name| *name != street && Some(*name) != found.map(|(_, n)| n))?;
            used.push(middle);
            Some(name)
        });
        // Both cross streets go into `addr:street:corner`, as OSM lists
        // several values: `Boom Street;Van der Walt Street`.
        let cross = match (middle, found.map(|(_, name)| name)) {
            (Some(middle), Some(last)) => Some(format!("{middle};{last}")),
            (one, other) => one.or(other).map(str::to_string),
        };
        if middle.is_some() {
            self.counts.three_streets.fetch_add(1, Ordering::Relaxed);
        }
        let mut tags = vec![("addr:street".to_string(), street.to_string())];
        match (cross, housenumber) {
            (Some(cross), _) => tags.push(("addr:street:corner".to_string(), cross)),
            (None, Some(_)) => {}
            (None, None) => return Lookup::NoStreet,
        }
        match housenumber {
            Some(housenumber) => tags.push((
                "addr:housenumber".to_string(),
                osm_housenumber(atp, housenumber),
            )),
            None if crossing.no_number => {
                tags.push(("nohousenumber".to_string(), "yes".to_string()));
            }
            None => {}
        }
        tags.sort();
        Lookup::Found(tags)
    }

    /// The longest start of `cross` that names a street near `atp`, as
    /// the number of its words and the street's OSM name. The cross
    /// street of a corner may go on with a district or city, as in
    /// `General Luna Ermita Manila`, so words are dropped from its end
    /// until it names a street, first as written and then without a
    /// type ([Self::find_untyped_street]).
    fn find_street_prefix(&self, atp: &Place, cross: &str) -> Option<(usize, &'a str)> {
        let n = cross.split_whitespace().count();
        let prefixes = || {
            (1..=n)
                .rev()
                .filter_map(|k| Some((k, word_prefix(cross, k)?)))
        };
        prefixes()
            .find_map(|(k, wanted)| Some((k, self.find_street(atp, wanted).ok()?)))
            .or_else(|| {
                prefixes().find_map(|(k, wanted)| Some((k, self.find_untyped_street(atp, wanted)?)))
            })
    }

    /// The cross street `cross` of a road at a kilometre, as written
    /// and as OSM names it, if OSM has it near `atp` and it isn't
    /// `street`, the road itself.
    fn find_cross_street<'p>(
        &self,
        atp: &Place,
        cross: &'p str,
        street: &str,
    ) -> Option<(&'p str, &'a str)> {
        let (n, name) = self
            .find_street_prefix(atp, cross)
            .filter(|(_, name)| *name != street)?;
        self.counts.milestone_cross.fetch_add(1, Ordering::Relaxed);
        Some((word_prefix(cross, n)?, name))
    }

    /// Looks up `road` near `atp`, for an address on a road and
    /// kilometre such as `SS 16 KM 309+314`. The road is found by its
    /// name, as streets are, or else by its `ref`: `S.S. 16` finds a
    /// road with `ref=SS16`. Such a road may have several names near
    /// `atp`, such as `Strada Statale 16 Adriatica` and `Via Trani`,
    /// so the name of the most cells wins, a name over a bare `ref`.
    /// If the road was found by its `ref` and also has a name, the tags
    /// have `addr:street:ref` with the `ref` as OSM spells it. If the
    /// line says it has no house number (`SNC`, `S/N`), the tags also
    /// have `nohousenumber=yes`.
    ///
    /// In Russia, Ukraine, Belarus and Kazakhstan, OSM puts the
    /// kilometre into `addr:street` instead ([km_street]): `addr:street=М-4
    /// «Дон», 448-й километр`. `addr:milestone` still has the kilometre
    /// with its metres, but only `addr:street` and `addr:housenumber`
    /// go to OSM.
    fn lookup_milestone(
        &self,
        atp: &Place,
        road: &str,
        km: &str,
        no_number: bool,
        housenumber: Option<&str>,
    ) -> Lookup {
        let Some(km) = tidy_milestone(km) else {
            return Lookup::Unsplit;
        };
        let Some(table) = &self.table else {
            return Lookup::NoStreet;
        };
        // `Ялуторовского тракта` is `Ялуторовский тракт`.
        let wanted: Vec<StreetWords> = road_names(road).iter().map(|r| street_key(r)).collect();
        // `N125` for Portugal's `EN 125`.
        let portugal = in_country(atp, "PT");
        let ref_key = |r: &str| {
            let key = ref_key(r);
            if portugal {
                portuguese_ref_key(&key)
            } else {
                key
            }
        };
        let wanted_refs: Vec<String> = ref_keys(road)
            .into_iter()
            .map(|k| if portugal { portuguese_ref_key(&k) } else { k })
            .collect();
        let mut by_name: Option<&str> = None;
        let mut by_ref: HashMap<&str, usize> = HashMap::new();
        // How often each street goes by each spelling of the ref.
        let mut refs: HashMap<(&str, &str), usize> = HashMap::new();
        for candidate in table.near_cell(CellID(atp.s2_cell_id)) {
            // `N-340` names several streets, such as `Carretera de
            // Cádiz` and `Avenida de Andalucía`: count them, rather than
            // calling the road ambiguous.
            if !wanted_refs.is_empty() && wanted_refs.contains(&ref_key(candidate.match_name)) {
                *by_ref.entry(candidate.name).or_default() += 1;
                *refs
                    .entry((candidate.name, candidate.match_name))
                    .or_default() += 1;
                continue;
            }
            if Some(candidate.name) == by_name || {
                let key = Self::key(candidate.match_name);
                !wanted.iter().any(|w| same_words(w, &key))
            } {
                continue;
            }
            if by_name.is_some() {
                return Lookup::Ambiguous;
            }
            by_name = Some(candidate.name);
        }
        let is_ref = |name: &str| wanted_refs.contains(&ref_key(name));
        let written = road;
        let road = by_name
            .or_else(|| {
                by_ref
                    .into_iter()
                    .max_by(|(a, m), (b, n)| (!is_ref(a), m, b).cmp(&(!is_ref(b), n, a)))
                    .map(|(name, _)| name)
            })
            .or_else(|| self.find_greek_road(atp, written).ok());
        match road {
            Some(name) => {
                // `Carretera de Cádiz` also gets `addr:street:ref=N-340`,
                // but a road that only has a ref doesn't repeat it.
                let street_ref = refs
                    .into_iter()
                    .filter(|((street, osm_ref), _)| *street == name && *osm_ref != name)
                    .max_by(|((_, a), m), ((_, b), n)| (m, b).cmp(&(n, a)))
                    .map(|((_, osm_ref), _)| osm_ref);
                let mut tags = match km_street(atp, name, street_ref, &km) {
                    // The kilometre also stays in `addr:milestone`, with
                    // its metres, for consumers of the column; it isn't
                    // OSM-ready (see `edits::osm_ready`).
                    Some(street) => vec![
                        ("addr:milestone".to_string(), km),
                        ("addr:street".to_string(), street),
                    ],
                    None => {
                        let mut tags = vec![
                            ("addr:milestone".to_string(), km),
                            ("addr:street".to_string(), name.to_string()),
                        ];
                        if let Some(street_ref) = street_ref {
                            tags.push(("addr:street:ref".to_string(), street_ref.to_string()));
                        }
                        tags
                    }
                };
                match housenumber {
                    Some(housenumber) => tags.push((
                        "addr:housenumber".to_string(),
                        osm_housenumber(atp, housenumber),
                    )),
                    None if no_number => {
                        tags.push(("nohousenumber".to_string(), "yes".to_string()));
                    }
                    None => {}
                }
                tags.sort();
                Lookup::Found(tags)
            }
            None => Lookup::NoStreet,
        }
    }

    /// The address of `atp` in Japan from its one-line address `line`,
    /// as in `静岡県袋井市上山梨４丁目１番１号`: `addr:neighbourhood` as
    /// OSM spells the district (`上山梨四丁目`), and `addr:block_number`
    /// and `addr:housenumber` in ASCII digits (`1`, `1`).
    ///
    /// The explicit form `N番N号` is always residence indication
    /// (住居表示), so it needs only the district ([Streets::japanese_district]);
    /// if that isn't found, [Lookup::NoStreet]. A short form, as in
    /// `上山梨4-1-1` or `上山梨4丁目1-1`, may be land-lot numbers (地番)
    /// instead, so it is taken only if OSM already has an address with
    /// that district and block nearby, in the house-number index; this
    /// shows that the district numbers its blocks. Other forms, and
    /// short forms that OSM doesn't confirm, are [Lookup::Unsplit]. If
    /// ATP gives `addr:street` and `addr:housenumber` apart, which is
    /// rare in Japan, [Lookup::NoAddress].
    fn lookup_japanese<'p>(
        &self,
        line: Option<&'p str>,
        atp: &Place,
        used: &mut Vec<&'p str>,
    ) -> Lookup {
        let c = &self.counts;
        let Some(line) = line else {
            return Lookup::NoAddress;
        };
        let (head, text, block, house, name) = if let Some(numbers) = explicit_numbers(line) {
            let head = numbers.head.trim_end();
            let Some((start, name)) = self.japanese_district(atp, head, None) else {
                c.japan_no_district.fetch_add(1, Ordering::Relaxed);
                return Lookup::NoStreet;
            };
            c.japan_found.fetch_add(1, Ordering::Relaxed);
            (
                &head[start..],
                numbers.text,
                numbers.block,
                numbers.house,
                name,
            )
        } else if let Some(numbers) = short_numbers(line) {
            let head = numbers.head.trim_end();
            let Some((start, name)) = self.japanese_district(atp, head, numbers.chome.as_deref())
            else {
                c.japan_short_no_district.fetch_add(1, Ordering::Relaxed);
                return Lookup::Unsplit;
            };
            if !self.osm_has_block(atp, name, &numbers.block) {
                c.japan_short_unconfirmed.fetch_add(1, Ordering::Relaxed);
                return Lookup::Unsplit;
            }
            c.japan_found_short.fetch_add(1, Ordering::Relaxed);
            (
                &head[start..],
                numbers.text,
                numbers.block,
                numbers.house,
                name,
            )
        } else {
            c.japan_no_numbers.fetch_add(1, Ordering::Relaxed);
            return Lookup::Unsplit;
        };
        used.extend([head, text]);
        let mut tags = vec![
            ("addr:block_number".to_string(), block),
            ("addr:housenumber".to_string(), house),
            ("addr:neighbourhood".to_string(), name.to_string()),
        ];
        tags.sort();
        Lookup::Found(tags)
    }

    /// The address of `atp` in Taiwan from its one-line address `line`,
    /// if `line` is written in Chinese order, as in
    /// `新北市新店區安康路三段41號1樓`: `addr:street` as OSM spells the
    /// street, with the lane and alley of the line (`暖暖街379巷`),
    /// `addr:housenumber` without `號` (`41`, `33之1`), `addr:unit` for a
    /// part of a number or a unit on a floor (`6` of `276號之6`, `3` of
    /// `1樓之3`), as OSM's import writes them, and `addr:floor`
    /// (`1`, `B1`), as OSM Taiwan's shops write them; see
    /// [Streets::taiwanese_street]. Without a street, as in
    /// `台東縣東河鄉都蘭村46鄰新社24號`, `addr:place` as OSM's addresses
    /// nearby spell the place; see [Streets::taiwanese_place].
    /// [Lookup::NoStreet] if OSM doesn't have the street nor the place
    /// nearby; `None` if `line` isn't in Chinese order,
    /// so that English lines (`No. 9, Hangzhan South Road`) are split
    /// as elsewhere.
    fn lookup_taiwanese<'p>(
        &self,
        line: &'p str,
        atp: &Place,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let c = &self.counts;
        // The first address whose street OSM knows, for a corner shop
        // with two, as in `高雄市鳳山區維新路97號光明路111號`; the other
        // one stays in the line.
        let mut addresses = taiwanese_addresses(line);
        let street = addresses.iter().enumerate().find_map(|(i, address)| {
            let head = address.head.trim_end();
            let (start, street, lane) = self.taiwanese_street(atp, head)?;
            Some((i, start, street, lane))
        });
        let (address, start, key, value) = match street {
            Some((i, start, street, lane)) => {
                if !lane.is_empty() {
                    c.taiwan_lane_added.fetch_add(1, Ordering::Relaxed);
                }
                if i > 0 {
                    c.taiwan_second_address.fetch_add(1, Ordering::Relaxed);
                }
                let address = addresses.swap_remove(i);
                (address, start, "addr:street", format!("{street}{lane}"))
            }
            // The place of an address without a street, as in
            // `嘉義縣番路鄉公田村龍頭18號`.
            None => {
                if addresses.is_empty() {
                    return None;
                }
                let address = addresses.swap_remove(0);
                match self.taiwanese_place(atp, address.head.trim_end()) {
                    Some((start, place)) => {
                        c.taiwan_place.fetch_add(1, Ordering::Relaxed);
                        (address, start, "addr:place", place.to_string())
                    }
                    None => {
                        c.taiwan_no_street.fetch_add(1, Ordering::Relaxed);
                        return Some(Lookup::NoStreet);
                    }
                }
            }
        };
        let head = address.head.trim_end();
        c.taiwan_found.fetch_add(1, Ordering::Relaxed);
        used.extend([&head[start..], address.number_text]);
        // `15鄰`, the neighbourhood of a village, right before the
        // street; OSM's import has it in `addr:neighbourhood`.
        used.extend(taiwanese_neighbourhood(&head[..start]));
        let mut tags = vec![
            ("addr:housenumber".to_string(), address.housenumber),
            (key.to_string(), value),
        ];
        // `新北市`, `新店區` and `安康里`, the city or county, the
        // district and the village that the feature lies in, as their
        // units in OSM are named (`臺北市` for `台北市`), if the line
        // names them; ATP's own `addr:city`, `addr:district` and
        // `addr:hamlet` stay. Districts of special municipalities and
        // cities (`區`) are at `admin_level=7`, those of counties (`鄉`,
        // `鎮`, `市`) at 8; villages (`里`, `村`) at 9.
        let prefix = &head[..start];
        let given = |key: &str| {
            atp.tags
                .iter()
                .any(|(k, v)| k == key && !v.trim().is_empty())
        };
        let mut village = None;
        for (key, levels, counter) in [
            ("addr:city", &[4][..], &c.taiwan_city),
            ("addr:district", &[7, 8][..], &c.taiwan_district),
            ("addr:hamlet", &[9][..], &c.taiwan_hamlet),
        ] {
            let Some((text, name)) = self.taiwanese_unit(atp, prefix, levels) else {
                continue;
            };
            counter.fetch_add(1, Ordering::Relaxed);
            used.push(text);
            if key == "addr:hamlet" {
                village = Some(text);
            }
            if !given(key) {
                tags.push((key.to_string(), name));
            }
        }
        // `15` of `15鄰`, the neighbourhood of the village, right after a
        // village that OSM confirms, as the import writes it in
        // `addr:neighbourhood`. OSM maps no boundaries for these.
        if let Some(village) = village
            && let Some(text) = taiwanese_neighbourhood(prefix)
            && prefix[..prefix.len() - text.len()]
                .trim_end()
                .ends_with(village)
            && !given("addr:neighbourhood")
            && !ascii_number(text).is_empty()
        {
            c.taiwan_neighbourhood.fetch_add(1, Ordering::Relaxed);
            tags.push(("addr:neighbourhood".to_string(), ascii_number(text)));
        }
        // `6` of `276號之6`, unless ATP gives `addr:unit` itself, which
        // then goes there, as for other units.
        let atp_unit = atp
            .tags
            .iter()
            .any(|(k, v)| k == "addr:unit" && !v.trim().is_empty());
        if let Some(unit) = address.unit
            && !atp_unit
        {
            used.extend(address.unit_text);
            tags.push(("addr:unit".to_string(), unit));
        }
        // As for other floors: ATP's own `addr:floor` stays, and a
        // floor of the line that differs stays unparsed.
        if let (Some(floor), Some(text)) = (address.floor, address.floor_text) {
            let atp_floor = atp
                .tags
                .iter()
                .find(|(k, v)| k == "addr:floor" && !v.trim().is_empty())
                .map(|(_, v)| v.trim());
            match atp_floor {
                Some(atp_floor) if atp_floor.eq_ignore_ascii_case(&floor) => used.push(text),
                Some(_) => {}
                None => {
                    used.push(text);
                    tags.push(("addr:floor".to_string(), floor));
                }
            }
        }
        tags.sort();
        Some(Lookup::Found(tags))
    }

    /// The address of `atp` in Korea from its one-line address `line`,
    /// if written in Hangul, as in `경기도 안산시 단원구 선부로 223 101호`:
    /// `addr:street` as OSM spells the road (`선부로`), `addr:housenumber`
    /// as the building number (`223`, `13-8`), and `addr:floor` (`1`,
    /// `B1`) for a floor right after it, unless ATP gives one; see
    /// [korean_addresses]. Of several roads with a number in the line,
    /// the first that OSM has nearby. Without `line`, the road in ATP's
    /// own `addr:street`, as in `서초구 효령로 55길` and `65`.
    /// [Lookup::NoStreet] if OSM has none of the roads nearby,
    /// [Lookup::Unsplit] if the line has no road with a number, as a
    /// lot-number address (`신천동 712-7`); `None` if the line isn't in
    /// Hangul, so that English lines (`86, Sindo 3-gil`) are split as
    /// elsewhere.
    fn lookup_korean<'p>(
        &self,
        line: Option<&'p str>,
        atp: &'p Place,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let c = &self.counts;
        let tag = |key: &str| {
            atp.tags
                .iter()
                .find(|(k, v)| k == key && !v.trim().is_empty())
                .map(|(_, v)| v.trim())
        };
        // `서초구 효령로 55길` and `65`, apart.
        let joined;
        let (text, from_line) = match line {
            Some(line) => (line, true),
            None => {
                let (street, number) = (tag("addr:street")?, tag("addr:housenumber")?);
                joined = format!("{street} {number}");
                (joined.as_str(), false)
            }
        };
        if !has_hangul(text) {
            return None;
        }
        let addresses = korean_addresses(text);
        if addresses.is_empty() {
            c.korea_unsplit.fetch_add(1, Ordering::Relaxed);
            return Some(Lookup::Unsplit);
        }
        let mut ambiguous = false;
        let found = addresses.iter().find_map(|address| {
            let mut names = vec![address.road.as_str()];
            if address.road_text != address.road {
                names.push(address.road_text);
            }
            names
                .into_iter()
                .find_map(|name| match self.find_street(atp, name) {
                    Ok(street) => Some((address, street)),
                    Err(Lookup::Ambiguous) => {
                        ambiguous = true;
                        None
                    }
                    Err(_) => None,
                })
        });
        let Some((address, street)) = found else {
            if ambiguous {
                return Some(Lookup::Ambiguous);
            }
            c.korea_no_street.fetch_add(1, Ordering::Relaxed);
            return Some(Lookup::NoStreet);
        };
        c.korea_found.fetch_add(1, Ordering::Relaxed);
        let mut tags = vec![
            ("addr:housenumber".to_string(), address.housenumber.clone()),
            ("addr:street".to_string(), street.to_string()),
        ];
        let mut parts = vec![address.road_text, address.number_text];
        if let (Some(floor), Some(floor_text)) = (&address.floor, address.floor_text) {
            match tag("addr:floor") {
                Some(given) if given.eq_ignore_ascii_case(floor) => parts.push(floor_text),
                Some(_) => {}
                None => {
                    c.korea_floor.fetch_add(1, Ordering::Relaxed);
                    parts.push(floor_text);
                    tags.push(("addr:floor".to_string(), floor.clone()));
                }
            }
        }
        if from_line && let Some(line) = line {
            // The parts are slices of `line`; take them again with its
            // lifetime.
            let base = text.as_ptr() as usize;
            for part in parts {
                let at = part.as_ptr() as usize - base;
                used.push(&line[at..at + part.len()]);
            }
        }
        tags.sort();
        Some(Lookup::Found(tags))
    }

    /// The unit of Taiwan at one of `levels` that `atp` lies in, if
    /// `prefix`, the line before the street, names it, as
    /// [taiwanese_place_in] compares them, by its `name` or a name in
    /// one language: the slice of `prefix` that names it, and its
    /// `name`. At level 4, the special municipality, county or city
    /// (`臺北市`, `彰化縣`); at 7 and 8, the district (`區`, `鄉`, `鎮`
    /// or `市`); at 9, the village (`里`, `村`).
    fn taiwanese_unit<'p>(
        &self,
        atp: &Place,
        prefix: &'p str,
        levels: &[u8],
    ) -> Option<(&'p str, String)> {
        let admin = self.admin.as_ref()?;
        let ll = s2::latlng::LatLng::from(CellID(atp.s2_cell_id));
        let mut stats = AdminLookupStats::default();
        for unit in admin.units_at(ll.lat.deg(), ll.lng.deg(), &mut stats) {
            let Some(level) = unit.admin_level().filter(|l| levels.contains(l)) else {
                continue;
            };
            let names = std::iter::once(unit.name()).chain(unit.localized_names().map(|(_, n)| n));
            for name in names {
                if let Some((start, end)) = taiwanese_place_in(prefix, name, level < 7) {
                    return Some((&prefix[start..end], unit.name().to_string()));
                }
            }
        }
        None
    }

    /// The street of a Taiwanese address whose line before the house
    /// number is `head`, as OSM spells it near `atp`: of the names in
    /// the street-name and address-street indices nearby, the one
    /// that `head` ends with, as [taiwanese_street_in] compares them,
    /// possibly followed by a lane or alley that OSM doesn't name. If
    /// several fit, the one with the least after it wins (`暖暖街379巷`
    /// over `暖暖街` and `379巷`), then the shortest; of its spellings, such as `臺灣大道` and `台灣大道`,
    /// the one in the most cells, then the first. Gives where the street
    /// starts in `head`, its name, and the lane after it in ASCII
    /// digits, or an empty one.
    fn taiwanese_street(&self, atp: &Place, head: &str) -> Option<(usize, &'a str, String)> {
        let tables = [self.table.as_ref(), self.addr_streets.as_ref()];
        Self::taiwanese_name(&tables, atp, head, true)
    }

    /// The place of a Taiwanese address without a street, whose line
    /// before the house number is `head`, as OSM's addresses near `atp`
    /// spell it in `addr:place`: a locality within a village, as `新社`
    /// in `台東縣東河鄉都蘭村46鄰新社24號`, or the village itself, as
    /// `大王村` in `臺東縣太麻里鄉大王村276-13號`. Of the names in the
    /// neighbourhood-name index nearby, which has the `addr:place` of
    /// OSM's addresses, the one that `head` ends with, as
    /// [taiwanese_street_in] compares them, without a lane after it;
    /// chosen as [Streets::taiwanese_street] chooses. Gives where the
    /// place starts in `head`, and its name.
    fn taiwanese_place(&self, atp: &Place, head: &str) -> Option<(usize, &'a str)> {
        let tables = [self.neighbourhoods.as_ref()];
        Self::taiwanese_name(&tables, atp, head, false).map(|(start, name, _)| (start, name))
    }

    /// The name in `tables` near `atp` that `head` ends with, for
    /// [Streets::taiwanese_street] and [Streets::taiwanese_place]; with
    /// `lanes`, possibly followed by a lane or alley.
    fn taiwanese_name(
        tables: &[Option<&StreetTable<'a>>],
        atp: &Place,
        head: &str,
        lanes: bool,
    ) -> Option<(usize, &'a str, String)> {
        let cell = CellID(atp.s2_cell_id);
        // The best start and lane so far, and the spellings with them.
        let mut best: Option<(usize, String, HashMap<&'a str, usize>)> = None;
        for table in tables.iter().flatten() {
            for candidate in table.near_cell(cell) {
                if let Some((_, _, spellings)) = &mut best
                    && let Some(n) = spellings.get_mut(candidate.name)
                {
                    *n += 1;
                    continue;
                }
                let Some((start, lane)) = taiwanese_street_in(head, candidate.name) else {
                    continue;
                };
                if !lanes && !lane.is_empty() {
                    continue;
                }
                // The least lane, then the shortest name: `中央路三段`
                // over `新北市土城區中央路三段`, which some of OSM's
                // addresses have in `addr:street`.
                let rank = |at: usize, rest: &str| (rest.len(), std::cmp::Reverse(at));
                match &mut best {
                    Some((at, rest, _)) if rank(*at, rest) < rank(start, &lane) => {}
                    Some((at, rest, spellings))
                        if (*at, rest.as_str()) == (start, lane.as_str()) =>
                    {
                        spellings.insert(candidate.name, 1);
                    }
                    _ => best = Some((start, lane, HashMap::from([(candidate.name, 1)]))),
                }
            }
        }
        let (start, lane, spellings) = best?;
        let (name, _) = spellings
            .into_iter()
            .max_by(|(a, m), (b, n)| (m, b).cmp(&(n, a)))?;
        Some((start, name, lane))
    }

    /// The district of a Japanese address whose line before the numbers
    /// is `head`, as OSM spells it near `atp`, and where it starts in
    /// `head`: the name of a district in the neighbourhood-name index
    /// nearby with which `head` ends, as [district_start] compares them,
    /// such as the `name` of a `place=neighbourhood`, `quarter` or
    /// `suburb`, or the `addr:neighbourhood` of an address. With
    /// `chome`, the chōme that the numbers give (`4` in `上山梨4-1-1`),
    /// the name must have that chōme, and `head` must end with the rest
    /// of it. If several names match, the longest wins (`上山梨四丁目`
    /// over `上山梨`), and of its spellings, the one in the most cells,
    /// then the first.
    fn japanese_district(
        &self,
        atp: &Place,
        head: &str,
        chome: Option<&str>,
    ) -> Option<(usize, &'a str)> {
        let table = self.neighbourhoods.as_ref()?;
        let suffix = chome.map(|chome| format!("{chome}丁目"));
        // The district's start in `head`, and its spellings.
        let mut best: Option<(usize, HashMap<&'a str, usize>)> = None;
        for candidate in table.near_cell(CellID(atp.s2_cell_id)) {
            let start = match &suffix {
                None => district_start(head, candidate.match_name),
                Some(suffix) => {
                    let key = japanese_key(candidate.match_name);
                    key.strip_suffix(suffix.as_str())
                        .filter(|base| !base.is_empty())
                        .and_then(|base| district_start(head, base))
                }
            };
            let Some(start) = start else {
                continue;
            };
            match &mut best {
                Some((at, spellings)) if *at == start => {
                    *spellings.entry(candidate.name).or_default() += 1;
                }
                Some((at, _)) if *at < start => {}
                _ => best = Some((start, HashMap::from([(candidate.name, 1)]))),
            }
        }
        let (start, spellings) = best?;
        let (name, _) = spellings
            .into_iter()
            .max_by(|(a, m), (b, n)| (m, b).cmp(&(n, a)))?;
        Some((start, name))
    }

    /// Whether OSM has an address near `atp` in the Japanese district
    /// `district`, as [japanese_key] compares them, with the block
    /// number `block`, in the house-number index.
    fn osm_has_block(&self, atp: &Place, district: &str, block: &str) -> bool {
        let Some(table) = &self.house_numbers else {
            return false;
        };
        let wanted = japanese_key(district);
        table
            .near_cell(CellID(atp.s2_cell_id))
            .any(|row| row.match_name == block && japanese_key(row.name) == wanted)
    }

    /// The neighbourhood that the Turkish address `line` of `atp` names,
    /// spelled as OSM spells it around `atp`, or `None` if OSM doesn't
    /// know it there. OSM spells one neighbourhood in several ways,
    /// such as `KİREMİTLİ`, `Kiremitli Mah.` and `Kiremitli Mahallesi`.
    /// The winner is in mixed case, then has the most Turkish
    /// letters (`Kemalpaşa`, not `Kemalpasa`), then is used in the most
    /// cells, then ends in `Mahallesi`. Its name, without `Mah.` and in
    /// title case if OSM has only capitals or small letters, gets `Mahallesi` appended,
    /// or `Mahalle` if the winner ends in that: OSM mostly calls the
    /// neighbourhoods named *Yeni Mahalle* that, not `Yeni Mahallesi`.
    ///
    /// If the neighbourhood-name index has no such name nearby, the
    /// areas of the admin-unit table that contain `atp` are tried:
    /// Turkey maps its neighbourhoods as `admin_level=8` boundaries,
    /// which the index doesn't read.
    fn neighbourhood(&self, atp: &Place, line: &str) -> Option<String> {
        let wanted = neighbourhood_key(turkish_neighbourhood(line)?);
        let mut spellings: HashMap<&str, usize> = HashMap::new();
        if let Some(table) = &self.neighbourhoods {
            for candidate in table.near_cell(CellID(atp.s2_cell_id)) {
                if neighbourhood_key(candidate.match_name) == wanted {
                    *spellings.entry(candidate.name).or_default() += 1;
                }
            }
        }
        if spellings.is_empty()
            && let Some(admin) = &self.admin
        {
            let ll = s2::latlng::LatLng::from(CellID(atp.s2_cell_id));
            let mut stats = AdminLookupStats::default();
            for unit in admin.units_at(ll.lat.deg(), ll.lng.deg(), &mut stats) {
                if neighbourhood_key(unit.name()) == wanted {
                    *spellings.entry(unit.name()).or_default() += 1;
                }
            }
            if !spellings.is_empty() {
                self.counts
                    .neighbourhood_from_admin
                    .fetch_add(1, Ordering::Relaxed);
            }
        }
        let rank = |name: &str| {
            let mixed_case = is_mixed_case(name);
            let turkish = name
                .chars()
                .filter(|c| !c.is_ascii() && *c != '\u{0307}')
                .count();
            (mixed_case, turkish)
        };
        let (best, _) = spellings.into_iter().max_by(|(a, m), (b, n)| {
            let has_word = |name: &str| name.ends_with(" Mahallesi");
            (rank(a), m, has_word(a), b).cmp(&(rank(b), n, has_word(b), a))
        })?;
        // Some OSM names have `i̇`, an `i` with a combining dot above
        // that lowercasing `İ` leaves outside Turkish.
        let best = best.replace("i\u{0307}", "i").replace("I\u{0307}", "İ");
        let base = neighbourhood_base(&best);
        let word = if best.len() > base.len()
            && best[base.len()..].trim().eq_ignore_ascii_case("mahalle")
        {
            "Mahalle"
        } else {
            "Mahallesi"
        };
        if is_mixed_case(base) {
            Some(format!("{base} {word}"))
        } else {
            Some(format!("{} {word}", turkish_title_case(base)))
        }
    }

    /// The [street_key] of `name`, a string in the memory-mapped
    /// table, from this thread's cache.
    fn key(name: &str) -> Rc<StreetWords> {
        KEYS.with_borrow_mut(|keys| {
            let addr = name.as_ptr() as usize;
            if let Some(key) = keys.get(&addr) {
                return key.clone();
            }
            if keys.len() >= KEY_CACHE_SIZE {
                keys.clear();
            }
            let key = Rc::new(street_key(name));
            keys.insert(addr, key.clone());
            key
        })
    }

    /// Logs the counts, as one line of the run log.
    pub(super) fn log_counts(&self) {
        let c = &self.counts;
        let get = |a: &AtomicU64| a.load(Ordering::Relaxed);
        log::info!(
            no_address = get(&c.no_address),
            corner = get(&c.corner),
            unsplit = get(&c.unsplit),
            no_street = get(&c.no_street),
            ambiguous = get(&c.ambiguous),
            found = get(&c.found),
            addr_street = get(&c.addr_street),
            highway = get(&c.highway),
            without_side = get(&c.without_side),
            french_order = get(&c.french_order),
            french_particles = get(&c.french_particles),
            french_tail = get(&c.french_tail),
            french_letter = get(&c.french_letter),
            french_inside = get(&c.french_inside),
            german_head = get(&c.german_head),
            benelux_split = get(&c.benelux_split),
            australian_split = get(&c.australian_split),
            australian_street_only = get(&c.australian_street_only),
            australian_unit = get(&c.australian_unit),
            iranian_street = get(&c.iranian_street),
            iranian_housenumber = get(&c.iranian_housenumber),
            iranian_loose = get(&c.iranian_loose),
            irish_split = get(&c.irish_split),
            irish_street_only = get(&c.irish_street_only),
            irish_respelled = get(&c.irish_respelled),
            malay = get(&c.malay),
            malay_street = get(&c.malay_street),
            benelux_street = get(&c.benelux_street),
            compound = get(&c.compound),
            street_tag_corner = get(&c.street_tag_corner),
            french_several = get(&c.french_several),
            french_no_number = get(&c.french_no_number),
            french_untyped = get(&c.french_untyped),
            portuguese = get(&c.portuguese),
            portuguese_rest = get(&c.portuguese_rest),
            portuguese_untyped = get(&c.portuguese_untyped),
            romanian = get(&c.romanian),
            romanian_untyped = get(&c.romanian_untyped),
            romanian_village = get(&c.romanian_village),
            colombian = get(&c.colombian),
            colombian_other_name = get(&c.colombian_other_name),
            colombian_no_street = get(&c.colombian_no_street),
            romanian_other_type = get(&c.romanian_other_type),
            portuguese_several = get(&c.portuguese_several),
            portuguese_after_name = get(&c.portuguese_after_name),
            indian_rest = get(&c.indian_rest),
            indian_housenumber = get(&c.indian_housenumber),
            indian_place = get(&c.indian_place),
            indian_suburb = get(&c.indian_suburb),
            portuguese_street_number = get(&c.portuguese_street_number),
            portuguese_road = get(&c.portuguese_road),
            portuguese_other_type = get(&c.portuguese_other_type),
            portuguese_shortened = get(&c.portuguese_shortened),
            single_addr_street = get(&c.single_addr_street),
            greek = get(&c.greek),
            greek_corner = get(&c.greek_corner),
            greek_road = get(&c.greek_road),
            greek_part = get(&c.greek_part),
            loose = get(&c.loose),
            unit_tail = get(&c.unit_tail),
            direction_differs = get(&c.direction_differs),
            side_conflict = get(&c.side_conflict),
            side_nearby = get(&c.side_nearby),
            osm_same = get(&c.osm_same),
            osm_other_street = get(&c.osm_other_street),
            osm_other_housenumber = get(&c.osm_other_housenumber),
            block = get(&c.block),
            block_no_estate = get(&c.block_no_estate),
            street_block = get(&c.street_block),
            street_block_no_street = get(&c.street_block_no_street),
            bulgarian_untyped = get(&c.bulgarian_untyped),
            microdistrict_street = get(&c.microdistrict_street),
            microdistrict_place = get(&c.microdistrict_place),
            microdistrict_not_found = get(&c.microdistrict_not_found),
            place = get(&c.place),
            place_as_street = get(&c.place_as_street),
            place_unknown = get(&c.place_unknown),
            village = get(&c.village),
            czech_place = get(&c.czech_place),
            czech_numbers = get(&c.czech_numbers),
            czech_street = get(&c.czech_street),
            polish_street = get(&c.polish_street),
            polish_flat = get(&c.polish_flat),
            polish_postcode = get(&c.polish_postcode),
            polish_head = get(&c.polish_head),
            czech_tail = get(&c.czech_tail),
            hungarian_street = get(&c.hungarian_street),
            hungarian_type = get(&c.hungarian_type),
            hungarian_tail = get(&c.hungarian_tail),
            finnish_apartment = get(&c.finnish_apartment),
            two_streets = get(&c.two_streets),
            two_streets_corner = get(&c.two_streets_corner),
            nordic_no_number = get(&c.nordic_no_number),
            estonian_untyped = get(&c.estonian_untyped),
            scandinavian_spelling = get(&c.scandinavian_spelling),
            danish_spelling = get(&c.danish_spelling),
            danish_floor = get(&c.danish_floor),
            danish_post_town = get(&c.danish_post_town),
            icelandic_dative = get(&c.icelandic_dative),
            georgian_line = get(&c.georgian_line),
            georgian_street = get(&c.georgian_street),
            israeli_street = get(&c.israeli_street),
            latvian_street = get(&c.latvian_street),
            shortened = get(&c.shortened),
            czech_other_number = get(&c.czech_other_number),
            czech_number_ambiguous = get(&c.czech_number_ambiguous),
            czech_swapped = get(&c.czech_swapped),
            osm_same_place = get(&c.osm_same_place),
            osm_other_place = get(&c.osm_other_place),
            milestone = get(&c.milestone),
            milestone_osm_same_street = get(&c.milestone_osm_same_street),
            milestone_osm_other_street = get(&c.milestone_osm_other_street),
            no_number = get(&c.no_number),
            parcel = get(&c.parcel),
            parcel_no_street = get(&c.parcel_no_street),
            no_number_osm_same_street = get(&c.no_number_osm_same_street),
            no_number_osm_other_street = get(&c.no_number_osm_other_street),
            cross_street = get(&c.cross_street),
            cross_street_osm_same_street = get(&c.cross_street_osm_same_street),
            cross_street_osm_other_street = get(&c.cross_street_osm_other_street),
            milestone_cross = get(&c.milestone_cross),
            three_streets = get(&c.three_streets),
            unit = get(&c.unit),
            door = get(&c.door),
            unit_atp_other = get(&c.unit_atp_other),
            unit_guessed = get(&c.unit_guessed),
            building = get(&c.building),
            block_plot = get(&c.block_plot),
            floor = get(&c.floor),
            floor_atp_other = get(&c.floor_atp_other),
            postcode = get(&c.postcode),
            postcode_atp_other = get(&c.postcode_atp_other),
            line_place = get(&c.line_place),
            line_clean = get(&c.line_clean),
            line_unparsed = get(&c.line_unparsed),
            neighbourhood_found = get(&c.neighbourhood_found),
            neighbourhood_from_admin = get(&c.neighbourhood_from_admin),
            neighbourhood_unknown = get(&c.neighbourhood_unknown),
            japan_found = get(&c.japan_found),
            taiwan_found = get(&c.taiwan_found),
            taiwan_lane_added = get(&c.taiwan_lane_added),
            taiwan_second_address = get(&c.taiwan_second_address),
            taiwan_place = get(&c.taiwan_place),
            taiwan_no_street = get(&c.taiwan_no_street),
            taiwan_city = get(&c.taiwan_city),
            taiwan_district = get(&c.taiwan_district),
            taiwan_hamlet = get(&c.taiwan_hamlet),
            taiwan_neighbourhood = get(&c.taiwan_neighbourhood),
            korea_found = get(&c.korea_found),
            korea_floor = get(&c.korea_floor),
            korea_no_street = get(&c.korea_no_street),
            korea_unsplit = get(&c.korea_unsplit),
            japan_no_numbers = get(&c.japan_no_numbers),
            japan_no_district = get(&c.japan_no_district),
            japan_found_short = get(&c.japan_found_short),
            japan_short_no_district = get(&c.japan_short_no_district),
            japan_short_unconfirmed = get(&c.japan_short_unconfirmed),
            osm_same_block = get(&c.osm_same_block),
            osm_other_block = get(&c.osm_other_block),
            osm_same_neighbourhood = get(&c.osm_same_neighbourhood),
            osm_other_neighbourhood = get(&c.osm_other_neighbourhood),
            street_index = self.table.is_some(),
            addr_street_index = self.addr_streets.is_some(),
            admin_index = self.admin.is_some(),
            neighbourhood_index = self.neighbourhoods.is_some();
            "conflate.address: street lookups"
        );
        self.post_boxes.log_counts();
    }
}

/// The places around an ATP feature; see [Streets::places_around].
struct PlacesAround<'u> {
    /// The admin units that contain the feature.
    units: Vec<AdminUnit<'u>>,
    /// The [match_key]s of the place and neighbourhood names nearby.
    names: HashSet<Cow<'u, str>>,
}

/// A block as OSM Bulgaria writes it in `addr:housenumber`: `бл. 417`
/// for `бл.417`, `блок 417` or `бл. №417`, and `бл. 23А` for `бл. 23 А`.
fn osm_block(block: &str) -> String {
    format!("бл. {}", block_number(block).replace(' ', ""))
}

/// What [split] finds in the address of an ATP feature.
#[derive(Debug, PartialEq, Eq)]
enum Parts<'a> {
    /// A street and house number.
    Street(&'a str, &'a str),
    /// A road and a kilometre along it.
    Milestone(&'a str, &'a str, bool, Option<&'a str>, Option<&'a str>),
    /// A street corner.
    Crossing(Crossing<'a>),
    /// A street, and a line that says it has no house number.
    NoNumber(NoNumber<'a>),
    /// A street, and a line that gives no house number.
    StreetOnly(&'a str),
    /// A housing estate and a block in it.
    Block(&'a str, &'a str),
    /// A street and a block on it, without a house number.
    StreetBlock(&'a str, &'a str),
    /// A microdistrict and a house number in it.
    Microdistrict(&'a str, &'a str),
    /// A village and a house number, without a street.
    Place(&'a str, &'a str),
    /// A house number before a postcode and a village, as in
    /// Slovakia's `85, 04417 Slanská Huta`: the village and the number.
    NumberThenVillage(&'a str, &'a str),
    /// A Hungarian parcel number, with or without a street.
    Parcel(Parcel<'a>),
}

/// The street and house number of `atp`: from `addr:street` and
/// `addr:housenumber` if it has both, or else split from
/// `addr:street`, `addr:street_address` or `addr:full`, the first of
/// these that it has. Or a road and kilometre, as in `SS 16 KM
/// 309+314`. `Err` says why there are none.
/// The one-line address of `atp`, if it has one, as [address_line]
/// picks it.
fn one_line(atp: &Place) -> Option<&str> {
    address_line(&atp.tags)
}

/// The one-line address in the ATP `tags`, trimmed: `addr:street`,
/// `addr:street_address` or `addr:full`, the first of these that is
/// given; `None` if the tags give `addr:street` and `addr:housenumber`
/// apart, or none of them. It is the line that an [Address] is split
/// from, and goes into `atp.address_line` of `conflated.parquet`.
///
/// Many spiders give only the street in `addr:street`, without its
/// number, and the whole address in `addr:full`: `六股路` and
/// `台中市霧峰區六股路２９２號`, `Rue de Lyon` and `12 Rue de Lyon,
/// 75012 Paris`. Then `addr:street_address` or `addr:full` is the
/// line, if it holds the street with a number, by [is_line_of].
pub(super) fn address_line(tags: &[(String, String)]) -> Option<&str> {
    let tag = |key: &str| {
        tags.iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.trim())
            .filter(|v| !v.is_empty())
    };
    if tag("addr:housenumber").is_some() && tag("addr:street").is_some() {
        return None;
    }
    let longer = || tag("addr:street_address").or_else(|| tag("addr:full"));
    match tag("addr:street") {
        Some(street) if !has_number(street) => Some(
            ["addr:street_address", "addr:full"]
                .into_iter()
                .filter_map(tag)
                .find(|line| is_line_of(line, street))
                .unwrap_or(street),
        ),
        Some(street) => Some(street),
        None => longer(),
    }
}

/// Whether `street` gives a house number or what stands for one, by
/// [split_street_address]: `Hauptstr. 5` does, `5th Avenue` doesn't.
fn has_number(street: &str) -> bool {
    !matches!(
        split_street_address(street),
        SplitAddress::Unsplit | SplitAddress::StreetOnly { .. }
    )
}

/// Whether `line` is the address line of `street`: it has a digit and
/// holds `street`, by [contains_words], and [split_street_address]
/// splits it into that street and a number, so that the digit isn't
/// only the postcode, as in `Rue de Lyon, Paris 75012`. Lines in
/// Chinese or Japanese, which don't split that way, need only hold
/// `street` and a digit.
fn is_line_of(line: &str, street: &str) -> bool {
    line.chars().any(|c| c.is_numeric())
        && contains_words(line, street)
        && match split_street_address(line) {
            SplitAddress::Street { street: split, .. } => {
                contains_words(street, split) || contains_words(split, street)
            }
            SplitAddress::Unsplit => line.chars().any(is_unspaced),
            _ => false,
        }
}

/// Whether `text` holds `words` as whole words, compared by
/// [match_key]: `12 Rue de Lyon, 75012 Paris` holds `Rue de Lyon`, but
/// `12 Rue de Lyonnais` doesn't. Chinese and Japanese write no spaces
/// between words, so there `words` may begin or end anywhere:
/// `台中市霧峰區六股路２９２號` holds `六股路`. Nothing holds words
/// without a letter or digit.
fn contains_words(text: &str, words: &str) -> bool {
    let words = match_key(words);
    let text = match_key(text);
    let (Some(first), Some(last)) = (words.chars().next(), words.chars().next_back()) else {
        return false;
    };
    let boundary = |c: Option<char>, edge: char| match c {
        None | Some(' ') => true,
        Some(c) => is_unspaced(c) || is_unspaced(edge),
    };
    text.match_indices(&words).any(|(at, _)| {
        boundary(text[..at].chars().next_back(), first)
            && boundary(text[at + words.len()..].chars().next(), last)
    })
}

fn split(atp: &Place) -> Result<(Parts<'_>, Option<&str>), Lookup> {
    let tag = |key: &str| {
        atp.tags
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.trim())
            .filter(|v| !v.is_empty())
    };
    if let (Some(street), Some(housenumber)) = (tag("addr:street"), tag("addr:housenumber")) {
        // Some spiders give `addr:housenumber` and the whole first line
        // in `addr:street`, such as `Hauptstr. 5` and `5`.
        if let SplitAddress::Street {
            street: s,
            housenumber: h,
        } = split_street_address(street)
            && house_number(h) == house_number(housenumber)
        {
            return Ok((Parts::Street(s, housenumber), None));
        }
        // `Ν.Ε.Ο Αθηνών - Πατρών` and `80ο χλμ`: a road and kilometre.
        if greek_rules(atp)
            && let Some(km) = greek_km_number(housenumber)
        {
            return Ok((Parts::Milestone(street, km, false, None, None), None));
        }
        return Ok((Parts::Street(street, housenumber), None));
    }
    let line = one_line(atp).ok_or(Lookup::NoAddress)?;
    // `85, 04417 Slanská Huta`, which would otherwise split as the
    // postcode and the village.
    if in_czechia_or_slovakia(atp)
        && let Some((village, number)) = number_then_village(line)
    {
        return Ok((Parts::NumberThenVillage(village, number), Some(line)));
    }
    // `Pengerkatu 11 A 2`, which would otherwise split as the street
    // `Pengerkatu 11 A` and the house number `2`.
    if in_finland(atp)
        && let Some((street, housenumber, _)) = finnish_apartment(line)
    {
        return Ok((Parts::Street(street, housenumber), Some(line)));
    }
    // `Hunabraut 2, Blonduos, 540`, which would otherwise split as the
    // street `Blonduos` and the house number `540`, the postcode.
    if in_iceland(atp)
        && let Some((street, housenumber)) = icelandic_street_part(line)
    {
        return Ok((Parts::Street(street, housenumber), Some(line)));
    }
    // `14 Berel Kazanelson, 4440514 Kfar Saba, Israel`, which would
    // otherwise split as the street `Kfar Saba` and the house number
    // `4440514`, the postcode; `הדקל 52 א'` and `ז'בוטינסקי 137 בני
    // ברק`, which the general rules leave unsplit.
    if in_israel(atp) {
        match israeli_street_part(line) {
            Some(IsraeliSplit::Street(street, housenumber)) => {
                return Ok((Parts::Street(street, housenumber), Some(line)));
            }
            Some(IsraeliSplit::NoStreet) => return Err(Lookup::Unsplit),
            None => {}
        }
    }
    // `ESTR REGIONAL 222, 151`, which would otherwise split as the
    // street `ESTR REGIONAL` and the house number `222`.
    if in_country(atp, "PT")
        && let Some((road, housenumber)) = numbered_road(line)
    {
        return Ok((Parts::Street(road, housenumber), Some(line)));
    }
    // `5ο χλμ ΕΟ Καρδίτσας - Αθηνών`, which would otherwise split as
    // the street `ο χλμ ΕΟ Καρδίτσας - Αθηνών` and the house number `5`.
    if greek_rules(atp)
        && let Some((road, km)) = split_greek_milestone(line)
    {
        return Ok((Parts::Milestone(road, km, false, None, None), Some(line)));
    }
    // `ΛΕΡΟΥ 9 ΠΕΡΙΣΤΕΡΙ`, `Αγίου Γεωργίου 9 και Σπάρτης`, `ΚΑΡΑΜΑΝΛΗ146`,
    // which the general rules leave unsplit or take for a corner.
    if greek_rules(atp)
        && let Some((street, housenumber)) = split_greek_line(line)
    {
        let general = split_street_address(line);
        let glued = street.len() + housenumber.len() == line.trim().len();
        if matches!(general, SplitAddress::Unsplit)
            || (glued && matches!(general, SplitAddress::Crossing(_)))
        {
            return Ok((Parts::Street(street, housenumber), Some(line)));
        }
    }
    // `Hjulhamnsg.6`, `Nybrogatan74`, which the general rules leave
    // unsplit.
    if in_sweden_or_norway(atp)
        && let Some((street, housenumber)) = glued_house_number(line)
        && matches!(split_street_address(line), SplitAddress::Unsplit)
    {
        return Ok((Parts::Street(street, housenumber), Some(line)));
    }
    // `Kingosgade 17 st tv`, `Øster Farimagsgade 32st`, which the
    // general rules leave unsplit.
    if in_country(atp, "DK")
        && let Some((street, housenumber)) = danish_house_number_floor(line)
        && matches!(split_street_address(line), SplitAddress::Unsplit)
    {
        return Ok((Parts::Street(street, housenumber), Some(line)));
    }
    let mut parts = split_line(line)?;
    // `M.G.Road, Ernakulam - 682011`, which would otherwise split as
    // the street `Ernakulam` and the house number `682011`.
    if let Parts::Street(_, housenumber) = parts
        && in_country(atp, "IN")
        && is_indian_postcode(line, housenumber)
    {
        return Err(Lookup::Unsplit);
    }
    // `RODOVIA BR 101 KM 116, N. 3200`
    if let Parts::Milestone(_, km, false, housenumber @ None, _) = &mut parts
        && in_brazil_or_portugal(atp)
    {
        *housenumber = number_after_km(line, km);
    }
    Ok((parts, Some(line)))
}

/// The parts of the one-line address `line`, as [split_street_address]
/// splits it, or [Lookup::Corner] or [Lookup::Unsplit] if it doesn't.
fn split_line(line: &str) -> Result<Parts<'_>, Lookup> {
    Ok(match split_street_address(line) {
        SplitAddress::Street {
            street,
            housenumber,
        } => Parts::Street(street, housenumber),
        SplitAddress::Milestone {
            road,
            km,
            no_number,
            housenumber,
            cross,
        } => Parts::Milestone(road, km, no_number, housenumber, cross),
        SplitAddress::Crossing(crossing) => Parts::Crossing(crossing),
        SplitAddress::NoNumber(parts) => Parts::NoNumber(parts),
        SplitAddress::StreetOnly { street } => Parts::StreetOnly(street),
        SplitAddress::Block { estate, block } => Parts::Block(estate, block),
        SplitAddress::StreetBlock { street, block } => Parts::StreetBlock(street, block),
        SplitAddress::Microdistrict {
            microdistrict,
            housenumber,
        } => Parts::Microdistrict(microdistrict, housenumber),
        SplitAddress::Place { place, housenumber } => Parts::Place(place, housenumber),
        SplitAddress::Parcel(parcel) => Parts::Parcel(parcel),
        SplitAddress::Corner => return Err(Lookup::Corner),
        SplitAddress::Unsplit => return Err(Lookup::Unsplit),
    })
}

/// `street` without `ул.` or `улица` at its start, and without the
/// quotes around the rest: `Петко Каравелов` for `ул. Петко Каравелов`
/// or `ул. "Витоша`. Bulgarian mappers leave the word out of a street's
/// `name`: of the 94,349 named highways in Bulgaria (Overpass,
/// 2026-12-22), 274 start with `ул.` and 8,809 with `бул.`. `None` if
/// `street` doesn't start with the word.
fn without_bulgarian_street_type(street: &str) -> Option<&str> {
    let lower = street.to_lowercase();
    let word = ["улица", "ул."]
        .into_iter()
        .find(|w| lower.starts_with(w))?;
    let rest = &street[word.len()..];
    // `ул.Петко`, `ул. Петко`, `улица Петко`, but not `Улицаров`.
    if word == "улица" && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let name =
        rest.trim_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '„' | '“' | '”' | '.'));
    name.chars().any(char::is_alphabetic).then_some(name)
}

/// Whether `atp` is in Hungary: by its `addr:country`, or else by
/// where it lies.
fn is_hungary(atp: &Place) -> bool {
    in_country(atp, "HU")
}

/// Whether `atp` is in Bulgaria: by its `addr:country`, or else by
/// where it lies.
fn is_bulgaria(atp: &Place) -> bool {
    in_country(atp, "BG")
}

/// The ISO 3166-1 code of the country of `atp`, in capitals: by its
/// `addr:country` if that is a code, or else by where it lies; empty
/// if neither tells.
fn country_code(atp: &Place) -> String {
    let given = atp
        .tags
        .iter()
        .find(|(k, _)| k == "addr:country")
        .map(|(_, v)| v.trim())
        .filter(|v| v.len() == 2 && v.bytes().all(|b| b.is_ascii_alphabetic()));
    match given {
        Some(code) => code.to_ascii_uppercase(),
        None => {
            let ll = s2::latlng::LatLng::from(CellID(atp.s2_cell_id));
            country(ll.lng.deg(), ll.lat.deg()).map_or(String::new(), |c| c.code().to_string())
        }
    }
}

/// Whether `atp` is in the country of the ISO code `code`: by its
/// `addr:country`, or else by where it lies.
fn in_country(atp: &Place, code: &str) -> bool {
    match atp
        .tags
        .iter()
        .find(|(k, _)| k == "addr:country")
        .map(|(_, v)| v.trim())
        .filter(|v| !v.is_empty())
    {
        Some(given) => given.eq_ignore_ascii_case(code),
        None => {
            let ll = s2::latlng::LatLng::from(CellID(atp.s2_cell_id));
            country(ll.lng.deg(), ll.lat.deg()).is_some_and(|c| c.code() == code)
        }
    }
}

/// Whether the rules for Greek addresses apply to `atp`: whether it is
/// in Greece, by its `addr:country` or else by its location. See
/// "Greece" in `docs/notes/2026-12-11-address-formats.md`.
fn greek_rules(atp: &Place) -> bool {
    in_country(atp, "GR") || in_country(atp, "CY")
}

/// Whether `atp` is in Brazil or Portugal, by its `addr:country` or
/// else by its location.
fn in_brazil_or_portugal(atp: &Place) -> bool {
    in_country(atp, "BR") || in_country(atp, "PT")
}

/// Whether `atp` is in Latvia, by `addr:country` or by its location.
fn in_latvia(atp: &Place) -> bool {
    let ll = s2::latlng::LatLng::from(CellID(atp.s2_cell_id));
    in_country(atp, "LV") || country(ll.lng.deg(), ll.lat.deg()).is_some_and(|c| c.code() == "LV")
}

/// Whether `atp` is in Iceland, by its `addr:country` or by its
/// location, whatever its `addr:country` says: Iceland is an island,
/// and some spiders give its places another country, as
/// `insta_volt_gb` gives `GB`.
/// Whether `atp` is in Israel or Palestine, by `addr:country` or else
/// by its location.
fn in_israel(atp: &Place) -> bool {
    let ll = s2::latlng::LatLng::from(CellID(atp.s2_cell_id));
    ["IL", "PS"].iter().any(|code| in_country(atp, code))
        || country(ll.lng.deg(), ll.lat.deg()).is_some_and(|c| matches!(c.code(), "IL" | "PS"))
}

fn in_iceland(atp: &Place) -> bool {
    let ll = s2::latlng::LatLng::from(CellID(atp.s2_cell_id));
    in_country(atp, "IS") || country(ll.lng.deg(), ll.lat.deg()).is_some_and(|c| c.code() == "IS")
}

/// Whether `atp` is in Finland, by `addr:country` or else by its
/// location; Åland counts too.
fn in_sweden_or_norway(atp: &Place) -> bool {
    in_country(atp, "SE") || in_country(atp, "NO")
}

/// Whether `atp` is in Finland, Estonia, Sweden or Norway, whose
/// spiders give many streets without a house number, and join two
/// streets with `/`.
fn in_nordic_country(atp: &Place) -> bool {
    in_finland(atp) || in_country(atp, "EE") || in_sweden_or_norway(atp)
}

/// Whether `atp` is in Malaysia, Singapore, Brunei or Indonesia: by
/// its `addr:country`, or else by where it lies.
fn in_malay_country(atp: &Place) -> bool {
    ["MY", "SG", "BN", "ID"]
        .iter()
        .any(|code| in_country(atp, code))
}

/// Whether `atp` is in the Netherlands, Belgium or Luxembourg: by its
/// `addr:country`, or else by where it lies.
fn in_benelux(atp: &Place) -> bool {
    in_country(atp, "NL") || in_country(atp, "BE") || in_country(atp, "LU")
}

fn in_finland(atp: &Place) -> bool {
    in_country(atp, "FI") || in_country(atp, "AX")
}

/// Whether two slices of one line overlap.
fn overlaps(a: &str, b: &str) -> bool {
    let (a0, b0) = (a.as_ptr() as usize, b.as_ptr() as usize);
    a0 < b0 + b.len() && b0 < a0 + a.len()
}

/// Whether `atp` is in Czechia or Slovakia: by its `addr:country`, or
/// else by where it lies.
fn in_czechia_or_slovakia(atp: &Place) -> bool {
    match atp
        .tags
        .iter()
        .find(|(k, _)| k == "addr:country")
        .map(|(_, v)| v.trim())
        .filter(|v| !v.is_empty())
    {
        Some(code) => code.eq_ignore_ascii_case("CZ") || code.eq_ignore_ascii_case("SK"),
        None => {
            let ll = s2::latlng::LatLng::from(CellID(atp.s2_cell_id));
            country(ll.lng.deg(), ll.lat.deg()).is_some_and(|c| matches!(c.code(), "CZ" | "SK"))
        }
    }
}

/// Whether `atp` lies in the US or Canada.
fn in_us_or_canada(atp: &Place) -> bool {
    let ll = s2::latlng::LatLng::from(CellID(atp.s2_cell_id));
    country(ll.lng.deg(), ll.lat.deg()).is_some_and(|c| matches!(c.code(), "US" | "CA"))
}

/// Whether `name` says that it is a street, by a German street type at
/// its end (`Fabrikstrasse`, `Am Mühlweg`) or a French, Italian or
/// Polish one at its start (`Rue du Lac`, `Via Cantonale`, `ul.
/// Polna`). Some of OSM's
/// addresses put such a street into `addr:place`, but a village isn't
/// called that.
fn names_a_street(name: &str) -> bool {
    const ENDS: &[&str] = &[
        "straße", "strasse", "str.", "gasse", "weg", "platz", "allee",
    ];
    const STARTS: &[&str] = &[
        "rue ",
        "route ",
        "rte ",
        "chemin ",
        "ch. ",
        "avenue ",
        "av. ",
        "place ",
        "via ",
        "strada ",
        "piazza ",
        "vicolo ",
        "allée ",
        "allee ",
        "impasse ",
        "boulevard ",
        "bd ",
        "quai ",
        "square ",
        "cours ",
        "passage ",
        // Polish; `ul.` also without a space, as in `ul.Polna`.
        "ul.",
        "ulica ",
        "al. ",
        "aleja ",
        "aleje ",
        "pl. ",
        "plac ",
        "os. ",
        "osiedle ",
        "rondo ",
    ];
    let name = name.trim().to_lowercase();
    ENDS.iter().any(|e| name.ends_with(e)) || STARTS.iter().any(|s| name.starts_with(s))
}

/// Whether `housenumber` comes after `street`, unless ATP gave them
/// apart, in `addr:street` and `addr:housenumber`. In Germany, Austria
/// and Switzerland, a number before a name is a postcode, as `9500` in
/// `Kärntner Straße 34 - 9500 Villach`, not the house number of a
/// village. In France, where the house number comes first, any number
/// of fewer than five digits.
fn number_after_name(atp: &Place, street: &str, housenumber: &str) -> bool {
    let tag = |key: &str| {
        atp.tags
            .iter()
            .any(|(k, v)| k == key && !v.trim().is_empty())
    };
    if tag("addr:street") && tag("addr:housenumber") {
        return true;
    }
    // Both are slices of the same line.
    if housenumber.as_ptr() > street.as_ptr() {
        return true;
    }
    // In France, the number comes first, as in `3 LE HAUT BOIS`; a
    // postcode has five digits.
    is_france(atp) && housenumber.bytes().take_while(u8::is_ascii_digit).count() < 5
}

/// The one name that `names` give, `None` if none, `Some(None)` if
/// they give several.
fn unique_name(names: &mut dyn Iterator<Item = &str>) -> Option<Option<String>> {
    let mut found: Option<&str> = None;
    for name in names {
        if found.is_some_and(|f| f != name) {
            return Some(None);
        }
        found = Some(name);
    }
    found.map(|f| Some(f.to_string()))
}

/// Whether `atp` lies in a country where villages often number their
/// houses without streets, and OSM tags these addresses with
/// `addr:place` instead of `addr:street`: Austria, Germany, Switzerland
/// and Liechtenstein, Poland, and France for its lieux-dits. See "Germany,
/// Austria and Switzerland" and "France" in
/// `docs/notes/2026-12-11-address-formats.md`.
fn numbers_houses_by_place(atp: &Place) -> bool {
    let ll = s2::latlng::LatLng::from(CellID(atp.s2_cell_id));
    country(ll.lng.deg(), ll.lat.deg())
        .is_some_and(|c| matches!(c.code(), "AT" | "DE" | "CH" | "LI" | "FR" | "PL"))
}

/// Whether `atp` lies in Germany, Austria, Switzerland or
/// Liechtenstein, where German street names are common.
fn in_german_speaking_country(atp: &Place) -> bool {
    let ll = s2::latlng::LatLng::from(CellID(atp.s2_cell_id));
    country(ll.lng.deg(), ll.lat.deg())
        .is_some_and(|c| matches!(c.code(), "AT" | "DE" | "CH" | "LI"))
}

/// Whether `atp` is in France: by its `addr:country`, or else by where
/// it lies.
fn is_france(atp: &Place) -> bool {
    in_country(atp, "FR")
}

/// Whether `atp` is a post box (`amenity=post_box`).
fn is_post_box(atp: &Place) -> bool {
    atp.tags
        .iter()
        .any(|(k, v)| k == "amenity" && v == "post_box")
}

/// The units that ATP's `addr:unit` names, in lowercase: `22` for
/// `22` or `Shop 22`, `7` and `8` for `7;8` or `Shop 7 & 8`.
fn unit_values(value: &str) -> Vec<String> {
    let found = units(value, &[]);
    if found.is_empty() {
        value
            .split([';', ','])
            .map(|v| v.trim().to_lowercase())
            .filter(|v| !v.is_empty())
            .collect()
    } else {
        found
            .iter()
            .flat_map(|u| &u.values)
            .map(|v| v.to_lowercase())
            .collect()
    }
}

/// The floors that ATP's `addr:floor` names: `2` for `2`, `2nd Floor`
/// or `2. OG`, `0` and `1` for `0;1` or `Ground & 1st Floor`.
fn floor_values(value: &str) -> Vec<i32> {
    let found = floors(value, &[]);
    if found.is_empty() {
        value
            .split([';', ','])
            .filter_map(|v| v.trim().parse().ok())
            .collect()
    } else {
        found.into_iter().flat_map(|f| f.values).collect()
    }
}

/// The first `n` words of `s`, with what is between them: `General
/// Luna` for 2 in `General Luna Ermita Manila`. `None` if `s` has fewer
/// words, or `n` is 0.
fn word_prefix(s: &str, n: usize) -> Option<&str> {
    let last = s.split_whitespace().nth(n.checked_sub(1)?)?;
    let end = last.as_ptr() as usize - s.as_ptr() as usize + last.len();
    Some(&s[..end])
}

/// `cross` with a plural street type made singular, and that type, if
/// the street before it may share it: `High Street` and `Street` for
/// `High Streets` in `Cnr Lawes & High Streets`, `Oranje Street` and
/// `Street` for `Oranje Street` in `Cnr Phillip And Oranje Street`.
fn shared_street_type(cross: &str) -> (std::borrow::Cow<'_, str>, Option<&'static str>) {
    // Lowercase form, singular, and whether the form is plural.
    const TYPES: &[(&str, &str, bool)] = &[
        ("avenues", "Avenue", true),
        ("aves", "Ave", true),
        ("drives", "Drive", true),
        ("rds", "Rd", true),
        ("roads", "Road", true),
        ("streets", "Street", true),
        ("sts", "St", true),
        ("avenue", "Avenue", false),
        ("ave", "Ave", false),
        ("drive", "Drive", false),
        ("dr", "Dr", false),
        ("rd", "Rd", false),
        ("road", "Road", false),
        ("street", "Street", false),
        ("st", "St", false),
    ];
    let Some((head, last)) = cross.rsplit_once(' ') else {
        return (cross.into(), None);
    };
    let key = last.trim_end_matches('.').to_lowercase();
    match TYPES.iter().find(|(form, _, _)| *form == key) {
        Some((_, singular, true)) => (format!("{head} {singular}").into(), Some(singular)),
        Some((_, singular, false)) => (cross.into(), Some(singular)),
        None => (cross.into(), None),
    }
}

/// Whether `name` has both capital and small letters, as in
/// `Kiremitli`, but not `KİREMİTLİ` or `kiremitli`.
fn is_mixed_case(name: &str) -> bool {
    name.chars().any(char::is_lowercase) && name.chars().any(char::is_uppercase)
}

/// The first of `atp`'s `addr:street_address`, `addr:full` and
/// `addr:street` that names a Turkish neighbourhood.
fn turkish_neighbourhood_line(atp: &Place) -> Option<&str> {
    ["addr:street_address", "addr:full", "addr:street"]
        .iter()
        .filter_map(|key| atp.tags.iter().find(|(k, _)| k == key))
        .map(|(_, v)| v.as_str())
        .find(|v| turkish_neighbourhood(v).is_some())
}

/// The `addr:street` of an address on the road `name` at kilometre
/// `km` (as [tidy_milestone] gives it), if OSM writes such addresses
/// that way in the country of `atp`: `М-4 «Дон», 448-й километр`,
/// `Каширское шоссе, 85-й километр`. `None` elsewhere, where
/// `addr:street` is the road alone.
///
/// Russia, Ukraine, Belarus and Kazakhstan put the road and the
/// kilometre into `addr:street` (or `addr:place`), as their address
/// registers do, and hardly use `addr:milestone`; see "Roads and
/// kilometres in Cyrillic" in `docs/notes/2026-12-11-address-formats.md`.
/// The most common form is the road, a comma and the ordinal, as in
/// `МКАД, 78-й километр`, and the Ukrainian wiki asks for it too.
/// A road whose name is in quotes, such as `«Дон»`, gets its `ref`
/// first, as Russia's road signs give it. A road found by its `ref`
/// whose name near `atp` is a town's street, as `Трактовая улица` for
/// the `Р-402` through Ялуторовск, goes by the `ref`. The kilometre is
/// a whole number: `7.3` gives `7-й километр`. Kilometre 0 gets no
/// such street.
fn km_street(atp: &Place, name: &str, street_ref: Option<&str>, km: &str) -> Option<String> {
    const TOWN_STREET_WORDS: &[&str] = &[
        "бульвар",
        "вулиця",
        "переулок",
        "провулок",
        "проспект",
        "улица",
    ];
    let country = atp
        .tags
        .iter()
        .find(|(k, _)| k == "addr:country")
        .map_or("", |(_, v)| v.trim());
    let word = match country {
        "RU" | "KZ" => "километр",
        "UA" => "кілометр",
        // Belarus names its roads in Belarusian or Russian.
        "BY" if name.contains(['і', 'ў']) => "кіламетр",
        "BY" => "километр",
        _ => return None,
    };
    let whole = km.split('.').next().filter(|w| *w != "0")?;
    let town_street = name
        .split_whitespace()
        .any(|w| TOWN_STREET_WORDS.contains(&w.to_lowercase().as_str()));
    let road = match street_ref {
        Some(street_ref) if town_street => street_ref.to_string(),
        // `«Дон»`, but not `«М-4 Дон»`
        Some(street_ref)
            if name.starts_with(['«', '"', '\'', '“'])
                && !ref_keys(name).contains(&ref_key(street_ref)) =>
        {
            format!("{street_ref} {name}")
        }
        _ => name.to_string(),
    };
    Some(format!("{road}, {whole}-й {word}"))
}

/// `housenumber` as OSM writes it in the country of `atp`: in Russia,
/// Ukraine, Belarus, Kazakhstan and Bulgaria by [osm_house_number]
/// (`46 к1`, `53Б`, `57-Г`), elsewhere by [tidy_housenumber].
fn osm_housenumber(atp: &Place, housenumber: &str) -> String {
    let country = atp
        .tags
        .iter()
        .find(|(k, _)| k == "addr:country")
        .map_or("", |(_, v)| v.trim());
    if let Some(number) = without_thousands_dot(housenumber)
        && in_brazil_or_portugal(atp)
    {
        return number;
    }
    // `12.`, as Hungarian addresses write house numbers, which are
    // ordinals; OSM leaves out the dot.
    if is_hungary(atp)
        && let Some(number) = housenumber.trim().strip_suffix('.')
        && number.ends_with(|c: char| c.is_alphanumeric())
    {
        return tidy_housenumber(number);
    }
    // `230 A` as `230A`.
    if housenumber.contains(char::is_whitespace)
        && in_benelux(atp)
        && let Some(number) = benelux_house_number(housenumber)
    {
        return number;
    }
    // `24 გ` as `24გ`.
    if in_country(atp, "GE")
        && let Some(number) = georgian_house_number(housenumber)
    {
        return number;
    }
    // `52 א'` as `52א`.
    if let Some(number) = israeli_house_number(housenumber)
        && in_israel(atp)
    {
        return number;
    }
    // `40 to 42`, `172–176` as `40-42`, `172-176`.
    if in_country(atp, "AU") {
        return australian_house_number(&tidy_housenumber(housenumber));
    }
    osm_house_number(housenumber, country).unwrap_or_else(|| tidy_housenumber(housenumber))
}

/// `housenumber` without spaces around `-` and `/`, as OSM writes
/// ranges and fractions: `2 - 4` becomes `2-4`, `7 / 9` becomes `7/9`.
/// Other spaces, as in `1 a`, and letter case are kept.
fn tidy_housenumber(housenumber: &str) -> String {
    let mut out = String::with_capacity(housenumber.len());
    for part in housenumber.split_inclusive(['-', '/']) {
        let (body, sep) = match part.strip_suffix(['-', '/']) {
            Some(body) => (body, &part[body.len()..]),
            None => (part, ""),
        };
        let body = if out.is_empty() {
            body
        } else {
            body.trim_start()
        };
        out.push_str(if sep.is_empty() {
            body
        } else {
            body.trim_end()
        });
        out.push_str(sep);
    }
    out.trim().to_string()
}

/// How a found address compares with the matched OSM feature's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Agreement {
    Same,
    OtherStreet,
    OtherHousenumber,
}

/// Compares `found` with `osm`'s `addr:street` and `addr:housenumber`;
/// `None` if OSM lacks either.
pub(crate) fn compare<'t>(
    found: &[(String, String)],
    osm: impl Iterator<Item = (&'t str, &'t str)>,
) -> Option<Agreement> {
    let (mut street, mut housenumber) = (None, None);
    for (k, v) in osm {
        match k {
            "addr:street" => street = Some(v),
            "addr:housenumber" => housenumber = Some(v),
            _ => {}
        }
    }
    let (street, housenumber) = (street?, housenumber?);
    let get = |key: &str| {
        found
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    };
    if get("addr:street") != Some(street) {
        return Some(Agreement::OtherStreet);
    }
    if get("addr:housenumber").and_then(house_number) != house_number(housenumber) {
        return Some(Agreement::OtherHousenumber);
    }
    Some(Agreement::Same)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matchers::street::MATCH_KEY_VERSION;

    #[test]
    fn test_address_line() {
        let line = |tags: &[(&str, &str)]| {
            let tags: Vec<(String, String)> = tags
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            address_line(&tags).map(str::to_string)
        };
        let full = "台中市霧峰區六股路２９２號";
        // The street without its number, and the whole address.
        assert_eq!(
            line(&[("addr:street", "六股路"), ("addr:full", full)]).as_deref(),
            Some(full)
        );
        assert_eq!(
            line(&[
                ("addr:street", "Rue de Lyon"),
                ("addr:full", "12 Rue de Lyon, 75012 Paris"),
            ])
            .as_deref(),
            Some("12 Rue de Lyon, 75012 Paris")
        );
        assert_eq!(
            line(&[
                ("addr:street", "5th Avenue"),
                ("addr:street_address", "350 5th Avenue"),
                ("addr:full", "350 5th Avenue, New York, NY 10118"),
            ])
            .as_deref(),
            Some("350 5th Avenue")
        );
        // A line that doesn't hold the street, or no number but the
        // postcode.
        for other in [
            "12 Rue de Lyonnais, 75012 Paris",
            "Rue de Lyon, Paris",
            "12 Rue Bercy",
            "Rue de Lyon, Paris 75012",
        ] {
            assert_eq!(
                line(&[("addr:street", "Rue de Lyon"), ("addr:full", other)]).as_deref(),
                Some("Rue de Lyon"),
                "{other}"
            );
        }
        // A street with its number stays the line.
        assert_eq!(
            line(&[
                ("addr:street", "Hauptstr. 5"),
                ("addr:full", "Hauptstr. 5, 8001 Zürich"),
            ])
            .as_deref(),
            Some("Hauptstr. 5")
        );
        assert_eq!(
            line(&[("addr:full", "Hauptstr. 5, 8001 Zürich")]).as_deref(),
            Some("Hauptstr. 5, 8001 Zürich")
        );
        assert_eq!(
            line(&[("addr:street", "Hauptstr."), ("addr:housenumber", "5")]),
            None
        );
        assert_eq!(line(&[("addr:city", "Zürich")]), None);
    }

    fn place(lat: f64, lng: f64, tags: &[(&str, &str)]) -> Place {
        let coord = geo::Coord { x: lng, y: lat };
        Place::new(
            &coord,
            "test".to_string(),
            crate::matchers::MatchMask::SHOP,
            tags.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            &geo::Point::from(coord).into(),
            crate::utils::UtcTimestamp(
                time::UtcDateTime::from_unix_timestamp(1_770_000_000).unwrap(),
            ),
        )
        .unwrap()
    }

    fn table(dir: &std::path::Path, rows: &[(f64, f64, &str, &str)]) -> StreetTable<'static> {
        table_at(dir, "streets.table", rows)
    }

    fn table_at(
        dir: &std::path::Path,
        file: &str,
        rows: &[(f64, f64, &str, &str)],
    ) -> StreetTable<'static> {
        let rows: Vec<(u64, String, String)> = rows
            .iter()
            .map(|&(lat, lng, name, match_name)| {
                let cell = CellID::from(s2::latlng::LatLng::from_degrees(lat, lng))
                    .parent(STREET_CELL_LEVEL);
                (cell.0, name.to_string(), match_name.to_string())
            })
            .collect();
        let out = dir.join(file);
        StreetTable::create(rows.into_iter(), dir, &out, 1 << 20).unwrap()
    }

    #[test]
    fn test_estate_block() -> anyhow::Result<()> {
        use crate::tables::{AdminTableWriter, NameKind, NewAdminUnit};
        let dir = tempfile::tempdir()?;
        // Люлин 6 in Sofia, mapped as an area, and кв. Христо Ботев in
        // Varna, mapped as a node.
        let (lat, lng) = (42.71, 23.25);
        let path = dir.path().join("admin.table");
        let mut writer = AdminTableWriter::create(&path, MATCH_KEY_VERSION)?;
        let cell = CellID::from(s2::latlng::LatLng::from_degrees(lat, lng)).parent(10);
        writer.add(&NewAdminUnit {
            feature_id: 1,
            kind: "place=quarter",
            name: "ж.к. Люлин 6",
            reference: None,
            localized: &[],
            keys: &[
                ("люлин 6", NameKind::Current, "ж.к. Люлин 6"),
                ("ж к люлин 6", NameKind::Current, "ж.к. Люлин 6"),
            ],
            wikidata_id: None,
            iso3166_1: None,
            iso3166_2: None,
            claimed_by: &[],
            geometry: &geo::MultiPolygon::new(vec![geo::Polygon::new(
                geo::LineString::from(vec![
                    (lng - 0.01, lat - 0.01),
                    (lng + 0.01, lat - 0.01),
                    (lng + 0.01, lat + 0.01),
                    (lng - 0.01, lat + 0.01),
                    (lng - 0.01, lat - 0.01),
                ]),
                vec![],
            )]),
            covering: &[(cell, false)],
        })?;
        let (vlat, vlng) = (43.22, 27.89);
        let streets = Streets::new(
            None,
            Some(table_at(
                dir.path(),
                "neighbourhoods.table",
                &[(vlat, vlng, "кв. Христо Ботев", "кв. Христо Ботев")],
            )),
        )
        .with_admin(Some(writer.finish()?));
        let block =
            |lat, lng, line| streets.lookup(&place(lat, lng, &[("addr:street_address", line)]));
        let found = |place: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:place", place)])
        };
        assert_eq!(
            block(lat, lng, "ж.к. Люлин 6, бл. 612"),
            found("ж.к. Люлин 6", "бл. 612")
        );
        assert_eq!(
            block(lat, lng, "жк. Люлин 6, бл.612А"),
            found("ж.к. Люлин 6", "бл. 612А")
        );
        assert_eq!(block(lat, lng, "ж.к. Люлин 4, бл. 417"), Lookup::NoStreet);
        assert_eq!(
            block(vlat, vlng, "кв. Христо Ботев, бл. 3"),
            found("кв. Христо Ботев", "бл. 3")
        );
        assert_eq!(
            block(vlat, vlng, "жк Христо Ботев бл. 3 вх. А"),
            found("кв. Христо Ботев", "бл. 3")
        );
        assert_eq!(
            block(vlat + 1.0, vlng, "кв. Христо Ботев, бл. 3"),
            Lookup::NoStreet
        );
        Ok(())
    }

    #[test]
    fn test_microdistrict() -> anyhow::Result<()> {
        use crate::tables::{AdminTableWriter, NameKind, NewAdminUnit};
        let dir = tempfile::tempdir()?;
        // Almaty, where Коктем-2 is mapped by the `addr:place` of its
        // buildings, in two spellings, and a road is named after
        // Шугыла; Karaganda, where Степной-1 is a node that doesn't say
        // it is a microdistrict; Gubkinsky, where Аксай 4-й микрорайон
        // is a `place=quarter` area.
        let (lat, lng) = (43.2, 76.9);
        let (klat, klng) = (49.8, 73.1);
        let (glat, glng) = (64.43, 76.5);
        let near = |lat: f64, d: f64| lat + d;
        let path = dir.path().join("admin.table");
        let mut writer = AdminTableWriter::create(&path, MATCH_KEY_VERSION)?;
        let cell = CellID::from(s2::latlng::LatLng::from_degrees(glat, glng)).parent(10);
        writer.add(&NewAdminUnit {
            feature_id: 1,
            kind: "place=quarter",
            name: "Аксай 4-й микрорайон",
            reference: None,
            localized: &[],
            keys: &[(
                "аксаи 4 и микрораион",
                NameKind::Current,
                "Аксай 4-й микрорайон",
            )],
            wikidata_id: None,
            iso3166_1: None,
            iso3166_2: None,
            claimed_by: &[],
            geometry: &geo::MultiPolygon::new(vec![geo::Polygon::new(
                geo::LineString::from(vec![
                    (glng - 0.01, glat - 0.01),
                    (glng + 0.01, glat - 0.01),
                    (glng + 0.01, glat + 0.01),
                    (glng - 0.01, glat + 0.01),
                    (glng - 0.01, glat - 0.01),
                ]),
                vec![],
            )]),
            covering: &[(cell, false)],
        })?;
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[(lat, lng, "микрорайон Шугыла", "микрорайон Шугыла")],
            )),
            Some(table_at(
                dir.path(),
                "neighbourhoods.table",
                &[
                    (lat, lng, "Коктем 2-й микрорайон", "Коктем 2-й микрорайон"),
                    (
                        near(lat, 0.003),
                        lng,
                        "Коктем 2-й микрорайон",
                        "Коктем 2-й микрорайон",
                    ),
                    (lat, lng, "микрорайон Коктем-2", "микрорайон Коктем-2"),
                    (lat, lng, "Коктем-3", "Коктем-3"),
                    (klat, klng, "Степной-1", "Степной-1"),
                    (glat, glng, "12", "12"),
                ],
            )),
        )
        .with_admin(Some(writer.finish()?));
        let lookup =
            |lat, lng, line| streets.lookup(&place(lat, lng, &[("addr:street_address", line)]));
        let found = |key: &str, name: &str, number: &str| {
            tags(&[("addr:housenumber", number), (key, name)])
        };
        assert_eq!(
            lookup(lat, lng, "Алматы, Микрорайон Коктем-2 19"),
            found("addr:place", "Коктем 2-й микрорайон", "19")
        );
        assert_eq!(
            lookup(lat, lng, "Алматы, микрорайон Шугыла 340/35"),
            found("addr:street", "микрорайон Шугыла", "340/35")
        );
        assert_eq!(
            lookup(lat, lng, "Алматы, Микрорайон Коктем-4 1"),
            Lookup::NoStreet
        );
        assert_eq!(
            lookup(klat, klng, "Караганда, микрорайон Степной-1 17"),
            found("addr:place", "Степной-1", "17")
        );
        assert_eq!(
            lookup(glat, glng, "г Губкинский, Микрорайон Аксай-4 5"),
            found("addr:place", "Аксай 4-й микрорайон", "5")
        );
        assert_eq!(
            lookup(glat, glng, "г Губкинский, мкр 12 36"),
            Lookup::NoStreet,
            "a place called just `12` isn't the microdistrict"
        );
        assert_eq!(
            lookup(klat + 1.0, klng, "Караганда, микрорайон Степной-1 17"),
            Lookup::NoStreet
        );
        Ok(())
    }

    #[test]
    fn test_village() -> anyhow::Result<()> {
        use crate::tables::{AdminTableWriter, NameKind, NewAdminUnit};
        let dir = tempfile::tempdir()?;
        // Еганово, mapped as a `place=village` area; Мотяково, only as
        // a node; two nodes named Углово; and a street named Посёлок
        // Мелькомбината in Kansk.
        let (lat, lng) = (55.45, 38.2);
        let path = dir.path().join("admin.table");
        let mut writer = AdminTableWriter::create(&path, MATCH_KEY_VERSION)?;
        let cell = CellID::from(s2::latlng::LatLng::from_degrees(lat, lng)).parent(10);
        writer.add(&NewAdminUnit {
            feature_id: 1,
            kind: "place=village",
            name: "Еганово",
            reference: None,
            localized: &[],
            keys: &[("еганово", NameKind::Current, "Еганово")],
            wikidata_id: None,
            iso3166_1: None,
            iso3166_2: None,
            claimed_by: &[],
            geometry: &geo::MultiPolygon::new(vec![geo::Polygon::new(
                geo::LineString::from(vec![
                    (lng - 0.01, lat - 0.01),
                    (lng + 0.01, lat - 0.01),
                    (lng + 0.01, lat + 0.01),
                    (lng - 0.01, lat + 0.01),
                    (lng - 0.01, lat - 0.01),
                ]),
                vec![],
            )]),
            covering: &[(cell, false)],
        })?;
        let (mlat, mlng) = (55.9, 37.1);
        let (ulat, ulng) = (59.9, 30.6);
        let (klat, klng) = (56.2, 95.7);
        let fine = |lat, lng| {
            CellID::from(s2::latlng::LatLng::from_degrees(lat, lng))
                .parent(PLACE_FINE_LEVEL)
                .0
        };
        let rows = vec![
            (
                fine(mlat, mlng),
                "Мотяково".to_string(),
                "мотяково".to_string(),
            ),
            (fine(ulat, ulng), "Углово".to_string(), "углово".to_string()),
            (
                fine(ulat + 0.005, ulng),
                "Углово".to_string(),
                "углово".to_string(),
            ),
            (
                fine(ulat, ulng + 0.005),
                "посёлок Углово".to_string(),
                "поселок углово".to_string(),
            ),
        ];
        let streets = Streets::new(
            Some(table_at(
                dir.path(),
                "streets.table",
                &[(klat, klng, "посёлок Мелькомбината", "посёлок Мелькомбината")],
            )),
            None,
        )
        .with_admin(Some(writer.finish()?))
        .with_places(Some(StreetTable::create(
            rows.into_iter(),
            dir.path(),
            &dir.path().join("places"),
            1 << 20,
        )?));
        let lookup =
            |lat, lng, line| streets.lookup(&place(lat, lng, &[("addr:street_address", line)]));
        let found = |place: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:place", place)])
        };
        assert_eq!(
            lookup(lat, lng, "село Еганово, село Еганово 3М"),
            found("Еганово", "3М")
        );
        assert_eq!(
            lookup(mlat, mlng, "деревня Мотяково, Деревня Мотяково 6а"),
            found("Мотяково", "6а")
        );
        assert_eq!(
            lookup(mlat + 0.002, mlng, "д. Мотяково, 75с1"),
            found("Мотяково", "75с1")
        );
        assert_eq!(
            lookup(mlat, mlng, "деревня Мотяково, Деревня Мотяково с19"),
            found("Мотяково", "с19")
        );
        assert_eq!(
            lookup(mlat + 1.0, mlng, "деревня Мотяково, Деревня Мотяково 6а"),
            Lookup::NoStreet
        );
        // Two places named Углово nearby, spelled differently.
        assert_eq!(
            lookup(ulat, ulng, "посёлок Углово, Посёлок Углово 19а"),
            Lookup::NoStreet
        );
        assert_eq!(
            lookup(klat, klng, "Канск, Посёлок Мелькомбината 21а"),
            tags(&[
                ("addr:housenumber", "21а"),
                ("addr:street", "посёлок Мелькомбината")
            ])
        );
        let c = &streets.counts;
        assert_eq!(c.place.load(Ordering::Relaxed), 4);
        assert_eq!(c.place_as_street.load(Ordering::Relaxed), 1);
        assert_eq!(c.place_unknown.load(Ordering::Relaxed), 2);
        Ok(())
    }

    #[test]
    fn test_postcodes_and_places() -> anyhow::Result<()> {
        use crate::tables::{AdminTableWriter, NameKind, NewAdminUnit};
        let dir = tempfile::tempdir()?;
        // Schaffhausen, its canton and Switzerland, all around the
        // feature; and the neighbourhood Breite nearby, as a node.
        let (lat, lng) = (47.7, 8.63);
        let path = dir.path().join("admin.table");
        let mut writer = AdminTableWriter::create(&path, MATCH_KEY_VERSION)?;
        let cell = CellID::from(s2::latlng::LatLng::from_degrees(lat, lng)).parent(10);
        let square = geo::MultiPolygon::new(vec![geo::Polygon::new(
            geo::LineString::from(vec![
                (lng - 0.01, lat - 0.01),
                (lng + 0.01, lat - 0.01),
                (lng + 0.01, lat + 0.01),
                (lng - 0.01, lat + 0.01),
                (lng - 0.01, lat - 0.01),
            ]),
            vec![],
        )]);
        type Unit<'u> = (
            &'u str,
            &'u str,
            Option<&'u str>,
            &'u [(&'u str, NameKind, &'u str)],
        );
        let units: &[Unit] = &[
            (
                "admin_level=8",
                "Schaffhausen",
                None,
                &[("schaffhausen", NameKind::Current, "Schaffhausen")],
            ),
            (
                "admin_level=4",
                "Schaffhausen",
                Some("SH"),
                &[
                    ("schaffhausen", NameKind::Current, "Schaffhausen"),
                    ("sh", NameKind::Current, "SH"),
                ],
            ),
            (
                "admin_level=2",
                "Schweiz/Suisse/Svizzera/Svizra",
                None,
                &[
                    ("schweiz", NameKind::Current, "Schweiz"),
                    ("svizra", NameKind::Current, "Svizra"),
                ],
            ),
        ];
        for (i, (kind, name, reference, keys)) in units.iter().enumerate() {
            writer.add(&NewAdminUnit {
                feature_id: i as u64 + 1,
                kind,
                name,
                reference: *reference,
                localized: &[],
                keys,
                wikidata_id: None,
                iso3166_1: None,
                iso3166_2: None,
                claimed_by: &[],
                geometry: &square,
                covering: &[(cell, false)],
            })?;
        }
        let streets = Streets::new(
            Some(table_at(
                dir.path(),
                "streets.table",
                &[(lat, lng, "Weiherweg", "Weiherweg")],
            )),
            Some(table_at(
                dir.path(),
                "neighbourhoods.table",
                &[(lat, lng, "Breite", "Breite")],
            )),
        )
        .with_admin(Some(writer.finish()?))
        .with_places(Some({
            // Thayngen, a town that OSM maps as a node, 10 km away.
            let cell = CellID::from(s2::latlng::LatLng::from_degrees(47.746, 8.707))
                .parent(PLACE_COARSE_LEVEL);
            let rows = vec![(cell.0, "Thayngen".to_string(), "thayngen".to_string())];
            StreetTable::create(
                rows.into_iter(),
                dir.path(),
                &dir.path().join("places"),
                1 << 20,
            )?
        }));
        let address = |line: &str, extra: &[(&str, &str)]| {
            let mut t = vec![("addr:full", line)];
            t.extend_from_slice(extra);
            let a = streets
                .address(&place(lat, lng, &t), None::<std::iter::Empty<_>>)
                .expect("found");
            let postcode = a
                .tags
                .iter()
                .find(|(k, _)| k == "addr:postcode")
                .map(|(_, v)| v.clone());
            let unparsed: Vec<String> = a.unparsed.into_iter().map(|u| u.text).collect();
            (postcode, unparsed)
        };
        let none: Vec<String> = Vec::new();
        assert_eq!(
            address("Weiherweg 1, 8200 Schaffhausen, Switzerland", &[]),
            (Some("8200".into()), none.clone())
        );
        assert_eq!(
            address("Weiherweg 1, Breite, 8200 Schaffhausen SH, Svizra", &[]),
            (Some("8200".into()), none.clone())
        );
        assert_eq!(
            address("Weiherweg 1, 8240 Thayngen", &[]),
            (Some("8240".into()), none.clone())
        );
        // ATP's own postcode stays in ATP's tags; the line's, which
        // differs, is flagged as unparsed.
        assert_eq!(
            address(
                "Weiherweg 1, 8200 Schaffhausen",
                &[("addr:postcode", "8201")]
            ),
            (None, vec!["8200 Schaffhausen".to_string()])
        );
        assert_eq!(
            address(
                "Weiherweg 1, 8200 Schaffhausen",
                &[("addr:postcode", "8200")]
            ),
            (None, none.clone())
        );
        // Two postcodes: neither is taken.
        assert_eq!(
            address("Weiherweg 1, 8200 Schaffhausen, 8201", &[]),
            (
                None,
                vec!["8200 Schaffhausen".to_string(), "8201".to_string()]
            )
        );
        // Places only as whole words.
        assert_eq!(
            address("Weiherweg 1, Schaffhausen Mall", &[]),
            (None, vec!["Schaffhausen Mall".to_string()])
        );
        let c = &streets.counts;
        assert_eq!(c.postcode.load(Ordering::Relaxed), 3);
        assert_eq!(c.postcode_atp_other.load(Ordering::Relaxed), 1);
        assert_eq!(c.line_place.load(Ordering::Relaxed), 5);
        Ok(())
    }

    fn tags(found: &[(&str, &str)]) -> Lookup {
        Lookup::Found(
            found
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        )
    }

    #[test]
    fn test_lookup() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (47.1665, 8.5155);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Bahnhofstrasse", "Bahnhofstrasse"),
                    (lat, lng, "Industriestrasse", "Industriestrasse"),
                    (lat + 0.001, lng, "Industriestrasse", "Industriestrasse"),
                    (
                        lat,
                        lng,
                        "Rue de Boujean / Bözingenstrasse",
                        "Rue de Boujean",
                    ),
                    (lat, lng, "Poststrasse", "Poststrasse"),
                    (lat, lng, "Postweg", "Poststrasse"),
                    // Too far away.
                    (lat + 0.1, lng, "Seestrasse", "Seestrasse"),
                ],
            )),
            None,
        );
        let lookup = |t: &[(&str, &str)]| streets.lookup(&place(lat, lng, t));
        assert_eq!(
            lookup(&[("addr:street", "Bahnhofstr. 12")]),
            tags(&[
                ("addr:housenumber", "12"),
                ("addr:street", "Bahnhofstrasse")
            ])
        );
        assert_eq!(
            lookup(&[("addr:street", "Industriestr."), ("addr:housenumber", "3a")]),
            tags(&[
                ("addr:housenumber", "3a"),
                ("addr:street", "Industriestrasse")
            ])
        );
        assert_eq!(
            lookup(&[
                ("addr:street", "Industriestr. 3a"),
                ("addr:housenumber", "3A")
            ]),
            tags(&[
                ("addr:housenumber", "3A"),
                ("addr:street", "Industriestrasse")
            ])
        );
        assert_eq!(
            lookup(&[("addr:street_address", "Rue de Boujean 88")]),
            tags(&[
                ("addr:housenumber", "88"),
                ("addr:street", "Rue de Boujean / Bözingenstrasse")
            ])
        );
        assert_eq!(
            lookup(&[("addr:full", "Poststrasse 1, 6300 Zug")]),
            Lookup::Ambiguous
        );
        assert_eq!(lookup(&[("addr:street", "Seestrasse 4")]), Lookup::NoStreet);
        assert_eq!(
            lookup(&[("addr:street", "Bahnhofstrasse")]),
            Lookup::Unsplit
        );
        assert_eq!(
            lookup(&[("addr:street", "calle 76 49C esquina")]),
            Lookup::Corner
        );
        assert_eq!(lookup(&[("name", "Migros")]), Lookup::NoAddress);
    }

    #[test]
    fn test_lookup_addr_streets() {
        // https://github.com/brawer/osmdiffs/issues/1268
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (35.3871, -78.0055);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "US 70", "US 70"),
                    (lat, lng, "North Main Street", "North Main Street"),
                ],
            )),
            None,
        )
        .with_addr_streets(Some(table_at(
            dir.path(),
            "addr-streets.table",
            &[
                (lat, lng, "Highway 70 South", "Highway 70 South"),
                // The street-name index knows it as `North Main Street`.
                (lat, lng, "N Main St", "N Main St"),
                (lat, lng, "Peachtree Parkway", "Peachtree Parkway"),
                (lat, lng, "Peachtree Pkwy", "Peachtree Pkwy"),
                // Too far away.
                (lat + 0.1, lng, "Farm Road 12", "Farm Road 12"),
            ],
        )));
        let lookup = |t: &[(&str, &str)]| streets.lookup(&place(lat, lng, t));
        assert_eq!(
            lookup(&[("addr:street", "1801 Highway 70 South")]),
            tags(&[
                ("addr:housenumber", "1801"),
                ("addr:street", "Highway 70 South")
            ])
        );
        // The street-name index goes first.
        assert_eq!(
            lookup(&[("addr:street", "12 N MAIN ST")]),
            tags(&[
                ("addr:housenumber", "12"),
                ("addr:street", "North Main Street")
            ])
        );
        // Two spellings of OSM's addresses.
        assert_eq!(
            lookup(&[("addr:street", "5 Peachtree Pkwy")]),
            Lookup::Ambiguous
        );
        assert_eq!(
            lookup(&[("addr:street", "7 Farm Road 12")]),
            Lookup::NoStreet
        );
        assert_eq!(streets.counts.addr_street.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn test_lookup_highways() {
        // https://github.com/brawer/osmdiffs/issues/1270
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (35.3871, -78.0055);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "US 70", "US 70"),
                    (lat, lng, "NC 581", "NC 581"),
                    (lat, lng, "County Road 43", "County Road 43"),
                    (lat, lng, "US 13", "US 13"),
                    (lat, lng, "NC 13", "NC 13"),
                ],
            )),
            None,
        )
        .with_addr_streets(Some(table_at(
            dir.path(),
            "addr-streets.table",
            &[(lat, lng, "Highway 581 North", "Highway 581 North")],
        )));
        let lookup = |t: &[(&str, &str)]| streets.lookup(&place(lat, lng, t));
        assert_eq!(
            lookup(&[("addr:street", "1801 US HWY 70 W")]),
            tags(&[("addr:housenumber", "1801"), ("addr:street", "US 70")])
        );
        // As OSM's addresses spell it.
        assert_eq!(
            lookup(&[("addr:street", "12 State Rte 581")]),
            tags(&[
                ("addr:housenumber", "12"),
                ("addr:street", "Highway 581 North")
            ])
        );
        assert_eq!(
            lookup(&[("addr:street", "5 Cty Rd 43")]),
            tags(&[("addr:housenumber", "5"), ("addr:street", "County Road 43")])
        );
        // A US and a state highway with the same number.
        assert_eq!(
            lookup(&[("addr:street", "7 Highway 13")]),
            Lookup::Ambiguous
        );
        assert_eq!(lookup(&[("addr:street", "7 Route 71")]), Lookup::NoStreet);
        // `Cty Rd` already matches `County Road` word by word.
        assert_eq!(streets.counts.highway.load(Ordering::Relaxed), 2);
        // Only in the US and Canada.
        let (lat, lng) = (47.1665, 8.5155);
        let swiss = Streets::new(
            Some(table(dir.path(), &[(lat, lng, "US 70", "US 70")])),
            None,
        );
        assert_eq!(
            swiss.lookup(&place(lat, lng, &[("addr:street", "1801 US HWY 70")])),
            Lookup::NoStreet
        );
    }

    #[test]
    fn test_lookup_without_side() {
        // https://github.com/brawer/osmdiffs/issues/1271
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (36.10, -95.95);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (
                        lat,
                        lng,
                        "South Lewis Avenue East",
                        "South Lewis Avenue East",
                    ),
                    (lat, lng, "East 41st Street South", "East 41st Street South"),
                    (lat, lng, "Main Street North", "Main Street North"),
                    (lat, lng, "Main Street South", "Main Street South"),
                    (lat, lng, "Elm Street", "Elm Street"),
                ],
            )),
            None,
        );
        let lookup = |t: &[(&str, &str)]| streets.lookup(&place(lat, lng, t));
        assert_eq!(
            lookup(&[("addr:street", "1919 S Lewis Ave")]),
            tags(&[
                ("addr:housenumber", "1919"),
                ("addr:street", "South Lewis Avenue East")
            ])
        );
        assert_eq!(
            lookup(&[("addr:street", "10207 E 41st St")]),
            tags(&[
                ("addr:housenumber", "10207"),
                ("addr:street", "East 41st Street South")
            ])
        );
        // An address with a side that OSM's street doesn't have.
        assert_eq!(
            lookup(&[("addr:street", "4 Elm St W")]),
            tags(&[("addr:housenumber", "4"), ("addr:street", "Elm Street")])
        );
        assert_eq!(lookup(&[("addr:street", "8 Main St")]), Lookup::Ambiguous);
        assert_eq!(streets.counts.without_side.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn test_lookup_loose() {
        // https://github.com/brawer/osmdiffs/issues/1269
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (40.70, -73.90); // New York
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "South Walnut Street", "South Walnut Street"),
                    (lat, lng, "Division Street", "Division Street"),
                    (lat, lng, "12th Street North", "12th Street North"),
                    (lat, lng, "Main Street", "Main Street"),
                    (lat, lng, "West Main Street", "West Main Street"),
                    (lat, lng, "Elm Avenue", "Elm Avenue"),
                    (lat, lng, "Elm Road", "Elm Road"),
                ],
            )),
            None,
        );
        let lookup = |line: &str| streets.lookup(&place(lat, lng, &[("addr:street", line)]));
        let found = |street: &str| tags(&[("addr:housenumber", "1"), ("addr:street", street)]);
        assert_eq!(lookup("1 S Walnut"), found("South Walnut Street"));
        assert_eq!(lookup("1 W Division St"), found("Division Street"));
        assert_eq!(lookup("1 N 12TH ST"), found("12th Street North"));
        // Two streets fit.
        assert_eq!(lookup("1 E Main St"), Lookup::Ambiguous);
        assert_eq!(lookup("1 Elm"), Lookup::Ambiguous);
        // Another type isn't the same street.
        assert_eq!(lookup("1 Walnut Ave"), Lookup::NoStreet);
        assert_eq!(streets.counts.loose.load(Ordering::Relaxed), 3);
        // Found with other directions: maybe another street.
        let warnings = |line: &str| {
            streets
                .address(
                    &place(lat, lng, &[("addr:street", line)]),
                    None::<std::iter::Empty<_>>,
                )
                .expect("found")
                .warnings
        };
        assert_eq!(
            warnings("1 W Division St"),
            [Warning::new(DIRECTION_DIFFERS, vec!["W".to_string()])]
        );
        assert_eq!(
            warnings("1 Walnut St"),
            [Warning::new(DIRECTION_DIFFERS, vec![])]
        );
        assert!(warnings("1 N 12TH ST").is_empty());
        assert!(warnings("1 S Walnut St").is_empty());
    }

    #[test]
    fn test_lookup_french_order() {
        // https://github.com/brawer/osmdiffs/issues/1273
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (45.52, -73.58); // Montréal
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Rue Sherbrooke Ouest", "Rue Sherbrooke Ouest"),
                    (lat, lng, "Rue Sherbrooke Est", "Rue Sherbrooke Est"),
                    (lat, lng, "Boulevard Lemire", "Boulevard Lemire"),
                    (lat, lng, "Rue Saint-Denis", "Rue Saint-Denis"),
                    (lat, lng, "Rue Laurier", "Rue Laurier"),
                    (lat, lng, "Avenue Laurier", "Avenue Laurier"),
                ],
            )),
            None,
        );
        let lookup = |line: &str| streets.lookup(&place(lat, lng, &[("addr:street", line)]));
        let found = |street: &str| tags(&[("addr:housenumber", "1"), ("addr:street", street)]);
        assert_eq!(lookup("1 Lemire Blvd."), found("Boulevard Lemire"));
        assert_eq!(lookup("1 St-Denis Street"), found("Rue Saint-Denis"));
        assert_eq!(lookup("1 Sherbrooke St. W"), found("Rue Sherbrooke Ouest"));
        assert_eq!(lookup("1 Sherbrooke E"), found("Rue Sherbrooke Est"));
        // Two streets fit.
        assert_eq!(lookup("1 Laurier"), Lookup::Ambiguous);
        assert_eq!(streets.counts.french_order.load(Ordering::Relaxed), 4);
    }

    #[test]
    fn test_irish() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (52.66, -8.63); // Limerick
        let roads = [
            "Convent Street",
            "Dublin Road",
            "Castle Street Lower",
            "Opera Lane",
            "Gort Road",
            "Harold's Cross Road",
            "Brackernagh",
            "Ennis",
        ];
        let rows: Vec<(f64, f64, &str, &str)> = roads.iter().map(|n| (lat, lng, *n, *n)).collect();
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let address = |line: &str| {
            let atp = place(
                lat,
                lng,
                &[("addr:country", "IE"), ("addr:street_address", line)],
            );
            let a = streets.address(&atp, None::<std::iter::Empty<_>>)?;
            let tag = |key: &str| {
                a.tags
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone())
            };
            Some((tag("addr:street"), tag("addr:housenumber")))
        };
        let found = |street: &str, number: Option<&str>| {
            Some((Some(street.to_string()), number.map(str::to_string)))
        };
        assert_eq!(
            address(
                "LISTOWEL POST OFFICE, SUPERVALU SHOPPING CENTRE, CONVENT STREET, LISTOWEL, CO. KERRY"
            ),
            found("Convent Street", None)
        );
        assert_eq!(
            address("Costa Coffee, Lakelands Retail Park, Dublin Road, Cavan, Co. Cavan, H12 FW70"),
            found("Dublin Road", None)
        );
        assert_eq!(
            address("Bank of Ireland, 8 Lower Castle Street, Tralee, Co Kerry V92 XC66"),
            found("Castle Street Lower", Some("8"))
        );
        assert_eq!(
            address("Unit 13 Opera Lane, Cork, T12 XH98"),
            found("Opera Lane", None)
        );
        assert_eq!(address("Gort Road Ennis"), found("Gort Road", None));
        assert_eq!(
            address("245 Harolds Cross Rd, Dublin 6W"),
            found("Harold's Cross Road", Some("245"))
        );
        assert_eq!(address("Brackernagh"), found("Brackernagh", None));
        // The town isn't taken for a street.
        assert!(
            address("CLONROADMORE POST OFFICE, CLONROAD MORE, ENNIS, CO. CLARE")
                .is_none_or(|(street, _)| street.is_none())
        );
        assert_eq!(streets.counts.irish_split.load(Ordering::Relaxed), 7);
        assert_eq!(streets.counts.irish_respelled.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn test_australian() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (-27.47, 153.02); // Brisbane
        let roads = [
            "Creek Road",
            "Kent Way",
            "Miller Street",
            "Murray Street",
            "High Street",
            "Simpson Road",
            "Benjamin Way",
            "Deviation Road",
            "Horton Street",
            "Princes Highway",
            "Hampton Street",
        ];
        let rows: Vec<(f64, f64, &str, &str)> = roads.iter().map(|n| (lat, lng, *n, *n)).collect();
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let address = |line: &str| {
            let atp = place(
                lat,
                lng,
                &[("addr:country", "AU"), ("addr:street_address", line)],
            );
            let a = streets
                .address(&atp, None::<std::iter::Empty<_>>)
                .expect("found");
            let tag = |key: &str| {
                a.tags
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone())
            };
            let unparsed: Vec<String> = a.unparsed.iter().map(|u| u.text.clone()).collect();
            (
                tag("addr:street"),
                tag("addr:housenumber"),
                tag("addr:unit"),
                unparsed,
            )
        };
        let s = |v: &str| Some(v.to_string());
        let found = |street, number: Option<&str>, unit: Option<&str>, unparsed: &[&str]| {
            (
                s(street),
                number.map(str::to_string),
                unit.map(str::to_string),
                unparsed.iter().map(|u| u.to_string()).collect::<Vec<_>>(),
            )
        };
        assert_eq!(
            address("Shop 1122, Westfield Shopping Centre 1151 Creek Rd"),
            found(
                "Creek Road",
                Some("1151"),
                Some("Shop 1122"),
                &["Westfield Shopping Centre"]
            )
        );
        assert_eq!(
            address("Unit 7/24 Kent Way"),
            found("Kent Way", Some("24"), Some("Unit 7"), &[])
        );
        assert_eq!(
            address("Tenancy 1, 100 Miller Street"),
            found("Miller Street", Some("100"), Some("Tenancy 1"), &[])
        );
        assert_eq!(
            address("95 Murray St Gawler SA 5118 Australia"),
            found("Murray Street", Some("95"), None, &["Gawler"])
        );
        assert_eq!(
            address("Shop T40/533-555 High Street"),
            found("High Street", Some("533-555"), Some("Shop T40"), &[])
        );
        // `4/70` is unit 4 at number 70, but `163/165` a range.
        assert_eq!(
            address("4/70 Simpson Rd"),
            found("Simpson Road", Some("70"), Some("4"), &[])
        );
        assert_eq!(
            address("163/165, Hampton Street"),
            found("Hampton Street", Some("163/165"), None, &[])
        );
        assert_eq!(
            address("Shop 39A, Benjamin Way"),
            found("Benjamin Way", None, Some("Shop 39A"), &[])
        );
        assert_eq!(
            address("Lot 85 Deviation Road"),
            found("Deviation Road", None, None, &["Lot 85"])
        );
        assert_eq!(
            address("Shop 47/48 Port Central S/C 40 to 42 Horton Street"),
            found(
                "Horton Street",
                Some("40-42"),
                Some("Shop 47"),
                &["48 Port Central S/C"]
            )
        );
        assert_eq!(
            address("391 395 Princes Highway"),
            found("Princes Highway", Some("391-395"), None, &[])
        );
        assert_eq!(streets.counts.australian_split.load(Ordering::Relaxed), 9);
        assert_eq!(
            streets
                .counts
                .australian_street_only
                .load(Ordering::Relaxed),
            2
        );
        assert_eq!(streets.counts.australian_unit.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn test_iranian() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (35.70, 51.40); // Tehran
        let roads = [
            "خیابان معلم",
            "میدان امام حسین",
            "شهید بهشتی",
            "بلوار جام جم",
            "میدان فرهنگیان",
            "خیابان ۱۷ شهریور",
            "بلوار امام خمینی",
            "خیابان حافظ",
            "بلوار حافظ",
        ];
        let rows: Vec<(f64, f64, &str, &str)> = roads.iter().map(|n| (lat, lng, *n, *n)).collect();
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let address = |line: &str| {
            let atp = place(lat, lng, &[("addr:country", "IR"), ("addr:full", line)]);
            let a = streets.address(&atp, None::<std::iter::Empty<_>>)?;
            let tag = |key: &str| {
                a.tags
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone())
            };
            let unparsed: Vec<String> = a.unparsed.iter().map(|u| u.text.clone()).collect();
            Some((tag("addr:street"), tag("addr:housenumber"), unparsed))
        };
        let found = |street: &str, number: Option<&str>, unparsed: &[&str]| {
            Some((
                Some(street.to_string()),
                number.map(str::to_string),
                unparsed.iter().map(|u| u.to_string()).collect::<Vec<_>>(),
            ))
        };
        assert_eq!(
            address("میدان امام حسین، خیابان معلم، جنب آموزشگاه شاهد"),
            found(
                "خیابان معلم",
                None,
                &["میدان امام حسین", "جنب آموزشگاه شاهد"]
            )
        );
        assert_eq!(
            address("خیابان بهشتی، نبش کوچه 7، پلاک ۱۲۶"),
            found("شهید بهشتی", Some("126"), &["نبش کوچه 7"])
        );
        assert_eq!(
            address("خیابان جام جم، روبروی پارک جام جم"),
            found("بلوار جام جم", None, &["روبروی پارک جام جم"])
        );
        assert_eq!(
            address("ابتدای خیابان 17 شهریور"),
            found("خیابان ۱۷ شهریور", None, &[])
        );
        assert_eq!(
            address("بلوار امام خمینی بعد از مصلی امام"),
            found("بلوار امام خمینی", None, &["بعد از مصلی امام"])
        );
        // A square is no boulevard.
        assert_eq!(address("بلوار فرهنگیان").and_then(|a| a.0), None);
        assert_eq!(streets.counts.iranian_street.load(Ordering::Relaxed), 5);
        assert_eq!(
            streets.counts.iranian_housenumber.load(Ordering::Relaxed),
            1
        );
        assert_eq!(streets.counts.iranian_loose.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn test_lookup_colombian() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (4.65, -74.06); // Bogotá
        let roads = [
            "Calle 53",
            "Carrera 8",
            "Calle 19 A",
            "Avenida Carrera 7",
            "Calle 26",
            "Carrera 43A",
            "Calle 10",
        ];
        let rows: Vec<(f64, f64, &str, &str)> = roads.iter().map(|n| (lat, lng, *n, *n)).collect();
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let lookup = |line: &str| {
            let tags = [("addr:country", "CO"), ("addr:street_address", line)];
            streets.lookup(&place(lat, lng, &tags))
        };
        let found = |street: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:street", street)])
        };
        assert_eq!(lookup("Calle 53 # 8-25"), found("Calle 53", "8-25"));
        assert_eq!(lookup("CR 8 10 06"), found("Carrera 8", "10-06"));
        assert_eq!(
            lookup("Calle 19A No. 72 - 57"),
            found("Calle 19 A", "72-57")
        );
        assert_eq!(
            lookup("Cra 7 # 153A - 08"),
            found("Avenida Carrera 7", "153A-08")
        );
        assert_eq!(
            lookup("AC 26 No. 62-47 LC 3-62"),
            found("Calle 26", "62-47")
        );
        assert_eq!(
            lookup("MANGO TESORO Cra 43A # 1A Sur-45 Local 3006"),
            found("Carrera 43A", "1A Sur-45")
        );
        // Not `calle` and `10`, as the general rules would have it.
        assert_eq!(lookup("Calle 10 # 6-17"), found("Calle 10", "6-17"));
        // Split, but no such street nearby.
        assert_eq!(lookup("Calle 99 # 52-50"), Lookup::NoStreet);
        assert_eq!(streets.counts.colombian.load(Ordering::Relaxed), 7);
        assert_eq!(
            streets.counts.colombian_other_name.load(Ordering::Relaxed),
            3
        );
        assert_eq!(
            streets.counts.colombian_no_street.load(Ordering::Relaxed),
            1
        );
    }

    #[test]
    fn test_lookup_romanian() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (44.43, 26.10); // Bucharest
        let roads = [
            "Strada Henri Ford",
            "Strada 9 Mai",
            "Bulevardul 1 Decembrie 1918",
            "Bulevardul Tudor Vladimirescu",
            "Calea lui Traian",
            "Strada Aurel Vlaicu",
            "Strada Școlii",
            "Strada Grădinarilor",
            "Bulevardul Unirii",
            "Strada Unirii",
            "Strada Fermei",
            "Strada Principală",
            "Piața Libertății",
            "Strada Libertății",
        ];
        let rows: Vec<(f64, f64, &str, &str)> = roads.iter().map(|n| (lat, lng, *n, *n)).collect();
        let addrs = [(lat, lng, "Drumul Fermei", "Drumul Fermei")];
        let single = [(lat, lng, "Strada Kossuth Lajos", "Strada Kossuth Lajos")];
        let streets = Streets::new(Some(table(dir.path(), &rows)), None)
            .with_addr_streets(Some(table_at(dir.path(), "addr.table", &addrs)))
            .with_single_addr_streets(Some(table_at(dir.path(), "single.table", &single)));
        let lookup = |line: &str, city: Option<&str>| {
            let mut tags = vec![("addr:country", "RO"), ("addr:street_address", line)];
            tags.extend(city.map(|c| ("addr:city", c)));
            streets.lookup(&place(lat, lng, &tags))
        };
        let found = |street: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:street", street)])
        };
        assert_eq!(
            lookup("Str. Henri Ford, Nr. 29", None),
            found("Strada Henri Ford", "29")
        );
        assert_eq!(
            lookup("Str. 9 Mai, Nr. 25, Parter", None),
            found("Strada 9 Mai", "25")
        );
        assert_eq!(
            lookup("Bd. 1 Decembrie 1918, Nr. 56", None),
            found("Bulevardul 1 Decembrie 1918", "56")
        );
        assert_eq!(
            lookup("Bld. 1 Decembrie 1918 47 A", None),
            found("Bulevardul 1 Decembrie 1918", "47A")
        );
        // Another type, two types, none.
        assert_eq!(
            lookup("Str. Tudor Vladimirescu, nr. 115", None),
            found("Bulevardul Tudor Vladimirescu", "115")
        );
        assert_eq!(
            lookup(
                "Str. Calea lui Traian 82, Ramnicul Valcea, Jud. Valcea",
                None
            ),
            found("Calea lui Traian", "82")
        );
        assert_eq!(
            lookup("Aurel Vlaicu nr 218", None),
            found("Strada Aurel Vlaicu", "218")
        );
        // The type as written first; with two types, the second.
        assert_eq!(
            lookup("Bd-ul Unirii, Nr. 232, Buzau, Jud. Buzau", None),
            found("Bulevardul Unirii", "232")
        );
        assert_eq!(
            lookup("Str. Drumul Fermei, Nr. 28", None),
            found("Drumul Fermei", "28")
        );
        assert_eq!(
            lookup("Str. Kossuth Lajos, Nr. 12B", None),
            found("Strada Kossuth Lajos", "12B")
        );
        // Two streets of other types fit.
        assert_eq!(lookup("Int. Libertatii 4", None), Lookup::NoStreet);
        assert_eq!(
            lookup("Str. Scolii FN", None),
            tags(&[("addr:street", "Strada Școlii"), ("nohousenumber", "yes")])
        );
        assert_eq!(
            lookup("Str. Gradinarilor, Bl. R1, Sc. A, Ap.2", None),
            tags(&[("addr:street", "Strada Grădinarilor")])
        );
        assert_eq!(
            lookup(
                "Moisei, Principala 397, Nr., Cod postal. 437195",
                Some("Moisei")
            ),
            found("Strada Principală", "397")
        );
        // The town, as Ship & Go starts its lines.
        assert_eq!(
            lookup("Unirii, 32, Cod postal. 537130", Some("Unirii")),
            Lookup::NoStreet
        );
    }

    #[test]
    fn test_lookup_greek() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (37.98, 23.73); // Athens
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Λεωφόρος Κηφισίας", "Λεωφόρος Κηφισίας"),
                    (lat, lng, "Εγνατία", "Εγνατία"),
                    (lat, lng, "Μιχαήλ Καραολή", "Μιχαήλ Καραολή"),
                    (lat, lng, "Ομήρου", "Ομήρου"),
                    (lat, lng, "Ακτή Μιαούλη", "Ακτή Μιαούλη"),
                    (lat, lng, "Μιαούλη", "Μιαούλη"),
                    (lat, lng, "Ηρώων Πολυτεχνείου", "Ηρώων Πολυτεχνείου"),
                    (lat, lng, "Γλάδστωνος", "Γλάδστωνος"),
                    (lat, lng, "Σοφοκλέους", "Σοφοκλέους"),
                    (lat, lng, "Βικέλα", "Βικέλα"),
                    (lat, lng, "Πάροδος Ούλαφ Πάλμε", "Πάροδος Ούλαφ Πάλμε"),
                    (lat, lng, "Λέρου", "Λέρου"),
                    (lat, lng, "Αγίου Γεωργίου", "Αγίου Γεωργίου"),
                    (lat, lng, "Σπάρτης", "Σπάρτης"),
                    (lat, lng, "Λεωνίδου", "Λεωνίδου"),
                    (lat, lng, "Πατησίων", "Πατησίων"),
                    (lat, lng, "Κωνσταντίνου Καραμανλή", "Κωνσταντίνου Καραμανλή"),
                    (
                        lat,
                        lng,
                        "Εθνική Οδός Καρδίτσας - Αθήνας",
                        "Εθνική Οδός Καρδίτσας - Αθήνας",
                    ),
                    (
                        lat,
                        lng,
                        "Αθήνα - Θεσσαλονίκη - Εύζωνοι",
                        "Αθήνα - Θεσσαλονίκη - Εύζωνοι",
                    ),
                ],
            )),
            None,
        )
        .with_addr_streets(Some(table_at(
            dir.path(),
            "addr-streets.table",
            // OSM's addresses on the avenue leave out `Λεωφόρος`.
            &[(lat, lng, "Κηφισίας", "Κηφισίας")],
        )));
        let lookup = |line: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:street", line), ("addr:country", "GR")],
            ))
        };
        let found =
            |hn: &str, street: &str| tags(&[("addr:housenumber", hn), ("addr:street", street)]);
        // `ΚΗΦΙΣΙΑΣ` lowercases to `κηφισιασ`, with a final `σ`.
        assert_eq!(
            lookup("ΛΕΩΦ. ΚΗΦΙΣΙΑΣ 142"),
            found("142", "Λεωφόρος Κηφισίας")
        );
        assert_eq!(lookup("Εγνατίας 156"), found("156", "Εγνατία"));
        assert_eq!(lookup("Μ. Καραολή 48"), found("48", "Μιχαήλ Καραολή"));
        assert_eq!(lookup("Καραολή 48"), found("48", "Μιχαήλ Καραολή"));
        assert_eq!(lookup("OMIROU 69"), found("69", "Ομήρου"));
        assert_eq!(lookup("Πειραιώς 76Α"), Lookup::NoStreet);
        assert_eq!(lookup("Ομήρου 76Α"), found("76Α", "Ομήρου"));
        assert_eq!(lookup("Ακτής Μιαούλη 65"), found("65", "Ακτή Μιαούλη"));
        assert_eq!(lookup("ΟΥΛΑΦ ΠΑΛΜΕ 49"), Lookup::NoStreet);
        assert_eq!(
            lookup("Ηρώων Πολυτεχνείου 59 & Γλάδστωνος 2"),
            tags(&[
                ("addr:housenumber", "59"),
                ("addr:street", "Ηρώων Πολυτεχνείου"),
                ("addr:street:corner", "Γλάδστωνος"),
            ])
        );
        assert_eq!(
            lookup("ΣΟΦΟΚΛΕΟΥΣ & ΒΙΚΕΛΑ 1"),
            tags(&[
                ("addr:housenumber", "1"),
                ("addr:street", "Βικέλα"),
                ("addr:street:corner", "Σοφοκλέους"),
            ])
        );
        assert_eq!(streets.counts.greek_corner.load(Ordering::Relaxed), 2);

        // https://github.com/brawer/osmdiffs/issues/1311
        let milestone =
            |km: &str, street: &str| tags(&[("addr:milestone", km), ("addr:street", street)]);
        assert_eq!(
            lookup("5ο χλμ ΕΟ Καρδίτσας - Αθηνών"),
            milestone("5", "Εθνική Οδός Καρδίτσας - Αθήνας")
        );
        assert_eq!(
            lookup("110 ΧΛΜ ΑΘΗΝΩΝ-ΘΕΣΣΑΛΟΝΙΚΗΣ"),
            milestone("110", "Αθήνα - Θεσσαλονίκη - Εύζωνοι")
        );
        assert_eq!(
            lookup("Nat.Road Karditsas-Athinon 5th km."),
            milestone("5", "Εθνική Οδός Καρδίτσας - Αθήνας")
        );
        assert_eq!(streets.counts.greek_road.load(Ordering::Relaxed), 3);
        // `addr:street` and `addr:housenumber` apart.
        let apart = streets.lookup(&place(
            lat,
            lng,
            &[
                ("addr:street", "Ε.Ο. Καρδίτσας - Αθηνών"),
                ("addr:housenumber", "4,5 χλμ"),
                ("addr:country", "GR"),
            ],
        ));
        assert_eq!(apart, milestone("4.5", "Εθνική Οδός Καρδίτσας - Αθήνας"));
        // A town after the house number, a corner after it, and a
        // number glued to the street.
        assert_eq!(lookup("ΛΕΡΟΥ 9 ΠΕΡΙΣΤΕΡΙ"), found("9", "Λέρου"));
        assert_eq!(
            lookup("Αγίου Γεωργίου 9 και Σπάρτης"),
            tags(&[
                ("addr:housenumber", "9"),
                ("addr:street", "Αγίου Γεωργίου"),
                ("addr:street:corner", "Σπάρτης"),
            ])
        );
        assert_eq!(
            lookup("ΚΩΝ/ΝΟΥ ΚΑΡΑΜΑΝΛΗ146"),
            found("146", "Κωνσταντίνου Καραμανλή")
        );
        // A town before the street, and the street's other name in
        // brackets.
        assert_eq!(lookup("ΛΑΜΙΑ - ΛΕΩΝΙΔΟΥ 9"), found("9", "Λεωνίδου"));
        assert_eq!(
            lookup("28ης Οκτωβρίου (Πατησίων) 107"),
            found("107", "Πατησίων")
        );

        // Cyprus writes its addresses the same way, but Turkey doesn't.
        let lookup_in = |country: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:street", "Εγνατίας 156"), ("addr:country", country)],
            ))
        };
        assert_eq!(lookup_in("CY"), found("156", "Εγνατία"));
        assert_eq!(lookup_in("TR"), Lookup::NoStreet);
    }

    #[test]
    fn test_side_warnings() {
        // https://github.com/brawer/osmdiffs/issues/1271
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (51.04, -114.05); // Calgary
        let here =
            CellID::from(s2::latlng::LatLng::from_degrees(lat, lng)).parent(STREET_CELL_LEVEL);
        // Two cells away: too far for the lookup, near enough to warn.
        let away = s2::latlng::LatLng::from(here.edge_neighbors()[0].edge_neighbors()[0]);
        let (far_lat, far_lng) = (away.lat.deg(), away.lng.deg());
        // Ways 1 to 4.
        let rows: Vec<(u64, String, String, u64)> = [
            (lat, lng, "Memorial Drive NE"),
            (lat, lng, "Main Street S"),
            (far_lat, far_lng, "Main Street SE"),
            (lat, lng, "Lake Bonavista Drive SE"),
        ]
        .iter()
        .enumerate()
        .map(|(i, &(lat, lng, name))| {
            let cell =
                CellID::from(s2::latlng::LatLng::from_degrees(lat, lng)).parent(STREET_CELL_LEVEL);
            (
                cell.0,
                name.to_string(),
                name.to_string(),
                10 * i as u64 + 12,
            )
        })
        .collect();
        let out = dir.path().join("streets.table");
        let table =
            StreetTable::create_with_elements(rows.into_iter(), dir.path(), &out, 1 << 20).unwrap();
        let streets = Streets::new(Some(table), None);
        let warnings = |line: &str| {
            let p = place(lat, lng, &[("addr:street_address", line)]);
            streets
                .address(&p, None::<std::iter::Empty<_>>)
                .map(|a| a.warnings)
        };
        assert_eq!(
            warnings("2836 Memorial Drive, SE"),
            Some(vec![Warning::new(SIDE_CONFLICT, vec!["SE".to_string()])])
        );
        assert_eq!(
            warnings("2700 Main Street"),
            Some(vec![Warning::new(SIDE_NEARBY, vec!["way/3".to_string()])])
        );
        assert_eq!(warnings("12 Lake Bonavista Dr"), Some(vec![]));
        // A direction in a name, not the street's side.
        assert_eq!(warnings("12 Lake Bonavista Dr, West Mall"), Some(vec![]));
        // The address names the side.
        assert_eq!(warnings("2700 Main St S"), Some(vec![]));
    }

    #[test]
    fn test_tidy_housenumber() {
        assert_eq!(tidy_housenumber("2 - 4"), "2-4");
        assert_eq!(tidy_housenumber("7 / 9"), "7/9");
        assert_eq!(tidy_housenumber("15-17"), "15-17");
        assert_eq!(tidy_housenumber("1 a"), "1 a");
        assert_eq!(tidy_housenumber("12B"), "12B");
    }

    #[test]
    fn test_lookup_without_table() {
        let streets = Streets::new(None, None);
        let p = place(47.0, 8.0, &[("addr:street", "Bahnhofstr. 12")]);
        assert_eq!(streets.lookup(&p), Lookup::NoStreet);
    }

    #[test]
    fn test_address_counts_agreement() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (47.1665, 8.5155);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[(lat, lng, "Bahnhofstrasse", "Bahnhofstrasse")],
            )),
            None,
        );
        let p = place(lat, lng, &[("addr:street", "Bahnhofstr. 12")]);
        let osm = |t: &'static [(&'static str, &'static str)]| Some(t.iter().copied());
        streets.address(
            &p,
            osm(&[
                ("addr:street", "Bahnhofstrasse"),
                ("addr:housenumber", "12"),
            ]),
        );
        streets.address(
            &p,
            osm(&[("addr:street", "Poststrasse"), ("addr:housenumber", "12")]),
        );
        streets.address(
            &p,
            osm(&[
                ("addr:street", "Bahnhofstrasse"),
                ("addr:housenumber", "14"),
            ]),
        );
        streets.address(&p, osm(&[("addr:street", "Bahnhofstrasse")]));
        let c = &streets.counts;
        assert_eq!(c.found.load(Ordering::Relaxed), 4);
        assert_eq!(c.osm_same.load(Ordering::Relaxed), 1);
        assert_eq!(c.osm_other_street.load(Ordering::Relaxed), 1);
        assert_eq!(c.osm_other_housenumber.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn test_neighbourhood() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (41.0255, 28.9744);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[(lat, lng, "Atatürk Caddesi", "Atatürk Caddesi")],
            )),
            Some(table_at(
                dir.path(),
                "neighbourhoods.table",
                &[
                    (lat, lng, "KİREMİTLİ", "KİREMİTLİ"),
                    (lat, lng, "Kiremitli Mah.", "Kiremitli Mah."),
                    (lat + 0.01, lng, "Kiremitli Mah.", "Kiremitli Mah."),
                    (lat, lng, "Sarıgazi Mahallesi", "Sarıgazi Mahallesi"),
                    (lat, lng, "SARIGAZİ MAHALLESİ", "SARIGAZİ MAHALLESİ"),
                    // Too far away.
                    (lat + 0.1, lng, "Uzak Mahallesi", "Uzak Mahallesi"),
                    (lat, lng, "Yeni Mahalle", "Yeni Mahalle"),
                    (lat + 0.01, lng, "Yeni Mahalle", "Yeni Mahalle"),
                    (lat, lng, "Yeni Mahallesi", "Yeni Mahallesi"),
                    (lat, lng, "FEVZİ ÇAKMAK MAH.", "FEVZİ ÇAKMAK MAH."),
                    (lat, lng, "armutalan mahallesi", "armutalan mahallesi"),
                    (
                        lat,
                        lng,
                        "Emi\u{0307}netti\u{0307}n",
                        "Emi\u{0307}netti\u{0307}n",
                    ),
                    (lat, lng, "Eminettin Mah.", "Eminettin Mah."),
                ],
            )),
        );
        let address = |line: &str, osm: &'static [(&'static str, &'static str)]| {
            let p = place(lat, lng, &[("addr:street_address", line)]);
            let address = streets.address(&p, Some(osm.iter().copied()));
            let unparsed: Vec<String> = address
                .iter()
                .flat_map(|a| &a.unparsed)
                .map(|u| u.text.clone())
                .collect();
            if line.starts_with("Uzak") {
                assert_eq!(unparsed, ["Uzak Mah."], "{line}");
            } else {
                assert!(unparsed.is_empty(), "{line}: {unparsed:?}");
            }
            address.map(|a| a.tags)
        };
        let found = |n: &str| {
            Some(vec![
                ("addr:housenumber".to_string(), "12".to_string()),
                ("addr:neighbourhood".to_string(), n.to_string()),
                ("addr:street".to_string(), "Atatürk Caddesi".to_string()),
            ])
        };
        assert_eq!(
            address(
                "KİREMİTLİ MAH. Atatürk Cad. No:12",
                &[("addr:neighbourhood", "Kiremitli Mah.")]
            ),
            found("Kiremitli Mahallesi")
        );
        assert_eq!(
            address(
                "Sarigazi Mh. Atatürk Cad. No:12",
                &[("addr:neighbourhood", "Merkez Mahallesi")]
            ),
            found("Sarıgazi Mahallesi")
        );
        assert_eq!(
            address("Yeni Mahallesi Atatürk Cad. No:12", &[]),
            found("Yeni Mahalle")
        );
        assert_eq!(
            address("Fevziçakmak Mh. Atatürk Cad. No:12", &[]),
            found("Fevzi Çakmak Mahallesi")
        );
        assert_eq!(
            address("Armutalan Mah. Atatürk Cad. No:12", &[]),
            found("Armutalan Mahallesi")
        );
        assert_eq!(
            address("EMİNETTİN MH. Atatürk Cad. No:12", &[]),
            found("Eminettin Mahallesi")
        );
        assert_eq!(
            address("Uzak Mah. Atatürk Cad. No:12", &[]),
            Some(vec![
                ("addr:housenumber".to_string(), "12".to_string()),
                ("addr:street".to_string(), "Atatürk Caddesi".to_string()),
            ])
        );
        let c = &streets.counts;
        let get = |a: &AtomicU64| a.load(Ordering::Relaxed);
        assert_eq!(get(&c.neighbourhood_found), 6);
        assert_eq!(get(&c.neighbourhood_unknown), 1);
        assert_eq!(get(&c.osm_same_neighbourhood), 1);
        assert_eq!(get(&c.osm_other_neighbourhood), 1);
    }

    #[test]
    fn test_korean() {
        let dir = tempfile::tempdir().unwrap();
        // Gangnam, Seoul.
        let (lat, lng) = (37.50, 127.03);
        let streets = Streets::new(
            Some(table_at(
                dir.path(),
                "streets.table",
                &[
                    (lat, lng, "선부로", "선부로"),
                    (lat, lng, "효령로55길", "효령로55길"),
                    (lat, lng, "고양시청로", "고양시청로"),
                    (lat, lng, "1100로", "1100로"),
                    // Too far away.
                    (lat + 0.1, lng, "반포대로", "반포대로"),
                ],
            )),
            None,
        );
        let address = |atp: &[(&str, &str)]| {
            let mut tags = vec![("addr:country", "KR")];
            tags.extend_from_slice(atp);
            let p = place(lat, lng, &tags);
            streets
                .address(&p, None::<std::iter::Empty<(&str, &str)>>)
                .map(|a| {
                    (
                        a.tags,
                        a.unparsed.into_iter().map(|u| u.text).collect::<Vec<_>>(),
                    )
                })
        };
        let tags = |found: &[(&str, &str)]| {
            found
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<Vec<_>>()
        };
        let (found, unparsed) =
            address(&[("addr:full", "경기도 안산시 단원구 선부로 223 1층 101호")]).unwrap();
        assert_eq!(
            found,
            tags(&[
                ("addr:floor", "1"),
                ("addr:housenumber", "223"),
                ("addr:street", "선부로"),
            ])
        );
        // Without admin units nearby in this test, the province, city
        // and district stay unparsed, and so does the unit.
        assert_eq!(unparsed, ["경기도 안산시 단원구", "101호"]);
        // A space before the side road's number.
        let (found, _) = address(&[("addr:full", "서울특별시 서초구 효령로 55길 65")]).unwrap();
        assert_eq!(
            found,
            tags(&[("addr:housenumber", "65"), ("addr:street", "효령로55길")])
        );
        // The same apart, as Mercedes-Benz gives it.
        let (found, _) = address(&[
            ("addr:street", "서초구 효령로 55길"),
            ("addr:housenumber", "65"),
        ])
        .unwrap();
        assert_eq!(
            found,
            tags(&[("addr:housenumber", "65"), ("addr:street", "효령로55길")])
        );
        let (found, unparsed) = address(&[(
            "addr:full",
            "경기 고양시 덕양구 고양시청로 13-8 (주교동, 원광빌딩)",
        )])
        .unwrap();
        assert_eq!(
            found,
            tags(&[("addr:housenumber", "13-8"), ("addr:street", "고양시청로")])
        );
        assert_eq!(unparsed, ["경기 고양시 덕양구", "주교동", "원광빌딩"]);
        // ATP's own floor wins.
        let (found, _) = address(&[
            ("addr:full", "제주특별자치도 제주시 1100로 3348 지하1층"),
            ("addr:floor", "2"),
        ])
        .unwrap();
        assert_eq!(
            found,
            tags(&[("addr:housenumber", "3348"), ("addr:street", "1100로")])
        );
        // Not nearby, a lot number, and a fused floor.
        assert_eq!(
            address(&[("addr:full", "서울특별시 서초구 반포대로 58")]),
            None
        );
        assert_eq!(
            address(&[("addr:full", "경기도 시흥시 신천동 712-7")]),
            None
        );
        assert_eq!(
            address(&[("addr:full", "경기도 안산시 단원구 선부로 2231층")]),
            None
        );
        let c = &streets.counts;
        let get = |a: &AtomicU64| a.load(Ordering::Relaxed);
        assert_eq!(get(&c.korea_found), 5);
        assert_eq!(get(&c.korea_floor), 1);
        assert_eq!(get(&c.korea_no_street), 1);
        assert_eq!(get(&c.korea_unsplit), 2);
    }

    #[test]
    fn test_taiwanese() {
        let dir = tempfile::tempdir().unwrap();
        // Xindian, New Taipei.
        let (lat, lng) = (24.97, 121.54);
        let streets = Streets::new(
            Some(table_at(
                dir.path(),
                "streets.table",
                &[
                    (lat, lng, "安康路三段", "安康路三段"),
                    (lat, lng, "臺灣大道三段", "臺灣大道三段"),
                    (lat + 0.01, lng, "臺灣大道三段", "臺灣大道三段"),
                    (lat, lng, "台灣大道三段", "台灣大道三段"),
                    (lat, lng, "暖暖街", "暖暖街"),
                    (lat, lng, "康路", "康路"),
                    // Too far away.
                    (lat + 0.1, lng, "中正路", "中正路"),
                ],
            )),
            // The `addr:place` of OSM's addresses without a street.
            Some(table_at(
                dir.path(),
                "neighbourhoods.table",
                &[
                    (lat, lng, "新社", "新社"),
                    (lat, lng, "大王村", "大王村"),
                    (lat, lng, "社", "社"),
                    (lat, lng, "15", "15"),
                ],
            )),
        )
        // OSM's addresses, with the lane in `addr:street`, and one
        // with the city and district too.
        .with_addr_streets(Some(table_at(
            dir.path(),
            "addr-streets.table",
            &[
                (lat, lng, "暖暖街379巷", "暖暖街379巷"),
                (lat, lng, "新北市新店區安康路三段", "新北市新店區安康路三段"),
            ],
        )));
        let address = |line: &str, atp: &[(&str, &str)]| {
            let mut tags = vec![("addr:country", "TW"), ("addr:full", line)];
            tags.extend_from_slice(atp);
            let p = place(lat, lng, &tags);
            streets
                .address(&p, None::<std::iter::Empty<(&str, &str)>>)
                .map(|a| {
                    (
                        a.tags,
                        a.unparsed.into_iter().map(|u| u.text).collect::<Vec<_>>(),
                    )
                })
        };
        let tags = |found: &[(&str, &str)]| {
            found
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<Vec<_>>()
        };
        let (found, unparsed) = address("新北市新店區安康路3段41號1樓", &[]).unwrap();
        assert_eq!(
            found,
            tags(&[
                ("addr:floor", "1"),
                ("addr:housenumber", "41"),
                ("addr:street", "安康路三段"),
            ])
        );
        assert_eq!(unparsed, ["新北市新店區"]);
        // `臺灣大道` in more cells than `台灣大道`.
        let (found, _) = address("台中市西屯區台灣大道３段２９２號", &[]).unwrap();
        assert_eq!(
            found,
            tags(&[("addr:housenumber", "292"), ("addr:street", "臺灣大道三段")])
        );
        // The lane as OSM's addresses have it, and one that they don't.
        let (found, _) = address("基隆市暖暖區暖暖街３７９巷33之1號", &[]).unwrap();
        assert_eq!(
            found,
            tags(&[
                ("addr:housenumber", "33之1"),
                ("addr:street", "暖暖街379巷")
            ])
        );
        let (found, _) = address("暖暖街３７９巷33號之1", &[]).unwrap();
        assert_eq!(
            found,
            tags(&[
                ("addr:housenumber", "33"),
                ("addr:street", "暖暖街379巷"),
                ("addr:unit", "1"),
            ])
        );
        let (found, _) = address("暖暖街12巷5弄2號B1", &[]).unwrap();
        assert_eq!(
            found,
            tags(&[
                ("addr:floor", "B1"),
                ("addr:housenumber", "2"),
                ("addr:street", "暖暖街12巷5弄"),
            ])
        );
        // ATP's own floor stays.
        let (found, unparsed) = address("安康路三段41號2樓", &[("addr:floor", "3")]).unwrap();
        assert!(!found.iter().any(|(k, _)| k == "addr:floor"));
        assert_eq!(unparsed, ["2樓"]);
        // No street, but a place that OSM's addresses have.
        let (found, unparsed) = address("台東縣東河鄉都蘭村46鄰新社24號", &[]).unwrap();
        assert_eq!(
            found,
            tags(&[("addr:housenumber", "24"), ("addr:place", "新社")])
        );
        assert_eq!(unparsed, ["台東縣東河鄉都蘭村"]);
        let (found, _) = address("臺東縣太麻里鄉大王村276-13號", &[]).unwrap();
        assert_eq!(
            found,
            tags(&[("addr:housenumber", "276-13"), ("addr:place", "大王村")])
        );
        // A street that OSM doesn't have nearby.
        assert_eq!(address("台北市中正區中正路1號", &[]), None);
        let get = |a: &AtomicU64| a.load(Ordering::Relaxed);
        assert_eq!(get(&streets.counts.taiwan_found), 8);
        assert_eq!(get(&streets.counts.taiwan_place), 2);
        assert_eq!(get(&streets.counts.taiwan_lane_added), 1);
        assert_eq!(get(&streets.counts.taiwan_no_street), 1);
    }

    #[test]
    fn test_japanese() {
        let dir = tempfile::tempdir().unwrap();
        // Fukuroi, Shizuoka.
        let (lat, lng) = (34.785, 137.903);
        let streets = Streets::new(
            None,
            Some(table_at(
                dir.path(),
                "neighbourhoods.table",
                &[
                    (lat, lng, "上山梨", "上山梨"),
                    (lat, lng, "上山梨四丁目", "上山梨四丁目"),
                    (lat + 0.01, lng, "上山梨四丁目", "上山梨四丁目"),
                    (lat, lng, "上山梨4丁目", "上山梨4丁目"),
                    (lat, lng, "山梨四丁目", "山梨四丁目"),
                    (lat, lng, "1丁目", "1丁目"),
                    (lat, lng, "大山町", "大山町"),
                    // Too far away.
                    (lat + 0.1, lng, "高尾町", "高尾町"),
                ],
            )),
        )
        // OSM's addresses on block 1 of 上山梨四丁目, with the chōme
        // written apart, and on block 7 of 大山町.
        .with_house_numbers(Some(table_at(
            dir.path(),
            "house-numbers.table",
            &[
                (lat, lng, "上山梨4丁目", "1"),
                (lat, lng, "大山町", "7"),
                (lat + 0.1, lng, "上山梨四丁目", "2"),
            ],
        )));
        let address = |line: &str, osm: &'static [(&'static str, &'static str)]| {
            let p = place(lat, lng, &[("addr:country", "JP"), ("addr:full", line)]);
            streets.address(&p, Some(osm.iter().copied())).map(|a| {
                (
                    a.tags,
                    a.unparsed.into_iter().map(|u| u.text).collect::<Vec<_>>(),
                )
            })
        };
        let found = |n: &str, block: &str, house: &str| {
            vec![
                ("addr:block_number".to_string(), block.to_string()),
                ("addr:housenumber".to_string(), house.to_string()),
                ("addr:neighbourhood".to_string(), n.to_string()),
            ]
        };
        let (tags, unparsed) = address(
            "静岡県袋井市上山梨４丁目１番１号",
            &[("addr:block_number", "1"), ("addr:housenumber", "1")],
        )
        .unwrap();
        assert_eq!(tags, found("上山梨四丁目", "1", "1"));
        assert_eq!(unparsed, ["静岡県袋井市"]);
        let (tags, _) = address(
            "静岡県袋井市上山梨4丁目12番3号　ABCビル",
            &[("addr:block_number", "１２"), ("addr:housenumber", "4")],
        )
        .unwrap();
        assert_eq!(tags, found("上山梨四丁目", "12", "3"));
        let (tags, _) = address(
            "静岡県袋井市上山梨4丁目12番3号",
            &[("addr:block_number", "12番"), ("addr:housenumber", "３号")],
        )
        .unwrap();
        assert_eq!(tags, found("上山梨四丁目", "12", "3"));
        let (tags, _) = address("袋井市大山町5番6号", &[]).unwrap();
        assert_eq!(tags, found("大山町", "5", "6"));
        // Short forms, on a block that OSM has an address on.
        let (tags, unparsed) = address("静岡県袋井市上山梨４丁目１－１", &[]).unwrap();
        assert_eq!(tags, found("上山梨四丁目", "1", "1"));
        assert_eq!(unparsed, ["静岡県袋井市"]);
        let (tags, _) = address("袋井市上山梨4-1-23 2F", &[]).unwrap();
        let mut with_floor = found("上山梨四丁目", "1", "23");
        with_floor.push(("addr:floor".to_string(), "2".to_string()));
        with_floor.sort();
        assert_eq!(tags, with_floor);
        // ... but not on another block, nor in another chōme, nor
        // without a chōme, where they may be land lots.
        assert_eq!(address("袋井市上山梨4-2-1", &[]), None);
        assert_eq!(address("袋井市上山梨3-1-1", &[]), None);
        assert_eq!(address("袋井市大山町7-1", &[]), None);
        assert_eq!(address("静岡県袋井市上山梨２８２６番地", &[]), None);
        // A district that OSM doesn't know nearby, nor its chōme.
        assert_eq!(address("静岡県袋井市高尾町1番2号", &[]), None);
        assert_eq!(address("静岡県袋井市本町1丁目2番3号", &[]), None);
        let c = &streets.counts;
        let get = |a: &AtomicU64| a.load(Ordering::Relaxed);
        assert_eq!(get(&c.japan_found), 4);
        assert_eq!(get(&c.japan_found_short), 2);
        assert_eq!(get(&c.japan_short_unconfirmed), 1);
        assert_eq!(get(&c.japan_short_no_district), 1);
        assert_eq!(get(&c.japan_no_numbers), 2);
        assert_eq!(get(&c.japan_no_district), 2);
        assert_eq!(get(&c.osm_same_block), 2);
        assert_eq!(get(&c.osm_other_block), 1);
    }

    #[test]
    fn test_turkish_street_only() -> anyhow::Result<()> {
        use crate::tables::{AdminTableWriter, NameKind, NewAdminUnit};
        let dir = tempfile::tempdir()?;
        let (lat, lng) = (40.2155, 28.9744);
        // Turkey maps its neighbourhoods as `admin_level=8` boundaries.
        let path = dir.path().join("admin.table");
        let mut writer = AdminTableWriter::create(&path, MATCH_KEY_VERSION)?;
        let cell = CellID::from(s2::latlng::LatLng::from_degrees(lat, lng)).parent(10);
        writer.add(&NewAdminUnit {
            feature_id: 1,
            kind: "admin_level=8",
            name: "Sakarya Mahallesi",
            reference: None,
            localized: &[],
            keys: &[("sakarya mahallesi", NameKind::Current, "Sakarya Mahallesi")],
            wikidata_id: None,
            iso3166_1: None,
            iso3166_2: None,
            claimed_by: &[],
            geometry: &geo::MultiPolygon::new(vec![geo::Polygon::new(
                geo::LineString::from(vec![
                    (lng - 0.01, lat - 0.01),
                    (lng + 0.01, lat - 0.01),
                    (lng + 0.01, lat + 0.01),
                    (lng - 0.01, lat + 0.01),
                    (lng - 0.01, lat - 0.01),
                ]),
                vec![],
            )]),
            covering: &[(cell, false)],
        })?;
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Uludağ Caddesi", "Uludağ Caddesi"),
                    (lat, lng, "Barbaros Caddesi", "Barbaros Caddesi"),
                ],
            )),
            None,
        )
        .with_admin(Some(writer.finish()?));
        let address = |line: &str| {
            let p = place(lat, lng, &[("addr:street_address", line)]);
            streets
                .address(&p, None::<std::iter::Empty<(&str, &str)>>)
                .map(|a| a.tags)
        };
        let owned = |tags: &[(&str, &str)]| {
            Some(
                tags.iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(
            address("Görükle Beldesi Sakarya Mahallesi Uludağ Cad."),
            owned(&[
                ("addr:neighbourhood", "Sakarya Mahallesi"),
                ("addr:street", "Uludağ Caddesi"),
            ])
        );
        assert_eq!(
            address("SAKARYA MAH. BARBAROS CADDE Sİ NO:28"),
            owned(&[
                ("addr:housenumber", "28"),
                ("addr:neighbourhood", "Sakarya Mahallesi"),
                ("addr:street", "Barbaros Caddesi"),
            ])
        );
        assert_eq!(
            address("Başka Mah. Uludağ Caddesi"),
            owned(&[("addr:street", "Uludağ Caddesi")])
        );
        assert_eq!(address("Başka Mah. Bilinmeyen Caddesi"), None);
        let c = &streets.counts;
        assert_eq!(c.neighbourhood_from_admin.load(Ordering::Relaxed), 2);
        Ok(())
    }

    #[test]
    fn test_czech() {
        let dir = tempfile::tempdir().unwrap();
        // Plzeň, with Nepomucká street; Stankovany in Slovakia, whose
        // houses OSM numbers by `addr:place`; and Holice, whose name
        // only a street has.
        let (lat, lng) = (49.72, 13.38);
        let (slat, slng) = (49.13, 19.17);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Nepomucká", "Nepomucká"),
                    (lat, lng, "Veleslavínova", "Veleslavínova"),
                    (lat, lng, "Antona Bernoláka", "Antona Bernoláka"),
                ],
            )),
            Some(table_at(
                dir.path(),
                "neighbourhoods.table",
                &[(slat, slng, "Stankovany", "stankovany")],
            )),
        );
        let lookup = |lat, lng, country: &str, line: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:country", country), ("addr:street_address", line)],
            ))
        };
        assert_eq!(
            lookup(lat, lng, "CZ", "Nepomucká 122/10"),
            tags(&[
                ("addr:conscriptionnumber", "122"),
                ("addr:housenumber", "122/10"),
                ("addr:street", "Nepomucká"),
                ("addr:streetnumber", "10"),
            ])
        );
        assert_eq!(
            lookup(lat, lng, "CZ", "Nepomucká 12"),
            tags(&[("addr:housenumber", "12"), ("addr:street", "Nepomucká")])
        );
        assert_eq!(
            lookup(lat, lng, "CZ", "Veleslavínova č.p. 293"),
            tags(&[
                ("addr:conscriptionnumber", "293"),
                ("addr:housenumber", "293"),
                ("addr:street", "Veleslavínova"),
            ])
        );
        assert_eq!(
            lookup(slat, slng, "SK", "Stankovany 133"),
            tags(&[
                ("addr:conscriptionnumber", "133"),
                ("addr:housenumber", "133"),
                ("addr:place", "Stankovany"),
            ])
        );
        assert_eq!(
            lookup(slat, slng, "SK", "Stankovany, Stankovany 133"),
            tags(&[
                ("addr:conscriptionnumber", "133"),
                ("addr:housenumber", "133"),
                ("addr:place", "Stankovany"),
            ])
        );
        assert_eq!(
            lookup(slat, slng, "SK", "133, 03492 Stankovany"),
            tags(&[
                ("addr:conscriptionnumber", "133"),
                ("addr:housenumber", "133"),
                ("addr:place", "Stankovany"),
            ])
        );
        assert_eq!(
            lookup(lat, lng, "CZ", "A. Bernoláka 55"),
            tags(&[
                ("addr:housenumber", "55"),
                ("addr:street", "Antona Bernoláka")
            ])
        );
        assert_eq!(
            lookup(lat, lng, "CZ", "Nepomucká ul. 5"),
            tags(&[("addr:housenumber", "5"), ("addr:street", "Nepomucká")])
        );
        assert_eq!(
            lookup(lat, lng, "CZ", "Praha 10, Záběhlice, Nepomucká 3328/46"),
            tags(&[
                ("addr:conscriptionnumber", "3328"),
                ("addr:housenumber", "3328/46"),
                ("addr:street", "Nepomucká"),
                ("addr:streetnumber", "46"),
            ])
        );
        // A postcode before the town is no house number.
        assert_eq!(
            lookup(slat, slng, "SK", "03492 Stankovany, Nepomucká 5"),
            Lookup::NoStreet
        );
        // Not where OSM's addresses don't use the village's name.
        assert_eq!(lookup(lat, lng, "CZ", "Holice 457"), Lookup::NoStreet);
        // Not outside Czechia and Slovakia.
        assert_eq!(lookup(slat, slng, "PL", "Stankovany 133"), Lookup::NoStreet);
        assert_eq!(
            lookup(lat, lng, "PL", "Nepomucká 122/10"),
            tags(&[("addr:housenumber", "122/10"), ("addr:street", "Nepomucká")])
        );
        let p = place(
            slat,
            slng,
            &[
                ("addr:country", "SK"),
                ("addr:street_address", "Stankovany č. p. 133"),
            ],
        );
        let address = streets.address(&p, None::<std::iter::Empty<(&str, &str)>>);
        assert_eq!(
            address.map(|a| (a.tags.len(), a.unparsed)),
            Some((3, Vec::new())),
            "č. p. counts as understood"
        );
        let c = &streets.counts;
        assert_eq!(c.czech_place.load(Ordering::Relaxed), 4);
        assert_eq!(c.czech_numbers.load(Ordering::Relaxed), 2);
        assert_eq!(c.czech_tail.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn test_poland() {
        let dir = tempfile::tempdir().unwrap();
        // Kraków, and Kamionka Wielka, a village whose houses OSM
        // numbers by `addr:place`.
        let (lat, lng) = (50.06, 19.94);
        let (vlat, vlng) = (49.59, 20.79);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Henryka Sienkiewicza", "Henryka Sienkiewicza"),
                    (lat, lng, "Aleja Wojska Polskiego", "Aleja Wojska Polskiego"),
                    (lat, lng, "Konstytucji 3 Maja", "Konstytucji 3 Maja"),
                    (lat, lng, "Adama Mickiewicza", "Adama Mickiewicza"),
                    (
                        lat,
                        lng,
                        "Aleja Adama Mickiewicza",
                        "Aleja Adama Mickiewicza",
                    ),
                    (lat, lng, "Floriańska", "Floriańska"),
                ],
            )),
            Some(table_at(
                dir.path(),
                "neighbourhoods.table",
                &[(vlat, vlng, "Kamionka Wielka", "kamionka wielka")],
            )),
        );
        let lookup = |lat, lng, line: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:country", "PL"), ("addr:street_address", line)],
            ))
        };
        let street = |street: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:street", street)])
        };
        assert_eq!(
            lookup(lat, lng, "ul. Sienkiewicza 14"),
            street("Henryka Sienkiewicza", "14")
        );
        assert_eq!(
            lookup(lat, lng, "Wojska Polskiego 86"),
            street("Aleja Wojska Polskiego", "86")
        );
        assert_eq!(
            lookup(lat, lng, "ul. 3-go Maja 4"),
            street("Konstytucji 3 Maja", "4")
        );
        assert_eq!(
            lookup(vlat, vlng, "Kamionka Wielka 714"),
            tags(&[
                ("addr:housenumber", "714"),
                ("addr:place", "Kamionka Wielka")
            ])
        );
        // `Mickiewicza` may be either street.
        assert_eq!(lookup(lat, lng, "ul. Mickiewicza 1"), Lookup::Ambiguous);
        // A postcode is no house number.
        assert_eq!(
            lookup(vlat, vlng, "Kamionka Wielka b/n, Kamionka Wielka 33-334"),
            Lookup::NoStreet
        );
        // Flat 4 in house 20, but a house on two lots.
        let address = |line: &str| {
            let p = place(
                lat,
                lng,
                &[("addr:country", "PL"), ("addr:street_address", line)],
            );
            streets
                .address(&p, None::<std::iter::Empty<(&str, &str)>>)
                .map(|a| a.tags)
        };
        let has = |line: &str, key: &str, value: &str| {
            address(line).is_some_and(|t| t.iter().any(|(k, v)| k == key && v == value))
        };
        assert!(has("Floriańska 20/4", "addr:housenumber", "20"));
        assert!(has("Floriańska 20/4", "addr:unit", "4"));
        assert!(has("Floriańska 48/50", "addr:housenumber", "48/50"));
        let c = &streets.counts;
        assert_eq!(c.polish_street.load(Ordering::Relaxed), 3);
        assert_eq!(c.polish_postcode.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn test_india() {
        let dir = tempfile::tempdir().unwrap();
        // Mumbai.
        let (lat, lng) = (19.23, 72.86);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Dattapada Road", "Dattapada Road"),
                    (lat, lng, "Bangalore-Mysore Road", "Bangalore-Mysore Road"),
                    (lat, lng, "16th Main Road", "16th Main Road"),
                    (lat, lng, "Mahatma Gandhi Road", "Mahatma Gandhi Road"),
                    (lat, lng, "Ernakulam", "Ernakulam"),
                ],
            )),
            None,
        );
        let tags = |country: &str, line: &str| {
            streets
                .address(
                    &place(
                        lat,
                        lng,
                        &[("addr:country", country), ("addr:street_address", line)],
                    ),
                    None::<std::iter::Empty<_>>,
                )
                .map(|a| {
                    a.tags
                        .into_iter()
                        .filter(|(k, _)| k == "addr:street" || k == "addr:housenumber")
                        .collect::<Vec<_>>()
                })
        };
        let found = |found: &[(&str, &str)]| {
            Some(
                found
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(
            tags(
                "IN",
                "Shop No. 1, Espee Tower, Dattapada Road, Borivali East"
            ),
            found(&[("addr:street", "Dattapada Road")])
        );
        assert_eq!(
            tags("IN", "No 96/3, Bangalore Mysore Road"),
            found(&[
                ("addr:housenumber", "96/3"),
                ("addr:street", "Bangalore-Mysore Road")
            ])
        );
        assert_eq!(
            tags("IN", "953, 16th Main, BTM, 2nd Stage"),
            found(&[
                ("addr:housenumber", "953"),
                ("addr:street", "16th Main Road")
            ])
        );
        // A landmark's street isn't the place's own.
        assert_eq!(tags("IN", "Ground Floor, Near Dattapada Road"), None);
        // The postcode is no house number, so `Ernakulam` is no street.
        assert_eq!(
            tags(
                "IN",
                "Kandamkulathy Towers, Mahatma Gandhi Road, Ernakulam - 682011"
            ),
            found(&[("addr:street", "Mahatma Gandhi Road")])
        );
        // Not outside India.
        assert_eq!(
            tags(
                "LK",
                "Shop No. 1, Espee Tower, Dattapada Road, Borivali East"
            ),
            None
        );
    }

    #[test]
    fn test_india_localities() {
        let dir = tempfile::tempdir().unwrap();
        // Delhi.
        let (lat, lng) = (28.65, 77.12);
        let streets = Streets::new(
            Some(table(dir.path(), &[(lat, lng, "Ring Road", "Ring Road")])),
            Some(table_at(
                dir.path(),
                "neighbourhoods.table",
                &[(lat, lng, "Rajouri Garden", "rajouri garden")],
            )),
        );
        let lookup = |line: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:country", "IN"), ("addr:street_address", line)],
            ))
        };
        assert_eq!(
            lookup("Q-27, RAJOURI GARDEN, WEST DELHI"),
            tags(&[("addr:suburb", "Rajouri Garden")])
        );
        assert_eq!(lookup("C Block, Shop 5, Unknown Nagar"), Lookup::Unsplit);
        let address = |line: &str| {
            streets
                .address(
                    &place(
                        lat,
                        lng,
                        &[("addr:country", "IN"), ("addr:street_address", line)],
                    ),
                    None::<std::iter::Empty<(&str, &str)>>,
                )
                .map(|a| a.tags)
        };
        let found = address("17-A, Ring Road, Rajouri Garden").unwrap();
        assert!(found.contains(&("addr:street".to_string(), "Ring Road".to_string())));
        assert!(found.contains(&("addr:suburb".to_string(), "Rajouri Garden".to_string())));
    }

    #[test]
    fn test_finland_estonia() {
        let dir = tempfile::tempdir().unwrap();
        // Helsinki and Tallinn.
        let (lat, lng) = (60.17, 24.94);
        let (elat, elng) = (59.44, 24.75);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Pengerkatu", "Pengerkatu"),
                    (lat, lng, "Asematie", "Asematie"),
                    (lat, lng, "Utintie", "Utintie"),
                    (lat, lng, "Lennostontie", "Lennostontie"),
                    (lat, lng, "Aittatie", "Aittatie"),
                    (lat, lng, "Vaasantie", "Vaasantie"),
                    (elat, elng, "Pikk", "Pikk"),
                    (elat, elng, "Rakvere mnt", "Rakvere mnt"),
                ],
            )),
            None,
        );
        let address = |lat, lng, country: &str, line: &str| {
            streets
                .address(
                    &place(
                        lat,
                        lng,
                        &[("addr:country", country), ("addr:street_address", line)],
                    ),
                    None::<std::iter::Empty<_>>,
                )
                .map(|a| {
                    let unparsed: Vec<String> = a.unparsed.into_iter().map(|u| u.text).collect();
                    (a.tags, unparsed)
                })
        };
        let found = |found: &[(&str, &str)]| {
            Some((
                found
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect::<Vec<_>>(),
                Vec::<String>::new(),
            ))
        };
        assert_eq!(
            address(lat, lng, "FI", "Pengerkatu 11 A 2"),
            found(&[
                ("addr:housenumber", "11"),
                ("addr:street", "Pengerkatu"),
                ("addr:unit", "A 2"),
            ])
        );
        assert_eq!(
            address(lat, lng, "FI", "Asematie 6 as 4"),
            found(&[
                ("addr:housenumber", "6"),
                ("addr:street", "Asematie"),
                ("addr:unit", "as 4"),
            ])
        );
        // Not outside Finland.
        assert_eq!(address(lat, lng, "SE", "Pengerkatu 11 A 2"), None);
        assert_eq!(
            address(lat, lng, "FI", "Utintie 88 / Lennostontie 2"),
            Some((
                vec![
                    ("addr:housenumber".to_string(), "88".to_string()),
                    ("addr:street".to_string(), "Utintie".to_string()),
                    ("addr:street:corner".to_string(), "Lennostontie".to_string()),
                ],
                vec!["2".to_string()],
            ))
        );
        assert_eq!(
            address(lat, lng, "FI", "Tuottajantie / Utintie 1"),
            Some((
                vec![
                    ("addr:housenumber".to_string(), "1".to_string()),
                    ("addr:street".to_string(), "Utintie".to_string()),
                ],
                vec!["Tuottajantie".to_string()],
            ))
        );
        // The Swedish name of the street, which isn't in this table,
        // then the Finnish one.
        assert_eq!(
            address(lat, lng, "FI", "Vasavägen 1 - Vaasantie 1"),
            Some((
                vec![
                    ("addr:housenumber".to_string(), "1".to_string()),
                    ("addr:street".to_string(), "Vaasantie".to_string()),
                ],
                vec!["Vasavägen 1".to_string()],
            ))
        );
        assert_eq!(
            address(lat, lng, "FI", "Aittatie"),
            found(&[("addr:street", "Aittatie")])
        );
        assert_eq!(address(lat, lng, "FI", "Asematunneli"), None);
        assert_eq!(
            address(lat, lng, "FI", "Pengerkatu 5 -"),
            found(&[("addr:housenumber", "5"), ("addr:street", "Pengerkatu")])
        );
        assert_eq!(
            address(elat, elng, "EE", "Pikk tn 18a, Kesklinna linnaosa"),
            Some((
                vec![
                    ("addr:housenumber".to_string(), "18a".to_string()),
                    ("addr:street".to_string(), "Pikk".to_string()),
                ],
                vec!["Kesklinna linnaosa".to_string()],
            ))
        );
        assert_eq!(
            address(elat, elng, "EE", "PIKK TANAV 3"),
            found(&[("addr:housenumber", "3"), ("addr:street", "Pikk")])
        );
        assert_eq!(
            address(elat, elng, "EE", "Rakvere mnt."),
            found(&[("addr:street", "Rakvere mnt")])
        );
        // Not outside Estonia.
        assert_eq!(address(elat, elng, "LV", "Pikk tn 18a"), None);
        assert_eq!(streets.counts.finnish_apartment.load(Ordering::Relaxed), 2);
        assert_eq!(streets.counts.two_streets.load(Ordering::Relaxed), 3);
        assert_eq!(streets.counts.two_streets_corner.load(Ordering::Relaxed), 1);
        assert_eq!(streets.counts.nordic_no_number.load(Ordering::Relaxed), 2);
        assert_eq!(streets.counts.estonian_untyped.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn test_sweden_norway() {
        let dir = tempfile::tempdir().unwrap();
        // Oslo and Stockholm.
        let (lat, lng) = (59.91, 10.75);
        let (slat, slng) = (59.33, 18.07);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Industriveien", "Industriveien"),
                    (lat, lng, "Torvgata", "Torvgata"),
                    (lat, lng, "Aslak Bolts gate", "Aslak Bolts gate"),
                    (lat, lng, "Kjøpmannsgata", "Kjøpmannsgata"),
                    (lat, lng, "Hemnevegen", "Hemnevegen"),
                    (lat, lng, "Ringveien", "Ringveien"),
                    (lat, lng, "Ringvegen", "Ringvegen"),
                    (slat, slng, "Göteborgsvägen", "Göteborgsvägen"),
                    (slat, slng, "Hässleholmsvägen", "Hässleholmsvägen"),
                    (slat, slng, "Hjulhamnsgatan", "Hjulhamnsgatan"),
                    (slat, slng, "Horsensgatan", "Horsensgatan"),
                    (slat, slng, "Dalvägen", "Dalvägen"),
                    (slat, slng, "Solbergatan", "Solbergatan"),
                ],
            )),
            None,
        );
        let address = |lat, lng, country: &str, line: &str| {
            streets
                .address(
                    &place(
                        lat,
                        lng,
                        &[("addr:country", country), ("addr:street_address", line)],
                    ),
                    None::<std::iter::Empty<_>>,
                )
                .map(|a| {
                    let unparsed: Vec<String> = a.unparsed.into_iter().map(|u| u.text).collect();
                    (a.tags, unparsed)
                })
        };
        let found = |found: &[(&str, &str)]| {
            Some((
                found
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect::<Vec<_>>(),
                Vec::<String>::new(),
            ))
        };
        let street = |street: &str, number: &str| {
            found(&[("addr:housenumber", number), ("addr:street", street)])
        };
        assert_eq!(
            address(lat, lng, "NO", "Industrivegen 11"),
            street("Industriveien", "11")
        );
        assert_eq!(
            address(lat, lng, "NO", "Industriv. 11"),
            street("Industriveien", "11")
        );
        assert_eq!(
            address(lat, lng, "NO", "Torvgaten 3"),
            street("Torvgata", "3")
        );
        assert_eq!(
            address(lat, lng, "NO", "Aslak Boltsgt. 41"),
            street("Aslak Bolts gate", "41")
        );
        assert_eq!(
            address(lat, lng, "NO", "Kjoepmannsgata 73"),
            street("Kjøpmannsgata", "73")
        );
        assert_eq!(
            address(lat, lng, "NO", "Hemnevegen"),
            found(&[("addr:street", "Hemnevegen")])
        );
        // Both `Ringveien` and `Ringvegen` are nearby.
        assert_eq!(address(lat, lng, "NO", "Ringvei 2"), None);
        // Not outside Sweden and Norway.
        assert_eq!(address(lat, lng, "DK", "Industrivegen 11"), None);
        assert_eq!(
            address(slat, slng, "SE", "Göteborgsv. 5"),
            street("Göteborgsvägen", "5")
        );
        assert_eq!(
            address(slat, slng, "SE", "Hässleholmvägen 2"),
            street("Hässleholmsvägen", "2")
        );
        assert_eq!(
            address(slat, slng, "SE", "Hjulhamnsg.6"),
            street("Hjulhamnsgatan", "6")
        );
        assert_eq!(
            address(slat, slng, "SE", "Horsensgatan, 654 65 Karlstad"),
            Some((
                vec![
                    ("addr:postcode".to_string(), "654 65".to_string()),
                    ("addr:street".to_string(), "Horsensgatan".to_string()),
                ],
                vec!["Karlstad".to_string()],
            ))
        );
        assert_eq!(
            address(slat, slng, "SE", "Evenemangsgatan 17 / Dalvägen 22"),
            Some((
                vec![
                    ("addr:housenumber".to_string(), "22".to_string()),
                    ("addr:street".to_string(), "Dalvägen".to_string()),
                ],
                vec!["Evenemangsgatan 17".to_string()],
            ))
        );
        // A bare `g` is no shortening of `gatan`.
        assert_eq!(address(slat, slng, "SE", "Solberg 5"), None);
        assert_eq!(
            streets.counts.scandinavian_spelling.load(Ordering::Relaxed),
            7
        );
    }

    #[test]
    fn test_denmark() {
        let dir = tempfile::tempdir().unwrap();
        // Aarhus.
        let (lat, lng) = (56.15, 10.2);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Østergade", "Østergade"),
                    (lat, lng, "Faaborgvej", "Faaborgvej"),
                    (lat, lng, "Frederikssundsvej", "Frederikssundsvej"),
                    (lat, lng, "Nørre Viumvej", "Nørre Viumvej"),
                    (lat, lng, "Gammel Køge Landevej", "Gammel Køge Landevej"),
                    (lat, lng, "Kingosgade", "Kingosgade"),
                    (lat, lng, "Algade", "Algade"),
                    (lat, lng, "Bredgade", "Bredgade"),
                    (lat, lng, "Mindet", "Mindet"),
                    (lat, lng, "Skolevej", "Skolevej"),
                    (lat, lng, "Skolevejen", "Skolevejen"),
                ],
            )),
            None,
        );
        let address = |country: &str, line: &str| {
            streets
                .address(
                    &place(
                        lat,
                        lng,
                        &[("addr:country", country), ("addr:street_address", line)],
                    ),
                    None::<std::iter::Empty<_>>,
                )
                .map(|a| {
                    let unparsed: Vec<String> = a.unparsed.into_iter().map(|u| u.text).collect();
                    (a.tags, unparsed)
                })
        };
        let found = |found: &[(&str, &str)]| {
            Some((
                found
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect::<Vec<_>>(),
                Vec::<String>::new(),
            ))
        };
        let street = |street: &str, number: &str| {
            found(&[("addr:housenumber", number), ("addr:street", street)])
        };
        let floor = |street: &str, number: &str, floor: &str| {
            found(&[
                ("addr:floor", floor),
                ("addr:housenumber", number),
                ("addr:street", street),
            ])
        };
        assert_eq!(address("DK", "Oestergade 4"), street("Østergade", "4"));
        assert_eq!(address("DK", "Fåborgvej 108"), street("Faaborgvej", "108"));
        assert_eq!(
            address("DK", "Frederikssundvej 52"),
            street("Frederikssundsvej", "52")
        );
        assert_eq!(
            address("DK", "Nr. Viumvej 1A"),
            street("Nørre Viumvej", "1A")
        );
        assert_eq!(
            address("DK", "Gl. Køgelandevej 9"),
            street("Gammel Køge Landevej", "9")
        );
        // Two streets nearby fit.
        assert_eq!(address("DK", "Skolesvej 3"), None);
        // Floors and sides.
        assert_eq!(
            address("DK", "Kingosgade 17 st tv"),
            floor("Kingosgade", "17", "0")
        );
        assert_eq!(
            address("DK", "Algade 6, st. tv."),
            floor("Algade", "6", "0")
        );
        assert_eq!(
            address("DK", "Bredgade 25, 1. sal"),
            floor("Bredgade", "25", "1")
        );
        // The postal district after the postcode.
        assert_eq!(
            address("DK", "Mindet 6, 8000 Aarhus C"),
            found(&[
                ("addr:housenumber", "6"),
                ("addr:postcode", "8000"),
                ("addr:street", "Mindet"),
            ])
        );
        // Not outside Denmark.
        assert_eq!(address("NO", "Oestergade 4"), None);
    }

    #[test]
    fn test_latvia() {
        let dir = tempfile::tempdir().unwrap();
        // Rīga.
        let (lat, lng) = (56.95, 24.11);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Maskavas iela", "Maskavas iela"),
                    (lat, lng, "Stacijas iela", "Stacijas iela"),
                    (lat, lng, "Brīvības gatve", "Brīvības gatve"),
                    (lat, lng, "Brīvības iela", "Brīvības iela"),
                    (lat, lng, "Krišjāņa Barona iela", "Krišjāņa Barona iela"),
                    (lat, lng, "Lāčplēša iela", "Lāčplēša iela"),
                    (lat, lng, "Mazā Lāčplēša iela", "Mazā Lāčplēša iela"),
                ],
            )),
            None,
        );
        let address = |country: &str, line: &str| {
            streets
                .address(
                    &place(lat, lng, &[("addr:country", country), ("addr:full", line)]),
                    None::<std::iter::Empty<_>>,
                )
                .map(|a| a.tags)
        };
        let found = |street: &str, number: &str| {
            Some(vec![
                ("addr:housenumber".to_string(), number.to_string()),
                ("addr:street".to_string(), street.to_string()),
            ])
        };
        assert_eq!(address("LV", "Maskavas 240"), found("Maskavas iela", "240"));
        assert_eq!(
            address("LV", "Stacijas Street 13B"),
            found("Stacijas iela", "13B")
        );
        assert_eq!(
            address("LV", "Brivibas av. 372"),
            found("Brīvības gatve", "372")
        );
        assert_eq!(
            address("LV", "Kr. Barona iela 4"),
            found("Krišjāņa Barona iela", "4")
        );
        assert_eq!(
            address("LV", "Barona 97"),
            found("Krišjāņa Barona iela", "97")
        );
        // `Brīvības iela` and `Brīvības gatve` are both nearby.
        assert_eq!(address("LV", "Brīvības 146c"), None);
        // Found as written, not as `Mazā Lāčplēša iela`.
        assert_eq!(address("LV", "Lāčplēša 5"), found("Lāčplēša iela", "5"));
        assert_eq!(streets.counts.latvian_street.load(Ordering::Relaxed), 6);
    }

    #[test]
    fn test_iceland() {
        let dir = tempfile::tempdir().unwrap();
        // Reykjavík.
        let (lat, lng) = (64.13, -21.89);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Kringlan", "Kringlan"),
                    (lat, lng, "Bjarkargata", "Bjarkargata"),
                    (lat, lng, "Sævarhöfði", "Sævarhöfði"),
                    (lat, lng, "Hallgrímstorg", "Hallgrímstorg"),
                ],
            )),
            None,
        );
        let address = |country: &str, line: &str| {
            streets
                .address(
                    &place(lat, lng, &[("addr:country", country), ("addr:full", line)]),
                    None::<std::iter::Empty<_>>,
                )
                .map(|a| a.tags)
        };
        let found = |street: &str, number: &str| {
            Some(vec![
                ("addr:housenumber".to_string(), number.to_string()),
                ("addr:street".to_string(), street.to_string()),
            ])
        };
        assert_eq!(address("IS", "Kringlunni 4-12"), found("Kringlan", "4-12"));
        assert_eq!(address("IS", "Bjarkargötu 4"), found("Bjarkargata", "4"));
        assert_eq!(address("IS", "Saevarhofda 2"), found("Sævarhöfði", "2"));
        // `insta_volt_gb` gives `GB` for its places in Iceland.
        assert_eq!(
            address("GB", "Hallgrímstorg 1, Reykjavík, 101"),
            Some(vec![
                ("addr:housenumber".to_string(), "1".to_string()),
                ("addr:postcode".to_string(), "101".to_string()),
                ("addr:street".to_string(), "Hallgrímstorg".to_string()),
            ])
        );
        assert!(address("IS", "Kringlunni 4-12, 103 Reykjavík").is_some());
        assert_eq!(streets.counts.icelandic_dative.load(Ordering::Relaxed), 4);
    }

    #[test]
    fn test_georgia() {
        let dir = tempfile::tempdir().unwrap();
        // Tbilisi.
        let (lat, lng) = (41.70, 44.80);
        let rustaveli = "შოთა რუსთაველის გამზირი";
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, rustaveli, rustaveli),
                    (lat, lng, rustaveli, "Shota Rustaveli Avenue"),
                    (lat, lng, "რუსთაველის გამზირი", "Rustavelis Gamziri"),
                    (lat, lng, "დიმიტრი გულიას ქუჩა", "დიმიტრი გულიას ქუჩა"),
                    (lat, lng, "კოსტავას ქუჩა", "კოსტავას ქუჩა"),
                    (
                        lat,
                        lng,
                        "ილია ჭავჭავაძის გამზირი",
                        "ილია ჭავჭავაძის გამზირი",
                    ),
                    (
                        lat,
                        lng,
                        "ილია ჭავჭავაძის II ჩიხი",
                        "ილია ჭავჭავაძის II ჩიხი",
                    ),
                    (lat, lng, "Javakheti Street", "Javakheti Street"),
                ],
            )),
            None,
        );
        let address = |line: &str| {
            streets
                .address(
                    &place(lat, lng, &[("addr:country", "GE"), ("addr:full", line)]),
                    None::<std::iter::Empty<_>>,
                )
                .map(|a| a.tags)
        };
        let found = |street: &str, number: &str| {
            Some(vec![
                ("addr:housenumber".to_string(), number.to_string()),
                ("addr:street".to_string(), street.to_string()),
            ])
        };
        assert_eq!(address("რუსთაველის გამზ. #13"), found(rustaveli, "13"));
        assert_eq!(address("Rustaveli Avenue 13"), found(rustaveli, "13"));
        assert_eq!(
            address("დიმიტრი გულიას ქუჩა, N 22"),
            found("დიმიტრი გულიას ქუჩა", "22")
        );
        assert_eq!(address("კოსტავა ქ.#15 გ"), found("კოსტავას ქუჩა", "15გ"));
        assert_eq!(
            address("ი. ჭავჭავაძის გამზ. #29"),
            found("ილია ჭავჭავაძის გამზირი", "29")
        );
        assert_eq!(
            address("Javakhetis Street 122"),
            found("Javakheti Street", "122")
        );
        // Towns and villages have no number.
        assert_eq!(address("სოფელი შინდისი"), None);
        assert!(streets.counts.georgian_street.load(Ordering::Relaxed) >= 4);
        assert!(streets.counts.georgian_line.load(Ordering::Relaxed) >= 5);
    }

    #[test]
    fn test_czech_house_numbers() {
        let dir = tempfile::tempdir().unwrap();
        // Bratislava, with Kláštorná ulica and Hlavná, whose numbers
        // OSM's addresses there give, and Nepomucká, whose OSM
        // addresses have only one number.
        let (lat, lng) = (48.14, 17.11);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Kláštorná ulica", "Kláštorná ulica"),
                    (lat, lng, "Hlavná", "Hlavná"),
                    (lat, lng, "Krnovská", "Krnovská"),
                    (lat, lng, "Nepomucká", "Nepomucká"),
                ],
            )),
            None,
        )
        .with_house_numbers(Some(table_at(
            dir.path(),
            "house-numbers.table",
            &[
                (lat, lng, "Kláštorná ulica", "18/5"),
                (lat, lng, "Kláštorná ulica", "20/7a"),
                (lat, lng, "Kláštorná ulica", "5/9"),
                (lat, lng, "Hlavná", "695/2"),
                (lat, lng, "Hlavná", "701/2"),
                (lat, lng, "Hlavná", "33/33"),
                (lat, lng, "Krnovská", "669/218"),
                (lat + 0.1, lng, "Kláštorná ulica", "40/41"),
            ],
        )));
        let lookup = |line: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:country", "SK"), ("addr:street_address", line)],
            ))
        };
        let both = |street: &str, c: &str, s: &str| {
            Lookup::Found(vec![
                ("addr:conscriptionnumber".to_string(), c.to_string()),
                ("addr:housenumber".to_string(), format!("{c}/{s}")),
                ("addr:street".to_string(), street.to_string()),
                ("addr:streetnumber".to_string(), s.to_string()),
            ])
        };
        let single =
            |street: &str, n: &str| tags(&[("addr:housenumber", n), ("addr:street", street)]);
        // The street number, or the conscription number, of one house.
        assert_eq!(
            lookup("Kláštorná ulica 7a"),
            both("Kláštorná ulica", "20", "7a")
        );
        assert_eq!(
            lookup("Kláštorná ulica 7A"),
            both("Kláštorná ulica", "20", "7a")
        );
        assert_eq!(
            lookup("Kláštorná ulica 20"),
            both("Kláštorná ulica", "20", "7a")
        );
        assert_eq!(lookup("Hlavná 695"), both("Hlavná", "695", "2"));
        assert_eq!(lookup("Hlavná 33"), both("Hlavná", "33", "33"));
        // One house's street number and another's conscription number.
        assert_eq!(lookup("Kláštorná ulica 5"), single("Kláštorná ulica", "5"));
        // The street number of two houses.
        assert_eq!(lookup("Hlavná 2"), single("Hlavná", "2"));
        // After `č.p.`, only the conscription number.
        assert_eq!(
            lookup("Kláštorná ulica č.p. 5"),
            tags(&[
                ("addr:conscriptionnumber", "5"),
                ("addr:housenumber", "5/9"),
                ("addr:street", "Kláštorná ulica"),
                ("addr:streetnumber", "9"),
            ])
        );
        // Not on another street, nor far away, nor unknown.
        assert_eq!(lookup("Nepomucká 5"), single("Nepomucká", "5"));
        assert_eq!(
            lookup("Kláštorná ulica 41"),
            single("Kláštorná ulica", "41")
        );
        assert_eq!(
            lookup("Kláštorná ulica 99"),
            single("Kláštorná ulica", "99")
        );
        // Swapped, but not if OSM has them as written.
        assert_eq!(lookup("Krnovská 218/669"), both("Krnovská", "669", "218"));
        assert_eq!(lookup("Krnovská 669/218"), both("Krnovská", "669", "218"));
        assert_eq!(
            lookup("Kláštorná ulica 9/5"),
            both("Kláštorná ulica", "5", "9")
        );
        assert_eq!(lookup("Hlavná 2/695"), both("Hlavná", "695", "2"));
        let c = &streets.counts;
        assert_eq!(c.czech_other_number.load(Ordering::Relaxed), 6);
        assert_eq!(c.czech_number_ambiguous.load(Ordering::Relaxed), 1);
        assert_eq!(c.czech_swapped.load(Ordering::Relaxed), 3);
        // Not outside Czechia and Slovakia.
        assert_eq!(
            streets.lookup(&place(
                lat,
                lng,
                &[
                    ("addr:country", "AT"),
                    ("addr:street_address", "Hlavná 695")
                ],
            )),
            single("Hlavná", "695")
        );
    }

    #[test]
    fn test_hungarian() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (47.1860, 18.4221);
        let rows: Vec<(f64, f64, &str, &str)> = [
            "Farkasvermi köz",
            "Szent Imre út",
            "Kossuth Lajos utca",
            "Kossuth tér",
            "Petőfi utca",
            "Petőfi út",
            "Tartsay Vilmos utca",
            "Tartsay lakótelep",
            "Mórahalom északi elkerülő",
            "Váci út",
            "II. Rákóczi Ferenc utca",
        ]
        .iter()
        .map(|&name| (lat, lng, name, name))
        .collect();
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let lookup = |line: &str, country: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:country", country), ("addr:street_address", line)],
            ))
        };
        let found = |street: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:street", street)])
        };
        // The postcode and town before the street.
        assert_eq!(
            lookup("8000 Székesfehérvár, Farkasvermi köz 1.", "HU"),
            found("Farkasvermi köz", "1")
        );
        assert_eq!(
            lookup("Budapest, 1085, Farkasvermi köz 59-61", "HU"),
            found("Farkasvermi köz", "59-61")
        );
        assert_eq!(
            lookup("6000 Kecskemét Farkasvermi köz 2.", "HU"),
            found("Farkasvermi köz", "2")
        );
        // `utca` for `út`, and first names left out or shortened.
        assert_eq!(
            lookup("Szent Imre utca 55.", "HU"),
            found("Szent Imre út", "55")
        );
        assert_eq!(
            lookup("Kossuth u. 31.", "HU"),
            found("Kossuth Lajos utca", "31")
        );
        assert_eq!(
            lookup("Kossuth L. u. 8.", "HU"),
            found("Kossuth Lajos utca", "8")
        );
        assert_eq!(lookup("Kossuth tér 8.", "HU"), found("Kossuth tér", "8"));
        // `u.` is `utca`, not `út`.
        assert_eq!(lookup("Petőfi u. 5.", "HU"), found("Petőfi utca", "5"));
        // A name with all its words wins over a shorter one.
        assert_eq!(
            lookup("Tartsay Vilmos 7", "HU"),
            found("Tartsay Vilmos utca", "7")
        );
        // A postcode before a town is no house number, even where a
        // road starts with the town's name.
        assert_eq!(lookup("6782 Mórahalom", "HU"), Lookup::NoStreet);
        // A Budapest district before the street, but not a street
        // named after a king.
        assert_eq!(lookup("XIII. Váci út 201.", "HU"), found("Váci út", "201"));
        assert_eq!(
            lookup("XXI, 21 Váci út 92/B", "HU"),
            found("Váci út", "92/B")
        );
        assert_eq!(
            lookup("II. Rákóczi Ferenc u. 5.", "HU"),
            found("II. Rákóczi Ferenc utca", "5")
        );
        assert_eq!(
            lookup(
                "kiállási hely Váci út 4. (10:00)*, felvétel a címhelyen is**",
                "HU"
            ),
            found("Váci út", "4")
        );
        // ATP's own `addr:housenumber`, without its dot.
        assert_eq!(
            streets.lookup(&place(
                lat,
                lng,
                &[
                    ("addr:country", "HU"),
                    ("addr:street", "Váci út"),
                    ("addr:housenumber", "19."),
                ],
            )),
            found("Váci út", "19")
        );
        // Not outside Hungary.
        assert_eq!(lookup("Szent Imre utca 55.", "AT"), Lookup::NoStreet);
        assert_eq!(
            lookup("8000 Székesfehérvár, Farkasvermi köz 1.", "AT"),
            Lookup::NoStreet
        );
    }

    #[test]
    fn test_parcel() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (47.4979, 19.0402);
        let streets = Streets::new(
            Some(table(dir.path(), &[(lat, lng, "Rákóczi út", "Rákóczi út")])),
            None,
        );
        let lookup = |line: &str, country: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:country", country), ("addr:street_address", line)],
            ))
        };
        assert_eq!(
            lookup("Rákóczi út hrsz 483.", "HU"),
            tags(&[
                ("addr:conscriptionnumber", "483"),
                ("addr:street", "Rákóczi út"),
            ])
        );
        assert_eq!(
            lookup("RÁKÓCZI ÚT 3010/9 hrsz.", "HU"),
            tags(&[
                ("addr:conscriptionnumber", "3010/9"),
                ("addr:street", "Rákóczi út"),
            ])
        );
        // The leading zero tells an outskirts parcel from one in town.
        assert_eq!(
            lookup("0116/12 hrsz.", "HU"),
            tags(&[("addr:conscriptionnumber", "0116/12")])
        );
        assert_eq!(
            lookup("Külterület 0107/2 helyrajzi szám", "HU"),
            tags(&[("addr:conscriptionnumber", "0107/2")])
        );
        assert_eq!(lookup("Ismeretlen utca hrsz 12", "HU"), Lookup::NoStreet);
        // A house number wins over the parcel number.
        assert_eq!(
            lookup("Rákóczi út 95. 222633 hrsz.", "HU"),
            tags(&[("addr:housenumber", "95"), ("addr:street", "Rákóczi út")])
        );
        // Not outside Hungary, where `addr:conscriptionnumber` means
        // something else.
        assert_eq!(lookup("Rákóczi út hrsz 483.", "SK"), Lookup::Unsplit);
        let p = place(lat, lng, &[("addr:street_address", "0116/12 hrsz.")]);
        let address = streets.address(&p, None::<std::iter::Empty<(&str, &str)>>);
        assert_eq!(
            address.map(|a| a.unparsed),
            Some(Vec::new()),
            "hrsz counts as understood"
        );
        let c = &streets.counts;
        assert_eq!(c.parcel_no_street.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn test_no_number() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (40.4168, -3.7038);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Calle Mayor", "Calle Mayor"),
                    (lat, lng, "Calle de Toledo", "Calle de Toledo"),
                    (lat, lng, "Calle de Segovia", "Calle de Segovia"),
                ],
            )),
            None,
        );
        let lookup =
            |line: &str| streets.lookup(&place(lat, lng, &[("addr:street_address", line)]));
        let no_number = tags(&[("addr:street", "Calle Mayor"), ("nohousenumber", "yes")]);
        assert_eq!(lookup("Calle Mayor S/N"), no_number);
        assert_eq!(lookup("CALLE MAYOR, SN, 28013 Madrid"), no_number);
        assert_eq!(lookup("Calle Desconocida S/N"), Lookup::NoStreet);
        assert_eq!(lookup("Calle Mayor S/N Sector III"), no_number);
        assert_eq!(lookup("Calle Mayor Snc 1"), no_number);
        let post_box = place(
            lat,
            lng,
            &[
                ("addr:street_address", "Calle Mayor Snc 1"),
                ("amenity", "post_box"),
            ],
        );
        assert_eq!(
            streets.lookup(&post_box),
            tags(&[
                ("addr:street", "Calle Mayor"),
                ("nohousenumber", "yes"),
                ("post_box:ref", "1"),
            ])
        );
        // `Lagoa` is a village, not a street.
        assert_eq!(lookup("Calle Mayor, Lagoa, s/n"), no_number);
        assert_eq!(
            lookup("Calle de Toledo 180, s/n, Local"),
            tags(&[
                ("addr:housenumber", "180"),
                ("addr:street", "Calle de Toledo")
            ])
        );
        assert_eq!(
            lookup("Calle de Toledo S/N esquina Calle de Segovia"),
            tags(&[
                ("addr:street", "Calle de Toledo"),
                ("addr:street:corner", "Calle de Segovia"),
                ("nohousenumber", "yes"),
            ])
        );
        let p = place(lat, lng, &[("addr:street_address", "Calle Mayor s/n")]);
        streets.address(&p, Some([("addr:street", "Calle Mayor")].into_iter()));
        let c = &streets.counts;
        assert_eq!(c.no_number.load(Ordering::Relaxed), 1);
        assert_eq!(c.no_number_osm_same_street.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn test_unparsed_runs() {
        let address = |line: &str, parts: &[(u32, u32)]| Address {
            tags: Vec::new(),
            line: Some(line.to_string()),
            unparsed: parts
                .iter()
                .map(|&(start, end)| UnparsedPart {
                    text: line
                        .chars()
                        .skip(start as usize)
                        .take((end - start) as usize)
                        .collect(),
                    start,
                    end,
                })
                .collect(),
            warnings: Vec::new(),
        };
        let line = "Calle Mayor 5, 2º Izda., Tienda";
        assert_eq!(address(line, &[]).unparsed_runs(), Vec::<u32>::new());
        assert_eq!(address(line, &[(15, 23)]).unparsed_runs(), [15, 8]);
        assert_eq!(
            address(line, &[(15, 23), (25, 31)]).unparsed_runs(),
            [15, 8, 2]
        );
        assert_eq!(
            address(line, &[(0, 5), (25, 31)]).unparsed_runs(),
            [0, 5, 20]
        );
        let mut apart = address(line, &[]);
        apart.line = None;
        assert_eq!(apart.unparsed_runs(), Vec::<u32>::new());
    }

    #[test]
    fn test_unparsed() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (40.4168, -3.7038);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Calle Mayor", "Calle Mayor"),
                    (lat, lng, "Calle de Toledo", "Calle de Toledo"),
                    (lat, lng, "Calle de Segovia", "Calle de Segovia"),
                    (lat, lng, "Autovía del Sur", "A-4"),
                    (lat, lng, "Ruta Provincial 8", "RP8"),
                    (lat, lng, "Acceso a Derqui", "Acceso a Derqui"),
                ],
            )),
            None,
        );
        let unparsed = |t: &[(&str, &str)]| {
            let address = streets.address(&place(lat, lng, t), None::<std::iter::Empty<_>>);
            let address = address.expect("found");
            let line = address.line.clone().expect("line");
            let chars: Vec<char> = line.chars().collect();
            address
                .unparsed
                .iter()
                .map(|u| {
                    let (start, end) = (u.start as usize, u.end as usize);
                    assert_eq!(chars[start..end].iter().collect::<String>(), u.text);
                    u.text.clone()
                })
                .collect::<Vec<_>>()
        };
        let none: Vec<String> = Vec::new();
        let line = |line| [("addr:street_address", line)];
        assert_eq!(unparsed(&line("Calle Mayor 5")), none);
        assert_eq!(unparsed(&line("Calle Mayor, nº 5")), none);
        assert_eq!(unparsed(&line("Calle Mayor 5, 2º Izda.")), ["2º Izda."]);
        assert_eq!(unparsed(&line("Calle Mayor S/N, Local 3")), none);
        // Poste Italiane's post box number goes into no tag.
        assert_eq!(unparsed(&line("Calle Mayor Snc 1")), none);
        assert_eq!(
            unparsed(&line("Calle Mayor S/N Sector III")),
            ["Sector III"]
        );
        assert_eq!(unparsed(&line("Calle Mayor, Lagoa, s/n")), ["Lagoa"]);
        assert_eq!(
            unparsed(&line("Calle Mayor 5, Local 3, Galería Real")),
            ["Galería Real"]
        );
        assert_eq!(unparsed(&line("A-4, Km 12,5")), none);
        assert_eq!(
            unparsed(&line("Calle de Toledo S/N esquina Calle de Segovia Centro")),
            ["Centro"]
        );
        let full = [
            ("addr:full", "Calle Mayor 5, 28013 MADRID"),
            ("addr:postcode", "28013"),
            ("addr:city", "Madrid"),
        ];
        assert_eq!(unparsed(&full), none);
        // Without `addr:postcode`, the line's postcode becomes one.
        assert_eq!(unparsed(&full[..2]), ["MADRID"]);
        let apart = [("addr:street", "Calle Mayor"), ("addr:housenumber", "5")];
        let address = streets.address(&place(lat, lng, &apart), None::<std::iter::Empty<_>>);
        assert_eq!(address.map(|a| (a.line, a.unparsed)), Some((None, vec![])));
        let c = &streets.counts;
        assert_eq!(c.line_clean.load(Ordering::Relaxed), 6);
        assert_eq!(c.line_unparsed.load(Ordering::Relaxed), 6);
        assert_eq!(c.unit.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn test_unparsed_old_province_codes() -> anyhow::Result<()> {
        use crate::tables::{AdminTableWriter, NameKind, NewAdminUnit};
        let dir = tempfile::tempdir()?;
        // Rouyn-Noranda, Québec; and Oslo for a feature outside Canada.
        let (lat, lng) = (48.24, -79.02);
        let (olat, olng) = (59.91, 10.75);
        let path = dir.path().join("admin.table");
        let mut writer = AdminTableWriter::create(&path, MATCH_KEY_VERSION)?;
        for (id, lat, lng, name, code) in [
            (1, lat, lng, "Québec", "QC"),
            (2, olat, olng, "Quebec", "QC"),
        ] {
            let cell = CellID::from(s2::latlng::LatLng::from_degrees(lat, lng)).parent(10);
            writer.add(&NewAdminUnit {
                feature_id: id,
                kind: "admin_level=4",
                name,
                reference: Some(code),
                localized: &[],
                keys: &[
                    (&match_key(name), NameKind::Current, name),
                    (&match_key(code), NameKind::Current, code),
                ],
                wikidata_id: None,
                iso3166_1: None,
                iso3166_2: None,
                claimed_by: &[],
                geometry: &geo::MultiPolygon::new(vec![geo::Polygon::new(
                    geo::LineString::from(vec![
                        (lng - 0.01, lat - 0.01),
                        (lng + 0.01, lat - 0.01),
                        (lng + 0.01, lat + 0.01),
                        (lng - 0.01, lat + 0.01),
                        (lng - 0.01, lat - 0.01),
                    ]),
                    vec![],
                )]),
                covering: &[(cell, false)],
            })?;
        }
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Avenue Principale", "Avenue Principale"),
                    (olat, olng, "Avenue Principale", "Avenue Principale"),
                ],
            )),
            None,
        )
        .with_admin(Some(writer.finish()?));
        let unparsed = |lat, lng, line| {
            let address = streets.address(
                &place(lat, lng, &[("addr:full", line)]),
                None::<std::iter::Empty<_>>,
            );
            address
                .expect("found")
                .unparsed
                .into_iter()
                .map(|u| u.text)
                .collect::<Vec<_>>()
        };
        let none: Vec<String> = Vec::new();
        // As `td_bank` writes its lines in Québec.
        assert_eq!(
            unparsed(lat, lng, "130 AV PRINCIPALE, ROUYN NORANDA, QC"),
            ["ROUYN NORANDA"]
        );
        assert_eq!(unparsed(lat, lng, "130 AV PRINCIPALE, PQ"), none);
        assert_eq!(unparsed(lat, lng, "130 AV PRINCIPALE, P.Q."), none);
        // Not outside Canada, and not for another province.
        assert_eq!(unparsed(olat, olng, "130 AV PRINCIPALE, PQ"), ["PQ"]);
        assert_eq!(unparsed(lat, lng, "130 AV PRINCIPALE, OT"), ["OT"]);
        // With the code of today in ATP's own tags, as `gong_cha` gives
        // `addr:state=ON`.
        let with_state = |line, state| {
            streets
                .address(
                    &place(lat, lng, &[("addr:full", line), ("addr:state", state)]),
                    None::<std::iter::Empty<_>>,
                )
                .expect("found")
                .unparsed
                .into_iter()
                .map(|u| u.text)
                .collect::<Vec<_>>()
        };
        assert_eq!(with_state("130 AV PRINCIPALE, OT", "ON"), none);
        assert_eq!(with_state("130 AV PRINCIPALE, OT", "QC"), ["OT"]);
        Ok(())
    }

    #[test]
    fn test_floor() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (47.4, 8.5);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Hauptstrasse", "Hauptstrasse"),
                    (lat, lng, "Main Street", "Main Street"),
                ],
            )),
            None,
        );
        let floor = |t: &[(&str, &str)]| {
            let a = streets
                .address(&place(lat, lng, t), None::<std::iter::Empty<_>>)
                .expect("found");
            let unparsed: Vec<String> = a.unparsed.into_iter().map(|u| u.text).collect();
            let floor = a
                .tags
                .into_iter()
                .find(|(k, _)| k == "addr:floor")
                .map(|(_, v)| v);
            (floor, unparsed)
        };
        let line = |line| [("addr:street_address", line)];
        let some = |v: &str| Some(v.to_string());
        assert_eq!(floor(&line("Hauptstrasse 5, 2. OG")), (some("2"), vec![]));
        assert_eq!(floor(&line("Hauptstrasse 5, EG")), (some("0"), vec![]));
        assert_eq!(
            floor(&line("Ground Floor, 12 Main Street")),
            (some("0"), vec![])
        );
        assert_eq!(
            floor(&line("Basement & Ground Floor, 12 Main Street")),
            (some("-1;0"), vec![])
        );
        assert_eq!(
            floor(&line("Shop 4, 2nd Floor, 12 Main Street, 2nd Floor")),
            (some("2"), vec![])
        );
        assert_eq!(floor(&line("12 Main Street")), (None, vec![]));
        // ATP's own `addr:floor` stays. The line's floor is understood
        // if ATP's names it, and flagged as unparsed if not.
        let atp_floor = |line, floor| [("addr:street_address", line), ("addr:floor", floor)];
        assert_eq!(
            floor(&atp_floor("Hauptstrasse 5, 2. OG", "2")),
            (None, vec![])
        );
        assert_eq!(
            floor(&atp_floor("12 Main St, Ground & 1st Floor", "0;1")),
            (None, vec![])
        );
        assert_eq!(
            floor(&atp_floor("12 Main St, 1st Floor", "1st Floor")),
            (None, vec![])
        );
        assert_eq!(
            floor(&atp_floor("Hauptstrasse 5, 2. OG", "3")),
            (None, vec!["2. OG".to_string()])
        );
        assert_eq!(streets.counts.floor_atp_other.load(Ordering::Relaxed), 1);
        assert_eq!(streets.counts.floor.load(Ordering::Relaxed), 9);
    }

    #[test]
    fn test_unit() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (-26.5, 27.9);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Easton Road", "Easton Road"),
                    (lat, lng, "Golden Highway", "Golden Highway"),
                    (lat, lng, "Main Street", "Main Street"),
                ],
            )),
            None,
        );
        let address = |t: &[(&str, &str)]| {
            streets
                .address(&place(lat, lng, t), None::<std::iter::Empty<_>>)
                .expect("found")
        };
        let unit = |t: &[(&str, &str)]| {
            let a = address(t);
            let unparsed: Vec<String> = a.unparsed.into_iter().map(|u| u.text).collect();
            let unit = a
                .tags
                .into_iter()
                .find(|(k, _)| k == "addr:unit")
                .map(|(_, v)| v);
            (unit, unparsed)
        };
        let line = |line| [("addr:street_address", line)];
        assert_eq!(
            unit(&line("Cnr Easton Rd & Golden Hwy, Shop 22, Evaton Mall")),
            (Some("Shop 22".to_string()), vec!["Evaton Mall".to_string()])
        );
        assert_eq!(
            unit(&line("123 Main St Ste 100")),
            (Some("Suite 100".to_string()), vec![])
        );
        assert_eq!(
            unit(&line("Shop No. 7 & 8, 12 Main Street")),
            (Some("Shop 7;Shop 8".to_string()), vec![])
        );
        assert_eq!(
            unit(&line("Unit 5, Suite 3, 12 Main Street")),
            (Some("Unit 5;Suite 3".to_string()), vec![])
        );
        assert_eq!(
            unit(&line("Unit 1, 12 Main Street, Unit 1")),
            (Some("Unit 1".to_string()), vec![])
        );
        assert_eq!(unit(&line("12 Main Street")), (None, vec![]));
        // ATP's own `addr:unit` stays. The line's unit is understood
        // if ATP's names it, and flagged as unparsed if not.
        let atp_unit = |line, unit| [("addr:street_address", line), ("addr:unit", unit)];
        let some = |u: &str| Some(u.to_string());
        assert_eq!(
            unit(&atp_unit("12 Main St, Shop 4", "4")),
            (some("4"), vec![])
        );
        assert_eq!(
            unit(&atp_unit("12 Main St, Shop L4", "l4")),
            (some("l4"), vec![])
        );
        // ... with its unit word, in one spelling.
        assert_eq!(
            unit(&atp_unit("12 Main St, Shop 4", "SHOP 4")),
            (some("Shop 4"), vec![])
        );
        assert_eq!(
            unit(&atp_unit("12 Main St, Shop 7 & 8", "7;8")),
            (some("7;8"), vec![])
        );
        assert_eq!(
            unit(&atp_unit("12 Main St, Shop 7 & 8", "Shop 7 & 8")),
            (some("Shop 7;Shop 8"), vec![])
        );
        assert_eq!(
            unit(&atp_unit("12 Main St, Shop 4", "5")),
            (some("5"), vec!["Shop 4".to_string()])
        );
        assert_eq!(
            unit(&atp_unit("12 Main St, Shop 7 & 8", "7")),
            (some("7"), vec!["Shop 7 & 8".to_string()])
        );
        // Also with no unit in the line, or no line at all.
        assert_eq!(
            unit(&atp_unit("12 Main St", "Suite 100")),
            (some("Suite 100"), vec![])
        );
        assert_eq!(
            unit(&[
                ("addr:street", "Main St"),
                ("addr:housenumber", "12"),
                ("addr:unit", "Ste. 100")
            ]),
            (some("Suite 100"), vec![])
        );
        // A floor in ATP's `addr:unit` stays as written.
        assert_eq!(
            unit(&atp_unit("12 Main St", "Level 2, Shop 5")),
            (some("Level 2, Shop 5"), vec![])
        );
        assert_eq!(streets.counts.unit_atp_other.load(Ordering::Relaxed), 2);
        let a = address(&line("Shop 4, 12 Main St"));
        assert_eq!(
            a.tags,
            [
                ("addr:housenumber".to_string(), "12".to_string()),
                ("addr:street".to_string(), "Main Street".to_string()),
                ("addr:unit".to_string(), "Shop 4".to_string()),
            ]
        );
        // Portuguese, Spanish and Polish units, each in one spelling
        // (#1301).
        assert_eq!(
            unit(&line("12 Main Street, LOJA 01")),
            (some("Loja 01"), vec![])
        );
        assert_eq!(
            unit(&line("12 Main Street, Locales 3 y 4")),
            (some("Local 3;Local 4"), vec![])
        );
        assert_eq!(
            unit(&line("12 Main Street lok. U1")),
            (some("lok. U1"), vec![])
        );
    }

    #[test]
    fn test_us_canada_units() {
        let dir = tempfile::tempdir().unwrap();
        // Minneapolis, Calgary and Johannesburg.
        let (us, ca, za) = ((44.97, -93.26), (51.05, -114.07), (-26.2, 28.04));
        let mut rows = Vec::new();
        for (lat, lng) in [us, ca, za] {
            rows.push((lat, lng, "Main Street", "Main Street"));
            rows.push((lat, lng, "Sprucewood Avenue", "Sprucewood Avenue"));
        }
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let address = |at: (f64, f64), t: &[(&str, &str)]| {
            let a = streets
                .address(&place(at.0, at.1, t), None::<std::iter::Empty<_>>)
                .expect("found");
            let tag = |key: &str| {
                a.tags
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default()
            };
            let unparsed: Vec<String> = a.unparsed.iter().map(|u| u.text.clone()).collect();
            (tag("addr:housenumber"), tag("addr:unit"), unparsed)
        };
        let line = |line| [("addr:street_address", line)];
        let s = |v: &str| v.to_string();
        // `#100` after the street is a unit, in the US and Canada.
        assert_eq!(
            address(us, &line("121 Main St #100")),
            (s("121"), s("100"), vec![])
        );
        assert_eq!(
            address(us, &line("121 Main St, # B")),
            (s("121"), s("B"), vec![])
        );
        assert_eq!(
            address(ca, &line("#2, 1140 Main St")),
            (s("1140"), s("2"), vec![])
        );
        // Not a store number elsewhere in the line.
        assert_eq!(
            address(us, &line("615 Main St, Wal-Mart #1866")),
            (s("615"), s(""), vec![s("Wal-Mart #1866")])
        );
        // Not outside the US and Canada.
        assert_eq!(
            address(za, &line("121 Main St #100")),
            (s("121"), s(""), vec![s("#100")])
        );
        // A unit word and `#` for the same unit. The unit keeps its
        // word, in one spelling (#1294).
        assert_eq!(
            address(us, &line("121 Main St Ste 100, #100")),
            (s("121"), s("Suite 100"), vec![])
        );
        assert_eq!(
            address(us, &line("121 Main St, Suite# 100")),
            (s("121"), s("Suite 100"), vec![])
        );
        // ... and so elsewhere (#1301).
        assert_eq!(
            address(za, &line("121 Main St Ste 100")),
            (s("121"), s("Suite 100"), vec![])
        );
        // In Canada, the unit in front of the house number.
        assert_eq!(
            address(ca, &line("250-1765 Sprucewood Ave")),
            (s("1765"), s("250"), vec![])
        );
        assert_eq!(
            address(ca, &line("5A - 2401 Main Street")),
            (s("2401"), s("5A"), vec![])
        );
        // ... but not a range of house numbers.
        assert_eq!(
            address(ca, &line("469-471 Main St")),
            (s("469-471"), s(""), vec![])
        );
        // ATP's own unit wins; the house number is still fixed.
        assert_eq!(
            address(
                ca,
                &[
                    ("addr:street_address", "250-1765 Sprucewood Ave"),
                    ("addr:unit", "Suite 250")
                ]
            ),
            (s("1765"), s("Suite 250"), vec![])
        );
        // In the US, `39-07` in Queens is one house number.
        assert_eq!(
            address(us, &line("39-07 Main St")),
            (s("39-07"), s(""), vec![])
        );
        // A bare number after a comma is a unit, with a warning.
        // https://github.com/brawer/osmdiffs/issues/1272
        let warnings = |at: (f64, f64), t: &[(&str, &str)]| {
            streets
                .address(&place(at.0, at.1, t), None::<std::iter::Empty<_>>)
                .expect("found")
                .warnings
        };
        assert_eq!(
            address(ca, &line("1501 Main St, 105")),
            (s("1501"), s("105"), vec![])
        );
        assert_eq!(
            warnings(ca, &line("1501 Main St, 105")),
            [Warning::new(UNIT_GUESSED, vec![s("105")])]
        );
        assert_eq!(
            address(us, &line("202, 1330 Main St")),
            (s("1330"), s("202"), vec![])
        );
        // ... but not with `#`, which says it is a unit.
        assert!(warnings(us, &line("121 Main St #100")).is_empty());
        // ... and not besides a unit with its word.
        assert_eq!(
            address(us, &line("121 Main St Ste 100, 7")),
            (s("121"), s("Suite 100"), vec![s("7")])
        );
        // ... and not when ATP gives the unit.
        assert!(
            warnings(
                us,
                &[
                    ("addr:street_address", "1501 Main St, 105"),
                    ("addr:unit", "105")
                ]
            )
            .is_empty()
        );
        // ... nor the end of a range of house numbers.
        assert_eq!(
            address(us, &line("3165 Main St, 3167")),
            (s("3165"), s(""), vec![s("3167")])
        );
        // ... nor outside the US and Canada.
        assert_eq!(
            address(za, &line("1501 Main St, 105")),
            (s("1501"), s(""), vec![s("105")])
        );
    }

    #[test]
    fn test_us_unit_tail() {
        // https://github.com/brawer/osmdiffs/issues/1294
        let dir = tempfile::tempdir().unwrap();
        // New York, Ottawa and Johannesburg.
        let (us, ca, za) = ((40.71, -74.0), (45.42, -75.69), (-26.2, 28.04));
        let mut rows = Vec::new();
        for (lat, lng) in [us, ca, za] {
            rows.push((lat, lng, "Main Street", "Main Street"));
            rows.push((lat, lng, "Polaris Parkway", "Polaris Parkway"));
            rows.push((lat, lng, "Highway 198", "Highway 198"));
        }
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let address = |at: (f64, f64), line: &str| {
            let a = streets
                .address(
                    &place(at.0, at.1, &[("addr:street_address", line)]),
                    None::<std::iter::Empty<_>>,
                )
                .expect("found");
            let tag = |key: &str| {
                a.tags
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default()
            };
            let unparsed: Vec<String> = a.unparsed.iter().map(|u| u.text.clone()).collect();
            let warnings: Vec<String> = a.warnings.iter().map(|w| w.code.clone()).collect();
            (
                format!(
                    "{} {} unit={} floor={}",
                    tag("addr:housenumber"),
                    tag("addr:street"),
                    tag("addr:unit"),
                    tag("addr:floor")
                ),
                unparsed,
                warnings,
            )
        };
        let s = |v: &str| v.to_string();
        let found = |v: &str| (s(v), Vec::<String>::new(), Vec::<String>::new());
        let guessed = |v: &str| (s(v), Vec::<String>::new(), vec![s(UNIT_GUESSED)]);
        // A bare number or letter only might be a unit.
        assert_eq!(
            address(us, "401 Main St 200"),
            guessed("401 Main Street unit=200 floor=")
        );
        assert_eq!(
            address(ca, "401 Main St 200"),
            guessed("401 Main Street unit=200 floor=")
        );
        assert_eq!(
            address(us, "1500 Polaris Pkwy. 2260"),
            guessed("1500 Polaris Parkway unit=2260 floor=")
        );
        assert_eq!(
            address(us, "145 Main St A"),
            guessed("145 Main Street unit=A floor=")
        );
        // A unit word says it is one.
        assert_eq!(
            address(us, "1982 Main St Ste104"),
            found("1982 Main Street unit=Suite 104 floor=")
        );
        assert_eq!(
            address(us, "209 Main St Unit6"),
            found("209 Main Street unit=Unit 6 floor=")
        );
        assert_eq!(
            address(us, "2424 Main St.STE B"),
            found("2424 Main Street unit=Suite B floor=")
        );
        assert_eq!(
            address(us, "1404 Main St Ste EF"),
            found("1404 Main Street unit=Suite EF floor=")
        );
        // Without a number, the word is dropped.
        assert_eq!(
            address(us, "2424 Main St SUITE"),
            found("2424 Main Street unit= floor=")
        );
        assert_eq!(
            address(us, "301 Main St Space"),
            found("301 Main Street unit= floor=")
        );
        assert_eq!(
            address(us, "3663 Main St 2nd Floor"),
            found("3663 Main Street unit= floor=2")
        );
        // As before.
        assert_eq!(
            address(us, "1982 Main St Ste 104"),
            found("1982 Main Street unit=Suite 104 floor=")
        );
        assert_eq!(
            address(us, "16 Main St #101"),
            found("16 Main Street unit=101 floor=")
        );
        // Not outside the US and Canada.
        assert_eq!(
            streets.lookup(&place(
                za.0,
                za.1,
                &[("addr:street_address", "401 Main St 200")]
            )),
            Lookup::NoStreet
        );
        // Not after a numbered road.
        assert_eq!(
            streets.lookup(&place(
                us.0,
                us.1,
                &[("addr:street_address", "818 Highway 198 198")]
            )),
            Lookup::NoStreet
        );
        assert_eq!(streets.counts.unit_tail.load(Ordering::Relaxed), 11);
    }

    #[test]
    fn test_benelux() {
        let dir = tempfile::tempdir().unwrap();
        // Amsterdam, Brussels, and Munich for a place outside the
        // Benelux countries.
        let (ams, bru, muc) = ((52.37, 4.9), (50.85, 4.35), (48.14, 11.58));
        let mut rows = Vec::new();
        for (lat, lng) in [ams, muc] {
            for name in [
                "Burgemeester Keijzerweg",
                "Tweede Nassaustraat",
                "Stationsstraat",
                "Dorpsstraat",
                "Rijksweg A2",
                "Plein 1969",
                "Stationsplein",
                "Kanariestraat",
                "Nieuwe Kerkstraat",
            ] {
                rows.push((lat, lng, name, name));
            }
        }
        for name in [
            "Luikersteenweg",
            "Wezembeeklaan - Avenue de Wezembeek",
            "Rue du Bailli",
            "Robert Dansaertlaan",
        ] {
            rows.push((bru.0, bru.1, name, name));
        }
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let address = |at: (f64, f64), line: &str| {
            let Some(a) = streets.address(
                &place(at.0, at.1, &[("addr:street_address", line)]),
                None::<std::iter::Empty<_>>,
            ) else {
                return (String::new(), Vec::new());
            };
            let tag = |key: &str| {
                a.tags
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default()
            };
            let unparsed: Vec<String> = a.unparsed.iter().map(|u| u.text.clone()).collect();
            let unit = tag("addr:unit");
            let unit = if unit.is_empty() {
                String::new()
            } else {
                format!(" unit={unit}")
            };
            (
                format!("{} {}{unit}", tag("addr:street"), tag("addr:housenumber")),
                unparsed,
            )
        };
        let s = |v: &str| (v.to_string(), Vec::<String>::new());
        assert_eq!(
            address(ams, "Burg. Keyzerweg 2"),
            s("Burgemeester Keijzerweg 2")
        );
        assert_eq!(
            address(ams, "2e Nassaustraat 23"),
            s("Tweede Nassaustraat 23")
        );
        assert_eq!(address(ams, "Stationstraat 120"), s("Stationsstraat 120"));
        assert_eq!(address(ams, "Dorpsstraat 37 37"), s("Dorpsstraat 37"));
        assert_eq!(address(ams, "Dorpsstraat 230 230 A"), s("Dorpsstraat 230A"));
        assert_eq!(address(ams, "Rijksweg A2 75"), s("Rijksweg A2 75"));
        assert_eq!(address(ams, "Plein 1969 1"), s("Plein 1969 1"));
        assert_eq!(address(ams, "Stationsplein-138"), s("Stationsplein 138"));
        assert_eq!(
            address(ams, "Kanariestraat 15 Zwart"),
            ("Kanariestraat 15".to_string(), vec!["Zwart".to_string()])
        );
        // Near number 15, not at it; and another street.
        assert_eq!(address(ams, "Kanariestraat 15 NABIJ").0, "");
        assert_eq!(address(ams, "Kerkstraat 1").0, "");
        assert_eq!(
            address(bru, "Luikersteenweg 151 bus 25"),
            s("Luikersteenweg 151 unit=25")
        );
        assert_eq!(
            address(bru, "Avenue de Wezembeek 93"),
            s("Wezembeeklaan - Avenue de Wezembeek 93")
        );
        assert_eq!(address(bru, "Rue De Bailli 5"), s("Rue du Bailli 5"));
        assert_eq!(address(bru, "Dansaertlaan 2"), s("Robert Dansaertlaan 2"));
        // Not outside the Benelux countries.
        assert_eq!(address(muc, "Kanariestraat 15 Zwart").0, "");
        assert_eq!(address(muc, "Dorpsstraat 37 37").0, "");
        let c = &streets.counts;
        assert_eq!(c.benelux_street.load(Ordering::Relaxed), 6);
        assert_eq!(c.benelux_split.load(Ordering::Relaxed), 8);
    }

    #[test]
    fn test_malay() {
        let dir = tempfile::tempdir().unwrap();
        // Johor Bahru, Singapore, Jakarta, and Munich for a place
        // outside the four countries.
        let (jb, sg, jkt, muc) = (
            (1.49, 103.76),
            (1.35, 103.94),
            (-6.2, 106.82),
            (48.14, 11.58),
        );
        let mut rows = Vec::new();
        for (lat, lng) in [jb, muc] {
            for name in ["Jalan Sejambak 14", "Jalan Molek 3/10", "Jalan Tun Fatimah"] {
                rows.push((lat, lng, name, name));
            }
        }
        for name in ["Teck Whye Lane", "Woodlands Street 81", "Toh Yi Drive"] {
            rows.push((sg.0, sg.1, name, name));
        }
        for name in [
            "Jalan Veteran",
            "Jalan Sambu",
            "Jalan Jenderal Ahmad Yani",
            "Jalan KH Wahid Hasyim",
            "Jalan Kyai Haji Wahid Hasyim",
        ] {
            rows.push((jkt.0, jkt.1, name, name));
        }
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let address = |at: (f64, f64), line: &str| {
            let Some(a) = streets.address(
                &place(at.0, at.1, &[("addr:street_address", line)]),
                None::<std::iter::Empty<_>>,
            ) else {
                return (String::new(), Vec::new());
            };
            let tag = |key: &str| {
                a.tags
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default()
            };
            let unparsed: Vec<String> = a.unparsed.iter().map(|u| u.text.clone()).collect();
            (
                format!("{} {}", tag("addr:street"), tag("addr:housenumber"))
                    .trim()
                    .to_string(),
                unparsed,
            )
        };
        let s = |v: &str| (v.to_string(), Vec::<String>::new());
        assert_eq!(
            address(jb, "No. 5, Jalan Sejambak 14, Taman Bukit Dahlia").0,
            "Jalan Sejambak 14 5"
        );
        assert_eq!(
            address(jb, "No 45, Ground Floor, Jalan Molek 3/10").0,
            "Jalan Molek 3/10 45"
        );
        assert_eq!(
            address(jb, "LOT 5211 JALAN TUN FATIMAH"),
            s("Jalan Tun Fatimah")
        );
        assert_eq!(
            address(sg, "Blk 26 Teck Whye Lane, #01-180").0,
            "Teck Whye Lane 26"
        );
        assert_eq!(
            address(sg, "BLK 871 WOODLANDS STREET 81 #01-292").0,
            "Woodlands Street 81 871"
        );
        assert_eq!(address(sg, "Toh Yi Dr, Hdb").0, "Toh Yi Drive");
        assert_eq!(
            address(jkt, "JL. VETERAN RT. 21 NO.393").0,
            "Jalan Veteran 393"
        );
        assert_eq!(
            address(jkt, "Jalan Sambu, Pandau Hilir, Medan Timur").0,
            "Jalan Sambu"
        );
        assert_eq!(
            address(jkt, "JL. A. YANI NO. 221, UWA-UWA").0,
            "Jalan Jenderal Ahmad Yani 221"
        );
        assert_eq!(
            address(jkt, "Jl. K.H. Wahid Hasyim, Menteng").0,
            "Jalan KH Wahid Hasyim"
        );
        // Not outside the four countries.
        assert_eq!(address(muc, "No 45, Ground Floor, Jalan Molek 3/10").0, "");
        assert_eq!(address(muc, "LOT 5211 JALAN TUN FATIMAH").0, "");
        let c = &streets.counts;
        assert_eq!(c.malay.load(Ordering::Relaxed), 8);
        assert_eq!(c.malay_street.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn test_austrian_doors() {
        let dir = tempfile::tempdir().unwrap();
        // Vienna, and Munich for a place outside Austria.
        let (wien, muc) = ((48.2, 16.37), (48.14, 11.58));
        let mut rows = Vec::new();
        for (lat, lng) in [wien, muc] {
            rows.push((lat, lng, "Wiener Straße", "Wiener Straße"));
        }
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let address = |at: (f64, f64), tags: &[(&str, &str)]| {
            let a = streets
                .address(&place(at.0, at.1, tags), None::<std::iter::Empty<_>>)
                .unwrap_or_else(|| panic!("not found: {tags:?}"));
            let tag = |key: &str| {
                a.tags
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default()
            };
            let unparsed: Vec<String> = a.unparsed.iter().map(|u| u.text.clone()).collect();
            (
                format!(
                    "{} {} door={} unit={}",
                    tag("addr:housenumber"),
                    tag("addr:street"),
                    tag("addr:door"),
                    tag("addr:unit")
                ),
                unparsed,
            )
        };
        let s = |v: &str| v.to_string();
        let line = |at, line: &str| address(at, &[("addr:street_address", line)]);
        assert_eq!(
            line(wien, "Wiener Straße 3 Top 16A"),
            (s("3 Wiener Straße door=16A unit="), vec![])
        );
        assert_eq!(
            line(wien, "Wiener Straße 3/Top 4"),
            (s("3 Wiener Straße door=4 unit="), vec![])
        );
        assert_eq!(
            line(wien, "Wiener Straße 3 (TOP 12)"),
            (s("3 Wiener Straße door=12 unit="), vec![])
        );
        // ATP's own `addr:unit`, if it is a door, goes to `addr:door`.
        assert_eq!(
            address(
                wien,
                &[
                    ("addr:street_address", "Wiener Straße 3"),
                    ("addr:unit", "Top 7")
                ]
            ),
            (s("3 Wiener Straße door=7 unit="), vec![])
        );
        assert_eq!(
            address(
                wien,
                &[
                    ("addr:street_address", "Wiener Straße 3 Top 7"),
                    ("addr:unit", "Top 7")
                ]
            ),
            (s("3 Wiener Straße door=7 unit="), vec![])
        );
        // ATP's own door wins; a door of the line that differs stays
        // unparsed.
        assert_eq!(
            address(
                wien,
                &[
                    ("addr:street_address", "Wiener Straße 3 Top 8"),
                    ("addr:door", "9")
                ]
            ),
            (s("3 Wiener Straße door=9 unit="), vec![s("Top 8")])
        );
        // Other units stay.
        assert_eq!(
            address(
                wien,
                &[
                    ("addr:street_address", "Wiener Straße 3"),
                    ("addr:unit", "5")
                ]
            ),
            (s("3 Wiener Straße door= unit=5"), vec![])
        );
        // Not outside Austria.
        assert_eq!(
            line(muc, "Wiener Straße 3 Top 16A"),
            (s("3 Wiener Straße door= unit="), vec![s("Top 16A")])
        );
        assert_eq!(streets.counts.door.load(Ordering::Relaxed), 6);
    }

    #[test]
    fn test_german_speaking_gaps() {
        // https://github.com/brawer/osmdiffs/issues/1306
        let dir = tempfile::tempdir().unwrap();
        // Vienna, Düsseldorf, Zürich, and Paris for a place outside.
        let (wien, ddorf, zh, paris) = ((48.2, 16.37), (51.22, 6.78), (47.37, 8.54), (48.86, 2.35));
        let mut rows = Vec::new();
        for (lat, lng) in [wien, ddorf, zh, paris] {
            rows.push((lat, lng, "Wiener Straße", "Wiener Straße"));
            rows.push((lat, lng, "Schadowstraße", "Schadowstraße"));
            rows.push((
                lat,
                lng,
                "Kaiser-Ebersdorfer Straße",
                "Kaiser-Ebersdorfer Straße",
            ));
            rows.push((lat, lng, "Weblinger Gürtel", "Weblinger Gürtel"));
            rows.push((lat, lng, "Humboldtring", "Humboldtring"));
            rows.push((lat, lng, "Thywissenstraße", "Thywissenstraße"));
            rows.push((lat, lng, "Ridderstraße", "Ridderstraße"));
        }
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let address = |at: (f64, f64), tags: &[(&str, &str)]| {
            let a = streets.address(&place(at.0, at.1, tags), None::<std::iter::Empty<_>>)?;
            let tag = |key: &str| {
                a.tags
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default()
            };
            let unparsed: Vec<String> = a.unparsed.iter().map(|u| u.text.clone()).collect();
            Some((
                format!(
                    "{} {} corner={}",
                    tag("addr:housenumber"),
                    tag("addr:street"),
                    tag("addr:street:corner")
                ),
                unparsed,
            ))
        };
        let line = |at, line: &str| address(at, &[("addr:street_address", line)]);
        let s = |v: &str| v.to_string();
        // Text after the house number, without a comma.
        assert_eq!(
            line(wien, "Wiener Straße 3 Top 16A"),
            Some((s("3 Wiener Straße corner="), vec![]))
        );
        assert_eq!(
            line(ddorf, "Schadowstrasse 84 40212 Duesseldorf"),
            Some((s("84 Schadowstraße corner="), vec![s("Duesseldorf")]))
        );
        // A post office box counts as understood.
        assert_eq!(
            line(zh, "WIENER STRASSE 330 POSTFACH"),
            Some((s("330 Wiener Straße corner="), vec![]))
        );
        assert_eq!(
            line(zh, "WIENER STRASSE 330, Postfach 115"),
            Some((s("330 Wiener Straße corner="), vec![]))
        );
        // Compound names written together or apart.
        assert_eq!(
            line(wien, "Kaiserebersdorferstrasse 12"),
            Some((s("12 Kaiser-Ebersdorfer Straße corner="), vec![]))
        );
        assert_eq!(
            line(wien, "Weblingergürtel 25"),
            Some((s("25 Weblinger Gürtel corner="), vec![]))
        );
        assert_eq!(
            line(ddorf, "Humboldt Ring 7"),
            Some((s("7 Humboldtring corner="), vec![]))
        );
        // Two streets in `addr:street`, with the number apart.
        assert_eq!(
            address(
                ddorf,
                &[
                    ("addr:street", "Thywissenstr./Ridderstr."),
                    ("addr:housenumber", "1")
                ]
            ),
            Some((s("1 Ridderstraße corner=Thywissenstraße"), vec![]))
        );
        assert_eq!(
            address(
                ddorf,
                &[
                    ("addr:street", "Thywissenstr./ Ridderstr. 1"),
                    ("addr:housenumber", "1")
                ]
            ),
            Some((s("1 Ridderstraße corner=Thywissenstraße"), vec![]))
        );
        // None of this outside Germany, Austria, Switzerland and
        // Liechtenstein.
        for l in ["Wiener Straße 3 Top 16A", "Weblingergürtel 25"] {
            assert!(
                !matches!(
                    streets.lookup(&place(paris.0, paris.1, &[("addr:street_address", l)])),
                    Lookup::Found(_)
                ),
                "{l}"
            );
        }
        assert_eq!(streets.counts.german_head.load(Ordering::Relaxed), 3);
        assert_eq!(streets.counts.compound.load(Ordering::Relaxed), 3);
        assert_eq!(streets.counts.street_tag_corner.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn test_buildings() {
        // https://github.com/brawer/osmdiffs/issues/1272
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (51.05, -114.07); // Calgary
        let rows = [(lat, lng, "Main Street", "Main Street")];
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let address = |t: &[(&str, &str)]| {
            let a = streets
                .address(&place(lat, lng, t), None::<std::iter::Empty<_>>)
                .expect("found");
            let unparsed: Vec<String> = a.unparsed.iter().map(|u| u.text.clone()).collect();
            (a.tags, unparsed)
        };
        let tags = |t: &[(&str, &str)]| -> Vec<(String, String)> {
            t.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        assert_eq!(
            address(&[("addr:street_address", "6702 Main St Bldg B, Unit 204")]),
            (
                tags(&[
                    ("addr:building", "B"),
                    ("addr:housenumber", "6702"),
                    ("addr:street", "Main Street"),
                    ("addr:unit", "Unit 204"),
                ]),
                vec![]
            )
        );
        assert_eq!(
            address(&[("addr:street_address", "Bldg 7, 12 Main St")]),
            (
                tags(&[
                    ("addr:building", "7"),
                    ("addr:housenumber", "12"),
                    ("addr:street", "Main Street"),
                ]),
                vec![]
            )
        );
        // ATP's own `addr:building` stays; the line's is unparsed.
        assert_eq!(
            address(&[
                ("addr:street_address", "12 Main St, Tower 2"),
                ("addr:building", "North")
            ])
            .1,
            ["Tower 2"]
        );
    }

    #[test]
    fn test_grid_streets() {
        let dir = tempfile::tempdir().unwrap();
        // Salt Lake City, where OSM names a grid street `800 South`,
        // with `name:full=West 800 South`; and Calgary.
        let (slc, yyc) = ((40.7505, -111.896), (51.04, -114.07));
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (slc.0, slc.1, "800 South", "800 South"),
                    (slc.0, slc.1, "West 800 South", "West 800 South"),
                    (slc.0, slc.1, "East 800 South", "East 800 South"),
                    (yyc.0, yyc.1, "37 Street SW", "37 Street SW"),
                    (yyc.0, yyc.1, "69 Street NW", "69 Street NW"),
                ],
            )),
            None,
        );
        let found = |at: (f64, f64), line: &str| {
            streets
                .address(
                    &place(at.0, at.1, &[("addr:street_address", line)]),
                    None::<std::iter::Empty<_>>,
                )
                .map(|a| {
                    let tag = |key: &str| {
                        a.tags
                            .iter()
                            .find(|(k, _)| k == key)
                            .map(|(_, v)| v.clone())
                            .unwrap_or_default()
                    };
                    (tag("addr:street"), tag("addr:housenumber"))
                })
        };
        let s = |street: &str, hn: &str| Some((street.to_string(), hn.to_string()));
        assert_eq!(found(slc, "111 W 800 S"), s("West 800 South", "111"));
        assert_eq!(found(slc, "111 WEST 800 SOUTH"), s("West 800 South", "111"));
        assert_eq!(found(slc, "45 E 800 S"), s("East 800 South", "45"));
        assert_eq!(found(yyc, "3404 37TH ST SW"), s("37 Street SW", "3404"));
        assert_eq!(found(yyc, "11808 69 St NW"), s("69 Street NW", "11808"));
    }

    #[test]
    fn test_crossing() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (14.5839, 120.9853);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Gonzales Street", "Gonzales Street"),
                    (lat, lng, "General Luna Street", "General Luna Street"),
                    (lat, lng, "Calle 5", "Calle 5"),
                    (lat, lng, "Avenida Belgrano", "Avenida Belgrano"),
                    (lat, lng, "Sarmiento", "Sarmiento"),
                    (lat, lng, "Lawes Street", "Lawes Street"),
                    (lat, lng, "High Street", "High Street"),
                    (lat, lng, "Hospital Street", "Hospital Street"),
                    (lat, lng, "Matamoros", "Matamoros"),
                    (lat, lng, "Calle 16", "Calle 16"),
                    (lat, lng, "Bloed Street", "Bloed Street"),
                    (lat, lng, "Boom Street", "Boom Street"),
                    (lat, lng, "Kerk Street", "Kerk Street"),
                    (lat, lng, "Rahima Moosa Street", "Rahima Moosa Street"),
                    (lat, lng, "Van der Walt Street", "Vd Walt Street"),
                ],
            )),
            None,
        );
        let lookup =
            |line: &str| streets.lookup(&place(lat, lng, &[("addr:street_address", line)]));
        // A cross street that ends in a number.
        assert_eq!(
            lookup("Matamoros esq. Calle 16"),
            tags(&[
                ("addr:street", "Matamoros"),
                ("addr:street:corner", "Calle 16"),
            ])
        );
        // Three streets: both cross streets.
        assert_eq!(
            lookup("Cnr Bloed, Boom And Vd Walt Streets"),
            tags(&[
                ("addr:street", "Bloed Street"),
                ("addr:street:corner", "Boom Street;Van der Walt Street"),
            ])
        );
        assert_eq!(streets.counts.three_streets.load(Ordering::Relaxed), 1);
        // Only the cross streets that OSM has.
        assert_eq!(
            lookup("Corner Kerk, Ellof & Rahima Moosa Streets"),
            tags(&[
                ("addr:street", "Kerk Street"),
                ("addr:street:corner", "Rahima Moosa Street"),
            ])
        );
        assert_eq!(
            lookup("910 Gonzales Street corner General Luna Street Ermita Manila"),
            tags(&[
                ("addr:housenumber", "910"),
                ("addr:street", "Gonzales Street"),
                ("addr:street:corner", "General Luna Street"),
            ])
        );
        assert_eq!(
            lookup("AV BELGRANO ESQ. SARMIENTO"),
            tags(&[
                ("addr:street", "Avenida Belgrano"),
                ("addr:street:corner", "Sarmiento"),
            ])
        );
        assert_eq!(
            lookup("Calle 5 y Sarmiento"),
            tags(&[
                ("addr:street", "Calle 5"),
                ("addr:street:corner", "Sarmiento")
            ])
        );
        // No such cross street, but a house number.
        assert_eq!(
            lookup("Gonzales Street 12 esq. Rizal"),
            tags(&[
                ("addr:housenumber", "12"),
                ("addr:street", "Gonzales Street")
            ])
        );
        assert_eq!(
            lookup("Cnr Gonzales Street & Rizal Avenue"),
            Lookup::NoStreet
        );
        let p = place(
            lat,
            lng,
            &[("addr:street_address", "Cnr Calle 5 & Sarmiento")],
        );
        streets.address(&p, Some([("addr:street", "Calle 5")].into_iter()));
        let c = &streets.counts;
        assert_eq!(c.cross_street.load(Ordering::Relaxed), 1);
        assert_eq!(c.cross_street_osm_same_street.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn test_milestone() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (41.1171, 16.8719);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (
                        lat,
                        lng,
                        "Strada Statale 16 Adriatica",
                        "Strada Statale 16 Adriatica",
                    ),
                    (lat, lng, "Strada Statale 16 Adriatica", "SS16"),
                    (lat + 0.01, lng, "Strada Statale 16 Adriatica", "SS16"),
                    (lat, lng, "Via Trani", "Via Trani"),
                    (lat, lng, "Via Trani", "SS16"),
                    (lat, lng, "N-630", "N-630"),
                    (lat, lng, "Carretera de Mijas", "Carretera de Mijas"),
                    (lat, lng, "Carretera de Cádiz", "Carretera de Cádiz"),
                    (lat, lng, "Carretera de Cádiz", "N-340"),
                    (lat + 0.01, lng, "Carretera de Cádiz", "N-340"),
                    (lat, lng, "Avenida de Andalucía", "Avenida de Andalucía"),
                    (lat, lng, "Avenida de Andalucía", "N-340"),
                    (lat, lng, "Autovía del Sur", "A-4"),
                    (lat, lng, "Ruta Provincial 8", "RP8"),
                    (lat, lng, "Acceso a Derqui", "Acceso a Derqui"),
                ],
            )),
            None,
        );
        let lookup =
            |line: &str| streets.lookup(&place(lat, lng, &[("addr:street_address", line)]));
        let found =
            |street: &str, km: &str| tags(&[("addr:milestone", km), ("addr:street", street)]);
        let found_ref = |street: &str, street_ref: &str, km: &str| {
            tags(&[
                ("addr:milestone", km),
                ("addr:street", street),
                ("addr:street:ref", street_ref),
            ])
        };
        assert_eq!(
            lookup("S.S. 16 KM 309+314 SNC"),
            tags(&[
                ("addr:milestone", "309.314"),
                ("addr:street", "Strada Statale 16 Adriatica"),
                ("addr:street:ref", "SS16"),
                ("nohousenumber", "yes"),
            ])
        );
        assert_eq!(lookup("N-630, Km 177"), found("N-630", "177"));
        // The cross street of a road at a kilometre (#1200).
        assert_eq!(
            lookup("N-630 KM 50 ESQ. ACCESO A DERQUI"),
            tags(&[
                ("addr:milestone", "50"),
                ("addr:street", "N-630"),
                ("addr:street:corner", "Acceso a Derqui"),
            ])
        );
        assert_eq!(streets.counts.milestone_cross.load(Ordering::Relaxed), 1);
        assert_eq!(
            lookup("N-630 KM 50 ESQ. Calle Inexistente"),
            found("N-630", "50")
        );
        assert_eq!(
            lookup("CARRETERA DE MIJAS, KM 5, 5"),
            found("Carretera de Mijas", "5.5")
        );
        assert_eq!(
            lookup("N-340, Km 11, 375"),
            found_ref("Carretera de Cádiz", "N-340", "11.375")
        );
        assert_eq!(
            lookup("Carretera A-IV, Km 555"),
            found_ref("Autovía del Sur", "A-4", "555")
        );
        assert_eq!(lookup("A-7, Km 1148"), Lookup::NoStreet);
        let p = place(lat, lng, &[("addr:street_address", "SS 16 KM 309")]);
        streets.address(&p, Some([("addr:street", "Via Trani")].into_iter()));
        let c = &streets.counts;
        assert_eq!(c.milestone.load(Ordering::Relaxed), 1);
        assert_eq!(c.milestone_osm_other_street.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn test_street_block() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (42.65, 23.35);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Петко Каравелов", "Петко Каравелов"),
                    (lat, lng, "бул. Никола Мушанов", "бул. Никола Мушанов"),
                ],
            )),
            None,
        );
        let lookup = |line: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:country", "BG"), ("addr:street_address", line)],
            ))
        };
        let found = |street: &str, block: &str| {
            tags(&[("addr:housenumber", block), ("addr:street", street)])
        };
        assert_eq!(
            lookup("ул. Петко Каравелов, бл.20"),
            found("Петко Каравелов", "бл. 20")
        );
        assert_eq!(
            lookup("бул. Никола Мушанов бл. 331 А"),
            found("бул. Никола Мушанов", "бл. 331А")
        );
        assert_eq!(lookup("ул. Изворите, бл.5"), Lookup::NoStreet);
        // A plain street and house number finds the street without `ул.`
        // too, but only in Bulgaria.
        assert_eq!(
            lookup("ул. Петко Каравелов №5"),
            tags(&[
                ("addr:housenumber", "5"),
                ("addr:street", "Петко Каравелов")
            ])
        );
        let russia = streets.lookup(&place(
            lat,
            lng,
            &[
                ("addr:country", "RU"),
                ("addr:street_address", "ул. Петко Каравелов, 5"),
            ],
        ));
        assert_eq!(russia, Lookup::NoStreet);
        let c = &streets.counts;
        assert_eq!(c.street_block.load(Ordering::Relaxed), 2);
        assert_eq!(c.street_block_no_street.load(Ordering::Relaxed), 1);
        assert_eq!(c.bulgarian_untyped.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn test_without_bulgarian_street_type() {
        let s = without_bulgarian_street_type;
        assert_eq!(s("ул. Петко Каравелов"), Some("Петко Каравелов"));
        assert_eq!(s("ул.Петко Каравелов"), Some("Петко Каравелов"));
        assert_eq!(s("Ул. \"Витоша"), Some("Витоша"));
        assert_eq!(s("улица Витоша"), Some("Витоша"));
        assert_eq!(s("ул. \"\"Софийско Шосе"), Some("Софийско Шосе"));
        assert_eq!(s("бул. Витоша"), None);
        assert_eq!(s("Улицаров"), None);
        assert_eq!(s("ул."), None);
    }

    #[test]
    fn test_cyrillic_milestone() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (55.3, 37.9);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "«Дон»", "«Дон»"),
                    (lat, lng, "«Дон»", "М-4"),
                    (lat, lng, "А-105", "А-105"),
                    (lat, lng, "Каширское шоссе", "Каширское шоссе"),
                    (lat, lng, "Каширское шоссе", "А-105"),
                    (lat + 0.01, lng, "Каширское шоссе", "А-105"),
                    (lat, lng, "Ялуторовский тракт", "Ялуторовский тракт"),
                    (lat, lng, "Трактовая улица", "Трактовая улица"),
                    (lat, lng, "Трактовая улица", "Р-402"),
                    (lat, lng, "М-06", "М-06"),
                ],
            )),
            None,
        );
        let lookup = |country: &str, line: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:country", country), ("addr:street_address", line)],
            ))
        };
        let street =
            |street: &str, km: &str| tags(&[("addr:milestone", km), ("addr:street", street)]);
        assert_eq!(
            lookup(
                "RU",
                "тер. Магистраль М-4 Дон, 448-й км (в сторону Воронежа)"
            ),
            street("М-4 «Дон», 448-й километр", "448")
        );
        assert_eq!(
            lookup("RU", "М4 (127км., справа)"),
            street("М-4 «Дон», 127-й километр", "127")
        );
        assert_eq!(
            lookup("RU", "Каширское (85 км, слева)"),
            street("Каширское шоссе, 85-й километр", "85")
        );
        assert_eq!(
            lookup(
                "RU",
                "Московская область, городской округ Домодедово, А-105, 38-й километр, 4"
            ),
            tags(&[
                ("addr:housenumber", "4"),
                ("addr:milestone", "38"),
                ("addr:street", "Каширское шоссе, 38-й километр"),
            ])
        );
        assert_eq!(
            lookup("RU", "20км Ялуторовского тракта"),
            street("Ялуторовский тракт, 20-й километр", "20")
        );
        assert_eq!(
            lookup("RU", "а/д Р297(б.М58) 'Амур', 7км+300м"),
            Lookup::NoStreet
        );
        assert_eq!(
            lookup("RU", "Р402 (36 км, справа)"),
            street("Р-402, 36-й километр", "36")
        );
        assert_eq!(
            lookup("UA", "автошлях М6, 45км+20м (ліворуч)"),
            street("М-06, 45-й кілометр", "45.02")
        );
        // Elsewhere, as in Bulgaria, the kilometre goes to
        // `addr:milestone`.
        assert_eq!(
            lookup("BG", "М-4, 448 км"),
            tags(&[
                ("addr:milestone", "448"),
                ("addr:street", "«Дон»"),
                ("addr:street:ref", "М-4"),
            ])
        );
        let p = place(
            lat,
            lng,
            &[
                ("addr:country", "RU"),
                ("addr:street_address", "М4 (127 км)"),
            ],
        );
        streets.address(
            &p,
            Some([("addr:street", "М-4 «Дон», 127-й километр")].into_iter()),
        );
        let c = &streets.counts;
        assert_eq!(c.milestone.load(Ordering::Relaxed), 1);
        assert_eq!(c.milestone_osm_same_street.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn test_numbered_village() -> anyhow::Result<()> {
        use crate::tables::{AdminTableWriter, NameKind, NewAdminUnit};
        let dir = tempfile::tempdir()?;
        // Near Steyr in Austria: OSM's addresses say `addr:place=Rametzhofen`,
        // and some say `addr:place=Fabrikstrasse`; Poigen is a place node;
        // Hart is a cadastral community, `Katastralgemeinde Hart`.
        let (lat, lng) = (48.05, 14.42);
        let path = dir.path().join("admin.table");
        let mut writer = AdminTableWriter::create(&path, MATCH_KEY_VERSION)?;
        let cell = CellID::from(s2::latlng::LatLng::from_degrees(lat, lng)).parent(10);
        writer.add(&NewAdminUnit {
            feature_id: 1,
            kind: "boundary=cadastral",
            name: "Katastralgemeinde Hart",
            reference: None,
            localized: &[],
            keys: &[
                (
                    "katastralgemeinde hart",
                    NameKind::Current,
                    "Katastralgemeinde Hart",
                ),
                ("hart", NameKind::Current, "Katastralgemeinde Hart"),
            ],
            wikidata_id: None,
            iso3166_1: None,
            iso3166_2: None,
            claimed_by: &[],
            geometry: &geo::MultiPolygon::new(vec![geo::Polygon::new(
                geo::LineString::from(vec![
                    (lng - 0.01, lat - 0.01),
                    (lng + 0.01, lat - 0.01),
                    (lng + 0.01, lat + 0.01),
                    (lng - 0.01, lat + 0.01),
                    (lng - 0.01, lat - 0.01),
                ]),
                vec![],
            )]),
            covering: &[(cell, false)],
        })?;
        let fine = CellID::from(s2::latlng::LatLng::from_degrees(lat, lng))
            .parent(PLACE_FINE_LEVEL)
            .0;
        let places = vec![(fine, "Poigen".to_string(), "poigen".to_string())];
        // In Czechia, which numbers its houses otherwise.
        let (clat, clng) = (49.5, 15.5);
        let streets = Streets::new(
            Some(table_at(
                dir.path(),
                "streets.table",
                &[(lat, lng, "Hauptstraße", "Hauptstraße")],
            )),
            Some(table_at(
                dir.path(),
                "neighbourhoods.table",
                &[
                    (lat, lng, "Rametzhofen", "Rametzhofen"),
                    (lat, lng, "Fabrikstrasse", "Fabrikstrasse"),
                    (clat, clng, "Rametzhofen", "Rametzhofen"),
                ],
            )),
        )
        .with_admin(Some(writer.finish()?))
        .with_places(Some(StreetTable::create(
            places.into_iter(),
            dir.path(),
            &dir.path().join("places"),
            1 << 20,
        )?));
        let lookup = |lat, lng, t: &[(&str, &str)]| streets.lookup(&place(lat, lng, t));
        let found = |place: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:place", place)])
        };
        assert_eq!(
            lookup(lat, lng, &[("addr:street_address", "Rametzhofen 6")]),
            found("Rametzhofen", "6")
        );
        assert_eq!(
            lookup(
                lat,
                lng,
                &[("addr:street", "Rametzhofen"), ("addr:housenumber", "6a")]
            ),
            found("Rametzhofen", "6a")
        );
        assert_eq!(
            lookup(lat, lng, &[("addr:street_address", "Poigen 11")]),
            found("Poigen", "11")
        );
        // A street still goes first.
        assert_eq!(
            lookup(lat, lng, &[("addr:street_address", "Hauptstraße 5")]),
            tags(&[("addr:housenumber", "5"), ("addr:street", "Hauptstraße")])
        );
        // Not by the name of a cadastral community.
        assert_eq!(
            lookup(lat, lng, &[("addr:street_address", "Hart 13")]),
            Lookup::NoStreet
        );
        // Not a street that OSM's addresses put in `addr:place`.
        assert_eq!(
            lookup(lat, lng, &[("addr:street_address", "Fabrikstrasse 6")]),
            Lookup::NoStreet
        );
        // Not a postcode before a town.
        assert_eq!(
            lookup(lat, lng, &[("addr:full", "9500 Poigen")]),
            Lookup::NoStreet
        );
        // In Czechia, the Czech rule applies instead, with the number
        // as `addr:conscriptionnumber`; see [test_czech].
        assert_eq!(
            lookup(clat, clng, &[("addr:street_address", "Rametzhofen 6")]),
            tags(&[
                ("addr:conscriptionnumber", "6"),
                ("addr:housenumber", "6"),
                ("addr:place", "Rametzhofen"),
            ])
        );
        assert_eq!(streets.counts.village.load(Ordering::Relaxed), 3);
        assert_eq!(streets.counts.czech_place.load(Ordering::Relaxed), 1);
        Ok(())
    }

    #[test]
    fn test_french() {
        let dir = tempfile::tempdir().unwrap();
        // Paris; and Brussels, where the French rules don't apply.
        let (lat, lng) = (48.88, 2.35);
        let (blat, blng) = (50.85, 4.35);
        let row = |lat, lng, name| (lat, lng, name, name);
        let streets = Streets::new(
            Some(table_at(
                dir.path(),
                "streets.table",
                &[
                    row(lat, lng, "Boulevard de Magenta"),
                    row(lat, lng, "Rue La Boétie"),
                    row(lat, lng, "Rue Jean Mermoz"),
                    row(lat, lng, "Avenue du Maréchal Foch"),
                    row(lat, lng, "Boulevard Victor Bordier"),
                    row(lat, lng, "Rue du Faubourg Saint-Denis"),
                    row(lat, lng, "Rue de Lyon"),
                    row(lat, lng, "Rue Lyon"),
                    row(blat, blng, "Boulevard de Magenta"),
                ],
            )),
            Some(table_at(
                dir.path(),
                "neighbourhoods.table",
                &[row(lat, lng, "Trélidan"), row(lat, lng, "Le Haut Bois")],
            )),
        );
        let lookup =
            |lat, lng, line| streets.lookup(&place(lat, lng, &[("addr:street_address", line)]));
        let found = |street: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:street", street)])
        };
        let village = |place: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:place", place)])
        };
        assert_eq!(
            lookup(lat, lng, "12 Boulevard Magenta"),
            found("Boulevard de Magenta", "12")
        );
        assert_eq!(
            lookup(lat, lng, "124 RUE DE LA BOETIE"),
            found("Rue La Boétie", "124")
        );
        assert_eq!(
            lookup(
                lat,
                lng,
                "1 Rue Jean Mermoz - 92500 Rueil-Malmaison (Hauts-de-Seine)"
            ),
            found("Rue Jean Mermoz", "1")
        );
        assert_eq!(
            lookup(lat, lng, "52 B AVENUE DU MARECHAL FOCH"),
            found("Avenue du Maréchal Foch", "52 bis")
        );
        assert_eq!(
            lookup(lat, lng, "McDonald's 116 Boulevard Victor Bordier"),
            found("Boulevard Victor Bordier", "116")
        );
        assert_eq!(
            lookup(lat, lng, "141 RUE DU FBG SAINT DENIS"),
            found("Rue du Faubourg Saint-Denis", "141")
        );
        assert_eq!(
            lookup(lat, lng, "50 Lieu-dit Trélidan"),
            village("Trélidan", "50")
        );
        assert_eq!(
            lookup(lat, lng, "3 LE HAUT BOIS"),
            village("Le Haut Bois", "3")
        );
        assert_eq!(
            lookup(lat, lng, "632. AVENUE DU MARECHAL FOCH"),
            found("Avenue du Maréchal Foch", "632")
        );
        assert_eq!(
            lookup(lat, lng, "7 et 9 Rue Jean Mermoz"),
            found("Rue Jean Mermoz", "7;9")
        );
        assert_eq!(
            lookup(lat, lng, "7 à 9 Rue Jean Mermoz"),
            found("Rue Jean Mermoz", "7-9")
        );
        let street_only = |street: &str| tags(&[("addr:street", street)]);
        assert_eq!(
            lookup(lat, lng, "RUE JEAN MERMOZ, CS 21037"),
            street_only("Rue Jean Mermoz")
        );
        assert_eq!(
            lookup(lat, lng, "victor bordier"),
            street_only("Boulevard Victor Bordier")
        );
        // `Rue de Lyon` and `Rue Lyon`, and a lieu-dit without a number.
        assert_eq!(lookup(lat, lng, "lyon"), Lookup::Unsplit);
        assert_eq!(lookup(lat, lng, "Le Haut Bois"), Lookup::Unsplit);
        // Two streets fit.
        assert_eq!(lookup(lat, lng, "5 Rue de la Lyon"), Lookup::Ambiguous);
        // A postcode before a lieu-dit.
        assert_eq!(lookup(lat, lng, "29490 Trélidan"), Lookup::NoStreet);
        // Not by the French rules outside France, but in Brussels by
        // those of [BeneluxKey].
        assert_eq!(
            lookup(blat, blng, "12 Boulevard Magenta"),
            tags(&[
                ("addr:housenumber", "12"),
                ("addr:street", "Boulevard de Magenta")
            ])
        );
        let c = &streets.counts;
        assert_eq!(c.french_particles.load(Ordering::Relaxed), 2);
        assert_eq!(c.benelux_street.load(Ordering::Relaxed), 1);
        assert_eq!(c.french_tail.load(Ordering::Relaxed), 1);
        assert_eq!(c.french_letter.load(Ordering::Relaxed), 1);
        assert_eq!(c.french_inside.load(Ordering::Relaxed), 1);
        assert_eq!(c.french_several.load(Ordering::Relaxed), 2);
        assert_eq!(c.french_no_number.load(Ordering::Relaxed), 1);
        assert_eq!(c.french_untyped.load(Ordering::Relaxed), 1);
        assert_eq!(c.village.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn test_portuguese() {
        let dir = tempfile::tempdir().unwrap();
        // Lisbon, São Paulo, and Madrid, where the rules don't apply.
        let (lat, lng) = (38.72, -9.14);
        let (blat, blng) = (-23.55, -46.64);
        let (mlat, mlng) = (40.42, -3.70);
        let row = |lat, lng, name| (lat, lng, name, name);
        let streets = Streets::new(
            Some(table_at(
                dir.path(),
                "streets.table",
                &[
                    row(lat, lng, "Rua da Igreja"),
                    row(lat, lng, "Travessa da Igreja"),
                    row(lat, lng, "Largo de Nossa Senhora da Graça"),
                    row(lat, lng, "Rua Capitão Afonso Pala"),
                    row(lat, lng, "Estrada Regional 222"),
                    row(lat, lng, "Rua de Infantaria"),
                    row(lat, lng, "Rua de Infantaria 16"),
                    (lat, lng, "Estrada de Cuba", "EN 18"),
                    row(lat, lng, "Avenida da Índia"),
                    row(lat, lng, "Avenida Mário Brito"),
                    (lat, lng, "Avenida Mário Brito", "EN 107"),
                    row(blat, blng, "Avenida Nossa Senhora Penha"),
                    row(blat, blng, "Avenida Nossa Senhora da Penha"),
                    row(blat, blng, "Avenida Régis Bittencourt"),
                    row(blat, blng, "Rua Belo Horizonte"),
                    row(blat, blng, "Avenida Mariza de Souza Mendes"),
                    row(blat, blng, "Rua Amazonas"),
                    row(blat, blng, "Avenida Amazonas"),
                    row(blat, blng, "Avenida Presidente Kennedy"),
                    row(blat, blng, "Rua Francisco Sá"),
                    row(blat, blng, "Rua Joaquim Murtinho"),
                    row(blat, blng, "Rua Lindolfo Collor"),
                    row(blat, blng, "Avenida Alcebíades Sabino"),
                    row(lat, lng, "Rua dos Lagoeiros"),
                    row(mlat, mlng, "Rua da Igreja"),
                ],
            )),
            None,
        )
        // Streets that only one OSM address names, which a road wins
        // over: `Rua Igreja` is `Rua da Igreja`, written so at one
        // address.
        .with_single_addr_streets(Some(table_at(
            dir.path(),
            "single-addr-streets.table",
            &[
                row(lat, lng, "Rua Igreja"),
                row(blat, blng, "Avenida Assunção"),
                row(mlat, mlng, "Rua Assunção"),
            ],
        )));
        let lookup =
            |lat, lng, line| streets.lookup(&place(lat, lng, &[("addr:street_address", line)]));
        let found = |street: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:street", street)])
        };
        for (line, street, number) in [
            ("R IGREJA, 5", "Rua da Igreja", "5"),
            (
                "LG N SRA GRAÇA, 12",
                "Largo de Nossa Senhora da Graça",
                "12",
            ),
            ("Rua da Igreja nº65", "Rua da Igreja", "65"),
            (
                "ESTR REGIONAL 222, 151, JUNTA FREGUESIA",
                "Estrada Regional 222",
                "151",
            ),
            (
                "EN 18, 22, BOMBAS COMBUSTIVEL GAVIÃOZINHO, GAVIÃOZINHO",
                "Estrada de Cuba",
                "22",
            ),
            ("ESTRADA NACIONAL 18, N 77", "Estrada de Cuba", "77"),
            ("Galp Av. da Índia, 12", "Avenida da Índia", "12"),
            ("MAR SHOPPING, AV DA INDIA 12", "Avenida da Índia", "12"),
            (
                "Av Mario Brito Nr 5546, Estrada Nac 107 Km 8.1",
                "Avenida Mário Brito",
                "5546",
            ),
        ] {
            assert_eq!(lookup(lat, lng, line), found(street, number), "{line}");
        }
        // Through `address`, which also reads what follows the number.
        let address = |lat, lng, line| {
            let a = streets
                .address(
                    &place(lat, lng, &[("addr:street_address", line)]),
                    None::<std::iter::Empty<_>>,
                )
                .expect("found");
            let mut tags: Vec<(String, String)> = a
                .tags
                .into_iter()
                .filter(|(k, _)| k != "addr:city")
                .collect();
            tags.sort();
            let unparsed: Vec<String> = a.unparsed.into_iter().map(|u| u.text).collect();
            (tags, unparsed)
        };
        let owned = |t: &[(&str, &str)]| -> Vec<(String, String)> {
            t.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        let none: Vec<String> = Vec::new();
        assert_eq!(
            address(lat, lng, "Rua de Infantaria 16, 106"),
            (
                owned(&[
                    ("addr:housenumber", "106"),
                    ("addr:street", "Rua de Infantaria 16")
                ]),
                none.clone()
            )
        );
        assert_eq!(
            address(lat, lng, "Rua da Igreja 5 e 7"),
            (
                owned(&[
                    ("addr:housenumber", "5;7"),
                    ("addr:street", "Rua da Igreja")
                ]),
                none.clone()
            )
        );
        // `PAV` is a floor in Brazil, but not in Portugal.
        assert_eq!(
            address(blat, blng, "Avenida Presidente Kennedy, 30, 2 PAV"),
            (
                owned(&[
                    ("addr:floor", "2"),
                    ("addr:housenumber", "30"),
                    ("addr:street", "Avenida Presidente Kennedy")
                ]),
                none.clone()
            )
        );
        assert_eq!(
            address(lat, lng, "Rua da Igreja, 5, 2 PAV"),
            (
                owned(&[("addr:housenumber", "5"), ("addr:street", "Rua da Igreja")]),
                vec!["2 PAV".to_string()]
            )
        );
        // Two numbers after a comma, several shops, and a block and
        // plot ([brawer/osmdiffs#1400](https://github.com/brawer/osmdiffs/issues/1400)).
        assert_eq!(
            address(blat, blng, "Rua Francisco Sá, 211, 215"),
            (
                owned(&[
                    ("addr:housenumber", "211;215"),
                    ("addr:street", "Rua Francisco Sá")
                ]),
                none.clone()
            )
        );
        assert_eq!(
            address(blat, blng, "Rua Lindolfo Collor, 144, LOJA 02 04"),
            (
                owned(&[
                    ("addr:housenumber", "144"),
                    ("addr:street", "Rua Lindolfo Collor"),
                    ("addr:unit", "Loja 02;Loja 04")
                ]),
                none.clone()
            )
        );
        assert_eq!(
            address(blat, blng, "R.JOAQUIM MURTINHO, 238 LJS 01 02 03 E 04"),
            (
                owned(&[
                    ("addr:housenumber", "238"),
                    ("addr:street", "Rua Joaquim Murtinho"),
                    ("addr:unit", "Loja 01;Loja 02;Loja 03;Loja 04")
                ]),
                none.clone()
            )
        );
        assert_eq!(
            address(blat, blng, "AVENIDA ALCEBIADES SABINO, 12 QD 15 LT 9"),
            (
                owned(&[
                    ("addr:block", "15"),
                    ("addr:housenumber", "12"),
                    ("addr:plot", "9"),
                    ("addr:street", "Avenida Alcebíades Sabino")
                ]),
                none.clone()
            )
        );
        assert_eq!(
            address(lat, lng, "Rua dos Lagoeiros, Lote 10"),
            (
                owned(&[("addr:plot", "10"), ("addr:street", "Rua dos Lagoeiros")]),
                none.clone()
            )
        );
        assert_eq!(
            lookup(lat, lng, "Rua Capitão Afonso Pala"),
            tags(&[("addr:street", "Rua Capitão Afonso Pala")])
        );
        // Without its type only in Brazil.
        assert_eq!(lookup(lat, lng, "CAPITÃO AFONSO PALA 3"), Lookup::NoStreet);
        for (line, street, number) in [
            (
                "AV N SENHORA DA PENHA, 356",
                "Avenida Nossa Senhora da Penha",
                "356",
            ),
            (
                "Av. Regis Bitencourt, 1.500",
                "Avenida Régis Bittencourt",
                "1500",
            ),
            ("Rua R BELO HORIZONTE, 7", "Rua Belo Horizonte", "7"),
            (
                "MARIZA DE SOUZA MENDES 31",
                "Avenida Mariza de Souza Mendes",
                "31",
            ),
            (
                "Avenida Presidente Kennedy, 3010 Campo da Aviacao",
                "Avenida Presidente Kennedy",
                "3010",
            ),
            ("RUA AMAZONAS, 668-CENTRO", "Rua Amazonas", "668"),
        ] {
            assert_eq!(lookup(blat, blng, line), found(street, number), "{line}");
        }
        assert_eq!(
            lookup(blat, blng, "BELO HORIZONTE S/N"),
            tags(&[
                ("addr:street", "Rua Belo Horizonte"),
                ("nohousenumber", "yes")
            ])
        );
        assert_eq!(
            lookup(blat, blng, "AV ASSUNCAO, 904"),
            found("Avenida Assunção", "904")
        );
        assert_eq!(streets.counts.single_addr_street.load(Ordering::Relaxed), 1);
        // Not outside Brazil and Portugal.
        assert_eq!(lookup(mlat, mlng, "Rua Assunção 3"), Lookup::NoStreet);
        // `Rua Amazonas` or `Avenida Amazonas`.
        assert_eq!(lookup(blat, blng, "AMAZONAS 336"), Lookup::NoStreet);
        // Not outside Brazil and Portugal.
        assert_eq!(lookup(mlat, mlng, "R IGREJA, 5"), Lookup::NoStreet);
        let c = &streets.counts;
        assert_eq!(c.portuguese_untyped.load(Ordering::Relaxed), 2);
        assert_eq!(c.portuguese_road.load(Ordering::Relaxed), 1);
        // `N107` finds the road with `ref=EN 107`.
        assert_eq!(
            lookup(lat, lng, "N107, Km 8.1"),
            tags(&[
                ("addr:milestone", "8.1"),
                ("addr:street", "Avenida Mário Brito"),
                ("addr:street:ref", "EN 107"),
            ])
        );
        assert_eq!(c.portuguese_after_name.load(Ordering::Relaxed), 1);
        assert_eq!(c.portuguese_street_number.load(Ordering::Relaxed), 1);
        assert_eq!(c.portuguese_several.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn test_better_spelling() {
        let better = |names: &[&'static str]| Streets::better_spelling(names);
        assert_eq!(
            better(&["rue du plat d'etain", "Rue du Plat d'Etain"]),
            Some("Rue du Plat d'Etain")
        );
        assert_eq!(better(&["Rue Kleber", "Rue Kléber"]), Some("Rue Kléber"));
        assert_eq!(
            better(&["Rue de l'Arc en Ciel", "Rue de l'arc-en-ciel"]),
            None
        );
        // Both have a capital letter and one accent.
        assert_eq!(better(&["Avenue des Noës", "Avenue des Noés"]), None);
        // Not spellings of one street.
        assert_eq!(better(&["Rue Haute", "rue Basse"]), None);
    }

    #[test]
    fn test_spelling_variants() {
        let dir = tempfile::tempdir().unwrap();
        // Austria: one road, spelled two ways in OSM, more often as
        // `Wiener Straße`; `Grazer Straße` and `Grazerstraße` as often;
        // `Linzer Straße` and `Linzerstraße` as often, but OSM's
        // addresses say `Linzerstraße`.
        let (lat, lng) = (48.2, 16.0);
        let near = (lat + 0.012, lng);
        let far = (lat - 0.012, lng);
        let row = |at: (f64, f64), name| (at.0, at.1, name, name);
        let streets = Streets::new(
            Some(table_at(
                dir.path(),
                "streets.table",
                &[
                    row((lat, lng), "Wiener Straße"),
                    row(near, "Wiener Straße"),
                    row(far, "Wienerstraße"),
                    row((lat, lng), "Grazer Straße"),
                    row(far, "Grazerstraße"),
                    row((lat, lng), "Linzer Straße"),
                    row(far, "Linzerstraße"),
                    row((lat, lng), "Europaring"),
                    row(far, "Europa-Ring Nord"),
                ],
            )),
            None,
        )
        .with_addr_streets(Some(table_at(
            dir.path(),
            "addr-streets.table",
            &[row((lat, lng), "Linzerstraße")],
        )));
        let lookup = |line| streets.lookup(&place(lat, lng, &[("addr:street_address", line)]));
        let found = |street: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:street", street)])
        };
        assert_eq!(lookup("Wienerstr. 7"), found("Wiener Straße", "7"));
        assert_eq!(lookup("Wiener Strasse 7"), found("Wiener Straße", "7"));
        assert_eq!(lookup("Grazer Straße 7"), Lookup::Ambiguous);
        assert_eq!(lookup("Linzer Str. 7"), found("Linzerstraße", "7"));
        assert_eq!(lookup("Europaring 7"), found("Europaring", "7"));
    }
}
