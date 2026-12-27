//! Overlay backends, and moving between monitors.

use crate::gui::overlay_backend::{
    LogicalOutputBounds, OverlayBackendKind, OverlayRect, compute_anchored_drag_desktop_pos,
    compute_drag_margin_step, compute_next_logical_output_geometry, compute_next_monitor_geometry,
    compute_resize_step, resolve_cross_monitor_drag_target, resolve_overlay_backend,
};
use crate::session::{MonitorRect, OverlayGeometry};
use eframe::egui::{Rect, pos2};

#[test]
fn backend_router_respects_overrides_and_fallbacks() {
    assert_eq!(
        resolve_overlay_backend(Some("viewport"), true, true),
        OverlayBackendKind::EframeViewport
    );
    assert_eq!(
        resolve_overlay_backend(Some("layer-shell"), true, true),
        OverlayBackendKind::WaylandLayerShell
    );
    assert_eq!(
        resolve_overlay_backend(Some("layer-shell"), true, false),
        OverlayBackendKind::EframeViewport
    );
    assert_eq!(
        resolve_overlay_backend(None, true, true),
        OverlayBackendKind::WaylandLayerShell
    );
    assert_eq!(
        resolve_overlay_backend(None, true, false),
        OverlayBackendKind::EframeViewport
    );
    assert_eq!(
        resolve_overlay_backend(None, false, false),
        OverlayBackendKind::EframeViewport
    );
}

#[test]
fn drag_margin_and_resize_helpers_clamp_within_bounds() {
    let moved = compute_drag_margin_step((100, 120), (50.4, -30.2), (380, 230), Some((1920, 1080)));
    assert_eq!(moved, (150, 90));

    let clamped_hi =
        compute_drag_margin_step((1700, 950), (100.0, 100.0), (380, 230), Some((1920, 1080)));
    assert_eq!(clamped_hi, (1540, 850));

    let clamped_lo =
        compute_drag_margin_step((10, 10), (-50.0, -50.0), (380, 230), Some((1920, 1080)));
    assert_eq!(clamped_lo, (0, 0));

    let resized_picks_min =
        compute_resize_step((380, 230), (-200.0, -200.0), (280, 160), (840, 720));
    assert_eq!(resized_picks_min, (280, 160));

    let resized_build_min =
        compute_resize_step((420, 168), (-300.0, -100.0), (220, 104), (840, 720));
    assert_eq!(resized_build_min, (220, 104));

    let resized_max = compute_resize_step((700, 600), (300.0, 300.0), (280, 160), (840, 720));
    assert_eq!(resized_max, (840, 720));

    let rect = OverlayRect::from(Rect::from_min_max(pos2(10.0, 20.0), pos2(30.0, 40.0)));
    assert!(rect.contains(10.0, 20.0));
    assert!(rect.contains(30.0, 40.0));
    assert!(!rect.contains(9.9, 25.0));
}

#[test]
fn cross_monitor_drag_migrates_across_portrait_and_landscape_outputs() {
    let outputs = [
        LogicalOutputBounds {
            id: 2,
            x: 0,
            y: 0,
            width: 1440,
            height: 2560,
        },
        LogicalOutputBounds {
            id: 1,
            x: 1440,
            y: 560,
            width: 2560,
            height: 1440,
        },
    ];
    let ov_sz = (380, 230);

    // Small overshoot (10px < 48px) with pointer still inside output 2 must stay put.
    assert!(
        resolve_cross_monitor_drag_target(
            Some(2),
            (0, 0),
            (1440, 2560),
            (1440 - 380 + 10, 900),
            (1430, 910),
            ov_sz,
            &outputs,
        )
        .is_none()
    );

    // Dragging pointer into output 1 at y=900 migrates to DP-1 (y relative to 560 -> 340).
    let to_dp1 = resolve_cross_monitor_drag_target(
        Some(2),
        (0, 0),
        (1440, 2560),
        (1440, 900),
        (1460, 900),
        ov_sz,
        &outputs,
    )
    .expect("crossing into DP-1 must migrate");
    assert_eq!(to_dp1.output_id, 1);
    assert_eq!(to_dp1.origin, (1440, 560));
    assert_eq!(to_dp1.margin, (0, 340));

    // Dragging right above DP-1 top offset (y=112 < 560) still crosses onto DP-1 clamped at top=0.
    let to_dp1_top = resolve_cross_monitor_drag_target(
        Some(2),
        (0, 0),
        (1440, 2560),
        (1440 - 380 + 60, 112),
        (1425, 120),
        ov_sz,
        &outputs,
    )
    .expect("pushing right above offset monitor should still migrate");
    assert_eq!(to_dp1_top.output_id, 1);
    assert_eq!(to_dp1_top.margin, (0, 0));

    // Dragging back left from DP-1 onto HDMI-A-1 lands on right edge of output 2.
    let back_to_hdmi = resolve_cross_monitor_drag_target(
        Some(1),
        (1440, 560),
        (2560, 1440),
        (1440 - 60, 800),
        (1420, 810),
        ov_sz,
        &outputs,
    )
    .expect("dragging left from DP-1 must migrate back to HDMI-A-1");
    assert_eq!(back_to_hdmi.output_id, 2);
    assert_eq!(back_to_hdmi.origin, (0, 0));
    assert_eq!(back_to_hdmi.margin, (1440 - 380, 800));
}

