use crate::gui::theme::ThemeMode;
use markdesk_core::batch::collect_supported_files;
use markdesk_core::detect::detect_from_extension;
use markdesk_core::{BatchOptions, ConversionResult, ConvertOptions, Format};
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

/// Message delivered from background conversion threads back to the UI thread.
pub struct WorkerResult {
    pub item_id: u64,
    pub generation: u64,
    pub outcome: Result<ConversionResult, String>,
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
    pub frontmatter: bool,
    pub redact_pii: bool,
    pub chunk_preset: ChunkPreset,
    pub view_mode: ViewMode,
    pub theme: ThemeMode,
    pub toast: Option<Toast>,
    pub batch_total: usize,
    pub batch_done: usize,
    pub json_expanded: bool,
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
            frontmatter: true,
            redact_pii: false,
            chunk_preset: ChunkPreset::Tokens512,
            view_mode: ViewMode::Split,
            theme: ThemeMode::Dark,
            toast: None,
            batch_total: 0,
            batch_done: 0,
            json_expanded: false,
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
        let current_gen = self.generation;

        for path in expanded {
            if let Some(existing) = self.items.iter_mut().find(|it| it.path == path) {
                existing.status = ItemStatus::Converting;
                existing.generation = current_gen;
                jobs.push(ConversionJob {
                    item_id: existing.id,
                    path: existing.path.clone(),
                    generation: current_gen,
                });
                continue;
            }

            let id = self.next_id;
            self.next_id += 1;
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
                generation: current_gen,
            });

            if self.selected_id.is_none() {
                self.selected_id = Some(id);
            }

            jobs.push(ConversionJob {
                item_id: id,
                path,
                generation: current_gen,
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

    /// Re-run conversion on all queued documents with current options.
    pub fn prepare_reconvert_all(&mut self) -> Vec<ConversionJob> {
        if self.items.is_empty() {
            return Vec::new();
        }
        self.generation += 1;
        let current_gen = self.generation;
        let mut jobs = Vec::with_capacity(self.items.len());
        for item in &mut self.items {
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

    /// Apply a completed background conversion result (ignoring stale generations).
    pub fn apply_worker_result(&mut self, msg: WorkerResult) {
        if let Some(item) = self.items.iter_mut().find(|it| it.id == msg.item_id) {
            if item.generation != msg.generation {
                return;
            }
            match msg.outcome {
                Ok(res) => {
                    item.format = res.format;
                    item.status = ItemStatus::Done(Box::new(res));
                }
                Err(err) => {
                    item.status = ItemStatus::Failed(err);
                }
            }
            self.batch_done = (self.batch_done + 1).min(self.batch_total);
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
    if used.insert(base.clone()) {
        return base;
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{stem}_{n}.{ext}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use markdesk_core::{DocumentMetadata, PiiKind, PiiReport};

    fn dummy_result(format: Format, tokens: usize, pii_emails: usize) -> ConversionResult {
        let mut pii = PiiReport::default();
        for _ in 0..pii_emails {
            pii.record(PiiKind::Email);
        }
        ConversionResult {
            markdown: "# Hello\n".to_string(),
            raw_markdown: "# Hello\n".to_string(),
            format,
            metadata: DocumentMetadata::default(),
            token_count: tokens,
            chunks: Vec::new(),
            pii_report: pii,
            warnings: Vec::new(),
            elapsed_ms: 12,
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

        let new_jobs = state.prepare_reconvert_all();
        assert_eq!(new_jobs.len(), 1);
        assert_ne!(new_jobs[0].generation, old_gen);

        // Stale result should not overwrite the active Converting state.
        state.apply_worker_result(WorkerResult {
            item_id: jobs[0].item_id,
            generation: old_gen,
            outcome: Ok(dummy_result(Format::Pdf, 100, 0)),
        });
        assert!(state.items[0].is_converting());

        // Matching generation updates status and totals.
        state.apply_worker_result(WorkerResult {
            item_id: new_jobs[0].item_id,
            generation: new_jobs[0].generation,
            outcome: Ok(dummy_result(Format::Pdf, 1_250, 3)),
        });
        assert_eq!(state.in_flight_count(), 0);
        assert_eq!(state.total_tokens(), 1_250);
        assert_eq!(state.total_pii_redacted(), 3);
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
        assert_eq!(state.active_progress(), Some((0, 2)));

        state.apply_worker_result(WorkerResult {
            item_id: jobs[0].item_id,
            generation: jobs[0].generation,
            outcome: Ok(dummy_result(Format::Docx, 300, 1)),
        });
        assert_eq!(state.active_progress(), Some((1, 2)));
        assert_eq!(state.completed_count(), 1);

        state.apply_worker_result(WorkerResult {
            item_id: jobs[1].item_id,
            generation: jobs[1].generation,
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
