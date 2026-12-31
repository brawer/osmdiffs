//! The presets of [id-tagging-schema](https://github.com/openstreetmap/id-tagging-schema),
//! which the iD editor uses to tell what kind of place an OpenStreetMap
//! element is, and which icon to draw for it. `edits.pmtiles` takes the
//! `icon` of each edit from here; see `pipeline::edits_tiles` and the
//! plan in `docs/notes/2026-11-28-edits-map.md`.
//!
//! id-tagging-schema publishes `dist/presets.min.json` to npm with
//! every release; [super::npm] fetches the latest.
//!
//! Matching follows iD's `presetIndex.match` in a simplified form,
//! without iD's location sets and fallback presets: each preset whose
//! `tags` all match scores `matchScore` (1 by default) per tag with the
//! same value, half that per `*` tag, and `matchScore` again per
//! matching tag of `addTags`; the highest score wins. So a preset with
//! more matching tags wins, and ties between presets with as many go to
//! the higher `matchScore`.
//!
//! We keep only [Maki](https://github.com/mapbox/maki) and
//! [Temaki](https://github.com/rapideditor/temaki) icons, which are
//! CC0 and which the web app turns into a sprite. When the winning
//! preset has another icon, such as a Font Awesome one, its icon is that
//! of the nearest parent preset (`amenity/fast_food` for
//! `amenity/fast_food/burger`) that has a Maki or Temaki icon, or none.
//! A few common icons from other sets, such as the hotel's Font
//! Awesome bell, have a Maki or Temaki substitute instead; see
//! [`ICON_SUBSTITUTES`].
//!
//! The winning preset also gives the edit's [`Class`], the broad kind
//! of place that a map colors it by, following the conventions of
//! consumer maps: food, shopping, lodging, health, leisure and services
//! for places of interest, and infrastructure and trees apart from them.

use super::npm::NpmFile;
use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// The file we fetch.
pub(crate) const ID_PRESETS: NpmFile = NpmFile {
    package: "@openstreetmap/id-tagging-schema",
    file_in_package: "/dist/presets.min.json",
    filename: "id-presets.json",
    meta_filename: "id-presets.meta.json",
    label: "presets.fetch ",
};

/// id-tagging-schema's license, as an SPDX ID; for the provenance BOM.
pub(crate) const LICENSE: &str = "ISC";

/// id-tagging-schema's license text.
pub(crate) const LICENSE_URL: &str =
    "https://github.com/openstreetmap/id-tagging-schema/blob/main/LICENSE.md";

/// The base name of the BOM component, for [crate::pipeline::provenance].
pub(crate) const BOM_REF: &str = ID_PRESETS.filename;

/// Where the pipeline keeps the presets in `workdir`.
pub(crate) fn path(workdir: &Path) -> PathBuf {
    ID_PRESETS.path(workdir)
}

/// What kind of shape an element has, in iD's terms; a preset applies
/// only to the geometries it lists.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Geometry {
    /// A node, or a create, which is always a node.
    Point,
    /// A way, which a place is drawn as when it is mapped as a building
    /// or an area.
    Way,
    /// A relation, such as a multipolygon.
    Relation,
}

impl Geometry {
    /// The geometry of an element of OpenStreetMap type `osm_type`.
    pub(crate) fn of_osm_type(osm_type: &str) -> Geometry {
        match osm_type {
            "way" => Geometry::Way,
            "relation" => Geometry::Relation,
            _ => Geometry::Point,
        }
    }

    /// Whether a preset with iD's `geometry` list applies to this one.
    fn is_in(self, geometry: &[String]) -> bool {
        let names: &[&str] = match self {
            Geometry::Point => &["point", "vertex"],
            Geometry::Way => &["area", "line"],
            Geometry::Relation => &["area", "relation"],
        };
        geometry.iter().any(|g| names.contains(&g.as_str()))
    }
}

