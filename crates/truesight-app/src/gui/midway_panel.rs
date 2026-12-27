//! Overlay body for the Midway of Madness event: the four-player team, who fits next, and what
//! winning players of the chosen hero buy and level.

use super::TrueSightGuiApp;
use super::i18n as t;
use super::skin::pal;
use super::surfaces::{OVERLAY_DIRE_TEXT, overlay_scrim_label, overlay_text_scrim, translucent};
use super::theme::*;
use crate::session::{MidwayState, UiLanguage};
use eframe::egui::{
    self, Align, Color32, Id, Layout, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui,
    pos2, vec2,
};
use truesight_adapters::midway::{self as data, MidwayBuild};
use truesight_core::domain::{HeroId, ItemId};
use truesight_core::midway::MIDWAY_TEAM_SIZE;
use truesight_core::ports::ItemMetaRepository;

/// What the user clicked in the panel.
pub(super) enum MidwayAction {
    Add(HeroId),
    Focus(HeroId),
    Remove(HeroId),
}

/// Stable id of a hero portrait of the team.
pub(super) fn slot_id(hero: HeroId) -> Id {
    Id::unique(("midway_slot", hero.0))
}

/// Stable id of the cross that takes a hero out of the team.
pub(super) fn remove_id(hero: HeroId) -> Id {
    Id::unique(("midway_remove", hero.0))
}

fn rate_color(rate: f32, average: f32) -> Color32 {
    if rate >= average {
        P_GEM
    } else {
        OVERLAY_DIRE_TEXT
    }
}

/// Header value of the overlay: `(win rate %, color, explanation)`.
pub(super) fn header_rate(midway: &MidwayState, lang: UiLanguage) -> (f32, Color32, String) {
    let (rate, average) = (midway.win_rate(), midway.average());
    let hover = t::MIDWAY_RATE_HOVER.fill(lang, &[&format!("{:.1}", average * 100.0)]);
    (rate * 100.0, rate_color(rate, average), hover)
}

/// Stable id of the icon of a recommended skill.
pub(super) fn skill_id(skill: u16) -> Id {
    Id::unique(("midway_skill", skill))
}

/// Skill icons from the first to max to the last on one line; the name is in the tooltip.
fn midway_skills(ui: &mut Ui, build: &MidwayBuild, textures: &GuiTextureCache, lang: UiLanguage) {
    const SIDE: f32 = 25.0;
    let title = t::MIDWAY_MAX_FIRST.get(lang);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        // A narrow overlay keeps the icons and moves the title to their tooltip.
        if ui.available_width() >= 200.0 {
            overlay_scrim_label(ui, title, 9.0, true, pal().text);
        }
        for (index, &(id, name)) in build.skills.iter().enumerate() {
            if index > 0 {
                overlay_scrim_label(ui, ">", 9.0, true, pal().text);
            }
            let texture = textures.event_skills.get(&id);
            let size = vec2(SIDE, SIDE);
            let icon = paint_item_icon_named(ui, texture, Some(name), size, pal().line, false);
            ui.interact(icon.rect, skill_id(id), Sense::hover())
                .on_hover_ui(|ui| {
                    ui.label(name);
                    ui.weak(format!("{title} {}", index + 1));
                });
        }
    });
}

impl TrueSightGuiApp {
    /// Settings switch between the 5v5 draft and the event.
    pub(super) fn render_midway_toggle(&mut self, ui: &mut Ui) {
        let lang = self.session.ui_language;
        let mut on = self.session.midway.is_some();
        let label = RichText::new(t::MIDWAY_VIEW.get(lang)).size(10.5);
        if ui
            .checkbox(&mut on, label.color(pal().text))
            .on_hover_text(t::MIDWAY_VIEW_HOVER.get(lang))
            .changed()
        {
            self.session.set_midway_view(on);
            ui.ctx().request_repaint();
        }
    }

