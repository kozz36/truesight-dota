//! Wayland compositor events: queued geometry, resize pacing and lost outputs.

use crate::AppSession;
use crate::gui::TrueSightGuiApp;
use crate::gui::overlay_backend::{
    LogicalOutputBounds, OverlayBackendKind, compute_drag_margin_step, compute_resize_step,
};
use crate::session::OverlayGeometry;
use eframe::egui::{self};

#[cfg(target_os = "linux")]
#[test]
fn queued_picks_geometry_event_does_not_overwrite_build_geometry_on_gsi_transition() {
    use crate::gui::overlay_backend::{LayerCommand, LayerEvent};
    use crate::gui::wayland_layer::WaylandLayerHandle;
    use truesight_core::ports::DraftEvent;

    let mut session = AppSession::new().unwrap();
    session.overlay_mode = true;
    session.overlay_geometry = OverlayGeometry {
        x: 24.0,
        y: 96.0,
        width: 380.0,
        height: 230.0,
        click_through: false,
    };
    session.build_overlay_geometry = OverlayGeometry {
        x: 600.0,
        y: 450.0,
        width: 420.0,
        height: 168.0,
        click_through: false,
    };

    let (cmd_tx, cmd_rx) =
        smithay_client_toolkit::reexports::calloop::channel::channel::<LayerCommand>();
    let (event_tx, event_rx) = std::sync::mpsc::channel::<LayerEvent>();

    let mut app = TrueSightGuiApp::new(session, None, None);
    app.wayland_layer = Some(WaylandLayerHandle::from_test_channels(cmd_tx, event_rx));
    app.wayland_layer_visible = true;
    app.last_overlay_is_post_draft = Some(false);
    app.wayland_layer_size = (380, 230);

    // GSI transitions from Hero Selection (Picks) to Game In Progress (Build).
    app.session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
        game_time_secs: 0,
    });
    assert!(app.session.is_post_draft_build_view());

    // A final Picks drag/resize event from the compositor was still queued in event_rx.
    event_tx
        .send(LayerEvent::GeometryChanged {
            is_post_draft: false,
            x: 120,
            y: 230,
            width: 380,
            height: 230,
            persist: true,
        })
        .unwrap();

    let main_ctx = egui::Context::default();
    app.step_wayland_layer_overlay(&main_ctx);

    assert_eq!(app.session.overlay_geometry.x, 120.0);
    assert_eq!(app.session.overlay_geometry.y, 230.0);
    assert_eq!(app.session.overlay_geometry.width, 380.0);
    assert_eq!(app.session.overlay_geometry.height, 230.0);

    assert_eq!(app.session.build_overlay_geometry.x, 600.0);
    assert_eq!(app.session.build_overlay_geometry.y, 450.0);
    assert_eq!(app.session.build_overlay_geometry.width, 420.0);
    assert_eq!(app.session.build_overlay_geometry.height, 168.0);
    assert_eq!(app.wayland_layer_size, (420, 168));

    let mut saw_build_set_geometry = false;
    while let Ok(cmd) = cmd_rx.try_recv() {
        if let LayerCommand::SetGeometry {
            is_post_draft,
            x,
            y,
            width,
            height,
            min_w,
            min_h,
        } = cmd
        {
            assert!(is_post_draft);
            assert_eq!(
                (x, y, width, height, min_w, min_h),
                (600, 450, 420, 168, 220, 104)
            );
            saw_build_set_geometry = true;
        }
    }
    assert!(
        saw_build_set_geometry,
        "transition to Build must send Build's saved geometry to the presenter"
    );

    // Even a late in-flight non-persisted Picks drag arriving one frame later must not clobber Build.
    event_tx
        .send(LayerEvent::GeometryChanged {
            is_post_draft: false,
            x: 140,
            y: 250,
            width: 380,
            height: 230,
            persist: false,
        })
        .unwrap();
    app.step_wayland_layer_overlay(&main_ctx);

    assert_eq!(app.session.overlay_geometry.x, 140.0);
    assert_eq!(app.session.overlay_geometry.y, 250.0);
    assert_eq!(app.session.build_overlay_geometry.x, 600.0);
    assert_eq!(app.session.build_overlay_geometry.y, 450.0);
    assert_eq!(app.wayland_layer_size, (420, 168));
}

