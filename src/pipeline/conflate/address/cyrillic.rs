//! Address lookups for Bulgarian housing estates, Russian villages and
//! microdistricts, which have no street, as methods of [Streets]; see
//! [super] for how they fit together.

use super::*;

impl<'a> Streets<'a> {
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
    pub(super) fn find_estate(&self, atp: &Place, estate: &str) -> Option<String> {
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
    pub(super) fn find_village(&self, atp: &Place, village: &str) -> Option<String> {
        self.find_place(atp, village, village_key, true)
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
    pub(super) fn find_microdistrict(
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matchers::street::MATCH_KEY_VERSION;
    use crate::pipeline::conflate::address::tests::{place, table, table_at, tags};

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
}
