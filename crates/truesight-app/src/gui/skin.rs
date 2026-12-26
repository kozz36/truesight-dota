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
    /// Metal or rock that sets the stone: rims of overlay controls.
    pub(super) metal: Color32,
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
    metal: Color32::from_rgb(174, 187, 196),
};

const BLOODSTONE: Palette = Palette {
    theme: UiTheme::Bloodstone,
    void: Color32::from_rgb(12, 6, 8),
    panel: Color32::from_rgb(23, 12, 16),
    plate: Color32::from_rgba_premultiplied(20, 9, 12, 208),
    raised: Color32::from_rgb(60, 26, 35),
    line: Color32::from_rgb(87, 48, 57),
    text: Color32::from_rgb(221, 210, 213),
    bright: P_GLINT,
    muted: Color32::from_rgb(179, 160, 165),
    accent: Color32::from_rgb(255, 154, 176),
    accent_deep: Color32::from_rgb(181, 42, 72),
    metal: Color32::from_rgb(201, 191, 195),
};

const OCTARINE: Palette = Palette {
    theme: UiTheme::Octarine,
    void: Color32::from_rgb(10, 6, 13),
    panel: Color32::from_rgb(21, 13, 25),
    plate: Color32::from_rgba_premultiplied(16, 9, 20, 208),
    raised: Color32::from_rgb(55, 31, 63),
    line: Color32::from_rgb(85, 59, 87),
    text: Color32::from_rgb(220, 211, 222),
    bright: P_GLINT,
    muted: Color32::from_rgb(174, 160, 178),
    accent: Color32::from_rgb(243, 165, 238),
    accent_deep: Color32::from_rgb(156, 47, 157),
    metal: Color32::from_rgb(195, 154, 112),
};

const AGHANIM: Palette = Palette {
    theme: UiTheme::Aghanim,
    void: Color32::from_rgb(5, 7, 15),
    panel: Color32::from_rgb(11, 17, 32),
    plate: Color32::from_rgba_premultiplied(7, 11, 23, 208),
    raised: Color32::from_rgb(27, 42, 82),
    line: Color32::from_rgb(53, 70, 111),
    text: Color32::from_rgb(211, 217, 230),
    bright: P_GLINT,
    muted: Color32::from_rgb(159, 169, 191),
    accent: Color32::from_rgb(169, 188, 255),
    accent_deep: Color32::from_rgb(51, 87, 214),
    metal: Color32::from_rgb(220, 174, 88),
};

const ETHEREAL: Palette = Palette {
    theme: UiTheme::Ethereal,
    void: Color32::from_rgb(6, 10, 5),
    panel: Color32::from_rgb(13, 20, 11),
    plate: Color32::from_rgba_premultiplied(9, 14, 7, 208),
    raised: Color32::from_rgb(36, 51, 22),
    line: Color32::from_rgb(68, 84, 47),
    text: Color32::from_rgb(215, 220, 205),
    bright: P_GLINT,
    muted: Color32::from_rgb(163, 171, 149),
    accent: Color32::from_rgb(214, 238, 122),
    accent_deep: Color32::from_rgb(113, 143, 28),
    metal: Color32::from_rgb(184, 156, 96),
};

const AETHER: Palette = Palette {
    theme: UiTheme::Aether,
    void: Color32::from_rgb(4, 10, 16),
    panel: Color32::from_rgb(9, 20, 29),
    plate: Color32::from_rgba_premultiplied(7, 15, 21, 208),
    raised: Color32::from_rgb(22, 50, 74),
    line: Color32::from_rgb(49, 83, 106),
    text: Color32::from_rgb(208, 219, 226),
    bright: P_GLINT,
    muted: Color32::from_rgb(153, 171, 183),
    accent: Color32::from_rgb(143, 214, 251),
    accent_deep: Color32::from_rgb(31, 127, 181),
    metal: Color32::from_rgb(205, 134, 86),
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
    metal: Color32::from_rgb(92, 108, 124),
};

thread_local! {
    static ACTIVE: Cell<&'static Palette> = const { Cell::new(&GEM) };
}

