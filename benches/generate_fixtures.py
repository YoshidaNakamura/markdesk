#!/usr/bin/env python3
"""Deterministic multilingual Office & PDF test fixture generator for MarkDesk.

Zero third-party dependencies — uses only the Python 3 standard library
(zipfile, xml.sax.saxutils, csv, zlib, datetime, pathlib, argparse).

Generated fixtures:
  - sample.docx   OOXML Word document (H1-H3, bold/italic, lists, table,
                  hyperlink, Vietnamese diacritics, synthetic PII)
  - sample.xlsx   OOXML Spreadsheet (2 sheets: DoanhThu, NhanSu; Vietnamese
                  headers, numbers, formulas with cached values, dates)
  - sample.pptx   OOXML Presentation (3 ordered slides, titles, bullets,
                  table, bilingual Vietnamese + English speaker notes)
  - sample.pdf    PDF 1.4 with selectable English (Type1 WinAnsi) and
                  Vietnamese Unicode (Type0 Identity-H + ToUnicode CMap)
                  headings and paragraphs across 2 pages
  - sample.odt    OpenDocument Text 1.2 (uncompressed mimetype, manifest,
                  headings, paragraphs, list, table, Vietnamese text)
  - sample.epub   EPUB 3.0 (uncompressed mimetype, container, OPF, nav,
                  2 XHTML chapters with Vietnamese text)
  - sample.html   HTML5 with nav/script/style noise + <main> article
                  (headings, table, links, code block, Vietnamese text)
  - sample.csv    UTF-8 CSV with Vietnamese headers & quoted commas
  - sample.tsv    UTF-8 TSV with Vietnamese headers & quoted commas
  - corrupted/    truncated.docx, invalid.pdf, empty.xlsx, malformed.html
"""

from __future__ import annotations

import argparse
import csv
import datetime as dt
import io
import unicodedata
import zipfile
import zlib
from pathlib import Path
from typing import Iterable, Sequence
from xml.sax.saxutils import escape as xml_escape

FIXED_ZIP_TIME = (2025, 1, 1, 0, 0, 0)

VN_REPORT_TITLE = "Báo cáo tổng kết Quý 4 — Công ty Cổ phần Công nghệ Việt Nam"
SYNTHETIC_PII = {
    "email": "minh.nguyen@example.com",
    "phone": "+84 912 345 678",
    "api_key": "sk-proj-1234567890abcdefghijklmnop",
    "card": "4532-0151-1283-0366",
}


def _write_deterministic_zip(
    dest: Path,
    entries: Sequence[tuple[str, bytes, int]],
) -> None:
    """Write a byte-for-byte deterministic ZIP archive.

    Each entry is (arcname, data_bytes, compress_type).
    """
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, mode="w") as zf:
        for arcname, data, compress_type in entries:
            info = zipfile.ZipInfo(filename=arcname, date_time=FIXED_ZIP_TIME)
            info.compress_type = compress_type
            info.create_system = 3  # Unix
            info.external_attr = 0o644 << 16
            info.extra = b""
            zf.writestr(info, data, compress_type=compress_type)
    dest.write_bytes(buf.getvalue())


def _utf8(text: str) -> bytes:
    return text.encode("utf-8")


# ---------------------------------------------------------------------------
# 1. DOCX (OOXML WordprocessingML)
# ---------------------------------------------------------------------------

def generate_docx(dest: Path) -> bytes:
    content_types = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
  <Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>
  <Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>
</Types>
"""

    root_rels = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>
</Relationships>
"""

    core_props = f"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties"
                   xmlns:dc="http://purl.org/dc/elements/1.1/"
                   xmlns:dcterms="http://purl.org/dc/terms/"
                   xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <dc:title>{xml_escape(VN_REPORT_TITLE)}</dc:title>
  <dc:creator>Nguyễn Văn Minh</dc:creator>
  <dc:language>vi-VN</dc:language>
  <dcterms:created xsi:type="dcterms:W3CDTF">2025-01-01T00:00:00Z</dcterms:created>
  <dcterms:modified xsi:type="dcterms:W3CDTF">2025-01-01T00:00:00Z</dcterms:modified>
</cp:coreProperties>
"""

    doc_rels = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://markdesk.dev/docs" TargetMode="External"/>
</Relationships>
"""

    styles_xml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal">
    <w:name w:val="Normal"/>
    <w:rPr>
      <w:rFonts w:ascii="DejaVu Sans" w:hAnsi="DejaVu Sans" w:cs="DejaVu Sans"/>
      <w:sz w:val="22"/>
    </w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading1">
    <w:name w:val="heading 1"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:outlineLvl w:val="0"/></w:pPr>
    <w:rPr><w:b/><w:sz w:val="36"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading2">
    <w:name w:val="heading 2"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:outlineLvl w:val="1"/></w:pPr>
    <w:rPr><w:b/><w:sz w:val="28"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading3">
    <w:name w:val="heading 3"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:outlineLvl w:val="2"/></w:pPr>
    <w:rPr><w:b/><w:sz w:val="24"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="ListParagraph">
    <w:name w:val="List Paragraph"/>
    <w:basedOn w:val="Normal"/>
  </w:style>
  <w:style w:type="character" w:styleId="Hyperlink">
    <w:name w:val="Hyperlink"/>
    <w:rPr><w:color w:val="0563C1"/><w:u w:val="single"/></w:rPr>
  </w:style>
</w:styles>
"""

    numbering_xml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:abstractNum w:abstractNumId="0">
    <w:lvl w:ilvl="0">
      <w:start w:val="1"/>
      <w:numFmt w:val="bullet"/>
      <w:lvlText w:val="•"/>
      <w:lvlJc w:val="left"/>
    </w:lvl>
    <w:lvl w:ilvl="1">
      <w:start w:val="1"/>
      <w:numFmt w:val="bullet"/>
      <w:lvlText w:val="◦"/>
      <w:lvlJc w:val="left"/>
    </w:lvl>
  </w:abstractNum>
  <w:abstractNum w:abstractNumId="1">
    <w:lvl w:ilvl="0">
      <w:start w:val="1"/>
      <w:numFmt w:val="decimal"/>
      <w:lvlText w:val="%1."/>
      <w:lvlJc w:val="left"/>
    </w:lvl>
  </w:abstractNum>
  <w:num w:numId="1">
    <w:abstractNumId w:val="0"/>
  </w:num>
  <w:num w:numId="2">
    <w:abstractNumId w:val="1"/>
  </w:num>
</w:numbering>
"""

    def tbl_row(cells: Sequence[str], header: bool = False) -> str:
        tr_pr = "<w:trPr><w:tblHeader/></w:trPr>" if header else ""
        tcs = []
        for cell in cells:
            rpr = "<w:rPr><w:b/></w:rPr>" if header else ""
            tcs.append(
                f"<w:tc><w:p><w:r>{rpr}"
                f'<w:t xml:space="preserve">{xml_escape(cell)}</w:t>'
                f"</w:r></w:p></w:tc>"
            )
        return f"<w:tr>{tr_pr}{''.join(tcs)}</w:tr>"

    table_xml = (
        "<w:tbl>"
        "<w:tblPr><w:tblW w:w=\"9000\" w:type=\"dxa\"/></w:tblPr>"
        "<w:tblGrid><w:gridCol w:w=\"2400\"/><w:gridCol w:w=\"2400\"/>"
        "<w:gridCol w:w=\"2100\"/><w:gridCol w:w=\"2100\"/></w:tblGrid>"
        + tbl_row(["Hạng mục", "Phòng ban", "Doanh thu (VND)", "Tăng trưởng"], header=True)
        + tbl_row(["Nền tảng MarkDesk Pro", "Kỹ thuật lõi", "1,850,000,000", "+34.5%"])
        + tbl_row(["Tư vấn triển khai AI/RAG", "Giải pháp doanh nghiệp", "1,120,000,000", "+28.0%"])
        + tbl_row(["Hỗ trợ & Đào tạo nội bộ", "Dịch vụ khách hàng", "480,000,000", "+15.2%"])
        + "</w:tbl>"
    )

    document_xml = f"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <w:body>
    <w:p>
      <w:pPr><w:pStyle w:val="Heading1"/></w:pPr>
      <w:r><w:t>{xml_escape(VN_REPORT_TITLE)}</w:t></w:r>
    </w:p>
    <w:p>
      <w:r><w:t xml:space="preserve">Trong Quý 4, đội ngũ kỹ thuật đã hoàn tất lộ trình chuyển đổi tài liệu </w:t></w:r>
      <w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">thuần Rust không phụ thuộc Python</w:t></w:r>
      <w:r><w:t xml:space="preserve"> với hiệu năng xử lý vượt trội và </w:t></w:r>
      <w:r><w:rPr><w:i/></w:rPr><w:t xml:space="preserve">bảo toàn trọn vẹn dấu tiếng Việt</w:t></w:r>
      <w:r><w:t xml:space="preserve">. Chi tiết tài liệu kỹ thuật được công bố tại </w:t></w:r>
      <w:hyperlink r:id="rId3">
        <w:r><w:rPr><w:rStyle w:val="Hyperlink"/></w:rPr><w:t>Tài liệu MarkDesk</w:t></w:r>
      </w:hyperlink>
      <w:r><w:t>.</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="Heading2"/></w:pPr>
      <w:r><w:t>1. Kết quả nổi bật &amp; Điểm nhấn kỹ thuật</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="ListParagraph"/><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr>
      <w:r><w:t>Giảm thời gian khởi động CLI xuống dưới 10 mili-giây trên Linux, macOS và Windows.</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="ListParagraph"/><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr>
      <w:r><w:t>Hỗ trợ đồng thời 9 định dạng tài liệu văn phòng: DOCX, XLSX, PPTX, PDF, ODT, EPUB, HTML, CSV và TSV.</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="ListParagraph"/><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr>
      <w:r><w:t>Tích hợp bộ che dữ liệu nhạy cảm ngoại tuyến (PII Redaction) trước khi đưa vào mô hình LLM.</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="Heading3"/></w:pPr>
      <w:r><w:t>1.1 Quy trình triển khai theo 3 bước</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="ListParagraph"/><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr>
      <w:r><w:t>Nhận diện định dạng bằng magic bytes kết hợp phần mở rộng tệp tin.</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="ListParagraph"/><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr>
      <w:r><w:t>Chuyển đổi cấu trúc tiêu đề, bảng biểu và danh sách sang Markdown chuẩn AI/RAG.</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="ListParagraph"/><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr>
      <w:r><w:t>Chia đoạn theo ranh giới tiêu đề, ước lượng token và che thông tin cá nhân.</w:t></w:r>
    </w:p>
    <w:p>
      <w:pPr><w:pStyle w:val="Heading2"/></w:pPr>
      <w:r><w:t>2. Bảng tổng hợp doanh thu theo mảng kinh doanh</w:t></w:r>
    </w:p>
    {table_xml}
    <w:p>
      <w:pPr><w:pStyle w:val="Heading2"/></w:pPr>
      <w:r><w:t>3. Thông tin liên hệ &amp; Mẫu dữ liệu nhạy cảm kiểm thử (Synthetic PII)</w:t></w:r>
    </w:p>
    <w:p>
      <w:r><w:rPr><w:b/><w:i/></w:rPr><w:t>Lưu ý: </w:t></w:r>
      <w:r><w:t xml:space="preserve">Toàn bộ thông tin dưới đây là dữ liệu giả lập phục vụ kiểm thử bộ lọc PII ngoại tuyến.</w:t></w:r>
    </w:p>
    <w:p>
      <w:r><w:t xml:space="preserve">Người phụ trách: Nguyễn Văn Minh — Email: {xml_escape(SYNTHETIC_PII["email"])}</w:t></w:r>
    </w:p>
    <w:p>
      <w:r><w:t xml:space="preserve">Điện thoại liên hệ (VN): {xml_escape(SYNTHETIC_PII["phone"])}</w:t></w:r>
    </w:p>
    <w:p>
      <w:r><w:t xml:space="preserve">Khóa API thử nghiệm: {xml_escape(SYNTHETIC_PII["api_key"])}</w:t></w:r>
    </w:p>
    <w:p>
      <w:r><w:t xml:space="preserve">Số thẻ thanh toán giả lập: {xml_escape(SYNTHETIC_PII["card"])}</w:t></w:r>
    </w:p>
    <w:sectPr>
      <w:pgSz w:w="11906" w:h="16838"/>
      <w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/>
    </w:sectPr>
  </w:body>
