//! Warnings: what a human reviewer should check before taking data into
//! OpenStreetMap, such as an address whose street may be on another
//! side of town
//! ([brawer/osmdiffs#1271](https://github.com/brawer/osmdiffs/issues/1271))
//! or an email address that looks like a person's. Each warning has a
//! code, which says what to check, and parameters, plain strings whose
//! meaning depends on the code, such as the OSM elements (`way/123`) of
//! the other streets, or the key whose sources disagree. A tool can
//! word each code in the reader's language and put the parameters into
//! the sentence.
//!
//! `conflated.parquet` and `edits.parquet` both have a `warnings`
//! column of this shape; the tiles carry them as a JSON array of
//! `{"code": ..., "params": [...]}` objects.

use anyhow::{Context, Result};
use arrow::array::{
    Array, ArrayRef, ListArray, RecordBatch, StringArray, StructArray,
    builder::{ListBuilder, StringBuilder, StructBuilder},
};
use arrow_schema::{DataType, Field, Fields};
use deepsize::DeepSizeOf;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// A warning about a row of `conflated.parquet` or `edits.parquet`;
/// see the module docs.
#[derive(
    Clone, Debug, DeepSizeOf, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize,
)]
pub(crate) struct Warning {
    /// What to check, such as `side_nearby`.
    pub(crate) code: String,
    /// The details, such as `way/123`; their meaning depends on `code`.
    pub(crate) params: Vec<String>,
}

impl Warning {
    pub(crate) fn new(code: &str, params: Vec<String>) -> Warning {
        Warning {
            code: code.to_string(),
            params,
        }
    }

    /// A warning whose code says it all, such as `replaces_email`.
    pub(crate) fn bare(code: &str) -> Warning {
        Warning::new(code, Vec::new())
    }

    /// A warning with one parameter, such as `sources_disagree` with
    /// the key `email`.
    pub(crate) fn with_param(code: &str, param: &str) -> Warning {
        Warning::new(code, vec![param.to_string()])
    }
}

/// The fields of one `warnings` list entry: its `code`, such as
/// `side_nearby`, and its `params`, such as `way/123`.
pub(crate) fn fields() -> Fields {
    Fields::from(vec![
        Field::new("code", DataType::Utf8, false),
        Field::new_list("params", Field::new("item", DataType::Utf8, false), false),
    ])
}

/// The `warnings` column: a non-null list, mostly empty.
pub(crate) fn list_field(name: &str) -> Field {
    Field::new_list(
        name,
        Field::new("item", DataType::Struct(fields()), false),
        false,
    )
}

/// A builder for a `warnings` column of [list_field]'s type.
pub(crate) fn list_builder() -> ListBuilder<StructBuilder> {
    let params = ListBuilder::new(StringBuilder::new()).with_field(Field::new(
        "item",
        DataType::Utf8,
        /* nullable */ false,
    ));
    ListBuilder::new(StructBuilder::new(
        fields(),
        vec![Box::new(StringBuilder::new()), Box::new(params)],
    ))
    .with_field(Field::new(
        "item",
        DataType::Struct(fields()),
        /* nullable */ false,
    ))
}

/// Appends `warnings` as one entry of a [list_builder].
pub(crate) fn append(builder: &mut ListBuilder<StructBuilder>, warnings: &[Warning]) {
    let entries = builder.values();
    for warning in warnings {
        entries
            .field_builder::<StringBuilder>(0)
            .expect("warnings.code")
            .append_value(&warning.code);
        let params = entries
            .field_builder::<ListBuilder<StringBuilder>>(1)
            .expect("warnings.params");
        for param in &warning.params {
            params.values().append_value(param);
        }
        params.append(true);
        entries.append(true);
    }
    builder.append(true);
}

/// A `warnings` column with one entry per item of `rows`.
pub(crate) fn column<'a>(rows: impl IntoIterator<Item = &'a [Warning]>) -> ArrayRef {
    let mut builder = list_builder();
    for warnings in rows {
        append(&mut builder, warnings);
    }
    Arc::new(builder.finish())
}

/// The warnings of row `row` of a `warnings` column.
pub(crate) fn read(col: &ArrayRef, row: usize) -> Result<Vec<Warning>> {
    let list = col
        .as_any()
        .downcast_ref::<ListArray>()
        .context("column 'warnings' is not a ListArray")?;
    if list.is_null(row) {
        return Ok(Vec::new());
    }
    let entries = list.value(row);
    let entries = entries
        .as_any()
        .downcast_ref::<StructArray>()
        .context("warnings are not structs")?;
    let codes = entries
        .column_by_name("code")
        .and_then(|c| c.as_any().downcast_ref::<StringArray>())
        .context("warnings.code is not a string")?;
    let params = entries
        .column_by_name("params")
        .and_then(|p| p.as_any().downcast_ref::<ListArray>())
        .context("warnings.params is not a ListArray")?;
    let mut warnings = Vec::with_capacity(entries.len());
    for i in 0..entries.len() {
        let values = params.value(i);
        let values = values
            .as_any()
            .downcast_ref::<StringArray>()
            .context("warnings.params are not strings")?;
        warnings.push(Warning {
            code: codes.value(i).to_string(),
            params: (0..values.len())
                .map(|j| values.value(j).to_string())
                .collect(),
        });
    }
    Ok(warnings)
}

/// The `warnings` of row `row` of `batch`; empty if the file predates
/// the column.
pub(crate) fn read_if_present(batch: &RecordBatch, row: usize) -> Result<Vec<Warning>> {
    match batch.column_by_name("warnings") {
        Some(col) => read(col, row),
        None => Ok(Vec::new()),
    }
}

/// `warnings` as the tiles carry them: a JSON array of
/// `{"code": ..., "params": [...]}` objects.
pub(crate) fn to_json(warnings: &[Warning]) -> String {
    serde_json::to_string(warnings).expect("warnings serialize to JSON")
}

#[cfg(test)]
mod tests {
    use super::*;
    use arrow_schema::Schema;

    #[test]
    fn round_trips_through_a_column() {
        let rows = [
            vec![
                Warning::with_param("side_nearby", "way/123"),
                Warning::bare("replaces_email"),
            ],
            vec![],
            vec![Warning::new(
                "side_nearby",
                vec!["way/1".to_string(), "way/2".to_string()],
            )],
        ];
        let col = column(rows.iter().map(Vec::as_slice));
        let schema = Arc::new(Schema::new(vec![list_field("warnings")]));
        let batch = RecordBatch::try_new(schema, vec![col]).expect("batch");
        for (i, row) in rows.iter().enumerate() {
            assert_eq!(&read_if_present(&batch, i).expect("read"), row);
        }
    }

    #[test]
    fn reads_nothing_without_the_column() {
        let schema = Arc::new(Schema::new(vec![Field::new("x", DataType::Utf8, false)]));
        let x: ArrayRef = Arc::new(StringArray::from(vec!["a"]));
        let batch = RecordBatch::try_new(schema, vec![x]).expect("batch");
        assert!(read_if_present(&batch, 0).expect("read").is_empty());
    }

    #[test]
    fn writes_json_for_the_tiles() {
        let warnings = [
            Warning::with_param("sources_disagree", "email"),
            Warning::bare("replaces_email"),
        ];
        assert_eq!(
            to_json(&warnings),
            r#"[{"code":"sources_disagree","params":["email"]},{"code":"replaces_email","params":[]}]"#
        );
    }
}
