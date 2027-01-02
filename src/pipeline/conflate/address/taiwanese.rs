//! Address lookups for Taiwan, as methods of [Streets]; see [super] for
//! how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The address of `atp` in Taiwan from its one-line address `line`,
    /// if `line` is written in Chinese order, as in
    /// `新北市新店區安康路三段41號1樓`: `addr:street` as OSM spells the
    /// street, with the lane and alley of the line (`暖暖街379巷`),
    /// `addr:housenumber` without `號` (`41`, `33之1`), `addr:unit` for a
    /// part of a number or a unit on a floor (`6` of `276號之6`, `3` of
    /// `1樓之3`), as OSM's import writes them, and `addr:floor`
    /// (`1`, `B1`), as OSM Taiwan's shops write them; see
    /// [Streets::taiwanese_street]. Without a street, as in
    /// `台東縣東河鄉都蘭村46鄰新社24號`, `addr:place` as OSM's addresses
    /// nearby spell the place; see [Streets::taiwanese_place].
    /// [Lookup::NoStreet] if OSM doesn't have the street nor the place
    /// nearby; `None` if `line` isn't in Chinese order,
    /// so that English lines (`No. 9, Hangzhan South Road`) are split
    /// as elsewhere.
    pub(super) fn lookup_taiwanese<'p>(
        &self,
        line: &'p str,
        atp: &Place,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        let c = &self.counts;
        // Mainland China writes its lines in the same order, as in
        // `浙江省杭州市拱墅区莫干山路813号5F`, with a province, a
        // prefecture-level city and a district or county instead.
        let mainland = in_country(atp, "CN");
        let (found_count, no_street_count) = if mainland {
            (&c.china_found, &c.china_no_street)
        } else {
            (&c.taiwan_found, &c.taiwan_no_street)
        };
        // The first address whose street OSM knows, for a corner shop
        // with two, as in `高雄市鳳山區維新路97號光明路111號`; the other
        // one stays in the line.
        let mut addresses = taiwanese_addresses(line);
        let street = addresses.iter().enumerate().find_map(|(i, address)| {
            let head = address.head.trim_end();
            let (start, street, lane) = self.taiwanese_street(atp, head)?;
            Some((i, start, street, lane))
        });
        let (address, start, key, value) = match street {
            Some((i, start, street, lane)) => {
                if !lane.is_empty() {
                    c.taiwan_lane_added.fetch_add(1, Ordering::Relaxed);
                }
                if i > 0 {
                    c.taiwan_second_address.fetch_add(1, Ordering::Relaxed);
                }
                let address = addresses.swap_remove(i);
                (address, start, "addr:street", format!("{street}{lane}"))
            }
            // The place of an address without a street, as in
            // `嘉義縣番路鄉公田村龍頭18號`.
            None => {
                if addresses.is_empty() {
                    return None;
                }
                let address = addresses.swap_remove(0);
                match self.taiwanese_place(atp, address.head.trim_end()) {
                    Some((start, place)) => {
                        c.taiwan_place.fetch_add(1, Ordering::Relaxed);
                        (address, start, "addr:place", place.to_string())
                    }
                    None => {
                        no_street_count.fetch_add(1, Ordering::Relaxed);
                        return Some(Lookup::NoStreet);
                    }
                }
            }
        };
        let head = address.head.trim_end();
        found_count.fetch_add(1, Ordering::Relaxed);
        used.extend([&head[start..], address.number_text]);
        // `15鄰`, the neighbourhood of a village, right before the
        // street; OSM's import has it in `addr:neighbourhood`.
        used.extend(taiwanese_neighbourhood(&head[..start]));
        let mut tags = vec![
            ("addr:housenumber".to_string(), address.housenumber),
            (key.to_string(), value),
        ];
        // `新北市`, `新店區` and `安康里`, the city or county, the
        // district and the village that the feature lies in, as their
        // units in OSM are named (`臺北市` for `台北市`), if the line
        // names them; ATP's own `addr:city`, `addr:district` and
        // `addr:hamlet` stay. Districts of special municipalities and
        // cities (`區`) are at `admin_level=7`, those of counties (`鄉`,
        // `鎮`, `市`) at 8; villages (`里`, `村`) at 9.
        let prefix = &head[..start];
        let given = |key: &str| {
            atp.tags
                .iter()
                .any(|(k, v)| k == key && !v.trim().is_empty())
        };
        let mut village = None;
        // In mainland China, `浙江省`, `宁波市` and `高新区`, the
        // province (`admin_level=4`), the prefecture-level city (5) and
        // the district or county (6), as OSM's addresses there tag them
        // in `addr:province`, `addr:city` and `addr:district`. A
        // municipality (`上海市`) is a province of its own, with its
        // districts at 6.
        let units: &[(&str, &[u8], &AtomicU64)] = if mainland {
            &[
                ("addr:province", &[4], &c.china_province),
                ("addr:city", &[5], &c.china_city),
                ("addr:district", &[6], &c.china_district),
            ]
        } else {
            &[
                ("addr:city", &[4], &c.taiwan_city),
                ("addr:district", &[7, 8], &c.taiwan_district),
                ("addr:hamlet", &[9], &c.taiwan_hamlet),
            ]
        };
        // Where the first unit that OSM confirms starts in `prefix`.
        let mut first_unit: Option<usize> = None;
        let mut province = false;
        for &(key, levels, counter) in units {
            let Some((text, name)) = self.taiwanese_unit(atp, prefix, levels, mainland) else {
                continue;
            };
            counter.fetch_add(1, Ordering::Relaxed);
            used.push(text);
            let at = text.as_ptr() as usize - prefix.as_ptr() as usize;
            first_unit = Some(first_unit.map_or(at, |f| f.min(at)));
            province |= key == "addr:province";
            if key == "addr:hamlet" {
                village = Some(text);
            }
            if !given(key) {
                tags.push((key.to_string(), name));
            }
        }
        if mainland {
            used.extend(chinese_repeated_head(prefix));
            if !province && let Some(at) = first_unit {
                used.extend(chinese_province_before(&prefix[..at]));
            }
        }
        // `15` of `15鄰`, the neighbourhood of the village, right after a
        // village that OSM confirms, as the import writes it in
        // `addr:neighbourhood`. OSM maps no boundaries for these.
        if let Some(village) = village
            && let Some(text) = taiwanese_neighbourhood(prefix)
            && prefix[..prefix.len() - text.len()]
                .trim_end()
                .ends_with(village)
            && !given("addr:neighbourhood")
            && !ascii_number(text).is_empty()
        {
            c.taiwan_neighbourhood.fetch_add(1, Ordering::Relaxed);
            tags.push(("addr:neighbourhood".to_string(), ascii_number(text)));
        }
        // `6` of `276號之6`, unless ATP gives `addr:unit` itself, which
        // then goes there, as for other units.
        let atp_unit = atp
            .tags
            .iter()
            .any(|(k, v)| k == "addr:unit" && !v.trim().is_empty());
        if let Some(unit) = address.unit
            && !atp_unit
        {
            used.extend(address.unit_text);
            tags.push(("addr:unit".to_string(), unit));
        }
        // As for other floors: ATP's own `addr:floor` stays, and a
        // floor of the line that differs stays unparsed.
        if let (Some(floor), Some(text)) = (address.floor, address.floor_text) {
            let atp_floor = atp
                .tags
                .iter()
                .find(|(k, v)| k == "addr:floor" && !v.trim().is_empty())
                .map(|(_, v)| v.trim());
            match atp_floor {
                Some(atp_floor) if atp_floor.eq_ignore_ascii_case(&floor) => used.push(text),
                Some(_) => {}
                None => {
                    used.push(text);
                    tags.push(("addr:floor".to_string(), floor));
                }
            }
        }
        tags.sort();
        Some(Lookup::Found(tags))
    }

    /// The address of `atp` in mainland China from the first of the
    /// [numbered_english_streets] of `line` whose street OSM has nearby,
    /// usually by its `name:en`: `华北路` and `379` of `No.379 Huabei
    /// Road, Shahekou District`. `None` otherwise, with `used` left
    /// empty, so that the general rules still run.
    pub(super) fn lookup_chinese_english<'p>(
        &self,
        atp: &Place,
        line: &'p str,
        used: &mut Vec<&'p str>,
    ) -> Option<Lookup> {
        for (street, housenumber) in numbered_english_streets(line) {
            used.clear();
            let found = self.lookup_parts(atp, Parts::Street(street, housenumber), used);
            if matches!(found, Lookup::Found(_)) {
                self.counts.china_english.fetch_add(1, Ordering::Relaxed);
                return Some(found);
            }
        }
        used.clear();
        None
    }

    /// The unit of Taiwan at one of `levels` that `atp` lies in, if
    /// `prefix`, the line before the street, names it, as
    /// [taiwanese_place_in] compares them, by its `name` or a name in
    /// one language: the slice of `prefix` that names it, and its
    /// `name`. At level 4, the special municipality, county or city
    /// (`臺北市`, `彰化縣`); at 7 and 8, the district (`區`, `鄉`, `鎮`
    /// or `市`); at 9, the village (`里`, `村`).
    pub(super) fn taiwanese_unit<'p>(
        &self,
        atp: &Place,
        prefix: &'p str,
        levels: &[u8],
        mainland: bool,
    ) -> Option<(&'p str, String)> {
        let admin = self.admin.as_ref()?;
        let ll = s2::latlng::LatLng::from(CellID(atp.s2_cell_id));
        let mut stats = AdminLookupStats::default();
        for unit in admin.units_at(ll.lat.deg(), ll.lng.deg(), &mut stats) {
            let Some(level) = unit.admin_level().filter(|l| levels.contains(l)) else {
                continue;
            };
            let names = std::iter::once(unit.name()).chain(unit.localized_names().map(|(_, n)| n));
            for name in names {
                if let Some((start, end)) = taiwanese_place_in(prefix, name, mainland || level < 7)
                {
                    return Some((&prefix[start..end], unit.name().to_string()));
                }
            }
        }
        None
    }

    /// The street of a Taiwanese address whose line before the house
    /// number is `head`, as OSM spells it near `atp`: of the names in
    /// the street-name and address-street indices nearby, the one
    /// that `head` ends with, as [taiwanese_street_in] compares them,
    /// possibly followed by a lane or alley that OSM doesn't name. If
    /// several fit, the one with the least after it wins (`暖暖街379巷`
    /// over `暖暖街` and `379巷`), then the shortest; of its spellings, such as `臺灣大道` and `台灣大道`,
    /// the one in the most cells, then the first. Gives where the street
    /// starts in `head`, its name, and the lane after it in ASCII
    /// digits, or an empty one.
    pub(super) fn taiwanese_street(
        &self,
        atp: &Place,
        head: &str,
    ) -> Option<(usize, &'a str, String)> {
        let tables = [self.table.as_ref(), self.addr_streets.as_ref()];
        Self::taiwanese_name(&tables, atp, head, true)
    }

    /// The place of a Taiwanese address without a street, whose line
    /// before the house number is `head`, as OSM's addresses near `atp`
    /// spell it in `addr:place`: a locality within a village, as `新社`
    /// in `台東縣東河鄉都蘭村46鄰新社24號`, or the village itself, as
    /// `大王村` in `臺東縣太麻里鄉大王村276-13號`. Of the names in the
    /// neighbourhood-name index nearby, which has the `addr:place` of
    /// OSM's addresses, the one that `head` ends with, as
    /// [taiwanese_street_in] compares them, without a lane after it;
    /// chosen as [Streets::taiwanese_street] chooses. Gives where the
    /// place starts in `head`, and its name.
    pub(super) fn taiwanese_place(&self, atp: &Place, head: &str) -> Option<(usize, &'a str)> {
        let tables = [self.neighbourhoods.as_ref()];
        Self::taiwanese_name(&tables, atp, head, false).map(|(start, name, _)| (start, name))
    }

    /// The name in `tables` near `atp` that `head` ends with, for
    /// [Streets::taiwanese_street] and [Streets::taiwanese_place]; with
    /// `lanes`, possibly followed by a lane or alley.
    pub(super) fn taiwanese_name(
        tables: &[Option<&StreetTable<'a>>],
        atp: &Place,
        head: &str,
        lanes: bool,
    ) -> Option<(usize, &'a str, String)> {
        let cell = CellID(atp.s2_cell_id);
        // The best start and lane so far, and the spellings with them.
        let mut best: Option<(usize, String, HashMap<&'a str, usize>)> = None;
        for table in tables.iter().flatten() {
            for candidate in table.near_cell(cell) {
                if let Some((_, _, spellings)) = &mut best
                    && let Some(n) = spellings.get_mut(candidate.name)
                {
                    *n += 1;
                    continue;
                }
                let Some((start, lane)) = taiwanese_street_in(head, candidate.name) else {
                    continue;
                };
                if !lanes && !lane.is_empty() {
                    continue;
                }
                // The least lane, then the shortest name: `中央路三段`
                // over `新北市土城區中央路三段`, which some of OSM's
                // addresses have in `addr:street`.
                let rank = |at: usize, rest: &str| (rest.len(), std::cmp::Reverse(at));
                match &mut best {
                    Some((at, rest, _)) if rank(*at, rest) < rank(start, &lane) => {}
                    Some((at, rest, spellings))
                        if (*at, rest.as_str()) == (start, lane.as_str()) =>
                    {
                        spellings.insert(candidate.name, 1);
                    }
                    _ => best = Some((start, lane, HashMap::from([(candidate.name, 1)]))),
                }
            }
        }
        let (start, lane, spellings) = best?;
        let (name, _) = spellings
            .into_iter()
            .max_by(|(a, m), (b, n)| (m, b).cmp(&(n, a)))?;
        Some((start, name, lane))
    }
}

/// The first part of `prefix`, a mainland Chinese line before its
/// street, and its copy, if the line repeats it after a comma, as
/// `starbucks_cn` does with the province and city of its `addr:full`:
/// `浙江省宁波市` twice in `浙江省宁波市, 浙江省宁波市高新区`.
fn chinese_repeated_head(prefix: &str) -> Vec<&str> {
    let Some((first, rest)) = prefix.split_once([',', '，']) else {
        return Vec::new();
    };
    let first = first.trim();
    let rest = rest.trim_start();
    if first.chars().count() < 2 || !rest.starts_with(first) {
        return Vec::new();
    }
    vec![first, &rest[..first.len()]]
}

/// The province that `before`, a mainland Chinese line up to the first
/// unit that OSM confirms, ends with, as `江苏省` in `江苏省如皋市`,
/// where OSM doesn't confirm the province itself: a name of two to
/// eight characters that ends with `省` or `自治区` and starts the line
/// or follows a comma.
fn chinese_province_before(before: &str) -> Option<&str> {
    let text = before.trim_end();
    let start = text.rfind([',', '，']).map_or(0, |at| {
        at + text[at..].chars().next().map_or(1, char::len_utf8)
    });
    let name = text[start..].trim();
    let chars = name.chars().count();
    ((2..=8).contains(&chars) && (name.ends_with('省') || name.ends_with("自治区"))).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table_at};

    #[test]
    fn test_taiwanese() {
        let dir = tempfile::tempdir().unwrap();
        // Xindian, New Taipei.
        let (lat, lng) = (24.97, 121.54);
        let streets = Streets::new(
            Some(table_at(
                dir.path(),
                "streets.table",
                &[
                    (lat, lng, "安康路三段", "安康路三段"),
                    (lat, lng, "臺灣大道三段", "臺灣大道三段"),
                    (lat + 0.01, lng, "臺灣大道三段", "臺灣大道三段"),
                    (lat, lng, "台灣大道三段", "台灣大道三段"),
                    (lat, lng, "暖暖街", "暖暖街"),
                    (lat, lng, "康路", "康路"),
                    // Too far away.
                    (lat + 0.1, lng, "中正路", "中正路"),
                ],
            )),
            // The `addr:place` of OSM's addresses without a street.
            Some(table_at(
                dir.path(),
                "neighbourhoods.table",
                &[
                    (lat, lng, "新社", "新社"),
                    (lat, lng, "大王村", "大王村"),
                    (lat, lng, "社", "社"),
                    (lat, lng, "15", "15"),
                ],
            )),
        )
        // OSM's addresses, with the lane in `addr:street`, and one
        // with the city and district too.
        .with_addr_streets(Some(table_at(
            dir.path(),
            "addr-streets.table",
            &[
                (lat, lng, "暖暖街379巷", "暖暖街379巷"),
                (lat, lng, "新北市新店區安康路三段", "新北市新店區安康路三段"),
            ],
        )));
        let address = |line: &str, atp: &[(&str, &str)]| {
            let mut tags = vec![("addr:country", "TW"), ("addr:full", line)];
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
        let (found, unparsed) = address("新北市新店區安康路3段41號1樓", &[]).unwrap();
        assert_eq!(
            found,
            tags(&[
                ("addr:floor", "1"),
                ("addr:housenumber", "41"),
                ("addr:street", "安康路三段"),
            ])
        );
        assert_eq!(unparsed, ["新北市新店區"]);
        // `臺灣大道` in more cells than `台灣大道`.
        let (found, _) = address("台中市西屯區台灣大道３段２９２號", &[]).unwrap();
        assert_eq!(
            found,
            tags(&[("addr:housenumber", "292"), ("addr:street", "臺灣大道三段")])
        );
        // The lane as OSM's addresses have it, and one that they don't.
        let (found, _) = address("基隆市暖暖區暖暖街３７９巷33之1號", &[]).unwrap();
        assert_eq!(
            found,
            tags(&[
                ("addr:housenumber", "33之1"),
                ("addr:street", "暖暖街379巷")
            ])
        );
        let (found, _) = address("暖暖街３７９巷33號之1", &[]).unwrap();
        assert_eq!(
            found,
            tags(&[
                ("addr:housenumber", "33"),
                ("addr:street", "暖暖街379巷"),
                ("addr:unit", "1"),
            ])
        );
        let (found, _) = address("暖暖街12巷5弄2號B1", &[]).unwrap();
        assert_eq!(
            found,
            tags(&[
                ("addr:floor", "B1"),
                ("addr:housenumber", "2"),
                ("addr:street", "暖暖街12巷5弄"),
            ])
        );
        // ATP's own floor stays.
        let (found, unparsed) = address("安康路三段41號2樓", &[("addr:floor", "3")]).unwrap();
        assert!(!found.iter().any(|(k, _)| k == "addr:floor"));
        assert_eq!(unparsed, ["2樓"]);
        // No street, but a place that OSM's addresses have.
        let (found, unparsed) = address("台東縣東河鄉都蘭村46鄰新社24號", &[]).unwrap();
        assert_eq!(
            found,
            tags(&[("addr:housenumber", "24"), ("addr:place", "新社")])
        );
        assert_eq!(unparsed, ["台東縣東河鄉都蘭村"]);
        let (found, _) = address("臺東縣太麻里鄉大王村276-13號", &[]).unwrap();
        assert_eq!(
            found,
            tags(&[("addr:housenumber", "276-13"), ("addr:place", "大王村")])
        );
        // A street that OSM doesn't have nearby.
        assert_eq!(address("台北市中正區中正路1號", &[]), None);
        let get = |a: &AtomicU64| a.load(Ordering::Relaxed);
        assert_eq!(get(&streets.counts.taiwan_found), 8);
        assert_eq!(get(&streets.counts.taiwan_place), 2);
        assert_eq!(get(&streets.counts.taiwan_lane_added), 1);
        assert_eq!(get(&streets.counts.taiwan_no_street), 1);
    }

    #[test]
    fn test_mainland_china() {
        let dir = tempfile::tempdir().unwrap();
        // Hangzhou.
        let (lat, lng) = (30.27, 120.15);
        let streets = Streets::new(
            Some(table_at(
                dir.path(),
                "streets.table",
                &[
                    (lat, lng, "莫干山路", "莫干山路"),
                    (lat, lng, "磊石路", "磊石路"),
                    (lat, lng, "梅墟路", "梅墟路"),
                    (lat, lng, "通惠南路", "通惠南路"),
                    (lat, lng, "华北路", "华北路"),
                    (lat, lng, "华北路", "Huabei Road"),
                    (lat, lng, "沪南路", "沪南路"),
                ],
            )),
            None,
        );
        let address = |atp: &[(&str, &str)]| {
            let mut tags = vec![("addr:country", "CN")];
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
        let line = |line: &str| address(&[("addr:street_address", line)]);
        let tags = |found: &[(&str, &str)]| {
            found
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<Vec<_>>()
        };
        let (found, unparsed) = line("浙江省杭州市拱墅区莫干山路813号5F").unwrap();
        assert_eq!(
            found,
            tags(&[
                ("addr:floor", "5"),
                ("addr:housenumber", "813"),
                ("addr:street", "莫干山路"),
            ])
        );
        // Without admin units, the province before the city stays.
        assert_eq!(unparsed, ["浙江省杭州市拱墅区"]);
        // After a county-level city, and after a subdistrict.
        let (found, _) = line("湖南省长沙市浏阳市磊石路29号一层").unwrap();
        assert_eq!(
            found,
            tags(&[
                ("addr:floor", "1"),
                ("addr:housenumber", "29"),
                ("addr:street", "磊石路"),
            ])
        );
        let (found, _) = line("杭州市萧山区新塘街道通惠南路667号").unwrap();
        assert_eq!(
            found,
            tags(&[("addr:housenumber", "667"), ("addr:street", "通惠南路")])
        );
        // A Shanghai lane, as OSM's addresses write it.
        let (found, _) = line("上海市闵行区沪南路2727弄5号").unwrap();
        assert_eq!(
            found,
            tags(&[("addr:housenumber", "5"), ("addr:street", "沪南路2727弄")])
        );
        // `starbucks_cn`: the street address holds only the province
        // and city, `addr:full` the address, and repeats them.
        let (found, unparsed) = address(&[
            ("addr:street_address", "浙江省宁波市"),
            (
                "addr:full",
                "浙江省宁波市, 浙江省宁波市高新区梅墟路496号1-257商铺, 宁波市, 315000",
            ),
        ])
        .unwrap();
        assert_eq!(
            found,
            tags(&[
                ("addr:housenumber", "496"),
                ("addr:postcode", "315000"),
                ("addr:street", "梅墟路"),
            ])
        );
        assert!(!unparsed.iter().any(|u| u == "浙江省宁波市"));
        // A floor right after the number, and another one later: only
        // the first goes to `addr:floor`.
        let (found, _) = line("莫干山路813号5F大悦城5楼").unwrap();
        assert_eq!(found.iter().filter(|(k, _)| k == "addr:floor").count(), 1);
        // English, with `No.`, by the street's `name:en`.
        let (found, unparsed) = line("No.379 Huabei Road, Gongshu District").unwrap();
        assert_eq!(
            found,
            tags(&[("addr:housenumber", "379"), ("addr:street", "华北路")])
        );
        assert_eq!(unparsed, ["Gongshu District"]);
        let (found, _) = line("No. 379, Huabei Road").unwrap();
        assert_eq!(
            found,
            tags(&[("addr:housenumber", "379"), ("addr:street", "华北路")])
        );
        // A street that OSM doesn't have nearby.
        assert_eq!(line("浙江省杭州市西湖区文三路478号"), None);
        let get = |a: &AtomicU64| a.load(Ordering::Relaxed);
        assert_eq!(get(&streets.counts.china_found), 6);
        assert_eq!(get(&streets.counts.china_no_street), 1);
        assert_eq!(get(&streets.counts.china_english), 2);
        assert_eq!(get(&streets.counts.taiwan_found), 0);
    }

    #[test]
    fn test_chinese_head() {
        assert_eq!(
            chinese_repeated_head("浙江省宁波市, 浙江省宁波市高新区"),
            ["浙江省宁波市", "浙江省宁波市"]
        );
        assert!(chinese_repeated_head("浙江省宁波市, 高新区").is_empty());
        assert!(chinese_repeated_head("浙江省宁波市高新区").is_empty());
        assert_eq!(chinese_province_before("江苏省"), Some("江苏省"));
        assert_eq!(
            chinese_province_before("苏州市, 广西壮族自治区"),
            Some("广西壮族自治区")
        );
        assert_eq!(chinese_province_before("苏州市"), None);
        assert_eq!(chinese_province_before("省"), None);
    }
}
