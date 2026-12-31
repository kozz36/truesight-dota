//! Structural GSI JSON payload parsing into `DraftEvent`s, including the `truesight_pick` command.

use crate::json::{JsonVal, parse_json_root};
use truesight_core::domain::{Faction, HeroId, Role, Side};
use truesight_core::midway::MidwayRun;
use truesight_core::ports::DraftEvent;

/// Heroes report far fewer; this only bounds what a payload can make the app keep.
const MAX_ABILITIES: usize = 24;

/// Parses structural Dota 2 GSI JSON payloads and custom draft commands without regex/substring scans.
pub fn parse_gsi_json_events(payload: &str) -> Vec<DraftEvent> {
    parse_json_root(payload)
        .filter(|root| matches!(root, JsonVal::Obj(_)))
        .map(|root| parse_gsi_events_from_root(&root))
        .unwrap_or_default()
}

/// Whether the loaded map belongs to the event, and what the user has there. `None` while no map is
/// loaded, which also happens between two maps of a run.
fn midway_run(root: &JsonVal) -> Option<Option<MidwayRun>> {
    let map = root.get("map")?;
    map.get("name").and_then(JsonVal::as_str)?;
    let mode = map.get("customgamename").and_then(JsonVal::as_str);
    let mode = mode.unwrap_or("").rsplit(['/', '\\']).next();
    if mode != Some("dark_carnival") {
        return Some(None);
    }
    if matches!(
        map.get("game_state").and_then(JsonVal::as_str),
        Some("DOTA_GAMERULES_STATE_POST_GAME" | "DOTA_GAMERULES_STATE_DISCONNECT")
    ) {
        return Some(None);
    }
    let gold = root.get("player").and_then(|player| player.get("gold"));
    let skills = (0..MAX_ABILITIES).map_while(|slot| {
        let ability = root.get("abilities")?.get(&format!("ability{slot}"))?;
        let level = ability.get("level").and_then(JsonVal::as_u64)?;
        let name = ability.get("name").and_then(JsonVal::as_str)?;
        Some((name.to_owned(), u8::try_from(level).unwrap_or(u8::MAX)))
    });
    Some(Some(MidwayRun {
        gold: gold
            .and_then(JsonVal::as_u64)
            .and_then(|gold| u32::try_from(gold).ok()),
        skills: skills.collect(),
    }))
}

