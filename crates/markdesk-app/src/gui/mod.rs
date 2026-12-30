mod state;
mod theme;
mod views;

use crate::gui::state::{
    default_export_filename, unique_export_filename, ConversionJob, ParsedWorkerOutput,
    WorkbenchState, WorkerResult,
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
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Instant;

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
            tx,
            rx,
        }
    }

    fn drain_worker_results(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            self.state.apply_worker_result(msg);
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
                let outcome = markdesk_core::parse_file(&job.path, &options)
                    .map(|(format, parsed)| {
                        let mut result =
                            markdesk_core::reprocess_parsed(&parsed, format, &options, 0);
                        result.elapsed_ms = started.elapsed().as_millis() as u64;
                        ParsedWorkerOutput {
                            format,
                            parsed,
                            result,
                        }
                    })
                    .map_err(|e| e.to_string());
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

        match std::fs::write(&dest, payload) {
            Ok(()) => self
                .state
                .set_toast(format!("Saved {}", dest.display()), false),
            Err(e) => self.state.set_toast(format!("Save failed: {e}"), true),
        }
    }

    fn export_all(&mut self, as_json: bool) {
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
            let filename = unique_export_filename(&item.path, ext, &mut used_names);
            let dest = dir.join(filename);
            let write_outcome = if as_json {
                match serde_json::to_string_pretty(res) {
                    Ok(json) => std::fs::write(&dest, json).is_ok(),
                    Err(_) => false,
                }
            } else {
                std::fs::write(&dest, &res.markdown).is_ok()
            };
            if write_outcome {
                exported += 1;
            } else {
                failed += 1;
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
                    self.state.reprocess_cached_all();
                    self.cached_json = None;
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
                    self.state.reprocess_cached_all();
                    self.cached_json = None;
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

        self.drain_worker_results();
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

        render_top_toolbar(ui, &mut self.state, &pal, &mut actions);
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

#[cfg(test)]
mod tests {
    use super::*;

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
