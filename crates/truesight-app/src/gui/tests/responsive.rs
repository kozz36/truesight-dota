//! Window layout at every supported size and scale.

use super::support::{
    make_5v5_gui_session, render_at_viewport, render_at_viewport_with_output, run_test_ui,
};
use crate::gui::theme::{P_INDIGO_1, P_INDIGO_2, P_LINE};
use crate::gui::*;
use eframe::egui::pos2;

fn collect_painted_rect_shapes(
    shape: &egui::epaint::Shape,
    out: &mut Vec<egui::epaint::RectShape>,
) {
    match shape {
        egui::epaint::Shape::Rect(rect_shape) => out.push(rect_shape.clone()),
        egui::epaint::Shape::Vec(shapes) => {
            for inner in shapes {
                collect_painted_rect_shapes(inner, out);
            }
        }
        _ => {}
    }
}

fn collect_painted_rects(shape: &egui::epaint::Shape, out: &mut Vec<(Rect, egui::Color32)>) {
    let mut shapes = Vec::new();
    collect_painted_rect_shapes(shape, &mut shapes);
    out.extend(shapes.into_iter().map(|s| (s.rect, s.fill)));
}

#[test]
fn viewport_sets_low_res_bounds_wayland_app_id_and_gem_icon() {
    let icon = theme::build_gem_window_icon().expect("gem window icon must build from atlas");
    assert_eq!(icon.width, 64);
    assert_eq!(icon.height, 64);
    assert_eq!(icon.rgba.len(), 64 * 64 * 4);
    // Center region must contain bright Gem green channel energy rather than flat solid fill
    let center_green_max = icon
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| px[1])
        .max()
        .unwrap_or(0);
    assert!(
        center_green_max > 140,
        "expected visible Gem green luminance, max green={center_green_max}"
    );

    let vb = build_viewport_builder();
    assert_eq!(vb.min_inner_size, Some(vec2(640.0, 440.0)));
    assert_eq!(vb.inner_size, Some(vec2(1180.0, 700.0)));
    assert_eq!(vb.app_id.as_deref(), Some("truesight-dota"));
    assert!(vb.icon.is_some(), "viewport must carry the Gem window icon");
}

