//! Connection with Dota 2: which step is missing, its button, and a drawing of where Steam has the
//! launch option. Shown in the options window and in the first step of the quick guide.

use super::TrueSightGuiApp;
use super::appearance::choice_button;
use super::i18n as t;
use super::skin::pal;
use super::theme::{P_DIRE, P_GEM, P_NEUTRAL};
use crate::session::UiLanguage;
use eframe::egui::{
    self, Align2, Button, Color32, CornerRadius, FontId, Label, Rect, RichText, Sense, Stroke,
    StrokeKind, TextEdit, Ui, pos2, vec2,
};
use std::path::PathBuf;
use std::time::Duration;
use truesight_adapters::dota_setup::{GsiFile, LAUNCH_OPTION, LaunchOption};

const DRAWING_HEIGHT: f32 = 118.0;

fn step(ui: &mut Ui, color: Color32, text: &str) {
    ui.horizontal(|ui| {
        let (dot, _) = ui.allocate_exact_size(vec2(7.0, 7.0), Sense::hover());
        ui.painter().rect_filled(dot, 0.0, color);
        let text = RichText::new(text).size(10.5).color(pal().text);
        ui.add(Label::new(text).wrap());
    });
}

fn action(ui: &mut Ui, enabled: bool, text: &str) -> bool {
    let text = RichText::new(text).size(10.5).strong().color(pal().accent);
    ui.add_enabled(enabled, Button::new(text).fill(pal().plate))
        .clicked()
}

impl TrueSightGuiApp {
    fn dota_folder(&self) -> Option<PathBuf> {
        self.session.dota_folder.as_ref().map(PathBuf::from)
    }

    pub(super) fn check_dota_link(&mut self) {
        let account = self.session.cache_mgr.player_account_id;
        self.dota_link.check(self.dota_folder(), account);
    }

