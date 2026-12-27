//! Recommended build, variants and the hero it is shown for.

use crate::session::tests::support::{wait_for_sync_idle, wait_for_sync_until};
use crate::{AppSession, execute_command};

#[test]
fn session_transitions_to_post_draft_build_ticks_owned_items_and_swaps_variants() {
    use truesight_core::ports::{DraftEvent, ItemMetaRepository};
    let mut session = AppSession::new().unwrap();
    assert!(
        !session.is_post_draft_build_view(),
        "initial session must default to draft/picks view"
    );

    // Hero selection keeps picks view.
    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_HERO_SELECTION".into(),
        game_time_secs: 0,
    });
    assert!(!session.is_post_draft_build_view());

    // Pick Anti-Mage (Carry) as local player hero and an enemy with Evasion (Phantom Assassin).
    assert!(execute_command(&mut session, "ally 1 anti-mage").unwrap());
    assert!(execute_command(&mut session, "enemy 1 phantom assassin").unwrap());

    // Transition to PRE_GAME -> post-draft item build view.
    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_PRE_GAME".into(),
        game_time_secs: 15,
    });
    assert!(session.is_post_draft_build_view());
    assert_eq!(session.game_time_secs, 15);

    // Transition to GAME_IN_PROGRESS -> stays in post-draft item build view.
    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
        game_time_secs: 900,
    });
    assert!(session.is_post_draft_build_view());
    assert_eq!(session.game_time_secs, 900);

    let build_before = session
        .compute_recommended_build()
        .expect("picked allied hero must produce a recommended build");
    assert!(!build_before.steps.is_empty());
    let first_step = &build_before.steps[0];
    let first_slug = session
        .item_repo
        .item_catalog(first_step.item_id)
        .expect("step item must exist in catalog")
        .slug
        .clone();

    // InventoryUpdated populates owned_items and advances next_unowned_index.
    session.apply_event(DraftEvent::InventoryUpdated {
        hero_slug: None,
        item_slugs: vec![format!("item_{first_slug}")],
    });
    assert!(session.owned_items.contains(&first_step.item_id));

    let build_after_own = session.compute_recommended_build().unwrap();
    assert!(build_after_own.steps[0].owned);
    assert_ne!(build_after_own.next_unowned_index, Some(0));

    // Variant swap replaces the primary item at that step and keeps the old primary in variants.
    if let Some((step_idx, var_id)) = build_after_own
        .steps
        .iter()
        .enumerate()
        .find_map(|(idx, s)| s.variants.first().map(|v| (idx, v.item_id)))
    {
        let old_primary_id = build_after_own.steps[step_idx].item_id;
        session.select_build_variant(step_idx, var_id);
        let swapped = session.compute_recommended_build().unwrap();
        assert_eq!(swapped.steps[step_idx].item_id, var_id);
        assert!(
            swapped.steps[step_idx]
                .variants
                .iter()
                .any(|v| v.item_id == old_primary_id),
            "old primary item must remain in variants so user can switch back"
        );
    }

    // Stale patch detection.
    session.active_game_patch = truesight_core::domain::counter_trait_table_patch().to_string();
    assert!(!session.is_counter_table_patch_stale());
    session.active_game_patch = "7.41".to_string();
    assert!(session.is_counter_table_patch_stale());
}

