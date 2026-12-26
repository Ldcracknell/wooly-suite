//! Darkline modal window shell, layout primitives, and standard Wooly suite dialogs.
//!
//! Every Wooly app shares these modal primitives and standard dialogs so flows like
//! "Unsaved changes", "Crash recovery", "Replace existing file?", "Alert", "Updates",
//! and "Shortcuts" have identical copy, button roles, button order, focus isolation,
//! and keyboard behavior across the entire suite.

use crate::theme::ThemeColors;
use crate::widgets::{darkline_button, ButtonKind};
use egui::{Align2, Color32, CornerRadius, Frame, Id, Key, LayerId, Order, Pos2, Sense, Stroke, Ui, Vec2};
use std::path::Path;

/// Canonical Darkline modal widths (source of truth: `wooly-paint`).
pub const WIDTH_ALERT: f32 = 320.0;
pub const WIDTH_CONFIRM_DELETE: f32 = 320.0;
pub const WIDTH_UPDATE: f32 = 320.0;
pub const WIDTH_CRASH_RECOVERY: f32 = 360.0;
pub const WIDTH_ABOUT: f32 = 360.0;
pub const WIDTH_UNSAVED_CHANGES: f32 = 370.0;
pub const WIDTH_OVERWRITE_CONFIRM: f32 = 390.0;
pub const WIDTH_SHORTCUTS: f32 = 440.0;

/// Presentation mode for [`show_modal_window`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ModalMode {
    /// Standard dimmed scrim, centered immovable window, and `set_modal_layer` focus isolation.
    Blocking,
    /// Non-blocking movable floating tool/filter window (no scrim, no `set_modal_layer`).
    Floating { default_pos: Pos2 },
}

/// Configuration for rendering a Darkline modal via [`show_modal_window`].
#[derive(Clone, Copy, Debug)]
pub struct ModalConfig<'a> {
    /// Stable dialog title / window ID seed (e.g. `"Unsaved changes"`).
    pub id: &'a str,
    /// Exact logical inner width (e.g. [`WIDTH_UNSAVED_CHANGES`]).
    pub width: f32,
    /// Blocking modal vs movable floating dialog.
    pub mode: ModalMode,
    /// When `true`, `Escape` is NOT consumed to dismiss the modal (e.g. `CrashRecovery`,
    /// `Update(Checking | Downloading)`, or while capturing a keybind).
    pub blocks_escape: bool,
    /// When `true`, tracks the opening frame so [`enter_pressed`] ignores Enter held on open.
    pub track_just_opened: bool,
}

impl<'a> ModalConfig<'a> {
    /// Standard blocking, centered Darkline modal with Escape dismissal and `just_opened` tracking.
    pub const fn blocking(id: &'a str, width: f32) -> Self {
        Self {
            id,
            width,
            mode: ModalMode::Blocking,
            blocks_escape: false,
            track_just_opened: true,
        }
    }

    pub const fn blocks_escape(mut self, blocks: bool) -> Self {
        self.blocks_escape = blocks;
        self
    }

    pub const fn track_just_opened(mut self, track: bool) -> Self {
        self.track_just_opened = track;
        self
    }

    pub const fn floating(id: &'a str, width: f32, default_pos: Pos2) -> Self {
        Self {
            id,
            width,
            mode: ModalMode::Floating { default_pos },
            blocks_escape: false,
            track_just_opened: true,
        }
    }
}

/// Result returned from [`show_modal_window`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModalWindowResult<T> {
    /// User pressed `Escape` (and `config.blocks_escape` was `false`).
    Escaped,
    /// Modal rendered its body and returned `T`.
    Body(T),
}

/// Paint the full-viewport Darkline blocking modal scrim (`alpha = 140`, `Order::Middle`).
pub fn paint_scrim(ctx: &egui::Context) {
    let rect = ctx.viewport_rect();
    egui::Area::new(Id::unique("wooly_modal_scrim"))
        .order(Order::Middle)
        .fixed_pos(rect.min)
        .interactable(true)
        .show(ctx, |ui| {
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_black_alpha(140));
            ui.allocate_rect(rect, Sense::CLICK);
        });
}

