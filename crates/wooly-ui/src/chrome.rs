//! Shared Darkline shell chrome: CSD titlebar/resize/border, sidebar handles, menus, toasts, overlays, and galley caching.

use crate::theme::{font_atlas_epoch, ThemeColors};
use crate::widgets::{
    window_control_button, WindowControlKind, WINDOW_CONTROL_SPACING, WINDOW_CONTROL_W,
};
use egui::{Color32, CornerRadius, IconData, Id, LayerId, Order, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use wooly_settings::ColorTheme;

/// Standard Darkline top tab-strip / CSD titlebar height.
pub const TOP_BAR_HEIGHT: f32 = 38.0;

/// Standard primary workspace toolbar height inside the workspace card.
pub const WORKSPACE_TOOLBAR_HEIGHT: f32 = 36.0;

/// Standard secondary options bar height inside the workspace card.
pub const OPTIONS_BAR_HEIGHT: f32 = 30.0;

/// Standard bottom status HUD height inside the workspace card.
pub const STATUS_HUD_HEIGHT: f32 = 24.0;

/// Default initial window size across all Wooly suite desktop apps.
pub const DEFAULT_WINDOW_SIZE: [f32; 2] = [1280.0, 800.0];

/// Minimum window size across all Wooly suite desktop apps.
pub const MIN_WINDOW_SIZE: [f32; 2] = [860.0, 560.0];

/// Standard floating toast lifetime.
pub const TOAST_DURATION: Duration = Duration::from_millis(2400);

/// Trailing linear fade duration for floating toasts.
pub const TOAST_FADE_MS: f32 = 350.0;

/// Shared foreground layer id for the 1px unmaximized CSD outer window border.
pub static CSD_BORDER_LAYER_ID: LazyLock<LayerId> =
    LazyLock::new(|| LayerId::new(Order::Foreground, Id::unique("wooly_csd_border")));

/// Standard [`egui::ViewportBuilder`] for every Darkline CSD Wooly app.
pub fn default_viewport_builder(
    title: impl Into<String>,
    app_id: impl Into<String>,
    icon: Option<IconData>,
) -> egui::ViewportBuilder {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(title)
        .with_decorations(false)
        .with_inner_size(DEFAULT_WINDOW_SIZE)
        .with_min_inner_size(MIN_WINDOW_SIZE)
        .with_app_id(app_id);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    viewport
}

/// Paint the crisp 1px outer CSD border when the window is not maximized.
pub fn paint_csd_border(
    ctx: &egui::Context,
    theme: &ThemeColors,
    content_rect: Rect,
    maximized: bool,
) {
    if !maximized {
        ctx.layer_painter(*CSD_BORDER_LAYER_ID).rect_stroke(
            content_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, theme.border_subtle),
            egui::StrokeKind::Inside,
        );
    }
}

/// Handle 8-direction borderless window edge resizing when `!blocked && !maximized`.
pub fn handle_csd_resize(
    ctx: &egui::Context,
    blocked: bool,
    maximized: bool,
    rect: Rect,
    hover_pos: Option<Pos2>,
    primary_pressed: bool,
) {
    if blocked || maximized {
        return;
    }
    let Some(pos) = hover_pos else {
        return;
    };
    if !rect.is_positive() {
        return;
    }
    const EDGE: f32 = 5.0;
    const TOP_EDGE: f32 = 3.0;
    let left = (pos.x - rect.left()).abs() <= EDGE;
    let right = (rect.right() - pos.x).abs() <= EDGE;
    let top = (pos.y - rect.top()).abs() <= TOP_EDGE;
    let bottom = (rect.bottom() - pos.y).abs() <= EDGE;

    let dir = match (left, right, top, bottom) {
        (true, false, true, false) => {
            Some((egui::ResizeDirection::NorthWest, egui::CursorIcon::ResizeNwSe))
        }
        (false, true, true, false) => {
            Some((egui::ResizeDirection::NorthEast, egui::CursorIcon::ResizeNeSw))
        }
        (true, false, false, true) => {
            Some((egui::ResizeDirection::SouthWest, egui::CursorIcon::ResizeNeSw))
        }
        (false, true, false, true) => {
            Some((egui::ResizeDirection::SouthEast, egui::CursorIcon::ResizeNwSe))
        }
        (true, false, false, false) => {
            Some((egui::ResizeDirection::West, egui::CursorIcon::ResizeHorizontal))
        }
        (false, true, false, false) => {
            Some((egui::ResizeDirection::East, egui::CursorIcon::ResizeHorizontal))
        }
        (false, false, true, false) => {
            Some((egui::ResizeDirection::North, egui::CursorIcon::ResizeVertical))
        }
        (false, false, false, true) => {
            Some((egui::ResizeDirection::South, egui::CursorIcon::ResizeVertical))
        }
        _ => None,
    };
    if let Some((resize_dir, cursor)) = dir {
        if !ctx.egui_is_using_pointer() {
            ctx.set_cursor_icon(cursor);
            if primary_pressed {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(resize_dir));
            }
        }
    }
}

