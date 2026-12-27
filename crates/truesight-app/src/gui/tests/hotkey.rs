//! Click-through shortcut: recording, matching and portals.

use super::support::{
    collect_painted_texts, make_5v5_gui_session, render_at_viewport, run_test_ui,
};
use crate::gui::*;
use eframe::egui::pos2;

#[test]
fn overlay_click_through_unlocks_via_top_bar_button_options_and_ctrl_shift_p_hotkey() {
    let mut app = TrueSightGuiApp::new(make_5v5_gui_session(), None, None);
    app.onboarding_open = false;
    app.session.overlay_mode = true;
    app.session.set_overlay_click_through(true);

    let (tx, rx) = std::sync::mpsc::sync_channel(8);
    app.hotkey_listener = Some(
        crate::gui::hotkey::GlobalHotkeyListener::from_channel_for_test(
            rx,
            "Ctrl+Shift+T (Test Global)",
        ),
    );

    let ctx = egui::Context::default();
    let viewport = vec2(1280.0, 800.0);

    let click_at = |pos: egui::Pos2, app: &mut TrueSightGuiApp| {
        for pressed in [true, false] {
            let _ = run_test_ui(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), viewport)),
                    events: vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::default(),
                        },
                    ],
                    ..Default::default()
                },
                |ui| {
                    app.render_frame(ui);
                },
            );
        }
    };

    let press_key = |key: egui::Key, modifiers: egui::Modifiers, app: &mut TrueSightGuiApp| {
        for pressed in [true, false] {
            let _ = run_test_ui(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), viewport)),
                    events: vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers,
                    }],
                    ..Default::default()
                },
                |ui| {
                    app.render_frame(ui);
                },
            );
        }
    };

    // 1. Top bar renders unlock pill while click-through is ON; clicking it disables click-through.
    let r0 = render_at_viewport(&mut app, &ctx, viewport);
    let unlock_rect = r0
        .overlay_pass_unlock_button
        .expect("top bar unlock button must appear while overlay click-through is ON");
    click_at(unlock_rect.center(), &mut app);
    assert!(
        !app.session.overlay_geometry.click_through,
        "clicking top bar unlock button must disable click-through"
    );
    let r1 = render_at_viewport(&mut app, &ctx, viewport);
    assert!(
        r1.overlay_pass_unlock_button.is_none(),
        "top bar unlock button must disappear once click-through is OFF"
    );

    // 2. Pressing F9 must do NOTHING (reserved cleanly for Dota 2 Pause!).
    press_key(egui::Key::F9, egui::Modifiers::default(), &mut app);
    assert!(
        !app.session.overlay_geometry.click_through,
        "F9 must never toggle TrueSight overlay click-through (reserved for Dota 2 Pause)"
    );

    // 3. Pressing Ctrl+Shift+T toggles click-through ON then back OFF without double-toggling.
    let ctrl_shift = egui::Modifiers {
        ctrl: true,
        shift: true,
        ..Default::default()
    };
    press_key(egui::Key::T, ctrl_shift, &mut app);
    assert!(
        app.session.overlay_geometry.click_through,
        "Ctrl+Shift+T must enable click-through without child viewport double-toggling"
    );
    press_key(egui::Key::T, ctrl_shift, &mut app);
    assert!(
        !app.session.overlay_geometry.click_through,
        "second Ctrl+Shift+T press must disable click-through"
    );

    // 4. Out-of-focus global hotkey event via channel toggles click-through automatically.
    tx.send(crate::gui::hotkey::GlobalHotkeyAction::ToggleOverlayPass)
        .unwrap();
    let _ = render_at_viewport(&mut app, &ctx, viewport);
    assert!(
        app.session.overlay_geometry.click_through,
        "global hotkey channel must enable click-through without focused window key event"
    );
    tx.send(crate::gui::hotkey::GlobalHotkeyAction::ToggleOverlayPass)
        .unwrap();
    let _ = render_at_viewport(&mut app, &ctx, viewport);
    assert!(
        !app.session.overlay_geometry.click_through,
        "second global hotkey event must unlock click-through"
    );
}

