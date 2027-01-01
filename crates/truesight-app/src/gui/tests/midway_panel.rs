//! The Midway of Madness overlay, driven through what the user sees and clicks.

use super::appearance::app;
use crate::gui::TrueSightGuiApp;
use crate::session::MidwaySection;
use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Rect, Shape, vec2};
use truesight_core::domain::{HeroId, ItemId, Side};
use truesight_core::ports::DraftEvent;

pub(super) const LEGION: HeroId = HeroId(104);
pub(super) const MARCI: HeroId = HeroId(136);
pub(super) const OPEN_SIZE: egui::Vec2 = vec2(420.0, 260.0);

pub(super) fn event_app(team: &[HeroId]) -> TrueSightGuiApp {
    let mut app = app();
    app.session.set_midway_view(true);
    for hero in team {
        app.session.midway.as_mut().unwrap().add(*hero);
    }
    app
}

pub(super) fn collect(shape: &Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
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

pub(super) fn find<'a>(texts: &'a [(String, Rect)], text: &str) -> Option<&'a Rect> {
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
    assert!(find(&texts, "Open the Midway of Madness view now").is_some());
}

pub(super) const FULL_TEAM: [HeroId; 4] = [LEGION, MARCI, HeroId(155), HeroId(2)];

pub(super) fn shop_event(items: [u16; 3]) -> DraftEvent {
    let offers = Some(items.map(|id| Some(ItemId(id))));
    DraftEvent::MidwayShopSeen { offers }
}

#[test]
fn sections_follow_the_columns_of_the_user() {
    use crate::session::{Dock, MidwaySection::NextHeroes};
    let (mut app, ctx) = (event_app(&[LEGION]), egui::Context::default());
    let on_the_left = |app: &mut TrueSightGuiApp| {
        let texts = settled(app, &ctx);
        let winners = texts.iter().find(|(t, _)| t.contains("winners")).unwrap().1;
        find(&texts, "BEST NEXT HERO").unwrap().min.x < winners.min.x
    };
    assert!(on_the_left(&mut app), "suggestions start on the left");
    let mut layout = app.session.midway_layout.clone();
    let piece = layout.take_out(NextHeroes, (0.0, 0.0));
    let right = Dock::Beside {
        panel: 0,
        column: 2,
    };
    layout.join(piece, right);
    app.session.set_midway_layout(layout);
    assert!(!on_the_left(&mut app), "and move to the right");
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
    let row = |icons: &[Rect]| icons.is_sorted_by(|a, b| a.max.x < b.min.x && a.min.y == b.min.y);
    assert!(row(&icons[..4]) && row(&icons[4..]), "two rows of four");
    assert!(icons[4].min.y > icons[0].max.y);

    app.session.midway_layout.turn(MidwaySection::Items);
    settled(&mut app, &ctx);
    let icon = |at: usize| {
        let id = crate::gui::midway_panel::item_id(ItemId(items[at].0));
        ctx.read_response(id).map(|icon| icon.rect)
    };
    assert!(
        row(&[icon(0).unwrap(), icon(7).unwrap()]),
        "one row of eight"
    );
    app.session.midway_layout.turn(MidwaySection::Items);
    settled(&mut app, &ctx);
    assert!(
        icon(3).is_some() && icon(4).is_none(),
        "only the first four"
    );
}

#[test]
fn antiques_show_how_they_are_built_and_can_be_hidden() {
    let (mut app, ctx) = (event_app(&[LEGION]), egui::Context::default());
    let recipes = app.session.midway_recipes();
    assert_eq!(recipes.len(), 3);
    app.session.midway_layout.toggle(MidwaySection::NextHeroes);
    let texts = settled(&mut app, &ctx);
    assert!(find(&texts, "SECRET ITEMS").is_some(), "{texts:?}");
    for (place, recipe) in recipes.iter().enumerate() {
        assert!(find(&texts, &format!("{}%", recipe.share)).is_some());
        let id = crate::gui::midway_panel::recipe_id(place);
        assert!(ctx.read_response(id).is_some(), "an icon per antique");
    }
    // How many are shown is chosen in the editor, so nothing here looks like a button.
    assert!(find(&texts, "3").is_none(), "{texts:?}");
    app.session.midway_layout.toggle(MidwaySection::Recipes);
    let texts = settled(&mut app, &ctx);
    assert!(find(&texts, "SECRET ITEMS").is_none());
}