/// Interactive `6px` drag strip centered on `edge_x` for resizing left/right sidebars.
///
/// Renders on `Order::Middle` so it never sits above popups or modal dialogs. Returns
/// `Some((drag_delta_x, drag_stopped))` while dragging or on the frame dragging ends.
pub fn show_sidebar_resize_handle(
    ctx: &egui::Context,
    id: &'static str,
    edge_x: f32,
    y_range: egui::Rangef,
    theme: &ThemeColors,
) -> Option<(f32, bool)> {
    let height = (y_range.max - y_range.min).max(1.0);
    let mut result = None;
    egui::Area::new(Id::unique(id))
        .order(Order::Middle)
        .fixed_pos(egui::pos2(edge_x - 3.0, y_range.min))
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(6.0, height), Sense::drag());
            if resp.hovered() || resp.dragged() {
                ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                let color = if resp.dragged() {
                    theme.accent
                } else {
                    theme.border_strong
                };
                ui.painter()
                    .vline(rect.center().x, rect.y_range(), Stroke::new(2.0, color));
            }
            if resp.dragged() || resp.drag_stopped() {
                let dx = if resp.dragged() {
                    resp.drag_delta().x
                } else {
                    0.0
                };
                result = Some((dx, resp.drag_stopped()));
            }
        });
    result
}

/// Total logical width reserved for the three right-aligned CSD window control buttons.
pub const fn window_controls_width() -> f32 {
    3.0 * WINDOW_CONTROL_W + 2.0 * WINDOW_CONTROL_SPACING
}

/// Allocate the empty titlebar drag region: double-click toggles maximize; primary drag moves window.
pub fn titlebar_drag_spacer(ui: &mut Ui, width: f32, is_maximized: bool) {
    let (_rect, drag) = ui.allocate_exact_size(Vec2::new(width.max(8.0), 26.0), Sense::click_and_drag());
    if drag.double_clicked() {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
    } else if drag.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
}

/// Render Minimize, Maximize/Restore, and Close CSD buttons.
///
/// Minimize and Maximize send viewport commands immediately; Close returns `true` so the
/// application can run its unsaved-changes / quit flow.
pub fn window_controls_row(ui: &mut Ui, theme: &ThemeColors, is_maximized: bool) -> bool {
    let mut close_clicked = false;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = WINDOW_CONTROL_SPACING;
        if window_control_button(ui, theme, WindowControlKind::Minimize, is_maximized).clicked() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        if window_control_button(ui, theme, WindowControlKind::Maximize, is_maximized).clicked() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
        }
        if window_control_button(ui, theme, WindowControlKind::Close, is_maximized).clicked() {
            close_clicked = true;
        }
    });
    close_clicked
}

