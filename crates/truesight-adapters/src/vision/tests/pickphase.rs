//! Top bar of the hero selection phase, including real captures.

use truesight_core::domain::HeroId;

#[test]
fn pickphase_topbar_excludes_player_color_strip_and_recovers_dota_plus_badged_portraits() {
    use crate::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, VisionCaptureAdapter,
        compute_pickphase_topbar_slot_rects, parse_hero_atlas, pickphase_upper_core_rect,
    };
    use std::collections::VecDeque;
    use truesight_core::ports::{DraftEvent, DraftEventSource};

    struct QueueSource(VecDeque<RgbFrame>);
    impl ScreenFrameSource for QueueSource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, truesight_core::ports::PortError> {
            Ok(self.0.pop_front())
        }
    }

    let atlas = parse_hero_atlas().expect("embedded hero atlas must load");
    let catalog = HeroVisionCatalog::from_embedded().expect("vision catalog must load");

    // Verify the upper-core inset preserves x/w and restricts height cleanly above bottom badges.
    let probe_rect = compute_pickphase_topbar_slot_rects(2560, 1440).0[0];
    let upper_core = pickphase_upper_core_rect(probe_rect);
    assert!(
        probe_rect.y >= 8,
        "PickPhase rect must skip y=0..7 player color strip"
    );
    assert_eq!(upper_core.x, probe_rect.x);
    assert_eq!(upper_core.y, probe_rect.y);
    assert!(upper_core.height < probe_rect.height);

    let player_colors: [[u8; 3]; 10] = [
        [52, 118, 255],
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
    let rad_ids = [94_u16, 16, 48, 3, 31];
    let dire_ids = [111_u16, 43, 30, 26, 37];

    for (fw, vh, strip_h) in [
        (2560_usize, 1440_usize, 116_usize),
        (1920_usize, 1080_usize, 87_usize),
    ] {
        let sx = fw as f32 / 2560.0;
        let sy = vh as f32 / 1440.0;
        let mut rgb = vec![16_u8; fw * strip_h * 3];

        let paint_pick_slot =
            |buf: &mut [u8], slot_x: f32, hid: u16, color: [u8; 3], paint_bottom_badge: bool| {
                let bar_x0 = (slot_x * sx).round() as usize;
                let bar_w = (143.0 * sx).round() as usize;
                let bar_h = (8.0 * sy).round().max(1.0) as usize;
                for py in 0..bar_h {
                    for px in bar_x0..(bar_x0 + bar_w).min(fw) {
                        let idx = (py * fw + px) * 3;
                        buf[idx..idx + 3].copy_from_slice(&color);
                    }
                }
                let card_y0 = (8.0 * sy).round() as usize;
                let card_h = (84.0 * sy).round().max(1.0) as usize;
                let hero_rgb = &atlas.heroes[&HeroId(hid)];
                for dy in 0..card_h {
                    let sy_src = (dy * atlas.hero_height) / card_h;
                    for dx in 0..bar_w {
                        let sx_src = (dx * atlas.hero_width) / bar_w;
                        let s = (sy_src * atlas.hero_width + sx_src) * 3;
                        let px = (bar_x0 + dx).min(fw - 1);
                        let py = (card_y0 + dy).min(strip_h - 1);
                        let d = (py * fw + px) * 3;
                        buf[d..d + 3].copy_from_slice(&hero_rgb[s..s + 3]);
                    }
                }
                if paint_bottom_badge {
                    let badge_y0 = card_y0 + (card_h * 22) / 36;
                    for py in badge_y0..(card_y0 + card_h).min(strip_h) {
                        for px in bar_x0..(bar_x0 + bar_w).min(fw) {
                            let idx = (py * fw + px) * 3;
                            buf[idx] = 175;
                            buf[idx + 1] = 105;
                            buf[idx + 2] = 42;
                        }
                    }
                }
            };

        for (i, &hid) in rad_ids.iter().enumerate() {
            paint_pick_slot(
                &mut rgb,
                280.0 + (i as f32) * 165.0,
                hid,
                player_colors[i],
                i < 2,
            );
        }
        for (i, &hid) in dire_ids.iter().enumerate() {
            paint_pick_slot(
                &mut rgb,
                1475.0 + (i as f32) * 165.0,
                hid,
                player_colors[5 + i],
                i == 0,
            );
        }

        let frames = VecDeque::from([
            RgbFrame::with_source_height(fw, strip_h, vh, rgb.clone()),
            RgbFrame::with_source_height(fw, strip_h, vh, rgb),
        ]);
        let mut adapter = VisionCaptureAdapter::new(QueueSource(frames), catalog.clone());
        let mut seen = Vec::new();
        for _ in 0..2 {
            seen.extend(adapter.poll_events().unwrap());
        }
        let picked_ids: Vec<HeroId> = seen
            .iter()
            .filter_map(|e| match e {
                DraftEvent::PickDetected { hero_id, .. } => Some(*hero_id),
                _ => None,
            })
            .collect();
        for expected in rad_ids.iter().chain(dire_ids.iter()) {
            assert!(
                picked_ids.contains(&HeroId(*expected)),
                "PickPhase at {fw}x{vh} missed hero #{expected} (got {picked_ids:?})"
            );
        }
        assert_eq!(picked_ids.len(), 10);
    }
}

