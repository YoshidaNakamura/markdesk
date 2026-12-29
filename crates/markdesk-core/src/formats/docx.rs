use crate::error::{MarkDeskError, Result};
use crate::formats::{
    format_inline_styled, parse_ooxml_core_metadata, parse_ooxml_rels, read_zip_entry_string,
    render_markdown_table, resolve_xml_general_ref, xml_attr, xml_local_name,
};
use crate::types::{ConvertOptions, DocumentMetadata, ParsedDocument};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::{BTreeMap, HashMap};
use std::io::Cursor;

/// Parse an OOXML Word document (`.docx`) into Markdown.
pub fn parse(bytes: &[u8], options: &ConvertOptions) -> Result<ParsedDocument> {
    if bytes.is_empty() {
        return Err(MarkDeskError::parse("docx", "Empty DOCX input"));
    }

    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| MarkDeskError::InvalidArchive(format!("Invalid DOCX archive: {e}")))?;

    let mut metadata = DocumentMetadata::default();
    let warnings = Vec::new();

    if let Some(core_xml) = read_zip_entry_string(&mut archive, "docProps/core.xml") {
        parse_ooxml_core_metadata(&core_xml, &mut metadata);
    }

    let rels: HashMap<String, String> =
        read_zip_entry_string(&mut archive, "word/_rels/document.xml.rels")
            .map(|xml| {
                parse_ooxml_rels(&xml)
                    .into_iter()
                    .map(|(id, rel)| (id, rel.target))
                    .collect()
            })
            .unwrap_or_default();

    let style_headings = read_zip_entry_string(&mut archive, "word/styles.xml")
        .map(|xml| parse_styles_headings(&xml))
        .unwrap_or_default();

    let numbering_ordered = read_zip_entry_string(&mut archive, "word/numbering.xml")
        .map(|xml| parse_numbering(&xml))
        .unwrap_or_default();

    let footnotes = read_zip_entry_string(&mut archive, "word/footnotes.xml")
        .map(|xml| parse_footnotes(&xml))
        .unwrap_or_default();

    let doc_xml = read_zip_entry_string(&mut archive, "word/document.xml").ok_or_else(|| {
        MarkDeskError::parse("docx", "Missing word/document.xml inside DOCX archive")
    })?;

    let mut ctx = DocxContext {
        rels,
        style_headings,
        numbering_ordered,
        footnotes,
        referenced_footnotes: Vec::new(),
        preserve_tables: options.preserve_tables,
    };

    let markdown = parse_document_xml(&doc_xml, &mut ctx)?;

    Ok(ParsedDocument {
        markdown,
        metadata,
        warnings,
    })
}

struct DocxContext {
    rels: HashMap<String, String>,
    style_headings: HashMap<String, usize>,
    numbering_ordered: HashMap<(String, usize), bool>,
    footnotes: BTreeMap<String, String>,
    referenced_footnotes: Vec<String>,
    preserve_tables: bool,
}

impl DocxContext {
    fn resolve_heading_level(
        &self,
        style_id: Option<&str>,
        outline_lvl: Option<usize>,
    ) -> Option<usize> {
        if let Some(sid) = style_id {
            if let Some(&lvl) = self.style_headings.get(sid) {
                return Some(lvl.clamp(1, 6));
            }
            if let Some(lvl) = heading_level_from_name(sid) {
                return Some(lvl);
            }
        }
        outline_lvl.map(|l| (l + 1).clamp(1, 6))
    }

    fn is_ordered_list(&self, num_id: &str, ilvl: usize) -> bool {
        self.numbering_ordered
            .get(&(num_id.to_string(), ilvl))
            .copied()
            .unwrap_or(false)
    }
}

fn heading_level_from_name(name: &str) -> Option<usize> {
    let lower = name.trim().to_ascii_lowercase();
    if lower == "title" {
        return Some(1);
    }
    if lower == "subtitle" {
        return Some(2);
    }
    let stripped = lower
        .strip_prefix("heading")
        .or_else(|| lower.strip_prefix("heading "))
        .map(str::trim);
    if let Some(rest) = stripped {
        if let Ok(n) = rest.parse::<usize>() {
            if (1..=6).contains(&n) {
                return Some(n);
            }
        }
    }
    None
}

