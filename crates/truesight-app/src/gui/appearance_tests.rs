use super::appearance::effects_active;
use super::i18n::strings;
use super::skin::{activate, pal};
use super::theme::tone_for_user;
use super::{TrueSightGuiApp, theme};
use crate::AppSession;
use crate::session::{OverlayTheme, UiLanguage, UiTheme};
use eframe::egui::{self, Event, PointerButton, Pos2, RawInput, Rect, Shape, pos2, vec2};
use truesight_core::ports::DraftEvent;

const SCREEN: egui::Vec2 = vec2(1440.0, 900.0);

fn app() -> TrueSightGuiApp {
    let mut app = TrueSightGuiApp::new(AppSession::new().unwrap(), None, None);
    app.onboarding_open = false;
    app
}

fn frame(
    app: &mut TrueSightGuiApp,
    ctx: &egui::Context,
    time: f64,
    events: Vec<Event>,
) -> Vec<Shape> {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
        time: Some(time),
        events,
        ..Default::default()
    };
    let out = ctx.run_ui(input, |ui| {
        let _ = app.render_frame(ui);
    });
    let mut out = out;
    out.textures_delta.clear();
    out.shapes.into_iter().map(|s| s.shape).collect()
}

fn enter(app: &mut TrueSightGuiApp, state: &str) {
    app.session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: state.into(),
        game_time_secs: 600,
    });
}

fn text_pos(shapes: &[Shape], text: &str) -> Option<Pos2> {
    shapes.iter().find_map(|s| match s {
        Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.rect.center().to_vec2()),
        Shape::Vec(v) => text_pos(v, text),
        _ => None,
    })
}

fn click(app: &mut TrueSightGuiApp, ctx: &egui::Context, time: f64, pos: Pos2) {
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    frame(app, ctx, time, vec![Event::PointerMoved(pos)]);
    frame(app, ctx, time + 0.02, vec![button(true)]);
    frame(app, ctx, time + 0.04, vec![button(false)]);
}

fn card_centre(ctx: &egui::Context, theme: UiTheme) -> Pos2 {
    let card = ctx.read_response(super::appearance::theme_card_id(theme));
    card.expect("theme card").rect.center()
}

#[test]
fn every_theme_can_be_picked_and_loads_only_its_own_textures() {
    let (mut app, ctx) = (app(), egui::Context::default());
    app.options_open = true;
    let mut jewels = Vec::new();
    for (i, theme) in UiTheme::ALL.into_iter().rev().enumerate() {
        let at = i as f64;
        frame(&mut app, &ctx, at, vec![]);
        frame(&mut app, &ctx, at + 0.1, vec![]);
        let pos = card_centre(&ctx, theme);
        click(&mut app, &ctx, at + 0.2, pos);
        frame(&mut app, &ctx, at + 0.4, vec![]);
        assert_eq!(app.session.ui_theme, theme);
        let _guard = activate(theme);
        let skin = super::skin::skin(&ctx);
        assert_eq!(skin.is_some(), theme.is_rendered(), "{theme:?}");
        jewels.extend(skin.map(|s| s.jewel.size()));
        for other in UiTheme::ALL.into_iter().filter(|t| *t != theme) {
            let _guard = activate(other);
            assert!(
                super::skin::skin(&ctx).is_none(),
                "{other:?} still resident"
            );
        }
    }
    jewels.sort_unstable();
    jewels.dedup();
    assert_eq!(jewels.len(), 6, "each rendered theme has its own jewel");
}

#[test]
fn settings_pick_the_theme_live_in_every_language() {
    for lang in UiLanguage::ALL {
        let (mut app, ctx) = (app(), egui::Context::default());
        app.session.ui_language = lang;
        app.options_open = true;
        let tr = strings(lang);
        frame(&mut app, &ctx, 0.0, vec![]);
        let shapes = frame(&mut app, &ctx, 0.1, vec![]);
        assert!(
            text_pos(&shapes, tr.appearance_section).is_some(),
            "{lang:?}"
        );
        assert!(
            text_pos(&shapes, tr.overlay_theme_label).is_some(),
            "{lang:?}"
        );
        let sober = card_centre(&ctx, UiTheme::Sober);
        click(&mut app, &ctx, 0.2, sober);
        assert_eq!(app.session.ui_theme, UiTheme::Sober, "{lang:?}");
        assert_eq!(app.session.overlay_theme, OverlayTheme::SameAsApp);
        frame(&mut app, &ctx, 0.4, vec![]);
        assert_eq!(
            ctx.global_style().visuals.panel_fill,
            super::skin::palette_of(UiTheme::Sober).void,
            "{lang:?}: theme must apply without a restart"
        );
        assert_eq!(
            pal().theme,
            UiTheme::Gem,
            "the frame must restore the palette"
        );
    }
}

