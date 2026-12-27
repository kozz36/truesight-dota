//! Item build in the window and the overlay.

use super::support::{
    collect_painted_texts, find_all_painted_text_rects, make_5v5_gui_session, render_at_viewport,
    render_at_viewport_with_output, run_test_ui,
};
use crate::execute_command;
use crate::gui::*;
use eframe::egui::pos2;
use truesight_core::domain::{HeroId, Role};

#[test]
fn gui_build_bar_renders_three_timed_phases_and_role_filtered_optional_section() {
    let mut session = AppSession::new().unwrap();
    assert!(execute_command(&mut session, "ally 4 nyx assassin").unwrap());
    assert!(execute_command(&mut session, "enemy 1 phantom assassin").unwrap());
    assert!(execute_command(&mut session, "enemy 3 riki").unwrap());
    assert!(execute_command(&mut session, "enemy 5 shadow shaman").unwrap());
    session.draft.target_role = Role::SoftSupport;
    session.local_player_hero = Some(HeroId(88));
    session.toggle_post_draft_build_view();
    assert!(session.is_post_draft_build_view());

    let mut app = TrueSightGuiApp::new(session, None, None);
    app.onboarding_open = false;
    let ctx = egui::Context::default();

    // Check full desktop 3-column integration (1468x960) plus 2+1 (460x760) & stacked (320x860)
    // responsive breakpoints directly on the build card.
    let (r, desktop_out) = render_at_viewport_with_output(&mut app, &ctx, vec2(1468.0, 960.0));
    assert!(
        r.suggested.width() > 0.0 && r.suggested.height() > 0.0,
        "build card must occupy non-zero rect on desktop"
    );
    assert!(
        r.matrix.width() >= 180.0 && r.suggested.max.x <= r.matrix.min.x + 2.0,
        "desktop build card {:?} must stay strictly left of Counter Matrix {:?} without pushing it off-screen",
        r.suggested,
        r.matrix
    );
    fn find_painted_text_bounds(shape: &egui::epaint::Shape, target: &str) -> Option<Rect> {
        match shape {
            egui::epaint::Shape::Text(ts) if ts.galley.text() == target => {
                Some(ts.visual_bounding_rect())
            }
            egui::epaint::Shape::Vec(v) => {
                v.iter().find_map(|s| find_painted_text_bounds(s, target))
            }
            _ => None,
        }
    }
    let mut checked_labels = 0_usize;
    for label in ["Arcane Boots", "Phylactery"] {
        if let Some(bounds) = desktop_out
            .shapes
            .iter()
            .filter(|c| r.suggested.intersects(c.clip_rect))
            .find_map(|c| find_painted_text_bounds(&c.shape, label))
        {
            checked_labels += 1;
            assert!(
                bounds.height() <= 28.0 && bounds.width() >= 30.0,
                "phase item label '{label}' wrapped vertically into narrow column: {bounds:?}"
            );
        }
    }
    assert!(
        checked_labels >= 2,
        "desktop build card must render readable primary item labels without clipping ({checked_labels})"
    );
    let mut outputs = vec![(vec2(1468.0, 960.0), desktop_out)];
    for card_vp in [vec2(460.0, 760.0), vec2(320.0, 860.0)] {
        let card_out = run_test_ui(
            &ctx,
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), card_vp)),
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        let _ = app.render_item_build_card(ui);
                    });
            },
        );
        outputs.push((card_vp, card_out));
    }
    for (vp, out) in outputs {
        let mut texts = Vec::new();
        for c in &out.shapes {
            collect_painted_texts(&c.shape, &mut texts);
        }
        assert!(texts.iter().any(|t| t == "EARLY"), "{vp:?}: {texts:?}");
        assert!(texts.iter().any(|t| t == "CORE"), "{vp:?}: {texts:?}");
        assert!(texts.iter().any(|t| t == "LATE"), "{vp:?}: {texts:?}");
        assert!(
            texts.iter().any(|t| t == "OPTIONAL / COUNTERS"),
            "{vp:?}: {texts:?}"
        );
        assert!(
            texts
                .iter()
                .any(|t| t == "Lotus Orb" || t == "Dust of Appearance"),
            "Pos 4 Nyx vs Shaman + Riki should display role-eligible Optional counters at {vp:?}: {texts:?}"
        );
        for forbidden in [
            "Pipe of Insight",
            "Battle Fury",
            "Monkey King Bar",
            "Eye of Skadi",
        ] {
            assert!(
                !texts.iter().any(|t| t == forbidden),
                "Pos 4 Nyx must not display carry/offlane counter '{forbidden}' at {vp:?}"
            );
        }
    }
}

