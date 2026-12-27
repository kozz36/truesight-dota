//! Background synchronisation, linked account and medal.

use crate::session::tests::support::wait_for_sync_idle;
use crate::{AppSession, execute_command};

#[test]
fn background_sync_reloads_active_matrix_preserves_model_on_error_and_guards_account_switch() {
    use std::time::Duration;
    use truesight_adapters::sync::LocalCacheManager;
    use truesight_core::domain::{Bracket, HeroId};

    let tmp_dir = std::env::temp_dir().join("truesight_test_async_sync");
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let mut session = AppSession::new().unwrap();
    session.cache_mgr = LocalCacheManager::with_dir(tmp_dir.clone(), 111_222_333);
    session.reload_repository();

    let (gate_tx, gate_rx) = std::sync::mpsc::sync_channel::<()>(0);
    let started = session.start_background_sync_with(false, move |mgr, _force| {
        let _ = gate_rx.recv();
        let meta = r#"[{"id": 1, "1_pick": 1000, "1_win": 650, "2_pick": 1000, "2_win": 650, "3_pick": 1000, "3_win": 650, "4_pick": 1000, "4_win": 650, "5_pick": 1000, "5_win": 650, "6_pick": 1000, "6_win": 650, "7_pick": 1000, "7_win": 650}]"#;
        mgr.write_cached_files(Some(meta), None, LocalCacheManager::now_unix())
            .map_err(|e| e.0)?;
        Ok("Synced OpenDota: heroStats (24h TTL).".into())
    });
    assert!(started);
    assert!(session.sync_in_flight);
    assert!(!session.start_background_sync_with(false, |_, _| Ok("duplicate".into())));

    session.set_bracket(Bracket::Divine);
    gate_tx.send(()).unwrap();

    wait_for_sync_idle(&mut session);
    assert!(!session.sync_in_flight);
    assert_eq!(session.draft.bracket, Bracket::Divine);
    assert!(
        session.matrix.hero(HeroId(1)).unwrap().role_winrates[0] > 0.62,
        "matrix must reload refreshed cached meta"
    );
    assert_eq!(
        session.last_sync_notice.take().as_deref(),
        Some("Synced OpenDota: heroStats (24h TTL).")
    );

    // Failed refresh must preserve last valid model and report status clearly
    assert!(session.start_background_sync_with(true, |_, _| Err("network timeout".into())));
    wait_for_sync_idle(&mut session);
    assert!(!session.sync_in_flight);
    assert!(session.matrix.hero(HeroId(1)).unwrap().role_winrates[0] > 0.62);
    assert!(
        session
            .last_sync_notice
            .take()
            .as_deref()
            .unwrap_or_default()
            .contains("network timeout")
    );
    assert!(session.db_status.contains("sync failed"));

    // Account switch while a sync is in flight must discard stale completion from the old generation
    let (gate2_tx, gate2_rx) = std::sync::mpsc::sync_channel::<()>(0);
    let (done_tx, done_rx) = std::sync::mpsc::sync_channel::<()>(1);
    assert!(session.start_background_sync_with(true, move |_mgr, _| {
        let _ = gate2_rx.recv();
        let _ = done_tx.send(());
        Ok("Stale account completion".into())
    }));
    session.set_account_id(Some(222_333_444), true);
    gate2_tx.send(()).unwrap();
    let _ = done_rx.recv_timeout(Duration::from_millis(500));
    std::thread::sleep(Duration::from_millis(10));
    session.poll_live_sources(None, None);
    assert_eq!(session.cache_mgr.player_account_id, Some(222_333_444));
    assert_eq!(session.last_sync_notice, None);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn sync_coordinator_serializes_generations_rejects_stale_writes_and_preserves_valid_cache_on_corruption()
 {
    use std::time::Duration;
    use truesight_adapters::sync::LocalCacheManager;
    use truesight_core::domain::{Bracket, HeroId};
    use truesight_core::ports::StatsRepository;

    let tmp_dir =
        std::env::temp_dir().join(format!("truesight_sync_gen_coord_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let mut session = AppSession::new().unwrap();
    session.cache_mgr = LocalCacheManager::with_dir(tmp_dir.clone(), 111_111_111);
    session.reload_repository();

    let (started1_tx, started1_rx) = std::sync::mpsc::sync_channel::<()>(1);
    let (gate1_tx, gate1_rx) = std::sync::mpsc::sync_channel::<()>(0);
    let (w1_res_tx, w1_res_rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);

    let now_base = LocalCacheManager::now_unix();
    let stale_meta = r#"[{"id": 1, "1_pick": 1000, "1_win": 410, "2_pick": 1000, "2_win": 410, "3_pick": 1000, "3_win": 410, "4_pick": 1000, "4_win": 410, "5_pick": 1000, "5_win": 410, "6_pick": 1000, "6_win": 410, "7_pick": 1000, "7_win": 410}]"#;
    let acct1_player = r#"[{"hero_id": 1, "last_played": 1794499000, "games": 40, "win": 35}]"#;

    // 1. Launch Worker 1 for Account 111_111_111 and pause it behind gate1
    assert!(session.start_background_sync_with(true, move |mgr, _| {
        let _ = started1_tx.send(());
        let _ = gate1_rx.recv();
        let res = mgr
            .write_cached_files(
                Some(stale_meta),
                Some(acct1_player),
                now_base.saturating_add(50),
            )
            .map_err(|e| e.0);
        let _ = w1_res_tx.send(res.clone());
        res.map(|_| "Worker 1".into())
    }));
    started1_rx.recv_timeout(Duration::from_secs(2)).unwrap();

    // 2. Switch to Account 222_333_444 and complete Worker 2 with newer valid shared meta + acct 222 data
    session.set_account_id(Some(222_333_444), true);
    let fresh_meta = r#"[{"id": 1, "1_pick": 1000, "1_win": 700, "2_pick": 1000, "2_win": 700, "3_pick": 1000, "3_win": 700, "4_pick": 1000, "4_win": 700, "5_pick": 1000, "5_win": 700, "6_pick": 1000, "6_win": 700, "7_pick": 1000, "7_win": 700}]"#;
    let acct2_player = r#"[{"hero_id": 2, "last_played": 1794499000, "games": 50, "win": 40}]"#;
    assert!(session.start_background_sync_with(true, move |mgr, _| {
        assert!(!mgr.is_cancelled());
        mgr.write_cached_files(Some(fresh_meta), Some(acct2_player), now_base)
            .map_err(|e| e.0)?;
        Ok("Worker 2 newer cache".into())
    }));

    wait_for_sync_idle(&mut session);
    assert!(!session.sync_in_flight);
    assert!(session.matrix.hero(HeroId(1)).unwrap().role_winrates[0] > 0.62);
    assert_eq!(session.matrix.hero(HeroId(2)).unwrap().personal_matches, 50);

    // 3. Release stale Worker 1: generation fence must reject its write instead of overwriting Worker 2
    gate1_tx.send(()).unwrap();
    let w1_res = w1_res_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(
        w1_res.is_err(),
        "Stale Worker 1 write must be fenced out: {w1_res:?}"
    );

    session.reload_repository();
    assert!(
        session.matrix.hero(HeroId(1)).unwrap().role_winrates[0] > 0.62,
        "Stale Worker 1 must not overwrite newer shared heroStats"
    );
    assert_eq!(
        session.matrix.hero(HeroId(1)).unwrap().personal_matches,
        0,
        "Account 111 personal hero data must not leak into Account 222"
    );
    assert_eq!(session.matrix.hero(HeroId(2)).unwrap().personal_matches, 50);

    // 4. Truncated/corrupt payload must be rejected without touching valid cache or advancing timestamps
    let err = session.cache_mgr.write_cached_files(
        Some(r#"[{"id": 1, "1_pick": 1000"#),
        None,
        now_base + 9_999,
    );
    assert!(err.is_err(), "Truncated JSON payload must be rejected");
    assert_ne!(
        session.cache_mgr.read_timestamps().0,
        Some(now_base + 9_999)
    );
    let still_valid = session
        .cache_mgr
        .build_repository()
        .load_matrix(Bracket::Legend)
        .unwrap();
    assert!(still_valid.hero(HeroId(1)).unwrap().role_winrates[0] > 0.62);

    // No leftover temp staging files in cache_dir
    for entry in std::fs::read_dir(&tmp_dir).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        assert!(!name.contains(".tmp."), "Leftover temp file found: {name}");
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn player_account_link_auto_syncs_stale_player_cache_from_gsi_and_cli() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use truesight_adapters::sync::LocalCacheManager;
    use truesight_core::domain::HeroId;
    use truesight_core::ports::DraftEvent;

    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_auto_sync_player_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let now = LocalCacheManager::now_unix();
    let fresh_meta = r#"[{"id": 1, "1_pick": 1000, "1_win": 610, "2_pick": 1000, "2_win": 610, "3_pick": 1000, "3_win": 610, "4_pick": 1000, "4_win": 610, "5_pick": 1000, "5_win": 610, "6_pick": 1000, "6_win": 610, "7_pick": 1000, "7_win": 610}]"#;

    let mut mgr = LocalCacheManager::with_dir(tmp_dir.clone(), 111_222_333);
    mgr.write_cached_files(Some(fresh_meta), None, now).unwrap();
    mgr.set_account_id(None, false);

    let mut session = AppSession::new().unwrap();
    session.cache_mgr = mgr;
    session.reload_repository();

    let sync_calls = Arc::new(AtomicUsize::new(0));
    let sync_calls_bg = Arc::clone(&sync_calls);
    let bg_tmp_dir = tmp_dir.clone();
    session.set_background_sync_runner(move |bg_mgr, force| {
        assert!(!force, "auto-sync on account link must pass force=false");
        let call_n = sync_calls_bg.fetch_add(1, Ordering::SeqCst) + 1;
        let acct = bg_mgr
            .player_account_id
            .expect("auto-sync only runs when an account is linked");
        let matches_json = format!(
            r#"[{{"hero_id": 1, "player_slot": 0, "radiant_win": true, "start_time": {now}}}]"#
        );
        let heroes_json =
            format!(r#"[{{"hero_id": 1, "last_played": {now}, "games": 25, "win": 20}}]"#);
        bg_mgr
            .write_cached_files(None, Some(&heroes_json), LocalCacheManager::now_unix())
            .map_err(|e| e.0)?;
        let matches_path = bg_tmp_dir
            .join("players")
            .join(acct.to_string())
            .join("player_matches.json");
        std::fs::write(matches_path, matches_json).map_err(|e| e.to_string())?;
        Ok(format!("Synced player #{acct} (call {call_n})"))
    });

    // 1. GSI PlayerSteamIdDetected transitions from None -> Some(steam32) and auto-syncs stale player cache.
    session.apply_event(DraftEvent::PlayerSteamIdDetected {
        steam32: 123_456_789,
    });
    assert_eq!(session.cache_mgr.player_account_id, Some(123_456_789));
    assert!(
        session.sync_in_flight,
        "PlayerSteamIdDetected must start background sync when new account cache is stale"
    );

    wait_for_sync_idle(&mut session);
    assert!(!session.sync_in_flight);
    assert_eq!(sync_calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        session.matrix.hero(HeroId(1)).unwrap().personal_matches,
        25,
        "Comfort v3 personal matches must reload after GSI auto-sync"
    );
    assert!(
        session.matrix.hero(HeroId(1)).unwrap().role_winrates[0] > 0.59,
        "Existing fresh Meta cache must stay intact"
    );

    // 2. Repeated GSI packet for the same already-fresh account must NOT re-trigger sync.
    session.apply_event(DraftEvent::PlayerSteamIdDetected {
        steam32: 123_456_789,
    });
    assert!(!session.sync_in_flight);
    assert_eq!(sync_calls.load(Ordering::SeqCst), 1);

    // 3. CLI `account none` unlinks without starting a sync.
    assert!(execute_command(&mut session, "account none").unwrap());
    assert_eq!(session.cache_mgr.player_account_id, None);
    assert!(!session.sync_in_flight);
    assert_eq!(sync_calls.load(Ordering::SeqCst), 1);

    // 4. CLI `account <id>` links explicit account and auto-syncs its stale cache.
    assert!(execute_command(&mut session, "account 76561198061460213").unwrap());
    assert_eq!(session.cache_mgr.player_account_id, Some(101_194_485));
    assert!(
        session.sync_in_flight,
        "CLI account command must start background sync when player cache is stale"
    );
    wait_for_sync_idle(&mut session);
    assert!(!session.sync_in_flight);
    assert_eq!(sync_calls.load(Ordering::SeqCst), 2);
    assert_eq!(session.matrix.hero(HeroId(1)).unwrap().personal_matches, 25);

    // 5. Explicit override still blocks GSI SteamID overwrites and does not trigger sync.
    session.apply_event(DraftEvent::PlayerSteamIdDetected {
        steam32: 555_666_777,
    });
    assert_eq!(session.cache_mgr.player_account_id, Some(101_194_485));
    assert!(!session.sync_in_flight);
    assert_eq!(sync_calls.load(Ordering::SeqCst), 2);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn reapplying_same_account_preserves_in_flight_sync_while_switching_cancels_it() {
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    };
    use std::time::Duration;
    use truesight_adapters::sync::LocalCacheManager;
    use truesight_core::domain::HeroId;

    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_reapply_same_acct_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let now = LocalCacheManager::now_unix();
    let fresh_meta = r#"[{"id": 1, "1_pick": 1000, "1_win": 610, "2_pick": 1000, "2_win": 610, "3_pick": 1000, "3_win": 610, "4_pick": 1000, "4_win": 610, "5_pick": 1000, "5_win": 610, "6_pick": 1000, "6_win": 610, "7_pick": 1000, "7_win": 610}]"#;

    let mut mgr = LocalCacheManager::with_dir(tmp_dir.clone(), 0);
    mgr.write_cached_files(Some(fresh_meta), None, now).unwrap();
    mgr.set_account_id(None, false);

    let mut session = AppSession::new().unwrap();
    session.cache_mgr = mgr;
    session.reload_repository();

    let (started_tx, started_rx) = mpsc::sync_channel::<()>(2);
    let (gate_tx, gate_rx) = mpsc::sync_channel::<()>(0);
    let gate_rx = Arc::new(Mutex::new(Some(gate_rx)));
    let sync_calls = Arc::new(AtomicUsize::new(0));
    let first_was_cancelled = Arc::new(AtomicBool::new(false));

    let sync_calls_bg = Arc::clone(&sync_calls);
    let first_was_cancelled_bg = Arc::clone(&first_was_cancelled);
    let bg_tmp_dir = tmp_dir.clone();
    session.set_background_sync_runner(move |bg_mgr, force| {
        assert!(!force);
        let call_n = sync_calls_bg.fetch_add(1, Ordering::SeqCst) + 1;
        let acct = bg_mgr.player_account_id.expect("linked account");
        if call_n == 1 {
            let _ = started_tx.send(());
            if let Some(rx) = gate_rx.lock().unwrap().take() {
                let _ = rx.recv();
            }
            if bg_mgr.is_cancelled() {
                first_was_cancelled_bg.store(true, Ordering::SeqCst);
                return Err("Sync cancelled".into());
            }
        }
        let heroes_json =
            format!(r#"[{{"hero_id": 1, "last_played": {now}, "games": 18, "win": 15}}]"#);
        let matches_json = format!(
            r#"[{{"hero_id": 1, "player_slot": 0, "radiant_win": true, "start_time": {now}}}]"#
        );
        bg_mgr
            .write_cached_files(None, Some(&heroes_json), LocalCacheManager::now_unix())
            .map_err(|e| e.0)?;
        let matches_path = bg_tmp_dir
            .join("players")
            .join(acct.to_string())
            .join("player_matches.json");
        std::fs::write(matches_path, matches_json).map_err(|e| e.to_string())?;
        Ok(format!("Synced #{acct} (call {call_n})"))
    });

    // 1. Start initial sync for Steam32 101_194_485 and hold it in flight.
    assert!(execute_command(&mut session, "account 101194485").unwrap());
    started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(session.sync_in_flight);
    assert_eq!(sync_calls.load(Ordering::SeqCst), 1);

    // 2. Reapply same account (via Steam64 and non-explicit mode): must keep first worker alive and not spawn a second.
    assert!(execute_command(&mut session, "account 76561198061460213").unwrap());
    session.set_account_id(Some(101_194_485), false);
    let _ = session.sync_if_player_stale();
    assert!(session.sync_in_flight);
    assert_eq!(session.db_status, "DB [SYNCING...]");
    assert_eq!(sync_calls.load(Ordering::SeqCst), 1);

    // 3. Release the held first worker and confirm it completes without cancellation and populates Comfort v3.
    gate_tx.send(()).unwrap();
    wait_for_sync_idle(&mut session);
    assert!(!session.sync_in_flight);
    assert!(!first_was_cancelled.load(Ordering::SeqCst));
    assert_eq!(sync_calls.load(Ordering::SeqCst), 1);
    assert_eq!(session.matrix.hero(HeroId(1)).unwrap().personal_matches, 18);

    // 4. Switching to a different account while a sync is in flight must still cancel the prior generation.
    let (started2_tx, started2_rx) = mpsc::sync_channel::<()>(1);
    let (gate2_tx, gate2_rx) = mpsc::sync_channel::<()>(0);
    let gate2_rx = Arc::new(Mutex::new(Some(gate2_rx)));
    let second_cancelled = Arc::new(AtomicBool::new(false));
    let second_cancelled_bg = Arc::clone(&second_cancelled);
    let (done2_tx, done2_rx) = mpsc::sync_channel::<()>(1);
    session.set_background_sync_runner(move |bg_mgr, _force| {
        if bg_mgr.player_account_id == Some(222_333_444) {
            let _ = started2_tx.send(());
            if let Some(rx) = gate2_rx.lock().unwrap().take() {
                let _ = rx.recv();
            }
            second_cancelled_bg.store(bg_mgr.is_cancelled(), Ordering::SeqCst);
            let _ = done2_tx.send(());
            return Err("Cancelled".into());
        }
        Ok("Switched ok".into())
    });

    assert!(execute_command(&mut session, "account 222333444").unwrap());
    started2_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(execute_command(&mut session, "account none").unwrap());
    assert!(!session.sync_in_flight);
    gate2_tx.send(()).unwrap();
    done2_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(
        second_cancelled.load(Ordering::SeqCst),
        "Unlinking or switching account must cancel the prior in-flight sync"
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn bracket_auto_selects_from_rank_tier_and_persists_manual_selection() {
    use truesight_adapters::sync::{
        AccountLinkConfig, BracketConfig, LocalCacheManager, load_app_config_from,
        save_account_config_to,
    };
    use truesight_core::domain::Bracket;

    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_app_bracket_persist_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let cache_dir = tmp_dir.join("cache");
    let cfg_path = tmp_dir.join("config.toml");

    // 1. Auto mode with cached rank_tier=73 (Divine) boots directly on Divine instead of Legend.
    let mgr = LocalCacheManager::with_dir(cache_dir.clone(), 127_255_741);
    mgr.write_cached_profile_json(r#"{"rank_tier":73}"#)
        .unwrap();
    let s1 = AppSession::with_cache_and_config(mgr.clone(), Some(cfg_path.clone())).unwrap();
    assert_eq!(s1.draft.bracket, Bracket::Divine);
    assert_eq!(s1.bracket_config, BracketConfig::Auto);

    // 2. Background sync completion with updated rank_tier=62 (Ancient) updates Auto bracket.
    let mut s_sync = AppSession::with_cache_and_config(
        LocalCacheManager::with_dir(cache_dir.clone(), 127_255_741),
        Some(cfg_path.clone()),
    )
    .unwrap();
    s_sync.set_background_sync_runner(|bg_mgr, _force| {
        bg_mgr
            .write_cached_profile_json(r#"{"rank_tier":62}"#)
            .map_err(|e| e.0)?;
        Ok("Synced player profile".to_string())
    });
    assert!(s_sync.start_background_sync(true));
    wait_for_sync_idle(&mut s_sync);
    assert_eq!(s_sync.draft.bracket, Bracket::Ancient);
    assert_eq!(s_sync.bracket_config, BracketConfig::Auto);

    // 3. Manual bracket override persists in config.toml alongside account_id and survives restart,
    // even when cached/synced OpenDota rank_tier reports a different medal or null.
    save_account_config_to(&cfg_path, AccountLinkConfig::Explicit(127_255_741)).unwrap();
    s_sync.set_bracket(Bracket::Immortal);
    assert_eq!(
        s_sync.bracket_config,
        BracketConfig::Explicit(Bracket::Immortal)
    );
    let persisted = load_app_config_from(&cfg_path);
    assert_eq!(
        persisted.account_link,
        AccountLinkConfig::Explicit(127_255_741)
    );
    assert_eq!(
        persisted.bracket,
        BracketConfig::Explicit(Bracket::Immortal)
    );

    let mut restarted = AppSession::with_cache_and_config(
        LocalCacheManager::with_dir(cache_dir.clone(), 127_255_741),
        Some(cfg_path.clone()),
    )
    .unwrap();
    assert_eq!(restarted.draft.bracket, Bracket::Immortal);
    assert_eq!(
        restarted.bracket_config,
        BracketConfig::Explicit(Bracket::Immortal)
    );

    // Explicit manual bracket must NOT be overwritten when sync reports rank_tier=33 or null.
    restarted.set_background_sync_runner(|bg_mgr, _force| {
        bg_mgr
            .write_cached_profile_json(r#"{"rank_tier":33}"#)
            .map_err(|e| e.0)?;
        Ok("Synced lower tier".to_string())
    });
    assert!(restarted.start_background_sync(true));
    wait_for_sync_idle(&mut restarted);
    assert_eq!(restarted.draft.bracket, Bracket::Immortal);

    // 4. `bracket auto` CLI command clears explicit override and switches back to cached rank_tier.
    assert!(execute_command(&mut restarted, "bracket auto").unwrap());
    assert_eq!(restarted.bracket_config, BracketConfig::Auto);
    assert_eq!(restarted.draft.bracket, Bracket::Crusader);
    assert_eq!(load_app_config_from(&cfg_path).bracket, BracketConfig::Auto);

    // 5. Uncalibrated (rank_tier: null) falls back cleanly to Legend on startup.
    mgr.write_cached_profile_json(r#"{"rank_tier":null}"#)
        .unwrap();
    let uncal = AppSession::with_cache_and_config(mgr, Some(cfg_path.clone())).unwrap();
    assert_eq!(uncal.draft.bracket, Bracket::Legend);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn picking_allied_hero_updates_cache_manager_target_item_heroes() {
    use truesight_core::domain::{HeroId, Side};
    let mut session = AppSession::new().unwrap();
    session.set_slot_manual(Side::Allies, 0, HeroId(74));
    assert!(
        session
            .cache_mgr
            .effective_target_item_heroes()
            .contains(&HeroId(74)),
        "picking allied hero 74 must update cache_mgr.effective_target_item_heroes()"
    );
}

#[test]
fn sync_target_item_heroes_tracks_role_pairs_and_refreshes_on_role_change() {
    use truesight_adapters::sync::LocalCacheManager;
    use truesight_core::domain::{HeroId, Role, Side};

    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_role_swap_refresh_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();
    std::fs::write(
        tmp_dir.join("hero_item_stats.json"),
        r#"[{"heroId":32,"role":"Mid","bracket":"HERALD_GUARDIAN","itemStartingPurchase":[],"itemFullPurchase":[{"itemId":174,"phase":"Core","timeSecs":1080,"instance":0,"matchCount":1000,"winCount":520}]},{"heroId":32,"role":"Mid","bracket":"CRUSADER_ARCHON","itemStartingPurchase":[],"itemFullPurchase":[{"itemId":174,"phase":"Core","timeSecs":960,"instance":0,"matchCount":1000,"winCount":540}]},{"heroId":32,"role":"Mid","bracket":"LEGEND_ANCIENT","itemStartingPurchase":[],"itemFullPurchase":[{"itemId":174,"phase":"Core","timeSecs":900,"instance":0,"matchCount":1000,"winCount":550}]},{"heroId":32,"role":"Mid","bracket":"DIVINE_IMMORTAL","itemStartingPurchase":[],"itemFullPurchase":[{"itemId":174,"phase":"Core","timeSecs":840,"instance":0,"matchCount":1000,"winCount":570}]}]"#,
    )
    .unwrap();

    let token = "eyJhbGciOinone.eyJleHAiOjQxMDI0NDQ4MDB9.sig".to_string();
    let mut mgr = LocalCacheManager::with_optional_account(tmp_dir.clone(), None);
    mgr.stratz_api_token = Some(token.clone());
    let mut session =
        AppSession::with_cache_and_config(mgr, Some(tmp_dir.join("config.toml"))).unwrap();
    session.cache_mgr.stratz_api_token = Some(token);

    assert!(execute_command(&mut session, "ally 2 riki").unwrap());
    assert!(
        session
            .cache_mgr
            .target_item_hero_roles
            .contains(&(HeroId(32), Role::Mid)),
        "ally 2 Riki must track (HeroId(32), Role::Mid) in cache_mgr: {:?}",
        session.cache_mgr.target_item_hero_roles
    );
    assert!(session.cache_mgr.target_item_hero_ids.contains(&HeroId(32)));

    session.toggle_post_draft_build_view();
    assert!(session.is_post_draft_build_view());

    // Wait for any initial background check to settle cleanly.
    wait_for_sync_idle(&mut session);

    // Swapping Riki from Pos 2 (Mid) -> Pos 1 (Carry) changes active_build_hero().role
    // and must trigger background refresh for uncached Role::Carry.
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let calls_bg = std::sync::Arc::clone(&calls);
    session.set_background_sync_runner(move |_mgr, _force| {
        calls_bg.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok("ok".into())
    });

    session.swap_slots(Side::Allies, 1, 0);
    assert!(
        session
            .cache_mgr
            .target_item_hero_roles
            .contains(&(HeroId(32), Role::Carry)),
        "swap_slots must update target_item_hero_roles to Carry: {:?}",
        session.cache_mgr.target_item_hero_roles
    );
    assert!(
        calls.load(std::sync::atomic::Ordering::SeqCst) >= 1 || session.sync_in_flight,
        "changing active build hero role from Mid -> Carry must trigger uncached item refresh"
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
