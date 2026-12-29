//! The top bar of a real match, and what its shape says about the phase of the game.

use crate::vision::{
    HeroVisionCatalog, RgbFrame, ScreenFrameSource, VisionCaptureAdapter, VisionCaptureMode,
    compute_ingame_topbar_slot_rects, compute_pickphase_topbar_slot_rects, parse_hero_atlas,
};
use truesight_core::domain::{HeroId, Side};
use truesight_core::ports::{DraftEvent, DraftEventSource, PortError};

/// Portraits of a match on Windows, cut from a 1600x900 screen at (440, 0). The second hero wears
/// the portrait Slardar got in 2026.
const BAR: &[u8] = include_bytes!("ingame_bar/bar.rgb");
const BAR_SIZE: (usize, usize) = (720, 40);
const RADIANT: [u16; 5] = [63, 28, 2, 71, 55];
const DIRE: [u16; 5] = [126, 44, 16, 101, 86];

struct SameFrame(RgbFrame);
impl ScreenFrameSource for SameFrame {
    fn capture_frame(&mut self) -> Result<Option<RgbFrame>, PortError> {
        Ok(Some(self.0.clone()))
    }
}

fn real_bar() -> RgbFrame {
    let (w, h) = (1600, 72);
    let mut rgb = vec![90_u8; w * h * 3];
    for (y, row) in BAR.as_chunks::<{ BAR_SIZE.0 * 3 }>().0.iter().enumerate() {
        let start = (y * w + 440) * 3;
        rgb[start..start + row.len()].copy_from_slice(row);
    }
    assert_eq!(BAR.len(), BAR_SIZE.0 * BAR_SIZE.1 * 3);
    RgbFrame::with_source_height(w, h, 900, rgb)
}

/// Hero selection with the first `count` heroes of each team picked.
fn pick_bar(count: usize) -> RgbFrame {
    let atlas = parse_hero_atlas().unwrap();
    let (w, h) = (1920, 1080);
    let mut rgb = vec![16_u8; w * h * 3];
    let (radiant, dire) = compute_pickphase_topbar_slot_rects(w, h);
    let slots = radiant[..count].iter().zip(1..);
    for (rect, id) in slots.chain(dire[..count].iter().zip(11..)) {
        let portrait = &atlas.heroes[&HeroId(id)];
        for y in 0..rect.height {
            for x in 0..rect.width {
                let from = (y * 36 / rect.height * 64 + x * 64 / rect.width) * 3;
                let to = ((rect.y + y) * w + rect.x + x) * 3;
                rgb[to..to + 3].copy_from_slice(&portrait[from..from + 3]);
            }
        }
    }
    RgbFrame::new(w, h, rgb)
}

fn adapter(frame: RgbFrame) -> VisionCaptureAdapter<SameFrame> {
    let catalog = HeroVisionCatalog::from_embedded().unwrap();
    VisionCaptureAdapter::new(SameFrame(frame), catalog)
}

fn phases(adapter: &mut VisionCaptureAdapter<SameFrame>, frames: usize) -> Vec<Option<bool>> {
    let mut one = || {
        let events = adapter.poll_events().unwrap();
        events.into_iter().find_map(|event| match event {
            DraftEvent::TopBarSeen { playing } => Some(playing),
            _ => None,
        })
    };
    (0..frames).map(|_| one()).collect()
}

#[test]
fn all_ten_heroes_of_a_real_match_are_read_at_first_sight() {
    let events = adapter(real_bar()).poll_events().unwrap();
    for (side, heroes) in [(Side::Allies, RADIANT), (Side::Enemies, DIRE)] {
        for (at, hero) in heroes.into_iter().enumerate() {
            let read = events.iter().find_map(|event| match event {
                DraftEvent::PickDetected {
                    side: s,
                    slot,
                    hero_id,
                    ..
                } if *s == side && *slot == at => Some(hero_id.0),
                _ => None,
            });
            assert_eq!(read, Some(hero), "{side:?} {at}");
        }
    }
}

#[test]
fn portrait_positions_follow_the_measured_ones_up_to_the_last() {
    // Left edges that matched best in a real 2560x1440 match.
    let (radiant, dire) = compute_ingame_topbar_slot_rects(2560, 1440);
    for (rects, measured) in [
        (radiant, [727, 810, 893, 976, 1059]),
        (dire, [1418, 1502, 1584, 1667, 1750]),
    ] {
        for (rect, x) in rects.iter().zip(measured) {
            assert!(rect.x.abs_diff(x) <= 2, "{} instead of {x}", rect.x);
        }
    }
}

#[test]
fn a_match_is_recognised_by_its_top_bar_after_three_pictures() {
    let mut adapter = adapter(real_bar());
    let told = [None, None, Some(true), None, None];
    assert_eq!(phases(&mut adapter, 5), told);
    // Whoever asked for a new start hears it again.
    adapter.reset_state();
    assert_eq!(phases(&mut adapter, 3), told[..3]);
}

#[test]
fn hero_selection_is_not_a_match_and_ends_the_previous_one() {
    let mut adapter = adapter(pick_bar(5));
    assert_eq!(phases(&mut adapter, 3), [None, None, Some(false)]);
    adapter.source_mut().0 = real_bar();
    assert_eq!(phases(&mut adapter, 3), [None, None, Some(true)]);
    adapter.source_mut().0 = pick_bar(2);
    assert_eq!(phases(&mut adapter, 3), [None, None, Some(false)]);
}

#[test]
fn hero_selection_known_from_gsi_never_reports_a_match() {
    let mut adapter = adapter(real_bar());
    adapter.set_capture_mode(VisionCaptureMode::DraftOnly);
    assert!(!phases(&mut adapter, 6).contains(&Some(true)));
}
