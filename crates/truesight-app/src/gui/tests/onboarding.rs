//! Quick guide, account link and STRATZ token.

use super::support::{
    collect_painted_texts, render_at_viewport, render_at_viewport_with_output, run_test_ui,
};
use crate::gui::*;
use eframe::egui::pos2;

#[test]
fn gui_account_link_apply_triggers_background_sync_and_updates_comfort() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use truesight_adapters::sync::{AccountLinkConfig, LocalCacheManager};
    use truesight_core::domain::HeroId;

    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_gui_account_sync_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let now = LocalCacheManager::now_unix();
    let fresh_meta = r#"[{"id": 1, "1_pick": 1000, "1_win": 610, "2_pick": 1000, "2_win": 610, "3_pick": 1000, "3_win": 610, "4_pick": 1000, "4_win": 610, "5_pick": 1000, "5_win": 610, "6_pick": 1000, "6_win": 610, "7_pick": 1000, "7_win": 610}]"#;

    let mut mgr = LocalCacheManager::with_dir(tmp_dir.clone(), 111_222_333);
    mgr.write_cached_files(Some(fresh_meta), None, now).unwrap();
    mgr.set_account_id(None, false);

    let mut session = AppSession::new().unwrap();
    session.cache_mgr = mgr;
    session.reload_repository();

    let sync_calls = Arc::new(AtomicUsize::new(0));
    let sync_calls_bg = Arc::clone(&sync_calls);
    let bg_tmp_dir = tmp_dir.clone();
    session.set_background_sync_runner(move |bg_mgr, force| {
        assert!(!force, "GUI APPLY auto-sync must pass force=false");
        sync_calls_bg.fetch_add(1, Ordering::SeqCst);
        let acct = bg_mgr.player_account_id.expect("linked player account");
        let heroes_json =
            format!(r#"[{{"hero_id": 1, "last_played": {now}, "games": 30, "win": 24}}]"#);
        let matches_json = format!(
            r#"[{{"hero_id": 1, "player_slot": 0, "radiant_win": true, "start_time": {now}}}]"#
        );
        bg_mgr
            .write_cached_files(None, Some(&heroes_json), LocalCacheManager::now_unix())
            .map_err(|e| e.0)?;
        let matches_path = bg_tmp_dir
            .join("players")
            .join(acct.to_string())
            .join("player_matches.json");
        std::fs::write(matches_path, matches_json).map_err(|e| e.to_string())?;
        Ok(format!("Synced GUI account #{acct}"))
    });

    let mut app = TrueSightGuiApp::new(session, None, None);
    app.account_input = "76561198061460213".into();
    assert_eq!(
        app.apply_account_input(),
        Some(AccountLinkConfig::Explicit(101_194_485))
    );
    assert_eq!(app.session.cache_mgr.player_account_id, Some(101_194_485));
    assert!(
        app.session.sync_in_flight,
        "GUI APPLY must trigger non-blocking player sync when cache is stale"
    );
    app.account_input = "101194485".into();
    assert_eq!(
        app.apply_account_input(),
        Some(AccountLinkConfig::Explicit(101_194_485))
    );
    assert!(app.session.sync_in_flight);
    assert!(app.status_banner.contains("syncing player cache"));

    let ctx = egui::Context::default();
    for _ in 0..100 {
        let _ = render_at_viewport(&mut app, &ctx, vec2(1280.0, 800.0));
        if !app.session.sync_in_flight {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!app.session.sync_in_flight);
    assert_eq!(sync_calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        app.session.matrix.hero(HeroId(1)).unwrap().personal_matches,
        30
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn onboarding_guide_navigates_steps_and_handles_clipboard_stratz_token() {
    let mut app = TrueSightGuiApp::new(AppSession::new().unwrap(), None, None);
    app.onboarding_open = true;
    app.onboarding_step = 0;
    let ctx = egui::Context::default();
    let r = render_at_viewport(&mut app, &ctx, vec2(1180.0, 700.0));
    assert!(
        r.onboarding_window.is_some(),
        "onboarding guide window must render when onboarding_open is true"
    );

    // Simulate active 90s clipboard watcher detecting a valid STRATZ JWT
    let now = 1_700_000_000_u64;
    app.stratz_clipboard_watch_until = Some(now + 90);
    let exp = now + 365 * 86_400;
    let payload = format!(
        r#"{{"iss":"https://api.stratz.com","SteamId":"76561198087521469","iat":{now},"exp":{exp}}}"#
    );
    let hdr_b64 = "eyJhbGciOiJSUzI1NiIsInR5cCI6IkpXVCJ9";
    let pay_b64 = encode_b64url_for_test(payload.as_bytes());
    let jwt = format!("{hdr_b64}.{pay_b64}.c2ln");

    assert!(app.process_stratz_clipboard_text(&jwt, now));
    assert!(app.stratz_clipboard_watch_until.is_none());
    assert_eq!(app.session.cache_mgr.player_account_id, Some(127_255_741));
    assert!(
        app.status_banner
            .contains("STRATZ token connected (365d remaining)"),
        "unexpected status_banner: {}",
        app.status_banner
    );
}

#[test]
fn pending_stratz_steam_link_preserves_explicit_account_in_gui_until_confirmed() {
    let mut session = AppSession::new().unwrap();
    session.set_account_id(Some(111_222_333), true);
    let mut app = TrueSightGuiApp::new(session, None, None);
    app.onboarding_open = true;
    app.onboarding_step = crate::gui::i18n::STRATZ_GUIDE_STEP;

    let now = truesight_adapters::sync::LocalCacheManager::now_unix();
    let exp = now + 365 * 86_400;
    let payload = format!(
        r#"{{"iss":"https://api.stratz.com","SteamId":"76561198087521469","iat":{now},"exp":{exp}}}"#
    );
    let hdr_b64 = "eyJhbGciOiJSUzI1NiIsInR5cCI6IkpXVCJ9";
    let pay_b64 = encode_b64url_for_test(payload.as_bytes());
    let jwt = format!("{hdr_b64}.{pay_b64}.c2ln");

    assert!(app.apply_stratz_token_ui(&jwt, now));
    assert_eq!(app.session.cache_mgr.player_account_id, Some(111_222_333));
    assert_eq!(app.session.pending_stratz_steam32_link, Some(127_255_741));

    let ctx = egui::Context::default();
    let r = render_at_viewport(&mut app, &ctx, vec2(1180.0, 700.0));
    assert!(r.onboarding_window.is_some());
}

#[test]
fn connect_stratz_ignores_initial_clipboard_baseline_until_new_token_copied() {
    let mut app = TrueSightGuiApp::new(AppSession::new().unwrap(), None, None);
    let now = truesight_adapters::sync::LocalCacheManager::now_unix();
    let exp = now + 365 * 86_400;
    let hdr_b64 = "eyJhbGciOiJSUzI1NiIsInR5cCI6IkpXVCJ9";

    let payload_a = format!(
        r#"{{"iss":"https://api.stratz.com","SteamId":"76561198087521469","iat":{now},"exp":{exp}}}"#
    );
    let token_a = format!(
        "{hdr_b64}.{}.c2ln",
        encode_b64url_for_test(payload_a.as_bytes())
    );

    let payload_b = format!(
        r#"{{"iss":"https://api.stratz.com","SteamId":"76561198087521470","iat":{now},"exp":{exp}}}"#
    );
    let token_b = format!(
        "{hdr_b64}.{}.c2ln",
        encode_b64url_for_test(payload_b.as_bytes())
    );

    // Pre-existing valid token_a on the clipboard before clicking CONNECT STRATZ.
    app.test_clipboard_override = Some(token_a.clone());
    app.start_stratz_clipboard_watch(now);
    app.poll_stratz_clipboard_watcher();

    assert!(
        app.is_watching_stratz_clipboard(now),
        "watcher must stay active when clipboard still holds the initial baseline token"
    );
    assert_eq!(
        app.session.stratz_api_token, None,
        "initial baseline token_a must NOT be applied"
    );

    // User later copies a new valid token_b onto the clipboard.
    app.test_clipboard_override = Some(token_b.clone());
    app.poll_stratz_clipboard_watcher();

    assert!(
        !app.is_watching_stratz_clipboard(now),
        "watcher must stop after applying new token_b"
    );
    assert_eq!(
        app.session.stratz_api_token.as_deref(),
        Some(token_b.as_str()),
        "new token_b must be applied once clipboard changes from baseline"
    );
}

#[test]
fn paste_stratz_token_reads_current_clipboard_not_stale_snapshot() {
    let mut app = TrueSightGuiApp::new(AppSession::new().unwrap(), None, None);
    let now = truesight_adapters::sync::LocalCacheManager::now_unix();
    let exp = now + 365 * 86_400;
    let hdr_b64 = "eyJhbGciOiJSUzI1NiIsInR5cCI6IkpXVCJ9";

    let payload_c = format!(
        r#"{{"iss":"https://api.stratz.com","SteamId":"76561198087521471","iat":{now},"exp":{exp}}}"#
    );
    let token_c = format!(
        "{hdr_b64}.{}.c2ln",
        encode_b64url_for_test(payload_c.as_bytes())
    );

    // Even with no watcher active, clicking PASTE TOKEN reads the current clipboard value.
    app.test_clipboard_override = Some(token_c.clone());
    app.try_paste_stratz_token();

    assert_eq!(
        app.session.stratz_api_token.as_deref(),
        Some(token_c.as_str()),
        "PASTE TOKEN must apply the current clipboard token_c"
    );
    assert!(!app.stratz_paste_open);

    // Simulate a subsequent clipboard change to token_d and click PASTE TOKEN again.
    let payload_d = format!(
        r#"{{"iss":"https://api.stratz.com","SteamId":"76561198087521472","iat":{now},"exp":{exp}}}"#
    );
    let token_d = format!(
        "{hdr_b64}.{}.c2ln",
        encode_b64url_for_test(payload_d.as_bytes())
    );
    app.test_clipboard_override = Some(token_d.clone());
    app.try_paste_stratz_token();

    assert_eq!(
        app.session.stratz_api_token.as_deref(),
        Some(token_d.as_str()),
        "PASTE TOKEN must read fresh clipboard value token_d instead of any stale snapshot"
    );
}

#[test]
fn clipboard_watcher_retries_delivery_when_single_slot_queue_is_full() {
    use std::sync::mpsc;

    let (tx, rx) = mpsc::sync_channel::<String>(1);
    let mut last_seen: Option<String> = Some("baseline_text".into());

    // First sample fills the 1-slot channel.
    assert!(
        crate::gui::onboarding::try_deliver_clipboard_sample(
            &tx,
            &mut last_seen,
            "unrelated_copied_url".into()
        ),
        "first sample should enter the empty 1-slot queue"
    );
    assert_eq!(last_seen.as_deref(), Some("unrelated_copied_url"));

    // Second sample (the new STRATZ token) arrives while the 1-slot queue is still full.
    let now = truesight_adapters::sync::LocalCacheManager::now_unix();
    let exp = now + 365 * 86_400;
    let hdr_b64 = "eyJhbGciOiJSUzI1NiIsInR5cCI6IkpXVCJ9";
    let payload = format!(
        r#"{{"iss":"https://api.stratz.com","SteamId":"76561198087521479","iat":{now},"exp":{exp}}}"#
    );
    let token = format!(
        "{hdr_b64}.{}.c2ln",
        encode_b64url_for_test(payload.as_bytes())
    );

    assert!(
        !crate::gui::onboarding::try_deliver_clipboard_sample(&tx, &mut last_seen, token.clone()),
        "send must report full queue without advancing last_seen"
    );
    assert_eq!(
        last_seen.as_deref(),
        Some("unrelated_copied_url"),
        "last_seen must NOT advance when try_send fails on a full queue"
    );

    // Consumer drains the first sample; next watcher poll retries the same clipboard token and succeeds.
    assert_eq!(rx.try_recv().ok().as_deref(), Some("unrelated_copied_url"));
    assert!(
        crate::gui::onboarding::try_deliver_clipboard_sample(&tx, &mut last_seen, token.clone()),
        "watcher must retry and deliver the token once the queue slot frees up"
    );
    assert_eq!(last_seen.as_deref(), Some(token.as_str()));
    assert_eq!(rx.try_recv().ok().as_deref(), Some(token.as_str()));
}

fn encode_b64url_for_test(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    let mut i = 0;
    while i < input.len() {
        let b0 = input[i];
        let b1 = if i + 1 < input.len() { input[i + 1] } else { 0 };
        let b2 = if i + 2 < input.len() { input[i + 2] } else { 0 };
        let triple = (u32::from(b0) << 16) | (u32::from(b1) << 8) | u32::from(b2);
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if i + 1 < input.len() {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        }
        if i + 2 < input.len() {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        }
        i += 3;
    }
    out
}

#[test]
fn language_selector_switches_es_en_ru_from_quick_guide_and_options() {
    use crate::session::UiLanguage;

    let mut app = TrueSightGuiApp::new(AppSession::new().unwrap(), None, None);
    app.onboarding_open = true;
    let ctx = egui::Context::default();
    let viewport = vec2(1280.0, 800.0);

    let click_at = |pos: egui::Pos2, app: &mut TrueSightGuiApp| {
        for pressed in [true, false] {
            let _ = run_test_ui(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), viewport)),
                    events: vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::default(),
                        },
                    ],
                    ..Default::default()
                },
                |ui| {
                    app.render_frame(ui);
                },
            );
        }
    };

    // 1. Toggle from Quick Guide (`ES`, `EN`, `RU`) + verify clean non-ASCII nav buttons
    let (r0, en_out) = render_at_viewport_with_output(&mut app, &ctx, viewport);
    let mut en_texts = Vec::new();
    for c in &en_out.shapes {
        collect_painted_texts(&c.shape, &mut en_texts);
    }
    assert!(en_texts.iter().any(|t| t == "NEXT"));
    assert!(en_texts.iter().any(|t| t == "BUILD"));
    assert!(
        !en_texts
            .iter()
            .any(|t| t.contains("[ BUILD") || t.contains("NEXT >") || t == "RESET"),
        "main buttons must not render ASCII brackets/arrows or raw RESET text: {en_texts:?}"
    );
    let guide_btns = r0
        .onboarding_lang_buttons
        .expect("Quick Guide must expose [ES] [EN] [RU] buttons");
    for b in guide_btns {
        assert!(b.width() > 0.0 && b.height() > 0.0);
    }

    click_at(guide_btns[0].center(), &mut app);
    assert_eq!(app.session.ui_language, UiLanguage::Es);
    let (_, es_out) = render_at_viewport_with_output(&mut app, &ctx, viewport);
    let mut es_texts = Vec::new();
    for c in &es_out.shapes {
        collect_painted_texts(&c.shape, &mut es_texts);
    }
    assert!(
        es_texts
            .iter()
            .any(|t| t.contains("GUÍA RÁPIDA") || t == "SIGUIENTE"),
        "Quick Guide in ES must paint Spanish labels; got {es_texts:?}"
    );

    let r_es = render_at_viewport(&mut app, &ctx, viewport);
    let guide_btns = r_es.onboarding_lang_buttons.unwrap();
    click_at(guide_btns[2].center(), &mut app);
    assert_eq!(app.session.ui_language, UiLanguage::Ru);
    let (_, ru_out) = render_at_viewport_with_output(&mut app, &ctx, viewport);
    let mut ru_texts = Vec::new();
    for c in &ru_out.shapes {
        collect_painted_texts(&c.shape, &mut ru_texts);
    }
    assert!(
        ru_texts
            .iter()
            .any(|t| t.contains("БЫСТРЫЙ СТАРТ") || t == "ДАЛЕЕ"),
        "Quick Guide in RU must paint Russian labels; got {ru_texts:?}"
    );

    let r_ru = render_at_viewport(&mut app, &ctx, viewport);
    let guide_btns = r_ru.onboarding_lang_buttons.unwrap();
    click_at(guide_btns[3].center(), &mut app);
    assert_eq!(app.session.ui_language, UiLanguage::PtBr);
    let (_, pt_out) = render_at_viewport_with_output(&mut app, &ctx, viewport);
    let mut pt_texts = Vec::new();
    for c in &pt_out.shapes {
        collect_painted_texts(&c.shape, &mut pt_texts);
    }
    assert!(
        pt_texts
            .iter()
            .any(|t| t.contains("GUIA RÁPIDO") || t == "PRÓXIMO"),
        "Quick Guide in PT must paint Portuguese labels; got {pt_texts:?}"
    );

    let r_pt = render_at_viewport(&mut app, &ctx, viewport);
    let guide_btns = r_pt.onboarding_lang_buttons.unwrap();
    click_at(guide_btns[1].center(), &mut app);
    assert_eq!(app.session.ui_language, UiLanguage::En);

    // 2. Toggle from Options (`ES`, `EN`, `RU`)
    app.onboarding_open = false;
    app.options_open = true;
    let r_opt = render_at_viewport(&mut app, &ctx, viewport);
    let opt_btns = r_opt
        .options_lang_buttons
        .expect("OPTIONS must expose [ES] [EN] [RU] buttons");
    click_at(opt_btns[0].center(), &mut app);
    assert_eq!(app.session.ui_language, UiLanguage::Es);

    let r_opt = render_at_viewport(&mut app, &ctx, viewport);
    let opt_btns = r_opt.options_lang_buttons.unwrap();
    click_at(opt_btns[2].center(), &mut app);
    assert_eq!(app.session.ui_language, UiLanguage::Ru);

    let r_opt = render_at_viewport(&mut app, &ctx, viewport);
    let opt_btns = r_opt.options_lang_buttons.unwrap();
    click_at(opt_btns[1].center(), &mut app);
    assert_eq!(app.session.ui_language, UiLanguage::En);

    // 3. OPTIONS modal displays installed version and fits inside 640x440 in all 3 languages.
    app.account_editor_open = true;
    let min_vp = vec2(640.0, 440.0);
    let expected_ver = format!("v{}", env!("CARGO_PKG_VERSION"));
    for lang in UiLanguage::ALL {
        app.session.set_ui_language(lang);
        let (r, min_out) = render_at_viewport_with_output(&mut app, &ctx, min_vp);
        let opts_win = r.options_window.expect("OPTIONS window open");
        let demo_btn = r.options_demo_button.expect("DEMO 5V5 button visible");
        let mut min_texts = Vec::new();
        for c in &min_out.shapes {
            collect_painted_texts(&c.shape, &mut min_texts);
        }
        assert!(
            min_texts.iter().any(|t| t == &expected_ver),
            "OPTIONS must display installed version {expected_ver} in {lang:?}: {min_texts:?}"
        );
        assert!(
            opts_win.contains_rect(demo_btn)
                && opts_win.max.x <= min_vp.x
                && opts_win.max.y <= min_vp.y
                && demo_btn.max.y <= min_vp.y,
            "lang={lang:?} OPTIONS {opts_win:?} or DEMO {demo_btn:?} overflowed {min_vp:?}"
        );
    }
}

