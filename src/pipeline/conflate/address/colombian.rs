//! Address lookups for Colombia, as methods of [Streets]; see [super]
//! for how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The address of `atp` in Colombia from `line`, as
    /// [split_colombian] splits it: the first split whose street is
    /// near `atp` under one of the names of [colombian_street_names].
    /// [Lookup::NoStreet] if the line splits but no street is found, so
    /// that the general rules don't take `Calle` for the street and the
    /// street's number for the house number; `None` if it doesn't
    /// split.
    pub(super) fn lookup_colombian<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let splits = split_colombian(line);
        if splits.is_empty() {
            return None;
        }
        let mut result = Lookup::NoStreet;
        for split in &splits {
            for (k, name) in colombian_street_names(split).iter().enumerate() {
                match self.find_street(atp, name) {
                    Ok(found) => {
                        self.counts.colombian.fetch_add(1, Ordering::Relaxed);
                        if k > 0 {
                            self.counts
                                .colombian_other_name
                                .fetch_add(1, Ordering::Relaxed);
                        }
                        used.push(split.used);
                        let mut tags = vec![
                            (
                                "addr:housenumber".to_string(),
                                osm_housenumber(atp, &split.housenumber),
                            ),
                            ("addr:street".to_string(), found.to_string()),
                        ];
                        tags.sort();
                        return Some(Lookup::Found(tags));
                    }
                    Err(Lookup::Ambiguous) => result = Lookup::Ambiguous,
                    Err(_) => {}
                }
            }
        }
        self.counts
            .colombian_no_street
            .fetch_add(1, Ordering::Relaxed);
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table, tags};

    #[test]
    fn test_lookup_colombian() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (4.65, -74.06); // Bogotá
        let roads = [
            "Calle 53",
            "Carrera 8",
            "Calle 19 A",
            "Avenida Carrera 7",
            "Calle 26",
            "Carrera 43A",
            "Calle 10",
        ];
        let rows: Vec<(f64, f64, &str, &str)> = roads.iter().map(|n| (lat, lng, *n, *n)).collect();
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let lookup = |line: &str| {
            let tags = [("addr:country", "CO"), ("addr:street_address", line)];
            streets.lookup(&place(lat, lng, &tags))
        };
        let found = |street: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:street", street)])
        };
        assert_eq!(lookup("Calle 53 # 8-25"), found("Calle 53", "8-25"));
        assert_eq!(lookup("CR 8 10 06"), found("Carrera 8", "10-06"));
        assert_eq!(
            lookup("Calle 19A No. 72 - 57"),
            found("Calle 19 A", "72-57")
        );
        assert_eq!(
            lookup("Cra 7 # 153A - 08"),
            found("Avenida Carrera 7", "153A-08")
        );
        assert_eq!(
            lookup("AC 26 No. 62-47 LC 3-62"),
            found("Calle 26", "62-47")
        );
        assert_eq!(
            lookup("MANGO TESORO Cra 43A # 1A Sur-45 Local 3006"),
            found("Carrera 43A", "1A Sur-45")
        );
        // Not `calle` and `10`, as the general rules would have it.
        assert_eq!(lookup("Calle 10 # 6-17"), found("Calle 10", "6-17"));
        // Split, but no such street nearby.
        assert_eq!(lookup("Calle 99 # 52-50"), Lookup::NoStreet);
        assert_eq!(streets.counts.colombian.load(Ordering::Relaxed), 7);
        assert_eq!(
            streets.counts.colombian_other_name.load(Ordering::Relaxed),
            3
        );
        assert_eq!(
            streets.counts.colombian_no_street.load(Ordering::Relaxed),
            1
        );
    }
}
