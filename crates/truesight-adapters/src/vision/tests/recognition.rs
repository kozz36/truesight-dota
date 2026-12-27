//! Recognition basics: matching, empty slots, noise and side mapping.

use truesight_core::domain::{HeroId, Role, Side};
use truesight_core::ports::{DraftEvent, DraftEventSource};

#[test]
fn vision_capture_adapter_recognizes_topbar_10_slots_and_maps_radiant_dire_sides() {
    use crate::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, VisionCaptureAdapter,
        compute_topbar_slot_rects, parse_hero_atlas,
    };
    use truesight_core::domain::Faction;

    struct MockFrameSource {
        frames: std::collections::VecDeque<Option<RgbFrame>>,
    }
    impl ScreenFrameSource for MockFrameSource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, truesight_core::ports::PortError> {
            Ok(self.frames.pop_front().flatten())
        }
    }

    fn paint_hero_into_frame(
        frame: &mut [u8],
        frame_w: usize,
        rect: crate::vision::TopBarSlotRect,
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

    // Frame 1: 1920x1080 with Radiant slots 0 (Anti-Mage=1), 2 (Magnus=97) and Dire slot 0 (Medusa=94), rest dark
    let (w1, h1) = (1920usize, 1080usize);
    let mut rgb1 = vec![0u8; w1 * h1 * 3];
    let (rad_r1, dire_r1) = compute_topbar_slot_rects(w1, h1);
    paint_hero_into_frame(
        &mut rgb1,
        w1,
        rad_r1[0],
        &atlas.heroes[&HeroId(1)],
        atlas.hero_width,
        atlas.hero_height,
    );
    paint_hero_into_frame(
        &mut rgb1,
        w1,
        rad_r1[2],
        &atlas.heroes[&HeroId(97)],
        atlas.hero_width,
        atlas.hero_height,
    );
    paint_hero_into_frame(
        &mut rgb1,
        w1,
        dire_r1[0],
        &atlas.heroes[&HeroId(94)],
        atlas.hero_width,
        atlas.hero_height,
    );

    // Frame 2: 2560x1440 scaled frame adding Dire slot 1 (Storm Spirit=17) while local player is Dire
    let (w2, h2) = (2560usize, 1440usize);
    let mut rgb2 = vec![0u8; w2 * h2 * 3];
    let (rad_r2, dire_r2) = compute_topbar_slot_rects(w2, h2);
    paint_hero_into_frame(
        &mut rgb2,
        w2,
        rad_r2[0],
        &atlas.heroes[&HeroId(1)],
        atlas.hero_width,
        atlas.hero_height,
    );
    paint_hero_into_frame(
        &mut rgb2,
        w2,
        rad_r2[2],
        &atlas.heroes[&HeroId(97)],
        atlas.hero_width,
        atlas.hero_height,
    );
    paint_hero_into_frame(
        &mut rgb2,
        w2,
        dire_r2[0],
        &atlas.heroes[&HeroId(94)],
        atlas.hero_width,
        atlas.hero_height,
    );
    paint_hero_into_frame(
        &mut rgb2,
        w2,
        dire_r2[1],
        &atlas.heroes[&HeroId(17)],
        atlas.hero_width,
        atlas.hero_height,
    );

    let source = MockFrameSource {
        frames: std::collections::VecDeque::from([
            Some(RgbFrame {
                width: w1,
                height: h1,
                source_height: None,
                capture_strip_rect: None,
                rgb: rgb1,
            }),
            Some(RgbFrame {
                width: w2,
                height: h2,
                source_height: None,
                capture_strip_rect: None,
                rgb: rgb2,
            }),
        ]),
    };

    let mut adapter = VisionCaptureAdapter::new(source, catalog);
    adapter.set_ally_faction(Faction::Radiant);
    let evs1 = adapter.poll_events().unwrap();
    assert_eq!(
        evs1.len(),
        3,
        "Frame 1 must detect 3 picked heroes and ignore 7 dark slots"
    );
    assert!(evs1.contains(&DraftEvent::PickDetected {
        side: Side::Allies,
        slot: 0,
        hero_id: HeroId(1),
        role: Some(Role::Carry),
    }));
    assert!(evs1.contains(&DraftEvent::PickDetected {
        side: Side::Allies,
        slot: 2,
        hero_id: HeroId(97),
        role: Some(Role::Offlane),
    }));
    assert!(evs1.contains(&DraftEvent::PickDetected {
        side: Side::Enemies,
        slot: 0,
        hero_id: HeroId(94),
        role: Some(Role::Carry),
    }));

    // Switch ally faction to Dire: Dire slots become Side::Allies, Radiant slots become Side::Enemies
    adapter.set_ally_faction(Faction::Dire);
    let evs2 = adapter.poll_events().unwrap();
    assert!(evs2.contains(&DraftEvent::PickDetected {
        side: Side::Allies,
        slot: 1,
        hero_id: HeroId(17),
        role: Some(Role::Mid),
    }));
    assert!(evs2.contains(&DraftEvent::PickDetected {
        side: Side::Enemies,
        slot: 0,
        hero_id: HeroId(1),
        role: Some(Role::Carry),
    }));
}

