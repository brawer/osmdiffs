//! Logic for matching AllThePlaces with OpenStreetMap features.

use crate::places::Place;
use crate::tables::{Feature, StringPool};
use anyhow::{Context, Result};
use deepsize::DeepSizeOf;
use geo_traits::to_geo::ToGeoGeometry;
use s2::{point::Point, s1::ChordAngle};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use wkb::reader::read_wkb;

pub(crate) mod address;
pub mod brand_domains;
pub mod brand_names;
pub mod category;
pub mod contact;
pub(crate) mod former_brands;
pub(crate) mod host_service;
mod infrastructure_matcher;
pub(crate) mod official_id;
mod parking_matcher;
mod poi_matcher;
pub(crate) mod post_partner;
pub(crate) mod street;
mod transit_matcher;
pub(crate) use infrastructure_matcher::kind_name as infrastructure_kind;
pub(crate) use infrastructure_matcher::{
    fountain_osm_ref, is_fountain, is_recycling_container, recycling_materials,
};
pub(crate) use transit_matcher::{IFOPT_KEYS, is_stop as is_transit_stop, split_values, swiss_uic};

/// Mean Earth radius, in meters -- used throughout this module to turn
/// S2 `Angle`s (dimensionless, on the unit sphere) into real-world
/// distances.
const EARTH_RADIUS_METERS: f64 = 6_371_000.0;

/// A bitmask to speed up the matching of AllThePlaces with OpenStreetMap.
///
/// The mask provides a first, very rough way to exclude matches. For example,
/// the bitmask for a shop (`MatchMask::SHOP`) typically does not intersect the bitmask
/// for a gas station (`MachMask::FUEL`) or a tree (`MatchMask::SHRUBBERY`).
///
/// For example, when we look for OSM features in the spatial neighborhood of a clothes
/// shop in AllThePlaces, this bitmask makes it possible to very efficiently skip over
/// any features that cannot possibly match, such as nearby benches, gas stations
/// or trees. Note that multiple bits may be set in a bitmask, such as when
/// an OpenStreetMap feature is tagged as both `shop=supermarket` and `amenity=fuel`.
///
/// # Examples
///
/// ```text
/// let mut shop = MatchMask::default();
/// shop.add_tag("shop", "clothes");
/// shop.add_tag("name", "Capybara T-Shirts");
///
/// let mut bench = MatchMask::default();
/// bench.add_tag("amenity", "bench");
/// bench.add_tag("color", "red");
///
/// assert_eq!(!shop.intersects(bench), false);
/// ```
///
/// Bits come in two kinds. *Category* bits (`SHOP`, `RESTAURANT`, ...,
/// `SHRUBBERY`) say what kind of thing a feature is, and two features
/// can only match if they share one. *Modifier* bits (`LARGE`,
/// `IMPORTANT`) say something about a feature on top of its category:
/// how far away a match may be ([match_distance]), or how much it
/// matters ([MatchMask::importance]). Modifier bits never make two
/// features match candidates, so a railway platform and a camp site,
/// both `LARGE`, don't match each other.
#[derive(
    Clone, Copy, Debug, DeepSizeOf, Default, Deserialize, PartialEq, Eq, Ord, PartialOrd, Serialize,
)]
#[repr(transparent)]
pub struct MatchMask(pub u16);

impl MatchMask {
    pub const SHOP: MatchMask = MatchMask(1 << 0);
    pub const RESTAURANT: MatchMask = MatchMask(1 << 1);
    pub const LODGING: MatchMask = MatchMask(1 << 2);
    pub const SCHOOL: MatchMask = MatchMask(1 << 3);
    pub const TRANSIT: MatchMask = MatchMask(1 << 4);
    pub const PARKING: MatchMask = MatchMask(1 << 5);
    pub const FUEL: MatchMask = MatchMask(1 << 6);
    pub const SHRUBBERY: MatchMask = MatchMask(1 << 7);
    pub const STREET_FURNITURE: MatchMask = MatchMask(1 << 8);
    /// Features with an official ID that both sides share, such as a
    /// French school's UAI; see [official_id::OFFICIAL_IDS]. Many of
    /// them, such as historic places, are of no other kind we match.
    pub const OFFICIAL_ID: MatchMask = MatchMask(1 << 11);

    /// Modifier bit: large objects such as railway platforms, which
    /// get a longer [match_distance].
    const LARGE: MatchMask = MatchMask(1 << 9);

    /// Modifier bit: places that matter a lot to map users whatever
    /// their category, such as defibrillators or hospitals. Raises
    /// [MatchMask::importance].
    const IMPORTANT: MatchMask = MatchMask(1 << 10);

    /// Modifier bit: places that matter less to map users than others
    /// of their category, such as insurance agencies, which match like
    /// shops. Lowers [MatchMask::importance] to at most
    /// [MatchMask::UNIMPORTANT_MAX].
    const UNIMPORTANT: MatchMask = MatchMask(1 << 12);

    /// The highest importance of a feature with the `UNIMPORTANT` bit:
    /// below shops (0.7) and fuel stations (0.6), above parking (0.4).
    const UNIMPORTANT_MAX: f32 = 0.5;

    /// The category bits; see the type's documentation.
    const CATEGORY_BITS: u16 = Self::SHOP.0
        | Self::RESTAURANT.0
        | Self::LODGING.0
        | Self::SCHOOL.0
        | Self::TRANSIT.0
        | Self::PARKING.0
        | Self::FUEL.0
        | Self::SHRUBBERY.0
        | Self::STREET_FURNITURE.0
        | Self::OFFICIAL_ID.0;

