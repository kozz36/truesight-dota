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

pub(super) const WINDOW: Vec2 = vec2(1180.0, 700.0);

/// A config folder that is deleted at the end of the test.
pub(super) struct OptionsFolder(std::path::PathBuf);

impl OptionsFolder {
    pub(super) fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("truesight_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    /// An app that keeps its options in this folder and is past the quick guide.
    pub(super) fn app(&self) -> TrueSightGuiApp {
        let mut session = AppSession::new().unwrap();
        session.enable_config_persistence_for_path(self.0.join("config.toml"));
        session.onboarding_dismissed = true;
        TrueSightGuiApp::new(session, None, None)
    }

    pub(super) fn config(&self) -> crate::session::UiConfig {
        crate::session::load_ui_config_from_dir(&self.0)
    }
}

impl Drop for OptionsFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(super) fn frame(
    app: &mut TrueSightGuiApp,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> Vec<Painted> {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, WINDOW)),
        events,
        ..Default::default()
    };
    let output = run_test_ui(ctx, input, |ui| {
        app.render_frame(ui);
    });
    let mut texts = Vec::new();
    for shape in &output.shapes {
        collect(&shape.shape, &mut texts);
    }
    texts
}

pub(super) type Painted = (String, Rect);

fn collect(shape: &egui::Shape, texts: &mut Vec<Painted>) {
    match shape {
        egui::Shape::Text(text) => {
            texts.push((text.galley.text().into(), text.visual_bounding_rect()));
        }
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, texts)),
        _ => {}
    }
}

/// Where a text containing `text` is once the layout has settled.
pub(super) fn find(app: &mut TrueSightGuiApp, ctx: &egui::Context, text: &str) -> Option<Rect> {
    frame(app, ctx, Vec::new());
    frame(app, ctx, Vec::new());
    let texts = frame(app, ctx, Vec::new());
    texts
        .iter()
        .find(|(t, _)| t.contains(text))
        .map(|(_, rect)| *rect)
}

pub(super) fn click(app: &mut TrueSightGuiApp, ctx: &egui::Context, pos: egui::Pos2) {
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    for event in [egui::Event::PointerMoved(pos), button(true), button(false)] {
        frame(app, ctx, vec![event]);
    }
}
