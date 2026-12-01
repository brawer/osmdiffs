//! Turns `edits.parquet` into `edits-by-key.zip`, every edit of one
//! AllThePlaces spider or one Wikidata ID as a GeoJSON file of its own,
//! for the filtered mode of the webapp's map. See
//! `docs/outputs/EDITS_TILES.md` and the plan in
//! `docs/notes/2026-11-28-edits-map.md`.
//!
//! The archive is a standard ZIP that a browser reads without its
//! central directory. Its first entry, `index.json`, gives for each key
//! the offset and length of that key's deflated data in the file, so
//! that the webapp needs one range request for the index and one per
//! key, and inflates the data with `DecompressionStream('deflate-raw')`.
//!
//! An edit is in the key of each spider among its `sources`, and in the
//! key of each Wikidata ID in `brand:wikidata`, `operator:wikidata` or
//! `network:wikidata` before or after the edit.
//!
//! Memory doesn't grow with the edits. The scan writes one compact
//! record per edit and key to an external sort, keyed by the entry's
//! path and the edit's row, so that the records of each entry come out
//! together and in the order of `edits.parquet`, which is sorted along
//! a Hilbert curve. The scan also bounds each key's points with a
//! [`BoundsBuilder`], so that each entry can start with its `bbox` and
//! be deflated as its records come out of the sort, then appended to a
//! temporary data file. A key whose data comes out the same as an
//! earlier key's, as for a spider that is the
//! only one with edits for its brand, isn't stored again: the index
//! points it at the earlier key's data.
//!
//! The ZIP is written here rather than with a crate, since the index
//! must know where every other entry's data starts. Its own length
//! depends on those offsets, so [`write_archive`] pads the local header
//! of `index.json` until the two agree, and then copies the data file
//! behind it.

use super::edits::spill::Spill;
use super::edits_tiles::{EditTileRow, read_edit};
use super::id_presets::Presets;
use super::tiles::round_importance;
use crate::geometry::bbox::{Bounds, BoundsBuilder};
use crate::make_progress_bar;
use anyhow::{Context, Result, bail, ensure};
use flate2::Compression;
use flate2::write::DeflateEncoder;
use indicatif::MultiProgress;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Map, json};
use std::collections::HashMap;
use std::fs::{File, rename};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The name of the first entry of the archive.
const INDEX_NAME: &str = "index.json";

/// The ID of the local extra field that pads the header of
/// `index.json`. ZIP readers skip extra fields they don't know.
const PADDING_EXTRA_ID: u16 = 0x6450;

/// When an entry was last modified, in the MS-DOS form of ZIP headers:
/// local time, which we take as UTC, to two seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DosDateTime {
    time: u16,
    date: u16,
}

impl DosDateTime {
    /// The DOS form of `t`, clamped to the years a ZIP can say,
    /// 1980 to 2107.
    fn of(t: time::UtcDateTime) -> Self {
        let year = t.year().clamp(1980, 2107);
        let date =
            ((year - 1980) as u16) << 9 | u16::from(u8::from(t.month())) << 5 | u16::from(t.day());
        let time =
            u16::from(t.hour()) << 11 | u16::from(t.minute()) << 5 | u16::from(t.second() / 2);
        Self { time, date }
    }
}

/// Length of a local file header without its name and extra field.
const LOCAL_HEADER_LEN: usize = 30;

/// How many bytes of records the external sort buffers at a time.
const SPILL_BYTES: usize = super::EXTERNAL_SORT_CHUNK_BYTES / 8;

/// A key with more edits than this gets a warning in the log. The plan
/// expects the browser to render a key of up to about 200,000 edits,
/// and a key past that to need tiles of its own.
const WARN_EDITS_PER_KEY: u64 = 100_000;

/// The two kinds of keys, as named in `index.json` and in the entries'
/// paths.
const KINDS: [&str; 2] = ["spider", "wikidata"];

