//! Darkline design system primitives, shared chrome, and standard modal dialogs for the Wooly app suite.

pub mod chrome;
pub mod fonts;
pub mod icons;
pub mod modal;
pub mod theme;
pub mod widgets;

pub use wooly_settings::ColorTheme;
pub use theme::{apply_theme, font_atlas_epoch, resolve_theme, ThemeColors};
pub use widgets::{ButtonKind, WindowControlKind};
