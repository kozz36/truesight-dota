use super::data::SimData;
use super::script::{self, Phase};
use super::*;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::OnceLock;
use truesight_adapters::gsi::BoundedGsiListener;
use truesight_adapters::item_repo::SeededItemMetaRepository;
use truesight_adapters::snapshot_data::OPENDOTA_HERO_SNAPSHOT;
use truesight_core::domain::{Faction as CoreFaction, HeroId, ItemId, Side};
use truesight_core::ports::{DraftEvent, DraftEventSource};

const IN_PROGRESS: &str = "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS";

fn cfg(duration_secs: u64, tick_ms: u64, speed: f64, seed: u64) -> ScriptConfig {
    ScriptConfig {
        duration_secs,
        tick_ms,
        speed,
        seed,
        ..ScriptConfig::default()
    }
}

fn data() -> &'static SimData {
    static DATA: OnceLock<SimData> = OnceLock::new();
    DATA.get_or_init(|| {
        crate::simulate::data::load(&crate::inputs::workspace_root()).expect("committed inputs")
    })
}

fn new_script(config: ScriptConfig) -> Script {
    Script::new(config, data()).expect("valid script")
}

fn core_faction(faction: script::Faction) -> CoreFaction {
    match faction {
        script::Faction::Radiant => CoreFaction::Radiant,
        script::Faction::Dire => CoreFaction::Dire,
    }
}

fn all_steps(script: &Script) -> Vec<Step> {
    (0..script.len()).map(|i| script.step(i)).collect()
}

