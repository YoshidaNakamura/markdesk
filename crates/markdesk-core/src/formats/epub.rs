use crate::error::{MarkDeskError, Result};
use crate::formats::{
    html, read_zip_entry_bytes, read_zip_entry_string, resolve_xml_general_ref,
    resolve_zip_relative_path, xml_attr, xml_local_name,
};
use crate::types::{ConvertOptions, DocumentMetadata, ParsedDocument};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::HashMap;
use std::io::Cursor;

/// Parse an EPUB e-book (`.epub`) into Markdown by following `META-INF/container.xml` -> OPF spine -> XHTML chapters.
pub fn parse(bytes: &[u8], options: &ConvertOptions) -> Result<ParsedDocument> {
    if bytes.is_empty() {
        return Err(MarkDeskError::parse("epub", "Empty EPUB input"));
    }

    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| MarkDeskError::InvalidArchive(format!("Invalid EPUB archive: {e}")))?;

    let container_xml = read_zip_entry_string(&mut archive, "META-INF/container.xml")
        .ok_or_else(|| MarkDeskError::parse("epub", "Missing META-INF/container.xml"))?;

    let opf_path = extract_opf_path(&container_xml)
        .ok_or_else(|| MarkDeskError::parse("epub", "No OPF rootfile declared in container.xml"))?;

    let opf_xml = read_zip_entry_string(&mut archive, &opf_path).ok_or_else(|| {
        MarkDeskError::parse("epub", format!("Missing OPF package file: {opf_path}"))
    })?;

    let opf_dir = opf_path.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");

    let opf = parse_opf(&opf_xml)?;
    let mut metadata = opf.metadata;
    let mut warnings = Vec::new();
    let mut chapters = Vec::new();

    for idref in &opf.spine_idrefs {
        let Some(item) = opf.manifest.get(idref) else {
            warnings.push(format!("Spine idref '{idref}' missing from OPF manifest"));
            continue;
        };

        let href_clean = item.href.split('#').next().unwrap_or(&item.href);
        let href_decoded = percent_decode(href_clean);
        let full_path = resolve_zip_relative_path(opf_dir, &href_decoded);

        let Some(chapter_bytes) = read_zip_entry_bytes(&mut archive, &full_path) else {
            warnings.push(format!("Missing EPUB chapter entry: {full_path}"));
            continue;
        };

        match html::parse(&chapter_bytes, options) {
            Ok(parsed_chapter) => {
                let md = parsed_chapter.markdown.trim();
                if !md.is_empty() {
                    chapters.push(md.to_string());
                }
            }
            Err(e) => {
                warnings.push(format!("Failed to parse chapter '{full_path}': {e}"));
            }
        }
    }

    metadata
        .extra
        .insert("chapters".to_string(), chapters.len().to_string());

    Ok(ParsedDocument {
        markdown: chapters.join("\n\n---\n\n"),
        metadata,
        warnings,
    })
}

