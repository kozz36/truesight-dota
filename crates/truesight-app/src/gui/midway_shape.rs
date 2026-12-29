//! Geometry of the pieces of the event overlay: the outline around them, where a dragged piece
//! joins, and the places that stay free. No painting and no state.

use crate::session::{Dock, MidwaySection};
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};

/// A column of a panel as drawn, with its place in the arrangement.
#[derive(Debug, Clone)]
pub(super) struct ColumnArea {
    pub(super) column: usize,
    pub(super) rect: Rect,
    /// Section, its row in the column and where it is.
    pub(super) sections: Vec<(MidwaySection, usize, Rect)>,
}

/// Steps of the outline smaller than this are evened out: they would look like a mistake.
const STEP: f32 = 34.0;

/// Boxes that together have the shape of a panel, without its empty corners. `head` is the title
/// above the columns.
pub(super) fn panel_shape(head: Option<Rect>, columns: &[ColumnArea], bounds: Rect) -> Vec<Rect> {
    let filled: Vec<&ColumnArea> = columns.iter().filter(|c| !c.sections.is_empty()).collect();
    let (right, mut shape) = (bounds.right(), Vec::new());
    let Some(top) = filled.first().map(|column| column.sections[0].2.top()) else {
        return head.into_iter().collect();
    };
    if let Some(head) = head {
        shape.push(Rect::from_min_max(
            head.min,
            pos2(right, top.max(head.bottom())),
        ));
    }
    let bottom = |column: &ColumnArea| column.sections.last().map_or(top, |s| s.2.bottom());
    let lowest = filled.iter().map(|c| bottom(c)).fold(top, f32::max);
    let end = |column: &ColumnArea| {
        let end = bottom(column);
        if lowest - end < STEP { lowest } else { end }
    };
    for (index, column) in filled.iter().enumerate() {
        let next = filled.get(index + 1);
        let limit = next.map_or(right, |next| next.rect.left());
        let gap = if next.is_some() { 18.0 } else { 0.0 };
        let rows: Vec<(f32, f32, f32)> = (column.sections.iter().enumerate())
            .map(|(row, (.., section))| {
                let from = if row == 0 { top } else { section.top() };
                let to = match column.sections.get(row + 1) {
                    Some((.., below)) => below.top(),
                    None => end(column),
                };
                let side = section.right();
                let near = limit - side < STEP + gap;
                (from, to, if near { limit } else { side })
            })
            .collect();
        for (row, &(from, to, mut side)) in rows.iter().enumerate() {
            // A low row takes the width of the one beside it.
            if to - from < STEP {
                let beside = [row.checked_sub(1), Some(row + 1)].into_iter().flatten();
                let beside = beside.filter_map(|row| rows.get(row)).map(|row| row.2);
                side = beside.fold(side, f32::max);
            }
            let left = column.rect.left();
            shape.push(Rect::from_min_max(pos2(left, from), pos2(side, to)));
            // As far down as the next column goes, both are one body.
            if let Some(reach) = next.map(|next| end(next))
                && reach > from
            {
                let to = if reach > to - STEP { to } else { reach };
                shape.push(Rect::from_min_max(pos2(left, from), pos2(limit, to)));
            }
        }
    }
    shape.retain(|rect| rect.is_positive());
    shape
}

/// Lines between the edges of `boxes`, sorted.
fn grid(boxes: &[Rect]) -> (Vec<f32>, Vec<f32>) {
    let lines = |of: fn(&Rect) -> [f32; 2]| {
        let mut lines: Vec<f32> = boxes.iter().flat_map(of).collect();
        lines.sort_by(f32::total_cmp);
        lines.dedup();
        lines
    };
    (
        lines(|b| [b.left(), b.right()]),
        lines(|b| [b.top(), b.bottom()]),
    )
}

fn covers(boxes: &[Rect], (x0, x1): (f32, f32), (y0, y1): (f32, f32)) -> bool {
    boxes
        .iter()
        .any(|b| b.left() <= x0 && b.right() >= x1 && b.top() <= y0 && b.bottom() >= y1)
}

/// `boxes` grown by `by`, on whole points so their edges meet.
pub(super) fn grown(boxes: &[Rect], by: f32) -> Vec<Rect> {
    let round = |b: &Rect| {
        let b = b.expand(by);
        Rect::from_min_max(b.min.round(), b.max.round())
    };
    boxes.iter().map(round).collect()
}

