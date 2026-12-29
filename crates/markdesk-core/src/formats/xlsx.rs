use crate::error::{MarkDeskError, Result};
use crate::types::{ConvertOptions, Format, ParsedDocument};

/// Parse Excel/OpenDocument spreadsheets (`.xlsx`, `.xls`, `.xlsb`, `.ods`) into Markdown tables using `calamine`.
pub fn parse(_bytes: &[u8], format: Format, _options: &ConvertOptions) -> Result<ParsedDocument> {
    Err(MarkDeskError::parse(
        format.as_str(),
        "Spreadsheet parser stub — to be implemented by core-parsers",
    ))
}
