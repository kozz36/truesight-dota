//! OpenDota hero-stats, rank-tier and per-hero comfort payload parsing and fetching.

use super::cache::LocalCacheManager;
use super::json::{
    extract_bool_field, extract_top_level_u64_field, extract_u64_array, extract_u64_field,
};
use crate::platform::run_curl;
use truesight_core::domain::{Bracket, HeroId};
use truesight_core::ports::PortError;

/// Lightweight parser for OpenDota `/api/heroStats` JSON array.
/// Returns `Vec<(HeroId, bracket_winrates[8], trend_delta)>`.
pub fn parse_hero_stats_json(json: &str) -> Vec<(HeroId, [f32; 8], f32)> {
    let mut rows = Vec::new();
    for obj_chunk in json.split('{').skip(1) {
        let Some(end) = obj_chunk.find('}') else {
            continue;
        };
        let block = &obj_chunk[..end];
        let Some(hid) = extract_u64_field(block, "\"id\"") else {
            continue;
        };
        let mut wrs = [0.50_f32; 8];
        let mut has_any = false;
        for t in 1..=7 {
            let pk = format!("\"{t}_pick\"");
            let wk = format!("\"{t}_win\"");
            if let (Some(p), Some(w)) =
                (extract_u64_field(block, &pk), extract_u64_field(block, &wk))
                && p > 0
            {
                wrs[t - 1] = ((w as f32 + 25.0 * 0.50) / (p as f32 + 25.0)).clamp(0.35, 0.65);
                has_any = true;
            }
        }
        if !has_any {
            continue;
        }
        wrs[7] = (wrs[6] + 0.35 * (wrs[6] - wrs[4])).clamp(0.38, 0.60);

        let pt = extract_u64_array(block, "\"pub_pick_trend\"");
        let wt = extract_u64_array(block, "\"pub_win_trend\"");
        let trend_delta = if pt.len() >= 6 && wt.len() >= 6 {
            let p_sum: u64 = pt.iter().sum();
            let w_sum: u64 = wt.iter().sum();
            if p_sum > 0 {
                let week_wr = (w_sum as f32) / (p_sum as f32);
                let rec_p = (pt[pt.len() - 3] + pt[pt.len() - 2]) as f32;
                let rec_w = (wt[wt.len() - 3] + wt[wt.len() - 2]) as f32;
                let rec_wr = if rec_p > 0.0 {
                    (rec_w + 200.0 * week_wr) / (rec_p + 200.0)
                } else {
                    week_wr
                };
                (rec_wr - week_wr).clamp(-0.025, 0.025)
            } else {
                0.0
            }
        } else {
            0.0
        };

        rows.push((HeroId(hid as u16), wrs, trend_delta));
    }
    rows
}

pub(super) fn fetch_url(url: &str) -> Result<String, PortError> {
    run_curl(url, &[], &format!("HTTP fetch for {url}"))
}

/// Extracts `rank_tier` from an OpenDota `/api/players/{account_id}` JSON object and maps it
/// to a `Bracket`, returning `None` when uncalibrated (`null` / `0`) or out of range.
pub fn parse_player_rank_tier_json(json: &str) -> Option<Bracket> {
    let trimmed = json.trim();
    if !(trimmed.starts_with('{') && trimmed.ends_with('}')) {
        return None;
    }
    let tier = extract_top_level_u64_field(trimmed, "rank_tier")?;
    let tier_u8 = u8::try_from(tier).ok()?;
    Bracket::from_rank_tier(tier_u8)
}

/// Lightweight parser for OpenDota `/api/players/{id}/heroes` JSON array.
/// Returns `Vec<(HeroId, games, wins, comfort_decay)>`.
pub fn parse_player_comfort_json(json: &str) -> Vec<(HeroId, u32, u32, f32)> {
    parse_player_comfort_with_matches_json(json, None)
}

/// Parses OpenDota `/api/players/{id}/heroes` combined with optional `/api/players/{id}/matches`
/// using the current wall-clock Unix timestamp as the recency reference (`tau = 75d`).
pub fn parse_player_comfort_with_matches_json(
    heroes_json: &str,
    matches_json: Option<&str>,
) -> Vec<(HeroId, u32, u32, f32)> {
    parse_player_comfort_with_matches_at_json(
        heroes_json,
        matches_json,
        LocalCacheManager::now_unix(),
    )
}

