//! Reusable Wooly UI widgets (flat, neutral-monochrome, hairline-bordered).

use crate::icons::IconProvider;
use crate::theme::ThemeColors;
use egui::emath::GuiRounding as _;
use egui::{Color32, CornerRadius, Frame, Response, Sense, Stroke, TextureHandle, Ui, Vec2};
use std::sync::Arc;

pub const ICON_BTN: f32 = 28.0;
pub const ICON_PX: f32 = 16.0;
pub const ICON_BTN_COMPACT: f32 = 24.0;
pub const ICON_PX_COMPACT: f32 = 14.0;
pub const WINDOW_CONTROL_W: f32 = 34.0;
pub const WINDOW_CONTROL_H: f32 = 26.0;
pub const WINDOW_CONTROL_SPACING: f32 = 2.0;

/// Maximum rendered width of a tab title before truncating with `"…"`.
pub const MAX_TAB_TITLE_WIDTH: f32 = 180.0;

/// Semantic role for a standard Wooly modal / form action button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Danger,
}

fn primary_pressed_fill(theme: &ThemeColors) -> Color32 {
    if theme.dark {
        theme.accent.gamma_multiply(0.88)
    } else {
        theme.icon_active_fg
    }
}

/// Standard Wooly modal & dialog action button (`72×28` minimum, `14px` horizontal padding,
/// `13pt`, `6px` radius) returning its full [`Response`].
pub fn action_button_response(
    ui: &mut Ui,
    theme: &ThemeColors,
    label: impl Into<String>,
    kind: ButtonKind,
) -> Response {
    let label = label.into();
    let enabled = ui.is_enabled();
    let font = egui::FontId::proportional(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.clone(), font, theme.text_primary);
    let size = Vec2::new(
        (galley.size().x + 28.0).max(72.0),
        (galley.size().y + 8.0).max(28.0),
    );
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label.as_str()));

    if ui.is_rect_visible(rect) {
        let hovered = enabled && response.hovered();
        let pressed = enabled && response.is_pointer_button_down_on();
        let focused = enabled && response.has_focus();

        let (fill, stroke, text_color) = match kind {
            ButtonKind::Primary => {
                let fill = if pressed {
                    primary_pressed_fill(theme)
                } else if hovered {
                    theme.accent_hover
                } else {
                    theme.accent
                };
                let text = if theme.dark {
                    theme.bg_base
                } else {
                    Color32::WHITE
                };
                (fill, Stroke::NONE, text)
            }
            ButtonKind::Secondary => {
                let (fill, border) = if pressed {
                    (theme.bg_active, theme.focus_ring)
                } else if hovered {
                    (theme.bg_hover, theme.border_strong)
                } else {
                    (theme.bg_elevated, theme.border_strong)
                };
                (fill, Stroke::new(1.0, border), theme.text_primary)
            }
            ButtonKind::Danger => {
                let fill = if pressed {
                    theme.danger
                } else if hovered {
                    theme.danger_hover
                } else {
                    theme.danger_fill
                };
                (fill, Stroke::NONE, Color32::WHITE)
            }
        };

        let radius = CornerRadius::same(6);
        ui.painter().rect_filled(rect, radius, fill);
        if focused {
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.5, theme.focus_ring),
                egui::StrokeKind::Inside,
            );
        } else if stroke != Stroke::NONE {
            ui.painter()
                .rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
        }
        ui.painter().galley_with_override_text_color(
            rect.center() - galley.size() * 0.5,
            galley,
            text_color,
        );
    }

    response
}

/// Standard Wooly modal & dialog action button (`72×28` minimum, `13pt`, `6px` radius).
pub fn action_button(
    ui: &mut Ui,
    theme: &ThemeColors,
    label: impl Into<String>,
    kind: ButtonKind,
) -> bool {
    action_button_response(ui, theme, label, kind).clicked()
}

/// Compact `22px`-tall inline toolbar / inspector action pill (not for modal footers),
/// returning its full [`Response`].
pub fn toolbar_action_button_response(
    ui: &mut Ui,
    theme: &ThemeColors,
    label: &str,
    primary: bool,
) -> Response {
    let enabled = ui.is_enabled();
    let font = egui::FontId::proportional(11.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, theme.text_primary);
    let w = (galley.size().x + 16.0).max(40.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));

    if ui.is_rect_visible(rect) {
        let hovered = enabled && resp.hovered();
        let pressed = enabled && resp.is_pointer_button_down_on();
        let focused = enabled && resp.has_focus();

        let fill = if primary {
            if pressed {
                primary_pressed_fill(theme)
            } else if hovered {
                theme.accent_hover
            } else {
                theme.accent
            }
        } else if pressed {
            theme.bg_active
        } else if hovered {
            theme.bg_hover
        } else {
            theme.bg_elevated
        };
        let radius = CornerRadius::same(5);
        ui.painter().rect_filled(rect, radius, fill);
        if focused {
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.5, theme.focus_ring),
                egui::StrokeKind::Inside,
            );
        } else if !primary {
            let border = if pressed {
                theme.focus_ring
            } else if hovered {
                theme.border_strong
            } else {
                theme.border_subtle
            };
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, border),
                egui::StrokeKind::Inside,
            );
        }
        let text_color = if primary {
            if theme.dark {
                theme.bg_base
            } else {
                Color32::WHITE
            }
        } else if hovered || pressed {
            theme.text_primary
        } else {
            theme.text_secondary
        };
        ui.painter().galley_with_override_text_color(
            rect.center() - galley.size() * 0.5,
            galley,
            text_color,
        );
    }

    resp
}

/// Compact `22px`-tall inline toolbar / inspector action pill (not for modal footers).
pub fn toolbar_action_button(
    ui: &mut Ui,
    theme: &ThemeColors,
    label: &str,
    primary: bool,
) -> bool {
    toolbar_action_button_response(ui, theme, label, primary).clicked()
}

