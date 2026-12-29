//! Draft board operations: slot picks, swaps, role rebalancing, faction flip and hero lookup.

use super::AppSession;
use truesight_core::domain::{DraftPick, Faction, HeroId, Role, Side, TEAM_SIZE};
use truesight_core::math::MatchupMatrix;

fn hero_role_affinity(matrix: &MatchupMatrix, hero_id: HeroId, role: Role) -> f32 {
    if let Some(h) = matrix.hero(hero_id) {
        let role_bonus = h
            .primary_roles
            .iter()
            .position(|&r| r == role)
            .map(|pos| 100.0 - (pos as f32) * 8.0)
            .unwrap_or(0.0);
        role_bonus + h.meta_winrate(role) * 10.0
    } else {
        5.0
    }
}

struct RoleAssignmentSearch<'a> {
    matrix: &'a MatchupMatrix,
    heroes: &'a [HeroId],
    available_slots: &'a [usize],
    current_slots: Vec<usize>,
    best_score: f32,
    best_slots: Vec<usize>,
}

impl RoleAssignmentSearch<'_> {
    fn search(&mut self, hero_idx: usize, used_mask: u8, current_score: f32) {
        if hero_idx == self.heroes.len() {
            if current_score > self.best_score + 1e-4 {
                self.best_score = current_score;
                self.best_slots = self.current_slots.clone();
            }
            return;
        }
        for (pos, &slot) in self.available_slots.iter().enumerate() {
            if (used_mask & (1 << pos)) != 0 {
                continue;
            }
            let aff = hero_role_affinity(self.matrix, self.heroes[hero_idx], Role::ALL[slot]);
            self.current_slots.push(slot);
            self.search(hero_idx + 1, used_mask | (1 << pos), current_score + aff);
            self.current_slots.pop();
        }
    }
}

