//! X11 capture: window geometry, occlusion and ImageMagick arguments.

#[test]
fn vision_x11_import_args_include_silent_flag_to_prevent_xbell() {
    use crate::vision::build_x11_import_args;

    let args = build_x11_import_args("0x620013d");
    assert!(
        args.contains(&"-silent"),
        "ImageMagick import args must pass -silent to suppress XBell: {args:?}"
    );
    assert_eq!(
        args,
        [
            "-silent",
            "-window",
            "0x620013d",
            "-depth",
            "8",
            "-crop",
            "100%x8%+0+0",
            "ppm:-"
        ]
    );
}

#[test]
fn vision_x11_checks_topbar_geometry_occlusion_on_first_and_cached_captures() {
    use crate::vision::{
        X11WindowGeometry, evaluate_x11_window_visibility_with, is_dota2_xprop_output,
        resolve_window_geometry_with, select_visible_dota_window_with, top_bar_intersects_window,
    };

    let win = |x, y, width, height| X11WindowGeometry {
        x,
        y,
        width,
        height,
        viewable: true,
    };

    // 1. is_dota2_xprop_output rejects ICCCM Iconic / Withdrawn states while keeping Normal & omitted WM_STATE.
    assert!(!is_dota2_xprop_output(
        "WM_CLASS(STRING) = \"dota2\", \"dota2\"\nWM_STATE(WM_STATE):\n\t\twindow state: Iconic\n\t\ticon window: 0x0\n"
    ));
    assert!(!is_dota2_xprop_output(
        "WM_CLASS(STRING) = \"dota2\", \"dota2\"\nWM_STATE(WM_STATE):\n\t\twindow state: Withdrawn\n\t\ticon window: 0x0\n"
    ));
    assert!(is_dota2_xprop_output(
        "WM_CLASS(STRING) = \"dota2\", \"dota2\"\nWM_STATE(WM_STATE):\n\t\twindow state: Normal\n\t\ticon window: 0x0\n_NET_WM_STATE(ATOM) = _NET_WM_STATE_FULLSCREEN\n"
    ));

    let root_windowed = "_NET_CURRENT_DESKTOP(CARDINAL) = 0\n_NET_CLIENT_LIST_STACKING(WINDOW): window id # 0x5a00004, 0x0660013d, 0x7200010\n";
    let dota_visible = "WM_CLASS(STRING) = \"dota2\", \"dota2\"\nWM_STATE(WM_STATE):\n\t\twindow state: Normal\n_NET_WM_STATE(ATOM) = _NET_WM_STATE_FULLSCREEN\n_NET_WM_DESKTOP(CARDINAL) = 0\n";
    let dota_windowed_geom = win(100, 100, 1280, 720);

    // 2. Hidden / Iconic / Unmapped Dota 2 window returns invisible (false).
    let dota_hidden = "WM_CLASS(STRING) = \"dota2\", \"dota2\"\n_NET_WM_STATE(ATOM) = _NET_WM_STATE_HIDDEN\n_NET_WM_DESKTOP(CARDINAL) = 0\n";
    assert!(!evaluate_x11_window_visibility_with(
        "0x660013d",
        root_windowed,
        dota_hidden,
        |_| None,
        |_| Some(dota_windowed_geom),
    ));

    let dota_iconic = "WM_CLASS(STRING) = \"dota2\", \"dota2\"\nWM_STATE(WM_STATE):\n\t\twindow state: Iconic\n_NET_WM_DESKTOP(CARDINAL) = 0\n";
    assert!(!evaluate_x11_window_visibility_with(
        "0x660013d",
        root_windowed,
        dota_iconic,
        |_| None,
        |_| Some(dota_windowed_geom),
    ));

    assert!(!evaluate_x11_window_visibility_with(
        "0x660013d",
        root_windowed,
        dota_visible,
        |_| None,
        |wid| {
            (wid == "0x660013d").then_some(X11WindowGeometry {
                viewable: false,
                ..dota_windowed_geom
            })
        },
    ));

    // 3. Desktop mismatch hides cached window; sticky (0xFFFFFFFF / 4294967295) stays visible.
    let root_clean_stack = "_NET_CURRENT_DESKTOP(CARDINAL) = 0\n_NET_CLIENT_LIST_STACKING(WINDOW): window id # 0x5a00004, 0x660013d\n";
    let dota_other_desktop =
        "WM_CLASS(STRING) = \"dota2\", \"dota2\"\n_NET_WM_DESKTOP(CARDINAL) = 1\n";
    assert!(!evaluate_x11_window_visibility_with(
        "0x660013d",
        root_clean_stack,
        dota_other_desktop,
        |_| None,
        |_| Some(dota_windowed_geom),
    ));
    let dota_sticky =
        "WM_CLASS(STRING) = \"dota2\", \"dota2\"\n_NET_WM_DESKTOP(CARDINAL) = 4294967295\n";
    assert!(evaluate_x11_window_visibility_with(
        "0x660013d",
        root_clean_stack,
        dota_sticky,
        |_| None,
        |_| Some(dota_windowed_geom),
    ));

    // 4. First capture in windowed mode (1280x720 at 100,100 on 1920px display):
    // top bar spans [100, 1380) x [100, 158). Must NOT skip stacking checks when desk_w > fw.
    let root_windowed_with_geom = "_NET_CURRENT_DESKTOP(CARDINAL) = 0\n_NET_DESKTOP_GEOMETRY(CARDINAL) = 1920, 1080\n_NET_CLIENT_LIST_STACKING(WINDOW): window id # 0x5a00004, 0x0660013d, 0x7200010\n";
    let firefox_visible = "WM_CLASS(STRING) = \"Navigator\", \"firefox\"\nWM_STATE(WM_STATE):\n\t\twindow state: Normal\n_NET_WM_DESKTOP(CARDINAL) = 0\n";
    let candidates = vec!["0x7200010".to_string(), "0x0660013d".to_string()];

    // Higher-stacked firefox overlapping top bar blocks first discovery capture!
    assert_eq!(
        select_visible_dota_window_with(
            root_windowed_with_geom,
            &candidates,
            |wid| match wid {
                "0x0660013d" => Some(dota_visible.to_string()),
                "0x7200010" => Some(firefox_visible.to_string()),
                _ => None,
            },
            |wid| match wid {
                "0x0660013d" => Some(dota_windowed_geom),
                "0x7200010" => Some(win(150, 80, 500, 400)),
                _ => None,
            },
        ),
        None
    );

    // Higher-stacked firefox positioned below Dota's top bar (y=260 > 158) allows first capture!
    assert_eq!(
        select_visible_dota_window_with(
            root_windowed_with_geom,
            &candidates,
            |wid| match wid {
                "0x0660013d" => Some(dota_visible.to_string()),
                "0x7200010" => Some(firefox_visible.to_string()),
                _ => None,
            },
            |wid| match wid {
                "0x0660013d" => Some(dota_windowed_geom),
                "0x7200010" => Some(win(150, 260, 500, 400)),
                _ => None,
            },
        ),
        Some("0x0660013d".to_string())
    );

    // 5. Cached revalidation in windowed mode: covered directly AND covered only via WM titlebar (_NET_FRAME_EXTENTS).
    assert!(!evaluate_x11_window_visibility_with(
        "0x660013d",
        root_windowed_with_geom,
        dota_visible,
        |wid| (wid == "0x7200010").then(|| firefox_visible.to_string()),
        |wid| match wid {
            "0x660013d" => Some(dota_windowed_geom),
            "0x7200010" => Some(win(150, 80, 500, 400)),
            _ => None,
        },
    ));

    let firefox_with_titlebar = "WM_CLASS(STRING) = \"Navigator\", \"firefox\"\nWM_STATE(WM_STATE):\n\t\twindow state: Normal\n_NET_WM_DESKTOP(CARDINAL) = 0\n_NET_FRAME_EXTENTS(CARDINAL) = 0, 0, 32, 0\n";
    // Client rect y=162 is below top bar [100, 158), but 32px top frame extent pulls it to y=130..162.
    assert!(top_bar_intersects_window(
        dota_windowed_geom,
        win(150, 162, 500, 400),
        [0, 0, 32, 0]
    ));
    assert!(!evaluate_x11_window_visibility_with(
        "0x660013d",
        root_windowed_with_geom,
        dota_visible,
        |wid| (wid == "0x7200010").then(|| firefox_with_titlebar.to_string()),
        |wid| match wid {
            "0x660013d" => Some(dota_windowed_geom),
            "0x7200010" => Some(win(150, 162, 500, 400)),
            _ => None,
        },
    ));

    // 6. Non-overlapping visible window on another monitor stays visible on BOTH first & cached captures.
    let root_multi = "_NET_CURRENT_DESKTOP(CARDINAL) = 0\n_NET_DESKTOP_GEOMETRY(CARDINAL) = 4000, 2560\n_NET_CLIENT_LIST_STACKING(WINDOW): window id # 0x5a00004, 0x0660013d, 0x7200010\n";
    let dota_mon2 = win(1440, 560, 2560, 1440);
    let firefox_mon1 = win(0, 0, 1440, 1080);
    assert!(!top_bar_intersects_window(
        dota_mon2,
        firefox_mon1,
        [0, 0, 0, 0]
    ));
    assert!(evaluate_x11_window_visibility_with(
        "0x660013d",
        root_multi,
        dota_visible,
        |wid| (wid == "0x7200010").then(|| firefox_visible.to_string()),
        |wid| match wid {
            "0x660013d" => Some(dota_mon2),
            "0x7200010" => Some(firefox_mon1),
            _ => None,
        },
    ));
    assert_eq!(
        select_visible_dota_window_with(
            root_multi,
            &candidates,
            |wid| match wid {
                "0x0660013d" => Some(dota_visible.to_string()),
                "0x7200010" => Some(firefox_visible.to_string()),
                _ => None,
            },
            |wid| match wid {
                "0x0660013d" => Some(dota_mon2),
                "0x7200010" => Some(firefox_mon1),
                _ => None,
            },
        ),
        Some("0x0660013d".to_string())
    );

    // 7. Occlusion exceptions even when geometry overlaps top bar:
    // truesight-dota overlay, hidden windows, iconic windows, unmapped windows, or other-desktop windows.
    let truesight_win = "WM_CLASS(STRING) = \"truesight-dota\", \"truesight-dota\"\nWM_STATE(WM_STATE):\n\t\twindow state: Normal\n_NET_WM_DESKTOP(CARDINAL) = 0\n";
    let firefox_hidden = "WM_CLASS(STRING) = \"Navigator\", \"firefox\"\n_NET_WM_STATE(ATOM) = _NET_WM_STATE_HIDDEN\n_NET_WM_DESKTOP(CARDINAL) = 0\n";
    let firefox_other_desk = "WM_CLASS(STRING) = \"Navigator\", \"firefox\"\nWM_STATE(WM_STATE):\n\t\twindow state: Normal\n_NET_WM_DESKTOP(CARDINAL) = 2\n";
    for (label, props, geom) in [
        ("truesight-dota", truesight_win, win(100, 80, 500, 400)),
        ("hidden", firefox_hidden, win(100, 80, 500, 400)),
        ("other-desktop", firefox_other_desk, win(100, 80, 500, 400)),
        (
            "unmapped",
            firefox_visible,
            X11WindowGeometry {
                viewable: false,
                ..win(100, 80, 500, 400)
            },
        ),
    ] {
        assert!(
            evaluate_x11_window_visibility_with(
                "0x660013d",
                root_windowed_with_geom,
                dota_visible,
                |wid| (wid == "0x7200010").then(|| props.to_string()),
                |wid| match wid {
                    "0x660013d" => Some(dota_windowed_geom),
                    "0x7200010" => Some(geom),
                    _ => None,
                },
            ),
            "Non-occluding case {label} must keep capture visible"
        );
    }

    // 8. Per-query geometry fallback + fail-closed policy when occlusion is unverifiable:
    let mut fallback_hits = 0_usize;
    let resolved_primary = resolve_window_geometry_with(
        "0x660013d",
        |_| Some(dota_windowed_geom),
        |_| {
            fallback_hits += 1;
            Some(win(0, 0, 100, 100))
        },
    );
    assert_eq!(resolved_primary, Some(dota_windowed_geom));
    assert_eq!(
        fallback_hits, 0,
        "Fallback must not run when primary succeeds"
    );

    // Primary returns None -> fallback rescues non-overlapping window on monitor 1 (capture allowed).
    assert!(evaluate_x11_window_visibility_with(
        "0x660013d",
        root_multi,
        dota_visible,
        |wid| (wid == "0x7200010").then(|| firefox_visible.to_string()),
        |wid| {
            resolve_window_geometry_with(
                wid,
                |id| (id == "0x0660013d" || id == "0x660013d").then_some(dota_mon2),
                |id| (id == "0x7200010").then_some(firefox_mon1),
            )
        },
    ));
    // Primary returns None -> fallback detects top-bar overlap (capture blocked).
    assert!(!evaluate_x11_window_visibility_with(
        "0x660013d",
        root_windowed_with_geom,
        dota_visible,
        |wid| (wid == "0x7200010").then(|| firefox_visible.to_string()),
        |wid| {
            resolve_window_geometry_with(
                wid,
                |id| (id == "0x0660013d" || id == "0x660013d").then_some(dota_windowed_geom),
                |id| (id == "0x7200010").then_some(win(150, 80, 500, 400)),
            )
        },
    ));

    // When visible non-truesight same-desktop window is stacked above Dota 2 and geometry fails:
    // fail closed (both dota_geom = None and other_geom = None).
    assert!(!evaluate_x11_window_visibility_with(
        "0x660013d",
        root_windowed_with_geom,
        dota_visible,
        |wid| (wid == "0x7200010").then(|| firefox_visible.to_string()),
        |_| None,
    ));
    assert_eq!(
        select_visible_dota_window_with(
            root_windowed_with_geom,
            &candidates,
            |wid| match wid {
                "0x0660013d" => Some(dota_visible.to_string()),
                "0x7200010" => Some(firefox_visible.to_string()),
                _ => None,
            },
            |_| None,
        ),
        None
    );
    assert!(!evaluate_x11_window_visibility_with(
        "0x660013d",
        root_windowed_with_geom,
        dota_visible,
        |wid| (wid == "0x7200010").then(|| firefox_visible.to_string()),
        |wid| (wid == "0x0660013d" || wid == "0x660013d").then_some(dota_windowed_geom),
    ));
    assert_eq!(
        select_visible_dota_window_with(
            root_windowed_with_geom,
            &candidates,
            |wid| match wid {
                "0x0660013d" => Some(dota_visible.to_string()),
                "0x7200010" => Some(firefox_visible.to_string()),
                _ => None,
            },
            |wid| (wid == "0x0660013d" || wid == "0x660013d").then_some(dota_windowed_geom),
        ),
        None
    );

    // Without any visible non-truesight same-desktop window stacked above Dota 2, missing geometry stays open.
    assert!(evaluate_x11_window_visibility_with(
        "0x660013d",
        root_clean_stack,
        dota_visible,
        |_| None,
        |_| None,
    ));
    assert_eq!(
        select_visible_dota_window_with(
            root_clean_stack,
            &["0x0660013d".to_string()],
            |wid| (wid == "0x0660013d").then(|| dota_visible.to_string()),
            |_| None,
        ),
        Some("0x0660013d".to_string())
    );
    for (label, above_props) in [
        ("truesight-above", truesight_win),
        ("hidden-above", firefox_hidden),
        ("other-desktop-above", firefox_other_desk),
    ] {
        assert!(
            evaluate_x11_window_visibility_with(
                "0x660013d",
                root_windowed_with_geom,
                dota_visible,
                |wid| (wid == "0x7200010").then(|| above_props.to_string()),
                |_| None,
            ),
            "No visible non-truesight occluder above ({label}) must remain visible when geometry is None"
        );
    }
}

