use crate::gui::theme::ThemeMode;
use markdesk_core::batch::collect_supported_files;
use markdesk_core::detect::detect_from_extension;
use markdesk_core::{
    BatchOptions, ConversionResult, ConvertOptions, Format, ParsedDocument, RagChunk,
};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Split,
    Raw,
    Rendered,
    Chunks,
    Metadata,
}

impl ViewMode {
    pub const ALL: &'static [ViewMode] = &[
        ViewMode::Split,
        ViewMode::Raw,
        ViewMode::Rendered,
        ViewMode::Chunks,
        ViewMode::Metadata,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ViewMode::Split => "Split View",
            ViewMode::Raw => "Raw Markdown",
            ViewMode::Rendered => "Rendered",
            ViewMode::Chunks => "RAG Chunks",
            ViewMode::Metadata => "Metadata & JSON",
        }
    }

    pub fn supports_find(self) -> bool {
        matches!(self, ViewMode::Split | ViewMode::Raw | ViewMode::Chunks)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChunkPreset {
    Off,
    Tokens256,
    Tokens512,
    Tokens1024,
    Tokens2048,
}

impl ChunkPreset {
    pub const ALL: &'static [ChunkPreset] = &[
        ChunkPreset::Off,
        ChunkPreset::Tokens256,
        ChunkPreset::Tokens512,
        ChunkPreset::Tokens1024,
        ChunkPreset::Tokens2048,
    ];

    pub fn as_option(self) -> Option<usize> {
        match self {
            ChunkPreset::Off => None,
            ChunkPreset::Tokens256 => Some(256),
            ChunkPreset::Tokens512 => Some(512),
            ChunkPreset::Tokens1024 => Some(1024),
            ChunkPreset::Tokens2048 => Some(2048),
        }
    }

    pub fn default_overlap(self) -> usize {
        match self {
            ChunkPreset::Off => 0,
            ChunkPreset::Tokens256 => 32,
            ChunkPreset::Tokens512 => 64,
            ChunkPreset::Tokens1024 => 100,
            ChunkPreset::Tokens2048 => 128,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ChunkPreset::Off => "Off",
            ChunkPreset::Tokens256 => "256",
            ChunkPreset::Tokens512 => "512",
            ChunkPreset::Tokens1024 => "1024",
            ChunkPreset::Tokens2048 => "2048",
        }
    }
}

#[derive(Debug, Clone)]
pub enum ItemStatus {
    Converting,
    Done(Box<ConversionResult>),
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct QueueItem {
    pub id: u64,
    pub path: PathBuf,
    pub display_name: String,
    pub format: Format,
    pub status: ItemStatus,
    pub generation: u64,
    /// Cached intermediate parse result enabling instant in-memory re-processing
    /// when Frontmatter, PII Redaction, or Chunk Preset options change.
    pub parsed: Option<(Format, ParsedDocument)>,
}

impl QueueItem {
    pub fn result(&self) -> Option<&ConversionResult> {
        match &self.status {
            ItemStatus::Done(res) => Some(res),
            _ => None,
        }
    }

    pub fn is_converting(&self) -> bool {
        matches!(self.status, ItemStatus::Converting)
    }
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub message: String,
    pub is_error: bool,
    pub created_at: Instant,
}

impl Toast {
    pub const LIFETIME: Duration = Duration::from_secs(4);

