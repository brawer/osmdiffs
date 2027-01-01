//! Address lookups for Finland, Estonia, Sweden, Norway, Denmark and
//! Iceland, as methods of [Streets]; see [super] for how they fit
//! together.

use super::*;

impl<'a> Streets<'a> {
    /// The address of `atp` in Finland, Estonia, Sweden, Norway or Belgium from
    /// a line that joins two streets, or two names of one street, with `/` or ` -
    /// `, as [two_streets] splits it: from the first half whose street
    /// OSM has nearby, then the second (`Tuottajantie / Yrittäjäntie
    /// 1`). If the other half names another street nearby, that street
    /// is `addr:street:corner`; if it names the same one, as Finland's
    /// bilingual towns do (`Vasavägen 1 - Vaasantie 1`), it is
    /// understood too. `None` if neither half is found, with `used`
    /// left empty.
    pub(super) fn lookup_two_streets<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        if !(in_nordic_country(atp) || in_country(atp, "BE")) {
            return None;
        }
        let (first, second) = two_streets(line)?;
        for (half, other) in [(first, second), (second, first)] {
            used.clear();
            let Ok(parts) = split_line(half) else {
                continue;
            };
            let Lookup::Found(mut tags) = self.lookup_parts(atp, parts, used) else {
                continue;
            };
            self.counts.two_streets.fetch_add(1, Ordering::Relaxed);
            let street = tags
                .iter()
                .find(|(k, _)| k == "addr:street")
                .map(|(_, v)| v.clone());
            let other_street = match split_street_address(other) {
                SplitAddress::Street { street, .. } => street,
                _ => other,
            };
            if let Ok(name) = self.find_street(atp, other_street) {
                if street.as_deref() != Some(name) {
                    self.counts
                        .two_streets_corner
                        .fetch_add(1, Ordering::Relaxed);
                    tags.push(("addr:street:corner".to_string(), name.to_string()));
                    tags.sort();
                    used.push(other_street);
                } else {
                    used.push(other);
                }
            }
            return Some(Lookup::Found(tags));
        }
        used.clear();
        None
    }

    /// The street of a line in Finland, Estonia, Sweden or Norway
    /// without a house number, as [nordic_street_without_number] finds
    /// it (`Aittatie`, `Rakvere mnt`, `Hemnevegen`), if OSM has the street nearby. The tags have no
    /// `addr:housenumber`. `None` otherwise, with `used` left empty.
    pub(super) fn lookup_nordic_no_number<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        if !in_nordic_country(atp) {
            return None;
        }
        let street = nordic_street_without_number(line)?;
        let name = self.find_street(atp, street).ok()?;
        used.push(street);
        self.counts.nordic_no_number.fetch_add(1, Ordering::Relaxed);
        Some(Lookup::Found(vec![(
            "addr:street".to_string(),
            name.to_string(),
        )]))
    }

    /// The OSM name of the one street near `atp` in Iceland that
    /// `street` names in the dative case, as many Icelandic addresses
    /// do: `Kringlan` for `Kringlunni`, `Bjarkargata` for `Bjarkargötu`,
    /// `Sævarhöfði` for `Saevarhofda`; see [icelandic_dative]. First
    /// among the roads, then among OSM's addresses. See "Iceland" in
    /// `docs/notes/2026-12-11-address-formats.md`.
    pub(super) fn find_icelandic(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if !in_iceland(atp) {
            return Err(Lookup::NoStreet);
        }
        let cell = CellID(atp.s2_cell_id);
        let same = |name: &str| icelandic_dative(street, name);
        for (table, addresses) in [
            (self.table.as_ref(), self.addr_streets.as_ref()),
            (self.addr_streets.as_ref(), None),
        ] {
            let Some(table) = table else { continue };
            match Self::find_in(table, cell, same, addresses) {
                Err(Lookup::NoStreet) => {}
                found => {
                    if found.is_ok() {
                        self.counts.icelandic_dative.fetch_add(1, Ordering::Relaxed);
                    }
                    return found;
                }
            }
        }
        Err(Lookup::NoStreet)
    }

    /// The OSM name of the one street near `atp` in Sweden or Norway
    /// that `street` spells another way, by [same_scandinavian_street]:
    /// `Industriveien` for `Industrivegen`, `Torvgata` for `Torvgaten`,
    /// `Aslak Bolts gate` for `Aslak Boltsgt.`, `Kjøpmannsgata` for
    /// `Kjoepmannsgata`. First among the roads, then among OSM's
    /// addresses. If several streets nearby fit, as `Industriveien`
    /// and `Industrivegen` may, none is taken.
    pub(super) fn find_scandinavian_street(
        &self,
        atp: &Place,
        street: &str,
    ) -> Result<&'a str, Lookup> {
        if scandinavian_street_key(street, true).is_none() {
            return Err(Lookup::NoStreet);
        }
        let cell = CellID(atp.s2_cell_id);
        let same = |name: &str| same_scandinavian_street(street, name);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => {
                    self.counts
                        .scandinavian_spelling
                        .fetch_add(1, Ordering::Relaxed);
                    return Ok(name);
                }
                Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                Err(_) => {}
            }
        }
        result
    }

    /// The OSM name of the one street near `atp` in Denmark that
    /// `street` spells another way, by [same_danish_street]:
    /// `Østergade` for `Oestergade`, `Faaborgvej` for `Fåborgvej`,
    /// `Frederikssundsvej` for `Frederikssundvej`, `Nørre Viumvej` for
    /// `Nr. Viumvej`. First among the roads, then among OSM's
    /// addresses. If several streets nearby fit, none is taken.
    pub(super) fn find_danish_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if danish_street_keys(street, true).is_empty() {
            return Err(Lookup::NoStreet);
        }
        let cell = CellID(atp.s2_cell_id);
        let same = |name: &str| same_danish_street(street, name);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => {
                    self.counts.danish_spelling.fetch_add(1, Ordering::Relaxed);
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
    use crate::pipeline::conflate::address::tests::{place, table};

    #[test]
    fn test_finland_estonia() {
        let dir = tempfile::tempdir().unwrap();
        // Helsinki and Tallinn.
        let (lat, lng) = (60.17, 24.94);
        let (elat, elng) = (59.44, 24.75);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Pengerkatu", "Pengerkatu"),
                    (lat, lng, "Asematie", "Asematie"),
                    (lat, lng, "Utintie", "Utintie"),
                    (lat, lng, "Lennostontie", "Lennostontie"),
                    (lat, lng, "Aittatie", "Aittatie"),
                    (lat, lng, "Vaasantie", "Vaasantie"),
                    (elat, elng, "Pikk", "Pikk"),
                    (elat, elng, "Rakvere mnt", "Rakvere mnt"),
                ],
            )),
            None,
        );
        let address = |lat, lng, country: &str, line: &str| {
            streets
                .address(
                    &place(
                        lat,
                        lng,
                        &[("addr:country", country), ("addr:street_address", line)],
                    ),
                    None::<std::iter::Empty<_>>,
                )
                .map(|a| {
                    let unparsed: Vec<String> = a.unparsed.into_iter().map(|u| u.text).collect();
                    (a.tags, unparsed)
                })
        };
        let found = |found: &[(&str, &str)]| {
            Some((
                found
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect::<Vec<_>>(),
                Vec::<String>::new(),
            ))
        };
        assert_eq!(
            address(lat, lng, "FI", "Pengerkatu 11 A 2"),
            found(&[
                ("addr:housenumber", "11"),
                ("addr:street", "Pengerkatu"),
                ("addr:unit", "A 2"),
            ])
        );
        assert_eq!(
            address(lat, lng, "FI", "Asematie 6 as 4"),
            found(&[
                ("addr:housenumber", "6"),
                ("addr:street", "Asematie"),
                ("addr:unit", "as 4"),
            ])
        );
        // Not outside Finland.
        assert_eq!(address(lat, lng, "SE", "Pengerkatu 11 A 2"), None);
        assert_eq!(
            address(lat, lng, "FI", "Utintie 88 / Lennostontie 2"),
            Some((
                vec![
                    ("addr:housenumber".to_string(), "88".to_string()),
                    ("addr:street".to_string(), "Utintie".to_string()),
                    ("addr:street:corner".to_string(), "Lennostontie".to_string()),
                ],
                vec!["2".to_string()],
            ))
        );
        assert_eq!(
            address(lat, lng, "FI", "Tuottajantie / Utintie 1"),
            Some((
                vec![
                    ("addr:housenumber".to_string(), "1".to_string()),
                    ("addr:street".to_string(), "Utintie".to_string()),
                ],
                vec!["Tuottajantie".to_string()],
            ))
        );
        // The Swedish name of the street, which isn't in this table,
        // then the Finnish one.
        assert_eq!(
            address(lat, lng, "FI", "Vasavägen 1 - Vaasantie 1"),
            Some((
                vec![
                    ("addr:housenumber".to_string(), "1".to_string()),
                    ("addr:street".to_string(), "Vaasantie".to_string()),
                ],
                vec!["Vasavägen 1".to_string()],
            ))
        );
        assert_eq!(
            address(lat, lng, "FI", "Aittatie"),
            found(&[("addr:street", "Aittatie")])
        );
        assert_eq!(address(lat, lng, "FI", "Asematunneli"), None);
        assert_eq!(
            address(lat, lng, "FI", "Pengerkatu 5 -"),
            found(&[("addr:housenumber", "5"), ("addr:street", "Pengerkatu")])
        );
        assert_eq!(
            address(elat, elng, "EE", "Pikk tn 18a, Kesklinna linnaosa"),
            Some((
                vec![
                    ("addr:housenumber".to_string(), "18a".to_string()),
                    ("addr:street".to_string(), "Pikk".to_string()),
                ],
                vec!["Kesklinna linnaosa".to_string()],
            ))
        );
        assert_eq!(
            address(elat, elng, "EE", "PIKK TANAV 3"),
            found(&[("addr:housenumber", "3"), ("addr:street", "Pikk")])
        );
        assert_eq!(
            address(elat, elng, "EE", "Rakvere mnt."),
            found(&[("addr:street", "Rakvere mnt")])
        );
        // Not outside Estonia.
        assert_eq!(address(elat, elng, "LV", "Pikk tn 18a"), None);
        assert_eq!(streets.counts.finnish_apartment.load(Ordering::Relaxed), 2);
        assert_eq!(streets.counts.two_streets.load(Ordering::Relaxed), 3);
        assert_eq!(streets.counts.two_streets_corner.load(Ordering::Relaxed), 1);
        assert_eq!(streets.counts.nordic_no_number.load(Ordering::Relaxed), 2);
        assert_eq!(streets.counts.estonian_untyped.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn test_sweden_norway() {
        let dir = tempfile::tempdir().unwrap();
        // Oslo and Stockholm.
        let (lat, lng) = (59.91, 10.75);
        let (slat, slng) = (59.33, 18.07);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Industriveien", "Industriveien"),
                    (lat, lng, "Torvgata", "Torvgata"),
                    (lat, lng, "Aslak Bolts gate", "Aslak Bolts gate"),
                    (lat, lng, "Kjøpmannsgata", "Kjøpmannsgata"),
                    (lat, lng, "Hemnevegen", "Hemnevegen"),
                    (lat, lng, "Ringveien", "Ringveien"),
                    (lat, lng, "Ringvegen", "Ringvegen"),
                    (slat, slng, "Göteborgsvägen", "Göteborgsvägen"),
                    (slat, slng, "Hässleholmsvägen", "Hässleholmsvägen"),
                    (slat, slng, "Hjulhamnsgatan", "Hjulhamnsgatan"),
                    (slat, slng, "Horsensgatan", "Horsensgatan"),
                    (slat, slng, "Dalvägen", "Dalvägen"),
                    (slat, slng, "Solbergatan", "Solbergatan"),
                ],
            )),
            None,
        );
        let address = |lat, lng, country: &str, line: &str| {
            streets
                .address(
                    &place(
                        lat,
                        lng,
                        &[("addr:country", country), ("addr:street_address", line)],
                    ),
                    None::<std::iter::Empty<_>>,
                )
                .map(|a| {
                    let unparsed: Vec<String> = a.unparsed.into_iter().map(|u| u.text).collect();
                    (a.tags, unparsed)
                })
        };
        let found = |found: &[(&str, &str)]| {
            Some((
                found
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect::<Vec<_>>(),
                Vec::<String>::new(),
            ))
        };
        let street = |street: &str, number: &str| {
            found(&[("addr:housenumber", number), ("addr:street", street)])
        };
        assert_eq!(
            address(lat, lng, "NO", "Industrivegen 11"),
            street("Industriveien", "11")
        );
        assert_eq!(
            address(lat, lng, "NO", "Industriv. 11"),
            street("Industriveien", "11")
        );
        assert_eq!(
            address(lat, lng, "NO", "Torvgaten 3"),
            street("Torvgata", "3")
        );
        assert_eq!(
            address(lat, lng, "NO", "Aslak Boltsgt. 41"),
            street("Aslak Bolts gate", "41")
        );
        assert_eq!(
            address(lat, lng, "NO", "Kjoepmannsgata 73"),
            street("Kjøpmannsgata", "73")
        );
        assert_eq!(
            address(lat, lng, "NO", "Hemnevegen"),
            found(&[("addr:street", "Hemnevegen")])
        );
        // Both `Ringveien` and `Ringvegen` are nearby.
        assert_eq!(address(lat, lng, "NO", "Ringvei 2"), None);
        // Not outside Sweden and Norway.
        assert_eq!(address(lat, lng, "DK", "Industrivegen 11"), None);
        assert_eq!(
            address(slat, slng, "SE", "Göteborgsv. 5"),
            street("Göteborgsvägen", "5")
        );
        assert_eq!(
            address(slat, slng, "SE", "Hässleholmvägen 2"),
            street("Hässleholmsvägen", "2")
        );
        assert_eq!(
            address(slat, slng, "SE", "Hjulhamnsg.6"),
            street("Hjulhamnsgatan", "6")
        );
        assert_eq!(
            address(slat, slng, "SE", "Horsensgatan, 654 65 Karlstad"),
            Some((
                vec![
                    ("addr:postcode".to_string(), "654 65".to_string()),
                    ("addr:street".to_string(), "Horsensgatan".to_string()),
                ],
                vec!["Karlstad".to_string()],
            ))
        );
        assert_eq!(
            address(slat, slng, "SE", "Evenemangsgatan 17 / Dalvägen 22"),
            Some((
                vec![
                    ("addr:housenumber".to_string(), "22".to_string()),
                    ("addr:street".to_string(), "Dalvägen".to_string()),
                ],
                vec!["Evenemangsgatan 17".to_string()],
            ))
        );
        // A bare `g` is no shortening of `gatan`.
        assert_eq!(address(slat, slng, "SE", "Solberg 5"), None);
        assert_eq!(
            streets.counts.scandinavian_spelling.load(Ordering::Relaxed),
            7
        );
    }

    #[test]
    fn test_denmark() {
        let dir = tempfile::tempdir().unwrap();
        // Aarhus.
        let (lat, lng) = (56.15, 10.2);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Østergade", "Østergade"),
                    (lat, lng, "Faaborgvej", "Faaborgvej"),
                    (lat, lng, "Frederikssundsvej", "Frederikssundsvej"),
                    (lat, lng, "Nørre Viumvej", "Nørre Viumvej"),
                    (lat, lng, "Gammel Køge Landevej", "Gammel Køge Landevej"),
                    (lat, lng, "Kingosgade", "Kingosgade"),
                    (lat, lng, "Algade", "Algade"),
                    (lat, lng, "Bredgade", "Bredgade"),
                    (lat, lng, "Mindet", "Mindet"),
                    (lat, lng, "Skolevej", "Skolevej"),
                    (lat, lng, "Skolevejen", "Skolevejen"),
                ],
            )),
            None,
        );
        let address = |country: &str, line: &str| {
            streets
                .address(
                    &place(
                        lat,
                        lng,
                        &[("addr:country", country), ("addr:street_address", line)],
                    ),
                    None::<std::iter::Empty<_>>,
                )
                .map(|a| {
                    let unparsed: Vec<String> = a.unparsed.into_iter().map(|u| u.text).collect();
                    (a.tags, unparsed)
                })
        };
        let found = |found: &[(&str, &str)]| {
            Some((
                found
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect::<Vec<_>>(),
                Vec::<String>::new(),
            ))
        };
        let street = |street: &str, number: &str| {
            found(&[("addr:housenumber", number), ("addr:street", street)])
        };
        let floor = |street: &str, number: &str, floor: &str| {
            found(&[
                ("addr:floor", floor),
                ("addr:housenumber", number),
                ("addr:street", street),
            ])
        };
        assert_eq!(address("DK", "Oestergade 4"), street("Østergade", "4"));
        assert_eq!(address("DK", "Fåborgvej 108"), street("Faaborgvej", "108"));
        assert_eq!(
            address("DK", "Frederikssundvej 52"),
            street("Frederikssundsvej", "52")
        );
        assert_eq!(
            address("DK", "Nr. Viumvej 1A"),
            street("Nørre Viumvej", "1A")
        );
        assert_eq!(
            address("DK", "Gl. Køgelandevej 9"),
            street("Gammel Køge Landevej", "9")
        );
        // Two streets nearby fit.
        assert_eq!(address("DK", "Skolesvej 3"), None);
        // Floors and sides.
        assert_eq!(
            address("DK", "Kingosgade 17 st tv"),
            floor("Kingosgade", "17", "0")
        );
        assert_eq!(
            address("DK", "Algade 6, st. tv."),
            floor("Algade", "6", "0")
        );
        assert_eq!(
            address("DK", "Kingosgade 17st. tv"),
            floor("Kingosgade", "17", "0")
        );
        assert_eq!(
            address("DK", "Bredgade 25, 1. sal"),
            floor("Bredgade", "25", "1")
        );
        // The postal district after the postcode.
        assert_eq!(
            address("DK", "Mindet 6, 8000 Aarhus C"),
            found(&[
                ("addr:housenumber", "6"),
                ("addr:postcode", "8000"),
                ("addr:street", "Mindet"),
            ])
        );
        // Not outside Denmark.
        assert_eq!(address("NO", "Oestergade 4"), None);
    }

    #[test]
    fn test_iceland() {
        let dir = tempfile::tempdir().unwrap();
        // Reykjavík.
        let (lat, lng) = (64.13, -21.89);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Kringlan", "Kringlan"),
                    (lat, lng, "Bjarkargata", "Bjarkargata"),
                    (lat, lng, "Sævarhöfði", "Sævarhöfði"),
                    (lat, lng, "Hallgrímstorg", "Hallgrímstorg"),
                ],
            )),
            None,
        );
        let address = |country: &str, line: &str| {
            streets
                .address(
                    &place(lat, lng, &[("addr:country", country), ("addr:full", line)]),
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
        assert_eq!(address("IS", "Kringlunni 4-12"), found("Kringlan", "4-12"));
        assert_eq!(address("IS", "Bjarkargötu 4"), found("Bjarkargata", "4"));
        assert_eq!(address("IS", "Saevarhofda 2"), found("Sævarhöfði", "2"));
        // `insta_volt_gb` gives `GB` for its places in Iceland.
        assert_eq!(
            address("GB", "Hallgrímstorg 1, Reykjavík, 101"),
            Some(vec![
                ("addr:housenumber".to_string(), "1".to_string()),
                ("addr:postcode".to_string(), "101".to_string()),
                ("addr:street".to_string(), "Hallgrímstorg".to_string()),
            ])
        );
        assert!(address("IS", "Kringlunni 4-12, 103 Reykjavík").is_some());
        assert_eq!(streets.counts.icelandic_dative.load(Ordering::Relaxed), 4);
    }
}
