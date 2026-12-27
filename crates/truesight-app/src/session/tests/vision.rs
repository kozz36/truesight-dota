//! How recognised portraits enter the draft without undoing manual edits.

use crate::AppSession;

#[test]
fn draft_reset_and_new_match_transition_reset_vision_worker_without_mid_draft_wipes() {
    use std::time::Duration;
    use truesight_adapters::vision::{
        BoundedVisionWorker, RgbFrame, ScreenFrameSource, TopBarSlotRect,
        compute_topbar_slot_rects, parse_hero_atlas,
    };
    use truesight_core::domain::{HeroId, Side};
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
    let mut worker = BoundedVisionWorker::spawn_with_source(StationarySource(RgbFrame {
        width: w,
        height: h,
        source_height: None,
        capture_strip_rect: None,
        rgb,
    }))
    .unwrap();

    let mut session = AppSession::new().unwrap();
    for _ in 0..40 {
        session.poll_live_sources(None, Some(&mut worker));
        if session.draft.allies.iter().flatten().count() == 5
            && session.draft.enemies.iter().flatten().count() == 5
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(session.draft.allies.iter().flatten().count(), 5);
    assert_eq!(session.draft.enemies.iter().flatten().count(), 5);

    // Mid-draft and in-game GSI heartbeats must NOT wipe active draft picks or manual locks
    let locked_id = HeroId(67);
    session.set_slot_manual(Side::Allies, 0, locked_id);
    for state in [
        "DOTA_GAMERULES_STATE_HERO_SELECTION",
        "DOTA_GAMERULES_STATE_HERO_SELECTION",
        "DOTA_GAMERULES_STATE_STRATEGY_TIME",
        "DOTA_GAMERULES_STATE_PRE_GAME",
        "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS",
    ] {
        session.apply_event(DraftEvent::GameRulesStateChanged {
            state_name: state.into(),
            game_time_secs: 10,
        });
    }
    assert_eq!(session.draft.allies[0].map(|p| p.hero_id), Some(locked_id));
    assert!(session.ally_locked_slots[0]);

    // Manual RESET followed by stationary portraits repopulates all 10 slots via vision worker
    session.reset_draft();
    assert_eq!(session.draft.allies.iter().flatten().count(), 0);
    for _ in 0..40 {
        session.poll_live_sources(None, Some(&mut worker));
        if session.draft.allies.iter().flatten().count() == 5
            && session.draft.enemies.iter().flatten().count() == 5
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(session.draft.allies.iter().flatten().count(), 5);
    assert_eq!(session.draft.enemies.iter().flatten().count(), 5);

    // Transition from previous match IN_PROGRESS -> new match HERO_SELECTION resets prior-match picks
    session.set_slot_manual(Side::Allies, 0, locked_id);
    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
        game_time_secs: 1200,
    });
    session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_HERO_SELECTION".into(),
        game_time_secs: -60,
    });
    assert_eq!(session.draft.allies.iter().flatten().count(), 0);
    assert!(!session.ally_locked_slots[0]);
}

