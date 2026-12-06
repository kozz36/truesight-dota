//! Overlay geometry math: monitor resolution, pixel-density scaling and clamping against monitors and the capture strip.

use super::{AppSession, MonitorRect, OverlayGeometry};

fn monitor_squared_distance(mon: MonitorRect, px: f32, py: f32) -> f32 {
    let dx = if px < mon.x {
        mon.x - px
    } else if px > mon.x + mon.width {
        px - (mon.x + mon.width)
    } else {
        0.0
    };
    let dy = if py < mon.y {
        mon.y - py
    } else if py > mon.y + mon.height {
        py - (mon.y + mon.height)
    } else {
        0.0
    };
    dx * dx + dy * dy
}

impl AppSession {
    /// Computes the bottom Y coordinate of the Dota 2 top-bar portrait capture strip.
    ///
    /// When `dota_window_rect` `(x, y, w, h)` is known, uses `y + (h * 0.08).ceil().max(48.0)`.
    /// Otherwise uses the monitor-level floor `(monitor_h * 0.08).ceil().max(96.0)`.
    pub fn top_bar_capture_bottom_y(
        monitor_h: f32,
        dota_window_rect: Option<(f32, f32, f32, f32)>,
    ) -> f32 {
        match dota_window_rect {
            Some((_, dota_y, _, dota_h)) => dota_y + (dota_h * 0.08).ceil().max(48.0),
            None => (monitor_h * 0.08).ceil().max(96.0),
        }
    }

    /// Resolves the host monitor bounds for `geom` from `active_monitor_rect` or `known_monitors`.
    /// Returns `None` when reliable native monitor bounds are unavailable.
    pub fn resolve_monitor_for_overlay(&self, geom: OverlayGeometry) -> Option<MonitorRect> {
        if let Some(mon) = self.active_monitor_rect {
            return Some(mon);
        }
        if self.known_monitors.is_empty() {
            return None;
        }
        let cx = geom.x + geom.width * 0.5;
        let cy = geom.y + geom.height * 0.5;
        if !cx.is_finite() || !cy.is_finite() {
            return self.known_monitors.first().copied();
        }
        if let Some(containing) = self
            .known_monitors
            .iter()
            .copied()
            .find(|m| cx >= m.x && cx <= m.x + m.width && cy >= m.y && cy <= m.y + m.height)
        {
            return Some(containing);
        }
        self.known_monitors.iter().copied().min_by(|a, b| {
            let da = monitor_squared_distance(*a, cx, cy);
            let db = monitor_squared_distance(*b, cx, cy);
            da.total_cmp(&db)
        })
    }

