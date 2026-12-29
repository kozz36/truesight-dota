//! Overlay body for the Midway of Madness event: the four-player team, who fits next, and what
//! winning players of the chosen hero buy and level.

use super::TrueSightGuiApp;
use super::i18n as t;
use super::midway_edit;
use super::skin::pal;
use super::surfaces::{OVERLAY_DIRE_TEXT, overlay_scrim_label, overlay_text_scrim, translucent};
use super::theme::*;
use crate::session::{MidwaySection, MidwayState, UiLanguage};
use eframe::egui::{
    self, Align, Color32, Id, Layout, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind,
    TextureHandle, Ui, pos2, vec2,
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
    /// Show or hide a section.
    Toggle(MidwaySection),
    /// Move a section one place up (`true`) or down.
    Shift(MidwaySection, bool),
}

/// Stable id of a recommended item.
pub(super) fn item_id(item: ItemId) -> Id {
    Id::unique(("midway_item", item.0))
}

/// Stable id of a path of the shop, from the left.
pub(super) fn shop_id(path: usize) -> Id {
    Id::unique(("midway_shop", path))
}

/// Stable id of an item of the purchase section: the next one first.
pub(super) fn purchase_id(place: usize) -> Id {
    Id::unique(("midway_purchase", place))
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

/// Skill icons from the first to max to the last on one line; the name is in the tooltip. `levels`
/// are the user's, with the position of the one to level next.
fn midway_skills(
    ui: &mut Ui,
    build: &MidwayBuild,
    levels: Option<(Vec<u8>, Option<usize>)>,
    textures: &GuiTextureCache,
    lang: UiLanguage,
) {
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
            let level = levels.as_ref().map(|(levels, _)| levels[index]);
            let next = levels.as_ref().and_then(|(_, next)| *next);
            let is_next = next == Some(index);
            let color = if is_next { pal().accent } else { pal().line };
            let icon = paint_item_icon_named(ui, texture, Some(name), size, color, false);
            if is_next {
                mark_next(ui, icon.rect);
            } else if level.is_some() && next.is_none_or(|next| index < next) {
                paint_check(ui, icon.rect);
            }
            ui.interact(icon.rect, skill_id(id), Sense::hover())
                .on_hover_ui(|ui| {
                    ui.label(name);
                    ui.weak(format!("{title} {}", index + 1));
                    if let Some(level) = level {
                        ui.weak(t::MIDWAY_SKILL_LEVEL.fill(lang, &[&level]));
                    }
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
        let layout = self.session.midway_layout;
        if self.overlay_editing {
            return midway_edit::render(ui, layout, self.session.ui_language);
        }
        let mut action = None;
        let shown = layout.sections().iter().filter(|(_, shown)| *shown);
        let mut column: Vec<MidwaySection> = shown.map(|(section, _)| *section).collect();
        // The team spans the whole width while it is at the top.
        if column.first() == Some(&MidwaySection::Team) {
            column.remove(0);
            self.midway_team_row(ui, midway, textures, &mut action);
            ui.add_space(3.0);
        }
        // Suggestions are a column of their own, on the side of the items they were moved to.
        let suggests =
            column.contains(&MidwaySection::NextHeroes) && midway.team().len() < MIDWAY_TEAM_SIZE;
        let leads =
            layout.position(MidwaySection::NextHeroes) < layout.position(MidwaySection::Items);
        column.retain(|section| *section != MidwaySection::NextHeroes);
        let size = ui.available_size();
        let list_w = match (suggests, column.is_empty()) {
            (false, _) => 0.0,
            (true, true) => size.x,
            (true, false) => (size.x * 0.42).clamp(110.0, 190.0),
        };
        let build_w = if column.is_empty() {
            0.0
        } else {
            size.x - if suggests { list_w + 8.0 } else { 0.0 }
        };
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for is_list in [leads, !leads] {
                let width = if is_list { list_w } else { build_w };
                if width <= 0.0 {
                    continue;
                }
                let layout = Layout::top_down(Align::Min);
                ui.allocate_ui_with_layout(vec2(width, size.y), layout, |ui| {
                    if is_list {
                        self.midway_next_heroes(ui, midway, textures, &mut action);
                        return;
                    }
                    ScrollArea::vertical()
                        .id_salt("midway_build")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            for section in &column {
                                self.midway_section(ui, *section, midway, textures, &mut action);
                            }
                        });
                });
            }
        });
        action
    }

    fn midway_section(
        &self,
        ui: &mut Ui,
        section: MidwaySection,
        midway: &MidwayState,
        textures: &GuiTextureCache,
        action: &mut Option<MidwayAction>,
    ) {
        let lang = self.session.ui_language;
        let build = midway
            .focused()
            .and_then(|hero| Some((hero, data::build(hero)?)));
        // During the run every row counts: the portrait already marks whose build this is.
        let compact = midway.team().len() == MIDWAY_TEAM_SIZE;
        match (section, build) {
            (MidwaySection::Team, _) => self.midway_team_row(ui, midway, textures, action),
            (MidwaySection::Shop, _) => self.midway_shop(ui, midway, textures),
            (MidwaySection::Purchases, _) => self.midway_purchases(ui, textures),
            (MidwaySection::Items, Some((hero, build))) => {
                if !compact {
                    overlay_scrim_label(ui, self.hero_name(hero), 10.5, true, pal().accent);
                }
                self.midway_items(ui, hero, &build, textures, compact);
                if !compact {
                    let sample = t::MIDWAY_SAMPLE.fill(lang, &[&build.winners]);
                    overlay_scrim_label(ui, sample, 9.0, false, pal().muted);
                }
            }
            (MidwaySection::Items, None) => {
                let hint = t::MIDWAY_PICK_FIRST.get(lang);
                overlay_scrim_label(ui, hint, 10.0, false, pal().text);
            }
            (MidwaySection::Skills, Some((_, build))) => {
                let levels = self.session.midway_skill_levels(build.skills);
                midway_skills(ui, &build, levels, textures, lang);
            }
            (MidwaySection::Skills, None) | (MidwaySection::NextHeroes, _) => {}
        }
    }

    pub(super) fn apply_midway_action(&mut self, action: MidwayAction) {
        let mut layout = self.session.midway_layout;
        match action {
            MidwayAction::Toggle(section) => layout.toggle(section),
            MidwayAction::Shift(section, up) => layout.shift(section, up),
            _ => {}
        }
        self.session.set_midway_layout(layout);
        let Some(midway) = &mut self.session.midway else {
            return;
        };
        match action {
            MidwayAction::Add(hero) => midway.add(hero),
            MidwayAction::Focus(hero) => midway.focus(hero),
            MidwayAction::Remove(hero) => midway.remove(hero),
            MidwayAction::Toggle(_) | MidwayAction::Shift(..) => {}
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

    /// Icon and name of an item of the event or the regular shop.
    fn midway_item<'a>(
        &'a self,
        item: ItemId,
        textures: &'a GuiTextureCache,
    ) -> (&'a str, Option<&'a TextureHandle>) {
        let name = data::event_item_name(item)
            .or_else(|| {
                let entry = self.session.item_repo.item_catalog(item)?;
                Some(entry.display_name.as_str())
            })
            .unwrap_or("?");
        let texture = textures.items.get(&item);
        (name, texture.or_else(|| textures.event_items.get(&item)))
    }

    /// The three paths of the open shop, with the winners' favorite highlighted.
    fn midway_shop(&self, ui: &mut Ui, midway: &MidwayState, textures: &GuiTextureCache) {
        let (Some(offers), Some(hero)) = (self.session.midway_shop_offers(), midway.player())
        else {
            return;
        };
        let lang = self.session.ui_language;
        let winners = data::build(hero).map_or(0, |build| build.winners);
        let title = t::MIDWAY_SHOP.get(lang);
        // The title shares the row of the icons when there is room, so nothing below moves out.
        let beside = ui.available_width() >= 250.0;
        if !beside {
            overlay_scrim_label(ui, title, 9.0, true, pal().text);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if beside {
                overlay_scrim_label(ui, title, 9.0, true, pal().text);
            }
            for (path, offer) in offers.into_iter().enumerate() {
                let color = if offer.best { pal().accent } else { pal().line };
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let size = vec2(44.0, 32.0);
                    let (name, texture) = offer
                        .item
                        .map_or(("?", None), |item| self.midway_item(item, textures));
                    let icon = paint_item_icon_named(ui, texture, Some(name), size, color, false);
                    if offer.best {
                        mark_next(ui, icon.rect);
                    } else if offer.owned {
                        paint_check(ui, icon.rect);
                    }
                    let (hover, share) = match offer.item {
                        Some(_) => {
                            let values: [&dyn std::fmt::Display; 3] =
                                [&name, &offer.share, &winners];
                            let hover = t::MIDWAY_SHOP_HOVER.fill(lang, &values);
                            let owned = format!("\n{}", t::MIDWAY_ITEM_OWNED.get(lang));
                            let hover = hover + if offer.owned { &owned } else { "" };
                            (hover, format!("{}%", offer.share))
                        }
                        None => (t::MIDWAY_SHOP_UNKNOWN.get(lang).to_owned(), "?".to_owned()),
                    };
                    ui.interact(icon.rect, shop_id(path), Sense::hover())
                        .on_hover_text(hover);
                    let color = if offer.best { pal().accent } else { pal().text };
                    overlay_scrim_label(ui, share, 9.5, offer.best, color);
                });
            }
        });
    }

    /// The next item with its parts and missing gold, and the ones after it. Nothing to say, no row.
    fn midway_purchases(&self, ui: &mut Ui, textures: &GuiTextureCache) {
        let steps = self.session.midway_purchases();
        let Some((next, later)) = steps.split_first() else {
            return;
        };
        let lang = self.session.ui_language;
        let ready = (self.session.midway_gold()).is_some_and(|gold| gold >= next.left);
        let (name, texture) = self.midway_item(next.item, textures);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let title = t::MIDWAY_BUY.get(lang);
            overlay_scrim_label(ui, title, 9.0, true, pal().text);
            let (text, color) = if ready {
                (t::MIDWAY_BUY_READY.fill(lang, &[&next.left]), P_GEM)
            } else {
                (t::MIDWAY_BUY_LEFT.fill(lang, &[&next.left]), pal().accent)
            };
            overlay_scrim_label(ui, text, 9.0, ready, color);
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let size = vec2(38.0, 28.0);
            let icon = paint_item_icon_named(ui, texture, Some(name), size, pal().accent, false);
            mark_next(ui, icon.rect);
            ui.interact(icon.rect, purchase_id(0), Sense::hover())
                .on_hover_text(t::MIDWAY_BUY_HOVER.fill(lang, &[&name]));
            let size = vec2(24.0, 17.0);
            for (part, owned) in &next.parts {
                let (name, texture) = self.midway_item(*part, textures);
                let icon = paint_item_icon_named(ui, texture, Some(name), size, pal().line, *owned);
                let hover = if *owned {
                    paint_check(ui, icon.rect);
                    format!("{name}\n{}", t::MIDWAY_ITEM_OWNED.get(lang))
                } else {
                    t::MIDWAY_PART_MISSING.fill(lang, &[&name])
                };
                icon.on_hover_text(hover);
            }
            for (place, step) in later.iter().enumerate() {
                // A narrow overlay shows fewer of them instead of cutting one.
                if ui.available_width() < 46.0 {
                    break;
                }
                overlay_scrim_label(ui, ">", 9.0, true, pal().text);
                let (name, texture) = self.midway_item(step.item, textures);
                let size = vec2(30.0, 22.0);
                let icon = paint_item_icon_named(ui, texture, Some(name), size, pal().line, false);
                let left = t::MIDWAY_BUY_LEFT.fill(lang, &[&step.left]);
                ui.interact(icon.rect, purchase_id(place + 1), Sense::hover())
                    .on_hover_text(format!("{name}: {left}"));
            }
        });
    }

    fn midway_items(
        &self,
        ui: &mut Ui,
        hero: HeroId,
        build: &MidwayBuild,
        textures: &GuiTextureCache,
        compact: bool,
    ) {
        const GAP: f32 = 4.0;
        let lang = self.session.ui_language;
        let ids: Vec<ItemId> = build.items.iter().map(|(id, _)| ItemId(*id)).collect();
        let (owned, next) = self.session.midway_progress(hero, &ids);
        ui.spacing_mut().item_spacing.x = GAP;
        let one_row = compact && ui.available_width() >= 8.0 * 26.0 + 7.0 * GAP;
        let per_row = if one_row { 8 } else { 4 };
        for start in (0..ids.len()).step_by(per_row) {
            ui.horizontal(|ui| {
                let gaps = GAP * (per_row - 1) as f32;
                let width = ((ui.available_width() - gaps) / per_row as f32).clamp(24.0, 40.0);
                for at in start..(start + per_row).min(ids.len()) {
                    let share = build.items[at].1;
                    let (name, texture) = self.midway_item(ids[at], textures);
                    let is_next = next == Some(at);
                    let color = if is_next { pal().accent } else { pal().line };
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let size = vec2(width, (width * 32.0 / 44.0).round());
                        let icon =
                            paint_item_icon_named(ui, texture, Some(name), size, color, owned[at]);
                        let mut hover = t::MIDWAY_ITEM_HOVER.fill(lang, &[&name, &share]);
                        if owned[at] {
                            paint_check(ui, icon.rect);
                            hover = format!("{hover}\n{}", t::MIDWAY_ITEM_OWNED.get(lang));
                        } else if is_next {
                            mark_next(ui, icon.rect);
                            hover = format!("{hover}\n{}", t::MIDWAY_ITEM_NEXT.get(lang));
                        }
                        if compact {
                            let sample = t::MIDWAY_SAMPLE.fill(lang, &[&build.winners]);
                            hover = format!("{hover}\n{sample}");
                        }
                        ui.interact(icon.rect, item_id(ids[at]), Sense::hover())
                            .on_hover_text(hover);
                        overlay_scrim_label(ui, format!("{share}%"), 8.5, is_next, {
                            if is_next { pal().accent } else { pal().text }
                        });
                    });
                }
            });
        }
    }
}

/// Highlight of the item or skill to get next.
fn mark_next(ui: &Ui, icon: Rect) {
    let stroke = Stroke::new(1.5_f32, pal().accent);
    ui.painter()
        .rect_stroke(icon, 0.0, stroke, StrokeKind::Inside);
}

/// Check mark on the corner of an owned item.
fn paint_check(ui: &Ui, icon: Rect) {
    let badge = Rect::from_min_max(icon.max - vec2(12.0, 11.0), icon.max);
    ui.painter()
        .rect_filled(badge, 2.0, translucent(pal().void, 210));
    let (c, stroke) = (badge.center(), Stroke::new(1.6_f32, P_GEM));
    let points = [vec2(-3.2, 0.2), vec2(-0.8, 2.6), vec2(3.4, -2.6)].map(|at| c + at);
    ui.painter().line(points.to_vec(), stroke);
}