/// Compact `24×24` text toggle button matching [`icon_button_compact`] styling, focus ring,
/// and accessibility metadata (ideal for compact Find/filter toggles such as `"Aa"` or `"W"`).
pub fn text_toggle_button_compact(
    ui: &mut Ui,
    theme: &ThemeColors,
    label: &str,
    active: bool,
    tooltip: &str,
) -> Response {
    let enabled = ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(ICON_BTN_COMPACT), Sense::click());
    let fill = if !enabled {
        Color32::TRANSPARENT
    } else if response.is_pointer_button_down_on() {
        theme.bg_active
    } else if active {
        theme.icon_active_bg
    } else if response.hovered() {
        theme.bg_hover
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), fill);
    }
    if active && enabled {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.0, theme.border_strong),
            egui::StrokeKind::Inside,
        );
    }
    if enabled && response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.5, theme.focus_ring),
            egui::StrokeKind::Inside,
        );
    }
    let text_color = if !enabled {
        theme.text_secondary
    } else if active {
        theme.icon_active_fg
    } else if response.hovered() {
        theme.text_primary
    } else {
        theme.text_secondary
    };
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        egui::FontId::proportional(11.0),
        text_color,
    );
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, text_color);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, active, tooltip));
    hover_tooltip(response, tooltip)
}

/// Standard `28×28` Wooly icon button (`16px` glyph).
pub fn icon_button<K: Copy, P: IconProvider<K>>(
    ui: &mut Ui,
    atlas: &mut P,
    theme: &ThemeColors,
    icon: K,
    active: bool,
    tooltip: &str,
) -> Response {
    let handle = atlas.texture(ui.ctx(), icon);
    icon_button_tex(ui, &handle, theme, active, tooltip)
}

/// Compact `24×24` Wooly toolbar icon button (`14px` glyph).
pub fn icon_button_compact<K: Copy, P: IconProvider<K>>(
    ui: &mut Ui,
    atlas: &mut P,
    theme: &ThemeColors,
    icon: K,
    active: bool,
    tooltip: &str,
) -> Response {
    let handle = atlas.texture(ui.ctx(), icon);
    icon_button_compact_tex(ui, &handle, theme, active, tooltip)
}

/// Compact `24×24` Wooly toolbar icon button whose tooltip is computed lazily on hover.
pub fn icon_button_compact_lazy<K: Copy, P: IconProvider<K>>(
    ui: &mut Ui,
    atlas: &mut P,
    theme: &ThemeColors,
    icon: K,
    active: bool,
    tooltip: impl FnOnce() -> String,
) -> Response {
    let handle = atlas.texture(ui.ctx(), icon);
    icon_button_compact_lazy_tex(ui, &handle, theme, active, tooltip)
}

/// Standard `28×28` icon button backed directly by a [`TextureHandle`].
pub fn icon_button_tex(
    ui: &mut Ui,
    texture: &TextureHandle,
    theme: &ThemeColors,
    active: bool,
    tooltip: &str,
) -> Response {
    let enabled = ui.is_enabled();
    let response = icon_button_paint(ui, texture, theme, active, ICON_BTN, ICON_PX);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, active, tooltip));
    hover_tooltip(response, tooltip)
}

/// Compact `24×24` icon button backed directly by a [`TextureHandle`].
pub fn icon_button_compact_tex(
    ui: &mut Ui,
    texture: &TextureHandle,
    theme: &ThemeColors,
    active: bool,
    tooltip: &str,
) -> Response {
    let enabled = ui.is_enabled();
    let response = icon_button_paint(ui, texture, theme, active, ICON_BTN_COMPACT, ICON_PX_COMPACT);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, active, tooltip));
    hover_tooltip(response, tooltip)
}

/// Compact `24×24` icon button backed directly by a [`TextureHandle`] with lazy tooltip formatting.
pub fn icon_button_compact_lazy_tex(
    ui: &mut Ui,
    texture: &TextureHandle,
    theme: &ThemeColors,
    active: bool,
    tooltip: impl FnOnce() -> String,
) -> Response {
    let enabled = ui.is_enabled();
    let response = icon_button_paint(ui, texture, theme, active, ICON_BTN_COMPACT, ICON_PX_COMPACT);
    if response.ctx.has_accesskit_node(response.id) {
        let text = tooltip();
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, enabled, active, text.as_str())
        });
        hover_tooltip(response, &text)
    } else {
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, active, ""));
        hover_tooltip_lazy(response, tooltip)
    }
}

fn icon_button_paint(
    ui: &mut Ui,
    texture: &TextureHandle,
    theme: &ThemeColors,
    active: bool,
    btn: f32,
    icon_px: f32,
) -> Response {
    let enabled = ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(btn), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = enabled && response.hovered();
        let pressed = enabled && response.is_pointer_button_down_on();
        let focused = enabled && response.has_focus();

        let fill = if pressed {
            theme.bg_active
        } else if active {
            theme.icon_active_bg
        } else if hovered {
            theme.bg_hover
        } else {
            Color32::TRANSPARENT
        };
        let radius = CornerRadius::same(6);
        if fill != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, radius, fill);
        }
        if focused {
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.5, theme.focus_ring),
                egui::StrokeKind::Inside,
            );
        } else if active {
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, theme.border_strong),
                egui::StrokeKind::Inside,
            );
        }
        let tint = if !enabled {
            theme.text_secondary
        } else if active {
            theme.icon_active_fg
        } else if hovered || pressed {
            theme.text_primary
        } else {
            theme.text_secondary
        };
        let icon_rect = egui::Rect::from_center_size(rect.center(), Vec2::splat(icon_px))
            .round_to_pixels(ui.pixels_per_point());
        ui.painter().image(
            texture.id(),
            icon_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            tint,
        );
    }
    response
}

