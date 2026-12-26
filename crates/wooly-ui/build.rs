//! Rasterize shared monochrome Darkline suite icons (Lucide, ISC) to 48×48 white PNGs.

use resvg::{tiny_skia, usvg};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const UI_ICON_PX: u32 = 48;
const UI_ICON_MARGIN: f32 = 5.0;
const UI_STROKE_WHITE: &str = "#ffffff";

fn rasterize_ui_svg(
    raw: &str,
    label: &str,
    png_path: &Path,
    options: &usvg::Options,
) -> Result<(), String> {
    let svg = raw.replace("currentColor", UI_STROKE_WHITE);
    let tree = usvg::Tree::from_str(&svg, options).map_err(|e| format!("parse {label}: {e}"))?;
    let w = tree.size().width();
    let h = tree.size().height();
    let inner = UI_ICON_PX as f32 - 2.0 * UI_ICON_MARGIN;
    let scale = inner / w.max(h);
    let tx = UI_ICON_MARGIN + (inner - w * scale) * 0.5;
    let ty = UI_ICON_MARGIN + (inner - h * scale) * 0.5;
    let transform = tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, tx, ty);

    let mut pixmap =
        tiny_skia::Pixmap::new(UI_ICON_PX, UI_ICON_PX).ok_or_else(|| format!("pixmap {label}"))?;
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    pixmap
        .save_png(png_path)
        .map_err(|e| format!("write {}: {e}", png_path.display()))?;
    Ok(())
}

fn main() {
    println!("cargo:rerun-if-changed=assets/icons/svg");

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let ui_out = out.join("ui");
    fs::create_dir_all(&ui_out).expect("create ui out dir");

    let svg_dir = Path::new("assets/icons/svg");
    let options = usvg::Options::default();

    let icons: &[(&str, &str)] = &[
        ("file", "files.svg"),
        ("close", "x.svg"),
        ("menu", "menu.svg"),
        ("plus", "plus.svg"),
        ("minus", "minus.svg"),
        ("panel_left", "panel-left.svg"),
        ("panel_right", "panel-right.svg"),
        ("undo", "undo-2.svg"),
        ("redo", "redo-2.svg"),
        ("trash", "trash-2.svg"),
        ("copy", "copy.svg"),
        ("arrow_up", "arrow-up.svg"),
        ("arrow_down", "arrow-down.svg"),
        ("eye", "eye.svg"),
        ("eye_off", "eye-off.svg"),
        ("lock", "lock.svg"),
        ("unlock", "unlock.svg"),
    ];

    for (alias, file) in icons {
        let svg = svg_dir.join(file);
        let raw =
            fs::read_to_string(&svg).unwrap_or_else(|e| panic!("read {}: {e}", svg.display()));
        let png = ui_out.join(format!("{alias}.png"));
        rasterize_ui_svg(&raw, &svg.display().to_string(), &png, &options)
            .unwrap_or_else(|e| panic!("rasterize suite icon {alias}: {e}"));
    }
}
