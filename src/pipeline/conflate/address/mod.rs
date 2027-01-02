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
//! Mainland China writes its lines in the same order, in simplified
//! characters and with a province first, as in
//! `浙江省杭州市拱墅区莫干山路813号5F`; they are read the same way, but
//! with `addr:province`, `addr:city` and `addr:district` for the
//! province, the prefecture-level city and the district or county. An
//! English line there with `No.` before the number, as in `No.379
//! Huabei Road`, is read by [Streets::lookup_chinese_english], which
//! finds OSM's street by its `name:en`. See "China" in
//! `docs/notes/2026-12-11-address-formats.md`.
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
//! The dispatch, [Streets::address] and [Streets::lookup_used], and
//! the street lookups that every country shares, are in this file. The
//! lookups for one country or region, such as [Streets::lookup_korean],
//! are in a submodule of their own (`korean.rs`), as are those for street
//! corners (`crossing.rs`) and roads at a kilometre (`milestone.rs`).
//!
//! `conflate` adds `addr:city` to a found address, spelled as OSM's own
//! addresses spell the city around the feature; see `city_names`.

use super::evidence::house_number;
use super::post_boxes::PostBoxCounts;
use super::warning::{Warning, osm_element};
use crate::matchers::address::is_dotted_letter;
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
    georgian_key, georgian_microdistrict_building, georgian_microdistrict_key, georgian_streets,
    georgian_village, greek_key, greek_km_number, greek_road_key, greek_road_within,
    greek_street_parts, greek_street_within, hash_units, highway, host_before_street,
    hungarian_road_ref, icelandic_dative, icelandic_street_part, is_georgian_street,
    is_town_centre, japanese_key, later_streets, letter_before_street, loose_key, malay_splits,
    mend_turkish_street, microdistrict_key, named_floors, names_georgian_district,
    neighbourhood_base, neighbourhood_key, number_after_km, number_after_street_number,
    number_and_street, numbered, numbered_road, only_directions, osm_house_number, osm_postcode,
    osm_unit, portuguese_numbered_road, portuguese_ref_key, postcodes, ref_key, ref_keys,
    road_names, same_french_street, same_georgian_microdistrict, same_georgian_street,
    same_greek_road, same_greek_street, same_malay_street, same_microdistrict, second_number,
    several_numbers, short_numbers, split_greek_line, split_greek_milestone, split_no_number,
    split_portuguese, split_street_address, split_two_streets, street_base, street_before_tail,
    street_number_head, street_side, street_without_number, tail_units, tidy_milestone,
    turkish_neighbourhood, turkish_street_key, turkish_title_case, unit_labels, unit_tail, units,
    units_in_sequence, units_with, unparsed, untyped_street, village_key, with_letter,
    without_city, without_lieu_dit, without_particles, without_street_type, without_thousands_dot,
};
use crate::matchers::address::{
    HUNGARIAN_EXTRA_WORDS, czech_numbers, hungarian_street_only, hungarian_tails,
    number_then_village, other_hungarian_type, polish_flat, polish_postcode, polish_street_head,
    same_czech_street, same_hungarian_street, same_hungarian_type, same_polish_street,
    strip_conscription_marker,
};
use crate::matchers::address::{
    IsraeliFit, IsraeliSplit, israeli_house_number, israeli_street, israeli_street_part,
};
use crate::matchers::address::{PostBoxFound, post_boxes};
use crate::matchers::address::{Style, is_indian_postcode, landmark_localities, landmark_streets};
use crate::matchers::address::{
    ascii_number, numbered_english_streets, taiwanese_addresses, taiwanese_neighbourhood,
    taiwanese_place_in, taiwanese_street_in,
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
use crate::matchers::address::{
    italian_street_number_head, italian_street_without_number, same_italian_street,
};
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

// Lookups for one country, region or kind of address, as more
// methods of [Streets]; see the module docs.
mod australian;
mod benelux;
mod colombian;
mod crossing;
mod cyrillic;
mod czech;
mod french;
mod georgian;
mod german;
mod greek;
mod hungarian;
mod indian;
mod iranian;
mod irish;
mod israeli;
mod italian;
mod japanese;
mod korean;
mod latvian;
mod malay;
mod milestone;
mod nordic;
mod north_american;
mod polish;
mod portuguese;
mod romanian;
mod taiwanese;
mod turkish;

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
    /// Found in France, Belgium or Luxembourg with a letter before the
    /// street that belongs to the house number (`52 B AVENUE DU
    /// MARECHAL FOCH`, `24 A avenue de la Porte Neuve`); see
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
    /// Streets in Turkey found with other spaces than written, as
    /// `Nene Hatun Caddesi` for `NENEHATUN CAD.`; see
    /// [Streets::find_turkish].
    turkish_spacing: AtomicU64,
    /// Streets in Turkey found with another type than written, as
    /// `Girne Bulvarı` for `Girne Caddesi`; see [Streets::find_turkish].
    turkish_other_type: AtomicU64,
    /// Two house numbers in Brazil and Portugal, given as a range or
    /// both; see [second_number].
    portuguese_several: AtomicU64,
    /// Lines in India whose street only the Indian rule finds, among
    /// shops, landmarks and localities; see [landmark_streets].
    indian_rest: AtomicU64,
    /// Of these, the ones with a house number too.
    indian_housenumber: AtomicU64,
    /// Lines in India without a street that name a village that OSM
    /// has nearby, which went into `addr:place`; see
    /// [landmark_localities].
    indian_place: AtomicU64,
    /// Lines in India that name a suburb, quarter or neighbourhood that
    /// OSM has nearby, which went into `addr:suburb`, with a street or
    /// without.
    indian_suburb: AtomicU64,
    /// Lines in Nigeria and Ghana whose street only the rule of
    /// [Style::WestAfrican] finds, as [Self::indian_rest] for India.
    west_african_rest: AtomicU64,
    /// Of these, the ones with a house number too.
    west_african_housenumber: AtomicU64,
    /// Lines in Nigeria and Ghana without a street that name a village
    /// that OSM has nearby, which went into `addr:place`.
    west_african_place: AtomicU64,
    /// Lines in Nigeria and Ghana that name a suburb, quarter or
    /// neighbourhood that OSM has nearby, which went into
    /// `addr:suburb`, with a street or without.
    west_african_suburb: AtomicU64,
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
    /// Found in Hungary as a street without a house number, as in
    /// `Kossuth Lajos utca` or `2045 Törökbálint, Tópark u.`; see
    /// [hungarian_street_only].
    hungarian_street_only: AtomicU64,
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
    /// Lines in Georgia without a street whose village was found, as
    /// in `ბოლნისის რაიონი, სოფელი კაზრეთი`; see
    /// [Streets::lookup_georgian_village].
    georgian_village: AtomicU64,
    /// Lines in Georgia whose microdistrict or quarter was found, as
    /// in `გლდანი, IV მ/რ, კორპუსი #99`; see
    /// [Streets::lookup_georgian_microdistrict].
    georgian_microdistrict: AtomicU64,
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
    /// Streets found in Italy with first names, titles or particles
    /// left out or added, as in `Via Garibaldi 193` for `Via Giuseppe
    /// Garibaldi`; see [same_italian_street].
    italian_street: AtomicU64,
    /// Found in Italy as a street without a house number, as in `Via
    /// dei Musicisti`; see [italian_street_without_number].
    italian_no_number: AtomicU64,
    /// Found in Italy from a street and house number with more text
    /// after them, as in `Via Ginori 77 Roma`; see
    /// [italian_street_number_head].
    italian_head: AtomicU64,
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
    /// Found in mainland China from a line in Chinese order, as in
    /// `浙江省杭州市拱墅区莫干山路813号`; see [Streets::lookup_taiwanese].
    china_found: AtomicU64,
    /// A line in mainland China in Chinese order whose street OSM
    /// doesn't have nearby, nor its place.
    china_no_street: AtomicU64,
    /// Found in mainland China from a line in English with `No.`, as in
    /// `No.379 Huabei Road`; see [Streets::lookup_chinese_english].
    china_english: AtomicU64,
    /// Found in mainland China, and the line names the province that
    /// the feature lies in.
    china_province: AtomicU64,
    /// ... or the prefecture-level city.
    china_city: AtomicU64,
    /// ... or the district or county.
    china_district: AtomicU64,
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
        // after the street, in India, Nigeria and Ghana, as
        // `addr:suburb`.
        if let Some(style) = landmark_style(atp)
            && let Some(line) = line
            && tags.iter().any(|(k, _)| k == "addr:street")
            && !tags
                .iter()
                .any(|(k, _)| k == "addr:suburb" || k == "addr:place")
        {
            let suburb = landmark_localities(line, style)
                .into_iter()
                .filter(|part| !used.iter().any(|u| overlaps(u, part)))
                .find_map(|part| match self.find_indian_locality(atp, part)? {
                    ("addr:suburb", name) => Some((part, name)),
                    _ => None,
                });
            if let Some((part, name)) = suburb {
                match style {
                    Style::Indian => &c.indian_suburb,
                    Style::WestAfrican => &c.west_african_suburb,
                }
                .fetch_add(1, Ordering::Relaxed);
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
        // `2. OG`, `Ground Floor`: as numbers, as the line writes them,
        // unless the lookup found a floor already, as a Chinese line's
        // floor right after its number (`珞喻路6号5F`).
        if let Some(line) = line
            && !tags.iter().any(|(k, _)| k == "addr:floor")
        {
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
        // Every path of [Self::lookup_any] may have put a warning among
        // the tags, also the ones for a single country that return
        // early, so take them out here, where no path can miss it: in
        // v0.10.3, `\0warning` leaked into `address.tags` of ten rows.
        let (mut lookup, line, mut codes) = self.lookup_any(atp, used);
        for code in Self::take_warnings(&mut lookup) {
            if !codes.contains(&code) {
                codes.push(code);
            }
        }
        (lookup, line, codes)
    }

    /// [Self::lookup_used], but the tags of what it found may still
    /// hold warnings under [WARNING_TAG].
    fn lookup_any<'p>(
        &self,
        atp: &'p Place,
        used: &mut Vec<&'p str>,
    ) -> (Lookup, Option<&'p str>, Vec<&'static str>) {
        if in_country(atp, "JP") {
            let line = one_line(atp);
            return (self.lookup_japanese(line, atp, used), line, Vec::new());
        }
        if (in_country(atp, "TW") || in_country(atp, "CN"))
            && let Some(line) = one_line(atp)
            && let Some(found) = self.lookup_taiwanese(line, atp, used)
        {
            return (found, Some(line), Vec::new());
        }
        // `No.379 Huabei Road, Shahekou District`.
        if in_country(atp, "CN")
            && let Some(line) = one_line(atp)
            && let Some(found) = self.lookup_chinese_english(atp, line, used)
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
                // `Via Ginori 77 Roma`, `Via dei Musicisti`
                if let Some(line) = one_line(atp)
                    && let Some(found) = self.lookup_italian_rest(atp, line, used)
                {
                    return (found, Some(line), Vec::new());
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
        // `Via Roma 33 Azzano San Paolo`, which the general rules read
        // as the street `Via Roma 33 Azzano San` and the number `Paolo`.
        if let (Lookup::NoStreet | Lookup::Unsplit, Some(line)) = (&lookup, line) {
            used.clear();
            if let Some(found) = self.lookup_italian_rest(atp, line, used) {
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
        // `24 A avenue de la Porte Neuve`: as in France, but Belgium and
        // Luxembourg join the letter to the number, as `24A`.
        if matches!(found, Err(Lookup::NoStreet))
            && (in_country(atp, "BE") || in_country(atp, "LU"))
            && housenumber.bytes().all(|b| b.is_ascii_digit())
            && let Some((letter, rest)) = letter_before_street(street)
        {
            let (mut letter_found, letter_loose) = find(rest);
            if matches!(letter_found, Err(Lookup::NoStreet)) {
                letter_found = self.find_benelux_street(atp, rest);
            }
            if letter_found.is_ok() {
                self.counts.french_letter.fetch_add(1, Ordering::Relaxed);
                used.push(&street[..letter.len_utf8()]);
                osm_number = Some(format!("{housenumber}{letter}"));
                (found, loose, street) = (letter_found, letter_loose, rest);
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
            // `PTT Sokak` and `PTT Sokağı`, both in OSM nearby and in
            // as many cells: the one spelled as written.
            Err(Lookup::Ambiguous) if in_country(atp, "TR") => {
                let written = match_key(&mend_turkish_street(street));
                let exact = |name: &str| match_key(name) == written;
                return Self::find_in(table, cell, exact, self.addr_streets.as_ref())
                    .or(Err(Lookup::Ambiguous));
            }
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
        match self.find_turkish(atp, street) {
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
        // Not ambiguous, so that [Self::find_shortened_street] still
        // runs for `VIA L.GIUNTINI`.
        if let Ok(name) = self.find_italian(atp, street) {
            return Ok(name);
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
            turkish_spacing = get(&c.turkish_spacing),
            turkish_other_type = get(&c.turkish_other_type),
            portuguese_several = get(&c.portuguese_several),
            portuguese_after_name = get(&c.portuguese_after_name),
            indian_rest = get(&c.indian_rest),
            indian_housenumber = get(&c.indian_housenumber),
            indian_place = get(&c.indian_place),
            indian_suburb = get(&c.indian_suburb),
            west_african_rest = get(&c.west_african_rest),
            west_african_housenumber = get(&c.west_african_housenumber),
            west_african_place = get(&c.west_african_place),
            west_african_suburb = get(&c.west_african_suburb),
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
            hungarian_street_only = get(&c.hungarian_street_only),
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
            georgian_village = get(&c.georgian_village),
            georgian_microdistrict = get(&c.georgian_microdistrict),
            georgian_street = get(&c.georgian_street),
            israeli_street = get(&c.israeli_street),
            latvian_street = get(&c.latvian_street),
            italian_street = get(&c.italian_street),
            italian_no_number = get(&c.italian_no_number),
            italian_head = get(&c.italian_head),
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
            china_found = get(&c.china_found),
            china_no_street = get(&c.china_no_street),
            china_english = get(&c.china_english),
            china_province = get(&c.china_province),
            china_city = get(&c.china_city),
            china_district = get(&c.china_district),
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
/// A Chinese `addr:street_address` without a number, such as the
/// `浙江省宁波市` of `starbucks_cn`, gives way to an `addr:full` that
/// holds it and more, with a digit.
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
    let longer = || match (tag("addr:street_address"), tag("addr:full")) {
        // `浙江省宁波市` and `浙江省宁波市, 浙江省宁波市高新区梅墟路496号,
        // 宁波市, 315000`: a Chinese street address without a number,
        // which only names the province and city, and the whole address
        // in `addr:full` (`starbucks_cn`).
        (Some(short), Some(full))
            if short
                .chars()
                .any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
                && !short.chars().any(|c| c.is_numeric())
                && full.len() > short.len()
                && full.contains(short)
                && full.chars().any(|c| c.is_numeric()) =>
        {
            Some(full)
        }
        (Some(short), _) => Some(short),
        (None, full) => full,
    };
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
        // `YILMAZ MAH. EDİRNE CADDESİ` and `A`, as `turk_telekom_tr`
        // gives its addresses: the neighbourhood and the street in
        // `addr:street`, and often no number but a letter, an `X` or
        // `UNKNOWN` in `addr:housenumber`.
        if in_country(atp, "TR")
            && let SplitAddress::StreetOnly { street: s } = split_street_address(street)
            && s.len() < street.len()
        {
            if housenumber.chars().any(|c| c.is_ascii_digit()) {
                return Ok((Parts::Street(s, housenumber), None));
            }
            return Ok((Parts::StreetOnly(s), None));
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
/// How the country of `atp` writes one-line addresses among shops,
/// landmarks and localities, for [Streets::lookup_indian_rest]: India,
/// or Nigeria and Ghana. `None` elsewhere.
fn landmark_style(atp: &Place) -> Option<Style> {
    if in_country(atp, "IN") {
        Some(Style::Indian)
    } else if in_country(atp, "NG") || in_country(atp, "GH") {
        Some(Style::WestAfrican)
    } else {
        None
    }
}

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

/// Whether `atp` is in Italy, San Marino or Vatican City, which write
/// their addresses alike: by its `addr:country`, or else by where it
/// lies.
fn in_italy(atp: &Place) -> bool {
    ["IT", "SM", "VA"].iter().any(|code| in_country(atp, code))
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
    if is_hungary(atp) {
        let number = housenumber.trim();
        let number = number
            .strip_suffix('.')
            .filter(|n| n.ends_with(|c: char| c.is_alphanumeric()))
            .unwrap_or(number);
        // `66.H`, `119./C` as `66/H`, `119/C`.
        if is_dotted_letter(number)
            && let Some((digits, letter)) = number.split_once('.')
        {
            return format!("{digits}/{}", letter.trim_start_matches('/'));
        }
        if number.len() < housenumber.trim().len() {
            return tidy_housenumber(number);
        }
    }
    // `1 A`, `11a` as `1A`, `11A`, as Latvia's address register and
    // OSM Latvia write them.
    if in_latvia(atp)
        && let Some(number) = benelux_house_number(housenumber)
    {
        return number.to_uppercase();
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

    pub(super) fn place(lat: f64, lng: f64, tags: &[(&str, &str)]) -> Place {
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

    pub(super) fn table(
        dir: &std::path::Path,
        rows: &[(f64, f64, &str, &str)],
    ) -> StreetTable<'static> {
        table_at(dir, "streets.table", rows)
    }

    pub(super) fn table_at(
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

    pub(super) fn tags(found: &[(&str, &str)]) -> Lookup {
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
