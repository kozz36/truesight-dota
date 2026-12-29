//! The question about sending test data.

use super::support::run_test_ui;
use crate::gui::*;
use crate::session::{UiLanguage, load_ui_config_from_dir};
use std::path::PathBuf;

const SIZE: Vec2 = vec2(1180.0, 700.0);

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("truesight_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    /// An app that keeps its options in this folder and is past the quick guide.
    fn app(&self) -> TrueSightGuiApp {
        let mut session = AppSession::new().unwrap();
        session.enable_config_persistence_for_path(self.0.join("config.toml"));
        session.onboarding_dismissed = true;
        TrueSightGuiApp::new(session, None, None)
    }

    fn answer(&self) -> Option<bool> {
        load_ui_config_from_dir(&self.0).share_gsi
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn frame(app: &mut TrueSightGuiApp, ctx: &egui::Context, events: Vec<egui::Event>) -> Vec<Painted> {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, SIZE)),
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

type Painted = (String, Rect);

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
fn find(app: &mut TrueSightGuiApp, ctx: &egui::Context, text: &str) -> Option<Rect> {
    frame(app, ctx, Vec::new());
    frame(app, ctx, Vec::new());
    let texts = frame(app, ctx, Vec::new());
    texts
        .iter()
        .find(|(t, _)| t.contains(text))
        .map(|(_, rect)| *rect)
}

fn click(app: &mut TrueSightGuiApp, ctx: &egui::Context, pos: egui::Pos2) {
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

#[test]
fn the_question_is_asked_once_and_the_answer_is_remembered() {
    for (button, answer) in [("Yes, send test data", true), ("No, thanks", false)] {
        let folder = Folder::new(&format!("share_{answer}"));
        let (mut app, ctx) = (folder.app(), egui::Context::default());
        let button = find(&mut app, &ctx, button).expect("the question is on screen");
        assert_eq!(app.session.share_gsi, None, "asking is not agreeing");
        assert_eq!(folder.answer(), None);
        click(&mut app, &ctx, button.center());
        assert_eq!(app.session.share_gsi, Some(answer));
        assert_eq!(folder.answer(), Some(answer));
        assert!(find(&mut app, &ctx, "No, thanks").is_none());

        let (mut restarted, ctx) = (folder.app(), egui::Context::default());
        assert_eq!(restarted.session.share_gsi, Some(answer));
        assert!(find(&mut restarted, &ctx, "No, thanks").is_none());
    }
}

#[test]
fn escape_does_not_answer_and_the_quick_guide_goes_first() {
    let folder = Folder::new("share_escape");
    let (mut app, ctx) = (folder.app(), egui::Context::default());
    app.onboarding_open = true;
    assert!(find(&mut app, &ctx, "No, thanks").is_none());
    app.onboarding_open = false;
    let escape = egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    frame(&mut app, &ctx, vec![escape]);
    assert!(find(&mut app, &ctx, "No, thanks").is_some());
    assert_eq!(app.session.share_gsi, None);
}

#[test]
fn the_question_says_what_is_sent_in_every_language() {
    let folder = Folder::new("share_languages");
    for language in UiLanguage::ALL {
        let (mut app, ctx) = (folder.app(), egui::Context::default());
        app.session.ui_language = language;
        for text in ["Steam ID", "truesight-api.kozz.dev"] {
            let rect = find(&mut app, &ctx, text).unwrap_or_else(|| panic!("{language:?} {text}"));
            assert!(Rect::from_min_size(egui::Pos2::ZERO, SIZE).contains_rect(rect));
        }
    }
}

#[test]
fn the_options_have_a_switch_to_change_the_answer() {
    let folder = Folder::new("share_switch");
    let (mut app, ctx) = (folder.app(), egui::Context::default());
    app.session.set_share_gsi(true);
    app.options_open = true;
    let switch = find(&mut app, &ctx, "Send test data to the developers").unwrap();
    click(&mut app, &ctx, switch.center());
    assert_eq!(folder.answer(), Some(false));
}
