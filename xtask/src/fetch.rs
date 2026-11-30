//! `snapshots fetch`: polite, sequential download of public OpenDota aggregates.
//!
//! Only aggregate hero/item statistics are requested; no player or account identifier is ever sent
//! (see `docs/compliance.md`).

use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const API: &str = "https://api.opendota.com/api";
const ATTEMPTS: u32 = 3;

/// Where the captures come from. Production uses [`Client`] (`curl`); tests inject a fake so a
/// mid-run failure can be simulated without the network.
pub trait Source {
    /// Fetches `path` below the API root; `raw_name` names the raw-response cache entry.
    fn get(&self, path: &str, raw_name: &str) -> Result<Value, String>;
}

struct Client<'a> {
    delay: Duration,
    raw_dir: Option<&'a Path>,
}

impl Source for Client<'_> {
    /// GET `path` with `curl`, pausing `delay` first and retrying with a growing back-off.
    /// A response already saved as `raw_name` in `--raw-dir` is reused, which makes a fetch resumable.
    fn get(&self, path: &str, raw_name: &str) -> Result<Value, String> {
        let url = format!("{API}/{path}");
        if let Some(cached) = self
            .raw_dir
            .map(|dir| dir.join(raw_name))
            .filter(|p| p.is_file())
        {
            let bytes = fs::read(&cached).map_err(|e| format!("{}: {e}", cached.display()))?;
            return serde_json::from_slice(&bytes)
                .map_err(|e| format!("{}: {e}", cached.display()));
        }
        let mut last_error = String::new();
        for attempt in 1..=ATTEMPTS {
            sleep(self.delay * attempt);
            let out = Command::new("curl")
                .args(["-fsSL", "--max-time", "90", &url])
                .output()
                .map_err(|e| format!("curl: {e}"))?;
            if out.status.success() {
                if let Some(dir) = self.raw_dir {
                    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                    fs::write(dir.join(raw_name), &out.stdout)
                        .map_err(|e| format!("{raw_name}: {e}"))?;
                }
                return serde_json::from_slice(&out.stdout).map_err(|e| format!("{url}: {e}"));
            }
            last_error = format!("{url}: curl exited with {:?}", out.status.code());
            eprintln!("warning: {last_error} (attempt {attempt}/{ATTEMPTS})");
        }
        Err(last_error)
    }
}

