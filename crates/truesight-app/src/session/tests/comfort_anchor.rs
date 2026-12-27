//! Which pick carries the personal comfort of the user.

use crate::{AppSession, execute_command};

/// Gives every hero a non-zero personal comfort so the anchor bug would be observable.
fn seed_personal_comfort(session: &mut AppSession) {
    let profiles: Vec<_> = session.matrix.heroes().cloned().collect();
    for mut profile in profiles {
        profile.personal_matches = 40;
        profile.personal_wins = 28;
        profile.comfort_decay = 1.0;
        session.matrix.upsert_hero(profile).unwrap();
    }
}

#[test]
fn manual_mode_has_no_comfort_anchor_and_team_probability_ignores_target_slot() {
    use truesight_core::domain::{HeroId, Role, Side};

    let mut session = AppSession::new().unwrap();
    seed_personal_comfort(&mut session);
    session.set_slot_manual(Side::Allies, 0, HeroId(1));
    session.set_slot_manual(Side::Allies, 2, HeroId(60));
    session.set_slot_manual(Side::Enemies, 1, HeroId(17));

    assert_eq!(session.local_player_hero, None);
    assert_eq!(session.draft.comfort_slot, None);

    let mut probabilities = Vec::new();
    for role in Role::ALL {
        session.draft.target_role = role;
        probabilities.push(session.evaluate().0.ally_win_probability);
    }
    for p in &probabilities {
        assert!(
            (p - probabilities[0]).abs() < 1e-9,
            "VIC. ALIADOS must not change with the inspected slot in manual mode: {probabilities:?}"
        );
    }
}

#[test]
fn gsi_local_player_anchors_comfort_and_slot_clicks_never_move_it() {
    use truesight_core::domain::{HeroId, Role, Side};
    use truesight_core::ports::DraftEvent;

    let mut session = AppSession::new().unwrap();
    seed_personal_comfort(&mut session);
    session.set_slot_manual(Side::Allies, 0, HeroId(1));
    assert_eq!(session.draft.comfort_slot, None);

    session.apply_event(DraftEvent::LocalPlayerHeroDetected {
        hero_slug: "npc_dota_hero_night_stalker".into(),
    });
    assert_eq!(session.local_player_hero, Some(HeroId(60)));
    assert_eq!(session.draft.comfort_slot, Some(2));
    assert_eq!(session.draft.target_role, Role::Offlane);

    // UI/CLI clicks only change the inspected slot.
    let mut probabilities = Vec::new();
    for role in Role::ALL {
        session.draft.target_role = role;
        assert_eq!(session.draft.comfort_slot, Some(2));
        probabilities.push(session.evaluate().0.ally_win_probability);
    }
    for p in &probabilities {
        assert!(
            (p - probabilities[0]).abs() < 1e-9,
            "VIC. ALIADOS must not change when only the inspected slot changes: {probabilities:?}"
        );
    }

    // Suggestions for a non-anchor slot still target that slot.
    session.draft.target_role = Role::Carry;
    let (_, recs) = session.evaluate();
    assert!(!recs.is_empty());
    assert!(recs.iter().all(|r| r.role == Role::Carry));

    // Losing the local player hero (cleared slot / reset) drops the anchor.
    session.clear_slot_manual(Side::Allies, 2);
    assert_eq!(session.local_player_hero, None);
    assert_eq!(session.draft.comfort_slot, None);

    let mut fresh = AppSession::new().unwrap();
    fresh.apply_event(DraftEvent::LocalPlayerHeroDetected {
        hero_slug: "npc_dota_hero_night_stalker".into(),
    });
    assert_eq!(fresh.draft.comfort_slot, Some(2));
    fresh.reset_draft();
    assert_eq!(fresh.draft.comfort_slot, None);
}

#[test]
fn cli_role_command_selects_target_slot_without_moving_comfort_anchor() {
    use truesight_core::domain::{HeroId, Role};
    use truesight_core::ports::DraftEvent;

    let mut session = AppSession::new().unwrap();
    session.apply_event(DraftEvent::LocalPlayerHeroDetected {
        hero_slug: "npc_dota_hero_night_stalker".into(),
    });
    assert_eq!(session.local_player_hero, Some(HeroId(60)));
    assert!(execute_command(&mut session, "role 1").unwrap());
    assert_eq!(session.draft.target_role, Role::Carry);
    assert_eq!(session.draft.comfort_slot, Some(2));
}