#[test]
fn hotkey_ignores_key_repeats_and_processes_multiple_queued_global_presses() {
    let mut app = TrueSightGuiApp::new(make_5v5_gui_session(), None, None);
    app.onboarding_open = false;
    app.session.overlay_mode = true;
    app.session.set_overlay_click_through(false);

    let (tx, rx) = std::sync::mpsc::sync_channel(8);
    app.hotkey_listener = Some(
        crate::gui::hotkey::GlobalHotkeyListener::from_channel_for_test(
            rx,
            "Ctrl+Shift+T (Test Global)",
        ),
    );

    let ctx = egui::Context::default();
    let viewport = vec2(1280.0, 800.0);
    let send_key_event = |key: egui::Key,
                          pressed: bool,
                          repeat: bool,
                          modifiers: egui::Modifiers,
                          app: &mut TrueSightGuiApp| {
        let _ = run_test_ui(
            &ctx,
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), viewport)),
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat,
                    modifiers,
                }],
                ..Default::default()
            },
            |ui| {
                app.render_frame(ui);
            },
        );
    };

    let ctrl_shift = egui::Modifiers {
        ctrl: true,
        shift: true,
        ..Default::default()
    };
    // Initial press toggles ON (`false -> true`), held auto-repeat (`keys_down` active -> egui `repeat: true`)
    // MUST NOT flicker back OFF; release afterwards cleans `keys_down`.
    send_key_event(egui::Key::T, true, false, ctrl_shift, &mut app);
    assert!(
        app.session.overlay_geometry.click_through,
        "initial Ctrl+Shift+T press must toggle overlay click-through ON"
    );
    send_key_event(egui::Key::T, true, true, ctrl_shift, &mut app);
    assert!(
        app.session.overlay_geometry.click_through,
        "repeating Ctrl+Shift+T key event while held must not toggle overlay click-through"
    );
    send_key_event(egui::Key::T, false, false, ctrl_shift, &mut app);

    // Same for F8: initial press toggles overlay OFF (`true -> false`), held auto-repeat MUST NOT flicker back ON.
    send_key_event(
        egui::Key::F8,
        true,
        false,
        egui::Modifiers::default(),
        &mut app,
    );
    assert!(
        !app.session.overlay_mode,
        "initial F8 press must toggle overlay mode OFF"
    );
    send_key_event(
        egui::Key::F8,
        true,
        true,
        egui::Modifiers::default(),
        &mut app,
    );
    assert!(
        !app.session.overlay_mode,
        "repeating F8 key event while held must not toggle overlay mode"
    );
    send_key_event(
        egui::Key::F8,
        false,
        false,
        egui::Modifiers::default(),
        &mut app,
    );
    app.session.set_overlay_mode(true);
    app.session.set_overlay_click_through(false);

    // Enqueue one global press -> toggles ON and updates banner.
    tx.send(crate::gui::hotkey::GlobalHotkeyAction::ToggleOverlayPass)
        .unwrap();
    let _ = render_at_viewport(&mut app, &ctx, viewport);
    assert!(
        app.session.overlay_geometry.click_through,
        "single queued global press must toggle overlay click-through ON"
    );
    let tr = crate::gui::i18n::strings(app.session.ui_language);
    assert_eq!(app.status_banner, tr.status_pass_enabled);

    // Enqueue two distinct global presses in one frame (`true -> false -> true`):
    // resetting `status_banner` proves neither 0 nor 1 execution can pass this assertion.
    app.status_banner = "sentinel".into();
    tx.send(crate::gui::hotkey::GlobalHotkeyAction::ToggleOverlayPass)
        .unwrap();
    tx.send(crate::gui::hotkey::GlobalHotkeyAction::ToggleOverlayPass)
        .unwrap();
    let _ = render_at_viewport(&mut app, &ctx, viewport);
    assert!(
        app.session.overlay_geometry.click_through,
        "two queued global presses in one frame must toggle twice (`true -> false -> true`) without dropping the second"
    );
    assert_eq!(app.status_banner, tr.status_pass_enabled);
}