    pub fn is_expired(&self) -> bool {
        self.created_at.elapsed() >= Self::LIFETIME
    }
}

/// Successful output from a background parse + post-process worker.
#[derive(Debug, Clone)]
pub struct ParsedWorkerOutput {
    pub format: Format,
    pub parsed: ParsedDocument,
    pub result: ConversionResult,
}

/// Message delivered from background conversion threads back to the UI thread.
pub struct WorkerResult {
    pub item_id: u64,
    pub generation: u64,
    pub options_rev: u64,
    pub outcome: Result<ParsedWorkerOutput, String>,
}

/// Descriptor for a single background conversion job.
#[derive(Debug, Clone)]
pub struct ConversionJob {
    pub item_id: u64,
    pub path: PathBuf,
    pub generation: u64,
}

pub struct WorkbenchState {
    pub items: Vec<QueueItem>,
    pub selected_id: Option<u64>,
    next_id: u64,
    pub generation: u64,
    pub options_rev: u64,
    pub frontmatter: bool,
    pub redact_pii: bool,
    pub chunk_preset: ChunkPreset,
    pub view_mode: ViewMode,
    pub theme: ThemeMode,
    pub toast: Option<Toast>,
    pub batch_total: usize,
    pub batch_done: usize,
    pub json_expanded: bool,
    pub find_open: bool,
    pub find_query: String,
    pub find_case_sensitive: bool,
    pub find_active_match: usize,
    pub find_focus_requested: bool,
    pub find_scroll_requested: bool,
    pub pending_reprocess: Vec<ReprocessJob>,
}

/// Background job that re-applies post-processing to a cached parse.
#[derive(Debug, Clone)]
pub struct ReprocessJob {
    pub item_id: u64,
    pub generation: u64,
    pub options_rev: u64,
    pub format: Format,
    pub parsed: ParsedDocument,
    pub elapsed_ms: u64,
}

impl Default for WorkbenchState {
    fn default() -> Self {
        Self::new()
    }
}

impl WorkbenchState {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            selected_id: None,
            next_id: 1,
            generation: 1,
            options_rev: 1,
            frontmatter: true,
            redact_pii: false,
            chunk_preset: ChunkPreset::Tokens512,
            view_mode: ViewMode::Split,
            theme: ThemeMode::Dark,
            toast: None,
            batch_total: 0,
            batch_done: 0,
            json_expanded: false,
            find_open: false,
            find_query: String::new(),
            find_case_sensitive: false,
            find_active_match: 0,
            find_focus_requested: false,
            find_scroll_requested: false,
            pending_reprocess: Vec::new(),
        }
    }

    pub fn convert_options(&self) -> ConvertOptions {
        ConvertOptions {
            frontmatter: self.frontmatter,
            chunk_max_tokens: self.chunk_preset.as_option(),
            chunk_overlap: self.chunk_preset.default_overlap(),
            redact_pii: self.redact_pii,
            ..ConvertOptions::default()
        }
    }

    /// Expand any directories into supported files and enqueue them for background conversion.
    pub fn enqueue_paths(&mut self, inputs: Vec<PathBuf>) -> Vec<ConversionJob> {
        let mut expanded = Vec::new();
        for path in inputs {
            if path.is_dir() {
                let batch_opts = BatchOptions::default();
                if let Ok(found) = collect_supported_files(&path, &batch_opts) {
                    expanded.extend(found);
                }
            } else {
                expanded.push(path);
            }
        }

        if expanded.is_empty() {
            return Vec::new();
        }

        let mut jobs = Vec::new();

        for path in expanded {
            if let Some(existing) = self.items.iter_mut().find(|it| it.path == path) {
                self.generation += 1;
                let item_gen = self.generation;
                existing.parsed = None;
                existing.status = ItemStatus::Converting;
                existing.generation = item_gen;
                jobs.push(ConversionJob {
                    item_id: existing.id,
                    path: existing.path.clone(),
                    generation: item_gen,
                });
                continue;
            }

            let id = self.next_id;
            self.next_id += 1;
            let item_gen = self.generation;
            let display_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| path.display().to_string());
            let format = detect_from_extension(&path);

            self.items.push(QueueItem {
                id,
                path: path.clone(),
                display_name,
                format,
                status: ItemStatus::Converting,
                generation: item_gen,
                parsed: None,
            });

            if self.selected_id.is_none() {
                self.selected_id = Some(id);
            }

            jobs.push(ConversionJob {
                item_id: id,
                path,
                generation: item_gen,
            });
        }

        if !jobs.is_empty() {
            if self.in_flight_count() == jobs.len() {
                self.batch_total = jobs.len();
                self.batch_done = 0;
            } else {
                self.batch_total += jobs.len();
            }
        }

        jobs
    }

    /// Re-run full conversion from disk on all queued documents with current options.
    pub fn prepare_reconvert_all(&mut self) -> Vec<ConversionJob> {
        if self.items.is_empty() {
            return Vec::new();
        }
        self.generation += 1;
        let current_gen = self.generation;
        let mut jobs = Vec::with_capacity(self.items.len());
        for item in &mut self.items {
            item.parsed = None;
            item.status = ItemStatus::Converting;
            item.generation = current_gen;
            jobs.push(ConversionJob {
                item_id: item.id,
                path: item.path.clone(),
                generation: current_gen,
            });
        }
        self.batch_total = jobs.len();
        self.batch_done = 0;
        jobs
    }

    /// Mark cached items as converting and queue background reprocessing so option
    /// toggles cannot leave a stale unredacted preview, copy, save, or export.
    pub fn begin_reprocess_cached(&mut self) -> Vec<ReprocessJob> {
        self.options_rev += 1;
        let rev = self.options_rev;
        let mut jobs = Vec::new();
        for item in &mut self.items {
            let Some((format, parsed)) = item.parsed.clone() else {
                continue;
            };
            self.generation += 1;
            item.generation = self.generation;
            item.status = ItemStatus::Converting;
            jobs.push(ReprocessJob {
                item_id: item.id,
                generation: item.generation,
                options_rev: rev,
                format,
                parsed,
                elapsed_ms: 0,
            });
        }
        jobs
    }

    /// Apply a completed background conversion result (ignoring stale generations).
    /// If post-processing options changed while the worker was in flight, re-applies
    /// current options from the freshly parsed document in memory.
    pub fn apply_worker_result(&mut self, msg: WorkerResult) {
        let current_options_rev = self.options_rev;
        let latest_opts = if msg.options_rev != current_options_rev {
            Some(self.convert_options())
        } else {
            None
        };

        if let Some(item) = self.items.iter_mut().find(|it| it.id == msg.item_id) {
            if item.generation != msg.generation {
                return;
            }
            let initial_parse = item.parsed.is_none();
            match msg.outcome {
                Ok(output) => {
                    item.format = output.format;
                    item.parsed = Some((output.format, output.parsed.clone()));
                    if latest_opts.is_some() {
                        item.status = ItemStatus::Converting;
                        self.pending_reprocess.push(ReprocessJob {
                            item_id: item.id,
                            generation: item.generation,
                            options_rev: current_options_rev,
                            format: output.format,
                            parsed: output.parsed,
                            elapsed_ms: output.result.elapsed_ms,
                        });
                    } else {
                        item.status = ItemStatus::Done(Box::new(output.result));
                    }
                }
                Err(err) => {
                    if initial_parse {
                        item.parsed = None;
                    }
                    item.status = ItemStatus::Failed(err);
                }
            }
            if initial_parse {
                self.batch_done = (self.batch_done + 1).min(self.batch_total);
            }
            if self.in_flight_count() == 0 {
                self.batch_total = 0;
                self.batch_done = 0;
            }
        }
    }

    pub fn remove_item(&mut self, id: u64) {
        if let Some(idx) = self.items.iter().position(|it| it.id == id) {
            self.items.remove(idx);
            if self.selected_id == Some(id) {
                self.selected_id = if self.items.is_empty() {
                    None
                } else {
                    let next_idx = idx.min(self.items.len() - 1);
                    Some(self.items[next_idx].id)
                };
            }
        }
        if self.in_flight_count() == 0 {
            self.batch_total = 0;
            self.batch_done = 0;
        }
    }

    pub fn clear_queue(&mut self) {
        self.generation += 1;
        self.items.clear();
        self.selected_id = None;
        self.batch_total = 0;
        self.batch_done = 0;
    }

    pub fn selected_item(&self) -> Option<&QueueItem> {
        let id = self.selected_id?;
        self.items.iter().find(|it| it.id == id)
    }

    pub fn in_flight_count(&self) -> usize {
        self.items.iter().filter(|it| it.is_converting()).count()
    }

    pub fn completed_count(&self) -> usize {
        self.items.iter().filter(|it| it.result().is_some()).count()
    }

    pub fn total_tokens(&self) -> usize {
        self.items
            .iter()
            .filter_map(|it| it.result().map(|r| r.token_count))
            .sum()
    }

    pub fn total_pii_redacted(&self) -> usize {
        self.items
            .iter()
            .filter_map(|it| it.result().map(|r| r.pii_report.total_redactions))
            .sum()
    }

    pub fn active_progress(&self) -> Option<(usize, usize)> {
        if self.in_flight_count() > 0 && self.batch_total > 0 {
            Some((self.batch_done, self.batch_total))
        } else {
            None
        }
    }

    pub fn set_toast(&mut self, message: impl Into<String>, is_error: bool) {
        self.toast = Some(Toast {
            message: message.into(),
            is_error,
            created_at: Instant::now(),
        });
    }

    pub fn prune_expired_toast(&mut self) {
        if self.toast.as_ref().is_some_and(Toast::is_expired) {
            self.toast = None;
        }
    }

    /// Open and focus the inline Find bar, switching to Raw Markdown if the
    /// current view does not support Find (Rendered or Metadata).
    pub fn open_find(&mut self) {
        self.find_open = true;
        self.find_focus_requested = true;
        if self.selected_item().is_some() && !self.view_mode.supports_find() {
            self.view_mode = ViewMode::Raw;
        }
    }

    /// Close the inline Find bar.
    pub fn close_find(&mut self) {
        self.find_open = false;
        self.find_focus_requested = false;
    }

    /// Advance or rewind the active match index within `0..total`.
    pub fn step_find_match(&mut self, total: usize, forward: bool) {
        if total == 0 {
            self.find_active_match = 0;
        } else if forward {
            self.find_active_match = (self.find_active_match + 1) % total;
        } else if self.find_active_match == 0 {
            self.find_active_match = total - 1;
        } else {
            self.find_active_match = (self.find_active_match - 1).min(total - 1);
        }
        self.find_scroll_requested = true;
    }
}