fn parse_styles_headings(xml: &str) -> HashMap<String, usize> {
    let mut map = HashMap::new();
    let mut reader = Reader::from_str(xml);
    let mut current_style_id: Option<String> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let qname = e.name();
                let local = xml_local_name(qname.as_ref());
                if local == "style" {
                    current_style_id = xml_attr(&e, "styleId");
                } else if let Some(ref sid) = current_style_id {
                    if local == "name" {
                        if let Some(val) = xml_attr(&e, "val") {
                            if let Some(lvl) = heading_level_from_name(&val) {
                                map.insert(sid.clone(), lvl);
                            }
                        }
                    } else if local == "outlineLvl" {
                        if let Some(val) = xml_attr(&e, "val") {
                            if let Ok(n) = val.parse::<usize>() {
                                map.entry(sid.clone()).or_insert((n + 1).clamp(1, 6));
                            }
                        }
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                if let Some(ref sid) = current_style_id {
                    let qname = e.name();
                    let local = xml_local_name(qname.as_ref());
                    if local == "name" {
                        if let Some(val) = xml_attr(&e, "val") {
                            if let Some(lvl) = heading_level_from_name(&val) {
                                map.insert(sid.clone(), lvl);
                            }
                        }
                    } else if local == "outlineLvl" {
                        if let Some(val) = xml_attr(&e, "val") {
                            if let Ok(n) = val.parse::<usize>() {
                                map.entry(sid.clone()).or_insert((n + 1).clamp(1, 6));
                            }
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                if xml_local_name(e.name().as_ref()) == "style" {
                    current_style_id = None;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    map
}

fn parse_numbering(xml: &str) -> HashMap<(String, usize), bool> {
    let mut abstract_levels: HashMap<String, HashMap<usize, bool>> = HashMap::new();
    let mut num_to_abstract: HashMap<String, String> = HashMap::new();

    let mut reader = Reader::from_str(xml);
    let mut cur_abstract: Option<String> = None;
    let mut cur_ilvl: Option<usize> = None;
    let mut cur_num: Option<String> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                let qname = e.name();
                let local = xml_local_name(qname.as_ref());
                match local {
                    "abstractNum" => {
                        cur_abstract = xml_attr(&e, "abstractNumId");
                    }
                    "lvl" => {
                        cur_ilvl = xml_attr(&e, "ilvl").and_then(|v| v.parse().ok());
                    }
                    "numFmt" => {
                        if let (Some(abs_id), Some(ilvl)) = (&cur_abstract, cur_ilvl) {
                            if let Some(fmt) = xml_attr(&e, "val") {
                                let ordered = matches!(
                                    fmt.as_str(),
                                    "decimal"
                                        | "lowerLetter"
                                        | "upperLetter"
                                        | "lowerRoman"
                                        | "upperRoman"
                                        | "decimalZero"
                                );
                                abstract_levels
                                    .entry(abs_id.clone())
                                    .or_default()
                                    .insert(ilvl, ordered);
                            }
                        }
                    }
                    "num" => {
                        cur_num = xml_attr(&e, "numId");
                    }
                    "abstractNumId" => {
                        if let Some(num_id) = &cur_num {
                            if let Some(val) = xml_attr(&e, "val") {
                                num_to_abstract.insert(num_id.clone(), val);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(e)) => match xml_local_name(e.name().as_ref()) {
                "abstractNum" => {
                    cur_abstract = None;
                    cur_ilvl = None;
                }
                "lvl" => cur_ilvl = None,
                "num" => cur_num = None,
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    let mut result = HashMap::new();
    for (num_id, abs_id) in num_to_abstract {
        if let Some(levels) = abstract_levels.get(&abs_id) {
            for (&ilvl, &ordered) in levels {
                result.insert((num_id.clone(), ilvl), ordered);
            }
        }
    }
    result
}

fn parse_footnotes(xml: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut reader = Reader::from_str(xml);
    let mut cur_id: Option<String> = None;
    let mut cur_text = String::new();
    let mut in_text = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match xml_local_name(e.name().as_ref()) {
                "footnote" => {
                    let ftype = xml_attr(&e, "type");
                    if matches!(
                        ftype.as_deref(),
                        Some("separator") | Some("continuationSeparator")
                    ) {
                        cur_id = None;
                    } else {
                        cur_id = xml_attr(&e, "id");
                        cur_text.clear();
                    }
                }
                "t" if cur_id.is_some() => in_text = true,
                _ => {}
            },
            Ok(Event::Text(t)) if in_text => {
                cur_text.push_str(t.as_ref());
            }
            Ok(Event::GeneralRef(g)) if in_text => {
                cur_text.push_str(&resolve_xml_general_ref(g.as_ref()));
            }
            Ok(Event::End(e)) => match xml_local_name(e.name().as_ref()) {
                "t" => in_text = false,
                "p" if cur_id.is_some() && !cur_text.is_empty() => {
                    cur_text.push(' ');
                }
                "footnote" => {
                    if let Some(id) = cur_id.take() {
                        let trimmed = cur_text.trim();
                        if !trimmed.is_empty() {
                            map.insert(id, trimmed.to_string());
                        }
                    }
                    cur_text.clear();
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    map
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct RunStyle {
    bold: bool,
    italic: bool,
    code: bool,
}

#[derive(Debug, Default)]
struct RunSegment {
    style: RunStyle,
    text: String,
    is_raw_md: bool,
}

#[derive(Debug, Default)]
struct ParagraphBuilder {
    style_id: Option<String>,
    outline_lvl: Option<usize>,
    num_id: Option<String>,
    ilvl: usize,
    segments: Vec<RunSegment>,
}

impl ParagraphBuilder {
    fn push_run(&mut self, style: RunStyle, text: String) {
        if text.is_empty() {
            return;
        }
        if let Some(last) = self.segments.last_mut() {
            if !last.is_raw_md && last.style == style {
                last.text.push_str(&text);
                return;
            }
        }
        self.segments.push(RunSegment {
            style,
            text,
            is_raw_md: false,
        });
    }

    fn push_raw(&mut self, md: String) {
        if md.is_empty() {
            return;
        }
        self.segments.push(RunSegment {
            style: RunStyle::default(),
            text: md,
            is_raw_md: true,
        });
    }

    fn render_inline(&self) -> String {
        let mut out = String::new();
        for seg in &self.segments {
            if seg.is_raw_md {
                out.push_str(&seg.text);
            } else {
                out.push_str(&format_inline_styled(
                    &seg.text,
                    seg.style.bold,
                    seg.style.italic,
                    seg.style.code,
                ));
            }
        }
        out.trim().to_string()
    }
}

fn is_monospace_font(font: &str) -> bool {
    let lower = font.to_ascii_lowercase();
    lower.contains("mono")
        || lower.contains("courier")
        || lower.contains("consolas")
        || lower.contains("menlo")
        || lower.contains("monaco")
        || lower.contains("fira code")
        || lower.contains("source code")
}

fn parse_bool_attr(val: Option<String>) -> bool {
    match val.as_deref() {
        None => true,
        Some("0") | Some("false") | Some("off") | Some("none") => false,
        Some(_) => true,
    }
}

fn parse_document_xml(xml: &str, ctx: &mut DocxContext) -> Result<String> {
    let mut reader = Reader::from_str(xml);

    let mut blocks: Vec<String> = Vec::new();
    let mut in_body = false;
    let mut in_del = 0usize;

    let mut table_depth = 0usize;
    let mut current_table: Vec<Vec<String>> = Vec::new();
    let mut current_row: Vec<String> = Vec::new();
    let mut current_cell_paras: Vec<String> = Vec::new();

    let mut current_para: Option<ParagraphBuilder> = None;
    let mut in_ppr = false;
    let mut in_numpr = false;

    let mut hyperlink_url: Option<String> = None;
    let mut hyperlink_buf = String::new();

    let mut in_run = false;
    let mut in_rpr = false;
    let mut in_text = false;
    let mut run_style = RunStyle::default();
    let mut run_text = String::new();

    let mut list_counters: HashMap<(String, usize), usize> = HashMap::new();
    let mut prev_was_list = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let qname = e.name();
                let local = xml_local_name(qname.as_ref());
                if local == "body" {
                    in_body = true;
                    continue;
                }
                if !in_body {
                    continue;
                }
                if local == "del" {
                    in_del += 1;
                    continue;
                }
                if in_del > 0 {
                    continue;
                }

                match local {
                    "tbl" => {
                        table_depth += 1;
                        if table_depth == 1 {
                            current_table.clear();
                            prev_was_list = false;
                        }
                    }
                    "tr" if table_depth == 1 => {
                        current_row.clear();
                    }
                    "tc" if table_depth == 1 => {
                        current_cell_paras.clear();
                    }
                    "p" => {
                        current_para = Some(ParagraphBuilder::default());
                    }
                    "pPr" if current_para.is_some() => {
                        in_ppr = true;
                    }
                    "numPr" if in_ppr => {
                        in_numpr = true;
                    }
                    "pStyle" if in_ppr => {
                        if let Some(p) = current_para.as_mut() {
                            p.style_id = xml_attr(&e, "val");
                        }
                    }
                    "outlineLvl" if in_ppr => {
                        if let Some(p) = current_para.as_mut() {
                            p.outline_lvl = xml_attr(&e, "val").and_then(|v| v.parse().ok());
                        }
                    }
                    "ilvl" if in_numpr => {
                        if let Some(p) = current_para.as_mut() {
                            if let Some(lvl) = xml_attr(&e, "val").and_then(|v| v.parse().ok()) {
                                p.ilvl = lvl;
                            }
                        }
                    }
                    "numId" if in_numpr => {
                        if let Some(p) = current_para.as_mut() {
                            p.num_id = xml_attr(&e, "val");
                        }
                    }
                    "hyperlink" if current_para.is_some() => {
                        let url = xml_attr(&e, "id")
                            .and_then(|rid| ctx.rels.get(&rid).cloned())
                            .or_else(|| xml_attr(&e, "anchor").map(|a| format!("#{a}")));
                        hyperlink_url = url;
                        hyperlink_buf.clear();
                    }
                    "r" if current_para.is_some() => {
                        in_run = true;
                        run_style = RunStyle::default();
                        run_text.clear();
                    }
                    "rPr" if in_run => {
                        in_rpr = true;
                    }
                    "b" if in_rpr => {
                        run_style.bold = parse_bool_attr(xml_attr(&e, "val"));
                    }
                    "i" if in_rpr => {
                        run_style.italic = parse_bool_attr(xml_attr(&e, "val"));
                    }
                    "rStyle" if in_rpr => {
                        if let Some(val) = xml_attr(&e, "val") {
                            let lower = val.to_ascii_lowercase();
                            if lower.contains("code") || lower.contains("verbatim") {
                                run_style.code = true;
                            }
                        }
                    }
                    "rFonts" if in_rpr => {
                        for attr_name in ["ascii", "hAnsi", "cs"] {
                            if let Some(font) = xml_attr(&e, attr_name) {
                                if is_monospace_font(&font) {
                                    run_style.code = true;
                                }
                            }
                        }
                    }
                    "t" if in_run => {
                        in_text = true;
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                if !in_body || in_del > 0 {
                    continue;
                }
                let qname = e.name();
                let local = xml_local_name(qname.as_ref());
                match local {
                    "pStyle" if in_ppr => {
                        if let Some(p) = current_para.as_mut() {
                            p.style_id = xml_attr(&e, "val");
                        }
                    }
                    "outlineLvl" if in_ppr => {
                        if let Some(p) = current_para.as_mut() {
                            p.outline_lvl = xml_attr(&e, "val").and_then(|v| v.parse().ok());
                        }
                    }
                    "ilvl" if in_numpr => {
                        if let Some(p) = current_para.as_mut() {
                            if let Some(lvl) = xml_attr(&e, "val").and_then(|v| v.parse().ok()) {
                                p.ilvl = lvl;
                            }
                        }
                    }
                    "numId" if in_numpr => {
                        if let Some(p) = current_para.as_mut() {
                            p.num_id = xml_attr(&e, "val");
                        }
                    }
                    "b" if in_rpr => {
                        run_style.bold = parse_bool_attr(xml_attr(&e, "val"));
                    }
                    "i" if in_rpr => {
                        run_style.italic = parse_bool_attr(xml_attr(&e, "val"));
                    }
                    "rStyle" if in_rpr => {
                        if let Some(val) = xml_attr(&e, "val") {
                            let lower = val.to_ascii_lowercase();
                            if lower.contains("code") || lower.contains("verbatim") {
                                run_style.code = true;
                            }
                        }
                    }
                    "rFonts" if in_rpr => {
                        for attr_name in ["ascii", "hAnsi", "cs"] {
                            if let Some(font) = xml_attr(&e, attr_name) {
                                if is_monospace_font(&font) {
                                    run_style.code = true;
                                }
                            }
                        }
                    }
                    "tab" if in_run => run_text.push('\t'),
                    "br" | "cr" if in_run => run_text.push('\n'),
                    "footnoteReference" if in_run => {
                        if let Some(id) = xml_attr(&e, "id") {
                            if ctx.footnotes.contains_key(&id) {
                                if !ctx.referenced_footnotes.contains(&id) {
                                    ctx.referenced_footnotes.push(id.clone());
                                }
                                if let Some(p) = current_para.as_mut() {
                                    if !run_text.is_empty() {
                                        p.push_run(
                                            run_style.clone(),
                                            std::mem::take(&mut run_text),
                                        );
                                    }
                                    p.push_raw(format!("[^{id}]"));
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(t)) if in_body && in_del == 0 && in_text => {
                run_text.push_str(t.as_ref());
            }
            Ok(Event::GeneralRef(g)) if in_body && in_del == 0 && in_text => {
                run_text.push_str(&resolve_xml_general_ref(g.as_ref()));
            }
            Ok(Event::End(e)) => {
                let qname = e.name();
                let local = xml_local_name(qname.as_ref());
                if local == "body" {
                    in_body = false;
                    continue;
                }
                if !in_body {
                    continue;
                }
                if local == "del" {
                    in_del = in_del.saturating_sub(1);
                    continue;
                }
                if in_del > 0 {
                    continue;
                }

                match local {
                    "t" => in_text = false,
                    "rPr" => in_rpr = false,
                    "r" => {
                        in_run = false;
                        if !run_text.is_empty() {
                            if hyperlink_url.is_some() {
                                hyperlink_buf.push_str(&format_inline_styled(
                                    &run_text,
                                    run_style.bold,
                                    run_style.italic,
                                    run_style.code,
                                ));
                            } else if let Some(p) = current_para.as_mut() {
                                p.push_run(run_style.clone(), std::mem::take(&mut run_text));
                            }
                            run_text.clear();
                        }
                    }
                    "hyperlink" => {
                        let url = hyperlink_url.take();
                        let label = hyperlink_buf.trim().to_string();
                        hyperlink_buf.clear();
                        if let Some(p) = current_para.as_mut() {
                            if !label.is_empty() {
                                match url {
                                    Some(u) if !u.trim().is_empty() => {
                                        p.push_raw(format!("[{label}]({u})"));
                                    }
                                    _ => p.push_raw(label),
                                }
                            }
                        }
                    }
                    "numPr" => in_numpr = false,
                    "pPr" => in_ppr = false,
                    "p" => {
                        if let Some(para) = current_para.take() {
                            let text = para.render_inline();
                            if !text.is_empty() {
                                if table_depth > 0 {
                                    current_cell_paras.push(text);
                                } else if let Some(level) = ctx.resolve_heading_level(
                                    para.style_id.as_deref(),
                                    para.outline_lvl,
                                ) {
                                    prev_was_list = false;
                                    blocks.push(format!("{} {text}", "#".repeat(level)));
                                } else if let Some(num_id) =
                                    para.num_id.as_deref().filter(|id| *id != "0")
                                {
                                    let indent = "  ".repeat(para.ilvl);
                                    let marker = if ctx.is_ordered_list(num_id, para.ilvl) {
                                        let counter = list_counters
                                            .entry((num_id.to_string(), para.ilvl))
                                            .or_insert(0);
                                        *counter += 1;
                                        format!("{counter}. ")
                                    } else {
                                        "- ".to_string()
                                    };
                                    let line = format!("{indent}{marker}{text}");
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
                        }
                    }
                    "tc" if table_depth == 1 => {
                        current_row.push(current_cell_paras.join(" "));
                        current_cell_paras.clear();
                    }
                    "tr" if table_depth == 1 => {
                        if !current_row.is_empty() {
                            current_table.push(std::mem::take(&mut current_row));
                        }
                    }
                    "tbl" => {
                        if table_depth == 1 && !current_table.is_empty() {
                            if ctx.preserve_tables {
                                blocks.push(
                                    render_markdown_table(&current_table).trim_end().to_string(),
                                );
                            } else {
                                let plain = current_table
                                    .iter()
                                    .map(|r| r.join("\t"))
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                blocks.push(plain);
                            }
                            current_table.clear();
                        }
                        table_depth = table_depth.saturating_sub(1);
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(MarkDeskError::parse(
                    "docx",
                    format!("Malformed XML in word/document.xml: {e}"),
                ));
            }
            _ => {}
        }
    }

    if !ctx.referenced_footnotes.is_empty() {
        let mut fn_block = String::from("## Footnotes\n");
        for id in &ctx.referenced_footnotes {
            if let Some(text) = ctx.footnotes.get(id) {
                fn_block.push_str(&format!("\n[^{id}]: {text}"));
            }
        }
        blocks.push(fn_block);
    }

    Ok(blocks.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn build_minimal_docx() -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();

            zw.start_file("docProps/core.xml", opts).unwrap();
            zw.write_all(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties"
  xmlns:dc="http://purl.org/dc/elements/1.1/">
  <dc:title>Báo cáo quý</dc:title>
  <dc:creator>Nguyễn Minh</dc:creator>
</cp:coreProperties>"#
                    .as_bytes(),
            )
            .unwrap();

            zw.start_file("word/_rels/document.xml.rels", opts).unwrap();
            zw.write_all(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://markdesk.dev" TargetMode="External"/>
</Relationships>"#
                    .as_bytes(),
            )
            .unwrap();

            zw.start_file("word/numbering.xml", opts).unwrap();
            zw.write_all(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:abstractNum w:abstractNumId="1">
    <w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl>
  </w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="1"/></w:num>
</w:numbering>"#
                    .as_bytes(),
            )
            .unwrap();

            zw.start_file("word/footnotes.xml", opts).unwrap();
            zw.write_all(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:footnote w:id="1"><w:p><w:r><w:t>Chú thích tiếng Việt.</w:t></w:r></w:p></w:footnote>
</w:footnotes>"#
                    .as_bytes(),
            )
            .unwrap();

            zw.start_file("word/document.xml", opts).unwrap();
            zw.write_all(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <w:body>
    <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Giới thiệu &amp; Mục tiêu</w:t></w:r></w:p>
    <w:p>
      <w:r><w:rPr><w:b/></w:rPr><w:t>Quan trọng</w:t></w:r>
      <w:r><w:t>: xem thêm tại </w:t></w:r>
      <w:hyperlink r:id="rId1"><w:r><w:t>MarkDesk</w:t></w:r></w:hyperlink>
      <w:r><w:footnoteReference w:id="1"/></w:r>
    </w:p>
    <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Mục đầu tiên</w:t></w:r></w:p>
    <w:tbl>
      <w:tr><w:tc><w:p><w:r><w:t>Tên</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Giá trị</w:t></w:r></w:p></w:tc></w:tr>
      <w:tr><w:tc><w:p><w:r><w:t>Tốc độ</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>100x</w:t></w:r></w:p></w:tc></w:tr>
    </w:tbl>
  </w:body>
</w:document>"#
                    .as_bytes(),
            )
            .unwrap();
            zw.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn parses_docx_headings_bold_links_lists_tables_and_footnotes() {
        let bytes = build_minimal_docx();
        let parsed = parse(&bytes, &ConvertOptions::default()).unwrap();
        assert_eq!(parsed.metadata.title.as_deref(), Some("Báo cáo quý"));
        assert_eq!(parsed.metadata.author.as_deref(), Some("Nguyễn Minh"));
        assert!(parsed.markdown.contains("# Giới thiệu & Mục tiêu"));
        assert!(parsed.markdown.contains("**Quan trọng**"));
        assert!(parsed.markdown.contains("[MarkDesk](https://markdesk.dev)"));
        assert!(parsed.markdown.contains("- Mục đầu tiên"));
        assert!(parsed.markdown.contains("| Tên | Giá trị |"));
        assert!(parsed.markdown.contains("[^1]"));
        assert!(parsed.markdown.contains("[^1]: Chú thích tiếng Việt."));
    }

    #[test]
    fn rejects_truncated_docx_cleanly() {
        assert!(parse(b"PK\x03\x04truncated", &ConvertOptions::default()).is_err());
    }
}
