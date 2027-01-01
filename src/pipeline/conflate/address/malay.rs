//! Address lookups for Malaysia, Singapore, Brunei and Indonesia, as
//! methods of [Streets]; see [super] for how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The address of `atp` in Malaysia, Singapore, Brunei or Indonesia
    /// from the first of [malay_splits] of `line` whose street is found:
    /// a street and house number, or a street alone. The text that the
    /// split understood besides them (`No.`, `Blk`) is understood too.
    /// `None` otherwise, with `used` left empty.
    pub(super) fn lookup_malay<'p>(
        &self,
        atp: &Place,
        line: Option<&'p str>,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let line = line?;
        if !in_malay_country(atp) {
            return None;
        }
        for split in malay_splits(line) {
            used.clear();
            let parts = match split.housenumber {
                Some(housenumber) => Parts::Street(split.street, housenumber),
                None => Parts::StreetOnly(split.street),
            };
            let lookup = self.lookup_parts(atp, parts, used);
            if matches!(lookup, Lookup::Found(_)) {
                used.extend(split.understood);
                self.counts.malay.fetch_add(1, Ordering::Relaxed);
                return Some(lookup);
            }
        }
        used.clear();
        None
    }

    /// The OSM name of the one street near `atp` in Malaysia, Singapore,
    /// Brunei or Indonesia that `street` names with other titles or
    /// initials, or in the spelling before 1972, as [same_malay_street]
    /// allows: `Jalan Jenderal Ahmad Yani` for `JL. A. YANI`. Only if
    /// just one street nearby fits, or several spellings of one; first
    /// among the roads, then among OSM's addresses. Only once the usual
    /// matching and [Self::find_shortened_street] found none.
    pub(super) fn find_malay_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if !in_malay_country(atp) {
            return Err(Lookup::NoStreet);
        }
        let cell = CellID(atp.s2_cell_id);
        let same = |name: &str| same_malay_street(street, name);
        // `Jalan KH Wahid Hasyim` and `Jalan Kyai Haji Wahid Hasyim`,
        // two spellings of one street nearby, are one.
        let alike = |a: &str, b: &str| same_malay_street(a, b) || same_malay_street(b, a);
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in_by(table, cell, same, alike, None) {
                Ok(name) => {
                    self.counts.malay_street.fetch_add(1, Ordering::Relaxed);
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
    use crate::pipeline::conflate::address::tests::{place, table};

    #[test]
    fn test_malay() {
        let dir = tempfile::tempdir().unwrap();
        // Johor Bahru, Singapore, Jakarta, and Munich for a place
        // outside the four countries.
        let (jb, sg, jkt, muc) = (
            (1.49, 103.76),
            (1.35, 103.94),
            (-6.2, 106.82),
            (48.14, 11.58),
        );
        let mut rows = Vec::new();
        for (lat, lng) in [jb, muc] {
            for name in ["Jalan Sejambak 14", "Jalan Molek 3/10", "Jalan Tun Fatimah"] {
                rows.push((lat, lng, name, name));
            }
        }
        for name in ["Teck Whye Lane", "Woodlands Street 81", "Toh Yi Drive"] {
            rows.push((sg.0, sg.1, name, name));
        }
        for name in [
            "Jalan Veteran",
            "Jalan Sambu",
            "Jalan Jenderal Ahmad Yani",
            "Jalan KH Wahid Hasyim",
            "Jalan Kyai Haji Wahid Hasyim",
        ] {
            rows.push((jkt.0, jkt.1, name, name));
        }
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let address = |at: (f64, f64), line: &str| {
            let Some(a) = streets.address(
                &place(at.0, at.1, &[("addr:street_address", line)]),
                None::<std::iter::Empty<_>>,
            ) else {
                return (String::new(), Vec::new());
            };
            let tag = |key: &str| {
                a.tags
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default()
            };
            let unparsed: Vec<String> = a.unparsed.iter().map(|u| u.text.clone()).collect();
            (
                format!("{} {}", tag("addr:street"), tag("addr:housenumber"))
                    .trim()
                    .to_string(),
                unparsed,
            )
        };
        let s = |v: &str| (v.to_string(), Vec::<String>::new());
        assert_eq!(
            address(jb, "No. 5, Jalan Sejambak 14, Taman Bukit Dahlia").0,
            "Jalan Sejambak 14 5"
        );
        assert_eq!(
            address(jb, "No 45, Ground Floor, Jalan Molek 3/10").0,
            "Jalan Molek 3/10 45"
        );
        assert_eq!(
            address(jb, "LOT 5211 JALAN TUN FATIMAH"),
            s("Jalan Tun Fatimah")
        );
        assert_eq!(
            address(sg, "Blk 26 Teck Whye Lane, #01-180").0,
            "Teck Whye Lane 26"
        );
        assert_eq!(
            address(sg, "BLK 871 WOODLANDS STREET 81 #01-292").0,
            "Woodlands Street 81 871"
        );
        assert_eq!(address(sg, "Toh Yi Dr, Hdb").0, "Toh Yi Drive");
        assert_eq!(
            address(jkt, "JL. VETERAN RT. 21 NO.393").0,
            "Jalan Veteran 393"
        );
        assert_eq!(
            address(jkt, "Jalan Sambu, Pandau Hilir, Medan Timur").0,
            "Jalan Sambu"
        );
        assert_eq!(
            address(jkt, "JL. A. YANI NO. 221, UWA-UWA").0,
            "Jalan Jenderal Ahmad Yani 221"
        );
        assert_eq!(
            address(jkt, "Jl. K.H. Wahid Hasyim, Menteng").0,
            "Jalan KH Wahid Hasyim"
        );
        // Not outside the four countries.
        assert_eq!(address(muc, "No 45, Ground Floor, Jalan Molek 3/10").0, "");
        assert_eq!(address(muc, "LOT 5211 JALAN TUN FATIMAH").0, "");
        let c = &streets.counts;
        assert_eq!(c.malay.load(Ordering::Relaxed), 8);
        assert_eq!(c.malay_street.load(Ordering::Relaxed), 2);
    }
}
