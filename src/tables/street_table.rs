//! Disk-based table of the street names near each place on Earth, for
//! confirming the street of an AllThePlaces address against the names
//! of nearby OpenStreetMap streets
//! ([brawer/osmdiffs#1158](https://github.com/brawer/osmdiffs/issues/1158),
//! stage 3; see `docs/notes/2026-12-08-address-splitting.md`).
//!
//! Each row says that a street named `name` in OpenStreetMap passes
//! through an [S2 cell](https://s2geometry.io/devguide/s2cell_hierarchy)
//! at level [STREET_CELL_LEVEL], about 1 km across, and that it may be
//! found by `match_name`: the `name` itself, or another of its names,
//! such as `name:sr-Latn` or `name:fr`. Names are kept as OSM spells
//! them; callers normalize them when they compare, so a better
//! normalizer needs no new table.
//!
//! Each row also has the OSM element that it comes from, as a feature
//! ID (`pipeline::osm::encode_feature_id`): one of the ways or
//! relations of that name in the cell, or 0 if unknown, as for a name
//! taken from addresses.
//!
//! Rows are sorted by cell, which follows a Hilbert curve, so lookups
//! that come in the same order touch neighbouring pages of the table.
//!
//! # File format
//!
//! ```text
//! byte 0..8:   magic "streets1" ("streets0" before the OSM elements,
//!              which then read as 0)
//! byte 8..16:  row count, u64 little-endian
//! byte 16..24: string count, u64 little-endian
//! byte 24..32: offset of the cells array, u64 little-endian
//! byte 32..40: offset of the names array, u64 little-endian
//! byte 40..48: offset of the starts array, u64 little-endian
//! byte 48..56: offset of the chars array, u64 little-endian
//! byte 56..64: offset of the elements array, u64 little-endian
//!
//! cells array:  `row count` S2 cell ids, u64 little-endian each,
//!               sorted ascending
//! names array:  `row count` pairs of string indices, u32 little-endian
//!               each, aligned 1:1 with the cells array: the street's
//!               `name`, then the name to match
//! starts array: `string count + 1` byte offsets into the chars array,
//!               u64 little-endian each; the last is the size of the
//!               chars array
//! chars array:  the UTF-8 bytes of every string, concatenated, in
//!               ascending byte order of the strings
//! elements array: `row count` feature IDs, u64 little-endian each,
//!               aligned 1:1 with the cells array
//! ```
//!
//! Rows are unique by cell and names; of several elements, the one
//! with the lowest feature ID stays. Within one cell, rows are sorted
//! by string index.

use anyhow::{Context, Result};
use ext_sort::{
    ExternalSorter, ExternalSorterBuilder,
    buffer::{LimitedBufferBuilder, mem::MemoryLimitedBufferBuilder},
};
use memmap2::Mmap;
use s2::cellid::CellID;
use std::{
    fs::{File, remove_file, rename},
    io::{BufWriter, Write},
    mem::size_of,
    path::Path,
};

use super::layout::{SortedStringsWriter, Strings, align8, slice, tmp_path};
use super::{RecordReader, RecordWriter};

/// The S2 level of the table's cells. A cell at level 13 is about 1 km
/// across; together with its eight neighbours, it covers at least 1 km
/// around any point inside it.
pub const STREET_CELL_LEVEL: u64 = 13;

/// Size of the file header, in bytes: see the "File format" section above.
const HEADER_SIZE: usize = 8 * 8;

/// Magic bytes identifying a `StreetTable` file.
const FILE_SIGNATURE: &[u8; 8] = b"streets1";

/// Magic bytes of the format before the OSM elements.
const FILE_SIGNATURE_V0: &[u8; 8] = b"streets0";

/// A row while the table is built: cell, the string indices of `name`
/// and the name to match, and the OSM element.
type Row = (u64, u32, u32, u64);

