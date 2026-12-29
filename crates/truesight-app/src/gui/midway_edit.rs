//! Edit mode of the event overlay, opened with the pencil: move and hide its sections.

use super::i18n as t;
use super::midway_panel::MidwayAction;
use super::overlay_icons::{paint_eye_icon, paint_move_icon};
use super::skin::{overlay_icon_button, pal};
use super::surfaces::overlay_scrim_label;
use super::theme::P_CYAN;
use crate::session::{MidwayLayout, MidwaySection, UiLanguage};
use eframe::egui::{Align, Layout, ScrollArea, Ui, vec2};

const fn title(section: MidwaySection) -> t::Phrase {
    match section {
        MidwaySection::Team => t::SECTION_TEAM,
        MidwaySection::NextHeroes => t::SECTION_NEXT,
        MidwaySection::Shop => t::SECTION_SHOP,
        MidwaySection::Purchases => t::SECTION_PURCHASES,
        MidwaySection::Items => t::SECTION_ITEMS,
        MidwaySection::Skills => t::SECTION_SKILLS,
    }
}

/// One row per section in display order: its name, show or hide, and up or down.
pub(super) fn render(ui: &mut Ui, layout: MidwayLayout, lang: UiLanguage) -> Option<MidwayAction> {
    let mut action = None;
    let last = layout.sections().len() - 1;
    ScrollArea::vertical()
        .id_salt("midway_edit")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (place, &(section, shown)) in layout.sections().iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let size = vec2(24.0, 20.0);
                    let hover = if shown { t::EDIT_HIDE } else { t::EDIT_SHOW };
                    let eye = overlay_icon_button(
                        ui,
                        size,
                        P_CYAN,
                        shown,
                        hover.get(lang),
                        |painter, rect, color| paint_eye_icon(painter, rect, color, shown),
                    );
                    if eye.clicked() {
                        action = Some(MidwayAction::Toggle(section));
                    }
                    let color = if shown { pal().bright } else { pal().muted };
                    overlay_scrim_label(ui, title(section).get(lang), 11.0, shown, color);
                    // Right to left, so down comes first. The ends keep an empty place.
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        for (up, hover, possible) in [
                            (false, t::EDIT_MOVE_DOWN, place < last),
                            (true, t::EDIT_MOVE_UP, place > 0),
                        ] {
                            if !possible {
                                ui.allocate_space(size);
                                continue;
                            }
                            let arrow = overlay_icon_button(
                                ui,
                                size,
                                P_CYAN,
                                false,
                                hover.get(lang),
                                |painter, rect, color| paint_move_icon(painter, rect, color, up),
                            );
                            if arrow.clicked() {
                                action = Some(MidwayAction::Shift(section, up));
                            }
                        }
                    });
                });
            }
        });
    action
}
