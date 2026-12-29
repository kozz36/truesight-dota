//! Data sync lifecycle: bracket and account selection, repository reload and background sync workers.

use super::AppSession;
use std::sync::{
    Arc,
    mpsc::{self, TryRecvError},
};
use truesight_adapters::sync::{BracketConfig, LocalCacheManager, save_bracket_config_to};
use truesight_core::domain::{Bracket, counter_trait_table_patch};
use truesight_core::ports::StatsRepository;

pub(crate) struct SyncCompletion {
    generation: u64,
    account_id: Option<u64>,
    result: Result<String, String>,
}

pub(super) type BackgroundSyncRunner =
    Arc<dyn Fn(LocalCacheManager, bool) -> Result<String, String> + Send + Sync>;

impl AppSession {
    #[cfg(test)]
    pub(crate) fn set_background_sync_runner<F>(&mut self, runner: F)
    where
        F: Fn(LocalCacheManager, bool) -> Result<String, String> + Send + Sync + 'static,
    {
        self.sync_runner = Arc::new(runner);
    }

    pub(super) fn reap_finished_sync_workers(&mut self) {
        let mut active = Vec::with_capacity(self.sync_workers.len());
        for handle in self.sync_workers.drain(..) {
            if handle.is_finished() {
                let _ = handle.join();
            } else {
                active.push(handle);
            }
        }
        self.sync_workers = active;
    }

    pub fn set_bracket(&mut self, bracket: Bracket) {
        self.bracket_config = BracketConfig::Explicit(bracket);
        self.draft.bracket = bracket;
        if let Ok(m) = self.cache_mgr.build_repository().load_matrix(bracket) {
            *self.matrix = m;
        }
        if let Some(path) = self.config_path.as_deref() {
            let _ = save_bracket_config_to(path, BracketConfig::Explicit(bracket));
        }
    }

    /// Restores automatic bracket selection from the linked account's OpenDota `rank_tier`.
    pub fn set_bracket_auto(&mut self) {
        self.bracket_config = BracketConfig::Auto;
        let next = self
            .cache_mgr
            .read_cached_player_bracket()
            .unwrap_or(Bracket::Legend);
        self.draft.bracket = next;
        if let Ok(m) = self.cache_mgr.build_repository().load_matrix(next) {
            *self.matrix = m;
        }
        if let Some(path) = self.config_path.as_deref() {
            let _ = save_bracket_config_to(path, BracketConfig::Auto);
        }
    }

    fn apply_auto_bracket_from_cache(&mut self) -> Option<Bracket> {
        if self.bracket_config != BracketConfig::Auto {
            return None;
        }
        let detected = self.cache_mgr.read_cached_player_bracket()?;
        if detected != self.draft.bracket {
            self.draft.bracket = detected;
            return Some(detected);
        }
        None
    }

    pub fn reload_repository(&mut self) {
        if let Ok(m) = self
            .cache_mgr
            .build_repository()
            .load_matrix(self.draft.bracket)
        {
            *self.matrix = m;
        }
        *self.item_repo = self.cache_mgr.build_item_repository();
        self.active_game_patch = self
            .cache_mgr
            .read_cached_game_patch()
            .unwrap_or_else(|| counter_trait_table_patch().to_string());
        self.db_status = self
            .cache_mgr
            .freshness_badge(LocalCacheManager::now_unix());
    }

    fn apply_account_transition(&mut self, prev_account: Option<u64>) {
        if self.cache_mgr.player_account_id != prev_account {
            self.sync_generation = self.cache_mgr.cancel_in_flight();
            self.sync_in_flight = false;
            self.sync_rx = None;
            self.reap_finished_sync_workers();
            if self.bracket_config == BracketConfig::Auto {
                self.draft.bracket = self
                    .cache_mgr
                    .read_cached_player_bracket()
                    .unwrap_or(Bracket::Legend);
            }
            self.reload_repository();
            if self.pending_item_build_refresh {
                if self.is_post_draft_build_view() {
                    let _ = self.request_item_build_refresh_if_uncached();
                } else {
                    self.pending_item_build_refresh = false;
                }
            }
        } else if !self.sync_in_flight {
            let _ = self.apply_auto_bracket_from_cache();
            self.reload_repository();
        }
    }

    pub fn set_account_id(&mut self, account_id: Option<u64>, explicit: bool) {
        let prev_account = self.cache_mgr.player_account_id;
        self.cache_mgr.set_account_id(account_id, explicit);
        self.apply_account_transition(prev_account);
    }

    pub fn set_account_auto(&mut self) {
        let prev_account = self.cache_mgr.player_account_id;
        self.cache_mgr.set_auto_account();
        self.apply_account_transition(prev_account);
    }

