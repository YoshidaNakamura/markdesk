use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

/// Document formats supported by MarkDesk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Docx,
    Xlsx,
    Xls,
    Xlsb,
    Ods,
    Pptx,
    Pdf,
    Odt,
    Epub,
    Html,
    Csv,
    Tsv,
    Unknown,
}

impl Format {
    /// All concrete supported document formats (excluding `Unknown`).
    pub const ALL_SUPPORTED: &'static [Format] = &[
        Format::Docx,
        Format::Xlsx,
        Format::Xls,
        Format::Xlsb,
        Format::Ods,
        Format::Pptx,
        Format::Pdf,
        Format::Odt,
        Format::Epub,
        Format::Html,
        Format::Csv,
        Format::Tsv,
    ];

    /// Canonical lowercase identifier (e.g. `"docx"`, `"pdf"`).
    pub fn as_str(&self) -> &'static str {
        match self {
            Format::Docx => "docx",
            Format::Xlsx => "xlsx",
            Format::Xls => "xls",
            Format::Xlsb => "xlsb",
            Format::Ods => "ods",
            Format::Pptx => "pptx",
            Format::Pdf => "pdf",
            Format::Odt => "odt",
            Format::Epub => "epub",
            Format::Html => "html",
            Format::Csv => "csv",
            Format::Tsv => "tsv",
            Format::Unknown => "unknown",
        }
    }

    /// Human-readable display label.
    pub fn display_name(&self) -> &'static str {
        match self {
            Format::Docx => "Word Document (.docx)",
            Format::Xlsx => "Excel Workbook (.xlsx)",
            Format::Xls => "Legacy Excel Workbook (.xls)",
            Format::Xlsb => "Excel Binary Workbook (.xlsb)",
            Format::Ods => "OpenDocument Spreadsheet (.ods)",
            Format::Pptx => "PowerPoint Presentation (.pptx)",
            Format::Pdf => "PDF Document (.pdf)",
            Format::Odt => "OpenDocument Text (.odt)",
            Format::Epub => "EPUB E-Book (.epub)",
            Format::Html => "HTML Web Page (.html)",
            Format::Csv => "Comma-Separated Values (.csv)",
            Format::Tsv => "Tab-Separated Values (.tsv)",
            Format::Unknown => "Unknown Format",
        }
    }

    /// File extensions associated with this format (lowercase, without leading dot).
    pub fn extensions(&self) -> &'static [&'static str] {
        match self {
            Format::Docx => &["docx"],
            Format::Xlsx => &["xlsx"],
            Format::Xls => &["xls"],
            Format::Xlsb => &["xlsb"],
            Format::Ods => &["ods"],
            Format::Pptx => &["pptx"],
            Format::Pdf => &["pdf"],
            Format::Odt => &["odt"],
            Format::Epub => &["epub"],
            Format::Html => &["html", "htm", "xhtml"],
            Format::Csv => &["csv"],
            Format::Tsv => &["tsv", "tab"],
            Format::Unknown => &[],
        }
    }

    /// Primary MIME type for this format.
    pub fn mime_type(&self) -> &'static str {
        match self {
            Format::Docx => {
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
            }
            Format::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Format::Xls => "application/vnd.ms-excel",
            Format::Xlsb => "application/vnd.ms-excel.sheet.binary.macroEnabled.12",
            Format::Ods => "application/vnd.oasis.opendocument.spreadsheet",
            Format::Pptx => {
                "application/vnd.openxmlformats-officedocument.presentationml.presentation"
            }
            Format::Pdf => "application/pdf",
            Format::Odt => "application/vnd.oasis.opendocument.text",
            Format::Epub => "application/epub+zip",
            Format::Html => "text/html",
            Format::Csv => "text/csv",
            Format::Tsv => "text/tab-separated-values",
            Format::Unknown => "application/octet-stream",
        }
    }

    /// Returns `true` if the format is recognized and convertible.
    pub fn is_supported(&self) -> bool {
        !matches!(self, Format::Unknown)
    }
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Format {
    type Err = ();

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        let normalized = s.trim().trim_start_matches('.').to_ascii_lowercase();
        let format = match normalized.as_str() {
            "docx" => Format::Docx,
            "xlsx" => Format::Xlsx,
            "xls" => Format::Xls,
            "xlsb" => Format::Xlsb,
            "ods" => Format::Ods,
            "pptx" => Format::Pptx,
            "pdf" => Format::Pdf,
            "odt" => Format::Odt,
            "epub" => Format::Epub,
            "html" | "htm" | "xhtml" => Format::Html,
            "csv" => Format::Csv,
            "tsv" | "tab" => Format::Tsv,
            _ => Format::Unknown,
        };
        Ok(format)
    }
}

/// Extracted document metadata.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentMetadata {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub created: Option<String>,
    pub modified: Option<String>,
    pub language: Option<String>,
    pub page_count: Option<usize>,
    pub sheet_count: Option<usize>,
    pub slide_count: Option<usize>,
    pub word_count: usize,
    pub char_count: usize,
    pub source_name: Option<String>,
    pub file_size_bytes: Option<u64>,
    pub extra: BTreeMap<String, String>,
}