    /// The importance of each category bit, for [MatchMask::importance].
    const CATEGORY_IMPORTANCE: [(MatchMask, f32); 10] = [
        (Self::SCHOOL, 0.8),
        (Self::TRANSIT, 0.8),
        (Self::SHOP, 0.7),
        (Self::RESTAURANT, 0.7),
        (Self::LODGING, 0.7),
        (Self::FUEL, 0.6),
        (Self::PARKING, 0.4),
        (Self::STREET_FURNITURE, 0.2),
        (Self::SHRUBBERY, 0.1),
        // The same as a feature of no known category.
        (Self::OFFICIAL_ID, 0.3),
    ];

    /// True if no category bit is set, i.e. the feature can't match
    /// anything. Modifier bits alone don't count.
    pub fn is_empty(&self) -> bool {
        self.0 & Self::CATEGORY_BITS == 0
    }

    /// How much a feature with this mask matters to map users, judged by
    /// its kind alone, from 0.0 to 1.0: 1.0 if `IMPORTANT` is set,
    /// otherwise the highest importance among its category bits, or 0.3
    /// if it has none, but at most [MatchMask::UNIMPORTANT_MAX] if
    /// `UNIMPORTANT` is set. Deliberately coarse; it is one of several
    /// signals for ranking features
    /// ([brawer/osmdiffs#713](https://github.com/brawer/osmdiffs/issues/713)),
    /// along with the location's and the brand's popularity.
    pub fn importance(&self) -> f32 {
        if self.0 & Self::IMPORTANT.0 != 0 {
            return 1.0;
        }
        let importance = Self::CATEGORY_IMPORTANCE
            .iter()
            .filter(|(bit, _)| self.0 & bit.0 != 0)
            .map(|&(_, importance)| importance)
            .reduce(f32::max)
            .unwrap_or(0.3);
        if self.0 & Self::UNIMPORTANT.0 != 0 {
            importance.min(Self::UNIMPORTANT_MAX)
        } else {
            importance
        }
    }

