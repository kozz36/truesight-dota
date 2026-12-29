//! The notice for a match that Dota 2 sends no data about.

use super::support::{OptionsFolder, find};
use crate::gui::*;
use crate::session::UiLanguage;
use truesight_core::ports::DraftEvent;

#[test]
fn options_explain_how_to_connect_dota_when_a_match_sends_no_data() {
    let folder = OptionsFolder::new("gsi_notice");
    for language in UiLanguage::ALL {
        let (mut app, ctx) = (folder.app(), egui::Context::default());
        app.session.share_gsi = Some(false);
        app.session.ui_language = language;
        app.options_open = true;
        let _ = find(&mut app, &ctx, "GSI ·");
        assert!(find(&mut app, &ctx, "install-gsi.ps1").is_none());
        app.session
            .apply_event(DraftEvent::TopBarSeen { playing: true });
        assert!(
            find(&mut app, &ctx, "install-gsi.ps1").is_some(),
            "{language:?}"
        );
    }
}