/// One preset, as `presets.min.json` gives it; only what matching reads.
#[derive(Deserialize)]
struct RawPreset {
    #[serde(default)]
    tags: BTreeMap<String, String>,
    #[serde(default, rename = "addTags")]
    add_tags: BTreeMap<String, String>,
    #[serde(default)]
    geometry: Vec<String>,
    #[serde(rename = "matchScore")]
    match_score: Option<f64>,
    icon: Option<String>,
    #[serde(rename = "locationSet")]
    location_set: Option<LocationSet>,
}

#[derive(Deserialize)]
struct LocationSet {
    #[serde(default)]
    include: Vec<String>,
}

struct Preset {
    tags: Vec<(String, String)>,
    add_tags: Vec<(String, String)>,
    geometry: Vec<String>,
    match_score: f64,
    /// The Maki or Temaki icon to draw, after falling back to parents.
    icon: Option<String>,
    class: Class,
}

impl Preset {
    /// iD's score of this preset for an element with `tags`, or `None`
    /// if it doesn't apply.
    fn score(&self, tags: &HashMap<&str, &str>) -> Option<f64> {
        let mut score = 0.0;
        for (k, v) in &self.tags {
            match tags.get(k.as_str()) {
                Some(value) if value == v => score += self.match_score,
                Some(_) if v == "*" => score += self.match_score / 2.0,
                _ => return None,
            }
        }
        for (k, v) in &self.add_tags {
            if !self.tags.iter().any(|(key, _)| key == k)
                && tags.get(k.as_str()) == Some(&v.as_str())
            {
                score += self.match_score;
            }
        }
        Some(score)
    }
}

/// The presets of id-tagging-schema, indexed by the keys they need.
pub(crate) struct Presets {
    presets: Vec<Preset>,
    /// For each key, the presets whose `tags` have it.
    by_key: HashMap<String, Vec<usize>>,
    /// The keys of `addTags` that no preset's `tags` have.
    add_keys: std::collections::HashSet<String>,
}

/// Whether `icon` is from one of the icon sets we draw.
fn is_drawn_icon(icon: &str) -> bool {
    icon.starts_with("maki-") || icon.starts_with("temaki-")
}

/// Maki or Temaki icons that show the same thing as an icon from another
/// set, for presets whose parent icon would mislead: without these, a
/// hotel (`fas-concierge-bell`) would get the `tourism` preset's
/// `maki-attraction`, and a convenience store `maki-shop`. Only for
/// icons of more than a few hundred edits on the planet, and only where
/// the Maki or Temaki icon means the same.
const ICON_SUBSTITUTES: &[(&str, &str)] = &[
    ("fas-book", "temaki-book_store"),
    ("fas-car-battery", "maki-car"),
    ("fas-cat", "temaki-pet_store"),
    ("fas-children", "maki-school"),
    ("fas-concierge-bell", "maki-lodging"),
    ("fas-couch", "maki-furniture"),
    ("fas-dumbbell", "maki-fitness-centre"),
    ("fas-eye", "maki-optician"),
    ("fas-ice-cream", "maki-ice-cream"),
    ("fas-mobile-alt", "maki-mobile-phone"),
    ("fas-paint-roller", "maki-paint"),
    ("fas-plug", "temaki-electronic"),
    ("fas-shopping-basket", "maki-convenience"),
    ("fas-swimmer", "maki-swimming"),
    ("fas-wine-bottle", "maki-alcohol-shop"),
    ("pinhead-open_book_under_roof", "maki-library"),
];

/// `icon` if we draw it, or else its substitute from [`ICON_SUBSTITUTES`].
fn drawn_icon(icon: &str) -> Option<&str> {
    if is_drawn_icon(icon) {
        return Some(icon);
    }
    ICON_SUBSTITUTES
        .iter()
        .find(|(other, _)| *other == icon)
        .map(|(_, drawn)| *drawn)
}