pub(super) const fn palette_of(theme: UiTheme) -> &'static Palette {
    match theme {
        UiTheme::Gem => &GEM,
        UiTheme::Bloodstone => &BLOODSTONE,
        UiTheme::Octarine => &OCTARINE,
        UiTheme::Aghanim => &AGHANIM,
        UiTheme::Ethereal => &ETHEREAL,
        UiTheme::Aether => &AETHER,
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
    /// Distance from the overlay window edge to the middle of its setting, in points.
    overlay_seat: f32,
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

/// Embedded files of a rendered theme and the geometry of its corners.
struct ThemeAssets {
    bar: &'static [u8],
    tall: &'static [u8],
    wide: &'static [u8],
    overlay_draft: &'static [u8],
    overlay_build: &'static [u8],
    jewel: &'static [u8],
    /// Transparent margin around the setting, in render units.
    margin: f32,
    /// How far the corner ornaments reach inside the card, in render units.
    ornament: f32,
    /// Card frame size on screen, in points per texture pixel.
    scale: f32,
    /// Overlay frame size on screen, in points per texture pixel.
    overlay_scale: f32,
    /// Empty pixels around the overlay frame that may fall outside its window. Nothing drawn can:
    /// the window would cut it.
    overlay_bleed: f32,
}

macro_rules! theme_assets {
    ($dir:literal, $margin:literal, $ornament:literal, $scale:literal, $overlay_scale:literal, $overlay_bleed:literal) => {
        ThemeAssets {
            bar: include_bytes!(concat!("../../assets/themes/", $dir, "/card_bar.png")),
            tall: include_bytes!(concat!("../../assets/themes/", $dir, "/card_tall.png")),
            wide: include_bytes!(concat!("../../assets/themes/", $dir, "/card_wide.png")),
            overlay_draft: include_bytes!(concat!(
                "../../assets/themes/",
                $dir,
                "/overlay_draft.png"
            )),
            overlay_build: include_bytes!(concat!(
                "../../assets/themes/",
                $dir,
                "/overlay_build.png"
            )),
            jewel: include_bytes!(concat!("../../assets/themes/", $dir, "/jewel.png")),
            margin: $margin,
            ornament: $ornament,
            scale: $scale,
            overlay_scale: $overlay_scale,
            overlay_bleed: $overlay_bleed,
        }
    };
}

fn assets_of(theme: UiTheme) -> Option<ThemeAssets> {
    Some(match theme {
        UiTheme::Gem => theme_assets!("gem", 28.0, 49.0, 0.391, 0.55, 0.0),
        UiTheme::Bloodstone => theme_assets!("bloodstone", 36.0, 52.0, 0.391, 0.48, 0.0),
        UiTheme::Octarine => theme_assets!("octarine", 36.0, 46.0, 0.27, 0.45, 14.0),
        UiTheme::Aghanim => theme_assets!("aghanim", 36.0, 72.0, 0.36, 0.52, 13.0),
        UiTheme::Ethereal => theme_assets!("ethereal", 36.0, 52.0, 0.391, 0.48, 0.0),
        UiTheme::Aether => theme_assets!("aether", 36.0, 48.0, 0.391, 0.58, 14.0),
        UiTheme::Sober => return None,
    })
}

fn load_texture(
    ctx: &egui::Context,
    name: &str,
    bytes: &[u8],
    mipmap: bool,
) -> Option<TextureHandle> {
    let options = TextureOptions {
        magnification: TextureFilter::Linear,
        minification: TextureFilter::Linear,
        wrap_mode: TextureWrapMode::ClampToEdge,
        mipmap_mode: mipmap.then_some(TextureFilter::Linear),
    };
    Some(ctx.load_texture(name, decode_png(bytes)?, options))
}

fn load_skin(ctx: &egui::Context, theme: UiTheme) -> Option<ThemeSkin> {
    // Texture pixels per render unit used when the assets were cut.
    const CARD_PX: f32 = 1.2;
    const BAR_PX: f32 = 1.1;
    const OVERLAY_PX: f32 = 0.8;
    let files = assets_of(theme)?;
    // `inset`: distance from the card edge to the centre line of the setting, in points.
    let frame = |name, bytes, mipmap, px: f32, margin: f32, ornament: f32, scale: f32, inset| {
        let corner_px = (margin + ornament) * px;
        Some(FrameSkin {
            texture: load_texture(ctx, name, bytes, mipmap)?,
            corner_px,
            corner: corner_px * scale,
            outset: margin * px * scale - inset,
        })
    };
    let (m, o, s) = (files.margin, files.ornament, files.scale);
    let overlay_scale = files.overlay_scale;
    let overlay_inset = (m * OVERLAY_PX - files.overlay_bleed) * overlay_scale;
    // The rock of the default theme is thin enough to sit further in.
    let inset = if theme == UiTheme::Gem { 2.0 } else { 0.0 };
    Some(ThemeSkin {
        bar: frame("skin_bar", files.bar, true, BAR_PX, 20.0, 20.0, 0.41, 1.0)?,
        tall: frame("skin_tall", files.tall, true, CARD_PX, m, o, s, inset)?,
        wide: frame("skin_wide", files.wide, true, CARD_PX, m, o, s, inset)?,
        overlay_draft: frame(
            "skin_overlay_draft",
            files.overlay_draft,
            false,
            OVERLAY_PX,
            m,
            o,
            overlay_scale,
            overlay_inset,
        )?,
        overlay_build: frame(
            "skin_overlay_build",
            files.overlay_build,
            false,
            OVERLAY_PX,
            m,
            o,
            overlay_scale,
            overlay_inset,
        )?,
        overlay_seat: overlay_inset,
        jewel: load_texture(ctx, "skin_jewel", files.jewel, true)?,
    })
}

/// Small jewels of every rendered theme for the picker, one cell per theme in [`UiTheme::ALL`] order.
/// Loaded the first time the picker is shown.
pub(super) fn thumbnails(ctx: &egui::Context) -> Option<TextureHandle> {
    let id = egui::Id::unique("truesight_theme_thumbnails");
    if let Some(cached) = ctx.data(|d| d.get_temp::<Option<TextureHandle>>(id)) {
        return cached;
    }
    let bytes = include_bytes!("../../assets/themes/thumbs.png");
    let texture = load_texture(ctx, "theme_thumbnails", bytes, true);
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

/// Skin resident in a context, tagged with the theme it belongs to. `None` records a failed decode so
/// it is not retried every frame.
type ResidentSkin = (UiTheme, Option<Arc<ThemeSkin>>);

/// Loads the rendered textures `theme` needs into `ctx` and frees those of any other theme, so at most
/// one theme is resident.
pub(super) fn sync_skin(ctx: &egui::Context, theme: UiTheme) {
    let id = egui::Id::unique(SKIN_KEY);
    if ctx.data(|d| d.get_temp::<ResidentSkin>(id).is_some_and(|s| s.0 == theme)) {
        return;
    }
    ctx.data_mut(|d| d.remove::<ResidentSkin>(id));
    if theme.is_rendered() {
        let resident: ResidentSkin = (theme, load_skin(ctx, theme).map(Arc::new));
        ctx.data_mut(|d| d.insert_temp(id, resident));
    }
}

/// Rendered textures of the active palette's theme, when it has them and they are resident.
pub(super) fn skin(ctx: &egui::Context) -> Option<Arc<ThemeSkin>> {
    let (theme, skin) = ctx.data(|d| d.get_temp::<ResidentSkin>(egui::Id::unique(SKIN_KEY)))?;
    skin.filter(|_| theme == pal().theme)
}

/// Splits one axis of a nine-slice into `(start, end, uv_start, uv_end)` spans: corner, side, corner.
///
/// Sides longer than their artwork repeat it mirrored, so details keep their proportions and every
/// joint is seamless.
fn axis_spans(
    from: f32,
    to: f32,
    corner: f32,
    corner_uv: f32,
    tex_px: f32,
    scale: f32,
) -> Vec<[f32; 4]> {
    let mut spans = vec![[from, from + corner, 0.0, corner_uv]];
    let side = to - from - 2.0 * corner;
    if side > 0.01 {
        let artwork = (tex_px * (1.0 - 2.0 * corner_uv) * scale).max(1.0);
        // An odd count, so the last copy also meets its corner; the closest to natural size.
        let ratio = side / artwork;
        let mut count = 1_usize;
        while count < 15 && ratio * ratio > (count * (count + 2)) as f32 {
            count += 2;
        }
        let step = side / count as f32;
        for i in 0..count {
            let start = from + corner + step * i as f32;
            let (u0, u1) = if i % 2 == 0 {
                (corner_uv, 1.0 - corner_uv)
            } else {
                (1.0 - corner_uv, corner_uv)
            };
            spans.push([start, start + step, u0, u1]);
        }
    }
    spans.push([to - corner, to, 1.0 - corner_uv, 1.0]);
    spans
}

/// Builds a nine-slice: corners keep their size and sides repeat along one axis only.
///
/// Every patch is an independent axis-aligned quad, which the Wayland software rasterizer fills on
/// its fast path.
pub(super) fn nine_slice(
    texture: TextureId,
    tex_size: Vec2,
    rect: Rect,
    corner_px: f32,
    corner: f32,
    with_centre: bool,
) -> Mesh {
    let mut mesh = Mesh::with_texture(texture);
    if rect.width() <= 0.0 || rect.height() <= 0.0 || tex_size.x <= 0.0 || tex_size.y <= 0.0 {
        return mesh;
    }
    let scale = corner / corner_px.max(1.0);
    let corner = corner.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let uv = vec2(corner_px / tex_size.x, corner_px / tex_size.y).min(Vec2::splat(0.5));
    let mut quad = |[x0, x1, u0, u1]: [f32; 4], [y0, y1, v0, v1]: [f32; 4]| {
        let base = mesh.vertices.len() as u32;
        for (x, y, u, v) in [
            (x0, y0, u0, v0),
            (x1, y0, u1, v0),
            (x1, y1, u1, v1),
            (x0, y1, u0, v1),
        ] {
            mesh.vertices.push(Vertex {
                pos: pos2(x, y),
                uv: pos2(u, v),
                color: Color32::WHITE,
            });
        }
        mesh.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    };
    let xs = axis_spans(rect.left(), rect.right(), corner, uv.x, tex_size.x, scale);
    let ys = axis_spans(rect.top(), rect.bottom(), corner, uv.y, tex_size.y, scale);
    let (last_x, last_y) = (xs.len() - 1, ys.len() - 1);
    for (col, x) in xs.iter().enumerate() {
        quad(*x, ys[0]);
        quad(*x, ys[last_y]);
        if col == 0 || col == last_x {
            for y in &ys[1..last_y] {
                quad(*x, *y);
            }
        }
    }
    let inner = rect.shrink(corner);
    if with_centre && inner.width() > 0.01 && inner.height() > 0.01 {
        // The interior is one continuous piece of stone: repeating it would show the pattern.
        quad(
            [inner.left(), inner.right(), uv.x, 1.0 - uv.x],
            [inner.top(), inner.bottom(), uv.y, 1.0 - uv.y],
        );
    }
    mesh
}

impl FrameSkin {
    fn shape(&self, rect: Rect, with_centre: bool) -> Shape {
        Shape::mesh(self.mesh(rect, with_centre))
    }

    fn mesh(&self, rect: Rect, with_centre: bool) -> Mesh {
        nine_slice(
            self.texture.id(),
            self.texture.size_vec2(),
            rect.expand(self.outset),
            self.corner_px,
            self.corner,
            with_centre,
        )
    }
}

/// Card surface of the active theme, or `None` when the caller must paint its procedural fallback.
pub(super) fn card_surface(ctx: &egui::Context, rect: Rect) -> Option<Shape> {
    if pal().theme == UiTheme::Sober {
        return Some(sober_surface(rect, pal().panel));
    }
    let skin = skin(ctx)?;
    Some(skin.card_frame(rect).shape(rect, true))
}

/// Tinted copy of a card's frame, shifted by `offset`, without its interior.
pub(super) fn card_ghost(
    ctx: &egui::Context,
    rect: Rect,
    offset: Vec2,
    tint: Color32,
) -> Option<Shape> {
    let skin = skin(ctx)?;
    let mut mesh = skin.card_frame(rect).mesh(rect.translate(offset), false);
    for vertex in &mut mesh.vertices {
        vertex.color = tint;
    }
    Some(Shape::mesh(mesh))
}

impl ThemeSkin {
    fn card_frame(&self, rect: Rect) -> &FrameSkin {
        let aspect = rect.width() / rect.height().max(1.0);
        if rect.height() < 90.0 {
            &self.bar
        } else if aspect < 1.25 {
            &self.tall
        } else {
            &self.wide
        }
    }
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
    let backdrop = match pal().theme {
        UiTheme::Gem => Color32::from_rgb(5, 16, 11),
        _ => pal().void,
    };
    let skin = skin(ctx)?;
    // The lens frame has bevelled corners: the backdrop must not show past them.
    let radius = CornerRadius::same(if pal().theme == UiTheme::Aether {
        14
    } else {
        4
    });
    let frame = if build_view {
        &skin.overlay_build
    } else {
        &skin.overlay_draft
    };
    let fit = overlay_frame_fit(rect.size(), build_view);
    let frame = FrameSkin {
        corner: frame.corner * fit,
        outset: frame.outset * fit,
        ..frame.clone()
    };
    Some(Shape::Vec(vec![
        Shape::rect_filled(rect.shrink(skin.overlay_seat * fit), radius, fill(backdrop)),
        frame.shape(rect, false),
    ]))
}

/// Size of the overlay frame relative to its full size: thinner in windows below the default size, so
/// small overlays keep their room for data.
fn overlay_frame_fit(window: Vec2, build_view: bool) -> f32 {
    let full = if build_view {
        vec2(420.0, 168.0)
    } else {
        vec2(380.0, 230.0)
    };
    let ratio = (window.x / full.x).min(window.y / full.y);
    (1.0 - 1.9 * (1.0 - ratio)).clamp(0.6, 1.0)
}

/// Space the overlay content keeps from the edges of its window: more than the thickness of the
/// frame, so nothing ever sits on it.
pub(super) fn overlay_margin(window: Vec2, build_view: bool) -> egui::Margin {
    let thickness = match pal().theme {
        UiTheme::Sober => return egui::Margin::same(8),
        // Their corner shards reach the window edge, which pushes the setting further in.
        UiTheme::Bloodstone => 23.0,
        UiTheme::Ethereal => 24.0,
        _ => 20.0,
    };
    egui::Margin::same((thickness * overlay_frame_fit(window, build_view)).ceil() as i8)
}

/// How lit a stone control is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum StoneState {
    Disabled,
    Idle,
    Hovered,
    Active,
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let ch = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    Color32::from_rgb(ch(a.r(), b.r()), ch(a.g(), b.g()), ch(a.b(), b.b()))
}

/// Body of an overlay control: a small cut stone of the active theme in its metal rim. `lit` is the
/// colour of the active stone. The Sober theme has none and returns `None`.
///
/// Only solid axis-aligned rectangles, which the Wayland software rasterizer fills on its fast path.
pub(super) fn stone_control(rect: Rect, lit: Color32, state: StoneState) -> Option<Shape> {
    let p = pal();
    if !p.theme.is_rendered() {
        return None;
    }
    let (body, rim) = match state {
        StoneState::Disabled => (mix(p.void, p.accent_deep, 0.10), mix(p.void, p.metal, 0.30)),
        StoneState::Idle => (mix(p.void, p.accent_deep, 0.36), mix(p.void, p.metal, 0.72)),
        StoneState::Hovered => (mix(p.void, p.accent_deep, 0.62), p.metal),
        StoneState::Active => (lit, mix(p.metal, Color32::WHITE, 0.35)),
    };
    let stone = rect.shrink(1.0);
    let table = Rect::from_min_max(
        stone.min,
        pos2(stone.right(), stone.top() + stone.height() * 0.45),
    );
    let glint = Rect::from_min_max(stone.min, pos2(stone.right(), stone.top() + 1.0));
    let base = Rect::from_min_max(pos2(stone.left(), stone.bottom() - 2.0), stone.max);
    let square = CornerRadius::ZERO;
    // The rim is a cross of two rectangles, which leaves its corners cut.
    let mut parts = vec![
        Shape::rect_filled(rect.shrink2(vec2(1.0, 0.0)), square, rim),
        Shape::rect_filled(rect.shrink2(vec2(0.0, 1.0)), square, rim),
        Shape::rect_filled(stone, square, body),
    ];
    if state != StoneState::Disabled {
        parts.extend([
            Shape::rect_filled(table, square, mix(body, Color32::WHITE, 0.10)),
            Shape::rect_filled(glint, square, mix(body, Color32::WHITE, 0.42)),
            Shape::rect_filled(base, square, mix(body, p.void, 0.35)),
        ]);
    }
    Some(Shape::Vec(parts))
}

pub(super) fn overlay_icon_button(
    ui: &mut egui::Ui,
    size: Vec2,
    accent: Color32,
    active: bool,
    hover_text: &str,
    paint_icon: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let bg = if active || resp.hovered() {
        super::surfaces::translucent(pal().raised, 155)
    } else {
        super::surfaces::translucent(pal().plate, 72)
    };
    let border = if active || resp.hovered() {
        accent
    } else {
        super::surfaces::translucent(pal().line, 130)
    };
    let fg = if active || resp.hovered() {
        accent
    } else {
        pal().bright
    };
    let painter = ui.painter();
    let state = if resp.hovered() || active {
        StoneState::Hovered
    } else {
        StoneState::Idle
    };
    if let Some(stone) = stone_control(rect, accent, state) {
        painter.add(stone);
    } else {
        painter.rect_filled(rect, CornerRadius::same(3), bg);
        painter.rect_stroke(
            rect,
            CornerRadius::same(3),
            egui::Stroke::new(1.0_f32, border),
            egui::StrokeKind::Inside,
        );
    }
    paint_icon(painter, rect, fg);
    resp.on_hover_text(hover_text)
}

/// Adds a text button of the overlay, set as a stone in rendered themes and flat in the Sober one.
pub(super) fn stone_button(
    ui: &mut egui::Ui,
    label: egui::RichText,
    active: bool,
    enabled: bool,
    min_size: Vec2,
) -> egui::Response {
    let p = pal();
    let text = match (enabled, active) {
        (false, _) => p.muted,
        (true, true) => p.void,
        (true, false) => p.text,
    };
    let rendered = p.theme.is_rendered();
    let (fill, line) = match (rendered, active) {
        (true, _) => (Color32::TRANSPARENT, Color32::TRANSPARENT),
        (false, true) => (p.accent, p.accent),
        (false, false) => (
            super::surfaces::translucent(p.plate, 76),
            super::surfaces::translucent(p.line, 130),
        ),
    };
    let body = ui.painter().add(Shape::Noop);
    let button = egui::Button::new(label.color(text))
        .fill(fill)
        .stroke(egui::Stroke::new(1.0_f32, line))
        .corner_radius(CornerRadius::same(3))
        .min_size(min_size);
    let resp = ui.add_enabled(enabled, button);
    let state = match (enabled, active) {
        (false, _) => StoneState::Disabled,
        (true, true) => StoneState::Active,
        (true, false) if resp.hovered() => StoneState::Hovered,
        (true, false) => StoneState::Idle,
    };
    if let Some(shape) = stone_control(resp.rect, p.accent, state) {
        ui.painter().set(body, shape);
    }
    resp
}

// ---------------------------------------------------------------------------------------------
// Fonts
// ---------------------------------------------------------------------------------------------

/// Title and text fonts of `theme`, both cut by `assets/fonts/build_fonts.py`.
fn font_files(theme: UiTheme) -> Option<[&'static [u8]; 2]> {
    macro_rules! files {
        ($theme:literal) => {
            Some([
                include_bytes!(concat!("../../assets/fonts/", $theme, "-title.ttf")),
                include_bytes!(concat!("../../assets/fonts/", $theme, "-text.ttf")),
            ])
        };
    }
    match theme {
        UiTheme::Gem => files!("gem"),
        UiTheme::Bloodstone => files!("bloodstone"),
        UiTheme::Octarine => files!("octarine"),
        UiTheme::Aghanim => files!("aghanim"),
        UiTheme::Ethereal => files!("ethereal"),
        UiTheme::Aether => files!("aether"),
        UiTheme::Sober => None,
    }
}

/// Installs the fonts of `theme`. They become available on the next pass, as `egui` requires.
/// Glyphs a theme font lacks (Cyrillic in some) come from the default fonts.
pub(super) fn install_fonts(ctx: &egui::Context, theme: UiTheme) {
    let mut fonts = FontDefinitions::default();
    if let Some([_, text]) = font_files(theme) {
        add_font(&mut fonts, "theme_text", text);
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, "theme_text".to_owned());
        }
    }
    let mut display = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if let Some([title, _]) = font_files(theme) {
        add_font(&mut fonts, "theme_title", title);
        display.insert(0, "theme_title".to_owned());
    }
    fonts
        .families
        .insert(FontFamily::Name(DISPLAY_FAMILY.into()), display);
    ctx.set_fonts(fonts);
}

fn add_font(fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]) {
    let data = Arc::new(FontData::from_static(bytes));
    fonts.font_data.insert(name.to_owned(), data);
}

/// `text` in the title font of the active theme: card titles, hero names, medals and the score.
pub(super) fn title_text(ui: &egui::Ui, text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text).font(display_font(ui.ctx(), size))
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
