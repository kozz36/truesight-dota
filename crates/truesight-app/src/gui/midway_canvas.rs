//! Editor of the event overlay, opened with the pencil: the whole screen, with every piece to drag,
//! join, resize or hide. Also the window of the loose pieces while playing.

use super::TrueSightGuiApp;
use super::i18n as t;
use super::midway_panel::{View, recipes_view_name};
use super::midway_pieces::{PanelArea, TAB_HEIGHT, section_title};
use super::midway_shape::{clear_of, dock_at, free_place, snapped};
use super::overlay_icons::{paint_eye_icon, paint_frame_icon, paint_piece_icon, paint_turn_icon};
use super::skin::{overlay_icon_button, pal, stone_button};
use super::theme::{GuiTextureCache, P_CYAN, P_GEM};
use crate::session::{Dock, MidwayFrame, MidwayLayout, MidwaySection, OverlayGeometry, UiLanguage};
use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, FontId, Id, Layout, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};

/// Changes that can be undone.
const MAX_UNDO: usize = 60;
/// Movement that turns a click into a drag.
const DRAG_START: f32 = 5.0;
/// Where the pointer holds a section that was just taken out.
const GRIP: Vec2 = vec2(70.0, 26.0);
/// Smallest and largest size of the main panel.
const MAIN_SIZE: (Vec2, Vec2) = (vec2(280.0, 160.0), vec2(840.0, 720.0));

/// The monitor under the overlay.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Stage {
    /// Its corner in the coordinates of the overlay geometry.
    pub(super) origin: Pos2,
    pub(super) size: Vec2,
}

impl Stage {
    /// Parts of the screen the app reads during the event, which pieces leave free.
    fn zones(&self) -> [(Rect, t::Phrase); 2] {
        let k = self.size.y / 1080.0;
        let middle = self.size.x * 0.5;
        let zone = |x0: f32, y0: f32, x1: f32, y1: f32| {
            Rect::from_min_max(pos2(x0, y0 * k), pos2(x1, y1 * k))
        };
        [
            (zone(110.0 * k, 0.0, 620.0 * k, 80.0), t::EDIT_ZONE_TEAM),
            (
                zone(middle - 500.0 * k, 175.0, middle + 196.0 * k, 246.0),
                t::EDIT_ZONE_SHOP,
            ),
        ]
    }
}

#[derive(Debug, Clone, Copy)]
enum Drag {
    /// Held, not moved yet: it is still where it was.
    Section {
        section: MidwaySection,
        from: Pos2,
    },
    /// `grab` goes from the corner of the panel to the pointer.
    Panel {
        panel: usize,
        grab: Vec2,
    },
    Size {
        panel: usize,
        zoom: f32,
        width: f32,
    },
}

/// State of the editor that is not part of the arrangement.
#[derive(Default)]
pub(super) struct MidwayEditor {
    undo: Vec<(MidwayLayout, OverlayGeometry)>,
    drag: Option<Drag>,
    /// Size of every panel in the last frame.
    sizes: Vec<Vec2>,
    /// Box around the loose pieces, on the monitor.
    pub(super) loose: Option<Rect>,
    /// Frames of the window of the loose pieces since it opened.
    pub(super) loose_frames: u8,
}

impl MidwayEditor {
    pub(super) fn piece_size(&self, panel: usize) -> Vec2 {
        self.sizes.get(panel).copied().unwrap_or(Vec2::ZERO)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }
}

#[derive(Clone, Copy)]
enum Click {
    Turn(MidwaySection),
    Eye(MidwaySection),
    TakeOut(MidwaySection),
    Join(MidwaySection),
    Frame(usize),
    Frames(MidwayFrame),
    Undo,
    JoinAll,
    SplitAll,
    Reset,
    Done,
}

/// Stable ids of the controls of the editor.
pub(super) fn control_id(what: &str, section: MidwaySection) -> Id {
    Id::unique(("midway_edit", what, section))
}

const fn frame_name(frame: MidwayFrame) -> t::Phrase {
    match frame {
        MidwayFrame::Full => t::FRAME_FULL,
        MidwayFrame::Thin => t::FRAME_THIN,
        MidwayFrame::Bare => t::FRAME_BARE,
    }
}