#[cfg(target_os = "linux")]
#[test]
fn deferred_build_set_geometry_applies_after_picks_drag_and_accepts_build_frame() {
    use crate::gui::overlay_backend::LayerEvent;
    use crate::gui::wayland_layer::{
        DeferredGeometryQueue, PendingSetGeometry, WaylandLayerHandle, frame_matches_surface_dims,
        surface_geometry_after_set,
    };
    use truesight_core::ports::DraftEvent;

    let mut session = AppSession::new().unwrap();
    session.overlay_mode = true;
    session.overlay_geometry = OverlayGeometry {
        x: 24.0,
        y: 96.0,
        width: 380.0,
        height: 230.0,
        click_through: false,
    };
    session.build_overlay_geometry = OverlayGeometry {
        x: 600.0,
        y: 450.0,
        width: 420.0,
        height: 168.0,
        click_through: false,
    };

    let (cmd_tx, cmd_rx) = smithay_client_toolkit::reexports::calloop::channel::channel::<
        crate::gui::overlay_backend::LayerCommand,
    >();
    let (event_tx, event_rx) = std::sync::mpsc::channel::<LayerEvent>();
    let mut app = TrueSightGuiApp::new(session, None, None);
    app.wayland_layer = Some(WaylandLayerHandle::from_test_channels(cmd_tx, event_rx));
    app.wayland_layer_visible = true;
    app.last_overlay_is_post_draft = Some(false);
    app.wayland_layer_size = (380, 230);

    // GSI transitions to Build while the user is still holding down a Picks drag.
    app.session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
        game_time_secs: 0,
    });
    let main_ctx = egui::Context::default();
    app.step_wayland_layer_overlay(&main_ctx);

    let mut pending_cmd = None;
    while let Ok(cmd) = cmd_rx.try_recv() {
        if let crate::gui::overlay_backend::LayerCommand::SetGeometry {
            is_post_draft,
            x,
            y,
            width,
            height,
            min_w,
            min_h,
        } = cmd
        {
            pending_cmd = Some(PendingSetGeometry {
                is_post_draft,
                x,
                y,
                width,
                height,
                min_w,
                min_h,
            });
        }
    }
    let build_req = pending_cmd.expect("Build SetGeometry command must be sent on GSI transition");

    let mut queue = DeferredGeometryQueue::default();
    assert!(
        queue.on_set_geometry(true, build_req).is_none(),
        "SetGeometry arriving mid-drag must be deferred until release"
    );
    // While drag is active, surface remains Picks (380x230), so Build 420x168 frame does not match yet.
    assert!(!frame_matches_surface_dims(420, 168, 380, 230, 1));
    assert!(
        queue.on_gesture_finished(true).is_none(),
        "anchored/active gesture still holding must not flush deferred SetGeometry early"
    );

    // Drag finishes at (120, 230): pointer emits Picks GeometryChanged(persist: true) first.
    let drag_end =
        compute_drag_margin_step((24, 96), (96.0, 134.0), (380, 230), Some((2560, 1440)));
    assert_eq!(drag_end, (120, 230));
    event_tx
        .send(LayerEvent::GeometryChanged {
            is_post_draft: false,
            x: drag_end.0,
            y: drag_end.1,
            width: 380,
            height: 230,
            persist: true,
        })
        .unwrap();
    app.step_wayland_layer_overlay(&main_ctx);
    assert_eq!(app.session.overlay_geometry.x, 120.0);
    assert_eq!(app.session.overlay_geometry.y, 230.0);
    assert_eq!(app.session.build_overlay_geometry.x, 600.0);
    assert_eq!(app.session.build_overlay_geometry.y, 450.0);
    assert_eq!(app.wayland_layer_size, (420, 168));

    // Then the presenter flushes the deferred Build SetGeometry command on release.
    let flushed = queue
        .on_gesture_finished(false)
        .expect("releasing Picks drag must flush deferred Build SetGeometry");
    let applied = surface_geometry_after_set(flushed, (0, 0), Some((2560, 1440)));
    assert_eq!(applied, (600, 450, 420, 168, 220, 104, true));
    assert!(frame_matches_surface_dims(
        420, 168, applied.2, applied.3, 1
    ));
}

