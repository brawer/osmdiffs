//! Disk-based table of OpenStreetMap's administrative units and place
//! areas -- states, municipalities, districts, neighbourhoods -- for
//! finding the units that a point lies in
//! ([brawer/osmdiffs#1188](https://github.com/brawer/osmdiffs/issues/1188);
//! see `docs/notes/2026-12-12-admin-units.md`).
//!
//! Each unit has a kind (such as `admin_level=8` or `place=suburb`),
//! its `name` and `ref` as OSM spells them, for output, a sorted set
//! of *match keys*, all its names folded by the caller, for matching,
//! and a simplified polygon. The polygon is stored in a
//! form that [AdminUnit::contains] can test in place, right on the
//! memory-mapped file, without decoding it first: see *Polygons* below.
//! To find the units around a
//! point without reading every polygon, each unit is also covered by a
//! handful of [S2 cells](https://s2geometry.io/devguide/s2cell_hierarchy)
//! at mixed levels, and the table has one row per (cell, unit), sorted
//! by cell. A row may be marked *interior*: every point of the cell is
//! in the unit, so no polygon test is needed.
//!
//! # File format
//!
//! All numbers are little-endian. Every array starts at a multiple of
//! 8 bytes.
//!
//! ```text
//! byte 0..8:     magic "admunit7"
//! byte 8..16:    unit count
//! byte 16..24:   row count
//! byte 24..32:   string count
//! byte 32..40:   kind count
//! byte 40..48:   length of the names array
//! byte 48..56:   bit set of the S2 levels that the cells array uses
//! byte 56..64:   offset of the units array
//! byte 64..72:   offset of the names array
//! byte 72..80:   offset of the kinds array
//! byte 80..88:   offset of the cells array
//! byte 88..96:   offset of the rows array
//! byte 96..104:  offset of the starts array
//! byte 104..112: offset of the chars array
//! byte 112..120: offset of the geometries
//! byte 120..128: total size of the geometries, in bytes
//! byte 128..136: version of the folding that made the match keys
//! byte 136..144: match key count
//! byte 144..152: offset of the hashes array
//! byte 152..160: offset of the outputs array
//! byte 160..168: ISO 3166 code count
//! byte 168..176: offset of the codes array
//!
//! units:  `unit count` records of 48 bytes: OSM feature id (u64, as
//!         encoded by `pipeline::osm::encode_feature_id`), polygon
//!         offset (u64, relative to the geometries), polygon length
//!         (u32), kind (u16), match key count (u16), index of the
//!         unit's first match key (u32), string index of its `name`
//!         (u32), string index of its `ref` or u32::MAX (u32), index of
//!         its first name in a single language in the names array
//!         (u32), count of those names (u32), number of its Wikidata
//!         item, such as 39 for Q39, or 0 for none or one beyond
//!         u32::MAX (u32)
//! hashes: `match key count` hashes (u128) of the units' match keys,
//!         see [key_hash]; each unit's sorted. The units array is a
//!         multiple of 16 bytes long, so this array starts at one
//! outputs: `match key count` string indices (u32), aligned 1:1 with
//!         the hashes, with the [NameKind] in the top two bits: the
//!         name that a match on the key gives
//! codes:  `ISO 3166 code count` pairs (u32, u32) of a unit index
//!         and the string index of an ISO 3166-1 code of the unit,
//!         such as `CH`, or of an ISO 3166-2 code, such as `CH-ZH`,
//!         or of a country that claims the unit by its `claimed_by`
//!         tag, as `claimed_by=RU`; sorted by unit, only for units
//!         with a code or claim
//! names:  each unit's names in single languages, as pairs of string
//!         indices (u32): the language, such as `fr`, and the name
//! kinds:  `kind count` string indices (u32)
//! cells:  `row count` S2 cell ids (u64), sorted ascending
//! rows:   `row count` unit indices (u32), aligned 1:1 with the cells
//!         array; the top bit marks an interior cell
//! starts: `string count + 1` byte offsets (u64) into the chars array;
//!         the last is the size of the chars array
//! chars:  the UTF-8 bytes of every string, concatenated
//! geoms:  each unit's polygon, see below; each starts at a multiple
//!         of 8 bytes
//! ```
//!
//! # Polygons
//!
//! A unit's polygon is the set of all edges of all its rings, outer
//! rings and holes alike. A point is inside if a ray from it towards
//! the east crosses an odd number of edges, the classic even–odd test;
//! this works for holes and for several polygons too, as long as they
//! don't overlap. Coordinates are degrees times 10⁷ as `i32`, about
//! 1 cm apart, so the test is exact integer arithmetic.
//!
//! To touch only the few edges that the ray can cross, the polygon's
//! latitude span is cut into *bands* of equal height, and each band
//! lists the edges that reach into it; an edge spanning several bands
//! is listed in each. A test finds the point's band by one division,
//! and looks at that band's edges only. The number of bands is chosen
//! at build time, about one band per two edges, but fewer when long
//! north–south edges would be listed in too many bands.
//!
//! ```text
//! byte 0..16:   bounding box: west, south, east, north (i32)
//! byte 16..20:  vertex count (u32)
//! byte 20..24:  band count (u32)
//! byte 24..28:  index width in bytes, 2 or 4 (u32)
//! byte 28..32:  reserved
//! vertices:     `vertex count` pairs of longitude, latitude (i32);
//!               the rings one after another, each closed by repeating
//!               its first vertex
//! band starts:  `band count + 1` indices into the edges array
//! edges:        for each band, the index of the first vertex of every
//!               edge reaching into the band; the edge runs from that
//!               vertex to the next
//! ```
//!
//! Indices are `u16` if they all fit, else `u32`. Horizontal edges are
//! left out, since a ray towards the east never crosses one.

use anyhow::{Context, Result};
use geo::MultiPolygon;
use memmap2::Mmap;
use s2::cellid::CellID;
use std::{
    collections::HashMap,
    fs::{File, remove_file, rename},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

use super::layout::{Strings, align8, chars_len, pad, slice, tmp_path, write_strings};

/// Polygon coordinates are degrees times this, as `i32`.
const SCALE: f64 = 1e7;

/// 360 degrees, in polygon coordinates.
const FULL_TURN: i64 = 3_600_000_000;

/// Size of a polygon's header, in bytes; see the module documentation.
const POLYGON_HEADER_SIZE: usize = 32;

/// Magic bytes identifying an `AdminTable` file.
const FILE_SIGNATURE: &[u8; 8] = b"admunit7";

/// How a claim is stored in the codes array: `claimed_by=RU`.
const CLAIM_PREFIX: &str = "claimed_by=";

/// Size of the file header, in bytes.
const HEADER_SIZE: usize = 22 * 8;

/// The bits of a name reference that hold its [NameKind].
const NAME_KIND_SHIFT: u32 = 30;

/// Size of one record in the units array, in bytes.
const UNIT_SIZE: usize = 48;

/// A unit's `ref` string when it has none.
const NO_REF: u32 = u32::MAX;

/// The bit of a row's unit index that marks an interior cell.
const INTERIOR: u32 = 1 << 31;

/// What kind of name a unit's name or match key is, from the OSM key
/// it came from; see `pipeline::osm::admin::unit_names`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NameKind {
    /// `name`, `name:fr`, `official_name`, `int_name`, a `ref`.
    Current = 0,
    /// `alt_name`, `short_name`, `loc_name`, `nat_name`, `reg_name`.
    Alternative = 1,
    /// `old_name`: what the unit was called before.
    Historic = 2,
}

