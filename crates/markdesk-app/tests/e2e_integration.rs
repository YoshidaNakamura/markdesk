use serde_json::{json, Value};
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

fn bin_path() -> &'static str {
    env!("CARGO_BIN_EXE_markdesk")
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "markdesk_e2e_{}_{}_{}",
            label,
            std::process::id(),
            id
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn build_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut cursor);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, content) in entries {
            writer.start_file(*name, options).expect("start zip entry");
            writer.write_all(content).expect("write zip entry");
        }
        writer.finish().expect("finish zip");
    }
    cursor.into_inner()
}

fn make_docx_bytes() -> Vec<u8> {
    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>
</Types>"#;

    let core_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties"
                   xmlns:dc="http://purl.org/dc/elements/1.1/">
  <dc:title>Báo cáo MarkDesk</dc:title>
  <dc:creator>Nguyễn Đức Minh</dc:creator>
</cp:coreProperties>"#;

    let document_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p>
      <w:pPr><w:pStyle w:val="Heading1"/></w:pPr>
      <w:r><w:t>Tổng quan hệ thống MarkDesk</w:t></w:r>
    </w:p>
    <w:p>
      <w:r><w:t xml:space="preserve">Liên hệ hỗ trợ: </w:t></w:r>
      <w:r><w:rPr><w:b/></w:rPr><w:t>alice.nguyen@example.com</w:t></w:r>
      <w:r><w:t xml:space="preserve"> hoặc số </w:t></w:r>
      <w:r><w:t>+84 912 345 678</w:t></w:r>
      <w:r><w:t xml:space="preserve"> với mã khóa sk-proj-ABCDEFGHIJKLMNOPQRSTUVWXYZ123456.</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="Heading2"/></w:pPr>
      <w:r><w:t>Bảng hiệu năng</w:t></w:r>
    </w:p>
    <w:tbl>
      <w:tr>
        <w:tc><w:p><w:r><w:t>Định dạng</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Trạng thái</w:t></w:r></w:p></w:tc>
      </w:tr>
      <w:tr>
        <w:tc><w:p><w:r><w:t>DOCX</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Hoạt động tốt</w:t></w:r></w:p></w:tc>
      </w:tr>
    </w:tbl>
  </w:body>
</w:document>"#;

    build_zip(&[
        ("[Content_Types].xml", content_types.as_bytes()),
        ("docProps/core.xml", core_xml.as_bytes()),
        ("word/document.xml", document_xml.as_bytes()),
    ])
}

fn make_xlsx_bytes() -> Vec<u8> {
    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
  <Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>
</Types>"#;

    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#;

    let wb_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>
</Relationships>"#;

    let workbook = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"
          xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets>
    <sheet name="DoanhThu" sheetId="1" r:id="rId1"/>
  </sheets>
</workbook>"#;

    let shared_strings = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="4" uniqueCount="4">
  <si><t>Quý</t></si>
  <si><t>Doanh thu</t></si>
  <si><t>Q1 2026</t></si>
  <si><t>Q2 2026</t></si>
</sst>"#;

    let sheet1 = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    <row r="1">
      <c r="A1" t="s"><v>0</v></c>
      <c r="B1" t="s"><v>1</v></c>
    </row>
    <row r="2">
      <c r="A2" t="s"><v>2</v></c>
      <c r="B2"><v>1500</v></c>
    </row>
    <row r="3">
      <c r="A3" t="s"><v>3</v></c>
      <c r="B3"><v>2250</v></c>
    </row>
  </sheetData>
</worksheet>"#;

    build_zip(&[
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", rels.as_bytes()),
        ("xl/_rels/workbook.xml.rels", wb_rels.as_bytes()),
        ("xl/workbook.xml", workbook.as_bytes()),
        ("xl/sharedStrings.xml", shared_strings.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet1.as_bytes()),
    ])
}

