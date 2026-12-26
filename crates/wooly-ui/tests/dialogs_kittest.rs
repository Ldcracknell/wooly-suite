//! Integration tests for standard Wooly modal dialogs and keyboard invariants.

use egui::Key;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use std::path::Path;
use wooly_ui::modal::{
    show_about_modal, show_alert_modal, show_confirm_delete_modal, show_crash_recovery_modal,
    show_overwrite_confirm_modal, show_shortcuts_dialog_modal, show_unsaved_changes_modal,
    show_update_dialog_modal, AboutInfo, ConfirmAction, CrashRecoveryAction, CrashRecoveryItem,
    ShortcutGroup, UnsavedChangesAction, UnsavedChangesPrompt, UpdateDialogAction,
    UpdateDialogSummary, UpdateDialogView,
};
use wooly_ui::{apply_theme, ThemeColors};

fn setup_dark_ctx(ctx: &egui::Context) {
    wooly_ui::fonts::install_fonts(ctx);
    apply_theme(ctx, &ThemeColors::DARK);
}

#[test]
fn unsaved_changes_buttons_and_escape() {
    let mut action: Option<UnsavedChangesAction> = None;
    let mut harness = Harness::builder()
        .with_size([800.0, 600.0])
        .with_accessibility_check(false)
        .with_context_setup(setup_dark_ctx)
        .build_ui_state(
            |ui, state: &mut Option<UnsavedChangesAction>| {
                if let Some(a) = show_unsaved_changes_modal(
                    ui.ctx(),
                    &ThemeColors::DARK,
                    &UnsavedChangesPrompt {
                        doc_name: "artwork.ora",
                        remaining_count: 2,
                        quit_after: true,
                    },
                ) {
                    *state = Some(a);
                }
            },
            action,
        );
    harness.step();

    // Verify all three canonical buttons exist and are ordered Cancel | Don't Save | Save (L -> R).
    let cancel_rect = harness.get_by_label("Cancel").rect();
    let dont_save_rect = harness.get_by_label("Don't Save").rect();
    let save_rect = harness.get_by_label("Save").rect();
    assert!(cancel_rect.right() <= dont_save_rect.left());
    assert!(dont_save_rect.right() <= save_rect.left());

    harness.get_by_label("Don't Save").click();
    harness.step();
    action = *harness.state();
    assert_eq!(action, Some(UnsavedChangesAction::DontSave));

    // Escape cancels the modal.
    *harness.state_mut() = None;
    harness.key_press(Key::Escape);
    harness.step();
    assert_eq!(*harness.state(), Some(UnsavedChangesAction::Cancel));
}

#[test]
fn crash_recovery_blocks_escape_and_returns_actions() {
    let mut harness = Harness::builder()
        .with_size([800.0, 600.0])
        .with_accessibility_check(false)
        .with_context_setup(setup_dark_ctx)
        .build_ui_state(
            |ui, state: &mut Option<CrashRecoveryAction>| {
                let entries = [CrashRecoveryItem {
                    title: "Draft 1",
                    path: Some(Path::new("/tmp/draft.wdoc")),
                }];
                if let Some(a) =
                    show_crash_recovery_modal(ui.ctx(), &ThemeColors::DARK, "Wooly Docs", &entries)
                {
                    *state = Some(a);
                }
            },
            None,
        );
    harness.step();

    // Escape MUST NOT dismiss crash recovery.
    harness.key_press(Key::Escape);
    harness.step();
    assert_eq!(*harness.state(), None);

    // Button order L -> R: Discard All | Recover Tabs.
    let discard_rect = harness.get_by_label("Discard All").rect();
    let recover_rect = harness.get_by_label("Recover Tabs").rect();
    assert!(discard_rect.right() <= recover_rect.left());

    harness.get_by_label("Recover Tabs").click();
    harness.step();
    assert_eq!(*harness.state(), Some(CrashRecoveryAction::RecoverTabs));
}

#[test]
fn alert_ignores_enter_on_opening_frame_then_accepts_enter() {
    #[derive(Default)]
    struct AlertState {
        open: bool,
        closed: bool,
    }
    let mut harness = Harness::builder()
        .with_size([800.0, 600.0])
        .with_accessibility_check(false)
        .with_context_setup(setup_dark_ctx)
        .build_ui_state(
            |ui, state: &mut AlertState| {
                if state.open
                    && !state.closed
                    && show_alert_modal(ui.ctx(), &ThemeColors::DARK, "Error", "Disk full")
                {
                    state.closed = true;
                }
            },
            AlertState::default(),
        );

    // Open the alert and press Enter on the exact opening frame (`just_opened == true`) -> must NOT close.
    harness.state_mut().open = true;
    harness.key_press(Key::Enter);
    harness.step();
    assert!(!harness.state().closed);

    // Subsequent Enter closes the alert.
    harness.key_press(Key::Enter);
    harness.step();
    assert!(harness.state().closed);
}

