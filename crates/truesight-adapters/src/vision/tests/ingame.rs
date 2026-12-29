//! In-game top bar: slot geometry, player colours and layout selection.

use super::hud::{HudBadgeKind, HudPartialMask, HudSlotSpec, paint_real_ingame_hud_slot};
use truesight_core::domain::HeroId;
use truesight_core::ports::DraftEventSource;

#[test]
fn vision_rejects_false_hero_under_interior_glow() {
    use crate::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, VisionCaptureAdapter,
        compute_ingame_topbar_slot_rects, parse_hero_atlas,
    };
    use truesight_core::domain::{Role, Side};
    use truesight_core::ports::{DraftEvent, DraftEventSource, PortError};

    struct Once(Option<RgbFrame>);
    impl ScreenFrameSource for Once {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, PortError> {
            Ok(self.0.take())
        }
    }
    let atlas = parse_hero_atlas().unwrap();
    let ids = [88, 48, 100, 74, 72, 5, 1, 2, 94, 17];
    let (w, h) = (1920, 1080);
    let (rad, dire) = compute_ingame_topbar_slot_rects(w, h);
    let rects: Vec<_> = rad.into_iter().chain(dire).collect();
    let mut baseline = vec![16; w * h * 3];
    for (rect, id) in rects.iter().zip(ids) {
        let src = &atlas.heroes[&HeroId(id)];
        for y in 0..33 {
            for x in 0..57 {
                let dst = ((rect.y + y) * w + rect.x + x) * 3;
                baseline[dst..dst + 3].copy_from_slice(&[36, 40, 48]);
            }
        }
        // Pillow NEAREST uses pixel centers, not floor(dx * source / destination).
        for y in 0..27 {
            for x in 0..47 {
                let sy = 2 + ((2 * y + 1) * 32) / 54;
                let sx = 4 + ((2 * x + 1) * 56) / 94;
                let src_idx = (sy * atlas.hero_width + sx) * 3;
                let dst = ((rect.y + 5 + y) * w + rect.x + 5 + x) * 3;
                baseline[dst..dst + 3].copy_from_slice(&src[src_idx..src_idx + 3]);
            }
        }
    }
    for case in ["baseline", "thin", "blank", "glow"] {
        let mut rgb = baseline.clone();
        let rect = rects[0];
        for y in 0..33_usize {
            for x in 0..57_usize {
                let d = x.min(56 - x).min(y).min(32 - y);
                let dst = ((rect.y + y) * w + rect.x + x) * 3;
                if case == "blank" {
                    let color = if d >= 3 {
                        [16, 16, 16]
                    } else if (17 * x + 31 * y) % 7 < 3 {
                        [255, 220, 80]
                    } else {
                        [10, 70, 130]
                    };
                    rgb[dst..dst + 3].copy_from_slice(&color);
                } else {
                    let a = if case == "glow" {
                        0.5 * (1.0 - d as f64 / 16.0).max(0.0)
                    } else if case == "thin" && d < 3 {
                        0.5
                    } else {
                        0.0
                    };
                    for (channel, overlay) in [255, 240, 100].into_iter().enumerate() {
                        rgb[dst + channel] = ((1.0 - a) * f64::from(rgb[dst + channel])
                            + a * f64::from(overlay))
                        .round_ties_even() as u8;
                    }
                }
            }
        }
        let mut adapter = VisionCaptureAdapter::new(
            Once(Some(RgbFrame::new(w, h, rgb))),
            HeroVisionCatalog::from_embedded().unwrap(),
        );
        let events = adapter.poll_events().unwrap();
        eprintln!("{case}: {events:?}");
        for (index, id) in ids.into_iter().enumerate() {
            let side = if index < 5 {
                Side::Allies
            } else {
                Side::Enemies
            };
            let slot = index % 5;
            let expected = DraftEvent::PickDetected {
                side,
                slot,
                hero_id: HeroId(id),
                role: Some(Role::ALL[slot]),
            };
            if index != 0 || case == "baseline" || case == "thin" {
                assert!(events.contains(&expected), "{case}: missing {expected:?}");
            }
            assert!(
                events.iter().all(|event| match event {
                    DraftEvent::PickDetected {
                        side: s,
                        slot: n,
                        hero_id,
                        ..
                    } if *s == side && *n == slot =>
                        *hero_id == HeroId(id) && !(case == "blank" && index == 0),
                    _ => true,
                }),
                "{case}: false identity in {events:?}"
            );
        }
        assert!(adapter.poll_events().unwrap().is_empty());
    }
}