/// The union of `boxes` as boxes that do not overlap, so a translucent fill has one tone.
pub(super) fn bands(boxes: &[Rect]) -> Vec<Rect> {
    let (xs, ys) = grid(boxes);
    let mut out: Vec<Rect> = Vec::new();
    for y in ys.windows(2) {
        let mut open: Option<Rect> = None;
        for x in xs.windows(2) {
            if covers(boxes, (x[0], x[1]), (y[0], y[1])) {
                let run =
                    open.get_or_insert(Rect::from_min_max(pos2(x[0], y[0]), pos2(x[0], y[1])));
                run.max.x = x[1];
            } else {
                out.extend(open.take());
            }
        }
        out.extend(open);
    }
    out
}

/// Outline of the union of `boxes`: closed loops of corners, clockwise on screen.
pub(super) fn outline(boxes: &[Rect]) -> Vec<Vec<Pos2>> {
    let (xs, ys) = grid(boxes);
    let on = |i: isize, j: isize| {
        let (Ok(i), Ok(j)) = (usize::try_from(i), usize::try_from(j)) else {
            return false;
        };
        i + 1 < xs.len()
            && j + 1 < ys.len()
            && covers(boxes, (xs[i], xs[i + 1]), (ys[j], ys[j + 1]))
    };
    type Node = (usize, usize);
    let mut edges: Vec<(Node, Node)> = Vec::new();
    for i in 0..xs.len().saturating_sub(1) {
        for j in 0..ys.len().saturating_sub(1) {
            let (a, b) = (i as isize, j as isize);
            if !on(a, b) {
                continue;
            }
            let sides = [
                (on(a, b - 1), (i, j), (i + 1, j)),
                (on(a + 1, b), (i + 1, j), (i + 1, j + 1)),
                (on(a, b + 1), (i + 1, j + 1), (i, j + 1)),
                (on(a - 1, b), (i, j + 1), (i, j)),
            ];
            edges.extend(
                sides
                    .into_iter()
                    .filter(|side| !side.0)
                    .map(|side| (side.1, side.2)),
            );
        }
    }
    let mut loops = Vec::new();
    while let Some((start, mut at)) = edges.pop() {
        let mut corners = vec![start];
        while at != start {
            let Some(next) = edges.iter().position(|edge| edge.0 == at) else {
                break;
            };
            corners.push(at);
            at = edges.swap_remove(next).1;
        }
        let count = corners.len();
        let turns = |index: &usize| {
            let (before, here) = (corners[(index + count - 1) % count], corners[*index]);
            let after = corners[(index + 1) % count];
            !((before.0 == here.0 && here.0 == after.0)
                || (before.1 == here.1 && here.1 == after.1))
        };
        let point = |index: usize| pos2(xs[corners[index].0], ys[corners[index].1]);
        loops.push((0..count).filter(turns).map(point).collect());
    }
    loops
}

/// Where a piece dropped at `at` joins `panel`, and the mark that shows it: beside a column when it
/// is near one of its sides, otherwise above or below the closest section.
pub(super) fn dock_at(
    at: Pos2,
    panel: usize,
    area: Rect,
    columns: &[ColumnArea],
) -> Option<(Dock, Rect)> {
    if !area.expand2(vec2(26.0, 0.0)).contains(at) {
        return None;
    }
    let line = |x0: f32, x1: f32, y: f32| {
        Rect::from_min_max(pos2(x0, y - 1.5), pos2(x1.max(x0 + 8.0), y + 1.5))
    };
    let filled: Vec<&ColumnArea> = columns.iter().filter(|c| !c.sections.is_empty()).collect();
    let middle = |left: Rect, right: Rect| (left.right() + right.left()) * 0.5;
    let Some(index) = (0..filled.len()).find(|&i| {
        filled
            .get(i + 1)
            .is_none_or(|next| at.x <= middle(filled[i].rect, next.rect))
    }) else {
        let within = Dock::Within {
            panel,
            column: 0,
            row: 0,
        };
        let mark = line(area.left() + 12.0, area.right() - 12.0, area.bottom() - 8.0);
        return Some((within, mark));
    };
    let ColumnArea {
        column,
        rect,
        sections,
    } = filled[index];
    let span = |x: f32| {
        let tops = filled.iter().map(|c| c.rect.top());
        let bottoms = filled.iter().map(|c| c.rect.bottom());
        let (top, bottom) = (
            tops.fold(f32::MAX, f32::min),
            bottoms.fold(f32::MIN, f32::max),
        );
        Rect::from_min_max(pos2(x - 1.5, top), pos2(x + 1.5, bottom))
    };
    let edge = (rect.width() * 0.22).min(44.0);
    if at.x < rect.left() + edge {
        let x = match index.checked_sub(1) {
            Some(before) => middle(filled[before].rect, *rect),
            None => rect.left() - 5.0,
        };
        let beside = Dock::Beside {
            panel,
            column: *column,
        };
        return Some((beside, span(x)));
    }
    if at.x > rect.right() - edge {
        let x = match filled.get(index + 1) {
            Some(next) => middle(*rect, next.rect),
            None => rect.right() + 5.0,
        };
        let beside = Dock::Beside {
            panel,
            column: column + 1,
        };
        return Some((beside, span(x)));
    }
    let within = |row: usize| Dock::Within {
        panel,
        column: *column,
        row,
    };
    let above = sections
        .iter()
        .find(|(.., section)| at.y < section.center().y);
    Some(match (above, sections.last()) {
        (Some((_, row, s)), _) => (within(*row), line(s.left(), s.right(), s.top() - 2.0)),
        (None, Some((_, row, s))) => (within(row + 1), line(s.left(), s.right(), s.bottom() + 2.0)),
        (None, None) => return None,
    })
}

