//! OpenDota and STRATZ item parsers.

#[test]
fn item_sync_parsers_decode_stratz_opendota_and_fallback_offline() {
    use crate::item_repo::SeededItemMetaRepository;
    use crate::sync::{
        LocalCacheManager, parse_opendota_item_constants_json, parse_opendota_item_timings_json,
        parse_stratz_hero_item_purchase_json,
    };
    use truesight_core::domain::{Bracket, HeroId, ItemId, ItemPhase, Role};
    use truesight_core::ports::ItemMetaRepository;

    let opendota_constants = r#"{
        "blink": {"id": 1, "dname": "Blink Dagger", "cost": 2250, "components": null},
        "bfury": {"id": 145, "dname": "Battle Fury", "cost": 4100, "components": ["pers", "broadsword"]}
    }"#;
    let parsed_od = parse_opendota_item_constants_json(opendota_constants);
    assert_eq!(parsed_od.len(), 2);
    let bfury_od = parsed_od
        .iter()
        .find(|e| e.id == ItemId(145))
        .expect("Battle Fury should be parsed from OpenDota constants");
    assert_eq!(bfury_od.slug, "bfury");
    assert_eq!(bfury_od.cost, 4100);

    let stratz_constants = r#"{
        "data": {
            "constants": {
                "items": [
                    {"id": 145, "name": "item_bfury", "displayName": "Battle Fury", "stat": {"cost": 4100, "isRecipe": false}, "components": [{"componentId": 69}]}
                ]
            }
        }
    }"#;
    let parsed_stratz_const = parse_opendota_item_constants_json(stratz_constants);
    assert_eq!(parsed_stratz_const.len(), 1);
    assert_eq!(parsed_stratz_const[0].id, ItemId(145));
    assert_eq!(parsed_stratz_const[0].slug, "bfury");
    assert_eq!(parsed_stratz_const[0].components, vec![ItemId(69)]);

    let stratz_purchases = r#"{
        "itemStartingPurchase": [
            {"itemId": 11, "time": -60, "instance": 1, "matchCount": 1000, "winCount": 530, "wasGiven": false},
            {"itemId": 44, "time": -60, "instance": 1, "matchCount": 900, "winCount": 470, "wasGiven": true}
        ],
        "itemFullPurchase": [
            {"itemId": 63, "time": 420, "instance": 1, "matchCount": 1200, "winCount": 640},
            {"itemId": 145, "time": 960, "instance": 1, "matchCount": 1100, "winCount": 610},
            {"itemId": 160, "time": 1800, "instance": 1, "matchCount": 700, "winCount": 420}
        ]
    }"#;
    let stratz_stats = parse_stratz_hero_item_purchase_json(stratz_purchases);
    assert!(
        stratz_stats
            .iter()
            .any(|s| s.item_id == ItemId(11) && s.phase == ItemPhase::Starting)
    );
    assert!(
        !stratz_stats.iter().any(|s| s.item_id == ItemId(44)),
        "wasGiven: true starting items should be excluded"
    );
    assert!(
        stratz_stats
            .iter()
            .any(|s| s.item_id == ItemId(63) && s.phase == ItemPhase::Early)
    );
    assert!(
        stratz_stats
            .iter()
            .any(|s| s.item_id == ItemId(145) && s.phase == ItemPhase::Core)
    );
    assert!(
        stratz_stats
            .iter()
            .any(|s| s.item_id == ItemId(160) && s.phase == ItemPhase::Late)
    );

    let base_repo = SeededItemMetaRepository::default();
    let od_timings = r#"[
        {"hero_id": 1, "item": "bfury", "time": 900, "games": "45", "wins": "25"}
    ]"#;
    let timings_stats = parse_opendota_item_timings_json(od_timings, &base_repo);
    assert_eq!(timings_stats.len(), 1);
    assert_eq!(timings_stats[0].item_id, ItemId(145));
    assert!((timings_stats[0].avg_time_mins - 15.0).abs() < 0.01);
    assert_eq!(timings_stats[0].phase, ItemPhase::Core);

    let tmp_dir = std::env::temp_dir().join("truesight_item_cache_test");
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let mgr = LocalCacheManager::with_dir(tmp_dir.clone(), 0);
    let fallback_repo = mgr.build_item_repository();
    assert!(fallback_repo.item_catalog(ItemId(145)).is_some());
    assert!(
        !fallback_repo
            .hero_item_stats(HeroId(1), Role::Carry, Bracket::Legend)
            .unwrap()
            .is_empty()
    );

    mgr.write_cached_game_patch("7.40b").unwrap();
    assert_eq!(mgr.read_cached_game_patch().as_deref(), Some("7.40b"));

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn item_catalog_and_opendota_parser_preserve_components_and_canonical_ids() {
    use crate::item_repo::SeededItemMetaRepository;
    use crate::sync::parse_opendota_item_constants_json;
    use std::collections::HashSet;
    use truesight_core::domain::ItemId;
    use truesight_core::ports::ItemMetaRepository;

    let opendota_json = r#"{
        "pers": {"id": 69, "dname": "Perseverance", "cost": 1400, "components": null},
        "bfury": {"id": 145, "dname": "Battle Fury", "cost": 3900, "components": ["pers", "broadsword", "quelling_blade"]},
        "pipe": {"id": 90, "dname": "Pipe of Insight", "cost": 3725, "components": ["ring_of_tarrasque", "item_cloak", "shawl", ""]}
    }"#;
    let parsed = parse_opendota_item_constants_json(opendota_json);
    let bfury = parsed
        .iter()
        .find(|e| e.id == ItemId(145))
        .expect("bfury should parse");
    assert_eq!(
        bfury.components,
        vec![ItemId(69), ItemId(3), ItemId(11)],
        "bfury components should resolve both in-payload and embedded fallback slugs"
    );
    let pipe = parsed
        .iter()
        .find(|e| e.id == ItemId(90))
        .expect("pipe should parse");
    assert_eq!(
        pipe.components,
        vec![ItemId(279), ItemId(31), ItemId(1848)],
        "pipe components should strip item_ prefix and ignore empty strings"
    );

    let repo = SeededItemMetaRepository::default();
    let soul_ring = repo
        .item_catalog(ItemId(178))
        .expect("178 must be Soul Ring");
    assert_eq!(soul_ring.slug, "soul_ring");
    assert_eq!(soul_ring.display_name, "Soul Ring");
    assert_eq!(soul_ring.cost, 805);

    let cloak = repo.item_catalog(ItemId(31)).expect("31 must be Cloak");
    assert_eq!(cloak.slug, "cloak");
    assert_eq!(cloak.display_name, "Cloak");
    assert_eq!(cloak.cost, 900);

    let relic = repo
        .item_catalog(ItemId(54))
        .expect("54 must be Sacred Relic");
    assert_eq!(relic.slug, "relic");
    assert_eq!(relic.display_name, "Sacred Relic");
    assert_eq!(relic.cost, 3400);

    let rapier = repo
        .item_catalog(ItemId(133))
        .expect("133 must be Divine Rapier");
    assert_eq!(rapier.slug, "rapier");
    assert_eq!(rapier.display_name, "Divine Rapier");
    assert_eq!(rapier.cost, 5600);
    assert_eq!(rapier.components, vec![ItemId(54), ItemId(51)]);

    let mut seen_ids = HashSet::new();
    let mut seen_slugs = HashSet::new();
    for raw_id in 1..=5000u16 {
        if let Some(entry) = repo.item_catalog(ItemId(raw_id)) {
            assert!(seen_ids.insert(entry.id), "duplicate ItemId {:?}", entry.id);
            assert!(
                seen_slugs.insert(entry.slug.clone()),
                "duplicate slug {}",
                entry.slug
            );
            for comp_id in &entry.components {
                let comp = repo.item_catalog(*comp_id).unwrap_or_else(|| {
                    panic!(
                        "component {:?} of {} ({:?}) missing from EMBEDDED_ITEM_CATALOG",
                        comp_id, entry.slug, entry.id
                    )
                });
                assert!(
                    !comp.is_recipe,
                    "component {:?} of {} must not be a recipe",
                    comp_id, entry.slug
                );
            }
        }
    }
}

