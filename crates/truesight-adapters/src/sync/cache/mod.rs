//! `LocalCacheManager`: cache directory layout, TTL freshness, tokens and sync-generation state.

mod publish;
mod repository;
mod sync_flow;

use crate::item_repo::SeededItemMetaRepository;
use crate::platform::{PlatformEnv, resolve_cache_dir_for};
use crate::sync::account::{detect_local_steam_vdf, normalize_steam32_id};
use crate::sync::config::{AccountLinkConfig, load_account_config};
use crate::sync::item_cache::{
    is_hero_role_covered_in_keys, parse_cached_hero_item_stats_entries, role_to_cache_idx,
};
use crate::sync::opendota::parse_player_rank_tier_json;
use crate::sync::stratz::extract_jwt_exp_unverified;
use crate::sync::stratz_items::StratzBracketBucket;
use crate::sync::{META_TTL_SECS, PLAYER_TTL_SECS, atomic_write_file};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use truesight_core::domain::{Bracket, HeroId, Role};
use truesight_core::ports::PortError;

#[derive(Debug, Default)]
struct CacheSyncState {
    latest_started_gen: u64,
    latest_committed_meta_gen: u64,
}

type CacheCoordinatorEntry = (PathBuf, Arc<Mutex<CacheSyncState>>);

fn coordinator_for_dir(dir: &Path) -> Arc<Mutex<CacheSyncState>> {
    static REGISTRY: OnceLock<Mutex<Vec<CacheCoordinatorEntry>>> = OnceLock::new();
    let reg = REGISTRY.get_or_init(|| Mutex::new(Vec::new()));
    let mut list = reg.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, coord)) = list.iter().find(|(p, _)| p == dir) {
        return Arc::clone(coord);
    }
    let coord = Arc::new(Mutex::new(CacheSyncState::default()));
    list.push((dir.to_path_buf(), Arc::clone(&coord)));
    coord
}

#[derive(Debug, Clone)]
pub struct LocalCacheManager {
    pub cache_dir: PathBuf,
    pub player_account_id: Option<u64>,
    pub explicit_override: bool,
    pub explicitly_unlinked: bool,
    pub stratz_api_token: Option<String>,
    pub stratz_token_exp: Option<u64>,
    pub target_item_hero_ids: Vec<HeroId>,
    pub target_item_hero_roles: Vec<(HeroId, Role)>,
    sync_generation: u64,
    cancel_token: Arc<AtomicBool>,
    coordinator: Arc<Mutex<CacheSyncState>>,
}

impl Default for LocalCacheManager {
    fn default() -> Self {
        Self::auto_detected()
    }
}

impl LocalCacheManager {
    fn default_cache_dir() -> PathBuf {
        resolve_cache_dir_for(std::env::consts::OS, &PlatformEnv::from_process())
    }

    pub fn new(player_account_id: u64) -> Self {
        Self {
            explicit_override: true,
            ..Self::with_optional_account(
                Self::default_cache_dir(),
                normalize_steam32_id(player_account_id),
            )
        }
    }

    pub fn auto_detected() -> Self {
        let dir = Self::default_cache_dir();
        match load_account_config() {
            AccountLinkConfig::Explicit(id) => Self {
                explicit_override: true,
                ..Self::with_optional_account(dir, Some(id))
            },
            AccountLinkConfig::Unlinked => Self {
                explicit_override: true,
                explicitly_unlinked: true,
                ..Self::with_optional_account(dir, None)
            },
            AccountLinkConfig::Auto => Self::with_optional_account(dir, detect_local_steam_vdf()),
        }
    }

    pub fn with_dir(cache_dir: PathBuf, player_account_id: u64) -> Self {
        Self::with_optional_account(cache_dir, normalize_steam32_id(player_account_id))
    }

