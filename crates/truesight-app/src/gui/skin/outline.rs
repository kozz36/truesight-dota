//! The overlay frame around a shape that is not a rectangle.

use super::super::midway_shape::{bands, grown, outline};
use super::{FrameSkin, pal, skin};
use crate::session::{MidwayFrame, UiTheme};
use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Shape, Vec2, epaint::Vertex, pos2, vec2};

/// Size of the frame of loose pieces relative to the one of the window.
pub(in crate::gui) const LOOSE_FIT: f32 = 0.62;

/// Background and frame around `boxes`, whose edges are `pad` inside the outline. `fit` scales the
/// frame of the theme. [`MidwayFrame::Bare`] has neither.
pub(in crate::gui) fn overlay_outline(
    ctx: &egui::Context,
    boxes: &[Rect],
    pad: f32,
    frame: MidwayFrame,
    opacity: f32,
    fit: f32,
) -> Shape {
    if frame == MidwayFrame::Bare || boxes.is_empty() {
        return Shape::Noop;
    }
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    let [r, g, b, _] = super::overlay_backdrop().to_array();
    let fill = Color32::from_rgba_unmultiplied(r, g, b, alpha);
    let rendered = match frame {
        MidwayFrame::Full if pal().theme != UiTheme::Sober => skin(ctx),
        _ => None,
    };
    // The lens frame has bevelled corners: the background must not show past them.
    let bevel = if pal().theme == UiTheme::Aether {
        5.0
    } else {
        0.0
    };
    let seat = rendered.as_ref();
    let seat = seat.map_or(0.0, |skin| (skin.overlay_seat + bevel) * fit);
    let inside = bands(&grown(boxes, pad - seat));
    let mut shapes: Vec<Shape> = inside
        .into_iter()
        .map(|band| Shape::rect_filled(band, 0.0, fill))
        .collect();
    let loops = outline(&grown(boxes, pad));
    match rendered {
        Some(skin) => {
            let frame = &skin.overlay_build;
            let frame = FrameSkin {
                corner: frame.corner * fit,
                outset: frame.outset * fit,
                ..frame.clone()
            };
            shapes.extend(loops.iter().map(|corners| frame.around(corners)));
        }
        None => shapes.extend(loops.iter().flat_map(|corners| line(corners))),
    }
    Shape::Vec(shapes)
}

/// A line one point wide inside the outline.
fn line(corners: &[Pos2]) -> Vec<Shape> {
    let color = if pal().theme == UiTheme::Sober {
        pal().line
    } else {
        pal().accent.gamma_multiply(0.75)
    };
    let sides = (0..corners.len()).map(|index| {
        let (from, to) = (corners[index], corners[(index + 1) % corners.len()]);
        let inward = Side::of(from, to).inward();
        let rect = Rect::from_two_pos(from, to + inward);
        Shape::rect_filled(rect, 0.0, color)
    });
    sides.collect()
}

/// Side of a frame, in the order a clockwise outline meets them.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

impl Side {
    fn of(from: Pos2, to: Pos2) -> Self {
        match (from.y == to.y, to.x > from.x, to.y > from.y) {
            (true, true, _) => Self::Top,
            (true, false, _) => Self::Bottom,
            (false, _, true) => Self::Right,
            (false, _, false) => Self::Left,
        }
    }

    const fn along(self) -> Vec2 {
        match self {
            Self::Top => vec2(1.0, 0.0),
            Self::Right => vec2(0.0, 1.0),
            Self::Bottom => vec2(-1.0, 0.0),
            Self::Left => vec2(0.0, -1.0),
        }
    }

    const fn inward(self) -> Vec2 {
        match self {
            Self::Top => vec2(0.0, 1.0),
            Self::Right => vec2(-1.0, 0.0),
            Self::Bottom => vec2(0.0, -1.0),
            Self::Left => vec2(1.0, 0.0),
        }
    }

    /// Texture place of the point `s` along this side and `t` from its outer edge to its inner one,
    /// for a frame whose corners are `corner` of the texture.
    fn uv(self, s: f32, t: f32, corner: Vec2) -> Pos2 {
        let (x, y) = (
            corner.x + s * (1.0 - 2.0 * corner.x),
            corner.y + s * (1.0 - 2.0 * corner.y),
        );
        match self {
            Self::Top => pos2(x, t * corner.y),
            Self::Right => pos2(1.0 - t * corner.x, y),
            Self::Bottom => pos2(1.0 - x, 1.0 - t * corner.y),
            Self::Left => pos2(t * corner.x, 1.0 - y),
        }
    }