#[test]
fn responsive_layout_fits_low_resolution_and_half_screen_viewports() {
    let mut app = TrueSightGuiApp::new(make_5v5_gui_session(), None, None);
    for viewport in [vec2(960.0, 680.0), vec2(1024.0, 720.0), vec2(1280.0, 720.0)] {
        let ctx = egui::Context::default();
        for tab in [MatrixTab::Counter, MatrixTab::Synergy, MatrixTab::Comp] {
            app.matrix_tab = tab;
            let r = render_at_viewport(&mut app, &ctx, viewport);

            assert!(
                r.top_bar.max.x <= viewport.x && r.top_bar.height() < 80.0,
                "viewport={viewport:?} tab={tab:?} top_bar overflowed: {:?}",
                r.top_bar
            );
            assert!(
                r.top_bar.contains_rect(r.options_button),
                "viewport={viewport:?} OPTIONS button {:?} outside top_bar {:?}",
                r.options_button,
                r.top_bar
            );
            assert!(
                r.allies.max.x < r.oracle.min.x
                    && r.oracle.max.x < r.enemies.min.x
                    && r.enemies.max.x <= viewport.x,
                "viewport={viewport:?} tab={tab:?} top row overlap/overflow: allies={:?} oracle={:?} enemies={:?}",
                r.allies,
                r.oracle,
                r.enemies
            );
            assert!(
                (r.allies.max.y - r.oracle.max.y).abs() <= 2.0
                    && (r.allies.max.y - r.enemies.max.y).abs() <= 2.0,
                "viewport={viewport:?} tab={tab:?} top row misaligned",
            );
            assert!(
                r.suggested.max.x < r.matrix.min.x
                    && r.matrix.max.x <= viewport.x
                    && r.matrix.max.y <= viewport.y,
                "viewport={viewport:?} tab={tab:?} bottom row overflow: suggested={:?} matrix={:?}",
                r.suggested,
                r.matrix
            );
            assert!(
                (r.suggested.max.y - r.matrix.max.y).abs() <= 2.0,
                "viewport={viewport:?} tab={tab:?} bottom row height misaligned: suggested={:?} matrix={:?}",
                r.suggested,
                r.matrix
            );
            assert!(
                (r.matrix_cell_size.x - r.matrix_cell_size.y).abs() <= 0.5,
                "viewport={viewport:?} matrix cells not square: {:?}",
                r.matrix_cell_size
            );
            if tab != MatrixTab::Comp {
                assert!(
                    r.matrix_bottom_y <= r.matrix.max.y,
                    "viewport={viewport:?} tab={tab:?} matrix bottom {} exceeded {:?}",
                    r.matrix_bottom_y,
                    r.matrix
                );
            }
            for (side_name, slots) in [("allies", &r.ally_slots), ("enemies", &r.enemy_slots)] {
                for (i, s) in slots.iter().enumerate() {
                    let ratio = s.portrait.width() / s.portrait.height().max(1.0);
                    assert!(
                        (ratio - 16.0 / 9.0).abs() < 0.06,
                        "viewport={viewport:?} {side_name} P{} portrait ratio {ratio}",
                        i + 1
                    );
                    assert!(s.portrait.max.x < s.mid.min.x && s.mid.max.x < s.net.min.x);
                }
            }
        }
    }

    // Inline picker open at minimum viewport (960x680) must also preserve non-overlapping bounds
    app.picker_target = Some(PickerTarget::Slot(Side::Allies, 1));
    let ctx = egui::Context::default();
    let r_pick = render_at_viewport(&mut app, &ctx, vec2(960.0, 680.0));
    assert!(
        r_pick.allies.max.x < r_pick.oracle.min.x
            && r_pick.oracle.max.x < r_pick.enemies.min.x
            && r_pick.enemies.max.x <= 960.0,
        "960x680 picker top row overflowed: allies={:?} oracle={:?} enemies={:?}",
        r_pick.allies,
        r_pick.oracle,
        r_pick.enemies
    );
}

#[test]
fn top_bar_moves_dev_telemetry_and_actions_into_options_panel() {
    let mut app = TrueSightGuiApp::new(AppSession::new().unwrap(), None, None);
    let ctx = egui::Context::default();
    let viewport = vec2(960.0, 680.0);

    let r0 = render_at_viewport(&mut app, &ctx, viewport);
    assert!(!app.options_open);
    assert!(r0.options_window.is_none());
    assert!(r0.options_button.width() > 30.0);
    assert!(
        (r0.options_button.center().y - r0.reset_button.center().y).abs() <= 1.0
            && (r0.options_button.center().y - r0.bracket_bar.center().y).abs() <= 1.0
            && (r0.options_button.height() - r0.reset_button.height()).abs() <= 1.5,
        "OPTIONS/RESET/brackets misaligned: opts={:?} reset={:?} brackets={:?}",
        r0.options_button,
        r0.reset_button,
        r0.bracket_bar
    );
    assert!(
        r0.options_button.min.x - r0.bracket_bar.max.x >= 10.0,
        "OPTIONS too close to brackets: gap={}",
        r0.options_button.min.x - r0.bracket_bar.max.x
    );

    let click_pos = r0.options_button.center();
    for pressed in [true, false] {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), viewport)),
            events: vec![
                egui::Event::PointerMoved(click_pos),
                egui::Event::PointerButton {
                    pos: click_pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::default(),
                },
            ],
            ..Default::default()
        };
        let _ = run_test_ui(&ctx, input, |ctx| {
            app.render_frame(ctx);
        });
    }
    assert!(
        app.options_open,
        "clicking OPTIONS button must open OPTIONS panel"
    );

    // A window that just opened needs a few frames to reach its size.
    render_at_viewport(&mut app, &ctx, viewport);
    let r1 = render_at_viewport(&mut app, &ctx, viewport);
    let win_rect = r1
        .options_window
        .expect("OPTIONS window rect must be reported");
    assert!(
        win_rect.max.x <= viewport.x && win_rect.max.y <= viewport.y,
        "OPTIONS window overflowed viewport: {win_rect:?}"
    );
    let demo_rect = r1
        .options_demo_button
        .expect("DEMO 5V5 button must live inside OPTIONS panel");
    let demo_pos = demo_rect.center();
    for pressed in [true, false] {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), viewport)),
            events: vec![
                egui::Event::PointerMoved(demo_pos),
                egui::Event::PointerButton {
                    pos: demo_pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::default(),
                },
            ],
            ..Default::default()
        };
        let _ = run_test_ui(&ctx, input, |ctx| {
            app.render_frame(ctx);
        });
    }
    assert!(
        app.session.draft.allies[0].is_some(),
        "DEMO 5V5 inside OPTIONS must populate demo draft"
    );
}

