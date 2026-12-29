//! Dragging and resizing the overlay.

use super::support::{collect_painted_texts, make_5v5_gui_session, run_test_ui};
use crate::gui::*;
use eframe::egui::pos2;

#[test]
fn overlay_drag_and_resize_handles_emit_start_drag_and_begin_resize_commands() {
    let mut app = TrueSightGuiApp::new(make_5v5_gui_session(), None, None);
    app.onboarding_open = false;
    app.overlay_resized_by_app = false;
    app.session.overlay_mode = true;
    app.session.set_overlay_click_through(false);

    let ctx = egui::Context::default();

    // Hold-and-drag workflow + Wayland pointer release reset + vertical expandability + reset + icons
    let run_overlay_at =
        |vp_size: egui::Vec2, events: Vec<egui::Event>, app: &mut TrueSightGuiApp| {
            let mut panel_out = None;
            let full_output = run_test_ui(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), vp_size)),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        panel_out = Some(app.render_overlay_panel(ui));
                    });
                },
            );
            (panel_out.expect("overlay panel output"), full_output)
        };

    fn count_user_textured_meshes(shape: &egui::epaint::Shape) -> usize {
        match shape {
            egui::epaint::Shape::Mesh(m) => {
                usize::from(m.texture_id != egui::TextureId::Managed(0))
            }
            egui::epaint::Shape::Vec(v) => v.iter().map(count_user_textured_meshes).sum(),
            _ => 0,
        }
    }

    let vp_compact = egui::vec2(380.0, 230.0);
    let (initial, initial_full) = run_overlay_at(vp_compact, vec![], &mut app);
    assert!(initial.drag_handle.width() > 0.0 && initial.drag_handle.height() > 0.0);
    assert!(initial.resize_handle.width() > 0.0 && initial.resize_handle.height() > 0.0);
    assert!(initial.reset_button.width() > 0.0 && initial.reset_button.height() > 0.0);
    assert!(!initial.drag_started);
    assert!(!initial.resize_started);
    assert_eq!(app.textures.heroes.len(), 128);
    assert_eq!(
        app.textures.items.len(),
        truesight_adapters::item_repo::embedded_item_ids().len()
    );
    let draft_tex_meshes: usize = initial_full
        .shapes
        .iter()
        .map(|c| count_user_textured_meshes(&c.shape))
        .sum();
    assert!(
        draft_tex_meshes > 0,
        "overlay draft view must paint hero portrait meshes"
    );

    // 1. Plain click without holding + moving >= 3pt must NOT trigger StartDrag.
    let drag_start = initial.drag_handle.center();
    let (arm_out, arm_full) = run_overlay_at(
        vp_compact,
        vec![
            egui::Event::PointerMoved(drag_start),
            egui::Event::PointerButton {
                pos: drag_start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
        ],
        &mut app,
    );
    assert!(!arm_out.drag_started);
    assert!(
        !arm_full
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .unwrap()
            .commands
            .iter()
            .any(|c| matches!(c, egui::ViewportCommand::StartDrag))
    );

    let (release_out, release_full) = run_overlay_at(
        vp_compact,
        vec![egui::Event::PointerButton {
            pos: drag_start,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        }],
        &mut app,
    );
    assert!(!release_out.drag_started);
    assert!(
        !release_full
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .unwrap()
            .commands
            .iter()
            .any(|c| matches!(c, egui::ViewportCommand::StartDrag))
    );
    assert!(app.overlay_drag_armed.is_none());

    // 2. Press + hold + move >= 3pt emits StartDrag AND resets pointer state (fixing Wayland stuck drag).
    let _ = run_overlay_at(
        vp_compact,
        vec![
            egui::Event::PointerMoved(drag_start),
            egui::Event::PointerButton {
                pos: drag_start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
        ],
        &mut app,
    );
    let drag_end = drag_start + egui::vec2(12.0, 6.0);
    let (drag_out, drag_full) = run_overlay_at(
        vp_compact,
        vec![egui::Event::PointerMoved(drag_end)],
        &mut app,
    );
    assert!(drag_out.drag_started);
    let root_drag_cmds = &drag_full
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .expect("viewport output")
        .commands;
    assert!(
        root_drag_cmds
            .iter()
            .any(|cmd| matches!(cmd, egui::ViewportCommand::StartDrag)),
        "expected ViewportCommand::StartDrag, got {root_drag_cmds:?}"
    );
    assert!(
        !ctx.input(|i| i.pointer.primary_down()),
        "StartDrag must clear stuck primary_down state on Wayland/KWin"
    );
    let (after_move_out, _) = run_overlay_at(
        vp_compact,
        vec![egui::Event::PointerMoved(drag_end + egui::vec2(10.0, 5.0))],
        &mut app,
    );
    assert!(
        !after_move_out.drag_started,
        "moving cursor after drag completes without holding must never re-trigger StartDrag"
    );

    // 3. Hold + move >= 3pt on resize handle emits BeginResize(SouthEast) and resets pointer state.
    let resize_start = initial.resize_handle.center();
    let _ = run_overlay_at(
        vp_compact,
        vec![
            egui::Event::PointerMoved(resize_start),
            egui::Event::PointerButton {
                pos: resize_start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
        ],
        &mut app,
    );
    let resize_end = resize_start + egui::vec2(10.0, 8.0);
    let (resize_out, resize_full) = run_overlay_at(
        vp_compact,
        vec![egui::Event::PointerMoved(resize_end)],
        &mut app,
    );
    assert!(resize_out.resize_started);
    let root_resize_cmds = &resize_full
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .expect("viewport output")
        .commands;
    assert!(
        root_resize_cmds.iter().any(|cmd| matches!(
            cmd,
            egui::ViewportCommand::BeginResize(egui::ResizeDirection::SouthEast)
        )),
        "expected ViewportCommand::BeginResize(SouthEast), got {root_resize_cmds:?}"
    );
    assert!(!ctx.input(|i| i.pointer.primary_down()));

    // 4. Vertical & horizontal expansion scales overlay frame, resize corner, and item build textures.
    let (tall_out, _) = run_overlay_at(egui::vec2(460.0, 520.0), vec![], &mut app);
    assert!(
        tall_out.rect.height() >= 500.0 && tall_out.resize_handle.bottom() >= 500.0,
        "vertical overlay resize must expand painted panel & corner handle: rect={:?}, resize={:?}",
        tall_out.rect,
        tall_out.resize_handle
    );

    if !app.session.is_post_draft_build_view() {
        app.session.toggle_post_draft_build_view();
    }
    assert!(app.session.is_post_draft_build_view());
    let (_, build_full) = run_overlay_at(egui::vec2(460.0, 320.0), vec![], &mut app);
    let build_tex_meshes: usize = build_full
        .shapes
        .iter()
        .map(|c| count_user_textured_meshes(&c.shape))
        .sum();
    assert!(
        build_tex_meshes > 0,
        "overlay post-draft build view must paint Dota 2 item icons"
    );

    // 5. Clicking overlay reset icon button clears the draft.
    let (compact_now, _) = run_overlay_at(vp_compact, vec![], &mut app);
    let reset_pt = compact_now.reset_button.center();
    for pressed in [true, false] {
        let _ = run_overlay_at(
            vp_compact,
            vec![
                egui::Event::PointerMoved(reset_pt),
                egui::Event::PointerButton {
                    pos: reset_pt,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::default(),
                },
            ],
            &mut app,
        );
    }
    assert!(
        app.session.draft.allies.iter().all(Option::is_none)
            && app.session.draft.enemies.iter().all(Option::is_none),
        "clicking overlay reset icon must clear the active draft"
    );

    // 6. When click-through is active, overlay shows clean PASS badge and ignores handle drags.
    app.session.set_overlay_click_through(true);
    let (locked_out, locked_full) = run_overlay_at(
        vp_compact,
        vec![
            egui::Event::PointerMoved(drag_start),
            egui::Event::PointerButton {
                pos: drag_start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
            egui::Event::PointerMoved(drag_end),
        ],
        &mut app,
    );
    assert!(!locked_out.drag_started);
    assert!(!locked_out.resize_started);
    let mut texts = Vec::new();
    for clipped in &locked_full.shapes {
        collect_painted_texts(&clipped.shape, &mut texts);
    }
    assert!(
        texts.iter().any(|t| t == "PASS"),
        "locked overlay must show PASS indicator; texts={texts:?}"
    );
}

#[test]
fn overlay_resize_grip_remains_inside_minimum_280x160_viewport_and_starts_resize() {
    let mut app = TrueSightGuiApp::new(make_5v5_gui_session(), None, None);
    app.onboarding_open = false;
    app.overlay_resized_by_app = false;
    app.session.overlay_mode = true;
    app.session.set_overlay_click_through(false);

    let ctx = egui::Context::default();
    let min_vp = vec2(280.0, 160.0);
    let screen_rect = Rect::from_min_size(pos2(0.0, 0.0), min_vp);
    let run_min_overlay = |events: Vec<egui::Event>, app: &mut TrueSightGuiApp| {
        let mut out = None;
        let full = run_test_ui(
            &ctx,
            egui::RawInput {
                screen_rect: Some(screen_rect),
                events,
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        out = Some(app.render_overlay_panel(ui));
                    });
            },
        );
        (out.expect("overlay panel output"), full)
    };

    let (initial, _) = run_min_overlay(vec![], &mut app);
    assert!(
        screen_rect.contains_rect(initial.resize_handle)
            && initial.resize_handle.width() >= 10.0
            && initial.resize_handle.height() >= 10.0,
        "resize handle {:?} must stay completely inside minimum 280x160 viewport {:?}",
        initial.resize_handle,
        screen_rect
    );

    let start = initial.resize_handle.center();
    let _ = run_min_overlay(
        vec![
            egui::Event::PointerMoved(start),
            egui::Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
        ],
        &mut app,
    );
    let (dragged, full) = run_min_overlay(
        vec![egui::Event::PointerMoved(start + vec2(8.0, 6.0))],
        &mut app,
    );
    assert!(
        dragged.resize_started,
        "holding and dragging minimum-size resize handle must initiate BeginResize"
    );
    let cmds = &full
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .expect("root viewport output")
        .commands;
    assert!(
        cmds.iter().any(|c| matches!(
            c,
            egui::ViewportCommand::BeginResize(egui::ResizeDirection::SouthEast)
        )),
        "expected BeginResize(SouthEast), got {cmds:?}"
    );
}

#[test]
fn live_overlay_viewport_suppresses_corrective_commands_during_active_wm_resize_and_settles() {
    let mut session = AppSession::new().unwrap();
    session.overlay_mode = true;
    session.set_known_monitors(vec![crate::session::MonitorRect::new(
        0.0, 0.0, 1920.0, 1080.0,
    )]);
    session.overlay_geometry = crate::session::OverlayGeometry {
        x: 1500.0,
        y: 780.0,
        width: 380.0,
        height: 230.0,
        click_through: false,
    };
    let mut app = TrueSightGuiApp::new(session, None, None);
    let ctx = egui::Context::default();

    // Simulate BeginResize(SouthEast) having armed WM modal resize (pointer cleared by egui).
    app.overlay_viewport_sync.begin_wm_gesture();

    let run_sync_tick_with_events =
        |app: &mut TrueSightGuiApp, x: f32, y: f32, w: f32, h: f32, events: Vec<egui::Event>| {
            let mut raw_input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h))),
                events,
                ..Default::default()
            };
            raw_input.viewports.insert(
                egui::ViewportId::ROOT,
                egui::ViewportInfo {
                    monitor_size: Some(vec2(1920.0, 1080.0)),
                    native_pixels_per_point: Some(1.0),
                    outer_rect: Some(Rect::from_min_size(pos2(x, y), vec2(w, h))),
                    inner_rect: Some(Rect::from_min_size(pos2(x, y), vec2(w, h))),
                    ..Default::default()
                },
            );
            let out = run_test_ui(&ctx, raw_input, |ui| {
                app.sync_live_overlay_viewport_geometry(ui.ctx());
            });
            out.viewport_output
                .get(&egui::ViewportId::ROOT)
                .map(|v| v.commands.clone())
                .unwrap_or_default()
        };

    // 8 consecutive frames of OS WM_SIZING expansion past the bottom-right monitor edge:
    // sync must NOT emit fighting OuterPosition or InnerSize commands while size changes.
    for step in 0..8 {
        let w = 380.0 + (step as f32) * 14.0;
        let h = 230.0 + (step as f32) * 18.0;
        let cmds = run_sync_tick_with_events(&mut app, 1500.0, 780.0, w, h, Vec::new());
        assert!(
            !cmds.iter().any(|c| matches!(
                c,
                egui::ViewportCommand::OuterPosition(_) | egui::ViewportCommand::InnerSize(_)
            )),
            "tick {step}: active OS resize must suppress fighting viewport commands, got: {cmds:?}"
        );
    }

    // Holding the expanded rectangle steady WITHOUT releasing the native grab must keep
    // clamping suppressed across arbitrary idle ticks (user pauses mid-resize).
    let final_w = 380.0 + 7.0 * 14.0;
    let final_h = 230.0 + 7.0 * 18.0;
    for hold_tick in 0..10 {
        let cmds = run_sync_tick_with_events(&mut app, 1500.0, 780.0, final_w, final_h, Vec::new());
        assert!(
            !cmds.iter().any(|c| matches!(
                c,
                egui::ViewportCommand::OuterPosition(_) | egui::ViewportCommand::InnerSize(_)
            )),
            "hold_tick {hold_tick}: held pause before release must keep clamp suppressed, got: {cmds:?}"
        );
    }

    // Once the user releases (or OS modal resize returns control to pointer events), 5 steady
    // frames let the settle window flush and emit 1 final clamp command with 0 oscillation.
    let mut settled_cmds = Vec::new();
    for tick in 0..6 {
        let events = if tick == 0 {
            vec![egui::Event::PointerButton {
                pos: pos2(10.0, 10.0),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::default(),
            }]
        } else {
            Vec::new()
        };
        let cmds = run_sync_tick_with_events(&mut app, 1500.0, 780.0, final_w, final_h, events);
        settled_cmds.extend(cmds);
    }
    let pos_cmds = settled_cmds
        .iter()
        .filter(|c| matches!(c, egui::ViewportCommand::OuterPosition(_)))
        .count();
    assert_eq!(
        pos_cmds, 1,
        "after WM resize settles post-release, sync must emit exactly 1 final OuterPosition clamp: {settled_cmds:?}"
    );
    assert!(
        app.session.overlay_geometry.y + app.session.overlay_geometry.height <= 1080.0 + 0.5,
        "clamped overlay must fit inside monitor height after settle: {:?}",
        app.session.overlay_geometry
    );
}

