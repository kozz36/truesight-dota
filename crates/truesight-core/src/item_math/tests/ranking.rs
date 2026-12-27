//! Which items a build recommends and in which order.

use crate::domain::{HeroId, Role};
use crate::test_support::{MockItemRepo, catalog_entry, item_stat};

#[test]
fn recommend_item_build_is_deterministic_and_excludes_drops_and_recipes() {
    use crate::domain::{Bracket, ItemId, ItemPhase};
    use crate::math::recommend_item_build;

    let repo = MockItemRepo {
        catalog: vec![
            catalog_entry(11, "Quelling Blade", 100, &[], false, false),
            catalog_entry(63, "Power Treads", 1400, &[29, 25], false, false),
            catalog_entry(147, "Manta Style", 4600, &[170, 20], false, false),
            catalog_entry(4205, "Great Healing Lotus", 0, &[], false, true),
            catalog_entry(999, "Manta Recipe", 500, &[], true, false),
        ],
        stats: vec![
            item_stat(11, ItemPhase::Starting, 0.0, 900, 480),
            item_stat(4205, ItemPhase::Early, 6.0, 1200, 700),
            item_stat(999, ItemPhase::Core, 19.0, 1100, 620),
            item_stat(63, ItemPhase::Early, 8.0, 800, 430),
            item_stat(147, ItemPhase::Core, 20.0, 750, 420),
        ],
    };

    let enemies = [None; 5];
    let b1 = recommend_item_build(
        &repo,
        HeroId(1),
        Role::Carry,
        Bracket::Legend,
        &enemies,
        &[],
        300,
    )
    .expect("build should succeed");
    let b2 = recommend_item_build(
        &repo,
        HeroId(1),
        Role::Carry,
        Bracket::Legend,
        &enemies,
        &[],
        300,
    )
    .expect("build should succeed");

    assert_eq!(b1, b2);
    assert_eq!(b1.starting_items, vec![ItemId(11)]);
    assert!(
        b1.steps
            .iter()
            .all(|s| s.item_id != ItemId(4205) && s.item_id != ItemId(999))
    );
    assert_eq!(
        b1.steps.iter().map(|s| s.item_id).collect::<Vec<_>>(),
        vec![ItemId(63), ItemId(147)]
    );
    assert_eq!(b1.next_unowned_index, Some(0));
}

#[test]
fn recommend_item_build_marks_owned_and_advances_next_unowned_index() {
    use crate::domain::{Bracket, ItemId, ItemPhase};
    use crate::math::recommend_item_build;

    let repo = MockItemRepo {
        catalog: vec![
            catalog_entry(63, "Power Treads", 1400, &[], false, false),
            catalog_entry(147, "Manta Style", 4600, &[], false, false),
            catalog_entry(139, "Butterfly", 4975, &[], false, false),
        ],
        stats: vec![
            item_stat(63, ItemPhase::Early, 8.0, 800, 430),
            item_stat(147, ItemPhase::Core, 20.0, 750, 420),
            item_stat(139, ItemPhase::Late, 31.0, 600, 350),
        ],
    };

    let enemies = [None; 5];
    let b_one = recommend_item_build(
        &repo,
        HeroId(1),
        Role::Carry,
        Bracket::Ancient,
        &enemies,
        &[ItemId(63)],
        900,
    )
    .unwrap();
    assert!(b_one.steps[0].owned);
    assert!(!b_one.steps[1].owned);
    assert_eq!(b_one.next_unowned_index, Some(1));

    let b_all = recommend_item_build(
        &repo,
        HeroId(1),
        Role::Carry,
        Bracket::Ancient,
        &enemies,
        &[ItemId(63), ItemId(147), ItemId(139)],
        2400,
    )
    .unwrap();
    assert!(b_all.steps.iter().all(|s| s.owned));
    assert_eq!(b_all.next_unowned_index, None);
}

#[test]
fn recommend_item_build_prioritizes_partially_built_items() {
    use crate::domain::{Bracket, ItemId, ItemPhase};
    use crate::math::recommend_item_build;

    let repo = MockItemRepo {
        catalog: vec![
            catalog_entry(145, "Battle Fury", 4100, &[65, 69], false, false),
            catalog_entry(158, "Mjollnir", 5500, &[166, 55], false, false),
        ],
        stats: vec![
            item_stat(145, ItemPhase::Core, 16.0, 500, 265),
            item_stat(158, ItemPhase::Core, 16.0, 500, 265),
        ],
    };

    let enemies = [None; 5];
    // Player owns Hyperstone (55), a component of Mjollnir (158).
    let build = recommend_item_build(
        &repo,
        HeroId(1),
        Role::Carry,
        Bracket::Divine,
        &enemies,
        &[ItemId(55)],
        700,
    )
    .unwrap();

    assert_eq!(build.steps[0].item_id, ItemId(158));
    assert_eq!(build.steps[0].owned_components, 1);
    assert_eq!(build.steps[0].total_components, 2);
    assert_eq!(build.steps[0].variants[0].item_id, ItemId(145));
    assert!(build.steps[0].score > build.steps[0].variants[0].score);
}

