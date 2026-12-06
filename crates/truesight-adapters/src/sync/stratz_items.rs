//! STRATZ item catalog and hero item-purchase requests and parsing.

use super::item_cache::{ParsedHeroItemStatsEntry, phase_from_cache_key};
use super::json::{
    extract_balanced_braces, extract_bool_field, extract_i64_field, extract_json_array_for_key,
    extract_str_field, extract_u64_field,
};
use super::opendota_items::{phase_from_avg_mins, phase_from_avg_mins_for_role};
use super::stratz::{STRATZ_USER_AGENT_HEADER, has_nonempty_graphql_errors};
use crate::platform::run_curl;
use truesight_core::domain::{
    Bracket, HeroId, HeroItemStat, ItemCatalogEntry, ItemId, ItemPhase, Role,
};
use truesight_core::ports::PortError;

/// Four STRATZ `RankBracketBasicEnum` pairs queried and cached per `(hero, role)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum StratzBracketBucket {
    HeraldGuardian = 0,
    CrusaderArchon = 1,
    LegendAncient = 2,
    DivineImmortal = 3,
}

impl StratzBracketBucket {
    pub(super) const ALL: [Self; 4] = [
        Self::HeraldGuardian,
        Self::CrusaderArchon,
        Self::LegendAncient,
        Self::DivineImmortal,
    ];

    pub(super) const fn index(self) -> u8 {
        self as u8
    }

    const fn gql_name(self) -> &'static str {
        match self {
            Self::HeraldGuardian => "HERALD_GUARDIAN",
            Self::CrusaderArchon => "CRUSADER_ARCHON",
            Self::LegendAncient => "LEGEND_ANCIENT",
            Self::DivineImmortal => "DIVINE_IMMORTAL",
        }
    }

    const fn alias_prefix(self) -> &'static str {
        match self {
            Self::HeraldGuardian => "hg",
            Self::CrusaderArchon => "ca",
            Self::LegendAncient => "la",
            Self::DivineImmortal => "di",
        }
    }

    pub(crate) const fn cache_key(self) -> &'static str {
        self.gql_name()
    }

    pub(super) fn from_cache_key(raw: &str) -> Option<Self> {
        match raw.trim() {
            "HERALD_GUARDIAN" => Some(Self::HeraldGuardian),
            "CRUSADER_ARCHON" => Some(Self::CrusaderArchon),
            "LEGEND_ANCIENT" => Some(Self::LegendAncient),
            "DIVINE_IMMORTAL" => Some(Self::DivineImmortal),
            _ => None,
        }
    }

    pub(super) const fn medals_with_intra_scale(self) -> [(Bracket, f32); 2] {
        match self {
            Self::HeraldGuardian => [(Bracket::Herald, 1.022), (Bracket::Guardian, 0.978)],
            Self::CrusaderArchon => [(Bracket::Crusader, 1.024), (Bracket::Archon, 0.976)],
            Self::LegendAncient => [(Bracket::Legend, 1.020), (Bracket::Ancient, 0.980)],
            Self::DivineImmortal => [(Bracket::Divine, 1.016), (Bracket::Immortal, 0.984)],
        }
    }
}

const fn stratz_position_enum(role: Role) -> &'static str {
    match role {
        Role::Carry => "POSITION_1",
        Role::Mid => "POSITION_2",
        Role::Offlane => "POSITION_3",
        Role::SoftSupport => "POSITION_4",
        Role::HardSupport => "POSITION_5",
        _ => "POSITION_1",
    }
}

