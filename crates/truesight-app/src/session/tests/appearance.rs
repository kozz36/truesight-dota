use crate::session::{AppSession, OverlayTheme, UiConfig, UiTheme, load_ui_config_from_dir};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use truesight_adapters::sync::LocalCacheManager;
use truesight_core::ports::DraftEvent;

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
    assert_eq!(newer.ui_language, crate::session::UiLanguage::Es);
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

#[test]
fn malformed_appearance_values_use_the_defaults() {
    let dir = temp_config_dir("malformed");
    for body in [
        "",
        "ui_theme =\noverlay_theme =\nambient_effects =\nclick_rest_secs =\n",
        "ui_theme = \"\"\noverlay_theme = 7\nclick_rest_secs = -1\n",
        "ui_theme = [1]\nclick_rest_secs = 10.5\n",
        "click_rest_secs = 99999999999999999999\n",
        "\u{0}\u{1} garbage\n====\n",
    ] {
        std::fs::write(dir.join("ui_config.toml"), body).expect("write");
        let c = load_ui_config_from_dir(&dir);
        let read = (
            c.ui_theme,
            c.overlay_theme,
            c.ambient_effects,
            c.click_rest_secs,
        );
        assert_eq!(
            read,
            (UiTheme::Gem, OverlayTheme::SameAsApp, true, 10),
            "{body:?}"
        );
    }
}

#[test]
fn changing_the_theme_of_an_old_config_keeps_every_other_setting() {
    let dir = temp_config_dir("preserve");
    let old = "onboarding_dismissed = true\noverlay_mode = true\nauto_overlay_with_dota = false\n\
        overlay_x = 11\noverlay_y = 12\noverlay_width = 400\noverlay_height = 240\n\
        overlay_click_through = true\noverlay_opacity = 0.55\nui_language = \"ru\"\n\
        pass_hotkey = \"Ctrl+Shift+Y\"\nstratz_token_exp = 4102444800\nstratz_api_token = \"abc.def.ghi\"\n";
    std::fs::write(dir.join("ui_config.toml"), old).expect("write");
    let mut expected = load_ui_config_from_dir(&dir);
    let mut session = test_session();
    session.enable_config_persistence_for_path(dir.join("config.toml"));
    session.set_ui_theme(UiTheme::Aether);
    expected.ui_theme = UiTheme::Aether;
    let after = load_ui_config_from_dir(&dir);
    assert_eq!(format!("{after:?}"), format!("{expected:?}"));
}

#[test]
fn a_match_that_gsi_stops_reporting_is_no_longer_live() {
    let mut session = test_session();
    let after = |secs| Instant::now() + Duration::from_secs(secs);
    let state = |name: &str| DraftEvent::GameRulesStateChanged {
        state_name: name.into(),
        game_time_secs: 600,
    };
    assert!(!session.is_match_live(after(0)));
    session.apply_event(state("DOTA_GAMERULES_STATE_GAME_IN_PROGRESS"));
    assert!(
        session.is_match_live(after(61)),
        "a late heartbeat is not the end"
    );
    assert!(!session.is_match_live(after(91)));
    assert!(
        session.is_match_running(),
        "the build panel stays as it was"
    );
    session.apply_event(state("DOTA_GAMERULES_STATE_POST_GAME"));
    assert!(!session.is_match_live(after(0)));
}
