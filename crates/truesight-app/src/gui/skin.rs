//! Runtime theme: palette, rendered card frames and fonts of the active [`UiTheme`].
//!
//! The palette is thread-local because `egui` panels are painted immediately on one thread, while the
//! window and the compact overlay may use different themes within the same frame. [`activate`] returns
//! a guard so the previous palette always comes back when the painted surface is done.

use super::theme::{
    P_GEM, P_GEM_DEEP, P_GLINT, P_INDIGO_1, P_INDIGO_2, P_INDIGO_3, P_LINE, P_MUTED, P_SILVER,
    P_VOID,
};
use crate::session::UiTheme;
use eframe::egui::{
    self, Color32, ColorImage, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Mesh,
    Rect, Shape, Stroke, StrokeKind, TextureFilter, TextureHandle, TextureId, TextureOptions,
    TextureWrapMode, Vec2, epaint::Vertex, pos2, vec2,
};
use std::cell::Cell;
use std::sync::Arc;

/// Theme-dependent colours. Data colours (`P_GEM`, `P_DIRE`, `P_NEUTRAL`, `P_CYAN`) are not here:
/// they mean the same in every theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Palette {
    pub(super) theme: UiTheme,
    /// Window backdrop and text on accent fills.
    pub(super) void: Color32,
    /// Opaque surface: modals, popups and badges.
    pub(super) panel: Color32,
    /// Plate behind rows and controls.
    pub(super) plate: Color32,
    /// Raised or hovered plate.
    pub(super) raised: Color32,
    pub(super) line: Color32,
    pub(super) text: Color32,
    pub(super) bright: Color32,
    pub(super) muted: Color32,
    /// Selection and focus.
    pub(super) accent: Color32,
    pub(super) accent_deep: Color32,
}

const GEM: Palette = Palette {
    theme: UiTheme::Gem,
    void: P_VOID,
    panel: P_INDIGO_1,
    plate: P_INDIGO_2,
    raised: P_INDIGO_3,
    line: P_LINE,
    text: P_SILVER,
    bright: P_GLINT,
    muted: P_MUTED,
    accent: P_GEM,
    accent_deep: P_GEM_DEEP,
};

const SOBER: Palette = Palette {
    theme: UiTheme::Sober,
    void: Color32::from_rgb(17, 19, 23),
    panel: Color32::from_rgb(28, 32, 37),
    plate: Color32::from_rgb(37, 42, 48),
    raised: Color32::from_rgb(52, 59, 67),
    line: Color32::from_rgb(66, 74, 83),
    text: Color32::from_rgb(208, 214, 220),
    bright: Color32::from_rgb(246, 248, 250),
    muted: Color32::from_rgb(154, 164, 174),
    accent: Color32::from_rgb(172, 190, 208),
    accent_deep: Color32::from_rgb(92, 108, 124),
};

thread_local! {
    static ACTIVE: Cell<&'static Palette> = const { Cell::new(&GEM) };
}

pub(super) const fn palette_of(theme: UiTheme) -> &'static Palette {
    match theme {
        UiTheme::Gem => &GEM,
        UiTheme::Sober => &SOBER,
    }
}

/// Palette of the surface being painted.
#[inline]
pub(super) fn pal() -> &'static Palette {
    ACTIVE.get()
}

/// Restores the previously active palette on drop.
#[must_use]
pub(super) struct PaletteGuard(&'static Palette);

impl Drop for PaletteGuard {
    fn drop(&mut self) {
        ACTIVE.set(self.0);
    }
}

/// Makes `theme` the active palette until the guard is dropped.
pub(super) fn activate(theme: UiTheme) -> PaletteGuard {
    PaletteGuard(ACTIVE.replace(palette_of(theme)))
}

// ---------------------------------------------------------------------------------------------
// Rendered frames
// ---------------------------------------------------------------------------------------------

/// Rendered frame with the size of its corners, which are never stretched.
#[derive(Clone)]
pub(super) struct FrameSkin {
    texture: TextureHandle,
    /// Corner patch in texture pixels.
    corner_px: f32,
    /// Corner patch on screen, in points.
    corner: f32,
    /// How far the setting reaches outside the card, in points.
    outset: f32,
}

/// Textures of a rendered theme.
#[derive(Clone)]
pub(super) struct ThemeSkin {
    bar: FrameSkin,
    tall: FrameSkin,
    wide: FrameSkin,
    overlay_draft: FrameSkin,
    overlay_build: FrameSkin,
    pub(super) jewel: TextureHandle,
}

const SKIN_KEY: &str = "truesight_theme_skin";
const DISPLAY_FAMILY: &str = "theme_display";

/// Decodes an embedded PNG; `None` keeps the procedural fallback surface.
fn decode_png(bytes: &[u8]) -> Option<ColorImage> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut rgba = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut rgba).ok()?;
    let size = [info.width as usize, info.height as usize];
    (info.color_type == png::ColorType::Rgba && rgba.len() == size[0] * size[1] * 4)
        .then(|| ColorImage::from_rgba_unmultiplied(size, &rgba))
}