/// Standard Darkline modal window frame (`bg_surface`, `1px border_strong`, `10px` radius, `16px` margin).
pub fn modal_frame(theme: &ThemeColors) -> Frame {
    Frame::new()
        .fill(theme.bg_surface)
        .stroke(Stroke::new(1.0, theme.border_strong))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(16))
}

/// Render a Darkline modal shell with scrim, `set_modal_layer` focus isolation, Escape consumption,
/// `just_opened` frame guard, and canonical Darkline framing.
pub fn show_modal_window<T>(
    ctx: &egui::Context,
    theme: &ThemeColors,
    config: ModalConfig<'_>,
    body: impl FnOnce(&mut Ui, bool) -> T,
) -> ModalWindowResult<T> {
    if matches!(config.mode, ModalMode::Blocking) {
        paint_scrim(ctx);
    }

    if !config.blocks_escape && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
    {
        return ModalWindowResult::Escaped;
    }

    let just_opened = if config.track_just_opened {
        let open_key = Id::unique("wooly_modal_open_state");
        let frame = ctx.cumulative_frame_nr();
        let modal_id_hash = Id::unique(("wooly_modal_open_id", config.id));
        ctx.data_mut(|d| {
            let state = d
                .get_temp_mut_or_insert_with::<(Id, u64)>(open_key, || (Id::NULL, 0));
            let just = state.0 != modal_id_hash || state.1 + 1 < frame;
            *state = (modal_id_hash, frame);
            just
        })
    } else {
        false
    };

    let window_id = Id::unique(("wooly_modal_dialog", config.id));
    let mut window = egui::Window::new(config.id)
        .id(window_id)
        .title_bar(false)
        .collapsible(false)
        .auto_sized()
        .order(Order::Foreground)
        .frame(modal_frame(theme));

    window = match config.mode {
        ModalMode::Floating { default_pos } => window.movable(true).default_pos(default_pos),
        ModalMode::Blocking => {
            ctx.memory_mut(|m| {
                m.set_modal_layer(LayerId::new(Order::Foreground, window_id));
            });
            window
                .movable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        }
    };

    let mut result = None;
    window.show(ctx, |ui| {
        ui.set_min_width(config.width);
        ui.set_max_width(config.width);
        result = Some(body(ui, just_opened));
    });

    match result {
        Some(value) => ModalWindowResult::Body(value),
        None => ModalWindowResult::Escaped,
    }
}

/// Primary Darkline modal heading (`16pt`, `text_primary`, strong, followed by `8px` space).
pub fn heading(ui: &mut Ui, theme: &ThemeColors, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(16.0)
            .color(theme.text_primary)
            .strong(),
    );
    ui.add_space(8.0);
}

/// Standard modal body paragraph (`13pt`, `text_secondary`).
pub fn body_label(ui: &mut Ui, theme: &ThemeColors, text: impl Into<String>) {
    ui.label(egui::RichText::new(text.into()).color(theme.text_secondary));
}

/// Secondary / metadata modal text (`12pt`, `text_muted`).
pub fn muted_label(ui: &mut Ui, theme: &ThemeColors, text: impl Into<String>) {
    ui.label(
        egui::RichText::new(text.into())
            .size(12.0)
            .color(theme.text_muted),
    );
}

/// Validation / error text (`12pt`, `danger`).
pub fn error_label(ui: &mut Ui, theme: &ThemeColors, text: &str) {
    ui.label(egui::RichText::new(text).color(theme.danger).size(12.0));
}

/// Returns `true` when `Enter` was pressed, the modal was not just opened this frame, and no
/// widget (such as a `TextEdit` or button) currently holds keyboard focus.
pub fn enter_pressed(ctx: &egui::Context, just_opened: bool) -> bool {
    if just_opened || ctx.memory(|m| m.focused()).is_some() {
        return false;
    }
    ctx.input(|i| i.key_pressed(Key::Enter))
}

/// Right-aligned modal footer button row (first button added appears rightmost).
pub fn right_aligned_row(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add_contents);
    });
}