    pub fn add_tag(&mut self, key: &str, value: &str) {
        self.0 |= match (key, value) {
            ("amenity", "arts_centre") => Self::SHOP.0,
            // Matched by [host_service], which needs the bit so that
            // `import_atp` keeps ATMs; an OSM ATM is no deletion
            // candidate, since `infrastructure_kind` doesn't know it.
            ("amenity", "atm") => Self::STREET_FURNITURE.0,
            ("amenity", "bank") => Self::SHOP.0,
            ("amenity", "bar") => Self::RESTAURANT.0,
            ("amenity", "biergarten") => Self::RESTAURANT.0,
            ("amenity", "bench") => Self::STREET_FURNITURE.0,
            // Bike-share docking stations and drop-off points sit close
            // together and are often all named after their operator, so
            // treat them as small street furniture, not as shops. A
            // staffed rental shop (`bicycle_rental=shop`) is still a shop.
            ("amenity", "bicycle_rental") => Self::STREET_FURNITURE.0,
            ("amenity", "bbq") => Self::STREET_FURNITURE.0,
            ("amenity", "bicycle_parking") => Self::STREET_FURNITURE.0,
            ("amenity", "bicycle_repair_station") => Self::STREET_FURNITURE.0,
            ("amenity", "bureau_de_change") => Self::SHOP.0,
            ("amenity", "cafe") => Self::RESTAURANT.0,
            ("amenity", "car_rental") => Self::SHOP.0,
            ("amenity", "cinema") => Self::SHOP.0,
            ("amenity", "clinic") => Self::SHOP.0 | Self::IMPORTANT.0,
            ("amenity", "college") => Self::SCHOOL.0,
            ("amenity", "childcare") => Self::SCHOOL.0,
            ("amenity", "dentist") => Self::SHOP.0,
            ("amenity", "doctors") => Self::SHOP.0,
            ("amenity", "drinking_water") => Self::STREET_FURNITURE.0,
            ("amenity", "driving_school") => Self::SCHOOL.0,
            ("amenity", "charging_station") => Self::FUEL.0,
            ("amenity", "ferry_terminal") => Self::TRANSIT.0,
            ("amenity", "fast_food") => Self::RESTAURANT.0,
            ("amenity", "fire_station") => Self::SHOP.0 | Self::IMPORTANT.0,
            ("amenity", "food_court") => Self::RESTAURANT.0,
            ("amenity", "fountain") => Self::STREET_FURNITURE.0,
            ("amenity", "fuel") => Self::FUEL.0,
            ("amenity", "grit_bin") => Self::STREET_FURNITURE.0,
            ("amenity", "hospital") => Self::SHOP.0 | Self::IMPORTANT.0,
            ("amenity", "ice_cream") => Self::SHOP.0,
            ("amenity", "kindergarten") => Self::SCHOOL.0,
            ("amenity", "letter_box") => Self::STREET_FURNITURE.0,
            ("amenity", "library") => Self::SHOP.0,
            ("amenity", "money_transfer") => Self::SHOP.0,
            ("amenity", "motorcycle_parking") => Self::PARKING.0,
            ("amenity", "nightclub") => Self::SHOP.0,
            ("amenity", "parcel_locker") => Self::STREET_FURNITURE.0,
            ("amenity", "parking") => Self::PARKING.0,
            ("amenity", "pharmacy") => Self::SHOP.0 | Self::IMPORTANT.0,
            ("amenity", "place_of_worship") => Self::SHOP.0,
            ("amenity", "police") => Self::SHOP.0 | Self::IMPORTANT.0,
            ("amenity", "post_box") => Self::STREET_FURNITURE.0,
            ("amenity", "post_office") => Self::SHOP.0,
            ("amenity", "public_bookcase") => Self::STREET_FURNITURE.0,
            ("amenity", "pub") => Self::RESTAURANT.0,
            ("amenity", "recycling") => Self::STREET_FURNITURE.0,
            ("amenity", "studio") => Self::SHOP.0,
            ("amenity", "taxi") => Self::TRANSIT.0,
            ("amenity", "telephone") => Self::STREET_FURNITURE.0,
            ("amenity", "theatre") => Self::SHOP.0,
            ("amenity", "toilets") => Self::STREET_FURNITURE.0,
            ("amenity", "trolley_bay") => Self::STREET_FURNITURE.0,
            ("amenity", "restaurant") => Self::RESTAURANT.0,
            ("amenity", "school") => Self::SCHOOL.0,
            ("amenity", "veterinary") => Self::SHOP.0,
            ("amenity", "university") => Self::SCHOOL.0,
            ("amenity", "vending_machine") => Self::STREET_FURNITURE.0,
            ("amenity", "waste_basket") => Self::STREET_FURNITURE.0,
            ("amenity", "water_point") => Self::STREET_FURNITURE.0,
            ("amenity", "watering_place") => Self::STREET_FURNITURE.0,

            ("barrier", "fence") => Self::STREET_FURNITURE.0,
            ("barrier", "gate") => Self::STREET_FURNITURE.0,
            ("barrier", "hedge") => Self::SHRUBBERY.0,
            ("barrier", "stile") => Self::STREET_FURNITURE.0,

            ("bicycle_rental", "shop") => Self::SHOP.0,

            // A public employment agency, such as France Travail, which
            // OSM tags `office=government` and AllThePlaces
            // `office=employment_agency`; see `office` below.
            ("government", "employment_agency") => Self::SHOP.0 | Self::UNIMPORTANT.0,

            ("healthcare", "no") => 0,
            ("healthcare", "clinic" | "hospital" | "pharmacy") => Self::SHOP.0 | Self::IMPORTANT.0,
            ("healthcare", _) => Self::SHOP.0,

            ("emergency", "acess_point") => Self::STREET_FURNITURE.0,
            ("emergency", "assembly_point") => Self::STREET_FURNITURE.0,
            ("emergency", "bleed_control_kit") => Self::STREET_FURNITURE.0,
            ("emergency", "defibrillator") => Self::STREET_FURNITURE.0 | Self::IMPORTANT.0,
            ("emergency", "disaster_help_point") => Self::STREET_FURNITURE.0,
            ("emergency", "fire_alarm_box") => Self::STREET_FURNITURE.0,
            ("emergency", "fire_hydrant") => Self::STREET_FURNITURE.0,
            ("emergency", "first_aid_kit") => Self::STREET_FURNITURE.0,
            ("emergency", "key_depot") => Self::STREET_FURNITURE.0,
            ("emergency", "rescue_box") => Self::STREET_FURNITURE.0,
            ("emergency", "shower") => Self::STREET_FURNITURE.0,

            ("highway", "bus_stop") => Self::TRANSIT.0,
            ("highway", "elevator") => Self::STREET_FURNITURE.0,
            ("highway", "fake_speed_camera") => Self::STREET_FURNITURE.0,
            ("highway", "ladder") => Self::STREET_FURNITURE.0,
            ("highway", "milestone") => Self::STREET_FURNITURE.0,
            ("highway", "speed_camera") => Self::STREET_FURNITURE.0,
            ("highway", "street_lamp") => Self::STREET_FURNITURE.0,
            ("highway", "traffic_sign") => Self::STREET_FURNITURE.0,
            ("highway", "traffic_signals") => Self::STREET_FURNITURE.0,

            ("historic", "boundary_stone") => Self::STREET_FURNITURE.0,
            ("historic", "wayside_cross") => Self::STREET_FURNITURE.0,
            ("historic", "wayside_shrine") => Self::STREET_FURNITURE.0,

            ("leisure", "adult_gaming_centre") => Self::SHOP.0,
            ("leisure", "amusement_arcade") => Self::SHOP.0,
            ("leisure", "bandstand") => Self::STREET_FURNITURE.0,
            ("leisure", "bird_hide") => Self::STREET_FURNITURE.0,
            ("leisure", "bowling_alley") => Self::SHOP.0,
            ("leisure", "dance") => Self::SHOP.0,
            ("leisure", "fitness_centre") => Self::SHOP.0,
            ("leisure", "sports_centre") => Self::SHOP.0,
            ("leisure", "minigolf") => Self::SHOP.0,
            ("leisure", "firepit") => Self::STREET_FURNITURE.0,
            ("leisure", "hot_tub") => Self::STREET_FURNITURE.0,
            ("leisure", "playground") => Self::SHOP.0,
            ("leisure", "picnic_table") => Self::STREET_FURNITURE.0,
            ("leisure", "resort") => Self::SHOP.0,
            ("leisure", "water_park") => Self::SHOP.0,

            ("man_made", "cutline") => 0,
            ("man_made", _) => Self::STREET_FURNITURE.0,

            ("natural", "bush") => Self::SHRUBBERY.0,
            ("natural", "heath") => Self::SHRUBBERY.0,
            ("natural", "plant") => Self::SHRUBBERY.0,
            ("natural", "shrub") => Self::SHRUBBERY.0,
            ("natural", "shrubbery") => Self::SHRUBBERY.0,
            ("natural", "tree") => Self::SHRUBBERY.0,
            ("natural", "trees") => Self::SHRUBBERY.0,
            ("natural", "tree_group") => Self::SHRUBBERY.0,
            ("natural", "tree_row") => Self::SHRUBBERY.0,

            // Offices that behave like shops: a branded place at an
            // address, often with a web page per branch; see
            // [brawer/osmdiffs#1018](https://github.com/brawer/osmdiffs/issues/1018).
            // They matter less to map users than shops.
            // Employment agencies were added in
            // [brawer/osmdiffs#1051](https://github.com/brawer/osmdiffs/issues/1051).
            ("office", "employment_agency") => Self::SHOP.0 | Self::UNIMPORTANT.0,
            ("office", "estate_agent") => Self::SHOP.0 | Self::UNIMPORTANT.0,
            ("office", "financial_advisor") => Self::SHOP.0 | Self::UNIMPORTANT.0,
            ("office", "insurance") => Self::SHOP.0 | Self::UNIMPORTANT.0,
            ("office", "tax_advisor") => Self::SHOP.0 | Self::UNIMPORTANT.0,

            ("power", "cable") => 0,
            ("power", "line") => 0,
            ("power", "minor_cable") => 0,
            ("power", "minor_line") => 0,
            ("power", "no") => 0,
            ("power", "yes") => 0,
            ("power", _) => Self::STREET_FURNITURE.0,

            // A postal counter in another business, which AllThePlaces
            // lists as `amenity=yes`; see [post_partner].
            ("post_office", "post_partner") => Self::SHOP.0,

            ("public_transport", "no") => 0,
            ("public_transport", "platform") => Self::TRANSIT.0 | Self::LARGE.0,
            ("public_transport", _) => Self::TRANSIT.0,

            ("railway", "platform") => Self::TRANSIT.0 | Self::LARGE.0,

            ("school", "no") => 0,
            ("school", _) => Self::SCHOOL.0,

            ("shop", "no") => 0,
            ("shop", _) => Self::SHOP.0,

            ("tourism", "alpine_hut") => Self::LODGING.0,
            ("tourism", "apartment") => Self::LODGING.0,
            ("tourism", "apartments") => Self::LODGING.0,
            ("tourism", "cabin") => Self::LODGING.0,
            ("tourism", "camp_site") => Self::LODGING.0 | Self::LARGE.0,
            ("tourism", "caravan_site") => Self::LODGING.0 | Self::LARGE.0,
            ("tourism", "guest_house") => Self::LODGING.0,
            ("tourism", "hostel") => Self::LODGING.0,
            ("tourism", "hotel") => Self::LODGING.0,
            ("tourism", "hotel;motel") => Self::LODGING.0,
            ("tourism", "motel") => Self::LODGING.0,
            ("tourism", "museum") => Self::SHOP.0,
            ("tourism", "wilderness_hut") => Self::LODGING.0,

            ("tower", _) => Self::STREET_FURNITURE.0,

            (key, _) if official_id::is_official_id_key(key) => Self::OFFICIAL_ID.0,

            _ => 0,
        }
    }