impl AppSession {
    /// Returns available heroes for `(side, slot)` matching `query`, ordered with prefix
    /// matches first and then alphabetical substring matches.
    pub fn filter_heroes_for_slot(
        &self,
        side: Side,
        slot: usize,
        query: &str,
    ) -> Vec<(HeroId, String)> {
        let q = query.trim().to_ascii_lowercase();
        let same_side_picks = match side {
            Side::Allies => &self.draft.allies,
            Side::Enemies => &self.draft.enemies,
        };
        let _ = slot;

        let mut matches: Vec<(bool, HeroId, String)> = self
            .matrix
            .heroes()
            .filter_map(|h| {
                let on_same_side = same_side_picks.iter().flatten().any(|p| p.hero_id == h.id);
                if self.draft.is_unavailable(h.id) && !on_same_side {
                    return None;
                }
                if q.is_empty() {
                    return Some((true, h.id, h.display_name.clone()));
                }
                let name_lower = h.display_name.to_ascii_lowercase();
                let slug_short = h
                    .slug
                    .strip_prefix("npc_dota_hero_")
                    .unwrap_or(&h.slug)
                    .to_ascii_lowercase();
                if name_lower.starts_with(&q) || slug_short.starts_with(&q) {
                    Some((true, h.id, h.display_name.clone()))
                } else if name_lower.contains(&q) || slug_short.contains(&q) {
                    Some((false, h.id, h.display_name.clone()))
                } else {
                    None
                }
            })
            .collect();

        matches.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2.cmp(&b.2)));
        matches
            .into_iter()
            .map(|(_, id, name)| (id, name))
            .collect()
    }

    pub fn find_hero(&self, query: &str) -> Option<HeroId> {
        let q_raw = query.trim().to_ascii_lowercase();
        let q = q_raw
            .strip_prefix("npc_dota_hero_")
            .unwrap_or(&q_raw)
            .to_string();
        if q.is_empty() {
            return None;
        }
        if let Ok(num) = q.parse::<u16>()
            && self.matrix.hero(HeroId(num)).is_some()
        {
            return Some(HeroId(num));
        }
        // Exact prefix or substring match on display_name or slug
        self.matrix
            .heroes()
            .find(|h| {
                let name = h.display_name.to_ascii_lowercase();
                let slug = h
                    .slug
                    .strip_prefix("npc_dota_hero_")
                    .unwrap_or(&h.slug)
                    .to_ascii_lowercase();
                name == q || slug == q || name.starts_with(&q) || slug.starts_with(&q)
            })
            .or_else(|| {
                self.matrix
                    .heroes()
                    .find(|h| h.display_name.to_ascii_lowercase().contains(&q))
            })
            .map(|h| h.id)
    }

    pub fn reset_draft(&mut self) {
        self.draft.clear();
        self.ally_locked_slots = [false; TEAM_SIZE];
        self.enemy_locked_slots = [false; TEAM_SIZE];
        self.manually_dismissed.clear();
        self.local_player_hero = None;
        self.local_player_hero_from_gsi = false;
        self.replaced_anchor_slot = None;
        self.build_view_hero = None;
        self.pending_item_build_refresh = false;
        self.match_bar_seen = false;
        self.vision_reset_pending = true;
        self.vision_slots = [[None; TEAM_SIZE]; 2];
        self.vision_owned.clear();
        self.game_time_secs = 0;
        self.owned_items.clear();
        self.owned_items_owner = None;
        self.selected_build_variants.clear();
        self.post_draft_view_override = None;
        self.sync_target_item_heroes_to_cache();
    }

    pub(super) fn side_picks(&self, side: Side) -> &[Option<DraftPick>; TEAM_SIZE] {
        match side {
            Side::Allies => &self.draft.allies,
            Side::Enemies => &self.draft.enemies,
        }
    }

    pub(super) fn side_picks_mut(&mut self, side: Side) -> &mut [Option<DraftPick>; TEAM_SIZE] {
        match side {
            Side::Allies => &mut self.draft.allies,
            Side::Enemies => &mut self.draft.enemies,
        }
    }

    fn side_locked_mut(&mut self, side: Side) -> &mut [bool; TEAM_SIZE] {
        match side {
            Side::Allies => &mut self.ally_locked_slots,
            Side::Enemies => &mut self.enemy_locked_slots,
        }
    }

    /// Keeps the draft aligned with the local player's allied slot.
    ///
    /// The inspected slot (`target_role`) follows the local player's hero. The comfort anchor
    /// (`comfort_slot`) is set only for a GSI-confirmed local player on an allied slot and is
    /// `None` otherwise, so manual simulations stay team-only. When that hero was manually
    /// replaced, the anchor stays on its slot (`replaced_anchor_slot`) so `PICK` reproduces the
    /// recommendation's projection. The anchor stays on that slot even while it is empty (an
    /// empty anchored slot contributes zero comfort to the headline).
    pub(super) fn sync_local_player_target_role(&mut self) {
        let slot = self.local_player_hero.and_then(|local_id| {
            self.draft
                .allies
                .iter()
                .position(|p| p.map(|d| d.hero_id) == Some(local_id))
        });
        if slot.is_some() {
            self.replaced_anchor_slot = None;
        }
        self.draft.comfort_slot = if self.local_player_hero_from_gsi {
            slot.or(self.replaced_anchor_slot)
        } else {
            None
        };
        if let Some(role) = slot.and_then(|s| Role::ALL.get(s).copied()) {
            self.draft.target_role = role;
        }
    }

    pub(super) fn rebalance_unlocked_side_roles(&mut self, side: Side) {
        let locked = match side {
            Side::Allies => self.ally_locked_slots,
            Side::Enemies => self.enemy_locked_slots,
        };
        let unlocked_slots: Vec<usize> = (0..TEAM_SIZE).filter(|&s| !locked[s]).collect();
        let unlocked_heroes: Vec<HeroId> = unlocked_slots
            .iter()
            .filter_map(|&s| self.side_picks(side)[s].map(|p| p.hero_id))
            .collect();

        if unlocked_heroes.is_empty() {
            for &s in &unlocked_slots {
                self.side_picks_mut(side)[s] = None;
            }
            self.sync_local_player_target_role();
            return;
        }

        let mut search = RoleAssignmentSearch {
            matrix: &self.matrix,
            heroes: &unlocked_heroes,
            available_slots: &unlocked_slots,
            current_slots: Vec::with_capacity(unlocked_heroes.len()),
            best_score: f32::NEG_INFINITY,
            best_slots: Vec::with_capacity(unlocked_heroes.len()),
        };
        search.search(0, 0, 0.0);
        let best_slots = search.best_slots;

        let picks = self.side_picks_mut(side);
        for &s in &unlocked_slots {
            picks[s] = None;
        }
        for (idx, &slot) in best_slots.iter().enumerate() {
            picks[slot] = Some(DraftPick {
                hero_id: unlocked_heroes[idx],
                role: Role::ALL.get(slot).copied(),
            });
        }
        self.sync_local_player_target_role();
    }

    /// Swaps two role slots on `side` and locks any occupied slots against vision re-ordering.
    pub fn swap_slots(&mut self, side: Side, slot_a: usize, slot_b: usize) {
        if slot_a >= TEAM_SIZE || slot_b >= TEAM_SIZE || slot_a == slot_b {
            return;
        }
        let prev_active_hero = self.active_build_hero();
        let (pick_a, pick_b) = {
            let picks = self.side_picks_mut(side);
            picks.swap(slot_a, slot_b);
            (
                picks[slot_a].map(|p| DraftPick {
                    hero_id: p.hero_id,
                    role: Role::ALL.get(slot_a).copied(),
                }),
                picks[slot_b].map(|p| DraftPick {
                    hero_id: p.hero_id,
                    role: Role::ALL.get(slot_b).copied(),
                }),
            )
        };
        let picks = self.side_picks_mut(side);
        picks[slot_a] = pick_a;
        picks[slot_b] = pick_b;
        let locked = self.side_locked_mut(side);
        locked[slot_a] = pick_a.is_some();
        locked[slot_b] = pick_b.is_some();
        self.sync_local_player_target_role();
        self.sync_target_item_heroes_to_cache();
        self.refresh_item_build_if_hero_changed(prev_active_hero);
    }

    pub(super) fn remove_hero_from_opposite_and_bans(&mut self, side: Side, hero_id: HeroId) {
        let opposite = match side {
            Side::Allies => Side::Enemies,
            Side::Enemies => Side::Allies,
        };
        for idx in 0..TEAM_SIZE {
            if self.side_picks(opposite)[idx].map(|p| p.hero_id) == Some(hero_id) {
                self.side_picks_mut(opposite)[idx] = None;
                self.side_locked_mut(opposite)[idx] = false;
                if opposite == Side::Allies && self.build_view_hero == Some(hero_id) {
                    self.build_view_hero = None;
                }
            }
        }
        for b in &mut self.draft.bans {
            if *b == Some(hero_id) {
                *b = None;
            }
        }
    }

    /// Manually assigns `hero_id` to `(side, slot)` and locks it; swaps if already on the same side.
    pub fn set_slot_manual(&mut self, side: Side, slot: usize, hero_id: HeroId) {
        if slot >= TEAM_SIZE {
            return;
        }
        let prev_active_hero = self.active_build_hero();
        self.manually_dismissed.retain(|&id| id != hero_id);
        if let Some(existing_slot) = self
            .side_picks(side)
            .iter()
            .position(|p| p.map(|d| d.hero_id) == Some(hero_id))
        {
            if existing_slot == slot {
                self.side_locked_mut(side)[slot] = true;
            } else {
                self.swap_slots(side, existing_slot, slot);
            }
            return;
        }

        self.remove_hero_from_opposite_and_bans(side, hero_id);

        let replaced_hero = self.side_picks(side)[slot].map(|p| p.hero_id);
        let pick = Some(DraftPick {
            hero_id,
            role: Role::ALL.get(slot).copied(),
        });
        self.side_picks_mut(side)[slot] = pick;
        self.side_locked_mut(side)[slot] = true;
        if side == Side::Allies && replaced_hero.is_some() {
            if !self.local_player_hero_from_gsi && self.local_player_hero == replaced_hero {
                self.local_player_hero = Some(hero_id);
            } else if self.local_player_hero_from_gsi && self.local_player_hero == replaced_hero {
                self.replaced_anchor_slot = Some(slot);
            }
            if self.build_view_hero == replaced_hero {
                self.build_view_hero = Some(hero_id);
            }
        }
        self.sync_local_player_target_role();
        self.sync_target_item_heroes_to_cache();
        self.refresh_item_build_if_hero_changed(prev_active_hero);
    }

    /// Clears `(side, slot)`, unlocks the slot, and suppresses vision re-adding that hero until reset.
    pub fn clear_slot_manual(&mut self, side: Side, slot: usize) {
        if slot >= TEAM_SIZE {
            return;
        }
        let prev_active_hero = self.active_build_hero();
        let old = self.side_picks_mut(side)[slot].take();
        self.side_locked_mut(side)[slot] = false;
        if let Some(pick) = old {
            if !self.manually_dismissed.contains(&pick.hero_id) {
                self.manually_dismissed.push(pick.hero_id);
            }
            if side == Side::Allies {
                if self.local_player_hero == Some(pick.hero_id) {
                    self.local_player_hero = None;
                    self.local_player_hero_from_gsi = false;
                }
                if self.replaced_anchor_slot == Some(slot) {
                    self.replaced_anchor_slot = None;
                }
                if self.build_view_hero == Some(pick.hero_id) {
                    self.build_view_hero = None;
                }
            }
        }
        self.sync_local_player_target_role();
        self.sync_target_item_heroes_to_cache();
        self.refresh_item_build_if_hero_changed(prev_active_hero);
    }

    /// Switches the user's faction and atomically swaps Allied/Enemy picks and slot locks.
    pub fn set_ally_faction(&mut self, faction: Faction) {
        if self.draft.ally_faction == faction {
            return;
        }
        let prev_active = self.active_build_hero();
        self.draft.ally_faction = faction;
        self.replaced_anchor_slot = None;
        std::mem::swap(&mut self.draft.allies, &mut self.draft.enemies);
        std::mem::swap(&mut self.ally_locked_slots, &mut self.enemy_locked_slots);
        self.vision_slots.swap(0, 1);
        for (side, _) in &mut self.vision_owned {
            *side = if *side == Side::Allies {
                Side::Enemies
            } else {
                Side::Allies
            };
        }
        if let Some(browse_id) = self.build_view_hero
            && !self
                .draft
                .allies
                .iter()
                .flatten()
                .any(|p| p.hero_id == browse_id)
        {
            self.build_view_hero = None;
        }
        self.sync_local_player_target_role();
        self.sync_target_item_heroes_to_cache();
        self.refresh_item_build_if_hero_changed(prev_active);
    }
}