#[test]
fn vision_replaces_hero_in_same_portrait_slot() {
    use truesight_adapters::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, VisionCaptureAdapter,
        compute_topbar_slot_rects, parse_hero_atlas,
    };
    use truesight_core::domain::HeroId;
    use truesight_core::ports::{DraftEventSource, PortError};

    struct Frames(std::collections::VecDeque<RgbFrame>);
    impl ScreenFrameSource for Frames {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, PortError> {
            Ok(self.0.pop_front())
        }
    }
    let atlas = parse_hero_atlas().unwrap();
    let frame = |hero| {
        let (w, h) = (1920, 1080);
        let mut rgb = vec![0; w * h * 3];
        let (rects, _) = compute_topbar_slot_rects(w, h);
        for (slot, id) in [(0, hero), (1, 2)] {
            let rect = rects[slot];
            let portrait = &atlas.heroes[&HeroId(id)];
            for y in 0..rect.height {
                for x in 0..rect.width {
                    let src = ((y * atlas.hero_height / rect.height) * atlas.hero_width
                        + x * atlas.hero_width / rect.width)
                        * 3;
                    let dst = ((rect.y + y) * w + rect.x + x) * 3;
                    rgb[dst..dst + 3].copy_from_slice(&portrait[src..src + 3]);
                }
            }
        }
        RgbFrame::new(w, h, rgb)
    };
    let luna = frame(48);
    let nyx = frame(88);
    let blank = RgbFrame::new(1920, 1080, vec![0; 1920 * 1080 * 3]);
    let mut adapter = VisionCaptureAdapter::new(
        Frames([luna.clone(), luna, blank, nyx.clone(), nyx.clone(), nyx].into()),
        HeroVisionCatalog::from_embedded().unwrap(),
    );
    let mut session = AppSession::new().unwrap();
    for _ in 0..4 {
        session.apply_vision_events(adapter.poll_events().unwrap());
        assert!(
            session
                .draft
                .allies
                .iter()
                .flatten()
                .any(|p| p.hero_id == HeroId(48))
        );
        assert_eq!(session.draft.allies.iter().flatten().count(), 2);
    }
    session.apply_vision_events(adapter.poll_events().unwrap());
    let ids = || {
        session
            .draft
            .allies
            .iter()
            .flatten()
            .map(|p| p.hero_id)
            .collect::<Vec<_>>()
    };
    assert!(
        !ids().contains(&HeroId(48)),
        "Confirmed replacement must retire stale Luna"
    );
    assert!(ids().contains(&HeroId(88)));
    assert!(ids().contains(&HeroId(2)));
    assert_eq!(ids().len(), 2);
    let before = session.draft;
    session.apply_vision_events(adapter.poll_events().unwrap());
    assert_eq!(session.draft.allies, before.allies);
    session.reset_draft();
    adapter.reset_state();
    assert_eq!(session.draft.allies.iter().flatten().count(), 0);
}

#[test]
fn vision_cached_observations_do_not_undo_manual_replacement() {
    use truesight_core::domain::{HeroId, Side};
    let mut session = AppSession::new().unwrap();
    session.apply_vision_events(vec![visual_pick(Side::Allies, 0, 48)]);
    let slot = session
        .draft
        .allies
        .iter()
        .position(|p| p.is_some())
        .unwrap();
    session.set_slot_manual(Side::Allies, slot, HeroId(88));
    session.apply_vision_events(vec![]);
    assert!(
        !session
            .draft
            .allies
            .iter()
            .flatten()
            .any(|p| p.hero_id == HeroId(48)),
        "Empty batch resurrected manually replaced Luna"
    );
    session.apply_vision_events(vec![visual_pick(Side::Enemies, 0, 2)]);
    assert!(
        !session
            .draft
            .allies
            .iter()
            .flatten()
            .any(|p| p.hero_id == HeroId(48)),
        "Unrelated batch resurrected manually replaced Luna"
    );
    assert_eq!(session.draft.allies[slot].unwrap().hero_id, HeroId(88));
}

#[test]
fn vision_cached_observations_do_not_undo_gsi_side_correction() {
    use truesight_core::domain::{HeroId, Side};
    let mut session = AppSession::new().unwrap();
    session.apply_vision_events(vec![visual_pick(Side::Allies, 0, 48)]);
    session.apply_event(visual_pick(Side::Enemies, 0, 48));
    session.apply_vision_events(vec![]);
    assert!(
        session
            .draft
            .enemies
            .iter()
            .flatten()
            .any(|p| p.hero_id == HeroId(48)),
        "Empty batch undid GSI side correction"
    );
    session.apply_vision_events(vec![visual_pick(Side::Allies, 1, 2)]);
    assert!(
        session
            .draft
            .enemies
            .iter()
            .flatten()
            .any(|p| p.hero_id == HeroId(48)),
        "Unrelated batch undid GSI side correction"
    );
    assert!(
        !session
            .draft
            .allies
            .iter()
            .flatten()
            .any(|p| p.hero_id == HeroId(48))
    );
}

