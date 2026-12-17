//! Matches car parks (`amenity=parking`), such as the coin parking
//! lots of Mitsui Repark in Japan or the garages of Q-Park in Europe.
//!
//! OpenStreetMap maps most car parks as areas traced from aerial
//! imagery, with no tag but `amenity=parking`, so the match rests on
//! position: an AllThePlaces point inside an OSM car park, or within
//! [NEAR_METERS] of its outline, is taken to be that car park. An OSM
//! car park of the same brand or operator may be farther away, up to
//! [SAME_BRAND_METERS]; one of another brand or operator never
//! matches. A nameless car park that isn't public, or is far too large
//! for the ATP capacity, doesn't match by position either. See `docs/notes/2026-12-13-parking-lots.md` for the
//! measurements behind the numbers, and
//! [brawer/osmdiffs#1183](https://github.com/brawer/osmdiffs/issues/1183)
//! for what we want to do with the matches.

use super::{Matcher, OsmCandidate, geo_point_distance, meters_to_chord_angle, parse_wikidata_ids};
use crate::places::Place;
use geo::{ChamberlainDuquetteArea, Closest, ClosestPoint};
use s2::{cell::Cell, cellid::CellID, latlng::LatLng, point::Point, s1::ChordAngle};

/// An OSM car park without brand or operator matches if the ATP point
/// is inside it, or at most this far from its outline or node. In the
/// eight evaluation cities, such matches inside or within 5 m
/// outnumber those of ATP points moved 2 km four to one (849 against
/// 198); between 5 and 10 m, it is only 193 against 130, so chance
/// catches up quickly in a dense city.
const NEAR_METERS: f64 = 5.0;

/// An OSM car park of the same brand or operator may be this far
/// away. Within 10 m, the eight evaluation cities have 549 such
/// matches against 9 by chance; from 10 to 50 m, another 120 against
/// 42.
const SAME_BRAND_METERS: f64 = 10.0;

/// Score of a car park of the same brand, before distance.
const SAME_BRAND_MIN_SCORE: f64 = 0.9;

/// Score of a car park without brand or operator that contains the
/// ATP point. Below [SAME_BRAND_MIN_SCORE], so that a car park of the
/// right brand wins over a nameless one next to it.
const POSITION_FACTOR: f64 = 0.8;

/// OSM `access` values of car parks that the public can't use. AllThePlaces
/// lists public car parks, so a nameless one with these is no match
/// by position: within 5 m, such car parks make up 30% of the matches
/// of ATP points moved 2 km, but 13% of the real ones.
const NOT_PUBLIC: &[&str] = &["customers", "delivery", "no", "permit", "private"];

/// A nameless OSM car park whose area holds more square meters per
/// ATP parking space than this is no match by position. Real matches
/// have 26 m² per space at the median; a coin lot of 5 spaces in a
/// supermarket's 2,000 m² car park is likely a lot next to it. Within
/// 5 m, this leaves out 22 real matches and 48 by chance.
const MAX_SQUARE_METERS_PER_SPACE: f64 = 150.0;

/// Spiders whose features are no car parks that OSM would map, so we
/// leave them alone. `justpark_gb` and `yespark` list spaces that
/// people rent out, such as their driveway or a space in their
/// building's garage: in London and Paris, an OSM car park is within
/// 10 m of 5% and 3% of them, against 2% when they are moved 2 km. The
/// city parking spaces of Sydney and Brisbane are parking meters along
/// a street, and Sydney's are as close to an OSM car park as chance
/// has it.
const NOT_CAR_PARK_SPIDERS: &[&str] = &[
    "brisbane_city_council_parking_spaces_au",
    "city_of_sydney_parking_spaces_au",
    "justpark_gb",
    "yespark",
];

/// Brand and operator names that say nothing about who runs a car
/// park, after [compact]: an OSM car park with `operator=Parking` is
/// no evidence against APCOA Parking, nor for it.
const GENERIC_NAMES: &[&str] = &[
    "carpark",
    "coinparking",
    "park",
    "parking",
    "private",
    "public",
    "コインパーキング",
    "パーキング",
    "駐車場",
    "停車場",
];

