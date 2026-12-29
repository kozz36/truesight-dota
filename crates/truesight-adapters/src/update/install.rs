//! Checked download and replacement of the installed files.

use super::{CHECKSUMS, DOWNLOADS, UpdateError, Version, archive_name};
use crate::platform::{download, succeeds_within};
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const MAX_ARCHIVE_BYTES: u64 = 150 * 1024 * 1024;
const MAX_CHECKSUM_BYTES: u64 = 16 * 1024;
/// The console program of the archive.
const PROGRAM: &str = if cfg!(windows) {
    "truesight-dota.exe"
} else {
    "truesight-dota"
};
/// Files of the archive that are replaced where they already are.
const COMPANIONS: [&str; 3] = [
    "truesight-dota-gui.exe",
    "gamestate_integration_truesight.cfg",
    "install-gsi.ps1",
];

/// Start of the name of a staging folder.
const STAGING: &str = ".truesight-update-";
/// Longer than any installation takes, so a second copy of the app never deletes one in progress.
const ABANDONED: Duration = Duration::from_secs(30 * 60);

/// A folder next to the program that disappears with its contents. Being on the same disk, its
/// files can be moved into place in one step.
struct Staging(PathBuf);

impl Staging {
    fn new(folder: &Path) -> Result<Self, UpdateError> {
        let path = folder.join(format!("{STAGING}{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir(&path).map_err(|_| UpdateError::Folder)?;
        Ok(Self(path))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Downloads `version`, checks it and puts it in place of `program`, the running executable. The
/// new version is used from the next start on. Blocks for as long as the download takes.
pub fn install(version: Version, program: &Path) -> Result<(), UpdateError> {
    let archive = archive_name().ok_or(UpdateError::Unsupported)?;
    let staging = Staging::new(program.parent().ok_or(UpdateError::Folder)?)?;
    let get = |name: &str, max_bytes, max_secs| {
        let file = staging.0.join(name);
        let url = format!("{DOWNLOADS}/v{version}/{name}");
        let done = download(&url, &file, max_bytes, max_secs);
        done.then_some(file).ok_or(UpdateError::Network)
    };
    let sums = get(CHECKSUMS, MAX_CHECKSUM_BYTES, 20)?;
    let sums = fs::read_to_string(sums).map_err(|_| UpdateError::Network)?;
    let file = get(archive, MAX_ARCHIVE_BYTES, 600)?;
    install_archive(&file, &sums, &staging.0.join("new"), program)
}

/// Installs the archive `file` if `sums` lists it with its checksum.
pub(super) fn install_archive(
    file: &Path,
    sums: &str,
    unpacked: &Path,
    program: &Path,
) -> Result<(), UpdateError> {
    let bytes = fs::read(file).map_err(|_| UpdateError::Folder)?;
    let name = file.file_name().and_then(|name| name.to_str());
    if name.and_then(|name| published_sum(sums, name)) != Some(checksum(&bytes)) {
        return Err(UpdateError::Checksum);
    }
    fs::create_dir(unpacked).map_err(|_| UpdateError::Folder)?;
    let mut unpack = Command::new(tar_program());
    unpack.arg("-xf").arg(file).arg("-C").arg(unpacked);
    if !succeeds_within(unpack, Duration::from_secs(120)) {
        return Err(UpdateError::Broken);
    }

    let new_program = unpacked.join(PROGRAM);
    // A version that cannot start here, for example for lack of a newer system library, must not
    // replace one that does.
    let mut trial = Command::new(&new_program);
    trial.args(["--demo", "--no-color"]);
    if !succeeds_within(trial, Duration::from_secs(30)) {
        return Err(UpdateError::Broken);
    }

    let folder = program.parent().ok_or(UpdateError::Folder)?;
    replace_all(&planned_moves(unpacked, folder, program))
}

/// Whether `path` is the file `name` for this system; Windows ignores the case of names.
fn is_file_named(path: &Path, name: &str) -> bool {
    let own = path.file_name().unwrap_or_default();
    own == name || (cfg!(windows) && own.eq_ignore_ascii_case(name))
}

/// Which unpacked file replaces which installed one, each installed file once.
pub(super) fn planned_moves(
    unpacked: &Path,
    folder: &Path,
    program: &Path,
) -> Vec<(PathBuf, PathBuf)> {
    // On Windows the running program can be either of the two; elsewhere it may have been renamed.
    let own_name = COMPANIONS
        .into_iter()
        .find(|name| is_file_named(program, name))
        .unwrap_or(PROGRAM);
    let mut moves = vec![(unpacked.join(own_name), program.to_path_buf())];
    for name in COMPANIONS.into_iter().chain([PROGRAM]) {
        let (new, old) = (unpacked.join(name), folder.join(name));
        if !is_file_named(program, name) && old.is_file() && new.is_file() {
            moves.push((new, old));
        }
    }
    moves
}

fn checksum(bytes: &[u8]) -> String {
    let sum = Sha256::digest(bytes);
    sum.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The checksum of `name` in the output of `sha256sum`.
fn published_sum(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (sum, file) = line.split_once(char::is_whitespace)?;
        let listed = file.trim_start_matches([' ', '*']).trim_end() == name;
        (listed && sum.len() == 64).then(|| sum.to_ascii_lowercase())
    })
}

/// The `tar` of Windows also unpacks zip files; another one in the path may not.
fn tar_program() -> PathBuf {
    let system = std::env::var_os("SystemRoot").filter(|_| cfg!(windows));
    system.map_or("tar".into(), |root| {
        Path::new(&root).join("System32").join("tar.exe")
    })
}

/// Where a replaced file waits. Windows cannot delete a running program, only rename it.
fn replaced_name(file: &Path) -> PathBuf {
    let mut name = OsString::from(file);
    name.push(".old");
    name.into()
}

/// Keeps a second name for `old` and puts `new` in its place.
fn replace(new: &Path, old: &Path) -> std::io::Result<()> {
    let aside = replaced_name(old);
    let _ = fs::remove_file(&aside);
    // With a link the program is never missing, not even if the app is closed right now. Windows
    // cannot write over a running program, so there it has to be moved away first.
    if cfg!(windows) || fs::hard_link(old, &aside).is_err() {
        fs::rename(old, &aside)?;
    }
    fs::rename(new, old).inspect_err(|_| {
        let _ = fs::rename(&aside, old);
        // Renaming a link over the same file does nothing and leaves both names.
        let _ = fs::remove_file(&aside);
    })
}

/// Moves every new file over its old one, or leaves all the old ones.
pub(super) fn replace_all(moves: &[(PathBuf, PathBuf)]) -> Result<(), UpdateError> {
    // Checked first, so nothing starts that cannot be finished.
    let ready = moves.iter().enumerate().all(|(at, (new, old))| {
        let repeated = moves[..at].iter().any(|(_, other)| other == old);
        new.is_file() && old.is_file() && !repeated
    });
    if !ready {
        return Err(UpdateError::Folder);
    }
    for (at, (new, old)) in moves.iter().enumerate() {
        if replace(new, old).is_err() {
            for (_, old) in &moves[..at] {
                // Nobody runs the new file yet, so it can be written over everywhere.
                let _ = fs::rename(replaced_name(old), old);
            }
            return Err(UpdateError::Folder);
        }
    }
    for (_, old) in moves {
        let _ = fs::remove_file(replaced_name(old));
    }
    Ok(())
}

/// Deletes what an update could not delete while the old version was still running, and what is
/// left of one that was cut off when the app closed.
pub fn discard_replaced_files(program: &Path) {
    let Some(folder) = program.parent() else {
        return;
    };
    let names = COMPANIONS.into_iter().chain([PROGRAM]);
    for file in names.map(|name| folder.join(name)).chain([program.into()]) {
        if file.is_file() {
            let _ = fs::remove_file(replaced_name(&file));
        }
    }
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let is_staging = entry.file_name().to_string_lossy().starts_with(STAGING);
        let age = entry.metadata().and_then(|data| data.modified());
        let is_abandoned = age.is_ok_and(|at| at.elapsed().is_ok_and(|age| age > ABANDONED));
        if is_staging && is_abandoned {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}
