//! Account-link, bracket and app configuration persisted in `config.json`.

use super::account::normalize_steam32_id;
use super::atomic_write_file;
use crate::platform::{PlatformEnv, resolve_config_file_path_for};
use std::fs;
use std::path::{Path, PathBuf};
use truesight_core::domain::Bracket;
use truesight_core::ports::PortError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountLinkConfig {
    Auto,
    Explicit(u64),
    Unlinked,
}

/// Persisted bracket selection policy stored in `config.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BracketConfig {
    /// Follow OpenDota `/api/players/{id}` `rank_tier` when linked, defaulting to `Legend`.
    #[default]
    Auto,
    /// Preserve the user's explicit medal selection across restarts and account syncs.
    Explicit(Bracket),
}

/// Unified user configuration loaded from and saved to `config.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppConfig {
    /// Persisted Steam account linking mode.
    pub account_link: AccountLinkConfig,
    /// Persisted medal bracket selection mode.
    pub bracket: BracketConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            account_link: AccountLinkConfig::Auto,
            bracket: BracketConfig::Auto,
        }
    }
}

pub fn config_file_path() -> PathBuf {
    resolve_config_file_path_for(std::env::consts::OS, &PlatformEnv::from_process())
}

/// Loads unified `AppConfig` (`account_id` + `bracket`) from an explicit `config.toml` path.
pub fn load_app_config_from(path: &Path) -> AppConfig {
    let mut cfg = AppConfig::default();
    let Ok(content) = fs::read_to_string(path) else {
        return cfg;
    };
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let cleaned = v.trim().trim_matches('"');
        match key {
            "account_id" => {
                if cleaned.eq_ignore_ascii_case("none") || cleaned.eq_ignore_ascii_case("unlinked")
                {
                    cfg.account_link = AccountLinkConfig::Unlinked;
                } else if cleaned.eq_ignore_ascii_case("auto") {
                    cfg.account_link = AccountLinkConfig::Auto;
                } else if let Ok(raw) = cleaned.parse::<u64>()
                    && let Some(id) = normalize_steam32_id(raw)
                {
                    cfg.account_link = AccountLinkConfig::Explicit(id);
                }
            }
            "bracket" => {
                if cleaned.eq_ignore_ascii_case("auto") {
                    cfg.bracket = BracketConfig::Auto;
                } else if let Some(b) = Bracket::parse_label(cleaned) {
                    cfg.bracket = BracketConfig::Explicit(b);
                }
            }
            _ => {}
        }
    }
    cfg
}

/// Loads unified `AppConfig` from the OS `config.toml`, honoring `TRUESIGHT_STEAM32_ID`.
pub fn load_app_config() -> AppConfig {
    let mut cfg = load_app_config_from(&config_file_path());
    if let Ok(env_val) = std::env::var("TRUESIGHT_STEAM32_ID") {
        let trimmed = env_val.trim();
        if trimmed.eq_ignore_ascii_case("none") || trimmed.eq_ignore_ascii_case("unlinked") {
            cfg.account_link = AccountLinkConfig::Unlinked;
        } else if let Ok(raw) = trimmed.parse::<u64>()
            && let Some(id) = normalize_steam32_id(raw)
        {
            cfg.account_link = AccountLinkConfig::Explicit(id);
        }
    }
    cfg
}

pub fn load_account_config() -> AccountLinkConfig {
    load_app_config().account_link
}

fn save_app_config_to(path: &Path, cfg: AppConfig) -> Result<(), PortError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| PortError(e.to_string()))?;
    }
    let acct_val = match cfg.account_link {
        AccountLinkConfig::Auto => "\"auto\"".to_string(),
        AccountLinkConfig::Unlinked => "\"none\"".to_string(),
        AccountLinkConfig::Explicit(id) => id.to_string(),
    };
    let bracket_val = match cfg.bracket {
        BracketConfig::Auto => "auto".to_string(),
        BracketConfig::Explicit(b) => b.label().to_ascii_lowercase(),
    };
    let body = format!("account_id = {acct_val}\nbracket = \"{bracket_val}\"\n");
    atomic_write_file(path, &body)
}

/// Updates `account_id` in `path` while preserving any persisted `bracket` selection.
pub fn save_account_config_to(path: &Path, mode: AccountLinkConfig) -> Result<(), PortError> {
    let mut cfg = load_app_config_from(path);
    cfg.account_link = mode;
    save_app_config_to(path, cfg)
}

pub fn save_account_config(mode: AccountLinkConfig) -> Result<(), PortError> {
    save_account_config_to(&config_file_path(), mode)
}

/// Updates `bracket` in `path` while preserving any persisted `account_id` setting.
pub fn save_bracket_config_to(path: &Path, mode: BracketConfig) -> Result<(), PortError> {
    let mut cfg = load_app_config_from(path);
    cfg.bracket = mode;
    save_app_config_to(path, cfg)
}

/// Updates `bracket` in the default OS `config.toml` while preserving `account_id`.
pub fn save_bracket_config(mode: BracketConfig) -> Result<(), PortError> {
    save_bracket_config_to(&config_file_path(), mode)
}
