//! Address lookups for Spain, as methods of [Streets]; see [super] for
//! how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The OSM name of the one street near `atp` in Spain that `street`
    /// names in another way, as [SpanishName] compares them: with or
    /// without prepositions and articles (`Calle de la Iglesia` for
    /// `Calle la Iglesia`), with the type in another of Spain's
    /// languages (`CL VILADOMAT` for `Carrer de Viladomat`), without a
    /// type (`SANTA CLARA` for `Calle de Santa Clara`), and then but
    /// for titles (`Avenida del Ingeniero José Alegría` for `Avenida
    /// José Alegría`). First among the roads, then among the streets of
    /// OSM's addresses, then, for a `street` with a type, among the
    /// streets of single addresses. Of the streets that fit, `Calle
    /// Mayor` and `Plaza Mayor` are two, so an untyped `MAYOR` finds
    /// neither. See "Spain" in `docs/notes/2026-12-11-address-formats.md`.
    pub(super) fn find_spanish(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if !in_country(atp, "ES") {
            return Err(Lookup::NoStreet);
        }
        let Some(written) = SpanishName::new(street) else {
            return Err(Lookup::NoStreet);
        };
        // `Roquetas de Mar` of `Carr de Alicún, Local 18, 04740 Roquetas
        // de Mar` is the town, not `Avenida de Roquetas de Mar`.
        if !written.has_type() && self.names_place(atp, written.name()) {
            return Err(Lookup::NoStreet);
        }
        let cell = CellID(atp.s2_cell_id);
        let one = |a: &str, b: &str| match (SpanishName::new(a), SpanishName::new(b)) {
            (Some(a), Some(b)) => a.one_street(&b),
            _ => false,
        };
        let fits: [&dyn Fn(&SpanishName) -> bool; 2] =
            [&|osm| written.same(osm), &|osm| written.alike(osm)];
        let single = self
            .single_addr_streets
            .as_ref()
            .filter(|_| written.has_type());
        let tables = [self.table.as_ref(), self.addr_streets.as_ref(), single];
        for (i, fit) in fits.into_iter().enumerate() {
            let same = |osm: &str| SpanishName::new(osm).is_some_and(|osm| fit(&osm));
            for table in tables.into_iter().flatten() {
                match Self::find_in_by(table, cell, same, one, self.addr_streets.as_ref()) {
                    Err(Lookup::NoStreet) => {}
                    found => {
                        if found.is_ok() {
                            self.counts.spanish.fetch_add(1, Ordering::Relaxed);
                            if i == 1 {
                                self.counts.spanish_titles.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                        return found;
                    }
                }
            }
        }
        Err(Lookup::NoStreet)
    }

    /// Whether `name`, as [SpanishName] folds it, is the `addr:city` of
    /// `atp` or a place or neighbourhood nearby.
    fn names_place(&self, atp: &Place, name: &str) -> bool {
        let folded = |s: &str| SpanishName::new(s).is_some_and(|n| n.name() == name);
        atp.tags.iter().any(|(k, v)| k == "addr:city" && folded(v))
            || self.places_around(atp).names.iter().any(|n| folded(n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table_at, tags};

    #[test]
    fn test_spanish() {
        let dir = tempfile::tempdir().unwrap();
        // Barcelona, Madrid, Bilbao, and Rome, where the rules don't
        // apply.
        let (blat, blng) = (41.39, 2.16);
        let (mlat, mlng) = (40.42, -3.70);
        let (bilat, bilng) = (43.26, -2.93);
        let (rlat, rlng) = (41.90, 12.50);
        let row = |lat, lng, name| (lat, lng, name, name);
        let streets = Streets::new(
            Some(table_at(
                dir.path(),
                "streets.table",
                &[
                    row(blat, blng, "Carrer de Viladomat"),
                    row(blat, blng, "Carrer d'Ausiàs March"),
                    row(blat, blng, "Plaça de la Constitució"),
                    row(mlat, mlng, "Calle la Iglesia"),
                    row(mlat, mlng, "Calle de Santa Clara"),
                    row(mlat, mlng, "Calle Mayor"),
                    row(mlat, mlng, "Plaza Mayor"),
                    row(mlat, mlng, "Avenida José Alegría"),
                    row(mlat, mlng, "Avenida de Toledo"),
                    row(bilat, bilng, "Aralar kalea"),
                    row(rlat, rlng, "Via di Viladomat"),
                    row(rlat, rlng, "Carrer de Viladomat"),
                ],
            )),
            None,
        );
        let lookup = |lat, lng, line, city: Option<&str>| {
            let mut t = vec![("addr:street_address", line)];
            t.extend(city.map(|c| ("addr:city", c)));
            streets.lookup(&place(lat, lng, &t))
        };
        let found = |street: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:street", street)])
        };
        for (lat, lng, line, street, number) in [
            (
                blat,
                blng,
                "CL VILADOMAT, 201",
                "Carrer de Viladomat",
                "201",
            ),
            (blat, blng, "Ausias March 3", "Carrer d'Ausiàs March", "3"),
            (
                blat,
                blng,
                "PZ DE LA CONSTITUCIÓ, 3",
                "Plaça de la Constitució",
                "3",
            ),
            (
                mlat,
                mlng,
                "Calle de la Iglesia 14",
                "Calle la Iglesia",
                "14",
            ),
            (mlat, mlng, "SANTA CLARA, 10", "Calle de Santa Clara", "10"),
            (
                mlat,
                mlng,
                "AVENIDA DEL INGENIERO JOSÉ ALEGRÍA 70",
                "Avenida José Alegría",
                "70",
            ),
            (bilat, bilng, "Calle Aralar 4", "Aralar kalea", "4"),
        ] {
            assert_eq!(
                lookup(lat, lng, line, None),
                found(street, number),
                "{line}"
            );
        }
        // `Calle Mayor` or `Plaza Mayor`.
        assert_eq!(lookup(mlat, mlng, "MAYOR 5", None), Lookup::Ambiguous);
        // The town, not `Avenida de Toledo`.
        assert_eq!(
            lookup(mlat, mlng, "TOLEDO 5", Some("Toledo")),
            Lookup::NoStreet
        );
        assert_eq!(
            lookup(mlat, mlng, "TOLEDO 5", None),
            found("Avenida de Toledo", "5")
        );
        // Not outside Spain.
        assert_eq!(
            lookup(rlat, rlng, "CL VILADOMAT, 201", None),
            Lookup::NoStreet
        );
        let c = &streets.counts;
        assert_eq!(c.spanish.load(Ordering::Relaxed), 8);
        assert_eq!(c.spanish_titles.load(Ordering::Relaxed), 1);
    }
}
