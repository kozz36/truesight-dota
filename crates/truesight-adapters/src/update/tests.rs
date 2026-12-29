use super::version::newest_in;
use super::*;
use std::fs;
use std::path::{Path, PathBuf};

fn version(text: &str) -> Version {
    Version::parse(text).unwrap_or_else(|| panic!("{text}"))
}

#[test]
fn versions_are_ordered_and_an_official_one_follows_its_test_versions() {
    let order = [
        "0.7.1",
        "v0.8.0-rc.2",
        "0.8.0-rc.10",
        "v0.8.0",
        "0.8.1-rc.1",
        "0.10.0",
        "1.0.0",
    ];
    let versions = order.map(version);
    assert!(versions.is_sorted_by(|a, b| a < b));
    assert_eq!(versions[1].to_string(), "0.8.0-rc.2");
    assert_eq!(versions[3].to_string(), "0.8.0");
    assert!(versions[1].is_test() && !versions[3].is_test());
    assert!(Version::current().is_some());
}

#[test]
fn only_plain_versions_are_accepted() {
    for text in [
        "",
        "v",
        "1.2",
        "1.2.3.4",
        "1.2.x",
        "1.2.3-beta",
        "1.2.3-rc.",
        "1.2.3-rc.1/..",
        "../1.2.3",
        "+1.2.3",
        "1.2.3 ",
        "1.2.9999999",
    ] {
        assert_eq!(Version::parse(text), None, "{text}");
    }
}

const ARCHIVE: &str = "app.tar.gz";

