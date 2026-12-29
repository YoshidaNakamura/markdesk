use crate::error::{MarkDeskError, Result};
use crate::formats::{decode_text, render_markdown_table};
use crate::types::{ConvertOptions, DocumentMetadata, ParsedDocument};

/// Parse CSV or TSV tabular data into a Markdown table (or delimited lines when `preserve_tables` is false).
pub fn parse(bytes: &[u8], delimiter: u8, options: &ConvertOptions) -> Result<ParsedDocument> {
    let label = if delimiter == b'\t' { "tsv" } else { "csv" };
    let text = decode_text(bytes);
    if text.trim().is_empty() {
        return Ok(ParsedDocument {
            markdown: String::new(),
            metadata: DocumentMetadata::default(),
            warnings: vec![format!("Empty {label} input")],
        });
    }

    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes());

    let mut rows: Vec<Vec<String>> = Vec::new();
    for record in reader.records() {
        let rec =
            record.map_err(|e| MarkDeskError::parse(label, format!("CSV read error: {e}")))?;
        let cells: Vec<String> = rec.iter().map(ToOwned::to_owned).collect();
        if cells.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        rows.push(cells);
    }

    let row_count = rows.len();
    let col_count = rows.iter().map(Vec::len).max().unwrap_or(0);

    let mut metadata = DocumentMetadata::default();
    metadata
        .extra
        .insert("rows".to_string(), row_count.to_string());
    metadata
        .extra
        .insert("columns".to_string(), col_count.to_string());

    let markdown = if options.preserve_tables {
        render_markdown_table(&rows)
    } else {
        rows.iter()
            .map(|r| r.join("\t"))
            .collect::<Vec<_>>()
            .join("\n")
    };

    Ok(ParsedDocument {
        markdown,
        metadata,
        warnings: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_csv_with_pipes_newlines_and_vietnamese() {
        let data = "Tên,Ghi chú,Điểm\n\"Nguyễn Văn A\",\"Line1\nLine2 | pipe\",9.5\n\"Trần Thị B\",\"Xuất sắc\",10\n";
        let parsed = parse(data.as_bytes(), b',', &ConvertOptions::default()).unwrap();
        assert!(parsed.markdown.contains("| Tên | Ghi chú | Điểm |"));
        assert!(parsed.markdown.contains("Nguyễn Văn A"));
        assert!(parsed.markdown.contains("Line1 Line2 \\| pipe"));
        assert_eq!(
            parsed.metadata.extra.get("rows").map(String::as_str),
            Some("3")
        );
        assert_eq!(
            parsed.metadata.extra.get("columns").map(String::as_str),
            Some("3")
        );
    }

    #[test]
    fn parses_tsv_cleanly() {
        let data = "Col1\tCol2\nAlpha\tBeta\n";
        let parsed = parse(data.as_bytes(), b'\t', &ConvertOptions::default()).unwrap();
        assert!(parsed.markdown.contains("| Col1 | Col2 |"));
        assert!(parsed.markdown.contains("| Alpha | Beta |"));
    }

    #[test]
    fn handles_empty_csv_gracefully() {
        let parsed = parse(b"   \n", b',', &ConvertOptions::default()).unwrap();
        assert!(parsed.markdown.is_empty());
        assert!(!parsed.warnings.is_empty());
    }
}