/// A street near a place, as found in a [StreetTable].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreetName<'a> {
    /// The street's `name` in OpenStreetMap: what `addr:street` should
    /// say.
    pub name: &'a str,
    /// The name to compare with an address: `name` itself, or another
    /// name of the same street, such as its `name:sr-Latn`.
    pub match_name: &'a str,
    /// The OSM way or relation, as a feature ID
    /// (`pipeline::osm::encode_feature_id`), or 0 if unknown.
    pub osm: u64,
}

/// Read-only, memory-mapped table of street names by S2 cell; see the
/// module documentation.
pub struct StreetTable<'a> {
    _mmap: Mmap,
    cells: &'a [u64],
    names: &'a [u32],
    /// Empty in files from before the OSM elements.
    elements: &'a [u64],
    strings: Strings<'a>,
}

impl<'a> StreetTable<'a> {
    /// Builds a table at `out` from rows of (S2 cell id at
    /// [STREET_CELL_LEVEL], `name`, name to match), in any order and
    /// possibly repeated.
    ///
    /// The rows are spooled to a temporary file while their names get
    /// sorted (spilling to `workdir`), so that each distinct string is
    /// stored once; then the rows are sorted by cell. `chunk_bytes`
    /// bounds the memory of each of these external sorts, which run one
    /// after the other.
    pub fn create(
        rows: impl Iterator<Item = (u64, String, String)>,
        workdir: &Path,
        out: &Path,
        chunk_bytes: usize,
    ) -> Result<StreetTable<'a>> {
        Self::create_with_elements(
            rows.map(|(cell, name, match_name)| (cell, name, match_name, 0)),
            workdir,
            out,
            chunk_bytes,
        )
    }

    /// Like [StreetTable::create], with rows of (S2 cell id, `name`,
    /// name to match, OSM element as a feature ID or 0).
    pub fn create_with_elements(
        rows: impl Iterator<Item = (u64, String, String, u64)>,
        workdir: &Path,
        out: &Path,
        chunk_bytes: usize,
    ) -> Result<StreetTable<'a>> {
        let spool_path = tmp_path(out, "rows.tmp");
        let strings_path = tmp_path(out, "strings.tmp");

        // 1. Spool the rows, and sort their names.
        let mut spool = RecordWriter::create(&spool_path)?;
        let mut spool_error: Option<anyhow::Error> = None;
        let names = rows.flat_map(|(cell, name, match_name, element)| {
            let mut record = Vec::with_capacity(24 + name.len() + match_name.len());
            record.extend_from_slice(&cell.to_le_bytes());
            record.extend_from_slice(&element.to_le_bytes());
            record.extend_from_slice(&(name.len() as u32).to_le_bytes());
            record.extend_from_slice(name.as_bytes());
            record.extend_from_slice(match_name.as_bytes());
            if let Err(err) = spool.write(&record)
                && spool_error.is_none()
            {
                spool_error = Some(err);
            }
            [name, match_name]
        });
        let sorter: ExternalSorter<String, std::io::Error, MemoryLimitedBufferBuilder> =
            ExternalSorterBuilder::new()
                .with_tmp_dir(workdir)
                .with_buffer(MemoryLimitedBufferBuilder::new(chunk_bytes as u64))
                .build()?;
        let sorted = sorter.sort(names.map(std::io::Result::Ok))?;
        let mut strings = SortedStringsWriter::create(&strings_path)?;
        for name in sorted {
            strings.write(&name?)?;
        }
        let string_count = strings.close()?;
        if let Some(err) = spool_error {
            return Err(err);
        }
        spool.close()?;

        // 2. Sort the rows by cell, with names as string indices.
        let strings_file = File::open(&strings_path)?;
        // SAFETY: We don't modify the file while it is mapped into memory.
        let strings_mmap = unsafe { Mmap::map(&strings_file)? };
        let sorted_strings = Strings::open(
            &strings_mmap,
            0,
            (string_count as usize + 1) * 8,
            string_count as usize,
        )
        .with_context(|| format!("bad strings in {}", strings_path.display()))?;
        let index = |s: &[u8]| -> Result<u32> {
            let i = sorted_strings
                .search(s)
                .with_context(|| format!("string missing from {}", strings_path.display()))?;
            Ok(i as u32)
        };
        let spool_reader = RecordReader::open(&spool_path)?;
        let decoded = spool_reader.iter()?.map(|record| -> Result<Row> {
            let record = record?;
            anyhow::ensure!(
                record.len() >= 20,
                "short record in {}",
                spool_path.display()
            );
            let cell = u64::from_le_bytes(record[0..8].try_into()?);
            let element = u64::from_le_bytes(record[8..16].try_into()?);
            let name_len = u32::from_le_bytes(record[16..20].try_into()?) as usize;
            let (name, match_name) = record[20..].split_at(name_len);
            Ok((cell, index(name)?, index(match_name)?, element))
        });
        let mut decode_error: Option<anyhow::Error> = None;
        let decoded = decoded.filter_map(|row| match row {
            Ok(row) => Some(std::io::Result::Ok(row)),
            Err(err) => {
                decode_error.get_or_insert(err);
                None
            }
        });
        let sorter: ExternalSorter<Row, std::io::Error, LimitedBufferBuilder> =
            ExternalSorterBuilder::new()
                .with_tmp_dir(workdir)
                .with_buffer(LimitedBufferBuilder::new(
                    chunk_bytes / size_of::<Row>(),
                    /* preallocate */ false,
                ))
                .build()?;
        let sorted = sorter.sort(decoded)?;

        // 3. Write the file: header, cells, names, then the strings.
        let cells_path = tmp_path(out, "cells.tmp");
        let names_path = tmp_path(out, "names.tmp");
        let elements_path = tmp_path(out, "elements.tmp");
        let mut cells = BufWriter::new(File::create(&cells_path)?);
        let mut names = BufWriter::new(File::create(&names_path)?);
        let mut elements = BufWriter::new(File::create(&elements_path)?);
        let mut row_count = 0_u64;
        let mut last: Option<(u64, u32, u32)> = None;
        for row in sorted {
            let row = row?;
            // Sorted by element too, so the first of a row is the lowest.
            if last == Some((row.0, row.1, row.2)) {
                continue;
            }
            last = Some((row.0, row.1, row.2));
            cells.write_all(&row.0.to_le_bytes())?;
            names.write_all(&row.1.to_le_bytes())?;
            names.write_all(&row.2.to_le_bytes())?;
            elements.write_all(&row.3.to_le_bytes())?;
            row_count += 1;
        }
        if let Some(err) = decode_error {
            return Err(err);
        }
        cells.flush()?;
        names.flush()?;
        elements.flush()?;
        drop((cells, names, elements, strings_mmap, strings_file));
        remove_file(&spool_path)?;

        let cells_offset = HEADER_SIZE as u64;
        let names_offset = cells_offset + row_count * 8;
        let starts_offset = align8(names_offset + row_count * 8);
        let chars_offset = starts_offset + (string_count + 1) * 8;
        let chars_len = std::fs::metadata(&strings_path)?.len() - (string_count + 1) * 8;
        let elements_offset = align8(chars_offset + chars_len);
        let tmp_out = tmp_path(out, "tmp");
        let mut writer = BufWriter::new(File::create(&tmp_out)?);
        writer.write_all(FILE_SIGNATURE)?;
        for value in [
            row_count,
            string_count,
            cells_offset,
            names_offset,
            starts_offset,
            chars_offset,
            elements_offset,
        ] {
            writer.write_all(&value.to_le_bytes())?;
        }
        for path in [&cells_path, &names_path, &strings_path] {
            std::io::copy(&mut File::open(path)?, &mut writer)?;
            remove_file(path)?;
        }
        let padding = elements_offset - chars_offset - chars_len;
        writer.write_all(&vec![0; padding as usize])?;
        std::io::copy(&mut File::open(&elements_path)?, &mut writer)?;
        remove_file(&elements_path)?;
        writer.flush()?;
        drop(writer);
        rename(&tmp_out, out)?;
        Self::open(out)
    }

    /// Opens a table previously written by [StreetTable::create],
    /// mapping it into memory.
    pub fn open(path: &Path) -> Result<StreetTable<'a>> {
        let file = File::open(path)?;
        // SAFETY: We don't modify the file while it is mapped into memory.
        let mmap = unsafe { Mmap::map(&file)? };
        if mmap.len() < HEADER_SIZE
            || (&mmap[0..8] != FILE_SIGNATURE && &mmap[0..8] != FILE_SIGNATURE_V0)
        {
            anyhow::bail!("not a StreetTable: {}", path.display());
        }
        let has_elements = &mmap[0..8] == FILE_SIGNATURE;
        let header = |i: usize| -> Result<usize> {
            let bytes: [u8; 8] = mmap[i * 8..i * 8 + 8].try_into()?;
            Ok(usize::try_from(u64::from_le_bytes(bytes))?)
        };
        let (rows, strings) = (header(1)?, header(2)?);
        let (cells_offset, names_offset) = (header(3)?, header(4)?);
        let (starts_offset, chars_offset) = (header(5)?, header(6)?);
        let cells: &'a [u64] = slice(&mmap, cells_offset, rows)
            .with_context(|| format!("bad cells array in {}", path.display()))?;
        let names: &'a [u32] = slice(&mmap, names_offset, rows * 2)
            .with_context(|| format!("bad names array in {}", path.display()))?;
        let strings = Strings::open(&mmap, starts_offset, chars_offset, strings)
            .with_context(|| format!("bad strings in {}", path.display()))?;
        let elements: &'a [u64] = if has_elements {
            slice(&mmap, header(7)?, rows)
                .with_context(|| format!("bad elements array in {}", path.display()))?
        } else {
            &[]
        };
        Ok(StreetTable {
            _mmap: mmap,
            cells,
            names,
            elements,
            strings,
        })
    }

    /// The number of rows.
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    /// The number of distinct names.
    pub fn string_count(&self) -> usize {
        self.strings.len()
    }
}

