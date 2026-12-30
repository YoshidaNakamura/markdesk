use crate::types::{
    BatchReport, ConversionResult, ConvertOptions, DocumentMetadata, Format, ParsedDocument,
    PiiKind, PiiReport, RagChunk,
};
use chrono::{SecondsFormat, Utc};
use regex::Regex;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Normalize whitespace, line endings, heading spacing, and excessive blank lines in Markdown
/// while preserving fenced code blocks (` ``` ` / `~~~`) verbatim.
pub fn normalize_markdown(input: &str) -> String {
    let unix = input.replace("\r\n", "\n").replace('\r', "\n");
    if unix.trim().is_empty() {
        return String::new();
    }

    let raw_lines: Vec<&str> = unix.split('\n').collect();
    let mut normalized: Vec<String> = Vec::with_capacity(raw_lines.len());
    let mut fence: Option<(char, usize)> = None;
    let mut prev_was_heading = false;

    for raw_line in raw_lines {
        if let Some((fence_char, fence_len)) = fence {
            normalized.push(raw_line.to_string());
            if is_closing_fence(raw_line, fence_char, fence_len) {
                fence = None;
            }
            prev_was_heading = false;
            continue;
        }

        if let Some(open) = parse_opening_fence(raw_line) {
            let trimmed_end = raw_line.trim_end();
            if prev_was_heading && normalized.last().is_some_and(|last| !last.is_empty()) {
                normalized.push(String::new());
            }
            normalized.push(trimmed_end.to_string());
            fence = Some(open);
            prev_was_heading = false;
            continue;
        }

        let line = raw_line.trim_end();
        if line.is_empty() {
            // Collapse 3+ consecutive newlines down to at most one blank line (\n\n).
            if !normalized.is_empty() && normalized.last().is_some_and(|last| !last.is_empty()) {
                normalized.push(String::new());
            }
            prev_was_heading = false;
            continue;
        }

        let is_heading = parse_atx_heading(line).is_some();

        // Ensure a blank line before a heading when preceded by non-blank content,
        // and after a heading when followed directly by non-blank content.
        if (is_heading || prev_was_heading)
            && normalized.last().is_some_and(|last| !last.is_empty())
        {
            normalized.push(String::new());
        }

        normalized.push(line.to_string());
        prev_was_heading = is_heading;
    }

    while normalized.first().is_some_and(|l| l.is_empty()) {
        normalized.remove(0);
    }
    while normalized.last().is_some_and(|l| l.is_empty()) {
        normalized.pop();
    }

    if normalized.is_empty() {
        return String::new();
    }

    let mut out = normalized.join("\n");
    out.push('\n');
    out
}

/// Parse an opening CommonMark code fence (` ``` ` or `~~~`, up to 3 leading spaces).
fn parse_opening_fence(line: &str) -> Option<(char, usize)> {
    let leading_spaces = line.bytes().take_while(|&b| b == b' ').count();
    if leading_spaces > 3 {
        return None;
    }
    let rest = &line[leading_spaces..];
    let first = rest.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let count = rest.chars().take_while(|&c| c == first).count();
    if count < 3 {
        return None;
    }
    // CommonMark: backtick info string may not contain backticks.
    if first == '`' && rest[count..].contains('`') {
        return None;
    }
    Some((first, count))
}

/// Check if a line closes the active fenced code block.
fn is_closing_fence(line: &str, fence_char: char, fence_len: usize) -> bool {
    let leading_spaces = line.bytes().take_while(|&b| b == b' ').count();
    if leading_spaces > 3 {
        return false;
    }
    let rest = line[leading_spaces..].trim_end();
    let count = rest.chars().take_while(|&c| c == fence_char).count();
    count >= fence_len && rest.len() == count * fence_char.len_utf8()
}

/// Parse an ATX heading (`#`..`######`) and return `(level, cleaned_title)`.
fn parse_atx_heading(line: &str) -> Option<(usize, String)> {
    let leading_spaces = line.bytes().take_while(|&b| b == b' ').count();
    if leading_spaces > 3 {
        return None;
    }
    let rest = &line[leading_spaces..];
    let level = rest.bytes().take_while(|&b| b == b'#').count();
    if level == 0 || level > 6 {
        return None;
    }
    let after_hashes = &rest[level..];
    if !after_hashes.is_empty() && !after_hashes.starts_with(' ') && !after_hashes.starts_with('\t')
    {
        return None;
    }
    let mut title = after_hashes.trim();
    // Strip optional CommonMark closing `#` sequence preceded by whitespace.
    let without_trailing_hashes = title.trim_end_matches('#');
    if without_trailing_hashes.len() < title.len()
        && (without_trailing_hashes.is_empty()
            || without_trailing_hashes.ends_with(' ')
            || without_trailing_hashes.ends_with('\t'))
    {
        title = without_trailing_hashes.trim_end();
    }
    Some((level, title.to_string()))
}

fn is_cjk_char(c: char) -> bool {
    matches!(
        c as u32,
        0x3000..=0x303F   // CJK Symbols and Punctuation
            | 0x3040..=0x309F // Hiragana
            | 0x30A0..=0x30FF // Katakana
            | 0x3400..=0x4DBF // CJK Unified Ideographs Extension A
            | 0x4E00..=0x9FFF // CJK Unified Ideographs
            | 0xAC00..=0xD7AF // Hangul Syllables
            | 0xF900..=0xFAFF // CJK Compatibility Ideographs
            | 0xFF00..=0xFFEF // Halfwidth and Fullwidth Forms
    )
}

/// Fast, deterministic offline token estimator tuned for English/ASCII, Vietnamese diacritics,
/// punctuation, numbers, and CJK text (approximates cl100k/o200k BPE within ~10-15%).
pub fn estimate_tokens(text: &str) -> usize {
    if text.trim().is_empty() {
        return 0;
    }

    let mut tokens: usize = 0;
    let mut chars = text.chars().peekable();

    while let Some(&ch) = chars.peek() {
        if ch == '\n' {
            let mut nl_count = 0usize;
            while chars.peek() == Some(&'\n') {
                chars.next();
                nl_count += 1;
            }
            tokens += nl_count.div_ceil(2);
        } else if ch.is_whitespace() {
            // Regular horizontal whitespace merges into adjacent word tokens in BPE.
            while chars
                .peek()
                .is_some_and(|&c| c.is_whitespace() && c != '\n')
            {
                chars.next();
            }
        } else if is_cjk_char(ch) {
            let mut cjk_run = 0usize;
            while chars.peek().is_some_and(|&c| is_cjk_char(c)) {
                chars.next();
                cjk_run += 1;
            }
            // CJK characters average ~1.2-1.3 BPE tokens per character across cl100k/o200k.
            tokens += cjk_run + cjk_run / 4;
        } else if ch.is_ascii_digit() {
            let mut digits = 0usize;
            while chars.peek().is_some_and(char::is_ascii_digit) {
                chars.next();
                digits += 1;
            }
            // Modern BPE tokenizers group up to 3 ASCII digits per token.
            tokens += digits.div_ceil(3);
        } else if ch.is_alphabetic() {
            let mut total_chars = 0usize;
            let mut non_ascii = 0usize;
            while chars
                .peek()
                .is_some_and(|&c| c.is_alphanumeric() && !is_cjk_char(c))
            {
                let c = chars.next().unwrap();
                total_chars += 1;
                if !c.is_ascii() {
                    non_ascii += 1;
                }
            }
            if non_ascii == 0 {
                if total_chars <= 8 {
                    tokens += 1;
                } else {
                    tokens += total_chars.div_ceil(5);
                }
            } else {
                // Vietnamese / accented Latin syllables split into ~1-2 BPE tokens.
                tokens += (total_chars + non_ascii * 2).div_ceil(4).max(1);
            }
        } else {
            // Punctuation or symbol run.
            let mut punct_run = 0usize;
            while chars
                .peek()
                .is_some_and(|&c| !c.is_whitespace() && !c.is_alphanumeric() && !is_cjk_char(c))
            {
                chars.next();
                punct_run += 1;
            }
            tokens += punct_run.div_ceil(2);
        }
    }

    tokens.max(1)
}

