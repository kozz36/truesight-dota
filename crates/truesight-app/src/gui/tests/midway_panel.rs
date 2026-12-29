//! The Midway of Madness overlay, driven through what the user sees and clicks.

use super::appearance::app;
use crate::gui::TrueSightGuiApp;
use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Rect, Shape, vec2};
use truesight_core::domain::{HeroId, ItemId, Side};
use truesight_core::ports::DraftEvent;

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
    assert!(icons.iter().all(|icon| icon.min.y >= sample.max.y));
    let inner = screen.shrink(6.0);
    assert!(
        icons.iter().all(|icon| inner.contains_rect(*icon)),
        "nothing is cut"
    );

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

const FULL_TEAM: [HeroId; 4] = [LEGION, MARCI, HeroId(155), HeroId(2)];

/// Clicks the pencil of the header.
fn click_pencil(app: &mut TrueSightGuiApp, ctx: &egui::Context) {
    let mut pencil = Rect::NOTHING;
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, OPEN_SIZE)),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            pencil = app.render_overlay_panel(ui).edit_button;
        });
        output.textures_delta.clear();
    }
    assert_ne!(pencil, Rect::NOTHING, "the pencil is in the header");
    click(app, ctx, pencil.center());
}

fn shop_event(items: [u16; 3]) -> DraftEvent {
    let offers = Some(items.map(|id| Some(ItemId(id))));
    DraftEvent::MidwayShopSeen { offers }
}

#[test]
fn the_pencil_opens_the_section_editor_and_locks_it_again() {
    let (mut app, ctx) = (event_app(&[LEGION]), egui::Context::default());
    click_pencil(&mut app, &ctx);
    let texts = settled(&mut app, &ctx);
    let names = ["Team", "Best next hero", "Your shop", "Items", "Skills"];
    let rows: Vec<Rect> = names
        .iter()
        .map(|name| *find(&texts, name).unwrap_or_else(|| panic!("{name}: {texts:?}")))
        .collect();
    assert!(rows.is_sorted_by(|a, b| a.max.y <= b.min.y));
    let screen = Rect::from_min_size(Pos2::ZERO, OPEN_SIZE);
    assert!(rows.iter().all(|row| screen.contains_rect(*row)));

    // The eye is left of the name and the arrows are at the right end of the row.
    click(&mut app, &ctx, rows[4].left_center() - vec2(18.0, 0.0));
    let skills = crate::session::MidwaySection::Skills;
    assert!(!app.session.midway_layout.is_shown(skills));
    let up = (0..OPEN_SIZE.x as i32).rev().find(|&x| {
        let before = app.session.midway_layout.position(skills);
        click(&mut app, &ctx, Pos2::new(x as f32, rows[4].center().y));
        app.session.midway_layout.position(skills) < before
    });
    assert!(up.is_some(), "an arrow moves the last section up");

    click_pencil(&mut app, &ctx);
    let texts = settled(&mut app, &ctx);
    assert!(find(&texts, "Best next hero").is_none());
    assert!(find(&texts, "BEST NEXT HERO").is_some());
    let first = truesight_adapters::midway::build(LEGION).unwrap().skills[0].0;
    let icon = ctx.read_response(crate::gui::midway_panel::skill_id(first));
    assert!(icon.is_none(), "skills are hidden");
}

#[test]
fn letting_clicks_through_ends_the_edition() {
    let (mut app, ctx) = (event_app(&[LEGION]), egui::Context::default());
    click_pencil(&mut app, &ctx);
    assert!(app.overlay_editing);
    app.session.overlay_geometry.click_through = true;
    settled(&mut app, &ctx);
    assert!(!app.overlay_editing);
}

#[test]
fn sections_follow_the_order_of_the_user() {
    use crate::session::MidwaySection::{Items, NextHeroes};
    let (mut app, ctx) = (event_app(&[LEGION]), egui::Context::default());
    let title = |app: &mut TrueSightGuiApp| {
        let texts = settled(app, &ctx);
        let winners = texts.iter().find(|(t, _)| t.contains("winners")).unwrap().1;
        find(&texts, "BEST NEXT HERO").unwrap().min.x < winners.min.x
    };
    assert!(title(&mut app), "suggestions start on the left");
    let mut layout = app.session.midway_layout;
    while layout.position(NextHeroes) < layout.position(Items) {
        layout.shift(NextHeroes, false);
    }
    app.session.set_midway_layout(layout);
    assert!(!title(&mut app), "and move to the right behind the items");
}