#[test]
fn live_overlay_viewport_resumes_clamp_when_pointer_resumes_after_held_pause() {
    let mut session = AppSession::new().unwrap();
    session.overlay_mode = true;
    session.set_known_monitors(vec![crate::session::MonitorRect::new(
        0.0, 0.0, 1920.0, 1080.0,
    )]);
    session.overlay_geometry = crate::session::OverlayGeometry {
        x: 1500.0,
        y: 780.0,
        width: 478.0,
        height: 356.0,
        click_through: false,
    };
    let mut app = TrueSightGuiApp::new(session, None, None);
    let ctx = egui::Context::default();
    app.overlay_viewport_sync.begin_wm_gesture();

    let run_tick = |app: &mut TrueSightGuiApp, events: Vec<egui::Event>| {
        let mut raw_input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(478.0, 356.0))),
            events,
            ..Default::default()
        };
        raw_input.viewports.insert(
            egui::ViewportId::ROOT,
            egui::ViewportInfo {
                monitor_size: Some(vec2(1920.0, 1080.0)),
                native_pixels_per_point: Some(1.0),
                outer_rect: Some(Rect::from_min_size(pos2(1500.0, 780.0), vec2(478.0, 356.0))),
                inner_rect: Some(Rect::from_min_size(pos2(1500.0, 780.0), vec2(478.0, 356.0))),
                ..Default::default()
            },
        );
        run_test_ui(&ctx, raw_input, |ui| {
            app.sync_live_overlay_viewport_geometry(ui.ctx());
        })
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|v| v.commands.clone())
        .unwrap_or_default()
    };

    for _ in 0..8 {
        let cmds = run_tick(&mut app, Vec::new());
        assert!(!cmds.iter().any(|c| matches!(
            c,
            egui::ViewportCommand::OuterPosition(_) | egui::ViewportCommand::InnerSize(_)
        )));
    }

    // Cursor leave (`PointerGone` / WM_MOUSELEAVE) during a held pause must NOT end the native grab.
    for tick in 0..6 {
        let events = if tick == 0 {
            vec![egui::Event::PointerGone]
        } else {
            Vec::new()
        };
        let cmds = run_tick(&mut app, events);
        assert!(
            !cmds.iter().any(|c| matches!(
                c,
                egui::ViewportCommand::OuterPosition(_) | egui::ViewportCommand::InnerSize(_)
            )),
            "tick {tick}: PointerGone without button release must keep clamp suppressed: {cmds:?}"
        );
    }

    // Windows WM_SIZING consumes WM_LBUTTONUP when exiting modal resize; cursor motion resumes instead.
    let mut post_move_cmds = Vec::new();
    for tick in 0..6 {
        let events = if tick == 0 {
            vec![egui::Event::PointerMoved(pos2(20.0, 20.0))]
        } else {
            Vec::new()
        };
        post_move_cmds.extend(run_tick(&mut app, events));
    }
    assert!(
        post_move_cmds
            .iter()
            .any(|c| matches!(c, egui::ViewportCommand::OuterPosition(_))),
        "resumed pointer motion after WM exit must settle and clamp once: {post_move_cmds:?}"
    );
}