#[test]
fn vision_x11_wire_geometry_and_parsers() {
    use crate::vision::{
        X11LocalDisplay, X11WindowGeometry, parse_x11_local_display, parse_xauth_cookie_for_local,
        parse_xprop_frame_extents, parse_xwininfo_geometry,
    };

    assert_eq!(
        parse_x11_local_display(":0"),
        Some(X11LocalDisplay {
            path: "/tmp/.X11-unix/X0".to_string(),
            display_num: "0".to_string(),
        })
    );
    assert_eq!(
        parse_x11_local_display(":0.0"),
        Some(X11LocalDisplay {
            path: "/tmp/.X11-unix/X0".to_string(),
            display_num: "0".to_string(),
        })
    );
    assert_eq!(
        parse_x11_local_display("unix:1.0"),
        Some(X11LocalDisplay {
            path: "/tmp/.X11-unix/X1".to_string(),
            display_num: "1".to_string(),
        })
    );
    for remote in ["127.0.0.1:10.2", "localhost:0", "192.168.1.10:0", "[::1]:0"] {
        assert_eq!(
            parse_x11_local_display(remote),
            None,
            "TCP display {remote} must be rejected by local X11 wire client"
        );
    }

    assert_eq!(
        parse_xprop_frame_extents("_NET_FRAME_EXTENTS(CARDINAL) = 4, 4, 32, 4\n"),
        [4, 4, 32, 4]
    );
    assert_eq!(
        parse_xprop_frame_extents("_NET_FRAME_EXTENTS:  not found.\n"),
        [0, 0, 0, 0]
    );

    assert_eq!(
        parse_xwininfo_geometry(
            "xwininfo: Window id: 0x660013d \"Dota 2\"\n  Absolute upper-left X:  1440\n  Absolute upper-left Y:  560\n  Width: 2560\n  Height: 1440\n  Map State: IsViewable\n"
        ),
        Some(X11WindowGeometry {
            x: 1440,
            y: 560,
            width: 2560,
            height: 1440,
            viewable: true,
        })
    );

    // Big-endian Xauthority endpoint binding tests:
    // Reject TCP FamilyInternet (0), FamilyInternet6 (6), wrong local host, wrong display, or missing local hostname.
    let push_entry =
        |buf: &mut Vec<u8>, fam: u16, addr: &[u8], num: &[u8], name: &[u8], data: &[u8]| {
            buf.extend_from_slice(&fam.to_be_bytes());
            for slice in [addr, num, name, data] {
                buf.extend_from_slice(&(slice.len() as u16).to_be_bytes());
                buf.extend_from_slice(slice);
            }
        };

    let mut unrelated = Vec::new();
    push_entry(
        &mut unrelated,
        0, // FamilyInternet
        &[127, 0, 0, 1],
        b"0",
        b"MIT-MAGIC-COOKIE-1",
        &[9; 16],
    );
    push_entry(
        &mut unrelated,
        6, // FamilyInternet6
        &[0; 16],
        b"0",
        b"MIT-MAGIC-COOKIE-1",
        &[8; 16],
    );
    push_entry(
        &mut unrelated,
        256, // FamilyLocal other host
        b"otherhost",
        b"0",
        b"MIT-MAGIC-COOKIE-1",
        &[1; 16],
    );
    push_entry(
        &mut unrelated,
        256, // FamilyLocal right host, wrong display
        b"master",
        b"1",
        b"MIT-MAGIC-COOKIE-1",
        &[2; 16],
    );
    assert_eq!(
        parse_xauth_cookie_for_local(&unrelated, "0", Some("master")),
        None,
        "Unrelated FamilyInternet/otherhost/wrong-display entries must not fall back"
    );
    assert_eq!(
        parse_xauth_cookie_for_local(&unrelated, "1", None),
        None,
        "FamilyLocal entry must not match when local hostname is unknown"
    );

    let mut matched_local = unrelated.clone();
    push_entry(
        &mut matched_local,
        256,
        b"master",
        b"0",
        b"MIT-MAGIC-COOKIE-1",
        &[7; 16],
    );
    assert_eq!(
        parse_xauth_cookie_for_local(&matched_local, "0", Some("master")),
        Some((b"MIT-MAGIC-COOKIE-1".to_vec(), vec![7; 16]))
    );

    let mut wild_only = unrelated;
    push_entry(
        &mut wild_only,
        65535, // FamilyWild
        b"",
        b"0",
        b"MIT-MAGIC-COOKIE-1",
        &[5; 16],
    );
    assert_eq!(
        parse_xauth_cookie_for_local(&wild_only, "0", None),
        Some((b"MIT-MAGIC-COOKIE-1".to_vec(), vec![5; 16]))
    );
    assert_eq!(
        parse_xauth_cookie_for_local(&[0, 1, 0, 5], "0", Some("master")),
        None
    );

    #[cfg(target_os = "linux")]
    {
        use crate::vision::X11GeometryClient;
        use std::io::{Read, Write};
        use std::os::unix::net::UnixStream;
        use std::thread;

        let (client_sock, mut server_sock) = UnixStream::pair().expect("UnixStream pair must work");
        let server = thread::spawn(move || {
            let mut setup_hdr = [0_u8; 12];
            server_sock.read_exact(&mut setup_hdr).unwrap();
            assert_eq!(setup_hdr[0], b'l');
            let nlen = u16::from_le_bytes([setup_hdr[6], setup_hdr[7]]) as usize;
            let dlen = u16::from_le_bytes([setup_hdr[8], setup_hdr[9]]) as usize;
            let pad = |n: usize| (n + 3) & !3;
            let mut auth_buf = vec![0_u8; pad(nlen) + pad(dlen)];
            server_sock.read_exact(&mut auth_buf).unwrap();
            assert_eq!(&auth_buf[..nlen], b"MIT-MAGIC-COOKIE-1");

            // Setup success reply (8 bytes header + 0 additional words).
            server_sock.write_all(&[1, 0, 11, 0, 0, 0, 0, 0]).unwrap();

            // Req 1: GetGeometry -> inject 32-byte MappingNotify event (type 34) first, then reply.
            let mut req1 = [0_u8; 8];
            server_sock.read_exact(&mut req1).unwrap();
            assert_eq!(req1[0], 14);
            let mut event = [0_u8; 32];
            event[0] = 34;
            server_sock.write_all(&event).unwrap();

            let mut r1 = [0_u8; 32];
            r1[0] = 1;
            r1[2..4].copy_from_slice(&1_u16.to_le_bytes());
            r1[8..12].copy_from_slice(&0x39c_u32.to_le_bytes());
            r1[16..18].copy_from_slice(&1280_u16.to_le_bytes());
            r1[18..20].copy_from_slice(&720_u16.to_le_bytes());
            server_sock.write_all(&r1).unwrap();

            // Req 2: TranslateCoordinates
            let mut req2 = [0_u8; 16];
            server_sock.read_exact(&mut req2).unwrap();
            assert_eq!(req2[0], 40);
            let mut r2 = [0_u8; 32];
            r2[0] = 1;
            r2[1] = 1; // same_screen
            r2[2..4].copy_from_slice(&2_u16.to_le_bytes());
            r2[12..14].copy_from_slice(&(-120_i16).to_le_bytes());
            r2[14..16].copy_from_slice(&45_i16.to_le_bytes());
            server_sock.write_all(&r2).unwrap();

            // Req 3: GetWindowAttributes (3 extra 4-byte words = 12 bytes)
            let mut req3 = [0_u8; 8];
            server_sock.read_exact(&mut req3).unwrap();
            assert_eq!(req3[0], 3);
            let mut r3 = [0_u8; 44];
            r3[0] = 1;
            r3[2..4].copy_from_slice(&3_u16.to_le_bytes());
            r3[4..8].copy_from_slice(&3_u32.to_le_bytes());
            r3[26] = 2; // IsViewable
            server_sock.write_all(&r3).unwrap();

            // Second window query receives X11 error packet (type 0) -> None.
            let mut req4 = [0_u8; 8];
            server_sock.read_exact(&mut req4).unwrap();
            let mut err = [0_u8; 32];
            err[0] = 0;
            err[1] = 3; // BadWindow
            err[2..4].copy_from_slice(&4_u16.to_le_bytes());
            server_sock.write_all(&err).unwrap();
        });

        let mut client =
            X11GeometryClient::connect_stream(client_sock, b"MIT-MAGIC-COOKIE-1", &[7; 16])
                .expect("handshake over UnixStream must succeed");
        assert_eq!(
            client.query_window_geometry(0x660013d),
            Some(X11WindowGeometry {
                x: -120,
                y: 45,
                width: 1280,
                height: 720,
                viewable: true,
            })
        );
        assert_eq!(client.query_window_geometry(0xdead), None);
        server.join().unwrap();
    }
}

