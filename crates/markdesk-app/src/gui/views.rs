use crate::gui::state::{
    find_match_ranges, format_duration_ms, format_file_size, format_token_count,
    matching_chunk_matches, ChunkPreset, ItemStatus, QueueItem, ViewMode, WorkbenchState,
};
use crate::gui::theme::{
    accent_button, format_badge_colors, pill_badge, toggle_chip, Palette, ThemeMode,
};
use eframe::egui::{
    self, text::LayoutJob, Align, Align2, Color32, CornerRadius, FontId, Id, Key, Label, Layout,
    Margin, Order, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, TextFormat, Vec2,
};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use markdesk_core::{ConversionResult, Format};

/// Stable egui ID for the inline Find input so shortcut handling can check focus cleanly.
pub const FIND_INPUT_ID: &str = "markdesk_inline_find_input";

#[derive(Debug, Clone)]
pub enum UiAction {
    PickFiles,
    PickFolder,
    ExportAllMarkdown,
    ExportAllJson,
    ReprocessOptions,
    ReconvertAll,
    ToggleTheme,
    ClearQueue,
    SelectItem(u64),
    RemoveItem(u64),
    CopyText { text: String, label: String },
    SaveMarkdown(u64),
    SaveJson(u64),
    EnableChunkPreset(ChunkPreset),
}

/// Top toolbar: branding, file actions, AI/RAG toggles, chunk selector, theme toggle.
pub fn render_top_toolbar(
    ui: &mut egui::Ui,
    state: &mut WorkbenchState,
    pal: &Palette,
    actions: &mut Vec<UiAction>,
) {
    let frame = egui::Frame::new()
        .fill(pal.bg_sidebar)
        .stroke(Stroke::new(1.0, pal.border))
        .inner_margin(Margin::symmetric(14, 9));

    egui::Panel::top("markdesk_top_toolbar")
        .frame(frame)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                // Brand badge + title
                egui::Frame::new()
                    .fill(pal.accent)
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::symmetric(7, 4))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("MD")
                                .size(12.5)
                                .strong()
                                .color(Color32::WHITE),
                        );
                    });

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(
                        RichText::new("MarkDesk")
                            .size(15.0)
                            .strong()
                            .color(pal.text_primary),
                    );
                    ui.label(
                        RichText::new("Pure-Rust Office & PDF Workbench")
                            .size(10.5)
                            .color(pal.text_muted),
                    );
                });

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                // Primary file actions
                if accent_button(ui, "+ Add Files", pal)
                    .on_hover_text("Open document files to convert (Ctrl+O / Cmd+O)")
                    .clicked()
                {
                    actions.push(UiAction::PickFiles);
                }
                if ui.button("Add Folder").clicked() {
                    actions.push(UiAction::PickFolder);
                }

                let has_completed = state.completed_count() > 0;
                if ui
                    .add_enabled(has_completed, egui::Button::new("Export All (.md)"))
                    .on_hover_text("Export all converted documents to a directory as .md files")
                    .clicked()
                {
                    actions.push(UiAction::ExportAllMarkdown);
                }
                if ui
                    .add_enabled(has_completed, egui::Button::new("Export All (.json)"))
                    .on_hover_text(
                        "Export all converted documents to a directory as full RAG .json files",
                    )
                    .clicked()
                {
                    actions.push(UiAction::ExportAllJson);
                }

                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);

                // AI / RAG controls (instant in-memory reprocessing via cached ParsedDocument)
                let mut options_changed = false;

                if toggle_chip(
                    ui,
                    &mut state.frontmatter,
                    "Frontmatter",
                    pal.accent_soft,
                    pal.accent,
                    pal,
                ) {
                    options_changed = true;
                }

                if toggle_chip(
                    ui,
                    &mut state.redact_pii,
                    "Redact PII",
                    pal.warning_soft,
                    pal.warning,
                    pal,
                ) {
                    options_changed = true;
                }

                ui.label(RichText::new("Chunks:").size(12.0).color(pal.text_muted));
                let prev_preset = state.chunk_preset;
                let selected_chunk_text = if state.chunk_preset == ChunkPreset::Off {
                    "Off".to_string()
                } else {
                    format!("{} tok", state.chunk_preset.label())
                };
                egui::ComboBox::from_id_salt("chunk_tokens_combo")
                    .selected_text(selected_chunk_text)
                    .width(84.0)
                    .show_ui(ui, |ui| {
                        for &preset in ChunkPreset::ALL {
                            let label = if preset == ChunkPreset::Off {
                                "Off".to_string()
                            } else {
                                format!("{} tokens", preset.label())
                            };
                            ui.selectable_value(&mut state.chunk_preset, preset, label);
                        }
                    });
                if state.chunk_preset != prev_preset {
                    options_changed = true;
                }

                if options_changed && !state.items.is_empty() {
                    actions.push(UiAction::ReprocessOptions);
                }

                let has_items = !state.items.is_empty();
                if ui
                    .add_enabled(has_items, egui::Button::new("Re-convert"))
                    .on_hover_text("Re-read and re-convert all queued files from disk")
                    .clicked()
                {
                    actions.push(UiAction::ReconvertAll);
                }

                // Right-aligned Theme toggle
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let theme_text = match state.theme {
                        ThemeMode::Dark => "Light Mode",
                        ThemeMode::Light => "Dark Mode",
                    };
                    if ui
                        .button(RichText::new(theme_text).size(12.0))
                        .on_hover_text("Switch Dark / Light theme")
                        .clicked()
                    {
                        actions.push(UiAction::ToggleTheme);
                    }
                });
            });
        });
}

