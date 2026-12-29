use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke, Vec2};
use markdesk_core::Format;

/// Embedded Noto Sans Regular (SIL OFL 1.1) with full Vietnamese & Unicode coverage.
pub const FONT_NOTO_SANS: &[u8] = include_bytes!("../../assets/fonts/NotoSans-Regular.ttf");

/// Embedded JetBrains Mono Regular (SIL OFL 1.1) with full Vietnamese & Unicode coverage.
pub const FONT_JETBRAINS_MONO: &[u8] =
    include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

impl ThemeMode {
    pub fn toggle(self) -> Self {
        match self {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
        }
    }
}

/// Curated Slate + Indigo/Teal color palette for crisp Dark and Light modes.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg_canvas: Color32,
    pub bg_sidebar: Color32,
    pub bg_surface: Color32,
    pub bg_elevated: Color32,
    pub bg_selected: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub teal: Color32,
    pub success: Color32,
    pub success_soft: Color32,
    pub warning: Color32,
    pub warning_soft: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
}

impl Palette {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self {
                bg_canvas: Color32::from_rgb(13, 18, 30),
                bg_sidebar: Color32::from_rgb(17, 24, 39),
                bg_surface: Color32::from_rgb(24, 33, 52),
                bg_elevated: Color32::from_rgb(33, 44, 68),
                bg_selected: Color32::from_rgba_unmultiplied(99, 102, 241, 38),
                border: Color32::from_rgb(43, 55, 82),
                border_strong: Color32::from_rgb(65, 82, 118),
                text_primary: Color32::from_rgb(241, 245, 249),
                text_secondary: Color32::from_rgb(203, 213, 225),
                text_muted: Color32::from_rgb(148, 163, 184),
                accent: Color32::from_rgb(99, 102, 241),
                accent_soft: Color32::from_rgba_unmultiplied(99, 102, 241, 40),
                teal: Color32::from_rgb(20, 184, 166),
                success: Color32::from_rgb(34, 197, 94),
                success_soft: Color32::from_rgba_unmultiplied(34, 197, 94, 34),
                warning: Color32::from_rgb(245, 158, 11),
                warning_soft: Color32::from_rgba_unmultiplied(245, 158, 11, 34),
                danger: Color32::from_rgb(244, 63, 94),
                danger_soft: Color32::from_rgba_unmultiplied(244, 63, 94, 34),
            },
            ThemeMode::Light => Self {
                bg_canvas: Color32::from_rgb(246, 248, 252),
                bg_sidebar: Color32::from_rgb(255, 255, 255),
                bg_surface: Color32::from_rgb(255, 255, 255),
                bg_elevated: Color32::from_rgb(241, 245, 249),
                bg_selected: Color32::from_rgba_unmultiplied(79, 70, 229, 24),
                border: Color32::from_rgb(226, 232, 240),
                border_strong: Color32::from_rgb(203, 213, 225),
                text_primary: Color32::from_rgb(15, 23, 42),
                text_secondary: Color32::from_rgb(51, 65, 85),
                text_muted: Color32::from_rgb(100, 116, 139),
                accent: Color32::from_rgb(79, 70, 229),
                accent_soft: Color32::from_rgba_unmultiplied(79, 70, 229, 24),
                teal: Color32::from_rgb(13, 148, 136),
                success: Color32::from_rgb(22, 163, 74),
                success_soft: Color32::from_rgba_unmultiplied(22, 163, 74, 24),
                warning: Color32::from_rgb(217, 119, 6),
                warning_soft: Color32::from_rgba_unmultiplied(217, 119, 6, 26),
                danger: Color32::from_rgb(225, 29, 72),
                danger_soft: Color32::from_rgba_unmultiplied(225, 29, 72, 24),
            },
        }
    }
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

/// Apply our modern Dark or Light visual style to the `egui::Context`.
pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let pal = Palette::for_mode(mode);
    let mut visuals = match mode {
        ThemeMode::Dark => egui::Visuals::dark(),
        ThemeMode::Light => egui::Visuals::light(),
    };

    visuals.panel_fill = pal.bg_canvas;
    visuals.window_fill = pal.bg_surface;
    visuals.extreme_bg_color = match mode {
        ThemeMode::Dark => Color32::from_rgb(10, 14, 24),
        ThemeMode::Light => Color32::from_rgb(248, 250, 252),
    };
    visuals.faint_bg_color = pal.bg_elevated;

    visuals.selection.bg_fill = pal.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, pal.accent);
    visuals.hyperlink_color = pal.teal;

    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(8);

    visuals.widgets.noninteractive.bg_fill = pal.bg_surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.text_primary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);

    visuals.widgets.inactive.bg_fill = pal.bg_elevated;
    visuals.widgets.inactive.weak_bg_fill = pal.bg_elevated;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = match mode {
        ThemeMode::Dark => Color32::from_rgb(45, 59, 89),
        ThemeMode::Light => Color32::from_rgb(226, 232, 240),
    };
    visuals.widgets.hovered.weak_bg_fill = visuals.widgets.hovered.bg_fill;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, pal.text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);

    visuals.widgets.active.bg_fill = pal.accent;
    visuals.widgets.active.weak_bg_fill = pal.accent;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, pal.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);

    visuals.widgets.open.bg_fill = pal.bg_elevated;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, pal.accent);
    visuals.widgets.open.corner_radius = CornerRadius::same(6);

    let mut style = (*ctx.global_style()).clone();
    style.visuals = visuals;
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 5.0);
    style.spacing.window_margin = Margin::same(12);
    style.spacing.scroll.bar_width = 8.0;
    ctx.set_global_style(style);
}

