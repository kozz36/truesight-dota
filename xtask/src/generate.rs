//! Orchestration: committed inputs -> the three generated `.rs` tables.

use crate::{catalog, heroes, inputs, pairs};
use std::fs;
use std::path::Path;

pub const HERO_RS: &str = "crates/truesight-adapters/src/snapshot_data.rs";
pub const PAIRS_RS: &str = "crates/truesight-adapters/src/snapshot_pairs.rs";
pub const CATALOG_RS: &str = "crates/truesight-adapters/src/item_catalog_data.rs";

/// Largest tolerated absolute mean of any synergy row, in basis points (rounding noise only).
pub const SYNERGY_ROW_MEAN_TOLERANCE_BP: f64 = 1.5;

#[derive(Debug)]
pub struct Generated {
    pub files: Vec<(&'static str, String)>,
    pub warnings: Vec<String>,
}

/// Rejects tables that break the statistical invariants of `AGENTS.md` section 2.
pub fn validate_pairs(rows: &[pairs::PairRow]) -> Result<(), String> {
    let cell: std::collections::HashMap<(u16, u16), &pairs::PairRow> =
        rows.iter().map(|r| ((r.a, r.b), r)).collect();
    let mut row_sum: std::collections::BTreeMap<u16, (i64, i64)> =
        std::collections::BTreeMap::new();
    for r in rows {
        let mirror = cell
            .get(&(r.b, r.a))
            .ok_or_else(|| format!("pair ({}, {}) has no mirror", r.a, r.b))?;
        if r.counter_bp != -mirror.counter_bp {
            return Err(format!(
                "counter antisymmetry violated at ({}, {})",
                r.a, r.b
            ));
        }
        if r.synergy_bp != mirror.synergy_bp {
            return Err(format!("synergy symmetry violated at ({}, {})", r.a, r.b));
        }
        let entry = row_sum.entry(r.a).or_default();
        entry.0 += i64::from(r.synergy_bp);
        entry.1 += 1;
    }
    for (hero, (sum, count)) in row_sum {
        let mean = sum as f64 / count as f64;
        if mean.abs() > SYNERGY_ROW_MEAN_TOLERANCE_BP {
            return Err(format!(
                "synergy row of hero {hero} has mean {mean:.2} bp (limit {SYNERGY_ROW_MEAN_TOLERANCE_BP})"
            ));
        }
    }
    Ok(())
}

/// Reads a workspace file with line endings normalized to `\n`, so `check` stays byte-exact on
/// Windows checkouts where Git converts the committed LF files to CRLF.
fn read(root: &Path, rel: &str) -> Result<String, String> {
    fs::read_to_string(root.join(rel))
        .map(|s| s.replace("\r\n", "\n"))
        .map_err(|e| format!("{rel}: {e}"))
}

pub fn generate(root: &Path) -> Result<Generated, String> {
    let inputs = inputs::load(root)?;
    let mut warnings = Vec::new();

    let (hero_rows, hero_report) = heroes::build_rows(&inputs.hero_stats, &inputs.roles);
    if !hero_report.missing_roles.is_empty() {
        warnings.push(format!(
            "heroes without curated roles (fallback guess used, review xtask/data/curated_hero_roles.json): {:?}",
            hero_report.missing_roles
        ));
    }
    if !hero_report.no_pick_data.is_empty() {
        warnings.push(format!(
            "heroes with no pick data (neutral 50%): {:?}",
            hero_report.no_pick_data
        ));
    }

    let hero_ids: Vec<u16> = hero_rows.iter().map(|r| r.id).collect();
    let (pair_rows, pair_report) = pairs::build_pairs(&hero_ids, &inputs.matchups, &inputs.priors);
    validate_pairs(&pair_rows)?;
    if pair_report.missing_pairs > 0 {
        warnings.push(format!(
            "{} ordered pairs have no matchup data (neutral counter)",
            pair_report.missing_pairs
        ));
    }
    if pair_report.inconsistent_games > 0 {
        warnings.push(format!(
            "{} pairs disagree on games played between captures",
            pair_report.inconsistent_games
        ));
    }
    if !pair_report.heroes_without_synergy.is_empty() {
        warnings.push(format!(
            "heroes without a synergy prior (neutral 0 bp): {:?}",
            pair_report.heroes_without_synergy
        ));
    }

    let existing_catalog = read(root, CATALOG_RS)?;
    let (catalog_rows, catalog_report) =
        catalog::build_rows(&inputs.items, &catalog::existing_ids(&existing_catalog));
    if !catalog_report.added.is_empty() {
        warnings.push(format!(
            "items added to the catalog: {:?}",
            catalog_report.added
        ));
    }
    if !catalog_report.unresolved_components.is_empty() {
        warnings.push(format!(
            "unresolved item components: {:?}",
            catalog_report.unresolved_components
        ));
    }

    Ok(Generated {
        files: vec![
            (
                HERO_RS,
                heroes::render_file(&read(root, HERO_RS)?, &hero_rows, &inputs.meta)?,
            ),
            (
                PAIRS_RS,
                pairs::render_file(&pair_rows, hero_rows.len(), &inputs.meta),
            ),
            (
                CATALOG_RS,
                catalog::render_file(&existing_catalog, &catalog_rows, &inputs.meta)?,
            ),
        ],
        warnings,
    })
}

pub fn write_all(root: &Path) -> Result<(), String> {
    let generated = generate(root)?;
    for warning in &generated.warnings {
        eprintln!("warning: {warning}");
    }
    for (rel, content) in &generated.files {
        fs::write(root.join(rel), content).map_err(|e| format!("{rel}: {e}"))?;
        println!("wrote {rel} ({} lines)", content.lines().count());
    }
    Ok(())
}

pub fn check_all(root: &Path) -> Result<(), String> {
    let generated = generate(root)?;
    let stale: Vec<&str> = generated
        .files
        .iter()
        .filter(|(rel, content)| read(root, rel).map_or(true, |on_disk| on_disk != *content))
        .map(|(rel, _)| *rel)
        .collect();
    if stale.is_empty() {
        println!("snapshots are up to date");
        Ok(())
    } else {
        Err(format!(
            "out of date, run `cargo xtask snapshots generate`: {}",
            stale.join(", ")
        ))
    }
}
