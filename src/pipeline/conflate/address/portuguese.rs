//! Address lookups for Brazil and Portugal, as methods of [Streets];
//! see [super] for how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The OSM name of the one street near `atp` in Brazil or Portugal
    /// that `name` is, as the `addr:street` of a single OSM address in
    /// the single-address-street index, as [PortugueseName] compares
    /// names, but not with another type or a shortened name. For
    /// [Self::find_portuguese_name], after the roads and the streets of
    /// several addresses, and before its guesses.
    /// Single addresses give many things as their street, so both
    /// names need a street type and the same one: `Almancil`, a town,
    /// is no street, and `Estrada Nacional`, without its number, is no
    /// `Estrada Nacional 125`. And since single addresses spell
    /// streets in many ways, a name that several of them fit is no
    /// answer ([brawer/osmdiffs#1400](https://github.com/brawer/osmdiffs/issues/1400)).
    pub(super) fn find_single_address_street(
        &self,
        atp: &Place,
        name: &PortugueseName,
    ) -> Result<&'a str, Lookup> {
        let Some(table) = &self.single_addr_streets else {
            return Err(Lookup::NoStreet);
        };
        if !name.has_type() || name.is_unnumbered_road() {
            return Err(Lookup::NoStreet);
        }
        let cell = CellID(atp.s2_cell_id);
        let key = name.key();
        let one = |_: &str, _: &str| false;
        let fits: [&dyn Fn(&PortugueseName) -> bool; 3] = [
            &|osm| name.same_particles(osm),
            &|osm| name.same(&key, osm),
            &|osm| name.alike(osm),
        ];
        for fit in fits {
            let same =
                |osm: &str| PortugueseName::new(osm).is_some_and(|osm| osm.has_type() && fit(&osm));
            match Self::find_in_by(table, cell, same, one, None) {
                Ok(found) => {
                    self.counts
                        .single_addr_street
                        .fetch_add(1, Ordering::Relaxed);
                    return Ok(found);
                }
                Err(Lookup::NoStreet) => {}
                Err(_) => break,
            }
        }
        Err(Lookup::NoStreet)
    }

    /// The OSM name of the one street near `atp` in Brazil or Portugal
    /// that `street` names in another way, as [PortugueseName] compares
    /// them: without prepositions (`R IGREJA` for `Rua da Igreja`),
    /// without a title or in an old spelling (`Regis Bitencourt`), or,
    /// in Brazil, with its type twice (`Rua R BELO HORIZONTE`). First
    /// among the roads, then among OSM's addresses. See "Brazil and
    /// Portugal" in `docs/notes/2026-12-11-address-formats.md`.
    pub(super) fn find_portuguese(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        let brazil = in_country(atp, "BR");
        if !brazil && !in_country(atp, "PT") {
            return Err(Lookup::NoStreet);
        }
        let written = PortugueseName::new(street).filter(PortugueseName::has_type);
        let repeated = PortugueseName::with_repeated_type(street).filter(|_| brazil);
        for name in [written, repeated].into_iter().flatten() {
            match self.find_portuguese_name(atp, &name) {
                Err(Lookup::NoStreet) => {}
                found => {
                    if found.is_ok() {
                        self.counts.portuguese.fetch_add(1, Ordering::Relaxed);
                    }
                    return found;
                }
            }
        }
        Err(Lookup::NoStreet)
    }

    /// The one street near `atp` that `name` is: first with the same
    /// prepositions, then without them, then also but for titles and
    /// spelling.
    pub(super) fn find_portuguese_name(
        &self,
        atp: &Place,
        name: &PortugueseName,
    ) -> Result<&'a str, Lookup> {
        let cell = CellID(atp.s2_cell_id);
        let key = name.key();
        // Of the streets that fit, `Rua Amazonas` and `Avenida
        // Amazonas` are two, for a `name` without a type.
        let one = |a: &str, b: &str| match (PortugueseName::new(a), PortugueseName::new(b)) {
            (Some(a), Some(b)) => a.has_type() && a.alike(&b),
            _ => false,
        };
        // The last two only if no other street nearby fits, as `one`
        // makes sure: `Rua Agenor Caldas` for `Avenida Agenor Caldas`,
        // `AV ALCEBIADES SABINO` for `Avenida Alcebíades Sabino dos
        // Santos` ([brawer/osmdiffs#1400](https://github.com/brawer/osmdiffs/issues/1400)).
        let fits: [&dyn Fn(&PortugueseName) -> bool; 5] = [
            &|osm| name.same_particles(osm),
            &|osm| name.same(&key, osm),
            &|osm| name.alike(osm),
            &|osm| name.other_type(osm),
            &|osm| name.shortened(osm),
        ];
        // For each way, the roads and then the streets of OSM's
        // addresses. Before the last two ways, which only guess, the
        // streets of single addresses, and in those two, a name that
        // several streets fit is no answer.
        let tables = [self.table.as_ref(), self.addr_streets.as_ref()];
        for (i, fit) in fits.into_iter().enumerate() {
            if i == 3
                && let Ok(found) = self.find_single_address_street(atp, name)
            {
                return Ok(found);
            }
            let same = |osm: &str| PortugueseName::new(osm).is_some_and(|osm| fit(&osm));
            for table in tables.into_iter().flatten() {
                match Self::find_in_by(table, cell, same, one, self.addr_streets.as_ref()) {
                    Err(Lookup::NoStreet) => {}
                    Err(Lookup::Ambiguous) if i >= 3 => {}
                    found => {
                        let counter = match i {
                            3 => Some(&self.counts.portuguese_other_type),
                            4 => Some(&self.counts.portuguese_shortened),
                            _ => None,
                        };
                        if found.is_ok()
                            && let Some(counter) = counter
                        {
                            counter.fetch_add(1, Ordering::Relaxed);
                        }
                        return found;
                    }
                }
            }
        }
        Err(Lookup::NoStreet)
    }

    /// For a line in Brazil or Portugal whose house number in `tags`
    /// may end the street's name instead, as in `Rua de Infantaria 16,
    /// 106`: the OSM street with the number (`Rua de Infantaria 16`),
    /// the number after it as written (`106`), and the part of `line`
    /// from the street's start to that number. `None` if no number
    /// follows, or no street nearby has that name.
    pub(super) fn street_with_number<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        tags: &[(String, String)],
        used: &[&'p str],
    ) -> Option<(&'a str, &'p str, &'p str)> {
        let (_, value) = tags.iter().find(|(k, _)| k == "addr:housenumber")?;
        let written = *used.iter().find(|u| **u == value.as_str())?;
        let (number, after) = number_after_street_number(line, written)?;
        let base = line.as_ptr() as usize;
        let at = written.as_ptr() as usize - base;
        // The street, right before the number.
        let street = used.iter().find(|u| {
            let end = (u.as_ptr() as usize).wrapping_sub(base) + u.len();
            end <= at
                && line
                    .get(end..at)
                    .is_some_and(|gap| gap.chars().all(|c| c.is_whitespace() || c == ','))
        })?;
        let start = street.as_ptr() as usize - base;
        let with_number = &line[start..at + written.len()];
        let name = self
            .find_street(atp, with_number)
            .ok()
            .filter(|name| name.ends_with(|c: char| c.is_ascii_digit()))?;
        let end = after.as_ptr() as usize - base + after.len();
        Some((name, number, &line[start..end]))
    }

    /// The address of `atp` in Brazil or Portugal from a line that the
    /// general rules don't split, or split into no street that OSM has,
    /// as [split_portuguese] splits it: with text after the number, or
    /// without a number. In Brazil, the street may lack its type
    /// (`MARIZA DE SOUZA MENDES 31`), if there is a house number and
    /// just one street of that name nearby. `None` if no street is
    /// found, with `used` left empty.
    pub(super) fn lookup_portuguese_rest<'p>(
        &self,
        atp: &Place,
        line: Option<&'p str>,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let line = line?;
        let brazil = in_country(atp, "BR");
        if !brazil && !in_country(atp, "PT") {
            return None;
        }
        // `EN 18, 19, COXERRO`, `ESTRADA NACIONAL 124, N 77`: a road by
        // its number, as OSM Portugal has it in `ref` (`EN 18`).
        if !brazil
            && let Some((road, osm_ref, number)) = portuguese_numbered_road(line)
            && let Ok(street) = self
                .find_street(atp, &osm_ref)
                .or_else(|_| self.find_street(atp, road))
        {
            self.counts.portuguese_road.fetch_add(1, Ordering::Relaxed);
            used.extend([road, number]);
            return Some(Lookup::Found(vec![
                ("addr:housenumber".to_string(), osm_housenumber(atp, number)),
                ("addr:street".to_string(), street.to_string()),
            ]));
        }
        if let Some(found) = self.lookup_portuguese_line(atp, line, brazil, used) {
            return Some(found);
        }
        // `MAR SHOPPING MATOSINHOS, AV DR OSCAR LOPES LOJA 1034`, `Galp
        // Av. da Índia, 12`: a shop, mall or petrol station before the
        // street, in Portugal. The text before stays unparsed.
        if brazil {
            return None;
        }
        for rest in later_streets(line) {
            if let Some(found) = self.lookup_portuguese_line(atp, rest, false, used) {
                self.counts
                    .portuguese_after_name
                    .fetch_add(1, Ordering::Relaxed);
                return Some(found);
            }
        }
        None
    }

    /// The address of `atp` from `line` as [split_portuguese] splits
    /// it, for [Self::lookup_portuguese_rest]. Without a street type,
    /// only in Brazil. `None` if no street is found, with `used` left
    /// empty.
    pub(super) fn lookup_portuguese_line<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        brazil: bool,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        // `JULIA KUBITSCHEK S/N`
        let no_number = split_no_number(line).map(|n| n.street);
        let split = match no_number {
            Some(street) => PortugueseLine {
                street,
                housenumber: None,
            },
            None => split_portuguese(line)?,
        };
        let name = PortugueseName::new(split.street)?;
        let street = if name.has_type() {
            self.find_street(atp, split.street).ok()?
        } else {
            if !brazil || (split.housenumber.is_none() && no_number.is_none()) {
                return None;
            }
            let street = self.find_portuguese_name(atp, &name).ok()?;
            self.counts
                .portuguese_untyped
                .fetch_add(1, Ordering::Relaxed);
            street
        };
        self.counts.portuguese_rest.fetch_add(1, Ordering::Relaxed);
        used.push(split.street);
        let mut tags = Vec::new();
        if let Some(housenumber) = split.housenumber {
            used.push(housenumber);
            tags.push((
                "addr:housenumber".to_string(),
                osm_housenumber(atp, housenumber),
            ));
        }
        tags.push(("addr:street".to_string(), street.to_string()));
        if no_number.is_some() {
            tags.push(("nohousenumber".to_string(), "yes".to_string()));
        }
        Some(Lookup::Found(tags))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table_at, tags};

    #[test]
    fn test_portuguese() {
        let dir = tempfile::tempdir().unwrap();
        // Lisbon, São Paulo, and Madrid, where the rules don't apply.
        let (lat, lng) = (38.72, -9.14);
        let (blat, blng) = (-23.55, -46.64);
        let (mlat, mlng) = (40.42, -3.70);
        let row = |lat, lng, name| (lat, lng, name, name);
        let streets = Streets::new(
            Some(table_at(
                dir.path(),
                "streets.table",
                &[
                    row(lat, lng, "Rua da Igreja"),
                    row(lat, lng, "Travessa da Igreja"),
                    row(lat, lng, "Largo de Nossa Senhora da Graça"),
                    row(lat, lng, "Rua Capitão Afonso Pala"),
                    row(lat, lng, "Estrada Regional 222"),
                    row(lat, lng, "Rua de Infantaria"),
                    row(lat, lng, "Rua de Infantaria 16"),
                    (lat, lng, "Estrada de Cuba", "EN 18"),
                    row(lat, lng, "Avenida da Índia"),
                    row(lat, lng, "Avenida Mário Brito"),
                    (lat, lng, "Avenida Mário Brito", "EN 107"),
                    row(blat, blng, "Avenida Nossa Senhora Penha"),
                    row(blat, blng, "Avenida Nossa Senhora da Penha"),
                    row(blat, blng, "Avenida Régis Bittencourt"),
                    row(blat, blng, "Rua Belo Horizonte"),
                    row(blat, blng, "Avenida Mariza de Souza Mendes"),
                    row(blat, blng, "Rua Amazonas"),
                    row(blat, blng, "Avenida Amazonas"),
                    row(blat, blng, "Avenida Presidente Kennedy"),
                    row(blat, blng, "Rua Francisco Sá"),
                    row(blat, blng, "Rua Joaquim Murtinho"),
                    row(blat, blng, "Rua Lindolfo Collor"),
                    row(blat, blng, "Avenida Alcebíades Sabino"),
                    row(lat, lng, "Rua dos Lagoeiros"),
                    row(mlat, mlng, "Rua da Igreja"),
                ],
            )),
            None,
        )
        // Streets that only one OSM address names, which a road wins
        // over: `Rua Igreja` is `Rua da Igreja`, written so at one
        // address.
        .with_single_addr_streets(Some(table_at(
            dir.path(),
            "single-addr-streets.table",
            &[
                row(lat, lng, "Rua Igreja"),
                row(blat, blng, "Avenida Assunção"),
                row(mlat, mlng, "Rua Assunção"),
            ],
        )));
        let lookup =
            |lat, lng, line| streets.lookup(&place(lat, lng, &[("addr:street_address", line)]));
        let found = |street: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:street", street)])
        };
        for (line, street, number) in [
            ("R IGREJA, 5", "Rua da Igreja", "5"),
            (
                "LG N SRA GRAÇA, 12",
                "Largo de Nossa Senhora da Graça",
                "12",
            ),
            ("Rua da Igreja nº65", "Rua da Igreja", "65"),
            (
                "ESTR REGIONAL 222, 151, JUNTA FREGUESIA",
                "Estrada Regional 222",
                "151",
            ),
            (
                "EN 18, 22, BOMBAS COMBUSTIVEL GAVIÃOZINHO, GAVIÃOZINHO",
                "Estrada de Cuba",
                "22",
            ),
            ("ESTRADA NACIONAL 18, N 77", "Estrada de Cuba", "77"),
            ("Galp Av. da Índia, 12", "Avenida da Índia", "12"),
            ("MAR SHOPPING, AV DA INDIA 12", "Avenida da Índia", "12"),
            (
                "Av Mario Brito Nr 5546, Estrada Nac 107 Km 8.1",
                "Avenida Mário Brito",
                "5546",
            ),
        ] {
            assert_eq!(lookup(lat, lng, line), found(street, number), "{line}");
        }
        // Through `address`, which also reads what follows the number.
        let address = |lat, lng, line| {
            let a = streets
                .address(
                    &place(lat, lng, &[("addr:street_address", line)]),
                    None::<std::iter::Empty<_>>,
                )
                .expect("found");
            let mut tags: Vec<(String, String)> = a
                .tags
                .into_iter()
                .filter(|(k, _)| k != "addr:city")
                .collect();
            tags.sort();
            let unparsed: Vec<String> = a.unparsed.into_iter().map(|u| u.text).collect();
            (tags, unparsed)
        };
        let owned = |t: &[(&str, &str)]| -> Vec<(String, String)> {
            t.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        let none: Vec<String> = Vec::new();
        assert_eq!(
            address(lat, lng, "Rua de Infantaria 16, 106"),
            (
                owned(&[
                    ("addr:housenumber", "106"),
                    ("addr:street", "Rua de Infantaria 16")
                ]),
                none.clone()
            )
        );
        assert_eq!(
            address(lat, lng, "Rua da Igreja 5 e 7"),
            (
                owned(&[
                    ("addr:housenumber", "5;7"),
                    ("addr:street", "Rua da Igreja")
                ]),
                none.clone()
            )
        );
        // `PAV` is a floor in Brazil, but not in Portugal.
        assert_eq!(
            address(blat, blng, "Avenida Presidente Kennedy, 30, 2 PAV"),
            (
                owned(&[
                    ("addr:floor", "2"),
                    ("addr:housenumber", "30"),
                    ("addr:street", "Avenida Presidente Kennedy")
                ]),
                none.clone()
            )
        );
        assert_eq!(
            address(lat, lng, "Rua da Igreja, 5, 2 PAV"),
            (
                owned(&[("addr:housenumber", "5"), ("addr:street", "Rua da Igreja")]),
                vec!["2 PAV".to_string()]
            )
        );
        // Two numbers after a comma, several shops, and a block and
        // plot ([brawer/osmdiffs#1400](https://github.com/brawer/osmdiffs/issues/1400)).
        assert_eq!(
            address(blat, blng, "Rua Francisco Sá, 211, 215"),
            (
                owned(&[
                    ("addr:housenumber", "211;215"),
                    ("addr:street", "Rua Francisco Sá")
                ]),
                none.clone()
            )
        );
        assert_eq!(
            address(blat, blng, "Rua Lindolfo Collor, 144, LOJA 02 04"),
            (
                owned(&[
                    ("addr:housenumber", "144"),
                    ("addr:street", "Rua Lindolfo Collor"),
                    ("addr:unit", "Loja 02;Loja 04")
                ]),
                none.clone()
            )
        );
        assert_eq!(
            address(blat, blng, "R.JOAQUIM MURTINHO, 238 LJS 01 02 03 E 04"),
            (
                owned(&[
                    ("addr:housenumber", "238"),
                    ("addr:street", "Rua Joaquim Murtinho"),
                    ("addr:unit", "Loja 01;Loja 02;Loja 03;Loja 04")
                ]),
                none.clone()
            )
        );
        assert_eq!(
            address(blat, blng, "AVENIDA ALCEBIADES SABINO, 12 QD 15 LT 9"),
            (
                owned(&[
                    ("addr:block", "15"),
                    ("addr:housenumber", "12"),
                    ("addr:plot", "9"),
                    ("addr:street", "Avenida Alcebíades Sabino")
                ]),
                none.clone()
            )
        );
        assert_eq!(
            address(lat, lng, "Rua dos Lagoeiros, Lote 10"),
            (
                owned(&[("addr:plot", "10"), ("addr:street", "Rua dos Lagoeiros")]),
                none.clone()
            )
        );
        assert_eq!(
            lookup(lat, lng, "Rua Capitão Afonso Pala"),
            tags(&[("addr:street", "Rua Capitão Afonso Pala")])
        );
        // Without its type only in Brazil.
        assert_eq!(lookup(lat, lng, "CAPITÃO AFONSO PALA 3"), Lookup::NoStreet);
        for (line, street, number) in [
            (
                "AV N SENHORA DA PENHA, 356",
                "Avenida Nossa Senhora da Penha",
                "356",
            ),
            (
                "Av. Regis Bitencourt, 1.500",
                "Avenida Régis Bittencourt",
                "1500",
            ),
            ("Rua R BELO HORIZONTE, 7", "Rua Belo Horizonte", "7"),
            (
                "MARIZA DE SOUZA MENDES 31",
                "Avenida Mariza de Souza Mendes",
                "31",
            ),
            (
                "Avenida Presidente Kennedy, 3010 Campo da Aviacao",
                "Avenida Presidente Kennedy",
                "3010",
            ),
            ("RUA AMAZONAS, 668-CENTRO", "Rua Amazonas", "668"),
        ] {
            assert_eq!(lookup(blat, blng, line), found(street, number), "{line}");
        }
        assert_eq!(
            lookup(blat, blng, "BELO HORIZONTE S/N"),
            tags(&[
                ("addr:street", "Rua Belo Horizonte"),
                ("nohousenumber", "yes")
            ])
        );
        assert_eq!(
            lookup(blat, blng, "AV ASSUNCAO, 904"),
            found("Avenida Assunção", "904")
        );
        assert_eq!(streets.counts.single_addr_street.load(Ordering::Relaxed), 1);
        // Not outside Brazil and Portugal.
        assert_eq!(lookup(mlat, mlng, "Rua Assunção 3"), Lookup::NoStreet);
        // `Rua Amazonas` or `Avenida Amazonas`.
        assert_eq!(lookup(blat, blng, "AMAZONAS 336"), Lookup::NoStreet);
        // Not outside Brazil and Portugal.
        assert_eq!(lookup(mlat, mlng, "R IGREJA, 5"), Lookup::NoStreet);
        let c = &streets.counts;
        assert_eq!(c.portuguese_untyped.load(Ordering::Relaxed), 2);
        assert_eq!(c.portuguese_road.load(Ordering::Relaxed), 1);
        // `N107` finds the road with `ref=EN 107`.
        assert_eq!(
            lookup(lat, lng, "N107, Km 8.1"),
            tags(&[
                ("addr:milestone", "8.1"),
                ("addr:street", "Avenida Mário Brito"),
                ("addr:street:ref", "EN 107"),
            ])
        );
        assert_eq!(c.portuguese_after_name.load(Ordering::Relaxed), 1);
        assert_eq!(c.portuguese_street_number.load(Ordering::Relaxed), 1);
        assert_eq!(c.portuguese_several.load(Ordering::Relaxed), 2);
    }
}
