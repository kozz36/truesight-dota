//! Arrangement of the event overlay: joining, taking out and saving its pieces.

use crate::session::MidwaySection::*;
use crate::session::{
    Dock, ItemsView, MidwayFrame, MidwayLayout, MidwaySection, PurchasesView, RecipesView,
    UiConfig, load_ui_config_from_dir,
};

/// Columns of every panel.
fn columns(layout: &MidwayLayout) -> Vec<Vec<Vec<MidwaySection>>> {
    let panels = layout.panels().iter();
    panels.map(|panel| panel.columns.clone()).collect()
}

#[test]
fn it_starts_joined_and_a_piece_taken_out_keeps_the_frame_of_its_panel() {
    let mut layout = MidwayLayout::default();
    assert!(layout.is_joined());
    assert_eq!(layout.common_frame(), Some(MidwayFrame::Full));
    layout.set_frame(0, MidwayFrame::Thin);
    let loose = layout.take_out(Skills, (40.0, 60.0));
    assert!(!layout.is_joined());
    let piece = &layout.panels()[loose];
    assert_eq!((piece.pos, piece.frame), ((40.0, 60.0), MidwayFrame::Thin));
    assert_eq!(piece.columns, [[Skills]]);

    layout.set_frame(loose, MidwayFrame::Bare);
    assert_eq!(layout.common_frame(), None);
    assert_eq!(layout.panels()[0].frame, MidwayFrame::Thin);
    layout.set_all_frames(MidwayFrame::Full);
    assert_eq!(layout.common_frame(), Some(MidwayFrame::Full));

    layout.join_all();
    assert_eq!(layout, MidwayLayout::default());
}

#[test]
fn pieces_join_beside_or_within_and_take_the_frame_of_their_new_panel() {
    let mut layout = MidwayLayout::default();
    let items = layout.take_out(Items, (0.0, 0.0));
    layout.set_frame(items, MidwayFrame::Thin);
    let skills = layout.take_out(Skills, (0.0, 0.0));
    let beside = Dock::Beside {
        panel: items,
        column: 1,
    };
    layout.join(skills, beside);
    assert_eq!(layout.panels()[items].columns, [[Items], [Skills]]);
    assert_eq!(layout.panels()[items].frame, MidwayFrame::Thin);

    // The pair goes as one into a column of the main panel.
    let within = Dock::Within {
        panel: 0,
        column: 0,
        row: 1,
    };
    layout.join(items, within);
    assert!(layout.is_joined());
    let expected = [
        vec![Team, Items, Skills, NextHeroes, Recipes],
        vec![Shop, Purchases],
    ];
    assert_eq!(layout.panels()[0].columns, expected);

    // The last section of a column takes the column away; the main panel stays without any.
    layout.split_all(|_| (0.0, 0.0));
    assert_eq!(layout.panels().len(), 1 + MidwaySection::ALL.len());
    assert!(layout.panels()[0].columns.is_empty());
    let team = layout.place(Team).panel;
    layout.join(team, within);
    assert_eq!(layout.panels()[0].columns, [[Team]]);
    layout.join(0, beside);
    assert_eq!(
        layout.panels()[0].columns,
        [[Team]],
        "the main panel never joins another"
    );
}

