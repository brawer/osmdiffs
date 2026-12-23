//! Generic helpers for decoding a single row's worth of leaf values out
//! of an Arrow [`RecordBatch`]/[`StructArray`] read back from a Parquet
//! file -- shared by every reader in this crate that walks a
//! `ParquetRecordBatchReaderBuilder`-produced batch by hand:
//! `places::reader` (flat columns, for `alltheplaces.parquet`) and
//! `pipeline::edits`/`pipeline::conflated_tiles` (nested `atp`/`osm`
//! struct columns, for `conflated.parquet`).
//!
//! [`RecordBatch::column_by_name`] and [`StructArray::column_by_name`]
//! have the identical signature -- `Option<&ArrayRef>` -- so
//! [`ColumnSource`] unifies "look up a named column, whether at the
//! schema root or nested inside a struct" behind one trait, and every
//! function below is generic over it instead of being written twice.

use anyhow::{Context, Result};
use arrow::array::{
    Array, ArrayRef, BinaryArray, Float32Array, ListArray, MapArray, RecordBatch, StringArray,
    StructArray, UInt16Array, UInt32Array, UInt64Array,
};

/// Something a named column can be looked up in -- a [`RecordBatch`]
/// (columns at the schema root) or a [`StructArray`] (fields of a
/// nested struct column, e.g. `conflated.parquet`'s `atp`/`osm`).
pub(crate) trait ColumnSource {
    fn column_by_name(&self, name: &str) -> Option<&ArrayRef>;
}

impl ColumnSource for RecordBatch {
    fn column_by_name(&self, name: &str) -> Option<&ArrayRef> {
        RecordBatch::column_by_name(self, name)
    }
}

impl ColumnSource for StructArray {
    fn column_by_name(&self, name: &str) -> Option<&ArrayRef> {
        StructArray::column_by_name(self, name)
    }
}

fn column<'a>(src: &'a impl ColumnSource, name: &str) -> Result<&'a ArrayRef> {
    src.column_by_name(name)
        .with_context(|| format!("missing column '{name}'"))
}

/// Looks up `name` as a nested struct column -- e.g. `conflated.parquet`'s
/// top-level `osm` column, or `osm`'s own nested `modified` field. Works
/// for both a [`RecordBatch`] and a [`StructArray`] source, since a
/// struct-typed column decodes to a [`StructArray`] either way.
pub(crate) fn get_struct<'a>(src: &'a impl ColumnSource, name: &str) -> Result<&'a StructArray> {
    column(src, name)?
        .as_any()
        .downcast_ref::<StructArray>()
        .with_context(|| format!("column '{name}' is not a struct"))
}

pub(crate) fn get_string(src: &impl ColumnSource, name: &str, row: usize) -> Result<String> {
    Ok(column(src, name)?
        .as_any()
        .downcast_ref::<StringArray>()
        .with_context(|| format!("column '{name}' is not a string"))?
        .value(row)
        .to_owned())
}

pub(crate) fn get_u64(src: &impl ColumnSource, name: &str, row: usize) -> Result<u64> {
    Ok(column(src, name)?
        .as_any()
        .downcast_ref::<UInt64Array>()
        .with_context(|| format!("column '{name}' is not UInt64"))?
        .value(row))
}

pub(crate) fn get_u32(src: &impl ColumnSource, name: &str, row: usize) -> Result<u32> {
    Ok(column(src, name)?
        .as_any()
        .downcast_ref::<UInt32Array>()
        .with_context(|| format!("column '{name}' is not UInt32"))?
        .value(row))
}

pub(crate) fn get_u16(src: &impl ColumnSource, name: &str, row: usize) -> Result<u16> {
    Ok(column(src, name)?
        .as_any()
        .downcast_ref::<UInt16Array>()
        .with_context(|| format!("column '{name}' is not UInt16"))?
        .value(row))
}

pub(crate) fn get_f32(src: &impl ColumnSource, name: &str, row: usize) -> Result<f32> {
    Ok(column(src, name)?
        .as_any()
        .downcast_ref::<Float32Array>()
        .with_context(|| format!("column '{name}' is not Float32"))?
        .value(row))
}

pub(crate) fn get_binary(src: &impl ColumnSource, name: &str, row: usize) -> Result<Vec<u8>> {
    Ok(column(src, name)?
        .as_any()
        .downcast_ref::<BinaryArray>()
        .with_context(|| format!("column '{name}' is not Binary"))?
        .value(row)
        .to_vec())
}

/// Decodes a `MAP<UTF8, UTF8>` column (e.g. `conflated.parquet`'s
/// `atp.tags`/`osm.tags`, or `alltheplaces.parquet`'s `tags`) at `row`
/// into key/value pairs, in the map's own order.
pub(crate) fn get_tags(
    src: &impl ColumnSource,
    name: &str,
    row: usize,
) -> Result<Vec<(String, String)>> {
    let col = column(src, name)?
        .as_any()
        .downcast_ref::<MapArray>()
        .with_context(|| format!("column '{name}' is not a MapArray"))?;

    let entry = col.value(row);
    let keys = entry
        .column_by_name("key")
        .with_context(|| format!("map '{name}' has no 'key' field"))?
        .as_any()
        .downcast_ref::<StringArray>()
        .with_context(|| format!("map '{name}' keys are not strings"))?;
    let values = entry
        .column_by_name("value")
        .with_context(|| format!("map '{name}' has no 'value' field"))?
        .as_any()
        .downcast_ref::<StringArray>()
        .with_context(|| format!("map '{name}' values are not strings"))?;

    let mut tags = Vec::with_capacity(keys.len());
    for i in 0..keys.len() {
        tags.push((keys.value(i).to_owned(), values.value(i).to_owned()));
    }
    Ok(tags)
}