    /// True if `category` is the only category bit of `self`, such as
    /// `STREET_FURNITURE` for a bench.
    pub fn has_only(&self, category: MatchMask) -> bool {
        self.0 & Self::CATEGORY_BITS == category.0
    }

    /// True if `self` and `other` share a category bit, i.e. features
    /// with these masks may match. Modifier bits are ignored.
    #[inline]
    pub fn intersects(&self, other: &Self) -> bool {
        (self.0 & other.0 & Self::CATEGORY_BITS) != 0
    }
}

/// True if `key` says what kind of place a feature is, such as `shop`
/// or `aeroway`: the primary keys of the OpenStreetMap wiki's
/// [Map features](https://wiki.openstreetmap.org/wiki/Map_features),
/// plus `club`, `police` and `advertising`. `import_atp` counts a
/// feature whose [MatchMask] is empty as `no_kind` if it has none of
/// them, and as `unknown_kind` otherwise, so that we can tell features
/// that say nothing about what they are, such as address lists, from
/// kinds we don't match yet, such as `amenity=payment_centre`.
pub fn is_kind_key(key: &str) -> bool {
    matches!(
        key,
        "advertising"
            | "aerialway"
            | "aeroway"
            | "amenity"
            | "barrier"
            | "boundary"
            | "building"
            | "club"
            | "craft"
            | "emergency"
            | "geological"
            | "healthcare"
            | "highway"
            | "historic"
            | "landuse"
            | "leisure"
            | "man_made"
            | "military"
            | "natural"
            | "office"
            | "place"
            | "police"
            | "power"
            | "public_transport"
            | "railway"
            | "route"
            | "shop"
            | "telecom"
            | "tourism"
            | "water"
            | "waterway"
    )
}