/// Bottom status bar: queue summary, toast message, offline badge.
pub fn render_status_bar(ui: &mut egui::Ui, state: &WorkbenchState, pal: &Palette) {
    let frame = egui::Frame::new()
        .fill(pal.bg_sidebar)
        .stroke(Stroke::new(1.0, pal.border))
        .inner_margin(Margin::symmetric(14, 6));

    egui::Panel::bottom("markdesk_status_bar")
        .frame(frame)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let total_files = state.items.len();
                let done_files = state.completed_count();
                let total_tok = format_token_count(state.total_tokens());
                let total_pii = state.total_pii_redacted();

                ui.label(
                    RichText::new(format!("{done_files}/{total_files} files"))
                        .size(11.5)
                        .color(pal.text_secondary),
                );
                ui.label(RichText::new("·").color(pal.text_muted));
                ui.label(
                    RichText::new(total_tok)
                        .size(11.5)
                        .color(pal.text_secondary),
                );

                if total_pii > 0 {
                    ui.label(RichText::new("·").color(pal.text_muted));
                    ui.label(
                        RichText::new(format!("{total_pii} PII redacted"))
                            .size(11.5)
                            .strong()
                            .color(pal.warning),
                    );
                }

                if let Some(toast) = &state.toast {
                    ui.add_space(12.0);
                    let (bg, fg) = if toast.is_error {
                        (pal.danger_soft, pal.danger)
                    } else {
                        (pal.success_soft, pal.success)
                    };
                    pill_badge(ui, &toast.message, bg, fg);
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(
                        Label::new(
                            RichText::new("• Offline · Pure Rust")
                                .size(11.5)
                                .color(pal.teal),
                        )
                        .extend(),
                    );
                });
            });
        });
}

/// Left sidebar: compact drop hint, progress bar, scrollable document queue.
pub fn render_sidebar(
    ui: &mut egui::Ui,
    state: &WorkbenchState,
    pal: &Palette,
    actions: &mut Vec<UiAction>,
) {
    let frame = egui::Frame::new()
        .fill(pal.bg_sidebar)
        .stroke(Stroke::new(1.0, pal.border))
        .inner_margin(Margin::symmetric(10, 10));

    egui::Panel::left("markdesk_queue_sidebar")
        .resizable(true)
        .default_size(292.0)
        .min_size(230.0)
        .max_size(440.0)
        .frame(frame)
        .show(ui, |ui| {
            // Queue header
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("DOCUMENTS")
                        .size(11.0)
                        .strong()
                        .color(pal.text_muted),
                );
                pill_badge(
                    ui,
                    &state.items.len().to_string(),
                    pal.bg_elevated,
                    pal.text_secondary,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            !state.items.is_empty(),
                            egui::Button::new(RichText::new("Clear").size(11.5)).frame(false),
                        )
                        .clicked()
                    {
                        actions.push(UiAction::ClearQueue);
                    }
                });
            });

            ui.add_space(6.0);

            // Compact drop hint
            egui::Frame::new()
                .fill(pal.bg_elevated)
                .stroke(Stroke::new(1.0, pal.border))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("Drop files or folders anywhere to queue")
                            .size(11.5)
                            .color(pal.text_muted),
                    );
                });

            // Batch conversion progress bar
            if let Some((done, total)) = state.active_progress() {
                ui.add_space(8.0);
                let frac = if total > 0 {
                    done as f32 / total as f32
                } else {
                    0.0
                };
                ui.add(
                    egui::ProgressBar::new(frac)
                        .text(format!("Converting {done}/{total}..."))
                        .animate(true)
                        .corner_radius(CornerRadius::same(5)),
                );
            }

            ui.add_space(8.0);

            if state.items.is_empty() {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("Queue is empty")
                            .size(12.5)
                            .color(pal.text_muted),
                    );
                    ui.label(
                        RichText::new("Add Office or PDF files to begin")
                            .size(11.0)
                            .color(pal.text_muted),
                    );
                });
                return;
            }

            ScrollArea::vertical()
                .id_salt("queue_scroll_area")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for item in &state.items {
                        let is_selected = state.selected_id == Some(item.id);
                        render_queue_card(ui, item, is_selected, state.theme, pal, actions);
                        ui.add_space(5.0);
                    }
                });
        });
}

fn render_queue_card(
    ui: &mut egui::Ui,
    item: &QueueItem,
    is_selected: bool,
    mode: ThemeMode,
    pal: &Palette,
    actions: &mut Vec<UiAction>,
) {
    let fill = if is_selected {
        pal.bg_selected
    } else {
        pal.bg_surface
    };
    let stroke = if is_selected {
        Stroke::new(1.2, pal.accent)
    } else {
        Stroke::new(1.0, pal.border)
    };

    let mut remove_clicked = false;
    let card_resp = egui::Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            // Row 1: filename + remove button
            ui.horizontal(|ui| {
                let (badge_bg, badge_fg) = format_badge_colors(item.format, mode);
                pill_badge(
                    ui,
                    &item.format.as_str().to_ascii_uppercase(),
                    badge_bg,
                    badge_fg,
                );

                let max_name_w = (ui.available_width() - 24.0).max(60.0);
                ui.add_sized(
                    [max_name_w, 18.0],
                    egui::Label::new(
                        RichText::new(&item.display_name)
                            .size(12.5)
                            .strong()
                            .color(pal.text_primary),
                    )
                    .truncate(),
                )
                .on_hover_text(item.path.display().to_string());

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let close = ui
                        .add(
                            egui::Button::new(RichText::new("×").size(13.0).color(pal.text_muted))
                                .frame(false),
                        )
                        .on_hover_text("Remove from queue");
                    if close.clicked() {
                        remove_clicked = true;
                    }
                });
            });

            ui.add_space(4.0);

            // Row 2: status / token count / PII count
            ui.horizontal(|ui| match &item.status {
                ItemStatus::Converting => {
                    ui.spinner();
                    ui.label(
                        RichText::new("Converting...")
                            .size(11.0)
                            .color(pal.text_muted),
                    );
                }
                ItemStatus::Done(res) => {
                    ui.label(RichText::new("•").size(14.0).strong().color(pal.success));
                    pill_badge(
                        ui,
                        &format_token_count(res.token_count),
                        pal.bg_elevated,
                        pal.text_secondary,
                    );
                    if !res.pii_report.is_empty() {
                        pill_badge(
                            ui,
                            &format!("{} PII", res.pii_report.total_redactions),
                            pal.warning_soft,
                            pal.warning,
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format_duration_ms(res.elapsed_ms))
                                .size(10.5)
                                .color(pal.text_muted),
                        );
                    });
                }
                ItemStatus::Failed(err) => {
                    ui.label(
                        RichText::new("× Failed")
                            .size(11.0)
                            .strong()
                            .color(pal.danger),
                    )
                    .on_hover_text(err);
                }
            });
        })
        .response;

    if remove_clicked {
        actions.push(UiAction::RemoveItem(item.id));
    } else if card_resp.interact(Sense::click()).clicked() {
        actions.push(UiAction::SelectItem(item.id));
    }
}