fn make_pptx_bytes() -> Vec<u8> {
    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>
  <Override PartName="/ppt/slides/slide1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>
  <Override PartName="/ppt/notesSlides/notesSlide1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml"/>
</Types>"#;

    let presentation = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <p:sldIdLst>
    <p:sldId id="256" r:id="rId1"/>
  </p:sldIdLst>
</p:presentation>"#;

    let pres_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>
</Relationships>"#;

    let slide1 = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
       xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld>
    <p:spTree>
      <p:sp>
        <p:nvSpPr><p:cNvPr id="2" name="Title 1"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
        <p:txBody>
          <a:p><a:r><a:t>MarkDesk Roadmap</a:t></a:r></a:p>
        </p:txBody>
      </p:sp>
      <p:sp>
        <p:nvSpPr><p:cNvPr id="3" name="Content 2"/><p:cNvSpPr/><p:nvPr><p:ph type="body"/></p:nvPr></p:nvSpPr>
        <p:txBody>
          <a:p><a:r><a:t>Pure-Rust offline document engine</a:t></a:r></a:p>
          <a:p><a:r><a:t>Native Desktop GUI and MCP Server</a:t></a:r></a:p>
        </p:txBody>
      </p:sp>
    </p:spTree>
  </p:cSld>
</p:sld>"#;

    let slide1_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide1.xml"/>
</Relationships>"#;

    let notes1 = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:notes xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
         xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld>
    <p:spTree>
      <p:sp>
        <p:nvSpPr><p:cNvPr id="2" name="Notes Placeholder"/><p:cNvSpPr/><p:nvPr><p:ph type="body"/></p:nvPr></p:nvSpPr>
        <p:txBody>
          <a:p><a:r><a:t>Remember to highlight zero Python dependencies during demo.</a:t></a:r></a:p>
        </p:txBody>
      </p:sp>
    </p:spTree>
  </p:cSld>
</p:notes>"#;

    build_zip(&[
        ("[Content_Types].xml", content_types.as_bytes()),
        ("ppt/presentation.xml", presentation.as_bytes()),
        ("ppt/_rels/presentation.xml.rels", pres_rels.as_bytes()),
        ("ppt/slides/slide1.xml", slide1.as_bytes()),
        ("ppt/slides/_rels/slide1.xml.rels", slide1_rels.as_bytes()),
        ("ppt/notesSlides/notesSlide1.xml", notes1.as_bytes()),
    ])
}

fn make_pdf_bytes() -> Vec<u8> {
    let md = "# MarkDesk PDF Architecture\n\n\
        ## Section One\n\n\
        MarkDesk converts PDF documents into clean Markdown offline without Python. \
        Each paragraph preserves natural reading order for downstream LLM and RAG indexing pipelines.\n\n\
        ## Section Two\n\n\
        Chunking splits long technical documents cleanly along Markdown heading boundaries while \
        preserving breadcrumb paths and configurable token overlap for retrieval quality.\n";
    let mut pdf = pdf_oxide::api::Pdf::from_markdown(md).expect("generate test pdf");
    pdf.to_bytes().expect("serialize test pdf bytes")
}

fn make_odt_bytes() -> Vec<u8> {
    let mimetype = b"application/vnd.oasis.opendocument.text";
    let meta_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-meta xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
                      xmlns:dc="http://purl.org/dc/elements/1.1/">
  <office:meta>
    <dc:title>OpenDocument Spec Note</dc:title>
  </office:meta>
</office:document-meta>"#;

    let content_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
                         xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">
  <office:body>
    <office:text>
      <text:h text:outline-level="1">Tài liệu ODT mẫu</text:h>
      <text:p>Nội dung tiếng Việt được trích xuất trực tiếp từ XML thuần Rust.</text:p>
    </office:text>
  </office:body>
</office:document-content>"#;

    build_zip(&[
        ("mimetype", mimetype),
        ("meta.xml", meta_xml.as_bytes()),
        ("content.xml", content_xml.as_bytes()),
    ])
}

fn make_epub_bytes() -> Vec<u8> {
    let container_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#;

    let opf = r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>Rust Handbook</dc:title>
    <dc:creator>MarkDesk Team</dc:creator>
  </metadata>
  <manifest>
    <item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine>
    <itemref idref="ch1"/>
  </spine>
</package>"#;

    let ch1 = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml">
  <head><title>Chapter 1</title></head>
  <body>
    <h1>Chapter 1: Getting Started</h1>
    <p>EPUB chapters are read strictly in OPF spine order.</p>
  </body>
</html>"#;

    build_zip(&[
        ("mimetype", b"application/epub+zip"),
        ("META-INF/container.xml", container_xml.as_bytes()),
        ("OEBPS/content.opf", opf.as_bytes()),
        ("OEBPS/ch1.xhtml", ch1.as_bytes()),
    ])
}

