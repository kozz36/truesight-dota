//! Midway of Madness event view: the four-player team, read from the screen or picked by hand, and
//! advice for the player's own shop. Independent of the 5v5 draft.

use super::AppSession;
use truesight_adapters::midway as data;
use truesight_core::domain::{HeroId, ItemId};
use truesight_core::midway::{
    MIDWAY_SHOP_PATHS, MIDWAY_TEAM_SIZE, MidwayModel, MidwayPick, MidwayRun,
};

/// An item path is only called the best when at least this share of winners (0-100) took it.
const MIN_BEST_SHARE: u8 = 5;

/// One item path of the open shop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShopOffer {
    /// `None` when the icon was not recognized.
    pub item: Option<ItemId>,
    /// Winners of the player's hero (0-100) that owned the item or something built from it.
    pub share: u8,
    /// The user has it, or something built from it.
    pub owned: bool,
    /// The clear favorite among the ones the user lacks.
    pub best: bool,
}

/// Team and statistics shown while the event view is on.
#[derive(Debug, Clone)]
pub struct MidwayState {
    model: MidwayModel,
    team: Vec<HeroId>,
    focus: Option<HeroId>,
    /// Hero of the user, as reported by the game.
    own: Option<HeroId>,
    /// Hero at the first place of the bar during the run, which is the user's.
    first: Option<HeroId>,
    /// Heroes the user added; a partial reading of the screen does not take them out.
    manual: Vec<HeroId>,
    /// Heroes the user took out; they stay out while the screen keeps showing the same team.
    dismissed: Vec<HeroId>,
    /// Last complete team read from the screen, sorted.
    seen: Option<[HeroId; MIDWAY_TEAM_SIZE]>,
    shop: Option<[Option<ItemId>; MIDWAY_SHOP_PATHS]>,
    /// Gold and skill levels of the user, once the game reports them.
    pub(super) run: MidwayRun,
}

impl MidwayState {
    fn new() -> Self {
        Self {
            model: data::model(),
            team: Vec::with_capacity(MIDWAY_TEAM_SIZE),
            focus: None,
            own: None,
            first: None,
            manual: Vec::new(),
            dismissed: Vec::new(),
            seen: None,
            shop: None,
            run: MidwayRun::default(),
        }
    }

    /// Picked heroes, never more than [`MIDWAY_TEAM_SIZE`].
    pub fn team(&self) -> &[HeroId] {
        &self.team
    }

    /// Hero whose build is shown.
    pub fn focused(&self) -> Option<HeroId> {
        self.focus
            .or(self.first)
            .filter(|hero| self.team.contains(hero))
            .or_else(|| self.team.last().copied())
    }

    /// Shows the build of a hero of the team.
    pub fn focus(&mut self, hero: HeroId) {
        if self.team.contains(&hero) {
            self.focus = Some(hero);
        }
    }

    fn join(&mut self, hero: HeroId) -> bool {
        let fits = self.team.len() < MIDWAY_TEAM_SIZE && !self.team.contains(&hero);
        let joins = fits && self.model.contains(hero);
        if joins {
            self.team.push(hero);
        }
        joins
    }

    /// Adds the hero the user chose when it is in the event and there is room. The build of a chosen
    /// hero stays shown.
    pub fn add(&mut self, hero: HeroId) {
        if self.join(hero) {
            self.manual.push(hero);
            self.dismissed.retain(|id| *id != hero);
        }
    }

    /// Takes out a hero for the user.
    pub fn remove(&mut self, hero: HeroId) {
        self.drop_heroes(|id| id != hero);
        self.manual.retain(|id| *id != hero);
        self.dismissed.push(hero);
    }

    fn drop_heroes(&mut self, keep: impl Fn(HeroId) -> bool) {
        self.team.retain(|id| keep(*id));
        self.focus = self.focus.filter(|hero| keep(*hero));
    }

    /// Adds the hero GSI reports for the user and shows its build.
    pub(super) fn join_local_hero(&mut self, hero: HeroId) {
        self.own = Some(hero).filter(|hero| self.model.contains(*hero));
        self.join(hero);
        self.focus(hero);
    }