    /// Texture place of the corner where this side starts.
    fn corner_uv(self, corner: Vec2) -> Rect {
        let min = match self {
            Self::Top => Pos2::ZERO,
            Self::Right => pos2(1.0 - corner.x, 0.0),
            Self::Bottom => pos2(1.0 - corner.x, 1.0 - corner.y),
            Self::Left => pos2(0.0, 1.0 - corner.y),
        };
        Rect::from_min_size(min, corner)
    }
}

impl FrameSkin {
    /// The frame along a clockwise outline: its corner pieces where the outline turns out, and sides
    /// that meet on the diagonal where it turns in.
    fn around(&self, corners: &[Pos2]) -> Shape {
        let (thick, out) = (self.corner, self.outset);
        let size = self.texture.size_vec2();
        let corner = (Vec2::splat(self.corner_px) / size).min(Vec2::splat(0.5));
        let scale = self.corner / self.corner_px.max(1.0);
        let mut mesh = Mesh::with_texture(self.texture.id());
        let mut face = |points: &[(Pos2, Pos2)]| {
            let base = mesh.vertices.len() as u32;
            mesh.vertices.extend(points.iter().map(|&(pos, uv)| Vertex {
                pos,
                uv,
                color: Color32::WHITE,
            }));
            for third in 2..points.len() as u32 {
                mesh.indices
                    .extend_from_slice(&[base, base + third - 1, base + third]);
            }
        };
        let count = corners.len();
        let side = |index: usize| {
            let index = index % count;
            Side::of(corners[index], corners[(index + 1) % count])
        };
        let turns_out = |index: usize| {
            let (before, here) = (side(index + count - 1) as usize, side(index) as usize);
            here == (before + 1) % 4
        };
        for index in 0..count {
            let (start, end) = (corners[index], corners[(index + 1) % count]);
            let here = side(index);
            let at = |x: f32, y: f32| start + here.along() * x + here.inward() * y;
            let length = start.distance(end);
            let (opens, closes) = (turns_out(index), turns_out(index + 1));
            let reach = |outward: bool| if outward { thick - out } else { out };
            let (from, to) = (reach(opens), length - reach(closes));
            let artwork = if here.along().x != 0.0 {
                size.x * (1.0 - 2.0 * corner.x)
            } else {
                size.y * (1.0 - 2.0 * corner.y)
            };
            let artwork = (artwork * scale).max(1.0);
            // The artwork repeats mirrored, an odd number of times, so every joint is seamless.
            let span = (to - from).max(0.0);
            let times = (((span / artwork - 1.0) * 0.5).round().max(0.0) * 2.0 + 1.0).min(15.0);
            let step = span / times;
            let uv = |x: f32, t: f32| {
                let place = if step > 0.01 { (x - from) / step } else { 0.0 };
                let turn = place.rem_euclid(2.0);
                here.uv(if turn > 1.0 { 2.0 - turn } else { turn }, t, corner)
            };
            for tile in 0..times as usize {
                let (x0, x1) = (from + step * tile as f32, from + step * (tile + 1) as f32);
                let (s0, s1) = if tile % 2 == 0 {
                    (0.0, 1.0)
                } else {
                    (1.0, 0.0)
                };
                if x1 - x0 > 0.01 {
                    face(&[
                        (at(x0, -out), here.uv(s0, 0.0, corner)),
                        (at(x1, -out), here.uv(s1, 0.0, corner)),
                        (at(x1, thick - out), here.uv(s1, 1.0, corner)),
                        (at(x0, thick - out), here.uv(s0, 1.0, corner)),
                    ]);
                }
            }
            if !opens {
                face(&[
                    (at(out, -out), uv(out, 0.0)),
                    (at(out, thick - out), uv(out, 1.0)),
                    (at(out - thick, thick - out), uv(out - thick, 1.0)),
                ]);
            }
            if !closes {
                let (edge, far) = (length - out, length - out + thick);
                face(&[
                    (at(edge, -out), uv(edge, 0.0)),
                    (at(far, thick - out), uv(far, 1.0)),
                    (at(edge, thick - out), uv(edge, 1.0)),
                ]);
            }
            if opens {
                let far = thick - out;
                let rect = Rect::from_two_pos(at(-out, -out), at(far, far));
                let uv = here.corner_uv(corner);
                face(&[
                    (rect.left_top(), uv.left_top()),
                    (rect.right_top(), uv.right_top()),
                    (rect.right_bottom(), uv.right_bottom()),
                    (rect.left_bottom(), uv.left_bottom()),
                ]);
            }
        }
        Shape::mesh(mesh)
    }
}