fn describe_for_accessibility(ctx: &egui::Context, id: egui::Id, text: &str) {
    if ctx.has_accesskit_node(id) {
        ctx.accesskit_node_builder(id, |node| {
            if node.description().is_none() {
                node.set_description(text);
            }
            if node.role() != egui::accesskit::Role::Label
                && node.labelled_by().is_empty()
                && node.label().is_none_or(str::is_empty)
            {
                node.set_label(text);
            }
        });
    }
}

/// Hover tooltip that mirrors egui's `on_hover_text` accessibility metadata without
/// converting `&str` into an owned `WidgetText` on every frame.
pub fn hover_tooltip(response: Response, text: &str) -> Response {
    describe_for_accessibility(&response.ctx, response.id, text);
    response.on_hover_ui(|ui| {
        ui.set_max_width(ui.spacing().tooltip_width);
        ui.add(egui::Label::new(text));
    })
}

/// Hover tooltip whose text is only formatted when hovered (or when an accessibility
/// node needs a description).
pub fn hover_tooltip_lazy(response: Response, text: impl FnOnce() -> String) -> Response {
    if response.ctx.has_accesskit_node(response.id) {
        let text = text();
        describe_for_accessibility(&response.ctx, response.id, &text);
        return response.on_hover_ui(move |ui| {
            ui.set_max_width(ui.spacing().tooltip_width);
            ui.add(egui::Label::new(text));
        });
    }
    response.on_hover_ui(|ui| {
        ui.set_max_width(ui.spacing().tooltip_width);
        ui.add(egui::Label::new(text()));
    })
}

fn paint_segmented_pills(
    ui: &mut Ui,
    theme: &ThemeColors,
    response: &mut Response,
    pills: &[(egui::Rect, &Arc<egui::Galley>)],
    selected: &mut usize,
    selected_border: bool,
) {
    let count = pills.len();
    if count == 0 {
        return;
    }
    let enabled = ui.is_enabled();
    let mut pill_resps = Vec::with_capacity(count);
    for (i, (pill, galley)) in pills.iter().enumerate() {
        let id = response.id.with(i);
        let pill_resp = ui.interact(*pill, id, Sense::click());
        pill_resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Tab, enabled, *selected == i, galley.text())
        });
        pill_resps.push(pill_resp);
    }

    if enabled {
        for (i, pill_resp) in pill_resps.iter().enumerate() {
            if pill_resp.clicked() && *selected != i {
                *selected = i;
                response.mark_changed();
            }
        }
        if count > 1 {
            if let Some(focused_idx) = pill_resps.iter().position(Response::has_focus) {
                let mut target_idx = None;
                ui.ctx().input_mut(|input| {
                    if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                        target_idx = Some(focused_idx.saturating_sub(1));
                    } else if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                        target_idx = Some((focused_idx + 1).min(count - 1));
                    }
                });
                if let Some(next) = target_idx {
                    if *selected != next {
                        *selected = next;
                        response.mark_changed();
                    }
                    if next != focused_idx {
                        ui.memory_mut(|m| m.request_focus(response.id.with(next)));
                    }
                }
            }
        }
    }

    for (i, ((pill, galley), pill_resp)) in pills.iter().zip(pill_resps.iter()).enumerate() {
        let is_selected = *selected == i;
        let pressed = enabled && pill_resp.is_pointer_button_down_on();
        let hovered = enabled && pill_resp.hovered();
        let focused = enabled && pill_resp.has_focus();
        let radius = CornerRadius::same(5);

        if is_selected || pressed {
            ui.painter().rect_filled(*pill, radius, theme.bg_active);
        } else if hovered {
            ui.painter().rect_filled(*pill, radius, theme.bg_hover);
        }
        if focused {
            ui.painter().rect_stroke(
                *pill,
                radius,
                Stroke::new(1.5, theme.focus_ring),
                egui::StrokeKind::Inside,
            );
        } else if is_selected && selected_border {
            ui.painter().rect_stroke(
                *pill,
                radius,
                Stroke::new(1.0, theme.border_strong),
                egui::StrokeKind::Inside,
            );
        }
        let color = if is_selected || pressed {
            theme.text_primary
        } else {
            theme.text_secondary
        };
        ui.painter().galley_with_override_text_color(
            pill.center() - galley.size() * 0.5,
            (*galley).clone(),
            color,
        );
    }
}

/// Auto-sized horizontal segmented control (`26px` tall).
pub fn segmented_control(
    ui: &mut Ui,
    theme: &ThemeColors,
    labels: &[&str],
    selected: &mut usize,
) -> Response {
    let height = 26.0;
    if labels.is_empty() {
        let (_rect, response) = ui.allocate_exact_size(Vec2::new(4.0, height), Sense::hover());
        return response;
    }
    let mut total_w = 4.0;
    let font_id = egui::FontId::proportional(12.0);
    let mut galleys = Vec::with_capacity(labels.len());
    let mut widths = Vec::with_capacity(labels.len());
    for label in labels {
        let g = ui.painter().layout_no_wrap(
            (*label).to_owned(),
            font_id.clone(),
            theme.text_primary,
        );
        let w = (g.size().x + 16.0).max(36.0);
        galleys.push(g);
        widths.push(w);
        total_w += w;
    }
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(total_w, height), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(6), theme.bg_elevated);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, theme.border_subtle),
        egui::StrokeKind::Inside,
    );
    let mut x = rect.left() + 2.0;
    let pills: Vec<(egui::Rect, &Arc<egui::Galley>)> = widths
        .iter()
        .zip(galleys.iter())
        .map(|(width, galley)| {
            let pill = egui::Rect::from_min_size(
                egui::pos2(x, rect.top() + 2.0),
                Vec2::new(*width, height - 4.0),
            );
            x += *width;
            (pill, galley)
        })
        .collect();
    paint_segmented_pills(ui, theme, &mut response, &pills, selected, false);
    response
}

