//! Appearance preferences: visual theme, compact overlay theme, and ambient effects.

use super::AppSession;

/// Visual theme of the desktop window (and of the overlay unless it is overridden).
///
/// Data colours (good, bad, neutral) never depend on the theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum UiTheme {
    /// Rendered Gem of True Sight stone set in rock.
    #[default]
    Gem,
    /// Matte graphite without images or effects.
    Sober,
}

impl UiTheme {
    /// Display order in the appearance picker.
    pub const ALL: [Self; 2] = [Self::Gem, Self::Sober];

    /// Canonical value written to `ui_config.toml`.
    pub const fn as_config_str(self) -> &'static str {
        match self {
            Self::Gem => "gem",
            Self::Sober => "sober",
        }
    }

    /// Parses a persisted value; unknown themes (e.g. from a newer version) return `None`.
    pub fn parse(raw: &str) -> Option<Self> {
        let norm = raw.trim().trim_matches('"').trim();
        Self::ALL
            .into_iter()
            .find(|theme| theme.as_config_str().eq_ignore_ascii_case(norm))
    }
}

/// Theme policy of the compact overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OverlayTheme {
    /// Follow [`UiTheme`].
    #[default]
    SameAsApp,
    /// Always use [`UiTheme::Sober`] over the game.
    Sober,
}

impl OverlayTheme {
    /// Canonical value written to `ui_config.toml`.
    pub const fn as_config_str(self) -> &'static str {
        match self {
            Self::SameAsApp => "app",
            Self::Sober => "sober",
        }
    }

    /// Parses a persisted value.
    pub fn parse(raw: &str) -> Option<Self> {
        let norm = raw.trim().trim_matches('"').trim();
        [Self::SameAsApp, Self::Sober]
            .into_iter()
            .find(|theme| theme.as_config_str().eq_ignore_ascii_case(norm))
    }
}

impl AppSession {
    /// Theme the compact overlay must be painted with.
    pub fn effective_overlay_theme(&self) -> UiTheme {
        match self.overlay_theme {
            OverlayTheme::SameAsApp => self.ui_theme,
            OverlayTheme::Sober => UiTheme::Sober,
        }
    }

    /// Updates and persists the visual theme.
    pub fn set_ui_theme(&mut self, theme: UiTheme) {
        self.ui_theme = theme;
        let _ = self.persist_ui_config();
    }

    /// Updates and persists the overlay theme policy.
    pub fn set_overlay_theme(&mut self, theme: OverlayTheme) {
        self.overlay_theme = theme;
        let _ = self.persist_ui_config();
    }

    /// Updates and persists whether ambient effects may play.
    pub fn set_ambient_effects(&mut self, enabled: bool) {
        self.ambient_effects = enabled;
        let _ = self.persist_ui_config();
    }
}
