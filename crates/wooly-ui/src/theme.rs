//! Flat, neutral-monochrome OLED-dark and crisp light palettes plus egui style application.

use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use wooly_settings::ColorTheme;

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb(
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
    )
}

/// Semantic colors for one Wooly UI appearance (OLED dark or crisp light).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ThemeColors {
    pub bg_base: Color32,
    pub bg_surface: Color32,
    pub bg_elevated: Color32,
    pub bg_hover: Color32,
    pub bg_active: Color32,
    pub border_subtle: Color32,
    pub border_strong: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub canvas_well: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub focus_ring: Color32,
    pub danger: Color32,
    pub danger_fill: Color32,
    pub danger_hover: Color32,
    pub icon_active_bg: Color32,
    pub icon_active_fg: Color32,
    pub dark: bool,
}

#[derive(Clone)]
struct FontAtlasStamp {
    pass_nr: u64,
    dark_mode: bool,
    options: egui::epaint::TextOptions,
    pixels_per_point_bits: u32,
    definitions_ptr: usize,
    definitions_hash: u64,
    max_fill_ratio: f32,
    epoch: u64,
}

fn hash_font_definitions(defs: &egui::FontDefinitions) -> u64 {
    let mut hasher = DefaultHasher::new();
    defs.font_data.len().hash(&mut hasher);
    for (name, data) in &defs.font_data {
        name.hash(&mut hasher);
        (*data.font).as_ref().len().hash(&mut hasher);
        data.index.hash(&mut hasher);
        data.tweak.scale.to_bits().hash(&mut hasher);
        data.tweak.y_offset_factor.to_bits().hash(&mut hasher);
        data.tweak.y_offset.to_bits().hash(&mut hasher);
    }
    defs.families.len().hash(&mut hasher);
    for (family, names) in &defs.families {
        family.hash(&mut hasher);
        names.hash(&mut hasher);
    }
    hasher.finish()
}

/// Monotonic epoch that bumps whenever egui's font glyph atlas is reset or
/// invalidated (e.g. Dark↔Light theme switch, DPI change, font reload, or
/// over 80% atlas clear). Any `Arc<egui::Galley>` cached across frames must key on
/// this epoch so it never renders stale UV coordinates into a rebuilt atlas.
pub fn font_atlas_epoch(ctx: &egui::Context) -> u64 {
    let id = egui::Id::unique("wooly_font_atlas_epoch");
    let pass_nr = ctx.cumulative_pass_nr();
    let dark_mode = ctx.global_style().visuals.dark_mode;
    let pixels_per_point_bits = ctx.pixels_per_point().to_bits();

    if let Some(epoch) = ctx.data(|d| {
        d.get_temp::<FontAtlasStamp>(id)
            .filter(|stamp| {
                stamp.pass_nr == pass_nr
                    && stamp.dark_mode == dark_mode
                    && stamp.pixels_per_point_bits == pixels_per_point_bits
            })
            .map(|stamp| stamp.epoch)
    }) {
        return epoch;
    }

    let (options, fill_ratio, definitions_ptr, definitions_hash) = ctx.fonts(|fonts| {
        let defs = fonts.definitions();
        (
            *fonts.options(),
            fonts.font_atlas_fill_ratio(),
            defs as *const egui::FontDefinitions as usize,
            hash_font_definitions(defs),
        )
    });

    ctx.data_mut(|d| {
        let stamp = d.get_temp_mut_or_insert_with(id, || FontAtlasStamp {
            pass_nr,
            dark_mode,
            options,
            pixels_per_point_bits,
            definitions_ptr,
            definitions_hash,
            max_fill_ratio: fill_ratio,
            epoch: 1,
        });
        let invalidated = stamp.dark_mode != dark_mode
            || stamp.options != options
            || stamp.pixels_per_point_bits != pixels_per_point_bits
            || stamp.definitions_ptr != definitions_ptr
            || stamp.definitions_hash != definitions_hash
            || fill_ratio + 1e-6 < stamp.max_fill_ratio;
        if invalidated {
            stamp.epoch = stamp.epoch.wrapping_add(1);
            stamp.dark_mode = dark_mode;
            stamp.options = options;
            stamp.pixels_per_point_bits = pixels_per_point_bits;
            stamp.definitions_ptr = definitions_ptr;
            stamp.definitions_hash = definitions_hash;
            stamp.max_fill_ratio = fill_ratio;
        } else {
            stamp.max_fill_ratio = stamp.max_fill_ratio.max(fill_ratio);
        }
        stamp.pass_nr = pass_nr;
        stamp.epoch
    })
}