#[test]
fn pickphase_ranked_2_2_1_blind_pick_waves_lock_all_picks_without_empty_slot_phantoms() {
    use crate::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, VisionCaptureAdapter, parse_hero_atlas,
    };
    use std::collections::VecDeque;
    use truesight_core::domain::Side;
    use truesight_core::ports::{DraftEvent, DraftEventSource};

    struct QueueSource(VecDeque<RgbFrame>);
    impl ScreenFrameSource for QueueSource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, truesight_core::ports::PortError> {
            Ok(self.0.pop_front())
        }
    }

    let atlas = parse_hero_atlas().expect("embedded hero atlas must load");
    let catalog = HeroVisionCatalog::from_embedded().expect("vision catalog must load");
    let (fw, vh, strip_h) = (2560_usize, 1440_usize, 116_usize);

    let paint_wave = |rad_picks: &[Option<u16>; 5], dire_picks: &[Option<u16>; 5]| -> RgbFrame {
        let mut rgb = vec![16_u8; fw * strip_h * 3];
        let colors = [
            [52, 118, 255],
            [102, 255, 192],
            [191, 0, 191],
            [243, 240, 11],
            [255, 107, 0],
        ];
        for (base_x, picks) in [(280_usize, rad_picks), (1475_usize, dire_picks)] {
            for (slot, maybe_hid) in picks.iter().enumerate() {
                let x0 = base_x + slot * 165;
                for py in 0..8 {
                    for px in x0..x0 + 143 {
                        let idx = (py * fw + px) * 3;
                        rgb[idx..idx + 3].copy_from_slice(&colors[slot]);
                    }
                }
                if let Some(hid) = maybe_hid {
                    let hero_rgb = &atlas.heroes[&HeroId(*hid)];
                    for dy in 0..84 {
                        let sy = (dy * atlas.hero_height) / 84;
                        for dx in 0..143 {
                            let sx = (dx * atlas.hero_width) / 143;
                            let s = (sy * atlas.hero_width + sx) * 3;
                            let d = ((8 + dy) * fw + (x0 + dx)) * 3;
                            rgb[d..d + 3].copy_from_slice(&hero_rgb[s..s + 3]);
                        }
                    }
                } else {
                    for py in 8..92 {
                        for px in x0..x0 + 143 {
                            let idx = (py * fw + px) * 3;
                            rgb[idx] = 24;
                            rgb[idx + 1] = 28;
                            rgb[idx + 2] = 36;
                        }
                    }
                }
            }
        }
        RgbFrame::with_source_height(fw, strip_h, vh, rgb)
    };

    // Wave 1 (2+2 blind picks), Wave 2 (4+4), Wave 3 (5+5).
    let w1 = paint_wave(
        &[Some(25), Some(29), None, None, None],
        &[Some(14), Some(26), None, None, None],
    );
    let w2 = paint_wave(
        &[Some(25), Some(29), Some(31), Some(48), None],
        &[Some(14), Some(26), Some(43), Some(37), None],
    );
    let w3 = paint_wave(
        &[Some(25), Some(29), Some(31), Some(48), Some(3)],
        &[Some(14), Some(26), Some(43), Some(37), Some(111)],
    );

    let frames = VecDeque::from([w1.clone(), w1, w2.clone(), w2, w3.clone(), w3]);
    let mut adapter = VisionCaptureAdapter::new(QueueSource(frames), catalog);

    let mut wave1_picks = Vec::new();
    for _ in 0..2 {
        for ev in adapter.poll_events().unwrap() {
            if let DraftEvent::PickDetected {
                side,
                slot,
                hero_id,
                ..
            } = ev
            {
                wave1_picks.push((side, slot, hero_id));
            }
        }
    }
    assert_eq!(
        wave1_picks.len(),
        4,
        "Wave 1 must lock exactly 2+2 picks with 0 empty-slot phantoms: {wave1_picks:?}"
    );
    assert!(wave1_picks.contains(&(Side::Allies, 0, HeroId(25))));
    assert!(wave1_picks.contains(&(Side::Allies, 1, HeroId(29))));
    assert!(wave1_picks.contains(&(Side::Enemies, 0, HeroId(14))));
    assert!(wave1_picks.contains(&(Side::Enemies, 1, HeroId(26))));

    let mut wave2_picks = Vec::new();
    for _ in 0..2 {
        for ev in adapter.poll_events().unwrap() {
            if let DraftEvent::PickDetected {
                side,
                slot,
                hero_id,
                ..
            } = ev
            {
                wave2_picks.push((side, slot, hero_id));
            }
        }
    }
    assert_eq!(
        wave2_picks.len(),
        4,
        "Wave 2 must add the 4 new picks cleanly: {wave2_picks:?}"
    );
    assert!(wave2_picks.contains(&(Side::Allies, 2, HeroId(31))));
    assert!(wave2_picks.contains(&(Side::Allies, 3, HeroId(48))));
    assert!(wave2_picks.contains(&(Side::Enemies, 2, HeroId(43))));
    assert!(wave2_picks.contains(&(Side::Enemies, 3, HeroId(37))));

    let mut wave3_picks = Vec::new();
    for _ in 0..2 {
        for ev in adapter.poll_events().unwrap() {
            if let DraftEvent::PickDetected {
                side,
                slot,
                hero_id,
                ..
            } = ev
            {
                wave3_picks.push((side, slot, hero_id));
            }
        }
    }
    assert_eq!(
        wave3_picks.len(),
        2,
        "Wave 3 must lock both last picks cleanly: {wave3_picks:?}"
    );
    assert!(wave3_picks.contains(&(Side::Allies, 4, HeroId(3))));
    assert!(wave3_picks.contains(&(Side::Enemies, 4, HeroId(111))));
}

