use crate::error::{MarkDeskError, Result};
use crate::formats::{
    format_inline_styled, parse_ooxml_core_metadata, parse_ooxml_rels, read_zip_entry_string,
    render_markdown_table, resolve_xml_general_ref, resolve_zip_relative_path, xml_attr,
    xml_local_name,
};
use crate::types::{ConvertOptions, DocumentMetadata, ParsedDocument};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::io::Cursor;

/// Parse an OOXML PowerPoint presentation (`.pptx`) into Markdown, preserving true slide order,
/// titles, bullet indentation, tables, and speaker notes.
pub fn parse(bytes: &[u8], options: &ConvertOptions) -> Result<ParsedDocument> {
    if bytes.is_empty() {
        return Err(MarkDeskError::parse("pptx", "Empty PPTX input"));
    }

    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| MarkDeskError::InvalidArchive(format!("Invalid PPTX archive: {e}")))?;

    let mut metadata = DocumentMetadata::default();
    let mut warnings = Vec::new();

    if let Some(core_xml) = read_zip_entry_string(&mut archive, "docProps/core.xml") {
        parse_ooxml_core_metadata(&core_xml, &mut metadata);
    }

    let slide_paths = resolve_slide_order(&mut archive);
    if slide_paths.is_empty() {
        return Err(MarkDeskError::parse(
            "pptx",
            "No slides found inside PPTX archive",
        ));
    }

    metadata.slide_count = Some(slide_paths.len());

    let mut rendered_slides = Vec::new();
    for (idx, slide_path) in slide_paths.iter().enumerate() {
        let slide_num = idx + 1;
        let Some(slide_xml) = read_zip_entry_string(&mut archive, slide_path) else {
            warnings.push(format!("Missing slide XML entry: {slide_path}"));
            continue;
        };

        let slide = parse_slide_xml(&slide_xml, options.preserve_tables);
        let mut section = String::new();
        if let Some(title) = &slide.title {
            section.push_str(&format!("## Slide {slide_num}: {title}"));
        } else {
            section.push_str(&format!("## Slide {slide_num}"));
        }

        for block in &slide.blocks {
            if !block.trim().is_empty() {
                section.push_str("\n\n");
                section.push_str(block.trim_end());
            }
        }

        if options.include_speaker_notes {
            if let Some(notes) = extract_speaker_notes(&mut archive, slide_path) {
                section.push_str("\n\n> **Speaker Notes:**\n");
                for line in notes.lines() {
                    if line.trim().is_empty() {
                        section.push_str(">\n");
                    } else {
                        section.push_str(&format!("> {line}\n"));
                    }
                }
                section = section.trim_end().to_string();
            }
        }

        rendered_slides.push(section);
    }

    Ok(ParsedDocument {
        markdown: rendered_slides.join("\n\n---\n\n"),
        metadata,
        warnings,
    })
}

