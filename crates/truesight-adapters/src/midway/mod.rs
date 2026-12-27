//! Embedded Midway of Madness statistics: lineup model, builds of winning players and event icons.
//!
//! The tables come from `xtask/midway/build_midway.py` and only hold public aggregates.

mod data;
#[cfg(test)]
mod tests;

use crate::item_repo::{DecodedItemAtlas, parse_item_atlas_from_slice};
use std::collections::HashMap;
use truesight_core::domain::{HeroId, ItemId};
use truesight_core::midway::MidwayModel;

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

/// Name of an item that is missing from the regular shop catalog.
pub fn event_item_name(item: ItemId) -> Option<&'static str> {
    data::EVENT_ITEMS
        .iter()
        .find(|(id, _)| *id == item.0)
        .map(|(_, name)| *name)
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
