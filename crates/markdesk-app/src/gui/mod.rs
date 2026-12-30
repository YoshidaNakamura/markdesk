mod state;
mod theme;
mod views;

use crate::gui::state::{
    default_export_filename, directory_has_case_insensitive_name, unique_export_filename,
    ConversionJob, ParsedWorkerOutput, ReprocessJob, WorkbenchState, WorkerResult,
};
use crate::gui::theme::{apply_theme, install_unicode_fonts, Palette};
use crate::gui::views::{
    render_central_panel, render_drag_overlay, render_sidebar, render_status_bar,
    render_top_toolbar, supported_file_extensions, UiAction, FIND_INPUT_ID,
};
use eframe::egui::{self, Id, Key, KeyboardShortcut, Modifiers};
use egui_commonmark::CommonMarkCache;
use markdesk_core::ConvertOptions;
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Instant;

static EXPORT_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

const ICON_DIMENSION: u32 = 64;
const ICON_RGBA_BYTES: &[u8] = include_bytes!("../../assets/icon/icon-64.rgba");

/// Load the embedded 64×64 RGBA MarkDesk window icon with zero runtime decoding overhead.
pub fn load_window_icon() -> egui::IconData {
    egui::IconData {
        rgba: ICON_RGBA_BYTES.to_vec(),
        width: ICON_DIMENSION,
        height: ICON_DIMENSION,
    }
}

/// Launch the MarkDesk native desktop application.
pub fn run_gui(initial_files: Vec<PathBuf>) -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("MarkDesk — Pure-Rust Office & PDF to Markdown Workbench")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([780.0, 520.0])
            .with_drag_and_drop(true)
            .with_icon(Arc::new(load_window_icon())),
        ..Default::default()
    };

    eframe::run_native(
        "MarkDesk",
        options,
        Box::new(move |cc| {
            install_unicode_fonts(&cc.egui_ctx);
            let app = MarkDeskApp::new(initial_files);
            apply_theme(&cc.egui_ctx, app.state.theme);
            Ok(Box::new(app))
        }),
    )
}

struct MarkDeskApp {
    state: WorkbenchState,
    initial_files: Vec<PathBuf>,
    initial_loaded: bool,
    cache: CommonMarkCache,
    cached_json: Option<(u64, u64, String)>,
    clipboard: Option<arboard::Clipboard>,
    logo: Option<egui::TextureHandle>,
    tx: mpsc::Sender<WorkerResult>,
    rx: mpsc::Receiver<WorkerResult>,
}