/// Return the maximal spatial distance we allow so that another feature
/// is still considered close enough to be a potential match.
/// The returned distance depends on the MatchMask, which is derived
/// from the feature’s tags. Currently, the distances are as follows:
///
/// * 10 meters for ‘small’ features such as trees, benches or trash cans;
/// * 400 meters for ‘medium’ features such as shops or schools;
/// * 1000 meters for ‘large’ features such as railway platforms.
///
/// For performance reasons, the result is not returned in meters,
/// but as an equivalent ChordAngle of the S2 spherical geometry library.
pub fn match_distance(mask: &MatchMask) -> ChordAngle {
    const SMALL_BITS: u16 = MatchMask::SHRUBBERY.0 | MatchMask::STREET_FURNITURE.0;
    let categories = mask.0 & MatchMask::CATEGORY_BITS;
    let has_only_small_bits = (categories & SMALL_BITS) == categories && categories != 0;
    if has_only_small_bits {
        *SMALL_DISTANCE
    } else if mask.0 & MatchMask::LARGE.0 != 0 {
        *LARGE_DISTANCE
    } else {
        *MEDIUM_DISTANCE
    }
}

static SMALL_DISTANCE: LazyLock<ChordAngle> = LazyLock::new(|| meters_to_chord_angle(10.0));
static MEDIUM_DISTANCE: LazyLock<ChordAngle> = LazyLock::new(|| meters_to_chord_angle(400.0));
static LARGE_DISTANCE: LazyLock<ChordAngle> = LazyLock::new(|| meters_to_chord_angle(1000.0));

pub(crate) fn meters_to_chord_angle(radius_meters: f64) -> ChordAngle {
    use s2::s1::angle::{Angle, Rad};
    ChordAngle::from(Angle::from(Rad(radius_meters / EARTH_RADIUS_METERS)))
}

/// An OpenStreetMap feature under consideration as a match candidate.
/// Kept as its own type (rather than threading `&Feature`/`&StringPool`
/// through `Matcher` separately) so a future hydration step -- for
/// derived data that's *not* cheap to recompute on every access, e.g. a
/// decoded `geo::Geometry` for Hausdorff-distance scoring, or a
/// pre-tokenized name for Token Sort Ratio matching -- can attach fields
/// here without another trait-signature change.
pub struct OsmCandidate<'a> {
    pub feature: &'a Feature,
    pub strings: &'a StringPool<'a>,
}

impl<'a> OsmCandidate<'a> {
    /// Decodes `feature.tags` -- flat `[key_id, value_id, ...]` pairs of
    /// `StringPool` indices -- into `(key, value)` string pairs. Cheap: a
    /// handful of string-pool lookups.
    pub fn tags(&self) -> impl Iterator<Item = (&'a str, &'a str)> + Clone + '_ {
        self.feature
            .tags
            .as_chunks::<2>()
            .0
            .iter()
            .map(move |[k, v]| (self.strings.get(*k as usize), self.strings.get(*v as usize)))
    }

    /// Decodes `feature.geometry_wkb` into a `geo::Geometry`. Not cheap
    /// -- allocates real nested structures, non-trivially so for a
    /// complex polygon -- so callers should only do this when they
    /// actually need the shape (e.g. to compute a centroid for distance
    /// scoring), not on every candidate unconditionally.
    pub fn geometry(&self) -> Result<geo::Geometry<f64>> {
        Ok(read_wkb(&self.feature.geometry_wkb)
            .context("failed to decode feature geometry")?
            .to_geometry())
    }
}

/// Trait for objects that can score a match candidate. Turning a
/// matched pair into a proposed edit is a separate concern, handled by
/// `crate::pipeline::edits` instead.
pub trait Matcher {
    fn score_osm_candidate(&self, candidate: &OsmCandidate) -> f64;

    /// Which rule makes `candidate` match, such as `brand_wikidata` or
    /// `same_id`, for the `match.evidence.rule` column of
    /// `conflated.parquet`. Only called for candidates with a positive
    /// score.
    fn rule(&self, candidate: &OsmCandidate) -> &'static str;

    /// Every rule of [Rules::NAMES] that agrees for `candidate`, not
    /// only the one that decided, for the `match.evidence.rules` column
    /// of `conflated.parquet`. A rule that comes after the deciding one
    /// may agree too, such as `brand_name` when `contact` decided; that
    /// lets one measure a rule's precision on all the rows where it
    /// fires. Empty for matchers whose rules exclude each other. Only
    /// called for candidates with a positive score.
    fn rules(&self, _candidate: &OsmCandidate) -> Rules {
        Rules::default()
    }

    /// True if the AllThePlaces feature counts for the coverage that
    /// deletion candidates go by (see `pipeline::conflate::deletion`):
    /// an unmatched OSM feature of a brand that ATP covers in its
    /// country may be gone. False for a matcher whose evidence is too
    /// weak to say that a feature it doesn't match is gone.
    fn counts_for_coverage(&self) -> bool {
        true
    }

    /// True if an AllThePlaces feature that this matcher doesn't match
    /// goes into `conflated.parquet` as `missing_in_osm`. False for a
    /// matcher that can only confirm a match, such as one on a street
    /// address alone: without it, the feature had no matcher and no row,
    /// and failing to match by address doesn't say it is missing.
    fn reports_missing(&self) -> bool {
        true
    }

    /// True if an AllThePlaces feature that this matcher doesn't match
    /// goes into `conflated.parquet` as `located_in` its host, when it
    /// has one in OpenStreetMap; see `pipeline::conflate::located_in`.
    /// By default, as for [Matcher::reports_missing], since a host is
    /// the other way of not having a match. True for postal partners,
    /// whose host is where OSM puts them, while a partner without one
    /// isn't missing.
    fn reports_located_in(&self) -> bool {
        self.reports_missing()
    }

