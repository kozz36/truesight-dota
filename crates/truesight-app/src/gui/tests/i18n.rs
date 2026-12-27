use super::appearance::{app, frame};
use crate::gui::i18n::{localize, messages_in};
use crate::gui::{MatrixTab, PickerTarget, TrueSightGuiApp};
use crate::session::UiLanguage;
use eframe::egui::{self, Pos2, Rect, Shape, vec2};
use std::collections::BTreeSet;
use truesight_adapters::vision::{CaptureBackendKind, CaptureRuntimeHealth};
use truesight_core::domain::{Bracket, HeroId, Side};

const TRANSLATED: [UiLanguage; 3] = [UiLanguage::Es, UiLanguage::Ru, UiLanguage::PtBr];
/// Painted text and whether it was cut: elided, or a single word broken into several rows.
type Painted = Vec<(String, bool)>;
/// Words the Dota 2 community uses untranslated, product names and units.
const SHARED: &[&str] = &[
    "TRUE",
    "SIGHT",
    "TRUESIGHT",
    "DRAFT",
    "ORACLE",
    "RADIANT",
    "DIRE",
    "META",
    "Meta",
    "CNT",
    "Cnt",
    "COUNTER",
    "COUNTERS",
    "BUILD",
    "PICKS",
    "PICK",
    "CORE",
    "COMP",
    "IMP",
    "INIT",
    "MELEE",
    "melee",
    "DEMO",
    "OVERLAY",
    "GSI",
    "STRATZ",
    "STEAM",
    "AUTO",
    "VDF",
    "PASS",
    "CLICK",
    "THROUGH",
    "Pos",
    "POS",
    "Carry",
    "CARRY",
    "Mid",
    "MID",
    "Offlane",
    "OFFLANE",
    "OFF",
    "Soft",
    "SOFT",
    "Hard",
    "HARD",
    "Sup",
    "SUP",
    "Enter",
    "ideal",
    "Overlay",
    "overlay",
    "Dota",
    "TrueSight",
    "Neutral",
    "Ctrl",
    "Shift",
    "App",
    "MANUAL",
    "CTRL",
];

fn texts(shapes: &[Shape], out: &mut Painted) {
    for shape in shapes {
        match shape {
            Shape::Text(t) => {
                let text = t.galley.text();
                let broken = t.galley.rows.len() > 1 && !text.trim().contains([' ', '\n']);
                out.push((text.to_owned(), t.galley.elided || broken));
            }
            Shape::Vec(inner) => texts(inner, out),
            _ => {}
        }
    }
}

fn painted(app: &mut TrueSightGuiApp, ctx: &egui::Context, lang: UiLanguage) -> Painted {
    app.session.ui_language = lang;
    let mut out = Vec::new();
    for _ in 0..3 {
        out.clear();
        let time = ctx.input(|i| i.time) + 0.1;
        texts(&frame(app, ctx, time, vec![]), &mut out);
    }
    out
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphabetic())
        .filter(|w| w.chars().count() >= 3)
}

type Paint = fn(&mut TrueSightGuiApp, &egui::Context, UiLanguage) -> Painted;
type View = (&'static str, fn(&mut TrueSightGuiApp));
const VIEWS: &[View] = &[
    ("empty draft", |_| {}),
    ("demo", |app| app.load_demo_5v5()),
    ("synergy", |app| {
        app.load_demo_5v5();
        app.matrix_tab = MatrixTab::Synergy;
    }),
    ("composition", |app| {
        app.load_demo_5v5();
        app.matrix_tab = MatrixTab::Comp;
    }),
    ("item build", |app| {
        app.load_demo_5v5();
        app.session.set_slot_manual(Side::Allies, 1, HeroId(11));
        app.session.toggle_post_draft_build_view();
    }),
    ("picker", |app| {
        app.picker_target = Some(PickerTarget::Slot(Side::Enemies, 2));
    }),
    ("ban picker", |app| {
        app.picker_target = Some(PickerTarget::Ban)
    }),
    ("options", |app| app.options_open = true),
    ("event", |app| {
        app.session.set_midway_view(true);
        let midway = app.session.midway.as_mut().unwrap();
        midway.add(HeroId(104));
        midway.add(HeroId(150));
    }),
];

/// Texts of the overlay in `lang`, at the size it opens with.
fn painted_overlay(app: &mut TrueSightGuiApp, ctx: &egui::Context, lang: UiLanguage) -> Painted {
    app.session.ui_language = lang;
    let input = || egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(420.0, 260.0))),
        ..Default::default()
    };
    let mut out = Vec::new();
    for _ in 0..3 {
        out.clear();
        let mut full = ctx.run_ui(input(), |ui| {
            let _ = app.render_overlay_panel(ui);
        });
        full.textures_delta.clear();
        let shapes: Vec<Shape> = full.shapes.into_iter().map(|s| s.shape).collect();
        texts(&shapes, &mut out);
    }
    out
}

/// One app per view shows every language in turn, as when the user changes it in Settings.
fn check(view: &str, prepare: fn(&mut TrueSightGuiApp), paint: Paint) {
    let (mut app, ctx) = (app(), egui::Context::default());
    prepare(&mut app);
    let names = proper_names(&app);
    let english = paint(&mut app, &ctx, UiLanguage::En);
    assert!(!english.is_empty(), "{view} paints text");
    let cut = |shown: &Painted| -> Vec<String> {
        let cut = shown.iter().filter(|(_, cut)| *cut);
        cut.map(|(text, _)| text.clone()).collect()
    };
    for lang in TRANSLATED {
        let shown = paint(&mut app, &ctx, lang);
        let left: BTreeSet<&str> = shown
            .iter()
            .filter(|(text, _)| english.iter().any(|(en, _)| en == text))
            .flat_map(|(text, _)| words(text))
            .filter(|w| !SHARED.contains(w) && !names.contains(&w.to_lowercase()))
            .collect();
        assert!(left.is_empty(), "{view} in {lang:?} still shows {left:?}");
        let (cut, allowed) = (cut(&shown), cut(&english).len());
        assert!(cut.len() <= allowed, "{view} in {lang:?} cuts {cut:?}");
    }
}