fn resolve_slide_order(archive: &mut zip::ZipArchive<Cursor<&[u8]>>) -> Vec<String> {
    let mut ordered = Vec::new();

    if let (Some(pres_xml), Some(rels_xml)) = (
        read_zip_entry_string(archive, "ppt/presentation.xml"),
        read_zip_entry_string(archive, "ppt/_rels/presentation.xml.rels"),
    ) {
        let rels = parse_ooxml_rels(&rels_xml);
        let mut reader = Reader::from_str(&pres_xml);
        loop {
            match reader.read_event() {
                Ok(Event::Start(e)) | Ok(Event::Empty(e))
                    if xml_local_name(e.name().as_ref()) == "sldId" =>
                {
                    if let Some(rid) = xml_attr(&e, "id") {
                        if let Some(rel) = rels.get(&rid) {
                            let resolved = resolve_zip_relative_path("ppt", &rel.target);
                            if !ordered.contains(&resolved) {
                                ordered.push(resolved);
                            }
                        }
                    }
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
        }
    }

    if !ordered.is_empty() {
        return ordered;
    }

    let mut entries: Vec<(usize, String)> = Vec::new();
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index_raw(i) {
            let Ok(name_cow) = entry.name() else {
                continue;
            };
            let name = name_cow.into_owned();
            if let Some(rest) = name
                .strip_prefix("ppt/slides/slide")
                .and_then(|s| s.strip_suffix(".xml"))
            {
                if let Ok(num) = rest.parse::<usize>() {
                    entries.push((num, name));
                }
            }
        }
    }
    entries.sort_by_key(|(n, _)| *n);
    entries.into_iter().map(|(_, path)| path).collect()
}

fn extract_speaker_notes(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    slide_path: &str,
) -> Option<String> {
    let (dir, filename) = match slide_path.rsplit_once('/') {
        Some((d, f)) => (d, f),
        None => ("", slide_path),
    };
    let rels_path = if dir.is_empty() {
        format!("_rels/{filename}.rels")
    } else {
        format!("{dir}/_rels/{filename}.rels")
    };

    let rels_xml = read_zip_entry_string(archive, &rels_path)?;
    let rels = parse_ooxml_rels(&rels_xml);
    let notes_target = rels.values().find_map(|rel| {
        if rel.rel_type.ends_with("/notesSlide") || rel.target.contains("notesSlide") {
            Some(resolve_zip_relative_path(dir, &rel.target))
        } else {
            None
        }
    })?;

    let notes_xml = read_zip_entry_string(archive, &notes_target)?;
    let text = parse_notes_xml(&notes_xml);
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

fn parse_notes_xml(xml: &str) -> String {
    let mut reader = Reader::from_str(xml);
    let mut paragraphs = Vec::new();
    let mut in_sp = false;
    let mut skip_shape = false;
    let mut in_txbody = false;
    let mut in_p = false;
    let mut in_t = false;
    let mut cur_p = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match xml_local_name(e.name().as_ref()) {
                "sp" => {
                    in_sp = true;
                    skip_shape = false;
                }
                "ph" if in_sp => {
                    if let Some(t) = xml_attr(&e, "type") {
                        if matches!(t.as_str(), "sldImg" | "sldNum" | "hdr" | "ftr" | "dt") {
                            skip_shape = true;
                        }
                    }
                }
                "txBody" if in_sp && !skip_shape => in_txbody = true,
                "p" if in_txbody => {
                    in_p = true;
                    cur_p.clear();
                }
                "t" if in_p => in_t = true,
                _ => {}
            },
            Ok(Event::Empty(e)) => match xml_local_name(e.name().as_ref()) {
                "ph" if in_sp => {
                    if let Some(t) = xml_attr(&e, "type") {
                        if matches!(t.as_str(), "sldImg" | "sldNum" | "hdr" | "ftr" | "dt") {
                            skip_shape = true;
                        }
                    }
                }
                "br" if in_p => cur_p.push('\n'),
                _ => {}
            },
            Ok(Event::Text(t)) if in_t => {
                cur_p.push_str(t.as_ref());
            }
            Ok(Event::GeneralRef(g)) if in_t => {
                cur_p.push_str(&resolve_xml_general_ref(g.as_ref()));
            }
            Ok(Event::End(e)) => match xml_local_name(e.name().as_ref()) {
                "t" => in_t = false,
                "p" if in_p => {
                    in_p = false;
                    let trimmed = cur_p.trim();
                    if !trimmed.is_empty() {
                        paragraphs.push(trimmed.to_string());
                    }
                    cur_p.clear();
                }
                "txBody" => in_txbody = false,
                "sp" => {
                    in_sp = false;
                    skip_shape = false;
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    paragraphs.join("\n")
}

struct ParsedSlide {
    title: Option<String>,
    blocks: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlaceholderKind {
    None,
    Title,
    Subtitle,
    Body,
    Ignore,
}

fn parse_slide_xml(xml: &str, preserve_tables: bool) -> ParsedSlide {
    let mut reader = Reader::from_str(xml);
    let mut title: Option<String> = None;
    let mut blocks: Vec<String> = Vec::new();

    let mut in_sp = false;
    let mut ph_kind = PlaceholderKind::None;
    let mut in_txbody = false;
    let mut shape_lines: Vec<String> = Vec::new();

    let mut in_tbl = false;
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut cur_cell_lines: Vec<String> = Vec::new();

    let mut in_p = false;
    let mut in_ppr = false;
    let mut p_lvl = 0usize;
    let mut has_bu_char = false;
    let mut has_bu_auto = false;
    let mut has_bu_none = false;
    let mut cur_p = String::new();

    let mut in_r = false;
    let mut r_bold = false;
    let mut r_italic = false;
    let mut in_t = false;
    let mut cur_r = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let qname = e.name();
                let local = xml_local_name(qname.as_ref());
                match local {
                    "sp" if !in_tbl => {
                        in_sp = true;
                        ph_kind = PlaceholderKind::None;
                        shape_lines.clear();
                    }
                    "ph" if in_sp => {
                        ph_kind = classify_placeholder(xml_attr(&e, "type").as_deref());
                    }
                    "txBody" if in_sp && ph_kind != PlaceholderKind::Ignore => {
                        in_txbody = true;
                    }
                    "tbl" => {
                        in_tbl = true;
                        table_rows.clear();
                    }
                    "tr" if in_tbl => cur_row.clear(),
                    "tc" if in_tbl => cur_cell_lines.clear(),
                    "p" if in_txbody || in_tbl => {
                        in_p = true;
                        p_lvl = 0;
                        has_bu_char = false;
                        has_bu_auto = false;
                        has_bu_none = false;
                        cur_p.clear();
                    }
                    "pPr" if in_p => {
                        in_ppr = true;
                        if let Some(lvl) = xml_attr(&e, "lvl").and_then(|v| v.parse().ok()) {
                            p_lvl = lvl;
                        }
                    }
                    "buChar" if in_ppr => has_bu_char = true,
                    "buAutoNum" if in_ppr => has_bu_auto = true,
                    "buNone" if in_ppr => has_bu_none = true,
                    "r" if in_p => {
                        in_r = true;
                        r_bold = false;
                        r_italic = false;
                        cur_r.clear();
                    }
                    "rPr" if in_r => {
                        if let Some(b) = xml_attr(&e, "b") {
                            r_bold = b == "1" || b.eq_ignore_ascii_case("true");
                        }
                        if let Some(i) = xml_attr(&e, "i") {
                            r_italic = i == "1" || i.eq_ignore_ascii_case("true");
                        }
                    }
                    "t" if in_r => in_t = true,
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let qname = e.name();
                let local = xml_local_name(qname.as_ref());
                match local {
                    "ph" if in_sp => {
                        ph_kind = classify_placeholder(xml_attr(&e, "type").as_deref());
                    }
                    "pPr" if in_p => {
                        if let Some(lvl) = xml_attr(&e, "lvl").and_then(|v| v.parse().ok()) {
                            p_lvl = lvl;
                        }
                    }
                    "buChar" if in_ppr => has_bu_char = true,
                    "buAutoNum" if in_ppr => has_bu_auto = true,
                    "buNone" if in_ppr => has_bu_none = true,
                    "rPr" if in_r => {
                        if let Some(b) = xml_attr(&e, "b") {
                            r_bold = b == "1" || b.eq_ignore_ascii_case("true");
                        }
                        if let Some(i) = xml_attr(&e, "i") {
                            r_italic = i == "1" || i.eq_ignore_ascii_case("true");
                        }
                    }
                    "br" if in_p => cur_p.push('\n'),
                    _ => {}
                }
            }
            Ok(Event::Text(t)) if in_t => {
                cur_r.push_str(t.as_ref());
            }
            Ok(Event::GeneralRef(g)) if in_t => {
                cur_r.push_str(&resolve_xml_general_ref(g.as_ref()));
            }
            Ok(Event::End(e)) => {
                let qname = e.name();
                let local = xml_local_name(qname.as_ref());
                match local {
                    "t" => in_t = false,
                    "r" if in_r => {
                        in_r = false;
                        if !cur_r.is_empty() {
                            cur_p.push_str(&format_inline_styled(&cur_r, r_bold, r_italic, false));
                            cur_r.clear();
                        }
                    }
                    "pPr" => in_ppr = false,
                    "p" if in_p => {
                        in_p = false;
                        let text = cur_p.trim().to_string();
                        cur_p.clear();
                        if text.is_empty() {
                            continue;
                        }
                        if in_tbl {
                            cur_cell_lines.push(text);
                        } else if ph_kind == PlaceholderKind::Title {
                            if let Some(existing) = &mut title {
                                existing.push(' ');
                                existing.push_str(&text);
                            } else {
                                title = Some(text);
                            }
                        } else if ph_kind == PlaceholderKind::Subtitle {
                            shape_lines.push(format!("*{text}*"));
                        } else {
                            let is_bullet = !has_bu_none
                                && (has_bu_char
                                    || has_bu_auto
                                    || p_lvl > 0
                                    || ph_kind == PlaceholderKind::Body);
                            if is_bullet {
                                let indent = "  ".repeat(p_lvl);
                                let marker = if has_bu_auto { "1. " } else { "- " };
                                shape_lines.push(format!("{indent}{marker}{text}"));
                            } else {
                                shape_lines.push(text);
                            }
                        }
                    }
                    "txBody" => in_txbody = false,
                    "sp" if in_sp => {
                        in_sp = false;
                        if !shape_lines.is_empty() {
                            blocks.push(shape_lines.join("\n"));
                            shape_lines.clear();
                        }
                    }
                    "tc" if in_tbl => {
                        cur_row.push(cur_cell_lines.join(" "));
                        cur_cell_lines.clear();
                    }
                    "tr" if in_tbl => {
                        if !cur_row.is_empty() {
                            table_rows.push(std::mem::take(&mut cur_row));
                        }
                    }
                    "tbl" if in_tbl => {
                        in_tbl = false;
                        if !table_rows.is_empty() {
                            if preserve_tables {
                                blocks.push(render_markdown_table(&table_rows));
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
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    ParsedSlide { title, blocks }
}

fn classify_placeholder(ph_type: Option<&str>) -> PlaceholderKind {
    match ph_type {
        Some("title") | Some("ctrTitle") => PlaceholderKind::Title,
        Some("subTitle") => PlaceholderKind::Subtitle,
        Some("body") | Some("obj") => PlaceholderKind::Body,
        Some("sldNum") | Some("dt") | Some("ftr") | Some("hdr") => PlaceholderKind::Ignore,
        None => PlaceholderKind::Body,
        Some(_) => PlaceholderKind::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn build_minimal_pptx() -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();

            zw.start_file("ppt/presentation.xml", opts).unwrap();
            zw.write_all(
                br#"<?xml version="1.0" encoding="UTF-8"?>
<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <p:sldIdLst>
    <p:sldId id="256" r:id="rId2"/>
    <p:sldId id="257" r:id="rId1"/>
  </p:sldIdLst>
</p:presentation>"#,
            )
            .unwrap();

            zw.start_file("ppt/_rels/presentation.xml.rels", opts)
                .unwrap();
            zw.write_all(
                br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide2.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>
</Relationships>"#,
            )
            .unwrap();

            zw.start_file("ppt/slides/slide1.xml", opts).unwrap();
            zw.write_all(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
       xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:nvPr><p:ph type="ctrTitle"/></p:nvPr></p:nvSpPr>
      <p:txBody><a:p><a:r><a:t>Trình bày Tiếng Việt</a:t></a:r></a:p></p:txBody>
    </p:sp>
    <p:sp>
      <p:nvSpPr><p:nvPr><p:ph type="body"/></p:nvPr></p:nvSpPr>
      <p:txBody>
        <a:p><a:pPr lvl="0"/><a:r><a:t>Ý chính 1</a:t></a:r></a:p>
        <a:p><a:pPr lvl="1"/><a:r><a:t>Ý phụ 1.1</a:t></a:r></a:p>
      </p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:sld>"#
                    .as_bytes(),
            )
            .unwrap();

            zw.start_file("ppt/slides/_rels/slide1.xml.rels", opts)
                .unwrap();
            zw.write_all(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdN1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide1.xml"/>
</Relationships>"#
                    .as_bytes(),
            )
            .unwrap();

            zw.start_file("ppt/notesSlides/notesSlide1.xml", opts)
                .unwrap();
            zw.write_all(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<p:notes xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
         xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:nvPr><p:ph type="body"/></p:nvPr></p:nvSpPr>
      <p:txBody><a:p><a:r><a:t>Ghi chú của diễn giả cho slide 1.</a:t></a:r></a:p></p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:notes>"#
                    .as_bytes(),
            )
            .unwrap();

            zw.start_file("ppt/slides/slide2.xml", opts).unwrap();
            zw.write_all(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
       xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
      <p:txBody><a:p><a:r><a:t>Bảng số liệu</a:t></a:r></a:p></p:txBody>
    </p:sp>
    <p:graphicFrame><a:graphic><a:graphicData><a:tbl>
      <a:tr><a:tc><a:txBody><a:p><a:r><a:t>Hạng mục</a:t></a:r></a:p></a:txBody></a:tc><a:tc><a:txBody><a:p><a:r><a:t>Kết quả</a:t></a:r></a:p></a:txBody></a:tc></a:tr>
      <a:tr><a:tc><a:txBody><a:p><a:r><a:t>Rust</a:t></a:r></a:p></a:txBody></a:tc><a:tc><a:txBody><a:p><a:r><a:t>Nhanh</a:t></a:r></a:p></a:txBody></a:tc></a:tr>
    </a:tbl></a:graphicData></a:graphic></p:graphicFrame>
  </p:spTree></p:cSld>
</p:sld>"#
                    .as_bytes(),
            )
            .unwrap();

            zw.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn parses_pptx_order_bullets_tables_and_speaker_notes() {
        let bytes = build_minimal_pptx();
        let parsed = parse(&bytes, &ConvertOptions::default()).unwrap();
        assert_eq!(parsed.metadata.slide_count, Some(2));
        assert!(parsed.markdown.contains("## Slide 1: Trình bày Tiếng Việt"));
        assert!(parsed.markdown.contains("- Ý chính 1"));
        assert!(parsed.markdown.contains("  - Ý phụ 1.1"));
        assert!(parsed.markdown.contains("> **Speaker Notes:**"));
        assert!(parsed
            .markdown
            .contains("> Ghi chú của diễn giả cho slide 1."));
        assert!(parsed.markdown.contains("## Slide 2: Bảng số liệu"));
        assert!(parsed.markdown.contains("| Hạng mục | Kết quả |"));

        let no_notes = parse(
            &bytes,
            &ConvertOptions {
                include_speaker_notes: false,
                ..ConvertOptions::default()
            },
        )
        .unwrap();
        assert!(!no_notes.markdown.contains("Speaker Notes"));
    }
}
