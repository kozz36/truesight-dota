use crate::AppSession;
use crate::session::ShopOffer;
use truesight_adapters::sync::LocalCacheManager;
use truesight_core::domain::{HeroId, ItemId, Side};
use truesight_core::midway::{MidwayRun, PurchaseStep};
use truesight_core::ports::{DraftEvent, ItemMetaRepository};

const LEGION: HeroId = HeroId(104);
const MARCI: HeroId = HeroId(136);
const LARGO: HeroId = HeroId(155);
const ORACLE: HeroId = HeroId(111);
const AXE: HeroId = HeroId(2);
/// Not in the event.
const ANTI_MAGE: HeroId = HeroId(1);

pub(super) fn session() -> AppSession {
    let cache = std::env::temp_dir().join("truesight_midway_cache");
    AppSession::with_cache_and_config(LocalCacheManager::with_optional_account(cache, None), None)
        .expect("session")
}

fn event_session() -> AppSession {
    let mut session = session();
    session.set_midway_view(true);
    session
}

fn local_hero(slug: &str) -> DraftEvent {
    DraftEvent::LocalPlayerHeroDetected {
        hero_slug: slug.into(),
    }
}

#[test]
fn the_event_view_is_off_by_default_and_keeps_the_draft_when_toggled() {
    let mut session = session();
    assert!(session.midway.is_none());
    session.set_slot_manual(Side::Allies, 0, ANTI_MAGE);
    session.set_midway_view(true);
    assert!(session.midway.as_ref().unwrap().team().is_empty());
    session.set_midway_view(false);
    assert!(session.midway.is_none());
    assert_eq!(session.draft.allies[0].map(|p| p.hero_id), Some(ANTI_MAGE));
}

#[test]
fn a_team_holds_four_different_heroes_of_the_event() {
    let mut session = event_session();
    let midway = session.midway.as_mut().unwrap();
    for hero in [ANTI_MAGE, LEGION, LEGION, MARCI, LARGO, ORACLE, AXE] {
        midway.add(hero);
    }
    assert_eq!(midway.team(), [LEGION, MARCI, LARGO, ORACLE]);
    assert!(midway.recommendations().is_empty());
    midway.remove(MARCI);
    assert_eq!(midway.team(), [LEGION, LARGO, ORACLE]);
    assert_eq!(midway.recommendations().len(), 31 - 3);
}

#[test]
fn the_build_shown_follows_the_last_pick_until_one_is_chosen() {
    let mut session = event_session();
    let midway = session.midway.as_mut().unwrap();
    assert_eq!(midway.focused(), None);
    midway.add(LEGION);
    midway.add(MARCI);
    assert_eq!(midway.focused(), Some(MARCI));
    midway.focus(LEGION);
    midway.add(LARGO);
    assert_eq!(midway.focused(), Some(LEGION));
    midway.focus(AXE);
    assert_eq!(midway.focused(), Some(LEGION), "Axe is not in the team");
    midway.remove(LEGION);
    assert_eq!(midway.focused(), Some(LARGO));
}

#[test]
fn the_hero_reported_by_the_game_joins_the_team_and_shows_its_build() {
    let mut session = event_session();
    session.midway.as_mut().unwrap().add(MARCI);
    session.apply_event(local_hero("legion_commander"));
    let midway = session.midway.as_ref().unwrap();
    assert_eq!(midway.team(), [MARCI, LEGION]);
    assert_eq!(midway.focused(), Some(LEGION));

    // The view can also be opened once the game already reported the hero.
    let mut late = self::session();
    late.apply_event(local_hero("legion_commander"));
    late.set_midway_view(true);
    assert_eq!(late.midway.as_ref().unwrap().team(), [LEGION]);
}

/// A run goes through several maps, and the game reports each load as a new match.
#[test]
fn loading_the_next_map_keeps_the_event_team() {
    let mut session = event_session();
    session.midway.as_mut().unwrap().add(LEGION);
    for state in ["GAME_IN_PROGRESS", "WAIT_FOR_PLAYERS_TO_LOAD"] {
        session.apply_event(DraftEvent::GameRulesStateChanged {
            state_name: format!("DOTA_GAMERULES_STATE_{state}"),
            game_time_secs: 0,
        });
    }
    assert_eq!(session.midway.as_ref().unwrap().team(), [LEGION]);
}