/// Full-width horizontal segmented control (`28px` tall, equal-width pills).
pub fn segmented_control_full_width(
    ui: &mut Ui,
    theme: &ThemeColors,
    labels: &[&str],
    selected: &mut usize,
) -> Response {
    let height = 28.0;
    if labels.is_empty() {
        let width = ui.available_width().floor().max(0.0);
        let (_rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        return response;
    }
    let count = labels.len();
    let width = ui.available_width().floor().max(count as f32 * 36.0);
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(6), theme.bg_elevated);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, theme.border_subtle),
        egui::StrokeKind::Inside,
    );
    let font_id = egui::FontId::proportional(12.0);
    let galleys: Vec<Arc<egui::Galley>> = labels
        .iter()
        .map(|label| {
            ui.painter().layout_no_wrap(
                (*label).to_owned(),
                font_id.clone(),
                theme.text_primary,
            )
        })
        .collect();
    let inner_w = (rect.width() - 4.0).max(0.0);
    let seg_w = inner_w / count as f32;
    let pills: Vec<(egui::Rect, &Arc<egui::Galley>)> = (0..count)
        .map(|i| {
            let x0 = rect.left() + 2.0 + seg_w * i as f32;
            let x1 = if i + 1 == count {
                rect.right() - 2.0
            } else {
                x0 + seg_w
            };
            let pill = egui::Rect::from_min_max(
                egui::pos2(x0, rect.top() + 2.0),
                egui::pos2(x1, rect.bottom() - 2.0),
            );
            (pill, &galleys[i])
        })
        .collect();
    paint_segmented_pills(ui, theme, &mut response, &pills, selected, true);
    response
}

/// Wooly integer slider (`4px` track, `10px`/`11px` circular thumb with surface halo).
pub fn slider(
    ui: &mut Ui,
    theme: &ThemeColors,
    value: &mut i32,
    min: i32,
    max: i32,
    width: f32,
) -> Response {
    let enabled = ui.is_enabled();
    let w = width.max(32.0);
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(w, 18.0), Sense::click_and_drag());
    let pad = 5.5;
    let usable_left = rect.left() + pad;
    let usable_right = (rect.right() - pad).max(usable_left + 1.0);
    let usable_w = usable_right - usable_left;

    let min64 = i64::from(min);
    let max64 = i64::from(max);
    let range64 = max64.saturating_sub(min64);

    if enabled
        && (response.is_pointer_button_down_on() || response.dragged() || response.clicked())
        && range64 > 0
    {
        if let Some(pos) = response.interact_pointer_pos() {
            let t = (f64::from(pos.x - usable_left) / f64::from(usable_w)).clamp(0.0, 1.0);
            let next64 = (min64 as f64 + t * range64 as f64).round() as i64;
            let next = next64.clamp(min64, max64) as i32;
            if next != *value {
                *value = next;
                response.mark_changed();
            }
        }
    }

    if enabled && response.has_focus() && range64 > 0 {
        let page_step = (range64 / 10).max(1);
        let mut next64 = i64::from(*value);
        ui.ctx().input_mut(|input| {
            if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)
                || input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)
            {
                next64 = next64.saturating_sub(1).clamp(min64, max64);
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)
                || input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)
            {
                next64 = next64.saturating_add(1).clamp(min64, max64);
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::PageDown) {
                next64 = next64.saturating_sub(page_step).clamp(min64, max64);
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::PageUp) {
                next64 = next64.saturating_add(page_step).clamp(min64, max64);
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::Home) {
                next64 = min64;
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::End) {
                next64 = max64;
            }
        });
        let next = next64 as i32;
        if next != *value {
            *value = next;
            response.mark_changed();
        }
    }

    response.widget_info(|| egui::WidgetInfo::slider(enabled, f64::from(*value), ""));
    response.ctx.accesskit_node_builder(response.id, |node| {
        node.set_min_numeric_value(min64 as f64);
        node.set_max_numeric_value(max64 as f64);
        node.set_numeric_value(f64::from(*value));
        node.set_numeric_value_step(1.0);
    });

    if ui.is_rect_visible(rect) {
        let t = if range64 > 0 {
            ((i64::from(*value) - min64) as f64 / range64 as f64).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let cy = rect.center().y;
        let track = egui::Rect::from_min_max(
            egui::pos2(rect.left(), cy - 2.0),
            egui::pos2(rect.right(), cy + 2.0),
        );
        ui.painter()
            .rect_filled(track, CornerRadius::same(2), theme.bg_elevated);
        ui.painter().rect_stroke(
            track,
            CornerRadius::same(2),
            Stroke::new(1.0, theme.border_subtle),
            egui::StrokeKind::Inside,
        );

        let thumb_x = usable_left + t * usable_w;
        let filled = egui::Rect::from_min_max(
            egui::pos2(rect.left(), cy - 2.0),
            egui::pos2(thumb_x.max(rect.left() + 2.0), cy + 2.0),
        );
        ui.painter()
            .rect_filled(filled, CornerRadius::same(2), theme.text_secondary);

        let active_thumb =
            enabled && (response.hovered() || response.dragged() || response.has_focus());
        let thumb_r = if active_thumb { 5.5 } else { 5.0 };
        let center = egui::pos2(thumb_x, cy);
        ui.painter()
            .circle_filled(center, thumb_r + 1.5, theme.bg_surface);
        ui.painter()
            .circle_filled(center, thumb_r, theme.text_primary);
        if enabled && response.has_focus() {
            ui.painter()
                .circle_stroke(center, thumb_r + 2.0, Stroke::new(1.5, theme.focus_ring));
        }
    }
    response
}

