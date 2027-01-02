//! Address lookups for India, as methods of [Streets]; see [super] for
//! how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The address of `atp` in India, Nigeria or Ghana from the first
    /// street of `line`, by [landmark_streets], that OSM has nearby,
    /// with its house number if the line gives one. A street written
    /// `16th Main` or `2nd Cross` is also looked for as `16th Main
    /// Road`. `None` elsewhere, or if no street is found, with `used`
    /// left empty.
    pub(super) fn lookup_indian_rest<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let style = landmark_style(atp)?;
        let c = &self.counts;
        let (rest, housenumbers, places, suburbs) = match style {
            Style::Indian => (
                &c.indian_rest,
                &c.indian_housenumber,
                &c.indian_place,
                &c.indian_suburb,
            ),
            Style::WestAfrican => (
                &c.west_african_rest,
                &c.west_african_housenumber,
                &c.west_african_place,
                &c.west_african_suburb,
            ),
        };
        for candidate in landmark_streets(line, style) {
            let found = self.find_street(atp, candidate.street).or_else(|err| {
                if candidate.needs_road {
                    self.find_street(atp, &format!("{} Road", candidate.street))
                } else {
                    Err(err)
                }
            });
            let Ok(street) = found else {
                continue;
            };
            rest.fetch_add(1, Ordering::Relaxed);
            used.push(candidate.street);
            let mut tags = Vec::new();
            if let Some(housenumber) = candidate.housenumber {
                housenumbers.fetch_add(1, Ordering::Relaxed);
                used.push(housenumber);
                tags.push((
                    "addr:housenumber".to_string(),
                    osm_housenumber(atp, housenumber),
                ));
            }
            tags.push(("addr:street".to_string(), street.to_string()));
            return Some(Lookup::Found(tags));
        }
        // `C-6, Lohia Nagar`, `Village Kuthipara, Post Office Bagula`:
        // no street, but a locality, as `addr:suburb`, or a village, as
        // `addr:place`, without a house number.
        for part in landmark_localities(line, style) {
            if let Some((key, name)) = self.find_indian_locality(atp, part) {
                let counter = if key == "addr:place" { places } else { suburbs };
                counter.fetch_add(1, Ordering::Relaxed);
                used.push(part);
                return Some(Lookup::Found(vec![(key.to_string(), name)]));
            }
        }
        None
    }

    /// The key and OSM name of the locality or village `written` that
    /// `atp` in India, Nigeria or Ghana lies in or near, for [landmark_localities]: as
    /// `addr:suburb`, the one name that fits in the neighbourhood-name
    /// index nearby, which has OSM's suburbs, quarters and
    /// neighbourhoods; or else as `addr:place`, the one village or
    /// hamlet of the place-name index within about 2 km. `None` if none
    /// or several fit, or if a town or city of that name lies within
    /// about 18 km, since that is `addr:city`, or if ATP gives it as
    /// `addr:city`.
    pub(super) fn find_indian_locality(
        &self,
        atp: &Place,
        written: &str,
    ) -> Option<(&'static str, String)> {
        let key = match_key(written);
        if key.is_empty() {
            return None;
        }
        let atp_city = atp
            .tags
            .iter()
            .any(|(k, v)| k == "addr:city" && match_key(v) == key);
        if atp_city || self.place_at_level(atp, &key, PLACE_COARSE_LEVEL).is_some() {
            return None;
        }
        match self.neighbourhood_place(atp, &key, |_| None) {
            Some(found) => found.map(|name| ("addr:suburb", name)),
            None => self
                .place_at_level(atp, &key, PLACE_FINE_LEVEL)?
                .map(|name| ("addr:place", name)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table, table_at, tags};

    #[test]
    fn test_india() {
        let dir = tempfile::tempdir().unwrap();
        // Mumbai.
        let (lat, lng) = (19.23, 72.86);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Dattapada Road", "Dattapada Road"),
                    (lat, lng, "Bangalore-Mysore Road", "Bangalore-Mysore Road"),
                    (lat, lng, "16th Main Road", "16th Main Road"),
                    (lat, lng, "Mahatma Gandhi Road", "Mahatma Gandhi Road"),
                    (lat, lng, "Ernakulam", "Ernakulam"),
                ],
            )),
            None,
        );
        let tags = |country: &str, line: &str| {
            streets
                .address(
                    &place(
                        lat,
                        lng,
                        &[("addr:country", country), ("addr:street_address", line)],
                    ),
                    None::<std::iter::Empty<_>>,
                )
                .map(|a| {
                    a.tags
                        .into_iter()
                        .filter(|(k, _)| k == "addr:street" || k == "addr:housenumber")
                        .collect::<Vec<_>>()
                })
        };
        let found = |found: &[(&str, &str)]| {
            Some(
                found
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(
            tags(
                "IN",
                "Shop No. 1, Espee Tower, Dattapada Road, Borivali East"
            ),
            found(&[("addr:street", "Dattapada Road")])
        );
        assert_eq!(
            tags("IN", "No 96/3, Bangalore Mysore Road"),
            found(&[
                ("addr:housenumber", "96/3"),
                ("addr:street", "Bangalore-Mysore Road")
            ])
        );
        assert_eq!(
            tags("IN", "953, 16th Main, BTM, 2nd Stage"),
            found(&[
                ("addr:housenumber", "953"),
                ("addr:street", "16th Main Road")
            ])
        );
        // A landmark's street isn't the place's own.
        assert_eq!(tags("IN", "Ground Floor, Near Dattapada Road"), None);
        // The postcode is no house number, so `Ernakulam` is no street.
        assert_eq!(
            tags(
                "IN",
                "Kandamkulathy Towers, Mahatma Gandhi Road, Ernakulam - 682011"
            ),
            found(&[("addr:street", "Mahatma Gandhi Road")])
        );
        // Not outside India.
        assert_eq!(
            tags(
                "LK",
                "Shop No. 1, Espee Tower, Dattapada Road, Borivali East"
            ),
            None
        );
    }

    #[test]
    fn test_nigeria_and_ghana() {
        let dir = tempfile::tempdir().unwrap();
        // Lagos.
        let (lat, lng) = (6.45, 3.42);
        let streets = Streets::new(
            Some(table(
                dir.path(),
                &[
                    (lat, lng, "Ahmadu Bello Way", "Ahmadu Bello Way"),
                    (lat, lng, "Kachia Road", "Kachia Road"),
                    (lat, lng, "Uwasota Road", "Uwasota Road"),
                    (lat, lng, "Cross Street", "Cross Street"),
                ],
            )),
            None,
        );
        let tags = |country: &str, line: &str| {
            streets
                .address(
                    &place(
                        lat,
                        lng,
                        &[("addr:country", country), ("addr:street_address", line)],
                    ),
                    None::<std::iter::Empty<_>>,
                )
                .map(|a| {
                    a.tags
                        .into_iter()
                        .filter(|(k, _)| k == "addr:street" || k == "addr:housenumber")
                        .collect::<Vec<_>>()
                })
        };
        let found = |found: &[(&str, &str)]| {
            Some(
                found
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(
            tags("NG", "Plot 97B, Ahmadu Bello Way, Victoria Island"),
            found(&[("addr:street", "Ahmadu Bello Way")])
        );
        assert_eq!(
            tags("NG", "11B Kachia Road Opposite Deeper Life Church"),
            found(&[("addr:housenumber", "11B"), ("addr:street", "Kachia Road")])
        );
        assert_eq!(
            tags("GH", "Along Kachia Road, Accra"),
            found(&[("addr:street", "Kachia Road")])
        );
        // The road that the street is off isn't the place's own.
        assert_eq!(tags("NG", "Ojo Street Off Uwasota Road"), None);
        assert_eq!(tags("NG", "Off Uwasota Road, Benin City"), None);
        assert_eq!(streets.counts.west_african_rest.load(Ordering::Relaxed), 3);
        assert_eq!(
            streets
                .counts
                .west_african_housenumber
                .load(Ordering::Relaxed),
            1
        );
    }

    #[test]
    fn test_india_localities() {
        let dir = tempfile::tempdir().unwrap();
        // Delhi.
        let (lat, lng) = (28.65, 77.12);
        let streets = Streets::new(
            Some(table(dir.path(), &[(lat, lng, "Ring Road", "Ring Road")])),
            Some(table_at(
                dir.path(),
                "neighbourhoods.table",
                &[(lat, lng, "Rajouri Garden", "rajouri garden")],
            )),
        );
        let lookup = |line: &str| {
            streets.lookup(&place(
                lat,
                lng,
                &[("addr:country", "IN"), ("addr:street_address", line)],
            ))
        };
        assert_eq!(
            lookup("Q-27, RAJOURI GARDEN, WEST DELHI"),
            tags(&[("addr:suburb", "Rajouri Garden")])
        );
        assert_eq!(lookup("C Block, Shop 5, Unknown Nagar"), Lookup::Unsplit);
        let address = |line: &str| {
            streets
                .address(
                    &place(
                        lat,
                        lng,
                        &[("addr:country", "IN"), ("addr:street_address", line)],
                    ),
                    None::<std::iter::Empty<(&str, &str)>>,
                )
                .map(|a| a.tags)
        };
        let found = address("17-A, Ring Road, Rajouri Garden").unwrap();
        assert!(found.contains(&("addr:street".to_string(), "Ring Road".to_string())));
        assert!(found.contains(&("addr:suburb".to_string(), "Rajouri Garden".to_string())));
    }
}
