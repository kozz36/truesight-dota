//! Application session: the `AppSession` state container and its behavior, split by responsibility.
//!
//! This file owns the `AppSession` struct and its constructor; each submodule adds one cohesive
//! `impl AppSession` block (or the supporting types) and the public items are re-exported here so
//! `crate::session::X` paths stay stable.

mod appearance;
mod build;
mod config;
mod derived;
#[cfg(feature = "gui")]
mod dota_link;
mod draft;
mod hotkey;
mod live;
mod midway;
mod midway_buy;
mod midway_layout;
mod overlay;
mod overlay_geometry;
mod stratz;
mod sync;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(feature = "gui")]
mod updates;

// Re-exports preserve the pre-split `session::X` paths even where no in-crate caller uses them.
#[cfg(feature = "gui")]
pub use appearance::CLICK_REST_RANGE;
use appearance::DEFAULT_CLICK_REST_SECS;
#[allow(unused_imports)]
pub use appearance::{OverlayTheme, UiTheme};
#[allow(unused_imports)]
pub use config::{UiConfig, UiLanguage, load_ui_config_from_dir, save_ui_config_to_dir};
#[allow(unused_imports)]
pub use derived::{DerivedComputeCounts, Tracked};
#[cfg(feature = "gui")]
pub use dota_link::DotaLink;
#[allow(unused_imports)]
pub use hotkey::{PassHotkey, PassHotkeyKey};
#[allow(unused_imports)]
pub use midway::{MidwayState, ShopOffer};
#[allow(unused_imports)]
pub use midway_buy::AntiqueRecipe;
#[allow(unused_imports)]
pub use midway_layout::{
    Dock, ItemsView, MidwayFrame, MidwayLayout, MidwayPanel, MidwaySection, Place, PurchasesView,
    RecipesView, ZOOM_RANGE,
};
#[allow(unused_imports)]
pub use overlay::{
    DEFAULT_OVERLAY_OPACITY, MAX_OVERLAY_OPACITY, MIN_OVERLAY_OPACITY, MonitorRect, OverlayGeometry,
};
#[allow(unused_imports)]
pub use stratz::{StratzTokenInfo, parse_stratz_jwt_claims};
#[cfg(feature = "gui")]
pub use updates::{UpdateStatus, Updates};

use derived::DerivedCache;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc::Receiver};
use stratz::{is_stratz_exp_expired, resolve_stratz_exp};
use sync::{BackgroundSyncRunner, SyncCompletion};
use truesight_adapters::item_repo::SeededItemMetaRepository;
use truesight_adapters::sync::{
    BracketConfig, LocalCacheManager, load_app_config, load_app_config_from,
};
use truesight_adapters::update::UpdateChannel;
use truesight_core::domain::{
    Bracket, DraftState, HeroId, ItemId, Role, Side, TEAM_SIZE, counter_trait_table_patch,
};
use truesight_core::math::{MatchupMatrix, ModelWeights};
use truesight_core::ports::StatsRepository;

/// User-selected item variant override keyed by `(hero_id, role, primary_item_id)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VariantSelection {
    /// Hero for which this build variant override was chosen.
    pub hero_id: HeroId,
    /// Role for which this build variant override was chosen.
    pub role: Role,
    /// Original primary item ID of the build step before swapping.
    pub primary_item_id: ItemId,
    /// Currently selected variant item ID replacing `primary_item_id`.
    pub variant_item_id: ItemId,
}

