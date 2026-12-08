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
//! Rows are sorted by cell, which follows a Hilbert curve, so lookups
//! that come in the same order touch neighbouring pages of the table.
//!
//! # File format
//!
//! ```text
//! byte 0..8:   magic "streets0"
//! byte 8..16:  row count, u64 little-endian
//! byte 16..24: string count, u64 little-endian
//! byte 24..32: offset of the cells array, u64 little-endian
//! byte 32..40: offset of the names array, u64 little-endian
//! byte 40..48: offset of the starts array, u64 little-endian
//! byte 48..56: offset of the chars array, u64 little-endian
//! byte 56..64: reserved, zero-filled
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
//! ```
//!
//! Rows are unique. Within one cell, they are sorted by string index.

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
    path::{Path, PathBuf},
};

use super::{RecordReader, RecordWriter};

/// The S2 level of the table's cells. A cell at level 13 is about 1 km
/// across; together with its eight neighbours, it covers at least 1 km
/// around any point inside it.
pub const STREET_CELL_LEVEL: u64 = 13;

/// Size of the file header, in bytes: see the "File format" section above.
const HEADER_SIZE: usize = 8 * 8;

/// Magic bytes identifying a `StreetTable` file.
const FILE_SIGNATURE: &[u8; 8] = b"streets0";

/// A street near a place, as found in a [StreetTable].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreetName<'a> {
    /// The street's `name` in OpenStreetMap: what `addr:street` should
    /// say.
    pub name: &'a str,
    /// The name to compare with an address: `name` itself, or another
    /// name of the same street, such as its `name:sr-Latn`.
    pub match_name: &'a str,
}

/// Read-only, memory-mapped table of street names by S2 cell; see the
/// module documentation.
pub struct StreetTable<'a> {
    _mmap: Mmap,
    cells: &'a [u64],
    // Read by the lookups, which nothing calls outside tests until stage
    // 4 of brawer/osmdiffs#1158.
    #[cfg_attr(not(test), allow(dead_code))]
    names: &'a [u32],
    starts: &'a [u64],
    #[cfg_attr(not(test), allow(dead_code))]
    chars: &'a [u8],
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
        let spool_path = tmp_path(out, "rows.tmp");
        let strings_path = tmp_path(out, "strings.tmp");

        // 1. Spool the rows, and sort their names.
        let mut spool = RecordWriter::create(&spool_path)?;
        let mut spool_error: Option<anyhow::Error> = None;
        let names = rows.flat_map(|(cell, name, match_name)| {
            let mut record = Vec::with_capacity(16 + name.len() + match_name.len());
            record.extend_from_slice(&cell.to_le_bytes());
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
        let mut strings = StringsWriter::create(&strings_path)?;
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
        let (starts, chars) = strings_slices(&strings_mmap, 0, string_count)?;
        let index = |s: &[u8]| -> Result<u32> {
            let i = search_string(starts, chars, s)
                .with_context(|| format!("string missing from {}", strings_path.display()))?;
            Ok(i as u32)
        };
        let spool_reader = RecordReader::open(&spool_path)?;
        let decoded = spool_reader
            .iter()?
            .map(|record| -> Result<(u64, u32, u32)> {
                let record = record?;
                anyhow::ensure!(
                    record.len() >= 12,
                    "short record in {}",
                    spool_path.display()
                );
                let cell = u64::from_le_bytes(record[0..8].try_into()?);
                let name_len = u32::from_le_bytes(record[8..12].try_into()?) as usize;
                let (name, match_name) = record[12..].split_at(name_len);
                Ok((cell, index(name)?, index(match_name)?))
            });
        let mut decode_error: Option<anyhow::Error> = None;
        let decoded = decoded.filter_map(|row| match row {
            Ok(row) => Some(std::io::Result::Ok(row)),
            Err(err) => {
                decode_error.get_or_insert(err);
                None
            }
        });
        type Row = (u64, u32, u32);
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
        let mut cells = BufWriter::new(File::create(&cells_path)?);
        let mut names = BufWriter::new(File::create(&names_path)?);
        let mut row_count = 0_u64;
        let mut last: Option<Row> = None;
        for row in sorted {
            let row = row?;
            if last == Some(row) {
                continue;
            }
            last = Some(row);
            cells.write_all(&row.0.to_le_bytes())?;
            names.write_all(&row.1.to_le_bytes())?;
            names.write_all(&row.2.to_le_bytes())?;
            row_count += 1;
        }
        if let Some(err) = decode_error {
            return Err(err);
        }
        cells.flush()?;
        names.flush()?;
        drop((cells, names, strings_mmap, strings_file));
        remove_file(&spool_path)?;

        let cells_offset = HEADER_SIZE as u64;
        let names_offset = cells_offset + row_count * 8;
        let starts_offset = align8(names_offset + row_count * 8);
        let chars_offset = starts_offset + (string_count + 1) * 8;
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
            0,
        ] {
            writer.write_all(&value.to_le_bytes())?;
        }
        for path in [&cells_path, &names_path, &strings_path] {
            std::io::copy(&mut File::open(path)?, &mut writer)?;
            remove_file(path)?;
        }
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
        if mmap.len() < HEADER_SIZE || &mmap[0..8] != FILE_SIGNATURE {
            anyhow::bail!("not a StreetTable: {}", path.display());
        }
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
        let starts: &'a [u64] = slice(&mmap, starts_offset, strings + 1)
            .with_context(|| format!("bad starts array in {}", path.display()))?;
        let chars_len = starts.last().map_or(0, |s| u64::from_le(*s) as usize);
        if chars_offset + chars_len > mmap.len() {
            anyhow::bail!("bad chars array in {}", path.display());
        }
        // SAFETY: Bounds checked above; the mmap lives as long as `self`.
        let chars: &'a [u8] =
            unsafe { std::slice::from_raw_parts(mmap.as_ptr().add(chars_offset), chars_len) };
        Ok(StreetTable {
            _mmap: mmap,
            cells,
            names,
            starts,
            chars,
        })
    }

    /// The number of rows.
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    /// The number of distinct names.
    pub fn string_count(&self) -> usize {
        self.starts.len() - 1
    }
}

