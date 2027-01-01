//! Address lookups for street corners, which name two streets, as
//! methods of [Streets]; see [super] for how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// Looks up both streets of a corner address near `atp`, such as
    /// `Cnr Logan & Kessels Rds` or `NIEVES RAVELO 15 ESQ CUPIDO`.
    ///
    /// The first street is tried as written (`Calle 5`), and then split
    /// into street and house number (`NIEVES RAVELO` and `15`). The
    /// cross street is tried as written, and then with words dropped
    /// from its end, since it may go on with a district or city
    /// (`General Luna Ermita Manila`).
    ///
    /// With both streets found, the tags have `addr:street` and
    /// `addr:street:corner`, and `addr:housenumber` if the line has
    /// one. Without the cross street, a line with a house number still
    /// gives `addr:street` and `addr:housenumber`.
    pub(super) fn lookup_crossing<'p>(
        &self,
        atp: &Place,
        crossing: Crossing<'p>,
        used: &mut Vec<&'p str>,
    ) -> Lookup {
        // `Cnr Lawes & High Streets`: the type is shared, and plural.
        let (cross, shared_type) = shared_street_type(crossing.cross);
        let cross = cross.as_ref();
        let side_typed = shared_type.map(|t| format!("{} {t}", crossing.side));
        let (street, housenumber) = match self.find_street(atp, crossing.side) {
            Ok(name) => (name, None),
            Err(Lookup::NoStreet) => match split_street_address(crossing.side) {
                SplitAddress::Street {
                    street,
                    housenumber,
                } => match self.find_street(atp, street) {
                    Ok(name) => (name, Some(housenumber)),
                    Err(lookup) => return lookup,
                },
                _ => {
                    let typed = side_typed.as_deref().map(|s| self.find_street(atp, s));
                    match typed {
                        Some(Ok(name)) => (name, None),
                        _ => match self.find_untyped_street(atp, crossing.side) {
                            Some(name) => (name, None),
                            None => return Lookup::NoStreet,
                        },
                    }
                }
            },
            Err(lookup) => return lookup,
        };
        let found = self
            .find_street_prefix(atp, cross)
            .filter(|(_, name)| *name != street);
        used.push(crossing.side);
        if let Some((n, _)) = found {
            // The same words of the cross street as written, since
            // `cross` may have a singular type: `High Street` for
            // `High Streets`.
            used.extend(word_prefix(crossing.cross, n));
        }
        // `Cnr Bloed, Boom And Vd Walt Streets`: the street between,
        // typed as the others if it has no type of its own.
        let middle = crossing.middle.and_then(|middle| {
            let typed = shared_type.map(|t| format!("{middle} {t}"));
            let name = self
                .find_street(atp, middle)
                .ok()
                .or_else(|| self.find_street(atp, typed.as_deref()?).ok())
                .or_else(|| self.find_untyped_street(atp, middle))
                .filter(|name| *name != street && Some(*name) != found.map(|(_, n)| n))?;
            used.push(middle);
            Some(name)
        });
        // Both cross streets go into `addr:street:corner`, as OSM lists
        // several values: `Boom Street;Van der Walt Street`.
        let cross = match (middle, found.map(|(_, name)| name)) {
            (Some(middle), Some(last)) => Some(format!("{middle};{last}")),
            (one, other) => one.or(other).map(str::to_string),
        };
        if middle.is_some() {
            self.counts.three_streets.fetch_add(1, Ordering::Relaxed);
        }
        let mut tags = vec![("addr:street".to_string(), street.to_string())];
        match (cross, housenumber) {
            (Some(cross), _) => tags.push(("addr:street:corner".to_string(), cross)),
            (None, Some(_)) => {}
            (None, None) => return Lookup::NoStreet,
        }
        match housenumber {
            Some(housenumber) => tags.push((
                "addr:housenumber".to_string(),
                osm_housenumber(atp, housenumber),
            )),
            None if crossing.no_number => {
                tags.push(("nohousenumber".to_string(), "yes".to_string()));
            }
            None => {}
        }
        tags.sort();
        Lookup::Found(tags)
    }

    /// The longest start of `cross` that names a street near `atp`, as
    /// the number of its words and the street's OSM name. The cross
    /// street of a corner may go on with a district or city, as in
    /// `General Luna Ermita Manila`, so words are dropped from its end
    /// until it names a street, first as written and then without a
    /// type ([Self::find_untyped_street]).
    pub(super) fn find_street_prefix(&self, atp: &Place, cross: &str) -> Option<(usize, &'a str)> {
        let n = cross.split_whitespace().count();
        let prefixes = || {
            (1..=n)
                .rev()
                .filter_map(|k| Some((k, word_prefix(cross, k)?)))
        };
        prefixes()
            .find_map(|(k, wanted)| Some((k, self.find_street(atp, wanted).ok()?)))
            .or_else(|| {
                prefixes().find_map(|(k, wanted)| Some((k, self.find_untyped_street(atp, wanted)?)))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table, tags};

    #[test]
    fn test_crossing() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (14.5839, 120.9853);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Gonzales Street", "Gonzales Street"),
                    (lat, lng, "General Luna Street", "General Luna Street"),
                    (lat, lng, "Calle 5", "Calle 5"),
                    (lat, lng, "Avenida Belgrano", "Avenida Belgrano"),
                    (lat, lng, "Sarmiento", "Sarmiento"),
                    (lat, lng, "Lawes Street", "Lawes Street"),
                    (lat, lng, "High Street", "High Street"),
                    (lat, lng, "Hospital Street", "Hospital Street"),
                    (lat, lng, "Matamoros", "Matamoros"),
                    (lat, lng, "Calle 16", "Calle 16"),
                    (lat, lng, "Bloed Street", "Bloed Street"),
                    (lat, lng, "Boom Street", "Boom Street"),
                    (lat, lng, "Kerk Street", "Kerk Street"),
                    (lat, lng, "Rahima Moosa Street", "Rahima Moosa Street"),
                    (lat, lng, "Van der Walt Street", "Vd Walt Street"),
                ],
            )),
            None,
        );
        let lookup =
            |line: &str| streets.lookup(&place(lat, lng, &[("addr:street_address", line)]));
        // A cross street that ends in a number.
        assert_eq!(
            lookup("Matamoros esq. Calle 16"),
            tags(&[
                ("addr:street", "Matamoros"),
                ("addr:street:corner", "Calle 16"),
            ])
        );
        // Three streets: both cross streets.
        assert_eq!(
            lookup("Cnr Bloed, Boom And Vd Walt Streets"),
            tags(&[
                ("addr:street", "Bloed Street"),
                ("addr:street:corner", "Boom Street;Van der Walt Street"),
            ])
        );
        assert_eq!(streets.counts.three_streets.load(Ordering::Relaxed), 1);
        // Only the cross streets that OSM has.
        assert_eq!(
            lookup("Corner Kerk, Ellof & Rahima Moosa Streets"),
            tags(&[
                ("addr:street", "Kerk Street"),
                ("addr:street:corner", "Rahima Moosa Street"),
            ])
        );
        assert_eq!(
            lookup("910 Gonzales Street corner General Luna Street Ermita Manila"),
            tags(&[
                ("addr:housenumber", "910"),
                ("addr:street", "Gonzales Street"),
                ("addr:street:corner", "General Luna Street"),
            ])
        );
        assert_eq!(
            lookup("AV BELGRANO ESQ. SARMIENTO"),
            tags(&[
                ("addr:street", "Avenida Belgrano"),
                ("addr:street:corner", "Sarmiento"),
            ])
        );
        assert_eq!(
            lookup("Calle 5 y Sarmiento"),
            tags(&[
                ("addr:street", "Calle 5"),
                ("addr:street:corner", "Sarmiento")
            ])
        );
        // No such cross street, but a house number.
        assert_eq!(
            lookup("Gonzales Street 12 esq. Rizal"),
            tags(&[
                ("addr:housenumber", "12"),
                ("addr:street", "Gonzales Street")
            ])
        );
        assert_eq!(
            lookup("Cnr Gonzales Street & Rizal Avenue"),
            Lookup::NoStreet
        );
        let p = place(
            lat,
            lng,
            &[("addr:street_address", "Cnr Calle 5 & Sarmiento")],
        );
        streets.address(&p, Some([("addr:street", "Calle 5")].into_iter()));
        let c = &streets.counts;
        assert_eq!(c.cross_street.load(Ordering::Relaxed), 1);
        assert_eq!(c.cross_street_osm_same_street.load(Ordering::Relaxed), 1);
    }
}
