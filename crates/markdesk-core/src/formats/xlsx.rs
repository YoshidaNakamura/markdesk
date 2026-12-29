use crate::error::{MarkDeskError, Result};
use crate::formats::{parse_ooxml_core_metadata, read_zip_entry_string, render_markdown_table};
use crate::types::{ConvertOptions, DocumentMetadata, Format, ParsedDocument};
use calamine::{
    open_workbook_auto_from_rs, open_workbook_from_rs, Data, Ods, Range, Reader, Sheets, Xls, Xlsb,
    Xlsx,
};
use std::io::Cursor;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Parse Excel/OpenDocument spreadsheets (`.xlsx`, `.xls`, `.xlsb`, `.ods`) into Markdown tables using `calamine`.
pub fn parse(bytes: &[u8], format: Format, options: &ConvertOptions) -> Result<ParsedDocument> {
    if bytes.is_empty() {
        return Err(MarkDeskError::parse(
            format.as_str(),
            "Empty spreadsheet input",
        ));
    }

    let owned = bytes.to_vec();
    let preserve_tables = options.preserve_tables;
    let include_sheet_metadata = options.include_sheet_metadata;

    let guarded = catch_unwind(AssertUnwindSafe(move || {
        parse_inner(&owned, format, preserve_tables, include_sheet_metadata)
    }));

    match guarded {
        Ok(res) => res,
        Err(_) => Err(MarkDeskError::parse(
            format.as_str(),
            "Unexpected internal panic while parsing spreadsheet",
        )),
    }
}

fn parse_inner(
    bytes: &[u8],
    format: Format,
    preserve_tables: bool,
    include_sheet_metadata: bool,
) -> Result<ParsedDocument> {
    let mut metadata = DocumentMetadata::default();
    let mut warnings = Vec::new();

    // Opportunistically extract OOXML core metadata when archive is ZIP-based
    if matches!(format, Format::Xlsx | Format::Xlsb) {
        if let Ok(mut archive) = zip::ZipArchive::new(Cursor::new(bytes)) {
            if let Some(core_xml) = read_zip_entry_string(&mut archive, "docProps/core.xml") {
                parse_ooxml_core_metadata(&core_xml, &mut metadata);
            }
        }
    }

    let mut sheets: Sheets<Cursor<&[u8]>> = open_sheets(bytes, format)?;
    let sheet_names: Vec<String> = sheets.sheet_names().to_vec();
    metadata.sheet_count = Some(sheet_names.len());

    let mut sections = Vec::new();
    for name in &sheet_names {
        match sheets.worksheet_range(name) {
            Ok(range) => {
                sections.push(render_sheet(
                    name,
                    &range,
                    preserve_tables,
                    include_sheet_metadata,
                ));
            }
            Err(e) => {
                warnings.push(format!("Failed to read worksheet '{name}': {e}"));
            }
        }
    }

    Ok(ParsedDocument {
        markdown: sections.join("\n\n"),
        metadata,
        warnings,
    })
}

fn open_sheets(bytes: &[u8], format: Format) -> Result<Sheets<Cursor<&[u8]>>> {
    let specific: std::result::Result<Sheets<Cursor<&[u8]>>, String> = match format {
        Format::Xlsx => open_workbook_from_rs::<Xlsx<_>, _>(Cursor::new(bytes))
            .map(Sheets::Xlsx)
            .map_err(|e| e.to_string()),
        Format::Xls => open_workbook_from_rs::<Xls<_>, _>(Cursor::new(bytes))
            .map(Sheets::Xls)
            .map_err(|e| e.to_string()),
        Format::Xlsb => open_workbook_from_rs::<Xlsb<_>, _>(Cursor::new(bytes))
            .map(Sheets::Xlsb)
            .map_err(|e| e.to_string()),
        Format::Ods => open_workbook_from_rs::<Ods<_>, _>(Cursor::new(bytes))
            .map(Sheets::Ods)
            .map_err(|e| e.to_string()),
        _ => open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(|e| e.to_string()),
    };

    match specific {
        Ok(wb) => Ok(wb),
        Err(first_err) => open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(|_| {
            MarkDeskError::parse(
                format.as_str(),
                format!("Failed to open spreadsheet: {first_err}"),
            )
        }),
    }
}

