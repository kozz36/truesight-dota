//! Atomic publication of staged cache files by `LocalCacheManager`.

use crate::item_repo::SeededItemMetaRepository;
use crate::sync::atomic_write_file;
use crate::sync::cache::LocalCacheManager;
use crate::sync::item_cache::parse_cached_hero_item_stats_entries;
use crate::sync::opendota::{is_valid_player_comfort_payload, parse_hero_stats_json};
use crate::sync::opendota_items::parse_opendota_item_constants_json;
use crate::sync::stratz::parse_stratz_with_synergy_json;
use std::fs;
use truesight_core::ports::PortError;

impl LocalCacheManager {
    pub(crate) fn publish_staged_cache(
        &self,
        meta_json: Option<&str>,
        stratz_json: Option<&str>,
        player_json: Option<&str>,
        player_matches_json: Option<&str>,
        player_profile_json: Option<&str>,
        now_unix: u64,
    ) -> Result<(), PortError> {
        self.publish_staged_cache_with_items(
            meta_json,
            stratz_json,
            None,
            None,
            player_json,
            player_matches_json,
            player_profile_json,
            now_unix,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn publish_staged_cache_with_items(
        &self,
        meta_json: Option<&str>,
        stratz_json: Option<&str>,
        item_constants_json: Option<&str>,
        hero_item_stats_json: Option<&str>,
        player_json: Option<&str>,
        player_matches_json: Option<&str>,
        player_profile_json: Option<&str>,
        now_unix: u64,
    ) -> Result<(), PortError> {
        let is_arr = |s: &str| {
            let t = s.trim();
            t.starts_with('[') && t.ends_with(']')
        };
        let is_obj = |s: &str| {
            let t = s.trim();
            t.starts_with('{') && t.ends_with('}')
        };
        if let Some(m) = meta_json.filter(|m| !is_arr(m) || parse_hero_stats_json(m).is_empty()) {
            let _ = m;
            return Err(PortError(
                "Invalid or truncated heroStats JSON payload".into(),
            ));
        }
        if stratz_json.is_some_and(|s| parse_stratz_with_synergy_json(s).is_empty()) {
            return Err(PortError(
                "Invalid or truncated STRATZ synergy JSON payload".into(),
            ));
        }
        let parsed_item_catalog = if let Some(ic) = item_constants_json {
            let parsed = parse_opendota_item_constants_json(ic);
            if parsed.is_empty() {
                return Err(PortError(
                    "Invalid or truncated item constants JSON payload".into(),
                ));
            }
            Some(parsed)
        } else {
            None
        };
        if let Some(his) = hero_item_stats_json {
            let mut validation_repo = SeededItemMetaRepository::new();
            if let Some(ref catalog) = parsed_item_catalog {
                validation_repo.set_custom_catalog(catalog.clone());
            } else if let Ok(existing_ic) = fs::read_to_string(self.item_constants_json_path()) {
                let parsed = parse_opendota_item_constants_json(&existing_ic);
                if !parsed.is_empty() {
                    validation_repo.set_custom_catalog(parsed);
                }
            }
            if parse_cached_hero_item_stats_entries(his, &validation_repo).is_empty() {
                return Err(PortError(
                    "Invalid or truncated hero item stats JSON payload".into(),
                ));
            }
        }
        if player_json.is_some_and(|p| {
            self.player_account_id.is_none() || !is_valid_player_comfort_payload(p)
        }) {
            return Err(PortError(
                "Invalid or truncated player comfort JSON payload".into(),
            ));
        }
        if player_matches_json.is_some_and(|pm| self.player_account_id.is_none() || !is_arr(pm)) {
            return Err(PortError(
                "Invalid or truncated player matches JSON payload".into(),
            ));
        }
        if player_profile_json.is_some_and(|pp| self.player_account_id.is_none() || !is_obj(pp)) {
            return Err(PortError(
                "Invalid or truncated player profile JSON payload".into(),
            ));
        }

        let mut state = self.coordinator.lock().unwrap_or_else(|e| e.into_inner());
        let superseded = self.sync_generation > 0
            && (self.sync_generation < state.latest_started_gen
                || self.sync_generation < state.latest_committed_meta_gen);
        if self.is_cancelled() || superseded {
            return Err(PortError("Sync superseded by newer generation".into()));
        }

        if meta_json.is_some()
            || stratz_json.is_some()
            || item_constants_json.is_some()
            || hero_item_stats_json.is_some()
        {
            fs::create_dir_all(&self.cache_dir).map_err(|e| PortError(e.to_string()))?;
        }
        if let Some(m_body) = meta_json {
            atomic_write_file(&self.meta_json_path(), m_body)?;
            atomic_write_file(
                &self.metadata_path(),
                &format!("meta_sync_unix={now_unix}\n"),
            )?;
            state.latest_committed_meta_gen =
                state.latest_committed_meta_gen.max(self.sync_generation);
        }
        if let Some(s_body) = stratz_json {
            atomic_write_file(&self.stratz_synergy_json_path(), s_body)?;
            state.latest_committed_meta_gen =
                state.latest_committed_meta_gen.max(self.sync_generation);
        }
        if let Some(ic_body) = item_constants_json {
            atomic_write_file(&self.item_constants_json_path(), ic_body)?;
            state.latest_committed_meta_gen =
                state.latest_committed_meta_gen.max(self.sync_generation);
        }
        if let Some(his_body) = hero_item_stats_json {
            atomic_write_file(&self.hero_item_stats_json_path(), his_body)?;
            state.latest_committed_meta_gen =
                state.latest_committed_meta_gen.max(self.sync_generation);
        }
        if (player_json.is_some() || player_matches_json.is_some() || player_profile_json.is_some())
            && let (Some(p_dir), Some(p_path), Some(pm_meta), Some(m_path), Some(prof_path)) = (
                self.player_dir(),
                self.player_json_path(),
                self.player_metadata_path(),
                self.player_matches_json_path(),
                self.player_profile_json_path(),
            )
        {
            fs::create_dir_all(&p_dir).map_err(|e| PortError(e.to_string()))?;
            if let Some(pm_body) = player_matches_json {
                atomic_write_file(&m_path, pm_body)?;
            }
            if let Some(prof_body) = player_profile_json {
                atomic_write_file(&prof_path, prof_body)?;
            }
            if let Some(p_body) = player_json {
                atomic_write_file(&p_path, p_body)?;
                atomic_write_file(&pm_meta, &format!("player_sync_unix={now_unix}\n"))?;
            }
        }
        Ok(())
    }

    pub fn write_cached_files(
        &self,
        meta_json: Option<&str>,
        player_json: Option<&str>,
        now_unix: u64,
    ) -> Result<(), PortError> {
        self.publish_staged_cache(meta_json, None, player_json, None, None, now_unix)
    }
}