/// Find all non-overlapping UTF-8 byte ranges `(start, end)` matching `query` in `haystack`.
/// Safe for arbitrary Unicode (including Vietnamese diacritics and multi-char lowercase expansions).
pub fn find_match_ranges(haystack: &str, query: &str, case_sensitive: bool) -> Vec<(usize, usize)> {
    if query.is_empty() || haystack.is_empty() {
        return Vec::new();
    }

    if case_sensitive {
        return haystack
            .match_indices(query)
            .map(|(start, m)| (start, start + m.len()))
            .collect();
    }

    if haystack.is_ascii() && query.is_ascii() {
        let h_lower = haystack.to_ascii_lowercase();
        let q_lower = query.to_ascii_lowercase();
        return h_lower
            .match_indices(&q_lower)
            .map(|(start, m)| (start, start + m.len()))
            .collect();
    }

    let q_chars: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    if q_chars.is_empty() {
        return Vec::new();
    }

    let mut lowered: Vec<(char, usize, usize)> = Vec::with_capacity(haystack.len());
    for (byte_start, ch) in haystack.char_indices() {
        let byte_end = byte_start + ch.len_utf8();
        for lc in ch.to_lowercase() {
            lowered.push((lc, byte_start, byte_end));
        }
    }

    let q_len = q_chars.len();
    if lowered.len() < q_len {
        return Vec::new();
    }

    let mut ranges = Vec::new();
    let mut i = 0usize;
    while i + q_len <= lowered.len() {
        let matched = (0..q_len).all(|j| lowered[i + j].0 == q_chars[j]);
        if matched {
            let start = lowered[i].1;
            let end = lowered[i + q_len - 1].2;
            ranges.push((start, end));
            i += q_len;
        } else {
            i += 1;
        }
    }
    ranges
}