/// `YYYY-MM-DD` of the UTC calendar day containing `unix_secs`.
pub fn utc_date(unix_secs: u64) -> String {
    let z = (unix_secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Keeps the three fields the generator reads (`hero_id`, `games_played`, `wins`) of each row.
pub fn slim_matchups(rows: &Value) -> Value {
    let keep = |row: &Value| {
        let mut slim = Map::new();
        for key in ["hero_id", "games_played", "wins"] {
            slim.insert(key.into(), row.get(key).cloned().unwrap_or(Value::Null));
        }
        Value::Object(slim)
    };
    Value::Array(
        rows.as_array()
            .map(|list| list.iter().map(keep).collect())
            .unwrap_or_default(),
    )
}

/// Serializes the merged matchups with one compact hero per line (small, diff-friendly).
pub fn matchups_text(all: &Map<String, Value>) -> Result<String, String> {
    let lines = all
        .iter()
        .map(|(id, rows)| {
            serde_json::to_string(rows)
                .map(|json| format!("  \"{id}\": {json}"))
                .map_err(|e| e.to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(format!("{{\n{}\n}}\n", lines.join(",\n")))
}

/// Keeps only what the catalog generator reads, one compact object per line, sorted by item id.
pub fn trim_items(constants: &Value) -> Result<String, String> {
    let map = constants
        .as_object()
        .ok_or("items constants: expected an object")?;
    let mut rows: Vec<(u64, String)> = Vec::new();
    for (key, item) in map {
        let Some(id) = item.get("id").and_then(Value::as_u64).filter(|id| *id > 0) else {
            continue;
        };
        let mut slim = Map::new();
        slim.insert("id".into(), Value::from(id));
        slim.insert("key".into(), Value::from(key.clone()));
        slim.insert(
            "dname".into(),
            item.get("dname").cloned().unwrap_or(Value::Null),
        );
        slim.insert(
            "cost".into(),
            item.get("cost").cloned().unwrap_or(Value::Null),
        );
        slim.insert(
            "components".into(),
            item.get("components").cloned().unwrap_or(Value::Null),
        );
        rows.push((
            id,
            serde_json::to_string(&Value::Object(slim)).map_err(|e| e.to_string())?,
        ));
    }
    rows.sort_by_key(|(id, _)| *id);
    let lines: Vec<String> = rows
        .into_iter()
        .map(|(_, line)| format!("  {line}"))
        .collect();
    Ok(format!("[\n{}\n]\n", lines.join(",\n")))
}

/// Name and `YYYY-MM-DD` release date of the newest entry of `/api/constants/patch`.
pub fn latest_patch(patches: &Value) -> Result<(String, String), String> {
    let latest = patches
        .as_array()
        .and_then(|list| {
            list.iter()
                .max_by_key(|p| p.get("id").and_then(Value::as_u64).unwrap_or(0))
        })
        .ok_or("patch constants: expected a non-empty array")?;
    let name = latest
        .get("name")
        .and_then(Value::as_str)
        .ok_or("patch: missing name")?;
    let date = latest
        .get("date")
        .and_then(Value::as_str)
        .ok_or("patch: missing date")?;
    Ok((name.to_owned(), date.chars().take(10).collect()))
}

/// Every file a successful fetch publishes, as `(root-relative path, final text)`.
pub struct Capture {
    pub files: Vec<(&'static str, String)>,
    pub heroes: usize,
    pub patch: String,
}

/// Downloads and validates the whole capture in memory; touches no file under the published inputs.
pub fn capture(source: &dyn Source, fetched: &str) -> Result<Capture, String> {
    let stats = source.get("heroStats", "heroStats.json")?;
    let mut ids: Vec<u64> = stats
        .as_array()
        .ok_or("heroStats: expected an array")?
        .iter()
        .filter_map(|h| h.get("id").and_then(Value::as_u64))
        .collect();
    ids.sort_unstable();
    if ids.is_empty() {
        return Err("heroStats returned no heroes".into());
    }

    let mut all = Map::new();
    for id in &ids {
        let rows = source.get(
            &format!("heroes/{id}/matchups"),
            &format!("matchups_{id}.json"),
        )?;
        if !rows.is_array() {
            return Err(format!("heroes/{id}/matchups: expected an array"));
        }
        all.insert(id.to_string(), slim_matchups(&rows));
        println!("fetched matchups for hero {id}");
    }
    let matchups = matchups_text(&all)?;

    let items = trim_items(&source.get("constants/items", "constants_items.json")?)?;

    let patches = source.get("constants/patch", "constants_patch.json")?;
    let (patch, released) = latest_patch(&patches)?;
    let meta =
        serde_json::json!({ "patch": patch, "patch_released": released, "fetched": fetched });

    // Validate with the same parsers `generate` uses, so an unusable capture never gets published.
    crate::inputs::parse_meta(&meta)?;
    crate::inputs::parse_matchups(&Value::Object(all))?;
    let items_value: Value = serde_json::from_str(&items).map_err(|e| e.to_string())?;
    crate::inputs::parse_items(&items_value)?;

    let pretty = |value: &Value| {
        serde_json::to_string_pretty(value)
            .map(|text| text + "\n")
            .map_err(|e| e.to_string())
    };
    Ok(Capture {
        files: vec![
            (crate::inputs::HERO_STATS_PATH, pretty(&stats)?),
            (crate::inputs::MATCHUPS_PATH, matchups),
            (crate::inputs::ITEMS_PATH, items),
            (crate::inputs::META_PATH, pretty(&meta)?),
        ],
        heroes: ids.len(),
        patch,
    })
}

/// The file operations `publish` needs, injectable so tests can fail one deterministically.
pub trait Fs {
    /// Creates `path` atomically and fails with `AlreadyExists` when it is already there.
    fn create_new(&self, path: &Path, text: &str) -> std::io::Result<()>;
    fn write(&self, path: &Path, text: &str) -> std::io::Result<()>;
    fn copy(&self, from: &Path, to: &Path) -> std::io::Result<()>;
    fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()>;
    fn remove(&self, path: &Path) -> std::io::Result<()>;
}

/// Production file system (`std::fs`).
pub struct StdFs;

impl Fs for StdFs {
    fn create_new(&self, path: &Path, text: &str) -> std::io::Result<()> {
        use std::io::Write;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        file.write_all(text.as_bytes())
    }
    fn write(&self, path: &Path, text: &str) -> std::io::Result<()> {
        fs::write(path, text)
    }
    fn copy(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        fs::copy(from, to).map(|_| ())
    }
    fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        fs::rename(from, to)
    }
    fn remove(&self, path: &Path) -> std::io::Result<()> {
        fs::remove_file(path)
    }
}

fn sibling(target: &Path, suffix: &str) -> PathBuf {
    let mut name = target.to_path_buf().into_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

struct Slot<'a> {
    rel: &'a str,
    target: PathBuf,
    tmp: PathBuf,
    bak: PathBuf,
    had_previous: bool,
}

/// Atomically replaces the marker content (write a sibling, rename over it), so no reader or
/// interruption ever sees a torn marker.
fn replace_marker(fs: &dyn Fs, marker: &Path, text: &str) -> std::io::Result<()> {
    let next = sibling(marker, ".new");
    let result = fs
        .write(&next, text)
        .and_then(|()| fs.rename(&next, marker));
    if result.is_err() {
        let _ = fs.remove(&next);
    }
    result
}

/// Restores `target` from `bak` without consuming the backup (copy to a sibling, rename over).
fn restore_from_backup(fs: &dyn Fs, bak: &Path, target: &Path) -> std::io::Result<()> {
    let staged = sibling(target, ".fetch-tmp");
    fs.copy(bak, &staged)
        .and_then(|()| fs.rename(&staged, target))
}

/// Undoes the first `upto` replacements. Backups are kept until every restore worked; the marker
/// is removed only then, otherwise it stays so `recover` can finish the job.
fn roll_back(
    fs: &dyn Fs,
    slots: &[Slot],
    upto: usize,
    marker: &Path,
    mut message: String,
) -> String {
    let mut restore_failed = false;
    for done in &slots[..upto] {
        let restored = if done.had_previous {
            restore_from_backup(fs, &done.bak, &done.target)
        } else {
            fs.remove(&done.target)
        };
        if let Err(e) = restored {
            restore_failed = true;
            message.push_str(&format!("; rollback of {} failed: {e}", done.rel));
        }
    }
    for slot in slots {
        let _ = fs.remove(&slot.tmp);
    }
    if restore_failed {
        message.push_str(&format!(
            "; {} and the .fetch-bak files were kept, run `cargo xtask snapshots recover`",
            crate::inputs::MARKER_PATH
        ));
    } else {
        for slot in slots {
            let _ = fs.remove(&slot.bak);
        }
        if let Err(e) = fs.remove(marker) {
            message.push_str(&format!(
                "; could not remove {}: {e}",
                crate::inputs::MARKER_PATH
            ));
        }
    }
    message
}

/// Replaces the published inputs with a completed capture, rolling back on failure.
///
/// The marker (`inputs::MARKER_PATH`) is the publication lock: it is created atomically
/// (`create_new`) as the very first file system action, before any shared staging path is touched.
/// A publisher that finds it already there returns an error and changes nothing, so two publishers
/// can never share `.fetch-tmp` or `.fetch-bak` files. The marker records the owner pid, start time
/// and a phase: `staging` (lock taken), `publishing` (temps and backups ready, targets listed) and
/// `committed` (every rename succeeded). Phase changes replace the marker atomically.
///
/// The owner writes every file next to its target as `<name>.fetch-tmp`, copies each existing
/// target to `<name>.fetch-bak`, renames the temps over the targets (metadata last), records
/// `committed`, and only then deletes the backups and, last, the marker. `generate`, `check` and
/// `fetch` reject the input set while any marker exists.
///
/// If a step before the commit record fails, the files already replaced are restored from their
/// backups (or removed when they did not exist before). When every restore worked, temps, backups
/// and marker are removed and the original error is returned; otherwise the marker and the backups
/// stay. A process killed mid-publish leaves the same evidence behind, and `recover` decides by
/// phase. Only the owner removes the marker it created.
pub fn publish(root: &Path, files: &[(&'static str, String)]) -> Result<(), String> {
    publish_with(&StdFs, root, files)
}

pub fn publish_with(
    fs: &dyn Fs,
    root: &Path,
    files: &[(&'static str, String)],
) -> Result<(), String> {
    let marker = root.join(crate::inputs::MARKER_PATH);
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let owner = format!("owner pid={} started={started}\n", std::process::id());
    if let Err(e) = fs.create_new(&marker, &format!("{owner}phase: staging\n")) {
        return Err(if e.kind() == std::io::ErrorKind::AlreadyExists {
            format!(
                "{} exists: another publication is in progress or an earlier one did not finish; \
                 if no `snapshots fetch` is running, run `cargo xtask snapshots recover`",
                crate::inputs::MARKER_PATH
            )
        } else {
            format!("{}: {e}", crate::inputs::MARKER_PATH)
        });
    }
    // From here on this call owns the marker and the staging paths.
    let slots: Vec<Slot> = files
        .iter()
        .map(|(rel, _)| {
            let target = root.join(rel);
            Slot {
                rel,
                tmp: sibling(&target, ".fetch-tmp"),
                bak: sibling(&target, ".fetch-bak"),
                had_previous: target.is_file(),
                target,
            }
        })
        .collect();
    let abandon = |message: String| {
        for slot in &slots {
            let _ = fs.remove(&slot.tmp);
            let _ = fs.remove(&slot.bak);
        }
        let _ = fs.remove(&marker);
        message
    };

    for (slot, (_, text)) in slots.iter().zip(files) {
        if let Err(e) = fs.write(&slot.tmp, text) {
            return Err(abandon(format!("{}: {e}", slot.rel)));
        }
    }
    for slot in slots.iter().filter(|slot| slot.had_previous) {
        if let Err(e) = fs.copy(&slot.target, &slot.bak) {
            return Err(abandon(format!("{}: backup failed: {e}", slot.rel)));
        }
    }
    let listing: String = slots
        .iter()
        .map(|slot| {
            let state = if slot.had_previous { "existed" } else { "new" };
            format!("{} {state}\n", slot.rel)
        })
        .collect();
    if let Err(e) = replace_marker(fs, &marker, &format!("{owner}phase: publishing\n{listing}")) {
        return Err(abandon(format!("{}: {e}", crate::inputs::MARKER_PATH)));
    }
    for (index, slot) in slots.iter().enumerate() {
        if let Err(error) = fs.rename(&slot.tmp, &slot.target) {
            let message = format!("{}: {error}", slot.rel);
            return Err(roll_back(fs, &slots, index, &marker, message));
        }
    }
    if let Err(e) = replace_marker(fs, &marker, &format!("{owner}phase: committed\n{listing}")) {
        let message = format!("{}: {e}", crate::inputs::MARKER_PATH);
        return Err(roll_back(fs, &slots, slots.len(), &marker, message));
    }
    for slot in &slots {
        let _ = fs.remove(&slot.bak);
    }
    fs.remove(&marker)
        .map_err(|e| format!("{}: {e}", crate::inputs::MARKER_PATH))
}

/// `snapshots recover`: finishes or undoes an unfinished publication, decided by the marker phase.
///
/// `committed`: every rename succeeded, so the new inputs stay and only leftovers are deleted.
/// Any other phase (or a marker without one): every listed `existed` file is restored from its
/// backup and `new` files are deleted. Because backups are deleted only after the commit record,
/// a missing backup in that case is an anomaly: recover then changes nothing, reports it and keeps
/// the marker rather than producing a mixed set. Temps, backups and the marker go last. Without a
/// marker it does nothing, and running it twice is harmless.
/// Never run it while a `snapshots fetch` is publishing: it would remove that publisher's lock.
pub fn recover(root: &Path) -> Result<(), String> {
    recover_with(&StdFs, root)
}

pub fn recover_with(fs: &dyn Fs, root: &Path) -> Result<(), String> {
    let marker = root.join(crate::inputs::MARKER_PATH);
    if !marker.is_file() {
        println!("no unfinished publication to recover");
        return Ok(());
    }
    let text = std::fs::read_to_string(&marker)
        .map_err(|e| format!("{}: {e}", crate::inputs::MARKER_PATH))?;
    let known = [
        crate::inputs::HERO_STATS_PATH,
        crate::inputs::MATCHUPS_PATH,
        crate::inputs::ITEMS_PATH,
        crate::inputs::META_PATH,
    ];
    let mut committed = false;
    let mut listed: Vec<(&str, bool)> = Vec::new();
    for line in text.lines() {
        if line.starts_with("owner ") {
            continue;
        }
        if let Some(phase) = line.strip_prefix("phase: ") {
            committed = phase == "committed";
            continue;
        }
        let (rel, state) = line.rsplit_once(' ').unwrap_or((line, ""));
        if !known.contains(&rel) || !matches!(state, "existed" | "new") {
            return Err(format!(
                "{}: unrecognised line {line:?}",
                crate::inputs::MARKER_PATH
            ));
        }
        listed.push((rel, state == "existed"));
    }
    if !committed {
        // Check everything first so a refusal leaves the checkout exactly as it was.
        for (rel, existed) in &listed {
            let bak = sibling(&root.join(rel), ".fetch-bak");
            if *existed && !bak.is_file() {
                return Err(format!(
                    "{rel}: the backup {} is missing from an uncommitted publication; refusing to \
                     guess (restore the inputs with git, then delete {} by hand)",
                    bak.display(),
                    crate::inputs::MARKER_PATH
                ));
            }
        }
        for (rel, existed) in &listed {
            let target = root.join(rel);
            if *existed {
                restore_from_backup(fs, &sibling(&target, ".fetch-bak"), &target)
                    .map_err(|e| format!("{rel}: restoring the backup failed: {e}"))?;
            } else if target.exists() {
                fs.remove(&target).map_err(|e| format!("{rel}: {e}"))?;
            }
        }
    }
    // Staging files of every known input, listed or not (a publisher stopped before listing).
    for rel in known {
        let target = root.join(rel);
        for leftover in [
            sibling(&target, ".fetch-tmp"),
            sibling(&target, ".fetch-bak"),
        ] {
            if leftover.exists() {
                fs.remove(&leftover)
                    .map_err(|e| format!("{}: {e}", leftover.display()))?;
            }
        }
    }
    let next = sibling(&marker, ".new");
    if next.exists() {
        fs.remove(&next)
            .map_err(|e| format!("{}: {e}", next.display()))?;
    }
    fs.remove(&marker)
        .map_err(|e| format!("{}: {e}", crate::inputs::MARKER_PATH))?;
    println!(
        "{}",
        if committed {
            "kept the new inputs (publication was committed)"
        } else {
            "restored the previous inputs"
        }
    );
    Ok(())
}

pub fn run(
    root: &Path,
    date: Option<&str>,
    delay_ms: u64,
    raw_dir: Option<&Path>,
) -> Result<(), String> {
    let client = Client {
        delay: Duration::from_millis(delay_ms),
        raw_dir,
    };
    let fetched = date.map_or_else(
        || {
            utc_date(
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs()),
            )
        },
        str::to_owned,
    );
    run_with(root, &fetched, &client)
}

/// [`run`] with an injected [`Source`]: capture and validate everything, then publish.
pub fn run_with(root: &Path, fetched: &str, source: &dyn Source) -> Result<(), String> {
    let captured = capture(source, fetched)?;
    publish(root, &captured.files)?;
    println!(
        "fetched {} heroes for patch {} on {fetched}",
        captured.heroes, captured.patch
    );
    Ok(())
}
