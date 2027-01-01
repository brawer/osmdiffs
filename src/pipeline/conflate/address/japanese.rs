//! Address lookups for Japan, as methods of [Streets]; see [super] for
//! how they fit together.

use super::*;

impl<'a> Streets<'a> {
    /// The address of `atp` in Japan from its one-line address `line`,
    /// as in `静岡県袋井市上山梨４丁目１番１号`: `addr:neighbourhood` as
    /// OSM spells the district (`上山梨四丁目`), and `addr:block_number`
    /// and `addr:housenumber` in ASCII digits (`1`, `1`).
    ///
    /// The explicit form `N番N号` is always residence indication
    /// (住居表示), so it needs only the district ([Streets::japanese_district]);
    /// if that isn't found, [Lookup::NoStreet]. A short form, as in
    /// `上山梨4-1-1` or `上山梨4丁目1-1`, may be land-lot numbers (地番)
    /// instead, so it is taken only if OSM already has an address with
    /// that district and block nearby, in the house-number index; this
    /// shows that the district numbers its blocks. Other forms, and
    /// short forms that OSM doesn't confirm, are [Lookup::Unsplit]. If
    /// ATP gives `addr:street` and `addr:housenumber` apart, which is
    /// rare in Japan, [Lookup::NoAddress].
    pub(super) fn lookup_japanese<'p>(
        &self,
        line: Option<&'p str>,
        atp: &Place,
        used: &mut Vec<&'p str>,
    ) -> Lookup {
        let c = &self.counts;
        let Some(line) = line else {
            return Lookup::NoAddress;
        };
        let (head, text, block, house, name) = if let Some(numbers) = explicit_numbers(line) {
            let head = numbers.head.trim_end();
            let Some((start, name)) = self.japanese_district(atp, head, None) else {
                c.japan_no_district.fetch_add(1, Ordering::Relaxed);
                return Lookup::NoStreet;
            };
            c.japan_found.fetch_add(1, Ordering::Relaxed);
            (
                &head[start..],
                numbers.text,
                numbers.block,
                numbers.house,
                name,
            )
        } else if let Some(numbers) = short_numbers(line) {
            let head = numbers.head.trim_end();
            let Some((start, name)) = self.japanese_district(atp, head, numbers.chome.as_deref())
            else {
                c.japan_short_no_district.fetch_add(1, Ordering::Relaxed);
                return Lookup::Unsplit;
            };
            if !self.osm_has_block(atp, name, &numbers.block) {
                c.japan_short_unconfirmed.fetch_add(1, Ordering::Relaxed);
                return Lookup::Unsplit;
            }
            c.japan_found_short.fetch_add(1, Ordering::Relaxed);
            (
                &head[start..],
                numbers.text,
                numbers.block,
                numbers.house,
                name,
            )
        } else {
            c.japan_no_numbers.fetch_add(1, Ordering::Relaxed);
            return Lookup::Unsplit;
        };
        used.extend([head, text]);
        let mut tags = vec![
            ("addr:block_number".to_string(), block),
            ("addr:housenumber".to_string(), house),
            ("addr:neighbourhood".to_string(), name.to_string()),
        ];
        tags.sort();
        Lookup::Found(tags)
    }

    /// The district of a Japanese address whose line before the numbers
    /// is `head`, as OSM spells it near `atp`, and where it starts in
    /// `head`: the name of a district in the neighbourhood-name index
    /// nearby with which `head` ends, as [district_start] compares them,
    /// such as the `name` of a `place=neighbourhood`, `quarter` or
    /// `suburb`, or the `addr:neighbourhood` of an address. With
    /// `chome`, the chōme that the numbers give (`4` in `上山梨4-1-1`),
    /// the name must have that chōme, and `head` must end with the rest
    /// of it. If several names match, the longest wins (`上山梨四丁目`
    /// over `上山梨`), and of its spellings, the one in the most cells,
    /// then the first.
    pub(super) fn japanese_district(
        &self,
        atp: &Place,
        head: &str,
        chome: Option<&str>,
    ) -> Option<(usize, &'a str)> {
        let table = self.neighbourhoods.as_ref()?;
        let suffix = chome.map(|chome| format!("{chome}丁目"));
        // The district's start in `head`, and its spellings.
        let mut best: Option<(usize, HashMap<&'a str, usize>)> = None;
        for candidate in table.near_cell(CellID(atp.s2_cell_id)) {
            let start = match &suffix {
                None => district_start(head, candidate.match_name),
                Some(suffix) => {
                    let key = japanese_key(candidate.match_name);
                    key.strip_suffix(suffix.as_str())
                        .filter(|base| !base.is_empty())
                        .and_then(|base| district_start(head, base))
                }
            };
            let Some(start) = start else {
                continue;
            };
            match &mut best {
                Some((at, spellings)) if *at == start => {
                    *spellings.entry(candidate.name).or_default() += 1;
                }
                Some((at, _)) if *at < start => {}
                _ => best = Some((start, HashMap::from([(candidate.name, 1)]))),
            }
        }
        let (start, spellings) = best?;
        let (name, _) = spellings
            .into_iter()
            .max_by(|(a, m), (b, n)| (m, b).cmp(&(n, a)))?;
        Some((start, name))
    }

    /// Whether OSM has an address near `atp` in the Japanese district
    /// `district`, as [japanese_key] compares them, with the block
    /// number `block`, in the house-number index.
    pub(super) fn osm_has_block(&self, atp: &Place, district: &str, block: &str) -> bool {
        let Some(table) = &self.house_numbers else {
            return false;
        };
        let wanted = japanese_key(district);
        table
            .near_cell(CellID(atp.s2_cell_id))
            .any(|row| row.match_name == block && japanese_key(row.name) == wanted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::conflate::address::tests::{place, table_at};

    #[test]
    fn test_japanese() {
        let dir = tempfile::tempdir().unwrap();
        // Fukuroi, Shizuoka.
        let (lat, lng) = (34.785, 137.903);
        let streets = Streets::new(
            None,
            Some(table_at(
                dir.path(),
                "neighbourhoods.table",
                &[
                    (lat, lng, "上山梨", "上山梨"),
                    (lat, lng, "上山梨四丁目", "上山梨四丁目"),
                    (lat + 0.01, lng, "上山梨四丁目", "上山梨四丁目"),
                    (lat, lng, "上山梨4丁目", "上山梨4丁目"),
                    (lat, lng, "山梨四丁目", "山梨四丁目"),
                    (lat, lng, "1丁目", "1丁目"),
                    (lat, lng, "大山町", "大山町"),
                    // Too far away.
                    (lat + 0.1, lng, "高尾町", "高尾町"),
                ],
            )),
        )
        // OSM's addresses on block 1 of 上山梨四丁目, with the chōme
        // written apart, and on block 7 of 大山町.
        .with_house_numbers(Some(table_at(
            dir.path(),
            "house-numbers.table",
            &[
                (lat, lng, "上山梨4丁目", "1"),
                (lat, lng, "大山町", "7"),
                (lat + 0.1, lng, "上山梨四丁目", "2"),
            ],
        )));
        let address = |line: &str, osm: &'static [(&'static str, &'static str)]| {
            let p = place(lat, lng, &[("addr:country", "JP"), ("addr:full", line)]);
            streets.address(&p, Some(osm.iter().copied())).map(|a| {
                (
                    a.tags,
                    a.unparsed.into_iter().map(|u| u.text).collect::<Vec<_>>(),
                )
            })
        };
        let found = |n: &str, block: &str, house: &str| {
            vec![
                ("addr:block_number".to_string(), block.to_string()),
                ("addr:housenumber".to_string(), house.to_string()),
                ("addr:neighbourhood".to_string(), n.to_string()),
            ]
        };
        let (tags, unparsed) = address(
            "静岡県袋井市上山梨４丁目１番１号",
            &[("addr:block_number", "1"), ("addr:housenumber", "1")],
        )
        .unwrap();
        assert_eq!(tags, found("上山梨四丁目", "1", "1"));
        assert_eq!(unparsed, ["静岡県袋井市"]);
        let (tags, _) = address(
            "静岡県袋井市上山梨4丁目12番3号　ABCビル",
            &[("addr:block_number", "１２"), ("addr:housenumber", "4")],
        )
        .unwrap();
        assert_eq!(tags, found("上山梨四丁目", "12", "3"));
        let (tags, _) = address(
            "静岡県袋井市上山梨4丁目12番3号",
            &[("addr:block_number", "12番"), ("addr:housenumber", "３号")],
        )
        .unwrap();
        assert_eq!(tags, found("上山梨四丁目", "12", "3"));
        let (tags, _) = address("袋井市大山町5番6号", &[]).unwrap();
        assert_eq!(tags, found("大山町", "5", "6"));
        // Short forms, on a block that OSM has an address on.
        let (tags, unparsed) = address("静岡県袋井市上山梨４丁目１－１", &[]).unwrap();
        assert_eq!(tags, found("上山梨四丁目", "1", "1"));
        assert_eq!(unparsed, ["静岡県袋井市"]);
        let (tags, _) = address("袋井市上山梨4-1-23 2F", &[]).unwrap();
        let mut with_floor = found("上山梨四丁目", "1", "23");
        with_floor.push(("addr:floor".to_string(), "2".to_string()));
        with_floor.sort();
        assert_eq!(tags, with_floor);
        // ... but not on another block, nor in another chōme, nor
        // without a chōme, where they may be land lots.
        assert_eq!(address("袋井市上山梨4-2-1", &[]), None);
        assert_eq!(address("袋井市上山梨3-1-1", &[]), None);
        assert_eq!(address("袋井市大山町7-1", &[]), None);
        assert_eq!(address("静岡県袋井市上山梨２８２６番地", &[]), None);
        // A district that OSM doesn't know nearby, nor its chōme.
        assert_eq!(address("静岡県袋井市高尾町1番2号", &[]), None);
        assert_eq!(address("静岡県袋井市本町1丁目2番3号", &[]), None);
        let c = &streets.counts;
        let get = |a: &AtomicU64| a.load(Ordering::Relaxed);
        assert_eq!(get(&c.japan_found), 4);
        assert_eq!(get(&c.japan_found_short), 2);
        assert_eq!(get(&c.japan_short_unconfirmed), 1);
        assert_eq!(get(&c.japan_short_no_district), 1);
        assert_eq!(get(&c.japan_no_numbers), 2);
        assert_eq!(get(&c.japan_no_district), 2);
        assert_eq!(get(&c.osm_same_block), 2);
        assert_eq!(get(&c.osm_other_block), 1);
    }
}
