//! Late-item fallbacks of builds with few samples.

#[test]
fn sparse_role_stratz_build_backfills_late_items_preserving_role_early_core_and_late_priority() {
    use crate::item_repo::SeededItemMetaRepository;
    use truesight_core::domain::{Bracket, HeroId, HeroItemStat, ItemId, ItemPhase, Role};
    use truesight_core::math::recommend_item_build;

    let stat =
        |item_id: u16, phase: ItemPhase, avg_time_mins: f32, mc: u32, wc: u32| HeroItemStat {
            item_id: ItemId(item_id),
            phase,
            avg_time_mins,
            match_count: mc,
            win_count: wc,
        };
    let is_non_boot =
        |id: ItemId| !matches!(id.0, 29 | 48 | 50 | 63 | 180 | 214 | 220 | 231 | 931 | 1953);

    // 1. Monkey King Pos 2 (Mid) in Legend with sparse role stats:
    // Treads (Early), Echo Sabre (Core), BKB (sole non-boot Late), and Boots of Travel (boot Late).
    // Must backfill missing non-boot Late items from unroled MK Legend stats while keeping
    // Mid Echo Sabre (252) and excluding unroled Carry Battle Fury (145).
    let mut repo = SeededItemMetaRepository::new();
    repo.custom_hero_stats.push((
        HeroId(114),
        Some(Role::Mid),
        Some(Bracket::Legend),
        vec![
            stat(63, ItemPhase::Early, 6.5, 10876, 5650),
            stat(252, ItemPhase::Core, 15.5, 7500, 3950),
            stat(116, ItemPhase::Late, 25.0, 8768, 4650),
            stat(48, ItemPhase::Late, 28.0, 1200, 620),
        ],
    ));
    repo.custom_hero_stats.push((
        HeroId(114),
        None,
        Some(Bracket::Legend),
        vec![
            stat(63, ItemPhase::Early, 6.5, 50000, 26000),
            stat(145, ItemPhase::Core, 15.0, 45000, 23500),
            stat(116, ItemPhase::Late, 24.5, 42000, 22500),
            stat(160, ItemPhase::Late, 29.0, 38000, 21000),
            stat(108, ItemPhase::Late, 27.0, 34000, 19000),
            stat(139, ItemPhase::Late, 33.0, 28000, 16000),
            stat(156, ItemPhase::Late, 37.0, 22000, 12500),
        ],
    ));

    let mk_mid_build = recommend_item_build(
        &repo,
        HeroId(114),
        Role::Mid,
        Bracket::Legend,
        &[None; 5],
        &[],
        0,
    )
    .expect("MK Mid build recommendation should succeed");
    assert!(
        mk_mid_build
            .steps
            .iter()
            .any(|s| s.item_id == ItemId(252) && s.phase == ItemPhase::Core),
        "recommended Mid build must keep Echo Sabre (252) Core: {:?}",
        mk_mid_build.steps
    );
    assert!(
        !mk_mid_build.steps.iter().any(
            |s| s.item_id == ItemId(145) || s.variants.iter().any(|v| v.item_id == ItemId(145))
        ),
        "recommended Mid build must NOT contain unroled Battle Fury (145): {:?}",
        mk_mid_build.steps
    );
    let non_boot_late_steps = mk_mid_build
        .steps
        .iter()
        .filter(|s| s.phase == ItemPhase::Late && is_non_boot(s.item_id))
        .count();
    assert!(
        non_boot_late_steps >= 3 && mk_mid_build.steps.iter().any(|s| s.item_id == ItemId(116)),
        "sparse MK Mid build must surface >= 3 non-boot Late steps including BKB (116): {:?}",
        mk_mid_build.steps
    );

    // 2. Embedded fallback when no unroled custom entry exists:
    let mut embedded_fb_repo = SeededItemMetaRepository::new();
    embedded_fb_repo.custom_hero_stats.push((
        HeroId(1),
        Some(Role::Offlane),
        Some(Bracket::Legend),
        vec![
            stat(63, ItemPhase::Early, 7.0, 1200, 620),
            stat(125, ItemPhase::Early, 9.0, 900, 460),
            stat(116, ItemPhase::Late, 26.0, 1000, 520),
        ],
    ));
    let embedded_fb_build = recommend_item_build(
        &embedded_fb_repo,
        HeroId(1),
        Role::Offlane,
        Bracket::Legend,
        &[None; 5],
        &[],
        0,
    )
    .expect("embedded fallback for sparse role build should succeed");
    let embedded_fb_non_boot_late = embedded_fb_build
        .steps
        .iter()
        .filter(|s| s.phase == ItemPhase::Late && is_non_boot(s.item_id))
        .count();
    assert!(
        embedded_fb_non_boot_late >= 2,
        "sparse role with no unroled custom entry must backfill Late items from embedded hero stats: {:?}",
        embedded_fb_build.steps
    );

    // 3. Non-sparse role (>= 2 surviving non-boot Late items) must NOT merge unroled Late items:
    let mut non_sparse_repo = SeededItemMetaRepository::new();
    non_sparse_repo.custom_hero_stats.push((
        HeroId(114),
        Some(Role::Mid),
        Some(Bracket::Legend),
        vec![
            stat(63, ItemPhase::Early, 6.5, 10876, 5650),
            stat(252, ItemPhase::Core, 15.5, 7500, 3950),
            stat(116, ItemPhase::Late, 25.0, 8768, 4650),
            stat(160, ItemPhase::Late, 29.0, 3200, 1800),
        ],
    ));
    non_sparse_repo.custom_hero_stats.push((
        HeroId(114),
        None,
        Some(Bracket::Legend),
        vec![
            stat(116, ItemPhase::Late, 24.5, 42000, 22500),
            stat(160, ItemPhase::Late, 29.0, 38000, 21000),
            stat(139, ItemPhase::Late, 33.0, 28000, 16000),
            stat(156, ItemPhase::Late, 37.0, 22000, 12500),
        ],
    ));
    let non_sparse_build = recommend_item_build(
        &non_sparse_repo,
        HeroId(114),
        Role::Mid,
        Bracket::Legend,
        &[None; 5],
        &[],
        0,
    )
    .expect("non-sparse role build should succeed");
    assert!(
        !non_sparse_build.steps.iter().any(|s| {
            matches!(s.item_id.0, 139 | 156)
                || s.variants.iter().any(|v| matches!(v.item_id.0, 139 | 156))
        }),
        "non-sparse role with >= 2 surviving non-boot Late items must NOT merge unroled Late items: {:?}",
        non_sparse_build.steps
    );
}