#[test]
fn a_hero_the_user_removed_does_not_come_back_with_the_next_report() {
    let mut session = event_session();
    session.apply_event(local_hero("legion_commander"));
    session.midway.as_mut().unwrap().remove(LEGION);
    session.apply_event(local_hero("legion_commander"));
    assert!(session.midway.as_ref().unwrap().team().is_empty());
}

#[test]
fn the_event_view_replaces_the_item_build_of_a_running_match() {
    let mut session = session();
    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
        game_time_secs: 60,
    });
    assert!(session.is_post_draft_build_view());
    session.set_midway_view(true);
    assert!(!session.is_post_draft_build_view());
    session.set_midway_view(false);
    assert!(session.is_post_draft_build_view());
}

const FORCE_STAFF: ItemId = ItemId(102);
const ARCANE_BOOTS: ItemId = ItemId(180);
const SOUL_BOOSTER: ItemId = ItemId(129);

fn see(session: &mut AppSession, heroes: [Option<HeroId>; 4], picking: bool) {
    session.apply_event(DraftEvent::MidwayTeamSeen { heroes, picking });
}

fn event_team(session: &AppSession) -> &[HeroId] {
    session.midway.as_ref().unwrap().team()
}

#[test]
fn hero_selection_follows_the_screen_and_keeps_what_the_user_added() {
    let mut session = event_session();
    see(&mut session, [Some(MARCI), None, None, None], true);
    assert_eq!(event_team(&session), [MARCI]);
    session.midway.as_mut().unwrap().add(AXE);
    // The first player changes hero.
    see(&mut session, [Some(LARGO), None, None, None], true);
    assert_eq!(event_team(&session), [AXE, LARGO]);
    // All four are readable now, so the screen decides.
    let all = [Some(LARGO), Some(LEGION), Some(MARCI), Some(ORACLE)];
    see(&mut session, all, true);
    assert_eq!(event_team(&session), [LARGO, LEGION, MARCI, ORACLE]);
}

#[test]
fn a_run_reading_keeps_manual_changes_until_the_team_is_another() {
    let mut session = event_session();
    let all = [Some(LEGION), Some(LARGO), Some(MARCI), Some(ORACLE)];
    see(&mut session, all, false);
    let midway = session.midway.as_mut().unwrap();
    assert_eq!(
        midway.focused(),
        Some(LEGION),
        "the bar starts with the user"
    );
    midway.remove(ORACLE);
    midway.add(AXE);
    // A dead hero is grey for a while and then readable again.
    see(
        &mut session,
        [None, Some(LARGO), Some(MARCI), Some(ORACLE)],
        false,
    );
    see(&mut session, all, false);
    assert_eq!(event_team(&session), [LEGION, LARGO, MARCI, AXE]);

    let next_run = [Some(AXE), Some(LARGO), Some(MARCI), Some(ORACLE)];
    see(&mut session, next_run, false);
    assert_eq!(event_team(&session), [AXE, LARGO, MARCI]);
}

#[test]
fn a_new_hero_selection_drops_the_team_of_the_last_run() {
    let mut session = event_session();
    let all = [Some(LEGION), Some(LARGO), Some(MARCI), Some(ORACLE)];
    see(&mut session, all, false);
    see(&mut session, [None, Some(AXE), None, None], true);
    assert_eq!(event_team(&session), [AXE]);
}

#[test]
fn clearing_the_team_reads_the_screen_again() {
    let mut session = event_session();
    let all = [Some(LEGION), Some(LARGO), Some(MARCI), Some(ORACLE)];
    see(&mut session, all, false);
    session.clear_midway();
    assert!(event_team(&session).is_empty());
    assert!(session.vision_reset_pending);
    see(&mut session, all, false);
    assert_eq!(event_team(&session).len(), 4);
}

#[test]
fn the_screen_does_not_touch_the_draft_nor_a_closed_event_view() {
    let mut session = session();
    let all = [Some(LEGION), Some(LARGO), Some(MARCI), Some(ORACLE)];
    see(&mut session, all, false);
    session.apply_event(DraftEvent::MidwayShopSeen {
        offers: Some([Some(FORCE_STAFF); 3]),
    });
    assert!(session.midway.is_none());
    assert!(session.draft.allies.iter().all(Option::is_none));
}