/// The broad kind of place that a map colors an edit by, after the
/// conventions of consumer maps such as Google's and Apple's, where
/// food is orange, shopping blue, lodging pink, health red and leisure
/// green, while street furniture recedes. See [`class_of`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Class {
    /// Restaurants, cafés, bars, fast food, ice cream, bakeries.
    Food,
    /// Shops and markets.
    Shopping,
    /// Hotels, motels, hostels, guest houses, holiday flats, huts.
    Lodging,
    /// Hospitals, doctors, dentists, pharmacies, other healthcare.
    Health,
    /// Parks, sports, culture, attractions, nightlife, nature.
    Leisure,
    /// Every other place of interest: banks, post offices, offices,
    /// crafts, fuel, schools, places of worship, public services.
    Services,
    /// Street furniture, machines and networks rather than places one
    /// goes into: post boxes, ATMs, vending machines, parcel lockers,
    /// charge points, bicycle parking, benches, waste baskets,
    /// hydrants, defibrillators, toilets, transit stops, parking.
    Infrastructure,
    /// Trees.
    Tree,
    /// No preset matched.
    None,
}

impl Class {
    /// The value of the `class` property in the tiles, such as `food`;
    /// empty for [`Class::None`].
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Class::Food => "food",
            Class::Shopping => "shopping",
            Class::Lodging => "lodging",
            Class::Health => "health",
            Class::Leisure => "leisure",
            Class::Services => "services",
            Class::Infrastructure => "infrastructure",
            Class::Tree => "tree",
            Class::None => "",
        }
    }

    /// The class whose [`Class::as_str`] is `s`, if any.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn parse(s: &str) -> Option<Class> {
        [
            Class::Food,
            Class::Shopping,
            Class::Lodging,
            Class::Health,
            Class::Leisure,
            Class::Services,
            Class::Infrastructure,
            Class::Tree,
            Class::None,
        ]
        .into_iter()
        .find(|c| c.as_str() == s)
    }
}