/// Largo as the user's hero with `gold` and a Wind Lace.
pub(super) fn shopping_app(gold: u32) -> TrueSightGuiApp {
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
fn the_next_purchases_are_numbered_with_their_share_and_missing_gold() {
    let ctx = egui::Context::default();
    let mut app = shopping_app(0);
    let steps = app.session.midway_purchases();
    let texts = settled(&mut app, &ctx);
    assert!(find(&texts, "NEXT PURCHASE").is_some(), "{texts:?}");
    let window = Rect::from_min_size(Pos2::ZERO, OPEN_SIZE);
    let mut last = f32::MIN;
    for (place, step) in steps.iter().take(3).enumerate() {
        let id = crate::gui::midway_panel::purchase_id(place);
        let icon = ctx.read_response(id).expect("an icon per purchase").rect;
        assert!(icon.top() > last, "one below the other");
        last = icon.bottom();
        let left = find(&texts, &step.left.to_string()).expect("missing gold");
        assert!(window.contains_rect(icon) && window.contains_rect(*left));
        assert!(left.left() > icon.right());
        // The joined panel has narrow columns, and the share still fits.
        let share = app.session.midway_item_share(step.item).unwrap();
        let shares = texts
            .iter()
            .filter(|(text, _)| *text == format!("{share}%"));
        let mut beside = shares.filter(|(_, rect)| rect.y_range().contains(left.center().y));
        assert!(beside.any(|(_, rect)| rect.left() > icon.right() && rect.right() <= left.left()));
        assert!(
            find(&texts, &(place + 1).to_string()).is_some(),
            "{texts:?}"
        );
    }
    let fourth = crate::gui::midway_panel::purchase_id(3);
    assert!(ctx.read_response(fourth).is_none());

    app.session.midway_layout.toggle(MidwaySection::Purchases);
    assert!(find(&settled(&mut app, &ctx), "NEXT PURCHASE").is_none());
}

#[test]
fn a_loose_piece_of_purchases_has_room_for_the_share_of_winners() {
    let (mut app, ctx) = (shopping_app(0), egui::Context::default());
    let steps = app.session.midway_purchases();
    let layout = &mut app.session.midway_layout;
    layout.take_out(MidwaySection::Purchases, (20.0, 20.0));
    let input = || egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
        ..Default::default()
    };
    let mut texts = Vec::new();
    for _ in 0..2 {
        let mut output = ctx.run_ui(input(), |ui| {
            app.midway_loose_pieces(ui, Pos2::ZERO, vec2(600.0, 400.0), &app.overlay_textures);
        });
        output.textures_delta.clear();
        texts.clear();
        for clipped in &output.shapes {
            collect(&clipped.shape, clipped.clip_rect, &mut texts);
        }
    }
    for step in steps.iter().take(3) {
        let share = app.session.midway_item_share(step.item).unwrap();
        let (share, left) = (format!("{share}%"), step.left.to_string());
        let share = find(&texts, &share).expect("share of winners");
        assert!(share.right() <= find(&texts, &left).unwrap().left());
    }
}

#[test]
fn a_single_purchase_says_what_is_missing() {
    let ctx = egui::Context::default();
    let mut app = shopping_app(0);
    app.session.midway_layout.turn(MidwaySection::Purchases);
    let left = app.session.midway_purchases()[0].left;
    let texts = settled(&mut app, &ctx);
    assert!(find(&texts, &format!("{left} gold to go")).is_some());
    let first = crate::gui::midway_panel::purchase_id(0);
    let icon = ctx.read_response(first).expect("next item").rect;
    assert!(Rect::from_min_size(Pos2::ZERO, OPEN_SIZE).contains_rect(icon));

    let mut rich = shopping_app(left);
    rich.session.midway_layout.turn(MidwaySection::Purchases);
    let texts = settled(&mut rich, &ctx);
    assert!(find(&texts, &format!("{left}: you have the gold")).is_some());
}

#[test]
fn without_the_items_of_the_user_there_is_no_purchase_row() {
    let (mut app, ctx) = (event_app(&[LEGION]), egui::Context::default());
    assert!(find(&settled(&mut app, &ctx), "NEXT PURCHASE").is_none());
}