// ---------------------------------------------------------------------------
// Offline PII Redaction
// ---------------------------------------------------------------------------

fn re_api_key_direct() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(concat!(
            r"(?:",
            r"\bsk-ant-[A-Za-z0-9_-]{20,}\b",
            r"|\bsk-(?:proj-|svcacct-|admin-)?[A-Za-z0-9_-]{20,}\b",
            r"|\b(?:AKIA|ASIA|ABIA|ACCA)[0-9A-Z]{16}\b",
            r"|\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{30,}\b",
            r"|\bgithub_pat_[A-Za-z0-9_]{22,}\b",
            r"|\bxox[baprs]-[0-9A-Za-z-]{10,}\b",
            r"|\b(?:sk|pk|rk)_(?:live|test)_[0-9A-Za-z]{16,}\b",
            r"|\bAIza[0-9A-Za-z_-]{35}\b",
            r"|(?i:\bBearer\s+)[A-Za-z0-9._~+/=-]{20,}\b",
            r")",
        ))
        .expect("valid api key regex")
    })
}

fn re_secret_assignment() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r#"(?i)\b((?:api[_-]?key|secret[_-]?key|access[_-]?token|auth[_-]?token|private[_-]?key|client[_-]?secret)\s*[:=]\s*["']?)([A-Za-z0-9._~+/=-]{16,})(["']?)"#,
        )
        .expect("valid secret assignment regex")
    })
}

fn re_email() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,24}\b")
            .expect("valid email regex")
    })
}

fn re_credit_card() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\b\d(?:[ -]?\d){12,18}\b").expect("valid credit card regex"))
}

fn re_national_id_vn() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b((?:CCCD|CMND|Căn\s+cước(?:\s+công\s+dân)?|Số\s+CCCD|Số\s+CMND|National\s+ID|Citizen\s+ID|ID\s*(?:No\.?|Number))\s*[:|#\t-]?\s*)(\d{12}|\d{9})\b",
        )
        .expect("valid Vietnamese national ID regex")
    })
}

fn re_standalone_national_id() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\b(\d{12}|\d{9})\b").expect("valid standalone national ID regex")
    })
}

fn is_national_id_label(label: &str) -> bool {
    let normalized = label
        .trim()
        .trim_matches(|c: char| c == '|' || c == ':' || c == '#' || c == '-' || c == '*')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    matches!(
        normalized.as_str(),
        "cccd"
            | "cmnd"
            | "số cccd"
            | "so cccd"
            | "số cmnd"
            | "so cmnd"
            | "căn cước"
            | "can cuoc"
            | "căn cước công dân"
            | "can cuoc cong dan"
            | "national id"
            | "citizen id"
            | "id no"
            | "id no."
            | "id number"
    ) || normalized.contains("cccd")
        || normalized.contains("cmnd")
        || normalized.contains("căn cước")
        || normalized.contains("can cuoc")
        || normalized.contains("national id")
        || normalized.contains("citizen id")
}

fn is_exact_national_id_digits(value: &str) -> bool {
    let trimmed = value.trim();
    (trimmed.len() == 9 || trimmed.len() == 12) && trimmed.bytes().all(|b| b.is_ascii_digit())
}

fn split_markdown_row(line: &str) -> Option<Vec<String>> {
    let trimmed = line.trim();
    if !trimmed.contains('|') {
        return None;
    }
    let inner = trimmed.trim_matches('|');
    Some(
        inner
            .split('|')
            .map(|cell| cell.trim().to_string())
            .collect(),
    )
}

fn is_markdown_separator_row(cells: &[String]) -> bool {
    !cells.is_empty()
        && cells.iter().all(|cell| {
            let t = cell.trim();
            !t.is_empty() && t.chars().all(|c| c == '-' || c == ':' || c == ' ')
        })
}

fn collect_confirmed_national_ids(text: &str, confirmed: &mut HashSet<String>) {
    for caps in re_national_id_vn().captures_iter(text) {
        if let Some(id) = caps.get(2) {
            confirmed.insert(id.as_str().to_string());
        }
    }

    let lines: Vec<&str> = text.lines().collect();
    let mut idx = 0usize;
    while idx < lines.len() {
        if let Some(headers) = split_markdown_row(lines[idx]) {
            if idx + 1 < lines.len() {
                if let Some(sep) = split_markdown_row(lines[idx + 1]) {
                    if is_markdown_separator_row(&sep) {
                        let id_cols: Vec<usize> = headers
                            .iter()
                            .enumerate()
                            .filter_map(|(col, header)| {
                                if is_national_id_label(header) {
                                    Some(col)
                                } else {
                                    None
                                }
                            })
                            .collect();
                        if !id_cols.is_empty() {
                            let mut row = idx + 2;
                            while row < lines.len() {
                                let Some(cells) = split_markdown_row(lines[row]) else {
                                    break;
                                };
                                if is_markdown_separator_row(&cells) {
                                    break;
                                }
                                for col in &id_cols {
                                    if let Some(value) = cells.get(*col) {
                                        if is_exact_national_id_digits(value) {
                                            confirmed.insert(value.trim().to_string());
                                        }
                                    }
                                }
                                row += 1;
                            }
                            idx = row;
                            continue;
                        }
                    }
                }
            }
        }

        if lines[idx].contains('\t') {
            let headers: Vec<&str> = lines[idx].split('\t').collect();
            let id_cols: Vec<usize> = headers
                .iter()
                .enumerate()
                .filter_map(|(col, header)| {
                    if is_national_id_label(header) {
                        Some(col)
                    } else {
                        None
                    }
                })
                .collect();
            if !id_cols.is_empty() {
                let mut row = idx + 1;
                while row < lines.len() && lines[row].contains('\t') {
                    let cells: Vec<&str> = lines[row].split('\t').collect();
                    for col in &id_cols {
                        if let Some(value) = cells.get(*col) {
                            if is_exact_national_id_digits(value) {
                                confirmed.insert(value.trim().to_string());
                            }
                        }
                    }
                    row += 1;
                }
                idx = row;
                continue;
            }
        }

        idx += 1;
    }
}

fn redact_structured_national_ids(
    text: &str,
    report: &mut PiiReport,
    confirmed: &mut HashSet<String>,
) -> String {
    let mut lines: Vec<String> = text.split('\n').map(ToOwned::to_owned).collect();
    let mut idx = 0usize;
    while idx < lines.len() {
        if let Some(headers) = split_markdown_row(&lines[idx]) {
            if idx + 1 < lines.len() {
                if let Some(sep) = split_markdown_row(&lines[idx + 1]) {
                    if is_markdown_separator_row(&sep) {
                        let id_cols: Vec<usize> = headers
                            .iter()
                            .enumerate()
                            .filter_map(|(col, header)| {
                                if is_national_id_label(header) {
                                    Some(col)
                                } else {
                                    None
                                }
                            })
                            .collect();
                        if !id_cols.is_empty() {
                            let mut row = idx + 2;
                            while row < lines.len() {
                                let Some(mut cells) = split_markdown_row(&lines[row]) else {
                                    break;
                                };
                                if is_markdown_separator_row(&cells) {
                                    break;
                                }
                                let mut changed = false;
                                for col in &id_cols {
                                    if let Some(value) = cells.get(*col) {
                                        if is_exact_national_id_digits(value) {
                                            confirmed.insert(value.trim().to_string());
                                            cells[*col] =
                                                PiiKind::NationalId.placeholder().to_string();
                                            report.record(PiiKind::NationalId);
                                            changed = true;
                                        }
                                    }
                                }
                                if changed {
                                    let leading_pipe = lines[row].trim_start().starts_with('|');
                                    let trailing_pipe = lines[row].trim_end().ends_with('|');
                                    let mut rebuilt = cells.join(" | ");
                                    if leading_pipe {
                                        rebuilt = format!("| {rebuilt}");
                                    }
                                    if trailing_pipe {
                                        rebuilt = format!("{rebuilt} |");
                                    }
                                    lines[row] = rebuilt;
                                }
                                row += 1;
                            }
                            idx = row;
                            continue;
                        }
                    }
                }
            }
        }

        if lines[idx].contains('\t') {
            let headers: Vec<String> = lines[idx].split('\t').map(ToOwned::to_owned).collect();
            let id_cols: Vec<usize> = headers
                .iter()
                .enumerate()
                .filter_map(|(col, header)| {
                    if is_national_id_label(header) {
                        Some(col)
                    } else {
                        None
                    }
                })
                .collect();
            if !id_cols.is_empty() {
                let mut row = idx + 1;
                while row < lines.len() && lines[row].contains('\t') {
                    let mut cells: Vec<String> =
                        lines[row].split('\t').map(ToOwned::to_owned).collect();
                    let mut changed = false;
                    for col in &id_cols {
                        if let Some(value) = cells.get(*col) {
                            if is_exact_national_id_digits(value) {
                                confirmed.insert(value.trim().to_string());
                                cells[*col] = PiiKind::NationalId.placeholder().to_string();
                                report.record(PiiKind::NationalId);
                                changed = true;
                            }
                        }
                    }
                    if changed {
                        lines[row] = cells.join("\t");
                    }
                    row += 1;
                }
                idx = row;
                continue;
            }

            // Two-column key/value TSV rows such as "CCCD\t079095012345".
            let cells: Vec<&str> = lines[idx].split('\t').collect();
            if cells.len() == 2
                && is_national_id_label(cells[0])
                && is_exact_national_id_digits(cells[1])
            {
                confirmed.insert(cells[1].trim().to_string());
                lines[idx] = format!("{}\t{}", cells[0], PiiKind::NationalId.placeholder());
                report.record(PiiKind::NationalId);
            }
        }

        idx += 1;
    }
    lines.join("\n")
}

