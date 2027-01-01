//! Reads the Midway of Madness event HUD: the four portraits of the team and the three item paths
//! of the player's own shop. The 5v5 layouts do not apply there.

use super::{RgbFrame, parse_hero_atlas};
use crate::hero_alt_atlas::parse_hero_alt_atlas;
use crate::item_repo::parse_item_atlas;
use crate::midway;
use truesight_core::domain::{HeroId, ItemId};
use truesight_core::midway::{MIDWAY_SHOP_PATHS, MIDWAY_TEAM_SIZE};
use truesight_core::ports::DraftEvent;

/// Share of the window height that holds both the top bar and the large icons of the shop.
pub(super) const EVENT_STRIP_PERCENT: usize = 23;

const COLS: usize = 16;
const ROWS: usize = 12;
const LEN: usize = COLS * ROWS * 3;
/// Correct matches of the calibration captures score 0.87 or more, wrong ones 0.66 or less.
const MIN_SCORE: f32 = 0.80;
const MIN_MARGIN: f32 = 0.12;
/// Item icons of one color family resemble each other more than portraits do.
const MIN_ITEM_MARGIN: f32 = 0.05;
/// Icons of the shop that must be recognized before it counts as open.
const MIN_SHOP_ICONS: usize = 2;

/// `(x, y, width, height)` in units of a 1080 pixels high window.
type Spot = (f32, f32, f32, f32);
/// Part of a spot that is compared, as fractions `(left, top, right, bottom)`.
type Core = (f32, f32, f32, f32);

/// Hero selection: seat order, from the left edge.
const PICK_SPOTS: [Spot; MIDWAY_TEAM_SIZE] = [
    (119.0, 6.0, 116.5, 65.5),
    (243.9, 6.0, 116.5, 65.5),
    (367.6, 6.0, 116.5, 65.5),
    (489.5, 6.0, 118.0, 66.4),
];
/// During the run: the local player first and larger, from the left edge.
const RUN_SPOTS: [Spot; MIDWAY_TEAM_SIZE] = [
    (161.0, 8.4, 103.3, 58.1),
    (261.9, 7.2, 78.1, 43.9),
    (336.4, 7.2, 78.1, 43.9),
    (412.1, 7.2, 78.1, 43.9),
];
/// Large icon of each item path, from the horizontal center.
const SHOP_SPOTS: [Spot; MIDWAY_SHOP_PATHS] = [
    (-492.5, 183.8, 75.7, 55.0),
    (-189.7, 183.8, 75.7, 55.0),
    (113.0, 183.8, 75.7, 55.0),
];
/// Leaves out the slanted sides, the rank number and the health below.
const HERO_CORE: Core = (0.18, 0.12, 0.82, 0.62);
const ITEM_CORE: Core = (0.06, 0.06, 0.94, 0.94);

/// Pixels of an RGB image, bounds checked.
struct Image<'a> {
    rgb: &'a [u8],
    width: usize,
    height: usize,
}

