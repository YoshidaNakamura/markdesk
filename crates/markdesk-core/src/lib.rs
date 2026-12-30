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
    let started = Instant::now();
    let (format, parsed) = parse_file(path, options)?;
    let elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(postprocess::apply_postprocessing(
        parsed, format, options, elapsed_ms,
    ))
}

/// Read and parse a file from disk into an intermediate `(Format, ParsedDocument)`
/// before post-processing (frontmatter, PII redaction, RAG chunking).
pub fn parse_file(
    path: impl AsRef<Path>,
    options: &ConvertOptions,
) -> Result<(Format, ParsedDocument)> {
    let path = path.as_ref();
    let bytes = std::fs::read(path)?;
    let mut effective_opts = options.clone();
    if effective_opts.source_name.is_none() {
        effective_opts.source_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(ToOwned::to_owned);
    }
    parse_bytes(&bytes, Some(path), &effective_opts)
}

/// Parse in-memory document bytes into an intermediate `(Format, ParsedDocument)`
/// before post-processing.
pub fn parse_bytes(
    bytes: &[u8],
    path_hint: Option<&Path>,
    options: &ConvertOptions,
) -> Result<(Format, ParsedDocument)> {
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

    Ok((format, parsed))
}

/// Re-apply post-processing (normalization, PII redaction, RAG chunking, YAML frontmatter)
/// to an already-parsed document in memory without re-reading or re-parsing from disk.
pub fn reprocess_parsed(
    parsed: &ParsedDocument,
    format: Format,
    options: &ConvertOptions,
    elapsed_ms: u64,
) -> ConversionResult {
    postprocess::apply_postprocessing(parsed.clone(), format, options, elapsed_ms)
}

/// Convert in-memory document bytes to Markdown with optional path hint and options.
pub fn convert_bytes(
    bytes: &[u8],
    path_hint: Option<&Path>,
    options: &ConvertOptions,
) -> Result<ConversionResult> {
    let started = Instant::now();
    let (format, parsed) = parse_bytes(bytes, path_hint, options)?;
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

    #[test]
    fn parse_file_and_reprocess_parsed_in_memory() {
        let tmp_path = std::env::temp_dir().join(format!(
            "markdesk_core_parse_test_{}.html",
            std::process::id()
        ));
        let html = "<!doctype html><html><head><title>Spec alice@example.com</title></head><body>\
            <h1>Overview</h1><p>Contact alice@example.com for details.</p>\
            <h2>Details</h2><p>Pure Rust conversion without disk re-reads.</p>\
            </body></html>";
        std::fs::write(&tmp_path, html).unwrap();

        let (format, parsed) = parse_file(&tmp_path, &ConvertOptions::default()).unwrap();
        let _ = std::fs::remove_file(&tmp_path);

        assert_eq!(format, Format::Html);
        assert_eq!(
            parsed.metadata.source_name.as_deref(),
            tmp_path.file_name().and_then(|n| n.to_str())
        );

        let plain = reprocess_parsed(&parsed, format, &ConvertOptions::default(), 0);
        assert!(!plain.markdown.starts_with("---\n"));
        assert!(plain.markdown.contains("alice@example.com"));
        assert!(plain.chunks.is_empty());
        assert_eq!(plain.pii_report.total_redactions, 0);

        let enriched = reprocess_parsed(
            &parsed,
            format,
            &ConvertOptions {
                frontmatter: true,
                redact_pii: true,
                chunk_max_tokens: Some(32),
                chunk_overlap: 4,
                ..ConvertOptions::default()
            },
            1,
        );
        assert!(enriched.markdown.starts_with("---\n"));
        assert!(!enriched.markdown.contains("alice@example.com"));
        assert!(enriched.markdown.contains("[REDACTED_EMAIL]"));
        assert!(enriched.pii_report.total_redactions >= 2);
        assert_eq!(
            enriched.metadata.title.as_deref(),
            Some("Spec [REDACTED_EMAIL]")
        );
        assert_eq!(
            parsed.metadata.title.as_deref(),
            Some("Spec alice@example.com")
        );
        assert!(!enriched.chunks.is_empty());
        assert_eq!(enriched.elapsed_ms, 1);
    }

    #[test]
    fn inspect_does_not_redact_metadata() {
        let html = b"<!doctype html><html><head><title>Keep inspect@example.com</title></head><body><p>Hello</p></body></html>";
        let info = inspect_bytes(html, None).unwrap();
        assert_eq!(
            info.metadata.title.as_deref(),
            Some("Keep inspect@example.com")
        );
    }
}
