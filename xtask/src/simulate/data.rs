//! The hero and item data the simulator draws from, read from the committed generator inputs
//! (`data/opendota_hero_stats.json`, `xtask/data/opendota_items.json`) through the same parsing and
//! catalog membership rules `snapshots generate` uses, so slugs match the embedded tables without the
//! xtask binary depending on `truesight-adapters`.

use crate::catalog::{self, CatalogRow};
use crate::inputs::{self, HERO_STATS_PATH, ITEMS_PATH};
use serde_json::Value;
use std::path::Path;

/// GSI draft ids the adapter accepts are `1..160`.
const MAX_GSI_HERO_ID: u64 = 160;

#[derive(Debug, Clone)]
pub struct SimData {
    /// `(hero id, npc_dota_hero_* slug)`.
    pub heroes: Vec<(u16, String)>,
    /// Catalog rows (recipes excluded, components resolved to ids), as embedded in `item_catalog_data.rs`.
    pub items: Vec<CatalogRow>,
}

/// Loads the data from the repository checkout at `root`.
pub fn load(root: &Path) -> Result<SimData, String> {
    inputs::ensure_publication_complete(root)?;
    let stats = inputs::read_json(root, HERO_STATS_PATH)?;
    let heroes = stats
        .as_array()
        .ok_or_else(|| format!("{HERO_STATS_PATH}: expected an array"))?
        .iter()
        .filter_map(|hero: &Value| {
            let id = hero
                .get("id")?
                .as_u64()
                .filter(|id| (1..MAX_GSI_HERO_ID).contains(id))?;
            let slug = hero.get("name")?.as_str()?;
            if !slug.starts_with("npc_dota_hero_") {
                return None;
            }
            Some((u16::try_from(id).ok()?, slug.to_owned()))
        })
        .collect();
    let raw = inputs::parse_items(&inputs::read_json(root, ITEMS_PATH)?)?;
    let (items, _) = catalog::build_rows(&raw, &[]);
    Ok(SimData { heroes, items })
}
