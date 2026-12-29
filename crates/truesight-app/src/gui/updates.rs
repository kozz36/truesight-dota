//! Updates in the options window: channel, button and automatic updates.

use super::TrueSightGuiApp;
use super::appearance::{choice_button, section_label};
use super::i18n as t;
use super::skin::pal;
use crate::session::{UiLanguage, UpdateStatus};
use eframe::egui::{self, Align, Button, Label, Layout, RichText, Ui};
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

impl TrueSightGuiApp {
    /// Follows the background job and, when allowed, starts the next automatic step.
    pub(super) fn poll_updates(&mut self, ctx: &egui::Context) {
        if self.updates.poll()
            && let UpdateStatus::Installed(version) = self.updates.status()
        {
            let lang = self.session.ui_language;
            self.status_banner = with_version(t::UPDATE_INSTALLED, lang, version);
        }
        // An update must never compete with a match for the processor or the network.
        let closed = self
            .dota_watcher
            .as_ref()
            .is_some_and(|dota| !dota.is_running());
        if self.session.auto_update && closed {
            let channel = self.session.active_update_channel();
            self.updates.advance(channel, Instant::now());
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
        self.render_update_step(ui, lang);
        let mut auto = self.session.auto_update;
        let label = small(t::UPDATE_AUTO.get(lang)).color(pal().text);
        if ui
            .checkbox(&mut auto, label)
            .on_hover_text(t::UPDATE_AUTO_HOVER.get(lang))
            .changed()
        {
            self.session.set_auto_update(auto);
        }
    }

    /// The only button is the next step: check, update or restart.
    fn render_update_step(&mut self, ui: &mut Ui, lang: UiLanguage) {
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
        if ui.add_enabled(!self.updates.is_busy(), button).clicked() {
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
    }
}
