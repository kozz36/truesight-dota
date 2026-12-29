//! GSI payload parsing, HTTP framing, the loopback listener and its event queue.

mod midway;
mod share;

use crate::gsi::{BoundedGsiListener, parse_gsi_json_events};
use crate::meta_repo::SeededMetaRepository;
use std::io::Write;
use std::net::TcpStream;
use std::thread;
use std::time::Duration;
use truesight_core::domain::{Bracket, DraftPick, DraftState, HeroId, Role, Side};
use truesight_core::ports::{DraftEvent, DraftEventSource, StatsRepository};

#[test]
fn gsi_parser_extracts_game_state_hero_and_custom_pick() {
    let sample = r#"{
        "map": {
            "game_state": "DOTA_GAMERULES_STATE_HERO_SELECTION",
            "clock_time": -45
        },
        "hero": {
            "name": "npc_dota_hero_antimage"
        },
        "truesight_pick": {
            "side": "enemy",
            "slot": 1,
            "hero_id": 17
        }
    }"#;

    let events = parse_gsi_json_events(sample);
    assert_eq!(events.len(), 3);
    assert_eq!(
        events[0],
        DraftEvent::GameRulesStateChanged {
            state_name: "DOTA_GAMERULES_STATE_HERO_SELECTION".into(),
            game_time_secs: -45,
        }
    );
    assert_eq!(
        events[1],
        DraftEvent::LocalPlayerHeroDetected {
            hero_slug: "npc_dota_hero_antimage".into(),
        }
    );
    assert_eq!(
        events[2],
        DraftEvent::PickDetected {
            side: Side::Enemies,
            slot: 1,
            hero_id: HeroId(17),
            role: Some(Role::Mid),
        }
    );

    // Replay / spectator GSI payload with nested team2/team3 player0..player9 blocks
    let replay_payload = r#"{
        "player": {
            "team2": {
                "player0": { "steamid": "76561198000000001", "team_name": "radiant" },
                "player1": { "steamid": "76561198071488061", "team_name": "radiant" }
            },
            "team3": {
                "player5": { "steamid": "76561198000000002", "team_name": "dire" }
            }
        },
        "hero": {
            "team2": {
                "player0": { "name": "npc_dota_hero_spectre" },
                "player1": { "name": "npc_dota_hero_night_stalker" }
            },
            "team3": {
                "player5": { "name": "npc_dota_hero_slark" }
            }
        }
    }"#;
    let replay_events = parse_gsi_json_events(replay_payload);
    assert!(
        !replay_events
            .iter()
            .any(|e| matches!(e, DraftEvent::PlayerSteamIdDetected { .. })),
        "Replay GSI must not overwrite account_id from player0: {replay_events:?}"
    );
    assert!(
        replay_events.contains(&DraftEvent::PlayerHeroMapped {
            steam32: 111_222_333,
            faction: truesight_core::domain::Faction::Radiant,
            hero_slug: "npc_dota_hero_night_stalker".into(),
        }),
        "Replay GSI must map player1 Steam32 + faction + hero: {replay_events:?}"
    );
    assert!(
        replay_events.contains(&DraftEvent::PlayerHeroMapped {
            steam32: 39_734_274,
            faction: truesight_core::domain::Faction::Dire,
            hero_slug: "npc_dota_hero_slark".into(),
        }),
        "Replay GSI must emit Dire PlayerHeroMapped: {replay_events:?}"
    );
}

#[test]
fn bounded_gsi_listener_accepts_http_post_and_emits_event() {
    let mut listener = BoundedGsiListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr();

    let body = r#"{"map":{"game_state":"DOTA_GAMERULES_STATE_HERO_SELECTION","clock_time":-30}}"#;
    let req = format!(
        "POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
        body.len(),
        body
    );

    let mut stream = TcpStream::connect(addr).unwrap();
    stream.write_all(req.as_bytes()).unwrap();
    stream.flush().unwrap();

    thread::sleep(Duration::from_millis(60));
    let events = listener.poll_events().unwrap();
    assert_eq!(
        events,
        vec![DraftEvent::GameRulesStateChanged {
            state_name: "DOTA_GAMERULES_STATE_HERO_SELECTION".into(),
            game_time_secs: -30,
        }]
    );
}

