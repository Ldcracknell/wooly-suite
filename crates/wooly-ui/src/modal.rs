//! Wooly modal window shell, layout primitives, and standard suite dialogs.
//!
//! Every Wooly app shares these modal primitives and standard dialogs so flows like
//! "Unsaved changes", "Crash recovery", "Replace existing file?", "Alert", "Updates",
//! and "Shortcuts" have identical copy, button roles, button order, focus isolation,
//! and keyboard behavior across the entire suite.

use crate::theme::ThemeColors;
use crate::widgets::{
    action_button, action_button_response, hover_tooltip, section_label, segmented_control,
    ButtonKind,
};
use egui::{Align2, Color32, CornerRadius, Frame, Id, Key, LayerId, Order, Pos2, Sense, Stroke, Ui, Vec2};
use std::path::Path;
use wooly_settings::ColorTheme;

/// Canonical modal widths across the Wooly suite.
pub const WIDTH_ALERT: f32 = 320.0;
pub const WIDTH_CONFIRM_DELETE: f32 = 320.0;
pub const WIDTH_UPDATE: f32 = 380.0;
pub const WIDTH_CRASH_RECOVERY: f32 = 360.0;
pub const WIDTH_ABOUT: f32 = 360.0;
pub const WIDTH_UNSAVED_CHANGES: f32 = 370.0;
pub const WIDTH_OVERWRITE_CONFIRM: f32 = 390.0;
pub const WIDTH_SETTINGS: f32 = 420.0;
pub const WIDTH_SHORTCUTS: f32 = 440.0;

/// Presentation mode for [`show_modal_window`].
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum ModalMode {
    /// Standard dimmed scrim, centered immovable window, and `set_modal_layer` focus isolation.
    Blocking,
    /// Non-blocking movable floating tool/filter window (no scrim, no `set_modal_layer`).
    Floating { default_pos: Pos2 },
}

/// Configuration for rendering a modal via [`show_modal_window`].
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
    /// Standard blocking, centered modal with Escape dismissal and `just_opened` tracking.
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

#[derive(Clone, Copy, Debug, Default)]
struct ModalOpenTrack {
    opened_frame: u64,
    last_seen_frame: u64,
}

/// Clear stored open-frame tracking for modal `id` so re-opening the same modal on the
/// immediately following frame still sees `just_opened == true`.
pub fn reset_modal_open_state(ctx: &egui::Context, id: &str) {
    let open_key = Id::unique(("wooly_modal_open_state", id));
    ctx.data_mut(|d| d.remove_temp::<ModalOpenTrack>(open_key));
}

/// Paint the full-viewport blocking modal scrim (`alpha = 140`, `Order::Middle`).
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

/// Standard modal window frame (`bg_surface`, `1px border_strong`, `10px` radius, `16px` margin).
pub fn modal_frame(theme: &ThemeColors) -> Frame {
    Frame::new()
        .fill(theme.bg_surface)
        .stroke(Stroke::new(1.0, theme.border_strong))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(16))
}