</w:document>
"""

    entries = [
        ("[Content_Types].xml", _utf8(content_types), zipfile.ZIP_DEFLATED),
        ("_rels/.rels", _utf8(root_rels), zipfile.ZIP_DEFLATED),
        ("docProps/core.xml", _utf8(core_props), zipfile.ZIP_DEFLATED),
        ("word/_rels/document.xml.rels", _utf8(doc_rels), zipfile.ZIP_DEFLATED),
        ("word/styles.xml", _utf8(styles_xml), zipfile.ZIP_DEFLATED),
        ("word/numbering.xml", _utf8(numbering_xml), zipfile.ZIP_DEFLATED),
        ("word/document.xml", _utf8(document_xml), zipfile.ZIP_DEFLATED),
    ]
    _write_deterministic_zip(dest, entries)
    return dest.read_bytes()


# ---------------------------------------------------------------------------
# 2. XLSX (OOXML SpreadsheetML)
# ---------------------------------------------------------------------------

def _excel_serial_date(year: int, month: int, day: int) -> int:
    """Convert date to Excel 1900 date-system serial number (accounting for 1900 leap bug)."""
    epoch = dt.date(1899, 12, 30)
    return (dt.date(year, month, day) - epoch).days


def _col_letter(col_idx: int) -> str:
    """1-based column index to Excel column letters (1 -> A, 26 -> Z, 27 -> AA)."""
    out = []
    n = col_idx
    while n > 0:
        n, rem = divmod(n - 1, 26)
        out.append(chr(ord("A") + rem))
    return "".join(reversed(out))


def generate_xlsx(dest: Path) -> bytes:
    shared_strings: list[str] = []
    shared_index: dict[str, int] = {}

    def sst(text: str) -> int:
        idx = shared_index.get(text)
        if idx is None:
            idx = len(shared_strings)
            shared_strings.append(text)
            shared_index[text] = idx
        return idx

    def build_sheet(rows: Sequence[Sequence[tuple]]) -> str:
        """Each cell tuple:
        ('s', text, style_id)
        ('n', number, style_id)
        ('d', (y, m, d), style_id)
        ('f', formula_str, cached_value, style_id)
        """
        max_row = len(rows)
        max_col = max((len(r) for r in rows), default=1)
        dim = f"A1:{_col_letter(max_col)}{max_row}"
        row_xmls = []
        for r_idx, row in enumerate(rows, start=1):
            cell_xmls = []
            for c_idx, cell in enumerate(row, start=1):
                ref = f"{_col_letter(c_idx)}{r_idx}"
                kind = cell[0]
                if kind == "s":
                    _, text, style = cell
                    si = sst(text)
                    cell_xmls.append(f'<c r="{ref}" s="{style}" t="s"><v>{si}</v></c>')
                elif kind == "n":
                    _, val, style = cell
                    cell_xmls.append(f'<c r="{ref}" s="{style}"><v>{val}</v></c>')
                elif kind == "d":
                    _, (y, m, d), style = cell
                    serial = _excel_serial_date(y, m, d)
                    cell_xmls.append(f'<c r="{ref}" s="{style}"><v>{serial}</v></c>')
                elif kind == "f":
                    _, formula, cached, style = cell
                    cell_xmls.append(
                        f'<c r="{ref}" s="{style}"><f>{xml_escape(formula)}</f><v>{cached}</v></c>'
                    )
                else:
                    raise ValueError(f"Unknown cell kind: {kind}")
            row_xmls.append(f'<row r="{r_idx}">{"".join(cell_xmls)}</row>')

        return (
            '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
            '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">\n'
            f'  <dimension ref="{dim}"/>\n'
            "  <sheetViews><sheetView tabSelected=\"1\" workbookViewId=\"0\"/></sheetViews>\n"
            f'  <sheetData>{"".join(row_xmls)}</sheetData>\n'
            "</worksheet>\n"
        )

    # Style indices in xl/styles.xml:
    # 0 = General, 1 = Date (yyyy-mm-dd, numFmtId 164), 2 = Header bold, 3 = Integer (#,##0)
    doanh_thu_rows = [
        [
            ("s", "Tháng", 2),
            ("s", "Ngày chốt sổ", 2),
            ("s", "Sản phẩm / Dịch vụ", 2),
            ("s", "Số lượng", 2),
            ("s", "Đơn giá (VND)", 2),
            ("s", "Thành tiền (VND)", 2),
        ],
        [
            ("s", "Tháng 10/2024", 0),
            ("d", (2024, 10, 31), 1),
            ("s", "Giấy phép MarkDesk Enterprise", 0),
            ("n", 12, 3),
            ("n", 45000000, 3),
            ("f", "D2*E2", 540000000, 3),
        ],
        [
            ("s", "Tháng 11/2024", 0),
            ("d", (2024, 11, 30), 1),
            ("s", "Gói tích hợp AI/RAG nội bộ", 0),
            ("n", 8, 3),
            ("n", 75000000, 3),
            ("f", "D3*E3", 600000000, 3),
        ],
        [
            ("s", "Tháng 12/2024", 0),
            ("d", (2024, 12, 31), 1),
            ("s", "Giấy phép MarkDesk Enterprise", 0),
            ("n", 15, 3),
            ("n", 45000000, 3),
            ("f", "D4*E4", 675000000, 3),
        ],
        [
            ("s", "Tháng 12/2024", 0),
            ("d", (2024, 12, 31), 1),
            ("s", "Đào tạo chuyển đổi số tài liệu", 0),
            ("n", 6, 3),
            ("n", 25000000, 3),
            ("f", "D5*E5", 150000000, 3),
        ],
        [
            ("s", "Tổng cộng Quý 4", 2),
            ("s", "", 0),
            ("s", "Tất cả danh mục", 0),
            ("f", "SUM(D2:D5)", 41, 3),
            ("s", "", 0),
            ("f", "SUM(F2:F5)", 1965000000, 3),
        ],
    ]

    nhan_su_rows = [
        [
            ("s", "Mã NV", 2),
            ("s", "Họ và tên", 2),
            ("s", "Phòng ban", 2),
            ("s", "Ngày vào làm", 2),
            ("s", "Lương cơ bản (VND)", 2),
            ("s", "Thưởng Quý 4 (VND)", 2),
            ("s", "Tổng thu nhập (VND)", 2),
        ],
        [
            ("s", "NV-001", 0),
            ("s", "Nguyễn Văn Minh", 0),
            ("s", "Kỹ thuật Rust", 0),
            ("d", (2022, 3, 15), 1),
            ("n", 42000000, 3),
            ("n", 18000000, 3),
            ("f", "E2+F2", 60000000, 3),
        ],
        [
            ("s", "NV-002", 0),
            ("s", "Trần Thị Thu Hương", 0),
            ("s", "Sản phẩm & Thiết kế", 0),
            ("d", (2023, 1, 10), 1),
            ("n", 36000000, 3),
            ("n", 14000000, 3),
            ("f", "E3+F3", 50000000, 3),
        ],
        [
            ("s", "NV-003", 0),
            ("s", "Lê Hoàng Đức Anh", 0),
            ("s", "AI & Xử lý ngôn ngữ", 0),
            ("d", (2023, 7, 1), 1),
            ("n", 45000000, 3),
            ("n", 20000000, 3),
            ("f", "E4+F4", 65000000, 3),
        ],
        [
            ("s", "NV-004", 0),
            ("s", "Phạm Ngọc Quỳnh Trang", 0),
            ("s", "Kiểm thử & Chất lượng", 0),
            ("d", (2024, 2, 20), 1),
            ("n", 30000000, 3),
            ("n", 10000000, 3),
            ("f", "E5+F5", 40000000, 3),
        ],
        [
            ("s", "TỔNG", 2),
            ("s", "4 nhân sự chủ chốt", 0),
            ("s", "Khối Công nghệ", 0),
            ("s", "", 0),
            ("f", "SUM(E2:E5)", 153000000, 3),
            ("f", "SUM(F2:F5)", 62000000, 3),
            ("f", "SUM(G2:G5)", 215000000, 3),
        ],
    ]

    sheet1_xml = build_sheet(doanh_thu_rows)
    sheet2_xml = build_sheet(nhan_su_rows)

    sst_items = "".join(
        f'<si><t xml:space="preserve">{xml_escape(s)}</t></si>' for s in shared_strings
    )
    shared_strings_xml = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
        '<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" '
        f'count="{len(shared_strings)}" uniqueCount="{len(shared_strings)}">'
        f"{sst_items}</sst>\n"
    )

    content_types = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
  <Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
  <Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>
  <Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>
  <Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>
</Types>
"""

    root_rels = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>