fn redact_confirmed_national_id_repeats(
    text: &str,
    report: &mut PiiReport,
    confirmed: &HashSet<String>,
) -> String {
    if confirmed.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    let mut changed = false;
    for caps in re_standalone_national_id().captures_iter(text) {
        let full = caps.get(0).unwrap();
        let id = caps.get(1).unwrap().as_str();
        if !confirmed.contains(id) {
            continue;
        }
        out.push_str(&text[last..full.start()]);
        out.push_str(PiiKind::NationalId.placeholder());
        report.record(PiiKind::NationalId);
        last = full.end();
        changed = true;
    }
    if changed {
        out.push_str(&text[last..]);
        out
    } else {
        text.to_string()
    }
}

fn re_us_ssn() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:\b(SSN\s*[:#-]?\s*))?\b(\d{3})-(\d{2})-(\d{4})\b")
            .expect("valid US SSN regex")
    })
}

fn re_ipv4() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\b(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})\b").expect("valid ipv4 regex")
    })
}

fn re_phone() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(concat!(
            r"(?:",
            // International E.164-like numbers (+84 ..., +1 (555) 123-4567, etc.)
            r"\+\d{1,3}[\s.-]?(?:\(\d{1,4}\)[\s.-]?)?(?:\d[\s.-]?){7,12}\d\b",
            // Vietnamese mobile (10 digits: 03x, 05x, 07x, 08x, 09x)
            r"|\b0(?:3|5|7|8|9)\d(?:[\s.-]?\d){7}\b",
            // Vietnamese landline (02x xxxx xxxx or (02x) xxxx xxxx)
            r"|\(02\d{1,2}\)[\s.-]?\d{3,4}[\s.-]?\d{4}\b",
            r"|\b02\d{1,2}[\s.-]\d{3,4}[\s.-]\d{4}\b",
            // North American formatted phone ((555) 123-4567 or 555-123-4567)
            r"|\(\d{3}\)\s?\d{3}[\s.-]\d{4}\b",
            r"|\b[2-9]\d{2}[-.]\d{3}[-.]\d{4}\b",
            r")",
        ))
        .expect("valid phone regex")
    })
}

fn luhn_valid(digits: &[u8]) -> bool {
    if digits.len() < 13 || digits.len() > 19 {
        return false;
    }
    // Reject all-identical digit strings (e.g. 0000000000000000).
    if digits.iter().all(|&d| d == digits[0]) {
        return false;
    }
    let mut sum: u32 = 0;
    let mut double = false;
    for &d in digits.iter().rev() {
        let mut val = d as u32;
        if double {
            val *= 2;
            if val > 9 {
                val -= 9;
            }
        }
        sum += val;
        double = !double;
    }
    sum.is_multiple_of(10)
}

fn prev_char_before(text: &str, byte_idx: usize) -> Option<char> {
    text[..byte_idx].chars().next_back()
}

fn next_char_after(text: &str, byte_idx: usize) -> Option<char> {
    text[byte_idx..].chars().next()
}

/// Returns `true` if the character immediately after a match makes it part of a larger
/// identifier, decimal, or multi-segment dotted version (while allowing normal sentence-ending
/// periods like `"Call 0912345678."` or `"IP is 10.0.0.1."`).
fn has_continuing_suffix(text: &str, byte_idx: usize) -> bool {
    let mut iter = text[byte_idx..].chars();
    match iter.next() {
        Some(c) if c.is_ascii_alphanumeric() || c == '_' => true,
        Some('.') => iter.next().is_some_and(|c| c.is_ascii_alphanumeric()),
        _ => false,
    }
}

fn looks_like_high_entropy_secret(s: &str) -> bool {
    if s.contains("REDACTED") || s.len() < 16 {
        return false;
    }
    let has_alpha = s.bytes().any(|b| b.is_ascii_alphabetic());
    let has_digit_or_sym = s
        .bytes()
        .any(|b| b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'+' | b'/' | b'='));
    let unique_bytes = {
        let mut seen = [false; 128];
        let mut count = 0usize;
        for b in s.bytes() {
            if (b as usize) < 128 && !seen[b as usize] {
                seen[b as usize] = true;
                count += 1;
            }
        }
        count
    };
    has_alpha && has_digit_or_sym && unique_bytes >= 6
}

fn valid_ipv4_octet(s: &str) -> bool {
    if s.len() > 1 && s.starts_with('0') {
        return false;
    }
    s.parse::<u8>().is_ok()
}

fn valid_us_ssn(area: &str, group: &str, serial: &str) -> bool {
    let Ok(a) = area.parse::<u16>() else {
        return false;
    };
    let Ok(g) = group.parse::<u16>() else {
        return false;
    };
    let Ok(s) = serial.parse::<u16>() else {
        return false;
    };
    a != 0 && a != 666 && a < 900 && g != 0 && s != 0
}

/// Detect and redact sensitive PII offline using compiled `OnceLock<Regex>` patterns.
/// Ordering: ApiKey -> Email -> CreditCard (Luhn) -> NationalId -> IpAddress -> Phone.
pub fn redact_pii(text: &str) -> (String, PiiReport) {
    let mut confirmed = HashSet::new();
    collect_confirmed_national_ids(text, &mut confirmed);
    let mut report = PiiReport::default();
    let redacted = redact_pii_with_state(text, &mut report, &mut confirmed);
    (redacted, report)
}

