use super::TrueSightGuiApp;
use super::i18n::{self as t, UiStrings};
use super::skin::title_text;
use super::theme::*;
use crate::session::UiLanguage;
use eframe::egui::{self, Align, Color32, Layout, Margin, Rect, RichText, Sense, Stroke, vec2};
use std::borrow::Cow;
use truesight_core::domain::{
    BuildStep, CounterTrait, ItemId, ItemPhase, OptionalBuildItem, TEAM_SIZE,
    counter_trait_table_patch,
};
use truesight_core::ports::ItemMetaRepository;

pub(super) struct BuildBarRenderOutput {
    pub(super) card: Rect,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) ally_role_buttons: [Rect; TEAM_SIZE],
}

pub(super) fn variant_chip_label_and_highlight(
    lang: UiLanguage,
    var_name: &str,
    is_direct_upgrade: bool,
    parent_owned: bool,
    var_owned: bool,
) -> (String, bool) {
    if !is_direct_upgrade {
        (var_name.to_string(), false)
    } else if parent_owned && !var_owned {
        (t::UPGRADE_READY_CHIP.fill(lang, &[&var_name]), true)
    } else {
        (t::UPGRADE_CHIP.fill(lang, &[&var_name]), false)
    }
}

/// `CNT: <trait>` in `lang`: the enemy trait an item answers.
pub(super) fn counter_tag(lang: UiLanguage, counter: CounterTrait) -> String {
    t::COUNTER_TAG.fill(lang, &[&t::localize(lang, counter.label())])
}

fn format_game_clock(secs: i32) -> String {
    let abs = secs.unsigned_abs();
    let mins = abs / 60;
    let rem = abs % 60;
    if secs < 0 {
        format!("-{mins:02}:{rem:02}")
    } else {
        format!("{mins:02}:{rem:02}")
    }
}

fn format_phase_timing_window(steps: &[(usize, &BuildStep)]) -> String {
    if steps.is_empty() {
        return "—".to_string();
    }
    let mut min_t = f32::INFINITY;
    let mut max_t = f32::NEG_INFINITY;
    for &(_, step) in steps {
        let t = step.avg_time_mins.round().max(1.0);
        min_t = min_t.min(t);
        max_t = max_t.max(t);
    }
    let lo = min_t as u32;
    let hi = max_t as u32;
    if lo == hi {
        format!("~{lo}m")
    } else {
        format!("~{lo}-{hi}m")
    }
}