</Relationships>
"""

    core_props = f"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties"
                   xmlns:dc="http://purl.org/dc/elements/1.1/"
                   xmlns:dcterms="http://purl.org/dc/terms/"
                   xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <dc:title>{xml_escape(VN_REPORT_TITLE)} — Dữ liệu Tài chính &amp; Nhân sự</dc:title>
  <dc:creator>Phòng Tài chính — Kế toán</dc:creator>
  <dcterms:created xsi:type="dcterms:W3CDTF">2025-01-01T00:00:00Z</dcterms:created>
</cp:coreProperties>
"""

    workbook_xml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"
          xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets>
    <sheet name="DoanhThu" sheetId="1" r:id="rId1"/>
    <sheet name="NhanSu" sheetId="2" r:id="rId2"/>
  </sheets>
</workbook>
"""

    workbook_rels = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
  <Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>
</Relationships>
"""

    styles_xml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <numFmts count="1">
    <numFmt numFmtId="164" formatCode="yyyy-mm-dd"/>
  </numFmts>
  <fonts count="2">
    <font><sz val="11"/><name val="DejaVu Sans"/></font>
    <font><b/><sz val="11"/><name val="DejaVu Sans"/></font>
  </fonts>
  <fills count="2">
    <fill><patternFill patternType="none"/></fill>
    <fill><patternFill patternType="gray125"/></fill>
  </fills>
  <borders count="1">
    <border><left/><right/><top/><bottom/><diagonal/></border>
  </borders>
  <cellStyleXfs count="1">
    <xf numFmtId="0" fontId="0" fillId="0" borderId="0"/>
  </cellStyleXfs>
  <cellXfs count="4">
    <xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>
    <xf numFmtId="164" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>
    <xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/>
    <xf numFmtId="3" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>
  </cellXfs>
</styleSheet>
"""

    entries = [
        ("[Content_Types].xml", _utf8(content_types), zipfile.ZIP_DEFLATED),
        ("_rels/.rels", _utf8(root_rels), zipfile.ZIP_DEFLATED),
        ("docProps/core.xml", _utf8(core_props), zipfile.ZIP_DEFLATED),
        ("xl/workbook.xml", _utf8(workbook_xml), zipfile.ZIP_DEFLATED),
        ("xl/_rels/workbook.xml.rels", _utf8(workbook_rels), zipfile.ZIP_DEFLATED),
        ("xl/styles.xml", _utf8(styles_xml), zipfile.ZIP_DEFLATED),
        ("xl/sharedStrings.xml", _utf8(shared_strings_xml), zipfile.ZIP_DEFLATED),
        ("xl/worksheets/sheet1.xml", _utf8(sheet1_xml), zipfile.ZIP_DEFLATED),
        ("xl/worksheets/sheet2.xml", _utf8(sheet2_xml), zipfile.ZIP_DEFLATED),
    ]
    _write_deterministic_zip(dest, entries)
    return dest.read_bytes()


# ---------------------------------------------------------------------------
# 3. PPTX (OOXML PresentationML)
# ---------------------------------------------------------------------------

def _pptx_text_shape(
    sp_id: int,
    name: str,
    ph_type: str,
    paragraphs: Sequence[str],
    bullet: bool = False,
) -> str:
    p_xmls = []
    for text in paragraphs:
        ppr = '<a:pPr><a:buChar char="•"/></a:pPr>' if bullet else "<a:pPr/>"
        p_xmls.append(
            f"<a:p>{ppr}<a:r><a:rPr lang=\"vi-VN\" dirty=\"0\"/>"
            f"<a:t>{xml_escape(text)}</a:t></a:r></a:p>"
        )
    return f"""    <p:sp>
      <p:nvSpPr>
        <p:cNvPr id="{sp_id}" name="{xml_escape(name)}"/>
        <p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>
        <p:nvPr><p:ph type="{ph_type}"/></p:nvPr>
      </p:nvSpPr>
      <p:spPr/>
      <p:txBody>
        <a:bodyPr/>
        <a:lstStyle/>
        {"".join(p_xmls)}
      </p:txBody>
    </p:sp>"""


def _pptx_table(sp_id: int, rows: Sequence[Sequence[str]]) -> str:
    col_count = len(rows[0])
    grid_cols = "".join('<a:gridCol w="2200000"/>' for _ in range(col_count))
    tr_xmls = []
    for r_idx, row in enumerate(rows):
        tc_xmls = []
        for cell in row:
            bold_attr = ' b="1"' if r_idx == 0 else ""
            tc_xmls.append(
                "<a:tc><a:txBody><a:bodyPr/><a:lstStyle/>"
                f'<a:p><a:r><a:rPr lang="vi-VN"{bold_attr}/><a:t>{xml_escape(cell)}</a:t></a:r></a:p>'
                "</a:txBody><a:tcPr/></a:tc>"
            )
        tr_xmls.append(f'<a:tr h="370840">{"".join(tc_xmls)}</a:tr>')
    return f"""    <p:graphicFrame>
      <p:nvGraphicFramePr>
        <p:cNvPr id="{sp_id}" name="Metrics Table"/>
        <p:cNvGraphicFramePr><a:graphicFrameLocks noGrp="1"/></p:cNvGraphicFramePr>
        <p:nvPr/>
      </p:nvGraphicFramePr>
      <p:xfrm><a:off x="685800" y="1828800"/><a:ext cx="8800000" cy="2000000"/></p:xfrm>
      <a:graphic>
        <a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table">
          <a:tbl>
            <a:tblPr firstRow="1" bandRow="1"/>
            <a:tblGrid>{grid_cols}</a:tblGrid>
            {"".join(tr_xmls)}
          </a:tbl>
        </a:graphicData>
      </a:graphic>
    </p:graphicFrame>"""


def _pptx_slide(shapes_xml: str) -> str:
    return f"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
       xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
       xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld>
    <p:spTree>
      <p:nvGrpSpPr>
        <p:cNvPr id="1" name=""/>
        <p:cNvGrpSpPr/>
        <p:nvPr/>
      </p:nvGrpSpPr>
      <p:grpSpPr/>
{shapes_xml}
    </p:spTree>
  </p:cSld>
</p:sld>
"""