#[test]
fn compute_top_bar_capture_strip_rect_matches_window_offset_and_top_8_percent() {
    use crate::vision::compute_top_bar_capture_strip_rect;

    assert_eq!(compute_top_bar_capture_strip_rect(0, 0, 0, 1080), None);
    assert_eq!(compute_top_bar_capture_strip_rect(0, 0, 1920, 0), None);
    assert_eq!(
        compute_top_bar_capture_strip_rect(200, 180, 1600, 900),
        Some((200.0, 180.0, 1600.0, 72.0))
    );
    assert_eq!(
        compute_top_bar_capture_strip_rect(-1920, 0, 1920, 1080),
        Some((-1920.0, 0.0, 1920.0, 87.0))
    );
}

#[test]
fn parse_xrandr_listmonitors_handles_heterogeneous_and_negative_offsets() {
    use crate::vision::parse_xrandr_listmonitors;

    let sample = "\
Monitors: 3
 0: +*DP-1 1920/510x1080/290+0+0  DP-1
 1: +HDMI-1 1280/340x720/190+1920+0  HDMI-1
 2: +DP-2 1920/527x1080/296-1920+120  DP-2
";
    assert_eq!(
        parse_xrandr_listmonitors(sample),
        vec![
            (0.0, 0.0, 1920.0, 1080.0),
            (1920.0, 0.0, 1280.0, 720.0),
            (-1920.0, 120.0, 1920.0, 1080.0),
        ]
    );
}

#[test]
fn vision_x11_import_runs_imagemagick_single_threaded() {
    use crate::vision::build_x11_import_command;

    // OpenMP worker threads spin-wait inside every short-lived `import` (#119); one thread is
    // enough for an 8%-height top-bar crop.
    let cmd = build_x11_import_command("0x620013d");
    let envs: Vec<(String, Option<String>)> = cmd
        .get_envs()
        .map(|(k, v)| {
            (
                k.to_string_lossy().into_owned(),
                v.map(|v| v.to_string_lossy().into_owned()),
            )
        })
        .collect();
    for key in ["MAGICK_THREAD_LIMIT", "OMP_NUM_THREADS"] {
        assert!(
            envs.contains(&(key.to_string(), Some("1".to_string()))),
            "{key}=1 must be set on the import command: {envs:?}"
        );
    }
    assert_eq!(cmd.get_program(), "import");
    let args: Vec<_> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(args, build_x11_import_args_owned("0x620013d"));
}

fn build_x11_import_args_owned(wid: &str) -> Vec<String> {
    crate::vision::build_x11_import_args(wid)
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}
