//! In-game top bar under real HUD conditions: badges, partial portraits, clock and menus.

use super::hud::{HudBadgeKind, HudPartialMask, HudSlotSpec, paint_real_ingame_hud_slot};
use truesight_core::domain::{HeroId, Role};
use truesight_core::ports::DraftEventSource;

#[test]
fn vision_ingame_shifted_upper_only_matches_abstain_instead_of_locking_wrong_hero() {
    use crate::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, VisionCaptureAdapter, VisionCaptureMode,
        compute_ingame_topbar_slot_rects, parse_hero_atlas,
    };
    use std::collections::VecDeque;
    use truesight_core::domain::{Faction, Side};
    use truesight_core::ports::{DraftEvent, DraftEventSource, PortError};

    struct QueueFrames(VecDeque<RgbFrame>);
    impl ScreenFrameSource for QueueFrames {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, PortError> {
            Ok(self.0.pop_front())
        }
    }

    let atlas = parse_hero_atlas().expect("base atlas must load");
    let catalog = HeroVisionCatalog::from_embedded().expect("vision catalog must load");
    let (w, h, source_h) = (1920_usize, 115_usize, 1080_usize);
    let (rad_rects, dire_rects) = compute_ingame_topbar_slot_rects(w, source_h);

    // Exact 6 1080p bronze corner-badge offset cases reproduced from PR #88 review:
    let cases: [(&str, u16, bool, isize, isize, u16); 6] = [
        ("Nature's Prophet Dire (0,+2)", 53, true, 0, 2, 21),
        ("Nature's Prophet Rad (0,+2)", 53, false, 0, 2, 21),
        ("Oracle Rad (-2,+2)", 111, false, -2, 2, 77),
        ("Nyx Assassin Dire (+3,0)", 88, true, 3, 0, 137),
        ("Nyx Assassin Dire (+2,-2)", 88, true, 2, -2, 137),
        ("Legion Commander Dire (+2,-2)", 104, true, 2, -2, 62),
    ];

    for (label, target_hid, is_dire, dx, dy, known_wrong) in cases {
        let mut buf = vec![16_u8; w * h * 3];
        // Aligned control picks satisfy quorum (Radiant slot 2 Invoker, Dire slot 2 Sand King).
        paint_real_ingame_hud_slot(
            &atlas,
            &mut buf,
            w,
            h,
            source_h,
            HudSlotSpec {
                base_x0: rad_rects[2].x,
                dx_off: 0,
                dy_off: 0,
                hid: 74,
                is_dire: false,
                strip_rgb: Some([191, 0, 191]),
                badge: HudBadgeKind::None,
                partial: HudPartialMask::Full,
            },
        );
        paint_real_ingame_hud_slot(
            &atlas,
            &mut buf,
            w,
            h,
            source_h,
            HudSlotSpec {
                base_x0: dire_rects[2].x,
                dx_off: 0,
                dy_off: 0,
                hid: 16,
                is_dire: true,
                strip_rgb: Some([101, 217, 247]),
                badge: HudBadgeKind::None,
                partial: HudPartialMask::Full,
            },
        );
        let target_x = if is_dire {
            dire_rects[0].x
        } else {
            rad_rects[0].x
        };
        paint_real_ingame_hud_slot(
            &atlas,
            &mut buf,
            w,
            h,
            source_h,
            HudSlotSpec {
                base_x0: target_x,
                dx_off: dx,
                dy_off: dy,
                hid: target_hid,
                is_dire,
                strip_rgb: Some(if is_dire {
                    [254, 134, 194]
                } else {
                    [46, 115, 230]
                }),
                badge: HudBadgeKind::Bronze,
                partial: HudPartialMask::Full,
            },
        );

        let mut adapter = VisionCaptureAdapter::new(
            QueueFrames(VecDeque::from([
                RgbFrame::with_source_height(w, h, source_h, buf.clone()),
                RgbFrame::with_source_height(w, h, source_h, buf.clone()),
                RgbFrame::with_source_height(w, h, source_h, buf),
            ])),
            catalog.clone(),
        );
        adapter.set_ally_faction(Faction::Radiant);
        adapter.set_capture_mode(VisionCaptureMode::Any);

        let target_side = if is_dire { Side::Enemies } else { Side::Allies };
        let mut saw_rad_ctrl = false;
        let mut saw_dire_ctrl = false;
        for frame_idx in 0..3 {
            let events = adapter.poll_events().expect("poll must succeed");
            for ev in events {
                if let DraftEvent::PickDetected {
                    side,
                    slot,
                    hero_id,
                    ..
                } = ev
                {
                    if side == Side::Allies && slot == 2 && hero_id == HeroId(74) {
                        saw_rad_ctrl = true;
                    } else if side == Side::Enemies && slot == 2 && hero_id == HeroId(16) {
                        saw_dire_ctrl = true;
                    } else if side == target_side && slot == 0 {
                        assert_eq!(
                            hero_id,
                            HeroId(target_hid),
                            "{label} on frame {frame_idx} must either abstain or detect HeroId({target_hid}), NOT lock wrong HeroId({hero_id:?}) (known wrong={known_wrong})"
                        );
                    }
                }
            }
        }
        assert!(
            saw_rad_ctrl && saw_dire_ctrl,
            "{label}: aligned control picks must confirm quorum"
        );
    }
}