fn json(step: &Step) -> Value {
    serde_json::from_str(&step.body).expect("every payload is valid JSON")
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

#[test]
fn phases_run_in_order_and_post_game_is_optional() {
    let script = new_script(cfg(120, 100, 10.0, 7));
    let mut phases: Vec<Phase> = Vec::new();
    for step in all_steps(&script) {
        if phases.last() != Some(&step.phase) {
            phases.push(step.phase);
        }
    }
    assert_eq!(
        phases,
        [
            Phase::MainMenu,
            Phase::HeroSelection,
            Phase::Strategy,
            Phase::InProgress,
            Phase::PostGame
        ]
    );
    let config = ScriptConfig {
        post_game: false,
        ..cfg(120, 100, 10.0, 7)
    };
    let script = new_script(config);
    assert!(
        all_steps(&script)
            .iter()
            .all(|s| s.phase != Phase::PostGame)
    );
}

#[test]
fn main_menu_payload_has_no_map_and_game_payloads_carry_the_state() {
    let script = new_script(cfg(60, 100, 10.0, 3));
    let steps = all_steps(&script);
    let menu = json(&steps[0]);
    assert_eq!(steps[0].phase, Phase::MainMenu);
    assert!(menu.get("map").is_none() && menu.get("hero").is_none());
    assert_eq!(menu["player"]["activity"], "menu");
    let game = steps.iter().find(|s| s.phase == Phase::InProgress).unwrap();
    let game = json(game);
    assert_eq!(game["map"]["game_state"], IN_PROGRESS);
    assert!(game["player"]["team_name"].is_string());
    assert!(
        game["hero"]["name"]
            .as_str()
            .unwrap()
            .starts_with("npc_dota_hero_")
    );
    assert!(game["items"]["slot0"]["name"].is_string());
}

#[test]
fn clock_is_monotonic_and_follows_tick_and_speed() {
    for (tick_ms, speed) in [(100, 1.0), (100, 30.0), (250, 4.0), (40, 0.5)] {
        let script = new_script(cfg(90, tick_ms, speed, 5));
        let step_ms = tick_ms as f64 * speed;
        let clocks: Vec<(Phase, i64)> = all_steps(&script)
            .iter()
            .filter_map(|s| s.clock_ms.map(|c| (s.phase, c)))
            .collect();
        assert!(clocks.windows(2).all(|w| w[0].1 <= w[1].1), "monotonic");
        let game: Vec<i64> = clocks
            .iter()
            .filter(|(p, _)| *p == Phase::InProgress)
            .map(|(_, c)| *c)
            .collect();
        assert_eq!(game[0], 0, "the game clock starts at zero");
        for pair in game.windows(2) {
            let delta = (pair[1] - pair[0]) as f64;
            assert!((delta - step_ms).abs() <= 1.0, "{delta} vs {step_ms}");
        }
        let last = *game.last().unwrap();
        assert!(last <= 90_000 && last as f64 > 90_000.0 - step_ms - 1.0);
        let pre: Vec<i64> = clocks
            .iter()
            .filter(|(p, _)| matches!(p, Phase::HeroSelection | Phase::Strategy))
            .map(|(_, c)| *c)
            .collect();
        assert!(pre.iter().all(|c| *c < 0), "the draft counts down to zero");
    }
}

#[test]
fn clock_time_in_the_payload_matches_the_step_clock() {
    let script = new_script(cfg(60, 100, 10.0, 5));
    for step in all_steps(&script) {
        let Some(ms) = step.clock_ms else { continue };
        assert_eq!(
            json(&step)["map"]["clock_time"].as_i64().unwrap(),
            ms.div_euclid(1000)
        );
    }
}

#[test]
fn picks_appear_progressively_without_duplicate_heroes() {
    let script = new_script(cfg(60, 100, 10.0, 11));
    let mut commands: Vec<(String, i64, i64)> = Vec::new();
    let mut seen_picks = 0;
    for step in all_steps(&script)
        .iter()
        .filter(|s| s.phase == Phase::HeroSelection)
    {
        let body = json(step);
        if let Some(cmd) = body.get("truesight_pick") {
            commands.push((
                cmd["side"].as_str().unwrap().to_owned(),
                cmd["slot"].as_i64().unwrap(),
                cmd["hero_id"].as_i64().unwrap(),
            ));
        }
        let revealed: usize = ["team2", "team3"]
            .iter()
            .map(|t| {
                (0..5)
                    .filter(|n| body["draft"][*t].get(format!("pick{n}_id")).is_some())
                    .count()
            })
            .sum();
        assert!(revealed == seen_picks || revealed == seen_picks + 1);
        seen_picks = revealed;
    }
    assert_eq!(commands.len(), 10);
    assert_eq!(seen_picks, 10);
    for side in ["ally", "enemy"] {
        let slots: Vec<i64> = commands
            .iter()
            .filter(|c| c.0 == side)
            .map(|c| c.1)
            .collect();
        assert_eq!(slots, [0, 1, 2, 3, 4], "{side} picks fill slots in order");
    }
    let heroes: HashSet<i64> = commands.iter().map(|c| c.2).collect();
    assert_eq!(heroes.len(), 10, "no hero is picked twice");
    let known: HashSet<i64> = OPENDOTA_HERO_SNAPSHOT
        .iter()
        .map(|h| i64::from(h.id))
        .collect();
    assert!(heroes.is_subset(&known));
}

#[test]
fn bans_are_distinct_from_picks() {
    let script = new_script(cfg(60, 100, 10.0, 11));
    let last_draft = all_steps(&script)
        .iter()
        .rfind(|s| s.phase == Phase::Strategy)
        .map(json)
        .unwrap();
    let mut ids: Vec<i64> = Vec::new();
    for team in ["team2", "team3"] {
        let node = last_draft["draft"][team].as_object().unwrap();
        ids.extend(
            node.iter()
                .filter(|(k, _)| k.ends_with("_id"))
                .map(|(_, v)| v.as_i64().unwrap()),
        );
    }
    assert_eq!(ids.len(), 14, "4 bans + 10 picks");
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), 14);
}

