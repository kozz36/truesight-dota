//! Windows of the overlay: which host shows them, and the viewport used without layer shell.

use super::TrueSightGuiApp;
#[cfg(target_os = "linux")]
use super::overlay_backend;
use eframe::egui;

impl TrueSightGuiApp {
    /// Shows, moves or hides the overlay windows after the main window is drawn.
    pub(super) fn step_overlay_windows(
        &mut self,
        ctx: &egui::Context,
        f8_root: bool,
        pass_toggled_this_frame: bool,
    ) {
        #[cfg(target_os = "linux")]
        let handled_wayland_layer =
            if self.overlay_backend == overlay_backend::OverlayBackendKind::WaylandLayerShell {
                self.step_wayland_layer_overlay(ctx);
                true
            } else {
                false
            };
        #[cfg(not(target_os = "linux"))]
        let handled_wayland_layer = false;

        let editor = !handled_wayland_layer && self.step_midway_viewports(ctx);
        if !handled_wayland_layer && !editor && self.session.is_overlay_visible() {
            self.render_viewport_overlay(ctx, f8_root, pass_toggled_this_frame);
        } else if !handled_wayland_layer {
            self.overlay_applied_click_through = None;
            self.overlay_passthrough_repaint_frames = 0;
            self.overlay_drag_armed = None;
            self.overlay_resize_armed = None;
            self.overlay_viewport_sync.reset();
            self.last_overlay_is_post_draft = None;
        }
    }

    /// Renders the secondary `eframe` overlay viewport used on GNOME/Mutter, X11, Windows, and macOS.
    pub(super) fn render_viewport_overlay(
        &mut self,
        ctx: &egui::Context,
        f8_root: bool,
        pass_toggled_this_frame: bool,
    ) {
        let overlay_id = egui::ViewportId::from_hash_of("truesight_compact_overlay");
        let is_post_draft = self.session.is_post_draft_build_view();
        let target_geom = self.session.active_overlay_geometry();
        let mut builder =
            super::overlay::build_overlay_viewport_builder(target_geom, is_post_draft);
        if self.overlay_resized_by_app {
            builder = super::overlay_sync::without_snapping(builder);
        }
        ctx.show_viewport_immediate(overlay_id, builder, |vui, _class| {
            let vctx = vui.ctx().clone();
            if self
                .last_overlay_is_post_draft
                .is_some_and(|prev| prev != is_post_draft)
            {
                self.overlay_viewport_sync.begin_programmatic_move();
                let min_sz = if is_post_draft {
                    egui::vec2(220.0, 104.0)
                } else {
                    egui::vec2(280.0, 160.0)
                };
                vctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(min_sz));
                vctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                    target_geom.width,
                    target_geom.height,
                )));
                let has_pos = vctx.input(|i| {
                    let vp = i.viewport();
                    vp.outer_rect.is_some() || vp.inner_rect.is_some()
                });
                if has_pos {
                    vctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                        target_geom.x,
                        target_geom.y,
                    )));
                }
            }
            self.last_overlay_is_post_draft = Some(is_post_draft);

            if !f8_root && Self::is_non_repeating_key_pressed(&vctx, egui::Key::F8) {
                self.session.dismiss_overlay();
                ctx.request_repaint();
            }
            if !pass_toggled_this_frame
                && !self.hotkey_recording
                && super::hotkey::is_pass_shortcut_pressed(&vctx, self.session.pass_hotkey)
            {
                let next = !self.session.overlay_geometry.click_through;
                self.set_overlay_click_through_live(ctx, next);
            }

            self.sync_live_overlay_viewport_geometry(&vctx);
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(vui, |ui| {
                    let _ = self.render_overlay_panel(ui);
                });

            let click_through = self.session.overlay_geometry.click_through;
            if self.overlay_applied_click_through != Some(click_through) {
                vctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(click_through));
                self.overlay_applied_click_through = Some(click_through);
                self.overlay_passthrough_repaint_frames = 2;
                ctx.request_repaint();
                ctx.request_repaint_of(overlay_id);
            } else if self.overlay_passthrough_repaint_frames > 0 {
                self.overlay_passthrough_repaint_frames -= 1;
                if !click_through {
                    vctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(false));
                }
                ctx.request_repaint();
                ctx.request_repaint_of(overlay_id);
            }
        });
    }
}
