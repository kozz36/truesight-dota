//! Contents of the overlay in both of its views.

use super::support::{
    collect_painted_texts, make_5v5_gui_session, render_at_viewport, run_test_ui,
};
use crate::execute_command;
use crate::gui::*;
use eframe::egui::pos2;
use truesight_core::domain::Role;

#[test]
fn gui_build_bar_and_overlay_preserve_win_parity_and_render_variants() {
    let mut session = AppSession::new().unwrap();
    assert!(execute_command(&mut session, "ally 1 anti-mage").unwrap());
    assert!(execute_command(&mut session, "enemy 1 phantom assassin").unwrap());
    session.draft.target_role = Role::Mid;

    let (analysis, _) = session.evaluate();
    let expected_recs = truesight_core::math::recommend_heroes(
        &session.draft,
        &session.matrix,
        &session.weights,
        8,
    );
    let summary = crate::gui::viewmodel::compute_overlay_summary(&session);
    assert!(!summary.is_post_draft);
    assert!(
        (summary.projected_ally_win_pct - analysis.ally_win_probability * 100.0).abs() < 1e-4,
        "overlay win% must match main window analysis exactly"
    );
    assert_eq!(summary.top_suggestions.len(), expected_recs.len().min(8));
    for ((id, _, win_pct), expected) in summary.top_suggestions.iter().zip(expected_recs.iter()) {
        assert_eq!(*id, expected.hero_id);
        assert!((*win_pct - expected.projected_win_probability * 100.0).abs() < 1e-4);
    }

    let mut app = TrueSightGuiApp::new(session, None, None);
    let ctx = egui::Context::default();

    // Render overlay in draft phase
    let _ = run_test_ui(
        &ctx,
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                pos2(0.0, 0.0),
                egui::vec2(380.0, 230.0),
            )),
            ..Default::default()
        },
        |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let r = app.render_overlay_panel(ui).rect;
                assert!(r.width() > 0.0 && r.height() > 0.0);
            });
        },
    );

    // Transition to post-draft and render both build bar card and overlay post-draft panel
    app.session
        .apply_event(truesight_core::ports::DraftEvent::GameRulesStateChanged {
            state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
            game_time_secs: 600,
        });
    let summary_post = crate::gui::viewmodel::compute_overlay_summary(&app.session);
    assert!(summary_post.is_post_draft);
    assert!(summary_post.build.is_some());

    let mut suggested_rect = egui::Rect::NOTHING;
    let _ = run_test_ui(
        &ctx,
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                pos2(0.0, 0.0),
                egui::vec2(1180.0, 700.0),
            )),
            ..Default::default()
        },
        |ui| {
            let rects = app.render_frame(ui);
            suggested_rect = rects.suggested;
        },
    );
    assert!(suggested_rect.width() > 0.0 && suggested_rect.height() > 0.0);

    let _ = run_test_ui(
        &ctx,
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                pos2(0.0, 0.0),
                egui::vec2(380.0, 230.0),
            )),
            ..Default::default()
        },
        |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let r = app.render_overlay_panel(ui).rect;
                assert!(r.width() > 0.0 && r.height() > 0.0);
            });
        },
    );
}

fn assert_overlay_labels_single_line_in_viewport(
    shape: &egui::epaint::Shape,
    vp: egui::Vec2,
    targets: &[&str],
) {
    match shape {
        egui::epaint::Shape::Text(ts) => {
            let txt = ts.galley.text();
            if targets.contains(&txt) {
                assert_eq!(
                    ts.galley.rows.len(),
                    1,
                    "Label '{txt}' at {vp:?} must stay single-line (not vertically wrapped), got {} rows",
                    ts.galley.rows.len()
                );
                assert!(
                    ts.pos.y < vp.y,
                    "Label '{txt}' pos.y ({}) must stay inside viewport height {}",
                    ts.pos.y,
                    vp.y
                );
            }
        }
        egui::epaint::Shape::Vec(shapes) => {
            for inner in shapes {
                assert_overlay_labels_single_line_in_viewport(inner, vp, targets);
            }
        }
        _ => {}
    }
}

