//! Overlay body for the Midway of Madness event: the four-player team, who fits next, and what
//! winning players of the chosen hero buy and level.

use super::TrueSightGuiApp;
use super::i18n::{self as t, Phrase};
use super::skin::pal;
use super::surfaces::{OVERLAY_DIRE_TEXT, overlay_scrim_label, overlay_text_scrim, translucent};
use super::theme::*;
use crate::session::{
    ItemsView, MidwaySection, MidwayState, PurchasesView, RecipesView, UiLanguage,
};
use eframe::egui::{
    self, Align, Align2, Color32, Id, Layout, Rect, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, TextureHandle, Ui, pos2, vec2,
};
use truesight_adapters::midway::{self as data, MidwayBuild};
use truesight_core::domain::{HeroId, ItemId};
use truesight_core::midway::{MIDWAY_TEAM_SIZE, PurchaseStep};
use truesight_core::ports::ItemMetaRepository;

/// What the user clicked in the panel.
pub(super) enum MidwayAction {
    Add(HeroId),
    Focus(HeroId),
    Remove(HeroId),
}

/// What the sections are drawn with.
#[derive(Clone, Copy)]
pub(super) struct View<'a> {
    pub(super) midway: &'a MidwayState,
    pub(super) textures: &'a GuiTextureCache,
    /// Size relative to the natural one.
    pub(super) k: f32,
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

