mod appearance;
mod build_bar;
mod dota_link;
mod dota_watch;
mod effects;
mod hotkey;
#[cfg(any(target_os = "linux", test))]
mod hotkey_portal;
mod i18n;
mod matrix_card;
mod midway_edit;
mod midway_panel;
mod onboarding;
mod oracle_card;
mod overlay;
mod overlay_backend;
mod overlay_build;
mod overlay_icons;
#[cfg(any(target_os = "linux", test))]
mod overlay_raster;
mod overlay_sync;
mod share_consent;
mod skin;
mod suggested_table;
mod surfaces;
mod team_card;
#[cfg(test)]
mod tests;
pub mod theme;
mod top_bar;
mod updates;
pub mod viewmodel;
#[cfg(target_os = "linux")]
mod wayland_layer;

#[cfg(test)]
pub use theme::{Tone, fmt_pct, fmt_val, tone_for_user};
#[cfg(test)]
pub use viewmodel::{compute_comp_diagnostic, compute_slot_breakdown, enemy_counter_col_avg};

use crate::AppSession;
use crate::session::{DotaLink, UiTheme, Updates};
use eframe::egui::{self, Align, Align2, Layout, Margin, Rect, RichText, Vec2, vec2};
use skin::pal;
use theme::{GuiTextureCache, hud_modal_frame};
use truesight_adapters::gsi::BoundedGsiListener;
use truesight_adapters::sync::{AccountLinkConfig, normalize_steam32_id, save_account_config};
use truesight_adapters::vision::BoundedVisionWorker;
use truesight_core::domain::{Role, Side, TEAM_SIZE};
use truesight_core::math::DraftAnalysis5v5;