#[test]
fn gui_overlay_keeps_next_badge_visible_for_fifth_step() {
    use truesight_core::ports::ItemMetaRepository;

    let mut session = AppSession::new().unwrap();
    assert!(execute_command(&mut session, "ally 1 anti-mage").unwrap());
    assert!(execute_command(&mut session, "enemy 1 phantom assassin").unwrap());
    session.apply_event(truesight_core::ports::DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
        game_time_secs: 1800,
    });

    let initial_build = session
        .compute_recommended_build()
        .expect("picked ally must produce a build");
    assert!(
        initial_build.steps.len() >= 5,
        "build must have at least 5 steps"
    );

    // Mark the first 4 items as owned so [NEXT] moves to the 5th step (index 4).
    session.owned_items = initial_build.steps[..4].iter().map(|s| s.item_id).collect();
    let build_with_fifth_next = session.compute_recommended_build().unwrap();
    assert_eq!(build_with_fifth_next.next_unowned_index, Some(4));
    let fifth_item_name = session
        .item_repo
        .item_catalog(build_with_fifth_next.steps[4].item_id)
        .map(|e| e.display_name.clone())
        .unwrap();

    let fifth_timing = format!(
        "{}m",
        build_with_fifth_next.steps[4]
            .avg_time_mins
            .round()
            .max(1.0) as u32
    );

    let mut app = TrueSightGuiApp::new(session, None, None);
    let ctx = egui::Context::default();
    let mut full_output = None;
    for _ in 0..2 {
        full_output = Some(run_test_ui(
            &ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    pos2(0.0, 0.0),
                    egui::vec2(380.0, 230.0),
                )),
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let _ = app.render_overlay_panel(ui);
                });
            },
        ));
    }
    let full_output = full_output.expect("second pass overlay output");

    let mut texts = Vec::new();
    for clipped in &full_output.shapes {
        collect_painted_texts(&clipped.shape, &mut texts);
    }
    assert!(
        texts.iter().any(|t| t == "NEXT"),
        "overlay must render NEXT badge even when next_unowned_index is 4; painted texts: {texts:?}"
    );
    assert!(
        texts.iter().any(|t| t == &fifth_timing),
        "overlay must paint overlaid timing '{fifth_timing}' on the 5th step icon; painted texts: {texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t == &fifth_item_name),
        "icon-only build overlay must omit verbose item label '{fifth_item_name}'; painted texts: {texts:?}"
    );
}

#[test]
fn overlay_build_view_stops_requesting_repaints_once_the_next_step_is_scrolled_into_view() {
    let mut session = AppSession::new().unwrap();
    assert!(execute_command(&mut session, "ally 1 anti-mage").unwrap());
    assert!(execute_command(&mut session, "enemy 1 phantom assassin").unwrap());
    session.apply_event(truesight_core::ports::DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
        game_time_secs: 1800,
    });
    let build = session
        .compute_recommended_build()
        .expect("picked ally must produce a build");
    let last = build.steps.len() - 1;

    let mut app = TrueSightGuiApp::new(session, None, None);
    let ctx = egui::Context::default();
    // Next step at the start, in the middle and at the far end of the strip: the end ones can never
    // be centered, which is where a per-frame scroll request never converges.
    for owned in [0, 4, last] {
        app.session.owned_items = build.steps[..owned].iter().map(|s| s.item_id).collect();
        let mut repaint_delay = std::time::Duration::ZERO;
        for _ in 0..8 {
            let out = run_test_ui(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        pos2(0.0, 0.0),
                        egui::vec2(380.0, 230.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        let _ = app.render_overlay_panel(ui);
                    });
                },
            );
            repaint_delay = out
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .expect("root viewport output")
                .repaint_delay;
        }
        assert_eq!(
            repaint_delay,
            std::time::Duration::MAX,
            "an unchanged build overlay must go idle (next step after {owned} owned items); causes: {:?}",
            ctx.repaint_causes()
        );
    }
}

