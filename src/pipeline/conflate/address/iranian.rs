//! Address lookups for Iran, as methods of [Streets]; see [super] for
//! how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The address of `atp` in Iran from the Persian `line`, as
    /// [iranian_address] takes it apart: the street the place is on, as
    /// OSM names it nearby, with the house number after `پلاک` if any.
    /// `None` if no street is found, with `used` left empty.
    pub(super) fn lookup_iranian<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        if !has_arabic(line) {
            return None;
        }
        let address = iranian_address(line)?;
        let street = self.find_iranian_street(atp, &address.street).ok()?;
        self.counts.iranian_street.fetch_add(1, Ordering::Relaxed);
        used.push(address.text);
        let mut tags = Vec::new();
        if let Some(housenumber) = address.housenumber {
            self.counts
                .iranian_housenumber
                .fetch_add(1, Ordering::Relaxed);
            used.push(housenumber);
            let ascii: String = housenumber
                .chars()
                .filter_map(crate::matchers::address::persian_fold_char)
                .collect();
            tags.push(("addr:housenumber".to_string(), osm_housenumber(atp, &ascii)));
        }
        tags.push(("addr:street".to_string(), street.to_string()));
        Some(Lookup::Found(tags))
    }

    /// The OSM street nearby that is the Persian `street`: as
    /// [Self::find_street] finds it, or else the one closest by
    /// [iranian_street_distance] among the streets and the
    /// `addr:street`s nearby, if no other is as close.
    pub(super) fn find_iranian_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        match self.find_street(atp, street) {
            Err(Lookup::NoStreet) => {}
            found => return found,
        }
        let wanted = match_key(street);
        let cell = CellID(atp.s2_cell_id);
        // The closest distance, and the names at it, with their keys.
        let mut best: Option<(u8, Vec<(&'a str, &'a str)>)> = None;
        let tables = [self.table.as_ref(), self.addr_streets.as_ref()];
        for table in tables.into_iter().flatten() {
            for candidate in table.near_cell(cell) {
                let Some(d) = iranian_street_distance(&wanted, candidate.match_name) else {
                    continue;
                };
                match &mut best {
                    Some((b, _)) if d > *b => {}
                    Some((b, names)) if d == *b => {
                        if !names.iter().any(|(n, _)| *n == candidate.name) {
                            names.push((candidate.name, candidate.match_name));
                        }
                    }
                    _ => best = Some((d, vec![(candidate.name, candidate.match_name)])),
                }
            }
            // A street wins over the `addr:street`s.
            if best.is_some() {
                break;
            }
        }
        let Some((_, names)) = best else {
            return Err(Lookup::NoStreet);
        };
        let (first, first_key) = names[0];
        if names.iter().all(|(_, k)| *k == first_key) {
            self.counts.iranian_loose.fetch_add(1, Ordering::Relaxed);
            Ok(first)
        } else {
            Err(Lookup::Ambiguous)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table};

    #[test]
    fn test_iranian() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (35.70, 51.40); // Tehran
        let roads = [
            "خیابان معلم",
            "میدان امام حسین",
            "شهید بهشتی",
            "بلوار جام جم",
            "میدان فرهنگیان",
            "خیابان ۱۷ شهریور",
            "بلوار امام خمینی",
            "خیابان حافظ",
            "بلوار حافظ",
        ];
        let rows: Vec<(f64, f64, &str, &str)> = roads.iter().map(|n| (lat, lng, *n, *n)).collect();
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let address = |line: &str| {
            let atp = place(lat, lng, &[("addr:country", "IR"), ("addr:full", line)]);
            let a = streets.address(&atp, None::<std::iter::Empty<_>>)?;
            let tag = |key: &str| {
                a.tags
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone())
            };
            let unparsed: Vec<String> = a.unparsed.iter().map(|u| u.text.clone()).collect();
            Some((tag("addr:street"), tag("addr:housenumber"), unparsed))
        };
        let found = |street: &str, number: Option<&str>, unparsed: &[&str]| {
            Some((
                Some(street.to_string()),
                number.map(str::to_string),
                unparsed.iter().map(|u| u.to_string()).collect::<Vec<_>>(),
            ))
        };
        assert_eq!(
            address("میدان امام حسین، خیابان معلم، جنب آموزشگاه شاهد"),
            found(
                "خیابان معلم",
                None,
                &["میدان امام حسین", "جنب آموزشگاه شاهد"]
            )
        );
        assert_eq!(
            address("خیابان بهشتی، نبش کوچه 7، پلاک ۱۲۶"),
            found("شهید بهشتی", Some("126"), &["نبش کوچه 7"])
        );
        assert_eq!(
            address("خیابان جام جم، روبروی پارک جام جم"),
            found("بلوار جام جم", None, &["روبروی پارک جام جم"])
        );
        assert_eq!(
            address("ابتدای خیابان 17 شهریور"),
            found("خیابان ۱۷ شهریور", None, &[])
        );
        assert_eq!(
            address("بلوار امام خمینی بعد از مصلی امام"),
            found("بلوار امام خمینی", None, &["بعد از مصلی امام"])
        );
        // A square is no boulevard.
        assert_eq!(address("بلوار فرهنگیان").and_then(|a| a.0), None);
        assert_eq!(streets.counts.iranian_street.load(Ordering::Relaxed), 5);
        assert_eq!(
            streets.counts.iranian_housenumber.load(Ordering::Relaxed),
            1
        );
        assert_eq!(streets.counts.iranian_loose.load(Ordering::Relaxed), 2);
    }
}
