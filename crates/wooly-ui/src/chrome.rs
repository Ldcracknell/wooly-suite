//! Shared Wooly shell chrome: CSD titlebar/resize/border, tab strip, sidebar handles, menus, toasts, overlays, and galley caching.

use crate::icons::{CoreIcon, IconProvider};
use crate::theme::{font_atlas_epoch, ThemeColors};
use crate::widgets::{
    icon_button, tab_pill_item, window_control_button, TabPill, WindowControlKind, ICON_BTN,
    WINDOW_CONTROL_SPACING, WINDOW_CONTROL_W,
};
use egui::{Color32, CornerRadius, IconData, Id, LayerId, Order, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use wooly_settings::ColorTheme;

/// Standard top tab-strip / CSD titlebar height.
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

/// Standard [`egui::ViewportBuilder`] for every CSD Wooly app.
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

/// Format the canonical Wooly OS window title (`"• {doc_name} — {app_name}"` when modified,
/// or `"{doc_name} — {app_name}"` when clean).
pub fn format_window_title(doc_name: &str, modified: bool, app_name: &str) -> String {
    if modified {
        format!("• {doc_name} — {app_name}")
    } else {
        format!("{doc_name} — {app_name}")
    }
}

/// Synchronize the OS viewport title with the active document, only sending
/// [`egui::ViewportCommand::Title`] when the formatted string changes.
pub fn sync_window_title(
    ctx: &egui::Context,
    last_title: &mut String,
    doc_name: &str,
    modified: bool,
    app_name: &str,
) {
    let next = format_window_title(doc_name, modified, app_name);
    if *last_title != next {
        *last_title = next.clone();
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(next));
    }
}

/// Disable egui's built-in `Ctrl+=`/`Ctrl+-`/`Ctrl+0` UI scaling so applications that bind
/// those shortcuts to canvas or document zoom never accidentally scale the UI chrome.
pub fn disable_ui_zoom_with_keyboard(ctx: &egui::Context) {
    ctx.options_mut(|opts| {
        opts.zoom_with_keyboard = false;
    });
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
    if !rect.expand(EDGE).contains(pos) {
        return;
    }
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

/// One document tab entry passed to [`show_tab_strip`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabStripEntry<'a, Id> {
    pub id: Id,
    pub title: &'a str,
    pub active: bool,
    pub modified: bool,
}

/// Icon identifiers used by [`show_tab_strip`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabStripIcons<K> {
    pub menu: K,
    pub file: K,
    pub close: K,
    pub plus: K,
}

impl TabStripIcons<CoreIcon> {
    /// Default icon set backed by [`CoreIcon`].
    pub const CORE: Self = Self {
        menu: CoreIcon::Menu,
        file: CoreIcon::File,
        close: CoreIcon::Close,
        plus: CoreIcon::Plus,
    };
}

/// User actions emitted by [`show_tab_strip`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TabStripAction<Id> {
    Select(Id),
    Close(Id),
    CloseOthers(Id),
    CloseTabsToRight(Id),
    Duplicate(Id),
    Reorder { from: Id, to: Id },
    NewTab,
    Quit,
}

