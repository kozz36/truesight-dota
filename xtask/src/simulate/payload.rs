//! JSON builders for the Dota 2 GSI sections TrueSight reads (`provider`, `map`, `player`, `hero`,
//! `items`, `draft`) plus the adapter's custom `truesight_pick` command.
//!
//! Field names and value shapes follow Valve's Game State Integration output (string Steam64 id,
//! `team_name` in lower case, `item_<slug>` names, `empty` for free slots, `team2`/`team3` draft nodes).

use serde_json::{Map, Value, json};

/// Steam64 = Steam32 + this offset (the adapter's `normalize_steam32_id` strips it again).
const STEAM64_OFFSET: u64 = 76_561_197_960_265_728;
/// Main inventory slots reported as `slot0..slot8` (6 active + 3 backpack).
pub(super) const INVENTORY_SLOTS: usize = 9;

/// Everything one GSI POST body may carry. `None` sections are omitted, as the game omits them.
pub(super) struct Frame<'a> {
    pub index: u64,
    pub steam32: u64,
    /// `radiant` / `dire`; `None` in the main menu.
    pub team_name: Option<&'static str>,
    /// `(game_state, clock_secs)`; `None` in the main menu (no `map` section).
    pub map: Option<(&'static str, i64)>,
    /// `(hero id, hero slug)` of the local player once picked.
    pub hero: Option<(u16, &'a str)>,
    /// Slugs without the `item_` prefix.
    pub inventory: Option<&'a [String]>,
    pub draft: Option<Value>,
    pub pick_command: Option<Value>,
}

fn steam64(steam32: u64) -> String {
    (steam32 + STEAM64_OFFSET).to_string()
}

fn items(inventory: &[String]) -> Value {
    let mut node = Map::new();
    for slot in 0..INVENTORY_SLOTS {
        let name = inventory
            .get(slot)
            .map_or_else(|| "empty".to_owned(), |slug| format!("item_{slug}"));
        node.insert(format!("slot{slot}"), json!({ "name": name }));
    }
    node.insert("teleport0".into(), json!({ "name": "empty" }));
    node.insert("neutral0".into(), json!({ "name": "empty" }));
    Value::Object(node)
}

/// Builds one payload; `tick_ms` only feeds the synthetic `provider.timestamp`.
pub(super) fn build(frame: &Frame<'_>, tick_ms: u64) -> Value {
    let mut root = Map::new();
    root.insert(
        "provider".into(),
        json!({
            "name": "Dota 2",
            "appid": 570,
            "version": 47,
            "timestamp": 1_700_000_000 + frame.index * tick_ms / 1000,
        }),
    );
    let mut player = json!({
        "steamid": steam64(frame.steam32),
        "name": "TrueSight Simulator",
        "activity": if frame.map.is_some() { "playing" } else { "menu" },
    });
    if let Some(team) = frame.team_name {
        player["team_name"] = json!(team);
    }
    if let Some((state, clock)) = frame.map {
        let level = (1 + clock.max(0) / 60).min(30);
        root.insert(
            "map".into(),
            json!({
                "name": "start",
                "matchid": "9000000000",
                "game_time": clock.max(0),
                "clock_time": clock,
                "daytime": (clock.max(0) / 300) % 2 == 0,
                "game_state": state,
                "paused": false,
            }),
        );
        player["kill_list"] = json!({});
        player["kills"] = json!(clock.max(0) / 240);
        player["deaths"] = json!(clock.max(0) / 600);
        player["assists"] = json!(clock.max(0) / 180);
        player["gold"] = json!(600 + clock.max(0) * 7);
        player["gpm"] = json!(450);
        player["xpm"] = json!(520);
        if let Some((id, slug)) = frame.hero {
            root.insert(
                "hero".into(),
                json!({ "id": id, "name": slug, "level": level, "alive": true }),
            );
        }
    }
    root.insert("player".into(), player);
    if let Some(inventory) = frame.inventory {
        root.insert("items".into(), items(inventory));
    }
    if let Some(draft) = &frame.draft {
        root.insert("draft".into(), draft.clone());
    }
    if let Some(command) = &frame.pick_command {
        root.insert("truesight_pick".into(), command.clone());
    }
    Value::Object(root)
}

/// `draft` section: ban/pick ids per team node (`team2` Radiant, `team3` Dire) plus the active team.
pub(super) fn draft(
    radiant: &[(bool, u16)],
    dire: &[(bool, u16)],
    active_team: u8,
    picking: bool,
) -> Value {
    fn node(entries: &[(bool, u16)], home: bool) -> Value {
        let (mut picks, mut bans) = (0, 0);
        let mut node = Map::new();
        node.insert("home_team".into(), json!(home));
        for &(is_pick, hero) in entries {
            let (kind, n) = if is_pick {
                ("pick", &mut picks)
            } else {
                ("ban", &mut bans)
            };
            node.insert(format!("{kind}{n}_id"), json!(hero));
            node.insert(format!("{kind}{n}_class"), json!(hero));
            *n += 1;
        }
        Value::Object(node)
    }
    json!({
        "activeteam": active_team,
        "pick": picking,
        "activeteam_time_remaining": 30,
        "radiant_bonus_time": 130,
        "dire_bonus_time": 130,
        "team2": node(radiant, true),
        "team3": node(dire, false),
    })
}