impl MarkDeskApp {
    fn new(initial_files: Vec<PathBuf>) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            state: WorkbenchState::new(),
            initial_files,
            initial_loaded: false,
            cache: CommonMarkCache::default(),
            cached_json: None,
            clipboard: None,
            logo: None,
            tx,
            rx,
        }
    }

    fn logo_texture(&mut self, ctx: &egui::Context) -> egui::TextureHandle {
        if let Some(logo) = &self.logo {
            return logo.clone();
        }
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [ICON_DIMENSION as usize, ICON_DIMENSION as usize],
            ICON_RGBA_BYTES,
        );
        let handle = ctx.load_texture("markdesk_logo", image, egui::TextureOptions::LINEAR);
        self.logo = Some(handle.clone());
        handle
    }

    fn drain_worker_results(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            self.state.apply_worker_result(msg);
        }
        if !self.state.pending_reprocess.is_empty() {
            let jobs = std::mem::take(&mut self.state.pending_reprocess);
            let opts = self.state.convert_options();
            self.spawn_reprocess_jobs(ctx, jobs, opts);
        }
    }

    fn spawn_jobs(
        &self,
        ctx: &egui::Context,
        jobs: Vec<ConversionJob>,
        options: ConvertOptions,
        options_rev: u64,
    ) {
        if jobs.is_empty() {
            return;
        }
        let worker_count = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .min(jobs.len())
            .clamp(1, 8);

        let queue = Arc::new(Mutex::new(VecDeque::from(jobs)));
        let options = Arc::new(options);

        for _ in 0..worker_count {
            let queue = Arc::clone(&queue);
            let options = Arc::clone(&options);
            let tx = self.tx.clone();
            let ctx = ctx.clone();

            thread::spawn(move || loop {
                let job = {
                    let Ok(mut guard) = queue.lock() else {
                        break;
                    };
                    guard.pop_front()
                };
                let Some(job) = job else {
                    break;
                };

                let started = Instant::now();
                let outcome = match catch_unwind(AssertUnwindSafe(|| {
                    markdesk_core::parse_file(&job.path, &options).map(|(format, parsed)| {
                        let mut result =
                            markdesk_core::reprocess_parsed(&parsed, format, &options, 0);
                        result.elapsed_ms = started.elapsed().as_millis() as u64;
                        ParsedWorkerOutput {
                            format,
                            parsed,
                            result,
                        }
                    })
                })) {
                    Ok(Ok(output)) => Ok(output),
                    Ok(Err(err)) => Err(err.to_string()),
                    Err(_) => Err("conversion worker panicked".to_string()),
                };
                let _ = tx.send(WorkerResult {
                    item_id: job.item_id,
                    generation: job.generation,
                    options_rev,
                    outcome,
                });
                ctx.request_repaint();
            });
        }
    }

    fn spawn_reprocess_jobs(
        &self,
        ctx: &egui::Context,
        jobs: Vec<ReprocessJob>,
        options: ConvertOptions,
    ) {
        if jobs.is_empty() {
            return;
        }
        let worker_count = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .min(jobs.len())
            .clamp(1, 8);
        let queue = Arc::new(Mutex::new(VecDeque::from(jobs)));
        let options = Arc::new(options);

        for _ in 0..worker_count {
            let queue = Arc::clone(&queue);
            let options = Arc::clone(&options);
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            thread::spawn(move || loop {
                let job = {
                    let Ok(mut guard) = queue.lock() else {
                        break;
                    };
                    guard.pop_front()
                };
                let Some(job) = job else {
                    break;
                };
                let started = Instant::now();
                let outcome = match catch_unwind(AssertUnwindSafe(|| {
                    let mut result = markdesk_core::reprocess_parsed(
                        &job.parsed,
                        job.format,
                        &options,
                        job.elapsed_ms,
                    );
                    if result.elapsed_ms == 0 {
                        result.elapsed_ms = started.elapsed().as_millis() as u64;
                    }
                    ParsedWorkerOutput {
                        format: job.format,
                        parsed: job.parsed,
                        result,
                    }
                })) {
                    Ok(output) => Ok(output),
                    Err(_) => Err("reprocess worker panicked".to_string()),
                };
                let _ = tx.send(WorkerResult {
                    item_id: job.item_id,
                    generation: job.generation,
                    options_rev: job.options_rev,
                    outcome,
                });
                ctx.request_repaint();
            });
        }
    }

    fn enqueue_and_spawn(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let jobs = self.state.enqueue_paths(paths);
        if jobs.is_empty() {
            self.state
                .set_toast("No supported document files found", true);
            return;
        }
        let count = jobs.len();
        let opts = self.state.convert_options();
        let rev = self.state.options_rev;
        self.spawn_jobs(ctx, jobs, opts, rev);
        self.state.set_toast(
            if count == 1 {
                "Queued 1 document".to_string()
            } else {
                format!("Queued {count} documents")
            },
            false,
        );
    }

    fn copy_text(&mut self, ctx: &egui::Context, text: &str, label: &str) {
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        let arboard_ok = self
            .clipboard
            .as_mut()
            .is_some_and(|cb| cb.set_text(text.to_owned()).is_ok());
        if !arboard_ok {
            self.clipboard = arboard::Clipboard::new().ok();
            let retry_ok = self
                .clipboard
                .as_mut()
                .is_some_and(|cb| cb.set_text(text.to_owned()).is_ok());
            if !retry_ok {
                ctx.copy_text(text.to_owned());
            }
        }
        self.state.set_toast(label, false);
    }

    fn save_single(&mut self, item_id: u64, as_json: bool) {
        let Some(item) = self.state.items.iter().find(|it| it.id == item_id) else {
            return;
        };
        let Some(res) = item.result() else {
            return;
        };

        let (ext, filter_name) = if as_json {
            ("json", "JSON")
        } else {
            ("md", "Markdown")
        };
        let default_name = default_export_filename(&item.path, ext);
        let Some(dest) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter(filter_name, &[ext])
            .save_file()
        else {
            return;
        };

        let payload = if as_json {
            match serde_json::to_string_pretty(res) {
                Ok(s) => s,
                Err(e) => {
                    self.state
                        .set_toast(format!("JSON serialization failed: {e}"), true);
                    return;
                }
            }
        } else {
            res.markdown.clone()
        };

        match write_bytes_noclobber_or_replace(&dest, payload.as_bytes(), true) {
            Ok(()) => self
                .state
                .set_toast(format!("Saved {}", dest.display()), false),
            Err(e) => self.state.set_toast(format!("Save failed: {e}"), true),
        }
    }

    fn export_all(&mut self, as_json: bool) {
        if self.state.items.iter().any(|item| item.is_converting()) {
            self.state.set_toast(
                "Wait for conversion to finish before exporting".to_string(),
                true,
            );
            return;
        }
        let Some(dir) = rfd::FileDialog::new().pick_folder() else {
            return;
        };

        let (ext, format_label) = if as_json {
            ("json", "JSON")
        } else {
            ("md", "Markdown")
        };

        let mut exported = 0usize;
        let mut failed = 0usize;
        let mut used_names = std::collections::HashSet::new();
        for item in &self.state.items {
            let Some(res) = item.result() else {
                continue;
            };
            let payload = if as_json {
                match serde_json::to_string_pretty(res) {
                    Ok(json) => json,
                    Err(_) => {
                        failed += 1;
                        continue;
                    }
                }
            } else {
                res.markdown.clone()
            };

            match export_payload_noclobber(&dir, &item.path, ext, &payload, &mut used_names) {
                Ok(_) => exported += 1,
                Err(_) => failed += 1,
            }
        }

        if failed == 0 {
            let noun = if exported == 1 { "file" } else { "files" };
            self.state.set_toast(
                format!(
                    "Exported {exported} {format_label} {noun} to {}",
                    dir.display()
                ),
                false,
            );
        } else {
            self.state
                .set_toast(format!("Exported {exported} files ({failed} failed)"), true);
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context, actions: &mut Vec<UiAction>) {
        let find_input_id = Id::unique(FIND_INPUT_ID);
        let find_focused = ctx.memory(|m| m.focused() == Some(find_input_id));

        // Esc closes the inline Find bar when open.
        if self.state.find_open && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.state.close_find();
            if find_focused {
                ctx.memory_mut(|m| m.surrender_focus(find_input_id));
            }
        }

        // Ctrl/Cmd+F opens and focuses the inline Find bar when a document is active.
        let find_shortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::F);
        if self.state.selected_item().is_some()
            && ctx.input_mut(|i| i.consume_shortcut(&find_shortcut))
        {
            self.state.open_find();
        }

        // Ctrl/Cmd+O opens the file picker without interfering while typing in the Find box.
        let open_shortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
        if !find_focused && ctx.input_mut(|i| i.consume_shortcut(&open_shortcut)) {
            actions.push(UiAction::PickFiles);
        }
    }

    fn handle_actions(&mut self, ctx: &egui::Context, actions: Vec<UiAction>) {
        for action in actions {
            match action {
                UiAction::PickFiles => {
                    let exts = supported_file_extensions();
                    if let Some(files) = rfd::FileDialog::new()
                        .add_filter("Supported Documents", &exts)
                        .pick_files()
                    {
                        self.enqueue_and_spawn(ctx, files);
                    }
                }
                UiAction::PickFolder => {
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        self.enqueue_and_spawn(ctx, vec![folder]);
                    }
                }
                UiAction::ExportAllMarkdown => self.export_all(false),
                UiAction::ExportAllJson => self.export_all(true),
                UiAction::ReprocessOptions => {
                    let jobs = self.state.begin_reprocess_cached();
                    let opts = self.state.convert_options();
                    self.cached_json = None;
                    self.spawn_reprocess_jobs(ctx, jobs, opts);
                }
                UiAction::ReconvertAll => {
                    let jobs = self.state.prepare_reconvert_all();
                    let opts = self.state.convert_options();
                    let rev = self.state.options_rev;
                    self.cached_json = None;
                    self.spawn_jobs(ctx, jobs, opts, rev);
                }
                UiAction::ToggleTheme => {
                    self.state.theme = self.state.theme.toggle();
                    apply_theme(ctx, self.state.theme);
                }
                UiAction::ClearQueue => {
                    self.state.clear_queue();
                    self.cached_json = None;
                }
                UiAction::SelectItem(id) => {
                    self.state.selected_id = Some(id);
                    self.state.find_active_match = 0;
                }
                UiAction::RemoveItem(id) => {
                    self.state.remove_item(id);
                }
                UiAction::CopyText { text, label } => {
                    self.copy_text(ctx, &text, &label);
                }
                UiAction::SaveMarkdown(id) => self.save_single(id, false),
                UiAction::SaveJson(id) => self.save_single(id, true),
                UiAction::EnableChunkPreset(preset) => {
                    self.state.chunk_preset = preset;
                    let jobs = self.state.begin_reprocess_cached();
                    let opts = self.state.convert_options();
                    self.cached_json = None;
                    self.spawn_reprocess_jobs(ctx, jobs, opts);
                }
            }
        }
    }
}