/// Classes by preset ID, for [`class_of`]. A preset takes the class of
/// the longest entry that its ID starts with, segment by segment, so
/// `amenity/restaurant/pizza` is food from `amenity/restaurant`.
const CLASSES: &[(&str, Class)] = &[
    // Food and drink.
    ("amenity/bar", Class::Food),
    ("amenity/biergarten", Class::Food),
    ("amenity/cafe", Class::Food),
    ("amenity/fast_food", Class::Food),
    ("amenity/food_court", Class::Food),
    ("amenity/ice_cream", Class::Food),
    ("amenity/pub", Class::Food),
    ("amenity/restaurant", Class::Food),
    ("shop/bakery", Class::Food),
    ("shop/pastry", Class::Food),
    // Shopping.
    ("amenity/marketplace", Class::Shopping),
    ("shop", Class::Shopping),
    // Lodging.
    ("amenity/love_hotel", Class::Lodging),
    ("leisure/resort", Class::Lodging),
    ("tourism/alpine_hut", Class::Lodging),
    ("tourism/apartment", Class::Lodging),
    ("tourism/chalet", Class::Lodging),
    ("tourism/guest_house", Class::Lodging),
    ("tourism/hostel", Class::Lodging),
    ("tourism/hotel", Class::Lodging),
    ("tourism/motel", Class::Lodging),
    ("tourism/wilderness_hut", Class::Lodging),
    // Health.
    ("amenity/clinic", Class::Health),
    ("amenity/dentist", Class::Health),
    ("amenity/doctors", Class::Health),
    ("amenity/hospital", Class::Health),
    ("amenity/nursing_home", Class::Health),
    ("amenity/pharmacy", Class::Health),
    ("amenity/veterinary", Class::Health),
    ("amenity/veterinary_pharmacy", Class::Health),
    ("healthcare", Class::Health),
    ("shop/hearing_aids", Class::Health),
    ("shop/medical_supply", Class::Health),
    // Leisure, culture and the outdoors.
    ("amenity/arts_centre", Class::Leisure),
    ("amenity/casino", Class::Leisure),
    ("amenity/cinema", Class::Leisure),
    ("amenity/hookah_lounge", Class::Leisure),
    ("amenity/karaoke_box", Class::Leisure),
    ("amenity/nightclub", Class::Leisure),
    ("amenity/planetarium", Class::Leisure),
    ("amenity/public_bath", Class::Leisure),
    ("amenity/theatre", Class::Leisure),
    ("attraction", Class::Leisure),
    ("historic", Class::Leisure),
    ("leisure", Class::Leisure),
    ("natural", Class::Leisure),
    ("tourism/aquarium", Class::Leisure),
    ("tourism/artwork", Class::Leisure),
    ("tourism/attraction", Class::Leisure),
    ("tourism/camp_site", Class::Leisure),
    ("tourism/caravan_site", Class::Leisure),
    ("tourism/gallery", Class::Leisure),
    ("tourism/museum", Class::Leisure),
    ("tourism/picnic_site", Class::Leisure),
    ("tourism/theme_park", Class::Leisure),
    ("tourism/viewpoint", Class::Leisure),
    ("tourism/zoo", Class::Leisure),
    // Infrastructure: what stands in the street rather than a place
    // one goes into.
    ("advertising", Class::Infrastructure),
    ("aerialway", Class::Infrastructure),
    ("amenity/atm", Class::Infrastructure),
    ("amenity/bbq", Class::Infrastructure),
    ("amenity/bench", Class::Infrastructure),
    ("amenity/bicycle_parking", Class::Infrastructure),
    ("amenity/bicycle_rental", Class::Infrastructure),
    ("amenity/bicycle_repair_station", Class::Infrastructure),
    ("amenity/bicycle_wash", Class::Infrastructure),
    ("amenity/bus_station", Class::Infrastructure),
    ("amenity/car_pooling", Class::Infrastructure),
    ("amenity/car_sharing", Class::Infrastructure),
    ("amenity/charging_station", Class::Infrastructure),
    ("amenity/clock", Class::Infrastructure),
    ("amenity/compressed_air", Class::Infrastructure),
    ("amenity/device_charging_station", Class::Infrastructure),
    ("amenity/dog_toilet", Class::Infrastructure),
    ("amenity/drinking_water", Class::Infrastructure),
    ("amenity/ferry_terminal", Class::Infrastructure),
    ("amenity/fountain", Class::Infrastructure),
    ("amenity/give_box", Class::Infrastructure),
    ("amenity/grit_bin", Class::Infrastructure),
    ("amenity/letter_box", Class::Infrastructure),
    ("amenity/library_dropoff", Class::Infrastructure),
    ("amenity/lounger", Class::Infrastructure),
    ("amenity/luggage_locker", Class::Infrastructure),
    ("amenity/motorcycle_parking", Class::Infrastructure),
    ("amenity/parcel_locker", Class::Infrastructure),
    ("amenity/parking", Class::Infrastructure),
    ("amenity/parking_entrance", Class::Infrastructure),
    ("amenity/parking_space", Class::Infrastructure),
    ("amenity/parking_surface", Class::Infrastructure),
    ("amenity/payment_terminal", Class::Infrastructure),
    ("amenity/photo_booth", Class::Infrastructure),
    ("amenity/post_box", Class::Infrastructure),
    ("amenity/public_bookcase", Class::Infrastructure),
    ("amenity/recycling", Class::Infrastructure),
    ("amenity/recycling_container", Class::Infrastructure),
    ("amenity/sanitary_dump_station", Class::Infrastructure),
    ("amenity/shelter", Class::Infrastructure),
    ("amenity/shower", Class::Infrastructure),
    ("amenity/smoking_area", Class::Infrastructure),
    ("amenity/taxi", Class::Infrastructure),
    ("amenity/telephone", Class::Infrastructure),
    ("amenity/ticket_validator", Class::Infrastructure),
    ("amenity/toilets", Class::Infrastructure),
    ("amenity/trolley_bay", Class::Infrastructure),
    ("amenity/vacuum_cleaner", Class::Infrastructure),
    ("amenity/vending_machine", Class::Infrastructure),
    ("amenity/waste_basket", Class::Infrastructure),
    ("amenity/waste_disposal", Class::Infrastructure),
    ("amenity/water_point", Class::Infrastructure),
    ("amenity/watering_place", Class::Infrastructure),
    ("aeroway", Class::Infrastructure),
    ("barrier", Class::Infrastructure),
    ("emergency", Class::Infrastructure),
    ("emergency/ambulance_station", Class::Services),
    ("emergency/lifeboat_station", Class::Services),
    ("emergency/mountain_rescue", Class::Services),
    ("entrance", Class::Infrastructure),
    ("highway", Class::Infrastructure),
    ("leisure/picnic_table", Class::Infrastructure),
    ("man_made", Class::Infrastructure),
    ("playground", Class::Infrastructure),
    ("power", Class::Infrastructure),
    ("public_transport", Class::Infrastructure),
    ("railway", Class::Infrastructure),
    ("tourism/information", Class::Infrastructure),
    ("tourism/information/office", Class::Services),
    ("traffic_calming", Class::Infrastructure),
    ("traffic_sign", Class::Infrastructure),
    // Trees.
    ("natural/tree", Class::Tree),
];