#[test]
fn gsi_parser_extracts_radiant_and_dire_faction_and_preserves_50_50_neutrality() {
    use truesight_core::domain::Faction;
    use truesight_core::math::{ModelWeights, evaluate_draft_5v5};

    let radiant_payload = r#"{
        "player": {
            "steamid": "76561198087521469",
            "team_name": "radiant"
        },
        "map": {
            "game_state": "DOTA_GAMERULES_STATE_HERO_SELECTION",
            "clock_time": -20
        }
    }"#;
    let dire_payload = r#"{
        "player": {
            "team_name": "dire"
        }
    }"#;

    let rad_events = parse_gsi_json_events(radiant_payload);
    assert!(
        rad_events.contains(&DraftEvent::FactionDetected {
            faction: Faction::Radiant
        }),
        "GSI parser must emit FactionDetected::Radiant for player.team_name=radiant: {rad_events:?}"
    );

    let dire_events = parse_gsi_json_events(dire_payload);
    assert!(
        dire_events.contains(&DraftEvent::FactionDetected {
            faction: Faction::Dire
        }),
        "GSI parser must emit FactionDetected::Dire for player.team_name=dire: {dire_events:?}"
    );

    let repo = SeededMetaRepository::new();
    let matrix = repo.load_matrix(Bracket::Legend).unwrap();
    let weights = ModelWeights::default();

    let mut draft_rad = DraftState {
        ally_faction: Faction::Radiant,
        ..DraftState::default()
    };
    draft_rad
        .set_ally(
            0,
            Some(DraftPick {
                hero_id: HeroId(1),
                role: Some(Role::Carry),
            }),
        )
        .unwrap();
    draft_rad
        .set_enemy(
            0,
            Some(DraftPick {
                hero_id: HeroId(94),
                role: Some(Role::Carry),
            }),
        )
        .unwrap();

    let mut draft_dire = draft_rad;
    draft_dire.ally_faction = Faction::Dire;

    let eval_rad = evaluate_draft_5v5(&draft_rad, &matrix, &weights);
    let eval_dire = evaluate_draft_5v5(&draft_dire, &matrix, &weights);
    assert!(
        (eval_rad.ally_win_probability - eval_dire.ally_win_probability).abs() < 1e-6,
        "Changing ally_faction must preserve strict 50-50 faction-neutral win probability"
    );
}

#[test]
fn gsi_replay_payload_maps_player_steamid_to_faction_and_rejects_out_of_range_picks() {
    use truesight_core::domain::Faction;

    // Replay / spectator multi-player payload (`player0..player9` + matching `hero.playerK`)
    let replay_payload = r#"{
        "map": { "game_state": "DOTA_GAMERULES_STATE_PRE_GAME", "clock_time": -42 },
        "player": {
            "player0": { "steamid": "76561198000000001", "team_name": "radiant" },
            "player7": { "steamid": "76561198087521469", "team_name": "team3" }
        },
        "hero": {
            "player0": { "name": "npc_dota_hero_antimage" },
            "player7": { "name": "npc_dota_hero_night_stalker" }
        }
    }"#;
    let events = parse_gsi_json_events(replay_payload);
    assert!(events.contains(&DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_PRE_GAME".into(),
        game_time_secs: -42,
    }));
    assert!(events.contains(&DraftEvent::PlayerHeroMapped {
        steam32: 127_255_741,
        faction: Faction::Dire,
        hero_slug: "npc_dota_hero_night_stalker".into(),
    }));

    // Out-of-bounds custom pick slot/hero and malformed JSON must not emit bogus picks or panic
    let bad_pick = r#"{"truesight_pick":{"side":"enemy","slot":9,"hero_id":999}}"#;
    assert!(parse_gsi_json_events(bad_pick).is_empty());
    assert!(parse_gsi_json_events("{broken json without braces").is_empty());
}

