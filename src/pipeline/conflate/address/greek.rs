//! Address lookups for Greece, as methods of [Streets]; see [super] for
//! how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The address of a Greek line that names two streets at a corner,
    /// joined by `&` or `και` (*and*), split into `street` and
    /// `housenumber` as `Ηρώων Πολυτεχνείου 59 & Γλάδστωνος` and `2`,
    /// or `Σοφοκλέους & Βικέλα` and `1`. With a number on both
    /// streets, the address is on the first; with one number, on the
    /// street that it follows, as OSM's addresses mostly have it. The
    /// other street is `addr:street:corner` if OSM has it nearby. None
    /// if the line isn't in Greece or has no such join, or if OSM has
    /// no such street nearby. Tried only once the whole name isn't a
    /// street, since some are, such as `Καραολή και Δημητρίου`.
    pub(super) fn lookup_greek_corner(
        &self,
        atp: &Place,
        street: &str,
        housenumber: &str,
    ) -> Option<Lookup> {
        if !greek_rules(atp) {
            return None;
        }
        let (left, right) = [
            " & ", "&", " και ", " ΚΑΙ ", " Και ", " kai ", " KAI ", " and ",
        ]
        .iter()
        .find_map(|j| street.split_once(j))
        .map(|(l, r)| (l.trim(), r.trim()))
        .filter(|(l, r)| !l.is_empty() && !r.is_empty())?;
        let (main, number, cross) = match split_street_address(left) {
            SplitAddress::Street {
                street: s,
                housenumber: h,
            } if left.ends_with(h) => (s, h, right),
            _ => (right, housenumber, left),
        };
        let name = self.find_street(atp, main).ok()?;
        self.counts.greek_corner.fetch_add(1, Ordering::Relaxed);
        let mut tags = vec![
            ("addr:housenumber".to_string(), osm_housenumber(atp, number)),
            ("addr:street".to_string(), name.to_string()),
        ];
        if let Ok(cross) = self.find_street(atp, cross)
            && cross != name
        {
            tags.push(("addr:street:corner".to_string(), cross.to_string()));
        }
        Some(Lookup::Found(tags))
    }

    /// The OSM name of the one street near `atp` in Greece that
    /// `street` names in another way, as AllThePlaces writes Greek
    /// addresses: with or without `Λεωφόρος` (`Λεωφ. Κηφισίας` for
    /// `Κηφισίας`), in another case (`Εγνατίας` for `Εγνατία`), with
    /// a first name as an initial or left out (`Μ. Καραολή` for
    /// `Μιχαήλ Καραολή`), or in Latin letters (`OMIROU` for `Ομήρου`);
    /// see [same_greek_street]. The names that fit must all be one
    /// street, as `Λεωφόρος Κηφισίας` and `Κηφισίας` are; then the
    /// spelling of OSM's addresses nearby wins, as in [Self::find_in].
    /// First among the roads, then among OSM's addresses. See "Greece"
    /// in `docs/notes/2026-12-11-address-formats.md`.
    pub(super) fn find_greek(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if !greek_rules(atp) {
            return Err(Lookup::NoStreet);
        }
        let Some(wanted) = greek_key(street) else {
            return Err(Lookup::NoStreet);
        };
        let cell = CellID(atp.s2_cell_id);
        let alike = |a: &str, b: &str| match (greek_key(a), greek_key(b)) {
            (Some(a), Some(b)) => same_greek_street(&a, &b),
            _ => false,
        };
        // First the names with as many words, so that `Ακτής Μιαούλη`
        // is `Ακτή Μιαούλη` and not `Μιαούλη`; then those with words
        // left out on one side.
        let strict = |name: &str| greek_key(name).is_some_and(|k| same_greek_street(&wanted, &k));
        let within = |name: &str| greek_key(name).is_some_and(|k| greek_street_within(&wanted, &k));
        let tiers: [&dyn Fn(&str) -> bool; 2] = [&strict, &within];
        for same in tiers {
            let mut result = Err(Lookup::NoStreet);
            for (table, addresses) in [
                (self.table.as_ref(), self.addr_streets.as_ref()),
                (self.addr_streets.as_ref(), None),
            ] {
                let Some(table) = table else { continue };
                match Self::find_in_by(table, cell, same, alike, addresses) {
                    Ok(name) => {
                        self.counts.greek.fetch_add(1, Ordering::Relaxed);
                        return Ok(name);
                    }
                    Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                    Err(_) => {}
                }
            }
            if result.is_err() && !matches!(result, Err(Lookup::NoStreet)) {
                return result;
            }
        }
        Err(Lookup::NoStreet)
    }

    /// The OSM name of the one road near `atp` in Greece that `road`, a
    /// road between towns as an address on a road and kilometre names
    /// it, is: `ΕΟ Καρδίτσας - Αθηνών` for `Εθνική Οδός Καρδίτσας -
    /// Αθήνας`, `ΑΘΗΝΩΝ-ΘΕΣΣΑΛΟΝΙΚΗΣ` for `Αθήνα - Θεσσαλονίκη -
    /// Εύζωνοι`, `Π.Ε.Ο. Κορίνθου - Πατρών` for `Παλαιά Εθνική Οδός
    /// Πατρών - Κορίνθου`; see [greek_road_key]. As in
    /// [Self::find_greek], first the names with the same towns, then
    /// those with more; first among the roads, then among OSM's
    /// addresses.
    pub(super) fn find_greek_road(&self, atp: &Place, road: &str) -> Result<&'a str, Lookup> {
        if !greek_rules(atp) {
            return Err(Lookup::NoStreet);
        }
        let Some(wanted) = greek_road_key(road) else {
            return Err(Lookup::NoStreet);
        };
        let cell = CellID(atp.s2_cell_id);
        let alike = |a: &str, b: &str| match (greek_road_key(a), greek_road_key(b)) {
            (Some(a), Some(b)) => same_greek_road(&a, &b),
            _ => false,
        };
        let strict =
            |name: &str| greek_road_key(name).is_some_and(|k| same_greek_road(&wanted, &k));
        let within =
            |name: &str| greek_road_key(name).is_some_and(|k| greek_road_within(&wanted, &k));
        let tiers: [&dyn Fn(&str) -> bool; 2] = [&strict, &within];
        for same in tiers {
            let mut result = Err(Lookup::NoStreet);
            for (table, addresses) in [
                (self.table.as_ref(), self.addr_streets.as_ref()),
                (self.addr_streets.as_ref(), None),
            ] {
                let Some(table) = table else { continue };
                match Self::find_in_by(table, cell, same, alike, addresses) {
                    Ok(name) => {
                        self.counts.greek_road.fetch_add(1, Ordering::Relaxed);
                        return Ok(name);
                    }
                    Err(Lookup::Ambiguous) => result = Err(Lookup::Ambiguous),
                    Err(_) => {}
                }
            }
            if result.is_err() && !matches!(result, Err(Lookup::NoStreet)) {
                return result;
            }
        }
        Err(Lookup::NoStreet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table, table_at, tags};

    #[test]
    fn test_lookup_greek() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (37.98, 23.73); // Athens
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Λεωφόρος Κηφισίας", "Λεωφόρος Κηφισίας"),
                    (lat, lng, "Εγνατία", "Εγνατία"),
                    (lat, lng, "Μιχαήλ Καραολή", "Μιχαήλ Καραολή"),
                    (lat, lng, "Ομήρου", "Ομήρου"),
                    (lat, lng, "Ακτή Μιαούλη", "Ακτή Μιαούλη"),
                    (lat, lng, "Μιαούλη", "Μιαούλη"),
                    (lat, lng, "Ηρώων Πολυτεχνείου", "Ηρώων Πολυτεχνείου"),
                    (lat, lng, "Γλάδστωνος", "Γλάδστωνος"),
                    (lat, lng, "Σοφοκλέους", "Σοφοκλέους"),
                    (lat, lng, "Βικέλα", "Βικέλα"),
                    (lat, lng, "Πάροδος Ούλαφ Πάλμε", "Πάροδος Ούλαφ Πάλμε"),
                    (lat, lng, "Λέρου", "Λέρου"),
                    (lat, lng, "Αγίου Γεωργίου", "Αγίου Γεωργίου"),
                    (lat, lng, "Σπάρτης", "Σπάρτης"),
                    (lat, lng, "Λεωνίδου", "Λεωνίδου"),
                    (lat, lng, "Πατησίων", "Πατησίων"),
                    (lat, lng, "Κωνσταντίνου Καραμανλή", "Κωνσταντίνου Καραμανλή"),
                    (
                        lat,
                        lng,
                        "Εθνική Οδός Καρδίτσας - Αθήνας",
                        "Εθνική Οδός Καρδίτσας - Αθήνας",
                    ),
                    (
                        lat,
                        lng,
                        "Αθήνα - Θεσσαλονίκη - Εύζωνοι",
                        "Αθήνα - Θεσσαλονίκη - Εύζωνοι",
                    ),
                ],
            )),
            None,
        )
        .with_addr_streets(Some(table_at(
            dir.path(),
            "addr-streets.table",
            // OSM's addresses on the avenue leave out `Λεωφόρος`.
            &[(lat, lng, "Κηφισίας", "Κηφισίας")],
        )));
        let lookup = |line: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:street", line), ("addr:country", "GR")],
            ))
        };
        let found =
            |hn: &str, street: &str| tags(&[("addr:housenumber", hn), ("addr:street", street)]);
        // `ΚΗΦΙΣΙΑΣ` lowercases to `κηφισιασ`, with a final `σ`.
        assert_eq!(
            lookup("ΛΕΩΦ. ΚΗΦΙΣΙΑΣ 142"),
            found("142", "Λεωφόρος Κηφισίας")
        );
        assert_eq!(lookup("Εγνατίας 156"), found("156", "Εγνατία"));
        assert_eq!(lookup("Μ. Καραολή 48"), found("48", "Μιχαήλ Καραολή"));
        assert_eq!(lookup("Καραολή 48"), found("48", "Μιχαήλ Καραολή"));
        assert_eq!(lookup("OMIROU 69"), found("69", "Ομήρου"));
        assert_eq!(lookup("Πειραιώς 76Α"), Lookup::NoStreet);
        assert_eq!(lookup("Ομήρου 76Α"), found("76Α", "Ομήρου"));
        assert_eq!(lookup("Ακτής Μιαούλη 65"), found("65", "Ακτή Μιαούλη"));
        assert_eq!(lookup("ΟΥΛΑΦ ΠΑΛΜΕ 49"), Lookup::NoStreet);
        assert_eq!(
            lookup("Ηρώων Πολυτεχνείου 59 & Γλάδστωνος 2"),
            tags(&[
                ("addr:housenumber", "59"),
                ("addr:street", "Ηρώων Πολυτεχνείου"),
                ("addr:street:corner", "Γλάδστωνος"),
            ])
        );
        assert_eq!(
            lookup("ΣΟΦΟΚΛΕΟΥΣ & ΒΙΚΕΛΑ 1"),
            tags(&[
                ("addr:housenumber", "1"),
                ("addr:street", "Βικέλα"),
                ("addr:street:corner", "Σοφοκλέους"),
            ])
        );
        assert_eq!(streets.counts.greek_corner.load(Ordering::Relaxed), 2);

        // https://github.com/brawer/osmdiffs/issues/1311
        let milestone =
            |km: &str, street: &str| tags(&[("addr:milestone", km), ("addr:street", street)]);
        assert_eq!(
            lookup("5ο χλμ ΕΟ Καρδίτσας - Αθηνών"),
            milestone("5", "Εθνική Οδός Καρδίτσας - Αθήνας")
        );
        assert_eq!(
            lookup("110 ΧΛΜ ΑΘΗΝΩΝ-ΘΕΣΣΑΛΟΝΙΚΗΣ"),
            milestone("110", "Αθήνα - Θεσσαλονίκη - Εύζωνοι")
        );
        assert_eq!(
            lookup("Nat.Road Karditsas-Athinon 5th km."),
            milestone("5", "Εθνική Οδός Καρδίτσας - Αθήνας")
        );
        assert_eq!(streets.counts.greek_road.load(Ordering::Relaxed), 3);
        // `addr:street` and `addr:housenumber` apart.
        let apart = streets.lookup(&place(
            lat,
            lng,
            &[
                ("addr:street", "Ε.Ο. Καρδίτσας - Αθηνών"),
                ("addr:housenumber", "4,5 χλμ"),
                ("addr:country", "GR"),
            ],
        ));
        assert_eq!(apart, milestone("4.5", "Εθνική Οδός Καρδίτσας - Αθήνας"));
        // A town after the house number, a corner after it, and a
        // number glued to the street.
        assert_eq!(lookup("ΛΕΡΟΥ 9 ΠΕΡΙΣΤΕΡΙ"), found("9", "Λέρου"));
        assert_eq!(
            lookup("Αγίου Γεωργίου 9 και Σπάρτης"),
            tags(&[
                ("addr:housenumber", "9"),
                ("addr:street", "Αγίου Γεωργίου"),
                ("addr:street:corner", "Σπάρτης"),
            ])
        );
        assert_eq!(
            lookup("ΚΩΝ/ΝΟΥ ΚΑΡΑΜΑΝΛΗ146"),
            found("146", "Κωνσταντίνου Καραμανλή")
        );
        // A town before the street, and the street's other name in
        // brackets.
        assert_eq!(lookup("ΛΑΜΙΑ - ΛΕΩΝΙΔΟΥ 9"), found("9", "Λεωνίδου"));
        assert_eq!(
            lookup("28ης Οκτωβρίου (Πατησίων) 107"),
            found("107", "Πατησίων")
        );

        // Cyprus writes its addresses the same way, but Turkey doesn't.
        let lookup_in = |country: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:street", "Εγνατίας 156"), ("addr:country", country)],
            ))
        };
        assert_eq!(lookup_in("CY"), found("156", "Εγνατία"));
        assert_eq!(lookup_in("TR"), Lookup::NoStreet);
    }
}
