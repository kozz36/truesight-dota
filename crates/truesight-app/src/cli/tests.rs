//! Command parsing and the interactive loop.

use crate::session::tests::support::wait_for_sync_idle;
use crate::{
    AppSession, CliInputEvent, execute_command, parse_account_id_arg, render_dashboard_string,
    run_cli_loop, spawn_input_reader,
};

#[test]
fn interactive_commands_update_5v5_table_and_recommendations() {
    use truesight_adapters::sync::LocalCacheManager;

    let tmp_dir = std::env::temp_dir().join(format!(
        "truesight_interactive_cmds_test_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let mut session = AppSession::new().unwrap();
    session.cache_mgr = LocalCacheManager::with_dir(tmp_dir.clone(), 0);
    session.cache_mgr.set_account_id(None, false);
    session.reload_repository();
    session.set_background_sync_runner(|_, _| Ok("Mock sync ok".into()));

    assert!(execute_command(&mut session, "ally 3 magnus").unwrap());
    assert!(execute_command(&mut session, "enemy 1 medusa").unwrap());
    assert!(execute_command(&mut session, "enemy 2 storm").unwrap());
    assert!(execute_command(&mut session, "role 1").unwrap());

    let rendered = render_dashboard_string(&session, false);
    assert!(rendered.contains("TRUESIGHT-DOTA · 5v5 LIVE DRAFT ORACLE"));
    assert!(rendered.contains("A3: Magnus"));
    assert!(rendered.contains("Medusa"));
    assert!(rendered.contains("Storm Spi"));
    assert!(rendered.contains("1. Anti-Mage"));

    assert!(execute_command(&mut session, "faction dire").unwrap());
    assert_eq!(
        session.draft.ally_faction,
        truesight_core::domain::Faction::Dire
    );
    session.apply_event(truesight_core::ports::DraftEvent::FactionDetected {
        faction: truesight_core::domain::Faction::Radiant,
    });
    assert_eq!(
        session.draft.ally_faction,
        truesight_core::domain::Faction::Radiant
    );

    assert!(execute_command(&mut session, "account none").unwrap());
    assert_eq!(session.cache_mgr.player_account_id, None);
    assert!(session.db_status.contains("Player: unlinked"));

    assert!(execute_command(&mut session, "account 76561198061460213").unwrap());
    assert_eq!(session.cache_mgr.player_account_id, Some(101_194_485));
    wait_for_sync_idle(&mut session);
    assert!(session.db_status.contains("Player #101194485"));

    // Explicit account override must not be overwritten by GSI SteamID
    session.apply_event(truesight_core::ports::DraftEvent::PlayerSteamIdDetected {
        steam32: 222_333_444,
    });
    assert_eq!(session.cache_mgr.player_account_id, Some(101_194_485));

    // In Auto mode, GSI SteamID updates active player account
    assert!(execute_command(&mut session, "account auto").unwrap());
    session.apply_event(truesight_core::ports::DraftEvent::PlayerSteamIdDetected {
        steam32: 222_333_444,
    });
    assert_eq!(session.cache_mgr.player_account_id, Some(222_333_444));
    wait_for_sync_idle(&mut session);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn bracket_command_and_slot_search_filter_work_across_all_eight_medals() {
    let mut session = AppSession::new().unwrap();
    assert!(execute_command(&mut session, "ally 1 faceless void").unwrap());
    assert!(execute_command(&mut session, "ally 2 invoker").unwrap());
    assert!(execute_command(&mut session, "ally 3 magnus").unwrap());
    assert!(execute_command(&mut session, "ally 4 spirit breaker").unwrap());
    assert!(execute_command(&mut session, "ally 5 crystal maiden").unwrap());
    assert!(execute_command(&mut session, "enemy 1 medusa").unwrap());
    assert!(execute_command(&mut session, "enemy 2 storm spirit").unwrap());
    assert!(execute_command(&mut session, "enemy 3 axe").unwrap());
    assert!(execute_command(&mut session, "enemy 4 shadow demon").unwrap());
    assert!(execute_command(&mut session, "enemy 5 abaddon").unwrap());

    assert!(execute_command(&mut session, "bracket herald").unwrap());
    let (eval_herald, _) = session.evaluate();

    assert!(execute_command(&mut session, "bracket immortal").unwrap());
    let (eval_immortal, _) = session.evaluate();

    assert!(
        (eval_herald.total_counter_edge - eval_immortal.total_counter_edge).abs() > 0.001,
        "Switching bracket via command must update Counter Edge"
    );
    assert!(
        (eval_herald.total_synergy_edge - eval_immortal.total_synergy_edge).abs() > 0.0002,
        "Switching bracket via command must update Synergy Edge"
    );

    let matches = session.filter_heroes_for_slot(truesight_core::domain::Side::Allies, 1, "inv");
    assert!(!matches.is_empty());
    assert_eq!(matches[0].1, "Invoker");
}

#[test]
fn cli_argument_and_command_parsers_validate_swap_ban_clear_and_invalid_inputs() {
    let args_missing = vec!["truesight-dota".into(), "--account-id".into()];
    assert!(parse_account_id_arg(&args_missing).is_err());

    let args_unlinked = vec!["truesight-dota".into(), "--account-id=none".into()];
    assert_eq!(parse_account_id_arg(&args_unlinked), Ok(Some(None)));

    let args_auto = vec![
        "truesight-dota".into(),
        "--account-id".into(),
        "auto".into(),
    ];
    assert_eq!(parse_account_id_arg(&args_auto), Ok(None));

    let args_steam64 = vec![
        "truesight-dota".into(),
        "--account-id".into(),
        "76561198087521469".into(),
    ];
    assert_eq!(
        parse_account_id_arg(&args_steam64),
        Ok(Some(Some(127_255_741)))
    );

    let args_invalid = vec!["truesight-dota".into(), "--account-id=not_a_number".into()];
    assert!(parse_account_id_arg(&args_invalid).is_err());

    let mut session = AppSession::new().unwrap();
    let void_id = session.find_hero("faceless void").unwrap();
    let puck_id = session.find_hero("puck").unwrap();
    let am_id = session.find_hero("anti-mage").unwrap();

    assert!(execute_command(&mut session, "ally 1 faceless void").unwrap());
    assert!(execute_command(&mut session, "ally 2 puck").unwrap());
    assert!(execute_command(&mut session, "swap ally 1 2").unwrap());
    assert_eq!(session.draft.allies[0].unwrap().hero_id, puck_id);
    assert_eq!(session.draft.allies[1].unwrap().hero_id, void_id);

    assert!(execute_command(&mut session, "ban anti-mage").unwrap());
    assert!(session.draft.bans.contains(&Some(am_id)));
    assert!(execute_command(&mut session, "ban anti-mage").unwrap());
    assert!(!session.draft.bans.contains(&Some(am_id)));

    assert!(execute_command(&mut session, "ally 1 none").unwrap());
    assert!(session.draft.allies[0].is_none());

    assert!(execute_command(&mut session, "faction dire").unwrap());
    assert_eq!(
        session.draft.ally_faction,
        truesight_core::domain::Faction::Dire
    );

    assert!(execute_command(&mut session, "swap ally 1 9").is_err());
    assert!(execute_command(&mut session, "role 99").is_err());
    assert!(execute_command(&mut session, "unknown_cmd").is_err());
    assert!(!execute_command(&mut session, "quit").unwrap());
}

#[derive(Clone, Default)]
struct SharedBuffer(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl SharedBuffer {
    fn as_string(&self) -> String {
        let bytes = self.0.lock().unwrap().clone();
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

impl std::io::Write for SharedBuffer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn cli_loop_polls_live_gsi_while_awaiting_input_and_preserves_partial_command() {
    let mut cursor_session = AppSession::new().unwrap();
    let cursor_rx = spawn_input_reader(std::io::Cursor::new(b"role 2\nquit\n".to_vec()));
    let mut cursor_out = SharedBuffer::default();
    run_cli_loop(
        &mut cursor_session,
        None,
        None,
        &cursor_rx,
        &mut cursor_out,
        false,
        std::time::Duration::from_millis(10),
    )
    .unwrap();
    assert_eq!(
        cursor_session.draft.target_role,
        truesight_core::domain::Role::Mid
    );

    let mut session = AppSession::new().unwrap();
    let medusa_id = session.find_hero("medusa").unwrap().0;
    let antimage_id = session.find_hero("antimage").unwrap();
    let mut listener = truesight_adapters::gsi::BoundedGsiListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr();
    let (tx, rx) = std::sync::mpsc::sync_channel::<CliInputEvent>(16);
    let mut out = SharedBuffer::default();
    let out_reader = out.clone();

    std::thread::scope(|scope| {
        let handle = scope.spawn(move || {
            run_cli_loop(
                &mut session,
                Some(&mut listener),
                None,
                &rx,
                &mut out,
                false,
                std::time::Duration::from_millis(15),
            )
            .unwrap();
            session
        });

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while !out_reader.as_string().contains("TRUESIGHT-DOTA") {
            assert!(
                std::time::Instant::now() < deadline,
                "Timed out waiting for initial CLI render"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        tx.send(CliInputEvent::Chunk("ally 1 ".into())).unwrap();

        let body =
            format!(r#"{{"truesight_pick":{{"side":"enemy","slot":0,"hero_id":{medusa_id}}}}}"#);
        let req = format!(
            "POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let mut stream = std::net::TcpStream::connect(addr).unwrap();
        std::io::Write::write_all(&mut stream, req.as_bytes()).unwrap();
        std::io::Write::flush(&mut stream).unwrap();

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            let snapshot = out_reader.as_string();
            let last_frame = snapshot.rsplit("\x1b[2J\x1b[H").next().unwrap_or("");
            if last_frame.contains("Medusa") && last_frame.ends_with(": ally 1 ") {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "Timed out waiting for live GSI frame preserving partial prompt; latest frame:\n{last_frame}"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        tx.send(CliInputEvent::Chunk("antimage\nquit\n".into()))
            .unwrap();
        let final_session = handle.join().unwrap();
        assert_eq!(
            final_session
                .draft
                .allies
                .iter()
                .flatten()
                .map(|p| p.hero_id)
                .collect::<Vec<_>>(),
            vec![antimage_id]
        );
        assert_eq!(
            final_session
                .draft
                .enemies
                .iter()
                .flatten()
                .map(|p| p.hero_id)
                .collect::<Vec<_>>(),
            vec![truesight_core::domain::HeroId(medusa_id)]
        );
    });
}
