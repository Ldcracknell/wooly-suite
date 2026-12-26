//! Wooly Design System primitives (flat, neutral-monochrome, hairline-bordered UI), shared chrome, and standard modal dialogs.

pub mod chrome;
pub mod fonts;
pub mod icons;
pub mod modal;
pub mod theme;
pub mod widgets;

pub use wooly_settings::ColorTheme;
pub use theme::{apply_theme, font_atlas_epoch, resolve_theme, ThemeColors};
pub use widgets::{ButtonKind, WindowControlKind};