#[test]
fn the_open_shop_shows_how_many_winners_took_each_path() {
    let (mut app, ctx) = (event_app(&[]), egui::Context::default());
    app.session
        .apply_event(DraftEvent::LocalPlayerHeroDetected {
            hero_slug: "legion_commander".into(),
        });
    assert!(find(&settled(&mut app, &ctx), "YOUR SHOP").is_none());
    // Force Staff, Arcane Boots and Black King Bar.
    app.session.apply_event(shop_event([102, 180, 116]));
    let offers = app.session.midway_shop_offers().unwrap();
    let texts = settled(&mut app, &ctx);
    assert!(find(&texts, "YOUR SHOP").is_some());
    for (path, offer) in offers.iter().enumerate() {
        let icon = ctx.read_response(crate::gui::midway_panel::shop_id(path));
        let icon = icon.expect("an icon per path").rect;
        let share = format!("{}%", offer.share);
        let below =
            |rect: &Rect| rect.min.y >= icon.max.y - 2.0 && (rect.min.x - icon.min.x).abs() < 12.0;
        assert!(
            texts.iter().any(|(t, rect)| *t == share && below(rect)),
            "{share}"
        );
    }
}

#[test]
fn a_running_team_leaves_only_what_matters_on_screen() {
    let (mut app, ctx) = (event_app(&FULL_TEAM), egui::Context::default());
    app.session.midway.as_mut().unwrap().focus(LEGION);
    let texts = settled(&mut app, &ctx);
    assert!(
        !texts.iter().any(|(t, _)| t.contains("winners")),
        "{texts:?}"
    );
    assert!(find(&texts, &name(&app, LEGION)).is_none());
    let items = truesight_adapters::midway::build(LEGION).unwrap().items;
    let icons: Vec<Rect> = items
        .iter()
        .map(|(id, _)| crate::gui::midway_panel::item_id(ItemId(*id)))
        .map(|id| ctx.read_response(id).expect("item icon").rect)
        .collect();
    assert!(icons.is_sorted_by(|a, b| a.max.x < b.min.x && a.min.y == b.min.y));
}

/// Largo as the user's hero with `gold` and a Wind Lace.
fn shopping_app(gold: u32) -> TrueSightGuiApp {
    let mut app = event_app(&[]);
    app.session
        .apply_event(DraftEvent::LocalPlayerHeroDetected {
            hero_slug: "largo".into(),
        });
    app.session.apply_event(DraftEvent::InventoryUpdated {
        hero_slug: Some("largo".into()),
        item_slugs: vec!["wind_lace".into()],
    });
    app.session.apply_event(DraftEvent::MidwayRunSeen {
        run: Some(truesight_core::midway::MidwayRun {
            gold: Some(gold),
            skills: Vec::new(),
        }),
    });
    app
}

#[test]
fn the_next_purchase_says_what_is_missing_and_can_be_hidden() {
    use crate::session::MidwaySection;
    let ctx = egui::Context::default();
    let mut app = shopping_app(0);
    let left = app.session.midway_purchases()[0].left;
    let texts = settled(&mut app, &ctx);
    assert!(find(&texts, "NEXT PURCHASE").is_some(), "{texts:?}");
    assert!(find(&texts, &format!("{left} gold to go")).is_some());
    let first = crate::gui::midway_panel::purchase_id(0);
    let icon = ctx.read_response(first).expect("next item").rect;
    assert!(Rect::from_min_size(Pos2::ZERO, OPEN_SIZE).contains_rect(icon));

    let mut rich = shopping_app(left);
    let texts = settled(&mut rich, &ctx);
    assert!(find(&texts, &format!("{left}: you have the gold")).is_some());

    let mut layout = app.session.midway_layout;
    layout.toggle(MidwaySection::Purchases);
    app.session.set_midway_layout(layout);
    assert!(find(&settled(&mut app, &ctx), "NEXT PURCHASE").is_none());
}

#[test]
fn without_the_items_of_the_user_there_is_no_purchase_row() {
    let (mut app, ctx) = (event_app(&[LEGION]), egui::Context::default());
    assert!(find(&settled(&mut app, &ctx), "NEXT PURCHASE").is_none());
}
