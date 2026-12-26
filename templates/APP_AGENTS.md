# Wooly App — Design & Suite Consistency Rules

This application is part of the **Wooly Suite** and follows the **Wooly Design System** (flat, neutral-monochrome, hairline-bordered UI in OLED dark and crisp light) defined centrally in [`Ldcracknell/wooly-suite`](https://github.com/Ldcracknell/wooly-suite) (`DESIGN.md`).

## Mandatory Consistency Rules
1. **Read `wooly-suite/DESIGN.md` before adding or changing UI.** If a local sibling checkout exists at `../wooly-suite/DESIGN.md`, consult it directly.
2. **Never hand-roll suite primitives.** Always use `wooly-ui`, `wooly-settings`, and `wooly-updater` for:
   - **Theme & fonts**: `wooly_ui::ThemeColors`, `apply_theme`, `resolve_theme`, `font_atlas_epoch`, `fonts::install_fonts` / `insert_ui_fonts`. Never hardcode ad-hoc hex UI colors or re-define `ThemeColors`.
   - **Widgets**: `wooly_ui::widgets::{action_button, ButtonKind, toolbar_action_button, icon_button*, segmented_control*, slider, window_control_button, tab_pill_with_tooltip*, workspace_card_frame, panel_frame, hairline_frame, subtle_divider, section_label, hover_tooltip*}`.
   - **Shell chrome**: `wooly_ui::chrome::{default_viewport_builder, handle_csd_resize, paint_csd_border, show_sidebar_resize_handle, titlebar_drag_spacer, window_controls_row, paint_floating_toast, toast_alpha, paint_drop_files_overlay, paint_busy_overlay, paint_horizontal_overflow_hints, menu_item, check_menu_item, appearance_menu, recent_files_menu, cached_galley, cached_keyed_galley, translate_text_clipboard_shortcuts}`.
   - **Modal dialogs**: Render ALL modals through `wooly_ui::modal::show_modal_window` and use `heading`, `body_label`, `muted_label`, `error_label`, `right_aligned_row`, `confirm_cancel_row`, `action_button`, and `enter_pressed`.
   - **Standard dialogs**: Always use `wooly_ui::modal::{show_unsaved_changes_body, show_crash_recovery_body, show_alert_body, show_overwrite_confirm_body, show_confirm_delete_body, show_update_dialog_body, show_shortcuts_reference_list, show_about_body}` with their `WIDTH_*` constants. Never invent custom "Unsaved changes", "Crash recovery", "Replace file", "Updates", or "Alert" layouts or button orders.
   - **Settings**: Use `wooly_settings::{ColorTheme, GlobalSettingsWriter, config_dir, settings_path, atomic_write, write_settings_bytes, clamp_sidebar_width, record_recent_path, sanitize_recent_paths, MAX_RECENT_FILES}`.
   - **Updates**: Use `wooly_updater::{UpdateConfig, check_for_update, download_and_apply, spawn_relaunch_helper, take_windows_update_failure_log, open_https_url}`.
3. **Promote shared patterns upstream.** If you build a general-purpose Wooly UI widget, dialog, or helper that would benefit other Wooly apps, add it to `wooly-suite` first (with tests and a `DESIGN.md` update) rather than copying it between app repos.
4. **Preserve close & recovery safety.** Always intercept window close when dirty tabs or unrecovered crash-recovery snapshots exist, block `Escape` on `CrashRecovery` and active `Update` downloads, and flush settings in `eframe::App::on_exit`.
