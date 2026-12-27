//! Embedded hero statistics and the generated snapshot tables.

use crate::meta_repo::SeededMetaRepository;
use truesight_core::domain::{Bracket, DraftPick, DraftState, HeroId, Role};
use truesight_core::math::{ModelWeights, recommend_heroes};
use truesight_core::ports::StatsRepository;

#[test]
fn seeded_meta_repository_loads_heroes_and_matchup_deltas() {
    let repo = SeededMetaRepository::new();
    let matrix = repo.load_matrix(Bracket::Immortal).unwrap();

    // Anti-Mage (1) vs Medusa (94) should have strong positive counter delta
    let cell = matrix.cell(HeroId(1), HeroId(94));
    assert!(
        cell.counter_delta > 0.04,
        "Anti-Mage should counter Medusa: {}",
        cell.counter_delta
    );

    // Earthshaker (7) vs Phantom Lancer (12)
    let es_pl = matrix.cell(HeroId(7), HeroId(12));
    assert!(es_pl.counter_delta > 0.03);

    // Strict antisymmetry & symmetry across pairs
    let medusa_am = matrix.cell(HeroId(94), HeroId(1));
    assert!(
        (cell.counter_delta + medusa_am.counter_delta).abs() < 1e-6,
        "Counter matrix must be strictly antisymmetric: {} vs {}",
        cell.counter_delta,
        medusa_am.counter_delta
    );
    assert!(
        (cell.synergy_delta - medusa_am.synergy_delta).abs() < 1e-6,
        "Synergy matrix must be strictly symmetric: {} vs {}",
        cell.synergy_delta,
        medusa_am.synergy_delta
    );

    // Recommend Carry when enemy picked Medusa (94) and Storm Spirit (17)
    let mut draft = DraftState {
        target_role: Role::Carry,
        ..DraftState::default()
    };
    draft
        .set_enemy(
            0,
            Some(DraftPick {
                hero_id: HeroId(94),
                role: Some(Role::Carry),
            }),
        )
        .unwrap();
    draft
        .set_enemy(
            1,
            Some(DraftPick {
                hero_id: HeroId(17),
                role: Some(Role::Mid),
            }),
        )
        .unwrap();

    let recs = recommend_heroes(&draft, &matrix, &ModelWeights::default(), 10);
    // Verify role purity: Spirit Breaker (71), Leshrac (52), Mirana (9), Kunkka (23) must not appear in Pos 1 Carry
    for r in &recs {
        assert!(
            ![HeroId(71), HeroId(52), HeroId(9), HeroId(23)].contains(&r.hero_id),
            "Non-Pos1 hero {:?} leaked into Carry recommendations",
            r.hero_id
        );
    }

    // Verify exact projection identity: picking #1 recommendation into A1 yields exact Projected Win%
    let top_pick = &recs[0];
    let mut picked_draft = draft;
    picked_draft
        .set_ally(
            0,
            Some(DraftPick {
                hero_id: top_pick.hero_id,
                role: Some(Role::Carry),
            }),
        )
        .unwrap();
    let eval_after =
        truesight_core::math::evaluate_draft_5v5(&picked_draft, &matrix, &ModelWeights::default());
    assert!(
        (eval_after.ally_win_probability - top_pick.projected_win_probability).abs() < 1e-6,
        "Header win% ({}) must exactly match Projected Win% ({})",
        eval_after.ally_win_probability,
        top_pick.projected_win_probability
    );
    assert!(
        (eval_after.ally_counter_avg[0].unwrap() - top_pick.counter_delta_sum).abs() < 1e-6,
        "Row Avg Counter must exactly match vs Picked Enemies"
    );
    assert_eq!(
        matrix.heroes().count(),
        128,
        "All 128 official OpenDota heroes must be loaded"
    );
    // Verify arbitrary non-curated heroes (e.g. Slardar=28 vs Silencer=75, Enigma=33 vs Necrophos=36)
    // have populated non-zero empirical counter & synergy deltas from the 15,966-pair table.
    let slardar_vs_silencer = matrix.cell(HeroId(28), HeroId(75));
    assert!(
        slardar_vs_silencer.vs_matches > 0 && slardar_vs_silencer.counter_delta.abs() > 0.0001,
        "Slardar vs Silencer must have empirical matchup data: {:?}",
        slardar_vs_silencer
    );
    let fv_with_enigma = matrix.cell(HeroId(41), HeroId(33));
    assert!(
        fv_with_enigma.with_matches > 0 && fv_with_enigma.synergy_delta.abs() > 0.0001,
        "Faceless Void + Enigma must have empirical synergy data: {:?}",
        fv_with_enigma
    );
}

