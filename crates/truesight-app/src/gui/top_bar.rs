use super::theme::*;
use super::{PickerTarget, TrueSightGuiApp};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, pos2, vec2,
};
use truesight_core::domain::{Bracket, Faction, Role, Side, TEAM_SIZE};

const TOP_BTN_H: f32 = 22.0;

pub(super) struct TopBarRenderOutput {
    pub(super) bar: Rect,
    pub(super) options_button: Rect,
    pub(super) info_button: Rect,
    pub(super) reset_button: Rect,
    pub(super) bracket_bar: Rect,
    pub(super) overlay_pass_unlock_button: Option<Rect>,
}

impl TrueSightGuiApp {
    fn vision_status_color(&self) -> Color32 {
        if self.session.vision_error {
            P_DIRE
        } else if self.session.vision_available {
            P_GEM
        } else {
            P_NEUTRAL
        }
    }

    pub(super) fn load_demo_5v5(&mut self) {
        self.session.reset_draft();
        self.drag_slot = None;
        let _ = crate::execute_command(&mut self.session, "ally 1 faceless void");
        let _ = crate::execute_command(&mut self.session, "ally 3 magnus");
        let _ = crate::execute_command(&mut self.session, "ally 4 shadow demon");
        let _ = crate::execute_command(&mut self.session, "ally 5 crystal maiden");
        let _ = crate::execute_command(&mut self.session, "enemy 1 medusa");
        let _ = crate::execute_command(&mut self.session, "enemy 2 storm spirit");
        let _ = crate::execute_command(&mut self.session, "enemy 3 axe");
        let _ = crate::execute_command(&mut self.session, "enemy 4 tusk");
        let _ = crate::execute_command(&mut self.session, "enemy 5 witch doctor");
        self.session.ally_locked_slots = [false; TEAM_SIZE];
        self.session.enemy_locked_slots = [false; TEAM_SIZE];
        self.session.draft.target_role = Role::Mid;
        self.picker_target = Some(PickerTarget::Slot(Side::Allies, 1));
        self.status_banner = "Loaded Demo 5v5 (Pos 2 Mid picking · 9/10 picked).".into();
    }

    fn render_brand_block(&self, ui: &mut egui::Ui, compact: bool) {
        if pal().theme == crate::session::UiTheme::Gem {
            let (rect, _) = ui.allocate_exact_size(
                if compact {
                    vec2(22.0, 18.0)
                } else {
                    vec2(30.0, 25.0)
                },
                Sense::hover(),
            );
            super::appearance::paint_jewel(ui, rect);
        }
        let title_sz = if compact { 13.0 } else { 14.0 };
        let title = super::skin::display_font(ui.ctx(), title_sz);
        ui.label(
            RichText::new("TRUE")
                .font(title.clone())
                .color(pal().bright),
        );
        ui.add_space(-6.0);
        ui.label(
            RichText::new("SIGHT")
                .font(title.clone())
                .color(pal().accent),
        );
        if !compact {
            ui.label(
                RichText::new("· DRAFT ORACLE")
                    .font(title)
                    .color(pal().bright),
            );
        }
    }

    fn render_faction_button(&mut self, ui: &mut egui::Ui, compact: bool) {
        let tr = super::i18n::strings(self.session.ui_language);
        let fac_col = match self.session.draft.ally_faction {
            Faction::Radiant => P_GEM,
            Faction::Dire => P_DIRE,
        };
        let label = format!(
            "{}: {}",
            tr.you_prefix,
            self.session.draft.ally_faction.label()
        );
        let fac_btn = egui::Button::new(
            RichText::new(label)
                .size(if compact { 10.0 } else { 10.5 })
                .strong()
                .color(fac_col),
        )
        .fill(pal().plate)
        .stroke(Stroke::new(1.0_f32, pal().accent_deep))
        .min_size(vec2(0.0, TOP_BTN_H));
        if ui
            .add(fac_btn)
            .on_hover_text(tr.toggle_faction_hover)
            .clicked()
        {
            self.session
                .set_ally_faction(self.session.draft.ally_faction.opposite());
        }
    }