fn load_gem_skin(ctx: &egui::Context) -> Option<ThemeSkin> {
    let load = |name: &str, bytes: &[u8], mipmap: bool| {
        let options = TextureOptions {
            magnification: TextureFilter::Linear,
            minification: TextureFilter::Linear,
            wrap_mode: TextureWrapMode::ClampToEdge,
            mipmap_mode: mipmap.then_some(TextureFilter::Linear),
        };
        Some(ctx.load_texture(name, decode_png(bytes)?, options))
    };
    let frame = |name: &str, bytes: &[u8], mipmap, corner_px, corner, outset| {
        Some(FrameSkin {
            texture: load(name, bytes, mipmap)?,
            corner_px,
            corner,
            outset,
        })
    };
    macro_rules! asset {
        ($name:literal) => {
            include_bytes!(concat!("../../assets/themes/gem/", $name, ".png"))
        };
    }
    Some(ThemeSkin {
        bar: frame("gem_bar", asset!("card_bar"), true, 44.0, 18.0, 8.0)?,
        tall: frame("gem_tall", asset!("card_tall"), true, 92.0, 36.0, 11.0)?,
        wide: frame("gem_wide", asset!("card_wide"), true, 92.0, 36.0, 11.0)?,
        overlay_draft: frame(
            "gem_ov_draft",
            asset!("overlay_draft"),
            false,
            62.0,
            40.0,
            8.0,
        )?,
        overlay_build: frame(
            "gem_ov_build",
            asset!("overlay_build"),
            false,
            62.0,
            40.0,
            8.0,
        )?,
        jewel: load("gem_jewel", asset!("jewel"), true)?,
    })
}

/// Loads the rendered textures `theme` needs into `ctx`, or frees them when it needs none.
pub(super) fn sync_skin(ctx: &egui::Context, theme: UiTheme) {
    let id = egui::Id::unique(SKIN_KEY);
    match theme {
        UiTheme::Gem => {
            // `None` is stored after a failed decode so it is not retried every frame.
            let tried = ctx.data(|d| d.get_temp::<Option<Arc<ThemeSkin>>>(id).is_some());
            if !tried {
                let skin = load_gem_skin(ctx).map(Arc::new);
                ctx.data_mut(|d| d.insert_temp(id, skin));
            }
        }
        UiTheme::Sober => ctx.data_mut(|d| d.remove::<Option<Arc<ThemeSkin>>>(id)),
    }
}

/// Rendered textures of the active palette's theme, when it has them.
pub(super) fn skin(ctx: &egui::Context) -> Option<Arc<ThemeSkin>> {
    if pal().theme == UiTheme::Sober {
        return None;
    }
    loaded_skin(ctx)
}

/// Rendered textures resident in `ctx`, whatever the active palette is.
pub(super) fn loaded_skin(ctx: &egui::Context) -> Option<Arc<ThemeSkin>> {
    ctx.data(|d| d.get_temp::<Option<Arc<ThemeSkin>>>(egui::Id::unique(SKIN_KEY)))
        .flatten()
}