#[test]
fn live_overlay_viewport_suppresses_unannounced_continuous_os_resize_motion() {
    let mut session = AppSession::new().unwrap();
    session.overlay_mode = true;
    session.set_known_monitors(vec![crate::session::MonitorRect::new(
        0.0, 0.0, 1920.0, 1080.0,
    )]);
    session.overlay_geometry = crate::session::OverlayGeometry {
        x: 1540.0,
        y: 800.0,
        width: 380.0,
        height: 230.0,
        click_through: false,
    };
    let mut app = TrueSightGuiApp::new(session, None, None);
    let ctx = egui::Context::default();

    let run_sync_tick = |app: &mut TrueSightGuiApp, w: f32, h: f32| {
        let mut raw_input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h))),
            ..Default::default()
        };
        raw_input.viewports.insert(
            egui::ViewportId::ROOT,
            egui::ViewportInfo {
                monitor_size: Some(vec2(1920.0, 1080.0)),
                native_pixels_per_point: Some(1.0),
                outer_rect: Some(Rect::from_min_size(pos2(1540.0, 800.0), vec2(w, h))),
                inner_rect: Some(Rect::from_min_size(pos2(1540.0, 800.0), vec2(w, h))),
                ..Default::default()
            },
        );
        run_test_ui(&ctx, raw_input, |ui| {
            app.sync_live_overlay_viewport_geometry(ui.ctx());
        })
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|v| v.commands.clone())
        .unwrap_or_default()
    };

    // Frame 0 baseline inside monitor, frames 1..5 simulate continuous native OS border resize
    // past the right/bottom edge without going through our resize handle.
    let _ = run_sync_tick(&mut app, 380.0, 230.0);
    let mut late_motion_cmds = Vec::new();
    for step in 1..=5 {
        let w = 380.0 + (step as f32) * 16.0;
        let h = 230.0 + (step as f32) * 16.0;
        let cmds = run_sync_tick(&mut app, w, h);
        if step >= 2 {
            late_motion_cmds.extend(cmds);
        }
    }
    assert!(
        !late_motion_cmds.iter().any(|c| matches!(
            c,
            egui::ViewportCommand::OuterPosition(_) | egui::ViewportCommand::InnerSize(_)
        )),
        "continuous OS resize motion must pause corrective commands rather than vibrating: {late_motion_cmds:?}"
    );
}