#[test]
fn vision_catalog_matches_pickphase_upper_crop_and_rejects_flat_medal_slots() {
    use crate::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, VisionCaptureAdapter,
        compute_ingame_topbar_slot_rects, compute_pickphase_topbar_slot_rects, parse_hero_atlas,
    };
    use std::collections::VecDeque;

    struct QueueSource(VecDeque<RgbFrame>);
    impl ScreenFrameSource for QueueSource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, truesight_core::ports::PortError> {
            Ok(self.0.pop_front())
        }
    }

    let atlas = parse_hero_atlas().expect("embedded hero atlas must load");
    let catalog = HeroVisionCatalog::from_embedded().expect("vision catalog must load");

    let frame_w = 2560_usize;
    let frame_h = 96_usize;
    let virtual_h = 1440_usize;

    let (rad_pick, dire_pick) = compute_pickphase_topbar_slot_rects(frame_w, virtual_h);
    let (_rad_game, _dire_game) = compute_ingame_topbar_slot_rects(frame_w, virtual_h);

    let mut pick_rgb = vec![18_u8; frame_w * frame_h * 3];

    // Paint flat gray slots + small silver badge in center columns for R0 and D0
    for rect in [rad_pick[0], dire_pick[0]] {
        for py in rect.y..rect.y + rect.height {
            for px in rect.x..rect.x + rect.width {
                let idx = (py * frame_w + px) * 3;
                pick_rgb[idx] = 68;
                pick_rgb[idx + 1] = 72;
                pick_rgb[idx + 2] = 78;
            }
        }
        for py in rect.y + 4..rect.y + 14 {
            for px in rect.x + rect.width / 2 - 10..rect.x + rect.width / 2 + 10 {
                let idx = (py * frame_w + px) * 3;
                pick_rgb[idx] = 190;
                pick_rgb[idx + 1] = 195;
                pick_rgb[idx + 2] = 200;
            }
        }
    }

    let paint_upper = |buf: &mut [u8], rect: crate::vision::TopBarSlotRect, hid: u16| {
        let hero_rgb = &atlas.heroes[&HeroId(hid)];
        let src_x0 = 4_usize;
        let src_w = atlas.hero_width - 8;
        let src_y0 = 2_usize;
        let src_h = 22_usize;
        for dy in 0..rect.height {
            let sy = src_y0 + (dy * src_h) / rect.height;
            for dx in 0..rect.width {
                let sx = src_x0 + (dx * src_w) / rect.width;
                let src_idx = (sy * atlas.hero_width + sx) * 3;
                let dst_idx = ((rect.y + dy) * frame_w + (rect.x + dx)) * 3;
                buf[dst_idx..dst_idx + 3].copy_from_slice(&hero_rgb[src_idx..src_idx + 3]);
            }
        }
    };

    let expected_rad = [(1, 60_u16), (2, 27), (3, 64), (4, 128)];
    let expected_dire = [(1, 47_u16), (2, 100), (3, 38), (4, 56)];
    for &(slot, hid) in &expected_rad {
        paint_upper(&mut pick_rgb, rad_pick[slot], hid);
    }
    for &(slot, hid) in &expected_dire {
        paint_upper(&mut pick_rgb, dire_pick[slot], hid);
    }

    let source = QueueSource(VecDeque::from([RgbFrame {
        width: frame_w,
        height: frame_h,
        source_height: None,
        capture_strip_rect: None,
        rgb: pick_rgb,
    }]));
    let mut adapter = VisionCaptureAdapter::new(source, catalog);
    let events = adapter.poll_events().unwrap();
    assert_eq!(
        events.len(),
        8,
        "Expected 8 picks and 0 empty medal slots: {events:?}"
    );

    for &(slot, hid) in &expected_rad {
        assert!(
            events.iter().any(|ev| matches!(
                ev,
                DraftEvent::PickDetected {
                    side: Side::Allies,
                    slot: s,
                    hero_id,
                    ..
                } if *s == slot && *hero_id == HeroId(hid)
            )),
            "Missing Radiant pick slot {slot} hero {hid} in {events:?}"
        );
    }
    for &(slot, hid) in &expected_dire {
        assert!(
            events.iter().any(|ev| matches!(
                ev,
                DraftEvent::PickDetected {
                    side: Side::Enemies,
                    slot: s,
                    hero_id,
                    ..
                } if *s == slot && *hero_id == HeroId(hid)
            )),
            "Missing Dire pick slot {slot} hero {hid} in {events:?}"
        );
    }
}

