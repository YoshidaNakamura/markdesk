use crate::error::{MarkDeskError, Result};
use crate::types::{ConvertOptions, ParsedDocument};

/// Parse CSV or TSV tabular data into a Markdown table.
pub fn parse(_bytes: &[u8], delimiter: u8, _options: &ConvertOptions) -> Result<ParsedDocument> {
    let label = if delimiter == b'\t' { "tsv" } else { "csv" };
    Err(MarkDeskError::parse(
        label,
        "CSV/TSV parser stub — to be implemented by core-parsers",
    ))
}
