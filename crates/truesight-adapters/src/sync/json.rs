//! Lightweight JSON field and balanced-block extractors shared by the parsers.

pub(super) fn extract_u64_array(block: &str, key: &str) -> Vec<u64> {
    let Some(pos) = block.find(key) else {
        return Vec::new();
    };
    let after = &block[pos + key.len()..];
    let Some(open) = after.find('[') else {
        return Vec::new();
    };
    let Some(close) = after[open..].find(']') else {
        return Vec::new();
    };
    let inside = &after[open + 1..open + close];
    inside
        .split(',')
        .filter_map(|s| s.trim().parse::<u64>().ok())
        .collect()
}

pub(super) fn extract_top_level_u64_field(json: &str, target_key: &str) -> Option<u64> {
    let bytes = json.as_bytes();
    let mut i = 0;
    let mut depth = 0_usize;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b'"' => {
                let start = i + 1;
                i += 1;
                let mut escaped = false;
                while i < bytes.len() {
                    let b = bytes[i];
                    if escaped {
                        escaped = false;
                    } else if b == b'\\' {
                        escaped = true;
                    } else if b == b'"' {
                        break;
                    }
                    i += 1;
                }
                let end = i;
                i += 1;
                if depth == 1 && json.get(start..end) == Some(target_key) {
                    let mut rest = json[i..].trim_start();
                    if let Some(after_colon) = rest.strip_prefix(':') {
                        rest = after_colon.trim_start();
                        let digits: String = rest
                            .chars()
                            .skip_while(|c| *c == '"')
                            .take_while(|c| c.is_ascii_digit())
                            .collect();
                        return digits.parse::<u64>().ok();
                    }
                }
            }
            _ => i += 1,
        }
    }
    None
}

pub(super) fn extract_bool_field(block: &str, key: &str) -> Option<bool> {
    let pos = block.find(key)?;
    let after_key = &block[pos + key.len()..];
    let colon = after_key.find(':')?;
    let after_colon = after_key[colon + 1..].trim_start();
    if after_colon.starts_with("true") {
        Some(true)
    } else if after_colon.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

pub(super) fn extract_u64_field(block: &str, key: &str) -> Option<u64> {
    let pos = block.find(key)?;
    let after_key = &block[pos + key.len()..];
    let colon = after_key.find(':')?;
    let after_colon = after_key[colon + 1..].trim_start();
    let digits: String = after_colon
        .chars()
        .skip_while(|c| *c == '"')
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<u64>().ok()
}

pub(super) fn extract_f32_field(block: &str, key: &str) -> Option<f32> {
    let pos = block.find(key)?;
    let after_key = &block[pos + key.len()..];
    let colon = after_key.find(':')?;
    let after_colon = after_key[colon + 1..].trim_start();
    let token: String = after_colon
        .chars()
        .skip_while(|c| *c == '"')
        .take_while(|c| c.is_ascii_digit() || *c == '-' || *c == '+' || *c == '.')
        .collect();
    token.parse::<f32>().ok()
}

pub(super) fn extract_str_field<'a>(block: &'a str, key: &str) -> Option<&'a str> {
    let idx = block.find(key)?;
    let rest = block[idx + key.len()..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut end = 0usize;
    let bytes = rest.as_bytes();
    while end < bytes.len() {
        if bytes[end] == b'\\' {
            end += 2;
            continue;
        }
        if bytes[end] == b'"' {
            return Some(&rest[..end]);
        }
        end += 1;
    }
    None
}

pub(super) fn extract_u64_or_quoted_field(block: &str, key: &str) -> Option<u64> {
    if let Some(v) = extract_u64_field(block, key) {
        return Some(v);
    }
    extract_str_field(block, key)?.trim().parse::<u64>().ok()
}

pub(super) fn extract_i64_field(block: &str, key: &str) -> Option<i64> {
    let idx = block.find(key)?;
    let rest = block[idx + key.len()..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != '-')
        .unwrap_or(rest.len());
    rest[..end].parse::<i64>().ok()
}

/// Extracts a JSON string array field (e.g. `"components": ["pers", "broadsword"]`),
/// ignoring `null` or empty strings `""` and stripping any `"item_"` prefix.
pub(super) fn extract_str_array_field(block: &str, key: &str) -> Vec<String> {
    let Some(idx) = block.find(key) else {
        return Vec::new();
    };
    let rest = block[idx + key.len()..].trim_start();
    let Some(rest) = rest.strip_prefix(':') else {
        return Vec::new();
    };
    let rest = rest.trim_start();
    if !rest.starts_with('[') {
        return Vec::new();
    }
    let Some((arr_slice, _)) = extract_balanced_brackets(rest, 0) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let bytes = arr_slice.as_bytes();
    let mut pos = 1usize;
    while pos < bytes.len() {
        if bytes[pos] == b'"' {
            pos += 1;
            let start = pos;
            while pos < bytes.len() {
                if bytes[pos] == b'\\' {
                    pos += 2;
                    continue;
                }
                if bytes[pos] == b'"' {
                    break;
                }
                pos += 1;
            }
            if pos <= bytes.len() {
                let raw = arr_slice[start..pos].trim();
                let slug = raw.strip_prefix("item_").unwrap_or(raw).trim();
                if !slug.is_empty() {
                    out.push(slug.to_string());
                }
            }
            pos += 1;
        } else {
            pos += 1;
        }
    }
    out
}

pub(super) fn extract_balanced_braces(src: &str, start: usize) -> Option<(&str, usize)> {
    let bytes = src.as_bytes();
    if bytes.get(start).copied() != Some(b'{') {
        return None;
    }
    let mut depth = 0usize;
    let mut in_str = false;
    let mut i = start;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'{' => depth += 1,
                b'}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some((&src[start..=i], i + 1));
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

fn extract_balanced_brackets(src: &str, start: usize) -> Option<(&str, usize)> {
    let bytes = src.as_bytes();
    if bytes.get(start).copied() != Some(b'[') {
        return None;
    }
    let mut depth = 0usize;
    let mut in_str = false;
    let mut i = start;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'[' => depth += 1,
                b']' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some((&src[start..=i], i + 1));
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

pub(super) fn extract_json_array_for_key<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let idx = json.find(key)?;
    let after_key = json[idx + key.len()..].trim_start();
    let after_colon = after_key.strip_prefix(':')?.trim_start();
    if !after_colon.starts_with('[') {
        return None;
    }
    extract_balanced_brackets(after_colon, 0).map(|(arr, _)| arr)
}
