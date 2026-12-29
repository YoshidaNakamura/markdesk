use crate::error::{MarkDeskError, Result};
use crate::types::{ConvertOptions, ParsedDocument};

/// Parse a PDF document into Markdown using `pdf_oxide`.
pub fn parse(_bytes: &[u8], _options: &ConvertOptions) -> Result<ParsedDocument> {
    Err(MarkDeskError::parse(
        "pdf",
        "PDF parser stub — to be implemented by core-parsers",
    ))
}