#[test]
fn overlay_build_view_recenters_next_step_when_a_resize_changes_the_phase_layout() {
    fn next_badge_visible(shape: &egui::epaint::Shape, clip: Rect) -> bool {
        match shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == "NEXT" => {
                clip.contains_rect(t.visual_bounding_rect())
            }
            egui::epaint::Shape::Vec(v) => v.iter().any(|s| next_badge_visible(s, clip)),
            _ => false,
        }
    }
    // Renders `frames` passes at `size` and returns (NEXT fully visible, root repaint delay).
    fn render(
        app: &mut TrueSightGuiApp,
        ctx: &egui::Context,
        size: egui::Vec2,
        frames: usize,
    ) -> (bool, std::time::Duration) {
        let mut out = None;
        for _ in 0..frames {
            out = Some(run_test_ui(
                ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), size)),
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ui, |ui| {
                            let _ = app.render_overlay_panel(ui);
                        });
                },
            ));
        }
        let out = out.expect("overlay output");
        let visible = out
            .shapes
            .iter()
            .any(|c| next_badge_visible(&c.shape, c.clip_rect));
        let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        (visible, delay)
    }
    let make_app = || {
        let mut session = AppSession::new().unwrap();
        assert!(execute_command(&mut session, "ally 1 anti-mage").unwrap());
        assert!(execute_command(&mut session, "enemy 1 phantom assassin").unwrap());
        session.apply_event(truesight_core::ports::DraftEvent::GameRulesStateChanged {
            state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
            game_time_secs: 1800,
        });
        let build = session
            .compute_recommended_build()
            .expect("picked ally must produce a build");
        let last = build.steps.len() - 1;
        session.owned_items = build.steps[..last].iter().map(|s| s.item_id).collect();
        TrueSightGuiApp::new(session, None, None)
    };

    // Changing the height flips the late phase between a 2x2 grid and a row and moves NEXT. After
    // the resize it must be exactly as visible as when the overlay opens at that size, then idle.
    let mut checked = 0;
    for (w, th, sh) in [
        (255.0, 230.0, 120.0),
        (255.0, 300.0, 100.0),
        (300.0, 230.0, 120.0),
        (380.0, 120.0, 230.0),
    ] {
        let (tall, short) = (egui::vec2(w, th), egui::vec2(w, sh));
        let (fresh_visible, _) = render(&mut make_app(), &egui::Context::default(), short, 8);
        let mut app = make_app();
        let ctx = egui::Context::default();
        let _ = render(&mut app, &ctx, tall, 8);
        let (resized_visible, delay) = render(&mut app, &ctx, short, 8);
        assert_eq!(
            resized_visible, fresh_visible,
            "NEXT visibility after resizing {tall:?} -> {short:?} must match opening at {short:?}"
        );
        assert_eq!(
            delay,
            std::time::Duration::MAX,
            "build overlay must go idle after the resize at width {w}; causes: {:?}",
            ctx.repaint_causes()
        );
        checked += usize::from(fresh_visible);
    }
    assert!(
        checked > 0,
        "at least one width must show NEXT when opened directly"
    );
}