#[test]
fn live_overlay_viewport_fractional_dpi_and_boundary_clamp_do_not_oscillate() {
    for ppp in [1.25_f32, 1.5_f32, 1.75_f32] {
        let mon_w_px = (1920.0_f32 * ppp).round();
        let mon_h_px = (1080.0_f32 * ppp).round();
        let mut session = AppSession::new().unwrap();
        session.overlay_mode = true;
        session.set_known_monitors(vec![crate::session::MonitorRect::new(
            0.0, 0.0, mon_w_px, mon_h_px,
        )]);
        // Active Dota capture strip on top of the monitor, forcing lower clamp boundary.
        session.set_active_capture_strip_rect(Some((
            (180.0 * ppp).round(),
            (20.0 * ppp).round(),
            (1560.0 * ppp).round(),
            (72.0 * ppp).round(),
        )));
        session.overlay_geometry = crate::session::OverlayGeometry {
            x: 1545.0,
            y: 45.0,
            width: 391.0,
            height: 241.0,
            click_through: false,
        };
        let mut app = TrueSightGuiApp::new(session, None, None);
        let ctx = egui::Context::default();

        // Simulate Win32 integer-pixel SetWindowPos quantization + 1px DWM outer vs inner delta.
        let quantize = |v: f32| (v * ppp).floor() / ppp;
        let mut live_x = quantize(1545.3);
        let mut live_y = quantize(45.2);
        let mut live_w = quantize(391.4);
        let mut live_h = quantize(241.3);
        let mut total_pos_cmds = 0usize;
        let mut total_size_cmds = 0usize;

        for tick in 0..15 {
            let dwm_pad = if tick % 2 == 0 { 1.0 / ppp } else { 0.0 };
            let mut raw_input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(live_w, live_h))),
                ..Default::default()
            };
            raw_input.viewports.insert(
                egui::ViewportId::ROOT,
                egui::ViewportInfo {
                    monitor_size: Some(vec2(mon_w_px / ppp, mon_h_px / ppp)),
                    native_pixels_per_point: Some(ppp),
                    outer_rect: Some(Rect::from_min_size(
                        pos2(live_x, live_y),
                        vec2(live_w + dwm_pad, live_h + dwm_pad),
                    )),
                    inner_rect: Some(Rect::from_min_size(
                        pos2(live_x, live_y),
                        vec2(live_w, live_h),
                    )),
                    ..Default::default()
                },
            );
            let out = run_test_ui(&ctx, raw_input, |ui| {
                app.sync_live_overlay_viewport_geometry(ui.ctx());
            });
            let cmds = out
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .map(|v| v.commands.clone())
                .unwrap_or_default();
            for cmd in cmds {
                match cmd {
                    egui::ViewportCommand::OuterPosition(p) => {
                        total_pos_cmds += 1;
                        live_x = quantize(p.x);
                        live_y = quantize(p.y);
                    }
                    egui::ViewportCommand::InnerSize(s) => {
                        total_size_cmds += 1;
                        live_w = quantize(s.x);
                        live_h = quantize(s.y);
                    }
                    _ => {}
                }
            }
        }

        assert!(
            total_pos_cmds <= 1,
            "ppp={ppp}: fractional DPI quantization must converge with <=1 OuterPosition command, emitted {total_pos_cmds}"
        );
        assert!(
            total_size_cmds <= 1,
            "ppp={ppp}: fractional DPI quantization must converge with <=1 InnerSize command, emitted {total_size_cmds}"
        );
    }
}

