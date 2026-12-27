//! Inventory reported by the game and the hero it belongs to.

use crate::{AppSession, execute_command};

#[test]
fn local_inventory_applies_only_to_local_hero_build_not_browsed_teammate() {
    use truesight_core::domain::{HeroId, ItemId};
    use truesight_core::ports::{DraftEvent, ItemMetaRepository};

    let mut session = AppSession::new().unwrap();
    assert!(execute_command(&mut session, "ally 1 anti-mage").unwrap());
    assert!(execute_command(&mut session, "ally 4 nyx assassin").unwrap());
    assert!(execute_command(&mut session, "enemy 1 phantom assassin").unwrap());
    assert!(execute_command(&mut session, "enemy 4 riki").unwrap());

    session.apply_event(DraftEvent::LocalPlayerHeroDetected {
        hero_slug: "antimage".into(),
    });
    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
        game_time_secs: 900,
    });
    assert!(session.is_post_draft_build_view());
    assert_eq!(session.active_build_hero().map(|(h, _)| h), Some(HeroId(1)));

    let am_base = session
        .compute_recommended_build()
        .expect("local Anti-Mage must produce a build");
    let am_step0_id = am_base.steps[0].item_id;

    // Inspect Nyx build first (before acquiring items) to collect real Nyx step, variant, start, and optional IDs.
    session.select_build_view_hero(HeroId(88));
    let nyx_base = session
        .compute_recommended_build()
        .expect("teammate Nyx must produce a build");
    let nyx_step0_id = nyx_base.steps[0].item_id;
    let nyx_variant_pair = nyx_base
        .steps
        .iter()
        .find_map(|s| s.variants.first().map(|v| (s.item_id, v.item_id)));
    let nyx_start_id = nyx_base.starting_items.first().copied();
    let nyx_opt_id = nyx_base.optional_items.first().map(|o| o.item_id);

    // Clear explicit browse selection back to local hero and equip overlapping items from both builds.
    session.build_view_hero = None;
    let mut owned_ids: Vec<ItemId> = vec![am_step0_id, nyx_step0_id];
    if let Some((_, var_id)) = nyx_variant_pair {
        owned_ids.push(var_id);
    }
    if let Some(sid) = nyx_start_id {
        owned_ids.push(sid);
    }
    if let Some(oid) = nyx_opt_id {
        owned_ids.push(oid);
    }
    let item_slugs: Vec<String> = owned_ids
        .into_iter()
        .filter_map(|id| {
            session
                .item_repo
                .item_catalog(id)
                .map(|e| format!("item_{}", e.slug))
        })
        .collect();
    session.apply_event(DraftEvent::InventoryUpdated {
        hero_slug: Some("antimage".into()),
        item_slugs,
    });

    // 1. On the local player hero (Anti-Mage), owned_items apply normally.
    assert_eq!(
        session.active_build_owned_items(),
        session.owned_items.as_slice()
    );
    let am_owned = session.compute_recommended_build().unwrap();
    assert!(am_owned.steps[0].owned);
    assert_ne!(am_owned.next_unowned_index, Some(0));

    // 2. Switching to teammate Nyx must NOT apply local inventory to primary, variant, start, or optional items.
    session.select_build_view_hero(HeroId(88));
    assert_eq!(
        session.active_build_hero().map(|(h, _)| h),
        Some(HeroId(88))
    );
    assert!(
        session.active_build_owned_items().is_empty(),
        "browsing teammate Nyx must return empty active_build_owned_items"
    );
    let nyx_browsed = session.compute_recommended_build().unwrap();
    assert!(
        nyx_browsed
            .steps
            .iter()
            .all(|s| !s.owned && s.owned_components == 0),
        "teammate build steps must never be marked owned from local inventory: {:?}",
        nyx_browsed.steps
    );
    assert_eq!(nyx_browsed.next_unowned_index, Some(0));
    assert!(
        nyx_browsed.optional_items.iter().all(|o| !o.owned),
        "teammate optional items must never be marked owned from local inventory"
    );

    // Even after swapping to a variant whose item exists in local owned_items, teammate ownership stays false.
    if let Some((primary_id, var_id)) = nyx_variant_pair {
        session.select_build_variant_for_item(primary_id, var_id);
        let nyx_swapped = session.compute_recommended_build().unwrap();
        let swapped_step = nyx_swapped
            .steps
            .iter()
            .find(|s| s.item_id == var_id)
            .expect("swapped variant must appear as step item");
        assert!(
            !swapped_step.owned && swapped_step.owned_components == 0,
            "swapped variant on teammate build must remain unowned"
        );
    }

    // 3. Switching explicitly back to the local hero restores owned_items application.
    session.select_build_view_hero(HeroId(1));
    assert_eq!(
        session.active_build_owned_items(),
        session.owned_items.as_slice()
    );
    let am_restored = session.compute_recommended_build().unwrap();
    assert!(am_restored.steps[0].owned);
    assert_ne!(am_restored.next_unowned_index, Some(0));
}

