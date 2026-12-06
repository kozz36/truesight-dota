//! Deterministic scripted match: main menu, draft, strategy time, game in progress, optional post-game.
//!
//! The script is a pure function of [`ScriptConfig`]: payloads are generated lazily by
//! [`Script::step`], so a 30-minute run at 100 ms ticks never materializes 18 000 bodies at once.

use super::data::SimData;
use super::payload::{self, Frame, INVENTORY_SLOTS};
use crate::catalog::CatalogRow;

/// In-game seconds between inventory changes (one purchase step per interval).
pub const ITEM_STEP_SECS: i64 = 45;
/// Safety bound on generated ticks (about 14 hours at the default 100 ms tick and speed 1).
const MAX_TICKS: u64 = 500_000;
const BAN_COUNT: usize = 4;
/// Draft order after the bans: `true` = the local player's team (ally), `false` = the opponents.
const PICK_ORDER: [bool; 10] = [
    true, false, false, true, true, false, false, true, true, false,
];

const STATE_HERO_SELECTION: &str = "DOTA_GAMERULES_STATE_HERO_SELECTION";
const STATE_STRATEGY: &str = "DOTA_GAMERULES_STATE_STRATEGY_TIME";
const STATE_IN_PROGRESS: &str = "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS";
const STATE_POST_GAME: &str = "DOTA_GAMERULES_STATE_POST_GAME";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    MainMenu,
    HeroSelection,
    Strategy,
    InProgress,
    PostGame,
}

/// Side of the local player; Radiant is GSI `team2`, Dire is `team3`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Faction {
    Radiant,
    Dire,
}

#[derive(Debug, Clone)]
pub struct ScriptConfig {
    /// In-game seconds of the `GAME_IN_PROGRESS` phase (the clock runs `0..=duration`).
    pub duration_secs: u64,
    /// Real milliseconds between two POSTs.
    pub tick_ms: u64,
    /// In-game seconds advanced per real second.
    pub speed: f64,
    pub seed: u64,
    pub post_game: bool,
    /// Extra repeated ticks after each draft action and in the menu, strategy and post-game phases.
    pub idle_ticks: u32,
}

/// Sparsest POST interval accepted (one per minute). Keeps `index * tick_ms` timestamps and pacing
/// far from `u64` overflow for any script within `MAX_TICKS`.
pub const MAX_TICK_MS: u64 = 60_000;

impl ScriptConfig {
    /// Rejects values that cannot produce a script.
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=MAX_TICK_MS).contains(&self.tick_ms) {
            return Err(format!(
                "tick interval must be between 1 and {MAX_TICK_MS} ms"
            ));
        }
        if !self.speed.is_finite() || self.speed <= 0.0 {
            return Err("speed must be a positive number".into());
        }
        if self.duration_secs == 0 {
            return Err("duration must be at least 1 s".into());
        }
        Ok(())
    }
}

impl Default for ScriptConfig {
    fn default() -> Self {
        Self {
            duration_secs: 600,
            tick_ms: 100,
            speed: 1.0,
            seed: 1,
            post_game: true,
            idle_ticks: 2,
        }
    }
}

/// One POST of the script.
#[derive(Debug, Clone)]
pub struct Step {
    pub index: u64,
    pub phase: Phase,
    /// Game clock in milliseconds (negative during the draft); `None` in the main menu.
    pub clock_ms: Option<i64>,
    pub body: String,
}

/// The local player the script impersonates; fully determined by the seed.
#[derive(Debug, Clone)]
pub struct LocalPlayer {
    pub faction: Faction,
    pub ally_slot: usize,
    pub hero_id: u16,
    pub hero_slug: String,
}

#[derive(Debug, Clone, Copy)]
struct DraftPick {
    ally: bool,
    hero_id: u16,
}

/// SplitMix64: tiny, seedable and identical on every platform (no `rand` dependency).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, self.below(i + 1));
        }
    }
}

pub struct Script {
    cfg: ScriptConfig,
    local: LocalPlayer,
    bans: Vec<u16>,
    picks: Vec<DraftPick>,
    /// Index into `picks` of the local hero.
    local_pick: usize,
    /// Inventory snapshots; snapshot `n` is shown from clock `n * ITEM_STEP_SECS`.
    inventory: Vec<Vec<String>>,
    menu_ticks: u64,
    hero_ticks: u64,
    strategy_ticks: u64,
    game_ticks: u64,
    post_ticks: u64,
    step_ms: f64,
}