    pub fn with_optional_account(cache_dir: PathBuf, player_account_id: Option<u64>) -> Self {
        let coordinator = coordinator_for_dir(&cache_dir);
        Self {
            cache_dir,
            player_account_id: player_account_id.and_then(normalize_steam32_id),
            explicit_override: false,
            explicitly_unlinked: false,
            stratz_api_token: None,
            stratz_token_exp: None,
            target_item_hero_ids: Vec::new(),
            target_item_hero_roles: Vec::new(),
            sync_generation: 0,
            cancel_token: Arc::new(AtomicBool::new(false)),
            coordinator,
        }
    }

    /// Resolves the active STRATZ API bearer token against the current wall-clock time,
    /// giving precedence to `STRATZ_API_TOKEN` and rejecting expired persisted tokens.
    pub fn effective_stratz_token(&self) -> Option<String> {
        self.effective_stratz_token_at(Self::now_unix())
    }

    /// Resolves the active STRATZ API bearer token at `now_unix_secs`.
    pub fn effective_stratz_token_at(&self, now_unix_secs: u64) -> Option<String> {
        let env_val = std::env::var("STRATZ_API_TOKEN").ok();
        self.effective_stratz_token_with_env_at(env_val.as_deref(), now_unix_secs)
    }

    /// Resolves the active STRATZ API bearer token at `now_unix_secs` with an explicit
    /// environment override value (used by `effective_stratz_token_at` and deterministic tests).
    pub fn effective_stratz_token_with_env_at(
        &self,
        env_token: Option<&str>,
        now_unix_secs: u64,
    ) -> Option<String> {
        if let Some(env_tok) = env_token.map(str::trim).filter(|t| !t.is_empty()) {
            return Some(env_tok.to_owned());
        }
        let trimmed = self
            .stratz_api_token
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())?;
        let exp = self
            .stratz_token_exp
            .or_else(|| extract_jwt_exp_unverified(trimmed));
        if exp.is_some_and(|exp_ts| exp_ts <= now_unix_secs) {
            return None;
        }
        Some(trimmed.to_owned())
    }

    pub fn begin_sync_generation(&mut self) -> (u64, Arc<AtomicBool>) {
        self.cancel_token.store(true, Ordering::Release);
        let mut state = self.coordinator.lock().unwrap_or_else(|e| e.into_inner());
        state.latest_started_gen = state.latest_started_gen.saturating_add(1);
        self.sync_generation = state.latest_started_gen;
        self.cancel_token = Arc::new(AtomicBool::new(false));
        (self.sync_generation, Arc::clone(&self.cancel_token))
    }

    pub fn cancel_in_flight(&mut self) -> u64 {
        self.begin_sync_generation().0
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel_token.load(Ordering::Acquire)
    }

    pub fn set_account_id(&mut self, account_id: Option<u64>, explicit: bool) {
        self.player_account_id = account_id.and_then(normalize_steam32_id);
        self.explicit_override = explicit;
        self.explicitly_unlinked = explicit && self.player_account_id.is_none();
    }

    pub fn set_auto_account(&mut self) {
        self.explicit_override = false;
        self.explicitly_unlinked = false;
        self.player_account_id = detect_local_steam_vdf();
    }

    /// Configures the target hero IDs whose item builds should be synchronized.
    /// Duplicates and invalid zero IDs are removed while preserving order.
    pub fn set_target_item_heroes(&mut self, heroes: Vec<HeroId>) {
        self.target_item_hero_ids = deduplicate_hero_ids(heroes);
        self.target_item_hero_roles.clear();
    }

    /// Configures target `(hero, role)` pairs for role-aware STRATZ bracketed item syncs while
    /// preserving deduplicated `target_item_hero_ids` in lockstep.
    pub fn set_target_item_hero_roles(&mut self, hero_roles: Vec<(HeroId, Role)>) {
        let mut dedup_roles = Vec::new();
        let mut dedup_ids = Vec::new();
        for (hid, role) in hero_roles {
            if hid.0 == 0 {
                continue;
            }
            if !dedup_roles.contains(&(hid, role)) {
                dedup_roles.push((hid, role));
            }
            if !dedup_ids.contains(&hid) {
                dedup_ids.push(hid);
            }
        }
        self.target_item_hero_roles = dedup_roles;
        self.target_item_hero_ids = dedup_ids;
    }

    /// Returns the deduplicated list of hero IDs targeted by item-build sync,
    /// defaulting to `[HeroId(1)]` when no explicit target heroes are configured.
    pub fn effective_target_item_heroes(&self) -> Vec<HeroId> {
        let deduped = deduplicate_hero_ids(self.target_item_hero_ids.clone());
        if deduped.is_empty() {
            vec![HeroId(1)]
        } else {
            deduped
        }
    }

    pub(crate) fn effective_target_item_hero_roles(&self) -> Vec<(HeroId, Option<Role>)> {
        if !self.target_item_hero_roles.is_empty() {
            self.target_item_hero_roles
                .iter()
                .map(|&(hid, role)| (hid, Some(role)))
                .collect()
        } else {
            self.effective_target_item_heroes()
                .into_iter()
                .map(|hid| (hid, None))
                .collect()
        }
    }

    /// Returns `true` when any explicit target item hero/role lacks cached item build stats.
    pub fn is_target_item_heroes_uncached(&self) -> bool {
        if !self.target_item_hero_roles.is_empty() {
            let Ok(existing) = fs::read_to_string(self.hero_item_stats_json_path()) else {
                return true;
            };
            let parsed =
                parse_cached_hero_item_stats_entries(&existing, &SeededItemMetaRepository::new());
            let has_token = self.effective_stratz_token().is_some();
            return self.target_item_hero_roles.iter().any(|&(hid, role)| {
                !is_hero_role_covered_in_keys(
                    parsed.iter().map(|(c_hid, c_role, c_bucket, _)| {
                        (
                            c_hid.0,
                            c_role.map(role_to_cache_idx),
                            c_bucket.map(StratzBracketBucket::index),
                        )
                    }),
                    hid,
                    Some(role),
                    has_token,
                )
            });
        }

        let configured = deduplicate_hero_ids(self.target_item_hero_ids.clone());
        if configured.is_empty() {
            return false;
        }
        let Ok(existing) = fs::read_to_string(self.hero_item_stats_json_path()) else {
            return true;
        };
        let grouped =
            parse_cached_hero_item_stats_entries(&existing, &SeededItemMetaRepository::new());
        configured.iter().any(|&hid| {
            !is_hero_role_covered_in_keys(
                grouped.iter().map(|(c_hid, c_role, c_bucket, _)| {
                    (
                        c_hid.0,
                        c_role.map(role_to_cache_idx),
                        c_bucket.map(StratzBracketBucket::index),
                    )
                }),
                hid,
                None,
                false,
            )
        })
    }

    pub fn now_unix() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    fn metadata_path(&self) -> PathBuf {
        self.cache_dir.join("cache_metadata.txt")
    }

    fn meta_json_path(&self) -> PathBuf {
        self.cache_dir.join("opendota_hero_stats.json")
    }

    fn stratz_synergy_json_path(&self) -> PathBuf {
        self.cache_dir.join("stratz_synergy.json")
    }

    pub(crate) fn item_constants_json_path(&self) -> PathBuf {
        self.cache_dir.join("item_constants.json")
    }

    pub(crate) fn hero_item_stats_json_path(&self) -> PathBuf {
        self.cache_dir.join("hero_item_stats.json")
    }

    fn game_patch_path(&self) -> PathBuf {
        self.cache_dir.join("game_patch.txt")
    }

    /// Reads the cached Dota 2 game patch version (e.g. `"7.40b"`), if persisted.
    pub fn read_cached_game_patch(&self) -> Option<String> {
        let content = fs::read_to_string(self.game_patch_path()).ok()?;
        let trimmed = content.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }

    /// Persists the active Dota 2 game patch string atomically into the local cache.
    pub fn write_cached_game_patch(&self, patch: &str) -> Result<(), PortError> {
        let trimmed = patch.trim();
        if trimmed.is_empty() {
            return Err(PortError("Game patch string must not be empty".into()));
        }
        fs::create_dir_all(&self.cache_dir).map_err(|e| PortError(e.to_string()))?;
        atomic_write_file(&self.game_patch_path(), trimmed)
    }

    fn player_dir(&self) -> Option<PathBuf> {
        self.player_account_id
            .map(|id| self.cache_dir.join("players").join(id.to_string()))
    }

    fn player_metadata_path(&self) -> Option<PathBuf> {
        self.player_dir().map(|d| d.join("cache_metadata.txt"))
    }

    fn player_json_path(&self) -> Option<PathBuf> {
        self.player_dir().map(|d| d.join("player_heroes.json"))
    }

    fn player_matches_json_path(&self) -> Option<PathBuf> {
        self.player_dir().map(|d| d.join("player_matches.json"))
    }

    fn player_profile_json_path(&self) -> Option<PathBuf> {
        self.player_dir().map(|d| d.join("player_profile.json"))
    }

    /// Reads the linked player's cached OpenDota profile (`player_profile.json`) and maps
    /// `rank_tier` to a `Bracket`, returning `None` when absent or uncalibrated.
    pub fn read_cached_player_bracket(&self) -> Option<Bracket> {
        let p_path = self.player_profile_json_path()?;
        let content = fs::read_to_string(p_path).ok()?;
        parse_player_rank_tier_json(&content)
    }

    /// Persists an OpenDota `/api/players/{id}` JSON object into the linked player's cache.
    pub fn write_cached_profile_json(&self, profile_json: &str) -> Result<(), PortError> {
        let trimmed = profile_json.trim();
        if !(trimmed.starts_with('{') && trimmed.ends_with('}')) {
            return Err(PortError(
                "Invalid or truncated player profile JSON payload".into(),
            ));
        }
        let Some(p_dir) = self.player_dir() else {
            return Err(PortError(
                "Cannot cache player profile without a linked account".into(),
            ));
        };
        let Some(prof_path) = self.player_profile_json_path() else {
            return Err(PortError(
                "Cannot resolve player profile cache path without a linked account".into(),
            ));
        };
        fs::create_dir_all(&p_dir).map_err(|e| PortError(e.to_string()))?;
        atomic_write_file(&prof_path, profile_json)
    }

    pub fn read_timestamps(&self) -> (Option<u64>, Option<u64>) {
        let mut meta_ts = None;
        if let Ok(content) = fs::read_to_string(self.metadata_path()) {
            for line in content.lines() {
                if let Some(v) = line.strip_prefix("meta_sync_unix=") {
                    meta_ts = v.trim().parse::<u64>().ok();
                }
            }
        }

        let mut player_ts = None;
        if let Some(p_meta_path) = self.player_metadata_path()
            && let Ok(content) = fs::read_to_string(p_meta_path)
        {
            for line in content.lines() {
                if let Some(v) = line.strip_prefix("player_sync_unix=") {
                    player_ts = v.trim().parse::<u64>().ok();
                }
            }
        }
        (meta_ts, player_ts)
    }

    pub fn is_meta_stale(&self, now_unix: u64) -> bool {
        let (meta_ts, _) = self.read_timestamps();
        match meta_ts {
            Some(ts)
                if self.meta_json_path().exists() && self.item_constants_json_path().exists() =>
            {
                now_unix.saturating_sub(ts) > META_TTL_SECS
            }
            _ => true,
        }
    }

    pub fn is_player_stale(&self, now_unix: u64) -> bool {
        let Some(p_path) = self.player_json_path() else {
            return false;
        };
        let (_, player_ts) = self.read_timestamps();
        match player_ts {
            Some(ts) if p_path.exists() => now_unix.saturating_sub(ts) > PLAYER_TTL_SECS,
            _ => true,
        }
    }
}

fn deduplicate_hero_ids(heroes: Vec<HeroId>) -> Vec<HeroId> {
    let mut out = Vec::new();
    for hid in heroes {
        if hid.0 > 0 && !out.contains(&hid) {
            out.push(hid);
        }
    }
    out
}
