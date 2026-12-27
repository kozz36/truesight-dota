use crate::AppSession;
use truesight_adapters::sync::LocalCacheManager;
use truesight_core::domain::{HeroId, Side};
use truesight_core::ports::DraftEvent;

const LEGION: HeroId = HeroId(104);
const MARCI: HeroId = HeroId(136);
const LARGO: HeroId = HeroId(155);
const ORACLE: HeroId = HeroId(111);
const AXE: HeroId = HeroId(2);
/// Not in the event.
const ANTI_MAGE: HeroId = HeroId(1);

fn session() -> AppSession {
    let cache = std::env::temp_dir().join("truesight_midway_cache");
    AppSession::with_cache_and_config(LocalCacheManager::with_optional_account(cache, None), None)
        .expect("session")
}

fn event_session() -> AppSession {
    let mut session = session();
    session.set_midway_view(true);
    session
}

fn local_hero(slug: &str) -> DraftEvent {
    DraftEvent::LocalPlayerHeroDetected {
        hero_slug: slug.into(),
    }
}

#[test]
fn the_event_view_is_off_by_default_and_keeps_the_draft_when_toggled() {
    let mut session = session();
    assert!(session.midway.is_none());
    session.set_slot_manual(Side::Allies, 0, ANTI_MAGE);
    session.set_midway_view(true);
    assert!(session.midway.as_ref().unwrap().team().is_empty());
    session.set_midway_view(false);
    assert!(session.midway.is_none());
    assert_eq!(session.draft.allies[0].map(|p| p.hero_id), Some(ANTI_MAGE));
}

#[test]
fn a_team_holds_four_different_heroes_of_the_event() {
    let mut session = event_session();
    let midway = session.midway.as_mut().unwrap();
    for hero in [ANTI_MAGE, LEGION, LEGION, MARCI, LARGO, ORACLE, AXE] {
        midway.add(hero);
    }
    assert_eq!(midway.team(), [LEGION, MARCI, LARGO, ORACLE]);
    assert!(midway.recommendations().is_empty());
    midway.remove(MARCI);
    assert_eq!(midway.team(), [LEGION, LARGO, ORACLE]);
    assert_eq!(midway.recommendations().len(), 31 - 3);
}

#[test]
fn the_build_shown_follows_the_last_pick_until_one_is_chosen() {
    let mut session = event_session();
    let midway = session.midway.as_mut().unwrap();
    assert_eq!(midway.focused(), None);
    midway.add(LEGION);
    midway.add(MARCI);
    assert_eq!(midway.focused(), Some(MARCI));
    midway.focus(LEGION);
    midway.add(LARGO);
    assert_eq!(midway.focused(), Some(LEGION));
    midway.focus(AXE);
    assert_eq!(midway.focused(), Some(LEGION), "Axe is not in the team");
    midway.remove(LEGION);
    assert_eq!(midway.focused(), Some(LARGO));
}

#[test]
fn the_hero_reported_by_the_game_joins_the_team_and_shows_its_build() {
    let mut session = event_session();
    session.midway.as_mut().unwrap().add(MARCI);
    session.apply_event(local_hero("legion_commander"));
    let midway = session.midway.as_ref().unwrap();
    assert_eq!(midway.team(), [MARCI, LEGION]);
    assert_eq!(midway.focused(), Some(LEGION));

    // The view can also be opened once the game already reported the hero.
    let mut late = self::session();
    late.apply_event(local_hero("legion_commander"));
    late.set_midway_view(true);
    assert_eq!(late.midway.as_ref().unwrap().team(), [LEGION]);
}

/// A run goes through several maps, and the game reports each load as a new match.
#[test]
fn loading_the_next_map_keeps_the_event_team() {
    let mut session = event_session();
    session.midway.as_mut().unwrap().add(LEGION);
    for state in ["GAME_IN_PROGRESS", "WAIT_FOR_PLAYERS_TO_LOAD"] {
        session.apply_event(DraftEvent::GameRulesStateChanged {
            state_name: format!("DOTA_GAMERULES_STATE_{state}"),
            game_time_secs: 0,
        });
    }
    assert_eq!(session.midway.as_ref().unwrap().team(), [LEGION]);
}

#[test]
fn a_hero_the_user_removed_does_not_come_back_with_the_next_report() {
    let mut session = event_session();
    session.apply_event(local_hero("legion_commander"));
    session.midway.as_mut().unwrap().remove(LEGION);
    session.apply_event(local_hero("legion_commander"));
    assert!(session.midway.as_ref().unwrap().team().is_empty());
}

#[test]
fn the_event_view_replaces_the_item_build_of_a_running_match() {
    let mut session = session();
    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
        game_time_secs: 60,
    });
    assert!(session.is_post_draft_build_view());
    session.set_midway_view(true);
    assert!(!session.is_post_draft_build_view());
    session.set_midway_view(false);
    assert!(session.is_post_draft_build_view());
}
