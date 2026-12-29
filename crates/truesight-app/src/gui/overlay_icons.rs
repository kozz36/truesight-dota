//! Small vector icons of the overlay buttons.

use super::skin::pal;
use eframe::egui::{self, Color32, Rect, Shape, Stroke, StrokeKind, pos2, vec2};

pub(super) fn paint_faction_swap_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let stroke = Stroke::new(1.4_f32, color);
    let dx = 4.6_f32;
    let dy = 2.4_f32;
    // Upper arrow pointing right
    painter.line_segment(
        [pos2(c.x - dx, c.y - dy), pos2(c.x + dx - 1.5, c.y - dy)],
        stroke,
    );
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(c.x + dx, c.y - dy),
            pos2(c.x + dx - 3.2, c.y - dy - 2.3),
            pos2(c.x + dx - 3.2, c.y - dy + 2.3),
        ],
        color,
        Stroke::NONE,
    ));
    // Lower arrow pointing left
    painter.line_segment(
        [pos2(c.x - dx + 1.5, c.y + dy), pos2(c.x + dx, c.y + dy)],
        stroke,
    );
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(c.x - dx, c.y + dy),
            pos2(c.x - dx + 3.2, c.y + dy - 2.3),
            pos2(c.x - dx + 3.2, c.y + dy + 2.3),
        ],
        color,
        Stroke::NONE,
    ));
}

pub(super) fn paint_monitor_switch_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let stroke = Stroke::new(1.2_f32, color);
    let back = Rect::from_min_max(pos2(c.x - 5.5, c.y - 4.5), pos2(c.x + 1.5, c.y + 1.5));
    let front = Rect::from_min_max(pos2(c.x - 1.5, c.y - 1.5), pos2(c.x + 5.5, c.y + 4.5));
    painter.rect_stroke(back, 1.0, stroke, StrokeKind::Inside);
    painter.rect_filled(front, 1.0, pal().plate);
    painter.rect_stroke(front, 1.0, stroke, StrokeKind::Inside);
}

/// Pencil pointing down to the left: edit the sections of the overlay.
pub(super) fn paint_pencil_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    // Along the pencil, and across it.
    let (along, across) = (vec2(0.707, -0.707), vec2(0.707, 0.707));
    let at = |far: f32, side: f32| c + along * far + across * side;
    painter.add(Shape::convex_polygon(
        vec![at(3.2, -1.9), at(3.2, 1.9), at(-3.2, 1.9), at(-3.2, -1.9)],
        color,
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        vec![at(-3.9, -1.9), at(-3.9, 1.9), at(-7.0, 0.0)],
        color,
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        vec![at(4.0, -1.9), at(6.2, -1.9), at(6.2, 1.9), at(4.0, 1.9)],
        color,
        Stroke::NONE,
    ));
}

/// Open eye, crossed out when `shown` is false.
pub(super) fn paint_eye_icon(painter: &egui::Painter, rect: Rect, color: Color32, shown: bool) {
    let c = rect.center();
    let stroke = Stroke::new(1.3_f32, color);
    let lid = |sign: f32| {
        let points = (0..=8).map(|step| {
            let x = step as f32 / 4.0 - 1.0;
            pos2(c.x + x * 6.0, c.y + sign * 3.6 * (1.0 - x * x))
        });
        Shape::line(points.collect(), stroke)
    };
    painter.extend([lid(-1.0), lid(1.0)]);
    painter.circle_filled(c, 1.7, color);
    if !shown {
        painter.line_segment([c + vec2(-5.0, 4.5), c + vec2(5.0, -4.5)], stroke);
    }
}

/// Two nested boxes: the frame of a piece.
pub(super) fn paint_frame_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let outer = Rect::from_center_size(rect.center(), vec2(12.0, 10.0));
    painter.rect_stroke(outer, 0.0, Stroke::new(1.6_f32, color), StrokeKind::Inside);
    let inner = outer.shrink2(vec2(3.5, 3.0));
    painter.rect_stroke(inner, 0.0, Stroke::new(1.0_f32, color), StrokeKind::Inside);
}

/// Arrow leaving a box (`out`) or going into it.
pub(super) fn paint_piece_icon(painter: &egui::Painter, rect: Rect, color: Color32, out: bool) {
    let c = rect.center();
    let stroke = Stroke::new(1.3_f32, color);
    let (left, right, top, bottom) = (c.x - 5.5, c.x + 2.5, c.y - 2.5, c.y + 5.5);
    painter.line(
        vec![
            pos2(c.x - 1.0, top),
            pos2(left, top),
            pos2(left, bottom),
            pos2(right, bottom),
            pos2(right, c.y + 1.0),
        ],
        stroke,
    );
    let (near, far) = (c + vec2(-1.5, 1.5), c + vec2(5.0, -5.0));
    let (tail, tip) = if out { (near, far) } else { (far, near) };
    painter.line_segment([tail, tip], stroke);
    let back = (tail - tip).normalized() * 4.6;
    let ends = [vec2(back.x, 0.0), vec2(0.0, back.y)].map(|by| tip + by * 1.1);
    painter.line(vec![ends[0], tip, ends[1]], stroke);
}

/// Row and column of dots: how the icons are laid out.
pub(super) fn paint_turn_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let corner = rect.center() + vec2(-4.5, -4.5);
    for step in 0..3 {
        let along = 4.5 * step as f32;
        for at in [vec2(along, 0.0), vec2(0.0, along)] {
            painter.rect_filled(
                Rect::from_center_size(corner + at, vec2(3.0, 3.0)),
                0.0,
                color,
            );
        }
    }
}
