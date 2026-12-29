//! `markdesk-core`: Pure-Rust Office & PDF to AI/RAG Markdown conversion engine.

pub mod batch;
pub mod detect;
pub mod error;
pub mod formats;
pub mod postprocess;
pub mod types;

pub use error::{MarkDeskError, Result};
pub use types::{
    BatchItemResult, BatchOptions, BatchProgress, BatchReport, ConversionResult, ConvertOptions,
    DocumentMetadata, Format, InspectResult, ParsedDocument, PiiKind, PiiReport, RagChunk,
};

use std::path::Path;
use std::time::Instant;

/// Returns the list of all supported document formats.
pub fn supported_formats() -> &'static [Format] {
    Format::ALL_SUPPORTED
}

/// Read a file from disk and convert it to Markdown/JSON with post-processing.
pub fn convert_file(path: impl AsRef<Path>, options: &ConvertOptions) -> Result<ConversionResult> {
    let path = path.as_ref();
    let bytes = std::fs::read(path)?;
    let mut effective_opts = options.clone();
    if effective_opts.source_name.is_none() {
        effective_opts.source_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(ToOwned::to_owned);
    }
    convert_bytes(&bytes, Some(path), &effective_opts)
}

/// Convert in-memory document bytes to Markdown with optional path hint and options.
pub fn convert_bytes(
    bytes: &[u8],
    path_hint: Option<&Path>,
    options: &ConvertOptions,
) -> Result<ConversionResult> {
    let started = Instant::now();

    let format = options
        .format_hint
        .filter(Format::is_supported)
        .unwrap_or_else(|| detect::detect_format(path_hint, bytes));

    if !format.is_supported() {
        let label = path_hint
            .map(|p| p.display().to_string())
            .or_else(|| options.source_name.clone())
            .unwrap_or_else(|| "<bytes>".to_string());
        return Err(MarkDeskError::UnsupportedFormat(label));
    }

    let mut parsed = formats::parse_by_format(format, bytes, options)?;
    if parsed.metadata.source_name.is_none() {
        parsed.metadata.source_name = options.source_name.clone().or_else(|| {
            path_hint
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .map(ToOwned::to_owned)
        });
    }
    if parsed.metadata.file_size_bytes.is_none() {
        parsed.metadata.file_size_bytes = Some(bytes.len() as u64);
    }

    let elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(postprocess::apply_postprocessing(
        parsed, format, options, elapsed_ms,
    ))
}

/// Inspect a file from disk without generating chunks or frontmatter.
pub fn inspect_file(path: impl AsRef<Path>) -> Result<InspectResult> {
    let path = path.as_ref();
    let bytes = std::fs::read(path)?;
    inspect_bytes(&bytes, Some(path))
}

/// Inspect in-memory document bytes and return detected format, metadata, and token estimate.
pub fn inspect_bytes(bytes: &[u8], path_hint: Option<&Path>) -> Result<InspectResult> {
    let result = convert_bytes(bytes, path_hint, &ConvertOptions::default())?;
    Ok(InspectResult {
        format: result.format,
        metadata: result.metadata,
        estimated_tokens: result.token_count,
        warnings: result.warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_formats_non_empty() {
        let formats = supported_formats();
        assert_eq!(formats.len(), 12);
        assert!(formats.contains(&Format::Pdf));
        assert!(formats.contains(&Format::Docx));
        assert!(formats.contains(&Format::Xlsx));
    }

    #[test]
    fn detect_pdf_magic() {
        assert_eq!(detect::detect_format(None, b"%PDF-1.7\n..."), Format::Pdf);
    }

    #[test]
    fn unknown_format_returns_error() {
        let err = convert_bytes(b"random binary", None, &ConvertOptions::default()).unwrap_err();
        assert!(matches!(err, MarkDeskError::UnsupportedFormat(_)));
    }

    #[test]
    fn normalize_markdown_collapses_blank_lines() {
        let normalized = postprocess::normalize_markdown("\r\n# Title  \r\n\r\n\r\nHello\n\n");
        assert_eq!(normalized, "# Title\n\nHello\n");
    }
}
