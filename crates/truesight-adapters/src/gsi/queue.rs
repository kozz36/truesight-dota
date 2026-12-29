//! Bounded draft event queue: key coalescing, critical-event preservation and overflow resync.

use std::collections::VecDeque;
use std::sync::Mutex;
use truesight_core::domain::{Faction, HeroId, Role, Side};
use truesight_core::ports::DraftEvent;

/// Queue admission, coalescing, and overflow-recovery diagnostics (no payload data).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EventQueueStats {
    pub enqueued: u64,
    pub coalesced: u64,
    pub dropped: u64,
    pub recovered_resyncs: u64,
}

type SideSlotPicks = [Option<(HeroId, Option<Role>)>; 5];

#[derive(Default)]
struct GsiStateSnapshot {
    pending_reset_state: Option<(String, i32)>,
    latest_game_state: Option<(String, i32)>,
    latest_steam32: Option<u64>,
    latest_faction: Option<Faction>,
    latest_local_hero: Option<String>,
    latest_player_mappings: Vec<(u64, Faction, String)>,
    latest_picks: [SideSlotPicks; 2],
    latest_bans: Vec<HeroId>,
    latest_inventory: Option<(Option<String>, Vec<String>)>,
}

impl GsiStateSnapshot {
    fn apply_event(&mut self, ev: &DraftEvent) -> bool {
        match ev {
            DraftEvent::GameRulesStateChanged {
                state_name,
                game_time_secs,
            } => {
                let prev = self.latest_game_state.as_ref().map(|(s, _)| s.as_str());
                let reset = (state_name == "DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD"
                    && prev != Some(state_name.as_str()))
                    || (state_name == "DOTA_GAMERULES_STATE_HERO_SELECTION"
                        && matches!(prev, Some(p) if !matches!(p, "DOTA_GAMERULES_STATE_HERO_SELECTION" | "DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD")));
                if reset {
                    self.latest_local_hero = None;
                    self.latest_player_mappings.clear();
                    self.latest_picks = Default::default();
                    self.latest_bans.clear();
                    self.latest_inventory = None;
                    self.pending_reset_state = Some((state_name.clone(), *game_time_secs));
                }
                self.latest_game_state = Some((state_name.clone(), *game_time_secs));
                reset
            }
            DraftEvent::PlayerSteamIdDetected { steam32 } => {
                self.latest_steam32 = Some(*steam32);
                false
            }
            DraftEvent::FactionDetected { faction } => {
                self.latest_faction = Some(*faction);
                false
            }
            DraftEvent::LocalPlayerHeroDetected { hero_slug } => {
                if self
                    .latest_inventory
                    .as_ref()
                    .is_some_and(|(owner, _)| owner.as_deref() != Some(hero_slug.as_str()))
                {
                    self.latest_inventory = None;
                }
                self.latest_local_hero = Some(hero_slug.clone());
                false
            }
            DraftEvent::PlayerHeroMapped {
                steam32,
                faction,
                hero_slug,
            } => {
                if let Some(entry) = self
                    .latest_player_mappings
                    .iter_mut()
                    .find(|(id, _, _)| id == steam32)
                {
                    *entry = (*steam32, *faction, hero_slug.clone());
                } else if self.latest_player_mappings.len() < 10 {
                    self.latest_player_mappings
                        .push((*steam32, *faction, hero_slug.clone()));
                }
                false
            }
            DraftEvent::PickDetected {
                side,
                slot,
                hero_id,
                role,
            } if *slot < 5 => {
                let side_idx = if matches!(side, Side::Allies) { 0 } else { 1 };
                self.latest_picks[side_idx][*slot] = Some((*hero_id, *role));
                false
            }
            DraftEvent::BanDetected { hero_id }
                if !self.latest_bans.contains(hero_id) && self.latest_bans.len() < 16 =>
            {
                self.latest_bans.push(*hero_id);
                false
            }
            DraftEvent::InventoryUpdated {
                hero_slug,
                item_slugs,
            } => {
                if hero_slug.is_some()
                    && self.latest_local_hero.is_some()
                    && hero_slug.as_deref() != self.latest_local_hero.as_deref()
                {
                    return false;
                }
                let owner = hero_slug.clone().or_else(|| self.latest_local_hero.clone());
                self.latest_inventory = Some((owner, item_slugs.clone()));
                false
            }
            _ => false,
        }
    }

