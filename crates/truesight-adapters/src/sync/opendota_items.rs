//! OpenDota item constants, timings and popularity parsing.

use super::json::{
    extract_balanced_braces, extract_i64_field, extract_str_array_field, extract_str_field,
    extract_u64_field, extract_u64_or_quoted_field,
};
use super::stratz::has_nonempty_graphql_errors;
use super::stratz_items::{finalize_weighted_item_buckets, parse_stratz_item_constants_json};
use crate::item_repo::SeededItemMetaRepository;
use truesight_core::domain::{HeroItemStat, ItemCatalogEntry, ItemId, ItemPhase, Role};
use truesight_core::ports::ItemMetaRepository;

pub(super) fn phase_from_avg_mins(avg_mins: f32) -> ItemPhase {
    if avg_mins < 12.0 {
        ItemPhase::Early
    } else if avg_mins <= 24.5 {
        ItemPhase::Core
    } else {
        ItemPhase::Late
    }
}

pub(super) fn phase_from_avg_mins_for_role(avg_mins: f32, role: Option<Role>) -> ItemPhase {
    match role {
        Some(Role::SoftSupport | Role::HardSupport) => {
            if avg_mins < 13.0 {
                ItemPhase::Early
            } else if avg_mins <= 28.5 {
                ItemPhase::Core
            } else {
                ItemPhase::Late
            }
        }
        _ => phase_from_avg_mins(avg_mins),
    }
}

/// Parses OpenDota `/api/constants/items` object or STRATZ `constants.items` array into `ItemCatalogEntry` records.
pub fn parse_opendota_item_constants_json(json: &str) -> Vec<ItemCatalogEntry> {
    let trimmed = json.trim();
    if trimmed.is_empty() || has_nonempty_graphql_errors(trimmed) {
        return Vec::new();
    }

    if trimmed.contains("\"constants\"") && trimmed.contains("\"items\"") {
        return parse_stratz_item_constants_json(trimmed);
    }

    let mut staged: Vec<(ItemCatalogEntry, Vec<String>)> = Vec::new();
    let bytes = trimmed.as_bytes();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let Some(rel_quote) = trimmed[pos..].find('"') else {
            break;
        };
        let key_start = pos + rel_quote + 1;
        let Some(rel_end) = trimmed[key_start..].find('"') else {
            break;
        };
        let key = &trimmed[key_start..key_start + rel_end];
        let after_key = trimmed[key_start + rel_end + 1..].trim_start();
        if let Some(after_colon) = after_key.strip_prefix(':') {
            let after_colon_trim = after_colon.trim_start();
            if after_colon_trim.starts_with('{') {
                let obj_offset = trimmed.len() - after_colon_trim.len();
                if let Some((obj_slice, next_pos)) = extract_balanced_braces(trimmed, obj_offset) {
                    if let Some(id_val) =
                        extract_u64_field(obj_slice, "\"id\"").and_then(|v| u16::try_from(v).ok())
                        && id_val > 0
                    {
                        let slug = key.strip_prefix("item_").unwrap_or(key).to_string();
                        let display_name = extract_str_field(obj_slice, "\"dname\"")
                            .unwrap_or(&slug)
                            .to_string();
                        let cost = extract_u64_field(obj_slice, "\"cost\"").unwrap_or(0) as u32;
                        let is_recipe = slug.contains("recipe") || display_name.contains("Recipe");
                        let raw_components = extract_str_array_field(obj_slice, "\"components\"");
                        staged.push((
                            ItemCatalogEntry {
                                id: ItemId(id_val),
                                slug,
                                display_name,
                                cost,
                                components: Vec::new(),
                                is_recipe,
                                is_consumable_drop: cost == 0 && !is_recipe,
                            },
                            raw_components,
                        ));
                    }
                    pos = next_pos;
                    continue;
                }
            }
        }
        pos = key_start + rel_end + 1;
    }

    let fallback_repo = SeededItemMetaRepository::new();
    let mut slug_to_id = std::collections::HashMap::with_capacity(staged.len());
    for (entry, _) in &staged {
        slug_to_id.insert(entry.slug.to_ascii_lowercase(), entry.id);
    }

    staged
        .into_iter()
        .map(|(mut entry, raw_components)| {
            entry.components = raw_components
                .into_iter()
                .filter_map(|comp_slug| {
                    slug_to_id
                        .get(&comp_slug.to_ascii_lowercase())
                        .copied()
                        .or_else(|| fallback_repo.item_by_slug(&comp_slug).map(|e| e.id))
                })
                .collect();
            entry
        })
        .collect()
}

