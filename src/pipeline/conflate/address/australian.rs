//! Address lookups for Australia, as methods of [Streets]; see [super]
//! for how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The address of `atp` in Australia from the first of
    /// [australian_splits] whose street is found: a street and house
    /// number after a shop, unit or shopping centre, or before the
    /// suburb, state and postcode, or a street alone. The state,
    /// postcode and `Australia` after the street go into `used`. `None`
    /// otherwise, with `used` left empty.
    pub(super) fn lookup_australian<'p>(
        &self,
        atp: &Place,
        line: Option<&'p str>,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let line = line?;
        if !in_country(atp, "AU") {
            return None;
        }
        for split in australian_splits(line) {
            used.clear();
            let AustralianSplit {
                street,
                housenumber,
                understood,
            } = split;
            let parts = match housenumber {
                Some(housenumber) => Parts::Street(street, housenumber),
                None => Parts::StreetOnly(street),
            };
            let lookup = self.lookup_parts(atp, parts, used);
            if matches!(lookup, Lookup::Found(_)) {
                used.extend(understood);
                self.counts.australian_split.fetch_add(1, Ordering::Relaxed);
                if housenumber.is_none() {
                    self.counts
                        .australian_street_only
                        .fetch_add(1, Ordering::Relaxed);
                }
                return Some(lookup);
            }
        }
        used.clear();
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table};

    #[test]
    fn test_australian() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (-27.47, 153.02); // Brisbane
        let roads = [
            "Creek Road",
            "Kent Way",
            "Miller Street",
            "Murray Street",
            "High Street",
            "Simpson Road",
            "Benjamin Way",
            "Deviation Road",
            "Horton Street",
            "Princes Highway",
            "Hampton Street",
        ];
        let rows: Vec<(f64, f64, &str, &str)> = roads.iter().map(|n| (lat, lng, *n, *n)).collect();
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let address = |line: &str| {
            let atp = place(
                lat,
                lng,
                &[("addr:country", "AU"), ("addr:street_address", line)],
            );
            let a = streets
                .address(&atp, None::<std::iter::Empty<_>>)
                .expect("found");
            let tag = |key: &str| {
                a.tags
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone())
            };
            let unparsed: Vec<String> = a.unparsed.iter().map(|u| u.text.clone()).collect();
            (
                tag("addr:street"),
                tag("addr:housenumber"),
                tag("addr:unit"),
                unparsed,
            )
        };
        let s = |v: &str| Some(v.to_string());
        let found = |street, number: Option<&str>, unit: Option<&str>, unparsed: &[&str]| {
            (
                s(street),
                number.map(str::to_string),
                unit.map(str::to_string),
                unparsed.iter().map(|u| u.to_string()).collect::<Vec<_>>(),
            )
        };
        assert_eq!(
            address("Shop 1122, Westfield Shopping Centre 1151 Creek Rd"),
            found(
                "Creek Road",
                Some("1151"),
                Some("Shop 1122"),
                &["Westfield Shopping Centre"]
            )
        );
        assert_eq!(
            address("Unit 7/24 Kent Way"),
            found("Kent Way", Some("24"), Some("Unit 7"), &[])
        );
        assert_eq!(
            address("Tenancy 1, 100 Miller Street"),
            found("Miller Street", Some("100"), Some("Tenancy 1"), &[])
        );
        assert_eq!(
            address("95 Murray St Gawler SA 5118 Australia"),
            found("Murray Street", Some("95"), None, &["Gawler"])
        );
        assert_eq!(
            address("Shop T40/533-555 High Street"),
            found("High Street", Some("533-555"), Some("Shop T40"), &[])
        );
        // `4/70` is unit 4 at number 70, but `163/165` a range.
        assert_eq!(
            address("4/70 Simpson Rd"),
            found("Simpson Road", Some("70"), Some("4"), &[])
        );
        assert_eq!(
            address("163/165, Hampton Street"),
            found("Hampton Street", Some("163/165"), None, &[])
        );
        assert_eq!(
            address("Shop 39A, Benjamin Way"),
            found("Benjamin Way", None, Some("Shop 39A"), &[])
        );
        assert_eq!(
            address("Lot 85 Deviation Road"),
            found("Deviation Road", None, None, &["Lot 85"])
        );
        assert_eq!(
            address("Shop 47/48 Port Central S/C 40 to 42 Horton Street"),
            found(
                "Horton Street",
                Some("40-42"),
                Some("Shop 47"),
                &["48 Port Central S/C"]
            )
        );
        assert_eq!(
            address("391 395 Princes Highway"),
            found("Princes Highway", Some("391-395"), None, &[])
        );
        assert_eq!(streets.counts.australian_split.load(Ordering::Relaxed), 9);
        assert_eq!(
            streets
                .counts
                .australian_street_only
                .load(Ordering::Relaxed),
            2
        );
        assert_eq!(streets.counts.australian_unit.load(Ordering::Relaxed), 1);
    }
}
