//! Cache expiry and personal comfort.

use crate::meta_repo::SeededMetaRepository;
use truesight_core::domain::{Bracket, HeroId};
use truesight_core::ports::StatsRepository;

#[test]
fn local_cache_manager_enforces_24h_meta_ttl_1h_player_ttl_and_applies_cached_comfort() {
    use crate::sync::{LocalCacheManager, META_TTL_SECS, PLAYER_TTL_SECS};

    assert_eq!(
        META_TTL_SECS, 86_400,
        "Meta DB TTL must be 24 hours (86400s)"
    );
    assert_eq!(
        PLAYER_TTL_SECS, 3_600,
        "Player comfort TTL must be 1 hour (3600s)"
    );

    let tmp_dir = std::env::temp_dir().join(format!("truesight_cache_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let mgr = LocalCacheManager::with_dir(tmp_dir.clone(), 100_000_001);

    let now = 1_794_500_000_u64;
    assert!(mgr.is_meta_stale(now));
    assert!(mgr.is_player_stale(now));

    let sample_meta_json = r#"[
        {"id": 1, "1_pick": 1000, "1_win": 600, "2_pick": 1000, "2_win": 600, "3_pick": 1000, "3_win": 600, "4_pick": 1000, "4_win": 600, "5_pick": 1000, "5_win": 600, "6_pick": 1000, "6_win": 600, "7_pick": 1000, "7_win": 600, "pub_pick_trend": [1000,1000,1000,1000,1000,1000,1000], "pub_win_trend": [500,500,500,500,580,580,580]}
    ]"#;
    let sample_player_json = r#"[
        {"hero_id": 1, "last_played": 1794499000, "games": 50, "win": 40},
        {"hero_id": 8, "last_played": 1700000000, "games": 30, "win": 20}
    ]"#;
    mgr.write_cached_files(Some(sample_meta_json), Some(sample_player_json), now)
        .unwrap();
    assert!(
        mgr.is_meta_stale(now + 3600),
        "Meta cache without item_constants.json must remain stale"
    );
    let sample_item_constants =
        r#"{"blink": {"id": 1, "dname": "Blink Dagger", "cost": 2250, "components": null}}"#;
    mgr.publish_staged_cache_with_items(
        Some(sample_meta_json),
        None,
        Some(sample_item_constants),
        None,
        Some(sample_player_json),
        None,
        None,
        now,
    )
    .unwrap();

    assert!(
        !mgr.is_meta_stale(now + 3600),
        "Meta cache at +1h must be fresh (<24h)"
    );
    assert!(
        mgr.is_meta_stale(now + 86_401),
        "Meta cache at +24h1s must be stale (>24h)"
    );
    assert!(
        !mgr.is_player_stale(now + 1800),
        "Player cache at +30m must be fresh (<1h)"
    );
    assert!(
        mgr.is_player_stale(now + 3601),
        "Player cache at +60m1s must be stale (>1h)"
    );

    let repo = mgr.build_repository_at(now);
    let mat = repo.load_matrix(Bracket::Legend).unwrap();
    let am = mat.hero(HeroId(1)).unwrap();
    assert_eq!(am.personal_matches, 50);
    assert_eq!(am.personal_wins, 40);
    assert!(
        am.comfort_decay > 0.98,
        "Recently played Anti-Mage must have ~1.0 decay"
    );
    assert!(
        am.role_winrates[0] > 0.59,
        "Cached heroStats 60% winrate must override snapshot: {}",
        am.role_winrates[0]
    );
    assert!(
        am.trend_delta > 0.01,
        "Cached 7-day trend jump must populate trend_delta: {}",
        am.trend_delta
    );

    let jugg = mat.hero(HeroId(8)).unwrap();
    assert_eq!(jugg.personal_matches, 30);
    assert!(
        jugg.comfort_decay < 0.50,
        "Stale Juggernaut games must decay: {}",
        jugg.comfort_decay
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn comfort_v3_decays_against_wall_clock_now_unix_and_handles_edge_timestamps() {
    use crate::sync::parse_player_comfort_with_matches_at_json;

    let now_unix = 1_800_000_000_u64;
    let stale_ts = now_unix - 300 * 86_400;

    // 1 match played 300 days ago (tau = 75d => expected decay = exp(-4) ~= 0.0183156, not 1.0)
    let one_stale_hero =
        format!(r#"[{{"hero_id": 1, "last_played": {stale_ts}, "games": 1, "win": 1}}]"#);
    let one_stale_match = format!(
        r#"[{{"hero_id": 1, "start_time": {stale_ts}, "player_slot": 0, "radiant_win": true}}]"#
    );

    let with_matches = parse_player_comfort_with_matches_at_json(
        &one_stale_hero,
        Some(&one_stale_match),
        now_unix,
    );
    let without_matches =
        parse_player_comfort_with_matches_at_json(&one_stale_hero, None, now_unix);
    let expected_exp_neg4 = (-4.0_f32).exp();
    assert_eq!(with_matches.len(), 1);
    assert!(
        (with_matches[0].3 - expected_exp_neg4).abs() < 1e-4,
        "1 match 300d ago must decay to exp(-4)={expected_exp_neg4}, got {}",
        with_matches[0].3
    );
    assert!(
        (without_matches[0].3 - expected_exp_neg4).abs() < 1e-4,
        "last_played fallback 300d ago must decay to exp(-4)={expected_exp_neg4}, got {}",
        without_matches[0].3
    );

    // Frozen history evaluated across advancing wall-clock timestamps strictly decays to 0.0
    let t0 = 1_750_000_000_u64;
    let frozen_heroes =
        format!(r#"[{{"hero_id": 19, "last_played": {t0}, "games": 6, "win": 4}}]"#);
    let mut frozen_match_objs = Vec::new();
    for k in 0..5_u64 {
        let st = t0 - k * 2 * 86_400;
        let rad_win = if k < 3 { "true" } else { "false" };
        frozen_match_objs.push(format!(
            r#"{{"hero_id": 19, "start_time": {st}, "player_slot": 0, "radiant_win": {rad_win}}}"#
        ));
    }
    let frozen_matches = format!("[{}]", frozen_match_objs.join(","));

    let mut deltas = Vec::new();
    let mut decays = Vec::new();
    for eval_ts in [t0, t0 + 60 * 86_400, t0 + 300 * 86_400] {
        let parsed = parse_player_comfort_with_matches_at_json(
            &frozen_heroes,
            Some(&frozen_matches),
            eval_ts,
        );
        decays.push(parsed[0].3);
        let mut repo = SeededMetaRepository::new();
        repo.custom_personal_pool = parsed;
        let mat = repo.load_matrix(Bracket::Legend).unwrap();
        deltas.push(mat.hero(HeroId(19)).unwrap().comfort_delta());
    }
    assert!(
        decays[0] > decays[1] && decays[1] > decays[2],
        "decays={decays:?}"
    );
    assert!(
        deltas[0] > deltas[1] && deltas[1] > deltas[2],
        "deltas={deltas:?}"
    );
    assert_eq!(
        deltas[2], 0.0,
        "after 300d without matches comfort_delta must decay to 0.0"
    );

    // Edge cases: future timestamp clamped, missing last_played -> 0.0, games == 0 -> 0.0,
    // and high-volume old career hero with 0 recent matches does not revive g_eff >= 0.15.
    let future_ts = now_unix + 7 * 86_400;
    let edge_heroes = format!(
        r#"[
            {{"hero_id": 2, "last_played": {future_ts}, "games": 2, "win": 2}},
            {{"hero_id": 3, "last_played": 0, "games": 20, "win": 15}},
            {{"hero_id": 4, "last_played": 0, "games": 0, "win": 0}},
            {{"hero_id": 5, "last_played": {stale_ts}, "games": 80, "win": 60}}
        ]"#
    );
    let edge_matches = format!(
        r#"[{{"hero_id": 2, "start_time": {future_ts}, "player_slot": 0, "radiant_win": true}}]"#
    );
    let edge_parsed =
        parse_player_comfort_with_matches_at_json(&edge_heroes, Some(&edge_matches), now_unix);
    let by_id = |id: u16| {
        edge_parsed
            .iter()
            .find(|r| r.0 == HeroId(id))
            .copied()
            .unwrap()
    };

    assert!(
        (by_id(2).3 - 0.5).abs() < 1e-4,
        "1 future match out of 2 games clamps age_days to 0.0 => decay 0.5"
    );
    assert_eq!(
        by_id(3).3,
        0.0,
        "missing last_played with 0 recent matches must have 0.0 decay"
    );
    assert_eq!(
        by_id(4),
        (HeroId(4), 0, 0, 0.0),
        "zero games must emit neutral 0.0"
    );
    assert!(
        (by_id(5).1 as f32) * by_id(5).3 < 0.15,
        "stale 80-game hero with 0 recent matches must not revive g_eff >= 0.15 (decay={})",
        by_id(5).3
    );

    // Neutrality check when no personal matches/heroes exist
    assert!(parse_player_comfort_with_matches_at_json("[]", Some("[]"), now_unix).is_empty());
}