// Nothing calls the lookups outside tests until stage 4 of
// brawer/osmdiffs#1158.
#[cfg_attr(not(test), allow(dead_code))]
impl<'a> StreetTable<'a> {
    /// The streets whose rows are in `cell`, an S2 cell at
    /// [STREET_CELL_LEVEL].
    pub fn in_cell(&self, cell: u64) -> impl Iterator<Item = StreetName<'a>> + '_ {
        let start = self.cells.partition_point(|c| u64::from_le(*c) < cell);
        let end = start + self.cells[start..].partition_point(|c| u64::from_le(*c) == cell);
        (start..end).map(move |i| StreetName {
            name: self.string(self.names[2 * i]),
            match_name: self.string(self.names[2 * i + 1]),
        })
    }

    /// The streets in the cell of `lat`/`lng` and the eight cells around
    /// it, which covers at least 1 km in every direction. A street may
    /// come up more than once, from several cells.
    pub fn near(&self, lat: f64, lng: f64) -> impl Iterator<Item = StreetName<'a>> + '_ {
        let cell =
            CellID::from(s2::latlng::LatLng::from_degrees(lat, lng)).parent(STREET_CELL_LEVEL);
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
        let i = u32::from_le(idx) as usize;
        let (start, end) = (
            u64::from_le(self.starts[i]) as usize,
            u64::from_le(self.starts[i + 1]) as usize,
        );
        // The strings were written from Rust strings, so they are UTF-8.
        std::str::from_utf8(&self.chars[start..end]).unwrap_or_default()
    }
}

/// `out` with `ext` appended to its file name.
fn tmp_path(out: &Path, ext: &str) -> PathBuf {
    let mut p = PathBuf::from(out);
    p.add_extension(ext);
    p
}

fn align8(n: u64) -> u64 {
    n.div_ceil(8) * 8
}

/// `len` values of `T` at `offset` in `mmap`, if aligned and in bounds.
fn slice<'a, T>(mmap: &Mmap, offset: usize, len: usize) -> Option<&'a [T]> {
    let size = size_of::<T>();
    (offset.is_multiple_of(size) && offset + len * size <= mmap.len()).then(|| {
        // SAFETY: Alignment and bounds checked; the caller keeps the
        // mmap alive for as long as the slice.
        unsafe { std::slice::from_raw_parts(mmap.as_ptr().add(offset) as *const T, len) }
    })
}

/// The starts and chars arrays of a strings section at `offset`, as
/// written by [StringsWriter].
fn strings_slices<'m>(mmap: &'m Mmap, offset: usize, count: u64) -> Result<(&'m [u64], &'m [u8])> {
    let starts: &'m [u64] =
        slice(mmap, offset, count as usize + 1).context("bad strings section")?;
    let chars_start = offset + starts.len() * 8;
    let chars_len = u64::from_le(*starts.last().unwrap_or(&0)) as usize;
    anyhow::ensure!(chars_start + chars_len <= mmap.len(), "bad strings section");
    Ok((starts, &mmap[chars_start..chars_start + chars_len]))
}

/// The index of `s` among sorted strings, by binary search.
fn search_string(starts: &[u64], chars: &[u8], s: &[u8]) -> Option<usize> {
    let count = starts.len() - 1;
    let get =
        |i: usize| &chars[u64::from_le(starts[i]) as usize..u64::from_le(starts[i + 1]) as usize];
    let (mut lo, mut hi) = (0, count);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        match get(mid).cmp(s) {
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
            std::cmp::Ordering::Equal => return Some(mid),
        }
    }
    None
}

/// Writes a strings section: the starts array, then the chars, for
/// strings given in ascending order, skipping repeats.
struct StringsWriter {
    chars_path: PathBuf,
    starts: BufWriter<File>,
    chars: BufWriter<File>,
    offset: u64,
    count: u64,
    last: Option<String>,
}

impl StringsWriter {
    fn create(path: &Path) -> Result<StringsWriter> {
        let chars_path = tmp_path(path, "chars");
        Ok(StringsWriter {
            starts: BufWriter::new(File::create(path)?),
            chars: BufWriter::new(File::create(&chars_path)?),
            chars_path,
            offset: 0,
            count: 0,
            last: None,
        })
    }

    fn write(&mut self, s: &str) -> Result<()> {
        if self.last.as_deref() == Some(s) {
            return Ok(());
        }
        if let Some(last) = &self.last {
            anyhow::ensure!(last.as_str() < s, "strings must be written in order");
        }
        self.starts.write_all(&self.offset.to_le_bytes())?;
        self.chars.write_all(s.as_bytes())?;
        self.offset += s.len() as u64;
        self.count += 1;
        self.last = Some(s.to_string());
        Ok(())
    }

    /// Finishes the section and returns the number of strings.
    fn close(mut self) -> Result<u64> {
        self.starts.write_all(&self.offset.to_le_bytes())?;
        self.chars.flush()?;
        drop(self.chars);
        std::io::copy(&mut File::open(&self.chars_path)?, &mut self.starts)?;
        remove_file(&self.chars_path)?;
        self.starts.flush()?;
        Ok(self.count)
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
                match_name: "Bahnhofstrasse"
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
