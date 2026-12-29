//! Item build and inventory: post-draft build view, owned items, variant selection and recommended build.

use super::derived::BuildInputsKey;
use super::{AppSession, Tracked, VariantSelection};
use std::time::{Duration, Instant};
use truesight_core::domain::{
    BuildVariant, HeroId, ItemId, RecommendedBuild, Role, Side, TEAM_SIZE,
    counter_trait_table_patch,
};
use truesight_core::math::{
    compute_next_unowned_index, is_item_owned_or_upgraded, recommend_item_build,
};
use truesight_core::ports::ItemMetaRepository;

pub(super) fn normalized_inventory_signature(items: &[ItemId]) -> Vec<u16> {
    let mut ids: Vec<u16> = items.iter().map(|id| id.0).collect();
    ids.sort_unstable();
    ids
}

/// Three GSI heartbeats (`packaging/gamestate_integration_truesight.cfg` asks for one every 30 s).
const MATCH_SILENCE: Duration = Duration::from_secs(90);

impl AppSession {
    /// Returns `true` when the bottom-left panel should display the post-draft item build bar.
    pub fn is_post_draft_build_view(&self) -> bool {
        self.midway.is_none()
            && self
                .post_draft_view_override
                .unwrap_or_else(|| self.is_match_running())
    }

    /// `true` while the game is being played, regardless of the panel the user chose to see.
    pub fn is_match_running(&self) -> bool {
        self.last_rules_state
            .as_deref()
            .map_or(self.match_bar_seen, |state| {
                matches!(
                    state,
                    "DOTA_GAMERULES_STATE_PRE_GAME" | "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS"
                )
            })
    }

    /// `true` when a match is on screen but Dota 2 has sent nothing since the app started, which
    /// means that its GSI file or launch option is missing.
    pub fn is_gsi_missing(&self) -> bool {
        self.match_bar_seen && self.last_rules_state.is_none()
    }

    /// `true` once Dota 2 has sent the state of a match.
    #[cfg(feature = "gui")]
    pub fn has_gsi_data(&self) -> bool {
        self.last_rules_state.is_some()
    }

    /// `true` while a match is running and GSI still reports it at `now`. Quitting Dota 2 or leaving to its
    /// menu sends no final state, so a match nobody reports for 90 seconds counts as over.
    pub fn is_match_live(&self, now: Instant) -> bool {
        let reported = self
            .last_rules_state_at
            .is_some_and(|at| now.saturating_duration_since(at) < MATCH_SILENCE);
        self.is_match_running() && reported
    }

    fn invalidate_inventory_on_identity_change(&mut self, new_hero_id: HeroId) {
        if self.owned_items_owner != Some(new_hero_id)
            && (!self.owned_items.is_empty() || self.owned_items_owner.is_some())
        {
            self.owned_items.clear();
            self.owned_items_owner = None;
        }
    }

    pub(super) fn apply_local_hero_identity(&mut self, id: HeroId, place_ally_pick: bool) {
        let hero_changed = self.local_player_hero != Some(id);
        self.local_player_hero = Some(id);
        self.local_player_hero_from_gsi = true;
        if hero_changed {
            self.replaced_anchor_slot = None;
            self.invalidate_inventory_on_identity_change(id);
            self.build_view_hero = None;
            if let Some(midway) = &mut self.midway {
                midway.join_local_hero(id);
            }
        }
        if place_ally_pick {
            self.apply_side_pick(Side::Allies, 0, id, None);
        }
        self.sync_local_player_target_role();
        self.sync_target_item_heroes_to_cache();
        if hero_changed && self.is_post_draft_build_view() {
            let _ = self.request_item_build_refresh_if_uncached();
        }
    }

    pub(super) fn refresh_item_build_if_hero_changed(
        &mut self,
        prev_active: Option<(HeroId, Role)>,
    ) {
        if self.is_post_draft_build_view() && self.active_build_hero() != prev_active {
            let _ = self.request_item_build_refresh_if_uncached();
        }
    }

    /// Requests a background item-build refresh when live persistence is configured and active
    /// target heroes lack cached item stats. If another sync is already in flight, keeps the
    /// request pending until `poll_sync_completion` drains it.
    pub fn request_item_build_refresh_if_uncached(&mut self) -> bool {
        self.sync_target_item_heroes_to_cache();
        if self.config_path.is_none() || !self.cache_mgr.is_target_item_heroes_uncached() {
            self.pending_item_build_refresh = false;
            return false;
        }
        if self.sync_in_flight {
            self.pending_item_build_refresh = true;
            return false;
        }
        self.pending_item_build_refresh = false;
        self.start_background_sync(false)
    }

    /// Selects an allied hero to inspect in the item build view without altering `local_player_hero`
    /// or vision replacement authority. Schedules an item refresh if already in Build view.
    pub fn select_build_view_hero(&mut self, hero_id: HeroId) {
        let changed = self.build_view_hero != Some(hero_id);
        self.build_view_hero = Some(hero_id);
        self.sync_target_item_heroes_to_cache();
        if changed && self.is_post_draft_build_view() {
            let _ = self.request_item_build_refresh_if_uncached();
        }
    }