/// Corner of each section on `screen` after separating all: around the fight, off the hero.
fn split_place(section: MidwaySection, screen: Vec2) -> (f32, f32) {
    let (x, y) = match section {
        MidwaySection::Team => (0.012, 0.36),
        MidwaySection::NextHeroes => (0.012, 0.50),
        MidwaySection::Recipes => (0.17, 0.50),
        MidwaySection::Shop => (0.78, 0.28),
        MidwaySection::Purchases => (0.78, 0.41),
        MidwaySection::Items => (0.78, 0.53),
        MidwaySection::Skills => (0.78, 0.70),
    };
    ((x * screen.x).round(), (y * screen.y).round())
}

impl TrueSightGuiApp {
    /// Whether the editor covers the screen instead of the overlay window.
    pub(super) fn midway_editing(&mut self) -> bool {
        // Letting clicks through also locks the arrangement.
        if self.overlay_editing
            && (self.session.midway.is_none()
                || self.session.overlay_geometry.click_through
                || !self.session.is_overlay_visible())
        {
            self.overlay_editing = false;
        }
        if !self.overlay_editing {
            self.midway_editor.undo.clear();
            self.midway_editor.drag = None;
        }
        self.overlay_editing
    }

    /// Whether some pieces are out of the overlay window.
    pub(super) fn midway_has_loose(&self) -> bool {
        self.session.midway.is_some() && !self.session.midway_layout.is_joined()
    }

