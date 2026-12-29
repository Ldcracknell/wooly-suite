//! Integration tests for standard Wooly modal dialogs, widgets, chrome, and keyboard invariants.

use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use std::path::Path;
use wooly_ui::chrome::{
    check_menu_item, menu_item, show_tab_strip, TabStripAction, TabStripEntry, TabStripIcons,
    TOP_BAR_HEIGHT,
};
use wooly_ui::icons::CoreIconAtlas;
use wooly_ui::modal::{
    settings_section_heading, settings_toggle_row, show_about_modal, show_alert_modal,
    show_confirm_delete_modal, show_crash_recovery_modal, show_modal_window,
    show_overwrite_confirm_modal, show_settings_modal, show_shortcuts_dialog_modal,
    show_unsaved_changes_modal, show_update_dialog_modal, AboutInfo, ConfirmAction,
    CrashRecoveryAction, CrashRecoveryItem, ModalConfig, ModalWindowResult, ShortcutGroup,
    UnsavedChangesAction, UnsavedChangesPrompt, UpdateDialogAction, UpdateDialogSummary,
    UpdateDialogView, WIDTH_ALERT,
};
use wooly_ui::widgets::{
    action_button_response, panel_frame, segmented_control, ButtonKind,
};
use wooly_ui::{apply_theme, ColorTheme, ThemeColors};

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
fn overwrite_ignores_enter_and_confirm_delete_dialogs_work() {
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
    // Enter MUST NOT auto-confirm destructive Replace.
    harness.key_press(Key::Enter);
    harness.step();
    assert_eq!(*harness.state(), None);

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
fn update_dialog_blocks_escape_handles_available_manual_and_up_to_date_enter() {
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

    // ManualAvailable renders [Later] [View Release] and returns ViewRelease on click.
    let mut manual = Harness::builder()
        .with_size([800.0, 600.0])
        .with_accessibility_check(false)
        .with_context_setup(setup_dark_ctx)
        .build_ui_state(
            |ui, state: &mut Option<UpdateDialogAction>| {
                let view = UpdateDialogView::ManualAvailable(UpdateDialogSummary {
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
    manual.step();
    let m_later = manual.get_by_label("Later").rect();
    let m_view = manual.get_by_label("View Release").rect();
    assert!(m_later.right() <= m_view.left());
    manual.get_by_label("View Release").click();
    manual.step();
    assert_eq!(*manual.state(), Some(UpdateDialogAction::ViewRelease));

    // UpToDate ignores Enter on opening frame, then closes on Enter next frame.
    #[derive(Default)]
    struct UpToDateState {
        open: bool,
        action: Option<UpdateDialogAction>,
    }
    let mut up_to_date = Harness::builder()
        .with_size([800.0, 600.0])
        .with_accessibility_check(false)
        .with_context_setup(setup_dark_ctx)
        .build_ui_state(
            |ui, state: &mut UpToDateState| {
                if state.open && state.action.is_none() {
                    state.action = show_update_dialog_modal(
                        ui.ctx(),
                        &ThemeColors::DARK,
                        UpdateDialogView::UpToDate {
                            current_version: "0.3.0",
                        },
                    );
                }
            },
            UpToDateState::default(),
        );
    up_to_date.state_mut().open = true;
    up_to_date.key_press(Key::Enter);
    up_to_date.step();
    assert_eq!(up_to_date.state().action, None);

    up_to_date.key_press(Key::Enter);
    up_to_date.step();
    assert_eq!(up_to_date.state().action, Some(UpdateDialogAction::Close));
}

#[test]
fn modal_escape_does_not_dismiss_when_combobox_popup_is_open() {
    struct ComboModalState {
        choice: &'static str,
        escaped: bool,
    }
    let mut harness = Harness::builder()
        .with_size([800.0, 600.0])
        .with_accessibility_check(false)
        .with_context_setup(setup_dark_ctx)
        .build_ui_state(
            |ui, state: &mut ComboModalState| {
                if state.escaped {
                    return;
                }
                let res = show_modal_window(
                    ui.ctx(),
                    &ThemeColors::DARK,
                    ModalConfig::blocking("Export Options", WIDTH_ALERT),
                    |ui, _| {
                        egui::ComboBox::from_label("Format")
                            .selected_text(state.choice)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut state.choice, "PNG", "PNG");
                                ui.selectable_value(&mut state.choice, "ORA", "ORA");
                            });
                    },
                );
                if matches!(res, ModalWindowResult::Escaped) {
                    state.escaped = true;
                }
            },
            ComboModalState {
                choice: "PNG",
                escaped: false,
            },
        );
    harness.step();

    // Open the ComboBox popup.
    harness.get_by_label("Format").click();
    harness.step();
    harness.step();
    assert!(
        egui::Popup::is_any_open(&harness.ctx),
        "ComboBox popup should be open"
    );
    assert!(harness.query_by_label("ORA").is_some());

    // First Escape closes the ComboBox popup, NOT the modal.
    harness.key_press(Key::Escape);
    harness.step();
    assert!(
        !harness.state().escaped,
        "Escape while ComboBox popup is open must not dismiss the modal"
    );
    assert!(
        !egui::Popup::is_any_open(&harness.ctx),
        "Escape should close the ComboBox popup"
    );

    // Second Escape (now with no popup open) dismisses the modal.
    harness.key_press(Key::Escape);
    harness.step();
    assert!(
        harness.state().escaped,
        "Escape with no popup open should dismiss the modal"
    );
}

#[test]
fn action_button_response_hover_focus_and_click() {
    #[derive(Default)]
    struct BtnState {
        hovered: bool,
        focused: bool,
        clicks: usize,
        id: Option<egui::Id>,
    }
    let mut harness = Harness::builder()
        .with_size([400.0, 200.0])
        .with_accessibility_check(false)
        .with_context_setup(setup_dark_ctx)
        .build_ui_state(
            |ui, state: &mut BtnState| {
                let resp = action_button_response(ui, &ThemeColors::DARK, "Apply", ButtonKind::Primary);
                state.id = Some(resp.id);
                state.hovered = resp.hovered();
                state.focused = resp.has_focus();
                if resp.clicked() {
                    state.clicks += 1;
                }
            },
            BtnState::default(),
        );
    harness.step();

    harness.get_by_label("Apply").hover();
    harness.step();
    assert!(harness.state().hovered);

    let id = harness.state().id.expect("button id");
    harness.ctx.memory_mut(|m| m.request_focus(id));
    harness.step();
    assert!(harness.state().focused);

    harness.get_by_label("Apply").click();
    harness.step();
    assert_eq!(harness.state().clicks, 1);
}

#[test]
fn segmented_control_supports_keyboard_arrow_navigation() {
    let mut harness = Harness::builder()
        .with_size([400.0, 120.0])
        .with_accessibility_check(false)
        .with_context_setup(setup_dark_ctx)
        .build_ui_state(
            |ui, selected: &mut usize| {
                let _ = segmented_control(ui, &ThemeColors::DARK, &["System", "Dark", "Light"], selected);
            },
            0usize,
        );
    harness.step();
    harness.get_by_label("System").focus();
    harness.step();

    harness.key_press(Key::ArrowRight);
    harness.step();
    assert_eq!(*harness.state(), 1);

    harness.key_press(Key::ArrowRight);
    harness.step();
    assert_eq!(*harness.state(), 2);

    harness.key_press(Key::ArrowLeft);
    harness.step();
    assert_eq!(*harness.state(), 1);
}

#[test]
fn show_tab_strip_handles_actions_context_menu_and_narrow_viewport() {
    struct StripState {
        atlas: CoreIconAtlas,
        actions: Vec<TabStripAction<u64>>,
    }
    let mut harness = Harness::builder()
        .with_size([800.0, 200.0])
        .with_accessibility_check(false)
        .with_context_setup(setup_dark_ctx)
        .build_ui_state(
            |ui, state: &mut StripState| {
                egui::Panel::top("test_strip")
                    .exact_size(TOP_BAR_HEIGHT)
                    .frame(panel_frame(&ThemeColors::DARK, egui::Margin::symmetric(8, 5)))
                    .show(ui, |ui| {
                        let entries = [
                            TabStripEntry {
                                id: 1,
                                title: "First.ora",
                                active: true,
                                modified: true,
                            },
                            TabStripEntry {
                                id: 2,
                                title: "Second.ora",
                                active: false,
                                modified: false,
                            },
                        ];
                        show_tab_strip(
                            ui,
                            &mut state.atlas,
                            TabStripIcons::CORE,
                            &ThemeColors::DARK,
                            &entries,
                            |id| format!("Tab {id}"),
                            |ui| {
                                let _ = ui.button("Demo Item");
                            },
                            &mut state.actions,
                        );
                    });
            },
            StripState {
                atlas: CoreIconAtlas::new(),
                actions: Vec::new(),
            },
        );
    harness.step();

    // Select second tab.
    harness.get_by_label("Second.ora").click();
    harness.step();
    assert!(harness.state().actions.contains(&TabStripAction::Select(2)));

    // Right-click first tab -> context menu -> Duplicate Tab.
    harness.state_mut().actions.clear();
    let first_rect = harness.get_by_label("First.ora").rect();
    let first_click = egui::pos2(first_rect.left() + 24.0, first_rect.center().y);
    harness.input_mut().events.push(egui::Event::PointerMoved(first_click));
    harness.input_mut().events.push(egui::Event::PointerButton {
        pos: first_click,
        button: egui::PointerButton::Secondary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
    harness.input_mut().events.push(egui::Event::PointerButton {
        pos: first_click,
        button: egui::PointerButton::Secondary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
    harness.step();
    harness.get_by_label("Duplicate Tab").click();
    harness.step();
    assert!(harness.state().actions.contains(&TabStripAction::Duplicate(1)));

    // Click New tab button.
    harness.state_mut().actions.clear();
    harness.get_by_label("New tab").click();
    harness.step();
    assert!(harness.state().actions.contains(&TabStripAction::NewTab));

    // Narrow viewport must keep window Close control on-screen.
    let mut narrow = Harness::builder()
        .with_size([220.0, 120.0])
        .with_accessibility_check(false)
        .with_context_setup(setup_dark_ctx)
        .build_ui_state(
            |ui, state: &mut StripState| {
                egui::Panel::top("narrow_strip")
                    .exact_size(TOP_BAR_HEIGHT)
                    .frame(panel_frame(&ThemeColors::DARK, egui::Margin::symmetric(8, 5)))
                    .show(ui, |ui| {
                        let entries = [
                            TabStripEntry {
                                id: 1,
                                title: "LongTabOne.ora",
                                active: true,
                                modified: false,
                            },
                            TabStripEntry {
                                id: 2,
                                title: "LongTabTwo.ora",
                                active: false,
                                modified: false,
                            },
                        ];
                        show_tab_strip(
                            ui,
                            &mut state.atlas,
                            TabStripIcons::CORE,
                            &ThemeColors::DARK,
                            &entries,
                            |_| String::new(),
                            |_| {},
                            &mut state.actions,
                        );
                    });
            },
            StripState {
                atlas: CoreIconAtlas::new(),
                actions: Vec::new(),
            },
        );
    narrow.step();
    let close_rect = narrow.get_by_label("Close").rect();
    assert!(
        close_rect.right() <= 220.0,
        "window Close control pushed off-screen on narrow viewport: {close_rect:?}"
    );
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
                    version: "0.3.0",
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

#[test]
fn check_menu_item_keeps_submenu_popup_compact_and_exposes_checkbox_role() {
    let mut harness = Harness::builder()
        .with_size([900.0, 600.0])
        .with_accessibility_check(false)
        .with_context_setup(setup_dark_ctx)
        .build_ui_state(
            |ui, toggled: &mut bool| {
                ui.menu_button("Layer", |ui| {
                    let _ = menu_item(ui, "New Layer", "Ctrl+Shift+N");
                    let _ = menu_item(ui, "Duplicate Layer", "Ctrl+J");
                    ui.separator();
                    if check_menu_item(ui, *toggled, "Alpha Lock", "") {
                        *toggled = !*toggled;
                    }
                    let _ = check_menu_item(ui, false, "Lock Layer", "");
                });
            },
            true,
        );
    harness.step();
    harness.get_by_label("Layer").click();
    harness.run_steps(3);

    let alpha = harness.get_by_label("Alpha Lock");
    assert_eq!(alpha.accesskit_node().role(), Role::MenuItemCheckBox);
    assert_eq!(
        alpha.accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    let item_width = alpha.rect().width();
    assert!(
        item_width < 260.0,
        "submenu containing check_menu_item must stay compact (not stretch to viewport width), got {item_width}px"
    );

    alpha.click();
    harness.run_steps(2);
    assert!(!*harness.state());
}

#[test]
fn settings_modal_updates_theme_app_toggle_and_checks_updates() {
    struct SettingsState {
        open: bool,
        theme: ColorTheme,
        auto_check: bool,
        gpu: bool,
        checked_now: bool,
    }
    let mut harness = Harness::builder()
        .with_size([800.0, 600.0])
        .with_accessibility_check(false)
        .with_context_setup(setup_dark_ctx)
        .build_ui_state(
            |ui, state: &mut SettingsState| {
                if !state.open {
                    return;
                }
                let mut gpu = state.gpu;
                let out = show_settings_modal(
                    ui.ctx(),
                    &ThemeColors::DARK,
                    state.theme,
                    state.auto_check,
                    |ui, theme| {
                        settings_section_heading(ui, theme, "PERFORMANCE");
                        settings_toggle_row(
                            ui,
                            theme,
                            &mut gpu,
                            "GPU compositing",
                            Some("Hardware-accelerated layer rendering"),
                        );
                    },
                );
                state.gpu = gpu;
                if let Some(t) = out.theme {
                    state.theme = t;
                }
                if let Some(a) = out.check_updates_on_launch {
                    state.auto_check = a;
                }
                if out.check_for_updates {
                    state.checked_now = true;
                    state.open = false;
                } else if out.closed {
                    state.open = false;
                }
            },
            SettingsState {
                open: true,
                theme: ColorTheme::Dark,
                auto_check: true,
                gpu: false,
                checked_now: false,
            },
        );
    harness.step();

    harness.get_by_label("Light").click();
    harness.step();
    assert_eq!(harness.state().theme, ColorTheme::Light);

    let gpu_node = harness.get_by_label("GPU compositing");
    assert_eq!(gpu_node.accesskit_node().role(), Role::CheckBox);
    gpu_node.click();
    harness.step();
    assert!(harness.state().gpu);

    harness.get_by_label("Check for updates on launch").click();
    harness.step();
    assert!(!harness.state().auto_check);

    harness.get_by_label("Check for Updates…").click();
    harness.step();
    assert!(harness.state().checked_now);
    assert!(!harness.state().open);
}