/// Stable id of a recipe of the hero's antiques: the first one is on top.
pub(super) fn recipe_id(place: usize) -> Id {
    Id::unique(("midway_recipe", place))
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

/// A row, or a column when the user turned the section.
fn lined(ui: &mut Ui, turned: bool, add: impl FnOnce(&mut Ui)) {
    if turned {
        ui.vertical(add);
    } else {
        ui.horizontal(add);
    }
}

/// Skill icons from the first to max to the last on one line; the name is in the tooltip. `levels`
/// are the user's, with the position of the one to level next.
fn midway_skills(
    ui: &mut Ui,
    build: &MidwayBuild,
    levels: Option<(Vec<u8>, Option<usize>)>,
    view: View<'_>,
    turned: bool,
    lang: UiLanguage,
) {
    let (textures, k) = (view.textures, view.k);
    let side = 25.0 * k;
    let title = t::MIDWAY_MAX_FIRST.get(lang);
    lined(ui, turned, |ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0) * k;
        // A narrow overlay keeps the icons and moves the title to their tooltip.
        if !turned && ui.available_width() >= 200.0 * k {
            overlay_scrim_label(ui, title, 9.0 * k, true, pal().text);
        }
        for (index, &(id, name)) in build.skills.iter().enumerate() {
            if index > 0 && !turned {
                overlay_scrim_label(ui, ">", 9.0 * k, true, pal().text);
            }
            let texture = textures.event_skills.get(&id);
            let size = vec2(side, side);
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
        let (why, what) = (t::MIDWAY_VIEW_WHY.get(lang), t::MIDWAY_VIEW_HOVER.get(lang));
        let hover = format!("{why}\n\n{what}");
        if ui
            .checkbox(&mut on, label.color(pal().text))
            .on_hover_text(hover)
            .changed()
        {
            self.session.set_midway_view(on);
            ui.ctx().request_repaint();
        }
    }

    /// Whether `section` has something to say now.
    pub(super) fn midway_has(&self, section: MidwaySection, midway: &MidwayState) -> bool {
        let build = || midway.focused().and_then(data::build);
        match section {
            MidwaySection::Team | MidwaySection::Items => true,
            MidwaySection::NextHeroes => midway.team().len() < MIDWAY_TEAM_SIZE,
            MidwaySection::Shop => {
                midway.player().is_some() && self.session.midway_shop_offers().is_some()
            }
            MidwaySection::Purchases => !self.session.midway_purchases().is_empty(),
            MidwaySection::Recipes => !self.session.midway_recipes().is_empty(),
            MidwaySection::Skills => build().is_some(),
        }
    }

    pub(super) fn midway_section(
        &self,
        ui: &mut Ui,
        section: MidwaySection,
        view: View<'_>,
        action: &mut Option<MidwayAction>,
    ) {
        let lang = self.session.ui_language;
        let (midway, k) = (view.midway, view.k);
        let turned = self.session.midway_layout.is_turned(section);
        let build = midway
            .focused()
            .and_then(|hero| Some((hero, data::build(hero)?)));
        // During the run every row counts: the portrait already marks whose build this is.
        let compact = midway.team().len() == MIDWAY_TEAM_SIZE;
        ui.spacing_mut().item_spacing.y = 3.0 * k;
        match (section, build) {
            (MidwaySection::Team, _) => self.midway_team_row(ui, view, turned, action),
            (MidwaySection::NextHeroes, _) => self.midway_next_heroes(ui, view, action),
            (MidwaySection::Shop, _) => self.midway_shop(ui, view, turned),
            (MidwaySection::Purchases, _) => self.midway_purchases(ui, view),
            (MidwaySection::Recipes, _) => self.midway_recipes(ui, view),
            (MidwaySection::Items, Some((hero, build))) => {
                if !compact {
                    let name = self.hero_name(hero);
                    overlay_scrim_label(ui, name, 10.5 * k, true, pal().accent);
                }
                self.midway_items(ui, hero, &build, view, compact);
                if !compact {
                    let sample = t::MIDWAY_SAMPLE.fill(lang, &[&build.winners]);
                    overlay_scrim_label(ui, sample, 9.0 * k, false, pal().muted);
                }
            }
            (MidwaySection::Items, None) => {
                let hint = t::MIDWAY_PICK_FIRST.get(lang);
                overlay_scrim_label(ui, hint, 10.0 * k, false, pal().text);
            }
            (MidwaySection::Skills, Some((_, build))) => {
                let levels = self.session.midway_skill_levels(build.skills);
                midway_skills(ui, &build, levels, view, turned, lang);
            }
            (MidwaySection::Skills, None) => {}
        }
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
        view: View<'_>,
        turned: bool,
        action: &mut Option<MidwayAction>,
    ) {
        let View {
            midway,
            textures,
            k,
        } = view;
        let lang = self.session.ui_language;
        lined(ui, turned, |ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0) * k;
            let across = if turned { 1.0 } else { 4.0 };
            let room = ui.available_width() - 4.0 * k * (across - 1.0);
            let width = (room / across).clamp(24.0 * k, 58.0 * k);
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

    fn midway_next_heroes(&self, ui: &mut Ui, view: View<'_>, action: &mut Option<MidwayAction>) {
        const ROWS: f32 = 6.0;
        let View {
            midway,
            textures,
            k,
        } = view;
        ui.spacing_mut().item_spacing.y = 2.0 * k;
        let title = t::MIDWAY_NEXT.get(self.session.ui_language);
        overlay_scrim_label(ui, title, 9.0 * k, true, pal().text);
        ScrollArea::vertical()
            .id_salt("midway_next")
            .max_height(ROWS * 18.6 * k)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().interact_size.y = 14.6 * k;
                for pick in midway.recommendations() {
                    let texture = textures.heroes.get(&pick.hero_id).map(|set| &set.color);
                    let row = ui.scope(|ui| {
                        overlay_text_scrim(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let size = vec2(26.0, 14.6) * k;
                                paint_portrait_16_9(ui, texture, size, pal().line, 1.0);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let rate = format!("{:.1}%", pick.team_win_rate * 100.0);
                                    let color = rate_color(pick.team_win_rate, midway.average());
                                    ui.label(
                                        RichText::new(rate).size(9.5 * k).strong().color(color),
                                    );
                                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                        let name = RichText::new(self.hero_name(pick.hero_id));
                                        let name = name.size(9.5 * k).color(pal().text);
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
    fn midway_shop(&self, ui: &mut Ui, view: View<'_>, turned: bool) {
        let View {
            midway,
            textures,
            k,
        } = view;
        let (Some(offers), Some(hero)) = (self.session.midway_shop_offers(), midway.player())
        else {
            return;
        };
        let lang = self.session.ui_language;
        let winners = data::build(hero).map_or(0, |build| build.winners);
        let title = t::MIDWAY_SHOP.get(lang);
        // The title shares the row of the icons when there is room, so nothing below moves out.
        let beside = !turned && ui.available_width() >= 250.0 * k;
        if !beside {
            overlay_scrim_label(ui, title, 9.0 * k, true, pal().text);
        }
        lined(ui, turned, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 4.0) * k;
            if beside {
                overlay_scrim_label(ui, title, 9.0 * k, true, pal().text);
            }
            for (path, offer) in offers.into_iter().enumerate() {
                let color = if offer.best { pal().accent } else { pal().line };
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let size = vec2(44.0, 32.0) * k;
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
                    overlay_scrim_label(ui, share, 9.5 * k, offer.best, color);
                });
            }
        });
    }

    /// The next item with its parts and missing gold, and the ones after it. Nothing to say, no row.
    fn midway_purchases(&self, ui: &mut Ui, view: View<'_>) {
        let (textures, k) = (view.textures, view.k);
        let steps = self.session.midway_purchases();
        let Some((next, later)) = steps.split_first() else {
            return;
        };
        if self.session.midway_layout.purchases == PurchasesView::Three {
            return self.midway_purchase_rows(ui, &steps, view);
        }
        let lang = self.session.ui_language;
        let ready = (self.session.midway_gold()).is_some_and(|gold| gold >= next.left);
        let (name, texture) = self.midway_item(next.item, textures);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0 * k;
            let title = t::MIDWAY_BUY.get(lang);
            overlay_scrim_label(ui, title, 9.0 * k, true, pal().text);
            let (text, color) = if ready {
                (t::MIDWAY_BUY_READY.fill(lang, &[&next.left]), P_GEM)
            } else {
                (t::MIDWAY_BUY_LEFT.fill(lang, &[&next.left]), pal().accent)
            };
            overlay_scrim_label(ui, text, 9.0 * k, ready, color);
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0 * k;
            let size = vec2(38.0, 28.0) * k;
            let icon = paint_item_icon_named(ui, texture, Some(name), size, pal().accent, false);
            mark_next(ui, icon.rect);
            ui.interact(icon.rect, purchase_id(0), Sense::hover())
                .on_hover_text(t::MIDWAY_BUY_HOVER.fill(lang, &[&name]));
            for (place, step) in later.iter().enumerate() {
                // A narrow overlay shows fewer of them instead of cutting one.
                if ui.available_width() < 46.0 * k {
                    break;
                }
                overlay_scrim_label(ui, ">", 9.0 * k, true, pal().text);
                let (name, texture) = self.midway_item(step.item, textures);
                let size = vec2(30.0, 22.0) * k;
                let icon = paint_item_icon_named(ui, texture, Some(name), size, pal().line, false);
                let left = t::MIDWAY_BUY_LEFT.fill(lang, &[&step.left]);
                ui.interact(icon.rect, purchase_id(place + 1), Sense::hover())
                    .on_hover_text(format!("{name}: {left}"));
            }
        });
        if !next.parts.is_empty() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0 * k;
                for (index, part) in next.parts.iter().enumerate() {
                    let sign = if index == 0 { "=" } else { "+" };
                    ui.label(RichText::new(sign).size(9.0 * k).color(pal().muted));
                    self.midway_part(ui, *part, view);
                }
            });
        }
    }

    /// The first three purchases, numbered, with their parts, share of winners and missing gold.
    fn midway_purchase_rows(&self, ui: &mut Ui, steps: &[PurchaseStep], view: View<'_>) {
        // Rows shrink to fit a narrow column. The shares go first when that would be unreadable.
        let widest = steps.iter().take(3).map(|step| step.parts.len()).max();
        let parts = widest.unwrap_or(0) as f32;
        let full = PURCHASES_WIDTH - 5.0 + 28.0 * (parts - 4.0);
        let shares = ui.available_width() >= full * 0.8 * view.k;
        let needed = if shares { full } else { full - 26.0 };
        let k = view.k.min(ui.available_width() / needed);
        let view = View { k, ..view };
        let lang = self.session.ui_language;
        ui.horizontal(|ui| {
            let title = t::MIDWAY_BUY.get(lang);
            overlay_scrim_label(ui, title, 9.0 * k, true, pal().text);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 3.0 * k;
                let head = |text: Phrase, color| {
                    let text = RichText::new(text.get(lang)).size(8.0 * k).color(color);
                    egui::Label::new(text).extend()
                };
                ui.add_space(2.0);
                ui.add_sized(GOLD_COLUMN * k, head(t::MIDWAY_BUY_HEAD_LEFT, P_GOLD));
                if shares {
                    ui.add(head(t::MIDWAY_BUY_HEAD_SHARE, pal().muted));
                }
            });
        });
        for (place, step) in steps.iter().take(3).enumerate() {
            let fill = if place == 0 {
                pal().accent.gamma_multiply(0.16)
            } else {
                Color32::TRANSPARENT
            };
            egui::Frame::new()
                .fill(fill)
                .corner_radius(3.0)
                .inner_margin(egui::Margin::symmetric(2, 1))
                .show(ui, |ui| {
                    ui.horizontal(|ui| self.midway_purchase_row(ui, place, step, shares, view));
                });
        }
    }

    fn midway_purchase_row(
        &self,
        ui: &mut Ui,
        place: usize,
        step: &PurchaseStep,
        shares: bool,
        view: View<'_>,
    ) {
        let (lang, k, first) = (self.session.ui_language, view.k, place == 0);
        ui.spacing_mut().item_spacing.x = 2.5 * k;
        ui.set_min_height(if first { 27.0 } else { 23.0 } * k);
        let (dot, _) = ui.allocate_exact_size(vec2(13.0, 13.0) * k, Sense::hover());
        let (disc, ink) = if first {
            (pal().accent, Color32::BLACK)
        } else {
            (pal().line, pal().text)
        };
        let font = egui::FontId::proportional(9.0 * k);
        ui.painter().circle_filled(dot.center(), 6.5 * k, disc);
        ui.painter()
            .text(dot.center(), Align2::CENTER_CENTER, place + 1, font, ink);
        let (name, texture) = self.midway_item(step.item, view.textures);
        let (size, line) = if first {
            (vec2(36.0, 26.0) * k, pal().accent)
        } else {
            (vec2(30.0, 22.0) * k, pal().line)
        };
        let icon = paint_item_icon_named(ui, texture, Some(name), size, line, false);
        let ready = (self.session.midway_gold()).is_some_and(|gold| gold >= step.left);
        let left = if ready {
            t::MIDWAY_BUY_READY.fill(lang, &[&step.left])
        } else {
            t::MIDWAY_BUY_LEFT.fill(lang, &[&step.left])
        };
        ui.interact(icon.rect, purchase_id(place), Sense::hover())
            .on_hover_text(format!("{name}: {left}"));
        for (index, part) in step.parts.iter().enumerate() {
            let sign = if index == 0 { "=" } else { "+" };
            ui.label(RichText::new(sign).size(9.0 * k).color(pal().muted));
            self.midway_part(ui, *part, view);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let color = if ready { P_GEM } else { P_GOLD };
            let text = RichText::new(step.left.to_string()).size(9.5 * k);
            let label = egui::Label::new(text.strong().color(color)).extend();
            ui.add_sized(GOLD_COLUMN * k, label);
            if let Some(share) = self.session.midway_item_share(step.item)
                && shares
            {
                let text = RichText::new(format!("{share}%")).size(9.0 * k);
                ui.add(egui::Label::new(text.color(pal().text)).extend());
            }
        });
    }

    /// A part of an item, checked when the user carries it.
    fn midway_part(&self, ui: &mut Ui, (part, owned): (ItemId, bool), view: View<'_>) {
        let lang = self.session.ui_language;
        let (name, texture) = self.midway_item(part, view.textures);
        let size = vec2(24.0, 17.0) * view.k;
        let icon = paint_item_icon_named(ui, texture, Some(name), size, pal().line, owned);
        let hover = if owned {
            paint_check(ui, icon.rect);
            format!("{name}\n{}", t::MIDWAY_ITEM_OWNED.get(lang))
        } else {
            t::MIDWAY_PART_MISSING.fill(lang, &[&name])
        };
        icon.on_hover_text(hover);
    }

    /// How to build the antiques of the hero, one per row, with how many winners ended with each.
    fn midway_recipes(&self, ui: &mut Ui, view: View<'_>) {
        let (lang, k) = (self.session.ui_language, view.k);
        let recipes = self.session.midway_recipes();
        if recipes.is_empty() {
            return;
        }
        let title = t::MIDWAY_RECIPES.get(lang);
        overlay_scrim_label(ui, title, 9.0 * k, true, pal().text);
        let draw_row = |ui: &mut Ui, place: usize, recipe: &crate::session::AntiqueRecipe| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0 * k;
                let (name, texture) = self.midway_item(recipe.step.item, view.textures);
                let size = vec2(30.0, 22.0) * k;
                let icon = paint_item_icon_named(ui, texture, Some(name), size, pal().line, false);
                let hover: [&dyn std::fmt::Display; 3] = [&name, &recipe.share, &recipe.step.left];
                ui.interact(icon.rect, recipe_id(place), Sense::hover())
                    .on_hover_text(t::MIDWAY_RECIPE_HOVER.fill(lang, &hover));
                for (index, part) in recipe.step.parts.iter().enumerate() {
                    let sign = if index == 0 { "=" } else { "+" };
                    ui.label(RichText::new(sign).size(9.0 * k).color(pal().muted));
                    self.midway_part(ui, *part, view);
                }
                let share = match recipe.share {
                    0 => "<1%".to_owned(),
                    share => format!("{share}%"),
                };
                ui.label(RichText::new(share).size(8.5 * k).color(pal().text));
            });
        };
        if recipes.len() > 6 {
            let mid = recipes.len().div_ceil(2);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0 * k;
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0 * k;
                    for (place, recipe) in recipes[..mid].iter().enumerate() {
                        draw_row(ui, place, recipe);
                    }
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0 * k;
                    for (offset, recipe) in recipes[mid..].iter().enumerate() {
                        draw_row(ui, mid + offset, recipe);
                    }
                });
            });
        } else {
            for (place, recipe) in recipes.iter().enumerate() {
                draw_row(ui, place, recipe);
            }
        }
    }

    fn midway_items(
        &self,
        ui: &mut Ui,
        hero: HeroId,
        build: &MidwayBuild,
        view: View<'_>,
        compact: bool,
    ) {
        let (textures, k) = (view.textures, view.k);
        let gap = 4.0 * k;
        let lang = self.session.ui_language;
        let ids: Vec<ItemId> = build.items.iter().map(|(id, _)| ItemId(*id)).collect();
        let (owned, next) = self.session.midway_progress(hero, &ids);
        ui.spacing_mut().item_spacing.x = gap;
        let (count, per_row) = match self.session.midway_layout.items {
            ItemsView::TwoRows => (8, 4),
            ItemsView::OneRow => (8, 8),
            ItemsView::FirstFour => (4, 4),
            ItemsView::Column => (8, 1),
        };
        let count = count.min(ids.len());
        for start in (0..count).step_by(per_row) {
            ui.horizontal(|ui| {
                let room = ui.available_width() - gap * (per_row - 1) as f32;
                let width = (room / per_row as f32).clamp(18.0 * k, 40.0 * k);
                for at in start..(start + per_row).min(count) {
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
                        overlay_scrim_label(ui, format!("{share}%"), 8.5 * k, is_next, {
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

/// Natural width of the numbered purchases with all their columns.
pub(super) const PURCHASES_WIDTH: f32 = 250.0;
const GOLD_COLUMN: egui::Vec2 = vec2(28.0, 13.0);
const P_GOLD: Color32 = Color32::from_rgb(0xff, 0xcf, 0x5a);

/// Name of the number of secret recipes shown, for the editor.
pub(super) fn recipes_view_name(view: RecipesView, lang: UiLanguage) -> &'static str {
    match view {
        RecipesView::Top3 => "3",
        RecipesView::Top6 => "6",
        RecipesView::Relevant => "10%",
        RecipesView::All => t::MIDWAY_RECIPES_ALL.get(lang),
    }
}