fn make_html_bytes() -> Vec<u8> {
    r#"<!DOCTYPE html>
<html lang="vi">
<head>
  <title>MarkDesk HTML Sample</title>
  <style>body { color: black; }</style>
  <script>console.log("should_not_appear_in_markdown");</script>
</head>
<body>
  <nav><a href="/home">NavMenuNoise</a></nav>
  <main>
    <h1>Bài viết thử nghiệm HTML</h1>
    <p>Đoạn văn chính có <strong>chữ đậm</strong> và <a href="https://example.org">liên kết</a>.</p>
  </main>
</body>
</html>"#
        .as_bytes()
        .to_vec()
}

fn make_csv_bytes() -> Vec<u8> {
    b"Name,Role,City\nAn,Engineer,Ha Noi\nBinh,Designer,Da Nang\n".to_vec()
}

fn make_tsv_bytes() -> Vec<u8> {
    b"Tool\tLanguage\tSpeed\nMarkDesk\tRust\tFast\nLegacy\tPython\tSlow\n".to_vec()
}

fn write_all_fixtures(dir: &Path) -> Vec<PathBuf> {
    let files: Vec<(&str, Vec<u8>)> = vec![
        ("sample.docx", make_docx_bytes()),
        ("sample.xlsx", make_xlsx_bytes()),
        ("sample.pptx", make_pptx_bytes()),
        ("sample.pdf", make_pdf_bytes()),
        ("sample.odt", make_odt_bytes()),
        ("sample.epub", make_epub_bytes()),
        ("sample.html", make_html_bytes()),
        ("sample.csv", make_csv_bytes()),
        ("sample.tsv", make_tsv_bytes()),
    ];

    let mut paths = Vec::new();
    for (name, data) in files {
        let p = dir.join(name);
        fs::write(&p, data).expect("write fixture");
        paths.push(p);
    }
    paths
}

fn run_markdesk(args: &[&str]) -> Output {
    Command::new(bin_path())
        .args(args)
        .output()
        .expect("spawn markdesk binary")
}