const MIN_UNSCROLLED_W: f32 = 832.0;
const MIN_UNSCROLLED_H: f32 = 640.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatrixTab {
    Counter,
    Synergy,
    Comp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PickerTarget {
    Slot(Side, usize),
    Ban,
}

// Main Application State & eframe::App Implementation
pub struct TrueSightGuiApp {
    session: AppSession,
    gsi_listener: Option<BoundedGsiListener>,
    vision_worker: Option<BoundedVisionWorker>,
    textures: GuiTextureCache,
    overlay_textures: GuiTextureCache,
    style_configured: Option<UiTheme>,
    matrix_tab: MatrixTab,
    picker_target: Option<PickerTarget>,
    picker_search: String,
    focus_picker_input: bool,
    drag_slot: Option<(Side, usize)>,
    suggest_filter: String,
    status_banner: String,
    options_open: bool,
    account_editor_open: bool,
    account_input: String,
    pub(super) enemy_scout_role: Option<Role>,
    pub(super) onboarding_open: bool,
    pub(super) onboarding_dismissed: bool,
    pub(super) onboarding_step: usize,
    pub(super) stratz_clipboard_watch_until: Option<u64>,
    pub(super) stratz_clipboard_rx: Option<std::sync::mpsc::Receiver<String>>,
    pub(super) stratz_clipboard_stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    pub(super) stratz_clipboard_baseline: Option<String>,
    pub(super) stratz_paste_rx: Option<std::sync::mpsc::Receiver<Option<String>>>,
    pub(super) stratz_paste_stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    #[cfg(test)]
    pub(super) test_clipboard_override: Option<String>,
    pub(super) stratz_paste_open: bool,
    pub(super) stratz_token_input: String,
    pub(super) native_monitors_probed: bool,
    pub(super) overlay_applied_click_through: Option<bool>,
    pub(super) overlay_passthrough_repaint_frames: u8,
    pub(super) overlay_drag_armed: Option<egui::Pos2>,
    pub(super) overlay_resize_armed: Option<egui::Pos2>,
    /// The app changes the size itself instead of the system. Windows would offer to snap the overlay
    /// to the edges of the screen, and stretch or move it.
    overlay_resized_by_app: bool,
    /// From the point of the corner that the pointer holds to the end of the overlay.
    overlay_resize_grip: Vec2,
    /// The user is arranging the sections of the event overlay.
    pub(super) overlay_editing: bool,
    pub(super) overlay_viewport_sync: overlay_sync::OverlayViewportSyncState,
    pub(super) last_overlay_is_post_draft: Option<bool>,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    overlay_backend: overlay_backend::OverlayBackendKind,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    overlay_ctx: egui::Context,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    overlay_ctx_style_configured: Option<UiTheme>,
    #[cfg(target_os = "linux")]
    overlay_rasterizer: overlay_raster::OverlayRasterizer,
    #[cfg(target_os = "linux")]
    wayland_layer: Option<wayland_layer::WaylandLayerHandle>,
    #[cfg(target_os = "linux")]
    wayland_layer_visible: bool,
    #[cfg(target_os = "linux")]
    wayland_layer_scale: i32,
    #[cfg(target_os = "linux")]
    wayland_layer_size: (u32, u32),
    #[cfg(target_os = "linux")]
    wayland_last_cursor: Option<egui::CursorIcon>,
    #[cfg(target_os = "linux")]
    wayland_last_hit_regions: (
        Option<overlay_backend::OverlayRect>,
        Option<overlay_backend::OverlayRect>,
    ),
    #[cfg(target_os = "linux")]
    wayland_logical_outputs: Vec<overlay_backend::LogicalOutputBounds>,
    #[cfg(target_os = "linux")]
    wayland_outputs_unavailable: bool,
    hotkey_listener: Option<hotkey::GlobalHotkeyListener>,
    pub(super) hotkey_recording: bool,
    dota_watcher: Option<dota_watch::DotaProcessWatcher>,
    updates: Updates,
    update_notice: updates::UpdateNotice,
    dota_link: DotaLink,
    dota_link_open: bool,
    dota_link_noticed: bool,
    dota_folder_input: String,
    /// Another program listens where Dota 2 sends its data.
    gsi_port_taken: bool,
}

impl Drop for TrueSightGuiApp {
    fn drop(&mut self) {
        self.stop_stratz_clipboard_watch();
        if let Some(stop) = self.stratz_paste_stop.take() {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        #[cfg(target_os = "linux")]
        drop(self.wayland_layer.take());
    }
}

impl TrueSightGuiApp {
    pub fn new(
        session: AppSession,
        gsi_listener: Option<BoundedGsiListener>,
        vision_worker: Option<BoundedVisionWorker>,
    ) -> Self {
        let account_input = session
            .cache_mgr
            .player_account_id
            .map(|id| id.to_string())
            .unwrap_or_default();
        let status_banner = if vision_worker.is_none() && !session.vision_detail.is_empty() {
            session.vision_detail.clone()
        } else {
            "Click any Ally (P1..P5) or Enemy (P1..P5) slot card, type hero name, and press Enter."
                .into()
        };
        let onboarding_dismissed = session.onboarding_dismissed;
        let dota_folder_input = session.dota_folder.clone().unwrap_or_default();
        Self {
            session,
            gsi_listener,
            vision_worker,
            textures: GuiTextureCache::default(),
            overlay_textures: GuiTextureCache::default(),
            style_configured: None,
            matrix_tab: MatrixTab::Counter,
            picker_target: None,
            picker_search: String::new(),
            focus_picker_input: false,
            drag_slot: None,
            suggest_filter: String::new(),
            status_banner,
            options_open: false,
            account_editor_open: false,
            account_input,
            enemy_scout_role: None,
            onboarding_open: !onboarding_dismissed,
            onboarding_dismissed,
            onboarding_step: 0,
            stratz_clipboard_watch_until: None,
            stratz_clipboard_rx: None,
            stratz_clipboard_stop: None,
            stratz_clipboard_baseline: None,
            stratz_paste_rx: None,
            stratz_paste_stop: None,
            #[cfg(test)]
            test_clipboard_override: None,
            stratz_paste_open: false,
            stratz_token_input: String::new(),
            native_monitors_probed: false,
            overlay_applied_click_through: None,
            overlay_passthrough_repaint_frames: 0,
            overlay_drag_armed: None,
            overlay_resize_armed: None,
            overlay_resize_grip: Vec2::ZERO,
            overlay_resized_by_app: cfg!(target_os = "windows"),
            overlay_editing: false,
            overlay_viewport_sync: overlay_sync::OverlayViewportSyncState::default(),
            last_overlay_is_post_draft: None,
            overlay_backend: overlay_backend::OverlayBackendKind::EframeViewport,
            overlay_ctx: egui::Context::default(),
            overlay_ctx_style_configured: None,
            #[cfg(target_os = "linux")]
            overlay_rasterizer: overlay_raster::OverlayRasterizer::new(),
            #[cfg(target_os = "linux")]
            wayland_layer: None,
            #[cfg(target_os = "linux")]
            wayland_layer_visible: false,
            #[cfg(target_os = "linux")]
            wayland_layer_scale: 1,
            #[cfg(target_os = "linux")]
            wayland_layer_size: (380, 230),
            #[cfg(target_os = "linux")]
            wayland_last_cursor: None,
            #[cfg(target_os = "linux")]
            wayland_last_hit_regions: (None, None),
            #[cfg(target_os = "linux")]
            wayland_logical_outputs: Vec::new(),
            #[cfg(target_os = "linux")]
            wayland_outputs_unavailable: false,
            hotkey_listener: None,
            hotkey_recording: false,
            dota_watcher: None,
            updates: Updates::default(),
            update_notice: Default::default(),
            dota_link: DotaLink::default(),
            dota_link_open: false,
            dota_link_noticed: false,
            dota_folder_input,
            gsi_port_taken: false,
        }
    }

    fn is_non_repeating_key_pressed(ctx: &egui::Context, target: egui::Key) -> bool {
        ctx.input(|i| {
            i.events.iter().any(|ev| {
                matches!(
                    ev,
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } if *key == target
                        && !modifiers.ctrl
                        && !modifiers.alt
                        && !modifiers.shift
                        && !modifiers.command
                )
            })
        })
    }

    /// Clears the active draft and transient UI selection state.
    pub(super) fn reset_draft_ui(&mut self) {
        self.session.reset_draft();
        self.picker_target = None;
        self.enemy_scout_role = None;
        self.drag_slot = None;
        let tr = i18n::strings(self.session.ui_language);
        self.status_banner = tr.status_draft_cleared.into();
    }

    /// Toggles overlay mouse click-through immediately and requests immediate repaints on both
    /// the main and overlay viewports so Wayland/X11/Windows input masks update right away.
    pub(super) fn set_overlay_click_through_live(&mut self, ctx: &egui::Context, enabled: bool) {
        self.session.set_overlay_click_through(enabled);
        self.overlay_passthrough_repaint_frames = 2;
        #[cfg(target_os = "linux")]
        if self.overlay_backend == overlay_backend::OverlayBackendKind::WaylandLayerShell
            && let Some(layer) = &self.wayland_layer
        {
            layer.send(overlay_backend::LayerCommand::SetClickThrough(enabled));
        }
        let overlay_id = egui::ViewportId::from_hash_of("truesight_compact_overlay");
        ctx.request_repaint();
        ctx.request_repaint_of(overlay_id);
        let tr = i18n::strings(self.session.ui_language);
        self.status_banner = if enabled {
            i18n::with_hotkey_label(
                tr.status_pass_enabled,
                &self.session.pass_hotkey.format_label(),
            )
        } else {
            tr.status_pass_disabled.into()
        };
    }

    pub(super) fn apply_account_input(&mut self) -> Option<AccountLinkConfig> {
        let Ok(raw) = self.account_input.trim().parse::<u64>() else {
            self.status_banner = "Enter a numeric Steam32 or Steam64 ID.".into();
            return None;
        };
        let Some(s32) = normalize_steam32_id(raw) else {
            self.status_banner = "Invalid Steam32/Steam64 account ID.".into();
            return None;
        };
        self.session.set_account_id(Some(s32), true);
        let syncing = self.session.sync_if_player_stale();
        self.status_banner = if syncing || self.session.sync_in_flight {
            format!("Linked Steam32 account #{s32} (syncing player cache...).")
        } else {
            format!("Linked Steam32 account #{s32}.")
        };
        Some(AccountLinkConfig::Explicit(s32))
    }

    pub(super) fn apply_auto_account(&mut self) -> AccountLinkConfig {
        self.session.set_account_auto();
        let _ = self.session.sync_if_player_stale();
        self.status_banner = format!("Auto account mode: {}.", self.session.db_status);
        AccountLinkConfig::Auto
    }

    pub(super) fn active_enemy_scout_role(&self) -> Role {
        if let Some(role) = self.enemy_scout_role {
            return role;
        }
        (0..TEAM_SIZE)
            .find(|&idx| self.session.draft.enemies[idx].is_none())
            .and_then(|idx| Role::ALL.get(idx).copied())
            .unwrap_or(Role::Carry)
    }

    fn configure_visuals(&mut self, ctx: &egui::Context) {
        let theme = self.session.ui_theme;
        if self.style_configured != Some(theme) {
            self.style_configured = Some(theme);
            Self::configure_visuals_for(ctx);
        }
    }

    /// Applies the active palette, its rendered textures and its fonts to `ctx`.
    pub(super) fn configure_visuals_for(ctx: &egui::Context) {
        ctx.set_visuals(skin::visuals());
        skin::sync_skin(ctx, pal().theme);
        skin::install_fonts(ctx, pal().theme);
    }
}

#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, Copy)]
pub struct SlotTelemetry {
    pub row: Rect,
    pub portrait: Rect,
    pub mid: Rect,
    pub mid_content_bottom: f32,
    pub net: Rect,
    pub clear: Option<Rect>,
}

impl Default for SlotTelemetry {
    fn default() -> Self {
        Self {
            row: Rect::NOTHING,
            portrait: Rect::NOTHING,
            mid: Rect::NOTHING,
            mid_content_bottom: 0.0,
            net: Rect::NOTHING,
            clear: None,
        }
    }
}

#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone)]
pub struct LayoutRects {
    pub top_bar: Rect,
    pub options_button: Rect,
    pub info_button: Rect,
    pub reset_button: Rect,
    pub bracket_bar: Rect,
    pub overlay_pass_unlock_button: Option<Rect>,
    pub options_window: Option<Rect>,
    pub options_demo_button: Option<Rect>,
    pub options_lang_buttons: Option<[Rect; crate::session::UiLanguage::COUNT]>,
    pub onboarding_window: Option<Rect>,
    pub onboarding_lang_buttons: Option<[Rect; crate::session::UiLanguage::COUNT]>,
    pub account_window: Option<Rect>,
    pub account_apply_button: Option<Rect>,
    pub account_close_button: Option<Rect>,
    pub allies: Rect,
    pub oracle: Rect,
    pub enemies: Rect,
    pub suggested: Rect,
    pub matrix: Rect,
    pub ally_slots: [SlotTelemetry; TEAM_SIZE],
    pub enemy_slots: [SlotTelemetry; TEAM_SIZE],
    pub enemy_scout_cards: Vec<Rect>,
    pub matrix_cell_size: Vec2,
    pub matrix_grid_rect: Rect,
    pub matrix_h_gap: f32,
    pub matrix_v_gap: f32,
    pub matrix_bottom_y: f32,
    pub docked_comp: Option<Rect>,
    pub comp_enemies_hdr: Rect,
    pub suggested_last_col_max_x: f32,
    pub suggested_comfort_hdr_max_x: f32,
    pub suggested_row_rects: Vec<Rect>,
    pub suggested_vs_row_rects: Vec<Rect>,
    pub suggested_pick_rects: Vec<Rect>,
    pub suggested_pick_stripe_rects: Vec<Option<Rect>>,
    pub scrollable_fallback: bool,
}

impl TrueSightGuiApp {
    pub fn render_frame(&mut self, ui: &mut egui::Ui) -> LayoutRects {
        let ctx_owned = ui.ctx().clone();
        let ctx = &ctx_owned;
        let _palette = skin::activate(self.session.ui_theme);
        self.configure_visuals(ctx);
        self.textures.ensure_loaded(ctx);

        let gsi_was_missing = self.session.is_gsi_missing();
        self.session
            .poll_live_sources(self.gsi_listener.as_mut(), self.vision_worker.as_mut());
        if !gsi_was_missing && self.session.is_gsi_missing() {
            self.status_banner = i18n::GSI_MISSING.get(self.session.ui_language).into();
        }
        self.sync_dota_watcher();
        self.poll_updates(ctx);
        self.poll_dota_link(ctx);
        self.poll_stratz_clipboard_watcher();
        self.poll_stratz_clipboard_paste();
        if self
            .is_watching_stratz_clipboard(truesight_adapters::sync::LocalCacheManager::now_unix())
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        if self.stratz_paste_rx.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if let Some(notice) = self.session.last_sync_notice.take() {
            self.status_banner = notice;
        }
        let (f8_root, pass_toggled_this_frame) = self.handle_pass_hotkey_frame(ctx);

        let analysis = self.session.evaluate_analysis();
        let mut rects = LayoutRects {
            top_bar: Rect::NOTHING,
            options_button: Rect::NOTHING,
            info_button: Rect::NOTHING,
            reset_button: Rect::NOTHING,
            bracket_bar: Rect::NOTHING,
            overlay_pass_unlock_button: None,
            options_window: None,
            options_demo_button: None,
            options_lang_buttons: None,
            onboarding_window: None,
            onboarding_lang_buttons: None,
            account_window: None,
            account_apply_button: None,
            account_close_button: None,
            allies: Rect::NOTHING,
            oracle: Rect::NOTHING,
            enemies: Rect::NOTHING,
            suggested: Rect::NOTHING,
            matrix: Rect::NOTHING,
            ally_slots: [SlotTelemetry::default(); TEAM_SIZE],
            enemy_slots: [SlotTelemetry::default(); TEAM_SIZE],
            enemy_scout_cards: Vec::new(),
            matrix_cell_size: Vec2::ZERO,
            matrix_grid_rect: Rect::NOTHING,
            matrix_h_gap: 0.0,
            matrix_v_gap: 0.0,
            matrix_bottom_y: 0.0,
            docked_comp: None,
            comp_enemies_hdr: Rect::NOTHING,
            suggested_last_col_max_x: 0.0,
            suggested_comfort_hdr_max_x: 0.0,
            suggested_row_rects: Vec::new(),
            suggested_vs_row_rects: Vec::new(),
            suggested_pick_rects: Vec::new(),
            suggested_pick_stripe_rects: Vec::new(),
            scrollable_fallback: false,
        };

        effects::begin_frame(ctx, &self.session);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(pal().void)
                    .inner_margin(Margin::same(10)),
            )
            .show(ui, |ui| {
                effects::paint_pool(ui);
                let avail_w = ui.available_width();
                let avail_h = ui.available_height();
                let needs_h_scroll = avail_w < MIN_UNSCROLLED_W;
                let needs_v_scroll = avail_h < MIN_UNSCROLLED_H;
                let needs_scroll = needs_h_scroll || needs_v_scroll;
                rects.scrollable_fallback = needs_scroll;

                let layout_w = avail_w.max(MIN_UNSCROLLED_W);
                let layout_h = avail_h.max(MIN_UNSCROLLED_H);
                if needs_scroll {
                    egui::ScrollArea::new([needs_h_scroll, needs_v_scroll])
                        .id_salt("truesight_viewport_fallback_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.allocate_ui_with_layout(
                                vec2(layout_w, layout_h),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    self.render_workspace_body(
                                        ui, &analysis, &mut rects, layout_w, layout_h,
                                    );
                                },
                            );
                        });
                } else {
                    self.render_workspace_body(ui, &analysis, &mut rects, layout_w, layout_h);
                }
            });

        let (opts_win, opts_demo, opts_lang_btns) =
            self.render_options_window(ctx, rects.top_bar.max.y);
        rects.options_window = opts_win;
        rects.options_demo_button = opts_demo;
        rects.options_lang_buttons = opts_lang_btns;
        let (guide_win, guide_lang_btns) = self.render_onboarding_window(ctx);
        self.render_share_question(ctx);
        self.render_update_notice(ctx);
        rects.onboarding_window = guide_win;
        rects.onboarding_lang_buttons = guide_lang_btns;

        if self.drag_slot.is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            if ctx.input(|i| i.pointer.any_released()) {
                self.drag_slot = None;
            }
        }

        if self.account_editor_open {
            let mut close_modal = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            let screen = ctx.content_rect();
            let top_anchor_y =
                (rects.top_bar.max.y + 4.0).clamp(14.0, (screen.height() - 120.0).max(14.0));
            let (anchor_offset, max_acct_w, input_w) = if let Some(opts_rect) = rects.options_window
            {
                let left_space = opts_rect.min.x - screen.left() - 20.0;
                if left_space >= 260.0 {
                    let mw = (left_space - 22.0).clamp(238.0, 340.0);
                    let iw = if mw >= 310.0 {
                        240.0
                    } else {
                        (mw - 40.0).clamp(160.0, 240.0)
                    };
                    (
                        vec2(
                            opts_rect.min.x - screen.right() - 8.0,
                            opts_rect.min.y - screen.top(),
                        ),
                        mw,
                        iw,
                    )
                } else {
                    let mw = (screen.width() - 24.0).clamp(240.0, 340.0);
                    (
                        vec2(-12.0, opts_rect.max.y + 8.0 - screen.top()),
                        mw,
                        240.0_f32.min((mw - 40.0).max(160.0)),
                    )
                }
            } else {
                let mw = (screen.width() - 24.0).clamp(260.0, 340.0);
                (vec2(-12.0, top_anchor_y - screen.top()), mw, 240.0)
            };

            let tr = i18n::strings(self.session.ui_language);
            let title = RichText::new(tr.account_window_title).font(skin::display_font(ctx, 15.0));
            let acct_resp = egui::Window::new(title)
                .id(egui::Id::unique("truesight_account_editor_window"))
                .collapsible(false)
                .resizable(false)
                .fade_in(false)
                .anchor(Align2::RIGHT_TOP, anchor_offset)
                .constrain_to(screen)
                .frame(hud_modal_frame(ctx))
                .max_width(max_acct_w)
                .show(ctx, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(tr.account_prompt)
                                .size(11.0)
                                .color(pal().text),
                        )
                        .wrap(),
                    );
                    ui.add_space(4.0);
                    let enter_pressed = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.account_input)
                                .desired_width(input_w)
                                .hint_text(tr.account_hint),
                        )
                        .lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.add_space(6.0);
                    let mut apply_rect = None;
                    let mut close_rect = None;
                    ui.horizontal(|ui| {
                        let apply_resp = ui.button(tr.apply_btn);
                        apply_rect = Some(apply_resp.rect);
                        if (apply_resp.clicked() || enter_pressed)
                            && let Some(cfg) = self.apply_account_input()
                        {
                            let _ = save_account_config(cfg);
                            close_modal = true;
                        }
                        if ui.button(tr.auto_vdf_btn).clicked() {
                            let cfg = self.apply_auto_account();
                            let _ = save_account_config(cfg);
                            close_modal = true;
                        }
                        if ui.button(tr.unlink_btn).clicked() {
                            self.session.set_account_id(None, true);
                            let _ = save_account_config(AccountLinkConfig::Unlinked);
                            self.status_banner = "Account unlinked (neutral 0.0% comfort).".into();
                            close_modal = true;
                        }
                        let close_resp = ui.button(tr.close_btn);
                        close_rect = Some(close_resp.rect);
                        if close_resp.clicked() {
                            close_modal = true;
                        }
                    });
                    (apply_rect, close_rect)
                });
            if close_modal {
                self.account_editor_open = false;
            }
            if let Some(r) = &acct_resp {
                let painter = ctx.layer_painter(r.response.layer_id);
                surfaces::paint_modal_gemstone_accents(&painter, r.response.rect);
                if let Some((apply_r, close_r)) = r.inner {
                    rects.account_apply_button = apply_r;
                    rects.account_close_button = close_r;
                }
            }
            rects.account_window = acct_resp.map(|r| r.response.rect);
        }

        #[cfg(target_os = "linux")]
        let handled_wayland_layer =
            if self.overlay_backend == overlay_backend::OverlayBackendKind::WaylandLayerShell {
                self.step_wayland_layer_overlay(ctx);
                true
            } else {
                false
            };
        #[cfg(not(target_os = "linux"))]
        let handled_wayland_layer = false;

        if !handled_wayland_layer && self.session.is_overlay_visible() {
            self.render_viewport_overlay(ctx, f8_root, pass_toggled_this_frame);
        } else if !handled_wayland_layer {
            self.overlay_applied_click_through = None;
            self.overlay_passthrough_repaint_frames = 0;
            self.overlay_drag_armed = None;
            self.overlay_resize_armed = None;
            self.overlay_viewport_sync.reset();
            self.last_overlay_is_post_draft = None;
        }

        rects
    }

    fn render_workspace_body(
        &mut self,
        ui: &mut egui::Ui,
        analysis: &DraftAnalysis5v5,
        rects: &mut LayoutRects,
        total_w: f32,
        total_h: f32,
    ) {
        let gap = if total_w < 1120.0 { 8.0 } else { 10.0 };
        let compact_h = total_h < 760.0;

        // 1. Top Bar
        let top_out = self.render_top_bar(ui);
        rects.top_bar = top_out.bar;
        rects.options_button = top_out.options_button;
        rects.info_button = top_out.info_button;
        rects.reset_button = top_out.reset_button;
        rects.bracket_bar = top_out.bracket_bar;
        rects.overlay_pass_unlock_button = top_out.overlay_pass_unlock_button;
        ui.add_space(if compact_h { 8.0 } else { 10.0 });

        // 2. Top Row: Allies (238..356px) | Oracle (flex) | Enemies (238..356px)
        let side_w = (total_w * 0.275).clamp(238.0, 356.0);
        let center_w = (total_w - 2.0 * side_w - 2.0 * gap).max(320.0);
        let top_row_h = if compact_h { 324.0_f32 } else { 368.0_f32 };

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(
                vec2(side_w, top_row_h),
                Layout::top_down(Align::Min),
                |ui| {
                    rects.allies =
                        self.render_team_card(ui, analysis, Side::Allies, &mut rects.ally_slots);
                },
            );
            ui.allocate_ui_with_layout(
                vec2(center_w, top_row_h),
                Layout::top_down(Align::Min),
                |ui| {
                    rects.oracle =
                        self.render_oracle_card(ui, analysis, &mut rects.enemy_scout_cards);
                },
            );
            ui.allocate_ui_with_layout(
                vec2(side_w, top_row_h),
                Layout::top_down(Align::Min),
                |ui| {
                    rects.enemies =
                        self.render_team_card(ui, analysis, Side::Enemies, &mut rects.enemy_slots);
                },
            );
        });

        ui.add_space(if compact_h { 8.0 } else { 10.0 });

        // 3. Bottom Row: Suggested Picks (flex) | 5v5 Matrix / Comp (square-coupled)
        let bottom_h = ui.available_height().max(220.0);
        let ideal_cell = ((bottom_h - 122.0) / 7.0).floor().clamp(20.0, 56.0);
        let matrix_min_w = if total_w < 1100.0 { 276.0 } else { 360.0 };
        let matrix_max_w = (total_w * 0.36).max(matrix_min_w);
        let matrix_w = (7.0 * ideal_cell + 6.0 * 4.0 + 24.0).clamp(matrix_min_w, matrix_max_w);
        let recs_w = (total_w - matrix_w - gap).max(320.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(
                vec2(recs_w, bottom_h),
                Layout::top_down(Align::Min),
                |ui| {
                    if self.session.is_post_draft_build_view() {
                        let b_out = self.render_item_build_card(ui);
                        rects.suggested = b_out.card;
                    } else {
                        let s_out = self.render_suggested_picks_card(ui);
                        rects.suggested = s_out.card;
                        rects.suggested_last_col_max_x = s_out.last_col_max_x;
                        rects.suggested_comfort_hdr_max_x = s_out.comfort_hdr_max_x;
                        rects.suggested_row_rects = s_out.row_rects;
                        rects.suggested_vs_row_rects = s_out.vs_row_rects;
                        rects.suggested_pick_rects = s_out.pick_rects;
                        rects.suggested_pick_stripe_rects = s_out.pick_stripe_rects;
                    }
                },
            );
            let dock_comp = bottom_h >= 740.0;
            ui.allocate_ui_with_layout(
                vec2(matrix_w, bottom_h),
                Layout::top_down(Align::Min),
                |ui| {
                    if dock_comp {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let matrix_h = (bottom_h * 0.56).clamp(380.0, 496.0);
                        let comp_h = (bottom_h - matrix_h - gap).max(220.0);
                        let mut m_out = None;
                        ui.allocate_ui_with_layout(
                            vec2(matrix_w, matrix_h),
                            Layout::top_down(Align::Min),
                            |ui| {
                                m_out = Some(self.render_matrix_card(ui, analysis, true));
                            },
                        );
                        ui.add_space(gap);
                        let mut comp_out = None;
                        ui.allocate_ui_with_layout(
                            vec2(matrix_w, comp_h),
                            Layout::top_down(Align::Min),
                            |ui| {
                                comp_out = Some(self.render_comp_card(ui, analysis));
                            },
                        );
                        if let (Some(m), Some((c_rect, c_hdr))) = (m_out, comp_out) {
                            rects.matrix = m.card.union(c_rect);
                            rects.matrix_grid_rect = m.grid;
                            rects.matrix_cell_size = m.cell_size;
                            rects.matrix_h_gap = m.h_gap;
                            rects.matrix_v_gap = m.v_gap;
                            rects.matrix_bottom_y = m.bottom_y;
                            rects.docked_comp = Some(c_rect);
                            rects.comp_enemies_hdr = c_hdr;
                        }
                    } else {
                        let m = self.render_matrix_card(ui, analysis, false);
                        rects.matrix = m.card;
                        rects.matrix_grid_rect = m.grid;
                        rects.matrix_cell_size = m.cell_size;
                        rects.matrix_h_gap = m.h_gap;
                        rects.matrix_v_gap = m.v_gap;
                        rects.matrix_bottom_y = m.bottom_y;
                        rects.comp_enemies_hdr = m.comp_enemies_hdr;
                    }
                },
            );
        });
    }
}

