//! Interactive Wooly UI component & standard modal gallery (`cargo run -p wooly-ui --example gallery`).

use eframe::egui;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use wooly_ui::chrome::{
    appearance_menu, default_viewport_builder, handle_csd_resize, menu_item, paint_csd_border,
    recent_files_menu, show_tab_strip, RecentFilesAction, TabStripAction, TabStripEntry,
    TabStripIcons, ToastState, TOP_BAR_HEIGHT,
};
use wooly_ui::icons::{CoreIcon, CoreIconAtlas};
use wooly_ui::modal::{
    settings_section_heading, settings_toggle_row, show_about_modal, show_alert_modal,
    show_confirm_delete_modal, show_crash_recovery_modal, show_overwrite_confirm_modal,
    show_settings_modal, show_shortcuts_dialog_modal, show_unsaved_changes_modal,
    show_update_dialog_modal, AboutInfo, CrashRecoveryItem, ShortcutGroup, UnsavedChangesPrompt,
    UpdateDialogSummary, UpdateDialogView,
};
use wooly_ui::widgets::{
    action_button, hairline_frame, icon_button_compact, panel_frame, section_label,
    segmented_control, segmented_control_full_width, slider, subtle_divider, toolbar_action_button,
    workspace_card_frame, ButtonKind,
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
    UpdateManual,
    UpdateUpToDate,
    UpdateChecking(Instant),
    Settings,
    Shortcuts,
    About,
}

struct DemoTab {
    id: u64,
    title: String,
    modified: bool,
}

