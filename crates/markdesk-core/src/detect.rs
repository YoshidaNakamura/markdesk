use crate::types::Format;
use std::path::Path;
use std::str::FromStr;

/// Detect the document format using magic bytes combined with optional file path extension.
pub fn detect_format(path: Option<&Path>, bytes: &[u8]) -> Format {
    let magic = detect_from_magic(bytes);
    if magic.is_supported() {
        return magic;
    }

    if let Some(p) = path {
        let ext_fmt = detect_from_extension(p);
        if ext_fmt.is_supported() {
            return ext_fmt;
        }
    }

    Format::Unknown
}

/// Detect format purely from file extension.
pub fn detect_from_extension(path: &Path) -> Format {
    path.extension()
        .and_then(|e| e.to_str())
        .and_then(|ext| Format::from_str(ext).ok())
        .unwrap_or(Format::Unknown)
}

/// Detect format purely from leading magic bytes (skeleton — ZIP container sniffing
/// for DOCX/XLSX/PPTX/ODT/EPUB is implemented by `core-parsers`).
pub fn detect_from_magic(bytes: &[u8]) -> Format {
    if bytes.starts_with(b"%PDF-") {
        return Format::Pdf;
    }

    // Legacy OLE2 Compound File Binary Format (.xls)
    if bytes.len() >= 8 && bytes[..8] == [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1] {
        return Format::Xls;
    }

    // HTML sniff on trimmed UTF-8 prefix
    let prefix_len = bytes.len().min(512);
    if let Ok(head) = std::str::from_utf8(&bytes[..prefix_len]) {
        let trimmed = head.trim_start().to_ascii_lowercase();
        if trimmed.starts_with("<!doctype html")
            || trimmed.starts_with("<html")
            || trimmed.starts_with("<head")
            || trimmed.starts_with("<body")
        {
            return Format::Html;
        }
    }

    Format::Unknown
}