#[test]
fn vision_idle_poll_preserves_manually_selected_role_after_gsi_identity() {
    use truesight_core::domain::Role;
    use truesight_core::ports::DraftEvent;
    let mut session = AppSession::new().unwrap();
    session.apply_event(DraftEvent::LocalPlayerHeroDetected {
        hero_slug: "npc_dota_hero_night_stalker".into(),
    });
    assert_eq!(session.draft.target_role, Role::Offlane);
    session.draft.target_role = Role::Mid;
    session.apply_vision_events(vec![]);
    assert_eq!(session.draft.target_role, Role::Mid);
}

// Each capture is gated so faction changes occur at a known worker batch boundary.
struct VisionGatedSource {
    entered: std::sync::mpsc::Sender<()>,
    frames: std::sync::mpsc::Receiver<truesight_adapters::vision::RgbFrame>,
}

impl truesight_adapters::vision::ScreenFrameSource for VisionGatedSource {
    fn capture_frame(
        &mut self,
    ) -> Result<Option<truesight_adapters::vision::RgbFrame>, truesight_core::ports::PortError>
    {
        let _ = self.entered.send(());
        Ok(self
            .frames
            .recv_timeout(std::time::Duration::from_secs(5))
            .ok())
    }
}

fn vision_faction_frame(hero: u16) -> truesight_adapters::vision::RgbFrame {
    vision_remap_frame(Some(hero), None)
}

fn vision_remap_frame(
    first: Option<u16>,
    second: Option<u16>,
) -> truesight_adapters::vision::RgbFrame {
    use truesight_adapters::vision::{RgbFrame, compute_topbar_slot_rects, parse_hero_atlas};
    use truesight_core::domain::HeroId;
    let atlas = parse_hero_atlas().unwrap();
    let (w, h) = (1920, 1080);
    let mut rgb = vec![0; w * h * 3];
    let (rad, dire) = compute_topbar_slot_rects(w, h);
    for (rect, id) in [(rad[0], first), (rad[1], second), (dire[0], Some(2))] {
        let Some(id) = id else { continue };
        let portrait = &atlas.heroes[&HeroId(id)];
        for y in 0..rect.height {
            for x in 0..rect.width {
                let src = ((y * atlas.hero_height / rect.height) * atlas.hero_width
                    + x * atlas.hero_width / rect.width)
                    * 3;
                let dst = ((rect.y + y) * w + rect.x + x) * 3;
                rgb[dst..dst + 3].copy_from_slice(&portrait[src..src + 3]);
            }
        }
    }
    RgbFrame::new(w, h, rgb)
}

fn vision_unreadable_remap_scenario(
    prepare: impl FnOnce(&mut AppSession),
    check: impl FnOnce(
        &mut AppSession,
        &mut truesight_adapters::vision::BoundedVisionWorker,
        &dyn Fn(Option<u16>, Option<u16>),
    ),
) {
    use std::{sync::mpsc, time::Duration};
    use truesight_adapters::vision::BoundedVisionWorker;
    use truesight_core::domain::Faction;
    let (entered_tx, entered_rx) = mpsc::channel();
    let (frame_tx, frame_rx) = mpsc::channel();
    let mut worker = BoundedVisionWorker::spawn_with_capacity(
        VisionGatedSource {
            entered: entered_tx,
            frames: frame_rx,
        },
        2,
    )
    .unwrap();
    let mut session = AppSession::new().unwrap();
    let next_capture = || entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let frame = |first, second| {
        frame_tx.send(vision_remap_frame(first, second)).unwrap();
        next_capture();
    };
    next_capture();
    frame(Some(48), None);
    session.poll_live_sources(None, Some(&mut worker));
    frame(Some(48), Some(60));
    session.poll_live_sources(None, Some(&mut worker));
    assert_eq!(worker.queue_stats().enqueued, 3);
    prepare(&mut session);
    session.set_ally_faction(Faction::Dire);
    // Propagate the flip before releasing the old in-flight capture.
    session.poll_live_sources(None, Some(&mut worker));
    frame(None, Some(60));
    check(&mut session, &mut worker, &frame);
    drop(frame_tx);
}

