//! Loading of every generator input: the raw OpenDota captures committed under `data/` plus the
//! small curated priors committed under `xtask/data/`.

use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const HERO_STATS_PATH: &str = "data/opendota_hero_stats.json";
pub const MATCHUPS_PATH: &str = "data/opendota_all_matchups.json";
pub const ITEMS_PATH: &str = "xtask/data/opendota_items.json";
pub const META_PATH: &str = "xtask/data/snapshot_meta.json";
pub const ROLES_PATH: &str = "xtask/data/curated_hero_roles.json";
pub const PRIORS_PATH: &str = "xtask/data/pair_priors.json";
/// Present while a `snapshots fetch` publication is unfinished; see `fetch::publish_with`.
pub const MARKER_PATH: &str = "data/.snapshot-publish-incomplete";

pub fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// Provenance recorded in the headers of every generated file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meta {
    pub patch: String,
    pub patch_released: String,
    pub fetched: String,
}

/// One `{hero_id, games_played, wins}` row of `/api/heroes/{id}/matchups`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Matchup {
    pub opponent: u16,
    pub games: u32,
    pub wins: u32,
}

/// Curated pair priors that OpenDota cannot provide (see `docs/platforms-and-assets.md`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PairPriors {
    /// `(a, b, bp)` with `a < b`: hand-set counter of `a` against `b` that replaces the model.
    pub counter_overrides: Vec<(u16, u16, i16)>,
    /// `(a, b, bp)` with `a < b`: symmetric synergy carried over from the previous snapshot.
    pub synergy: Vec<(u16, u16, i16)>,
}

/// One entry of the trimmed `/api/constants/items` capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawItem {
    pub id: u16,
    pub key: String,
    pub name: String,
    pub cost: u32,
    pub components: Option<Vec<String>>,
}

/// Everything `generate` needs, already parsed.
#[derive(Debug, Clone)]
pub struct Inputs {
    pub meta: Meta,
    pub hero_stats: Vec<Value>,
    pub matchups: BTreeMap<u16, Vec<Matchup>>,
    pub roles: BTreeMap<u16, Vec<String>>,
    pub priors: PairPriors,
    pub items: Vec<RawItem>,
}

pub(crate) fn read_json(root: &Path, rel: &str) -> Result<Value, String> {
    let path = root.join(rel);
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn str_field(v: &Value, key: &str) -> Result<String, String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("missing string field `{key}`"))
}

fn u64_of(v: &Value, what: &str) -> Result<u64, String> {
    v.as_u64()
        .ok_or_else(|| format!("{what}: expected an unsigned integer"))
}

fn id_of(v: &Value, what: &str) -> Result<u16, String> {
    u16::try_from(u64_of(v, what)?).map_err(|_| format!("{what}: id out of range"))
}

fn triple(v: &Value, what: &str) -> Result<(u16, u16, i16), String> {
    let arr = v
        .as_array()
        .filter(|a| a.len() == 3)
        .ok_or_else(|| format!("{what}: expected [a, b, bp]"))?;
    let bp = arr[2]
        .as_i64()
        .and_then(|n| i16::try_from(n).ok())
        .ok_or_else(|| format!("{what}: bp out of range"))?;
    Ok((id_of(&arr[0], what)?, id_of(&arr[1], what)?, bp))
}

pub fn parse_meta(v: &Value) -> Result<Meta, String> {
    let meta = Meta {
        patch: str_field(v, "patch")?,
        patch_released: str_field(v, "patch_released")?,
        fetched: str_field(v, "fetched")?,
    };
    // These values are written verbatim into generated source headers, so keep them to a strict shape.
    let patch_ok = !meta.patch.is_empty()
        && meta
            .patch
            .chars()
            .all(|c| c.is_ascii_digit() || c.is_ascii_lowercase() || c == '.');
    if !patch_ok {
        return Err(format!("meta.patch: unexpected value {:?}", meta.patch));
    }
    for (key, date) in [
        ("patch_released", &meta.patch_released),
        ("fetched", &meta.fetched),
    ] {
        if !is_iso_date(date) {
            return Err(format!("meta.{key}: expected YYYY-MM-DD, got {date:?}"));
        }
    }
    Ok(meta)
}

fn is_iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            _ => c.is_ascii_digit(),
        })
}