#[test]
fn sparse_role_backfill_handles_exhausted_tier_low_sample_noise_and_preserves_role_steps() {
    use crate::item_repo::SeededItemMetaRepository;
    use truesight_core::domain::{Bracket, HeroId, HeroItemStat, ItemId, ItemPhase, Role};
    use truesight_core::math::recommend_item_build;

    let stat =
        |item_id: u16, phase: ItemPhase, avg_time_mins: f32, mc: u32, wc: u32| HeroItemStat {
            item_id: ItemId(item_id),
            phase,
            avg_time_mins,
            match_count: mc,
            win_count: wc,
        };

    // 1. Exhausted higher-priority tier (P2 #1):
    // Unroled same-bracket STRATZ only has BKB (already in Mid build); must continue to
    // unbracketed OpenDota entry containing Butterfly (139) and Eye of Skadi (160).
    let mut exhausted_repo = SeededItemMetaRepository::new();
    exhausted_repo.custom_hero_stats.push((
        HeroId(114),
        Some(Role::Mid),
        Some(Bracket::Legend),
        vec![
            stat(63, ItemPhase::Early, 6.5, 1200, 620),
            stat(252, ItemPhase::Core, 15.5, 900, 480),
            stat(116, ItemPhase::Late, 26.0, 1000, 520),
        ],
    ));
    exhausted_repo.custom_hero_stats.push((
        HeroId(114),
        None,
        Some(Bracket::Legend),
        vec![stat(116, ItemPhase::Late, 25.5, 42000, 22500)],
    ));
    exhausted_repo.custom_hero_stats.push((
        HeroId(114),
        None,
        None,
        vec![
            stat(139, ItemPhase::Late, 33.0, 28000, 15900),
            stat(160, ItemPhase::Late, 29.0, 34000, 19000),
        ],
    ));
    let exhausted_build = recommend_item_build(
        &exhausted_repo,
        HeroId(114),
        Role::Mid,
        Bracket::Legend,
        &[None; 5],
        &[],
        0,
    )
    .expect("exhausted-tier backfill build should succeed");
    assert!(
        [116, 139, 160].iter().all(|&id| exhausted_build
            .steps
            .iter()
            .any(|s| s.item_id == ItemId(id))),
        "must continue past duplicate-only unroled STRATZ tier into OpenDota (BKB 116, Butterfly 139, Skadi 160): {:?}",
        exhausted_build.steps
    );

    // 2. Low-sample noise filtered by recommender (P2 #2):
    // BKB (1000 matches) + Satanic (1 match) must still trigger backfill because Satanic is
    // dropped by min_mc, surfacing Butterfly (139) and Skadi (160) while excluding Satanic (156).
    let mut noise_repo = SeededItemMetaRepository::new();
    noise_repo.custom_hero_stats.push((
        HeroId(114),
        Some(Role::Mid),
        Some(Bracket::Legend),
        vec![
            stat(63, ItemPhase::Early, 6.5, 1200, 620),
            stat(252, ItemPhase::Core, 15.5, 900, 480),
            stat(116, ItemPhase::Late, 26.0, 1000, 520),
            stat(156, ItemPhase::Late, 37.0, 1, 1),
        ],
    ));
    noise_repo.custom_hero_stats.push((
        HeroId(114),
        None,
        Some(Bracket::Legend),
        vec![
            stat(139, ItemPhase::Late, 33.0, 28000, 15900),
            stat(160, ItemPhase::Late, 29.0, 34000, 19000),
        ],
    ));
    let noise_build = recommend_item_build(
        &noise_repo,
        HeroId(114),
        Role::Mid,
        Bracket::Legend,
        &[None; 5],
        &[],
        0,
    )
    .expect("low-sample sparse role build should succeed");
    assert!(
        !noise_build.steps.iter().any(|s| s.item_id == ItemId(156)),
        "1-match Satanic noise row must be filtered out: {:?}",
        noise_build.steps
    );
    assert!(
        [116, 139, 160]
            .iter()
            .all(|&id| noise_build.steps.iter().any(|s| s.item_id == ItemId(id))),
        "backfill must trigger after 1-match Satanic is dropped, surfacing BKB, Butterfly, Skadi: {:?}",
        noise_build.steps
    );

    // 3. Preserve role BKB (50% WR at 26m) as primary against higher-WR fallback Aghanim's Scepter (54% WR at 25.5m) (P2 #3a):
    let mut bkb_preserve_repo = SeededItemMetaRepository::new();
    bkb_preserve_repo.custom_hero_stats.push((
        HeroId(114),
        Some(Role::Mid),
        Some(Bracket::Legend),
        vec![
            stat(63, ItemPhase::Early, 6.5, 1200, 620),
            stat(252, ItemPhase::Core, 15.5, 900, 480),
            stat(116, ItemPhase::Late, 26.0, 1000, 500),
        ],
    ));
    bkb_preserve_repo.custom_hero_stats.push((
        HeroId(114),
        None,
        Some(Bracket::Legend),
        vec![
            stat(108, ItemPhase::Late, 25.5, 40000, 21600),
            stat(160, ItemPhase::Late, 29.0, 30000, 16500),
        ],
    ));
    let bkb_preserve_build = recommend_item_build(
        &bkb_preserve_repo,
        HeroId(114),
        Role::Mid,
        Bracket::Legend,
        &[None; 5],
        &[],
        0,
    )
    .expect("role BKB preservation build should succeed");
    assert!(
        bkb_preserve_build
            .steps
            .iter()
            .any(|s| s.item_id == ItemId(116) && s.phase == ItemPhase::Late),
        "role-specific BKB (116) must stay a primary Late step and NOT be demoted by higher-WR fallback Scepter: {:?}",
        bkb_preserve_build.steps
    );
    assert!(
        bkb_preserve_build
            .steps
            .iter()
            .any(|s| s.item_id == ItemId(108))
            && bkb_preserve_build
                .steps
                .iter()
                .any(|s| s.item_id == ItemId(160)),
        "fallback Scepter (108) and Skadi (160) should fill remaining Late gaps: {:?}",
        bkb_preserve_build.steps
    );

    // 4. Preserve role Yasha (Core at 22m) against nearby fallback Manta Style (Late at 25m) (P2 #3b):
    let mut yasha_preserve_repo = SeededItemMetaRepository::new();
    yasha_preserve_repo.custom_hero_stats.push((
        HeroId(114),
        Some(Role::Mid),
        Some(Bracket::Legend),
        vec![
            stat(63, ItemPhase::Early, 6.5, 1200, 620),
            stat(170, ItemPhase::Core, 22.0, 1200, 630),
            stat(116, ItemPhase::Late, 26.0, 1000, 520),
        ],
    ));
    yasha_preserve_repo.custom_hero_stats.push((
        HeroId(114),
        None,
        Some(Bracket::Legend),
        vec![
            stat(147, ItemPhase::Late, 25.0, 35000, 19250),
            stat(160, ItemPhase::Late, 29.0, 30000, 16500),
        ],
    ));
    let yasha_preserve_build = recommend_item_build(
        &yasha_preserve_repo,
        HeroId(114),
        Role::Mid,
        Bracket::Legend,
        &[None; 5],
        &[],
        0,
    )
    .expect("role Yasha preservation build should succeed");
    assert!(
        yasha_preserve_build
            .steps
            .iter()
            .any(|s| s.item_id == ItemId(170) && s.phase == ItemPhase::Core),
        "role-specific Yasha (170, Core) must NOT be deleted by nearby fallback Manta Style (147): {:?}",
        yasha_preserve_build.steps
    );
    assert!(
        yasha_preserve_build
            .steps
            .iter()
            .filter(|s| s.phase == ItemPhase::Late)
            .count()
            >= 2,
        "Late phase must still be filled by fallback candidates alongside retained Yasha: {:?}",
        yasha_preserve_build.steps
    );
}

