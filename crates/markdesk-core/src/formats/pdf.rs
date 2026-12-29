use crate::error::{MarkDeskError, Result};
use crate::types::{ConvertOptions, DocumentMetadata, ParsedDocument};
use pdf_oxide::converters::ConversionOptions;
use pdf_oxide::PdfDocument;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Parse a PDF document into Markdown using `pdf_oxide` with panic isolation.
pub fn parse(bytes: &[u8], options: &ConvertOptions) -> Result<ParsedDocument> {
    if bytes.is_empty() {
        return Err(MarkDeskError::parse("pdf", "Empty PDF input"));
    }

    let preserve_tables = options.preserve_tables;
    let owned = bytes.to_vec();

    let guarded = catch_unwind(AssertUnwindSafe(move || {
        parse_inner(owned, preserve_tables)
    }));

    match guarded {
        Ok(res) => res,
        Err(panic_payload) => {
            let msg = if let Some(s) = panic_payload.downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = panic_payload.downcast_ref::<String>() {
                s.clone()
            } else {
                "Unexpected internal panic while parsing PDF".to_string()
            };
            Err(MarkDeskError::parse("pdf", msg))
        }
    }
}

fn parse_inner(bytes: Vec<u8>, preserve_tables: bool) -> Result<ParsedDocument> {
    let doc = PdfDocument::from_bytes(bytes)
        .map_err(|e| MarkDeskError::parse("pdf", format!("Failed to open PDF: {e}")))?;

    let mut metadata = DocumentMetadata::default();
    let mut warnings = Vec::new();

    let page_count = match doc.page_count() {
        Ok(count) => {
            metadata.page_count = Some(count);
            count
        }
        Err(e) => {
            return Err(MarkDeskError::parse(
                "pdf",
                format!("Failed to read PDF page count: {e}"),
            ));
        }
    };

    if let Ok(info) = doc.effective_metadata().or_else(|_| doc.document_info()) {
        metadata.title = info.title.filter(|s| !s.trim().is_empty());
        metadata.author = info.author.filter(|s| !s.trim().is_empty());
        metadata.subject = info.subject.filter(|s| !s.trim().is_empty());
        metadata.created = info.creation_date.filter(|s| !s.trim().is_empty());
        metadata.modified = info.mod_date.filter(|s| !s.trim().is_empty());
        if let Some(creator) = info.creator.filter(|s| !s.trim().is_empty()) {
            metadata.extra.insert("creator".to_string(), creator);
        }
        if let Some(producer) = info.producer.filter(|s| !s.trim().is_empty()) {
            metadata.extra.insert("producer".to_string(), producer);
        }
        if let Some(keywords) = info.keywords.filter(|s| !s.trim().is_empty()) {
            metadata.extra.insert("keywords".to_string(), keywords);
        }
    }

    let conv_opts = ConversionOptions {
        detect_headings: true,
        extract_tables: preserve_tables,
        include_images: false,
        ..ConversionOptions::default()
    };

    let mut markdown = match doc.to_markdown_all(&conv_opts) {
        Ok(md) => md,
        Err(e) => {
            warnings.push(format!(
                "Full-document Markdown extraction failed ({e}); attempting per-page extraction"
            ));
            extract_pages_markdown(&doc, page_count, &conv_opts, &mut warnings)
        }
    };

    // Fallback to plain text extraction if Markdown conversion yielded empty output
    if markdown.trim().is_empty() && page_count > 0 {
        match doc.extract_all_text() {
            Ok(txt) if !txt.trim().is_empty() => {
                warnings.push("Fell back to plain text PDF extraction".to_string());
                markdown = txt;
            }
            Ok(_) => {
                // Also try per-page extract_text as a last resort
                let mut page_texts = Vec::new();
                for page_idx in 0..page_count {
                    if let Ok(t) = doc.extract_text(page_idx) {
                        if !t.trim().is_empty() {
                            page_texts.push(t);
                        }
                    }
                }
                if !page_texts.is_empty() {
                    warnings.push("Fell back to per-page plain text PDF extraction".to_string());
                    markdown = page_texts.join("\n\n");
                }
            }
            Err(e) => {
                warnings.push(format!("Plain text fallback failed: {e}"));
            }
        }
    }

    Ok(ParsedDocument {
        markdown,
        metadata,
        warnings,
    })
}

fn extract_pages_markdown(
    doc: &PdfDocument,
    page_count: usize,
    conv_opts: &ConversionOptions,
    warnings: &mut Vec<String>,
) -> String {
    let mut parts = Vec::new();
    for page_idx in 0..page_count {
        match doc.to_markdown(page_idx, conv_opts) {
            Ok(page_md) if !page_md.trim().is_empty() => parts.push(page_md),
            Ok(_) => {}
            Err(e) => warnings.push(format!("Page {} extraction failed: {e}", page_idx + 1)),
        }
    }
    parts.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_generated_pdf_to_markdown() {
        let mut pdf = pdf_oxide::api::Pdf::from_markdown(
            "# MarkDesk PDF Report\n\nThis is a pure-Rust PDF extraction test.\n",
        )
        .expect("generate pdf");
        let bytes = pdf.to_bytes().expect("pdf bytes");

        let parsed = parse(&bytes, &ConvertOptions::default()).expect("parse pdf");
        assert_eq!(parsed.metadata.page_count, Some(1));
        assert!(parsed.markdown.contains("MarkDesk PDF Report"));
        assert!(parsed.markdown.contains("pure-Rust PDF extraction test"));
    }

    #[test]
    fn handles_corrupted_and_empty_pdf_without_panic() {
        assert!(parse(b"", &ConvertOptions::default()).is_err());
        assert!(parse(
            b"%PDF-1.7\nnot a valid pdf stream",
            &ConvertOptions::default()
        )
        .is_err());
        assert!(parse(b"completely garbage bytes", &ConvertOptions::default()).is_err());
    }
}