impl Script {
    pub fn new(cfg: ScriptConfig, data: &SimData) -> Result<Self, String> {
        cfg.validate()?;
        let step_ms = cfg.tick_ms as f64 * cfg.speed;
        // Bound the tick count in f64 before converting: an absurd --speed saturates the `as u64`
        // cast and the `+ 1` would overflow before the MAX_TICKS check below could report it.
        let game_ticks_f = (cfg.duration_secs as f64 * 1000.0 / step_ms).floor() + 1.0;
        if !game_ticks_f.is_finite() || game_ticks_f > MAX_TICKS as f64 {
            return Err(format!(
                "{game_ticks_f} game ticks exceed the {MAX_TICKS} limit; raise --tick-ms or --speed, or shorten --duration"
            ));
        }
        let game_ticks = game_ticks_f as u64;
        let idle = u64::from(cfg.idle_ticks) + 1;
        let (menu_ticks, hero_ticks, strategy_ticks) =
            (idle, (BAN_COUNT + PICK_ORDER.len()) as u64 * idle, 2 * idle);
        let post_ticks = if cfg.post_game { idle } else { 0 };
        let total = menu_ticks + hero_ticks + strategy_ticks + game_ticks + post_ticks;
        if total > MAX_TICKS {
            return Err(format!(
                "{total} ticks exceed the {MAX_TICKS} limit; raise --tick-ms or --speed, or shorten --duration"
            ));
        }

        let mut rng = Rng(cfg.seed);
        let mut heroes: Vec<&(u16, String)> = data.heroes.iter().collect();
        if heroes.len() < BAN_COUNT + PICK_ORDER.len() {
            return Err("the hero data has too few heroes to draft a match".into());
        }
        rng.shuffle(&mut heroes);
        let drafted = &heroes[..BAN_COUNT + PICK_ORDER.len()];
        let bans = drafted[..BAN_COUNT].iter().map(|h| h.0).collect();
        let picks: Vec<DraftPick> = PICK_ORDER
            .iter()
            .zip(&drafted[BAN_COUNT..])
            .map(|(&ally, h)| DraftPick { ally, hero_id: h.0 })
            .collect();
        let faction = if rng.below(2) == 0 {
            Faction::Radiant
        } else {
            Faction::Dire
        };
        let ally_slot = rng.below(5);
        let local_pick = picks
            .iter()
            .enumerate()
            .filter(|(_, p)| p.ally)
            .nth(ally_slot)
            .map_or(0, |(i, _)| i);
        let hero_id = picks[local_pick].hero_id;
        let hero_slug = heroes
            .iter()
            .find(|h| h.0 == hero_id)
            .map_or_else(String::new, |h| h.1.clone());
        let needed = (cfg.duration_secs as i64 / ITEM_STEP_SECS) as usize + 1;
        let inventory = plan_inventory(&mut rng, &data.items, needed);

        Ok(Self {
            local: LocalPlayer {
                faction,
                ally_slot,
                hero_id,
                hero_slug,
            },
            bans,
            picks,
            local_pick,
            inventory,
            menu_ticks,
            hero_ticks,
            strategy_ticks,
            game_ticks,
            post_ticks,
            step_ms,
            cfg,
        })
    }

    pub fn config(&self) -> &ScriptConfig {
        &self.cfg
    }

    pub fn local(&self) -> &LocalPlayer {
        &self.local
    }

    pub fn len(&self) -> u64 {
        self.menu_ticks + self.hero_ticks + self.strategy_ticks + self.game_ticks + self.post_ticks
    }

    fn clock_ms(&self, ticks_from_game_start: i64) -> i64 {
        (ticks_from_game_start as f64 * self.step_ms).round() as i64
    }

    /// Radiant is `team2`, Dire is `team3`; allies sit on the local player's team.
    fn team_of(&self, ally: bool) -> Faction {
        match (self.local.faction, ally) {
            (Faction::Radiant, true) | (Faction::Dire, false) => Faction::Radiant,
            _ => Faction::Dire,
        }
    }

    /// Draft section after `actions` ban/pick actions (bans first, then `PICK_ORDER`).
    fn draft_after(&self, actions: usize) -> serde_json::Value {
        let (mut radiant, mut dire) = (Vec::new(), Vec::new());
        for (i, &hero) in self.bans.iter().enumerate().take(actions) {
            let team = if i.is_multiple_of(2) {
                &mut radiant
            } else {
                &mut dire
            };
            team.push((false, hero));
        }
        let picked = actions.saturating_sub(BAN_COUNT);
        for pick in self.picks.iter().take(picked) {
            let team = match self.team_of(pick.ally) {
                Faction::Radiant => &mut radiant,
                Faction::Dire => &mut dire,
            };
            team.push((true, pick.hero_id));
        }
        let next_is_ban = actions < BAN_COUNT;
        let active = if next_is_ban {
            if actions.is_multiple_of(2) { 2 } else { 3 }
        } else {
            match self.picks.get(picked).map(|p| self.team_of(p.ally)) {
                Some(Faction::Radiant) | None => 2,
                Some(Faction::Dire) => 3,
            }
        };
        payload::draft(&radiant, &dire, active, !next_is_ban)
    }