    fn render_bracket_buttons(&mut self, ui: &mut egui::Ui, compact: bool, reverse: bool) -> Rect {
        ui.spacing_mut().item_spacing.x = 1.0;
        if compact {
            ui.spacing_mut().button_padding = vec2(3.5, 2.0);
        }
        let mut union_rect = Rect::NOTHING;
        let brackets: [Bracket; 8] = if reverse {
            let mut arr = Bracket::ALL;
            arr.reverse();
            arr
        } else {
            Bracket::ALL
        };
        for bracket in brackets {
            let is_on = self.session.draft.bracket == bracket;
            let btn = egui::Button::new(
                RichText::new(bracket.label())
                    .size(if compact { 9.5 } else { 10.5 })
                    .strong()
                    .color(if is_on { pal().void } else { pal().muted }),
            )
            .fill(if is_on { pal().accent } else { pal().plate })
            .stroke(Stroke::new(
                1.0_f32,
                if is_on { pal().accent } else { pal().line },
            ))
            .min_size(vec2(0.0, TOP_BTN_H));
            let resp = ui.add(btn);
            union_rect = if union_rect == Rect::NOTHING {
                resp.rect
            } else {
                union_rect.union(resp.rect)
            };
            if resp.clicked() {
                self.session.set_bracket(bracket);
            }
        }
        union_rect
    }

    fn render_options_button(&mut self, ui: &mut egui::Ui, compact: bool) -> Rect {
        let dot_col = self.vision_status_color();
        let active = self.options_open;
        let btn_w = if compact { 38.0 } else { 42.0 };
        let (rect, resp) = ui.allocate_exact_size(vec2(btn_w, TOP_BTN_H), Sense::click());
        let bg = if active {
            pal().accent
        } else if resp.hovered() {
            pal().raised
        } else {
            pal().plate
        };
        let border = if active || resp.hovered() {
            pal().accent
        } else {
            pal().line
        };
        let fg = if active { pal().void } else { pal().bright };

        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(2), bg);
        painter.rect_stroke(
            rect,
            CornerRadius::same(2),
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );

        // Paint status dot on the left and a crisp vector gear icon on the right (zero tofu glyphs).
        let dot_rect = Rect::from_center_size(
            pos2(
                rect.min.x + if compact { 9.0 } else { 10.0 },
                rect.center().y,
            ),
            vec2(6.0, 6.0),
        );
        painter.rect_filled(dot_rect, 0.0, if active { pal().void } else { dot_col });

        let gear_center = pos2(
            rect.max.x - if compact { 11.5 } else { 12.5 },
            rect.center().y,
        );
        let outer_r = if compact { 4.2 } else { 4.6 };
        let tooth_r = outer_r + 1.8;
        painter.circle_stroke(gear_center, outer_r, Stroke::new(1.4_f32, fg));
        for i in 0..8 {
            let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
            let (sin_a, cos_a) = angle.sin_cos();
            let p0 = pos2(
                gear_center.x + cos_a * (outer_r - 0.3),
                gear_center.y + sin_a * (outer_r - 0.3),
            );
            let p1 = pos2(
                gear_center.x + cos_a * tooth_r,
                gear_center.y + sin_a * tooth_r,
            );
            painter.line_segment([p0, p1], Stroke::new(1.4_f32, fg));
        }
        painter.circle_filled(gear_center, 1.7, fg);