/// Canonical Wooly top tab strip & CSD titlebar row:
/// hamburger menu (`220px` popup), horizontally scrollable tabs with overflow fades,
/// drag-to-reorder, right-click tab context menu, `+` new tab button, draggable empty
/// titlebar spacer, and right-aligned CSD window controls.
#[allow(clippy::too_many_arguments)]
pub fn show_tab_strip<TId, K, P>(
    ui: &mut Ui,
    atlas: &mut P,
    icons: TabStripIcons<K>,
    theme: &ThemeColors,
    tabs: &[TabStripEntry<'_, TId>],
    tooltip: impl Fn(TId) -> String,
    menu_contents: impl FnOnce(&mut Ui),
    actions: &mut Vec<TabStripAction<TId>>,
) where
    TId: Copy + Eq + Send + Sync + 'static,
    K: Copy,
    P: IconProvider<K>,
{
    let is_maximized = ui
        .ctx()
        .input(|i| i.viewport().maximized.unwrap_or(false));
    let controls_w = window_controls_width();

    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;

        let menu_btn = icon_button(ui, atlas, theme, icons.menu, false, "Menu");
        egui::Popup::menu(&menu_btn).show(|ui| {
            ui.set_min_width(220.0);
            menu_contents(ui);
        });

        let tab_count = tabs.len();
        // Reserve exact room for `+`, spacing, and CSD window controls so narrow viewports
        // never push `window_controls_row` off-screen.
        let tabs_width = (ui.available_width() - ICON_BTN - controls_w - 12.0).max(0.0);
        let drag_tab_state_id = ui.scope_id().with("wooly_dragging_tab");
        let mut dragging_tab: Option<TId> =
            ui.data(|d| d.get_temp::<Option<TId>>(drag_tab_state_id)).flatten();
        let mut tab_rects: Vec<(TId, Rect)> = Vec::with_capacity(tab_count);

        if tabs_width >= 24.0 && tab_count > 0 {
            let scroll_out = egui::ScrollArea::horizontal()
                .id_salt("wooly_tab_strip_scroll")
                .min_scrolled_width(0.0)
                .max_width(tabs_width)
                .auto_shrink([true, true])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (tab_pos, entry) in tabs.iter().enumerate() {
                            let id = entry.id;
                            let has_right = tab_pos + 1 < tab_count;
                            let out = tab_pill_item(
                                ui,
                                atlas,
                                icons.file,
                                icons.close,
                                theme,
                                TabPill::new(entry.title)
                                    .active(entry.active)
                                    .modified(entry.modified),
                                || tooltip(id),
                            );
                            tab_rects.push((id, out.response.rect));

                            if dragging_tab == Some(id) {
                                ui.painter().rect_stroke(
                                    out.response.rect,
                                    CornerRadius::same(6),
                                    Stroke::new(1.0, theme.accent),
                                    egui::StrokeKind::Inside,
                                );
                            }

                            if out.close_clicked || out.middle_clicked {
                                actions.push(TabStripAction::Close(id));
                            } else if tab_count > 1
                                && dragging_tab.is_none()
                                && out.response.dragged_by(egui::PointerButton::Primary)
                                && ui.input(|i| {
                                    match (i.pointer.press_origin(), i.pointer.interact_pos()) {
                                        (Some(origin), Some(cur)) => origin.distance(cur) >= 4.0,
                                        _ => false,
                                    }
                                })
                            {
                                dragging_tab = Some(id);
                            } else if out.response.clicked() {
                                actions.push(TabStripAction::Select(id));
                            }

                            out.response.context_menu(|ui| {
                                if ui.button("Close").clicked() {
                                    actions.push(TabStripAction::Close(id));
                                    ui.close();
                                }
                                ui.add_enabled_ui(tab_count > 1, |ui| {
                                    if ui.button("Close Others").clicked() {
                                        actions.push(TabStripAction::CloseOthers(id));
                                        ui.close();
                                    }
                                });
                                ui.add_enabled_ui(has_right, |ui| {
                                    if ui.button("Close Tabs to the Right").clicked() {
                                        actions.push(TabStripAction::CloseTabsToRight(id));
                                        ui.close();
                                    }
                                });
                                if ui.button("Duplicate Tab").clicked() {
                                    actions.push(TabStripAction::Duplicate(id));
                                    ui.close();
                                }
                            });
                        }
                    });
                });
            paint_horizontal_overflow_hints(ui, theme, &scroll_out, theme.bg_base);
        }

        if let Some(from_id) = dragging_tab {
            if !tabs.iter().any(|t| t.id == from_id) {
                dragging_tab = None;
            } else {
                let ptr = ui.ctx().pointer_interact_pos();
                let target = ptr.and_then(|p| {
                    tab_rects
                        .iter()
                        .min_by(|(_, a), (_, b)| {
                            (p.x - a.center().x)
                                .abs()
                                .total_cmp(&(p.x - b.center().x).abs())
                        })
                        .copied()
                });
                if let Some((to_id, rect)) = target {
                    if to_id != from_id {
                        let from_pos = tabs.iter().position(|t| t.id == from_id);
                        let to_pos = tabs.iter().position(|t| t.id == to_id);
                        let indicator_x = if from_pos < to_pos {
                            rect.right() + 2.0
                        } else {
                            rect.left() - 2.0
                        };
                        ui.painter().vline(
                            indicator_x,
                            rect.y_range(),
                            Stroke::new(2.0, theme.accent),
                        );
                    }
                }
                if !ui.input(|i| i.pointer.primary_down()) {
                    if let Some((to_id, _)) = target {
                        if to_id != from_id {
                            actions.push(TabStripAction::Reorder {
                                from: from_id,
                                to: to_id,
                            });
                        }
                    }
                    dragging_tab = None;
                }
            }
        }
        ui.data_mut(|d| {
            if let Some(id) = dragging_tab {
                d.insert_temp(drag_tab_state_id, Some(id));
            } else {
                d.remove_temp::<Option<TId>>(drag_tab_state_id);
            }
        });

        if icon_button(ui, atlas, theme, icons.plus, false, "New tab").clicked() {
            actions.push(TabStripAction::NewTab);
        }

        let drag_w = (ui.available_width() - controls_w - 4.0).max(0.0);
        if drag_w >= 8.0 {
            titlebar_drag_spacer(ui, drag_w, is_maximized);
        } else {
            let rem = (ui.available_width() - controls_w).max(0.0);
            if rem > 0.0 {
                ui.add_space(rem);
            }
        }

        if window_controls_row(ui, theme, is_maximized) {
            actions.push(TabStripAction::Quit);
        }
    });
}

