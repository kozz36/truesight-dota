//! What owned, sold and upgraded items do to the next step.

use crate::domain::{HeroId, Role};
use crate::test_support::{MockItemRepo, catalog_entry, item_stat};

#[test]
fn recommend_item_build_marks_upgraded_prerequisites_and_late_boots_satisfied_without_resurrecting_basics()
 {
    use crate::domain::{Bracket, ItemId, ItemPhase};
    use crate::math::{is_item_owned_or_upgraded, recommend_item_build};

    // Dawnbreaker scenario: Echo Sabre (252, Core, components &[21, 3, 57]) -> Harpoon (939, Late, &[252, 236])
    let repo = MockItemRepo {
        catalog: vec![
            catalog_entry(50, "Phase Boots", 1500, &[29], false, false),
            catalog_entry(48, "Boots of Travel", 2500, &[29], false, false),
            catalog_entry(21, "Ogre Axe", 1000, &[], false, false),
            catalog_entry(252, "Echo Sabre", 2700, &[21, 3, 57], false, false),
            catalog_entry(116, "Black King Bar", 4050, &[], false, false),
            catalog_entry(939, "Harpoon", 4700, &[252, 236], false, false),
            catalog_entry(112, "Assault Cuirass", 5125, &[], false, false),
            catalog_entry(180, "Arcane Boots", 1400, &[29], false, false),
            catalog_entry(79, "Mekansm", 1775, &[], false, false),
            catalog_entry(231, "Guardian Greaves", 5050, &[180, 79], false, false),
            // Cyclic test entries to verify cycle-safe traversal termination
            catalog_entry(7001, "Cycle A", 1000, &[7002], false, false),
            catalog_entry(7002, "Cycle B", 1000, &[7001], false, false),
        ],
        stats: vec![
            item_stat(50, ItemPhase::Early, 7.0, 2000, 1080),
            item_stat(21, ItemPhase::Early, 10.0, 900, 460),
            item_stat(252, ItemPhase::Core, 14.0, 2200, 1210),
            item_stat(116, ItemPhase::Core, 22.0, 2000, 1100),
            item_stat(939, ItemPhase::Late, 29.0, 1400, 820),
            item_stat(112, ItemPhase::Late, 36.0, 1000, 560),
        ],
    };

    let enemies = [None; 5];
    // Hero upgraded Echo Sabre into Harpoon (so 252 is no longer literally in inventory),
    // and upgraded Phase Boots later into Boots of Travel (48).
    let owned = [ItemId(48), ItemId(116), ItemId(939)];
    let build = recommend_item_build(
        &repo,
        HeroId(135),
        Role::Offlane,
        Bracket::Ancient,
        &enemies,
        &owned,
        2000,
    )
    .expect("Dawnbreaker build with Harpoon should succeed");

    // Excluded basic subcomponent Ogre Axe (21) must NOT be resurrected when owning Harpoon.
    assert!(
        build.steps.iter().all(|s| s.item_id != ItemId(21)),
        "basic subcomponent Ogre Axe (21) must stay excluded when Harpoon is owned: {:?}",
        build.steps
    );

    let echo = build
        .steps
        .iter()
        .find(|s| s.item_id == ItemId(252))
        .expect("Echo Sabre step should be present");
    assert!(
        echo.owned,
        "Echo Sabre (252) must be marked satisfied/owned once Harpoon (939) is owned: {echo:?}"
    );
    let harpoon = build
        .steps
        .iter()
        .find(|s| s.item_id == ItemId(939))
        .expect("Harpoon step should be present");
    assert!(harpoon.owned);

    let phase = build
        .steps
        .iter()
        .find(|s| s.item_id == ItemId(50))
        .expect("Phase Boots step should be present");
    assert!(
        phase.owned,
        "early Phase Boots (50) must be satisfied when Boots of Travel (48) is owned: {phase:?}"
    );

    assert_eq!(
        build.next_unowned_index.map(|i| build.steps[i].item_id),
        Some(ItemId(112)),
        "NEXT must advance past upgraded Echo Sabre / Harpoon directly to Assault Cuirass (112): {:?}",
        build.steps
    );

    // Transitive recipe satisfaction & cycle safety checks
    assert!(is_item_owned_or_upgraded(&repo, ItemId(21), &[ItemId(939)]));
    assert!(is_item_owned_or_upgraded(
        &repo,
        ItemId(180),
        &[ItemId(231)]
    ));
    assert!(!is_item_owned_or_upgraded(
        &repo,
        ItemId(79),
        &[ItemId(7001)]
    ));
}

