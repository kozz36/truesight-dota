//! Item synchronisation from empty and existing caches.

#[test]
fn sync_fetches_and_atomically_publishes_item_constants_and_builds_from_empty_cache() {
    use crate::sync::LocalCacheManager;
    use truesight_core::domain::{Bracket, HeroId, ItemId, ItemPhase, Role};
    use truesight_core::ports::ItemMetaRepository;

    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_sync_items_empty_cache_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let mgr = LocalCacheManager::with_optional_account(tmp_dir.clone(), None);
    let now = 1_795_000_000_u64;
    assert!(mgr.is_meta_stale(now), "empty cache must be stale");

    let hero_stats_json = r#"[
        {"id": 1, "1_pick": 1000, "1_win": 540, "2_pick": 1000, "2_win": 540, "3_pick": 1000, "3_win": 540, "4_pick": 1000, "4_win": 540, "5_pick": 1000, "5_win": 540, "6_pick": 1000, "6_win": 540, "7_pick": 1000, "7_win": 540}
    ]"#;
    let item_constants_json = r#"{
        "pers": {"id": 69, "dname": "Perseverance", "cost": 1400, "components": null},
        "broadsword": {"id": 3, "dname": "Broadsword", "cost": 1000, "components": null},
        "quelling_blade": {"id": 11, "dname": "Quelling Blade", "cost": 100, "components": null},
        "bfury": {"id": 145, "dname": "Battle Fury", "cost": 3900, "components": ["pers", "broadsword", "quelling_blade"]}
    }"#;
    let hero_item_timings_json = r#"[
        {"hero_id": 1, "item": "bfury", "time": 840, "games": "100", "wins": "60"},
        {"hero_id": 2, "item": "blink", "time": 720, "games": "80", "wins": "48"}
    ]"#;

    let msg = mgr
        .sync_from_sources_with(
            false,
            now,
            |url| match url {
                "https://api.opendota.com/api/heroStats" => Ok(hero_stats_json.to_string()),
                "https://api.opendota.com/api/constants/items" => {
                    Ok(item_constants_json.to_string())
                }
                u if u.starts_with("https://api.opendota.com/api/scenarios/itemTimings") => {
                    Ok(hero_item_timings_json.to_string())
                }
                other => Err(truesight_core::ports::PortError(format!(
                    "unexpected URL: {other}"
                ))),
            },
            |_token| Err(truesight_core::ports::PortError("no stratz token".into())),
            |_token, _hero_id| Err(truesight_core::ports::PortError("no stratz token".into())),
        )
        .expect("sync_from_sources_with should succeed");

    assert!(msg.contains("heroStats"), "sync message: {msg}");
    assert!(msg.contains("itemConstants"), "sync message: {msg}");
    assert!(msg.contains("itemBuilds"), "sync message: {msg}");
    assert!(
        mgr.item_constants_json_path().exists(),
        "item_constants.json must be published atomically"
    );
    assert!(
        mgr.hero_item_stats_json_path().exists(),
        "hero_item_stats.json must be published atomically"
    );
    assert!(
        !mgr.is_meta_stale(now + 60),
        "cache must be fresh immediately after sync"
    );

    let repo = mgr.build_item_repository();
    let bfury = repo
        .item_catalog(ItemId(145))
        .expect("Battle Fury should load from cached item_constants.json");
    assert_eq!(bfury.cost, 3900);
    assert_eq!(
        bfury.components,
        vec![ItemId(69), ItemId(3), ItemId(11)],
        "cached item_constants.json must preserve resolved recipe components"
    );

    let am_legend_stats = repo
        .hero_item_stats(HeroId(1), Role::Carry, Bracket::Legend)
        .expect("Anti-Mage Legend item stats should load");
    let am_bfury_legend = am_legend_stats
        .iter()
        .find(|s| s.item_id == ItemId(145))
        .expect("Anti-Mage should have cached Battle Fury timing");
    assert_eq!(am_bfury_legend.phase, ItemPhase::Core);
    assert!((am_bfury_legend.avg_time_mins - 14.0).abs() < 0.01);
    assert_eq!(am_bfury_legend.match_count, 100);
    assert_eq!(am_bfury_legend.win_count, 60);

    let am_divine_stats = repo
        .hero_item_stats(HeroId(1), Role::Carry, Bracket::Divine)
        .expect("Anti-Mage Divine item stats should load");
    let am_bfury_divine = am_divine_stats
        .iter()
        .find(|s| s.item_id == ItemId(145))
        .expect("Anti-Mage Divine should scale unbracketed fallback");
    assert!((am_bfury_divine.avg_time_mins - (14.0 * 0.92)).abs() < 0.02);

    let axe_stats = repo
        .hero_item_stats(HeroId(2), Role::Offlane, Bracket::Divine)
        .expect("Axe item stats should load from multi-hero timings");
    assert!(
        axe_stats.iter().any(|s| s.item_id == ItemId(1)),
        "multi-hero hero_item_stats.json should populate HeroId(2) too"
    );

    // Deleting item_constants.json must make is_meta_stale return true even within 24h TTL.
    std::fs::remove_file(mgr.item_constants_json_path()).unwrap();
    assert!(
        mgr.is_meta_stale(now + 60),
        "missing item_constants.json must mark meta cache stale"
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn sync_from_sources_with_stratz_token_preserves_requested_hero_id_without_row_echo() {
    use crate::sync::{LocalCacheManager, stratz_hero_item_purchases_graphql_payload};
    use truesight_core::domain::{Bracket, HeroId, ItemId, Role};
    use truesight_core::ports::ItemMetaRepository;

    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_sync_stratz_items_no_row_hero_id_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let mut mgr = LocalCacheManager::with_optional_account(tmp_dir.clone(), None);
    mgr.stratz_api_token = Some("eyJhbGciOinone.eyJleHAiOjQxMDI0NDQ4MDB9.sig".to_string());
    mgr.set_target_item_heroes(vec![HeroId(2)]);
    let now = 1_795_000_000_u64;

    let payload = stratz_hero_item_purchases_graphql_payload(2);
    assert!(
        payload.contains("heroId: 2")
            && payload.contains("itemStartingPurchase(")
            && payload.contains("itemBootPurchase(")
            && payload.contains("itemFullPurchase(")
            && payload.contains("HERALD_GUARDIAN")
            && payload.contains("DIVINE_IMMORTAL")
            && !payload.contains("itemStartingPurchase(heroId: 2) { itemId time"),
        "STRATZ item query must target heroId: 2 across all brackets without starting time field, got: {payload}"
    );

    let hero_stats_json = r#"[{"id": 2, "4_pick": 1000, "4_win": 530}]"#;
    let item_constants_json = r#"{
        "blink": {"id": 1, "dname": "Blink Dagger", "cost": 2250, "components": null},
        "blade_mail": {"id": 127, "dname": "Blade Mail", "cost": 2100, "components": null},
        "black_king_bar": {"id": 116, "dname": "Black King Bar", "cost": 4050, "components": null}
    }"#;
    let stratz_items_response = r#"{"data":{"heroStats":{"itemStartingPurchase":[{"itemId":1,"time":-60,"instance":0,"matchCount":1200,"winCount":680,"wasGiven":false}],"itemFullPurchase":[{"itemId":1,"time":720,"instance":0,"matchCount":4200,"winCount":2450},{"itemId":127,"time":980,"instance":0,"matchCount":3900,"winCount":2280},{"itemId":116,"time":1650,"instance":0,"matchCount":2800,"winCount":1720}]}}}"#;

    let mut requested_hero_ids = Vec::new();
    mgr.sync_from_sources_with(
        false,
        now,
        |url| match url {
            "https://api.opendota.com/api/heroStats" => Ok(hero_stats_json.to_string()),
            "https://api.opendota.com/api/constants/items" => Ok(item_constants_json.to_string()),
            other => Err(truesight_core::ports::PortError(format!(
                "unexpected fallback URL when STRATZ succeeded: {other}"
            ))),
        },
        |_token| Ok(r#"{"data":{"heroStats":{"matchUp":[]}}}"#.to_string()),
        |_token, hero_id| {
            requested_hero_ids.push(hero_id);
            assert_eq!(hero_id, 2, "must request HeroId(2) instead of hardcoded 1");
            Ok(stratz_items_response.to_string())
        },
    )
    .expect("sync_from_sources_with with STRATZ token should succeed");

    assert_eq!(requested_hero_ids, vec![2]);

    let stats = mgr
        .build_item_repository()
        .hero_item_stats(HeroId(2), Role::Offlane, Bracket::Archon)
        .expect("Axe (HeroId(2)) item stats must be cached from STRATZ response");
    assert!(
        stats.iter().any(|s| s.item_id == ItemId(1)),
        "expected Blink Dagger (ItemId(1)) in HeroId(2) stats"
    );
    assert!(
        stats.iter().any(|s| s.item_id == ItemId(127)),
        "expected Blade Mail (ItemId(127)) in HeroId(2) stats"
    );
    assert!(
        stats.iter().any(|s| s.item_id == ItemId(116)),
        "expected Black King Bar (ItemId(116)) in HeroId(2) stats"
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn sync_from_sources_with_opendota_fallback_requests_configured_target_hero() {
    use crate::sync::LocalCacheManager;
    use truesight_core::domain::{Bracket, HeroId, ItemId, Role};
    use truesight_core::ports::ItemMetaRepository;

    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_sync_opendota_target_hero_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let mut mgr = LocalCacheManager::with_optional_account(tmp_dir.clone(), None);
    mgr.set_target_item_heroes(vec![HeroId(2)]);
    let now = 1_795_000_000_u64;

    let hero_stats_json = r#"[{"id": 2, "4_pick": 1000, "4_win": 530}]"#;
    let item_constants_json = r#"{
        "blink": {"id": 1, "dname": "Blink Dagger", "cost": 2250, "components": null},
        "blade_mail": {"id": 127, "dname": "Blade Mail", "cost": 2100, "components": null}
    }"#;
    let axe_timings_json = r#"[
        {"hero_id": 2, "item": "blink", "time": 720, "games": "320", "wins": "192"},
        {"hero_id": 2, "item": "blade_mail", "time": 960, "games": "280", "wins": "168"}
    ]"#;

    let mut requested_item_urls = Vec::new();
    mgr.sync_from_sources_with(
        false,
        now,
        |url| match url {
            "https://api.opendota.com/api/heroStats" => Ok(hero_stats_json.to_string()),
            "https://api.opendota.com/api/constants/items" => Ok(item_constants_json.to_string()),
            u if u.starts_with("https://api.opendota.com/api/scenarios/itemTimings") => {
                requested_item_urls.push(u.to_string());
                assert_eq!(
                    u,
                    "https://api.opendota.com/api/scenarios/itemTimings?hero_id=2"
                );
                Ok(axe_timings_json.to_string())
            }
            other => Err(truesight_core::ports::PortError(format!(
                "unexpected URL: {other}"
            ))),
        },
        |_token| Err(truesight_core::ports::PortError("no stratz token".into())),
        |_token, _hero_id| Err(truesight_core::ports::PortError("no stratz token".into())),
    )
    .expect("OpenDota fallback sync for HeroId(2) should succeed");

    assert_eq!(
        requested_item_urls,
        vec!["https://api.opendota.com/api/scenarios/itemTimings?hero_id=2"]
    );
    let stats = mgr
        .build_item_repository()
        .hero_item_stats(HeroId(2), Role::Offlane, Bracket::Archon)
        .expect("HeroId(2) item stats must be cached from OpenDota fallback");
    assert!(stats.iter().any(|s| s.item_id == ItemId(1)));
    assert!(stats.iter().any(|s| s.item_id == ItemId(127)));

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn sync_from_sources_with_accumulates_multiple_target_item_heroes() {
    use crate::sync::LocalCacheManager;
    use truesight_core::domain::{Bracket, HeroId, ItemId, Role};
    use truesight_core::ports::ItemMetaRepository;

    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_sync_multi_target_heroes_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let mut mgr = LocalCacheManager::with_optional_account(tmp_dir.clone(), None);
    mgr.set_target_item_heroes(vec![HeroId(2), HeroId(74)]);
    let now = 1_795_000_000_u64;

    let hero_stats_json =
        r#"[{"id": 2, "4_pick": 1000, "4_win": 530}, {"id": 74, "4_pick": 1000, "4_win": 510}]"#;
    let item_constants_json = r#"{
        "blink": {"id": 1, "dname": "Blink Dagger", "cost": 2250, "components": null},
        "hand_of_midas": {"id": 65, "dname": "Hand of Midas", "cost": 2200, "components": null}
    }"#;

    let mut requested_item_urls = Vec::new();
    mgr.sync_from_sources_with(
        false,
        now,
        |url| match url {
            "https://api.opendota.com/api/heroStats" => Ok(hero_stats_json.to_string()),
            "https://api.opendota.com/api/constants/items" => Ok(item_constants_json.to_string()),
            "https://api.opendota.com/api/scenarios/itemTimings?hero_id=2" => {
                requested_item_urls.push(url.to_string());
                Ok(r#"[{"hero_id": 2, "item": "blink", "time": 720, "games": "300", "wins": "180"}]"#.to_string())
            }
            "https://api.opendota.com/api/scenarios/itemTimings?hero_id=74" => {
                requested_item_urls.push(url.to_string());
                Ok(r#"[{"hero_id": 74, "item": "hand_of_midas", "time": 600, "games": "400", "wins": "220"}]"#.to_string())
            }
            other => Err(truesight_core::ports::PortError(format!(
                "unexpected URL: {other}"
            ))),
        },
        |_token| Err(truesight_core::ports::PortError("no stratz token".into())),
        |_token, _hero_id| Err(truesight_core::ports::PortError("no stratz token".into())),
    )
    .expect("multi-hero sync should succeed");

    assert_eq!(
        requested_item_urls,
        vec![
            "https://api.opendota.com/api/scenarios/itemTimings?hero_id=2",
            "https://api.opendota.com/api/scenarios/itemTimings?hero_id=74",
        ]
    );
    let repo = mgr.build_item_repository();
    let axe_stats = repo
        .hero_item_stats(HeroId(2), Role::Offlane, Bracket::Archon)
        .expect("HeroId(2) stats must be cached");
    assert!(axe_stats.iter().any(|s| s.item_id == ItemId(1)));
    let invoker_stats = repo
        .hero_item_stats(HeroId(74), Role::Mid, Bracket::Archon)
        .expect("HeroId(74) stats must be cached");
    assert!(invoker_stats.iter().any(|s| s.item_id == ItemId(65)));

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn sync_partial_stratz_buckets_keeps_opendota_fallback_for_uncovered_brackets() {
    use crate::sync::LocalCacheManager;
    use truesight_core::domain::{Bracket, HeroId, ItemId, Role};
    use truesight_core::math::recommend_item_build;

    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_partial_stratz_fallback_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();

    let mut mgr = LocalCacheManager::with_optional_account(tmp_dir.clone(), None);
    mgr.stratz_api_token = Some("eyJhbGciOinone.eyJleHAiOjQxMDI0NDQ4MDB9.sig".to_string());
    mgr.set_target_item_hero_roles(vec![(HeroId(32), Role::Mid)]);

    // Partial cache with ONLY DIVINE_IMMORTAL and no unbracketed fallback must stay uncached when STRATZ token is active.
    std::fs::write(
        tmp_dir.join("hero_item_stats.json"),
        r#"[{"heroId":32,"role":"Mid","bracket":"DIVINE_IMMORTAL","itemStartingPurchase":[],"itemFullPurchase":[{"itemId":1097,"phase":"Late","timeSecs":1560,"instance":0,"matchCount":900,"winCount":540}]}]"#,
    )
    .unwrap();
    assert!(
        mgr.is_target_item_heroes_uncached(),
        "single-bucket STRATZ cache without fallback must be treated as uncached for uncovered brackets"
    );

    // Start from empty cache and return DI-only from STRATZ alongside valid OpenDota fallback.
    let _ = std::fs::remove_file(tmp_dir.join("hero_item_stats.json"));
    let now = 1_795_000_000_u64;
    let hero_stats_json = r#"[{"id": 32, "4_pick": 1000, "4_win": 530}]"#;
    let item_constants_json = r#"{
        "diffusal_blade": {"id": 174, "dname": "Diffusal Blade", "cost": 2500, "components": ["blade_of_alacrity", "robe"]},
        "disperser": {"id": 1097, "dname": "Disperser", "cost": 6100, "components": ["diffusal_blade", "eagle"]},
        "greater_crit": {"id": 141, "dname": "Daedalus", "cost": 5100, "components": ["lesser_crit", "demon_edge"]},
        "manta": {"id": 147, "dname": "Manta Style", "cost": 4550, "components": ["yasha", "diadem"]},
        "butterfly": {"id": 139, "dname": "Butterfly", "cost": 4975, "components": ["eagle"]}
    }"#;
    let partial_stratz = r#"{
        "data": {
            "heroStats": {
                "hgStart": [], "hgBoot": [], "hgFull": [],
                "caStart": [], "caBoot": [], "caFull": [],
                "laStart": [], "laBoot": [], "laFull": [],
                "diStart": [],
                "diBoot": [{"itemId": 63, "time": 420000, "matchCount": 1000, "winCount": 550}],
                "diFull": [
                    {"itemId": 174, "time": 14, "matchCount": 1000, "winCount": 570},
                    {"itemId": 1097, "time": 26, "matchCount": 900, "winCount": 540},
                    {"itemId": 141, "time": 31, "matchCount": 820, "winCount": 490}
                ]
            }
        }
    }"#;
    let opendota_timings = r#"[
        {"hero_id": 32, "item": "diffusal_blade", "time": 960, "games": "1200", "wins": "660"},
        {"hero_id": 32, "item": "manta", "time": 1440, "games": "1100", "wins": "630"},
        {"hero_id": 32, "item": "butterfly", "time": 1920, "games": "800", "wins": "490"}
    ]"#;
    let opendota_popularity = r#"{"start_game_items":{"44":900},"early_game_items":{"63":1200},"mid_game_items":{},"late_game_items":{}}"#;

    let mut timings_calls = 0_usize;
    mgr.sync_from_sources_with_role_items(
        false,
        now,
        |url| match url {
            "https://api.opendota.com/api/heroStats" => Ok(hero_stats_json.to_string()),
            "https://api.opendota.com/api/constants/items" => Ok(item_constants_json.to_string()),
            "https://api.opendota.com/api/scenarios/itemTimings?hero_id=32" => {
                timings_calls += 1;
                Ok(opendota_timings.to_string())
            }
            "https://api.opendota.com/api/heroes/32/itemPopularity" => {
                Ok(opendota_popularity.to_string())
            }
            other => Err(truesight_core::ports::PortError(format!(
                "unexpected URL {other}"
            ))),
        },
        |_token| Ok(r#"{"data":{"heroStats":{"matchUp":[]}}}"#.to_string()),
        |_token, hero_id, role| {
            assert_eq!(hero_id, 32);
            assert_eq!(role, Some(Role::Mid));
            Ok(partial_stratz.to_string())
        },
    )
    .expect("partial STRATZ sync with OpenDota fallback should succeed");

    assert!(
        timings_calls >= 1,
        "partial STRATZ response leaving uncovered buckets must still fetch OpenDota fallback"
    );
    assert!(
        !mgr.is_target_item_heroes_uncached(),
        "once partial STRATZ buckets + OpenDota fallback are persisted, resync check must converge"
    );

    let repo = mgr.build_item_repository();
    let enemies = [None; 5];
    let divine_build = recommend_item_build(
        &repo,
        HeroId(32),
        Role::Mid,
        Bracket::Divine,
        &enemies,
        &[],
        300,
    )
    .unwrap();
    let herald_build = recommend_item_build(
        &repo,
        HeroId(32),
        Role::Mid,
        Bracket::Herald,
        &enemies,
        &[],
        300,
    )
    .unwrap();

    assert!(
        divine_build.steps.iter().any(|s| s.item_id == ItemId(1097))
            && divine_build.steps.iter().all(|s| s.item_id != ItemId(139)),
        "covered Divine bracket must use exact STRATZ DI data (Disperser 1097): {:?}",
        divine_build.steps
    );
    assert!(
        herald_build.steps.iter().any(|s| s.item_id == ItemId(147))
            && herald_build.steps.iter().any(|s| s.item_id == ItemId(139))
            && herald_build.steps.iter().all(|s| s.item_id != ItemId(1097)),
        "uncovered Herald bracket must use OpenDota fallback (Manta 147 / Butterfly 139) rather than embedded snapshot: {:?}",
        herald_build.steps
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
