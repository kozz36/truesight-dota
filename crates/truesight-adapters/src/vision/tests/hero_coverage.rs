//! Every hero of the embedded snapshot must be usable end to end: a row, a portrait and recognition
//! in all ten top-bar slots.

use crate::meta_repo::SeededMetaRepository;
use crate::vision::{
    HeroVisionCatalog, RgbFrame, ScreenFrameSource, TopBarSlotRect, VisionCaptureAdapter,
    compute_ingame_topbar_slot_rects, compute_pickphase_topbar_slot_rects, parse_hero_atlas,
};
use std::collections::BTreeSet;
use truesight_core::domain::{AttackType, Bracket, Faction, HeroId, Role, Side};
use truesight_core::ports::{DraftEvent, DraftEventSource, PortError, StatsRepository};

const BEX: HeroId = HeroId(150);

struct SingleFrameSource(Option<RgbFrame>);

impl ScreenFrameSource for SingleFrameSource {
    fn capture_frame(&mut self) -> Result<Option<RgbFrame>, PortError> {
        Ok(self.0.take())
    }
}

fn paint(frame: &mut [u8], frame_w: usize, rect: TopBarSlotRect, src: &[u8], sw: usize, sh: usize) {
    for dy in 0..rect.height {
        for dx in 0..rect.width {
            let s = ((dy * sh / rect.height) * sw + dx * sw / rect.width) * 3;
            let d = ((rect.y + dy) * frame_w + rect.x + dx) * 3;
            frame[d..d + 3].copy_from_slice(&src[s..s + 3]);
        }
    }
}

#[test]
fn every_snapshot_hero_has_a_base_portrait_and_every_portrait_a_hero() {
    let matrix = SeededMetaRepository::new()
        .load_matrix(Bracket::Legend)
        .unwrap();
    let snapshot: BTreeSet<u16> = matrix.heroes().map(|hero| hero.id.0).collect();
    let atlas: BTreeSet<u16> = parse_hero_atlas()
        .expect("embedded hero atlas must load")
        .heroes
        .keys()
        .map(|id| id.0)
        .collect();
    assert_eq!(snapshot, atlas);
}

#[test]
fn bex_and_bogg_is_a_ranged_support_with_its_official_name() {
    let matrix = SeededMetaRepository::new()
        .load_matrix(Bracket::Legend)
        .unwrap();
    let bex = matrix.hero(BEX).expect("Bex & Bogg must be embedded");
    assert_eq!(bex.display_name, "Bex & Bogg");
    assert_eq!(
        bex.primary_roles,
        vec![Role::SoftSupport, Role::HardSupport]
    );
    assert_eq!(bex.attack_type, AttackType::Ranged);
}

#[test]
fn bex_and_bogg_is_recognised_in_all_ten_slots_of_both_layouts() {
    let atlas = parse_hero_atlas().expect("embedded hero atlas must load");
    let portrait = atlas
        .heroes
        .get(&BEX)
        .expect("Bex & Bogg must have a portrait");
    // The adapter needs several portraits on screen before it trusts a layout.
    let companions: Vec<_> = (1..=9).map(|id| &atlas.heroes[&HeroId(id)]).collect();
    let (w, h) = (1920usize, 1080usize);
    for (radiant, dire) in [
        compute_pickphase_topbar_slot_rects(w, h),
        compute_ingame_topbar_slot_rects(w, h),
    ] {
        let rects: Vec<_> = radiant.into_iter().chain(dire).collect();
        for bex_slot in 0..rects.len() {
            let mut rgb = vec![0u8; w * h * 3];
            let mut others = companions.iter();
            for (slot, rect) in rects.iter().enumerate() {
                let src = if slot == bex_slot {
                    portrait
                } else {
                    others.next().expect("nine companions fill the other slots")
                };
                paint(&mut rgb, w, *rect, src, atlas.hero_width, atlas.hero_height);
            }
            let catalog = HeroVisionCatalog::from_embedded().expect("catalog must load");
            let mut adapter = VisionCaptureAdapter::new(
                SingleFrameSource(Some(RgbFrame::new(w, h, rgb))),
                catalog,
            );
            adapter.set_ally_faction(Faction::Radiant);
            let events = adapter.poll_events().expect("poll_events must succeed");
            let expected_side = if bex_slot < 5 {
                Side::Allies
            } else {
                Side::Enemies
            };
            assert!(
                events.iter().any(|event| matches!(event,
                    DraftEvent::PickDetected { side, slot, hero_id: BEX, .. }
                        if *side == expected_side && *slot == bex_slot % 5)),
                "slot {bex_slot}: {events:?}"
            );
        }
    }
}
