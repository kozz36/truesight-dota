//! STRATZ API token handling: JWT claim parsing, expiry checks and Steam account linking.

use super::AppSession;
use truesight_adapters::sync::{AccountLinkConfig, normalize_steam32_id, save_account_config_to};

/// Decoded claims from a STRATZ GraphQL API JWT bearer token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StratzTokenInfo {
    pub steam_id64: Option<u64>,
    pub steam32_id: Option<u64>,
    pub exp: u64,
    pub iat: Option<u64>,
    pub days_remaining: u32,
}

pub(super) fn resolve_stratz_exp(token: Option<&str>, explicit_exp: Option<u64>) -> Option<u64> {
    explicit_exp.or_else(|| token.and_then(|t| parse_stratz_jwt_claims(t, 0).ok().map(|i| i.exp)))
}

pub(super) fn is_stratz_exp_expired(exp: Option<u64>, now_unix_secs: u64) -> bool {
    exp.is_some_and(|e| e <= now_unix_secs)
}

fn decode_base64url(input: &str) -> Result<Vec<u8>, String> {
    let clean = input.trim_end_matches('=');
    if clean.len() % 4 == 1 {
        return Err("invalid base64url segment length".into());
    }
    let mut out = Vec::with_capacity((clean.len() * 3) / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for byte in clean.bytes() {
        let val: u32 = match byte {
            b'A'..=b'Z' => u32::from(byte - b'A'),
            b'a'..=b'z' => u32::from(byte - b'a') + 26,
            b'0'..=b'9' => u32::from(byte - b'0') + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return Err("invalid base64url character".into()),
        };
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

fn find_json_field<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let pos = json.find(&needle)?;
    let rest = &json[pos + needle.len()..];
    let colon = rest.find(':')?;
    Some(rest[colon + 1..].trim_start())
}

fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let rest = find_json_field(json, key)?;
    let inner = rest.strip_prefix('"')?;
    let end = inner.find('"')?;
    Some(inner[..end].to_string())
}

fn extract_json_u64(json: &str, key: &str) -> Option<u64> {
    let rest = find_json_field(json, key)?;
    if let Some(inner) = rest.strip_prefix('"') {
        let end = inner.find('"')?;
        return inner[..end].trim().parse::<u64>().ok();
    }
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<u64>().ok()
    }
}

/// Decodes and validates a 3-segment STRATZ JWT payload in pure Rust without external crates.
pub fn parse_stratz_jwt_claims(token: &str, now_unix_secs: u64) -> Result<StratzTokenInfo, String> {
    let trimmed = token.trim();
    let mut parts = trimmed.split('.');
    let hdr = parts.next().unwrap_or("");
    let payload_b64 = parts.next().unwrap_or("");
    let sig = parts.next().unwrap_or("");
    if hdr.is_empty() || payload_b64.is_empty() || sig.is_empty() || parts.next().is_some() {
        return Err("STRATZ token must be a 3-segment JWT".into());
    }

    let payload_bytes = decode_base64url(payload_b64)?;
    let payload = std::str::from_utf8(&payload_bytes)
        .map_err(|_| "STRATZ JWT payload is not valid UTF-8".to_string())?;

    let iss = extract_json_string(payload, "iss")
        .ok_or_else(|| "STRATZ JWT missing 'iss' claim".to_string())?;
    if !iss.contains("stratz.com") {
        return Err("STRATZ JWT 'iss' claim must contain 'stratz.com'".into());
    }

    let exp = extract_json_u64(payload, "exp")
        .ok_or_else(|| "STRATZ JWT missing numeric 'exp' claim".to_string())?;
    if exp <= now_unix_secs {
        return Err("STRATZ token is expired".into());
    }
    let iat = extract_json_u64(payload, "iat");
    let steam_id64 = extract_json_u64(payload, "SteamId");
    let steam32_id = steam_id64.and_then(normalize_steam32_id);
    let days_remaining = ((exp - now_unix_secs) / 86_400) as u32;

    Ok(StratzTokenInfo {
        steam_id64,
        steam32_id,
        exp,
        iat,
        days_remaining,
    })
}

impl AppSession {
    /// Returns whole days remaining before the persisted STRATZ token expires at `now_unix_secs`,
    /// or `None` when no token is set or the token is already expired.
    pub fn stratz_token_days_remaining_at(&self, now_unix_secs: u64) -> Option<u32> {
        self.stratz_api_token.as_ref()?;
        let exp = resolve_stratz_exp(self.stratz_api_token.as_deref(), self.stratz_token_exp)?;
        if exp > now_unix_secs {
            Some(((exp - now_unix_secs) / 86_400) as u32)
        } else {
            None
        }
    }

    /// Returns `true` when a STRATZ token is present and its expiry timestamp has passed.
    pub fn is_stratz_token_expired_at(&self, now_unix_secs: u64) -> bool {
        if self.stratz_api_token.is_none() {
            return false;
        }
        let exp = resolve_stratz_exp(self.stratz_api_token.as_deref(), self.stratz_token_exp);
        is_stratz_exp_expired(exp, now_unix_secs)
    }

    /// Validates a STRATZ JWT, persists it privately, wires it into `LocalCacheManager`,
    /// and links `SteamId` when no different explicit Steam account is already configured.
    pub fn apply_stratz_token(
        &mut self,
        token: &str,
        now_unix_secs: u64,
    ) -> Result<StratzTokenInfo, String> {
        let info = parse_stratz_jwt_claims(token, now_unix_secs)?;
        let cleaned = token.trim().to_string();
        self.stratz_api_token = Some(cleaned.clone());
        self.cache_mgr.stratz_api_token = Some(cleaned);
        self.stratz_token_exp = Some(info.exp);
        self.cache_mgr.stratz_token_exp = Some(info.exp);
        let _ = self.persist_ui_config();
        if let Some(steam32) = info.steam32_id {
            let has_different_explicit = self.cache_mgr.explicit_override
                && self
                    .cache_mgr
                    .player_account_id
                    .is_some_and(|existing| existing != steam32);
            if has_different_explicit {
                self.pending_stratz_steam32_link = Some(steam32);
            } else {
                self.pending_stratz_steam32_link = None;
                self.set_account_id(Some(steam32), true);
                if let Some(path) = self.config_path.as_deref() {
                    let _ = save_account_config_to(path, AccountLinkConfig::Explicit(steam32));
                }
            }
        } else {
            self.pending_stratz_steam32_link = None;
        }
        Ok(info)
    }

    /// Confirms replacing the current Steam account with the pending STRATZ JWT `SteamId`.
    pub fn confirm_pending_stratz_steam_link(&mut self) -> Option<u64> {
        let steam32 = self.pending_stratz_steam32_link.take()?;
        self.set_account_id(Some(steam32), true);
        if let Some(path) = self.config_path.as_deref() {
            let _ = save_account_config_to(path, AccountLinkConfig::Explicit(steam32));
        }
        Some(steam32)
    }

    /// Dismisses the pending STRATZ JWT `SteamId` prompt and keeps the current explicit account.
    pub fn dismiss_pending_stratz_steam_link(&mut self) {
        self.pending_stratz_steam32_link = None;
    }
}
