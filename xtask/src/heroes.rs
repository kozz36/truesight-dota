//! `snapshot_data.rs`: one `SnapshotHeroRow` per OpenDota hero.
//!
//! Bracket win rates and the 7-day momentum mirror `parse_hero_stats_json` in `truesight-adapters`
//! (same `f32` arithmetic, so the embedded fallback and the live sync agree). Attack type and the
//! disable/initiation flags come from the OpenDota `roles` tags; the ordered Pos 1-5 `primary_roles`
//! are curated (`xtask/data/curated_hero_roles.json`) because OpenDota has no such data.

use crate::inputs::Meta;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write;

/// `role_offsets` is indexed Carry, Mid, Offlane, SoftSupport, HardSupport.
pub(crate) const ROLE_ORDER: [&str; 5] = ["Carry", "Mid", "Offlane", "SoftSupport", "HardSupport"];
/// Offset literal for the 1st, 2nd, 3rd and 4th listed primary role; every other slot is `-0.03`.
const RANKED_OFFSETS: [&str; 4] = ["0.008", "0.0", "-0.008", "-0.008"];
const UNLISTED_OFFSET: &str = "-0.03";

#[derive(Debug, Clone, PartialEq)]
pub struct HeroRow {
    pub id: u16,
    pub slug: String,
    pub name: String,
    pub primary_roles: Vec<String>,
    pub bracket_winrates: [f32; 8],
    pub role_offsets: [&'static str; 5],
    pub ranged: bool,
    pub has_disable: bool,
    pub has_initiation: bool,
    pub trend_delta: f32,
}

#[derive(Debug, Default)]
pub struct HeroReport {
    /// Heroes with no curated roles; they fall back to [`fallback_roles`] and need a human review.
    pub missing_roles: Vec<u16>,
    /// Heroes with no pick data in any tier; they keep neutral `0.50` win rates.
    pub no_pick_data: Vec<u16>,
}

fn u64_field(hero: &Value, key: &str) -> u64 {
    hero.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn u64_series(hero: &Value, key: &str) -> Vec<u64> {
    hero.get(key)
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default()
}

/// Bayesian-smoothed (25 pseudo-games at 50%) win rate for rank tiers 1..=7, plus the extrapolated
/// Immortal slot (`tier7 + 0.35 * (tier7 - tier5)`). Returns `None` when no tier has any pick.
pub fn bracket_winrates(hero: &Value) -> Option<[f32; 8]> {
    let mut wrs = [0.50_f32; 8];
    let mut has_any = false;
    for tier in 1..=7_usize {
        let picks = u64_field(hero, &format!("{tier}_pick"));
        let wins = u64_field(hero, &format!("{tier}_win"));
        if picks > 0 {
            wrs[tier - 1] = ((wins as f32 + 25.0 * 0.50) / (picks as f32 + 25.0)).clamp(0.35, 0.65);
            has_any = true;
        }
    }
    if !has_any {
        return None;
    }
    // The Immortal slot extrapolates from the *published* (4-decimal) values, as the embedded table always did.
    let published = |w: f32| (f64::from(w) * 1e4).round() as f32 / 1e4;
    let (tier7, tier5) = (published(wrs[6]), published(wrs[4]));
    wrs[7] = (tier7 + 0.35 * (tier7 - tier5)).clamp(0.38, 0.60);
    Some(wrs)
}

/// 7-day momentum: recent two-day win rate (smoothed with 200 pseudo-games) minus the weekly one.
pub fn trend_delta(hero: &Value) -> f32 {
    let picks = u64_series(hero, "pub_pick_trend");
    let wins = u64_series(hero, "pub_win_trend");
    if picks.len() < 6 || wins.len() < 6 {
        return 0.0;
    }
    let pick_sum: u64 = picks.iter().sum();
    let win_sum: u64 = wins.iter().sum();
    if pick_sum == 0 {
        return 0.0;
    }
    let week_wr = win_sum as f32 / pick_sum as f32;
    let rec_p = (picks[picks.len() - 3] + picks[picks.len() - 2]) as f32;
    let rec_w = (wins[wins.len() - 3] + wins[wins.len() - 2]) as f32;
    let rec_wr = if rec_p > 0.0 {
        (rec_w + 200.0 * week_wr) / (rec_p + 200.0)
    } else {
        week_wr
    };
    (rec_wr - week_wr).clamp(-0.025, 0.025)
}

/// In-game name of a hero; OpenDota abbreviates the ones listed here.
fn display_name(id: u16, localized_name: &str) -> &str {
    match id {
        150 => "Bex & Bogg",
        _ => localized_name,
    }
}

/// Conservative guess for a hero nobody curated yet; flagged in the generator report.
pub fn fallback_roles(tags: &[&str]) -> Vec<String> {
    let has = |t: &str| tags.contains(&t);
    let mut roles = Vec::new();
    if has("Carry") {
        roles.push("Carry");
    }
    if has("Nuker") || has("Escape") {
        roles.push("Mid");
    }
    if has("Initiator") || has("Durable") {
        roles.push("Offlane");
    }
    if has("Support") {
        roles.push("SoftSupport");
        roles.push("HardSupport");
    }
    if roles.is_empty() {
        roles.push("Mid");
    }
    roles.into_iter().map(str::to_owned).collect()
}

/// `role_offsets` literals derived from the ordered `primary_roles` (first role is the main one).
pub fn role_offsets(primary_roles: &[String]) -> [&'static str; 5] {
    let mut offsets = [UNLISTED_OFFSET; 5];
    for (rank, role) in primary_roles.iter().take(RANKED_OFFSETS.len()).enumerate() {
        if let Some(slot) = ROLE_ORDER.iter().position(|r| r == role) {
            offsets[slot] = RANKED_OFFSETS[rank];
        }
    }
    offsets
}

pub fn build_rows(
    hero_stats: &[Value],
    curated_roles: &BTreeMap<u16, Vec<String>>,
) -> (Vec<HeroRow>, HeroReport) {
    let mut report = HeroReport::default();
    let mut rows = Vec::with_capacity(hero_stats.len());
    for hero in hero_stats {
        let Some(id) = hero
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|v| u16::try_from(v).ok())
        else {
            continue;
        };
        let tags: Vec<&str> = hero
            .get("roles")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let primary_roles = curated_roles.get(&id).cloned().unwrap_or_else(|| {
            report.missing_roles.push(id);
            fallback_roles(&tags)
        });
        let bracket_winrates = bracket_winrates(hero).unwrap_or_else(|| {
            report.no_pick_data.push(id);
            [0.50; 8]
        });
        rows.push(HeroRow {
            id,
            slug: hero
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            name: display_name(
                id,
                hero.get("localized_name")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            )
            .to_owned(),
            role_offsets: role_offsets(&primary_roles),
            primary_roles,
            bracket_winrates,
            ranged: hero.get("attack_type").and_then(Value::as_str) == Some("Ranged"),
            has_disable: tags.contains(&"Disabler"),
            has_initiation: tags.contains(&"Initiator"),
            trend_delta: trend_delta(hero),
        });
    }
    rows.sort_by_key(|r| r.id);
    (rows, report)
}

pub fn render_row(row: &HeroRow) -> String {
    let roles = row
        .primary_roles
        .iter()
        .map(|r| format!("Role::{r}"))
        .collect::<Vec<_>>()
        .join(", ");
    let wrs = row.bracket_winrates.map(|w| format!("{w:.4}")).join(", ");
    let mut line = String::new();
    let _ = write!(
        line,
        "    SnapshotHeroRow {{ id: {}, slug: {}, name: {}, primary_roles: &[{roles}], \
         bracket_winrates: [{wrs}], role_offsets: [{}], personal_matches: 0, personal_wins: 0, \
         attack_type: AttackType::{}, has_disable: {}, has_initiation: {}, trend_delta: {:.4}, \
         comfort_decay: 0.0000 }},",
        row.id,
        crate::catalog::quoted(&row.slug),
        crate::catalog::quoted(&row.name),
        row.role_offsets.join(", "),
        if row.ranged { "Ranged" } else { "Melee" },
        row.has_disable,
        row.has_initiation,
        row.trend_delta,
    );
    line
}

/// Splits an existing generated file into its hand-written prelude (everything between the leading
/// `//` header and `marker`) so the generator keeps struct definitions it does not own.
pub fn prelude_before(existing: &str, marker: &str) -> Result<String, String> {
    let start = existing
        .find(marker)
        .ok_or_else(|| format!("marker `{marker}` not found in the existing file"))?;
    let body = &existing[..start];
    let kept: Vec<&str> = body
        .lines()
        .skip_while(|l| l.starts_with("//") && !l.starts_with("///") && !l.starts_with("//!"))
        .collect();
    Ok(kept.join("\n"))
}

pub fn render_file(existing: &str, rows: &[HeroRow], meta: &Meta) -> Result<String, String> {
    let prelude = prelude_before(
        existing,
        "#[rustfmt::skip]\npub const OPENDOTA_HERO_SNAPSHOT",
    )?;
    let mut out = format!(
        "// Generated by `cargo xtask snapshots generate`; do not edit by hand.\n\
         // Source: OpenDota /api/heroStats ({} heroes), patch {} (released {}), fetched {}.\n\
         // Pos 1-5 roles are curated (xtask/data/curated_hero_roles.json); personal comfort is neutral.\n",
        rows.len(),
        meta.patch,
        meta.patch_released,
        meta.fetched,
    );
    out.push_str(prelude.trim_start_matches('\n'));
    out.push_str("\n#[rustfmt::skip]\npub const OPENDOTA_HERO_SNAPSHOT: &[SnapshotHeroRow] = &[\n");
    for row in rows {
        out.push_str(&render_row(row));
        out.push('\n');
    }
    out.push_str("];\n");
    Ok(out)
}
