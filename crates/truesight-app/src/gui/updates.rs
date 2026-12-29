//! Updates in the options window: channel, button and automatic updates.

use super::TrueSightGuiApp;
use super::appearance::{choice_button, section_label};
use super::i18n as t;
use super::skin::pal;
use super::theme::hud_modal_frame;
use crate::session::{UiLanguage, UpdateStatus};
use eframe::egui::{self, Align, Align2, Button, Id, Label, Layout, RichText, Stroke, Ui, vec2};
use std::time::{Duration, Instant};
use truesight_adapters::update::{UpdateChannel, UpdateError, Version};

fn with_version(phrase: t::Phrase, lang: UiLanguage, version: Version) -> String {
    phrase.get(lang).replace("{}", &version.to_string())
}

fn error_text(error: UpdateError) -> t::Phrase {
    match error {
        UpdateError::Network => t::UPDATE_NETWORK,
        UpdateError::Checksum => t::UPDATE_CHECKSUM,
        UpdateError::Folder => t::UPDATE_FOLDER,
        UpdateError::Broken => t::UPDATE_BROKEN,
        UpdateError::Unsupported => t::UPDATE_UNSUPPORTED,
    }
}

/// What the user answered to the notice of a new version, until the app closes.
#[derive(Default)]
pub(super) struct UpdateNotice {
    put_off: Option<Version>,
    accepted: bool,
}

