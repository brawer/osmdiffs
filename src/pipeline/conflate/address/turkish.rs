//! Address lookups for Turkey, whose addresses name the neighbourhood,
//! as methods of [Streets]; see [super] for how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The OSM name of the one street near `atp` in Turkey that
    /// `street` names with other spaces, or with another type, by
    /// [turkish_street_key]. ATP and OSM often join or split a name
    /// differently (`NENEHATUN CAD.` and `Nene Hatun Caddesi`,
    /// `Reşitpaşa Cd.` and `Reşit Paşa Caddesi`), `sok_tr` breaks
    /// words inside the name (`MUSTAFA KE RİMOĞLU CADDESİ`), and the
    /// type may differ (`Girne Caddesi` for OSM's `Girne Bulvarı`).
    ///
    /// A street of the type as written comes first. Another type
    /// counts only between `Cadde` and `Bulvar`, or `Karayolu` and
    /// `Yolu`, for a name without a number, and only if no two streets
    /// nearby have that name with different types. First among the
    /// roads, then among OSM's addresses.
    pub(super) fn find_turkish(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if !in_country(atp, "TR") {
            return Err(Lookup::NoStreet);
        }
        let Some((name, kind)) = turkish_street_key(street) else {
            return Err(Lookup::NoStreet);
        };
        let cell = CellID(atp.s2_cell_id);
        let key = |osm: &str| turkish_street_key(osm);
        let alike = |a: &str, b: &str| key(a).is_some() && key(a) == key(b);
        let tables = [self.table.as_ref(), self.addr_streets.as_ref()];
        for table in tables.iter().flatten() {
            let same = |osm: &str| key(osm).is_some_and(|(n, k)| n == name && k == kind);
            match Self::find_in_by(table, cell, same, alike, self.addr_streets.as_ref()) {
                Err(Lookup::NoStreet) => {}
                found => {
                    if found.is_ok() {
                        self.counts.turkish_spacing.fetch_add(1, Ordering::Relaxed);
                    }
                    return found;
                }
            }
        }
        // Only among the types of main roads, and not for a numbered
        // street: `816. Cadde` and `816. Sokak` are two streets, and so
        // are `Hastane Sokak` and `Hastane Caddesi`, more often than
        // not.
        let other = |k: &str| match kind {
            "cadde" => k == "bulvar",
            "bulvar" => k == "cadde",
            "karayolu" => k == "yolu",
            _ => false,
        };
        if name.starts_with(|c: char| c.is_ascii_digit()) {
            return Err(Lookup::NoStreet);
        }
        for table in tables.iter().flatten() {
            // Any type, so that a `Kayseri Sokak` nearby makes
            // `Kayseri Caddesi` ambiguous for `Kayseri Bulvarı`.
            let same = |osm: &str| key(osm).is_some_and(|(n, _)| n == name);
            match Self::find_in_by(table, cell, same, alike, self.addr_streets.as_ref()) {
                Err(Lookup::NoStreet) => {}
                Ok(found) if !key(found).is_some_and(|(_, k)| other(k)) => {
                    return Err(Lookup::NoStreet);
                }
                found => {
                    if found.is_ok() {
                        self.counts
                            .turkish_other_type
                            .fetch_add(1, Ordering::Relaxed);
                    }
                    return found;
                }
            }
        }
        Err(Lookup::NoStreet)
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
    pub(super) fn neighbourhood(&self, atp: &Place, line: &str) -> Option<String> {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matchers::street::MATCH_KEY_VERSION;
    use crate::pipeline::conflate::address::tests::{place, table, table_at};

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
    fn test_find_turkish() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (41.0255, 28.9744);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Nene Hatun Caddesi", "Nene Hatun Caddesi"),
                    (lat, lng, "Girne Bulvarı", "Girne Bulvarı"),
                    (lat, lng, "İstiklal Caddesi", "İstiklal Caddesi"),
                    (lat, lng, "Hastane Caddesi", "Hastane Caddesi"),
                    (lat, lng, "816. Sokak", "816. Sokak"),
                    (lat, lng, "Atatürk Caddesi", "Atatürk Caddesi"),
                    (lat, lng, "Atatürk Bulvarı", "Atatürk Bulvarı"),
                    (lat, lng, "Kayseri Caddesi", "Kayseri Caddesi"),
                    (lat, lng, "Kayseri Sokak", "Kayseri Sokak"),
                    (lat, lng, "PTT Sokak", "PTT Sokak"),
                    (lat, lng, "PTT Sokağı", "PTT Sokağı"),
                ],
            )),
            None,
        );
        let street = |tags: &[(&str, &str)]| {
            let mut tags = tags.to_vec();
            tags.push(("addr:country", "TR"));
            let p = place(lat, lng, &tags);
            let address = streets.address(&p, None::<std::iter::Empty<(&str, &str)>>)?;
            let get = |key: &str| {
                address
                    .tags
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone())
            };
            Some((get("addr:street")?, get("addr:housenumber")))
        };
        let line = |line: &str| street(&[("addr:street_address", line)]).map(|(s, _)| s);
        let found = |s: &str| Some(s.to_string());
        // Other spaces, and a word that `sok_tr` broke.
        assert_eq!(
            line("Yayla Mah. NENEHATUN CAD. NO:63/A"),
            found("Nene Hatun Caddesi")
        );
        assert_eq!(
            line("Yayla Mah. NENE HA TUN CAD. NO:63"),
            found("Nene Hatun Caddesi")
        );
        // `Cadde` and `Caddesi` are one type.
        assert_eq!(
            line("FIRAT MAHALLESİ İSTİKLAL CADDE No: 34 A"),
            found("İstiklal Caddesi")
        );
        // `Caddesi` for `Bulvarı`, but not `Caddesi` for `Sokak`, a
        // number, or a name that OSM has with two types.
        assert_eq!(
            line("Bahçelievler Mah. Girne Caddesi No: 170"),
            found("Girne Bulvarı")
        );
        assert_eq!(line("Kiremitocağı Mah. Hastane Sok. No:1"), None);
        assert_eq!(line("Cengizhan Mah. 816. Cadde No: 3"), None);
        assert_eq!(line("Yeni Mah. Kayseri Bulvarı No: 3"), None);
        assert_eq!(
            line("Saray Mah. Atatürk Blv. No: 3"),
            found("Atatürk Bulvarı")
        );
        // Both spellings nearby: the one as written.
        assert_eq!(
            line("Ahmetvefikpaşa Mah. PTT Sokak No: 1"),
            found("PTT Sokak")
        );
        // The neighbourhood and street in `addr:street`, as
        // `turk_telekom_tr` gives them, with a letter for a number.
        assert_eq!(
            street(&[
                ("addr:street", "YILMAZ MAH. GİRNE CADDESİ"),
                ("addr:housenumber", "A")
            ]),
            Some(("Girne Bulvarı".to_string(), None))
        );
        assert_eq!(
            street(&[
                ("addr:street", "YENİ MAH. İSTİKLAL CAD. TÜRK TELEKOM"),
                ("addr:housenumber", "12")
            ]),
            Some(("İstiklal Caddesi".to_string(), Some("12".to_string())))
        );
        let c = &streets.counts;
        assert_eq!(c.turkish_spacing.load(Ordering::Relaxed), 2);
        assert_eq!(c.turkish_other_type.load(Ordering::Relaxed), 2);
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
}