impl NameKind {
    fn from_bits(bits: u32) -> NameKind {
        match bits {
            0 => NameKind::Current,
            1 => NameKind::Alternative,
            _ => NameKind::Historic,
        }
    }
}

/// A unit to be written by [AdminTableWriter::add].
pub struct NewAdminUnit<'n> {
    /// The OSM feature id, as encoded by
    /// `pipeline::osm::encode_feature_id`.
    pub feature_id: u64,
    /// Such as `admin_level=8` or `place=suburb`.
    pub kind: &'n str,
    /// The unit's `name`, as OSM spells it.
    pub name: &'n str,
    /// The unit's code for addresses, such as `CA` or `ZH`, if any.
    pub reference: Option<&'n str>,
    /// The unit's names in single languages, such as `("fr",
    /// "Bienne")`, for output.
    pub localized: &'n [(&'n str, &'n str)],
    /// All of the unit's names, folded by the caller for matching (see
    /// [AdminUnit::match_key]), with their kinds and the name that a
    /// match should give. A key from several names keeps the one of the
    /// first kind.
    pub keys: &'n [(&'n str, NameKind, &'n str)],
    /// The number of the unit's Wikidata item, such as 39 for `Q39`,
    /// from its `wikidata` tag; never 0. The table keeps it in 32 bits,
    /// which will last for a long while; one beyond is left out.
    pub wikidata_id: Option<u64>,
    /// The unit's ISO 3166-1 alpha-2 code, such as `CH`, if it has one.
    pub iso3166_1: Option<&'n str>,
    /// The unit's ISO 3166-2 code, such as `CH-ZH`, if it has one.
    pub iso3166_2: Option<&'n str>,
    /// The ISO 3166-1 codes of the countries that claim the unit, from
    /// its `claimed_by` tag, such as `["RU"]`; OpenStreetMap sets it on
    /// boundaries in disputed areas.
    pub claimed_by: &'n [&'n str],
    /// The unit's polygons, simplified and grown; they must not
    /// overlap.
    pub geometry: &'n MultiPolygon,
    /// The S2 cells covering the unit, and for each whether it is
    /// interior, i.e. lies wholly inside the unit.
    pub covering: &'n [(CellID, bool)],
}

/// Writes an [AdminTable], one unit at a time.
///
/// Strings, kinds and rows are kept in memory until [Self::finish]:
/// on the planet, a few million strings and about 10 million rows, a
/// few hundred MB. Polygons and unit records go to temporary files
/// right away.
pub struct AdminTableWriter {
    out: PathBuf,
    units: BufWriter<File>,
    units_path: PathBuf,
    geoms: BufWriter<File>,
    geoms_path: PathBuf,
    geoms_len: u64,
    unit_count: u32,
    names: Vec<u32>,
    strings: HashMap<String, u32>,
    string_list: Vec<String>,
    kinds: Vec<u32>,
    kind_index: HashMap<u32, u16>,
    rows: Vec<(u64, u32)>,
    key_version: u64,
    hashes: Vec<u128>,
    outputs: Vec<u32>,
    /// See [NewAdminUnit::iso3166_1] and [NewAdminUnit::iso3166_2]:
    /// (unit index, string index).
    iso_codes: Vec<(u32, u32)>,
}

impl AdminTableWriter {
    /// Starts writing a table at `out`, whose match keys come from
    /// version `key_version` of the caller's folding.
    pub fn create(out: &Path, key_version: u64) -> Result<AdminTableWriter> {
        let units_path = tmp_path(out, "units.tmp");
        let geoms_path = tmp_path(out, "geoms.tmp");
        Ok(AdminTableWriter {
            out: out.to_path_buf(),
            units: BufWriter::new(File::create(&units_path)?),
            units_path,
            geoms: BufWriter::new(File::create(&geoms_path)?),
            geoms_path,
            geoms_len: 0,
            unit_count: 0,
            names: Vec::new(),
            strings: HashMap::new(),
            string_list: Vec::new(),
            kinds: Vec::new(),
            kind_index: HashMap::new(),
            rows: Vec::new(),
            key_version,
            hashes: Vec::new(),
            outputs: Vec::new(),
            iso_codes: Vec::new(),
        })
    }

    fn intern(&mut self, s: &str) -> u32 {
        if let Some(i) = self.strings.get(s) {
            return *i;
        }
        let i = self.string_list.len() as u32;
        self.strings.insert(s.to_string(), i);
        self.string_list.push(s.to_string());
        i
    }

    /// Adds `unit`, and returns the number of bytes of its polygon.
    pub fn add(&mut self, unit: &NewAdminUnit) -> Result<usize> {
        anyhow::ensure!(!unit.name.is_empty(), "admin unit without a name");
        anyhow::ensure!(self.unit_count < INTERIOR - 1, "too many admin units");
        let kind_string = self.intern(unit.kind);
        let kind = match self.kind_index.get(&kind_string) {
            Some(k) => *k,
            None => {
                let k = u16::try_from(self.kinds.len()).context("too many admin unit kinds")?;
                self.kinds.push(kind_string);
                self.kind_index.insert(kind_string, k);
                k
            }
        };
        let name = self.intern(unit.name);
        let reference = match unit.reference {
            Some(r) => self.intern(r),
            None => NO_REF,
        };
        let first_key = u32::try_from(self.hashes.len()).context("too many admin unit keys")?;
        let mut keys: Vec<(u128, NameKind, &str)> = unit
            .keys
            .iter()
            .map(|(key, kind, output)| (key_hash(key), *kind, *output))
            .collect();
        keys.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        keys.dedup_by(|a, b| a.0 == b.0);
        let key_count = u16::try_from(keys.len()).context("too many admin unit match keys")?;
        for (hash, kind, output) in keys {
            let o = self.intern(output);
            anyhow::ensure!(o < 1 << NAME_KIND_SHIFT, "too many admin unit strings");
            self.hashes.push(hash);
            self.outputs.push(o | (kind as u32) << NAME_KIND_SHIFT);
        }
        let first_localized = u32::try_from(self.names.len())?;
        let localized_count = u32::try_from(unit.localized.len())?;
        for (lang, value) in unit.localized {
            let (l, v) = (self.intern(lang), self.intern(value));
            self.names.push(l);
            self.names.push(v);
        }
        let mut polygon = encode_polygon(unit.geometry);
        polygon.resize(align8(polygon.len() as u64) as usize, 0);
        self.geoms.write_all(&polygon)?;

        let index = self.unit_count;
        for code in [unit.iso3166_1, unit.iso3166_2].into_iter().flatten() {
            let code = self.intern(code);
            self.iso_codes.push((index, code));
        }
        for country in unit.claimed_by {
            let claim = self.intern(&format!("{CLAIM_PREFIX}{country}"));
            self.iso_codes.push((index, claim));
        }
        self.units.write_all(&unit.feature_id.to_le_bytes())?;
        self.units.write_all(&self.geoms_len.to_le_bytes())?;
        self.units
            .write_all(&u32::try_from(polygon.len())?.to_le_bytes())?;
        self.units.write_all(&kind.to_le_bytes())?;
        self.units.write_all(&key_count.to_le_bytes())?;
        for value in [
            first_key,
            name,
            reference,
            first_localized,
            localized_count,
            unit.wikidata_id
                .and_then(|id| u32::try_from(id).ok())
                .unwrap_or(0),
        ] {
            self.units.write_all(&value.to_le_bytes())?;
        }
        self.geoms_len += polygon.len() as u64;
        self.unit_count += 1;

        for (cell, interior) in unit.covering {
            let flag = if *interior { INTERIOR } else { 0 };
            self.rows.push((cell.0, index | flag));
        }
        Ok(polygon.len())
    }