/// Active UI presentation state and persisted configuration backing the desktop/CLI views.
pub struct AppSession {
    pub draft: DraftState,
    pub matrix: Tracked<MatchupMatrix>,
    pub weights: ModelWeights,
    pub cache_mgr: LocalCacheManager,
    /// Active bracket selection policy (`Auto` from OpenDota `rank_tier` or `Explicit` override).
    pub bracket_config: BracketConfig,
    config_path: Option<PathBuf>,
    pub db_status: String,
    pub last_gsi_state: String,
    pub vision_available: bool,
    pub vision_error: bool,
    pub vision_status: String,
    pub vision_detail: String,
    vision_backend: Option<truesight_adapters::vision::CaptureBackendKind>,
    last_runtime_health: Option<truesight_adapters::vision::CaptureRuntimeHealth>,
    pub ally_locked_slots: [bool; TEAM_SIZE],
    pub enemy_locked_slots: [bool; TEAM_SIZE],
    pub manually_dismissed: Vec<HeroId>,
    pub local_player_hero: Option<HeroId>,
    pub local_player_hero_from_gsi: bool,
    /// Allied slot whose GSI-confirmed local hero was manually replaced (for example by `PICK`).
    /// The comfort anchor belongs to that slot, so it stays there while the GSI hero is off the
    /// board, even if the slot is later emptied by a swap. Cleared on reset, faction flip, clearing
    /// that occupied slot, a new GSI hero, or when GSI returns.
    replaced_anchor_slot: Option<usize>,
    /// Optional allied hero explicitly clicked/selected for browsing item builds without altering local-player identity.
    pub build_view_hero: Option<HeroId>,
    pub sync_in_flight: bool,
    pending_item_build_refresh: bool,
    pub last_sync_notice: Option<String>,
    sync_generation: u64,
    sync_rx: Option<Receiver<SyncCompletion>>,
    sync_workers: Vec<std::thread::JoinHandle<()>>,
    sync_runner: BackgroundSyncRunner,
    last_rules_state: Option<String>,
    /// When GSI last reported a game state.
    last_rules_state_at: Option<std::time::Instant>,
    /// Whether the top bar on screen is the one of a match, for when GSI reports nothing.
    match_bar_seen: bool,
    vision_reset_pending: bool,
    vision_slots: [[Option<HeroId>; TEAM_SIZE]; 2],
    vision_owned: Vec<(Side, HeroId)>,
    pub onboarding_dismissed: bool,
    /// Where the user says Dota 2 is, if it was not found.
    pub dota_folder: Option<String>,
    pub stratz_api_token: Option<String>,
    pub stratz_token_exp: Option<u64>,
    pub pending_stratz_steam32_link: Option<u64>,
    pub item_repo: Tracked<SeededItemMetaRepository>,
    derived: RefCell<DerivedCache>,
    pub game_time_secs: i32,
    pub owned_items: Vec<ItemId>,
    /// Confirmed GSI owner of [`AppSession::owned_items`], kept across manual slot clears so fallback allies never inherit another hero's inventory.
    pub owned_items_owner: Option<HeroId>,
    pub selected_build_variants: Vec<VariantSelection>,
    pub post_draft_view_override: Option<bool>,
    pub active_game_patch: String,
    pub overlay_mode: bool,
    pub auto_overlay_with_dota: bool,
    pub dota_process_running: bool,
    pub auto_overlay_dismissed: bool,
    pub overlay_geometry: OverlayGeometry,
    pub build_overlay_geometry: OverlayGeometry,
    pub overlay_opacity: f32,
    pub active_monitor_rect: Option<MonitorRect>,
    pub known_monitors: Vec<MonitorRect>,
    pub active_capture_strip_rect: Option<(f32, f32, f32, f32)>,
    pub ui_language: UiLanguage,
    pub ui_theme: UiTheme,
    pub overlay_theme: OverlayTheme,
    pub ambient_effects: bool,
    pub click_rest_secs: u32,
    pub pass_hotkey: PassHotkey,
    /// Midway of Madness event view; `None` while the regular 5v5 draft is shown.
    pub midway: Option<MidwayState>,
    /// Whether the last map the game reported was one of the event.
    midway_run_seen: bool,
    /// The event view was opened by a run, not by the user, and closes with the next other match.
    midway_opened_by_run: bool,
    pub midway_layout: MidwayLayout,
    /// Whether GSI data may be sent to the developers; `None` until the user answers.
    pub share_gsi: Option<bool>,
    /// Chosen releases; `None` follows the kind of version that is running.
    pub update_channel: Option<UpdateChannel>,
    /// Install new versions without asking, while Dota 2 is closed.
    pub auto_update: bool,
    /// Look for new versions and show a notice, without installing them.
    pub announce_updates: bool,
}

impl Drop for AppSession {
    fn drop(&mut self) {
        let _ = self.cache_mgr.cancel_in_flight();
        self.reap_finished_sync_workers();
    }
}

impl AppSession {
    pub fn new() -> Result<Self, String> {
        Self::from_cache_and_config(LocalCacheManager::auto_detected(), None, None)
    }

    /// Creates a session backed by explicit cache/config paths (used by integration tests).
    pub fn with_cache_and_config(
        cache_mgr: LocalCacheManager,
        config_path: Option<PathBuf>,
    ) -> Result<Self, String> {
        Self::from_cache_and_config(cache_mgr, config_path.clone(), config_path)
    }

