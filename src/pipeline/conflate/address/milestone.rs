//! Address lookups for roads at a kilometre, such as `SS 16 KM
//! 309+314`, as methods of [Streets]; see [super] for how they fit
//! together.

use super::*;

impl<'a> Streets<'a> {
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
    pub(super) fn lookup_milestone(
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
        let mut wanted_refs: Vec<String> = ref_keys(road)
            .into_iter()
            .map(|k| if portugal { portuguese_ref_key(&k) } else { k })
            .collect();
        // `11` for `11-es út`, Hungary's main road 11.
        if is_hungary(atp)
            && let Some(number) = hungarian_road_ref(road)
        {
            wanted_refs.push(number);
        }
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

    /// The cross street `cross` of a road at a kilometre, as written
    /// and as OSM names it, if OSM has it near `atp` and it isn't
    /// `street`, the road itself.
    pub(super) fn find_cross_street<'p>(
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table, tags};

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
    fn test_hungarian_milestone() {
        let dir = tempfile::tempdir().unwrap();
        // Near Szentendre, on main road 11 and motorway M0.
        let (lat, lng) = (47.66, 19.07);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "11", "11"),
                    (lat, lng, "Dunakanyar körút", "Dunakanyar körút"),
                    (lat, lng, "Dunakanyar körút", "11"),
                    (lat, lng, "M0", "M0"),
                ],
            )),
            None,
        );
        let lookup = |line: &str, country: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:country", country), ("addr:street_address", line)],
            ))
        };
        let found_ref = |street: &str, street_ref: &str, km: &str| {
            tags(&[
                ("addr:milestone", km),
                ("addr:street", street),
                ("addr:street:ref", street_ref),
            ])
        };
        assert_eq!(
            lookup("11-es út 17. km", "HU"),
            found_ref("Dunakanyar körút", "11", "17")
        );
        assert_eq!(
            lookup("M0 körgyűrű 6 km", "HU"),
            tags(&[("addr:milestone", "6"), ("addr:street", "M0")])
        );
        // A bare number is a road's `ref` only in Hungary.
        assert_eq!(lookup("11-es út 17. km", "AT"), Lookup::NoStreet);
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
}
