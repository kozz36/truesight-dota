//! What to buy next in the event.
//!
//! The shop offers three random paths, and the purchase logs of winners follow no common order, so
//! there is no fixed sequence: the player finishes what is started, then what winners own most.

use super::{AppSession, ShopOffer};
use truesight_adapters::midway as data;
use truesight_core::domain::{HeroId, ItemId};
use truesight_core::math::{is_any_boots, is_item_owned_or_upgraded};
use truesight_core::midway::{MIDWAY_SHOP_PATHS, PurchaseStep, Recipe, purchase_step};
use truesight_core::ports::ItemMetaRepository;

/// Plain boots start every pair of boots, so they say nothing about which one.
const PLAIN_BOOTS: ItemId = ItemId(29);
/// Items shown at once: the next one and the ones after it.
const MAX_STEPS: usize = 4;

/// Level at which a recommended skill is finished: what every sampled winner reached.
fn max_level(slug: &str) -> u8 {
    if slug.starts_with("invoker_") { 8 } else { 4 }
}

fn is_boots(item: ItemId) -> bool {
    is_any_boots(item) || data::is_event_boots(item)
}

impl AppSession {
    fn event_recipe(&self, item: ItemId) -> Option<Recipe> {
        data::event_recipe(item).or_else(|| {
            let entry = self.item_repo.item_catalog(item)?;
            Some(Recipe {
                cost: entry.cost,
                parts: entry.components.clone(),
            })
        })
    }

    /// Items of `hero`, if they are the user's own and the game reports them.
    fn event_inventory(&self, hero: HeroId) -> Option<&[ItemId]> {
        (self.owned_items_owner == Some(hero)).then_some(self.owned_items.as_slice())
    }

    fn is_in_event_inventory(&self, item: ItemId, inventory: &[ItemId]) -> bool {
        // Items of the event are not in the catalog of the regular shop.
        let built_from = |owned: &ItemId| {
            let recipe = data::event_recipe(*owned);
            recipe.is_some_and(|recipe| {
                is_item_owned_or_upgraded(&*self.item_repo, item, &recipe.parts)
            })
        };
        is_item_owned_or_upgraded(&*self.item_repo, item, inventory)
            || inventory.iter().any(built_from)
    }

    /// Item paths of the open shop. The favorite is never one the user already has.
    pub fn midway_shop_offers(&self) -> Option<[ShopOffer; MIDWAY_SHOP_PATHS]> {
        let midway = self.midway.as_ref()?;
        let inventory = self.event_inventory(midway.player()?).unwrap_or(&[]);
        midway.shop_offers(|item| self.is_in_event_inventory(item, inventory))
    }

    /// The missing ones of `items` in the order to get them: started first, then as given, with the
    /// antiques at the end because the shop seldom offers them. One pair
    /// of boots is enough, unless it is a part of the other one.
    fn missing_in_order(&self, items: &[ItemId], inventory: &[ItemId]) -> Vec<PurchaseStep> {
        let mut has_boots = inventory.iter().any(|item| is_boots(*item));
        let recipes = |item| self.event_recipe(item);
        let telling: Vec<ItemId> = inventory
            .iter()
            .copied()
            .filter(|item| *item != PLAIN_BOOTS)
            .collect();
        // One cheap part fits many items, so it does not start any.
        let started = |step: &PurchaseStep| {
            let without = purchase_step(&recipes, step.item, &[]);
            let with = purchase_step(&recipes, step.item, &telling);
            with.zip(without)
                .is_some_and(|(with, without)| (without.left - with.left) * 3 >= without.left)
        };
        let mut steps: Vec<PurchaseStep> = items
            .iter()
            .filter(|item| !self.is_in_event_inventory(**item, inventory))
            .filter_map(|item| purchase_step(&recipes, *item, inventory))
            .collect();
        steps.sort_by_key(|step| (!started(step), data::is_antique(step.item)));
        steps.retain(|step| {
            let upgrades_boots = step
                .parts
                .iter()
                .any(|(part, owned)| *owned && *part != PLAIN_BOOTS && is_boots(*part));
            !is_boots(step.item) || upgrades_boots || !std::mem::replace(&mut has_boots, true)
        });
        steps
    }

    /// [`Self::missing_in_order`] with the favorite of the open shop first.
    fn purchase_order(&self, items: &[ItemId], inventory: &[ItemId]) -> Vec<PurchaseStep> {
        let mut steps = self.missing_in_order(items, inventory);
        let offers = self.midway_shop_offers();
        let best = offers.and_then(|offers| offers.into_iter().find(|offer| offer.best)?.item);
        let recipes = |item| self.event_recipe(item);
        if let Some(best) = best.and_then(|item| purchase_step(&recipes, item, inventory)) {
            steps.retain(|step| step.item != best.item);
            steps.insert(0, best);
        }
        steps
    }

    /// For each item of the build of `hero`: whether the user owns it, and the position of the one
    /// to get next. Without the inventory of that hero nothing is owned and nothing is next.
    pub fn midway_progress(&self, hero: HeroId, items: &[ItemId]) -> (Vec<bool>, Option<usize>) {
        let Some(inventory) = self.event_inventory(hero) else {
            return (vec![false; items.len()], None);
        };
        let owned = items
            .iter()
            .map(|item| self.is_in_event_inventory(*item, inventory))
            .collect();
        let next = self.purchase_order(items, inventory).into_iter().next();
        let next = next.and_then(|step| items.iter().position(|item| *item == step.item));
        (owned, next)
    }

    /// Next items for the user, the first one with what it still needs. The favorite of the open
    /// shop goes first. Empty until the game reports the user's items, and for a teammate's build.
    pub fn midway_purchases(&self) -> Vec<PurchaseStep> {
        let Some(midway) = &self.midway else {
            return Vec::new();
        };
        let hero = midway
            .player()
            .filter(|hero| midway.focused() == Some(*hero));
        let Some((build, inventory)) =
            hero.and_then(|hero| Some((data::build(hero)?, self.event_inventory(hero)?)))
        else {
            return Vec::new();
        };
        let items: Vec<ItemId> = build.items.iter().map(|(id, _)| ItemId(*id)).collect();
        let mut steps = self.purchase_order(&items, inventory);
        steps.truncate(MAX_STEPS);
        steps
    }

    /// Gold the user can spend now, if the game reports it.
    pub fn midway_gold(&self) -> Option<u32> {
        self.midway.as_ref()?.run.gold
    }

    /// Level of each recommended skill and the position of the one to level next. `None` for the
    /// build of a teammate and until the game reports the skills.
    pub fn midway_skill_levels(&self, skills: &[(u16, &str)]) -> Option<(Vec<u8>, Option<usize>)> {
        let midway = self.midway.as_ref()?;
        if midway.run.skills.is_empty() || midway.player() != midway.focused() {
            return None;
        }
        let level = |(id, _): &(u16, &str)| {
            let slug = data::skill_slug(*id)?;
            let mut known = midway.run.skills.iter();
            let level = known.find(|(name, _)| name == slug)?.1;
            Some((level, level < max_level(slug)))
        };
        let levels: Vec<(u8, bool)> = skills.iter().map(level).collect::<Option<_>>()?;
        let next = levels.iter().position(|(_, unfinished)| *unfinished);
        Some((levels.into_iter().map(|(level, _)| level).collect(), next))
    }
}
