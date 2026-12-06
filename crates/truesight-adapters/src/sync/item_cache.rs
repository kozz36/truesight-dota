//! On-disk hero item-stats cache format: role/phase keys, parsing and serialization.

use super::json::{
    extract_balanced_braces, extract_i64_field, extract_str_field, extract_u64_field,
    extract_u64_or_quoted_field,
};
use super::stratz::has_nonempty_graphql_errors;
use super::stratz_items::{
    StratzBracketBucket, finalize_weighted_item_buckets,
    parse_stratz_hero_item_purchase_json_for_role,
};
use crate::item_repo::SeededItemMetaRepository;
use truesight_core::domain::{HeroId, HeroItemStat, ItemPhase, Role};

pub(crate) type ParsedHeroItemStatsEntry = (
    HeroId,
    Option<Role>,
    Option<StratzBracketBucket>,
    Vec<HeroItemStat>,
);
type CachedHeroItemStatsKey = (u16, Option<u8>, Option<u8>);
pub(super) type CachedHeroItemStatsMap =
    std::collections::BTreeMap<CachedHeroItemStatsKey, Vec<HeroItemStat>>;

pub(super) const fn role_to_cache_idx(role: Role) -> u8 {
    role.index() as u8
}

const fn role_to_cache_key(role: Role) -> &'static str {
    match role {
        Role::Carry => "Carry",
        Role::Mid => "Mid",
        Role::Offlane => "Offlane",
        Role::SoftSupport => "SoftSupport",
        Role::HardSupport => "HardSupport",
        _ => "Carry",
    }
}

fn role_from_cache_key(raw: &str) -> Option<Role> {
    match raw.trim() {
        "Carry" | "POSITION_1" => Some(Role::Carry),
        "Mid" | "POSITION_2" => Some(Role::Mid),
        "Offlane" | "POSITION_3" => Some(Role::Offlane),
        "SoftSupport" | "POSITION_4" => Some(Role::SoftSupport),
        "HardSupport" | "POSITION_5" => Some(Role::HardSupport),
        _ => None,
    }
}

const fn phase_to_cache_key(phase: ItemPhase) -> &'static str {
    match phase {
        ItemPhase::Starting => "Starting",
        ItemPhase::Early => "Early",
        ItemPhase::Core => "Core",
        ItemPhase::Late => "Late",
        ItemPhase::Situational => "Situational",
    }
}

pub(super) fn phase_from_cache_key(raw: &str) -> Option<ItemPhase> {
    match raw.trim() {
        "Starting" => Some(ItemPhase::Starting),
        "Early" => Some(ItemPhase::Early),
        "Core" => Some(ItemPhase::Core),
        "Late" => Some(ItemPhase::Late),
        "Situational" => Some(ItemPhase::Situational),
        _ => None,
    }
}

/// Parses v2 `(hero, optional role, optional bracket)` or legacy v1 cached hero item stats JSON.
pub(super) fn parse_cached_hero_item_stats_entries(
    json: &str,
    catalog: &SeededItemMetaRepository,
) -> Vec<ParsedHeroItemStatsEntry> {
    let mut entries: Vec<ParsedHeroItemStatsEntry> = Vec::new();

    if json.contains("\"itemStartingPurchase\"")
        || json.contains("\"itemFullPurchase\"")
        || json.contains("\"itemBootPurchase\"")
    {
        let trimmed = json.trim_start();
        if trimmed.starts_with('[') {
            let bytes = trimmed.as_bytes();
            let mut pos = 1usize;
            while pos < bytes.len() {
                match bytes[pos] {
                    b']' => break,
                    b'{' => {
                        let Some((obj_slice, next_pos)) = extract_balanced_braces(trimmed, pos)
                        else {
                            break;
                        };
                        if let Some(hid) = extract_u64_field(obj_slice, "\"heroId\"")
                            .or_else(|| extract_u64_field(obj_slice, "\"hero_id\""))
                            .and_then(|v| u16::try_from(v).ok())
                            .filter(|&v| v > 0)
                        {
                            let role_opt = extract_str_field(obj_slice, "\"role\"")
                                .and_then(role_from_cache_key);
                            let bucket_opt = extract_str_field(obj_slice, "\"bracket\"")
                                .and_then(StratzBracketBucket::from_cache_key);
                            let stats =
                                parse_stratz_hero_item_purchase_json_for_role(obj_slice, role_opt);
                            if !stats.is_empty() {
                                entries.push((HeroId(hid), role_opt, bucket_opt, stats));
                            }
                        }
                        pos = next_pos;
                    }
                    _ => pos += 1,
                }
            }
        } else {
            let role_opt = extract_str_field(trimmed, "\"role\"").and_then(role_from_cache_key);
            let bucket_opt = extract_str_field(trimmed, "\"bracket\"")
                .and_then(StratzBracketBucket::from_cache_key);
            let stats = parse_stratz_hero_item_purchase_json_for_role(json, role_opt);
            if !stats.is_empty()
                && let Some(hid) = extract_u64_field(json, "\"heroId\"")
                    .or_else(|| extract_u64_field(json, "\"hero_id\""))
                    .and_then(|v| u16::try_from(v).ok())
                    .filter(|&v| v > 0)
            {
                entries.push((HeroId(hid), role_opt, bucket_opt, stats));
            }
        }
    }

    if entries.is_empty() && !has_nonempty_graphql_errors(json) {
        let mut agg_by_hero: std::collections::BTreeMap<
            u16,
            std::collections::BTreeMap<u16, (f64, u64, u64)>,
        > = std::collections::BTreeMap::new();
        for obj_chunk in json.split('{').skip(1) {
            let Some(end) = obj_chunk.find('}') else {
                continue;
            };
            let block = &obj_chunk[..end];
            let Some(hid) = extract_u64_field(block, "\"hero_id\"")
                .or_else(|| extract_u64_field(block, "\"heroId\""))
                .and_then(|v| u16::try_from(v).ok())
                .filter(|&v| v > 0)
            else {
                continue;
            };
            let Some(slug) = extract_str_field(block, "\"item\"") else {
                continue;
            };
            let Some(entry) = catalog.item_by_slug(slug) else {
                continue;
            };
            let time_secs = extract_i64_field(block, "\"time\"").unwrap_or(0).max(0);
            let matches = extract_u64_or_quoted_field(block, "\"games\"").unwrap_or(0);
            let wins = extract_u64_or_quoted_field(block, "\"wins\"").unwrap_or(0);
            if matches == 0 {
                continue;
            }
            let avg_mins = f64::from(time_secs as f32 / 60.0);
            let slot = agg_by_hero
                .entry(hid)
                .or_default()
                .entry(entry.id.0)
                .or_insert((0.0, 0, 0));
            slot.0 += avg_mins * matches as f64;
            slot.1 += matches;
            slot.2 += wins;
        }
        for (hid, item_buckets) in agg_by_hero {
            entries.push((
                HeroId(hid),
                None,
                None,
                finalize_weighted_item_buckets(item_buckets),
            ));
        }
    }

    for (_, _, _, stats) in &mut entries {
        stats.retain(|stat| {
            stat.phase == ItemPhase::Starting
                || stat.phase == ItemPhase::Situational
                || crate::item_repo::is_valid_timed_progression_item_for_phase(
                    catalog,
                    stat.item_id,
                    stat.phase,
                )
        });
    }
    entries.retain(|(_, _, _, stats)| !stats.is_empty());
    entries
}