#[test]
fn vision_ingame_excludes_player_color_strip_and_spectator_borders() {
    use crate::hero_alt_atlas::parse_hero_alt_atlas;
    use crate::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, TopBarSlotRect, VisionCaptureAdapter,
        VisionCaptureMode, compute_ingame_topbar_slot_rects, parse_hero_atlas,
    };
    use truesight_core::domain::{Faction, Side};

    struct SingleFrameSource(Option<RgbFrame>);
    impl ScreenFrameSource for SingleFrameSource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, truesight_core::ports::PortError> {
            Ok(self.0.take())
        }
    }

    let atlas = parse_hero_atlas().expect("base atlas must load");
    let alt_atlas = parse_hero_alt_atlas().expect("alt atlas must load");
    let catalog = HeroVisionCatalog::from_embedded().expect("vision catalog must load");

    let (w, h) = (1920_usize, 1080_usize);
    let (rad_rects, dire_rects) = compute_ingame_topbar_slot_rects(w, h);
    let mut frame_rgb = vec![16_u8; w * h * 3];

    let player_colors: [[u8; 3]; 10] = [
        [46, 115, 230],  // Blue
        [102, 255, 192], // Teal
        [191, 0, 191],   // Purple
        [243, 240, 11],  // Yellow
        [255, 107, 0],   // Orange
        [254, 134, 194], // Pink
        [161, 180, 71],  // Olive
        [101, 217, 247], // Light Blue
        [0, 131, 33],    // Dark Green
        [164, 105, 0],   // Brown
    ];

    let paint_contaminated_slot =
        |buf: &mut [u8], rect: TopBarSlotRect, src_rgb: &[u8], strip_rgb: [u8; 3], glow: bool| {
            // Paint bright spectator border / bottom bar / Dota Plus corner triangles across full slot
            for dy in 0..rect.height {
                for dx in 0..rect.width {
                    let px = rect.x + dx;
                    let py = rect.y + dy;
                    let dst = (py * w + px) * 3;
                    if dy < 6 {
                        buf[dst..dst + 3].copy_from_slice(&strip_rgb);
                    } else if glow {
                        buf[dst..dst + 3].copy_from_slice(&[245, 230, 165]);
                    } else {
                        buf[dst..dst + 3].copy_from_slice(&[36, 40, 48]);
                    }
                }
            }
            // Paint the actual portrait inside the clean inner core (x+5..w-5, y+5..h-1)
            let inner = TopBarSlotRect {
                x: rect.x + 5,
                y: rect.y + 5,
                width: rect.width.saturating_sub(10),
                height: rect.height.saturating_sub(6),
            };
            let (sx0, sw0, sy0, sh0) = (
                4_usize,
                atlas.hero_width - 8,
                2_usize,
                atlas.hero_height - 4,
            );
            for dy in 0..inner.height {
                let sy = sy0 + (dy * sh0) / inner.height;
                for dx in 0..inner.width {
                    let sx = sx0 + (dx * sw0) / inner.width;
                    let si = (sy * atlas.hero_width + sx) * 3;
                    let di = ((inner.y + dy) * w + (inner.x + dx)) * 3;
                    buf[di..di + 3].copy_from_slice(&src_rgb[si..si + 3]);
                }
            }
        };

    // Match 1 failing Radiant heroes from #43: Nyx(88), Luna(48), Tusk(100), Invoker(74), Gyro(72)
    let rad_ids = [88_u16, 48, 100, 74, 72];
    // Dire includes Crystal Maiden(5) + Anti-Mage Persona(1) + Axe(2) + Medusa(94) + Storm(17)
    let am_persona = &alt_atlas
        .entries
        .iter()
        .find(|(id, _)| *id == HeroId(1))
        .expect("AM persona must exist")
        .1;

    for (slot, &hid) in rad_ids.iter().enumerate() {
        paint_contaminated_slot(
            &mut frame_rgb,
            rad_rects[slot],
            &atlas.heroes[&HeroId(hid)],
            player_colors[slot],
            slot == 3, // Invoker has active spectator selection glow
        );
    }

    let dire_ids = [5_u16, 1, 2, 94, 17];
    for (slot, &hid) in dire_ids.iter().enumerate() {
        let src: &[u8] = if hid == 1 {
            am_persona
        } else {
            &atlas.heroes[&HeroId(hid)]
        };
        paint_contaminated_slot(
            &mut frame_rgb,
            dire_rects[slot],
            src,
            player_colors[5 + slot],
            slot == 1, // AM Persona has active spectator glow
        );
    }

    let mut adapter = VisionCaptureAdapter::new(
        SingleFrameSource(Some(RgbFrame {
            width: w,
            height: h,
            source_height: None,
            capture_strip_rect: None,
            rgb: frame_rgb,
        })),
        catalog,
    );
    adapter.set_ally_faction(Faction::Radiant);
    adapter.set_capture_mode(VisionCaptureMode::Any);

    let events = adapter.poll_events().expect("poll_events must succeed");
    for (slot, &hid) in rad_ids.iter().enumerate() {
        assert!(
            events.contains(&truesight_core::ports::DraftEvent::PickDetected {
                side: Side::Allies,
                slot,
                hero_id: HeroId(hid),
                role: Some(truesight_core::domain::Role::ALL[slot]),
            }),
            "Radiant slot {slot} must detect HeroId({hid}) despite color strip & spectator glow; got {events:?}"
        );
    }
    for (slot, &hid) in dire_ids.iter().enumerate() {
        assert!(
            events.contains(&truesight_core::ports::DraftEvent::PickDetected {
                side: Side::Enemies,
                slot,
                hero_id: HeroId(hid),
                role: Some(truesight_core::domain::Role::ALL[slot]),
            }),
            "Dire slot {slot} must detect HeroId({hid}) despite color strip & spectator glow; got {events:?}"
        );
    }
}