#[test]
fn pinned_pick_column_and_centered_matrix_hold_at_low_res() {
    let mut app = TrueSightGuiApp::new(make_5v5_gui_session(), None, None);
    let ctx = egui::Context::default();
    let mut pick_w_960 = 0.0_f32;
    let mut pick_w_1468 = 0.0_f32;

    for viewport in [vec2(960.0, 680.0), vec2(1024.0, 720.0), vec2(1468.0, 960.0)] {
        for tab in [MatrixTab::Counter, MatrixTab::Synergy] {
            app.matrix_tab = tab;
            let r = render_at_viewport(&mut app, &ctx, viewport);
            assert!(
                r.suggested_last_col_max_x >= r.suggested.max.x - 36.0
                    && r.suggested_last_col_max_x <= r.suggested.max.x - 4.0,
                "viewport={viewport:?} PICK column must remain pinned at right edge of suggested card: last_x={} vs suggested={:?}",
                r.suggested_last_col_max_x,
                r.suggested
            );
            assert!(
                !r.suggested_row_rects.is_empty()
                    && r.suggested_row_rects.len() == r.suggested_pick_rects.len(),
                "viewport={viewport:?} row/pick rect mismatch"
            );
            for (idx, (row_r, pick_r)) in r
                .suggested_row_rects
                .iter()
                .zip(r.suggested_pick_rects.iter())
                .enumerate()
            {
                assert!(
                    (pick_r.center().y - row_r.center().y).abs() <= 1.2,
                    "viewport={viewport:?} row {idx} PICK misaligned: pick={:?} row={:?}",
                    pick_r,
                    row_r
                );
                assert!(
                    pick_r.height() <= 22.0,
                    "viewport={viewport:?} row {idx} PICK stretched vertically: {:?}",
                    pick_r
                );
            }
            if tab == MatrixTab::Counter && viewport == vec2(960.0, 680.0) {
                pick_w_960 = r.suggested_pick_rects[0].width();
                assert!(
                    r.suggested_comfort_hdr_max_x <= r.suggested_pick_rects[0].min.x,
                    "960x680 COMFORT column ({}) should scale to fit left of PICK ({})",
                    r.suggested_comfort_hdr_max_x,
                    r.suggested_pick_rects[0].min.x
                );
            }
            if tab == MatrixTab::Counter && viewport == vec2(1468.0, 960.0) {
                pick_w_1468 = r.suggested_pick_rects[0].width();
            }
            let left_pad = r.matrix_grid_rect.min.x - r.matrix.min.x;
            let right_pad = r.matrix.max.x - r.matrix_grid_rect.max.x;
            assert!(
                (left_pad - right_pad).abs() <= 3.0,
                "viewport={viewport:?} tab={tab:?} matrix grid not centered: left_pad={left_pad} right_pad={right_pad} grid={:?} card={:?}",
                r.matrix_grid_rect,
                r.matrix
            );
        }
    }
    assert!(
        pick_w_960 < pick_w_1468,
        "PICK button must scale down in compact viewport (960={pick_w_960}, 1468={pick_w_1468})"
    );
}

