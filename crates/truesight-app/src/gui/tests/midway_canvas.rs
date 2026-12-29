//! Editor of the event overlay: what the user drags and clicks, and the pieces while playing.

use super::midway_panel::{FULL_TEAM, LEGION, OPEN_SIZE, collect, event_app, find};
use crate::gui::TrueSightGuiApp;
use crate::gui::midway_canvas::{Stage, control_id};
use crate::gui::midway_panel::item_id;
use crate::gui::overlay_raster::OverlayRasterizer;
use crate::session::MidwaySection::{self, *};
use crate::session::{MidwayFrame, MidwayLayout, OverlayGeometry, UiTheme};
use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use truesight_core::domain::ItemId;

const STAGE: Stage = Stage {
    origin: Pos2::new(1920.0, 0.0),
    size: egui::Vec2::new(1600.0, 900.0),
};

fn editor() -> TrueSightGuiApp {
    let mut app = event_app(&[LEGION]);
    app.session.overlay_mode = true;
    app.session.overlay_geometry = OverlayGeometry {
        x: STAGE.origin.x + 60.0,
        y: 320.0,
        width: 480.0,
        height: 300.0,
        click_through: false,
    };
    app.overlay_editing = true;
    app
}

#[test]
fn the_pencil_of_the_header_opens_the_editor() {
    let (mut app, ctx) = (event_app(&[LEGION]), egui::Context::default());
    app.session.overlay_mode = true;
    let mut pencil = Rect::NOTHING;
    let mut window = |app: &mut TrueSightGuiApp, events| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, OPEN_SIZE)),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            pencil = app.render_overlay_panel(ui).edit_button
        });
        output.textures_delta.clear();
        pencil.center()
    };
    window(&mut app, Vec::new());
    let at = window(&mut app, Vec::new());
    assert!(!app.midway_editing());
    window(&mut app, vec![Event::PointerMoved(at)]);
    window(&mut app, vec![button(at, true)]);
    window(&mut app, vec![button(at, false)]);
    assert!(app.midway_editing());
}

/// Visible texts of one frame of the editor.
fn frame(
    app: &mut TrueSightGuiApp,
    ctx: &egui::Context,
    events: Vec<Event>,
) -> Vec<(String, Rect)> {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, STAGE.size)),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| app.render_midway_editor(ui, STAGE, true));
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

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn click(app: &mut TrueSightGuiApp, ctx: &egui::Context, pos: Pos2) {
    frame(app, ctx, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(app, ctx, vec![button(pos, pressed)]);
    }
}

fn click_text(app: &mut TrueSightGuiApp, ctx: &egui::Context, text: &str) {
    let texts = settled(app, ctx);
    let at = find(&texts, text).unwrap_or_else(|| panic!("{text}: {texts:?}"));
    click(app, ctx, at.center());
}

fn drag(app: &mut TrueSightGuiApp, ctx: &egui::Context, from: Pos2, to: Pos2) {
    frame(app, ctx, vec![Event::PointerMoved(from)]);
    frame(app, ctx, vec![button(from, true)]);
    for step in 1..=6 {
        let at = from + (to - from) * (step as f32 / 6.0);
        frame(app, ctx, vec![Event::PointerMoved(at)]);
    }
    frame(app, ctx, vec![button(to, false)]);
    settled(app, ctx);
}

fn control(ctx: &egui::Context, what: &str, section: MidwaySection) -> Rect {
    let id = control_id(what, section);
    let found = ctx.read_response(id);
    found
        .unwrap_or_else(|| panic!("{what} of {section:?}"))
        .rect
}

/// Panel of `section` and how many panels there are.
fn panel(app: &TrueSightGuiApp, section: MidwaySection) -> (usize, usize) {
    let layout = &app.session.midway_layout;
    (layout.place(section).panel, layout.panels().len())
}

