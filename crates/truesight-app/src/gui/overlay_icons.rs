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

/// Triangle pointing up or down.
pub(super) fn paint_move_icon(painter: &egui::Painter, rect: Rect, color: Color32, up: bool) {
    let c = rect.center();
    let tip = if up { -3.4 } else { 3.4 };
    painter.add(Shape::convex_polygon(
        vec![
            pos2(c.x, c.y + tip),
            pos2(c.x + 4.4, c.y - tip * 0.75),
            pos2(c.x - 4.4, c.y - tip * 0.75),
        ],
        color,
        Stroke::NONE,
    ));
}
