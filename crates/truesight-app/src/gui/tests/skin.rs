use crate::gui::skin::{activate, nine_slice, overlay_surface, pal, palette_of, skin, sync_skin};
use crate::gui::theme::{P_DIRE, P_GEM, Tone};
use crate::session::UiTheme;
use eframe::egui::{self, Color32, Rect, Shape, TextureId, pos2, vec2};

fn slice(rect: Rect, centre: bool) -> egui::Mesh {
    nine_slice(
        TextureId::User(7),
        vec2(200.0, 100.0),
        rect,
        20.0,
        10.0,
        centre,
    )
}

fn quads(mesh: &egui::Mesh) -> Vec<(Rect, egui::Vec2)> {
    let quad =
        |q: &[egui::epaint::Vertex]| (Rect::from_min_max(q[0].pos, q[2].pos), q[2].uv - q[0].uv);
    mesh.vertices.chunks(4).map(quad).collect()
}

#[test]
fn nine_slice_covers_the_card_once_without_stretching_the_setting() {
    let rect = Rect::from_min_size(pos2(5.0, 9.0), vec2(300.0, 120.0));
    let mesh = slice(rect, true);
    assert!(mesh.is_valid());
    assert!(mesh.calc_bounds().min.distance(rect.min) < 1e-3);
    assert!(mesh.calc_bounds().max.distance(rect.max) < 1e-3);
    let quads = quads(&mesh);
    let area: f32 = quads.iter().map(|(r, _)| r.area()).sum();
    assert!(
        (area - rect.area()).abs() < 0.5,
        "patches overlap or leave gaps"
    );
    let (centre, border) = quads.split_last().expect("patches");
    assert_eq!(centre.0, rect.shrink(10.0));
    for (r, uv) in border {
        // Natural scale is half a point per texel (texture 200x100, 20 px corner drawn at 10 pt).
        for stretch in [
            r.width() / (uv.x.abs() * 200.0 * 0.5),
            r.height() / (uv.y.abs() * 100.0 * 0.5),
        ] {
            assert!(
                (0.57..=1.75).contains(&stretch),
                "{r:?} stretched {stretch}"
            );
        }
    }
}

#[test]
fn nine_slice_side_joints_are_seamless() {
    let mesh = slice(
        Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 120.0)),
        false,
    );
    let mut top: Vec<_> = mesh.vertices.iter().filter(|v| v.pos.y == 0.0).collect();
    top.sort_by(|a, b| a.pos.x.total_cmp(&b.pos.x));
    for pair in top
        .windows(2)
        .filter(|p| (p[0].pos.x - p[1].pos.x).abs() < 1e-3)
    {
        assert!(
            (pair[0].uv.x - pair[1].uv.x).abs() < 1e-5,
            "seam at {:?}",
            pair[0].pos
        );
    }
}

#[test]
fn nine_slice_leaves_the_reading_area_open_and_survives_tiny_cards() {
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 120.0));
    let hole = rect.shrink(10.1);
    assert!(
        quads(&slice(rect, false))
            .iter()
            .all(|(r, _)| !r.intersects(hole))
    );
    let tiny = Rect::from_min_size(pos2(0.0, 0.0), vec2(12.0, 8.0));
    assert!(
        tiny.expand(0.01)
            .contains_rect(slice(tiny, true).calc_bounds())
    );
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
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(380.0, 230.0));
    for theme in UiTheme::ALL {
        sync_skin(&ctx, theme);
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

#[test]
fn overlay_controls_are_stones_in_rendered_themes_and_flat_in_the_sober_one() {
    use crate::gui::skin::{StoneState, stone_control};
    let rect = Rect::from_min_size(pos2(3.0, 4.0), vec2(20.0, 18.0));
    let states = [
        StoneState::Disabled,
        StoneState::Idle,
        StoneState::Hovered,
        StoneState::Active,
    ];
    for theme in UiTheme::ALL {
        let _guard = activate(theme);
        let mut looks = Vec::new();
        for state in states {
            let shape = stone_control(rect, pal().accent, state);
            assert_eq!(shape.is_some(), theme.is_rendered(), "{theme:?} {state:?}");
            if let Some(shape) = shape {
                assert_eq!(shape.visual_bounding_rect(), rect, "{theme:?} {state:?}");
                looks.push(format!("{shape:?}"));
            }
        }
        let shown = looks.len();
        looks.dedup();
        assert_eq!(
            looks.len(),
            shown,
            "{theme:?}: every state must look different"
        );
    }
}

#[test]
fn every_theme_font_keeps_the_row_height_and_aligns_figures() {
    let measure = |theme: UiTheme| {
        let ctx = egui::Context::default();
        crate::gui::skin::install_fonts(&ctx, theme);
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        let text = egui::FontId::proportional(12.0);
        let title = crate::gui::skin::display_font(&ctx, 12.0);
        assert_ne!(title.family, text.family, "{theme:?} has a title family");
        ctx.fonts_mut(|f| {
            let digits: Vec<f32> = ('0'..='9').map(|c| f.glyph_width(&text, c)).collect();
            let sample = |f: &mut egui::epaint::text::FontsView<'_>, id: &egui::FontId| {
                "Faceless"
                    .chars()
                    .map(|c| f.glyph_width(id, c))
                    .collect::<Vec<_>>()
            };
            let widths = (sample(f, &text), sample(f, &title));
            (f.row_height(&text), f.row_height(&title), digits, widths)
        })
    };
    let sober = measure(UiTheme::Sober);
    for theme in UiTheme::ALL.into_iter().filter(|t| t.is_rendered()) {
        let (text_h, title_h, digits, widths) = measure(theme);
        assert!(
            (text_h - sober.0).abs() < 0.3,
            "{theme:?}: {text_h} vs {}",
            sober.0
        );
        assert!(
            (title_h - sober.0).abs() < 0.3,
            "{theme:?}: {title_h} vs {}",
            sober.0
        );
        let spread = digits
            .iter()
            .fold(0.0_f32, |m, d| m.max((d - digits[0]).abs()));
        assert!(spread < 0.1, "{theme:?} figures do not align: {digits:?}");
        assert_ne!(widths.0, sober.3.0, "{theme:?} keeps the default text font");
        assert_ne!(
            widths.1, widths.0,
            "{theme:?} title and text are the same font"
        );
    }
}
