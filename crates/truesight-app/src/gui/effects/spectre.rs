//! Click effect of the Ethereal Blade theme: the green ghost the blade throws. It leaves the jewel, splits
//! in two at the nearest point of each card and runs along the border until both halves meet at the far end.

use super::{additive, disc, reach, smoothstep};
use eframe::egui::{Color32, Mesh, Pos2, Rect, Vec2, pos2};

/// Seconds until the ghost has reached the far end of the furthest card.
const RUN_SECS: f32 = 2.4;
/// Length of the trail.
const TRAIL: f32 = 300.0;
/// Distance between two sections of the trail.
const SECTION: f32 = 9.0;

/// The ghost at one moment.
#[derive(Clone, Copy, Debug)]
pub(in crate::gui) struct Spectre {
    jewel: Pos2,
    since: f32,
    /// Points per second, equal on every card.
    speed: f32,
}

impl Spectre {
    /// Ghost thrown from `jewel` `since` seconds ago.
    pub(in crate::gui) fn new(screen: Rect, jewel: Pos2, since: f32) -> Self {
        let longest = reach(screen, jewel) + 0.5 * (screen.width() + screen.height());
        let speed = longest / RUN_SECS;
        Self {
            jewel,
            since,
            speed,
        }
    }

    /// The part of the ghost that runs around the card at `rect`.
    pub(in crate::gui) fn around(&self, rect: Rect) -> Mesh {
        let mut mesh = Mesh::default();
        let rim = Rim(rect.shrink(8.0));
        let entry = rim.nearest(self.jewel);
        let head = self.since * self.speed - rim.point(entry).distance(self.jewel);
        let end = 0.5 * rim.length();
        if head <= 0.0 || head - TRAIL >= end {
            return mesh;
        }
        for side in [-1.0, 1.0] {
            // Three wisps that weave around the border and drift apart towards the tail.
            for (phase, width, level) in [(0.0, 13.0, 0.9), (2.1, 7.0, 0.7), (4.2, 7.0, 0.6)] {
                let wisp = |s: f32| {
                    let age = ((head - s) / TRAIL).clamp(0.0, 1.0);
                    let (at, inwards) = rim.frame(entry + side * s);
                    let weave = (s / 24.0 - self.since * 5.0 + phase).sin() * (1.5 + 9.0 * age);
                    let half = inwards * width * (0.7 + 1.1 * age);
                    let fade = (1.0 - age).powf(1.25) * smoothstep(0.0, 0.05, age);
                    let light = additive([0.30, 1.0, 0.34], fade * level);
                    (at + inwards * weave, half, light)
                };
                ribbon(&mut mesh, (head - TRAIL).max(0.0), head.min(end), wisp);
            }
            if head < end {
                self.bolt(&mut mesh, &rim, entry + side * head, side);
            }
        }
        // Both halves dissolve into each other.
        let over = (head - end) / TRAIL;
        if over > 0.0 {
            let falloff = [(0.0, 1.0), (0.3, 0.55), (0.65, 0.15), (1.0, 0.0)];
            let radius = 16.0 + 26.0 * over;
            disc(&mut mesh, rim.point(entry + end), radius, &falloff, |a| {
                additive([0.40, 1.0, 0.44], a * 0.9 * (1.0 - over).powi(2))
            });
        }
        mesh
    }

    /// Head of the ghost: a bright blade in a green glow.
    fn bolt(&self, mesh: &mut Mesh, rim: &Rim, along: f32, side: f32) {
        let at = rim.point(along);
        let ahead = (at - rim.point(along - side * 14.0)).normalized();
        let falloff = [(0.0, 1.0), (0.3, 0.5), (0.65, 0.12), (1.0, 0.0)];
        disc(mesh, at, 40.0, &falloff, |a| {
            additive([0.34, 1.0, 0.38], a * 0.9)
        });
        let across = ahead.rot90() * 7.0;
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(at, additive([1.0, 1.0, 1.0], 1.0));
        for corner in [ahead * 30.0, across, ahead * -52.0, -across] {
            mesh.colored_vertex(at + corner, Color32::TRANSPARENT);
        }
        for i in 0..4 {
            mesh.add_triangle(base, base + 1 + i, base + 1 + (i + 1) % 4);
        }
    }
}

/// Soft band between two distances. `section` gives its centre, half its width and its light.
fn ribbon(mesh: &mut Mesh, from: f32, to: f32, section: impl Fn(f32) -> (Pos2, Vec2, Color32)) {
    let count = ((to - from) / SECTION).ceil().max(1.0) as u32;
    for i in 0..=count {
        let (at, half, light) = section(from + (to - from) * i as f32 / count as f32);
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(at - half, Color32::TRANSPARENT);
        mesh.colored_vertex(at, light);
        mesh.colored_vertex(at + half, Color32::TRANSPARENT);
        if i > 0 {
            for a in [base - 3, base - 2] {
                mesh.add_triangle(a, a + 1, a + 3);
                mesh.add_triangle(a + 1, a + 4, a + 3);
            }
        }
    }
}

/// Border of a card, measured clockwise from its top left corner.
pub(super) struct Rim(pub(super) Rect);

impl Rim {
    pub(super) fn length(&self) -> f32 {
        2.0 * (self.0.width() + self.0.height())
    }

    pub(super) fn point(&self, along: f32) -> Pos2 {
        let (rect, w, h) = (self.0, self.0.width(), self.0.height());
        let along = along.rem_euclid(self.length().max(1.0));
        if along < w {
            pos2(rect.left() + along, rect.top())
        } else if along < w + h {
            pos2(rect.right(), rect.top() + along - w)
        } else if along < 2.0 * w + h {
            pos2(rect.right() - (along - w - h), rect.bottom())
        } else {
            pos2(rect.left(), rect.bottom() - (along - 2.0 * w - h))
        }
    }

    /// Point and unit vector into the card. It turns gradually at the corners.
    fn frame(&self, along: f32) -> (Pos2, Vec2) {
        let ahead = self.point(along + 12.0) - self.point(along - 12.0);
        (self.point(along), ahead.normalized().rot90())
    }

    /// Distance along the border of the point nearest to `p`.
    fn nearest(&self, p: Pos2) -> f32 {
        let (rect, w, h) = (self.0, self.0.width(), self.0.height());
        let from = rect.clamp(p) - rect.min;
        let sides = [
            (from.y, from.x),
            (w - from.x, w + from.y),
            (h - from.y, w + h + w - from.x),
            (from.x, 2.0 * w + h + h - from.y),
        ];
        let nearest = sides.into_iter().min_by(|a, b| a.0.total_cmp(&b.0));
        nearest.map_or(0.0, |(_, along)| along)
    }
}