/// Custom client-side decoration window caption button kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowControlKind {
    Minimize,
    Maximize,
    Close,
}

/// Vector-drawn `34×26` CSD window caption button.
pub fn window_control_button(
    ui: &mut Ui,
    theme: &ThemeColors,
    kind: WindowControlKind,
    is_maximized: bool,
) -> Response {
    let enabled = ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(WINDOW_CONTROL_W, WINDOW_CONTROL_H),
        Sense::click(),
    );
    let tooltip = match kind {
        WindowControlKind::Minimize => "Minimize",
        WindowControlKind::Maximize => {
            if is_maximized {
                "Restore"
            } else {
                "Maximize"
            }
        }
        WindowControlKind::Close => "Close",
    };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tooltip));

    if ui.is_rect_visible(rect) {
        let hovered = enabled && response.hovered();
        let pressed = enabled && response.is_pointer_button_down_on();
        let focused = enabled && response.has_focus();

        let fill = if pressed {
            if kind == WindowControlKind::Close {
                theme.danger_hover
            } else {
                theme.bg_active
            }
        } else if hovered {
            if kind == WindowControlKind::Close {
                theme.danger_fill
            } else {
                theme.bg_hover
            }
        } else {
            Color32::TRANSPARENT
        };
        let radius = CornerRadius::same(5);
        if fill != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, radius, fill);
        }
        if focused {
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.5, theme.focus_ring),
                egui::StrokeKind::Inside,
            );
        }
        let fg = if (hovered || pressed) && kind == WindowControlKind::Close {
            Color32::WHITE
        } else if hovered || pressed {
            theme.text_primary
        } else {
            theme.text_secondary
        };
        let stroke = Stroke::new(1.2, fg);
        let ppp = ui.pixels_per_point();
        let c = rect.center().round_to_pixels(ppp);
        match kind {
            WindowControlKind::Minimize => {
                ui.painter().line_segment(
                    [
                        egui::pos2(c.x - 5.0, c.y + 1.0).round_to_pixels(ppp),
                        egui::pos2(c.x + 5.0, c.y + 1.0).round_to_pixels(ppp),
                    ],
                    stroke,
                );
            }
            WindowControlKind::Maximize => {
                if is_maximized {
                    let back = egui::Rect::from_center_size(
                        egui::pos2(c.x + 1.5, c.y - 1.5),
                        Vec2::splat(7.0),
                    )
                    .round_to_pixels(ppp);
                    let front = egui::Rect::from_center_size(
                        egui::pos2(c.x - 1.0, c.y + 1.0),
                        Vec2::splat(7.0),
                    )
                    .round_to_pixels(ppp);
                    ui.painter().line_segment(
                        [
                            egui::pos2(back.left(), back.top()),
                            egui::pos2(back.right(), back.top()),
                        ],
                        stroke,
                    );
                    ui.painter().line_segment(
                        [
                            egui::pos2(back.right(), back.top()),
                            egui::pos2(back.right(), back.bottom()),
                        ],
                        stroke,
                    );
                    ui.painter().rect_stroke(
                        front,
                        CornerRadius::ZERO,
                        stroke,
                        egui::StrokeKind::Middle,
                    );
                } else {
                    let box_rect =
                        egui::Rect::from_center_size(c, Vec2::splat(9.0)).round_to_pixels(ppp);
                    ui.painter().rect_stroke(
                        box_rect,
                        CornerRadius::ZERO,
                        stroke,
                        egui::StrokeKind::Middle,
                    );
                }
            }
            WindowControlKind::Close => {
                ui.painter().line_segment(
                    [
                        egui::pos2(c.x - 4.5, c.y - 4.5).round_to_pixels(ppp),
                        egui::pos2(c.x + 4.5, c.y + 4.5).round_to_pixels(ppp),
                    ],
                    stroke,
                );
                ui.painter().line_segment(
                    [
                        egui::pos2(c.x + 4.5, c.y - 4.5).round_to_pixels(ppp),
                        egui::pos2(c.x - 4.5, c.y + 4.5).round_to_pixels(ppp),
                    ],
                    stroke,
                );
            }
        }
    }
    hover_tooltip(response, tooltip)
}

/// Configuration for rendering a document tab pill via [`tab_pill_item`].
#[derive(Clone, Copy, Debug)]
pub struct TabPill<'a> {
    pub title: &'a str,
    pub active: bool,
    pub modified: bool,
    pub max_title_width: f32,
}

impl<'a> TabPill<'a> {
    pub const fn new(title: &'a str) -> Self {
        Self {
            title,
            active: false,
            modified: false,
            max_title_width: MAX_TAB_TITLE_WIDTH,
        }
    }

    pub const fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub const fn modified(mut self, modified: bool) -> Self {
        self.modified = modified;
        self
    }

    pub const fn max_title_width(mut self, width: f32) -> Self {
        self.max_title_width = width;
        self
    }
}

/// Outcome returned by [`tab_pill_item`] and [`tab_pill_item_tex`].
pub struct TabPillResponse {
    pub response: Response,
    pub close_clicked: bool,
    pub middle_clicked: bool,
}

fn layout_truncated_tab_title(
    painter: &egui::Painter,
    title: &str,
    font_id: egui::FontId,
    color: Color32,
    max_width: f32,
) -> Arc<egui::Galley> {
    let full = painter.layout_no_wrap(title.to_owned(), font_id.clone(), color);
    if !max_width.is_finite() || max_width <= 0.0 || full.size().x <= max_width {
        return full;
    }
    let chars: Vec<(usize, char)> = title.char_indices().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let byte_end = if mid == chars.len() {
            title.len()
        } else {
            chars[mid].0
        };
        let candidate = format!("{}…", &title[..byte_end]);
        let g = painter.layout_no_wrap(candidate, font_id.clone(), color);
        if g.size().x <= max_width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let byte_end = if lo == chars.len() {
        title.len()
    } else {
        chars[lo].0
    };
    let truncated = format!("{}…", title[..byte_end].trim_end());
    painter.layout_no_wrap(truncated, font_id, color)
}