    /// Writes the table, and opens it.
    pub fn finish<'a>(mut self) -> Result<AdminTable<'a>> {
        self.units.flush()?;
        self.geoms.flush()?;
        self.rows.sort_unstable();
        self.rows.dedup();
        let mut levels = 0_u64;
        for (cell, _) in &self.rows {
            levels |= 1 << CellID(*cell).level();
        }

        let unit_count = self.unit_count as u64;
        let row_count = self.rows.len() as u64;
        let string_count = self.string_list.len() as u64;
        let kind_count = self.kinds.len() as u64;
        let name_count = self.names.len() as u64;
        let chars_len = chars_len(&self.string_list);

        let key_count = self.hashes.len() as u64;
        let units_offset = HEADER_SIZE as u64;
        let hashes_offset = units_offset + unit_count * UNIT_SIZE as u64;
        let outputs_offset = hashes_offset + key_count * 16;
        let iso_count = self.iso_codes.len() as u64;
        let iso_offset = outputs_offset + key_count * 4;
        let names_offset = iso_offset + iso_count * 8;
        let kinds_offset = names_offset + name_count * 4;
        let cells_offset = align8(kinds_offset + kind_count * 4);
        let rows_offset = cells_offset + row_count * 8;
        let starts_offset = align8(rows_offset + row_count * 4);
        let chars_offset = starts_offset + (string_count + 1) * 8;
        let geoms_offset = align8(chars_offset + chars_len);

        let tmp_out = tmp_path(&self.out, "tmp");
        let mut w = BufWriter::new(File::create(&tmp_out)?);
        w.write_all(FILE_SIGNATURE)?;
        for value in [
            unit_count,
            row_count,
            string_count,
            kind_count,
            name_count,
            levels,
            units_offset,
            names_offset,
            kinds_offset,
            cells_offset,
            rows_offset,
            starts_offset,
            chars_offset,
            geoms_offset,
            self.geoms_len,
            self.key_version,
            key_count,
            hashes_offset,
            outputs_offset,
            iso_count,
            iso_offset,
        ] {
            w.write_all(&value.to_le_bytes())?;
        }
        std::io::copy(&mut File::open(&self.units_path)?, &mut w)?;
        for h in &self.hashes {
            w.write_all(&h.to_le_bytes())?;
        }
        for o in &self.outputs {
            w.write_all(&o.to_le_bytes())?;
        }
        for (unit, code) in &self.iso_codes {
            w.write_all(&unit.to_le_bytes())?;
            w.write_all(&code.to_le_bytes())?;
        }
        for n in &self.names {
            w.write_all(&n.to_le_bytes())?;
        }
        for k in &self.kinds {
            w.write_all(&k.to_le_bytes())?;
        }
        pad(&mut w, kinds_offset + kind_count * 4, cells_offset)?;
        for (cell, _) in &self.rows {
            w.write_all(&cell.to_le_bytes())?;
        }
        for (_, unit) in &self.rows {
            w.write_all(&unit.to_le_bytes())?;
        }
        pad(&mut w, rows_offset + row_count * 4, starts_offset)?;
        write_strings(&mut w, &self.string_list)?;
        pad(&mut w, chars_offset + chars_len, geoms_offset)?;
        std::io::copy(&mut File::open(&self.geoms_path)?, &mut w)?;
        w.flush()?;
        drop(w);
        remove_file(&self.units_path)?;
        remove_file(&self.geoms_path)?;
        rename(&tmp_out, &self.out)?;
        AdminTable::open(&self.out)
    }
}

/// Read-only, memory-mapped table of admin units; see the module
/// documentation.
pub struct AdminTable<'a> {
    _mmap: Mmap,
    path: PathBuf,
    units: &'a [u8],
    names: &'a [u32],
    kinds: &'a [u32],
    cells: &'a [u64],
    rows: &'a [u32],
    strings: Strings<'a>,
    geoms: &'a [u8],
    levels: Vec<u64>,
    key_version: u64,
    hashes: &'a [u128],
    outputs: &'a [u32],
    /// Pairs of unit index and string index; see [AdminUnit::iso_codes].
    iso_codes: &'a [u32],
}

/// One unit of an [AdminTable].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdminUnit<'a> {
    table: &'a AdminTable<'a>,
    /// The unit's position in the table.
    pub index: u32,
}

/// What one [AdminTable::units_at] call did, for logging.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AdminLookupStats {
    /// Rows found for the point's cells.
    pub rows: u32,
    /// Units found through an interior row, without a polygon test.
    pub interior_hits: u32,
    /// Polygon tests made.
    pub polygon_tests: u32,
    /// Polygon tests that found the point inside.
    pub polygon_hits: u32,
    /// Edges looked at by the polygon tests.
    pub edge_tests: u32,
}

