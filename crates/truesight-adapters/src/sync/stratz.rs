//! STRATZ GraphQL synergy requests, response parsing and token inspection.

use super::json::{extract_f32_field, extract_u64_field};
use crate::platform::run_curl;
use truesight_core::domain::HeroId;
use truesight_core::ports::PortError;

pub(crate) const STRATZ_USER_AGENT_HEADER: &str = "User-Agent: STRATZ_API";

pub(crate) fn stratz_matchup_graphql_payload(hero_ids: &[u16]) -> String {
    let ids = hero_ids
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(",");
    format!(
        r#"{{"query":"{{ heroStats {{ matchUp(heroIds: [{ids}], take: 200) {{ heroId with {{ heroId1 heroId2 matchCount synergy winCount }} }} }} }}"}}"#
    )
}

/// Returns `true` when `json` contains an `"errors"` field whose array value has at least one
/// non-whitespace character before `]`.
pub(crate) fn has_nonempty_graphql_errors(json: &str) -> bool {
    for (idx, _) in json.match_indices("\"errors\"") {
        let after_key = json[idx + "\"errors\"".len()..].trim_start();
        let Some(after_colon) = after_key.strip_prefix(':') else {
            continue;
        };
        let after_ws = after_colon.trim_start();
        if let Some(after_bracket) = after_ws.strip_prefix('[') {
            let trimmed = after_bracket.trim_start();
            if !trimmed.is_empty() && !trimmed.starts_with(']') {
                return true;
            }
        }
    }
    false
}

/// Parses STRATZ empirical `with` synergy JSON rows (`heroId1`, `heroId2`, `synergy` / `wins`+`matchCount`).
pub fn parse_stratz_with_synergy_json(json: &str) -> Vec<(HeroId, HeroId, f32, u32)> {
    if has_nonempty_graphql_errors(json) {
        return Vec::new();
    }
    let mut rows = Vec::new();
    for obj_chunk in json.split('{').skip(1) {
        let Some(end) = obj_chunk.find('}') else {
            continue;
        };
        let block = &obj_chunk[..end];
        let h1 = extract_u64_field(block, "\"heroId1\"")
            .or_else(|| extract_u64_field(block, "\"hero_id_1\""));
        let h2 = extract_u64_field(block, "\"heroId2\"")
            .or_else(|| extract_u64_field(block, "\"hero_id_2\""));
        let (Some(a), Some(b)) = (h1, h2) else {
            continue;
        };
        if a == 0 || b == 0 || a == b {
            continue;
        }
        let matches = extract_u64_field(block, "\"matchCount\"")
            .or_else(|| extract_u64_field(block, "\"matches\""))
            .unwrap_or(400) as u32;
        let syn = if let Some(s) = extract_f32_field(block, "\"synergy\"") {
            // STRATZ always reports `"synergy"` in percentage points (-100..+100).
            (s / 100.0).clamp(-0.15, 0.15)
        } else if let Some(s) = extract_f32_field(block, "\"with_synergy\"") {
            // Explicit probability-ratio field used by synthetic ratio fixtures.
            s.clamp(-0.15, 0.15)
        } else if let Some(wins) = extract_u64_field(block, "\"wins\"")
            .or_else(|| extract_u64_field(block, "\"winCount\""))
        {
            if matches > 0 {
                let shrunk = (wins as f32 + 50.0 * 0.50) / (matches as f32 + 50.0);
                (shrunk - 0.50).clamp(-0.15, 0.15)
            } else {
                continue;
            }
        } else {
            continue;
        };
        rows.push((HeroId(a as u16), HeroId(b as u16), syn, matches));
    }
    rows
}

/// Fetches STRATZ `matchUp` synergy batches using `fetch_batch`, failing the entire refresh if
/// any chunk fails or returns zero parseable synergy rows so partial responses never overwrite cache.
pub(crate) fn fetch_stratz_with_synergy_batches_with<F>(
    mut fetch_batch: F,
) -> Result<String, PortError>
where
    F: FnMut(&[u16]) -> Result<String, PortError>,
{
    let hero_ids: Vec<u16> = crate::snapshot_data::OPENDOTA_HERO_SNAPSHOT
        .iter()
        .map(|row| row.id)
        .collect();
    let mut responses = Vec::new();
    for (batch_idx, chunk) in hero_ids.chunks(32).enumerate() {
        let body = fetch_batch(chunk)?;
        if has_nonempty_graphql_errors(&body) {
            return Err(PortError(format!(
                "STRATZ GraphQL batch {batch_idx} returned GraphQL errors"
            )));
        }
        if parse_stratz_with_synergy_json(&body).is_empty() {
            return Err(PortError(
                "STRATZ GraphQL batch returned no parseable synergy rows".to_string(),
            ));
        }
        responses.push(body);
    }
    if responses.is_empty() {
        return Err(PortError(
            "STRATZ GraphQL fetch returned no data".to_string(),
        ));
    }
    Ok(format!("[{}]", responses.join(",")))
}

pub(super) fn fetch_stratz_with_synergy_graphql(token: &str) -> Result<String, PortError> {
    let auth_header = format!("Authorization: Bearer {token}");
    fetch_stratz_with_synergy_batches_with(|chunk| {
        let payload = stratz_matchup_graphql_payload(chunk);
        run_curl(
            "https://api.stratz.com/graphql",
            &[
                "-H",
                "Content-Type: application/json",
                "-H",
                STRATZ_USER_AGENT_HEADER,
                "-H",
                &auth_header,
                "-d",
                &payload,
            ],
            "STRATZ GraphQL fetch",
        )
    })
}

pub(super) fn extract_jwt_exp_unverified(token: &str) -> Option<u64> {
    let payload_b64 = token.trim().split('.').nth(1)?;
    let clean = payload_b64.trim_end_matches('=');
    if clean.len() % 4 == 1 {
        return None;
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
            _ => return None,
        };
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    let payload = std::str::from_utf8(&out).ok()?;
    extract_u64_field(payload, "\"exp\"")
}
