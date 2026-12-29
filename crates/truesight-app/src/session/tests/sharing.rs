//! Consent to send GSI data.

use crate::session::{AppSession, UiConfig, load_ui_config_from_dir};

#[test]
fn only_a_clear_yes_counts_as_consent() {
    let dir = std::env::temp_dir().join(format!("truesight_share_cfg_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(UiConfig::default().share_gsi, None);
    for (line, expected) in [
        ("", None),
        ("share_gsi =", None),
        ("share_gsi = yes", None),
        ("share_gsi = \"true\"", None),
        ("share_gsi = false", Some(false)),
        ("share_gsi = true", Some(true)),
    ] {
        std::fs::write(dir.join("ui_config.toml"), line).unwrap();
        assert_eq!(load_ui_config_from_dir(&dir).share_gsi, expected, "{line}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn nobody_is_asked_when_the_answer_cannot_be_kept() {
    let session = AppSession::new().unwrap();
    assert_eq!(session.share_gsi, None);
    assert!(!session.needs_share_answer());
}
