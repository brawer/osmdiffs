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
//! The ZIP is written here rather than with a crate, since the index
//! must know where every other entry's data starts. Its own length
//! depends on those offsets, so [`write_archive`] pads the local header
//! of `index.json` until the two agree.

use super::edits_tiles::{EditTileRow, read_edit};
use super::id_presets::Presets;
use super::tiles::round_importance;
use crate::make_progress_bar;
use anyhow::{Context, Result, bail, ensure};
use flate2::Compression;
use flate2::write::DeflateEncoder;
use indicatif::MultiProgress;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use rayon::prelude::*;
use serde_json::{Map, json};
use std::collections::BTreeMap;
use std::fs::{File, rename};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The name of the first entry of the archive.
const INDEX_NAME: &str = "index.json";

/// The ID of the local extra field that pads the header of
/// `index.json`. ZIP readers skip extra fields they don't know.
const PADDING_EXTRA_ID: u16 = 0x6450;

/// DOS date of every entry, 1980-01-01, the earliest a ZIP can say, so
/// that the archive depends only on the edits.
const DOS_DATE: u16 = (1 << 5) | 1;

/// Length of a local file header without its name and extra field.
const LOCAL_HEADER_LEN: usize = 30;

/// One key of the archive: a spider or a Wikidata ID.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Spider(String),
    Wikidata(String),
}

impl Key {
    /// The entry's name in the archive.
    fn entry_name(&self) -> String {
        match self {
            Key::Spider(spider) => format!("spider/{spider}.geojson"),
            Key::Wikidata(qid) => format!("wikidata/{qid}.geojson"),
        }
    }
}

/// The edits of one key, as indexes into the features of all edits, and
/// their bounding box.
#[derive(Debug)]
struct KeyEdits {
    edits: Vec<u32>,
    /// West, south, east, north.
    bbox: [f64; 4],
}

impl KeyEdits {
    fn new() -> Self {
        Self {
            edits: Vec::new(),
            bbox: [f64::INFINITY, f64::INFINITY, -f64::INFINITY, -f64::INFINITY],
        }
    }

    fn add(&mut self, edit: u32, point: geo::Point<f64>) {
        self.edits.push(edit);
        let [w, s, e, n] = &mut self.bbox;
        *w = w.min(point.x());
        *s = s.min(point.y());
        *e = e.max(point.x());
        *n = n.max(point.y());
    }
}

/// A deflated entry of the archive.
struct Entry {
    name: String,
    deflated: Vec<u8>,
    crc32: u32,
    inflated_len: usize,
}

impl Entry {
    fn deflate(name: String, data: &[u8]) -> Result<Self> {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(data)?;
        Ok(Self::from_deflated(name, encoder.finish()?, data))
    }

    fn from_deflated(name: String, deflated: Vec<u8>, data: &[u8]) -> Self {
        let mut crc = flate2::Crc::new();
        crc.update(data);
        Self {
            name,
            deflated,
            crc32: crc.sum(),
            inflated_len: data.len(),
        }
    }
}