#[test]
fn eight_individual_brackets_dynamically_update_meta_counter_and_synergy_edges() {
    assert_eq!(
        Bracket::ALL.len(),
        8,
        "All 8 individual Dota 2 medals (Herald..Immortal) must be exposed"
    );
    assert_eq!(Bracket::Herald.label(), "Herald");
    assert_eq!(Bracket::Guardian.label(), "Guardian");
    assert_eq!(Bracket::Crusader.label(), "Crusader");
    assert_eq!(Bracket::Archon.label(), "Archon");
    assert_eq!(Bracket::Legend.label(), "Legend");
    assert_eq!(Bracket::Ancient.label(), "Ancient");
    assert_eq!(Bracket::Divine.label(), "Divine");
    assert_eq!(Bracket::Immortal.label(), "Immortal");

    let repo = SeededMetaRepository::new();
    let weights = ModelWeights::default();

    // Build the exact 5v5 draft from user simulation:
    // Allies: Faceless Void (41), Invoker (74), Magnus (97), Spirit Breaker (71), Crystal Maiden (5)
    // Enemies: Medusa (94), Storm Spirit (17), Axe (2), Shadow Demon (79), Abaddon (102)
    let mut base_draft = DraftState::default();
    for (slot, (hid, role)) in [
        (HeroId(41), Role::Carry),
        (HeroId(74), Role::Mid),
        (HeroId(97), Role::Offlane),
        (HeroId(71), Role::SoftSupport),
        (HeroId(5), Role::HardSupport),
    ]
    .into_iter()
    .enumerate()
    {
        base_draft
            .set_ally(
                slot,
                Some(DraftPick {
                    hero_id: hid,
                    role: Some(role),
                }),
            )
            .unwrap();
    }
    for (slot, (hid, role)) in [
        (HeroId(94), Role::Carry),
        (HeroId(17), Role::Mid),
        (HeroId(2), Role::Offlane),
        (HeroId(79), Role::SoftSupport),
        (HeroId(102), Role::HardSupport),
    ]
    .into_iter()
    .enumerate()
    {
        base_draft
            .set_enemy(
                slot,
                Some(DraftPick {
                    hero_id: hid,
                    role: Some(role),
                }),
            )
            .unwrap();
    }

    let m_herald = repo.load_matrix(Bracket::Herald).unwrap();
    let m_legend = repo.load_matrix(Bracket::Legend).unwrap();
    let m_divine = repo.load_matrix(Bracket::Divine).unwrap();
    let m_immortal = repo.load_matrix(Bracket::Immortal).unwrap();

    let eval_herald = truesight_core::math::evaluate_draft_5v5(&base_draft, &m_herald, &weights);
    let eval_legend = truesight_core::math::evaluate_draft_5v5(&base_draft, &m_legend, &weights);
    let eval_divine = truesight_core::math::evaluate_draft_5v5(&base_draft, &m_divine, &weights);
    let eval_immortal =
        truesight_core::math::evaluate_draft_5v5(&base_draft, &m_immortal, &weights);

    // Adjacent high-MMR medals (Divine -> Immortal) must progress smoothly without >3% cliff jumps
    assert!(
        (eval_divine.ally_win_probability - eval_immortal.ally_win_probability).abs() < 0.03,
        "Divine ({}) and Immortal ({}) must not have an artificial cliff jump from tiny pro samples",
        eval_divine.ally_win_probability,
        eval_immortal.ally_win_probability
    );

    // Meta edge, Counter edge, Synergy edge, and Win Probability must all change across brackets
    assert!(
        (eval_herald.total_meta_edge - eval_immortal.total_meta_edge).abs() > 0.001,
        "Meta edge must differ between Herald and Immortal"
    );
    assert!(
        (eval_herald.total_counter_edge - eval_immortal.total_counter_edge).abs() > 0.001,
        "Counter edge must differ between Herald ({}) and Immortal ({})",
        eval_herald.total_counter_edge,
        eval_immortal.total_counter_edge
    );
    assert!(
        (eval_herald.total_synergy_edge - eval_immortal.total_synergy_edge).abs() > 0.0002,
        "Synergy edge must differ between Herald ({}) and Immortal ({})",
        eval_herald.total_synergy_edge,
        eval_immortal.total_synergy_edge
    );
    assert!(
        (eval_legend.ally_win_probability - eval_immortal.ally_win_probability).abs() > 0.001,
        "Overall win probability must differ between Legend and Immortal"
    );

    // Verify strict antisymmetry and symmetry in all brackets
    for bracket in Bracket::ALL {
        let mat = repo.load_matrix(bracket).unwrap();
        let ab = mat.cell(HeroId(41), HeroId(94));
        let ba = mat.cell(HeroId(94), HeroId(41));
        assert!(
            (ab.counter_delta + ba.counter_delta).abs() < 1e-6,
            "Antisymmetry violated in {:?}",
            bracket
        );
        assert!(
            (ab.synergy_delta - ba.synergy_delta).abs() < 1e-6,
            "Symmetry violated in {:?}",
            bracket
        );
    }
}

