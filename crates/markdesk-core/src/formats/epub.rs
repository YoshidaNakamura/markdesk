use crate::error::{MarkDeskError, Result};
use crate::types::{ConvertOptions, ParsedDocument};

/// Parse an EPUB e-book (`.epub`) into Markdown.
pub fn parse(_bytes: &[u8], _options: &ConvertOptions) -> Result<ParsedDocument> {
    Err(MarkDeskError::parse(
        "epub",
        "EPUB parser stub — to be implemented by core-parsers",
    ))
}