#[test]
fn variant_selection_persists_across_step_reorder_by_original_item_id() {
    use truesight_core::ports::{DraftEvent, ItemMetaRepository};

    let mut session = AppSession::new().unwrap();
    assert!(execute_command(&mut session, "ally 1 anti-mage").unwrap());
    assert!(execute_command(&mut session, "enemy 1 phantom assassin").unwrap());
    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
        game_time_secs: 900,
    });

    let build_before = session
        .compute_recommended_build()
        .expect("picked ally must produce a build");

    // Pick step 1 (which has a variant), then own step 0, step 0's variant, and step 1's original
    // primary item so all three are kept in `steps`, shifting step 1 from index 1 to index 2.
    let (orig_idx, orig_primary_id, var_id) = build_before
        .steps
        .iter()
        .enumerate()
        .skip(1)
        .find_map(|(idx, s)| s.variants.first().map(|v| (idx, s.item_id, v.item_id)))
        .expect("expected a later step to have a variant");

    let earlier_variant_id = build_before.steps[0]
        .variants
        .first()
        .map(|v| v.item_id)
        .expect("expected first step to have a variant");
    let mut owned_slugs = Vec::new();
    for item_id in [
        build_before.steps[0].item_id,
        earlier_variant_id,
        orig_primary_id,
    ] {
        let slug = session
            .item_repo
            .item_catalog(item_id)
            .expect("earlier item must exist in catalog")
            .slug
            .clone();
        owned_slugs.push(format!("item_{slug}"));
    }

    // Select the variant on `orig_primary_id`.
    session.select_build_variant_for_item(orig_primary_id, var_id);
    let swapped = session.compute_recommended_build().unwrap();
    assert_eq!(swapped.steps[orig_idx].item_id, var_id);

    // Owning the first two steps plus the first step's variant shifts `orig_idx` to a new index.
    session.apply_event(DraftEvent::InventoryUpdated {
        hero_slug: None,
        item_slugs: owned_slugs,
    });

    let reordered = session.compute_recommended_build().unwrap();
    let new_idx = reordered
        .steps
        .iter()
        .position(|s| s.item_id == var_id)
        .expect("selected variant must remain present after step reorder");
    assert_ne!(
        new_idx, orig_idx,
        "owning earlier items must reorder step away from index {orig_idx}"
    );
    assert!(
        reordered.steps[new_idx]
            .variants
            .iter()
            .any(|v| v.item_id == orig_primary_id),
        "original primary item must remain in variants at the new index {new_idx}"
    );

    // Clicking the original primary item back removes the override and restores `orig_primary_id`.
    session.select_build_variant_for_item(var_id, orig_primary_id);
    let restored = session.compute_recommended_build().unwrap();
    assert_eq!(restored.steps[new_idx].item_id, orig_primary_id);
}

#[test]
fn build_view_browsing_preserves_vision_replacement_without_setting_local_identity() {
    use truesight_core::domain::{HeroId, Side};
    use truesight_core::ports::DraftEvent;

    let mut session = AppSession::new().unwrap();
    // Vision detects two allies with zero GSI local-player identity.
    session.apply_vision_events(vec![
        DraftEvent::PickDetected {
            side: Side::Allies,
            slot: 0,
            hero_id: HeroId(1), // Anti-Mage
            role: None,
        },
        DraftEvent::PickDetected {
            side: Side::Allies,
            slot: 1,
            hero_id: HeroId(88), // Nyx Assassin
            role: None,
        },
    ]);
    assert_eq!(session.local_player_hero, None);

    // Browse the second ally's build; this must NOT hijack local_player_hero.
    session.select_build_view_hero(HeroId(88));
    assert_eq!(session.build_view_hero, Some(HeroId(88)));
    assert_eq!(session.local_player_hero, None);
    assert_eq!(
        session.active_build_hero().map(|(h, _)| h),
        Some(HeroId(88))
    );

    // Subsequent confirmed vision replacement in portrait slot 1 replaces HeroId(88) with HeroId(50).
    session.apply_vision_events(vec![DraftEvent::PickDetected {
        side: Side::Allies,
        slot: 1,
        hero_id: HeroId(50), // Dazzle
        role: None,
    }]);
    assert!(
        !session
            .draft
            .allies
            .iter()
            .flatten()
            .any(|p| p.hero_id == HeroId(88)),
        "browsing a vision-owned ally must not shield it from confirmed vision replacement"
    );
    assert!(
        session
            .draft
            .allies
            .iter()
            .flatten()
            .any(|p| p.hero_id == HeroId(50)),
        "confirmed vision replacement hero (Dazzle) must occupy the allied draft"
    );
    assert_eq!(session.build_view_hero, None);
}