#[cfg(target_os = "linux")]
#[test]
fn deferred_build_set_geometry_applies_after_picks_resize_and_accepts_build_frame() {
    use crate::gui::overlay_backend::LayerEvent;
    use crate::gui::wayland_layer::{
        DeferredGeometryQueue, PendingSetGeometry, WaylandLayerHandle, frame_matches_surface_dims,
        surface_geometry_after_set,
    };
    use truesight_core::ports::DraftEvent;

    let mut session = AppSession::new().unwrap();
    session.overlay_mode = true;
    session.overlay_geometry = OverlayGeometry {
        x: 24.0,
        y: 96.0,
        width: 380.0,
        height: 230.0,
        click_through: false,
    };
    session.build_overlay_geometry = OverlayGeometry {
        x: 600.0,
        y: 450.0,
        width: 420.0,
        height: 168.0,
        click_through: false,
    };

    let (cmd_tx, cmd_rx) = smithay_client_toolkit::reexports::calloop::channel::channel::<
        crate::gui::overlay_backend::LayerCommand,
    >();
    let (event_tx, event_rx) = std::sync::mpsc::channel::<LayerEvent>();
    let mut app = TrueSightGuiApp::new(session, None, None);
    app.wayland_layer = Some(WaylandLayerHandle::from_test_channels(cmd_tx, event_rx));
    app.wayland_layer_visible = true;
    app.last_overlay_is_post_draft = Some(false);
    app.wayland_layer_size = (380, 230);

    // GSI switches to Build while user is actively resizing Picks (380x230 -> 500x300).
    app.session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
        game_time_secs: 0,
    });
    let main_ctx = egui::Context::default();
    app.step_wayland_layer_overlay(&main_ctx);

    let mut build_req = None;
    while let Ok(cmd) = cmd_rx.try_recv() {
        if let crate::gui::overlay_backend::LayerCommand::SetGeometry {
            is_post_draft,
            x,
            y,
            width,
            height,
            min_w,
            min_h,
        } = cmd
        {
            build_req = Some(PendingSetGeometry {
                is_post_draft,
                x,
                y,
                width,
                height,
                min_w,
                min_h,
            });
        }
    }
    let build_req = build_req.expect("Build SetGeometry command must be queued on GSI switch");

    let mut queue = DeferredGeometryQueue::default();
    assert!(queue.on_set_geometry(true, build_req).is_none());

    // Picks resize continues to obey Picks min bounds (280x160) until released.
    let resized = compute_resize_step((380, 230), (120.0, 70.0), (280, 160), (840, 720));
    assert_eq!(resized, (500, 300));

    // Release emits Picks GeometryChanged(500x300, persist: true) first.
    event_tx
        .send(LayerEvent::GeometryChanged {
            is_post_draft: false,
            x: 24,
            y: 96,
            width: resized.0,
            height: resized.1,
            persist: true,
        })
        .unwrap();
    app.step_wayland_layer_overlay(&main_ctx);
    assert_eq!(app.session.overlay_geometry.width, 500.0);
    assert_eq!(app.session.overlay_geometry.height, 300.0);
    assert_eq!(app.session.build_overlay_geometry.width, 420.0);
    assert_eq!(app.session.build_overlay_geometry.height, 168.0);
    assert_eq!(app.wayland_layer_size, (420, 168));

    // Flushing deferred SetGeometry switches surface dimensions to Build (420x168) so frames commit.
    let flushed = queue
        .on_gesture_finished(false)
        .expect("releasing Picks resize must flush deferred Build SetGeometry");
    let applied = surface_geometry_after_set(flushed, (0, 0), Some((2560, 1440)));
    assert_eq!(applied, (600, 450, 420, 168, 220, 104, true));
    assert!(frame_matches_surface_dims(
        420, 168, applied.2, applied.3, 1
    ));
    assert!(!frame_matches_surface_dims(
        500, 300, applied.2, applied.3, 1
    ));

    // Show/Hide lifecycle clear must drop stale pending SetGeometry.
    assert!(queue.on_set_geometry(true, build_req).is_none());
    queue.clear();
    assert!(queue.on_gesture_finished(false).is_none());
}

