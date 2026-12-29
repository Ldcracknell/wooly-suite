# wooly-suite

current apps:  
[wooly-paint](https://github.com/Ldcracknell/wooly-paint)  
[wooly-docs](https://github.com/Ldcracknell/wooly-docs)

Central design system, Human Interface Guidelines ([DESIGN.md](./DESIGN.md)), and shared Rust crates for the **Wooly** desktop application suite (`wooly-paint`, `wooly-docs`, and future `wooly-*` apps).

## Crates

| Crate | Purpose |
|---|---|
| [`wooly-ui`](./crates/wooly-ui) | Flat, neutral-monochrome, hairline-bordered OLED-dark & crisp-light theme (WCAG AA tokens), embedded Adwaita Sans/Mono fonts, core Lucide icons, accessible widgets (`action_button_response`, `toolbar_action_button_response`, `text_toggle_button_compact`, `tab_pill_item`, keyboard-navigable `slider` & `segmented_control`), CSD shell chrome (`show_tab_strip`, `ToastState`), menus, and canonical modal dialogs (`Unsaved changes`, `Crash recovery`, `Replace existing file?`, `Alert`, `Confirm delete`, `Updates` including manual-download fallback, `Settings`, `Shortcuts`, `About`). |
| [`wooly-settings`](./crates/wooly-settings) | `ColorTheme`, platform config paths, atomic file writes with fsync, background coalescing `SettingsWriter` / `GlobalSettingsWriter` with `atexit` flush, and recent-file / sidebar-width helpers. |
| [`wooly-updater`](./crates/wooly-updater) | Parameterized GitHub Releases self-updater (Linux Arch x86_64 `.tar.gz` & Windows x86_64 `.zip`) with mandatory SHA-256 verification, safe extraction, relaunch helpers, and `https://`-only browser launcher. |

## Using `wooly-suite` in a Wooly App

Pin a tagged release in your app's `Cargo.toml`:

```toml
[dependencies]
wooly-settings = { git = "https://github.com/Ldcracknell/wooly-suite", tag = "v0.5.0" }
wooly-ui = { git = "https://github.com/Ldcracknell/wooly-suite", tag = "v0.5.0" }
wooly-updater = { git = "https://github.com/Ldcracknell/wooly-suite", tag = "v0.5.0" }
```

### Local Cross-Repo Iteration

While editing `wooly-suite` alongside an app checkout, add a temporary local `.cargo/config.toml` (gitignored) in the app repo:

```toml
[patch."https://github.com/Ldcracknell/wooly-suite"]
wooly-settings = { path = "../wooly-suite/crates/wooly-settings" }
wooly-ui = { path = "../wooly-suite/crates/wooly-ui" }
wooly-updater = { path = "../wooly-suite/crates/wooly-updater" }
```

## Component & Modal Gallery

Preview every shared Wooly UI widget, theme toggle, tab strip, toast, and standard modal dialog in isolation:

```bash
cargo run -p wooly-ui --example gallery
```

## Running Tests

```bash
cargo test --workspace --all-targets
cargo clippy --workspace --all-targets
```

## Starting a New `wooly-*` App

1. Read [DESIGN.md](./DESIGN.md).
2. Copy [`templates/APP_AGENTS.md`](./templates/APP_AGENTS.md) to `AGENTS.md` in the new app repository.
3. Add `wooly-ui`, `wooly-settings`, and `wooly-updater` to `Cargo.toml`.
4. Boot with `wooly_ui::chrome::default_viewport_builder`, `wooly_ui::fonts::install_fonts`, and `wooly_ui::apply_theme`.
5. Keep `eframe`'s `default_fonts` off in release builds (Adwaita Sans & Mono come from `wooly-ui`).
