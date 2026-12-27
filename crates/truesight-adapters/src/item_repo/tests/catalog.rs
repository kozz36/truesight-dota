//! Embedded item catalog, icons and lookups.

#[test]
fn counter_trait_table_items_all_exist_in_adapter_catalog() {
    use truesight_core::domain::all_referenced_counter_item_ids;
    use truesight_core::ports::ItemMetaRepository;

    let repo = crate::item_repo::SeededItemMetaRepository::default();
    let referenced = all_referenced_counter_item_ids();
    assert!(
        !referenced.is_empty(),
        "counter_traits.toml must reference at least one counter item"
    );
    for &item_id in referenced {
        let entry = repo.item_catalog(item_id).unwrap_or_else(|| {
            panic!("counter item {item_id:?} missing from SeededItemMetaRepository catalog")
        });
        assert!(
            entry.cost > 0,
            "counter item {item_id:?} ({}) must have cost > 0",
            entry.slug
        );
        assert!(
            !entry.is_recipe,
            "counter item {item_id:?} ({}) must not be marked is_recipe",
            entry.slug
        );
        assert!(
            !entry.is_consumable_drop,
            "counter item {item_id:?} ({}) must not be marked is_consumable_drop",
            entry.slug
        );
    }
}

#[test]
fn embedded_item_atlas_decodes_all_embedded_catalog_items() {
    let atlas = crate::item_repo::parse_item_atlas().expect("embedded item atlas must decode");
    assert_eq!(atlas.item_width, 44);
    assert_eq!(atlas.item_height, 32);
    let ids = crate::item_repo::embedded_item_ids();
    assert!(!ids.is_empty());
    assert!(
        ids.len() >= 199,
        "expanded catalog should cover all 199 active items"
    );
    assert_eq!(atlas.items.len(), ids.len());
    for id in ids {
        let rgb = atlas
            .items
            .get(&id)
            .unwrap_or_else(|| panic!("missing embedded icon for item {:?}", id));
        assert_eq!(rgb.len(), 44 * 32 * 3);
    }

    let catalog_repo = crate::item_repo::SeededItemMetaRepository::default();
    for patch_item_id in [635_u16, 692, 1942, 1944, 1946, 1948, 1953, 1955] {
        let iid = truesight_core::domain::ItemId(patch_item_id);
        assert!(
            atlas.items.contains_key(&iid),
            "item_atlas.bin must contain patch item #{patch_item_id}"
        );
        assert!(
            truesight_core::ports::ItemMetaRepository::item_catalog(&catalog_repo, iid).is_some(),
            "EMBEDDED_ITEM_CATALOG must contain patch item #{patch_item_id}"
        );
    }
    assert_eq!(
        truesight_core::ports::ItemMetaRepository::item_catalog(
            &catalog_repo,
            truesight_core::domain::ItemId(1953)
        )
        .unwrap()
        .display_name,
        "Sabatons of Mordiggian"
    );
}

#[test]
fn is_valid_timed_progression_item_for_phase_allows_early_core_high_value_and_blocks_basic_and_late_raw()
 {
    use crate::item_repo::{SeededItemMetaRepository, is_valid_timed_progression_item_for_phase};
    use truesight_core::domain::{ItemId, ItemPhase};

    let repo = SeededItemMetaRepository::default();
    // High-value Early/Core stepping stones are valid in Core.
    for id in [24_u16, 54, 55, 170, 149] {
        assert!(
            is_valid_timed_progression_item_for_phase(&repo, ItemId(id), ItemPhase::Core),
            "expected item #{id} to be valid in Core"
        );
    }
    // Raw Secret Shop orbs/rel/hyperstone must stay blocked in Late.
    for raw_late_id in [24_u16, 54, 55] {
        assert!(
            !is_valid_timed_progression_item_for_phase(&repo, ItemId(raw_late_id), ItemPhase::Late),
            "expected raw stepping stone #{raw_late_id} to remain excluded in Late"
        );
    }
    // Cheap basic ingredients must stay blocked in Early, Core, and Late.
    for basic_id in [21_u16, 22, 67, 69, 1125] {
        for ph in [ItemPhase::Early, ItemPhase::Core, ItemPhase::Late] {
            assert!(
                !is_valid_timed_progression_item_for_phase(&repo, ItemId(basic_id), ph),
                "expected basic item #{basic_id} to be blocked in {ph:?}"
            );
        }
    }
}

