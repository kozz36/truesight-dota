//! Updates in the options window.

use super::support::{OptionsFolder, click, find, frame};
use crate::gui::*;
use crate::session::{UiLanguage, UpdateStatus, Updates};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use truesight_adapters::update::{UpdateChannel, UpdateError, Version};

const NEWER: &str = "99.0.0-rc.3";

type Calls = Arc<Mutex<Vec<String>>>;

/// Updates that find `newest` and write down what they are asked to do.
fn fake(newest: &str, installs: Result<(), UpdateError>) -> (Updates, Calls) {
    let calls = Calls::default();
    let (checks, installed) = (Arc::clone(&calls), Arc::clone(&calls));
    let newest = Version::parse(newest);
    let check = move |channel: UpdateChannel| {
        let call = format!("check {}", channel.as_config_str());
        checks.lock().unwrap().push(call);
        Ok(newest)
    };
    let install = move |version: Version| {
        installed.lock().unwrap().push(format!("install {version}"));
        installs
    };
    (
        Updates::with_work(Arc::new(check), Arc::new(install)),
        calls,
    )
}

fn wait(updates: &mut Updates) -> UpdateStatus {
    let start = Instant::now();
    while !updates.poll() {
        assert!(start.elapsed() < Duration::from_secs(5), "the job ends");
        std::thread::sleep(Duration::from_millis(2));
    }
    updates.status()
}

fn options(folder: &OptionsFolder, updates: Updates) -> (TrueSightGuiApp, egui::Context) {
    let mut app = folder.app();
    app.session.set_share_gsi(false);
    app.options_open = true;
    app.updates = updates;
    (app, egui::Context::default())
}

fn press(app: &mut TrueSightGuiApp, ctx: &egui::Context, text: &str) {
    let button = find(app, ctx, text).unwrap_or_else(|| panic!("{text} is on screen"));
    click(app, ctx, button.center());
}

/// Lets the job of the app finish.
fn settle(app: &mut TrueSightGuiApp, ctx: &egui::Context) {
    let start = Instant::now();
    while app.updates.is_busy() {
        assert!(start.elapsed() < Duration::from_secs(5), "the job ends");
        frame(app, ctx, Vec::new());
    }
}

#[test]
fn one_button_checks_installs_and_restarts() {
    let folder = OptionsFolder::new("update_steps");
    let (updates, calls) = fake(NEWER, Ok(()));
    let (mut app, ctx) = options(&folder, updates);
    assert!(
        calls.lock().unwrap().is_empty(),
        "nothing happens on its own"
    );
    press(&mut app, &ctx, "Test (RC)");
    press(&mut app, &ctx, "Check for updates");
    settle(&mut app, &ctx);
    press(&mut app, &ctx, "Update to 99.0.0-rc.3");
    settle(&mut app, &ctx);
    assert_eq!(
        *calls.lock().unwrap(),
        ["check test", "install 99.0.0-rc.3"]
    );
    assert!(app.status_banner.contains(NEWER));
    assert!(find(&mut app, &ctx, "Restart now").is_some());
}

#[test]
fn the_channel_and_the_switch_are_remembered() {
    let folder = OptionsFolder::new("update_options");
    let (mut app, ctx) = options(&folder, fake(NEWER, Ok(())).0);
    let config = folder.config();
    assert_eq!((config.update_channel, config.auto_update), (None, false));
    for (name, channel) in [
        ("Test (RC)", UpdateChannel::Test),
        ("Official", UpdateChannel::Official),
    ] {
        press(&mut app, &ctx, "Check for updates");
        settle(&mut app, &ctx);
        // The other channel has to be asked again.
        let other = if channel == UpdateChannel::Test {
            UpdateChannel::Official
        } else {
            UpdateChannel::Test
        };
        app.session.set_update_channel(other);
        press(&mut app, &ctx, name);
        assert_eq!(folder.config().update_channel, Some(channel));
        assert_eq!(app.updates.status(), UpdateStatus::Idle);
    }
    press(&mut app, &ctx, "Update automatically");
    assert!(folder.config().auto_update);
    assert!(folder.app().session.auto_update);
}