#[test]
fn the_shop_names_the_path_most_winners_of_the_users_hero_took() {
    let mut session = event_session();
    let offers = [Some(FORCE_STAFF), Some(ARCANE_BOOTS), Some(SOUL_BOOSTER)];
    let open = |offers| DraftEvent::MidwayShopSeen { offers };
    session.apply_event(open(Some(offers)));
    let shown = |session: &AppSession| session.midway_shop_offers();
    assert_eq!(shown(&session), None, "the user's hero is unknown");

    session.apply_event(local_hero("largo"));
    // Looking at the build of a teammate does not change whose shop it is.
    session.midway.as_mut().unwrap().add(AXE);
    session.midway.as_mut().unwrap().focus(AXE);
    let share = |item| truesight_adapters::midway::shop_share(LARGO, item).unwrap();
    let expected = offers.map(|item| ShopOffer {
        item,
        share: share(item.unwrap()),
        owned: false,
        best: share(item.unwrap()) == offers.iter().map(|i| share(i.unwrap())).max().unwrap(),
    });
    assert_eq!(expected.iter().filter(|offer| offer.best).count(), 1);
    assert_eq!(shown(&session), Some(expected));

    // An unread icon could be the best one.
    session.apply_event(open(Some([None, offers[1], offers[2]])));
    let partial = shown(&session).unwrap();
    assert_eq!(partial[0].item, None);
    assert!(partial.iter().all(|offer| !offer.best));

    session.apply_event(open(None));
    assert_eq!(shown(&session), None);
}

#[test]
fn progress_marks_owned_items_and_the_next_one() {
    let ermacor = ItemId(12326);
    let build = [ARCANE_BOOTS, ermacor, FORCE_STAFF, SOUL_BOOSTER];
    let mut session = event_session();
    session.apply_event(local_hero("largo"));
    assert_eq!(
        session.midway_progress(LARGO, &build),
        (vec![false; 4], None)
    );

    let mut carry = |slugs: &[&str]| {
        session.apply_event(DraftEvent::InventoryUpdated {
            hero_slug: Some("largo".into()),
            item_slugs: slugs.iter().map(|slug| (*slug).to_owned()).collect(),
        });
        session.midway_progress(LARGO, &build)
    };
    // Plain boots are not a finished pair.
    assert_eq!(carry(&["boots"]), (vec![false; 4], Some(0)));
    assert_eq!(
        carry(&["treads_of_ermacor"]),
        (vec![false, true, false, false], Some(2))
    );
    let done = carry(&["power_treads", "force_staff", "soul_booster"]);
    // Treads of Ermacor are built from Power Treads.
    assert_eq!(done, (vec![false, false, true, true], Some(1)));
    assert_eq!(
        session.midway_progress(AXE, &build).1,
        None,
        "not the user's hero"
    );
}

fn run(gold: u32, skills: &[(&str, u8)]) -> DraftEvent {
    let skills = skills
        .iter()
        .map(|(name, level)| ((*name).to_owned(), *level));
    DraftEvent::MidwayRunSeen {
        run: Some(MidwayRun {
            gold: Some(gold),
            skills: skills.collect(),
        }),
    }
}

const OTHER_MATCH: DraftEvent = DraftEvent::MidwayRunSeen { run: None };

fn carry(session: &mut AppSession, slugs: &[&str]) {
    session.apply_event(DraftEvent::InventoryUpdated {
        hero_slug: Some("largo".into()),
        item_slugs: slugs.iter().map(|slug| (*slug).to_owned()).collect(),
    });
}

#[test]
fn a_run_opens_the_event_view_and_the_next_normal_match_closes_it() {
    let mut session = session();
    session.apply_event(OTHER_MATCH);
    assert!(session.midway.is_none());
    session.apply_event(run(300, &[]));
    assert!(session.midway.is_some());
    assert_eq!(session.midway_gold(), Some(300));
    session.apply_event(OTHER_MATCH);
    assert!(session.midway.is_none());
}

