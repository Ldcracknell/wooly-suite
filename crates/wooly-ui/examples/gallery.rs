//! Interactive Darkline component & standard modal gallery (`cargo run -p wooly-ui --example gallery`).

use eframe::egui;
use std::path::{Path, PathBuf};
use std::time::Instant;
use wooly_ui::chrome::{
    appearance_menu, default_viewport_builder, handle_csd_resize, menu_item, paint_csd_border,
    paint_floating_toast, recent_files_menu, titlebar_drag_spacer, toast_alpha,
    window_controls_row, window_controls_width, RecentFilesAction, TOP_BAR_HEIGHT,
};
use wooly_ui::icons::{CoreIcon, CoreIconAtlas};
use wooly_ui::modal::{
    show_about_modal, show_alert_modal, show_confirm_delete_modal, show_crash_recovery_modal,
    show_overwrite_confirm_modal, show_shortcuts_dialog_modal, show_unsaved_changes_modal,
    show_update_dialog_modal, AboutInfo, CrashRecoveryItem, ShortcutGroup, UnsavedChangesPrompt,
    UpdateDialogSummary, UpdateDialogView,
};
use wooly_ui::widgets::{
    darkline_button, darkline_slider, hairline_frame, icon_button, icon_button_compact,
    panel_frame, section_label, segmented_control, segmented_control_full_width, subtle_divider,
    tab_pill, toolbar_action_button, workspace_card_frame, ButtonKind,
};
use wooly_ui::{apply_theme, resolve_theme, ColorTheme, ThemeColors};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActiveModal {
    UnsavedSingle,
    UnsavedMulti,
    CrashRecovery,
    Alert,
    Overwrite,
    ConfirmDelete,
    UpdateAvailable,
    UpdateUpToDate,
    UpdateChecking,
    Shortcuts,
    About,
}

struct GalleryApp {
    color_theme: ColorTheme,
    theme: ThemeColors,
    theme_applied: bool,
    atlas: CoreIconAtlas,
    seg_a: usize,
    seg_b: usize,
    slider_val: i32,
    active_tab: usize,
    active_modal: Option<ActiveModal>,
    toast: Option<(String, Instant)>,
    recent: Vec<PathBuf>,
    last_canvas_rect: egui::Rect,
}

impl GalleryApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        wooly_ui::fonts::install_fonts(&cc.egui_ctx);
        let theme = resolve_theme(&cc.egui_ctx, ColorTheme::Dark);
        apply_theme(&cc.egui_ctx, &theme);
        Self {
            color_theme: ColorTheme::Dark,
            theme,
            theme_applied: true,
            atlas: CoreIconAtlas::new(),
            seg_a: 0,
            seg_b: 1,
            slider_val: 64,
            active_tab: 0,
            active_modal: None,
            toast: None,
            recent: vec![
                PathBuf::from("/home/user/art/concept.ora"),
                PathBuf::from("/home/user/notes/spec.wdoc"),
            ],
            last_canvas_rect: egui::Rect::NOTHING,
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn sync_theme(&mut self, ctx: &egui::Context) {
        let next = resolve_theme(ctx, self.color_theme);
        if !self.theme_applied || next.dark != self.theme.dark {
            self.theme = next;
            apply_theme(ctx, &self.theme);
            self.theme_applied = true;
        }
    }
}