/// The class of the preset with ID `id`, from the longest entry of
/// [`CLASSES`] that it starts with; [`Class::Services`] if none.
fn class_of(id: &str) -> Class {
    let mut prefix = id;
    loop {
        if let Some((_, class)) = CLASSES.iter().find(|(p, _)| *p == prefix) {
            return *class;
        }
        match prefix.rsplit_once('/') {
            Some((parent, _)) => prefix = parent,
            None => return Class::Services,
        }
    }
}

/// What the best-matching preset says about a place.
#[derive(Debug, PartialEq)]
pub(crate) struct Place<'a> {
    /// The Maki or Temaki icon, such as `maki-cafe`, or empty.
    pub(crate) icon: &'a str,
    /// The broad kind of place, for coloring it on a map.
    pub(crate) class: Class,
}

impl Presets {
    /// Reads `presets.min.json` from `path`.
    pub(crate) fn open(path: &Path) -> Result<Presets> {
        let data =
            std::fs::read(path).with_context(|| format!("could not read {}", path.display()))?;
        Presets::parse(&data).with_context(|| format!("could not parse {}", path.display()))
    }

    fn parse(data: &[u8]) -> Result<Presets> {
        let raw: BTreeMap<String, RawPreset> = serde_json::from_slice(data)?;
        let drawn_icon = |id: &str| {
            raw.get(id)
                .and_then(|p| p.icon.as_deref())
                .and_then(drawn_icon)
        };
        let mut presets = Vec::new();
        let mut by_key: HashMap<String, Vec<usize>> = HashMap::new();
        for (id, preset) in &raw {
            // Templates only lend fields to other presets, and presets
            // without tags (`point`, `area`) match everything.
            if id.starts_with('@') || preset.tags.is_empty() {
                continue;
            }
            // Presets for a few countries, such as `amenity/townhall/barangay-PH`.
            if let Some(set) = &preset.location_set
                && !set.include.iter().any(|l| l == "Planet" || l == "001")
            {
                continue;
            }
            let mut icon = None;
            let mut ancestor = id.as_str();
            loop {
                if let Some(found) = drawn_icon(ancestor) {
                    icon = Some(found.to_string());
                    break;
                }
                match ancestor.rsplit_once('/') {
                    Some((parent, _)) => ancestor = parent,
                    None => break,
                }
            }
            let index = presets.len();
            for key in preset.tags.keys() {
                by_key.entry(key.clone()).or_default().push(index);
            }
            presets.push(Preset {
                tags: preset.tags.clone().into_iter().collect(),
                add_tags: preset.add_tags.clone().into_iter().collect(),
                geometry: preset.geometry.clone(),
                match_score: preset.match_score.unwrap_or(1.0),
                icon,
                class: class_of(id),
            });
        }
        let add_keys = presets
            .iter()
            .flat_map(|p| p.add_tags.iter().map(|(k, _)| k))
            .filter(|k| !by_key.contains_key(k.as_str()))
            .cloned()
            .collect();
        Ok(Presets {
            presets,
            by_key,
            add_keys,
        })
    }

