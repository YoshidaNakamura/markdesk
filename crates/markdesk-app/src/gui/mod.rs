mod state;
mod theme;
mod views;

use crate::gui::state::{
    default_export_filename, unique_export_filename, ConversionJob, WorkbenchState, WorkerResult,
};
use crate::gui::theme::{apply_theme, install_unicode_fonts, Palette};
use crate::gui::views::{
    render_central_panel, render_drag_overlay, render_sidebar, render_status_bar,
    render_top_toolbar, supported_file_extensions, UiAction,
};
use eframe::egui;
use egui_commonmark::CommonMarkCache;
use markdesk_core::ConvertOptions;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;

/// Launch the MarkDesk native desktop application.
pub fn run_gui(initial_files: Vec<PathBuf>) -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("MarkDesk — Pure-Rust Office & PDF to Markdown Workbench")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([780.0, 520.0])
            .with_drag_and_drop(true),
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

    fn spawn_jobs(&self, ctx: &egui::Context, jobs: Vec<ConversionJob>, options: ConvertOptions) {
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

                let outcome =
                    markdesk_core::convert_file(&job.path, &options).map_err(|e| e.to_string());
                let _ = tx.send(WorkerResult {
                    item_id: job.item_id,
                    generation: job.generation,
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
        self.spawn_jobs(ctx, jobs, opts);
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

    fn export_all(&mut self) {
        let Some(dir) = rfd::FileDialog::new().pick_folder() else {
            return;
        };

        let mut exported = 0usize;
        let mut failed = 0usize;
        let mut used_names = std::collections::HashSet::new();
        for item in &self.state.items {
            let Some(res) = item.result() else {
                continue;
            };
            let filename = unique_export_filename(&item.path, "md", &mut used_names);
            let dest = dir.join(filename);
            match std::fs::write(&dest, &res.markdown) {
                Ok(()) => exported += 1,
                Err(_) => failed += 1,
            }
        }

        if failed == 0 {
            self.state.set_toast(
                format!("Exported {exported} Markdown files to {}", dir.display()),
                false,
            );
        } else {
            self.state
                .set_toast(format!("Exported {exported} files ({failed} failed)"), true);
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
                UiAction::ExportAll => self.export_all(),
                UiAction::ReconvertAll => {
                    let jobs = self.state.prepare_reconvert_all();
                    let opts = self.state.convert_options();
                    self.cached_json = None;
                    self.spawn_jobs(ctx, jobs, opts);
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
                    let jobs = self.state.prepare_reconvert_all();
                    let opts = self.state.convert_options();
                    self.cached_json = None;
                    self.spawn_jobs(ctx, jobs, opts);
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