/// Whether `tags` describe a car park: `amenity=parking`, alone or in
/// a list of values.
fn is_car_park<'a>(mut tags: impl Iterator<Item = (&'a str, &'a str)>) -> bool {
    tags.any(|(k, v)| k == "amenity" && v.split(';').any(|v| v.trim() == "parking"))
}

/// `value` in lowercase, with nothing but letters and digits, so that
/// `Q-Park` becomes `qpark` and `三井のリパーク` stays as it is.
fn compact(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Who runs a car park, as far as its tags say: the Wikidata IDs of
/// its brand and operator, and the [compact]ed names in `brand`,
/// `operator` and their language variants, such as `brand:en=Repark`
/// and `brand:ja=三井のリパーク`, without [GENERIC_NAMES].
#[derive(Clone, Debug, Default, PartialEq)]
struct Operator {
    ids: Vec<u64>,
    names: Vec<String>,
}

impl Operator {
    fn from_tags<'a>(tags: impl Iterator<Item = (&'a str, &'a str)>) -> Operator {
        let mut operator = Operator::default();
        for (key, value) in tags {
            if key == "brand:wikidata" || key == "operator:wikidata" {
                operator.ids.extend(parse_wikidata_ids(value));
            } else if is_name_key(key) {
                operator.names.extend(value.split(';').map(compact));
            }
        }
        operator
            .names
            .retain(|n| n.chars().count() >= 3 && !GENERIC_NAMES.contains(&n.as_str()));
        operator.names.sort();
        operator.names.dedup();
        operator
    }

    fn is_empty(&self) -> bool {
        self.ids.is_empty() && self.names.is_empty()
    }

    /// Whether `self` and `other` share a Wikidata ID, or a name that
    /// contains the other: `Q-Park` agrees with `Q-Park Nederland`, and
    /// `リパーク` with `三井のリパーク`.
    fn agrees(&self, other: &Operator) -> bool {
        self.ids.iter().any(|id| other.ids.contains(id))
            || self
                .names
                .iter()
                .any(|a| other.names.iter().any(|o| names_agree(a, o)))
    }

    /// Whether the `name` of an OSM car park without brand or operator
    /// names us: it contains one of our names, such as
    /// `三井のリパーク阿佐谷南3丁目第2`, or is part of one, such as
    /// `Repark` of `Mitsui Repark`. A name that is part of ours must
    /// have at least four letters and not be generic, so that
    /// `パーク` (park) says nothing.
    fn named_in(&self, name: &str) -> bool {
        let name = compact(name);
        let part_of_ours = name.chars().count() >= 4 && !GENERIC_NAMES.contains(&name.as_str());
        self.names
            .iter()
            .any(|n| name.contains(n.as_str()) || (part_of_ours && n.contains(name.as_str())))
    }
}

/// Whether one [compact]ed name contains the other.
fn names_agree(a: &str, b: &str) -> bool {
    a.contains(b) || b.contains(a)
}

/// `brand`, `operator`, and their language variants such as
/// `brand:en`, but not `brand:wikidata` or `operator:type`.
fn is_name_key(key: &str) -> bool {
    let Some(rest) = key
        .strip_prefix("brand")
        .or_else(|| key.strip_prefix("operator"))
    else {
        return false;
    };
    rest.is_empty()
        || rest.strip_prefix(':').is_some_and(|lang| {
            (2..=3).contains(&lang.len()) && lang.chars().all(|c| c.is_ascii_lowercase())
        })
}

/// How an OSM car park relates to the operator of an ATP one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Evidence {
    /// Same brand or operator, by tags or by name.
    SameBrand,
    /// OSM says nothing about who runs it.
    Position,
    /// Another brand or operator: no match.
    OtherBrand,
}

/// Matches car parks; see the module documentation. Matches are one
/// to one within a spider ([Matcher::is_exclusive]), since a spider's
/// car parks are separate places, and in Japan, two coin parking lots
/// of one brand often lie next to each other.
pub struct ParkingMatcher {
    center: Point,
    operator: Operator,
    /// The ATP `capacity`, if any.
    capacity: Option<f64>,
}