#[test]
fn default_seeded_repository_has_zero_personal_comfort_for_open_source_neutrality() {
    let repo = SeededMetaRepository::new();
    let mat = repo.load_matrix(Bracket::Legend).unwrap();
    assert_eq!(mat.heroes().count(), 128);
    for hero in mat.heroes() {
        assert_eq!(
            hero.personal_matches, 0,
            "Public snapshot hero {} must have 0 personal_matches",
            hero.display_name
        );
        assert_eq!(
            hero.personal_wins, 0,
            "Public snapshot hero {} must have 0 personal_wins",
            hero.display_name
        );
        assert_eq!(
            hero.comfort_delta(),
            0.0,
            "Public snapshot hero {} must have 0.0 comfort_delta",
            hero.display_name
        );
    }
}

#[test]
fn comfort_v3_snapshot_demotes_inactive_antimage_and_juggernaut_below_active_pool() {
    use crate::sync::parse_player_comfort_with_matches_json;

    // Synthetic Comfort v3 fixture: Tiny & Hoodwink actively played & winning;
    // Dawnbreaker & Lifestealer moderately practiced & winning;
    // Anti-Mage unplayed for ~302 days; Juggernaut 2W-5L in recent matches.
    let now_ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let stale_ts = now_ts - 302 * 86_400;
    let recent_ts = now_ts - 3 * 86_400;

    let heroes_json = format!(
        r#"[
            {{"hero_id": 19, "last_played": {recent_ts}, "games": 70, "win": 44}},
            {{"hero_id": 123, "last_played": {recent_ts}, "games": 65, "win": 41}},
            {{"hero_id": 135, "last_played": {recent_ts}, "games": 20, "win": 13}},
            {{"hero_id": 54, "last_played": {recent_ts}, "games": 20, "win": 13}},
            {{"hero_id": 1, "last_played": {stale_ts}, "games": 8, "win": 6}},
            {{"hero_id": 8, "last_played": {recent_ts}, "games": 18, "win": 8}}
        ]"#
    );

    let mut match_objs = Vec::new();
    for k in 0..45_u64 {
        let st = now_ts - k * 2 * 86_400;
        let rad_win = if k < 32 { "true" } else { "false" };
        match_objs.push(format!(
            r#"{{"hero_id": 19, "start_time": {st}, "player_slot": 0, "radiant_win": {rad_win}}}"#
        ));
        match_objs.push(format!(
            r#"{{"hero_id": 123, "start_time": {st}, "player_slot": 0, "radiant_win": {rad_win}}}"#
        ));
    }
    for k in 0..16_u64 {
        let st = now_ts - k * 3 * 86_400;
        let rad_win = if k < 12 { "true" } else { "false" };
        match_objs.push(format!(
            r#"{{"hero_id": 135, "start_time": {st}, "player_slot": 0, "radiant_win": {rad_win}}}"#
        ));
        match_objs.push(format!(
            r#"{{"hero_id": 54, "start_time": {st}, "player_slot": 0, "radiant_win": {rad_win}}}"#
        ));
    }
    for k in 0..7_u64 {
        let st = now_ts - k * 4 * 86_400;
        let rad_win = if k < 2 { "true" } else { "false" };
        match_objs.push(format!(
            r#"{{"hero_id": 8, "start_time": {st}, "player_slot": 0, "radiant_win": {rad_win}}}"#
        ));
    }
    let matches_json = format!("[{}]", match_objs.join(","));

    let mut repo = SeededMetaRepository::new();
    repo.custom_personal_pool =
        parse_player_comfort_with_matches_json(&heroes_json, Some(&matches_json));
    let mat = repo.load_matrix(Bracket::Legend).unwrap();

    let tiny = mat.hero(HeroId(19)).unwrap().comfort_delta();
    let hoodwink = mat.hero(HeroId(123)).unwrap().comfort_delta();
    let dawnbreaker = mat.hero(HeroId(135)).unwrap().comfort_delta();
    let lifestealer = mat.hero(HeroId(54)).unwrap().comfort_delta();
    let antimage = mat.hero(HeroId(1)).unwrap().comfort_delta();
    let juggernaut = mat.hero(HeroId(8)).unwrap().comfort_delta();

    assert!(
        tiny >= 0.04 && hoodwink >= 0.04,
        "Active high-volume comfort heroes (Tiny={tiny}, Hoodwink={hoodwink}) must be >= +4.0%"
    );
    assert!(
        dawnbreaker > 0.015 && lifestealer > 0.015,
        "Active practiced heroes (Dawnbreaker={dawnbreaker}, Lifestealer={lifestealer}) must exceed +1.5%"
    );
    assert_eq!(
        antimage, 0.0,
        "Anti-Mage (unplayed for 10 months / 302d) must decay to 0.0 comfort: {antimage}"
    );
    assert!(
        juggernaut <= 0.0,
        "Juggernaut (2W-5L in recent matches) must not have positive comfort: {juggernaut}"
    );
}