#[test]
fn overwrite_and_confirm_delete_dialogs_work() {
    let mut harness = Harness::builder()
        .with_size([800.0, 600.0])
        .with_accessibility_check(false)
        .with_context_setup(setup_dark_ctx)
        .build_ui_state(
            |ui, state: &mut Option<ConfirmAction>| {
                if let Some(a) = show_overwrite_confirm_modal(
                    ui.ctx(),
                    &ThemeColors::DARK,
                    Path::new("/tmp/out.png"),
                ) {
                    *state = Some(a);
                }
            },
            None,
        );
    harness.step();
    let cancel_rect = harness.get_by_label("Cancel").rect();
    let replace_rect = harness.get_by_label("Replace").rect();
    assert!(cancel_rect.right() <= replace_rect.left());
    harness.get_by_label("Replace").click();
    harness.step();
    assert_eq!(*harness.state(), Some(ConfirmAction::Confirm));

    let mut del_harness = Harness::builder()
        .with_size([800.0, 600.0])
        .with_accessibility_check(false)
        .with_context_setup(setup_dark_ctx)
        .build_ui_state(
            |ui, state: &mut Option<ConfirmAction>| {
                if let Some(a) = show_confirm_delete_modal(
                    ui.ctx(),
                    &ThemeColors::DARK,
                    "Delete layer",
                    "Delete layer \"Ink\"?",
                    "Delete",
                ) {
                    *state = Some(a);
                }
            },
            None,
        );
    del_harness.step();
    // Enter must NOT auto-confirm destructive deletes.
    del_harness.key_press(Key::Enter);
    del_harness.step();
    assert_eq!(*del_harness.state(), None);
    del_harness.get_by_label("Delete").click();
    del_harness.step();
    assert_eq!(*del_harness.state(), Some(ConfirmAction::Confirm));
}

#[test]
fn update_dialog_blocks_escape_while_checking_and_handles_available() {
    let mut checking = Harness::builder()
        .with_size([800.0, 600.0])
        .with_accessibility_check(false)
        .with_context_setup(setup_dark_ctx)
        .build_ui_state(
            |ui, state: &mut Option<UpdateDialogAction>| {
                if let Some(a) =
                    show_update_dialog_modal(ui.ctx(), &ThemeColors::DARK, UpdateDialogView::Checking)
                {
                    *state = Some(a);
                }
            },
            None,
        );
    checking.step();
    checking.key_press(Key::Escape);
    checking.step();
    assert_eq!(*checking.state(), None);

    let mut avail = Harness::builder()
        .with_size([800.0, 600.0])
        .with_accessibility_check(false)
        .with_context_setup(setup_dark_ctx)
        .build_ui_state(
            |ui, state: &mut Option<UpdateDialogAction>| {
                let view = UpdateDialogView::Available(UpdateDialogSummary {
                    version: "3.0.0",
                    tag_name: "v3.0.0",
                    release_page_url: "https://github.com/Ldcracknell/wooly-paint/releases/v3.0.0",
                });
                if let Some(a) = show_update_dialog_modal(ui.ctx(), &ThemeColors::DARK, view) {
                    *state = Some(a);
                }
            },
            None,
        );
    avail.step();
    let later = avail.get_by_label("Later").rect();
    let view_rel = avail.get_by_label("View Release").rect();
    let dl = avail.get_by_label("Download & Install").rect();
    assert!(later.right() <= view_rel.left());
    assert!(view_rel.right() <= dl.left());
    avail.get_by_label("Download & Install").click();
    avail.step();
    assert_eq!(*avail.state(), Some(UpdateDialogAction::DownloadAndInstall));
}

#[test]
fn shortcuts_and_about_modals_render_and_close() {
    const GROUPS: &[ShortcutGroup<'_>] = &[ShortcutGroup {
        title: "File",
        items: &[("Save", "Ctrl+S")],
    }];
    let mut shortcuts = Harness::builder()
        .with_size([800.0, 600.0])
        .with_accessibility_check(false)
        .with_context_setup(setup_dark_ctx)
        .build_ui_state(
            |ui, closed: &mut bool| {
                if !*closed
                    && show_shortcuts_dialog_modal(
                        ui.ctx(),
                        &ThemeColors::DARK,
                        "Keyboard shortcuts",
                        GROUPS,
                    )
                {
                    *closed = true;
                }
            },
            false,
        );
    shortcuts.step();
    shortcuts.get_by_label("Close").click();
    shortcuts.step();
    assert!(*shortcuts.state());

    let mut about = Harness::builder()
        .with_size([800.0, 600.0])
        .with_accessibility_check(false)
        .with_context_setup(setup_dark_ctx)
        .build_ui_state(
            |ui, closed: &mut bool| {
                let info = AboutInfo {
                    app_name: "Wooly Docs",
                    version: "0.1.0",
                    tagline: "Native rich-text document editor in the Wooly Suite.",
                    description: "Fast, distraction-free writing.",
                    details: &[("Engine", "Rust · egui · wgpu")],
                };
                if !*closed && show_about_modal(ui.ctx(), &ThemeColors::DARK, &info) {
                    *closed = true;
                }
            },
            false,
        );
    about.step();
    about.get_by_label("Close").click();
    about.step();
    assert!(*about.state());
}