/// Parses OpenDota `/api/players/{id}/heroes` combined with optional `/api/players/{id}/matches`
/// against an explicit `now_unix` reference clock (`tau = 75d`, floor `0.0`).
pub fn parse_player_comfort_with_matches_at_json(
    heroes_json: &str,
    matches_json: Option<&str>,
    now_unix: u64,
) -> Vec<(HeroId, u32, u32, f32)> {
    const TAU_DAYS: f32 = 75.0;

    let mut raw_rows: Vec<(u16, u64, u32, u32)> = Vec::new();
    let ref_ts = now_unix;

    for obj_chunk in heroes_json.split('{').skip(1) {
        let Some(end) = obj_chunk.find('}') else {
            continue;
        };
        let block = &obj_chunk[..end];
        let Some(hid) = extract_u64_field(block, "\"hero_id\"") else {
            continue;
        };
        let last_played = extract_u64_field(block, "\"last_played\"").unwrap_or(0);
        let games = extract_u64_field(block, "\"games\"").unwrap_or(0) as u32;
        let wins = extract_u64_field(block, "\"win\"").unwrap_or(0) as u32;
        raw_rows.push((hid as u16, last_played, games, wins));
    }

    // Optional per-match recency accumulator: (g_eff, w_eff, match_cnt) indexed by hero_id
    let mut match_acc = [(0.0_f32, 0.0_f32, 0_u32); truesight_core::domain::MAX_HEROES];
    let mut has_matches = false;

    if let Some(m_json) = matches_json {
        for obj_chunk in m_json.split('{').skip(1) {
            let Some(end) = obj_chunk.find('}') else {
                continue;
            };
            let block = &obj_chunk[..end];
            let Some(hid) = extract_u64_field(block, "\"hero_id\"") else {
                continue;
            };
            let idx = hid as usize;
            if idx >= truesight_core::domain::MAX_HEROES {
                continue;
            }
            let Some(st) = extract_u64_field(block, "\"start_time\"") else {
                continue;
            };
            let slot = extract_u64_field(block, "\"player_slot\"").unwrap_or(0);
            let rad_win = extract_bool_field(block, "\"radiant_win\"").unwrap_or(false);
            let won = (slot < 128) == rad_win;
            let age_days = (ref_ts.saturating_sub(st)) as f32 / 86_400.0;
            let w = (-age_days / TAU_DAYS).exp();
            match_acc[idx].0 += w;
            if won {
                match_acc[idx].1 += w;
            }
            match_acc[idx].2 += 1;
            has_matches = true;
        }
    }

    raw_rows
        .into_iter()
        .map(|(hid, last_played, games, wins)| {
            if games == 0 {
                return (HeroId(hid), 0, 0, 0.0);
            }
            let idx = hid as usize;
            let (g_eff, w_eff, cnt) = if has_matches && idx < truesight_core::domain::MAX_HEROES {
                match_acc[idx]
            } else {
                (0.0, 0.0, 0)
            };

            if cnt > 0 {
                let decay = (g_eff / (games as f32)).clamp(0.0, 1.0);
                let career_wr = (wins as f32) / (games as f32);
                let rec_wr = if g_eff > 0.01 {
                    w_eff / g_eff
                } else {
                    career_wr
                };
                let career_weight = 0.35 * decay;
                let blended_wr = (1.0 - career_weight) * rec_wr + career_weight * career_wr;
                let eff_wins = ((games as f32) * blended_wr).round() as u32;
                (HeroId(hid), games, eff_wins, decay)
            } else {
                let raw_decay = if last_played > 0 && ref_ts > 0 {
                    let age_days = (ref_ts.saturating_sub(last_played)) as f32 / 86_400.0;
                    (-age_days / TAU_DAYS).exp().clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let decay = if matches_json.is_some() {
                    (raw_decay / (games as f32).max(1.0)).clamp(0.0, 1.0)
                } else {
                    raw_decay
                };
                (HeroId(hid), games, wins, decay)
            }
        })
        .collect()
}

pub(super) fn is_valid_player_comfort_payload(json: &str) -> bool {
    let trimmed = json.trim();
    trimmed.starts_with('[')
        && trimmed.ends_with(']')
        && (trimmed == "[]" || !parse_player_comfort_json(trimmed).is_empty())
}
