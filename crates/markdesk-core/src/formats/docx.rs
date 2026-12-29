use crate::error::{MarkDeskError, Result};
use crate::types::{ConvertOptions, ParsedDocument};

/// Parse an OOXML Word document (`.docx`) into Markdown.
pub fn parse(_bytes: &[u8], _options: &ConvertOptions) -> Result<ParsedDocument> {
    Err(MarkDeskError::parse(
        "docx",
        "DOCX parser stub — to be implemented by core-parsers",
    ))
}