/// Standard two-button confirmation footer (`[Cancel (Secondary)]  [confirm_label (kind)]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmAction {
    Confirm,
    Cancel,
}

/// Render a standard Darkline `[Cancel] [Confirm]` right-aligned footer row.
///
/// Pass `allow_enter = true` only when Enter confirmation is safe (not on unguarded destructive
/// deletes unless explicitly intended).
pub fn confirm_cancel_row(
    ui: &mut Ui,
    ctx: &egui::Context,
    theme: &ThemeColors,
    just_opened: bool,
    confirm_label: &str,
    kind: ButtonKind,
    allow_enter: bool,
) -> Option<ConfirmAction> {
    let mut action = None;
    let enter = allow_enter && enter_pressed(ctx, just_opened);
    right_aligned_row(ui, |ui| {
        if darkline_button(ui, theme, confirm_label, kind) || enter {
            action = Some(ConfirmAction::Confirm);
        }
        if action.is_none() && darkline_button(ui, theme, "Cancel", ButtonKind::Secondary) {
            action = Some(ConfirmAction::Cancel);
        }
    });
    action
}

// ---------------------------------------------------------------------------
// Standard Suite Dialogs
// ---------------------------------------------------------------------------

/// Input for [`show_unsaved_changes_body`] / [`show_unsaved_changes_modal`].
#[derive(Clone, Copy, Debug)]
pub struct UnsavedChangesPrompt<'a> {
    /// Document display name (base filename or `"Untitled"`).
    pub doc_name: &'a str,
    /// Total dirty documents remaining in the close/quit queue (including this one; `>= 1`).
    pub remaining_count: usize,
    /// Whether the close operation will quit the application after the queue drains.
    pub quit_after: bool,
}

/// User action from the standard Wooly "Unsaved changes" dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnsavedChangesAction {
    Save,
    DontSave,
    Cancel,
}

/// Body for the canonical Wooly "Unsaved changes" dialog (`width = WIDTH_UNSAVED_CHANGES = 370`).
///
/// Button order (left-to-right): `[Cancel (Secondary)] [Don't Save (Danger)] [Save (Primary)]`.
pub fn show_unsaved_changes_body(
    ui: &mut Ui,
    theme: &ThemeColors,
    prompt: &UnsavedChangesPrompt<'_>,
) -> Option<UnsavedChangesAction> {
    heading(ui, theme, "Unsaved changes");
    let name = prompt.doc_name;
    let message = if prompt.remaining_count > 1 {
        format!(
            "Save changes to \"{name}\" before closing? ({} documents remaining)",
            prompt.remaining_count
        )
    } else if prompt.quit_after {
        format!("Save changes to \"{name}\" before quitting?")
    } else {
        format!("Save changes to \"{name}\" before closing?")
    };
    body_label(ui, theme, message);
    ui.add_space(12.0);
    let mut action = None;
    right_aligned_row(ui, |ui| {
        if darkline_button(ui, theme, "Save", ButtonKind::Primary) {
            action = Some(UnsavedChangesAction::Save);
        }
        if action.is_none() && darkline_button(ui, theme, "Don't Save", ButtonKind::Danger) {
            action = Some(UnsavedChangesAction::DontSave);
        }
        if action.is_none() && darkline_button(ui, theme, "Cancel", ButtonKind::Secondary) {
            action = Some(UnsavedChangesAction::Cancel);
        }
    });
    action
}

/// Standalone modal wrapper around [`show_unsaved_changes_body`].
pub fn show_unsaved_changes_modal(
    ctx: &egui::Context,
    theme: &ThemeColors,
    prompt: &UnsavedChangesPrompt<'_>,
) -> Option<UnsavedChangesAction> {
    match show_modal_window(
        ctx,
        theme,
        ModalConfig::blocking("Unsaved changes", WIDTH_UNSAVED_CHANGES).track_just_opened(false),
        |ui, _| show_unsaved_changes_body(ui, theme, prompt),
    ) {
        ModalWindowResult::Escaped => Some(UnsavedChangesAction::Cancel),
        ModalWindowResult::Body(action) => action,
    }
}

