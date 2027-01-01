//! Address lookups for Korea, as methods of [Streets]; see [super] for
//! how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The address of `atp` in Korea from its one-line address `line`,
    /// if written in Hangul, as in `경기도 안산시 단원구 선부로 223 101호`:
    /// `addr:street` as OSM spells the road (`선부로`), `addr:housenumber`
    /// as the building number (`223`, `13-8`), and `addr:floor` (`1`,
    /// `B1`) for a floor right after it, unless ATP gives one; see
    /// [korean_addresses]. Of several roads with a number in the line,
    /// the first that OSM has nearby. Without `line`, the road in ATP's
    /// own `addr:street`, as in `서초구 효령로 55길` and `65`.
    /// [Lookup::NoStreet] if OSM has none of the roads nearby,
    /// [Lookup::Unsplit] if the line has no road with a number, as a
    /// lot-number address (`신천동 712-7`); `None` if the line isn't in
    /// Hangul, so that English lines (`86, Sindo 3-gil`) are split as
    /// elsewhere.
    pub(super) fn lookup_korean<'p>(
        &self,
        line: Option<&'p str>,
        atp: &'p Place,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let c = &self.counts;
        let tag = |key: &str| {
            atp.tags
                .iter()
                .find(|(k, v)| k == key && !v.trim().is_empty())
                .map(|(_, v)| v.trim())
        };
        // `서초구 효령로 55길` and `65`, apart.
        let joined;
        let (text, from_line) = match line {
            Some(line) => (line, true),
            None => {
                let (street, number) = (tag("addr:street")?, tag("addr:housenumber")?);
                joined = format!("{street} {number}");
                (joined.as_str(), false)
            }
        };
        if !has_hangul(text) {
            return None;
        }
        let addresses = korean_addresses(text);
        if addresses.is_empty() {
            c.korea_unsplit.fetch_add(1, Ordering::Relaxed);
            return Some(Lookup::Unsplit);
        }
        let mut ambiguous = false;
        let found = addresses.iter().find_map(|address| {
            let mut names = vec![address.road.as_str()];
            if address.road_text != address.road {
                names.push(address.road_text);
            }
            names
                .into_iter()
                .find_map(|name| match self.find_street(atp, name) {
                    Ok(street) => Some((address, street)),
                    Err(Lookup::Ambiguous) => {
                        ambiguous = true;
                        None
                    }
                    Err(_) => None,
                })
        });
        let Some((address, street)) = found else {
            if ambiguous {
                return Some(Lookup::Ambiguous);
            }
            c.korea_no_street.fetch_add(1, Ordering::Relaxed);
            return Some(Lookup::NoStreet);
        };
        c.korea_found.fetch_add(1, Ordering::Relaxed);
        let mut tags = vec![
            ("addr:housenumber".to_string(), address.housenumber.clone()),
            ("addr:street".to_string(), street.to_string()),
        ];
        let mut parts = vec![address.road_text, address.number_text];
        if let (Some(floor), Some(floor_text)) = (&address.floor, address.floor_text) {
            match tag("addr:floor") {
                Some(given) if given.eq_ignore_ascii_case(floor) => parts.push(floor_text),
                Some(_) => {}
                None => {
                    c.korea_floor.fetch_add(1, Ordering::Relaxed);
                    parts.push(floor_text);
                    tags.push(("addr:floor".to_string(), floor.clone()));
                }
            }
        }
        if from_line && let Some(line) = line {
            // The parts are slices of `line`; take them again with its
            // lifetime.
            let base = text.as_ptr() as usize;
            for part in parts {
                let at = part.as_ptr() as usize - base;
                used.push(&line[at..at + part.len()]);
            }
        }
        tags.sort();
        Some(Lookup::Found(tags))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table_at};

    #[test]
    fn test_korean() {
        let dir = tempfile::tempdir().unwrap();
        // Gangnam, Seoul.
        let (lat, lng) = (37.50, 127.03);
        let streets = Streets::new(
            Some(table_at(
                dir.path(),
                "streets.table",
                &[
                    (lat, lng, "선부로", "선부로"),
                    (lat, lng, "효령로55길", "효령로55길"),
                    (lat, lng, "고양시청로", "고양시청로"),
                    (lat, lng, "1100로", "1100로"),
                    // Too far away.
                    (lat + 0.1, lng, "반포대로", "반포대로"),
                ],
            )),
            None,
        );
        let address = |atp: &[(&str, &str)]| {
            let mut tags = vec![("addr:country", "KR")];
            tags.extend_from_slice(atp);
            let p = place(lat, lng, &tags);
            streets
                .address(&p, None::<std::iter::Empty<(&str, &str)>>)
                .map(|a| {
                    (
                        a.tags,
                        a.unparsed.into_iter().map(|u| u.text).collect::<Vec<_>>(),
                    )
                })
        };
        let tags = |found: &[(&str, &str)]| {
            found
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<Vec<_>>()
        };
        let (found, unparsed) =
            address(&[("addr:full", "경기도 안산시 단원구 선부로 223 1층 101호")]).unwrap();
        assert_eq!(
            found,
            tags(&[
                ("addr:floor", "1"),
                ("addr:housenumber", "223"),
                ("addr:street", "선부로"),
            ])
        );
        // Without admin units nearby in this test, the province, city
        // and district stay unparsed, and so does the unit.
        assert_eq!(unparsed, ["경기도 안산시 단원구", "101호"]);
        // A space before the side road's number.
        let (found, _) = address(&[("addr:full", "서울특별시 서초구 효령로 55길 65")]).unwrap();
        assert_eq!(
            found,
            tags(&[("addr:housenumber", "65"), ("addr:street", "효령로55길")])
        );
        // The same apart, as Mercedes-Benz gives it.
        let (found, _) = address(&[
            ("addr:street", "서초구 효령로 55길"),
            ("addr:housenumber", "65"),
        ])
        .unwrap();
        assert_eq!(
            found,
            tags(&[("addr:housenumber", "65"), ("addr:street", "효령로55길")])
        );
        let (found, unparsed) = address(&[(
            "addr:full",
            "경기 고양시 덕양구 고양시청로 13-8 (주교동, 원광빌딩)",
        )])
        .unwrap();
        assert_eq!(
            found,
            tags(&[("addr:housenumber", "13-8"), ("addr:street", "고양시청로")])
        );
        assert_eq!(unparsed, ["경기 고양시 덕양구", "주교동", "원광빌딩"]);
        // ATP's own floor wins.
        let (found, _) = address(&[
            ("addr:full", "제주특별자치도 제주시 1100로 3348 지하1층"),
            ("addr:floor", "2"),
        ])
        .unwrap();
        assert_eq!(
            found,
            tags(&[("addr:housenumber", "3348"), ("addr:street", "1100로")])
        );
        // Not nearby, a lot number, and a fused floor.
        assert_eq!(
            address(&[("addr:full", "서울특별시 서초구 반포대로 58")]),
            None
        );
        assert_eq!(
            address(&[("addr:full", "경기도 시흥시 신천동 712-7")]),
            None
        );
        assert_eq!(
            address(&[("addr:full", "경기도 안산시 단원구 선부로 2231층")]),
            None
        );
        let c = &streets.counts;
        let get = |a: &AtomicU64| a.load(Ordering::Relaxed);
        assert_eq!(get(&c.korea_found), 5);
        assert_eq!(get(&c.korea_floor), 1);
        assert_eq!(get(&c.korea_no_street), 1);
        assert_eq!(get(&c.korea_unsplit), 2);
    }
}