        let resp = resp.on_hover_text(format!(
            "Open dev & telemetry options\nGSI · {}\nCapture · {}\n{}",
            self.session.last_gsi_state, self.session.vision_status, self.session.db_status
        ));
        if resp.clicked() {
            self.options_open = !self.options_open;
        }
        rect
    }

    fn render_info_button(&mut self, ui: &mut egui::Ui) -> Rect {
        let active = self.onboarding_open;
        let (rect, resp) = ui.allocate_exact_size(vec2(TOP_BTN_H, TOP_BTN_H), Sense::click());
        let bg = if active {
            pal().accent
        } else if resp.hovered() {
            pal().raised
        } else {
            pal().plate
        };
        let border = if active || resp.hovered() {
            pal().accent
        } else {
            pal().line
        };
        let fg = if active { pal().void } else { pal().bright };

        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(2), bg);
        painter.rect_stroke(
            rect,
            CornerRadius::same(2),
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "i",
            egui::FontId::proportional(12.0),
            fg,
        );

        let tr = super::i18n::strings(self.session.ui_language);
        let resp = resp.on_hover_text(tr.open_guide_hover);
        if resp.clicked() {
            self.onboarding_open = true;
            self.onboarding_step = 0;
        }
        rect
    }

    fn render_pass_unlock_button(&mut self, ui: &mut egui::Ui, compact: bool) -> Rect {
        let tr = super::i18n::strings(self.session.ui_language);
        let hk_label = self.session.pass_hotkey.format_label();
        let label = if compact {
            tr.top_bar_pass_unlock_compact.to_string()
        } else {
            super::i18n::with_hotkey_label(tr.top_bar_pass_unlock_btn, &hk_label)
        };
        let resp = ui
            .add(
                egui::Button::new(
                    RichText::new(label)
                        .size(if compact { 9.5 } else { 10.0 })
                        .strong()
                        .color(P_NEUTRAL),
                )
                .fill(pal().plate)
                .stroke(Stroke::new(1.0_f32, P_NEUTRAL))
                .min_size(vec2(0.0, TOP_BTN_H)),
            )
            .on_hover_text(super::i18n::with_hotkey_label(
                tr.top_bar_pass_unlock_hover,
                &hk_label,
            ));
        if resp.clicked() {
            self.set_overlay_click_through_live(ui.ctx(), false);
        }
        resp.rect
    }

    fn render_reset_button(&mut self, ui: &mut egui::Ui, _compact: bool) -> Rect {
        let tr = super::i18n::strings(self.session.ui_language);
        let (rect, resp) = ui.allocate_exact_size(vec2(TOP_BTN_H, TOP_BTN_H), Sense::click());
        let bg = if resp.hovered() {
            pal().raised
        } else {
            pal().plate
        };
        let border = if resp.hovered() {
            pal().accent
        } else {
            pal().line
        };
        let fg = if resp.hovered() {
            pal().accent
        } else {
            pal().bright
        };

        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(2), bg);
        painter.rect_stroke(
            rect,
            CornerRadius::same(2),
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        paint_reset_icon(painter, rect, fg);

        if resp.on_hover_text(tr.reset_hover).clicked() {
            self.reset_draft_ui();
        }
        rect
    }

    fn paint_top_bar_separator(ui: &mut egui::Ui) {
        let (sep_r, _) = ui.allocate_exact_size(vec2(1.0, 14.0), Sense::hover());
        ui.painter().line_segment(
            [sep_r.center_top(), sep_r.center_bottom()],
            Stroke::new(1.0_f32, pal().line),
        );
    }

    /// Renders the user-facing top bar and returns bounds for alignment verification.
    pub(super) fn render_top_bar(&mut self, ui: &mut egui::Ui) -> TopBarRenderOutput {
        let mut options_btn_rect = Rect::NOTHING;
        let mut info_btn_rect = Rect::NOTHING;
        let mut reset_btn_rect = Rect::NOTHING;
        let mut bracket_bar_rect = Rect::NOTHING;
        let mut overlay_pass_unlock_button = None;
        let show_pass_unlock =
            self.session.is_overlay_visible() && self.session.overlay_geometry.click_through;
        let bar_rect = hud_card(ui, |ui| {
            let avail_w = ui.available_width();
            let compact = avail_w < 1120.0;

            if avail_w >= 910.0 {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = if compact { 4.0 } else { 8.0 };
                    if compact {
                        ui.spacing_mut().button_padding = vec2(4.0, 2.0);
                    }
                    self.render_brand_block(ui, compact);
                    self.render_faction_button(ui, compact);

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = if compact { 4.0 } else { 6.0 };
                        reset_btn_rect = self.render_reset_button(ui, compact);
                        info_btn_rect = self.render_info_button(ui);
                        options_btn_rect = self.render_options_button(ui, compact);
                        if show_pass_unlock {
                            overlay_pass_unlock_button =
                                Some(self.render_pass_unlock_button(ui, compact));
                        }
                        ui.add_space(if compact { 2.0 } else { 6.0 });
                        Self::paint_top_bar_separator(ui);
                        ui.add_space(if compact { 2.0 } else { 6.0 });
                        bracket_bar_rect = self.render_bracket_buttons(ui, compact, true);
                    });
                });
            } else {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        self.render_brand_block(ui, true);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            reset_btn_rect = self.render_reset_button(ui, true);
                            info_btn_rect = self.render_info_button(ui);
                            options_btn_rect = self.render_options_button(ui, true);
                            if show_pass_unlock {
                                overlay_pass_unlock_button =
                                    Some(self.render_pass_unlock_button(ui, true));
                            }
                            Self::paint_top_bar_separator(ui);
                            self.render_faction_button(ui, true);
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        bracket_bar_rect = self.render_bracket_buttons(ui, true, false);
                    });
                });
            }
        });
        TopBarRenderOutput {
            bar: bar_rect,
            options_button: options_btn_rect,
            info_button: info_btn_rect,
            reset_button: reset_btn_rect,
            bracket_bar: bracket_bar_rect,
            overlay_pass_unlock_button,
        }
    }

    /// Renders the floating `OPTIONS` drawer holding dev/telemetry indicators and actions.
    ///
    /// Anchors top-right below the measured `top_bar` bottom (`top_bar_bottom_y`) so single- and
    /// two-row headers remain unobstructed; overlapping the upper draft row underneath while
    /// reviewing telemetry is intentional.
    pub(super) fn render_options_window(
        &mut self,
        ctx: &egui::Context,
        top_bar_bottom_y: f32,
    ) -> (
        Option<Rect>,
        Option<Rect>,
        Option<[Rect; crate::session::UiLanguage::COUNT]>,
    ) {
        if !self.options_open {
            return (None, None, None);
        }

        let tr = super::i18n::strings(self.session.ui_language);
        let mut close_window = !self.account_editor_open
            && !self.hotkey_recording
            && ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut demo_btn_rect = None;
        let mut lang_btn_rects: Option<[Rect; crate::session::UiLanguage::COUNT]> = None;

        let screen_w = ctx.content_rect().width();
        let max_opt_w = if screen_w < 700.0 {
            (screen_w - 24.0).clamp(240.0, 286.0)
        } else {
            (screen_w - 24.0).clamp(260.0, 370.0)
        };
        let anchor_y =
            (top_bar_bottom_y + 4.0).clamp(14.0, (ctx.content_rect().height() - 120.0).max(14.0));
        let resp = egui::Window::new(tr.options_window_title)
            .id(egui::Id::unique("truesight_options_window"))
            .collapsible(false)
            .resizable(false)
            .fade_in(false)
            .anchor(Align2::RIGHT_TOP, vec2(-12.0, anchor_y))
            .constrain_to(ctx.content_rect().shrink2(vec2(0.0, 1.0)))
            .frame(hud_modal_frame(ctx))
            .default_width(max_opt_w)
            .max_width(max_opt_w)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 2.5;
                ui.spacing_mut().interact_size.y = 15.0;

                // Short windows scroll the settings; the footer below always stays visible.
                let body_max_h = (ctx.content_rect().height() - anchor_y - 90.0).max(120.0);
                egui::ScrollArea::vertical()
                    .max_height(body_max_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(tr.language_label)
                                    .size(9.5)
                                    .strong()
                                    .color(pal().muted),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (clicked_lang, rects) = super::i18n::render_language_selector(
                                    ui,
                                    self.session.ui_language,
                                );
                                lang_btn_rects = Some(rects);
                                if let Some(lang) = clicked_lang {
                                    self.session.set_ui_language(lang);
                                }
                            });
                        });

                        self.render_appearance_section(ui);

                        ui.label(
                            RichText::new(tr.live_capture_section)
                                .size(9.5)
                                .strong()
                                .color(pal().muted),
                        );
                        egui::Frame::NONE
                            .fill(pal().plate)
                            .stroke(Stroke::new(1.0_f32, pal().line))
                            .inner_margin(Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (dot_r, _) =
                                        ui.allocate_exact_size(vec2(7.0, 7.0), Sense::hover());
                                    ui.painter().rect_filled(dot_r, 0.0, P_GEM);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!(
                                                "GSI · {}",
                                                self.session.last_gsi_state
                                            ))
                                            .size(10.5)
                                            .color(pal().text),
                                        )
                                        .wrap(),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    let (dot_r, _) =
                                        ui.allocate_exact_size(vec2(7.0, 7.0), Sense::hover());
                                    ui.painter().rect_filled(
                                        dot_r,
                                        0.0,
                                        self.vision_status_color(),
                                    );
                                    ui.label(
                                        RichText::new(&self.session.vision_status)
                                            .size(10.5)
                                            .strong()
                                            .color(pal().bright),
                                    );
                                });
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&self.session.vision_detail)
                                            .size(9.5)
                                            .color(pal().muted),
                                    )
                                    .wrap(),
                                );
                            });

                        ui.label(
                            RichText::new(tr.db_steam_section)
                                .size(9.5)
                                .strong()
                                .color(pal().muted),
                        );
                        egui::Frame::NONE
                            .fill(pal().plate)
                            .stroke(Stroke::new(1.0_f32, pal().line))
                            .inner_margin(Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&self.session.db_status)
                                            .size(10.5)
                                            .color(pal().text),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(1.0);
                                ui.horizontal(|ui| {
                                    let sync_label = if self.session.sync_in_flight {
                                        tr.syncing_btn
                                    } else {
                                        tr.sync_db_btn
                                    };
                                    if ui
                                        .add_enabled(
                                            !self.session.sync_in_flight,
                                            egui::Button::new(
                                                RichText::new(sync_label)
                                                    .size(10.5)
                                                    .strong()
                                                    .color(pal().bright),
                                            )
                                            .fill(pal().panel),
                                        )
                                        .clicked()
                                    {
                                        if self.session.start_background_sync(true) {
                                            self.status_banner =
                                                "Syncing OpenDota in background...".into();
                                        } else {
                                            self.status_banner =
                                                "Sync already in progress...".into();
                                        }
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(tr.steam_account_btn)
                                                    .size(10.5)
                                                    .color(pal().bright),
                                            )
                                            .fill(pal().panel),
                                        )
                                        .clicked()
                                    {
                                        self.account_editor_open = !self.account_editor_open;
                                        self.account_input = self
                                            .session
                                            .cache_mgr
                                            .player_account_id
                                            .map(|id| id.to_string())
                                            .unwrap_or_default();
                                    }
                                });
                                ui.add_space(1.0);
                                let now = truesight_adapters::sync::LocalCacheManager::now_unix();
                                let days_opt = self.session.stratz_token_days_remaining_at(now);
                                let expired = self.session.is_stratz_token_expired_at(now);
                                let (stratz_label, stratz_col) = if expired {
                                    (tr.stratz_expired.to_string(), super::theme::P_NEUTRAL)
                                } else if let Some(days) = days_opt {
                                    (
                                        format!("STRATZ · {days}{}", tr.stratz_connected_suffix),
                                        P_GEM,
                                    )
                                } else {
                                    (tr.stratz_optional.to_string(), pal().muted)
                                };
                                ui.label(RichText::new(stratz_label).size(9.5).color(stratz_col));
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(tr.connect_stratz_one_click_btn)
                                                    .size(10.0)
                                                    .strong()
                                                    .color(pal().accent),
                                            )
                                            .fill(pal().panel)
                                            .stroke(Stroke::new(1.0_f32, pal().accent_deep)),
                                        )
                                        .clicked()
                                    {
                                        self.start_stratz_one_click_connect(ctx);
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(tr.paste_token_btn)
                                                    .size(10.0)
                                                    .color(pal().bright),
                                            )
                                            .fill(pal().panel),
                                        )
                                        .clicked()
                                    {
                                        self.try_paste_stratz_token();
                                    }
                                });
                                self.render_stratz_pending_link_prompt(ui);
                                if self.stratz_paste_open {
                                    ui.add_space(2.0);
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(
                                                &mut self.stratz_token_input,
                                            )
                                            .desired_width(175.0)
                                            .hint_text(tr.paste_token_hint),
                                        );
                                        if ui.button(tr.save_btn).clicked() {
                                            let tok = self.stratz_token_input.clone();
                                            let now =
                                        truesight_adapters::sync::LocalCacheManager::now_unix();
                                            if self.apply_stratz_token_ui(&tok, now) {
                                                self.stratz_token_input.clear();
                                                self.stratz_paste_open = false;
                                            }
                                        }
                                    });
                                }
                            });

                        ui.horizontal(|ui| {
                            let overlay_lbl = if self.session.overlay_mode {
                                tr.compact_overlay_on
                            } else {
                                tr.compact_overlay_off
                            };
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(overlay_lbl).size(10.0).strong().color(
                                            if self.session.overlay_mode {
                                                pal().accent
                                            } else {
                                                pal().bright
                                            },
                                        ),
                                    )
                                    .fill(pal().plate)
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if self.session.overlay_mode {
                                            pal().accent
                                        } else {
                                            pal().line
                                        },
                                    )),
                                )
                                .on_hover_text(tr.compact_overlay_hover)
                                .clicked()
                            {
                                let next = !self.session.overlay_mode;
                                self.session.set_overlay_mode(next);
                            }

                            let ct_lbl = if self.session.overlay_geometry.click_through {
                                tr.click_through_on
                            } else {
                                tr.click_through_off
                            };
                            let hotkey_label = self.session.pass_hotkey.format_label();
                            let hotkey_info = self
                                .hotkey_listener
                                .as_ref()
                                .map(|h| h.status_label())
                                .unwrap_or_else(|| format!("{hotkey_label} (In-App)"));
                            let click_hover = format!(
                                "{}\n{}",
                                super::i18n::with_hotkey_label(
                                    tr.click_through_hover,
                                    &hotkey_label
                                ),
                                hotkey_info
                            );
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(ct_lbl).size(10.0).color(
                                        if self.session.overlay_geometry.click_through {
                                            P_NEUTRAL
                                        } else {
                                            pal().muted
                                        },
                                    ))
                                    .fill(pal().plate)
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if self.session.overlay_geometry.click_through {
                                            P_NEUTRAL
                                        } else {
                                            pal().line
                                        },
                                    )),
                                )
                                .on_hover_text(click_hover)
                                .clicked()
                            {
                                let next = !self.session.overlay_geometry.click_through;
                                self.set_overlay_click_through_live(ui.ctx(), next);
                            }
                        });

                        self.render_options_hotkey_card(ui, ctx, tr);

                        ui.horizontal(|ui| {
                            let mut opacity_pct =
                                (self.session.overlay_opacity * 100.0).round() as i32;
                            ui.label(
                                RichText::new(tr.overlay_opacity_label)
                                    .size(9.5)
                                    .strong()
                                    .color(pal().muted),
                            );
                            let slider_resp = ui
                                .add(
                                    egui::Slider::new(&mut opacity_pct, 35..=95)
                                        .show_value(false)
                                        .trailing_fill(true),
                                )
                                .on_hover_text(tr.overlay_opacity_hover);
                            ui.label(
                                RichText::new(format!("{opacity_pct}%"))
                                    .size(9.5)
                                    .strong()
                                    .color(pal().accent),
                            );
                            if slider_resp.changed() {
                                self.session.set_overlay_opacity(opacity_pct as f32 / 100.0);
                                #[cfg(target_os = "linux")]
                                self.overlay_rasterizer.invalidate();
                                ctx.request_repaint();
                                ctx.request_repaint_of(egui::ViewportId::from_hash_of(
                                    "truesight_compact_overlay",
                                ));
                            }
                        });

                        self.render_overlay_theme_row(ui);

                        let mut auto_overlay = self.session.auto_overlay_with_dota;
                        if ui
                            .checkbox(
                                &mut auto_overlay,
                                RichText::new(tr.auto_overlay_label)
                                    .size(9.5)
                                    .color(pal().text),
                            )
                            .on_hover_text(tr.auto_overlay_hover)
                            .changed()
                        {
                            self.session.set_auto_overlay_with_dota(auto_overlay);
                        }
                    });

                ui.horizontal(|ui| {
                    let demo_resp = ui.add(
                        egui::Button::new(
                            RichText::new(tr.demo_5v5_btn)
                                .size(10.5)
                                .strong()
                                .color(pal().accent),
                        )
                        .fill(pal().plate)
                        .stroke(Stroke::new(1.0_f32, pal().accent_deep)),
                    );
                    demo_btn_rect = Some(demo_resp.rect);
                    if demo_resp.clicked() {
                        self.load_demo_5v5();
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(tr.close_btn).clicked() {
                            close_window = true;
                        }
                        ui.label(
                            RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                .size(9.5)
                                .color(pal().muted),
                        )
                        .on_hover_text(format!("TrueSight Dota v{}", env!("CARGO_PKG_VERSION")));
                    });
                });
            });

        if close_window {
            self.options_open = false;
            self.hotkey_recording = false;
        }
        let win_rect = resp.as_ref().map(|r| r.response.rect);
        if let Some(r) = &resp {
            let painter = ctx.layer_painter(r.response.layer_id);
            super::surfaces::paint_modal_gemstone_accents(&painter, r.response.rect);
        }
        (win_rect, demo_btn_rect, lang_btn_rects)
    }
}

/// Builds the desktop viewport configuration with low-resolution bounds, Wayland `app_id`, and the Gem icon.
/// Keeps the native minimum independent of `MIN_UNSCROLLED_*` so 150% DPI scaling on 1280x720 displays
/// (`640*1.5 = 960`, `440*1.5 = 660`) fits comfortably within the physical screen work area.
pub(crate) fn build_viewport_builder() -> egui::ViewportBuilder {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1180.0, 700.0])
        .with_min_inner_size([640.0, 440.0])
        .with_app_id("truesight-dota")
        .with_title("TrueSight Dota — 5v5 Live Draft Oracle");
    if let Some(icon) = super::theme::build_gem_window_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    viewport
}