#[test]
fn a_dragged_section_leaves_the_panel_and_joins_beside_another() {
    let (mut app, ctx) = (editor(), egui::Context::default());
    settled(&mut app, &ctx);
    let from = control(&ctx, "section", Skills).center();
    drag(&mut app, &ctx, from, pos2(1200.0, 500.0));
    assert_eq!(panel(&app, Skills), (1, 2));
    let from = control(&ctx, "section", Items).left_center() + vec2(6.0, 0.0);
    drag(&mut app, &ctx, from, pos2(1000.0, 700.0));
    assert_eq!(panel(&app, Items), (2, 3));

    // Onto the right side of the skills: a new column in their panel.
    let skills = control(&ctx, "section", Skills);
    let from = control(&ctx, "section", Items).left_center() + vec2(6.0, 0.0);
    drag(&mut app, &ctx, from, skills.right_center() - vec2(4.0, 0.0));
    let (joined, count) = panel(&app, Items);
    assert_eq!(count, 2);
    let columns = &app.session.midway_layout.panels()[joined].columns;
    assert_eq!(*columns, [[Skills], [Items]]);
    assert!(find(&settled(&mut app, &ctx), "Move together").is_some());

    // Every change goes back, one at a time.
    click_text(&mut app, &ctx, "Undo");
    assert_eq!(panel(&app, Items).1, 3);
    click_text(&mut app, &ctx, "Undo");
    click_text(&mut app, &ctx, "Undo");
    assert_eq!(app.session.midway_layout, MidwayLayout::default());
}

#[test]
fn buttons_hide_turn_take_out_and_join_back() {
    let (mut app, ctx) = (editor(), egui::Context::default());
    settled(&mut app, &ctx);
    let press = |app: &mut TrueSightGuiApp, what, section| {
        settled(app, &ctx);
        click(app, &ctx, control(&ctx, what, section).center());
    };
    press(&mut app, "eye", Recipes);
    assert!(!app.session.midway_layout.is_shown(Recipes));
    settled(&mut app, &ctx);
    control(&ctx, "eye", Recipes);
    press(&mut app, "turn", Items);
    assert_ne!(app.session.midway_layout.items, Default::default());
    press(&mut app, "piece", Items);
    assert_eq!(panel(&app, Items), (1, 2));
    settled(&mut app, &ctx);
    let (piece, main) = (
        control(&ctx, "section", Items),
        app.session.overlay_geometry,
    );
    let main = Rect::from_min_size(pos2(60.0, main.y), vec2(main.width, main.height));
    assert!(
        !piece.intersects(main),
        "a piece taken out has its own place"
    );
    press(&mut app, "piece", Items);
    assert!(app.session.midway_layout.is_joined());
}

#[test]
fn each_piece_has_its_frame_and_one_button_sets_them_all() {
    let (mut app, ctx) = (editor(), egui::Context::default());
    click_text(&mut app, &ctx, "Separate all");
    let count = 1 + MidwaySection::ALL.len();
    assert_eq!(app.session.midway_layout.panels().len(), count);
    settled(&mut app, &ctx);
    let id = |panel: usize| egui::Id::unique(("midway_edit", "frame", panel));
    let frame_of = |app: &TrueSightGuiApp, at: usize| app.session.midway_layout.panels()[at].frame;
    for at in 0..count {
        let place = ctx.read_response(id(at)).expect("a button per piece").rect;
        click(&mut app, &ctx, place.center());
        assert_eq!(frame_of(&app, at), MidwayFrame::Thin, "piece {at}");
    }
    click_text(&mut app, &ctx, "None");
    let common = app.session.midway_layout.common_frame();
    assert_eq!(common, Some(MidwayFrame::Bare));
    click_text(&mut app, &ctx, "Join all");
    assert!(app.session.midway_layout.is_joined());
    click_text(&mut app, &ctx, "Reset");
    assert_eq!(app.session.midway_layout, MidwayLayout::default());
}

#[test]
fn separated_pieces_leave_free_what_the_app_reads() {
    let (mut app, ctx) = (editor(), egui::Context::default());
    settled(&mut app, &ctx);
    let from = control(&ctx, "section", Skills).center();
    let shop = find(&settled(&mut app, &ctx), "The app reads the shop here").copied();
    drag(&mut app, &ctx, from, shop.unwrap().center());
    let texts = settled(&mut app, &ctx);
    let shop = find(&texts, "The app reads the shop here").unwrap();
    assert!(!control(&ctx, "section", Skills).intersects(*shop));
}

#[test]
fn the_main_panel_moves_and_resizes_on_its_monitor() {
    let (mut app, ctx) = (editor(), egui::Context::default());
    let texts = settled(&mut app, &ctx);
    let title = find(&texts, "TRUESIGHT").unwrap().center();
    drag(&mut app, &ctx, title, title + vec2(300.0, 40.0));
    let geometry = app.session.overlay_geometry;
    assert_eq!((geometry.x, geometry.y), (STAGE.origin.x + 360.0, 360.0));
    let corner = egui::Id::unique(("midway_edit", "size", 0_usize));
    let corner = ctx.read_response(corner).unwrap().rect.center();
    drag(&mut app, &ctx, corner, corner + vec2(100.0, 0.0));
    let wider = app.session.overlay_geometry.width - geometry.width;
    assert!((80.0..=120.0).contains(&wider), "{wider}");
}