fn render_sheet(
    name: &str,
    range: &Range<Data>,
    preserve_tables: bool,
    include_sheet_metadata: bool,
) -> String {
    let mut rows: Vec<Vec<String>> = range
        .rows()
        .map(|row| row.iter().map(format_cell).collect::<Vec<_>>())
        .collect();

    // Trim completely empty trailing rows
    while rows
        .last()
        .is_some_and(|r| r.iter().all(|c| c.trim().is_empty()))
    {
        rows.pop();
    }

    // Trim completely empty trailing columns
    let max_non_empty_col = rows
        .iter()
        .filter_map(|r| r.iter().rposition(|c| !c.trim().is_empty()).map(|i| i + 1))
        .max()
        .unwrap_or(0);
    if max_non_empty_col == 0 {
        rows.clear();
    } else {
        for r in &mut rows {
            r.truncate(max_non_empty_col);
        }
    }

    let mut out = format!("## {name}\n");
    if rows.is_empty() {
        if include_sheet_metadata {
            out.push_str("\n*Empty sheet*\n");
        }
        return out.trim_end().to_string();
    }

    let row_count = rows.len();
    let col_count = max_non_empty_col;
    if include_sheet_metadata {
        out.push_str(&format!("\n*{row_count} rows × {col_count} columns*\n\n"));
    } else {
        out.push('\n');
    }

    if preserve_tables {
        out.push_str(&render_markdown_table(&rows));
    } else {
        for row in rows {
            out.push_str(&row.join("\t"));
            out.push('\n');
        }
    }

    out.trim_end().to_string()
}

fn format_cell(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.clone(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => {
            if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e15 {
                format!("{:.0}", f)
            } else {
                // Trim floating-point representation noise gracefully
                let s = format!("{f}");
                s
            }
        }
        Data::Bool(b) => {
            if *b {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }
        Data::DateTime(dt) => {
            let (y, m, d, hh, mm, ss, _ms) = dt.to_ymd_hms_milli();
            if hh == 0 && mm == 0 && ss == 0 {
                format!("{y:04}-{m:02}-{d:02}")
            } else {
                format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}")
            }
        }
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Error(e) => format!("#{e:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn build_minimal_xlsx() -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();

            zw.start_file("[Content_Types].xml", opts).unwrap();
            zw.write_all(
                br#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
</Types>"#,
            )
            .unwrap();

            zw.start_file("_rels/.rels", opts).unwrap();
            zw.write_all(
                br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#,
            )
            .unwrap();

            zw.start_file("xl/workbook.xml", opts).unwrap();
            zw.write_all(
                br#"<?xml version="1.0" encoding="UTF-8"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"
          xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets><sheet name="DoanhThu" sheetId="1" r:id="rId1"/></sheets>
</workbook>"#,
            )
            .unwrap();

            zw.start_file("xl/_rels/workbook.xml.rels", opts).unwrap();
            zw.write_all(
                br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
</Relationships>"#,
            )
            .unwrap();

            zw.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
            zw.write_all(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    <row r="1">
      <c r="A1" t="inlineStr"><is><t>Sản phẩm</t></is></c>
      <c r="B1" t="inlineStr"><is><t>Doanh thu</t></is></c>
      <c r="C1" t="inlineStr"><is><t>Đạt</t></is></c>
    </row>
    <row r="2">
      <c r="A2" t="inlineStr"><is><t>MarkDesk</t></is></c>
      <c r="B2"><v>540000000</v></c>
      <c r="C2" t="b"><v>1</v></c>
    </row>
  </sheetData>
</worksheet>"#
                    .as_bytes(),
            )
            .unwrap();

            zw.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn parses_real_xlsx_workbook_with_sheet_metadata() {
        let bytes = build_minimal_xlsx();
        let parsed = parse(&bytes, Format::Xlsx, &ConvertOptions::default()).unwrap();
        assert_eq!(parsed.metadata.sheet_count, Some(1));
        assert!(parsed.markdown.contains("## DoanhThu"));
        assert!(parsed.markdown.contains("*2 rows × 3 columns*"));
        assert!(parsed.markdown.contains("| Sản phẩm | Doanh thu | Đạt |"));
        assert!(parsed.markdown.contains("| MarkDesk | 540000000 | true |"));

        let opts = ConvertOptions {
            include_sheet_metadata: false,
            ..ConvertOptions::default()
        };
        let without_meta = parse(&bytes, Format::Xlsx, &opts).unwrap();
        assert!(!without_meta.markdown.contains("rows ×"));
    }

    #[test]
    fn rejects_empty_and_invalid_spreadsheet() {
        assert!(parse(b"", Format::Xlsx, &ConvertOptions::default()).is_err());
        assert!(parse(
            b"not an excel file",
            Format::Xlsx,
            &ConvertOptions::default()
        )
        .is_err());
    }

    #[test]
    fn formats_cell_types_cleanly() {
        assert_eq!(format_cell(&Data::Int(42)), "42");
        assert_eq!(format_cell(&Data::Float(100.0)), "100");
        assert_eq!(format_cell(&Data::Float(3.25)), "3.25");
        assert_eq!(format_cell(&Data::Bool(true)), "true");
        assert_eq!(format_cell(&Data::String("Hà Nội".into())), "Hà Nội");
        assert_eq!(format_cell(&Data::Empty), "");
    }
}