#[test]
fn recommend_item_build_skips_sold_or_skipped_earlier_phase_items_for_next_pointer() {
    use crate::domain::{Bracket, ItemId, ItemPhase};
    use crate::math::recommend_item_build;

    let repo = MockItemRepo {
        catalog: vec![
            catalog_entry(36, "Magic Wand", 450, &[], false, false),
            catalog_entry(50, "Phase Boots", 1500, &[], false, false),
            catalog_entry(252, "Echo Sabre", 2700, &[21, 3, 57], false, false),
            catalog_entry(116, "Black King Bar", 4050, &[], false, false),
            catalog_entry(939, "Harpoon", 4700, &[252, 236], false, false),
            catalog_entry(112, "Assault Cuirass", 5125, &[], false, false),
        ],
        stats: vec![
            item_stat(36, ItemPhase::Early, 4.0, 2400, 1280),
            item_stat(50, ItemPhase::Early, 7.0, 2100, 1140),
            item_stat(252, ItemPhase::Core, 14.0, 1900, 1020),
            item_stat(116, ItemPhase::Core, 22.0, 2000, 1100),
            item_stat(939, ItemPhase::Late, 31.0, 1300, 740),
            item_stat(112, ItemPhase::Late, 38.0, 1000, 560),
        ],
    };

    let enemies = [None; 5];
    // Late game where Magic Wand (Early) & Echo Sabre (Core) were sold without upgrading to Harpoon,
    // while Assault Cuirass (Late) is already owned: NEXT must advance to Harpoon (Late), NOT Echo Sabre!
    let late_sold = recommend_item_build(
        &repo,
        HeroId(135),
        Role::Offlane,
        Bracket::Ancient,
        &enemies,
        &[ItemId(50), ItemId(116), ItemId(112)],
        2400,
    )
    .expect("late-game build should succeed");

    let echo = late_sold
        .steps
        .iter()
        .find(|s| s.item_id == ItemId(252))
        .expect("Echo Sabre step present");
    assert!(!echo.owned);
    assert_eq!(
        late_sold
            .next_unowned_index
            .map(|i| late_sold.steps[i].item_id),
        Some(ItemId(939)),
        "NEXT must skip sold/skipped Early & Core items once a Late step is owned and point to Harpoon (939): {:?}",
        late_sold.steps
    );

    // When all Late steps (Assault Cuirass + Harpoon) are owned, NEXT must be None even if Magic Wand (Early) was sold.
    let late_done = recommend_item_build(
        &repo,
        HeroId(135),
        Role::Offlane,
        Bracket::Ancient,
        &enemies,
        &[ItemId(50), ItemId(116), ItemId(112), ItemId(939)],
        2800,
    )
    .expect("completed late-game build should succeed");
    assert_eq!(
        late_done.next_unowned_index, None,
        "when all Late steps are owned, sold Early items must not trigger NEXT: {:?}",
        late_done.steps
    );
}

