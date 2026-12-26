use super::TrueSightGuiApp;
use super::appearance_tests::{app, click, enter, frame};
use super::effects::{ambient, effects_active};
use crate::session::UiTheme;
use eframe::egui::{self, RawInput, Rect, Shape, pos2, vec2};

/// Total additive light painted in a frame.
fn light(shapes: &[Shape]) -> f64 {
    let vertex = |c: egui::Color32| f64::from(c.r()) + f64::from(c.g()) + f64::from(c.b());
    shapes
        .iter()
        .map(|s| match s {
            Shape::Vec(v) => light(v),
            Shape::Mesh(m) => m
                .vertices
                .iter()
                .filter(|v| v.color.a() == 0)
                .map(|v| vertex(v.color))
                .sum(),
            _ => 0.0,
        })
        .sum()
}

/// Runs frames 50 ms apart from `from` to `to` and returns the light of the last one.
fn run(app: &mut TrueSightGuiApp, ctx: &egui::Context, from: f64, to: f64) -> f64 {
    let steps = ((to - from) / 0.05).round() as usize;
    let mut last = 0.0;
    for i in 1..=steps {
        last = light(&frame(app, ctx, from + 0.05 * i as f64, vec![]));
    }
    last
}

#[test]
fn every_rendered_theme_glows_and_a_click_flares_up_then_fades() {
    for theme in UiTheme::ALL {
        let (mut app, ctx) = (app(), egui::Context::default());
        app.session.ui_theme = theme;
        let idle = run(&mut app, &ctx, 0.0, 0.5);
        if !theme.is_rendered() {
            assert_eq!(idle, 0.0, "{theme:?}");
            assert!(ambient(&ctx).is_none());
            continue;
        }
        assert!(idle > 0.0, "{theme:?} has no ambient light");
        click(&mut app, &ctx, 0.5, pos2(700.0, 880.0));
        let flare = run(&mut app, &ctx, 0.54, 0.94);
        assert!(flare > idle * 1.1, "{theme:?}: {idle} -> {flare}");
        let state = ambient(&ctx).expect("state");
        assert!(state.energy() > 0.8 && state.wave() > 0.5, "{state:?}");
        let after = run(&mut app, &ctx, 0.94, 5.6);
        let state = ambient(&ctx).expect("state");
        assert_eq!((state.energy(), state.wave()), (0.0, 0.0), "{theme:?}");
        assert!(after < flare, "{theme:?}: {flare} -> {after}");
    }
}

#[test]
fn light_never_runs_in_a_match_or_when_switched_off() {
    let (mut app, ctx) = (app(), egui::Context::default());
    assert!(run(&mut app, &ctx, 0.0, 0.2) > 0.0);
    for (i, state) in [
        "DOTA_GAMERULES_STATE_PRE_GAME",
        "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS",
    ]
    .into_iter()
    .enumerate()
    {
        enter(&mut app, state);
        // Showing the draft again during a match must not bring the effects back.
        app.session.post_draft_view_override = Some(false);
        assert!(!effects_active(&app.session));
        let at = 1.0 + i as f64;
        click(&mut app, &ctx, at, pos2(700.0, 880.0));
        assert_eq!(run(&mut app, &ctx, at + 0.1, at + 0.3), 0.0, "{state}");
    }
    enter(&mut app, "DOTA_GAMERULES_STATE_POST_GAME");
    assert!(run(&mut app, &ctx, 4.0, 4.2) > 0.0);
    app.session.ambient_effects = false;
    assert_eq!(run(&mut app, &ctx, 4.2, 4.4), 0.0);
}

#[test]
fn window_in_the_background_holds_its_light_without_asking_for_frames() {
    let (mut app, ctx) = (app(), egui::Context::default());
    let mut clocks = Vec::new();
    for i in 0..12 {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 900.0))),
            time: Some(f64::from(i) * 0.25),
            focused: false,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let _ = app.render_frame(ui);
        });
        out.textures_delta.clear();
        clocks.push(format!("{:?}", ambient(&ctx).map(|s| s.energy())));
        if i > 6 {
            let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            assert!(
                delay.as_millis() > 60,
                "background frame asked for {delay:?}"
            );
        }
    }
    clocks.dedup();
    assert_eq!(clocks.len(), 1);
}

#[test]
fn click_light_finishes_even_when_the_window_loses_focus() {
    let (mut app, ctx) = (app(), egui::Context::default());
    click(&mut app, &ctx, 0.1, pos2(700.0, 880.0));
    let mut peak = 0.0_f32;
    for i in 0..110 {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 900.0))),
            time: Some(0.2 + 0.05 * f64::from(i)),
            focused: false,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let _ = app.render_frame(ui);
        });
        out.textures_delta.clear();
        peak = peak.max(ambient(&ctx).expect("state").energy());
    }
    assert!(peak > 0.9, "{peak}");
    assert_eq!(ambient(&ctx).expect("state").energy(), 0.0);
}