#[test]
fn sparse_role_backfill_rejects_low_sample_tier_noise_and_defers_fallback_blessing() {
    use crate::item_repo::SeededItemMetaRepository;
    use truesight_core::domain::{Bracket, HeroId, HeroItemStat, ItemId, ItemPhase, Role};
    use truesight_core::math::recommend_item_build;

    let stat =
        |item_id: u16, phase: ItemPhase, avg_time_mins: f32, mc: u32, wc: u32| HeroItemStat {
            item_id: ItemId(item_id),
            phase,
            avg_time_mins,
            match_count: mc,
            win_count: wc,
        };

    // 1. P2 #1: STRATZ fallback has duplicate BKB (40,000 matches) + 1-match Satanic (156);
    // OpenDota has Butterfly (139) + Eye of Skadi (160). Removing duplicate BKB must NOT drop
    // the sample floor and let 1-match Satanic block reaching OpenDota.
    let mut noise_repo = SeededItemMetaRepository::new();
    noise_repo.custom_hero_stats.push((
        HeroId(114),
        Some(Role::Mid),
        Some(Bracket::Legend),
        vec![
            stat(63, ItemPhase::Early, 6.5, 1200, 620),
            stat(252, ItemPhase::Core, 15.5, 900, 480),
            stat(116, ItemPhase::Late, 26.0, 1000, 520),
        ],
    ));
    noise_repo.custom_hero_stats.push((
        HeroId(114),
        None,
        Some(Bracket::Legend),
        vec![
            stat(116, ItemPhase::Late, 25.5, 40000, 21200),
            stat(156, ItemPhase::Late, 37.0, 1, 1),
        ],
    ));
    noise_repo.custom_hero_stats.push((
        HeroId(114),
        None,
        None,
        vec![
            stat(139, ItemPhase::Late, 33.0, 400, 224),
            stat(160, ItemPhase::Late, 29.0, 350, 196),
        ],
    ));

    let noise_build = recommend_item_build(
        &noise_repo,
        HeroId(114),
        Role::Mid,
        Bracket::Legend,
        &[None; 5],
        &[],
        0,
    )
    .expect("pre-dedup fallback noise rejection build should succeed");
    assert!(
        !noise_build.steps.iter().any(|s| {
            s.item_id == ItemId(156) || s.variants.iter().any(|v| v.item_id == ItemId(156))
        }),
        "1-match Satanic (156) in duplicate-heavy STRATZ tier must be rejected: {:?}",
        noise_build.steps
    );
    assert!(
        [116, 139, 160]
            .iter()
            .all(|&id| noise_build.steps.iter().any(|s| s.item_id == ItemId(id))),
        "must reject 1-match Satanic and reach OpenDota tier (BKB 116, Butterfly 139, Skadi 160): {:?}",
        noise_build.steps
    );

    // 2. P2 #2: Owned primary Aghanim's Scepter (108) + fallback Aghanim's Blessing (271)
    // and Eye of Skadi (160) in same-bracket STRATZ tier. Unowned Blessing must defer and
    // attach under Scepter variants instead of being discarded or promoted standalone.
    let mut blessing_repo = SeededItemMetaRepository::new();
    blessing_repo.custom_hero_stats.push((
        HeroId(114),
        Some(Role::Mid),
        Some(Bracket::Legend),
        vec![
            stat(63, ItemPhase::Early, 6.5, 1200, 620),
            stat(252, ItemPhase::Core, 15.5, 900, 480),
            stat(108, ItemPhase::Late, 27.0, 1000, 540),
        ],
    ));
    blessing_repo.custom_hero_stats.push((
        HeroId(114),
        None,
        Some(Bracket::Legend),
        vec![
            stat(271, ItemPhase::Late, 38.0, 1200, 720),
            stat(160, ItemPhase::Late, 29.0, 34000, 19000),
        ],
    ));

    let blessing_build = recommend_item_build(
        &blessing_repo,
        HeroId(114),
        Role::Mid,
        Bracket::Legend,
        &[None; 5],
        &[ItemId(108)],
        1620,
    )
    .expect("fallback Blessing deferral build should succeed");
    let scepter_step = blessing_build
        .steps
        .iter()
        .find(|s| s.item_id == ItemId(108))
        .expect("owned Aghanim's Scepter (108) must be present as primary Late step");
    assert!(scepter_step.owned);
    assert!(
        scepter_step
            .variants
            .iter()
            .any(|v| v.item_id == ItemId(271)),
        "fallback Aghanim's Blessing (271) must attach as variant under Scepter (108): {:?}",
        scepter_step.variants
    );
    assert!(
        !blessing_build
            .steps
            .iter()
            .any(|s| s.item_id == ItemId(271)),
        "Aghanim's Blessing (271) must NOT appear as standalone primary step: {:?}",
        blessing_build.steps
    );
    assert!(
        blessing_build
            .steps
            .iter()
            .any(|s| s.item_id == ItemId(160)),
        "Eye of Skadi (160) must fill standalone Late step alongside Scepter (108): {:?}",
        blessing_build.steps
    );
}