#[test]
fn vision_ingame_2560x1440_real_geometry_detects_rubick_and_dota_plus_badges() {
    use crate::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, VisionCaptureAdapter, VisionCaptureMode,
        parse_hero_atlas,
    };
    use truesight_core::domain::{Faction, Role, Side};
    use truesight_core::ports::{DraftEvent, DraftEventSource, PortError};

    struct SingleFrame(Option<RgbFrame>);
    impl ScreenFrameSource for SingleFrame {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, PortError> {
            Ok(self.0.take())
        }
    }

    let atlas = parse_hero_atlas().expect("base atlas must load");
    let catalog = HeroVisionCatalog::from_embedded().expect("vision catalog must load");

    // Real 2560x1440 Dota 2 In-Game top-bar strip: 82x46 portraits at y = 6..52 below a 5px
    // player-color bar, cropped to 2560x115 with source_height = 1440.
    let (w, h, source_h) = (2560_usize, 115_usize, 1440_usize);
    let mut rgb = vec![16_u8; w * h * 3];

    let player_colors: [[u8; 3]; 10] = [
        [46, 115, 230],
        [102, 255, 192],
        [191, 0, 191],
        [243, 240, 11],
        [255, 107, 0],
        [254, 134, 194],
        [161, 180, 71],
        [101, 217, 247],
        [0, 131, 33],
        [164, 105, 0],
    ];
    let paint_real_1440_slot =
        |buf: &mut [u8],
         x0: usize,
         hid: u16,
         strip_rgb: [u8; 3],
         badge: Option<(usize, usize, usize, usize, [u8; 3])>| {
            // 5px top player color bar (y = 0..5)
            for py in 0..5 {
                for px in x0..(x0 + 82) {
                    let dst = (py * w + px) * 3;
                    buf[dst..dst + 3].copy_from_slice(&strip_rgb);
                }
            }
            // 82x46 portrait (y = 6..52) matching real 1440p In-Game HUD proportions
            let src = &atlas.heroes[&HeroId(hid)];
            for dy in 0..46_usize {
                let sy = (dy * atlas.hero_height) / 46;
                for dx in 0..82_usize {
                    let sx = (dx * atlas.hero_width) / 82;
                    let si = (sy * atlas.hero_width + sx) * 3;
                    let dst = ((6 + dy) * w + x0 + dx) * 3;
                    buf[dst..dst + 3].copy_from_slice(&src[si..si + 3]);
                }
            }
            // Opaque Dota Plus tier corner badge in the bottom corner (matching live measurements)
            if let Some((bx0, bx1, by0, by1, badge_rgb)) = badge {
                for dy in by0..by1 {
                    for dx in bx0..bx1 {
                        let dst = ((6 + dy) * w + x0 + dx) * 3;
                        buf[dst..dst + 3].copy_from_slice(&badge_rgb);
                    }
                }
            }
        };

    // Match lineup from #87: Invoker(74), Axe(2), Shadow Shaman(27), Juggernaut(8), Pudge(14)
    // vs Rubick(86), Templar Assassin(46), Mars(129), Sand King(16), Hoodwink(123).
    let rad_ids = [74_u16, 2, 27, 8, 14];
    let dire_ids = [86_u16, 46, 129, 16, 123];
    let bronze_badge = [240_u8, 212, 132];
    let platinum_badge = [52_u8, 130, 235];

    for (slot, &hid) in rad_ids.iter().enumerate() {
        let x0 = (727.5 + (slot as f32) * 83.0).round() as usize;
        let badge = if slot == 4 {
            // Radiant slot 4 Pudge wearing a bright blue Platinum Dota Plus shield
            Some((2, 25, 22, 44, platinum_badge))
        } else {
            Some((2, 24, 25, 45, bronze_badge))
        };
        paint_real_1440_slot(&mut rgb, x0, hid, player_colors[slot], badge);
    }
    for (slot, &hid) in dire_ids.iter().enumerate() {
        let x0 = (1418.5 + (slot as f32) * 83.0).round() as usize;
        // Dire portraits carry the bright Dota Plus tier shield highlight in bottom-right
        // (dx=52..78, dy=24..45), overlapping cols 6..7 of ingame_inner_core_rect.
        paint_real_1440_slot(
            &mut rgb,
            x0,
            hid,
            player_colors[5 + slot],
            Some((52, 78, 24, 45, bronze_badge)),
        );
    }

    let mut adapter = VisionCaptureAdapter::new(
        SingleFrame(Some(RgbFrame::with_source_height(w, h, source_h, rgb))),
        catalog,
    );
    adapter.set_ally_faction(Faction::Radiant);
    adapter.set_capture_mode(VisionCaptureMode::Any);

    let events = adapter.poll_events().expect("poll_events must succeed");
    assert!(
        events.contains(&DraftEvent::PickDetected {
            side: Side::Enemies,
            slot: 0,
            hero_id: HeroId(86),
            role: Some(Role::Carry),
        }),
        "Dire slot 0 must detect base Rubick (86) despite Dota Plus badge in 2560x1440 InGame strip; got {events:?}"
    );
    assert!(
        events.contains(&DraftEvent::PickDetected {
            side: Side::Allies,
            slot: 4,
            hero_id: HeroId(14),
            role: Some(Role::HardSupport),
        }),
        "Radiant slot 4 must detect Pudge (14) despite Platinum shield in 2560x1440 InGame strip; got {events:?}"
    );
    for (slot, &hid) in rad_ids.iter().enumerate() {
        assert!(
            events.contains(&DraftEvent::PickDetected {
                side: Side::Allies,
                slot,
                hero_id: HeroId(hid),
                role: Some(Role::ALL[slot]),
            }),
            "Radiant slot {slot} missing HeroId({hid}) in real 2560x1440 InGame strip: {events:?}"
        );
    }
    for (slot, &hid) in dire_ids.iter().enumerate() {
        assert!(
            events.contains(&DraftEvent::PickDetected {
                side: Side::Enemies,
                slot,
                hero_id: HeroId(hid),
                role: Some(Role::ALL[slot]),
            }),
            "Dire slot {slot} missing HeroId({hid}) in real 2560x1440 InGame strip: {events:?}"
        );
    }
}