#[cfg(target_os = "linux")]
#[test]
fn resize_pacer_coalesces_in_flight_motion_and_advances_on_commit() {
    use crate::gui::wayland_layer::ResizePacer;

    let mut pacer = ResizePacer::new();

    // No-op when size has not changed.
    assert_eq!(pacer.on_motion((380, 230), (380, 230)), None);

    // First resize step fires immediately and marks a frame in flight.
    assert_eq!(pacer.on_motion((380, 230), (390, 235)), Some((390, 235)));

    // Subsequent high-rate pointer motions while frame (390, 235) is rendering must coalesce
    // instead of bumping active.width/height prematurely (which would reject the in-flight frame).
    assert_eq!(pacer.on_motion((390, 235), (400, 240)), None);
    assert_eq!(pacer.on_motion((390, 235), (412, 248)), None);

    // Committing the in-flight frame advances immediately to the coalesced target (412, 248).
    assert_eq!(pacer.on_frame_committed((390, 235)), Some((412, 248)));

    // Committing (412, 248) with nothing newer queued clears the in-flight gate.
    assert_eq!(pacer.on_frame_committed((412, 248)), None);
    assert_eq!(pacer.on_motion((412, 248), (416, 250)), Some((416, 250)));

    // Finishing the gesture while a newer target (420, 255) is queued flushes it once and resets.
    assert_eq!(pacer.on_motion((416, 250), (420, 255)), None);
    assert_eq!(pacer.on_finish((416, 250)), Some((420, 255)));
    assert_eq!(pacer.on_motion((420, 255), (424, 258)), Some((424, 258)));
}

#[cfg(target_os = "linux")]
#[test]
fn resize_pacer_advances_after_compositor_adjusted_configure() {
    use crate::gui::wayland_layer::ResizePacer;

    let mut pacer = ResizePacer::new();
    // Initial configure before any motion must remain idle.
    pacer.on_configured((380, 230));
    assert_eq!(pacer.on_motion((380, 230), (450, 260)), Some((450, 260)));

    // Queue a newer pointer motion while (450, 260) is in flight, then simulate compositor
    // clamping configure to (440, 260).
    assert_eq!(pacer.on_motion((450, 260), (460, 270)), None);
    pacer.on_configured((440, 260));

    // Committing the compositor-accepted (440, 260) frame must advance to the queued (460, 270).
    assert_eq!(pacer.on_frame_committed((440, 260)), Some((460, 270)));
}