/// Redact PII in `text`, accumulating counts into `report` and confirmed national IDs
/// into `confirmed`. Used so a document body, metadata, and warnings share one pass.
pub fn redact_pii_with_state(
    text: &str,
    report: &mut PiiReport,
    confirmed: &mut HashSet<String>,
) -> String {
    collect_confirmed_national_ids(text, confirmed);
    let mut current = redact_structured_national_ids(text, report, confirmed);

    // 1a. Direct API keys & Bearer tokens
    {
        let mut out = String::with_capacity(current.len());
        let mut last = 0usize;
        for m in re_api_key_direct().find_iter(&current) {
            out.push_str(&current[last..m.start()]);
            out.push_str(PiiKind::ApiKey.placeholder());
            report.record(PiiKind::ApiKey);
            last = m.end();
        }
        if last > 0 {
            out.push_str(&current[last..]);
            current = out;
        }
    }

    // 1b. Secret key/token assignments
    {
        let mut out = String::with_capacity(current.len());
        let mut last = 0usize;
        let mut changed = false;
        for caps in re_secret_assignment().captures_iter(&current) {
            let full = caps.get(0).unwrap();
            let prefix = caps.get(1).unwrap().as_str();
            let secret = caps.get(2).unwrap().as_str();
            let suffix = caps.get(3).unwrap().as_str();
            if looks_like_high_entropy_secret(secret) {
                out.push_str(&current[last..full.start()]);
                out.push_str(prefix);
                out.push_str(PiiKind::ApiKey.placeholder());
                out.push_str(suffix);
                report.record(PiiKind::ApiKey);
                last = full.end();
                changed = true;
            }
        }
        if changed {
            out.push_str(&current[last..]);
            current = out;
        }
    }

    // 2. Email addresses
    {
        let mut out = String::with_capacity(current.len());
        let mut last = 0usize;
        for m in re_email().find_iter(&current) {
            out.push_str(&current[last..m.start()]);
            out.push_str(PiiKind::Email.placeholder());
            report.record(PiiKind::Email);
            last = m.end();
        }
        if last > 0 {
            out.push_str(&current[last..]);
            current = out;
        }
    }

    // 3. Credit card numbers (13-19 digits validated by Luhn checksum)
    {
        let mut out = String::with_capacity(current.len());
        let mut last = 0usize;
        let mut changed = false;
        for m in re_credit_card().find_iter(&current) {
            let prev = prev_char_before(&current, m.start());
            if prev.is_some_and(|c| c == '.' || c == '+' || c.is_ascii_alphanumeric())
                || has_continuing_suffix(&current, m.end())
            {
                continue;
            }
            let digits: Vec<u8> = m
                .as_str()
                .bytes()
                .filter(u8::is_ascii_digit)
                .map(|b| b - b'0')
                .collect();
            if luhn_valid(&digits) {
                out.push_str(&current[last..m.start()]);
                out.push_str(PiiKind::CreditCard.placeholder());
                report.record(PiiKind::CreditCard);
                last = m.end();
                changed = true;
            }
        }
        if changed {
            out.push_str(&current[last..]);
            current = out;
        }
    }

    // 4a. Contextual Vietnamese CCCD / CMND / National ID
    {
        let mut out = String::with_capacity(current.len());
        let mut last = 0usize;
        let mut changed = false;
        for caps in re_national_id_vn().captures_iter(&current) {
            let full = caps.get(0).unwrap();
            let prefix = caps.get(1).unwrap().as_str();
            out.push_str(&current[last..full.start()]);
            out.push_str(prefix);
            out.push_str(PiiKind::NationalId.placeholder());
            report.record(PiiKind::NationalId);
            last = full.end();
            changed = true;
        }
        if changed {
            out.push_str(&current[last..]);
            current = out;
        }
    }

    // 4b. US SSN (XXX-XX-XXXX with valid SSA rules)
    {
        let mut out = String::with_capacity(current.len());
        let mut last = 0usize;
        let mut changed = false;
        for caps in re_us_ssn().captures_iter(&current) {
            let full = caps.get(0).unwrap();
            let area = caps.get(2).unwrap().as_str();
            let group = caps.get(3).unwrap().as_str();
            let serial = caps.get(4).unwrap().as_str();
            if !valid_us_ssn(area, group, serial) {
                continue;
            }
            let prev = prev_char_before(&current, full.start());
            let next = next_char_after(&current, full.end());
            if prev.is_some_and(|c| c == '-' || c.is_ascii_alphanumeric())
                || next.is_some_and(|c| c == '-' || c.is_ascii_alphanumeric())
            {
                continue;
            }
            out.push_str(&current[last..full.start()]);
            if let Some(prefix) = caps.get(1) {
                out.push_str(prefix.as_str());
            }
            out.push_str(PiiKind::NationalId.placeholder());
            report.record(PiiKind::NationalId);
            last = full.end();
            changed = true;
        }
        if changed {
            out.push_str(&current[last..]);
            current = out;
        }
    }

    // 5. IPv4 addresses (0-255 octets, excluding version strings like v1.2.3.4)
    {
        let mut out = String::with_capacity(current.len());
        let mut last = 0usize;
        let mut changed = false;
        for caps in re_ipv4().captures_iter(&current) {
            let full = caps.get(0).unwrap();
            let octets_ok = (1..=4).all(|i| valid_ipv4_octet(caps.get(i).unwrap().as_str()));
            if !octets_ok {
                continue;
            }
            let prev = prev_char_before(&current, full.start());
            if prev.is_some_and(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
                || has_continuing_suffix(&current, full.end())
            {
                continue;
            }
            out.push_str(&current[last..full.start()]);
            out.push_str(PiiKind::IpAddress.placeholder());
            report.record(PiiKind::IpAddress);
            last = full.end();
            changed = true;
        }
        if changed {
            out.push_str(&current[last..]);
            current = out;
        }
    }

    // 6. Phone numbers (international + Vietnamese mobile/landline + formatted US)
    {
        let mut out = String::with_capacity(current.len());
        let mut last = 0usize;
        let mut changed = false;
        for m in re_phone().find_iter(&current) {
            let matched = m.as_str();
            let prev = prev_char_before(&current, m.start());
            if prev.is_some_and(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
                || has_continuing_suffix(&current, m.end())
            {
                continue;
            }
            let digit_count = matched.bytes().filter(u8::is_ascii_digit).count();
            if !(9..=15).contains(&digit_count) {
                continue;
            }
            // Extra guard against 4-part dot-separated strings.
            if !matched.starts_with('+') && matched.split('.').count() == 4 {
                continue;
            }
            out.push_str(&current[last..m.start()]);
            out.push_str(PiiKind::Phone.placeholder());
            report.record(PiiKind::Phone);
            last = m.end();
            changed = true;
        }
        if changed {
            out.push_str(&current[last..]);
            current = out;
        }
    }

    current = redact_confirmed_national_id_repeats(&current, report, confirmed);
    current
}

/// Sanitize free-text for logs, batch reports, and error strings without touching
/// filesystem routing paths.
pub fn sanitize_display_text(text: &str) -> String {
    redact_pii(text).0
}

fn redact_optional_field(
    value: &mut Option<String>,
    report: &mut PiiReport,
    confirmed: &mut HashSet<String>,
) {
    if let Some(text) = value.as_mut() {
        *text = redact_pii_with_state(text, report, confirmed);
    }
}

fn collect_metadata_national_ids(metadata: &DocumentMetadata, confirmed: &mut HashSet<String>) {
    for value in [
        metadata.title.as_deref(),
        metadata.author.as_deref(),
        metadata.subject.as_deref(),
        metadata.created.as_deref(),
        metadata.modified.as_deref(),
        metadata.language.as_deref(),
        metadata.source_name.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        collect_confirmed_national_ids(value, confirmed);
    }
    for value in metadata.extra.values() {
        collect_confirmed_national_ids(value, confirmed);
    }
}

/// Redact free-text metadata fields in place.
pub fn redact_metadata(
    metadata: &mut DocumentMetadata,
    report: &mut PiiReport,
    confirmed: &mut HashSet<String>,
) {
    redact_optional_field(&mut metadata.title, report, confirmed);
    redact_optional_field(&mut metadata.author, report, confirmed);
    redact_optional_field(&mut metadata.subject, report, confirmed);
    redact_optional_field(&mut metadata.created, report, confirmed);
    redact_optional_field(&mut metadata.modified, report, confirmed);
    redact_optional_field(&mut metadata.language, report, confirmed);
    redact_optional_field(&mut metadata.source_name, report, confirmed);
    for value in metadata.extra.values_mut() {
        *value = redact_pii_with_state(value, report, confirmed);
    }
}

/// Return a clone of `report` with display paths and error strings sanitized.
/// Filesystem routing paths used to write outputs are left unchanged by callers.
pub fn sanitize_batch_report_for_display(report: &BatchReport) -> BatchReport {
    let mut sanitized = report.clone();
    for item in &mut sanitized.items {
        item.input_path = PathBuf::from(sanitize_display_text(&item.input_path.to_string_lossy()));
        if let Some(output) = item.output_path.as_mut() {
            *output = PathBuf::from(sanitize_display_text(&output.to_string_lossy()));
        }
        if let Some(error) = item.error.as_mut() {
            *error = sanitize_display_text(error);
        }
        // Nested conversion payloads are already sanitized when redact_pii is on.
    }
    sanitized
}

// ---------------------------------------------------------------------------
// Heading-Aware RAG Chunking
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct SectionBlock {
    byte_start: usize,
    byte_end: usize,
    is_code_fence: bool,
}

#[derive(Debug, Clone)]
struct MarkdownSection {
    heading_path: Vec<String>,
    blocks: Vec<SectionBlock>,
}

/// Build a byte-offset -> char-index lookup helper for slices of `markdown`.
fn byte_to_char_index(markdown: &str, byte_offset: usize) -> usize {
    markdown[..byte_offset].chars().count()
}

/// Trim leading/trailing whitespace from a byte span inside `markdown`.
fn trim_span(markdown: &str, start: usize, end: usize) -> Option<(usize, usize)> {
    let slice = &markdown[start..end];
    let trimmed_start = slice.len() - slice.trim_start().len();
    let trimmed_end = slice.trim_end().len();
    if trimmed_start >= trimmed_end {
        return None;
    }
    Some((start + trimmed_start, start + trimmed_end))
}

/// Split `markdown` into heading-scoped sections, keeping fenced code blocks intact.
fn parse_sections(markdown: &str) -> Vec<MarkdownSection> {
    let mut sections: Vec<MarkdownSection> = Vec::new();
    let mut heading_stack: Vec<(usize, String)> = Vec::new();
    let mut current_blocks: Vec<SectionBlock> = Vec::new();
    let mut current_has_body = false;

    let mut fence: Option<(char, usize)> = None;
    let mut block_start: Option<usize> = None;
    let mut block_is_fence = false;

    let mut offset = 0usize;
    let bytes = markdown.as_bytes();

    while offset < bytes.len() {
        let line_start = offset;
        let line_end = match markdown[offset..].find('\n') {
            Some(rel) => offset + rel,
            None => bytes.len(),
        };
        let next_offset = if line_end < bytes.len() {
            line_end + 1
        } else {
            bytes.len()
        };
        let line = &markdown[line_start..line_end];

        if let Some((fence_char, fence_len)) = fence {
            if is_closing_fence(line, fence_char, fence_len) {
                if let Some(start) = block_start.take() {
                    if let Some((s, e)) = trim_span(markdown, start, line_end) {
                        current_blocks.push(SectionBlock {
                            byte_start: s,
                            byte_end: e,
                            is_code_fence: true,
                        });
                        current_has_body = true;
                    }
                }
                fence = None;
                block_is_fence = false;
            }
            offset = next_offset;
            continue;
        }

        if let Some(open) = parse_opening_fence(line) {
            if let Some(start) = block_start.take() {
                if let Some((s, e)) = trim_span(markdown, start, line_start) {
                    current_blocks.push(SectionBlock {
                        byte_start: s,
                        byte_end: e,
                        is_code_fence: block_is_fence,
                    });
                    current_has_body = true;
                }
            }
            fence = Some(open);
            block_start = Some(line_start);
            block_is_fence = true;
            offset = next_offset;
            continue;
        }

        if line.trim().is_empty() {
            if let Some(start) = block_start.take() {
                if let Some((s, e)) = trim_span(markdown, start, line_start) {
                    current_blocks.push(SectionBlock {
                        byte_start: s,
                        byte_end: e,
                        is_code_fence: false,
                    });
                }
            }
            offset = next_offset;
            continue;
        }

        if let Some((level, title)) = parse_atx_heading(line) {
            // Close any pending paragraph block before the heading.
            if let Some(start) = block_start.take() {
                if let Some((s, e)) = trim_span(markdown, start, line_start) {
                    current_blocks.push(SectionBlock {
                        byte_start: s,
                        byte_end: e,
                        is_code_fence: false,
                    });
                    current_has_body = true;
                }
            }

            // Flush previous section if it already contains body content.
            if current_has_body && !current_blocks.is_empty() {
                sections.push(MarkdownSection {
                    heading_path: heading_stack.iter().map(|(_, t)| t.clone()).collect(),
                    blocks: std::mem::take(&mut current_blocks),
                });
                current_has_body = false;
            }

            while heading_stack.last().is_some_and(|(lvl, _)| *lvl >= level) {
                heading_stack.pop();
            }
            heading_stack.push((level, title));

            if let Some((s, e)) = trim_span(markdown, line_start, line_end) {
                current_blocks.push(SectionBlock {
                    byte_start: s,
                    byte_end: e,
                    is_code_fence: false,
                });
            }
            offset = next_offset;
            continue;
        }

        // Normal body line
        if block_start.is_none() {
            block_start = Some(line_start);
            block_is_fence = false;
        }
        current_has_body = true;
        offset = next_offset;
    }

    if let Some(start) = block_start.take() {
        if let Some((s, e)) = trim_span(markdown, start, bytes.len()) {
            current_blocks.push(SectionBlock {
                byte_start: s,
                byte_end: e,
                is_code_fence: block_is_fence,
            });
        }
    }

    if !current_blocks.is_empty() {
        sections.push(MarkdownSection {
            heading_path: heading_stack.iter().map(|(_, t)| t.clone()).collect(),
            blocks: current_blocks,
        });
    }

    sections
}

/// Split an oversized single block into sub-spans (byte_start, byte_end) each <= max_tokens
/// (splitting by line for code fences, or sentence -> word -> char boundaries for prose).
fn split_oversized_block(
    markdown: &str,
    block: &SectionBlock,
    max_tokens: usize,
) -> Vec<(usize, usize)> {
    let slice = &markdown[block.byte_start..block.byte_end];
    if estimate_tokens(slice) <= max_tokens {
        return vec![(block.byte_start, block.byte_end)];
    }

    if block.is_code_fence {
        return split_by_lines(markdown, block.byte_start, block.byte_end, max_tokens);
    }

    let sentences = split_sentence_spans(markdown, block.byte_start, block.byte_end);
    if sentences.len() > 1 {
        let mut units = Vec::new();
        for (s, e) in sentences {
            if estimate_tokens(&markdown[s..e]) <= max_tokens {
                units.push((s, e));
            } else {
                units.extend(split_by_words(markdown, s, e, max_tokens));
            }
        }
        return pack_spans(markdown, &units, max_tokens, 0);
    }

    split_by_words(markdown, block.byte_start, block.byte_end, max_tokens)
}

fn split_by_lines(
    markdown: &str,
    start: usize,
    end: usize,
    max_tokens: usize,
) -> Vec<(usize, usize)> {
    let mut line_spans = Vec::new();
    let mut pos = start;
    while pos < end {
        let line_end = match markdown[pos..end].find('\n') {
            Some(rel) => pos + rel,
            None => end,
        };
        if let Some((s, e)) = trim_span(markdown, pos, line_end) {
            if estimate_tokens(&markdown[s..e]) <= max_tokens {
                line_spans.push((s, e));
            } else {
                line_spans.extend(split_by_words(markdown, s, e, max_tokens));
            }
        }
        pos = if line_end < end { line_end + 1 } else { end };
    }
    if line_spans.is_empty() {
        return vec![(start, end)];
    }
    pack_spans(markdown, &line_spans, max_tokens, 0)
}

fn split_sentence_spans(markdown: &str, start: usize, end: usize) -> Vec<(usize, usize)> {
    let slice = &markdown[start..end];
    let mut spans = Vec::new();
    let mut seg_start = start;
    let mut iter = slice.char_indices().peekable();

    while let Some((idx, ch)) = iter.next() {
        let is_boundary = match ch {
            '.' | '!' | '?' | '。' | '！' | '？' => iter
                .peek()
                .is_none_or(|&(_, next_ch)| next_ch.is_whitespace()),
            '\n' => true,
            _ => false,
        };
        if is_boundary {
            let abs_end = start + idx + ch.len_utf8();
            if let Some((s, e)) = trim_span(markdown, seg_start, abs_end) {
                spans.push((s, e));
            }
            seg_start = abs_end;
        }
    }

    if seg_start < end {
        if let Some((s, e)) = trim_span(markdown, seg_start, end) {
            spans.push((s, e));
        }
    }

    spans
}

fn split_by_words(
    markdown: &str,
    start: usize,
    end: usize,
    max_tokens: usize,
) -> Vec<(usize, usize)> {
    let slice = &markdown[start..end];
    let mut word_spans: Vec<(usize, usize)> = Vec::new();
    let mut in_word = false;
    let mut word_start = start;

    for (idx, ch) in slice.char_indices() {
        if ch.is_whitespace() {
            if in_word {
                word_spans.push((word_start, start + idx));
                in_word = false;
            }
        } else if !in_word {
            word_start = start + idx;
            in_word = true;
        }
    }
    if in_word {
        word_spans.push((word_start, end));
    }

    if word_spans.is_empty() {
        return vec![(start, end)];
    }

    // Break any single giant token-dense word along char boundaries if needed.
    let mut safe_spans = Vec::with_capacity(word_spans.len());
    for (ws, we) in word_spans {
        if estimate_tokens(&markdown[ws..we]) <= max_tokens {
            safe_spans.push((ws, we));
        } else {
            let mut seg_s = ws;
            let mut last_ok = ws;
            for (rel, ch) in markdown[ws..we].char_indices() {
                let candidate_end = ws + rel + ch.len_utf8();
                if estimate_tokens(&markdown[seg_s..candidate_end]) > max_tokens && last_ok > seg_s
                {
                    safe_spans.push((seg_s, last_ok));
                    seg_s = last_ok;
                }
                last_ok = candidate_end;
            }
            if seg_s < we {
                safe_spans.push((seg_s, we));
            }
        }
    }

    pack_spans(markdown, &safe_spans, max_tokens, 0)
}

/// Find the earliest byte start within `[prev_start..prev_end]` whose suffix
/// fits within `overlap_tokens` while aligning to a word boundary.
fn compute_overlap_start(
    markdown: &str,
    prev_start: usize,
    prev_end: usize,
    overlap_tokens: usize,
) -> usize {
    if overlap_tokens == 0 || prev_start >= prev_end {
        return prev_end;
    }

    let slice = &markdown[prev_start..prev_end];
    let mut word_starts: Vec<usize> = Vec::new();
    let mut prev_ws = true;
    for (idx, ch) in slice.char_indices() {
        if ch.is_whitespace() {
            prev_ws = true;
        } else if prev_ws {
            word_starts.push(prev_start + idx);
            prev_ws = false;
        }
    }

    let mut chosen = prev_end;
    for &candidate in word_starts.iter().rev() {
        // Never overlap the entire previous chunk (ensure forward progress).
        if candidate <= prev_start {
            break;
        }
        let suffix = &markdown[candidate..prev_end];
        if estimate_tokens(suffix) <= overlap_tokens {
            chosen = candidate;
        } else {
            break;
        }
    }
    chosen
}

/// Pack ordered contiguous byte spans from `markdown` into chunks <= `max_tokens`,
/// optionally applying `overlap_tokens` between consecutive chunks.
fn pack_spans(
    markdown: &str,
    units: &[(usize, usize)],
    max_tokens: usize,
    overlap_tokens: usize,
) -> Vec<(usize, usize)> {
    if units.is_empty() {
        return Vec::new();
    }

    let mut chunks: Vec<(usize, usize)> = Vec::new();
    let mut cur_start = units[0].0;
    let mut cur_end = units[0].1;

    for &(u_start, u_end) in &units[1..] {
        let candidate_tokens = estimate_tokens(&markdown[cur_start..u_end]);
        if candidate_tokens <= max_tokens {
            cur_end = u_end;
        } else {
            chunks.push((cur_start, cur_end));
            let overlap_start = compute_overlap_start(markdown, cur_start, cur_end, overlap_tokens);
            // Only apply overlap if overlap + new unit fits within max_tokens.
            if overlap_start < u_start
                && estimate_tokens(&markdown[overlap_start..u_end]) <= max_tokens
            {
                cur_start = overlap_start;
            } else {
                cur_start = u_start;
            }
            cur_end = u_end;
        }
    }

    chunks.push((cur_start, cur_end));
    chunks
}

/// Split Markdown into heading-aware RAG chunks with accurate `heading_path`,
/// `token_count`, `char_start`, `char_end`, and optional token overlap.
pub fn chunk_markdown(markdown: &str, max_tokens: usize, overlap_tokens: usize) -> Vec<RagChunk> {
    if markdown.trim().is_empty() || max_tokens == 0 {
        return Vec::new();
    }

    let effective_overlap = overlap_tokens.min(max_tokens.saturating_sub(1));
    let sections = parse_sections(markdown);
    let mut results: Vec<RagChunk> = Vec::new();

    for section in sections {
        let mut atomic_units: Vec<(usize, usize)> = Vec::new();
        for block in &section.blocks {
            if estimate_tokens(&markdown[block.byte_start..block.byte_end]) <= max_tokens {
                atomic_units.push((block.byte_start, block.byte_end));
            } else {
                atomic_units.extend(split_oversized_block(markdown, block, max_tokens));
            }
        }

        let packed = pack_spans(markdown, &atomic_units, max_tokens, effective_overlap);
        for (byte_start, byte_end) in packed {
            if let Some((s, e)) = trim_span(markdown, byte_start, byte_end) {
                let text = markdown[s..e].to_string();
                let token_count = estimate_tokens(&text);
                let char_start = byte_to_char_index(markdown, s);
                let char_end = byte_to_char_index(markdown, e);
                results.push(RagChunk {
                    index: results.len(),
                    heading_path: section.heading_path.clone(),
                    text,
                    token_count,
                    char_start,
                    char_end,
                });
            }
        }
    }

    results
}

// ---------------------------------------------------------------------------
// YAML Frontmatter Rendering
// ---------------------------------------------------------------------------

/// Escape and double-quote a string safely for YAML 1.2 scalars.
fn yaml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7F => {
                out.push_str(&format!("\\u{:04X}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Render a valid YAML frontmatter block (`---\n...\n---\n\n`) for a converted document.
pub fn render_frontmatter(
    format: Format,
    metadata: &DocumentMetadata,
    token_count: usize,
    pii_report: &PiiReport,
) -> String {
    let mut out = String::from("---\n");
    out.push_str(&format!("format: {}\n", format.as_str()));

    if let Some(source) = &metadata.source_name {
        if !source.is_empty() {
            out.push_str(&format!("source: {}\n", yaml_escape(source)));
        }
    }
    if let Some(title) = &metadata.title {
        if !title.is_empty() {
            out.push_str(&format!("title: {}\n", yaml_escape(title)));
        }
    }
    if let Some(author) = &metadata.author {
        if !author.is_empty() {
            out.push_str(&format!("author: {}\n", yaml_escape(author)));
        }
    }
    if let Some(language) = &metadata.language {
        if !language.is_empty() {
            out.push_str(&format!("language: {}\n", yaml_escape(language)));
        }
    }
    if let Some(pages) = metadata.page_count {
        out.push_str(&format!("pages: {pages}\n"));
    }
    if let Some(sheets) = metadata.sheet_count {
        out.push_str(&format!("sheets: {sheets}\n"));
    }
    if let Some(slides) = metadata.slide_count {
        out.push_str(&format!("slides: {slides}\n"));
    }

    out.push_str(&format!("words: {}\n", metadata.word_count));
    out.push_str(&format!("tokens: {token_count}\n"));
    out.push_str(&format!("pii_redacted: {}\n", pii_report.total_redactions));

    let converted_at = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
    out.push_str(&format!("converted_at: {}\n", yaml_escape(&converted_at)));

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
        let mut report = PiiReport::default();
        let mut confirmed = HashSet::new();
        collect_confirmed_national_ids(&normalized, &mut confirmed);
        collect_metadata_national_ids(&parsed.metadata, &mut confirmed);
        for warning in &parsed.warnings {
            collect_confirmed_national_ids(warning, &mut confirmed);
        }

        let body = redact_pii_with_state(&normalized, &mut report, &mut confirmed);
        redact_metadata(&mut parsed.metadata, &mut report, &mut confirmed);
        for warning in &mut parsed.warnings {
            *warning = redact_pii_with_state(warning, &mut report, &mut confirmed);
        }
        (body, report)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_preserves_fenced_code_and_fixes_headings() {
        let raw = "\r\n\r\nIntro line   \r\n# Heading 1  \r\nBody text\r\n\r\n\r\n\r\n```rust\r\n# not a heading   \r\n\r\n\r\nfn main() {}\r\n```\r\n\r\n\r\n## Heading 2\r\nEnd   \r\n\r\n";
        let norm = normalize_markdown(raw);
        assert!(norm.starts_with("Intro line\n\n# Heading 1\n\nBody text\n\n```rust\n"));
        // Inside fenced code block, triple newlines and `# not a heading   ` remain intact.
        assert!(norm.contains("# not a heading   \n\n\nfn main() {}\n```\n\n## Heading 2\n\nEnd\n"));
        assert!(!norm.contains('\r'));
    }

    #[test]
    fn normalize_empty_and_whitespace_returns_empty() {
        assert_eq!(normalize_markdown(""), "");
        assert_eq!(normalize_markdown("   \r\n\t\n  "), "");
    }

    #[test]
    fn estimate_tokens_english_vietnamese_cjk() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("   \n\t  "), 0);

        let en = "The quick brown fox jumps over the lazy dog.";
        let en_tokens = estimate_tokens(en);
        assert!((9..=12).contains(&en_tokens), "en_tokens={en_tokens}");

        let vi = "Xin chào thế giới, đây là công cụ chuyển đổi tài liệu tiếng Việt.";
        let vi_tokens = estimate_tokens(vi);
        assert!((18..=32).contains(&vi_tokens), "vi_tokens={vi_tokens}");

        let cjk = "純粋なRustで高速にドキュメントを変換します";
        let cjk_tokens = estimate_tokens(cjk);
        assert!((18..=32).contains(&cjk_tokens), "cjk_tokens={cjk_tokens}");
    }

    #[test]
    fn redact_pii_detects_all_kinds_without_false_positives() {
        // Construct realistic synthetic secrets dynamically to avoid scanner triggers.
        let openai_key = format!("sk-proj-{}", "AbCdEfGhIjKlMnOpQrStUvWxYz123456");
        let aws_key = format!("AKIA{}", "IOSFODNN7EXAMPLE");
        let gh_key = format!("ghp_{}", "1234567890abcdef1234567890abcdef1234");
        let stripe_key = format!("sk_live_{}", "51H8x9FakeKeyValue1234567890");
        let slack_key = format!("xoxb-{}", "123456789012-123456789012-abcdefghijklmnop");
        let valid_visa = format!("{}-{}-{}-{}", "4532", "0151", "1283", "0366"); // Luhn valid

        let input = format!(
            "Keys: {openai_key}, {aws_key}, {gh_key}, {stripe_key}, {slack_key}\n\
             Email: minh.nguyen@example.com\n\
             Card: {valid_visa}\n\
             CCCD: 079095012345 and SSN: 123-45-6789\n\
             IP: 192.168.1.42\n\
             VN Mobile: 0912 345 678, Intl: +84 908 111 222, US: (415) 555-2671\n\
             Safe: v1.2.3.4, release 2026-12-29, order 1234567890123456 (invalid Luhn), count 2025."
        );

        let (redacted, report) = redact_pii(&input);

        assert_eq!(report.count(PiiKind::ApiKey), 5);
        assert_eq!(report.count(PiiKind::Email), 1);
        assert_eq!(report.count(PiiKind::CreditCard), 1);
        assert_eq!(report.count(PiiKind::NationalId), 2);
        assert_eq!(report.count(PiiKind::IpAddress), 1);
        assert_eq!(report.count(PiiKind::Phone), 3);
        assert_eq!(report.total_redactions, 13);

        assert!(!redacted.contains(&openai_key));
        assert!(!redacted.contains("minh.nguyen@example.com"));
        assert!(!redacted.contains(&valid_visa));
        assert!(!redacted.contains("079095012345"));
        assert!(!redacted.contains("123-45-6789"));
        assert!(!redacted.contains("192.168.1.42"));
        assert!(!redacted.contains("0912 345 678"));
        assert!(!redacted.contains("+84 908 111 222"));

        // Ensure non-PII items remain untouched.
        assert!(redacted.contains("v1.2.3.4"));
        assert!(redacted.contains("2026-12-29"));
        assert!(redacted.contains("1234567890123456"));
        assert!(redacted.contains("count 2025."));
    }

    #[test]
    fn redact_pii_luhn_rejects_invalid_and_all_zeros() {
        assert!(!luhn_valid(&[0; 16]));
        assert!(!luhn_valid(&[
            1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 1, 2, 3, 4, 5, 6
        ]));
        assert!(luhn_valid(&[
            4, 5, 3, 2, 0, 1, 5, 1, 1, 2, 8, 3, 0, 3, 6, 6
        ]));
    }

    #[test]
    fn chunk_markdown_tracks_heading_hierarchy_and_overlap() {
        let md = "\
# Root Title

Intro paragraph with enough words to represent a short overview of the architecture.

## Section A

Paragraph one about Rust performance and zero runtime dependencies in desktop applications.

Paragraph two about streaming parsers and memory efficiency across large office documents.

Paragraph three about Unicode handling for Vietnamese and CJK scripts in Markdown output.

### Subsection A.1

```rust
fn hello() {
    println!(\"keep fence together\");
}
```

## Section B

Final summary paragraph.
";

        let chunks = chunk_markdown(md, 28, 8);
        assert!(
            chunks.len() >= 4,
            "expected >=4 chunks, got {}",
            chunks.len()
        );

        // Sequential indices & valid char offsets matching slices of `md`.
        let chars: Vec<char> = md.chars().collect();
        for (i, ch) in chunks.iter().enumerate() {
            assert_eq!(ch.index, i);
            assert!(ch.char_start < ch.char_end);
            assert!(ch.char_end <= chars.len());
            let reconstructed: String = chars[ch.char_start..ch.char_end].iter().collect();
            assert_eq!(reconstructed, ch.text);
            assert_eq!(ch.token_count, estimate_tokens(&ch.text));
        }

        // Heading paths follow nested hierarchy.
        assert_eq!(chunks[0].heading_path, vec!["Root Title"]);
        assert!(chunks
            .iter()
            .any(|c| c.heading_path == vec!["Root Title", "Section A"]));
        assert!(chunks
            .iter()
            .any(|c| c.heading_path == vec!["Root Title", "Section A", "Subsection A.1"]));
        assert_eq!(
            chunks.last().unwrap().heading_path,
            vec!["Root Title", "Section B"]
        );

        // Fenced code block was not split mid-fence.
        let code_chunk = chunks
            .iter()
            .find(|c| c.text.contains("```rust"))
            .expect("code chunk");
        assert!(code_chunk.text.contains("println!"));
        assert!(code_chunk.text.ends_with("```"));

        // Overlap within multi-chunk Section A: adjacent chunks share char range.
        let sec_a: Vec<&RagChunk> = chunks
            .iter()
            .filter(|c| c.heading_path == vec!["Root Title", "Section A"])
            .collect();
        assert!(sec_a.len() >= 2, "Section A should split into >=2 chunks");
        assert!(
            sec_a[1].char_start < sec_a[0].char_end,
            "expected overlap between consecutive Section A chunks"
        );
    }

    #[test]
    fn render_frontmatter_escapes_yaml_and_includes_fields() {
        let mut meta = DocumentMetadata {
            title: Some("Q4 Report: \"AI & RAG\" #1\nLine2".to_string()),
            author: Some("Nguyễn Văn A".to_string()),
            language: Some("vi".to_string()),
            source_name: Some("bao-cao: 2026.pdf".to_string()),
            page_count: Some(12),
            word_count: 850,
            ..Default::default()
        };
        meta.sheet_count = None;
        let mut pii = PiiReport::default();
        pii.record(PiiKind::Email);
        pii.record(PiiKind::Phone);

        let fm = render_frontmatter(Format::Pdf, &meta, 1234, &pii);
        assert!(fm.starts_with("---\n"));
        assert!(fm.ends_with("---\n\n"));
        assert!(fm.contains("format: pdf\n"));
        assert!(fm.contains("source: \"bao-cao: 2026.pdf\"\n"));
        assert!(fm.contains("title: \"Q4 Report: \\\"AI & RAG\\\" #1\\nLine2\"\n"));
        assert!(fm.contains("author: \"Nguyễn Văn A\"\n"));
        assert!(fm.contains("language: \"vi\"\n"));
        assert!(fm.contains("pages: 12\n"));
        assert!(fm.contains("words: 850\n"));
        assert!(fm.contains("tokens: 1234\n"));
        assert!(fm.contains("pii_redacted: 2\n"));
        assert!(fm.contains("converted_at: \"20"));
    }

    #[test]
    fn apply_postprocessing_respects_contract() {
        let parsed = ParsedDocument {
            markdown: "# Báo cáo\nLiên hệ: alice@example.com hoặc 0912345678.\n".to_string(),
            metadata: DocumentMetadata {
                title: Some("Báo cáo".to_string()),
                ..Default::default()
            },
            warnings: vec!["minor warning".to_string()],
        };
        let opts = ConvertOptions {
            frontmatter: true,
            redact_pii: true,
            chunk_max_tokens: Some(64),
            chunk_overlap: 8,
            ..Default::default()
        };
        let res = apply_postprocessing(parsed, Format::Docx, &opts, 42);
        assert!(!res.raw_markdown.starts_with("---\n"));
        assert!(res.markdown.starts_with("---\n"));
        assert!(res.markdown.ends_with(&res.raw_markdown));
        assert_eq!(res.pii_report.total_redactions, 2);
        assert!(!res.raw_markdown.contains("alice@example.com"));
        assert!(!res.raw_markdown.contains("0912345678"));
        assert_eq!(res.chunks.len(), 1);
        assert_eq!(res.elapsed_ms, 42);
        assert!(res.token_count > 0);
        assert!(res.metadata.word_count > 0);
    }

    #[test]
    fn redact_pii_bearer_secret_assignment_and_sentence_periods() {
        let ant_key = format!("sk-ant-api03-{}", "abcdefghijklmnopqrstuvwxyz123456");
        let gh_pat = format!("github_pat_{}", "11AAAAAA0123456789abcdefghijkl");
        let bearer = format!("Bearer {}", "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9abc");
        let assigned = format!("api_key = \"{}\"", "Ab12Cd34Ef56Gh78Ij90Kl");
        let input = format!(
            "Anthropic: {ant_key}.\n\
             PAT: {gh_pat}.\n\
             Auth: {bearer}.\n\
             Config: {assigned}\n\
             Host: 10.20.30.40.\n\
             Office: 024-3825-1234.\n\
             Not IP: 1.2.3.4.5 and 999.1.2.3 and v2.3.4.5."
        );

        let (redacted, report) = redact_pii(&input);
        assert_eq!(report.count(PiiKind::ApiKey), 4);
        assert_eq!(report.count(PiiKind::IpAddress), 1);
        assert_eq!(report.count(PiiKind::Phone), 1);
        assert!(redacted.contains("api_key = \"[REDACTED_SECRET]\""));
        assert!(redacted.contains("Host: [REDACTED_IP]."));
        assert!(redacted.contains("Office: [REDACTED_PHONE]."));
        assert!(redacted.contains("1.2.3.4.5"));
        assert!(redacted.contains("999.1.2.3"));
        assert!(redacted.contains("v2.3.4.5"));
    }

    #[test]
    fn apply_postprocessing_redacts_metadata_and_warnings() {
        let parsed = ParsedDocument {
            markdown: "Body contact: body@example.com\n".to_string(),
            metadata: DocumentMetadata {
                title: Some("Invoice for title@example.com".to_string()),
                author: Some("author@example.com".to_string()),
                subject: Some("Subject CCCD: 079095012345".to_string()),
                created: Some("created by created@example.com".to_string()),
                modified: Some("modified by modified@example.com".to_string()),
                language: Some("vi".to_string()),
                source_name: Some("source@example.com.html".to_string()),
                extra: {
                    let mut extra = std::collections::BTreeMap::new();
                    extra.insert(
                        "keywords".to_string(),
                        "reach extra@example.com".to_string(),
                    );
                    extra
                },
                ..Default::default()
            },
            warnings: vec!["Parser saw warn@example.com".to_string()],
        };
        let opts = ConvertOptions {
            frontmatter: true,
            redact_pii: true,
            ..Default::default()
        };
        let res = apply_postprocessing(parsed.clone(), Format::Html, &opts, 1);
        assert!(!res.markdown.contains("title@example.com"));
        assert!(!res.markdown.contains("author@example.com"));
        assert!(!res.markdown.contains("body@example.com"));
        assert_eq!(
            res.metadata.title.as_deref(),
            Some("Invoice for [REDACTED_EMAIL]")
        );
        assert_eq!(res.metadata.author.as_deref(), Some("[REDACTED_EMAIL]"));
        assert!(res
            .metadata
            .subject
            .as_deref()
            .is_some_and(|s| s.contains("[REDACTED_ID]")));
        assert_eq!(
            res.metadata.extra.get("keywords").map(String::as_str),
            Some("reach [REDACTED_EMAIL]")
        );
        assert_eq!(
            res.warnings,
            vec!["Parser saw [REDACTED_EMAIL]".to_string()]
        );
        assert!(res.pii_report.total_redactions >= 8);

        // Cached ParsedDocument stays raw for later reprocessing.
        assert_eq!(
            parsed.metadata.title.as_deref(),
            Some("Invoice for title@example.com")
        );
        assert!(parsed.markdown.contains("body@example.com"));
    }

    #[test]
    fn redact_pii_handles_labelled_cccd_tables_and_repeats() {
        let table = "\
| Name | CCCD | Invoice |\n\
| --- | --- | --- |\n\
| An | 079095012345 | 123456789012 |\n\
\n\
Repeat later: 079095012345\n\
Bare invoice: 123456789012\n";
        let (redacted, report) = redact_pii(table);
        assert!(redacted.contains("[REDACTED_ID]"));
        assert!(!redacted.contains("079095012345"));
        assert!(redacted.contains("123456789012"));
        assert_eq!(report.count(PiiKind::NationalId), 2);

        let tsv = "CCCD\tInvoice\n079095012345\t123456789012\n";
        let (tsv_redacted, tsv_report) = redact_pii(tsv);
        assert!(!tsv_redacted.contains("079095012345"));
        assert!(tsv_redacted.contains("123456789012"));
        assert_eq!(tsv_report.count(PiiKind::NationalId), 1);

        let bare = "Order 079095012345 shipped";
        let (bare_redacted, bare_report) = redact_pii(bare);
        assert!(bare_redacted.contains("079095012345"));
        assert_eq!(bare_report.count(PiiKind::NationalId), 0);
    }

    #[test]
    fn redact_pii_does_not_treat_generic_id_or_invoice_id_as_cccd() {
        let prose = "ID: 123456789012\nInvoice ID: 123456789012\nCCCD: 079095012345\n";
        let (redacted, report) = redact_pii(prose);
        assert!(redacted.contains("ID: 123456789012"));
        assert!(redacted.contains("Invoice ID: 123456789012"));
        assert!(!redacted.contains("079095012345"));
        assert!(redacted.contains("CCCD: [REDACTED_ID]"));
        assert_eq!(report.count(PiiKind::NationalId), 1);

        let table = "\
| Name | ID | Invoice ID |\n\
| --- | --- | --- |\n\
| An | 123456789012 | 123456789012 |\n";
        let (table_redacted, table_report) = redact_pii(table);
        assert!(table_redacted.contains("123456789012"));
        assert_eq!(table_report.count(PiiKind::NationalId), 0);
    }

    #[test]
    fn chunk_markdown_handles_oversized_code_block_and_clamped_overlap() {
        let mut big_code = String::from("# Code\n\n```rust\n");
        for i in 0..25 {
            big_code.push_str(&format!(
                "let value_{i} = compute_something({i}, {i} + 1);\n"
            ));
        }
        big_code.push_str("```\n");

        // Passing overlap >= max_tokens must clamp safely without infinite loops.
        let chunks = chunk_markdown(&big_code, 30, 50);
        assert!(chunks.len() >= 3);
        for (idx, c) in chunks.iter().enumerate() {
            assert_eq!(c.index, idx);
            assert_eq!(c.heading_path, vec!["Code"]);
            assert!(c.char_start < c.char_end);
        }
    }
}