impl eframe::App for MarkDeskApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        if !self.initial_loaded {
            self.initial_loaded = true;
            let initial = std::mem::take(&mut self.initial_files);
            if !initial.is_empty() {
                self.enqueue_and_spawn(&ctx, initial);
            }
        }

        self.drain_worker_results(&ctx);
        self.state.prune_expired_toast();

        // Handle dropped files from OS drag-and-drop
        let dropped_paths: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !dropped_paths.is_empty() {
            self.enqueue_and_spawn(&ctx, dropped_paths);
        }

        let hovered_names: Vec<String> = ctx.input(|i| {
            i.raw
                .hovered_files
                .iter()
                .map(|f| {
                    f.path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .map(ToOwned::to_owned)
                        .unwrap_or_else(|| "file".to_string())
                })
                .collect()
        });

        let pal = Palette::for_mode(self.state.theme);
        let mut actions = Vec::new();

        self.handle_shortcuts(&ctx, &mut actions);
        let logo = self.logo_texture(&ctx);

        render_top_toolbar(ui, &mut self.state, &pal, &logo, &mut actions);
        render_status_bar(ui, &self.state, &pal);
        render_sidebar(ui, &self.state, &pal, &mut actions);
        render_central_panel(
            ui,
            &mut self.state,
            &mut self.cache,
            &mut self.cached_json,
            &pal,
            &mut actions,
        );

        render_drag_overlay(&ctx, &hovered_names, &pal);

        if !actions.is_empty() {
            self.handle_actions(&ctx, actions);
        }

        // Keep toast fade-out responsive without spinning when idle.
        if self.state.toast.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}

