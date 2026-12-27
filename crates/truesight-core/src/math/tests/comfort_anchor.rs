//! Personal comfort counts only for the slot of the user.

use crate::domain::{AttackType, DraftPick, DraftState, HeroId, HeroProfile, Role};
use crate::math::{MatchupMatrix, ModelWeights, evaluate_draft_5v5, recommend_heroes};
use crate::test_support::sample_matrix;

fn comfort_anchor_draft() -> DraftState {
    // Anti-Mage (slot 0, comfort > 0), Axe (slot 2, comfort > 0) vs Storm Spirit.
    let mut draft = DraftState::default();
    draft
        .set_ally(
            0,
            Some(DraftPick {
                hero_id: HeroId(1),
                role: Some(Role::Carry),
            }),
        )
        .unwrap();
    draft
        .set_ally(
            2,
            Some(DraftPick {
                hero_id: HeroId(2),
                role: Some(Role::Offlane),
            }),
        )
        .unwrap();
    draft
        .set_enemy(
            1,
            Some(DraftPick {
                hero_id: HeroId(17),
                role: Some(Role::Mid),
            }),
        )
        .unwrap();
    draft
}

#[test]
fn without_comfort_anchor_win_probability_ignores_target_role() {
    let matrix = sample_matrix();
    let weights = ModelWeights::default();
    assert!(matrix.hero(HeroId(1)).unwrap().comfort_delta() > 0.0);
    assert!(matrix.hero(HeroId(2)).unwrap().comfort_delta() > 0.0);

    let mut draft = comfort_anchor_draft();
    assert_eq!(draft.comfort_slot, None);
    let mut probabilities = Vec::new();
    for role in Role::ALL {
        draft.target_role = role;
        probabilities.push(evaluate_draft_5v5(&draft, &matrix, &weights).ally_win_probability);
    }
    for p in &probabilities {
        assert!(
            (p - probabilities[0]).abs() < 1e-9,
            "team-only win probability must not depend on target_role: {probabilities:?}"
        );
    }
}

#[test]
fn comfort_anchor_applies_only_that_slots_comfort_regardless_of_target_role() {
    let matrix = sample_matrix();
    let weights = ModelWeights::default();

    let mut team_only = comfort_anchor_draft();
    team_only.comfort_slot = None;
    let p_team = evaluate_draft_5v5(&team_only, &matrix, &weights).ally_win_probability;

    let mut anchored_axe = comfort_anchor_draft();
    anchored_axe.comfort_slot = Some(2);
    let mut anchored_am = comfort_anchor_draft();
    anchored_am.comfort_slot = Some(0);

    let mut p_axe = Vec::new();
    let mut p_am = Vec::new();
    for role in Role::ALL {
        anchored_axe.target_role = role;
        anchored_am.target_role = role;
        p_axe.push(evaluate_draft_5v5(&anchored_axe, &matrix, &weights).ally_win_probability);
        p_am.push(evaluate_draft_5v5(&anchored_am, &matrix, &weights).ally_win_probability);
    }
    for p in &p_axe {
        assert!((p - p_axe[0]).abs() < 1e-9, "anchor 2 varies: {p_axe:?}");
    }
    for p in &p_am {
        assert!((p - p_am[0]).abs() < 1e-9, "anchor 0 varies: {p_am:?}");
    }

    // Each anchor adds exactly its own hero's comfort contribution to the logit.
    let logit = |p: f32| (p / (1.0 - p)).ln();
    let scale = 3.2 * weights.comfort_weight / 2.236_068;
    let axe_c = matrix.hero(HeroId(2)).unwrap().comfort_delta();
    let am_c = matrix.hero(HeroId(1)).unwrap().comfort_delta();
    assert!((logit(p_axe[0]) - logit(p_team) - scale * axe_c).abs() < 1e-4);
    assert!((logit(p_am[0]) - logit(p_team) - scale * am_c).abs() < 1e-4);
}

#[test]
fn projected_win_parity_holds_with_target_equal_and_unequal_to_anchor() {
    let matrix = sample_matrix();
    let weights = ModelWeights::default();

    for (anchor, target) in [
        (Some(2), Role::Offlane), // target == anchor
        (Some(0), Role::Offlane), // target != anchor
        (None, Role::Offlane),    // manual mode
    ] {
        let mut draft = comfort_anchor_draft();
        draft.comfort_slot = anchor;
        draft.target_role = target;
        for rec in recommend_heroes(&draft, &matrix, &weights, 10) {
            let mut simulated = draft;
            simulated.allies[target.index()] = Some(DraftPick {
                hero_id: rec.hero_id,
                role: Some(target),
            });
            let direct = evaluate_draft_5v5(&simulated, &matrix, &weights);
            assert!(
                (direct.ally_win_probability - rec.projected_win_probability).abs() < 1e-9,
                "parity drift for {:?} (anchor {anchor:?}, target {target:?})",
                rec.hero_id
            );
        }
    }
}