#[test]
fn the_choice_of_the_user_wins_over_the_detected_run() {
    // Closed during a run: it stays closed until another run.
    let mut session = session();
    session.apply_event(run(0, &[]));
    session.set_midway_view(false);
    session.apply_event(run(10, &[]));
    assert!(session.midway.is_none());
    session.apply_event(OTHER_MATCH);
    session.apply_event(run(0, &[]));
    assert!(session.midway.is_some());

    // Opened by hand: a normal match does not close it.
    let mut session = event_session();
    session.apply_event(run(0, &[]));
    session.apply_event(OTHER_MATCH);
    assert!(session.midway.is_some());
}

#[test]
fn purchases_start_with_what_is_started_and_say_what_is_missing() {
    let mut session = event_session();
    session.apply_event(local_hero("largo"));
    assert!(session.midway_purchases().is_empty(), "items unknown");
    carry(&mut session, &[]);
    let build = truesight_adapters::midway::build(LARGO).unwrap();
    let steps = session.midway_purchases();
    assert_eq!(steps.len(), 4);
    assert_eq!(steps[0].item, ItemId(build.items[0].0), "most owned first");
    assert!(steps.iter().all(|step| step.left > 0));

    // One part fits many items and changes nothing; half of the scepter does.
    let scepter = ItemId(108);
    let order = |steps: &[PurchaseStep]| steps.iter().map(|s| s.item).collect::<Vec<_>>();
    carry(&mut session, &["staff_of_wizardry"]);
    assert_eq!(order(&session.midway_purchases()), order(&steps));
    carry(&mut session, &["staff_of_wizardry", "point_booster"]);
    let step = session.midway_purchases().remove(0);
    let price = |item| session.item_repo.item_catalog(item).unwrap().cost;
    let owned = step.parts.iter().filter(|(_, owned)| *owned);
    let owned: Vec<ItemId> = owned.map(|(part, _)| *part).collect();
    assert_eq!((step.item, owned.len()), (scepter, 2));
    let paid: u32 = owned.iter().map(|part| price(*part)).sum();
    assert_eq!(step.left, price(scepter) - paid);

    // Arcane Boots are part of Guardian Greaves; other boots make them pointless.
    let greaves = ItemId(231);
    let mut wants_greaves = |boots: &str| {
        carry(&mut session, &[boots]);
        order(&session.midway_purchases()).contains(&greaves)
    };
    assert!(wants_greaves("arcane_boots"));
    assert!(!wants_greaves("power_treads"));

    // Another hero's build is not the user's shopping list.
    session.midway.as_mut().unwrap().add(AXE);
    session.midway.as_mut().unwrap().focus(AXE);
    assert!(session.midway_purchases().is_empty());
}

#[test]
fn the_favorite_of_the_open_shop_is_next_unless_it_is_owned() {
    let mut session = event_session();
    session.apply_event(local_hero("largo"));
    carry(&mut session, &[]);
    let offers = [Some(FORCE_STAFF), Some(ARCANE_BOOTS), Some(SOUL_BOOSTER)];
    session.apply_event(DraftEvent::MidwayShopSeen {
        offers: Some(offers),
    });
    let favorite = |session: &AppSession| {
        let offers = session.midway_shop_offers().unwrap();
        offers.into_iter().find(|offer| offer.best)
    };
    let best = favorite(&session).unwrap().item.unwrap();
    assert_eq!(session.midway_purchases()[0].item, best);

    let slug = session.item_repo.item_catalog(best).unwrap().slug.clone();
    carry(&mut session, &[&slug]);
    assert_ne!(favorite(&session).and_then(|offer| offer.item), Some(best));
    let shown = session.midway_shop_offers().unwrap();
    assert!(shown.iter().any(|o| o.item == Some(best) && o.owned));
    assert!(session.midway_purchases().iter().all(|s| s.item != best));
}

#[test]
fn skills_show_the_levels_of_the_user_and_the_one_to_level() {
    let mut session = event_session();
    session.apply_event(local_hero("largo"));
    let skills = truesight_adapters::midway::build(LARGO).unwrap().skills;
    assert_eq!(session.midway_skill_levels(skills), None);
    let slugs = [
        "largo_frogstomp",
        "largo_croak_of_genius",
        "largo_dc_catchy_lick",
    ];
    let mut with = |levels: [u8; 3]| {
        let known: Vec<_> = slugs.into_iter().zip(levels).collect();
        session.apply_event(run(0, &known));
        session.midway_skill_levels(skills)
    };
    assert_eq!(with([4, 1, 0]), Some((vec![4, 1, 0], Some(1))));
    assert_eq!(with([4, 4, 4]), Some((vec![4, 4, 4], None)));
}