#[test]
fn every_view_is_translated_and_cuts_no_more_text_than_in_english() {
    for (view, prepare) in VIEWS {
        check(view, *prepare, painted);
    }
}

#[test]
fn both_overlays_are_translated_and_cut_no_more_text_than_in_english() {
    for (view, prepare) in VIEWS
        .iter()
        .filter(|v| ["demo", "item build", "event"].contains(&v.0))
    {
        check(&format!("{view} overlay"), *prepare, painted_overlay);
    }
}

/// Words of hero, item, skill and theme names, which stay as the game writes them.
fn proper_names(app: &TrueSightGuiApp) -> BTreeSet<String> {
    let heroes = (0..200).filter_map(|id| app.session.matrix.hero(HeroId(id)));
    let mut names: Vec<String> = heroes.map(|h| h.display_name.clone()).collect();
    let catalog = &app.session.item_repo;
    for id in 0..3000 {
        use truesight_core::{domain::ItemId, ports::ItemMetaRepository};
        names.extend(
            catalog
                .item_catalog(ItemId(id))
                .map(|e| e.display_name.clone()),
        );
    }
    for build in (0..200).filter_map(|id| truesight_adapters::midway::build(HeroId(id))) {
        names.extend(build.skills.iter().map(|(_, name)| name.to_string()));
    }
    names.push(
        "Gem of True Sight Bloodstone Octarine Core Aghanim's Scepter Ethereal Blade Aether Lens"
            .into(),
    );
    names
        .iter()
        .flat_map(|n| words(n))
        .map(str::to_lowercase)
        .collect()
}

#[test]
fn every_message_keeps_its_values_in_every_language() {
    for lang in TRANSLATED {
        for (en, translated) in messages_in(lang) {
            assert_eq!(
                en.matches("{}").count(),
                translated.matches("{}").count(),
                "{lang:?}: {en}"
            );
        }
    }
}

#[test]
fn messages_from_the_session_and_the_adapters_are_translated_with_their_values() {
    let es = |text: &str| localize(UiLanguage::Es, text).into_owned();
    assert_eq!(
        es("DB [Meta: 2h ago | Player #101: embedded] · sync failed"),
        "BD [Meta: hace 2 h | Jugador #101: incluida] · falló la sincronización"
    );
    assert_eq!(
        es("Picked Anti-Mage into Ally P3."),
        "Anti-Mage elegido como aliado P3."
    );
    assert_eq!(
        localize(UiLanguage::En, "Player: unlinked"),
        "Player: unlinked"
    );
    assert_eq!(
        es("disk full"),
        "disk full",
        "unknown texts stay as they are"
    );
    assert_eq!(es(""), "");

    // Texts taken from their producers, so a reworded message fails here.
    let session = crate::AppSession::new().unwrap();
    let mut produced = vec![
        session.db_status.clone(),
        session.last_gsi_state.clone(),
        session.vision_detail.clone(),
        session.vision_status.clone(),
        crate::gui::viewmodel::COMP_RULES[0].0.into(),
    ];
    for health in [
        CaptureRuntimeHealth::WaitingForGame,
        CaptureRuntimeHealth::Capturing,
        CaptureRuntimeHealth::Suppressed,
        CaptureRuntimeHealth::CaptureError("X".into()),
    ] {
        produced.push(health.status_badge(CaptureBackendKind::X11));
        produced.push(health.summary());
    }
    produced.extend(
        crate::gui::viewmodel::COMP_RULES
            .iter()
            .map(|r| r.0.to_owned()),
    );
    produced.extend(Bracket::ALL.iter().map(|b| b.label().to_owned()));
    for lang in TRANSLATED {
        for text in &produced {
            assert_ne!(&*localize(lang, text), text.as_str(), "{lang:?}");
        }
    }
}

fn es(text: &str) -> String {
    localize(UiLanguage::Es, text).into_owned()
}

#[test]
fn unknown_and_partial_messages_are_left_alone() {
    for text in [
        "",
        " ",
        "{}",
        "{",
        "Picked {",
        "Picked into Ally P1.",
        "Sync notice:",
        "DB [Meta: ]",
        "herald",
        "Herald ",
        "Hero Picked Anti-Mage into Ally P3.",
        "Lina + Lion",
    ] {
        assert_eq!(es(text), text);
    }
}

#[test]
fn values_with_braces_or_template_text_survive() {
    assert_eq!(es("LISTENING on {}"), "ESCUCHANDO en {}");
    assert_eq!(es("Picked {} into Ally P3."), "{} elegido como aliado P3.");
    let nested = "Sync notice: ".repeat(200) + "x" + &" (using last valid model)".repeat(200);
    assert!(es(&nested).contains('x'));
}

#[test]
fn every_part_of_a_sync_report_is_translated() {
    assert_eq!(
        es("Synced OpenDota: heroStats (24h TTL) + STRATZ synergy + player comfort (1h TTL)."),
        "OpenDota sincronizado: estadísticas de héroes (24 h) + sinergia de STRATZ + confort del jugador (1 h)."
    );
    assert_eq!(
        es("Synced: itemBuilds (24h TTL) (partial: meta: timeout; player: HTTP 500)."),
        "Sincronizado: builds de ítems (24 h) (parcial: meta: timeout; jugador: HTTP 500)."
    );
}
