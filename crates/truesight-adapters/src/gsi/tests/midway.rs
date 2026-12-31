//! What the game reports during a run of the Midway of Madness event.

use crate::gsi::{BoundedDraftQueue, parse_gsi_json_events};
use truesight_core::midway::MidwayRun;
use truesight_core::ports::DraftEvent;

fn runs(json: &str) -> Vec<Option<MidwayRun>> {
    only_runs(parse_gsi_json_events(json))
}

fn only_runs(events: Vec<DraftEvent>) -> Vec<Option<MidwayRun>> {
    let run = |event| match event {
        DraftEvent::MidwayRunSeen { run } => Some(run),
        _ => None,
    };
    events.into_iter().filter_map(run).collect()
}

const RUN: &str = r#"{
    "map": {"name": "camp", "customgamename": "dark_carnival",
            "game_state": "DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD", "clock_time": 0},
    "player": {"gold": 139, "gold_reliable": 0},
    "abilities": {
        "ability0": {"name": "lina_dragon_slave_dc", "level": 1, "ultimate": false},
        "ability1": {"name": "lina_light_strike_array", "level": 0, "ultimate": false}
    }
}"#;

fn expected() -> MidwayRun {
    MidwayRun {
        gold: Some(139),
        skills: vec![
            ("lina_dragon_slave_dc".into(), 1),
            ("lina_light_strike_array".into(), 0),
        ],
    }
}

#[test]
fn a_run_reports_gold_and_skill_levels() {
    assert_eq!(runs(RUN), [Some(expected())]);
    let path = RUN.replace("dark_carnival", "/addons/dark_carnival");
    assert_eq!(runs(&path), [Some(expected())]);
    let bare = r#"{"map": {"name": "camp", "customgamename": "dark_carnival"}}"#;
    assert_eq!(runs(bare), [Some(MidwayRun::default())]);
}

#[test]
fn another_match_is_told_apart_from_no_match() {
    let normal = r#"{"map": {"name": "start", "customgamename": ""}, "player": {"gold": 600}}"#;
    assert_eq!(runs(normal), [None]);
    assert!(runs(r#"{"player": {}}"#).is_empty(), "the main menu");
}

#[test]
fn the_queue_keeps_the_newest_run_even_when_a_map_loads() {
    let queue = BoundedDraftQueue::new(16);
    for gold in [100, 139] {
        let json = RUN.replace("139", &gold.to_string());
        assert!(queue.record_and_push_gsi_events(parse_gsi_json_events(&json)));
    }
    assert_eq!(
        only_runs(queue.drain_and_reconcile_gsi()),
        [Some(expected())]
    );
}

#[test]
fn post_game_and_disconnect_end_the_event_run() {
    for state in [
        "DOTA_GAMERULES_STATE_POST_GAME",
        "DOTA_GAMERULES_STATE_DISCONNECT",
    ] {
        let json = RUN.replace("DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD", state);
        assert_eq!(runs(&json), [None], "{state}");
    }
}