#[test]
fn wayland_portal_shortcut_syntax_binding_status_and_cancel_handling() {
    use crate::gui::hotkey::{
        PORTAL_PREFERRED_TRIGGER, PortalLoopOutcome, portal_status_label,
        should_fallback_to_xwayland,
    };

    assert_eq!(PORTAL_PREFERRED_TRIGGER, "CTRL+SHIFT+t");
    assert_eq!(
        portal_status_label(None, "Ctrl+Shift+T"),
        "Ctrl+Shift+T (In-App)"
    );
    assert_eq!(
        portal_status_label(Some(""), "Ctrl+Shift+T"),
        "Ctrl+Shift+T (In-App)"
    );
    assert_eq!(
        portal_status_label(Some("   "), "Ctrl+Shift+T"),
        "Ctrl+Shift+T (In-App)"
    );
    assert_eq!(
        portal_status_label(Some("Meta+Shift+T"), "Ctrl+Shift+T"),
        "Meta+Shift+T (Global · Wayland Portal)"
    );

    // Explicit user cancellation (`response_code == 1`) must NEVER fall back to XWayland XGrabKey.
    assert!(!should_fallback_to_xwayland(
        &PortalLoopOutcome::Cancelled,
        true
    ));
    assert!(!should_fallback_to_xwayland(
        &PortalLoopOutcome::Finished,
        true
    ));
    assert!(should_fallback_to_xwayland(
        &PortalLoopOutcome::Unavailable("no portal".into()),
        true
    ));
    assert!(!should_fallback_to_xwayland(
        &PortalLoopOutcome::Unavailable("no portal".into()),
        false
    ));

    #[cfg(target_os = "linux")]
    {
        use crate::gui::hotkey::{
            extract_assigned_trigger_from_pairs, inspect_portal_shortcuts_value,
        };
        use std::collections::HashMap;
        use zbus::zvariant::{OwnedValue, Value};

        let empty: Vec<(String, HashMap<String, Value<'_>>)> = Vec::new();
        let empty_val = Value::from(empty);
        assert_eq!(
            inspect_portal_shortcuts_value(&empty_val, "toggle_overlay_pass"),
            (false, None)
        );

        let mut blank_props: HashMap<String, Value<'_>> = HashMap::new();
        blank_props.insert("description".into(), Value::from("Toggle Overlay"));
        blank_props.insert(
            "trigger_description".into(),
            Value::Value(Box::new(Value::from("   "))),
        );
        let blank_val = Value::from(vec![("toggle_overlay_pass".to_string(), blank_props)]);
        let (listed, trigger) = inspect_portal_shortcuts_value(&blank_val, "toggle_overlay_pass");
        assert!(listed, "listed shortcut id should be detected");
        assert_eq!(
            trigger, None,
            "blank trigger_description must NOT report Global"
        );
        assert_eq!(
            portal_status_label(trigger.as_deref(), "Ctrl+Shift+T"),
            "Ctrl+Shift+T (In-App)"
        );

        let mut bound_props: HashMap<String, Value<'_>> = HashMap::new();
        bound_props.insert("description".into(), Value::from("Toggle Overlay"));
        bound_props.insert("trigger_description".into(), Value::from("Ctrl+Shift+T"));
        let bound_val = Value::Value(Box::new(Value::from(vec![(
            "toggle_overlay_pass".to_string(),
            bound_props,
        )])));
        assert_eq!(
            inspect_portal_shortcuts_value(&bound_val, "toggle_overlay_pass"),
            (true, Some("Ctrl+Shift+T".to_string()))
        );

        let mut changed_bound: HashMap<String, OwnedValue> = HashMap::new();
        changed_bound.insert(
            "trigger_description".into(),
            OwnedValue::try_from(Value::from("Meta+T")).unwrap(),
        );
        let changed_pairs = vec![("toggle_overlay_pass".to_string(), changed_bound)];
        assert_eq!(
            extract_assigned_trigger_from_pairs(&changed_pairs, "toggle_overlay_pass"),
            Some("Meta+T".to_string())
        );

        let mut changed_cleared: HashMap<String, OwnedValue> = HashMap::new();
        changed_cleared.insert(
            "trigger_description".into(),
            OwnedValue::try_from(Value::from("")).unwrap(),
        );
        let cleared_pairs = vec![("toggle_overlay_pass".to_string(), changed_cleared)];
        assert_eq!(
            extract_assigned_trigger_from_pairs(&cleared_pairs, "toggle_overlay_pass"),
            None
        );
    }
}

#[test]
fn pass_hotkey_egui_recording_captures_modified_key_and_rejects_unmodified() {
    use crate::session::{PassHotkey, PassHotkeyKey};

    let ctrl_shift = egui::Modifiers {
        ctrl: true,
        shift: true,
        ..Default::default()
    };
    assert_eq!(
        crate::gui::hotkey::from_egui_key(egui::Key::T, ctrl_shift),
        Some(PassHotkey {
            ctrl: true,
            alt: false,
            shift: true,
            key: PassHotkeyKey::T,
        })
    );

    let alt_only = egui::Modifiers {
        alt: true,
        ..Default::default()
    };
    assert_eq!(
        crate::gui::hotkey::from_egui_key(egui::Key::F10, alt_only),
        Some(PassHotkey {
            ctrl: false,
            alt: true,
            shift: false,
            key: PassHotkeyKey::F10,
        })
    );

    assert_eq!(
        crate::gui::hotkey::from_egui_key(egui::Key::T, egui::Modifiers::default()),
        None,
        "unmodified keys must be rejected when recording pass-through shortcut"
    );
    assert_eq!(
        crate::gui::hotkey::from_egui_key(egui::Key::F9, egui::Modifiers::default()),
        None
    );
}

#[test]
fn custom_pass_hotkey_triggers_in_app_toggle_and_suppresses_old_default() {
    use crate::session::PassHotkey;

    let mut app = TrueSightGuiApp::new(make_5v5_gui_session(), None, None);
    app.onboarding_open = false;
    app.session.overlay_mode = true;
    app.session.set_overlay_click_through(false);

    let custom = PassHotkey::parse("Ctrl+Alt+K").unwrap();
    app.session.set_pass_hotkey(custom);

    let ctx = egui::Context::default();
    let viewport = vec2(1280.0, 800.0);
    let press_key = |key: egui::Key, modifiers: egui::Modifiers, app: &mut TrueSightGuiApp| {
        for pressed in [true, false] {
            let _ = run_test_ui(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), viewport)),
                    events: vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers,
                    }],
                    ..Default::default()
                },
                |ui| {
                    app.render_frame(ui);
                },
            );
        }
    };

    let ctrl_shift = egui::Modifiers {
        ctrl: true,
        shift: true,
        ..Default::default()
    };
    press_key(egui::Key::T, ctrl_shift, &mut app);
    assert!(
        !app.session.overlay_geometry.click_through,
        "old default Ctrl+Shift+T must NOT toggle after switching pass_hotkey to Ctrl+Alt+K"
    );

    let ctrl_alt = egui::Modifiers {
        ctrl: true,
        alt: true,
        ..Default::default()
    };
    press_key(egui::Key::K, ctrl_alt, &mut app);
    assert!(
        app.session.overlay_geometry.click_through,
        "custom Ctrl+Alt+K must toggle click-through ON"
    );
    press_key(egui::Key::K, ctrl_alt, &mut app);
    assert!(
        !app.session.overlay_geometry.click_through,
        "second Ctrl+Alt+K press must toggle click-through OFF"
    );
}