fn release(tag: &str, prerelease: bool, draft: bool, files: &[&str]) -> String {
    let files: Vec<_> = files
        .iter()
        .map(|f| format!(r#"{{"name":"{f}"}}"#))
        .collect();
    format!(
        r#"{{"tag_name":"{tag}","prerelease":{prerelease},"draft":{draft},"body":"\ud83d\ude80 new","assets":[{}]}}"#,
        files.join(",")
    )
}

#[test]
fn each_channel_offers_its_newest_complete_release() {
    let all = &[ARCHIVE, CHECKSUMS][..];
    let list = |releases: &[String]| format!("[{}]", releases.join(","));
    let releases = [
        release("v0.7.1", false, false, all),
        release("v0.8.0-rc.3", true, false, all),
        release("v0.8.0-rc.10", true, false, all),
        release("v0.8.0", false, false, &[ARCHIVE]),
        release("v0.9.0", false, true, all),
        release("v0.7.9", true, false, all),
        release("nightly", false, false, all),
    ];
    let newest = |list: &str, channel| newest_in(list, channel, ARCHIVE);
    let text = list(&releases);
    let (official, test) = (UpdateChannel::Official, UpdateChannel::Test);
    assert_eq!(newest(&text, official), Some(Some(version("0.7.1"))));
    assert_eq!(newest(&text, test), Some(Some(version("0.8.0-rc.10"))));
    // Once the official version is complete, both channels offer it.
    let text = list(&[releases[2].clone(), release("v0.8.0", false, false, all)]);
    assert_eq!(newest(&text, official), Some(Some(version("0.8.0"))));
    assert_eq!(newest(&text, test), Some(Some(version("0.8.0"))));
    assert_eq!(newest("[]", test), Some(None));
    for broken in ["", "{}", r#"{"message":"rate limit"}"#, "<html>"] {
        assert_eq!(newest(broken, test), None, "{broken}");
    }
}

#[test]
fn channels_survive_the_config_file() {
    for channel in UpdateChannel::ALL {
        let text = format!("\"{}\"", channel.as_config_str());
        assert_eq!(UpdateChannel::parse(&text), Some(channel));
    }
    assert_eq!(UpdateChannel::parse("nightly"), None);
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("truesight_up_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, text).unwrap();
        path
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

#[test]
fn files_are_replaced_together_or_not_at_all() {
    let folder = Folder::new("replace");
    let (a, b) = (folder.write("a", "old a"), folder.write("b", "old b"));
    let new = folder.write("new-a", "new a");
    let missing = folder.0.join("missing");
    let failed = install::replace_all(&[(new.clone(), a.clone()), (missing, b.clone())]);
    assert_eq!(failed, Err(UpdateError::Folder));
    assert_eq!((read(&a), read(&b)), ("old a".into(), "old b".into()));

    let new = folder.write("new-a", "new a");
    install::replace_all(&[(new, a.clone())]).unwrap();
    assert_eq!(read(&a), "new a");
    assert_eq!(folder.names(), ["a", "b"], "nothing is left behind");
}

#[test]
fn a_file_listed_twice_is_refused_before_anything_moves() {
    let folder = Folder::new("twice");
    let old = folder.write("app", "old");
    let new = folder.write("new", "new");
    let twice = [(new.clone(), old.clone()), (new, old.clone())];
    assert_eq!(install::replace_all(&twice), Err(UpdateError::Folder));
    assert_eq!(read(&old), "old");
    assert_eq!(folder.names(), ["app", "new"]);
}

#[test]
fn leftovers_are_deleted_at_the_next_start_but_not_an_installation_in_progress() {
    let folder = Folder::new("leftovers");
    let program = folder.write("app", "new");
    folder.write("app.old", "old");
    folder.write("other.old", "not ours");
    let (stale, fresh) = (".truesight-update-1", ".truesight-update-2");
    for name in [stale, fresh] {
        fs::create_dir(folder.0.join(name)).unwrap();
    }
    folder.write(".truesight-update-1/archive", "part");
    // A folder can only be given another time on systems that open it like a file.
    if cfg!(unix) {
        let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        let handle = fs::File::open(folder.0.join(stale)).unwrap();
        handle.set_modified(hour_ago).unwrap();
        discard_replaced_files(&program);
        assert_eq!(folder.names(), [fresh, "app", "other.old"]);
    }
}

#[cfg(windows)]
#[test]
fn the_case_of_the_program_name_does_not_matter_on_windows() {
    let (folder, unpacked) = (Folder::new("case"), Folder::new("case_new"));
    for name in ["truesight-dota.exe", "truesight-dota-gui.exe"] {
        folder.write(name, "old");
        unpacked.write(name, "new");
    }
    let program = folder.0.join("TrueSight-Dota.EXE");
    let moves = install::planned_moves(&unpacked.0, &folder.0, &program);
    assert_eq!(moves.len(), 2);
    install::replace_all(&moves).unwrap();
    assert_eq!(read(&folder.0.join("truesight-dota.exe")), "new");
    assert_eq!(read(&folder.0.join("truesight-dota-gui.exe")), "new");
}

#[cfg(unix)]
mod archive {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    /// Packs a program with this script and installs it over an old one.
    fn installed(name: &str, script: &str, tamper: bool) -> (Folder, Result<(), UpdateError>) {
        let folder = Folder::new(name);
        let source = Folder::new(&format!("{name}_source"));
        let program = source.write("truesight-dota", script);
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        source.write("gamestate_integration_truesight.cfg", "new cfg");
        source.write("README.md", "new readme");
        let archive = source.0.join(ARCHIVE);
        let packed = Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(&source.0)
            .args([
                "truesight-dota",
                "gamestate_integration_truesight.cfg",
                "README.md",
            ])
            .status();
        assert!(packed.unwrap().success());
        let sum: String = Sha256::digest(fs::read(&archive).unwrap())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if tamper {
            let mut bytes = fs::read(&archive).unwrap();
            bytes.push(0);
            fs::write(&archive, bytes).unwrap();
        }
        let sums = format!("{}  other.zip\n{sum}  {ARCHIVE}\n", "0".repeat(64));

        let old = folder.write("my-truesight", "old");
        folder.write("gamestate_integration_truesight.cfg", "old cfg");
        let unpacked = source.0.join("new");
        let result = install::install_archive(&archive, &sums, &unpacked, &old);
        (folder, result)
    }

    const WORKS: &str = "#!/bin/sh\n[ \"$1\" = --demo ]\n";

    #[test]
    fn a_checked_release_replaces_the_program_and_the_files_beside_it() {
        let (folder, result) = installed("works", WORKS, false);
        assert_eq!(result, Ok(()));
        let program = folder.0.join("my-truesight");
        assert_eq!(read(&program), WORKS);
        assert_ne!(
            fs::metadata(&program).unwrap().permissions().mode() & 0o111,
            0
        );
        let cfg = "gamestate_integration_truesight.cfg";
        assert_eq!(read(&folder.0.join(cfg)), "new cfg");
        assert_eq!(
            folder.names(),
            [cfg, "my-truesight"],
            "no other file is added"
        );
    }

    #[test]
    fn a_changed_download_or_a_program_that_does_not_start_changes_nothing() {
        for (name, script, tamper, error) in [
            ("tampered", WORKS, true, UpdateError::Checksum),
            ("broken", "#!/bin/sh\nexit 1\n", false, UpdateError::Broken),
        ] {
            let (folder, result) = installed(name, script, tamper);
            assert_eq!(result, Err(error));
            assert_eq!(read(&folder.0.join("my-truesight")), "old");
            assert_eq!(folder.names().len(), 2);
        }
    }

    #[test]
    fn a_folder_without_write_access_is_reported_before_downloading() {
        let folder = Folder::new("read_only");
        let program = folder.write("truesight-dota", "old");
        fs::set_permissions(&folder.0, fs::Permissions::from_mode(0o555)).unwrap();
        let writable = fs::write(folder.0.join("probe"), "").is_ok();
        let result = install(version("0.0.1"), &program);
        fs::set_permissions(&folder.0, fs::Permissions::from_mode(0o755)).unwrap();
        // An administrator can write everywhere, and then the unknown version is the problem.
        assert!(writable || result == Err(UpdateError::Folder), "{result:?}");
    }
}
