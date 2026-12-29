pub mod csv_tsv;
pub mod docx;
pub mod epub;
pub mod html;
pub mod odt;
pub mod pdf;
pub mod pptx;
pub mod xlsx;

use crate::error::{MarkDeskError, Result};
use crate::types::{ConvertOptions, DocumentMetadata, Format, ParsedDocument};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::HashMap;
use std::io::{Cursor, Read};

/// Dispatch parsing to the appropriate format module.
pub fn parse_by_format(
    format: Format,
    bytes: &[u8],
    options: &ConvertOptions,
) -> Result<ParsedDocument> {
    match format {
        Format::Pdf => pdf::parse(bytes, options),
        Format::Docx => docx::parse(bytes, options),
        Format::Xlsx | Format::Xls | Format::Xlsb | Format::Ods => {
            xlsx::parse(bytes, format, options)
        }
        Format::Pptx => pptx::parse(bytes, options),
        Format::Odt => odt::parse(bytes, options),
        Format::Epub => epub::parse(bytes, options),
        Format::Html => html::parse(bytes, options),
        Format::Csv => csv_tsv::parse(bytes, b',', options),
        Format::Tsv => csv_tsv::parse(bytes, b'\t', options),
        Format::Unknown => Err(MarkDeskError::UnsupportedFormat("unknown".to_string())),
    }
}

/// Decode arbitrary bytes into UTF-8 `String` using BOM, explicit charset hint, UTF-8,
/// or Windows-1252 fallback via `encoding_rs`.
pub(crate) fn decode_text_with_charset(bytes: &[u8], charset_hint: Option<&str>) -> String {
    if let Some((enc, bom_len)) = encoding_rs::Encoding::for_bom(bytes) {
        let (cow, _, _) = enc.decode(&bytes[bom_len..]);
        return cow.into_owned();
    }

    if let Some(hint) = charset_hint {
        if let Some(enc) = encoding_rs::Encoding::for_label(hint.trim().as_bytes()) {
            let (cow, _, _) = enc.decode(bytes);
            return cow.into_owned();
        }
    }

    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_owned();
    }

    let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
    cow.into_owned()
}

/// Decode bytes as UTF-8 with BOM and Windows-1252 fallback.
pub(crate) fn decode_text(bytes: &[u8]) -> String {
    decode_text_with_charset(bytes, None)
}

/// Escape text for safe placement inside a GFM Markdown table cell.
pub(crate) fn escape_md_table_cell(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = false;
    for ch in raw.trim().chars() {
        match ch {
            '|' => {
                out.push_str("\\|");
                prev_space = false;
            }
            '\r' | '\n' | '\t' => {
                if !prev_space && !out.is_empty() {
                    out.push(' ');
                    prev_space = true;
                }
            }
            ' ' => {
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
            }
            _ => {
                out.push(ch);
                prev_space = false;
            }
        }
    }
    out.trim_end().to_string()
}

/// Render a slice of string rows as a GFM Markdown table.
pub(crate) fn render_markdown_table(rows: &[Vec<String>]) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    if cols == 0 {
        return String::new();
    }

    let mut out = String::new();
    let format_row = |row: &[String], buf: &mut String| {
        buf.push('|');
        for i in 0..cols {
            let cell = row.get(i).map(String::as_str).unwrap_or("");
            let escaped = escape_md_table_cell(cell);
            buf.push(' ');
            buf.push_str(&escaped);
            buf.push_str(" |");
        }
        buf.push('\n');
    };

    format_row(&rows[0], &mut out);
    out.push('|');
    for _ in 0..cols {
        out.push_str(" --- |");
    }
    out.push('\n');

    for row in &rows[1..] {
        format_row(row, &mut out);
    }

    out
}

/// Strip XML namespace prefix (e.g., `"w:p"` -> `"p"`).
pub(crate) fn xml_local_name(name: &str) -> &str {
    match name.rsplit_once(':') {
        Some((_, local)) => local,
        None => name,
    }
}

/// Safely read a named ZIP archive entry into a decoded `String`.
pub(crate) fn read_zip_entry_string(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    name: &str,
) -> Option<String> {
    let bytes = read_zip_entry_bytes(archive, name)?;
    Some(decode_text(&bytes))
}

/// Safely read a named ZIP archive entry into raw bytes (handles leading `/` normalization).
pub(crate) fn read_zip_entry_bytes(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    name: &str,
) -> Option<Vec<u8>> {
    let normalized = name.trim_start_matches('/');
    if let Ok(mut entry) = archive.by_name(normalized) {
        let mut buf = Vec::new();
        if entry.read_to_end(&mut buf).is_ok() {
            return Some(buf);
        }
    }
    // Case-insensitive fallback for malformed generators
    let lower = normalized.to_ascii_lowercase();
    for i in 0..archive.len() {
        let matched = archive
            .by_index_raw(i)
            .ok()
            .and_then(|e| e.name().ok().map(|n| n.into_owned()))
            .map(|n| n.trim_start_matches('/').to_ascii_lowercase() == lower)
            .unwrap_or(false);
        if matched {
            if let Ok(mut entry) = archive.by_index(i) {
                let mut buf = Vec::new();
                if entry.read_to_end(&mut buf).is_ok() {
                    return Some(buf);
                }
            }
        }
    }
    None
}

/// Parsed relationship entry from OOXML `*.rels`.
#[derive(Debug, Clone)]
pub(crate) struct OoxmlRel {
    pub target: String,
    pub rel_type: String,
    #[allow(dead_code)]
    pub target_mode: Option<String>,
}