#[test]
fn vision_faction_remap_does_not_resurrect_unreadable_manual_replacement() {
    use truesight_core::domain::{HeroId, Side};
    let replace_luna = |session: &mut AppSession| {
        let slot = session
            .draft
            .allies
            .iter()
            .position(|p| p.is_some_and(|p| p.hero_id == HeroId(48)))
            .unwrap();
        session.set_slot_manual(Side::Allies, slot, HeroId(88));
    };
    vision_unreadable_remap_scenario(replace_luna, |session, worker, frame| {
        let before = session.draft.enemies;
        assert!(before.iter().flatten().any(|p| p.hero_id == HeroId(88)));
        frame(None, Some(60));
        session.poll_live_sources(None, Some(worker));
        assert!(
            !session
                .draft
                .enemies
                .iter()
                .flatten()
                .any(|p| p.hero_id == HeroId(48)),
            "Unreadable portrait resurrected manually replaced Luna"
        );
        assert_eq!(session.draft.enemies, before);
    });
}

#[test]
fn vision_faction_remap_skips_unreadable_slot_without_overflow_or_latch_loss() {
    use truesight_core::{domain::Side, ports::DraftEventSource};
    vision_unreadable_remap_scenario(
        |_| {},
        |_, worker, frame| {
            frame(None, Some(60));
            assert_eq!(
                worker.queue_stats().dropped,
                0,
                "Unreadable portrait overflowed the queue"
            );
            let second = truesight_core::ports::DraftEvent::PickDetected {
                side: Side::Enemies,
                slot: 1,
                hero_id: truesight_core::domain::HeroId(60),
                role: Some(truesight_core::domain::Role::ALL[1]),
            };
            assert_eq!(
                worker.poll_events().unwrap(),
                vec![visual_pick_with_role(Side::Allies, 2), second]
            );
            frame(Some(88), Some(60));
            assert!(
                worker.poll_events().unwrap().is_empty(),
                "One contradictory frame bypassed confirmation"
            );
            frame(Some(88), Some(60));
            assert_eq!(
                worker.poll_events().unwrap(),
                vec![visual_pick_with_role(Side::Enemies, 88)]
            );
        },
    );
}

#[test]
fn vision_worker_faction_flip_preserves_confirmed_portraits() {
    use std::sync::mpsc;
    use std::time::Duration;
    use truesight_adapters::vision::BoundedVisionWorker;
    use truesight_core::domain::{Faction, Side};
    use truesight_core::ports::DraftEventSource;
    let (entered_tx, entered_rx) = mpsc::channel();
    let (frame_tx, frame_rx) = mpsc::channel();
    let mut worker = BoundedVisionWorker::spawn_with_source(VisionGatedSource {
        entered: entered_tx,
        frames: frame_rx,
    })
    .unwrap();
    let next_capture = || entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    next_capture();
    frame_tx.send(vision_faction_frame(48)).unwrap();
    next_capture();
    assert_eq!(worker.poll_events().unwrap().len(), 2);

    // A contradictory old-epoch capture must not count toward confirmation.
    worker.set_ally_faction(Faction::Dire);
    frame_tx.send(vision_faction_frame(88)).unwrap();
    next_capture();
    assert!(worker.poll_events().unwrap().is_empty());
    frame_tx.send(vision_faction_frame(88)).unwrap();
    next_capture();
    let events = worker.poll_events().unwrap();
    assert_eq!(
        events,
        vec![visual_pick_with_role(Side::Allies, 2)],
        "Contradictory evidence must neither replay Luna nor replace her with Nyx"
    );

    frame_tx.send(vision_faction_frame(88)).unwrap();
    next_capture();
    assert_eq!(
        worker.poll_events().unwrap(),
        vec![visual_pick_with_role(Side::Enemies, 88)]
    );
    drop(frame_tx);
}

fn visual_pick_with_role(
    side: truesight_core::domain::Side,
    id: u16,
) -> truesight_core::ports::DraftEvent {
    truesight_core::ports::DraftEvent::PickDetected {
        side,
        slot: 0,
        hero_id: truesight_core::domain::HeroId(id),
        role: Some(truesight_core::domain::Role::ALL[0]),
    }
}