/// Whether the column `name` of `src` is null at `row`.
fn is_null(src: &impl ColumnSource, name: &str, row: usize) -> Result<bool> {
    Ok(column(src, name)?.is_null(row))
}

/// The string at `row` of the column `name` of `src`, or `None` if null.
pub(crate) fn get_optional_string(
    src: &impl ColumnSource,
    name: &str,
    row: usize,
) -> Result<Option<String>> {
    if is_null(src, name, row)? {
        return Ok(None);
    }
    get_string(src, name, row).map(Some)
}

/// The float at `row` of the column `name` of `src`, or `None` if null.
pub(crate) fn get_optional_f32(
    src: &impl ColumnSource,
    name: &str,
    row: usize,
) -> Result<Option<f32>> {
    if is_null(src, name, row)? {
        return Ok(None);
    }
    get_f32(src, name, row).map(Some)
}

/// Like [`get_optional_string`], but also `None` if `src` has no
/// column `name`, as in files written before it was added.
pub(crate) fn get_string_if_present(
    src: &impl ColumnSource,
    name: &str,
    row: usize,
) -> Result<Option<String>> {
    if src.column_by_name(name).is_none() {
        return Ok(None);
    }
    get_optional_string(src, name, row)
}

/// Like [`get_optional_f32`], but also `None` if `src` has no column
/// `name`, as in files written before it was added.
pub(crate) fn get_f32_if_present(
    src: &impl ColumnSource,
    name: &str,
    row: usize,
) -> Result<Option<f32>> {
    if src.column_by_name(name).is_none() {
        return Ok(None);
    }
    get_optional_f32(src, name, row)
}

/// The `atp.address_line` of `conflated.parquet`: the one-line address
/// that AllThePlaces gave, and which parts of it weren't understood.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AddressLine {
    pub(crate) text: String,
    /// Run lengths in code points of `text`, alternating between
    /// understood and unparsed, starting with understood; empty if all
    /// of `text` was understood. See `docs/outputs/CONFLATED_PARQUET.md`.
    pub(crate) unparsed: Vec<u32>,
}

/// The `address_line` of `atp`, the `atp` struct of `conflated.parquet`,
/// at `row`, or `None` if it is null there, or the file predates it
/// ([brawer/osmdiffs#1318](https://github.com/brawer/osmdiffs/issues/1318)).
pub(crate) fn get_address_line(atp: &StructArray, row: usize) -> Result<Option<AddressLine>> {
    if atp.column_by_name("address_line").is_none() {
        return Ok(None);
    }
    let line = get_struct(atp, "address_line")?;
    if line.is_null(row) {
        return Ok(None);
    }
    let unparsed = column(line, "unparsed")?
        .as_any()
        .downcast_ref::<ListArray>()
        .context("column 'unparsed' is not a list")?
        .value(row);
    let unparsed = unparsed
        .as_any()
        .downcast_ref::<UInt32Array>()
        .context("column 'unparsed' is not a list of UInt32")?;
    Ok(Some(AddressLine {
        text: get_string(line, "text", row)?,
        unparsed: unparsed.values().to_vec(),
    }))
}

/// `tags`, the `atp.tags` of a `conflated.parquet` row without
/// `address` tags, with `line`, its `atp.address_line`, put back among
/// them, as AllThePlaces gave it before
/// [brawer/osmdiffs#1318](https://github.com/brawer/osmdiffs/issues/1318)
/// moved it out: under `addr:full`, or under `addr:street_address` if
/// `tags` already have an `addr:full`. Nothing changes if the line is
/// the `addr:street` in `tags`, which stays there.
pub(crate) fn with_address_line(
    mut tags: Vec<(String, String)>,
    line: Option<&AddressLine>,
) -> Vec<(String, String)> {
    let Some(line) = line else {
        return tags;
    };
    let has = |key: &str| tags.iter().any(|(k, _)| k == key);
    if tags
        .iter()
        .any(|(k, v)| k == "addr:street" && v.trim() == line.text)
    {
        return tags;
    }
    let key = match (has("addr:full"), has("addr:street_address")) {
        (false, _) => "addr:full",
        (true, false) => "addr:street_address",
        (true, true) => return tags,
    };
    tags.push((key.to_string(), line.text.clone()));
    tags
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn test_with_address_line() {
        let line = AddressLine {
            text: "Müllerstr. 10".to_string(),
            unparsed: vec![0],
        };
        let shop = tags(&[("shop", "bakery")]);
        assert_eq!(with_address_line(shop.clone(), None), shop);
        assert_eq!(
            with_address_line(shop.clone(), Some(&line)),
            tags(&[("shop", "bakery"), ("addr:full", "Müllerstr. 10")])
        );
        // AllThePlaces gave both: the line is `addr:street_address`.
        let full = tags(&[("addr:full", "Müllerstr. 10, 13353 Berlin")]);
        assert_eq!(
            with_address_line(full.clone(), Some(&line)),
            tags(&[
                ("addr:full", "Müllerstr. 10, 13353 Berlin"),
                ("addr:street_address", "Müllerstr. 10"),
            ])
        );
        // `addr:street` without a house number stays in `atp.tags`.
        let street = tags(&[("addr:street", "Müllerstr. 10 ")]);
        assert_eq!(with_address_line(street.clone(), Some(&line)), street);
    }
}
