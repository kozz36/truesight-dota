//! Windows capture: window filter and top-bar conversion.

#[test]
fn windows_capture_filter_and_rgba_strip_reject_browsers_minimized_and_convert_topbar() {
    use crate::vision::{
        HeroVisionCatalog, ScreenFrameSource, VisionCaptureAdapter, evaluate_pid_lookup_output,
        is_dota2_windows_window, parse_hero_atlas, parse_tasklist_exe_for_pid,
        resolve_windows_system32_exe, rgba_to_topbar_rgb_frame, verify_dota_candidate_with,
    };
    use std::path::PathBuf;
    use truesight_core::domain::{HeroId, Side};
    use truesight_core::ports::{DraftEvent, DraftEventSource, PortError};

    assert!(is_dota2_windows_window(
        "Dota 2",
        Some("dota2.exe"),
        false,
        1920,
        1080
    ));
    assert!(is_dota2_windows_window(
        "dota2",
        Some(r"C:\Steam\steamapps\common\dota 2 beta\game\bin\win64\dota2.exe"),
        false,
        2560,
        1440
    ));

    // Reject unverified PID lookups, non-dota2 executables with same title, minimized, or tiny windows.
    assert!(!is_dota2_windows_window("Dota 2", None, false, 1280, 720));
    assert!(!is_dota2_windows_window(
        "Dota 2",
        Some(""),
        false,
        1920,
        1080
    ));
    assert!(!is_dota2_windows_window(
        "Dota 2",
        Some("notepad.exe"),
        false,
        1920,
        1080
    ));
    assert!(!is_dota2_windows_window(
        "Dota 2",
        Some("Dota 2"),
        false,
        1920,
        1080
    ));
    assert!(!is_dota2_windows_window(
        "Dota 2",
        Some("dota2.exe"),
        true,
        1920,
        1080
    ));
    assert!(!is_dota2_windows_window(
        "Dota 2",
        Some("dota2.exe"),
        false,
        639,
        1080
    ));
    assert!(!is_dota2_windows_window(
        "Dota 2",
        Some("dota2.exe"),
        false,
        1920,
        359
    ));
    assert!(!is_dota2_windows_window(
        "Dota 2 - Google Chrome",
        Some("chrome.exe"),
        false,
        1920,
        1080
    ));

    assert_eq!(
        parse_tasklist_exe_for_pid(
            "\"dota2.exe\",\"4210\",\"Console\",\"1\",\"2,100,000 K\"\r\n",
            4210
        ),
        Some("dota2.exe".to_string())
    );
    assert_eq!(
        parse_tasklist_exe_for_pid(
            "\"notepad.exe\",\"4210\",\"Console\",\"1\",\"12,000 K\"\r\n",
            9999
        ),
        None
    );
    assert_eq!(
        parse_tasklist_exe_for_pid(
            "INFO: No tasks are running which match the specified criteria.\r\n",
            4210
        ),
        None
    );

    // Windows system binary resolution rejects relative overrides and uses System32.
    assert_eq!(
        resolve_windows_system32_exe(Some(r"D:\WinOS"), None, "tasklist.exe"),
        PathBuf::from(r"D:\WinOS")
            .join("System32")
            .join("tasklist.exe")
    );
    assert_eq!(
        resolve_windows_system32_exe(Some(r"relative\win"), Some(r"E:\Windows"), "tasklist.exe"),
        PathBuf::from(r"E:\Windows")
            .join("System32")
            .join("tasklist.exe")
    );
    assert_eq!(
        resolve_windows_system32_exe(Some(""), None, "tasklist.exe"),
        PathBuf::from(r"C:\Windows")
            .join("System32")
            .join("tasklist.exe")
    );

    // Lookup exit failures must return Err(PortError) instead of collapsing into Ok(None) / WAIT.
    assert_eq!(
        evaluate_pid_lookup_output(
            true,
            Some(0),
            "\"dota2.exe\",\"4210\",\"Console\",\"1\",\"2,100,000 K\"\r\n",
            4210
        )
        .unwrap(),
        Some("dota2.exe".to_string())
    );
    assert_eq!(
        evaluate_pid_lookup_output(
            true,
            Some(0),
            "INFO: No tasks are running which match the specified criteria.\r\n",
            4210
        )
        .unwrap(),
        None
    );
    assert!(evaluate_pid_lookup_output(false, Some(1), "", 4210).is_err());

    assert!(
        verify_dota_candidate_with("Dota 2", 4210, false, 1920, 1080, |_| Err(PortError(
            "spawn denied".into()
        )))
        .is_err()
    );
    assert_eq!(
        verify_dota_candidate_with("Dota 2", 4210, false, 1920, 1080, |_| Ok(None)).unwrap(),
        None
    );
    assert_eq!(
        verify_dota_candidate_with("Dota 2", 4210, false, 1920, 1080, |_| Ok(Some(
            "notepad.exe".into()
        )))
        .unwrap(),
        None
    );
    assert_eq!(
        verify_dota_candidate_with("Dota 2", 4210, false, 1920, 1080, |_| Ok(Some(
            "dota2.exe".into()
        )))
        .unwrap(),
        Some(4210)
    );

    // Full RGBA window conversion strips alpha, crops top 8% strip, and rejects invalid buffers.
    assert!(rgba_to_topbar_rgb_frame(&[0u8; 400], 639, 720).is_none());
    assert!(rgba_to_topbar_rgb_frame(&[0u8; 1280 * 359 * 4], 1280, 359).is_none());
    assert!(rgba_to_topbar_rgb_frame(&[0u8; 1280 * 720 * 4 - 4], 1280, 720).is_none());

    let atlas = parse_hero_atlas().unwrap();
    let w = 1280_usize;
    let h = 720_usize;
    let mut full_rgba = vec![14_u8; w * h * 4];
    for px in full_rgba.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }

    let paint_rgba_slot = |rgba: &mut [u8], hero_id: u16, rect: crate::vision::TopBarSlotRect| {
        let hero_rgb = atlas.heroes.get(&HeroId(hero_id)).unwrap();
        for dy in 0..rect.height {
            let sy = (dy * atlas.hero_height) / rect.height;
            for dx in 0..rect.width {
                let sx = (dx * atlas.hero_width) / rect.width;
                let s_idx = (sy * atlas.hero_width + sx) * 3;
                let d_idx = ((rect.y + dy) * w + (rect.x + dx)) * 4;
                rgba[d_idx] = hero_rgb[s_idx];
                rgba[d_idx + 1] = hero_rgb[s_idx + 1];
                rgba[d_idx + 2] = hero_rgb[s_idx + 2];
                rgba[d_idx + 3] = 128;
            }
        }
    };
    let (rad_rects, dire_rects) = crate::vision::compute_topbar_slot_rects(w, h);
    paint_rgba_slot(&mut full_rgba, 1, rad_rects[0]);
    paint_rgba_slot(&mut full_rgba, 5, dire_rects[0]);

    let frame = rgba_to_topbar_rgb_frame(&full_rgba, w, h).expect("valid topbar strip");
    assert_eq!(frame.width, 1280);
    assert_eq!(frame.height, 60);
    assert_eq!(frame.rgb.len(), 1280 * 60 * 3);

    struct SingleRgbaFrame(Option<crate::vision::RgbFrame>);
    impl ScreenFrameSource for SingleRgbaFrame {
        fn capture_frame(
            &mut self,
        ) -> Result<Option<crate::vision::RgbFrame>, truesight_core::ports::PortError> {
            Ok(self.0.take())
        }
    }

    let mut adapter = VisionCaptureAdapter::new(
        SingleRgbaFrame(Some(frame)),
        HeroVisionCatalog::from_embedded().unwrap(),
    );
    let events = adapter.poll_events().unwrap();
    assert!(events.contains(&DraftEvent::PickDetected {
        side: Side::Allies,
        slot: 0,
        hero_id: HeroId(1),
        role: Some(truesight_core::domain::Role::Carry),
    }));
    assert!(events.contains(&DraftEvent::PickDetected {
        side: Side::Enemies,
        slot: 0,
        hero_id: HeroId(5),
        role: Some(truesight_core::domain::Role::Carry),
    }));
}

