//! Connection with Dota 2 in the options window and in the quick guide.

use super::support::{OptionsFolder, click, find, frame, render_at_viewport};
use crate::gui::*;
use crate::session::{DotaLink, UiLanguage};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use truesight_adapters::dota_setup::{DotaSetup, GsiFile, LaunchOption};
use truesight_core::ports::DraftEvent;

fn setup(file: GsiFile, launch: LaunchOption) -> DotaSetup {
    let mut setup = DotaSetup::default();
    (setup.file, setup.launch) = (file, launch);
    setup
}

/// A computer in this state, where installing works or not. Returns the folders it was asked about.
fn computer(state: DotaSetup, works: bool) -> (DotaLink, Arc<Mutex<Vec<Option<String>>>>) {
    let state = Arc::new(Mutex::new(state));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (seen, folders) = (Arc::clone(&state), Arc::clone(&asked));
    let inspect = move |folder: Option<std::path::PathBuf>, _| {
        let folder = folder.map(|folder| folder.display().to_string());
        folders.lock().unwrap().push(folder);
        seen.lock().unwrap().clone()
    };
    let install = move |_: &DotaSetup| {
        if works {
            state.lock().unwrap().file = GsiFile::Current;
        }
        works
    };
    (
        DotaLink::with_work(Arc::new(inspect), Arc::new(install)),
        asked,
    )
}

fn settle(app: &mut TrueSightGuiApp, ctx: &egui::Context) {
    let start = Instant::now();
    while app.dota_link.is_busy() {
        assert!(start.elapsed() < Duration::from_secs(5), "the job ends");
        std::thread::sleep(Duration::from_millis(2));
        frame(app, ctx, Vec::new());
    }
}

fn options(folder: &OptionsFolder, link: DotaLink) -> (TrueSightGuiApp, egui::Context) {
    let (mut app, ctx) = (folder.app(), egui::Context::default());
    app.session.share_gsi = Some(false);
    app.options_open = true;
    app.dota_link = link;
    app.check_dota_link();
    settle(&mut app, &ctx);
    (app, ctx)
}

fn press(app: &mut TrueSightGuiApp, ctx: &egui::Context, text: &str) {
    let button = find(app, ctx, text).unwrap_or_else(|| panic!("{text} is on screen"));
    click(app, ctx, button.center());
    settle(app, ctx);
}

#[test]
fn a_click_updates_the_file_of_another_version_and_asks_to_restart_dota() {
    let folder = OptionsFolder::new("link_update");
    let (link, _) = computer(setup(GsiFile::Different, LaunchOption::Present), true);
    let (mut app, ctx) = options(&folder, link);
    assert!(app.status_banner.contains("newer Dota 2 data file"));
    press(&mut app, &ctx, "Update file");
    assert!(find(&mut app, &ctx, "1. Data file installed").is_some());
    assert!(find(&mut app, &ctx, "restart it").is_some());
    assert!(find(&mut app, &ctx, "Update file").is_none());
}

#[test]
fn the_notice_at_the_start_waits_for_the_guide_and_the_sync() {
    let folder = OptionsFolder::new("link_notice");
    let (link, _) = computer(setup(GsiFile::Missing, LaunchOption::Present), true);
    let (mut app, ctx) = (folder.app(), egui::Context::default());
    app.onboarding_open = true;
    app.dota_link = link;
    app.check_dota_link();
    settle(&mut app, &ctx);
    assert!(!app.status_banner.contains("data file"));
    app.onboarding_open = false;
    app.session.last_sync_notice = Some("Synced".into());
    frame(&mut app, &ctx, Vec::new());
    frame(&mut app, &ctx, Vec::new());
    assert!(app.status_banner.contains("data file is not installed"));
    app.status_banner = "other".into();
    frame(&mut app, &ctx, Vec::new());
    assert_eq!(app.status_banner, "other", "said once");
}

#[test]
fn a_file_that_cannot_be_written_is_said_and_can_be_tried_again() {
    let folder = OptionsFolder::new("link_failed");
    let (link, _) = computer(setup(GsiFile::Missing, LaunchOption::Present), false);
    let (mut app, ctx) = options(&folder, link);
    press(&mut app, &ctx, "Install file");
    assert!(find(&mut app, &ctx, "could not be written").is_some());
    assert!(find(&mut app, &ctx, "Install file").is_some());
}