pub(super) fn parse_gsi_events_from_root(root: &JsonVal) -> Vec<DraftEvent> {
    let mut events = Vec::new();

    events.extend(midway_run(root).map(|run| DraftEvent::MidwayRunSeen { run }));

    let map_node = root.get("map").unwrap_or(root);
    if let Some(state) = map_node.get("game_state").and_then(JsonVal::as_str) {
        let clock = map_node
            .get("clock_time")
            .and_then(JsonVal::as_i32)
            .unwrap_or(0);
        if matches!(
            state,
            "DOTA_GAMERULES_STATE_INIT"
                | "DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD"
                | "DOTA_GAMERULES_STATE_CUSTOM_GAME_SETUP"
                | "DOTA_GAMERULES_STATE_HERO_SELECTION"
                | "DOTA_GAMERULES_STATE_STRATEGY_TIME"
                | "DOTA_GAMERULES_STATE_PRE_GAME"
                | "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS"
                | "DOTA_GAMERULES_STATE_POST_GAME"
                | "DOTA_GAMERULES_STATE_DISCONNECT"
        ) {
            events.push(DraftEvent::GameRulesStateChanged {
                state_name: state.to_string(),
                game_time_secs: clock,
            });
        }
    }

    let player_node = root.get("player").unwrap_or(root);
    let hero_node_opt = root.get("hero");
    let is_replay =
        (0..10_usize).any(|idx| find_slot(player_node, &format!("player{idx}")).is_some());
    if is_replay {
        for idx in 0..10_usize {
            let key = format!("player{idx}");
            let Some(p_sub) = find_slot(player_node, &key) else {
                continue;
            };
            let Some(steam32) = p_sub
                .get("steamid")
                .and_then(JsonVal::as_u64)
                .and_then(crate::sync::normalize_steam32_id)
            else {
                continue;
            };
            let faction = p_sub
                .get("team_name")
                .and_then(JsonVal::as_str)
                .and_then(parse_faction_name)
                .unwrap_or(if idx < 5 {
                    Faction::Radiant
                } else {
                    Faction::Dire
                });
            let hero_slug = hero_node_opt
                .and_then(|hn| find_slot(hn, &key))
                .and_then(|hs| hs.get("name"))
                .and_then(JsonVal::as_str)
                .unwrap_or("")
                .to_string();
            events.push(DraftEvent::PlayerHeroMapped {
                steam32,
                faction,
                hero_slug,
            });
        }
    } else {
        if let Some(steam32) = player_node
            .get("steamid")
            .and_then(JsonVal::as_u64)
            .and_then(crate::sync::normalize_steam32_id)
        {
            events.push(DraftEvent::PlayerSteamIdDetected { steam32 });
        }
        if let Some(f) = player_node
            .get("team_name")
            .and_then(JsonVal::as_str)
            .and_then(parse_faction_name)
        {
            events.push(DraftEvent::FactionDetected { faction: f });
        }
        let local_hero_slug = hero_node_opt
            .and_then(|hs| hs.get("name"))
            .and_then(JsonVal::as_str)
            .filter(|s| s.starts_with("npc_dota_hero_"))
            .map(ToOwned::to_owned);
        if let Some(ref slug) = local_hero_slug {
            events.push(DraftEvent::LocalPlayerHeroDetected {
                hero_slug: slug.clone(),
            });
        }
        if let Some(items_node) = root.get("items")
            && matches!(items_node, JsonVal::Obj(_))
            && items_node.get("team2").is_none()
            && items_node.get("team3").is_none()
            && items_node.get("player0").is_none()
        {
            const ITEM_SLOT_KEYS: &[&str] = &[
                "slot0",
                "slot1",
                "slot2",
                "slot3",
                "slot4",
                "slot5",
                "slot6",
                "slot7",
                "slot8",
                "stash0",
                "stash1",
                "stash2",
                "stash3",
                "stash4",
                "stash5",
                "teleport0",
                "teleport",
                "neutral0",
                "neutral",
            ];
            let mut saw_recognized_slot = false;
            let mut item_slugs = Vec::new();
            for &key in ITEM_SLOT_KEYS {
                if let Some(slot_obj) = items_node.get(key) {
                    saw_recognized_slot = true;
                    if let Some(raw_name) = slot_obj.get("name").and_then(JsonVal::as_str) {
                        let trimmed = raw_name.trim();
                        if !trimmed.is_empty() && trimmed != "item_empty" {
                            let canonical = trimmed.strip_prefix("item_").unwrap_or(trimmed);
                            if !canonical.is_empty() {
                                item_slugs.push(canonical.to_string());
                            }
                        }
                    }
                }
            }
            if saw_recognized_slot {
                events.push(DraftEvent::InventoryUpdated {
                    hero_slug: local_hero_slug,
                    item_slugs,
                });
            }
        }
    }

    if let Some(pick) = root.get("truesight_pick") {
        let side = match pick.get("side").and_then(JsonVal::as_str) {
            Some("enemy") | Some("enemies") | Some("dire") => Side::Enemies,
            _ => Side::Allies,
        };
        if let (Some(slot), Some(hero_id)) = (
            pick.get("slot").and_then(JsonVal::as_i32),
            pick.get("hero_id").and_then(JsonVal::as_i32),
        ) && (0..5).contains(&slot)
            && (1..160).contains(&hero_id)
        {
            events.push(DraftEvent::PickDetected {
                side,
                slot: slot as usize,
                hero_id: HeroId(hero_id as u16),
                role: Role::ALL.get(slot as usize).copied(),
            });
        }
    }

    if let Some(draft_node) = root.get("draft") {
        for sub in [
            Some(draft_node),
            draft_node.get("team2"),
            draft_node.get("team3"),
        ]
        .into_iter()
        .flatten()
        {
            for idx in 0..16_usize {
                let key = format!("ban{idx}_id");
                if let Some(hid) = sub.get(&key).and_then(JsonVal::as_i32)
                    && (1..160).contains(&hid)
                {
                    let ev = DraftEvent::BanDetected {
                        hero_id: HeroId(hid as u16),
                    };
                    if !events.contains(&ev) {
                        events.push(ev);
                    }
                }
            }
        }
    }
    if let Some(ban_node) = root.get("truesight_ban")
        && let Some(hid) = ban_node.get("hero_id").and_then(JsonVal::as_i32)
        && (1..160).contains(&hid)
    {
        let ev = DraftEvent::BanDetected {
            hero_id: HeroId(hid as u16),
        };
        if !events.contains(&ev) {
            events.push(ev);
        }
    }

    events
}

fn find_slot<'a>(node: &'a JsonVal, key: &str) -> Option<&'a JsonVal> {
    node.get(key)
        .or_else(|| node.get("team2").and_then(|t| t.get(key)))
        .or_else(|| node.get("team3").and_then(|t| t.get(key)))
}

fn parse_faction_name(raw: &str) -> Option<Faction> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "radiant" | "team2" | "goodguys" => Some(Faction::Radiant),
        "dire" | "team3" | "badguys" => Some(Faction::Dire),
        _ => None,
    }
}