/// The overlay at (100, 300) on a 1920x1080 monitor, with the size that the app asked for last.
struct Resized {
    app: TrueSightGuiApp,
    ctx: egui::Context,
    size: Vec2,
}

impl Resized {
    fn new() -> Self {
        let mut app = TrueSightGuiApp::new(make_5v5_gui_session(), None, None);
        app.onboarding_open = false;
        app.overlay_resized_by_app = true;
        app.session.overlay_mode = true;
        app.session.set_overlay_click_through(false);
        let monitor = crate::session::MonitorRect::new(0.0, 0.0, 1920.0, 1080.0);
        app.session.set_known_monitors(vec![monitor]);
        Self {
            app,
            ctx: egui::Context::default(),
            size: vec2(380.0, 230.0),
        }
    }

    /// One frame; returns every command except the size, which is applied like a window does.
    fn frame(&mut self, events: Vec<egui::Event>) -> Vec<egui::ViewportCommand> {
        let window = Rect::from_min_size(pos2(100.0, 300.0), self.size);
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, self.size)),
            events,
            ..Default::default()
        };
        let info = input.viewports.entry(egui::ViewportId::ROOT).or_default();
        (info.outer_rect, info.inner_rect) = (Some(window), Some(window));
        let app = &mut self.app;
        let output = run_test_ui(&self.ctx, input, |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| app.render_overlay_panel(ui));
        });
        let mut others = output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .clone();
        others.retain(|command| {
            if let egui::ViewportCommand::InnerSize(size) = command {
                self.size = *size;
            }
            !matches!(command, egui::ViewportCommand::InnerSize(_))
        });
        others
    }

    fn button(&mut self, pos: egui::Pos2, pressed: bool) {
        let button = egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        self.frame(vec![egui::Event::PointerMoved(pos), button]);
    }
}