impl ThemeColors {
    pub const DARK: Self = Self::dark();
    pub const LIGHT: Self = Self::light();

    pub const fn dark() -> Self {
        Self {
            bg_base: rgb(0x090909),
            bg_surface: rgb(0x111111),
            bg_elevated: rgb(0x181818),
            bg_hover: rgb(0x1f1f1f),
            bg_active: rgb(0x242424),
            border_subtle: rgb(0x1f1f1f),
            border_strong: rgb(0x2e2e2e),
            text_primary: rgb(0xededed),
            text_secondary: rgb(0xa1a1aa),
            text_muted: rgb(0x787880),
            canvas_well: rgb(0x0c0c0c),
            accent: rgb(0xe5e5e5),
            accent_hover: rgb(0xffffff),
            focus_ring: rgb(0x52525b),
            danger: rgb(0xef4444),
            danger_fill: rgb(0xdc2626),
            danger_hover: rgb(0xb91c1c),
            icon_active_bg: rgb(0x2a2a2a),
            icon_active_fg: rgb(0xffffff),
            dark: true,
        }
    }

    pub const fn light() -> Self {
        Self {
            bg_base: rgb(0xf5f5f5),
            bg_surface: rgb(0xffffff),
            bg_elevated: rgb(0xebebeb),
            bg_hover: rgb(0xe6e6e6),
            bg_active: rgb(0xdcdce0),
            border_subtle: rgb(0xe4e4e7),
            border_strong: rgb(0xd4d4d8),
            text_primary: rgb(0x18181b),
            text_secondary: rgb(0x52525b),
            text_muted: rgb(0x6e6e77),
            canvas_well: rgb(0xececef),
            accent: rgb(0x18181b),
            accent_hover: rgb(0x27272a),
            focus_ring: rgb(0x52525b),
            danger: rgb(0xdc2626),
            danger_fill: rgb(0xdc2626),
            danger_hover: rgb(0xb91c1c),
            icon_active_bg: rgb(0xd4d4d8),
            icon_active_fg: rgb(0x09090b),
            dark: false,
        }
    }
}

/// Resolve a [`ColorTheme`] preference against the OS system theme (defaulting to Dark when unknown).
pub fn resolve_theme(ctx: &egui::Context, pref: ColorTheme) -> ThemeColors {
    match pref {
        ColorTheme::Light => ThemeColors::LIGHT,
        ColorTheme::Dark => ThemeColors::DARK,
        ColorTheme::System => {
            if ctx.system_theme() == Some(egui::Theme::Light) {
                ThemeColors::LIGHT
            } else {
                ThemeColors::DARK
            }
        }
    }
}