def _pptx_notes_slide(note_paragraphs: Sequence[str]) -> str:
    p_xml = "".join(
        f'<a:p><a:r><a:rPr lang="vi-VN"/><a:t>{xml_escape(t)}</a:t></a:r></a:p>'
        for t in note_paragraphs
    )
    return f"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:notes xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
         xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
         xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld>
    <p:spTree>
      <p:nvGrpSpPr>
        <p:cNvPr id="1" name=""/>
        <p:cNvGrpSpPr/>
        <p:nvPr/>
      </p:nvGrpSpPr>
      <p:grpSpPr/>
      <p:sp>
        <p:nvSpPr>
          <p:cNvPr id="2" name="Notes Placeholder"/>
          <p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>
          <p:nvPr><p:ph type="body" idx="1"/></p:nvPr>
        </p:nvSpPr>
        <p:spPr/>
        <p:txBody>
          <a:bodyPr/>
          <a:lstStyle/>
          {p_xml}
        </p:txBody>
      </p:sp>
    </p:spTree>
  </p:cSld>
</p:notes>
"""


def generate_pptx(dest: Path) -> bytes:
    content_types = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>
  <Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>
  <Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>
  <Override PartName="/ppt/notesMasters/notesMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml"/>
  <Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>
  <Override PartName="/ppt/slides/slide1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>
  <Override PartName="/ppt/slides/slide2.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>
  <Override PartName="/ppt/slides/slide3.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>
  <Override PartName="/ppt/notesSlides/notesSlide1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml"/>
  <Override PartName="/ppt/notesSlides/notesSlide2.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml"/>
  <Override PartName="/ppt/notesSlides/notesSlide3.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml"/>
  <Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>
</Types>
"""

    root_rels = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>
</Relationships>
"""

    core_props = f"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties"
                   xmlns:dc="http://purl.org/dc/elements/1.1/"
                   xmlns:dcterms="http://purl.org/dc/terms/"
                   xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <dc:title>MarkDesk Q4 Review — {xml_escape(VN_REPORT_TITLE)}</dc:title>
  <dc:creator>MarkDesk Engineering Team</dc:creator>
  <dcterms:created xsi:type="dcterms:W3CDTF">2025-01-01T00:00:00Z</dcterms:created>
</cp:coreProperties>
"""

    presentation_xml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
                xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
                xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:sldMasterIdLst>
    <p:sldMasterId id="2147483648" r:id="rId1"/>
  </p:sldMasterIdLst>
  <p:notesMasterIdLst>
    <p:notesMasterId r:id="rId5"/>
  </p:notesMasterIdLst>
  <p:sldIdLst>
    <p:sldId id="256" r:id="rId2"/>
    <p:sldId id="257" r:id="rId3"/>
    <p:sldId id="258" r:id="rId4"/>
  </p:sldIdLst>
  <p:sldSz cx="9144000" cy="6858000" type="screen4x3"/>
  <p:notesSz cx="6858000" cy="9144000"/>
</p:presentation>
"""

    pres_rels = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide2.xml"/>
  <Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide3.xml"/>
  <Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster" Target="notesMasters/notesMaster1.xml"/>
</Relationships>
"""

    slide_master_xml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
             xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
             xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld>
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr/>
    </p:spTree>
  </p:cSld>
  <p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
  <p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst>
</p:sldMaster>
"""

    slide_master_rels = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>
</Relationships>
"""

    slide_layout_xml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
             xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
             xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="obj">
  <p:cSld name="Title and Content">
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr/>
    </p:spTree>
  </p:cSld>
</p:sldLayout>
"""

    slide_layout_rels = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>
</Relationships>
"""

    notes_master_xml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:notesMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
               xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
               xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld>
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr/>
    </p:spTree>
  </p:cSld>
  <p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
</p:notesMaster>
"""

    notes_master_rels = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>
</Relationships>
"""

    theme_xml = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="MarkDesk Theme">
  <a:themeElements>
    <a:clrScheme name="MarkDesk">
      <a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1>
      <a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1>
      <a:dk2><a:srgbClr val="1F2937"/></a:dk2>
      <a:lt2><a:srgbClr val="F3F4F6"/></a:lt2>
      <a:accent1><a:srgbClr val="2563EB"/></a:accent1>
      <a:accent2><a:srgbClr val="10B981"/></a:accent2>
      <a:accent3><a:srgbClr val="F59E0B"/></a:accent3>
      <a:accent4><a:srgbClr val="EF4444"/></a:accent4>
      <a:accent5><a:srgbClr val="8B5CF6"/></a:accent5>
      <a:accent6><a:srgbClr val="06B6D4"/></a:accent6>
      <a:hlink><a:srgbClr val="2563EB"/></a:hlink>
      <a:folHlink><a:srgbClr val="7C3AED"/></a:folHlink>
    </a:clrScheme>
    <a:fontScheme name="MarkDesk">
      <a:majorFont><a:latin typeface="DejaVu Sans"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont>
      <a:minorFont><a:latin typeface="DejaVu Sans"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont>
    </a:fontScheme>
    <a:fmtScheme name="MarkDesk">
      <a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst>
      <a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst>
      <a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>
      <a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst>
    </a:fmtScheme>
  </a:themeElements>
</a:theme>
"""

    slide1 = _pptx_slide(
        _pptx_text_shape(
            2, "Title 1", "ctrTitle",
            ["MarkDesk — Pure-Rust Office & PDF Workbench"],
        )
        + "\n"
        + _pptx_text_shape(
            3, "Subtitle 2", "subTitle",
            [
                VN_REPORT_TITLE,
                "Single-binary Desktop GUI + Multi-threaded CLI + stdio MCP Server",
            ],
        )
    )
    notes1 = _pptx_notes_slide([
        "Ghi chú diễn giả (Slide 1): Giới thiệu mục tiêu thay thế công cụ nặng Python bằng 1 file thực thi Rust duy nhất.",
        "Speaker Note: Emphasize offline execution, zero runtime dependencies, and full Vietnamese Unicode support.",
    ])

    slide2 = _pptx_slide(
        _pptx_text_shape(
            2, "Title 1", "title",
            ["Kiến trúc cốt lõi & Tính năng AI/RAG (Core Architecture)"],
        )
        + "\n"
        + _pptx_text_shape(
            3, "Content Placeholder 2", "body",
            [
                "Nhận diện định dạng bằng magic bytes kết hợp phần mở rộng file.",
                "Heading-aware RAG chunking with instant token counting and YAML frontmatter.",
                "Che dữ liệu nhạy cảm ngoại tuyến (Offline PII Redaction: email, SĐT, API key, số thẻ).",
                "Xử lý hàng loạt đa luồng bằng rayon giúp tận dụng toàn bộ nhân CPU.",
            ],
            bullet=True,
        )
    )
    notes2 = _pptx_notes_slide([
        "Ghi chú diễn giả (Slide 2): Trình bày luồng dữ liệu từ markdesk-core tới GUI, CLI và MCP Server.",
        "Speaker Note: Highlight that markdesk-core has zero GUI dependencies so it can be embedded as a library.",
    ])

    slide3 = _pptx_slide(
        _pptx_text_shape(
            2, "Title 1", "title",
            ["Tổng hợp hỗ trợ định dạng & Chỉ số Quý 4 (Format Matrix)"],
        )
        + "\n"
        + _pptx_table(
            3,
            [
                ["Định dạng (Format)", "Engine thuần Rust", "Tiếng Việt / Unicode", "Trạng thái"],
                ["DOCX / PPTX / ODT", "zip + quick-xml", "Đầy đủ (Full)", "Sẵn sàng"],
                ["XLSX / XLS / ODS", "calamine", "Đầy đủ (Full)", "Sẵn sàng"],
                ["PDF", "pdf_oxide", "ToUnicode / Identity-H", "Sẵn sàng"],
                ["EPUB / HTML / CSV", "quick-xml + html", "UTF-8 nguyên bản", "Sẵn sàng"],
            ],
        )
        + "\n"
        + _pptx_text_shape(
            4, "Takeaway 3", "body",
            ["Kết luận: Sẵn sàng phát hành v0.1.0 đa nền tảng qua GitHub Actions."],
            bullet=True,
        )
    )
    notes3 = _pptx_notes_slide([
        "Ghi chú diễn giả (Slide 3): Nhấn mạnh kết quả benchmark thực đo so với Python markitdown.",
        "Speaker Note: Remind audience that every format is covered by deterministic automated test fixtures.",
    ])

    def slide_rels(n: int) -> str:
        return f"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide{n}.xml"/>
</Relationships>
"""

    def notes_rels(n: int) -> str:
        return f"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster" Target="../notesMasters/notesMaster1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="../slides/slide{n}.xml"/>
