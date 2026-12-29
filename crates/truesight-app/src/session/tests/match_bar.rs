//! The phase of the game when Dota 2 sends no data and only the screen tells it.

use crate::AppSession;
use truesight_core::domain::{HeroId, Side};
use truesight_core::ports::DraftEvent;

fn bar(playing: bool) -> DraftEvent {
    DraftEvent::TopBarSeen { playing }
}

fn state(name: &str) -> DraftEvent {
    DraftEvent::GameRulesStateChanged {
        state_name: format!("DOTA_GAMERULES_STATE_{name}"),
        game_time_secs: 0,
    }
}

#[test]
fn without_gsi_the_top_bar_moves_the_panel_to_the_build_and_back() {
    let mut session = AppSession::new().unwrap();
    let pick = DraftEvent::PickDetected {
        side: Side::Allies,
        slot: 0,
        hero_id: HeroId(71),
        role: None,
    };
    session.apply_vision_events(vec![bar(true), pick]);
    assert!(session.is_match_running() && session.is_post_draft_build_view());
    assert!(session.is_gsi_missing());
    assert!(
        session
            .draft
            .allies
            .iter()
            .flatten()
            .any(|p| p.hero_id == HeroId(71))
    );
    session.toggle_post_draft_build_view();
    assert!(!session.is_post_draft_build_view(), "the user decides");
    session.toggle_post_draft_build_view();
    session.apply_vision_events(vec![bar(false)]);
    assert!(!session.is_match_running() && !session.is_gsi_missing());
}

#[test]
fn gsi_decides_as_soon_as_it_reports() {
    let mut session = AppSession::new().unwrap();
    session.apply_vision_events(vec![bar(true)]);
    session.apply_event(state("HERO_SELECTION"));
    session.apply_vision_events(vec![bar(true)]);
    assert!(!session.is_match_running() && !session.is_gsi_missing());
    session.apply_event(state("GAME_IN_PROGRESS"));
    session.apply_vision_events(vec![bar(false)]);
    assert!(session.is_match_running());
}

#[test]
fn a_new_draft_forgets_the_match_on_screen() {
    let mut session = AppSession::new().unwrap();
    session.apply_vision_events(vec![bar(true)]);
    session.reset_draft();
    assert!(!session.is_match_running() && !session.is_gsi_missing());
}
