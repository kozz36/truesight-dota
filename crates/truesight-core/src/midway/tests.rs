use crate::domain::HeroId;
use crate::midway::{MIDWAY_TEAM_SIZE, MidwayModel};

const A: HeroId = HeroId(1);
const B: HeroId = HeroId(2);
const C: HeroId = HeroId(3);
const D: HeroId = HeroId(4);
const E: HeroId = HeroId(5);

fn model() -> MidwayModel {
    MidwayModel::new(
        0.40,
        [(A, 0.50), (B, 0.45), (C, 0.44), (D, 0.40), (E, 0.30)],
        // Given in descending order on purpose: a pair has no direction.
        [(C, A, 0.05), (A, B, -0.08)],
    )
}

fn close(actual: f32, expected: f32) {
    assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
}

#[test]
fn an_empty_team_is_worth_the_event_average() {
    close(model().estimate(&[]), 0.40);
}

#[test]
fn a_team_adds_heroes_and_pairs_in_any_order() {
    close(model().estimate(&[A]), 0.50);
    close(model().estimate(&[A, C]), 0.40 + 0.10 + 0.04 + 0.05);
    close(model().estimate(&[C, B, A]), model().estimate(&[A, B, C]));
}

#[test]
fn a_good_partner_outranks_a_stronger_hero_that_does_not_fit() {
    let picks = model().recommend(&[A]);
    let order: Vec<_> = picks.iter().map(|p| p.hero_id).collect();
    assert_eq!(order, [C, D, B, E]);
    for pick in picks {
        close(pick.team_win_rate, model().estimate(&[A, pick.hero_id]));
    }
}

#[test]
fn a_full_team_gets_no_recommendations() {
    let team = [A, B, C, D];
    assert_eq!(team.len(), MIDWAY_TEAM_SIZE);
    assert!(model().recommend(&team).is_empty());
}

#[test]
fn heroes_outside_the_event_add_nothing() {
    let outsider = HeroId(99);
    assert!(!model().contains(outsider) && model().contains(A));
    close(model().estimate(&[A, outsider]), 0.50);
}

#[test]
fn extreme_lineups_stay_a_probability() {
    let model = MidwayModel::new(0.9, [(A, 1.0), (B, 1.0)], [(A, B, 0.5)]);
    close(model.estimate(&[A, B]), 0.99);
}