/// Document tab pill (`26px` tall) configured via [`TabPill`] and an [`IconProvider`].
pub fn tab_pill_item<K: Copy, P: IconProvider<K>>(
    ui: &mut Ui,
    atlas: &mut P,
    file_icon: K,
    close_icon: K,
    theme: &ThemeColors,
    pill: TabPill<'_>,
    tooltip: impl FnOnce() -> String,
) -> TabPillResponse {
    let file_tex = atlas.texture(ui.ctx(), file_icon);
    let close_tex = atlas.texture(ui.ctx(), close_icon);
    tab_pill_item_tex(ui, &file_tex, &close_tex, theme, pill, tooltip)
}

/// Document tab pill (`26px` tall) backed directly by icon [`TextureHandle`]s.
pub fn tab_pill_item_tex(
    ui: &mut Ui,
    file_icon: &TextureHandle,
    close_icon: &TextureHandle,
    theme: &ThemeColors,
    pill: TabPill<'_>,
    tooltip: impl FnOnce() -> String,
) -> TabPillResponse {
    let enabled = ui.is_enabled();
    let text_color = if pill.active {
        theme.text_primary
    } else {
        theme.text_secondary
    };
    let galley = layout_truncated_tab_title(
        ui.painter(),
        pill.title,
        egui::FontId::proportional(12.0),
        text_color,
        pill.max_title_width,
    );
    let icon_px = 13.0;
    let close_hit = 16.0;
    let close_pad = 5.0;
    let dot_w = if pill.modified { 8.0 } else { 0.0 };
    let width = 8.0 + icon_px + 6.0 + galley.size().x + dot_w + close_pad + close_hit + close_pad;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click_and_drag());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Tab, enabled, pill.active, pill.title)
    });

    // Allocate the close button BEFORE painting so hover & click/drag overlap cleanly:
    // sloppy drags starting over `×` never leak to the tab pill, and hovering `×` keeps
    // the tab pill's hover background lit without flicker.
    let close_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - close_pad - close_hit * 0.5, rect.center().y),
        Vec2::splat(close_hit),
    );
    let close_id = response.id.with("close");
    let close_resp = ui.interact(close_rect, close_id, Sense::click_and_drag());
    close_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, "Close tab"));

    if ui.is_rect_visible(rect) {
        let pill_hovered = enabled && (response.hovered() || close_resp.hovered());
        let pill_focused = enabled && response.has_focus();
        let fill = if pill.active {
            theme.bg_active
        } else if pill_hovered {
            theme.bg_hover
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), fill);
        }
        if pill_focused {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(1.5, theme.focus_ring),
                egui::StrokeKind::Inside,
            );
        }
        let icon_uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        let ppp = ui.pixels_per_point();
        let icon_tint = if pill.active || pill_hovered {
            theme.text_secondary
        } else {
            theme.text_muted
        };
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 8.0 + icon_px * 0.5, rect.center().y),
            Vec2::splat(icon_px),
        )
        .round_to_pixels(ppp);
        ui.painter()
            .image(file_icon.id(), icon_rect, icon_uv, icon_tint);
        let text_x = icon_rect.right() + 6.0;
        ui.painter().galley(
            egui::pos2(text_x, rect.center().y - galley.size().y * 0.5),
            galley.clone(),
            text_color,
        );
        if pill.modified {
            ui.painter().text(
                egui::pos2(text_x + galley.size().x + 3.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                "•",
                egui::FontId::proportional(11.0),
                theme.text_muted,
            );
        }
        let close_hovered = enabled && close_resp.hovered();
        let close_pressed = enabled && close_resp.is_pointer_button_down_on();
        let close_focused = enabled && close_resp.has_focus();
        let show_close = pill.active || pill_hovered || close_focused;
        if show_close {
            if close_pressed {
                ui.painter()
                    .rect_filled(close_rect, CornerRadius::same(4), theme.bg_active);
            } else if close_hovered {
                ui.painter()
                    .rect_filled(close_rect, CornerRadius::same(4), theme.icon_active_bg);
            }
            if close_focused {
                ui.painter().rect_stroke(
                    close_rect,
                    CornerRadius::same(4),
                    Stroke::new(1.5, theme.focus_ring),
                    egui::StrokeKind::Inside,
                );
            }
            let close_tint = if close_hovered || close_pressed {
                theme.text_primary
            } else {
                theme.text_muted
            };
            let paint_rect = egui::Rect::from_center_size(close_rect.center(), Vec2::splat(10.0))
                .round_to_pixels(ppp);
            ui.painter()
                .image(close_icon.id(), paint_rect, icon_uv, close_tint);
        }
    }

    let close_clicked = close_resp.clicked() || close_resp.middle_clicked();
    let middle_clicked = response.middle_clicked() || close_resp.middle_clicked();
    let _close_resp = hover_tooltip(close_resp, "Close tab");
    let response = hover_tooltip_lazy(response, tooltip);
    TabPillResponse {
        response,
        close_clicked,
        middle_clicked,
    }
}

/// Document tab pill with eager `&str` tooltip (primarily convenient for tests/galleries).
#[allow(clippy::too_many_arguments)]
pub fn tab_pill<K: Copy, P: IconProvider<K>>(
    ui: &mut Ui,
    atlas: &mut P,
    file_icon: K,
    close_icon: K,
    theme: &ThemeColors,
    title: impl Into<String>,
    tooltip: &str,
    active: bool,
    modified: bool,
) -> (Response, bool) {
    tab_pill_with_tooltip(
        ui,
        atlas,
        file_icon,
        close_icon,
        theme,
        title,
        || tooltip.to_owned(),
        active,
        modified,
    )
}

