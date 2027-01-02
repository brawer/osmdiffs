//! Address lookups for the Netherlands, Belgium and Luxembourg, as
//! methods of [Streets]; see [super] for how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The address of `atp` in the Netherlands, Belgium or Luxembourg
    /// from the first of [benelux_splits] whose street is found. The text that the split understood besides the street and number
    /// goes into `used`. `None` otherwise, with `used` left empty.
    pub(super) fn lookup_benelux<'p>(
        &self,
        atp: &Place,
        line: Option<&'p str>,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let line = line?;
        if !in_benelux(atp) {
            return None;
        }
        for split in benelux_splits(line) {
            used.clear();
            let lookup =
                self.lookup_parts(atp, Parts::Street(split.street, split.housenumber), used);
            if matches!(lookup, Lookup::Found(_)) {
                used.extend(split.understood);
                self.counts.benelux_split.fetch_add(1, Ordering::Relaxed);
                return Some(lookup);
            }
        }
        used.clear();
        None
    }

    /// The OSM name of the one street near `atp` in the Netherlands,
    /// Belgium or Luxembourg that `street` names in another way, as
    /// [BeneluxKey] compares names: first the same name
    /// ([BeneluxKey::same]: `Burg. Keyzerweg` for `Burgemeester
    /// Keijzerweg`, `2e Nassaustraat` for `Tweede Nassaustraat`,
    /// `Colijnstraat` for `Burgemeester Colijnstraat`), then with a
    /// joining letter before the street type ([BeneluxKey::same_stem]:
    /// `Stationstraat` for `Stationsstraat`), then without a first name
    /// ([BeneluxKey::same_but_one]: `Dansaertlaan` for `Robert
    /// Dansaertlaan`). A Belgian OSM name in two languages
    /// (`Wezembeeklaan - Avenue de Wezembeek`) fits if either half
    /// does. Each step only
    /// if just one street nearby fits; first among the roads, then
    /// among OSM's addresses.
    pub(super) fn find_benelux_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        let Some(wanted) = BeneluxKey::new(street) else {
            return Err(Lookup::NoStreet);
        };
        let cell = CellID(atp.s2_cell_id);
        let fits: [&dyn Fn(&BeneluxKey) -> bool; 3] = [
            &|osm| wanted.same(osm),
            &|osm| wanted.same_stem(osm),
            &|osm| wanted.same_but_one(osm),
        ];
        let mut result = Err(Lookup::NoStreet);
        for fit in fits {
            let same = |name: &str| {
                bilingual_names(name).any(|n| BeneluxKey::new(n).is_some_and(|k| fit(&k)))
            };
            for table in [self.table.as_ref(), self.addr_streets.as_ref()]
                .into_iter()
                .flatten()
            {
                match Self::find_in(table, cell, same, None) {
                    Ok(name) => {
                        self.counts.benelux_street.fetch_add(1, Ordering::Relaxed);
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table};

    #[test]
    fn test_benelux() {
        let dir = tempfile::tempdir().unwrap();
        // Amsterdam, Brussels, and Munich for a place outside the
        // Benelux countries.
        let (ams, bru, muc) = ((52.37, 4.9), (50.85, 4.35), (48.14, 11.58));
        let mut rows = Vec::new();
        for (lat, lng) in [ams, muc] {
            for name in [
                "Burgemeester Keijzerweg",
                "Tweede Nassaustraat",
                "Stationsstraat",
                "Dorpsstraat",
                "Rijksweg A2",
                "Plein 1969",
                "Stationsplein",
                "Kanariestraat",
                "Nieuwe Kerkstraat",
            ] {
                rows.push((lat, lng, name, name));
            }
        }
        for name in [
            "Luikersteenweg",
            "Wezembeeklaan - Avenue de Wezembeek",
            "Rue du Bailli",
            "Robert Dansaertlaan",
        ] {
            rows.push((bru.0, bru.1, name, name));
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
            let unit = tag("addr:unit");
            let unit = if unit.is_empty() {
                String::new()
            } else {
                format!(" unit={unit}")
            };
            (
                format!("{} {}{unit}", tag("addr:street"), tag("addr:housenumber")),
                unparsed,
            )
        };
        let s = |v: &str| (v.to_string(), Vec::<String>::new());
        assert_eq!(
            address(ams, "Burg. Keyzerweg 2"),
            s("Burgemeester Keijzerweg 2")
        );
        assert_eq!(
            address(ams, "2e Nassaustraat 23"),
            s("Tweede Nassaustraat 23")
        );
        assert_eq!(address(ams, "Stationstraat 120"), s("Stationsstraat 120"));
        assert_eq!(address(ams, "Dorpsstraat 37 37"), s("Dorpsstraat 37"));
        assert_eq!(address(ams, "Dorpsstraat 230 230 A"), s("Dorpsstraat 230A"));
        assert_eq!(address(ams, "Rijksweg A2 75"), s("Rijksweg A2 75"));
        assert_eq!(address(ams, "Plein 1969 1"), s("Plein 1969 1"));
        assert_eq!(address(ams, "Stationsplein-138"), s("Stationsplein 138"));
        assert_eq!(
            address(ams, "Kanariestraat 15 Zwart"),
            ("Kanariestraat 15".to_string(), vec!["Zwart".to_string()])
        );
        // Near number 15, not at it; and another street.
        assert_eq!(address(ams, "Kanariestraat 15 NABIJ").0, "");
        assert_eq!(address(ams, "Kerkstraat 1").0, "");
        assert_eq!(
            address(bru, "Luikersteenweg 151 bus 25"),
            s("Luikersteenweg 151 unit=25")
        );
        assert_eq!(
            address(bru, "Avenue de Wezembeek 93"),
            s("Wezembeeklaan - Avenue de Wezembeek 93")
        );
        assert_eq!(address(bru, "Rue De Bailli 5"), s("Rue du Bailli 5"));
        // A letter before the street, joined to the number.
        assert_eq!(address(bru, "24 A rue du Bailli"), s("Rue du Bailli 24A"));
        assert_eq!(address(bru, "24 rue du Bailli"), s("Rue du Bailli 24"));
        assert_eq!(address(bru, "Dansaertlaan 2"), s("Robert Dansaertlaan 2"));
        // Not outside the Benelux countries.
        assert_eq!(address(muc, "Kanariestraat 15 Zwart").0, "");
        assert_eq!(address(muc, "Dorpsstraat 37 37").0, "");
        let c = &streets.counts;
        assert_eq!(c.benelux_street.load(Ordering::Relaxed), 6);
        assert_eq!(c.benelux_split.load(Ordering::Relaxed), 8);
    }

    /// A warning that a Benelux split finds goes to `warnings`, and is
    /// not left among the tags, as `\0warning` was in v0.10.3 for
    /// `W. DE ZWIJGERLAAN 62 NOORD` in Leiden.
    #[test]
    fn test_benelux_warning_not_in_tags() {
        let dir = tempfile::tempdir().unwrap();
        let leiden = (52.16, 4.49);
        let rows = [(
            leiden.0,
            leiden.1,
            "Willem de Zwijgerlaan",
            "Willem de Zwijgerlaan",
        )];
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let a = streets
            .address(
                &place(
                    leiden.0,
                    leiden.1,
                    &[("addr:street_address", "W. DE ZWIJGERLAAN 62 NOORD")],
                ),
                None::<std::iter::Empty<_>>,
            )
            .expect("found");
        assert!(
            a.tags.iter().all(|(k, _)| k.starts_with("addr:")),
            "{:?}",
            a.tags
        );
        assert!(
            a.tags
                .iter()
                .any(|(k, v)| k == "addr:street" && v == "Willem de Zwijgerlaan"),
            "{:?}",
            a.tags
        );
        assert_eq!(
            a.warnings
                .iter()
                .map(|w| w.code.as_str())
                .collect::<Vec<_>>(),
            [DIRECTION_DIFFERS]
        );
    }
}
