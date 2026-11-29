//! `item_catalog_data.rs`: the embedded shop-item catalog used by the item-build engine.
//!
//! Membership: every OpenDota item that is not a recipe scroll and has a shop cost, minus the
//! curated [`EXCLUDED_ITEM_IDS`], plus the curated [`FORCED_ITEM_IDS`]. New patch items therefore
//! enter automatically; deliberate exclusions stay explicit and reviewable.

use crate::inputs::{Meta, RawItem};
use std::collections::HashMap;

/// Purchasable items that never belong in a build recommendation: couriers, cheese, event or Roshan
/// consumables, and upgrade-level variants whose base item is the build step.
pub const EXCLUDED_ITEM_IDS: &[u16] = &[
    33, 45, 106, 182, 193, 194, 196, 241, 257, 260, 286, 369, 725, 727, 908, 1032, 1154, 1801,
];
/// Zero-cost items that must stay: the free Observer Ward and the two neutral Lotus drops.
pub const FORCED_ITEM_IDS: &[u16] = &[42, 4204, 4205];
/// Forced items emitted as `drop_row` (neutral drops that cost nothing and are not consumable shop items).
pub const DROP_ITEM_IDS: &[u16] = &[4204, 4205];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogRow {
    pub id: u16,
    pub slug: String,
    pub name: String,
    pub cost: u32,
    pub components: Vec<u16>,
    pub is_drop: bool,
}

#[derive(Debug, Default)]
pub struct CatalogReport {
    /// Component slugs that resolve to no known item (dropped from the row).
    pub unresolved_components: Vec<(u16, String)>,
    /// Ids added since the previous catalog, for the maintainer's changelog.
    pub added: Vec<u16>,
}

pub fn is_member(item: &RawItem) -> bool {
    if FORCED_ITEM_IDS.contains(&item.id) {
        return true;
    }
    !item.key.contains("recipe") && item.cost > 0 && !EXCLUDED_ITEM_IDS.contains(&item.id)
}

/// Splits `dagon_2` into `("dagon", 2)`; only used to chain upgrade levels without live components.
fn level_split(key: &str) -> Option<(&str, u32)> {
    let (base, level) = key.rsplit_once('_')?;
    Some((base, level.parse().ok()?)).filter(|(_, n)| *n >= 2)
}

pub fn build_rows(items: &[RawItem], previous_ids: &[u16]) -> (Vec<CatalogRow>, CatalogReport) {
    let by_key: HashMap<&str, u16> = items.iter().map(|i| (i.key.as_str(), i.id)).collect();
    let mut report = CatalogReport::default();
    let mut rows = Vec::new();
    for item in items.iter().filter(|i| is_member(i)) {
        let components = match &item.components {
            Some(list) => list
                .iter()
                .filter(|c| !c.is_empty() && !c.contains("recipe"))
                .filter_map(|c| {
                    let id = by_key.get(c.as_str()).copied();
                    if id.is_none() {
                        report.unresolved_components.push((item.id, c.clone()));
                    }
                    id
                })
                .collect(),
            // Upgrade levels (`dagon_2`) list no components upstream: chain to the previous level.
            None => level_split(&item.key)
                .and_then(|(base, level)| {
                    let previous = if level == 2 {
                        base.to_owned()
                    } else {
                        format!("{base}_{}", level - 1)
                    };
                    by_key.get(previous.as_str()).copied()
                })
                .map(|id| vec![id])
                .unwrap_or_default(),
        };
        if !previous_ids.contains(&item.id) {
            report.added.push(item.id);
        }
        rows.push(CatalogRow {
            id: item.id,
            slug: item.key.clone(),
            name: item.name.clone(),
            cost: item.cost,
            components,
            is_drop: DROP_ITEM_IDS.contains(&item.id),
        });
    }
    rows.sort_by_key(|r| r.id);
    (rows, report)
}

/// Renders `s` as an escaped Rust string literal; every untrusted string in generated sources goes through it.
pub(crate) fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Formats one table row exactly as `rustfmt` (defaults: width 100, `fn_call_width` 60) would.
pub fn render_row(row: &CatalogRow) -> String {
    let comps = format!(
        "&[{}]",
        row.components
            .iter()
            .map(u16::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    );
    let (func, mut args) = if row.is_drop {
        (
            "drop_row",
            vec![row.id.to_string(), quoted(&row.slug), quoted(&row.name)],
        )
    } else {
        (
            "item_row",
            vec![
                row.id.to_string(),
                quoted(&row.slug),
                quoted(&row.name),
                row.cost.to_string(),
            ],
        )
    };
    args.push(comps);
    // rustfmt keeps a call on one line only when its arguments fit `fn_call_width` (60) and the line fits 100.
    let joined = args.join(", ");
    let one_line = format!("    {func}({joined}),");
    if joined.chars().count() <= 60 && one_line.chars().count() <= 100 {
        return one_line;
    }
    let mut out = format!("    {func}(\n");
    for arg in &args {
        out.push_str(&format!("        {arg},\n"));
    }
    out.push_str("    ),");
    out
}

const TABLE_MARKER: &str = "pub(crate) const EMBEDDED_ITEM_CATALOG: &[StaticItemRow] = &[";

/// Ids already present in the existing catalog file (used to report additions).
pub fn existing_ids(existing: &str) -> Vec<u16> {
    let Some(start) = existing.find(TABLE_MARKER) else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    let mut expect_id = false;
    for line in existing[start..].lines() {
        let t = line.trim();
        if let Some(rest) = t
            .strip_prefix("item_row(")
            .or_else(|| t.strip_prefix("drop_row("))
        {
            if rest.is_empty() {
                expect_id = true;
            } else if let Some(id) = rest.split(',').next().and_then(|n| n.trim().parse().ok()) {
                ids.push(id);
            }
        } else if expect_id {
            if let Ok(id) = t.trim_end_matches(',').parse::<u16>() {
                ids.push(id);
            }
            expect_id = false;
        }
    }
    ids
}

pub fn render_file(existing: &str, rows: &[CatalogRow], meta: &Meta) -> Result<String, String> {
    let prelude = crate::heroes::prelude_before(existing, TABLE_MARKER)?;
    let mut out = format!(
        "// Generated by `cargo xtask snapshots generate`; do not edit by hand.\n\
         // Source: OpenDota /api/constants/items ({} shop items), patch {} (released {}), fetched {}.\n\
         // Membership and curation rules live in xtask/src/catalog.rs.\n",
        rows.len(),
        meta.patch,
        meta.patch_released,
        meta.fetched,
    );
    out.push_str(prelude.trim_start_matches('\n'));
    out.push('\n');
    out.push_str(TABLE_MARKER);
    out.push('\n');
    for row in rows {
        out.push_str(&render_row(row));
        out.push('\n');
    }
    out.push_str("];\n");
    Ok(out)
}