#[test]
fn vision_guard_rejects_non_dota_wm_class_single_slot_noise_and_dead_hero_overwrites() {
    use crate::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, VisionCaptureAdapter,
        compute_ingame_topbar_slot_rects, is_dota2_xprop_output, parse_hero_atlas,
    };
    use std::collections::VecDeque;

    // 1. Strict WM_CLASS window validation (rejects browser/terminal titled "Dota 2" and hidden windows)
    assert!(!is_dota2_xprop_output(
        "WM_CLASS(STRING) = \"navigator\", \"Firefox\"\nWM_NAME(STRING) = \"Dota 2\"\n_NET_WM_STATE(ATOM) = _NET_WM_STATE_FOCUSED\n"
    ));
    assert!(!is_dota2_xprop_output(
        "WM_CLASS(STRING) = \"dota2\", \"dota2\"\n_NET_WM_STATE(ATOM) = _NET_WM_STATE_HIDDEN\n"
    ));
    assert!(is_dota2_xprop_output(
        "WM_CLASS(STRING) = \"dota2\", \"dota2\"\n_NET_WM_STATE(ATOM) = _NET_WM_STATE_FULLSCREEN\n"
    ));

    struct QueueSource(VecDeque<RgbFrame>);
    impl ScreenFrameSource for QueueSource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, truesight_core::ports::PortError> {
            Ok(self.0.pop_front())
        }
    }

    let atlas = parse_hero_atlas().expect("embedded hero atlas must load");
    let catalog = HeroVisionCatalog::from_embedded().expect("vision catalog must load");
    let frame_w = 2560_usize;
    let frame_h = 96_usize;
    let virtual_h = 1440_usize;
    let (rad_game, _) = compute_ingame_topbar_slot_rects(frame_w, virtual_h);

    let paint_ingame =
        |buf: &mut [u8], rect: crate::vision::TopBarSlotRect, hid: u16, chroma_scale: f32| {
            let hero_rgb = &atlas.heroes[&HeroId(hid)];
            let src_x0 = 4_usize;
            let src_w = atlas.hero_width - 8;
            let src_y0 = 2_usize;
            let src_h = atlas.hero_height - 4;
            for dy in 0..rect.height {
                let sy = src_y0 + (dy * src_h) / rect.height;
                for dx in 0..rect.width {
                    let sx = src_x0 + (dx * src_w) / rect.width;
                    let src_idx = (sy * atlas.hero_width + sx) * 3;
                    let r = f32::from(hero_rgb[src_idx]);
                    let g = f32::from(hero_rgb[src_idx + 1]);
                    let b = f32::from(hero_rgb[src_idx + 2]);
                    let luma = (r + g + b) / 3.0;
                    let dst_idx = ((rect.y + dy) * frame_w + (rect.x + dx)) * 3;
                    buf[dst_idx] = (luma + (r - luma) * chroma_scale).clamp(0.0, 255.0) as u8;
                    buf[dst_idx + 1] = (luma + (g - luma) * chroma_scale).clamp(0.0, 255.0) as u8;
                    buf[dst_idx + 2] = (luma + (b - luma) * chroma_scale).clamp(0.0, 255.0) as u8;
                }
            }
        };

    // 2. Single-slot noise frame (menu banner / partial splash) must be ignored (< 2 slots quorum)
    let mut single_slot_rgb = vec![14_u8; frame_w * frame_h * 3];
    paint_ingame(&mut single_slot_rgb, rad_game[0], 67, 1.0);

    // 3. Valid multi-slot frame locks Spectre (67) in slot 0 and Snapfire (128) in slot 4
    let mut valid_rgb = vec![14_u8; frame_w * frame_h * 3];
    paint_ingame(&mut valid_rgb, rad_game[0], 67, 1.0);
    paint_ingame(&mut valid_rgb, rad_game[4], 128, 1.0);

    // 4. Dead-hero grayscale/desaturated overwrite attempt in slot 4 (Silencer=75 at low chroma)
    let mut dead_overwrite_rgb = valid_rgb.clone();
    paint_ingame(&mut dead_overwrite_rgb, rad_game[4], 75, 0.15);

    // 5 & 6. Genuine full-color swap in already-filled slot 4 (75 at full color) requires 2 consecutive frames
    let mut swap_rgb = valid_rgb.clone();
    paint_ingame(&mut swap_rgb, rad_game[4], 75, 1.0);

    let source = QueueSource(VecDeque::from([
        RgbFrame {
            width: frame_w,
            height: frame_h,
            source_height: None,
            capture_strip_rect: None,
            rgb: single_slot_rgb,
        },
        RgbFrame {
            width: frame_w,
            height: frame_h,
            source_height: None,
            capture_strip_rect: None,
            rgb: valid_rgb,
        },
        RgbFrame {
            width: frame_w,
            height: frame_h,
            source_height: None,
            capture_strip_rect: None,
            rgb: dead_overwrite_rgb,
        },
        RgbFrame {
            width: frame_w,
            height: frame_h,
            source_height: None,
            capture_strip_rect: None,
            rgb: swap_rgb.clone(),
        },
        RgbFrame {
            width: frame_w,
            height: frame_h,
            source_height: None,
            capture_strip_rect: None,
            rgb: swap_rgb,
        },
    ]));

    let mut adapter = VisionCaptureAdapter::new(source, catalog);

    let ev_single = adapter.poll_events().unwrap();
    assert!(
        ev_single.is_empty(),
        "Single matched slot (< 2 quorum) must emit 0 events, got {ev_single:?}"
    );

    let ev_valid = adapter.poll_events().unwrap();
    assert_eq!(
        ev_valid.len(),
        2,
        "Valid 2-slot frame must emit both heroes: {ev_valid:?}"
    );

    let ev_dead = adapter.poll_events().unwrap();
    assert!(
        ev_dead.is_empty(),
        "Desaturated/dead portrait must not overwrite locked Snapfire(128): {ev_dead:?}"
    );

    let ev_swap_1 = adapter.poll_events().unwrap();
    assert!(
        ev_swap_1.is_empty(),
        "First frame of full-color overwrite must require 2-frame confirmation: {ev_swap_1:?}"
    );

    let ev_swap_2 = adapter.poll_events().unwrap();
    assert_eq!(
        ev_swap_2,
        vec![DraftEvent::PickDetected {
            side: Side::Allies,
            slot: 4,
            hero_id: HeroId(75),
            role: Some(Role::HardSupport),
        }],
        "Second consecutive full-color frame must confirm slot overwrite to HeroId(75)"
    );
}

