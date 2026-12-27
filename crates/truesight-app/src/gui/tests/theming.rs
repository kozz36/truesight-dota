//! Rules that hold whatever themes the window and the overlay use.

use super::appearance::{app, click, enter, frame};
use crate::gui::effects::ambient;
use crate::gui::theme::Tone;
use crate::session::{OverlayTheme, UiTheme};
use eframe::egui::{self, Pos2, Rect, Shape, vec2};

#[test]
fn data_colours_are_equal_in_every_theme() {
    let colours = || [Tone::Good, Tone::Bad, Tone::Flat].map(|tone| tone.color());
    let base = colours();
    for theme in UiTheme::ALL {
        let _palette = crate::gui::skin::activate(theme);
        assert_eq!(colours(), base, "{theme:?}");
    }
}

#[test]
fn a_match_starting_during_a_click_flare_stops_the_light() {
    let (mut app, ctx) = (app(), egui::Context::default());
    for i in 0..3 {
        frame(&mut app, &ctx, f64::from(i) * 0.1, vec![]);
    }
    click(&mut app, &ctx, 1.0, Pos2::new(700.0, 450.0));
    assert!(ambient(&ctx).is_some_and(|a| a.energy() > 0.0));
    enter(&mut app, "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS");
    app.session.post_draft_view_override = Some(false);
    frame(&mut app, &ctx, 1.2, vec![]);
    assert!(ambient(&ctx).is_none());
}

/// Texts of a Sober overlay that shares the window's context, with their size and colour.
fn sober_overlay(app_theme: UiTheme, build: bool) -> Vec<String> {
    fn walk(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Text(t) => {
                let (size, job) = (t.galley.size(), &t.galley.job);
                let colour = job.sections.first().map(|s| s.format.color);
                out.push(format!(
                    "{:?} {:.2}x{:.2} {colour:?} {:?} {:?}",
                    t.galley.text(),
                    size.x,
                    size.y,
                    t.override_text_color,
                    t.fallback_color
                ));
            }
            Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let (mut app, ctx) = (app(), egui::Context::default());
    app.load_demo_5v5();
    app.session.ui_theme = app_theme;
    app.session.overlay_theme = OverlayTheme::Sober;
    app.session.post_draft_view_override = Some(build);
    for i in 0..3 {
        frame(&mut app, &ctx, f64::from(i) * 0.1, vec![]);
    }
    let mut out = Vec::new();
    for i in 0..3 {
        out.clear();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(420.0, 260.0))),
            time: Some(1.0 + f64::from(i) * 0.1),
            ..Default::default()
        };
        let mut full = ctx.run_ui(input, |ui| {
            let _ = app.render_overlay_panel(ui);
        });
        full.textures_delta.clear();
        full.shapes.iter().for_each(|s| walk(&s.shape, &mut out));
    }
    out
}

#[test]
fn a_sober_overlay_does_not_inherit_the_theme_of_the_window() {
    for build in [false, true] {
        let reference = sober_overlay(UiTheme::Sober, build);
        assert!(!reference.is_empty());
        for theme in [UiTheme::Gem, UiTheme::Aghanim] {
            assert_eq!(sober_overlay(theme, build), reference, "{theme:?}");
        }
    }
}