/// Central workspace panel: either empty landing state or active document workbench.
pub fn render_central_panel(
    ui: &mut egui::Ui,
    state: &mut WorkbenchState,
    cache: &mut CommonMarkCache,
    cached_json: &mut Option<(u64, u64, String)>,
    pal: &Palette,
    actions: &mut Vec<UiAction>,
) {
    let frame = egui::Frame::new()
        .fill(pal.bg_canvas)
        .inner_margin(Margin::symmetric(16, 14));

    egui::CentralPanel::default().frame(frame).show(ui, |ui| {
        let Some(selected) = state.selected_item().cloned() else {
            render_empty_state(ui, state.theme, pal, actions);
            return;
        };

        render_active_document(ui, &selected, state, cache, cached_json, pal, actions);
    });
}

fn render_empty_state(
    ui: &mut egui::Ui,
    mode: ThemeMode,
    pal: &Palette,
    actions: &mut Vec<UiAction>,
) {
    ui.vertical_centered(|ui| {
        let top_pad = ((ui.available_height() - 360.0) * 0.35).max(20.0);
        ui.add_space(top_pad);

        let card_width = ui.available_width().min(660.0);
        egui::Frame::new()
            .fill(pal.bg_surface)
            .stroke(Stroke::new(1.5, pal.border_strong))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::symmetric(32, 30))
            .show(ui, |ui| {
                ui.set_width(card_width - 64.0);
                ui.vertical_centered(|ui| {
                    pill_badge(
                        ui,
                        "100% OFFLINE · PURE-RUST ENGINE",
                        pal.accent_soft,
                        pal.accent,
                    );
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("Drop Office & PDF Documents Here")
                            .size(22.0)
                            .strong()
                            .color(pal.text_primary),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "Instant conversion to AI/RAG-ready Markdown & JSON with token counting, heading-aware chunking, and offline PII redaction.",
                        )
                        .size(13.0)
                        .color(pal.text_muted),
                    );

                    ui.add_space(20.0);

                    // Primary CTA row
                    ui.horizontal(|ui| {
                        let btn_group_w = 240.0;
                        let pad = ((ui.available_width() - btn_group_w) * 0.5).max(0.0);
                        ui.add_space(pad);
                        if accent_button(ui, "  Open Files...  ", pal)
                            .on_hover_text("Open files (Ctrl+O / Cmd+O)")
                            .clicked()
                        {
                            actions.push(UiAction::PickFiles);
                        }
                        ui.add_space(8.0);
                        if ui.button("  Open Folder...  ").clicked() {
                            actions.push(UiAction::PickFolder);
                        }
                    });

                    ui.add_space(22.0);
                    ui.separator();
                    ui.add_space(14.0);

                    ui.label(
                        RichText::new("SUPPORTED FORMATS")
                            .size(10.5)
                            .strong()
                            .color(pal.text_muted),
                    );
                    ui.add_space(8.0);

                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        for &fmt in markdesk_core::supported_formats() {
                            let (bg, fg) = format_badge_colors(fmt, mode);
                            pill_badge(ui, &format!(".{}", fmt.as_str()), bg, fg);
                        }
                    });
                });
            });
    });
}