#[test]
fn quick_guide_covers_gsi_setup_reading_numbers_and_fair_play_in_every_language() {
    use crate::gui::i18n::{GUIDE_STEP_COUNT, STRATZ_GUIDE_STEP};
    use crate::session::UiLanguage;

    assert_eq!(GUIDE_STEP_COUNT, 7);
    for lang in UiLanguage::ALL {
        let steps = crate::gui::i18n::strings(lang).guide_steps;
        for (idx, (title, body)) in steps.iter().enumerate() {
            assert!(
                title.starts_with(&format!("{}/{GUIDE_STEP_COUNT}", idx + 1)),
                "{lang:?} step {idx} title must be numbered: {title}"
            );
            assert!(!body.is_empty(), "{lang:?} step {idx} body is empty");
        }
        assert!(
            steps[0].1.contains("-gamestateintegration"),
            "{lang:?} first step must explain GSI setup"
        );
        assert!(
            steps[STRATZ_GUIDE_STEP].0.contains("STRATZ"),
            "{lang:?} STRATZ connect panel must render on the STRATZ step"
        );
        assert!(
            steps[GUIDE_STEP_COUNT - 1].1.contains("Ctrl+Shift+T")
                || steps[GUIDE_STEP_COUNT - 1].1.contains("Borderless"),
            "{lang:?} last step must cover troubleshooting"
        );
    }
}