    /// Takes the result of the background check. Says once if the file is not right, after the guide
    /// and the first sync, whose message would cover it.
    pub(super) fn poll_dota_link(&mut self, ctx: &egui::Context) {
        self.dota_link.poll();
        if !self.dota_link_noticed
            && !self.onboarding_open
            && !self.session.is_syncing()
            && let Some(setup) = self.dota_link.setup()
        {
            self.dota_link_noticed = true;
            let notice = match setup.file {
                GsiFile::Different => Some(t::LINK_NOTICE_OLD),
                GsiFile::Missing => Some(t::LINK_NOTICE_MISSING),
                GsiFile::Current | GsiFile::NoDota => None,
            };
            if let Some(notice) = notice {
                self.status_banner = notice.get(self.session.ui_language).into();
            }
        }
        if self.dota_link.is_busy() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    /// Opens and closes the steps in the options window.
    pub(super) fn render_dota_link_button(&mut self, ui: &mut Ui) {
        let label = t::LINK_SECTION.get(self.session.ui_language);
        let open = self.dota_link_open || self.is_dota_link_broken();
        if ui.add(choice_button(label, open)).clicked() {
            self.dota_link_open = !self.dota_link_open;
        }
    }

    /// The steps take room in the options window only if one is missing or the user asks for them.
    pub(super) fn render_dota_link_section(&mut self, ui: &mut Ui) {
        if !self.dota_link_open && !self.is_dota_link_broken() {
            return;
        }
        self.render_dota_link_steps(ui);
        let idle = !self.dota_link.is_busy();
        let label = t::LINK_CHECK.get(self.session.ui_language);
        if action(ui, idle, label) {
            self.check_dota_link();
        }
    }

    pub(super) fn is_dota_link_broken(&self) -> bool {
        let setup = self.dota_link.setup().is_some_and(|setup| {
            setup.file != GsiFile::Current || setup.launch == LaunchOption::Absent
        });
        setup || self.gsi_port_taken || self.session.is_gsi_missing()
    }

    pub(super) fn render_dota_link_steps(&mut self, ui: &mut Ui) {
        let lang = self.session.ui_language;
        if let Some(setup) = self.dota_link.setup().cloned() {
            self.render_file_step(ui, lang, setup.file);
            let (color, text) = match setup.launch {
                LaunchOption::Present => (P_GEM, t::LINK_LAUNCH_OK),
                LaunchOption::Absent => (P_DIRE, t::LINK_LAUNCH_ABSENT),
                LaunchOption::Unknown => (P_NEUTRAL, t::LINK_LAUNCH_UNKNOWN),
            };
            step(ui, color, text.get(lang));
            if setup.launch != LaunchOption::Present {
                steam_drawing(ui, lang);
                if action(ui, true, t::LINK_COPY.get(lang)) {
                    ui.ctx().copy_text(LAUNCH_OPTION.into());
                    self.status_banner = t::LINK_COPIED.get(lang).into();
                }
            }
        } else {
            let text = RichText::new(t::LINK_CHECKING.get(lang)).size(10.5);
            ui.label(text.color(pal().muted));
        }
        let (color, text) = if self.gsi_port_taken {
            (P_DIRE, t::LINK_PORT_TAKEN)
        } else if self.session.has_gsi_data() {
            (P_GEM, t::LINK_DATA_OK)
        } else if self.session.is_gsi_missing() {
            (P_DIRE, t::LINK_DATA_NONE)
        } else {
            (P_NEUTRAL, t::LINK_DATA_WAITING)
        };
        step(ui, color, text.get(lang));
    }

    fn render_file_step(&mut self, ui: &mut Ui, lang: UiLanguage, file: GsiFile) {
        let (color, text) = match file {
            GsiFile::Current => (P_GEM, t::LINK_FILE_OK),
            GsiFile::Different => (P_DIRE, t::LINK_FILE_OLD),
            GsiFile::Missing => (P_DIRE, t::LINK_FILE_MISSING),
            GsiFile::NoDota => (P_DIRE, t::LINK_NO_DOTA),
        };
        step(ui, color, text.get(lang));
        let idle = !self.dota_link.is_busy();
        match file {
            GsiFile::Current => {}
            GsiFile::NoDota => {
                ui.horizontal(|ui| {
                    let field = TextEdit::singleline(&mut self.dota_folder_input)
                        .desired_width(ui.available_width() - 130.0)
                        .hint_text("steamapps/common/dota 2 beta");
                    ui.add(field);
                    if action(ui, idle, t::LINK_CHECK.get(lang)) {
                        let folder = self.dota_folder_input.clone();
                        self.session.set_dota_folder(&folder);
                        self.check_dota_link();
                    }
                });
            }
            GsiFile::Different | GsiFile::Missing => {
                let label = if file == GsiFile::Missing {
                    t::LINK_INSTALL
                } else {
                    t::LINK_UPDATE
                };
                if action(ui, idle, label.get(lang)) {
                    let account = self.session.cache_mgr.player_account_id;
                    self.dota_link.install(self.dota_folder(), account);
                    // Keeps the result in view once nothing is missing.
                    self.dota_link_open = true;
                }
            }
        }
        let result = match self.dota_link.installed() {
            Some(true) if file == GsiFile::Current => Some(t::LINK_INSTALLED),
            Some(false) if file != GsiFile::Current => Some(t::LINK_FAILED),
            _ => None,
        };
        if let Some(result) = result {
            let text = RichText::new(result.get(lang)).size(9.5);
            ui.add(Label::new(text.color(pal().bright)).wrap());
        }
    }
}

/// Two small pictures of Steam: the menu of the game and the field of its properties. Drawn, so
/// that they follow the language and the size of the window.
fn steam_drawing(ui: &mut Ui, lang: UiLanguage) {
    let size = vec2(ui.available_width(), DRAWING_HEIGHT);
    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter().with_clip_rect(area);
    let (window, bar) = (Color32::from_rgb(27, 40, 56), Color32::from_rgb(23, 29, 37));
    let (raised, field) = (Color32::from_rgb(61, 68, 80), Color32::from_rgb(50, 53, 60));
    let (text, dim) = (
        Color32::from_rgb(220, 222, 223),
        Color32::from_rgb(139, 146, 154),
    );
    let square = CornerRadius::same(2);
    // Shrinks a label that would not fit in `width`.
    let write = |at: egui::Pos2, anchor: Align2, label: &str, size: f32, width: f32, color| {
        let font = |size| FontId::proportional(size);
        let mut galley = painter.layout_no_wrap(label.into(), font(size), color);
        if galley.size().x > width {
            let fitted = size * width / galley.size().x;
            galley = painter.layout_no_wrap(label.into(), font(fitted), color);
        }
        let rect = anchor.anchor_size(at, galley.size());
        painter.galley(rect.min, galley, color);
    };
    let highlight = |rect: Rect| {
        let line = Stroke::new(1.5_f32, pal().accent);
        painter.rect_stroke(rect, square, line, StrokeKind::Outside);
    };
    let number = |at: egui::Pos2, text: &str| {
        painter.circle_filled(at, 7.0, pal().accent);
        let font = FontId::proportional(9.5);
        painter.text(at, Align2::CENTER_CENTER, text, font, pal().void);
    };

    let split = area.left() + area.width() * 0.4;
    let left = Rect::from_min_max(area.min, pos2(split - 4.0, area.bottom()));
    let right = Rect::from_min_max(pos2(split + 4.0, area.top()), area.max);
    for (panel, title) in [(left, t::STEAM_LIBRARY.get(lang)), (right, "Dota 2")] {
        painter.rect_filled(panel, square, window);
        let top = Rect::from_min_size(panel.min, vec2(panel.width(), 16.0));
        painter.rect_filled(top, square, bar);
        let at = top.left_center() + vec2(7.0, 0.0);
        write(
            at,
            Align2::LEFT_CENTER,
            title,
            8.5,
            panel.width() - 14.0,
            dim,
        );
    }

    // The library, with the game and its menu.
    let game = Rect::from_min_size(left.min + vec2(6.0, 24.0), vec2(left.width() - 12.0, 17.0));
    painter.rect_filled(game, square, raised);
    let icon = Rect::from_min_size(game.min + vec2(3.0, 3.0), vec2(11.0, 11.0));
    painter.rect_filled(icon, square, Color32::from_rgb(168, 42, 30));
    let at = icon.right_center() + vec2(5.0, 0.0);
    write(
        at,
        Align2::LEFT_CENTER,
        "Dota 2",
        9.5,
        game.width() - 24.0,
        text,
    );
    let menu = Rect::from_min_max(
        pos2(game.left() + 16.0, game.bottom() + 5.0),
        pos2(game.right(), game.bottom() + 45.0),
    );
    painter.rect_filled(menu, square, raised);
    for row in 0..2 {
        let start = menu.min + vec2(8.0, 8.0 + 10.0 * row as f32);
        let line = Rect::from_min_size(start, vec2(menu.width() * 0.45, 2.5));
        painter.rect_filled(line, 0.0, dim.gamma_multiply(0.5));
    }
    let entry = Rect::from_min_max(pos2(menu.left(), menu.bottom() - 15.0), menu.max);
    painter.rect_filled(entry, square, text);
    let at = entry.left_center() + vec2(8.0, 0.0);
    let label = t::STEAM_PROPERTIES.get(lang);
    write(
        at,
        Align2::LEFT_CENTER,
        label,
        9.0,
        entry.width() - 24.0,
        bar,
    );
    highlight(entry);
    number(entry.right_center() - vec2(9.0, 0.0), "1");
    let at = left.center_bottom() - vec2(0.0, 5.0);
    let label = t::STEAM_RIGHT_CLICK.get(lang);
    write(
        at,
        Align2::CENTER_BOTTOM,
        label,
        9.0,
        left.width() - 10.0,
        text,
    );

    // The properties, with the field of the launch options.
    let side = Rect::from_min_max(
        right.min + vec2(0.0, 16.0),
        pos2(right.left() + right.width() * 0.26, right.bottom()),
    );
    painter.rect_filled(side, 0.0, bar);
    let tab = Rect::from_min_size(side.min + vec2(3.0, 8.0), vec2(side.width() - 6.0, 16.0));
    painter.rect_filled(tab, square, raised);
    let label = t::STEAM_GENERAL.get(lang);
    write(
        tab.center(),
        Align2::CENTER_CENTER,
        label,
        9.0,
        tab.width() - 6.0,
        text,
    );
    let inner = Rect::from_min_max(
        pos2(side.right() + 10.0, side.top()),
        right.max - vec2(10.0, 0.0),
    );
    let at = inner.min + vec2(0.0, 12.0);
    let label = t::STEAM_LAUNCH.get(lang);
    write(at, Align2::LEFT_TOP, label, 9.5, inner.width(), text);
    let input = Rect::from_min_size(inner.min + vec2(0.0, 32.0), vec2(inner.width(), 20.0));
    painter.rect_filled(input, square, field);
    let at = input.left_center() + vec2(6.0, 0.0);
    write(
        at,
        Align2::LEFT_CENTER,
        LAUNCH_OPTION,
        10.0,
        input.width() - 28.0,
        text,
    );
    highlight(input);
    number(input.right_center() - vec2(10.0, 0.0), "2");
    let at = pos2(input.center().x, right.bottom() - 5.0);
    let label = t::STEAM_PASTE.get(lang);
    write(at, Align2::CENTER_BOTTOM, label, 9.0, inner.width(), text);
}
