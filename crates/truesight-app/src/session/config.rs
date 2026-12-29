//! Persisted UI configuration (`ui_config.toml`): UI language, config model, load/save and persistence setters.

use super::MidwayLayout;
use super::stratz::{is_stratz_exp_expired, resolve_stratz_exp};
use super::{
    AppSession, DEFAULT_CLICK_REST_SECS, DEFAULT_OVERLAY_OPACITY, OverlayGeometry, OverlayTheme,
    PassHotkey, UiTheme,
};
use std::path::{Path, PathBuf};
use truesight_adapters::sync::{LocalCacheManager, config_file_path};
use truesight_adapters::update::UpdateChannel;

/// Supported GUI display languages (`[ES]`, `[EN]`, `[RU]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiLanguage {
    #[default]
    En,
    Es,
    Ru,
    /// Brazilian Portuguese.
    PtBr,
}

impl UiLanguage {
    /// Number of supported UI languages.
    pub const COUNT: usize = 4;

    /// Display order in language selector bars (`[ES]`, `[EN]`, `[RU]`, `[PT]`).
    pub const ALL: [Self; Self::COUNT] = [Self::Es, Self::En, Self::Ru, Self::PtBr];

    /// Compact uppercase selector pill label (`"ES"`, `"EN"`, `"RU"`, `"PT"`).
    pub const fn code(self) -> &'static str {
        match self {
            Self::Es => "ES",
            Self::En => "EN",
            Self::Ru => "RU",
            Self::PtBr => "PT",
        }
    }

    /// Canonical lowercase configuration string written to `ui_config.toml`.
    pub const fn as_config_str(self) -> &'static str {
        match self {
            Self::Es => "es",
            Self::En => "en",
            Self::Ru => "ru",
            Self::PtBr => "pt-br",
        }
    }

    /// Parses a persisted or locale string into `UiLanguage` (case-insensitive, trims quotes).
    pub fn parse(raw: &str) -> Option<Self> {
        let norm = raw.trim().trim_matches('"').trim().to_ascii_lowercase();
        match norm.as_str() {
            "en" | "en-us" | "en-gb" => Some(Self::En),
            "es" | "es-es" | "es-la" | "es-pe" | "es-mx" => Some(Self::Es),
            "ru" | "ru-ru" => Some(Self::Ru),
            "pt" | "pt-br" | "pt_br" => Some(Self::PtBr),
            _ => None,
        }
    }
}

/// Persisted UI onboarding, overlay, language, hotkey, and STRATZ token state stored in `ui_config.toml`.
#[derive(Debug, Clone, PartialEq)]
pub struct UiConfig {
    pub onboarding_dismissed: bool,
    pub stratz_api_token: Option<String>,
    pub stratz_token_exp: Option<u64>,
    pub overlay_mode: bool,
    pub auto_overlay_with_dota: bool,
    pub overlay_geometry: OverlayGeometry,
    pub build_overlay_geometry: OverlayGeometry,
    pub overlay_opacity: f32,
    pub ui_language: UiLanguage,
    pub pass_hotkey: PassHotkey,
    pub ui_theme: UiTheme,
    pub dota_folder: Option<String>,
    pub overlay_theme: OverlayTheme,
    pub ambient_effects: bool,
    /// Least seconds between two click flares.
    pub click_rest_secs: u32,
    pub midway_layout: MidwayLayout,
    /// See [`AppSession::share_gsi`].
    pub share_gsi: Option<bool>,
    /// See [`AppSession::update_channel`].
    pub update_channel: Option<UpdateChannel>,
    pub auto_update: bool,
    /// See [`AppSession::announce_updates`].
    pub announce_updates: bool,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            onboarding_dismissed: false,
            stratz_api_token: None,
            stratz_token_exp: None,
            overlay_mode: false,
            auto_overlay_with_dota: true,
            overlay_geometry: OverlayGeometry::default(),
            build_overlay_geometry: OverlayGeometry::default_build(),
            overlay_opacity: DEFAULT_OVERLAY_OPACITY,
            ui_language: UiLanguage::default(),
            pass_hotkey: PassHotkey::default(),
            ui_theme: UiTheme::default(),
            dota_folder: None,
            overlay_theme: OverlayTheme::default(),
            ambient_effects: true,
            click_rest_secs: DEFAULT_CLICK_REST_SECS,
            midway_layout: MidwayLayout::default(),
            share_gsi: None,
            update_channel: None,
            auto_update: false,
            announce_updates: true,
        }
    }
}

