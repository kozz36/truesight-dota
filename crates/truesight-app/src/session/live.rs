//! Live draft sources: GSI and vision event application, runtime health and source polling.

use super::AppSession;
use super::build::normalized_inventory_signature;
use truesight_adapters::gsi::BoundedGsiListener;
use truesight_adapters::vision::{BoundedVisionWorker, CaptureAvailability, VisionCaptureMode};
use truesight_core::domain::{DraftPick, HeroId, ItemId, Role, Side, TEAM_SIZE};
use truesight_core::ports::{DraftEvent, DraftEventSource};

impl AppSession {
    /// Updates UI/CLI capture capability indicators from the platform capture factory.
    pub fn set_vision_availability(&mut self, availability: &CaptureAvailability) {
        self.vision_available = availability.is_available();
        self.vision_error = false;
        self.vision_status = availability.badge_label().to_string();
        self.vision_detail = availability.summary().to_string();
        self.vision_backend = availability.is_available().then(|| availability.backend());
        self.last_runtime_health = None;
    }

    fn apply_runtime_health(
        &mut self,
        health: truesight_adapters::vision::CaptureRuntimeHealth,
    ) -> bool {
        if self.last_runtime_health.as_ref() == Some(&health) {
            return false;
        }
        let backend = self
            .vision_backend
            .unwrap_or(if cfg!(target_os = "windows") {
                truesight_adapters::vision::CaptureBackendKind::WindowsNative
            } else if cfg!(target_os = "linux") {
                truesight_adapters::vision::CaptureBackendKind::X11
            } else {
                truesight_adapters::vision::CaptureBackendKind::Unsupported
            });
        let next_available = health.is_capturing();
        let next_error = health.is_error();
        let next_status = health.status_badge(backend);
        let next_detail = health.summary();
        let visual_changed = self.vision_available != next_available
            || self.vision_error != next_error
            || self.vision_status != next_status
            || self.vision_detail != next_detail;
        self.vision_available = next_available;
        self.vision_error = next_error;
        self.vision_status = next_status;
        self.vision_detail = next_detail;
        self.last_runtime_health = Some(health);
        visual_changed
    }

    pub fn apply_event(&mut self, event: DraftEvent) {
        match event {
            DraftEvent::GameRulesStateChanged {
                state_name,
                game_time_secs,
            } => {
                let was_build_view = self.is_post_draft_build_view();
                self.last_gsi_state = format!("{state_name} (t={game_time_secs}s)");
                let entered_wait_for_players = state_name
                    == "DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD"
                    && self.last_rules_state.as_deref() != Some(state_name.as_str());
                let entered_new_hero_selection = state_name
                    == "DOTA_GAMERULES_STATE_HERO_SELECTION"
                    && matches!(
                        self.last_rules_state.as_deref(),
                        Some(prev)
                            if !matches!(
                                prev,
                                "DOTA_GAMERULES_STATE_HERO_SELECTION"
                                    | "DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD"
                            )
                    );
                if entered_wait_for_players || entered_new_hero_selection {
                    self.reset_draft();
                }
                self.game_time_secs = game_time_secs;
                self.last_rules_state = Some(state_name);
                self.last_rules_state_at = Some(std::time::Instant::now());
                if !was_build_view && self.is_post_draft_build_view() {
                    let _ = self.request_item_build_refresh_if_uncached();
                }
            }
            DraftEvent::FactionDetected { faction } => {
                self.set_ally_faction(faction);
            }
            DraftEvent::PlayerSteamIdDetected { steam32 } => {
                if !self.cache_mgr.explicit_override
                    && self.cache_mgr.player_account_id != Some(steam32)
                {
                    self.set_account_id(Some(steam32), false);
                    let _ = self.sync_if_player_stale();
                }
            }
            DraftEvent::LocalPlayerHeroDetected { hero_slug } => {
                if let Some(id) = self.find_hero(&hero_slug) {
                    self.apply_local_hero_identity(id, true);
                }
            }
            DraftEvent::PlayerHeroMapped {
                steam32,
                faction,
                hero_slug,
            } => {
                if self.cache_mgr.player_account_id == Some(steam32) {
                    self.set_ally_faction(faction);
                    if let Some(id) = self.find_hero(&hero_slug) {
                        self.apply_local_hero_identity(id, false);
                    }
                }
            }
            DraftEvent::PickDetected {
                side,
                slot,
                hero_id,
                role,
            } => {
                self.vision_owned.retain(|&(_, id)| id != hero_id);
                self.apply_side_pick(side, slot, hero_id, role);
            }
            DraftEvent::TopBarSeen { playing } => {
                let was_build_view = self.is_post_draft_build_view();
                self.match_bar_seen = playing;
                if !was_build_view && self.is_post_draft_build_view() {
                    let _ = self.request_item_build_refresh_if_uncached();
                }
            }
            DraftEvent::BanDetected { hero_id } => {
                if !self.draft.is_unavailable(hero_id) {
                    let _ = self.draft.toggle_ban(hero_id);
                }
            }
            DraftEvent::InventoryUpdated {
                hero_slug,
                item_slugs,
            } => {
                let explicit_owner = match hero_slug.as_deref() {
                    Some(slug) => match self.find_hero(slug) {
                        Some(id) => Some(id),
                        None => return,
                    },
                    None => None,
                };
                if let (Some(local_id), Some(inv_owner)) = (self.local_player_hero, explicit_owner)
                    && local_id != inv_owner
                {
                    return;
                }
                if let Some(owner_id) = explicit_owner.or(self.local_player_hero) {
                    self.owned_items_owner = Some(owner_id);
                }
                let new_items: Vec<ItemId> = item_slugs
                    .iter()
                    .filter_map(|slug| {
                        let shop = self.item_repo.item_by_slug(slug).map(|e| e.id);
                        shop.or_else(|| truesight_adapters::midway::event_item_by_slug(slug))
                    })
                    .collect();
                let inventory_changed = normalized_inventory_signature(&new_items)
                    != normalized_inventory_signature(&self.owned_items);
                self.owned_items = new_items;
                if inventory_changed {
                    self.build_view_hero = None;
                }
            }
            DraftEvent::MidwayTeamSeen { heroes, picking } => {
                self.see_midway_team(heroes, picking);
            }
            DraftEvent::MidwayShopSeen { offers } => self.see_midway_shop(offers),
            DraftEvent::MidwayRunSeen { run } => self.see_midway_run(run),
            DraftEvent::DraftReset => {
                self.reset_draft();
            }
            _ => {}
        }
    }