#[test]
fn windows_non_16_9_crop_preserves_source_height_and_detects_4_3_pickphase() {
    use crate::vision::{
        HeroVisionCatalog, ScreenFrameSource, VisionCaptureAdapter,
        compute_pickphase_topbar_slot_rects, parse_hero_atlas, rgba_to_topbar_rgb_frame,
    };
    use truesight_core::domain::{HeroId, Side};
    use truesight_core::ports::{DraftEvent, DraftEventSource};

    let w = 1024_usize;
    let h = 768_usize;
    let (rad_rects, dire_rects) = compute_pickphase_topbar_slot_rects(w, h);
    assert_eq!(rad_rects[0].height, 44);

    let atlas = parse_hero_atlas().unwrap();
    let mut full_rgba = vec![14_u8; w * h * 4];
    for px in full_rgba.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }

    let paint_upper_crop = |rgba: &mut [u8], hero_id: u16, rect: crate::vision::TopBarSlotRect| {
        let hero_rgb = atlas.heroes.get(&HeroId(hero_id)).unwrap();
        let src_h = ((atlas.hero_height * 22) / 36).max(1);
        let src_w = (atlas.hero_width * 56) / 64;
        let src_x0 = (atlas.hero_width - src_w) / 2;
        let src_y0 = 2;
        for dy in 0..rect.height {
            let sy = (src_y0 + (dy * src_h) / rect.height).min(atlas.hero_height - 1);
            for dx in 0..rect.width {
                let sx = (src_x0 + (dx * src_w) / rect.width).min(atlas.hero_width - 1);
                let s_idx = (sy * atlas.hero_width + sx) * 3;
                let d_idx = ((rect.y + dy) * w + (rect.x + dx)) * 4;
                rgba[d_idx] = hero_rgb[s_idx];
                rgba[d_idx + 1] = hero_rgb[s_idx + 1];
                rgba[d_idx + 2] = hero_rgb[s_idx + 2];
            }
        }
    };
    paint_upper_crop(&mut full_rgba, 2, rad_rects[0]);
    paint_upper_crop(&mut full_rgba, 5, dire_rects[0]);

    let frame = rgba_to_topbar_rgb_frame(&full_rgba, w, h).expect("4:3 strip");
    assert_eq!(frame.height, 62);
    assert_eq!(frame.source_height, Some(768));

    struct OnceSource(Option<crate::vision::RgbFrame>);
    impl ScreenFrameSource for OnceSource {
        fn capture_frame(
            &mut self,
        ) -> Result<Option<crate::vision::RgbFrame>, truesight_core::ports::PortError> {
            Ok(self.0.take())
        }
    }

    let mut adapter = VisionCaptureAdapter::new(
        OnceSource(Some(frame)),
        HeroVisionCatalog::from_embedded().unwrap(),
    );
    let events = adapter.poll_events().unwrap();
    assert!(events.contains(&DraftEvent::PickDetected {
        side: Side::Allies,
        slot: 0,
        hero_id: HeroId(2),
        role: Some(truesight_core::domain::Role::Carry),
    }));
    assert!(events.contains(&DraftEvent::PickDetected {
        side: Side::Enemies,
        slot: 0,
        hero_id: HeroId(5),
        role: Some(truesight_core::domain::Role::Carry),
    }));
}