#[test]
fn gui_clicking_second_ally_sets_build_view_hero_without_setting_local_player_hero() {
    let mut session = AppSession::new().unwrap();
    assert!(execute_command(&mut session, "ally 1 anti-mage").unwrap());
    assert!(execute_command(&mut session, "ally 4 nyx assassin").unwrap());
    session.local_player_hero = None;
    session.local_player_hero_from_gsi = false;

    let mut app = TrueSightGuiApp::new(session, None, None);
    app.onboarding_open = false;
    let ctx = egui::Context::default();
    let viewport = vec2(1468.0, 960.0);
    let r = render_at_viewport(&mut app, &ctx, viewport);
    let slot4 = &r.ally_slots[3];
    let click_pos = pos2(slot4.row.min.x + 24.0, slot4.row.center().y);

    for pressed in [true, false] {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), viewport)),
            events: vec![
                egui::Event::PointerMoved(click_pos),
                egui::Event::PointerButton {
                    pos: click_pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::default(),
                },
            ],
            ..Default::default()
        };
        let _ = run_test_ui(&ctx, input, |ctx| {
            let _ = app.render_frame(ctx);
        });
    }

    assert_eq!(
        app.session.build_view_hero,
        Some(HeroId(88)),
        "clicking ally P4 (Nyx) must select build_view_hero"
    );
    assert_eq!(
        app.session.local_player_hero, None,
        "clicking an ally without GSI identity must never assign local_player_hero"
    );
}

