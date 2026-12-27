//! Overlay position and size across monitors and scales.

use crate::AppSession;

#[test]
fn overlay_geometry_clamps_to_monitor_and_avoids_topbar_capture_strip() {
    let clamped = AppSession::clamp_overlay_geometry(
        crate::session::OverlayGeometry {
            x: -50.0,
            y: 10.0,
            width: 100.0,
            height: 999.0,
            click_through: true,
        },
        1920.0,
        1080.0,
    );
    assert_eq!(clamped.width, 280.0);
    assert_eq!(clamped.height, 720.0);
    assert_eq!(clamped.x, 0.0);
    assert!(
        clamped.y >= 96.0,
        "overlay must stay below top 8% Dota 2 portrait capture strip (y >= 96.0)"
    );
    assert!(clamped.click_through);

    let clamped_far = AppSession::clamp_overlay_geometry(
        crate::session::OverlayGeometry {
            x: 5000.0,
            y: 5000.0,
            width: 400.0,
            height: 240.0,
            click_through: false,
        },
        1920.0,
        1080.0,
    );
    assert_eq!(clamped_far.x, 1520.0);
    assert_eq!(clamped_far.y, 840.0);

    // Persistence in ui_config.toml
    let tmp_dir =
        std::env::temp_dir().join(format!("truesight_test_overlay_cfg_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let cfg_path = tmp_dir.join("config.toml");

    let mgr = truesight_adapters::sync::LocalCacheManager::with_optional_account(
        tmp_dir.join("cache"),
        None,
    );
    let mut session = AppSession::with_cache_and_config(mgr, Some(cfg_path.clone())).unwrap();
    session.set_overlay_geometry(clamped_far);
    session.set_overlay_mode(true);

    let reloaded_mgr = truesight_adapters::sync::LocalCacheManager::with_optional_account(
        tmp_dir.join("cache"),
        None,
    );
    let reloaded = AppSession::with_cache_and_config(reloaded_mgr, Some(cfg_path)).unwrap();
    assert!(reloaded.overlay_mode);
    assert_eq!(reloaded.overlay_geometry, clamped_far);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn overlay_geometry_clamps_against_dynamic_monitor_and_capture_strip() {
    assert_eq!(AppSession::top_bar_capture_bottom_y(1080.0, None), 96.0);
    assert_eq!(AppSession::top_bar_capture_bottom_y(1440.0, None), 116.0);
    assert_eq!(AppSession::top_bar_capture_bottom_y(2160.0, None), 173.0);
    assert_eq!(
        AppSession::top_bar_capture_bottom_y(1440.0, Some((100.0, 200.0, 1280.0, 720.0))),
        258.0
    );

    let clamped_1440 = AppSession::clamp_overlay_geometry(
        crate::session::OverlayGeometry {
            x: 200.0,
            y: 50.0,
            width: 380.0,
            height: 230.0,
            click_through: false,
        },
        2560.0,
        1440.0,
    );
    assert!(
        clamped_1440.y >= 116.0,
        "1440p monitor must clamp overlay below 8% top-bar strip (y >= 116.0), got {}",
        clamped_1440.y
    );

    // Overlapping a custom Dota 2 capture strip pushes overlay below cy + ch.
    let clamped_capture = AppSession::clamp_overlay_geometry_against_capture(
        crate::session::OverlayGeometry {
            x: 150.0,
            y: 210.0,
            width: 380.0,
            height: 230.0,
            click_through: false,
        },
        2560.0,
        1440.0,
        Some((100.0, 200.0, 1280.0, 58.0)),
    );
    assert!(
        clamped_capture.y >= 258.0,
        "overlapping capture strip must push overlay below cy + ch (258.0), got {}",
        clamped_capture.y
    );

    // Non-overlapping horizontal span only clamps against monitor top-bar floor (116.0).
    let clamped_outside = AppSession::clamp_overlay_geometry_against_capture(
        crate::session::OverlayGeometry {
            x: 1500.0,
            y: 120.0,
            width: 380.0,
            height: 230.0,
            click_through: false,
        },
        2560.0,
        1440.0,
        Some((100.0, 200.0, 1280.0, 58.0)),
    );
    assert_eq!(clamped_outside.y, 120.0);
}

#[test]
fn clamp_overlay_geometry_in_monitor_preserves_secondary_monitor_coordinates() {
    let right_monitor = crate::session::MonitorRect::new(1920.0, 0.0, 2560.0, 1440.0);
    let clamped_right = AppSession::clamp_overlay_geometry_in_monitor(
        crate::session::OverlayGeometry {
            x: 2200.0,
            y: 30.0,
            width: 380.0,
            height: 230.0,
            click_through: false,
        },
        right_monitor,
        None,
    );
    assert_eq!(clamped_right.x, 2200.0);
    assert!(
        clamped_right.y >= 116.0,
        "1440p secondary monitor must clamp below 8% top-bar strip (y >= 116.0), got {}",
        clamped_right.y
    );

    let clamped_right_overflow = AppSession::clamp_overlay_geometry_in_monitor(
        crate::session::OverlayGeometry {
            x: 5000.0,
            y: 1600.0,
            width: 380.0,
            height: 230.0,
            click_through: false,
        },
        right_monitor,
        None,
    );
    assert_eq!(clamped_right_overflow.x, 1920.0 + 2560.0 - 380.0);
    assert_eq!(clamped_right_overflow.y, 1440.0 - 230.0);

    let left_monitor = crate::session::MonitorRect::new(-1920.0, 0.0, 1920.0, 1080.0);
    let clamped_left = AppSession::clamp_overlay_geometry_in_monitor(
        crate::session::OverlayGeometry {
            x: -1600.0,
            y: 40.0,
            width: 380.0,
            height: 230.0,
            click_through: true,
        },
        left_monitor,
        None,
    );
    assert_eq!(clamped_left.x, -1600.0);
    assert_eq!(clamped_left.y, 96.0);
    assert!(clamped_left.click_through);
}

#[test]
fn clamp_overlay_geometry_in_monitor_avoids_offset_windowed_dota_capture_strip() {
    let primary_monitor = crate::session::MonitorRect::new(0.0, 0.0, 1920.0, 1080.0);
    // Dota 2 running in an offset window whose top-bar capture strip spans y = 180..252.
    let offset_strip = Some((200.0, 180.0, 1600.0, 72.0));
    let clamped = AppSession::clamp_overlay_geometry_in_monitor(
        crate::session::OverlayGeometry {
            x: 240.0,
            y: 160.0,
            width: 380.0,
            height: 230.0,
            click_through: false,
        },
        primary_monitor,
        offset_strip,
    );
    assert_eq!(clamped.x, 240.0);
    assert_eq!(
        clamped.y, 252.0,
        "overlay overlapping offset capture strip (y=180..252) must be pushed below it to y=252.0"
    );
}

#[test]
fn resolve_monitor_and_optional_clamp_respect_heterogeneous_monitors_and_unavailable_fallback() {
    let mut session = AppSession::new().unwrap();
    session.set_known_monitors(vec![
        crate::session::MonitorRect::new(0.0, 0.0, 1920.0, 1080.0),
        crate::session::MonitorRect::new(1920.0, 0.0, 1280.0, 720.0),
    ]);

    let on_secondary = crate::session::OverlayGeometry {
        x: 2450.0,
        y: 140.0,
        width: 380.0,
        height: 230.0,
        click_through: false,
    };
    let resolved = session.resolve_monitor_for_overlay(on_secondary);
    assert_eq!(
        resolved,
        Some(crate::session::MonitorRect::new(1920.0, 0.0, 1280.0, 720.0))
    );
    let clamped = AppSession::clamp_overlay_geometry_with_optional_monitor(
        on_secondary,
        resolved,
        Some((1280.0, 720.0)),
        None,
    );
    assert_eq!(clamped.x, 2450.0);
    assert_eq!(clamped.y, 140.0);

    // Without known_monitors or active_monitor_rect, x=2450 is preserved and offset capture strip is still avoided.
    session.set_known_monitors(Vec::new());
    assert_eq!(session.resolve_monitor_for_overlay(on_secondary), None);
    let fallback_clamped = AppSession::clamp_overlay_geometry_with_optional_monitor(
        crate::session::OverlayGeometry {
            x: 2450.0,
            y: 160.0,
            width: 380.0,
            height: 230.0,
            click_through: false,
        },
        None,
        Some((1280.0, 720.0)),
        Some((2000.0, 180.0, 1200.0, 72.0)),
    );
    assert_eq!(fallback_clamped.x, 2450.0);
    assert_eq!(fallback_clamped.y, 252.0);
}

#[test]
fn overlay_geometry_mixed_dpi_normalizes_points_to_desktop_pixels_for_monitor_selection_and_capture_overlap()
 {
    let mut session = AppSession::new().unwrap();
    session.set_known_monitors(vec![
        crate::session::MonitorRect::new(0.0, 0.0, 1920.0, 1080.0),
        crate::session::MonitorRect::new(1920.0, 0.0, 2560.0, 1440.0),
    ]);

    let ppp = 1.5;
    let logical_pts = crate::session::OverlayGeometry {
        x: 1400.0,
        y: 120.0,
        width: 380.0,
        height: 230.0,
        click_through: false,
    };
    let physical_px = logical_pts.scale_to_desktop_pixels(ppp);
    assert_eq!(physical_px.x, 2100.0);
    assert_eq!(physical_px.y, 180.0);
    assert_eq!(physical_px.width, 570.0);
    assert_eq!(physical_px.height, 345.0);

    let resolved = session.resolve_monitor_for_overlay(physical_px);
    assert_eq!(
        resolved,
        Some(crate::session::MonitorRect::new(
            1920.0, 0.0, 2560.0, 1440.0
        ))
    );

    let clamped_px = AppSession::clamp_overlay_geometry_with_optional_monitor_scaled(
        physical_px,
        resolved,
        Some((2560.0, 1440.0)),
        Some((2100.0, 180.0, 1600.0, 72.0)),
        ppp,
    );
    assert_eq!(clamped_px.x, 2100.0);
    assert_eq!(clamped_px.y, 252.0);
    assert_eq!(clamped_px.width, 570.0);
    assert_eq!(clamped_px.height, 345.0);

    let clamped_pts = clamped_px.scale_to_egui_points(ppp);
    assert_eq!(clamped_pts.x, 1400.0);
    assert_eq!(clamped_pts.y, 168.0);
    assert_eq!(clamped_pts.width, 380.0);
    assert_eq!(clamped_pts.height, 230.0);
}

#[test]
fn resolve_effective_pixels_per_point_honors_native_scale_and_app_zoom() {
    assert!(
        (AppSession::resolve_effective_pixels_per_point(Some(1.5), 1.0, 1.2) - 1.8).abs() < 1e-5
    );
    assert!(
        (AppSession::resolve_effective_pixels_per_point(Some(1.5), 1.5, 1.0) - 1.5).abs() < 1e-5
    );
    assert!((AppSession::resolve_effective_pixels_per_point(None, 1.25, 1.25) - 1.25).abs() < 1e-5);
    assert!(
        (AppSession::resolve_effective_pixels_per_point(Some(0.0), 1.4, 1.0) - 1.4).abs() < 1e-5
    );
    assert!(
        (AppSession::resolve_effective_pixels_per_point(Some(1.5), 1.0, f32::NAN) - 1.5).abs()
            < 1e-5
    );
}

#[test]
fn clamp_overlay_geometry_is_idempotent_across_fractional_dpi_and_capture_strip_edges() {
    for ppp in [1.0_f32, 1.25_f32, 1.5_f32, 1.75_f32, 2.0_f32] {
        let monitor = crate::session::MonitorRect::new(0.0, 0.0, 1920.0 * ppp, 1080.0 * ppp);
        let strip = Some((200.0 * ppp, 40.0 * ppp, 1520.0 * ppp, 84.0 * ppp));
        let samples = [
            // Tall overlay colliding with both top capture strip and bottom monitor edge
            crate::session::OverlayGeometry {
                x: 1600.3 * ppp,
                y: 55.7 * ppp,
                width: 412.6 * ppp,
                height: 695.4 * ppp,
                click_through: false,
            },
            // Right/bottom overflow with fractional coordinates
            crate::session::OverlayGeometry {
                x: 1850.9 * ppp,
                y: 990.3 * ppp,
                width: 391.2 * ppp,
                height: 247.8 * ppp,
                click_through: false,
            },
        ];
        for raw in samples {
            let once = AppSession::clamp_overlay_geometry_in_monitor_with_min_scaled(
                raw, monitor, strip, ppp, 280.0, 160.0,
            );
            let twice = AppSession::clamp_overlay_geometry_in_monitor_with_min_scaled(
                once, monitor, strip, ppp, 280.0, 160.0,
            );
            assert!(
                (once.x - twice.x).abs() < 1e-3
                    && (once.y - twice.y).abs() < 1e-3
                    && (once.width - twice.width).abs() < 1e-3
                    && (once.height - twice.height).abs() < 1e-3,
                "ppp={ppp}: clamping must be strictly idempotent; once={once:?}, twice={twice:?}"
            );
            // Also verify integer physical-pixel quantization of `once` stays clamped on re-clamp!
            let rounded = crate::session::OverlayGeometry {
                x: once.x.round(),
                y: once.y.round(),
                width: once.width.round(),
                height: once.height.round(),
                click_through: once.click_through,
            };
            let after_round = AppSession::clamp_overlay_geometry_in_monitor_with_min_scaled(
                rounded, monitor, strip, ppp, 280.0, 160.0,
            );
            assert!(
                (rounded.x - after_round.x).abs() < 1e-3
                    && (rounded.y - after_round.y).abs() < 1e-3,
                "ppp={ppp}: Win32 integer-pixel rounding must not bounce out of bounds; rounded={rounded:?}, after={after_round:?}"
            );
        }
    }
}

#[test]
fn active_build_hero_evicts_stale_local_hero_and_persists_independent_build_overlay_geometry() {
    use crate::session::{OverlayGeometry, load_ui_config_from_dir};
    use truesight_adapters::sync::LocalCacheManager;
    use truesight_core::domain::{HeroId, Role, Side};

    let tmp_dir =
        std::env::temp_dir().join(format!("truesight_build_geom_cfg_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();

    // 1. Legacy ui_config.toml without build_overlay_* seeds build X/Y from Picks and uses 390x136 default.
    std::fs::write(
        tmp_dir.join("ui_config.toml"),
        "overlay_x = 140\noverlay_y = 220\noverlay_width = 430\noverlay_height = 290\n",
    )
    .unwrap();
    let legacy = load_ui_config_from_dir(&tmp_dir);
    assert_eq!(legacy.overlay_geometry.width, 430.0);
    assert_eq!(legacy.overlay_geometry.height, 290.0);
    assert_eq!(legacy.build_overlay_geometry.x, 140.0);
    assert_eq!(legacy.build_overlay_geometry.y, 220.0);
    assert_eq!(legacy.build_overlay_geometry.width, 420.0);
    assert_eq!(legacy.build_overlay_geometry.height, 168.0);

    // 2. Resizing Picks vs Build geometries persists independently via set_active_overlay_geometry.
    let cfg_path = tmp_dir.join("config.toml");
    let mgr = LocalCacheManager::with_optional_account(tmp_dir.join("cache"), None);
    let mut session = AppSession::with_cache_and_config(mgr, Some(cfg_path.clone())).unwrap();
    let picks_geom = OverlayGeometry {
        x: 50.0,
        y: 120.0,
        width: 440.0,
        height: 270.0,
        click_through: false,
    };
    session.set_active_overlay_geometry(picks_geom);
    session.toggle_post_draft_build_view();
    assert!(session.is_post_draft_build_view());
    let build_geom = OverlayGeometry {
        x: 90.0,
        y: 150.0,
        width: 520.0,
        height: 128.0,
        click_through: false,
    };
    session.set_active_overlay_geometry(build_geom);

    let reloaded_mgr = LocalCacheManager::with_optional_account(tmp_dir.join("cache"), None);
    let reloaded = AppSession::with_cache_and_config(reloaded_mgr, Some(cfg_path)).unwrap();
    assert_eq!(reloaded.overlay_geometry, picks_geom);
    assert_eq!(reloaded.build_overlay_geometry, build_geom);
    assert!(
        (reloaded.overlay_opacity - crate::session::DEFAULT_OVERLAY_OPACITY).abs() < 1e-4,
        "default overlay opacity must initialize to {}",
        crate::session::DEFAULT_OVERLAY_OPACITY
    );

    // 3. Custom overlay glass opacity persists and clamps out-of-range / NaN values safely.
    let mut cfg_session = reloaded;
    cfg_session.set_overlay_opacity(0.52);
    assert!((cfg_session.overlay_opacity - 0.52).abs() < 1e-4);
    cfg_session.set_overlay_opacity(0.10);
    assert!((cfg_session.overlay_opacity - crate::session::MIN_OVERLAY_OPACITY).abs() < 1e-4);
    cfg_session.set_overlay_opacity(1.50);
    assert!((cfg_session.overlay_opacity - crate::session::MAX_OVERLAY_OPACITY).abs() < 1e-4);
    cfg_session.set_overlay_opacity(f32::NAN);
    assert!((cfg_session.overlay_opacity - crate::session::DEFAULT_OVERLAY_OPACITY).abs() < 1e-4);
    cfg_session.set_overlay_opacity(0.54);
    let persisted = load_ui_config_from_dir(&tmp_dir);
    assert!((persisted.overlay_opacity - 0.54).abs() < 1e-4);

    // 4. Stale local_player_hero must update when slot hero is replaced or evicted, never staying stuck.
    session.set_slot_manual(Side::Allies, 3, HeroId(121)); // Grimstroke Pos 4
    session.local_player_hero = Some(HeroId(121));
    assert_eq!(
        session.active_build_hero(),
        Some((HeroId(121), Role::SoftSupport))
    );
    session.set_slot_manual(Side::Allies, 3, HeroId(50)); // Replaced with Dazzle Pos 4
    assert_eq!(
        session.active_build_hero(),
        Some((HeroId(50), Role::SoftSupport)),
        "replacing manual local hero slot must update active_build_hero instead of keeping Grimstroke"
    );

    // Even if local_player_hero pointed to a hero not in allies, active_build_hero falls back cleanly.
    session.local_player_hero = Some(HeroId(121));
    session.draft.target_role = Role::Carry;
    session.set_slot_manual(Side::Allies, 0, HeroId(95)); // Troll Warlord Pos 1
    assert_eq!(
        session.active_build_hero(),
        Some((HeroId(95), Role::Carry)),
        "evicted local_player_hero not in draft must fall back to active target_role hero"
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