#[cfg(target_os = "linux")]
#[test]
fn wayland_compositor_closed_keeps_auto_overlay_eligible_and_recovers_on_available_output() {
    use crate::gui::overlay_backend::{LayerCommand, LayerEvent};
    use crate::gui::wayland_layer::WaylandLayerHandle;

    let mut session = AppSession::new().unwrap();
    session.overlay_mode = false;
    session.auto_overlay_with_dota = true;
    session.set_dota_process_running(true);

    let (cmd_tx, cmd_rx) =
        smithay_client_toolkit::reexports::calloop::channel::channel::<LayerCommand>();
    let (event_tx, event_rx) = std::sync::mpsc::channel::<LayerEvent>();

    let mut app = TrueSightGuiApp::new(session, None, None);
    app.overlay_backend = OverlayBackendKind::WaylandLayerShell;
    app.wayland_layer = Some(WaylandLayerHandle::from_test_channels(cmd_tx, event_rx));

    let main_ctx = egui::Context::default();
    let drain_show_count = || -> usize {
        let mut shows = 0;
        while let Ok(cmd) = cmd_rx.try_recv() {
            if matches!(cmd, LayerCommand::Show { .. }) {
                shows += 1;
            }
        }
        shows
    };

    // Initial auto-open emits Show while Dota 2 is running.
    app.step_wayland_layer_overlay(&main_ctx);
    assert_eq!(drain_show_count(), 1, "initial step must show auto-overlay");
    assert!(app.session.is_overlay_visible());

    // Compositor teardown (`LayerEvent::Closed`) must reset layer surface state WITHOUT
    // setting `auto_overlay_dismissed`, allowing immediate recovery on an available output.
    event_tx.send(LayerEvent::Closed).unwrap();
    app.step_wayland_layer_overlay(&main_ctx);
    assert!(
        app.session.is_overlay_visible(),
        "compositor-driven Closed must keep auto-overlay eligible while Dota is running"
    );
    assert!(
        !app.session.auto_overlay_dismissed,
        "compositor Closed must not set session-long user dismissal"
    );
    assert_eq!(
        drain_show_count(),
        1,
        "overlay must recover and emit Show after compositor Closed while outputs exist"
    );

    // When all outputs temporarily disappear on Wayland, wait until an output returns before showing.
    event_tx
        .send(LayerEvent::MonitorsUpdated {
            outputs: Vec::new(),
            has_any_output: false,
        })
        .unwrap();
    event_tx.send(LayerEvent::Closed).unwrap();
    app.step_wayland_layer_overlay(&main_ctx);
    assert!(app.session.is_overlay_visible());
    assert_eq!(
        drain_show_count(),
        0,
        "must not respawn layer surface while compositor reports zero outputs"
    );

    event_tx
        .send(LayerEvent::MonitorsUpdated {
            outputs: vec![LogicalOutputBounds {
                id: 1,
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            }],
            has_any_output: true,
        })
        .unwrap();
    app.step_wayland_layer_overlay(&main_ctx);
    assert_eq!(
        drain_show_count(),
        1,
        "auto-overlay must recover as soon as an output becomes available again"
    );

    // Explicit user dismissal (`X` / `F8`) still suppresses auto-reopen until Dota exits.
    app.session.dismiss_overlay();
    app.step_wayland_layer_overlay(&main_ctx);
    assert!(!app.session.is_overlay_visible());
    assert!(app.session.auto_overlay_dismissed);
    assert_eq!(drain_show_count(), 0);
}

