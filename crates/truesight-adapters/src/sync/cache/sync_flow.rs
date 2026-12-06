//! Sync orchestration of `LocalCacheManager`: fetch OpenDota/STRATZ data and publish it.

use crate::item_repo::SeededItemMetaRepository;
use crate::sync::cache::LocalCacheManager;
use crate::sync::item_cache::{
    CachedHeroItemStatsMap, is_hero_role_covered_in_keys, parse_cached_hero_item_stats_entries,
    role_to_cache_idx, serialize_cached_hero_item_stats_v2,
};
use crate::sync::opendota::{fetch_url, is_valid_player_comfort_payload, parse_hero_stats_json};
use crate::sync::opendota_items::{
    parse_opendota_item_constants_json, parse_opendota_item_popularity_json,
    parse_opendota_item_timings_json,
};
use crate::sync::stratz::{fetch_stratz_with_synergy_graphql, parse_stratz_with_synergy_json};
use crate::sync::stratz_items::{
    StratzBracketBucket, fetch_stratz_hero_item_purchases_graphql_for_role,
    parse_stratz_live_bracketed_item_purchases_json,
};
use std::fs;
use truesight_core::domain::{HeroItemStat, ItemPhase, Role};
use truesight_core::ports::PortError;

impl LocalCacheManager {
    /// Synchronizes stale or forced endpoints from OpenDota (and optional STRATZ token) with a 6s timeout.
    pub fn sync_from_opendota(&self, force: bool) -> Result<String, PortError> {
        self.sync_from_sources_with_role_items(
            force,
            Self::now_unix(),
            fetch_url,
            fetch_stratz_with_synergy_graphql,
            fetch_stratz_hero_item_purchases_graphql_for_role,
        )
    }

    /// Synchronizes stale or forced endpoints using injected OpenDota and STRATZ fetchers.
    pub fn sync_from_sources_with<FUrl, FStratzSyn, FStratzItems>(
        &self,
        force: bool,
        now_unix: u64,
        fetch_opendota_url: FUrl,
        fetch_stratz_synergy: FStratzSyn,
        mut fetch_stratz_items: FStratzItems,
    ) -> Result<String, PortError>
    where
        FUrl: FnMut(&str) -> Result<String, PortError>,
        FStratzSyn: FnMut(&str) -> Result<String, PortError>,
        FStratzItems: FnMut(&str, u16) -> Result<String, PortError>,
    {
        self.sync_from_sources_with_role_items(
            force,
            now_unix,
            fetch_opendota_url,
            fetch_stratz_synergy,
            |token, hero_id, _role| fetch_stratz_items(token, hero_id),
        )
    }

