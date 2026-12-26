use super::{AppSession, OverlayTheme, UiConfig, UiTheme, load_ui_config_from_dir};
use std::path::PathBuf;
use truesight_adapters::sync::LocalCacheManager;

fn test_session() -> AppSession {
    let cache = std::env::temp_dir().join("truesight_appearance_cache");
    AppSession::with_cache_and_config(LocalCacheManager::with_optional_account(cache, None), None)
        .expect("session")
}

fn temp_config_dir(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("truesight_appearance_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp config dir");
    dir
}

#[test]
fn appearance_defaults_to_gem_with_matching_overlay_and_effects() {
    let cfg = UiConfig::default();
    assert_eq!(cfg.ui_theme, UiTheme::Gem);
    assert_eq!(cfg.overlay_theme, OverlayTheme::SameAsApp);
    assert!(cfg.ambient_effects);
    assert_eq!(cfg.click_rest_secs, 10);
    assert_eq!(test_session().effective_overlay_theme(), UiTheme::Gem);
}

#[test]
fn appearance_choices_survive_a_restart() {
    let dir = temp_config_dir("roundtrip");
    let path = dir.join("config.toml");
    let mut session = test_session();
    session.enable_config_persistence_for_path(path.clone());
    session.set_ui_theme(UiTheme::Sober);
    session.set_overlay_theme(OverlayTheme::Sober);
    session.set_ambient_effects(false);
    session.set_click_rest_secs(25);

    let mut restarted = test_session();
    restarted.enable_config_persistence_for_path(path);
    assert_eq!(restarted.ui_theme, UiTheme::Sober);
    assert_eq!(restarted.overlay_theme, OverlayTheme::Sober);
    assert!(!restarted.ambient_effects);
    assert_eq!(restarted.click_rest_secs, 25);
    std::fs::remove_dir_all(dir).expect("cleanup");
}

#[test]
fn old_or_unknown_appearance_values_fall_back_and_keep_other_settings() {
    let dir = temp_config_dir("fallback");
    let file = dir.join("ui_config.toml");
    std::fs::write(&file, "overlay_opacity = 0.70\nui_language = \"es\"\n").expect("old config");
    let old = load_ui_config_from_dir(&dir);
    assert_eq!(
        (old.ui_theme, old.overlay_theme),
        (UiTheme::Gem, OverlayTheme::SameAsApp)
    );
    assert!(old.ambient_effects);
    assert_eq!(old.click_rest_secs, 10);
    assert!((old.overlay_opacity - 0.70).abs() < 1e-6);

    std::fs::write(
        &file,
        "ui_theme = \"some_future_theme\"\noverlay_theme = \"???\"\nambient_effects = maybe\nclick_rest_secs = soon\nui_language = \"es\"\n",
    )
    .expect("newer config");
    let newer = load_ui_config_from_dir(&dir);
    assert_eq!(
        (newer.ui_theme, newer.overlay_theme),
        (UiTheme::Gem, OverlayTheme::SameAsApp)
    );
    assert!(newer.ambient_effects);
    assert_eq!(newer.click_rest_secs, 10);
    for (written, read) in [("1", 5), ("4000", 60)] {
        std::fs::write(&file, format!("click_rest_secs = {written}\n")).expect("edited config");
        assert_eq!(load_ui_config_from_dir(&dir).click_rest_secs, read);
    }
    assert_eq!(newer.ui_language, super::UiLanguage::Es);
    std::fs::remove_dir_all(dir).expect("cleanup");
}

#[test]
fn overlay_theme_follows_the_app_unless_forced_sober() {
    let mut session = test_session();
    for theme in UiTheme::ALL {
        session.set_ui_theme(theme);
        session.set_overlay_theme(OverlayTheme::SameAsApp);
        assert_eq!(session.effective_overlay_theme(), theme);
        session.set_overlay_theme(OverlayTheme::Sober);
        assert_eq!(session.effective_overlay_theme(), UiTheme::Sober);
        assert_eq!(session.ui_theme, theme);
    }
}

#[test]
fn every_theme_has_a_distinct_config_value_that_parses_back() {
    let mut seen = std::collections::HashSet::new();
    for theme in UiTheme::ALL {
        assert_eq!(UiTheme::parse(theme.as_config_str()), Some(theme));
        assert!(seen.insert(theme.as_config_str()), "{theme:?}");
    }
}