#[test]
fn the_local_hero_is_an_ally_pick_and_appears_once_picked() {
    let script = new_script(cfg(60, 100, 10.0, 21));
    let local = script.local().clone();
    let mut ally_picks: Vec<i64> = Vec::new();
    let mut hero_seen_at_pick: Option<usize> = None;
    for step in all_steps(&script)
        .iter()
        .filter(|s| s.phase == Phase::HeroSelection)
    {
        let body = json(step);
        if let Some(cmd) = body.get("truesight_pick")
            && cmd["side"] == "ally"
        {
            ally_picks.push(cmd["hero_id"].as_i64().unwrap());
        }
        if body.get("hero").is_some() && hero_seen_at_pick.is_none() {
            hero_seen_at_pick = Some(ally_picks.len());
            assert_eq!(body["hero"]["name"], local.hero_slug);
        }
    }
    assert_eq!(ally_picks[local.ally_slot], i64::from(local.hero_id));
    assert_eq!(hero_seen_at_pick, Some(local.ally_slot + 1));
    let strategy = all_steps(&script)
        .into_iter()
        .find(|s| s.phase == Phase::Strategy)
        .unwrap();
    assert_eq!(json(&strategy)["hero"]["name"], local.hero_slug);
}

#[test]
fn inventory_uses_catalog_slugs_and_changes_over_time() {
    let repo = SeededItemMetaRepository::new();
    let script = new_script(cfg(600, 100, 60.0, 9));
    let mut distinct: Vec<Vec<String>> = Vec::new();
    for step in all_steps(&script)
        .iter()
        .filter(|s| s.phase == Phase::InProgress)
    {
        let body = json(step);
        let items = body["items"].as_object().unwrap();
        let mut names: Vec<String> = Vec::new();
        for (key, slot) in items {
            let name = slot["name"].as_str().unwrap();
            if name == "empty" {
                continue;
            }
            assert!(key.starts_with("slot"), "only main slots are filled: {key}");
            let slug = name.strip_prefix("item_").expect("item_ prefix");
            assert!(repo.item_by_slug(slug).is_some(), "unknown slug {slug}");
            names.push(name.to_owned());
        }
        assert!(names.len() <= 9);
        if distinct.last() != Some(&names) {
            distinct.push(names);
        }
    }
    assert!(
        distinct.len() >= 5,
        "got {} inventory states",
        distinct.len()
    );
    assert!(
        !distinct[0].is_empty(),
        "starting items exist at clock zero"
    );
}

#[test]
fn the_same_seed_gives_the_same_script_and_another_seed_differs() {
    let bodies = |seed| -> Vec<String> {
        all_steps(&new_script(cfg(120, 100, 20.0, seed)))
            .into_iter()
            .map(|s| s.body)
            .collect()
    };
    assert_eq!(bodies(42), bodies(42));
    assert_ne!(bodies(42), bodies(43));
}

/// The simulator reads the committed JSON inputs; these tests prove that is the same data the embedded
/// Rust tables were generated from, so every slug and id it can emit is one TrueSight knows.
#[test]
fn simulator_heroes_are_exactly_the_embedded_heroes() {
    let embedded: HashSet<(u16, &str)> = OPENDOTA_HERO_SNAPSHOT
        .iter()
        .filter(|h| (1..160).contains(&h.id))
        .map(|h| (h.id, h.slug))
        .collect();
    let simulated: HashSet<(u16, &str)> = data()
        .heroes
        .iter()
        .map(|(id, slug)| (*id, slug.as_str()))
        .collect();
    assert_eq!(simulated, embedded);
}

#[test]
fn simulator_items_are_exactly_the_embedded_catalog() {
    use truesight_core::ports::ItemMetaRepository;
    let repo = SeededItemMetaRepository::new();
    let embedded = truesight_adapters::item_repo::embedded_item_ids();
    assert_eq!(data().items.len(), embedded.len());
    for row in &data().items {
        let entry = repo.item_catalog(ItemId(row.id)).expect("embedded item");
        assert_eq!(entry.slug, row.slug);
        assert_eq!(entry.cost, row.cost);
        assert_eq!(entry.is_consumable_drop, row.is_drop);
        let components: Vec<u16> = entry.components.iter().map(|c| c.0).collect();
        assert_eq!(components, row.components, "{}", row.slug);
    }
}

#[test]
fn invalid_scripts_are_rejected() {
    assert!(Script::new(cfg(60, 0, 1.0, 1), data()).is_err());
    assert!(Script::new(cfg(60, 100, 0.0, 1), data()).is_err());
    assert!(Script::new(cfg(60, 100, f64::NAN, 1), data()).is_err());
    assert!(Script::new(cfg(0, 100, 1.0, 1), data()).is_err());
}

