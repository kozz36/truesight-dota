//! Installers and entry points of the packaged application.

#[cfg(unix)]
#[test]
fn linux_install_desktop_prefers_sibling_binary_and_escapes_ampersand_and_spaces() {
    use std::os::unix::fs::PermissionsExt;

    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root");

    let base_tmp = std::env::temp_dir().join(format!(
        "ts_desktop_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let extract_dir = base_tmp.join("TrueSight & Dota");
    let fake_home = base_tmp.join("home");
    let fake_xdg = base_tmp.join("xdg_data");
    std::fs::create_dir_all(&extract_dir).unwrap();
    std::fs::create_dir_all(&fake_home).unwrap();
    std::fs::create_dir_all(&fake_xdg).unwrap();

    for (src_rel, dst_name) in [
        ("packaging/linux/install-desktop.sh", "install-desktop.sh"),
        (
            "packaging/linux/truesight-dota.desktop",
            "truesight-dota.desktop",
        ),
        ("packaging/icons/truesight-dota.png", "truesight-dota.png"),
    ] {
        std::fs::copy(repo_root.join(src_rel), extract_dir.join(dst_name)).unwrap();
    }
    let script_path = extract_dir.join("install-desktop.sh");
    std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o755)).unwrap();

    let sibling_bin = extract_dir.join("truesight-dota");
    std::fs::write(&sibling_bin, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&sibling_bin, std::fs::Permissions::from_mode(0o755)).unwrap();

    // Run without arguments and without truesight-dota on PATH: must resolve sibling binary intact.
    let out = std::process::Command::new(&script_path)
        .env("HOME", &fake_home)
        .env("XDG_DATA_HOME", &fake_xdg)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .expect("run install-desktop.sh");
    assert!(
        out.status.success(),
        "install-desktop.sh failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let desktop_path = fake_xdg.join("applications/truesight-dota.desktop");
    let desktop_content = std::fs::read_to_string(&desktop_path).unwrap();
    let expected_sibling = format!("Exec=\"{}\"", sibling_bin.display());
    assert!(
        desktop_content.lines().any(|l| l == expected_sibling),
        "Expected exact line `{expected_sibling}`, got:\n{desktop_content}"
    );
    assert!(
        fake_xdg
            .join("icons/hicolor/128x128/apps/truesight-dota.png")
            .exists()
    );

    // Explicit argument with spaces, `&`, literal `\`, `"`, `$`, and `%` must satisfy both
    // the Desktop Entry `string` escaping layer and `Exec` double-quoted escaping rules.
    let tricky_arg = extract_dir.join(r#"ts\dir & "$100%"#);
    std::fs::write(&tricky_arg, "#!/bin/sh\nexit 0\n").unwrap();
    let out2 = std::process::Command::new(&script_path)
        .arg(&tricky_arg)
        .env("HOME", &fake_home)
        .env("XDG_DATA_HOME", &fake_xdg)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .expect("run install-desktop.sh with explicit tricky path");
    assert!(
        out2.status.success(),
        "install-desktop.sh tricky path failed: {}",
        String::from_utf8_lossy(&out2.stderr)
    );
    let desktop2 = std::fs::read_to_string(&desktop_path).unwrap();
    let expected_escaped = format!(
        r#"Exec="{}/ts\\\\dir & \\"\\$100%%""#,
        extract_dir.display()
    );
    assert!(
        desktop2.lines().any(|l| l == expected_escaped),
        "Expected escaped line `{expected_escaped}`, got:\n{desktop2}"
    );
    if std::path::Path::new("/usr/bin/desktop-file-validate").exists() {
        let val = std::process::Command::new("/usr/bin/desktop-file-validate")
            .arg(&desktop_path)
            .output()
            .expect("run desktop-file-validate");
        assert!(
            val.status.success(),
            "desktop-file-validate rejected generated .desktop:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&val.stdout),
            String::from_utf8_lossy(&val.stderr)
        );
    }

    // Embedded or trailing newline/CR in target path must fail before modifying existing launcher.
    for (kind, bad_arg) in [
        (
            "embedded_lf",
            format!("{}/bad\npath", extract_dir.display()),
        ),
        ("trailing_lf", "/tmp/app\n".to_string()),
        ("trailing_cr", "/tmp/app\r".to_string()),
    ] {
        let out_bad = std::process::Command::new(&script_path)
            .arg(&bad_arg)
            .env("HOME", &fake_home)
            .env("XDG_DATA_HOME", &fake_xdg)
            .env("PATH", "/usr/bin:/bin")
            .output()
            .expect("run install-desktop.sh with invalid CR/LF path");
        assert!(
            !out_bad.status.success(),
            "install-desktop.sh must reject {kind} in Exec path"
        );
        assert_eq!(
            std::fs::read_to_string(&desktop_path).unwrap(),
            desktop2,
            "Rejected {kind} path must leave existing .desktop file unchanged"
        );
    }

    let _ = std::fs::remove_dir_all(&base_tmp);
}

#[test]
fn windows_packaging_separates_console_cli_and_console_free_gui_entrypoints() {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root");

    let app_toml =
        std::fs::read_to_string(manifest_dir.join("Cargo.toml")).expect("read app Cargo.toml");
    assert!(
        !app_toml.contains("winsafe"),
        "console/GUI entrypoint split must not require winsafe"
    );
    assert!(
        app_toml.contains("name = \"truesight-dota-gui\"")
            && app_toml.contains("src/bin/truesight-dota-gui.rs")
            && app_toml.contains("required-features = [\"gui\"]"),
        "truesight-app Cargo.toml must declare the gui-only truesight-dota-gui binary"
    );

    let main_rs =
        std::fs::read_to_string(manifest_dir.join("src/main.rs")).expect("read src/main.rs");
    assert!(
        !main_rs.contains("windows_subsystem"),
        "truesight-dota CLI/default entrypoint must stay in the Windows console subsystem"
    );
    assert!(
        main_rs.contains("truesight_app::run_app()"),
        "src/main.rs must delegate to shared truesight_app::run_app()"
    );

    let gui_rs = std::fs::read_to_string(manifest_dir.join("src/bin/truesight-dota-gui.rs"))
        .expect("read src/bin/truesight-dota-gui.rs");
    assert!(
        gui_rs.contains("#![cfg_attr(target_os = \"windows\", windows_subsystem = \"windows\")]"),
        "truesight-dota-gui must opt into the Windows GUI subsystem to suppress the console window"
    );
    assert!(
        gui_rs.contains("truesight_app::run_app()"),
        "src/bin/truesight-dota-gui.rs must delegate to shared truesight_app::run_app()"
    );

    let pkg_script =
        std::fs::read_to_string(repo_root.join("packaging/windows/build-release-packages.ps1"))
            .expect("read build-release-packages.ps1");
    assert!(
        pkg_script.contains("truesight-dota-gui.exe"),
        "Windows packaging script must stage truesight-dota-gui.exe alongside truesight-dota.exe"
    );

    let wxs = std::fs::read_to_string(repo_root.join("packaging/windows/Package.wxs"))
        .expect("read Package.wxs");
    assert!(
        wxs.contains("GuiExecutable")
            && wxs.contains("[INSTALLFOLDER]truesight-dota-gui.exe")
            && wxs.contains("LaunchTrueSight"),
        "MSI installer must ship truesight-dota-gui.exe and point the Start Menu shortcut to it"
    );
}