impl<'a> AdminTable<'a> {
    /// Opens a table written by [AdminTableWriter].
    pub fn open(path: &Path) -> Result<AdminTable<'a>> {
        let file = File::open(path)?;
        // SAFETY: We don't modify the file while it is mapped into memory.
        let mmap = unsafe { Mmap::map(&file)? };
        if mmap.len() < HEADER_SIZE || &mmap[0..8] != FILE_SIGNATURE {
            anyhow::bail!("not an AdminTable: {}", path.display());
        }
        let header = |i: usize| -> Result<usize> {
            let bytes: [u8; 8] = mmap[i * 8..i * 8 + 8].try_into()?;
            Ok(usize::try_from(u64::from_le_bytes(bytes))?)
        };
        let bad = |what: &str| format!("bad {what} array in {}", path.display());
        let (unit_count, row_count) = (header(1)?, header(2)?);
        let (string_count, kind_count, name_count) = (header(3)?, header(4)?, header(5)?);
        let level_bits = header(6)? as u64;
        let units: &'a [u8] =
            slice(&mmap, header(7)?, unit_count * UNIT_SIZE).with_context(|| bad("units"))?;
        let names: &'a [u32] =
            slice(&mmap, header(8)?, name_count).with_context(|| bad("names"))?;
        let kinds: &'a [u32] =
            slice(&mmap, header(9)?, kind_count).with_context(|| bad("kinds"))?;
        let cells: &'a [u64] =
            slice(&mmap, header(10)?, row_count).with_context(|| bad("cells"))?;
        let rows: &'a [u32] = slice(&mmap, header(11)?, row_count).with_context(|| bad("rows"))?;
        let strings = Strings::open(&mmap, header(12)?, header(13)?, string_count)
            .with_context(|| format!("bad strings in {}", path.display()))?;
        let geoms: &'a [u8] =
            slice(&mmap, header(14)?, header(15)?).with_context(|| bad("geometries"))?;
        let levels = (0..=30).filter(|l| level_bits & (1 << l) != 0).collect();
        let key_version = header(16)? as u64;
        let key_count = header(17)?;
        let hashes: &'a [u128] =
            slice(&mmap, header(18)?, key_count).with_context(|| bad("hashes"))?;
        let outputs: &'a [u32] =
            slice(&mmap, header(19)?, key_count).with_context(|| bad("outputs"))?;
        let iso_codes: &'a [u32] =
            slice(&mmap, header(21)?, 2 * header(20)?).with_context(|| bad("codes"))?;
        Ok(AdminTable {
            iso_codes,
            key_version,
            hashes,
            outputs,
            _mmap: mmap,
            path: path.to_path_buf(),
            units,
            names,
            kinds,
            cells,
            rows,
            strings,
            geoms,
            levels,
        })
    }

    /// The version of the folding that made the match keys, as given
    /// to [AdminTableWriter::create].
    pub fn key_version(&self) -> u64 {
        self.key_version
    }

    /// The number of units.
    pub fn len(&self) -> usize {
        self.units.len() / UNIT_SIZE
    }

    /// The number of (cell, unit) rows.
    pub fn row_count(&self) -> usize {
        self.cells.len()
    }

    /// The number of distinct strings.
    pub fn string_count(&self) -> usize {
        self.strings.len()
    }

    /// The kinds of unit, such as `admin_level=8`, in the order of
    /// [AdminUnit::kind_index].
    pub fn kinds(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.kinds.iter().map(|k| self.string(*k))
    }

    /// The unit at `index`.
    pub fn unit(&'a self, index: u32) -> AdminUnit<'a> {
        AdminUnit { table: self, index }
    }

    /// The units whose polygon contains the point at `lat`, `lng`, in
    /// no particular order. `stats` counts what the lookup did.
    pub fn units_at(
        &'a self,
        lat: f64,
        lng: f64,
        stats: &mut AdminLookupStats,
    ) -> Vec<AdminUnit<'a>> {
        let leaf = CellID::from(s2::latlng::LatLng::from_degrees(lat, lng));
        let (x, y) = (fixed(lng) as i64, fixed(lat) as i64);
        let mut found: Vec<AdminUnit<'a>> = Vec::new();
        for level in &self.levels {
            let cell = leaf.parent(*level).0;
            let start = self.cells.partition_point(|c| u64::from_le(*c) < cell);
            let end = start + self.cells[start..].partition_point(|c| u64::from_le(*c) == cell);
            for row in &self.rows[start..end] {
                let row = u32::from_le(*row);
                let index = row & !INTERIOR;
                stats.rows += 1;
                if found.iter().any(|u| u.index == index) {
                    continue;
                }
                let unit = self.unit(index);
                if row & INTERIOR != 0 {
                    stats.interior_hits += 1;
                    found.push(unit);
                    continue;
                }
                stats.polygon_tests += 1;
                if unit.contains_fixed(x, y, &mut stats.edge_tests) {
                    stats.polygon_hits += 1;
                    found.push(unit);
                }
            }
        }
        found
    }

    fn string(&self, idx: u32) -> &'a str {
        self.strings.get(u32::from_le(idx) as usize)
    }
}