#[test]
fn gsi_listener_enforces_loopback_bind_and_rejects_non_loopback_addresses() {
    use crate::gsi::validate_gsi_bind_addr;

    for bad in ["0.0.0.0:0", "[::]:0", "192.168.1.50:4001"] {
        let err = match BoundedGsiListener::bind(bad) {
            Ok(_) => panic!("expected bind failure for non-loopback address {bad}"),
            Err(e) => e,
        };
        assert!(
            err.to_string().to_ascii_lowercase().contains("loopback"),
            "error for {bad} must explain loopback policy: {err}"
        );
    }

    let listener = BoundedGsiListener::bind("127.0.0.1:0").expect("IPv4 loopback must bind");
    assert!(listener.local_addr().ip().is_loopback());

    let parsed_v6 = validate_gsi_bind_addr("[::1]:4001").expect("IPv6 loopback must validate");
    assert!(parsed_v6.ip().is_loopback());
    if let Err(err) = BoundedGsiListener::bind("[::1]:0") {
        assert!(
            !err.to_string().to_ascii_lowercase().contains("loopback"),
            "IPv6 loopback [::1] must not be blocked by loopback guard: {err}"
        );
    }
}

#[test]
fn gsi_structural_json_parser_handles_escapes_duplicates_and_truncation() {
    // 1. Escaped quotes & decoy keys inside unrelated string values must be ignored
    let decoy_payload = r#"{
        "provider": {
            "name": "fake \"game_state\": \"DOTA_GAMERULES_STATE_POST_GAME\" \"hero_id\": 99"
        },
        "hero": {
            "alias": "quoted \"npc_dota_hero_pudge\"}",
            "name": "npc_dota_hero_antimage"
        },
        "map": {
            "clock_time": 15,
            "game_state": "DOTA_GAMERULES_STATE_HERO_SELECTION"
        }
    }"#;
    let decoy_events = parse_gsi_json_events(decoy_payload);
    assert_eq!(
        decoy_events,
        vec![
            DraftEvent::GameRulesStateChanged {
                state_name: "DOTA_GAMERULES_STATE_HERO_SELECTION".into(),
                game_time_secs: 15,
            },
            DraftEvent::LocalPlayerHeroDetected {
                hero_slug: "npc_dota_hero_antimage".into(),
            },
        ]
    );

    // 2. Reordered and duplicate keys: last key wins
    let dup_payload = r#"{"truesight_pick":{"hero_id":1,"slot":4,"slot":2,"side":"enemy"}}"#;
    assert_eq!(
        parse_gsi_json_events(dup_payload),
        vec![DraftEvent::PickDetected {
            side: Side::Enemies,
            slot: 2,
            hero_id: HeroId(1),
            role: Some(Role::Offlane),
        }]
    );

    // 3. Truncated / trailing-garbage JSON must emit zero events without panicking
    assert!(
        parse_gsi_json_events(r#"{"map":{"game_state":"DOTA_GAMERULES_STATE_HERO_SELECTION""#)
            .is_empty(),
        "Truncated JSON without closing braces must be rejected"
    );
    assert!(
        parse_gsi_json_events(
            r#"{"map":{"game_state":"DOTA_GAMERULES_STATE_HERO_SELECTION"}} trailing"#
        )
        .is_empty(),
        "Trailing non-whitespace garbage after root JSON object must be rejected"
    );
}