#[test]
fn tall_window_docks_symmetrical_composition_below_matrix() {
    let mut app = TrueSightGuiApp::new(make_5v5_gui_session(), None, None);
    let ctx = egui::Context::default();

    let r_short = render_at_viewport(&mut app, &ctx, vec2(1468.0, 960.0));
    assert!(
        r_short.docked_comp.is_none(),
        "960px tall window should keep tabbed COMP instead of docking"
    );
    app.matrix_tab = MatrixTab::Comp;
    let r_comp = render_at_viewport(&mut app, &ctx, vec2(1468.0, 960.0));
    assert!(
        (r_comp.comp_enemies_hdr.max.x - (r_comp.matrix.max.x - 10.0)).abs() <= 6.0,
        "COMP ENEMIES header must align flush right: hdr={:?} card={:?}",
        r_comp.comp_enemies_hdr,
        r_comp.matrix
    );

    app.matrix_tab = MatrixTab::Counter;
    let r_tall = render_at_viewport(&mut app, &ctx, vec2(1440.0, 1320.0));
    let docked = r_tall
        .docked_comp
        .expect("tall 1440x1320 window must dock COMPOSITION below active matrix");
    assert!(
        docked.min.y > r_tall.matrix.min.y + 300.0
            && docked.max.x <= 1440.0
            && (docked.max.y - r_tall.suggested.max.y).abs() <= 2.0,
        "docked COMP bounds invalid: docked={docked:?} matrix={:?} suggested={:?}",
        r_tall.matrix,
        r_tall.suggested
    );
    assert!(
        (r_tall.comp_enemies_hdr.max.x - (docked.max.x - 10.0)).abs() <= 6.0,
        "docked COMP ENEMIES header must align flush right: hdr={:?} docked={docked:?}",
        r_tall.comp_enemies_hdr
    );
}

#[test]
fn dpi_scaled_low_resolution_viewport_uses_scrollable_fallback_without_overlap() {
    let mut app = TrueSightGuiApp::new(make_5v5_gui_session(), None, None);

    // Non-scaled 960x680 must NOT trigger outer scrollable fallback.
    let ctx_1x = egui::Context::default();
    let r_full = render_at_viewport(&mut app, &ctx_1x, vec2(960.0, 680.0));
    assert!(!r_full.scrollable_fallback);

    // Simulate 720p @ 125% (1024x576 logical), 720p @ 150% (853x480 logical),
    // 768p @ 150% (910x512 logical), and min_inner_size (640x440).
    for (ppp, logical_vp) in [
        (1.25_f32, vec2(1024.0, 576.0)),
        (1.5_f32, vec2(853.0, 480.0)),
        (1.5_f32, vec2(910.0, 512.0)),
        (1.5_f32, vec2(640.0, 440.0)),
    ] {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(ppp);
        let r = render_at_viewport(&mut app, &ctx, logical_vp);
        assert!(
            r.scrollable_fallback,
            "ppp={ppp} logical={logical_vp:?} must activate scrollable fallback"
        );
        assert!(
            r.allies.max.x < r.oracle.min.x
                && r.oracle.max.x < r.enemies.min.x
                && r.suggested.max.x < r.matrix.min.x,
            "ppp={ppp} logical={logical_vp:?} cards overlapped under fallback"
        );
        if logical_vp.x >= 853.0 {
            assert!(
                r.top_bar.max.x <= logical_vp.x
                    && r.top_bar.contains_rect(r.options_button)
                    && r.top_bar.contains_rect(r.reset_button)
                    && r.enemies.max.x <= logical_vp.x
                    && r.matrix.max.x <= logical_vp.x,
                "ppp={ppp} logical={logical_vp:?} must fit horizontally without clipping: top={:?} enemies={:?} matrix={:?}",
                r.top_bar,
                r.enemies,
                r.matrix
            );
        }
        assert!(
            !r.suggested_row_rects.is_empty()
                && (r.suggested_pick_rects[0].center().y - r.suggested_row_rects[0].center().y)
                    .abs()
                    <= 1.2
        );
    }
}