#[test]
fn recommend_item_build_keeps_manta_eligible_after_out_of_order_abyssal_and_supports_early_aghs_brown_boots_turbo()
 {
    use crate::domain::{Bracket, ItemId, ItemPhase};
    use crate::math::{is_item_owned_or_upgraded, recommend_item_build};

    let enemies = [None; 5];

    // 1. Out-of-order Anti-Mage: Yasha (170) + Abyssal Blade (208, Late) bought at 26:00 (1560s).
    // Skull Basher (143) must be satisfied while Manta Style (147) remains NEXT instead of Skadi (160).
    let am_repo = MockItemRepo {
        catalog: vec![
            catalog_entry(63, "Power Treads", 1400, &[29, 25, 17], false, false),
            catalog_entry(36, "Magic Wand", 450, &[], false, false),
            catalog_entry(145, "Battle Fury", 4100, &[65, 69], false, false),
            catalog_entry(170, "Yasha", 2100, &[], false, false),
            catalog_entry(147, "Manta Style", 4650, &[170, 24], false, false),
            catalog_entry(143, "Skull Basher", 2875, &[21], false, false),
            catalog_entry(160, "Eye of Skadi", 5300, &[24], false, false),
            catalog_entry(208, "Abyssal Blade", 6150, &[143, 236], false, false),
        ],
        stats: vec![
            item_stat(63, ItemPhase::Early, 6.5, 1400, 740),
            item_stat(36, ItemPhase::Early, 5.5, 950, 500),
            item_stat(145, ItemPhase::Core, 14.5, 1350, 735),
            item_stat(147, ItemPhase::Core, 21.5, 1300, 725),
            item_stat(143, ItemPhase::Core, 25.0, 680, 380),
            item_stat(160, ItemPhase::Late, 28.5, 780, 445),
            item_stat(208, ItemPhase::Late, 37.0, 620, 365),
        ],
    };
    let am_owned = [ItemId(63), ItemId(145), ItemId(170), ItemId(208)];
    let am_build = recommend_item_build(
        &am_repo,
        HeroId(1),
        Role::Carry,
        Bracket::Legend,
        &enemies,
        &am_owned,
        1560,
    )
    .expect("Anti-Mage out-of-order build should succeed");
    assert!(is_item_owned_or_upgraded(&am_repo, ItemId(143), &am_owned));
    let manta = am_build
        .steps
        .iter()
        .find(|s| s.item_id == ItemId(147))
        .expect("Manta Style step must be present");
    assert_eq!(manta.owned_components, 1);
    assert_eq!(
        am_build
            .next_unowned_index
            .map(|i| am_build.steps[i].item_id),
        Some(ItemId(147)),
        "Manta Style (147) with Yasha in inventory must remain NEXT after early Abyssal Blade (208): {:?}",
        am_build.steps
    );

    // 2. Witch Doctor early Aghanim's Scepter (108, sole Late item) at 22:00 (1320s):
    // NEXT must stay on Glimmer Cape (254) instead of returning None.
    let wd_repo = MockItemRepo {
        catalog: vec![
            catalog_entry(214, "Tranquil Boots", 900, &[29], false, false),
            catalog_entry(36, "Magic Wand", 450, &[], false, false),
            catalog_entry(254, "Glimmer Cape", 2150, &[], false, false),
            catalog_entry(102, "Force Staff", 2200, &[], false, false),
            catalog_entry(108, "Aghanim's Scepter", 4200, &[], false, false),
        ],
        stats: vec![
            item_stat(214, ItemPhase::Early, 7.5, 1120, 590),
            item_stat(36, ItemPhase::Early, 6.5, 1050, 550),
            item_stat(254, ItemPhase::Core, 17.5, 1020, 555),
            item_stat(102, ItemPhase::Core, 22.0, 940, 510),
            item_stat(108, ItemPhase::Late, 31.0, 540, 305),
        ],
    };
    let wd_build = recommend_item_build(
        &wd_repo,
        HeroId(30),
        Role::HardSupport,
        Bracket::Legend,
        &enemies,
        &[ItemId(214), ItemId(108)],
        1320,
    )
    .expect("Witch Doctor early Aghs build should succeed");
    assert_eq!(
        wd_build
            .next_unowned_index
            .map(|i| wd_build.steps[i].item_id),
        Some(ItemId(254)),
        "sole Late item (Aghs) bought early must not hide NEXT from pending Core Glimmer Cape: {:?}",
        wd_build.steps
    );

    // 3. Brown Boots (29) alone in mid-game must not pin NEXT to Phase Boots when skipping toward Boots of Travel,
    // whereas owning a specific Phase component (Blades of Attack, id 2) keeps Phase Boots active as NEXT.
    let boots_repo = MockItemRepo {
        catalog: vec![
            catalog_entry(29, "Boots of Speed", 500, &[], false, false),
            catalog_entry(2, "Blades of Attack", 450, &[], false, false),
            catalog_entry(4, "Chainmail", 550, &[], false, false),
            catalog_entry(50, "Phase Boots", 1450, &[29, 4, 2], false, false),
            catalog_entry(1, "Blink Dagger", 2250, &[], false, false),
            catalog_entry(48, "Boots of Travel", 2500, &[29], false, false),
        ],
        stats: vec![
            item_stat(50, ItemPhase::Early, 7.0, 1800, 960),
            item_stat(1, ItemPhase::Core, 14.0, 1700, 920),
            item_stat(48, ItemPhase::Late, 25.0, 900, 510),
        ],
    };
    let brown_boots_skip = recommend_item_build(
        &boots_repo,
        HeroId(2),
        Role::Offlane,
        Bracket::Legend,
        &enemies,
        &[ItemId(29), ItemId(1)],
        1440,
    )
    .expect("brown boots skip build should succeed");
    assert_eq!(
        brown_boots_skip
            .next_unowned_index
            .map(|i| brown_boots_skip.steps[i].item_id),
        Some(ItemId(48)),
        "generic Boots of Speed (29) past Early window with Core owned must advance NEXT toward Boots of Travel: {:?}",
        brown_boots_skip.steps
    );
    let specific_comp_keep = recommend_item_build(
        &boots_repo,
        HeroId(2),
        Role::Offlane,
        Bracket::Legend,
        &enemies,
        &[ItemId(29), ItemId(2), ItemId(1)],
        1440,
    )
    .expect("specific boot component build should succeed");
    assert_eq!(
        specific_comp_keep
            .next_unowned_index
            .map(|i| specific_comp_keep.steps[i].item_id),
        Some(ItemId(50)),
        "holding specific Phase Boots component (Blades of Attack 2) must keep Phase Boots as NEXT: {:?}",
        specific_comp_keep.steps
    );

    // 4. Turbo-paced 5-slotted inventory at 15:00 (900s): owning BKB (Core) + AC (Late) + Heart (Late)
    // skips sold Magic Wand (Early) & Echo Sabre (Core) purely via inventory saturation.
    let turbo_repo = MockItemRepo {
        catalog: vec![
            catalog_entry(36, "Magic Wand", 450, &[], false, false),
            catalog_entry(252, "Echo Sabre", 2700, &[21, 3, 57], false, false),
            catalog_entry(116, "Black King Bar", 4050, &[], false, false),
            catalog_entry(112, "Assault Cuirass", 5125, &[], false, false),
            catalog_entry(114, "Heart of Tarrasque", 5100, &[], false, false),
            catalog_entry(939, "Harpoon", 4700, &[252, 236], false, false),
        ],
        stats: vec![
            item_stat(36, ItemPhase::Early, 4.0, 2000, 1080),
            item_stat(252, ItemPhase::Core, 14.0, 1800, 970),
            item_stat(116, ItemPhase::Core, 22.0, 1900, 1040),
            item_stat(112, ItemPhase::Late, 32.0, 1200, 680),
            item_stat(114, ItemPhase::Late, 35.0, 1100, 620),
            item_stat(939, ItemPhase::Late, 38.0, 1000, 560),
        ],
    };
    let turbo_build = recommend_item_build(
        &turbo_repo,
        HeroId(135),
        Role::Offlane,
        Bracket::Legend,
        &enemies,
        &[ItemId(116), ItemId(112), ItemId(114)],
        900,
    )
    .expect("Turbo-paced build should succeed");
    assert_eq!(
        turbo_build
            .next_unowned_index
            .map(|i| turbo_build.steps[i].item_id),
        Some(ItemId(939)),
        "Turbo late inventory (2+ Late items at 15:00) must skip sold Wand & Echo Sabre and point NEXT to Harpoon: {:?}",
        turbo_build.steps
    );
}