impl ParkingMatcher {
    pub fn for_place(place: &Place) -> Option<ParkingMatcher> {
        let tags = || place.tags.iter().map(|(k, v)| (k.as_str(), v.as_str()));
        if !is_car_park(tags()) || NOT_CAR_PARK_SPIDERS.contains(&place.spider.as_str()) {
            return None;
        }
        Some(ParkingMatcher {
            center: Cell::from(CellID(place.s2_cell_id)).center(),
            operator: Operator::from_tags(tags()),
            capacity: tags()
                .find(|&(k, _)| k == "capacity")
                .and_then(|(_, v)| v.trim().parse::<u32>().ok())
                .filter(|&c| c > 0)
                .map(f64::from),
        })
    }

    fn evidence(&self, candidate: &OsmCandidate) -> Evidence {
        // An ATP car park without an operator can't tell.
        if self.operator.is_empty() {
            return Evidence::Position;
        }
        let osm = Operator::from_tags(candidate.tags());
        if !osm.is_empty() {
            return if self.operator.agrees(&osm) {
                Evidence::SameBrand
            } else {
                Evidence::OtherBrand
            };
        }
        // OSM names many coin parking lots in Japan after their
        // operator, without `brand` or `operator`. A name that doesn't
        // say ours doesn't rule out a match, since it may be stale.
        let named = candidate
            .tags()
            .find(|&(k, _)| k == "name")
            .is_some_and(|(_, name)| self.operator.named_in(name));
        if named {
            Evidence::SameBrand
        } else {
            Evidence::Position
        }
    }

    /// Whether a car park without brand or operator can't be ours,
    /// though close enough: it isn't open to the public
    /// ([NOT_PUBLIC]), or it is far too large for our capacity
    /// ([MAX_SQUARE_METERS_PER_SPACE]).
    fn ruled_out(&self, candidate: &OsmCandidate, geometry: &geo::Geometry<f64>) -> bool {
        let not_public = candidate
            .tags()
            .any(|(k, v)| k == "access" && NOT_PUBLIC.contains(&v.trim()));
        let too_large = self.capacity.is_some_and(|capacity| {
            matches!(
                geometry,
                geo::Geometry::Polygon(_) | geo::Geometry::MultiPolygon(_)
            ) && geometry.chamberlain_duquette_unsigned_area() / capacity
                > MAX_SQUARE_METERS_PER_SPACE
        });
        not_public || too_large
    }

    /// Meters from our point to `geometry`: 0 inside an area,
    /// otherwise to its outline or node. `None` if it can't be told.
    fn distance(&self, geometry: &geo::Geometry<f64>) -> Option<f64> {
        let ll = LatLng::from(self.center);
        let atp = geo::Point::new(ll.lng.deg(), ll.lat.deg());
        match geometry.closest_point(&atp) {
            Closest::Intersection(_) => Some(0.0),
            Closest::SinglePoint(p) => Some(geo_point_distance(&self.center, &p)),
            Closest::Indeterminate => None,
        }
    }
}

