//! What is still missing for an item, given what the player carries.

use crate::domain::ItemId;

#[cfg(test)]
mod tests;

/// Whole price and parts of an item. Items bought whole have no parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub cost: u32,
    pub parts: Vec<ItemId>,
}

/// One item to work towards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseStep {
    pub item: ItemId,
    /// Direct parts and whether the player carries each one.
    pub parts: Vec<(ItemId, bool)>,
    /// Gold still to be spent, at base prices.
    pub left: u32,
}

/// Recipes nest a few levels at most; this also stops a cyclic catalog.
const MAX_DEPTH: usize = 6;

fn take(inventory: &mut Vec<ItemId>, item: ItemId) -> bool {
    let found = inventory.iter().position(|id| *id == item);
    if let Some(at) = found {
        inventory.swap_remove(at);
    }
    found.is_some()
}

/// Value of the parts of `item` found in `inventory`, which are taken out of it.
fn paid(
    recipes: &impl Fn(ItemId) -> Option<Recipe>,
    item: ItemId,
    inventory: &mut Vec<ItemId>,
    depth: usize,
) -> u32 {
    let Some(recipe) = recipes(item) else {
        return 0;
    };
    if take(inventory, item) {
        return recipe.cost;
    }
    if depth == 0 {
        return 0;
    }
    let parts = recipe.parts.iter();
    parts
        .map(|part| paid(recipes, *part, inventory, depth - 1))
        .sum::<u32>()
        .min(recipe.cost)
}

/// What `item` still needs. Each carried item counts for one part only. `None` without its recipe.
pub fn purchase_step(
    recipes: &impl Fn(ItemId) -> Option<Recipe>,
    item: ItemId,
    inventory: &[ItemId],
) -> Option<PurchaseStep> {
    let recipe = recipes(item)?;
    let mut carried = inventory.to_vec();
    let parts: Vec<(ItemId, bool)> = recipe
        .parts
        .iter()
        .map(|part| (*part, take(&mut carried, *part)))
        .collect();
    let spent: u32 = parts
        .iter()
        .map(|&(part, owned)| match owned {
            true => recipes(part).map_or(0, |recipe| recipe.cost),
            false => paid(recipes, part, &mut carried, MAX_DEPTH),
        })
        .sum();
    Some(PurchaseStep {
        item,
        parts,
        left: recipe.cost.saturating_sub(spent),
    })
}