#[test]
fn vision_ingame_rubick_overwrites_stale_visage_lock_after_two_frames() {
    use crate::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, VisionCaptureAdapter, VisionCaptureMode,
        compute_ingame_topbar_slot_rects, parse_hero_atlas,
    };
    use std::collections::VecDeque;
    use truesight_core::domain::{Faction, Role, Side};
    use truesight_core::ports::{DraftEvent, DraftEventSource, PortError};

    struct QueueFrames(VecDeque<RgbFrame>);
    impl ScreenFrameSource for QueueFrames {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, PortError> {
            Ok(self.0.pop_front())
        }
    }

    let atlas = parse_hero_atlas().expect("base atlas must load");
    let catalog = HeroVisionCatalog::from_embedded().expect("vision catalog must load");
    let (w, h, source_h) = (2560_usize, 115_usize, 1440_usize);

    let paint_lineup_frame = |dire0_hero: u16, dire0_badge: bool, dire0_desaturated: bool| {
        let mut buf = vec![16_u8; w * h * 3];
        let rad_ids = [74_u16, 2, 27, 8, 14];
        let dire_ids = [dire0_hero, 46, 129, 16, 123];
        for (idx, (x0, hid)) in rad_ids
            .iter()
            .enumerate()
            .map(|(i, &id)| (((727.5 + (i as f32) * 83.0).round() as usize), id))
            .chain(
                dire_ids
                    .iter()
                    .enumerate()
                    .map(|(i, &id)| (((1418.5 + (i as f32) * 83.0).round() as usize), id)),
            )
            .enumerate()
        {
            let src = &atlas.heroes[&HeroId(hid)];
            for dy in 0..46_usize {
                let sy = (dy * atlas.hero_height) / 46;
                for dx in 0..82_usize {
                    let sx = (dx * atlas.hero_width) / 82;
                    let si = (sy * atlas.hero_width + sx) * 3;
                    let dst = ((6 + dy) * w + x0 + dx) * 3;
                    if idx == 5 && dire0_desaturated {
                        let lum =
                            ((u16::from(src[si]) + u16::from(src[si + 1]) + u16::from(src[si + 2]))
                                / 3) as u8;
                        buf[dst..dst + 3].copy_from_slice(&[lum, lum, lum]);
                    } else {
                        buf[dst..dst + 3].copy_from_slice(&src[si..si + 3]);
                    }
                }
            }
            if idx == 5 && dire0_badge {
                for dy in 24..45_usize {
                    for dx in 52..78_usize {
                        let dst = ((6 + dy) * w + x0 + dx) * 3;
                        buf[dst..dst + 3].copy_from_slice(&[240, 212, 132]);
                    }
                }
            }
        }
        RgbFrame::with_source_height(w, h, source_h, buf)
    };

    // Frame 0: stale/misdetected Visage(92) in Dire slot 0 -> locked.
    // Frames 1..2: real Rubick(86) + bottom-right bronze Dota Plus badge -> must overwrite on frame 2.
    // Frame 3: desaturated dead Rubick portrait -> must NOT overwrite or emit phantom swaps.
    // Frames 4..5: two consecutive ambiguous shifted Nature's Prophet(53, (0,+2), bronze) frames.
    // Frames 6..7: two consecutive half-obscured LeftHalf Slardar(28) frames.
    let (rad_rects_1440, dire_rects_1440) = compute_ingame_topbar_slot_rects(w, source_h);
    let mut np_shifted_frame = vec![16_u8; w * h * 3];
    for (idx, (x0, hid)) in [
        (rad_rects_1440[0].x, 74_u16),
        (rad_rects_1440[2].x, 27),
        (dire_rects_1440[0].x, 53),
        (dire_rects_1440[3].x, 16),
    ]
    .into_iter()
    .enumerate()
    {
        paint_real_ingame_hud_slot(
            &atlas,
            &mut np_shifted_frame,
            w,
            h,
            source_h,
            HudSlotSpec {
                base_x0: x0,
                dx_off: 0,
                dy_off: if idx == 2 { 3 } else { 0 },
                hid,
                is_dire: idx >= 2,
                strip_rgb: Some([180, 120, 60]),
                badge: if idx == 2 {
                    HudBadgeKind::Bronze
                } else {
                    HudBadgeKind::None
                },
                partial: HudPartialMask::Full,
            },
        );
    }

    let mut slardar_partial_frame = vec![16_u8; w * h * 3];
    for (idx, (x0, hid, partial)) in [
        (rad_rects_1440[0].x, 74_u16, HudPartialMask::Full),
        (rad_rects_1440[2].x, 27, HudPartialMask::Full),
        (dire_rects_1440[0].x, 28, HudPartialMask::LeftHalf),
        (dire_rects_1440[3].x, 16, HudPartialMask::Full),
    ]
    .into_iter()
    .enumerate()
    {
        paint_real_ingame_hud_slot(
            &atlas,
            &mut slardar_partial_frame,
            w,
            h,
            source_h,
            HudSlotSpec {
                base_x0: x0,
                dx_off: 0,
                dy_off: 0,
                hid,
                is_dire: idx >= 2,
                strip_rgb: Some([180, 120, 60]),
                badge: HudBadgeKind::None,
                partial,
            },
        );
    }

    let mut adapter = VisionCaptureAdapter::new(
        QueueFrames(VecDeque::from([
            paint_lineup_frame(92, false, false),
            paint_lineup_frame(86, true, false),
            paint_lineup_frame(86, true, false),
            paint_lineup_frame(92, false, true),
            RgbFrame::with_source_height(w, h, source_h, np_shifted_frame.clone()),
            RgbFrame::with_source_height(w, h, source_h, np_shifted_frame),
            RgbFrame::with_source_height(w, h, source_h, slardar_partial_frame.clone()),
            RgbFrame::with_source_height(w, h, source_h, slardar_partial_frame),
        ])),
        catalog,
    );
    adapter.set_ally_faction(Faction::Radiant);
    adapter.set_capture_mode(VisionCaptureMode::Any);

    let ev0 = adapter.poll_events().expect("frame 0 must succeed");
    assert!(
        ev0.contains(&DraftEvent::PickDetected {
            side: Side::Enemies,
            slot: 0,
            hero_id: HeroId(92),
            role: Some(Role::Carry),
        }),
        "Frame 0 must establish initial Visage (92) lock in Dire slot 0: {ev0:?}"
    );

    let ev1 = adapter.poll_events().expect("frame 1 must succeed");
    assert!(
        ev1.is_empty(),
        "First differing Rubick frame must obey OVERWRITE_CONFIRM_FRAMES=2 hysteresis: {ev1:?}"
    );

    let mut ev2 = adapter.poll_events().expect("frame 2 must succeed");
    ev2.retain(|event| matches!(event, DraftEvent::PickDetected { .. }));
    assert_eq!(
        ev2,
        vec![DraftEvent::PickDetected {
            side: Side::Enemies,
            slot: 0,
            hero_id: HeroId(86),
            role: Some(Role::Carry),
        }],
        "Second consecutive Rubick (86) frame must overwrite stale Visage (92) lock: {ev2:?}"
    );

    let ev3 = adapter.poll_events().expect("frame 3 must succeed");
    assert!(
        ev3.is_empty(),
        "Desaturated dead portrait must not overwrite locked Rubick (86): {ev3:?}"
    );

    for (frame_idx, label) in [
        (4, "ambiguous shifted 1"),
        (5, "ambiguous shifted 2"),
        (6, "half-obscured partial 1"),
        (7, "half-obscured partial 2"),
    ] {
        let ev = adapter.poll_events().expect("stability poll must succeed");
        assert!(
            ev.iter().all(|e| !matches!(
                e,
                DraftEvent::PickDetected {
                    side: Side::Enemies,
                    slot: 0,
                    ..
                }
            )),
            "Frame {frame_idx} ({label}) must preserve locked Rubick (86) in Dire slot 0: {ev:?}"
        );
    }
}