#[test]
fn next_monitor_geometry_cycles_cleanly_between_outputs() {
    let monitors = [
        MonitorRect::new(0.0, 0.0, 1440.0, 2560.0),
        MonitorRect::new(1440.0, 560.0, 2560.0, 1440.0),
    ];
    let on_hdmi = OverlayGeometry {
        x: 24.0,
        y: 112.0,
        width: 380.0,
        height: 230.0,
        click_through: false,
    };
    let moved_to_dp1 = compute_next_monitor_geometry(on_hdmi, &monitors, 1.0)
        .expect("should cycle to second monitor");
    assert_eq!(moved_to_dp1.x, 1440.0 + 24.0);
    assert_eq!(moved_to_dp1.y, 560.0 + 112.0);
    assert_eq!(moved_to_dp1.width, 380.0);
    assert_eq!(moved_to_dp1.height, 230.0);

    let cycled_back = compute_next_monitor_geometry(moved_to_dp1, &monitors, 1.0)
        .expect("should cycle back to first monitor");
    assert_eq!(cycled_back.x, 24.0);
    assert_eq!(cycled_back.y, 112.0);
}

#[test]
fn anchored_continuous_drag_tracks_global_pointer_across_monitors() {
    let outputs = [
        LogicalOutputBounds {
            id: 2,
            x: 0,
            y: 0,
            width: 1440,
            height: 2560,
        },
        LogicalOutputBounds {
            id: 1,
            x: 1440,
            y: 560,
            width: 2560,
            height: 1440,
        },
    ];
    let anchor_origin = (1060, 938);
    let grab_local = (40.0, 12.0);

    // Moving far right on DP-1 while still grabbing the frozen HDMI-A-1 anchor surface
    let (ptr_dp1, des_dp1) =
        compute_anchored_drag_desktop_pos(anchor_origin, grab_local, (1740.0, -238.0));
    assert_eq!(ptr_dp1, (2800, 700));
    assert_eq!(des_dp1, (2760, 688));
    let dp1_margin = compute_drag_margin_step(
        (des_dp1.0 - 1440, des_dp1.1 - 560),
        (0.0, 0.0),
        (380, 230),
        Some((2560, 1440)),
    );
    assert_eq!(dp1_margin, (1320, 128));

    // Dragging back left onto HDMI-A-1 resolves HDMI-A-1 as the new target
    let (ptr_hdmi, des_hdmi) =
        compute_anchored_drag_desktop_pos(anchor_origin, grab_local, (-200.0, -100.0));
    assert_eq!(ptr_hdmi, (860, 838));
    assert_eq!(des_hdmi, (820, 826));
    let back = resolve_cross_monitor_drag_target(
        Some(1),
        (1440, 560),
        (2560, 1440),
        des_hdmi,
        ptr_hdmi,
        (380, 230),
        &outputs,
    )
    .expect("continuing drag back onto HDMI-A-1 must migrate back");
    assert_eq!(back.output_id, 2);
    assert_eq!(back.margin, (820, 826));
}

#[test]
fn next_logical_output_geometry_cycles_mixed_scale_outputs_both_ways() {
    let outputs = [
        LogicalOutputBounds {
            id: 1,
            x: 0,
            y: 0,
            width: 1280,
            height: 720,
        },
        LogicalOutputBounds {
            id: 2,
            x: 1280,
            y: 0,
            width: 1920,
            height: 1080,
        },
    ];
    let on_2x = OverlayGeometry {
        x: 100.0,
        y: 80.0,
        width: 380.0,
        height: 230.0,
        click_through: false,
    };

    let to_1x = compute_next_logical_output_geometry(on_2x, &outputs)
        .expect("should switch from 2x logical output to 1x logical output");
    assert_eq!(to_1x.x, 1380.0);
    assert_eq!(to_1x.y, 80.0);

    let back_to_2x = compute_next_logical_output_geometry(to_1x, &outputs)
        .expect("should switch back from 1x logical output to 2x logical output");
    assert_eq!(back_to_2x.x, 100.0);
    assert_eq!(back_to_2x.y, 80.0);

    // Oversized relative offset on wider 1x monitor clamps within narrower 2x monitor.
    let far_on_1x = OverlayGeometry {
        x: 2680.0,
        y: 900.0,
        ..on_2x
    };
    let clamped_on_2x = compute_next_logical_output_geometry(far_on_1x, &outputs)
        .expect("clamped 1x -> 2x switch should succeed");
    assert_eq!(clamped_on_2x.x, 1280.0 - 380.0);
    assert_eq!(clamped_on_2x.y, 720.0 - 230.0);
}
