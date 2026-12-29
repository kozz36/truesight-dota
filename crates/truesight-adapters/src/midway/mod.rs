//! Embedded Midway of Madness statistics: lineup model, builds of winning players and event icons.
//!
//! The tables come from `xtask/midway/build_midway.py` and only hold public aggregates.

mod data;
#[cfg(test)]
mod tests;

use crate::item_repo::{DecodedItemAtlas, parse_item_atlas_from_slice};
use std::collections::HashMap;
use truesight_core::domain::{HeroId, ItemId};
use truesight_core::midway::{MidwayModel, Recipe};

/// `(hero id, sampled winners, [(item id, % of winners)], [(skill id, name)], % with that skill order)`.
type RawBuild = (
    u16,
    u16,
    &'static [(u16, u8)],
    &'static [(u16, &'static str)],
    u8,
);

const ITEM_ATLAS_BYTES: &[u8] = include_bytes!("../../assets/midway_item_atlas.bin");
const SKILL_ATLAS_BYTES: &[u8] = include_bytes!("../../assets/midway_skill_atlas.bin");

/// What winning players of one hero ended the event with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MidwayBuild {
    /// Winning players the shares are based on.
    pub winners: u16,
    /// Final items with the share of winners (0-100) that owned them, most common first.
    pub items: &'static [(u16, u8)],
    /// Basic abilities, as `(ability id, name)`, in the order winners most often finish them.
    pub skills: &'static [(u16, &'static str)],
    /// Share of winners (0-100) that followed exactly that order.
    pub skills_share: u8,
}

fn win_rate((runs, won): (u32, u32)) -> f32 {
    won as f32 / runs as f32
}

/// Lineup model of the embedded event statistics.
pub fn model() -> MidwayModel {
    MidwayModel::new(
        win_rate(data::TOTAL),
        data::HEROES
            .iter()
            .map(|&(hero, runs, won)| (HeroId(hero), win_rate((runs, won)))),
        data::PAIRS
            .iter()
            .map(|&(a, b, bp)| (HeroId(a), HeroId(b), f32::from(bp) / 10_000.0)),
    )
}

/// Build of `hero`, or `None` when the hero is not in the event.
pub fn build(hero: HeroId) -> Option<MidwayBuild> {
    data::BUILDS.iter().find(|row| row.0 == hero.0).map(
        |&(_, winners, items, skills, skills_share)| MidwayBuild {
            winners,
            items,
            skills,
            skills_share,
        },
    )
}

/// Share of winners of `hero` (0-100) that owned `item` or something built from it; `None` when the
/// hero is not in the event.
pub fn shop_share(hero: HeroId, item: ItemId) -> Option<u8> {
    let (_, shares) = data::SHOP.iter().find(|row| row.0 == hero.0)?;
    let found = shares.binary_search_by_key(&item.0, |(id, _)| *id);
    Some(found.map_or(0, |at| shares[at].1))
}

/// Name of an item that is missing from the regular shop catalog.
pub fn event_item_name(item: ItemId) -> Option<&'static str> {
    data::EVENT_ITEMS
        .iter()
        .find(|(id, ..)| *id == item.0)
        .map(|(_, _, name)| *name)
}

/// Event item with the name the game reports, without its `item_` prefix.
pub fn event_item_by_slug(slug: &str) -> Option<ItemId> {
    let slug = slug.strip_prefix("item_").unwrap_or(slug);
    data::EVENT_ITEMS
        .iter()
        .find(|(_, known, _)| *known == slug)
        .map(|(id, ..)| ItemId(*id))
}

/// Price and parts of an item that the event adds or changes.
pub fn event_recipe(item: ItemId) -> Option<Recipe> {
    let at = data::RECIPES.binary_search_by_key(&item.0, |(id, ..)| *id);
    let (_, cost, parts) = data::RECIPES[at.ok()?];
    Some(Recipe {
        cost,
        parts: parts.iter().map(|id| ItemId(*id)).collect(),
    })
}

/// Whether the shop of the event seldom offers `item`.
pub fn is_antique(item: ItemId) -> bool {
    data::ANTIQUES.binary_search(&item.0).is_ok()
}

/// Antiques `hero` can build, with the share of winners (0-100) that ended with each, most common
/// first. Empty when the hero is not in the event.
pub fn antiques(hero: HeroId) -> &'static [(u16, u8)] {
    let row = data::SECRETS.iter().find(|row| row.0 == hero.0);
    row.map_or(&[], |(_, items)| items)
}

/// Name the game reports for a recommended skill.
pub fn skill_slug(skill: u16) -> Option<&'static str> {
    let at = data::SKILLS.binary_search_by_key(&skill, |(id, _)| *id);
    at.ok().map(|at| data::SKILLS[at].1)
}

/// Whether `item` is a pair of boots that only exists in the event.
pub fn is_event_boots(item: ItemId) -> bool {
    // Mistwoods Striders, Crusader's Sabatons, Demolitionist's Boots, Treads of Ermacor, Force,
    // Tranquil and Boots of Bearing.
    matches!(
        item.0,
        12248 | 12262 | 12285 | 12326 | 12709 | 12852 | 12854
    )
}

/// Icons of the abilities in [`MidwayBuild::skills`].
#[derive(Debug, Clone)]
pub struct SkillAtlas {
    /// Width and height of every icon in pixels.
    pub size: [usize; 2],
    /// RGB pixels by ability id.
    pub icons: HashMap<u16, Vec<u8>>,
}

/// Decodes the embedded ability icons.
pub fn parse_skill_atlas() -> Option<SkillAtlas> {
    let atlas = parse_item_atlas_from_slice(SKILL_ATLAS_BYTES)?;
    Some(SkillAtlas {
        size: [atlas.item_width, atlas.item_height],
        icons: atlas.items.into_iter().map(|(id, px)| (id.0, px)).collect(),
    })
}

/// Icons of the items returned by [`event_item_name`].
pub fn parse_event_item_atlas() -> Option<DecodedItemAtlas> {
    parse_item_atlas_from_slice(ITEM_ATLAS_BYTES)
}