/// Return `(chunk_vec_index, match_count)` for every chunk whose text or heading path
/// matches `query`.
pub fn matching_chunk_matches(
    chunks: &[RagChunk],
    query: &str,
    case_sensitive: bool,
) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return chunks.iter().enumerate().map(|(idx, _)| (idx, 0)).collect();
    }

    let mut matched = Vec::new();
    for (idx, chunk) in chunks.iter().enumerate() {
        let text_hits = find_match_ranges(&chunk.text, query, case_sensitive).len();
        let heading_hits: usize = chunk
            .heading_path
            .iter()
            .map(|h| find_match_ranges(h, query, case_sensitive).len())
            .sum();
        let total = text_hits + heading_hits;
        if total > 0 {
            matched.push((idx, total));
        }
    }
    matched
}

/// Format token counts compactly (e.g. `420 tok`, `1.2k tok`, `14.5k tok`).
pub fn format_token_count(tokens: usize) -> String {
    if tokens >= 1_000_000 {
        format!("{:.2}M tok", tokens as f64 / 1_000_000.0)
    } else if tokens >= 1_000 {
        format!("{:.1}k tok", tokens as f64 / 1_000.0)
    } else {
        format!("{tokens} tok")
    }
}

/// Format byte sizes cleanly for metadata display.
pub fn format_file_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    if bytes as f64 >= MB {
        format!("{:.2} MB", bytes as f64 / MB)
    } else if bytes as f64 >= KB {
        format!("{:.1} KB", bytes as f64 / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Format conversion latency cleanly.
pub fn format_duration_ms(ms: u64) -> String {
    if ms == 0 {
        "<1 ms".to_string()
    } else if ms >= 1_000 {
        format!("{:.2} s", ms as f64 / 1_000.0)
    } else {
        format!("{ms} ms")
    }
}

/// Derive a clean default export filename with extension `ext` (without leading dot).
pub fn default_export_filename(path: &Path, ext: &str) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("document");
    format!("{stem}.{ext}")
}

/// Derive a collision-free filename within a batch export directory.
pub fn unique_export_filename(
    path: &Path,
    ext: &str,
    used: &mut std::collections::HashSet<String>,
) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("document");
    let base = format!("{stem}.{ext}");
    if used.insert(base.to_lowercase()) {
        return base;
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{stem}_{n}.{ext}");
        if used.insert(candidate.to_lowercase()) {
            return candidate;
        }
        n += 1;
    }
}