impl<'a> AdminUnit<'a> {
    fn record(&self) -> &'a [u8] {
        let start = self.index as usize * UNIT_SIZE;
        &self.table.units[start..start + UNIT_SIZE]
    }

    fn u64_at(&self, offset: usize) -> u64 {
        u64::from_le_bytes(
            self.record()[offset..offset + 8]
                .try_into()
                .expect("8 bytes"),
        )
    }

    fn u32_at(&self, offset: usize) -> u32 {
        u32::from_le_bytes(
            self.record()[offset..offset + 4]
                .try_into()
                .expect("4 bytes"),
        )
    }

    /// The OSM feature id, as encoded by
    /// `pipeline::osm::encode_feature_id`.
    pub fn feature_id(&self) -> u64 {
        self.u64_at(0)
    }

    /// The position of [Self::kind] in [AdminTable::kinds].
    pub fn kind_index(&self) -> u16 {
        u16::from_le_bytes(self.record()[20..22].try_into().expect("2 bytes"))
    }

    /// Such as `admin_level=8` or `place=suburb`.
    pub fn kind(&self) -> &'a str {
        self.table
            .string(self.table.kinds[self.kind_index() as usize])
    }

    /// The unit's `admin_level`, such as 8 for `admin_level=8`, or
    /// `None` for a place area such as `place=suburb`.
    #[allow(dead_code)] // for `address.context`, to come
    pub fn admin_level(&self) -> Option<u8> {
        self.kind().strip_prefix("admin_level=")?.parse().ok()
    }

    /// The unit's `name`, as OSM spells it.
    pub fn name(&self) -> &'a str {
        self.table.string(self.u32_at(28).to_le())
    }

    /// The unit's code for addresses, such as `CA` for California or
    /// `ZH` for the canton of Zürich, if it has one; see
    /// `pipeline::osm::admin::unit_ref`.
    #[allow(dead_code)] // for the uses in #1185
    pub fn reference(&self) -> Option<&'a str> {
        let r = self.u32_at(32);
        (r != NO_REF).then(|| self.table.string(r.to_le()))
    }

    /// The number of the unit's Wikidata item, such as 39 for `Q39`
    /// (Switzerland), from its `wikidata` tag, if it has one.
    #[allow(dead_code)] // for `address.context`, to come
    pub fn wikidata_id(&self) -> Option<u64> {
        let id = self.u32_at(44);
        (id != 0).then_some(u64::from(id))
    }

    /// The unit's ISO 3166-1 alpha-2 code, such as `CH` for
    /// Switzerland, from its `ISO3166-1:alpha2` or `ISO3166-1` tag, if it
    /// has one.
    pub fn iso3166_1(&self) -> Option<&'a str> {
        self.iso_codes().find(|c| !c.contains('-'))
    }

    /// The ISO 3166-1 codes of the countries that claim the unit, from
    /// its `claimed_by` tag, such as `RU`.
    pub fn claimed_by(&self) -> impl Iterator<Item = &'a str> + 'a {
        self.codes().filter_map(|c| c.strip_prefix(CLAIM_PREFIX))
    }

    /// The unit's ISO 3166-2 code, such as `CH-ZH` for the canton of
    /// Zürich, from its `ISO3166-2` tag, if it has one.
    pub fn iso3166_2(&self) -> Option<&'a str> {
        self.iso_codes().find(|c| c.contains('-'))
    }

    /// The unit's ISO 3166 codes, of either kind.
    fn iso_codes(&self) -> impl Iterator<Item = &'a str> + 'a {
        self.codes().filter(|c| !c.starts_with(CLAIM_PREFIX))
    }

    /// The entries of the codes array for the unit: its ISO 3166 codes
    /// and its claims.
    fn codes(&self) -> impl Iterator<Item = &'a str> + 'a {
        let table = self.table;
        let index = self.index;
        let pairs = table.iso_codes.as_chunks::<2>().0;
        let start = pairs.partition_point(|[unit, _]| u32::from_le(*unit) < index);
        pairs[start..]
            .iter()
            .take_while(move |[unit, _]| u32::from_le(*unit) == index)
            .map(move |[_, code]| table.string(u32::from_le(*code)))
    }

    /// The range of the unit's match keys in the hashes and outputs.
    fn key_range(&self) -> std::ops::Range<usize> {
        let first = self.u32_at(24) as usize;
        let count = u16::from_le_bytes(self.record()[22..24].try_into().expect("2 bytes")) as usize;
        first..first + count
    }

    fn output(&self, i: usize) -> (NameKind, &'a str) {
        let o = u32::from_le(self.table.outputs[i]);
        let string = o & ((1 << NAME_KIND_SHIFT) - 1);
        (
            NameKind::from_bits(o >> NAME_KIND_SHIFT),
            self.table.string(string.to_le()),
        )
    }

    /// The unit's names in single languages, such as `("fr", "Bienne")`
    /// for OSM's `name:fr=Bienne`.
    pub fn localized_names(&self) -> impl Iterator<Item = (&'a str, &'a str)> + 'a {
        let start = self.u32_at(36) as usize;
        let count = self.u32_at(40) as usize;
        let table = self.table;
        table.names[start..start + 2 * count]
            .as_chunks::<2>()
            .0
            .iter()
            .map(move |[lang, name]| (table.string(*lang), table.string(*name)))
    }

    /// The hashes of the unit's match keys (see [key_hash]), sorted,
    /// with their kinds and outputs.
    #[allow(dead_code)] // for debugging and tests
    pub fn match_keys(&self) -> impl Iterator<Item = (u128, NameKind, &'a str)> + 'a {
        let unit = *self;
        self.key_range().map(move |i| {
            let (kind, output) = unit.output(i);
            (u128::from_le(unit.table.hashes[i]), kind, output)
        })
    }

    /// If one of the unit's names has the match key `key`, that name's
    /// kind, and the name that a match on it should give, as OSM spells
    /// it: `Bienne` for a French name, the current `name` for an old
    /// one. `key` must be folded the same way as the table's keys; see
    /// [AdminTable::key_version]. Compares hashes only; see [key_hash]
    /// for why that is safe.
    pub fn match_key(&self, key: &str) -> Option<(NameKind, &'a str)> {
        let range = self.key_range();
        let hash = key_hash(key);
        let hashes = &self.table.hashes[range.clone()];
        let i = hashes
            .binary_search_by(|h| u128::from_le(*h).cmp(&hash))
            .ok()?;
        Some(self.output(range.start + i))
    }

    /// The bytes of the unit's polygon; see the module documentation.
    fn polygon(&self) -> &'a [u8] {
        let offset = self.u64_at(8) as usize;
        let len = self.u32_at(16) as usize;
        self.table
            .geoms
            .get(offset..offset + len)
            .unwrap_or_default()
    }

    /// The bounding box of the unit's polygon.
    #[cfg(test)]
    pub(crate) fn bounding_rect(&self) -> Option<geo::Rect> {
        let p = self.polygon();
        let deg = |at: usize| i32_at(p, at) as f64 / SCALE;
        (p.len() >= POLYGON_HEADER_SIZE && u32_at(p, 16) > 0).then(|| {
            geo::Rect::new(
                geo::coord! { x: deg(0), y: deg(4) },
                geo::coord! { x: deg(8), y: deg(12) },
            )
        })
    }

    /// The size of the unit's polygon in bytes, its number of vertices,
    /// bands and listed edges, and the width of its indices.
    #[cfg(test)]
    pub(crate) fn polygon_sizes(&self) -> [usize; 5] {
        let p = self.polygon();
        let (vertices, bands, width) = (
            u32_at(p, 16) as usize,
            u32_at(p, 20) as usize,
            u32_at(p, 24) as usize,
        );
        let listed = (p.len() - POLYGON_HEADER_SIZE - vertices * 8) / width - bands - 1;
        [p.len(), vertices, bands, listed, width]
    }

    /// Whether the unit's polygon contains the point at `lat`, `lng`.
    /// A point on the polygon's border may count as inside or outside.
    #[cfg(test)]
    pub fn contains(&self, lat: f64, lng: f64) -> bool {
        let mut edge_tests = 0;
        self.contains_fixed(fixed(lng) as i64, fixed(lat) as i64, &mut edge_tests)
    }

    /// Like [Self::contains], for a point in polygon coordinates, and
    /// adding the number of edges looked at to `edge_tests`. A polygon
    /// across the antimeridian may have longitudes beyond ±180°, so the
    /// point is also tried 360° east and west.
    fn contains_fixed(&self, x: i64, y: i64, edge_tests: &mut u32) -> bool {
        let p = self.polygon();
        if p.len() < POLYGON_HEADER_SIZE {
            return false;
        }
        let (west, south) = (i32_at(p, 0) as i64, i32_at(p, 4) as i64);
        let (east, north) = (i32_at(p, 8) as i64, i32_at(p, 12) as i64);
        if y < south || y >= north {
            return false;
        }
        let vertex_count = u32_at(p, 16) as usize;
        let band_count = u32_at(p, 20) as i64;
        let wide = u32_at(p, 24) == 4;
        let vertices = &p[POLYGON_HEADER_SIZE..POLYGON_HEADER_SIZE + vertex_count * 8];
        let index_at = |i: usize| -> usize {
            let at = POLYGON_HEADER_SIZE + vertex_count * 8;
            if wide {
                u32_at(p, at + i * 4) as usize
            } else {
                u16::from_le_bytes([p[at + i * 2], p[at + i * 2 + 1]]) as usize
            }
        };
        let band = ((y - south) * band_count / (north - south)) as usize;
        let edges_offset = band_count as usize + 1;
        let (first, last) = (index_at(band), index_at(band + 1));
        for x in [x, x + FULL_TURN, x - FULL_TURN] {
            if x < west || x > east {
                continue;
            }
            let mut inside = false;
            for e in first..last {
                let v = index_at(edges_offset + e) * 8;
                let (x0, y0) = (i32_at(vertices, v) as i64, i32_at(vertices, v + 4) as i64);
                let (x1, y1) = (
                    i32_at(vertices, v + 8) as i64,
                    i32_at(vertices, v + 12) as i64,
                );
                if (y0 > y) == (y1 > y) {
                    continue;
                }
                // The ray crosses the edge if the point lies west of
                // it: x < x0 + (y - y0) * (x1 - x0) / (y1 - y0).
                let lhs = (x - x0) as i128 * (y1 - y0) as i128;
                let rhs = (y - y0) as i128 * (x1 - x0) as i128;
                if (y1 > y0 && lhs < rhs) || (y1 < y0 && lhs > rhs) {
                    inside = !inside;
                }
            }
            *edge_tests += (last - first) as u32;
            if inside {
                return true;
            }
        }
        false
    }
}

