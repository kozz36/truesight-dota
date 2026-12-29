use super::*;

const ID: u64 = 127_000_001;

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let id = std::process::id();
        let dir = std::env::temp_dir().join(format!("truesight_setup_{name}_{id}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, path: &str, text: &str) -> PathBuf {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, text).unwrap();
        file
    }

    fn steam(&self) -> PathBuf {
        self.0.join("Steam")
    }

    /// Dota 2 on another disk, as listed by Steam.
    fn with_library(&self) -> PathBuf {
        let library = self.0.join("Games");
        let cfg = library.join("steamapps/common/dota 2 beta/game/dota/cfg");
        fs::create_dir_all(&cfg).unwrap();
        let path = library.display().to_string().replace('\\', "\\\\");
        let list = format!(
            "\"libraryfolders\"\n{{\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{path}\"\n\t}}\n}}\n"
        );
        self.write("Steam/steamapps/libraryfolders.vdf", &list);
        cfg
    }

    fn launch_options(&self, id: u64, app: &str, options: &str) -> PathBuf {
        let text = format!(
            r#""UserLocalConfigStore" {{ "Software" {{ "Valve" {{ "Steam" {{ "apps" {{
            "{app}" {{ "LastPlayed" "1" "cloud" {{ "x" "1" }} "LaunchOptions" "{options}" }}
            }} }} }} }} "570" {{ "LaunchOptions" "-gamestateintegration" }} }}"#
        );
        self.write(
            &format!("Steam/userdata/{id}/config/localconfig.vdf"),
            &text,
        )
    }

    fn inspect(&self) -> DotaSetup {
        inspect_in(&[self.0.join("none"), self.steam()], None, Some(ID))
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_file_is_installed_in_the_library_that_has_dota_and_then_kept_up_to_date() {
    let home = Home::new("install");
    let cfg = home.with_library();
    let setup = home.inspect();
    assert_eq!(setup.file, GsiFile::Missing);
    install_gsi_file(&setup).unwrap();
    let folder = cfg.join("gamestate_integration");
    let file = folder.join(GSI_FILE_NAME);
    assert_eq!(fs::read_to_string(&file).unwrap(), GSI_FILE);
    assert_eq!(
        fs::read_dir(&folder).unwrap().count(),
        1,
        "nothing else is left"
    );
    assert_eq!(home.inspect().file, GsiFile::Current);

    let windows = GSI_FILE.replace("\r\n", "\n").replace('\n', "\r\n");
    fs::write(&file, windows).unwrap();
    assert_eq!(home.inspect().file, GsiFile::Current);
    fs::write(&file, GSI_FILE.replace("abilities", "other")).unwrap();
    let outdated = home.inspect();
    assert_eq!(outdated.file, GsiFile::Different);
    install_gsi_file(&outdated).unwrap();
    assert_eq!(home.inspect().file, GsiFile::Current);
}

#[test]
fn without_dota_nothing_is_written_and_the_user_can_name_its_folder() {
    let home = Home::new("folder");
    let setup = home.inspect();
    assert_eq!(setup.file, GsiFile::NoDota);
    assert!(install_gsi_file(&setup).is_err());
    assert_eq!(fs::read_dir(&home.0).unwrap().count(), 0);

    let library = home.0.join("D");
    let game = library.join("steamapps/common/dota 2 beta");
    let cfg = game.join("game/dota/cfg");
    fs::create_dir_all(&cfg).unwrap();
    for folder in [&library, &library.join("steamapps/common"), &game, &cfg] {
        let setup = inspect_in(&[], Some(folder), None);
        assert_eq!(setup.file, GsiFile::Missing, "{folder:?}");
    }
    let other = inspect_in(&[], Some(&home.0), None);
    assert_eq!(other.file, GsiFile::NoDota);
}

#[test]
fn the_launch_option_is_read_for_dota_among_other_options() {
    let home = Home::new("launch");
    assert_eq!(home.inspect().launch, LaunchOption::Unknown);
    for (app, options, expected) in [
        ("570", "-novid -gamestateintegration", LaunchOption::Present),
        (
            "570",
            r#"SKIN=\"a b\" game %command% -gamestateintegration -map x"#,
            LaunchOption::Present,
        ),
        ("570", "-novid", LaunchOption::Absent),
        ("570", "-gamestateintegrationx", LaunchOption::Absent),
        ("730", "-gamestateintegration", LaunchOption::Absent),
    ] {
        home.launch_options(ID, app, options);
        assert_eq!(home.inspect().launch, expected, "{app} {options}");
    }
}

#[test]
fn the_own_account_counts_and_otherwise_the_one_used_last() {
    let home = Home::new("accounts");
    let own = home.launch_options(ID, "570", "-gamestateintegration");
    home.launch_options(5, "570", "-novid");
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    let own = fs::File::options().append(true).open(own).unwrap();
    own.set_modified(hour_ago).unwrap();
    assert_eq!(home.inspect().launch, LaunchOption::Present);
    let anyone = inspect_in(&[home.steam()], None, None);
    assert_eq!(anyone.launch, LaunchOption::Absent);
}

#[test]
fn damaged_steam_files_are_harmless() {
    for text in [
        "",
        "\"",
        "}}}{",
        "\"apps\" { \"570\" {",
        "\"a\\",
        "{\"570\"}",
    ] {
        read_vdf(text, |_, _| {});
    }
}

#[test]
fn steam_is_looked_for_where_each_system_installs_it() {
    let env = PlatformEnv {
        home: Some("/home/a".into()),
        program_files_x86: Some("C:/Program Files (x86)".into()),
        ..PlatformEnv::default()
    };
    let linux = steam_roots("linux", &env, None);
    for folder in [
        "/home/a/.local/share/Steam",
        "/home/a/.steam/steam",
        "/home/a/.var/app/com.valvesoftware.Steam/.local/share/Steam",
    ] {
        assert!(linux.contains(&folder.into()), "{folder}");
    }
    let windows = steam_roots("windows", &env, Some(Path::new("E:/Steam")));
    assert_eq!(
        windows,
        [
            PathBuf::from("C:/Program Files (x86)/Steam"),
            "E:/Steam".into()
        ]
    );
}