#[test]
fn done_escape_and_letting_clicks_through_close_the_editor() {
    let ctx = egui::Context::default();
    let mut app = editor();
    click_text(&mut app, &ctx, "Done");
    assert!(!app.midway_editing());
    let mut app = editor();
    let escape = Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    frame(&mut app, &ctx, vec![escape]);
    assert!(!app.midway_editing());
    let mut app = editor();
    assert!(app.midway_editing());
    app.session.overlay_geometry.click_through = true;
    assert!(!app.midway_editing());
}

/// Texts of the loose pieces, and the box around them.
fn playing(app: &TrueSightGuiApp, ctx: &egui::Context) -> (Vec<(String, Rect)>, Option<Rect>) {
    let mut around = None;
    let mut out = Vec::new();
    for _ in 0..2 {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let mut ui = ui.new_child(egui::UiBuilder::new());
            ui.set_clip_rect(Rect::EVERYTHING);
            let textures = &app.overlay_textures;
            around = app.midway_loose_pieces(&mut ui, Pos2::ZERO, STAGE.size, textures);
        });
        output.textures_delta.clear();
        out.clear();
        for clipped in &output.shapes {
            collect(&clipped.shape, clipped.clip_rect, &mut out);
        }
    }
    (out, around)
}

#[test]
fn while_playing_loose_pieces_show_only_what_has_something_to_say() {
    let (mut app, ctx) = (event_app(&FULL_TEAM), egui::Context::default());
    app.session.midway.as_mut().unwrap().focus(LEGION);
    assert_eq!(
        playing(&app, &ctx).1,
        None,
        "joined: nothing out of the window"
    );
    let mut layout = MidwayLayout::default();
    layout.take_out(NextHeroes, (900.0, 300.0));
    app.session.set_midway_layout(layout.clone());
    assert_eq!(playing(&app, &ctx).1, None, "the team is complete");

    let items = layout.take_out(Items, (1000.0, 600.0));
    layout.set_zoom(items, 1.5);
    app.session.set_midway_layout(layout);
    let (texts, around) = playing(&app, &ctx);
    let around = around.expect("the items");
    assert!((around.min - pos2(1000.0, 600.0)).length() < 2.0);
    assert!(texts.iter().all(|(_, rect)| around.contains_rect(*rect)));
    assert!(find(&texts, "BEST NEXT HERO").is_none());
    let first = truesight_adapters::midway::build(LEGION).unwrap().items[0];
    let icon = ctx.read_response(item_id(ItemId(first.0))).unwrap().rect;
    assert!(icon.width() > 50.0, "larger: {icon:?}");
}

/// Picture of an overlay drawn by `draw`, as `[b, g, r, a]` pixels.
fn picture(
    (ctx, raster): (&egui::Context, &mut OverlayRasterizer),
    size: egui::Vec2,
    mut draw: impl FnMut(&mut egui::Ui),
) -> Vec<u8> {
    raster.invalidate();
    let mut pixels = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, &mut draw);
        raster.apply_textures_delta(&mut out.textures_delta);
        let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
        if let Some(argb) = raster.rasterize_if_dirty(size.x as u32, size.y as u32, 1.0, &prims) {
            pixels = argb.to_vec();
        }
    }
    pixels
}

/// Writes `pixels` as a PNG when `TRUESIGHT_SHOTS` names a folder, to look at them.
fn shot(name: &str, size: egui::Vec2, pixels: &[u8]) {
    let Some(folder) = std::env::var_os("TRUESIGHT_SHOTS") else {
        return;
    };
    let path = std::path::Path::new(&folder).join(format!("{name}.png"));
    let file = std::fs::File::create(path).unwrap();
    let mut encoder = png::Encoder::new(file, size.x as u32, size.y as u32);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    let blend = |c: u8, under: u8, a: u8| {
        c.saturating_add((u32::from(under) * u32::from(255 - a) / 255) as u8)
    };
    let rgba: Vec<u8> = (pixels.as_chunks::<4>().0.iter())
        .flat_map(|[b, g, r, a]| {
            [
                blend(*r, 92, *a),
                blend(*g, 104, *a),
                blend(*b, 74, *a),
                255,
            ]
        })
        .collect();
    writer.write_image_data(&rgba).unwrap();
}