impl TrueSightGuiApp {
    /// Follows the background job and, when allowed, starts the next automatic step.
    pub(super) fn poll_updates(&mut self, ctx: &egui::Context) {
        if self.updates.poll()
            && let UpdateStatus::Installed(version) = self.updates.status()
        {
            let lang = self.session.ui_language;
            self.status_banner = with_version(t::UPDATE_INSTALLED, lang, version);
        }
        // An installation must never compete with a match for the processor or the network. To look
        // for a version is one small request, and many people open the app with Dota 2 running.
        let closed = self
            .dota_watcher
            .as_ref()
            .is_some_and(|dota| !dota.is_running());
        let may_install = self.session.auto_update && closed;
        if may_install || self.session.announce_updates {
            let channel = self.session.active_update_channel();
            self.updates.advance(channel, Instant::now(), may_install);
            ctx.request_repaint_after(Duration::from_secs(60));
        }
        if self.updates.is_busy() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    pub(super) fn render_updates_section(&mut self, ui: &mut Ui) {
        let lang = self.session.ui_language;
        let small = |text: &str| RichText::new(text).size(9.5);
        ui.horizontal(|ui| {
            section_label(ui, t::UPDATES.get(lang));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let active = self.session.active_update_channel();
                for (channel, name, hover) in [
                    (UpdateChannel::Test, t::UPDATE_TEST, t::UPDATE_TEST_HOVER),
                    (
                        UpdateChannel::Official,
                        t::UPDATE_OFFICIAL,
                        t::UPDATE_OFFICIAL_HOVER,
                    ),
                ] {
                    let button = choice_button(name.get(lang), channel == active);
                    let chosen = ui.add(button).on_hover_text(hover.get(lang)).clicked();
                    if chosen && channel != active {
                        self.session.set_update_channel(channel);
                        self.updates.channel_changed();
                    }
                }
            });
        });
        self.render_update_step(ui, lang, None);
        let switch = |ui: &mut Ui, mut on: bool, name: t::Phrase, hover: t::Phrase| {
            let label = small(name.get(lang)).color(pal().text);
            let response = ui.checkbox(&mut on, label).on_hover_text(hover.get(lang));
            response.changed().then_some(on)
        };
        let announce = self.session.announce_updates;
        if let Some(on) = switch(ui, announce, t::UPDATE_ANNOUNCE, t::UPDATE_ANNOUNCE_HOVER) {
            self.session.set_announce_updates(on);
        }
        let auto = self.session.auto_update;
        if let Some(on) = switch(ui, auto, t::UPDATE_AUTO, t::UPDATE_AUTO_HOVER) {
            self.session.set_auto_update(on);
        }
    }

    /// Offers a new version in the main window, and follows it to the restart if it is accepted
    /// there. The options window and the questions of the first start go first.
    pub(super) fn render_update_notice(&mut self, ctx: &egui::Context) {
        let status = self.updates.status();
        let offered = match status {
            UpdateStatus::Available(version) => Some(version),
            _ => None,
        };
        let new = offered.is_some()
            && offered != self.update_notice.put_off
            && self.session.announce_updates
            && !self.session.auto_update;
        let accepted = self.update_notice.accepted
            && !matches!(status, UpdateStatus::Idle | UpdateStatus::UpToDate);
        let covered = self.options_open
            || self.onboarding_open
            || self.account_editor_open
            || self.session.needs_share_answer();
        if covered || !(new || accepted) {
            return;
        }
        let lang = self.session.ui_language;
        let area = egui::Area::new(Id::unique("truesight_update_notice"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -16.0))
            .order(egui::Order::Foreground);
        area.show(ctx, |ui| {
            let frame = hud_modal_frame(ctx).stroke(Stroke::new(1.5_f32, pal().accent));
            frame.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.set_max_width((ctx.content_rect().width() - 60.0).clamp(200.0, 380.0));
                if offered.is_some() {
                    let text = RichText::new(t::UPDATE_NEW.get(lang)).size(13.0).strong();
                    ui.add(Label::new(text.color(pal().bright)).wrap());
                }
                let mut later = false;
                if self.render_update_step(ui, lang, Some(&mut later)) {
                    self.update_notice.accepted = true;
                }
                if later {
                    self.update_notice = UpdateNotice {
                        put_off: offered.or(self.update_notice.put_off),
                        accepted: false,
                    };
                }
            });
        });
    }

    /// The main button is the next step: check, update or restart. Returns whether it was clicked.
    /// With `later`, a second button beside it reports there that the user puts it off.
    fn render_update_step(
        &mut self,
        ui: &mut Ui,
        lang: UiLanguage,
        later: Option<&mut bool>,
    ) -> bool {
        let status = self.updates.status();
        let check = || t::UPDATE_CHECK.get(lang).to_owned();
        let (button, note) = match status {
            UpdateStatus::Idle => (check(), None),
            UpdateStatus::Checking => (t::UPDATE_CHECKING.get(lang).into(), None),
            UpdateStatus::UpToDate => (check(), Some(t::UPDATE_NEWEST.get(lang).to_owned())),
            UpdateStatus::Available(version) => (with_version(t::UPDATE_TO, lang, version), None),
            UpdateStatus::Installing(version) => {
                (with_version(t::UPDATE_INSTALLING, lang, version), None)
            }
            UpdateStatus::Installed(version) => (
                t::UPDATE_RESTART.get(lang).into(),
                Some(with_version(t::UPDATE_INSTALLED, lang, version)),
            ),
            UpdateStatus::Failed(error) => (check(), Some(error_text(error).get(lang).into())),
        };
        let label = RichText::new(button)
            .size(10.5)
            .strong()
            .color(pal().accent);
        let button = Button::new(label).fill(pal().plate);
        let idle = !self.updates.is_busy();
        let clicked = ui
            .horizontal(|ui| {
                let clicked = ui.add_enabled(idle, button).clicked();
                if let Some(later) = later {
                    let text = RichText::new(t::UPDATE_LATER.get(lang)).size(10.5);
                    let button = Button::new(text.color(pal().text)).fill(pal().plate);
                    *later = idle && ui.add(button).clicked();
                }
                clicked
            })
            .inner;
        if clicked {
            match status {
                UpdateStatus::Available(version) => self.updates.install(version),
                UpdateStatus::Installed(_) => {
                    self.updates.request_restart();
                    ui.ctx()
                        .send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
                }
                _ => self.updates.check(self.session.active_update_channel()),
            }
            ui.ctx().request_repaint();
        }
        if let Some(note) = note {
            ui.add(Label::new(RichText::new(note).size(9.5).color(pal().text)).wrap());
        }
        clicked
    }
}
