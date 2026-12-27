//! Steam account ids, player rank and the app configuration.

use crate::gsi::parse_gsi_json_events;
use truesight_core::domain::{Bracket, HeroId};
use truesight_core::ports::{DraftEvent, StatsRepository};

#[test]
fn steam32_resolver_supports_explicit_override_gsi_steam64_and_loginusers_vdf() {
    use crate::sync::{
        LocalCacheManager, normalize_steam32_id, parse_loginusers_vdf, resolve_steam32_account_id,
    };

    let sample_vdf = r#"
    "users"
    {
        "76561198000000001"
        {
            "AccountName" "alt_account"
            "MostRecent" "0"
        }
        "76561198061460213"
        {
            "AccountName" "primary_player"
            "MostRecent" "1"
        }
    }
    "#;

    assert_eq!(
        normalize_steam32_id(76_561_198_061_460_213),
        Some(101_194_485)
    );
    assert_eq!(normalize_steam32_id(101_194_485), Some(101_194_485));
    assert_eq!(parse_loginusers_vdf(sample_vdf), Some(101_194_485));

    // Tier 1 (Explicit override) > Tier 2 (GSI Steam64) > Tier 3 (Steam loginusers.vdf)
    assert_eq!(
        resolve_steam32_account_id(Some(222_333_444), Some(111_222_333), Some(sample_vdf)),
        Some(222_333_444)
    );
    assert_eq!(
        resolve_steam32_account_id(None, Some(76_561_198_071_488_061), Some(sample_vdf)),
        Some(111_222_333)
    );
    assert_eq!(
        resolve_steam32_account_id(None, None, Some(sample_vdf)),
        Some(101_194_485)
    );
    assert_eq!(resolve_steam32_account_id(None, None, None), None);

    // GSI payload with player.steamid emits PlayerSteamIdDetected
    let gsi_payload = r#"{
        "player": {
            "steamid": "76561198071488061",
            "team_name": "radiant"
        }
    }"#;
    let events = parse_gsi_json_events(gsi_payload);
    assert!(
        events.contains(&DraftEvent::PlayerSteamIdDetected {
            steam32: 111_222_333
        }),
        "GSI parser must emit PlayerSteamIdDetected with converted Steam32: {events:?}"
    );

    // Per-account cache isolation under cache_dir/players/{account_id}/
    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_account_isolation_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let mgr_a = LocalCacheManager::with_dir(tmp_dir.clone(), 100_000_001);
    let mgr_b = LocalCacheManager::with_dir(tmp_dir.clone(), 100_000_002);
    let now = 1_794_500_000_u64;
    mgr_a
        .write_cached_files(
            None,
            Some(r#"[{"hero_id": 1, "last_played": 1794499000, "games": 20, "win": 16}]"#),
            now,
        )
        .unwrap();
    mgr_b
        .write_cached_files(
            None,
            Some(r#"[{"hero_id": 1, "last_played": 1794499000, "games": 20, "win": 4}]"#),
            now,
        )
        .unwrap();

    let mat_a = mgr_a
        .build_repository()
        .load_matrix(Bracket::Legend)
        .unwrap();
    let mat_b = mgr_b
        .build_repository()
        .load_matrix(Bracket::Legend)
        .unwrap();
    assert!(
        mat_a.hero(HeroId(1)).unwrap().comfort_delta()
            > mat_b.hero(HeroId(1)).unwrap().comfort_delta(),
        "Per-account cache directories must isolate player comfort pools"
    );
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn sync_stratz_synergy_parser_and_steam_id_normalizer_handle_edge_cases() {
    use crate::sync::{STEAM64_OFFSET, normalize_steam32_id, parse_stratz_with_synergy_json};

    assert_eq!(normalize_steam32_id(0), None);
    assert_eq!(normalize_steam32_id(127_255_741), Some(127_255_741));
    assert_eq!(
        normalize_steam32_id(76_561_198_087_521_469),
        Some(127_255_741)
    );
    assert_eq!(
        normalize_steam32_id(STEAM64_OFFSET + u64::from(u32::MAX) + 1),
        None
    );

    let json = r#"{
        "data": {
            "with": [
                {"heroId1": 1, "heroId2": 97, "matchCount": 1200, "synergy": 42.0},
                {"heroId1": 2, "heroId2": 2, "matchCount": 500, "synergy": 0.05},
                {"heroId1": 0, "heroId2": 5, "matchCount": 500, "synergy": 0.05},
                {"heroId1": 14, "heroId2": 27, "matches": 450, "wins": 270}
            ]
        }
    }"#;
    let rows = parse_stratz_with_synergy_json(json);
    assert_eq!(
        rows.len(),
        2,
        "self-pair and zero-id entries must be skipped"
    );
    assert_eq!(rows[0].0, HeroId(1));
    assert_eq!(rows[0].1, HeroId(97));
    assert!(
        (rows[0].2 - 0.15).abs() < 1e-6,
        "synergy must clamp to +0.15"
    );
    assert_eq!(rows[1].0, HeroId(14));
    assert_eq!(rows[1].1, HeroId(27));
    assert!(rows[1].2 > 0.05 && rows[1].2 <= 0.15);
}

#[test]
fn player_rank_tier_parser_and_app_config_preserve_bracket_and_account() {
    use crate::sync::{
        AccountLinkConfig, AppConfig, BracketConfig, LocalCacheManager, load_app_config_from,
        parse_player_rank_tier_json, save_account_config_to, save_bracket_config_to,
    };
    use truesight_core::domain::Bracket;

    // 1. OpenDota /api/players/{id} rank_tier parsing across all 8 medals + uncalibrated/edge inputs
    for (tier, expected) in [
        (11, Bracket::Herald),
        (25, Bracket::Guardian),
        (33, Bracket::Crusader),
        (42, Bracket::Archon),
        (55, Bracket::Legend),
        (63, Bracket::Ancient),
        (74, Bracket::Divine),
        (80, Bracket::Immortal),
    ] {
        let json = format!(r#"{{"solo_competitive_rank":null,"rank_tier":{tier}}}"#);
        assert_eq!(parse_player_rank_tier_json(&json), Some(expected));
    }
    assert_eq!(parse_player_rank_tier_json(r#"{"rank_tier":null}"#), None);
    assert_eq!(parse_player_rank_tier_json(r#"{"rank_tier":0}"#), None);
    assert_eq!(parse_player_rank_tier_json(r#"{"rank_tier":95}"#), None);
    assert_eq!(parse_player_rank_tier_json(r#"{"profile":{"id":1}}"#), None);
    assert_eq!(parse_player_rank_tier_json("not json"), None);

    // 2. Unified config.toml persistence must never overwrite account_id or bracket when saving the other
    let tmp_dir =
        std::env::temp_dir().join(format!("truesight_cfg_bracket_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let cfg_path = tmp_dir.join("config.toml");

    assert_eq!(
        load_app_config_from(&cfg_path),
        AppConfig {
            account_link: AccountLinkConfig::Auto,
            bracket: BracketConfig::Auto,
        }
    );

    save_account_config_to(&cfg_path, AccountLinkConfig::Explicit(127_255_741)).unwrap();
    save_bracket_config_to(&cfg_path, BracketConfig::Explicit(Bracket::Divine)).unwrap();
    assert_eq!(
        load_app_config_from(&cfg_path),
        AppConfig {
            account_link: AccountLinkConfig::Explicit(127_255_741),
            bracket: BracketConfig::Explicit(Bracket::Divine),
        }
    );

    save_account_config_to(&cfg_path, AccountLinkConfig::Unlinked).unwrap();
    assert_eq!(
        load_app_config_from(&cfg_path),
        AppConfig {
            account_link: AccountLinkConfig::Unlinked,
            bracket: BracketConfig::Explicit(Bracket::Divine),
        }
    );

    save_bracket_config_to(&cfg_path, BracketConfig::Auto).unwrap();
    assert_eq!(
        load_app_config_from(&cfg_path),
        AppConfig {
            account_link: AccountLinkConfig::Unlinked,
            bracket: BracketConfig::Auto,
        }
    );

    // 3. Cached player_profile.json lookup via LocalCacheManager
    let mut mgr = LocalCacheManager::with_dir(tmp_dir.join("cache"), 127_255_741);
    assert_eq!(mgr.read_cached_player_bracket(), None);
    mgr.write_cached_profile_json(r#"{"rank_tier":64}"#)
        .unwrap();
    assert_eq!(mgr.read_cached_player_bracket(), Some(Bracket::Ancient));
    mgr.set_account_id(None, true);
    assert_eq!(mgr.read_cached_player_bracket(), None);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
