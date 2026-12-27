//! Wayland layer-shell overlay: painting, scale and idle repaints.

use crate::AppSession;
use crate::gui::TrueSightGuiApp;
use crate::gui::overlay_backend::{OverlayHostMode, build_wayland_overlay_raw_input};
use crate::gui::overlay_raster::OverlayRasterizer;
use eframe::egui::{self, Pos2, Rect, vec2};
use truesight_core::domain::Side;

#[test]
fn layer_shell_overlay_headless_tessellation_and_rasterization_picks_and_build() {
    let mut session = AppSession::new().unwrap();
    session.overlay_mode = true;
    let axe = session
        .matrix
        .heroes()
        .find(|h| h.display_name.eq_ignore_ascii_case("Axe"))
        .unwrap()
        .id;
    let invoker = session
        .matrix
        .heroes()
        .find(|h| h.display_name.eq_ignore_ascii_case("Invoker"))
        .unwrap()
        .id;
    session.set_slot_manual(Side::Allies, 0, axe);
    session.set_slot_manual(Side::Enemies, 0, invoker);

    let mut app = TrueSightGuiApp::new(session, None, None);
    let overlay_ctx = egui::Context::default();
    let mut raster = OverlayRasterizer::new();

    // 1. Draft Picks mode
    let mut out_picks = overlay_ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(380.0, 230.0))),
            ..Default::default()
        },
        |ui| {
            TrueSightGuiApp::configure_visuals_for(ui.ctx());
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    let _ = app.render_overlay_panel_with_host(ui, OverlayHostMode::LayerShell);
                });
        },
    );
    raster.apply_textures_delta(&mut out_picks.textures_delta);
    let prims_picks = overlay_ctx.tessellate(out_picks.shapes, out_picks.pixels_per_point);
    let buf_picks = raster
        .rasterize_if_dirty(380, 230, out_picks.pixels_per_point, &prims_picks)
        .expect("picks overlay should rasterize");
    let mut saw_translucent_bg = false;
    let mut saw_opaque_fg = false;
    for px in buf_picks.as_chunks::<4>().0 {
        if px[3] > 140 && px[3] < 250 {
            saw_translucent_bg = true;
        }
        if px[3] == 255 {
            saw_opaque_fg = true;
        }
    }
    assert!(saw_translucent_bg, "overlay interior should be translucent");
    assert!(saw_opaque_fg, "overlay should have opaque borders/text");

    // 2. Post-Draft Build mode
    app.session.toggle_post_draft_build_view();
    let mut out_build = overlay_ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(420.0, 168.0))),
            ..Default::default()
        },
        |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    let _ = app.render_overlay_panel_with_host(ui, OverlayHostMode::LayerShell);
                });
        },
    );
    raster.apply_textures_delta(&mut out_build.textures_delta);
    let prims_build = overlay_ctx.tessellate(out_build.shapes, out_build.pixels_per_point);
    let buf_build = raster
        .rasterize_if_dirty(420, 168, out_build.pixels_per_point, &prims_build)
        .expect("build overlay should rasterize");
    assert!(buf_build.as_chunks::<4>().0.iter().any(|px| px[3] > 0));
}

#[test]
fn wayland_overlay_context_matches_rasterizer_scale_on_first_dpi_transition_frame() {
    let ctx = egui::Context::default();

    let raw_1x = build_wayland_overlay_raw_input((380, 230), 1, Some(0.0), Vec::new(), true);
    let mut out_1x = ctx.run_ui(raw_1x, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.label("scale 1x");
        });
    });
    out_1x.textures_delta.clear();
    assert_eq!(out_1x.pixels_per_point, 1.0);

    let raw_2x = build_wayland_overlay_raw_input((380, 230), 2, Some(0.016), Vec::new(), true);
    let mut out_2x = ctx.run_ui(raw_2x, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.label("scale 2x first frame");
        });
    });
    out_2x.textures_delta.clear();
    assert_eq!(
        out_2x.pixels_per_point, 2.0,
        "1x -> 2x first frame must use 2.0 to match rasterizer"
    );

    let raw_back_1x = build_wayland_overlay_raw_input((380, 230), 1, Some(0.032), Vec::new(), true);
    let mut out_back_1x = ctx.run_ui(raw_back_1x, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.label("scale 1x first frame");
        });
    });
    out_back_1x.textures_delta.clear();
    assert_eq!(
        out_back_1x.pixels_per_point, 1.0,
        "2x -> 1x first frame must use 1.0 to match rasterizer"
    );
}