/// Render a Wooly modal shell with scrim, `set_modal_layer` focus isolation, popup-safe
/// Escape consumption, multi-pass `just_opened` frame guard, responsive width clamping,
/// and canonical hairline framing.
///
/// **Important**: When `body` returns a closing outcome, callers using `show_modal_window`
/// directly should call [`reset_modal_open_state`] with `config.id` so a subsequent modal
/// with the same ID opened on the next frame gets a fresh `just_opened` guard.
pub fn show_modal_window<T>(
    ctx: &egui::Context,
    theme: &ThemeColors,
    config: ModalConfig<'_>,
    body: impl FnOnce(&mut Ui, bool) -> T,
) -> ModalWindowResult<T> {
    if matches!(config.mode, ModalMode::Blocking) {
        paint_scrim(ctx);
    }

    let popup_open_before = ctx.any_popup_open() || egui::Popup::is_any_open(ctx);

    let just_opened = if config.track_just_opened {
        let open_key = Id::unique(("wooly_modal_open_state", config.id));
        let frame = ctx.cumulative_frame_nr();
        ctx.data_mut(|d| {
            let track = d.get_temp_mut_or_insert_with(open_key, || ModalOpenTrack {
                opened_frame: frame,
                last_seen_frame: frame,
            });
            if track.last_seen_frame.saturating_add(1) < frame {
                track.opened_frame = frame;
            }
            track.last_seen_frame = frame;
            frame == track.opened_frame
        })
    } else {
        false
    };

    let content_w = ctx.content_rect().width();
    let effective_width = if content_w.is_finite() && content_w > 0.0 {
        config.width.min((content_w - 48.0).max(200.0))
    } else {
        config.width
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
        ui.set_min_width(effective_width);
        ui.set_max_width(effective_width);
        result = Some(body(ui, just_opened));
    });

    let popup_open_after = ctx.any_popup_open() || egui::Popup::is_any_open(ctx);
    if !config.blocks_escape
        && !popup_open_before
        && !popup_open_after
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
    {
        reset_modal_open_state(ctx, config.id);
        return ModalWindowResult::Escaped;
    }

    ModalWindowResult::Body(
        result.expect("non-collapsible modal window without an open flag always renders its body"),
    )
}

/// Primary modal heading (`16pt`, `text_primary`, strong, followed by `8px` space).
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

/// Render a standard `[Cancel] [Confirm]` right-aligned footer row.
///
/// Pass `allow_enter = true` only when Enter confirmation is safe (not on destructive
/// confirmations).
pub fn confirm_cancel_row(
    ui: &mut Ui,
    theme: &ThemeColors,
    just_opened: bool,
    confirm_label: &str,
    kind: ButtonKind,
    allow_enter: bool,
) -> Option<ConfirmAction> {
    let mut action = None;
    let enter = allow_enter && enter_pressed(ui.ctx(), just_opened);
    right_aligned_row(ui, |ui| {
        let confirm_clicked = action_button(ui, theme, confirm_label, kind);
        let cancel_clicked = action_button(ui, theme, "Cancel", ButtonKind::Secondary);
        if confirm_clicked || enter {
            action = Some(ConfirmAction::Confirm);
        } else if cancel_clicked {
            action = Some(ConfirmAction::Cancel);
        }
    });
    action
}

// ---------------------------------------------------------------------------
// Standard Suite Dialogs
// ---------------------------------------------------------------------------

