//! CPU rasteriser of the Wayland overlay.

use crate::gui::overlay_raster::OverlayRasterizer;
use eframe::egui::{
    self, Color32, ColorImage, Mesh, Rect, TextureFilter, TextureId, TextureOptions, TexturesDelta,
    epaint::Vertex, pos2, vec2,
};

fn push_quad(mesh: &mut Mesh, rect: Rect, uv_rect: Rect, color: Color32) {
    let base = mesh.vertices.len() as u32;
    mesh.vertices.extend_from_slice(&[
        Vertex {
            pos: rect.left_top(),
            uv: uv_rect.left_top(),
            color,
        },
        Vertex {
            pos: rect.right_top(),
            uv: uv_rect.right_top(),
            color,
        },
        Vertex {
            pos: rect.right_bottom(),
            uv: uv_rect.right_bottom(),
            color,
        },
        Vertex {
            pos: rect.left_bottom(),
            uv: uv_rect.left_bottom(),
            color,
        },
    ]);
    mesh.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

#[test]
fn rasterizer_renders_solid_blended_and_clipped_quads_in_argb8888() {
    let mut raster = OverlayRasterizer::new();
    let white_tex = TextureId::Managed(0);
    let mut delta = TexturesDelta::default();
    delta.push(
        white_tex,
        egui::epaint::ImageDelta::full(
            ColorImage::filled([1, 1], Color32::WHITE),
            TextureOptions::NEAREST,
        ),
    );
    raster.apply_textures_delta(&mut delta);

    let mut mesh = Mesh::with_texture(white_tex);
    // Solid premultiplied opaque green rect in [2..6, 2..6]
    let green = Color32::from_rgba_premultiplied(10, 200, 40, 255);
    push_quad(
        &mut mesh,
        Rect::from_min_max(pos2(2.0, 2.0), pos2(6.0, 6.0)),
        Rect::ZERO,
        green,
    );
    // Semi-transparent red rect [3..8, 3..8], clipped strictly to x < 5
    let red_half = Color32::from_rgba_premultiplied(100, 0, 0, 128);
    let mut clipped_mesh = Mesh::with_texture(white_tex);
    push_quad(
        &mut clipped_mesh,
        Rect::from_min_max(pos2(3.0, 3.0), pos2(8.0, 8.0)),
        Rect::ZERO,
        red_half,
    );

    let primitives = vec![
        egui::ClippedPrimitive {
            clip_rect: Rect::from_min_max(pos2(0.0, 0.0), pos2(10.0, 10.0)),
            primitive: egui::epaint::Primitive::Mesh(mesh),
        },
        egui::ClippedPrimitive {
            clip_rect: Rect::from_min_max(pos2(0.0, 0.0), pos2(5.0, 10.0)),
            primitive: egui::epaint::Primitive::Mesh(clipped_mesh),
        },
    ];

    let bytes = raster
        .rasterize_if_dirty(10, 10, 1.0, &primitives)
        .expect("first frame must rasterize");
    assert_eq!(bytes.len(), 10 * 10 * 4);

    // Pixel (0, 0) outside any rect -> transparent [0,0,0,0]
    assert_eq!(&bytes[0..4], &[0, 0, 0, 0]);

    // Pixel (2, 2) -> solid green [B=40, G=200, R=10, A=255]
    let p22 = (2 * 10 + 2) * 4;
    assert_eq!(&bytes[p22..p22 + 4], &[40, 200, 10, 255]);

    // Pixel (3, 3) -> semi-transparent red over solid green:
    // out_c = src_c + (dst_c * (255 - 128) + 127) / 255
    let p33 = (3 * 10 + 3) * 4;
    let inv_a = 255_u32 - 128;
    let exp_b = (40 * inv_a + 127) / 255;
    let exp_g = (200 * inv_a + 127) / 255;
    let exp_r = 100 + (10 * inv_a + 127) / 255;
    assert!((bytes[p33] as i32 - exp_b as i32).abs() <= 1);
    assert!((bytes[p33 + 1] as i32 - exp_g as i32).abs() <= 1);
    assert!((bytes[p33 + 2] as i32 - exp_r as i32).abs() <= 1);
    assert_eq!(bytes[p33 + 3], 255);

    // Pixel (5, 3) -> strictly clipped out of red rect, remains solid green
    let p53 = (3 * 10 + 5) * 4;
    assert_eq!(&bytes[p53..p53 + 4], &[40, 200, 10, 255]);

    // Pixel (6, 4) -> outside both green and clipped red -> transparent
    let p64 = (4 * 10 + 6) * 4;
    assert_eq!(&bytes[p64..p64 + 4], &[0, 0, 0, 0]);

    // Identical second call must skip rasterization (dirty hash match)
    assert!(
        raster
            .rasterize_if_dirty(10, 10, 1.0, &primitives)
            .is_none()
    );

    // Invalidating must force re-rasterization on an identical frame (e.g. after Hide -> Show)
    raster.invalidate();
    assert!(
        raster
            .rasterize_if_dirty(10, 10, 1.0, &primitives)
            .is_some()
    );
}

#[test]
fn rasterizer_supports_partial_texture_delta_and_free() {
    let mut raster = OverlayRasterizer::new();
    let tex_id = TextureId::Managed(7);
    let mut delta1 = TexturesDelta::default();
    delta1.push(
        tex_id,
        egui::epaint::ImageDelta::full(
            ColorImage::filled([4, 4], Color32::from_rgba_premultiplied(10, 20, 30, 255)),
            TextureOptions {
                magnification: TextureFilter::Nearest,
                minification: TextureFilter::Nearest,
                ..Default::default()
            },
        ),
    );
    raster.apply_textures_delta(&mut delta1);
    assert_eq!(raster.texture_count(), 1);

    // Patch pixel [2, 1] only
    let mut delta2 = TexturesDelta::default();
    delta2.push(
        tex_id,
        egui::epaint::ImageDelta::partial(
            [2, 1],
            ColorImage::filled([1, 1], Color32::from_rgba_premultiplied(200, 210, 220, 255)),
            TextureOptions {
                magnification: TextureFilter::Nearest,
                minification: TextureFilter::Nearest,
                ..Default::default()
            },
        ),
    );
    raster.apply_textures_delta(&mut delta2);

    let mut mesh = Mesh::with_texture(tex_id);
    push_quad(
        &mut mesh,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(4.0, 4.0)),
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    let prims = vec![egui::ClippedPrimitive {
        clip_rect: Rect::from_min_max(pos2(0.0, 0.0), pos2(4.0, 4.0)),
        primitive: egui::epaint::Primitive::Mesh(mesh),
    }];
    let bytes = raster.rasterize_if_dirty(4, 4, 1.0, &prims).unwrap();
    let patched = 6 * 4;
    let untouched = 0;
    assert_eq!(&bytes[patched..patched + 4], &[220, 210, 200, 255]);
    assert_eq!(&bytes[untouched..untouched + 4], &[30, 20, 10, 255]);

    let mut free_delta = TexturesDelta::default();
    free_delta.free(tex_id);
    raster.apply_textures_delta(&mut free_delta);
    assert_eq!(raster.texture_count(), 0);
}

#[test]
fn rasterizer_clears_buffer_on_resize_without_stale_noise() {
    let mut raster = OverlayRasterizer::new();
    let white_tex = TextureId::Managed(0);
    let mut delta = TexturesDelta::default();
    delta.push(
        white_tex,
        egui::epaint::ImageDelta::full(
            ColorImage::filled([1, 1], Color32::WHITE),
            TextureOptions::NEAREST,
        ),
    );
    raster.apply_textures_delta(&mut delta);

    let mut solid_mesh = Mesh::with_texture(white_tex);
    push_quad(
        &mut solid_mesh,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(10.0, 10.0)),
        Rect::ZERO,
        Color32::from_rgba_premultiplied(20, 220, 80, 255),
    );
    let prims1 = vec![egui::ClippedPrimitive {
        clip_rect: Rect::from_min_max(pos2(0.0, 0.0), pos2(10.0, 10.0)),
        primitive: egui::epaint::Primitive::Mesh(solid_mesh),
    }];
    let first = raster.rasterize_if_dirty(10, 10, 1.0, &prims1).unwrap();
    assert!(first.as_chunks::<4>().0.iter().all(|px| px[3] == 255));

    // Grow width & shrink height with only a tiny 2x2 quad in top-left.
    let mut small_mesh = Mesh::with_texture(white_tex);
    push_quad(
        &mut small_mesh,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(2.0, 2.0)),
        Rect::ZERO,
        Color32::from_rgba_premultiplied(50, 100, 150, 255),
    );
    let prims2 = vec![egui::ClippedPrimitive {
        clip_rect: Rect::from_min_max(pos2(0.0, 0.0), pos2(14.0, 8.0)),
        primitive: egui::epaint::Primitive::Mesh(small_mesh),
    }];
    let resized = raster.rasterize_if_dirty(14, 8, 1.0, &prims2).unwrap();
    assert_eq!(resized.len(), 14 * 8 * 4);
    for y in 0..8 {
        for x in 0..14 {
            let off = (y * 14 + x) * 4;
            if x < 2 && y < 2 {
                assert_eq!(&resized[off..off + 4], &[150, 100, 50, 255]);
            } else {
                assert_eq!(
                    &resized[off..off + 4],
                    &[0, 0, 0, 0],
                    "stale pixel survived resize at ({x}, {y})"
                );
            }
        }
    }
}

