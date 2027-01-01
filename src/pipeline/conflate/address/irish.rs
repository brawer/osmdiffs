//! Address lookups for Ireland, as methods of [Streets]; see [super]
//! for how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The address of `atp` in Ireland from the first of
    /// [irish_splits] whose street is found: a street, maybe with the
    /// house number before it, among the parts of the line. The county,
    /// Eircode and Dublin district go into `used`. `None` otherwise,
    /// with `used` left empty.
    pub(super) fn lookup_irish<'p>(
        &self,
        atp: &Place,
        line: Option<&'p str>,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let line = line?;
        if !in_country(atp, "IE") {
            return None;
        }
        for split in irish_splits(line) {
            used.clear();
            let IrishSplit {
                street,
                housenumber,
                understood,
            } = split;
            let parts = match housenumber {
                Some(housenumber) => Parts::Street(street, housenumber),
                None => Parts::StreetOnly(street),
            };
            let mut lookup = self.lookup_parts(atp, parts, used);
            // `Harolds Cross Road` for `Harold's Cross Road`, `Lower Castle
            // Street` for `Castle Street Lower`.
            if matches!(lookup, Lookup::NoStreet)
                && let Ok(name) = self.find_irish_street(atp, street)
            {
                used.clear();
                used.push(street);
                let mut tags = vec![("addr:street".to_string(), name.to_string())];
                if let Some(housenumber) = housenumber {
                    used.push(housenumber);
                    tags.push((
                        "addr:housenumber".to_string(),
                        osm_housenumber(atp, housenumber),
                    ));
                }
                tags.sort();
                lookup = Lookup::Found(tags);
            }
            if matches!(lookup, Lookup::Found(_)) {
                used.extend(understood);
                self.counts.irish_split.fetch_add(1, Ordering::Relaxed);
                if housenumber.is_none() {
                    self.counts
                        .irish_street_only
                        .fetch_add(1, Ordering::Relaxed);
                }
                return Some(lookup);
            }
        }
        used.clear();
        None
    }

    /// The street nearby that `street` names in Ireland, where one
    /// leaves out an apostrophe that the other has, or puts `Upper`,
    /// `Lower` or `Middle` first where OSM Ireland puts it last:
    /// `Harolds Cross Road` for `Harold's Cross Road`, `William OBrien
    /// Street` for `William O'Brien Street`, `Lower Castle Street` for
    /// `Castle Street Lower`.
    pub(super) fn find_irish_street(&self, atp: &Place, street: &str) -> Result<&'a str, Lookup> {
        if !street.chars().any(char::is_alphanumeric) {
            return Err(Lookup::NoStreet);
        }
        let quotes = ['\'', '’', '‘'];
        let unquoted = |s: &str| s.replace(quotes, "");
        // `Castle Street Lower` for `Lower Castle Street`.
        let turned = |s: &str| -> Option<String> {
            let (first, rest) = s.trim().split_once(char::is_whitespace)?;
            let side = match first.to_lowercase().trim_end_matches('.') {
                "upper" | "upr" => "Upper",
                "lower" | "lwr" => "Lower",
                "middle" => "Middle",
                _ => return None,
            };
            Some(format!("{} {side}", rest.trim()))
        };
        let written = unquoted(street);
        let wanted = street_key(&turned(&written).unwrap_or_else(|| written.clone()));
        let reordered = turned(&written).is_some();
        let same = |name: &str| {
            (reordered || name.contains(quotes) || street.contains(quotes))
                && same_words(&wanted, &street_key(&unquoted(name)))
        };
        let mut result = Err(Lookup::NoStreet);
        for table in [self.table.as_ref(), self.addr_streets.as_ref()]
            .into_iter()
            .flatten()
        {
            match Self::find_in(table, CellID(atp.s2_cell_id), same, None) {
                Ok(name) => {
                    self.counts.irish_respelled.fetch_add(1, Ordering::Relaxed);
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
    fn test_irish() {
        let dir = tempfile::tempdir().unwrap();
        let (lat, lng) = (52.66, -8.63); // Limerick
        let roads = [
            "Convent Street",
            "Dublin Road",
            "Castle Street Lower",
            "Opera Lane",
            "Gort Road",
            "Harold's Cross Road",
            "Brackernagh",
            "Ennis",
        ];
        let rows: Vec<(f64, f64, &str, &str)> = roads.iter().map(|n| (lat, lng, *n, *n)).collect();
        let streets = Streets::new(Some(table(dir.path(), &rows)), None);
        let address = |line: &str| {
            let atp = place(
                lat,
                lng,
                &[("addr:country", "IE"), ("addr:street_address", line)],
            );
            let a = streets.address(&atp, None::<std::iter::Empty<_>>)?;
            let tag = |key: &str| {
                a.tags
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.clone())
            };
            Some((tag("addr:street"), tag("addr:housenumber")))
        };
        let found = |street: &str, number: Option<&str>| {
            Some((Some(street.to_string()), number.map(str::to_string)))
        };
        assert_eq!(
            address(
                "LISTOWEL POST OFFICE, SUPERVALU SHOPPING CENTRE, CONVENT STREET, LISTOWEL, CO. KERRY"
            ),
            found("Convent Street", None)
        );
        assert_eq!(
            address("Costa Coffee, Lakelands Retail Park, Dublin Road, Cavan, Co. Cavan, H12 FW70"),
            found("Dublin Road", None)
        );
        assert_eq!(
            address("Bank of Ireland, 8 Lower Castle Street, Tralee, Co Kerry V92 XC66"),
            found("Castle Street Lower", Some("8"))
        );
        assert_eq!(
            address("Unit 13 Opera Lane, Cork, T12 XH98"),
            found("Opera Lane", None)
        );
        assert_eq!(address("Gort Road Ennis"), found("Gort Road", None));
        assert_eq!(
            address("245 Harolds Cross Rd, Dublin 6W"),
            found("Harold's Cross Road", Some("245"))
        );
        assert_eq!(address("Brackernagh"), found("Brackernagh", None));
        // The town isn't taken for a street.
        assert!(
            address("CLONROADMORE POST OFFICE, CLONROAD MORE, ENNIS, CO. CLARE")
                .is_none_or(|(street, _)| street.is_none())
        );
        assert_eq!(streets.counts.irish_split.load(Ordering::Relaxed), 7);
        assert_eq!(streets.counts.irish_respelled.load(Ordering::Relaxed), 2);
    }
}