fn render_active_document(
    ui: &mut egui::Ui,
    item: &QueueItem,
    state: &mut WorkbenchState,
    cache: &mut CommonMarkCache,
    cached_json: &mut Option<(u64, u64, String)>,
    pal: &Palette,
    actions: &mut Vec<UiAction>,
) {
    // Active file header bar
    egui::Frame::new()
        .fill(pal.bg_surface)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let (badge_bg, badge_fg) = format_badge_colors(item.format, state.theme);
                pill_badge(
                    ui,
                    &item.format.as_str().to_ascii_uppercase(),
                    badge_bg,
                    badge_fg,
                );
                ui.label(
                    RichText::new(&item.display_name)
                        .size(15.0)
                        .strong()
                        .color(pal.text_primary),
                )
                .on_hover_text(item.path.display().to_string());

                if let Some(res) = item.result() {
                    ui.add_space(6.0);
                    pill_badge(
                        ui,
                        &format!("{} words", res.metadata.word_count),
                        pal.bg_elevated,
                        pal.text_secondary,
                    );
                    pill_badge(
                        ui,
                        &format_token_count(res.token_count),
                        pal.accent_soft,
                        pal.accent,
                    );
                    if !res.chunks.is_empty() {
                        pill_badge(
                            ui,
                            &format!("{} chunks", res.chunks.len()),
                            pal.bg_elevated,
                            pal.teal,
                        );
                    }
                    if !res.pii_report.is_empty() {
                        pill_badge(
                            ui,
                            &format!("{} PII redacted", res.pii_report.total_redactions),
                            pal.warning_soft,
                            pal.warning,
                        );
                    }
                    pill_badge(
                        ui,
                        &format_duration_ms(res.elapsed_ms),
                        pal.bg_elevated,
                        pal.text_muted,
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Save .json").clicked() {
                            actions.push(UiAction::SaveJson(item.id));
                        }
                        if ui.button("Save .md").clicked() {
                            actions.push(UiAction::SaveMarkdown(item.id));
                        }
                        if accent_button(ui, "Copy Markdown", pal).clicked() {
                            actions.push(UiAction::CopyText {
                                text: res.markdown.clone(),
                                label: "Markdown copied to clipboard".to_string(),
                            });
                        }
                    });
                }
            });
        });

    ui.add_space(10.0);

    // Handle Converting / Failed states cleanly
    match &item.status {
        ItemStatus::Converting => {
            ui.centered_and_justified(|ui| {
                ui.vertical_centered(|ui| {
                    ui.spinner();
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(format!("Converting {}...", item.display_name))
                            .size(14.0)
                            .color(pal.text_secondary),
                    );
                });
            });
            return;
        }
        ItemStatus::Failed(err) => {
            egui::Frame::new()
                .fill(pal.danger_soft)
                .stroke(Stroke::new(1.0, pal.danger))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(18))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Conversion Failed")
                            .size(15.0)
                            .strong()
                            .color(pal.danger),
                    );
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).size(13.0).color(pal.text_primary));
                });
            return;
        }
        ItemStatus::Done(_) => {}
    }

    let Some(res) = item.result() else {
        return;
    };

    // Optional warnings strip
    if !res.warnings.is_empty() {
        egui::Frame::new()
            .fill(pal.warning_soft)
            .stroke(Stroke::new(1.0, pal.warning))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("Warnings ({}):", res.warnings.len()))
                            .size(11.5)
                            .strong()
                            .color(pal.warning),
                    );
                    ui.label(
                        RichText::new(res.warnings.join(" · "))
                            .size(11.5)
                            .color(pal.text_primary),
                    );
                });
            });
        ui.add_space(8.0);
    }

    // View mode segmented tabs + right-aligned Find trigger
    ui.horizontal_wrapped(|ui| {
        for &mode in ViewMode::ALL {
            let active = state.view_mode == mode;
            let label = match mode {
                ViewMode::Chunks if !res.chunks.is_empty() => {
                    format!("{} ({})", mode.label(), res.chunks.len())
                }
                _ => mode.label().to_string(),
            };
            let (fill, fg, stroke) = if active {
                (pal.accent_soft, pal.accent, Stroke::new(1.0, pal.accent))
            } else {
                (
                    pal.bg_surface,
                    pal.text_secondary,
                    Stroke::new(1.0, pal.border),
                )
            };
            if ui
                .add(
                    egui::Button::new(RichText::new(label).size(12.5).strong().color(fg))
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(7)),
                )
                .clicked()
            {
                state.view_mode = mode;
            }
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let find_active = state.find_open && state.view_mode.supports_find();
            let (fill, fg, stroke) = if find_active {
                (pal.accent_soft, pal.accent, Stroke::new(1.0, pal.accent))
            } else {
                (
                    pal.bg_surface,
                    pal.text_secondary,
                    Stroke::new(1.0, pal.border),
                )
            };
            if ui
                .add(
                    egui::Button::new(RichText::new("Find").size(12.0).strong().color(fg))
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(7)),
                )
                .on_hover_text("Find in Raw Markdown & RAG Chunks (Ctrl+F / Cmd+F)")
                .clicked()
            {
                if find_active {
                    state.close_find();
                } else {
                    state.open_find();
                }
            }
        });
    });

    ui.add_space(8.0);

    // Inline Find bar for Raw Markdown (Split/Raw) and RAG Chunks views
    let active_query = if state.find_open && state.view_mode.supports_find() {
        render_find_bar(ui, res, state, pal);
        ui.add_space(8.0);
        if state.find_query.is_empty() {
            None
        } else {
            Some((
                state.find_query.as_str(),
                state.find_case_sensitive,
                state.find_active_match,
            ))
        }
    } else {
        None
    };

    // Tab content
    let scroll_to_match = state.find_scroll_requested;
    match state.view_mode {
        ViewMode::Split => {
            if render_split_view(ui, res, cache, active_query, pal, scroll_to_match) {
                state.find_scroll_requested = false;
            }
        }
        ViewMode::Raw => {
            if render_raw_pane_with_scroll(
                ui,
                &res.markdown,
                active_query,
                pal,
                "raw_full_scroll",
                scroll_to_match,
            ) {
                state.find_scroll_requested = false;
            }
        }
        ViewMode::Rendered => {
            render_rendered_pane(ui, &res.raw_markdown, cache, pal, "rendered_full_scroll")
        }
        ViewMode::Chunks => render_chunks_view(ui, res, state, pal, actions),
        ViewMode::Metadata => render_metadata_view(ui, item, res, state, cached_json, pal, actions),
    }
}