#[test]
fn the_frame_follows_the_pieces_in_every_theme_once_one_is_out() {
    for theme in UiTheme::ALL {
        let _guard = crate::gui::skin::activate(theme);
        let mut app = event_app(&FULL_TEAM);
        app.session.ui_theme = theme;
        app.session.midway.as_mut().unwrap().focus(LEGION);
        let ctx = egui::Context::default();
        crate::gui::skin::sync_skin(&ctx, theme);
        let alpha = |pixels: &[u8], at: Pos2| {
            pixels[(at.y as usize * OPEN_SIZE.x as usize + at.x as usize) * 4 + 3]
        };
        let mut raster = OverlayRasterizer::new();
        let mut window = |app: &mut TrueSightGuiApp| {
            let host = crate::gui::overlay_backend::OverlayHostMode::LayerShell;
            picture((&ctx, &mut raster), OPEN_SIZE, |ui| {
                let _ = app.render_overlay_panel_with_host(ui, host);
            })
        };
        // Below the two short sections at the left.
        let empty = pos2(70.0, OPEN_SIZE.y - 45.0);
        let joined = window(&mut app);
        shot(&format!("{theme:?}_joined"), OPEN_SIZE, &joined);
        assert!(alpha(&joined, empty) > 90, "{theme:?}: a rectangle");
        app.session.midway_layout.take_out(Recipes, (0.0, 0.0));
        let split = window(&mut app);
        shot(&format!("{theme:?}_split"), OPEN_SIZE, &split);
        assert_eq!(alpha(&split, empty), 0, "{theme:?}: nothing under the team");
        assert!(alpha(&split, pos2(70.0, 60.0)) > 90, "{theme:?}");
        app.session.midway_layout.set_frame(0, MidwayFrame::Bare);
        let bare = window(&mut app);
        assert_eq!(alpha(&bare, pos2(3.0, OPEN_SIZE.y * 0.2)), 0, "{theme:?}");
    }
}

#[test]
fn the_editor_and_the_pieces_paint_with_the_software_rasterizer() {
    let mut app = editor();
    app.session.midway.as_mut().unwrap().focus(LEGION);
    let _guard = crate::gui::skin::activate(app.session.effective_overlay_theme());
    let ctx = egui::Context::default();
    crate::gui::skin::sync_skin(&ctx, app.session.effective_overlay_theme());
    let mut raster = OverlayRasterizer::new();
    let pixels = picture((&ctx, &mut raster), STAGE.size, |ui| {
        app.render_midway_editor(ui, STAGE, true);
    });
    shot("editor_joined", STAGE.size, &pixels);
    assert!(pixels[3] > 90, "the game is dimmed");
    let layout = &mut app.session.midway_layout;
    layout.split_all(|_| (0.0, 0.0));
    layout.join_all();
    let items = layout.take_out(Items, (900.0, 300.0));
    let recipes = layout.take_out(Recipes, (0.0, 0.0));
    let beside = |column| crate::session::Dock::Beside {
        panel: items,
        column,
    };
    layout.join(recipes, beside(1));
    let skills = layout.take_out(Skills, (900.0, 640.0));
    layout.turn(Skills);
    layout.set_frame(skills, MidwayFrame::Thin);
    layout.turn(Items);
    let pixels = picture((&ctx, &mut raster), STAGE.size, |ui| {
        app.render_midway_editor(ui, STAGE, true);
    });
    shot("editor_split", STAGE.size, &pixels);
    let pixels = picture((&ctx, &mut raster), STAGE.size, |ui| {
        let textures = &app.overlay_textures;
        app.midway_loose_pieces(ui, Pos2::ZERO, STAGE.size, textures);
    });
    shot("playing", STAGE.size, &pixels);
    assert_eq!(pixels[3], 0, "the game shows");
}

#[test]
fn loose_pieces_are_told_again_to_let_clicks_through_after_editing() {
    let (mut app, ctx) = (event_app(&[LEGION]), egui::Context::default());
    app.session.overlay_mode = true;
    app.overlay_editing = false;
    app.session
        .midway_layout
        .take_out(MidwaySection::Items, (500.0, 500.0));
    let run = |app: &mut TrueSightGuiApp| {
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let ctx = ui.ctx().clone();
            app.step_midway_viewports(&ctx);
        });
        output.textures_delta.clear();
    };
    (0..5).for_each(|_| run(&mut app));
    assert_eq!(app.midway_editor.loose_frames, 3);
    // The editor replaces that window, so the next one is new.
    app.overlay_editing = true;
    run(&mut app);
    assert_eq!(app.midway_editor.loose_frames, 0);
}