#[test]
fn rasterizer_textured_semi_transparent_quad_has_no_diagonal_seam() {
    let mut raster = OverlayRasterizer::new();
    let tex_id = TextureId::User(7);
    let mut delta = TexturesDelta::default();
    delta.push(
        tex_id,
        egui::epaint::ImageDelta::full(
            ColorImage::filled([2, 2], Color32::from_rgba_premultiplied(100, 50, 25, 128)),
            TextureOptions::NEAREST,
        ),
    );
    raster.apply_textures_delta(&mut delta);

    let quad = Rect::from_min_max(pos2(0.0, 0.0), pos2(8.0, 8.0));
    let uvs = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let mut mesh_a = Mesh::with_texture(tex_id);
    push_quad(&mut mesh_a, quad, uvs, Color32::WHITE);
    let prims_a = vec![egui::ClippedPrimitive {
        clip_rect: quad,
        primitive: egui::epaint::Primitive::Mesh(mesh_a),
    }];
    let buf_a = raster
        .rasterize_if_dirty(8, 8, 1.0, &prims_a)
        .expect("textured 8x8 quad must rasterize");
    for y in 0..8 {
        for x in 0..8 {
            let alpha = buf_a[(y * 8 + x) * 4 + 3];
            assert_eq!(
                alpha, 128,
                "diagonal/fill mismatch at ({x}, {y}) in standard split: got alpha {alpha}"
            );
        }
    }

    // Also test the alternate diagonal split [0, 1, 3, 1, 2, 3].
    let mut mesh_b = Mesh::with_texture(tex_id);
    push_quad(&mut mesh_b, quad, uvs, Color32::WHITE);
    mesh_b.indices = vec![0, 1, 3, 1, 2, 3];
    let prims_b = vec![egui::ClippedPrimitive {
        clip_rect: quad,
        primitive: egui::epaint::Primitive::Mesh(mesh_b),
    }];
    raster.invalidate();
    let buf_b = raster
        .rasterize_if_dirty(8, 8, 1.0, &prims_b)
        .expect("alternate-diagonal textured 8x8 quad must rasterize");
    for y in 0..8 {
        for x in 0..8 {
            let alpha = buf_b[(y * 8 + x) * 4 + 3];
            assert_eq!(
                alpha, 128,
                "diagonal/fill mismatch at ({x}, {y}) in alternate split: got alpha {alpha}"
            );
        }
    }
}