pub(super) fn is_hero_role_covered_in_keys<I>(
    keys: I,
    hero_id: HeroId,
    role_opt: Option<Role>,
    has_stratz_token: bool,
) -> bool
where
    I: Clone + Iterator<Item = (u16, Option<u8>, Option<u8>)>,
{
    match role_opt {
        Some(role) => {
            let target_role_idx = role_to_cache_idx(role);
            if has_stratz_token {
                let has_all_buckets = (0..StratzBracketBucket::ALL.len() as u8).all(|bucket_idx| {
                    keys.clone().any(|(hid, r_idx, b_idx)| {
                        hid == hero_id.0
                            && r_idx == Some(target_role_idx)
                            && b_idx == Some(bucket_idx)
                    })
                });
                let has_role_unbracketed = keys.clone().any(|(hid, r_idx, b_idx)| {
                    hid == hero_id.0 && r_idx == Some(target_role_idx) && b_idx.is_none()
                });
                let has_any_role_bucket = keys.clone().any(|(hid, r_idx, b_idx)| {
                    hid == hero_id.0 && r_idx == Some(target_role_idx) && b_idx.is_some()
                });
                let has_hero_unbracketed_fallback = keys.clone().any(|(hid, r_idx, b_idx)| {
                    hid == hero_id.0 && r_idx.is_none() && b_idx.is_none()
                });
                has_all_buckets
                    || has_role_unbracketed
                    || (has_any_role_bucket && has_hero_unbracketed_fallback)
            } else {
                keys.clone().any(|(hid, r_idx, _)| {
                    hid == hero_id.0 && (r_idx == Some(target_role_idx) || r_idx.is_none())
                })
            }
        }
        None => keys.clone().any(|(hid, _, _)| hid == hero_id.0),
    }
}

pub(super) fn serialize_cached_hero_item_stats_v2(entries_map: &CachedHeroItemStatsMap) -> String {
    let bucket_from_idx = |idx: u8| match idx {
        0 => Some(StratzBracketBucket::HeraldGuardian),
        1 => Some(StratzBracketBucket::CrusaderArchon),
        2 => Some(StratzBracketBucket::LegendAncient),
        3 => Some(StratzBracketBucket::DivineImmortal),
        _ => None,
    };
    let mut entries = Vec::with_capacity(entries_map.len());
    for (&(hero_id, role_idx_opt, bucket_idx_opt), stats) in entries_map {
        let mut starting = Vec::new();
        let mut full = Vec::new();
        for stat in stats {
            if stat.phase == ItemPhase::Starting {
                starting.push(format!(
                    r#"{{"itemId":{},"instance":0,"matchCount":{},"winCount":{},"wasGiven":false}}"#,
                    stat.item_id.0, stat.match_count, stat.win_count
                ));
            } else {
                let time_secs = (stat.avg_time_mins * 60.0).round().max(0.0) as i64;
                full.push(format!(
                    r#"{{"itemId":{},"phase":"{}","timeSecs":{},"instance":0,"matchCount":{},"winCount":{}}}"#,
                    stat.item_id.0,
                    phase_to_cache_key(stat.phase),
                    time_secs,
                    stat.match_count,
                    stat.win_count
                ));
            }
        }
        let role_field = role_idx_opt
            .and_then(|idx| Role::ALL.get(usize::from(idx)).copied())
            .map(|r| format!(r#","role":"{}""#, role_to_cache_key(r)))
            .unwrap_or_default();
        let bracket_field = bucket_idx_opt
            .and_then(bucket_from_idx)
            .map(|b| format!(r#","bracket":"{}""#, b.cache_key()))
            .unwrap_or_default();
        entries.push(format!(
            r#"{{"heroId":{}{}{},"itemStartingPurchase":[{}],"itemFullPurchase":[{}]}}"#,
            hero_id,
            role_field,
            bracket_field,
            starting.join(","),
            full.join(",")
        ));
    }
    format!("[{}]", entries.join(","))
}
