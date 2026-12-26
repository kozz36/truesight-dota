//! Light of the Aether Lens theme: every card is a magnifying glass over bubbles that drift behind all of
//! them. A bubble grows as it nears the middle of a card and is back to its own size at the edge.

use super::{CardLight, additive, disc};
use eframe::egui::{Mesh, Pos2, Rect, vec2};
use std::f32::consts::TAU;

/// Magnifying glass as large as a card.
#[derive(Clone, Copy, Debug)]
pub(in crate::gui) struct Lens {
    rect: Rect,
    /// Magnification in the middle. It falls to 1 at the edge.
    power: f32,
}

impl Lens {
    /// Lens of a card. The energy `k` of a click makes it stronger.
    pub(in crate::gui) fn new(rect: Rect, k: f32) -> Self {
        let power = 2.7 + 0.9 * k;
        Self { rect, power }
    }

    /// Radius at which a bubble of `radius` behind the lens is seen when its centre is at `at`.
    pub(in crate::gui) fn magnified(&self, at: Pos2, radius: f32) -> f32 {
        let from = (at - self.rect.center()) / (self.rect.size() * 0.5).max(vec2(1.0, 1.0));
        let inside = |u: f32| (1.0 - u * u).max(0.0);
        let nearness = inside(from.x) * inside(from.y);
        // In a low card the bubble must still fit, so it grows less.
        let fits = 0.40 * self.rect.size().min_elem() / radius.max(1.0);
        let share = ((fits - 1.0) / 1.7).clamp(0.2, 1.0);
        radius * (1.0 + (self.power - 1.0) * share * nearness)
    }
}

/// Bubbles behind the cards, besides the one under the pointer.
const DRIFTING: u32 = 6;

/// The bubbles behind the cards as seen through one card.
pub(super) fn seen_through(light: &CardLight, screen: Rect, pointer: Pos2) -> Mesh {
    let (rect, t, k) = (light.rect, light.t, light.k);
    let lens = Lens::new(rect, k);
    let mut mesh = Mesh::default();
    for i in 0..=DRIFTING {
        let f = i as f32;
        let (at, radius) = if i == 0 {
            (pointer, 20.0)
        } else {
            // Each one crosses the window at a steady pace, so it does not linger where nothing grows, and
            // comes back from the other side.
            let radius = 14.0 + 2.5 * (f * 2.0 % 5.0);
            let margin = radius * 2.4;
            let span = screen.width() + 2.0 * margin;
            let heading = if i % 2 == 0 { 1.0 } else { -1.0 };
            let x = (span * f * 0.382 + heading * t * (24.0 + 3.0 * f)).rem_euclid(span) - margin;
            let lane = (f * 0.618 + 0.12).fract();
            let sway = (t * (0.11 + 0.01 * f) + f * 4.3).sin() * 0.10;
            let y = (0.10 + 0.80 * lane + sway) * screen.height();
            (screen.min + vec2(x, y), radius)
        };
        let seen = lens.magnified(at, radius);
        // The glow of a bubble reaches 2.4 times its radius.
        if rect.expand(seen * 2.4).contains(at) {
            bubble(&mut mesh, at, seen, t, k, 0.62 + 0.25 * k);
        }
    }
    mesh
}

/// Glass bubble: dark body, iridescent rim, two highlights and a halo.
fn bubble(mesh: &mut Mesh, centre: Pos2, radius: f32, t: f32, k: f32, amount: f32) {
    let rim = |phase: f32| {
        let wave = |shift: f32| 0.5 + 0.5 * (TAU * (phase + shift) + t * 0.6).cos();
        [
            0.55 * 0.25 + 0.45 * wave(0.0),
            0.55 * 0.75 + 0.45 * wave(0.33),
            0.55 + 0.45 * wave(0.62),
        ]
    };
    let body = [(0.0, 1.0), (1.0, 1.0)];
    disc(mesh, centre, radius, &body, |a| {
        additive([0.02, 0.12, 0.22], a * amount)
    });
    let edge = [
        (0.5, 0.03),
        (0.7, 0.17),
        (0.85, 0.44),
        (0.95, 0.77),
        (1.0, 0.95),
        (1.03, 0.0),
    ];
    disc(mesh, centre, radius, &edge, |a| {
        additive(rim(a * 0.4), a * amount * 0.8)
    });
    let halo = 0.20 + 0.25 * k;
    let glow = [
        (1.0, 1.0),
        (1.2, 0.53),
        (1.5, 0.20),
        (2.0, 0.04),
        (2.4, 0.0),
    ];
    disc(mesh, centre, radius, &glow, |a| {
        additive([0.12, 0.60, 1.0], a * halo * amount)
    });
    let spot = [(0.0, 1.0), (0.4, 0.7), (1.0, 0.0)];
    for (dx, dy, size, level) in [(-0.40, -0.46, 0.16, 0.9), (0.42, 0.50, 0.10, 0.45)] {
        let at = centre + vec2(dx, dy) * radius;
        disc(mesh, at, radius * size, &spot, |a| {
            additive([0.9, 0.98, 1.0], a * level * amount)
        });
    }
}
