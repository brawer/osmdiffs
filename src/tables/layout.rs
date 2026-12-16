//! Building blocks for the file layout of the memory-mapped tables in
//! this module, shared by [AdminTable](super::AdminTable) and
//! [StreetTable](super::StreetTable).
//!
//! A table file is a header of little-endian `u64` values followed by
//! arrays, each starting at a multiple of its element size, which
//! [slice] maps without copying. A table is written to a temporary
//! file next to its destination ([tmp_path]) and renamed into place
//! once it is complete.
//!
//! # Strings section
//!
//! Tables keep their strings in a *strings section*, referred to by
//! index:
//!
//! ```text
//! starts: `string count + 1` byte offsets (u64) into the chars array;
//!         the last is the size of the chars array
//! chars:  the UTF-8 bytes of every string, concatenated
//! ```
//!
//! The chars array directly follows the starts array. [write_strings]
//! writes a section from strings in memory, in any order;
//! [SortedStringsWriter] writes one from strings in ascending order,
//! such as the output of an external sort, without holding them in
//! memory, and the section can then be searched by value
//! ([Strings::search]).

use anyhow::{Context, Result};
use memmap2::Mmap;
use std::{
    fs::{File, remove_file},
    io::{BufWriter, Write},
    mem::size_of,
    path::{Path, PathBuf},
};

/// `out` with `ext` appended to its file name.
pub(super) fn tmp_path(out: &Path, ext: &str) -> PathBuf {
    let mut p = PathBuf::from(out);
    p.add_extension(ext);
    p
}

/// `n` rounded up to a multiple of 8.
pub(super) fn align8(n: u64) -> u64 {
    n.div_ceil(8) * 8
}

/// Writes zero bytes from `at` up to `to`.
pub(super) fn pad(w: &mut impl Write, at: u64, to: u64) -> Result<()> {
    for _ in at..to {
        w.write_all(&[0])?;
    }
    Ok(())
}

/// `len` values of `T` at `offset` in `mmap`, if aligned and in bounds.
pub(super) fn slice<'a, T>(mmap: &Mmap, offset: usize, len: usize) -> Option<&'a [T]> {
    let size = size_of::<T>();
    let end = len.checked_mul(size).and_then(|n| n.checked_add(offset))?;
    (offset.is_multiple_of(size.max(1)) && end <= mmap.len()).then(|| {
        // SAFETY: Alignment and bounds checked; the caller keeps the
        // mmap alive for as long as the slice.
        unsafe { std::slice::from_raw_parts(mmap.as_ptr().add(offset) as *const T, len) }
    })
}

/// A strings section in a memory-mapped file; see the module
/// documentation.
#[derive(Clone, Copy)]
pub(super) struct Strings<'a> {
    starts: &'a [u64],
    chars: &'a [u8],
}

impl<'a> Strings<'a> {
    /// The section of `count` strings in `mmap` whose starts array is
    /// at `starts_offset` and chars array at `chars_offset`, if both
    /// are in bounds.
    pub(super) fn open(
        mmap: &Mmap,
        starts_offset: usize,
        chars_offset: usize,
        count: usize,
    ) -> Result<Strings<'a>> {
        let starts: &'a [u64] =
            slice(mmap, starts_offset, count + 1).context("bad starts array")?;
        let chars_len = starts.last().map_or(0, |s| u64::from_le(*s) as usize);
        let chars: &'a [u8] = slice(mmap, chars_offset, chars_len).context("bad chars array")?;
        Ok(Strings { starts, chars })
    }

    /// The number of strings.
    pub(super) fn len(&self) -> usize {
        self.starts.len() - 1
    }

    fn bytes(&self, i: usize) -> &'a [u8] {
        let (start, end) = (
            u64::from_le(self.starts[i]) as usize,
            u64::from_le(self.starts[i + 1]) as usize,
        );
        &self.chars[start..end]
    }

    /// The string at index `i`.
    pub(super) fn get(&self, i: usize) -> &'a str {
        // The strings were written from Rust strings, so they are UTF-8.
        std::str::from_utf8(self.bytes(i)).unwrap_or_default()
    }

    /// The index of `s`, by binary search; only for a section written
    /// by [SortedStringsWriter].
    pub(super) fn search(&self, s: &[u8]) -> Option<usize> {
        let (mut lo, mut hi) = (0, self.len());
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            match self.bytes(mid).cmp(s) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return Some(mid),
            }
        }
        None
    }
}

