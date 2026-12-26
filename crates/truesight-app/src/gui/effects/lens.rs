//! Light of the Aether Lens theme: every card is a convex lens over one scene that drifts behind all of
//! them. Like the item, the lens amplifies the spells it covers and extends their range on a click.

use super::{CardLight, additive, disc};
use eframe::egui::{Mesh, Pos2, Rect, Vec2, pos2, vec2};
use std::f32::consts::TAU;

/// Convex lens as large as a card.
#[derive(Clone, Copy, Debug)]
pub(in crate::gui) struct Lens {
    rect: Rect,
    /// Magnification at the centre. It falls to nothing at the edge, where the glass meets its frame.
    power: f32,
}

impl Lens {
    /// Lens of a card. The energy `k` of a click makes it stronger.
    pub(in crate::gui) fn new(rect: Rect, k: f32) -> Self {
        let power = 2.0 + 0.8 * k;
        Self { rect, power }
    }

    fn map(&self, p: Pos2, curve: impl Fn(f32) -> f32) -> Pos2 {
        let (centre, half) = (self.rect.center(), self.rect.size() * 0.5);
        let axis = |v: f32, half: f32| {
            let u = v / half.max(1.0);
            if u.abs() >= 1.0 {
                v
            } else {
                curve(u.abs()).copysign(u) * half
            }
        };
        centre + vec2(axis(p.x - centre.x, half.x), axis(p.y - centre.y, half.y))
    }

    /// Where a point behind the lens is seen.
    pub(in crate::gui) fn bend(&self, p: Pos2) -> Pos2 {
        self.map(p, |u| 1.0 - (1.0 - u).powf(self.power))
    }

    /// Point behind the lens that is seen at `p`.
    pub(in crate::gui) fn unbend(&self, p: Pos2) -> Pos2 {
        self.map(p, |u| 1.0 - (1.0 - u).powf(1.0 / self.power))
    }
}

/// Spacing of the lattice of mana behind the cards, in points before the lens enlarges it.
const LATTICE: f32 = 19.0;

/// The scene behind the cards as seen through one card.
pub(super) fn seen_through(light: &CardLight, screen: Rect, pointer: Pos2) -> Mesh {
    let (rect, t, k) = (light.rect, light.t, light.k);
    let lens = Lens::new(rect, k);
    let mut mesh = Mesh::default();
    // Spells: an orb with the circle of its cast range. One of them stays under the pointer.
    let spells = [0.0_f32, 1.0, 2.0, 3.0].map(|f| {
        let (at, radius) = if f == 0.0 {
            (lens.unbend(pointer), 26.0)
        } else {
            let path = vec2(
                (t * (0.050 + 0.017 * f) + f * 2.1).sin() * 0.42 * screen.width(),
                (t * (0.041 + 0.013 * f) + f * 4.3).sin() * 0.34 * screen.height(),
            );
            (screen.center() + path, 22.0 + 4.0 * f)
        };
        (at, radius, radius * (1.7 + 0.7 * k))
    });
    // The lattice drifts behind every card. Its points swell and spread over the middle of the lens, and
    // light up inside the range of a spell and where the wave of a click passes.
    let drift = vec2(t * 5.0, t * 3.0);
    let index = |v: f32| (v / LATTICE).floor() as i32;
    for row in index(rect.top() - drift.y)..=index(rect.bottom() - drift.y) + 1 {
        for col in index(rect.left() - drift.x)..=index(rect.right() - drift.x) + 1 {
            let stagger = if row % 2 == 0 { 0.0 } else { 0.5 };
            let p = pos2((col as f32 + stagger) * LATTICE, row as f32 * LATTICE) + drift;
            if !rect.contains(p) {
                continue;
            }
            let near = spells
                .iter()
                .map(|(at, _, range)| (1.0 - at.distance(p) / range).max(0.0))
                .fold(0.0, f32::max);
            let wave = light.ring(lens.bend(p).distance(light.jewel), 60.0);
            let amount = 0.26 + 0.10 * k + 0.50 * near.sqrt() + 0.55 * wave;
            spark(&mut mesh, p, 1.7, amount);
        }
    }
    for (i, (at, radius, range)) in spells.into_iter().enumerate() {
        if rect.expand(range).contains(at) {
            orb(&mut mesh, at, radius, t, k, 0.62 + 0.25 * k);
            let turn = t * 0.12 + i as f32;
            range_circle(&mut mesh, at, range, turn, 0.42 + 0.40 * k);
        }
    }
    for vertex in &mut mesh.vertices {
        vertex.pos = lens.bend(vertex.pos);
    }
    mesh
}

/// Small soft point.
fn spark(mesh: &mut Mesh, centre: Pos2, radius: f32, amount: f32) {
    let base = mesh.vertices.len() as u32;
    mesh.colored_vertex(centre, additive([0.40, 0.85, 1.0], amount.min(1.0)));
    for corner in 0..6 {
        let dir = Vec2::angled(TAU * corner as f32 / 6.0);
        mesh.colored_vertex(centre + dir * radius, additive([0.0; 3], 0.0));
        mesh.add_triangle(base, base + 1 + corner, base + 1 + (corner + 1) % 6);
    }
}

/// Dashed circle that turns slowly around a spell.
fn range_circle(mesh: &mut Mesh, centre: Pos2, radius: f32, turn: f32, amount: f32) {
    const DASHES: u32 = 24;
    const STEPS: u32 = 3;
    let lit = additive([0.30, 0.80, 1.0], amount);
    let dark = additive([0.0; 3], 0.0);
    for dash in 0..DASHES {
        for step in 0..STEPS {
            let base = mesh.vertices.len() as u32;
            for end in [step, step + 1] {
                let along = dash as f32 + 0.62 * end as f32 / STEPS as f32;
                let dir = Vec2::angled(turn + TAU * along / DASHES as f32);
                for (offset, colour) in [(-1.3, dark), (0.0, lit), (1.3, dark)] {
                    mesh.colored_vertex(centre + dir * (radius + offset), colour);
                }
            }
            for side in [0, 1] {
                let a = base + side;
                mesh.add_triangle(a, a + 1, a + 3);
                mesh.add_triangle(a + 1, a + 4, a + 3);
            }
        }
    }
}

/// Glass orb of the lens theme: dark body, iridescent rim, two highlights and a halo.
fn orb(mesh: &mut Mesh, centre: Pos2, radius: f32, t: f32, k: f32, amount: f32) {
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