    /// True if no two AllThePlaces features of the same spider should
    /// match the same OpenStreetMap feature, such as two bus platforms
    /// of a stop, or two branches of a chain. Features of different
    /// spiders may still share one, such as car dealers of several
    /// brands in one OSM building. See `pipeline::conflate` for how
    /// conflicts are resolved.
    fn is_exclusive(&self) -> bool {
        false
    }

    /// For an exclusive matcher, true if `candidate` may match even
    /// when another AllThePlaces feature of the same spider matches it
    /// too, such as an OSM platform that carries the IDs of several
    /// quays. Only called for candidates with a positive score.
    fn may_share(&self, _candidate: &OsmCandidate) -> bool {
        false
    }

    /// For an exclusive matcher, how close another AllThePlaces
    /// feature of the same spider must be for this one to share the
    /// OSM feature that the other one took. Some spiders list several
    /// things at one place, such as the sales and service departments
    /// of a car dealer, which OSM often maps as one feature. `None` if
    /// no feature may share for being close.
    fn colocated_radius(&self) -> Option<ChordAngle> {
        None
    }

    /// How far away candidates may be, if the matcher knows better than
    /// [match_distance], which goes by the ATP feature's kind alone. For
    /// example, Deutsche Post boxes need 100 m, while [match_distance]
    /// gives all street furniture 10 m.
    fn max_distance(&self) -> Option<ChordAngle> {
        None
    }

    /// Which OSM features to score, if not those whose [MatchMask]
    /// intersects the ATP feature's: a postal partner may be in any
    /// kind of business.
    fn query_mask(&self) -> Option<MatchMask> {
        None
    }
}

/// A set of the rules that [Matcher::rules] can report, one bit for
/// each of [Rules::NAMES], so that the candidates of an exclusive
/// matcher can carry it at no cost in memory.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Rules(u16);

impl Rules {
    /// The rules of the POI matcher, in the order it tries them.
    pub const NAMES: [&'static str; 8] = [
        "official_id",
        "brand_wikidata",
        "former_brand",
        "contact",
        "brand_name",
        "brand_in_name",
        "brand_domain",
        "address",
    ];

    /// Adds `rule`, which must be one of [Self::NAMES].
    pub fn insert(&mut self, rule: &str) {
        let i = Self::NAMES
            .iter()
            .position(|n| *n == rule)
            .unwrap_or_else(|| panic!("unknown rule {rule:?}"));
        self.0 |= 1 << i;
    }

    pub fn contains(self, rule: &str) -> bool {
        Self::NAMES
            .iter()
            .position(|n| *n == rule)
            .is_some_and(|i| self.0 & (1 << i) != 0)
    }

    /// The rules in the set, in the order of [Self::NAMES].
    pub fn names(self) -> impl Iterator<Item = &'static str> {
        Self::NAMES
            .into_iter()
            .enumerate()
            .filter(move |(i, _)| self.0 & (1 << i) != 0)
            .map(|(_, n)| n)
    }
}

/// Construct a matcher for a given AllThePlaces feature.
///
/// Use the returned matcher to score nearby OpenStreetMap features
/// how likely they are to be about the same real-world object.
/// For example, a matcher for brand stores will look at the brand
/// of OpenStreetMap features, and only match when the candidate
/// is of the same brand; a matcher for trees might consider
/// the plant species. `nondescript` holds the phone numbers and email
/// addresses that say nothing about which place a feature is, and
/// `brand_domains` the website domains that belong to one brand.
pub fn create_matcher<'a>(
    place: &'a Place,
    nondescript: &contact::Nondescript,
    brand_domains: &'a brand_domains::BrandDomains,
    nsi: &'a brand_names::NsiNames,
) -> Option<Box<dyn Matcher + 'a>> {
    // Before the POI matcher, which would take a partner's host name
    // for its own.
    if let Some(matcher) = post_partner::PostPartnerMatcher::for_place(place) {
        Some(Box::new(matcher))
    } else if let Some(matcher) = host_service::ServiceMatcher::for_place(place) {
        // Before the POI matcher too, which would take a Western Union
        // agent's host name for its own.
        Some(Box::new(matcher))
    } else if let Some(matcher) =
        poi_matcher::PoiMatcher::for_place(place, nondescript, brand_domains, nsi)
    {
        Some(Box::new(matcher))
    } else if let Some(matcher) = transit_matcher::TransitMatcher::for_place(place) {
        Some(Box::new(matcher))
    } else if let Some(matcher) = official_id::OfficialIdMatcher::for_place(place) {
        Some(Box::new(matcher))
    } else if let Some(matcher) = infrastructure_matcher::InfrastructureMatcher::for_place(place) {
        Some(Box::new(matcher))
    } else if let Some(matcher) = parking_matcher::ParkingMatcher::for_place(place) {
        Some(Box::new(matcher))
    } else {
        // TODO: Implement matchers for trees (#954), street lamps, etc.
        None
    }
}

/// Distance, in meters, between `pt` (an ATP feature's S2 cell center)
/// and a plain geographic point (longitude, latitude) -- `Feature`
/// doesn't carry a precomputed S2 position the way `Place` does, so
/// callers scoring an [OsmCandidate] compute one themselves (e.g. a
/// decoded geometry's centroid) and pass it in here.
fn geo_point_distance(pt: &Point, geo_pt: &geo::Point<f64>) -> f64 {
    let ll = s2::latlng::LatLng::from_degrees(geo_pt.y(), geo_pt.x());
    let pt2 = Point::from(ll);
    pt.distance(&pt2).rad() * EARTH_RADIUS_METERS
}