    fn push_reconcile_events(
        &self,
        out: &mut Vec<DraftEvent>,
        pending_reset: Option<(String, i32)>,
    ) {
        if let Some((s, t)) = pending_reset {
            if let Some(pos) = out.iter().position(|e| matches!(e, DraftEvent::GameRulesStateChanged { state_name, .. } if state_name == &s)) {
                let existing = out.remove(pos);
                out.insert(0, existing);
            } else {
                out.insert(0, DraftEvent::GameRulesStateChanged { state_name: s, game_time_secs: t });
            }
        }
        let upsert = |list: &mut Vec<DraftEvent>, ev: DraftEvent| {
            if let Some(pos) = list.iter().position(|old| should_coalesce(old, &ev)) {
                list[pos] = ev;
            } else {
                list.push(ev);
            }
        };
        if let Some(steam32) = self.latest_steam32 {
            upsert(out, DraftEvent::PlayerSteamIdDetected { steam32 });
        }
        if let Some(faction) = self.latest_faction {
            upsert(out, DraftEvent::FactionDetected { faction });
        }
        if let Some(ref hero_slug) = self.latest_local_hero {
            upsert(
                out,
                DraftEvent::LocalPlayerHeroDetected {
                    hero_slug: hero_slug.clone(),
                },
            );
        }
        for (steam32, faction, hero_slug) in &self.latest_player_mappings {
            upsert(
                out,
                DraftEvent::PlayerHeroMapped {
                    steam32: *steam32,
                    faction: *faction,
                    hero_slug: hero_slug.clone(),
                },
            );
        }
        for hero_id in &self.latest_bans {
            upsert(out, DraftEvent::BanDetected { hero_id: *hero_id });
        }
        for (side, slots) in [Side::Allies, Side::Enemies]
            .into_iter()
            .zip(self.latest_picks.iter())
        {
            for (slot, entry) in slots.iter().enumerate() {
                if let Some((hero_id, role)) = entry {
                    upsert(
                        out,
                        DraftEvent::PickDetected {
                            side,
                            slot,
                            hero_id: *hero_id,
                            role: *role,
                        },
                    );
                }
            }
        }
        // Remove any prior queued InventoryUpdated before replaying the snapshot inventory after
        // LocalPlayerHeroDetected so fresh items always land under the reconciled hero identity.
        out.retain(|e| !matches!(e, DraftEvent::InventoryUpdated { .. }));
        if let Some((ref inv_hero, ref item_slugs)) = self.latest_inventory {
            let matches_local = match (&self.latest_local_hero, inv_hero) {
                (Some(local), Some(inv)) => local == inv,
                (Some(_), None) => false,
                (None, _) => true,
            };
            if matches_local {
                out.push(DraftEvent::InventoryUpdated {
                    hero_slug: inv_hero.clone(),
                    item_slugs: item_slugs.clone(),
                });
            }
        }
        if let Some((ref state_name, game_time_secs)) = self.latest_game_state {
            upsert(
                out,
                DraftEvent::GameRulesStateChanged {
                    state_name: state_name.clone(),
                    game_time_secs,
                },
            );
        }
    }
}

#[derive(Default)]
struct QueueInner {
    queue: VecDeque<DraftEvent>,
    capacity: usize,
    epoch: u64,
    reset_requested: bool,
    overflow_resync: bool,
    resync_pending_completion: bool,
    closed: bool,
    stats: EventQueueStats,
    gsi_snapshot: GsiStateSnapshot,
}

/// Bounded thread-safe queue with key coalescing, critical-event preservation, and resync triggers.
pub struct BoundedDraftQueue {
    inner: Mutex<QueueInner>,
}

