//! OpenDota/STRATZ synchronization, the local on-disk cache and account resolution.
//!
//! Responsibilities are split across submodules; every public item remains
//! reachable at its original `sync::` path through the re-exports below.

mod account;
mod cache;
mod config;
mod item_cache;
mod json;
mod opendota;
mod opendota_items;
mod stratz;
mod stratz_items;
#[cfg(test)]
mod tests;

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use truesight_core::ports::PortError;

/// OpenDota `/api/heroStats` refreshes its rolling daily window once per 24h UTC.
pub const META_TTL_SECS: u64 = 86_400;
/// OpenDota `/api/players/{id}/heroes` updates within minutes of completing a match; refresh hourly.
pub const PLAYER_TTL_SECS: u64 = 3_600;
/// Steam64 base offset (`Steam64 = Steam32 + 76561197960265728`).
pub const STEAM64_OFFSET: u64 = 76_561_197_960_265_728;

fn atomic_write_file(path: &Path, content: &str) -> Result<(), PortError> {
    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("cache");
    let tmp = path.with_file_name(format!(".{name}.tmp.{}.{seq}", std::process::id()));
    let res = fs::write(&tmp, content).and_then(|()| fs::rename(&tmp, path));
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res.map_err(|e| PortError(e.to_string()))
}

pub use account::{
    detect_local_steam_vdf, normalize_steam32_id, parse_loginusers_vdf, resolve_steam32_account_id,
};
pub use cache::LocalCacheManager;
pub use config::{
    AccountLinkConfig, AppConfig, BracketConfig, config_file_path, load_account_config,
    load_app_config, load_app_config_from, save_account_config, save_account_config_to,
    save_bracket_config, save_bracket_config_to,
};
pub use opendota::{
    parse_hero_stats_json, parse_player_comfort_json, parse_player_comfort_with_matches_at_json,
    parse_player_comfort_with_matches_json, parse_player_rank_tier_json,
};
pub use opendota_items::{
    parse_opendota_item_constants_json, parse_opendota_item_popularity_json,
    parse_opendota_item_timings_json,
};
pub use stratz::parse_stratz_with_synergy_json;
pub use stratz_items::parse_stratz_hero_item_purchase_json;

#[cfg(test)]
pub(crate) use stratz::{
    STRATZ_USER_AGENT_HEADER, fetch_stratz_with_synergy_batches_with,
    stratz_matchup_graphql_payload,
};
#[cfg(test)]
pub(crate) use stratz_items::{
    parse_stratz_live_bracketed_item_purchases_json, stratz_hero_item_purchases_graphql_payload,
    stratz_hero_item_purchases_graphql_payload_for_role,
};