#[test]
fn comfort_anchor_follows_gsi_hero_across_swaps_faction_flip_and_manual_replace() {
    use truesight_core::domain::{DraftPick, HeroId, Role, Side};
    use truesight_core::math::evaluate_draft_5v5;
    use truesight_core::ports::DraftEvent;

    let mut session = AppSession::new().unwrap();
    seed_personal_comfort(&mut session);
    session.set_slot_manual(Side::Allies, 0, HeroId(1));
    session.set_slot_manual(Side::Allies, 1, HeroId(17));
    session.set_slot_manual(Side::Enemies, 1, HeroId(5));
    session.apply_event(DraftEvent::LocalPlayerHeroDetected {
        hero_slug: "npc_dota_hero_night_stalker".into(),
    });
    let local_slot = |s: &AppSession| {
        s.draft
            .allies
            .iter()
            .position(|p| p.map(|d| d.hero_id) == Some(HeroId(60)))
    };
    assert_eq!(session.draft.comfort_slot, local_slot(&session));
    let anchor = session
        .draft
        .comfort_slot
        .expect("GSI hero must anchor comfort");

    // Swapping the local hero moves the anchor (and target slot) with it, including into empty slots.
    let other = (anchor + 1) % 5;
    session.swap_slots(Side::Allies, anchor, other);
    assert_eq!(session.draft.comfort_slot, Some(other));
    assert_eq!(session.draft.target_role, Role::ALL[other]);
    session.swap_slots(Side::Allies, other, 4);
    assert_eq!(session.draft.comfort_slot, local_slot(&session));

    // Inspecting any slot keeps VIC. ALIADOS fixed and Projected Win% in parity with evaluation.
    let mut probabilities = Vec::new();
    for role in Role::ALL {
        session.draft.target_role = role;
        let (analysis, recs) = session.evaluate();
        probabilities.push(analysis.ally_win_probability);
        for rec in recs.iter().take(5) {
            let mut picked = session.draft;
            picked.allies[role.index()] = Some(DraftPick {
                hero_id: rec.hero_id,
                role: Some(role),
            });
            let evaluated =
                evaluate_draft_5v5(&picked, &session.matrix, &session.weights).ally_win_probability;
            assert!((evaluated - rec.projected_win_probability).abs() < 1e-9);
        }
    }
    assert!(
        probabilities
            .iter()
            .all(|p| (p - probabilities[0]).abs() < 1e-9),
        "{probabilities:?}"
    );

    // Flipping factions moves the local hero off the allied side, so the anchor is dropped.
    session.draft.target_role = Role::Carry;
    session.set_ally_faction(session.draft.ally_faction.opposite());
    assert_eq!(session.draft.comfort_slot, None);

    // Manually replacing the GSI hero keeps the anchor on that slot (PICK parity); clearing
    // the slot drops it.
    let mut replaced = AppSession::new().unwrap();
    replaced.apply_event(DraftEvent::LocalPlayerHeroDetected {
        hero_slug: "npc_dota_hero_night_stalker".into(),
    });
    let slot = replaced
        .draft
        .comfort_slot
        .expect("GSI hero must anchor comfort");
    replaced.set_slot_manual(Side::Allies, slot, HeroId(1));
    assert_eq!(replaced.draft.comfort_slot, Some(slot));
    replaced.clear_slot_manual(Side::Allies, slot);
    assert_eq!(replaced.draft.comfort_slot, None);
}

#[test]
fn picking_a_recommendation_for_the_anchored_slot_reproduces_its_projection() {
    use truesight_core::domain::{HeroId, Role, Side};
    use truesight_core::ports::DraftEvent;

    let mut session = AppSession::new().unwrap();
    seed_personal_comfort(&mut session);
    session.set_slot_manual(Side::Allies, 0, HeroId(1));
    session.set_slot_manual(Side::Enemies, 1, HeroId(17));
    session.apply_event(DraftEvent::LocalPlayerHeroDetected {
        hero_slug: "npc_dota_hero_night_stalker".into(),
    });
    let anchor = session
        .draft
        .comfort_slot
        .expect("GSI hero must anchor comfort");
    assert_eq!(session.draft.target_role, Role::ALL[anchor]);

    let (_, recs) = session.evaluate();
    let rec = recs
        .iter()
        .find(|r| r.hero_id != HeroId(60))
        .expect("a recommendation other than the current local hero");

    // Same call as the GUI PICK button.
    session.set_slot_manual(Side::Allies, anchor, rec.hero_id);

    assert_eq!(session.draft.comfort_slot, Some(anchor));
    let headline = session.evaluate().0.ally_win_probability;
    assert!(
        (headline - rec.projected_win_probability).abs() < 1e-6,
        "headline {headline} must equal the picked recommendation's projection {}",
        rec.projected_win_probability
    );
}

#[test]
fn pick_parity_survives_swapping_the_replacement_out_of_the_anchored_slot() {
    use truesight_core::domain::{HeroId, Role, Side};
    use truesight_core::ports::DraftEvent;

    let mut session = AppSession::new().unwrap();
    seed_personal_comfort(&mut session);
    session.set_slot_manual(Side::Allies, 0, HeroId(1));
    session.set_slot_manual(Side::Enemies, 1, HeroId(17));
    session.apply_event(DraftEvent::LocalPlayerHeroDetected {
        hero_slug: "npc_dota_hero_night_stalker".into(),
    });
    let anchor = session
        .draft
        .comfort_slot
        .expect("GSI hero must anchor comfort");
    assert_eq!(anchor, 2);

    // PICK a replacement for the anchored slot.
    session.draft.target_role = Role::ALL[anchor];
    let first = session
        .evaluate()
        .1
        .into_iter()
        .find(|r| r.hero_id != HeroId(60))
        .expect("a replacement recommendation");
    session.set_slot_manual(Side::Allies, anchor, first.hero_id);
    assert_eq!(session.draft.comfort_slot, Some(anchor));

    // Swap the replacement into an empty allied slot, leaving the anchored slot empty.
    let empty = (0..5)
        .find(|&s| s != anchor && session.draft.allies[s].is_none())
        .expect("an empty allied slot");
    session.swap_slots(Side::Allies, anchor, empty);
    assert!(session.draft.allies[anchor].is_none());
    assert_eq!(session.draft.comfort_slot, Some(anchor));

    // Inspect the empty anchored slot and PICK a second recommendation.
    session.draft.target_role = Role::ALL[anchor];
    let second = session
        .evaluate()
        .1
        .into_iter()
        .next()
        .expect("a recommendation for the empty anchored slot");
    session.set_slot_manual(Side::Allies, anchor, second.hero_id);

    assert_eq!(session.draft.comfort_slot, Some(anchor));
    let headline = session.evaluate().0.ally_win_probability;
    assert!(
        (headline - second.projected_win_probability).abs() < 1e-6,
        "headline {headline} must equal the picked projection {}",
        second.projected_win_probability
    );
}