#[test]
fn overlay_theme_row_only_changes_the_overlay() {
    let (mut app, ctx) = (app(), egui::Context::default());
    app.session.overlay_theme = OverlayTheme::Sober;
    app.options_open = true;
    let same = strings(app.session.ui_language).overlay_theme_same;
    frame(&mut app, &ctx, 0.0, vec![]);
    let shapes = frame(&mut app, &ctx, 0.1, vec![]);
    let pos = text_pos(&shapes, same).expect("same-as-app button");
    click(&mut app, &ctx, 0.2, pos);
    assert_eq!(app.session.overlay_theme, OverlayTheme::SameAsApp);
    assert_eq!(app.session.ui_theme, UiTheme::Gem);
}

#[test]
fn verdict_word_and_signed_percent_are_shown_in_both_themes() {
    for theme in UiTheme::ALL {
        let (mut app, ctx) = (app(), egui::Context::default());
        app.session.ui_theme = theme;
        app.load_demo_5v5();
        app.picker_target = None;
        frame(&mut app, &ctx, 0.0, vec![]);
        let shapes = frame(&mut app, &ctx, 0.1, vec![]);
        let lead = app.session.evaluate_analysis().ally_win_probability * 100.0 - 50.0;
        let tr = strings(app.session.ui_language);
        let word = if lead > 0.0 {
            tr.favored_tag
        } else {
            tr.underdog_tag
        };
        let label = format!("{word} {}", theme::fmt_pct(lead));
        assert!(
            text_pos(&shapes, &label).is_some(),
            "{theme:?}: missing `{label}`"
        );
        let _guard = activate(theme);
        assert_ne!(tone_for_user(lead, 1.0).color(), pal().accent_deep);
    }
}

#[test]
fn click_light_fades_out_and_never_runs_in_a_match() {
    let light = |shapes: &[Shape]| {
        shapes
            .iter()
            .any(|s| matches!(s, Shape::Mesh(m) if m.vertices.len() == 16 && m.vertices[0].color.a() == 0 && m.vertices[0].color.g() > 0))
    };
    let pos = pos2(700.0, 880.0);
    let press = || {
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ]
    };
    let (mut app, ctx) = (app(), egui::Context::default());
    frame(&mut app, &ctx, 0.0, vec![]);
    assert!(light(&frame(&mut app, &ctx, 0.1, press())));
    assert!(light(&frame(&mut app, &ctx, 0.3, vec![])));
    assert!(!light(&frame(&mut app, &ctx, 0.9, vec![])));

    for state in [
        "DOTA_GAMERULES_STATE_PRE_GAME",
        "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS",
    ] {
        enter(&mut app, state);
        // Showing the draft again during a match must not bring the effects back.
        app.session.post_draft_view_override = Some(false);
        assert!(!effects_active(&app.session));
        assert!(!light(&frame(&mut app, &ctx, 1.0, press())), "{state}");
    }
    enter(&mut app, "DOTA_GAMERULES_STATE_POST_GAME");
    app.session.ambient_effects = false;
    assert!(!effects_active(&app.session));
    app.session.ambient_effects = true;
    app.session.ui_theme = UiTheme::Sober;
    assert!(!effects_active(&app.session));
}

#[test]
fn click_light_is_round_and_centred_on_the_pointer() {
    let pos = pos2(100.0, 80.0);
    let mesh = super::appearance::light_mesh(egui::TextureId::User(1), pos, 0.2);
    assert_eq!(mesh.calc_bounds().center(), pos);
    for v in &mesh.vertices {
        // Texture origin is the brightest texel and its far edges are transparent.
        let expected = pos2(
            if v.pos.x == pos.x { 0.0 } else { 1.0 },
            if v.pos.y == pos.y { 0.0 } else { 1.0 },
        );
        assert_eq!(v.uv, expected, "vertex {:?}", v.pos);
    }
}