#[test]
fn select_build_variant_for_direct_upgrade_preserves_owned_scepter_and_next_pointer() {
    use truesight_adapters::item_repo::SeededItemMetaRepository;
    use truesight_core::domain::{HeroId, HeroItemStat, ItemCatalogEntry, ItemId, ItemPhase};
    use truesight_core::ports::DraftEvent;

    let mut session = AppSession::new().unwrap();
    assert!(execute_command(&mut session, "ally 5 crystal maiden").unwrap());
    session.local_player_hero = Some(HeroId(5));
    *session.item_repo = {
        let mut repo = SeededItemMetaRepository::new();
        repo.set_custom_catalog(vec![
            ItemCatalogEntry {
                id: ItemId(214),
                slug: "tranquil_boots".into(),
                display_name: "Tranquil Boots".into(),
                cost: 900,
                components: vec![],
                is_recipe: false,
                is_consumable_drop: false,
            },
            ItemCatalogEntry {
                id: ItemId(180),
                slug: "arcane_boots".into(),
                display_name: "Arcane Boots".into(),
                cost: 1400,
                components: vec![],
                is_recipe: false,
                is_consumable_drop: false,
            },
            ItemCatalogEntry {
                id: ItemId(108),
                slug: "ultimate_scepter".into(),
                display_name: "Aghanim's Scepter".into(),
                cost: 4200,
                components: vec![ItemId(60), ItemId(23), ItemId(21), ItemId(22)],
                is_recipe: false,
                is_consumable_drop: false,
            },
            ItemCatalogEntry {
                id: ItemId(271),
                slug: "ultimate_scepter_2".into(),
                display_name: "Aghanim's Blessing".into(),
                cost: 5800,
                components: vec![ItemId(108)],
                is_recipe: false,
                is_consumable_drop: false,
            },
            ItemCatalogEntry {
                id: ItemId(256),
                slug: "aeon_disk".into(),
                display_name: "Aeon Disk".into(),
                cost: 3000,
                components: vec![],
                is_recipe: false,
                is_consumable_drop: false,
            },
        ]);
        repo.custom_hero_stats = vec![(
            HeroId(5),
            None,
            None,
            vec![
                HeroItemStat {
                    item_id: ItemId(214),
                    phase: ItemPhase::Early,
                    avg_time_mins: 8.0,
                    match_count: 1800,
                    win_count: 940,
                },
                HeroItemStat {
                    item_id: ItemId(180),
                    phase: ItemPhase::Early,
                    avg_time_mins: 9.0,
                    match_count: 1600,
                    win_count: 830,
                },
                HeroItemStat {
                    item_id: ItemId(108),
                    phase: ItemPhase::Late,
                    avg_time_mins: 32.0,
                    match_count: 1000,
                    win_count: 520,
                },
                HeroItemStat {
                    item_id: ItemId(271),
                    phase: ItemPhase::Late,
                    avg_time_mins: 48.0,
                    match_count: 300,
                    win_count: 222,
                },
                HeroItemStat {
                    item_id: ItemId(256),
                    phase: ItemPhase::Late,
                    avg_time_mins: 36.0,
                    match_count: 900,
                    win_count: 500,
                },
            ],
        )];
        repo
    };

    session.apply_event(DraftEvent::InventoryUpdated {
        hero_slug: Some("npc_dota_hero_crystal_maiden".into()),
        item_slugs: vec!["item_tranquil_boots".into(), "item_ultimate_scepter".into()],
    });

    let initial = session.compute_recommended_build().unwrap();
    let scepter_idx = initial
        .steps
        .iter()
        .position(|s| s.item_id == ItemId(108))
        .expect("Scepter (108) must be primary");
    assert!(initial.steps[scepter_idx].owned);
    assert_eq!(
        initial.steps[scepter_idx]
            .variants
            .first()
            .map(|v| v.item_id),
        Some(ItemId(271))
    );
    assert_eq!(
        initial
            .next_unowned_index
            .map(|idx| initial.steps[idx].item_id),
        Some(ItemId(256)),
        "NEXT must initially point to unowned Aeon Disk (256)"
    );

    // Invoking direct-upgrade selection by item ID or step index must be a no-op so owned Scepter
    // stays intact and NEXT remains on Aeon Disk.
    session.select_build_variant_for_item(ItemId(108), ItemId(271));
    session.select_build_variant(scepter_idx, ItemId(271));

    let after_upgrade_click = session.compute_recommended_build().unwrap();
    let scepter_after = after_upgrade_click
        .steps
        .iter()
        .find(|s| s.item_id == ItemId(108))
        .expect("owned Scepter card must NOT be replaced by unowned Blessing");
    assert!(scepter_after.owned);
    assert_eq!(
        scepter_after.variants.first().map(|v| v.item_id),
        Some(ItemId(271)),
        "Blessing (271) must stay in its child upgrade position under Scepter"
    );
    assert_eq!(
        after_upgrade_click
            .next_unowned_index
            .map(|idx| after_upgrade_click.steps[idx].item_id),
        Some(ItemId(256)),
        "NEXT must remain on Aeon Disk (256), not move onto Blessing"
    );

    // Ordinary non-upgrade alternatives (e.g. Arcane Boots under Tranquil Boots) must still swap cleanly.
    session.select_build_variant_for_item(ItemId(214), ItemId(180));
    let swapped = session.compute_recommended_build().unwrap();
    let arcane_step = swapped
        .steps
        .iter()
        .find(|s| s.item_id == ItemId(180))
        .expect("ordinary alternative Arcane Boots (180) must still swap into primary slot");
    assert!(
        arcane_step
            .variants
            .iter()
            .any(|v| v.item_id == ItemId(214)),
        "Tranquil Boots (214) should move to variants after swapping to Arcane Boots"
    );

    // Clicking the original primary item restores Tranquil Boots (214).
    session.select_build_variant_for_item(ItemId(180), ItemId(214));
    let restored = session.compute_recommended_build().unwrap();
    assert!(
        restored.steps.iter().any(|s| s.item_id == ItemId(214)),
        "switching back to Tranquil Boots (214) must restore original primary"
    );
}