struct GalleryApp {
    color_theme: ColorTheme,
    theme: ThemeColors,
    theme_applied: bool,
    atlas: CoreIconAtlas,
    seg_a: usize,
    seg_b: usize,
    slider_val: i32,
    tabs: Vec<DemoTab>,
    next_tab_id: u64,
    active_tab_id: u64,
    active_modal: Option<ActiveModal>,
    toast: ToastState,
    recent: Vec<PathBuf>,
    last_canvas_rect: egui::Rect,
    demo_toggle: bool,
    auto_check_updates: bool,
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
            tabs: vec![
                DemoTab {
                    id: 1,
                    title: "gallery.wooly".to_owned(),
                    modified: true,
                },
                DemoTab {
                    id: 2,
                    title: "Untitled".to_owned(),
                    modified: false,
                },
            ],
            next_tab_id: 3,
            active_tab_id: 1,
            active_modal: None,
            toast: ToastState::new(),
            recent: vec![
                PathBuf::from("/home/user/art/concept.ora"),
                PathBuf::from("/home/user/backup/concept.ora"),
                PathBuf::from("/home/user/notes/spec.wdoc"),
            ],
            last_canvas_rect: egui::Rect::NOTHING,
            demo_toggle: true,
            auto_check_updates: true,
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast.show(msg);
    }

    fn sync_theme(&mut self, ctx: &egui::Context) {
        let next = resolve_theme(ctx, self.color_theme);
        if !self.theme_applied || next.dark != self.theme.dark {
            self.theme = next;
            apply_theme(ctx, &self.theme);
            self.theme_applied = true;
        }
    }

    fn handle_tab_actions(&mut self, ctx: &egui::Context, actions: Vec<TabStripAction<u64>>) {
        for action in actions {
            match action {
                TabStripAction::Select(id) => {
                    self.active_tab_id = id;
                }
                TabStripAction::Close(id) => {
                    if let Some(pos) = self.tabs.iter().position(|t| t.id == id) {
                        let name = self.tabs[pos].title.clone();
                        if self.tabs.len() > 1 {
                            self.tabs.remove(pos);
                            if self.active_tab_id == id {
                                let next_pos = pos.min(self.tabs.len() - 1);
                                self.active_tab_id = self.tabs[next_pos].id;
                            }
                        }
                        self.show_toast(format!("Close clicked on {name}"));
                    }
                }
                TabStripAction::CloseOthers(id) => {
                    self.tabs.retain(|t| t.id == id);
                    self.active_tab_id = id;
                    self.show_toast("Closed other tabs");
                }
                TabStripAction::CloseTabsToRight(id) => {
                    if let Some(pos) = self.tabs.iter().position(|t| t.id == id) {
                        self.tabs.truncate(pos + 1);
                        if !self.tabs.iter().any(|t| t.id == self.active_tab_id) {
                            self.active_tab_id = id;
                        }
                        self.show_toast("Closed tabs to the right");
                    }
                }
                TabStripAction::Duplicate(id) => {
                    if let Some(src) = self.tabs.iter().find(|t| t.id == id) {
                        let new_id = self.next_tab_id;
                        self.next_tab_id += 1;
                        let title = format!("{} (copy)", src.title);
                        self.tabs.push(DemoTab {
                            id: new_id,
                            title,
                            modified: src.modified,
                        });
                        self.active_tab_id = new_id;
                    }
                }
                TabStripAction::Reorder { from, to } => {
                    if let (Some(from_idx), Some(to_idx)) = (
                        self.tabs.iter().position(|t| t.id == from),
                        self.tabs.iter().position(|t| t.id == to),
                    ) {
                        let moved = self.tabs.remove(from_idx);
                        self.tabs.insert(to_idx, moved);
                    }
                }
                TabStripAction::NewTab => {
                    let id = self.next_tab_id;
                    self.next_tab_id += 1;
                    self.tabs.push(DemoTab {
                        id,
                        title: format!("Untitled {id}"),
                        modified: false,
                    });
                    self.active_tab_id = id;
                    self.show_toast("New tab");
                }
                TabStripAction::Quit => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                _ => {}
            }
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

        let mut tab_actions = Vec::new();
        let mut menu_toast: Option<String> = None;
        let mut clear_recent = false;
        let mut next_theme: Option<ColorTheme> = None;
        let mut quit_requested = false;

        egui::Panel::top("gallery_top_bar")
            .exact_size(TOP_BAR_HEIGHT)
            .frame(panel_frame(&theme, egui::Margin::symmetric(8, 5)))
            .show(ui, |ui| {
                let entries: Vec<TabStripEntry<'_, u64>> = self
                    .tabs
                    .iter()
                    .map(|t| TabStripEntry {
                        id: t.id,
                        title: &t.title,
                        active: t.id == self.active_tab_id,
                        modified: t.modified,
                    })
                    .collect();
                let recent = &self.recent;
                let color_theme = self.color_theme;
                let tabs_ref = &self.tabs;
                show_tab_strip(
                    ui,
                    &mut self.atlas,
                    TabStripIcons::CORE,
                    &theme,
                    &entries,
                    |id| {
                        tabs_ref
                            .iter()
                            .find(|t| t.id == id)
                            .map(|t| t.title.clone())
                            .unwrap_or_default()
                    },
                    |ui| {
                        ui.menu_button("File", |ui| {
                            if menu_item(ui, "New", "Ctrl+N") {
                                menu_toast = Some("File → New".to_owned());
                            }
                            if let Some(act) = recent_files_menu(ui, recent) {
                                match act {
                                    RecentFilesAction::Open(p) => {
                                        menu_toast = Some(format!("Open {}", p.display()));
                                    }
                                    RecentFilesAction::ClearRecent => clear_recent = true,
                                }
                            }
                            ui.separator();
                            if menu_item(ui, "Quit", "Ctrl+Q") {
                                quit_requested = true;
                            }
                        });
                        ui.menu_button("Settings", |ui| {
                            if let Some(picked) = appearance_menu(ui, color_theme) {
                                next_theme = Some(picked);
                            }
                        });
                    },
                    &mut tab_actions,
                );
            });

        if let Some(msg) = menu_toast {
            self.show_toast(msg);
        }
        if clear_recent {
            self.recent.clear();
        }
        if let Some(picked) = next_theme {
            self.color_theme = picked;
            self.theme_applied = false;
        }
        if quit_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.handle_tab_actions(&ctx, tab_actions);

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
                                    egui::RichText::new("Wooly Suite — UI Gallery")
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
                                        if action_button(ui, &theme, "Primary", ButtonKind::Primary) {
                                            self.show_toast("Primary button clicked");
                                        }
                                        if action_button(
                                            ui,
                                            &theme,
                                            "Secondary",
                                            ButtonKind::Secondary,
                                        ) {
                                            self.show_toast("Secondary button clicked");
                                        }
                                        if action_button(ui, &theme, "Danger", ButtonKind::Danger) {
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
                                        for (i, icon) in CoreIcon::ALL.iter().copied().enumerate() {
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
                                        slider(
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
                                            ("Update Manual", ActiveModal::UpdateManual),
                                            ("Update Up-to-date", ActiveModal::UpdateUpToDate),
                                            (
                                                "Update Checking",
                                                ActiveModal::UpdateChecking(Instant::now()),
                                            ),
                                            ("Settings", ActiveModal::Settings),
                                            ("Shortcuts", ActiveModal::Shortcuts),
                                            ("About", ActiveModal::About),
                                        ] {
                                            if action_button(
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
                    if let Some(act) =
                        show_crash_recovery_modal(&ctx, &theme, "Wooly Gallery", &items)
                    {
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
                ActiveModal::UpdateManual => {
                    let view = UpdateDialogView::ManualAvailable(UpdateDialogSummary {
                        version: "2.5.0",
                        tag_name: "v2.5.0",
                        release_page_url: "https://github.com/Ldcracknell/wooly-suite/releases",
                    });
                    if let Some(act) = show_update_dialog_modal(&ctx, &theme, view) {
                        self.show_toast(format!("ManualUpdate → {act:?}"));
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
                ActiveModal::UpdateChecking(started_at) => {
                    const DEMO_CHECK_DURATION: Duration = Duration::from_millis(1200);
                    let elapsed = started_at.elapsed();
                    if elapsed >= DEMO_CHECK_DURATION {
                        self.active_modal = Some(ActiveModal::UpdateAvailable);
                        self.show_toast("Simulated update check complete — showing Update Available");
                    } else {
                        let _ = show_update_dialog_modal(&ctx, &theme, UpdateDialogView::Checking);
                        ctx.request_repaint_after(DEMO_CHECK_DURATION.saturating_sub(elapsed));
                    }
                }
                ActiveModal::Settings => {
                    let mut demo = self.demo_toggle;
                    let out = show_settings_modal(
                        &ctx,
                        &theme,
                        self.color_theme,
                        self.auto_check_updates,
                        |ui, theme| {
                            settings_section_heading(ui, theme, "GENERAL");
                            settings_toggle_row(
                                ui,
                                theme,
                                &mut demo,
                                "Hardware acceleration",
                                Some("Use GPU compositing when available"),
                            );
                        },
                    );
                    self.demo_toggle = demo;
                    if let Some(t) = out.theme {
                        self.color_theme = t;
                        self.theme_applied = false;
                    }
                    if let Some(auto) = out.check_updates_on_launch {
                        self.auto_check_updates = auto;
                    }
                    if out.check_for_updates {
                        self.active_modal = Some(ActiveModal::UpdateChecking(Instant::now()));
                    } else if out.closed {
                        self.active_modal = None;
                    }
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
                        tagline: "Wooly UI component & dialog reference.",
                        description: "Preview every shared wooly-ui widget, color token, and standard modal dialog.",
                        details: &[("Engine", "Rust · egui · wgpu"), ("Suite", "wooly-suite")],
                    };
                    if show_about_modal(&ctx, &theme, &info) {
                        self.active_modal = None;
                    }
                }
            }
        }

        self.toast.show_ui(&ctx, &theme, self.last_canvas_rect);
        paint_csd_border(&ctx, &theme, content_rect, maximized);
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: default_viewport_builder(
            "Wooly Suite — UI Gallery",
            "dev.woolymelon.WoolyGallery",
            None,
        ),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "Wooly Suite — UI Gallery",
        options,
        Box::new(|cc| Ok(Box::new(GalleryApp::new(cc)))),
    )
}