#[test]
fn clearing_confirmed_local_hero_keeps_inventory_bound_and_does_not_leak_to_fallback_ally() {
    use truesight_core::domain::{HeroId, ItemId, Side};
    use truesight_core::ports::{DraftEvent, ItemMetaRepository};

    let mut session = AppSession::new().unwrap();
    assert!(execute_command(&mut session, "ally 1 anti-mage").unwrap());
    assert!(execute_command(&mut session, "ally 4 nyx assassin").unwrap());
    assert!(execute_command(&mut session, "enemy 1 phantom assassin").unwrap());
    assert!(execute_command(&mut session, "enemy 4 riki").unwrap());

    session.apply_event(DraftEvent::LocalPlayerHeroDetected {
        hero_slug: "antimage".into(),
    });
    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
        game_time_secs: 900,
    });
    assert!(session.is_post_draft_build_view());
    assert_eq!(session.build_view_hero, None);
    assert_eq!(session.active_build_hero().map(|(h, _)| h), Some(HeroId(1)));

    let am_base = session
        .compute_recommended_build()
        .expect("local Anti-Mage must produce a build");
    let am_step0_id = am_base.steps[0].item_id;

    // Collect Nyx step, variant, starting, and optional IDs before restoring default focus.
    session.select_build_view_hero(HeroId(88));
    let nyx_base = session
        .compute_recommended_build()
        .expect("fallback ally Nyx must produce a build");
    let nyx_step0_id = nyx_base.steps[0].item_id;
    let nyx_variant_pair = nyx_base
        .steps
        .iter()
        .find_map(|s| s.variants.first().map(|v| (s.item_id, v.item_id)));
    let nyx_start_id = nyx_base.starting_items.first().copied();
    let nyx_opt_id = nyx_base.optional_items.first().map(|o| o.item_id);
    session.build_view_hero = None;

    let mut owned_ids: Vec<ItemId> = vec![am_step0_id, nyx_step0_id];
    if let Some((_, var_id)) = nyx_variant_pair {
        owned_ids.push(var_id);
    }
    if let Some(sid) = nyx_start_id {
        owned_ids.push(sid);
    }
    if let Some(oid) = nyx_opt_id {
        owned_ids.push(oid);
    }
    let item_slugs: Vec<String> = owned_ids
        .into_iter()
        .filter_map(|id| {
            session
                .item_repo
                .item_catalog(id)
                .map(|e| format!("item_{}", e.slug))
        })
        .collect();
    session.apply_event(DraftEvent::InventoryUpdated {
        hero_slug: Some("antimage".into()),
        item_slugs,
    });

    assert_eq!(session.owned_items_owner, Some(HeroId(1)));
    assert_eq!(
        session.active_build_owned_items(),
        session.owned_items.as_slice()
    );
    let am_owned = session.compute_recommended_build().unwrap();
    assert!(am_owned.steps[0].owned);

    // Click '×' on confirmed local hero Anti-Mage with no explicit browse selection:
    // fallback ally Nyx becomes active_build_hero, while inventory stays bound to Anti-Mage.
    session.clear_slot_manual(Side::Allies, 0);
    assert_eq!(session.local_player_hero, None);
    assert_eq!(session.build_view_hero, None);
    assert_eq!(
        session.active_build_hero().map(|(h, _)| h),
        Some(HeroId(88)),
        "clearing Ally 1 must fall back active_build_hero to Ally 4 Nyx"
    );
    assert!(
        !session.owned_items.is_empty(),
        "inventory remains recorded while bound to its confirmed owner"
    );
    assert_eq!(session.owned_items_owner, Some(HeroId(1)));
    assert!(
        session.active_build_owned_items().is_empty(),
        "fallback ally must NOT inherit cleared local hero's inventory"
    );

    let nyx_fallback = session.compute_recommended_build().unwrap();
    assert!(
        nyx_fallback
            .steps
            .iter()
            .all(|s| !s.owned && s.owned_components == 0),
        "fallback ally steps must remain unowned after clearing local hero: {:?}",
        nyx_fallback.steps
    );
    assert_eq!(nyx_fallback.next_unowned_index, Some(0));
    assert!(
        nyx_fallback.optional_items.iter().all(|o| !o.owned),
        "fallback ally optional items must remain unowned after clearing local hero"
    );

    // Re-adding Anti-Mage manually restores ownership recognition for Anti-Mage's build.
    session.set_slot_manual(Side::Allies, 0, HeroId(1));
    assert_eq!(
        session.active_build_owned_items(),
        session.owned_items.as_slice()
    );
    let am_readded = session.compute_recommended_build().unwrap();
    assert!(am_readded.steps[0].owned);

    // Resetting the draft clears both inventory items and their bound owner.
    session.reset_draft();
    assert!(session.owned_items.is_empty());
    assert_eq!(session.owned_items_owner, None);
}