/// Body for the canonical Wooly alert dialog (`width = WIDTH_ALERT = 320`).
/// Returns `true` when dismissed via `OK` or `Enter`.
pub fn show_alert_body(
    ui: &mut Ui,
    ctx: &egui::Context,
    theme: &ThemeColors,
    title: &str,
    message: &str,
    just_opened: bool,
) -> bool {
    heading(ui, theme, title);
    body_label(ui, theme, message);
    ui.add_space(12.0);
    let mut closed = false;
    right_aligned_row(ui, |ui| {
        if darkline_button(ui, theme, "OK", ButtonKind::Primary) || enter_pressed(ctx, just_opened)
        {
            closed = true;
        }
    });
    closed
}

/// Standalone modal wrapper around [`show_alert_body`].
pub fn show_alert_modal(
    ctx: &egui::Context,
    theme: &ThemeColors,
    title: &str,
    message: &str,
) -> bool {
    match show_modal_window(
        ctx,
        theme,
        ModalConfig::blocking("Alert", WIDTH_ALERT),
        |ui, just_opened| show_alert_body(ui, ctx, theme, title, message, just_opened),
    ) {
        ModalWindowResult::Escaped => true,
        ModalWindowResult::Body(closed) => closed,
    }
}

/// Body for the canonical Wooly "Replace existing file?" dialog (`width = WIDTH_OVERWRITE_CONFIRM = 390`).
pub fn show_overwrite_confirm_body(
    ui: &mut Ui,
    ctx: &egui::Context,
    theme: &ThemeColors,
    path: &Path,
    just_opened: bool,
) -> Option<ConfirmAction> {
    heading(ui, theme, "Replace existing file?");
    body_label(
        ui,
        theme,
        "A file with that name already exists. Replacing it will overwrite its contents.",
    );
    ui.add_space(4.0);
    muted_label(ui, theme, path.display().to_string());
    ui.add_space(12.0);
    confirm_cancel_row(
        ui,
        ctx,
        theme,
        just_opened,
        "Replace",
        ButtonKind::Danger,
        true,
    )
}

/// Standalone modal wrapper around [`show_overwrite_confirm_body`].
pub fn show_overwrite_confirm_modal(
    ctx: &egui::Context,
    theme: &ThemeColors,
    path: &Path,
) -> Option<ConfirmAction> {
    match show_modal_window(
        ctx,
        theme,
        ModalConfig::blocking("Replace file", WIDTH_OVERWRITE_CONFIRM),
        |ui, just_opened| show_overwrite_confirm_body(ui, ctx, theme, path, just_opened),
    ) {
        ModalWindowResult::Escaped => Some(ConfirmAction::Cancel),
        ModalWindowResult::Body(action) => action,
    }
}

/// Body for a destructive delete confirmation dialog (`width = WIDTH_CONFIRM_DELETE = 320`).
/// Enter does NOT auto-confirm destructive deletes.
pub fn show_confirm_delete_body(
    ui: &mut Ui,
    theme: &ThemeColors,
    title: &str,
    message: impl Into<String>,
    confirm_label: &str,
) -> Option<ConfirmAction> {
    heading(ui, theme, title);
    body_label(ui, theme, message);
    ui.add_space(12.0);
    let mut action = None;
    right_aligned_row(ui, |ui| {
        if darkline_button(ui, theme, confirm_label, ButtonKind::Danger) {
            action = Some(ConfirmAction::Confirm);
        }
        if action.is_none() && darkline_button(ui, theme, "Cancel", ButtonKind::Secondary) {
            action = Some(ConfirmAction::Cancel);
        }
    });
    action
}

/// Standalone modal wrapper around [`show_confirm_delete_body`].
pub fn show_confirm_delete_modal(
    ctx: &egui::Context,
    theme: &ThemeColors,
    title: &str,
    message: impl Into<String>,
    confirm_label: &str,
) -> Option<ConfirmAction> {
    match show_modal_window(
        ctx,
        theme,
        ModalConfig::blocking(title, WIDTH_CONFIRM_DELETE).track_just_opened(false),
        |ui, _| show_confirm_delete_body(ui, theme, title, message, confirm_label),
    ) {
        ModalWindowResult::Escaped => Some(ConfirmAction::Cancel),
        ModalWindowResult::Body(action) => action,
    }
}