#[test]
fn options_window_shows_wayland_configure_shortcut_button_and_custom_recorder() {
    let mut app = TrueSightGuiApp::new(make_5v5_gui_session(), None, None);
    app.onboarding_open = false;
    app.options_open = true;
    let (_tx, rx) = std::sync::mpsc::sync_channel(8);
    app.hotkey_listener = Some(
        crate::gui::hotkey::GlobalHotkeyListener::from_channel_for_test_with_wayland(
            rx,
            "Ctrl+Shift+T (In-App)",
            true,
        ),
    );
    let ctx = egui::Context::default();
    let mut out = None;
    for _ in 0..2 {
        out = Some(run_test_ui(
            &ctx,
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0))),
                ..Default::default()
            },
            |ui| {
                let _ = app.render_options_window(ui.ctx(), 48.0);
            },
        ));
    }
    let out = out.expect("second pass options window output");
    let mut texts = Vec::new();
    for clipped in &out.shapes {
        collect_painted_texts(&clipped.shape, &mut texts);
    }
    let tr = crate::gui::i18n::strings(app.session.ui_language);
    assert!(
        texts.iter().any(|t| t.contains(tr.pass_hotkey_label)),
        "options window must render PASS HOTKEY section; texts={texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.contains(tr.hotkey_change_btn)),
        "options window must render custom hotkey CHANGE button; texts={texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.contains(tr.configure_shortcut_btn)),
        "options window must render Wayland CONFIGURE SHORTCUT button; texts={texts:?}"
    );
}