#[test]
fn identity_change_without_inventory_event_does_not_reassign_stored_inventory() {
    use truesight_adapters::sync::LocalCacheManager;
    use truesight_core::domain::{Faction, HeroId, ItemId};
    use truesight_core::ports::{DraftEvent, ItemMetaRepository};

    let tmp_dir =
        std::env::temp_dir().join(format!("truesight_identity_no_inv_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let mgr = LocalCacheManager::with_optional_account(tmp_dir.clone(), None);
    let mut session = AppSession::with_cache_and_config(mgr, None).unwrap();
    assert!(execute_command(&mut session, "ally 1 anti-mage").unwrap());
    assert!(execute_command(&mut session, "ally 4 nyx assassin").unwrap());
    assert!(execute_command(&mut session, "enemy 1 phantom assassin").unwrap());
    assert!(execute_command(&mut session, "enemy 4 riki").unwrap());

    // Confirm Hero A (Anti-Mage) and enter post-draft Build view.
    session.apply_event(DraftEvent::LocalPlayerHeroDetected {
        hero_slug: "antimage".into(),
    });
    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
        game_time_secs: 900,
    });
    assert!(session.is_post_draft_build_view());

    let am_base = session
        .compute_recommended_build()
        .expect("Anti-Mage must produce a build");
    let am_step0_id = am_base.steps[0].item_id;

    // Collect Nyx items before clearing back to default focus.
    session.select_build_view_hero(HeroId(88));
    let nyx_base = session
        .compute_recommended_build()
        .expect("Nyx Assassin must produce a build");
    let nyx_step0_id = nyx_base.steps[0].item_id;
    let nyx_variant_id = nyx_base
        .steps
        .iter()
        .find_map(|s| s.variants.first().map(|v| v.item_id));
    let nyx_start_id = nyx_base.starting_items.first().copied();
    let nyx_opt_id = nyx_base.optional_items.first().map(|o| o.item_id);
    session.build_view_hero = None;

    let mut owned_ids: Vec<ItemId> = vec![am_step0_id, nyx_step0_id];
    if let Some(vid) = nyx_variant_id {
        owned_ids.push(vid);
    }
    if let Some(sid) = nyx_start_id {
        owned_ids.push(sid);
    }
    if let Some(oid) = nyx_opt_id {
        owned_ids.push(oid);
    }
    let to_slugs = |s: &AppSession, ids: &[ItemId]| -> Vec<String> {
        ids.iter()
            .filter_map(|id| {
                s.item_repo
                    .item_catalog(*id)
                    .map(|e| format!("item_{}", e.slug))
            })
            .collect()
    };

    let mixed_slugs = to_slugs(&session, &owned_ids);
    session.apply_event(DraftEvent::InventoryUpdated {
        hero_slug: Some("antimage".into()),
        item_slugs: mixed_slugs,
    });
    assert_eq!(session.owned_items_owner, Some(HeroId(1)));
    assert!(session.compute_recommended_build().unwrap().steps[0].owned);

    // 1. Identity event for Hero B (Nyx) arrives WITHOUT a new InventoryUpdated:
    // Nyx must NOT inherit Anti-Mage's stored purchases or advance [NEXT].
    session.apply_event(DraftEvent::LocalPlayerHeroDetected {
        hero_slug: "nyx_assassin".into(),
    });
    assert_eq!(session.local_player_hero, Some(HeroId(88)));
    assert_eq!(
        session.active_build_hero().map(|(h, _)| h),
        Some(HeroId(88))
    );
    assert!(
        session.active_build_owned_items().is_empty(),
        "Hero B must not inherit Hero A's stored inventory after LocalPlayerHeroDetected without InventoryUpdated"
    );
    let nyx_before_inv = session.compute_recommended_build().unwrap();
    assert!(
        nyx_before_inv
            .steps
            .iter()
            .all(|s| !s.owned && s.owned_components == 0),
        "Hero B build steps must stay unowned before Hero B's InventoryUpdated: {:?}",
        nyx_before_inv.steps
    );
    assert_eq!(nyx_before_inv.next_unowned_index, Some(0));
    assert!(
        nyx_before_inv.optional_items.iter().all(|o| !o.owned),
        "Hero B optional items must stay unowned before Hero B's InventoryUpdated"
    );

    // Once Nyx's own InventoryUpdated arrives, Nyx becomes the owner and marks its item owned.
    let nyx_slug = to_slugs(&session, &[nyx_step0_id]);
    session.apply_event(DraftEvent::InventoryUpdated {
        hero_slug: Some("nyx_assassin".into()),
        item_slugs: nyx_slug,
    });
    assert_eq!(session.owned_items_owner, Some(HeroId(88)));
    let nyx_after_inv = session.compute_recommended_build().unwrap();
    assert!(nyx_after_inv.steps[0].owned);
    assert_ne!(nyx_after_inv.next_unowned_index, Some(0));

    // 2. PlayerHeroMapped path: account links and emits Hero A (Anti-Mage) WITHOUT InventoryUpdated:
    // Anti-Mage must NOT inherit Nyx's stored purchases either.
    session.set_account_id(Some(4242), true);
    session.apply_event(DraftEvent::PlayerHeroMapped {
        steam32: 4242,
        faction: Faction::Radiant,
        hero_slug: "antimage".into(),
    });
    assert_eq!(session.local_player_hero, Some(HeroId(1)));
    assert_eq!(session.active_build_hero().map(|(h, _)| h), Some(HeroId(1)));
    assert!(
        session.active_build_owned_items().is_empty(),
        "PlayerHeroMapped identity switch without InventoryUpdated must not inherit previous hero's inventory"
    );
    let am_after_map = session.compute_recommended_build().unwrap();
    assert!(
        am_after_map
            .steps
            .iter()
            .all(|s| !s.owned && s.owned_components == 0),
        "Anti-Mage steps must stay unowned until fresh InventoryUpdated arrives: {:?}",
        am_after_map.steps
    );
    assert_eq!(am_after_map.next_unowned_index, Some(0));

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn gsi_queue_coalescing_and_overflow_never_assign_previous_hero_inventory_to_next_hero() {
    use truesight_adapters::gsi::{BoundedDraftQueue, parse_gsi_json_events};
    use truesight_core::domain::{HeroId, ItemId};
    use truesight_core::ports::ItemMetaRepository;

    // 1. Live queue coalescing: Anti-Mage with Magic Wand -> Nyx Assassin without items before poll.
    let mut session = AppSession::new().unwrap();
    let queue = BoundedDraftQueue::new(16);

    let am_with_wand = r#"{
        "map": { "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS", "clock_time": 600 },
        "player": { "team_name": "radiant" },
        "hero": { "name": "npc_dota_hero_antimage" },
        "items": { "slot0": { "name": "item_magic_wand" } }
    }"#;
    let nyx_without_items = r#"{
        "map": { "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS", "clock_time": 601 },
        "player": { "team_name": "radiant" },
        "hero": { "name": "npc_dota_hero_nyx_assassin" }
    }"#;

    assert!(queue.record_and_push_gsi_events(parse_gsi_json_events(am_with_wand)));
    assert!(queue.record_and_push_gsi_events(parse_gsi_json_events(nyx_without_items)));

    for ev in queue.drain_and_reconcile_gsi() {
        session.apply_event(ev);
    }

    assert_eq!(session.local_player_hero, Some(HeroId(88)));
    assert_eq!(
        session.active_build_hero().map(|(h, _)| h),
        Some(HeroId(88))
    );
    assert!(
        session.active_build_owned_items().is_empty(),
        "queued coalescing from Anti-Mage + wand -> Nyx without items must not assign Anti-Mage's wand to Nyx"
    );
    let nyx_before = session.compute_recommended_build().unwrap();
    assert!(
        nyx_before
            .steps
            .iter()
            .all(|s| !s.owned && s.owned_components == 0),
        "Nyx build steps must stay unowned when previous queued hero's items were discarded: {:?}",
        nyx_before.steps
    );
    assert_eq!(nyx_before.next_unowned_index, Some(0));
    assert!(nyx_before.optional_items.iter().all(|o| !o.owned));

    // Fresh inventory for Nyx arrives through the queue and applies normally.
    let nyx_step0_id = nyx_before.steps[0].item_id;
    let nyx_step0_slug = session
        .item_repo
        .item_catalog(nyx_step0_id)
        .expect("Nyx step0 item must exist in catalog")
        .slug
        .clone();
    let nyx_with_own_item = format!(
        r#"{{
            "map": {{ "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS", "clock_time": 605 }},
            "player": {{ "team_name": "radiant" }},
            "hero": {{ "name": "npc_dota_hero_nyx_assassin" }},
            "items": {{ "slot0": {{ "name": "item_{nyx_step0_slug}" }} }}
        }}"#
    );
    assert!(queue.record_and_push_gsi_events(parse_gsi_json_events(&nyx_with_own_item)));
    for ev in queue.drain_and_reconcile_gsi() {
        session.apply_event(ev);
    }
    assert_eq!(session.owned_items_owner, Some(HeroId(88)));
    assert_eq!(session.active_build_owned_items(), &[nyx_step0_id]);
    let nyx_after = session.compute_recommended_build().unwrap();
    assert!(nyx_after.steps[0].owned);
    assert_ne!(nyx_after.next_unowned_index, Some(0));

    // 2. Overflow recovery path: Axe with Blink Dagger -> overflowed Earthshaker without items.
    let mut overflow_session = AppSession::new().unwrap();
    let small_queue = BoundedDraftQueue::new(3);
    let axe_with_blink = r#"{
        "map": { "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS", "clock_time": 900 },
        "player": { "team_name": "radiant" },
        "hero": { "name": "npc_dota_hero_axe" },
        "items": { "slot0": { "name": "item_blink" } },
        "draft": { "team2": { "ban0_id": 3, "ban1_id": 4, "ban2_id": 6, "ban3_id": 7 } }
    }"#;
    let es_without_items = r#"{
        "map": { "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS", "clock_time": 902 },
        "player": { "team_name": "radiant" },
        "hero": { "name": "npc_dota_hero_earthshaker" }
    }"#;
    assert!(small_queue.record_and_push_gsi_events(parse_gsi_json_events(axe_with_blink)));
    assert!(small_queue.record_and_push_gsi_events(parse_gsi_json_events(es_without_items)));

    for ev in small_queue.drain_and_reconcile_gsi() {
        overflow_session.apply_event(ev);
    }
    let q_stats = small_queue.stats();
    assert!(
        q_stats.dropped > 0 && q_stats.recovered_resyncs == 1,
        "expected overflow reconciliation to run: {q_stats:?}"
    );
    let es_id = overflow_session.find_hero("earthshaker").unwrap();
    assert_eq!(overflow_session.local_player_hero, Some(es_id));
    assert!(
        overflow_session.active_build_owned_items().is_empty(),
        "overflow recovery must not replay Axe's Blink Dagger onto Earthshaker"
    );
    let es_before = overflow_session.compute_recommended_build().unwrap();
    assert!(
        es_before
            .steps
            .iter()
            .all(|s| !s.owned && s.owned_components == 0),
        "Earthshaker steps must stay unowned after overflow resync: {:?}",
        es_before.steps
    );

    // Fresh Blink Dagger event for Earthshaker applies cleanly after overflow recovery.
    let es_with_blink = r#"{
        "map": { "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS", "clock_time": 910 },
        "player": { "team_name": "radiant" },
        "hero": { "name": "npc_dota_hero_earthshaker" },
        "items": { "slot0": { "name": "item_blink" } }
    }"#;
    assert!(small_queue.record_and_push_gsi_events(parse_gsi_json_events(es_with_blink)));
    for ev in small_queue.drain_and_reconcile_gsi() {
        overflow_session.apply_event(ev);
    }
    assert_eq!(overflow_session.owned_items_owner, Some(es_id));
    assert_eq!(overflow_session.active_build_owned_items(), &[ItemId(1)]);
}

