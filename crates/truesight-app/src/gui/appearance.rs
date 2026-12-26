//! Settings section for the visual theme, and the click light of the rendered themes.

use super::TrueSightGuiApp;
use super::skin::{self, pal, palette_of};
use crate::session::{AppSession, OverlayTheme, UiTheme};
use eframe::egui::{
    self, Align, Color32, CornerRadius, Id, Layout, Mesh, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, TextureId, pos2, vec2,
};

/// Seconds a click light stays on screen.
const PULSE_SECS: f64 = 0.55;
const PULSE_KEY: &str = "truesight_click_light";

impl TrueSightGuiApp {
    /// Theme cards plus the ambient effects switch. Applies and persists the choice immediately.
    pub(super) fn render_appearance_section(&mut self, ui: &mut egui::Ui) {
        let tr = super::i18n::strings(self.session.ui_language);
        ui.horizontal(|ui| {
            section_label(ui, tr.appearance_section);
            let name = theme_name(self.session.ui_theme, tr);
            ui.label(RichText::new(name).size(9.5).strong().color(pal().accent));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.render_effects_toggle(ui, tr);
            });
        });
        let mut picked = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let count = UiTheme::ALL.len() as f32;
            let width = ((ui.available_width() - 4.0 * (count - 1.0)) / count).floor();
            for theme in UiTheme::ALL {
                let selected = theme == self.session.ui_theme;
                if theme_card(ui, theme, theme_name(theme, tr), selected, width).clicked() {
                    picked = Some(theme);
                }
            }
        });
        if let Some(theme) = picked
            && theme != self.session.ui_theme
        {
            self.session.set_ui_theme(theme);
            self.overlay_rasterizer.invalidate();
            ui.ctx().request_repaint();
        }
    }

    fn render_effects_toggle(&mut self, ui: &mut egui::Ui, tr: &super::i18n::UiStrings) {
        let mut effects = self.session.ambient_effects;
        let has_effects = self.session.ui_theme.is_rendered();
        if ui
            .add_enabled(
                has_effects,
                egui::Checkbox::new(
                    &mut effects,
                    RichText::new(tr.ambient_effects_label)
                        .size(9.5)
                        .color(pal().text),
                ),
            )
            .on_hover_text(tr.ambient_effects_hover)
            .changed()
        {
            self.session.set_ambient_effects(effects);
        }
    }

    /// Theme of the compact overlay: the app's, or always sober.
    pub(super) fn render_overlay_theme_row(&mut self, ui: &mut egui::Ui) {
        let tr = super::i18n::strings(self.session.ui_language);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr.overlay_theme_label)
                    .size(9.5)
                    .strong()
                    .color(pal().muted),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (value, label) in [
                    (OverlayTheme::Sober, tr.theme_sober),
                    (OverlayTheme::SameAsApp, tr.overlay_theme_same),
                ] {
                    let on = self.session.overlay_theme == value;
                    let button =
                        egui::Button::new(RichText::new(label).size(9.5).strong().color(if on {
                            pal().void
                        } else {
                            pal().muted
                        }))
                        .fill(if on { pal().accent } else { pal().plate })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if on { pal().accent } else { pal().line },
                        ));
                    if ui.add(button).clicked() && !on {
                        self.session.set_overlay_theme(value);
                        self.overlay_rasterizer.invalidate();
                        ui.ctx().request_repaint();
                    }
                }
            });
        });
    }
}

pub(super) fn section_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(9.5).strong().color(pal().muted));
}

/// Item names stay in English, as Dota 2 players know them.
fn theme_name(theme: UiTheme, tr: &super::i18n::UiStrings) -> &'static str {
    match theme {
        UiTheme::Gem => "Gem of True Sight",
        UiTheme::Bloodstone => "Bloodstone",
        UiTheme::Octarine => "Octarine Core",
        UiTheme::Aghanim => "Aghanim's Scepter",
        UiTheme::Ethereal => "Ethereal Blade",
        UiTheme::Aether => "Aether Lens",
        UiTheme::Sober => tr.theme_sober,
    }
}

/// Stable id of a theme card in the picker.
pub(super) fn theme_card_id(theme: UiTheme) -> Id {
    Id::unique(("truesight_theme_card", theme))
}