fn make_four_late_steps_mock_repo() -> truesight_adapters::item_repo::SeededItemMetaRepository {
    use truesight_core::domain::{HeroItemStat, ItemPhase};
    let mut repo = truesight_adapters::item_repo::SeededItemMetaRepository::new();
    repo.custom_hero_stats.push((
        HeroId(41),
        Some(Role::Carry),
        None,
        vec![
            HeroItemStat {
                item_id: truesight_core::domain::ItemId(11),
                phase: ItemPhase::Starting,
                avg_time_mins: 0.0,
                match_count: 1000,
                win_count: 520,
            },
            HeroItemStat {
                item_id: truesight_core::domain::ItemId(75),
                phase: ItemPhase::Early,
                avg_time_mins: 6.0,
                match_count: 620,
                win_count: 320,
            },
            HeroItemStat {
                item_id: truesight_core::domain::ItemId(63),
                phase: ItemPhase::Early,
                avg_time_mins: 9.0,
                match_count: 980,
                win_count: 520,
            },
            HeroItemStat {
                item_id: truesight_core::domain::ItemId(50),
                phase: ItemPhase::Early,
                avg_time_mins: 8.5,
                match_count: 600,
                win_count: 320,
            },
            HeroItemStat {
                item_id: truesight_core::domain::ItemId(180),
                phase: ItemPhase::Early,
                avg_time_mins: 8.5,
                match_count: 500,
                win_count: 265,
            },
            HeroItemStat {
                item_id: truesight_core::domain::ItemId(214),
                phase: ItemPhase::Early,
                avg_time_mins: 8.5,
                match_count: 450,
                win_count: 238,
            },
            HeroItemStat {
                item_id: truesight_core::domain::ItemId(166),
                phase: ItemPhase::Core,
                avg_time_mins: 15.0,
                match_count: 880,
                win_count: 480,
            },
            HeroItemStat {
                item_id: truesight_core::domain::ItemId(147),
                phase: ItemPhase::Core,
                avg_time_mins: 21.0,
                match_count: 840,
                win_count: 470,
            },
            HeroItemStat {
                item_id: truesight_core::domain::ItemId(158),
                phase: ItemPhase::Late,
                avg_time_mins: 26.0,
                match_count: 760,
                win_count: 440,
            },
            HeroItemStat {
                item_id: truesight_core::domain::ItemId(139),
                phase: ItemPhase::Late,
                avg_time_mins: 28.5,
                match_count: 690,
                win_count: 405,
            },
            HeroItemStat {
                item_id: truesight_core::domain::ItemId(160),
                phase: ItemPhase::Late,
                avg_time_mins: 31.0,
                match_count: 620,
                win_count: 370,
            },
            HeroItemStat {
                item_id: truesight_core::domain::ItemId(141),
                phase: ItemPhase::Late,
                avg_time_mins: 33.5,
                match_count: 580,
                win_count: 350,
            },
            // Extra Late candidates attaching as 3+ variants under Late primaries.
            HeroItemStat {
                item_id: truesight_core::domain::ItemId(156),
                phase: ItemPhase::Late,
                avg_time_mins: 35.0,
                match_count: 540,
                win_count: 325,
            },
            HeroItemStat {
                item_id: truesight_core::domain::ItemId(135),
                phase: ItemPhase::Late,
                avg_time_mins: 36.0,
                match_count: 500,
                win_count: 300,
            },
            HeroItemStat {
                item_id: truesight_core::domain::ItemId(116),
                phase: ItemPhase::Late,
                avg_time_mins: 27.0,
                match_count: 490,
                win_count: 295,
            },
        ],
    ));
    repo
}

#[test]
fn paint_item_icon_fallback_draws_monogram_when_texture_is_absent() {
    use crate::gui::theme::{P_LINE, item_monogram, paint_item_icon_with_fallback};

    assert_eq!(item_monogram("Sabatons of Mordiggian"), "SM");
    assert_eq!(item_monogram("Blink"), "BL");
    assert_eq!(item_monogram("#1999"), "19");
    assert_eq!(item_monogram("Ristul's Devotion"), "RD");

    let ctx = egui::Context::default();
    let out = run_test_ui(
        &ctx,
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(120.0, 80.0))),
            ..Default::default()
        },
        |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(36.0, 26.0), egui::Sense::hover());
                paint_item_icon_with_fallback(
                    ui.painter(),
                    rect,
                    None,
                    Some("Sabatons of Mordiggian"),
                    P_LINE,
                    false,
                );
            });
        },
    );

    let mut texts = Vec::new();
    for c in &out.shapes {
        collect_painted_texts(&c.shape, &mut texts);
    }
    assert!(
        texts.iter().any(|t| t == "SM"),
        "missing texture must render uppercase monogram 'SM': {texts:?}"
    );
}

