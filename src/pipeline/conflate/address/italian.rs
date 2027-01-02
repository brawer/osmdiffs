//! Address lookups for Italy, as methods of [Streets]; see [super] for
//! how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The OSM name of the one street near `atp` in Italy that `street`
    /// names with first names, titles or particles left out or added,
    /// or with its type cut short, as [same_italian_street] allows:
    /// `Via Giuseppe Garibaldi` for `VIA GARIBALDI`, `Viale della
    /// Resistenza` for `Viale Resistenza`, `Via Papa Giovanni XXIII` for
    /// `VIA GIOVANNI XXIII`. First among the roads, then among OSM's
    /// addresses, and only then with first names that OSM lacks (`Via
    /// Colitta` for `VIA ALCESTE COLITTA`). See "Italy" in
    /// `docs/notes/2026-12-11-address-formats.md`.
    pub(super) fn find_italian(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if !in_italy(atp) {
            return Err(Lookup::NoStreet);
        }
        // `VIA ANT. CONSOLARE CAMPANA` for `Via Antica Consolare Campana`,
        // not `Via Campana`: words cut short are better left to
        // [Self::find_shortened_street], which reads them as such.
        if let Ok(name) = self.find_shortened_street(atp, street) {
            return Ok(name);
        }
        let cell = CellID(atp.s2_cell_id);
        for (table, addresses, drop) in [
            (self.table.as_ref(), self.addr_streets.as_ref(), false),
            (self.addr_streets.as_ref(), None, false),
            (self.table.as_ref(), self.addr_streets.as_ref(), true),
            (self.addr_streets.as_ref(), None, true),
        ] {
            let Some(table) = table else { continue };
            let same = |name: &str| same_italian_street(street, name, drop);
            match Self::find_in(table, cell, same, addresses) {
                Err(Lookup::NoStreet) => {}
                found => {
                    if found.is_ok() {
                        self.counts.italian_street.fetch_add(1, Ordering::Relaxed);
                    }
                    return found;
                }
            }
        }
        Err(Lookup::NoStreet)
    }

    /// The address of `atp` in Italy from a `line` that the general
    /// rules don't split, or whose street they don't find: a street
    /// and house number with more text after them, as
    /// [italian_street_number_head] finds them (`Via Ginori 77 Roma`),
    /// or a street alone, as [italian_street_without_number] finds it
    /// (`Via dei Musicisti`, `PIAZZA DUOMO`). The text after is left
    /// unparsed. `None` if the street isn't found, with `used` left
    /// empty.
    pub(super) fn lookup_italian_rest<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        if !in_italy(atp) {
            return None;
        }
        if let Some((street, housenumber)) = italian_street_number_head(line) {
            let lookup = self.lookup_parts(atp, Parts::Street(street, housenumber), used);
            if matches!(lookup, Lookup::Found(_)) {
                self.counts.italian_head.fetch_add(1, Ordering::Relaxed);
                return Some(lookup);
            }
            used.clear();
            return None;
        }
        let street = italian_street_without_number(line)?;
        let name = self.find_street(atp, street).ok()?;
        used.push(street);
        self.counts
            .italian_no_number
            .fetch_add(1, Ordering::Relaxed);
        Some(Lookup::Found(vec![(
            "addr:street".to_string(),
            name.to_string(),
        )]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table};

    #[test]
    fn test_italy() {
        let dir = tempfile::tempdir().unwrap();
        // Milano.
        let (lat, lng) = (45.46, 9.19);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Via Giuseppe Garibaldi", "Via Giuseppe Garibaldi"),
                    (
                        lat,
                        lng,
                        "Piazza Giuseppe Garibaldi",
                        "Piazza Giuseppe Garibaldi",
                    ),
                    (
                        lat,
                        lng,
                        "Via Papa Giovanni XXIII",
                        "Via Papa Giovanni XXIII",
                    ),
                    (lat, lng, "Viale della Resistenza", "Viale della Resistenza"),
                    (lat, lng, "Via Leopoldo Giuntini", "Via Leopoldo Giuntini"),
                    (lat, lng, "Via Colitta", "Via Colitta"),
                    (lat, lng, "Via dei Musicisti", "Via dei Musicisti"),
                    (lat, lng, "Via Ginori", "Via Ginori"),
                    (lat, lng, "Via Francesco Crispi", "Via Francesco Crispi"),
                    (lat, lng, "Via Luigi Crispi", "Via Luigi Crispi"),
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
        assert_eq!(
            address("IT", "VIA GARIBALDI, 193"),
            found("Via Giuseppe Garibaldi", "193")
        );
        assert_eq!(
            address("IT", "P.zza Garibaldi 3"),
            found("Piazza Giuseppe Garibaldi", "3")
        );
        assert_eq!(
            address("IT", "VIA GIOVANNI XXIII, 1"),
            found("Via Papa Giovanni XXIII", "1")
        );
        assert_eq!(
            address("IT", "Viale Resistenza, 25"),
            found("Viale della Resistenza", "25")
        );
        // An initial, as before.
        assert_eq!(
            address("IT", "VIA L.GIUNTINI 39"),
            found("Via Leopoldo Giuntini", "39")
        );
        // A first name that OSM leaves out.
        assert_eq!(
            address("IT", "VIA ALCESTE COLITTA 26"),
            found("Via Colitta", "26")
        );
        // Two streets with that surname.
        assert_eq!(address("IT", "Via Crispi, 43"), None);
        // The street alone, and the town after the number.
        assert_eq!(
            address("IT", "Via dei Musicisti"),
            Some(vec![(
                "addr:street".to_string(),
                "Via dei Musicisti".to_string()
            )])
        );
        assert_eq!(
            address("IT", "Via Ginori 77 Roma"),
            found("Via Ginori", "77")
        );
        // Only in Italy.
        assert_eq!(address("FR", "VIA GARIBALDI, 193"), None);
        assert_eq!(streets.counts.italian_street.load(Ordering::Relaxed), 5);
        assert_eq!(streets.counts.italian_no_number.load(Ordering::Relaxed), 1);
        assert_eq!(streets.counts.italian_head.load(Ordering::Relaxed), 1);
    }
}