/// Input for [`show_unsaved_changes_body`] / [`show_unsaved_changes_modal`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
        let save_clicked = action_button(ui, theme, "Save", ButtonKind::Primary);
        let dont_save_clicked = action_button(ui, theme, "Don't Save", ButtonKind::Danger);
        let cancel_clicked = action_button(ui, theme, "Cancel", ButtonKind::Secondary);
        if save_clicked {
            action = Some(UnsavedChangesAction::Save);
        } else if dont_save_clicked {
            action = Some(UnsavedChangesAction::DontSave);
        } else if cancel_clicked {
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
    theme: &ThemeColors,
    title: &str,
    message: &str,
    just_opened: bool,
) -> bool {
    heading(ui, theme, title);
    egui::ScrollArea::vertical()
        .id_salt("wooly_alert_message_scroll")
        .max_height(260.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            body_label(ui, theme, message);
        });
    ui.add_space(12.0);
    let mut closed = false;
    right_aligned_row(ui, |ui| {
        if action_button(ui, theme, "OK", ButtonKind::Primary)
            || enter_pressed(ui.ctx(), just_opened)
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
    let closed = match show_modal_window(
        ctx,
        theme,
        ModalConfig::blocking("Alert", WIDTH_ALERT),
        |ui, just_opened| show_alert_body(ui, theme, title, message, just_opened),
    ) {
        ModalWindowResult::Escaped => true,
        ModalWindowResult::Body(closed) => closed,
    };
    if closed {
        reset_modal_open_state(ctx, "Alert");
    }
    closed
}

/// Body for the canonical Wooly "Replace existing file?" dialog (`width = WIDTH_OVERWRITE_CONFIRM = 390`).
/// Enter does NOT auto-confirm destructive file replacement.
pub fn show_overwrite_confirm_body(
    ui: &mut Ui,
    theme: &ThemeColors,
    path: &Path,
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
    confirm_cancel_row(ui, theme, false, "Replace", ButtonKind::Danger, false)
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
        ModalConfig::blocking("Replace file", WIDTH_OVERWRITE_CONFIRM).track_just_opened(false),
        |ui, _| show_overwrite_confirm_body(ui, theme, path),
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
    confirm_cancel_row(ui, theme, false, confirm_label, ButtonKind::Danger, false)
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
                    for (idx, item) in entries.iter().enumerate() {
                        if idx > 0 {
                            ui.add_space(6.0);
                        }
                        let title = if item.title.trim().is_empty() {
                            "Untitled"
                        } else {
                            item.title
                        };
                        ui.label(egui::RichText::new(title).color(theme.text_primary));
                        if let Some(path) = item.path {
                            muted_label(ui, theme, path.display().to_string());
                        }
                    }
                });
        });
    ui.add_space(12.0);
    let mut action = None;
    right_aligned_row(ui, |ui| {
        let recover_clicked = action_button(ui, theme, "Recover Tabs", ButtonKind::Primary);
        let discard_clicked = action_button(ui, theme, "Discard All", ButtonKind::Danger);
        if recover_clicked {
            action = Some(CrashRecoveryAction::RecoverTabs);
        } else if discard_clicked {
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UpdateDialogSummary<'a> {
    pub version: &'a str,
    pub tag_name: &'a str,
    pub release_page_url: &'a str,
}

/// View model for the canonical Wooly "Updates" dialog (`width = WIDTH_UPDATE = 380`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum UpdateDialogView<'a> {
    Checking,
    UpToDate { current_version: &'a str },
    Available(UpdateDialogSummary<'a>),
    ManualAvailable(UpdateDialogSummary<'a>),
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

/// Body for the canonical Wooly "Updates" dialog (`width = WIDTH_UPDATE = 380`).
pub fn show_update_dialog_body(
    ui: &mut Ui,
    theme: &ThemeColors,
    view: UpdateDialogView<'_>,
    just_opened: bool,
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
                if action_button(ui, theme, "Close", ButtonKind::Primary)
                    || enter_pressed(ui.ctx(), just_opened)
                {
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
                let dl_clicked = action_button(ui, theme, "Download & Install", ButtonKind::Primary);
                let view_clicked = hover_tooltip(
                    action_button_response(ui, theme, "View Release", ButtonKind::Secondary),
                    info.release_page_url,
                )
                .clicked();
                let later_clicked = action_button(ui, theme, "Later", ButtonKind::Secondary);
                if dl_clicked {
                    action = Some(UpdateDialogAction::DownloadAndInstall);
                } else if view_clicked {
                    action = Some(UpdateDialogAction::ViewRelease);
                } else if later_clicked {
                    action = Some(UpdateDialogAction::Close);
                }
            });
        }
        UpdateDialogView::ManualAvailable(info) => {
            body_label(ui, theme, format!("Version {} is available.", info.version));
            ui.add_space(4.0);
            muted_label(
                ui,
                theme,
                "Automatic updates are not available on this platform — download the latest release manually.",
            );
            ui.add_space(12.0);
            right_aligned_row(ui, |ui| {
                let view_clicked = hover_tooltip(
                    action_button_response(ui, theme, "View Release", ButtonKind::Primary),
                    info.release_page_url,
                )
                .clicked();
                let later_clicked = action_button(ui, theme, "Later", ButtonKind::Secondary);
                if view_clicked {
                    action = Some(UpdateDialogAction::ViewRelease);
                } else if later_clicked {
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
            egui::ScrollArea::vertical()
                .id_salt("wooly_update_error_scroll")
                .max_height(260.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    error_label(ui, theme, message);
                });
            ui.add_space(12.0);
            right_aligned_row(ui, |ui| {
                if action_button(ui, theme, "Close", ButtonKind::Primary)
                    || enter_pressed(ui.ctx(), just_opened)
                {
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
    let action = match show_modal_window(
        ctx,
        theme,
        ModalConfig::blocking("Updates", WIDTH_UPDATE).blocks_escape(view.blocks_escape()),
        |ui, just_opened| show_update_dialog_body(ui, theme, view, just_opened),
    ) {
        ModalWindowResult::Escaped => Some(UpdateDialogAction::Close),
        ModalWindowResult::Body(action) => action,
    };
    if action == Some(UpdateDialogAction::Close) {
        reset_modal_open_state(ctx, "Updates");
    }
    action
}

/// One group of keyboard shortcuts for [`show_shortcuts_reference_list`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShortcutGroup<'a> {
    pub title: &'a str,
    pub items: &'a [(&'a str, &'a str)],
}

/// Render the canonical grouped shortcut table (`muted_label` section header,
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
        if action_button(ui, theme, "Close", ButtonKind::Primary)
            || enter_pressed(ui.ctx(), just_opened)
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
    let closed = match show_modal_window(
        ctx,
        theme,
        ModalConfig::blocking(title, WIDTH_SHORTCUTS),
        |ui, just_opened| show_shortcuts_dialog_body(ui, theme, title, groups, just_opened),
    ) {
        ModalWindowResult::Escaped => true,
        ModalWindowResult::Body(closed) => closed,
    };
    if closed {
        reset_modal_open_state(ctx, title);
    }
    closed
}

/// Application metadata rendered by [`show_about_body`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AboutInfo<'a> {
    pub app_name: &'a str,
    pub version: &'a str,
    pub tagline: &'a str,
    pub description: &'a str,
    pub details: &'a [(&'a str, &'a str)],
}

/// Body for a standard "About" dialog (`width = WIDTH_ABOUT = 360`).
/// Returns `true` when closed.
pub fn show_about_body(
    ui: &mut Ui,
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
        if action_button(ui, theme, "Close", ButtonKind::Primary)
            || enter_pressed(ui.ctx(), just_opened)
        {
            closed = true;
        }
    });
    closed
}

/// Standalone modal wrapper around [`show_about_body`].
pub fn show_about_modal(ctx: &egui::Context, theme: &ThemeColors, info: &AboutInfo<'_>) -> bool {
    let closed = match show_modal_window(
        ctx,
        theme,
        ModalConfig::blocking("About", WIDTH_ABOUT),
        |ui, just_opened| show_about_body(ui, theme, info, just_opened),
    ) {
        ModalWindowResult::Escaped => true,
        ModalWindowResult::Body(closed) => closed,
    };
    if closed {
        reset_modal_open_state(ctx, "About");
    }
    closed
}

// ---------------------------------------------------------------------------
// Standard Settings Modal
// ---------------------------------------------------------------------------

/// Outcome returned from [`show_settings_body`] / [`show_settings_modal`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SettingsModalOutcome {
    /// `true` when the user dismissed the modal (`Done`, `Escape`, or `Enter` when unfocused).
    pub closed: bool,
    /// `Some(theme)` when the user changed the Appearance theme.
    pub theme: Option<ColorTheme>,
    /// `Some(enabled)` when the user toggled `Check for updates on launch`.
    pub check_updates_on_launch: Option<bool>,
    /// `true` when the user clicked `Check for Updates…`.
    pub check_for_updates: bool,
}

/// Subtle uppercase section heading inside a Wooly Settings modal.
pub fn settings_section_heading(ui: &mut Ui, theme: &ThemeColors, label: &str) {
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        section_label(ui, theme, label);
    });
    ui.add_space(4.0);
}

/// Subtle horizontal hairline divider between sections inside a Wooly Settings modal.
pub fn settings_divider(ui: &mut Ui, theme: &ThemeColors) {
    ui.add_space(8.0);
    let width = ui.available_width().max(1.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().hline(
            rect.x_range(),
            rect.center().y,
            Stroke::new(1.0, theme.border_subtle),
        );
    }
    ui.add_space(8.0);
}

/// Standard `Appearance` row (`System | Dark | Light` segmented control) for a Settings modal.
/// Returns `Some(new_theme)` when the user picks a different option.
pub fn settings_appearance_row(
    ui: &mut Ui,
    theme: &ThemeColors,
    current: ColorTheme,
) -> Option<ColorTheme> {
    let mut picked = None;
    let mut idx = match current {
        ColorTheme::System => 0,
        ColorTheme::Dark => 1,
        ColorTheme::Light => 2,
    };
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("Appearance")
                .size(13.0)
                .color(theme.text_primary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(6.0);
            if segmented_control(ui, theme, &["System", "Dark", "Light"], &mut idx).changed() {
                picked = Some(match idx {
                    1 => ColorTheme::Dark,
                    2 => ColorTheme::Light,
                    _ => ColorTheme::System,
                });
            }
        });
    });
    picked
}

