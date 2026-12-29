use crate::error::{MarkDeskError, Result};
use crate::types::{ConvertOptions, ParsedDocument};

/// Parse an HTML document into clean Markdown (filtering `<script>`, `<style>`, `<nav>`).
pub fn parse(_bytes: &[u8], _options: &ConvertOptions) -> Result<ParsedDocument> {
    Err(MarkDeskError::parse(
        "html",
        "HTML parser stub — to be implemented by core-parsers",
    ))
}