</Relationships>
"""

    entries = [
        ("[Content_Types].xml", _utf8(content_types), zipfile.ZIP_DEFLATED),
        ("_rels/.rels", _utf8(root_rels), zipfile.ZIP_DEFLATED),
        ("docProps/core.xml", _utf8(core_props), zipfile.ZIP_DEFLATED),
        ("ppt/presentation.xml", _utf8(presentation_xml), zipfile.ZIP_DEFLATED),
        ("ppt/_rels/presentation.xml.rels", _utf8(pres_rels), zipfile.ZIP_DEFLATED),
        ("ppt/slideMasters/slideMaster1.xml", _utf8(slide_master_xml), zipfile.ZIP_DEFLATED),
        ("ppt/slideMasters/_rels/slideMaster1.xml.rels", _utf8(slide_master_rels), zipfile.ZIP_DEFLATED),
        ("ppt/slideLayouts/slideLayout1.xml", _utf8(slide_layout_xml), zipfile.ZIP_DEFLATED),
        ("ppt/slideLayouts/_rels/slideLayout1.xml.rels", _utf8(slide_layout_rels), zipfile.ZIP_DEFLATED),
        ("ppt/notesMasters/notesMaster1.xml", _utf8(notes_master_xml), zipfile.ZIP_DEFLATED),
        ("ppt/notesMasters/_rels/notesMaster1.xml.rels", _utf8(notes_master_rels), zipfile.ZIP_DEFLATED),
        ("ppt/theme/theme1.xml", _utf8(theme_xml), zipfile.ZIP_DEFLATED),
        ("ppt/slides/slide1.xml", _utf8(slide1), zipfile.ZIP_DEFLATED),
        ("ppt/slides/slide2.xml", _utf8(slide2), zipfile.ZIP_DEFLATED),
        ("ppt/slides/slide3.xml", _utf8(slide3), zipfile.ZIP_DEFLATED),
        ("ppt/slides/_rels/slide1.xml.rels", _utf8(slide_rels(1)), zipfile.ZIP_DEFLATED),
        ("ppt/slides/_rels/slide2.xml.rels", _utf8(slide_rels(2)), zipfile.ZIP_DEFLATED),
        ("ppt/slides/_rels/slide3.xml.rels", _utf8(slide_rels(3)), zipfile.ZIP_DEFLATED),
        ("ppt/notesSlides/notesSlide1.xml", _utf8(notes1), zipfile.ZIP_DEFLATED),
        ("ppt/notesSlides/notesSlide2.xml", _utf8(notes2), zipfile.ZIP_DEFLATED),
        ("ppt/notesSlides/notesSlide3.xml", _utf8(notes3), zipfile.ZIP_DEFLATED),
        ("ppt/notesSlides/_rels/notesSlide1.xml.rels", _utf8(notes_rels(1)), zipfile.ZIP_DEFLATED),
        ("ppt/notesSlides/_rels/notesSlide2.xml.rels", _utf8(notes_rels(2)), zipfile.ZIP_DEFLATED),
        ("ppt/notesSlides/_rels/notesSlide3.xml.rels", _utf8(notes_rels(3)), zipfile.ZIP_DEFLATED),
    ]
    _write_deterministic_zip(dest, entries)
    return dest.read_bytes()


# ---------------------------------------------------------------------------
# 4. PDF 1.4 (Type1 WinAnsi + Type0 Identity-H with ToUnicode CMap)
# ---------------------------------------------------------------------------

def _pdf_escape_winansi(text: str) -> str:
    """Escape ASCII/WinAnsi literal string for PDF parentheses (...)."""
    out = []
    for ch in text:
        if ch == "\\":
            out.append("\\\\")
        elif ch == "(":
            out.append("\\(")
        elif ch == ")":
            out.append("\\)")
        else:
            out.append(ch)
    return "".join(out)


def _pdf_encode_identity_h(text: str) -> str:
    """Encode BMP Unicode string as PDF Identity-H 2-byte big-endian hex string."""
    nfc = unicodedata.normalize("NFC", text)
    return "<" + "".join(f"{ord(ch):04X}" for ch in nfc) + ">"


def _glyph_width_1000(cp: int) -> int:
    """Reasonable Helvetica/DejaVu-like advance width in 1000-unit em space."""
    if cp == 0x20:
        return 278
    ch = chr(cp)
    base = unicodedata.normalize("NFD", ch)[0]
    if base in "ilIjt1!.,;:'|":
        return 278
    if base in "fr()-/\\[]":
        return 333
    if base in "mwMW—–":
        return 833
    if base.isupper():
        return 667
    if base.isdigit():
        return 556
    return 556


def _build_tounicode_cmap(codepoints: Iterable[int]) -> bytes:
    """Build a PDF spec-compliant ToUnicode CMap (<=100 entries per beginbfchar)."""
    cps = sorted(set(codepoints))
    blocks: list[str] = []
    for i in range(0, len(cps), 100):
        chunk = cps[i : i + 100]
        lines = [f"{len(chunk)} beginbfchar"]
        for cp in chunk:
            lines.append(f"<{cp:04X}> <{cp:04X}>")
        lines.append("endbfchar")
        blocks.append("\n".join(lines))

    cmap = (
        "/CIDInit /ProcSet findresource begin\n"
        "12 dict begin\n"
        "begincmap\n"
        "/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n"
        "/CMapName /Adobe-Identity-UCS def\n"
        "/CMapType 2 def\n"
        "1 begincodespacerange\n"
        "<0000> <FFFF>\n"
        "endcodespacerange\n"
        + "\n".join(blocks)
        + "\nendcmap\n"
        "CMapName currentdict /CMap defineresource pop\n"
        "end\n"
        "end\n"
    )
    return cmap.encode("ascii")


def _build_cid_widths_array(codepoints: Iterable[int]) -> str:
    """Build PDF CIDFont /W array for accurate word spacing during extraction."""
    parts = [f"{cp} [{_glyph_width_1000(cp)}]" for cp in sorted(set(codepoints))]
    return "[ " + " ".join(parts) + " ]"


def generate_pdf(dest: Path) -> bytes:
    """Generate a valid 2-page PDF 1.4 document with selectable English & Vietnamese text.

    Fonts:
      /F1  Type1 Helvetica-Bold (WinAnsiEncoding) — English headings
      /F2  Type1 Helvetica      (WinAnsiEncoding) — English body paragraphs
      /F3  Type0 DejaVuSans     (Identity-H + ToUnicode) — Vietnamese body
      /F4  Type0 DejaVuSans-Bold(Identity-H + ToUnicode) — Vietnamese headings
    """
    # Each line item: (font_name, font_size, y_pos, text, is_unicode)
    page1_lines = [
        ("F1", 20, 750, "MarkDesk Technical Overview & Q4 Benchmark Report", False),
        ("F2", 11, 722, "Pure-Rust Office and PDF to Markdown Workbench for AI and RAG Pipelines.", False),
        ("F2", 11, 706, "Zero Python runtime required. Single native binary for Linux, macOS, and Windows.", False),
        ("F1", 14, 674, "1. Executive Summary", False),
        ("F2", 11, 652, "MarkDesk converts DOCX, XLSX, PPTX, PDF, ODT, EPUB, HTML, CSV, and TSV into", False),
        ("F2", 11, 636, "clean Markdown and structured JSON with YAML frontmatter, heading-aware chunking,", False),
        ("F2", 11, 620, "token estimation, and offline PII redaction before sending documents to LLMs.", False),
        ("F1", 14, 588, "2. Multilingual Unicode & Vietnamese Extraction", False),
        ("F4", 15, 560, VN_REPORT_TITLE, True),
        ("F3", 11, 536, "Hệ thống chuyển đổi tài liệu thuần Rust hỗ trợ trọn vẹn bảng mã Unicode tiếng Việt.", True),
        ("F3", 11, 520, "Các ký tự có dấu như ă, â, đ, ê, ô, ơ, ư và thanh điệu được ánh xạ qua ToUnicode CMap.", True),
        ("F3", 11, 504, "Kết quả trích xuất giữ nguyên thứ tự đọc tự nhiên, tiêu đề phân cấp và đoạn văn rõ ràng.", True),
    ]

    page2_lines = [
        ("F4", 18, 750, "Phụ lục: Chỉ số hiệu năng & Kiểm thử dữ liệu nhạy cảm", True),
        ("F4", 13, 720, "2.1 Hiệu năng chuyển đổi hàng loạt (Batch Throughput)", True),
        ("F3", 11, 698, "Chế độ xử lý hàng loạt sử dụng rayon trên nhiều nhân CPU giúp tăng thông lượng vượt trội.", True),
        ("F3", 11, 682, "Thời gian khởi động nguội thấp hơn đáng kể so với môi trường thông dịch Python.", True),
        ("F1", 13, 648, "2.2 Synthetic PII Sample for Offline Redaction Verification", False),
        ("F2", 11, 626, f"Contact Email: {SYNTHETIC_PII['email']}", False),
        ("F2", 11, 610, f"Vietnam Phone: {SYNTHETIC_PII['phone']}", False),
        ("F2", 11, 594, f"Dummy API Key: {SYNTHETIC_PII['api_key']}", False),
        ("F2", 11, 578, f"Dummy Card Number: {SYNTHETIC_PII['card']}", False),
        ("F3", 11, 546, "Mọi thông tin cá nhân trên đây đều là dữ liệu giả lập phục vụ kiểm thử tự động.", True),
    ]

    # Collect all Unicode codepoints used with Type0 fonts (/F3, /F4)
    unicode_cps: set[int] = {0x20}
    for lines in (page1_lines, page2_lines):
        for _, _, _, text, is_uni in lines:
            if is_uni:
                for ch in unicodedata.normalize("NFC", text):
                    unicode_cps.add(ord(ch))

    def build_content_stream(lines: Sequence[tuple[str, int, int, str, bool]]) -> bytes:
        ops = ["BT"]
        for font, size, y, text, is_uni in lines:
            ops.append(f"/{font} {size} Tf")
            ops.append(f"1 0 0 1 56 {y} Tm")
            if is_uni:
                ops.append(f"{_pdf_encode_identity_h(text)} Tj")
            else:
                ops.append(f"({_pdf_escape_winansi(text)}) Tj")
        ops.append("ET\n")
        return "\n".join(ops).encode("ascii")

    stream1_raw = build_content_stream(page1_lines)
    stream2_raw = build_content_stream(page2_lines)
    stream1_z = zlib.compress(stream1_raw, level=9)
    stream2_z = zlib.compress(stream2_raw, level=9)

    tounicode_bytes = _build_tounicode_cmap(unicode_cps)
    widths_array = _build_cid_widths_array(unicode_cps)

    # Assemble numbered PDF objects (1-based)
    objects: list[bytes] = []

    def add_obj(body: bytes) -> int:
        objects.append(body)
        return len(objects)

    # Reserve IDs cleanly by constructing in order:
    # 1: Catalog
    # 2: Info
    # 3: Pages
    # 4: Page 1
    # 5: Page 2
    # 6: Content stream 1
    # 7: Content stream 2
    # 8: Font F1 (Helvetica-Bold Type1)
    # 9: Font F2 (Helvetica Type1)
    # 10: ToUnicode CMap stream
    # 11: FontDescriptor for DejaVuSans
    # 12: CIDFontType2 DejaVuSans
    # 13: Font F3 (Type0 DejaVuSans)
    # 14: FontDescriptor for DejaVuSans-Bold
    # 15: CIDFontType2 DejaVuSans-Bold
    # 16: Font F4 (Type0 DejaVuSans-Bold)

    add_obj(b"<< /Type /Catalog /Pages 3 0 R >>")  # 1
    add_obj(
        b"<< /Title (MarkDesk Multilingual PDF Fixture) "
        b"/Author (MarkDesk Benchmark Suite) "
        b"/Creator (generate_fixtures.py) "
        b"/Producer (MarkDesk Stdlib PDF Writer) "
        b"/CreationDate (D:20250101000000Z) >>"
    )  # 2
    add_obj(b"<< /Type /Pages /Kids [4 0 R 5 0 R] /Count 2 >>")  # 3

    resources = (
        b"<< /Font << /F1 8 0 R /F2 9 0 R /F3 13 0 R /F4 16 0 R >> >>"
    )
    add_obj(
        b"<< /Type /Page /Parent 3 0 R /MediaBox [0 0 595 842] "
        b"/Resources " + resources + b" /Contents 6 0 R >>"
    )  # 4
    add_obj(
        b"<< /Type /Page /Parent 3 0 R /MediaBox [0 0 595 842] "
        b"/Resources " + resources + b" /Contents 7 0 R >>"
    )  # 5
    add_obj(
        f"<< /Length {len(stream1_z)} /Filter /FlateDecode >>\nstream\n".encode("ascii")
        + stream1_z
        + b"\nendstream"
    )  # 6
    add_obj(
        f"<< /Length {len(stream2_z)} /Filter /FlateDecode >>\nstream\n".encode("ascii")
        + stream2_z
        + b"\nendstream"
    )  # 7
    add_obj(
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>"
    )  # 8
    add_obj(
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
    )  # 9
    add_obj(
        f"<< /Length {len(tounicode_bytes)} >>\nstream\n".encode("ascii")
        + tounicode_bytes
        + b"endstream"
    )  # 10
    add_obj(
        b"<< /Type /FontDescriptor /FontName /DejaVuSans /Flags 32 "
        b"/FontBBox [-1021 -463 1794 1232] /ItalicAngle 0 /Ascent 928 "
        b"/Descent -236 /CapHeight 729 /StemV 80 >>"
    )  # 11
    add_obj(
        (
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /DejaVuSans "
            "/CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> "
            "/FontDescriptor 11 0 R /DW 556 /CIDToGIDMap /Identity "
            f"/W {widths_array} >>"
        ).encode("ascii")
    )  # 12
    add_obj(
        b"<< /Type /Font /Subtype /Type0 /BaseFont /DejaVuSans "
        b"/Encoding /Identity-H /DescendantFonts [12 0 R] /ToUnicode 10 0 R >>"
    )  # 13
    add_obj(
        b"<< /Type /FontDescriptor /FontName /DejaVuSans-Bold /Flags 262176 "
        b"/FontBBox [-1069 -415 1975 1174] /ItalicAngle 0 /Ascent 928 "
        b"/Descent -236 /CapHeight 729 /StemV 120 >>"
    )  # 14
    add_obj(
        (
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /DejaVuSans-Bold "
            "/CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> "
            "/FontDescriptor 14 0 R /DW 580 /CIDToGIDMap /Identity "
            f"/W {widths_array} >>"
        ).encode("ascii")
    )  # 15
    add_obj(
        b"<< /Type /Font /Subtype /Type0 /BaseFont /DejaVuSans-Bold "
        b"/Encoding /Identity-H /DescendantFonts [15 0 R] /ToUnicode 10 0 R >>"
    )  # 16

    # Serialize PDF with exact byte-offset xref table
    out = bytearray()
    out.extend(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")
    offsets: list[int] = [0]
    for obj_id, body in enumerate(objects, start=1):
        offsets.append(len(out))
        out.extend(f"{obj_id} 0 obj\n".encode("ascii"))
        out.extend(body)
        out.extend(b"\nendobj\n")

    xref_offset = len(out)
    out.extend(f"xref\n0 {len(objects) + 1}\n".encode("ascii"))
    out.extend(b"0000000000 65535 f \n")
    for off in offsets[1:]:
        out.extend(f"{off:010d} 00000 n \n".encode("ascii"))

    out.extend(
        (
            f"trailer\n<< /Size {len(objects) + 1} /Root 1 0 R /Info 2 0 R >>\n"
            f"startxref\n{xref_offset}\n%%EOF\n"
        ).encode("ascii")
    )

    pdf_bytes = bytes(out)
    dest.write_bytes(pdf_bytes)
    return pdf_bytes


# ---------------------------------------------------------------------------
# 5. ODT (OASIS OpenDocument Text 1.2)
# ---------------------------------------------------------------------------

def generate_odt(dest: Path) -> bytes:
    mimetype = b"application/vnd.oasis.opendocument.text"

    manifest_xml = """<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2">
  <manifest:file-entry manifest:full-path="/" manifest:version="1.2" manifest:media-type="application/vnd.oasis.opendocument.text"/>
  <manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>
  <manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/>
  <manifest:file-entry manifest:full-path="meta.xml" manifest:media-type="text/xml"/>