    pub fn start_background_sync_with<F>(&mut self, force: bool, task: F) -> bool
    where
        F: FnOnce(LocalCacheManager, bool) -> Result<String, String> + Send + 'static,
    {
        if self.sync_in_flight {
            return false;
        }
        self.sync_target_item_heroes_to_cache();
        self.reap_finished_sync_workers();
        let (generation, _) = self.cache_mgr.begin_sync_generation();
        self.sync_generation = generation;
        let account_id = self.cache_mgr.player_account_id;
        let bg_mgr = self.cache_mgr.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("truesight-sync-worker".into())
            .spawn(move || {
                let result = task(bg_mgr, force);
                let _ = tx.send(SyncCompletion {
                    generation,
                    account_id,
                    result,
                });
            }) {
            Ok(handle) => {
                self.sync_in_flight = true;
                self.sync_rx = Some(rx);
                self.sync_workers.push(handle);
                self.db_status = "DB [SYNCING...]".into();
                true
            }
            Err(_) => false,
        }
    }

    /// `true` while a sync runs or its result has not been shown yet.
    #[cfg(feature = "gui")]
    pub fn is_syncing(&self) -> bool {
        self.sync_rx.is_some() || self.last_sync_notice.is_some()
    }

    pub fn start_background_sync(&mut self, force: bool) -> bool {
        let runner = Arc::clone(&self.sync_runner);
        self.start_background_sync_with(force, move |mgr, force| runner(mgr, force))
    }

    /// Starts a non-blocking background sync (`force = false`) when a linked player's cache is
    /// missing or past the 1h TTL, preserving any fresh Meta cache.
    pub fn sync_if_player_stale(&mut self) -> bool {
        let now = LocalCacheManager::now_unix();
        if self.cache_mgr.is_player_stale(now) {
            self.start_background_sync(false)
        } else {
            false
        }
    }

    pub fn poll_sync_completion(&mut self) -> bool {
        let outcome = match self.sync_rx.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(done)) => Some(Ok(done)),
            Some(Err(TryRecvError::Disconnected)) => Some(Err(())),
            Some(Err(TryRecvError::Empty)) | None => None,
        };
        let Some(outcome) = outcome else {
            return false;
        };

        self.sync_in_flight = false;
        self.sync_rx = None;
        self.reap_finished_sync_workers();

        let Ok(done) = outcome else {
            self.db_status = format!(
                "{} · sync failed",
                self.cache_mgr
                    .freshness_badge(LocalCacheManager::now_unix())
            );
            self.drain_pending_item_build_refresh();
            return true;
        };

        if done.generation != self.sync_generation
            || done.account_id != self.cache_mgr.player_account_id
        {
            self.drain_pending_item_build_refresh();
            return true;
        }

        match done.result {
            Ok(msg) => {
                let auto_bracket = self.apply_auto_bracket_from_cache();
                let loaded = self
                    .cache_mgr
                    .build_repository()
                    .load_matrix(self.draft.bracket);
                match loaded {
                    Ok(m) if m.heroes().count() > 0 => {
                        *self.matrix = m;
                        *self.item_repo = self.cache_mgr.build_item_repository();
                        self.active_game_patch = self
                            .cache_mgr
                            .read_cached_game_patch()
                            .unwrap_or_else(|| counter_trait_table_patch().to_string());
                        self.db_status = self
                            .cache_mgr
                            .freshness_badge(LocalCacheManager::now_unix());
                        self.last_sync_notice = Some(match auto_bracket {
                            Some(b) => format!("{msg} · Bracket: {}", b.label()),
                            None => msg,
                        });
                    }
                    _ => {
                        self.db_status = format!(
                            "{} · reload failed",
                            self.cache_mgr
                                .freshness_badge(LocalCacheManager::now_unix())
                        );
                        self.last_sync_notice = Some(
                            "Sync notice: refreshed cache failed validation (using last valid model)"
                                .into(),
                        );
                    }
                }
            }
            Err(e) => {
                self.db_status = format!(
                    "{} · sync failed",
                    self.cache_mgr
                        .freshness_badge(LocalCacheManager::now_unix())
                );
                self.last_sync_notice = Some(format!("Sync notice: {e} (using last valid model)"));
            }
        }
        self.drain_pending_item_build_refresh();
        true
    }

    fn drain_pending_item_build_refresh(&mut self) {
        if self.pending_item_build_refresh {
            self.pending_item_build_refresh = false;
            if self.is_post_draft_build_view() {
                let _ = self.request_item_build_refresh_if_uncached();
            }
        }
    }

    pub fn sync_db(&mut self, force: bool) -> Result<String, String> {
        self.sync_target_item_heroes_to_cache();
        let (generation, _) = self.cache_mgr.begin_sync_generation();
        self.sync_generation = generation;
        let msg = self
            .cache_mgr
            .sync_from_opendota(force)
            .map_err(|e| e.to_string())?;
        let auto_bracket = self.apply_auto_bracket_from_cache();
        if let Ok(m) = self
            .cache_mgr
            .build_repository()
            .load_matrix(self.draft.bracket)
        {
            *self.matrix = m;
        }
        *self.item_repo = self.cache_mgr.build_item_repository();
        self.active_game_patch = self
            .cache_mgr
            .read_cached_game_patch()
            .unwrap_or_else(|| counter_trait_table_patch().to_string());
        self.db_status = self
            .cache_mgr
            .freshness_badge(LocalCacheManager::now_unix());
        Ok(match auto_bracket {
            Some(b) => format!("{msg} · Bracket: {}", b.label()),
            None => msg,
        })
    }
}