#[test]
fn an_antique_waits_until_it_is_started() {
    // Most winners with Void Spirit own an antique, but the shop seldom offers it.
    let void_spirit = HeroId(126);
    let mut session = event_session();
    session.apply_event(local_hero("void_spirit"));
    let items = truesight_adapters::midway::build(void_spirit)
        .unwrap()
        .items;
    let antique = ItemId(items[0].0);
    assert!(truesight_adapters::midway::is_antique(antique));
    let recipe = truesight_adapters::midway::event_recipe(antique).unwrap();
    let mut order = |owned: Vec<ItemId>| -> Vec<ItemId> {
        session.owned_items_owner = Some(void_spirit);
        session.owned_items = owned;
        let steps = session.midway_purchases();
        steps.into_iter().map(|step| step.item).collect()
    };
    assert_eq!(order(Vec::new())[0], ItemId(items[1].0));
    assert_eq!(order(recipe.parts)[0], antique);
}

#[test]
fn recipes_start_with_what_is_started_and_leave_out_what_is_owned() {
    let lina = HeroId(25);
    let mut session = event_session();
    session.apply_event(local_hero("lina"));
    let mut recipes = |slugs: &[&str]| {
        session.apply_event(DraftEvent::InventoryUpdated {
            hero_slug: Some("lina".into()),
            item_slugs: slugs.iter().map(|slug| (*slug).to_owned()).collect(),
        });
        session.midway_recipes()
    };
    let items = |found: &[crate::session::AntiqueRecipe]| -> Vec<u16> {
        found.iter().map(|recipe| recipe.step.item.0).collect()
    };
    let known = truesight_adapters::midway::antiques(lina);
    let common: Vec<u16> = known.iter().take(3).map(|(item, _)| *item).collect();
    let none = recipes(&[]);
    assert_eq!(items(&none), common, "most common first");
    assert_eq!(none[0].share, known[0].1);
    assert!(none[0].step.parts.iter().all(|(_, owned)| !owned));

    // Crystalys is a good part of Khanda, which almost no winner of Lina built.
    let khanda = 12724;
    assert!(
        known
            .iter()
            .any(|(item, share)| *item == khanda && *share < 5)
    );
    assert_eq!(items(&recipes(&["lesser_crit"])), common);
    // Plain boots start every pair, so they say nothing.
    assert_eq!(items(&recipes(&["boots"])), common);
    assert!(!items(&recipes(&["treads_of_ermacor"])).contains(&12326));
}

#[test]
fn entering_a_run_reopens_a_dismissed_auto_overlay() {
    let mut session = session();
    session.set_auto_overlay_with_dota(true);
    session.set_dota_process_running(true);
    assert!(session.is_overlay_visible());

    session.dismiss_overlay();
    assert!(!session.is_overlay_visible());

    session.apply_event(run(300, &[]));
    assert!(session.midway.is_some());
    assert!(session.is_overlay_visible());

    let mut manual_only = self::session();
    manual_only.set_auto_overlay_with_dota(false);
    manual_only.set_dota_process_running(true);
    assert!(!manual_only.is_overlay_visible());
    manual_only.apply_event(run(300, &[]));
    assert!(manual_only.midway.is_some());
    assert!(!manual_only.is_overlay_visible());
}

#[test]
fn recipes_view_controls_count_relevance_and_all() {
    let lina = HeroId(25);
    let mut session = event_session();
    session.apply_event(local_hero("lina"));
    let total = truesight_adapters::midway::antiques(lina).len();
    assert!(total > 6);

    assert_eq!(session.midway_recipes().len(), 3);

    session
        .midway_layout
        .turn(crate::session::MidwaySection::Recipes);
    assert_eq!(session.midway_recipes().len(), 6);

    session
        .midway_layout
        .turn(crate::session::MidwaySection::Recipes);
    let relevant = session.midway_recipes();
    assert!(relevant.len() >= 3 && relevant.len() < total);
    assert!(relevant.iter().all(|r| r.share >= 10) || relevant.len() == 3);

    session
        .midway_layout
        .turn(crate::session::MidwaySection::Recipes);
    assert_eq!(session.midway_recipes().len(), total);
}

