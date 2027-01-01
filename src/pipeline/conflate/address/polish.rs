//! Address lookups for Poland, as methods of [Streets]; see [super] for
//! how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The address of `atp` in Poland from a line that gives the town
    /// after the house number, without a comma, as
    /// [polish_street_head] splits it: `Legnicka 49 Chorzów`. The town
    /// stays unparsed. `None` if no street is found, with `used` left
    /// empty.
    pub(super) fn lookup_polish_head<'p>(
        &self,
        atp: &Place,
        line: Option<&'p str>,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let (street, housenumber) = polish_street_head(line?)?;
        if !in_country(atp, "PL") {
            return None;
        }
        let lookup = self.lookup_parts(atp, Parts::Street(street, housenumber), used);
        if matches!(lookup, Lookup::Found(_)) {
            self.counts.polish_head.fetch_add(1, Ordering::Relaxed);
            Some(lookup)
        } else {
            used.clear();
            None
        }
    }

    /// The OSM name of the one street near `atp` in Poland that
    /// `street` names with or without a street type, titles or first
    /// names, or with words cut short; see [same_polish_street]. Since
    /// `Sienkiewicza` may stand for `Henryka Sienkiewicza` or another
    /// street of that surname, only if just one street nearby fits.
    /// First among the roads, then among OSM's addresses.
    pub(super) fn find_polish_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        // `Mrągowo` of `Os. Nikutowo b/n, Mrągowo 11-700` is the town,
        // not `Tor "MSM" Mrągowo`.
        let city = atp.tags.iter().find(|(k, _)| k == "addr:city");
        if city.is_some_and(|(_, city)| match_key(city) == match_key(street)) {
            return Err(Lookup::NoStreet);
        }
        let cell = CellID(atp.s2_cell_id);
        let same = |name: &str| same_polish_street(street, name);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => {
                    self.counts.polish_street.fetch_add(1, Ordering::Relaxed);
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
    use crate::pipeline::conflate::address::tests::{place, table, table_at, tags};

    #[test]
    fn test_poland() {
        let dir = tempfile::tempdir().unwrap();
        // Kraków, and Kamionka Wielka, a village whose houses OSM
        // numbers by `addr:place`.
        let (lat, lng) = (50.06, 19.94);
        let (vlat, vlng) = (49.59, 20.79);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Henryka Sienkiewicza", "Henryka Sienkiewicza"),
                    (lat, lng, "Aleja Wojska Polskiego", "Aleja Wojska Polskiego"),
                    (lat, lng, "Konstytucji 3 Maja", "Konstytucji 3 Maja"),
                    (lat, lng, "Adama Mickiewicza", "Adama Mickiewicza"),
                    (
                        lat,
                        lng,
                        "Aleja Adama Mickiewicza",
                        "Aleja Adama Mickiewicza",
                    ),
                    (lat, lng, "Floriańska", "Floriańska"),
                ],
            )),
            Some(table_at(
                dir.path(),
                "neighbourhoods.table",
                &[(vlat, vlng, "Kamionka Wielka", "kamionka wielka")],
            )),
        );
        let lookup = |lat, lng, line: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:country", "PL"), ("addr:street_address", line)],
            ))
        };
        let street = |street: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:street", street)])
        };
        assert_eq!(
            lookup(lat, lng, "ul. Sienkiewicza 14"),
            street("Henryka Sienkiewicza", "14")
        );
        assert_eq!(
            lookup(lat, lng, "Wojska Polskiego 86"),
            street("Aleja Wojska Polskiego", "86")
        );
        assert_eq!(
            lookup(lat, lng, "ul. 3-go Maja 4"),
            street("Konstytucji 3 Maja", "4")
        );
        assert_eq!(
            lookup(vlat, vlng, "Kamionka Wielka 714"),
            tags(&[
                ("addr:housenumber", "714"),
                ("addr:place", "Kamionka Wielka")
            ])
        );
        // `Mickiewicza` may be either street.
        assert_eq!(lookup(lat, lng, "ul. Mickiewicza 1"), Lookup::Ambiguous);
        // A postcode is no house number.
        assert_eq!(
            lookup(vlat, vlng, "Kamionka Wielka b/n, Kamionka Wielka 33-334"),
            Lookup::NoStreet
        );
        // Flat 4 in house 20, but a house on two lots.
        let address = |line: &str| {
            let p = place(
                lat,
                lng,
                &[("addr:country", "PL"), ("addr:street_address", line)],
            );
            streets
                .address(&p, None::<std::iter::Empty<(&str, &str)>>)
                .map(|a| a.tags)
        };
        let has = |line: &str, key: &str, value: &str| {
            address(line).is_some_and(|t| t.iter().any(|(k, v)| k == key && v == value))
        };
        assert!(has("Floriańska 20/4", "addr:housenumber", "20"));
        assert!(has("Floriańska 20/4", "addr:unit", "4"));
        assert!(has("Floriańska 48/50", "addr:housenumber", "48/50"));
        let c = &streets.counts;
        assert_eq!(c.polish_street.load(Ordering::Relaxed), 3);
        assert_eq!(c.polish_postcode.load(Ordering::Relaxed), 1);
    }
}
