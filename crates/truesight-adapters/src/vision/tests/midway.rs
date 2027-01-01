//! Midway of Madness: team bar and shop read from crops of a live run (1600x899, Windows).

use crate::vision::{
    CaptureRegion, HeroVisionCatalog, RgbFrame, ScreenFrameSource, VisionCaptureAdapter,
    VisionCaptureMode, rgba_to_rgb_strip,
};
use truesight_core::domain::{HeroId, ItemId};
use truesight_core::ports::{DraftEvent, DraftEventSource, PortError};

const URSA: HeroId = HeroId(70);
const LINA: HeroId = HeroId(25);
const DAWNBREAKER: HeroId = HeroId(135);
const DARK_SEER: HeroId = HeroId(55);
const SOUL_BOOSTER: ItemId = ItemId(129);
const ARCANE_BOOTS: ItemId = ItemId(180);
const FORCE_STAFF: ItemId = ItemId(102);

/// `(pixels, left, top, width)` of a crop in the 1600x899 window it was taken from.
type Crop = (&'static [u8], usize, usize, usize);
/// Hero selection. The Lina of the capture wears an alternate portrait.
const PICK: Crop = (include_bytes!("midway/pick.rgb"), 90, 0, 430);
const RUN: Crop = (include_bytes!("midway/run.rgb"), 125, 0, 290);
const SHOP: Crop = (include_bytes!("midway/shop.rgb"), 380, 145, 590);

const PICK_TEAM: DraftEvent = DraftEvent::MidwayTeamSeen {
    heroes: [Some(URSA), Some(LINA), Some(DAWNBREAKER), Some(DARK_SEER)],
    picking: true,
};
const RUN_TEAM: DraftEvent = DraftEvent::MidwayTeamSeen {
    heroes: [Some(LINA), Some(URSA), Some(DAWNBREAKER), Some(DARK_SEER)],
    picking: false,
};
const OPEN_SHOP: DraftEvent = DraftEvent::MidwayShopSeen {
    offers: Some([Some(ARCANE_BOOTS), Some(SOUL_BOOSTER), Some(FORCE_STAFF)]),
};

/// Top strip of a window of `height` pixels with the crops at their place.
fn frame(crops: &[Crop], height: usize) -> RgbFrame {
    let (w, h) = (1600, 899);
    let mut full = vec![18_u8; w * h * 3];
    for &(pixels, left, top, width) in crops {
        for (row, line) in pixels.chunks_exact(width * 3).enumerate() {
            let at = ((top + row) * w + left) * 3;
            full[at..at + line.len()].copy_from_slice(line);
        }
    }
    let width = w * height / h;
    let strip = height * CaptureRegion::Midway.percent() / 100 + 1;
    let mut rgb = Vec::with_capacity(width * strip * 3);
    for y in 0..strip {
        for x in 0..width {
            let at = ((y * h / height) * w + x * w / width) * 3;
            rgb.extend_from_slice(&full[at..at + 3]);
        }
    }
    RgbFrame::with_source_height(width, strip, height, rgb)
}

struct Script {
    frames: std::vec::IntoIter<RgbFrame>,
    region: CaptureRegion,
}

impl ScreenFrameSource for Script {
    fn capture_frame(&mut self) -> Result<Option<RgbFrame>, PortError> {
        assert_eq!(self.region, CaptureRegion::Midway);
        Ok(self.frames.next())
    }

    fn set_region(&mut self, region: CaptureRegion) {
        self.region = region;
    }
}

/// Events of each frame in turn.
fn events(frames: Vec<RgbFrame>) -> Vec<Vec<DraftEvent>> {
    let polls = frames.len();
    let source = Script {
        frames: frames.into_iter(),
        region: CaptureRegion::TopBar,
    };
    let catalog = HeroVisionCatalog::from_embedded().unwrap();
    let mut adapter = VisionCaptureAdapter::new(source, catalog);
    adapter.set_capture_mode(VisionCaptureMode::Midway);
    (0..polls).map(|_| adapter.poll_events().unwrap()).collect()
}

#[test]
fn hero_selection_is_read_in_seat_order_after_two_equal_pictures() {
    let pick = frame(&[PICK], 899);
    assert_eq!(
        events(vec![pick.clone(), pick.clone(), pick]),
        [vec![], vec![PICK_TEAM], vec![]]
    );
}

#[test]
fn the_run_and_the_shop_are_read_together() {
    let run = frame(&[RUN], 899);
    let shop = frame(&[RUN, SHOP], 899);
    assert_eq!(
        events(vec![
            run.clone(),
            run.clone(),
            shop.clone(),
            shop,
            run.clone(),
            run
        ]),
        [
            vec![],
            vec![RUN_TEAM],
            vec![],
            vec![OPEN_SHOP],
            vec![],
            vec![DraftEvent::MidwayShopSeen { offers: None }],
        ]
    );
}

#[test]
fn other_window_sizes_are_read_too() {
    for height in [720, 1080, 1440] {
        let shop = frame(&[RUN, SHOP], height);
        assert_eq!(
            events(vec![shop.clone(), shop]),
            [vec![], vec![RUN_TEAM, OPEN_SHOP]],
            "{height}"
        );
    }
}

#[test]
fn a_picture_without_the_event_hud_reports_nothing() {
    let empty = frame(&[], 899);
    // The shop icons alone are not a team, and the team alone is not a shop.
    assert_eq!(events(vec![empty.clone(), empty]), [vec![], vec![]]);
}

#[test]
fn a_hidden_portrait_stays_unknown_instead_of_becoming_another_hero() {
    let mut run = frame(&[RUN], 899);
    let grey = |rgb: &mut [u8]| {
        for y in 0..50 {
            for x in 224..284 {
                let at = (y * 1600 + x) * 3;
                rgb[at..at + 3].fill(40 + ((x * 7 + y * 13) % 23) as u8);
            }
        }
    };
    grey(&mut run.rgb);
    assert_eq!(
        events(vec![run.clone(), run])[1],
        [DraftEvent::MidwayTeamSeen {
            heroes: [Some(LINA), None, Some(DAWNBREAKER), Some(DARK_SEER)],
            picking: false,
        }]
    );
}

#[test]
fn only_the_event_reads_below_the_top_bar() {
    let rgba = vec![0_u8; 1920 * 1080 * 4];
    let height = |region| rgba_to_rgb_strip(&rgba, 1920, 1080, region).unwrap().height;
    assert_eq!(height(CaptureRegion::TopBar), 87);
    assert_eq!(height(CaptureRegion::Midway), 249);
}

#[test]
fn a_change_is_confirmed_soon_and_a_flickering_picture_does_not_keep_the_reader_busy() {
    let (open, closed) = (|| frame(&[RUN, SHOP], 899), || frame(&[RUN], 899));
    let frames = vec![open(), open(), open(), closed(), closed(), open(), closed()];
    let polls = frames.len();
    let source = Script {
        frames: frames.into_iter(),
        region: CaptureRegion::TopBar,
    };
    let mut adapter =
        VisionCaptureAdapter::new(source, HeroVisionCatalog::from_embedded().unwrap());
    adapter.set_capture_mode(VisionCaptureMode::Midway);
    let soon: Vec<bool> = (0..polls)
        .map(|_| {
            adapter.poll_events().unwrap();
            adapter.take_recheck_soon()
        })
        .collect();
    // Opened, confirmed, still open, closed, confirmed, and then a different picture every time.
    assert_eq!(soon, [true, false, false, true, false, true, false]);
}
