use super::appearance::{app, click, enter, frame};
use crate::gui::TrueSightGuiApp;
use crate::gui::effects::lens::{Bubbles, Lens};
use crate::gui::effects::spectre::Spectre;
use crate::gui::effects::{ambient, effects_active, paint_jewel_light};
use crate::gui::skin::activate;
use crate::session::UiTheme;
use eframe::egui::{self, Event, Mesh, Pos2, RawInput, Rect, Shape, pos2, vec2};
use std::sync::Arc;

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

#[test]
fn repeated_clicks_do_not_restart_the_flare_until_it_has_rested() {
    let (mut app, ctx) = (app(), egui::Context::default());
    let at = pos2(700.0, 880.0);
    let energy = |ctx: &egui::Context| ambient(ctx).expect("state").energy();
    click(&mut app, &ctx, 0.5, at);
    run(&mut app, &ctx, 0.54, 0.94);
    assert!(energy(&ctx) > 0.8);
    run(&mut app, &ctx, 0.94, 1.45);
    // Someone working in the app clicks about once a second.
    for i in 1..10 {
        let time = 0.5 + f64::from(i);
        click(&mut app, &ctx, time, at);
        run(&mut app, &ctx, time + 0.05, time + 0.95);
        if i >= 5 {
            assert_eq!(energy(&ctx), 0.0, "click {i} s after the flare");
        }
    }
    // Ignored clicks do not push the next flare further away.
    click(&mut app, &ctx, 10.6, at);
    run(&mut app, &ctx, 10.65, 11.05);
    assert!(energy(&ctx) > 0.8);
}

#[test]
fn only_gem_octarine_and_aghanim_jewels_shine() {
    for theme in UiTheme::ALL {
        let (mut app, ctx) = (app(), egui::Context::default());
        app.session.ui_theme = theme;
        run(&mut app, &ctx, 0.0, 0.2);
        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            let _theme = activate(theme);
            paint_jewel_light(ui, Rect::from_min_size(pos2(50.0, 50.0), vec2(92.0, 38.0)));
        });
        out.textures_delta.clear();
        let shapes: Vec<Shape> = out.shapes.into_iter().map(|s| s.shape).collect();
        let expected = matches!(theme, UiTheme::Gem | UiTheme::Octarine | UiTheme::Aghanim);
        assert_eq!(light(&shapes) > 0.0, expected, "{theme:?}");
    }
}

#[test]
fn rest_between_click_flares_follows_the_setting() {
    let (mut app, ctx) = (app(), egui::Context::default());
    let at = pos2(700.0, 880.0);
    let energy = |ctx: &egui::Context| ambient(ctx).expect("state").energy();
    app.session.click_rest_secs = 20;
    click(&mut app, &ctx, 0.5, at);
    run(&mut app, &ctx, 0.54, 11.0);
    click(&mut app, &ctx, 11.0, at);
    run(&mut app, &ctx, 11.05, 11.5);
    assert_eq!(energy(&ctx), 0.0, "20 s have not passed");
    // A shorter rest counts at once, from the last flare.
    app.session.click_rest_secs = 5;
    click(&mut app, &ctx, 11.6, at);
    run(&mut app, &ctx, 11.65, 12.05);
    assert!(energy(&ctx) > 0.8);
}

#[test]
fn bubbles_grow_towards_the_middle_of_a_card_and_not_at_its_edge() {
    // A tall card, a wide one and one too low for the full magnification.
    for size in [vec2(300.0, 420.0), vec2(900.0, 220.0), vec2(400.0, 70.0)] {
        let rect = Rect::from_min_size(pos2(40.0, 60.0), size);
        let radius = 20.0;
        let lens = Lens::new(rect);
        for edge in [
            rect.left_center(),
            rect.right_center(),
            rect.center_top(),
            rect.center_bottom(),
        ] {
            assert_eq!(lens.magnified(edge, radius), radius);
            let sizes: Vec<f32> = (0..=10)
                .map(|i| lens.magnified(edge.lerp(rect.center(), i as f32 / 10.0), radius))
                .collect();
            assert!(sizes.windows(2).all(|w| w[1] > w[0]), "{size:?}: {sizes:?}");
        }
        assert_eq!(lens.magnified(pos2(0.0, 0.0), radius), radius, "outside");
        let middle = lens.magnified(rect.center(), radius);
        if size.y > 200.0 {
            assert!(middle > radius * 2.0, "{size:?}: {middle}");
        }
    }
}