#[test]
fn vision_ingame_upper_core_rect_bounds_and_scaling() {
    use crate::vision::{TopBarSlotRect, compute_ingame_topbar_slot_rects, ingame_upper_core_rect};

    let (rad_1440, dire_1440) = compute_ingame_topbar_slot_rects(2560, 1440);
    for rect in rad_1440.into_iter().chain(dire_1440) {
        let upper = ingame_upper_core_rect(rect);
        assert_eq!(
            upper,
            TopBarSlotRect {
                x: rect.x + 6,
                y: 8,
                width: 70,
                height: 26,
            },
            "2560x1440 upper core must sit strictly inside rect above Dota Plus bottom badges"
        );
        assert!(upper.x + upper.width <= rect.x + rect.width);
        assert!(upper.y + upper.height <= rect.y + rect.height);
    }

    let (rad_1080, dire_1080) = compute_ingame_topbar_slot_rects(1920, 1080);
    for rect in rad_1080.into_iter().chain(dire_1080) {
        let upper = ingame_upper_core_rect(rect);
        assert_eq!(
            upper,
            TopBarSlotRect {
                x: rect.x + 5,
                y: 6,
                width: 52,
                height: 20,
            },
            "1920x1080 upper core must floor top inset to avoid double-rounding drift"
        );
        assert!(upper.x + upper.width <= rect.x + rect.width);
        assert!(upper.y + upper.height <= rect.y + rect.height);
    }

    let tiny = TopBarSlotRect {
        x: 10,
        y: 2,
        width: 8,
        height: 8,
    };
    assert_eq!(ingame_upper_core_rect(tiny), tiny);
}

