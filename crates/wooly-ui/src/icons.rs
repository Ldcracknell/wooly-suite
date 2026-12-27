//! Generic icon atlas trait and built-in monochrome Wooly suite chrome icons.

use crate::fonts::decode_png_rgba;
use egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions};
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::hash::Hash;

/// An icon identifier backed by embedded 48×48 monochrome white PNG bytes.
pub trait IconAsset: Copy + Eq + Hash {
    fn png_bytes(self) -> &'static [u8];
    fn texture_name(self) -> Cow<'static, str>;
}

/// Lazily uploads icons of type `K` to egui textures.
pub trait IconProvider<K> {
    fn texture(&mut self, ctx: &Context, icon: K) -> TextureHandle;
}

/// Lazily uploads embedded white PNG icons as linear-filtered egui textures.
pub struct IconAtlas<K> {
    textures: HashMap<K, TextureHandle>,
}

impl<K> fmt::Debug for IconAtlas<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IconAtlas")
            .field("cached_textures", &self.textures.len())
            .finish()
    }
}

impl<K: IconAsset> Default for IconAtlas<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: IconAsset> IconAtlas<K> {
    pub fn new() -> Self {
        Self {
            textures: HashMap::new(),
        }
    }

    pub fn texture_ref(&mut self, ctx: &Context, icon: K) -> &TextureHandle {
        self.textures.entry(icon).or_insert_with(|| {
            let image = decode_png_rgba(icon.png_bytes())
                .unwrap_or_else(|| ColorImage::from_rgba_unmultiplied([1, 1], &[0, 0, 0, 0]));
            ctx.load_texture(icon.texture_name().into_owned(), image, TextureOptions::LINEAR)
        })
    }

    pub fn texture(&mut self, ctx: &Context, icon: K) -> TextureHandle {
        self.texture_ref(ctx, icon).clone()
    }

    pub fn image(
        &mut self,
        ctx: &Context,
        icon: K,
        size: f32,
        tint: Color32,
    ) -> egui::Image<'static> {
        let handle = self.texture_ref(ctx, icon);
        egui::Image::from_texture(handle)
            .fit_to_exact_size(egui::vec2(size, size))
            .tint(tint)
    }
}

impl<K: IconAsset> IconProvider<K> for IconAtlas<K> {
    fn texture(&mut self, ctx: &Context, icon: K) -> TextureHandle {
        IconAtlas::texture(self, ctx, icon)
    }
}

/// Core monochrome suite chrome icons (Lucide ISC, rasterized as 48×48 white PNGs).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CoreIcon {
    File,
    Close,
    Menu,
    Plus,
    Minus,
    PanelLeft,
    PanelRight,
    Undo,
    Redo,
    Trash,
    Copy,
    ArrowUp,
    ArrowDown,
    Eye,
    EyeOff,
    Lock,
    Unlock,
}

impl CoreIcon {
    pub const ALL: &'static [Self] = &[
        Self::File,
        Self::Close,
        Self::Menu,
        Self::Plus,
        Self::Minus,
        Self::PanelLeft,
        Self::PanelRight,
        Self::Undo,
        Self::Redo,
        Self::Trash,
        Self::Copy,
        Self::ArrowUp,
        Self::ArrowDown,
        Self::Eye,
        Self::EyeOff,
        Self::Lock,
        Self::Unlock,
    ];
}

impl IconAsset for CoreIcon {
    fn png_bytes(self) -> &'static [u8] {
        match self {
            Self::File => include_bytes!(concat!(env!("OUT_DIR"), "/ui/file.png")),
            Self::Close => include_bytes!(concat!(env!("OUT_DIR"), "/ui/close.png")),
            Self::Menu => include_bytes!(concat!(env!("OUT_DIR"), "/ui/menu.png")),
            Self::Plus => include_bytes!(concat!(env!("OUT_DIR"), "/ui/plus.png")),
            Self::Minus => include_bytes!(concat!(env!("OUT_DIR"), "/ui/minus.png")),
            Self::PanelLeft => include_bytes!(concat!(env!("OUT_DIR"), "/ui/panel_left.png")),
            Self::PanelRight => include_bytes!(concat!(env!("OUT_DIR"), "/ui/panel_right.png")),
            Self::Undo => include_bytes!(concat!(env!("OUT_DIR"), "/ui/undo.png")),
            Self::Redo => include_bytes!(concat!(env!("OUT_DIR"), "/ui/redo.png")),
            Self::Trash => include_bytes!(concat!(env!("OUT_DIR"), "/ui/trash.png")),
            Self::Copy => include_bytes!(concat!(env!("OUT_DIR"), "/ui/copy.png")),
            Self::ArrowUp => include_bytes!(concat!(env!("OUT_DIR"), "/ui/arrow_up.png")),
            Self::ArrowDown => include_bytes!(concat!(env!("OUT_DIR"), "/ui/arrow_down.png")),
            Self::Eye => include_bytes!(concat!(env!("OUT_DIR"), "/ui/eye.png")),
            Self::EyeOff => include_bytes!(concat!(env!("OUT_DIR"), "/ui/eye_off.png")),
            Self::Lock => include_bytes!(concat!(env!("OUT_DIR"), "/ui/lock.png")),
            Self::Unlock => include_bytes!(concat!(env!("OUT_DIR"), "/ui/unlock.png")),
        }
    }

    fn texture_name(self) -> Cow<'static, str> {
        Cow::Owned(format!("wooly-core-icon-{self:?}"))
    }
}

/// Ready-to-use atlas for apps that only need [`CoreIcon`].
pub type CoreIconAtlas = IconAtlas<CoreIcon>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_core_icons_decode_at_48x48() {
        for &icon in CoreIcon::ALL {
            let img = decode_png_rgba(icon.png_bytes())
                .unwrap_or_else(|| panic!("{icon:?} failed to decode"));
            assert_eq!(img.resolution(), [48, 48], "{icon:?} size");
        }
    }

    #[test]
    fn icon_atlas_implements_debug() {
        let atlas = CoreIconAtlas::new();
        let dbg = format!("{atlas:?}");
        assert!(dbg.contains("IconAtlas"));
        assert!(dbg.contains("cached_textures: 0"));
    }
}