#[test]
fn pickphase_ranked_reveal_sequence_and_shorter_cards_detect_spirit_breaker_and_muerta() {
    use crate::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, VisionCaptureAdapter, parse_hero_atlas,
    };
    use std::collections::VecDeque;
    use truesight_core::domain::Side;
    use truesight_core::ports::{DraftEvent, DraftEventSource};

    struct QueueSource(VecDeque<RgbFrame>);
    impl ScreenFrameSource for QueueSource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, truesight_core::ports::PortError> {
            Ok(self.0.pop_front())
        }
    }

    let atlas = parse_hero_atlas().expect("embedded hero atlas must load");
    let catalog = HeroVisionCatalog::from_embedded().expect("vision catalog must load");
    let rad_colors = [
        [52_u8, 118, 255],
        [102, 255, 192],
        [191, 0, 191],
        [243, 240, 11],
        [255, 107, 0],
    ];
    let dire_colors = [
        [254_u8, 134, 194],
        [161, 180, 71],
        [101, 217, 247],
        [0, 131, 33],
        [164, 105, 0],
    ];

    for (fw, vh, strip_h) in [
        (2560_usize, 1440_usize, 116_usize),
        (1920_usize, 1080_usize, 87_usize),
    ] {
        let sx = fw as f32 / 2560.0;
        let sy = vh as f32 / 1440.0;

        for (card_y_base, card_h_base, rad_base_x, dire_base_x, pad_base, card_w_base, label) in [
            (
                8.0_f32,
                84.0_f32,
                280_usize,
                1475_usize,
                0.0_f32,
                143.0_f32,
                "full_84px",
            ),
            (
                4.0_f32,
                56.0_f32,
                282_usize,
                1470_usize,
                12.0_f32,
                121.0_f32,
                "shorter_56px",
            ),
        ] {
            type SideRevealSpec<'a> = (&'a [Option<u16>; 5], usize, f32, [[u8; 3]; 5]);
            let paint_reveal_frame = |revealed: bool, glow_boost: i16| -> RgbFrame {
                let mut rgb = vec![16_u8; fw * strip_h * 3];
                let picks: [SideRevealSpec<'_>; 2] = [
                    (
                        &[Some(71), Some(25), None, None, None],
                        rad_base_x,
                        pad_base,
                        rad_colors,
                    ),
                    (
                        &[Some(138), Some(14), None, None, None],
                        dire_base_x,
                        pad_base,
                        dire_colors,
                    ),
                ];
                let card_y0 = (card_y_base * sy).round() as usize;
                let card_h = (card_h_base * sy).round().max(1.0) as usize;
                let card_w = (card_w_base * sx).round().max(1.0) as usize;
                let bar_w = (143.0 * sx).round().max(1.0) as usize;
                let bar_h = (card_y0.saturating_sub(0)).min((8.0 * sy).round().max(1.0) as usize);

                for (slot_picks, base_x, pad_x, colors) in picks {
                    for (slot, maybe_hid) in slot_picks.iter().enumerate() {
                        let bar_x0 = ((base_x as f32 + slot as f32 * 165.0) * sx).round() as usize;
                        for py in 0..bar_h {
                            for px in bar_x0..(bar_x0 + bar_w).min(fw) {
                                let idx = (py * fw + px) * 3;
                                rgb[idx..idx + 3].copy_from_slice(&colors[slot]);
                            }
                        }
                        let cx0 = (((base_x as f32 + slot as f32 * 165.0 + pad_x) * sx).round()
                            as usize)
                            .min(fw - 1);
                        if revealed && let Some(hid) = maybe_hid {
                            let hero_rgb = &atlas.heroes[&HeroId(*hid)];
                            for dy in 0..card_h {
                                let sy_src = (dy * atlas.hero_height) / card_h;
                                for dx in 0..card_w {
                                    let sx_src = (dx * atlas.hero_width) / card_w;
                                    let s = (sy_src * atlas.hero_width + sx_src) * 3;
                                    let d = ((card_y0 + dy).min(strip_h - 1) * fw
                                        + (cx0 + dx).min(fw - 1))
                                        * 3;
                                    for c in 0..3 {
                                        rgb[d + c] = (i16::from(hero_rgb[s + c]) + glow_boost)
                                            .clamp(0, 255)
                                            as u8;
                                    }
                                }
                            }
                        } else {
                            for py in card_y0..(card_y0 + card_h).min(strip_h) {
                                for px in cx0..(cx0 + card_w).min(fw) {
                                    let idx = (py * fw + px) * 3;
                                    rgb[idx] = 24;
                                    rgb[idx + 1] = 28;
                                    rgb[idx + 2] = 36;
                                }
                            }
                        }
                    }
                }
                RgbFrame::with_source_height(fw, strip_h, vh, rgb)
            };

            let f0_empty = paint_reveal_frame(false, 0);
            let f1_flash = paint_reveal_frame(true, 34);
            let f2_settle_a = paint_reveal_frame(true, 10);
            let f3_settle_b = paint_reveal_frame(true, 0);

            let frames = VecDeque::from([f0_empty, f1_flash, f2_settle_a, f3_settle_b]);
            let mut adapter = VisionCaptureAdapter::new(QueueSource(frames), catalog.clone());

            let ev0 = adapter.poll_events().unwrap();
            assert!(
                ev0.is_empty(),
                "{fw}x{vh} {label}: empty PickPhase slots must emit 0 picks, got {ev0:?}"
            );

            let mut locked = Vec::new();
            for _ in 0..3 {
                for ev in adapter.poll_events().unwrap() {
                    if let DraftEvent::PickDetected {
                        side,
                        slot,
                        hero_id,
                        ..
                    } = ev
                    {
                        locked.push((side, slot, hero_id));
                    }
                }
            }
            assert_eq!(
                locked.len(),
                4,
                "{fw}x{vh} {label}: first reveal wave must lock exactly 4 heroes without empty-slot phantoms: {locked:?}"
            );
            assert!(locked.contains(&(Side::Allies, 0, HeroId(71)))); // Spirit Breaker
            assert!(locked.contains(&(Side::Allies, 1, HeroId(25)))); // Lina
            assert!(locked.contains(&(Side::Enemies, 0, HeroId(138)))); // Muerta
            assert!(locked.contains(&(Side::Enemies, 1, HeroId(14)))); // Pudge
        }
    }
}

