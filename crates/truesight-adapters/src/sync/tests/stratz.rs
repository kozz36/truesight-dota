//! STRATZ requests and responses.

use truesight_core::domain::HeroId;

#[test]
fn stratz_matchup_graphql_payload_and_user_agent_header_match_api_contract() {
    use crate::platform::build_curl_args;
    use crate::sync::{STRATZ_USER_AGENT_HEADER, stratz_matchup_graphql_payload};

    assert_eq!(STRATZ_USER_AGENT_HEADER, "User-Agent: STRATZ_API");

    let payload = stratz_matchup_graphql_payload(&[1, 2, 14]);
    assert!(
        payload.contains("heroStats { matchUp(heroIds: [1,2,14], take: 200) { heroId with { heroId1 heroId2 matchCount synergy winCount } } }"),
        "unexpected STRATZ GraphQL payload: {payload}"
    );
    assert!(
        !payload.contains("heroVsHeroMatchup"),
        "broken heroVsHeroMatchup query must not be used"
    );

    let extra_args = [
        "-H",
        "Content-Type: application/json",
        "-H",
        STRATZ_USER_AGENT_HEADER,
        "-H",
        "Authorization: Bearer test-token",
        "-d",
        &payload,
    ];
    let args = build_curl_args("https://api.stratz.com/graphql", &extra_args);
    assert!(
        args.windows(2)
            .any(|pair| pair == ["-H", "User-Agent: STRATZ_API"]),
        "STRATZ curl args must include -H User-Agent: STRATZ_API: {args:?}"
    );
}

#[test]
fn parse_stratz_with_synergy_json_scales_percentage_points_and_preserves_ratio_compat() {
    use crate::sync::parse_stratz_with_synergy_json;

    let stratz_response = r#"{"data":{"heroStats":{"matchUp":[{"heroId":1,"with":[{"heroId1":1,"heroId2":57,"matchCount":3444,"synergy":2.445,"winCount":1859},{"heroId1":1,"heroId2":112,"matchCount":10226,"synergy":-3.12,"winCount":4800},{"heroId1":1,"heroId2":99,"matchCount":500,"synergy":18.5,"winCount":350},{"heroId1":1,"heroId2":14,"matchCount":450,"winCount":270}]}]}}}"#;
    let parsed = parse_stratz_with_synergy_json(stratz_response);
    assert_eq!(parsed.len(), 4);
    assert_eq!(parsed[0].0, HeroId(1));
    assert_eq!(parsed[0].1, HeroId(57));
    assert!((parsed[0].2 - 0.02445).abs() < 1e-5, "got {}", parsed[0].2);
    assert_eq!(parsed[0].3, 3444);

    assert_eq!(parsed[1].0, HeroId(1));
    assert_eq!(parsed[1].1, HeroId(112));
    assert!(
        (parsed[1].2 - (-0.0312)).abs() < 1e-5,
        "got {}",
        parsed[1].2
    );
    assert_eq!(parsed[1].3, 10226);

    assert_eq!(parsed[2].0, HeroId(1));
    assert_eq!(parsed[2].1, HeroId(99));
    assert!((parsed[2].2 - 0.15).abs() < 1e-6, "got {}", parsed[2].2);

    assert_eq!(parsed[3].0, HeroId(1));
    assert_eq!(parsed[3].1, HeroId(14));
    assert!(
        parsed[3].2 > 0.05 && parsed[3].2 <= 0.15,
        "got {}",
        parsed[3].2
    );

    // Explicit probability-ratio field (`with_synergy`) is preserved without /100 scaling,
    // whereas `"synergy"` is always STRATZ percentage points (e.g. 0.10 -> 0.001).
    let legacy_ratio_json =
        r#"[{"heroId1": 1, "heroId2": 97, "with_synergy": 0.042, "matchCount": 12500}]"#;
    let legacy_parsed = parse_stratz_with_synergy_json(legacy_ratio_json);
    assert_eq!(legacy_parsed.len(), 1);
    assert!(
        (legacy_parsed[0].2 - 0.042).abs() < 1e-6,
        "got {}",
        legacy_parsed[0].2
    );

    let small_pct_json = r#"[{"heroId1": 1, "heroId2": 97, "synergy": 0.10, "matchCount": 12500}]"#;
    let small_pct_parsed = parse_stratz_with_synergy_json(small_pct_json);
    assert_eq!(small_pct_parsed.len(), 1);
    assert!(
        (small_pct_parsed[0].2 - 0.001).abs() < 1e-6,
        "expected 0.10 percentage points to parse as 0.001, got {}",
        small_pct_parsed[0].2
    );
}