#[test]
fn vision_dedup_resolves_two_slot_collision_via_next_best_and_drops_uniform_flood() {
    use crate::vision::dedup_layout_candidates;

    // Radiant slot 2 (Tusk 100) accidentally scores CM(5) #1 at 31.0 and Tusk(100) #2 at 32.5,
    // while Dire slot 0 (CM 5) scores CM(5) #1 tighter at 21.0.
    let mut rad_ranked: [Vec<(HeroId, f32, f32)>; 5] = std::array::from_fn(|_| Vec::new());
    let mut dire_ranked: [Vec<(HeroId, f32, f32)>; 5] = std::array::from_fn(|_| Vec::new());
    rad_ranked[0] = vec![(HeroId(88), 24.0, 28.0)];
    rad_ranked[2] = vec![(HeroId(5), 31.0, 22.0), (HeroId(100), 32.5, 25.0)];
    dire_ranked[0] = vec![(HeroId(5), 21.0, 26.0), (HeroId(64), 29.0, 20.0)];
    // Radiant slot 4 also collides on HeroId(88) with no unallocated fallback -> drops to None.
    rad_ranked[4] = vec![(HeroId(88), 28.0, 22.0)];

    let (rad, dire) = dedup_layout_candidates(&rad_ranked, &dire_ranked);
    assert_eq!(rad[0].map(|c| c.0), Some(HeroId(88)));
    assert_eq!(dire[0].map(|c| c.0), Some(HeroId(5)));
    assert_eq!(
        rad[2].map(|c| c.0),
        Some(HeroId(100)),
        "Colliding slot must fall back to next-best unallocated candidate within threshold"
    );
    assert_eq!(
        rad[4], None,
        "Colliding slot with no unallocated fallback must remain None"
    );

    // Uniform-background flood guard: >= 3 slots sharing top-1 hero must drop all flooded slots.
    let mut flood_rad: [Vec<(HeroId, f32, f32)>; 5] = std::array::from_fn(|_| Vec::new());
    let flood_dire: [Vec<(HeroId, f32, f32)>; 5] = std::array::from_fn(|_| Vec::new());
    flood_rad[0] = vec![(HeroId(61), 25.0, 18.0), (HeroId(14), 28.0, 18.0)];
    flood_rad[1] = vec![(HeroId(61), 26.0, 18.0), (HeroId(74), 29.0, 18.0)];
    flood_rad[2] = vec![(HeroId(61), 27.0, 18.0), (HeroId(88), 30.0, 18.0)];
    flood_rad[3] = vec![(HeroId(48), 22.0, 24.0)];

    let (f_rad, _) = dedup_layout_candidates(&flood_rad, &flood_dire);
    assert_eq!(f_rad[0], None);
    assert_eq!(f_rad[1], None);
    assert_eq!(f_rad[2], None);
    assert_eq!(f_rad[3].map(|c| c.0), Some(HeroId(48)));
}