    /// Whether the tag with `key` can change what [`Presets::place`]
    /// returns: the result for some tags is the same as for those of
    /// them whose key is relevant.
    pub(crate) fn is_relevant_key(&self, key: &str) -> bool {
        self.by_key.contains_key(key) || self.add_keys.contains(key)
    }

    /// The icon and class of the preset that best matches an element
    /// with `tags` and `geometry`. The icon is the Maki or Temaki icon,
    /// such as `maki-cafe`, or empty if no preset matches or the best
    /// has no such icon; the class is [`Class::None`] if no preset
    /// matches.
    pub(crate) fn place(&self, tags: &[(String, String)], geometry: Geometry) -> Place<'_> {
        let tags: HashMap<&str, &str> =
            tags.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let mut best: Option<(f64, usize)> = None;
        for key in tags.keys() {
            for &index in self.by_key.get(*key).into_iter().flatten() {
                let preset = &self.presets[index];
                if !geometry.is_in(&preset.geometry) {
                    continue;
                }
                let Some(score) = preset.score(&tags) else {
                    continue;
                };
                // A tie goes to the preset listed first, which is the
                // first by id, so that the result doesn't depend on the
                // order of `tags`.
                let better = match best {
                    None => true,
                    Some((best_score, best_index)) => {
                        score > best_score || (score == best_score && index < best_index)
                    }
                };
                if better {
                    best = Some((score, index));
                }
            }
        }
        match best {
            Some((_, index)) => {
                let preset = &self.presets[index];
                Place {
                    icon: preset.icon.as_deref().unwrap_or_default(),
                    class: preset.class,
                }
            }
            None => Place {
                icon: "",
                class: Class::None,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRESETS: &str = r#"{
        "@templates/poi": {"tags": {}, "geometry": ["point"], "locationSet": {"include": ["Planet"]}},
        "point": {"tags": {}, "geometry": ["point"], "matchScore": 0.1},
        "amenity": {"tags": {"amenity": "*"}, "geometry": ["point", "area"], "icon": "maki-marker", "matchScore": 0.5},
        "amenity/cafe": {"tags": {"amenity": "cafe"}, "geometry": ["point", "area"], "icon": "maki-cafe"},
        "amenity/fast_food": {"tags": {"amenity": "fast_food"}, "geometry": ["point", "area"], "icon": "maki-fast-food"},
        "amenity/fast_food/burger": {"tags": {"amenity": "fast_food", "cuisine": "burger"}, "geometry": ["point", "area"], "icon": "fas-burger"},
        "amenity/townhall": {"tags": {"amenity": "townhall"}, "geometry": ["point", "area"], "icon": "temaki-town_hall"},
        "amenity/townhall/barangay-PH": {"tags": {"amenity": "townhall", "townhall:type": "barangay"}, "geometry": ["point", "area"], "icon": "maki-town-hall", "locationSet": {"include": ["ph"]}},
        "natural/tree": {"tags": {"natural": "tree"}, "geometry": ["point", "vertex"], "icon": "maki-park"},
        "amenity/bench": {"tags": {"amenity": "bench"}, "geometry": ["point", "line"], "icon": "temaki-bench"},
        "amenity/post_box": {"tags": {"amenity": "post_box"}, "geometry": ["point"], "icon": "fas-envelope"},
        "craft/brewery": {"tags": {"craft": "brewery"}, "geometry": ["point", "area"], "icon": "fas-beer"},
        "shop": {"tags": {"shop": "*"}, "geometry": ["point", "area"], "icon": "maki-shop", "matchScore": 0.7},
        "tourism": {"tags": {"tourism": "*"}, "geometry": ["point", "area"], "icon": "maki-attraction", "matchScore": 0.5},
        "tourism/hotel": {"tags": {"tourism": "hotel"}, "geometry": ["point", "area"], "icon": "fas-concierge-bell"},
        "tourism/hotel/luxury": {"tags": {"tourism": "hotel", "stars": "4"}, "geometry": ["point", "area"]},
        "shop/bakery": {"tags": {"shop": "bakery"}, "geometry": ["point", "area"], "icon": "maki-bakery"},
        "shop/supermarket": {"tags": {"shop": "supermarket"}, "geometry": ["point", "area"], "icon": "maki-grocery"},
        "shop/convenience": {"tags": {"shop": "convenience"}, "addTags": {"shop": "convenience", "fuel": "yes"}, "geometry": ["point", "area"], "icon": "fas-shopping-basket"},
        "building": {"tags": {"building": "*"}, "geometry": ["area"], "icon": "maki-building", "matchScore": 0.6}
    }"#;

    fn tags(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn icon(pairs: &[(&str, &str)], geometry: Geometry) -> String {
        let presets = Presets::parse(PRESETS.as_bytes()).expect("valid presets");
        presets.place(&tags(pairs), geometry).icon.to_string()
    }

    fn class(pairs: &[(&str, &str)], geometry: Geometry) -> Class {
        let presets = Presets::parse(PRESETS.as_bytes()).expect("valid presets");
        presets.place(&tags(pairs), geometry).class
    }

    #[test]
    fn classes() {
        assert_eq!(class(&[("amenity", "cafe")], Geometry::Point), Class::Food);
        assert_eq!(
            class(
                &[("amenity", "fast_food"), ("cuisine", "burger")],
                Geometry::Point
            ),
            Class::Food
        );
        assert_eq!(
            class(&[("shop", "supermarket")], Geometry::Way),
            Class::Shopping
        );
        // A shop in a building is a shop.
        assert_eq!(
            class(&[("shop", "bakery"), ("building", "yes")], Geometry::Way),
            Class::Food
        );
        assert_eq!(
            class(&[("amenity", "post_box")], Geometry::Point),
            Class::Infrastructure
        );
        assert_eq!(
            class(&[("amenity", "townhall")], Geometry::Point),
            Class::Services
        );
        assert_eq!(class(&[("natural", "tree")], Geometry::Point), Class::Tree);
        assert_eq!(class(&[("name", "Foo")], Geometry::Point), Class::None);
    }

    #[test]
    fn relevant_keys_decide_the_place() {
        let presets = Presets::parse(PRESETS.as_bytes()).expect("valid presets");
        assert!(presets.is_relevant_key("amenity"));
        assert!(presets.is_relevant_key("cuisine"));
        // Only in the `addTags` of `shop/convenience`.
        assert!(presets.is_relevant_key("fuel"));
        assert!(!presets.is_relevant_key("name"));
        for pairs in [
            &[
                ("amenity", "fast_food"),
                ("cuisine", "burger"),
                ("name", "X"),
            ][..],
            &[("shop", "convenience"), ("fuel", "yes"), ("ref", "7")],
            &[("name", "Foo")],
        ] {
            let all = tags(pairs);
            let relevant: Vec<(String, String)> = all
                .iter()
                .filter(|(k, _)| presets.is_relevant_key(k))
                .cloned()
                .collect();
            assert_eq!(
                presets.place(&all, Geometry::Point),
                presets.place(&relevant, Geometry::Point)
            );
        }
    }

    #[test]
    fn class_parse() {
        for class in [Class::Food, Class::Tree, Class::None] {
            assert_eq!(Class::parse(class.as_str()), Some(class));
        }
        assert_eq!(Class::parse("bogus"), None);
    }

    #[test]
    fn class_of_longest_prefix() {
        assert_eq!(class_of("amenity/restaurant/pizza"), Class::Food);
        assert_eq!(
            class_of("amenity/vending_machine/parcel_pickup"),
            Class::Infrastructure
        );
        assert_eq!(class_of("emergency/fire_hydrant"), Class::Infrastructure);
        assert_eq!(class_of("emergency/ambulance_station"), Class::Services);
        assert_eq!(class_of("tourism/information/board"), Class::Infrastructure);
        assert_eq!(class_of("tourism/information/office"), Class::Services);
        assert_eq!(class_of("natural/tree"), Class::Tree);
        assert_eq!(class_of("natural/peak"), Class::Leisure);
        assert_eq!(class_of("leisure/resort"), Class::Lodging);
        assert_eq!(class_of("shop/hearing_aids"), Class::Health);
        assert_eq!(class_of("office/lawyer"), Class::Services);
        assert_eq!(class_of("building"), Class::Services);
    }

    #[test]
    fn class_table_has_no_duplicates() {
        let mut ids: Vec<&str> = CLASSES.iter().map(|(id, _)| *id).collect();
        ids.sort_unstable();
        let len = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), len);
    }