#[test]
fn gsi_http_framing_rejects_bad_method_missing_length_truncation_and_oversized_body() {
    use std::io::Read;
    use std::net::Shutdown;

    let mut listener = BoundedGsiListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr();

    let send_raw = |raw: &[u8]| -> String {
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        stream.write_all(raw).unwrap();
        stream.flush().unwrap();
        let _ = stream.shutdown(Shutdown::Write);
        let mut resp = String::new();
        let _ = stream.read_to_string(&mut resp);
        resp
    };

    let resp_405 = send_raw(b"GET / HTTP/1.1\r\nContent-Length: 2\r\n\r\n{}");
    assert!(
        resp_405.starts_with("HTTP/1.1 405"),
        "Expected 405 for GET, got: {resp_405}"
    );

    let body_ok = r#"{"map":{"game_state":"DOTA_GAMERULES_STATE_HERO_SELECTION","clock_time":1}}"#;
    let resp_411 =
        send_raw(format!("POST / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n{body_ok}").as_bytes());
    assert!(
        resp_411.starts_with("HTTP/1.1 411"),
        "Expected 411 without Content-Length, got: {resp_411}"
    );

    let resp_400_trunc =
        send_raw(format!("POST / HTTP/1.1\r\nContent-Length: 200\r\n\r\n{body_ok}").as_bytes());
    assert!(
        resp_400_trunc.starts_with("HTTP/1.1 400"),
        "Expected 400 for truncated body < Content-Length, got: {resp_400_trunc}"
    );

    let resp_400_json = send_raw(b"POST / HTTP/1.1\r\nContent-Length: 10\r\n\r\n{\"map\":bad");
    assert!(
        resp_400_json.starts_with("HTTP/1.1 400"),
        "Expected 400 for malformed JSON body, got: {resp_400_json}"
    );

    let resp_413 = send_raw(b"POST / HTTP/1.1\r\nContent-Length: 70000\r\n\r\n");
    assert!(
        resp_413.starts_with("HTTP/1.1 413"),
        "Expected 413 for oversized Content-Length > 64 KiB, got: {resp_413}"
    );

    thread::sleep(Duration::from_millis(60));
    assert!(
        listener.poll_events().unwrap().is_empty(),
        "Rejected HTTP requests must never enqueue events"
    );
}

