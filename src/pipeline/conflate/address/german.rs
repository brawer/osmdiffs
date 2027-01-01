//! Address lookups for Germany, Austria, Switzerland and Liechtenstein,
//! as methods of [Streets]; see [super] for how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The address of `atp` in Germany, Austria, Switzerland or
    /// Liechtenstein from a street and house number at the start of
    /// `line`, with other text after them and no comma between, as
    /// [street_number_head] finds them (`Wiener Straße 3 Top 16A`), if
    /// the street is found. The text after is left unparsed. `None`
    /// otherwise, with `used` left empty.
    pub(super) fn lookup_german_head<'p>(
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

    /// The OSM name of the one street near `atp` whose [compound_key]
    /// is that of `street`, which writes a compound name apart where
    /// OSM writes it together, or the other way round:
    /// `Kaiser-Ebersdorfer Straße` for `Kaiserebersdorferstrasse`,
    /// `Humboldtring` for `Humboldt Ring`. First among the roads, then
    /// among OSM's addresses. Only for a street with a house number,
    /// once nothing else fits.
    pub(super) fn find_compound_street(
        &self,
        atp: &Place,
        street: &str,
    ) -> Result<&'a str, Lookup> {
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
    pub(super) fn find_numbered_village(&self, atp: &Place, written: &str) -> Option<String> {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matchers::street::MATCH_KEY_VERSION;
    use crate::pipeline::conflate::address::tests::{place, table, table_at, tags};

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
}
