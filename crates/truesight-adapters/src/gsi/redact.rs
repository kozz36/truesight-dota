//! Removes what identifies a person or a match from a GSI payload before it may leave the computer.
//!
//! Known identifiers are dropped by key, whatever they are nested in. As a second barrier, only
//! machine-like texts (`npc_dota_hero_lina`) pass: names, chat and paths do not look like that.

use crate::json::JsonVal;
use std::collections::VecDeque;
use std::hash::{BuildHasher, RandomState};

/// Longest text that is kept.
const MAX_TEXT: usize = 96;
/// What a text that could have been written by a person becomes.
const HIDDEN: &str = "hidden";
/// SteamID64 of `account_id = 0`.
const STEAM64_BASE: u64 = 76_561_197_960_265_728;

/// 128 random bits as text, from the operating system's randomness.
pub(super) fn random_code() -> String {
    let part = || RandomState::new().hash_one(0_u8);
    format!("{:016x}{:016x}", part(), part())
}

/// Matches whose code is remembered. A payload can name the previous match next to the current one.
const MATCHES: usize = 8;

/// Replaces match numbers with random codes; a match keeps its code.
#[derive(Default)]
pub(super) struct Redactor {
    matches: VecDeque<(String, String)>,
}

/// Texts and numbers of this payload that name the player.
#[derive(Default)]
struct Identity(Vec<String>);

impl Identity {
    /// Collects names and account numbers wherever the payload has them.
    fn collect(&mut self, value: &JsonVal, in_player: bool) {
        match value {
            JsonVal::Obj(entries) => {
                for (key, value) in entries {
                    let key = key.to_ascii_lowercase();
                    if let JsonVal::Str(text) | JsonVal::Num(text) = value
                        && (is_account(&key) || is_person_name(&key, in_player))
                    {
                        self.add(text);
                    }
                    self.collect(value, in_player || names_people(&key));
                }
            }
            JsonVal::Arr(values) => values.iter().for_each(|v| self.collect(v, in_player)),
            JsonVal::Str(_) | JsonVal::Num(_) | JsonVal::Word(_) => {}
        }
    }

    fn add(&mut self, text: &str) {
        let text = text.trim().to_lowercase();
        // Bots and unknown accounts are 0, which is also an ordinary number.
        if text == "0" {
            return;
        }
        // Both spellings of the same account.
        if let Ok(id) = text.parse::<u64>() {
            let other = id
                .checked_sub(STEAM64_BASE)
                .or(id.checked_add(STEAM64_BASE));
            self.0.extend(other.map(|id| id.to_string()));
        }
        if !text.is_empty() && !self.0.contains(&text) {
            self.0.push(text);
        }
    }

    fn matches(&self, text: &str) -> bool {
        let text = text.trim().to_lowercase();
        // Account numbers also count inside a longer text; a name there could be a hero's.
        let has_account = |id: &String| id.len() >= 5 && is_number(id) && text.contains(id);
        self.0.contains(&text)
            || self.0.iter().any(has_account)
            || has_steam64(&text)
            || text.starts_with("steam_")
    }
}

fn is_number(text: &str) -> bool {
    text.bytes().all(|b| b.is_ascii_digit())
}

/// Whether `text` contains a SteamID64 of an individual account.
fn has_steam64(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_digit())
        .any(|digits| digits.len() == 17 && digits.starts_with("7656119"))
}

fn is_account(key: &str) -> bool {
    ["steamid", "steam_id", "accountid", "account_id"]
        .iter()
        .any(|id| key.contains(id))
}

/// Sections whose `name` is that of a player or a team, not of something in the game.
fn names_people(section: &str) -> bool {
    matches!(section, "player" | "draft")
}

fn is_person_name(key: &str, in_player: bool) -> bool {
    (in_player && key == "name")
        || ["player_name", "playername", "pro_name", "persona", "clan"]
            .iter()
            .any(|name| key.contains(name))
}

/// Secrets, chat, and the wall clock, which would help to look the match up.
fn is_private(key: &str) -> bool {
    matches!(key, "auth" | "token" | "message" | "text" | "timestamp")
}

fn is_machine_text(text: &str) -> bool {
    text.len() <= MAX_TEXT
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

impl Redactor {
    /// The payload as compact JSON without anything that identifies the player.
    pub(super) fn redact(&mut self, root: &JsonVal) -> String {
        let mut identity = Identity::default();
        identity.collect(root, false);
        let mut out = String::with_capacity(2048);
        self.write(root, &identity, false, &mut out);
        out
    }

    fn match_code(&mut self, id: &str) -> &str {
        let known = self.matches.iter().position(|(known, _)| known == id);
        let at = known.unwrap_or_else(|| {
            if self.matches.len() == MATCHES {
                self.matches.pop_front();
            }
            self.matches.push_back((id.to_owned(), random_code()));
            self.matches.len() - 1
        });
        &self.matches[at].1
    }

    fn write(&mut self, value: &JsonVal, identity: &Identity, in_player: bool, out: &mut String) {
        match value {
            JsonVal::Obj(entries) => {
                out.push('{');
                let start = out.len();
                for (key, value) in entries {
                    let lower = key.to_ascii_lowercase();
                    if !is_machine_text(key)
                        || is_account(&lower)
                        || is_person_name(&lower, in_player)
                        || is_private(&lower)
                        || identity.matches(key)
                    {
                        continue;
                    }
                    if out.len() > start {
                        out.push(',');
                    }
                    out.push_str(&format!("\"{key}\":"));
                    match value {
                        JsonVal::Str(id) | JsonVal::Num(id)
                            if matches!(lower.as_str(), "matchid" | "match_id") =>
                        {
                            let code = self.match_code(id);
                            out.push_str(&format!("\"{code}\""));
                        }
                        // The folder of a custom game can include the user's own folders.
                        JsonVal::Str(path) if lower == "customgamename" => {
                            let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
                            write_text(name, identity, out);
                        }
                        _ => self.write(value, identity, in_player || names_people(&lower), out),
                    }
                }
                out.push('}');
            }
            JsonVal::Arr(values) => {
                out.push('[');
                for (at, value) in values.iter().enumerate() {
                    if at > 0 {
                        out.push(',');
                    }
                    self.write(value, identity, in_player, out);
                }
                out.push(']');
            }
            JsonVal::Str(text) => write_text(text, identity, out),
            JsonVal::Num(number) if identity.matches(number) => out.push_str("null"),
            JsonVal::Num(number) => out.push_str(number),
            JsonVal::Word(word) => out.push_str(word),
        }
    }
}

fn write_text(text: &str, identity: &Identity, out: &mut String) {
    let safe = is_machine_text(text) && !identity.matches(text);
    out.push_str(&format!("\"{}\"", if safe { text } else { HIDDEN }));
}