/// Closest corner to `pos` where a box of `size` is on `screen` and out of every zone.
pub(super) fn clear_of(pos: Pos2, size: Vec2, screen: Vec2, zones: &[Rect]) -> Pos2 {
    const GAP: f32 = 4.0;
    let fit = |p: Pos2| {
        let most = (screen - size).max(Vec2::ZERO);
        pos2(p.x.clamp(0.0, most.x), p.y.clamp(0.0, most.y))
    };
    let start = fit(pos);
    let hits = |p: Pos2| {
        let area = Rect::from_min_size(p, size);
        zones.iter().any(|zone| {
            zone.left() < area.right()
                && zone.right() > area.left()
                && zone.top() < area.bottom()
                && zone.bottom() > area.top()
        })
    };
    if !hits(start) {
        return start;
    }
    let mut spots = Vec::new();
    let beside = |from: f32, to: f32, length: f32| [from - length - GAP, to + GAP];
    let xs = zones
        .iter()
        .flat_map(|z| beside(z.left(), z.right(), size.x));
    let xs: Vec<f32> = xs.chain([start.x]).collect();
    let ys = zones
        .iter()
        .flat_map(|z| beside(z.top(), z.bottom(), size.y));
    for y in ys.chain([start.y]) {
        spots.extend(xs.iter().map(|x| pos2(*x, y)));
    }
    spots.retain(|spot| fit(*spot) == *spot && !hits(*spot));
    let closest = spots
        .into_iter()
        .min_by(|a, b| a.distance(start).total_cmp(&b.distance(start)));
    closest.unwrap_or(start)
}

/// Aligns a dragged box with the edges of the screen and of the other boxes when it is close.
/// Returns its corner and the lines it aligned with.
pub(super) fn snapped(
    area: Rect,
    screen: Vec2,
    others: &[Rect],
) -> (Pos2, Option<f32>, Option<f32>) {
    const NEAR: f32 = 9.0;
    let axis = |from: f32, length: f32, whole: f32, lines: Vec<f32>| {
        let ends = [0.0, whole].into_iter().chain(lines);
        let ends = ends.flat_map(|line| [(line, line - from), (line, line - from - length)]);
        let middle = (whole * 0.5, whole * 0.5 - from - length * 0.5);
        ends.chain([middle])
            .filter(|(_, by)| by.abs() < NEAR)
            .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
    };
    let xs = others.iter().flat_map(|o| [o.left(), o.right()]).collect();
    let ys = others.iter().flat_map(|o| [o.top(), o.bottom()]).collect();
    let x = axis(area.left(), area.width(), screen.x, xs);
    let y = axis(area.top(), area.height(), screen.y, ys);
    let by = vec2(x.map_or(0.0, |x| x.1), y.map_or(0.0, |y| y.1));
    (area.min + by, x.map(|x| x.0), y.map(|y| y.0))
}

/// First place from `from` to the right and down where a box of `size` touches no other.
pub(super) fn free_place(from: Pos2, size: Vec2, screen: Vec2, others: &[Rect]) -> Pos2 {
    let room = screen - size;
    let (mut x, step) = (from.x.max(0.0), vec2(40.0, 20.0));
    while x <= room.x {
        let mut y = from.y.max(0.0);
        while y <= room.y {
            let area = Rect::from_min_size(pos2(x, y), size).expand2(vec2(8.0, 10.0));
            if !others.iter().any(|other| other.intersects(area)) {
                return pos2(x, y);
            }
            y += step.y;
        }
        x += step.x;
    }
    clear_of(from, size, screen, &[])
}