    /// Draws the editor over the whole `stage`, whose corner is the one of `ui`.
    pub(super) fn render_midway_editor(&mut self, ui: &mut Ui, stage: Stage, layer_shell: bool) {
        let _palette = super::skin::activate(self.session.effective_overlay_theme());
        if !layer_shell && pal().theme != self.session.ui_theme {
            super::skin::apply_overlay_style(ui);
        }
        let textures = if layer_shell {
            &mut self.overlay_textures
        } else {
            &mut self.textures
        };
        textures.ensure_loaded(ui.ctx());
        let lang = self.session.ui_language;
        let screen = Rect::from_min_size(Pos2::ZERO, stage.size);
        ui.painter()
            .rect_filled(screen, 0.0, Color32::from_black_alpha(120));
        for (zone, text) in stage.zones() {
            let red = super::surfaces::OVERLAY_DIRE_TEXT;
            let painter = ui.painter();
            painter.rect_filled(zone, 0.0, red.gamma_multiply(0.14));
            painter.rect_stroke(zone, 0.0, Stroke::new(1.0_f32, red), StrokeKind::Inside);
            let font = FontId::proportional(12.0);
            painter.text(
                zone.center(),
                Align2::CENTER_CENTER,
                text.get(lang),
                font,
                red,
            );
        }

        let mut clicked = None;
        let areas = self.draw_pieces(ui, stage, layer_shell);
        for area in &areas {
            self.piece_controls(ui, area, &mut clicked);
        }
        self.midway_editor.sizes = vec![Vec2::ZERO; self.session.midway_layout.panels().len()];
        for area in &areas {
            self.midway_editor.sizes[area.panel] = area.rect.size();
        }
        self.drag_pieces(ui, &areas, stage);
        self.editor_toolbar(ui, stage, &mut clicked);
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            clicked = Some(Click::Done);
        }
        if let Some(click) = clicked {
            self.apply_click(click, &areas, stage);
            ui.ctx().request_repaint();
        }
    }

    fn draw_pieces(&self, ui: &mut Ui, stage: Stage, layer_shell: bool) -> Vec<PanelArea> {
        let Some(midway) = self.session.midway.as_ref() else {
            return Vec::new();
        };
        let textures: &GuiTextureCache = if layer_shell {
            &self.overlay_textures
        } else {
            &self.textures
        };
        let panels = self.session.midway_layout.panels();
        // The piece in hand goes on top.
        let held = match self.midway_editor.drag {
            Some(Drag::Panel { panel, .. }) => panel,
            _ => usize::MAX,
        };
        let mut order: Vec<usize> = (0..panels.len()).collect();
        order.sort_by_key(|panel| *panel == held);
        let geometry = self.session.overlay_geometry;
        let drawn = order.into_iter().map(|panel| {
            let (corner, size, k) = if panel == 0 {
                let corner = pos2(geometry.x, geometry.y) - stage.origin.to_vec2();
                (corner, Some(vec2(geometry.width, geometry.height)), 1.0)
            } else {
                let pos = panels[panel].pos;
                (pos2(pos.0, pos.1), None, panels[panel].zoom)
            };
            let view = View {
                midway,
                textures,
                k,
            };
            self.midway_piece(ui, panel, corner, size, view, true)
        });
        drawn.collect()
    }

    /// The handles and buttons over a drawn panel, on top of its content.
    fn piece_controls(&mut self, ui: &mut Ui, area: &PanelArea, clicked: &mut Option<Click>) {
        let lang = self.session.ui_language;
        let layout = &self.session.midway_layout;
        let panel = area.panel;
        let alone = panel > 0 && layout.panels()[panel].sections().count() == 1;
        let mut start = None;
        if let Some(head) = area.head {
            let id = Id::unique(("midway_edit", "head", panel));
            let handle = ui.interact(head, id, Sense::click_and_drag());
            if handle.on_hover_cursor(CursorIcon::Grab).drag_started() {
                start = Some(None);
            }
            let title = if panel == 0 {
                "TRUESIGHT"
            } else {
                t::EDIT_MOVE_TOGETHER.get(lang)
            };
            let mut bar = control_bar(ui, head, title, pal().accent);
            frame_button(&mut bar, layout, panel, lang, clicked);
        }
        for (section, _, rect) in area.columns.iter().flat_map(|column| &column.sections) {
            let section = *section;
            let handle = ui.interact(
                *rect,
                control_id("section", section),
                Sense::click_and_drag(),
            );
            if handle.on_hover_cursor(CursorIcon::Grab).drag_started() {
                start = Some(Some(section));
            }
            let strip = Rect::from_min_size(rect.min, vec2(rect.width(), TAB_HEIGHT));
            let shown = layout.is_shown(section);
            let color = if shown { pal().bright } else { pal().muted };
            let mut bar = control_bar(ui, strip, section_title(section).get(lang), color);
            let size = vec2(20.0, 17.0);
            let out = !alone;
            let hover = if out { t::EDIT_TAKE_OUT } else { t::EDIT_JOIN };
            let piece = overlay_icon_button(
                &mut bar,
                size,
                P_CYAN,
                false,
                hover.get(lang),
                |painter, rect, color| paint_piece_icon(painter, rect, color, out),
            );
            if tagged(&bar, &piece, "piece", section) {
                *clicked = Some(if out {
                    Click::TakeOut(section)
                } else {
                    Click::Join(section)
                });
            }
            if alone {
                frame_button(&mut bar, layout, panel, lang, clicked);
            }
            let hover = if shown { t::EDIT_HIDE } else { t::EDIT_SHOW };
            let eye = overlay_icon_button(
                &mut bar,
                size,
                P_CYAN,
                false,
                hover.get(lang),
                |painter, rect, color| paint_eye_icon(painter, rect, color, shown),
            );
            if tagged(&bar, &eye, "eye", section) {
                *clicked = Some(Click::Eye(section));
            }
            // These say how many are shown instead of having an icon.
            let count = match section {
                MidwaySection::Recipes => Some((
                    t::MIDWAY_RECIPES_MODE_HOVER,
                    recipes_view_name(layout.recipes, lang),
                )),
                MidwaySection::Purchases => {
                    Some((t::MIDWAY_BUY_MODE_HOVER, layout.purchases.as_str()))
                }
                _ => None,
            };
            if matches!(section, MidwaySection::Items)
                || count.is_some()
                || (section.can_turn() && panel > 0)
            {
                let (hover, count) = match count {
                    Some((phrase, count)) => (phrase.fill(lang, &[&count]), count),
                    None => (t::EDIT_TURN.get(lang).to_owned(), ""),
                };
                let paint = |painter: &egui::Painter, rect: Rect, color| {
                    if count.is_empty() {
                        return paint_turn_icon(painter, rect, color);
                    }
                    let size = if count.len() > 1 { 7.0 } else { 11.0 };
                    let font = egui::FontId::proportional(size);
                    painter.text(rect.center(), Align2::CENTER_CENTER, count, font, color);
                };
                let turn = overlay_icon_button(&mut bar, size, P_CYAN, false, &hover, paint);
                if tagged(&bar, &turn, "turn", section) {
                    *clicked = Some(Click::Turn(section));
                }
            }
        }
        let grip = Rect::from_min_size(area.rect.max - Vec2::splat(16.0), Vec2::splat(16.0));
        let id = Id::unique(("midway_edit", "size", panel));
        let handle = ui
            .interact(grip, id, Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::ResizeSouthEast);
        let color = if handle.hovered() {
            pal().accent
        } else {
            pal().muted
        };
        for offset in [4.0, 8.0, 12.0] {
            let ends = [grip.max - vec2(offset, 0.0), grip.max - vec2(0.0, offset)];
            ui.painter().line_segment(ends, Stroke::new(1.4_f32, color));
        }

        let Some(from) = ui.input(|input| input.pointer.press_origin()) else {
            return;
        };
        if handle.drag_started() {
            self.mark();
            self.midway_editor.drag = Some(Drag::Size {
                panel,
                zoom: self.session.midway_layout.panels()[panel].zoom,
                width: area.rect.width(),
            });
        } else if let Some(section) = start {
            self.midway_editor.drag = Some(match section {
                Some(section) if !alone => Drag::Section { section, from },
                _ => {
                    self.mark();
                    let grab = from - area.rect.min;
                    Drag::Panel { panel, grab }
                }
            });
        }
    }

    /// Moves what the pointer holds. A loose piece over another panel shows where it would join.
    fn drag_pieces(&mut self, ui: &mut Ui, areas: &[PanelArea], stage: Stage) {
        let Some(drag) = self.midway_editor.drag else {
            return;
        };
        let (down, pointer, moved) = ui.input(|input| {
            (
                input.pointer.primary_down(),
                input.pointer.latest_pos(),
                input.pointer.delta() != Vec2::ZERO,
            )
        });
        if !down || moved {
            ui.ctx().request_repaint();
        }
        let area = |panel: usize| areas.iter().find(|area| area.panel == panel);
        let Some(at) = pointer else {
            self.midway_editor.drag = None;
            return self.settle(stage);
        };
        match drag {
            Drag::Section { section, from } => {
                if down && at.distance(from) >= DRAG_START {
                    self.mark();
                    let corner = at - GRIP;
                    let layout = &mut self.session.midway_layout;
                    let panel = layout.take_out(section, (corner.x, corner.y));
                    self.midway_editor.drag = Some(Drag::Panel { panel, grab: GRIP });
                    return;
                }
            }
            Drag::Size { panel, zoom, width } => {
                if let Some(area) = area(panel) {
                    let size = at - area.rect.min;
                    if panel == 0 {
                        let size = size.clamp(MAIN_SIZE.0, MAIN_SIZE.1).round();
                        let geometry = &mut self.session.overlay_geometry;
                        (geometry.width, geometry.height) = (size.x, size.y);
                    } else {
                        let zoom = zoom * size.x / width.max(1.0);
                        self.session.midway_layout.set_zoom(panel, zoom);
                    }
                }
            }
            Drag::Panel { panel, grab } => {
                let others = || areas.iter().filter(|area| area.panel != panel);
                let dock = others()
                    .rev()
                    .filter(|_| panel > 0)
                    .find_map(|area| dock_at(at, area.panel, area.rect, &area.columns));
                let size = area(panel).map_or(Vec2::ZERO, |area| area.rect.size());
                let mut corner = at - grab;
                match dock {
                    Some((_, mark)) => {
                        ui.painter().rect_filled(mark, 1.0, pal().accent);
                    }
                    None => {
                        let rects: Vec<Rect> = others().map(|area| area.rect).collect();
                        let held = Rect::from_min_size(corner, size);
                        let (to, x, y) = snapped(held, stage.size, &rects);
                        corner = to;
                        let line = Stroke::new(1.0_f32, P_GEM);
                        let painter = ui.painter();
                        if let Some(x) = x {
                            painter.vline(x, 0.0..=stage.size.y, line);
                        }
                        if let Some(y) = y {
                            painter.hline(0.0..=stage.size.x, y, line);
                        }
                    }
                }
                self.place(panel, corner, stage);
                if !down && let Some((dock, _)) = dock {
                    self.session.midway_layout.join(panel, dock);
                    self.midway_editor.sizes.clear();
                }
            }
        }
        if !down {
            self.midway_editor.drag = None;
            self.settle(stage);
        }
    }

    fn place(&mut self, panel: usize, corner: Pos2, stage: Stage) {
        let corner = corner.round();
        if panel == 0 {
            let at = stage.origin + corner.to_vec2();
            let geometry = &mut self.session.overlay_geometry;
            (geometry.x, geometry.y) = (at.x, at.y);
        } else {
            let layout = &mut self.session.midway_layout;
            layout.move_panel(panel, (corner.x, corner.y));
        }
    }

    /// Leaves every piece on the screen and out of what the app reads, and saves.
    fn settle(&mut self, stage: Stage) {
        let zones = stage.zones().map(|zone| zone.0);
        for panel in 0..self.session.midway_layout.panels().len() {
            let size = self.midway_editor.piece_size(panel);
            let geometry = self.session.overlay_geometry;
            let corner = if panel == 0 {
                pos2(geometry.x, geometry.y) - stage.origin.to_vec2()
            } else {
                let pos = self.session.midway_layout.panels()[panel].pos;
                pos2(pos.0, pos.1)
            };
            let size = if panel == 0 {
                vec2(geometry.width, geometry.height)
            } else {
                size
            };
            self.place(panel, clear_of(corner, size, stage.size, &zones), stage);
        }
        self.session.save_midway_layout();
    }

    /// Remembers the arrangement before a change.
    fn mark(&mut self) {
        let now = (
            self.session.midway_layout.clone(),
            self.session.overlay_geometry,
        );
        let undo = &mut self.midway_editor.undo;
        undo.push(now);
        if undo.len() > MAX_UNDO {
            undo.remove(0);
        }
    }

    fn apply_click(&mut self, click: Click, areas: &[PanelArea], stage: Stage) {
        self.midway_editor.drag = None;
        match click {
            Click::Done => {
                self.overlay_editing = false;
                return self.session.save_midway_layout();
            }
            Click::Undo => {
                if let Some((layout, geometry)) = self.midway_editor.undo.pop() {
                    self.session.midway_layout = layout;
                    self.session.overlay_geometry = geometry;
                }
                self.midway_editor.sizes.clear();
                return self.session.save_midway_layout();
            }
            _ => self.mark(),
        }
        let layout = &mut self.session.midway_layout;
        match click {
            Click::Turn(section) => layout.turn(section),
            Click::Eye(section) => layout.toggle(section),
            Click::Frame(panel) => layout.set_frame(panel, layout.panels()[panel].frame.next()),
            Click::Frames(frame) => layout.set_all_frames(frame),
            Click::JoinAll => layout.join_all(),
            Click::Reset => *layout = MidwayLayout::default(),
            Click::SplitAll => layout.split_all(|section| split_place(section, stage.size)),
            Click::Join(section) => {
                let row = layout.panels()[0].columns.first().map_or(0, Vec::len);
                let end = Dock::Within {
                    panel: 0,
                    column: 0,
                    row,
                };
                layout.join(layout.place(section).panel, end);
            }
            Click::TakeOut(section) => {
                let panel = layout.place(section).panel;
                let sections = areas.iter().flat_map(|area| &area.columns);
                let size = sections
                    .flat_map(|column| &column.sections)
                    .find(|(one, ..)| *one == section)
                    .map_or(Vec2::ZERO, |(.., rect)| rect.size() + Vec2::splat(40.0));
                let from = areas.iter().find(|area| area.panel == panel);
                let from = from.map_or(Pos2::ZERO, |area| area.rect.right_top());
                let mut taken: Vec<Rect> = areas.iter().map(|area| area.rect).collect();
                taken.extend(stage.zones().map(|zone| zone.0));
                let at = free_place(from + vec2(24.0, 0.0), size, stage.size, &taken);
                layout.take_out(section, (at.x, at.y));
            }
            Click::Undo | Click::Done => {}
        }
        self.midway_editor.sizes.clear();
        self.settle(stage);
    }

    fn editor_toolbar(&self, ui: &mut Ui, stage: Stage, clicked: &mut Option<Click>) {
        let lang = self.session.ui_language;
        let common = self.session.midway_layout.common_frame();
        let bottom = pos2(stage.size.x * 0.5, stage.size.y - 28.0);
        egui::Area::new(Id::unique("midway_editor_bar"))
            .order(egui::Order::Foreground)
            .fixed_pos(bottom)
            .pivot(Align2::CENTER_BOTTOM)
            .show(ui.ctx(), |ui| {
                let line = Stroke::new(1.0_f32, pal().metal);
                egui::Frame::NONE
                    .fill(pal().void)
                    .stroke(line)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let mut button = |ui: &mut Ui, text: t::Phrase, on, able, click| {
                                let text = RichText::new(text.get(lang)).size(12.0);
                                if stone_button(ui, text, on, able, vec2(0.0, 24.0)).clicked() {
                                    *clicked = Some(click);
                                }
                            };
                            let undo = !self.midway_editor.undo.is_empty();
                            button(ui, t::EDIT_UNDO, false, undo, Click::Undo);
                            button(ui, t::EDIT_JOIN_ALL, false, true, Click::JoinAll);
                            button(ui, t::EDIT_SPLIT_ALL, false, true, Click::SplitAll);
                            button(ui, t::EDIT_RESET, false, true, Click::Reset);
                            ui.add_space(10.0);
                            let label = RichText::new(t::EDIT_FRAMES.get(lang)).size(12.0);
                            ui.label(label.color(pal().text));
                            for frame in MidwayFrame::ALL {
                                let on = common == Some(frame);
                                button(ui, frame_name(frame), on, true, Click::Frames(frame));
                            }
                            ui.add_space(10.0);
                            button(ui, t::EDIT_READY, true, true, Click::Done);
                        });
                    });
            });
    }
}

