use crate::error::{MarkDeskError, Result};
use crate::formats::{
    format_inline_styled, read_zip_entry_string, render_markdown_table, resolve_xml_general_ref,
    xml_attr, xml_local_name,
};
use crate::types::{ConvertOptions, DocumentMetadata, ParsedDocument};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::HashMap;
use std::io::Cursor;

/// Parse an OpenDocument Text file (`.odt`) into Markdown.
pub fn parse(bytes: &[u8], options: &ConvertOptions) -> Result<ParsedDocument> {
    if bytes.is_empty() {
        return Err(MarkDeskError::parse("odt", "Empty ODT input"));
    }

    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| MarkDeskError::InvalidArchive(format!("Invalid ODT archive: {e}")))?;

    let mut metadata = DocumentMetadata::default();
    if let Some(meta_xml) = read_zip_entry_string(&mut archive, "meta.xml") {
        parse_odf_meta(&meta_xml, &mut metadata);
    }

    let mut styles = HashMap::new();
    if let Some(styles_xml) = read_zip_entry_string(&mut archive, "styles.xml") {
        parse_odf_styles(&styles_xml, &mut styles);
    }

    let content_xml = read_zip_entry_string(&mut archive, "content.xml")
        .ok_or_else(|| MarkDeskError::parse("odt", "Missing content.xml inside ODT archive"))?;

    parse_odf_styles(&content_xml, &mut styles);
    let markdown = parse_content_xml(&content_xml, &styles, options.preserve_tables)?;

    Ok(ParsedDocument {
        markdown,
        metadata,
        warnings: Vec::new(),
    })
}

#[derive(Debug, Default, Clone, Copy)]
struct OdfStyle {
    bold: bool,
    italic: bool,
    code: bool,
}

fn parse_odf_meta(xml: &str, metadata: &mut DocumentMetadata) {
    let mut reader = Reader::from_str(xml);
    let mut cur_tag: Option<String> = None;
    let mut buf = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                cur_tag = Some(xml_local_name(e.name().as_ref()).to_string());
                buf.clear();
            }
            Ok(Event::Text(t)) if cur_tag.is_some() => {
                buf.push_str(t.as_ref());
            }
            Ok(Event::GeneralRef(g)) if cur_tag.is_some() => {
                buf.push_str(&resolve_xml_general_ref(g.as_ref()));
            }
            Ok(Event::End(_)) => {
                if let Some(tag) = cur_tag.take() {
                    let val = buf.trim();
                    if !val.is_empty() {
                        match tag.as_str() {
                            "title" if metadata.title.is_none() => {
                                metadata.title = Some(val.to_string());
                            }
                            "creator" | "initial-creator" if metadata.author.is_none() => {
                                metadata.author = Some(val.to_string());
                            }
                            "subject" if metadata.subject.is_none() => {
                                metadata.subject = Some(val.to_string());
                            }
                            "language" if metadata.language.is_none() => {
                                metadata.language = Some(val.to_string());
                            }
                            "creation-date" if metadata.created.is_none() => {
                                metadata.created = Some(val.to_string());
                            }
                            "date" if metadata.modified.is_none() => {
                                metadata.modified = Some(val.to_string());
                            }
                            _ => {}
                        }
                    }
                }
                buf.clear();
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
}

