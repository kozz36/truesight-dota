//! Picks, roles and faction changes.

use crate::{AppSession, execute_command};

#[test]
fn pick_detected_assigns_roles_by_affinity_preserves_user_locks_and_tracks_local_hero() {
    use truesight_core::domain::{Faction, HeroId, Role, Side};
    use truesight_core::ports::DraftEvent;

    let mut session = AppSession::new().unwrap();
    session.set_account_id(Some(111_222_333), true);

    // Live GSI local player Night Stalker (60) auto-places into Pos 3 Offlane and sets target_role
    session.apply_event(DraftEvent::LocalPlayerHeroDetected {
        hero_slug: "npc_dota_hero_night_stalker".into(),
    });
    assert_eq!(session.local_player_hero, Some(HeroId(60)));
    assert_eq!(session.draft.allies[2].unwrap().hero_id, HeroId(60));
    assert_eq!(session.draft.allies[2].unwrap().role, Some(Role::Offlane));
    assert_eq!(session.draft.target_role, Role::Offlane);

    // Feeding Allied replay top-bar lobby order assigns optimal P1..P5 roles rather than lobby slot indices
    for (slot, hid) in [(0, 67_u16), (1, 60), (2, 27), (3, 64), (4, 128)] {
        session.apply_event(DraftEvent::PickDetected {
            side: Side::Allies,
            slot,
            hero_id: HeroId(hid),
            role: Role::ALL.get(slot).copied(),
        });
    }
    assert_eq!(session.draft.allies[0].unwrap().hero_id, HeroId(67)); // Spectre -> P1 Carry
    assert_eq!(session.draft.allies[1].unwrap().hero_id, HeroId(128)); // Snapfire -> P2 Mid
    assert_eq!(session.draft.allies[2].unwrap().hero_id, HeroId(60)); // Night Stalker -> P3 Offlane
    assert_eq!(session.draft.allies[3].unwrap().hero_id, HeroId(27)); // Shadow Shaman -> P4
    assert_eq!(session.draft.allies[4].unwrap().hero_id, HeroId(64)); // Jakiro -> P5
    assert_eq!(session.draft.target_role, Role::Offlane);

    // Enemy top-bar picks: Slark=93, Viper=47, Tusk=100, Beastmaster=38, Clinkz=56
    for (slot, hid) in [(0, 93_u16), (1, 47), (2, 100), (3, 38), (4, 56)] {
        session.apply_event(DraftEvent::PickDetected {
            side: Side::Enemies,
            slot,
            hero_id: HeroId(hid),
            role: Role::ALL.get(slot).copied(),
        });
    }
    assert_eq!(session.draft.enemies[0].unwrap().hero_id, HeroId(93));
    let viper_slot = session
        .draft
        .enemies
        .iter()
        .position(|p| p.map(|d| d.hero_id) == Some(HeroId(47)))
        .expect("Viper placed on Enemies");
    assert!(viper_slot == 1 || viper_slot == 2);

    // User manually swaps Viper to P5 (slot 4) and Beastmaster to P3 (slot 2)
    session.swap_slots(Side::Enemies, viper_slot, 4);
    let bm_slot = session
        .draft
        .enemies
        .iter()
        .position(|p| p.map(|d| d.hero_id) == Some(HeroId(38)))
        .expect("Beastmaster placed on Enemies");
    if bm_slot != 2 {
        session.swap_slots(Side::Enemies, bm_slot, 2);
    }
    assert!(session.enemy_locked_slots[4]);
    assert!(session.enemy_locked_slots[2]);
    assert_eq!(session.draft.enemies[4].unwrap().hero_id, HeroId(47));
    assert_eq!(
        session.draft.enemies[4].unwrap().role,
        Some(Role::HardSupport)
    );
    assert_eq!(session.draft.enemies[2].unwrap().hero_id, HeroId(38));
    assert_eq!(session.draft.enemies[2].unwrap().role, Some(Role::Offlane));

    // Subsequent vision PickDetected frames must respect locked slots
    session.apply_event(DraftEvent::PickDetected {
        side: Side::Enemies,
        slot: 1,
        hero_id: HeroId(47),
        role: Some(Role::Mid),
    });
    assert_eq!(session.draft.enemies[4].unwrap().hero_id, HeroId(47));
    assert_eq!(session.draft.enemies[2].unwrap().hero_id, HeroId(38));

    // Clearing Spectre (67) removes it and suppresses re-adding from subsequent vision polls until reset
    session.clear_slot_manual(Side::Allies, 0);
    assert!(session.draft.allies[0].is_none());
    session.apply_event(DraftEvent::PickDetected {
        side: Side::Allies,
        slot: 0,
        hero_id: HeroId(67),
        role: Some(Role::Carry),
    });
    assert!(session.draft.allies[0].is_none());

    // Replay PlayerHeroMapped matches linked Steam32 ID to faction, local hero, and role
    session.apply_event(DraftEvent::PlayerHeroMapped {
        steam32: 111_222_333,
        faction: Faction::Dire,
        hero_slug: "npc_dota_hero_night_stalker".into(),
    });
    assert_eq!(session.draft.ally_faction, Faction::Dire);
    assert_eq!(session.local_player_hero, Some(HeroId(60)));
    assert_eq!(session.draft.target_role, Role::Offlane);
}