#[test]
fn event_queues_coalesce_under_saturation_preserve_resets_and_recover_stationary_vision() {
    use crate::gsi::{BoundedDraftQueue, GSI_QUEUE_CAPACITY};
    use crate::vision::{
        BoundedVisionWorker, RgbFrame, ScreenFrameSource, compute_topbar_slot_rects,
        parse_hero_atlas,
    };
    use truesight_core::domain::Faction;

    // 1. GSI queue saturation: coalesces redundant updates and never drops critical reset/faction/steamid
    let q = BoundedDraftQueue::new(GSI_QUEUE_CAPACITY);
    assert!(q.push_for_epoch(
        0,
        DraftEvent::GameRulesStateChanged {
            state_name: "DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD".into(),
            game_time_secs: -90,
        }
    ));
    assert!(q.push_for_epoch(
        0,
        DraftEvent::FactionDetected {
            faction: Faction::Radiant
        }
    ));
    assert!(q.push_for_epoch(
        0,
        DraftEvent::FactionDetected {
            faction: Faction::Dire
        }
    ));
    assert!(q.push_for_epoch(
        0,
        DraftEvent::PlayerSteamIdDetected {
            steam32: 127_255_741
        }
    ));
    for round in 0..5_u16 {
        for slot in 0..5_usize {
            let _ = q.push_for_epoch(
                0,
                DraftEvent::PickDetected {
                    side: Side::Allies,
                    slot,
                    hero_id: HeroId(10 + round * 10 + slot as u16),
                    role: Role::ALL.get(slot).copied(),
                },
            );
        }
        let _ = q.push_for_epoch(
            0,
            DraftEvent::GameRulesStateChanged {
                state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
                game_time_secs: i32::from(round) * 60,
            },
        );
    }
    for k in 0..12_u64 {
        let _ = q.push_for_epoch(
            0,
            DraftEvent::PlayerHeroMapped {
                steam32: 5000 + k,
                faction: Faction::Radiant,
                hero_slug: "npc_dota_hero_axe".into(),
            },
        );
    }

    let drained = q.drain();
    let q_stats = q.stats();
    assert!(
        q_stats.enqueued >= 45 && q_stats.coalesced > 0 && q_stats.dropped > 0,
        "Expected coalescing and dropped stats: {q_stats:?}"
    );
    assert!(drained.iter().any(|e| matches!(
        e, DraftEvent::GameRulesStateChanged { state_name, .. } if state_name == "DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD"
    )));
    assert!(drained.contains(&DraftEvent::FactionDetected {
        faction: Faction::Dire
    }));
    assert!(!drained.contains(&DraftEvent::FactionDetected {
        faction: Faction::Radiant
    }));
    assert!(drained.contains(&DraftEvent::PlayerSteamIdDetected {
        steam32: 127_255_741
    }));
    let (epoch, should_resync) = q.begin_poll_cycle();
    assert!(should_resync);
    assert_eq!(
        q.stats().recovered_resyncs,
        0,
        "recovered_resyncs must not increment until recovery events actually arrive"
    );
    assert!(q.push_for_epoch(
        epoch,
        DraftEvent::PickDetected {
            side: Side::Allies,
            slot: 0,
            hero_id: HeroId(1),
            role: Some(Role::Carry),
        }
    ));
    assert_eq!(q.stats().recovered_resyncs, 1);

    // Listener diagnostics check
    let mut listener = BoundedGsiListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr();
    let body = r#"{"truesight_pick":{"side":"ally","slot":0,"hero_id":1}}"#;
    let mut s = TcpStream::connect(addr).unwrap();
    s.write_all(
        format!(
            "POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .as_bytes(),
    )
    .unwrap();
    thread::sleep(Duration::from_millis(50));
    let _ = listener.poll_events().unwrap();
    assert!(listener.queue_stats().enqueued >= 1);

    // 2. Vision saturation triggers overflow coalescing then automatic stationary resync recovery
    struct StationarySource(RgbFrame);
    impl ScreenFrameSource for StationarySource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, truesight_core::ports::PortError> {
            Ok(Some(self.0.clone()))
        }
    }
    let atlas = parse_hero_atlas().unwrap();
    let (w, h) = (1920usize, 1080usize);
    let mut rgb = vec![0u8; w * h * 3];
    let (rad_r, dire_r) = compute_topbar_slot_rects(w, h);
    for (rects, heroes) in [
        (&rad_r, &[1_u16, 13, 97, 79, 5]),
        (&dire_r, &[94_u16, 17, 2, 100, 30]),
    ] {
        for (slot, hid) in heroes.iter().enumerate() {
            let (rect, hero_rgb) = (rects[slot], &atlas.heroes[&HeroId(*hid)]);
            for dy in 0..rect.height {
                let sy = (dy * atlas.hero_height) / rect.height;
                for dx in 0..rect.width {
                    let src_idx =
                        (sy * atlas.hero_width + (dx * atlas.hero_width) / rect.width) * 3;
                    let dst_idx = ((rect.y + dy) * w + (rect.x + dx)) * 3;
                    rgb[dst_idx..dst_idx + 3].copy_from_slice(&hero_rgb[src_idx..src_idx + 3]);
                }
            }
        }
    }
    let mut worker = BoundedVisionWorker::spawn_with_capacity(
        StationarySource(RgbFrame {
            width: w,
            height: h,
            source_height: None,
            capture_strip_rect: None,
            rgb,
        }),
        8,
    )
    .unwrap();
    let mut first_batch = Vec::new();
    for _ in 0..40 {
        first_batch.extend(worker.poll_events().unwrap());
        if first_batch.len() >= 8 {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(first_batch.len(), 8);
    assert!(worker.queue_stats().dropped >= 2);

    let mut resynced = Vec::new();
    for _ in 0..40 {
        resynced.extend(worker.poll_events().unwrap());
        if worker.queue_stats().recovered_resyncs >= 1 && !resynced.is_empty() {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(
        worker.queue_stats().recovered_resyncs >= 1,
        "Expected automatic overflow resync: {:?}",
        worker.queue_stats()
    );
    assert!(
        !resynced.is_empty(),
        "Expected recovered vision picks after saturation"
    );
}

#[test]
fn gsi_parser_extracts_draft_bans_and_coalesces_duplicate_ban_events() {
    let payload = r#"{
        "draft": {
            "team2": {"ban0_id": 1, "ban1_id": 2, "ban2_id": 0},
            "team3": {"ban0_id": 94, "ban1_id": 160, "ban2_id": -5}
        },
        "truesight_ban": {"hero_id": 13}
    }"#;
    let events = crate::gsi::parse_gsi_json_events(payload);
    assert_eq!(
        events,
        vec![
            DraftEvent::BanDetected { hero_id: HeroId(1) },
            DraftEvent::BanDetected { hero_id: HeroId(2) },
            DraftEvent::BanDetected {
                hero_id: HeroId(94)
            },
            DraftEvent::BanDetected {
                hero_id: HeroId(13)
            },
        ]
    );

    let queue = crate::gsi::BoundedDraftQueue::new(4);
    assert!(queue.push_for_epoch(
        0,
        DraftEvent::BanDetected {
            hero_id: HeroId(94)
        }
    ));
    assert!(queue.push_for_epoch(
        0,
        DraftEvent::BanDetected {
            hero_id: HeroId(94)
        }
    ));
    assert_eq!(
        queue.drain(),
        vec![DraftEvent::BanDetected {
            hero_id: HeroId(94)
        }]
    );
}

#[test]
fn gsi_parser_emits_init_and_custom_game_setup_states_alongside_lifecycle_states() {
    for (state, clock) in [
        ("DOTA_GAMERULES_STATE_INIT", 0),
        ("DOTA_GAMERULES_STATE_CUSTOM_GAME_SETUP", -15),
        ("DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD", -90),
        ("DOTA_GAMERULES_STATE_HERO_SELECTION", 45),
        ("DOTA_GAMERULES_STATE_STRATEGY_TIME", 10),
        ("DOTA_GAMERULES_STATE_PRE_GAME", -30),
        ("DOTA_GAMERULES_STATE_GAME_IN_PROGRESS", 120),
        ("DOTA_GAMERULES_STATE_POST_GAME", 2400),
        ("DOTA_GAMERULES_STATE_DISCONNECT", 2405),
    ] {
        let payload = format!(r#"{{"map":{{"game_state":"{state}","clock_time":{clock}}}}}"#);
        let events = crate::gsi::parse_gsi_json_events(&payload);
        assert_eq!(
            events,
            vec![DraftEvent::GameRulesStateChanged {
                state_name: state.into(),
                game_time_secs: clock,
            }],
            "GSI parser must emit GameRulesStateChanged for {state}"
        );
    }
}

#[test]
fn gsi_parser_extracts_local_player_items_ignores_empty_and_coalesces_in_queue() {
    use crate::gsi::{BoundedDraftQueue, MAX_GSI_PAYLOAD_BYTES, parse_gsi_json_events};
    use truesight_core::domain::{HeroId, Role, Side};
    use truesight_core::ports::DraftEvent;

    assert_eq!(MAX_GSI_PAYLOAD_BYTES, 64 * 1024);

    let local_payload = r#"{
        "map": { "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS", "clock_time": 900 },
        "player": { "steamid": "76561198000000001", "team_name": "radiant" },
        "hero": { "name": "npc_dota_hero_antimage" },
        "items": {
            "slot0": { "name": "item_bfury" },
            "slot1": { "name": "item_power_treads" },
            "slot2": { "name": "item_empty" },
            "slot6": { "name": "item_magic_wand" },
            "stash0": { "name": "item_manta" },
            "teleport0": { "name": "item_tpscroll" },
            "neutral0": { "name": "item_occult_bracelet" }
        },
        "allplayers": {
            "player5": { "items": { "slot0": { "name": "item_rapier" } } }
        }
    }"#;

    let events = parse_gsi_json_events(local_payload);
    assert!(
        events.contains(&DraftEvent::InventoryUpdated {
            hero_slug: Some("npc_dota_hero_antimage".to_string()),
            item_slugs: vec![
                "bfury".to_string(),
                "power_treads".to_string(),
                "magic_wand".to_string(),
                "manta".to_string(),
                "tpscroll".to_string(),
                "occult_bracelet".to_string(),
            ],
        }),
        "expected InventoryUpdated with canonical stripped slugs, got: {events:?}"
    );
    assert!(
        !events.iter().any(|ev| match ev {
            DraftEvent::InventoryUpdated { item_slugs, .. } =>
                item_slugs.iter().any(|s| s == "rapier"),
            _ => false,
        }),
        "must never parse allplayers inventories"
    );

    let all_empty_payload = r#"{
        "player": { "steamid": "76561198000000001" },
        "items": {
            "slot0": { "name": "item_empty" },
            "slot1": { "name": "item_empty" },
            "teleport0": { "name": "item_empty" }
        }
    }"#;
    let empty_events = parse_gsi_json_events(all_empty_payload);
    assert!(
        empty_events.contains(&DraftEvent::InventoryUpdated {
            hero_slug: None,
            item_slugs: Vec::new(),
        }),
        "all-empty recognized slots must still emit empty InventoryUpdated: {empty_events:?}"
    );

    let queue = BoundedDraftQueue::new(3);
    assert!(queue.push_for_epoch(
        0,
        DraftEvent::PickDetected {
            side: Side::Allies,
            slot: 0,
            hero_id: HeroId(1),
            role: Some(Role::Carry),
        },
    ));
    assert!(queue.push_for_epoch(0, DraftEvent::DraftReset));
    assert!(queue.push_for_epoch(
        0,
        DraftEvent::InventoryUpdated {
            hero_slug: Some("npc_dota_hero_antimage".to_string()),
            item_slugs: vec!["bfury".to_string()],
        },
    ));
    assert!(queue.push_for_epoch(
        0,
        DraftEvent::InventoryUpdated {
            hero_slug: Some("npc_dota_hero_antimage".to_string()),
            item_slugs: vec!["bfury".to_string(), "manta".to_string()],
        },
    ));
    assert!(queue.push_for_epoch(
        0,
        DraftEvent::InventoryUpdated {
            hero_slug: Some("npc_dota_hero_antimage".to_string()),
            item_slugs: vec![
                "bfury".to_string(),
                "manta".to_string(),
                "skadi".to_string()
            ],
        },
    ));

    let drained = queue.drain();
    assert!(drained.contains(&DraftEvent::PickDetected {
        side: Side::Allies,
        slot: 0,
        hero_id: HeroId(1),
        role: Some(Role::Carry),
    }));
    assert!(drained.contains(&DraftEvent::DraftReset));
    assert!(drained.contains(&DraftEvent::InventoryUpdated {
        hero_slug: Some("npc_dota_hero_antimage".to_string()),
        item_slugs: vec![
            "bfury".to_string(),
            "manta".to_string(),
            "skadi".to_string(),
        ],
    }));

    // Hero change without new items must evict stale queued inventory and overflow snapshot.
    let gsi_queue = BoundedDraftQueue::new(16);
    assert!(gsi_queue.record_and_push_gsi_events(parse_gsi_json_events(local_payload)));
    let next_hero_no_items = r#"{
        "map": { "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS", "clock_time": 905 },
        "player": { "steamid": "76561198000000001", "team_name": "radiant" },
        "hero": { "name": "npc_dota_hero_nyx_assassin" }
    }"#;
    assert!(gsi_queue.record_and_push_gsi_events(parse_gsi_json_events(next_hero_no_items)));
    let reconciled = gsi_queue.drain_and_reconcile_gsi();
    assert!(reconciled.contains(&DraftEvent::LocalPlayerHeroDetected {
        hero_slug: "npc_dota_hero_nyx_assassin".to_string(),
    }));
    assert!(
        !reconciled
            .iter()
            .any(|ev| matches!(ev, DraftEvent::InventoryUpdated { .. })),
        "switching queued local hero without items must evict prior hero inventory: {reconciled:?}"
    );
}

#[test]
fn bounded_gsi_listener_waits_for_fragmented_body_after_connect_on_blocking_stream() {
    use std::io::Read;

    let mut listener = BoundedGsiListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr();
    let body = r#"{"map":{"game_state":"DOTA_GAMERULES_STATE_HERO_SELECTION","clock_time":-15}}"#;
    let headers = format!(
        "POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );

    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_millis(500)))
        .unwrap();
    // Simulate a bursty/delayed client on Windows where accept() completes before the payload arrives
    thread::sleep(Duration::from_millis(45));
    stream.write_all(headers.as_bytes()).unwrap();
    stream.flush().unwrap();
    thread::sleep(Duration::from_millis(45));
    stream.write_all(body.as_bytes()).unwrap();
    stream.flush().unwrap();

    let mut resp = String::new();
    let _ = stream.read_to_string(&mut resp);
    assert!(
        resp.starts_with("HTTP/1.1 200"),
        "Fragmented/delayed POST must receive 200 OK instead of premature WouldBlock 400: {resp}"
    );

    let events = listener.poll_events().unwrap();
    assert_eq!(
        events,
        vec![DraftEvent::GameRulesStateChanged {
            state_name: "DOTA_GAMERULES_STATE_HERO_SELECTION".into(),
            game_time_secs: -15,
        }]
    );
}