#[test]
fn gsi_queue_preserves_items_only_update_when_same_hero_identity_repeats() {
    use truesight_adapters::gsi::{BoundedDraftQueue, parse_gsi_json_events};
    use truesight_core::domain::HeroId;

    let mut session = AppSession::new().unwrap();
    let wand_id = session
        .item_repo
        .item_by_slug("magic_wand")
        .expect("magic_wand must exist in catalog")
        .id;
    let queue = BoundedDraftQueue::new(16);

    // 1. Confirm Anti-Mage and drain the queue.
    let am_initial = r#"{
        "map": { "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS", "clock_time": 400 },
        "player": { "team_name": "radiant" },
        "hero": { "name": "npc_dota_hero_antimage" }
    }"#;
    assert!(queue.record_and_push_gsi_events(parse_gsi_json_events(am_initial)));
    for ev in queue.drain_and_reconcile_gsi() {
        session.apply_event(ev);
    }
    assert_eq!(session.local_player_hero, Some(HeroId(1)));

    // 2. Push items-only payload (no "hero" field), followed before drain by repeated Anti-Mage identity without items.
    let items_only_wand = r#"{
        "player": { "team_name": "radiant" },
        "items": { "slot0": { "name": "item_magic_wand" } }
    }"#;
    let am_repeated_no_items = r#"{
        "map": { "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS", "clock_time": 405 },
        "player": { "team_name": "radiant" },
        "hero": { "name": "npc_dota_hero_antimage" }
    }"#;
    assert!(queue.record_and_push_gsi_events(parse_gsi_json_events(items_only_wand)));
    assert!(queue.record_and_push_gsi_events(parse_gsi_json_events(am_repeated_no_items)));

    for ev in queue.drain_and_reconcile_gsi() {
        session.apply_event(ev);
    }

    assert_eq!(session.local_player_hero, Some(HeroId(1)));
    assert_eq!(session.owned_items_owner, Some(HeroId(1)));
    assert!(
        session.active_build_owned_items().contains(&wand_id),
        "repeated same-hero identity without items must preserve prior items-only update in queue: {:?}",
        session.active_build_owned_items()
    );
}

