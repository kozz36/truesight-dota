//! Steam ID normalization and local Steam account resolution.

use super::STEAM64_OFFSET;
use crate::platform::{PlatformEnv, detect_steam_vdf_in_candidates, steam_vdf_candidates_for};

/// Converts either a Steam64 (`7656119...`) or Steam32 (`u32`) identifier into a valid Steam32 ID.
pub fn normalize_steam32_id(raw: u64) -> Option<u64> {
    if raw > STEAM64_OFFSET {
        let s32 = raw - STEAM64_OFFSET;
        if (1..=u64::from(u32::MAX)).contains(&s32) {
            return Some(s32);
        }
        return None;
    }
    if (1..=u64::from(u32::MAX)).contains(&raw) {
        Some(raw)
    } else {
        None
    }
}

/// Parses Valve's `loginusers.vdf` text and returns the `"MostRecent" "1"` account's Steam32 ID
/// (falling back to the first valid Steam64 user entry if none is marked `MostRecent`).
pub fn parse_loginusers_vdf(vdf_content: &str) -> Option<u64> {
    #[derive(Debug)]
    enum Tok {
        Open,
        Close,
        Str(String),
    }

    let mut tokens = Vec::new();
    let bytes = vdf_content.as_bytes();
    let mut i = 0_usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'{' {
            tokens.push(Tok::Open);
            i += 1;
            continue;
        }
        if b == b'}' {
            tokens.push(Tok::Close);
            i += 1;
            continue;
        }
        if b == b'"' {
            i += 1;
            let mut s = String::new();
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    s.push(bytes[i + 1] as char);
                    i += 2;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    s.push(bytes[i] as char);
                    i += 1;
                }
            }
            tokens.push(Tok::Str(s));
            continue;
        }
        // Unquoted bareword token
        let start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'{'
            && bytes[i] != b'}'
            && bytes[i] != b'"'
        {
            i += 1;
        }
        if let Ok(word) = std::str::from_utf8(&bytes[start..i]) {
            tokens.push(Tok::Str(word.to_string()));
        }
    }

    let mut depth = 0_usize;
    let mut current_user: Option<u64> = None;
    let mut first_valid: Option<u64> = None;
    let mut pending_key: Option<String> = None;
    let mut idx = 0_usize;

    while idx < tokens.len() {
        match &tokens[idx] {
            Tok::Open => {
                depth += 1;
                pending_key = None;
            }
            Tok::Close => {
                if depth == 2 {
                    current_user = None;
                }
                depth = depth.saturating_sub(1);
                pending_key = None;
            }
            Tok::Str(val) => {
                if depth == 1 && matches!(tokens.get(idx + 1), Some(Tok::Open)) {
                    if let Ok(raw) = val.trim().parse::<u64>()
                        && raw > STEAM64_OFFSET
                        && let Some(s32) = normalize_steam32_id(raw)
                    {
                        current_user = Some(s32);
                        if first_valid.is_none() {
                            first_valid = Some(s32);
                        }
                    }
                    pending_key = None;
                } else if depth == 2 && current_user.is_some() {
                    if matches!(tokens.get(idx + 1), Some(Tok::Open)) {
                        pending_key = None;
                    } else if let Some(key) = pending_key.take() {
                        if key.eq_ignore_ascii_case("MostRecent") && val.trim() == "1" {
                            return current_user;
                        }
                    } else {
                        pending_key = Some(val.clone());
                    }
                } else {
                    pending_key = None;
                }
            }
        }
        idx += 1;
    }

    first_valid
}

/// 3-tier Steam32 Account ID resolution chain:
/// 1. Explicit override (GUI/CLI/config)
/// 2. Live Dota 2 GSI `player.steamid`
/// 3. Local Steam `loginusers.vdf` (`"MostRecent" "1"`)
pub fn resolve_steam32_account_id(
    explicit_override: Option<u64>,
    gsi_steam32: Option<u64>,
    vdf_content: Option<&str>,
) -> Option<u64> {
    explicit_override
        .and_then(normalize_steam32_id)
        .or_else(|| gsi_steam32.and_then(normalize_steam32_id))
        .or_else(|| vdf_content.and_then(parse_loginusers_vdf))
}

pub fn detect_local_steam_vdf() -> Option<u64> {
    let env = PlatformEnv::from_process();
    let candidates = steam_vdf_candidates_for(std::env::consts::OS, &env, None);
    if let Some(steam32) = detect_steam_vdf_in_candidates(&candidates) {
        return Some(steam32);
    }
    #[cfg(target_os = "windows")]
    if let Some(reg_path) = crate::platform::query_windows_steam_path() {
        return detect_steam_vdf_in_candidates(&[reg_path.join("config").join("loginusers.vdf")]);
    }
    None
}