#[test]
fn fetch_stratz_with_synergy_batches_fails_closed_and_preserves_existing_cache() {
    use crate::sync::{
        LocalCacheManager, fetch_stratz_with_synergy_batches_with, parse_stratz_with_synergy_json,
    };
    use truesight_core::ports::PortError;

    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_stratz_partial_refresh_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let cache = LocalCacheManager::with_optional_account(tmp_dir.clone(), None);
    let initial_complete =
        r#"[{"heroId1": 1, "heroId2": 57, "synergy": 2.445, "matchCount": 3444}]"#;
    cache
        .publish_staged_cache(
            None,
            Some(initial_complete),
            None,
            None,
            None,
            1_800_000_000,
        )
        .expect("initial cache persist should succeed");

    // Batch 1 succeeds, batch 2 fails with a transport error -> whole refresh must fail.
    let mut call_idx = 0usize;
    let err_res = fetch_stratz_with_synergy_batches_with(|_chunk| {
        call_idx += 1;
        if call_idx == 1 {
            Ok(r#"{"data":{"heroStats":{"matchUp":[{"heroId":1,"with":[{"heroId1":1,"heroId2":97,"matchCount":1200,"synergy":3.5,"winCount":650}]}]}}}"#.to_string())
        } else {
            Err(PortError("simulated batch 2 timeout".to_string()))
        }
    });
    assert!(
        err_res.is_err(),
        "partial batch failure must fail the entire STRATZ refresh"
    );

    // Batch 1 succeeds, batch 2 returns empty/unparseable JSON -> whole refresh must fail.
    let mut empty_idx = 0usize;
    let empty_res = fetch_stratz_with_synergy_batches_with(|_chunk| {
        empty_idx += 1;
        if empty_idx == 1 {
            Ok(r#"{"data":{"heroStats":{"matchUp":[{"heroId":1,"with":[{"heroId1":1,"heroId2":97,"matchCount":1200,"synergy":3.5,"winCount":650}]}]}}}"#.to_string())
        } else {
            Ok("{}".to_string())
        }
    });
    assert!(
        empty_res.is_err(),
        "empty/malformed batch response must fail the entire STRATZ refresh"
    );

    // Existing stratz_synergy.json cache must remain intact.
    let cached_after = std::fs::read_to_string(tmp_dir.join("stratz_synergy.json"))
        .expect("cached stratz_synergy.json should still exist");
    assert_eq!(cached_after, initial_complete);
    let parsed_cached = parse_stratz_with_synergy_json(&cached_after);
    assert_eq!(parsed_cached.len(), 1);
    assert!((parsed_cached[0].2 - 0.02445).abs() < 1e-5);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn fetch_stratz_with_synergy_batches_rejects_partial_graphql_response_with_nonempty_errors() {
    use crate::sync::{
        LocalCacheManager, fetch_stratz_with_synergy_batches_with, parse_stratz_with_synergy_json,
    };

    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_stratz_graphql_errors_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let cache = LocalCacheManager::with_optional_account(tmp_dir.clone(), None);
    let initial_complete =
        r#"[{"heroId1": 1, "heroId2": 57, "synergy": 2.445, "matchCount": 3444}]"#;
    cache
        .publish_staged_cache(
            None,
            Some(initial_complete),
            None,
            None,
            None,
            1_800_000_000,
        )
        .expect("initial cache persist should succeed");

    let partial_with_errors = r#"{"data":{"heroStats":{"matchUp":[{"heroId":1,"with":[{"heroId1":1,"heroId2":2,"matchCount":500,"synergy":2.5,"winCount":265}]}]}},"errors":[{"message":"partial resolver failure"}]}"#;
    assert!(
        parse_stratz_with_synergy_json(partial_with_errors).is_empty(),
        "parse_stratz_with_synergy_json must return empty Vec when top-level errors is nonempty"
    );

    let empty_errors_array = r#"{"data":{"heroStats":{"matchUp":[{"heroId":1,"with":[{"heroId1":1,"heroId2":2,"matchCount":500,"synergy":2.5,"winCount":265}]}]}},"errors":[]}"#;
    assert_eq!(
        parse_stratz_with_synergy_json(empty_errors_array).len(),
        1,
        "empty errors array must still allow valid synergy rows"
    );

    let null_errors = r#"{"data":{"heroStats":{"matchUp":[{"heroId":1,"with":[{"heroId1":1,"heroId2":2,"matchCount":500,"synergy":2.5,"winCount":265}]}]}},"errors":null}"#;
    assert_eq!(
        parse_stratz_with_synergy_json(null_errors).len(),
        1,
        "null errors must still allow valid synergy rows"
    );

    let mut call_idx = 0usize;
    let res = fetch_stratz_with_synergy_batches_with(|_chunk| {
        call_idx += 1;
        if call_idx == 1 {
            Ok(r#"{"data":{"heroStats":{"matchUp":[{"heroId":1,"with":[{"heroId1":1,"heroId2":97,"matchCount":1200,"synergy":3.5,"winCount":650}]}]}}}"#.to_string())
        } else {
            Ok(partial_with_errors.to_string())
        }
    });
    assert!(
        res.is_err(),
        "partial GraphQL response with nonempty top-level errors must fail the entire refresh"
    );

    let cached_after = std::fs::read_to_string(tmp_dir.join("stratz_synergy.json"))
        .expect("cached stratz_synergy.json should still exist");
    assert_eq!(
        cached_after, initial_complete,
        "existing stratz_synergy.json cache must remain completely unchanged"
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn stratz_item_query_omits_starting_time_and_aliases_all_four_brackets() {
    use crate::sync::stratz_hero_item_purchases_graphql_payload_for_role;
    use truesight_core::domain::Role;

    let payload = stratz_hero_item_purchases_graphql_payload_for_role(32, Some(Role::Mid));
    for expected in [
        "heroId: 32",
        "positionIds: [POSITION_2]",
        "HERALD_GUARDIAN",
        "CRUSADER_ARCHON",
        "LEGEND_ANCIENT",
        "DIVINE_IMMORTAL",
        "hgStart:",
        "hgBoot:",
        "hgFull:",
        "diStart:",
        "diBoot:",
        "diFull:",
        "matchLimit: 1",
    ] {
        assert!(
            payload.contains(expected),
            "expected {expected:?} in payload: {payload}"
        );
    }
    assert!(
        !payload.contains("matchLimit: 5"),
        "STRATZ itemFullPurchase query must not cap at matchLimit: 5: {payload}"
    );
    assert!(
        !payload.contains("wasGiven") || !payload.contains("hgStart: itemStartingPurchase(heroId: 32, positionIds: [POSITION_2], bracketBasicIds: [HERALD_GUARDIAN]) { itemId time"),
        "starting item query must NOT request `time` on HeroItemStartingPurchaseType: {payload}"
    );
    // Explicitly check the field list inside hgStart has no `time`.
    let start_idx = payload.find("hgStart:").unwrap();
    let brace_rel = payload[start_idx..].find('{').unwrap();
    let end_rel = payload[start_idx + brace_rel..].find('}').unwrap();
    let start_fields = &payload[start_idx + brace_rel..=start_idx + brace_rel + end_rel];
    assert!(
        !start_fields.contains("time"),
        "itemStartingPurchase must omit `time`, got: {start_fields}"
    );
}

#[test]
fn parse_stratz_live_bracketed_item_purchases_handles_minute_buckets_and_boot_time_sums() {
    use crate::sync::parse_stratz_live_bracketed_item_purchases_json;
    use truesight_core::domain::{HeroId, ItemId, ItemPhase, Role};

    let live_payload = r#"{
        "data": {
            "heroStats": {
                "hgStart": [
                    {"itemId": 20, "matchCount": 1800, "winCount": 950, "wasGiven": false},
                    {"itemId": 44, "matchCount": 900, "winCount": 460, "wasGiven": true}
                ],
                "hgBoot": [
                    {"itemId": 63, "time": 2860000, "matchCount": 3700, "winCount": 1950}
                ],
                "hgFull": [
                    {"itemId": 174, "time": 18, "matchCount": 2000, "winCount": 1060},
                    {"itemId": 147, "time": 28, "matchCount": 1400, "winCount": 780},
                    {"itemId": 108, "time": 34, "matchCount": 900, "winCount": 520}
                ],
                "caStart": [{"itemId": 14, "matchCount": 800, "winCount": 420, "wasGiven": false}],
                "caBoot": [{"itemId": 63, "time": 540000, "matchCount": 900, "winCount": 490}],
                "caFull": [{"itemId": 174, "time": 16, "matchCount": 1500, "winCount": 820}],
                "laStart": [{"itemId": 14, "matchCount": 1200, "winCount": 650, "wasGiven": false}],
                "laBoot": [{"itemId": 63, "time": 24011080, "matchCount": 42287, "winCount": 25455}],
                "laFull": [
                    {"itemId": 174, "time": 14, "matchCount": 4200, "winCount": 2500},
                    {"itemId": 174, "time": 16, "matchCount": 1800, "winCount": 1020},
                    {"itemId": 1097, "time": 32, "matchCount": 1900, "winCount": 1250}
                ],
                "diStart": [{"itemId": 14, "matchCount": 500, "winCount": 280, "wasGiven": false}],
                "diBoot": [{"itemId": 63, "time": 7932913, "matchCount": 14398, "winCount": 8331}],
                "diFull": [
                    {"itemId": 174, "time": 13, "matchCount": 1600, "winCount": 940},
                    {"itemId": 143, "time": 29, "matchCount": 1100, "winCount": 710}
                ]
            }
        }
    }"#;

    let parsed =
        parse_stratz_live_bracketed_item_purchases_json(live_payload, HeroId(32), Some(Role::Mid));
    assert_eq!(
        parsed.len(),
        4,
        "expected all 4 STRATZ bracket buckets: {parsed:?}"
    );

    let la = &parsed
        .iter()
        .find(|(_, _, b, _)| b.map(|v| v.cache_key()) == Some("LEGEND_ANCIENT"))
        .expect("LEGEND_ANCIENT bucket present")
        .3;
    let la_boot = la.iter().find(|s| s.item_id == ItemId(63)).unwrap();
    // 24011080 / 42287 / 60 = 9.463m
    assert!(
        (la_boot.avg_time_mins - 9.46).abs() < 0.05,
        "boot mins: {}",
        la_boot.avg_time_mins
    );
    assert_eq!(la_boot.phase, ItemPhase::Early);

    let la_diff = la.iter().find(|s| s.item_id == ItemId(174)).unwrap();
    // Weighted minutes: (4200*14 + 1800*16)/6000 = 14.6m
    assert!(
        (la_diff.avg_time_mins - 14.6).abs() < 0.05,
        "diff mins: {}",
        la_diff.avg_time_mins
    );
    assert_eq!(la_diff.match_count, 6000);
    assert_eq!(la_diff.phase, ItemPhase::Core);

    let hg = &parsed
        .iter()
        .find(|(_, _, b, _)| b.map(|v| v.cache_key()) == Some("HERALD_GUARDIAN"))
        .expect("HERALD_GUARDIAN bucket present")
        .3;
    assert!(
        hg.iter()
            .any(|s| s.item_id == ItemId(20) && s.phase == ItemPhase::Starting)
    );
    assert!(!hg.iter().any(|s| s.item_id == ItemId(44)));
    assert!(
        hg.iter()
            .any(|s| s.item_id == ItemId(108) && s.phase == ItemPhase::Late)
    );
}
