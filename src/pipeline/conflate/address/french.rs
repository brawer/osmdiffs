//! Address lookups for France, as methods of [Streets]; see [super] for
//! how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The address of `atp` in France from what the general rules
    /// don't split, or split into no street that OSM has: a house
    /// number and street after other text ([Self::lookup_french_inside]),
    /// two house numbers ([several_numbers]), or no house number at
    /// all ([Self::lookup_french_no_number]). `None` if none of these
    /// is found, with `used` left empty.
    pub(super) fn lookup_french_rest<'p>(
        &self,
        atp: &Place,
        line: Option<&'p str>,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let line = line?;
        if !is_france(atp) {
            return None;
        }
        if let Some(found) = self.lookup_french_inside(atp, Some(line), used) {
            return Some(found);
        }
        // `19 et 21 rue du Mont Valérien`
        if let Some((street, first, numbers, housenumber)) = several_numbers(line) {
            let lookup = self.lookup_parts(atp, Parts::Street(street, first), used);
            if let Lookup::Found(mut tags) = lookup {
                for (key, value) in tags.iter_mut() {
                    if key == "addr:housenumber" {
                        *value = housenumber.clone();
                    }
                }
                used.push(numbers);
                self.counts.french_several.fetch_add(1, Ordering::Relaxed);
                return Some(Lookup::Found(tags));
            }
            used.clear();
        }
        self.lookup_french_no_number(atp, line, used)
    }

    /// The street of a French `line` without a house number: a street
    /// with its type (`PLACE DE LA MAIRIE`), or without it (`de la
    /// resistance`, as Renault's dealers write them). The tags have no
    /// `addr:housenumber`. Lieux-dits without a number (`Le Bourg`)
    /// are left alone: as `addr:place`, they agreed with the matched
    /// OSM feature too rarely; see "France" in
    /// `docs/notes/2026-12-11-address-formats.md`.
    pub(super) fn lookup_french_no_number<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        if let Some(street) = street_without_number(line) {
            let name = self.find_street(atp, street).ok()?;
            used.push(street);
            self.counts.french_no_number.fetch_add(1, Ordering::Relaxed);
            return Some(Lookup::Found(vec![(
                "addr:street".to_string(),
                name.to_string(),
            )]));
        }
        let name = untyped_street(line)?;
        let street = self.find_untyped_french(atp, name).ok()?;
        used.push(name);
        self.counts.french_untyped.fetch_add(1, Ordering::Relaxed);
        Some(Lookup::Found(vec![(
            "addr:street".to_string(),
            street.to_string(),
        )]))
    }

    /// The one street near `atp` whose name, without its French street
    /// type, is `name`, both without articles and prepositions: `Rue de
    /// la Résistance` for `de la resistance`. [Lookup::Ambiguous] if
    /// `Rue de Verdun` and `Avenue de Verdun` both fit.
    pub(super) fn find_untyped_french(&self, atp: &Place, name: &str) -> Result<&'a str, Lookup> {
        let bare = bare_name(name);
        if bare.is_empty() {
            return Err(Lookup::NoStreet);
        }
        let wanted = street_key(&bare);
        let same = |candidate: &str| {
            without_street_type(candidate)
                .is_some_and(|rest| same_words(&wanted, &street_key(&bare_name(rest))))
        };
        let cell = CellID(atp.s2_cell_id);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => return Ok(name),
                Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                Err(_) => {}
            }
        }
        result
    }

    /// The address of `atp` in France from a house number and street
    /// after other text in `line`, as [number_and_street] finds them
    /// (`McDonald's 116 Boulevard Victor Bordier`), if the street is
    /// found; `None` otherwise, with `used` left empty.
    pub(super) fn lookup_french_inside<'p>(
        &self,
        atp: &Place,
        line: Option<&'p str>,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let (street, housenumber) = number_and_street(line?)?;
        if !is_france(atp) {
            return None;
        }
        let lookup = self.lookup_parts(atp, Parts::Street(street, housenumber), used);
        if matches!(lookup, Lookup::Found(_)) {
            self.counts.french_inside.fetch_add(1, Ordering::Relaxed);
            Some(lookup)
        } else {
            used.clear();
            None
        }
    }

    /// The OSM name of the one street near `atp` in France that
    /// `street` names once the articles and prepositions after the
    /// type are left out on both sides, as addresses leave them out or
    /// add them: `Boulevard de Magenta` for `Boulevard Magenta`, `Rue La
    /// Boétie` for `RUE DE LA BOETIE`; see [without_particles]. First
    /// among the roads, then among OSM's addresses.
    pub(super) fn find_without_particles(
        &self,
        atp: &Place,
        street: &str,
    ) -> Result<&'a str, Lookup> {
        if !is_france(atp) {
            return Err(Lookup::NoStreet);
        }
        let wanted = street_key(&without_particles(street).unwrap_or_else(|| street.to_string()));
        let same = |name: &str| {
            without_particles(name).is_some_and(|n| same_words(&wanted, &street_key(&n)))
                || same_words(&wanted, &Self::key(name))
        };
        let cell = CellID(atp.s2_cell_id);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => {
                    self.counts.french_particles.fetch_add(1, Ordering::Relaxed);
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
    use crate::pipeline::conflate::address::tests::{place, table_at, tags};

    #[test]
    fn test_french() {
        let dir = tempfile::tempdir().unwrap();
        // Paris; and Brussels, where the French rules don't apply.
        let (lat, lng) = (48.88, 2.35);
        let (blat, blng) = (50.85, 4.35);
        let row = |lat, lng, name| (lat, lng, name, name);
        let streets = Streets::new(
            Some(table_at(
                dir.path(),
                "streets.table",
                &[
                    row(lat, lng, "Boulevard de Magenta"),
                    row(lat, lng, "Rue La Boétie"),
                    row(lat, lng, "Rue Jean Mermoz"),
                    row(lat, lng, "Avenue du Maréchal Foch"),
                    row(lat, lng, "Boulevard Victor Bordier"),
                    row(lat, lng, "Rue du Faubourg Saint-Denis"),
                    row(lat, lng, "Rue de Lyon"),
                    row(lat, lng, "Rue Lyon"),
                    row(blat, blng, "Boulevard de Magenta"),
                ],
            )),
            Some(table_at(
                dir.path(),
                "neighbourhoods.table",
                &[row(lat, lng, "Trélidan"), row(lat, lng, "Le Haut Bois")],
            )),
        );
        let lookup =
            |lat, lng, line| streets.lookup(&place(lat, lng, &[("addr:street_address", line)]));
        let found = |street: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:street", street)])
        };
        let village = |place: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:place", place)])
        };
        assert_eq!(
            lookup(lat, lng, "12 Boulevard Magenta"),
            found("Boulevard de Magenta", "12")
        );
        assert_eq!(
            lookup(lat, lng, "124 RUE DE LA BOETIE"),
            found("Rue La Boétie", "124")
        );
        assert_eq!(
            lookup(
                lat,
                lng,
                "1 Rue Jean Mermoz - 92500 Rueil-Malmaison (Hauts-de-Seine)"
            ),
            found("Rue Jean Mermoz", "1")
        );
        assert_eq!(
            lookup(lat, lng, "52 B AVENUE DU MARECHAL FOCH"),
            found("Avenue du Maréchal Foch", "52 bis")
        );
        assert_eq!(
            lookup(lat, lng, "McDonald's 116 Boulevard Victor Bordier"),
            found("Boulevard Victor Bordier", "116")
        );
        assert_eq!(
            lookup(lat, lng, "141 RUE DU FBG SAINT DENIS"),
            found("Rue du Faubourg Saint-Denis", "141")
        );
        assert_eq!(
            lookup(lat, lng, "50 Lieu-dit Trélidan"),
            village("Trélidan", "50")
        );
        assert_eq!(
            lookup(lat, lng, "3 LE HAUT BOIS"),
            village("Le Haut Bois", "3")
        );
        assert_eq!(
            lookup(lat, lng, "632. AVENUE DU MARECHAL FOCH"),
            found("Avenue du Maréchal Foch", "632")
        );
        assert_eq!(
            lookup(lat, lng, "7 et 9 Rue Jean Mermoz"),
            found("Rue Jean Mermoz", "7;9")
        );
        assert_eq!(
            lookup(lat, lng, "7 à 9 Rue Jean Mermoz"),
            found("Rue Jean Mermoz", "7-9")
        );
        let street_only = |street: &str| tags(&[("addr:street", street)]);
        assert_eq!(
            lookup(lat, lng, "RUE JEAN MERMOZ, CS 21037"),
            street_only("Rue Jean Mermoz")
        );
        assert_eq!(
            lookup(lat, lng, "victor bordier"),
            street_only("Boulevard Victor Bordier")
        );
        // `Rue de Lyon` and `Rue Lyon`, and a lieu-dit without a number.
        assert_eq!(lookup(lat, lng, "lyon"), Lookup::Unsplit);
        assert_eq!(lookup(lat, lng, "Le Haut Bois"), Lookup::Unsplit);
        // Two streets fit.
        assert_eq!(lookup(lat, lng, "5 Rue de la Lyon"), Lookup::Ambiguous);
        // A postcode before a lieu-dit.
        assert_eq!(lookup(lat, lng, "29490 Trélidan"), Lookup::NoStreet);
        // Not by the French rules outside France, but in Brussels by
        // those of [BeneluxKey].
        assert_eq!(
            lookup(blat, blng, "12 Boulevard Magenta"),
            tags(&[
                ("addr:housenumber", "12"),
                ("addr:street", "Boulevard de Magenta")
            ])
        );
        let c = &streets.counts;
        assert_eq!(c.french_particles.load(Ordering::Relaxed), 2);
        assert_eq!(c.benelux_street.load(Ordering::Relaxed), 1);
        assert_eq!(c.french_tail.load(Ordering::Relaxed), 1);
        assert_eq!(c.french_letter.load(Ordering::Relaxed), 1);
        assert_eq!(c.french_inside.load(Ordering::Relaxed), 1);
        assert_eq!(c.french_several.load(Ordering::Relaxed), 2);
        assert_eq!(c.french_no_number.load(Ordering::Relaxed), 1);
        assert_eq!(c.french_untyped.load(Ordering::Relaxed), 1);
        assert_eq!(c.village.load(Ordering::Relaxed), 2);
    }
}