fn render_find_bar(
    ui: &mut egui::Ui,
    res: &ConversionResult,
    state: &mut WorkbenchState,
    pal: &Palette,
) {
    let is_chunks_view = state.view_mode == ViewMode::Chunks;

    let (raw_total, chunk_hits_count, chunk_match_total) = if state.find_query.is_empty() {
        (0, 0, 0)
    } else if is_chunks_view {
        let matched =
            matching_chunk_matches(&res.chunks, &state.find_query, state.find_case_sensitive);
        let total_matches: usize = matched.iter().map(|(_, c)| *c).sum();
        (0, matched.len(), total_matches)
    } else {
        let ranges = find_match_ranges(&res.markdown, &state.find_query, state.find_case_sensitive);
        (ranges.len(), 0, 0)
    };

    let nav_total = if is_chunks_view {
        chunk_hits_count
    } else {
        raw_total
    };
    if nav_total == 0 || state.find_active_match >= nav_total {
        state.find_active_match = 0;
    }

    egui::Frame::new()
        .fill(pal.bg_surface)
        .stroke(Stroke::new(1.0, pal.accent))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 7))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("Find:")
                        .size(12.0)
                        .strong()
                        .color(pal.text_secondary),
                );

                let prev_query = state.find_query.clone();
                let resp = ui.add(
                    TextEdit::singleline(&mut state.find_query)
                        .id(Id::unique(FIND_INPUT_ID))
                        .hint_text(if is_chunks_view {
                            "Filter & highlight chunks..."
                        } else {
                            "Search raw Markdown..."
                        })
                        .desired_width(240.0),
                );

                if state.find_focus_requested {
                    resp.request_focus();
                    state.find_focus_requested = false;
                }

                if state.find_query != prev_query {
                    state.find_active_match = 0;
                    state.find_scroll_requested = true;
                }

                if resp.has_focus() && nav_total > 0 {
                    let (enter_next, shift_enter_prev) = ui.ctx().input(|i| {
                        let enter = i.key_pressed(Key::Enter);
                        (enter && !i.modifiers.shift, enter && i.modifiers.shift)
                    });
                    if enter_next {
                        state.step_find_match(nav_total, true);
                    } else if shift_enter_prev {
                        state.step_find_match(nav_total, false);
                    }
                }

                // Case sensitivity toggle chip
                if toggle_chip(
                    ui,
                    &mut state.find_case_sensitive,
                    "Aa",
                    pal.accent_soft,
                    pal.accent,
                    pal,
                ) {
                    state.find_active_match = 0;
                    state.find_scroll_requested = true;
                }

                // Live match count badge
                if !state.find_query.is_empty() {
                    if is_chunks_view {
                        if chunk_hits_count == 0 {
                            pill_badge(ui, "0 matches", pal.danger_soft, pal.danger);
                        } else {
                            pill_badge(
                                ui,
                                &format!(
                                    "{chunk_hits_count}/{} chunks · {chunk_match_total} matches",
                                    res.chunks.len()
                                ),
                                pal.accent_soft,
                                pal.accent,
                            );
                        }
                    } else if nav_total == 0 {
                        pill_badge(ui, "0 matches", pal.danger_soft, pal.danger);
                    } else {
                        let count_label = if is_chunks_view {
                            format!(
                                "{} / {} chunks · {chunk_match_total} matches",
                                state.find_active_match + 1,
                                chunk_hits_count
                            )
                        } else {
                            format!("{} / {} matches", state.find_active_match + 1, raw_total)
                        };
                        pill_badge(ui, &count_label, pal.accent_soft, pal.accent);

                        if ui
                            .small_button("‹")
                            .on_hover_text("Previous match (Shift+Enter)")
                            .clicked()
                        {
                            state.step_find_match(nav_total, false);
                        }
                        if ui
                            .small_button("›")
                            .on_hover_text("Next match (Enter)")
                            .clicked()
                        {
                            state.step_find_match(nav_total, true);
                        }
                    }

                    if ui.small_button("Clear").clicked() {
                        state.find_query.clear();
                        state.find_active_match = 0;
                        state.find_focus_requested = true;
                    }
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("×").size(14.0).color(pal.text_secondary),
                            )
                            .frame(false),
                        )
                        .on_hover_text("Close find bar (Esc)")
                        .clicked()
                    {
                        state.close_find();
                    }
                    ui.label(
                        RichText::new("Esc to close")
                            .size(10.5)
                            .color(pal.text_muted),
                    );
                });
            });
        });
}

fn build_highlighted_layout_job(
    text: &str,
    query: &str,
    case_sensitive: bool,
    active_match: Option<usize>,
    wrap_width: f32,
    font_size: f32,
    pal: &Palette,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;

    let normal_fmt = TextFormat {
        font_id: FontId::monospace(font_size),
        color: pal.text_primary,
        ..Default::default()
    };
    let match_fmt = TextFormat {
        font_id: FontId::monospace(font_size),
        color: pal.text_primary,
        background: pal.warning_soft,
        ..Default::default()
    };
    let active_fmt = TextFormat {
        font_id: FontId::monospace(font_size),
        color: Color32::WHITE,
        background: pal.accent,
        ..Default::default()
    };

    let ranges = find_match_ranges(text, query, case_sensitive);
    if ranges.is_empty() {
        job.append(text, 0.0, normal_fmt);
        return job;
    }

    let mut cursor = 0usize;
    for (idx, (start, end)) in ranges.into_iter().enumerate() {
        if start > cursor {
            job.append(&text[cursor..start], 0.0, normal_fmt.clone());
        }
        let fmt = if active_match == Some(idx) {
            active_fmt.clone()
        } else {
            match_fmt.clone()
        };
        job.append(&text[start..end], 0.0, fmt);
        cursor = end;
    }
    if cursor < text.len() {
        job.append(&text[cursor..], 0.0, normal_fmt);
    }
    job
}