    /// Sanitizes an `egui` `pixels_per_point` scale factor into a safe finite range `[0.5, 8.0]`.
    pub fn sanitize_pixels_per_point(pixels_per_point: f32) -> f32 {
        if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
            pixels_per_point.clamp(0.5, 8.0)
        } else {
            1.0
        }
    }

    /// Resolves the effective viewport `pixels_per_point` (`native_pixels_per_point * zoom_factor`
    /// when native DPI is reported, falling back to `context_pixels_per_point`).
    pub fn resolve_effective_pixels_per_point(
        vp_native_pixels_per_point: Option<f32>,
        context_pixels_per_point: f32,
        zoom_factor: f32,
    ) -> f32 {
        let zoom = Self::sanitize_pixels_per_point(zoom_factor);
        let raw_ppp = match vp_native_pixels_per_point.filter(|n| n.is_finite() && *n > 0.0) {
            Some(native_ppp) => native_ppp * zoom,
            None => context_pixels_per_point,
        };
        Self::sanitize_pixels_per_point(raw_ppp)
    }

    /// Returns the persisted overlay geometry converted into physical desktop pixels
    /// using `pixels_per_point`.
    pub fn overlay_geometry_in_desktop_pixels(&self, pixels_per_point: f32) -> OverlayGeometry {
        self.overlay_geometry
            .scale_to_desktop_pixels(pixels_per_point)
    }

    /// Clamps overlay geometry against `monitor` when reliable bounds are available; otherwise
    /// clamps dimensions and avoids `capture_strip_rect` without guessing a monitor origin.
    pub fn clamp_overlay_geometry_with_optional_monitor(
        geom: OverlayGeometry,
        monitor: Option<MonitorRect>,
        fallback_monitor_size: Option<(f32, f32)>,
        capture_strip_rect: Option<(f32, f32, f32, f32)>,
    ) -> OverlayGeometry {
        Self::clamp_overlay_geometry_with_optional_monitor_scaled(
            geom,
            monitor,
            fallback_monitor_size,
            capture_strip_rect,
            1.0,
        )
    }

    /// Clamps physical desktop pixel `geom_px` against physical `monitor_px` (when available)
    /// and physical `capture_strip_rect_px`, scaling logical point bounds (`280..520` x `160..360`)
    /// by `pixels_per_point`.
    pub fn clamp_overlay_geometry_with_optional_monitor_scaled(
        geom_px: OverlayGeometry,
        monitor_px: Option<MonitorRect>,
        fallback_monitor_size_px: Option<(f32, f32)>,
        capture_strip_rect_px: Option<(f32, f32, f32, f32)>,
        pixels_per_point: f32,
    ) -> OverlayGeometry {
        Self::clamp_overlay_geometry_with_optional_monitor_min_scaled(
            geom_px,
            monitor_px,
            fallback_monitor_size_px,
            capture_strip_rect_px,
            pixels_per_point,
            280.0,
            160.0,
        )
    }

    /// Clamps physical desktop pixel `geom_px` against optional physical monitor bounds,
    /// enforcing custom logical minimum bounds `(min_w_pts, min_h_pts)` scaled by `pixels_per_point`.
    pub fn clamp_overlay_geometry_with_optional_monitor_min_scaled(
        mut geom_px: OverlayGeometry,
        monitor_px: Option<MonitorRect>,
        fallback_monitor_size_px: Option<(f32, f32)>,
        capture_strip_rect_px: Option<(f32, f32, f32, f32)>,
        pixels_per_point: f32,
        min_w_pts: f32,
        min_h_pts: f32,
    ) -> OverlayGeometry {
        let ppp = Self::sanitize_pixels_per_point(pixels_per_point);
        if let Some(mon) = monitor_px {
            return Self::clamp_overlay_geometry_in_monitor_with_min_scaled(
                geom_px,
                mon,
                capture_strip_rect_px,
                ppp,
                min_w_pts,
                min_h_pts,
            );
        }

        let min_w_px = min_w_pts * ppp;
        let max_w_cap_px = 840.0 * ppp;
        let min_h_px = min_h_pts * ppp;
        let max_h_cap_px = 720.0 * ppp;
        let min_mon_w_px = 640.0 * ppp;
        let min_mon_h_px = 480.0 * ppp;

        let max_w = fallback_monitor_size_px
            .map(|(w, _)| w)
            .filter(|w| w.is_finite() && *w >= min_mon_w_px)
            .unwrap_or(max_w_cap_px);
        let max_h = fallback_monitor_size_px
            .map(|(_, h)| h)
            .filter(|h| h.is_finite() && *h >= min_mon_h_px)
            .unwrap_or(max_h_cap_px);

        let raw_w = if geom_px.width.is_finite() {
            geom_px.width
        } else {
            380.0 * ppp
        };
        let raw_h = if geom_px.height.is_finite() {
            geom_px.height
        } else {
            230.0 * ppp
        };
        geom_px.width = raw_w.clamp(min_w_px, max_w_cap_px.min(max_w.max(min_w_px)));
        geom_px.height = raw_h.clamp(min_h_px, max_h_cap_px.min(max_h.max(min_h_px)));

        if !geom_px.x.is_finite() {
            geom_px.x = 24.0 * ppp;
        }
        if !geom_px.y.is_finite() {
            geom_px.y = 96.0 * ppp;
        }

        if let Some((cx, cy, cw, ch)) = capture_strip_rect_px.filter(|&(cx, cy, cw, ch)| {
            cx.is_finite()
                && cy.is_finite()
                && cw.is_finite()
                && ch.is_finite()
                && cw > 0.0
                && ch > 0.0
        }) {
            let overlaps_x = geom_px.x < cx + cw && geom_px.x + geom_px.width > cx;
            let overlaps_y = geom_px.y < cy + ch && geom_px.y + geom_px.height > cy;
            if overlaps_x && overlaps_y {
                let below_y = cy + ch;
                let fits_below = fallback_monitor_size_px
                    .map(|(_, h)| {
                        !h.is_finite() || h < min_mon_h_px || below_y + geom_px.height <= h
                    })
                    .unwrap_or(true);
                let above_y = cy - geom_px.height;
                if fits_below || above_y < 0.0 {
                    geom_px.y = below_y;
                } else {
                    geom_px.y = above_y;
                }
            }
        }

        geom_px
    }

    /// Clamps overlay geometry to safe monitor bounds while avoiding the Dota 2 top-bar capture strip.
    pub fn clamp_overlay_geometry(
        geom: OverlayGeometry,
        monitor_w: f32,
        monitor_h: f32,
    ) -> OverlayGeometry {
        Self::clamp_overlay_geometry_against_capture(geom, monitor_w, monitor_h, None)
    }

    /// Clamps overlay geometry to safe monitor bounds and pushes it below `capture_strip_rect`
    /// `(cx, cy, cw, ch)` when horizontally overlapping, or below `(monitor_h * 0.08).ceil().max(96.0)`.
    pub fn clamp_overlay_geometry_against_capture(
        geom: OverlayGeometry,
        monitor_w: f32,
        monitor_h: f32,
        capture_strip_rect: Option<(f32, f32, f32, f32)>,
    ) -> OverlayGeometry {
        Self::clamp_overlay_geometry_in_monitor(
            geom,
            MonitorRect::new(0.0, 0.0, monitor_w, monitor_h),
            capture_strip_rect,
        )
    }

    /// Clamps `OverlayGeometry` within `monitor` (preserving secondary monitor origins)
    /// and prevents it from intersecting `capture_strip_rect` `(cx, cy, cw, ch)` (including
    /// when Dota 2 runs in a window offset from the top of the monitor).
    pub fn clamp_overlay_geometry_in_monitor(
        geom: OverlayGeometry,
        monitor: MonitorRect,
        capture_strip_rect: Option<(f32, f32, f32, f32)>,
    ) -> OverlayGeometry {
        Self::clamp_overlay_geometry_in_monitor_scaled(geom, monitor, capture_strip_rect, 1.0)
    }

    /// Clamps physical desktop pixel `geom_px` within physical `monitor_px` (preserving secondary
    /// monitor origins) and prevents it from intersecting physical `capture_strip_rect_px`,
    /// scaling logical point bounds (`280..840` x `160..720`) by `pixels_per_point`.
    pub fn clamp_overlay_geometry_in_monitor_scaled(
        geom_px: OverlayGeometry,
        monitor_px: MonitorRect,
        capture_strip_rect_px: Option<(f32, f32, f32, f32)>,
        pixels_per_point: f32,
    ) -> OverlayGeometry {
        Self::clamp_overlay_geometry_in_monitor_with_min_scaled(
            geom_px,
            monitor_px,
            capture_strip_rect_px,
            pixels_per_point,
            280.0,
            160.0,
        )
    }

    /// Clamps physical desktop pixel `geom_px` within physical `monitor_px`, enforcing custom
    /// logical minimum bounds `(min_w_pts, min_h_pts)` scaled by `pixels_per_point`.
    pub fn clamp_overlay_geometry_in_monitor_with_min_scaled(
        mut geom_px: OverlayGeometry,
        monitor_px: MonitorRect,
        capture_strip_rect_px: Option<(f32, f32, f32, f32)>,
        pixels_per_point: f32,
        min_w_pts: f32,
        min_h_pts: f32,
    ) -> OverlayGeometry {
        let ppp = Self::sanitize_pixels_per_point(pixels_per_point);
        let min_w_px = (min_w_pts * ppp).ceil();
        let max_w_cap_px = (840.0 * ppp).floor();
        let min_h_px = (min_h_pts * ppp).ceil();
        let max_h_cap_px = (720.0 * ppp).floor();
        let min_mon_w_px = 640.0 * ppp;
        let min_mon_h_px = 480.0 * ppp;

        let mon_x = if monitor_px.x.is_finite() {
            monitor_px.x.ceil()
        } else {
            0.0
        };
        let mon_y = if monitor_px.y.is_finite() {
            monitor_px.y.ceil()
        } else {
            0.0
        };
        let mon_w = if monitor_px.width.is_finite() && monitor_px.width >= min_mon_w_px {
            monitor_px.width
        } else {
            1920.0 * ppp
        };
        let mon_h = if monitor_px.height.is_finite() && monitor_px.height >= min_mon_h_px {
            monitor_px.height
        } else {
            1080.0 * ppp
        };

        let raw_w = if geom_px.width.is_finite() {
            geom_px.width
        } else {
            380.0 * ppp
        };
        let raw_h = if geom_px.height.is_finite() {
            geom_px.height
        } else {
            230.0 * ppp
        };
        geom_px.width = raw_w.clamp(min_w_px, max_w_cap_px.min(mon_w.max(min_w_px)));
        geom_px.height = raw_h.clamp(min_h_px, max_h_cap_px.min(mon_h.max(min_h_px)));

        let default_top_floor = (mon_h * 0.08).ceil().max((96.0 * ppp).ceil());
        let raw_x = if geom_px.x.is_finite() {
            geom_px.x
        } else {
            mon_x + (24.0 * ppp).ceil()
        };
        let raw_y = if geom_px.y.is_finite() {
            geom_px.y
        } else {
            mon_y + default_top_floor
        };

        let max_x = (mon_x + mon_w - geom_px.width).floor().max(mon_x);
        let max_y = (mon_y + mon_h - geom_px.height).floor().max(mon_y);
        geom_px.x = raw_x.clamp(mon_x, max_x);
        geom_px.y = raw_y.clamp(mon_y, max_y);

        if let Some((cx, cy, cw, ch)) = capture_strip_rect_px.filter(|&(cx, cy, cw, ch)| {
            cx.is_finite()
                && cy.is_finite()
                && cw.is_finite()
                && ch.is_finite()
                && cw > 0.0
                && ch > 0.0
        }) {
            let overlaps_x = geom_px.x < cx + cw && geom_px.x + geom_px.width > cx;
            let overlaps_y = geom_px.y < cy + ch && geom_px.y + geom_px.height > cy;
            if overlaps_x && overlaps_y {
                let below_y = (cy + ch).ceil();
                let above_y = (cy - geom_px.height).floor();
                if below_y <= max_y {
                    geom_px.y = below_y.max(mon_y);
                } else if above_y >= mon_y {
                    geom_px.y = above_y.min(max_y);
                } else {
                    geom_px.y = max_y;
                }
            }
        } else {
            let min_y = (mon_y + default_top_floor).min(max_y);
            if geom_px.y < min_y {
                geom_px.y = min_y;
            }
        }

        geom_px
    }
}