/// Builds a nine-slice: corners keep their size, sides stretch along one axis only.
///
/// Every patch is an independent axis-aligned quad, which the Wayland software rasterizer fills on
/// its fast path.
pub(super) fn nine_slice(
    texture: TextureId,
    tex_size: Vec2,
    rect: Rect,
    corner_px: f32,
    corner: f32,
    tint: Color32,
    with_centre: bool,
) -> Mesh {
    let mut mesh = Mesh::with_texture(texture);
    if rect.width() <= 0.0 || rect.height() <= 0.0 || tex_size.x <= 0.0 || tex_size.y <= 0.0 {
        return mesh;
    }
    let corner = corner.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let uv = vec2(corner_px / tex_size.x, corner_px / tex_size.y).min(Vec2::splat(0.5));
    let xs = [
        rect.left(),
        rect.left() + corner,
        rect.right() - corner,
        rect.right(),
    ];
    let ys = [
        rect.top(),
        rect.top() + corner,
        rect.bottom() - corner,
        rect.bottom(),
    ];
    let us = [0.0, uv.x, 1.0 - uv.x, 1.0];
    let vs = [0.0, uv.y, 1.0 - uv.y, 1.0];
    for row in 0..3 {
        for col in 0..3 {
            if row == 1 && col == 1 && !with_centre {
                continue;
            }
            if xs[col + 1] - xs[col] < 0.01 || ys[row + 1] - ys[row] < 0.01 {
                continue;
            }
            let base = mesh.vertices.len() as u32;
            for (dx, dy) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                mesh.vertices.push(Vertex {
                    pos: pos2(xs[col + dx], ys[row + dy]),
                    uv: pos2(us[col + dx], vs[row + dy]),
                    color: tint,
                });
            }
            mesh.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    mesh
}

impl FrameSkin {
    fn shape(&self, rect: Rect, with_centre: bool) -> Shape {
        Shape::mesh(nine_slice(
            self.texture.id(),
            self.texture.size_vec2(),
            rect.expand(self.outset),
            self.corner_px,
            self.corner,
            Color32::WHITE,
            with_centre,
        ))
    }
}

/// Card surface of the active theme, or `None` when the caller must paint its procedural fallback.
pub(super) fn card_surface(ctx: &egui::Context, rect: Rect) -> Option<Shape> {
    if pal().theme == UiTheme::Sober {
        return Some(sober_surface(rect, pal().panel));
    }
    let skin = skin(ctx)?;
    let aspect = rect.width() / rect.height().max(1.0);
    let frame = if rect.height() < 90.0 {
        &skin.bar
    } else if aspect < 1.25 {
        &skin.tall
    } else {
        &skin.wide
    };
    Some(frame.shape(rect, true))
}

fn sober_surface(rect: Rect, fill: Color32) -> Shape {
    let radius = CornerRadius::same(5);
    Shape::Vec(vec![
        Shape::rect_filled(rect, radius, fill),
        Shape::rect_stroke(
            rect,
            radius,
            Stroke::new(1.0_f32, pal().line),
            StrokeKind::Inside,
        ),
    ])
}

/// Overlay backdrop and frame of the active theme. Only the backdrop follows `opacity`: the frame
/// stays solid so the panel edge is always visible over the game.
pub(super) fn overlay_surface(
    ctx: &egui::Context,
    rect: Rect,
    opacity: f32,
    build_view: bool,
) -> Option<Shape> {
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    let fill = |c: Color32| Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha);
    if pal().theme == UiTheme::Sober {
        return Some(sober_surface(rect, fill(Color32::from_rgb(20, 23, 27))));
    }
    let skin = skin(ctx)?;
    let frame = if build_view {
        &skin.overlay_build
    } else {
        &skin.overlay_draft
    };
    Some(Shape::Vec(vec![
        Shape::rect_filled(
            rect.shrink(7.0),
            CornerRadius::same(4),
            fill(Color32::from_rgb(5, 16, 11)),
        ),
        frame.shape(rect, false),
    ]))
}

/// Space the overlay content keeps from the window edge so it never sits on the frame.
pub(super) fn overlay_margin() -> egui::Margin {
    match pal().theme {
        UiTheme::Gem => egui::Margin::symmetric(11, 8),
        UiTheme::Sober => egui::Margin::same(8),
    }
}

// ---------------------------------------------------------------------------------------------
// Fonts
// ---------------------------------------------------------------------------------------------

/// Installs the fonts of `theme`. They become available on the next pass, as `egui` requires.
pub(super) fn install_fonts(ctx: &egui::Context, theme: UiTheme) {
    let mut fonts = FontDefinitions::default();
    let mut display = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if theme == UiTheme::Gem {
        // Titles only: data keeps the default font, whose figures align in columns. Marcellus has no
        // Cyrillic, so Russian titles use the fallback too.
        fonts.font_data.insert(
            "marcellus".to_owned(),
            Arc::new(FontData::from_static(include_bytes!(
                "../../assets/fonts/Marcellus-Regular.ttf"
            ))),
        );
        display.insert(0, "marcellus".to_owned());
    }
    fonts
        .families
        .insert(FontFamily::Name(DISPLAY_FAMILY.into()), display);
    ctx.set_fonts(fonts);
}

/// Title font of the active theme; falls back to the body font until [`install_fonts`] takes effect.
pub(super) fn display_font(ctx: &egui::Context, size: f32) -> FontId {
    let family = FontFamily::Name(DISPLAY_FAMILY.into());
    if ctx.fonts(|f| f.families().contains(&family)) {
        FontId::new(size, family)
    } else {
        FontId::proportional(size)
    }
}
