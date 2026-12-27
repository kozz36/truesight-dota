//! Paints the in-game top bar with its real HUD decorations, for tests.

use truesight_core::domain::HeroId;

#[derive(Clone, Copy)]
pub(super) enum HudBadgeKind {
    None,
    Thin,
    Bronze,
    Platinum,
}

#[derive(Clone, Copy)]
pub(super) enum HudPartialMask {
    Full,
    LeftHalf,
    RightHalf,
    BottomOnly,
}

pub(super) struct HudSlotSpec {
    pub(super) base_x0: usize,
    pub(super) dx_off: isize,
    pub(super) dy_off: isize,
    pub(super) hid: u16,
    pub(super) is_dire: bool,
    pub(super) strip_rgb: Option<[u8; 3]>,
    pub(super) badge: HudBadgeKind,
    pub(super) partial: HudPartialMask,
}

pub(super) fn paint_real_ingame_hud_slot(
    atlas: &crate::vision::DecodedHeroAtlas,
    buf: &mut [u8],
    frame_w: usize,
    frame_h: usize,
    virtual_h: usize,
    spec: HudSlotSpec,
) {
    let sx = (frame_w as f32) / 2560.0;
    let sy = (virtual_h as f32) / 1440.0;
    let pw = (82.0 * sx).round() as usize;
    let ph = (46.0 * sy).round() as usize;
    let py0 = (6.0 * sy).round() as isize;
    let strip_h = (5.0 * sy).round() as isize;
    let x0 = (spec.base_x0 as isize) + spec.dx_off;
    let y0 = py0 + spec.dy_off;

    if let Some(strip) = spec.strip_rgb {
        for py in spec.dy_off.max(0)..(spec.dy_off + strip_h).min(frame_h as isize) {
            for px in x0.max(0)..(x0 + pw as isize).min(frame_w as isize) {
                let dst = ((py as usize) * frame_w + (px as usize)) * 3;
                buf[dst..dst + 3].copy_from_slice(&strip);
            }
        }
    }

    let src = &atlas.heroes[&HeroId(spec.hid)];
    for dy in 0..ph {
        let sy_idx = (dy * atlas.hero_height) / ph;
        let py = y0 + (dy as isize);
        if py < 0 || py >= frame_h as isize {
            continue;
        }
        for dx in 0..pw {
            match spec.partial {
                HudPartialMask::Full => {}
                HudPartialMask::LeftHalf if dx >= pw / 2 => continue,
                HudPartialMask::RightHalf if dx < pw / 2 => continue,
                HudPartialMask::BottomOnly if dy < ph / 2 => continue,
                _ => {}
            }
            let sx_idx = (dx * atlas.hero_width) / pw;
            let px = x0 + (dx as isize);
            if px < 0 || px >= frame_w as isize {
                continue;
            }
            let si = (sy_idx * atlas.hero_width + sx_idx) * 3;
            let dst = ((py as usize) * frame_w + (px as usize)) * 3;
            buf[dst..dst + 3].copy_from_slice(&src[si..si + 3]);
        }
    }

    let (bcol, alpha, by0_ref) = match spec.badge {
        HudBadgeKind::None => return,
        HudBadgeKind::Thin => ([240_u8, 212, 132], 0.55_f32, 28.0_f32),
        HudBadgeKind::Bronze => ([240_u8, 212, 132], 1.0_f32, 24.0_f32),
        HudBadgeKind::Platinum => ([52_u8, 130, 235], 1.0_f32, 22.0_f32),
    };
    let bx0 = ((if spec.is_dire {
        if matches!(spec.badge, HudBadgeKind::Thin) {
            56.0
        } else {
            52.0
        }
    } else {
        2.0
    }) * sx)
        .round() as usize;
    let bx1 = ((if spec.is_dire { 78.0 } else { 24.0 }) * sx).round() as usize;
    let by0 = (by0_ref * sy).round() as usize;
    let by1 = (45.0 * sy).round() as usize;
    for dy in by0..by1 {
        let py = y0 + (dy as isize);
        if py < 0 || py >= frame_h as isize {
            continue;
        }
        for dx in bx0..bx1 {
            let px = x0 + (dx as isize);
            if px < 0 || px >= frame_w as isize {
                continue;
            }
            let dst = ((py as usize) * frame_w + (px as usize)) * 3;
            for c in 0..3 {
                buf[dst + c] = ((1.0 - alpha) * f32::from(buf[dst + c])
                    + alpha * f32::from(bcol[c]))
                .round() as u8;
            }
        }
    }
}