/// Parses OpenDota `/api/scenarios/itemTimings` JSON rows into aggregated `Vec<HeroItemStat>`,
/// weighting purchase times across all time buckets for each item.
pub fn parse_opendota_item_timings_json(
    json: &str,
    catalog: &SeededItemMetaRepository,
) -> Vec<HeroItemStat> {
    let mut agg: std::collections::BTreeMap<u16, (f64, u64, u64)> =
        std::collections::BTreeMap::new();
    for obj_chunk in json.split('{').skip(1) {
        let Some(end) = obj_chunk.find('}') else {
            continue;
        };
        let block = &obj_chunk[..end];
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
        let prelim_phase = phase_from_avg_mins(avg_mins as f32);
        if !crate::item_repo::is_valid_timed_progression_item_for_phase(
            catalog,
            entry.id,
            prelim_phase,
        ) {
            continue;
        }
        let slot = agg.entry(entry.id.0).or_insert((0.0, 0, 0));
        slot.0 += avg_mins * matches as f64;
        slot.1 += matches;
        slot.2 += wins;
    }
    finalize_weighted_item_buckets(agg)
}

/// Parses OpenDota `/api/heroes/{hero_id}/itemPopularity` JSON into `Vec<HeroItemStat>`.
pub fn parse_opendota_item_popularity_json(
    json: &str,
    catalog: &SeededItemMetaRepository,
) -> Vec<HeroItemStat> {
    let sections = [
        ("\"start_game_items\"", ItemPhase::Starting, 0.0_f32),
        ("\"early_game_items\"", ItemPhase::Early, 7.5_f32),
        ("\"mid_game_items\"", ItemPhase::Core, 18.5_f32),
        ("\"late_game_items\"", ItemPhase::Late, 31.0_f32),
    ];
    let mut out: Vec<HeroItemStat> = Vec::new();
    for (section_key, phase, default_mins) in sections {
        let Some(idx) = json.find(section_key) else {
            continue;
        };
        let Some(brace_rel) = json[idx..].find('{') else {
            continue;
        };
        let Some((obj_slice, _)) = extract_balanced_braces(json, idx + brace_rel) else {
            continue;
        };
        let inner = obj_slice
            .trim()
            .trim_start_matches('{')
            .trim_end_matches('}');
        for pair in inner.split(',') {
            let Some((raw_k, raw_v)) = pair.split_once(':') else {
                continue;
            };
            let Ok(id_num) = raw_k.trim().trim_matches('"').parse::<u16>() else {
                continue;
            };
            let Ok(count) = raw_v.trim().trim_matches('"').parse::<u32>() else {
                continue;
            };
            if id_num == 0 || count == 0 {
                continue;
            }
            let item_id = ItemId(id_num);
            let Some(entry) = catalog.item_catalog(item_id) else {
                continue;
            };
            if (entry.cost == 0 && entry.is_consumable_drop) || entry.is_recipe {
                continue;
            }
            if phase != ItemPhase::Starting
                && (!crate::item_repo::is_valid_timed_progression_item(catalog, item_id)
                    || truesight_core::domain::all_referenced_counter_item_ids().contains(&item_id))
            {
                continue;
            }
            if !out.iter().any(|s| s.item_id == item_id) {
                out.push(HeroItemStat {
                    item_id,
                    phase,
                    avg_time_mins: default_mins,
                    match_count: count,
                    win_count: count.div_ceil(2),
                });
            }
        }
    }
    out
}
