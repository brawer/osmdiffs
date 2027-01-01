//! Address lookups for Czechia and Slovakia, as methods of [Streets];
//! see [super] for how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The tags of an address in Czechia or Slovakia: `name`, as
    /// `addr:street` or `addr:place`, and the house number as
    /// [czech_numbers] splits it, sorted by key as other found
    /// addresses are.
    pub(super) fn czech_tags(
        &self,
        atp: &Place,
        name: (&str, String),
        housenumber: &str,
        village: bool,
        conscription: bool,
    ) -> Vec<(String, String)> {
        let mut housenumber = osm_housenumber(atp, housenumber);
        if name.0 == "addr:street"
            && let Some(found) =
                self.find_house_number(atp, &name.1, &housenumber, village, conscription)
        {
            housenumber = found;
        }
        let numbers = czech_numbers(&housenumber, village, conscription);
        if numbers.iter().any(|(k, _)| *k == "addr:streetnumber") {
            self.counts.czech_numbers.fetch_add(1, Ordering::Relaxed);
        }
        let mut tags: Vec<(String, String)> = numbers
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .chain(std::iter::once((name.0.to_string(), name.1)))
            .collect();
        tags.sort();
        tags
    }

    /// Both numbers of the house `housenumber` on `street` near `atp`, in
    /// Czechia or Slovakia, as OSM's addresses there have them (see
    /// [crate::pipeline::osm::house_numbers_path]), if they differ from
    /// `housenumber`:
    ///
    /// - A single number is OSM's `addr:streetnumber` or its
    ///   `addr:conscriptionnumber`, if just one address on the street
    ///   nearby has it so: `5` gives `18/5`, and `18` does too. If one
    ///   address has it as its street number and another as its
    ///   conscription number, it stays alone. After a marker such as
    ///   `č.p.` (`conscription`), only the conscription number counts.
    /// - Two numbers that OSM only has the other way round, and not as
    ///   written, are swapped: `218/669` gives `669/218`.
    pub(super) fn find_house_number(
        &self,
        atp: &Place,
        street: &str,
        housenumber: &str,
        village: bool,
        conscription: bool,
    ) -> Option<String> {
        let table = self.house_numbers.as_ref()?;
        if village {
            return None;
        }
        let on_street = || {
            table
                .near_cell(CellID(atp.s2_cell_id))
                .filter(move |row| row.name == street)
                .filter_map(|row| row.match_name.split_once('/'))
        };
        if let Some((first, second)) = housenumber.split_once('/') {
            let mut as_written = false;
            let mut swapped = false;
            for (c, s) in on_street() {
                as_written |= c == first && s.eq_ignore_ascii_case(second);
                swapped |= c == second && s.eq_ignore_ascii_case(first);
            }
            if swapped && !as_written {
                self.counts.czech_swapped.fetch_add(1, Ordering::Relaxed);
                return Some(format!("{second}/{first}"));
            }
            return None;
        }
        let (mut by_street, mut by_conscription) = (None, None);
        let (mut several_street, mut several_conscription) = (false, false);
        for (c, s) in on_street() {
            let numbers = (c, s);
            if !conscription && s.eq_ignore_ascii_case(housenumber) {
                several_street |= by_street.is_some_and(|n| n != numbers);
                by_street = Some(numbers);
            }
            if c == housenumber {
                several_conscription |= by_conscription.is_some_and(|n| n != numbers);
                by_conscription = Some(numbers);
            }
        }
        let (c, s) = match (by_street, by_conscription) {
            // `5/5`
            (Some(a), Some(b)) if a == b && !several_street && !several_conscription => a,
            (Some(_), Some(_)) => {
                self.counts
                    .czech_number_ambiguous
                    .fetch_add(1, Ordering::Relaxed);
                return None;
            }
            (Some(n), None) if !several_street => n,
            (None, Some(n)) if !several_conscription => n,
            _ => return None,
        };
        self.counts
            .czech_other_number
            .fetch_add(1, Ordering::Relaxed);
        Some(format!("{c}/{s}"))
    }

    /// The `addr:place` that OSM's addresses near `atp` give to the
    /// village `village`, as written in a Czech or Slovak address
    /// without a street (`Stankovany 133`), if just one spelling
    /// nearby fits: from the neighbourhood-name index, which has the
    /// `addr:place` of OSM's addresses. Only these, not the admin
    /// units or place nodes, since a village with streets has its
    /// addresses on the streets in OSM, and `Holice 457` there is no
    /// address that OSM would write.
    pub(super) fn find_addr_place(&self, atp: &Place, village: &str) -> Option<String> {
        let table = self.neighbourhoods.as_ref()?;
        let key = match_key(village);
        if key.is_empty() {
            return None;
        }
        let mut found: Option<&str> = None;
        for candidate in table.near_cell(CellID(atp.s2_cell_id)) {
            if match_key(candidate.match_name) != key || found == Some(candidate.name) {
                continue;
            }
            if found.is_some() {
                return None;
            }
            found = Some(candidate.name);
        }
        found.map(str::to_string)
    }

    /// The OSM name of the one street near `atp` in Czechia or Slovakia
    /// that `street` names with or without `ul.`, `ulica` or a title,
    /// or with initials for first names; see [same_czech_street]. First
    /// among the roads, then among OSM's addresses.
    pub(super) fn find_czech_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        let cell = CellID(atp.s2_cell_id);
        let same = |name: &str| same_czech_street(street, name);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, cell, same, None) {
                Ok(name) => {
                    self.counts.czech_street.fetch_add(1, Ordering::Relaxed);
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
    fn test_czech() {
        let dir = tempfile::tempdir().unwrap();
        // Plzeň, with Nepomucká street; Stankovany in Slovakia, whose
        // houses OSM numbers by `addr:place`; and Holice, whose name
        // only a street has.
        let (lat, lng) = (49.72, 13.38);
        let (slat, slng) = (49.13, 19.17);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Nepomucká", "Nepomucká"),
                    (lat, lng, "Veleslavínova", "Veleslavínova"),
                    (lat, lng, "Antona Bernoláka", "Antona Bernoláka"),
                ],
            )),
            Some(table_at(
                dir.path(),
                "neighbourhoods.table",
                &[(slat, slng, "Stankovany", "stankovany")],
            )),
        );
        let lookup = |lat, lng, country: &str, line: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:country", country), ("addr:street_address", line)],
            ))
        };
        assert_eq!(
            lookup(lat, lng, "CZ", "Nepomucká 122/10"),
            tags(&[
                ("addr:conscriptionnumber", "122"),
                ("addr:housenumber", "122/10"),
                ("addr:street", "Nepomucká"),
                ("addr:streetnumber", "10"),
            ])
        );
        assert_eq!(
            lookup(lat, lng, "CZ", "Nepomucká 12"),
            tags(&[("addr:housenumber", "12"), ("addr:street", "Nepomucká")])
        );
        assert_eq!(
            lookup(lat, lng, "CZ", "Veleslavínova č.p. 293"),
            tags(&[
                ("addr:conscriptionnumber", "293"),
                ("addr:housenumber", "293"),
                ("addr:street", "Veleslavínova"),
            ])
        );
        assert_eq!(
            lookup(slat, slng, "SK", "Stankovany 133"),
            tags(&[
                ("addr:conscriptionnumber", "133"),
                ("addr:housenumber", "133"),
                ("addr:place", "Stankovany"),
            ])
        );
        assert_eq!(
            lookup(slat, slng, "SK", "Stankovany, Stankovany 133"),
            tags(&[
                ("addr:conscriptionnumber", "133"),
                ("addr:housenumber", "133"),
                ("addr:place", "Stankovany"),
            ])
        );
        assert_eq!(
            lookup(slat, slng, "SK", "133, 03492 Stankovany"),
            tags(&[
                ("addr:conscriptionnumber", "133"),
                ("addr:housenumber", "133"),
                ("addr:place", "Stankovany"),
            ])
        );
        assert_eq!(
            lookup(lat, lng, "CZ", "A. Bernoláka 55"),
            tags(&[
                ("addr:housenumber", "55"),
                ("addr:street", "Antona Bernoláka")
            ])
        );
        assert_eq!(
            lookup(lat, lng, "CZ", "Nepomucká ul. 5"),
            tags(&[("addr:housenumber", "5"), ("addr:street", "Nepomucká")])
        );
        assert_eq!(
            lookup(lat, lng, "CZ", "Praha 10, Záběhlice, Nepomucká 3328/46"),
            tags(&[
                ("addr:conscriptionnumber", "3328"),
                ("addr:housenumber", "3328/46"),
                ("addr:street", "Nepomucká"),
                ("addr:streetnumber", "46"),
            ])
        );
        // A postcode before the town is no house number.
        assert_eq!(
            lookup(slat, slng, "SK", "03492 Stankovany, Nepomucká 5"),
            Lookup::NoStreet
        );
        // Not where OSM's addresses don't use the village's name.
        assert_eq!(lookup(lat, lng, "CZ", "Holice 457"), Lookup::NoStreet);
        // Not outside Czechia and Slovakia.
        assert_eq!(lookup(slat, slng, "PL", "Stankovany 133"), Lookup::NoStreet);
        assert_eq!(
            lookup(lat, lng, "PL", "Nepomucká 122/10"),
            tags(&[("addr:housenumber", "122/10"), ("addr:street", "Nepomucká")])
        );
        let p = place(
            slat,
            slng,
            &[
                ("addr:country", "SK"),
                ("addr:street_address", "Stankovany č. p. 133"),
            ],
        );
        let address = streets.address(&p, None::<std::iter::Empty<(&str, &str)>>);
        assert_eq!(
            address.map(|a| (a.tags.len(), a.unparsed)),
            Some((3, Vec::new())),
            "č. p. counts as understood"
        );
        let c = &streets.counts;
        assert_eq!(c.czech_place.load(Ordering::Relaxed), 4);
        assert_eq!(c.czech_numbers.load(Ordering::Relaxed), 2);
        assert_eq!(c.czech_tail.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn test_czech_house_numbers() {
        let dir = tempfile::tempdir().unwrap();
        // Bratislava, with Kláštorná ulica and Hlavná, whose numbers
        // OSM's addresses there give, and Nepomucká, whose OSM
        // addresses have only one number.
        let (lat, lng) = (48.14, 17.11);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Kláštorná ulica", "Kláštorná ulica"),
                    (lat, lng, "Hlavná", "Hlavná"),
                    (lat, lng, "Krnovská", "Krnovská"),
                    (lat, lng, "Nepomucká", "Nepomucká"),
                ],
            )),
            None,
        )
        .with_house_numbers(Some(table_at(
            dir.path(),
            "house-numbers.table",
            &[
                (lat, lng, "Kláštorná ulica", "18/5"),
                (lat, lng, "Kláštorná ulica", "20/7a"),
                (lat, lng, "Kláštorná ulica", "5/9"),
                (lat, lng, "Hlavná", "695/2"),
                (lat, lng, "Hlavná", "701/2"),
                (lat, lng, "Hlavná", "33/33"),
                (lat, lng, "Krnovská", "669/218"),
                (lat + 0.1, lng, "Kláštorná ulica", "40/41"),
            ],
        )));
        let lookup = |line: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:country", "SK"), ("addr:street_address", line)],
            ))
        };
        let both = |street: &str, c: &str, s: &str| {
            Lookup::Found(vec![
                ("addr:conscriptionnumber".to_string(), c.to_string()),
                ("addr:housenumber".to_string(), format!("{c}/{s}")),
                ("addr:street".to_string(), street.to_string()),
                ("addr:streetnumber".to_string(), s.to_string()),
            ])
        };
        let single =
            |street: &str, n: &str| tags(&[("addr:housenumber", n), ("addr:street", street)]);
        // The street number, or the conscription number, of one house.
        assert_eq!(
            lookup("Kláštorná ulica 7a"),
            both("Kláštorná ulica", "20", "7a")
        );
        assert_eq!(
            lookup("Kláštorná ulica 7A"),
            both("Kláštorná ulica", "20", "7a")
        );
        assert_eq!(
            lookup("Kláštorná ulica 20"),
            both("Kláštorná ulica", "20", "7a")
        );
        assert_eq!(lookup("Hlavná 695"), both("Hlavná", "695", "2"));
        assert_eq!(lookup("Hlavná 33"), both("Hlavná", "33", "33"));
        // One house's street number and another's conscription number.
        assert_eq!(lookup("Kláštorná ulica 5"), single("Kláštorná ulica", "5"));
        // The street number of two houses.
        assert_eq!(lookup("Hlavná 2"), single("Hlavná", "2"));
        // After `č.p.`, only the conscription number.
        assert_eq!(
            lookup("Kláštorná ulica č.p. 5"),
            tags(&[
                ("addr:conscriptionnumber", "5"),
                ("addr:housenumber", "5/9"),
                ("addr:street", "Kláštorná ulica"),
                ("addr:streetnumber", "9"),
            ])
        );
        // Not on another street, nor far away, nor unknown.
        assert_eq!(lookup("Nepomucká 5"), single("Nepomucká", "5"));
        assert_eq!(
            lookup("Kláštorná ulica 41"),
            single("Kláštorná ulica", "41")
        );
        assert_eq!(
            lookup("Kláštorná ulica 99"),
            single("Kláštorná ulica", "99")
        );
        // Swapped, but not if OSM has them as written.
        assert_eq!(lookup("Krnovská 218/669"), both("Krnovská", "669", "218"));
        assert_eq!(lookup("Krnovská 669/218"), both("Krnovská", "669", "218"));
        assert_eq!(
            lookup("Kláštorná ulica 9/5"),
            both("Kláštorná ulica", "5", "9")
        );
        assert_eq!(lookup("Hlavná 2/695"), both("Hlavná", "695", "2"));
        let c = &streets.counts;
        assert_eq!(c.czech_other_number.load(Ordering::Relaxed), 6);
        assert_eq!(c.czech_number_ambiguous.load(Ordering::Relaxed), 1);
        assert_eq!(c.czech_swapped.load(Ordering::Relaxed), 3);
        // Not outside Czechia and Slovakia.
        assert_eq!(
            streets.lookup(&place(
                lat,
                lng,
                &[
                    ("addr:country", "AT"),
                    ("addr:street_address", "Hlavná 695")
                ],
            )),
            single("Hlavná", "695")
        );
    }
}