#[test]
fn portal_v2_shortcut_routing_and_startup_bind_decisions() {
    use crate::gui::hotkey::{should_bind_on_startup, should_use_configure_shortcuts};

    assert!(!should_use_configure_shortcuts(0));
    assert!(!should_use_configure_shortcuts(1));
    assert!(should_use_configure_shortcuts(2));
    assert!(should_use_configure_shortcuts(3));

    // Startup must always bind when forced or when no shortcut entry is listed yet.
    assert!(should_bind_on_startup(true, true, false, 2));
    assert!(should_bind_on_startup(false, false, false, 1));
    assert!(should_bind_on_startup(false, false, false, 2));

    // When already listed with an active trigger on Portal v2, bind cleanly on startup so
    // KDE KGlobalAccel keeps Activated signals active without prompting.
    assert!(should_bind_on_startup(false, true, true, 2));

    // When listed with empty/unbound trigger (`none,none`) or on Portal v1, skip startup prompt
    // unless force_bind is requested.
    assert!(!should_bind_on_startup(false, true, false, 2));
    assert!(!should_bind_on_startup(false, true, true, 1));
    assert!(!should_bind_on_startup(false, true, false, 1));
}

#[test]
fn modified_f8_pass_hotkey_toggles_click_through_without_closing_overlay() {
    use crate::session::PassHotkey;

    let mut app = TrueSightGuiApp::new(make_5v5_gui_session(), None, None);
    app.onboarding_open = false;
    app.session.overlay_mode = true;
    app.session.set_overlay_click_through(false);
    app.session
        .set_pass_hotkey(PassHotkey::parse("Ctrl+F8").unwrap());

    let ctx = egui::Context::default();
    let viewport = vec2(1280.0, 800.0);
    let ctrl = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };

    // Sending Ctrl+F8 must NOT toggle overlay visibility; it must trigger PASS only.
    for pressed in [true, false] {
        let _ = run_test_ui(
            &ctx,
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), viewport)),
                events: vec![egui::Event::Key {
                    key: egui::Key::F8,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: ctrl,
                }],
                ..Default::default()
            },
            |ui| {
                app.render_frame(ui);
            },
        );
    }
    assert!(
        app.session.overlay_mode,
        "Ctrl+F8 must keep overlay open instead of triggering unmodified F8 visibility toggle"
    );
    assert!(
        app.session.overlay_geometry.click_through,
        "Ctrl+F8 must toggle PASS click-through ON"
    );

    // Sending unmodified F8 still closes the overlay cleanly.
    for pressed in [true, false] {
        let _ = run_test_ui(
            &ctx,
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), viewport)),
                events: vec![egui::Event::Key {
                    key: egui::Key::F8,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| {
                app.render_frame(ui);
            },
        );
    }
    assert!(
        !app.session.overlay_mode,
        "unmodified F8 must close the overlay"
    );
}

