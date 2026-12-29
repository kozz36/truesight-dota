//! What Dota 2 needs to send its Game State Integration data to this app: a file in its folder and
//! a launch option in Steam. The file can be installed from here; Steam's settings are only read,
//! because Steam keeps them in memory and would overwrite a change.

use crate::platform::{PlatformEnv, steam_vdf_candidates_for};
use std::fs;
use std::path::{Path, PathBuf};
use truesight_core::ports::PortError;

/// The option Dota 2 has to be started with.
pub const LAUNCH_OPTION: &str = "-gamestateintegration";
const GSI_FILE: &str = include_str!("../../../packaging/gamestate_integration_truesight.cfg");
const GSI_FILE_NAME: &str = "gamestate_integration_truesight.cfg";
const DOTA_APP: &str = "570";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GsiFile {
    Current,
    /// Installed by another version of the app, or changed by hand.
    Different,
    Missing,
    /// Dota 2 was not found, so there is nowhere to look.
    #[default]
    NoDota,
}

/// What Steam has saved, which can be older than what its window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LaunchOption {
    Present,
    Absent,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DotaSetup {
    pub file: GsiFile,
    pub launch: LaunchOption,
    /// `game/dota/cfg` of the installed game.
    cfg: Option<PathBuf>,
}

/// Looks at the installed game and at Steam's settings. `folder` is where the user says Dota 2 is
/// and `steam32` the account whose settings count. Reads files and, on Windows, may ask the
/// registry: not for the interface thread.
pub fn inspect(folder: Option<&Path>, steam32: Option<u64>) -> DotaSetup {
    let env = PlatformEnv::from_process();
    let mut roots = steam_roots(std::env::consts::OS, &env, None);
    let mut setup = inspect_in(&roots, folder, steam32);
    if setup.file == GsiFile::NoDota
        && let Some(registered) = registered_steam()
    {
        roots.push(registered);
        setup = inspect_in(&roots, folder, steam32);
    }
    setup
}

/// Puts this version's file where Dota 2 reads it.
pub fn install_gsi_file(setup: &DotaSetup) -> Result<(), PortError> {
    let cfg = setup.cfg.as_ref();
    let folder = cfg
        .ok_or_else(|| PortError("Dota 2 was not found".into()))?
        .join("gamestate_integration");
    let file = folder.join(GSI_FILE_NAME);
    let partial = folder.join(format!("{GSI_FILE_NAME}.tmp"));
    let write = || {
        fs::create_dir_all(&folder)?;
        fs::write(&partial, GSI_FILE)?;
        fs::rename(&partial, &file)
    };
    write().map_err(|error| {
        let _ = fs::remove_file(&partial);
        PortError(error.to_string())
    })
}

#[cfg(target_os = "windows")]
fn registered_steam() -> Option<PathBuf> {
    crate::platform::query_windows_steam_path()
}

#[cfg(not(target_os = "windows"))]
fn registered_steam() -> Option<PathBuf> {
    None
}

pub(crate) fn steam_roots(os: &str, env: &PlatformEnv, registered: Option<&Path>) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = steam_vdf_candidates_for(os, env, registered)
        .iter()
        .filter_map(|users| users.parent()?.parent().map(Path::to_path_buf))
        .collect();
    if os != "windows"
        && let Some(home) = env.home.as_deref()
    {
        roots.push(home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"));
        roots.push(home.join("snap/steam/common/.local/share/Steam"));
    }
    roots
}

pub(crate) fn inspect_in(
    roots: &[PathBuf],
    folder: Option<&Path>,
    steam32: Option<u64>,
) -> DotaSetup {
    let cfg = folder
        .and_then(cfg_in_folder)
        .or_else(|| roots.iter().find_map(|root| cfg_in_steam(root)));
    let file = match &cfg {
        None => GsiFile::NoDota,
        Some(cfg) => {
            let installed = cfg.join("gamestate_integration").join(GSI_FILE_NAME);
            match fs::read_to_string(installed) {
                Ok(text) if same_lines(&text, GSI_FILE) => GsiFile::Current,
                Ok(_) => GsiFile::Different,
                Err(_) => GsiFile::Missing,
            }
        }
    };
    DotaSetup {
        file,
        launch: launch_option(roots, steam32),
        cfg,
    }
}

/// Copies differ in line endings between systems.
fn same_lines(a: &str, b: &str) -> bool {
    a.lines()
        .map(str::trim_end)
        .eq(b.lines().map(str::trim_end))
}

/// Accepts the folder of the game, of a Steam library or any in between.
fn cfg_in_folder(folder: &Path) -> Option<PathBuf> {
    let game = "steamapps/common/dota 2 beta/game/dota/cfg";
    ["", "game/dota/cfg", "dota 2 beta/game/dota/cfg", game]
        .iter()
        .map(|inside| folder.join(inside))
        .find(|cfg| cfg.ends_with("dota/cfg") && cfg.is_dir())
}

fn cfg_in_steam(root: &Path) -> Option<PathBuf> {
    let list = fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf"));
    let mut libraries = vec![root.to_path_buf()];
    read_vdf(&list.unwrap_or_default(), |path, value| {
        if path.last().is_some_and(|key| key == "path") {
            libraries.push(value.into());
        }
    });
    libraries.iter().find_map(|library| cfg_in_folder(library))
}

/// The settings of `steam32`, or without it those that Steam changed last.
fn launch_option(roots: &[PathBuf], steam32: Option<u64>) -> LaunchOption {
    let mut files = Vec::new();
    for root in roots {
        for user in fs::read_dir(root.join("userdata")).into_iter().flatten() {
            let Ok(user) = user else { continue };
            let file = user.path().join("config").join("localconfig.vdf");
            let own = steam32.is_some_and(|id| *user.file_name() == *id.to_string());
            if let Ok(changed) = fs::metadata(&file).and_then(|data| data.modified()) {
                files.push((own, changed, file));
            }
        }
    }
    let Some(text) = files
        .into_iter()
        .max()
        .and_then(|(_, _, file)| fs::read(file).ok())
    else {
        return LaunchOption::Unknown;
    };
    let mut found = LaunchOption::Absent;
    read_vdf(&String::from_utf8_lossy(&text), |path, value| {
        if let [.., apps, app, key] = path
            && apps.eq_ignore_ascii_case("apps")
            && app == DOTA_APP
            && key.eq_ignore_ascii_case("LaunchOptions")
            && value.split_whitespace().any(|word| word == LAUNCH_OPTION)
        {
            found = LaunchOption::Present;
        }
    });
    found
}

/// Calls `visit` with the path of keys and the text of every value in one of Valve's files.
fn read_vdf(text: &str, mut visit: impl FnMut(&[String], &str)) {
    let mut path: Vec<String> = Vec::new();
    let mut key: Option<String> = None;
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '{' => path.extend(key.take()),
            '}' => {
                path.pop();
            }
            '"' => {
                let mut word = String::new();
                while let Some(letter) = letters.next().filter(|letter| *letter != '"') {
                    word.extend(if letter == '\\' {
                        letters.next()
                    } else {
                        Some(letter)
                    });
                }
                if let Some(key) = key.take() {
                    path.push(key);
                    visit(&path, &word);
                    path.pop();
                } else {
                    key = Some(word);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