    pub(super) fn apply_side_pick(
        &mut self,
        side: Side,
        _slot: usize,
        hero_id: HeroId,
        _fallback_role: Option<Role>,
    ) {
        if self.manually_dismissed.contains(&hero_id) {
            return;
        }
        if self
            .side_picks(side)
            .iter()
            .flatten()
            .any(|p| p.hero_id == hero_id)
        {
            return;
        }

        self.remove_hero_from_opposite_and_bans(side, hero_id);

        let locked = match side {
            Side::Allies => self.ally_locked_slots,
            Side::Enemies => self.enemy_locked_slots,
        };
        let picks = self.side_picks(side);
        let empty_slot = (0..TEAM_SIZE)
            .find(|&idx| !locked[idx] && picks[idx].is_none())
            .or_else(|| (0..TEAM_SIZE).find(|&idx| picks[idx].is_none()));

        if let Some(dst) = empty_slot {
            self.side_picks_mut(side)[dst] = Some(DraftPick {
                hero_id,
                role: Role::ALL.get(dst).copied(),
            });
            self.rebalance_unlocked_side_roles(side);
            self.sync_target_item_heroes_to_cache();
        }
    }

    // Reconcile a whole poll before removing identities: a hero can move to another
    // physical portrait in the same batch, including when all role slots are full.
    // Missing events are not removals (death/occlusion grace belongs to the adapter).
    pub(crate) fn apply_vision_events(&mut self, events: Vec<DraftEvent>) {
        let prev_active_hero = self.active_build_hero();
        // Cached observations support retirement only; replaying them as additions
        // would undo manual replacements and subsequent GSI side corrections.
        let mut fresh_slots = [[None; TEAM_SIZE]; 2];
        for event in events {
            if matches!(event, DraftEvent::TopBarSeen { .. }) {
                self.apply_event(event);
                continue;
            }
            if let DraftEvent::PickDetected {
                side,
                slot,
                hero_id,
                ..
            } = event
                && slot < TEAM_SIZE
            {
                let index = usize::from(side == Side::Enemies);
                self.vision_slots[index][slot] = Some(hero_id);
                fresh_slots[index][slot] = Some(hero_id);
            }
        }
        let previous_picks = [self.draft.allies, self.draft.enemies];
        for (index, side) in [Side::Allies, Side::Enemies].into_iter().enumerate() {
            let observed = self.vision_slots[index];
            let locked = match side {
                Side::Allies => self.ally_locked_slots,
                Side::Enemies => self.enemy_locked_slots,
            };
            for (slot, &is_locked) in locked.iter().enumerate() {
                if let Some(pick) = self.side_picks(side)[slot]
                    && self.vision_owned.contains(&(side, pick.hero_id))
                    && !observed.contains(&Some(pick.hero_id))
                    && !is_locked
                    && self.local_player_hero != Some(pick.hero_id)
                {
                    self.side_picks_mut(side)[slot] = None;
                    if side == Side::Allies && self.build_view_hero == Some(pick.hero_id) {
                        self.build_view_hero = None;
                    }
                }
            }
            self.vision_owned
                .retain(|&(owner_side, id)| owner_side != side || observed.contains(&Some(id)));
        }
        for (index, side) in [Side::Allies, Side::Enemies].into_iter().enumerate() {
            for hero_id in fresh_slots[index].into_iter().flatten() {
                if self
                    .side_picks(side)
                    .iter()
                    .flatten()
                    .any(|p| p.hero_id == hero_id)
                {
                    continue;
                }
                // Vision cannot move a user-locked hero or the authoritative local hero
                // from the opposite team. Ordinary automatic placement remains shared.
                let opposite = if side == Side::Allies {
                    Side::Enemies
                } else {
                    Side::Allies
                };
                let locked = match opposite {
                    Side::Allies => self.ally_locked_slots,
                    Side::Enemies => self.enemy_locked_slots,
                };
                if self
                    .side_picks(opposite)
                    .iter()
                    .enumerate()
                    .any(|(slot, pick)| {
                        pick.is_some_and(|p| p.hero_id == hero_id)
                            && (locked[slot] || self.local_player_hero == Some(hero_id))
                    })
                {
                    continue;
                }
                self.apply_side_pick(side, 0, hero_id, None);
                if self
                    .side_picks(side)
                    .iter()
                    .flatten()
                    .any(|p| p.hero_id == hero_id)
                    && !self.vision_owned.contains(&(side, hero_id))
                {
                    self.vision_owned.push((side, hero_id));
                }
            }
        }
        // Compare after both sides are processed: a pick can also remove a hero
        // from the opposite side, even if the destination has no free slot.
        for (side, previous) in [Side::Allies, Side::Enemies]
            .into_iter()
            .zip(previous_picks)
        {
            if self.side_picks(side) != &previous {
                self.rebalance_unlocked_side_roles(side);
            }
        }
        self.sync_target_item_heroes_to_cache();
        self.refresh_item_build_if_hero_changed(prev_active_hero);
    }