/// Full-width interactive toggle row with a flat monochrome Wooly pill switch on the right.
///
/// Clicking anywhere on the row (or activating it via keyboard) toggles `*checked` and
/// returns `true`.
pub fn settings_toggle_row(
    ui: &mut Ui,
    theme: &ThemeColors,
    checked: &mut bool,
    label: &str,
    hint: Option<&str>,
) -> bool {
    const SWITCH_W: f32 = 30.0;
    const SWITCH_H: f32 = 16.0;
    const PAD_X: f32 = 6.0;
    const PAD_Y: f32 = 5.0;
    const TEXT_SWITCH_GAP: f32 = 12.0;

    let enabled = ui.is_enabled();
    let row_w = ui.available_width().max(120.0);
    let text_w = (row_w - PAD_X * 2.0 - SWITCH_W - TEXT_SWITCH_GAP).max(40.0);

    let title_galley = ui.painter().layout(
        label.to_owned(),
        egui::FontId::proportional(13.0),
        if enabled {
            theme.text_primary
        } else {
            theme.text_muted
        },
        text_w,
    );
    let hint_galley = hint.map(|h| {
        ui.painter().layout(
            h.to_owned(),
            egui::FontId::proportional(11.0),
            if enabled {
                theme.text_secondary
            } else {
                theme.text_muted
            },
            text_w,
        )
    });
    let text_h = title_galley.size().y
        + hint_galley
            .as_ref()
            .map_or(0.0, |g| 2.0 + g.size().y);
    let row_h = (text_h + PAD_Y * 2.0).max(28.0);

    let (rect, response) = ui.allocate_exact_size(Vec2::new(row_w, row_h), Sense::click());
    let mut changed = false;
    if enabled && response.clicked() {
        *checked = !*checked;
        changed = true;
    }

    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *checked, label)
    });

    if ui.is_rect_visible(rect) {
        if enabled && (response.hovered() || response.is_pointer_button_down_on()) {
            let fill = if response.is_pointer_button_down_on() {
                theme.bg_active
            } else {
                theme.bg_hover
            };
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), fill);
        }
        if enabled && response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(1.5, theme.focus_ring),
                egui::StrokeKind::Inside,
            );
        }

        let text_top = rect.center().y - text_h * 0.5;
        let title_pos = egui::pos2(rect.left() + PAD_X, text_top);
        let title_h = title_galley.size().y;
        ui.painter().galley(title_pos, title_galley, theme.text_primary);
        if let Some(hg) = hint_galley {
            ui.painter().galley(
                egui::pos2(rect.left() + PAD_X, text_top + title_h + 2.0),
                hg,
                theme.text_secondary,
            );
        }

        let switch_rect = egui::Rect::from_center_size(
            egui::pos2(rect.right() - PAD_X - SWITCH_W * 0.5, rect.center().y),
            Vec2::new(SWITCH_W, SWITCH_H),
        );
        let track_radius = CornerRadius::same((SWITCH_H * 0.5) as u8);
        let (track_fill, track_stroke, thumb_color) = if !enabled {
            (theme.bg_elevated, Stroke::new(1.0, theme.border_subtle), theme.text_muted)
        } else if *checked {
            (theme.accent, Stroke::NONE, theme.bg_base)
        } else {
            (
                theme.bg_elevated,
                Stroke::new(1.0, theme.border_strong),
                theme.text_secondary,
            )
        };
        ui.painter().rect_filled(switch_rect, track_radius, track_fill);
        if track_stroke.width > 0.0 {
            ui.painter().rect_stroke(
                switch_rect,
                track_radius,
                track_stroke,
                egui::StrokeKind::Inside,
            );
        }
        let thumb_r = 5.0;
        let thumb_x = if *checked {
            switch_rect.right() - 3.0 - thumb_r
        } else {
            switch_rect.left() + 3.0 + thumb_r
        };
        ui.painter().circle_filled(
            egui::pos2(thumb_x, switch_rect.center().y),
            thumb_r,
            thumb_color,
        );
    }

    changed
}

