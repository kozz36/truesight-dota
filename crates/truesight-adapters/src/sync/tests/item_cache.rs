//! Cached item statistics by hero, role and medal.

#[test]
fn hero_item_stats_v2_cache_roundtrips_role_bracket_and_scales_unbracketed_fallback() {
    use crate::sync::LocalCacheManager;
    use truesight_core::domain::{Bracket, HeroId, ItemId, Role};
    use truesight_core::ports::ItemMetaRepository;

    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_v2_item_cache_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let mut mgr = LocalCacheManager::with_optional_account(tmp_dir.clone(), None);
    mgr.stratz_api_token = Some("eyJhbGciOinone.eyJleHAiOjQxMDI0NDQ4MDB9.sig".to_string());
    mgr.set_target_item_hero_roles(vec![(HeroId(32), Role::Mid)]);
    assert_eq!(mgr.target_item_hero_ids, vec![HeroId(32)]);
    assert!(mgr.is_target_item_heroes_uncached());

    let now = 1_795_000_000_u64;
    let hero_stats_json = r#"[{"id": 32, "4_pick": 1000, "4_win": 530}]"#;
    let item_constants_json = r#"{
        "diffusal_blade": {"id": 174, "dname": "Diffusal Blade", "cost": 2500, "components": ["blade_of_alacrity", "robe"]},
        "disperser": {"id": 1097, "dname": "Disperser", "cost": 6100, "components": ["diffusal_blade", "eagle"]},
        "manta": {"id": 147, "dname": "Manta Style", "cost": 4550, "components": ["yasha", "diadem"]},
        "phylactery": {"id": 1107, "dname": "Phylactery", "cost": 2600, "components": ["pers", "diadem"]}
    }"#;
    let stratz_aliased = r#"{
        "data": {
            "heroStats": {
                "hgStart": [],
                "hgBoot": [{"itemId": 63, "time": 660000, "matchCount": 1000, "winCount": 510}],
                "hgFull": [
                    {"itemId": 174, "time": 18, "matchCount": 1000, "winCount": 520},
                    {"itemId": 1107, "time": 20, "matchCount": 900, "winCount": 490}
                ],
                "caStart": [],
                "caBoot": [{"itemId": 63, "time": 540000, "matchCount": 1000, "winCount": 520}],
                "caFull": [{"itemId": 174, "time": 16, "matchCount": 1000, "winCount": 530}],
                "laStart": [],
                "laBoot": [{"itemId": 63, "time": 510000, "matchCount": 1000, "winCount": 540}],
                "laFull": [{"itemId": 174, "time": 15, "matchCount": 1000, "winCount": 560}],
                "diStart": [],
                "diBoot": [{"itemId": 63, "time": 420000, "matchCount": 1000, "winCount": 550}],
                "diFull": [
                    {"itemId": 174, "time": 14, "matchCount": 1000, "winCount": 570},
                    {"itemId": 1097, "time": 26, "matchCount": 900, "winCount": 540}
                ]
            }
        }
    }"#;

    mgr.sync_from_sources_with_role_items(
        false,
        now,
        |url| match url {
            "https://api.opendota.com/api/heroStats" => Ok(hero_stats_json.to_string()),
            "https://api.opendota.com/api/constants/items" => Ok(item_constants_json.to_string()),
            other => Err(truesight_core::ports::PortError(format!(
                "unexpected {other}"
            ))),
        },
        |_token| Ok(r#"{"data":{"heroStats":{"matchUp":[]}}}"#.to_string()),
        |_token, hero_id, role| {
            assert_eq!(hero_id, 32);
            assert_eq!(role, Some(Role::Mid));
            Ok(stratz_aliased.to_string())
        },
    )
    .expect("v2 role-bracketed STRATZ sync should succeed");

    assert!(
        !mgr.is_target_item_heroes_uncached(),
        "cached (HeroId(32), Mid) with STRATZ buckets should mark hero+role cached"
    );
    mgr.set_target_item_hero_roles(vec![(HeroId(32), Role::SoftSupport)]);
    assert!(
        mgr.is_target_item_heroes_uncached(),
        "requesting uncached SoftSupport role on same hero must mark uncached"
    );

    let repo = mgr.build_item_repository();
    let herald = repo
        .hero_item_stats(HeroId(32), Role::Mid, Bracket::Herald)
        .unwrap();
    let divine = repo
        .hero_item_stats(HeroId(32), Role::Mid, Bracket::Divine)
        .unwrap();
    let immortal = repo
        .hero_item_stats(HeroId(32), Role::Mid, Bracket::Immortal)
        .unwrap();

    assert!(herald.iter().any(|s| s.item_id == ItemId(1107)));
    assert!(!divine.iter().any(|s| s.item_id == ItemId(1107)));
    assert!(divine.iter().any(|s| s.item_id == ItemId(1097)));

    let div_diff = divine
        .iter()
        .find(|s| s.item_id == ItemId(174))
        .unwrap()
        .avg_time_mins;
    let imm_diff = immortal
        .iter()
        .find(|s| s.item_id == ItemId(174))
        .unwrap()
        .avg_time_mins;
    assert!(
        div_diff > imm_diff,
        "intra-bucket scaling must keep Divine ({div_diff}) > Immortal ({imm_diff})"
    );

    // Unbracketed custom_hero_stats fallback must still scale by bracket_timing_scale.
    let mut unbracketed_repo = crate::item_repo::SeededItemMetaRepository::default();
    unbracketed_repo.custom_hero_stats.push((
        HeroId(99),
        None,
        None,
        vec![truesight_core::domain::HeroItemStat {
            item_id: ItemId(1),
            phase: truesight_core::domain::ItemPhase::Core,
            avg_time_mins: 15.0,
            match_count: 500,
            win_count: 270,
        }],
    ));
    let u_herald = unbracketed_repo
        .hero_item_stats(HeroId(99), Role::Offlane, Bracket::Herald)
        .unwrap();
    let u_legend = unbracketed_repo
        .hero_item_stats(HeroId(99), Role::Offlane, Bracket::Legend)
        .unwrap();
    let u_immortal = unbracketed_repo
        .hero_item_stats(HeroId(99), Role::Offlane, Bracket::Immortal)
        .unwrap();
    let t_herald = u_herald
        .iter()
        .find(|s| s.item_id == ItemId(1))
        .unwrap()
        .avg_time_mins;
    let t_legend = u_legend
        .iter()
        .find(|s| s.item_id == ItemId(1))
        .unwrap()
        .avg_time_mins;
    let t_immortal = u_immortal
        .iter()
        .find(|s| s.item_id == ItemId(1))
        .unwrap()
        .avg_time_mins;
    assert!(
        t_herald > t_legend && t_legend > t_immortal,
        "unbracketed cached fallback must scale Herald ({t_herald}) > Legend ({t_legend}) > Immortal ({t_immortal})"
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn hero_item_stats_v2_cache_preserves_early_boot_phase_and_support_core_phase_on_roundtrip() {
    use crate::sync::{LocalCacheManager, parse_stratz_live_bracketed_item_purchases_json};
    use truesight_core::domain::{Bracket, HeroId, ItemId, ItemPhase, Role};
    use truesight_core::math::recommend_item_build;
    use truesight_core::ports::ItemMetaRepository;

    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_v2_phase_roundtrip_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let mut mgr = LocalCacheManager::with_optional_account(tmp_dir.clone(), None);
    mgr.stratz_api_token = Some("eyJhbGciOinone.eyJleHAiOjQxMDI0NDQ4MDB9.sig".to_string());
    mgr.set_target_item_hero_roles(vec![(HeroId(79), Role::SoftSupport)]);

    let stratz_payload = r#"{
        "data": {
            "heroStats": {
                "hgStart": [],
                "hgBoot": [{"itemId": 48, "time": 780000, "matchCount": 1000, "winCount": 560}],
                "hgFull": [
                    {"itemId": 1, "time": 21, "matchCount": 1200, "winCount": 670},
                    {"itemId": 232, "time": 26, "matchCount": 1100, "winCount": 610},
                    {"itemId": 254, "time": 27, "matchCount": 950, "winCount": 510},
                    {"itemId": 100, "time": 32, "matchCount": 800, "winCount": 460}
                ],
                "caStart": [], "caBoot": [], "caFull": [],
                "laStart": [],
                "laBoot": [{"itemId": 48, "time": 780000, "matchCount": 1000, "winCount": 560}],
                "laFull": [
                    {"itemId": 1, "time": 21, "matchCount": 1200, "winCount": 670},
                    {"itemId": 232, "time": 26, "matchCount": 1100, "winCount": 610},
                    {"itemId": 254, "time": 27, "matchCount": 950, "winCount": 510},
                    {"itemId": 100, "time": 32, "matchCount": 800, "winCount": 460}
                ],
                "diStart": [], "diBoot": [], "diFull": []
            }
        }
    }"#;

    let live_entries = parse_stratz_live_bracketed_item_purchases_json(
        stratz_payload,
        HeroId(79),
        Some(Role::SoftSupport),
    );
    let live_la = &live_entries
        .iter()
        .find(|(_, _, b, _)| b.map(|v| v.cache_key()) == Some("LEGEND_ANCIENT"))
        .unwrap()
        .3;
    let live_bot = live_la.iter().find(|s| s.item_id == ItemId(48)).unwrap();
    assert_eq!(live_bot.phase, ItemPhase::Early);
    let live_lens = live_la.iter().find(|s| s.item_id == ItemId(232)).unwrap();
    assert_eq!(
        live_lens.phase,
        ItemPhase::Core,
        "26m item on SoftSupport must be classified as Core (<= 28.5m)"
    );

    let now = 1_795_000_000_u64;
    let hero_stats_json = r#"[{"id": 79, "4_pick": 1000, "4_win": 520}]"#;
    let item_constants_json = r#"{
        "blink": {"id": 1, "dname": "Blink Dagger", "cost": 2250, "components": null},
        "aether_lens": {"id": 232, "dname": "Aether Lens", "cost": 2100, "components": ["void_stone", "energy_booster"]},
        "glimmer_cape": {"id": 254, "dname": "Glimmer Cape", "cost": 2150, "components": ["shadow_amulet", "cloak"]},
        "cyclone": {"id": 100, "dname": "Eul's Scepter of Divinity", "cost": 2600, "components": ["staff_of_wizardry", "void_stone", "wind_lace"]}
    }"#;

    mgr.sync_from_sources_with_role_items(
        false,
        now,
        |url| match url {
            "https://api.opendota.com/api/heroStats" => Ok(hero_stats_json.to_string()),
            "https://api.opendota.com/api/constants/items" => Ok(item_constants_json.to_string()),
            _ => Ok("[]".to_string()),
        },
        |_token| Ok(r#"{"data":{"heroStats":{"matchUp":[]}}}"#.to_string()),
        |_token, _hero_id, _role| Ok(stratz_payload.to_string()),
    )
    .expect("v2 phase sync should succeed");

    let repo = mgr.build_item_repository();
    let cached_stats = repo
        .hero_item_stats(HeroId(79), Role::SoftSupport, Bracket::Legend)
        .unwrap();
    let cached_bot = cached_stats
        .iter()
        .find(|s| s.item_id == ItemId(48))
        .expect("Boots of Travel present after reload");
    assert_eq!(
        cached_bot.phase,
        ItemPhase::Early,
        "13m STRATZ itemBootPurchase row for Boots of Travel must preserve Early phase after v2 cache roundtrip"
    );
    let cached_lens = cached_stats
        .iter()
        .find(|s| s.item_id == ItemId(232))
        .expect("Aether Lens present after reload");
    assert_eq!(
        cached_lens.phase,
        ItemPhase::Core,
        "26m Support Core item must preserve Core phase after v2 cache roundtrip"
    );

    let enemies = [None; 5];
    let build = recommend_item_build(
        &repo,
        HeroId(79),
        Role::SoftSupport,
        Bracket::Legend,
        &enemies,
        &[],
        300,
    )
    .unwrap();
    let bot_step = build
        .steps
        .iter()
        .find(|s| s.item_id == ItemId(48))
        .expect("Boots of Travel step must be recommended");
    assert_eq!(
        bot_step.phase,
        ItemPhase::Early,
        "Boots of Travel must stay in Early rather than competing for Core: {:?}",
        build.steps
    );
    assert_eq!(
        build
            .steps
            .iter()
            .filter(|s| s.phase == ItemPhase::Core)
            .count(),
        2,
        "Core should hold Blink + Aether Lens without Boots of Travel competing: {:?}",
        build.steps
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn sparse_role_cache_backfills_from_unroled_stratz_and_opendota_without_extra_sync_calls() {
    use crate::item_repo::SeededItemMetaRepository;
    use crate::sync::LocalCacheManager;
    use truesight_core::domain::{Bracket, HeroId, HeroItemStat, ItemId, ItemPhase, Role};
    use truesight_core::math::recommend_item_build;

    let hero_stats_json = r#"[{"id": 114, "4_pick": 1000, "4_win": 530}]"#;
    let item_constants_json = r#"{
        "power_treads": {"id": 63, "dname": "Power Treads", "cost": 1400, "components": ["boots", "gloves", "belt_of_strength"]},
        "echo_sabre": {"id": 252, "dname": "Echo Sabre", "cost": 2700, "components": ["ogre_axe", "oblivion_staff"]},
        "black_king_bar": {"id": 116, "dname": "Black King Bar", "cost": 4050, "components": ["ogre_axe", "mithril_hammer"]},
        "skadi": {"id": 160, "dname": "Eye of Skadi", "cost": 5300, "components": ["ultimate_orb", "point_booster"]},
        "butterfly": {"id": 139, "dname": "Butterfly", "cost": 4975, "components": ["eagle", "talisman_of_evasion"]},
        "satanic": {"id": 156, "dname": "Satanic", "cost": 5050, "components": ["reaver", "claymore"]}
    }"#;

    let make_4bracket_stratz = |full_items_json: &str| {
        format!(
            r#"{{
                "data": {{
                    "heroStats": {{
                        "hgStart": [],
                        "hgBoot": [{{"itemId": 63, "time": 420000, "matchCount": 1000, "winCount": 520}}],
                        "hgFull": {full_items_json},
                        "caStart": [],
                        "caBoot": [{{"itemId": 63, "time": 410000, "matchCount": 1000, "winCount": 525}}],
                        "caFull": {full_items_json},
                        "laStart": [],
                        "laBoot": [{{"itemId": 63, "time": 390000, "matchCount": 1000, "winCount": 530}}],
                        "laFull": {full_items_json},
                        "diStart": [],
                        "diBoot": [{{"itemId": 63, "time": 370000, "matchCount": 1000, "winCount": 535}}],
                        "diFull": {full_items_json}
                    }}
                }}
            }}"#
        )
    };

    let rich_unroled_payload = make_4bracket_stratz(
        r#"[
            {"itemId": 252, "time": 16, "matchCount": 30000, "winCount": 15800},
            {"itemId": 116, "time": 25, "matchCount": 42000, "winCount": 22500},
            {"itemId": 160, "time": 29, "matchCount": 36000, "winCount": 19800},
            {"itemId": 139, "time": 33, "matchCount": 28000, "winCount": 15900},
            {"itemId": 156, "time": 37, "matchCount": 22000, "winCount": 12400}
        ]"#,
    );
    let sparse_role_payload = make_4bracket_stratz(
        r#"[
            {"itemId": 252, "time": 16, "matchCount": 7500, "winCount": 3950},
            {"itemId": 116, "time": 26, "matchCount": 8768, "winCount": 4650}
        ]"#,
    );

    // 1. Seed unroled STRATZ cache first, then sync sparse MK Pos 2:
    // sync_from_sources_with_role_items must preserve the 1-request-per-(hero, role) contract
    // (never issuing an extra None call) while SeededItemMetaRepository backfills Late steps.
    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_stratz_sparse_role_cache_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let mut mgr = LocalCacheManager::with_optional_account(tmp_dir.clone(), None);
    mgr.stratz_api_token = Some("eyJhbGciOinone.eyJleHAiOjQxMDI0NDQ4MDB9.sig".to_string());
    mgr.set_target_item_heroes(vec![HeroId(114)]);

    mgr.sync_from_sources_with_role_items(
        false,
        1_795_000_000,
        |url| match url {
            "https://api.opendota.com/api/heroStats" => Ok(hero_stats_json.to_string()),
            "https://api.opendota.com/api/constants/items" => Ok(item_constants_json.to_string()),
            other => Err(truesight_core::ports::PortError(format!(
                "unexpected URL: {other}"
            ))),
        },
        |_token| Ok(r#"{"data":{"heroStats":{"matchUp":[]}}}"#.to_string()),
        |_token, hero_id, role| {
            assert_eq!(hero_id, 114);
            assert_eq!(role, None);
            Ok(rich_unroled_payload.clone())
        },
    )
    .expect("initial unroled STRATZ sync should succeed");

    mgr.set_target_item_hero_roles(vec![(HeroId(114), Role::Mid)]);
    let mut role_calls: Vec<Option<Role>> = Vec::new();
    mgr.sync_from_sources_with_role_items(
        false,
        1_795_000_000,
        |url| match url {
            "https://api.opendota.com/api/heroStats" => Ok(hero_stats_json.to_string()),
            "https://api.opendota.com/api/constants/items" => Ok(item_constants_json.to_string()),
            other => Err(truesight_core::ports::PortError(format!(
                "unexpected URL: {other}"
            ))),
        },
        |_token| Ok(r#"{"data":{"heroStats":{"matchUp":[]}}}"#.to_string()),
        |_token, hero_id, role| {
            assert_eq!(hero_id, 114);
            role_calls.push(role);
            Ok(sparse_role_payload.clone())
        },
    )
    .expect("sparse role sync should succeed");

    assert_eq!(
        role_calls,
        vec![Some(Role::Mid)],
        "sparse role sync must keep 1-request-per-(hero, role) contract without an extra None fetch"
    );
    let repo = mgr.build_item_repository();
    let build = recommend_item_build(
        &repo,
        HeroId(114),
        Role::Mid,
        Bracket::Legend,
        &[None; 5],
        &[],
        0,
    )
    .expect("cached backfilled MK Mid build should succeed");
    assert!(
        build
            .steps
            .iter()
            .any(|s| s.item_id == ItemId(252) && s.phase == ItemPhase::Core),
        "cached MK Mid build must preserve role Core Echo Sabre (252): {:?}",
        build.steps
    );
    let non_boot_late_count = build
        .steps
        .iter()
        .filter(|s| {
            s.phase == ItemPhase::Late
                && !matches!(
                    s.item_id.0,
                    29 | 48 | 50 | 63 | 180 | 214 | 220 | 231 | 931 | 1953
                )
        })
        .count();
    assert!(
        non_boot_late_count >= 3 && build.steps.iter().any(|s| s.item_id == ItemId(116)),
        "cached MK Mid build must backfill >= 3 non-boot Late steps from unroled cache: {:?}",
        build.steps
    );
    let _ = std::fs::remove_dir_all(&tmp_dir);

    // 2. Unbracketed OpenDota unroled fallback `(hero, None, None)` scales Divine timing and backfills:
    let stat =
        |item_id: u16, phase: ItemPhase, avg_time_mins: f32, mc: u32, wc: u32| HeroItemStat {
            item_id: ItemId(item_id),
            phase,
            avg_time_mins,
            match_count: mc,
            win_count: wc,
        };
    let mut od_repo = SeededItemMetaRepository::new();
    od_repo.custom_hero_stats.push((
        HeroId(114),
        Some(Role::Mid),
        Some(Bracket::Divine),
        vec![
            stat(63, ItemPhase::Early, 6.0, 4200, 2250),
            stat(252, ItemPhase::Core, 14.5, 3400, 1850),
            stat(116, ItemPhase::Late, 24.0, 3900, 2100),
        ],
    ));
    od_repo.custom_hero_stats.push((
        HeroId(114),
        None,
        None,
        vec![
            stat(116, ItemPhase::Late, 26.0, 40000, 21500),
            stat(160, ItemPhase::Late, 30.0, 32000, 17800),
            stat(139, ItemPhase::Late, 34.0, 25000, 14200),
        ],
    ));
    let divine_build = recommend_item_build(
        &od_repo,
        HeroId(114),
        Role::Mid,
        Bracket::Divine,
        &[None; 5],
        &[],
        0,
    )
    .expect("Divine OpenDota unroled backfill should succeed");
    let skadi = divine_build
        .steps
        .iter()
        .find(|s| s.item_id == ItemId(160) && s.phase == ItemPhase::Late)
        .expect("Skadi (160) must be backfilled from unbracketed OpenDota entry");
    assert!(
        skadi.avg_time_mins < 30.0,
        "unbracketed OpenDota backfill for Divine must scale avg_time_mins < 30.0: {skadi:?}"
    );
}