#[test]
fn the_app_resizes_the_overlay_without_the_window_system_or_leaving_the_monitor() {
    let mut overlay = Resized::new();
    let corner = |overlay: &Resized| (overlay.size - vec2(4.0, 4.0)).to_pos2();
    let start = corner(&overlay);
    overlay.button(start, true);
    for (moved, expected) in [
        (vec2(60.0, 90.0), vec2(440.0, 320.0)),
        (vec2(100.0, 120.0), vec2(480.0, 350.0)),
        // To the bottom of the screen and past it, where Windows would snap the window.
        (vec2(100.0, 2000.0), vec2(480.0, 720.0)),
        (vec2(-900.0, -900.0), vec2(280.0, 160.0)),
        (vec2(20.0, 10.0), vec2(400.0, 240.0)),
    ] {
        let mut commands = overlay.frame(vec![
            egui::Event::PointerGone,
            egui::Event::PointerMoved(start + moved),
        ]);
        commands.extend(overlay.frame(Vec::new()));
        assert_eq!(overlay.size, expected);
        let native = commands.iter().any(|command| {
            matches!(
                command,
                egui::ViewportCommand::BeginResize(_) | egui::ViewportCommand::OuterPosition(_)
            )
        });
        assert!(!native, "{commands:?}");
    }
    let end = corner(&overlay);
    overlay.button(end, false);
    overlay.frame(vec![egui::Event::PointerMoved(end + vec2(80.0, 80.0))]);
    assert_eq!(overlay.size, vec2(400.0, 240.0), "released");

    let monitor = crate::session::MonitorRect::new(0.0, 0.0, 560.0, 700.0);
    overlay.app.session.set_known_monitors(vec![monitor]);
    overlay.button(end, true);
    overlay.frame(vec![egui::Event::PointerMoved(end + vec2(900.0, 900.0))]);
    assert_eq!(overlay.size, vec2(460.0, 400.0), "up to the edges");
}

#[test]
fn windows_cannot_snap_an_overlay_that_the_app_resizes() {
    let builder = crate::gui::overlay_sync::without_snapping(egui::ViewportBuilder::default());
    assert_eq!(builder.resizable, Some(false));
    assert_eq!(builder.maximize_button, Some(false));
}
