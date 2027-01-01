//! Address lookups for the United States and Canada, as methods of
//! [Streets]; see [super] for how they fit together.

use super::*;

impl<'a> Streets<'a> {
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
    pub(super) fn side_warnings(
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
    pub(super) fn find_loose(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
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
    pub(super) fn find_french_order(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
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

    /// The OSM name of the one street near `atp` in the US or Canada
    /// that `wanted` names but for a direction after the street type,
    /// which one of them leaves out: Tulsa writes the side of town
    /// there (`South Lewis Avenue East`, `East 41st Street South`) and
    /// Calgary its quadrant (`Lake Bonavista Drive SE`), but addresses
    /// often leave it out (`S Lewis Ave`)
    /// ([brawer/osmdiffs#1271](https://github.com/brawer/osmdiffs/issues/1271)).
    /// First among the roads, then among OSM's addresses.
    pub(super) fn find_without_side(
        &self,
        atp: &Place,
        wanted: &StreetWords,
    ) -> Result<&'a str, Lookup> {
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
    pub(super) fn find_highway(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table, table_at, tags};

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
}