#[test]
fn opendota_item_timings_aggregates_weighted_times_and_item_popularity_parses_phases() {
    use crate::item_repo::SeededItemMetaRepository;
    use crate::sync::{parse_opendota_item_popularity_json, parse_opendota_item_timings_json};
    use truesight_core::domain::{Bracket, HeroId, HeroItemStat, ItemId, ItemPhase, Role};
    use truesight_core::ports::ItemMetaRepository;

    let repo = SeededItemMetaRepository::default();
    let multi_bucket_timings = r#"[
        {"hero_id": 88, "item": "arcane_boots", "time": 420, "games": "60", "wins": "36"},
        {"hero_id": 88, "item": "arcane_boots", "time": 720, "games": "40", "wins": "22"}
    ]"#;
    let parsed_timings = parse_opendota_item_timings_json(multi_bucket_timings, &repo);
    assert_eq!(parsed_timings.len(), 1);
    assert_eq!(parsed_timings[0].item_id, ItemId(180));
    assert_eq!(parsed_timings[0].match_count, 100);
    assert_eq!(parsed_timings[0].win_count, 58);
    // Weighted average: (60 * 7m + 40 * 12m) / 100 = 9.0m
    assert!((parsed_timings[0].avg_time_mins - 9.0).abs() < 0.05);
    assert_eq!(parsed_timings[0].phase, ItemPhase::Early);

    let pop_json = r#"{
        "start_game_items": {"44": 90, "34": 60, "38": 75, "9999": 40, "4204": 50},
        "early_game_items": {"180": 80, "46": 190, "44": 150, "40": 140, "38": 120, "8": 210, "69": 180, "9999": 110},
        "mid_game_items": {"1107": 45, "104": 30, "30": 95, "43": 85, "90": 70, "24": 300, "51": 280, "52": 260, "53": 240},
        "late_game_items": {"108": 25}
    }"#;
    let pop_stats = parse_opendota_item_popularity_json(pop_json, &repo);
    assert!(
        pop_stats
            .iter()
            .any(|s| s.item_id == ItemId(44) && s.phase == ItemPhase::Starting)
    );
    assert!(
        pop_stats
            .iter()
            .any(|s| s.item_id == ItemId(38) && s.phase == ItemPhase::Starting),
        "Clarity (38) must be accepted in Starting"
    );
    for forbidden_id in [4204_u16, 9999, 46, 30, 40, 43, 90, 8, 24, 51, 52, 53, 69] {
        assert!(
            !pop_stats.iter().any(|s| s.item_id == ItemId(forbidden_id)),
            "uncataloged/consumable/detection/counter/component item {forbidden_id} must be excluded from itemPopularity"
        );
    }
    assert!(
        !pop_stats
            .iter()
            .any(|s| matches!(s.item_id.0, 44 | 38) && s.phase != ItemPhase::Starting),
        "lane consumables (Tango/Clarity) must never leak into Early/Core/Late from itemPopularity"
    );

    // Cached STRATZ custom_hero_stats with raw Secret Shop / Basic components must filter them
    // out of Early/Core/Late while keeping standalone Blink (1)/Shard (609) & completed items.
    let mut custom_repo = SeededItemMetaRepository::default();
    custom_repo.custom_hero_stats.push((
        HeroId(41),
        None,
        None,
        vec![
            HeroItemStat {
                item_id: ItemId(24), // Ultimate Orb
                phase: ItemPhase::Late,
                avg_time_mins: 26.5,
                match_count: 67,
                win_count: 54,
            },
            HeroItemStat {
                item_id: ItemId(51), // Demon Edge
                phase: ItemPhase::Core,
                avg_time_mins: 24.2,
                match_count: 63,
                win_count: 40,
            },
            HeroItemStat {
                item_id: ItemId(69), // Perseverance
                phase: ItemPhase::Early,
                avg_time_mins: 11.0,
                match_count: 380,
                win_count: 190,
            },
            HeroItemStat {
                item_id: ItemId(1), // Blink Dagger (standalone allowed)
                phase: ItemPhase::Core,
                avg_time_mins: 18.0,
                match_count: 120,
                win_count: 70,
            },
            HeroItemStat {
                item_id: ItemId(609), // Aghanim's Shard (standalone allowed)
                phase: ItemPhase::Core,
                avg_time_mins: 20.0,
                match_count: 200,
                win_count: 130,
            },
            HeroItemStat {
                item_id: ItemId(145), // Battle Fury (completed)
                phase: ItemPhase::Core,
                avg_time_mins: 17.4,
                match_count: 359,
                win_count: 165,
            },
            HeroItemStat {
                item_id: ItemId(147), // Manta Style (completed)
                phase: ItemPhase::Core,
                avg_time_mins: 23.0,
                match_count: 293,
                win_count: 152,
            },
        ],
    ));
    let void_stats = custom_repo
        .hero_item_stats(HeroId(41), Role::Carry, Bracket::Ancient)
        .unwrap();
    for raw_id in [24_u16, 51, 69] {
        assert!(
            void_stats.iter().all(|s| s.item_id != ItemId(raw_id)),
            "raw component #{raw_id} must be filtered from cached Void progression: {void_stats:?}"
        );
    }
    for kept_id in [1_u16, 609, 145, 147] {
        assert!(
            void_stats.iter().any(|s| s.item_id == ItemId(kept_id)),
            "standalone/completed item #{kept_id} must stay in cached Void progression"
        );
    }
    assert!(
        pop_stats
            .iter()
            .any(|s| s.item_id == ItemId(1107) && s.phase == ItemPhase::Core)
    );
    assert!(
        pop_stats
            .iter()
            .any(|s| s.item_id == ItemId(108) && s.phase == ItemPhase::Late)
    );

    // Curated hero-specific progressions and role-filtered situational items:
    let nyx_pos4 = repo
        .hero_item_stats(HeroId(88), Role::SoftSupport, Bracket::Ancient)
        .unwrap();
    assert!(
        nyx_pos4
            .iter()
            .any(|s| s.item_id == ItemId(1107) && s.phase == ItemPhase::Core)
    );
    assert!(
        nyx_pos4
            .iter()
            .all(|s| s.item_id != ItemId(90) && s.item_id != ItemId(145))
    );

    let troll_pos1 = repo
        .hero_item_stats(HeroId(95), Role::Carry, Bracket::Ancient)
        .unwrap();
    assert!(
        troll_pos1
            .iter()
            .any(|s| s.item_id == ItemId(145) && s.phase == ItemPhase::Core)
    );
    assert!(
        troll_pos1
            .iter()
            .all(|s| s.item_id != ItemId(30) && s.item_id != ItemId(90))
    );
}