    /// Generates step `index` (`0..len()`); out-of-range indices clamp to the last step.
    pub fn step(&self, index: u64) -> Step {
        let index = index.min(self.len().saturating_sub(1));
        let team_name = match self.local.faction {
            Faction::Radiant => "radiant",
            Faction::Dire => "dire",
        };
        let mut frame = Frame {
            index,
            team_name: Some(team_name),
            map: None,
            hero: None,
            inventory: None,
            draft: None,
            pick_command: None,
        };
        let idle = u64::from(self.cfg.idle_ticks) + 1;
        let hero = Some((self.local.hero_id, self.local.hero_slug.as_str()));
        let pre = self.hero_ticks + self.strategy_ticks;
        let (phase, clock_ms) = if index < self.menu_ticks {
            frame.team_name = None;
            (Phase::MainMenu, None)
        } else {
            let rel = index - self.menu_ticks;
            let clock = if rel < pre {
                self.clock_ms(rel as i64 - pre as i64)
            } else {
                self.clock_ms((rel - pre) as i64)
            };
            if rel < self.hero_ticks {
                let action = (rel / idle) as usize;
                frame.map = Some((STATE_HERO_SELECTION, clock.div_euclid(1000)));
                frame.draft = Some(self.draft_after(action + 1));
                if action >= BAN_COUNT {
                    let pick_idx = action - BAN_COUNT;
                    if rel.is_multiple_of(idle) {
                        let pick = self.picks[pick_idx];
                        let slot = self.picks[..pick_idx]
                            .iter()
                            .filter(|p| p.ally == pick.ally)
                            .count();
                        frame.pick_command = Some(serde_json::json!({
                            "side": if pick.ally { "ally" } else { "enemy" },
                            "slot": slot,
                            "hero_id": pick.hero_id,
                        }));
                    }
                    if pick_idx >= self.local_pick {
                        frame.hero = hero;
                    }
                }
                (Phase::HeroSelection, Some(clock))
            } else if rel < pre {
                frame.map = Some((STATE_STRATEGY, clock.div_euclid(1000)));
                frame.draft = Some(self.draft_after(BAN_COUNT + PICK_ORDER.len()));
                frame.hero = hero;
                frame.inventory = Some(&self.inventory[0]);
                (Phase::Strategy, Some(clock))
            } else {
                let game_rel = rel - pre;
                let (state, phase) = if game_rel < self.game_ticks {
                    (STATE_IN_PROGRESS, Phase::InProgress)
                } else {
                    (STATE_POST_GAME, Phase::PostGame)
                };
                let secs = clock.div_euclid(1000);
                let snapshot = ((secs / ITEM_STEP_SECS) as usize).min(self.inventory.len() - 1);
                frame.map = Some((state, secs));
                frame.hero = hero;
                frame.inventory = Some(&self.inventory[snapshot]);
                (phase, Some(clock))
            }
        };
        Step {
            index,
            phase,
            clock_ms,
            body: payload::build(&frame, self.cfg.tick_ms).to_string(),
        }
    }
}

/// Purchase timeline of the local hero: starting items, then component-by-component builds of
/// catalog items (each completed build swaps its components for the finished item).
fn plan_inventory(rng: &mut Rng, items: &[CatalogRow], needed: usize) -> Vec<Vec<String>> {
    let catalog: Vec<&CatalogRow> = items.iter().filter(|e| !e.is_drop).collect();
    let mut starters: Vec<&CatalogRow> = catalog
        .iter()
        .copied()
        .filter(|e| e.components.is_empty() && (1..=300).contains(&e.cost))
        .collect();
    rng.shuffle(&mut starters);
    let mut inventory: Vec<String> = starters.iter().take(3).map(|e| e.slug.clone()).collect();

    let mut builds: Vec<(Vec<String>, String)> = catalog
        .iter()
        .filter(|e| !e.components.is_empty() && (1_000..=5_000).contains(&e.cost))
        .filter_map(|e| {
            let parts: Option<Vec<String>> = e
                .components
                .iter()
                .map(|id| catalog.iter().find(|c| c.id == *id).map(|c| c.slug.clone()))
                .collect();
            parts.map(|p| (p, e.slug.clone()))
        })
        .collect();
    rng.shuffle(&mut builds);
    let add = |inv: &mut Vec<String>, slug: &str| {
        if inv.len() >= INVENTORY_SLOTS {
            inv.remove(0);
        }
        inv.push(slug.to_owned());
    };
    let mut snapshots = vec![inventory.clone()];
    'plan: for (parts, finished) in builds.iter().cycle().take(builds.len() * 64) {
        for part in parts {
            add(&mut inventory, part);
            snapshots.push(inventory.clone());
            if snapshots.len() >= needed {
                break 'plan;
            }
        }
        for part in parts {
            if let Some(pos) = inventory.iter().position(|s| s == part) {
                inventory.remove(pos);
            }
        }
        add(&mut inventory, finished);
        snapshots.push(inventory.clone());
        if snapshots.len() >= needed {
            break;
        }
    }
    snapshots
}
