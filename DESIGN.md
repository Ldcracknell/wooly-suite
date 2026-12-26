# Wooly Suite — Human Interface Guidelines (`DESIGN.md`)

This document is the **single source of truth** for visual design, interaction patterns, copy, chrome geometry, and shared plumbing across every `wooly-*` desktop application (`wooly-paint`, `wooly-docs`, and all future Wooly apps).

**Rule #1: Code first, spec second.** Whenever a component exists in `wooly-ui`, `wooly-settings`, or `wooly-updater`, apps **must use it directly** instead of re-implementing it. When changing a shared pattern, update both `wooly-suite` code and this document in the same commit.

---

## 1. Visual Identity & Tokens (`wooly_ui::theme`)

Every Wooly app shares a **flat, neutral-monochrome, hairline-bordered UI**: OLED dark (`ThemeColors::DARK`) and crisp light (`ThemeColors::LIGHT`), `1px` borders, zero drop shadows (`Shadow::NONE`), and uniform-stroke Lucide iconography tinted from semantic text tokens so user content provides the color.

### Color Palette

| Token | Dark (`ThemeColors::DARK`) | Light (`ThemeColors::LIGHT`) | Intended Use |
|---|---|---|---|
| `bg_base` | `#090909` | `#f5f5f5` | Outer window frame, top tab strip, collapsible sidebars |
| `bg_surface` | `#111111` | `#ffffff` | Central workspace card, modal windows, hairline cards, floating toasts |
| `bg_elevated` | `#181818` | `#ebebeb` | Inactive controls, inputs, segmented track, secondary buttons, nested modal boxes |
| `bg_hover` | `#1f1f1f` | `#e6e6e6` | Hovered buttons, hovered tabs, hovered segmented pills |
| `bg_active` | `#242424` | `#dcdce0` | Active tabs, selected segmented pills, pressed states, text selection fill |
| `border_subtle` | `#1f1f1f` | `#e4e4e7` | 1 px dividers, outer unmaximized CSD border, hairline card borders, inactive inputs |
| `border_strong` | `#2e2e2e` | `#d4d4d8` | Workspace card outline, modal window border, secondary button border, hovered controls |
| `text_primary` | `#ededed` | `#18181b` | Headings, active labels, active tab titles, primary controls |
| `text_secondary` | `#8f8f8f` | `#71717a` | Modal body copy, inactive tab titles, idle icons, key hints |
| `text_muted` | `#5c5c5c` | `#a1a1aa` | Metadata, file paths, section labels, disabled tint, modified dot |
| `canvas_well` | `#0c0c0c` | `#ececef` | Recessed backdrop directly behind the document canvas / page |
| `accent` | `#e5e5e5` | `#18181b` | Primary button fill, active drag indicators, drop-zone outline |
| `focus_ring` | `#52525b` | `#52525b` | Active/focused input stroke |
| `danger` | `#ef4444` | `#dc2626` | Destructive buttons (`Don't Save`, `Delete`, `Replace`, `Discard All`), error text, close-button hover |

### Theme Switching Rules
- Store appearance preference with `wooly_settings::ColorTheme` (`"default"` = System, `"light"`, `"dark"`) under JSON key `"color_scheme"`.
- Resolve every frame with `wooly_ui::resolve_theme(ctx, pref)`. When `System` cannot determine an OS theme, default to **Dark**.
- Always apply via `wooly_ui::apply_theme(ctx, &theme)` (which styles **both** egui dark and light style slots so OS switches never leak stock egui visuals).
- Any `Arc<egui::Galley>` cached across frames **must** key on `wooly_ui::font_atlas_epoch(ctx)` (or use `wooly_ui::chrome::cached_galley` / `cached_keyed_galley`).