#[test]
fn vision_ingame_calibration_clean_and_badged_both_resolutions_and_sides() {
    use crate::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, VisionCaptureAdapter, VisionCaptureMode,
        compute_ingame_topbar_slot_rects, parse_hero_atlas,
    };
    use truesight_core::domain::{Faction, Side};
    use truesight_core::ports::{DraftEvent, DraftEventSource, PortError};

    struct SingleFrame(Option<RgbFrame>);
    impl ScreenFrameSource for SingleFrame {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, PortError> {
            Ok(self.0.take())
        }
    }

    let atlas = parse_hero_atlas().expect("base atlas must load");
    let catalog = HeroVisionCatalog::from_embedded().expect("vision catalog must load");

    for (w, h, source_h) in [(1920_usize, 115_usize, 1080_usize), (2560, 115, 1440)] {
        let (rad_rects, dire_rects) = compute_ingame_topbar_slot_rects(w, source_h);
        for target_hid in [86_u16, 14, 74, 123] {
            for is_dire in [false, true] {
                for slot in [0_usize, 4] {
                    for badge in [
                        HudBadgeKind::None,
                        HudBadgeKind::Thin,
                        HudBadgeKind::Bronze,
                        HudBadgeKind::Platinum,
                    ] {
                        for with_strip in [false, true] {
                            let mut buf = vec![16_u8; w * h * 3];
                            // Quorum control picks at slot 2 on both sides (Axe 2, Mars 129).
                            paint_real_ingame_hud_slot(
                                &atlas,
                                &mut buf,
                                w,
                                h,
                                source_h,
                                HudSlotSpec {
                                    base_x0: rad_rects[2].x,
                                    dx_off: 0,
                                    dy_off: 0,
                                    hid: 2,
                                    is_dire: false,
                                    strip_rgb: Some([191, 0, 191]),
                                    badge: HudBadgeKind::None,
                                    partial: HudPartialMask::Full,
                                },
                            );
                            paint_real_ingame_hud_slot(
                                &atlas,
                                &mut buf,
                                w,
                                h,
                                source_h,
                                HudSlotSpec {
                                    base_x0: dire_rects[2].x,
                                    dx_off: 0,
                                    dy_off: 0,
                                    hid: 129,
                                    is_dire: true,
                                    strip_rgb: Some([101, 217, 247]),
                                    badge: HudBadgeKind::None,
                                    partial: HudPartialMask::Full,
                                },
                            );
                            let x0 = if is_dire {
                                dire_rects[slot].x
                            } else {
                                rad_rects[slot].x
                            };
                            paint_real_ingame_hud_slot(
                                &atlas,
                                &mut buf,
                                w,
                                h,
                                source_h,
                                HudSlotSpec {
                                    base_x0: x0,
                                    dx_off: 0,
                                    dy_off: 0,
                                    hid: target_hid,
                                    is_dire,
                                    strip_rgb: with_strip.then_some(if is_dire {
                                        [254, 134, 194]
                                    } else {
                                        [46, 115, 230]
                                    }),
                                    badge,
                                    partial: HudPartialMask::Full,
                                },
                            );

                            let mut adapter = VisionCaptureAdapter::new(
                                SingleFrame(Some(RgbFrame::with_source_height(
                                    w, h, source_h, buf,
                                ))),
                                catalog.clone(),
                            );
                            adapter.set_ally_faction(Faction::Radiant);
                            adapter.set_capture_mode(VisionCaptureMode::Any);
                            let events = adapter.poll_events().expect("poll must succeed");
                            let expected_side = if is_dire { Side::Enemies } else { Side::Allies };
                            let detected = events.iter().find_map(|ev| match ev {
                                DraftEvent::PickDetected {
                                    side,
                                    slot: s,
                                    hero_id,
                                    ..
                                } if *side == expected_side && *s == slot => Some(*hero_id),
                                _ => None,
                            });
                            assert_eq!(
                                detected,
                                Some(HeroId(target_hid)),
                                "{w}x{source_h} is_dire={is_dire} slot={slot} strip={with_strip} failed for HeroId({target_hid}): {events:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn vision_ingame_negative_dark_blue_clock_and_partial_portraits_emit_zero_phantoms() {
    use crate::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, VisionCaptureAdapter, VisionCaptureMode,
        compute_ingame_topbar_slot_rects, parse_hero_atlas,
    };
    use std::collections::VecDeque;
    use truesight_core::domain::{Faction, Side};
    use truesight_core::ports::{DraftEvent, DraftEventSource, PortError};

    struct QueueFrames(VecDeque<RgbFrame>);
    impl ScreenFrameSource for QueueFrames {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, PortError> {
            Ok(self.0.pop_front())
        }
    }

    let atlas = parse_hero_atlas().expect("base atlas must load");
    let catalog = HeroVisionCatalog::from_embedded().expect("vision catalog must load");

    // 1. Dark-blue clock/UI chrome across slots at 2560x1440 must emit 0 picks across 3 frames.
    let (w, h, source_h) = (2560_usize, 115_usize, 1440_usize);
    let (rad_rects, dire_rects) = compute_ingame_topbar_slot_rects(w, source_h);
    let mut chrome_buf = vec![16_u8; w * h * 3];
    for rect in rad_rects.into_iter().chain(dire_rects) {
        for dy in 0..rect.height {
            let v = (dy as f32) / (rect.height as f32);
            for dx in 0..rect.width {
                let u = (dx as f32) / (rect.width as f32);
                let t = 0.6 * u + 0.4 * v;
                let dst = ((rect.y + dy) * w + rect.x + dx) * 3;
                chrome_buf[dst] = (14.0 + 28.0 * t) as u8;
                chrome_buf[dst + 1] = (32.0 + 48.0 * t) as u8;
                chrome_buf[dst + 2] = (54.0 + 70.0 * t) as u8;
            }
        }
    }
    let mut chrome_adapter = VisionCaptureAdapter::new(
        QueueFrames(VecDeque::from([
            RgbFrame::with_source_height(w, h, source_h, chrome_buf.clone()),
            RgbFrame::with_source_height(w, h, source_h, chrome_buf.clone()),
            RgbFrame::with_source_height(w, h, source_h, chrome_buf),
        ])),
        catalog.clone(),
    );
    chrome_adapter.set_ally_faction(Faction::Radiant);
    chrome_adapter.set_capture_mode(VisionCaptureMode::Any);
    for poll in 0..3 {
        let events = chrome_adapter.poll_events().expect("poll must succeed");
        assert!(
            events.is_empty(),
            "Dark-blue clock/chrome must emit 0 picks on poll {poll}: {events:?}"
        );
    }

    // 2. Half-obscured partial portraits across 1080p and 1440p must never emit wrong heroes on repeated frames.
    for (fw, vh) in [(1920_usize, 1080_usize), (2560, 1440)] {
        let (rad, dire) = compute_ingame_topbar_slot_rects(fw, vh);
        for hid in [28_u16, 94, 93] {
            for partial in [
                HudPartialMask::LeftHalf,
                HudPartialMask::RightHalf,
                HudPartialMask::BottomOnly,
            ] {
                let mut buf = vec![16_u8; fw * h * 3];
                paint_real_ingame_hud_slot(
                    &atlas,
                    &mut buf,
                    fw,
                    h,
                    vh,
                    HudSlotSpec {
                        base_x0: rad[2].x,
                        dx_off: 0,
                        dy_off: 0,
                        hid: 74,
                        is_dire: false,
                        strip_rgb: Some([191, 0, 191]),
                        badge: HudBadgeKind::None,
                        partial: HudPartialMask::Full,
                    },
                );
                paint_real_ingame_hud_slot(
                    &atlas,
                    &mut buf,
                    fw,
                    h,
                    vh,
                    HudSlotSpec {
                        base_x0: dire[2].x,
                        dx_off: 0,
                        dy_off: 0,
                        hid: 16,
                        is_dire: true,
                        strip_rgb: Some([101, 217, 247]),
                        badge: HudBadgeKind::None,
                        partial: HudPartialMask::Full,
                    },
                );
                paint_real_ingame_hud_slot(
                    &atlas,
                    &mut buf,
                    fw,
                    h,
                    vh,
                    HudSlotSpec {
                        base_x0: dire[0].x,
                        dx_off: 0,
                        dy_off: 0,
                        hid,
                        is_dire: true,
                        strip_rgb: Some([254, 134, 194]),
                        badge: HudBadgeKind::None,
                        partial,
                    },
                );

                let mut adapter = VisionCaptureAdapter::new(
                    QueueFrames(VecDeque::from([
                        RgbFrame::with_source_height(fw, h, vh, buf.clone()),
                        RgbFrame::with_source_height(fw, h, vh, buf.clone()),
                        RgbFrame::with_source_height(fw, h, vh, buf),
                    ])),
                    catalog.clone(),
                );
                adapter.set_ally_faction(Faction::Radiant);
                adapter.set_capture_mode(VisionCaptureMode::Any);
                for poll in 0..3 {
                    let events = adapter.poll_events().expect("poll must succeed");
                    for ev in events {
                        if let DraftEvent::PickDetected {
                            side: Side::Enemies,
                            slot: 0,
                            hero_id,
                            ..
                        } = ev
                        {
                            assert_eq!(
                                hero_id,
                                HeroId(hid),
                                "Partial portrait HeroId({hid}) at {fw}x{vh} emitted wrong HeroId({hero_id:?}) on poll {poll}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn vision_rejects_main_menu_chrome_and_weak_uncorrelated_patches() {
    use crate::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, TopBarSlotRect, VisionCaptureAdapter,
        VisionCaptureMode, compute_ingame_topbar_slot_rects, parse_hero_atlas,
    };
    use std::collections::VecDeque;
    use truesight_core::domain::{Faction, Side};
    use truesight_core::ports::DraftEvent;

    struct QueueSource(VecDeque<RgbFrame>);
    impl ScreenFrameSource for QueueSource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, truesight_core::ports::PortError> {
            Ok(self.0.pop_front())
        }
    }

    // 1. Deterministic 2560x115 synthetic Dota 2 main-menu navigation bar replicating the measured
    // slanted glowing tab geometry (InGame Rad[0..2] over the illuminated ARMORY tab and seam into WATCH).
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

    let catalog = HeroVisionCatalog::from_embedded().expect("vision catalog must load");
    for mode in [VisionCaptureMode::Any, VisionCaptureMode::DraftOnly] {
        let mut adapter = VisionCaptureAdapter::new(
            QueueSource(VecDeque::from([
                RgbFrame::new(mw, mh, menu_rgb.clone()),
                RgbFrame::new(mw, mh, menu_rgb.clone()),
                RgbFrame::new(mw, mh, menu_rgb.clone()),
            ])),
            catalog.clone(),
        );
        adapter.set_ally_faction(Faction::Radiant);
        adapter.set_capture_mode(mode);
        for poll in 0..3 {
            let events = adapter.poll_events().expect("poll must succeed");
            assert!(
                events.is_empty(),
                "Synthetic main-menu chrome must emit 0 phantom picks under {mode:?} (poll {poll}), got {events:?}"
            );
        }
    }

    // 2. Weak/marginal initial match (diff > 18.0 but high NCC): must NOT emit on a single transient
    // flash, must reset pending state across an empty frame, and must confirm on 2 consecutive frames.
    let atlas = parse_hero_atlas().expect("base atlas must load");
    let (w, h) = (1920_usize, 1080_usize);
    let (rad_ig, dire_ig) = compute_ingame_topbar_slot_rects(w, h);
    let mut shifted_frame = vec![16_u8; w * h * 3];
    let paint_shifted_ingame = |buf: &mut [u8], rect: TopBarSlotRect, hid: u16| {
        let hero_rgb = &atlas.heroes[&HeroId(hid)];
        let (sx0, sw0, sy0, sh0) = (
            4_usize,
            atlas.hero_width - 8,
            2_usize,
            atlas.hero_height - 4,
        );
        for dy in 0..rect.height {
            let sy = sy0 + (dy * sh0) / rect.height;
            for dx in 0..rect.width {
                let sx = sx0 + (dx * sw0) / rect.width;
                let si = (sy * atlas.hero_width + sx) * 3;
                let di = ((rect.y + dy) * w + (rect.x + dx)) * 3;
                for c in 0..3 {
                    // Positive affine brightness/contrast shift keeps Pearson NCC ~1.0 while pushing L1 > 18.0
                    buf[di + c] =
                        (f32::from(hero_rgb[si + c]) * 0.80 + 38.0).clamp(0.0, 255.0) as u8;
                }
            }
        }
    };
    paint_shifted_ingame(&mut shifted_frame, rad_ig[0], 2); // Axe
    paint_shifted_ingame(&mut shifted_frame, dire_ig[0], 48); // Luna

    let blank_frame = vec![16_u8; w * h * 3];
    let mut flash_adapter = VisionCaptureAdapter::new(
        QueueSource(VecDeque::from([
            RgbFrame::new(w, h, shifted_frame.clone()), // frame 0: single flash (pending=1)
            RgbFrame::new(w, h, blank_frame),           // frame 1: blank (must clear pending)
            RgbFrame::new(w, h, shifted_frame.clone()), // frame 2: first consecutive (pending=1)
            RgbFrame::new(w, h, shifted_frame),         // frame 3: second consecutive -> confirmed
        ])),
        catalog,
    );
    flash_adapter.set_ally_faction(Faction::Radiant);
    flash_adapter.set_capture_mode(VisionCaptureMode::Any);

    let ev0 = flash_adapter.poll_events().unwrap();
    assert!(
        ev0.is_empty(),
        "Single-frame weak initial match (diff > 18.0) must not emit on flash frame 0: {ev0:?}"
    );
    let ev1 = flash_adapter.poll_events().unwrap();
    assert!(ev1.is_empty(), "Blank frame must emit 0 picks: {ev1:?}");
    let ev2 = flash_adapter.poll_events().unwrap();
    assert!(
        ev2.is_empty(),
        "Non-consecutive flash after blank frame must restart 2-frame confirmation: {ev2:?}"
    );
    let ev3 = flash_adapter.poll_events().unwrap();
    assert_eq!(
        ev3.len(),
        2,
        "Two consecutive frames of marginal match must confirm both picks: {ev3:?}"
    );
    assert!(ev3.contains(&DraftEvent::PickDetected {
        side: Side::Allies,
        slot: 0,
        hero_id: HeroId(2),
        role: Some(Role::Carry),
    }));
    assert!(ev3.contains(&DraftEvent::PickDetected {
        side: Side::Enemies,
        slot: 0,
        hero_id: HeroId(48),
        role: Some(Role::Carry),
    }));
}