impl std::fmt::Debug for AdminTable<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdminTable")
            .field("path", &self.path)
            .field("units", &self.len())
            .field("rows", &self.row_count())
            .finish()
    }
}

impl PartialEq for AdminTable<'_> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Eq for AdminTable<'_> {}

/// The hash of a match key, as the table stores it: 128-bit FNV-1a,
/// which is fixed by its specification, so that tables written by one
/// build can be read by another. (`std::hash::DefaultHasher` may change
/// between Rust releases.) Changing it needs a new [FILE_SIGNATURE].
///
/// 64 bits would do: with some 500 keys around a point and 10⁹ queries
/// in a planet run, a false match would happen about once in 30 million
/// runs. 128 bits make that about 10⁻²⁷ per run, for 8 more bytes per
/// key.
pub fn key_hash(key: &str) -> u128 {
    const OFFSET_BASIS: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
    key.bytes().fold(OFFSET_BASIS, |hash, byte| {
        (hash ^ u128::from(byte)).wrapping_mul(PRIME)
    })
}

/// `degrees` in polygon coordinates.
fn fixed(degrees: f64) -> i32 {
    (degrees * SCALE)
        .round()
        .clamp(i32::MIN as f64, i32::MAX as f64) as i32
}

fn i32_at(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
}

/// `geometry` in the polygon format of the module documentation.
fn encode_polygon(geometry: &MultiPolygon) -> Vec<u8> {
    let mut vertices: Vec<(i32, i32)> = Vec::new();
    let mut edges: Vec<usize> = Vec::new();
    for polygon in geometry {
        for ring in std::iter::once(polygon.exterior()).chain(polygon.interiors()) {
            let start = vertices.len();
            for c in ring.coords() {
                let v = (fixed(c.x), fixed(c.y));
                if vertices.len() == start || vertices.last() != Some(&v) {
                    vertices.push(v);
                }
            }
            if vertices.len() - start < 3 {
                vertices.truncate(start);
                continue;
            }
            if vertices[start] != vertices[vertices.len() - 1] {
                vertices.push(vertices[start]);
            }
            for i in start..vertices.len() - 1 {
                if vertices[i].1 != vertices[i + 1].1 {
                    edges.push(i);
                }
            }
        }
    }
    let (mut west, mut south, mut east, mut north) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for (x, y) in &vertices {
        (west, east) = (west.min(*x), east.max(*x));
        (south, north) = (south.min(*y), north.max(*y));
    }
    if vertices.is_empty() {
        (west, south, east, north) = (0, 0, 0, 0);
    }
    let height = (north as i64 - south as i64).max(1);
    // An edge from latitude lo to hi can be crossed by a ray at
    // latitudes lo ≤ y < hi, so it goes into the bands of lo ..= hi-1.
    let span = |i: usize, bands: i64| -> (usize, usize) {
        let (y0, y1) = (vertices[i].1 as i64, vertices[i + 1].1 as i64);
        let (lo, hi) = (y0.min(y1), y0.max(y1) - 1);
        let band = |y: i64| ((y - south as i64) * bands / height) as usize;
        (band(lo), band(hi))
    };
    let mut band_count = (edges.len() as i64 / 2).max(1);
    loop {
        let listed: usize = edges
            .iter()
            .map(|e| {
                let (lo, hi) = span(*e, band_count);
                hi - lo + 1
            })
            .sum();
        if listed <= 3 * edges.len() || band_count == 1 {
            break;
        }
        band_count /= 2;
    }
    let mut bands: Vec<Vec<usize>> = vec![Vec::new(); band_count as usize];
    for e in &edges {
        let (lo, hi) = span(*e, band_count);
        for band in &mut bands[lo..=hi] {
            band.push(*e);
        }
    }
    let listed: usize = bands.iter().map(Vec::len).sum();
    let wide = vertices.len() > u16::MAX as usize + 1 || listed > u16::MAX as usize;

    let mut out = Vec::new();
    for v in [west, south, east, north] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in [
        vertices.len() as u32,
        band_count as u32,
        if wide { 4 } else { 2 },
        0,
    ] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for (x, y) in &vertices {
        out.extend_from_slice(&x.to_le_bytes());
        out.extend_from_slice(&y.to_le_bytes());
    }
    let mut put = |i: usize| {
        if wide {
            out.extend_from_slice(&(i as u32).to_le_bytes());
        } else {
            out.extend_from_slice(&(i as u16).to_le_bytes());
        }
    };
    let mut start = 0;
    for band in &bands {
        put(start);
        start += band.len();
    }
    put(start);
    for band in &bands {
        for e in band {
            put(*e);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::{Contains, LineString, Point, Polygon};
    use tempfile::TempDir;

    fn ring(x0: f64, y0: f64, size: f64) -> LineString {
        LineString::from(vec![
            (x0, y0),
            (x0 + size, y0),
            (x0 + size, y0 + size),
            (x0, y0 + size),
            (x0, y0),
        ])
    }

    fn square(x0: f64, y0: f64, size: f64) -> MultiPolygon {
        MultiPolygon::new(vec![Polygon::new(ring(x0, y0, size), vec![])])
    }

    /// A table with one unit of `geometry`, covered by the whole world.
    fn one_unit(dir: &TempDir, geometry: &MultiPolygon) -> Result<AdminTable<'static>> {
        let path = dir.path().join("one.table");
        let mut writer = AdminTableWriter::create(&path, 1)?;
        let covering: Vec<(CellID, bool)> = (0..6)
            .map(|face| (CellID::from_face(face), false))
            .collect();
        writer.add(&NewAdminUnit {
            feature_id: 1,
            kind: "admin_level=8",
            name: "Test",
            reference: None,
            localized: &[],
            keys: &[],
            wikidata_id: None,
            iso3166_1: None,
            iso3166_2: None,
            claimed_by: &[],
            geometry,
            covering: &covering,
        })?;
        writer.finish()
    }

    /// Checks [AdminUnit::contains] against `geo` at a grid of points
    /// around `geometry`, but not too close to its border.
    fn check_against_geo(geometry: &MultiPolygon) -> Result<()> {
        let dir = TempDir::new()?;
        let table = one_unit(&dir, geometry)?;
        let unit = table.unit(0);
        let bbox = geo::BoundingRect::bounding_rect(geometry).expect("bbox");
        let (w, h) = (bbox.width(), bbox.height());
        for i in 0..=60 {
            for j in 0..=60 {
                let x = bbox.min().x - 0.1 * w + 1.2 * w * i as f64 / 60.0 + 1.3e-6;
                let y = bbox.min().y - 0.1 * h + 1.2 * h * j as f64 / 60.0 + 1.7e-6;
                let p = Point::new(x, y);
                let near = geo::Distance::distance(&geo::Euclidean, geometry, &p) < 1e-5;
                if !near {
                    assert_eq!(unit.contains(y, x), geometry.contains(&p), "at {x}, {y}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn test_contains_with_holes_and_parts() -> Result<()> {
        // A square with a square hole, and a separate island.
        let geometry = MultiPolygon::new(vec![
            Polygon::new(ring(8.0, 47.0, 1.0), vec![ring(8.25, 47.25, 0.5)]),
            Polygon::new(ring(9.5, 47.0, 0.25), vec![]),
        ]);
        let dir = TempDir::new()?;
        let table = one_unit(&dir, &geometry)?;
        let unit = table.unit(0);
        assert!(unit.contains(47.1, 8.1));
        assert!(!unit.contains(47.5, 8.5)); // in the hole
        assert!(unit.contains(47.1, 9.6)); // on the island
        assert!(!unit.contains(47.1, 9.2)); // between
        assert!(!unit.contains(46.0, 8.5));
        check_against_geo(&geometry)
    }

    #[test]
    fn test_contains_many_vertices() -> Result<()> {
        // A wiggly ellipse with 70,000 vertices: enough for 4-byte indices,
        // and many bands.
        let n = 70_000;
        let coords: Vec<(f64, f64)> = (0..=n)
            .map(|i| {
                let a = std::f64::consts::TAU * (i % n) as f64 / n as f64;
                let r = if i % 2 == 0 { 1.0 } else { 0.9999 };
                (10.0 + r * a.cos(), 50.0 + 0.7 * r * a.sin())
            })
            .collect();
        let geometry = MultiPolygon::new(vec![Polygon::new(LineString::from(coords), vec![])]);
        let dir = TempDir::new()?;
        let table = one_unit(&dir, &geometry)?;
        let polygon = table.unit(0).polygon();
        assert_eq!(u32_at(polygon, 24), 4, "4-byte indices");
        assert!(u32_at(polygon, 20) > 100, "bands");
        let mut edge_tests = 0;
        assert!(
            table
                .unit(0)
                .contains_fixed(10 * 10_000_000, 50 * 10_000_000, &mut edge_tests)
        );
        assert!(edge_tests < 50, "{edge_tests} edges tested");
        check_against_geo(&geometry)
    }

    /// Broken OSM data: a way that lists the same node twice in a row,
    /// and two nodes so close that they round to the same polygon
    /// coordinate (10⁻⁷°), or nearly so. The even–odd test never
    /// divides, and the encoder drops repeated vertices, so neither may
    /// make a difference.
    #[test]
    fn test_repeated_and_near_vertices() -> Result<()> {
        let geometry = MultiPolygon::new(vec![Polygon::new(
            LineString::from(vec![
                (8.0, 47.0),
                (8.0, 47.0),
                (8.01, 47.0),
                (8.01, 47.0 + 1e-9),
                (8.01, 47.0 + 1.5e-7),
                (8.01, 47.01),
                (8.01, 47.01),
                (8.005, 47.01),
                (8.005 + 1e-12, 47.01 + 1e-12),
                (8.0, 47.01),
                (8.0, 47.0),
            ]),
            vec![],
        )]);
        let dir = TempDir::new()?;
        let table = one_unit(&dir, &geometry)?;
        let unit = table.unit(0);
        let [_, vertices, ..] = unit.polygon_sizes();
        // Six distinct vertices after rounding, and the first again.
        assert_eq!(vertices, 7, "repeated vertices dropped");
        assert!(unit.contains(47.005, 8.005));
        assert!(unit.contains(47.0000001, 8.009));
        assert!(!unit.contains(47.02, 8.005));
        check_against_geo(&geometry)
    }

    /// Polygons without height or width, as a ring whose nodes all lie
    /// on one parallel or one meridian: the band of a point would need
    /// a division by the height.
    #[test]
    fn test_flat_polygons() -> Result<()> {
        for coords in [
            vec![(8.0, 47.0), (8.01, 47.0), (8.02, 47.0), (8.0, 47.0)],
            vec![(8.0, 47.0), (8.0, 47.01), (8.0, 47.02), (8.0, 47.0)],
            vec![(8.0, 47.0), (8.0, 47.0), (8.0, 47.0), (8.0, 47.0)],
        ] {
            let geometry = MultiPolygon::new(vec![Polygon::new(LineString::from(coords), vec![])]);
            let dir = TempDir::new()?;
            let table = one_unit(&dir, &geometry)?;
            let unit = table.unit(0);
            assert!(!unit.contains(47.0, 8.0));
            assert!(!unit.contains(47.005, 8.0));
            assert!(!unit.contains(47.0, 8.005));
        }
        Ok(())
    }

    #[test]
    fn test_contains_long_edges() -> Result<()> {
        // A tall, thin comb: its long north–south edges reach into
        // every band.
        let mut coords = vec![(0.0, 0.0)];
        for i in 0..200 {
            let x = i as f64 * 0.01;
            coords.extend([(x, 10.0), (x + 0.005, 10.0), (x + 0.005, 0.1)]);
        }
        coords.extend([(2.0, 0.1), (2.0, 0.0), (0.0, 0.0)]);
        let geometry = MultiPolygon::new(vec![Polygon::new(LineString::from(coords), vec![])]);
        check_against_geo(&geometry)
    }

    fn cell(lat: f64, lng: f64, level: u64) -> CellID {
        CellID::from(s2::latlng::LatLng::from_degrees(lat, lng)).parent(level)
    }

    fn names_at(table: &AdminTable, lat: f64, lng: f64) -> Vec<String> {
        let mut stats = AdminLookupStats::default();
        let mut names: Vec<String> = table
            .units_at(lat, lng, &mut stats)
            .iter()
            .map(|u| format!("{} {}", u.kind(), u.name()))
            .collect();
        names.sort();
        names
    }

    #[test]
    fn test_write_and_look_up() -> Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().join("admin.table");
        let mut writer = AdminTableWriter::create(&path, 1)?;
        // A canton covering 8.0..9.0 E, 47.0..48.0 N, with one big
        // interior cell and one border cell, and a municipality in its
        // south-west corner, covered by one border cell.
        let canton = square(8.0, 47.0, 1.0);
        writer.add(&NewAdminUnit {
            feature_id: 7,
            kind: "admin_level=4",
            name: "Zug",
            reference: Some("ZG"),
            localized: &[("fr", "Zoug"), ("de", "Zug")],
            keys: &[
                ("zug", NameKind::Current, "Zug"),
                ("zoug", NameKind::Current, "Zoug"),
                ("zg", NameKind::Current, "ZG"),
                ("zug", NameKind::Historic, "Zug"),
                ("kanton zug", NameKind::Alternative, "Zug"),
            ],
            wikidata_id: Some(11933),
            iso3166_1: None,
            iso3166_2: Some("CH-ZG"),
            // Not disputed, just for the test.
            claimed_by: &["CH", "LI"],
            geometry: &canton,
            covering: &[(cell(47.5, 8.5, 9), true), (cell(47.05, 8.05, 6), false)],
        })?;
        let town = square(8.0, 47.0, 0.1);
        writer.add(&NewAdminUnit {
            feature_id: 9,
            kind: "admin_level=8",
            name: "Cham",
            reference: None,
            localized: &[],
            keys: &[],
            // Beyond what the table keeps, so left out.
            wikidata_id: Some(u64::from(u32::MAX) + 1),
            iso3166_1: None,
            iso3166_2: None,
            claimed_by: &[],
            geometry: &town,
            covering: &[(cell(47.05, 8.05, 6), false)],
        })?;
        let table = writer.finish()?;
        assert_eq!(table.len(), 2);
        assert_eq!(table.row_count(), 3);
        assert_eq!(
            table.kinds().collect::<Vec<_>>(),
            ["admin_level=4", "admin_level=8"]
        );
        assert_eq!(
            names_at(&table, 47.05, 8.05),
            ["admin_level=4 Zug", "admin_level=8 Cham"]
        );
        // In the canton's border cell, but outside the municipality.
        assert_eq!(names_at(&table, 47.05, 8.15), ["admin_level=4 Zug"]);
        // In the interior cell: no polygon test.
        let mut stats = AdminLookupStats::default();
        let units = table.units_at(47.5, 8.5, &mut stats);
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].name(), "Zug");
        assert_eq!(units[0].reference(), Some("ZG"));
        assert_eq!(
            units[0].match_key("zoug"),
            Some((NameKind::Current, "Zoug"))
        );
        assert_eq!(units[0].match_key("zug"), Some((NameKind::Current, "Zug")));
        assert_eq!(
            units[0].match_key("kanton zug"),
            Some((NameKind::Alternative, "Zug"))
        );
        assert_eq!(units[0].match_key("zu"), None);
        assert_eq!(units[0].match_key("zz"), None);
        let mut expected = vec![
            (key_hash("kanton zug"), NameKind::Alternative, "Zug"),
            (key_hash("zg"), NameKind::Current, "ZG"),
            (key_hash("zoug"), NameKind::Current, "Zoug"),
            (key_hash("zug"), NameKind::Current, "Zug"),
        ];
        expected.sort();
        assert_eq!(units[0].match_keys().collect::<Vec<_>>(), expected);
        assert_eq!(
            units[0].localized_names().collect::<Vec<_>>(),
            [("fr", "Zoug"), ("de", "Zug")]
        );
        assert_eq!(units[0].feature_id(), 7);
        assert_eq!(units[0].wikidata_id(), Some(11933));
        assert_eq!(units[0].admin_level(), Some(4));
        assert_eq!(units[0].iso3166_2(), Some("CH-ZG"));
        assert_eq!(units[0].iso3166_1(), None);
        assert!(units[0].contains(47.5, 8.5));
        assert_eq!((stats.interior_hits, stats.polygon_tests), (1, 0));
        // Outside every cell.
        assert!(names_at(&table, 10.0, 10.0).is_empty());

        let reopened = AdminTable::open(&path)?;
        assert_eq!(reopened.len(), 2);
        let wikidata = |lat, lng| {
            let units = reopened.units_at(lat, lng, &mut AdminLookupStats::default());
            units.iter().map(|u| u.wikidata_id()).collect::<Vec<_>>()
        };
        assert_eq!(wikidata(47.05, 8.05), [Some(11933), None]);
        let units = reopened.units_at(47.05, 8.05, &mut AdminLookupStats::default());
        let codes: Vec<_> = units.iter().map(|u| u.iso3166_2()).collect();
        assert_eq!(codes, [Some("CH-ZG"), None]);
        let claims: Vec<Vec<&str>> = units.iter().map(|u| u.claimed_by().collect()).collect();
        assert_eq!(claims, [vec!["CH", "LI"], vec![]]);
        assert_eq!(units[0].iso3166_1(), None);
        assert_eq!(
            names_at(&reopened, 47.05, 8.05),
            ["admin_level=4 Zug", "admin_level=8 Cham"]
        );
        Ok(())
    }

    #[test]
    fn test_key_hash() {
        // Test vectors of the FNV-1a specification.
        assert_eq!(key_hash(""), 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d);
        assert_eq!(key_hash("a"), 0xd228_cb69_6f1a_8caf_7891_2b70_4e4a_8964);
        assert_eq!(
            key_hash("foobar"),
            0x343e_1662_793c_64bf_6f0d_3597_ba44_6f18
        );
    }

    #[test]
    fn test_empty() -> Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().join("admin.table");
        let table = AdminTableWriter::create(&path, 1)?.finish()?;
        assert_eq!(table.len(), 0);
        assert!(names_at(&table, 47.0, 8.0).is_empty());
        Ok(())
    }

    #[test]
    fn test_antimeridian() -> Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().join("admin.table");
        let mut writer = AdminTableWriter::create(&path, 1)?;
        // An island group from 179° E to 181° E, i.e. 179° W.
        let fiji = square(179.0, -17.0, 2.0);
        writer.add(&NewAdminUnit {
            feature_id: 1,
            kind: "admin_level=2",
            name: "Fiji",
            reference: None,
            localized: &[],
            keys: &[],
            wikidata_id: None,
            iso3166_1: None,
            iso3166_2: None,
            claimed_by: &[],
            geometry: &fiji,
            covering: &[
                (cell(-16.5, -179.5, 5), false),
                (cell(-16.5, 179.5, 5), false),
            ],
        })?;
        let table = writer.finish()?;
        assert_eq!(names_at(&table, -16.5, -179.5), ["admin_level=2 Fiji"]);
        assert_eq!(names_at(&table, -16.5, 179.5), ["admin_level=2 Fiji"]);
        Ok(())
    }

    #[test]
    fn test_open_rejects_other_files() -> Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().join("junk");
        std::fs::write(&path, b"not an admin table, but long enough to have a header ...........................................................")?;
        assert!(AdminTable::open(&path).is_err());
        Ok(())
    }
}