/// The size in bytes of the chars array for `strings`.
pub(super) fn chars_len(strings: &[String]) -> u64 {
    strings.iter().map(|s| s.len() as u64).sum()
}

/// Writes a strings section for `strings`, in their order: the starts
/// array, then the chars array.
pub(super) fn write_strings(w: &mut impl Write, strings: &[String]) -> Result<()> {
    let mut start = 0_u64;
    for s in strings {
        w.write_all(&start.to_le_bytes())?;
        start += s.len() as u64;
    }
    w.write_all(&start.to_le_bytes())?;
    for s in strings {
        w.write_all(s.as_bytes())?;
    }
    Ok(())
}

/// Writes a strings section to a file of its own, for strings given in
/// ascending order, skipping repeats. The chars array is spooled to a
/// second file, so that no string needs to stay in memory.
pub(super) struct SortedStringsWriter {
    chars_path: PathBuf,
    starts: BufWriter<File>,
    chars: BufWriter<File>,
    offset: u64,
    count: u64,
    last: Option<String>,
}

impl SortedStringsWriter {
    pub(super) fn create(path: &Path) -> Result<SortedStringsWriter> {
        let chars_path = tmp_path(path, "chars");
        Ok(SortedStringsWriter {
            starts: BufWriter::new(File::create(path)?),
            chars: BufWriter::new(File::create(&chars_path)?),
            chars_path,
            offset: 0,
            count: 0,
            last: None,
        })
    }

    pub(super) fn write(&mut self, s: &str) -> Result<()> {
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
    pub(super) fn close(mut self) -> Result<u64> {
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

    fn map(path: &Path) -> Result<Mmap> {
        // SAFETY: Nobody modifies the file while it is mapped.
        Ok(unsafe { Mmap::map(&File::open(path)?)? })
    }

    #[test]
    fn test_write_strings() -> Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().join("strings");
        let strings: Vec<String> = ["Zürich", "", "Bern"].map(String::from).into();
        let mut w = BufWriter::new(File::create(&path)?);
        write_strings(&mut w, &strings)?;
        drop(w);
        let mmap = map(&path)?;
        let s = Strings::open(&mmap, 0, 4 * 8, strings.len())?;
        assert_eq!(chars_len(&strings), 11);
        assert_eq!(s.len(), 3);
        assert_eq!((0..3).map(|i| s.get(i)).collect::<Vec<_>>(), strings);
        Ok(())
    }

    #[test]
    fn test_sorted_strings_writer() -> Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().join("strings");
        let mut w = SortedStringsWriter::create(&path)?;
        for s in ["", "Basel", "Bern", "Bern", "Zürich"] {
            w.write(s)?;
        }
        assert_eq!(w.close()?, 4);
        let mmap = map(&path)?;
        let s = Strings::open(&mmap, 0, 5 * 8, 4)?;
        assert_eq!(s.search(b"Bern"), Some(2));
        assert_eq!(s.search(b""), Some(0));
        assert_eq!(s.search("Zürich".as_bytes()), Some(3));
        assert_eq!(s.search(b"Biel"), None);
        assert_eq!(s.get(1), "Basel");

        let mut w = SortedStringsWriter::create(&path)?;
        w.write("b")?;
        assert!(w.write("a").is_err());
        Ok(())
    }

    #[test]
    fn test_slice_bounds() -> Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().join("bytes");
        std::fs::write(&path, [0_u8; 16])?;
        let mmap = map(&path)?;
        assert!(slice::<u64>(&mmap, 8, 1).is_some());
        assert!(slice::<u64>(&mmap, 8, 2).is_none());
        assert!(slice::<u64>(&mmap, 4, 1).is_none());
        assert!(slice::<u64>(&mmap, 0, usize::MAX).is_none());
        assert!(Strings::open(&mmap, 0, 8, 1).is_ok());
        Ok(())
    }
}