    #[test]
    fn exact_value_beats_wildcard() {
        assert_eq!(icon(&[("amenity", "cafe")], Geometry::Point), "maki-cafe");
        assert_eq!(
            icon(&[("amenity", "library")], Geometry::Point),
            "maki-marker"
        );
        assert_eq!(
            icon(
                &[("shop", "supermarket"), ("name", "Denner")],
                Geometry::Way
            ),
            "maki-grocery"
        );
    }

    #[test]
    fn more_matching_tags_win() {
        // A shop in a building: `shop=*` (0.35) beats `building=*` (0.3).
        assert_eq!(
            icon(&[("shop", "florist"), ("building", "yes")], Geometry::Way),
            "maki-shop"
        );
        assert_eq!(
            icon(&[("building", "yes")], Geometry::Relation),
            "maki-building"
        );
    }

    #[test]
    fn falls_back_to_parent_icon() {
        assert_eq!(
            icon(
                &[("amenity", "fast_food"), ("cuisine", "burger")],
                Geometry::Point
            ),
            "maki-fast-food"
        );
        assert_eq!(
            icon(&[("amenity", "post_box")], Geometry::Point),
            "maki-marker"
        );
        // No parent with a Maki or Temaki icon.
        assert_eq!(icon(&[("craft", "brewery")], Geometry::Point), "");
    }

