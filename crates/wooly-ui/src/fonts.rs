//! Shared Darkline UI fonts (Adwaita Sans & Adwaita Mono) and PNG icon decoding helpers.

use egui::{ColorImage, Context, FontData, FontDefinitions, FontFamily, IconData};

/// Embedded Adwaita Sans Regular TTF (SIL OFL 1.1).
pub const FONT_ADWAITA_SANS: &[u8] = include_bytes!("../assets/fonts/AdwaitaSans-Regular.ttf");

/// Embedded Adwaita Mono Regular TTF (SIL OFL 1.1).
pub const FONT_ADWAITA_MONO: &[u8] = include_bytes!("../assets/fonts/AdwaitaMono-Regular.ttf");

/// Font key registered in [`FontDefinitions::font_data`] for Adwaita Sans.
pub const FONT_KEY_SANS: &str = "adwaita_sans";

/// Font key registered in [`FontDefinitions::font_data`] for Adwaita Mono.
pub const FONT_KEY_MONO: &str = "adwaita_mono";

/// Insert Adwaita Sans and Adwaita Mono as index 0 of `Proportional` and `Monospace` inside `fonts`.
///
/// Apps that register additional document font families (such as `wooly-docs`) should build a
/// `FontDefinitions::default()`, call `insert_ui_fonts(&mut fonts)`, add their extra faces, and
/// then call `ctx.set_fonts(fonts)`.
pub fn insert_ui_fonts(fonts: &mut FontDefinitions) {
    fonts.font_data.insert(
        FONT_KEY_SANS.to_owned(),
        FontData::from_static(FONT_ADWAITA_SANS).into(),
    );
    fonts.font_data.insert(
        FONT_KEY_MONO.to_owned(),
        FontData::from_static(FONT_ADWAITA_MONO).into(),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, FONT_KEY_SANS.to_owned());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, FONT_KEY_MONO.to_owned());
}

/// Install Adwaita Sans / Mono as the primary proportional and monospace UI faces.
pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    insert_ui_fonts(&mut fonts);
    ctx.set_fonts(fonts);
}

/// Decode an embedded PNG into an unmultiplied RGBA [`ColorImage`].
pub fn decode_png_rgba(bytes: &[u8]) -> Option<ColorImage> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    let (w, h) = img.dimensions();
    Some(ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        img.as_raw(),
    ))
}

/// Decode an app's embedded PNG bytes into [`IconData`] for [`egui::ViewportBuilder::with_icon`].
pub fn load_app_icon_png(bytes: &[u8]) -> Option<IconData> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    let (width, height) = img.dimensions();
    Some(IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_fonts_are_valid_sfnt() {
        for (name, bytes) in [("sans", FONT_ADWAITA_SANS), ("mono", FONT_ADWAITA_MONO)] {
            assert!(bytes.len() > 1024, "{name} font too small");
            let magic = &bytes[..4];
            assert!(
                matches!(
                    magic,
                    [0, 1, 0, 0]
                        | [b'O', b'T', b'T', b'O']
                        | [b't', b'r', b'u', b'e']
                        | [b't', b't', b'c', b'f']
                ),
                "{name} font has unexpected sfnt magic {magic:?}"
            );
        }
        assert_ne!(FONT_ADWAITA_SANS.as_ptr(), FONT_ADWAITA_MONO.as_ptr());
    }
}