#[test]
fn the_arrangement_of_the_overlay_survives_a_restart() {
    let dir = std::env::temp_dir().join(format!("truesight_layout_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut session = super::midway::session();
    session.enable_config_persistence_for_path(dir.join("config.toml"));
    let mut layout = session.midway_layout.clone();
    let items = layout.take_out(Items, (1210.0, 480.0));
    layout.set_frame(items, MidwayFrame::Thin);
    layout.set_zoom(items, 1.25);
    let skills = layout.take_out(Skills, (0.0, 0.0));
    let beside = Dock::Beside {
        panel: items,
        column: 1,
    };
    layout.join(skills, beside);
    layout.toggle(Shop);
    layout.turn(Team);
    layout.turn(Items);
    layout.turn(Purchases);
    session.set_midway_layout(layout.clone());
    let read = load_ui_config_from_dir(&dir).midway_layout;
    assert_eq!(read, layout);
    assert!(!read.is_shown(Shop) && read.is_turned(Team));
    assert_eq!(read.items, ItemsView::OneRow);
    assert_eq!(read.purchases, PurchasesView::One);
    // Arrangements saved before the choice existed show three.
    let before = MidwayLayout::parse("2;items one;recipes 3;hidden ;turned ;full 0 0 1.00 team");
    assert_eq!(before.purchases, PurchasesView::Three);
    assert_eq!(UiConfig::default().midway_layout, MidwayLayout::default());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn saved_lists_of_earlier_versions_keep_their_order_and_what_was_hidden() {
    let untouched = MidwayLayout::parse("\"team,next,shop,buy,items,skills\"");
    assert_eq!(untouched, MidwayLayout::default());
    let mut hidden = MidwayLayout::default();
    hidden.toggle(NextHeroes);
    assert_eq!(MidwayLayout::parse("team,-next,shop,items,skills"), hidden);
    // Repeated, unknown and missing names cannot lose a section.
    let read = MidwayLayout::parse("-items,items,?,shop");
    let order = vec![Purchases, Items, Shop, Team, NextHeroes, Recipes, Skills];
    assert_eq!(columns(&read), [[order]]);
    assert!(!read.is_shown(Items) && read.is_shown(Shop));
}

#[test]
fn a_damaged_arrangement_still_has_every_section_once() {
    for raw in [
        "",
        "2;",
        "2;full",
        "2;items ?;hidden ?;turned items;thin nan 0 1 team",
        "2;full 0 0 1.00 ;bare 5 5 9.00 skills/skills//team;thin 1 1 1 ?",
    ] {
        let layout = MidwayLayout::parse(raw);
        let mut all: Vec<_> = layout.panels().iter().flat_map(|p| p.sections()).collect();
        assert_eq!(all.len(), MidwaySection::ALL.len(), "{raw}: {layout:?}");
        all.sort_by_key(|section| MidwaySection::ALL.iter().position(|one| one == section));
        assert_eq!(all, MidwaySection::ALL, "{raw}");
        let loose = &layout.panels()[1..];
        assert!(
            loose
                .iter()
                .all(|panel| panel.zoom <= 1.6 && !panel.columns.is_empty())
        );
        assert_eq!(MidwayLayout::parse(&layout.to_config()), layout, "{raw}");
    }
}

#[test]
fn a_name_repeated_in_a_damaged_arrangement_is_undone_with_one_click() {
    let raw = "2;hidden shop,shop;turned team,team;full 0 0 1 team";
    let mut layout = MidwayLayout::parse(raw);
    layout.toggle(MidwaySection::Shop);
    layout.turn(MidwaySection::Team);
    assert!(layout.is_shown(MidwaySection::Shop));
    assert!(!layout.is_turned(MidwaySection::Team));
}

#[test]
fn recipes_view_cycles_and_round_trips_while_old_configs_default_to_top3() {
    let mut layout = MidwayLayout::default();
    assert_eq!(layout.recipes, RecipesView::Top3);

    layout.turn(Recipes);
    assert_eq!(layout.recipes, RecipesView::Top6);
    layout.turn(Recipes);
    assert_eq!(layout.recipes, RecipesView::Relevant);
    layout.turn(Recipes);
    assert_eq!(layout.recipes, RecipesView::All);
    layout.turn(Recipes);
    assert_eq!(layout.recipes, RecipesView::Top3);

    layout.turn(Recipes);
    layout.turn(Recipes);
    assert_eq!(layout.recipes, RecipesView::Relevant);
    let saved = layout.to_config();
    assert!(saved.contains("recipes relevant"), "{saved}");
    assert_eq!(MidwayLayout::parse(&saved), layout);

    let legacy =
        "2;items two;hidden ;turned ;full 0 0 1.00 team,next,recipes/shop,buy,items,skills";
    assert_eq!(MidwayLayout::parse(legacy).recipes, RecipesView::Top3);
}