/// Document tab pill (`26px` tall) with leading icon, title, modified dot, and hover-reveal close button.
#[allow(clippy::too_many_arguments)]
pub fn tab_pill_with_tooltip<K: Copy, P: IconProvider<K>>(
    ui: &mut Ui,
    atlas: &mut P,
    file_icon: K,
    close_icon: K,
    theme: &ThemeColors,
    title: impl Into<String>,
    tooltip: impl FnOnce() -> String,
    active: bool,
    modified: bool,
) -> (Response, bool) {
    let file_tex = atlas.texture(ui.ctx(), file_icon);
    let close_tex = atlas.texture(ui.ctx(), close_icon);
    tab_pill_with_tooltip_tex(
        ui,
        &file_tex,
        &close_tex,
        theme,
        title,
        tooltip,
        active,
        modified,
    )
}

/// Document tab pill backed directly by icon [`TextureHandle`]s.
#[allow(clippy::too_many_arguments)]
pub fn tab_pill_with_tooltip_tex(
    ui: &mut Ui,
    file_icon: &TextureHandle,
    close_icon: &TextureHandle,
    theme: &ThemeColors,
    title: impl Into<String>,
    tooltip: impl FnOnce() -> String,
    active: bool,
    modified: bool,
) -> (Response, bool) {
    let title = title.into();
    let out = tab_pill_item_tex(
        ui,
        file_icon,
        close_icon,
        theme,
        TabPill::new(&title).active(active).modified(modified),
        tooltip,
    );
    (out.response, out.close_clicked)
}

/// Primary central workspace card (`bg_surface`, `1px border_strong`, `10px` radius).
pub fn workspace_card_frame(theme: &ThemeColors) -> Frame {
    Frame::new()
        .fill(theme.bg_surface)
        .stroke(Stroke::new(1.0, theme.border_strong))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::ZERO)
}

/// Outer shell panel fill (`bg_base`) with custom inner margin.
pub fn panel_frame(theme: &ThemeColors, inner_margin: egui::Margin) -> Frame {
    Frame::new()
        .fill(theme.bg_base)
        .inner_margin(inner_margin)
}

/// Subtle `1×18` vertical toolbar separator (`border_subtle`).
pub fn subtle_divider(ui: &mut Ui, theme: &ThemeColors) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, 18.0), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        Stroke::new(1.0, theme.border_subtle),
    );
}

/// Subtle inset container (`bg_surface`, `1px border_subtle`, `6px` radius, `6px` margin).
pub fn hairline_frame(theme: &ThemeColors) -> Frame {
    Frame::new()
        .fill(theme.bg_surface)
        .stroke(Stroke::new(1.0, theme.border_subtle))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::same(6))
}

