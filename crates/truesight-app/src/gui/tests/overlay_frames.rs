//! Theme frames of the overlay never cut or cover its content.

use crate::AppSession;
use crate::gui::TrueSightGuiApp;
use crate::gui::overlay_backend::OverlayHostMode;
use crate::gui::overlay_raster::OverlayRasterizer;
use eframe::egui::{self, Pos2, Rect, vec2};

/// Share of opaque pixels on each window edge, in top, right, bottom, left order.
fn edge_coverage(argb: &[u8], w: usize, h: usize) -> [f32; 4] {
    let opaque = |x: usize, y: usize| argb[(y * w + x) * 4 + 3] > 60;
    let share = |hits: usize, len: usize| hits as f32 / len as f32;
    [
        share((0..w).filter(|x| opaque(*x, 0)).count(), w),
        share((0..h).filter(|y| opaque(w - 1, *y)).count(), h),
        share((0..w).filter(|x| opaque(*x, h - 1)).count(), w),
        share((0..h).filter(|y| opaque(0, *y)).count(), h),
    ]
}

#[test]
fn rendered_overlay_frames_are_not_cut_by_the_window() {
    for theme in crate::session::UiTheme::ALL {
        let mut session = AppSession::new().unwrap();
        session.ui_theme = theme;
        let mut app = TrueSightGuiApp::new(session, None, None);
        app.load_demo_5v5();
        app.session.overlay_mode = true;
        let _guard = crate::gui::skin::activate(theme);
        for (w, h) in [(380_u32, 230_u32), (420, 168)] {
            let ctx = egui::Context::default();
            crate::gui::skin::sync_skin(&ctx, theme);
            let mut raster = OverlayRasterizer::new();
            let mut edges = [1.0; 4];
            for _ in 0..2 {
                let size = vec2(w as f32, h as f32);
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| {
                    let _ = app.render_overlay_panel_with_host(ui, OverlayHostMode::LayerShell);
                });
                raster.apply_textures_delta(&mut out.textures_delta);
                let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
                if let Some(argb) = raster.rasterize_if_dirty(w, h, 1.0, &prims) {
                    edges = edge_coverage(argb, w as usize, h as usize);
                }
            }
            if theme.is_rendered() {
                // Only the tips of corner ornaments may touch the window edge.
                assert!(
                    edges.iter().all(|e| *e < 0.15),
                    "{theme:?} {w}x{h}: {edges:?}"
                );
            } else {
                assert!(
                    edges.iter().all(|e| *e > 0.9),
                    "{theme:?} {w}x{h}: {edges:?}"
                );
            }
            app.session.toggle_post_draft_build_view();
        }
    }
}

fn win_label(shape: &egui::Shape) -> Option<Rect> {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().find_map(win_label),
        egui::Shape::Text(t) if t.galley.text().contains('%') => Some(t.visual_bounding_rect()),
        _ => None,
    }
}

#[test]
fn overlay_content_never_sits_on_the_frame() {
    let sizes = [
        (380.0, 230.0),
        (420.0, 168.0),
        (280.0, 160.0),
        (560.0, 320.0),
    ];
    for theme in crate::session::UiTheme::ALL {
        let mut session = AppSession::new().unwrap();
        session.ui_theme = theme;
        let mut app = TrueSightGuiApp::new(session, None, None);
        app.load_demo_5v5();
        app.session.overlay_mode = true;
        let _guard = crate::gui::skin::activate(theme);
        for build_view in [false, true] {
            for (w, h) in sizes {
                let what = format!("{theme:?} build={build_view} {w}x{h}");
                let ctx = egui::Context::default();
                crate::gui::skin::sync_skin(&ctx, theme);
                let window = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
                let margin = crate::gui::skin::overlay_margin(window.size(), build_view);
                let free = window - margin;
                let run = |app: &mut TrueSightGuiApp| {
                    let mut panel = None;
                    let input = egui::RawInput {
                        screen_rect: Some(window),
                        ..Default::default()
                    };
                    let mut out = ctx.run_ui(input, |ui| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::NONE)
                            .show(ui, |ui| {
                                panel = Some(app.render_overlay_panel_with_host(
                                    ui,
                                    OverlayHostMode::LayerShell,
                                ));
                            });
                    });
                    out.textures_delta.clear();
                    let win = out.shapes.iter().find_map(|s| win_label(&s.shape));
                    (panel.expect("overlay panel"), win.expect("win label"))
                };
                run(&mut app);
                let (panel, win) = run(&mut app);
                // The panel only outgrows its window when the content does not fit.
                assert!(
                    window.expand(0.5).contains_rect(panel.rect),
                    "{what}: {:?}",
                    panel.rect
                );
                assert!(
                    free.expand(0.5).contains_rect(panel.drag_handle),
                    "{what}: grip"
                );
                assert!(
                    win.right() <= panel.faction_swap_button.left(),
                    "{what}: the title collides with the buttons"
                );
                if !build_view {
                    assert!(
                        free.expand(0.5).contains_rect(panel.matrix_rect),
                        "{what}: matrix {:?} outside {free:?}",
                        panel.matrix_rect
                    );
                    assert!(
                        (panel.matrix_rect.top() - panel.picks_col_rect.top()).abs() < 1.0,
                        "{what}: the matrix starts level with the role selector"
                    );
                }

                // The frame alone, over a fully transparent backdrop, leaves that area readable.
                if theme.is_rendered() {
                    let mut raster = OverlayRasterizer::new();
                    let input = egui::RawInput {
                        screen_rect: Some(window),
                        ..Default::default()
                    };
                    let bare = egui::Context::default();
                    crate::gui::skin::sync_skin(&bare, theme);
                    let mut out = bare.run_ui(input, |ui| {
                        let frame =
                            crate::gui::skin::overlay_surface(ui.ctx(), window, 0.0, build_view);
                        ui.painter().add(frame.expect("frame"));
                    });
                    raster.apply_textures_delta(&mut out.textures_delta);
                    let prims = bare.tessellate(out.shapes, 1.0);
                    let argb = raster
                        .rasterize_if_dirty(w as u32, h as u32, 1.0, &prims)
                        .expect("frame pixels");
                    let (mut covered, mut total) = (0, 0);
                    for y in free.top() as usize..free.bottom() as usize {
                        for x in free.left() as usize..free.right() as usize {
                            total += 1;
                            covered += usize::from(argb[(y * w as usize + x) * 4 + 3] > 150);
                        }
                    }
                    let share = covered as f32 / total as f32;
                    assert!(share < 0.01, "{what}: frame covers {share} of the content");
                }
            }
            app.session.toggle_post_draft_build_view();
        }
    }
}
