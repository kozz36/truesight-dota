//! Freshness badge and seeded repository construction from the local cache.

use crate::item_repo::SeededItemMetaRepository;
use crate::meta_repo::SeededMetaRepository;
use crate::sync::cache::LocalCacheManager;
use crate::sync::item_cache::parse_cached_hero_item_stats_entries;
use crate::sync::opendota::{parse_hero_stats_json, parse_player_comfort_with_matches_at_json};
use crate::sync::opendota_items::parse_opendota_item_constants_json;
use crate::sync::stratz::parse_stratz_with_synergy_json;
use std::fs;
use truesight_core::domain::{HeroItemStat, ItemPhase};

impl LocalCacheManager {
    pub fn freshness_badge(&self, now_unix: u64) -> String {
        let (meta_ts, player_ts) = self.read_timestamps();
        let meta_str = meta_ts
            .map(|ts| format_age(now_unix.saturating_sub(ts)))
            .unwrap_or_else(|| "embedded".into());
        let player_part = match self.player_account_id {
            Some(id) => {
                let p_age = player_ts
                    .map(|ts| format_age(now_unix.saturating_sub(ts)))
                    .unwrap_or_else(|| "embedded".into());
                format!("Player #{id}: {p_age}")
            }
            None => "Player: unlinked".into(),
        };
        format!("DB [Meta: {meta_str} | {player_part}]")
    }

    pub fn build_repository(&self) -> SeededMetaRepository {
        self.build_repository_at(Self::now_unix())
    }

    pub fn build_repository_at(&self, now_unix: u64) -> SeededMetaRepository {
        let mut repo = SeededMetaRepository::new();
        if let Ok(m_json) = fs::read_to_string(self.meta_json_path()) {
            repo.custom_hero_meta = parse_hero_stats_json(&m_json);
        }
        if let Some(p_path) = self.player_json_path()
            && let Ok(p_json) = fs::read_to_string(p_path)
        {
            let matches_json = self
                .player_matches_json_path()
                .and_then(|mp| fs::read_to_string(mp).ok());
            repo.custom_personal_pool = parse_player_comfort_with_matches_at_json(
                &p_json,
                matches_json.as_deref(),
                now_unix,
            );
        }
        if let Ok(s_json) = fs::read_to_string(self.stratz_synergy_json_path()) {
            repo.custom_pair_synergy = parse_stratz_with_synergy_json(&s_json);
        }
        repo
    }

    /// Builds an item repository from cached `item_constants.json` / `hero_item_stats.json`,
    /// falling back seamlessly to embedded snapshots when offline or uncached.
    pub fn build_item_repository(&self) -> SeededItemMetaRepository {
        let mut repo = SeededItemMetaRepository::new();
        repo.active_patch = self.read_cached_game_patch();
        if let Ok(c_json) = fs::read_to_string(self.item_constants_json_path()) {
            let parsed = parse_opendota_item_constants_json(&c_json);
            if !parsed.is_empty() {
                repo.set_custom_catalog(parsed);
            }
        }
        if let Ok(s_json) = fs::read_to_string(self.hero_item_stats_json_path()) {
            for (hero_id, role_opt, bucket_opt, stats) in
                parse_cached_hero_item_stats_entries(&s_json, &repo)
            {
                if stats.is_empty() {
                    continue;
                }
                if let Some(bucket) = bucket_opt {
                    for (medal, intra_scale) in bucket.medals_with_intra_scale() {
                        let scaled_stats: Vec<HeroItemStat> = stats
                            .iter()
                            .copied()
                            .map(|mut s| {
                                if matches!(
                                    s.phase,
                                    ItemPhase::Early | ItemPhase::Core | ItemPhase::Late
                                ) {
                                    s.avg_time_mins = (s.avg_time_mins * intra_scale).max(1.0);
                                }
                                s
                            })
                            .collect();
                        repo.custom_hero_stats
                            .push((hero_id, role_opt, Some(medal), scaled_stats));
                    }
                } else {
                    repo.custom_hero_stats
                        .push((hero_id, role_opt, None, stats));
                }
            }
        }
        repo
    }
}

fn format_age(age_secs: u64) -> String {
    if age_secs < 60 {
        format!("{age_secs}s ago")
    } else if age_secs < 3600 {
        format!("{}m ago", age_secs / 60)
    } else if age_secs < 86_400 {
        format!("{}h ago", age_secs / 3600)
    } else {
        format!("{}d ago", age_secs / 86_400)
    }
}
