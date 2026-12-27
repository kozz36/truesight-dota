//! Helpers shared by the interface tests.

use crate::execute_command;
use crate::gui::*;
use eframe::egui::pos2;
use truesight_core::domain::Role;

pub(super) fn make_5v5_gui_session() -> AppSession {
    let mut session = AppSession::new().unwrap();
    assert!(execute_command(&mut session, "ally 1 faceless void").unwrap());
    assert!(execute_command(&mut session, "ally 2 crystal maiden").unwrap());
    assert!(execute_command(&mut session, "ally 3 shadow demon").unwrap());
    assert!(execute_command(&mut session, "ally 4 magnus").unwrap());
    assert!(execute_command(&mut session, "ally 5 jakiro").unwrap());
    assert!(execute_command(&mut session, "enemy 1 medusa").unwrap());
    assert!(execute_command(&mut session, "enemy 2 storm spirit").unwrap());
    assert!(execute_command(&mut session, "enemy 3 axe").unwrap());
    assert!(execute_command(&mut session, "enemy 4 tusk").unwrap());
    assert!(execute_command(&mut session, "enemy 5 witch doctor").unwrap());
    session.local_player_hero = session.draft.allies[2].map(|p| p.hero_id);
    session.draft.target_role = Role::Mid;
    session
}

pub(super) fn run_test_ui(
    ctx: &egui::Context,
    raw_input: egui::RawInput,
    run_ui: impl FnMut(&mut egui::Ui),
) -> egui::FullOutput {
    let mut output = ctx.run_ui(raw_input, run_ui);
    output.textures_delta.clear();
    output
}

pub(super) fn render_at_viewport_with_output(
    app: &mut TrueSightGuiApp,
    ctx: &egui::Context,
    viewport: Vec2,
) -> (LayoutRects, egui::FullOutput) {
    let raw_input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), viewport)),
        ..Default::default()
    };
    let mut layout = None;
    let mut last_output = None;
    for _ in 0..2 {
        let output = run_test_ui(ctx, raw_input.clone(), |ui| {
            layout = Some(app.render_frame(ui));
        });
        last_output = Some(output);
    }
    (
        layout.expect("layout rects captured"),
        last_output.expect("full output captured"),
    )
}

pub(super) fn render_at_viewport(
    app: &mut TrueSightGuiApp,
    ctx: &egui::Context,
    viewport: Vec2,
) -> LayoutRects {
    render_at_viewport_with_output(app, ctx, viewport).0
}

pub(super) fn collect_painted_texts(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
    match shape {
        egui::epaint::Shape::Text(text_shape) => {
            out.push(text_shape.galley.text().to_string());
        }
        egui::epaint::Shape::Vec(shapes) => {
            for inner in shapes {
                collect_painted_texts(inner, out);
            }
        }
        _ => {}
    }
}

pub(super) fn find_all_painted_text_rects(
    shape: &egui::epaint::Shape,
    target: &str,
    out: &mut Vec<Rect>,
) {
    match shape {
        egui::epaint::Shape::Text(ts) if ts.galley.text() == target => {
            out.push(ts.visual_bounding_rect());
        }
        egui::epaint::Shape::Vec(v) => {
            for s in v {
                find_all_painted_text_rects(s, target, out);
            }
        }
        _ => {}
    }
}