impl<'a> StreetTable<'a> {
    /// The streets whose rows are in `cell`, an S2 cell at
    /// [STREET_CELL_LEVEL].
    pub fn in_cell(&self, cell: u64) -> impl Iterator<Item = StreetName<'a>> + '_ {
        let start = self.cells.partition_point(|c| u64::from_le(*c) < cell);
        let end = start + self.cells[start..].partition_point(|c| u64::from_le(*c) == cell);
        (start..end).map(move |i| StreetName {
            name: self.string(self.names[2 * i]),
            match_name: self.string(self.names[2 * i + 1]),
            osm: self.elements.get(i).map_or(0, |e| u64::from_le(*e)),
        })
    }

    /// The streets in the cell of `lat`/`lng` and the eight cells around
    /// it, which covers at least 1 km in every direction. A street may
    /// come up more than once, from several cells.
    #[cfg(test)]
    pub fn near(&self, lat: f64, lng: f64) -> impl Iterator<Item = StreetName<'a>> + '_ {
        self.near_cell(CellID::from(s2::latlng::LatLng::from_degrees(lat, lng)))
    }

    /// The streets in the cell at [STREET_CELL_LEVEL] that holds
    /// `cell`, a cell at any level, and in the eight cells around it.
    pub fn near_cell(&self, cell: CellID) -> impl Iterator<Item = StreetName<'a>> + '_ {
        let cell = cell.parent(STREET_CELL_LEVEL);
        let mut cells: Vec<u64> = cell
            .all_neighbors(STREET_CELL_LEVEL)
            .into_iter()
            .map(|c| c.0)
            .collect();
        cells.push(cell.0);
        cells.sort_unstable();
        cells.dedup();
        cells.into_iter().flat_map(move |c| self.in_cell(c))
    }