/// Body for the canonical Wooly "Settings" dialog (`width = WIDTH_SETTINGS = 420`).
///
/// Renders:
/// 1. `"Settings"` heading
/// 2. `Appearance` segmented control (`System | Dark | Light`)
/// 3. Optional app-specific preference sections rendered by `app_sections`
/// 4. Standard `Updates` section (`Check for updates on launch` toggle + `Check for Updates…`)
/// 5. Right-aligned `"Done"` (`ButtonKind::Primary`, with `Enter` dismiss when `!just_opened`)
pub fn show_settings_body(
    ui: &mut Ui,
    theme: &ThemeColors,
    current_theme: ColorTheme,
    auto_check_updates: bool,
    just_opened: bool,
    app_sections: impl FnOnce(&mut Ui, &ThemeColors),
) -> SettingsModalOutcome {
    let mut outcome = SettingsModalOutcome::default();
    heading(ui, theme, "Settings");

    outcome.theme = settings_appearance_row(ui, theme, current_theme);
    settings_divider(ui, theme);

    app_sections(ui, theme);

    settings_divider(ui, theme);
    settings_section_heading(ui, theme, "UPDATES");
    let mut auto_check = auto_check_updates;
    if settings_toggle_row(
        ui,
        theme,
        &mut auto_check,
        "Check for updates on launch",
        None,
    ) {
        outcome.check_updates_on_launch = Some(auto_check);
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        muted_label(ui, theme, "Check GitHub for a newer release");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(6.0);
            if action_button(ui, theme, "Check for Updates…", ButtonKind::Secondary) {
                outcome.check_for_updates = true;
            }
        });
    });

    ui.add_space(14.0);
    right_aligned_row(ui, |ui| {
        if action_button(ui, theme, "Done", ButtonKind::Primary)
            || enter_pressed(ui.ctx(), just_opened)
        {
            outcome.closed = true;
        }
    });
    outcome
}

