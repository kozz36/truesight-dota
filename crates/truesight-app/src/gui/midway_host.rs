//! Second window of the event overlay: the loose pieces, which always let clicks through, or the
//! editor over the whole monitor. The overlay window keeps the main panel.

use super::TrueSightGuiApp;
use super::midway_canvas::Stage;
use eframe::egui::{self, Pos2, Rect, Vec2, pos2, vec2};

/// Monitor assumed while the system has not reported any.
const DEFAULT_SCREEN: Vec2 = vec2(1920.0, 1080.0);

fn window(area: Rect) -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_position(area.min)
        .with_inner_size(area.size())
        .with_always_on_top()
        .with_decorations(false)
        .with_transparent(true)
        .with_has_shadow(false)
        .with_resizable(false)
        .with_taskbar(false)
}

impl TrueSightGuiApp {
    /// Shows the second window as a viewport (Windows, X11, GNOME). Returns whether the editor is
    /// open, which replaces the overlay window.
    pub(super) fn step_midway_viewports(&mut self, ctx: &egui::Context) -> bool {
        if self.midway_editing() {
            // The window of the pieces closes meanwhile; the next one needs its commands again.
            self.midway_editor.loose_frames = 0;
            let stage = self.midway_viewport_stage(ctx);
            let id = egui::ViewportId::from_hash_of("truesight_midway_editor");
            let builder = window(Rect::from_min_size(stage.origin, stage.size))
                .with_title("TrueSight Dota — Overlay editor");
            ctx.show_viewport_immediate(id, builder, |ui, _class| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| self.render_midway_editor(ui, stage, false));
            });
            return true;
        }
        if self.session.is_overlay_visible() && self.midway_has_loose() {
            self.show_loose_viewport(ctx);
        } else {
            self.midway_editor.loose = None;
            self.midway_editor.loose_frames = 0;
        }
        false
    }

    fn show_loose_viewport(&mut self, ctx: &egui::Context) {
        let stage = self.midway_viewport_stage(ctx);
        // The window takes the size of the pieces in the last frame.
        let area = self.midway_editor.loose;
        let shown = area.unwrap_or(Rect::from_min_size(Pos2::ZERO, Vec2::splat(8.0)));
        let id = egui::ViewportId::from_hash_of("truesight_midway_pieces");
        let builder = window(shown.translate(stage.origin.to_vec2()))
            .with_active(false)
            .with_mouse_passthrough(true)
            .with_title("TrueSight Dota — Overlay pieces");
        ctx.show_viewport_immediate(id, builder, |ui, _class| {
            // Some systems only accept it once the window exists.
            if self.midway_editor.loose_frames < 3 {
                self.midway_editor.loose_frames += 1;
                let through = egui::ViewportCommand::MousePassthrough(true);
                ui.ctx().send_viewport_cmd(through);
                ctx.request_repaint();
            }
            let _palette = super::skin::activate(self.session.effective_overlay_theme());
            self.textures.ensure_loaded(ui.ctx());
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    super::skin::apply_overlay_style(ui);
                    let origin = Pos2::ZERO - shown.min.to_vec2();
                    let drawn = self.midway_loose_pieces(ui, origin, stage.size, &self.textures);
                    let drawn =
                        drawn.map(|rect| on_stage(rect.translate(-origin.to_vec2()), stage));
                    if self.midway_editor.loose != drawn {
                        self.midway_editor.loose = drawn;
                        ctx.request_repaint();
                    }
                });
        });
    }

    fn midway_viewport_stage(&self, ctx: &egui::Context) -> Stage {
        let scale = ctx.pixels_per_point().max(0.5);
        let geometry = self.session.overlay_geometry.scale_to_desktop_pixels(scale);
        let monitor = self.session.resolve_monitor_for_overlay(geometry);
        monitor.map_or(
            Stage {
                origin: Pos2::ZERO,
                size: ctx
                    .input(|input| input.viewport().monitor_size)
                    .unwrap_or(DEFAULT_SCREEN),
            },
            |monitor| Stage {
                origin: pos2(monitor.x, monitor.y) / scale,
                size: vec2(monitor.width, monitor.height) / scale,
            },
        )
    }
}

/// `rect` on whole points and inside the monitor.
fn on_stage(rect: Rect, stage: Stage) -> Rect {
    let rect = Rect::from_min_max(rect.min.floor(), rect.max.ceil());
    rect.intersect(Rect::from_min_size(Pos2::ZERO, stage.size))
}

#[cfg(target_os = "linux")]
pub(super) use layer::CanvasLayer;

#[cfg(target_os = "linux")]
mod layer {
    use super::super::TrueSightGuiApp;
    use super::super::midway_canvas::Stage;
    use super::super::overlay_backend::{
        LayerCommand, LayerEvent, build_wayland_overlay_raw_input,
    };
    use super::super::overlay_raster::RasterFrame;
    use super::super::wayland_layer::WaylandLayerHandle;
    use super::{DEFAULT_SCREEN, on_stage};
    use eframe::egui::{self, ClippedPrimitive, Event, Pos2, Rect, Ui, UiBuilder, epaint, vec2};
    use std::time::{Duration, Instant};