#[test]
fn build_bar_renders_four_late_items_in_2x2_grid_on_desktop() {
    let mut session = AppSession::new().unwrap();
    assert!(execute_command(&mut session, "ally 1 faceless void").unwrap());
    *session.item_repo = make_four_late_steps_mock_repo();
    session.toggle_post_draft_build_view();

    let mut app = TrueSightGuiApp::new(session, None, None);
    app.onboarding_open = false;
    let ctx = egui::Context::default();
    let out = run_test_ui(
        &ctx,
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(920.0, 420.0))),
            ..Default::default()
        },
        |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    let _ = app.render_item_build_card(ui);
                });
        },
    );

    let mut texts = Vec::new();
    for c in &out.shapes {
        collect_painted_texts(&c.shape, &mut texts);
    }
    for name in ["Mjollnir", "Butterfly", "Eye of Skadi", "Daedalus"] {
        assert!(
            texts.iter().any(|t| t == name),
            "2x2 Late grid must render '{name}': {texts:?}"
        );
    }

    let rect_of = |label: &str| {
        let mut rects = Vec::new();
        for c in &out.shapes {
            find_all_painted_text_rects(&c.shape, label, &mut rects);
        }
        rects.into_iter().next().expect(label)
    };
    let r_mjollnir = rect_of("Mjollnir");
    let r_butter = rect_of("Butterfly");
    let r_skadi = rect_of("Eye of Skadi");
    let r_daed = rect_of("Daedalus");

    // Items 0 & 1 occupy row 1 cleanly side by side; items 2 & 3 sit below on row 2.
    assert!(
        (r_mjollnir.min.y - r_butter.min.y).abs() < 4.0 && r_butter.min.x > r_mjollnir.max.x,
        "Mjollnir ({r_mjollnir:?}) and Butterfly ({r_butter:?}) must share Late row 1"
    );
    assert!(
        r_skadi.min.y > r_mjollnir.max.y + 8.0 && (r_skadi.min.y - r_daed.min.y).abs() < 4.0,
        "Eye of Skadi ({r_skadi:?}) and Daedalus ({r_daed:?}) must share Late row 2 below row 1"
    );
}

#[test]
fn overlay_build_switches_late_between_4x1_wide_and_2x2_tall_and_wraps_three_variants() {
    use crate::gui::overlay_build::{max_overlay_variant_rows, select_overlay_late_grid_2x2};

    // Pure geometry switch checks
    assert!(!select_overlay_late_grid_2x2(548.0, 90.0, 4));
    assert!(select_overlay_late_grid_2x2(408.0, 204.0, 4));
    assert!(max_overlay_variant_rows(90.0, 32.0, 15.0) >= 2);

    let mut session = AppSession::new().unwrap();
    assert!(execute_command(&mut session, "ally 1 faceless void").unwrap());
    *session.item_repo = make_four_late_steps_mock_repo();
    session.overlay_mode = true;
    session.toggle_post_draft_build_view();

    let build = session.compute_recommended_build().unwrap();
    let max_vars = build
        .steps
        .iter()
        .map(|s| s.variants.len())
        .max()
        .unwrap_or(0);
    assert!(
        max_vars >= 3,
        "fixture build should have a step with 3 variants for wrap check: {:?}",
        build.steps
    );

    let mut app = TrueSightGuiApp::new(session, None, None);
    app.onboarding_open = false;
    let ctx = egui::Context::default();

    let collect_late_timing_rects = |full: &egui::FullOutput| {
        let mut out = Vec::new();
        for t in ["26m", "29m", "31m", "34m"] {
            let mut rects = Vec::new();
            for c in &full.shapes {
                find_all_painted_text_rects(&c.shape, t, &mut rects);
            }
            out.push((t, rects));
        }
        out
    };

    // 1. Wide/low 560x145 -> 4x1 horizontal Late row (all 4 share similar Y).
    let wide_vp = vec2(560.0, 145.0);
    let wide_out = run_test_ui(
        &ctx,
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), wide_vp)),
            ..Default::default()
        },
        |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    let _ = app.render_overlay_panel(ui);
                });
        },
    );
    let wide_pills = collect_late_timing_rects(&wide_out);
    assert!(
        wide_pills.iter().all(|(_, r)| !r.is_empty()),
        "4x1 wide overlay must paint all 4 Late timing pills: {wide_pills:?}"
    );
    let y0 = wide_pills[0].1[0].min.y;
    for (lbl, rects) in &wide_pills {
        assert!(
            (rects[0].min.y - y0).abs() < 4.0,
            "4x1 wide overlay must keep Late item '{lbl}' on one row (y0={y0}, got={:?})",
            rects[0]
        );
    }

    // 2. Taller/compact 420x270 -> 2x2 Late grid + >= 2 variant rows (>= 3 variant icons rendered).
    let tall_vp = vec2(420.0, 270.0);
    let tall_out = run_test_ui(
        &ctx,
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), tall_vp)),
            ..Default::default()
        },
        |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    let _ = app.render_overlay_panel(ui);
                });
        },
    );
    let tall_pills = collect_late_timing_rects(&tall_out);
    let row1_y = tall_pills[0].1[0].min.y.min(tall_pills[1].1[0].min.y);
    let row2_y = tall_pills[2].1[0].min.y.min(tall_pills[3].1[0].min.y);
    assert!(
        row2_y > row1_y + 18.0,
        "2x2 tall overlay must place items 3-4 below items 1-2: {tall_pills:?}"
    );
    fn count_build_textures(shape: &egui::epaint::Shape) -> usize {
        match shape {
            egui::epaint::Shape::Mesh(m)
                if !matches!(m.texture_id, egui::TextureId::Managed(0)) =>
            {
                1
            }
            egui::epaint::Shape::Vec(v) => v.iter().map(count_build_textures).sum(),
            _ => 0,
        }
    }

    // Count item texture meshes across overlay: 1 starting + 8 primaries + 3 variants = 12+ textures
    // (previously capped at 1 + 6 + 2 = 9).
    let tex_count: usize = tall_out
        .shapes
        .iter()
        .map(|c| count_build_textures(&c.shape))
        .sum();
    assert!(
        tex_count >= 12,
        "expanded tall overlay must render all 8 primaries + >=3 multi-row variants (+starting), got {tex_count} textures"
    );
}

