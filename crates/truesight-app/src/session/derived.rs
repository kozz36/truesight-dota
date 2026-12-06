//! Revision-tracked wrapper and memoized derived state (analysis, recommendations, item build).

use super::{AppSession, VariantSelection};
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicU64, Ordering};
use truesight_core::domain::{
    Bracket, DraftState, HeroId, ItemId, RecommendedBuild, Role, TEAM_SIZE,
};
use truesight_core::math::{
    DraftAnalysis5v5, HeroRecommendation, ModelWeights, evaluate_draft_5v5, recommend_heroes,
};
use truesight_core::ports::ItemMetaRepository;

static NEXT_REVISION: AtomicU64 = AtomicU64::new(1);

/// Wraps a value so every mutable access is observable through a process-unique revision.
///
/// Reads go through [`Deref`] untouched. Any [`DerefMut`] access (assignment through `*`, in-place
/// edits such as `upsert_hero`) stamps a fresh revision from a global counter, so derived-state
/// caches keyed on [`Tracked::revision`] can never serve a value computed from older contents,
/// even when whole wrappers are swapped.
pub struct Tracked<T> {
    value: T,
    revision: u64,
}

impl<T> Tracked<T> {
    pub fn new(value: T) -> Self {
        Self {
            value,
            revision: NEXT_REVISION.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// Returns the revision stamped by the latest construction or mutable access.
    pub fn revision(this: &Self) -> u64 {
        this.revision
    }
}

impl<T> Deref for Tracked<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> DerefMut for Tracked<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.revision = NEXT_REVISION.fetch_add(1, Ordering::Relaxed);
        &mut self.value
    }
}

impl<T: ItemMetaRepository> ItemMetaRepository for Tracked<T> {
    fn item_catalog(&self, item_id: ItemId) -> Option<&truesight_core::domain::ItemCatalogEntry> {
        self.value.item_catalog(item_id)
    }

    fn hero_item_stats(
        &self,
        hero_id: HeroId,
        role: Role,
        bracket: Bracket,
    ) -> Result<Vec<truesight_core::domain::HeroItemStat>, truesight_core::ports::PortError> {
        self.value.hero_item_stats(hero_id, role, bracket)
    }

    fn hero_item_late_fallback_tiers(
        &self,
        hero_id: HeroId,
        role: Role,
        bracket: Bracket,
    ) -> Vec<Vec<truesight_core::domain::HeroItemStat>> {
        self.value
            .hero_item_late_fallback_tiers(hero_id, role, bracket)
    }
}

/// Number of times each memoized derived value was actually computed (not served from cache).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DerivedComputeCounts {
    pub analysis: u32,
    pub allied_recs: u32,
    pub enemy_recs: u32,
    pub build: u32,
}

/// Exact inputs of the 5v5 analysis and both recommendation lists.
#[derive(Clone, PartialEq)]
pub(super) struct DraftInputsKey {
    draft: DraftState,
    weights: ModelWeights,
    matrix_revision: u64,
}

/// Exact inputs of the recommended item build for the active allied hero.
#[derive(Clone, PartialEq)]
pub(super) struct BuildInputsKey {
    pub(super) hero_id: HeroId,
    pub(super) role: Role,
    pub(super) bracket: Bracket,
    pub(super) enemy_ids: [Option<HeroId>; TEAM_SIZE],
    pub(super) owned_items: Vec<ItemId>,
    pub(super) game_time_secs: i32,
    pub(super) variants: Vec<VariantSelection>,
    pub(super) item_repo_revision: u64,
}

/// Full enemy candidate list computed for one target role.
pub(super) type EnemyRecsForRole = (Role, Vec<HeroRecommendation>);

/// Memoized per-frame derived state. Each entry is valid only for the exact key it was computed
/// from; a differing key recomputes, so there is no invalidation hook to forget. Recommendation
/// lists hold every candidate (sort order is total), and callers receive a prefix.
#[derive(Default)]
pub(super) struct DerivedCache {
    analysis: Option<(DraftInputsKey, DraftAnalysis5v5)>,
    allied: Option<(DraftInputsKey, Vec<HeroRecommendation>)>,
    enemy: Option<(DraftInputsKey, Vec<EnemyRecsForRole>)>,
    pub(super) build: Option<(BuildInputsKey, Option<RecommendedBuild>)>,
    pub(super) counts: DerivedComputeCounts,
}