#[test]
fn vision_worker_faction_flip_invalidates_queued_relative_picks() {
    use std::sync::mpsc;
    use std::time::Duration;
    use truesight_adapters::vision::BoundedVisionWorker;
    use truesight_core::domain::{Faction, HeroId};
    let (entered_tx, entered_rx) = mpsc::channel();
    let (frame_tx, frame_rx) = mpsc::channel();
    let mut worker = BoundedVisionWorker::spawn_with_source(VisionGatedSource {
        entered: entered_tx,
        frames: frame_rx,
    })
    .unwrap();
    let mut session = AppSession::new().unwrap();
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    frame_tx.send(vision_faction_frame(48)).unwrap();
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    session.poll_live_sources(None, Some(&mut worker));
    assert!(
        session
            .draft
            .allies
            .iter()
            .flatten()
            .any(|p| p.hero_id == HeroId(48))
    );
    // Two confirmed Nyx frames, still mapped against Radiant, remain queued.
    frame_tx.send(vision_faction_frame(88)).unwrap();
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    frame_tx.send(vision_faction_frame(88)).unwrap();
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_eq!(worker.queue_stats().enqueued, 3);
    session.set_ally_faction(Faction::Dire);
    session.poll_live_sources(None, Some(&mut worker));
    assert!(
        session
            .draft
            .allies
            .iter()
            .flatten()
            .any(|p| p.hero_id == HeroId(2)),
        "Queued pre-flip Nyx retired unrelated Axe"
    );
    assert!(
        session
            .draft
            .enemies
            .iter()
            .flatten()
            .any(|p| p.hero_id == HeroId(48))
    );
    // Finish the old in-flight capture; the next epoch re-emits stationary portraits.
    frame_tx.send(vision_faction_frame(88)).unwrap();
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    frame_tx.send(vision_faction_frame(88)).unwrap();
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    session.poll_live_sources(None, Some(&mut worker));
    assert!(
        session
            .draft
            .allies
            .iter()
            .flatten()
            .any(|p| p.hero_id == HeroId(2))
    );
    assert!(
        session
            .draft
            .enemies
            .iter()
            .flatten()
            .any(|p| p.hero_id == HeroId(88))
    );
    assert!(
        !session
            .draft
            .enemies
            .iter()
            .flatten()
            .any(|p| p.hero_id == HeroId(48))
    );
    drop(frame_tx);
}

#[test]
fn vision_worker_faction_flip_rejects_in_flight_old_epoch() {
    use std::sync::mpsc;
    use std::time::Duration;
    use truesight_adapters::vision::BoundedVisionWorker;
    use truesight_core::domain::{Faction, HeroId, Side};
    use truesight_core::ports::DraftEventSource;
    let (entered_tx, entered_rx) = mpsc::channel();
    let (frame_tx, frame_rx) = mpsc::channel();
    let mut worker = BoundedVisionWorker::spawn_with_source(VisionGatedSource {
        entered: entered_tx,
        frames: frame_rx,
    })
    .unwrap();
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    worker.set_ally_faction(Faction::Dire);
    // Use a different hero in the invalidated first capture: it must never
    // become an accepted identity that the first current-epoch frame must replace.
    frame_tx.send(vision_faction_frame(88)).unwrap();
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(
        worker.poll_events().unwrap().is_empty(),
        "Old in-flight faction results accepted after flip"
    );
    frame_tx.send(vision_faction_frame(48)).unwrap();
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let events = worker.poll_events().unwrap();
    assert!(events.iter().any(|ev| matches!(
        ev,
        truesight_core::ports::DraftEvent::PickDetected {
            side: Side::Enemies,
            hero_id: HeroId(48),
            ..
        }
    )));
    assert!(events.iter().any(|ev| matches!(
        ev,
        truesight_core::ports::DraftEvent::PickDetected {
            side: Side::Allies,
            hero_id: HeroId(2),
            ..
        }
    )));
    assert_eq!(events.len(), 2);
    drop(frame_tx);
}

fn visual_pick(
    side: truesight_core::domain::Side,
    slot: usize,
    id: u16,
) -> truesight_core::ports::DraftEvent {
    truesight_core::ports::DraftEvent::PickDetected {
        side,
        slot,
        hero_id: truesight_core::domain::HeroId(id),
        role: None,
    }
}