/// Heading-aware text chunk for AI/RAG pipelines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RagChunk {
    pub index: usize,
    pub heading_path: Vec<String>,
    pub text: String,
    pub token_count: usize,
    pub char_start: usize,
    pub char_end: usize,
}

/// Categories of sensitive PII detected and redacted offline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PiiKind {
    Email,
    Phone,
    CreditCard,
    ApiKey,
    IpAddress,
    NationalId,
}

impl PiiKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            PiiKind::Email => "email",
            PiiKind::Phone => "phone",
            PiiKind::CreditCard => "credit_card",
            PiiKind::ApiKey => "api_key",
            PiiKind::IpAddress => "ip_address",
            PiiKind::NationalId => "national_id",
        }
    }

    pub fn placeholder(&self) -> &'static str {
        match self {
            PiiKind::Email => "[REDACTED_EMAIL]",
            PiiKind::Phone => "[REDACTED_PHONE]",
            PiiKind::CreditCard => "[REDACTED_CARD]",
            PiiKind::ApiKey => "[REDACTED_SECRET]",
            PiiKind::IpAddress => "[REDACTED_IP]",
            PiiKind::NationalId => "[REDACTED_ID]",
        }
    }
}

/// Summary of offline PII redactions applied to a document.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PiiReport {
    pub total_redactions: usize,
    pub counts: BTreeMap<PiiKind, usize>,
}

impl PiiReport {
    pub fn record(&mut self, kind: PiiKind) {
        self.total_redactions += 1;
        *self.counts.entry(kind).or_insert(0) += 1;
    }

    pub fn count(&self, kind: PiiKind) -> usize {
        self.counts.get(&kind).copied().unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.total_redactions == 0
    }
}

/// Configuration options controlling conversion and post-processing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConvertOptions {
    /// Prepend YAML frontmatter containing metadata, format, and token stats.
    pub frontmatter: bool,
    /// When `Some(n)`, split normalized Markdown into heading-aware RAG chunks of at most `n` tokens.
    pub chunk_max_tokens: Option<usize>,
    /// Token overlap between adjacent RAG chunks when chunking is enabled.
    pub chunk_overlap: usize,
    /// Run offline PII redaction (emails, phone numbers, cards, API keys, etc.).
    pub redact_pii: bool,
    /// Preserve Markdown tables during parsing and normalization.
    pub preserve_tables: bool,
    /// Include PowerPoint speaker notes in output when present.
    pub include_speaker_notes: bool,
    /// Include spreadsheet sheet dimensions (row/column counts) in sheet headers.
    pub include_sheet_metadata: bool,
    /// Explicit format override (useful when converting from stdin or extensionless bytes).
    pub format_hint: Option<Format>,
    /// Optional logical filename for metadata when converting from raw bytes.
    pub source_name: Option<String>,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self {
            frontmatter: false,
            chunk_max_tokens: None,
            chunk_overlap: 0,
            redact_pii: false,
            preserve_tables: true,
            include_speaker_notes: true,
            include_sheet_metadata: true,
            format_hint: None,
            source_name: None,
        }
    }
}

/// Intermediate output produced by a format parser before post-processing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedDocument {
    pub markdown: String,
    pub metadata: DocumentMetadata,
    pub warnings: Vec<String>,
}

/// Final output of converting a single document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversionResult {
    /// Final Markdown output (with YAML frontmatter prepended if `options.frontmatter` is true).
    pub markdown: String,
    /// Normalized body Markdown without YAML frontmatter (redacted if `options.redact_pii` is true).
    pub raw_markdown: String,
    pub format: Format,
    pub metadata: DocumentMetadata,
    pub token_count: usize,
    pub chunks: Vec<RagChunk>,
    pub pii_report: PiiReport,
    pub warnings: Vec<String>,
    pub elapsed_ms: u64,
}

/// Lightweight inspection result for a document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectResult {
    pub format: Format,
    pub metadata: DocumentMetadata,
    pub estimated_tokens: usize,
    pub warnings: Vec<String>,
}

/// Options for batch directory or multi-file conversion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchOptions {
    pub convert: ConvertOptions,
    pub recursive: bool,
    pub output_dir: Option<PathBuf>,
    pub write_json: bool,
    pub max_threads: Option<usize>,
    pub extensions_filter: Option<Vec<String>>,
}

impl Default for BatchOptions {
    fn default() -> Self {
        Self {
            convert: ConvertOptions::default(),
            recursive: true,
            output_dir: None,
            write_json: false,
            max_threads: None,
            extensions_filter: None,
        }
    }
}

/// Progress update emitted during batch conversion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchProgress {
    pub completed: usize,
    pub total: usize,
    pub current_file: PathBuf,
    pub succeeded: bool,
    pub error: Option<String>,
}

/// Per-file outcome in a batch conversion run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchItemResult {
    pub input_path: PathBuf,
    pub output_path: Option<PathBuf>,
    pub format: Format,
    pub success: bool,
    pub token_count: usize,
    pub elapsed_ms: u64,
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<ConversionResult>,
}

/// Aggregated report for a completed batch conversion run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchReport {
    pub total_files: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub skipped: usize,
    pub total_tokens: usize,
    pub elapsed_ms: u64,
    pub items: Vec<BatchItemResult>,
}
