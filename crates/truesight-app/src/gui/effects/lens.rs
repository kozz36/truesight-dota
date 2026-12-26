//! Light of the Aether Lens theme: every card is a magnifying glass over bubbles that drift behind all of
//! them. A bubble grows as it nears the middle of a card and is back to its own size at the edge. The wave of
//! a click pushes them away.

use super::{CardLight, additive, disc};
use eframe::egui::{Mesh, Pos2, Rect, Vec2, pos2, vec2};
use std::f32::consts::TAU;

/// Magnification in the middle of a card. It falls to 1 at the edge.
const POWER: f32 = 2.7;

/// Magnifying glass as large as a card.
#[derive(Clone, Copy, Debug)]
pub(in crate::gui) struct Lens {
    rect: Rect,
}

impl Lens {
    pub(in crate::gui) fn new(rect: Rect) -> Self {
        Self { rect }
    }

    /// Radius at which a bubble of `radius` behind the lens is seen when its centre is at `at`.
    pub(in crate::gui) fn magnified(&self, at: Pos2, radius: f32) -> f32 {
        let from = (at - self.rect.center()) / (self.rect.size() * 0.5).max(vec2(1.0, 1.0));
        let inside = |u: f32| (1.0 - u * u).max(0.0);
        let nearness = inside(from.x) * inside(from.y);
        // In a low card the bubble must still fit, so it grows less.
        let fits = 0.40 * self.rect.size().min_elem() / radius.max(1.0);
        let share = ((fits - 1.0) / (POWER - 1.0)).clamp(0.2, 1.0);
        radius * (1.0 + (POWER - 1.0) * share * nearness)
    }
}

const COUNT: usize = 6;
/// Speed a click gives to a bubble, in points per second, and how fast it wears off.
const PUSH: f32 = 420.0;
const DRAG: f32 = 1.3;

/// The bubbles that drift behind all the cards.
#[derive(Clone, Copy, Debug)]
pub(in crate::gui) struct Bubbles([Bubble; COUNT]);

#[derive(Clone, Copy, Debug, Default)]
struct Bubble {
    at: Pos2,
    /// Speed left from a click.
    push: Vec2,
}

fn radius_of(i: usize) -> f32 {
    14.0 + 2.5 * ((i + 1) as f32 * 2.0 % 5.0)
}

/// Height a bubble tends to at this moment.
fn lane(i: usize, t: f32, screen: Rect) -> f32 {
    let f = (i + 1) as f32;
    let sway = (t * (0.11 + 0.01 * f) + f * 4.3).sin() * 0.10;
    screen.top() + (0.10 + 0.80 * (f * 0.618 + 0.12).fract() + sway) * screen.height()
}

impl Bubbles {
    pub(in crate::gui) fn new(screen: Rect) -> Self {
        Self(std::array::from_fn(|i| {
            let along = ((i + 1) as f32 * 0.382).fract();
            let at = pos2(screen.left() + along * screen.width(), lane(i, 0.0, screen));
            Bubble {
                at,
                push: Vec2::ZERO,
            }
        }))
    }

    /// Moves the bubbles by `step` seconds. `front` is the span of distances from the jewel that the wave
    /// of a click crosses in this step: the bubbles in it are pushed away.
    pub(in crate::gui) fn advance(
        &mut self,
        step: f32,
        t: f32,
        screen: Rect,
        jewel: Pos2,
        front: Option<(f32, f32)>,
    ) {
        for (i, bubble) in self.0.iter_mut().enumerate() {
            let from = bubble.at - jewel;
            if front.is_some_and(|(start, end)| (start..end).contains(&from.length())) {
                bubble.push += from.normalized() * PUSH;
            }
            // Each one crosses the window at a steady pace, so it does not linger where nothing grows,
            // and comes back from the other side.
            let heading = if i % 2 == 0 { -1.0 } else { 1.0 };
            let pace = heading * (27.0 + 3.0 * i as f32);
            bubble.at += (vec2(pace, 0.0) + bubble.push) * step;
            bubble.push *= (-DRAG * step).exp();
            bubble.at.y += (lane(i, t, screen) - bubble.at.y) * (1.0 - (-0.4 * step).exp());
            let radius = radius_of(i);
            let margin = radius * GLOW;
            let span = screen.width() + 2.0 * margin;
            let x = (bubble.at.x - screen.left() + margin).rem_euclid(span);
            bubble.at.x = screen.left() - margin + x;
            // Top and bottom of the window send them back.
            let (top, bottom) = (screen.top() + radius, screen.bottom() - radius);
            if bubble.at.y < top {
                bubble.push.y = bubble.push.y.abs();
            } else if bubble.at.y > bottom {
                bubble.push.y = -bubble.push.y.abs();
            }
            bubble.at.y = bubble.at.y.min(bottom).max(top);
        }
    }

    #[cfg(test)]
    pub(in crate::gui) fn positions(&self) -> [Pos2; COUNT] {
        self.0.map(|b| b.at)
    }

    /// The bubbles as seen through one card.
    pub(super) fn seen_through(&self, light: &CardLight) -> Mesh {
        let lens = Lens::new(light.rect);
        let mut mesh = Mesh::default();
        for (i, Bubble { at, .. }) in self.0.into_iter().enumerate() {
            let seen = lens.magnified(at, radius_of(i));
            if light.rect.expand(seen * GLOW).contains(at) {
                bubble(&mut mesh, at, seen, light.t, light.k, 0.62 + 0.25 * light.k);
            }
        }
        mesh
    }
}

/// Reach of the glow of a bubble, in radii.
const GLOW: f32 = 2.4;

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