### Typography & Fonts (`wooly_ui::fonts`)
- **UI Proportional**: `AdwaitaSans-Regular.ttf` (bundled in `wooly-ui`, SIL OFL 1.1).
- **UI Monospace**: `AdwaitaMono-Regular.ttf` (bundled in `wooly-ui`, SIL OFL 1.1).
- Release builds keep `eframe`'s `default_fonts` feature **disabled** and install fonts via `wooly_ui::fonts::install_fonts(ctx)` (or `insert_ui_fonts(&mut defs)` if the app registers extra document fonts).
- **Scale**:
  - `Heading`: `16pt` Proportional (strong for modal headings)
  - `Body` / `Button`: `13pt` Proportional
  - `Monospace`: `12pt` Monospace (shortcuts, numeric readouts, versions)
  - `Small`: `11pt` Proportional (`section_label` strong `text_muted`, status HUD)

### Geometry & Spacing
- **Radii**: `10px` for windows/modals/workspace card/drop card; `8px` for floating toasts; `6px` for buttons, tabs, segmented tracks, hairline frames, popups; `5px` for segmented pills, CSD caption hovers, inline toolbar pills; `2px` for slider tracks.
- **Shadows**: None (`Shadow::NONE` on all windows and popups). Separation is conveyed strictly by tonal steps (`bg_base` → `bg_surface` → `bg_elevated`) and `1px` borders.
- **Global egui spacing**: `item_spacing = (6, 6)`, `button_padding = (8, 4)`, `window_margin = 10`, `menu_margin = 6`.

---

## 2. Window & Shell Architecture (`wooly_ui::chrome`)

Every Wooly desktop app uses a borderless Client-Side Decorated (CSD) shell built with `wooly_ui::chrome::default_viewport_builder`:
- **Initial window size**: `1280 × 800` (`DEFAULT_WINDOW_SIZE`)
- **Minimum window size**: `860 × 560` (`MIN_WINDOW_SIZE`)
- **App ID convention**: `dev.woolymelon.Wooly<AppName>` (e.g. `dev.woolymelon.WoolyPaint`, `dev.woolymelon.WoolyDocs`), matching `.desktop` `StartupWMClass`.
- **Outer border**: Call `paint_csd_border(ctx, &theme, content_rect, maximized)` to draw a crisp `1px Inside border_subtle` outline whenever unmaximized.
- **Edge resize**: Call `handle_csd_resize(...)` on every frame when not blocked by a modal, maximize state, or active canvas drag.