/// Scores [geo_point_distance] against `max_meters`: 1.0 at zero
/// distance, linearly down to 0.0 at `max_meters` and beyond.
fn geo_point_distance_score(pt: &Point, geo_pt: &geo::Point<f64>, max_meters: f64) -> f64 {
    let dist = geo_point_distance(pt, geo_pt);
    if dist <= max_meters {
        (max_meters - dist) / max_meters
    } else {
        0.0
    }
}

/// `name` in lowercase, with runs of whitespace collapsed to one
/// space, so that "Coop  Pronto" and "coop pronto" are the same.
pub(crate) fn normalize_name(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Parses one Wikidata QID such as `Q123`, ignoring surrounding whitespace.
pub(crate) fn parse_wikidata_id(s: &str) -> Option<u64> {
    let trimmed = s.trim();
    let digits = trimmed
        .strip_prefix('Q')
        .or_else(|| trimmed.strip_prefix('q'))?;
    digits.parse::<u64>().ok()
}

/// Parses `;`-separated Wikidata QIDs out of a tag value -- OSM's
/// established convention for multi-valued tags, e.g. `"Q123;Q813"`.
/// Parts that are not QIDs are skipped.
pub(crate) fn parse_wikidata_ids(value: &str) -> impl Iterator<Item = u64> + '_ {
    value.split(';').filter_map(parse_wikidata_id)
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_rules() {
        let mut rules = Rules::default();
        assert_eq!(rules.names().count(), 0);
        rules.insert("address");
        rules.insert("official_id");
        rules.insert("address");
        assert!(rules.contains("address"));
        assert!(!rules.contains("contact"));
        assert!(!rules.contains("same_id"));
        assert_eq!(
            rules.names().collect::<Vec<_>>(),
            ["official_id", "address"]
        );
    }

    #[test]
    fn test_is_kind_key() {
        assert!(super::is_kind_key("amenity"));
        assert!(super::is_kind_key("aeroway"));
        assert!(!super::is_kind_key("addr:city"));
        assert!(!super::is_kind_key("ref"));
        assert!(!super::is_kind_key("brand"));
    }

    use super::*;
    use s2::{cell::Cell, cellid::CellID, latlng::LatLng};
    use tempfile::TempDir;
    use wkb::writer::{WriteOptions, write_point};

    #[test]
    fn test_match_distance() {
        assert!(match_distance(&MatchMask::SHRUBBERY) < match_distance(&MatchMask::RESTAURANT));

        let mut mask = MatchMask::default();
        mask.add_tag("amenity", "bench");
        mask.add_tag("shop", "yes");
        assert!(match_distance(&mask) == match_distance(&MatchMask::SHOP));

        let mut docking_station = MatchMask::default();
        docking_station.add_tag("amenity", "bicycle_rental");
        docking_station.add_tag("bicycle_rental", "docking_station");
        assert_eq!(docking_station, MatchMask::STREET_FURNITURE);
        assert!(match_distance(&docking_station) == match_distance(&MatchMask::SHRUBBERY));

        let mut rental_shop = MatchMask::default();
        rental_shop.add_tag("amenity", "bicycle_rental");
        rental_shop.add_tag("bicycle_rental", "shop");
        assert!(rental_shop.intersects(&MatchMask::SHOP));
        assert!(match_distance(&rental_shop) == match_distance(&MatchMask::SHOP));
    }

    fn mask(tags: &[(&str, &str)]) -> MatchMask {
        let mut mask = MatchMask::default();
        for (key, value) in tags {
            mask.add_tag(key, value);
        }
        mask
    }

    #[test]
    fn test_modifier_bits_dont_match() {
        let platform = mask(&[("railway", "platform")]);
        let camp_site = mask(&[("tourism", "camp_site")]);
        assert!(!platform.intersects(&camp_site));
        assert!(platform.intersects(&MatchMask::TRANSIT));

        let aed = mask(&[("emergency", "defibrillator")]);
        let hospital = mask(&[("amenity", "hospital")]);
        assert!(!aed.intersects(&hospital));
        assert!(aed.intersects(&mask(&[("emergency", "fire_hydrant")])));
        assert!(hospital.intersects(&MatchMask::SHOP));
    }

    #[test]
    fn test_offices() {
        for kind in [
            "employment_agency",
            "estate_agent",
            "financial_advisor",
            "insurance",
            "tax_advisor",
        ] {
            let office = mask(&[("office", kind)]);
            assert!(office.intersects(&MatchMask::SHOP), "office={kind}");
            assert!(
                match_distance(&office) == match_distance(&MatchMask::SHOP),
                "office={kind}"
            );
            assert_eq!(office.importance(), 0.5, "office={kind}");
        }
        // Other offices are not matched yet.
        assert!(mask(&[("office", "company")]).is_empty());
        assert!(mask(&[("office", "government")]).is_empty());

        // OSM tags public employment agencies `office=government`.
        let public = mask(&[
            ("office", "government"),
            ("government", "employment_agency"),
        ]);
        assert!(public.intersects(&mask(&[("office", "employment_agency")])));
        assert_eq!(public.importance(), 0.5);
        assert!(mask(&[("office", "government"), ("government", "tax")]).is_empty());
    }

    #[test]
    fn test_is_empty() {
        assert!(MatchMask::default().is_empty());
        assert!(MatchMask::LARGE.is_empty());
        assert!(MatchMask::IMPORTANT.is_empty());
        assert!(!mask(&[("emergency", "defibrillator")]).is_empty());
    }

    #[test]
    fn test_match_distance_ignores_modifiers() {
        // An AED is still small street furniture for matching.
        let aed = mask(&[("emergency", "defibrillator")]);
        assert!(match_distance(&aed) == match_distance(&MatchMask::STREET_FURNITURE));
        let hospital = mask(&[("amenity", "hospital")]);
        assert!(match_distance(&hospital) == match_distance(&MatchMask::SHOP));
        let platform = mask(&[("public_transport", "platform")]);
        assert!(match_distance(&platform) > match_distance(&MatchMask::TRANSIT));
    }

    #[test]
    fn test_importance() {
        let importance = |tags: &[(&str, &str)]| mask(tags).importance();
        assert_eq!(importance(&[("emergency", "defibrillator")]), 1.0);
        assert_eq!(importance(&[("amenity", "hospital")]), 1.0);
        assert_eq!(importance(&[("healthcare", "hospital")]), 1.0);
        assert_eq!(importance(&[("amenity", "pharmacy")]), 1.0);
        assert_eq!(importance(&[("amenity", "school")]), 0.8);
        assert_eq!(importance(&[("highway", "bus_stop")]), 0.8);
        assert_eq!(importance(&[("shop", "bakery")]), 0.7);
        assert_eq!(importance(&[("healthcare", "dentist")]), 0.7);
        assert_eq!(importance(&[("amenity", "fuel")]), 0.6);
        assert_eq!(importance(&[("amenity", "parking")]), 0.4);
        assert_eq!(importance(&[("name", "Unknown")]), 0.3);
        assert_eq!(importance(&[("amenity", "bench")]), 0.2);
        assert_eq!(importance(&[("natural", "tree")]), 0.1);
        // The highest category wins.
        assert_eq!(importance(&[("shop", "yes"), ("amenity", "fuel")]), 0.7);
        // Minor places stay below shops, but not above their category.
        assert_eq!(importance(&[("office", "insurance")]), 0.5);
        assert_eq!(importance(&[("office", "insurance"), ("shop", "yes")]), 0.5);
        assert_eq!(
            importance(&[("office", "insurance"), ("emergency", "defibrillator")]),
            1.0
        );
        // Every category bit has an importance.
        let listed = MatchMask::CATEGORY_IMPORTANCE
            .iter()
            .fold(0, |bits, (bit, _)| bits | bit.0);
        assert_eq!(listed, MatchMask::CATEGORY_BITS);
    }

    const WKB_OPTS: WriteOptions = WriteOptions {
        endianness: wkb::Endianness::LittleEndian,
    };

    #[test]
    fn osm_candidate_tags_decodes_string_pool_indices() {
        let dir = TempDir::new().expect("tempdir");
        let strings = ["shop", "clothes", "brand", "New Yorker"];
        let pool = StringPool::create(
            strings.iter().map(|s| s.to_string()),
            dir.path(),
            &dir.path().join("strings"),
        )
        .expect("StringPool::create");

        let feature = Feature {
            id: 1,
            tags: vec![
                pool.lookup("shop").unwrap() as u32,
                pool.lookup("clothes").unwrap() as u32,
                pool.lookup("brand").unwrap() as u32,
                pool.lookup("New Yorker").unwrap() as u32,
            ],
            ..Default::default()
        };
        let candidate = OsmCandidate {
            feature: &feature,
            strings: &pool,
        };
        let tags: Vec<(&str, &str)> = candidate.tags().collect();
        assert_eq!(tags, vec![("shop", "clothes"), ("brand", "New Yorker")]);
    }

    #[test]
    fn osm_candidate_geometry_decodes_wkb() {
        let dir = TempDir::new().expect("tempdir");
        let pool = StringPool::create(std::iter::empty(), dir.path(), &dir.path().join("strings"))
            .expect("StringPool::create");

        let mut geometry_wkb = Vec::new();
        write_point(
            &mut geometry_wkb,
            &geo::Point::new(7.4478123, 46.9479801),
            &WKB_OPTS,
        )
        .expect("wkb encode");
        let feature = Feature {
            id: 1,
            geometry_wkb,
            ..Default::default()
        };
        let candidate = OsmCandidate {
            feature: &feature,
            strings: &pool,
        };

        match candidate.geometry().expect("geometry decode") {
            geo::Geometry::Point(p) => {
                assert!((p.x() - 7.4478123).abs() < 1e-6);
                assert!((p.y() - 46.9479801).abs() < 1e-6);
            }
            other => panic!("expected a point, got {other:?}"),
        }
    }

    #[test]
    fn osm_candidate_geometry_rejects_invalid_wkb() {
        let dir = TempDir::new().expect("tempdir");
        let pool = StringPool::create(std::iter::empty(), dir.path(), &dir.path().join("strings"))
            .expect("StringPool::create");
        let feature = Feature {
            id: 1,
            geometry_wkb: vec![0xff, 0x00, 0x01],
            ..Default::default()
        };
        let candidate = OsmCandidate {
            feature: &feature,
            strings: &pool,
        };
        assert!(candidate.geometry().is_err());
    }

    #[test]
    fn geo_point_distance_score_close_vs_far() {
        let center = Cell::from(CellID::from(LatLng::from_degrees(46.9479801, 7.4478123))).center();
        let close = geo::Point::new(7.4478123, 46.9479801); // same spot
        let far = geo::Point::new(-122.4194, 37.7749); // San Francisco

        assert!(geo_point_distance_score(&center, &close, 400.0) > 0.99);
        assert_eq!(geo_point_distance_score(&center, &far, 400.0), 0.0);
    }
}