    #[test]
    fn substitutes_icons_from_other_sets() {
        assert_eq!(
            icon(&[("tourism", "hotel")], Geometry::Point),
            "maki-lodging"
        );
        assert_eq!(
            icon(&[("tourism", "hotel"), ("stars", "4")], Geometry::Way),
            "maki-lodging"
        );
        assert_eq!(
            icon(&[("shop", "convenience")], Geometry::Point),
            "maki-convenience"
        );
    }

    #[test]
    fn icon_substitutes_are_drawn() {
        for (other, drawn) in ICON_SUBSTITUTES {
            assert!(!is_drawn_icon(other), "{other}");
            assert!(is_drawn_icon(drawn), "{drawn}");
        }
    }

    #[test]
    fn checks_geometry() {
        assert_eq!(icon(&[("building", "yes")], Geometry::Point), "");
        assert_eq!(icon(&[("amenity", "bench")], Geometry::Way), "temaki-bench");
        assert_eq!(
            icon(&[("amenity", "post_box")], Geometry::Way),
            "maki-marker"
        );
    }

    #[test]
    fn skips_regional_presets() {
        assert_eq!(
            icon(
                &[("amenity", "townhall"), ("townhall:type", "barangay")],
                Geometry::Point
            ),
            "temaki-town_hall"
        );
    }

    #[test]
    fn no_match() {
        assert_eq!(icon(&[], Geometry::Point), "");
        assert_eq!(icon(&[("name", "Foo")], Geometry::Point), "");
    }

    #[test]
    fn of_osm_type() {
        assert_eq!(Geometry::of_osm_type("node"), Geometry::Point);
        assert_eq!(Geometry::of_osm_type("way"), Geometry::Way);
        assert_eq!(Geometry::of_osm_type("relation"), Geometry::Relation);
    }
}