#[test]
fn recommend_item_build_classifies_same_phase_variants_with_fewer_than_six_candidates() {
    use crate::domain::{Bracket, ItemId, ItemPhase};
    use crate::math::recommend_item_build;

    let repo = MockItemRepo {
        catalog: vec![
            catalog_entry(160, "Eye of Skadi", 5300, &[], false, false),
            catalog_entry(139, "Butterfly", 4975, &[], false, false),
        ],
        stats: vec![
            item_stat(160, ItemPhase::Late, 32.0, 600, 340),
            item_stat(139, ItemPhase::Late, 31.0, 600, 340),
        ],
    };

    let enemies = [None; 5];
    let build = recommend_item_build(
        &repo,
        HeroId(1),
        Role::Carry,
        Bracket::Immortal,
        &enemies,
        &[],
        1500,
    )
    .expect("build should succeed");

    assert_eq!(
        build.steps.len(),
        1,
        "two same-phase equal-score alternatives must collapse into 1 primary step + 1 variant"
    );
    assert_eq!(build.steps[0].item_id, ItemId(139));
    assert_eq!(build.steps[0].variants.len(), 1);
    assert_eq!(build.steps[0].variants[0].item_id, ItemId(160));
}

#[test]
fn recommend_item_build_suppresses_tiny_sample_noise_and_redundant_subcomponents() {
    use crate::domain::{Bracket, ItemId, ItemPhase};
    use crate::math::recommend_item_build;

    let repo = MockItemRepo {
        catalog: vec![
            catalog_entry(63, "Power Treads", 1400, &[], false, false),
            catalog_entry(69, "Perseverance", 1400, &[], false, false),
            catalog_entry(145, "Battle Fury", 3900, &[69], false, false),
            catalog_entry(170, "Yasha", 2000, &[], false, false),
            catalog_entry(147, "Manta Style", 4550, &[170], false, false),
            catalog_entry(149, "Crystalys", 2000, &[], false, false),
            catalog_entry(156, "Satanic", 5050, &[], false, false),
            catalog_entry(534, "Witch Blade", 2775, &[], false, false),
        ],
        stats: vec![
            item_stat(63, ItemPhase::Early, 9.0, 598, 258),
            item_stat(69, ItemPhase::Early, 10.5, 387, 195),
            item_stat(145, ItemPhase::Core, 16.0, 359, 165),
            item_stat(170, ItemPhase::Core, 18.0, 379, 175),
            item_stat(147, ItemPhase::Core, 23.5, 293, 152),
            item_stat(149, ItemPhase::Core, 24.0, 80, 48),
            item_stat(156, ItemPhase::Late, 26.0, 7, 7),
            item_stat(534, ItemPhase::Early, 7.5, 1, 1),
        ],
    };

    let enemies = [None; 5];
    let build = recommend_item_build(
        &repo,
        HeroId(41),
        Role::Carry,
        Bracket::Ancient,
        &enemies,
        &[],
        600,
    )
    .unwrap();

    assert!(
        build.steps.iter().all(|s| {
            !matches!(s.item_id.0, 69 | 170 | 156 | 534)
                && s.variants
                    .iter()
                    .all(|v| !matches!(v.item_id.0, 69 | 170 | 156 | 534))
        }),
        "Perseverance (69), bare Yasha (170 under Manta), and low-sample noise (Satanic 7/7, Witch Blade 1/1) must be excluded: {:?}",
        build.steps
    );
    for expected in [63_u16, 145, 147] {
        assert!(
            build.steps.iter().any(|s| s.item_id == ItemId(expected)),
            "high-volume item #{expected} must stay as primary step: {:?}",
            build.steps
        );
    }
    assert!(
        build.steps.iter().any(|s| {
            s.item_id == ItemId(149) || s.variants.iter().any(|v| v.item_id == ItemId(149))
        }),
        "standalone Crystalys (no Daedalus present) must be preserved in steps/variants: {:?}",
        build.steps
    );
}

#[test]
fn recommend_item_build_keeps_core_capped_at_two_on_sparse_build() {
    use crate::domain::{Bracket, ItemId, ItemPhase};
    use crate::math::recommend_item_build;

    let repo = MockItemRepo {
        catalog: vec![
            catalog_entry(63, "Power Treads", 1400, &[], false, false),
            catalog_entry(145, "Battle Fury", 3900, &[], false, false),
            catalog_entry(147, "Manta Style", 4550, &[], false, false),
            catalog_entry(116, "Black King Bar", 4050, &[], false, false),
        ],
        stats: vec![
            item_stat(63, ItemPhase::Early, 8.0, 1200, 620),
            item_stat(145, ItemPhase::Core, 12.0, 1100, 610),
            item_stat(147, ItemPhase::Core, 18.2, 950, 520),
            item_stat(116, ItemPhase::Core, 24.5, 820, 445),
        ],
    };

    let enemies = [None; 5];
    let build = recommend_item_build(
        &repo,
        HeroId(1),
        Role::Carry,
        Bracket::Ancient,
        &enemies,
        &[],
        600,
    )
    .expect("build should succeed");

    let core_steps: Vec<_> = build
        .steps
        .iter()
        .filter(|s| s.phase == ItemPhase::Core)
        .collect();
    assert_eq!(
        core_steps.len(),
        2,
        "Core primary steps must stay capped at 2 even when Early/Late are sparse: {:?}",
        build.steps
    );
    assert!(
        core_steps.iter().any(
            |s| s.item_id == ItemId(116) || s.variants.iter().any(|v| v.item_id == ItemId(116))
        ) || build.steps.iter().all(|s| s.item_id != ItemId(116)),
        "3rd Core candidate must never take a 3rd Core primary slot: {:?}",
        build.steps
    );
}