/// Meshes of the effects in a frame.
fn light_meshes(shapes: &[Shape]) -> Vec<Arc<Mesh>> {
    let mut found = Vec::new();
    for shape in shapes {
        match shape {
            Shape::Vec(v) => found.extend(light_meshes(v)),
            Shape::Mesh(m)
                if m.vertices
                    .iter()
                    .any(|v| v.color.a() == 0 && v.color.g() > 0) =>
            {
                found.push(m.clone());
            }
            _ => {}
        }
    }
    found
}

#[test]
fn moving_the_pointer_reuses_the_light_until_its_next_step() {
    for theme in UiTheme::ALL.into_iter().filter(|t| t.is_rendered()) {
        let (mut app, ctx) = (app(), egui::Context::default());
        app.session.ui_theme = theme;
        run(&mut app, &ctx, 0.0, 1.0);
        let moved = |x: f32| vec![Event::PointerMoved(pos2(x, 640.0))];
        let first = light_meshes(&frame(&mut app, &ctx, 1.05, moved(300.0)));
        let same = light_meshes(&frame(&mut app, &ctx, 1.06, moved(600.0)));
        let next = light_meshes(&frame(&mut app, &ctx, 1.11, moved(900.0)));
        assert!(!first.is_empty());
        let shared = |a: &[Arc<Mesh>], b: &[Arc<Mesh>]| {
            let known = |m: &&Arc<Mesh>| b.iter().any(|n| Arc::ptr_eq(m, n));
            a.iter().filter(known).count()
        };
        // The star over the main jewel is the only light drawn anew.
        assert!(shared(&first, &same) + 1 >= first.len(), "{theme:?}");
        assert_eq!(shared(&first, &next), 0, "{theme:?}");
    }
}

#[test]
fn a_click_pushes_the_bubbles_away_and_they_slow_down_again() {
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 900.0));
    let jewel = pos2(720.0, 90.0);
    let step = 1.0 / 60.0;
    let mut bubbles = Bubbles::new(screen);
    let mut clock = 0.0;
    // Fastest bubble over one step; those that come back from the other side do not count.
    let mut advance = |bubbles: &mut Bubbles, front: Option<(f32, f32)>| {
        let before = bubbles.positions();
        clock += step;
        bubbles.advance(step, clock, screen, jewel, front);
        let speeds = before.into_iter().zip(bubbles.positions()).map(|(a, b)| {
            assert!(b.y > screen.top() && b.y < screen.bottom(), "{b:?}");
            a.distance(b) / step
        });
        speeds.filter(|v| *v < 2000.0).fold(0.0, f32::max)
    };
    let calm = (0..120)
        .map(|_| advance(&mut bubbles, None))
        .fold(0.0, f32::max);
    assert!(calm > 15.0 && calm < 80.0, "{calm}");
    let pushed = (0..96)
        .map(|i| {
            let front = |i: f32| i * step / 1.6 * 1100.0;
            advance(&mut bubbles, Some((front(i as f32), front(i as f32 + 1.0))))
        })
        .fold(0.0, f32::max);
    assert!(pushed > calm * 4.0, "{calm} -> {pushed}");
    for _ in 0..360 {
        advance(&mut bubbles, None);
    }
    let later = advance(&mut bubbles, None);
    assert!(later < calm * 1.5, "{pushed} -> {later}");
}

#[test]
fn the_ghost_of_the_blade_runs_along_the_border_from_the_jewel_to_the_far_end() {
    let rect = Rect::from_min_size(pos2(340.0, 60.0), vec2(500.0, 330.0));
    let jewel = pos2(590.0, 70.0);
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 700.0));
    let lit = |since: f32| -> Vec<Pos2> {
        let mesh = Spectre::new(screen, jewel, since).around(rect);
        let lit = mesh.vertices.iter().filter(|v| v.color.g() > 40);
        lit.map(|v| v.pos).collect()
    };
    let mut lowest = rect.top();
    for i in 1..=80 {
        let points = lit(0.05 * i as f32);
        for p in &points {
            let depth = (p.x - rect.left())
                .min(rect.right() - p.x)
                .min(p.y - rect.top())
                .min(rect.bottom() - p.y);
            assert!(depth < 40.0, "{p:?} is not at the border");
        }
        let reached = points.iter().map(|p| p.y).fold(rect.top(), f32::max);
        if i <= 2 {
            assert!(
                !points.is_empty() && reached < rect.top() + 60.0,
                "{points:?}"
            );
        }
        lowest = lowest.max(reached);
    }
    assert!(lowest > rect.bottom() - 20.0, "{lowest}");
    assert!(lit(4.2).is_empty(), "gone before the flare ends");
}