/// Scans `edits.parquet` once and writes `edits-by-key.zip` into
/// `workdir`, with icons from the id-tagging-schema presets in
/// `presets`; see the module docs.
pub fn build_edits_by_key(
    edits: &Path,
    presets: &Path,
    progress: &MultiProgress,
    workdir: &Path,
) -> Result<PathBuf> {
    let out = workdir.join("edits-by-key.zip");
    if super::is_current(&[&out], &[edits, presets])? {
        return Ok(out);
    }
    let presets = Presets::open(presets)?;

    let start = Instant::now();
    let file = File::open(edits).with_context(|| format!("could not open {edits:?}"))?;
    let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
    let num_rows = builder.metadata().file_metadata().num_rows() as u64;
    let progress_bar = make_progress_bar(progress, "edits-by-key", num_rows, "edits");

    // Each edit's feature, serialized once, and the edits of each key.
    let mut features: Vec<String> = Vec::with_capacity(num_rows as usize);
    let mut keys: BTreeMap<Key, KeyEdits> = BTreeMap::new();
    for batch in builder.build()? {
        let batch = batch?;
        let rows: Vec<(String, Vec<Key>, geo::Point<f64>)> = (0..batch.num_rows())
            .into_par_iter()
            .map(|row| {
                let edit = read_edit(&batch, row, &presets)
                    .with_context(|| format!("could not read edit in row {row} of batch"))?;
                Ok((feature_json(&edit), edit_keys(&edit), edit.point))
            })
            .collect::<Result<_>>()?;
        for (feature, edit_keys, point) in rows {
            let index = u32::try_from(features.len()).context("too many edits")?;
            features.push(feature);
            for key in edit_keys {
                keys.entry(key)
                    .or_insert_with(KeyEdits::new)
                    .add(index, point);
            }
        }
        progress_bar.inc(batch.num_rows() as u64);
    }

    let keys: Vec<(Key, KeyEdits)> = keys.into_iter().collect();
    let entries: Vec<Entry> = keys
        .par_iter()
        .map(|(key, key_edits)| deflate_collection(key.entry_name(), &features, &key_edits.edits))
        .collect::<Result<_>>()?;
    drop(features);

    let mut tmp = out.clone();
    tmp.add_extension("tmp");
    let mut writer = BufWriter::with_capacity(1 << 20, File::create(&tmp)?);
    let num_bytes = write_archive(&mut writer, &keys, &entries)?;
    writer.flush()?;
    drop(writer);
    rename(&tmp, &out)?;

    let num_entries: usize = keys.iter().map(|(_, k)| k.edits.len()).sum();
    progress_bar.finish_with_message(format!(
        "{} keys, {num_entries} entries, {num_bytes} bytes",
        keys.len()
    ));
    log::info!(
        elapsed_seconds = start.elapsed().as_secs_f64(),
        edits = num_rows,
        keys = keys.len(),
        spiders = keys.iter().filter(|(k, _)| matches!(k, Key::Spider(_))).count(),
        key_entries = num_entries,
        bytes = num_bytes;
        "build_edits_by_key: done"
    );
    Ok(out)
}

