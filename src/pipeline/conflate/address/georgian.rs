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
        for (street, housenumber) in georgian_streets(line) {
            used.clear();
            let found = self.lookup_parts(atp, Parts::Street(street, housenumber), used);
            if matches!(found, Lookup::Found(_)) {
                self.counts.georgian_line.fetch_add(1, Ordering::Relaxed);
                return Some(found);
            }
        }
        used.clear();
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table};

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
}