#[test]
fn vision_reconciles_full_drafts_movements_faction_and_reset() {
    use truesight_core::domain::{Faction, HeroId, Side};
    let mut session = AppSession::new().unwrap();
    let heroes = [48, 2, 5, 13, 27];
    session.apply_vision_events(
        heroes
            .into_iter()
            .enumerate()
            .map(|(s, id)| visual_pick(Side::Allies, s, id))
            .collect(),
    );
    // Full-team simultaneous reordering must not temporarily delete moved heroes.
    session.apply_vision_events(
        [2, 48, 5, 13, 27]
            .into_iter()
            .enumerate()
            .map(|(s, id)| visual_pick(Side::Allies, s, id))
            .collect(),
    );
    assert_eq!(session.draft.allies.iter().flatten().count(), 5);
    for id in heroes {
        assert!(
            session
                .draft
                .allies
                .iter()
                .flatten()
                .any(|p| p.hero_id == HeroId(id))
        );
    }
    session.set_ally_faction(Faction::Dire);
    session.apply_vision_events(vec![visual_pick(Side::Enemies, 1, 88)]);
    assert_eq!(session.draft.enemies.iter().flatten().count(), 5);
    assert!(
        !session
            .draft
            .enemies
            .iter()
            .flatten()
            .any(|p| p.hero_id == HeroId(48))
    );
    assert!(
        session
            .draft
            .enemies
            .iter()
            .flatten()
            .any(|p| p.hero_id == HeroId(88))
    );
    let before = session.draft;
    session.apply_vision_events(vec![visual_pick(Side::Enemies, 5, 1)]);
    session.apply_vision_events(vec![]);
    assert_eq!(session.draft.enemies, before.enemies);
    session.reset_draft();
    session.apply_vision_events(vec![visual_pick(Side::Enemies, 1, 48)]);
    assert_eq!(session.draft.enemies.iter().flatten().count(), 1);
    assert_eq!(
        session
            .draft
            .enemies
            .iter()
            .flatten()
            .next()
            .unwrap()
            .hero_id,
        HeroId(48)
    );
}

#[test]
fn vision_replacement_protects_manual_edits_dismissals_and_gsi_authority() {
    use truesight_core::domain::{HeroId, Side};
    use truesight_core::ports::DraftEvent;
    let mut session = AppSession::new().unwrap();
    session.apply_vision_events(vec![visual_pick(Side::Allies, 0, 48)]);
    session.set_slot_manual(Side::Allies, 4, HeroId(48));
    session.apply_vision_events(vec![visual_pick(Side::Allies, 0, 88)]);
    assert_eq!(session.draft.allies[4].unwrap().hero_id, HeroId(48));
    session.clear_slot_manual(Side::Allies, 4);
    session.apply_vision_events(vec![visual_pick(Side::Allies, 0, 48)]);
    assert!(
        !session
            .draft
            .allies
            .iter()
            .flatten()
            .any(|p| p.hero_id == HeroId(48))
    );
    session.reset_draft();
    session.apply_vision_events(vec![visual_pick(Side::Allies, 0, 48)]);
    session.apply_event(DraftEvent::LocalPlayerHeroDetected {
        hero_slug: "npc_dota_hero_luna".into(),
    });
    session.apply_vision_events(vec![visual_pick(Side::Allies, 0, 88)]);
    assert_eq!(session.local_player_hero, Some(HeroId(48)));
    assert!(
        session
            .draft
            .allies
            .iter()
            .flatten()
            .any(|p| p.hero_id == HeroId(48))
    );
    session.reset_draft();
    // A shared GSI PickDetected is not a visual slot overwrite and relinquishes
    // visual ownership even if it confirms an already present automatic hero.
    session.apply_vision_events(vec![visual_pick(Side::Allies, 0, 48)]);
    session.apply_event(visual_pick(Side::Allies, 0, 48));
    session.apply_event(visual_pick(Side::Allies, 0, 2));
    session.apply_vision_events(vec![visual_pick(Side::Allies, 0, 88)]);
    for id in [48, 2, 88] {
        assert!(
            session
                .draft
                .allies
                .iter()
                .flatten()
                .any(|p| p.hero_id == HeroId(id))
        );
    }
}
