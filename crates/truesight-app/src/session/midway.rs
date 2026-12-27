//! Midway of Madness event view: the four-player team the user builds, independent of the 5v5 draft.

use super::AppSession;
use truesight_core::domain::HeroId;
use truesight_core::midway::{MIDWAY_TEAM_SIZE, MidwayModel, MidwayPick};

/// Team and statistics shown while the event view is on.
#[derive(Debug, Clone)]
pub struct MidwayState {
    model: MidwayModel,
    team: Vec<HeroId>,
    focus: Option<HeroId>,
}

impl MidwayState {
    fn new() -> Self {
        Self {
            model: truesight_adapters::midway::model(),
            team: Vec::with_capacity(MIDWAY_TEAM_SIZE),
            focus: None,
        }
    }

    /// Picked heroes, never more than [`MIDWAY_TEAM_SIZE`].
    pub fn team(&self) -> &[HeroId] {
        &self.team
    }

    /// Hero whose build is shown.
    pub fn focused(&self) -> Option<HeroId> {
        self.focus.or_else(|| self.team.last().copied())
    }

    /// Shows the build of a hero of the team.
    pub fn focus(&mut self, hero: HeroId) {
        if self.team.contains(&hero) {
            self.focus = Some(hero);
        }
    }

    /// Adds `hero` when it is in the event and there is room. The build of a chosen hero stays shown.
    pub fn add(&mut self, hero: HeroId) {
        let fits = self.team.len() < MIDWAY_TEAM_SIZE && !self.team.contains(&hero);
        if fits && self.model.contains(hero) {
            self.team.push(hero);
        }
    }

    pub fn remove(&mut self, hero: HeroId) {
        self.team.retain(|id| *id != hero);
        if self.focus == Some(hero) {
            self.focus = None;
        }
    }

    /// Empties the team. Only the user does this: a run loads several maps, and the game reports each
    /// one as a new match.
    pub fn clear(&mut self) {
        self.team.clear();
        self.focus = None;
    }

    /// Adds the hero GSI reports for the user and shows its build.
    pub(super) fn join_local_hero(&mut self, hero: HeroId) {
        self.add(hero);
        self.focus(hero);
    }

    /// Estimated win rate of the current team, in `[0.0, 1.0]`.
    pub fn win_rate(&self) -> f32 {
        self.model.estimate(&self.team)
    }

    /// Average win rate of the event.
    pub fn average(&self) -> f32 {
        self.model.estimate(&[])
    }

    /// Best heroes for the next free place; empty once the team is full.
    pub fn recommendations(&self) -> Vec<MidwayPick> {
        self.model.recommend(&self.team)
    }
}

impl AppSession {
    /// Turns the event view on or off. It starts with the hero GSI already reported, if any, and
    /// leaves the 5v5 draft untouched.
    pub fn set_midway_view(&mut self, on: bool) {
        if on == self.midway.is_some() {
            return;
        }
        self.midway = on.then(|| {
            let mut state = MidwayState::new();
            if let Some(hero) = self
                .local_player_hero
                .filter(|_| self.local_player_hero_from_gsi)
            {
                state.join_local_hero(hero);
            }
            state
        });
    }
}
