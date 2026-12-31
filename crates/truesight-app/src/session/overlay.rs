//! Overlay state: opacity bounds, monitor and overlay geometry types, visibility and click-through setters.

use super::AppSession;

pub const DEFAULT_OVERLAY_OPACITY: f32 = 0.58;
pub const MIN_OVERLAY_OPACITY: f32 = 0.35;
pub const MAX_OVERLAY_OPACITY: f32 = 0.95;

/// Desktop-coordinate bounds of the monitor hosting the overlay or Dota 2 window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonitorRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl MonitorRect {
    /// Constructs a `MonitorRect` from origin `(x, y)` and dimensions `(width, height)`.
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayGeometry {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub click_through: bool,
}

impl OverlayGeometry {
    /// Converts logical `egui` viewport points (`x, y, width, height`) into physical desktop
    /// pixels using the viewport's `pixels_per_point` scale factor.
    pub fn scale_to_desktop_pixels(self, pixels_per_point: f32) -> Self {
        let ppp = AppSession::sanitize_pixels_per_point(pixels_per_point);
        Self {
            x: self.x * ppp,
            y: self.y * ppp,
            width: self.width * ppp,
            height: self.height * ppp,
            click_through: self.click_through,
        }
    }

    /// Converts physical desktop pixel geometry back into logical `egui` viewport points
    /// using the viewport's `pixels_per_point` scale factor.
    pub fn scale_to_egui_points(self, pixels_per_point: f32) -> Self {
        let ppp = AppSession::sanitize_pixels_per_point(pixels_per_point);
        Self {
            x: self.x / ppp,
            y: self.y / ppp,
            width: self.width / ppp,
            height: self.height / ppp,
            click_through: self.click_through,
        }
    }
}

impl OverlayGeometry {
    /// Default geometry for the compact phased Build overlay.
    pub const fn default_build() -> Self {
        Self {
            x: 24.0,
            y: 112.0,
            width: 420.0,
            height: 168.0,
            click_through: false,
        }
    }
}

impl Default for OverlayGeometry {
    fn default() -> Self {
        Self {
            x: 24.0,
            y: 112.0,
            width: 380.0,
            height: 230.0,
            click_through: false,
        }
    }
}

impl AppSession {
    /// Sets the active monitor desktop bounds used for live overlay clamping.
    pub fn set_active_monitor_rect(&mut self, monitor: Option<MonitorRect>) {
        self.active_monitor_rect = monitor;
    }

    /// Sets the known desktop monitor bounds used when resolving the overlay's host monitor.
    pub fn set_known_monitors(&mut self, monitors: Vec<MonitorRect>) {
        self.known_monitors = monitors;
    }

    /// Queries native OS monitor bounds and updates `known_monitors` when available.
    pub fn refresh_native_monitors(&mut self) {
        let detected: Vec<MonitorRect> = truesight_adapters::vision::detect_native_monitor_rects()
            .into_iter()
            .map(|(x, y, w, h)| MonitorRect::new(x, y, w, h))
            .collect();
        if !detected.is_empty() {
            self.known_monitors = detected;
        }
    }

    /// Sets the active Dota 2 top-bar capture strip rectangle `(x, y, w, h)` in desktop coordinates.
    pub fn set_active_capture_strip_rect(&mut self, rect: Option<(f32, f32, f32, f32)>) {
        self.active_capture_strip_rect = rect;
    }

    /// Returns `true` when the compact overlay should be visible (pinned manually or auto-opened with Dota 2).
    pub fn is_overlay_visible(&self) -> bool {
        self.overlay_mode
            || (self.auto_overlay_with_dota
                && self.dota_process_running
                && !self.auto_overlay_dismissed)
    }

    /// Enables or disables manual compact overlay pinning and persists the preference.
    pub fn set_overlay_mode(&mut self, enabled: bool) {
        self.overlay_mode = enabled;
        if enabled {
            self.auto_overlay_dismissed = false;
        } else if self.dota_process_running {
            self.auto_overlay_dismissed = true;
        }
        if !self.is_overlay_visible() {
            self.overlay_geometry.click_through = false;
            self.build_overlay_geometry.click_through = false;
        }
        let _ = self.persist_ui_config();
    }

    /// Enables or disables automatic overlay visibility synced to the Dota 2 lifecycle and persists it.
    pub fn set_auto_overlay_with_dota(&mut self, enabled: bool) {
        self.auto_overlay_with_dota = enabled;
        if enabled {
            self.auto_overlay_dismissed = false;
        }
        if !self.is_overlay_visible() {
            self.overlay_geometry.click_through = false;
            self.build_overlay_geometry.click_through = false;
        }
        let _ = self.persist_ui_config();
    }

    fn clear_overlay_click_through_and_persist(&mut self) {
        let had_click_through =
            self.overlay_geometry.click_through || self.build_overlay_geometry.click_through;
        self.overlay_geometry.click_through = false;
        self.build_overlay_geometry.click_through = false;
        if had_click_through {
            let _ = self.persist_ui_config();
        }
    }