impl eframe::App for GalleryApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.sync_theme(&ctx);
        let theme = self.theme;
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let content_rect = ctx.content_rect();
        let hover_pos = ctx.input(|i| i.pointer.hover_pos());
        let primary_pressed = ctx.input(|i| i.pointer.primary_pressed());

        handle_csd_resize(
            &ctx,
            self.active_modal.is_some(),
            maximized,
            content_rect,
            hover_pos,
            primary_pressed,
        );

        egui::Panel::top("gallery_top_bar")
            .exact_size(TOP_BAR_HEIGHT)
            .frame(panel_frame(&theme, egui::Margin::symmetric(8, 5)))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let menu_btn = icon_button(
                        ui,
                        &mut self.atlas,
                        &theme,
                        CoreIcon::Menu,
                        false,
                        "Menu",
                    );
                    egui::Popup::menu(&menu_btn).show(|ui| {
                        ui.set_min_width(220.0);
                        ui.menu_button("File", |ui| {
                            if menu_item(ui, "New", "Ctrl+N") {
                                self.show_toast("File → New");
                            }
                            if let Some(act) = recent_files_menu(ui, &self.recent) {
                                match act {
                                    RecentFilesAction::Open(p) => {
                                        self.show_toast(format!("Open {}", p.display()));
                                    }
                                    RecentFilesAction::ClearRecent => self.recent.clear(),
                                }
                            }
                            ui.separator();
                            if menu_item(ui, "Quit", "Ctrl+Q") {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });
                        ui.menu_button("Settings", |ui| {
                            if let Some(next) = appearance_menu(ui, self.color_theme) {
                                self.color_theme = next;
                                self.theme_applied = false;
                            }
                        });
                    });

                    for (i, (name, modified)) in [("gallery.wooly", true), ("Untitled", false)]
                        .into_iter()
                        .enumerate()
                    {
                        let (resp, closed) = tab_pill(
                            ui,
                            &mut self.atlas,
                            CoreIcon::File,
                            CoreIcon::Close,
                            &theme,
                            name,
                            name,
                            self.active_tab == i,
                            modified,
                        );
                        if resp.clicked() {
                            self.active_tab = i;
                        }
                        if closed {
                            self.show_toast(format!("Close clicked on {name}"));
                        }
                    }

                    if icon_button(ui, &mut self.atlas, &theme, CoreIcon::Plus, false, "New tab")
                        .clicked()
                    {
                        self.show_toast("New tab");
                    }

                    let spacer_w = (ui.available_width() - window_controls_width() - 8.0).max(8.0);
                    titlebar_drag_spacer(ui, spacer_w, maximized);

                    if window_controls_row(ui, &theme, maximized) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });

        egui::CentralPanel::default()
            .frame(panel_frame(&theme, egui::Margin::same(8)))
            .show(ui, |ui| {
                workspace_card_frame(&theme).show(ui, |ui| {
                    self.last_canvas_rect = ui.available_rect_before_wrap();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            ui.add_space(16.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(820.0);
                                ui.label(
                                    egui::RichText::new("Wooly Suite — Darkline Gallery")
                                        .size(18.0)
                                        .strong(),
                                );
                                ui.add_space(8.0);

                                hairline_frame(&theme).show(ui, |ui| {
                                    section_label(ui, &theme, "APPEARANCE & BUTTONS");
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        let mut idx = match self.color_theme {
                                            ColorTheme::System => 0,
                                            ColorTheme::Dark => 1,
                                            ColorTheme::Light => 2,
                                        };
                                        if segmented_control(
                                            ui,
                                            &theme,
                                            &["System", "Dark", "Light"],
                                            &mut idx,
                                        )
                                        .changed()
                                        {
                                            self.color_theme = match idx {
                                                1 => ColorTheme::Dark,
                                                2 => ColorTheme::Light,
                                                _ => ColorTheme::System,
                                            };
                                            self.theme_applied = false;
                                        }
                                        subtle_divider(ui, &theme);
                                        if darkline_button(ui, &theme, "Primary", ButtonKind::Primary) {
                                            self.show_toast("Primary button clicked");
                                        }
                                        if darkline_button(
                                            ui,
                                            &theme,
                                            "Secondary",
                                            ButtonKind::Secondary,
                                        ) {
                                            self.show_toast("Secondary button clicked");
                                        }
                                        if darkline_button(ui, &theme, "Danger", ButtonKind::Danger) {
                                            self.show_toast("Danger button clicked");
                                        }
                                        if toolbar_action_button(ui, &theme, "Toolbar", false) {
                                            self.show_toast("Toolbar pill clicked");
                                        }
                                    });
                                });

                                ui.add_space(8.0);
                                hairline_frame(&theme).show(ui, |ui| {
                                    section_label(ui, &theme, "CONTROLS & CORE ICONS");
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        for (i, icon) in CoreIcon::ALL.into_iter().enumerate() {
                                            let _ = icon_button_compact(
                                                ui,
                                                &mut self.atlas,
                                                &theme,
                                                icon,
                                                i == 0,
                                                &format!("{icon:?}"),
                                            );
                                        }
                                    });
                                    ui.add_space(6.0);
                                    let _ = segmented_control_full_width(
                                        ui,
                                        &theme,
                                        &["First", "Second", "Third"],
                                        &mut self.seg_b,
                                    );
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        ui.label(format!("Slider: {}", self.slider_val));
                                        darkline_slider(
                                            ui,
                                            &theme,
                                            &mut self.slider_val,
                                            0,
                                            100,
                                            240.0,
                                        );
                                        let _ = segmented_control(
                                            ui,
                                            &theme,
                                            &["A", "B"],
                                            &mut self.seg_a,
                                        );
                                    });
                                });

                                ui.add_space(8.0);
                                hairline_frame(&theme).show(ui, |ui| {
                                    section_label(ui, &theme, "STANDARD SUITE MODALS");
                                    ui.add_space(6.0);
                                    ui.horizontal_wrapped(|ui| {
                                        for (label, modal) in [
                                            ("Unsaved (Single)", ActiveModal::UnsavedSingle),
                                            ("Unsaved (Multi)", ActiveModal::UnsavedMulti),
                                            ("Crash Recovery", ActiveModal::CrashRecovery),
                                            ("Alert", ActiveModal::Alert),
                                            ("Overwrite Confirm", ActiveModal::Overwrite),
                                            ("Confirm Delete", ActiveModal::ConfirmDelete),
                                            ("Update Available", ActiveModal::UpdateAvailable),
                                            ("Update Up-to-date", ActiveModal::UpdateUpToDate),
                                            ("Update Checking", ActiveModal::UpdateChecking),
                                            ("Shortcuts", ActiveModal::Shortcuts),
                                            ("About", ActiveModal::About),
                                        ] {
                                            if darkline_button(
                                                ui,
                                                &theme,
                                                label,
                                                ButtonKind::Secondary,
                                            ) {
                                                self.active_modal = Some(modal);
                                            }
                                        }
                                    });
                                });
                            });
                        });
                    });
                });
            });

        if let Some(modal) = self.active_modal {
            match modal {
                ActiveModal::UnsavedSingle => {
                    if let Some(act) = show_unsaved_changes_modal(
                        &ctx,
                        &theme,
                        &UnsavedChangesPrompt {
                            doc_name: "concept.ora",
                            remaining_count: 1,
                            quit_after: false,
                        },
                    ) {
                        self.show_toast(format!("UnsavedChanges → {act:?}"));
                        self.active_modal = None;
                    }
                }
                ActiveModal::UnsavedMulti => {
                    if let Some(act) = show_unsaved_changes_modal(
                        &ctx,
                        &theme,
                        &UnsavedChangesPrompt {
                            doc_name: "notes.wdoc",
                            remaining_count: 3,
                            quit_after: true,
                        },
                    ) {
                        self.show_toast(format!("UnsavedChanges → {act:?}"));
                        self.active_modal = None;
                    }
                }
                ActiveModal::CrashRecovery => {
                    let p = PathBuf::from("/home/user/art/draft.ora");
                    let items = [
                        CrashRecoveryItem {
                            title: "draft.ora",
                            path: Some(&p),
                        },
                        CrashRecoveryItem {
                            title: "Untitled",
                            path: None,
                        },
                    ];
                    if let Some(act) = show_crash_recovery_modal(&ctx, &theme, "Wooly Gallery", &items) {
                        self.show_toast(format!("CrashRecovery → {act:?}"));
                        self.active_modal = None;
                    }
                }
                ActiveModal::Alert => {
                    if show_alert_modal(
                        &ctx,
                        &theme,
                        "Export failed",
                        "Could not write destination file because the directory is read-only.",
                    ) {
                        self.active_modal = None;
                    }
                }
                ActiveModal::Overwrite => {
                    if let Some(act) = show_overwrite_confirm_modal(
                        &ctx,
                        &theme,
                        Path::new("/home/user/Desktop/export.png"),
                    ) {
                        self.show_toast(format!("Overwrite → {act:?}"));
                        self.active_modal = None;
                    }
                }
                ActiveModal::ConfirmDelete => {
                    if let Some(act) = show_confirm_delete_modal(
                        &ctx,
                        &theme,
                        "Delete layer",
                        "Delete layer \"Background\"? This cannot be undone from this dialog.",
                        "Delete",
                    ) {
                        self.show_toast(format!("ConfirmDelete → {act:?}"));
                        self.active_modal = None;
                    }
                }
                ActiveModal::UpdateAvailable => {
                    let view = UpdateDialogView::Available(UpdateDialogSummary {
                        version: "2.5.0",
                        tag_name: "v2.5.0",
                        release_page_url: "https://github.com/Ldcracknell/wooly-suite/releases",
                    });
                    if let Some(act) = show_update_dialog_modal(&ctx, &theme, view) {
                        self.show_toast(format!("Update → {act:?}"));
                        self.active_modal = None;
                    }
                }
                ActiveModal::UpdateUpToDate => {
                    let view = UpdateDialogView::UpToDate {
                        current_version: env!("CARGO_PKG_VERSION"),
                    };
                    if let Some(act) = show_update_dialog_modal(&ctx, &theme, view) {
                        self.show_toast(format!("Update → {act:?}"));
                        self.active_modal = None;
                    }
                }
                ActiveModal::UpdateChecking => {
                    let _ = show_update_dialog_modal(&ctx, &theme, UpdateDialogView::Checking);
                }
                ActiveModal::Shortcuts => {
                    const GROUPS: &[ShortcutGroup<'_>] = &[
                        ShortcutGroup {
                            title: "File",
                            items: &[
                                ("New", "Ctrl+N"),
                                ("Open", "Ctrl+O"),
                                ("Save / Save As", "Ctrl+S / Ctrl+Shift+S"),
                                ("Close Tab", "Ctrl+W"),
                                ("Quit", "Ctrl+Q"),
                            ],
                        },
                        ShortcutGroup {
                            title: "View",
                            items: &[
                                ("Zoom In / Out", "Ctrl+= / Ctrl+-"),
                                ("Zen Mode", "Tab"),
                            ],
                        },
                    ];
                    if show_shortcuts_dialog_modal(&ctx, &theme, "Keyboard shortcuts", GROUPS) {
                        self.active_modal = None;
                    }
                }
                ActiveModal::About => {
                    let info = AboutInfo {
                        app_name: "Wooly Gallery",
                        version: env!("CARGO_PKG_VERSION"),
                        tagline: "Darkline component & dialog reference.",
                        description: "Preview every shared wooly-ui widget, color token, and standard modal dialog.",
                        details: &[("Engine", "Rust · egui · wgpu"), ("Suite", "wooly-suite")],
                    };
                    if show_about_modal(&ctx, &theme, &info) {
                        self.active_modal = None;
                    }
                }
            }
        }

        if let Some((msg, at)) = self.toast.clone() {
            let alpha = toast_alpha(at.elapsed());
            if alpha <= 0.0 {
                self.toast = None;
            } else {
                paint_floating_toast(&ctx, &theme, self.last_canvas_rect, &msg, alpha);
                ctx.request_repaint();
            }
        }

        paint_csd_border(&ctx, &theme, content_rect, maximized);
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: default_viewport_builder(
            "Wooly Suite — Darkline Gallery",
            "dev.woolymelon.WoolyGallery",
            None,
        ),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "Wooly Suite — Darkline Gallery",
        options,
        Box::new(|cc| Ok(Box::new(GalleryApp::new(cc)))),
    )
}