fn theme_card(
    ui: &mut egui::Ui,
    theme: UiTheme,
    name: &str,
    selected: bool,
    width: f32,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
    let resp = ui.interact(rect, theme_card_id(theme), Sense::click());
    let colours = palette_of(theme);
    let radius = CornerRadius::same(3);
    let painter = ui.painter();
    painter.rect_filled(rect, radius, colours.panel);
    let mark = Rect::from_center_size(rect.center(), vec2(27.5, 22.0));
    let cell = UiTheme::ALL.iter().position(|t| *t == theme);
    let thumbnails = skin::thumbnails(ui.ctx()).filter(|_| theme.is_rendered());
    if let (Some(texture), Some(cell)) = (thumbnails, cell) {
        let cells = UiTheme::ALL.iter().filter(|t| t.is_rendered()).count() as f32;
        let uv = Rect::from_min_max(
            pos2(cell as f32 / cells, 0.0),
            pos2((cell as f32 + 1.0) / cells, 1.0),
        );
        painter.image(texture.id(), mark, uv, Color32::WHITE);
    } else {
        for (y, w, colour) in [
            (4.0, 22.0, colours.accent),
            (10.0, 16.0, colours.accent_deep),
            (16.0, 19.0, colours.line),
        ] {
            let bar = Rect::from_min_size(mark.min + vec2(3.0, y), vec2(w, 3.0));
            painter.rect_filled(bar, CornerRadius::same(1), colour);
        }
    }
    let border = if selected {
        Stroke::new(2.0_f32, pal().accent)
    } else if resp.hovered() {
        Stroke::new(1.0_f32, pal().accent)
    } else {
        Stroke::new(1.0_f32, pal().line)
    };
    painter.rect_stroke(rect, radius, border, StrokeKind::Inside);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, name));
    resp.on_hover_text(name)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Paints the theme's jewel centred in `rect`. Does nothing when the theme has none.
pub(super) fn paint_jewel(ui: &egui::Ui, rect: Rect) {
    let Some(skin) = skin::skin(ui.ctx()) else {
        return;
    };
    let size = skin.jewel.size_vec2();
    let scale = (rect.width() / size.x).min(rect.height() / size.y);
    ui.painter().image(
        skin.jewel.id(),
        Rect::from_center_size(rect.center(), size * scale),
        super::theme::uv_full(),
        Color32::WHITE,
    );
}

/// Whether click lights may run: enabled, on a rendered theme, and no match being played.
pub(super) fn effects_active(session: &AppSession) -> bool {
    session.ambient_effects && session.ui_theme.is_rendered() && !session.is_match_running()
}

/// Paints a short light where the user clicked. Requests frames only while a light is visible.
pub(super) fn paint_click_light(ctx: &egui::Context, session: &AppSession) {
    let id = Id::unique(PULSE_KEY);
    if !effects_active(session) {
        ctx.data_mut(|d| d.remove::<(Pos2, f64)>(id));
        return;
    }
    let (now, pressed) = ctx.input(|i| {
        let pos = i
            .pointer
            .primary_pressed()
            .then(|| i.pointer.interact_pos());
        (i.time, pos.flatten())
    });
    if let Some(pos) = pressed {
        ctx.data_mut(|d| d.insert_temp(id, (pos, now)));
    }
    let Some((pos, start)) = ctx.data(|d| d.get_temp::<(Pos2, f64)>(id)) else {
        return;
    };
    let t = ((now - start) / PULSE_SECS) as f32;
    if t >= 1.0 {
        ctx.data_mut(|d| d.remove::<(Pos2, f64)>(id));
        return;
    }
    if let Some(glow) = super::surfaces::gem_glow_texture_id(ctx) {
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, id));
        painter.add(light_mesh(glow, pos, t));
    }
    ctx.request_repaint();
}

/// The glow texture holds one quarter of the light, brightest at its first texel, so it is mirrored
/// into the four quadrants around `pos`.
pub(super) fn light_mesh(glow: TextureId, pos: Pos2, t: f32) -> Mesh {
    let ease = 1.0 - (1.0 - t).powi(3);
    let fade = (1.0 - t).powi(2);
    let level = |v: u8| (f32::from(v) * 1.15 * fade).round() as u8;
    let tint = pal().accent_deep;
    let colour = Color32::from_rgb_additive(level(tint.r()), level(tint.g()), level(tint.b()));
    let radius = 24.0 + 86.0 * ease;
    let mut mesh = Mesh::with_texture(glow);
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let corner = pos + vec2(sx, sy) * radius;
        let edge = |a: f32, b: f32| if a < b { (1.0, 0.0) } else { (0.0, 1.0) };
        let ((u0, u1), (v0, v1)) = (edge(corner.x, pos.x), edge(corner.y, pos.y));
        mesh.add_rect_with_uv(
            Rect::from_two_pos(pos, corner),
            Rect::from_min_max(pos2(u0, v0), pos2(u1, v1)),
            colour,
        );
    }
    mesh
}