/// Return true when `dir` already contains `name` or a case-only collision.
pub fn directory_has_case_insensitive_name(dir: &Path, name: &str) -> bool {
    let target = name.to_lowercase();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.filter_map(|entry| entry.ok()).any(|entry| {
        entry
            .file_name()
            .to_str()
            .is_some_and(|existing| existing.to_lowercase() == target)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use markdesk_core::{DocumentMetadata, PiiKind, PiiReport};

    fn dummy_output(format: Format, tokens: usize, pii_emails: usize) -> ParsedWorkerOutput {
        let mut pii = PiiReport::default();
        for _ in 0..pii_emails {
            pii.record(PiiKind::Email);
        }
        let parsed = ParsedDocument {
            markdown: "# Hello\n".to_string(),
            metadata: DocumentMetadata::default(),
            warnings: Vec::new(),
        };
        let result = ConversionResult {
            markdown: "# Hello\n".to_string(),
            raw_markdown: "# Hello\n".to_string(),
            format,
            metadata: DocumentMetadata::default(),
            token_count: tokens,
            chunks: Vec::new(),
            pii_report: pii,
            warnings: Vec::new(),
            elapsed_ms: 12,
        };
        ParsedWorkerOutput {
            format,
            parsed,
            result,
        }
    }

    fn realistic_parsed_output(format: Format, opts: &ConvertOptions) -> ParsedWorkerOutput {
        let parsed = ParsedDocument {
            markdown: "# Báo cáo MarkDesk\n\n\
                Liên hệ: alice@example.com hoặc +84 912 345 678.\n\n\
                ## Chi tiết kỹ thuật\n\n\
                MarkDesk chuyển đổi tài liệu Office và PDF hoàn toàn offline bằng Rust thuần.\n"
                .to_string(),
            metadata: DocumentMetadata {
                title: Some("Báo cáo MarkDesk".to_string()),
                source_name: Some("report.docx".to_string()),
                ..Default::default()
            },
            warnings: Vec::new(),
        };
        let result = markdesk_core::reprocess_parsed(&parsed, format, opts, 15);
        ParsedWorkerOutput {
            format,
            parsed,
            result,
        }
    }

    #[test]
    fn enqueue_dedup_select_and_remove() {
        let mut state = WorkbenchState::new();
        let jobs = state.enqueue_paths(vec![
            PathBuf::from("/tmp/report.docx"),
            PathBuf::from("/tmp/budget.xlsx"),
        ]);
        assert_eq!(jobs.len(), 2);
        assert_eq!(state.items.len(), 2);
        assert_eq!(state.selected_id, Some(1));
        assert_eq!(state.in_flight_count(), 2);

        // Re-adding an already queued file re-converts in place rather than duplicating.
        let dup_jobs = state.enqueue_paths(vec![PathBuf::from("/tmp/report.docx")]);
        assert_eq!(dup_jobs.len(), 1);
        assert_eq!(state.items.len(), 2);

        // Removing selected item moves selection to the remaining neighbor.
        state.remove_item(1);
        assert_eq!(state.items.len(), 1);
        assert_eq!(state.selected_id, Some(2));
    }

    #[test]
    fn stale_generation_results_are_ignored() {
        let mut state = WorkbenchState::new();
        let jobs = state.enqueue_paths(vec![PathBuf::from("/tmp/a.pdf")]);
        let old_gen = jobs[0].generation;
        let opts_rev = state.options_rev;

        let new_jobs = state.prepare_reconvert_all();
        assert_eq!(new_jobs.len(), 1);
        assert_ne!(new_jobs[0].generation, old_gen);

        // Stale result should not overwrite the active Converting state.
        state.apply_worker_result(WorkerResult {
            item_id: jobs[0].item_id,
            generation: old_gen,
            options_rev: opts_rev,
            outcome: Ok(dummy_output(Format::Pdf, 100, 0)),
        });
        assert!(state.items[0].is_converting());

        // Matching generation updates status and totals.
        state.apply_worker_result(WorkerResult {
            item_id: new_jobs[0].item_id,
            generation: new_jobs[0].generation,
            options_rev: opts_rev,
            outcome: Ok(dummy_output(Format::Pdf, 1_250, 3)),
        });
        assert_eq!(state.in_flight_count(), 0);
        assert_eq!(state.total_tokens(), 1_250);
        assert_eq!(state.total_pii_redacted(), 3);
        assert!(state.items[0].parsed.is_some());
    }

    #[test]
    fn cached_reprocessing_toggles_frontmatter_pii_and_chunks_in_memory() {
        let mut state = WorkbenchState::new();
        state.frontmatter = false;
        state.redact_pii = false;
        state.chunk_preset = ChunkPreset::Off;

        // Point at a non-existent path to prove reprocessing never touches disk!
        let jobs = state.enqueue_paths(vec![PathBuf::from("/nonexistent/cached_report.docx")]);
        let opts = state.convert_options();
        let rev = state.options_rev;

        state.apply_worker_result(WorkerResult {
            item_id: jobs[0].item_id,
            generation: jobs[0].generation,
            options_rev: rev,
            outcome: Ok(realistic_parsed_output(Format::Docx, &opts)),
        });

        let gen_before = state.items[0].generation;
        let initial = state.items[0].result().expect("done");
        assert!(!initial.markdown.starts_with("---\n"));
        assert!(initial.markdown.contains("alice@example.com"));
        assert!(initial.chunks.is_empty());
        assert_eq!(initial.pii_report.total_redactions, 0);

        // Toggle Frontmatter + Redact PII + ChunkPreset and reprocess from the cached parse.
        state.frontmatter = true;
        state.redact_pii = true;
        state.chunk_preset = ChunkPreset::Tokens256;
        let jobs = state.begin_reprocess_cached();
        assert_eq!(jobs.len(), 1);
        assert_ne!(state.items[0].generation, gen_before);
        assert!(state.items[0].is_converting());
        assert!(state.items[0].result().is_none());

        let job = &jobs[0];
        let opts = state.convert_options();
        let result =
            markdesk_core::reprocess_parsed(&job.parsed, job.format, &opts, job.elapsed_ms);
        state.apply_worker_result(WorkerResult {
            item_id: job.item_id,
            generation: job.generation,
            options_rev: job.options_rev,
            outcome: Ok(ParsedWorkerOutput {
                format: job.format,
                parsed: job.parsed.clone(),
                result,
            }),
        });

        let updated = state.items[0].result().expect("still done");
        assert!(updated.markdown.starts_with("---\n"));
        assert!(!updated.markdown.contains("alice@example.com"));
        assert!(updated.markdown.contains("[REDACTED_EMAIL]"));
        assert!(updated.pii_report.total_redactions >= 2);
        assert!(!updated.chunks.is_empty());

        // Explicit Re-convert clears cached parse so disk will be re-read.
        let reconvert_jobs = state.prepare_reconvert_all();
        assert_eq!(reconvert_jobs.len(), 1);
        assert!(state.items[0].parsed.is_none());
        assert!(state.items[0].is_converting());
    }

    #[test]
    fn inflight_worker_applies_updated_options_on_arrival() {
        let mut state = WorkbenchState::new();
        state.frontmatter = false;
        state.redact_pii = false;
        let jobs = state.enqueue_paths(vec![PathBuf::from("/nonexistent/inflight.docx")]);
        let initial_opts = state.convert_options();
        let worker_rev = state.options_rev;

        // User toggles Redact PII & Frontmatter while the worker is still running.
        state.frontmatter = true;
        state.redact_pii = true;
        assert!(state.begin_reprocess_cached().is_empty());

        // Worker completes with old options_rev; preview must not keep the stale result.
        state.apply_worker_result(WorkerResult {
            item_id: jobs[0].item_id,
            generation: jobs[0].generation,
            options_rev: worker_rev,
            outcome: Ok(realistic_parsed_output(Format::Docx, &initial_opts)),
        });
        assert!(state.items[0].is_converting());
        assert!(state.items[0].result().is_none());
        assert_eq!(state.pending_reprocess.len(), 1);

        let job = state.pending_reprocess.remove(0);
        let opts = state.convert_options();
        let result =
            markdesk_core::reprocess_parsed(&job.parsed, job.format, &opts, job.elapsed_ms);
        state.apply_worker_result(WorkerResult {
            item_id: job.item_id,
            generation: job.generation,
            options_rev: job.options_rev,
            outcome: Ok(ParsedWorkerOutput {
                format: job.format,
                parsed: job.parsed,
                result,
            }),
        });

        let res = state.items[0].result().expect("completed");
        assert!(res.markdown.starts_with("---\n"));
        assert!(!res.markdown.contains("alice@example.com"));
        assert!(res.markdown.contains("[REDACTED_EMAIL]"));
    }

    #[test]
    fn find_match_ranges_handles_ascii_vietnamese_and_unicode() {
        assert!(find_match_ranges("hello", "", false).is_empty());
        assert!(find_match_ranges("", "a", false).is_empty());

        let ascii = find_match_ranges("Alpha beta ALPHA alpha", "alpha", false);
        assert_eq!(ascii, vec![(0, 5), (11, 16), (17, 22)]);

        let ascii_cs = find_match_ranges("Alpha beta ALPHA alpha", "alpha", true);
        assert_eq!(ascii_cs, vec![(17, 22)]);

        let vi = "Báo cáo tổng quan về báo cáo MarkDesk";
        let vi_matches = find_match_ranges(vi, "báo cáo", false);
        assert_eq!(vi_matches.len(), 2);
        assert_eq!(&vi[vi_matches[0].0..vi_matches[0].1], "Báo cáo");
        assert_eq!(&vi[vi_matches[1].0..vi_matches[1].1], "báo cáo");

        // Turkish dotted capital I expands to 2 chars on to_lowercase; must never panic.
        let turkish = "İstanbul test istanbul";
        let ranges = find_match_ranges(turkish, "test", false);
        assert_eq!(ranges.len(), 1);
        assert_eq!(&turkish[ranges[0].0..ranges[0].1], "test");
    }

    #[test]
    fn matching_chunk_matches_filters_by_text_and_heading() {
        let chunks = vec![
            RagChunk {
                index: 0,
                heading_path: vec!["Architecture".to_string()],
                text: "Pure Rust document engine".to_string(),
                token_count: 5,
                char_start: 0,
                char_end: 25,
            },
            RagChunk {
                index: 1,
                heading_path: vec!["Benchmarks".to_string()],
                text: "Latency is under 10 ms".to_string(),
                token_count: 6,
                char_start: 26,
                char_end: 48,
            },
        ];

        let hits = matching_chunk_matches(&chunks, "benchmarks", false);
        assert_eq!(hits, vec![(1, 1)]);

        let rust_hits = matching_chunk_matches(&chunks, "rust", false);
        assert_eq!(rust_hits, vec![(0, 1)]);

        let none = matching_chunk_matches(&chunks, "python", false);
        assert!(none.is_empty());
    }

    #[test]
    fn open_and_close_find_updates_view_mode_safely() {
        let mut state = WorkbenchState::new();
        state.enqueue_paths(vec![PathBuf::from("/tmp/doc.pdf")]);
        state.view_mode = ViewMode::Rendered;

        state.open_find();
        assert!(state.find_open);
        assert!(state.find_focus_requested);
        assert_eq!(state.view_mode, ViewMode::Raw);

        state.view_mode = ViewMode::Chunks;
        state.open_find();
        assert_eq!(state.view_mode, ViewMode::Chunks);

        state.close_find();
        assert!(!state.find_open);
        assert!(!state.find_focus_requested);

        state.step_find_match(3, true);
        assert_eq!(state.find_active_match, 1);
        assert!(state.find_scroll_requested);
        state.step_find_match(3, false);
        assert_eq!(state.find_active_match, 0);
        state.step_find_match(3, false);
        assert_eq!(state.find_active_match, 2);
    }

    #[test]
    fn formatting_helpers() {
        assert_eq!(format_token_count(420), "420 tok");
        assert_eq!(format_token_count(1_250), "1.2k tok");
        assert_eq!(format_token_count(1_500_000), "1.50M tok");
        assert_eq!(format_file_size(512), "512 B");
        assert_eq!(format_file_size(2048), "2.0 KB");
        assert_eq!(format_file_size(3 * 1024 * 1024), "3.00 MB");
        assert_eq!(format_duration_ms(0), "<1 ms");
        assert_eq!(format_duration_ms(45), "45 ms");
        assert_eq!(format_duration_ms(1_450), "1.45 s");
        assert_eq!(
            default_export_filename(Path::new("/docs/Báo cáo Q4.docx"), "md"),
            "Báo cáo Q4.md"
        );
        let mut used = std::collections::HashSet::new();
        assert_eq!(
            unique_export_filename(Path::new("/a/report.docx"), "md", &mut used),
            "report.md"
        );
        assert_eq!(
            unique_export_filename(Path::new("/b/report.pdf"), "md", &mut used),
            "report_2.md"
        );
        assert_eq!(
            unique_export_filename(Path::new("/a/report.docx"), "json", &mut used),
            "report.json"
        );
        assert_eq!(
            unique_export_filename(Path::new("/c/Report.pdf"), "md", &mut used),
            "Report_3.md"
        );
    }

    #[test]
    fn chunk_presets_map_to_convert_options() {
        let mut state = WorkbenchState::new();
        state.chunk_preset = ChunkPreset::Off;
        assert_eq!(state.convert_options().chunk_max_tokens, None);
        assert_eq!(state.convert_options().chunk_overlap, 0);

        state.chunk_preset = ChunkPreset::Tokens1024;
        assert_eq!(state.convert_options().chunk_max_tokens, Some(1024));
        assert_eq!(state.convert_options().chunk_overlap, 100);
    }

    #[test]
    fn progress_tracking_failures_and_clear_queue() {
        let mut state = WorkbenchState::new();
        let jobs = state.enqueue_paths(vec![
            PathBuf::from("/tmp/ok.docx"),
            PathBuf::from("/tmp/bad.pdf"),
        ]);
        let rev = state.options_rev;
        assert_eq!(state.active_progress(), Some((0, 2)));

        state.apply_worker_result(WorkerResult {
            item_id: jobs[0].item_id,
            generation: jobs[0].generation,
            options_rev: rev,
            outcome: Ok(dummy_output(Format::Docx, 300, 1)),
        });
        assert_eq!(state.active_progress(), Some((1, 2)));
        assert_eq!(state.completed_count(), 1);

        state.apply_worker_result(WorkerResult {
            item_id: jobs[1].item_id,
            generation: jobs[1].generation,
            options_rev: rev,
            outcome: Err("corrupted pdf header".to_string()),
        });
        assert_eq!(state.active_progress(), None);
        assert_eq!(state.completed_count(), 1);
        assert!(matches!(state.items[1].status, ItemStatus::Failed(_)));

        state.clear_queue();
        assert!(state.items.is_empty());
        assert_eq!(state.selected_id, None);
        assert_eq!(state.total_tokens(), 0);
    }
}
