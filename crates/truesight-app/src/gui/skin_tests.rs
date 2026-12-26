use super::skin::{activate, nine_slice, overlay_surface, pal, palette_of, skin, sync_skin};
use super::theme::{P_DIRE, P_GEM, Tone};
use crate::session::UiTheme;
use eframe::egui::{self, Color32, Rect, Shape, TextureId, pos2, vec2};

fn slice(rect: Rect, centre: bool) -> egui::Mesh {
    nine_slice(
        TextureId::User(7),
        vec2(200.0, 100.0),
        rect,
        20.0,
        10.0,
        Color32::WHITE,
        centre,
    )
}

#[test]
fn nine_slice_covers_the_card_without_stretching_corners() {
    let rect = Rect::from_min_size(pos2(5.0, 9.0), vec2(300.0, 120.0));
    let mesh = slice(rect, true);
    assert!(mesh.is_valid());
    assert_eq!((mesh.vertices.len(), mesh.indices.len()), (36, 54));
    assert_eq!(mesh.calc_bounds(), rect);
    let area: f32 = mesh
        .vertices
        .chunks(4)
        .map(|q| (q[2].pos.x - q[0].pos.x) * (q[2].pos.y - q[0].pos.y))
        .sum();
    assert!(
        (area - rect.area()).abs() < 0.5,
        "patches overlap or leave gaps"
    );
    for patch in [0, 2, 6, 8] {
        let q = &mesh.vertices[patch * 4..patch * 4 + 4];
        assert!((q[2].pos - q[0].pos - vec2(10.0, 10.0)).length() < 1e-3);
        assert!((q[2].uv - q[0].uv - vec2(0.1, 0.2)).length() < 1e-5);
    }
}

#[test]
fn nine_slice_leaves_the_reading_area_open_and_survives_tiny_cards() {
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 120.0));
    let open = slice(rect, false);
    assert_eq!(open.vertices.len(), 32);
    assert!(
        open.vertices
            .chunks(4)
            .all(|q| { !Rect::from_min_max(q[0].pos, q[2].pos).contains(rect.center()) })
    );
    let tiny = Rect::from_min_size(pos2(0.0, 0.0), vec2(12.0, 8.0));
    assert_eq!(slice(tiny, true).calc_bounds(), tiny);
    assert!(slice(Rect::NOTHING, true).vertices.is_empty());
}

#[test]
fn palette_guard_restores_the_outer_theme_and_data_colours_never_change() {
    assert_eq!(pal().theme, UiTheme::Gem);
    {
        let _app = activate(UiTheme::Sober);
        assert_eq!(pal().theme, UiTheme::Sober);
        {
            let _overlay = activate(UiTheme::Gem);
            assert_eq!(pal().theme, UiTheme::Gem);
        }
        assert_eq!(pal().theme, UiTheme::Sober);
        assert_eq!((Tone::Good.color(), Tone::Bad.color()), (P_GEM, P_DIRE));
    }
    assert_eq!(pal().theme, UiTheme::Gem);
}

#[test]
fn sober_accent_is_not_a_data_colour_and_text_is_legible_in_every_theme() {
    fn lum(c: Color32) -> f32 {
        let f = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    }
    let contrast = |a, b| {
        let (a, b) = (lum(a) + 0.05, lum(b) + 0.05);
        if a > b { a / b } else { b / a }
    };
    assert_ne!(palette_of(UiTheme::Sober).accent, P_GEM);
    for theme in UiTheme::ALL {
        let p = palette_of(theme);
        for (name, fg, bg) in [
            ("text/panel", p.text, p.panel),
            ("text/plate", p.text, p.plate),
            ("muted/panel", p.muted, p.panel),
            ("muted/plate", p.muted, p.plate),
            ("on-accent", p.void, p.accent),
        ] {
            assert!(
                contrast(fg, bg) >= 4.5,
                "{theme:?} {name}: {}",
                contrast(fg, bg)
            );
        }
    }
}

#[test]
fn gem_textures_load_once_and_are_freed_by_the_sober_theme() {
    let ctx = egui::Context::default();
    sync_skin(&ctx, UiTheme::Gem);
    let first = skin(&ctx).expect("embedded gem textures decode");
    sync_skin(&ctx, UiTheme::Gem);
    let again = skin(&ctx).expect("still loaded");
    assert!(std::sync::Arc::ptr_eq(&first, &again));
    sync_skin(&ctx, UiTheme::Sober);
    assert!(skin(&ctx).is_none());
}

#[test]
fn overlay_opacity_changes_the_backdrop_but_not_the_frame() {
    let ctx = egui::Context::default();
    sync_skin(&ctx, UiTheme::Gem);
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(380.0, 230.0));
    for theme in UiTheme::ALL {
        let _guard = activate(theme);
        let parts = |opacity| match overlay_surface(&ctx, rect, opacity, false) {
            Some(Shape::Vec(shapes)) => shapes,
            other => panic!("{theme:?}: unexpected overlay surface {other:?}"),
        };
        let (low, high) = (parts(0.35), parts(0.95));
        assert_ne!(low[0], high[0], "{theme:?} backdrop must follow opacity");
        assert_eq!(low[1], high[1], "{theme:?} frame must not follow opacity");
    }
}