    /// Updates Dota 2 process liveness and returns `true` when effective overlay visibility changes.
    pub fn set_dota_process_running(&mut self, running: bool) -> bool {
        let was_visible = self.is_overlay_visible();
        self.dota_process_running = running;
        if !running {
            self.auto_overlay_dismissed = false;
        }
        let now_visible = self.is_overlay_visible();
        if was_visible && !now_visible {
            self.clear_overlay_click_through_and_persist();
        }
        was_visible != now_visible
    }

    /// Closes the active overlay for now, suppressing auto-reopen until Dota 2 exits and relaunches.
    pub fn dismiss_overlay(&mut self) {
        if self.dota_process_running {
            self.auto_overlay_dismissed = true;
        }
        if self.overlay_mode {
            self.set_overlay_mode(false);
        } else if !self.is_overlay_visible() {
            self.clear_overlay_click_through_and_persist();
        }
    }

    /// Toggles overlay visibility from the `F8` shortcut across manual and auto-opened states.
    pub fn toggle_overlay_shortcut(&mut self) {
        if self.is_overlay_visible() {
            self.dismiss_overlay();
        } else {
            self.set_overlay_mode(true);
        }
    }

    /// Enables or disables mouse click-through on the overlay window and persists the preference.
    pub fn set_overlay_click_through(&mut self, click_through: bool) {
        self.overlay_geometry.click_through = click_through;
        self.build_overlay_geometry.click_through = click_through;
        let _ = self.persist_ui_config();
    }

    /// Updates and persists the Picks overlay window geometry.
    pub fn set_overlay_geometry(&mut self, geom: OverlayGeometry) {
        self.overlay_geometry = geom;
        let _ = self.persist_ui_config();
    }

    /// Returns the geometry corresponding to the active overlay mode (`build_overlay_geometry` in
    /// post-draft Build view, `overlay_geometry` in Suggested Picks view), preserving shared `click_through`.
    pub fn active_overlay_geometry(&self) -> OverlayGeometry {
        let mut geom = if self.is_post_draft_build_view() {
            self.build_overlay_geometry
        } else {
            self.overlay_geometry
        };
        geom.click_through = self.overlay_geometry.click_through;
        geom
    }

    /// Updates and persists geometry only for the currently active overlay mode (`Picks` vs `Build`).
    /// Persists the overlay geometry for the explicit view (`false` = Draft Picks, `true` = Build)
    /// without altering the opposite view's stored rectangle.
    pub fn set_overlay_geometry_for_view(
        &mut self,
        is_post_draft: bool,
        mut geom: OverlayGeometry,
    ) {
        geom.click_through = self.overlay_geometry.click_through;
        if is_post_draft {
            self.build_overlay_geometry = geom;
        } else {
            self.overlay_geometry = geom;
        }
        let _ = self.persist_ui_config();
    }

    pub fn set_active_overlay_geometry(&mut self, geom: OverlayGeometry) {
        self.set_overlay_geometry_for_view(self.is_post_draft_build_view(), geom);
    }

    /// Sanitizes an overlay glass opacity value to `[MIN_OVERLAY_OPACITY, MAX_OVERLAY_OPACITY]`.
    pub fn sanitize_overlay_opacity(opacity: f32) -> f32 {
        if !opacity.is_finite() {
            DEFAULT_OVERLAY_OPACITY
        } else {
            opacity.clamp(MIN_OVERLAY_OPACITY, MAX_OVERLAY_OPACITY)
        }
    }

    /// Returns `true` when Dota 2 is running outside an active match/draft and no picks were entered
    /// manually, so the overlay collapses into its compact header-only idle bar.
    pub fn is_overlay_idle(&self) -> bool {
        if !self.dota_process_running || self.midway.is_some() {
            return false;
        }
        if matches!(
            self.last_rules_state.as_deref(),
            Some("DOTA_GAMERULES_STATE_POST_GAME" | "DOTA_GAMERULES_STATE_DISCONNECT")
        ) {
            return true;
        }
        let active_match = self.match_bar_seen
            || matches!(
                self.last_rules_state.as_deref(),
                Some(
                    "DOTA_GAMERULES_STATE_HERO_SELECTION"
                        | "DOTA_GAMERULES_STATE_STRATEGY_TIME"
                        | "DOTA_GAMERULES_STATE_TEAM_SHOWCASE"
                        | "DOTA_GAMERULES_STATE_WAIT_FOR_MAP_TO_LOAD"
                        | "DOTA_GAMERULES_STATE_PRE_GAME"
                        | "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS"
                )
            );
        let has_picks = self.draft.allies.iter().any(Option::is_some)
            || self.draft.enemies.iter().any(Option::is_some)
            || self.draft.bans.iter().any(Option::is_some);
        !active_match && !has_picks
    }

    /// Updates and persists the compact overlay glass opacity (`0.35..=0.95`).
    pub fn set_overlay_opacity(&mut self, opacity: f32) {
        self.overlay_opacity = Self::sanitize_overlay_opacity(opacity);
        let _ = self.persist_ui_config();
    }
}
