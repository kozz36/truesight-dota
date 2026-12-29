//! What leaves the computer when the user agreed to share GSI data, and when.

use crate::gsi::json::parse_json_root;
use crate::gsi::redact::Redactor;
use crate::gsi::share::{GsiShare, Pace};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use truesight_core::ports::PortError;

const PAYLOAD: &str = r#"{
  "provider":{"name":"Dota 2","appid":570,"timestamp":1766900000},
  "map":{"name":"start","matchid":"8612345678","clock_time":-12,"paused":false,"win_team":"none",
    "customgamename":"C:\\Users\\Jane Roe\\dota_addons\\midway"},
  "player":{"steamid":"76561198000000001","accountid":"39734273","name":"Jane Roe","gold":625,
    "team_name":"radiant","kill_list":{"victimid_1":2}},
  "hero":{"id":25,"name":"npc_dota_hero_lina","level":3.5,"facet":null},
  "items":{"slot0":{"name":"item_boots","can_cast":true},"empty":[]},
  "events":[{"event_type":"chat","message":"hi all","by":"jane roe","who":39734273},
    {"event_type":"tip","sender":"76561198000000001","note":"from Jane Roe"}],
  "auth":{"token":"secret-value"}
}"#;

fn redact(redactor: &mut Redactor, payload: &str) -> String {
    let out = redactor.redact(&parse_json_root(payload).expect("valid input"));
    assert!(parse_json_root(&out).is_some(), "still JSON: {out}");
    out
}

#[test]
fn nothing_that_identifies_the_player_is_left() {
    let out = redact(&mut Redactor::default(), PAYLOAD);
    let private = [
        "jane",
        "roe",
        "7656119",
        "39734273",
        "8612345678",
        "1766900000",
        "secret",
        "hi all",
        "users",
        "steamid",
        "accountid",
    ];
    for text in private {
        assert!(!out.to_lowercase().contains(text), "{text} in {out}");
    }
}

#[test]
fn everything_about_the_game_is_kept() {
    let out = redact(&mut Redactor::default(), PAYLOAD);
    for text in [
        r#""clock_time":-12,"paused":false,"win_team":"none","customgamename":"midway""#,
        r#""player":{"gold":625,"team_name":"radiant","kill_list":{"victimid_1":2}}"#,
        r#""hero":{"id":25,"name":"npc_dota_hero_lina","level":3.5,"facet":null}"#,
        r#""items":{"slot0":{"name":"item_boots","can_cast":true},"empty":[]}"#,
        r#"{"event_type":"chat","by":"hidden","who":null}"#,
    ] {
        assert!(out.contains(text), "{text} not in {out}");
    }
}

#[test]
fn names_of_every_player_are_removed_when_spectating() {
    let payload = r#"{"player":{"team2":{"player0":{"name":"abc","steamid":"76561198000000002","gold":1},
        "player1":{"name":"npc_x","accountid":7,"gold":0}}},"note":"abc","abc":1,"n":[7,"npc_x",0]}"#;
    assert_eq!(
        redact(&mut Redactor::default(), payload),
        r#"{"player":{"team2":{"player0":{"gold":1},"player1":{"gold":0}}},"note":"hidden","n":[null,"hidden",0]}"#
    );
}