#[test]
fn pickphase_ranked_medal_banner_and_slanted_cards_detect_luna_last_pick_without_phantoms() {
    use crate::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, VisionCaptureAdapter,
        compute_pickphase_topbar_slot_rects, parse_ppm_p6, pickphase_upper_core_rect,
    };
    use std::collections::VecDeque;
    use truesight_core::domain::Side;
    use truesight_core::ports::{DraftEvent, DraftEventSource};

    let (rad_2k, dire_2k) = compute_pickphase_topbar_slot_rects(2560, 1440);
    let core_2k = pickphase_upper_core_rect(rad_2k[0]);
    assert_eq!(rad_2k[0].x, 292, "Radiant slot 0 must align at +12px");
    assert_eq!(rad_2k[0].width, 126, "PickPhase width must cover 126px");
    assert_eq!(dire_2k[0].x, 1477, "Dire slot 0 must align at +2px");
    assert_eq!(core_2k.height, 50, "Upper core must preserve 22/36 of 82px");

    struct QueueSource(VecDeque<RgbFrame>);
    impl ScreenFrameSource for QueueSource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, truesight_core::ports::PortError> {
            Ok(self.0.pop_front())
        }
    }

    let load_ranked_strip = |ppm: &[u8]| -> RgbFrame {
        let strip = parse_ppm_p6(ppm).expect("anonymized Ranked 2-2-1 topbar PPM must decode");
        assert_eq!((strip.width, strip.height), (1279, 47));
        RgbFrame::with_source_height(strip.width, strip.height, 722, strip.rgb)
    };

    // Anonymized top-bar-only captures (y = 0..47, no player names) from the live Ranked 2-2-1
    // session where the previous 118px (+18/+8) PickPhase crop missed Luna (#48) on Wave 3.
    let w1 = load_ranked_strip(include_bytes!("../../../tests/fixtures/ranked_221_w1.ppm"));
    let w2 = load_ranked_strip(include_bytes!("../../../tests/fixtures/ranked_221_w2.ppm"));
    let w3 = load_ranked_strip(include_bytes!("../../../tests/fixtures/ranked_221_w3.ppm"));

    let catalog = HeroVisionCatalog::from_embedded().expect("vision catalog must load");
    let frames = VecDeque::from([w1.clone(), w1, w2.clone(), w2, w3.clone(), w3]);
    let mut adapter = VisionCaptureAdapter::new(QueueSource(frames), catalog);

    let poll_two_frames_sorted = |ad: &mut VisionCaptureAdapter<QueueSource>| {
        let mut wave = Vec::new();
        for _ in 0..2 {
            for ev in ad.poll_events().unwrap() {
                if let DraftEvent::PickDetected {
                    side,
                    slot,
                    hero_id,
                    ..
                } = ev
                {
                    wave.push((side, slot, hero_id));
                }
            }
        }
        wave.sort_by_key(|(side, slot, id)| (*side as u8, *slot, id.0));
        wave
    };

    assert_eq!(
        poll_two_frames_sorted(&mut adapter),
        vec![
            (Side::Enemies, 1, HeroId(72)),
            (Side::Enemies, 4, HeroId(5)),
        ],
        "Wave 1 must emit exactly the 2 Dire picks with 0 empty-slot phantoms"
    );

    assert_eq!(
        poll_two_frames_sorted(&mut adapter),
        vec![
            (Side::Allies, 0, HeroId(104)),
            (Side::Allies, 1, HeroId(30)),
            (Side::Allies, 2, HeroId(87)),
            (Side::Allies, 4, HeroId(35)),
            (Side::Enemies, 2, HeroId(57)),
            (Side::Enemies, 3, HeroId(41)),
        ],
        "Wave 2 must emit exact 6 new picks without prematching open Radiant slot 3 or Dire slot 0"
    );

    assert_eq!(
        poll_two_frames_sorted(&mut adapter),
        vec![
            (Side::Allies, 3, HeroId(48)),
            (Side::Enemies, 0, HeroId(21)),
        ],
        "Wave 3 must lock last-pick Luna (#48) in Radiant slot 3 and Windranger (#21) in Dire slot 0"
    );
}