#[test]
fn build_bar_p1_p5_selector_switches_build_view_without_mutating_local_hero() {
    let mut session = make_5v5_gui_session();
    session.clear_slot_manual(truesight_core::domain::Side::Allies, 1);
    let local_hero = session.draft.allies[0]
        .expect("slot 0 must hold initial ally")
        .hero_id;
    session.local_player_hero = Some(local_hero);
    session.owned_items_owner = Some(local_hero);
    session.toggle_post_draft_build_view();
    let mut app = TrueSightGuiApp::new(session, None, None);
    let ctx = egui::Context::default();

    let run_build_bar = |app: &mut TrueSightGuiApp, events: Vec<egui::Event>| {
        let mut captured = None;
        let _ = run_test_ui(
            &ctx,
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 500.0))),
                events,
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    captured = Some(app.render_item_build_card(ui));
                });
            },
        );
        captured.expect("render_item_build_card output")
    };
    let click_build_bar = |app: &mut TrueSightGuiApp, pos: egui::Pos2| {
        for pressed in [true, false] {
            let _ = run_build_bar(
                app,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::default(),
                    },
                ],
            );
        }
    };

    let out = run_build_bar(&mut app, Vec::new());
    let p3_rect = out.ally_role_buttons[2];
    let p2_rect = out.ally_role_buttons[1];
    assert_ne!(
        p3_rect,
        Rect::NOTHING,
        "picked P3 button must have valid rect"
    );
    assert_ne!(
        p2_rect,
        Rect::NOTHING,
        "empty P2 button must have valid rect"
    );

    // Click empty P2 slot: disabled, must NOT change build_view_hero.
    click_build_bar(&mut app, p2_rect.center());
    assert_eq!(app.session.build_view_hero, None);

    // Click picked P3: switches build_view_hero while preserving local_player_hero & owner.
    click_build_bar(&mut app, p3_rect.center());
    let expected_p3 = app.session.draft.allies[2].map(|p| p.hero_id);
    assert_eq!(app.session.build_view_hero, expected_p3);
    assert_eq!(app.session.local_player_hero, Some(local_hero));
    assert_eq!(app.session.owned_items_owner, Some(local_hero));
    assert_eq!(
        app.session.draft.allies[0].map(|p| p.hero_id),
        Some(local_hero)
    );
}
