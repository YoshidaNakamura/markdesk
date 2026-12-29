use crate::types::{
    ConversionResult, ConvertOptions, DocumentMetadata, Format, ParsedDocument, PiiReport, RagChunk,
};

/// Normalize whitespace, line endings, and excessive blank lines in Markdown.
pub fn normalize_markdown(input: &str) -> String {
    let unix = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<&str> = unix.lines().map(str::trim_end).collect();
    while lines.first().is_some_and(|l| l.is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }

    let mut out = String::with_capacity(unix.len());
    let mut blank_run = 0usize;
    for line in lines {
        if line.is_empty() {
            blank_run += 1;
            if blank_run <= 1 {
                out.push('\n');
            }
        } else {
            blank_run = 0;
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(line);
        }
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Fast heuristic token count estimation for LLM/RAG budgeting.
pub fn estimate_tokens(text: &str) -> usize {
    if text.trim().is_empty() {
        return 0;
    }
    let words = text.split_whitespace().count();
    let chars = text.chars().count();
    // Balanced heuristic across Latin/Vietnamese/CJK text.
    let by_chars = chars.div_ceil(4);
    let by_words = (words * 4).div_ceil(3);
    by_chars.max(by_words)
}

/// Redact sensitive PII offline (stub — full regex patterns implemented in `rag-and-batch`).
pub fn redact_pii(text: &str) -> (String, PiiReport) {
    (text.to_string(), PiiReport::default())
}

/// Split Markdown into heading-aware RAG chunks (stub — full splitter implemented in `rag-and-batch`).
pub fn chunk_markdown(markdown: &str, max_tokens: usize, _overlap_tokens: usize) -> Vec<RagChunk> {
    if markdown.trim().is_empty() || max_tokens == 0 {
        return Vec::new();
    }
    vec![RagChunk {
        index: 0,
        heading_path: Vec::new(),
        text: markdown.to_string(),
        token_count: estimate_tokens(markdown),
        char_start: 0,
        char_end: markdown.chars().count(),
    }]
}

/// Render YAML frontmatter block for a converted document.
pub fn render_frontmatter(
    format: Format,
    metadata: &DocumentMetadata,
    token_count: usize,
    pii_report: &PiiReport,
) -> String {
    let mut out = String::from("---\n");
    if let Some(title) = &metadata.title {
        out.push_str(&format!("title: {:?}\n", title));
    }
    if let Some(source) = &metadata.source_name {
        out.push_str(&format!("source: {:?}\n", source));
    }
    out.push_str(&format!("format: {}\n", format.as_str()));
    out.push_str(&format!("tokens: {}\n", token_count));
    if !pii_report.is_empty() {
        out.push_str(&format!("pii_redacted: {}\n", pii_report.total_redactions));
    }
    out.push_str("---\n\n");
    out
}

/// Run the full post-processing pipeline over a parsed document.
pub fn apply_postprocessing(
    mut parsed: ParsedDocument,
    format: Format,
    options: &ConvertOptions,
    elapsed_ms: u64,
) -> ConversionResult {
    let normalized = normalize_markdown(&parsed.markdown);
    let (body, pii_report) = if options.redact_pii {
        redact_pii(&normalized)
    } else {
        (normalized, PiiReport::default())
    };

    parsed.metadata.word_count = body.split_whitespace().count();
    parsed.metadata.char_count = body.chars().count();

    let token_count = estimate_tokens(&body);
    let chunks = match options.chunk_max_tokens {
        Some(max_tokens) if max_tokens > 0 => {
            chunk_markdown(&body, max_tokens, options.chunk_overlap)
        }
        _ => Vec::new(),
    };

    let markdown = if options.frontmatter {
        let fm = render_frontmatter(format, &parsed.metadata, token_count, &pii_report);
        format!("{fm}{body}")
    } else {
        body.clone()
    };

    ConversionResult {
        markdown,
        raw_markdown: body,
        format,
        metadata: parsed.metadata,
        token_count,
        chunks,
        pii_report,
        warnings: parsed.warnings,
        elapsed_ms,
    }
}