pub fn parse_matchups(v: &Value) -> Result<BTreeMap<u16, Vec<Matchup>>, String> {
    let map = v
        .as_object()
        .ok_or("matchups: expected an object keyed by hero id")?;
    let mut out = BTreeMap::new();
    for (key, rows) in map {
        let hero: u16 = key
            .parse()
            .map_err(|_| format!("matchups: bad hero id `{key}`"))?;
        let rows = rows
            .as_array()
            .ok_or_else(|| format!("matchups[{key}]: expected an array"))?;
        let mut parsed = Vec::with_capacity(rows.len());
        for row in rows {
            let games = u64_of(&row["games_played"], "games_played")?;
            let wins = u64_of(&row["wins"], "wins")?;
            parsed.push(Matchup {
                opponent: id_of(&row["hero_id"], "hero_id")?,
                games: u32::try_from(games).map_err(|_| "games_played overflow".to_string())?,
                wins: u32::try_from(wins).map_err(|_| "wins overflow".to_string())?,
            });
        }
        out.insert(hero, parsed);
    }
    Ok(out)
}

pub fn parse_roles(v: &Value) -> Result<BTreeMap<u16, Vec<String>>, String> {
    let map = v
        .as_object()
        .ok_or("roles: expected an object keyed by hero id")?;
    let mut out = BTreeMap::new();
    for (key, roles) in map {
        let hero: u16 = key
            .parse()
            .map_err(|_| format!("roles: bad hero id `{key}`"))?;
        let list = roles
            .as_array()
            .ok_or_else(|| format!("roles[{key}]: expected an array"))?
            .iter()
            .map(|r| {
                r.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("roles[{key}]: expected strings"))
                    .and_then(|role| {
                        if crate::heroes::ROLE_ORDER.contains(&role.as_str()) {
                            Ok(role)
                        } else {
                            Err(format!("roles[{key}]: unknown role {role:?}"))
                        }
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        out.insert(hero, list);
    }
    Ok(out)
}

pub fn parse_priors(v: &Value) -> Result<PairPriors, String> {
    let list = |key: &str| -> Result<Vec<(u16, u16, i16)>, String> {
        v.get(key)
            .and_then(Value::as_array)
            .ok_or_else(|| format!("priors: missing array `{key}`"))?
            .iter()
            .map(|t| triple(t, key))
            .collect()
    };
    Ok(PairPriors {
        counter_overrides: list("counter_overrides_bp")?,
        synergy: list("synergy_bp")?,
    })
}

pub fn parse_items(v: &Value) -> Result<Vec<RawItem>, String> {
    let rows = v.as_array().ok_or("items: expected an array")?;
    rows.iter()
        .map(|row| {
            let components = match row.get("components") {
                None | Some(Value::Null) => None,
                Some(list) => Some(
                    list.as_array()
                        .ok_or("items: components must be an array")?
                        .iter()
                        .map(|c| {
                            c.as_str()
                                .map(str::to_owned)
                                .ok_or("items: component must be a string".to_string())
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                ),
            };
            let key = str_field(row, "key")?;
            Ok(RawItem {
                id: id_of(&row["id"], "item id")?,
                // Like the runtime parser, an unnamed item falls back to its slug.
                name: row
                    .get("dname")
                    .and_then(Value::as_str)
                    .map_or_else(|| key.clone(), str::to_owned),
                key,
                cost: row
                    .get("cost")
                    .and_then(Value::as_u64)
                    .map_or(0, |c| u32::try_from(c).unwrap_or(0)),
                components,
            })
        })
        .collect()
}

/// Fails while an interrupted or failed-rollback publication has left the input set unverified.
pub fn ensure_publication_complete(root: &Path) -> Result<(), String> {
    if root.join(MARKER_PATH).exists() {
        return Err(format!(
            "{MARKER_PATH} exists: an earlier `snapshots fetch` did not finish publishing, so the inputs \
             may be a mix of old and new captures; run `cargo xtask snapshots recover` to restore the previous inputs"
        ));
    }
    Ok(())
}

pub fn load(root: &Path) -> Result<Inputs, String> {
    ensure_publication_complete(root)?;
    let hero_stats = match read_json(root, HERO_STATS_PATH)? {
        Value::Array(rows) => rows,
        _ => return Err(format!("{HERO_STATS_PATH}: expected an array")),
    };
    Ok(Inputs {
        meta: parse_meta(&read_json(root, META_PATH)?)?,
        hero_stats,
        matchups: parse_matchups(&read_json(root, MATCHUPS_PATH)?)?,
        roles: parse_roles(&read_json(root, ROLES_PATH)?)?,
        priors: parse_priors(&read_json(root, PRIORS_PATH)?)?,
        items: parse_items(&read_json(root, ITEMS_PATH)?)?,
    })
}