/// One recoverable document entry displayed in [`show_crash_recovery_body`].
#[derive(Clone, Copy, Debug)]
pub struct CrashRecoveryItem<'a> {
    pub title: &'a str,
    pub path: Option<&'a Path>,
}

/// User action from the standard Wooly "Crash recovery" dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrashRecoveryAction {
    RecoverTabs,
    DiscardAll,
}

/// Body for the canonical Wooly "Crash recovery" dialog (`width = WIDTH_CRASH_RECOVERY = 360`).
///
/// Must be rendered with `blocks_escape = true` so users cannot accidentally dismiss recovery
/// without explicitly choosing **Recover Tabs** or **Discard All**.
pub fn show_crash_recovery_body(
    ui: &mut Ui,
    theme: &ThemeColors,
    app_name: &str,
    entries: &[CrashRecoveryItem<'_>],
) -> Option<CrashRecoveryAction> {
    heading(ui, theme, "Crash recovery");
    body_label(
        ui,
        theme,
        format!("{app_name} found unsaved work from a previous session."),
    );
    ui.add_space(8.0);
    Frame::new()
        .fill(theme.bg_elevated)
        .stroke(Stroke::new(1.0, theme.border_subtle))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical()
                .id_salt("wooly_crash_recovery_list")
                .max_height(220.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if entries.is_empty() {
                        muted_label(ui, theme, "No recoverable tabs.");
                    }
                    for item in entries {
                        let title = if item.title.trim().is_empty() {
                            "Untitled"
                        } else {
                            item.title
                        };
                        ui.label(egui::RichText::new(title).color(theme.text_primary));
                        if let Some(path) = item.path {
                            muted_label(ui, theme, path.display().to_string());
                        }
                        ui.add_space(6.0);
                    }
                });
        });
    ui.add_space(12.0);
    let mut action = None;
    right_aligned_row(ui, |ui| {
        if darkline_button(ui, theme, "Recover Tabs", ButtonKind::Primary) {
            action = Some(CrashRecoveryAction::RecoverTabs);
        }
        if action.is_none() && darkline_button(ui, theme, "Discard All", ButtonKind::Danger) {
            action = Some(CrashRecoveryAction::DiscardAll);
        }
    });
    action
}

/// Standalone modal wrapper around [`show_crash_recovery_body`] (Escape is blocked).
pub fn show_crash_recovery_modal(
    ctx: &egui::Context,
    theme: &ThemeColors,
    app_name: &str,
    entries: &[CrashRecoveryItem<'_>],
) -> Option<CrashRecoveryAction> {
    match show_modal_window(
        ctx,
        theme,
        ModalConfig::blocking("Crash recovery", WIDTH_CRASH_RECOVERY)
            .blocks_escape(true)
            .track_just_opened(false),
        |ui, _| show_crash_recovery_body(ui, theme, app_name, entries),
    ) {
        ModalWindowResult::Escaped => None,
        ModalWindowResult::Body(action) => action,
    }
}

/// Release metadata rendered by [`show_update_dialog_body`].
#[derive(Clone, Copy, Debug)]
pub struct UpdateDialogSummary<'a> {
    pub version: &'a str,
    pub tag_name: &'a str,
    pub release_page_url: &'a str,
}