/// Title at the left of `strip`, cut short when needed, and the place for buttons at its right.
fn control_bar(ui: &mut Ui, strip: Rect, title: &str, color: Color32) -> Ui {
    let painter = ui.painter();
    painter.rect_filled(strip, 2.0, super::surfaces::translucent(pal().void, 200));
    let font = FontId::proportional(10.0);
    let clip = strip.with_max_x(strip.right() - 64.0);
    painter.with_clip_rect(clip.intersect(ui.clip_rect())).text(
        strip.left_center() + vec2(4.0, 0.0),
        Align2::LEFT_CENTER,
        title,
        font,
        color,
    );
    let builder = UiBuilder::new()
        .max_rect(strip)
        .layout(Layout::right_to_left(Align::Center));
    let mut bar = ui.new_child(builder);
    bar.spacing_mut().item_spacing.x = 1.0;
    bar
}

/// Whether a button of `section` was clicked. It also answers to a stable id.
fn tagged(ui: &Ui, button: &egui::Response, what: &str, section: MidwaySection) -> bool {
    let id = control_id(what, section);
    ui.interact(button.rect, id, Sense::hover());
    button.clicked()
}

/// Changes the frame of `panel` to the next kind.
fn frame_button(
    ui: &mut Ui,
    layout: &MidwayLayout,
    panel: usize,
    lang: UiLanguage,
    clicked: &mut Option<Click>,
) {
    let name = frame_name(layout.panels()[panel].frame).get(lang);
    let hover = t::EDIT_FRAME.fill(lang, &[&name]);
    let size = vec2(20.0, 17.0);
    let button = overlay_icon_button(ui, size, P_CYAN, false, &hover, paint_frame_icon);
    let id = Id::unique(("midway_edit", "frame", panel));
    ui.interact(button.rect, id, Sense::hover());
    if button.clicked() {
        *clicked = Some(Click::Frame(panel));
    }
}