#[test]
fn temporary_event_abilities_preserve_hero_skill_levels() {
    let lina = HeroId(25);
    let mut session = event_session();
    session.apply_event(local_hero("lina"));
    let build = truesight_adapters::midway::build(lina).unwrap();
    let initial_skills: Vec<(&str, u8)> = build
        .skills
        .iter()
        .enumerate()
        .filter_map(|(idx, (id, _))| {
            let slug = truesight_adapters::midway::skill_slug(*id)?;
            Some((slug, u8::from(idx == 0) * 2))
        })
        .collect();

    session.apply_event(run(500, &initial_skills));
    let initial = session.midway_skill_levels(build.skills);
    assert_eq!(initial.as_ref().map(|(lvls, _)| lvls[0]), Some(2));

    session.apply_event(run(600, &[("dark_carnival_respawn", 1)]));
    assert_eq!(session.midway_skill_levels(build.skills), initial);

    session.apply_event(run(700, &[("dark_carnival_rolling_globe_mad_dash", 1)]));
    assert_eq!(session.midway_skill_levels(build.skills), initial);
    assert_eq!(session.midway_gold(), Some(700));
}

#[test]
fn idle_overlay_collapses_in_menu_and_expands_on_match_or_event() {
    let mut session = self::session();
    assert!(!session.is_overlay_idle(), "offline preview stays open");

    session.set_dota_process_running(true);
    assert!(session.is_overlay_idle(), "Dota 2 menu starts collapsed");

    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_HERO_SELECTION".into(),
        game_time_secs: -40,
    });
    assert!(!session.is_overlay_idle());

    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_POST_GAME".into(),
        game_time_secs: 2400,
    });
    assert!(session.is_overlay_idle());

    session.apply_event(run(300, &[]));
    assert!(session.midway.is_some());
    assert!(!session.is_overlay_idle());

    session.apply_event(OTHER_MATCH);
    assert!(session.midway.is_none());
    assert!(session.is_overlay_idle());

    session.set_dota_process_running(false);
    assert!(!session.is_overlay_idle());
}

#[test]
fn a_started_recipe_that_almost_nobody_uses_does_not_go_first() {
    let kunkka = HeroId(23);
    let mut session = event_session();
    session.apply_event(local_hero("kunkka"));
    session.apply_event(DraftEvent::InventoryUpdated {
        hero_slug: Some("kunkka".into()),
        item_slugs: [
            "ogre_axe",
            "staff_of_wizardry",
            "lesser_crit",
            "arcane_boots",
        ]
        .map(Into::into)
        .into(),
    });
    let recipes = session.midway_recipes();
    let shares: Vec<u8> = recipes.iter().map(|recipe| recipe.share).collect();
    assert_eq!(shares, [6, 24, 18], "started at 5% or more, then by share");
    let best = truesight_adapters::midway::antiques(kunkka)[0];
    assert_eq!(recipes[1].step.item.0, best.0);
}

#[test]
fn a_purchase_knows_how_many_winners_had_the_item() {
    let mut session = event_session();
    session.apply_event(local_hero("kunkka"));
    assert_eq!(session.midway_item_share(ItemId(108)), Some(53));
    // Rare items come from the table of the shop.
    assert_eq!(session.midway_item_share(ItemId(116)), Some(3));
}

#[test]
fn a_started_recipe_that_some_winners_use_goes_first_with_its_part_checked() {
    let (hoodwink, khanda) = (HeroId(123), 12724);
    let known = truesight_adapters::midway::antiques(hoodwink);
    assert!(known.iter().take(3).all(|(item, _)| *item != khanda));
    let mut session = event_session();
    session.apply_event(local_hero("hoodwink"));
    session.apply_event(DraftEvent::InventoryUpdated {
        hero_slug: Some("hoodwink".into()),
        item_slugs: vec!["lesser_crit".into()],
    });
    let first = &session.midway_recipes()[0];
    assert_eq!(first.step.item.0, khanda);
    let owned = first.step.parts.iter().filter(|(_, owned)| *owned);
    assert_eq!(owned.count(), 1);
}