/// View model for the canonical Wooly "Updates" dialog (`width = WIDTH_UPDATE = 320`).
#[derive(Clone, Copy, Debug)]
pub enum UpdateDialogView<'a> {
    Checking,
    UpToDate { current_version: &'a str },
    Available(UpdateDialogSummary<'a>),
    Downloading { version: &'a str },
    Error(&'a str),
}

impl UpdateDialogView<'_> {
    /// Returns `true` during active network operations where Escape should be blocked.
    pub fn blocks_escape(&self) -> bool {
        matches!(self, Self::Checking | Self::Downloading { .. })
    }
}

/// User action from [`show_update_dialog_body`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateDialogAction {
    DownloadAndInstall,
    ViewRelease,
    Close,
}

/// Body for the canonical Wooly "Updates" dialog (`width = WIDTH_UPDATE = 320`).
pub fn show_update_dialog_body(
    ui: &mut Ui,
    theme: &ThemeColors,
    view: UpdateDialogView<'_>,
) -> Option<UpdateDialogAction> {
    heading(ui, theme, "Updates");
    let mut action = None;
    match view {
        UpdateDialogView::Checking => {
            ui.horizontal(|ui| {
                ui.spinner();
                body_label(ui, theme, "Checking for updates…");
            });
        }
        UpdateDialogView::UpToDate { current_version } => {
            body_label(
                ui,
                theme,
                format!("You are on the latest version (v{current_version})"),
            );
            ui.add_space(12.0);
            right_aligned_row(ui, |ui| {
                if darkline_button(ui, theme, "Close", ButtonKind::Primary) {
                    action = Some(UpdateDialogAction::Close);
                }
            });
        }
        UpdateDialogView::Available(info) => {
            body_label(ui, theme, format!("Version {} is available.", info.version));
            ui.add_space(4.0);
            muted_label(
                ui,
                theme,
                format!(
                    "Release {} — download and install to update.",
                    info.tag_name
                ),
            );
            muted_label(ui, theme, "Downloads are verified with SHA-256.");
            ui.add_space(12.0);
            right_aligned_row(ui, |ui| {
                if darkline_button(ui, theme, "Download & Install", ButtonKind::Primary) {
                    action = Some(UpdateDialogAction::DownloadAndInstall);
                }
                if action.is_none()
                    && darkline_button(ui, theme, "View Release", ButtonKind::Secondary)
                {
                    action = Some(UpdateDialogAction::ViewRelease);
                }
                if action.is_none() && darkline_button(ui, theme, "Later", ButtonKind::Secondary) {
                    action = Some(UpdateDialogAction::Close);
                }
            });
        }
        UpdateDialogView::Downloading { version } => {
            ui.horizontal(|ui| {
                ui.spinner();
                body_label(ui, theme, format!("Downloading version {version}…"));
            });
        }
        UpdateDialogView::Error(message) => {
            error_label(ui, theme, message);
            ui.add_space(12.0);
            right_aligned_row(ui, |ui| {
                if darkline_button(ui, theme, "Close", ButtonKind::Primary) {
                    action = Some(UpdateDialogAction::Close);
                }
            });
        }
    }
    action
}

/// Standalone modal wrapper around [`show_update_dialog_body`].
pub fn show_update_dialog_modal(
    ctx: &egui::Context,
    theme: &ThemeColors,
    view: UpdateDialogView<'_>,
) -> Option<UpdateDialogAction> {
    match show_modal_window(
        ctx,
        theme,
        ModalConfig::blocking("Updates", WIDTH_UPDATE)
            .blocks_escape(view.blocks_escape())
            .track_just_opened(false),
        |ui, _| show_update_dialog_body(ui, theme, view),
    ) {
        ModalWindowResult::Escaped => Some(UpdateDialogAction::Close),
        ModalWindowResult::Body(action) => action,
    }
}

/// One group of keyboard shortcuts for [`show_shortcuts_reference_list`].
#[derive(Clone, Copy, Debug)]
pub struct ShortcutGroup<'a> {
    pub title: &'a str,
    pub items: &'a [(&'a str, &'a str)],
}

/// Render the canonical Darkline grouped shortcut table (`muted_label` section header,
/// `12pt text_primary` action name left, `11pt monospace text_secondary` key chord right).
pub fn show_shortcuts_reference_list(
    ui: &mut Ui,
    theme: &ThemeColors,
    groups: &[ShortcutGroup<'_>],
) {
    for (idx, group) in groups.iter().enumerate() {
        if idx > 0 {
            ui.add_space(8.0);
        }
        muted_label(ui, theme, group.title);
        ui.add_space(3.0);
        for &(action, keys) in group.items {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(action)
                        .size(12.0)
                        .color(theme.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(keys)
                            .size(11.0)
                            .monospace()
                            .color(theme.text_secondary),
                    );
                });
            });
        }
    }
}