/// Standalone modal wrapper around [`show_settings_body`].
pub fn show_settings_modal(
    ctx: &egui::Context,
    theme: &ThemeColors,
    current_theme: ColorTheme,
    auto_check_updates: bool,
    app_sections: impl FnOnce(&mut Ui, &ThemeColors),
) -> SettingsModalOutcome {
    let outcome = match show_modal_window(
        ctx,
        theme,
        ModalConfig::blocking("Settings", WIDTH_SETTINGS),
        |ui, just_opened| {
            show_settings_body(
                ui,
                theme,
                current_theme,
                auto_check_updates,
                just_opened,
                app_sections,
            )
        },
    ) {
        ModalWindowResult::Escaped => SettingsModalOutcome {
            closed: true,
            ..Default::default()
        },
        ModalWindowResult::Body(outcome) => outcome,
    };
    if outcome.closed || outcome.check_for_updates {
        reset_modal_open_state(ctx, "Settings");
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn just_opened_survives_multi_pass_discard_on_opening_frame() {
        let ctx = egui::Context::default();
        let theme = ThemeColors::dark();
        let mut observed = Vec::new();
        let mut requested_discard = false;

        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = show_modal_window(
                ui.ctx(),
                &theme,
                ModalConfig::blocking("MultiPassTest", WIDTH_ALERT),
                |ui, just_opened| {
                    observed.push(just_opened);
                    if !requested_discard {
                        requested_discard = true;
                        ui.ctx().request_discard("test multi-pass");
                    }
                },
            );
        });
        out.textures_delta.clear();
        assert!(observed.len() >= 2, "expected multiple passes, got {observed:?}");
        assert!(
            observed.iter().all(|&j| j),
            "just_opened must stay true across all passes of the opening frame: {observed:?}"
        );

        // Next frame should see just_opened == false.
        let mut next_frame = true;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = show_modal_window(
                ui.ctx(),
                &theme,
                ModalConfig::blocking("MultiPassTest", WIDTH_ALERT),
                |_ui, just_opened| {
                    next_frame = just_opened;
                },
            );
        });
        out.textures_delta.clear();
        assert!(!next_frame);
    }

    #[test]
    fn concurrent_floating_and_blocking_modals_track_just_opened_independently() {
        let ctx = egui::Context::default();
        let theme = ThemeColors::dark();

        // Frame 1: floating modal opens.
        let mut floating_just = false;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = show_modal_window(
                ui.ctx(),
                &theme,
                ModalConfig::floating("Brush", 260.0, Pos2::new(20.0, 20.0)),
                |_ui, just| floating_just = just,
            );
        });
        out.textures_delta.clear();
        assert!(floating_just);

        // Frame 2: floating modal continues (just_opened == false) while blocking modal opens (just_opened == true).
        let mut blocking_just = false;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = show_modal_window(
                ui.ctx(),
                &theme,
                ModalConfig::floating("Brush", 260.0, Pos2::new(20.0, 20.0)),
                |_ui, just| floating_just = just,
            );
            let _ = show_modal_window(
                ui.ctx(),
                &theme,
                ModalConfig::blocking("Alert", WIDTH_ALERT),
                |_ui, just| blocking_just = just,
            );
        });
        out.textures_delta.clear();
        assert!(!floating_just);
        assert!(blocking_just);

        // Resetting "Alert" forces consecutive re-open on Frame 3 to be just_opened == true.
        reset_modal_open_state(&ctx, "Alert");
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = show_modal_window(
                ui.ctx(),
                &theme,
                ModalConfig::blocking("Alert", WIDTH_ALERT),
                |_ui, just| blocking_just = just,
            );
        });
        out.textures_delta.clear();
        assert!(blocking_just);
    }

    #[test]
    fn narrow_viewport_clamps_modal_width() {
        let ctx = egui::Context::default();
        let theme = ThemeColors::dark();
        let screen = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 400.0));
        let mut measured_max_w = 0.0;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let _ = show_modal_window(
                    ui.ctx(),
                    &theme,
                    ModalConfig::blocking("WideModal", WIDTH_SHORTCUTS),
                    |ui, _| {
                        measured_max_w = ui.max_rect().width();
                    },
                );
            },
        );
        out.textures_delta.clear();
        // (300 - 48).max(200) = 252.
        assert!(
            measured_max_w <= 253.0,
            "expected modal width clamped near 252px on 300px viewport, got {measured_max_w}"
        );
    }
}
