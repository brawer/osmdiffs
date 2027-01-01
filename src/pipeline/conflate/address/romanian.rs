//! Address lookups for Romania, as methods of [Streets]; see [super]
//! for how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The OSM name of the one street near `atp` in Romania that
    /// `street` names with another street type, two types or none:
    /// `Bulevardul Tudor Vladimirescu` for `Str. Tudor Vladimirescu`,
    /// `Calea lui Traian` for `Str. Calea lui Traian`, `Strada Aurel
    /// Vlaicu` for `Aurel Vlaicu`. Of the streets nearby whose name but
    /// for its type is the same ([romanian_street_core]), two with
    /// different types are two streets, and then there is no answer.
    /// First among the roads, then among OSM's addresses. If `typed`,
    /// only streets with a type in OSM: `I. C. BRATIANU`, as some
    /// addresses spell it, should not stand in for `Bulevardul Ion C.
    /// Bratianu`, which [Self::find_shortened_street] finds. A name
    /// with two types (`Str. Calea lui Traian`) only fits a street of
    /// the second. A street of the type as written comes first.
    pub(super) fn find_romanian(
        &self,
        atp: &Place,
        street: &str,
        typed: bool,
    ) -> Result<&'a str, Lookup> {
        if !in_country(atp, "RO") {
            return Err(Lookup::NoStreet);
        }
        let Some(core) = romanian_street_core(street) else {
            return Err(Lookup::NoStreet);
        };
        // `Str. Drumul Fermei` is a `Drumul`: with two types, the
        // first says what the second does.
        let types = romanian_street_types(street);
        let inner = (types.len() > 1).then(|| types[types.len() - 1]);
        let cell = CellID(atp.s2_cell_id);
        let alike = |a: &str, b: &str| {
            romanian_street_type(a) == romanian_street_type(b)
                && romanian_street_core(a) == romanian_street_core(b)
        };
        // First a street of the type as written (`Bulevardul Unirii`
        // for `Bd-ul Unirii`, though `Strada Unirii` is nearby too),
        // then of any.
        let written = types.last().copied();
        let tables = [self.table.as_ref(), self.addr_streets.as_ref()];
        for as_written in [true, false] {
            if as_written && written.is_none() {
                continue;
            }
            let same = |osm: &str| {
                let kind = romanian_street_type(osm);
                (!typed || kind.is_some())
                    && (inner.is_none() || kind == inner)
                    && (!as_written || kind == written)
                    && romanian_street_core(osm).is_some_and(|c| c == core)
            };
            for table in tables.into_iter().flatten() {
                match Self::find_in_by(table, cell, same, alike, self.addr_streets.as_ref()) {
                    Err(Lookup::NoStreet) => {}
                    found => return found,
                }
            }
        }
        Err(Lookup::NoStreet)
    }

    /// The OSM name of the one street near `atp` in Romania that
    /// `street` names, as the `addr:street` of a single OSM address in
    /// the single-address-street index, with the same name but for its
    /// types ([romanian_street_core]), and the type of `street`, or
    /// its second: `Strada Kossuth Lajos` for `Str. Kossuth Lajos`,
    /// `Drumul Fermei` for `Str. Drumul Fermei`, but not `Strada
    /// Principală` for `Principala`. As for
    /// [Self::find_single_address_street], a name that several of them
    /// fit is no answer.
    pub(super) fn find_romanian_single_address(
        &self,
        atp: &Place,
        street: &str,
    ) -> Result<&'a str, Lookup> {
        let Some(table) = &self.single_addr_streets else {
            return Err(Lookup::NoStreet);
        };
        let types = romanian_street_types(street);
        let Some(core) = romanian_street_core(street).filter(|_| !types.is_empty()) else {
            return Err(Lookup::NoStreet);
        };
        let kind = types.last().copied();
        let same = |osm: &str| {
            romanian_street_type(osm) == kind
                && romanian_street_core(osm).is_some_and(|c| c == core)
        };
        let one = |_: &str, _: &str| false;
        let found = Self::find_in_by(table, CellID(atp.s2_cell_id), same, one, None);
        if found.is_ok() {
            self.counts
                .single_addr_street
                .fetch_add(1, Ordering::Relaxed);
        }
        found
    }

    /// The address of `atp` in Romania from `line`, as [split_romanian]
    /// splits it: the first of its streets that OSM has nearby, with
    /// the house number after it, or with `nohousenumber=yes` after
    /// `FN`; or else a village whose name OSM's addresses nearby give as
    /// `addr:place`, with the number after it (`Sat Sânzieni,
    /// nr.637`). A street without a type only with a house number.
    /// `None` if nothing is found, with `used` left empty.
    pub(super) fn lookup_romanian<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let city = atp
            .tags
            .iter()
            .find(|(k, _)| k == "addr:city")
            .map(|(_, v)| match_key(v));
        for split in split_romanian(line) {
            // `Joseni, 32`: the town, as Ship & Go starts its lines, and
            // no street.
            if !split.typed
                && let (Some(street), Some(city)) = (split.street, &city)
                && match_key(street) == *city
            {
                continue;
            }
            let number = |tags: &mut Vec<(String, String)>, used: &mut Vec<&'p str>| {
                if let Some(housenumber) = split.housenumber {
                    used.push(housenumber);
                    tags.push((
                        "addr:housenumber".to_string(),
                        osm_housenumber(atp, &romanian_house_number(housenumber)),
                    ));
                }
                if let Some(none) = split.no_number {
                    used.push(none);
                    tags.push(("nohousenumber".to_string(), "yes".to_string()));
                }
            };
            let Some(street) = split.street else {
                let Some(village) = split.village else {
                    continue;
                };
                let Some(place) = self.find_addr_place(atp, village) else {
                    continue;
                };
                self.counts.romanian.fetch_add(1, Ordering::Relaxed);
                self.counts.romanian_village.fetch_add(1, Ordering::Relaxed);
                let mut tags = Vec::new();
                used.push(village);
                number(&mut tags, used);
                tags.push(("addr:place".to_string(), place));
                tags.sort();
                return Some(Lookup::Found(tags));
            };
            let found = self.find_street(atp, street);
            // `Strada A.I.Cuza` for `Strada Alexandru Ioan Cuza`, as the
            // general rules would guess it.
            let found = match found {
                Err(Lookup::NoStreet) => self.find_shortened_street(atp, street),
                found => found,
            };
            // `Str. Constructorului` for `Constructorului`, a street
            // without a type in OSM.
            let found = match found {
                Err(Lookup::NoStreet) => self.find_romanian(atp, street, false),
                found => found,
            };
            // `Str. Kossuth Lajos`, a street that OSM has only as the
            // `addr:street` of one address nearby.
            let found = match found {
                Err(Lookup::NoStreet) if split.typed => {
                    self.find_romanian_single_address(atp, street)
                }
                found => found,
            };
            let Ok(name) = found else {
                continue;
            };
            self.counts.romanian.fetch_add(1, Ordering::Relaxed);
            if !split.typed {
                self.counts.romanian_untyped.fetch_add(1, Ordering::Relaxed);
            }
            let mut tags = Vec::new();
            used.push(street);
            number(&mut tags, used);
            tags.push(("addr:street".to_string(), name.to_string()));
            tags.sort();
            return Some(Lookup::Found(tags));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table, table_at, tags};

    #[test]
    fn test_lookup_romanian() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (44.43, 26.10); // Bucharest
        let roads = [
            "Strada Henri Ford",
            "Strada 9 Mai",
            "Bulevardul 1 Decembrie 1918",
            "Bulevardul Tudor Vladimirescu",
            "Calea lui Traian",
            "Strada Aurel Vlaicu",
            "Strada Școlii",
            "Strada Grădinarilor",
            "Bulevardul Unirii",
            "Strada Unirii",
            "Strada Fermei",
            "Strada Principală",
            "Piața Libertății",
            "Strada Libertății",
        ];
        let rows: Vec<(f64, f64, &str, &str)> = roads.iter().map(|n| (lat, lng, *n, *n)).collect();
        let addrs = [(lat, lng, "Drumul Fermei", "Drumul Fermei")];
        let single = [(lat, lng, "Strada Kossuth Lajos", "Strada Kossuth Lajos")];
        let streets = Streets::new(Some(table(dir.path(), &rows)), None)
            .with_addr_streets(Some(table_at(dir.path(), "addr.table", &addrs)))
            .with_single_addr_streets(Some(table_at(dir.path(), "single.table", &single)));
        let lookup = |line: &str, city: Option<&str>| {
            let mut tags = vec![("addr:country", "RO"), ("addr:street_address", line)];
            tags.extend(city.map(|c| ("addr:city", c)));
            streets.lookup(&place(lat, lng, &tags))
        };
        let found = |street: &str, number: &str| {
            tags(&[("addr:housenumber", number), ("addr:street", street)])
        };
        assert_eq!(
            lookup("Str. Henri Ford, Nr. 29", None),
            found("Strada Henri Ford", "29")
        );
        assert_eq!(
            lookup("Str. 9 Mai, Nr. 25, Parter", None),
            found("Strada 9 Mai", "25")
        );
        assert_eq!(
            lookup("Bd. 1 Decembrie 1918, Nr. 56", None),
            found("Bulevardul 1 Decembrie 1918", "56")
        );
        assert_eq!(
            lookup("Bld. 1 Decembrie 1918 47 A", None),
            found("Bulevardul 1 Decembrie 1918", "47A")
        );
        // Another type, two types, none.
        assert_eq!(
            lookup("Str. Tudor Vladimirescu, nr. 115", None),
            found("Bulevardul Tudor Vladimirescu", "115")
        );
        assert_eq!(
            lookup(
                "Str. Calea lui Traian 82, Ramnicul Valcea, Jud. Valcea",
                None
            ),
            found("Calea lui Traian", "82")
        );
        assert_eq!(
            lookup("Aurel Vlaicu nr 218", None),
            found("Strada Aurel Vlaicu", "218")
        );
        // The type as written first; with two types, the second.
        assert_eq!(
            lookup("Bd-ul Unirii, Nr. 232, Buzau, Jud. Buzau", None),
            found("Bulevardul Unirii", "232")
        );
        assert_eq!(
            lookup("Str. Drumul Fermei, Nr. 28", None),
            found("Drumul Fermei", "28")
        );
        assert_eq!(
            lookup("Str. Kossuth Lajos, Nr. 12B", None),
            found("Strada Kossuth Lajos", "12B")
        );
        // Two streets of other types fit.
        assert_eq!(lookup("Int. Libertatii 4", None), Lookup::NoStreet);
        assert_eq!(
            lookup("Str. Scolii FN", None),
            tags(&[("addr:street", "Strada Școlii"), ("nohousenumber", "yes")])
        );
        assert_eq!(
            lookup("Str. Gradinarilor, Bl. R1, Sc. A, Ap.2", None),
            tags(&[("addr:street", "Strada Grădinarilor")])
        );
        assert_eq!(
            lookup(
                "Moisei, Principala 397, Nr., Cod postal. 437195",
                Some("Moisei")
            ),
            found("Strada Principală", "397")
        );
        // The town, as Ship & Go starts its lines.
        assert_eq!(
            lookup("Unirii, 32, Cod postal. 537130", Some("Unirii")),
            Lookup::NoStreet
        );
    }
}
