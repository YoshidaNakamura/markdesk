pub mod csv_tsv;
pub mod docx;
pub mod epub;
pub mod html;
pub mod odt;
pub mod pdf;
pub mod pptx;
pub mod xlsx;

use crate::error::{MarkDeskError, Result};
use crate::types::{ConvertOptions, Format, ParsedDocument};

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
