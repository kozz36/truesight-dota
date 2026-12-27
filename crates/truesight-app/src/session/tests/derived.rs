//! Memoised analysis, recommendations and build.

use crate::{AppSession, execute_command};

fn warm_in_game_session() -> AppSession {
    use truesight_core::ports::DraftEvent;

    let mut session = AppSession::new().unwrap();
    assert!(execute_command(&mut session, "ally 1 anti-mage").unwrap());
    assert!(execute_command(&mut session, "ally 5 crystal maiden").unwrap());
    assert!(execute_command(&mut session, "enemy 1 phantom assassin").unwrap());
    assert!(execute_command(&mut session, "enemy 2 axe").unwrap());
    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
        game_time_secs: 600,
    });
    assert!(session.is_post_draft_build_view());
    session
}

/// Reads every derived value the GUI/CLI consume per frame, exactly as the render paths do.
fn read_all_derived(session: &AppSession) {
    let _ = session.evaluate();
    let _ = session.evaluate_analysis();
    let _ = session.recommend_allied_heroes(8);
    let _ = session.recommend_allied_heroes(40);
    for role in truesight_core::domain::Role::ALL {
        let _ = session.recommend_enemy_heroes(role, 5);
    }
    let _ = session.compute_recommended_build();
}

/// Asserts every cached derived value equals a fresh, uncached computation of the same inputs.
fn assert_derived_matches_fresh(session: &AppSession, label: &str) {
    use truesight_core::math::{evaluate_draft_5v5, recommend_heroes};

    let fresh_analysis = evaluate_draft_5v5(&session.draft, &session.matrix, &session.weights);
    let (analysis, recs6) = session.evaluate();
    assert_eq!(analysis, fresh_analysis, "{label}: analysis");
    assert_eq!(
        session.evaluate_analysis(),
        fresh_analysis,
        "{label}: analysis only"
    );
    for n in [6_usize, 8, 40] {
        let fresh = recommend_heroes(&session.draft, &session.matrix, &session.weights, n);
        assert_eq!(
            session.recommend_allied_heroes(n),
            fresh,
            "{label}: ally recs top {n}"
        );
        if n == 6 {
            assert_eq!(recs6, fresh, "{label}: evaluate() recs");
        }
    }
    for role in truesight_core::domain::Role::ALL {
        assert_eq!(
            session.recommend_enemy_heroes(role, 5),
            session.recommend_enemy_heroes_uncached(role, 5),
            "{label}: enemy recs {role:?}"
        );
    }
    assert_eq!(
        session.compute_recommended_build(),
        session.compute_recommended_build_uncached(),
        "{label}: build"
    );
}

#[test]
fn derived_state_is_computed_once_for_repeated_reads_of_unchanged_inputs() {
    let session = warm_in_game_session();
    for _ in 0..25 {
        read_all_derived(&session);
    }
    let counts = session.derived_compute_counts();
    assert_eq!(counts.analysis, 1, "draft analysis must be computed once");
    assert_eq!(
        counts.allied_recs, 1,
        "allied recommendations must be computed once"
    );
    assert_eq!(
        counts.enemy_recs, 5,
        "enemy recommendations: once per target role"
    );
    assert_eq!(counts.build, 1, "recommended build must be computed once");
}

#[test]
fn derived_state_matches_fresh_computation_after_every_mutation_path() {
    use truesight_core::domain::{Bracket, Faction, HeroId, Role, Side};
    use truesight_core::ports::DraftEvent;

    let mut session = warm_in_game_session();
    read_all_derived(&session);
    assert_derived_matches_fresh(&session, "baseline");

    let hero_id = |s: &AppSession, name: &str| {
        s.matrix
            .heroes()
            .find(|h| h.display_name.eq_ignore_ascii_case(name))
            .unwrap()
            .id
    };

    session.set_slot_manual(Side::Allies, 1, hero_id(&session, "Invoker"));
    assert_derived_matches_fresh(&session, "pick ally");
    session.set_slot_manual(Side::Enemies, 2, hero_id(&session, "Medusa"));
    assert_derived_matches_fresh(&session, "pick enemy");
    session.swap_slots(Side::Allies, 0, 1);
    assert_derived_matches_fresh(&session, "swap slots");
    session.clear_slot_manual(Side::Allies, 1);
    assert_derived_matches_fresh(&session, "clear slot");
    session.set_bracket(Bracket::Immortal);
    assert_derived_matches_fresh(&session, "bracket");
    session.set_bracket(Bracket::Herald);
    assert_derived_matches_fresh(&session, "bracket again");
    session.draft.target_role = Role::Mid;
    assert_derived_matches_fresh(&session, "target role");
    session.set_ally_faction(Faction::Dire);
    assert_derived_matches_fresh(&session, "faction");
    session.set_ally_faction(Faction::Radiant);
    assert_derived_matches_fresh(&session, "faction back");
    session.weights.comfort_weight += 0.25;
    assert_derived_matches_fresh(&session, "weights");

    let first = session.compute_recommended_build().unwrap().steps[0].item_id;
    let slug = {
        use truesight_core::ports::ItemMetaRepository;
        session.item_repo.item_catalog(first).unwrap().slug.clone()
    };
    session.apply_event(DraftEvent::InventoryUpdated {
        hero_slug: None,
        item_slugs: vec![format!("item_{slug}")],
    });
    assert_derived_matches_fresh(&session, "inventory event");
    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
        game_time_secs: 1500,
    });
    assert_derived_matches_fresh(&session, "game time");
    if let Some((idx, var)) = session
        .compute_recommended_build()
        .unwrap()
        .steps
        .iter()
        .enumerate()
        .find_map(|(i, s)| s.variants.first().map(|v| (i, v.item_id)))
    {
        session.select_build_variant(idx, var);
        assert_derived_matches_fresh(&session, "variant selection");
    }
    session.select_build_view_hero(HeroId(5));
    assert_derived_matches_fresh(&session, "build view hero");
    session.reset_draft();
    assert_derived_matches_fresh(&session, "reset");
}

#[test]
fn replacing_or_editing_matrix_and_item_repo_invalidates_derived_state() {
    use truesight_adapters::item_repo::SeededItemMetaRepository;

    let mut session = warm_in_game_session();
    read_all_derived(&session);
    let before = session.derived_compute_counts();

    // In-place matrix edit through the public field must be observed.
    let mut profile = session
        .matrix
        .hero(truesight_core::domain::HeroId(1))
        .unwrap()
        .clone();
    profile.personal_matches = 40;
    profile.personal_wins = 38;
    profile.comfort_decay = 1.0;
    session.matrix.upsert_hero(profile).unwrap();
    assert_derived_matches_fresh(&session, "matrix upsert");
    assert!(session.derived_compute_counts().analysis > before.analysis);

    // Wholesale matrix replacement (cache reload path).
    *session.matrix = truesight_core::math::MatchupMatrix::new();
    assert_derived_matches_fresh(&session, "matrix replaced");

    // Item repository replacement (sync / reload path).
    let builds_before = session.derived_compute_counts().build;
    *session.item_repo = SeededItemMetaRepository::new();
    assert_derived_matches_fresh(&session, "item repo replaced");
    assert!(session.derived_compute_counts().build > builds_before);
}
