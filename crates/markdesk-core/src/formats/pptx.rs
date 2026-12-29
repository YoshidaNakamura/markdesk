use crate::error::{MarkDeskError, Result};
use crate::types::{ConvertOptions, ParsedDocument};

/// Parse an OOXML PowerPoint presentation (`.pptx`) into Markdown including speaker notes.
pub fn parse(_bytes: &[u8], _options: &ConvertOptions) -> Result<ParsedDocument> {
    Err(MarkDeskError::parse(
        "pptx",
        "PPTX parser stub — to be implemented by core-parsers",
    ))
}
