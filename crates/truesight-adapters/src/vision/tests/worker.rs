//! Vision worker: resets, runtime health and capture errors.

use std::thread;
use std::time::Duration;
use truesight_core::domain::HeroId;
use truesight_core::ports::DraftEventSource;

#[test]
fn vision_reset_clears_detector_state_drains_stale_queue_and_repopulates_stationary_draft() {
    use crate::vision::{
        BoundedVisionWorker, HeroVisionCatalog, RgbFrame, ScreenFrameSource, TopBarSlotRect,
        VisionCaptureAdapter, compute_topbar_slot_rects, parse_hero_atlas,
    };
    use truesight_core::domain::Faction;

    struct StationaryFrameSource {
        frame: RgbFrame,
    }
    impl ScreenFrameSource for StationaryFrameSource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, truesight_core::ports::PortError> {
            Ok(Some(self.frame.clone()))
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

    let atlas = parse_hero_atlas().expect("embedded hero atlas must load");
    let catalog = HeroVisionCatalog::from_embedded().expect("vision catalog must load");
    let (w, h) = (1920usize, 1080usize);
    let mut rgb = vec![0u8; w * h * 3];
    let (rad_r, dire_r) = compute_topbar_slot_rects(w, h);
    let rad_heroes = [1_u16, 13, 97, 79, 5];
    let dire_heroes = [94_u16, 17, 2, 100, 30];
    for (slot, hid) in rad_heroes.iter().enumerate() {
        paint_slot(
            &mut rgb,
            w,
            rad_r[slot],
            &atlas.heroes[&HeroId(*hid)],
            atlas.hero_width,
            atlas.hero_height,
        );
    }
    for (slot, hid) in dire_heroes.iter().enumerate() {
        paint_slot(
            &mut rgb,
            w,
            dire_r[slot],
            &atlas.heroes[&HeroId(*hid)],
            atlas.hero_width,
            atlas.hero_height,
        );
    }
    let stationary = RgbFrame {
        width: w,
        height: h,
        source_height: None,
        capture_strip_rect: None,
        rgb,
    };

    let mut adapter = VisionCaptureAdapter::new(
        StationaryFrameSource {
            frame: stationary.clone(),
        },
        catalog,
    );
    adapter.set_ally_faction(Faction::Radiant);
    let first = adapter.poll_events().unwrap();
    assert_eq!(first.len(), 10);
    assert!(adapter.poll_events().unwrap().is_empty());

    adapter.reset_state();
    let after_reset = adapter.poll_events().unwrap();
    assert_eq!(
        after_reset.len(),
        10,
        "reset_state() must re-emit stationary 10-hero picks once"
    );
    assert!(
        adapter.poll_events().unwrap().is_empty(),
        "stationary frame must not trigger repeated event storms after reset"
    );

    // Worker-level reset drains queued events and wakes the loop to re-emit stationary picks
    let mut worker =
        BoundedVisionWorker::spawn_with_source(StationaryFrameSource { frame: stationary })
            .expect("worker must spawn");

    let mut initial_seen = Vec::new();
    for _ in 0..40 {
        initial_seen.extend(worker.poll_events().unwrap());
        if initial_seen.len() >= 10 {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(initial_seen.len(), 10);

    worker.reset();
    assert!(
        worker.poll_events().unwrap().is_empty(),
        "worker.reset() must clear any buffered pre-reset events"
    );

    let mut repopulated = Vec::new();
    for _ in 0..40 {
        repopulated.extend(worker.poll_events().unwrap());
        if repopulated.len() >= 10 {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        repopulated.len(),
        10,
        "worker must re-emit stationary 10-hero picks after reset()"
    );
}

#[test]
fn capture_factory_detects_platform_capabilities_and_reports_actionable_degradation() {
    use crate::vision::{
        CaptureAvailability, CaptureBackendKind, detect_capture_availability_for,
        spawn_platform_worker_for,
    };

    assert_eq!(
        detect_capture_availability_for("linux", false, true, true, true),
        CaptureAvailability::Available {
            backend: CaptureBackendKind::X11,
            detail: "X11/XWayland (xprop + import)".into(),
        }
    );

    let missing_tools = detect_capture_availability_for("linux", false, true, false, true);
    assert!(matches!(
        missing_tools,
        CaptureAvailability::Unavailable {
            backend: CaptureBackendKind::X11,
            ref reason,
        } if reason.contains("xprop") && reason.to_ascii_lowercase().contains("manual")
    ));

    let native_wayland = detect_capture_availability_for("linux", true, false, false, false);
    assert!(matches!(
        native_wayland,
        CaptureAvailability::Unavailable {
            backend: CaptureBackendKind::WaylandPortal,
            ref reason,
        } if reason.contains("Wayland") && reason.contains("#13")
    ));

    let win = detect_capture_availability_for("windows", false, false, false, false);
    assert_eq!(
        win,
        CaptureAvailability::Available {
            backend: CaptureBackendKind::WindowsNative,
            detail: "Windows Win32/GDI (xcap)".into(),
        }
    );
    assert_eq!(win.badge_label(), "CAP: WIN32");
    assert!(win.is_available());

    let other = detect_capture_availability_for("macos", false, false, false, false);
    assert!(matches!(
        other,
        CaptureAvailability::Unavailable {
            backend: CaptureBackendKind::Unsupported,
            ..
        }
    ));

    // When backend matches host OS (`windows`), worker spawns cleanly; otherwise factory
    // safely degrades to `Unavailable` (`CAP: MANUAL`) with no background thread.
    let (worker, avail) = spawn_platform_worker_for(&win);
    if cfg!(target_os = "windows") {
        assert!(worker.is_some());
        assert_eq!(avail, win);
        assert_eq!(avail.badge_label(), "CAP: WIN32");
        assert!(avail.is_available());
    } else {
        assert!(worker.is_none());
        assert_eq!(avail.badge_label(), "CAP: MANUAL");
        assert!(!avail.is_available());
    }

    let unimplemented_avail = CaptureAvailability::Available {
        backend: CaptureBackendKind::WaylandPortal,
        detail: "Wayland stub".into(),
    };
    let (w2, a2) = spawn_platform_worker_for(&unimplemented_avail);
    assert!(w2.is_none());
    assert!(!a2.is_available());
    assert_eq!(a2.badge_label(), "CAP: MANUAL");
}

#[test]
fn vision_worker_tracks_runtime_health_errors_recovery_and_bounded_stalled_drop() {
    use crate::vision::{
        BoundedVisionWorker, CaptureRuntimeHealth, RgbFrame, ScreenFrameSource, VisionCaptureMode,
    };
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::{Duration, Instant};
    use truesight_core::ports::PortError;

    enum Step {
        Wait,
        Err(&'static str),
        BlankFrame,
    }

    struct ScriptedSource(Arc<Mutex<std::collections::VecDeque<Step>>>);
    impl ScreenFrameSource for ScriptedSource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, PortError> {
            let next = self
                .0
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(Step::BlankFrame);
            match next {
                Step::Wait => Ok(None),
                Step::Err(msg) => Err(PortError(msg.into())),
                Step::BlankFrame => Ok(Some(RgbFrame::new(1280, 60, vec![0; 1280 * 60 * 3]))),
            }
        }
    }

    let script = Arc::new(Mutex::new(std::collections::VecDeque::from([Step::Wait])));
    let mut worker = BoundedVisionWorker::spawn_with_source(ScriptedSource(Arc::clone(&script)))
        .expect("spawn worker");

    std::thread::sleep(Duration::from_millis(80));
    assert_eq!(
        worker.runtime_health(),
        CaptureRuntimeHealth::WaitingForGame
    );

    script
        .lock()
        .unwrap()
        .push_back(Step::Err("PrintWindow failed"));
    worker.reset();
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if matches!(
            worker.runtime_health(),
            CaptureRuntimeHealth::CaptureError(_)
        ) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(matches!(
        worker.runtime_health(),
        CaptureRuntimeHealth::CaptureError(ref msg) if msg.contains("PrintWindow failed")
    ));

    // A blank valid frame with zero Hero picks marks Capturing (stationary/empty frame != capture error)
    script.lock().unwrap().push_back(Step::BlankFrame);
    worker.reset();
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if worker.runtime_health() == CaptureRuntimeHealth::Capturing {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(worker.runtime_health(), CaptureRuntimeHealth::Capturing);

    // Suppression transitions cleanly and drop completes promptly.
    worker.set_capture_mode(VisionCaptureMode::Suppressed);
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if worker.runtime_health() == CaptureRuntimeHealth::Suppressed {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(worker.runtime_health(), CaptureRuntimeHealth::Suppressed);
    drop(worker);

    // Stalled capture call on drop must not block shutdown indefinitely.
    let (tx_started, rx_started) = mpsc::channel();
    struct StalledSource(Option<mpsc::Sender<()>>);
    impl ScreenFrameSource for StalledSource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, PortError> {
            if let Some(tx) = self.0.take() {
                let _ = tx.send(());
            }
            std::thread::sleep(Duration::from_secs(2));
            Ok(None)
        }
    }
    let stalled_worker =
        BoundedVisionWorker::spawn_with_source(StalledSource(Some(tx_started))).unwrap();
    rx_started
        .recv_timeout(Duration::from_secs(1))
        .expect("capture entered");
    let drop_start = Instant::now();
    drop(stalled_worker);
    assert!(
        drop_start.elapsed() < Duration::from_millis(800),
        "BoundedVisionWorker::drop blocked too long on stalled capture: {:?}",
        drop_start.elapsed()
    );
}

#[test]
fn vision_capture_error_clears_pending_confirmations_while_preserving_confirmed_picks() {
    use crate::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, TopBarSlotRect, VisionCaptureAdapter,
        VisionCaptureMode, compute_ingame_topbar_slot_rects, parse_hero_atlas,
    };
    use std::collections::VecDeque;
    use truesight_core::domain::{Faction, HeroId, Role, Side};
    use truesight_core::ports::{DraftEvent, DraftEventSource, PortError};

    struct ScriptedSource(VecDeque<Result<Option<RgbFrame>, PortError>>);
    impl ScreenFrameSource for ScriptedSource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, PortError> {
            self.0
                .pop_front()
                .expect("scripted frame queue must cover all test polls")
        }
    }

    let atlas = parse_hero_atlas().expect("base atlas must load");
    let catalog = HeroVisionCatalog::from_embedded().expect("vision catalog must load");
    let (w, h) = (1920_usize, 1080_usize);
    let (rad_ig, dire_ig) = compute_ingame_topbar_slot_rects(w, h);

    let paint_ingame = |buf: &mut [u8], rect: TopBarSlotRect, hid: u16, marginal: bool| {
        let hero_rgb = &atlas.heroes[&HeroId(hid)];
        let (sx0, sw0, sy0, sh0) = if marginal {
            (
                4_usize,
                atlas.hero_width - 8,
                2_usize,
                atlas.hero_height - 4,
            )
        } else {
            (0_usize, atlas.hero_width, 0_usize, atlas.hero_height)
        };
        for dy in 0..rect.height {
            let sy = sy0 + (dy * sh0) / rect.height;
            for dx in 0..rect.width {
                let sx = sx0 + (dx * sw0) / rect.width;
                let si = (sy * atlas.hero_width + sx) * 3;
                let di = ((rect.y + dy) * w + (rect.x + dx)) * 3;
                for c in 0..3 {
                    buf[di + c] = if marginal {
                        (f32::from(hero_rgb[si + c]) * 0.80 + 38.0).clamp(0.0, 255.0) as u8
                    } else {
                        hero_rgb[si + c]
                    };
                }
            }
        }
    };

    let mut strong_buf = vec![16_u8; w * h * 3];
    paint_ingame(&mut strong_buf, rad_ig[0], 1, false); // Anti-Mage (strong exact match)
    paint_ingame(&mut strong_buf, dire_ig[0], 7, false); // Earthshaker (strong exact match)
    let strong_frame = RgbFrame::new(w, h, strong_buf.clone());

    let mut weak_plus_strong_buf = strong_buf;
    paint_ingame(&mut weak_plus_strong_buf, rad_ig[1], 2, true); // Axe (marginal diff > 18.0)
    let weak_plus_strong_frame = RgbFrame::new(w, h, weak_plus_strong_buf);

    let mut adapter = VisionCaptureAdapter::new(
        ScriptedSource(VecDeque::from([
            Ok(Some(strong_frame)),
            Ok(Some(weak_plus_strong_frame.clone())),
            Err(PortError("transient capture failure".into())),
            Ok(Some(weak_plus_strong_frame.clone())),
            Ok(Some(weak_plus_strong_frame)),
        ])),
        catalog,
    );
    adapter.set_ally_faction(Faction::Radiant);
    adapter.set_capture_mode(VisionCaptureMode::Any);

    // Poll 0: strong confirmed picks emit immediately.
    let ev0 = adapter.poll_events().expect("poll 0 must succeed");
    assert_eq!(
        ev0.len(),
        2,
        "Confirmed strong picks must emit on poll 0: {ev0:?}"
    );
    assert!(ev0.contains(&DraftEvent::PickDetected {
        side: Side::Allies,
        slot: 0,
        hero_id: HeroId(1),
        role: Some(Role::Carry),
    }));
    assert!(ev0.contains(&DraftEvent::PickDetected {
        side: Side::Enemies,
        slot: 0,
        hero_id: HeroId(7),
        role: Some(Role::Carry),
    }));

    // Poll 1: weak match on slot 1 waits in pending (count = 1).
    let ev1 = adapter.poll_events().expect("poll 1 must succeed");
    assert!(
        ev1.is_empty(),
        "First marginal frame must not emit slot 1 immediately: {ev1:?}"
    );

    // Poll 2: transient capture error must surface Err and break the confirmation streak.
    assert!(
        adapter.poll_events().is_err(),
        "Scripted capture failure must return Err"
    );

    // Poll 3: weak match after Err must restart streak (count = 1), preserving slot 0 without re-emit.
    let ev3 = adapter.poll_events().expect("poll 3 must succeed");
    assert!(
        ev3.is_empty(),
        "Post-error weak match must not confirm without 2 consecutive frames, nor re-emit confirmed picks: {ev3:?}"
    );

    // Poll 4: second consecutive weak match confirms only Allies slot 1 (Axe).
    let ev4 = adapter.poll_events().expect("poll 4 must succeed");
    assert_eq!(
        ev4,
        vec![DraftEvent::PickDetected {
            side: Side::Allies,
            slot: 1,
            hero_id: HeroId(2),
            role: Some(Role::Mid),
        }],
        "Only the newly confirmed slot 1 pick should emit after two consecutive post-error frames"
    );
}

#[test]
fn bounded_vision_worker_propagates_and_clears_capture_strip_rect() {
    use crate::vision::{BoundedVisionWorker, RgbFrame, ScreenFrameSource, VisionCaptureMode};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::{Duration, Instant};

    struct ToggleSource {
        emit_frame: Arc<AtomicBool>,
    }

    impl ScreenFrameSource for ToggleSource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, truesight_core::ports::PortError> {
            if self.emit_frame.load(Ordering::Acquire) {
                Ok(Some(
                    RgbFrame::with_source_height(1600, 72, 900, vec![0; 1600 * 72 * 3])
                        .with_capture_strip_rect((200.0, 180.0, 1600.0, 72.0)),
                ))
            } else {
                Ok(None)
            }
        }
    }

    let emit_frame = Arc::new(AtomicBool::new(true));
    let worker = BoundedVisionWorker::spawn_with_source(ToggleSource {
        emit_frame: Arc::clone(&emit_frame),
    })
    .expect("worker must spawn");

    let deadline = Instant::now() + Duration::from_secs(3);
    while worker.capture_strip_rect().is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        worker.capture_strip_rect(),
        Some((200.0, 180.0, 1600.0, 72.0))
    );

    worker.set_capture_mode(VisionCaptureMode::Suppressed);
    let deadline = Instant::now() + Duration::from_secs(3);
    while worker.capture_strip_rect().is_some() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        worker.capture_strip_rect(),
        None,
        "Suppressed mode must clear capture_strip_rect"
    );

    emit_frame.store(false, Ordering::Release);
    worker.set_capture_mode(VisionCaptureMode::Any);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(worker.capture_strip_rect(), None);
}