#[cfg(target_os = "linux")]
#[test]
fn wayland_presenter_last_output_destroyed_emits_empty_monitors_and_waits_for_recovery() {
    use crate::gui::overlay_backend::{LayerCommand, LayerEvent};
    use crate::gui::wayland_layer::{WaylandLayerHandle, build_monitors_updated_event};

    let out1 = LogicalOutputBounds {
        id: 1,
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    let out2 = LogicalOutputBounds {
        id: 2,
        x: 1920,
        y: 0,
        width: 2560,
        height: 1440,
    };

    // SCTK 0.20 invokes output_destroyed while output 1 is still in OutputState:
    // presenter must exclude output 1 and report zero available outputs.
    let empty_ev = build_monitors_updated_event(&[1], vec![out1], Some(1));
    assert!(matches!(
        &empty_ev,
        LayerEvent::MonitorsUpdated {
            outputs,
            has_any_output: false
        } if outputs.is_empty()
    ));

    let mut session = AppSession::new().unwrap();
    session.overlay_mode = false;
    session.auto_overlay_with_dota = true;
    session.set_dota_process_running(true);

    let (cmd_tx, cmd_rx) =
        smithay_client_toolkit::reexports::calloop::channel::channel::<LayerCommand>();
    let (event_tx, event_rx) = std::sync::mpsc::channel::<LayerEvent>();

    let mut app = TrueSightGuiApp::new(session, None, None);
    app.overlay_backend = OverlayBackendKind::WaylandLayerShell;
    app.wayland_layer = Some(WaylandLayerHandle::from_test_channels(cmd_tx, event_rx));

    let main_ctx = egui::Context::default();
    let drain_show_count = || -> usize {
        let mut shows = 0;
        while let Ok(cmd) = cmd_rx.try_recv() {
            if matches!(cmd, LayerCommand::Show { .. }) {
                shows += 1;
            }
        }
        shows
    };

    app.step_wayland_layer_overlay(&main_ctx);
    assert_eq!(drain_show_count(), 1);

    // Replay exact presenter-to-GUI events on last output unplug: output_destroyed then Closed.
    event_tx.send(empty_ev).unwrap();
    event_tx.send(LayerEvent::Closed).unwrap();
    app.step_wayland_layer_overlay(&main_ctx);
    assert!(app.session.is_overlay_visible());
    assert!(!app.session.auto_overlay_dismissed);
    assert_eq!(
        drain_show_count(),
        0,
        "GUI must wait without re-creating layer while 0 outputs remain"
    );

    // Reconnect a wl_output WITHOUT optional xdg-output logical bounds: availability still clears
    // wayland_outputs_unavailable so the fallback surface can reopen without logical rects.
    let no_bounds_ev = build_monitors_updated_event(&[3], Vec::new(), None);
    assert!(matches!(
        &no_bounds_ev,
        LayerEvent::MonitorsUpdated {
            outputs,
            has_any_output: true
        } if outputs.is_empty()
    ));
    event_tx.send(no_bounds_ev).unwrap();
    app.step_wayland_layer_overlay(&main_ctx);
    assert!(app.wayland_logical_outputs.is_empty());
    assert_eq!(
        drain_show_count(),
        1,
        "GUI must recover when a wl_output reconnects without optional xdg-output bounds"
    );

    // Unplug again, then reconnect output 2 WITH logical bounds -> recovers too.
    event_tx
        .send(build_monitors_updated_event(&[3], Vec::new(), Some(3)))
        .unwrap();
    event_tx.send(LayerEvent::Closed).unwrap();
    app.step_wayland_layer_overlay(&main_ctx);
    assert_eq!(drain_show_count(), 0);

    let new_ev = build_monitors_updated_event(&[2], vec![out2], None);
    event_tx.send(new_ev).unwrap();
    app.step_wayland_layer_overlay(&main_ctx);
    assert_eq!(
        drain_show_count(),
        1,
        "GUI must recover auto-overlay as soon as new_output reports an available output"
    );

    // Removing 1 of 2 outputs keeps output 2 available and immediately recovers after Closed.
    let remaining_ev = build_monitors_updated_event(&[1, 2], vec![out1, out2], Some(1));
    assert!(matches!(
        &remaining_ev,
        LayerEvent::MonitorsUpdated {
            outputs,
            has_any_output: true
        } if outputs.len() == 1 && outputs[0].id == 2
    ));
    event_tx.send(remaining_ev).unwrap();
    event_tx.send(LayerEvent::Closed).unwrap();
    app.step_wayland_layer_overlay(&main_ctx);
    assert_eq!(
        drain_show_count(),
        1,
        "auto-overlay must immediately recover onto remaining output after Closed"
    );
}

#[test]
fn full_monitor_surface_ignores_panel_exclusive_zones() {
    use crate::gui::wayland_layer::surface_exclusive_zone;

    assert_eq!(surface_exclusive_zone(2560, 1440, Some((2560, 1440))), -1);
    assert_eq!(surface_exclusive_zone(386, 278, Some((2560, 1440))), 0);
    assert_eq!(surface_exclusive_zone(2560, 1440, None), 0);
    assert_eq!(surface_exclusive_zone(2560, 1440, Some((0, 0))), 0);
}