#[test]
fn embedded_antimage_and_witch_doctor_preserve_next_after_out_of_order_late_buys() {
    use crate::item_repo::SeededItemMetaRepository;
    use truesight_core::domain::{Bracket, HeroId, ItemId, Role};
    use truesight_core::math::{is_item_owned_or_upgraded, recommend_item_build};

    let repo = SeededItemMetaRepository::new();
    let enemies = [None; 5];

    // 1. Embedded Anti-Mage Carry: Treads (63) + BF (145) + Yasha (170) + Abyssal Blade (208) at 26:00 (1560s).
    let am_owned = [ItemId(63), ItemId(145), ItemId(170), ItemId(208)];
    let am_build = recommend_item_build(
        &repo,
        HeroId(1),
        Role::Carry,
        Bracket::Legend,
        &enemies,
        &am_owned,
        1560,
    )
    .expect("embedded Anti-Mage build should succeed");
    assert!(
        is_item_owned_or_upgraded(&repo, ItemId(143), &am_owned),
        "Skull Basher (143) must be satisfied when Abyssal Blade (208) is owned"
    );
    assert_eq!(
        am_build
            .next_unowned_index
            .map(|i| am_build.steps[i].item_id),
        Some(ItemId(147)),
        "embedded Anti-Mage must keep Manta Style (147) as NEXT with Yasha + Abyssal at 26:00: {:?}",
        am_build.steps
    );

    // 2. Embedded Witch Doctor Hard Support: Arcane Boots (180) + early Aghanim's Scepter (108) at 22:00 (1320s).
    let wd_build = recommend_item_build(
        &repo,
        HeroId(30),
        Role::HardSupport,
        Bracket::Legend,
        &enemies,
        &[ItemId(180), ItemId(108)],
        1320,
    )
    .expect("embedded Witch Doctor build should succeed");
    assert_eq!(
        wd_build
            .next_unowned_index
            .map(|i| wd_build.steps[i].item_id),
        Some(ItemId(1)),
        "embedded Witch Doctor with early Aghanim's Scepter must keep NEXT on Blink Dagger (1): {:?}",
        wd_build.steps
    );

    // Even before finishing Arcane Boots, rushing Aghanim's Scepter must keep NEXT visible.
    let wd_scepter_only = recommend_item_build(
        &repo,
        HeroId(30),
        Role::HardSupport,
        Bracket::Legend,
        &enemies,
        &[ItemId(108)],
        1320,
    )
    .expect("embedded Witch Doctor rush Aghs build should succeed");
    assert!(
        wd_scepter_only.next_unowned_index.is_some(),
        "rushing sole Late Aghanim's Scepter must never hide NEXT: {:?}",
        wd_scepter_only.steps
    );
}

