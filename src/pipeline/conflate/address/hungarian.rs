//! Address lookups for Hungary, as methods of [Streets]; see [super]
//! for how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The address of `atp` in Hungary from one of the
    /// [hungarian_tails] of `line`, the first that is found: the line
    /// without the postcode and town, the Budapest district or other
    /// text before the street. `None` otherwise, with `used` left empty.
    pub(super) fn lookup_hungarian_tail<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        if !is_hungary(atp) {
            return None;
        }
        for rest in hungarian_tails(line) {
            used.clear();
            let Ok(parts) = split_line(rest) else {
                continue;
            };
            let found = self.lookup_parts(atp, parts, used);
            if matches!(found, Lookup::Found(_)) {
                self.counts.hungarian_tail.fetch_add(1, Ordering::Relaxed);
                return Some(found);
            }
        }
        used.clear();
        None
    }

    /// The address of a Hungarian line with a parcel number instead of
    /// a house number, as OSM Hungary tags it: `addr:conscriptionnumber`
    /// as written, with any leading zero, and `addr:street` if the line
    /// names a street. Without a street, the parcel number alone, which
    /// is unique within the town. Only in Hungary: elsewhere, as in
    /// Czechia and Slovakia, `addr:conscriptionnumber` is something
    /// else. See "Hungary" in `docs/notes/2026-12-11-address-formats.md`.
    pub(super) fn lookup_parcel<'p>(
        &self,
        atp: &Place,
        parcel: Parcel<'p>,
        used: &mut Vec<&'p str>,
    ) -> Lookup {
        if !is_hungary(atp) {
            return Lookup::Unsplit;
        }
        let number = (
            "addr:conscriptionnumber".to_string(),
            parcel.parcel.to_string(),
        );
        let Some(street) = parcel.street else {
            self.counts.parcel.fetch_add(1, Ordering::Relaxed);
            self.counts.parcel_no_street.fetch_add(1, Ordering::Relaxed);
            used.push(parcel.parcel);
            return Lookup::Found(vec![number]);
        };
        match self.find_street(atp, street) {
            Ok(name) => {
                self.counts.parcel.fetch_add(1, Ordering::Relaxed);
                used.extend([street, parcel.parcel]);
                Lookup::Found(vec![number, ("addr:street".to_string(), name.to_string())])
            }
            Err(lookup) => lookup,
        }
    }

    /// The OSM name of the one street near `atp` in Hungary that
    /// `street` may be as [same_hungarian_street] allows: with `utca`,
    /// `út` or `útja` for one another, without a type, or with first
    /// names shortened or left out. First among the roads, then among
    /// OSM's addresses.
    /// A name with all its words comes first: `Tartsay Vilmos` is
    /// `Tartsay Vilmos utca` rather than `Tartsay lakótelep`.
    pub(super) fn find_hungarian_street(
        &self,
        atp: &Place,
        street: &str,
    ) -> Result<&'a str, Lookup> {
        let cell = CellID(atp.s2_cell_id);
        let mut result = Err(Lookup::NoStreet);
        for extra in [0, HUNGARIAN_EXTRA_WORDS] {
            let same = |name: &str| same_hungarian_street(street, name, extra);
            for table in [self.table.as_ref(), self.addr_streets.as_ref()]
                .into_iter()
                .flatten()
            {
                match Self::find_in(table, cell, same, None) {
                    Ok(name) => {
                        self.counts.hungarian_street.fetch_add(1, Ordering::Relaxed);
                        return Ok(name);
                    }
                    Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                    Err(_) => {}
                }
            }
            if matches!(result, Err(Lookup::Ambiguous)) {
                return result;
            }
        }
        result
    }

    /// The OSM name of the one street near `atp` in Hungary with the
    /// words of `street` and its very type, as [same_hungarian_type]
    /// tells: `Petőfi utca` for `Petőfi u.`, where the usual matching
    /// also takes OSM's `Petőfi út` nearby. First among the roads,
    /// then among OSM's addresses.
    pub(super) fn find_hungarian_type(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        let cell = CellID(atp.s2_cell_id);
        let same = |name: &str| same_hungarian_type(street, name);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => {
                    self.counts.hungarian_type.fetch_add(1, Ordering::Relaxed);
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
    use crate::pipeline::conflate::address::tests::{place, table, tags};

    #[test]
    fn test_hungarian() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (47.1860, 18.4221);
        let rows: Vec<(f64, f64, &str, &str)> = [
            "Farkasvermi köz",
            "Szent Imre út",
            "Kossuth Lajos utca",
            "Kossuth tér",
            "Petőfi utca",
            "Petőfi út",
            "Tartsay Vilmos utca",
            "Tartsay lakótelep",
            "Mórahalom északi elkerülő",
            "Váci út",
            "II. Rákóczi Ferenc utca",
        ]
        .iter()
        .map(|&name| (lat, lng, name, name))
        .collect();
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let lookup = |line: &str, country: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:country", country), ("addr:street_address", line)],
            ))
        };
        let found = |street: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:street", street)])
        };
        // The postcode and town before the street.
        assert_eq!(
            lookup("8000 Székesfehérvár, Farkasvermi köz 1.", "HU"),
            found("Farkasvermi köz", "1")
        );
        assert_eq!(
            lookup("Budapest, 1085, Farkasvermi köz 59-61", "HU"),
            found("Farkasvermi köz", "59-61")
        );
        assert_eq!(
            lookup("6000 Kecskemét Farkasvermi köz 2.", "HU"),
            found("Farkasvermi köz", "2")
        );
        // `utca` for `út`, and first names left out or shortened.
        assert_eq!(
            lookup("Szent Imre utca 55.", "HU"),
            found("Szent Imre út", "55")
        );
        assert_eq!(
            lookup("Kossuth u. 31.", "HU"),
            found("Kossuth Lajos utca", "31")
        );
        assert_eq!(
            lookup("Kossuth L. u. 8.", "HU"),
            found("Kossuth Lajos utca", "8")
        );
        assert_eq!(lookup("Kossuth tér 8.", "HU"), found("Kossuth tér", "8"));
        // A letter after the dot, as OSM Hungary writes it after a slash.
        assert_eq!(lookup("VÁCI UT 66.H", "HU"), found("Váci út", "66/H"));
        assert_eq!(lookup("Váci út 119./C", "HU"), found("Váci út", "119/C"));
        assert_eq!(lookup("Váci út 1.a.", "HU"), found("Váci út", "1/a"));
        assert_eq!(
            lookup("Petőfi utca 27.B.", "HU"),
            found("Petőfi utca", "27/B")
        );
        // `u.` is `utca`, not `út`.
        assert_eq!(lookup("Petőfi u. 5.", "HU"), found("Petőfi utca", "5"));
        // A name with all its words wins over a shorter one.
        assert_eq!(
            lookup("Tartsay Vilmos 7", "HU"),
            found("Tartsay Vilmos utca", "7")
        );
        // A postcode before a town is no house number, even where a
        // road starts with the town's name.
        assert_eq!(lookup("6782 Mórahalom", "HU"), Lookup::NoStreet);
        // A Budapest district before the street, but not a street
        // named after a king.
        assert_eq!(lookup("XIII. Váci út 201.", "HU"), found("Váci út", "201"));
        assert_eq!(
            lookup("XXI, 21 Váci út 92/B", "HU"),
            found("Váci út", "92/B")
        );
        assert_eq!(
            lookup("II. Rákóczi Ferenc u. 5.", "HU"),
            found("II. Rákóczi Ferenc utca", "5")
        );
        assert_eq!(
            lookup(
                "kiállási hely Váci út 4. (10:00)*, felvétel a címhelyen is**",
                "HU"
            ),
            found("Váci út", "4")
        );
        // ATP's own `addr:housenumber`, without its dot.
        assert_eq!(
            streets.lookup(&place(
                lat,
                lng,
                &[
                    ("addr:country", "HU"),
                    ("addr:street", "Váci út"),
                    ("addr:housenumber", "19."),
                ],
            )),
            found("Váci út", "19")
        );
        // Not outside Hungary.
        assert_eq!(lookup("Szent Imre utca 55.", "AT"), Lookup::NoStreet);
        assert_eq!(
            lookup("8000 Székesfehérvár, Farkasvermi köz 1.", "AT"),
            Lookup::NoStreet
        );
    }

    #[test]
    fn test_parcel() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (47.4979, 19.0402);
        let streets = Streets::new(
            Some(table(dir.path(), &[(lat, lng, "Rákóczi út", "Rákóczi út")])),
            None,
        );
        let lookup = |line: &str, country: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:country", country), ("addr:street_address", line)],
            ))
        };
        assert_eq!(
            lookup("Rákóczi út hrsz 483.", "HU"),
            tags(&[
                ("addr:conscriptionnumber", "483"),
                ("addr:street", "Rákóczi út"),
            ])
        );
        assert_eq!(
            lookup("RÁKÓCZI ÚT 3010/9 hrsz.", "HU"),
            tags(&[
                ("addr:conscriptionnumber", "3010/9"),
                ("addr:street", "Rákóczi út"),
            ])
        );
        // The leading zero tells an outskirts parcel from one in town.
        assert_eq!(
            lookup("0116/12 hrsz.", "HU"),
            tags(&[("addr:conscriptionnumber", "0116/12")])
        );
        assert_eq!(
            lookup("Külterület 0107/2 helyrajzi szám", "HU"),
            tags(&[("addr:conscriptionnumber", "0107/2")])
        );
        assert_eq!(lookup("Ismeretlen utca hrsz 12", "HU"), Lookup::NoStreet);
        // A house number wins over the parcel number.
        assert_eq!(
            lookup("Rákóczi út 95. 222633 hrsz.", "HU"),
            tags(&[("addr:housenumber", "95"), ("addr:street", "Rákóczi út")])
        );
        // Not outside Hungary, where `addr:conscriptionnumber` means
        // something else.
        assert_eq!(lookup("Rákóczi út hrsz 483.", "SK"), Lookup::Unsplit);
        let p = place(lat, lng, &[("addr:street_address", "0116/12 hrsz.")]);
        let address = streets.address(&p, None::<std::iter::Empty<(&str, &str)>>);
        assert_eq!(
            address.map(|a| a.unparsed),
            Some(Vec::new()),
            "hrsz counts as understood"
        );
        let c = &streets.counts;
        assert_eq!(c.parcel_no_street.load(Ordering::Relaxed), 3);
    }
}