/// Compute opacity (`0.0..=1.0`) for a floating toast given its elapsed age.
pub fn toast_alpha(elapsed: Duration) -> f32 {
    let remaining_ms = TOAST_DURATION
        .saturating_sub(elapsed)
        .as_secs_f32()
        * 1000.0;
    if remaining_ms <= 0.0 {
        0.0
    } else if remaining_ms < TOAST_FADE_MS {
        (remaining_ms / TOAST_FADE_MS).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

/// Paint a transient Darkline floating toast pill bottom-centered `14px` above `canvas_rect.bottom()`.
pub fn paint_floating_toast(
    ctx: &egui::Context,
    theme: &ThemeColors,
    canvas_rect: Rect,
    message: &str,
    alpha: f32,
) {
    if !canvas_rect.is_positive() || alpha <= 0.01 {
        return;
    }
    let painter = ctx.layer_painter(LayerId::new(
        Order::Foreground,
        Id::unique("wooly_floating_toast"),
    ));
    let scale_alpha = |c: Color32, mul: f32| {
        let a = ((c.a() as f32) * mul).round().clamp(0.0, 255.0) as u8;
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
    };
    let text_color = scale_alpha(theme.text_primary, alpha);
    let galley = painter.layout_no_wrap(
        message.to_owned(),
        egui::FontId::proportional(12.0),
        text_color,
    );
    let pad = egui::vec2(12.0, 6.0);
    let size = galley.size() + pad * 2.0;
    let center_x = canvas_rect.center().x;
    let bottom_y = (canvas_rect.bottom() - 14.0).max(canvas_rect.top() + size.y + 4.0);
    let rect = Rect::from_min_size(
        egui::pos2((center_x - size.x * 0.5).round(), (bottom_y - size.y).round()),
        size,
    );
    let bg = scale_alpha(theme.bg_surface, alpha * 0.94);
    let border = scale_alpha(theme.border_strong, alpha);
    painter.rect_filled(rect, 8.0, bg);
    painter.rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    painter.galley(rect.min + pad, galley, text_color);
}

/// Paint the full-window Darkline drag-and-drop overlay (`Order::Tooltip`, theme-aware scrim,
/// `2px accent` dashed/inset border around `canvas_rect`, centered `bg_surface` card).
pub fn paint_drop_files_overlay(
    ctx: &egui::Context,
    theme: &ThemeColors,
    canvas_rect: Rect,
    label: &str,
) {
    let rect = ctx.content_rect();
    if !rect.is_positive() {
        return;
    }
    let painter = ctx.layer_painter(LayerId::new(
        Order::Tooltip,
        Id::unique("wooly_drop_files_overlay"),
    ));
    let scrim = if theme.dark {
        Color32::from_black_alpha(130)
    } else {
        Color32::from_rgba_unmultiplied(245, 245, 245, 165)
    };
    painter.rect_filled(rect, 0.0, scrim);
    let target = if canvas_rect.is_positive() {
        canvas_rect.shrink(12.0)
    } else {
        rect.shrink(16.0)
    };
    if target.is_positive() {
        painter.rect_stroke(
            target,
            10.0,
            Stroke::new(2.0, theme.accent),
            egui::StrokeKind::Inside,
        );
    }
    let galley = painter.layout_no_wrap(
        label.to_owned(),
        egui::FontId::proportional(15.0),
        theme.text_primary,
    );
    let pad = egui::vec2(20.0, 12.0);
    let card_size = galley.size() + pad * 2.0;
    let card_center = if target.is_positive() {
        target.center()
    } else {
        rect.center()
    };
    let card = Rect::from_center_size(card_center, card_size);
    painter.rect_filled(card, 10.0, theme.bg_surface);
    painter.rect_stroke(
        card,
        10.0,
        Stroke::new(1.0, theme.border_strong),
        egui::StrokeKind::Inside,
    );
    painter.galley(card.min + pad, galley, theme.text_primary);
}

/// Paint a centered non-interactable busy spinner popup on `Order::Foreground`.
pub fn paint_busy_overlay(ctx: &egui::Context, id: &'static str, label: &str) {
    egui::Area::new(Id::unique(id))
        .order(Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::popup(&ctx.global_style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(label);
                });
            });
        });
}