#[test]
fn gsi_overflow_reconcile_emits_hero_identity_before_fresh_inventory() {
    use truesight_adapters::gsi::{BoundedDraftQueue, GSI_QUEUE_CAPACITY, parse_gsi_json_events};
    use truesight_core::domain::HeroId;
    use truesight_core::ports::DraftEvent;

    let mut session = AppSession::new().unwrap();
    let wand_id = session
        .item_repo
        .item_by_slug("magic_wand")
        .expect("magic_wand must exist in catalog")
        .id;
    let queue = BoundedDraftQueue::new(GSI_QUEUE_CAPACITY);

    // 1. Confirm Anti-Mage first and drain.
    let am_confirm = r#"{
        "player": {},
        "hero": { "name": "npc_dota_hero_antimage" }
    }"#;
    assert!(queue.record_and_push_gsi_events(parse_gsi_json_events(am_confirm)));
    for ev in queue.drain_and_reconcile_gsi() {
        session.apply_event(ev);
    }
    assert_eq!(session.local_player_hero, Some(HeroId(1)));

    // 2. Queue Nyx + Magic Wand (2 events), fill remaining 14 slots with bans, then send critical FactionDetected
    // to evict Nyx's identity from index 0 while leaving Magic Wand queued.
    let nyx_with_wand = r#"{
        "player": {},
        "hero": { "name": "npc_dota_hero_nyx_assassin" },
        "items": { "slot0": { "name": "item_magic_wand" } }
    }"#;
    let fourteen_bans = r#"{
        "draft": {
            "team2": { "ban0_id": 3, "ban1_id": 4, "ban2_id": 6, "ban3_id": 7, "ban4_id": 8, "ban5_id": 9, "ban6_id": 10 },
            "team3": { "ban0_id": 11, "ban1_id": 12, "ban2_id": 14, "ban3_id": 15, "ban4_id": 16, "ban5_id": 18, "ban6_id": 19 }
        }
    }"#;
    let critical_faction = r#"{
        "player": { "team_name": "dire" }
    }"#;
    assert!(queue.record_and_push_gsi_events(parse_gsi_json_events(nyx_with_wand)));
    assert!(queue.record_and_push_gsi_events(parse_gsi_json_events(fourteen_bans)));
    assert!(queue.record_and_push_gsi_events(parse_gsi_json_events(critical_faction)));

    let reconciled = queue.drain_and_reconcile_gsi();
    let id_pos = reconciled
        .iter()
        .position(|e| {
            matches!(
                e,
                DraftEvent::LocalPlayerHeroDetected { hero_slug }
                    if hero_slug == "npc_dota_hero_nyx_assassin"
            )
        })
        .expect("reconciled batch must include Nyx identity");
    let inv_pos = reconciled
        .iter()
        .position(|e| {
            matches!(
                e,
                DraftEvent::InventoryUpdated {
                    hero_slug: Some(slug),
                    ..
                } if slug == "npc_dota_hero_nyx_assassin"
            )
        })
        .expect("reconciled batch must include Nyx inventory");
    assert!(
        id_pos < inv_pos,
        "reconciled batch must emit Nyx identity ({id_pos}) before Nyx inventory ({inv_pos}): {reconciled:?}"
    );

    for ev in reconciled {
        session.apply_event(ev);
    }
    assert_eq!(session.local_player_hero, Some(HeroId(88)));
    assert_eq!(session.owned_items_owner, Some(HeroId(88)));
    assert!(
        session.active_build_owned_items().contains(&wand_id),
        "Nyx must retain Magic Wand after overflow reconciliation: {:?}",
        session.active_build_owned_items()
    );
}