#[test]
fn responsive_900px_topbar_slot_headroom_and_non_overlapping_modals() {
    let mut app = TrueSightGuiApp::new(make_5v5_gui_session(), None, None);
    let ctx = egui::Context::default();

    // 1. Live Windows 915x579 (125% DPI resize) and 900x660 minimum desktop viewport:
    //    top_bar must fit reset_button + options_button + bracket_bar without horizontal overflow.
    for vp in [vec2(900.0, 660.0), vec2(915.0, 579.0), vec2(960.0, 680.0)] {
        let r = render_at_viewport(&mut app, &ctx, vp);
        assert!(
            r.top_bar.max.x <= vp.x
                && r.top_bar.contains_rect(r.options_button)
                && r.top_bar.contains_rect(r.reset_button)
                && r.top_bar.contains_rect(r.bracket_bar),
            "vp={vp:?} top_bar clipped controls: top_bar={:?} opts={:?} reset={:?} brackets={:?}",
            r.top_bar,
            r.options_button,
            r.reset_button,
            r.bracket_bar
        );
        assert!(
            r.enemies.max.x <= vp.x && r.matrix.max.x <= vp.x,
            "vp={vp:?} workspace clipped horizontally: enemies={:?} matrix={:?}",
            r.enemies,
            r.matrix
        );
        // Slot mid_rect must have >= 46px height in compact mode and hold all 3 lines unclipped.
        for (i, s) in r.ally_slots.iter().chain(r.enemy_slots.iter()).enumerate() {
            assert!(
                s.mid.height() >= 46.0 && s.mid_content_bottom <= s.mid.max.y,
                "vp={vp:?} slot {i} mid_rect clipped 3-line telemetry: mid={:?} content_bottom={}",
                s.mid,
                s.mid_content_bottom
            );
        }
    }

    // 2. Normal-height viewport (1468x960) slot mid_rect headroom >= 52px and unclipped.
    let r_norm = render_at_viewport(&mut app, &ctx, vec2(1468.0, 960.0));
    for (i, s) in r_norm
        .ally_slots
        .iter()
        .chain(r_norm.enemy_slots.iter())
        .enumerate()
    {
        assert!(
            s.mid.height() >= 52.0 && s.mid_content_bottom <= s.mid.max.y,
            "1468x960 slot {i} mid_rect clipped 3-line telemetry: mid={:?} content_bottom={}",
            s.mid,
            s.mid_content_bottom
        );
    }

    // 3. Open OPTIONS (intentional top-right overlay with square HUD frame) + STEAM ACCOUNT LINK (bottom-left):
    // Verify both single-row (960x680) and two-row (860x680) top-bar layouts so OPTIONS sits cleanly below
    // top_bar without covering header controls, keeps square corners + palette, keeps DEMO 5V5 accessible,
    // and never collides with STEAM ACCOUNT LINK.
    app.options_open = true;
    app.account_editor_open = true;
    let mut one_row_bar_h = 0.0_f32;
    let mut two_row_bar_h = 0.0_f32;
    for (vp, is_two_row) in [(vec2(960.0, 680.0), false), (vec2(860.0, 680.0), true)] {
        let (r_modals, modals_out) = render_at_viewport_with_output(&mut app, &ctx, vp);
        if is_two_row {
            two_row_bar_h = r_modals.top_bar.height();
        } else {
            one_row_bar_h = r_modals.top_bar.height();
        }
        let opts_win = r_modals.options_window.expect("OPTIONS window open");
        let demo_btn = r_modals
            .options_demo_button
            .expect("DEMO 5V5 button must stay accessible inside OPTIONS");
        let acct_win = r_modals
            .account_window
            .expect("STEAM ACCOUNT LINK window open");
        assert!(
            opts_win.min.y >= r_modals.top_bar.max.y
                && opts_win.min.y <= r_modals.top_bar.max.y + 12.0
                && !opts_win.intersects(r_modals.top_bar)
                && opts_win.max.x >= vp.x - 24.0
                && opts_win.max.x <= vp.x,
            "vp={vp:?} OPTIONS window {:?} must anchor top-right below top_bar {:?}",
            opts_win,
            r_modals.top_bar
        );
        assert!(
            opts_win.contains_rect(demo_btn) && demo_btn.max.y <= vp.y,
            "vp={vp:?} DEMO 5V5 {:?} must remain accessible inside OPTIONS {:?} and viewport",
            demo_btn,
            opts_win
        );
        let mut modal_rect_shapes = Vec::new();
        for clipped in &modals_out.shapes {
            collect_painted_rect_shapes(&clipped.shape, &mut modal_rect_shapes);
        }
        assert!(
            modal_rect_shapes.iter().any(|s| {
                (s.rect.min - opts_win.min).length() <= 1.5
                    && (s.rect.max - opts_win.max).length() <= 1.5
                    && s.corner_radius == egui::CornerRadius::ZERO
                    && s.fill == P_INDIGO_1
                    && s.stroke == egui::Stroke::new(1.0_f32, P_LINE)
            }),
            "vp={vp:?} OPTIONS window {:?} must render a square (CornerRadius::ZERO) frame with P_INDIGO_1 fill and P_LINE stroke",
            opts_win
        );
        assert!(
            modal_rect_shapes.iter().any(|s| {
                (s.rect.min - acct_win.min).length() <= 1.5
                    && (s.rect.max - acct_win.max).length() <= 1.5
                    && s.corner_radius == egui::CornerRadius::ZERO
                    && s.fill == P_INDIGO_1
                    && s.stroke == egui::Stroke::new(1.0_f32, P_LINE)
            }),
            "vp={vp:?} STEAM ACCOUNT LINK window {:?} must render a square (CornerRadius::ZERO) frame with P_INDIGO_1 fill and P_LINE stroke",
            acct_win
        );
        assert!(
            (acct_win.min.y - opts_win.min.y).abs() <= 2.0
                && !acct_win.intersects(r_modals.top_bar)
                && acct_win.max.x <= opts_win.min.x - 4.0
                && acct_win.min.x >= 0.0,
            "vp={vp:?} STEAM ACCOUNT LINK {:?} must anchor beside OPTIONS {:?} below top_bar {:?}",
            acct_win,
            opts_win,
            r_modals.top_bar
        );
        assert!(
            !opts_win.intersects(acct_win),
            "vp={vp:?} OPTIONS {:?} and STEAM ACCOUNT LINK {:?} must not overlap",
            opts_win,
            acct_win
        );
    }
    // Narrow / min supported viewport bounds (640x480 and min_inner_size 640x440):
    // OPTIONS + STEAM ACCOUNT LINK never collide, and APPLY/CLOSE/DEMO 5V5 remain visible and reachable.
    for min_vp in [vec2(640.0, 480.0), vec2(640.0, 440.0)] {
        let r_narrow = render_at_viewport(&mut app, &ctx, min_vp);
        let opts_narrow = r_narrow.options_window.expect("OPTIONS open at min vp");
        let demo_narrow = r_narrow
            .options_demo_button
            .expect("DEMO 5V5 open at min vp");
        let acct_narrow = r_narrow
            .account_window
            .expect("STEAM ACCOUNT LINK open at min vp");
        let apply_btn = r_narrow
            .account_apply_button
            .expect("APPLY button must be rendered inside STEAM ACCOUNT LINK");
        let close_btn = r_narrow
            .account_close_button
            .expect("CLOSE button must be rendered inside STEAM ACCOUNT LINK");
        assert!(
            !opts_narrow.intersects(acct_narrow)
                && !opts_narrow.intersects(r_narrow.top_bar)
                && !acct_narrow.intersects(r_narrow.top_bar)
                && acct_narrow.min.x >= 0.0
                && acct_narrow.max.x <= min_vp.x
                && opts_narrow.max.y <= min_vp.y
                && acct_narrow.max.y <= min_vp.y,
            "vp={min_vp:?} OPTIONS {:?} and STEAM ACCOUNT LINK {:?} must not collide or overflow below top_bar {:?}",
            opts_narrow,
            acct_narrow,
            r_narrow.top_bar
        );
        assert!(
            acct_narrow.contains_rect(apply_btn)
                && acct_narrow.contains_rect(close_btn)
                && apply_btn.max.y <= min_vp.y
                && close_btn.max.y <= min_vp.y
                && close_btn.max.x <= min_vp.x
                && opts_narrow.contains_rect(demo_narrow)
                && demo_narrow.max.y <= min_vp.y,
            "vp={min_vp:?} buttons APPLY={apply_btn:?}, CLOSE={close_btn:?}, DEMO={demo_narrow:?} must stay reachable inside viewport"
        );
    }
    assert!(
        two_row_bar_h > one_row_bar_h + 10.0,
        "860x680 must exercise wrapped two-row top_bar ({two_row_bar_h} vs {one_row_bar_h})"
    );
}

