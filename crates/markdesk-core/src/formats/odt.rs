use crate::error::{MarkDeskError, Result};
use crate::types::{ConvertOptions, ParsedDocument};

/// Parse an OpenDocument Text file (`.odt`) into Markdown.
pub fn parse(_bytes: &[u8], _options: &ConvertOptions) -> Result<ParsedDocument> {
    Err(MarkDeskError::parse(
        "odt",
        "ODT parser stub — to be implemented by core-parsers",
    ))
}