/// Body for a standalone Keyboard Shortcuts reference dialog (`width = WIDTH_SHORTCUTS = 440`).
/// Returns `true` when closed.
pub fn show_shortcuts_dialog_body(
    ui: &mut Ui,
    ctx: &egui::Context,
    theme: &ThemeColors,
    title: &str,
    groups: &[ShortcutGroup<'_>],
    just_opened: bool,
) -> bool {
    heading(ui, theme, title);
    egui::ScrollArea::vertical()
        .id_salt("wooly_shortcuts_scroll")
        .max_height(350.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            show_shortcuts_reference_list(ui, theme, groups);
        });
    ui.add_space(12.0);
    let mut closed = false;
    right_aligned_row(ui, |ui| {
        if darkline_button(ui, theme, "Close", ButtonKind::Primary)
            || enter_pressed(ctx, just_opened)
        {
            closed = true;
        }
    });
    closed
}

/// Standalone modal wrapper around [`show_shortcuts_dialog_body`].
pub fn show_shortcuts_dialog_modal(
    ctx: &egui::Context,
    theme: &ThemeColors,
    title: &str,
    groups: &[ShortcutGroup<'_>],
) -> bool {
    match show_modal_window(
        ctx,
        theme,
        ModalConfig::blocking(title, WIDTH_SHORTCUTS),
        |ui, just_opened| show_shortcuts_dialog_body(ui, ctx, theme, title, groups, just_opened),
    ) {
        ModalWindowResult::Escaped => true,
        ModalWindowResult::Body(closed) => closed,
    }
}

/// Application metadata rendered by [`show_about_body`].
#[derive(Clone, Copy, Debug)]
pub struct AboutInfo<'a> {
    pub app_name: &'a str,
    pub version: &'a str,
    pub tagline: &'a str,
    pub description: &'a str,
    pub details: &'a [(&'a str, &'a str)],
}

/// Body for a Darkline "About" dialog (`width = WIDTH_ABOUT = 360`).
/// Returns `true` when closed.
pub fn show_about_body(
    ui: &mut Ui,
    ctx: &egui::Context,
    theme: &ThemeColors,
    info: &AboutInfo<'_>,
    just_opened: bool,
) -> bool {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(info.app_name)
                .size(16.0)
                .color(theme.text_primary)
                .strong(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(format!("v{}", info.version))
                    .size(12.0)
                    .monospace()
                    .color(theme.text_muted),
            );
        });
    });
    ui.add_space(4.0);
    body_label(ui, theme, info.tagline);
    if !info.description.is_empty() || !info.details.is_empty() {
        ui.add_space(8.0);
        Frame::new()
            .fill(theme.bg_elevated)
            .stroke(Stroke::new(1.0, theme.border_subtle))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if !info.description.is_empty() {
                    body_label(ui, theme, info.description);
                }
                if !info.description.is_empty() && !info.details.is_empty() {
                    ui.add_space(6.0);
                }
                for &(label, value) in info.details {
                    ui.horizontal(|ui| {
                        muted_label(ui, theme, label);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(value)
                                    .size(12.0)
                                    .monospace()
                                    .color(theme.text_primary),
                            );
                        });
                    });
                }
            });
    }
    ui.add_space(12.0);
    let mut closed = false;
    right_aligned_row(ui, |ui| {
        if darkline_button(ui, theme, "Close", ButtonKind::Primary)
            || enter_pressed(ctx, just_opened)
        {
            closed = true;
        }
    });
    closed
}

/// Standalone modal wrapper around [`show_about_body`].
pub fn show_about_modal(ctx: &egui::Context, theme: &ThemeColors, info: &AboutInfo<'_>) -> bool {
    match show_modal_window(
        ctx,
        theme,
        ModalConfig::blocking("About", WIDTH_ABOUT),
        |ui, just_opened| show_about_body(ui, ctx, theme, info, just_opened),
    ) {
        ModalWindowResult::Escaped => true,
        ModalWindowResult::Body(closed) => closed,
    }
}