/// Loads `ui_config.toml` from `config_dir` (returns defaults if missing or unreadable).
pub fn load_ui_config_from_dir(config_dir: &Path) -> UiConfig {
    let path = config_dir.join("ui_config.toml");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return UiConfig::default();
    };
    let mut cfg = UiConfig::default();
    let mut has_build_x = false;
    let mut has_build_y = false;
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "onboarding_dismissed" => cfg.onboarding_dismissed = val == "true",
            "stratz_api_token" => {
                let s = val.trim_matches('"').trim();
                if !s.is_empty() {
                    cfg.stratz_api_token = Some(s.to_string());
                }
            }
            "stratz_token_exp" => {
                cfg.stratz_token_exp = val.parse::<u64>().ok();
            }
            "dota_folder" => {
                let folder = val.trim_matches('"');
                cfg.dota_folder = (!folder.is_empty()).then(|| folder.to_owned());
            }
            "overlay_mode" => cfg.overlay_mode = val == "true",
            "auto_overlay_with_dota" => cfg.auto_overlay_with_dota = val == "true",
            "overlay_x" => {
                if let Ok(x) = val.parse::<f32>() {
                    cfg.overlay_geometry.x = x;
                }
            }
            "overlay_y" => {
                if let Ok(y) = val.parse::<f32>() {
                    cfg.overlay_geometry.y = y;
                }
            }
            "overlay_width" => {
                if let Ok(w) = val.parse::<f32>() {
                    cfg.overlay_geometry.width = w;
                }
            }
            "overlay_height" => {
                if let Ok(h) = val.parse::<f32>() {
                    cfg.overlay_geometry.height = h;
                }
            }
            "build_overlay_x" => {
                if let Ok(x) = val.parse::<f32>() {
                    cfg.build_overlay_geometry.x = x;
                    has_build_x = true;
                }
            }
            "build_overlay_y" => {
                if let Ok(y) = val.parse::<f32>() {
                    cfg.build_overlay_geometry.y = y;
                    has_build_y = true;
                }
            }
            "build_overlay_width" => {
                if let Ok(w) = val.parse::<f32>() {
                    cfg.build_overlay_geometry.width = w;
                }
            }
            "build_overlay_height" => {
                if let Ok(h) = val.parse::<f32>() {
                    cfg.build_overlay_geometry.height = h;
                }
            }
            "overlay_click_through" => cfg.overlay_geometry.click_through = val == "true",
            "overlay_opacity" => {
                if let Ok(op) = val.parse::<f32>() {
                    cfg.overlay_opacity = AppSession::sanitize_overlay_opacity(op);
                }
            }
            "ui_language" => {
                if let Some(lang) = UiLanguage::parse(val) {
                    cfg.ui_language = lang;
                }
            }
            "ui_theme" => cfg.ui_theme = UiTheme::parse(val).unwrap_or_default(),
            "overlay_theme" => cfg.overlay_theme = OverlayTheme::parse(val).unwrap_or_default(),
            "ambient_effects" => cfg.ambient_effects = val != "false",
            "click_rest_secs" => {
                if let Ok(secs) = val.parse::<u32>() {
                    cfg.click_rest_secs = AppSession::sanitize_click_rest(secs);
                }
            }
            "midway_layout" => cfg.midway_layout = MidwayLayout::parse(val),
            // Anything unclear counts as not answered, never as a yes.
            "share_gsi" => cfg.share_gsi = val.parse().ok(),
            "update_channel" => cfg.update_channel = UpdateChannel::parse(val),
            "auto_update" => cfg.auto_update = val == "true",
            "announce_updates" => cfg.announce_updates = val != "false",
            "pass_hotkey" => {
                if let Some(hk) = PassHotkey::parse(val) {
                    cfg.pass_hotkey = hk;
                }
            }
            _ => {}
        }
    }
    if !has_build_x {
        cfg.build_overlay_geometry.x = cfg.overlay_geometry.x;
    }
    if !has_build_y {
        cfg.build_overlay_geometry.y = cfg.overlay_geometry.y;
    }
    cfg.build_overlay_geometry.click_through = cfg.overlay_geometry.click_through;
    if cfg.stratz_token_exp.is_none() {
        cfg.stratz_token_exp = resolve_stratz_exp(cfg.stratz_api_token.as_deref(), None);
    }
    cfg
}