#[test]
fn bots_without_an_account_do_not_hide_zeros() {
    let payload = r#"{"player":{"accountid":"0","steamid":0,"gold":0}}"#;
    let out = redact(&mut Redactor::default(), payload);
    assert_eq!(out, r#"{"player":{"gold":0}}"#);
}

#[test]
fn a_match_keeps_one_random_code() {
    let mut redactor = Redactor::default();
    let first = redact(&mut redactor, r#"{"map":{"matchid":"111111"}}"#);
    assert_eq!(
        first,
        redact(&mut redactor, r#"{"map":{"matchid":111111}}"#)
    );
    let second = redact(&mut redactor, r#"{"map":{"matchid":"222222"}}"#);
    assert_ne!(first, second);
    // Codes are not derived from the number: another run of the app gives another one.
    let other = redact(&mut Redactor::default(), r#"{"map":{"matchid":"111111"}}"#);
    assert_ne!(first, other);
    assert_eq!(first.len(), r#"{"map":{"matchid":""}}"#.len() + 32);
}

#[test]
fn a_payload_that_names_two_matches_keeps_both_codes() {
    let mut redactor = Redactor::default();
    let both = r#"{"map":{"matchid":"9"},"previously":{"map":{"matchid":"8"}}}"#;
    let first = redact(&mut redactor, both);
    assert_eq!(first, redact(&mut redactor, both));
    assert!(
        first.starts_with(redact(&mut redactor, r#"{"map":{"matchid":9}}"#).trim_end_matches('}'))
    );
}

#[test]
fn accounts_inside_longer_texts_and_team_names_are_removed() {
    let payload = r#"{"player":{"accountid":"39734273"},"draft":{"team2":{"name":"TeamX","pick0_id":25}},
        "a":"id_39734273","u_39734273":1,"b":"STEAM_0:1:19867136","c":"item_boots","d":397}"#;
    assert_eq!(
        redact(&mut Redactor::default(), payload),
        r#"{"player":{},"draft":{"team2":{"pick0_id":25}},"a":"hidden","b":"hidden","c":"item_boots","d":397}"#
    );
}

const FAST: Pace = Pace {
    sample: Duration::ZERO,
    novel: Duration::ZERO,
    batch: Duration::from_millis(80),
    retry: Duration::from_secs(60),
    max_bytes: 200 * 1024,
};

fn started(pace: Pace, works: bool) -> (GsiShare, Receiver<String>) {
    let (sent, received) = channel();
    let share = GsiShare::default();
    let upload = move |body: &str| {
        sent.send(body.to_owned()).unwrap();
        works.then_some(()).ok_or(PortError("refused".into()))
    };
    share.start(pace, Box::new(upload));
    (share, received)
}

fn offer(share: &GsiShare, gold: u32) {
    let payload = format!(r#"{{"player":{{"name":"Jane Roe","gold":{gold}}}}}"#);
    share.offer(&parse_json_root(&payload).unwrap());
}

const SOON: Duration = Duration::from_secs(5);
const QUIET: Duration = Duration::from_millis(300);

#[test]
fn payloads_travel_together_and_without_repetitions() {
    let (share, received) = started(FAST, true);
    [1, 1, 2].into_iter().for_each(|gold| offer(&share, gold));
    let body = received.recv_timeout(SOON).unwrap();
    assert!(body.starts_with(r#"{"v":1,"app":""#), "{body}");
    let messages = r#""messages":[{"player":{"gold":1}},{"player":{"gold":2}}]}"#;
    assert!(body.ends_with(messages), "{body}");
    assert!(parse_json_root(&body).is_some());
    assert!(
        received.recv_timeout(QUIET).is_err(),
        "nothing new, nothing sent"
    );
}

#[test]
fn payloads_are_thinned_out_between_samples() {
    let pace = Pace {
        sample: Duration::from_secs(60),
        ..FAST
    };
    let (share, received) = started(pace, true);
    (1..9).for_each(|gold| offer(&share, gold));
    let body = received.recv_timeout(SOON).unwrap();
    assert!(
        body.ends_with(r#""messages":[{"player":{"gold":1}}]}"#),
        "{body}"
    );
}

#[test]
fn a_batch_never_outgrows_what_the_service_accepts() {
    let pace = Pace {
        batch: Duration::from_secs(60),
        max_bytes: 50,
        ..FAST
    };
    let (share, received) = started(pace, true);
    (1..4).for_each(|gold| offer(&share, gold));
    let body = received
        .recv_timeout(SOON)
        .expect("sent before the time is up");
    assert_eq!(body.matches("gold").count(), 2, "{body}");
}

#[test]
fn turning_it_off_discards_what_was_waiting() {
    let (share, received) = started(FAST, true);
    offer(&share, 1);
    share.set_enabled(false);
    offer(&share, 2);
    assert!(received.recv_timeout(QUIET).is_err());
}

#[test]
fn nothing_is_sent_before_it_is_turned_on() {
    // The default has no thread and no queue: offering is a no-op.
    let share = GsiShare::default();
    offer(&share, 1);
    share.set_enabled(false);
    offer(&share, 2);
}

#[test]
fn a_failing_service_is_left_alone_for_a_while() {
    let (share, received) = started(FAST, false);
    offer(&share, 1);
    received.recv_timeout(SOON).unwrap();
    offer(&share, 2);
    assert!(received.recv_timeout(QUIET).is_err());
}