/// The keys an edit belongs to: the spiders of its `sources` and its
/// Wikidata IDs. Spiders whose names couldn't be a file name are left
/// out; AllThePlaces names spiders with lowercase letters, digits and
/// `_`.
fn edit_keys(edit: &EditTileRow) -> Vec<Key> {
    let mut keys: Vec<Key> = edit
        .sources
        .iter()
        .filter_map(|source| source["spider"].as_str())
        .filter(|spider| is_spider_name(spider))
        .map(|spider| Key::Spider(spider.to_string()))
        .chain(edit.wikidata.iter().cloned().map(Key::Wikidata))
        .collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

fn is_spider_name(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// An edit's feature in its key's FeatureCollection: its point, with
/// `id`, `action`, `topics` (joined with `;`), `icon` and `importance`
/// (rounded to two decimals), as in the detail of `edits.pmtiles`.
fn feature_json(edit: &EditTileRow) -> String {
    json!({
        "type": "Feature",
        "geometry": {
            "type": "Point",
            "coordinates": [edit.point.x(), edit.point.y()],
        },
        "properties": {
            "id": edit.id,
            "action": edit.action,
            "topics": edit.topics.join(";"),
            "icon": edit.icon,
            "importance": round_importance(edit.importance),
        },
    })
    .to_string()
}

/// The deflated FeatureCollection of the features at `edits`.
fn deflate_collection(name: String, features: &[String], edits: &[u32]) -> Result<Entry> {
    let mut data = Vec::with_capacity(48 + edits.len() * 130);
    data.extend_from_slice(br#"{"type":"FeatureCollection","features":["#);
    for (i, &edit) in edits.iter().enumerate() {
        if i > 0 {
            data.push(b',');
        }
        data.extend_from_slice(features[edit as usize].as_bytes());
    }
    data.extend_from_slice(b"]}");
    Entry::deflate(name, &data)
}

/// The text of `index.json`, if the deflated data of the first key
/// starts at `first_data_offset`: for each key, the offset and length
/// of its deflated data in the file, its number of edits and its
/// bounding box.
fn index_json(keys: &[(Key, KeyEdits)], entries: &[Entry], first_data_offset: usize) -> String {
    let (mut spiders, mut wikidata) = (Map::new(), Map::new());
    let mut header_offset = first_data_offset - LOCAL_HEADER_LEN - entries[0].name.len();
    for ((key, key_edits), entry) in keys.iter().zip(entries) {
        let offset = header_offset + LOCAL_HEADER_LEN + entry.name.len();
        header_offset = offset + entry.deflated.len();
        let value = json!({
            "offset": offset,
            "length": entry.deflated.len(),
            "edits": key_edits.edits.len(),
            "bbox": key_edits.bbox,
        });
        match key {
            Key::Spider(spider) => spiders.insert(spider.clone(), value),
            Key::Wikidata(qid) => wikidata.insert(qid.clone(), value),
        };
    }
    json!({"spider": spiders, "wikidata": wikidata}).to_string()
}

/// Writes the archive: `index.json`, the `entries` of `keys` in order,
/// and the central directory. Returns the number of bytes written.
fn write_archive(w: &mut impl Write, keys: &[(Key, KeyEdits)], entries: &[Entry]) -> Result<u64> {
    ensure!(keys.len() == entries.len());
    if entries.len() + 1 > usize::from(u16::MAX) {
        bail!("{} keys are too many for a ZIP without ZIP64", keys.len());
    }

    // Where the first key's data starts depends on the length of the
    // deflated index, which depends on where the first key's data
    // starts. Guess, deflate, and pad the index's local header with an
    // extra field where the index came out shorter than guessed; the
    // guess only grows, so this ends.
    let index_header_len = LOCAL_HEADER_LEN + INDEX_NAME.len();
    let mut guess = 0;
    let (index, padding) = loop {
        let first_data_offset = index_header_len
            + guess
            + entries
                .first()
                .map_or(0, |e| LOCAL_HEADER_LEN + e.name.len());
        let text = if entries.is_empty() {
            json!({"spider": {}, "wikidata": {}}).to_string()
        } else {
            index_json(keys, entries, first_data_offset)
        };
        let index = Entry::deflate(INDEX_NAME.to_string(), text.as_bytes())?;
        let len = index.deflated.len();
        // An extra field takes at least its 4 header bytes.
        if len == guess || len + 4 <= guess {
            break (index, guess - len);
        }
        // The guess grows with every round, and the index's length
        // only by a digit now and then, so the guess catches up.
        guess = len + 4;
    };

    let mut offset: u64 = 0;
    let mut central = Vec::new();
    let mut write_entry = |w: &mut dyn Write, entry: &Entry, padding: usize| -> Result<()> {
        let mut extra = Vec::new();
        if padding > 0 {
            extra.extend_from_slice(&PADDING_EXTRA_ID.to_le_bytes());
            extra.extend_from_slice(&u16::try_from(padding - 4)?.to_le_bytes());
            extra.resize(padding, 0);
        }
        let header_offset = u32::try_from(offset).context("archive too large for a ZIP")?;
        let deflated_len = u32::try_from(entry.deflated.len()).context("entry too large")?;
        let inflated_len = u32::try_from(entry.inflated_len).context("entry too large")?;
        let name_len = u16::try_from(entry.name.len())?;

        let mut local = Vec::with_capacity(LOCAL_HEADER_LEN + entry.name.len() + extra.len());
        local.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        common_header(
            &mut local,
            entry.crc32,
            deflated_len,
            inflated_len,
            name_len,
        );
        local.extend_from_slice(&u16::try_from(extra.len())?.to_le_bytes());
        local.extend_from_slice(entry.name.as_bytes());
        local.extend_from_slice(&extra);
        w.write_all(&local)?;
        w.write_all(&entry.deflated)?;
        offset += (local.len() + entry.deflated.len()) as u64;

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        common_header(
            &mut central,
            entry.crc32,
            deflated_len,
            inflated_len,
            name_len,
        );
        central.extend_from_slice(&0u16.to_le_bytes()); // extra field length
        central.extend_from_slice(&0u16.to_le_bytes()); // comment length
        central.extend_from_slice(&0u16.to_le_bytes()); // disk number
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attributes
        central.extend_from_slice(&0u32.to_le_bytes()); // external attributes
        central.extend_from_slice(&header_offset.to_le_bytes());
        central.extend_from_slice(entry.name.as_bytes());
        Ok(())
    };
    write_entry(w, &index, padding)?;
    for entry in entries {
        write_entry(w, entry, 0)?;
    }

    let central_offset = u32::try_from(offset).context("archive too large for a ZIP")?;
    let num_entries = u16::try_from(entries.len() + 1)?;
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
fn common_header(buf: &mut Vec<u8>, crc32: u32, deflated: u32, inflated: u32, name_len: u16) {
    buf.extend_from_slice(&20u16.to_le_bytes()); // version needed: 2.0
    buf.extend_from_slice(&0x0800u16.to_le_bytes()); // flags: UTF-8 names
    buf.extend_from_slice(&8u16.to_le_bytes()); // method: deflate
    buf.extend_from_slice(&0u16.to_le_bytes()); // time
    buf.extend_from_slice(&DOS_DATE.to_le_bytes());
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
    use std::io::Read;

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

    fn archive(keys: Vec<(Key, Vec<geo::Point<f64>>)>) -> Result<Vec<u8>> {
        let mut features = Vec::new();
        let mut with_edits = Vec::new();
        for (key, points) in keys {
            let mut key_edits = KeyEdits::new();
            for p in points {
                let i = features.len() as u32;
                features.push(format!(
                    r#"{{"type":"Feature","geometry":{{"type":"Point","coordinates":[{},{}]}},"properties":{{"id":"e{i}"}}}}"#,
                    p.x(),
                    p.y()
                ));
                key_edits.add(i, p);
            }
            with_edits.push((key, key_edits));
        }
        let entries = with_edits
            .iter()
            .map(|(k, e)| deflate_collection(k.entry_name(), &features, &e.edits))
            .collect::<Result<Vec<_>>>()?;
        let mut zip = Vec::new();
        let len = write_archive(&mut zip, &with_edits, &entries)?;
        assert_eq!(len as usize, zip.len());
        Ok(zip)
    }

    #[test]
    fn index_points_at_entries() -> Result<()> {
        let mut keys = vec![
            (
                Key::Spider("denner_ch".to_string()),
                vec![geo::point!(x: 8.5, y: 47.4), geo::point!(x: 7.4, y: 46.9)],
            ),
            (
                Key::Wikidata("Q680727".to_string()),
                vec![geo::point!(x: 8.1, y: 47.0)],
            ),
        ];
        // Enough keys that the offsets in the index take more digits
        // than a first guess allows for.
        for i in 0..300 {
            keys.push((
                Key::Wikidata(format!("Q{}", 1000 + i)),
                vec![geo::point!(x: f64::from(i) / 10.0, y: 1.0)],
            ));
        }
        keys.sort_by(|a, b| a.0.cmp(&b.0));
        let zip = archive(keys)?;
        let index = read_index(&zip)?;
        assert_eq!(index["wikidata"].as_object().map(Map::len), Some(301));

        let denner = &index["spider"]["denner_ch"];
        assert_eq!(denner["edits"], 2);
        assert_eq!(denner["bbox"], json!([7.4, 46.9, 8.5, 47.4]));
        let (offset, len) = (
            denner["offset"].as_u64().expect("offset") as usize,
            denner["length"].as_u64().expect("length") as usize,
        );
        let collection: Value = serde_json::from_slice(&inflate(&zip[offset..offset + len])?)?;
        assert_eq!(collection["type"], "FeatureCollection");
        assert_eq!(
            collection["features"][1]["geometry"]["coordinates"],
            json!([7.4, 46.9])
        );

        let migros = &index["wikidata"]["Q680727"];
        let offset = migros["offset"].as_u64().expect("offset") as usize;
        let len = migros["length"].as_u64().expect("length") as usize;
        let collection: Value = serde_json::from_slice(&inflate(&zip[offset..offset + len])?)?;
        assert_eq!(collection["features"].as_array().map(Vec::len), Some(1));
        Ok(())
    }

    #[test]
    fn central_directory_lists_every_entry() -> Result<()> {
        let zip = archive(vec![
            (
                Key::Spider("a".to_string()),
                vec![geo::point!(x: 1.0, y: 2.0)],
            ),
            (
                Key::Wikidata("Q1".to_string()),
                vec![geo::point!(x: 3.0, y: 4.0)],
            ),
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
    fn test_is_spider_name() {
        assert!(is_spider_name("denner_ch"));
        assert!(!is_spider_name(""));
        assert!(!is_spider_name("../x"));
        assert!(!is_spider_name("a b"));
    }
}