struct RepeatedFrameSource(crate::vision::RgbFrame);

impl crate::vision::ScreenFrameSource for RepeatedFrameSource {
    fn capture_frame(
        &mut self,
    ) -> Result<Option<crate::vision::RgbFrame>, truesight_core::ports::PortError> {
        Ok(Some(self.0.clone()))
    }
}

/// Polls the same frame twice (the initial-confirmation window) and returns sorted picks.
fn detect_picks_in_static_frame(
    frame: crate::vision::RgbFrame,
) -> Vec<(truesight_core::domain::Side, usize, HeroId)> {
    use crate::vision::{HeroVisionCatalog, VisionCaptureAdapter};
    use truesight_core::ports::{DraftEvent, DraftEventSource};

    let catalog = HeroVisionCatalog::from_embedded().expect("vision catalog must load");
    let mut adapter = VisionCaptureAdapter::new(RepeatedFrameSource(frame), catalog);
    let mut picks = Vec::new();
    for _ in 0..2 {
        for event in adapter.poll_events().expect("static frame must poll") {
            if let DraftEvent::PickDetected {
                side,
                slot,
                hero_id,
                ..
            } = event
            {
                picks.push((side, slot, hero_id));
            }
        }
    }
    picks.sort_by_key(|(side, slot, id)| (*side as u8, *slot, id.0));
    picks
}