/// Horizontal scrollable toolbar wrapper with hidden scrollbar and Darkline edge-fade overflow hints.
pub fn horizontal_toolbar_scroll(
    ui: &mut Ui,
    theme: &ThemeColors,
    id_salt: &str,
    add_contents: impl FnOnce(&mut Ui),
) {
    let out = egui::ScrollArea::horizontal()
        .id_salt(id_salt)
        .auto_shrink([false, true])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, add_contents);
    paint_horizontal_overflow_hints(ui, theme, &out, theme.bg_surface);
}

/// Paint 3-step gradient fades and `1.5px text_muted` edge cues when a horizontal `ScrollArea` overflows.
pub fn paint_horizontal_overflow_hints<R>(
    ui: &Ui,
    theme: &ThemeColors,
    out: &egui::scroll_area::ScrollAreaOutput<R>,
    bg: Color32,
) {
    let rect = out.inner_rect;
    let max_offset = (out.content_size.x - rect.width()).max(0.0);
    if max_offset <= 2.0 {
        return;
    }
    let painter = ui.painter().with_clip_rect(rect);
    let fade_w = 14.0_f32.min(rect.width() * 0.25);
    let offset_x = out.state.clamped_offset().x;
    if offset_x > 1.0 {
        for (i, alpha) in [(0, 210u8), (1, 130), (2, 50)] {
            let x0 = rect.left() + i as f32 * (fade_w / 3.0);
            let x1 = x0 + fade_w / 3.0;
            painter.rect_filled(
                Rect::from_min_max(egui::pos2(x0, rect.top()), egui::pos2(x1, rect.bottom())),
                0.0,
                Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), alpha),
            );
        }
        painter.vline(
            rect.left() + 1.0,
            rect.y_range().shrink(4.0),
            Stroke::new(1.5, theme.text_muted),
        );
    }
    if offset_x < max_offset - 1.0 {
        for (i, alpha) in [(0, 50u8), (1, 130), (2, 210)] {
            let x0 = rect.right() - fade_w + i as f32 * (fade_w / 3.0);
            let x1 = x0 + fade_w / 3.0;
            painter.rect_filled(
                Rect::from_min_max(egui::pos2(x0, rect.top()), egui::pos2(x1, rect.bottom())),
                0.0,
                Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), alpha),
            );
        }
        painter.vline(
            rect.right() - 1.0,
            rect.y_range().shrink(4.0),
            Stroke::new(1.5, theme.text_muted),
        );
    }
}

/// Standard Darkline menu button with optional right-aligned shortcut text; closes menu on click.
pub fn menu_item(ui: &mut Ui, label: &str, shortcut: &str) -> bool {
    let button = if shortcut.is_empty() {
        egui::Button::new(label)
    } else {
        egui::Button::new(label).shortcut_text(shortcut)
    };
    if ui.add(button).clicked() {
        ui.close();
        true
    } else {
        false
    }
}

/// Checkable Darkline menu button (`"✓  "` / `"    "` prefix) with optional shortcut; closes menu on click.
pub fn check_menu_item(ui: &mut Ui, checked: bool, label: &str, shortcut: &str) -> bool {
    let text = if checked {
        format!("✓  {label}")
    } else {
        format!("    {label}")
    };
    menu_item(ui, &text, shortcut)
}

/// Standard `Settings → Appearance` submenu (`System` / `Dark` / `Light`).
/// Returns `Some(new_theme)` when the user picks an option.
pub fn appearance_menu(ui: &mut Ui, current: ColorTheme) -> Option<ColorTheme> {
    let mut picked = None;
    ui.menu_button("Appearance", |ui| {
        for (label, theme) in [
            ("System", ColorTheme::System),
            ("Dark", ColorTheme::Dark),
            ("Light", ColorTheme::Light),
        ] {
            if check_menu_item(ui, current == theme, label, "") {
                picked = Some(theme);
            }
        }
    });
    picked
}

/// Outcome from [`recent_files_menu`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecentFilesAction {
    Open(PathBuf),
    ClearRecent,
}