#[test]
fn options_default_to_the_listener_address_and_tick() {
    let opts = parse_options(&[]).unwrap();
    assert_eq!(opts.addr, "127.0.0.1:4001");
    assert!(!opts.dry_run);
    assert_eq!(opts.config.tick_ms, 100);
    assert!((opts.config.speed - 1.0).abs() < f64::EPSILON);
    assert!(opts.config.post_game);
}

#[test]
fn options_parse_every_flag_and_reject_bad_values() {
    let opts = parse_options(&strings(&[
        "--addr",
        "127.0.0.1:5000",
        "--duration",
        "30m",
        "--tick-ms",
        "50",
        "--speed",
        "10",
        "--seed",
        "99",
        "--dry-run",
        "--no-post-game",
    ]))
    .unwrap();
    assert_eq!(opts.addr, "127.0.0.1:5000");
    assert_eq!(opts.config.duration_secs, 1800);
    assert_eq!(opts.config.tick_ms, 50);
    assert!((opts.config.speed - 10.0).abs() < f64::EPSILON);
    assert_eq!(opts.config.seed, 99);
    assert!(opts.dry_run && !opts.config.post_game);
    for bad in [
        &["--tick-ms", "0"][..],
        &["--speed", "-1"],
        &["--duration", "abc"],
        &["--seed"],
        &["--bogus"],
    ] {
        assert!(parse_options(&strings(bad)).is_err(), "{bad:?}");
    }
}

#[test]
fn durations_accept_seconds_minutes_and_hours() {
    assert_eq!(parse_duration_secs("90s").unwrap(), 90);
    assert_eq!(parse_duration_secs("30m").unwrap(), 1800);
    assert_eq!(parse_duration_secs("1h30m").unwrap(), 5400);
    assert_eq!(parse_duration_secs("45").unwrap(), 45);
    for bad in ["", "m", "0s", "5x", "1m1m", "-3s"] {
        assert!(parse_duration_secs(bad).is_err(), "{bad}");
    }
}