/// Apply flat, hairline-bordered Wooly UI visuals: 6px widgets, 10px windows, 1px hairlines, no shadows.
pub fn apply_theme(ctx: &egui::Context, theme: &ThemeColors) {
    let mut visuals = if theme.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.override_text_color = Some(theme.text_primary);
    visuals.weak_text_color = Some(theme.text_secondary);
    visuals.hyperlink_color = theme.accent;
    visuals.faint_bg_color = theme.bg_elevated;
    visuals.extreme_bg_color = theme.bg_elevated;
    visuals.text_edit_bg_color = Some(theme.bg_elevated);
    visuals.warn_fg_color = theme.danger;
    visuals.error_fg_color = theme.danger;
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.window_shadow = egui::Shadow::NONE;
    visuals.window_fill = theme.bg_surface;
    visuals.window_stroke = Stroke::new(1.0, theme.border_strong);
    visuals.menu_corner_radius = CornerRadius::same(6);
    visuals.panel_fill = theme.bg_base;
    visuals.popup_shadow = egui::Shadow::NONE;
    visuals.selection.bg_fill = theme.bg_active;
    visuals.selection.stroke = Stroke::new(1.0, theme.accent);

    let widget_radius = CornerRadius::same(6);
    let hairline = Stroke::new(1.0, theme.border_subtle);
    visuals.widgets.noninteractive.bg_fill = theme.bg_surface;
    visuals.widgets.noninteractive.weak_bg_fill = theme.bg_surface;
    visuals.widgets.noninteractive.bg_stroke = hairline;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, theme.text_primary);
    visuals.widgets.noninteractive.corner_radius = widget_radius;

    visuals.widgets.inactive.bg_fill = theme.bg_elevated;
    visuals.widgets.inactive.weak_bg_fill = theme.bg_elevated;
    visuals.widgets.inactive.bg_stroke = hairline;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, theme.text_primary);
    visuals.widgets.inactive.corner_radius = widget_radius;

    visuals.widgets.hovered.bg_fill = theme.bg_hover;
    visuals.widgets.hovered.weak_bg_fill = theme.bg_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, theme.border_strong);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, theme.text_primary);
    visuals.widgets.hovered.corner_radius = widget_radius;

    visuals.widgets.active.bg_fill = theme.bg_active;
    visuals.widgets.active.weak_bg_fill = theme.bg_active;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, theme.focus_ring);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, theme.text_primary);
    visuals.widgets.active.corner_radius = widget_radius;

    visuals.widgets.open.bg_fill = theme.bg_active;
    visuals.widgets.open.weak_bg_fill = theme.bg_active;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, theme.border_strong);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, theme.text_primary);
    visuals.widgets.open.corner_radius = widget_radius;

    // egui keeps separate dark/light style slots selected by `ctx.theme()`. Apply the
    // Wooly UI style to both so fixed Light/Dark preferences and OS theme switches never
    // fall back to the default egui style, and align the active theme with the applied one.
    ctx.set_theme(if theme.dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(6.0, 6.0);
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
        style.spacing.window_margin = egui::Margin::same(10);
        style.spacing.menu_margin = egui::Margin::same(6);
        style.visuals = visuals.clone();
        style.text_styles.insert(
            TextStyle::Body,
            FontId::new(13.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new(13.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(11.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(16.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(12.0, FontFamily::Monospace),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relative_luminance(c: Color32) -> f64 {
        fn channel(v: u8) -> f64 {
            let s = f64::from(v) / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
    }

    fn contrast_ratio(a: Color32, b: Color32) -> f64 {
        let la = relative_luminance(a);
        let lb = relative_luminance(b);
        let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn theme_tokens_meet_contrast_targets() {
        let dark = ThemeColors::DARK;
        assert!(contrast_ratio(dark.text_secondary, dark.bg_surface) >= 7.0);
        assert!(contrast_ratio(dark.text_muted, dark.bg_surface) >= 4.3);
        assert!(contrast_ratio(dark.danger, dark.bg_surface) >= 5.0);
        assert!(contrast_ratio(Color32::WHITE, dark.danger_fill) >= 4.5);

        let light = ThemeColors::LIGHT;
        assert!(contrast_ratio(light.text_secondary, light.bg_surface) >= 7.0);
        assert!(contrast_ratio(light.text_muted, light.bg_surface) >= 4.5);
        assert!(contrast_ratio(light.danger, light.bg_surface) >= 4.5);
        assert!(contrast_ratio(Color32::WHITE, light.danger_fill) >= 4.5);
    }

    #[test]
    fn font_atlas_epoch_bumps_on_same_frame_theme_switch() {
        let ctx = egui::Context::default();
        apply_theme(&ctx, &ThemeColors::DARK);
        let mut epoch_dark = 0;
        let mut epoch_light_same_pass = 0;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            epoch_dark = font_atlas_epoch(ui.ctx());
            apply_theme(ui.ctx(), &ThemeColors::LIGHT);
            epoch_light_same_pass = font_atlas_epoch(ui.ctx());
        });
        out.textures_delta.clear();
        assert_ne!(
            epoch_dark, epoch_light_same_pass,
            "same-frame Dark->Light theme switch must bump font_atlas_epoch immediately"
        );
    }

    #[test]
    fn apply_theme_styles_both_dark_and_light_slots() {
        let ctx = egui::Context::default();
        let theme = ThemeColors::dark();
        apply_theme(&ctx, &theme);
        assert_eq!(ctx.theme(), egui::Theme::Dark);
        for slot in [egui::Theme::Dark, egui::Theme::Light] {
            let style = ctx.style_of(slot);
            assert_eq!(style.visuals.panel_fill, theme.bg_base);
            assert_eq!(style.visuals.window_fill, theme.bg_surface);
            assert_eq!(style.visuals.override_text_color, Some(theme.text_primary));
            assert_eq!(style.spacing.item_spacing, egui::vec2(6.0, 6.0));
            assert_eq!(
                style.text_styles.get(&TextStyle::Body),
                Some(&FontId::new(13.0, FontFamily::Proportional))
            );
        }
    }

    #[test]
    fn apply_theme_light_styles_both_slots() {
        let ctx = egui::Context::default();
        let theme = ThemeColors::light();
        apply_theme(&ctx, &theme);
        assert_eq!(ctx.theme(), egui::Theme::Light);
        for slot in [egui::Theme::Dark, egui::Theme::Light] {
            let style = ctx.style_of(slot);
            assert_eq!(style.visuals.panel_fill, theme.bg_base);
            assert_eq!(style.visuals.window_fill, theme.bg_surface);
            assert!(!style.visuals.dark_mode);
        }
    }
}