#[test]
fn faction_change_atomically_swaps_teams_and_enemy_scout_uses_neutral_comfort() {
    use truesight_core::domain::{Faction, HeroId, Role, Side};
    use truesight_core::math::evaluate_draft_5v5;
    use truesight_core::ports::DraftEvent;

    let mut session = AppSession::new().unwrap();
    let rad_picks = ["antimage", "puck", "magnus", "rubick", "crystal_maiden"];
    let dire_picks = ["medusa", "storm_spirit", "axe", "tusk", "lion"];
    for (slot, name) in rad_picks.iter().enumerate() {
        assert!(execute_command(&mut session, &format!("ally {} {name}", slot + 1)).unwrap());
    }
    for (slot, name) in dire_picks.iter().enumerate() {
        let hid = session.find_hero(name).unwrap();
        session.apply_event(DraftEvent::PickDetected {
            side: Side::Enemies,
            slot,
            hero_id: hid,
            role: Role::ALL.get(slot).copied(),
        });
    }
    let expected_rad: Vec<HeroId> = session
        .draft
        .allies
        .iter()
        .flatten()
        .map(|p| p.hero_id)
        .collect();
    let expected_dire: Vec<HeroId> = session
        .draft
        .enemies
        .iter()
        .flatten()
        .map(|p| p.hero_id)
        .collect();
    assert_eq!(session.draft.ally_faction, Faction::Radiant);
    assert_eq!(expected_rad.len(), 5);
    assert_eq!(expected_dire.len(), 5);
    assert!(session.ally_locked_slots.iter().all(|&l| l));
    assert!(!session.enemy_locked_slots[0]);
    session.set_slot_manual(Side::Enemies, 0, expected_dire[0]);
    assert!(session.enemy_locked_slots[0]);

    // Switching faction to Dire via GSI event swaps 5v5 teams and locks atomically without dropping heroes
    session.apply_event(DraftEvent::FactionDetected {
        faction: Faction::Dire,
    });
    assert_eq!(session.draft.ally_faction, Faction::Dire);
    let allies_after: Vec<HeroId> = session
        .draft
        .allies
        .iter()
        .flatten()
        .map(|p| p.hero_id)
        .collect();
    let enemies_after: Vec<HeroId> = session
        .draft
        .enemies
        .iter()
        .flatten()
        .map(|p| p.hero_id)
        .collect();
    assert_eq!(allies_after, expected_dire);
    assert_eq!(enemies_after, expected_rad);
    assert!(session.ally_locked_slots[0]);
    assert!(session.enemy_locked_slots.iter().all(|&l| l));

    // Switching back via CLI command restores Radiant on Allies
    assert!(execute_command(&mut session, "faction radiant").unwrap());
    assert_eq!(session.draft.ally_faction, Faction::Radiant);
    assert_eq!(
        session
            .draft
            .allies
            .iter()
            .flatten()
            .map(|p| p.hero_id)
            .collect::<Vec<_>>(),
        expected_rad
    );

    // Clear Enemy Pos 1 so we can scout enemy options; confirm repeated BanDetected is idempotent
    session.clear_slot_manual(Side::Enemies, 0);
    let ban_target = session.find_hero("invoker").unwrap();
    session.apply_event(DraftEvent::BanDetected {
        hero_id: ban_target,
    });
    session.apply_event(DraftEvent::BanDetected {
        hero_id: ban_target,
    });
    assert!(session.draft.bans.contains(&Some(ban_target)));

    let scout_recs = session.recommend_enemy_heroes(Role::Carry, 5);
    assert_eq!(scout_recs.len(), 5);
    assert!(scout_recs.iter().all(|r| r.hero_id != ban_target));
    assert!(scout_recs.iter().all(|r| r.comfort_delta == 0.0));

    let top_enemy = &scout_recs[0];
    let mut check_draft = session.draft;
    check_draft.enemies[Role::Carry.index()] = Some(truesight_core::domain::DraftPick {
        hero_id: top_enemy.hero_id,
        role: Some(Role::Carry),
    });
    let mut neutral_weights = session.weights;
    neutral_weights.comfort_weight = 0.0;
    let check_analysis = evaluate_draft_5v5(&check_draft, &session.matrix, &neutral_weights);
    let expected_enemy_wr = 1.0 - check_analysis.ally_win_probability;
    assert!(
        (top_enemy.projected_win_probability - expected_enemy_wr).abs() < 1e-5,
        "Scout WR {} != neutral 1 - ally_win {}",
        top_enemy.projected_win_probability,
        expected_enemy_wr
    );
}