#[test]
fn every_problem_is_explained_and_can_be_tried_again() {
    let folder = OptionsFolder::new("update_errors");
    for (error, text) in [
        (UpdateError::Network, "GitHub could not be reached"),
        (UpdateError::Checksum, "was not installed"),
        (UpdateError::Folder, "by hand"),
        (UpdateError::Broken, "Yours was kept"),
        (UpdateError::Unsupported, "no downloads"),
    ] {
        let (mut app, ctx) = options(&folder, fake(NEWER, Err(error)).0);
        app.updates.install(Version::parse(NEWER).unwrap());
        settle(&mut app, &ctx);
        assert_eq!(app.updates.status(), UpdateStatus::Failed(error));
        assert!(find(&mut app, &ctx, text).is_some(), "{text}");
        assert!(find(&mut app, &ctx, "Check for updates").is_some());
    }
}

#[test]
fn the_section_is_shown_in_every_language() {
    let folder = OptionsFolder::new("update_languages");
    let texts = ["ACTUALIZACIONES", "UPDATES", "ОБНОВЛЕНИЯ", "ATUALIZAÇÕES"];
    for (language, text) in UiLanguage::ALL.into_iter().zip(texts) {
        let (mut app, ctx) = options(&folder, Updates::default());
        app.session.ui_language = language;
        assert!(find(&mut app, &ctx, text).is_some(), "{text}");
    }
}

#[test]
fn only_newer_versions_are_offered() {
    let current = Version::current().unwrap().to_string();
    for version in [current.as_str(), "0.0.1", ""] {
        let (mut updates, _) = fake(version, Ok(()));
        updates.check(UpdateChannel::Test);
        assert_eq!(wait(&mut updates), UpdateStatus::UpToDate, "{version:?}");
    }
}

#[test]
fn automatic_updates_check_every_six_hours_and_install_once() {
    let hour = Duration::from_secs(3600);
    let (mut updates, calls) = fake("0.0.1", Ok(()));
    let start = Instant::now();
    for (hours, checks) in [(0, 1), (5, 1), (6, 2), (7, 2), (12, 3)] {
        updates.advance(UpdateChannel::Official, start + hour * hours);
        if updates.is_busy() {
            wait(&mut updates);
        }
        assert_eq!(calls.lock().unwrap().len(), checks, "after {hours} hours");
    }

    let (mut updates, calls) = fake(NEWER, Ok(()));
    let test = UpdateChannel::Test;
    updates.advance(test, start);
    wait(&mut updates);
    updates.advance(test, start);
    let version = Version::parse(NEWER).unwrap();
    assert_eq!(wait(&mut updates), UpdateStatus::Installed(version));
    updates.advance(test, start + hour * 24);
    assert!(!updates.is_busy(), "the next step is a restart");
    assert_eq!(calls.lock().unwrap().len(), 2);
}

#[test]
fn a_failed_automatic_update_waits_for_the_next_check() {
    let (mut updates, calls) = fake(NEWER, Err(UpdateError::Broken));
    let start = Instant::now();
    updates.advance(UpdateChannel::Test, start);
    wait(&mut updates);
    updates.advance(UpdateChannel::Test, start);
    wait(&mut updates);
    updates.advance(UpdateChannel::Test, start + Duration::from_secs(60));
    assert!(!updates.is_busy());
    assert_eq!(calls.lock().unwrap().len(), 2);
    // Later checks find the same version, which is not downloaded again on its own.
    let later = start + Duration::from_secs(7 * 3600);
    updates.advance(UpdateChannel::Test, later);
    let version = Version::parse(NEWER).unwrap();
    assert_eq!(wait(&mut updates), UpdateStatus::Available(version));
    updates.advance(UpdateChannel::Test, later);
    assert!(!updates.is_busy());
    updates.install(version);
    wait(&mut updates);
    let calls = calls.lock().unwrap();
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.starts_with("install"))
            .count(),
        2
    );
}

#[test]
fn nothing_automatic_happens_unless_dota_is_known_to_be_closed() {
    let folder = OptionsFolder::new("update_dota");
    let (updates, calls) = fake(NEWER, Ok(()));
    let (mut app, ctx) = options(&folder, updates);
    app.session.set_auto_update(true);
    // Without the watcher nobody knows whether a match is running.
    frame(&mut app, &ctx, Vec::new());
    assert!(!app.updates.is_busy());
    assert!(calls.lock().unwrap().is_empty());
}