#[test]
fn gui_overlay_switches_independent_picks_and_build_geometries_and_renders_icon_only_build() {
    let mut session = make_5v5_gui_session();
    assert!(execute_command(&mut session, "enemy 4 riki").unwrap());
    session.overlay_mode = true;
    session.overlay_geometry = crate::session::OverlayGeometry {
        x: 60.0,
        y: 140.0,
        width: 420.0,
        height: 260.0,
        click_through: false,
    };
    session.build_overlay_geometry = crate::session::OverlayGeometry {
        x: 80.0,
        y: 160.0,
        width: 500.0,
        height: 142.0,
        click_through: false,
    };

    let mut app = TrueSightGuiApp::new(session, None, None);
    app.onboarding_open = false;
    app.native_monitors_probed = true;
    let ctx = egui::Context::default();

    let overlay_id = egui::ViewportId::from_hash_of("truesight_compact_overlay");
    let picks_vp = egui::ViewportInfo {
        monitor_size: Some(vec2(1920.0, 1080.0)),
        outer_rect: Some(Rect::from_min_size(pos2(60.0, 140.0), vec2(420.0, 260.0))),
        inner_rect: Some(Rect::from_min_size(pos2(60.0, 140.0), vec2(420.0, 260.0))),
        ..Default::default()
    };
    let mut raw_picks = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 700.0))),
        ..Default::default()
    };
    raw_picks
        .viewports
        .insert(egui::ViewportId::ROOT, picks_vp.clone());
    raw_picks.viewports.insert(overlay_id, picks_vp);

    // 1. Frame in Picks mode initializes last_overlay_is_post_draft = Some(false).
    let _ = run_test_ui(&ctx, raw_picks.clone(), |ui| {
        let _ = app.render_frame(ui);
    });
    assert_eq!(app.last_overlay_is_post_draft, Some(false));
    assert_eq!(app.session.overlay_geometry.width, 420.0);

    // 2. Toggle to Build mode: must preserve Picks 420x260 and command Build 500x142 + min 220x104
    // on the immediate transition frame.
    app.session.toggle_post_draft_build_view();
    let switch_out = run_test_ui(&ctx, raw_picks, |ui| {
        let _ = app.render_frame(ui);
    });
    let cmds = &switch_out
        .viewport_output
        .get(&overlay_id)
        .or_else(|| switch_out.viewport_output.get(&egui::ViewportId::ROOT))
        .expect("overlay viewport output")
        .commands;
    assert!(
        cmds.iter()
            .any(|c| matches!(c, egui::ViewportCommand::MinInnerSize(s) if (s.x - 220.0).abs() < 0.5 && (s.y - 104.0).abs() < 0.5)),
        "Build overlay transition must relax min inner size to 220x104: {cmds:?}"
    );
    assert!(
        cmds.iter()
            .any(|c| matches!(c, egui::ViewportCommand::InnerSize(s) if (s.x - 500.0).abs() < 0.5 && (s.y - 142.0).abs() < 0.5)),
        "Build overlay transition must apply saved Build dimensions 500x142: {cmds:?}"
    );
    assert_eq!(app.session.overlay_geometry.width, 420.0);
    assert_eq!(app.session.overlay_geometry.height, 260.0);

    // 3. Direct responsive checks of phased Build overlay across compact -> expanded viewports.
    for vp in [
        vec2(240.0, 110.0),
        vec2(390.0, 136.0),
        vec2(420.0, 168.0),
        vec2(540.0, 190.0),
    ] {
        let mut out_opt = None;
        let screen_rect = Rect::from_min_size(pos2(0.0, 0.0), vp);
        let full = run_test_ui(
            &ctx,
            egui::RawInput {
                screen_rect: Some(screen_rect),
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        out_opt = Some(app.render_overlay_panel(ui));
                    });
            },
        );
        let panel_out = out_opt.expect("overlay panel output");
        assert!(
            screen_rect.contains_rect(panel_out.resize_handle),
            "resize handle {:?} must stay inside Build overlay viewport {vp:?}",
            panel_out.resize_handle
        );
        let mut texts = Vec::new();
        for c in &full.shapes {
            collect_painted_texts(&c.shape, &mut texts);
            assert_overlay_labels_single_line_in_viewport(
                &c.shape,
                vp,
                &["EARLY", "CORE", "LATE", "START", "OPT", "OPT · CNT"],
            );
        }
        assert!(
            texts.iter().any(|t| t == "EARLY") && texts.iter().any(|t| t == "CORE"),
            "Build overlay at {vp:?} must render framed phase headers (EARLY/CORE): {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.ends_with('m') && t.len() <= 4),
            "Build overlay at {vp:?} must paint overlaid timing pills (e.g. '7m'); got {texts:?}"
        );
        if vp.y >= 136.0 {
            assert!(
                texts.iter().any(|t| t == "OPT" || t == "OPT · CNT"),
                "Build overlay at {vp:?} with Riki enemy must render framed OPT counter bar; got {texts:?}"
            );
            assert!(
                texts.iter().any(|t| t == "START"),
                "Build overlay at {vp:?} must display starting items (START); got {texts:?}"
            );
        }
    }
}

