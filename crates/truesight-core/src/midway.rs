//! Lineup estimates for Midway of Madness, Dota 2's four-player co-op event.
//!
//! There is no enemy team, so none of the 5v5 counter maths applies. A lineup is worth the average
//! win rate of the event plus what each hero and each pair of heroes adds to it.

mod shopping;

pub use shopping::{PurchaseStep, Recipe, purchase_step};

use crate::domain::HeroId;
use std::collections::HashMap;

/// Players in an event run.
pub const MIDWAY_TEAM_SIZE: usize = 4;
/// Item paths the shop between two phases offers at once.
pub const MIDWAY_SHOP_PATHS: usize = 3;

/// What the game reports about the user during a run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MidwayRun {
    pub gold: Option<u32>,
    /// Abilities by the name the game uses, with their level.
    pub skills: Vec<(String, u8)>,
}

/// One candidate for the next free place of a lineup.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MidwayPick {
    pub hero_id: HeroId,
    /// Estimated win rate of the current team with this hero, in `[0.0, 1.0]`.
    pub team_win_rate: f32,
}

/// Hero and pair win rates of the event.
#[derive(Debug, Clone, Default)]
pub struct MidwayModel {
    mean: f32,
    heroes: Vec<(HeroId, f32)>,
    pairs: HashMap<(HeroId, HeroId), f32>,
}

fn pair_key(a: HeroId, b: HeroId) -> (HeroId, HeroId) {
    if a.0 <= b.0 { (a, b) } else { (b, a) }
}

impl MidwayModel {
    /// `heroes` holds win rates in `[0.0, 1.0]`; `pairs` the win rate a pair adds on top of its two
    /// heroes, in either order.
    pub fn new(
        mean: f32,
        heroes: impl IntoIterator<Item = (HeroId, f32)>,
        pairs: impl IntoIterator<Item = (HeroId, HeroId, f32)>,
    ) -> Self {
        Self {
            mean,
            heroes: heroes.into_iter().collect(),
            pairs: pairs
                .into_iter()
                .map(|(a, b, extra)| (pair_key(a, b), extra))
                .collect(),
        }
    }

    /// Heroes that can be played in the event.
    pub fn heroes(&self) -> impl Iterator<Item = HeroId> + '_ {
        self.heroes.iter().map(|(id, _)| *id)
    }

    /// Whether `hero` can be played in the event.
    pub fn contains(&self, hero: HeroId) -> bool {
        self.heroes().any(|id| id == hero)
    }

    /// Estimated win rate of `team`, independent of its order. Heroes outside the event add nothing.
    pub fn estimate(&self, team: &[HeroId]) -> f32 {
        let own: f32 = team
            .iter()
            .filter_map(|hero| self.heroes.iter().find(|(id, _)| id == hero))
            .map(|(_, rate)| rate - self.mean)
            .sum();
        let together: f32 = team
            .iter()
            .enumerate()
            .flat_map(|(i, a)| team[i + 1..].iter().map(move |b| pair_key(*a, *b)))
            .filter_map(|key| self.pairs.get(&key))
            .sum();
        (self.mean + own + together).clamp(0.01, 0.99)
    }

    /// Every hero that can still join `team`, best first; empty once the team is full.
    pub fn recommend(&self, team: &[HeroId]) -> Vec<MidwayPick> {
        if team.len() >= MIDWAY_TEAM_SIZE {
            return Vec::new();
        }
        let mut lineup = team.to_vec();
        let mut picks: Vec<MidwayPick> = self
            .heroes()
            .filter(|hero| !team.contains(hero))
            .map(|hero_id| {
                lineup.truncate(team.len());
                lineup.push(hero_id);
                MidwayPick {
                    hero_id,
                    team_win_rate: self.estimate(&lineup),
                }
            })
            .collect();
        picks.sort_by(|a, b| {
            b.team_win_rate
                .total_cmp(&a.team_win_rate)
                .then_with(|| a.hero_id.0.cmp(&b.hero_id.0))
        });
        picks
    }
}

#[cfg(test)]
mod tests;
