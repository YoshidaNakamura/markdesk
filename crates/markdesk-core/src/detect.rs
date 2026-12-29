use crate::types::Format;
use std::io::{Cursor, Read};
use std::path::Path;
use std::str::FromStr;

/// Detect the document format using magic bytes (including ZIP container inspection)
/// combined with optional file path extension fallback.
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

/// Detect format purely from leading magic bytes and ZIP inner structure.
pub fn detect_from_magic(bytes: &[u8]) -> Format {
    if bytes.is_empty() {
        return Format::Unknown;
    }

    // PDF magic (%PDF- within first 1024 bytes per PDF spec)
    let pdf_scan_len = bytes.len().min(1024);
    if bytes[..pdf_scan_len].windows(5).any(|w| w == b"%PDF-") {
        return Format::Pdf;
    }

    // Legacy OLE2 Compound File Binary Format (.xls)
    if bytes.len() >= 8 && bytes[..8] == [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1] {
        return Format::Xls;
    }

    // ZIP container: inspect internal entries for OOXML / ODF / EPUB
    if bytes.len() >= 4
        && (bytes.starts_with(b"PK\x03\x04")
            || bytes.starts_with(b"PK\x05\x06")
            || bytes.starts_with(b"PK\x07\x08"))
    {
        if let Some(zip_fmt) = detect_zip_container(bytes) {
            return zip_fmt;
        }
    }

    // HTML sniff on UTF-8 prefix (skipping optional UTF-8 BOM)
    let stripped = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let prefix_len = stripped.len().min(1024);
    if let Ok(head) = std::str::from_utf8(&stripped[..prefix_len]) {
        let trimmed = head.trim_start().to_ascii_lowercase();
        if trimmed.starts_with("<!doctype html")
            || trimmed.starts_with("<html")
            || trimmed.starts_with("<head")
            || trimmed.starts_with("<body")
            || (trimmed.starts_with("<?xml") && trimmed.contains("<html"))
        {
            return Format::Html;
        }
    }

    Format::Unknown
}

fn detect_zip_container(bytes: &[u8]) -> Option<Format> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;

    // 1. Check `mimetype` entry (standard for EPUB, ODT, ODS)
    if let Ok(mut mime_file) = archive.by_name("mimetype") {
        let mut mime = String::new();
        if mime_file
            .by_ref()
            .take(256)
            .read_to_string(&mut mime)
            .is_ok()
        {
            let trimmed = mime.trim();
            match trimmed {
                "application/epub+zip" => return Some(Format::Epub),
                "application/vnd.oasis.opendocument.text" => return Some(Format::Odt),
                "application/vnd.oasis.opendocument.spreadsheet" => return Some(Format::Ods),
                _ => {}
            }
        }
    }

    // 2. Scan entry names for OOXML / EPUB / ODF markers
    let mut has_word = false;
    let mut has_xl = false;
    let mut has_xlsb = false;
    let mut has_ppt = false;
    let mut has_container_xml = false;
    let mut has_content_xml = false;

    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index_raw(i) {
            let Ok(name_cow) = entry.name() else {
                continue;
            };
            let name = name_cow.as_ref();
            match name {
                "word/document.xml" => return Some(Format::Docx),
                "xl/workbook.bin" => has_xlsb = true,
                "xl/workbook.xml" => has_xl = true,
                "ppt/presentation.xml" => return Some(Format::Pptx),
                "META-INF/container.xml" => has_container_xml = true,
                "content.xml" => has_content_xml = true,
                _ => {
                    if name.starts_with("word/") {
                        has_word = true;
                    } else if name.starts_with("xl/") {
                        has_xl = true;
                    } else if name.starts_with("ppt/") {
                        has_ppt = true;
                    }
                }
            }
        }
    }

    if has_xlsb {
        return Some(Format::Xlsb);
    }
    if has_word {
        return Some(Format::Docx);
    }
    if has_xl {
        return Some(Format::Xlsx);
    }
    if has_ppt {
        return Some(Format::Pptx);
    }
    if has_container_xml {
        return Some(Format::Epub);
    }
    if has_content_xml {
        // Distinguish ODT vs ODS via content.xml root tag if mimetype was absent
        if let Ok(mut content) = archive.by_name("content.xml") {
            let mut head = String::new();
            let _ = content.by_ref().take(2048).read_to_string(&mut head);
            if head.contains("office:spreadsheet") {
                return Some(Format::Ods);
            }
        }
        return Some(Format::Odt);
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            for (name, data) in entries {
                writer.start_file(*name, opts).unwrap();
                writer.write_all(data).unwrap();
            }
            writer.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn detects_pdf_and_ole2_xls() {
        assert_eq!(detect_format(None, b"%PDF-1.7\nbody"), Format::Pdf);
        let ole2 = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0x00, 0x00];
        assert_eq!(detect_format(None, &ole2), Format::Xls);
    }

    #[test]
    fn detects_zip_office_and_ebook_containers_without_extension() {
        let docx = make_zip(&[("word/document.xml", b"<w:document/>")]);
        assert_eq!(detect_format(None, &docx), Format::Docx);

        let xlsx = make_zip(&[("xl/workbook.xml", b"<workbook/>")]);
        assert_eq!(detect_format(None, &xlsx), Format::Xlsx);

        let xlsb = make_zip(&[("xl/workbook.bin", b"\x00\x01")]);
        assert_eq!(detect_format(None, &xlsb), Format::Xlsb);

        let pptx = make_zip(&[("ppt/presentation.xml", b"<p:presentation/>")]);
        assert_eq!(detect_format(None, &pptx), Format::Pptx);

        let odt = make_zip(&[
            ("mimetype", b"application/vnd.oasis.opendocument.text"),
            ("content.xml", b"<office:document-content/>"),
        ]);
        assert_eq!(detect_format(None, &odt), Format::Odt);

        let ods = make_zip(&[
            (
                "mimetype",
                b"application/vnd.oasis.opendocument.spreadsheet",
            ),
            ("content.xml", b"<office:document-content/>"),
        ]);
        assert_eq!(detect_format(None, &ods), Format::Ods);

        let epub = make_zip(&[
            ("mimetype", b"application/epub+zip"),
            ("META-INF/container.xml", b"<container/>"),
        ]);
        assert_eq!(detect_format(None, &epub), Format::Epub);
    }

    #[test]
    fn detects_html_and_extension_fallback() {
        assert_eq!(
            detect_format(None, b"\xEF\xBB\xBF<!DOCTYPE html><html></html>"),
            Format::Html
        );
        assert_eq!(
            detect_format(Some(Path::new("data.csv")), b"a,b\n1,2\n"),
            Format::Csv
        );
        assert_eq!(
            detect_format(Some(Path::new("data.tsv")), b"a\tb\n1\t2\n"),
            Format::Tsv
        );
        // Truncated ZIP falls back to extension so parser reports clean error
        assert_eq!(
            detect_format(Some(Path::new("broken.docx")), b"PK\x03\x04truncated"),
            Format::Docx
        );
    }
}