impl AppSession {
    fn draft_inputs_key(&self) -> DraftInputsKey {
        DraftInputsKey {
            draft: self.draft,
            weights: self.weights,
            matrix_revision: Tracked::revision(&self.matrix),
        }
    }

    /// Returns how many times each memoized derived value has been computed since startup.
    pub fn derived_compute_counts(&self) -> DerivedComputeCounts {
        self.derived.borrow().counts
    }

    /// Evaluates top enemy draft candidates for `enemy_role` using neutral comfort (`0.0`).
    ///
    /// Memoized per exact draft, weights and matrix revision; see `recommend_enemy_heroes_uncached`.
    pub fn recommend_enemy_heroes(
        &self,
        enemy_role: Role,
        top_n: usize,
    ) -> Vec<HeroRecommendation> {
        let key = self.draft_inputs_key();
        let mut cache = self.derived.borrow_mut();
        if cache.enemy.as_ref().is_none_or(|(k, _)| *k != key) {
            cache.enemy = Some((key, Vec::new()));
        }
        let known = cache
            .enemy
            .as_ref()
            .and_then(|(_, by_role)| by_role.iter().find(|(role, _)| *role == enemy_role))
            .is_some();
        if !known {
            let all = self.recommend_enemy_heroes_uncached(enemy_role, usize::MAX);
            cache.counts.enemy_recs = cache.counts.enemy_recs.saturating_add(1);
            if let Some((_, by_role)) = cache.enemy.as_mut() {
                by_role.push((enemy_role, all));
            }
        }
        cache
            .enemy
            .as_ref()
            .and_then(|(_, by_role)| by_role.iter().find(|(role, _)| *role == enemy_role))
            .map(|(_, recs)| recs.iter().take(top_n).cloned().collect())
            .unwrap_or_default()
    }

    /// Computes enemy candidates from scratch (neutral comfort `0.0`), bypassing the memo.
    pub(crate) fn recommend_enemy_heroes_uncached(
        &self,
        enemy_role: Role,
        top_n: usize,
    ) -> Vec<HeroRecommendation> {
        let mut enemy_draft = DraftState {
            ally_faction: self.draft.ally_faction.opposite(),
            allies: self.draft.enemies,
            enemies: self.draft.allies,
            bans: self.draft.bans,
            bracket: self.draft.bracket,
            target_role: enemy_role,
            comfort_slot: None,
        };
        enemy_draft.target_role = enemy_role;
        let mut enemy_weights = self.weights;
        enemy_weights.comfort_weight = 0.0;
        let mut recs = recommend_heroes(&enemy_draft, &self.matrix, &enemy_weights, top_n);
        for rec in &mut recs {
            rec.comfort_delta = 0.0;
        }
        recs
    }

    /// Returns the memoized 5v5 analysis for the current draft, weights and matrix.
    pub fn evaluate_analysis(&self) -> DraftAnalysis5v5 {
        let key = self.draft_inputs_key();
        let mut cache = self.derived.borrow_mut();
        if let Some((cached_key, analysis)) = &cache.analysis
            && *cached_key == key
        {
            return analysis.clone();
        }
        let analysis = evaluate_draft_5v5(&self.draft, &self.matrix, &self.weights);
        cache.counts.analysis = cache.counts.analysis.saturating_add(1);
        cache.analysis = Some((key, analysis.clone()));
        analysis
    }

    /// Returns the memoized top `top_n` allied candidates for `draft.target_role`.
    ///
    /// Equal to `recommend_heroes(&draft, &matrix, &weights, top_n)`, so `Projected Win%` keeps exact
    /// parity with [`AppSession::evaluate_analysis`].
    pub fn recommend_allied_heroes(&self, top_n: usize) -> Vec<HeroRecommendation> {
        let key = self.draft_inputs_key();
        let mut cache = self.derived.borrow_mut();
        if cache.allied.as_ref().is_none_or(|(k, _)| *k != key) {
            let all = recommend_heroes(&self.draft, &self.matrix, &self.weights, usize::MAX);
            cache.counts.allied_recs = cache.counts.allied_recs.saturating_add(1);
            cache.allied = Some((key, all));
        }
        cache
            .allied
            .as_ref()
            .map(|(_, recs)| recs.iter().take(top_n).cloned().collect())
            .unwrap_or_default()
    }

    pub fn evaluate(&self) -> (DraftAnalysis5v5, Vec<HeroRecommendation>) {
        (self.evaluate_analysis(), self.recommend_allied_heroes(6))
    }
}
