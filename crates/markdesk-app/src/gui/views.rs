use crate::gui::state::{
    format_duration_ms, format_file_size, format_token_count, ChunkPreset, ItemStatus, QueueItem,
    ViewMode, WorkbenchState,
};
use crate::gui::theme::{
    accent_button, format_badge_colors, pill_badge, toggle_chip, Palette, ThemeMode,
};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Id, Layout, Margin, Order, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Vec2,
};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use markdesk_core::{ConversionResult, Format};

#[derive(Debug, Clone)]
pub enum UiAction {
    PickFiles,
    PickFolder,
    ExportAll,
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
                if accent_button(ui, "+ Add Files", pal).clicked() {
                    actions.push(UiAction::PickFiles);
                }
                if ui.button("Add Folder").clicked() {
                    actions.push(UiAction::PickFolder);
                }

                let has_completed = state.completed_count() > 0;
                if ui
                    .add_enabled(has_completed, egui::Button::new("Export All"))
                    .on_hover_text("Export all converted documents to a directory as .md files")
                    .clicked()
                {
                    actions.push(UiAction::ExportAll);
                }

                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);

                // AI / RAG controls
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
                    actions.push(UiAction::ReconvertAll);
                }

                let has_items = !state.items.is_empty();
                if ui
                    .add_enabled(has_items, egui::Button::new("Re-convert"))
                    .on_hover_text("Re-run conversion on all queued files")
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
                    ui.label(
                        RichText::new("• Offline · Pure Rust")
                            .size(11.5)
                            .color(pal.teal),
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
                        if accent_button(ui, "  Open Files...  ", pal).clicked() {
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

    // View mode segmented tabs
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
    });

    ui.add_space(10.0);

    // Tab content
    match state.view_mode {
        ViewMode::Split => render_split_view(ui, res, cache, pal),
        ViewMode::Raw => render_raw_pane(ui, &res.markdown, pal, "raw_full_scroll"),
        ViewMode::Rendered => {
            render_rendered_pane(ui, &res.raw_markdown, cache, pal, "rendered_full_scroll")
        }
        ViewMode::Chunks => render_chunks_view(ui, res, pal, actions),
        ViewMode::Metadata => render_metadata_view(ui, item, res, state, cached_json, pal, actions),
    }
}

fn render_split_view(
    ui: &mut egui::Ui,
    res: &ConversionResult,
    cache: &mut CommonMarkCache,
    pal: &Palette,
) {
    let total_w = ui.available_width();
    let total_h = ui.available_height().max(180.0);

    if total_w < 620.0 {
        render_rendered_pane(ui, &res.raw_markdown, cache, pal, "split_narrow_scroll");
        return;
    }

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
                render_raw_pane(ui, &res.markdown, pal, "split_raw_scroll");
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
}

fn render_raw_pane(ui: &mut egui::Ui, markdown: &str, pal: &Palette, scroll_id: &str) {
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
                    let mut text = markdown;
                    ui.add(
                        TextEdit::multiline(&mut text)
                            .code_editor()
                            .frame(egui::Frame::NONE)
                            .desired_width(f32::INFINITY)
                            .font(FontId::monospace(12.5)),
                    );
                });
        });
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

    ScrollArea::vertical()
        .id_salt("rag_chunks_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for chunk in &res.chunks {
                egui::Frame::new()
                    .fill(pal.bg_surface)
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
                        ui.add(
                            TextEdit::multiline(&mut text)
                                .code_editor()
                                .frame(egui::Frame::NONE)
                                .desired_width(f32::INFINITY)
                                .desired_rows(3)
                                .font(FontId::monospace(12.0)),
                        );
                    });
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
