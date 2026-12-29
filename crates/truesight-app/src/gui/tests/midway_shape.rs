//! Outline of the pieces of the event overlay, and where they join or stay.

use crate::gui::midway_shape::{
    ColumnArea, bands, clear_of, dock_at, free_place, grown, outline, panel_shape, snapped,
};
use crate::session::{Dock, MidwaySection};
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};

fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
    Rect::from_min_max(pos2(x0, y0), pos2(x1, y1))
}

/// Columns of sections one under another, given by their boxes.
fn columns(boxes: &[&[Rect]]) -> Vec<ColumnArea> {
    let column = |(column, sections): (usize, &&[Rect])| ColumnArea {
        column,
        rect: sections.iter().copied().reduce(Rect::union).unwrap(),
        sections: (sections.iter().enumerate())
            .map(|(row, rect)| (MidwaySection::ALL[row], row, *rect))
            .collect(),
    };
    boxes.iter().enumerate().map(column).collect()
}

fn area(boxes: &[Rect]) -> f32 {
    bands(boxes).iter().map(|band| band.area()).sum()
}

#[test]
fn a_row_beside_a_column_makes_an_l_without_empty_corners() {
    // Four icons across, and three down beside them.
    let drawn = columns(&[
        &[rect(0.0, 0.0, 172.0, 40.0)],
        &[rect(180.0, 0.0, 220.0, 130.0)],
    ]);
    let shape = panel_shape(None, &drawn, rect(0.0, 0.0, 220.0, 130.0));
    let loops = outline(&grown(&shape, 10.0));
    assert_eq!(loops.len(), 1, "one body");
    assert_eq!(loops[0].len(), 6, "an L has six corners: {loops:?}");
    let empty = pos2(60.0, 100.0);
    assert!(!grown(&shape, 10.0).iter().any(|part| part.contains(empty)));
    for part in drawn.iter().flat_map(|column| &column.sections) {
        let inside = bands(&shape).into_iter().map(|band| band.intersect(part.2));
        let covered = inside.filter(|rect| rect.is_positive()).map(|r| r.area());
        assert!((covered.sum::<f32>() - part.2.area()).abs() < 1.0);
    }
}

#[test]
fn small_steps_are_evened_out() {
    let drawn = columns(&[
        &[rect(0.0, 0.0, 100.0, 40.0), rect(0.0, 44.0, 80.0, 90.0)],
        &[rect(108.0, 0.0, 200.0, 110.0)],
    ]);
    let shape = panel_shape(None, &drawn, rect(0.0, 0.0, 200.0, 110.0));
    let loops = outline(&grown(&shape, 10.0));
    assert_eq!(loops.len(), 1);
    assert_eq!(loops[0].len(), 4, "{loops:?}");

    // A low and narrow last row does not make a notch.
    let drawn = columns(&[&[rect(0.0, 0.0, 200.0, 90.0), rect(0.0, 94.0, 100.0, 119.0)]]);
    let shape = panel_shape(None, &drawn, rect(0.0, 0.0, 200.0, 119.0));
    assert_eq!(outline(&shape)[0].len(), 4, "{shape:?}");
}

#[test]
fn an_outline_goes_around_clockwise_and_the_bands_do_not_overlap() {
    let boxes = [rect(0.0, 0.0, 100.0, 40.0), rect(30.0, 20.0, 60.0, 90.0)];
    let loops = outline(&boxes);
    assert_eq!(loops.len(), 1);
    // The shoelace sum of a loop is twice its area, positive when it is clockwise on screen.
    let corners = &loops[0];
    let twice: f32 = (0..corners.len())
        .map(|at| (corners[at], corners[(at + 1) % corners.len()]))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    let expected = 100.0 * 40.0 + 30.0 * 50.0;
    assert!((twice * 0.5 - expected).abs() < 0.1, "{twice}");
    assert!((area(&boxes) - expected).abs() < 0.1);
}

#[test]
fn a_piece_joins_beside_near_the_sides_and_within_elsewhere() {
    let drawn = columns(&[
        &[rect(10.0, 10.0, 110.0, 50.0), rect(10.0, 54.0, 110.0, 90.0)],
        &[rect(118.0, 10.0, 218.0, 90.0)],
    ]);
    let whole = rect(0.0, 0.0, 228.0, 100.0);
    let dock = |x: f32, y: f32| dock_at(pos2(x, y), 3, whole, &drawn).map(|dock| dock.0);
    let beside = |column| Some(Dock::Beside { panel: 3, column });
    let within = |column, row| {
        Some(Dock::Within {
            panel: 3,
            column,
            row,
        })
    };
    assert_eq!(dock(12.0, 40.0), beside(0));
    assert_eq!(dock(105.0, 40.0), beside(1));
    assert_eq!(dock(215.0, 40.0), beside(2));
    assert_eq!(dock(60.0, 15.0), within(0, 0));
    assert_eq!(dock(60.0, 45.0), within(0, 1));
    assert_eq!(dock(60.0, 85.0), within(0, 2));
    assert_eq!(dock(300.0, 40.0), None);
    assert_eq!(dock_at(pos2(50.0, 50.0), 0, whole, &[]).unwrap().0, {
        Dock::Within {
            panel: 0,
            column: 0,
            row: 0,
        }
    });
}

#[test]
fn pieces_stay_on_the_screen_out_of_the_zones_and_apart() {
    let screen = vec2(1920.0, 1080.0);
    let size = vec2(200.0, 100.0);
    let zone = rect(300.0, 0.0, 900.0, 80.0);
    let free = clear_of(pos2(400.0, 30.0), size, screen, &[zone]);
    assert!(!Rect::from_min_size(free, size).intersects(zone));
    assert!(free.distance(pos2(400.0, 30.0)) < 80.0, "the closest place");
    let corner = clear_of(pos2(5000.0, -20.0), size, screen, &[zone]);
    assert_eq!(corner, pos2(1720.0, 0.0));
    // Larger than the screen: from its corner.
    assert_eq!(
        clear_of(pos2(9.0, 9.0), vec2(4000.0, 10.0), screen, &[]).x,
        0.0
    );

    let taken = [rect(0.0, 0.0, 500.0, 1080.0)];
    let place = free_place(pos2(100.0, 200.0), size, screen, &taken);
    assert!(!Rect::from_min_size(place, size).intersects(taken[0]));

    let near = Rect::from_min_size(pos2(505.0, 3.0), size);
    let (to, x, y) = snapped(near, screen, &taken);
    assert_eq!((to, x, y), (pos2(500.0, 0.0), Some(500.0), Some(0.0)));
    let far = Rect::from_min_size(pos2(700.0, 300.0), Vec2::splat(50.0));
    assert_eq!(snapped(far, screen, &taken).0, Pos2::new(700.0, 300.0));
}
