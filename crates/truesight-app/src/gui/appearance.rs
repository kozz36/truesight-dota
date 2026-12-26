//! Settings section for the visual theme.

use super::TrueSightGuiApp;
use super::skin::{self, pal, palette_of};
use crate::session::{CLICK_REST_RANGE, OverlayTheme, UiTheme};
use eframe::egui::{
    self, Align, Color32, CornerRadius, Id, Layout, Rect, RichText, Sense, Stroke, StrokeKind,
    pos2, vec2,
};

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
            #[cfg(target_os = "linux")]
            self.overlay_rasterizer.invalidate();
            ui.ctx().request_repaint();
        }
        self.render_click_rest_row(ui, tr);
    }

    /// Least time between two click flares. Disabled while no flare can play.
    fn render_click_rest_row(&mut self, ui: &mut egui::Ui, tr: &super::i18n::UiStrings) {
        let enabled = self.session.ambient_effects && self.session.ui_theme.is_rendered();
        let mut secs = self.session.click_rest_secs;
        ui.add_enabled_ui(enabled, |ui| {
            ui.horizontal(|ui| {
                section_label(ui, tr.click_rest_label);
                let slider = egui::Slider::new(&mut secs, CLICK_REST_RANGE)
                    .step_by(5.0)
                    .show_value(false)
                    .trailing_fill(true);
                let changed = ui.add(slider).on_hover_text(tr.click_rest_hover).changed();
                let value = RichText::new(format!("{secs} s")).size(9.5).strong();
                ui.label(value.color(pal().accent));
                if changed {
                    self.session.set_click_rest_secs(secs);
                }
            });
        });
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
                        #[cfg(target_os = "linux")]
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
