//! Address lookups for Georgia, as methods of [Streets]; see [super]
//! for how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The OSM name of the one street near `atp` in Georgia that
    /// `street` names as Georgian addresses write names, by
    /// [same_georgian_street]: `შოთა რუსთაველის ქუჩა` for `რუსთაველის
    /// ქ.`, `ილია ჭავჭავაძის გამზირი` for `ი. ჭავჭავაძის გამზ.`,
    /// `Javakheti Street` for `Javakhetis Street`. First among the roads,
    /// then among OSM's addresses. See "Georgia" in
    /// `docs/notes/2026-12-11-address-formats.md`.
    pub(super) fn find_georgian(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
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

    /// The address of `atp` in Georgia from the first of the
    /// [georgian_streets] of `line` whose street is found: `რუსთაველის
    /// ქ.` and `28` of `ბათუმი, რუსთაველის ქ. 28`, `დიმიტრი გულიას
    /// ქუჩა` and `22` of `ქალაქი თბილისი, დიმიტრი გულიას ქუჩა, N 22`.
    /// `None` otherwise, with `used` left empty, so that the general
    /// rules still run.
    pub(super) fn lookup_georgian<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let streets = georgian_streets(line);
        let no_streets = streets.is_empty();
        for (street, housenumber) in streets {
            used.clear();
            let found = self.lookup_parts(atp, Parts::Street(street, housenumber), used);
            if matches!(found, Lookup::Found(_)) {
                self.counts.georgian_line.fetch_add(1, Ordering::Relaxed);
                return Some(found);
            }
        }
        used.clear();
        if let Some(found) = self.lookup_georgian_microdistrict(atp, line, used) {
            return Some(found);
        }
        if no_streets && let Some(found) = self.lookup_georgian_village(atp, line, used) {
            return Some(found);
        }
        None
    }

    /// The address of `atp` in Georgia from the microdistrict or
    /// quarter that `line` names, as OSM Georgia gives the addresses of
    /// the blocks there: `addr:place` and the block's number as
    /// `addr:housenumber`, as in `addr:place=გლდანის მე-4 მიკრო რაიონი`
    /// and `addr:housenumber=99` for `გლდანი, IV მ/რ, კორპუსი #99`. The
    /// `addr:place` of OSM's addresses nearby, from the
    /// neighbourhood-name index, by [same_georgian_microdistrict]; just
    /// one name may fit. `None` otherwise, with `used` left empty.
    fn lookup_georgian_microdistrict<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let wanted = georgian_microdistrict_key(line)?;
        let table = self.neighbourhoods.as_ref()?;
        // Each name that fits, and in how many cells. Several spellings
        // of one microdistrict may fit (`გლდანის მე-4 მიკრო რაიონი`,
        // `გლდანი IV მ/რ`): the one in the most cells wins, as for
        // [Streets::find_microdistrict].
        let mut spellings: HashMap<&str, (usize, &str)> = HashMap::new();
        for c in table.near_cell(CellID(atp.s2_cell_id)) {
            if georgian_microdistrict_key(c.match_name)
                .is_some_and(|osm| same_georgian_microdistrict(&wanted, &osm))
            {
                spellings.entry(c.name).or_insert((0, c.match_name)).0 += 1;
            }
        }
        let mut ranked: Vec<(&str, usize, &str)> =
            spellings.into_iter().map(|(n, (k, m))| (n, k, m)).collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let (name, osm) = match ranked.as_slice() {
            [] => return None,
            [(name, _, m)] => (name.to_string(), *m),
            [(name, first, m), (_, second, _), ..] if first > second => (name.to_string(), *m),
            _ => return None,
        };
        let osm = georgian_microdistrict_key(osm)?;
        let mut tags = vec![("addr:place".to_string(), name)];
        if let Some(building) = georgian_microdistrict_building(line) {
            used.push(building);
            tags.insert(
                0,
                (
                    "addr:housenumber".to_string(),
                    osm_housenumber(atp, building),
                ),
            );
        }
        // The line's parts up to the building, which name the
        // microdistrict and the town.
        used.extend(line.split([',', '(']).map(str::trim).filter(|p| {
            georgian_microdistrict_key(p).is_some() || names_georgian_district(p, &osm)
        }));
        self.counts
            .georgian_microdistrict
            .fetch_add(1, Ordering::Relaxed);
        Some(Lookup::Found(tags))
    }

    /// The address of `atp` in Georgia from the village that `line`
    /// names, a line with no street and house number: `addr:place`, as
    /// OSM spells the village, for `ბოლნისის რაიონი, სოფელი კაზრეთი` or
    /// `ქალაქი თბილისი, დასახლება ორხევი`; see [georgian_village]. The
    /// village is looked up among the areas that contain `atp`, the
    /// `addr:place` of OSM's addresses nearby, and the place nodes
    /// nearby, and just one may fit. OSM Georgia gives its few village
    /// addresses so, mostly without a house number, since most villages
    /// have no street names. `None` if no village is found, with `used`
    /// left empty.
    fn lookup_georgian_village<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let village = georgian_village(line)?;
        // `დაბა ასპინძა, ქუჩა ვარძია, ...`: a street without a number,
        // which the village alone would leave out.
        if line
            .split([',', ';', '('])
            .any(|part| is_georgian_street(part.trim()))
        {
            return None;
        }
        let none = |_: &str| None;
        // First OSM's addresses and place nodes, which give the `name`
        // (`მისაქციელი`), and only then the areas, which give the name in
        // the line's language (`Мисакциели`).
        let name = village.names.iter().find_map(|name| {
            let base = match_key(name);
            if let Some(found) = self.neighbourhood_place(atp, &base, none) {
                return found;
            }
            if let Some(found) = self.place_node(atp, &base, none) {
                return found;
            }
            self.admin_place(atp, &base, &base, false)
        })?;
        used.push(village.part);
        used.extend(village.districts);
        self.counts.georgian_village.fetch_add(1, Ordering::Relaxed);
        Some(Lookup::Found(vec![("addr:place".to_string(), name)]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table, table_at};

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
    fn test_georgian_villages_and_microdistricts() -> anyhow::Result<()> {
        let dir = tempfile::tempdir().unwrap();
        // Kazreti, a village in Bolnisi municipality, and Gldani, a
        // district of Tbilisi.
        let (vlat, vlng) = (41.38, 44.42);
        let (glat, glng) = (41.80, 44.82);
        let fine = |lat, lng| {
            CellID::from(s2::latlng::LatLng::from_degrees(lat, lng))
                .parent(PLACE_FINE_LEVEL)
                .0
        };
        let rows = vec![
            (
                fine(vlat, vlng),
                "კაზრეთი".to_string(),
                "კაზრეთი".to_string(),
            ),
            (
                fine(vlat, vlng),
                "კაზრეთი".to_string(),
                "kazreti".to_string(),
            ),
        ];
        let streets = Streets::new(
            Some(table_at(
                dir.path(),
                "streets.table",
                &[(glat, glng, "ჩიქოვანის ქუჩა", "ჩიქოვანის ქუჩა")],
            )),
            Some({
                // One spelling in two cells, the other in one.
                let cell = CellID::from(s2::latlng::LatLng::from_degrees(glat, glng))
                    .parent(STREET_CELL_LEVEL);
                let next = cell.all_neighbors(STREET_CELL_LEVEL)[0];
                let row = |cell: CellID, name: &str| (cell.0, name.to_string(), name.to_string());
                let rows = vec![
                    row(cell, "გლდანის მე-4 მიკრო რაიონი"),
                    row(cell, "გლდანის მე-5 მიკრო რაიონი"),
                    row(next, "გლდანის მე-5 მიკრო რაიონი"),
                    row(cell, "გლდანი V მ/რ"),
                ];
                StreetTable::create(
                    rows.into_iter(),
                    dir.path(),
                    &dir.path().join("neighbourhoods.table"),
                    1 << 20,
                )?
            }),
        )
        .with_places(Some(StreetTable::create(
            rows.into_iter(),
            dir.path(),
            &dir.path().join("places"),
            1 << 20,
        )?));
        let address = |lat, lng, line: &str| {
            streets
                .address(
                    &place(lat, lng, &[("addr:country", "GE"), ("addr:full", line)]),
                    None::<std::iter::Empty<_>>,
                )
                .map(|a| a.tags)
        };
        let tags = |pairs: &[(&str, &str)]| {
            Some(
                pairs
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(
            address(vlat, vlng, "ბოლნისის რაიონი, სოფელი კაზრეთი"),
            tags(&[("addr:place", "კაზრეთი")])
        );
        assert_eq!(
            address(vlat, vlng, "Kazreti village"),
            None,
            "no village word"
        );
        // Too far away.
        assert_eq!(address(vlat + 0.5, vlng, "სოფელი კაზრეთი"), None);
        assert_eq!(
            address(glat, glng, "გლდანი, IV მ/რ, კორპუსი #99"),
            tags(&[
                ("addr:housenumber", "99"),
                ("addr:place", "გლდანის მე-4 მიკრო რაიონი")
            ])
        );
        // Two spellings of one microdistrict: the one in more cells.
        assert_eq!(
            address(glat, glng, "გლდანი, მე-5 მ/რ, 74ა"),
            tags(&[
                ("addr:housenumber", "74ა"),
                ("addr:place", "გლდანის მე-5 მიკრო რაიონი")
            ])
        );
        // Near a block, not at it.
        assert_eq!(
            address(glat, glng, "გლდანი, IV მ/რ, 403-ის მიმდებარედ"),
            tags(&[("addr:place", "გლდანის მე-4 მიკრო რაიონი")])
        );
        assert_eq!(address(glat, glng, "გლდანი, VII მ/რ, კორპუსი #9"), None);
        // A street wins.
        assert_eq!(
            address(glat, glng, "გლდანი, IV მ/რ, ჩიქოვანის ქ. 12"),
            tags(&[
                ("addr:housenumber", "12"),
                ("addr:street", "ჩიქოვანის ქუჩა")
            ])
        );
        assert_eq!(streets.counts.georgian_village.load(Ordering::Relaxed), 1);
        assert_eq!(
            streets
                .counts
                .georgian_microdistrict
                .load(Ordering::Relaxed),
            3
        );
        Ok(())
    }
}