/// Area average of `rect` on a `COLS` x `ROWS` grid, without its mean and with unit length, so the
/// product of two descriptors is their correlation. `None` when flat or outside the image.
fn descriptor(image: &Image<'_>, (x, y, w, h): Spot, core: Core) -> Option<[f32; LEN]> {
    let (left, top) = (x + w * core.0, y + h * core.1);
    let (step_x, step_y) = (
        w * (core.2 - core.0) / COLS as f32,
        h * (core.3 - core.1) / ROWS as f32,
    );
    if left < 0.0
        || top < 0.0
        || left + step_x * COLS as f32 > image.width as f32
        || top + step_y * ROWS as f32 > image.height as f32
        || image.rgb.len() < image.width * image.height * 3
    {
        return None;
    }
    let mut out = [0.0_f32; LEN];
    for (cell, value) in out.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let from_x = left + step_x * (cell % COLS) as f32;
        let from_y = top + step_y * (cell / COLS) as f32;
        let (to_x, to_y) = (from_x + step_x, from_y + step_y);
        let mut area = 0.0;
        for py in from_y as usize..(to_y.ceil() as usize).min(image.height) {
            let high = to_y.min(py as f32 + 1.0) - from_y.max(py as f32);
            for px in from_x as usize..(to_x.ceil() as usize).min(image.width) {
                let weight = high * (to_x.min(px as f32 + 1.0) - from_x.max(px as f32));
                let at = (py * image.width + px) * 3;
                for (sum, &channel) in value.iter_mut().zip(&image.rgb[at..at + 3]) {
                    *sum += weight * f32::from(channel);
                }
                area += weight;
            }
        }
        value.iter_mut().for_each(|v| *v /= area.max(f32::EPSILON));
    }
    let mean = out.iter().sum::<f32>() / LEN as f32;
    out.iter_mut().for_each(|v| *v -= mean);
    let norm = out.iter().map(|v| v * v).sum::<f32>().sqrt();
    // Two gray levels of spread on average: anything flatter is background.
    if norm < 2.0 * (LEN as f32).sqrt() {
        return None;
    }
    out.iter_mut().for_each(|v| *v /= norm);
    Some(out)
}

/// One full picture reading.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct MidwayReading {
    /// `(hero selection, heroes by position)`, when a team bar is visible.
    pub(super) team: Option<(bool, [Option<HeroId>; MIDWAY_TEAM_SIZE])>,
    /// Item of each path, while the shop is open.
    pub(super) shop: Option<[Option<ItemId>; MIDWAY_SHOP_PATHS]>,
}

/// Reference portraits of the event heroes and icons of every item.
pub(super) struct MidwayCatalog {
    heroes: Vec<(HeroId, [f32; LEN])>,
    items: Vec<(ItemId, [f32; LEN])>,
}

impl MidwayCatalog {
    pub(super) fn from_embedded() -> Option<Self> {
        let model = midway::model();
        let (base, alternate) = (parse_hero_atlas()?, parse_hero_alt_atlas()?);
        let heroes = base
            .heroes
            .iter()
            .map(|(id, rgb)| (*id, rgb, base.hero_width, base.hero_height))
            .chain(
                alternate
                    .entries
                    .iter()
                    .map(|(id, rgb)| (*id, rgb, alternate.width, alternate.height)),
            )
            .filter(|(id, ..)| model.contains(*id))
            .filter_map(|(id, rgb, w, h)| Some((id, reference(rgb, w, h, HERO_CORE)?)))
            .collect();
        let items = [parse_item_atlas()?, midway::parse_event_item_atlas()?]
            .iter()
            .flat_map(|atlas| {
                atlas.items.iter().filter_map(|(id, rgb)| {
                    let icon = reference(rgb, atlas.item_width, atlas.item_height, ITEM_CORE)?;
                    Some((*id, icon))
                })
            })
            .collect();
        Some(Self { heroes, items })
    }

    pub(super) fn read(&self, frame: &RgbFrame) -> MidwayReading {
        let image = Image {
            rgb: &frame.rgb,
            width: frame.width,
            height: frame.height,
        };
        let window_h = frame.source_height.unwrap_or(frame.width * 9 / 16);
        let unit = window_h as f32 / 1080.0;
        let heroes = |spots: [Spot; MIDWAY_TEAM_SIZE]| {
            let found = spots.map(|s| {
                find(
                    &self.heroes,
                    &image,
                    scaled(s, unit, 0.0),
                    HERO_CORE,
                    MIN_MARGIN,
                )
            });
            distinct(found)
        };
        let (pick, run) = (heroes(PICK_SPOTS), heroes(RUN_SPOTS));
        let count = |team: &[Option<HeroId>]| team.iter().flatten().count();
        let team = match (count(&pick), count(&run)) {
            (0, 0) => None,
            (p, r) if p > r => Some((true, pick)),
            _ => Some((false, run)),
        };
        let center = frame.width as f32 / 2.0;
        let shop = distinct(SHOP_SPOTS.map(|s| {
            find(
                &self.items,
                &image,
                scaled(s, unit, center),
                ITEM_CORE,
                MIN_ITEM_MARGIN,
            )
        }));
        MidwayReading {
            team,
            shop: (shop.iter().flatten().count() >= MIN_SHOP_ICONS).then_some(shop),
        }
    }
}

