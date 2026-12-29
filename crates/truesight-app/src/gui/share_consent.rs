//! Asks once whether test data may be sent, and the switch to change the answer later.

use super::TrueSightGuiApp;
use super::i18n as t;
use super::skin::{display_font, pal};
use super::theme::hud_modal_frame;
use eframe::egui::{self, Align2, Button, Id, Label, RichText, Ui, vec2};

impl TrueSightGuiApp {
    /// Shows the question until it is answered, after the quick guide. Nothing is sent meanwhile.
    pub(super) fn render_share_question(&mut self, ctx: &egui::Context) {
        if self.onboarding_open || !self.session.needs_share_answer() {
            return;
        }
        let lang = self.session.ui_language;
        let screen = ctx.content_rect();
        let width = (screen.width() - 32.0).clamp(300.0, 440.0);
        let mut answer = None;
        let title = RichText::new(t::SHARE_TITLE.get(lang)).font(display_font(ctx, 15.0));
        let window = egui::Window::new(title)
            .id(Id::unique("truesight_share_question"))
            .collapsible(false)
            .resizable(false)
            .fade_in(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .constrain_to(screen)
            .frame(hud_modal_frame(ctx))
            .default_width(width)
            .max_width(width)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                for text in [
                    t::SHARE_INTRO,
                    t::SHARE_SENT,
                    t::SHARE_NOT_SENT,
                    t::SHARE_KEPT,
                ] {
                    let text = RichText::new(text.get(lang)).size(11.0).color(pal().text);
                    ui.add(Label::new(text).wrap());
                }
                // Both answers look the same: neither is the recommended one.
                ui.horizontal(|ui| {
                    for (share, label) in [(true, t::SHARE_YES), (false, t::SHARE_NO)] {
                        let label = RichText::new(label.get(lang)).size(11.0).strong();
                        if ui.add(Button::new(label.color(pal().text))).clicked() {
                            answer = Some(share);
                        }
                    }
                });
            });
        if let Some(window) = &window {
            let painter = ctx.layer_painter(window.response.layer_id);
            super::surfaces::paint_modal_gemstone_accents(&painter, window.response.rect);
        }
        if let Some(share) = answer {
            self.session.set_share_gsi(share);
            ctx.request_repaint();
        }
    }

    /// Switch of the options window.
    pub(super) fn render_share_toggle(&mut self, ui: &mut Ui) {
        let lang = self.session.ui_language;
        let mut share = self.session.share_gsi == Some(true);
        let label = RichText::new(t::SHARE_TOGGLE.get(lang)).size(9.5);
        let hover = [t::SHARE_SENT, t::SHARE_NOT_SENT, t::SHARE_KEPT].map(|text| text.get(lang));
        if ui
            .checkbox(&mut share, label.color(pal().text))
            .on_hover_text(hover.join("\n"))
            .changed()
        {
            self.session.set_share_gsi(share);
        }
    }
}