    pub fn poll_live_sources(
        &mut self,
        gsi_listener: Option<&mut BoundedGsiListener>,
        vision_worker: Option<&mut BoundedVisionWorker>,
    ) -> bool {
        let mut changed = self.poll_sync_completion();
        if let Some(listener) = gsi_listener {
            listener.set_sharing(self.share_gsi == Some(true));
            for ev in listener.poll_events().unwrap_or_default() {
                self.apply_event(ev);
                changed = true;
            }
        }
        if let Some(worker) = vision_worker {
            if self.vision_reset_pending {
                worker.reset();
                self.vision_reset_pending = false;
                changed = true;
            }
            // Suppressed prevents new vision picks before hero selection / post-game while preserving
            // prior draft picks until WAIT_FOR_PLAYERS_TO_LOAD or HERO_SELECTION starts a new match.
            let capture_mode = match self.last_rules_state.as_deref() {
                // The event has its own top bar and shop, in every phase of a run.
                _ if self.midway.is_some() => VisionCaptureMode::Midway,
                Some(
                    "DOTA_GAMERULES_STATE_INIT"
                    | "DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD"
                    | "DOTA_GAMERULES_STATE_CUSTOM_GAME_SETUP"
                    | "DOTA_GAMERULES_STATE_POST_GAME"
                    | "DOTA_GAMERULES_STATE_DISCONNECT",
                ) => VisionCaptureMode::Suppressed,
                Some(
                    "DOTA_GAMERULES_STATE_HERO_SELECTION" | "DOTA_GAMERULES_STATE_STRATEGY_TIME",
                ) => VisionCaptureMode::DraftOnly,
                _ => VisionCaptureMode::Any,
            };
            worker.set_capture_mode(capture_mode);
            worker.set_ally_faction(self.draft.ally_faction);
            if let Ok(events) = worker.poll_events()
                && capture_mode != VisionCaptureMode::Suppressed
            {
                changed |= !events.is_empty();
                if capture_mode == VisionCaptureMode::Midway {
                    events.into_iter().for_each(|event| self.apply_event(event));
                } else {
                    self.apply_vision_events(events);
                }
            }
            if self.apply_runtime_health(worker.runtime_health()) {
                changed = true;
            }
            let next_strip = if capture_mode == VisionCaptureMode::Suppressed {
                None
            } else {
                worker.capture_strip_rect()
            };
            if self.active_capture_strip_rect != next_strip {
                self.active_capture_strip_rect = next_strip;
                changed = true;
            }
        }
        changed
    }
}