/// Persists `ui_config.toml` atomically into `config_dir`, creating an owner-only (`0600`) file on Unix before writing.
pub fn save_ui_config_to_dir(config_dir: &Path, cfg: &UiConfig) -> Result<(), String> {
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    std::fs::create_dir_all(config_dir).map_err(|e| e.to_string())?;
    let target_path = config_dir.join("ui_config.toml");
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp_path = config_dir.join(format!(
        ".ui_config.toml.tmp.{}.{nanos}",
        std::process::id()
    ));

    let mut body = format!("onboarding_dismissed = {}\n", cfg.onboarding_dismissed);
    body.push_str(&format!("overlay_mode = {}\n", cfg.overlay_mode));
    body.push_str(&format!(
        "auto_overlay_with_dota = {}\n",
        cfg.auto_overlay_with_dota
    ));
    body.push_str(&format!("overlay_x = {}\n", cfg.overlay_geometry.x));
    body.push_str(&format!("overlay_y = {}\n", cfg.overlay_geometry.y));
    body.push_str(&format!("overlay_width = {}\n", cfg.overlay_geometry.width));
    body.push_str(&format!(
        "overlay_height = {}\n",
        cfg.overlay_geometry.height
    ));
    body.push_str(&format!(
        "overlay_click_through = {}\n",
        cfg.overlay_geometry.click_through
    ));
    body.push_str(&format!(
        "build_overlay_x = {}\n",
        cfg.build_overlay_geometry.x
    ));
    body.push_str(&format!(
        "build_overlay_y = {}\n",
        cfg.build_overlay_geometry.y
    ));
    body.push_str(&format!(
        "build_overlay_width = {}\n",
        cfg.build_overlay_geometry.width
    ));
    body.push_str(&format!(
        "build_overlay_height = {}\n",
        cfg.build_overlay_geometry.height
    ));
    body.push_str(&format!(
        "overlay_opacity = {:.2}\n",
        AppSession::sanitize_overlay_opacity(cfg.overlay_opacity)
    ));
    body.push_str(&format!(
        "ui_language = \"{}\"\n",
        cfg.ui_language.as_config_str()
    ));
    body.push_str(&format!(
        "pass_hotkey = \"{}\"\n",
        cfg.pass_hotkey.format_label()
    ));
    body.push_str(&format!(
        "ui_theme = \"{}\"\n",
        cfg.ui_theme.as_config_str()
    ));
    body.push_str(&format!(
        "overlay_theme = \"{}\"\n",
        cfg.overlay_theme.as_config_str()
    ));
    body.push_str(&format!("ambient_effects = {}\n", cfg.ambient_effects));
    body.push_str(&format!("click_rest_secs = {}\n", cfg.click_rest_secs));
    body.push_str(&format!(
        "midway_layout = \"{}\"\n",
        cfg.midway_layout.to_config()
    ));
    if let Some(folder) = &cfg.dota_folder {
        body.push_str(&format!("dota_folder = \"{folder}\"\n"));
    }
    if let Some(share) = cfg.share_gsi {
        body.push_str(&format!("share_gsi = {share}\n"));
    }
    if let Some(channel) = cfg.update_channel {
        let channel = channel.as_config_str();
        body.push_str(&format!("update_channel = \"{channel}\"\n"));
    }
    body.push_str(&format!("auto_update = {}\n", cfg.auto_update));
    let announce = cfg.announce_updates;
    body.push_str(&format!("announce_updates = {announce}\n"));
    if let Some(token) = cfg.stratz_api_token.as_deref().filter(|t| !t.is_empty()) {
        let escaped = token.replace('"', "");
        body.push_str(&format!("stratz_api_token = \"{escaped}\"\n"));
    }
    if let Some(exp) = cfg.stratz_token_exp {
        body.push_str(&format!("stratz_token_exp = {exp}\n"));
    }

    let write_res: Result<(), std::io::Error> = (|| {
        #[cfg(unix)]
        let mut file = {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            let f = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&tmp_path)?;
            f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
            f
        };
        #[cfg(not(unix))]
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp_path)?;

        file.write_all(body.as_bytes())?;
        file.flush()?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err.to_string());
    }

    if let Err(err) = std::fs::rename(&tmp_path, &target_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err.to_string());
    }
    Ok(())
}

impl AppSession {
    /// Enables saving manual bracket and UI config changes to the OS config directory.
    pub fn enable_default_config_persistence(&mut self) {
        self.enable_config_persistence_for_path(config_file_path());
    }