/// Standard `File → Recent Files` submenu showing filenames (with full path hover tooltips) + `Clear Recent`.
pub fn recent_files_menu(ui: &mut Ui, recent_files: &[PathBuf]) -> Option<RecentFilesAction> {
    let mut action = None;
    ui.menu_button("Recent Files", |ui| {
        if recent_files.is_empty() {
            ui.add_enabled(false, egui::Button::new("No recent files"));
        } else {
            for path in recent_files {
                let label = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_owned)
                    .unwrap_or_else(|| path.display().to_string());
                let resp = ui.button(label).on_hover_text(path.display().to_string());
                if resp.clicked() {
                    action = Some(RecentFilesAction::Open(path.clone()));
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Clear Recent").clicked() {
                action = Some(RecentFilesAction::ClearRecent);
                ui.close();
            }
        }
    });
    action
}

/// Cache a static `Arc<egui::Galley>` keyed on [`font_atlas_epoch`] so theme/DPI switches never render stale UVs.
pub fn cached_galley(
    ui: &Ui,
    id: Id,
    build: impl FnOnce() -> (String, egui::FontId, Color32),
) -> Arc<egui::Galley> {
    let atlas_epoch = font_atlas_epoch(ui.ctx());
    if let Some((cached_epoch, galley)) =
        ui.data(|d| d.get_temp::<(u64, Arc<egui::Galley>)>(id))
    {
        if cached_epoch == atlas_epoch {
            return galley;
        }
    }
    let (text, font_id, color) = build();
    let galley = ui.painter().layout_no_wrap(text, font_id, color);
    ui.data_mut(|d| d.insert_temp(id, (atlas_epoch, galley.clone())));
    galley
}

/// Cache a keyed `Arc<egui::Galley>` invalidated whenever `key` or [`font_atlas_epoch`] changes.
pub fn cached_keyed_galley<K: PartialEq + Clone + Send + Sync + 'static>(
    ui: &Ui,
    id: Id,
    key: K,
    build: impl FnOnce() -> (String, egui::FontId, Color32),
) -> Arc<egui::Galley> {
    let atlas_epoch = font_atlas_epoch(ui.ctx());
    if let Some((cached_epoch, cached_key, galley)) =
        ui.data(|d| d.get_temp::<(u64, K, Arc<egui::Galley>)>(id))
    {
        if cached_epoch == atlas_epoch && cached_key == key {
            return galley;
        }
    }
    let (text, font_id, color) = build();
    let galley = ui.painter().layout_no_wrap(text, font_id, color);
    ui.data_mut(|d| d.insert_temp(id, (atlas_epoch, key, galley.clone())));
    galley
}

/// Forward `Ctrl/Cmd+X/C/V` (and Windows `Shift+Delete`, `Ctrl+Insert`, `Shift+Insert`) into
/// `egui::Event::{Cut, Copy, Paste}` when `NativeOptions::clipboard_shortcuts` is disabled.
pub fn translate_text_clipboard_shortcuts(
    ctx: &egui::Context,
    read_clipboard_text: impl FnOnce() -> Option<String>,
) {
    let is_cut = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::X))
        || (cfg!(target_os = "windows")
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Delete)));
    if is_cut {
        ctx.input_mut(|i| i.events.push(egui::Event::Cut));
    }

    let is_copy = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::C))
        || (cfg!(target_os = "windows")
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Insert)));
    if is_copy {
        ctx.input_mut(|i| i.events.push(egui::Event::Copy));
    }

    let is_paste = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::V))
        || (cfg!(target_os = "windows")
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Insert)));
    if is_paste {
        if let Some(text) = read_clipboard_text() {
            ctx.input_mut(|i| i.events.push(egui::Event::Paste(text)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toast_alpha_holds_full_then_fades_linearly() {
        assert_eq!(toast_alpha(Duration::ZERO), 1.0);
        assert_eq!(toast_alpha(Duration::from_millis(1000)), 1.0);
        let mid = toast_alpha(Duration::from_millis(2225));
        assert!(mid > 0.4 && mid < 0.6, "expected ~0.5, got {mid}");
        assert_eq!(toast_alpha(TOAST_DURATION), 0.0);
        assert_eq!(toast_alpha(TOAST_DURATION + Duration::from_secs(1)), 0.0);
    }
}