    /// Toggles between the post-draft item build view and the suggested picks view, syncing
    /// target hero item stats in the background when live persistence is active and uncached.
    pub fn toggle_post_draft_build_view(&mut self) {
        let next = !self.is_post_draft_build_view();
        self.post_draft_view_override = Some(next);
        if next {
            let _ = self.request_item_build_refresh_if_uncached();
        } else {
            self.pending_item_build_refresh = false;
        }
    }

    /// Returns `true` when the active game patch differs from the embedded counter-trait table patch.
    pub fn is_counter_table_patch_stale(&self) -> bool {
        let patch = self.active_game_patch.trim();
        !patch.is_empty() && patch != counter_trait_table_patch()
    }

    /// Resolves the active allied hero and role for item build recommendations.
    pub fn active_build_hero(&self) -> Option<(HeroId, Role)> {
        if let Some(browse_id) = self.build_view_hero
            && let Some(found) = self
                .draft
                .allies
                .iter()
                .enumerate()
                .find_map(|(idx, slot)| {
                    slot.filter(|p| p.hero_id == browse_id)
                        .map(|p| (browse_id, p.role.unwrap_or(Role::ALL[idx])))
                })
        {
            return Some(found);
        }
        if let Some(local_id) = self.local_player_hero
            && let Some(found) = self
                .draft
                .allies
                .iter()
                .enumerate()
                .find_map(|(idx, slot)| {
                    slot.filter(|p| p.hero_id == local_id)
                        .map(|p| (local_id, p.role.unwrap_or(Role::ALL[idx])))
                })
        {
            return Some(found);
        }
        if let Some(pick) = self.draft.allies[self.draft.target_role.index()] {
            return Some((pick.hero_id, pick.role.unwrap_or(self.draft.target_role)));
        }
        self.draft
            .allies
            .iter()
            .enumerate()
            .find_map(|(idx, slot)| slot.map(|p| (p.hero_id, p.role.unwrap_or(Role::ALL[idx]))))
    }

    /// Returns the GSI inventory items belonging to [`AppSession::active_build_hero`], or `&[]`
    /// when browsing a teammate's build so local purchases never mark another hero's items owned.
    pub fn active_build_owned_items(&self) -> &[ItemId] {
        let Some((hero_id, _)) = self.active_build_hero() else {
            return &[];
        };
        let owner = self.owned_items_owner.or(self.local_player_hero);
        let owns_inventory = match owner {
            Some(owner_id) => owner_id == hero_id,
            // Without an identified inventory owner, allow fallback target inventory only when not browsing an explicit ally.
            None => self.build_view_hero.is_none(),
        };
        if owns_inventory {
            &self.owned_items
        } else {
            &[]
        }
    }

    fn is_direct_upgrade(&self, primary_item_id: ItemId, variant_item_id: ItemId) -> bool {
        self.item_repo
            .item_catalog(variant_item_id)
            .is_some_and(|entry| entry.components.contains(&primary_item_id))
    }

    /// Selects a variant item override keyed by the step's currently displayed primary item ID
    /// within the active `(hero_id, role)` build context.
    pub fn select_build_variant_for_item(
        &mut self,
        primary_item_id: ItemId,
        variant_item_id: ItemId,
    ) {
        let Some((hero_id, role)) = self.active_build_hero() else {
            return;
        };

        // If `primary_item_id` is currently the displayed variant of an existing override,
        // update that original entry (or remove it when switching back to the original primary).
        if let Some(pos) = self.selected_build_variants.iter().position(|entry| {
            entry.hero_id == hero_id
                && entry.role == role
                && entry.variant_item_id == primary_item_id
        }) {
            let orig_primary = self.selected_build_variants[pos].primary_item_id;
            if variant_item_id == orig_primary {
                self.selected_build_variants.remove(pos);
            } else if !self.is_direct_upgrade(primary_item_id, variant_item_id)
                && !self.is_direct_upgrade(orig_primary, variant_item_id)
            {
                self.selected_build_variants[pos].variant_item_id = variant_item_id;
            }
            return;
        }

        // Direct upgrades (e.g. Aghanim's Scepter -> Aghanim's Blessing) keep their child position
        // and preserve the parent step's owned state instead of swapping into the primary slot.
        if self.is_direct_upgrade(primary_item_id, variant_item_id) {
            return;
        }

        if let Some(pos) = self.selected_build_variants.iter().position(|entry| {
            entry.hero_id == hero_id
                && entry.role == role
                && entry.primary_item_id == primary_item_id
        }) {
            if variant_item_id == primary_item_id {
                self.selected_build_variants.remove(pos);
            } else {
                self.selected_build_variants[pos].variant_item_id = variant_item_id;
            }
        } else if variant_item_id != primary_item_id {
            self.selected_build_variants.push(VariantSelection {
                hero_id,
                role,
                primary_item_id,
                variant_item_id,
            });
        }
    }