#[test]
fn gsi_inventory_heartbeat_without_changes_preserves_build_view_hero() {
    use truesight_core::domain::{HeroId, Role};
    use truesight_core::ports::DraftEvent;

    let mut session = AppSession::new().unwrap();
    assert!(execute_command(&mut session, "ally 1 juggernaut").unwrap());
    assert!(execute_command(&mut session, "ally 4 hoodwink").unwrap());
    assert!(execute_command(&mut session, "enemy 1 medusa").unwrap());

    session.apply_event(DraftEvent::LocalPlayerHeroDetected {
        hero_slug: "npc_dota_hero_juggernaut".into(),
    });
    session.apply_event(DraftEvent::InventoryUpdated {
        hero_slug: Some("npc_dota_hero_juggernaut".into()),
        item_slugs: vec!["item_tango".into(), "item_phase_boots".into()],
    });
    assert_eq!(session.local_player_hero, Some(HeroId(8)));
    assert_eq!(session.owned_items_owner, Some(HeroId(8)));

    // User inspects teammate Hoodwink's build in Build view.
    session.select_build_view_hero(HeroId(123));
    assert_eq!(session.build_view_hero, Some(HeroId(123)));
    assert_eq!(
        session.active_build_hero(),
        Some((HeroId(123), Role::SoftSupport))
    );

    // Identical periodic GSI heartbeat (same items, even in swapped slot order) must NOT
    // snap away from the teammate build the user is inspecting.
    session.apply_event(DraftEvent::InventoryUpdated {
        hero_slug: Some("npc_dota_hero_juggernaut".into()),
        item_slugs: vec!["item_phase_boots".into(), "item_tango".into()],
    });
    assert_eq!(
        session.build_view_hero,
        Some(HeroId(123)),
        "unchanged periodic GSI heartbeat must preserve selected build_view_hero"
    );
    assert_eq!(
        session.active_build_hero(),
        Some((HeroId(123), Role::SoftSupport))
    );
}