#[test]
fn pickphase_real_strategy_time_topbar_detects_skywrath_mage() {
    use crate::vision::{RgbFrame, parse_ppm_p6};
    use truesight_core::domain::Side;

    // Anonymized top-bar-only capture (y = 0..47, no player names) of a live Strategy Time where
    // Skywrath Mage (#101, Radiant slot 3) was never detected.
    let strip = parse_ppm_p6(include_bytes!(
        "../../../tests/fixtures/strategy_time_skywrath.ppm"
    ))
    .expect("Strategy Time topbar PPM must decode");
    let frame = RgbFrame::with_source_height(strip.width, strip.height, 722, strip.rgb);

    assert_eq!(
        detect_picks_in_static_frame(frame),
        vec![
            (Side::Allies, 0, HeroId(31)),
            (Side::Allies, 1, HeroId(90)),
            (Side::Allies, 2, HeroId(136)),
            (Side::Allies, 3, HeroId(101)),
            (Side::Allies, 4, HeroId(18)),
            (Side::Enemies, 0, HeroId(46)),
            (Side::Enemies, 1, HeroId(84)),
            (Side::Enemies, 2, HeroId(14)),
            (Side::Enemies, 3, HeroId(26)),
            (Side::Enemies, 4, HeroId(81)),
        ]
    );
}