impl eframe::App for TrueSightGuiApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Keep secondary overlay viewports transparent (primary viewport fills pal().void explicitly).
        egui::Color32::TRANSPARENT.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let _ = self.render_frame(ui);
        // Keep the 250 ms tick: the GSI listener and vision worker have no wake-up channel into
        // egui, so `poll_live_sources` (inside `render_frame`) only runs on frames. Per-frame cost is
        // kept low by the memoized derived state in `AppSession` and the rasterizer's dirty check.
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(250));
    }
}

#[cfg(test)]
pub(crate) use top_bar::build_viewport_builder;
#[cfg(not(test))]
use top_bar::build_viewport_builder;

/// Builds the native `eframe` host configuration, explicitly pinning `Renderer::Glow` so
/// Windows executes the upstream transparent WGL/DWM viewport handling in `eframe 0.37`.
pub(crate) fn build_native_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: build_viewport_builder(),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    }
}

pub fn run_gui(
    session: AppSession,
    gsi_listener: Option<BoundedGsiListener>,
    vision_worker: Option<BoundedVisionWorker>,
) -> Result<(), String> {
    let options = build_native_options();
    let updates = Updates::for_running_program();
    let restart = updates.restart_command();
    eframe::run_native(
        "TrueSight Dota",
        options,
        Box::new(move |cc| {
            let mut app = TrueSightGuiApp::new(session, gsi_listener, vision_worker);
            app.updates = updates;
            app.gsi_port_taken = app.gsi_listener.is_none();
            app.dota_link = DotaLink::for_this_computer();
            app.check_dota_link();
            let detected_backend = overlay_backend::detect_overlay_backend();
            #[cfg(target_os = "linux")]
            if detected_backend == overlay_backend::OverlayBackendKind::WaylandLayerShell {
                match wayland_layer::WaylandLayerHandle::start(cc.egui_ctx.clone()) {
                    Ok(handle) => {
                        app.wayland_layer = Some(handle);
                        app.overlay_backend =
                            overlay_backend::OverlayBackendKind::WaylandLayerShell;
                    }
                    Err(_) => {
                        app.overlay_backend = overlay_backend::OverlayBackendKind::EframeViewport;
                    }
                }
            } else {
                app.overlay_backend = detected_backend;
            }
            #[cfg(not(target_os = "linux"))]
            {
                app.overlay_backend = detected_backend;
            }
            app.hotkey_listener = Some(hotkey::GlobalHotkeyListener::start(
                cc.egui_ctx.clone(),
                app.session.pass_hotkey,
            ));
            app.dota_watcher = Some(dota_watch::DotaProcessWatcher::start(cc.egui_ctx.clone()));
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| e.to_string())?;
    // The ports and the windows of this copy are free by now.
    restart.run_if_requested();
    Ok(())
}