fn reference(rgb: &[u8], width: usize, height: usize, core: Core) -> Option<[f32; LEN]> {
    let image = Image { rgb, width, height };
    descriptor(&image, (0.0, 0.0, width as f32, height as f32), core)
}

fn scaled((x, y, w, h): Spot, unit: f32, origin: f32) -> Spot {
    (origin + x * unit, y * unit, w * unit, h * unit)
}

/// The same hero or item twice means that at least one reading is wrong.
fn distinct<T: Copy + PartialEq, const N: usize>(found: [Option<T>; N]) -> [Option<T>; N] {
    found.map(|one| one.filter(|_| found.iter().filter(|other| **other == one).count() == 1))
}

/// Best entry around `spot`, unless it is weak or close to another entry.
fn find<T: Copy + PartialEq>(
    entries: &[(T, [f32; LEN])],
    image: &Image<'_>,
    (x, y, w, h): Spot,
    core: Core,
    margin: f32,
) -> Option<T> {
    let mut best: Option<(T, f32, f32)> = None;
    for shift_x in [0.0, -0.04, 0.04] {
        for shift_y in [0.0, -0.05, 0.05] {
            for scale in [1.0, 0.95, 1.05] {
                let spot = (x + shift_x * w, y + shift_y * h, w * scale, h * scale);
                let Some(seen) = descriptor(image, spot, core) else {
                    continue;
                };
                let mut top: Option<(T, f32)> = None;
                let mut second = -1.0_f32;
                for (id, entry) in entries {
                    let score: f32 = entry.iter().zip(&seen).map(|(a, b)| a * b).sum();
                    match top {
                        Some((lead, high)) if score <= high => {
                            if lead != *id {
                                second = second.max(score);
                            }
                        }
                        _ => {
                            if let Some((lead, high)) = top
                                && lead != *id
                            {
                                second = second.max(high);
                            }
                            top = Some((*id, score));
                        }
                    }
                }
                if let Some((id, score)) = top
                    && best.is_none_or(|(_, high, _)| score > high)
                {
                    best = Some((id, score, second));
                }
            }
        }
    }
    best.filter(|(_, score, second)| *score >= MIN_SCORE && score - second >= margin)
        .map(|(id, ..)| id)
}

/// Turns readings into events: a change counts once two pictures in a row agree on it.
#[derive(Default)]
pub(super) struct MidwayTracker {
    pending: MidwayReading,
    sent: MidwayReading,
}

impl MidwayTracker {
    /// Whether the last picture showed a change that a second one has to confirm.
    pub(super) fn is_unconfirmed(&self) -> bool {
        let team = &self.pending.team;
        self.pending.shop != self.sent.shop || (team.is_some() && *team != self.sent.team)
    }

    pub(super) fn accept(&mut self, reading: MidwayReading) -> Vec<DraftEvent> {
        let mut events = Vec::new();
        if let Some((picking, heroes)) = reading.team
            && reading.team == self.pending.team
            && reading.team != self.sent.team
        {
            self.sent.team = reading.team;
            events.push(DraftEvent::MidwayTeamSeen { heroes, picking });
        }
        if reading.shop == self.pending.shop && reading.shop != self.sent.shop {
            self.sent.shop = reading.shop;
            events.push(DraftEvent::MidwayShopSeen {
                offers: reading.shop,
            });
        }
        self.pending = reading;
        events
    }
}