#[test]
fn overlay_rasterizer_tiles_repeat_wrapped_textures_seamlessly() {
    let mut raster = OverlayRasterizer::new();
    let tex_id = TextureId::Managed(42);
    let checkerboard = ColorImage {
        size: [2, 2],
        source_size: vec2(2.0, 2.0),
        pixels: vec![
            Color32::from_rgba_premultiplied(240, 240, 240, 255),
            Color32::from_rgba_premultiplied(20, 20, 20, 255),
            Color32::from_rgba_premultiplied(20, 20, 20, 255),
            Color32::from_rgba_premultiplied(240, 240, 240, 255),
        ],
    };
    let mut delta = TexturesDelta::default();
    delta.push(
        tex_id,
        egui::epaint::ImageDelta::full(
            checkerboard,
            TextureOptions {
                magnification: TextureFilter::Nearest,
                minification: TextureFilter::Nearest,
                wrap_mode: egui::TextureWrapMode::Repeat,
                mipmap_mode: None,
            },
        ),
    );
    raster.apply_textures_delta(&mut delta);

    let mut mesh = Mesh::with_texture(tex_id);
    push_quad(
        &mut mesh,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(4.0, 4.0)),
        Rect::from_min_max(pos2(0.0, 0.0), pos2(2.0, 2.0)),
        Color32::WHITE,
    );
    let prims = vec![egui::ClippedPrimitive {
        clip_rect: Rect::from_min_max(pos2(0.0, 0.0), pos2(4.0, 4.0)),
        primitive: egui::epaint::Primitive::Mesh(mesh),
    }];
    let bytes = raster.rasterize_if_dirty(4, 4, 1.0, &prims).unwrap();
    // Row 0 wraps checkerboard [bright, dark, bright, dark] instead of clamping to the edge texel.
    let p0 = 0;
    let p1 = 4;
    let p2 = 8;
    let p3 = 12;
    assert_eq!(bytes[p0], 240);
    assert_eq!(bytes[p1], 20);
    assert_eq!(bytes[p2], 240);
    assert_eq!(bytes[p3], 20);
}

