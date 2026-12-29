//! The question about sending test data.

use super::support::{OptionsFolder, WINDOW, click, find, frame};
use crate::gui::*;
use crate::session::UiLanguage;

#[test]
fn the_question_is_asked_once_and_the_answer_is_remembered() {
    for (button, answer) in [("Yes, send test data", true), ("No, thanks", false)] {
        let folder = OptionsFolder::new(&format!("share_{answer}"));
        let (mut app, ctx) = (folder.app(), egui::Context::default());
        let button = find(&mut app, &ctx, button).expect("the question is on screen");
        assert_eq!(app.session.share_gsi, None, "asking is not agreeing");
        assert_eq!(folder.config().share_gsi, None);
        click(&mut app, &ctx, button.center());
        assert_eq!(app.session.share_gsi, Some(answer));
        assert_eq!(folder.config().share_gsi, Some(answer));
        assert!(find(&mut app, &ctx, "No, thanks").is_none());

        let (mut restarted, ctx) = (folder.app(), egui::Context::default());
        assert_eq!(restarted.session.share_gsi, Some(answer));
        assert!(find(&mut restarted, &ctx, "No, thanks").is_none());
    }
}

#[test]
fn escape_does_not_answer_and_the_quick_guide_goes_first() {
    let folder = OptionsFolder::new("share_escape");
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
    let folder = OptionsFolder::new("share_languages");
    for language in UiLanguage::ALL {
        let (mut app, ctx) = (folder.app(), egui::Context::default());
        app.session.ui_language = language;
        for text in ["Steam ID", "truesight-api.kozz.dev"] {
            let rect = find(&mut app, &ctx, text).unwrap_or_else(|| panic!("{language:?} {text}"));
            assert!(Rect::from_min_size(egui::Pos2::ZERO, WINDOW).contains_rect(rect));
        }
    }
}

#[test]
fn the_options_have_a_switch_to_change_the_answer() {
    let folder = OptionsFolder::new("share_switch");
    let (mut app, ctx) = (folder.app(), egui::Context::default());
    app.session.set_share_gsi(true);
    app.options_open = true;
    let switch = find(&mut app, &ctx, "Send test data to the developers").unwrap();
    click(&mut app, &ctx, switch.center());
    assert_eq!(folder.config().share_gsi, Some(false));
}