#[test]
fn stratz_synergy_override_updates_matchup_matrix_while_preserving_symmetry() {
    use crate::sync::parse_stratz_with_synergy_json;

    let stratz_json = r#"[
        {"heroId1": 1, "heroId2": 97, "synergy": 4.2, "matchCount": 12500}
    ]"#;
    let parsed = parse_stratz_with_synergy_json(stratz_json);
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].0, HeroId(1));
    assert_eq!(parsed[0].1, HeroId(97));

    let mut repo = SeededMetaRepository::new();
    repo.custom_pair_synergy = parsed;

    let mat = repo.load_matrix(Bracket::Immortal).unwrap();
    let ab = mat.cell(HeroId(1), HeroId(97));
    let ba = mat.cell(HeroId(97), HeroId(1));
    assert!(
        ab.synergy_delta > 0.035 && ab.with_matches == 12500,
        "STRATZ empirical synergy override must update pair synergy & with_matches: {ab:?}"
    );
    assert!(
        (ab.synergy_delta - ba.synergy_delta).abs() < 1e-6,
        "STRATZ synergy override must preserve strict synergy symmetry"
    );
    assert!(
        (ab.counter_delta + ba.counter_delta).abs() < 1e-6,
        "STRATZ synergy override must preserve strict counter antisymmetry"
    );
}

// --- Embedded OpenDota snapshots (patch refresh, issue #112) -------------------------------------

const GENERATED_SNAPSHOT_SOURCES: [(&str, &str); 3] = [
    ("snapshot_data.rs", include_str!("../snapshot_data.rs")),
    ("snapshot_pairs.rs", include_str!("../snapshot_pairs.rs")),
    (
        "item_catalog_data.rs",
        include_str!("../item_catalog_data.rs"),
    ),
];

fn is_iso_date(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
}

#[test]
fn generated_snapshot_headers_record_source_patch_and_fetch_date() {
    let mut provenance = Vec::new();
    for (name, source) in GENERATED_SNAPSHOT_SOURCES {
        let header: Vec<&str> = source.lines().take_while(|l| l.starts_with("//")).collect();
        assert!(
            header
                .first()
                .is_some_and(|l| l.contains("cargo xtask snapshots generate")),
            "{name} must name its generator in the header: {header:?}"
        );
        let line = header
            .iter()
            .find(|l| l.contains("patch "))
            .unwrap_or_else(|| panic!("{name} header must record the source patch: {header:?}"));
        let patch = line
            .split("patch ")
            .nth(1)
            .and_then(|r| r.split_whitespace().next())
            .unwrap_or("");
        assert!(
            patch.split_once('.').is_some_and(|(maj, min)| {
                !maj.is_empty()
                    && !min.is_empty()
                    && (maj.chars().chain(min.chars())).all(|c| c.is_ascii_digit())
            }),
            "{name}: bad patch '{patch}'"
        );
        let fetched = line
            .split("fetched ")
            .nth(1)
            .map_or("", |r| r.trim_end_matches('.'));
        assert!(is_iso_date(fetched), "{name}: bad fetch date '{fetched}'");
        provenance.push((patch.to_string(), fetched.to_string()));
    }
    assert!(
        provenance.windows(2).all(|w| w[0] == w[1]),
        "all generated tables must come from the same capture: {provenance:?}"
    );
}