</manifest:manifest>
"""

    meta_xml = f"""<?xml version="1.0" encoding="UTF-8"?>
<office:document-meta xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
                      xmlns:dc="http://purl.org/dc/elements/1.1/"
                      xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0"
                      office:version="1.2">
  <office:meta>
    <dc:title>{xml_escape(VN_REPORT_TITLE)}</dc:title>
    <dc:creator>Nguyễn Văn Minh</dc:creator>
    <dc:language>vi-VN</dc:language>
    <meta:creation-date>2025-01-01T00:00:00Z</meta:creation-date>
  </office:meta>
</office:document-meta>
"""

    styles_xml = """<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
                        xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
                        xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
                        office:version="1.2">
  <office:styles>
    <style:style style:name="Standard" style:family="paragraph"/>
    <style:style style:name="Heading_20_1" style:display-name="Heading 1" style:family="paragraph">
      <style:text-properties fo:font-weight="bold" fo:font-size="18pt"/>
    </style:style>
    <style:style style:name="Heading_20_2" style:display-name="Heading 2" style:family="paragraph">
      <style:text-properties fo:font-weight="bold" fo:font-size="14pt"/>
    </style:style>
  </office:styles>
</office:document-styles>
"""

    content_xml = f"""<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
                         xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
                         xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"
                         xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
                         xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
                         xmlns:xlink="http://www.w3.org/1999/xlink"
                         office:version="1.2">
  <office:automatic-styles>
    <style:style style:name="T_Bold" style:family="text">
      <style:text-properties fo:font-weight="bold"/>
    </style:style>
    <style:style style:name="T_Italic" style:family="text">
      <style:text-properties fo:font-style="italic"/>
    </style:style>
  </office:automatic-styles>
  <office:body>
    <office:text>
      <text:h text:style-name="Heading_20_1" text:outline-level="1">{xml_escape(VN_REPORT_TITLE)}</text:h>
      <text:p>Tài liệu OpenDocument Text mẫu kiểm thử khả năng phân tích <text:span text:style-name="T_Bold">tiêu đề, danh sách và bảng biểu</text:span> tiếng Việt của <text:a xlink:type="simple" xlink:href="https://markdesk.dev">MarkDesk</text:a>.</text:p>
      <text:h text:style-name="Heading_20_2" text:outline-level="2">Mục tiêu trọng tâm Quý 4</text:h>
      <text:list>
        <text:list-item><text:p>Hoàn thiện bộ phân tích ODT thuần Rust không cần LibreOffice.</text:p></text:list-item>
        <text:list-item><text:p>Đảm bảo trích xuất chính xác dấu tiếng Việt và ký tự đặc biệt Unicode.</text:p></text:list-item>
        <text:list-item><text:p>Xuất đầu ra Markdown sạch, sẵn sàng chia đoạn RAG cho LLM.</text:p></text:list-item>
      </text:list>
      <text:h text:style-name="Heading_20_2" text:outline-level="2">Bảng tiến độ các phân hệ</text:h>
      <table:table table:name="BangTienDo">
        <table:table-column table:number-columns-repeated="3"/>
        <table:table-header-rows>
          <table:table-row>
            <table:table-cell office:value-type="string"><text:p>Phân hệ</text:p></table:table-cell>
            <table:table-cell office:value-type="string"><text:p>Người phụ trách</text:p></table:table-cell>
            <table:table-cell office:value-type="string"><text:p>Tiến độ</text:p></table:table-cell>
          </table:table-row>
        </table:table-header-rows>
        <table:table-row>
          <table:table-cell office:value-type="string"><text:p>markdesk-core</text:p></table:table-cell>
          <table:table-cell office:value-type="string"><text:p>Nguyễn Văn Minh</text:p></table:table-cell>
          <table:table-cell office:value-type="string"><text:p>100%</text:p></table:table-cell>
        </table:table-row>
        <table:table-row>
          <table:table-cell office:value-type="string"><text:p>markdesk-mcp</text:p></table:table-cell>
          <table:table-cell office:value-type="string"><text:p>Lê Hoàng Đức Anh</text:p></table:table-cell>
          <table:table-cell office:value-type="string"><text:p>100%</text:p></table:table-cell>
        </table:table-row>
        <table:table-row>
          <table:table-cell office:value-type="string"><text:p>markdesk-app (GUI)</text:p></table:table-cell>
          <table:table-cell office:value-type="string"><text:p>Trần Thị Thu Hương</text:p></table:table-cell>
          <table:table-cell office:value-type="string"><text:p>95%</text:p></table:table-cell>
        </table:table-row>
      </table:table>
      <text:p><text:span text:style-name="T_Italic">Kết thúc báo cáo ODT mẫu.</text:span></text:p>
    </office:text>
  </office:body>