#[test]
fn a_ready_computer_shows_no_buttons_drawing_or_notice() {
    let folder = OptionsFolder::new("link_ready");
    let (link, _) = computer(setup(GsiFile::Current, LaunchOption::Present), true);
    let (mut app, ctx) = options(&folder, link);
    assert!(!app.status_banner.contains("data file"));
    assert!(find(&mut app, &ctx, "2. Launch option added").is_none());
    press(&mut app, &ctx, "CONNECTION WITH DOTA 2");
    assert!(find(&mut app, &ctx, "2. Launch option added").is_some());
    for absent in ["Install file", "Update file", "Copy text", "Launch Options"] {
        assert!(find(&mut app, &ctx, absent).is_none(), "{absent}");
    }
}

#[test]
fn the_folder_that_the_user_writes_is_checked_and_remembered() {
    let folder = OptionsFolder::new("link_folder");
    let (link, asked) = computer(setup(GsiFile::NoDota, LaunchOption::Unknown), true);
    let (mut app, ctx) = options(&folder, link);
    app.dota_folder_input = r#" "D:\Games\dota 2 beta" "#.into();
    let field = find(&mut app, &ctx, "1. Dota 2 was not found").unwrap();
    let texts = frame(&mut app, &ctx, Vec::new());
    let button = texts
        .iter()
        .find(|(text, rect)| text == "Check again" && rect.top() > field.bottom())
        .unwrap();
    click(&mut app, &ctx, button.1.center());
    settle(&mut app, &ctx);
    let folder_name = Some("D:/Games/dota 2 beta".to_owned());
    assert_eq!(asked.lock().unwrap().last(), Some(&folder_name));
    assert_eq!(folder.config().dota_folder, folder_name);
    app.session.set_dota_folder(" ");
    assert_eq!(folder.config().dota_folder, None);
}

#[test]
fn the_option_is_copied_and_drawn_where_steam_has_it_in_every_language() {
    let folder = OptionsFolder::new("link_guide");
    for language in UiLanguage::ALL {
        let (link, _) = computer(setup(GsiFile::Current, LaunchOption::Absent), true);
        let (mut app, ctx) = options(&folder, link);
        app.options_open = false;
        app.onboarding_open = true;
        app.onboarding_step = 0;
        app.session.ui_language = language;
        for text in [i18n::STEAM_PROPERTIES, i18n::STEAM_LAUNCH] {
            assert!(find(&mut app, &ctx, text.get(language)).is_some());
        }
        let button = find(&mut app, &ctx, i18n::LINK_COPY.get(language)).unwrap();
        click(&mut app, &ctx, button.center());
        assert_eq!(app.status_banner, i18n::LINK_COPIED.get(language));
        let next = i18n::strings(language).guide_next;
        assert!(find(&mut app, &ctx, next).is_some_and(|next| next.bottom() < 700.0));
    }
}

#[test]
fn the_guide_with_every_step_missing_fits_the_smallest_window() {
    let folder = OptionsFolder::new("link_small");
    for language in UiLanguage::ALL {
        let (link, _) = computer(setup(GsiFile::NoDota, LaunchOption::Absent), true);
        let (mut app, ctx) = options(&folder, link);
        (app.options_open, app.onboarding_open) = (false, true);
        app.session.ui_language = language;
        let layout = render_at_viewport(&mut app, &ctx, vec2(640.0, 440.0));
        let window = layout.onboarding_window.unwrap();
        assert!(
            window.top() >= 0.0 && window.bottom() <= 440.0,
            "{language:?} {window:?}"
        );
    }
}

#[test]
fn the_last_step_tells_waiting_from_silence_data_and_a_taken_port() {
    let folder = OptionsFolder::new("link_data");
    let (link, _) = computer(setup(GsiFile::Current, LaunchOption::Present), true);
    let (mut app, ctx) = options(&folder, link);
    press(&mut app, &ctx, "CONNECTION WITH DOTA 2");
    assert!(find(&mut app, &ctx, "3. No data yet").is_some());
    press(&mut app, &ctx, "CONNECTION WITH DOTA 2");
    assert!(find(&mut app, &ctx, "3. No data yet").is_none());
    let seen = DraftEvent::TopBarSeen { playing: true };
    app.session.apply_event(seen);
    assert!(find(&mut app, &ctx, "3. A match is on screen").is_some());
    app.dota_link_open = true;
    app.session.apply_event(DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_PRE_GAME".into(),
        game_time_secs: 1,
    });
    assert!(find(&mut app, &ctx, "3. Receiving data").is_some());
    app.gsi_port_taken = true;
    assert!(find(&mut app, &ctx, "port 4001").is_some());
}