    /// Follows the team bar. A new complete team replaces the shown one. An incomplete reading adds
    /// heroes and, during hero selection, also takes out the ones a player changed; a portrait that
    /// cannot be read in the middle of a run (a dead hero is grey) changes nothing.
    fn see_team(&mut self, heroes: [Option<HeroId>; MIDWAY_TEAM_SIZE], picking: bool) {
        let heroes = heroes.map(|hero| hero.filter(|hero| self.model.contains(*hero)));
        if !picking && heroes[0].is_some() {
            self.first = heroes[0];
        }
        if let [Some(a), Some(b), Some(c), Some(d)] = heroes {
            let mut team = [a, b, c, d];
            team.sort_unstable_by_key(|hero| hero.0);
            if self.seen != Some(team) {
                self.seen = Some(team);
                self.manual.clear();
                self.dismissed.retain(|hero| team.contains(hero));
                self.team.clear();
            }
        } else if picking {
            let (own, manual) = (self.own, self.manual.clone());
            self.drop_heroes(|hero| {
                heroes.contains(&Some(hero)) || own == Some(hero) || manual.contains(&hero)
            });
            self.seen = None;
        }
        // The same complete team again: what the user changed since then stays.
        let known = heroes.iter().all(Option::is_some) && !self.team.is_empty();
        for hero in heroes.into_iter().flatten() {
            if !known && !self.dismissed.contains(&hero) {
                self.join(hero);
            }
        }
        self.focus = self.focus.filter(|hero| self.team.contains(hero));
    }

    /// The hero the user plays, if known.
    pub fn player(&self) -> Option<HeroId> {
        self.own.or(self.first)
    }

    /// Item paths of the open shop with how many winners of the user's hero took each.
    pub(super) fn shop_offers(
        &self,
        owns: impl Fn(ItemId) -> bool,
    ) -> Option<[ShopOffer; MIDWAY_SHOP_PATHS]> {
        let (offers, hero) = (self.shop?, self.player()?);
        let share = |item| data::shop_share(hero, item).unwrap_or(0);
        let shares = offers.map(|item| item.map_or(0, share));
        let owned = offers.map(|item| item.is_some_and(&owns));
        let wanted = |at: usize| if owned[at] { 0 } else { shares[at] };
        let wanted: [u8; MIDWAY_SHOP_PATHS] = std::array::from_fn(wanted);
        let top = wanted.into_iter().max().unwrap_or(0);
        // With an unread icon or a tie there is no clear favorite.
        let clear = offers.iter().all(Option::is_some)
            && top >= MIN_BEST_SHARE
            && wanted.iter().filter(|share| **share == top).count() == 1;
        Some(std::array::from_fn(|at| ShopOffer {
            item: offers[at],
            share: shares[at],
            owned: owned[at],
            best: clear && wanted[at] == top,
        }))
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
        self.midway_opened_by_run = false;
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

    /// Opens the view when a run starts and closes it with the next other match, unless the user
    /// opened it. Only a change does it, so closing the view during a run lasts.
    pub(super) fn see_midway_run(&mut self, run: Option<MidwayRun>) {
        let playing = run.is_some();
        if playing != std::mem::replace(&mut self.midway_run_seen, playing) {
            if playing && self.midway.is_none() {
                self.set_midway_view(true);
                self.midway_opened_by_run = true;
                if self.auto_overlay_with_dota {
                    self.auto_overlay_dismissed = false;
                }
            } else if !playing && self.midway_opened_by_run {
                self.set_midway_view(false);
            }
        }
        if let (Some(midway), Some(run)) = (&mut self.midway, run) {
            midway.run.gold = run.gold;
            // Death and Sideshow minigames temporarily replace hero slots with `dark_carnival_*`
            // abilities; keep the last real hero skill levels instead of wiping them.
            let temporary = run
                .skills
                .iter()
                .any(|(name, _)| name.starts_with("dark_carnival_"));
            if midway.run.skills.is_empty() || (!run.skills.is_empty() && !temporary) {
                midway.run.skills = run.skills;
            }
        }
    }

    /// Empties the event team and reads the screen again. Only the user does this: a run loads
    /// several maps, and the game reports each one as a new match.
    pub fn clear_midway(&mut self) {
        if let Some(midway) = &mut self.midway {
            *midway = MidwayState {
                own: midway.own,
                ..MidwayState::new()
            };
            self.vision_reset_pending = true;
        }
    }

    pub(super) fn see_midway_team(
        &mut self,
        heroes: [Option<HeroId>; MIDWAY_TEAM_SIZE],
        picking: bool,
    ) {
        if let Some(midway) = &mut self.midway {
            midway.see_team(heroes, picking);
        }
    }

    pub(super) fn see_midway_shop(&mut self, offers: Option<[Option<ItemId>; MIDWAY_SHOP_PATHS]>) {
        if let Some(midway) = &mut self.midway {
            midway.shop = offers;
        }
    }
}