</office:document-content>
"""

    entries = [
        # Per OASIS ODF spec, mimetype MUST be first and stored uncompressed
        ("mimetype", mimetype, zipfile.ZIP_STORED),
        ("META-INF/manifest.xml", _utf8(manifest_xml), zipfile.ZIP_DEFLATED),
        ("meta.xml", _utf8(meta_xml), zipfile.ZIP_DEFLATED),
        ("styles.xml", _utf8(styles_xml), zipfile.ZIP_DEFLATED),
        ("content.xml", _utf8(content_xml), zipfile.ZIP_DEFLATED),
    ]
    _write_deterministic_zip(dest, entries)
    return dest.read_bytes()


# ---------------------------------------------------------------------------
# 6. EPUB 3.0
# ---------------------------------------------------------------------------

def generate_epub(dest: Path) -> bytes:
    mimetype = b"application/epub+zip"

    container_xml = """<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>
"""

    content_opf = f"""<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="bookid" xml:lang="vi">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="bookid">urn:uuid:11111111-2222-4333-8444-555555555555</dc:identifier>
    <dc:title>{xml_escape(VN_REPORT_TITLE)}</dc:title>
    <dc:language>vi</dc:language>
    <dc:creator>Công ty Cổ phần Công nghệ Việt Nam</dc:creator>
    <meta property="dcterms:modified">2025-01-01T00:00:00Z</meta>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="css" href="style.css" media-type="text/css"/>
    <item id="ch1" href="chapter1.xhtml" media-type="application/xhtml+xml"/>
    <item id="ch2" href="chapter2.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine>
    <itemref idref="ch1"/>
    <itemref idref="ch2"/>
  </spine>
</package>
"""

    nav_xhtml = """<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" xml:lang="vi">
  <head>
    <meta charset="utf-8"/>
    <title>Mục lục</title>
  </head>
  <body>
    <nav epub:type="toc" id="toc">
      <h1>Mục lục</h1>
      <ol>
        <li><a href="chapter1.xhtml">Chương 1: Tổng quan nền tảng MarkDesk</a></li>
        <li><a href="chapter2.xhtml">Chương 2: Đánh giá hiệu năng &amp; Ứng dụng AI/RAG</a></li>
      </ol>
    </nav>
  </body>
</html>
"""

    style_css = "body { font-family: serif; line-height: 1.5; }\n"

    chapter1_xhtml = f"""<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="vi">
  <head>
    <meta charset="utf-8"/>
    <title>Chương 1: Tổng quan nền tảng MarkDesk</title>
    <link rel="stylesheet" type="text/css" href="style.css"/>
  </head>
  <body>
    <h1>Chương 1: Tổng quan nền tảng MarkDesk</h1>
    <p><strong>{xml_escape(VN_REPORT_TITLE)}</strong> ghi nhận bước chuyển mình quan trọng trong việc chuẩn hóa kho tri thức nội bộ sang định dạng Markdown.</p>
    <h2>1.1 Vì sao chọn thuần Rust?</h2>
    <p>Việc đóng gói toàn bộ công cụ thành <em>một tập tin thực thi duy nhất</em> giúp nhân viên văn phòng và kỹ sư AI triển khai tức thì mà không gặp xung đột môi trường Python.</p>
    <ul>
      <li>Khởi động gần như tức thì, tiêu thụ bộ nhớ thấp.</li>
      <li>Hoạt động hoàn toàn ngoại tuyến, bảo vệ dữ liệu doanh nghiệp.</li>
      <li>Tương thích chuẩn giao thức MCP qua stdio cho Cursor và Claude.</li>
    </ul>
  </body>
</html>
"""

    chapter2_xhtml = """<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="vi">
  <head>
    <meta charset="utf-8"/>
    <title>Chương 2: Đánh giá hiệu năng &amp; Ứng dụng AI/RAG</title>
    <link rel="stylesheet" type="text/css" href="style.css"/>
  </head>
  <body>
    <h1>Chương 2: Đánh giá hiệu năng &amp; Ứng dụng AI/RAG</h1>
    <p>Dữ liệu đầu ra từ EPUB được tổ chức theo đúng thứ tự <code>spine</code> trong tệp <code>content.opf</code>, đảm bảo ngữ cảnh liên tục khi chia đoạn (chunking).</p>
    <h2>2.1 So sánh tiêu chí kỹ thuật</h2>
    <table>
      <thead>
        <tr><th>Tiêu chí</th><th>MarkDesk (Rust)</th><th>Giải pháp Python</th></tr>
      </thead>
      <tbody>
        <tr><td>Phân phối</td><td>1 binary duy nhất</td><td>Cần Python + virtualenv</td></tr>
        <tr><td>Xử lý song song</td><td>Đa luồng gốc (rayon)</td><td>Giới hạn bởi GIL</td></tr>
      </tbody>
    </table>
    <p>Tài liệu sách điện tử tiếng Việt được bảo toàn trọn vẹn cấu trúc chương mục và bảng biểu.</p>
  </body>
</html>
"""

    entries = [
        # Per EPUB 3 spec, mimetype MUST be first and stored uncompressed
        ("mimetype", mimetype, zipfile.ZIP_STORED),
        ("META-INF/container.xml", _utf8(container_xml), zipfile.ZIP_DEFLATED),
        ("OEBPS/content.opf", _utf8(content_opf), zipfile.ZIP_DEFLATED),
        ("OEBPS/nav.xhtml", _utf8(nav_xhtml), zipfile.ZIP_DEFLATED),
        ("OEBPS/style.css", _utf8(style_css), zipfile.ZIP_DEFLATED),
        ("OEBPS/chapter1.xhtml", _utf8(chapter1_xhtml), zipfile.ZIP_DEFLATED),
        ("OEBPS/chapter2.xhtml", _utf8(chapter2_xhtml), zipfile.ZIP_DEFLATED),
    ]
    _write_deterministic_zip(dest, entries)
    return dest.read_bytes()


# ---------------------------------------------------------------------------
# 7. HTML5
# ---------------------------------------------------------------------------

def generate_html(dest: Path) -> bytes:
    html = f"""<!DOCTYPE html>