pub(crate) fn stratz_hero_item_purchases_graphql_payload_for_role(
    hero_id: u16,
    role: Option<Role>,
) -> String {
    let pos_arg = role
        .map(|r| format!(", positionIds: [{}]", stratz_position_enum(r)))
        .unwrap_or_default();
    let mut parts = Vec::with_capacity(StratzBracketBucket::ALL.len() * 3);
    for bucket in StratzBracketBucket::ALL {
        let p = bucket.alias_prefix();
        let b = bucket.gql_name();
        parts.push(format!(
            "{p}Start: itemStartingPurchase(heroId: {hero_id}{pos_arg}, bracketBasicIds: [{b}]) {{ itemId instance matchCount winCount wasGiven }}"
        ));
        parts.push(format!(
            "{p}Boot: itemBootPurchase(heroId: {hero_id}{pos_arg}, bracketBasicIds: [{b}]) {{ itemId time matchCount winCount }}"
        ));
        parts.push(format!(
            "{p}Full: itemFullPurchase(heroId: {hero_id}{pos_arg}, bracketBasicIds: [{b}], matchLimit: 1) {{ itemId time instance matchCount winCount }}"
        ));
    }
    format!(r#"{{"query":"{{ heroStats {{ {} }} }}"}}"#, parts.join(" "))
}

#[cfg(test)]
pub(crate) fn stratz_hero_item_purchases_graphql_payload(hero_id: u16) -> String {
    stratz_hero_item_purchases_graphql_payload_for_role(hero_id, None)
}

pub(super) fn fetch_stratz_hero_item_purchases_graphql_for_role(
    token: &str,
    hero_id: u16,
    role: Option<Role>,
) -> Result<String, PortError> {
    let auth_header = format!("Authorization: Bearer {token}");
    let query = stratz_hero_item_purchases_graphql_payload_for_role(hero_id, role);
    run_curl(
        "https://api.stratz.com/graphql",
        &[
            "-H",
            "Content-Type: application/json",
            "-H",
            STRATZ_USER_AGENT_HEADER,
            "-H",
            &auth_header,
            "-d",
            &query,
        ],
        "STRATZ item builds fetch",
    )
}

pub(super) fn parse_stratz_item_constants_json(json: &str) -> Vec<ItemCatalogEntry> {
    let mut entries = Vec::new();
    let Some(items_idx) = json.find("\"items\"") else {
        return entries;
    };
    let rest = &json[items_idx..];
    let Some(arr_start_rel) = rest.find('[') else {
        return entries;
    };
    let mut pos = items_idx + arr_start_rel + 1;
    let bytes = json.as_bytes();
    while pos < bytes.len() {
        match bytes[pos] {
            b']' => break,
            b'{' => {
                let Some((obj_slice, next_pos)) = extract_balanced_braces(json, pos) else {
                    break;
                };
                if let Some(id_val) =
                    extract_u64_field(obj_slice, "\"id\"").and_then(|v| u16::try_from(v).ok())
                    && id_val > 0
                {
                    let raw_name = extract_str_field(obj_slice, "\"name\"").unwrap_or("");
                    let slug = raw_name
                        .strip_prefix("item_")
                        .unwrap_or(raw_name)
                        .to_string();
                    let display_name = extract_str_field(obj_slice, "\"displayName\"")
                        .unwrap_or(&slug)
                        .to_string();
                    let cost = extract_u64_field(obj_slice, "\"cost\"").unwrap_or(0) as u32;
                    let is_recipe = extract_bool_field(obj_slice, "\"isRecipe\"").unwrap_or(false);
                    let mut components = Vec::new();
                    let mut comp_search = obj_slice;
                    while let Some(c_idx) = comp_search.find("\"componentId\"") {
                        let sub = &comp_search[c_idx..];
                        if let Some(cid) = extract_u64_field(sub, "\"componentId\"")
                            .and_then(|v| u16::try_from(v).ok())
                            && cid > 0
                        {
                            components.push(ItemId(cid));
                        }
                        comp_search = &comp_search[c_idx + "\"componentId\"".len()..];
                    }
                    entries.push(ItemCatalogEntry {
                        id: ItemId(id_val),
                        slug,
                        display_name,
                        cost,
                        components,
                        is_recipe,
                        is_consumable_drop: cost == 0 && !is_recipe,
                    });
                }
                pos = next_pos;
            }
            _ => pos += 1,
        }
    }
    entries
}

fn parse_stratz_purchase_arrays(
    start_arr: Option<&str>,
    boot_arr: Option<&str>,
    full_arr: Option<&str>,
    force_full_minutes: bool,
    role: Option<Role>,
) -> Vec<HeroItemStat> {
    let mut buckets: Vec<(ItemId, ItemPhase, f64, u64, u64)> = Vec::new();

    if let Some(arr_slice) = start_arr {
        for obj_chunk in arr_slice.split('{').skip(1) {
            let Some(end) = obj_chunk.find('}') else {
                continue;
            };
            let block = &obj_chunk[..end];
            if extract_bool_field(block, "\"wasGiven\"") == Some(true) {
                continue;
            }
            let Some(id_val) =
                extract_u64_field(block, "\"itemId\"").and_then(|v| u16::try_from(v).ok())
            else {
                continue;
            };
            let matches = extract_u64_field(block, "\"matchCount\"").unwrap_or(0);
            let wins = extract_u64_field(block, "\"winCount\"").unwrap_or(0);
            if id_val == 0 || matches == 0 {
                continue;
            }
            upsert_item_stat_bucket(
                &mut buckets,
                ItemId(id_val),
                ItemPhase::Starting,
                0.0,
                matches,
                wins,
            );
        }
    }

    if let Some(arr_slice) = boot_arr {
        for obj_chunk in arr_slice.split('{').skip(1) {
            let Some(end) = obj_chunk.find('}') else {
                continue;
            };
            let block = &obj_chunk[..end];
            let Some(id_val) =
                extract_u64_field(block, "\"itemId\"").and_then(|v| u16::try_from(v).ok())
            else {
                continue;
            };
            let matches = extract_u64_field(block, "\"matchCount\"").unwrap_or(0);
            let wins = extract_u64_field(block, "\"winCount\"").unwrap_or(0);
            let time_raw = extract_i64_field(block, "\"time\"").unwrap_or(0).max(0) as u64;
            if id_val == 0 || matches == 0 {
                continue;
            }
            // STRATZ `itemBootPurchase.time` returns the cumulative seconds sum across all matches.
            let avg_mins = if time_raw >= matches.saturating_mul(120) {
                (time_raw as f64 / matches as f64) / 60.0
            } else if time_raw >= 120 {
                time_raw as f64 / 60.0
            } else {
                time_raw as f64
            };
            let avg_mins_f32 = avg_mins as f32;
            let phase = if avg_mins_f32 <= 16.0 {
                ItemPhase::Early
            } else {
                phase_from_avg_mins_for_role(avg_mins_f32, role)
            };
            upsert_item_stat_bucket(&mut buckets, ItemId(id_val), phase, avg_mins, matches, wins);
        }
    }

    if let Some(arr_slice) = full_arr {
        // Aggregate per itemId across minute buckets so weighted average time cleanly maps to one phase,
        // while preserving explicit persisted `phase` fields from v2 cache entries.
        let mut full_agg: std::collections::BTreeMap<u16, (f64, u64, u64)> =
            std::collections::BTreeMap::new();
        for obj_chunk in arr_slice.split('{').skip(1) {
            let Some(end) = obj_chunk.find('}') else {
                continue;
            };
            let block = &obj_chunk[..end];
            let Some(id_val) =
                extract_u64_field(block, "\"itemId\"").and_then(|v| u16::try_from(v).ok())
            else {
                continue;
            };
            let matches = extract_u64_field(block, "\"matchCount\"").unwrap_or(0);
            let wins = extract_u64_field(block, "\"winCount\"").unwrap_or(0);
            if id_val == 0 || matches == 0 {
                continue;
            }
            let avg_mins = if let Some(secs) = extract_i64_field(block, "\"timeSecs\"") {
                secs.max(0) as f64 / 60.0
            } else {
                let raw_time = extract_i64_field(block, "\"time\"").unwrap_or(0).max(0);
                if force_full_minutes && raw_time < 180 {
                    raw_time as f64
                } else if raw_time >= 120 {
                    raw_time as f64 / 60.0
                } else {
                    raw_time as f64
                }
            };
            if let Some(explicit_phase) =
                extract_str_field(block, "\"phase\"").and_then(phase_from_cache_key)
            {
                upsert_item_stat_bucket(
                    &mut buckets,
                    ItemId(id_val),
                    explicit_phase,
                    avg_mins,
                    matches,
                    wins,
                );
            } else {
                let slot = full_agg.entry(id_val).or_insert((0.0, 0, 0));
                slot.0 += avg_mins * matches as f64;
                slot.1 += matches;
                slot.2 += wins;
            }
        }
        for (raw_id, (weighted_mins, matches, wins)) in full_agg {
            if matches > 0 {
                let avg_mins = weighted_mins / matches as f64;
                let phase = phase_from_avg_mins_for_role(avg_mins as f32, role);
                upsert_item_stat_bucket(
                    &mut buckets,
                    ItemId(raw_id),
                    phase,
                    avg_mins,
                    matches,
                    wins,
                );
            }
        }
    }

    buckets
        .into_iter()
        .map(
            |(item_id, phase, weighted_mins, matches, wins)| HeroItemStat {
                item_id,
                phase,
                avg_time_mins: if matches > 0 {
                    (weighted_mins / matches as f64) as f32
                } else {
                    0.0
                },
                match_count: matches.min(u64::from(u32::MAX)) as u32,
                win_count: wins.min(u64::from(u32::MAX)) as u32,
            },
        )
        .collect()
}

/// Parses STRATZ `itemStartingPurchase` + `itemBootPurchase` + `itemFullPurchase` JSON arrays
/// (or cached `timeSecs` payloads) into aggregated `HeroItemStat` rows.
pub fn parse_stratz_hero_item_purchase_json(json: &str) -> Vec<HeroItemStat> {
    parse_stratz_hero_item_purchase_json_for_role(json, None)
}

pub(crate) fn parse_stratz_hero_item_purchase_json_for_role(
    json: &str,
    role: Option<Role>,
) -> Vec<HeroItemStat> {
    if has_nonempty_graphql_errors(json) {
        return Vec::new();
    }
    parse_stratz_purchase_arrays(
        extract_json_array_for_key(json, "\"itemStartingPurchase\""),
        extract_json_array_for_key(json, "\"itemBootPurchase\""),
        extract_json_array_for_key(json, "\"itemFullPurchase\""),
        false,
        role,
    )
}

/// Parses an aliased 4-bracket live STRATZ item-build response (or legacy unaliased STRATZ payload)
/// into `(HeroId, Option<Role>, Option<StratzBracketBucket>, Vec<HeroItemStat>)` records.
pub(crate) fn parse_stratz_live_bracketed_item_purchases_json(
    json: &str,
    hero_id: HeroId,
    role: Option<Role>,
) -> Vec<ParsedHeroItemStatsEntry> {
    if has_nonempty_graphql_errors(json) {
        return Vec::new();
    }
    let has_aliases = json.contains("\"hgFull\"")
        || json.contains("\"caFull\"")
        || json.contains("\"laFull\"")
        || json.contains("\"diFull\"");
    if has_aliases {
        let mut out = Vec::new();
        for bucket in StratzBracketBucket::ALL {
            let p = bucket.alias_prefix();
            let start_key = format!("\"{p}Start\"");
            let boot_key = format!("\"{p}Boot\"");
            let full_key = format!("\"{p}Full\"");
            let stats = parse_stratz_purchase_arrays(
                extract_json_array_for_key(json, &start_key),
                extract_json_array_for_key(json, &boot_key),
                extract_json_array_for_key(json, &full_key),
                true,
                role,
            );
            if !stats.is_empty() {
                out.push((hero_id, role, Some(bucket), stats));
            }
        }
        return out;
    }

    let stats = parse_stratz_hero_item_purchase_json_for_role(json, role);
    if stats.is_empty() {
        Vec::new()
    } else {
        vec![(hero_id, role, None, stats)]
    }
}

fn upsert_item_stat_bucket(
    buckets: &mut Vec<(ItemId, ItemPhase, f64, u64, u64)>,
    item_id: ItemId,
    phase: ItemPhase,
    avg_mins: f64,
    matches: u64,
    wins: u64,
) {
    if let Some(entry) = buckets
        .iter_mut()
        .find(|(id, p, _, _, _)| *id == item_id && *p == phase)
    {
        entry.2 += avg_mins * matches as f64;
        entry.3 += matches;
        entry.4 += wins;
    } else {
        buckets.push((item_id, phase, avg_mins * matches as f64, matches, wins));
    }
}

pub(super) fn finalize_weighted_item_buckets(
    buckets: std::collections::BTreeMap<u16, (f64, u64, u64)>,
) -> Vec<HeroItemStat> {
    buckets
        .into_iter()
        .map(|(raw_id, (weighted_mins, matches, wins))| {
            let avg_time_mins = if matches > 0 {
                (weighted_mins / matches as f64) as f32
            } else {
                0.0
            };
            HeroItemStat {
                item_id: ItemId(raw_id),
                phase: phase_from_avg_mins(avg_time_mins),
                avg_time_mins,
                match_count: matches.min(u64::from(u32::MAX)) as u32,
                win_count: wins.min(u64::from(u32::MAX)) as u32,
            }
        })
        .collect()
}