#[test]
fn vision_rejects_empty_pickphase_slots_and_dark_gradient_bars_that_matched_dark_heroes() {
    use crate::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, VisionCaptureAdapter,
        compute_ingame_topbar_slot_rects, compute_pickphase_topbar_slot_rects,
        compute_topbar_slot_rects, parse_hero_atlas,
    };
    use std::collections::VecDeque;

    struct QueueSource(VecDeque<RgbFrame>);
    impl ScreenFrameSource for QueueSource {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, truesight_core::ports::PortError> {
            Ok(self.0.pop_front())
        }
    }

    let atlas = parse_hero_atlas().expect("embedded hero atlas must load");
    let catalog = HeroVisionCatalog::from_embedded().expect("vision catalog must load");

    // 1. Dark-slate / teal UI gradient frame (resembles match-start Hero Selection / client chrome
    // that previously false-matched Shadow Fiend(11), Terrorblade(109), Largo(155), Abaddon(102))
    let (w1, h1) = (1429_usize, 389_usize);
    let vh1 = (w1 * 9) / 16;
    let mut dark_gradient = vec![0_u8; w1 * h1 * 3];
    for y in 0..h1 {
        let t = (y as f32) / (h1 as f32);
        for x in 0..w1 {
            let xt = ((x % 165) as f32) / 165.0;
            let idx = (y * w1 + x) * 3;
            dark_gradient[idx] = (14.0 + xt * 8.0 + t * 6.0) as u8;
            dark_gradient[idx + 1] = (24.0 + xt * 10.0 + t * 8.0) as u8;
            dark_gradient[idx + 2] = (34.0 + xt * 12.0 + t * 10.0) as u8;
        }
    }

    // 2. Empty PickPhase slots painted at 1280x720 with realistic dark hero-card slate/cyan-tinted
    // borders (mimicking unpicked PickPhase cards where outer_sat ~ 16-24 and outer_var ~ 8-12)
    let (w2, h2) = (1280_usize, 720_usize);
    let mut empty_pick = vec![15_u8; w2 * h2 * 3];
    let (rad_pick, dire_pick) = compute_pickphase_topbar_slot_rects(w2, h2);
    for rect in rad_pick.iter().chain(dire_pick.iter()) {
        for dy in 0..rect.height {
            for dx in 0..rect.width {
                let border = dy < 3 || dy + 3 >= rect.height || dx < 4 || dx + 4 >= rect.width;
                let idx = ((rect.y + dy) * w2 + (rect.x + dx)) * 3;
                if border {
                    empty_pick[idx] = 32;
                    empty_pick[idx + 1] = 48;
                    empty_pick[idx + 2] = 66;
                } else {
                    empty_pick[idx] = 18;
                    empty_pick[idx + 1] = 28;
                    empty_pick[idx + 2] = 42;
                }
            }
        }
    }

    // 3. Grayscale high-contrast text/button boxes across all 10 SyntheticExact & InGame slots
    // (passes high outer_var, fails saturation gate once broken `&&` logic is fixed)
    let (w3, h3) = (1920_usize, 1080_usize);
    let mut gray_ui = vec![0_u8; w3 * h3 * 3];
    let (rad_syn, dire_syn) = compute_topbar_slot_rects(w3, h3);
    for rect in rad_syn.iter().chain(dire_syn.iter()) {
        for dy in 0..rect.height {
            let v = if (dy / 4) % 2 == 0 { 52 } else { 20 };
            for dx in 0..rect.width {
                let idx = ((rect.y + dy) * w3 + (rect.x + dx)) * 3;
                gray_ui[idx] = v;
                gray_ui[idx + 1] = v;
                gray_ui[idx + 2] = v;
            }
        }
    }

    // 4. Positive control at 1280x720 InGame with Queen of Pain (39, lowest outer_var=8..10) + Axe (2)
    let (w4, h4) = (1280_usize, 720_usize);
    let mut valid_ingame_1280 = vec![12_u8; w4 * h4 * 3];
    let (rad_game, dire_game) = compute_ingame_topbar_slot_rects(w4, h4);
    for (rect, hid) in [(rad_game[0], 39_u16), (dire_game[0], 2_u16)] {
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
                let di = ((rect.y + dy) * w4 + (rect.x + dx)) * 3;
                valid_ingame_1280[di..di + 3].copy_from_slice(&hero_rgb[si..si + 3]);
            }
        }
    }
    let _ = vh1;

    let source = QueueSource(VecDeque::from([
        RgbFrame {
            width: w1,
            height: h1,
            source_height: None,
            capture_strip_rect: None,
            rgb: dark_gradient,
        },
        RgbFrame {
            width: w2,
            height: h2,
            source_height: None,
            capture_strip_rect: None,
            rgb: empty_pick,
        },
        RgbFrame {
            width: w3,
            height: h3,
            source_height: None,
            capture_strip_rect: None,
            rgb: gray_ui,
        },
        RgbFrame {
            width: w4,
            height: h4,
            source_height: None,
            capture_strip_rect: None,
            rgb: valid_ingame_1280,
        },
    ]));
    let mut adapter = VisionCaptureAdapter::new(source, catalog);

    let ev1 = adapter.poll_events().unwrap();
    assert!(
        ev1.is_empty(),
        "Dark gradient top-bar must emit 0 picks, got {ev1:?}"
    );

    let ev2 = adapter.poll_events().unwrap();
    assert!(
        ev2.is_empty(),
        "Empty PickPhase slate slots must emit 0 picks, got {ev2:?}"
    );

    let ev3 = adapter.poll_events().unwrap();
    assert!(
        ev3.is_empty(),
        "Grayscale high-contrast UI boxes must emit 0 picks, got {ev3:?}"
    );

    let ev4 = adapter.poll_events().unwrap();
    assert_eq!(
        ev4.len(),
        2,
        "Valid InGame 1280x720 QoP + Axe frame must still detect both: {ev4:?}"
    );
}