#[test]
fn set_ally_faction_clears_stale_build_view_hero_and_refreshes_uncached_team_items() {
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    };
    use truesight_adapters::sync::LocalCacheManager;
    use truesight_core::domain::{Faction, HeroId, Role};

    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_faction_flip_refresh_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();

    // Cache TA (46, Carry) and Hoodwink (123, SoftSupport) across all 4 STRATZ buckets;
    // leave Dire heroes Juggernaut (8, Carry) and Invoker (74, SoftSupport) uncached.
    let make_hero_entries = |hero_id: u16, role: &str, item_id: u16| {
        [
            "HERALD_GUARDIAN",
            "CRUSADER_ARCHON",
            "LEGEND_ANCIENT",
            "DIVINE_IMMORTAL",
        ]
        .into_iter()
        .map(|b| {
            format!(
                r#"{{"heroId":{hero_id},"role":"{role}","bracket":"{b}","itemStartingPurchase":[],"itemFullPurchase":[{{"itemId":{item_id},"phase":"Core","timeSecs":960,"instance":0,"matchCount":1000,"winCount":540}}]}}"#
            )
        })
        .collect::<Vec<_>>()
        .join(",")
    };
    let cached_json = format!(
        "[{},{}]",
        make_hero_entries(46, "Carry", 236),
        make_hero_entries(123, "SoftSupport", 232)
    );
    std::fs::write(tmp_dir.join("hero_item_stats.json"), cached_json).unwrap();

    let token = "eyJhbGciOinone.eyJleHAiOjQxMDI0NDQ4MDB9.sig".to_string();
    let mut mgr = LocalCacheManager::with_optional_account(tmp_dir.clone(), None);
    mgr.stratz_api_token = Some(token.clone());
    let mut session =
        AppSession::with_cache_and_config(mgr, Some(tmp_dir.join("config.toml"))).unwrap();
    session.cache_mgr.stratz_api_token = Some(token);

    assert!(execute_command(&mut session, "ally 1 templar assassin").unwrap());
    assert!(execute_command(&mut session, "ally 4 hoodwink").unwrap());
    assert!(execute_command(&mut session, "enemy 1 juggernaut").unwrap());
    assert!(execute_command(&mut session, "enemy 4 invoker").unwrap());

    session.select_build_view_hero(HeroId(123)); // Explicitly inspect ally Hoodwink on Radiant.
    session.toggle_post_draft_build_view();
    assert!(session.is_post_draft_build_view());
    wait_for_sync_idle(&mut session);

    type RecordedRolesLog = Arc<Mutex<Vec<Vec<(HeroId, Role)>>>>;
    let calls = Arc::new(AtomicUsize::new(0));
    let recorded_roles: RecordedRolesLog = Arc::new(Mutex::new(Vec::new()));
    let calls_bg = Arc::clone(&calls);
    let recorded_bg = Arc::clone(&recorded_roles);
    session.set_background_sync_runner(move |mgr, _force| {
        calls_bg.fetch_add(1, Ordering::SeqCst);
        recorded_bg
            .lock()
            .unwrap()
            .push(mgr.target_item_hero_roles.clone());
        Ok("ok".into())
    });

    // Flipping faction Radiant -> Dire swaps allies/enemies:
    // Hoodwink moved to enemies so `build_view_hero` must clear, target_item_hero_roles
    // must switch to Dire allies (Juggernaut + Invoker), and an item refresh must launch.
    session.set_ally_faction(Faction::Dire);

    assert_eq!(
        session.build_view_hero, None,
        "stale build_view_hero moved to Enemies must clear on faction flip"
    );
    assert!(
        session
            .cache_mgr
            .target_item_hero_roles
            .contains(&(HeroId(8), Role::Carry))
            && session
                .cache_mgr
                .target_item_hero_roles
                .contains(&(HeroId(74), Role::SoftSupport))
            && !session
                .cache_mgr
                .target_item_hero_roles
                .iter()
                .any(|&(h, _)| h == HeroId(123)),
        "target_item_hero_roles must update to Dire allies after faction flip: {:?}",
        session.cache_mgr.target_item_hero_roles
    );

    wait_for_sync_until(&mut session, || calls.load(Ordering::SeqCst) >= 1);
    let batches = recorded_roles.lock().unwrap();
    assert!(
        batches
            .iter()
            .any(|b| b.contains(&(HeroId(74), Role::SoftSupport))),
        "faction flip into Build view must trigger sync for uncached Dire heroes: {batches:?}"
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