#[test]
fn wayland_overlay_glass_surface_renders_lower_default_alpha_and_responds_to_opacity() {
    let mut session = AppSession::new().unwrap();
    session.overlay_mode = true;
    session.set_slot_manual(Side::Allies, 0, truesight_core::domain::HeroId(2));
    session.set_slot_manual(Side::Enemies, 0, truesight_core::domain::HeroId(74));

    let mut app = TrueSightGuiApp::new(session, None, None);
    let overlay_ctx = egui::Context::default();
    let mut raster = OverlayRasterizer::new();

    let render_at_opacity = |app: &mut TrueSightGuiApp,
                             overlay_ctx: &egui::Context,
                             raster: &mut OverlayRasterizer,
                             opacity: f32|
     -> (u32, u32) {
        app.session.set_overlay_opacity(opacity);
        let mut out = overlay_ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(380.0, 230.0))),
                ..Default::default()
            },
            |ui| {
                TrueSightGuiApp::configure_visuals_for(ui.ctx());
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        let _ = app.render_overlay_panel_with_host(ui, OverlayHostMode::LayerShell);
                    });
            },
        );
        raster.apply_textures_delta(&mut out.textures_delta);
        let prims = overlay_ctx.tessellate(out.shapes, out.pixels_per_point);
        raster.invalidate();
        let bytes = raster
            .rasterize_if_dirty(380, 230, out.pixels_per_point, &prims)
            .expect("glass overlay should rasterize");
        // Measure translucent interior background pixels (excluding opaque borders/portraits/text).
        let mut glass_alpha_sum = 0_u64;
        let mut glass_count = 0_u64;
        for y in 26..210_usize {
            for x in 16..364_usize {
                let off = (y * 380 + x) * 4;
                let a = bytes[off + 3];
                if a > 0 && a < 225 {
                    glass_alpha_sum += u64::from(a);
                    glass_count += 1;
                }
            }
        }
        assert!(
            glass_count > 1000,
            "overlay must contain broad translucent glass field"
        );
        let max_border_alpha = (0..380_usize)
            .map(|x| u32::from(bytes[x * 4 + 3]))
            .max()
            .unwrap_or(0);
        ((glass_alpha_sum / glass_count) as u32, max_border_alpha)
    };

    let (default_alpha, border_alpha) = render_at_opacity(
        &mut app,
        &overlay_ctx,
        &mut raster,
        crate::session::DEFAULT_OVERLAY_OPACITY,
    );
    assert!(
        (120..=185).contains(&default_alpha),
        "default glass overlay interior alpha must be noticeably more transparent than legacy 235 (expected 120..=185), got {default_alpha}"
    );
    assert!(
        border_alpha >= 220,
        "outer emerald glass frame must stay crisp even when base fill is more transparent: {border_alpha}"
    );

    let (lower_alpha, _) = render_at_opacity(&mut app, &overlay_ctx, &mut raster, 0.42);
    assert!(
        lower_alpha + 20 < default_alpha,
        "lowering overlay_opacity to 0.42 must visibly reduce glass alpha ({lower_alpha} vs {default_alpha})"
    );
}

/// Runs one Wayland overlay frame the way `step_wayland_layer_overlay` does and returns whether the
/// rasterizer produced a new buffer plus the overlay context's requested repaint delay.
fn run_layer_overlay_frame(
    app: &mut TrueSightGuiApp,
    overlay_ctx: &egui::Context,
    raster: &mut OverlayRasterizer,
    size: (u32, u32),
    time: f64,
) -> (bool, std::time::Duration) {
    let raw = build_wayland_overlay_raw_input(size, 1, Some(time), Vec::new(), true);
    let mut out = overlay_ctx.run_ui(raw, |ui| {
        TrueSightGuiApp::configure_visuals_for(ui.ctx());
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let _ = app.render_overlay_panel_with_host(ui, OverlayHostMode::LayerShell);
            });
    });
    let delay = out
        .viewport_output
        .get(&overlay_ctx.viewport_id())
        .map(|v| v.repaint_delay)
        .expect("overlay viewport output");
    raster.apply_textures_delta(&mut out.textures_delta);
    let prims = overlay_ctx.tessellate(out.shapes, out.pixels_per_point);
    let presented = raster
        .rasterize_if_dirty(size.0, size.1, out.pixels_per_point, &prims)
        .is_some();
    (presented, delay)
}

#[test]
fn settled_layer_overlay_neither_presents_nor_requests_near_repaints_until_state_changes() {
    use truesight_core::domain::Side;

    let mut session = AppSession::new().unwrap();
    session.overlay_mode = true;
    let axe = session.find_hero("axe").unwrap();
    session.set_slot_manual(Side::Allies, 0, axe);
    let mut app = TrueSightGuiApp::new(session, None, None);
    let overlay_ctx = egui::Context::default();
    let mut raster = OverlayRasterizer::new();

    // egui needs two passes to settle layout; afterwards identical state must be a no-op.
    for t in 0..2 {
        run_layer_overlay_frame(
            &mut app,
            &overlay_ctx,
            &mut raster,
            (420, 230),
            t as f64 * 0.25,
        );
    }
    let near = std::time::Duration::from_millis(80);
    for t in 2..40 {
        let (presented, delay) = run_layer_overlay_frame(
            &mut app,
            &overlay_ctx,
            &mut raster,
            (420, 230),
            t as f64 * 0.25,
        );
        assert!(
            !presented,
            "frame {t}: identical output must not be presented again"
        );
        assert!(
            delay > near,
            "frame {t}: settled overlay must not chain main repaints (delay {delay:?})"
        );
    }

    // A real state change presents exactly one new frame.
    let invoker = app.session.find_hero("invoker").unwrap();
    app.session.set_slot_manual(Side::Enemies, 0, invoker);
    let mut presented_after_change = 0;
    for t in 40..46 {
        let (presented, _) = run_layer_overlay_frame(
            &mut app,
            &overlay_ctx,
            &mut raster,
            (420, 230),
            t as f64 * 0.25,
        );
        presented_after_change += usize::from(presented);
    }
    assert_eq!(
        presented_after_change, 1,
        "pick change must present once, then settle"
    );

    // A size change (resize / scale) always presents.
    let (presented, _) =
        run_layer_overlay_frame(&mut app, &overlay_ctx, &mut raster, (440, 230), 50.0);
    assert!(presented, "resize must present");
    raster.invalidate();
    let (presented, _) =
        run_layer_overlay_frame(&mut app, &overlay_ctx, &mut raster, (440, 230), 51.0);
    assert!(
        presented,
        "invalidate (PASS toggle / reconfigure) must present"
    );
}