fn render_split_view(
    ui: &mut egui::Ui,
    res: &ConversionResult,
    cache: &mut CommonMarkCache,
    active_query: Option<(&str, bool, usize)>,
    pal: &Palette,
    scroll_to_match: bool,
) -> bool {
    let total_w = ui.available_width();
    let total_h = ui.available_height().max(180.0);

    if total_w < 620.0 {
        render_rendered_pane(ui, &res.raw_markdown, cache, pal, "split_narrow_scroll");
        return false;
    }
    let mut scrolled = false;

    let gap = 12.0;
    let half_w = ((total_w - gap) * 0.5).max(200.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        ui.allocate_ui_with_layout(
            Vec2::new(half_w, total_h),
            Layout::top_down(Align::Min),
            |ui| {
                ui.label(
                    RichText::new("RAW MARKDOWN")
                        .size(10.5)
                        .strong()
                        .color(pal.text_muted),
                );
                ui.add_space(4.0);
                scrolled = render_raw_pane_with_scroll(
                    ui,
                    &res.markdown,
                    active_query,
                    pal,
                    "split_raw_scroll",
                    scroll_to_match,
                );
            },
        );

        ui.allocate_ui_with_layout(
            Vec2::new(half_w, total_h),
            Layout::top_down(Align::Min),
            |ui| {
                ui.label(
                    RichText::new("RENDERED PREVIEW")
                        .size(10.5)
                        .strong()
                        .color(pal.text_muted),
                );
                ui.add_space(4.0);
                render_rendered_pane(ui, &res.raw_markdown, cache, pal, "split_rendered_scroll");
            },
        );
    });
    scrolled
}

fn render_raw_pane_with_scroll(
    ui: &mut egui::Ui,
    markdown: &str,
    active_query: Option<(&str, bool, usize)>,
    pal: &Palette,
    scroll_id: &str,
    scroll_to_match: bool,
) -> bool {
    let mut scrolled = false;
    egui::Frame::new()
        .fill(pal.bg_surface)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ScrollArea::both()
                .id_salt(scroll_id)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if let Some((query, case_sensitive, active_idx)) = active_query {
                        let job = build_highlighted_layout_job(
                            markdown,
                            query,
                            case_sensitive,
                            Some(active_idx),
                            ui.available_width(),
                            12.5,
                            pal,
                        );
                        let galley = ui.painter().layout_job(job);
                        let response = ui.label(galley.clone());
                        if scroll_to_match {
                            if let Some(rect) = active_match_rect(
                                markdown,
                                query,
                                case_sensitive,
                                active_idx,
                                &galley,
                                response.rect.min,
                            ) {
                                ui.scroll_to_rect(rect, Some(Align::Center));
                                scrolled = true;
                            }
                        }
                    } else {
                        let mut text = markdown;
                        ui.add(
                            TextEdit::multiline(&mut text)
                                .code_editor()
                                .frame(egui::Frame::NONE)
                                .desired_width(f32::INFINITY)
                                .font(FontId::monospace(12.5)),
                        );
                    }
                });
        });
    scrolled
}

fn active_match_rect(
    text: &str,
    query: &str,
    case_sensitive: bool,
    active_idx: usize,
    galley: &egui::Galley,
    origin: egui::Pos2,
) -> Option<egui::Rect> {
    let ranges = find_match_ranges(text, query, case_sensitive);
    let (start, _) = *ranges.get(active_idx)?;
    let line = text[..start].bytes().filter(|b| *b == b'\n').count() as f32;
    let row_height =
        galley.rect.height() / (text.bytes().filter(|b| *b == b'\n').count() as f32 + 1.0);
    let y = origin.y + line * row_height.max(14.0);
    Some(egui::Rect::from_min_size(
        egui::pos2(origin.x, y),
        Vec2::new(galley.rect.width().max(8.0), row_height.max(14.0)),
    ))
}

fn render_rendered_pane(
    ui: &mut egui::Ui,
    markdown: &str,
    cache: &mut CommonMarkCache,
    pal: &Palette,
    scroll_id: &str,
) {
    egui::Frame::new()
        .fill(pal.bg_surface)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt(scroll_id)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    CommonMarkViewer::new().show(ui, cache, markdown);
                });
        });
}