/// Format-specific pill badge colors `(background, foreground)`.
pub fn format_badge_colors(format: Format, mode: ThemeMode) -> (Color32, Color32) {
    let dark = matches!(mode, ThemeMode::Dark);
    match format {
        Format::Pdf => (
            if dark {
                Color32::from_rgba_unmultiplied(244, 63, 94, 42)
            } else {
                Color32::from_rgba_unmultiplied(225, 29, 72, 24)
            },
            if dark {
                Color32::from_rgb(253, 164, 175)
            } else {
                Color32::from_rgb(190, 18, 60)
            },
        ),
        Format::Docx => (
            if dark {
                Color32::from_rgba_unmultiplied(59, 130, 246, 44)
            } else {
                Color32::from_rgba_unmultiplied(37, 99, 235, 24)
            },
            if dark {
                Color32::from_rgb(147, 197, 253)
            } else {
                Color32::from_rgb(29, 78, 216)
            },
        ),
        Format::Xlsx | Format::Xls | Format::Xlsb | Format::Ods => (
            if dark {
                Color32::from_rgba_unmultiplied(34, 197, 94, 40)
            } else {
                Color32::from_rgba_unmultiplied(22, 163, 74, 24)
            },
            if dark {
                Color32::from_rgb(134, 239, 172)
            } else {
                Color32::from_rgb(21, 128, 61)
            },
        ),
        Format::Pptx => (
            if dark {
                Color32::from_rgba_unmultiplied(249, 115, 22, 42)
            } else {
                Color32::from_rgba_unmultiplied(234, 88, 12, 24)
            },
            if dark {
                Color32::from_rgb(253, 186, 116)
            } else {
                Color32::from_rgb(194, 65, 12)
            },
        ),
        Format::Odt => (
            if dark {
                Color32::from_rgba_unmultiplied(14, 165, 233, 42)
            } else {
                Color32::from_rgba_unmultiplied(2, 132, 199, 24)
            },
            if dark {
                Color32::from_rgb(125, 211, 252)
            } else {
                Color32::from_rgb(3, 105, 161)
            },
        ),
        Format::Epub | Format::Html => (
            if dark {
                Color32::from_rgba_unmultiplied(168, 85, 247, 42)
            } else {
                Color32::from_rgba_unmultiplied(147, 51, 234, 24)
            },
            if dark {
                Color32::from_rgb(216, 180, 254)
            } else {
                Color32::from_rgb(126, 34, 206)
            },
        ),
        Format::Csv | Format::Tsv => (
            if dark {
                Color32::from_rgba_unmultiplied(20, 184, 166, 42)
            } else {
                Color32::from_rgba_unmultiplied(13, 148, 136, 24)
            },
            if dark {
                Color32::from_rgb(94, 234, 212)
            } else {
                Color32::from_rgb(15, 118, 110)
            },
        ),
        Format::Unknown => (
            if dark {
                Color32::from_rgb(51, 65, 85)
            } else {
                Color32::from_rgb(226, 232, 240)
            },
            if dark {
                Color32::from_rgb(203, 213, 225)
            } else {
                Color32::from_rgb(71, 85, 105)
            },
        ),
    }
}

/// Render a compact rounded pill badge.
pub fn pill_badge(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.5).strong().color(fg));
        });
}

/// Render a primary accent action button.
pub fn accent_button(ui: &mut egui::Ui, label: &str, pal: &Palette) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(Color32::WHITE).strong())
            .fill(pal.accent)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(6)),
    )
}

/// Render a toggleable toolbar chip (used for Frontmatter / Redact PII).
pub fn toggle_chip(
    ui: &mut egui::Ui,
    active: &mut bool,
    label: &str,
    active_bg: Color32,
    active_fg: Color32,
    pal: &Palette,
) -> bool {
    let (fill, text_color, stroke) = if *active {
        (active_bg, active_fg, Stroke::new(1.0, active_fg))
    } else {
        (
            pal.bg_elevated,
            pal.text_secondary,
            Stroke::new(1.0, pal.border),
        )
    };

    let prefix = if *active { "• " } else { "" };
    let resp = ui.add(
        egui::Button::new(
            RichText::new(format!("{prefix}{label}"))
                .size(12.0)
                .color(text_color)
                .strong(),
        )
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(6)),
    );
    if resp.clicked() {
        *active = !*active;
        true
    } else {
        false
    }
}