/// Parse an OOXML `.rels` XML file into a map of `Id -> OoxmlRel`.
pub(crate) fn parse_ooxml_rels(xml: &str) -> HashMap<String, OoxmlRel> {
    let mut map = HashMap::new();
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e))
                if xml_local_name(e.name().as_ref()) == "Relationship" =>
            {
                let mut id = None;
                let mut target = None;
                let mut rel_type = String::new();
                let mut target_mode = None;
                for attr in e.attributes().flatten() {
                    let key = xml_local_name(attr.key.as_ref());
                    let val = attr
                        .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                        .unwrap_or_default()
                        .into_owned();
                    match key {
                        "Id" => id = Some(val),
                        "Target" => target = Some(val),
                        "Type" => rel_type = val,
                        "TargetMode" => target_mode = Some(val),
                        _ => {}
                    }
                }
                if let (Some(id), Some(target)) = (id, target) {
                    map.insert(
                        id,
                        OoxmlRel {
                            target,
                            rel_type,
                            target_mode,
                        },
                    );
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    map
}

/// Resolve an XML `Event::GeneralRef` entity (`&amp;`, `&#x2014;`, `&#8212;`, etc.) into text.
pub(crate) fn resolve_xml_general_ref(entity: &str) -> String {
    match entity {
        "amp" => "&".to_string(),
        "lt" => "<".to_string(),
        "gt" => ">".to_string(),
        "quot" => "\"".to_string(),
        "apos" => "'".to_string(),
        "nbsp" => "\u{00A0}".to_string(),
        "mdash" => "—".to_string(),
        "ndash" => "–".to_string(),
        _ => {
            if let Some(hex) = entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
            {
                if let Ok(code) = u32::from_str_radix(hex, 16) {
                    if let Some(ch) = char::from_u32(code) {
                        return ch.to_string();
                    }
                }
            } else if let Some(dec) = entity.strip_prefix('#') {
                if let Ok(code) = dec.parse::<u32>() {
                    if let Some(ch) = char::from_u32(code) {
                        return ch.to_string();
                    }
                }
            }
            format!("&{entity};")
        }
    }
}

/// Extract an attribute value by local name from a `quick_xml::events::BytesStart`.
pub(crate) fn xml_attr(e: &quick_xml::events::BytesStart<'_>, local_name: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        if xml_local_name(attr.key.as_ref()) == local_name {
            if let Ok(v) = attr.normalized_value(quick_xml::XmlVersion::Implicit1_0) {
                return Some(v.into_owned());
            }
        }
    }
    None
}

/// Parse `docProps/core.xml` metadata (shared by DOCX, XLSX, PPTX).
pub(crate) fn parse_ooxml_core_metadata(xml: &str, metadata: &mut DocumentMetadata) {
    let mut reader = Reader::from_str(xml);
    let mut current_tag: Option<String> = None;
    let mut text_buf = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                current_tag = Some(xml_local_name(e.name().as_ref()).to_string());
                text_buf.clear();
            }
            Ok(Event::Text(t)) => {
                if current_tag.is_some() {
                    text_buf.push_str(t.as_ref());
                }
            }
            Ok(Event::GeneralRef(g)) => {
                if current_tag.is_some() {
                    text_buf.push_str(&resolve_xml_general_ref(g.as_ref()));
                }
            }
            Ok(Event::End(_)) => {
                if let Some(tag) = current_tag.take() {
                    let trimmed = text_buf.trim();
                    if !trimmed.is_empty() {
                        match tag.as_str() {
                            "title" if metadata.title.is_none() => {
                                metadata.title = Some(trimmed.to_string());
                            }
                            "creator" if metadata.author.is_none() => {
                                metadata.author = Some(trimmed.to_string());
                            }
                            "subject" if metadata.subject.is_none() => {
                                metadata.subject = Some(trimmed.to_string());
                            }
                            "language" if metadata.language.is_none() => {
                                metadata.language = Some(trimmed.to_string());
                            }
                            "created" if metadata.created.is_none() => {
                                metadata.created = Some(trimmed.to_string());
                            }
                            "modified" if metadata.modified.is_none() => {
                                metadata.modified = Some(trimmed.to_string());
                            }
                            _ => {}
                        }
                    }
                }
                text_buf.clear();
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
}

/// Resolve a relative path against a base directory inside a ZIP archive (e.g. `ppt/slides/` + `../notesSlides/notesSlide1.xml`).
pub(crate) fn resolve_zip_relative_path(base_dir: &str, target: &str) -> String {
    if let Some(stripped) = target.strip_prefix('/') {
        return stripped.to_string();
    }
    let mut parts: Vec<&str> = base_dir.split('/').filter(|s| !s.is_empty()).collect();
    for seg in target.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

/// Format inline styled text (`bold`, `italic`, `code`) moving leading/trailing whitespace outside markers.
pub(crate) fn format_inline_styled(text: &str, bold: bool, italic: bool, code: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    if text.trim().is_empty() {
        return text.to_string();
    }

    let leading_len = text.len() - text.trim_start().len();
    let trailing_start = text.trim_end().len();
    let leading = &text[..leading_len];
    let core = &text[leading_len..trailing_start];
    let trailing = &text[trailing_start..];

    let styled = if code {
        if core.contains('`') {
            format!("`` {core} ``")
        } else {
            format!("`{core}`")
        }
    } else if bold && italic {
        format!("***{core}***")
    } else if bold {
        format!("**{core}**")
    } else if italic {
        format!("*{core}*")
    } else {
        core.to_string()
    };

    format!("{leading}{styled}{trailing}")
}