/// What the external sort holds for an edit in one key: just what goes
/// into the key's feature.
#[derive(Debug, Serialize, Deserialize)]
struct KeyEdit {
    id: String,
    action: String,
    topics: String,
    icon: String,
    class: String,
    importance: f64,
    x: f64,
    y: f64,
}

impl KeyEdit {
    fn of(edit: &EditTileRow) -> Self {
        Self {
            id: edit.id.clone(),
            action: edit.action.clone(),
            topics: edit.topics.join(";"),
            icon: edit.icon.clone(),
            class: edit.class.to_string(),
            importance: round_importance(edit.importance),
            x: edit.point.x(),
            y: edit.point.y(),
        }
    }

    /// The edit's feature in its key's FeatureCollection: its point,
    /// with `id`, `action`, `topics` (joined with `;`), `icon`, `class`
    /// and `importance` (rounded to two decimals), as in the detail of
    /// `edits.pmtiles`.
    fn feature_json(&self) -> String {
        json!({
            "type": "Feature",
            "geometry": {"type": "Point", "coordinates": [self.x, self.y]},
            "properties": {
                "id": self.id,
                "action": self.action,
                "topics": self.topics,
                "icon": self.icon,
                "class": self.class,
                "importance": self.importance,
            },
        })
        .to_string()
    }
}

/// One key of the archive, for `index.json`.
#[derive(Debug)]
struct IndexedKey {
    /// One of [`KINDS`].
    kind: &'static str,
    /// The spider or Wikidata ID.
    name: String,
    /// For a Wikidata ID, a name to show for it, from OpenStreetMap or
    /// AllThePlaces; see `brand_totals::read_names`.
    display_name: Option<String>,
    edits: u64,
    /// Which of the stored entries holds the key's data; another key's,
    /// if the data came out the same.
    entry: usize,
}

/// An entry whose deflated data is in the data file, in the order of
/// the entries.
#[derive(Debug)]
struct StoredEntry {
    name: String,
    crc32: u32,
    deflated_len: usize,
    inflated_len: usize,
}