#[test]
fn gsi_inventory_real_change_clears_build_view_hero_and_returns_to_local_hero() {
    use truesight_core::domain::{HeroId, Role};
    use truesight_core::ports::DraftEvent;

    let mut session = AppSession::new().unwrap();
    assert!(execute_command(&mut session, "ally 1 juggernaut").unwrap());
    assert!(execute_command(&mut session, "ally 4 hoodwink").unwrap());
    assert!(execute_command(&mut session, "enemy 1 medusa").unwrap());

    session.apply_event(DraftEvent::LocalPlayerHeroDetected {
        hero_slug: "npc_dota_hero_juggernaut".into(),
    });
    session.apply_event(DraftEvent::InventoryUpdated {
        hero_slug: Some("npc_dota_hero_juggernaut".into()),
        item_slugs: vec!["item_phase_boots".into()],
    });
    session.select_build_view_hero(HeroId(123));
    assert_eq!(session.build_view_hero, Some(HeroId(123)));

    // Buying/selling a real item changes the local player's inventory -> auto-return to local hero.
    session.apply_event(DraftEvent::InventoryUpdated {
        hero_slug: Some("npc_dota_hero_juggernaut".into()),
        item_slugs: vec!["item_phase_boots".into(), "item_mjollnir".into()],
    });
    assert_eq!(
        session.build_view_hero, None,
        "real local inventory change must clear build_view_hero and auto-return to local player"
    );
    assert_eq!(session.local_player_hero, Some(HeroId(8)));
    assert_eq!(session.owned_items_owner, Some(HeroId(8)));
    assert_eq!(session.active_build_hero(), Some((HeroId(8), Role::Carry)));
}