#[test]
fn candidate_comfort_counts_only_when_target_slot_is_the_anchor() {
    let weights = ModelWeights::default();
    let matrix = sample_matrix();
    // Same matrix but Magnus (97) loses all personal history (zero comfort).
    let mut no_comfort = sample_matrix();
    let mut magnus = matrix.hero(HeroId(97)).unwrap().clone();
    assert!(magnus.comfort_delta() > 0.0);
    magnus.personal_matches = 0;
    magnus.personal_wins = 0;
    no_comfort.upsert_hero(magnus).unwrap();

    let projected = |m: &MatchupMatrix, anchor: Option<usize>| {
        let mut draft = comfort_anchor_draft();
        draft.target_role = Role::Mid;
        draft.comfort_slot = anchor;
        recommend_heroes(&draft, m, &weights, 20)
            .into_iter()
            .find(|r| r.hero_id == HeroId(97))
            .unwrap()
            .projected_win_probability
    };

    // Target slot (Mid, index 1) is not the anchor (slot 0) or there is no anchor:
    // the candidate's own comfort must not move the projection.
    assert_eq!(projected(&matrix, Some(0)), projected(&no_comfort, Some(0)));
    assert_eq!(projected(&matrix, None), projected(&no_comfort, None));
    // Target slot is the anchor: comfort counts.
    assert!(projected(&matrix, Some(1)) > projected(&no_comfort, Some(1)));
}

fn tied_offlane_candidate(id: u16, personal_matches: u32, personal_wins: u32) -> HeroProfile {
    HeroProfile {
        id: HeroId(id),
        slug: format!("npc_dota_hero_tied_{id}"),
        display_name: format!("Tied {id}"),
        primary_roles: vec![Role::Offlane],
        role_winrates: [0.470, 0.490, 0.535, 0.480, 0.460],
        personal_matches,
        personal_wins,
        attack_type: AttackType::Melee,
        has_disable: false,
        has_initiation: false,
        trend_delta: 0.0,
        comfort_decay: 1.0,
    }
}

fn tied_candidate_order(
    matrix: &MatchupMatrix,
    weights: &ModelWeights,
    anchor: Option<usize>,
) -> Vec<HeroId> {
    let mut draft = comfort_anchor_draft();
    draft.target_role = Role::Offlane;
    draft.comfort_slot = anchor;
    recommend_heroes(&draft, matrix, weights, 50)
        .into_iter()
        .map(|r| r.hero_id)
        .filter(|id| matches!(id.0, 150 | 151))
        .collect()
}

#[test]
fn comfort_breaks_projection_ties_only_when_target_slot_is_the_anchor() {
    let mut matrix = sample_matrix();
    // Identical profiles except personal history: 151 is far more comfortable than 150.
    matrix
        .upsert_hero(tied_offlane_candidate(150, 0, 0))
        .unwrap();
    matrix
        .upsert_hero(tied_offlane_candidate(151, 40, 30))
        .unwrap();
    assert!(
        matrix.hero(HeroId(151)).unwrap().comfort_delta()
            > matrix.hero(HeroId(150)).unwrap().comfort_delta()
    );
    // Zero comfort weight forces exactly tied projections even for the anchored slot.
    let weights = ModelWeights {
        comfort_weight: 0.0,
        ..ModelWeights::default()
    };

    let offlane = Role::Offlane.index();
    let by_id = vec![HeroId(150), HeroId(151)];
    let by_comfort = vec![HeroId(151), HeroId(150)];

    // Manual draft or a non-target anchor: ties break by hero id only.
    assert_eq!(tied_candidate_order(&matrix, &weights, None), by_id);
    assert_eq!(tied_candidate_order(&matrix, &weights, Some(0)), by_id);
    // Anchored target slot: comfort breaks the tie.
    assert_eq!(
        tied_candidate_order(&matrix, &weights, Some(offlane)),
        by_comfort
    );

    // Changing a candidate's comfort must not reorder a manual (unanchored) list.
    matrix
        .upsert_hero(tied_offlane_candidate(150, 40, 30))
        .unwrap();
    matrix
        .upsert_hero(tied_offlane_candidate(151, 0, 0))
        .unwrap();
    assert!(
        matrix.hero(HeroId(150)).unwrap().comfort_delta()
            > matrix.hero(HeroId(151)).unwrap().comfort_delta()
    );
    assert_eq!(tied_candidate_order(&matrix, &weights, None), by_id);
    assert_eq!(tied_candidate_order(&matrix, &weights, Some(0)), by_id);
    assert_eq!(
        tied_candidate_order(&matrix, &weights, Some(offlane)),
        by_id
    );
}