fn write_bytes_noclobber_or_replace(
    dest: &Path,
    bytes: &[u8],
    allow_replace: bool,
) -> io::Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    if allow_replace {
        return fs::write(dest, bytes);
    }
    persist_noclobber(dest, bytes)
}

fn persist_noclobber(dest: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = dest.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    let tmp_name = format!(
        ".markdesk-export-{}-{}.tmp",
        std::process::id(),
        EXPORT_TMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let tmp_path = dir.join(tmp_name);
    {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    let publish = fs::hard_link(&tmp_path, dest).or_else(|_| {
        let mut file = OpenOptions::new().write(true).create_new(true).open(dest)?;
        file.write_all(bytes)?;
        Ok(())
    });
    let _ = fs::remove_file(&tmp_path);
    publish
}

fn export_payload_noclobber(
    dir: &Path,
    source: &Path,
    ext: &str,
    payload: &str,
    used_names: &mut std::collections::HashSet<String>,
) -> io::Result<PathBuf> {
    let mut filename = unique_export_filename(source, ext, used_names);
    loop {
        if directory_has_case_insensitive_name(dir, &filename) {
            filename = next_collision_name(&filename, used_names);
            continue;
        }
        let dest = dir.join(&filename);
        match persist_noclobber(&dest, payload.as_bytes()) {
            Ok(()) => return Ok(dest),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                filename = next_collision_name(&filename, used_names);
            }
            Err(err) => return Err(err),
        }
    }
}

fn next_collision_name(
    current: &str,
    used_names: &mut std::collections::HashSet<String>,
) -> String {
    let path = Path::new(current);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("document");
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("md");
    let base_stem = stem
        .rsplit_once('_')
        .and_then(|(prefix, suffix)| suffix.parse::<usize>().ok().map(|_| prefix))
        .unwrap_or(stem);
    let mut n = 2usize;
    loop {
        let candidate = format!("{base_stem}_{n}.{ext}");
        if used_names.insert(candidate.to_lowercase()) {
            return candidate;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persist_noclobber_refuses_existing_and_case_collisions() {
        let dir =
            std::env::temp_dir().join(format!("markdesk_export_noclobber_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let first = dir.join("report.md");
        persist_noclobber(&first, b"one").unwrap();
        let err = persist_noclobber(&first, b"two").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&first).unwrap(), "one");
        assert!(directory_has_case_insensitive_name(&dir, "REPORT.md"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn embedded_window_icon_has_valid_rgba_dimensions() {
        let icon = load_window_icon();
        assert_eq!(icon.width, 64);
        assert_eq!(icon.height, 64);
        assert_eq!(icon.rgba.len(), 64 * 64 * 4);
        // Verify non-transparent pixels exist in the icon center.
        let center_alpha = icon.rgba[((32 * 64 + 32) * 4) + 3];
        assert!(center_alpha > 0, "expected opaque center pixel in app icon");
    }
}
