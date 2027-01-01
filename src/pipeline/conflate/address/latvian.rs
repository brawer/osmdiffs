//! Address lookups for Latvia, as methods of [Streets]; see [super] for
//! how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The OSM name of the one street near `atp` in Latvia that
    /// `street` names without its type, with an English type or with a
    /// first name shortened or left out, as [same_latvian_street]
    /// allows: `Maskavas iela` for `Maskavas`, `Stacijas iela` for
    /// `Stacijas Street`, `Krišjāņa Barona iela` for `Kr. Barona iela`.
    /// First among the roads, then among OSM's addresses, and only then
    /// with first names left out (`Krišjāņa Barona iela` for `Barona`).
    /// See "Latvia" in `docs/notes/2026-12-11-address-formats.md`.
    pub(super) fn find_latvian(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if !in_latvia(atp) {
            return Err(Lookup::NoStreet);
        }
        let cell = CellID(atp.s2_cell_id);
        for (table, addresses, drop) in [
            (self.table.as_ref(), self.addr_streets.as_ref(), false),
            (self.addr_streets.as_ref(), None, false),
            (self.table.as_ref(), self.addr_streets.as_ref(), true),
            (self.addr_streets.as_ref(), None, true),
        ] {
            let Some(table) = table else { continue };
            let same = |name: &str| same_latvian_street(street, name, drop);
            match Self::find_in(table, cell, same, addresses) {
                Err(Lookup::NoStreet) => {}
                found => {
                    if found.is_ok() {
                        self.counts.latvian_street.fetch_add(1, Ordering::Relaxed);
                    }
                    return found;
                }
            }
        }
        Err(Lookup::NoStreet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table};

    #[test]
    fn test_latvia() {
        let dir = tempfile::tempdir().unwrap();
        // Rīga.
        let (lat, lng) = (56.95, 24.11);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Maskavas iela", "Maskavas iela"),
                    (lat, lng, "Stacijas iela", "Stacijas iela"),
                    (lat, lng, "Brīvības gatve", "Brīvības gatve"),
                    (lat, lng, "Brīvības iela", "Brīvības iela"),
                    (lat, lng, "Krišjāņa Barona iela", "Krišjāņa Barona iela"),
                    (lat, lng, "Lāčplēša iela", "Lāčplēša iela"),
                    (lat, lng, "Mazā Lāčplēša iela", "Mazā Lāčplēša iela"),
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
        assert_eq!(address("LV", "Maskavas 240"), found("Maskavas iela", "240"));
        assert_eq!(
            address("LV", "Stacijas Street 13B"),
            found("Stacijas iela", "13B")
        );
        assert_eq!(
            address("LV", "Brivibas av. 372"),
            found("Brīvības gatve", "372")
        );
        assert_eq!(
            address("LV", "Kr. Barona iela 4"),
            found("Krišjāņa Barona iela", "4")
        );
        assert_eq!(
            address("LV", "Barona 97"),
            found("Krišjāņa Barona iela", "97")
        );
        // `Brīvības iela` and `Brīvības gatve` are both nearby.
        assert_eq!(address("LV", "Brīvības 146c"), None);
        // Found as written, not as `Mazā Lāčplēša iela`.
        assert_eq!(address("LV", "Lāčplēša 5"), found("Lāčplēša iela", "5"));
        // A letter apart from the number, or in lower case, as OSM
        // Latvia writes it.
        assert_eq!(
            address("LV", "Maskavas iela 8 A"),
            found("Maskavas iela", "8A")
        );
        assert_eq!(
            address("LV", "Maskavas iela 11a"),
            found("Maskavas iela", "11A")
        );
        assert_eq!(
            address("LV", "Maskavas iela 145/1"),
            found("Maskavas iela", "145/1")
        );
        assert_eq!(streets.counts.latvian_street.load(Ordering::Relaxed), 6);
    }
}