    /// Minimum interval between full-monitor editor frames during a drag.
    const DRAG_FRAME_INTERVAL: Duration = Duration::from_millis(16);

    /// Where the loose pieces are drawn, far from the overlay window: both are parts of one frame.
    const ASIDE: Pos2 = Pos2::new(16_384.0, 0.0);

    /// Wayland surface of the second window. It lives only while it is needed, so the memory of a
    /// full-screen editor goes away with it.
    pub(in crate::gui) struct CanvasLayer {
        handle: WaylandLayerHandle,
        editing: bool,
        /// On the desktop.
        area: Rect,
        /// `None` until the compositor accepts the surface.
        scale: Option<i32>,
        cursor: egui::CursorIcon,
        frame: RasterFrame,
        last_present: Option<Instant>,
    }

    impl CanvasLayer {
        fn open(ctx: &egui::Context, area: Rect, editing: bool) -> Option<Self> {
            let handle = WaylandLayerHandle::start(ctx.clone()).ok()?;
            let (x, y, width, height) = whole(area);
            handle.send(LayerCommand::Show {
                is_post_draft: false,
                x,
                y,
                width,
                height,
                min_w: width,
                min_h: height,
                click_through: !editing,
            });
            Some(Self {
                handle,
                editing,
                area,
                scale: None,
                cursor: egui::CursorIcon::Default,
                frame: RasterFrame::default(),
                last_present: None,
            })
        }

        fn move_to(&mut self, area: Rect) {
            if self.area == area {
                return;
            }
            self.area = area;
            let (x, y, width, height) = whole(area);
            self.handle.send(LayerCommand::SetGeometry {
                is_post_draft: false,
                x,
                y,
                width,
                height,
                min_w: width,
                min_h: height,
            });
        }

        /// What the pointer did, or `None` when the compositor closed the surface.
        fn poll(&mut self) -> Option<Vec<Event>> {
            let mut events = Vec::new();
            let mut latest_move: Option<Pos2> = None;
            let flush_move = |events: &mut Vec<Event>, latest_move: &mut Option<Pos2>| {
                if let Some(pos) = latest_move.take() {
                    events.push(Event::PointerMoved(pos));
                }
            };
            for event in self.handle.poll_events() {
                match event {
                    LayerEvent::Configured { scale, .. } => {
                        self.scale = Some(scale.max(1));
                        self.frame = RasterFrame::default();
                    }
                    LayerEvent::PointerMoved { x, y } => {
                        latest_move = Some(Pos2::new(x, y));
                    }
                    LayerEvent::PointerLeft => {
                        flush_move(&mut events, &mut latest_move);
                        events.push(Event::PointerGone);
                    }
                    LayerEvent::PointerButton {
                        x,
                        y,
                        button,
                        pressed,
                    } => {
                        flush_move(&mut events, &mut latest_move);
                        events.push(Event::PointerButton {
                            pos: Pos2::new(x, y),
                            button,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        });
                    }
                    LayerEvent::Closed => return None,
                    _ => {}
                }
            }
            flush_move(&mut events, &mut latest_move);
            Some(events)
        }
    }

    fn whole(area: Rect) -> (i32, i32, u32, u32) {
        let size = area.size().round();
        (
            area.min.x.round() as i32,
            area.min.y.round() as i32,
            size.x.max(1.0) as u32,
            size.y.max(1.0) as u32,
        )
    }

    impl TrueSightGuiApp {
        pub(in crate::gui) fn midway_layer_stage(&self) -> Stage {
            let geometry = self.session.overlay_geometry;
            let center = Pos2::new(
                geometry.x + geometry.width * 0.5,
                geometry.y + geometry.height * 0.5,
            );
            let outputs = self.wayland_logical_outputs.iter().map(|output| {
                let origin = Pos2::new(output.x as f32, output.y as f32);
                Rect::from_min_size(origin, vec2(output.width as f32, output.height as f32))
            });
            let closest = outputs.min_by(|a, b| {
                let far = |output: &Rect| output.distance_to_pos(center);
                far(a).total_cmp(&far(b))
            });
            let output = closest.unwrap_or(Rect::from_min_size(Pos2::ZERO, DEFAULT_SCREEN));
            Stage {
                origin: output.min,
                size: output.size(),
            }
        }