#[test]
fn embedded_antimage_and_faceless_void_keep_core_skipped_after_final_late_buy() {
    use crate::item_repo::SeededItemMetaRepository;
    use truesight_core::domain::{Bracket, HeroId, ItemId, Role};
    use truesight_core::math::recommend_item_build;

    let repo = SeededItemMetaRepository::new();
    let enemies = [None; 5];

    // 1. Embedded Anti-Mage Carry at 54:00 (3240s):
    // owning Treads (63), Battle Fury (145), Abyssal Blade (208), Butterfly (139) with no Yasha -> NEXT is Skadi (160).
    let am_before_skadi = recommend_item_build(
        &repo,
        HeroId(1),
        Role::Carry,
        Bracket::Legend,
        &enemies,
        &[ItemId(63), ItemId(145), ItemId(208), ItemId(139)],
        3240,
    )
    .expect("embedded Anti-Mage pre-Skadi build should succeed");
    assert_eq!(
        am_before_skadi
            .next_unowned_index
            .map(|i| am_before_skadi.steps[i].item_id),
        Some(ItemId(160)),
        "embedded Anti-Mage before buying Skadi must show Eye of Skadi (160) as NEXT: {:?}",
        am_before_skadi.steps
    );

    let am_after_skadi = recommend_item_build(
        &repo,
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
    .expect("embedded Anti-Mage post-Skadi build should succeed");
    assert_eq!(
        am_after_skadi.next_unowned_index, None,
        "embedded Anti-Mage after buying final Late Eye of Skadi (160) must show NEXT = None, not revert to Manta Style (147): {:?}",
        am_after_skadi.steps
    );

    // 2. Embedded Faceless Void Carry at 54:00 (3240s):
    // owning Treads (63), Mjollnir (158), BKB (116) -> NEXT is Butterfly (139); after buying Butterfly -> None.
    let fv_before_bfly = recommend_item_build(
        &repo,
        HeroId(41),
        Role::Carry,
        Bracket::Legend,
        &enemies,
        &[ItemId(63), ItemId(158), ItemId(116)],
        3240,
    )
    .expect("embedded Faceless Void pre-Butterfly build should succeed");
    assert_eq!(
        fv_before_bfly
            .next_unowned_index
            .map(|i| fv_before_bfly.steps[i].item_id),
        Some(ItemId(139)),
        "embedded Faceless Void before buying Butterfly must show Butterfly (139) as NEXT: {:?}",
        fv_before_bfly.steps
    );

    let fv_after_bfly = recommend_item_build(
        &repo,
        HeroId(41),
        Role::Carry,
        Bracket::Legend,
        &enemies,
        &[ItemId(63), ItemId(158), ItemId(116), ItemId(139)],
        3240,
    )
    .expect("embedded Faceless Void post-Butterfly build should succeed");
    assert_eq!(
        fv_after_bfly.next_unowned_index, None,
        "embedded Faceless Void after buying final Late Butterfly (139) must show NEXT = None, not revert to Manta Style (147): {:?}",
        fv_after_bfly.steps
    );
}

#[test]
fn embedded_catalog_holds_the_named_patch_items_with_their_live_recipes() {
    let catalog = crate::item_repo::SeededItemMetaRepository::default();
    let expected: [(u16, &str, u32); 3] = [
        (1942, "bloodslinger", 925),
        (1944, "ristuls_devotion", 3800),
        (1953, "berserkers_sabatons", 5950),
    ];
    for (id, slug, cost) in expected {
        let entry = truesight_core::ports::ItemMetaRepository::item_catalog(
            &catalog,
            truesight_core::domain::ItemId(id),
        )
        .unwrap_or_else(|| panic!("item {id} ({slug}) missing from the embedded catalog"));
        assert_eq!((entry.slug.as_str(), entry.cost), (slug, cost), "item {id}");
        assert!(
            !entry.components.is_empty(),
            "{slug} is a crafted item and must list its components"
        );
        assert_eq!(catalog.item_by_slug(slug).map(|e| e.id), Some(entry.id));
    }
}

#[test]
fn item_catalog_lookups_are_borrowed_not_materialized_per_call() {
    use crate::item_repo::SeededItemMetaRepository;
    use truesight_core::domain::{ItemCatalogEntry, ItemId};
    use truesight_core::ports::ItemMetaRepository;

    let mut repo = SeededItemMetaRepository::new();
    let embedded_id = ItemId(31);
    let first: &ItemCatalogEntry = repo.item_catalog(embedded_id).expect("Cloak is embedded");
    let second: &ItemCatalogEntry = repo.item_catalog(embedded_id).expect("Cloak is embedded");
    assert!(
        std::ptr::eq(first, second),
        "embedded lookups must return the same materialized entry"
    );
    assert_eq!(first.id, embedded_id);

    let override_entry = ItemCatalogEntry {
        id: embedded_id,
        slug: "cloak_override".into(),
        display_name: "Cloak Override".into(),
        cost: 1,
        components: vec![],
        is_recipe: false,
        is_consumable_drop: false,
    };
    repo.set_custom_catalog(vec![override_entry.clone()]);
    let custom_a: &ItemCatalogEntry = repo.item_catalog(embedded_id).expect("override present");
    let custom_b: &ItemCatalogEntry = repo.item_catalog(embedded_id).expect("override present");
    assert!(
        std::ptr::eq(custom_a, custom_b),
        "custom lookups must return the same stored entry"
    );
    assert_eq!(
        *custom_a, override_entry,
        "custom override wins over embedded"
    );
}

#[test]
fn item_catalog_index_follows_custom_catalog_replacement() {
    use crate::item_repo::SeededItemMetaRepository;
    use truesight_core::domain::{ItemCatalogEntry, ItemId};
    use truesight_core::ports::ItemMetaRepository;

    let entry = |id: u16, slug: &str, cost: u32| ItemCatalogEntry {
        id: ItemId(id),
        slug: slug.into(),
        display_name: slug.to_uppercase(),
        cost,
        components: vec![],
        is_recipe: false,
        is_consumable_drop: false,
    };
    let embedded_cloak_cost = SeededItemMetaRepository::new()
        .item_catalog(ItemId(31))
        .expect("Cloak is embedded")
        .cost;

    let mut repo = SeededItemMetaRepository::new();
    repo.set_custom_catalog(vec![
        entry(31, "first_cloak", 7),
        entry(9001, "first_only", 9),
    ]);
    assert_eq!(repo.item_catalog(ItemId(31)).map(|e| e.cost), Some(7));
    assert_eq!(repo.item_catalog(ItemId(9001)).map(|e| e.cost), Some(9));
    assert_eq!(
        repo.item_by_slug("item_First_Only").map(|e| e.id),
        Some(ItemId(9001))
    );

    // Replacing the catalog must drop every entry of the previous one from both indexes.
    repo.set_custom_catalog(vec![entry(9002, "second_only", 11)]);
    assert_eq!(repo.custom_catalog().len(), 1);
    assert_eq!(repo.item_catalog(ItemId(9001)), None);
    assert_eq!(repo.item_by_slug("first_only"), None);
    assert_eq!(
        repo.item_catalog(ItemId(31)).map(|e| e.cost),
        Some(embedded_cloak_cost),
        "override removal must fall back to the embedded entry"
    );
    assert_eq!(repo.item_catalog(ItemId(9002)).map(|e| e.cost), Some(11));
    assert_eq!(
        repo.item_by_slug(" second_only ").map(|e| e.id),
        Some(ItemId(9002))
    );

    // Embedded slug lookups stay case-insensitive and `item_`-prefix tolerant.
    assert_eq!(
        repo.item_by_slug("item_BLINK").map(|e| e.id),
        Some(ItemId(1))
    );
    assert_eq!(repo.item_by_slug("item_"), None);
    assert_eq!(repo.item_by_slug("not_an_item"), None);
}