impl BoundedDraftQueue {
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            inner: Mutex::new(QueueInner {
                queue: VecDeque::with_capacity(cap),
                capacity: cap,
                ..QueueInner::default()
            }),
        }
    }

    fn lock_inner(&self) -> std::sync::MutexGuard<'_, QueueInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn close(&self) {
        self.lock_inner().closed = true;
    }

    pub fn request_reset(&self) {
        let mut g = self.lock_inner();
        g.epoch = g.epoch.wrapping_add(1);
        g.reset_requested = true;
        g.overflow_resync = false;
        g.resync_pending_completion = false;
        g.queue.clear();
    }

    pub fn needs_reset_or_resync(&self) -> bool {
        let g = self.lock_inner();
        g.reset_requested || (g.overflow_resync && g.queue.is_empty())
    }

    pub fn begin_poll_cycle(&self) -> (u64, bool) {
        let mut g = self.lock_inner();
        if g.reset_requested {
            g.reset_requested = false;
            return (g.epoch, true);
        }
        if g.overflow_resync && g.queue.is_empty() {
            g.overflow_resync = false;
            g.resync_pending_completion = true;
            return (g.epoch, true);
        }
        (g.epoch, false)
    }

    fn push_into_inner(g: &mut QueueInner, poll_seq: u64, ev: DraftEvent) -> bool {
        if g.closed {
            return false;
        }
        if poll_seq != g.epoch {
            return true;
        }
        if let DraftEvent::LocalPlayerHeroDetected {
            hero_slug: ref new_hero,
        } = ev
        {
            g.queue.retain(|queued| {
                !matches!(
                    queued,
                    DraftEvent::InventoryUpdated { hero_slug, .. }
                        if hero_slug.as_deref() != Some(new_hero.as_str())
                )
            });
        } else if let DraftEvent::InventoryUpdated {
            hero_slug: Some(ref inv_hero),
            ..
        } = ev
        {
            let stale_for_queued_hero = g.queue.iter().any(|queued| {
                matches!(
                    queued,
                    DraftEvent::LocalPlayerHeroDetected { hero_slug }
                        if hero_slug != inv_hero
                )
            });
            if stale_for_queued_hero {
                return true;
            }
        }
        g.stats.enqueued += 1;
        if let Some(pos) = g.queue.iter().position(|old| should_coalesce(old, &ev)) {
            g.queue[pos] = ev;
            g.stats.coalesced += 1;
            if g.resync_pending_completion {
                g.resync_pending_completion = false;
                g.stats.recovered_resyncs += 1;
            }
            return true;
        }
        if g.queue.len() < g.capacity {
            g.queue.push_back(ev);
            if g.resync_pending_completion {
                g.resync_pending_completion = false;
                g.stats.recovered_resyncs += 1;
            }
        } else {
            g.overflow_resync = true;
            g.stats.dropped += 1;
            if is_critical_event(&ev)
                && let Some(idx) = g.queue.iter().position(|e| !is_critical_event(e))
            {
                g.queue.remove(idx);
                g.queue.push_back(ev);
            }
        }
        true
    }

    pub fn push_for_epoch(&self, poll_seq: u64, ev: DraftEvent) -> bool {
        let mut g = self.lock_inner();
        Self::push_into_inner(&mut g, poll_seq, ev)
    }

    pub fn record_and_push_gsi_events(&self, events: Vec<DraftEvent>) -> bool {
        let mut g = self.lock_inner();
        for mut ev in events {
            if let DraftEvent::InventoryUpdated {
                ref mut hero_slug, ..
            } = ev
                && hero_slug.is_none()
            {
                *hero_slug = g.gsi_snapshot.latest_local_hero.clone();
            }
            if g.gsi_snapshot.apply_event(&ev) {
                g.queue.retain(|queued| {
                    matches!(
                        queued,
                        DraftEvent::FactionDetected { .. }
                            | DraftEvent::PlayerSteamIdDetected { .. }
                            | DraftEvent::MidwayRunSeen { .. }
                    )
                });
            }
            if !Self::push_into_inner(&mut g, 0, ev) {
                return false;
            }
        }
        true
    }

    pub fn drain(&self) -> Vec<DraftEvent> {
        self.lock_inner().queue.drain(..).collect()
    }

    pub fn drain_and_reconcile_gsi(&self) -> Vec<DraftEvent> {
        let mut g = self.lock_inner();
        let mut out: Vec<DraftEvent> = g.queue.drain(..).collect();
        let pending_reset = g.gsi_snapshot.pending_reset_state.take();
        if g.overflow_resync {
            let snapshot = &g.gsi_snapshot;
            snapshot.push_reconcile_events(&mut out, pending_reset);
            g.overflow_resync = false;
            g.resync_pending_completion = false;
            g.stats.recovered_resyncs += 1;
        }
        out
    }

    pub fn stats(&self) -> EventQueueStats {
        self.lock_inner().stats
    }
}

fn is_reset_state(state: &str) -> bool {
    matches!(
        state,
        "DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD" | "DOTA_GAMERULES_STATE_HERO_SELECTION"
    )
}

fn is_critical_event(ev: &DraftEvent) -> bool {
    use DraftEvent::*;
    matches!(
        ev,
        GameRulesStateChanged { .. } | FactionDetected { .. } | PlayerSteamIdDetected { .. }
    )
}

fn should_coalesce(existing: &DraftEvent, incoming: &DraftEvent) -> bool {
    use DraftEvent::*;
    match (existing, incoming) {
        (FactionDetected { .. }, FactionDetected { .. })
        | (PlayerSteamIdDetected { .. }, PlayerSteamIdDetected { .. })
        | (LocalPlayerHeroDetected { .. }, LocalPlayerHeroDetected { .. })
        | (InventoryUpdated { .. }, InventoryUpdated { .. })
        | (TopBarSeen { .. }, TopBarSeen { .. })
        | (MidwayTeamSeen { .. }, MidwayTeamSeen { .. })
        | (MidwayShopSeen { .. }, MidwayShopSeen { .. })
        | (MidwayRunSeen { .. }, MidwayRunSeen { .. }) => true,
        (
            PickDetected {
                side: s1, slot: l1, ..
            },
            PickDetected {
                side: s2, slot: l2, ..
            },
        ) => s1 == s2 && l1 == l2,
        (BanDetected { hero_id: a }, BanDetected { hero_id: b }) => a == b,
        (PlayerHeroMapped { steam32: a, .. }, PlayerHeroMapped { steam32: b, .. }) => a == b,
        (
            GameRulesStateChanged { state_name: s1, .. },
            GameRulesStateChanged { state_name: s2, .. },
        ) => !is_reset_state(s1) || s1 == s2,
        _ => false,
    }
}