#[test]
fn overlay_build_p1_p5_selector_switches_build_view_and_preserves_local_identity() {
    use truesight_core::domain::HeroId;

    let mut session = make_5v5_gui_session();
    session.local_player_hero = Some(HeroId(1));
    session.owned_items_owner = Some(HeroId(1));
    session.overlay_mode = true;
    session.toggle_post_draft_build_view();
    let mut app = TrueSightGuiApp::new(session, None, None);
    let ctx = egui::Context::default();

    let run_overlay = |app: &mut TrueSightGuiApp, events: Vec<egui::Event>| {
        let mut captured = None;
        let _ = run_test_ui(
            &ctx,
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(440.0, 210.0))),
                events,
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    captured = Some(app.render_overlay_panel(ui));
                });
            },
        );
        captured.expect("render_overlay_panel output")
    };

    let out = run_overlay(&mut app, Vec::new());
    let p3_rect = out.build_ally_buttons[2];
    assert_ne!(
        p3_rect,
        Rect::NOTHING,
        "overlay build view must expose P1..P5 ally buttons"
    );

    for pressed in [true, false] {
        let _ = run_overlay(
            &mut app,
            vec![
                egui::Event::PointerMoved(p3_rect.center()),
                egui::Event::PointerButton {
                    pos: p3_rect.center(),
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
    }
    let expected_p3 = app.session.draft.allies[2].map(|p| p.hero_id);
    assert_eq!(app.session.build_view_hero, expected_p3);
    assert_eq!(app.session.local_player_hero, Some(HeroId(1)));
    assert_eq!(app.session.owned_items_owner, Some(HeroId(1)));
}

#[test]
fn overlay_header_faction_swap_button_toggles_ally_faction() {
    use truesight_core::domain::Faction;

    let mut session = make_5v5_gui_session();
    session.overlay_mode = true;
    assert_eq!(session.draft.ally_faction, Faction::Radiant);
    let mut app = TrueSightGuiApp::new(session, None, None);
    let ctx = egui::Context::default();

    let run_overlay = |app: &mut TrueSightGuiApp, events: Vec<egui::Event>| {
        let mut captured = None;
        let _ = run_test_ui(
            &ctx,
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(420.0, 240.0))),
                events,
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    captured = Some(app.render_overlay_panel(ui));
                });
            },
        );
        captured.expect("render_overlay_panel output")
    };

    let out = run_overlay(&mut app, Vec::new());
    assert_ne!(
        out.faction_swap_button,
        Rect::NOTHING,
        "overlay header must expose Radiant/Dire faction swap button"
    );
    for pressed in [true, false] {
        let _ = run_overlay(
            &mut app,
            vec![
                egui::Event::PointerMoved(out.faction_swap_button.center()),
                egui::Event::PointerButton {
                    pos: out.faction_swap_button.center(),
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
    }
    assert_eq!(
        app.session.draft.ally_faction,
        Faction::Dire,
        "clicking overlay faction swap button must toggle Radiant -> Dire"
    );
}

#[test]
fn overlay_picks_matrix_and_build_phases_center_when_space_allows() {
    assert_eq!(
        crate::gui::overlay::centered_leading_space(200.0, 140.0),
        30.0
    );
    assert_eq!(
        crate::gui::overlay::centered_leading_space(120.0, 140.0),
        0.0
    );

    // 1. Picks overlay: 5x5 CNT matrix is horizontally centered between TOP PICKS and right edge.
    let mut session = make_5v5_gui_session();
    session.overlay_mode = true;
    let mut app = TrueSightGuiApp::new(session, None, None);
    let ctx = egui::Context::default();
    let mut picks_out = None;
    let _ = run_test_ui(
        &ctx,
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(580.0, 260.0))),
            ..Default::default()
        },
        |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    picks_out = Some(app.render_overlay_panel(ui));
                });
        },
    );
    let picks_out = picks_out.expect("picks overlay output");
    let zone_left = picks_out.picks_col_rect.max.x + 8.0;
    let margin = f32::from(crate::gui::skin::overlay_margin(vec2(580.0, 260.0), false).right);
    let zone_right = picks_out.rect.max.x - margin;
    let left_margin = picks_out.matrix_rect.min.x - zone_left;
    let right_margin = zone_right - picks_out.matrix_rect.max.x;
    assert!(
        (left_margin - right_margin).abs() <= 3.0,
        "picks matrix should be horizontally centered in right zone: left_margin={left_margin:.1}, right_margin={right_margin:.1}, zone=({zone_left:.1}..{zone_right:.1}), matrix={:?}",
        picks_out.matrix_rect
    );

    // 2. Build overlay: EARLY > CORE > LATE phase strip centers when wide, stays left-aligned when narrow.
    app.session.toggle_post_draft_build_view();
    let mut wide_build = None;
    let _ = run_test_ui(
        &ctx,
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(620.0, 200.0))),
            ..Default::default()
        },
        |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    wide_build = Some(app.render_overlay_panel(ui));
                });
        },
    );
    let wide_build = wide_build.expect("wide build overlay output");
    let phases_rect = wide_build
        .build_phases_rect
        .expect("build_phases_rect must be present");
    let inner_left = wide_build.rect.min.x + 8.0;
    let inner_right = wide_build.rect.max.x - 8.0;
    let b_left = phases_rect.min.x - inner_left;
    let b_right = inner_right - phases_rect.max.x;
    assert!(
        b_left > 10.0 && (b_left - b_right).abs() <= 4.0,
        "wide build phases ({:?}) should be centered inside panel ({:?}): b_left={b_left:.1}, b_right={b_right:.1}",
        phases_rect,
        wide_build.rect
    );

    // 3. Narrow Build overlay preserves zero-clamped leading space (`centered_leading_space == 0.0`
    //    when content exceeds width) so horizontal scrolling stays left-aligned without clipping.
    let mut narrow_build = None;
    let _ = run_test_ui(
        &ctx,
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(220.0, 120.0))),
            ..Default::default()
        },
        |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    narrow_build = Some(app.render_overlay_panel(ui));
                });
        },
    );
    let narrow_build = narrow_build.expect("narrow build overlay output");
    let narrow_phases = narrow_build
        .build_phases_rect
        .expect("narrow build_phases_rect must be present");
    let narrow_avail = (narrow_build.rect.width() - 16.0).max(0.0);
    let expected_lead =
        crate::gui::overlay::centered_leading_space(narrow_avail, narrow_phases.width());
    let actual_lead = narrow_phases.min.x - (narrow_build.rect.min.x + 8.0);
    assert!(
        (actual_lead - expected_lead).abs() <= 2.5,
        "narrow build phases ({:?}) leading offset {actual_lead:.1} must match centered_leading_space={expected_lead:.1}",
        narrow_phases
    );
}