#[test]
fn suggested_vs_enemies_cells_align_and_pick_column_follows_row_stripes() {
    let ctx = egui::Context::default();
    for mut app in [
        TrueSightGuiApp::new(AppSession::new().unwrap(), None, None),
        TrueSightGuiApp::new(make_5v5_gui_session(), None, None),
    ] {
        for viewport in [
            vec2(960.0, 680.0),
            vec2(1468.0, 960.0),
            vec2(1920.0, 1080.0),
        ] {
            let (r, full_output) = render_at_viewport_with_output(&mut app, &ctx, viewport);
            assert!(
                !r.suggested_row_rects.is_empty()
                    && r.suggested_row_rects.len() == r.suggested_vs_row_rects.len()
                    && r.suggested_row_rects.len() == r.suggested_pick_rects.len()
                    && r.suggested_row_rects.len() == r.suggested_pick_stripe_rects.len(),
                "viewport={viewport:?} suggested telemetry vector lengths mismatched"
            );

            let mut painted_rects = Vec::new();
            for clipped in &full_output.shapes {
                collect_painted_rects(&clipped.shape, &mut painted_rects);
            }
            let same_rect = |a: Rect, b: Rect, tol: f32| {
                (a.min - b.min).length() <= tol && (a.max - b.max).length() <= tol
            };

            let mut checked_visible_buttons = 0usize;
            for (idx, (((row_r, vs_r), pick_r), stripe_r)) in r
                .suggested_row_rects
                .iter()
                .zip(r.suggested_vs_row_rects.iter())
                .zip(r.suggested_pick_rects.iter())
                .zip(r.suggested_pick_stripe_rects.iter())
                .enumerate()
            {
                let pick_visible =
                    pick_r.min.y >= r.suggested.min.y && pick_r.max.y <= r.suggested.max.y;
                if pick_visible {
                    checked_visible_buttons += 1;
                }
                assert!(
                    (vs_r.center().y - row_r.center().y).abs() <= 1.0
                        && vs_r.min.y >= row_r.min.y - 0.5
                        && vs_r.max.y <= row_r.max.y + 0.5,
                    "viewport={viewport:?} row {idx} VS ENEMIES squares misaligned vertically: vs={:?} row={:?}",
                    vs_r,
                    row_r
                );
                if idx % 2 == 0 {
                    let s = stripe_r.unwrap_or_else(|| {
                        panic!(
                            "viewport={viewport:?} row {idx} PICK cell missing striped background"
                        )
                    });
                    assert!(
                        s.contains_rect(*pick_r)
                            && s.min.y <= row_r.min.y
                            && s.max.y >= row_r.max.y,
                        "viewport={viewport:?} row {idx} PICK stripe {:?} must cover PICK {:?} and row {:?}",
                        s,
                        pick_r,
                        row_r
                    );
                    assert!(
                        painted_rects
                            .iter()
                            .any(|&(rect, fill)| same_rect(rect, s, 0.5) && fill == P_INDIGO_2),
                        "viewport={viewport:?} row {idx} PICK stripe rect {:?} was not painted with P_INDIGO_2",
                        s
                    );
                    if pick_visible {
                        assert!(
                            painted_rects.iter().any(|&(rect, fill)| {
                                same_rect(rect, *pick_r, 1.5) && fill == P_INDIGO_2
                            }),
                            "viewport={viewport:?} row {idx} PICK button {:?} was not painted with P_INDIGO_2",
                            pick_r
                        );
                    }
                } else {
                    assert!(
                        stripe_r.is_none(),
                        "viewport={viewport:?} row {idx} PICK cell should stay unstriped: {:?}",
                        stripe_r
                    );
                    assert!(
                        !painted_rects.iter().any(|&(rect, fill)| {
                            fill == P_INDIGO_2
                                && rect.contains_rect(*pick_r)
                                && (rect.center().y - pick_r.center().y).abs() <= 2.0
                                && rect.height() <= row_r.height() + 12.0
                        }),
                        "viewport={viewport:?} row {idx} unstriped PICK row {:?} must not paint a P_INDIGO_2 stripe",
                        pick_r
                    );
                    if pick_visible {
                        assert!(
                            painted_rects.iter().any(|&(rect, fill)| {
                                same_rect(rect, *pick_r, 1.5) && fill == P_INDIGO_1
                            }),
                            "viewport={viewport:?} row {idx} PICK button {:?} was not painted with P_INDIGO_1",
                            pick_r
                        );
                    }
                }
            }
            assert!(
                checked_visible_buttons >= 4,
                "viewport={viewport:?} expected at least 4 visible PICK buttons inside {:?}",
                r.suggested
            );
        }
    }
}

