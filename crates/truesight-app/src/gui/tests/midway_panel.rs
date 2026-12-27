//! The Midway of Madness overlay, driven through what the user sees and clicks.

use super::appearance::app;
use crate::gui::TrueSightGuiApp;
use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Rect, Shape, vec2};
use truesight_core::domain::{HeroId, Side};

const LEGION: HeroId = HeroId(104);
const MARCI: HeroId = HeroId(136);
const OPEN_SIZE: egui::Vec2 = vec2(420.0, 260.0);

fn event_app(team: &[HeroId]) -> TrueSightGuiApp {
    let mut app = app();
    app.session.set_midway_view(true);
    for hero in team {
        app.session.midway.as_mut().unwrap().add(*hero);
    }
    app
}

fn collect(shape: &Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, clip, out)),
        Shape::Text(text) => {
            let rect = text.visual_bounding_rect();
            if clip.intersects(rect) {
                out.push((text.galley.text().to_owned(), rect));
            }
        }
        _ => {}
    }
}

/// Visible texts of one overlay frame.
fn frame(
    app: &mut TrueSightGuiApp,
    ctx: &egui::Context,
    events: Vec<Event>,
) -> Vec<(String, Rect)> {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, OPEN_SIZE)),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        let _ = app.render_overlay_panel(ui);
    });
    output.textures_delta.clear();
    let mut out = Vec::new();
    for clipped in &output.shapes {
        collect(&clipped.shape, clipped.clip_rect, &mut out);
    }
    out
}

fn settled(app: &mut TrueSightGuiApp, ctx: &egui::Context) -> Vec<(String, Rect)> {
    frame(app, ctx, Vec::new());
    frame(app, ctx, Vec::new())
}

fn click(app: &mut TrueSightGuiApp, ctx: &egui::Context, pos: Pos2) {
    frame(app, ctx, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        let button = Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(app, ctx, vec![button]);
    }
}

fn find<'a>(texts: &'a [(String, Rect)], text: &str) -> Option<&'a Rect> {
    texts.iter().find(|(t, _)| t == text).map(|(_, rect)| rect)
}

fn team(app: &TrueSightGuiApp) -> &[HeroId] {
    app.session.midway.as_ref().unwrap().team()
}

fn name(app: &TrueSightGuiApp, hero: HeroId) -> String {
    app.session.matrix.hero(hero).unwrap().display_name.clone()
}

#[test]
fn the_overlay_shows_the_event_instead_of_the_draft() {
    let (mut app, ctx) = (event_app(&[LEGION]), egui::Context::default());
    let win_rate = app.session.midway.as_ref().unwrap().win_rate();
    let texts = settled(&mut app, &ctx);
    assert!(find(&texts, "BEST NEXT HERO").is_some(), "{texts:?}");
    let rate = format!("{:.1}%", win_rate * 100.0);
    assert!(texts.iter().any(|(t, _)| t.contains(&rate)), "{texts:?}");
    assert!(find(&texts, "P1").is_none(), "no 5v5 role selector");

    app.session.set_midway_view(false);
    assert!(find(&settled(&mut app, &ctx), "P1").is_some());
}

#[test]
fn skills_are_icons_in_order_and_their_name_is_a_tooltip() {
    let (mut app, ctx) = (event_app(&[LEGION]), egui::Context::default());
    ctx.global_style_mut(|style| style.interaction.tooltip_delay = 0.0);
    let skills = truesight_adapters::midway::build(LEGION).unwrap().skills;
    let texts = settled(&mut app, &ctx);
    let icons: Vec<Rect> = skills
        .iter()
        .map(|(id, name)| {
            assert!(!texts.iter().any(|(t, _)| t.contains(name)), "{name}");
            let id = crate::gui::midway_panel::skill_id(*id);
            ctx.read_response(id).expect("skill icon").rect
        })
        .collect();
    assert!(icons.is_sorted_by(|a, b| a.max.x < b.min.x && a.width() == a.height()));
    let screen = Rect::from_min_size(Pos2::ZERO, OPEN_SIZE);
    let sample = texts.iter().find(|(t, _)| t.contains("winners")).unwrap().1;
    assert!(icons.iter().all(|icon| icon.max.y <= sample.min.y));
    assert!(screen.shrink(6.0).contains_rect(sample), "nothing is cut");

    frame(&mut app, &ctx, vec![Event::PointerMoved(icons[0].center())]);
    let shown = (0..3).any(|_| {
        let texts = settled(&mut app, &ctx);
        find(&texts, skills[0].1).is_some()
    });
    assert!(shown, "hovering an icon names the skill");
}