/// Managed transient toast state with energy-efficient repaint scheduling:
/// sleeps during the full-opacity hold period and requests ~60fps repaints only during
/// the 350ms linear fade.
#[derive(Clone, Debug, Default)]
pub struct ToastState {
    current: Option<(String, Instant)>,
}

impl ToastState {
    pub const fn new() -> Self {
        Self { current: None }
    }

    pub fn show(&mut self, msg: impl Into<String>) {
        self.current = Some((msg.into(), Instant::now()));
    }

    pub fn clear(&mut self) {
        self.current = None;
    }

    pub fn is_active(&self) -> bool {
        self.current
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() < TOAST_DURATION)
    }

    pub fn show_ui(&mut self, ctx: &egui::Context, theme: &ThemeColors, canvas_rect: Rect) {
        let Some((msg, at)) = self.current.as_ref() else {
            return;
        };
        let elapsed = at.elapsed();
        let alpha = toast_alpha(elapsed);
        if alpha <= 0.0 {
            self.current = None;
            return;
        }
        paint_floating_toast(ctx, theme, canvas_rect, msg, alpha);
        let remaining = TOAST_DURATION.saturating_sub(elapsed);
        let fade_dur = Duration::from_millis(TOAST_FADE_MS as u64);
        if remaining > fade_dur {
            ctx.request_repaint_after(remaining.saturating_sub(fade_dur));
        } else {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }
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

/// Paint a transient floating toast pill bottom-centered `14px` above `canvas_rect.bottom()`.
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
    let max_text_w = (canvas_rect.width() - 48.0).max(120.0);
    let galley = painter.layout(
        message.to_owned(),
        egui::FontId::proportional(12.0),
        text_color,
        max_text_w,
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

/// Paint the full-window drag-and-drop overlay (`Order::Tooltip`, theme-aware scrim,
/// `2px accent` solid inset border around `canvas_rect`, centered `bg_surface` card).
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
        Color32::from_rgba_unmultiplied(
            theme.bg_base.r(),
            theme.bg_base.g(),
            theme.bg_base.b(),
            175,
        )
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
    let max_text_w = (target.width() - 56.0).max(160.0);
    let galley = painter.layout(
        label.to_owned(),
        egui::FontId::proportional(15.0),
        theme.text_primary,
        max_text_w,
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

/// Paint a centered non-interactable busy spinner card on `Order::Foreground` using
/// the Wooly surface frame (`bg_surface`, `1px border_strong`, radius `10`, margin `12×8`).
pub fn paint_busy_overlay(ctx: &egui::Context, id: &'static str, label: &str) {
    let style = ctx.global_style();
    let frame = egui::Frame::new()
        .fill(style.visuals.window_fill)
        .stroke(Stroke::new(1.0, style.visuals.window_stroke.color))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(12, 8));
    egui::Area::new(Id::unique(id))
        .order(Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .interactable(false)
        .show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(label);
                });
            });
        });
}

/// Horizontal scrollable toolbar wrapper with hidden scrollbar and edge-fade overflow hints.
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
        if rect.height() > 8.0 {
            painter.vline(
                rect.left() + 1.0,
                rect.y_range().shrink(4.0),
                Stroke::new(1.5, theme.text_muted),
            );
        }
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
        if rect.height() > 8.0 {
            painter.vline(
                rect.right() - 1.0,
                rect.y_range().shrink(4.0),
                Stroke::new(1.5, theme.text_muted),
            );
        }
    }
}

/// Standard menu button with optional right-aligned shortcut text; closes menu on click.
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