#[test]
fn embedded_hero_snapshot_covers_every_live_hero_and_matches_the_runtime_parser() {
    use crate::snapshot_data::OPENDOTA_HERO_SNAPSHOT;
    let live = crate::sync::parse_hero_stats_json(include_str!(
        "../../../../data/opendota_hero_stats.json"
    ));
    assert!(
        live.len() >= 127,
        "committed heroStats capture lists {} heroes",
        live.len()
    );
    assert_eq!(
        OPENDOTA_HERO_SNAPSHOT.len(),
        live.len(),
        "one row per live hero"
    );
    assert!(
        OPENDOTA_HERO_SNAPSHOT.windows(2).all(|w| w[0].id < w[1].id),
        "rows must be sorted by unique hero id"
    );
    for (hero, live_wrs, live_trend) in &live {
        let row = OPENDOTA_HERO_SNAPSHOT
            .iter()
            .find(|r| r.id == hero.0)
            .unwrap_or_else(|| panic!("hero {} has no embedded row", hero.0));
        for (tier, (embedded, runtime)) in row
            .bracket_winrates
            .iter()
            .zip(live_wrs)
            .take(7)
            .enumerate()
        {
            assert!(
                (embedded - runtime).abs() < 1.1e-4,
                "hero {} tier {tier}: embedded {embedded} vs runtime {runtime}",
                hero.0
            );
        }
        assert!(
            (row.trend_delta - live_trend).abs() < 1.1e-4,
            "hero {} trend",
            hero.0
        );
        assert!(
            (0.38..=0.60).contains(&row.bracket_winrates[7]),
            "hero {} Immortal slot",
            hero.0
        );
        assert!(
            !row.primary_roles.is_empty(),
            "hero {} needs at least one role",
            hero.0
        );
        assert_eq!(
            (row.personal_matches, row.personal_wins, row.comfort_decay),
            (0, 0, 0.0),
            "hero {}: no personal data may be embedded",
            hero.0
        );
    }
}

#[test]
fn embedded_pair_table_keeps_antisymmetric_counters_and_zero_mean_symmetric_synergy() {
    use crate::snapshot_data::OPENDOTA_HERO_SNAPSHOT;
    use crate::snapshot_pairs::OPENDOTA_CALIBRATED_PAIRS;
    use std::collections::HashMap;
    let cells: HashMap<(u16, u16), (i16, i16, u32)> = OPENDOTA_CALIBRATED_PAIRS
        .iter()
        .map(|&(a, b, c, s, v)| ((a, b), (c, s, v)))
        .collect();
    assert_eq!(
        cells.len(),
        OPENDOTA_CALIBRATED_PAIRS.len(),
        "no duplicated pair rows"
    );
    let heroes = OPENDOTA_HERO_SNAPSHOT.len();
    assert_eq!(
        cells.len(),
        heroes * (heroes - 1),
        "an ordered pair for every hero combination, no diagonal"
    );
    let mut synergy_sum: HashMap<u16, i64> = HashMap::new();
    for (&(a, b), &(counter, synergy, vs)) in &cells {
        let mirror = cells
            .get(&(b, a))
            .unwrap_or_else(|| panic!("({a}, {b}) has no mirror"));
        assert_eq!(counter, -mirror.0, "counter antisymmetry at ({a}, {b})");
        assert_eq!(synergy, mirror.1, "synergy symmetry at ({a}, {b})");
        assert_eq!(vs, mirror.2, "vs_matches symmetry at ({a}, {b})");
        assert!(
            vs >= 1 && counter.abs() <= 800,
            "({a}, {b}) out of range: {counter} bp, {vs} games"
        );
        *synergy_sum.entry(a).or_default() += i64::from(synergy);
    }
    for row in OPENDOTA_HERO_SNAPSHOT {
        let mean = synergy_sum[&row.id] as f64 / (heroes - 1) as f64;
        assert!(
            mean.abs() <= 1.5,
            "synergy row of hero {} must be zero-mean, got {mean:.2} bp",
            row.id
        );
    }
}