fn parse_odf_styles(xml: &str, styles: &mut HashMap<String, OdfStyle>) {
    let mut reader = Reader::from_str(xml);
    let mut cur_name: Option<String> = None;
    let mut cur_style = OdfStyle::default();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let qname = e.name();
                let local = xml_local_name(qname.as_ref());
                if local == "style" {
                    cur_name = xml_attr(&e, "name");
                    cur_style = OdfStyle::default();
                } else if local == "text-properties" && cur_name.is_some() {
                    apply_text_props(&e, &mut cur_style);
                }
            }
            Ok(Event::Empty(e)) => {
                let qname = e.name();
                let local = xml_local_name(qname.as_ref());
                if local == "text-properties" && cur_name.is_some() {
                    apply_text_props(&e, &mut cur_style);
                }
            }
            Ok(Event::End(e)) => {
                if xml_local_name(e.name().as_ref()) == "style" {
                    if let Some(name) = cur_name.take() {
                        if cur_style.bold || cur_style.italic || cur_style.code {
                            styles.insert(name, cur_style);
                        }
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
}

fn apply_text_props(e: &quick_xml::events::BytesStart<'_>, style: &mut OdfStyle) {
    if let Some(weight) = xml_attr(e, "font-weight") {
        if weight.eq_ignore_ascii_case("bold") || weight.parse::<u32>().is_ok_and(|w| w >= 600) {
            style.bold = true;
        }
    }
    if let Some(fs) = xml_attr(e, "font-style") {
        if fs.eq_ignore_ascii_case("italic") || fs.eq_ignore_ascii_case("oblique") {
            style.italic = true;
        }
    }
    if let Some(font) = xml_attr(e, "font-name").or_else(|| xml_attr(e, "font-family")) {
        let lower = font.to_ascii_lowercase();
        if lower.contains("mono") || lower.contains("courier") || lower.contains("consolas") {
            style.code = true;
        }
    }
}

fn parse_content_xml(
    xml: &str,
    styles: &HashMap<String, OdfStyle>,
    preserve_tables: bool,
) -> Result<String> {
    let mut reader = Reader::from_str(xml);
    let mut in_text_body = false;

    let mut blocks: Vec<String> = Vec::new();
    let mut list_depth = 0usize;
    let mut prev_was_list = false;

    let mut table_depth = 0usize;
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut cur_cell_paras: Vec<String> = Vec::new();

    let mut in_para = false;
    let mut heading_level: Option<usize> = None;
    let mut para_buf = String::new();

    let mut span_stack: Vec<OdfStyle> = Vec::new();
    let mut span_text = String::new();
    let mut link_href: Option<String> = None;
    let mut link_buf = String::new();

    let active_style = |stack: &[OdfStyle]| -> OdfStyle {
        let mut combined = OdfStyle::default();
        for s in stack {
            combined.bold |= s.bold;
            combined.italic |= s.italic;
            combined.code |= s.code;
        }
        combined
    };

    let flush_span = |span_text: &mut String,
                      style: OdfStyle,
                      link_href: &Option<String>,
                      link_buf: &mut String,
                      para_buf: &mut String| {
        if span_text.is_empty() {
            return;
        }
        let formatted = format_inline_styled(span_text, style.bold, style.italic, style.code);
        span_text.clear();
        if link_href.is_some() {
            link_buf.push_str(&formatted);
        } else {
            para_buf.push_str(&formatted);
        }
    };

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let qname = e.name();
                let local = xml_local_name(qname.as_ref());
                if local == "text" && !in_text_body {
                    in_text_body = true;
                    continue;
                }
                if !in_text_body {
                    continue;
                }

                match local {
                    "list" => list_depth += 1,
                    "table" => {
                        table_depth += 1;
                        if table_depth == 1 {
                            table_rows.clear();
                            prev_was_list = false;
                        }
                    }
                    "table-row" if table_depth == 1 => cur_row.clear(),
                    "table-cell" if table_depth == 1 => cur_cell_paras.clear(),
                    "h" => {
                        in_para = true;
                        heading_level = xml_attr(&e, "outline-level")
                            .and_then(|v| v.parse::<usize>().ok())
                            .map(|n| n.clamp(1, 6))
                            .or(Some(1));
                        para_buf.clear();
                        span_stack.clear();
                        span_text.clear();
                    }
                    "p" => {
                        in_para = true;
                        heading_level = None;
                        para_buf.clear();
                        span_stack.clear();
                        span_text.clear();
                    }
                    "span" if in_para => {
                        let cur = active_style(&span_stack);
                        flush_span(
                            &mut span_text,
                            cur,
                            &link_href,
                            &mut link_buf,
                            &mut para_buf,
                        );
                        let style = xml_attr(&e, "style-name")
                            .and_then(|n| styles.get(&n).copied())
                            .unwrap_or_default();
                        span_stack.push(style);
                    }
                    "a" if in_para => {
                        let cur = active_style(&span_stack);
                        flush_span(
                            &mut span_text,
                            cur,
                            &link_href,
                            &mut link_buf,
                            &mut para_buf,
                        );
                        link_href = xml_attr(&e, "href");
                        link_buf.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) if in_text_body && in_para => {
                match xml_local_name(e.name().as_ref()) {
                    "s" => {
                        let count = xml_attr(&e, "c")
                            .and_then(|v| v.parse::<usize>().ok())
                            .unwrap_or(1);
                        for _ in 0..count {
                            span_text.push(' ');
                        }
                    }
                    "tab" => span_text.push('\t'),
                    "line-break" => span_text.push('\n'),
                    _ => {}
                }
            }
            Ok(Event::Text(t)) if in_text_body && in_para => {
                span_text.push_str(t.as_ref());
            }
            Ok(Event::GeneralRef(g)) if in_text_body && in_para => {
                span_text.push_str(&resolve_xml_general_ref(g.as_ref()));
            }
            Ok(Event::End(e)) => {
                let qname = e.name();
                let local = xml_local_name(qname.as_ref());
                if local == "text" && in_text_body {
                    in_text_body = false;
                    continue;
                }
                if !in_text_body {
                    continue;
                }

                match local {
                    "span" if in_para => {
                        let cur = active_style(&span_stack);
                        flush_span(
                            &mut span_text,
                            cur,
                            &link_href,
                            &mut link_buf,
                            &mut para_buf,
                        );
                        span_stack.pop();
                    }
                    "a" if in_para => {
                        let cur = active_style(&span_stack);
                        flush_span(
                            &mut span_text,
                            cur,
                            &link_href,
                            &mut link_buf,
                            &mut para_buf,
                        );
                        let href = link_href.take();
                        let label = link_buf.trim().to_string();
                        link_buf.clear();
                        if !label.is_empty() {
                            match href {
                                Some(h) if !h.trim().is_empty() => {
                                    para_buf.push_str(&format!("[{label}]({h})"));
                                }
                                _ => para_buf.push_str(&label),
                            }
                        }
                    }
                    "h" | "p" if in_para => {
                        let cur = active_style(&span_stack);
                        flush_span(
                            &mut span_text,
                            cur,
                            &link_href,
                            &mut link_buf,
                            &mut para_buf,
                        );
                        in_para = false;
                        let text = para_buf.trim().to_string();
                        para_buf.clear();
                        let lvl = heading_level.take();
                        if text.is_empty() {
                            continue;
                        }
                        if table_depth > 0 {
                            cur_cell_paras.push(text);
                        } else if let Some(h) = lvl {
                            prev_was_list = false;
                            blocks.push(format!("{} {text}", "#".repeat(h)));
                        } else if list_depth > 0 {
                            let indent = "  ".repeat(list_depth.saturating_sub(1));
                            let line = format!("{indent}- {text}");
                            if prev_was_list {
                                if let Some(last) = blocks.last_mut() {
                                    last.push('\n');
                                    last.push_str(&line);
                                }
                            } else {
                                blocks.push(line);
                            }
                            prev_was_list = true;
                        } else {
                            prev_was_list = false;
                            blocks.push(text);
                        }
                    }
                    "list" => {
                        list_depth = list_depth.saturating_sub(1);
                        if list_depth == 0 {
                            prev_was_list = false;
                        }
                    }
                    "table-cell" if table_depth == 1 => {
                        cur_row.push(cur_cell_paras.join(" "));
                        cur_cell_paras.clear();
                    }
                    "table-row" if table_depth == 1 => {
                        if !cur_row.is_empty() {
                            table_rows.push(std::mem::take(&mut cur_row));
                        }
                    }
                    "table" => {
                        if table_depth == 1 && !table_rows.is_empty() {
                            if preserve_tables {
                                blocks.push(
                                    render_markdown_table(&table_rows).trim_end().to_string(),
                                );
                            } else {
                                let plain = table_rows
                                    .iter()
                                    .map(|r| r.join("\t"))
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                blocks.push(plain);
                            }
                            table_rows.clear();
                        }
                        table_depth = table_depth.saturating_sub(1);
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(MarkDeskError::parse(
                    "odt",
                    format!("Malformed XML in content.xml: {e}"),
                ));
            }
            _ => {}
        }
    }

    Ok(blocks.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn build_minimal_odt() -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();

            zw.start_file("mimetype", opts).unwrap();
            zw.write_all(b"application/vnd.oasis.opendocument.text")
                .unwrap();

            zw.start_file("meta.xml", opts).unwrap();
            zw.write_all(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-meta xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:dc="http://purl.org/dc/elements/1.1/">
  <office:meta><dc:title>Tài liệu ODT</dc:title><dc:creator>Lan</dc:creator></office:meta>
</office:document-meta>"#
                    .as_bytes(),
            )
            .unwrap();

            zw.start_file("content.xml", opts).unwrap();
            zw.write_all(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content
  xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"
  xmlns:xlink="http://www.w3.org/1999/xlink">
  <office:automatic-styles>
    <style:style style:name="T1" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style>
  </office:automatic-styles>
  <office:body><office:text>
    <text:h text:outline-level="1">Mở đầu</text:h>
    <text:p>Xin chào <text:span text:style-name="T1">MarkDesk</text:span> tại <text:a xlink:href="https://example.org">trang chủ</text:a>.</text:p>
    <text:list><text:list-item><text:p>Mục A</text:p></text:list-item></text:list>
    <table:table>
      <table:table-row><table:table-cell><text:p>K1</text:p></table:table-cell><table:table-cell><text:p>V1</text:p></table:table-cell></table:table-row>
      <table:table-row><table:table-cell><text:p>K2</text:p></table:table-cell><table:table-cell><text:p>V2</text:p></table:table-cell></table:table-row>
    </table:table>
  </office:text></office:body>
</office:document-content>"#
                    .as_bytes(),
            )
            .unwrap();

            zw.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn parses_odt_metadata_headings_styles_lists_and_tables() {
        let bytes = build_minimal_odt();
        let parsed = parse(&bytes, &ConvertOptions::default()).unwrap();
        assert_eq!(parsed.metadata.title.as_deref(), Some("Tài liệu ODT"));
        assert_eq!(parsed.metadata.author.as_deref(), Some("Lan"));
        assert!(parsed.markdown.contains("# Mở đầu"));
        assert!(parsed.markdown.contains("**MarkDesk**"));
        assert!(parsed.markdown.contains("[trang chủ](https://example.org)"));
        assert!(parsed.markdown.contains("- Mục A"));
        assert!(parsed.markdown.contains("| K1 | V1 |"));
    }
}