// Real 7.42 `/api/scenarios/itemTimings?hero_id=1` rows (trimmed to five items, all time buckets kept).
const OPENDOTA_7_42_ITEM_TIMINGS_HERO_1: &str = "[{\"hero_id\":1,\"item\":\"bfury\",\"time\":450,\"games\":\"11\",\"wins\":\"8\"},{\"hero_id\":1,\"item\":\"pers\",\"time\":450,\"games\":\"132\",\"wins\":\"84\"},{\"hero_id\":1,\"item\":\"power_treads\",\"time\":450,\"games\":\"1215\",\"wins\":\"646\"},{\"hero_id\":1,\"item\":\"bfury\",\"time\":600,\"games\":\"39\",\"wins\":\"25\"},{\"hero_id\":1,\"item\":\"pers\",\"time\":600,\"games\":\"411\",\"wins\":\"240\"},{\"hero_id\":1,\"item\":\"power_treads\",\"time\":600,\"games\":\"388\",\"wins\":\"178\"},{\"hero_id\":1,\"item\":\"bfury\",\"time\":720,\"games\":\"184\",\"wins\":\"122\"},{\"hero_id\":1,\"item\":\"pers\",\"time\":720,\"games\":\"375\",\"wins\":\"195\"},{\"hero_id\":1,\"item\":\"power_treads\",\"time\":720,\"games\":\"76\",\"wins\":\"32\"},{\"hero_id\":1,\"item\":\"bfury\",\"time\":900,\"games\":\"848\",\"wins\":\"484\"},{\"hero_id\":1,\"item\":\"black_king_bar\",\"time\":900,\"games\":\"2\",\"wins\":\"1\"},{\"hero_id\":1,\"item\":\"pers\",\"time\":900,\"games\":\"514\",\"wins\":\"264\"},{\"hero_id\":1,\"item\":\"power_treads\",\"time\":900,\"games\":\"65\",\"wins\":\"32\"},{\"hero_id\":1,\"item\":\"bfury\",\"time\":1200,\"games\":\"556\",\"wins\":\"204\"},{\"hero_id\":1,\"item\":\"black_king_bar\",\"time\":1200,\"games\":\"3\",\"wins\":\"2\"},{\"hero_id\":1,\"item\":\"pers\",\"time\":1200,\"games\":\"250\",\"wins\":\"78\"},{\"hero_id\":1,\"item\":\"power_treads\",\"time\":1200,\"games\":\"42\",\"wins\":\"15\"},{\"hero_id\":1,\"item\":\"bfury\",\"time\":1500,\"games\":\"18\",\"wins\":\"3\"},{\"hero_id\":1,\"item\":\"black_king_bar\",\"time\":1500,\"games\":\"11\",\"wins\":\"6\"},{\"hero_id\":1,\"item\":\"pers\",\"time\":1500,\"games\":\"31\",\"wins\":\"12\"},{\"hero_id\":1,\"item\":\"power_treads\",\"time\":1500,\"games\":\"3\",\"wins\":\"2\"},{\"hero_id\":1,\"item\":\"satanic\",\"time\":1500,\"games\":\"7\",\"wins\":\"5\"},{\"hero_id\":1,\"item\":\"bfury\",\"time\":1800,\"games\":\"2\",\"wins\":\"0\"},{\"hero_id\":1,\"item\":\"black_king_bar\",\"time\":1800,\"games\":\"56\",\"wins\":\"33\"},{\"hero_id\":1,\"item\":\"pers\",\"time\":1800,\"games\":\"23\",\"wins\":\"15\"},{\"hero_id\":1,\"item\":\"power_treads\",\"time\":1800,\"games\":\"1\",\"wins\":\"0\"},{\"hero_id\":1,\"item\":\"satanic\",\"time\":1800,\"games\":\"5\",\"wins\":\"3\"}]";