#[test]
fn clicking_a_suggestion_adds_the_hero_to_the_event_team_only() {
    let (mut app, ctx) = (event_app(&[LEGION]), egui::Context::default());
    let best = app.session.midway.as_ref().unwrap().recommendations()[0].hero_id;
    let label = name(&app, best);
    let at = *find(&settled(&mut app, &ctx), &label).expect("the best hero is listed");
    click(&mut app, &ctx, at.center());
    assert_eq!(team(&app), [LEGION, best]);
    assert!(app.session.draft.allies.iter().all(Option::is_none));
}

#[test]
fn a_team_portrait_shows_its_build_and_its_cross_removes_it() {
    let (mut app, ctx) = (event_app(&[LEGION, MARCI]), egui::Context::default());
    settled(&mut app, &ctx);
    let portrait = ctx
        .read_response(crate::gui::midway_panel::slot_id(LEGION))
        .expect("portrait")
        .rect;
    click(&mut app, &ctx, portrait.left_bottom() + vec2(6.0, -6.0));
    assert_eq!(app.session.midway.as_ref().unwrap().focused(), Some(LEGION));
    let cross = ctx
        .read_response(crate::gui::midway_panel::remove_id(LEGION))
        .expect("cross")
        .rect;
    click(&mut app, &ctx, cross.center());
    assert_eq!(team(&app), [MARCI]);
}

#[test]
fn the_overlay_reset_empties_the_event_team_and_keeps_the_draft() {
    let (mut app, ctx) = (event_app(&[LEGION]), egui::Context::default());
    app.session.set_slot_manual(Side::Allies, 0, HeroId(1));
    let mut button = Rect::NOTHING;
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, OPEN_SIZE)),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            button = app.render_overlay_panel(ui).reset_button;
        });
        output.textures_delta.clear();
    }
    click(&mut app, &ctx, button.center());
    assert!(team(&app).is_empty());
    assert!(app.session.draft.allies[0].is_some());
}

#[test]
fn a_full_team_gives_the_whole_width_to_the_build() {
    let heroes = [LEGION, MARCI, HeroId(155), HeroId(2)];
    let (mut app, ctx) = (event_app(&heroes), egui::Context::default());
    let texts = settled(&mut app, &ctx);
    assert!(find(&texts, "BEST NEXT HERO").is_none());
    let screen = Rect::from_min_size(Pos2::ZERO, OPEN_SIZE);
    for (text, rect) in &texts {
        assert!(
            screen.contains_rect(*rect),
            "{text} leaves the overlay: {rect:?}"
        );
    }
}

#[test]
fn settings_offer_the_event_view() {
    let (mut app, ctx) = (app(), egui::Context::default());
    app.options_open = true;
    let paint = |app: &mut TrueSightGuiApp| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 900.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let _ = app.render_frame(ui);
        });
        output.textures_delta.clear();
        let mut out = Vec::new();
        for clipped in &output.shapes {
            collect(&clipped.shape, clipped.clip_rect, &mut out);
        }
        out
    };
    paint(&mut app);
    let texts = paint(&mut app);
    assert!(find(&texts, "Midway of Madness event view").is_some());
}