#[test]
fn rendering_unchanged_state_computes_derived_values_once_across_main_window_and_overlay() {
    let mut session = make_5v5_gui_session();
    session.apply_event(truesight_core::ports::DraftEvent::GameRulesStateChanged {
        state_name: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".into(),
        game_time_secs: 900,
    });
    assert!(session.is_post_draft_build_view());
    let mut app = TrueSightGuiApp::new(session, None, None);
    let ctx = egui::Context::default();
    let overlay_ctx = egui::Context::default();

    for _ in 0..8 {
        let _ = render_at_viewport(&mut app, &ctx, egui::vec2(1180.0, 700.0));
        let _ = run_test_ui(
            &overlay_ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    pos2(0.0, 0.0),
                    egui::vec2(420.0, 168.0),
                )),
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let _ = app.render_overlay_panel(ui);
                });
            },
        );
    }

    let counts = app.session.derived_compute_counts();
    assert_eq!(
        counts.analysis, 1,
        "analysis must be computed once for 16 frames"
    );
    assert!(
        counts.allied_recs <= 1,
        "allied recommendations: {counts:?}"
    );
    assert!(counts.enemy_recs <= 1, "enemy recommendations: {counts:?}");
    assert_eq!(counts.build, 1, "recommended build must be computed once");

    // A real input change recomputes, and parity between table and headline holds.
    app.session.draft.target_role = Role::Carry;
    let _ = render_at_viewport(&mut app, &ctx, egui::vec2(1180.0, 700.0));
    let after = app.session.derived_compute_counts();
    assert_eq!(after.analysis, 2);
    let best = app.session.recommend_allied_heroes(1);
    let mut placed = app.session.draft;
    placed.allies[Role::Carry.index()] = Some(truesight_core::domain::DraftPick {
        hero_id: best[0].hero_id,
        role: Some(Role::Carry),
    });
    let headline = truesight_core::math::evaluate_draft_5v5(
        &placed,
        &app.session.matrix,
        &app.session.weights,
    )
    .ally_win_probability;
    assert_eq!(best[0].projected_win_probability, headline);
}