fn extract_opf_path(container_xml: &str) -> Option<String> {
    let mut reader = Reader::from_str(container_xml);
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e))
                if xml_local_name(e.name().as_ref()) == "rootfile" =>
            {
                if let Some(path) = xml_attr(&e, "full-path") {
                    if !path.trim().is_empty() {
                        return Some(path);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    None
}

struct ManifestItem {
    href: String,
    #[allow(dead_code)]
    media_type: String,
}

struct OpfPackage {
    metadata: DocumentMetadata,
    manifest: HashMap<String, ManifestItem>,
    spine_idrefs: Vec<String>,
}

fn parse_opf(xml: &str) -> Result<OpfPackage> {
    let mut reader = Reader::from_str(xml);
    let mut metadata = DocumentMetadata::default();
    let mut manifest = HashMap::new();
    let mut spine_idrefs = Vec::new();

    let mut in_metadata = false;
    let mut cur_meta_tag: Option<String> = None;
    let mut text_buf = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let qname = e.name();
                let local = xml_local_name(qname.as_ref());
                match local {
                    "metadata" => in_metadata = true,
                    "item" => {
                        if let (Some(id), Some(href)) = (xml_attr(&e, "id"), xml_attr(&e, "href")) {
                            let media_type = xml_attr(&e, "media-type").unwrap_or_default();
                            manifest.insert(id, ManifestItem { href, media_type });
                        }
                    }
                    "itemref" => {
                        let linear = xml_attr(&e, "linear");
                        if !matches!(linear.as_deref(), Some("no")) {
                            if let Some(idref) = xml_attr(&e, "idref") {
                                spine_idrefs.push(idref);
                            }
                        }
                    }
                    _ if in_metadata => {
                        cur_meta_tag = Some(local.to_string());
                        text_buf.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let qname = e.name();
                let local = xml_local_name(qname.as_ref());
                match local {
                    "item" => {
                        if let (Some(id), Some(href)) = (xml_attr(&e, "id"), xml_attr(&e, "href")) {
                            let media_type = xml_attr(&e, "media-type").unwrap_or_default();
                            manifest.insert(id, ManifestItem { href, media_type });
                        }
                    }
                    "itemref" => {
                        let linear = xml_attr(&e, "linear");
                        if !matches!(linear.as_deref(), Some("no")) {
                            if let Some(idref) = xml_attr(&e, "idref") {
                                spine_idrefs.push(idref);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(t)) if cur_meta_tag.is_some() => {
                text_buf.push_str(t.as_ref());
            }
            Ok(Event::GeneralRef(g)) if cur_meta_tag.is_some() => {
                text_buf.push_str(&resolve_xml_general_ref(g.as_ref()));
            }
            Ok(Event::End(e)) => {
                let qname = e.name();
                let local = xml_local_name(qname.as_ref());
                if local == "metadata" {
                    in_metadata = false;
                }
                if let Some(tag) = cur_meta_tag.take() {
                    let val = text_buf.trim();
                    if !val.is_empty() {
                        match tag.as_str() {
                            "title" if metadata.title.is_none() => {
                                metadata.title = Some(val.to_string());
                            }
                            "creator" if metadata.author.is_none() => {
                                metadata.author = Some(val.to_string());
                            }
                            "subject" | "description" if metadata.subject.is_none() => {
                                metadata.subject = Some(val.to_string());
                            }
                            "language" if metadata.language.is_none() => {
                                metadata.language = Some(val.to_string());
                            }
                            "date" if metadata.created.is_none() => {
                                metadata.created = Some(val.to_string());
                            }
                            _ => {}
                        }
                    }
                }
                text_buf.clear();
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(MarkDeskError::parse(
                    "epub",
                    format!("Malformed OPF XML: {e}"),
                ));
            }
            _ => {}
        }
    }

    Ok(OpfPackage {
        metadata,
        manifest,
        spine_idrefs,
    })
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn build_minimal_epub() -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();

            zw.start_file("mimetype", opts).unwrap();
            zw.write_all(b"application/epub+zip").unwrap();

            zw.start_file("META-INF/container.xml", opts).unwrap();
            zw.write_all(
                br#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#,
            )
            .unwrap();

            zw.start_file("OEBPS/content.opf", opts).unwrap();
            zw.write_all(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>Sách Điện Tử</dc:title>
    <dc:creator>Tác giả A</dc:creator>
    <dc:language>vi</dc:language>
  </metadata>
  <manifest>
    <item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
    <item id="c2" href="ch2.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine>
    <itemref idref="c1"/>
    <itemref idref="c2"/>
  </spine>
</package>"#
                    .as_bytes(),
            )
            .unwrap();

            zw.start_file("OEBPS/ch1.xhtml", opts).unwrap();
            zw.write_all(
                r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><h1>Chương 1</h1><p>Nội dung chương một.</p></body></html>"#
                    .as_bytes(),
            )
            .unwrap();

            zw.start_file("OEBPS/ch2.xhtml", opts).unwrap();
            zw.write_all(
                r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><h1>Chương 2</h1><p>Nội dung chương hai.</p></body></html>"#
                    .as_bytes(),
            )
            .unwrap();

            zw.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn parses_epub_metadata_and_spine_order() {
        let bytes = build_minimal_epub();
        let parsed = parse(&bytes, &ConvertOptions::default()).unwrap();
        assert_eq!(parsed.metadata.title.as_deref(), Some("Sách Điện Tử"));
        assert_eq!(parsed.metadata.author.as_deref(), Some("Tác giả A"));
        assert_eq!(parsed.metadata.language.as_deref(), Some("vi"));
        let p1 = parsed.markdown.find("# Chương 1").unwrap();
        let p2 = parsed.markdown.find("# Chương 2").unwrap();
        assert!(p1 < p2);
    }
}