/// Scans `edits.parquet` once and writes `edits-by-key.zip` into
/// `workdir`, with icons from the id-tagging-schema presets in
/// `presets`, names for the Wikidata IDs from `brand-names.tsv` in
/// `workdir`, and every entry dated `modified`, the pipeline's anchor
/// timestamp; see the module docs.
pub fn build_edits_by_key(
    edits: &Path,
    presets: &Path,
    modified: time::UtcDateTime,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<PathBuf> {
    let out = workdir.join("edits-by-key.zip");
    let names_path = super::brand_totals::names_path(workdir);
    if super::is_current(&[&out], &[edits, presets, &names_path])? {
        return Ok(out);
    }
    let presets = Presets::open(presets)?;
    let names = super::brand_totals::read_names(workdir)?;

    let start = Instant::now();
    let file = File::open(edits).with_context(|| format!("could not open {edits:?}"))?;
    let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
    let num_rows = builder.metadata().file_metadata().num_rows() as u64;
    let progress_bar = make_progress_bar(progress, "edits-by-key", num_rows, "edits");

    // One record per edit and key, sorted by the key's entry and then
    // the edit's row.
    let mut spill: Spill<(String, u64), KeyEdit> = Spill::new(workdir, "by-key", SPILL_BYTES)?;
    let mut bounds: HashMap<String, BoundsBuilder> = HashMap::new();
    let mut row_number = 0u64;
    for batch in builder.build()? {
        let batch = batch?;
        let rows: Vec<(Vec<String>, KeyEdit)> = (0..batch.num_rows())
            .into_par_iter()
            .map(|row| {
                let edit = read_edit(&batch, row, &presets)
                    .with_context(|| format!("could not read edit in row {row} of batch"))?;
                Ok((entry_names(&edit), KeyEdit::of(&edit)))
            })
            .collect::<Result<_>>()?;
        for (names, key_edit) in rows {
            for name in names {
                bounds
                    .entry(name.clone())
                    .or_default()
                    .add(key_edit.x, key_edit.y);
                spill.push((name, row_number), &key_edit)?;
            }
            row_number += 1;
        }
        progress_bar.inc(batch.num_rows() as u64);
    }
    let num_key_edits = spill.len();

    // Deflate the entries one at a time into a temporary data file.
    let mut data_file = tempfile::Builder::new()
        .prefix("edits-by-key-data-")
        .tempfile_in(workdir)?;
    let mut data = BufWriter::with_capacity(1 << 20, data_file.as_file_mut());
    let mut keys: Vec<IndexedKey> = Vec::new();
    let mut stored: Vec<StoredEntry> = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut sorted = spill.sorted()?;
    let mut pending = sorted.next().transpose()?;
    while let Some(((name, _), first)) = pending.take() {
        let key_bounds = bounds.remove(&name).and_then(|b| b.bounds());
        let mut collection = Collection::new(key_bounds)?;
        collection.add(&first)?;
        pending = loop {
            match sorted.next().transpose()? {
                Some(((next, _), key_edit)) if next == name => collection.add(&key_edit)?,
                other => break other,
            }
        };

        let (kind, key) = split_entry_name(&name)?;
        if collection.len() > WARN_EDITS_PER_KEY {
            log::warn!(
                kind = kind,
                key = key,
                edits = collection.len();
                "build_edits_by_key: a key has more edits than a browser may render well"
            );
        }
        let num_edits = collection.len();
        let (deflated, crc32, inflated_len) = collection.finish()?;
        let digest = crate::utils::sha256_hex(&deflated);
        let entry = match seen.get(&digest) {
            Some(&entry) => entry,
            None => {
                data.write_all(&deflated)?;
                stored.push(StoredEntry {
                    name: name.clone(),
                    crc32,
                    deflated_len: deflated.len(),
                    inflated_len,
                });
                seen.insert(digest, stored.len() - 1);
                stored.len() - 1
            }
        };
        let display_name = (kind == KINDS[1])
            .then(|| key.strip_prefix('Q')?.parse::<u64>().ok())
            .flatten()
            .and_then(|id| names.get(&id).cloned());
        keys.push(IndexedKey {
            kind,
            name: key.to_string(),
            display_name,
            edits: num_edits,
            entry,
        });
    }
    drop(sorted);
    data.flush()?;
    drop(data);

    let mut tmp = out.clone();
    tmp.add_extension("tmp");
    let mut writer = BufWriter::with_capacity(1 << 20, File::create(&tmp)?);
    let data_file = data_file.as_file_mut();
    data_file.seek(SeekFrom::Start(0))?;
    let num_bytes = write_archive(
        &mut writer,
        &keys,
        &stored,
        &mut BufReader::with_capacity(1 << 20, data_file),
        DosDateTime::of(modified),
    )?;
    writer.flush()?;
    drop(writer);
    rename(&tmp, &out)?;

    let num_shared = keys.len() - stored.len();
    progress_bar.finish_with_message(format!(
        "{} keys, {num_shared} sharing data, {num_bytes} bytes",
        keys.len()
    ));
    log::info!(
        elapsed_seconds = start.elapsed().as_secs_f64(),
        edits = num_rows,
        keys = keys.len(),
        spiders = keys.iter().filter(|k| k.kind == KINDS[0]).count(),
        keys_sharing_data = num_shared,
        key_edits = num_key_edits,
        bytes = num_bytes;
        "build_edits_by_key: done"
    );
    Ok(out)
}

/// One FeatureCollection, deflated as its features come in. Like the
/// GeoJSON of AllThePlaces, it has one feature per line; the first line
/// has its `type` and `bbox`.
struct Collection {
    encoder: DeflateEncoder<Vec<u8>>,
    crc: flate2::Crc,
    edits: u64,
}

impl Collection {
    /// A collection around `bounds`, the box of the features to come.
    fn new(bounds: Option<Bounds>) -> Result<Self> {
        let mut collection = Self {
            encoder: DeflateEncoder::new(Vec::new(), Compression::best()),
            crc: flate2::Crc::new(),
            edits: 0,
        };
        let bbox: Vec<f64> =
            bounds.map_or_else(Vec::new, |b| vec![b.west, b.south, b.east, b.north]);
        collection.write(
            format!(
                "{{\"type\":\"FeatureCollection\",\"bbox\":{},\"features\":[\n",
                json!(bbox)
            )
            .as_bytes(),
        )?;
        Ok(collection)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.crc.update(bytes);
        Ok(self.encoder.write_all(bytes)?)
    }

    fn add(&mut self, edit: &KeyEdit) -> Result<()> {
        if self.edits > 0 {
            self.write(b",\n")?;
        }
        self.write(edit.feature_json().as_bytes())?;
        self.edits += 1;
        Ok(())
    }

    fn len(&self) -> u64 {
        self.edits
    }

    /// The deflated data, its CRC-32 and its inflated length.
    fn finish(mut self) -> Result<(Vec<u8>, u32, usize)> {
        self.write(if self.edits > 0 { b"\n]}\n" } else { b"]}\n" })?;
        let (crc32, len) = (self.crc.sum(), self.crc.amount() as usize);
        Ok((self.encoder.finish()?, crc32, len))
    }
}

/// The paths of the entries an edit belongs to: one for each spider of
/// its `sources`, and one for each of its Wikidata IDs. Spiders whose
/// names couldn't be a file name are left out; AllThePlaces names
/// spiders with lowercase letters, digits and `_`.
fn entry_names(edit: &EditTileRow) -> Vec<String> {
    let mut spiders: Vec<&str> = edit
        .sources
        .iter()
        .filter_map(|source| source["spider"].as_str())
        .filter(|spider| is_spider_name(spider))
        .collect();
    spiders.sort_unstable();
    spiders.dedup();
    spiders
        .into_iter()
        .map(|spider| format!("spider/{spider}.geojson"))
        .chain(
            edit.wikidata
                .iter()
                .map(|qid| format!("wikidata/{qid}.geojson")),
        )
        .collect()
}

/// The kind and key of an entry's path, such as `("spider", "denner_ch")`
/// for `spider/denner_ch.geojson`.
fn split_entry_name(name: &str) -> Result<(&'static str, &str)> {
    for kind in KINDS {
        if let Some(key) = name
            .strip_prefix(kind)
            .and_then(|rest| rest.strip_prefix('/'))
            .and_then(|rest| rest.strip_suffix(".geojson"))
        {
            return Ok((kind, key));
        }
    }
    bail!("unexpected entry {name:?}")
}

fn is_spider_name(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Where the deflated data of each of `stored` starts, if the first
/// local header after `index.json` starts at `first_header`.
fn data_offsets(stored: &[StoredEntry], first_header: usize) -> Vec<usize> {
    let mut header = first_header;
    stored
        .iter()
        .map(|entry| {
            let data = header + LOCAL_HEADER_LEN + entry.name.len();
            header = data + entry.deflated_len;
            data
        })
        .collect()
}

/// The text of `index.json`: for each key, the offset and length of its
/// deflated data in the file, and its number of edits.
fn index_json(keys: &[IndexedKey], stored: &[StoredEntry], offsets: &[usize]) -> String {
    let mut kinds: [Map<String, serde_json::Value>; 2] = Default::default();
    for key in keys {
        let i = KINDS.iter().position(|k| *k == key.kind).unwrap_or(0);
        let mut entry = json!({
            "offset": offsets[key.entry],
            "length": stored[key.entry].deflated_len,
            "edits": key.edits,
        });
        if let Some(name) = &key.display_name {
            entry["name"] = json!(name);
        }
        kinds[i].insert(key.name.clone(), entry);
    }
    let [spiders, wikidata] = kinds;
    json!({"spider": spiders, "wikidata": wikidata}).to_string()
}

fn deflate(data: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(data)?;
    Ok(encoder.finish()?)
}

/// Writes the archive: `index.json`, the `stored` entries in order with
/// their deflated data from `data`, and the central directory, all
/// dated `modified`. Returns the number of bytes written.
fn write_archive(
    w: &mut impl Write,
    keys: &[IndexedKey],
    stored: &[StoredEntry],
    data: &mut impl Read,
    modified: DosDateTime,
) -> Result<u64> {
    if stored.len() + 1 > usize::from(u16::MAX) {
        bail!(
            "{} entries are too many for a ZIP without ZIP64",
            stored.len()
        );
    }

    // Where the first key's data starts depends on the length of the
    // deflated index, which depends on where the first key's data
    // starts. Guess, deflate, and pad the index's local header with an
    // extra field where the index came out shorter than guessed.
    let index_header_len = LOCAL_HEADER_LEN + INDEX_NAME.len();
    let mut guess = 0;
    let (index_text, index, padding) = loop {
        let offsets = data_offsets(stored, index_header_len + guess);
        let text = index_json(keys, stored, &offsets);
        let index = deflate(text.as_bytes())?;
        let len = index.len();
        // An extra field takes at least its 4 header bytes.
        if len == guess || len + 4 <= guess {
            break (text, index, guess - len);
        }
        // The guess grows with every round, and the index's length
        // only by a digit now and then, so the guess catches up.
        guess = len + 4;
    };

    let mut offset: u64 = 0;
    let mut central = Vec::new();
    let mut write_header = |w: &mut dyn Write,
                            name: &str,
                            crc32: u32,
                            deflated_len: usize,
                            inflated_len: usize,
                            padding: usize|
     -> Result<()> {
        let mut extra = Vec::new();
        if padding > 0 {
            extra.extend_from_slice(&PADDING_EXTRA_ID.to_le_bytes());
            extra.extend_from_slice(&u16::try_from(padding - 4)?.to_le_bytes());
            extra.resize(padding, 0);
        }
        let header_offset = u32::try_from(offset).context("archive too large for a ZIP")?;
        let deflated_len_u32 = u32::try_from(deflated_len).context("entry too large")?;
        let inflated_len = u32::try_from(inflated_len).context("entry too large")?;
        let name_len = u16::try_from(name.len())?;

        let mut local = Vec::with_capacity(LOCAL_HEADER_LEN + name.len() + extra.len());
        local.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        common_header(
            &mut local,
            modified,
            crc32,
            deflated_len_u32,
            inflated_len,
            name_len,
        );
        local.extend_from_slice(&u16::try_from(extra.len())?.to_le_bytes());
        local.extend_from_slice(name.as_bytes());
        local.extend_from_slice(&extra);
        w.write_all(&local)?;
        offset += (local.len() + deflated_len) as u64;

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        common_header(
            &mut central,
            modified,
            crc32,
            deflated_len_u32,
            inflated_len,
            name_len,
        );
        central.extend_from_slice(&0u16.to_le_bytes()); // extra field length
        central.extend_from_slice(&0u16.to_le_bytes()); // comment length
        central.extend_from_slice(&0u16.to_le_bytes()); // disk number
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attributes
        central.extend_from_slice(&0u32.to_le_bytes()); // external attributes
        central.extend_from_slice(&header_offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
        Ok(())
    };

    let mut crc = flate2::Crc::new();
    crc.update(index_text.as_bytes());
    write_header(
        w,
        INDEX_NAME,
        crc.sum(),
        index.len(),
        index_text.len(),
        padding,
    )?;
    w.write_all(&index)?;
    for entry in stored {
        write_header(
            w,
            &entry.name,
            entry.crc32,
            entry.deflated_len,
            entry.inflated_len,
            0,
        )?;
        let copied = std::io::copy(&mut data.take(entry.deflated_len as u64), w)?;
        ensure!(
            copied == entry.deflated_len as u64,
            "data file ended in {}",
            entry.name
        );
    }

    let central_offset = u32::try_from(offset).context("archive too large for a ZIP")?;
    let num_entries = u16::try_from(stored.len() + 1)?;
    w.write_all(&central)?;
    let mut end = Vec::with_capacity(22);
    end.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    end.extend_from_slice(&0u16.to_le_bytes()); // this disk
    end.extend_from_slice(&0u16.to_le_bytes()); // disk of central directory
    end.extend_from_slice(&num_entries.to_le_bytes());
    end.extend_from_slice(&num_entries.to_le_bytes());
    end.extend_from_slice(&u32::try_from(central.len())?.to_le_bytes());
    end.extend_from_slice(&central_offset.to_le_bytes());
    end.extend_from_slice(&0u16.to_le_bytes()); // comment length
    w.write_all(&end)?;
    let total = u64::from(central_offset) + (central.len() + end.len()) as u64;
    ensure!(total <= u64::from(u32::MAX), "archive too large for a ZIP");
    Ok(total)
}

/// The fields that local and central headers share, from "version
/// needed" to the file name length.
fn common_header(
    buf: &mut Vec<u8>,
    modified: DosDateTime,
    crc32: u32,
    deflated: u32,
    inflated: u32,
    name_len: u16,
) {
    buf.extend_from_slice(&20u16.to_le_bytes()); // version needed: 2.0
    buf.extend_from_slice(&0x0800u16.to_le_bytes()); // flags: UTF-8 names
    buf.extend_from_slice(&8u16.to_le_bytes()); // method: deflate
    buf.extend_from_slice(&modified.time.to_le_bytes());
    buf.extend_from_slice(&modified.date.to_le_bytes());
    buf.extend_from_slice(&crc32.to_le_bytes());
    buf.extend_from_slice(&deflated.to_le_bytes());
    buf.extend_from_slice(&inflated.to_le_bytes());
    buf.extend_from_slice(&name_len.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::DeflateDecoder;
    use serde_json::Value;

    fn inflate(data: &[u8]) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        DeflateDecoder::new(data).read_to_end(&mut out)?;
        Ok(out)
    }

    fn u16_at(data: &[u8], at: usize) -> usize {
        usize::from(u16::from_le_bytes([data[at], data[at + 1]]))
    }

    fn u32_at(data: &[u8], at: usize) -> usize {
        u32::from_le_bytes(data[at..at + 4].try_into().expect("4 bytes")) as usize
    }

    /// Reads `index.json` the way the webapp does: from the local
    /// header at the start of the file.
    fn read_index(zip: &[u8]) -> Result<Value> {
        assert_eq!(u32_at(zip, 0), 0x0403_4b50);
        let name_len = u16_at(zip, 26);
        assert_eq!(&zip[30..30 + name_len], INDEX_NAME.as_bytes());
        let start = 30 + name_len + u16_at(zip, 28);
        let len = u32_at(zip, 18);
        Ok(serde_json::from_slice(&inflate(&zip[start..start + len])?)?)
    }

    /// The FeatureCollection of `key` in `index`.
    fn read_key(zip: &[u8], key: &Value) -> Result<Value> {
        let offset = key["offset"].as_u64().expect("offset") as usize;
        let len = key["length"].as_u64().expect("length") as usize;
        Ok(serde_json::from_slice(&inflate(
            &zip[offset..offset + len],
        )?)?)
    }

    fn edit(id: &str, x: f64, y: f64) -> KeyEdit {
        KeyEdit {
            id: id.to_string(),
            action: "modify".to_string(),
            topics: "contact".to_string(),
            icon: String::new(),
            class: String::new(),
            importance: 0.5,
            x,
            y,
        }
    }

    /// An archive of `entries`, built the way [`build_edits_by_key`]
    /// does from the sorted records, with the same dedup.
    fn archive(entries: Vec<(&str, Vec<KeyEdit>)>) -> Result<Vec<u8>> {
        let (mut keys, mut stored, mut data) = (Vec::new(), Vec::new(), Vec::new());
        let mut seen = HashMap::new();
        for (name, edits) in entries {
            let bounds = edits
                .iter()
                .map(|e| (e.x, e.y))
                .collect::<BoundsBuilder>()
                .bounds();
            let mut collection = Collection::new(bounds)?;
            for e in &edits {
                collection.add(e)?;
            }
            let num_edits = collection.len();
            let (deflated, crc32, inflated_len) = collection.finish()?;
            let entry = *seen.entry(deflated.clone()).or_insert_with(|| {
                data.extend_from_slice(&deflated);
                stored.push(StoredEntry {
                    name: name.to_string(),
                    crc32,
                    deflated_len: deflated.len(),
                    inflated_len,
                });
                stored.len() - 1
            });
            let (kind, key) = split_entry_name(name)?;
            keys.push(IndexedKey {
                kind,
                name: key.to_string(),
                display_name: (key == "Q680727").then(|| "Migros".to_string()),
                edits: num_edits,
                entry,
            });
        }
        let mut zip = Vec::new();
        let modified = DosDateTime::of(time::UtcDateTime::from_unix_timestamp(1_795_395_723)?);
        let len = write_archive(&mut zip, &keys, &stored, &mut data.as_slice(), modified)?;
        assert_eq!(len as usize, zip.len());
        Ok(zip)
    }

    #[test]
    fn index_points_at_entries() -> Result<()> {
        let mut entries = vec![
            (
                "spider/denner_ch.geojson".to_string(),
                vec![edit("a", 8.5, 47.4), edit("b", 7.4, 46.9)],
            ),
            (
                "wikidata/Q680727.geojson".to_string(),
                vec![edit("c", 8.1, 47.0)],
            ),
        ];
        // Enough keys that the offsets in the index take more digits
        // than a first guess allows for.
        for i in 0..300 {
            entries.push((
                format!("wikidata/Q{}.geojson", 1000 + i),
                vec![edit(&format!("e{i}"), f64::from(i) / 10.0, 1.0)],
            ));
        }
        let zip = archive(
            entries
                .into_iter()
                .map(|(name, edits)| (&*name.leak(), edits))
                .collect(),
        )?;
        let index = read_index(&zip)?;
        assert_eq!(index["wikidata"].as_object().map(Map::len), Some(301));

        let denner = &index["spider"]["denner_ch"];
        assert_eq!(denner["edits"], 2);
        assert!(denner.get("bbox").is_none(), "{denner}");
        let collection = read_key(&zip, denner)?;
        assert_eq!(collection["type"], "FeatureCollection");
        assert_eq!(collection["bbox"], json!([7.4, 46.9, 8.5, 47.4]));
        assert_eq!(
            collection["features"][1]["geometry"]["coordinates"],
            json!([7.4, 46.9])
        );
        assert_eq!(collection["features"][1]["properties"]["id"], "b");

        assert_eq!(index["wikidata"]["Q680727"]["name"], "Migros");
        assert!(index["wikidata"]["Q1000"].get("name").is_none());
        assert!(denner.get("name").is_none());
        let migros = read_key(&zip, &index["wikidata"]["Q680727"])?;
        assert_eq!(migros["features"].as_array().map(Vec::len), Some(1));
        Ok(())
    }

    #[test]
    fn same_data_is_stored_once() -> Result<()> {
        let zip = archive(vec![
            ("spider/a.geojson", vec![edit("x", 1.0, 2.0)]),
            ("spider/b.geojson", vec![edit("y", 1.0, 2.0)]),
            ("wikidata/Q1.geojson", vec![edit("x", 1.0, 2.0)]),
        ])?;
        let index = read_index(&zip)?;
        let (a, q1) = (&index["spider"]["a"], &index["wikidata"]["Q1"]);
        assert_eq!(a, q1);
        assert_ne!(a["offset"], index["spider"]["b"]["offset"]);
        assert_eq!(read_key(&zip, q1)?["features"][0]["properties"]["id"], "x");
        // Only the stored entries are in the central directory.
        let end = zip.len() - 22;
        assert_eq!(u16_at(&zip, end + 10), 3);
        Ok(())
    }

    #[test]
    fn central_directory_lists_every_entry() -> Result<()> {
        let zip = archive(vec![
            ("spider/a.geojson", vec![edit("x", 1.0, 2.0)]),
            ("wikidata/Q1.geojson", vec![edit("y", 3.0, 4.0)]),
        ])?;
        let end = zip.len() - 22;
        assert_eq!(u32_at(&zip, end), 0x0605_4b50);
        assert_eq!(u16_at(&zip, end + 10), 3);
        let mut at = u32_at(&zip, end + 16);
        let mut names = Vec::new();
        for _ in 0..3 {
            assert_eq!(u32_at(&zip, at), 0x0201_4b50);
            let name_len = u16_at(&zip, at + 28);
            let name = std::str::from_utf8(&zip[at + 46..at + 46 + name_len])?;
            // Each local header is where the central directory says,
            // with the same name.
            let local = u32_at(&zip, at + 42);
            assert_eq!(u32_at(&zip, local), 0x0403_4b50);
            assert_eq!(&zip[local + 30..local + 30 + name_len], name.as_bytes());
            names.push(name.to_string());
            at += 46 + name_len;
        }
        assert_eq!(
            names,
            ["index.json", "spider/a.geojson", "wikidata/Q1.geojson"]
        );
        Ok(())
    }

    #[test]
    fn empty_archive() -> Result<()> {
        let zip = archive(Vec::new())?;
        assert_eq!(read_index(&zip)?, json!({"spider": {}, "wikidata": {}}));
        Ok(())
    }

    #[test]
    fn one_feature_per_line() -> Result<()> {
        let bounds: BoundsBuilder = [(179.5, 1.0), (-179.5, 2.0)].into_iter().collect();
        let mut collection = Collection::new(bounds.bounds())?;
        collection.add(&edit("a", 179.5, 1.0))?;
        collection.add(&edit("b", -179.5, 2.0))?;
        let (deflated, crc32, len) = collection.finish()?;
        let text = String::from_utf8(inflate(&deflated)?)?;
        assert_eq!(len, text.len());
        let mut crc = flate2::Crc::new();
        crc.update(text.as_bytes());
        assert_eq!(crc.sum(), crc32);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[0],
            r#"{"type":"FeatureCollection","bbox":[179.5,1.0,-179.5,2.0],"features":["#
        );
        assert_eq!(lines.len(), 4, "{text}");
        assert!(lines[1].ends_with("},"), "{}", lines[1]);
        assert!(lines[2].ends_with('}'), "{}", lines[2]);
        assert_eq!(lines[3], "]}");
        let parsed: Value = serde_json::from_str(&text)?;
        assert_eq!(parsed["features"][1]["properties"]["id"], "b");
        Ok(())
    }

    #[test]
    fn test_dos_date_time() -> Result<()> {
        // 2026-11-23 01:02:03 UTC.
        let t = time::UtcDateTime::from_unix_timestamp(1_795_395_723)?;
        assert_eq!(
            DosDateTime::of(t),
            DosDateTime {
                time: 1 << 11 | 2 << 5 | 1,
                date: 46 << 9 | 11 << 5 | 23,
            }
        );
        let early = time::UtcDateTime::from_unix_timestamp(0)?;
        assert_eq!(DosDateTime::of(early).date >> 9, 0, "clamped to 1980");
        Ok(())
    }

    #[test]
    fn test_split_entry_name() -> Result<()> {
        assert_eq!(
            split_entry_name("spider/denner_ch.geojson")?,
            ("spider", "denner_ch")
        );
        assert_eq!(split_entry_name("wikidata/Q1.geojson")?, ("wikidata", "Q1"));
        assert!(split_entry_name("other/x.geojson").is_err());
        Ok(())
    }

    #[test]
    fn test_is_spider_name() {
        assert!(is_spider_name("denner_ch"));
        assert!(!is_spider_name(""));
        assert!(!is_spider_name("../x"));
        assert!(!is_spider_name("a b"));
    }
}