    /// Selects a variant item override for a given build progression step index by resolving
    /// its current primary item ID and delegating to [`AppSession::select_build_variant_for_item`].
    pub fn select_build_variant(&mut self, step_index: usize, variant_item_id: ItemId) {
        if let Some(primary_item_id) = self
            .compute_recommended_build()
            .and_then(|build| build.steps.get(step_index).map(|s| s.item_id))
        {
            self.select_build_variant_for_item(primary_item_id, variant_item_id);
        }
    }

    /// Computes the recommended item build for the active allied hero, applying any selected variant swaps.
    ///
    /// Memoized per exact hero, role, bracket, enemies, owned items, game time, variant selections and
    /// item repository revision.
    pub fn compute_recommended_build(&self) -> Option<RecommendedBuild> {
        let (hero_id, role) = self.active_build_hero()?;
        let key = BuildInputsKey {
            hero_id,
            role,
            bracket: self.draft.bracket,
            enemy_ids: self.draft.enemies.map(|slot| slot.map(|p| p.hero_id)),
            owned_items: self.active_build_owned_items().to_vec(),
            game_time_secs: self.game_time_secs,
            variants: self
                .selected_build_variants
                .iter()
                .filter(|sel| sel.hero_id == hero_id && sel.role == role)
                .copied()
                .collect(),
            item_repo_revision: Tracked::revision(&self.item_repo),
        };
        let mut cache = self.derived.borrow_mut();
        if let Some((cached_key, build)) = &cache.build
            && *cached_key == key
        {
            return build.clone();
        }
        let build = self.compute_recommended_build_uncached();
        cache.counts.build = cache.counts.build.saturating_add(1);
        cache.build = Some((key, build.clone()));
        build
    }

    /// Computes the recommended item build from scratch, bypassing the memo.
    pub(crate) fn compute_recommended_build_uncached(&self) -> Option<RecommendedBuild> {
        let (hero_id, role) = self.active_build_hero()?;
        let owned_items = self.active_build_owned_items();
        let enemy_ids: [Option<HeroId>; TEAM_SIZE] =
            self.draft.enemies.map(|slot| slot.map(|p| p.hero_id));
        let mut build = recommend_item_build(
            &self.item_repo,
            hero_id,
            role,
            self.draft.bracket,
            &enemy_ids,
            owned_items,
            self.game_time_secs,
        )
        .ok()?;

        for sel in self
            .selected_build_variants
            .iter()
            .filter(|sel| sel.hero_id == hero_id && sel.role == role)
        {
            if self.is_direct_upgrade(sel.primary_item_id, sel.variant_item_id) {
                continue;
            }
            let Some(step) = build
                .steps
                .iter_mut()
                .find(|s| s.item_id == sel.primary_item_id)
            else {
                continue;
            };
            let Some(var_pos) = step
                .variants
                .iter()
                .position(|v| v.item_id == sel.variant_item_id)
            else {
                continue;
            };
            let chosen = step.variants.remove(var_pos);
            let old_primary = BuildVariant {
                item_id: step.item_id,
                score: step.score,
                avg_time_mins: step.avg_time_mins,
                counter_trait: step.counter_trait,
            };
            step.item_id = chosen.item_id;
            step.score = chosen.score;
            step.avg_time_mins = chosen.avg_time_mins;
            step.counter_trait = chosen.counter_trait;
            step.owned = is_item_owned_or_upgraded(&self.item_repo, chosen.item_id, owned_items);
            if let Some(entry) = self.item_repo.item_catalog(chosen.item_id) {
                step.total_components = entry.components.len();
                step.owned_components = entry
                    .components
                    .iter()
                    .filter(|c| owned_items.contains(c))
                    .count();
            } else {
                step.total_components = 0;
                step.owned_components = 0;
            }
            step.variants.insert(var_pos, old_primary);
        }

        build.next_unowned_index = compute_next_unowned_index(
            &self.item_repo,
            &build.steps,
            owned_items,
            self.game_time_secs,
        );
        Some(build)
    }

    /// Synchronizes `cache_mgr` target item `(hero, role)` pairs with the active build hero and picked allies.
    pub fn sync_target_item_heroes_to_cache(&mut self) {
        let mut hero_roles = Vec::new();
        if let Some((active_hero, active_role)) = self.active_build_hero() {
            hero_roles.push((active_hero, active_role));
        }
        for (idx, pick) in self.draft.allies.iter().enumerate() {
            if let Some(p) = pick {
                let role = p.role.unwrap_or(Role::ALL[idx]);
                if !hero_roles.contains(&(p.hero_id, role)) {
                    hero_roles.push((p.hero_id, role));
                }
            }
        }
        self.cache_mgr.set_target_item_hero_roles(hero_roles);
    }
}