### Standard Shell Anatomy
1. **Top Strip (`38px` exact height, `bg_base`, `Margin::symmetric(8, 5)`)**:
   - Left: Hamburger menu button (`28×28`, `CoreIcon::Menu`, popup min-width `220px`).
   - Middle-left: Horizontally scrollable tab strip (`tab_pill_with_tooltip`, hidden scrollbar + `paint_horizontal_overflow_hints`), followed by `+` New Tab button (`28×28`, `CoreIcon::Plus`).
   - Middle-right: `titlebar_drag_spacer` (drag moves window, double-click toggles maximize/restore).
   - Far right: `window_controls_row` (Minimize, Maximize/Restore, Close — `34×26` each, `2px` gap; Close triggers the app's unsaved-changes / quit flow).
2. **Collapsible Left / Right Sidebars (`bg_base`, `Margin::same(8)`)**:
   - Default widths: Left `236px`, Right `228px` (clamped to `[196, 360]` via `wooly_settings::clamp_sidebar_width`).
   - Resized using `show_sidebar_resize_handle` (`Order::Middle`, `6px` hit strip, `2px` `border_strong` on hover / `accent` on drag; persisted on drag stop).
   - Plain `Tab` toggles **Zen Mode** (hide/restore sidebars when no modal, popup, or text edit is active).
3. **Central Workspace Card (`bg_base` outer `8px` margin → `workspace_card_frame`)**:
   - `10px` rounded `bg_surface` card with `1px border_strong` outline containing:
     - Primary toolbar (`36px`) + `1px border_subtle` bottom hairline.
     - Optional secondary options bar (`30px`) + `1px border_subtle` bottom hairline.
     - Recessed `canvas_well` content area.
     - Bottom status HUD (`24px`) with `1px border_subtle` top hairline.

### Transient Feedback Overlays
- **Floating Toast**: `paint_floating_toast` + `toast_alpha` (`2400ms` total, `350ms` linear fade, `bg_surface` 94% alpha, `8px` radius, `1px border_strong`, `12×6` padding, centered `14px` above workspace bottom).
- **File Drag-and-Drop**: `paint_drop_files_overlay` (`Order::Tooltip`, theme-aware full-window scrim, `2px accent` inset rect, centered `10px` `bg_surface` card).
- **Busy Spinner**: `paint_busy_overlay` (`Order::Foreground`, centered non-interactable popup with `ui.spinner()` + concise label).

---

## 3. Widgets & Controls (`wooly_ui::widgets`)

| Widget | Function | Size / Rules |
|---|---|---|
| Standard icon button | `icon_button` / `icon_button_tex` | `28×28`, `16px` glyph, `6px` radius |
| Compact toolbar icon button | `icon_button_compact*` | `24×24`, `14px` glyph, `6px` radius |
| Modal / form button | `action_button(..., ButtonKind)` | `min 72×28`, `13pt`, `6px` radius (`Primary`, `Secondary`, `Danger`) |
| Inline toolbar action pill | `toolbar_action_button` | `22px` height, `11.5pt`, `5px` radius — **never use in modal footers** |
| Segmented control | `segmented_control` / `_full_width` | `26px` / `28px` height, `bg_elevated` track, `bg_active` selected pill |
| Integer slider | `slider` | `18px` hit height, `4px` track, `5px`/`5.5px` thumb + `bg_surface` halo |
| Tab pill | `tab_pill_with_tooltip*` | `26px` height, `13px` icon, `12pt` label, `•` modified dot, hover-reveal close |
| Section label | `section_label` | `11pt` strong `text_muted` |

### Button Role Semantics (`ButtonKind`)
- **`Primary`**: The single recommended positive/commit action (`Save`, `OK`, `Close`, `Recover Tabs`, `Download & Install`, `Create`, `Apply`). Fill = `accent`, inverted text.
- **`Danger`**: Destructive or data-discarding actions (`Don't Save`, `Delete`, `Replace`, `Discard All`). Fill = `danger`, white text.
- **`Secondary`**: Cancel, dismiss, or non-destructive alternatives (`Cancel`, `Later`, `View Release`, `Reset`). Fill = `bg_elevated`, `1px border_strong`, `text_primary`.

---

## 4. Modal Dialogs (`wooly_ui::modal`) — Strict Consistency Rules

Every blocking modal across the suite **must** be rendered via `wooly_ui::modal::show_modal_window`:

### Shell & Interaction Invariants
1. **Scrim**: Full `ctx.viewport_rect()`, `Order::Middle`, `Color32::from_black_alpha(140)`, blocks pointer clicks underneath.
2. **Focus Isolation**: Blocking modals **always** call `ctx.memory_mut(|m| m.set_modal_layer(...))` so keyboard focus and shortcuts cannot leak behind the modal.
3. **Frame**: `bg_surface`, `1px border_strong`, `10px` corner radius, `16px` inner margin, centered (`Align2::CENTER_CENTER`), `movable(false)`, `auto_sized()`, fixed width.
4. **Typography & Structure**:
   - Start with `heading(ui, theme, "Sentence case title")` (`16pt` strong `text_primary` + `8px` gap). **No horizontal divider rules under headers or above footers.**
   - Use `body_label` (`13pt text_secondary`) for explanatory prose, `muted_label` (`12pt text_muted`) for paths/metadata, and `error_label` (`12pt danger`) for errors.
   - Put `ui.add_space(12.0)` directly above the footer button row.
5. **Footer Button Order**:
   - Always use `right_aligned_row` (RTL layout).
   - **Rightmost** = primary / commit action (or primary destructive action on confirm-delete/replace).
   - **Middle** (when 3 buttons) = destructive/secondary alternative (`Don't Save`, `View Release`).
   - **Leftmost** = safe exit (`Cancel`, `Later`).
   - Visually left-to-right examples:
     - Two-button normal: `[Cancel (Secondary)]  [Save (Primary)]`
     - Two-button destructive: `[Cancel (Secondary)]  [Delete (Danger)]`
     - Unsaved changes: `[Cancel (Secondary)]  [Don't Save (Danger)]  [Save (Primary)]`
     - Crash recovery: `[Discard All (Danger)]  [Recover Tabs (Primary)]`
     - Update available: `[Later (Secondary)]  [View Release (Secondary)]  [Download & Install (Primary)]`
6. **Keyboard Behavior**:
   - `Escape` is centrally consumed (`Modifiers::NONE`) to cancel/close, **except** when `blocks_escape = true` (`CrashRecovery`, `Update(Checking | Downloading)`, keybind capture).
   - `Enter` uses `enter_pressed(ctx, just_opened)` so holding Enter when opening a modal or pressing Enter inside a focused widget never accidentally confirms.
   - Destructive prompts without explicit intent (`UnsavedChanges`, `ConfirmDelete`, `CrashRecovery`) **do not** bind `Enter`.

### Standard Suite Dialogs (Never Re-Implement)

| Dialog | `wooly_ui::modal` Entry Point | Width | Escape |
|---|---|---|---|
| Unsaved changes | `show_unsaved_changes_body` / `_modal` | `370px` | Cancel |
| Crash recovery | `show_crash_recovery_body` / `_modal` | `360px` | **Blocked** |
| Alert | `show_alert_body` / `_modal` | `320px` | Close |
| Replace existing file? | `show_overwrite_confirm_body` / `_modal` | `390px` | Cancel |
| Destructive delete | `show_confirm_delete_body` / `_modal` | `320px` | Cancel |
| Updates | `show_update_dialog_body` / `_modal` | `320px` | Blocked while Checking/Downloading |
| Keyboard shortcuts | `show_shortcuts_reference_list` / `_dialog_body` | `440px` | Close |
| About | `show_about_body` / `_modal` | `360px` | Close |

### Copy Style Rules
- **Dialog headings**: Sentence case (`"Unsaved changes"`, `"Crash recovery"`, `"Replace existing file?"`, `"Delete layer"`).
- **Buttons**: Verb-first Title Case (`"Save"`, `"Don't Save"`, `"Cancel"`, `"Replace"`, `"Delete"`, `"Recover Tabs"`, `"Discard All"`, `"Download & Install"`, `"Close"`, `"OK"`). Never use vague `"Yes"` / `"No"`.
- **Ellipses**: Use a real Unicode ellipsis (`…`) on actions that open a dialog or prompt (`"Open…"`, `"Save As…"`, `"Export…"`, `"Check for Updates…"`).

---

## 5. Menus & Universal Shortcuts

### Top-Level Hamburger Menu Order
1. **File** — `New` (`Ctrl+N`), *(optional app new variants)*, `Open…` (`Ctrl+O`), `Recent Files` (`wooly_ui::chrome::recent_files_menu`), separator, `Save` (`Ctrl+S`), `Save As…` (`Ctrl+Shift+S`), `Export…` (`Ctrl+E`), `Close Tab` (`Ctrl+W`), `Reopen Closed Tab` (`Ctrl+Shift+T`), separator, `Quit` (`Ctrl+Q`).
2. **Edit** — `Undo` (`Ctrl+Z`), `Redo` (`Ctrl+Shift+Z`), separator, `Cut` (`Ctrl+X`), `Copy` (`Ctrl+C`), `Paste` (`Ctrl+V`), *(optional app paste variants)*, separator, `Select All` (`Ctrl+A`), *(app edit items)*.
3. *(App-specific domain menus — e.g. `Canvas` / `Layer` / `Adjustments` in Paint; `Insert` / `Format` / `Tools` in Docs)*
4. **View** — `Zoom In` (`Ctrl+=`), `Zoom Out` (`Ctrl+-`), `Zoom 100%` (`Ctrl+1`), `Fit to Screen/Width` (`Ctrl+0`), separator, app view toggles, separator, sidebar toggles.
5. **Settings** — `Appearance` (`wooly_ui::chrome::appearance_menu`: System / Dark / Light), app preference toggles, `Keybinds…` / `Keyboard Shortcuts…`, checkbox `Check for Updates on Launch`, `Check for Updates…`, *(optional `About <App>…`)*.

Use `wooly_ui::chrome::menu_item` and `check_menu_item` so shortcut alignment and checkmarks (`"✓  "` / `"    "`) stay uniform.

### Reserved Suite Shortcuts

| Action | Shortcut |
|---|---|
| New document / tab | `Ctrl+N` |
| Open | `Ctrl+O` |
| Save / Save As | `Ctrl+S` / `Ctrl+Shift+S` |
| Export | `Ctrl+E` |
| Close tab / Reopen closed tab | `Ctrl+W` / `Ctrl+Shift+T` |
| Next / Previous tab | `Ctrl+Tab` / `Ctrl+Shift+Tab` |
| Quit | `Ctrl+Q` |
| Undo / Redo | `Ctrl+Z` / `Ctrl+Shift+Z` (and `Ctrl+Y`) |
| Cut / Copy / Paste | `Ctrl+X` / `Ctrl+C` / `Ctrl+V` |
| Select All | `Ctrl+A` |
| Zoom In / Out / 100% / Fit | `Ctrl+=` / `Ctrl+-` / `Ctrl+1` / `Ctrl+0` |
| Toggle Zen Mode (sidebars) | `Tab` (when no text input/modal/popup active) |

---

## 6. Settings, Close Flow, Recovery & Self-Updater

### Settings (`wooly-settings`)
- Config path: `~/.config/<app-slug>/settings.json` (Unix) / `%APPDATA%\<app-slug>\settings.json` (Windows) via `wooly_settings::settings_path`.
- Persist asynchronously via a static `wooly_settings::GlobalSettingsWriter::new("<app-slug>")` so rapid edits (e.g. sidebar drags) coalesce off the UI thread, unchanged bytes skip disk I/O, atomic writes fsync safely, errors append to `<config_dir>/<app-slug>.log`, and `atexit` flushes automatically on exit.
- Standard persisted fields: `color_scheme` (`ColorTheme`), `recent_files` (max `5`, filtered to existing files on load), `left_sidebar_width`, `right_sidebar_width`, `check_updates_on_launch` (default `true`).

### Window Close & Crash Recovery Safety
1. Gate native window close with `allow_close: bool` (initially `false`).
2. When `close_requested()` fires, cancel close (`ViewportCommand::CancelClose`) if:
   - Crash recovery is pending (`!pending_recovery.is_empty()` → show `CrashRecovery` modal — **never** wipe recovery files on close while unrecovered snapshots exist!),
   - Background saves/jobs are in flight, or
   - Any tab has unsaved changes (open `UnsavedChanges` queue with `quit_after = true`).
3. In `eframe::App::on_exit`: clear recovery files **only** when `allow_close && pending_recovery.is_empty()`, and persist/flush settings.

### Self-Updater (`wooly-updater`)
- Construct `UpdateConfig::new("<app-slug>", "<bin-name>", "Ldcracknell/<app-slug>", parse_packaged_version(env!("CARGO_PKG_VERSION")))`.
- Check silently on launch when `check_updates_on_launch` is `true` (only open `Updates` modal when a newer verified release is found and no modal is already open).
- Require SHA-256 verification before installing; check for dirty tabs via `UnsavedChanges` before downloading and relaunching.
- Open release URLs strictly via `wooly_updater::open_https_url`.
- Check `wooly_updater::take_windows_update_failure_log` on startup and surface any failure via `Alert`.