#[test]
fn vision_recalls_dark_low_contrast_heroes_and_rejects_empty_slots_across_resolutions() {
    use crate::vision::{
        HeroVisionCatalog, RgbFrame, ScreenFrameSource, TopBarSlotRect, VisionCaptureAdapter,
        VisionCaptureMode, compute_ingame_topbar_slot_rects, compute_pickphase_topbar_slot_rects,
        parse_hero_atlas,
    };
    use truesight_core::domain::Faction;

    struct SingleFrame(Option<RgbFrame>);
    impl ScreenFrameSource for SingleFrame {
        fn capture_frame(&mut self) -> Result<Option<RgbFrame>, truesight_core::ports::PortError> {
            Ok(self.0.take())
        }
    }

    fn paint_slot_crop(
        frame: &mut [u8],
        frame_w: usize,
        rect: TopBarSlotRect,
        src_rgb: &[u8],
        src_w: usize,
        crop: TopBarSlotRect,
    ) {
        for dy in 0..rect.height {
            let sy = crop.y + (dy * crop.height) / rect.height;
            for dx in 0..rect.width {
                let sx = crop.x + (dx * crop.width) / rect.width;
                let s = (sy * src_w + sx) * 3;
                let d = ((rect.y + dy) * frame_w + (rect.x + dx)) * 3;
                frame[d..d + 3].copy_from_slice(&src_rgb[s..s + 3]);
            }
        }
    }

    let atlas = parse_hero_atlas().expect("base atlas must load");
    let catalog = HeroVisionCatalog::from_embedded().expect("vision catalog must load");
    let full_crop = TopBarSlotRect {
        x: 0,
        y: 0,
        width: atlas.hero_width,
        height: atlas.hero_height,
    };
    let upper_crop = TopBarSlotRect {
        x: 4,
        y: 2,
        width: atlas.hero_width - 8,
        height: 22,
    };
    let inner_crop = TopBarSlotRect {
        x: 4,
        y: 2,
        width: atlas.hero_width - 8,
        height: atlas.hero_height - 4,
    };

    // Dark/low-contrast trio from #25 paired with negative-control empty slate slots in R3..R4 and D1..D4.
    let targets = [
        (0usize, HeroId(11), Role::Carry),    // Shadow Fiend
        (1usize, HeroId(102), Role::Mid),     // Abaddon
        (2usize, HeroId(109), Role::Offlane), // Terrorblade
    ];

    let configs = [
        (1280usize, 720usize, true, upper_crop),
        (1280usize, 720usize, true, full_crop),
        (1920usize, 1080usize, true, upper_crop),
        (1920usize, 1080usize, true, full_crop),
        (1280usize, 720usize, false, inner_crop),
        (1280usize, 720usize, false, full_crop),
        (1920usize, 1080usize, false, inner_crop),
        (1920usize, 1080usize, false, full_crop),
        (2560usize, 1440usize, false, full_crop),
    ];

    let mut failures = Vec::new();
    for (w, h, is_pickphase, crop) in configs {
        let fh = 160usize;
        let (rad_r, dire_r) = if is_pickphase {
            compute_pickphase_topbar_slot_rects(w, h)
        } else {
            compute_ingame_topbar_slot_rects(w, h)
        };
        let mut rgb = vec![15u8; w * fh * 3];
        // Paint empty-card dark cyan-slate negative controls in R3..R4 & D1..D4.
        for rect in rad_r[3..].iter().chain(dire_r[1..].iter()) {
            for dy in 0..rect.height {
                for dx in 0..rect.width {
                    let border = dy < 3 || dy + 3 >= rect.height || dx < 4 || dx + 4 >= rect.width;
                    let idx = ((rect.y + dy) * w + (rect.x + dx)) * 3;
                    rgb[idx..idx + 3].copy_from_slice(&if border {
                        [32, 48, 66]
                    } else {
                        [18, 28, 42]
                    });
                }
            }
        }
        for (slot, hid, _) in targets {
            paint_slot_crop(
                &mut rgb,
                w,
                rad_r[slot],
                &atlas.heroes[&hid],
                atlas.hero_width,
                crop,
            );
        }
        // Anti-Mage in Dire slot 0 to validate opposite side + zero phantom picks on empty slots.
        paint_slot_crop(
            &mut rgb,
            w,
            dire_r[0],
            &atlas.heroes[&HeroId(1)],
            atlas.hero_width,
            crop,
        );

        let mut adapter = VisionCaptureAdapter::new(
            SingleFrame(Some(RgbFrame {
                width: w,
                height: fh,
                source_height: None,
                capture_strip_rect: None,
                rgb,
            })),
            catalog.clone(),
        );
        adapter.set_ally_faction(Faction::Radiant);
        adapter.set_capture_mode(if is_pickphase {
            VisionCaptureMode::DraftOnly
        } else {
            VisionCaptureMode::Any
        });
        let events = adapter.poll_events().expect("poll_events must succeed");
        for (slot, hid, role) in targets {
            let expected = DraftEvent::PickDetected {
                side: Side::Allies,
                slot,
                hero_id: hid,
                role: Some(role),
            };
            if !events.contains(&expected) {
                failures.push(format!(
                    "{w}x{h} pickphase={is_pickphase} crop={}x{}: missing {hid:?} in {events:?}",
                    crop.width, crop.height
                ));
            }
        }
        if events.len() != 4 {
            failures.push(format!("{w}x{h} pickphase={is_pickphase} crop={}x{}: expected 4 picks (0 phantom empty slots), got {}", crop.width, crop.height, events.len()));
        }
    }

    assert!(
        failures.is_empty(),
        "Dark/low-contrast recall or negative-control failures ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}