/// Posts a short accelerated script to a real `BoundedGsiListener` and polls after every post, so each
/// tick's events are observed exactly as the application would drain them.
#[test]
fn script_is_parsed_by_the_real_gsi_listener() {
    let mut listener = BoundedGsiListener::bind("127.0.0.1:0").expect("ephemeral port");
    let addr = listener.local_addr().to_string();
    let config = ScriptConfig {
        idle_ticks: 0,
        ..cfg(90, 100, 45.0, 17)
    };
    let script = new_script(config);
    let local = script.local().clone();
    let mut events: Vec<DraftEvent> = Vec::new();
    let summary = play(&script, &addr, false, &mut |_, result| {
        assert!(result.is_ok(), "{result:?}");
        events.extend(listener.poll_events().unwrap());
    });
    assert_eq!((summary.sent, summary.failed), (script.len(), 0));

    // No Steam ID: with auto account linking it would trigger an OpenDota sync for whoever owns it.
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, DraftEvent::PlayerSteamIdDetected { .. })),
        "the simulator must never send a Steam ID"
    );
    assert!(events.contains(&DraftEvent::FactionDetected {
        faction: core_faction(local.faction)
    }));
    assert!(events.contains(&DraftEvent::LocalPlayerHeroDetected {
        hero_slug: local.hero_slug.to_owned()
    }));
    let mut states: Vec<&str> = Vec::new();
    for event in &events {
        if let DraftEvent::GameRulesStateChanged { state_name, .. } = event
            && states.last() != Some(&state_name.as_str())
        {
            states.push(state_name);
        }
    }
    assert_eq!(
        states,
        [
            "DOTA_GAMERULES_STATE_HERO_SELECTION",
            "DOTA_GAMERULES_STATE_STRATEGY_TIME",
            IN_PROGRESS,
            "DOTA_GAMERULES_STATE_POST_GAME",
        ]
    );
    for side in [Side::Allies, Side::Enemies] {
        let mut slots: Vec<usize> = events
            .iter()
            .filter_map(|e| match e {
                DraftEvent::PickDetected { side: s, slot, .. } if *s == side => Some(*slot),
                _ => None,
            })
            .collect();
        slots.dedup();
        assert_eq!(
            slots,
            [0, 1, 2, 3, 4],
            "{side:?} picks arrive in slot order"
        );
    }
    assert!(
        events.contains(&DraftEvent::PickDetected {
            side: Side::Allies,
            slot: local.ally_slot,
            hero_id: HeroId(local.hero_id),
            role: truesight_core::domain::Role::ALL
                .get(local.ally_slot)
                .copied(),
        })
    );
    let bans = events
        .iter()
        .filter(|e| matches!(e, DraftEvent::BanDetected { .. }))
        .count();
    assert!(bans >= 4);

    let inventories: Vec<&Vec<String>> = events
        .iter()
        .filter_map(|e| match e {
            DraftEvent::InventoryUpdated {
                hero_slug,
                item_slugs,
            } => {
                assert_eq!(hero_slug.as_deref(), Some(local.hero_slug.as_str()));
                Some(item_slugs)
            }
            _ => None,
        })
        .collect();
    let real_items = |inv: &Vec<String>| -> Vec<String> {
        // Dota 2 reports empty slots as `empty`; the adapter forwards them and the catalog lookup drops them.
        inv.iter().filter(|s| *s != "empty").cloned().collect()
    };
    let repo = SeededItemMetaRepository::new();
    let mut distinct: Vec<Vec<String>> = Vec::new();
    for inv in inventories {
        let items = real_items(inv);
        assert!(items.iter().all(|s| repo.item_by_slug(s).is_some()));
        if distinct.last() != Some(&items) {
            distinct.push(items);
        }
    }
    assert!(distinct.len() >= 2, "inventory changed during the game");
    assert!(!distinct[0].is_empty());
}

#[test]
fn play_counts_failures_and_gives_up_after_consecutive_ones() {
    let closed = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().to_string()
    };
    let script = new_script(cfg(60, 100, 10.0, 1));
    let mut seen = 0;
    let summary = play(&script, &closed, false, &mut |_, result| {
        assert!(result.is_err());
        seen += 1;
    });
    assert!(summary.aborted);
    assert_eq!((summary.sent, summary.failed), (0, 5));
    assert_eq!(seen, 5);
}

#[test]
fn dry_run_lists_every_payload_without_a_network() {
    let script = new_script(cfg(60, 100, 30.0, 1));
    let lines = dry_run_lines(&script);
    assert_eq!(lines.len() as u64, script.len());
    assert!(lines[0].contains("MainMenu") && lines[0].contains("\"activity\":\"menu\""));
}

#[test]
fn payloads_never_carry_a_steam_id() {
    let script = new_script(cfg(120, 100, 30.0, 9));
    for i in 0..script.len() {
        let body: serde_json::Value =
            serde_json::from_str(&script.step(i).body).expect("payload is JSON");
        assert!(
            body["player"].get("steamid").is_none(),
            "payload {i} carries a player.steamid"
        );
    }
}

#[test]
fn script_rejects_a_tick_count_that_overflows_instead_of_panicking() {
    let Err(err) = Script::new(cfg(1, 100, 1e-30, 1), data()) else {
        panic!("an absurd --speed must be rejected");
    };
    assert!(err.contains("limit"), "unexpected error: {err}");
}

#[test]
fn script_rejects_a_tick_interval_beyond_one_minute_instead_of_overflowing() {
    for tick_ms in [60_001, u64::MAX] {
        let Err(err) = Script::new(cfg(1, tick_ms, 1.0, 1), data()) else {
            panic!("--tick-ms {tick_ms} must be rejected");
        };
        assert!(err.contains("tick interval"), "unexpected error: {err}");
    }
    let script = new_script(cfg(1, 60_000, 1.0, 1));
    let _ = script.step(script.len() - 1);
}