impl Matcher for ParkingMatcher {
    /// `brand` when the brand or operator agrees, else `position`.
    fn rule(&self, candidate: &OsmCandidate) -> &'static str {
        match self.evidence(candidate) {
            Evidence::SameBrand => "brand",
            _ => "position",
        }
    }

    fn score_osm_candidate(&self, candidate: &OsmCandidate) -> f64 {
        if !is_car_park(candidate.tags()) {
            return 0.0;
        }
        let evidence = self.evidence(candidate);
        let (max_meters, best, worst) = match evidence {
            Evidence::SameBrand => (SAME_BRAND_METERS, 1.0, SAME_BRAND_MIN_SCORE),
            Evidence::Position => (NEAR_METERS, POSITION_FACTOR, 0.0),
            Evidence::OtherBrand => return 0.0,
        };
        let Ok(geometry) = candidate.geometry() else {
            return 0.0;
        };
        let Some(meters) = self.distance(&geometry) else {
            return 0.0;
        };
        if meters > max_meters {
            return 0.0;
        }
        if evidence == Evidence::Position && self.ruled_out(candidate, &geometry) {
            return 0.0;
        }
        // Linearly from `best` at 0 m down to `worst` at `max_meters`,
        // but never quite 0 within the radius.
        let score = worst + (best - worst) * (max_meters - meters) / max_meters;
        score.max(f64::EPSILON)
    }

    fn is_exclusive(&self) -> bool {
        true
    }

    /// Not yet: whether an OSM car park of a brand that no ATP feature
    /// took is gone, as #1183 suggests for Japan, needs its own look
    /// once we have seen the matches.
    fn counts_for_coverage(&self) -> bool {
        false
    }

    fn max_distance(&self) -> Option<ChordAngle> {
        Some(meters_to_chord_angle(if self.operator.is_empty() {
            NEAR_METERS
        } else {
            SAME_BRAND_METERS
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matchers::MatchMask;
    use crate::tables::{Feature, StringPool};
    use crate::utils::UtcTimestamp;
    use tempfile::TempDir;

    const LAT: f64 = 35.6895;
    const LON: f64 = 139.6917;
    /// Meters per degree of latitude.
    const M_PER_DEG: f64 = 111_195.0;

    fn place(spider: &str, tags: &[(&str, &str)]) -> Place {
        let mut mask = MatchMask::default();
        for (k, v) in tags {
            mask.add_tag(k, v);
        }
        let coord = geo::Coord { x: LON, y: LAT };
        Place::new(
            &coord,
            String::from(spider),
            mask,
            tags.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            &geo::Geometry::from(geo::Point::from(coord)),
            UtcTimestamp(time::UtcDateTime::from_unix_timestamp(1_770_000_000).unwrap()),
        )
        .expect("valid place")
    }

    /// Where the OSM candidate is, relative to the ATP point.
    #[derive(Clone, Copy)]
    enum Shape {
        /// A node this many meters north.
        Node(f64),
        /// A square area, 20 m wide, whose southern edge is this many
        /// meters north; negative values put the ATP point inside.
        Area(f64),
    }

    fn geometry(shape: Shape) -> geo::Geometry<f64> {
        let deg = |m: f64| m / M_PER_DEG;
        match shape {
            Shape::Node(m) => geo::Point::new(LON, LAT + deg(m)).into(),
            Shape::Area(m) => {
                let (s, n) = (LAT + deg(m), LAT + deg(m + 20.0));
                let (w, e) = (LON - deg(10.0), LON + deg(10.0));
                geo::Polygon::new(
                    geo::LineString::from(vec![(w, s), (e, s), (e, n), (w, n), (w, s)]),
                    vec![],
                )
                .into()
            }
        }
    }

    fn with_candidate<T>(
        osm: &[(&str, &str)],
        shape: Shape,
        f: impl FnOnce(&OsmCandidate) -> T,
    ) -> T {
        let dir = TempDir::new().expect("tempdir");
        let mut strings: Vec<String> = osm
            .iter()
            .flat_map(|(k, v)| [k.to_string(), v.to_string()])
            .collect();
        strings.sort();
        strings.dedup();
        let pool = StringPool::create(strings.into_iter(), dir.path(), &dir.path().join("strings"))
            .expect("StringPool::create");
        let tags = osm
            .iter()
            .flat_map(|(k, v)| {
                [
                    pool.lookup(k).unwrap() as u32,
                    pool.lookup(v).unwrap() as u32,
                ]
            })
            .collect();
        let feature = Feature {
            id: 1,
            tags,
            geometry_wkb: crate::geometry::encode_wkb(&geometry(shape)),
            ..Default::default()
        };
        f(&OsmCandidate {
            feature: &feature,
            strings: &pool,
        })
    }

    /// The score and rule of an ATP car park of `spider` against an
    /// OSM candidate; `None` if the ATP feature gets no matcher.
    fn score(
        spider: &str,
        atp: &[(&str, &str)],
        osm: &[(&str, &str)],
        shape: Shape,
    ) -> Option<(f64, &'static str)> {
        let matcher = ParkingMatcher::for_place(&place(spider, atp))?;
        Some(with_candidate(osm, shape, |c| {
            let score = matcher.score_osm_candidate(c);
            let rule = if score > 0.0 { matcher.rule(c) } else { "" };
            (score, rule)
        }))
    }

    // ATP features, as the spiders emit them (shortened).
    const REPARK: &[(&str, &str)] = &[
        ("amenity", "parking"),
        ("brand", "三井のリパーク"),
        ("brand:en", "Mitsui Repark"),
        ("brand:ja", "三井のリパーク"),
        ("operator", "三井不動産リアルティ"),
        ("capacity", "18"),
        ("ref", "REP0029240"),
    ];
    const SMALL_REPARK: &[(&str, &str)] = &[
        ("amenity", "parking"),
        ("brand", "三井のリパーク"),
        ("capacity", "2"),
    ];
    const Q_PARK: &[(&str, &str)] = &[
        ("amenity", "parking"),
        ("name", "Q-Park Viroflay - Bibliothèque"),
        ("brand", "Q-Park"),
        ("brand:wikidata", "Q1127798"),
        ("operator", "Q-Park"),
        ("operator:wikidata", "Q1127798"),
    ];
    const APCOA: &[(&str, &str)] = &[
        ("amenity", "parking"),
        ("operator", "APCOA Parking"),
        ("operator:wikidata", "Q296108"),
    ];
    const AS_24: &[(&str, &str)] = &[
        ("amenity", "parking"),
        ("hgv", "yes"),
        ("name", "PLANTPOWER - DBT Logistics"),
    ];

    const PLAIN: &[(&str, &str)] = &[("amenity", "parking")];
    const SURFACE: &[(&str, &str)] = &[("amenity", "parking"), ("parking", "surface")];

    struct Case {
        what: &'static str,
        spider: &'static str,
        atp: &'static [(&'static str, &'static str)],
        osm: &'static [(&'static str, &'static str)],
        shape: Shape,
        /// Expected score, inclusive range, and rule.
        want: (f64, f64, &'static str),
    }

    const NO_MATCH: (f64, f64, &str) = (0.0, 0.0, "");

    const CASES: &[Case] = &[
        Case {
            what: "inside a car park without tags",
            spider: "repark_jp",
            atp: REPARK,
            osm: PLAIN,
            shape: Shape::Area(-5.0),
            want: (POSITION_FACTOR, POSITION_FACTOR, "position"),
        },
        Case {
            what: "2.5 m from a car park without tags",
            spider: "repark_jp",
            atp: REPARK,
            osm: SURFACE,
            shape: Shape::Area(2.5),
            want: (0.39, 0.41, "position"),
        },
        Case {
            what: "a node without tags, 2.5 m away",
            spider: "repark_jp",
            atp: REPARK,
            osm: PLAIN,
            shape: Shape::Node(2.5),
            want: (0.39, 0.41, "position"),
        },
        Case {
            what: "8 m from a car park without tags",
            spider: "repark_jp",
            atp: REPARK,
            osm: PLAIN,
            shape: Shape::Area(8.0),
            want: NO_MATCH,
        },
        Case {
            what: "inside a car park of the same brand",
            spider: "repark_jp",
            atp: REPARK,
            osm: &[("amenity", "parking"), ("brand", "三井のリパーク")],
            shape: Shape::Area(-5.0),
            want: (1.0, 1.0, "brand"),
        },
        Case {
            what: "the operator agrees with the brand's short name",
            spider: "repark_jp",
            atp: REPARK,
            osm: &[("amenity", "parking"), ("operator", "リパーク")],
            shape: Shape::Area(5.0),
            want: (0.94, 0.96, "brand"),
        },
        Case {
            what: "same brand 8 m away",
            spider: "q_park",
            atp: Q_PARK,
            osm: &[
                ("amenity", "parking"),
                ("parking", "underground"),
                ("operator", "Q-Park Nederland"),
            ],
            shape: Shape::Node(8.0),
            want: (0.91, 0.93, "brand"),
        },
        Case {
            what: "same brand by Wikidata ID",
            spider: "q_park",
            atp: Q_PARK,
            osm: &[("amenity", "parking"), ("brand:wikidata", "Q1127798")],
            shape: Shape::Area(-1.0),
            want: (1.0, 1.0, "brand"),
        },
        Case {
            what: "same brand 15 m away",
            spider: "q_park",
            atp: Q_PARK,
            osm: &[("amenity", "parking"), ("operator", "Q-Park")],
            shape: Shape::Node(15.0),
            want: NO_MATCH,
        },
        Case {
            what: "the name of an OSM car park without operator says ours",
            spider: "repark_jp",
            atp: REPARK,
            osm: &[
                ("amenity", "parking"),
                ("name", "三井のリパーク阿佐谷南3丁目第2"),
            ],
            shape: Shape::Area(3.0),
            want: (0.96, 0.98, "brand"),
        },
        Case {
            what: "a private car park without brand",
            spider: "repark_jp",
            atp: REPARK,
            osm: &[("amenity", "parking"), ("access", "private")],
            shape: Shape::Area(-5.0),
            want: NO_MATCH,
        },
        Case {
            what: "a car park for customers without brand",
            spider: "repark_jp",
            atp: REPARK,
            osm: &[("amenity", "parking"), ("access", "customers")],
            shape: Shape::Node(1.0),
            want: NO_MATCH,
        },
        Case {
            what: "a private car park of the same brand",
            spider: "repark_jp",
            atp: REPARK,
            osm: &[
                ("amenity", "parking"),
                ("access", "private"),
                ("brand", "三井のリパーク"),
            ],
            shape: Shape::Area(-5.0),
            want: (1.0, 1.0, "brand"),
        },
        Case {
            what: "a public car park without brand",
            spider: "repark_jp",
            atp: REPARK,
            osm: &[("amenity", "parking"), ("access", "yes")],
            shape: Shape::Area(-5.0),
            want: (POSITION_FACTOR, POSITION_FACTOR, "position"),
        },
        Case {
            what: "400 m² are too large for 2 spaces",
            spider: "repark_jp",
            atp: SMALL_REPARK,
            osm: PLAIN,
            shape: Shape::Area(-5.0),
            want: NO_MATCH,
        },
        Case {
            what: "a node says nothing about the size",
            spider: "repark_jp",
            atp: SMALL_REPARK,
            osm: PLAIN,
            shape: Shape::Node(1.0),
            want: (0.63, 0.65, "position"),
        },
        Case {
            what: "size doesn't matter for the same brand",
            spider: "repark_jp",
            atp: SMALL_REPARK,
            osm: &[("amenity", "parking"), ("brand", "三井のリパーク")],
            shape: Shape::Area(-5.0),
            want: (1.0, 1.0, "brand"),
        },
        Case {
            what: "an OSM name that is part of our brand",
            spider: "repark_jp",
            atp: REPARK,
            osm: &[("amenity", "parking"), ("name", "Repark")],
            shape: Shape::Area(-5.0),
            want: (1.0, 1.0, "brand"),
        },
        Case {
            what: "a generic OSM name says nothing",
            spider: "repark_jp",
            atp: REPARK,
            osm: &[("amenity", "parking"), ("name", "パーク")],
            shape: Shape::Area(2.5),
            want: (0.39, 0.41, "position"),
        },
        Case {
            what: "an OSM name that says another brand doesn't rule out a match",
            spider: "repark_jp",
            atp: REPARK,
            osm: &[("amenity", "parking"), ("name", "タイムズ久我山第5")],
            shape: Shape::Area(-5.0),
            want: (POSITION_FACTOR, POSITION_FACTOR, "position"),
        },
        Case {
            what: "another operator, even with the point inside",
            spider: "repark_jp",
            atp: REPARK,
            osm: &[("amenity", "parking"), ("operator", "タイムズ")],
            shape: Shape::Area(-5.0),
            want: NO_MATCH,
        },
        Case {
            what: "another brand by Wikidata ID",
            spider: "q_park",
            atp: Q_PARK,
            osm: &[("amenity", "parking"), ("operator:wikidata", "Q296108")],
            shape: Shape::Area(-5.0),
            want: NO_MATCH,
        },
        Case {
            what: "a generic operator is no evidence either way",
            spider: "apcoa",
            atp: APCOA,
            osm: &[("amenity", "parking"), ("operator", "Parking")],
            shape: Shape::Area(-5.0),
            want: (POSITION_FACTOR, POSITION_FACTOR, "position"),
        },
        Case {
            what: "APCOA agrees with APCOA Parking",
            spider: "apcoa",
            atp: APCOA,
            osm: &[("amenity", "parking"), ("operator", "APCOA")],
            shape: Shape::Area(-5.0),
            want: (1.0, 1.0, "brand"),
        },
        Case {
            what: "an ATP car park without operator matches any by position",
            spider: "as_24",
            atp: AS_24,
            osm: &[("amenity", "parking"), ("operator", "Autobahn GmbH")],
            shape: Shape::Area(-5.0),
            want: (POSITION_FACTOR, POSITION_FACTOR, "position"),
        },
        Case {
            what: "a car park of many uses",
            spider: "repark_jp",
            atp: REPARK,
            osm: &[("amenity", "parking;fuel")],
            shape: Shape::Area(-5.0),
            want: (POSITION_FACTOR, POSITION_FACTOR, "position"),
        },
        Case {
            what: "no motorcycle parking",
            spider: "repark_jp",
            atp: REPARK,
            osm: &[("amenity", "motorcycle_parking")],
            shape: Shape::Area(-5.0),
            want: NO_MATCH,
        },
    ];

    #[test]
    fn cases() {
        for case in CASES {
            let (score, rule) =
                score(case.spider, case.atp, case.osm, case.shape).expect(case.what);
            let (lo, hi, want_rule) = case.want;
            assert!(
                (lo..=hi).contains(&score),
                "{}: score {score}, want {lo}..={hi}",
                case.what
            );
            assert_eq!(rule, want_rule, "{}", case.what);
        }
    }

    #[test]
    fn spiders_without_car_parks() {
        let justpark = &[("amenity", "parking"), ("brand", "JustPark")];
        assert!(ParkingMatcher::for_place(&place("justpark_gb", justpark)).is_none());
        assert!(ParkingMatcher::for_place(&place("repark_jp", justpark)).is_some());
        let bike = &[("amenity", "bicycle_parking")];
        assert!(ParkingMatcher::for_place(&place("repark_jp", bike)).is_none());
    }

    #[test]
    fn same_brand_wins_over_nameless_neighbour() {
        let same = score(
            "repark_jp",
            REPARK,
            &[("amenity", "parking"), ("brand", "三井のリパーク")],
            Shape::Area(8.0),
        )
        .unwrap()
        .0;
        let nameless = score("repark_jp", REPARK, PLAIN, Shape::Area(-5.0))
            .unwrap()
            .0;
        assert!(same > nameless);
    }

    #[test]
    fn max_distance() {
        let m = ParkingMatcher::for_place(&place("repark_jp", REPARK)).unwrap();
        assert_eq!(
            m.max_distance(),
            Some(meters_to_chord_angle(SAME_BRAND_METERS))
        );
        let m = ParkingMatcher::for_place(&place("as_24", AS_24)).unwrap();
        assert_eq!(m.max_distance(), Some(meters_to_chord_angle(NEAR_METERS)));
        assert!(m.is_exclusive());
        assert!(!m.counts_for_coverage());
    }

    #[test]
    fn test_is_name_key() {
        assert!(is_name_key("brand"));
        assert!(is_name_key("operator"));
        assert!(is_name_key("brand:en"));
        assert!(is_name_key("operator:ja"));
        assert!(!is_name_key("brand:wikidata"));
        assert!(!is_name_key("operator:type"));
        assert!(!is_name_key("branch"));
    }

    #[test]
    fn test_operator() {
        let op = Operator::from_tags(REPARK.iter().copied());
        assert_eq!(
            op.names,
            ["mitsuirepark", "三井のリパーク", "三井不動産リアルティ"]
        );
        let generic = Operator::from_tags([("operator", "Parking"), ("brand", "P")].into_iter());
        assert!(generic.is_empty());
    }
}