fn render_chunks_view(
    ui: &mut egui::Ui,
    res: &ConversionResult,
    state: &mut WorkbenchState,
    pal: &Palette,
    actions: &mut Vec<UiAction>,
) {
    if res.chunks.is_empty() {
        egui::Frame::new()
            .fill(pal.bg_surface)
            .stroke(Stroke::new(1.0, pal.border))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(24))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("RAG Chunking is currently Off")
                            .size(15.0)
                            .strong()
                            .color(pal.text_primary),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "Select a token budget to split this document into heading-aware RAG chunks.",
                        )
                        .size(12.5)
                        .color(pal.text_muted),
                    );
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        let pad = ((ui.available_width() - 280.0) * 0.5).max(0.0);
                        ui.add_space(pad);
                        if accent_button(ui, "Enable 512 tokens", pal).clicked() {
                            actions.push(UiAction::EnableChunkPreset(ChunkPreset::Tokens512));
                        }
                        if ui.button("Enable 1024 tokens").clicked() {
                            actions.push(UiAction::EnableChunkPreset(ChunkPreset::Tokens1024));
                        }
                    });
                });
            });
        return;
    }

    let filter_active = state.find_open && !state.find_query.is_empty();
    let visible_chunks: Vec<(usize, usize)> = if filter_active {
        matching_chunk_matches(&res.chunks, &state.find_query, state.find_case_sensitive)
    } else {
        res.chunks.iter().enumerate().map(|(i, _)| (i, 0)).collect()
    };

    if filter_active && visible_chunks.is_empty() {
        egui::Frame::new()
            .fill(pal.bg_surface)
            .stroke(Stroke::new(1.0, pal.border))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(24))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(format!("No RAG chunks match \"{}\"", state.find_query))
                            .size(14.0)
                            .strong()
                            .color(pal.text_primary),
                    );
                    ui.add_space(10.0);
                    if ui.button("Clear search").clicked() {
                        state.find_query.clear();
                        state.find_active_match = 0;
                    }
                });
            });
        return;
    }

    let query_snapshot = if filter_active {
        Some((state.find_query.clone(), state.find_case_sensitive))
    } else {
        None
    };

    let active_chunk = if filter_active {
        visible_chunks
            .get(state.find_active_match)
            .map(|(idx, _)| *idx)
    } else {
        None
    };
    let scroll_to_match = state.find_scroll_requested;

    ScrollArea::vertical()
        .id_salt("rag_chunks_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (chunk_idx, hit_count) in visible_chunks {
                let chunk = &res.chunks[chunk_idx];
                let frame = egui::Frame::new()
                    .fill(if active_chunk == Some(chunk_idx) {
                        pal.accent_soft
                    } else {
                        pal.bg_surface
                    })
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            pill_badge(
                                ui,
                                &format!("Chunk #{}", chunk.index + 1),
                                pal.accent_soft,
                                pal.accent,
                            );
                            pill_badge(
                                ui,
                                &format_token_count(chunk.token_count),
                                pal.bg_elevated,
                                pal.teal,
                            );
                            if hit_count > 0 {
                                pill_badge(
                                    ui,
                                    &format!(
                                        "{hit_count} {}",
                                        if hit_count == 1 { "match" } else { "matches" }
                                    ),
                                    pal.warning_soft,
                                    pal.warning,
                                );
                            }
                            ui.label(
                                RichText::new(format!(
                                    "chars {}..{}",
                                    chunk.char_start, chunk.char_end
                                ))
                                .size(11.0)
                                .color(pal.text_muted),
                            );

                            if !chunk.heading_path.is_empty() {
                                ui.label(
                                    RichText::new(chunk.heading_path.join(" › "))
                                        .size(11.5)
                                        .strong()
                                        .color(pal.text_secondary),
                                );
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("Copy").clicked() {
                                    actions.push(UiAction::CopyText {
                                        text: chunk.text.clone(),
                                        label: format!("Chunk #{} copied", chunk.index + 1),
                                    });
                                }
                            });
                        });

                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(6.0);

                        let mut text = chunk.text.as_str();
                        if let Some((ref query, case_sensitive)) = query_snapshot {
                            let pal_copy = *pal;
                            let mut layouter =
                                |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
                                    let job = build_highlighted_layout_job(
                                        buf.as_str(),
                                        query,
                                        case_sensitive,
                                        None,
                                        wrap_width,
                                        12.0,
                                        &pal_copy,
                                    );
                                    ui.painter().layout_job(job)
                                };
                            ui.add(
                                TextEdit::multiline(&mut text)
                                    .code_editor()
                                    .frame(egui::Frame::NONE)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(3)
                                    .layouter(&mut layouter),
                            );
                        } else {
                            ui.add(
                                TextEdit::multiline(&mut text)
                                    .code_editor()
                                    .frame(egui::Frame::NONE)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(3)
                                    .font(FontId::monospace(12.0)),
                            );
                        }
                    });
                if scroll_to_match && active_chunk == Some(chunk_idx) {
                    ui.scroll_to_rect(frame.response.rect, Some(Align::Center));
                    state.find_scroll_requested = false;
                }
                ui.add_space(8.0);
            }
        });
}