    /// Synchronizes stale or forced endpoints using role-aware STRATZ item fetchers.
    pub(crate) fn sync_from_sources_with_role_items<FUrl, FStratzSyn, FStratzItems>(
        &self,
        force: bool,
        now_unix: u64,
        mut fetch_opendota_url: FUrl,
        mut fetch_stratz_synergy: FStratzSyn,
        mut fetch_stratz_items: FStratzItems,
    ) -> Result<String, PortError>
    where
        FUrl: FnMut(&str) -> Result<String, PortError>,
        FStratzSyn: FnMut(&str) -> Result<String, PortError>,
        FStratzItems: FnMut(&str, u16, Option<Role>) -> Result<String, PortError>,
    {
        if self.is_cancelled() {
            return Err(PortError("Sync cancelled".into()));
        }
        let need_meta = force || self.is_meta_stale(now_unix);
        let need_item_stats = force || need_meta || self.is_target_item_heroes_uncached();
        let need_player =
            self.player_account_id.is_some() && (force || self.is_player_stale(now_unix));
        if !need_meta && !need_item_stats && !need_player {
            return Ok("DB cache is already fresh (Meta <24h, Player <1h).".into());
        }

        let is_arr = |s: &str| {
            let t = s.trim();
            t.starts_with('[') && t.ends_with(']')
        };
        let is_obj = |s: &str| {
            let t = s.trim();
            t.starts_with('{') && t.ends_with('}')
        };
        let (
            mut fetched_meta,
            mut fetched_stratz,
            mut fetched_item_constants,
            mut fetched_hero_items,
            mut fetched_player,
            mut fetched_matches,
            mut fetched_profile,
        ) = (None, None, None, None, None, None, None);
        let mut updated_parts = Vec::new();
        let mut deferred_errors = Vec::new();
        let stratz_token = self.effective_stratz_token_at(now_unix);

        if need_meta {
            match fetch_opendota_url("https://api.opendota.com/api/heroStats") {
                Ok(body) => {
                    if is_arr(&body) && !parse_hero_stats_json(&body).is_empty() {
                        fetched_meta = Some(body);
                        updated_parts.push("heroStats (24h TTL)");
                    }
                }
                Err(e) => {
                    deferred_errors.push(format!("meta: {e}"));
                }
            }
            if !self.is_cancelled()
                && let Some(ic_body) =
                    fetch_opendota_url("https://api.opendota.com/api/constants/items")
                        .ok()
                        .filter(|b| !parse_opendota_item_constants_json(b).is_empty())
            {
                fetched_item_constants = Some(ic_body);
                updated_parts.push("itemConstants (24h TTL)");
            }
            if !self.is_cancelled()
                && let Some(ref token) = stratz_token
                && let Some(sb) = fetch_stratz_synergy(token)
                    .ok()
                    .filter(|s| !parse_stratz_with_synergy_json(s).is_empty())
            {
                fetched_stratz = Some(sb);
                updated_parts.push("STRATZ synergy");
            }
        }
        if need_item_stats && !self.is_cancelled() {
            let mut catalog_repo = SeededItemMetaRepository::new();
            if let Some(ref ic_body) = fetched_item_constants {
                let parsed = parse_opendota_item_constants_json(ic_body);
                if !parsed.is_empty() {
                    catalog_repo.set_custom_catalog(parsed);
                }
            } else if let Ok(existing_ic) = fs::read_to_string(self.item_constants_json_path()) {
                let parsed = parse_opendota_item_constants_json(&existing_ic);
                if !parsed.is_empty() {
                    catalog_repo.set_custom_catalog(parsed);
                }
            }

            let mut merged_entries: CachedHeroItemStatsMap = std::collections::BTreeMap::new();
            if let Ok(existing_his) = fs::read_to_string(self.hero_item_stats_json_path()) {
                for (hid, role_opt, bucket_opt, stats) in
                    parse_cached_hero_item_stats_entries(&existing_his, &catalog_repo)
                {
                    if !stats.is_empty() {
                        merged_entries.insert(
                            (
                                hid.0,
                                role_opt.map(role_to_cache_idx),
                                bucket_opt.map(StratzBracketBucket::index),
                            ),
                            stats,
                        );
                    }
                }
            }

            let restrict_to_requested = !self.target_item_hero_ids.is_empty();
            let mut any_item_stats_fetched = false;
            for (hero_id, role_opt) in self.effective_target_item_hero_roles() {
                if self.is_cancelled() {
                    break;
                }
                if !force
                    && !need_meta
                    && is_hero_role_covered_in_keys(
                        merged_entries.keys().copied(),
                        hero_id,
                        role_opt,
                        stratz_token.is_some(),
                    )
                {
                    continue;
                }
                let mut covered_buckets_mask: u8 = 0;
                let mut covered_unbracketed = false;
                if let Some(ref token) = stratz_token
                    && let Ok(sb) = fetch_stratz_items(token, hero_id.0, role_opt)
                {
                    let parsed_entries =
                        parse_stratz_live_bracketed_item_purchases_json(&sb, hero_id, role_opt);
                    for (entry_hid, entry_role, bucket_opt, mut stats) in parsed_entries {
                        stats.retain(|stat| {
                            stat.phase == ItemPhase::Starting
                                || stat.phase == ItemPhase::Situational
                                || crate::item_repo::is_valid_timed_progression_item_for_phase(
                                    &catalog_repo,
                                    stat.item_id,
                                    stat.phase,
                                )
                        });
                        if !stats.is_empty() {
                            if let Some(bucket) = bucket_opt {
                                covered_buckets_mask |= 1_u8 << bucket.index();
                            } else {
                                covered_unbracketed = true;
                            }
                            merged_entries.insert(
                                (
                                    entry_hid.0,
                                    entry_role.map(role_to_cache_idx),
                                    bucket_opt.map(StratzBracketBucket::index),
                                ),
                                stats,
                            );
                            any_item_stats_fetched = true;
                        }
                    }
                }
                let all_buckets_covered = covered_unbracketed || covered_buckets_mask == 0b1111;
                if !all_buckets_covered {
                    let url = format!(
                        "https://api.opendota.com/api/scenarios/itemTimings?hero_id={}",
                        hero_id.0
                    );
                    let mut hero_stats_accum: Vec<HeroItemStat> = Vec::new();
                    if let Ok(ib_body) = fetch_opendota_url(&url) {
                        let grouped = parse_cached_hero_item_stats_entries(&ib_body, &catalog_repo);
                        if !grouped.is_empty() {
                            for (hid, _, _, stats) in grouped {
                                if hid == hero_id {
                                    hero_stats_accum.extend(stats);
                                } else if !restrict_to_requested && !stats.is_empty() {
                                    merged_entries.insert((hid.0, None, None), stats);
                                    any_item_stats_fetched = true;
                                }
                            }
                        } else {
                            hero_stats_accum =
                                parse_opendota_item_timings_json(&ib_body, &catalog_repo);
                        }
                    }

                    let pop_url = format!(
                        "https://api.opendota.com/api/heroes/{}/itemPopularity",
                        hero_id.0
                    );
                    if let Ok(pop_body) = fetch_opendota_url(&pop_url) {
                        let pop_stats =
                            parse_opendota_item_popularity_json(&pop_body, &catalog_repo);
                        for ps in pop_stats {
                            if !hero_stats_accum.iter().any(|s| s.item_id == ps.item_id) {
                                hero_stats_accum.push(ps);
                            }
                        }
                    }

                    if !hero_stats_accum.is_empty() {
                        merged_entries.insert((hero_id.0, None, None), hero_stats_accum);
                        any_item_stats_fetched = true;
                    }
                }
            }
            if any_item_stats_fetched && !merged_entries.is_empty() {
                fetched_hero_items = Some(serialize_cached_hero_item_stats_v2(&merged_entries));
                updated_parts.push("itemBuilds (24h TTL)");
            }
        }
        if need_player
            && !self.is_cancelled()
            && let Some(account_id) = self.player_account_id
        {
            match fetch_opendota_url(&format!(
                "https://api.opendota.com/api/players/{account_id}/heroes"
            )) {
                Ok(body) => {
                    if is_valid_player_comfort_payload(&body) {
                        fetched_player = Some(body);
                        updated_parts.push("player comfort (1h TTL)");
                        if !self.is_cancelled()
                                && let Some(mb) = fetch_opendota_url(&format!(
                                    "https://api.opendota.com/api/players/{account_id}/matches?limit=500"
                                ))
                                .ok()
                                .filter(|m| is_arr(m))
                                {
                                    fetched_matches = Some(mb);
                                }
                        if !self.is_cancelled()
                            && let Some(pb) = fetch_opendota_url(&format!(
                                "https://api.opendota.com/api/players/{account_id}"
                            ))
                            .ok()
                            .filter(|p| is_obj(p))
                        {
                            fetched_profile = Some(pb);
                        }
                    } else {
                        deferred_errors.push(
                            "player: Invalid or truncated player comfort JSON payload".into(),
                        );
                    }
                }
                Err(e) => {
                    deferred_errors.push(format!("player: {e}"));
                }
            }
        }

        let any_staged = fetched_meta.is_some()
            || fetched_stratz.is_some()
            || fetched_item_constants.is_some()
            || fetched_hero_items.is_some()
            || fetched_player.is_some()
            || fetched_matches.is_some()
            || fetched_profile.is_some();
        if !any_staged && !deferred_errors.is_empty() {
            return Err(PortError(deferred_errors.join("; ")));
        }

        self.publish_staged_cache_with_items(
            fetched_meta.as_deref(),
            fetched_stratz.as_deref(),
            fetched_item_constants.as_deref(),
            fetched_hero_items.as_deref(),
            fetched_player.as_deref(),
            fetched_matches.as_deref(),
            fetched_profile.as_deref(),
            now_unix,
        )?;
        if updated_parts.is_empty() {
            Ok("Synced OpenDota cache.".into())
        } else if deferred_errors.is_empty() {
            Ok(format!("Synced OpenDota: {}.", updated_parts.join(" + ")))
        } else {
            Ok(format!(
                "Synced: {} (partial: {}).",
                updated_parts.join(" + "),
                deferred_errors.join("; ")
            ))
        }
    }
}