    fn from_cache_and_config(
        mut cache_mgr: LocalCacheManager,
        read_config_path: Option<PathBuf>,
        write_config_path: Option<PathBuf>,
    ) -> Result<Self, String> {
        let app_cfg = read_config_path
            .as_deref()
            .map(load_app_config_from)
            .unwrap_or_else(load_app_config);
        let initial_bracket = match app_cfg.bracket {
            BracketConfig::Explicit(b) => b,
            BracketConfig::Auto => cache_mgr
                .read_cached_player_bracket()
                .unwrap_or(Bracket::Legend),
        };
        let repo = cache_mgr.build_repository();
        let matrix = repo
            .load_matrix(initial_bracket)
            .map_err(|e| e.to_string())?;
        let item_repo = cache_mgr.build_item_repository();
        let active_game_patch = cache_mgr
            .read_cached_game_patch()
            .unwrap_or_else(|| counter_trait_table_patch().to_string());
        let ui_cfg = read_config_path
            .as_deref()
            .and_then(Path::parent)
            .map(load_ui_config_from_dir)
            .unwrap_or_default();
        let now = LocalCacheManager::now_unix();
        let resolved_exp =
            resolve_stratz_exp(ui_cfg.stratz_api_token.as_deref(), ui_cfg.stratz_token_exp);
        if !is_stratz_exp_expired(resolved_exp, now) {
            cache_mgr.stratz_api_token = ui_cfg.stratz_api_token.clone();
            cache_mgr.stratz_token_exp = resolved_exp;
        }
        let db_status = cache_mgr.freshness_badge(now);
        Ok(Self {
            draft: DraftState {
                bracket: initial_bracket,
                ..DraftState::default()
            },
            matrix: Tracked::new(matrix),
            weights: ModelWeights::default(),
            cache_mgr,
            bracket_config: app_cfg.bracket,
            config_path: write_config_path,
            db_status,
            last_gsi_state: "IDLE (Waiting for Dota 2 GSI)".into(),
            vision_available: false,
            vision_error: false,
            vision_status: "CAP: MANUAL".into(),
            vision_detail: "Manual pick mode (screen capture inactive).".into(),
            vision_backend: None,
            last_runtime_health: None,
            ally_locked_slots: [false; TEAM_SIZE],
            enemy_locked_slots: [false; TEAM_SIZE],
            manually_dismissed: Vec::new(),
            local_player_hero: None,
            local_player_hero_from_gsi: false,
            replaced_anchor_slot: None,
            build_view_hero: None,
            sync_in_flight: false,
            pending_item_build_refresh: false,
            last_sync_notice: None,
            sync_generation: 0,
            sync_rx: None,
            sync_workers: Vec::new(),
            sync_runner: Arc::new(|mgr, force| {
                mgr.sync_from_opendota(force).map_err(|e| e.to_string())
            }),
            last_rules_state: None,
            last_rules_state_at: None,
            match_bar_seen: false,
            vision_reset_pending: false,
            vision_slots: [[None; TEAM_SIZE]; 2],
            vision_owned: Vec::new(),
            onboarding_dismissed: ui_cfg.onboarding_dismissed,
            dota_folder: ui_cfg.dota_folder.clone(),
            stratz_api_token: ui_cfg.stratz_api_token,
            stratz_token_exp: resolved_exp,
            pending_stratz_steam32_link: None,
            item_repo: Tracked::new(item_repo),
            derived: RefCell::new(DerivedCache::default()),
            game_time_secs: 0,
            owned_items: Vec::new(),
            owned_items_owner: None,
            selected_build_variants: Vec::new(),
            post_draft_view_override: None,
            active_game_patch,
            overlay_mode: ui_cfg.overlay_mode,
            auto_overlay_with_dota: ui_cfg.auto_overlay_with_dota,
            dota_process_running: false,
            auto_overlay_dismissed: false,
            overlay_geometry: ui_cfg.overlay_geometry,
            build_overlay_geometry: ui_cfg.build_overlay_geometry,
            overlay_opacity: Self::sanitize_overlay_opacity(ui_cfg.overlay_opacity),
            active_monitor_rect: None,
            known_monitors: Vec::new(),
            active_capture_strip_rect: None,
            ui_language: ui_cfg.ui_language,
            ui_theme: ui_cfg.ui_theme,
            overlay_theme: ui_cfg.overlay_theme,
            ambient_effects: ui_cfg.ambient_effects,
            click_rest_secs: ui_cfg.click_rest_secs,
            pass_hotkey: ui_cfg.pass_hotkey,
            midway: None,
            midway_run_seen: false,
            midway_opened_by_run: false,
            midway_layout: ui_cfg.midway_layout,
            share_gsi: ui_cfg.share_gsi,
            update_channel: ui_cfg.update_channel,
            auto_update: ui_cfg.auto_update,
            announce_updates: ui_cfg.announce_updates,
        })
    }
}