#[test]
fn recommend_item_build_keeps_obsolete_core_skipped_after_final_late_purchase() {
    use crate::domain::{Bracket, ItemId, ItemPhase};
    use crate::math::recommend_item_build;

    let enemies = [None; 5];

    // 1. Late-game Anti-Mage-like inventory at 54:00 (3240s) without Yasha:
    // before buying the final Late item (Eye of Skadi 160), Manta Style (147) is skipped
    // and NEXT is Skadi; after buying Skadi, NEXT must become None instead of reverting to Manta.
    let am_repo = MockItemRepo {
        catalog: vec![
            catalog_entry(63, "Power Treads", 1400, &[29, 25, 17], false, false),
            catalog_entry(145, "Battle Fury", 4100, &[65, 69], false, false),
            catalog_entry(170, "Yasha", 2100, &[], false, false),
            catalog_entry(147, "Manta Style", 4650, &[170, 24], false, false),
            catalog_entry(143, "Skull Basher", 2875, &[21], false, false),
            catalog_entry(160, "Eye of Skadi", 5300, &[24], false, false),
            catalog_entry(139, "Butterfly", 4975, &[52], false, false),
            catalog_entry(208, "Abyssal Blade", 6150, &[143, 236], false, false),
        ],
        stats: vec![
            item_stat(63, ItemPhase::Early, 6.5, 1400, 740),
            item_stat(145, ItemPhase::Core, 14.5, 1350, 735),
            item_stat(147, ItemPhase::Core, 21.5, 1300, 725),
            item_stat(160, ItemPhase::Late, 28.5, 780, 445),
            item_stat(139, ItemPhase::Late, 29.5, 740, 430),
            item_stat(208, ItemPhase::Late, 37.0, 620, 365),
        ],
    };

    let before_skadi = recommend_item_build(
        &am_repo,
        HeroId(1),
        Role::Carry,
        Bracket::Legend,
        &enemies,
        &[ItemId(63), ItemId(145), ItemId(208), ItemId(139)],
        3240,
    )
    .expect("pre-Skadi late build should succeed");
    assert_eq!(
        before_skadi
            .next_unowned_index
            .map(|i| before_skadi.steps[i].item_id),
        Some(ItemId(160)),
        "before buying the final Late item (Skadi), NEXT must be Eye of Skadi (160): {:?}",
        before_skadi.steps
    );

    let after_skadi = recommend_item_build(
        &am_repo,
        HeroId(1),
        Role::Carry,
        Bracket::Legend,
        &enemies,
        &[
            ItemId(63),
            ItemId(145),
            ItemId(208),
            ItemId(139),
            ItemId(160),
        ],
        3240,
    )
    .expect("post-Skadi late build should succeed");
    assert_eq!(
        after_skadi.next_unowned_index, None,
        "after buying the final Late item (Skadi), NEXT must become None instead of reverting to skipped Manta Style (147): {:?}",
        after_skadi.steps
    );

    let with_yasha = recommend_item_build(
        &am_repo,
        HeroId(1),
        Role::Carry,
        Bracket::Legend,
        &enemies,
        &[
            ItemId(63),
            ItemId(145),
            ItemId(208),
            ItemId(139),
            ItemId(160),
            ItemId(170),
        ],
        3240,
    )
    .expect("in-progress Yasha build should succeed");
    assert_eq!(
        with_yasha
            .next_unowned_index
            .map(|i| with_yasha.steps[i].item_id),
        Some(ItemId(147)),
        "holding Yasha (170) keeps in-progress Manta Style (147) eligible as NEXT even when all Late items are owned: {:?}",
        with_yasha.steps
    );

    // 2. Sparse build without any Late items: completing all Core items at 25:00 (1500s)
    // must keep skipped Early Wand (36) obsolete so NEXT becomes None.
    let sparse_no_late_repo = MockItemRepo {
        catalog: vec![
            catalog_entry(36, "Magic Wand", 450, &[], false, false),
            catalog_entry(252, "Echo Sabre", 2700, &[21, 3, 57], false, false),
            catalog_entry(116, "Black King Bar", 4050, &[], false, false),
        ],
        stats: vec![
            item_stat(36, ItemPhase::Early, 4.0, 2000, 1080),
            item_stat(252, ItemPhase::Core, 14.0, 1800, 970),
            item_stat(116, ItemPhase::Core, 22.0, 1900, 1040),
        ],
    };
    let sparse_complete = recommend_item_build(
        &sparse_no_late_repo,
        HeroId(135),
        Role::Offlane,
        Bracket::Legend,
        &enemies,
        &[ItemId(252), ItemId(116)],
        1500,
    )
    .expect("sparse no-late complete build should succeed");
    assert_eq!(
        sparse_complete.next_unowned_index, None,
        "completing all Core items in a build with no Late items must keep skipped Early Wand obsolete: {:?}",
        sparse_complete.steps
    );
}