/// Checkable menu button with a fixed `16px` leading checkmark gutter so checked and
/// unchecked labels align pixel-perfectly; closes menu on click.
pub fn check_menu_item(ui: &mut Ui, checked: bool, label: &str, shortcut: &str) -> bool {
    const GUTTER_W: f32 = 16.0;
    let enabled = ui.is_enabled();
    let style = ui.style().clone();
    let padding = style.spacing.button_padding;
    let font_id = egui::TextStyle::Button.resolve(&style);
    let label_galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        font_id.clone(),
        style.visuals.text_color(),
    );
    let shortcut_galley = (!shortcut.is_empty()).then(|| {
        ui.painter().layout_no_wrap(
            shortcut.to_owned(),
            font_id.clone(),
            style.visuals.weak_text_color(),
        )
    });
    let mut content_w = GUTTER_W + label_galley.size().x;
    if let Some(sg) = &shortcut_galley {
        content_w += 16.0 + sg.size().x;
    }
    let text_h = label_galley
        .size()
        .y
        .max(shortcut_galley.as_ref().map_or(0.0, |g| g.size().y));
    let height = (text_h + padding.y * 2.0).max(style.spacing.interact_size.y);
    let desired_w = (content_w + padding.x * 2.0).max(ui.available_width());

    let (rect, response) = ui.allocate_exact_size(Vec2::new(desired_w, height), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::MenuItemCheckBox, enabled, checked, label)
    });

    if ui.is_rect_visible(rect) {
        let visuals = style.interact(&response);
        if enabled && (response.hovered() || response.is_pointer_button_down_on() || response.has_focus()) {
            let fill = if response.is_pointer_button_down_on() {
                visuals.bg_fill
            } else {
                visuals.weak_bg_fill
            };
            ui.painter()
                .rect_filled(rect, visuals.corner_radius, fill);
            if response.has_focus() {
                ui.painter().rect_stroke(
                    rect,
                    visuals.corner_radius,
                    Stroke::new(1.5, style.visuals.widgets.active.bg_stroke.color),
                    egui::StrokeKind::Inside,
                );
            }
        }
        let text_color = visuals.text_color();
        let gutter_rect = Rect::from_min_size(
            egui::pos2(rect.left() + padding.x, rect.top()),
            Vec2::new(GUTTER_W, rect.height()),
        );
        if checked {
            ui.painter().text(
                gutter_rect.center(),
                egui::Align2::CENTER_CENTER,
                "✓",
                font_id,
                text_color,
            );
        }
        ui.painter().galley_with_override_text_color(
            egui::pos2(
                gutter_rect.right(),
                rect.center().y - label_galley.size().y * 0.5,
            ),
            label_galley,
            text_color,
        );
        if let Some(sg) = shortcut_galley {
            let shortcut_color = style.visuals.weak_text_color();
            ui.painter().galley_with_override_text_color(
                egui::pos2(
                    rect.right() - padding.x - sg.size().x,
                    rect.center().y - sg.size().y * 0.5,
                ),
                sg,
                shortcut_color,
            );
        }
    }

    if response.clicked() {
        ui.close();
        true
    } else {
        false
    }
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

fn format_recent_file_labels(recent_files: &[PathBuf]) -> Vec<String> {
    let mut base_counts: HashMap<&str, usize> = HashMap::new();
    let mut leaf_counts: HashMap<(&str, &str), usize> = HashMap::new();
    for path in recent_files {
        if let Some(base) = path.file_name().and_then(|n| n.to_str()) {
            *base_counts.entry(base).or_insert(0) += 1;
            if let Some(parent_leaf) = path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
            {
                *leaf_counts.entry((base, parent_leaf)).or_insert(0) += 1;
            }
        }
    }

    recent_files
        .iter()
        .map(|path| {
            let Some(base) = path.file_name().and_then(|n| n.to_str()) else {
                return path.display().to_string();
            };
            if base_counts.get(base).copied().unwrap_or(0) <= 1 {
                return base.to_owned();
            }
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    if let Some(parent_leaf) = parent.file_name().and_then(|n| n.to_str()) {
                        if leaf_counts.get(&(base, parent_leaf)).copied().unwrap_or(0) <= 1 {
                            return format!("{base} — {parent_leaf}");
                        }
                    }
                    return format!("{base} — {}", parent.display());
                }
            }
            path.display().to_string()
        })
        .collect()
}