#[test]
fn pickphase_hud_framing_detects_every_embedded_portrait() {
    use crate::hero_alt_atlas::parse_hero_alt_atlas;
    use crate::vision::{RgbFrame, compute_pickphase_topbar_slot_rects, parse_hero_atlas};

    const FRAME_W: usize = 2560;
    const STRIP_H: usize = 116;
    // Dota 2 draws each card portrait at 157x88 from y = 8, starting left of the slot rect; the
    // slanted card borders hide both sides.
    const CARD_W: usize = 157;
    const CARD_H: usize = 88;
    const CARD_Y: usize = 8;
    const BADGE_RGB: [u8; 3] = [95, 45, 80];

    let atlas = parse_hero_atlas().expect("base atlas must load");
    let (src_w, src_h) = (atlas.hero_width, atlas.hero_height);
    let mut portraits: Vec<_> = atlas.heroes.into_iter().collect();
    portraits.extend(parse_hero_alt_atlas().expect("alt atlas must load").entries);
    portraits.sort_by_key(|(id, _)| id.0);

    // Spread variants of the same hero across different frames: a draft never repeats a hero.
    let frame_count = portraits.len().div_ceil(10);
    let (radiant, dire) = compute_pickphase_topbar_slot_rects(FRAME_W, 1440);
    let mut missed = Vec::new();
    for start in 0..frame_count {
        let mut rgb = vec![0_u8; FRAME_W * STRIP_H * 3];
        let mut expected = Vec::new();
        let frame_portraits = portraits.iter().skip(start).step_by(frame_count);
        for ((hero_id, portrait), (slot, rect)) in
            frame_portraits.zip(radiant.iter().chain(&dire).enumerate())
        {
            let card_x = rect.x - if slot < 5 { 14 } else { 17 };
            for y in 0..CARD_H {
                for x in 0..CARD_W {
                    let src = ((y * src_h / CARD_H) * src_w + x * src_w / CARD_W) * 3;
                    let dst = ((CARD_Y + y) * FRAME_W + card_x + x) * 3;
                    // Hero-level emblem over the bottom-right corner (Immortal-tier purple/red).
                    let on_badge = (100..140).contains(&x) && y >= 46;
                    let pixel = if on_badge {
                        &BADGE_RGB
                    } else {
                        &portrait[src..src + 3]
                    };
                    rgb[dst..dst + 3].copy_from_slice(pixel);
                }
            }
            expected.push((slot, *hero_id));
        }
        let picks =
            detect_picks_in_static_frame(RgbFrame::with_source_height(FRAME_W, STRIP_H, 1440, rgb));
        let detected: Vec<_> = picks
            .into_iter()
            .map(|(side, slot, id)| (slot + 5 * side as usize, id))
            .collect();
        missed.extend(expected.into_iter().filter(|pick| !detected.contains(pick)));
    }
    assert_eq!(
        missed,
        vec![],
        "every portrait must match in real HUD framing"
    );
}
