//! Game states: menus, new matches, captures that start and stop.

use crate::AppSession;
use crate::session::tests::support::wait_for_sync_idle;

#[test]
fn gsi_http_listener_reconciles_full_session_state_after_overflow_when_peer_stops() {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;
    use truesight_adapters::gsi::BoundedGsiListener;
    use truesight_core::domain::Faction;

    let mut listener = BoundedGsiListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr();
    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_gsi_reconcile_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let mut session = AppSession::new().unwrap();
    session.cache_mgr = truesight_adapters::sync::LocalCacheManager::with_dir(tmp_dir.clone(), 0);
    session.set_background_sync_runner(|_, _| Ok("Mock sync ok".into()));
    session.set_account_auto();

    let post_json = |body: &str| {
        let mut s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        write!(
            s,
            "POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        )
        .unwrap();
        s.flush().unwrap();
        let mut resp = String::new();
        let _ = s.read_to_string(&mut resp);
        assert!(
            resp.starts_with("HTTP/1.1 200"),
            "Expected 200 OK, got: {resp}"
        );
    };

    // 1. Pre-reset match traffic (old hero + in-progress state)
    post_json(
        r#"{"map":{"game_state":"DOTA_GAMERULES_STATE_GAME_IN_PROGRESS","clock_time":1200},"truesight_pick":{"side":"ally","slot":0,"hero_id":67}}"#,
    );

    // 2. Match transition reset + Dire faction + SteamID + 16 distinct bans (exceeds 16-item capacity)
    post_json(concat!(
        r#"{"map":{"game_state":"DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD","clock_time":-90},"#,
        r#""player":{"team_name":"dire","steamid":"127255741"},"#,
        r#""draft":{"team2":{"ban0_id":3,"ban1_id":4,"ban2_id":6,"ban3_id":7,"ban4_id":8,"ban5_id":9,"ban6_id":10,"ban7_id":11},"#,
        r#""team3":{"ban0_id":12,"ban1_id":14,"ban2_id":15,"ban3_id":16,"ban4_id":18,"ban5_id":19,"ban6_id":20,"ban7_id":21}}}"#,
    ));

    // 3. Saturate with all 10 picks plus replay player mappings, then stop sending
    let ally_heroes = [1_u16, 13, 97, 79, 5];
    let enemy_heroes = [94_u16, 17, 2, 100, 30];
    for (slot, hid) in ally_heroes.iter().enumerate() {
        post_json(&format!(
            r#"{{"truesight_pick":{{"side":"ally","slot":{slot},"hero_id":{hid}}}}}"#
        ));
    }
    for (slot, hid) in enemy_heroes.iter().enumerate() {
        post_json(&format!(
            r#"{{"truesight_pick":{{"side":"enemy","slot":{slot},"hero_id":{hid}}}}}"#
        ));
    }
    post_json(concat!(
        r#"{"map":{"game_state":"DOTA_GAMERULES_STATE_HERO_SELECTION","clock_time":35},"#,
        r#""player":{"team2":{"player0":{"steamid":"76561198087521469","team_name":"dire"}},"#,
        r#""team3":{"player5":{"steamid":"76561198000000005","team_name":"radiant"}}},"#,
        r#""hero":{"team2":{"player0":{"name":"npc_dota_hero_antimage"}}}}"#,
    ));

    // 4. Single poll_live_sources drains overflowed HTTP queue and reconciles coherent 5v5 + 16 bans
    assert!(session.poll_live_sources(Some(&mut listener), None));
    let stats_after_first = listener.queue_stats();
    assert!(
        stats_after_first.dropped > 0,
        "Expected overflow drops: {stats_after_first:?}"
    );
    assert_eq!(stats_after_first.recovered_resyncs, 1);
    assert_eq!(session.draft.ally_faction, Faction::Dire);
    assert_eq!(session.cache_mgr.player_account_id, Some(127_255_741));
    assert_eq!(session.draft.allies.iter().flatten().count(), 5);
    assert_eq!(session.draft.enemies.iter().flatten().count(), 5);
    assert_eq!(session.draft.bans.iter().flatten().count(), 16);
    assert!(
        !session
            .draft
            .allies
            .iter()
            .flatten()
            .any(|p| p.hero_id.0 == 67),
        "Pre-reset hero 67 must not leak into reconciled new match"
    );

    // Drain any auto-triggered player sync completion before verifying idle poll stability.
    wait_for_sync_idle(&mut session);

    // 5. Polling again with no traffic must not falsely increment recovered_resyncs
    assert!(!session.poll_live_sources(Some(&mut listener), None));
    assert_eq!(listener.queue_stats().recovered_resyncs, 1);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn session_suppresses_vision_during_wait_for_players_and_resumes_in_hero_selection() {
    use std::time::Duration;
    use truesight_adapters::vision::{
        BoundedVisionWorker, RgbFrame, ScreenFrameSource, TopBarSlotRect,
        compute_topbar_slot_rects, parse_hero_atlas,
    };
    use truesight_core::domain::HeroId;
    use truesight_core::ports::DraftEvent;

    struct StationarySource(RgbFrame);
    impl ScreenFrameSource for StationarySource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, truesight_core::ports::PortError> {
            Ok(Some(self.0.clone()))
        }
    }

    fn paint_slot(
        frame: &mut [u8],
        frame_w: usize,
        rect: TopBarSlotRect,
        hero_rgb: &[u8],
        src_w: usize,
        src_h: usize,
    ) {
        for dy in 0..rect.height {
            let sy = (dy * src_h) / rect.height;
            for dx in 0..rect.width {
                let sx = (dx * src_w) / rect.width;
                let src_idx = (sy * src_w + sx) * 3;
                let dst_idx = ((rect.y + dy) * frame_w + (rect.x + dx)) * 3;
                frame[dst_idx..dst_idx + 3].copy_from_slice(&hero_rgb[src_idx..src_idx + 3]);
            }
        }
    }

    let atlas = parse_hero_atlas().unwrap();
    let (w, h) = (1920usize, 1080usize);
    let mut rgb = vec![0u8; w * h * 3];
    let (rad_r, dire_r) = compute_topbar_slot_rects(w, h);
    paint_slot(
        &mut rgb,
        w,
        rad_r[0],
        &atlas.heroes[&HeroId(1)],
        atlas.hero_width,
        atlas.hero_height,
    );
    paint_slot(
        &mut rgb,
        w,
        dire_r[0],
        &atlas.heroes[&HeroId(94)],
        atlas.hero_width,
        atlas.hero_height,
    );

    let mut worker = BoundedVisionWorker::spawn_with_source(StationarySource(RgbFrame {
        width: w,
        height: h,
        source_height: None,
        capture_strip_rect: None,
        rgb,
    }))
    .unwrap();

    let mut session = AppSession::new().unwrap();
    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD".into(),
        game_time_secs: -90,
    });
    for _ in 0..8 {
        session.poll_live_sources(None, Some(&mut worker));
        std::thread::sleep(Duration::from_millis(30));
    }
    assert_eq!(
        session.draft.allies.iter().flatten().count(),
        0,
        "Vision must remain suppressed during WAIT_FOR_PLAYERS_TO_LOAD"
    );
    assert_eq!(
        session.draft.enemies.iter().flatten().count(),
        0,
        "Vision must remain suppressed during WAIT_FOR_PLAYERS_TO_LOAD"
    );

    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_HERO_SELECTION".into(),
        game_time_secs: -60,
    });
    for _ in 0..40 {
        session.poll_live_sources(None, Some(&mut worker));
        if session.draft.allies.iter().flatten().count() == 1
            && session.draft.enemies.iter().flatten().count() == 1
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(session.draft.allies.iter().flatten().count(), 1);
    assert_eq!(session.draft.enemies.iter().flatten().count(), 1);
}