#[test]
fn e2e_convert_all_supported_formats_and_options() {
    let tmp = TempDir::new("convert_all");
    let dir = tmp.path();
    write_all_fixtures(dir);

    // 1. DOCX with frontmatter + PII redaction + JSON
    let docx_out = run_markdesk(&[
        "convert",
        dir.join("sample.docx").to_str().unwrap(),
        "--frontmatter",
        "--redact-pii",
        "--json",
    ]);
    assert!(
        docx_out.status.success(),
        "docx failed: {}",
        String::from_utf8_lossy(&docx_out.stderr)
    );
    let docx_json: Value = serde_json::from_slice(&docx_out.stdout).expect("valid docx json");
    assert_eq!(docx_json["format"], "docx");
    let md = docx_json["markdown"].as_str().unwrap();
    assert!(md.starts_with("---\n"));
    assert!(md.contains("Tổng quan hệ thống MarkDesk"));
    assert!(!md.contains("alice.nguyen@example.com"));
    assert!(md.contains("[REDACTED_EMAIL]"));
    assert!(
        docx_json["pii_report"]["total_redactions"]
            .as_u64()
            .unwrap()
            >= 2
    );

    // 2. XLSX
    let xlsx_out = run_markdesk(&["convert", dir.join("sample.xlsx").to_str().unwrap()]);
    assert!(xlsx_out.status.success());
    let xlsx_md = String::from_utf8_lossy(&xlsx_out.stdout);
    assert!(xlsx_md.contains("DoanhThu"));
    assert!(xlsx_md.contains("1500"));

    // 3. PPTX with speaker notes
    let pptx_out = run_markdesk(&["convert", dir.join("sample.pptx").to_str().unwrap()]);
    assert!(pptx_out.status.success());
    let pptx_md = String::from_utf8_lossy(&pptx_out.stdout);
    assert!(pptx_md.contains("MarkDesk Roadmap"));
    assert!(pptx_md.contains("zero Python dependencies"));

    // 4. PDF with RAG chunking
    let pdf_out = run_markdesk(&[
        "convert",
        dir.join("sample.pdf").to_str().unwrap(),
        "--chunks",
        "--chunk-max-tokens",
        "60",
        "--json",
    ]);
    assert!(
        pdf_out.status.success(),
        "pdf failed: {}",
        String::from_utf8_lossy(&pdf_out.stderr)
    );
    let pdf_json: Value = serde_json::from_slice(&pdf_out.stdout).expect("valid pdf json");
    assert_eq!(pdf_json["format"], "pdf");
    assert!(!pdf_json["chunks"].as_array().unwrap().is_empty());
    assert!(pdf_json["raw_markdown"]
        .as_str()
        .unwrap()
        .contains("MarkDesk"));

    // 5. ODT
    let odt_out = run_markdesk(&["convert", dir.join("sample.odt").to_str().unwrap()]);
    assert!(odt_out.status.success());
    assert!(String::from_utf8_lossy(&odt_out.stdout).contains("Tài liệu ODT mẫu"));

    // 6. EPUB
    let epub_out = run_markdesk(&["convert", dir.join("sample.epub").to_str().unwrap()]);
    assert!(epub_out.status.success());
    assert!(String::from_utf8_lossy(&epub_out.stdout).contains("OPF spine order"));

    // 7. HTML (strips script & nav)
    let html_out = run_markdesk(&["convert", dir.join("sample.html").to_str().unwrap()]);
    assert!(html_out.status.success());
    let html_md = String::from_utf8_lossy(&html_out.stdout);
    assert!(html_md.contains("Bài viết thử nghiệm HTML"));
    assert!(!html_md.contains("should_not_appear_in_markdown"));
    assert!(!html_md.contains("NavMenuNoise"));

    // 8. CSV & TSV
    let csv_out = run_markdesk(&["convert", dir.join("sample.csv").to_str().unwrap()]);
    assert!(csv_out.status.success());
    assert!(String::from_utf8_lossy(&csv_out.stdout).contains("| An | Engineer | Ha Noi |"));

    let tsv_out = run_markdesk(&["convert", dir.join("sample.tsv").to_str().unwrap()]);
    assert!(tsv_out.status.success());
    assert!(String::from_utf8_lossy(&tsv_out.stdout).contains("| MarkDesk | Rust | Fast |"));

    // 9. Stdin piping with `--format html`
    let mut child = Command::new(bin_path())
        .args(["convert", "-", "--format", "html"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn stdin convert");
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(&make_html_bytes())
        .unwrap();
    let stdin_out = child.wait_with_output().unwrap();
    assert!(stdin_out.status.success());
    assert!(String::from_utf8_lossy(&stdin_out.stdout).contains("Bài viết thử nghiệm HTML"));
}

#[test]
fn e2e_batch_and_inspect_commands() {
    let tmp = TempDir::new("batch_inspect");
    let input_dir = tmp.path().join("input");
    let output_dir = tmp.path().join("output");
    fs::create_dir_all(&input_dir).unwrap();
    write_all_fixtures(&input_dir);

    // Batch convert with -o and --json
    let batch_out = run_markdesk(&[
        "batch",
        input_dir.to_str().unwrap(),
        "-o",
        output_dir.to_str().unwrap(),
        "--json",
        "--quiet",
    ]);
    assert!(
        batch_out.status.success(),
        "batch failed: {}",
        String::from_utf8_lossy(&batch_out.stderr)
    );
    let report: Value = serde_json::from_slice(&batch_out.stdout).expect("valid batch json");
    assert_eq!(report["total_files"], 9);
    assert_eq!(report["succeeded"], 9);
    assert_eq!(report["failed"], 0);
    // All 9 files share stem "sample" so batch disambiguates them as sample_<ext>.md
    assert!(output_dir.join("sample_docx.md").exists());
    assert!(output_dir.join("sample_pdf.md").exists());
    assert!(output_dir.join("sample_xlsx.md").exists());
    assert!(output_dir.join("sample_pptx.md").exists());
    assert_eq!(fs::read_dir(&output_dir).unwrap().count(), 9);

    // Inspect human text & JSON
    let docx_path = input_dir.join("sample.docx");
    let inspect_txt = run_markdesk(&["inspect", docx_path.to_str().unwrap()]);
    assert!(inspect_txt.status.success());
    let txt = String::from_utf8_lossy(&inspect_txt.stdout);
    assert!(txt.contains("Format:"));
    assert!(txt.contains("Estimated Tokens:"));

    let inspect_json_out = run_markdesk(&["inspect", docx_path.to_str().unwrap(), "--json"]);
    assert!(inspect_json_out.status.success());
    let inspect_json: Value =
        serde_json::from_slice(&inspect_json_out.stdout).expect("valid inspect json");
    assert_eq!(inspect_json["format"], "docx");
    assert!(inspect_json["estimated_tokens"].as_u64().unwrap() > 0);
}

#[test]
fn e2e_mcp_stdio_session_exercises_all_four_tools() {
    let tmp = TempDir::new("mcp_session");
    let dir = tmp.path();
    write_all_fixtures(dir);

    let docx_path = dir.join("sample.docx");
    let batch_out_dir = dir.join("mcp_out");

    let messages = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "list_supported_formats",
                "arguments": {}
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "convert_document",
                "arguments": {
                    "path": docx_path.to_string_lossy(),
                    "frontmatter": true,
                    "redact_pii": true
                }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "inspect_document",
                "arguments": {
                    "path": docx_path.to_string_lossy()
                }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": {
                "name": "batch_convert",
                "arguments": {
                    "input_dir": dir.to_string_lossy(),
                    "output_dir": batch_out_dir.to_string_lossy(),
                    "recursive": false
                }
            }
        }),
    ];

    let payload = messages
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";

    let mut child = Command::new(bin_path())
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn markdesk mcp");
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "mcp stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let stdout = String::from_utf8(out.stdout).expect("utf8 mcp stdout");
    let replies: Vec<Value> = stdout
        .lines()
        .map(|l| serde_json::from_str(l).expect("valid jsonrpc line"))
        .collect();
    // 6 requests + 1 notification = 6 responses
    assert_eq!(replies.len(), 6);

    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(replies[1]["result"]["tools"].as_array().unwrap().len(), 4);

    // list_supported_formats
    assert_eq!(replies[2]["result"]["isError"], false);
    let fmts: Value =
        serde_json::from_str(replies[2]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(fmts.as_array().unwrap().len(), 12);

    // convert_document
    assert_eq!(replies[3]["result"]["isError"], false);
    let conv_text = replies[3]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(conv_text.contains("Tổng quan hệ thống MarkDesk"));
    assert!(conv_text.contains("[REDACTED_EMAIL]"));

    // inspect_document
    assert_eq!(replies[4]["result"]["isError"], false);
    let insp: Value =
        serde_json::from_str(replies[4]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(insp["format"], "docx");

    // batch_convert
    assert_eq!(replies[5]["result"]["isError"], false);
    let batch_rep: Value =
        serde_json::from_str(replies[5]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(batch_rep["total_files"], 9);
    assert_eq!(batch_rep["succeeded"], 9);
}

#[test]
fn e2e_corrupted_files_exit_nonzero_without_panics() {
    let tmp = TempDir::new("corrupted");
    let dir = tmp.path();

    let bad_files: &[(&str, &[u8])] = &[
        (
            "broken.pdf",
            b"%PDF-1.7\nthis is not a real pdf stream\x00\xff",
        ),
        ("broken.docx", b"PK\x03\x04truncated_zip_garbage"),
        ("broken.xlsx", b"not an excel archive at all"),
        ("broken.pptx", b"PK\x03\x04\x14\x00\x00\x00corrupt"),
        ("empty.pdf", b""),
    ];

    for (name, bytes) in bad_files {
        let path = dir.join(name);
        fs::write(&path, bytes).unwrap();
        let out = run_markdesk(&["convert", path.to_str().unwrap()]);
        assert!(
            !out.status.success(),
            "expected non-zero exit for corrupted fixture {name}"
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !stderr.contains("panicked at"),
            "unexpected panic on {name}: {stderr}"
        );
        assert!(
            stderr.contains("Error:"),
            "expected clean error message on stderr for {name}, got: {stderr}"
        );
    }
}

#[test]
fn e2e_redact_pii_sanitizes_html_metadata_and_labelled_cccd() {
    let tmp = TempDir::new("redact");
    let html_path = tmp.path().join("meta.html");
    fs::write(
        &html_path,
        "<!doctype html><html><head><title>Contact title@example.com</title>\
         <meta name=\"author\" content=\"author@example.com\"></head>\
         <body><p>Body body@example.com</p></body></html>",
    )
    .unwrap();

    let plain = run_markdesk(&["convert", html_path.to_str().unwrap(), "--frontmatter"]);
    assert!(plain.status.success());
    let plain_out = String::from_utf8_lossy(&plain.stdout);
    assert!(plain_out.contains("title@example.com"));
    assert!(plain_out.contains("author@example.com"));

    let redacted = run_markdesk(&[
        "convert",
        html_path.to_str().unwrap(),
        "--frontmatter",
        "--redact-pii",
    ]);
    assert!(redacted.status.success());
    let redacted_out = String::from_utf8_lossy(&redacted.stdout);
    assert!(!redacted_out.contains("title@example.com"));
    assert!(!redacted_out.contains("author@example.com"));
    assert!(!redacted_out.contains("body@example.com"));
    assert!(redacted_out.contains("[REDACTED_EMAIL]"));

    let table_path = tmp.path().join("ids.html");
    fs::write(
        &table_path,
        "<!doctype html><html><body>\
         <table><tr><th>Name</th><th>CCCD</th><th>Invoice</th></tr>\
         <tr><td>An</td><td>079095012345</td><td>123456789012</td></tr></table>\
         </body></html>",
    )
    .unwrap();
    let table = run_markdesk(&["convert", table_path.to_str().unwrap(), "--redact-pii"]);
    assert!(table.status.success());
    let table_out = String::from_utf8_lossy(&table.stdout);
    assert!(!table_out.contains("079095012345"));
    assert!(table_out.contains("[REDACTED_ID]"));
    assert!(table_out.contains("123456789012"));
}

#[test]
fn e2e_unreadable_html_fails_and_recoverable_malformed_html_succeeds() {
    let tmp = TempDir::new("html-corrupt");
    let unreadable = tmp.path().join("unreadable.html");
    fs::write(&unreadable, b"<html>\0<body>nope</body></html>").unwrap();
    let bad = run_markdesk(&["convert", unreadable.to_str().unwrap()]);
    assert!(!bad.status.success());
    let stderr = String::from_utf8_lossy(&bad.stderr);
    assert!(stderr.contains("Error:"));
    assert!(!stderr.contains("panicked at"));

    let malformed = tmp.path().join("malformed.html");
    fs::write(
        &malformed,
        "<!DOCTYPE html><html lang='vi><head><title>Broken HTML<style>body { color: red; /* unclosed style\n\
         <body><main><h1>Tiêu đề chưa đóng<p>Đoạn văn <b>in đậm <i>nghiêng\
         <table><tr><td>Ô 1<td>Ô 2<tr><td>Thiếu thẻ đóng\
         <script>var x = 'unclosed script tag; if (a < b && c > d) {\
         <a href=\"https://example.com/broken>Liên kết lỗi &invalidEntity; &#xZZZZ;",
    )
    .unwrap();
    let corrupt = run_markdesk(&["convert", malformed.to_str().unwrap()]);
    assert!(
        !corrupt.status.success(),
        "unclosed style/script HTML must fail instead of converting to leftover raw text"
    );
    let corrupt_stderr = String::from_utf8_lossy(&corrupt.stderr);
    assert!(corrupt_stderr.contains("Error:"));
    assert!(!corrupt_stderr.contains("panicked at"));
    assert!(corrupt_stderr.to_lowercase().contains("unclosed"));

    let recoverable = tmp.path().join("recoverable.html");
    fs::write(
        &recoverable,
        "<html><body><h1>Unclosed<p>Paragraph <b>bold<i>mix</tr></table>",
    )
    .unwrap();
    let recovered = run_markdesk(&["convert", recoverable.to_str().unwrap()]);
    assert!(
        recovered.status.success(),
        "recoverable malformed HTML should convert: {}",
        String::from_utf8_lossy(&recovered.stderr)
    );
    let stdout = String::from_utf8_lossy(&recovered.stdout);
    assert!(stdout.contains("Unclosed"));
    assert!(stdout.contains("Paragraph"));
}