    fn string(&self, idx: u32) -> &'a str {
        self.strings.get(u32::from_le(idx) as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn cell(lat: f64, lng: f64) -> u64 {
        CellID::from(s2::latlng::LatLng::from_degrees(lat, lng))
            .parent(STREET_CELL_LEVEL)
            .0
    }

    fn row(c: u64, name: &str, match_name: &str) -> (u64, String, String) {
        (c, name.to_string(), match_name.to_string())
    }

    #[test]
    fn test_create_and_query() -> Result<()> {
        let workdir = TempDir::new()?;
        let path = workdir.path().join("streets");
        let zurich = cell(47.3769, 8.5417);
        let biel = cell(47.1368, 7.2468);
        let rows = vec![
            row(biel, "Rue de Boujean / Bözingenstrasse", "Rue de Boujean"),
            row(zurich, "Bahnhofstrasse", "Bahnhofstrasse"),
            row(biel, "Rue de Boujean / Bözingenstrasse", "Bözingenstrasse"),
            row(zurich, "Bahnhofstrasse", "Bahnhofstrasse"), // repeated
            row(biel, "Rue de Boujean / Bözingenstrasse", "Rue de Boujean"),
        ];
        let table = StreetTable::create(rows.into_iter(), workdir.path(), &path, 1 << 20)?;
        assert_eq!(table.len(), 3);
        assert_eq!(table.string_count(), 4);

        let table = StreetTable::open(&path)?;
        let zurich_streets: Vec<_> = table.in_cell(zurich).collect();
        assert_eq!(
            zurich_streets,
            [StreetName {
                name: "Bahnhofstrasse",
                match_name: "Bahnhofstrasse",
                osm: 0,
            }]
        );
        let mut biel_matches: Vec<_> = table.in_cell(biel).map(|s| s.match_name).collect();
        biel_matches.sort();
        assert_eq!(biel_matches, ["Bözingenstrasse", "Rue de Boujean"]);
        assert_eq!(table.in_cell(cell(0.0, 0.0)).count(), 0);

        // About 500 m east of the Bahnhofstrasse's cell center is still
        // near it: either in its cell or a neighbour.
        assert!(
            table
                .near(47.3769, 8.5483)
                .any(|s| s.name == "Bahnhofstrasse")
        );
        assert!(table.near(46.0, 8.0).next().is_none());

        // Leaves no temporary files behind.
        let mut files: Vec<_> = std::fs::read_dir(workdir.path())?
            .map(|e| e.map(|e| e.file_name().into_string().unwrap_or_default()))
            .collect::<std::io::Result<_>>()?;
        files.sort();
        assert_eq!(files, ["streets"]);
        Ok(())
    }

    #[test]
    fn test_elements() -> Result<()> {
        let workdir = TempDir::new()?;
        let path = workdir.path().join("streets");
        let zurich = cell(47.3769, 8.5417);
        let rows = vec![
            (
                zurich,
                "Bahnhofstrasse".to_string(),
                "Bahnhofstrasse".to_string(),
                72,
            ),
            (
                zurich,
                "Bahnhofstrasse".to_string(),
                "Bahnhofstrasse".to_string(),
                52,
            ),
            (
                zurich,
                "Paradeplatz".to_string(),
                "Paradeplatz".to_string(),
                93,
            ),
        ];
        StreetTable::create_with_elements(rows.into_iter(), workdir.path(), &path, 1 << 20)?;
        let table = StreetTable::open(&path)?;
        let found: Vec<(&str, u64)> = table.in_cell(zurich).map(|s| (s.name, s.osm)).collect();
        assert_eq!(found, [("Bahnhofstrasse", 52), ("Paradeplatz", 93)]);
        Ok(())
    }

    #[test]
    fn test_empty() -> Result<()> {
        let workdir = TempDir::new()?;
        let path = workdir.path().join("streets");
        let table = StreetTable::create(std::iter::empty(), workdir.path(), &path, 1 << 20)?;
        assert_eq!(table.len(), 0);
        assert_eq!(table.string_count(), 0);
        assert_eq!(table.near(47.0, 8.0).count(), 0);
        Ok(())
    }

    #[test]
    fn test_open_rejects_other_files() -> Result<()> {
        let workdir = TempDir::new()?;
        let path = workdir.path().join("junk");
        std::fs::write(
            &path,
            b"not a street table, but long enough for a header....",
        )?;
        assert!(StreetTable::open(&path).is_err());
        Ok(())
    }
}