<html lang="vi">
<head>
  <meta charset="utf-8">
  <title>{xml_escape(VN_REPORT_TITLE)}</title>
  <style>
    /* CSS noise that should never appear in Markdown output */
    body {{ margin: 0; font-family: "DejaVu Sans", sans-serif; color: #111827; }}
    .nav-bar {{ display: flex; gap: 16px; background: #1e293b; color: #fff; }}
  </style>
  <script>
    // JavaScript noise that should never appear in Markdown output
    window.__MARKDESK_ANALYTICS__ = {{ trackingId: "NOISE-SCRIPT-9999" }};
    function trackPageView() {{ console.log("should-be-stripped"); }}
  </script>
</head>
<body>
  <header>
    <nav class="nav-bar" aria-label="Primary Navigation">
      <a href="/home">Trang chủ</a>
      <a href="/pricing">Bảng giá</a>
      <a href="/login">Đăng nhập</a>
    </nav>
  </header>

  <main>
    <article>
      <h1>{xml_escape(VN_REPORT_TITLE)}</h1>
      <p>Trang web mẫu này kiểm chứng khả năng lọc bỏ thành phần nhiễu (<code>&lt;nav&gt;</code>, <code>&lt;script&gt;</code>, <code>&lt;style&gt;</code>) và trích xuất trọn vẹn nội dung chính trong thẻ <code>&lt;main&gt;</code>.</p>

      <h2>1. Liên kết &amp; Định dạng văn bản</h2>
      <p>Xem hướng dẫn tích hợp tại <a href="https://markdesk.dev/mcp">Cổng tài liệu MCP MarkDesk</a> để kết nối trực tiếp với <strong>Cursor</strong> và <em>Claude Desktop</em>.</p>

      <h2>2. Bảng thống kê định dạng đầu vào</h2>
      <table>
        <thead>
          <tr>
            <th>Định dạng</th>
            <th>Nhận diện Magic Bytes</th>
            <th>Hỗ trợ tiếng Việt</th>
          </tr>
        </thead>
        <tbody>
          <tr>
            <td>DOCX / XLSX / PPTX</td>
            <td>PK\\x03\\x04 (ZIP OOXML)</td>
            <td>Có (UTF-8)</td>
          </tr>
          <tr>
            <td>PDF</td>
            <td>%PDF-1.x</td>
            <td>Có (ToUnicode)</td>
          </tr>
          <tr>
            <td>HTML / CSV / TSV</td>
            <td>Phân tích cấu trúc văn bản</td>
            <td>Có (UTF-8)</td>
          </tr>
        </tbody>
      </table>

      <h3>2.1 Ví dụ tích hợp Rust</h3>
      <pre><code class="language-rust">use markdesk_core::{{convert_file, ConvertOptions}};

fn main() -&gt; Result&lt;(), Box&lt;dyn std::error::Error&gt;&gt; {{
    let doc = convert_file("sample.docx", &amp;ConvertOptions::default())?;
    println!("{{}}", doc.markdown);
    Ok(())
}}
</code></pre>
    </article>
  </main>

  <footer>
    <p>Bản quyền 2025 Công ty Cổ phần Công nghệ Việt Nam — Footer Noise.</p>
  </footer>
  <script>trackPageView();</script>
</body>
</html>
"""
    data = _utf8(html)
    dest.write_bytes(data)
    return data


# ---------------------------------------------------------------------------
# 8. CSV and TSV
# ---------------------------------------------------------------------------

CSV_HEADERS = [
    "Mã đơn hàng",
    "Khách hàng",
    "Địa chỉ giao nhận",
    "Ghi chú đơn hàng",
    "Giá trị (VND)",
]

CSV_ROWS = [
    [
        "DH-2024-001",
        "Nguyễn Văn Minh, Trưởng phòng",
        "Tầng 12, Cầu Giấy, Hà Nội, Việt Nam",
        'Báo cáo Quý 4, bản "chính thức"',
        "125000000",
    ],
    [
        "DH-2024-002",
        "Trần Thị Thu Hương, Giám đốc SP",
        "Quận 1, TP. Hồ Chí Minh, Việt Nam",
        "Yêu cầu xuất hóa đơn VAT, giao trong ngày",
        "240000000",
    ],
    [
        "DH-2024-003",
        "Lê Hoàng Đức Anh",
        "Hải Châu, Đà Nẵng, Việt Nam",
        "Triển khai nội bộ, không kết nối Internet",
        "98500000",
    ],
    [
        "DH-2024-004",
        "Phạm Ngọc Quỳnh Trang, QA Lead",
        "Ninh Kiều, Cần Thơ, Việt Nam",
        "Kiểm thử tải cao, 500 tệp/phút",
        "76000000",
    ],
]


def generate_csv(dest: Path) -> bytes:
    buf = io.StringIO()
    writer = csv.writer(buf, delimiter=",", quoting=csv.QUOTE_MINIMAL, lineterminator="\n")
    writer.writerow(CSV_HEADERS)
    writer.writerows(CSV_ROWS)
    data = _utf8(buf.getvalue())
    dest.write_bytes(data)
    return data


def generate_tsv(dest: Path) -> bytes:
    buf = io.StringIO()
    writer = csv.writer(buf, delimiter="\t", quoting=csv.QUOTE_MINIMAL, lineterminator="\n")
    writer.writerow(CSV_HEADERS)
    writer.writerows(CSV_ROWS)
    data = _utf8(buf.getvalue())
    dest.write_bytes(data)
    return data


# ---------------------------------------------------------------------------
# 9. Corrupted fixtures (panic / crash resilience)
# ---------------------------------------------------------------------------

def generate_corrupted_fixtures(corrupted_dir: Path, valid_docx_bytes: bytes) -> None:
    corrupted_dir.mkdir(parents=True, exist_ok=True)

    # 1. Truncated DOCX: keeps PK\x03\x04 ZIP magic bytes but cuts off before central directory
    cut = max(64, int(len(valid_docx_bytes) * 0.4))
    (corrupted_dir / "truncated.docx").write_bytes(valid_docx_bytes[:cut])

    # 2. Invalid PDF: valid %PDF-1.4 header followed by broken objects & bogus xref
    invalid_pdf = (
        b"%PDF-1.4\n"
        b"1 0 obj\n<< /Type /Catalog /Pages 999 0 R\n"
        b"stream\n\xff\xfe\x00\x01corrupted-deflate-payload-not-valid-zlib\n"
        b"xref\n0 99\nNOT_A_VALID_XREF_ENTRY\n"
        b"startxref\n99999999\n%%EOF\n"
    )
    (corrupted_dir / "invalid.pdf").write_bytes(invalid_pdf)

    # 3. Empty XLSX: 0-byte file
    (corrupted_dir / "empty.xlsx").write_bytes(b"")

    # 4. Malformed HTML: broken/unclosed tags, unclosed script/style, invalid nesting
    malformed_html = (
        "<!DOCTYPE html><html lang='vi><head><title>Broken HTML"
        "<style>body { color: red; /* unclosed style\n"
        "<body><main><h1>Tiêu đề chưa đóng<p>Đoạn văn <b>in đậm <i>nghiêng"
        "<table><tr><td>Ô 1<td>Ô 2<tr><td>Thiếu thẻ đóng"
        "<script>var x = 'unclosed script tag; if (a < b && c > d) {"
        "<a href=\"https://example.com/broken>Liên kết lỗi &invalidEntity; &#xZZZZ;"
    )
    (corrupted_dir / "malformed.html").write_bytes(_utf8(malformed_html))


# ---------------------------------------------------------------------------
# CLI entrypoint
# ---------------------------------------------------------------------------

def generate_all(out_dir: Path) -> list[Path]:
    out_dir.mkdir(parents=True, exist_ok=True)
    docx_bytes = generate_docx(out_dir / "sample.docx")
    generate_xlsx(out_dir / "sample.xlsx")
    generate_pptx(out_dir / "sample.pptx")
    generate_pdf(out_dir / "sample.pdf")
    generate_odt(out_dir / "sample.odt")
    generate_epub(out_dir / "sample.epub")
    generate_html(out_dir / "sample.html")
    generate_csv(out_dir / "sample.csv")
    generate_tsv(out_dir / "sample.tsv")
    generate_corrupted_fixtures(out_dir / "corrupted", docx_bytes)

    generated = sorted(p for p in out_dir.rglob("*") if p.is_file())
    return generated


def main() -> int:
    default_out = Path(__file__).resolve().parent / "fixtures"
    parser = argparse.ArgumentParser(
        description="Deterministically generate multilingual Office & PDF test fixtures for MarkDesk."
    )
    parser.add_argument(
        "--out-dir",
        type=Path,
        default=default_out,
        help=f"Output directory for generated fixtures (default: {default_out})",
    )
    args = parser.parse_args()
    files = generate_all(args.out_dir)
    print(f"Generated {len(files)} fixture files in {args.out_dir}:")
    for path in files:
        rel = path.relative_to(args.out_dir)
        print(f"  {str(rel):28s} {path.stat().st_size:7d} bytes")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
