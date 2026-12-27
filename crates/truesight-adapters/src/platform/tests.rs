//! Per-platform paths and Steam discovery.

#[test]
fn platform_paths_and_steam_vdf_support_windows_without_home_and_preserve_linux() {
    use crate::platform::{
        PlatformEnv, build_curl_args, detect_steam_vdf_in_candidates, parse_windows_reg_steam_path,
        resolve_cache_dir_for, resolve_config_file_path_for, steam_vdf_candidates_for,
    };
    use std::path::{Path, PathBuf};

    // 1. Linux preserves existing $HOME paths and falls back to temp_dir instead of /tmp when HOME is unset.
    let linux_env = PlatformEnv {
        home: Some(PathBuf::from("/home/tester")),
        temp_dir: PathBuf::from("/var/tmp/ts-test"),
        ..PlatformEnv::default()
    };
    assert_eq!(
        resolve_config_file_path_for("linux", &linux_env),
        PathBuf::from("/home/tester")
            .join(".config")
            .join("truesight-dota")
            .join("config.toml")
    );
    assert_eq!(
        resolve_cache_dir_for("linux", &linux_env),
        PathBuf::from("/home/tester")
            .join(".local")
            .join("share")
            .join("truesight-dota")
            .join("cache")
    );

    let linux_no_home = PlatformEnv {
        temp_dir: PathBuf::from("/var/tmp/ts-headless"),
        ..PlatformEnv::default()
    };
    assert_eq!(
        resolve_config_file_path_for("linux", &linux_no_home),
        PathBuf::from("/var/tmp/ts-headless")
            .join(".config")
            .join("truesight-dota")
            .join("config.toml")
    );
    assert_eq!(
        resolve_cache_dir_for("linux", &linux_no_home),
        PathBuf::from("/var/tmp/ts-headless")
            .join(".local")
            .join("share")
            .join("truesight-dota")
            .join("cache")
    );

    // 2. Windows ignores unset HOME, prefers APPDATA / LOCALAPPDATA, falls back to USERPROFILE or temp_dir, never /tmp.
    let win_env = PlatformEnv {
        home: None,
        appdata: Some(PathBuf::from(r"C:\Users\Player\AppData\Roaming")),
        localappdata: Some(PathBuf::from(r"C:\Users\Player\AppData\Local")),
        userprofile: Some(PathBuf::from(r"C:\Users\Player")),
        program_files_x86: Some(PathBuf::from(r"C:\Program Files (x86)")),
        program_files: Some(PathBuf::from(r"C:\Program Files")),
        temp_dir: PathBuf::from(r"C:\Users\Player\AppData\Local\Temp"),
    };
    assert_eq!(
        resolve_config_file_path_for("windows", &win_env),
        PathBuf::from(r"C:\Users\Player\AppData\Roaming")
            .join("truesight-dota")
            .join("config.toml")
    );
    assert_eq!(
        resolve_cache_dir_for("windows", &win_env),
        PathBuf::from(r"C:\Users\Player\AppData\Local")
            .join("truesight-dota")
            .join("cache")
    );

    let win_profile_only = PlatformEnv {
        userprofile: Some(PathBuf::from(r"C:\Users\Player")),
        temp_dir: PathBuf::from(r"C:\Windows\Temp"),
        ..PlatformEnv::default()
    };
    assert_eq!(
        resolve_config_file_path_for("windows", &win_profile_only),
        PathBuf::from(r"C:\Users\Player")
            .join("AppData")
            .join("Roaming")
            .join("truesight-dota")
            .join("config.toml")
    );
    assert_eq!(
        resolve_cache_dir_for("windows", &win_profile_only),
        PathBuf::from(r"C:\Users\Player")
            .join("AppData")
            .join("Local")
            .join("truesight-dota")
            .join("cache")
    );

    let win_empty = PlatformEnv {
        temp_dir: PathBuf::from(r"C:\Windows\Temp"),
        ..PlatformEnv::default()
    };
    assert_eq!(
        resolve_config_file_path_for("windows", &win_empty),
        PathBuf::from(r"C:\Windows\Temp")
            .join("truesight-dota")
            .join("config.toml")
    );
    assert_eq!(
        resolve_cache_dir_for("windows", &win_empty),
        PathBuf::from(r"C:\Windows\Temp")
            .join("truesight-dota")
            .join("cache")
    );

    // 3. Windows Steam loginusers.vdf candidates & registry SteamPath parsing + real temp fixture fallback.
    let reg_stdout = "\r\nHKEY_CURRENT_USER\\Software\\Valve\\Steam\r\n    SteamPath    REG_SZ    D:/Games/Steam\r\n\r\n";
    let parsed_reg = parse_windows_reg_steam_path(reg_stdout);
    assert_eq!(parsed_reg.as_deref(), Some(Path::new("D:/Games/Steam")));
    assert_eq!(
        parse_windows_reg_steam_path("ERROR: unable to find key"),
        None
    );

    let win_candidates = steam_vdf_candidates_for("windows", &win_env, parsed_reg.as_deref());
    assert_eq!(
        win_candidates,
        vec![
            PathBuf::from(r"C:\Program Files (x86)")
                .join("Steam")
                .join("config")
                .join("loginusers.vdf"),
            PathBuf::from(r"C:\Program Files")
                .join("Steam")
                .join("config")
                .join("loginusers.vdf"),
            PathBuf::from(r"C:\Users\Player\AppData\Local")
                .join("Steam")
                .join("config")
                .join("loginusers.vdf"),
            PathBuf::from("D:/Games/Steam")
                .join("config")
                .join("loginusers.vdf"),
        ]
    );

    let tmp_root = std::env::temp_dir().join(format!("ts_win_vdf_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_root);
    let custom_steam = tmp_root.join("CustomSteam");
    std::fs::create_dir_all(custom_steam.join("config")).unwrap();
    std::fs::write(
        custom_steam.join("config").join("loginusers.vdf"),
        r#""users" { "76561198061460213" { "MostRecent" "1" } }"#,
    )
    .unwrap();
    let vdf_env = PlatformEnv {
        program_files_x86: Some(tmp_root.join("MissingProgramFilesX86")),
        ..PlatformEnv::default()
    };
    let candidates = steam_vdf_candidates_for("windows", &vdf_env, Some(&custom_steam));
    assert_eq!(
        detect_steam_vdf_in_candidates(&candidates),
        Some(101_194_485)
    );
    let _ = std::fs::remove_dir_all(&tmp_root);

    // 4. Shared curl argument builder unifies OpenDota GET & STRATZ POST invocations.
    assert_eq!(
        build_curl_args("https://api.opendota.com/api/heroStats", &[]),
        vec![
            "-fsSL",
            "--max-time",
            "6",
            "https://api.opendota.com/api/heroStats"
        ]
    );
    assert_eq!(
        build_curl_args(
            "https://api.stratz.com/graphql",
            &["-H", "Content-Type: application/json", "-d", "{}"]
        ),
        vec![
            "-fsSL",
            "--max-time",
            "6",
            "-H",
            "Content-Type: application/json",
            "-d",
            "{}",
            "https://api.stratz.com/graphql",
        ]
    );
}

#[test]
fn windows_steam_path_decoder_rejects_oem_lossy_bytes_and_preserves_utf8_unicode() {
    use crate::platform::{
        build_windows_steam_path_powershell_args, decode_windows_steam_path_utf8,
        parse_windows_reg_steam_path_bytes,
    };
    use crate::vision::resolve_windows_system32_exe;
    use std::path::{Path, PathBuf};

    assert_eq!(
        resolve_windows_system32_exe(
            Some(r"D:\WinOS"),
            None,
            r"WindowsPowerShell\v1.0\powershell.exe"
        ),
        PathBuf::from(r"D:\WinOS")
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe")
    );
    assert_eq!(
        resolve_windows_system32_exe(None, Some(r"E:\Windows"), "reg.exe"),
        PathBuf::from(r"E:\Windows")
            .join("System32")
            .join("reg.exe")
    );

    let args = build_windows_steam_path_powershell_args(r"HKEY_CURRENT_USER\Software\Valve\Steam");
    assert_eq!(args[0], "-NoProfile");
    assert_eq!(args[1], "-NonInteractive");
    assert_eq!(args[2], "-Command");
    assert!(
        args[3].contains("UTF8Encoding")
            && args[3].contains("OutputEncoding")
            && args[3].contains(r"HKEY_CURRENT_USER\Software\Valve\Steam")
            && args[3].contains("SteamPath"),
        "PowerShell SteamPath query must enforce UTF-8 output encoding: {}",
        args[3]
    );

    let custom_args =
        build_windows_steam_path_powershell_args(r"HKEY_CURRENT_USER\Software\TrueSight'sTest");
    assert!(
        custom_args[3].contains(r"Registry::HKEY_CURRENT_USER\Software\TrueSight''sTest"),
        "Parameterized registry key must single-quote escape safely: {}",
        custom_args[3]
    );

    // Valid UTF-8 non-ASCII Steam paths (Latin accents, CJK, quotes/newlines) decode losslessly.
    assert_eq!(
        decode_windows_steam_path_utf8(" \"C:\\Juegos\\Estación\\Steam\" \r\n".as_bytes())
            .as_deref(),
        Some(Path::new(r"C:\Juegos\Estación\Steam"))
    );
    assert_eq!(
        decode_windows_steam_path_utf8("D:\\ゲーム\\Steam".as_bytes()).as_deref(),
        Some(Path::new(r"D:\ゲーム\Steam"))
    );
    assert_eq!(decode_windows_steam_path_utf8(b"  \r\n "), None);

    // Raw OEM/CP1252 byte 0xF3 ('ó' in Estación) must NEVER be lossily turned into U+FFFD.
    let oem_raw_bytes = b"C:\\Juegos\\Estaci\xf3n\\Steam";
    assert_eq!(decode_windows_steam_path_utf8(oem_raw_bytes), None);
    assert_eq!(
        decode_windows_steam_path_utf8("C:\\Juegos\\Estaci\u{FFFD}n\\Steam".as_bytes()),
        None
    );

    let oem_reg_bytes =
        b"\r\nHKEY_CURRENT_USER\\Software\\Valve\\Steam\r\n    SteamPath    REG_SZ    C:\\Juegos\\Estaci\xf3n\\Steam\r\n";
    assert_eq!(parse_windows_reg_steam_path_bytes(oem_reg_bytes), None);

    let utf8_reg_bytes =
        "\r\nHKEY_CURRENT_USER\\Software\\Valve\\Steam\r\n    SteamPath    REG_SZ    C:\\Juegos\\Estación\\Steam\r\n"
            .as_bytes();
    assert_eq!(
        parse_windows_reg_steam_path_bytes(utf8_reg_bytes).as_deref(),
        Some(Path::new(r"C:\Juegos\Estación\Steam"))
    );
}

#[cfg(target_os = "windows")]
#[test]
fn windows_native_powershell_utf8_roundtrip_preserves_non_ascii_steampath() {
    use crate::platform::{configure_background_command, query_windows_steam_path_at};
    use crate::vision::resolve_windows_system32_exe;
    use std::path::Path;
    use std::process::Command;

    struct RegCleanup {
        ps_exe: std::path::PathBuf,
        registry_path: String,
    }
    impl Drop for RegCleanup {
        fn drop(&mut self) {
            let escaped = self.registry_path.replace('\'', "''");
            let script = format!(
                "Remove-Item -LiteralPath '{escaped}' -Recurse -Force -ErrorAction SilentlyContinue"
            );
            let mut cmd = Command::new(&self.ps_exe);
            configure_background_command(&mut cmd);
            let _ = cmd
                .args(["-NoProfile", "-NonInteractive", "-Command", &script])
                .output();
        }
    }

    let sys_root = std::env::var("SystemRoot").ok();
    let windir = std::env::var("WINDIR").ok();
    let ps_exe = resolve_windows_system32_exe(
        sys_root.as_deref(),
        windir.as_deref(),
        r"WindowsPowerShell\v1.0\powershell.exe",
    );

    let full_key = format!(
        r"HKEY_CURRENT_USER\Software\TrueSightDotaTest_{}",
        std::process::id()
    );
    let registry_path = format!(r"Registry::{full_key}");
    let _guard = RegCleanup {
        ps_exe: ps_exe.clone(),
        registry_path: registry_path.clone(),
    };

    let expected_path = "C:\\Juegos\\Estación\\Steam_日本語";
    let setup_script = format!(
        "New-Item -Path '{rp}' -Force | Out-Null; Set-ItemProperty -LiteralPath '{rp}' -Name 'SteamPath' -Value '{val}'",
        rp = registry_path.replace('\'', "''"),
        val = expected_path.replace('\'', "''"),
    );
    let mut setup_cmd = Command::new(&ps_exe);
    configure_background_command(&mut setup_cmd);
    let setup_out = setup_cmd
        .args(["-NoProfile", "-NonInteractive", "-Command", &setup_script])
        .output()
        .expect("system PowerShell must create disposable HKCU test key");
    assert!(
        setup_out.status.success(),
        "failed creating disposable test registry key: {:?}",
        setup_out
    );

    assert_eq!(
        query_windows_steam_path_at(&full_key).as_deref(),
        Some(Path::new(expected_path))
    );
}