#[test]
fn sparse_role_backfill_pairs_blessing_and_scepter_across_tiers() {
    use crate::item_repo::SeededItemMetaRepository;
    use truesight_core::domain::{Bracket, HeroId, HeroItemStat, ItemId, ItemPhase, Role};
    use truesight_core::math::recommend_item_build;

    let stat =
        |item_id: u16, phase: ItemPhase, avg_time_mins: f32, mc: u32, wc: u32| HeroItemStat {
            item_id: ItemId(item_id),
            phase,
            avg_time_mins,
            match_count: mc,
            win_count: wc,
        };

    // 1. Role has 1 Late step (BKB 116); Tier 0 unroled STRATZ has Aghanim's Blessing (271);
    // Tier 1 OpenDota has owned Aghanim's Scepter (108) + Butterfly (139).
    // At 30:00 (1800s) with Scepter (108) in inventory, Blessing must defer under Scepter rather
    // than consuming the second Late slot and stopping before Tier 1.
    let mut one_late_repo = SeededItemMetaRepository::new();
    one_late_repo.custom_hero_stats.push((
        HeroId(114),
        Some(Role::Mid),
        Some(Bracket::Legend),
        vec![
            stat(63, ItemPhase::Early, 6.5, 1200, 620),
            stat(252, ItemPhase::Core, 15.5, 900, 480),
            stat(116, ItemPhase::Late, 26.0, 1000, 520),
        ],
    ));
    one_late_repo.custom_hero_stats.push((
        HeroId(114),
        None,
        Some(Bracket::Legend),
        vec![stat(271, ItemPhase::Late, 38.0, 1200, 720)],
    ));
    one_late_repo.custom_hero_stats.push((
        HeroId(114),
        None,
        None,
        vec![
            stat(108, ItemPhase::Late, 27.0, 400, 224),
            stat(139, ItemPhase::Late, 33.0, 350, 196),
        ],
    ));

    let one_late_build = recommend_item_build(
        &one_late_repo,
        HeroId(114),
        Role::Mid,
        Bracket::Legend,
        &[None; 5],
        &[ItemId(108)],
        1800,
    )
    .expect("cross-tier Blessing deferral build (1 role Late step) should succeed");
    let scepter_one = one_late_build
        .steps
        .iter()
        .find(|s| s.item_id == ItemId(108))
        .expect("owned Scepter (108) from Tier 1 must appear as primary Late step");
    assert!(scepter_one.owned);
    assert!(
        scepter_one
            .variants
            .iter()
            .any(|v| v.item_id == ItemId(271)),
        "Tier 0 Blessing (271) must attach under Tier 1 Scepter (108): {:?}",
        scepter_one.variants
    );
    assert!(
        !one_late_build
            .steps
            .iter()
            .any(|s| s.item_id == ItemId(271)),
        "Blessing (271) must NOT appear as standalone primary Late step: {:?}",
        one_late_build.steps
    );
    assert!(
        one_late_build
            .steps
            .iter()
            .any(|s| s.item_id == ItemId(116))
            && one_late_build
                .steps
                .iter()
                .any(|s| s.item_id == ItemId(139)),
        "BKB (116) and Butterfly (139) must remain primary Late steps: {:?}",
        one_late_build.steps
    );

    // 2. Role has 0 Late steps; same cross-tier setup must surface Scepter (108) and Butterfly (139)
    // as primary Late steps while attaching Blessing (271) under Scepter.
    let mut zero_late_repo = SeededItemMetaRepository::new();
    zero_late_repo.custom_hero_stats.push((
        HeroId(114),
        Some(Role::Mid),
        Some(Bracket::Legend),
        vec![
            stat(63, ItemPhase::Early, 6.5, 1200, 620),
            stat(252, ItemPhase::Core, 15.5, 900, 480),
        ],
    ));
    zero_late_repo.custom_hero_stats.push((
        HeroId(114),
        None,
        Some(Bracket::Legend),
        vec![stat(271, ItemPhase::Late, 38.0, 1200, 720)],
    ));
    zero_late_repo.custom_hero_stats.push((
        HeroId(114),
        None,
        None,
        vec![
            stat(108, ItemPhase::Late, 27.0, 400, 224),
            stat(139, ItemPhase::Late, 33.0, 350, 196),
        ],
    ));

    let zero_late_build = recommend_item_build(
        &zero_late_repo,
        HeroId(114),
        Role::Mid,
        Bracket::Legend,
        &[None; 5],
        &[ItemId(108)],
        1800,
    )
    .expect("cross-tier Blessing deferral build (0 role Late steps) should succeed");
    let scepter_zero = zero_late_build
        .steps
        .iter()
        .find(|s| s.item_id == ItemId(108))
        .expect("owned Scepter (108) from Tier 1 must appear as primary Late step");
    assert!(scepter_zero.owned);
    assert!(
        scepter_zero
            .variants
            .iter()
            .any(|v| v.item_id == ItemId(271)),
        "Tier 0 Blessing (271) must attach under Tier 1 Scepter (108): {:?}",
        scepter_zero.variants
    );
    assert!(
        !zero_late_build
            .steps
            .iter()
            .any(|s| s.item_id == ItemId(271)),
        "Blessing (271) must NOT appear as standalone primary Late step: {:?}",
        zero_late_build.steps
    );
    assert!(
        zero_late_build
            .steps
            .iter()
            .any(|s| s.item_id == ItemId(139)),
        "Butterfly (139) must appear as primary Late step alongside Scepter (108): {:?}",
        zero_late_build.steps
    );

    // 3. Butterfly in Tier 0 STRATZ fills the second Late slot (alongside role BKB), while
    // owned Scepter (108) sits in Tier 1 OpenDota and Blessing (271) is in Tier 0 STRATZ.
    // Owned Scepter from Tier 1 must still be promoted into steps so Blessing attaches under it.
    let mut tier0_bfly_repo = SeededItemMetaRepository::new();
    tier0_bfly_repo.custom_hero_stats.push((
        HeroId(114),
        Some(Role::Mid),
        Some(Bracket::Legend),
        vec![
            stat(63, ItemPhase::Early, 6.5, 1200, 620),
            stat(252, ItemPhase::Core, 15.5, 900, 480),
            stat(116, ItemPhase::Late, 26.0, 1000, 520),
        ],
    ));
    tier0_bfly_repo.custom_hero_stats.push((
        HeroId(114),
        None,
        Some(Bracket::Legend),
        vec![
            stat(271, ItemPhase::Late, 38.0, 1200, 720),
            stat(139, ItemPhase::Late, 33.0, 28000, 15900),
        ],
    ));
    tier0_bfly_repo.custom_hero_stats.push((
        HeroId(114),
        None,
        None,
        vec![stat(108, ItemPhase::Late, 27.0, 400, 224)],
    ));

    let tier0_bfly_build = recommend_item_build(
        &tier0_bfly_repo,
        HeroId(114),
        Role::Mid,
        Bracket::Legend,
        &[None; 5],
        &[ItemId(108)],
        1800,
    )
    .expect("cross-tier Blessing with Tier 0 Butterfly build should succeed");
    let scepter_bfly = tier0_bfly_build
        .steps
        .iter()
        .find(|s| s.item_id == ItemId(108))
        .expect(
            "owned Scepter (108) from Tier 1 must still appear when Tier 0 Butterfly fills quota",
        );
    assert!(scepter_bfly.owned);
    assert!(
        scepter_bfly
            .variants
            .iter()
            .any(|v| v.item_id == ItemId(271)),
        "Blessing (271) must attach under owned Scepter (108) even when Tier 0 Butterfly filled quota: {:?}",
        scepter_bfly.variants
    );
    assert!(
        !tier0_bfly_build
            .steps
            .iter()
            .any(|s| s.item_id == ItemId(271)),
        "Blessing (271) must NOT appear as standalone primary Late step: {:?}",
        tier0_bfly_build.steps
    );
    assert!(
        tier0_bfly_build
            .steps
            .iter()
            .any(|s| s.item_id == ItemId(116))
            && tier0_bfly_build
                .steps
                .iter()
                .any(|s| s.item_id == ItemId(139)),
        "BKB (116) and Butterfly (139) must remain primary Late steps: {:?}",
        tier0_bfly_build.steps
    );
}