/// Standard `File → Recent Files` submenu showing filenames (disambiguating colliding
/// basenames with `" — <parent>"` and showing full path hover tooltips) + `Clear Recent`.
pub fn recent_files_menu(ui: &mut Ui, recent_files: &[PathBuf]) -> Option<RecentFilesAction> {
    let mut action = None;
    ui.menu_button("Recent Files", |ui| {
        if recent_files.is_empty() {
            ui.add_enabled(false, egui::Button::new("No recent files"));
        } else {
            let labels = format_recent_file_labels(recent_files);
            for (path, label) in recent_files.iter().zip(labels) {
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
    use egui::epaint::Shape;

    #[test]
    fn toast_alpha_holds_full_then_fades_linearly() {
        assert_eq!(toast_alpha(Duration::ZERO), 1.0);
        assert_eq!(toast_alpha(Duration::from_millis(1000)), 1.0);
        let mid = toast_alpha(Duration::from_millis(2225));
        assert!(mid > 0.4 && mid < 0.6, "expected ~0.5, got {mid}");
        assert_eq!(toast_alpha(TOAST_DURATION), 0.0);
        assert_eq!(toast_alpha(TOAST_DURATION + Duration::from_secs(1)), 0.0);
    }

    #[test]
    fn recent_files_disambiguates_colliding_basenames() {
        let paths = vec![
            PathBuf::from("/home/user/art/draft.ora"),
            PathBuf::from("/home/user/backup/draft.ora"),
            PathBuf::from("/home/user/notes/spec.wdoc"),
        ];
        assert_eq!(
            format_recent_file_labels(&paths),
            vec![
                "draft.ora — art".to_owned(),
                "draft.ora — backup".to_owned(),
                "spec.wdoc".to_owned(),
            ]
        );
    }

    #[test]
    fn recent_files_disambiguates_colliding_parent_names_with_full_parent() {
        let paths = vec![
            PathBuf::from("/work/proj/readme.md"),
            PathBuf::from("/archive/proj/readme.md"),
        ];
        assert_eq!(
            format_recent_file_labels(&paths),
            vec![
                "readme.md — /work/proj".to_owned(),
                "readme.md — /archive/proj".to_owned(),
            ]
        );
    }

    #[test]
    fn check_menu_item_aligns_checked_and_unchecked_labels() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(260.0, 120.0));
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                ui.vertical(|ui| {
                    let _ = check_menu_item(ui, true, "Dark", "");
                    let _ = check_menu_item(ui, false, "Light", "");
                });
            },
        );
        out.textures_delta.clear();

        fn find_x(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<f32> {
            fn visit(shape: &Shape, label: &str) -> Option<f32> {
                match shape {
                    Shape::Text(ts) if ts.galley.job.text == label => Some(ts.pos.x),
                    Shape::Vec(v) => v.iter().find_map(|s| visit(s, label)),
                    _ => None,
                }
            }
            shapes.iter().find_map(|c| visit(&c.shape, label))
        }

        let dark_x = find_x(&out.shapes, "Dark").expect("Dark label painted");
        let light_x = find_x(&out.shapes, "Light").expect("Light label painted");
        assert!(
            (dark_x - light_x).abs() < 0.01,
            "checked ({dark_x}) and unchecked ({light_x}) menu labels must align"
        );
    }

    #[test]
    fn handle_csd_resize_ignores_pointer_outside_y_range() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(400.0, 300.0));
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(rect),
                ..Default::default()
            },
            |ui| {
                // Pointer is aligned with left edge (x = 0) but far below rect (y = 500).
                handle_csd_resize(
                    ui.ctx(),
                    false,
                    false,
                    rect,
                    Some(Pos2::new(0.0, 500.0)),
                    false,
                );
            },
        );
        out.textures_delta.clear();
        assert_eq!(out.platform_output.cursor_icon, egui::CursorIcon::Default);
    }

    #[test]
    fn format_and_sync_window_title_updates_only_on_change() {
        assert_eq!(
            format_window_title("Untitled", false, "Wooly Paint"),
            "Untitled — Wooly Paint"
        );
        assert_eq!(
            format_window_title("sketch.ora", true, "Wooly Paint"),
            "• sketch.ora — Wooly Paint"
        );
        let ctx = egui::Context::default();
        let mut last = String::new();
        sync_window_title(&ctx, &mut last, "doc.wdoc", true, "Wooly Docs");
        assert_eq!(last, "• doc.wdoc — Wooly Docs");
        disable_ui_zoom_with_keyboard(&ctx);
        assert!(!ctx.options(|o| o.zoom_with_keyboard));
    }
}