#[test]
fn rasterizer_fast_paths_match_uniform_uv_flipped_glow_and_repeat_grain() {
    let mut raster = OverlayRasterizer::new();

    // 1. Multi-pixel atlas texture (4x4) with constant UV on pixel (2, 1) -> green
    let atlas_id = TextureId::Managed(10);
    let mut atlas_pixels = vec![Color32::BLACK; 16];
    atlas_pixels[4 + 2] = Color32::from_rgba_premultiplied(20, 200, 60, 255);

    // 2. Linear ClampToEdge glow texture (4x4) peaking at UV (0, 0) -> (1, 1) transparent
    let glow_id = TextureId::Managed(11);
    let mut glow_pixels = Vec::with_capacity(16);
    for y in 0..4_usize {
        for x in 0..4_usize {
            let a = (255usize.saturating_sub((x + y) * 42)) as u8;
            glow_pixels.push(Color32::from_rgba_premultiplied(a, a, a, a));
        }
    }

    // 3. Linear Repeat grain texture (4x4) with distinct columns to verify wrap tiling
    let grain_id = TextureId::Managed(12);
    let mut grain_pixels = Vec::with_capacity(16);
    for _y in 0..4_usize {
        for x in 0..4_usize {
            let v = match x {
                0 => 40,
                1 => 120,
                2 => 200,
                _ => 160,
            };
            grain_pixels.push(Color32::from_rgba_premultiplied(v, v, v, 255));
        }
    }

    let mut delta = TexturesDelta::default();
    delta.push(
        atlas_id,
        egui::epaint::ImageDelta::full(
            ColorImage {
                size: [4, 4],
                source_size: vec2(4.0, 4.0),
                pixels: atlas_pixels,
            },
            TextureOptions::NEAREST,
        ),
    );
    delta.push(
        glow_id,
        egui::epaint::ImageDelta::full(
            ColorImage {
                size: [4, 4],
                source_size: vec2(4.0, 4.0),
                pixels: glow_pixels,
            },
            TextureOptions {
                magnification: TextureFilter::Linear,
                minification: TextureFilter::Linear,
                wrap_mode: egui::TextureWrapMode::ClampToEdge,
                mipmap_mode: None,
            },
        ),
    );
    delta.push(
        grain_id,
        egui::epaint::ImageDelta::full(
            ColorImage {
                size: [4, 4],
                source_size: vec2(4.0, 4.0),
                pixels: grain_pixels,
            },
            TextureOptions {
                magnification: TextureFilter::Linear,
                minification: TextureFilter::Linear,
                wrap_mode: egui::TextureWrapMode::Repeat,
                mipmap_mode: None,
            },
        ),
    );
    raster.apply_textures_delta(&mut delta);

    let mut atlas_mesh = Mesh::with_texture(atlas_id);
    push_quad(
        &mut atlas_mesh,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(4.0, 4.0)),
        Rect::from_min_max(pos2(0.625, 0.375), pos2(0.625, 0.375)),
        Color32::WHITE,
    );

    let mut flipped_glow = Mesh::with_texture(glow_id);
    flipped_glow.vertices.extend_from_slice(&[
        Vertex {
            pos: pos2(0.0, 4.0),
            uv: pos2(1.0, 1.0),
            color: Color32::from_rgba_unmultiplied(255, 255, 255, 180),
        },
        Vertex {
            pos: pos2(8.0, 4.0),
            uv: pos2(0.0, 1.0),
            color: Color32::from_rgba_unmultiplied(255, 255, 255, 180),
        },
        Vertex {
            pos: pos2(8.0, 12.0),
            uv: pos2(0.0, 0.0),
            color: Color32::from_rgba_unmultiplied(255, 255, 255, 180),
        },
        Vertex {
            pos: pos2(0.0, 12.0),
            uv: pos2(1.0, 0.0),
            color: Color32::from_rgba_unmultiplied(255, 255, 255, 180),
        },
    ]);
    flipped_glow.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);

    let mut tiled_grain = Mesh::with_texture(grain_id);
    push_quad(
        &mut tiled_grain,
        Rect::from_min_max(pos2(8.0, 0.0), pos2(16.0, 8.0)),
        Rect::from_min_max(pos2(0.0, 0.0), pos2(2.0, 2.0)),
        Color32::WHITE,
    );

    let prims = vec![
        egui::ClippedPrimitive {
            clip_rect: Rect::from_min_max(pos2(0.0, 0.0), pos2(16.0, 12.0)),
            primitive: egui::epaint::Primitive::Mesh(atlas_mesh),
        },
        egui::ClippedPrimitive {
            clip_rect: Rect::from_min_max(pos2(0.0, 0.0), pos2(16.0, 12.0)),
            primitive: egui::epaint::Primitive::Mesh(flipped_glow),
        },
        egui::ClippedPrimitive {
            clip_rect: Rect::from_min_max(pos2(0.0, 0.0), pos2(16.0, 12.0)),
            primitive: egui::epaint::Primitive::Mesh(tiled_grain),
        },
    ];
    let bytes = raster.rasterize_if_dirty(16, 12, 1.0, &prims).unwrap();

    // Uniform-UV atlas quad pixel (1, 1) -> exact [B=60, G=200, R=20, A=255]
    let atlas_off = (16 + 1) * 4;
    assert_eq!(&bytes[atlas_off..atlas_off + 4], &[60, 200, 20, 255]);

    // Flipped glow: bottom-right pixel (7, 11) has UV closest to (0, 0) and must be brighter
    // than top-left pixel (0, 4) whose UV is closest to (1, 1).
    let glow_tl = (4 * 16) * 4;
    let glow_br = (11 * 16 + 7) * 4;
    assert!(
        bytes[glow_br + 3] > bytes[glow_tl + 3] + 80,
        "flipped bottom-right glow alpha {} must dominate top-left {}",
        bytes[glow_br + 3],
        bytes[glow_tl + 3]
    );

    // Tiled Repeat grain in [8..16, 0..8] repeats with period 4px: col (8+k) matches col (12+k).
    for k in 0..4_usize {
        let first_tile = (8 + k) * 4;
        let second_tile = (12 + k) * 4;
        assert_eq!(bytes[first_tile], bytes[second_tile]);
        assert_ne!(bytes[(8) * 4], bytes[(10) * 4]);
    }
}
