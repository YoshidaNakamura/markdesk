use eframe::egui;
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use std::path::PathBuf;

/// Embedded Noto Sans Regular (SIL OFL 1.1) with full Vietnamese & Unicode coverage.
pub const FONT_NOTO_SANS: &[u8] = include_bytes!("../../assets/fonts/NotoSans-Regular.ttf");

/// Embedded JetBrains Mono Regular (SIL OFL 1.1) with full Vietnamese & Unicode coverage.
pub const FONT_JETBRAINS_MONO: &[u8] =
    include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf");

/// Launch the MarkDesk native desktop application.
pub fn run_gui(initial_files: Vec<PathBuf>) -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("MarkDesk — Pure-Rust Office & PDF to Markdown Workbench")
            .with_inner_size([1200.0, 780.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "MarkDesk",
        options,
        Box::new(move |cc| {
            install_unicode_fonts(&cc.egui_ctx);
            Ok(Box::new(MarkDeskApp::new(initial_files)))
        }),
    )
}

/// Register embedded Vietnamese-capable Unicode fonts into `egui`.
pub fn install_unicode_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "noto_sans".to_owned(),
        egui::FontData::from_static(FONT_NOTO_SANS).into(),
    );
    fonts.font_data.insert(
        "jetbrains_mono".to_owned(),
        egui::FontData::from_static(FONT_JETBRAINS_MONO).into(),
    );

    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        family.insert(0, "noto_sans".to_owned());
    }
    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
        family.insert(0, "jetbrains_mono".to_owned());
    }

    ctx.set_fonts(fonts);
}

struct MarkDeskApp {
    initial_files: Vec<PathBuf>,
    preview_md: String,
    cache: CommonMarkCache,
    status: String,
}

impl MarkDeskApp {
    fn new(initial_files: Vec<PathBuf>) -> Self {
        Self {
            initial_files,
            preview_md:
                "# MarkDesk\n\nDrag and drop Office or PDF files here to convert to Markdown."
                    .to_string(),
            cache: CommonMarkCache::default(),
            status: "Ready".to_string(),
        }
    }

    fn copy_to_clipboard(&mut self, text: &str) {
        match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(text.to_owned())) {
            Ok(()) => self.status = "Copied to clipboard".to_string(),
            Err(e) => self.status = format!("Clipboard error: {e}"),
        }
    }
}

impl eframe::App for MarkDeskApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("MarkDesk");
                if ui.button("Open File...").clicked() {
                    if let Some(path) = rfd::FileDialog::new().pick_file() {
                        self.initial_files.push(path);
                    }
                }
                if ui.button("Copy Markdown").clicked() {
                    let md = self.preview_md.clone();
                    self.copy_to_clipboard(&md);
                }
                ui.label(&self.status);
            });
            ui.separator();
            CommonMarkViewer::new().show(ui, &mut self.cache, &self.preview_md);
        });
    }
}