#[test]
fn live_gsi_init_and_custom_setup_suppress_vision_and_restore_across_match_transitions() {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;
    use truesight_adapters::gsi::BoundedGsiListener;
    use truesight_adapters::vision::{
        BoundedVisionWorker, RgbFrame, ScreenFrameSource, compute_topbar_slot_rects,
        parse_hero_atlas,
    };
    use truesight_core::domain::{HeroId, Side};

    struct StationarySource(RgbFrame);
    impl ScreenFrameSource for StationarySource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, truesight_core::ports::PortError> {
            Ok(Some(self.0.clone()))
        }
    }

    fn paint_slot(
        frame: &mut [u8],
        frame_w: usize,
        rect: truesight_adapters::vision::TopBarSlotRect,
        hero_rgb: &[u8],
        src_w: usize,
        src_h: usize,
    ) {
        for dy in 0..rect.height {
            let sy = (dy * src_h) / rect.height;
            for dx in 0..rect.width {
                let sx = (dx * src_w) / rect.width;
                let s = (sy * src_w + sx) * 3;
                let d = ((rect.y + dy) * frame_w + (rect.x + dx)) * 3;
                frame[d..d + 3].copy_from_slice(&hero_rgb[s..s + 3]);
            }
        }
    }

    let atlas = parse_hero_atlas().unwrap();
    let (w, h) = (1920usize, 1080usize);
    let mut rgb = vec![0u8; w * h * 3];
    let (rad_r, dire_r) = compute_topbar_slot_rects(w, h);
    paint_slot(
        &mut rgb,
        w,
        rad_r[0],
        &atlas.heroes[&HeroId(1)],
        atlas.hero_width,
        atlas.hero_height,
    );
    paint_slot(
        &mut rgb,
        w,
        dire_r[0],
        &atlas.heroes[&HeroId(94)],
        atlas.hero_width,
        atlas.hero_height,
    );

    let mut listener = BoundedGsiListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr();
    let send_state = |state: &str, clock: i32| {
        let body = format!(r#"{{"map":{{"game_state":"{state}","clock_time":{clock}}}}}"#);
        let req = format!(
            "POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let mut s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        s.write_all(req.as_bytes()).unwrap();
        s.flush().unwrap();
        let mut resp = String::new();
        let _ = s.read_to_string(&mut resp);
        assert!(
            resp.starts_with("HTTP/1.1 200"),
            "Expected 200 OK, got: {resp}"
        );
    };

    let mut worker = BoundedVisionWorker::spawn_with_source(StationarySource(RgbFrame {
        width: w,
        height: h,
        source_height: None,
        capture_strip_rect: None,
        rgb,
    }))
    .unwrap();

    // 1. Absent GSI (None) allows vision picks normally (VisionCaptureMode::Any).
    let mut absent_gsi_session = AppSession::new().unwrap();
    for _ in 0..30 {
        absent_gsi_session.poll_live_sources(None, Some(&mut worker));
        if absent_gsi_session.draft.allies.iter().flatten().count() == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(absent_gsi_session.draft.allies.iter().flatten().count(), 1);

    // 2. Fresh session in INIT and CUSTOM_GAME_SETUP receives 0 new vision picks (no reset_draft()).
    let mut session = AppSession::new().unwrap();
    send_state("DOTA_GAMERULES_STATE_INIT", 0);
    for _ in 0..8 {
        session.poll_live_sources(Some(&mut listener), Some(&mut worker));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        session.last_gsi_state.contains("DOTA_GAMERULES_STATE_INIT"),
        "Expected INIT state in AppSession, got: {}",
        session.last_gsi_state
    );
    assert_eq!(
        session.draft.allies.iter().flatten().count(),
        0,
        "INIT must prevent new vision picks without requiring manual reset_draft()"
    );

    send_state("DOTA_GAMERULES_STATE_CUSTOM_GAME_SETUP", -10);
    for _ in 0..8 {
        session.poll_live_sources(Some(&mut listener), Some(&mut worker));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        session
            .last_gsi_state
            .contains("DOTA_GAMERULES_STATE_CUSTOM_GAME_SETUP")
    );
    assert_eq!(
        session.draft.allies.iter().flatten().count(),
        0,
        "CUSTOM_GAME_SETUP must prevent new vision picks without requiring manual reset_draft()"
    );

    // 3. HERO_SELECTION lifts suppression and populates match picks; PRE_GAME/GAME_IN_PROGRESS continue.
    send_state("DOTA_GAMERULES_STATE_HERO_SELECTION", 45);
    for _ in 0..40 {
        session.poll_live_sources(Some(&mut listener), Some(&mut worker));
        if session.draft.allies.iter().flatten().count() == 1
            && session.draft.enemies.iter().flatten().count() == 1
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(session.draft.allies.iter().flatten().count(), 1);
    assert_eq!(session.draft.enemies.iter().flatten().count(), 1);

    for (state, clock) in [
        ("DOTA_GAMERULES_STATE_PRE_GAME", -20),
        ("DOTA_GAMERULES_STATE_GAME_IN_PROGRESS", 120),
    ] {
        send_state(state, clock);
        session.poll_live_sources(Some(&mut listener), Some(&mut worker));
        assert!(
            session.last_gsi_state.contains(state),
            "Expected state {state}"
        );
    }

    // 4. Existing draft picks stay preserved across INIT / CUSTOM_GAME_SETUP / POST_GAME / DISCONNECT
    //    for post-game review or manual testing, until HERO_SELECTION automatically resets them.
    session.set_slot_manual(Side::Allies, 3, HeroId(2));
    assert!(session.draft.allies[3].is_some());

    for (state, clock) in [
        ("DOTA_GAMERULES_STATE_POST_GAME", 2000),
        ("DOTA_GAMERULES_STATE_DISCONNECT", 2005),
        ("DOTA_GAMERULES_STATE_INIT", 0),
        ("DOTA_GAMERULES_STATE_CUSTOM_GAME_SETUP", -5),
    ] {
        send_state(state, clock);
        for _ in 0..4 {
            session.poll_live_sources(Some(&mut listener), Some(&mut worker));
            std::thread::sleep(Duration::from_millis(15));
        }
        assert!(
            session.last_gsi_state.contains(state),
            "Expected state {state}"
        );
        assert!(
            session.draft.allies[3].is_some(),
            "Prior draft picks must stay preserved during {state}"
        );
    }

    send_state("DOTA_GAMERULES_STATE_HERO_SELECTION", 50);
    for _ in 0..40 {
        session.poll_live_sources(Some(&mut listener), Some(&mut worker));
        if session.draft.allies[3].is_none() && session.draft.allies.iter().flatten().count() == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        session.draft.allies[3].is_none(),
        "Transitioning to HERO_SELECTION must automatically clear stale prior-match picks"
    );
    assert_eq!(session.draft.allies.iter().flatten().count(), 1);
}

#[test]
fn session_and_cli_surface_capture_availability_and_allow_manual_picks_when_unavailable() {
    use truesight_adapters::vision::{CaptureAvailability, CaptureBackendKind};

    let mut session = AppSession::new().unwrap();
    let unavailable = CaptureAvailability::Unavailable {
        backend: CaptureBackendKind::WindowsNative,
        reason: "Native Windows capture backend is not implemented yet (#12); manual pick mode & GSI remain active.".into(),
    };
    session.set_vision_availability(&unavailable);
    assert_eq!(session.vision_status, "CAP: MANUAL");
    assert!(session.vision_detail.contains("#12"));
    assert!(!session.vision_available);

    // Manual draft entry & polling with vision_worker = None must remain completely functional.
    assert!(crate::execute_command(&mut session, "ally 1 anti-mage").is_ok());
    session.poll_live_sources(None, None);
    assert_eq!(
        session.draft.allies[0].map(|p| p.hero_id),
        Some(truesight_core::domain::HeroId(1))
    );

    let cli_out = crate::render_dashboard_string(&session, false);
    assert!(
        cli_out.contains("Vision: CAP: MANUAL"),
        "CLI header must surface capture status explicitly: {cli_out}"
    );

    let available = CaptureAvailability::Available {
        backend: CaptureBackendKind::X11,
        detail: "X11/XWayland (xprop + import)".into(),
    };
    session.set_vision_availability(&available);
    assert_eq!(session.vision_status, "CAP: X11");
    assert!(session.vision_available);

    type HealthStep =
        Result<Option<truesight_adapters::vision::RgbFrame>, truesight_core::ports::PortError>;
    type HealthQueue = std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<HealthStep>>>;

    // Runtime worker health updates UI/CLI status from WaitingForGame -> ERR -> LIVE cleanly.
    struct HealthSequence(HealthQueue);
    impl truesight_adapters::vision::ScreenFrameSource for HealthSequence {
        fn capture_frame(
            &mut self,
        ) -> Result<Option<truesight_adapters::vision::RgbFrame>, truesight_core::ports::PortError>
        {
            self.0.lock().unwrap().pop_front().unwrap_or_else(|| {
                Ok(Some(truesight_adapters::vision::RgbFrame::new(
                    1280,
                    60,
                    vec![0; 1280 * 60 * 3],
                )))
            })
        }
    }

    let steps = std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::from([
        Err(truesight_core::ports::PortError(
            "Windows capture failed: handle lost".into(),
        )),
    ])));
    let mut worker = truesight_adapters::vision::BoundedVisionWorker::spawn_with_source(
        HealthSequence(std::sync::Arc::clone(&steps)),
    )
    .unwrap();
    let win_avail = CaptureAvailability::Available {
        backend: CaptureBackendKind::WindowsNative,
        detail: "Windows Win32/GDI (xcap)".into(),
    };
    session.set_vision_availability(&win_avail);

    let err_deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while std::time::Instant::now() < err_deadline {
        session.poll_live_sources(None, Some(&mut worker));
        if session.vision_status == "WIN32: ERR" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(session.vision_status, "WIN32: ERR");
    assert!(!session.vision_available);
    assert!(session.vision_error);
    assert!(session.vision_detail.contains("handle lost"));
    assert!(
        session
            .vision_detail
            .to_ascii_lowercase()
            .contains("manual")
    );
    let cli_err1 = crate::render_dashboard_string(&session, false);
    assert!(
        cli_err1.contains("Vision: WIN32: ERR") && cli_err1.contains("handle lost"),
        "CLI dashboard must render failure reason alongside ERR badge: {cli_err1}"
    );

    // Changing the failure reason under the same `WIN32: ERR` badge must trigger redraw & update CLI output.
    steps
        .lock()
        .unwrap()
        .push_back(Err(truesight_core::ports::PortError(
            "Windows window enumeration failed: access denied".into(),
        )));
    worker.reset();
    let mut changed_on_second_err = false;
    let err2_deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while std::time::Instant::now() < err2_deadline {
        if session.poll_live_sources(None, Some(&mut worker))
            && session.vision_detail.contains("access denied")
        {
            changed_on_second_err = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(
        changed_on_second_err,
        "Changing error detail under same WIN32: ERR badge must trigger redraw"
    );
    let cli_err2 = crate::render_dashboard_string(&session, false);
    assert!(cli_err2.contains("access denied"));

    steps
        .lock()
        .unwrap()
        .push_back(Ok(Some(truesight_adapters::vision::RgbFrame::new(
            1280,
            60,
            vec![0; 1280 * 60 * 3],
        ))));
    worker.reset();
    let live_deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while std::time::Instant::now() < live_deadline {
        session.poll_live_sources(None, Some(&mut worker));
        if session.vision_status == "WIN32: LIVE" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(session.vision_status, "WIN32: LIVE");
    assert!(session.vision_available);
    assert!(crate::render_dashboard_string(&session, false).contains("Vision: WIN32: LIVE"));
}

#[test]
fn session_rejects_pre_match_menu_frames_and_transitions_cleanly_to_live_match() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use truesight_adapters::vision::{
        BoundedVisionWorker, RgbFrame, ScreenFrameSource, TopBarSlotRect,
        compute_ingame_topbar_slot_rects, compute_pickphase_topbar_slot_rects, parse_hero_atlas,
    };
    use truesight_core::domain::HeroId;
    use truesight_core::ports::DraftEvent;

    struct SharedFrameSource {
        frame: Arc<Mutex<RgbFrame>>,
        captures: Arc<AtomicUsize>,
    }
    impl ScreenFrameSource for SharedFrameSource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, truesight_core::ports::PortError> {
            self.captures.fetch_add(1, Ordering::Release);
            Ok(Some(self.frame.lock().unwrap().clone()))
        }
    }

    fn paint_slot(
        frame: &mut [u8],
        frame_w: usize,
        rect: TopBarSlotRect,
        hero_rgb: &[u8],
        src_w: usize,
        src_h: usize,
        full_crop: bool,
    ) {
        let (sx0, sw0, sy0, sh0) = if full_crop {
            (0_usize, src_w, 0_usize, src_h)
        } else {
            (4_usize, src_w - 8, 2_usize, src_h - 4)
        };
        for dy in 0..rect.height {
            let sy = sy0 + (dy * sh0) / rect.height;
            for dx in 0..rect.width {
                let sx = sx0 + (dx * sw0) / rect.width;
                let si = (sy * src_w + sx) * 3;
                let di = ((rect.y + dy) * frame_w + (rect.x + dx)) * 3;
                frame[di..di + 3].copy_from_slice(&hero_rgb[si..si + 3]);
            }
        }
    }

    // Synthetic 2560x115 main-menu navigation chrome matching the measured menu tab geometry.
    let (mw, mh) = (2560_usize, 115_usize);
    let mut menu_rgb = vec![16_u8; mw * mh * 3];
    for y in 0..mh {
        let vy = (y as f32 / 46.0).clamp(0.0, 1.0);
        for x in 0..mw {
            let idx = (y * mw + x) * 3;
            let slant_x = 918.0 - (y as f32) * 0.25;
            let xf = x as f32;
            let px = if (760.0..=965.0).contains(&xf) && y < 60 {
                let horiz = if xf < slant_x {
                    let t = ((xf - 760.0) / (slant_x - 760.0)).clamp(0.0, 1.0);
                    (1.0 - (t - 0.55).abs() * 0.65).clamp(0.35, 1.0)
                } else {
                    let drop = ((xf - slant_x) / 42.0).clamp(0.0, 1.0);
                    (0.55 * (1.0 - drop)).clamp(0.05, 0.55)
                };
                let lit = vy * horiz;
                let text_band: f32 =
                    if (28..=38).contains(&y) && (805..=895).contains(&x) && (x % 9) < 5 {
                        38.0
                    } else {
                        0.0
                    };
                [
                    (30.0 + 128.0 * lit + text_band).min(255.0),
                    (40.0 + 140.0 * lit + text_band).min(255.0),
                    (55.0 + 150.0 * lit + text_band).min(255.0),
                ]
            } else {
                [18.0, 22.0, 30.0]
            };
            menu_rgb[idx] = px[0] as u8;
            menu_rgb[idx + 1] = px[1] as u8;
            menu_rgb[idx + 2] = px[2] as u8;
        }
    }

    let atlas = parse_hero_atlas().unwrap();
    let shared_frame = Arc::new(Mutex::new(RgbFrame::new(mw, mh, menu_rgb)));
    let captures = Arc::new(AtomicUsize::new(0));
    let mut worker = BoundedVisionWorker::spawn_with_source(SharedFrameSource {
        frame: Arc::clone(&shared_frame),
        captures: Arc::clone(&captures),
    })
    .unwrap();
    let mut session = AppSession::new().unwrap();

    // 1. Pre-match main menu with absent GSI (last_rules_state == None) must emit 0 phantom picks
    // across >= 2 captures (covering the 2-frame initial confirmation window).
    for _ in 0..120 {
        session.poll_live_sources(None, Some(&mut worker));
        if captures.load(Ordering::Acquire) >= 2 {
            // Drain any queued events from the second capture before asserting.
            std::thread::sleep(Duration::from_millis(50));
            session.poll_live_sources(None, Some(&mut worker));
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(
        captures.load(Ordering::Acquire) >= 2,
        "Expected >= 2 pre-match menu captures during Step 1"
    );
    assert_eq!(
        session.draft.allies.iter().flatten().count(),
        0,
        "Pre-match menu without GSI must leave allies empty, got: {:?}",
        session.draft.allies
    );
    assert_eq!(
        session.draft.enemies.iter().flatten().count(),
        0,
        "Pre-match menu without GSI must leave enemies empty, got: {:?}",
        session.draft.enemies
    );

    // 2. Match starts: WAIT_FOR_PLAYERS_TO_LOAD -> HERO_SELECTION with real PickPhase portraits.
    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD".into(),
        game_time_secs: -90,
    });
    let (vw, vh) = (2560_usize, 1440_usize);
    let (rad_pick, dire_pick) = compute_pickphase_topbar_slot_rects(vw, vh);
    let mut pick_rgb = vec![15_u8; vw * 160 * 3];
    paint_slot(
        &mut pick_rgb,
        vw,
        rad_pick[0],
        &atlas.heroes[&HeroId(88)],
        atlas.hero_width,
        atlas.hero_height,
        false,
    );
    paint_slot(
        &mut pick_rgb,
        vw,
        dire_pick[0],
        &atlas.heroes[&HeroId(2)],
        atlas.hero_width,
        atlas.hero_height,
        false,
    );
    *shared_frame.lock().unwrap() = RgbFrame::with_source_height(vw, 160, vh, pick_rgb);
    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_HERO_SELECTION".into(),
        game_time_secs: 45,
    });
    for _ in 0..40 {
        session.poll_live_sources(None, Some(&mut worker));
        let allies: Vec<u16> = session
            .draft
            .allies
            .iter()
            .flatten()
            .map(|p| p.hero_id.0)
            .collect();
        let enemies: Vec<u16> = session
            .draft
            .enemies
            .iter()
            .flatten()
            .map(|p| p.hero_id.0)
            .collect();
        if allies == [88] && enemies == [2] {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let allies_pick: Vec<u16> = session
        .draft
        .allies
        .iter()
        .flatten()
        .map(|p| p.hero_id.0)
        .collect();
    let enemies_pick: Vec<u16> = session
        .draft
        .enemies
        .iter()
        .flatten()
        .map(|p| p.hero_id.0)
        .collect();
    assert_eq!(allies_pick, vec![88]);
    assert_eq!(enemies_pick, vec![2]);

    // 3. Transition to GAME_IN_PROGRESS with InGame portraits (adding Anti-Mage=1 on allies).
    let (rad_ig, dire_ig) = compute_ingame_topbar_slot_rects(vw, vh);
    let mut ig_rgb = vec![15_u8; vw * 160 * 3];
    paint_slot(
        &mut ig_rgb,
        vw,
        rad_ig[0],
        &atlas.heroes[&HeroId(88)],
        atlas.hero_width,
        atlas.hero_height,
        true,
    );
    paint_slot(
        &mut ig_rgb,
        vw,
        rad_ig[1],
        &atlas.heroes[&HeroId(1)],
        atlas.hero_width,
        atlas.hero_height,
        true,
    );
    paint_slot(
        &mut ig_rgb,
        vw,
        dire_ig[0],
        &atlas.heroes[&HeroId(2)],
        atlas.hero_width,
        atlas.hero_height,
        true,
    );
    *shared_frame.lock().unwrap() = RgbFrame::with_source_height(vw, 160, vh, ig_rgb);
    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
        game_time_secs: 60,
    });
    for _ in 0..160 {
        session.poll_live_sources(None, Some(&mut worker));
        let allies_cnt = session.draft.allies.iter().flatten().count();
        let enemies_cnt = session.draft.enemies.iter().flatten().count();
        if allies_cnt == 2 && enemies_cnt == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let mut allies_ig: Vec<u16> = session
        .draft
        .allies
        .iter()
        .flatten()
        .map(|p| p.hero_id.0)
        .collect();
    allies_ig.sort_unstable();
    let enemies_ig: Vec<u16> = session
        .draft
        .enemies
        .iter()
        .flatten()
        .map(|p| p.hero_id.0)
        .collect();
    assert_eq!(allies_ig, vec![1, 88]);
    assert_eq!(enemies_ig, vec![2]);
}
