//! Theme fonts: installation in an `egui` context and lookup by the active palette.

use super::pal;
use crate::session::UiTheme;
use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontId};
use std::sync::Arc;

const DISPLAY_FAMILY: &str = "theme_display";
/// Default fonts under a name of their own, for a Sober overlay in the context of a themed window.
const PLAIN_FAMILY: &str = "plain";

/// Title and text fonts of `theme`, both cut by `assets/fonts/build_fonts.py`.
fn font_files(theme: UiTheme) -> Option<[&'static [u8]; 2]> {
    macro_rules! files {
        ($theme:literal) => {
            Some([
                include_bytes!(concat!("../../../assets/fonts/", $theme, "-title.ttf")),
                include_bytes!(concat!("../../../assets/fonts/", $theme, "-text.ttf")),
            ])
        };
    }
    match theme {
        UiTheme::Gem => files!("gem"),
        UiTheme::Bloodstone => files!("bloodstone"),
        UiTheme::Octarine => files!("octarine"),
        UiTheme::Aghanim => files!("aghanim"),
        UiTheme::Ethereal => files!("ethereal"),
        UiTheme::Aether => files!("aether"),
        UiTheme::Sober => None,
    }
}

/// Installs the fonts of `theme`. They become available on the next pass, as `egui` requires.
/// Glyphs a theme font lacks (Cyrillic in some) come from the default fonts.
pub(in crate::gui) fn install_fonts(ctx: &egui::Context, theme: UiTheme) {
    let mut fonts = FontDefinitions::default();
    let plain = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if let Some([_, text]) = font_files(theme) {
        add_font(&mut fonts, "theme_text", text);
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, "theme_text".to_owned());
        }
    }
    let mut display = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if let Some([title, _]) = font_files(theme) {
        add_font(&mut fonts, "theme_title", title);
        display.insert(0, "theme_title".to_owned());
    }
    fonts
        .families
        .insert(FontFamily::Name(DISPLAY_FAMILY.into()), display);
    fonts
        .families
        .insert(FontFamily::Name(PLAIN_FAMILY.into()), plain);
    ctx.set_fonts(fonts);
}

fn add_font(fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]) {
    let data = Arc::new(FontData::from_static(bytes));
    fonts.font_data.insert(name.to_owned(), data);
}

/// `text` in the title font of the active theme: card titles, hero names, medals and the score.
pub(in crate::gui) fn title_text(
    ui: &egui::Ui,
    text: impl Into<String>,
    size: f32,
) -> egui::RichText {
    egui::RichText::new(text).font(display_font(ui.ctx(), size))
}

/// Title font of the active theme; falls back to the body font until [`install_fonts`] takes effect.
pub(in crate::gui) fn display_font(ctx: &egui::Context, size: f32) -> FontId {
    if pal().theme.is_rendered() {
        family_or_body(ctx, DISPLAY_FAMILY, size)
    } else {
        text_font(ctx, size)
    }
}

/// Body font of the active theme, for text laid out by a painter instead of by a widget.
pub(in crate::gui) fn text_font(ctx: &egui::Context, size: f32) -> FontId {
    if pal().theme.is_rendered() {
        FontId::proportional(size)
    } else {
        family_or_body(ctx, PLAIN_FAMILY, size)
    }
}

fn family_or_body(ctx: &egui::Context, family: &'static str, size: f32) -> FontId {
    let family = FontFamily::Name(family.into());
    if ctx.fonts(|f| f.families().contains(&family)) {
        FontId::new(size, family)
    } else {
        FontId::proportional(size)
    }
}

/// Gives `ui` the widgets and fonts of the active palette when its context belongs to another theme.
pub(in crate::gui) fn apply_overlay_style(ui: &mut egui::Ui) {
    let family = text_font(ui.ctx(), 1.0).family;
    let style = ui.style_mut();
    style.visuals = super::visuals();
    for font in style.text_styles.values_mut() {
        if font.family == FontFamily::Proportional {
            font.family = family.clone();
        }
    }
}