#[test]
fn recording_pass_hotkey_consumes_capture_keypress_without_toggling_overlay() {
    use crate::session::PassHotkey;

    let mut app = TrueSightGuiApp::new(make_5v5_gui_session(), None, None);
    app.onboarding_open = false;
    app.options_open = true;
    app.hotkey_recording = true;
    app.session.overlay_mode = true;
    app.session.set_overlay_click_through(false);

    let ctx = egui::Context::default();
    let viewport = vec2(1280.0, 800.0);
    let send_key = |key: egui::Key, modifiers: egui::Modifiers, app: &mut TrueSightGuiApp| {
        for pressed in [true, false] {
            let _ = run_test_ui(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), viewport)),
                    events: vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers,
                    }],
                    ..Default::default()
                },
                |ui| {
                    app.render_frame(ui);
                },
            );
        }
    };

    let ctrl_alt = egui::Modifiers {
        ctrl: true,
        alt: true,
        ..Default::default()
    };
    send_key(egui::Key::K, ctrl_alt, &mut app);
    assert_eq!(
        app.session.pass_hotkey,
        PassHotkey::parse("Ctrl+Alt+K").unwrap()
    );
    assert!(!app.hotkey_recording);
    assert!(
        !app.session.overlay_geometry.click_through,
        "capture keypress Ctrl+Alt+K must NOT immediately toggle click-through on the capture frame"
    );

    // Next Ctrl+Alt+K press activates the newly recorded binding.
    send_key(egui::Key::K, ctrl_alt, &mut app);
    assert!(
        app.session.overlay_geometry.click_through,
        "subsequent Ctrl+Alt+K press must toggle click-through ON"
    );

    // Also test recording Ctrl+F8 while overlay is open: must neither close overlay nor toggle PASS.
    app.hotkey_recording = true;
    app.session.set_overlay_click_through(false);
    let ctrl = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    send_key(egui::Key::F8, ctrl, &mut app);
    assert_eq!(
        app.session.pass_hotkey,
        PassHotkey::parse("Ctrl+F8").unwrap()
    );
    assert!(!app.hotkey_recording);
    assert!(app.session.overlay_mode);
    assert!(!app.session.overlay_geometry.click_through);
}

#[test]
fn recording_pass_hotkey_suppresses_queued_global_action_on_capture_frame() {
    use crate::gui::hotkey::{GlobalHotkeyAction, GlobalHotkeyListener};
    use crate::session::PassHotkey;

    let mut app = TrueSightGuiApp::new(make_5v5_gui_session(), None, None);
    let (tx, rx) = std::sync::mpsc::sync_channel(8);
    app.hotkey_listener = Some(GlobalHotkeyListener::from_channel_for_test(
        rx,
        "Ctrl+Shift+T (Global)",
    ));
    app.onboarding_open = false;
    app.options_open = true;
    app.hotkey_recording = true;
    app.session.overlay_mode = true;
    app.session.set_overlay_click_through(false);

    let ctx = egui::Context::default();
    let viewport = vec2(1280.0, 800.0);
    let ctrl_shift = egui::Modifiers {
        ctrl: true,
        shift: true,
        ..Default::default()
    };

    // Re-record current Ctrl+Shift+T while the global shortcut thread also enqueues
    // ToggleOverlayPass in the same frame: must save without toggling PASS.
    tx.send(GlobalHotkeyAction::ToggleOverlayPass).unwrap();
    let _ = run_test_ui(
        &ctx,
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), viewport)),
            events: vec![egui::Event::Key {
                key: egui::Key::T,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: ctrl_shift,
            }],
            ..Default::default()
        },
        |ui| {
            app.render_frame(ui);
        },
    );
    let _ = run_test_ui(
        &ctx,
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), viewport)),
            events: vec![egui::Event::Key {
                key: egui::Key::T,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: ctrl_shift,
            }],
            ..Default::default()
        },
        |ui| {
            app.render_frame(ui);
        },
    );

    assert_eq!(app.session.pass_hotkey, PassHotkey::default());
    assert!(!app.hotkey_recording);
    assert!(
        !app.session.overlay_geometry.click_through,
        "queued global ToggleOverlayPass on capture frame must NOT toggle PASS"
    );

    // Subsequent global action when not recording works normally.
    tx.send(GlobalHotkeyAction::ToggleOverlayPass).unwrap();
    let _ = run_test_ui(
        &ctx,
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), viewport)),
            ..Default::default()
        },
        |ui| {
            app.render_frame(ui);
        },
    );
    assert!(
        app.session.overlay_geometry.click_through,
        "subsequent global ToggleOverlayPass outside capture frame must toggle PASS ON"
    );
}