        /// Runs one frame of the editor on its own surface.
        pub(in crate::gui) fn step_midway_editor_layer(&mut self, main_ctx: &egui::Context) {
            let stage = self.midway_layer_stage();
            let area = Rect::from_min_size(stage.origin, stage.size);
            let current = self.midway_layer.take();
            let current = current.filter(|layer| layer.editing && layer.area == area);
            let Some(mut layer) = current.or_else(|| CanvasLayer::open(main_ctx, area, true))
            else {
                self.overlay_editing = false;
                return;
            };
            let Some(events) = layer.poll() else {
                return main_ctx.request_repaint();
            };
            let Some(scale) = layer.scale else {
                self.midway_layer = Some(layer);
                return;
            };
            let (.., width, height) = whole(area);
            let time = main_ctx.input(|input| Some(input.time));
            let raw = build_wayland_overlay_raw_input((width, height), scale, time, events, true);
            let ctx = self.overlay_ctx.clone();
            let mut output = ctx.run_ui(raw, |ui| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| self.render_midway_editor(ui, stage, true));
            });
            self.overlay_rasterizer
                .apply_textures_delta(&mut output.textures_delta);
            let cursor = output.platform_output.cursor_icon;
            if layer.cursor != cursor {
                layer.cursor = cursor;
                layer.handle.send(LayerCommand::SetCursor(cursor));
            }
            let pace_wait = self
                .midway_editor
                .is_dragging()
                .then(|| {
                    layer
                        .last_present
                        .and_then(|at| DRAG_FRAME_INTERVAL.checked_sub(at.elapsed()))
                })
                .flatten();
            if let Some(wait) = pace_wait {
                main_ctx.request_repaint_after(wait);
            } else {
                let prims = ctx.tessellate(output.shapes, output.pixels_per_point);
                self.present(&mut layer, &prims);
            }
            self.midway_layer = Some(layer);
            let viewport = output.viewport_output.get(&ctx.viewport_id());
            if !self.overlay_editing {
                main_ctx.request_repaint();
            } else if pace_wait.is_none()
                && let Some(delay) = viewport.map(|viewport| viewport.repaint_delay)
                && delay <= std::time::Duration::from_millis(80)
            {
                main_ctx.request_repaint_after(delay);
            }
        }

        fn present(&mut self, layer: &mut CanvasLayer, prims: &[ClippedPrimitive]) {
            let Some(scale) = layer.scale else {
                return;
            };
            let (.., width, height) = whole(layer.area);
            let (width_px, height_px) = (width * scale as u32, height * scale as u32);
            self.overlay_rasterizer.swap_frame(&mut layer.frame);
            let picture = self.overlay_rasterizer.rasterize_if_dirty(
                width_px,
                height_px,
                scale as f32,
                prims,
            );
            if let Some(picture) = picture {
                layer.last_present = Some(Instant::now());
                layer.handle.send(LayerCommand::PresentFrame {
                    width_px,
                    height_px,
                    scale,
                    argb8888: picture.to_vec(),
                });
            }
            self.overlay_rasterizer.swap_frame(&mut layer.frame);
        }

        /// Draws the loose pieces beside the overlay window, in the same frame and with the same
        /// textures. Returns the box around them on the monitor.
        pub(in crate::gui) fn midway_loose_aside(&self, ui: &mut Ui, stage: Stage) -> Option<Rect> {
            if !self.midway_has_loose() {
                return None;
            }
            let _palette = super::super::skin::activate(self.session.effective_overlay_theme());
            let aside = Rect::from_min_size(ASIDE, stage.size);
            let mut ui = ui.new_child(UiBuilder::new().id_salt("midway_loose").max_rect(aside));
            ui.set_clip_rect(aside);
            let textures = &self.overlay_textures;
            let around = self.midway_loose_pieces(&mut ui, ASIDE, stage.size, textures)?;
            Some(on_stage(around.translate(-ASIDE.to_vec2()), stage))
        }

        /// Shows the loose pieces of a frame on their surface and returns the rest of the frame.
        pub(in crate::gui) fn step_midway_loose_layer(
            &mut self,
            main_ctx: &egui::Context,
            loose: Option<Rect>,
            stage: Stage,
            prims: Vec<ClippedPrimitive>,
        ) -> Vec<ClippedPrimitive> {
            let Some(loose) = loose else {
                self.midway_layer = None;
                return prims;
            };
            let edge = ASIDE.x * 0.5;
            let (mut pieces, rest): (Vec<_>, Vec<_>) = prims
                .into_iter()
                .partition(|prim| prim.clip_rect.min.x > edge);
            let by = -(ASIDE.to_vec2() + loose.min.to_vec2());
            for prim in &mut pieces {
                prim.clip_rect = prim.clip_rect.translate(by);
                if let epaint::Primitive::Mesh(mesh) = &mut prim.primitive {
                    mesh.translate(by);
                }
            }
            let area = loose.translate(stage.origin.to_vec2());
            let current = self.midway_layer.take().filter(|layer| !layer.editing);
            let Some(mut layer) = current.or_else(|| CanvasLayer::open(main_ctx, area, false))
            else {
                return rest;
            };
            if layer.poll().is_none() {
                main_ctx.request_repaint();
                return rest;
            }
            layer.move_to(area);
            self.present(&mut layer, &pieces);
            self.midway_layer = Some(layer);
            rest
        }
    }
}