#[test]
fn recommend_item_build_counts_each_distinct_owned_item_once_for_phase_progression() {
    use crate::domain::{Bracket, ItemId, ItemPhase};
    use crate::math::{is_item_owned_or_upgraded, recommend_item_build};

    let enemies = [None; 5];

    // 1. PA at 27:00 (1620s) with Skull Basher (143) & Abyssal Blade (208) both labeled Late:
    // upgrading Basher -> Abyssal satisfies both steps via recipe, yet Abyssal is only ONE
    // held Late item so BKB (116) must stay NEXT; owning Abyssal + Satanic (2 held Late items)
    // reaches the two-item threshold and advances NEXT to Butterfly (139).
    let pa_repo = MockItemRepo {
        catalog: vec![
            catalog_entry(63, "Power Treads", 1400, &[29, 25, 17], false, false),
            catalog_entry(145, "Battle Fury", 4100, &[65, 69], false, false),
            catalog_entry(116, "Black King Bar", 4050, &[21, 8], false, false),
            catalog_entry(143, "Skull Basher", 2875, &[21], false, false),
            catalog_entry(208, "Abyssal Blade", 6150, &[143, 236], false, false),
            catalog_entry(156, "Satanic", 5050, &[15, 53], false, false),
            catalog_entry(139, "Butterfly", 4975, &[52], false, false),
        ],
        stats: vec![
            item_stat(63, ItemPhase::Early, 7.0, 1500, 800),
            item_stat(145, ItemPhase::Core, 15.0, 1450, 780),
            item_stat(116, ItemPhase::Core, 23.0, 1400, 760),
            item_stat(143, ItemPhase::Late, 26.0, 1200, 660),
            item_stat(208, ItemPhase::Late, 30.0, 1150, 650),
            item_stat(156, ItemPhase::Late, 34.0, 1050, 600),
            item_stat(139, ItemPhase::Late, 38.0, 950, 550),
        ],
    };

    let pa_basher = recommend_item_build(
        &pa_repo,
        HeroId(44),
        Role::Carry,
        Bracket::Legend,
        &enemies,
        &[ItemId(63), ItemId(145), ItemId(143)],
        1620,
    )
    .expect("PA Basher build should succeed");
    assert_eq!(
        pa_basher
            .next_unowned_index
            .map(|i| pa_basher.steps[i].item_id),
        Some(ItemId(116)),
        "before upgrading Basher, PA NEXT must point to BKB (116): {:?}",
        pa_basher.steps
    );

    let pa_abyssal = recommend_item_build(
        &pa_repo,
        HeroId(44),
        Role::Carry,
        Bracket::Legend,
        &enemies,
        &[ItemId(63), ItemId(145), ItemId(208)],
        1620,
    )
    .expect("PA Abyssal build should succeed");
    let pa_basher_step = pa_abyssal
        .steps
        .iter()
        .find(|s| s.item_id == ItemId(143))
        .expect("Skull Basher step must be present");
    assert!(
        pa_basher_step.owned,
        "Skull Basher (143) must stay satisfied via Abyssal Blade (208): {:?}",
        pa_abyssal.steps
    );
    assert_eq!(
        pa_abyssal
            .next_unowned_index
            .map(|i| pa_abyssal.steps[i].item_id),
        Some(ItemId(116)),
        "upgrading Basher -> Abyssal must count as 1 held Late item and keep BKB (116) as NEXT: {:?}",
        pa_abyssal.steps
    );

    let pa_two_late = recommend_item_build(
        &pa_repo,
        HeroId(44),
        Role::Carry,
        Bracket::Legend,
        &enemies,
        &[ItemId(63), ItemId(145), ItemId(208), ItemId(156)],
        1620,
    )
    .expect("PA two independent Late items build should succeed");
    assert_eq!(
        pa_two_late
            .next_unowned_index
            .map(|i| pa_two_late.steps[i].item_id),
        Some(ItemId(139)),
        "owning Abyssal Blade + Satanic (2 independent Late items) must skip BKB and point NEXT to Butterfly (139): {:?}",
        pa_two_late.steps
    );

    // 2. Transitive 3-tier upgrade chain on `owned_core_or_late`:
    // owning only top tier 9003 satisfies 9001 (Core), 9002 (Core), and 9003 (Late), yet counts as
    // 1 held item so Phase Boots (50, Early, 7.0m) at 18:00 (1080s) remains NEXT.
    let chain_core_repo = MockItemRepo {
        catalog: vec![
            catalog_entry(50, "Phase Boots", 1450, &[29, 4, 2], false, false),
            catalog_entry(9001, "Tier 1 Core", 2000, &[], false, false),
            catalog_entry(9002, "Tier 2 Core", 4000, &[9001], false, false),
            catalog_entry(9003, "Tier 3 Late", 6000, &[9002], false, false),
        ],
        stats: vec![
            item_stat(50, ItemPhase::Early, 7.0, 1500, 800),
            item_stat(9001, ItemPhase::Core, 14.0, 1400, 760),
            item_stat(9002, ItemPhase::Core, 20.0, 1300, 715),
            item_stat(9003, ItemPhase::Late, 28.0, 1200, 680),
        ],
    };
    let chain_core_build = recommend_item_build(
        &chain_core_repo,
        HeroId(2),
        Role::Offlane,
        Bracket::Legend,
        &enemies,
        &[ItemId(9003)],
        1080,
    )
    .expect("transitive Core/Late chain build should succeed");
    assert!(
        [9001, 9002, 9003].iter().all(|&id| chain_core_build
            .steps
            .iter()
            .any(|s| s.item_id == ItemId(id) && s.owned)),
        "all 3 transitive chain steps must be marked owned: {:?}",
        chain_core_build.steps
    );
    assert_eq!(
        chain_core_build
            .next_unowned_index
            .map(|i| chain_core_build.steps[i].item_id),
        Some(ItemId(50)),
        "1 held top-tier upgrade (9003) satisfying 3 steps must count once and keep Phase Boots (50) as NEXT at 18:00: {:?}",
        chain_core_build.steps
    );

    // 3. Transitive 3-tier upgrade chain on `owned_late`:
    // owning only 9103 satisfies 9101, 9102, 9103 (all Late) yet counts once so BKB (116) stays NEXT;
    // adding independent Satanic (156) yields 2 distinct Late items and advances NEXT to None.
    let chain_late_repo = MockItemRepo {
        catalog: vec![
            catalog_entry(116, "Black King Bar", 4050, &[], false, false),
            catalog_entry(9101, "Late Tier 1", 2500, &[], false, false),
            catalog_entry(9102, "Late Tier 2", 4500, &[9101], false, false),
            catalog_entry(9103, "Late Tier 3", 6500, &[9102], false, false),
            catalog_entry(156, "Satanic", 5050, &[], false, false),
        ],
        stats: vec![
            item_stat(116, ItemPhase::Core, 23.0, 1500, 820),
            item_stat(9101, ItemPhase::Late, 26.0, 1400, 780),
            item_stat(9102, ItemPhase::Late, 30.0, 1300, 740),
            item_stat(9103, ItemPhase::Late, 34.0, 1200, 700),
            item_stat(156, ItemPhase::Late, 38.0, 1100, 645),
        ],
    };
    let chain_late_one = recommend_item_build(
        &chain_late_repo,
        HeroId(44),
        Role::Carry,
        Bracket::Legend,
        &enemies,
        &[ItemId(9103)],
        1620,
    )
    .expect("transitive Late chain single-item build should succeed");
    assert!(
        [9101, 9102, 9103].iter().all(|&id| chain_late_one
            .steps
            .iter()
            .any(|s| s.item_id == ItemId(id) && s.owned)),
        "all 3 transitive Late chain steps must be marked owned: {:?}",
        chain_late_one.steps
    );
    assert_eq!(
        chain_late_one
            .next_unowned_index
            .map(|i| chain_late_one.steps[i].item_id),
        Some(ItemId(116)),
        "1 held top-tier Late upgrade (9103) must count once and keep BKB (116) as NEXT: {:?}",
        chain_late_one.steps
    );

    let chain_late_two = recommend_item_build(
        &chain_late_repo,
        HeroId(44),
        Role::Carry,
        Bracket::Legend,
        &enemies,
        &[ItemId(9103), ItemId(156)],
        1620,
    )
    .expect("transitive Late chain two-item build should succeed");
    assert_eq!(
        chain_late_two.next_unowned_index, None,
        "2 distinct held Late items (9103 + Satanic 156) must advance past BKB to None: {:?}",
        chain_late_two.steps
    );

    // 4. Sabatons of Mordiggian (1953) acts as Late boots (satisfies Phase 50, Armlet 151, AND Treads 63)
    // and contributes only once to progression when satisfying multiple steps.
    let sabatons_repo = MockItemRepo {
        catalog: vec![
            catalog_entry(50, "Phase Boots", 1450, &[29, 4, 2], false, false),
            catalog_entry(63, "Power Treads", 1400, &[29, 25, 17], false, false),
            catalog_entry(151, "Armlet of Mordiggian", 2500, &[6, 25, 2], false, false),
            catalog_entry(116, "Black King Bar", 4050, &[], false, false),
            catalog_entry(
                1953,
                "Sabatons of Mordiggian",
                5950,
                &[50, 151],
                false,
                false,
            ),
            catalog_entry(112, "Assault Cuirass", 5125, &[], false, false),
        ],
        stats: vec![
            item_stat(63, ItemPhase::Early, 6.5, 1500, 800),
            item_stat(151, ItemPhase::Core, 15.0, 1450, 780),
            item_stat(116, ItemPhase::Core, 22.0, 1400, 760),
            item_stat(1953, ItemPhase::Late, 29.0, 1200, 680),
            item_stat(112, ItemPhase::Late, 34.0, 1100, 630),
        ],
    };
    let sabatons_owned = [ItemId(1953)];
    assert!(
        is_item_owned_or_upgraded(&sabatons_repo, ItemId(50), &sabatons_owned),
        "Sabatons of Mordiggian (1953) must satisfy recipe prerequisite Phase Boots (50)"
    );
    assert!(
        is_item_owned_or_upgraded(&sabatons_repo, ItemId(151), &sabatons_owned),
        "Sabatons of Mordiggian (1953) must satisfy recipe prerequisite Armlet (151)"
    );
    assert!(
        is_item_owned_or_upgraded(&sabatons_repo, ItemId(63), &sabatons_owned),
        "Sabatons of Mordiggian (1953) as Late boots must supersede early Power Treads (63)"
    );

    let sabatons_build = recommend_item_build(
        &sabatons_repo,
        HeroId(81),
        Role::Carry,
        Bracket::Legend,
        &enemies,
        &sabatons_owned,
        1440,
    )
    .expect("Sabatons of Mordiggian build should succeed");
    assert!(
        [63, 151, 1953].iter().all(|&id| sabatons_build
            .steps
            .iter()
            .any(|s| s.item_id == ItemId(id) && s.owned)),
        "Sabatons (1953) must mark Treads (63), Armlet (151), and Sabatons (1953) satisfied: {:?}",
        sabatons_build.steps
    );
    assert_eq!(
        sabatons_build
            .next_unowned_index
            .map(|i| sabatons_build.steps[i].item_id),
        Some(ItemId(116)),
        "Sabatons (1953) alone must count as 1 Late item and keep BKB (116) as NEXT at 24:00: {:?}",
        sabatons_build.steps
    );
}