#[test]
fn vision_layout_selection_scores_unique_top1_before_applying_collision_fallbacks() {
    use crate::vision::{TopBarLayout, select_best_layout_candidates};

    // Layout A (noisy PickPhase): two duplicate top-1 pairs retain 20 and 24 (score 27.0),
    // whereas recovery fallbacks at 23 and 25 would inflate it to 50.0.
    let mut noisy_rad: [Vec<(HeroId, f32, f32)>; 5] = std::array::from_fn(|_| Vec::new());
    let noisy_dire: [Vec<(HeroId, f32, f32)>; 5] = std::array::from_fn(|_| Vec::new());
    noisy_rad[0] = vec![(HeroId(1), 20.0, 20.0), (HeroId(2), 23.0, 20.0)];
    noisy_rad[1] = vec![(HeroId(1), 22.0, 20.0), (HeroId(2), 23.0, 20.0)];
    noisy_rad[2] = vec![(HeroId(3), 24.0, 20.0), (HeroId(4), 25.0, 20.0)];
    noisy_rad[3] = vec![(HeroId(3), 25.0, 20.0), (HeroId(4), 25.0, 20.0)];

    // Layout B (clean InGame): two unique top-1 matches at diff 15.0 (score 41.0 > 27.0).
    let mut clean_rad: [Vec<(HeroId, f32, f32)>; 5] = std::array::from_fn(|_| Vec::new());
    let clean_dire: [Vec<(HeroId, f32, f32)>; 5] = std::array::from_fn(|_| Vec::new());
    clean_rad[0] = vec![(HeroId(88), 15.0, 25.0)];
    clean_rad[1] = vec![(HeroId(48), 15.0, 25.0)];

    let (selected, sel_rad, _) = select_best_layout_candidates(&[
        (
            TopBarLayout::PickPhase,
            noisy_rad.clone(),
            noisy_dire.clone(),
        ),
        (TopBarLayout::InGame, clean_rad, clean_dire),
    ])
    .expect("clean layout must win on unique top-1 evidence");
    assert_eq!(selected, TopBarLayout::InGame);
    assert_eq!(sel_rad[0].map(|c| c.0), Some(HeroId(88)));
    assert_eq!(sel_rad[1].map(|c| c.0), Some(HeroId(48)));

    // When the colliding layout itself wins (no cleaner layout), collision recovery still runs on it.
    let (selected_only, rec_rad, _) =
        select_best_layout_candidates(&[(TopBarLayout::InGame, noisy_rad, noisy_dire)])
            .expect("selected winning layout must apply collision recovery");
    assert_eq!(selected_only, TopBarLayout::InGame);
    assert_eq!(rec_rad[0].map(|c| c.0), Some(HeroId(1)));
    assert_eq!(rec_rad[1].map(|c| c.0), Some(HeroId(2)));
    assert_eq!(rec_rad[2].map(|c| c.0), Some(HeroId(3)));
    assert_eq!(rec_rad[3].map(|c| c.0), Some(HeroId(4)));
}