fn render_metadata_view(
    ui: &mut egui::Ui,
    item: &QueueItem,
    res: &ConversionResult,
    state: &mut WorkbenchState,
    cached_json: &mut Option<(u64, u64, String)>,
    pal: &Palette,
    actions: &mut Vec<UiAction>,
) {
    ScrollArea::vertical()
        .id_salt("metadata_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Document Metadata card
            egui::Frame::new()
                .fill(pal.bg_surface)
                .stroke(Stroke::new(1.0, pal.border))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("DOCUMENT METADATA")
                            .size(11.0)
                            .strong()
                            .color(pal.text_muted),
                    );
                    ui.add_space(8.0);

                    let meta = &res.metadata;
                    egui::Grid::new("doc_metadata_grid")
                        .num_columns(2)
                        .spacing([24.0, 6.0])
                        .striped(true)
                        .show(ui, |ui| {
                            kv_row(ui, "Format", res.format.display_name(), pal);
                            kv_row(ui, "MIME Type", res.format.mime_type(), pal);
                            if let Some(src) = &meta.source_name {
                                kv_row(ui, "Source", src, pal);
                            }
                            if let Some(sz) = meta.file_size_bytes {
                                kv_row(ui, "File Size", &format_file_size(sz), pal);
                            }
                            if let Some(t) = &meta.title {
                                kv_row(ui, "Title", t, pal);
                            }
                            if let Some(a) = &meta.author {
                                kv_row(ui, "Author", a, pal);
                            }
                            if let Some(s) = &meta.subject {
                                kv_row(ui, "Subject", s, pal);
                            }
                            if let Some(l) = &meta.language {
                                kv_row(ui, "Language", l, pal);
                            }
                            if let Some(c) = &meta.created {
                                kv_row(ui, "Created", c, pal);
                            }
                            if let Some(m) = &meta.modified {
                                kv_row(ui, "Modified", m, pal);
                            }
                            if let Some(p) = meta.page_count {
                                kv_row(ui, "Pages", &p.to_string(), pal);
                            }
                            if let Some(sh) = meta.sheet_count {
                                kv_row(ui, "Sheets", &sh.to_string(), pal);
                            }
                            if let Some(sl) = meta.slide_count {
                                kv_row(ui, "Slides", &sl.to_string(), pal);
                            }
                            kv_row(ui, "Words", &meta.word_count.to_string(), pal);
                            kv_row(ui, "Characters", &meta.char_count.to_string(), pal);
                            kv_row(ui, "Estimated Tokens", &res.token_count.to_string(), pal);
                            kv_row(ui, "Conversion Time", &format_duration_ms(res.elapsed_ms), pal);
                            for (k, v) in &meta.extra {
                                kv_row(ui, k, v, pal);
                            }
                        });
                });

            ui.add_space(10.0);

            // PII Redaction Breakdown card
            egui::Frame::new()
                .fill(pal.bg_surface)
                .stroke(Stroke::new(1.0, pal.border))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("OFFLINE PII REDACTION")
                                .size(11.0)
                                .strong()
                                .color(pal.text_muted),
                        );
                        if !state.redact_pii {
                            pill_badge(ui, "Disabled", pal.bg_elevated, pal.text_muted);
                        } else if res.pii_report.is_empty() {
                            pill_badge(ui, "Clean (0 found)", pal.success_soft, pal.success);
                        } else {
                            pill_badge(
                                ui,
                                &format!("{} redacted", res.pii_report.total_redactions),
                                pal.warning_soft,
                                pal.warning,
                            );
                        }
                    });
                    ui.add_space(6.0);
                    if res.pii_report.is_empty() {
                        let msg = if state.redact_pii {
                            "No emails, phone numbers, credit cards, or API keys were detected."
                        } else {
                            "Toggle \"Redact PII\" in the top toolbar to scan and mask sensitive entities offline."
                        };
                        ui.label(RichText::new(msg).size(12.0).color(pal.text_muted));
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            for (kind, count) in &res.pii_report.counts {
                                pill_badge(
                                    ui,
                                    &format!("{}: {count}", kind.as_str()),
                                    pal.warning_soft,
                                    pal.warning,
                                );
                            }
                        });
                    }
                });

            ui.add_space(10.0);

            // Collapsible Pretty JSON card
            let need_refresh = match cached_json.as_ref() {
                Some((id, gen, _)) => *id != item.id || *gen != item.generation,
                None => true,
            };
            if need_refresh {
                let pretty = serde_json::to_string_pretty(res)
                    .unwrap_or_else(|e| format!("{{\"error\": \"{e}\"}}"));
                *cached_json = Some((item.id, item.generation, pretty));
            }
            let json_str = cached_json
                .as_ref()
                .map(|(_, _, s)| s.as_str())
                .unwrap_or("");

            egui::Frame::new()
                .fill(pal.bg_surface)
                .stroke(Stroke::new(1.0, pal.border))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let toggle_label = if state.json_expanded {
                            "− RAW JSON OUTPUT"
                        } else {
                            "+ RAW JSON OUTPUT"
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(toggle_label)
                                        .size(11.0)
                                        .strong()
                                        .color(pal.text_muted),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            state.json_expanded = !state.json_expanded;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("Copy JSON").clicked() {
                                actions.push(UiAction::CopyText {
                                    text: json_str.to_owned(),
                                    label: "JSON copied to clipboard".to_string(),
                                });
                            }
                        });
                    });

                    if state.json_expanded {
                        ui.add_space(8.0);
                        let mut view = json_str;
                        ui.add(
                            TextEdit::multiline(&mut view)
                                .code_editor()
                                .frame(egui::Frame::NONE)
                                .desired_width(f32::INFINITY)
                                .font(FontId::monospace(11.5)),
                        );
                    }
                });
        });
}

fn kv_row(ui: &mut egui::Ui, key: &str, value: &str, pal: &Palette) {
    ui.label(RichText::new(key).size(12.0).color(pal.text_muted));
    ui.label(RichText::new(value).size(12.0).color(pal.text_primary));
    ui.end_row();
}

/// Translucent full-window overlay shown while files are dragged over the application window.
pub fn render_drag_overlay(ctx: &egui::Context, hovered_names: &[String], pal: &Palette) {
    if hovered_names.is_empty() {
        return;
    }

    let screen = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(
        Order::Foreground,
        Id::unique("markdesk_drag_overlay_bg"),
    ));
    painter.rect_filled(
        screen,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(10, 15, 28, 175),
    );
    painter.rect_stroke(
        screen.shrink(18.0),
        CornerRadius::same(14),
        Stroke::new(2.5, pal.accent),
        StrokeKind::Inside,
    );

    egui::Area::new(Id::unique("markdesk_drag_overlay_card"))
        .order(Order::Tooltip)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(pal.bg_surface)
                .stroke(Stroke::new(1.5, pal.accent))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(28, 22))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("Drop to Convert with MarkDesk")
                                .size(19.0)
                                .strong()
                                .color(pal.text_primary),
                        );
                        ui.add_space(6.0);
                        let summary = if hovered_names.len() == 1 {
                            hovered_names[0].clone()
                        } else {
                            format!("{} items ready to queue", hovered_names.len())
                        };
                        ui.label(RichText::new(summary).size(13.0).color(pal.teal));
                    });
                });
        });
}

/// Supported file extensions passed to native `rfd::FileDialog` filters.
pub fn supported_file_extensions() -> Vec<&'static str> {
    let mut exts = Vec::new();
    for &fmt in markdesk_core::supported_formats() {
        if fmt != Format::Unknown {
            exts.extend_from_slice(fmt.extensions());
        }
    }
    exts
}