    /// Fills the overlay below its header and returns what was clicked.
    pub(super) fn render_midway_panel(
        &self,
        ui: &mut Ui,
        midway: &MidwayState,
        textures: &GuiTextureCache,
    ) -> Option<MidwayAction> {
        let mut action = None;
        self.midway_team_row(ui, midway, textures, &mut action);
        ui.add_space(3.0);
        let size = ui.available_size();
        let list_w = if midway.team().len() < MIDWAY_TEAM_SIZE {
            (size.x * 0.42).clamp(110.0, 190.0)
        } else {
            0.0
        };
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if list_w > 0.0 {
                ui.allocate_ui_with_layout(
                    vec2(list_w, size.y),
                    Layout::top_down(Align::Min),
                    |ui| self.midway_next_heroes(ui, midway, textures, &mut action),
                );
            }
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), size.y),
                Layout::top_down(Align::Min),
                |ui| {
                    ScrollArea::vertical()
                        .id_salt("midway_build")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.midway_build(ui, midway, textures));
                },
            );
        });
        action
    }

    pub(super) fn apply_midway_action(&mut self, action: MidwayAction) {
        let Some(midway) = &mut self.session.midway else {
            return;
        };
        match action {
            MidwayAction::Add(hero) => midway.add(hero),
            MidwayAction::Focus(hero) => midway.focus(hero),
            MidwayAction::Remove(hero) => midway.remove(hero),
        }
    }

    fn hero_name(&self, hero: HeroId) -> &str {
        self.session
            .matrix
            .hero(hero)
            .map_or("?", |h| h.display_name.as_str())
    }

    fn midway_team_row(
        &self,
        ui: &mut Ui,
        midway: &MidwayState,
        textures: &GuiTextureCache,
        action: &mut Option<MidwayAction>,
    ) {
        let lang = self.session.ui_language;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let width = ((ui.available_width() - 12.0) / 4.0).clamp(30.0, 58.0);
            let size = vec2(width, (width * 9.0 / 16.0).round());
            for slot in 0..MIDWAY_TEAM_SIZE {
                let Some(&hero) = midway.team().get(slot) else {
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    ui.painter()
                        .rect_filled(rect, 2.0, translucent(pal().plate, 130));
                    let line = Stroke::new(1.0_f32, pal().line);
                    ui.painter()
                        .rect_stroke(rect, 2.0, line, StrokeKind::Inside);
                    continue;
                };
                let name = self.hero_name(hero);
                let border = if midway.focused() == Some(hero) {
                    pal().accent
                } else {
                    pal().line
                };
                let texture = textures.heroes.get(&hero).map(|set| &set.color);
                let rect = paint_portrait_16_9(ui, texture, size, border, 1.5).rect;
                let portrait = ui
                    .interact(rect, slot_id(hero), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(t::MIDWAY_SHOW_BUILD.fill(lang, &[&name]));
                if portrait.clicked() {
                    *action = Some(MidwayAction::Focus(hero));
                }
                let corner = Rect::from_min_max(
                    pos2(rect.max.x - 13.0, rect.min.y),
                    pos2(rect.max.x, rect.min.y + 13.0),
                );
                let cross = ui
                    .interact(corner, remove_id(hero), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(t::MIDWAY_REMOVE.fill(lang, &[&name]));
                ui.painter()
                    .rect_filled(corner, 2.0, translucent(pal().void, 210));
                paint_close_icon(ui.painter(), corner, OVERLAY_DIRE_TEXT);
                if cross.clicked() {
                    *action = Some(MidwayAction::Remove(hero));
                }
            }
        });
    }

    fn midway_next_heroes(
        &self,
        ui: &mut Ui,
        midway: &MidwayState,
        textures: &GuiTextureCache,
        action: &mut Option<MidwayAction>,
    ) {
        ui.spacing_mut().item_spacing.y = 2.0;
        let title = t::MIDWAY_NEXT.get(self.session.ui_language);
        overlay_scrim_label(ui, title, 9.0, true, pal().text);
        ScrollArea::vertical()
            .id_salt("midway_next")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().interact_size.y = 14.6;
                for pick in midway.recommendations() {
                    let texture = textures.heroes.get(&pick.hero_id).map(|set| &set.color);
                    let row = ui.scope(|ui| {
                        overlay_text_scrim(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                paint_portrait_16_9(ui, texture, vec2(26.0, 14.6), pal().line, 1.0);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let rate = format!("{:.1}%", pick.team_win_rate * 100.0);
                                    let color = rate_color(pick.team_win_rate, midway.average());
                                    ui.label(RichText::new(rate).size(9.5).strong().color(color));
                                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                        let name = RichText::new(self.hero_name(pick.hero_id));
                                        let name = name.size(9.5).color(pal().text);
                                        ui.add(egui::Label::new(name).truncate().selectable(false));
                                    });
                                });
                            });
                        });
                    });
                    let id = Id::unique(("midway_next", pick.hero_id.0));
                    let row = ui.interact(row.response.rect, id, Sense::click());
                    if row
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        *action = Some(MidwayAction::Add(pick.hero_id));
                    }
                }
            });
    }

    fn midway_build(&self, ui: &mut Ui, midway: &MidwayState, textures: &GuiTextureCache) {
        let lang = self.session.ui_language;
        ui.spacing_mut().item_spacing.y = 3.0;
        let found = midway
            .focused()
            .and_then(|hero| Some((hero, data::build(hero)?)));
        let Some((hero, build)) = found else {
            let hint = t::MIDWAY_PICK_FIRST.get(lang);
            overlay_scrim_label(ui, hint, 10.0, false, pal().text);
            return;
        };
        overlay_scrim_label(ui, self.hero_name(hero), 10.5, true, pal().accent);
        self.midway_items(ui, &build, textures);
        midway_skills(ui, &build, textures, lang);
        let sample = t::MIDWAY_SAMPLE.fill(lang, &[&build.winners]);
        overlay_scrim_label(ui, sample, 9.0, false, pal().muted);
    }

    fn midway_items(&self, ui: &mut Ui, build: &MidwayBuild, textures: &GuiTextureCache) {
        let lang = self.session.ui_language;
        ui.spacing_mut().item_spacing.x = 4.0;
        for row in build.items.chunks(4) {
            ui.horizontal(|ui| {
                let width = ((ui.available_width() - 12.0) / 4.0).clamp(24.0, 40.0);
                for &(id, share) in row {
                    let item = ItemId(id);
                    let entry = self.session.item_repo.item_catalog(item);
                    let name = data::event_item_name(item)
                        .or_else(|| entry.as_ref().map(|e| e.display_name.as_str()))
                        .unwrap_or("?");
                    let texture = textures
                        .items
                        .get(&item)
                        .or_else(|| textures.event_items.get(&item));
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let size = vec2(width, (width * 32.0 / 44.0).round());
                        paint_item_icon_named(ui, texture, Some(name), size, pal().line, false)
                            .on_hover_text(t::MIDWAY_ITEM_HOVER.fill(lang, &[&name, &share]));
                        overlay_scrim_label(ui, format!("{share}%"), 8.5, false, pal().text);
                    });
                }
            });
        }
    }
}
