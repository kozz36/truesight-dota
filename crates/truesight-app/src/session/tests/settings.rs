//! Persisted interface settings and the automatic overlay.

use crate::AppSession;

#[test]
fn ui_config_persists_ui_language_and_defaults_to_english_when_missing() {
    use crate::session::{UiConfig, UiLanguage, load_ui_config_from_dir, save_ui_config_to_dir};

    let tmp_dir =
        std::env::temp_dir().join(format!("truesight_ui_lang_cfg_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();

    // Missing config file defaults safely to English.
    let missing = load_ui_config_from_dir(&tmp_dir);
    assert_eq!(missing.ui_language, UiLanguage::En);

    // Unsupported language value falls back to English.
    std::fs::write(tmp_dir.join("ui_config.toml"), "ui_language = \"fr\"\n").unwrap();
    let invalid = load_ui_config_from_dir(&tmp_dir);
    assert_eq!(invalid.ui_language, UiLanguage::En);

    for (raw, expected) in [
        ("pt", UiLanguage::PtBr),
        ("pt-BR", UiLanguage::PtBr),
        ("\"pt_br\"", UiLanguage::PtBr),
    ] {
        assert_eq!(
            UiLanguage::parse(raw),
            Some(expected),
            "{raw} must parse as pt-BR"
        );
    }
    assert_eq!(UiLanguage::PtBr.as_config_str(), "pt-br");
    assert_eq!(UiLanguage::PtBr.code(), "PT");

    for lang in UiLanguage::ALL {
        let cfg = UiConfig {
            ui_language: lang,
            ..UiConfig::default()
        };
        save_ui_config_to_dir(&tmp_dir, &cfg).unwrap();
        let reloaded = load_ui_config_from_dir(&tmp_dir);
        assert_eq!(
            reloaded.ui_language, lang,
            "ui_language {lang:?} must round-trip through ui_config.toml"
        );
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn pass_hotkey_parses_formats_portal_triggers_and_persists_in_ui_config() {
    use crate::session::{PassHotkey, PassHotkeyKey};
    use truesight_adapters::sync::LocalCacheManager;

    let def = PassHotkey::default();
    assert_eq!(def.format_label(), "Ctrl+Shift+T");
    assert_eq!(def.to_portal_trigger(), "CTRL+SHIFT+t");

    let parsed = PassHotkey::parse("ctrl + alt + f10").expect("Ctrl+Alt+F10 must parse");
    assert_eq!(
        parsed,
        PassHotkey {
            ctrl: true,
            alt: true,
            shift: false,
            key: PassHotkeyKey::F10,
        }
    );
    assert_eq!(parsed.format_label(), "Ctrl+Alt+F10");
    assert_eq!(parsed.to_portal_trigger(), "CTRL+ALT+F10");

    // Reject unmodified keys so single-key Dota 2 bindings can never be hijacked.
    assert_eq!(PassHotkey::parse("T"), None);
    assert_eq!(PassHotkey::parse("F9"), None);
    assert_eq!(PassHotkey::parse("Ctrl+"), None);
    assert_eq!(PassHotkey::parse(""), None);

    let tmp_dir = std::env::temp_dir().join(format!("ts_hotkey_cfg_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let mgr = LocalCacheManager::with_optional_account(tmp_dir.clone(), None);
    let mut session = AppSession::with_cache_and_config(mgr, Some(cfg_path.clone())).unwrap();
    assert_eq!(session.pass_hotkey, PassHotkey::default());

    let custom = PassHotkey::parse("Ctrl+Alt+K").unwrap();
    session.set_pass_hotkey(custom);
    let mgr2 = LocalCacheManager::with_optional_account(tmp_dir.clone(), None);
    let reloaded = AppSession::with_cache_and_config(mgr2, Some(cfg_path)).unwrap();
    assert_eq!(reloaded.pass_hotkey, custom);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn auto_overlay_lifecycle_follows_dota_while_manual_pin_stays_always_on() {
    use crate::session::{UiConfig, load_ui_config_from_dir, save_ui_config_to_dir};

    assert!(UiConfig::default().auto_overlay_with_dota);

    let tmp_dir = std::env::temp_dir().join(format!("ts_auto_ov_cfg_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let mgr =
        truesight_adapters::sync::LocalCacheManager::with_optional_account(tmp_dir.clone(), None);
    let mut session = AppSession::with_cache_and_config(mgr, Some(cfg_path.clone())).unwrap();
    assert!(session.auto_overlay_with_dota);
    assert!(!session.overlay_mode);
    assert!(!session.is_overlay_visible());

    // Launch Dota -> overlay auto-enables; close Dota -> overlay closes automatically.
    assert!(session.set_dota_process_running(true));
    assert!(session.is_overlay_visible());
    assert!(session.set_dota_process_running(false));
    assert!(!session.is_overlay_visible());

    // Manual dismiss (`X` / `F8`) while Dota is running suppresses auto-open only until Dota exits.
    session.set_dota_process_running(true);
    assert!(session.is_overlay_visible());
    session.dismiss_overlay();
    assert!(!session.is_overlay_visible());
    assert!(!session.set_dota_process_running(true));
    assert!(!session.is_overlay_visible());
    session.set_dota_process_running(false);
    session.set_dota_process_running(true);
    assert!(session.is_overlay_visible());

    // Disabling the Options toggle hides auto-opened overlay and persists cleanly.
    session.set_auto_overlay_with_dota(false);
    assert!(!session.is_overlay_visible());
    let loaded = load_ui_config_from_dir(&tmp_dir);
    assert!(!loaded.auto_overlay_with_dota);
    save_ui_config_to_dir(&tmp_dir, &loaded).unwrap();

    // Re-enabling auto-overlay while Dota is still closed keeps overlay hidden.
    session.set_dota_process_running(false);
    session.set_auto_overlay_with_dota(true);
    assert!(!session.is_overlay_visible());

    // Manual pin (`COMPACT OVERLAY: ON` button) keeps overlay ALWAYS visible even when Dota closes
    // and even when auto-overlay is turned off.
    session.set_overlay_mode(true);
    assert!(session.is_overlay_visible());
    session.set_dota_process_running(false);
    assert!(session.is_overlay_visible());
    session.set_auto_overlay_with_dota(false);
    assert!(session.is_overlay_visible());

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn auto_overlay_dota_exit_persists_cleared_click_through_to_disk() {
    use crate::session::load_ui_config_from_dir;

    let tmp_dir = std::env::temp_dir().join(format!("ts_auto_ov_pass_exit_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();

    let cfg_path = tmp_dir.join("config.toml");
    let mgr =
        truesight_adapters::sync::LocalCacheManager::with_optional_account(tmp_dir.clone(), None);
    let mut session = AppSession::with_cache_and_config(mgr, Some(cfg_path)).unwrap();
    session.overlay_mode = false;
    session.auto_overlay_with_dota = true;

    assert!(session.set_dota_process_running(true));
    assert!(session.is_overlay_visible());

    // User turns click-through ON during the Dota match (persisted to ui_config.toml).
    session.set_overlay_click_through(true);
    assert!(
        load_ui_config_from_dir(&tmp_dir)
            .overlay_geometry
            .click_through
    );

    // Dota exits: auto-overlay hides, clears PASS, and persists cleared click-through so a restart
    // before the next UI write does not resurrect stale PASS=ON.
    assert!(session.set_dota_process_running(false));
    assert!(!session.is_overlay_visible());
    let reloaded = load_ui_config_from_dir(&tmp_dir);
    assert!(
        !reloaded.overlay_geometry.click_through && !reloaded.build_overlay_geometry.click_through,
        "clearing PASS when Dota exits must persist click_through=false to ui_config.toml"
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