impl TrueSightGuiApp {
    fn render_build_step_card(
        &self,
        ui: &mut egui::Ui,
        step: &BuildStep,
        is_next: bool,
        clicked_variant: &mut Option<(ItemId, ItemId)>,
    ) {
        let lang = self.session.ui_language;
        let fill_color = if step.owned {
            Color32::from_rgba_unmultiplied(pal().panel.r(), pal().panel.g(), pal().panel.b(), 135)
        } else {
            Color32::from_rgba_unmultiplied(pal().plate.r(), pal().plate.g(), pal().plate.b(), 180)
        };
        let card_border = if step.owned {
            P_GEM_DEEP
        } else if is_next {
            P_GEM
        } else {
            Color32::from_rgba_unmultiplied(pal().line.r(), pal().line.g(), pal().line.b(), 145)
        };
        let icon_border = if step.owned {
            P_GEM_DEEP
        } else {
            Color32::TRANSPARENT
        };
        let (name, cost) = self
            .session
            .item_repo
            .item_catalog(step.item_id)
            .map(|e| (Cow::Borrowed(e.display_name.as_str()), e.cost))
            .unwrap_or_else(|| (Cow::Owned(format!("Item #{}", step.item_id.0)), 0));
        let step_tex = self.textures.items.get(&step.item_id);

        egui::Frame::NONE
            .fill(fill_color)
            .stroke(Stroke::new(
                if is_next { 1.5_f32 } else { 1.0_f32 },
                card_border,
            ))
            .corner_radius(egui::CornerRadius::same(4))
            .inner_margin(Margin::symmetric(6, 4))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("~{:.0}m", step.avg_time_mins))
                            .size(8.5)
                            .color(pal().muted),
                    );
                    if step.owned {
                        paint_mini_badge_scaled(ui, "OK", P_GEM, P_GEM_DEEP, 8.0, 3);
                    } else if is_next {
                        paint_mini_badge_scaled(ui, t::NEXT_ITEM.get(lang), P_GEM, P_GEM, 8.0, 3);
                    } else if step.owned_components > 0 {
                        paint_mini_badge_scaled(
                            ui,
                            &format!("{}/{}", step.owned_components, step.total_components),
                            P_CYAN,
                            pal().line,
                            8.0,
                            3,
                        );
                    }
                    if let Some(trait_) = step.counter_trait {
                        ui.label(
                            RichText::new(counter_tag(lang, trait_))
                                .size(8.0)
                                .strong()
                                .color(P_NEUTRAL),
                        );
                    }
                });

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    paint_item_icon_named(
                        ui,
                        step_tex,
                        Some(&*name),
                        vec2(32.0, 24.0),
                        icon_border,
                        step.owned,
                    );
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.add(
                            egui::Label::new(RichText::new(&*name).size(10.0).strong().color(
                                if step.owned {
                                    pal().muted
                                } else {
                                    pal().bright
                                },
                            ))
                            .truncate(),
                        );
                        ui.label(
                            RichText::new(format!("{cost}g"))
                                .size(9.0)
                                .color(pal().muted),
                        );
                    });
                });
            });

        if !step.variants.is_empty() {
            let owned_items = self.session.active_build_owned_items();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 3.0);
                for var in &step.variants {
                    let var_entry = self.session.item_repo.item_catalog(var.item_id);
                    let is_direct_upgrade =
                        var_entry.is_some_and(|e| e.components.contains(&step.item_id));
                    let var_name = var_entry
                        .map(|e| Cow::Borrowed(e.display_name.as_str()))
                        .unwrap_or_else(|| Cow::Owned(format!("Item #{}", var.item_id.0)));
                    let parent_directly_owned = owned_items.contains(&step.item_id);
                    let var_owned = truesight_core::math::is_item_owned_or_upgraded(
                        &self.session.item_repo,
                        var.item_id,
                        owned_items,
                    );
                    let (chip_label, highlight) = variant_chip_label_and_highlight(
                        lang,
                        &var_name,
                        is_direct_upgrade,
                        parent_directly_owned,
                        var_owned,
                    );
                    let var_img = self
                        .textures
                        .items
                        .get(&var.item_id)
                        .map(|t| egui::Image::new((t.id(), vec2(18.0, 13.0))));
                    let chip_stroke = if highlight {
                        Stroke::new(1.5_f32, P_CYAN)
                    } else {
                        Stroke::new(1.0_f32, pal().line)
                    };
                    let chip_text_col = if highlight { pal().bright } else { pal().text };
                    let var_btn = egui::Button::opt_image_and_text(
                        var_img,
                        Some(
                            RichText::new(chip_label)
                                .size(9.0)
                                .color(chip_text_col)
                                .into(),
                        ),
                    )
                    .fill(Color32::from_rgba_unmultiplied(
                        pal().plate.r(),
                        pal().plate.g(),
                        pal().plate.b(),
                        165,
                    ))
                    .corner_radius(egui::CornerRadius::same(3))
                    .stroke(chip_stroke)
                    .sense(if is_direct_upgrade {
                        Sense::hover()
                    } else {
                        Sense::click()
                    });
                    let trait_note = var
                        .counter_trait
                        .map(|t| format!(" | {}", counter_tag(lang, t)))
                        .unwrap_or_default();
                    let (score, mins) = (
                        format!("{:.2}", var.score),
                        format!("{:.0}", var.avg_time_mins),
                    );
                    let hover = if highlight {
                        t::UPGRADE_AVAILABLE_TIP.fill(lang, &[&var_name, &mins, &trait_note])
                    } else if is_direct_upgrade {
                        t::UPGRADE_TIP.fill(lang, &[&var_name, &score, &mins, &trait_note])
                    } else {
                        t::SWAP_TIP.fill(lang, &[&score, &mins, &trait_note])
                    };
                    let var_resp = ui.add(var_btn).on_hover_text(hover);
                    if !is_direct_upgrade && var_resp.clicked() {
                        *clicked_variant = Some((step.item_id, var.item_id));
                    }
                }
            });
        }
    }

    #[expect(clippy::too_many_arguments)]
    fn render_phase_column(
        &self,
        ui: &mut egui::Ui,
        phase_title: &str,
        col_w: f32,
        steps: &[(usize, &BuildStep)],
        next_unowned_index: Option<usize>,
        two_col_grid: bool,
        clicked_variant: &mut Option<(ItemId, ItemId)>,
    ) {
        let timing_summary = format_phase_timing_window(steps);
        let inner_w = (col_w - 6.0).max(80.0);
        egui::Frame::NONE
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .inner_margin(Margin::symmetric(2, 2))
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    vec2(inner_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_min_width(inner_w);
                        ui.set_max_width(inner_w);

                        let hdr_resp = ui.horizontal(|ui| {
                            ui.label(RichText::new(phase_title).size(9.5).strong().color(P_CYAN));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(timing_summary).size(9.0).color(pal().text));
                            });
                        });
                        let rule_y = hdr_resp.response.rect.bottom() + 2.0;
                        ui.painter().line_segment(
                            [
                                egui::pos2(hdr_resp.response.rect.left(), rule_y),
                                egui::pos2(hdr_resp.response.rect.left() + inner_w, rule_y),
                            ],
                            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(76, 198, 232, 72)),
                        );
                        ui.add_space(5.0);

                        if steps.is_empty() {
                            ui.label(RichText::new("—").size(9.5).color(pal().muted));
                            return;
                        }

                        if two_col_grid && steps.len() >= 3 && inner_w >= 210.0 {
                            let tile_gap = 6.0_f32;
                            let cell_w = ((inner_w - tile_gap) / 2.0).floor().max(95.0);
                            for row in steps.chunks(2) {
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = tile_gap;
                                    for &(idx, step) in row {
                                        ui.allocate_ui_with_layout(
                                            vec2(cell_w, 0.0),
                                            Layout::top_down(Align::Min),
                                            |ui| {
                                                ui.set_min_width(cell_w);
                                                ui.set_max_width(cell_w);
                                                self.render_build_step_card(
                                                    ui,
                                                    step,
                                                    next_unowned_index == Some(idx),
                                                    clicked_variant,
                                                );
                                            },
                                        );
                                    }
                                });
                                ui.add_space(4.0);
                            }
                        } else {
                            for &(idx, step) in steps {
                                self.render_build_step_card(
                                    ui,
                                    step,
                                    next_unowned_index == Some(idx),
                                    clicked_variant,
                                );
                                ui.add_space(4.0);
                            }
                        }
                    },
                );
            });
    }

    fn render_optional_counters_section(
        &self,
        ui: &mut egui::Ui,
        tr: &UiStrings,
        optional_items: &[OptionalBuildItem],
        section_w: f32,
    ) {
        let lang = self.session.ui_language;
        let inner_w = (section_w - 6.0).max(120.0);
        egui::Frame::NONE
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .inner_margin(Margin::symmetric(2, 4))
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    vec2(inner_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_min_width(inner_w);
                        ui.set_max_width(inner_w);
                        let top_y = ui.cursor().min.y;
                        let left_x = ui.cursor().min.x;
                        ui.painter().line_segment(
                            [
                                egui::pos2(left_x, top_y),
                                egui::pos2(left_x + inner_w, top_y),
                            ],
                            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(224, 194, 96, 80)),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(tr.optional_items_label)
                                    .size(9.5)
                                    .strong()
                                    .color(P_NEUTRAL),
                            );
                        });
                        ui.add_space(4.0);

                        if optional_items.is_empty() {
                            ui.label(
                                RichText::new(tr.optional_items_empty)
                                    .size(9.5)
                                    .color(pal().muted),
                            );
                            return;
                        }

                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
                            for opt in optional_items {
                                let (name, cost) = self
                                    .session
                                    .item_repo
                                    .item_catalog(opt.item_id)
                                    .map(|e| (Cow::Borrowed(e.display_name.as_str()), e.cost))
                                    .unwrap_or_else(|| {
                                        (Cow::Owned(format!("Item #{}", opt.item_id.0)), 0)
                                    });
                                let opt_tex = self.textures.items.get(&opt.item_id);
                                let border = if opt.owned { P_GEM_DEEP } else { P_NEUTRAL };
                                let chip_resp = egui::Frame::NONE
                                    .fill(Color32::from_rgba_unmultiplied(
                                        pal().plate.r(),
                                        pal().plate.g(),
                                        pal().plate.b(),
                                        175,
                                    ))
                                    .stroke(Stroke::new(1.0_f32, border))
                                    .corner_radius(egui::CornerRadius::same(4))
                                    .inner_margin(Margin::symmetric(6, 4))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;
                                            paint_item_icon_named(
                                                ui,
                                                opt_tex,
                                                Some(&*name),
                                                vec2(28.0, 20.0),
                                                Color32::TRANSPARENT,
                                                opt.owned,
                                            );
                                            ui.vertical(|ui| {
                                                ui.spacing_mut().item_spacing.y = 0.0;
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 4.0;
                                                    ui.label(
                                                        RichText::new(&*name)
                                                            .size(9.5)
                                                            .strong()
                                                            .color(if opt.owned {
                                                                pal().muted
                                                            } else {
                                                                pal().bright
                                                            }),
                                                    );
                                                    if opt.owned {
                                                        paint_mini_badge_scaled(
                                                            ui, "OK", P_GEM, P_GEM_DEEP, 7.5, 2,
                                                        );
                                                    }
                                                });
                                                let reason = opt
                                                    .counter_trait
                                                    .map(|c| counter_tag(lang, c))
                                                    .unwrap_or_default();
                                                let sub = if reason.is_empty() {
                                                    format!("{cost}g · ~{:.0}m", opt.avg_time_mins)
                                                } else {
                                                    format!("{reason} · ~{:.0}m", opt.avg_time_mins)
                                                };
                                                ui.label(RichText::new(sub).size(8.5).color(
                                                    if opt.owned { pal().muted } else { P_NEUTRAL },
                                                ));
                                            });
                                        });
                                    })
                                    .response;
                                let hover = match opt.counter_trait {
                                    Some(ct) => format!(
                                        "{name} ({cost}g) · ~{:.0}m · {}",
                                        opt.avg_time_mins,
                                        t::COUNTER_VS.fill(lang, &[&t::localize(lang, ct.label())])
                                    ),
                                    None => {
                                        format!("{name} ({cost}g) · ~{:.0}m", opt.avg_time_mins)
                                    }
                                };
                                let _ = ui
                                    .interact(
                                        chip_resp.rect,
                                        ui.scope_id().with(("opt_chip", opt.item_id.0)),
                                        Sense::hover(),
                                    )
                                    .on_hover_text(hover);
                            }
                        });
                    },
                );
            });
    }

    /// Renders the post-draft item build card with `INICIALES`, three responsive timed phase
    /// columns (`EARLY`, `CORE`, `LATE`), and a full-width role-filtered `OPTIONAL / COUNTERS` section.
    pub(super) fn render_item_build_card(&mut self, ui: &mut egui::Ui) -> BuildBarRenderOutput {
        let lang = self.session.ui_language;
        let tr = super::i18n::strings(self.session.ui_language);
        let mut clicked_variant: Option<(ItemId, ItemId)> = None;
        let mut clicked_ally_hero = None;
        let mut switch_to_picks = false;
        let mut ally_role_buttons = [Rect::NOTHING; TEAM_SIZE];
        let active_build = self.session.active_build_hero();

        let card_rect = hud_card_fill(ui, |ui| {
            let build_opt = self.session.compute_recommended_build();
            let hero_header = if let Some((hero_id, role)) = active_build {
                let hero_name = self
                    .session
                    .matrix
                    .hero(hero_id)
                    .map(|h| h.display_name.to_ascii_uppercase())
                    .unwrap_or_else(|| format!("HERO #{}", hero_id.0));
                format!(
                    "{} · {hero_name} ({})",
                    tr.item_build_header,
                    role.label().to_ascii_uppercase()
                )
            } else {
                tr.item_build_post_draft_fallback.to_string()
            };

            // Header
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add(
                    egui::Label::new(
                        title_text(ui, hero_header, 11.5)
                            .strong()
                            .color(pal().bright),
                    )
                    .truncate(),
                );

                ui.label(
                    RichText::new(format!(
                        "T = {}",
                        format_game_clock(self.session.game_time_secs)
                    ))
                    .size(10.0)
                    .strong()
                    .color(P_CYAN),
                );

                if self.session.is_counter_table_patch_stale() {
                    ui.label(
                        RichText::new(t::PATCH_TABLE.fill(
                            lang,
                            &[
                                &counter_trait_table_patch(),
                                &self.session.active_game_patch,
                            ],
                        ))
                        .size(9.5)
                        .strong()
                        .color(P_NEUTRAL),
                    );
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let toggle_btn = egui::Button::new(
                        RichText::new(tr.picks_view_btn)
                            .size(10.0)
                            .strong()
                            .color(pal().bright),
                    )
                    .fill(pal().plate)
                    .stroke(Stroke::new(1.0_f32, pal().line));
                    if ui
                        .add(toggle_btn)
                        .on_hover_text(tr.picks_view_hover)
                        .clicked()
                    {
                        switch_to_picks = true;
                    }

                    ui.add_space(4.0);

                    for idx in (0..TEAM_SIZE).rev() {
                        let picked_hero = self.session.draft.allies[idx].map(|p| p.hero_id);
                        let is_on = active_build
                            .is_some_and(|(active_id, _)| picked_hero == Some(active_id));
                        let role_lbl = format!("P{}", idx + 1);
                        let txt_col = if picked_hero.is_none() {
                            pal().muted
                        } else if is_on {
                            pal().void
                        } else {
                            pal().text
                        };
                        let fill_col = if is_on { pal().accent } else { pal().plate };
                        let border_col = if is_on { pal().accent } else { pal().line };
                        let btn = egui::Button::new(
                            RichText::new(&role_lbl).size(9.5).strong().color(txt_col),
                        )
                        .fill(fill_col)
                        .stroke(Stroke::new(1.0_f32, border_col))
                        .min_size(vec2(22.0, 18.0));
                        let hover = match picked_hero
                            .and_then(|id| self.session.matrix.hero(id))
                            .map(|h| h.display_name.as_str())
                        {
                            Some(name) => format!("P{} · {name}", idx + 1),
                            None => format!("P{} · —", idx + 1),
                        };
                        let resp = ui
                            .add_enabled(picked_hero.is_some(), btn)
                            .on_disabled_hover_text(&hover)
                            .on_hover_text(hover);
                        ally_role_buttons[idx] = resp.rect;
                        if resp.clicked()
                            && let Some(hid) = picked_hero
                        {
                            clicked_ally_hero = Some(hid);
                        }
                    }
                });
            });

            ui.add_space(6.0);

            let Some(build) = build_opt else {
                ui.add_space(24.0);
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new(tr.item_build_empty_hint)
                            .size(11.0)
                            .color(pal().muted),
                    );
                });
                return;
            };

            egui::ScrollArea::vertical()
                .id_salt("truesight_item_build_body_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let avail_w = ui.available_width();

                    // 1. Starting items strip
                    if !build.starting_items.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                            ui.label(
                                RichText::new(tr.starting_items_label)
                                    .size(10.0)
                                    .strong()
                                    .color(pal().muted),
                            );
                            for &item_id in &build.starting_items {
                                let (name, cost) = self
                                    .session
                                    .item_repo
                                    .item_catalog(item_id)
                                    .map(|e| (Cow::Borrowed(e.display_name.as_str()), e.cost))
                                    .unwrap_or_else(|| {
                                        (Cow::Owned(format!("Item #{}", item_id.0)), 0)
                                    });
                                let tex = self.textures.items.get(&item_id);
                                egui::Frame::NONE
                                    .fill(Color32::from_rgba_unmultiplied(
                                        pal().plate.r(),
                                        pal().plate.g(),
                                        pal().plate.b(),
                                        165,
                                    ))
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        Color32::from_rgba_unmultiplied(
                                            pal().line.r(),
                                            pal().line.g(),
                                            pal().line.b(),
                                            135,
                                        ),
                                    ))
                                    .corner_radius(egui::CornerRadius::same(4))
                                    .inner_margin(Margin::symmetric(5, 2))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            paint_item_icon_named(
                                                ui,
                                                tex,
                                                Some(&*name),
                                                vec2(22.0, 16.0),
                                                Color32::TRANSPARENT,
                                                false,
                                            );
                                            ui.label(
                                                RichText::new(format!("{name} · {cost}g"))
                                                    .size(9.5)
                                                    .color(pal().text),
                                            );
                                        });
                                    });
                            }
                        });
                        ui.add_space(6.0);
                    }

                    // 2. Three responsive timed phase columns: EARLY | CORE | LATE
                    let early_steps: Vec<(usize, &BuildStep)> = build
                        .steps
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| s.phase == ItemPhase::Early)
                        .collect();
                    let core_steps: Vec<(usize, &BuildStep)> = build
                        .steps
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| s.phase == ItemPhase::Core)
                        .collect();
                    let late_steps: Vec<(usize, &BuildStep)> = build
                        .steps
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| s.phase == ItemPhase::Late)
                        .collect();

                    let col_gap = 6.0_f32;
                    let use_late_2x2 = late_steps.len() >= 3;
                    if avail_w >= 520.0 {
                        let usable_w = (avail_w - 2.0 * col_gap - 4.0).max(360.0);
                        let (early_w, core_w, late_w) = if use_late_2x2 && avail_w >= 560.0 {
                            let ew = (usable_w * 0.24).floor().max(110.0);
                            let cw = (usable_w * 0.26).floor().max(115.0);
                            let lw = (usable_w - ew - cw).floor().max(220.0);
                            (ew, cw, lw)
                        } else {
                            let eq = (usable_w / 3.0).floor().max(120.0);
                            (eq, eq, eq)
                        };
                        let cols_resp = ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = col_gap;
                            let r1 = ui
                                .vertical(|ui| {
                                    self.render_phase_column(
                                        ui,
                                        tr.phase_early,
                                        early_w,
                                        &early_steps,
                                        build.next_unowned_index,
                                        false,
                                        &mut clicked_variant,
                                    );
                                })
                                .response
                                .rect;
                            let r2 = ui
                                .vertical(|ui| {
                                    self.render_phase_column(
                                        ui,
                                        tr.phase_core,
                                        core_w,
                                        &core_steps,
                                        build.next_unowned_index,
                                        false,
                                        &mut clicked_variant,
                                    );
                                })
                                .response
                                .rect;
                            let _ = ui
                                .vertical(|ui| {
                                    self.render_phase_column(
                                        ui,
                                        tr.phase_late,
                                        late_w,
                                        &late_steps,
                                        build.next_unowned_index,
                                        use_late_2x2,
                                        &mut clicked_variant,
                                    );
                                })
                                .response
                                .rect;
                            (r1.right(), r2.right())
                        });
                        let col_rect = cols_resp.response.rect;
                        let (split_x1, split_x2) = cols_resp.inner;
                        let div_stroke = Stroke::new(
                            1.0_f32,
                            Color32::from_rgba_unmultiplied(
                                pal().line.r(),
                                pal().line.g(),
                                pal().line.b(),
                                120,
                            ),
                        );
                        for x in [split_x1 + col_gap * 0.5, split_x2 + col_gap * 0.5] {
                            ui.painter().line_segment(
                                [
                                    egui::pos2(x, col_rect.top() + 2.0),
                                    egui::pos2(x, col_rect.bottom() - 2.0),
                                ],
                                div_stroke,
                            );
                        }
                    } else if avail_w >= 340.0 {
                        let two_w = ((avail_w - col_gap - 4.0) / 2.0).floor().max(120.0);
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = col_gap;
                            self.render_phase_column(
                                ui,
                                tr.phase_early,
                                two_w,
                                &early_steps,
                                build.next_unowned_index,
                                false,
                                &mut clicked_variant,
                            );
                            self.render_phase_column(
                                ui,
                                tr.phase_core,
                                two_w,
                                &core_steps,
                                build.next_unowned_index,
                                false,
                                &mut clicked_variant,
                            );
                        });
                        ui.add_space(6.0);
                        self.render_phase_column(
                            ui,
                            tr.phase_late,
                            avail_w,
                            &late_steps,
                            build.next_unowned_index,
                            use_late_2x2,
                            &mut clicked_variant,
                        );
                    } else {
                        self.render_phase_column(
                            ui,
                            tr.phase_early,
                            avail_w,
                            &early_steps,
                            build.next_unowned_index,
                            false,
                            &mut clicked_variant,
                        );
                        ui.add_space(4.0);
                        self.render_phase_column(
                            ui,
                            tr.phase_core,
                            avail_w,
                            &core_steps,
                            build.next_unowned_index,
                            false,
                            &mut clicked_variant,
                        );
                        ui.add_space(4.0);
                        self.render_phase_column(
                            ui,
                            tr.phase_late,
                            avail_w,
                            &late_steps,
                            build.next_unowned_index,
                            use_late_2x2,
                            &mut clicked_variant,
                        );
                    }

                    ui.add_space(6.0);

                    // 3. Full-width bottom Optional / Counters section
                    self.render_optional_counters_section(ui, tr, &build.optional_items, avail_w);
                });
        });

        if switch_to_picks {
            self.session.toggle_post_draft_build_view();
        }
        if let Some(hid) = clicked_ally_hero {
            self.session.select_build_view_hero(hid);
        }
        if let Some((primary_id, var_id)) = clicked_variant {
            self.session
                .select_build_variant_for_item(primary_id, var_id);
        }

        BuildBarRenderOutput {
            card: card_rect,
            ally_role_buttons,
        }
    }
}