#[test]
fn top_bar_renders_compact_vector_gear_and_info_button_without_overlap() {
    let mut app = TrueSightGuiApp::new(AppSession::new().unwrap(), None, None);
    app.onboarding_open = false;
    app.onboarding_dismissed = true;
    let ctx = egui::Context::default();

    for viewport in [vec2(960.0, 680.0), vec2(1180.0, 700.0)] {
        let r = render_at_viewport(&mut app, &ctx, viewport);
        assert!(
            (38.0..=44.0).contains(&r.options_button.width()),
            "viewport={viewport:?} gear button width must be compact (38..44px), got {}",
            r.options_button.width()
        );
        assert!(
            (20.0..=24.0).contains(&r.info_button.width()),
            "viewport={viewport:?} info button width must be ~22px, got {}",
            r.info_button.width()
        );
        assert!(r.top_bar.contains_rect(r.options_button));
        assert!(r.top_bar.contains_rect(r.info_button));
        assert!(!r.options_button.intersects(r.info_button));
        assert!(!r.info_button.intersects(r.reset_button));
        assert!(!r.info_button.intersects(r.bracket_bar));
    }

    let viewport = vec2(1180.0, 700.0);
    let r = render_at_viewport(&mut app, &ctx, viewport);
    let click_pos = r.info_button.center();
    app.onboarding_step = 2;
    for pressed in [true, false] {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), viewport)),
            events: vec![
                egui::Event::PointerMoved(click_pos),
                egui::Event::PointerButton {
                    pos: click_pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::default(),
                },
            ],
            ..Default::default()
        };
        let _ = run_test_ui(&ctx, input, |ctx| {
            app.render_frame(ctx);
        });
    }
    assert!(
        app.onboarding_open,
        "clicking top-bar `i` button must reopen onboarding guide even after dismissal"
    );
    assert_eq!(app.onboarding_step, 0);
}