    pub(crate) fn enable_config_persistence_for_path(&mut self, cfg_path: PathBuf) {
        if let Some(dir) = cfg_path.parent() {
            let ui_cfg = load_ui_config_from_dir(dir);
            let now = LocalCacheManager::now_unix();
            let resolved_exp =
                resolve_stratz_exp(ui_cfg.stratz_api_token.as_deref(), ui_cfg.stratz_token_exp);
            self.onboarding_dismissed = ui_cfg.onboarding_dismissed;
            self.stratz_api_token = ui_cfg.stratz_api_token;
            self.stratz_token_exp = resolved_exp;
            self.overlay_mode = ui_cfg.overlay_mode;
            self.auto_overlay_with_dota = ui_cfg.auto_overlay_with_dota;
            self.overlay_geometry = ui_cfg.overlay_geometry;
            self.build_overlay_geometry = ui_cfg.build_overlay_geometry;
            self.overlay_opacity = Self::sanitize_overlay_opacity(ui_cfg.overlay_opacity);
            self.ui_language = ui_cfg.ui_language;
            self.pass_hotkey = ui_cfg.pass_hotkey;
            self.ui_theme = ui_cfg.ui_theme;
            self.dota_folder = ui_cfg.dota_folder;
            self.overlay_theme = ui_cfg.overlay_theme;
            self.ambient_effects = ui_cfg.ambient_effects;
            self.click_rest_secs = ui_cfg.click_rest_secs;
            self.midway_layout = ui_cfg.midway_layout;
            self.share_gsi = ui_cfg.share_gsi;
            self.update_channel = ui_cfg.update_channel;
            self.auto_update = ui_cfg.auto_update;
            self.announce_updates = ui_cfg.announce_updates;
            if is_stratz_exp_expired(resolved_exp, now) {
                self.cache_mgr.stratz_api_token = None;
                self.cache_mgr.stratz_token_exp = None;
            } else {
                self.cache_mgr.stratz_api_token = self.stratz_api_token.clone();
                self.cache_mgr.stratz_token_exp = resolved_exp;
            }
        }
        self.config_path = Some(cfg_path);
    }

    pub(super) fn persist_ui_config(&mut self) -> Result<(), String> {
        if let Some(dir) = self.config_path.as_deref().and_then(Path::parent) {
            let cfg = UiConfig {
                onboarding_dismissed: self.onboarding_dismissed,
                stratz_api_token: self.stratz_api_token.clone(),
                stratz_token_exp: self.stratz_token_exp,
                overlay_mode: self.overlay_mode,
                auto_overlay_with_dota: self.auto_overlay_with_dota,
                overlay_geometry: self.overlay_geometry,
                build_overlay_geometry: self.build_overlay_geometry,
                overlay_opacity: self.overlay_opacity,
                ui_language: self.ui_language,
                pass_hotkey: self.pass_hotkey,
                ui_theme: self.ui_theme,
                dota_folder: self.dota_folder.clone(),
                overlay_theme: self.overlay_theme,
                ambient_effects: self.ambient_effects,
                click_rest_secs: self.click_rest_secs,
                midway_layout: self.midway_layout.clone(),
                share_gsi: self.share_gsi,
                update_channel: self.update_channel,
                auto_update: self.auto_update,
                announce_updates: self.announce_updates,
            };
            if let Err(err) = save_ui_config_to_dir(dir, &cfg) {
                self.last_sync_notice = Some(format!(
                    "Warning: failed to save ui_config.toml ({err}); changes apply to this session only."
                ));
                return Err(err);
            }
        }
        Ok(())
    }

    /// Persists the onboarding dismissal preference when config persistence is enabled.
    pub fn set_onboarding_dismissed(&mut self, dismissed: bool) -> Result<(), String> {
        self.onboarding_dismissed = dismissed;
        self.persist_ui_config()
    }

    /// Whether the user still has to be asked about sharing. Only when the answer can be remembered.
    pub fn needs_share_answer(&self) -> bool {
        self.share_gsi.is_none() && self.config_path.is_some()
    }

    /// Stores the answer of the user. Live sources follow it from their next poll on.
    pub fn set_share_gsi(&mut self, share: bool) {
        self.share_gsi = Some(share);
        let _ = self.persist_ui_config();
    }

    /// Updates and persists the selected UI display language (`es`, `en`, `ru`).
    pub fn set_ui_language(&mut self, language: UiLanguage) {
        self.ui_language = language;
        let _ = self.persist_ui_config();
    }

    /// Updates and persists the pass-through toggle hotkey (`ui_config.toml`).
    pub fn set_pass_hotkey(&mut self, hotkey: PassHotkey) {
        self.pass_hotkey = hotkey;
        let _ = self.persist_ui_config();
    }
}