/// Uppercase / compact panel section heading (`11pt`, `text_muted`, strong).
pub fn section_label(ui: &mut Ui, theme: &ThemeColors, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(11.0)
            .color(theme.text_muted)
            .strong(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons::{CoreIcon, CoreIconAtlas};
    use egui::epaint::Shape;

    fn find_text_color(shapes: &[egui::epaint::ClippedShape], text: &str) -> Option<Color32> {
        fn visit(shape: &Shape, text: &str) -> Option<Color32> {
            match shape {
                Shape::Text(text_shape) if text_shape.galley.job.text == text => {
                    text_shape.galley.job.sections.first().map(|s| s.format.color)
                }
                Shape::Vec(shapes) => shapes.iter().find_map(|s| visit(s, text)),
                _ => None,
            }
        }
        shapes.iter().find_map(|clipped| visit(&clipped.shape, text))
    }

    fn collect_texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        fn visit(shape: &Shape, out: &mut Vec<String>) {
            match shape {
                Shape::Text(text_shape) => out.push(text_shape.galley.job.text.clone()),
                Shape::Vec(shapes) => {
                    for s in shapes {
                        visit(s, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for clipped in shapes {
            visit(&clipped.shape, &mut out);
        }
        out
    }

    #[test]
    fn segmented_control_empty_labels_does_not_panic() {
        let ctx = egui::Context::default();
        let theme = ThemeColors::dark();
        let mut selected = 0usize;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = segmented_control(ui, &theme, &[], &mut selected);
            let _ = segmented_control_full_width(ui, &theme, &[], &mut selected);
        });
        out.textures_delta.clear();
        assert_eq!(selected, 0);
    }

    #[test]
    fn segmented_control_full_width_click_updates_selection() {
        let ctx = egui::Context::default();
        let theme = ThemeColors::dark();
        let mut selected = 0usize;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 80.0));
        let mut control_rect = egui::Rect::NOTHING;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let resp = segmented_control_full_width(
                    ui,
                    &theme,
                    &["One", "Two", "Three"],
                    &mut selected,
                );
                control_rect = resp.rect;
            },
        );
        out.textures_delta.clear();
        assert_eq!(selected, 0);
        let click_pos = control_rect.center();
        let mut changed = false;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(1.0),
                events: vec![
                    egui::Event::PointerMoved(click_pos),
                    egui::Event::PointerButton {
                        pos: click_pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos: click_pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| {
                let resp = segmented_control_full_width(
                    ui,
                    &theme,
                    &["One", "Two", "Three"],
                    &mut selected,
                );
                changed = resp.changed();
            },
        );
        out.textures_delta.clear();
        assert_eq!(selected, 1);
        assert!(changed);
    }

    #[test]
    fn slider_handles_full_i32_range_and_pointer_down() {
        let ctx = egui::Context::default();
        let theme = ThemeColors::dark();
        let mut value = 0i32;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 80.0));
        let mut rect = egui::Rect::NOTHING;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let resp = slider(ui, &theme, &mut value, i32::MIN, i32::MAX, 200.0);
                rect = resp.rect;
            },
        );
        out.textures_delta.clear();

        // Pointer down near right edge should update immediately without needing release.
        let right_pos = egui::pos2(rect.right() - 4.0, rect.center().y);
        let mut changed = false;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(1.0),
                events: vec![
                    egui::Event::PointerMoved(right_pos),
                    egui::Event::PointerButton {
                        pos: right_pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| {
                let resp = slider(ui, &theme, &mut value, i32::MIN, i32::MAX, 200.0);
                changed = resp.changed();
            },
        );
        out.textures_delta.clear();
        assert!(changed);
        assert_eq!(value, i32::MAX);
    }

    #[test]
    fn slider_keyboard_navigation_updates_value() {
        let ctx = egui::Context::default();
        let theme = ThemeColors::dark();
        let mut value = 50i32;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 80.0));
        let mut slider_id = egui::Id::NULL;

        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let resp = slider(ui, &theme, &mut value, 0, 100, 200.0);
                slider_id = resp.id;
            },
        );
        out.textures_delta.clear();

        ctx.memory_mut(|m| m.request_focus(slider_id));
        for (key, expected) in [
            (egui::Key::ArrowRight, 51),
            (egui::Key::ArrowLeft, 50),
            (egui::Key::PageUp, 60),
            (egui::Key::PageDown, 50),
            (egui::Key::End, 100),
            (egui::Key::Home, 0),
        ] {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events: vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |ui| {
                    let _ = slider(ui, &theme, &mut value, 0, 100, 200.0);
                },
            );
            out.textures_delta.clear();
            assert_eq!(value, expected, "after key {key:?}");
            assert!(
                ctx.memory(|m| m.has_focus(slider_id)),
                "focus should remain on slider after {key:?}"
            );
        }
    }

    #[test]
    fn tab_pill_uses_secondary_color_for_inactive_title() {
        let ctx = egui::Context::default();
        let theme = ThemeColors::dark();
        let mut atlas = CoreIconAtlas::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = tab_pill(
                ui,
                &mut atlas,
                CoreIcon::File,
                CoreIcon::Close,
                &theme,
                "inactive-tab",
                "",
                false,
                false,
            );
            let _ = tab_pill(
                ui,
                &mut atlas,
                CoreIcon::File,
                CoreIcon::Close,
                &theme,
                "active-tab",
                "",
                true,
                false,
            );
        });
        output.textures_delta.clear();
        assert_eq!(
            find_text_color(&output.shapes, "inactive-tab"),
            Some(theme.text_secondary)
        );
        assert_eq!(
            find_text_color(&output.shapes, "active-tab"),
            Some(theme.text_primary)
        );
    }

    #[test]
    fn tab_pill_truncates_long_titles_and_handles_middle_click_on_close() {
        let ctx = egui::Context::default();
        let theme = ThemeColors::dark();
        let mut atlas = CoreIconAtlas::new();
        let long_title =
            "very_long_document_name_that_would_otherwise_push_every_other_tab_off_the_strip.ora";
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500.0, 80.0));
        let mut tab_rect = egui::Rect::NOTHING;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let out = tab_pill_item(
                    ui,
                    &mut atlas,
                    CoreIcon::File,
                    CoreIcon::Close,
                    &theme,
                    TabPill::new(long_title).active(true),
                    || long_title.to_owned(),
                );
                tab_rect = out.response.rect;
            },
        );
        output.textures_delta.clear();
        let texts = collect_texts(&output.shapes);
        assert!(
            texts.iter().any(|t| t.ends_with('…')),
            "expected truncated title ending with '…', got {texts:?}"
        );
        assert!(
            tab_rect.width() <= MAX_TAB_TITLE_WIDTH + 60.0,
            "tab pill width {} exceeded capped bound",
            tab_rect.width()
        );

        // Middle-click directly over the `×` close button should report both close_clicked and middle_clicked.
        let close_pos = egui::pos2(tab_rect.right() - 13.0, tab_rect.center().y);
        let mut close_clicked = false;
        let mut middle_clicked = false;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(1.0),
                events: vec![
                    egui::Event::PointerMoved(close_pos),
                    egui::Event::PointerButton {
                        pos: close_pos,
                        button: egui::PointerButton::Middle,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos: close_pos,
                        button: egui::PointerButton::Middle,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| {
                let res = tab_pill_item(
                    ui,
                    &mut atlas,
                    CoreIcon::File,
                    CoreIcon::Close,
                    &theme,
                    TabPill::new(long_title).active(true),
                    || long_title.to_owned(),
                );
                close_clicked = res.close_clicked;
                middle_clicked = res.middle_clicked;
            },
        );
        out.textures_delta.clear();
        assert!(close_clicked, "middle-clicking over × must set close_clicked");
        assert!(middle_clicked, "middle-clicking over × must set middle_clicked");
    }

    #[test]
    fn text_toggle_button_compact_renders_and_clicks() {
        let ctx = egui::Context::default();
        let theme = ThemeColors::dark();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 60.0));
        let mut btn_rect = egui::Rect::NOTHING;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let resp = text_toggle_button_compact(ui, &theme, "Aa", false, "Match case");
                btn_rect = resp.rect;
            },
        );
        out.textures_delta.clear();
        assert_eq!(btn_rect.size(), Vec2::splat(ICON_BTN_COMPACT));

        let click = btn_rect.center();
        let mut clicked = false;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(1.0),
                events: vec![
                    egui::Event::PointerMoved(click),
                    egui::Event::PointerButton {
                        pos: click,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos: click,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| {
                clicked = text_toggle_button_compact(ui, &theme, "Aa", true, "Match case").clicked();
            },
        );
        out.textures_delta.clear();
        assert!(clicked);
    }
}