// Real 7.42 `/api/heroes/86/itemPopularity` payload (first five items per section).
const OPENDOTA_7_42_ITEM_POPULARITY_HERO_86: &str = "{\"start_game_items\":{\"11\":5,\"15\":6,\"16\":176,\"20\":69,\"27\":5},\"early_game_items\":{\"4\":1,\"29\":98,\"41\":2,\"63\":1,\"77\":4},\"mid_game_items\":{\"1\":38,\"5\":1,\"21\":2,\"22\":2,\"23\":11},\"late_game_items\":{\"1\":46,\"48\":6,\"54\":2,\"58\":2,\"100\":7}}";

#[test]
fn opendota_7_42_item_timings_keep_the_full_game_volume_of_progression_items() {
    let catalog = crate::item_repo::SeededItemMetaRepository::default();
    let stats =
        crate::sync::parse_opendota_item_timings_json(OPENDOTA_7_42_ITEM_TIMINGS_HERO_1, &catalog);
    let by_slug = |slug: &str| {
        let id = catalog
            .item_by_slug(slug)
            .unwrap_or_else(|| panic!("{slug} not in catalog"))
            .id;
        stats.iter().find(|s| s.item_id == id)
    };
    // Every time bucket of an item is summed: nothing is capped, deduplicated or thresholded away.
    let treads = by_slug("power_treads").expect("Power Treads");
    assert_eq!((treads.match_count, treads.win_count), (1790, 905));
    assert!(
        (treads.avg_time_mins - 8.841).abs() < 0.01,
        "{}",
        treads.avg_time_mins
    );
    let bfury = by_slug("bfury").expect("Battle Fury");
    assert_eq!((bfury.match_count, bfury.win_count), (1658, 846));
    // 72 games over 4 buckets, even though only a handful of games sit in each late bucket.
    assert_eq!(by_slug("black_king_bar").map(|s| s.match_count), Some(72));
    assert_eq!(by_slug("satanic").map(|s| s.match_count), Some(12));
    // Components such as Perseverance are intentionally not build steps, however popular.
    assert!(
        by_slug("pers").is_none(),
        "components must not become primary build steps"
    );
}

#[test]
fn opendota_7_42_item_popularity_keeps_raw_counts_for_every_phase() {
    let catalog = crate::item_repo::SeededItemMetaRepository::default();
    let stats = crate::sync::parse_opendota_item_popularity_json(
        OPENDOTA_7_42_ITEM_POPULARITY_HERO_86,
        &catalog,
    );
    let count = |id: u16| {
        stats
            .iter()
            .find(|s| s.item_id.0 == id)
            .map(|s| (s.phase, s.match_count))
    };
    assert_eq!(
        count(16),
        Some((truesight_core::domain::ItemPhase::Starting, 176))
    );
    assert_eq!(
        count(20),
        Some((truesight_core::domain::ItemPhase::Starting, 69))
    );
    // Boots of Speed (29) is a component, so even 98 early purchases do not make it a timed build step.
    assert_eq!(count(29), None);
    // Blink Dagger appears in both the mid and late sections: it keeps the earliest section's count.
    assert_eq!(
        count(1),
        Some((truesight_core::domain::ItemPhase::Core, 38))
    );
    assert!(
        stats
            .iter()
            .all(|s| s.match_count > 0 && s.win_count <= s.match_count)
    );
}
