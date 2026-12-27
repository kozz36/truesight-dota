use crate::catalog::{self, CatalogRow};
use crate::fetch::{latest_patch, matchups_text, slim_matchups, trim_items, utc_date};
use crate::generate::{check_all, generate, validate_pairs};
use crate::heroes::{self, role_offsets};
use crate::inputs::{Matchup, PairPriors, RawItem, workspace_root};
use crate::pairs::{self, PairRow, build_pairs, counter_bp};
use serde_json::json;
use std::collections::BTreeMap;

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

/// `(opponent, games, wins)` rows of one hero's capture.
type Rows<'a> = &'a [(u16, u32, u32)];

fn matchups(rows: &[(u16, Rows)]) -> BTreeMap<u16, Vec<Matchup>> {
    rows.iter()
        .map(|(hero, list)| {
            (
                *hero,
                list.iter()
                    .map(|&(opponent, games, wins)| Matchup {
                        opponent,
                        games,
                        wins,
                    })
                    .collect(),
            )
        })
        .collect()
}

#[test]
fn committed_snapshots_match_the_generator_byte_for_byte() {
    check_all(&workspace_root())
        .expect("embedded tables must equal `cargo xtask snapshots generate`");
}

#[test]
fn generated_pair_table_keeps_the_statistical_invariants() {
    let generated = generate(&workspace_root()).expect("generate");
    let (_, content) = generated
        .files
        .iter()
        .find(|(p, _)| p.ends_with("snapshot_pairs.rs"))
        .unwrap();
    let rows: Vec<PairRow> = content
        .lines()
        .filter_map(|l| {
            let nums: Vec<i64> = l
                .trim()
                .strip_prefix('(')?
                .strip_suffix("),")?
                .split(',')
                .map(|n| n.trim().parse().unwrap())
                .collect();
            Some(PairRow {
                a: nums[0] as u16,
                b: nums[1] as u16,
                counter_bp: nums[2] as i16,
                synergy_bp: nums[3] as i16,
                vs_matches: nums[4] as u32,
            })
        })
        .collect();
    assert!(
        rows.len() >= 127 * 126,
        "every ordered hero pair needs a row"
    );
    validate_pairs(&rows).expect("antisymmetric counters, symmetric zero-mean synergy");
}

#[test]
fn counter_is_zero_when_the_observed_rate_matches_the_strength_gap() {
    // 50 of 100 against an equally strong hero is a perfectly neutral matchup.
    assert_eq!(counter_bp(50, 100, 0.02, 0.02), 0);
    // The same 50% against a weaker hero is a *loss* of the expected edge, so negative.
    assert!(counter_bp(50, 100, 0.05, 0.0) < 0);
}

#[test]
fn counter_is_shrunk_by_sample_size_and_clamped() {
    let small = counter_bp(3, 4, 0.0, 0.0);
    let large = counter_bp(750, 1000, 0.0, 0.0);
    assert!(
        small.abs() < large.abs(),
        "tiny samples must move the counter less"
    );
    assert_eq!(counter_bp(1_000_000, 1_000_000, 0.0, 0.0), 750);
    assert_eq!(counter_bp(0, 1_000_000, 0.0, 0.0), -750);
}

#[test]
fn build_pairs_mirrors_counters_even_when_captures_disagree() {
    // Hero 1's capture says 60/100, hero 2's says 55/100: they still must negate each other.
    let m = matchups(&[(1, &[(2, 100, 60)]), (2, &[(1, 100, 55)]), (3, &[])]);
    let priors = PairPriors {
        counter_overrides: vec![],
        synergy: vec![(1, 2, 40), (1, 3, -40), (2, 3, 0)],
    };
    let (rows, report) = build_pairs(&[1, 2, 3], &m, &priors);
    assert_eq!(rows.len(), 6);
    let get = |a, b| *rows.iter().find(|r| r.a == a && r.b == b).unwrap();
    assert_eq!(get(1, 2).counter_bp, -get(2, 1).counter_bp);
    assert_eq!(get(1, 2).synergy_bp, get(2, 1).synergy_bp);
    assert_eq!(report.inconsistent_games, 0);
    // No capture for (1,3): neutral counter and a single phantom game.
    assert_eq!((get(1, 3).counter_bp, get(1, 3).vs_matches), (0, 1));
    assert_eq!(report.missing_pairs, 4);
}

#[test]
fn build_pairs_uses_the_capture_of_whichever_hero_has_the_pair() {
    let m = matchups(&[(2, &[(1, 100, 70)])]);
    let (rows, _) = build_pairs(&[1, 2], &m, &PairPriors::default());
    let one_vs_two = rows.iter().find(|r| (r.a, r.b) == (1, 2)).unwrap();
    assert!(
        one_vs_two.counter_bp < 0,
        "hero 2 won 70% of the games, so hero 1 is countered"
    );
    assert_eq!(one_vs_two.vs_matches, 100);
}

#[test]
fn curated_counter_overrides_replace_the_model_in_both_directions() {
    let m = matchups(&[(1, &[(2, 100, 50)])]);
    let priors = PairPriors {
        counter_overrides: vec![(1, 2, -420)],
        synergy: vec![],
    };
    let (rows, _) = build_pairs(&[1, 2], &m, &priors);
    assert_eq!(
        rows.iter()
            .find(|r| (r.a, r.b) == (1, 2))
            .unwrap()
            .counter_bp,
        -420
    );
    assert_eq!(
        rows.iter()
            .find(|r| (r.a, r.b) == (2, 1))
            .unwrap()
            .counter_bp,
        420
    );
}

#[test]
fn heroes_without_a_synergy_prior_are_reported_and_neutral() {
    let (rows, report) = build_pairs(
        &[1, 2, 9],
        &matchups(&[]),
        &PairPriors {
            counter_overrides: vec![],
            synergy: vec![(1, 2, 12)],
        },
    );
    assert_eq!(report.heroes_without_synergy, vec![9]);
    assert_eq!(
        rows.iter()
            .find(|r| (r.a, r.b) == (9, 1))
            .unwrap()
            .synergy_bp,
        0
    );
}

#[test]
fn validate_pairs_rejects_broken_tables() {
    let row = |a, b, c, s| PairRow {
        a,
        b,
        counter_bp: c,
        synergy_bp: s,
        vs_matches: 1,
    };
    assert!(validate_pairs(&[row(1, 2, 10, 1), row(2, 1, -10, 1)]).is_ok());
    assert!(
        validate_pairs(&[row(1, 2, 10, 0), row(2, 1, 10, 0)])
            .unwrap_err()
            .contains("antisymmetry")
    );
    assert!(
        validate_pairs(&[row(1, 2, 0, 5), row(2, 1, 0, 6)])
            .unwrap_err()
            .contains("symmetry")
    );
    assert!(
        validate_pairs(&[row(1, 2, 0, 400), row(2, 1, 0, 400)])
            .unwrap_err()
            .contains("mean")
    );
    assert!(
        validate_pairs(&[row(1, 2, 0, 0)])
            .unwrap_err()
            .contains("no mirror")
    );
}

#[test]
fn hero_winrates_use_the_same_smoothing_as_the_live_sync() {
    let hero =
        json!({"1_pick": 100, "1_win": 60, "5_pick": 10, "5_win": 5, "7_pick": 200, "7_win": 100});
    let wrs = heroes::bracket_winrates(&hero).expect("has picks");
    assert!((wrs[0] - (60.0 + 12.5) / 125.0).abs() < 1e-6);
    assert_eq!(wrs[1], 0.50, "tiers without picks stay neutral");
    // The Immortal slot extrapolates the last trend: wr7 + 0.35 * (wr7 - wr5).
    assert!((wrs[7] - (wrs[6] + 0.35 * (wrs[6] - wrs[4]))).abs() < 2e-4);
    // ...but from the published 4-decimal tiers: 0.5121 + 0.35 * (0.5121 - 0.5154) = 0.5109.
    let mirana = json!({"5_pick": 10000, "5_win": 5154, "7_pick": 10000, "7_win": 5121});
    let wr8 = heroes::bracket_winrates(&mirana).unwrap()[7];
    assert_eq!(format!("{wr8:.4}"), "0.5109");
    assert!(heroes::bracket_winrates(&json!({})).is_none());
}

#[test]
fn trend_delta_is_bounded_and_defaults_to_zero() {
    assert_eq!(heroes::trend_delta(&json!({})), 0.0);
    let surging = json!({"pub_pick_trend": [1000, 1000, 1000, 1000, 500, 500, 1000], "pub_win_trend": [0, 0, 0, 0, 500, 500, 0]});
    assert_eq!(heroes::trend_delta(&surging), 0.025);
}

#[test]
fn role_offsets_rank_the_curated_roles() {
    assert_eq!(
        role_offsets(&strings(&["Carry"])),
        ["0.008", "-0.03", "-0.03", "-0.03", "-0.03"]
    );
    assert_eq!(
        role_offsets(&strings(&["SoftSupport", "Mid", "Offlane"])),
        ["-0.03", "0.0", "-0.008", "0.008", "-0.03"]
    );
}

#[test]
fn unknown_heroes_get_a_flagged_fallback_instead_of_being_dropped() {
    let stats = vec![
        json!({"id": 999, "name": "npc_dota_hero_new", "localized_name": "Newcomer", "attack_type": "Ranged",
        "roles": ["Support", "Disabler"], "1_pick": 10, "1_win": 5}),
    ];
    let (rows, report) = heroes::build_rows(&stats, &BTreeMap::new());
    assert_eq!(report.missing_roles, vec![999]);
    assert_eq!(
        rows[0].primary_roles,
        strings(&["SoftSupport", "HardSupport"])
    );
    assert!(rows[0].has_disable && !rows[0].has_initiation && rows[0].ranged);
}

#[test]
fn heroes_opendota_abbreviates_get_their_official_name() {
    let stats = vec![
        json!({"id": 150, "name": "npc_dota_hero_bex", "localized_name": "Bex", "roles": []}),
        json!({"id": 155, "name": "npc_dota_hero_largo", "localized_name": "Largo", "roles": []}),
    ];
    let (rows, _) = heroes::build_rows(&stats, &BTreeMap::new());
    let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Bex & Bogg", "Largo"]);
}

#[test]
fn catalog_membership_rules() {
    let item = |id, key: &str, cost| RawItem {
        id,
        key: key.into(),
        name: key.into(),
        cost,
        components: None,
    };
    assert!(
        catalog::is_member(&item(1942, "bloodslinger", 925)),
        "new shop items enter automatically"
    );
    assert!(
        !catalog::is_member(&item(5, "recipe_blink", 100)),
        "recipe scrolls never do"
    );
    assert!(
        !catalog::is_member(&item(1, "neutral_thing", 0)),
        "free items are not shop items"
    );
    assert!(
        !catalog::is_member(&item(45, "courier", 50)),
        "curated exclusions stay out"
    );
    assert!(
        catalog::is_member(&item(42, "ward_observer", 0)),
        "forced items stay in"
    );
}

#[test]
fn catalog_components_skip_recipes_and_chain_upgrade_levels() {
    let item = |id, key: &str, components: Option<&[&str]>| RawItem {
        id,
        key: key.into(),
        name: key.into(),
        cost: 100,
        components: components.map(strings),
    };
    let items = vec![
        item(
            10,
            "wand",
            Some(&["stick", "recipe_wand", "branch", "branch"]),
        ),
        item(11, "stick", None),
        item(12, "branch", None),
        item(104, "dagon", Some(&["stick"])),
        item(201, "dagon_2", None),
        item(202, "dagon_3", None),
    ];
    let (rows, report) = catalog::build_rows(&items, &[10]);
    let comps = |id| rows.iter().find(|r| r.id == id).unwrap().components.clone();
    assert_eq!(comps(10), vec![11, 12, 12]);
    assert_eq!(comps(201), vec![104]);
    assert_eq!(comps(202), vec![201]);
    assert!(report.unresolved_components.is_empty());
    assert!(!report.added.contains(&10) && report.added.contains(&11));
}

#[test]
fn catalog_rows_are_formatted_like_rustfmt() {
    let medium = CatalogRow {
        id: 100,
        slug: "cyclone".into(),
        name: "Eul's Scepter of Divinity".into(),
        cost: 2600,
        components: vec![23, 57, 244],
        is_drop: false,
    };
    assert!(
        catalog::render_row(&medium).contains("\n        2600,\n"),
        "arguments over 60 chars go vertical"
    );
    let short = CatalogRow {
        id: 1,
        slug: "blink".into(),
        name: "Blink Dagger".into(),
        cost: 2250,
        components: vec![],
        is_drop: false,
    };
    assert_eq!(
        catalog::render_row(&short),
        "    item_row(1, \"blink\", \"Blink Dagger\", 2250, &[]),"
    );
    let long = CatalogRow {
        id: 1942,
        slug: "bloodslinger".into(),
        name: "Bloodslinger".into(),
        cost: 925,
        components: vec![28, 15, 15, 4000],
        is_drop: false,
    };
    let text = catalog::render_row(&long);
    assert!(text.starts_with("    item_row(\n        1942,\n"), "{text}");
    assert!(text.ends_with("        &[28, 15, 15, 4000],\n    ),"));
    let drop = CatalogRow {
        id: 4204,
        slug: "famango".into(),
        name: "Healing Lotus".into(),
        cost: 0,
        components: vec![],
        is_drop: true,
    };
    assert_eq!(
        catalog::render_row(&drop),
        "    drop_row(4204, \"famango\", \"Healing Lotus\", &[]),"
    );
}

#[test]
fn existing_catalog_ids_are_read_from_one_line_and_multi_line_rows() {
    let src = "x\npub(crate) const EMBEDDED_ITEM_CATALOG: &[StaticItemRow] = &[\n    item_row(1, \"a\", \"A\", 5, &[]),\n    item_row(\n        1942,\n        \"b\",\n    ),\n];";
    assert_eq!(catalog::existing_ids(src), vec![1, 1942]);
}

#[test]
fn trim_items_keeps_only_what_the_catalog_reads_sorted_by_id() {
    let constants = json!({
        "blink": {"id": 1, "dname": "Blink Dagger", "cost": 2250, "lore": "long text", "components": null},
        "ghost": {"id": 0, "dname": "ignored"},
        "alpha": {"id": 0.5}
    });
    let text = trim_items(&constants).unwrap();
    assert_eq!(
        text,
        "[\n  {\"id\":1,\"key\":\"blink\",\"dname\":\"Blink Dagger\",\"cost\":2250,\"components\":null}\n]\n"
    );
}

#[test]
fn latest_patch_picks_the_highest_id_and_trims_the_date() {
    let patches = json!([
        {"name": "7.41", "date": "2026-03-24T00:50:59.580Z", "id": 60},
        {"name": "7.42", "date": "2026-11-18T21:28:07.019Z", "id": 61}
    ]);
    assert_eq!(
        latest_patch(&patches).unwrap(),
        ("7.42".to_owned(), "2026-11-18".to_owned())
    );
    assert!(latest_patch(&json!([])).is_err());
}

#[test]
fn utc_date_handles_epoch_leap_days_and_year_ends() {
    assert_eq!(utc_date(0), "1970-01-01");
    assert_eq!(utc_date(951_782_400), "2000-02-29");
    assert_eq!(utc_date(1_796_000_000), "2026-11-30");
    assert_eq!(utc_date(1_798_675_199), "2026-12-30");
}

#[test]
fn hero_strengths_pool_each_heroes_own_capture() {
    let strengths = pairs::hero_strengths(&matchups(&[(1, &[(2, 100, 60), (3, 100, 60)])]));
    assert!((strengths[&1] - (120.0 - 100.0) / (200.0 + 100.0)).abs() < 1e-12);
}

#[test]
fn matchups_are_written_one_compact_hero_per_line() {
    let mut all = serde_json::Map::new();
    all.insert(
        "1".into(),
        json!([{"hero_id": 2, "games_played": 3, "wins": 1}]),
    );
    all.insert("2".into(), json!([]));
    let text = matchups_text(&all).unwrap();
    assert_eq!(
        text,
        "{\n  \"1\": [{\"hero_id\":2,\"games_played\":3,\"wins\":1}],\n  \"2\": []\n}\n"
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&text).unwrap()["1"][0]["wins"],
        1
    );
}

#[test]
fn matchup_rows_keep_only_the_fields_the_generator_reads() {
    let rows = json!([{"hero_id": 2, "games_played": 3, "wins": 1, "advantage": 99}]);
    assert_eq!(
        slim_matchups(&rows),
        json!([{"hero_id": 2, "games_played": 3, "wins": 1}])
    );
}

#[test]
fn hero_rows_escape_untrusted_strings_into_valid_rust_literals() {
    let row = heroes::HeroRow {
        id: 999,
        slug: "npc_dota_hero_x\", name: \"y".to_owned(),
        name: "Evil \"Hero\" \\ }, ];".to_owned(),
        primary_roles: strings(&["Carry"]),
        bracket_winrates: [0.5; 8],
        role_offsets: role_offsets(&strings(&["Carry"])),
        ranged: false,
        has_disable: false,
        has_initiation: false,
        trend_delta: 0.0,
    };
    let line = heroes::render_row(&row);
    assert!(
        line.contains(r#"slug: "npc_dota_hero_x\", name: \"y""#),
        "slug must be escaped: {line}"
    );
    assert!(
        line.contains(r#"name: "Evil \"Hero\" \\ }, ];""#),
        "name must be escaped: {line}"
    );
}

#[test]
fn curated_roles_outside_the_known_role_set_are_rejected() {
    let bad = json!({ "1": ["Carry", "Carry]; panic!(); //"] });
    assert!(crate::inputs::parse_roles(&bad).is_err());
    assert!(crate::inputs::parse_roles(&json!({ "1": ["Carry", "Mid"] })).is_ok());
}

#[test]
fn snapshot_meta_rejects_values_that_could_break_generated_headers() {
    let ok = json!({ "patch": "7.42", "patch_released": "2026-11-18", "fetched": "2026-11-29" });
    assert!(crate::inputs::parse_meta(&ok).is_ok());
    for (key, value) in [
        ("patch", "7.42\nfn injected() {}"),
        ("patch", ""),
        ("patch_released", "2026-11-18 */"),
        ("fetched", "29/11/2026"),
    ] {
        let mut meta = ok.clone();
        meta[key] = json!(value);
        assert!(
            crate::inputs::parse_meta(&meta).is_err(),
            "{key} = {value:?} must be rejected"
        );
    }
}

/// Canned OpenDota responses; `failing` names the request path that must fail.
struct FakeSource {
    failing: Option<&'static str>,
}

impl crate::fetch::Source for FakeSource {
    fn get(&self, path: &str, _raw_name: &str) -> Result<serde_json::Value, String> {
        if self.failing == Some(path) {
            return Err(format!("{path}: simulated request failure"));
        }
        Ok(match path {
            "heroStats" => json!([{ "id": 1, "localized_name": "New Hero" }, { "id": 2 }]),
            "heroes/1/matchups" | "heroes/2/matchups" => {
                json!([{ "hero_id": 2, "games_played": 10, "wins": 6, "extra": "dropped" }])
            }
            "constants/items" => json!({
                "blink": { "id": 1, "dname": "Blink Dagger", "cost": 2250, "components": null }
            }),
            "constants/patch" => {
                json!([{ "id": 1, "name": "7.41", "date": "2026-05-01T00:00:00Z" },
                { "id": 2, "name": "7.42", "date": "2026-11-18T00:00:00Z" }])
            }
            other => return Err(format!("unexpected request {other}")),
        })
    }
}

/// A scratch root holding a previously published input set, so tests can prove it stays intact.
fn published_root(tag: &str) -> (std::path::PathBuf, Vec<(&'static str, String)>) {
    let root = std::env::temp_dir().join(format!("xtask-fetch-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let mut previous = Vec::new();
    for rel in [
        crate::inputs::HERO_STATS_PATH,
        crate::inputs::MATCHUPS_PATH,
        crate::inputs::ITEMS_PATH,
        crate::inputs::META_PATH,
    ] {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = format!("previously published {rel}\n");
        std::fs::write(&path, &text).unwrap();
        previous.push((rel, text));
    }
    (root, previous)
}

#[test]
fn failed_fetch_leaves_the_published_inputs_untouched() {
    let (root, previous) = published_root("failed");
    let source = FakeSource {
        failing: Some("heroes/1/matchups"),
    };
    let result = crate::fetch::run_with(&root, "2026-11-29", &source);
    assert!(result.is_err(), "a failed request must fail the fetch");
    for (rel, text) in &previous {
        assert_eq!(
            &std::fs::read_to_string(root.join(rel)).unwrap(),
            text,
            "{rel} must stay byte-identical after a failed fetch"
        );
    }
    let mut leftovers = Vec::new();
    for rel in ["data", "xtask/data"] {
        for entry in std::fs::read_dir(root.join(rel)).unwrap() {
            leftovers.push(entry.unwrap().file_name().to_string_lossy().into_owned());
        }
    }
    assert!(
        leftovers.iter().all(|name| !name.ends_with(".fetch-tmp")),
        "no staging file may remain: {leftovers:?}"
    );
}

#[test]
fn successful_fetch_publishes_every_input_and_the_metadata() {
    let (root, previous) = published_root("success");
    let source = FakeSource { failing: None };
    crate::fetch::run_with(&root, "2026-11-29", &source).expect("fetch");
    for (rel, old) in &previous {
        let new = std::fs::read_to_string(root.join(rel)).unwrap();
        assert_ne!(&new, old, "{rel} must be replaced");
        assert!(
            !root.join(format!("{rel}.fetch-tmp")).exists(),
            "{rel}: staging file must be gone"
        );
    }
    assert_no_staging_files(&root);
    let meta: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join(crate::inputs::META_PATH)).unwrap(),
    )
    .unwrap();
    assert_eq!(
        meta,
        json!({ "patch": "7.42", "patch_released": "2026-11-18", "fetched": "2026-11-29" })
    );
    let matchups = std::fs::read_to_string(root.join(crate::inputs::MATCHUPS_PATH)).unwrap();
    assert!(matchups.contains(r#""1": [{"hero_id":2,"games_played":10,"wins":6}]"#));
}

#[test]
fn invalid_capture_is_rejected_before_anything_is_published() {
    struct BadPatch;
    impl crate::fetch::Source for BadPatch {
        fn get(&self, path: &str, raw: &str) -> Result<serde_json::Value, String> {
            if path == "constants/patch" {
                return Ok(json!([{ "id": 1, "name": "7.42\nfn x() {}", "date": "2026-11-18" }]));
            }
            FakeSource { failing: None }.get(path, raw)
        }
    }
    let (root, previous) = published_root("invalid");
    assert!(crate::fetch::run_with(&root, "2026-11-29", &BadPatch).is_err());
    for (rel, text) in &previous {
        assert_eq!(&std::fs::read_to_string(root.join(rel)).unwrap(), text);
    }
}

/// `std::fs` except that the n-th rename of a staged `.fetch-tmp` file fails (`EACCES`-like).
struct FailingRename {
    fail_on: usize,
    seen: std::cell::Cell<usize>,
}

impl crate::fetch::Fs for FailingRename {
    fn create_new(&self, path: &std::path::Path, text: &str) -> std::io::Result<()> {
        crate::fetch::StdFs.create_new(path, text)
    }
    fn write(&self, path: &std::path::Path, text: &str) -> std::io::Result<()> {
        std::fs::write(path, text)
    }
    fn copy(&self, from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
        std::fs::copy(from, to).map(|_| ())
    }
    fn rename(&self, from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
        if from.to_string_lossy().ends_with(".fetch-tmp") {
            self.seen.set(self.seen.get() + 1);
            if self.seen.get() == self.fail_on {
                return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
            }
        }
        std::fs::rename(from, to)
    }
    fn remove(&self, path: &std::path::Path) -> std::io::Result<()> {
        std::fs::remove_file(path)
    }
}

fn staged_files() -> Vec<(&'static str, String)> {
    [
        crate::inputs::HERO_STATS_PATH,
        crate::inputs::MATCHUPS_PATH,
        crate::inputs::ITEMS_PATH,
        crate::inputs::META_PATH,
    ]
    .into_iter()
    .map(|rel| (rel, format!("new capture {rel}\n")))
    .collect()
}

fn assert_no_staging_files(root: &std::path::Path) {
    assert!(
        !root.join(crate::inputs::MARKER_PATH).exists(),
        "the incomplete-publication marker must be gone"
    );
    for rel in ["data", "xtask/data"] {
        for entry in std::fs::read_dir(root.join(rel)).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            assert!(
                !name.ends_with(".fetch-tmp")
                    && !name.ends_with(".fetch-bak")
                    && !name.ends_with(".snapshot-publish-incomplete.new"),
                "staging file left behind: {name}"
            );
        }
    }
}

#[test]
fn rename_failing_after_a_first_replacement_restores_every_previous_input() {
    for fail_on in [2, 3, 4] {
        let (root, previous) = published_root(&format!("rename-fail-{fail_on}"));
        let fs = FailingRename {
            fail_on,
            seen: std::cell::Cell::new(0),
        };
        let result = crate::fetch::publish_with(&fs, &root, &staged_files());
        assert!(
            result.is_err(),
            "rename #{fail_on} failed, publish must fail"
        );
        for (rel, text) in &previous {
            assert_eq!(
                &std::fs::read_to_string(root.join(rel)).unwrap(),
                text,
                "{rel} must be restored (failure on rename #{fail_on})"
            );
        }
        assert_no_staging_files(&root);
    }
}

#[test]
fn publish_creates_files_that_did_not_exist_and_removes_them_on_rollback() {
    let (root, _) = published_root("rename-fresh");
    std::fs::remove_file(root.join(crate::inputs::META_PATH)).unwrap();
    let fs = FailingRename {
        fail_on: 2,
        seen: std::cell::Cell::new(0),
    };
    assert!(crate::fetch::publish_with(&fs, &root, &staged_files()).is_err());
    assert!(!root.join(crate::inputs::META_PATH).exists());
    assert_no_staging_files(&root);
    crate::fetch::publish(&root, &staged_files()).expect("publish");
    assert_eq!(
        std::fs::read_to_string(root.join(crate::inputs::META_PATH)).unwrap(),
        format!("new capture {}\n", crate::inputs::META_PATH)
    );
    assert_no_staging_files(&root);
}

/// Scripted faults: `kill_after_first_replacement` freezes the disk right after the first staged
/// rename (every later operation fails, which is the state a killed process leaves), while
/// `fail_tmp_rename` and `fail_backup_rename` fail one staged rename and every rollback rename.
#[derive(Default)]
struct FaultyFs {
    kill_after_first_replacement: bool,
    fail_tmp_rename: Option<usize>,
    fail_backup_rename: bool,
    tmp_renames: std::cell::Cell<usize>,
    dead: std::cell::Cell<bool>,
}

impl FaultyFs {
    fn alive(&self) -> std::io::Result<()> {
        if self.dead.get() {
            Err(std::io::Error::from(std::io::ErrorKind::Interrupted))
        } else {
            Ok(())
        }
    }
}

impl crate::fetch::Fs for FaultyFs {
    fn create_new(&self, path: &std::path::Path, text: &str) -> std::io::Result<()> {
        self.alive()?;
        crate::fetch::StdFs.create_new(path, text)
    }
    fn write(&self, path: &std::path::Path, text: &str) -> std::io::Result<()> {
        self.alive()?;
        std::fs::write(path, text)
    }
    fn copy(&self, from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
        self.alive()?;
        if self.fail_backup_rename && to.to_string_lossy().ends_with(".fetch-tmp") {
            return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        }
        std::fs::copy(from, to).map(|_| ())
    }
    fn rename(&self, from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
        self.alive()?;
        let denied = || Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        if from.to_string_lossy().ends_with(".fetch-tmp") {
            self.tmp_renames.set(self.tmp_renames.get() + 1);
            if self.fail_tmp_rename == Some(self.tmp_renames.get()) {
                return denied();
            }
            std::fs::rename(from, to)?;
            if self.kill_after_first_replacement {
                self.dead.set(true);
            }
            return Ok(());
        }
        std::fs::rename(from, to)
    }
    fn remove(&self, path: &std::path::Path) -> std::io::Result<()> {
        self.alive()?;
        std::fs::remove_file(path)
    }
}

/// A scratch root with the committed inputs and generated tables, so `check` can succeed on it.
fn committed_fixture(tag: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("xtask-fetch-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for rel in [
        crate::inputs::HERO_STATS_PATH,
        crate::inputs::MATCHUPS_PATH,
        crate::inputs::ITEMS_PATH,
        crate::inputs::META_PATH,
        crate::inputs::ROLES_PATH,
        crate::inputs::PRIORS_PATH,
        crate::generate::HERO_RS,
        crate::generate::PAIRS_RS,
        crate::generate::CATALOG_RS,
    ] {
        let to = root.join(rel);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(workspace_root().join(rel), to).unwrap();
    }
    root
}

const FOUR_INPUTS: [&str; 4] = [
    crate::inputs::HERO_STATS_PATH,
    crate::inputs::MATCHUPS_PATH,
    crate::inputs::ITEMS_PATH,
    crate::inputs::META_PATH,
];

fn snapshot_of(root: &std::path::Path) -> Vec<Vec<u8>> {
    FOUR_INPUTS
        .iter()
        .map(|rel| std::fs::read(root.join(rel)).unwrap())
        .collect()
}

#[test]
fn interrupted_publication_blocks_generate_and_check_until_recovered() {
    let root = committed_fixture("interrupted");
    let before = snapshot_of(&root);
    let fs = FaultyFs {
        kill_after_first_replacement: true,
        ..FaultyFs::default()
    };
    assert!(crate::fetch::publish_with(&fs, &root, &staged_files()).is_err());
    assert_ne!(snapshot_of(&root), before, "the first file was replaced");
    for result in [
        crate::generate::check_all(&root),
        crate::generate::generate(&root).map(|_| ()),
    ] {
        let message = result.expect_err("a half-published input set must be rejected");
        assert!(message.contains(crate::inputs::MARKER_PATH), "{message}");
        assert!(message.contains("snapshots recover"), "{message}");
    }
    assert!(crate::fetch::run_with(&root, "2026-11-29", &FakeSource { failing: None }).is_err());

    crate::fetch::recover(&root).expect("recover");
    assert_eq!(snapshot_of(&root), before, "recover restores every input");
    assert_no_staging_files(&root);
    assert!(!root.join(crate::inputs::MARKER_PATH).exists());
    crate::generate::check_all(&root).expect("check passes after recovery");
    crate::fetch::recover(&root).expect("recover is idempotent");
}

#[test]
fn failed_rollback_keeps_the_marker_and_the_backup_needed_for_recovery() {
    let root = committed_fixture("rollback-fails");
    let before = snapshot_of(&root);
    let fs = FaultyFs {
        fail_tmp_rename: Some(2),
        fail_backup_rename: true,
        ..FaultyFs::default()
    };
    let error = crate::fetch::publish_with(&fs, &root, &staged_files()).unwrap_err();
    assert!(error.contains("rollback"), "{error}");
    assert!(root.join(crate::inputs::MARKER_PATH).exists());
    let backup = root.join(format!("{}.fetch-bak", crate::inputs::HERO_STATS_PATH));
    assert_eq!(std::fs::read(&backup).unwrap(), before[0]);
    assert!(crate::generate::check_all(&root).is_err());

    crate::fetch::recover(&root).expect("recover");
    assert_eq!(snapshot_of(&root), before);
    assert_no_staging_files(&root);
    crate::generate::check_all(&root).expect("check passes after recovery");
}

/// Pauses publisher A right before it stages its first temp file, i.e. after any lock it holds.
struct PausingFs {
    paused: std::sync::mpsc::Sender<()>,
    resume: std::sync::mpsc::Receiver<()>,
    armed: std::cell::Cell<bool>,
}

impl crate::fetch::Fs for PausingFs {
    fn create_new(&self, path: &std::path::Path, text: &str) -> std::io::Result<()> {
        crate::fetch::StdFs.create_new(path, text)
    }
    fn write(&self, path: &std::path::Path, text: &str) -> std::io::Result<()> {
        if self.armed.replace(false) {
            self.paused.send(()).unwrap();
            self.resume.recv().unwrap();
        }
        std::fs::write(path, text)
    }
    fn copy(&self, from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
        std::fs::copy(from, to).map(|_| ())
    }
    fn rename(&self, from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
        std::fs::rename(from, to)
    }
    fn remove(&self, path: &std::path::Path) -> std::io::Result<()> {
        std::fs::remove_file(path)
    }
}

/// Every file under the fixture's two input directories, with its bytes.
fn dir_state(root: &std::path::Path) -> BTreeMap<String, Vec<u8>> {
    let mut state = BTreeMap::new();
    for dir in ["data", "xtask/data"] {
        for entry in std::fs::read_dir(root.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            state.insert(path.display().to_string(), std::fs::read(&path).unwrap());
        }
    }
    state
}

#[test]
fn second_publisher_cannot_touch_the_first_publishers_staging_or_recovery_state() {
    let root = committed_fixture("concurrent");
    let capture = crate::fetch::capture(&FakeSource { failing: None }, "2026-11-29").unwrap();
    let expected = capture.files.clone();
    let (paused_tx, paused_rx) = std::sync::mpsc::channel();
    let (resume_tx, resume_rx) = std::sync::mpsc::channel();
    let a_root = root.clone();
    let publisher_a = std::thread::spawn(move || {
        let fs = PausingFs {
            paused: paused_tx,
            resume: resume_rx,
            armed: std::cell::Cell::new(true),
        };
        crate::fetch::publish_with(&fs, &a_root, &capture.files)
    });
    paused_rx.recv().unwrap();

    let before = dir_state(&root);
    let b_files = staged_files();
    let error = crate::fetch::publish(&root, &b_files).expect_err("B must not publish");
    assert!(error.contains("in progress"), "{error}");
    assert_eq!(dir_state(&root), before, "B must not touch A's state");

    resume_tx.send(()).unwrap();
    publisher_a.join().unwrap().expect("A completes");
    for (rel, text) in &expected {
        assert_eq!(&std::fs::read_to_string(root.join(rel)).unwrap(), text);
    }
    assert_no_staging_files(&root);
    crate::inputs::load(&root).expect("inputs load after A's publication");
}

#[test]
fn existing_marker_makes_publish_fail_without_staging_anything() {
    let root = committed_fixture("marker-exists");
    std::fs::write(
        root.join(crate::inputs::MARKER_PATH),
        "owner pid=1 started=0\n",
    )
    .unwrap();
    let before = dir_state(&root);
    let error = crate::fetch::publish(&root, &staged_files()).unwrap_err();
    assert!(error.contains("snapshots recover"), "{error}");
    assert_eq!(dir_state(&root), before);
}

/// Kills the "process" (every later operation fails) right before the n-th removal of a backup or
/// the n-th rename onto the marker, which is the state an interruption at that point leaves.
#[derive(Default)]
struct DyingFs {
    die_on_backup_removal: Option<usize>,
    die_on_marker_rename: Option<usize>,
    backup_removals: std::cell::Cell<usize>,
    marker_renames: std::cell::Cell<usize>,
    dead: std::cell::Cell<bool>,
}

impl DyingFs {
    fn alive(&self) -> std::io::Result<()> {
        if self.dead.get() {
            Err(std::io::Error::from(std::io::ErrorKind::Interrupted))
        } else {
            Ok(())
        }
    }
}

impl crate::fetch::Fs for DyingFs {
    fn create_new(&self, path: &std::path::Path, text: &str) -> std::io::Result<()> {
        self.alive()?;
        crate::fetch::StdFs.create_new(path, text)
    }
    fn write(&self, path: &std::path::Path, text: &str) -> std::io::Result<()> {
        self.alive()?;
        std::fs::write(path, text)
    }
    fn copy(&self, from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
        self.alive()?;
        std::fs::copy(from, to).map(|_| ())
    }
    fn rename(&self, from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
        self.alive()?;
        if to.to_string_lossy().ends_with(crate::inputs::MARKER_PATH) {
            self.marker_renames.set(self.marker_renames.get() + 1);
            if self.die_on_marker_rename == Some(self.marker_renames.get()) {
                self.dead.set(true);
                return self.alive();
            }
        }
        std::fs::rename(from, to)
    }
    fn remove(&self, path: &std::path::Path) -> std::io::Result<()> {
        self.alive()?;
        if path.to_string_lossy().ends_with(".fetch-bak") {
            self.backup_removals.set(self.backup_removals.get() + 1);
            if self.die_on_backup_removal == Some(self.backup_removals.get()) {
                self.dead.set(true);
                return self.alive();
            }
        }
        std::fs::remove_file(path)
    }
}

fn assert_marker_blocks(root: &std::path::Path) {
    for result in [
        crate::generate::check_all(root),
        crate::generate::generate(root).map(|_| ()),
    ] {
        let message = result.expect_err("an unfinished publication must block the input set");
        assert!(message.contains(crate::inputs::MARKER_PATH), "{message}");
    }
}

#[test]
fn interruption_during_backup_cleanup_recovers_to_the_full_new_capture() {
    let root = committed_fixture("cleanup-interrupted");
    let capture = crate::fetch::capture(&FakeSource { failing: None }, "2026-11-29").unwrap();
    let fs = DyingFs {
        die_on_backup_removal: Some(2),
        ..DyingFs::default()
    };
    assert!(crate::fetch::publish_with(&fs, &root, &capture.files).is_err());
    assert_eq!(fs.backup_removals.get(), 2, "the first backup was deleted");
    assert_marker_blocks(&root);

    crate::fetch::recover(&root).expect("recover");
    for (rel, text) in &capture.files {
        assert_eq!(
            &std::fs::read_to_string(root.join(rel)).unwrap(),
            text,
            "{rel} must keep the new capture"
        );
    }
    assert_no_staging_files(&root);
    crate::inputs::load(&root).expect("the new capture is a coherent input set");
}

#[test]
fn interruption_before_the_commit_record_recovers_to_the_full_previous_capture() {
    let root = committed_fixture("precommit-interrupted");
    let before = snapshot_of(&root);
    let capture = crate::fetch::capture(&FakeSource { failing: None }, "2026-11-29").unwrap();
    let fs = DyingFs {
        die_on_marker_rename: Some(2),
        ..DyingFs::default()
    };
    assert!(crate::fetch::publish_with(&fs, &root, &capture.files).is_err());
    assert_ne!(snapshot_of(&root), before, "all four renames happened");
    assert_marker_blocks(&root);

    crate::fetch::recover(&root).expect("recover");
    assert_eq!(snapshot_of(&root), before);
    assert_no_staging_files(&root);
    crate::generate::check_all(&root).expect("check passes on the previous capture");
}

#[test]
fn uncommitted_marker_with_a_missing_backup_makes_recover_fail_and_keep_the_marker() {
    let root = committed_fixture("missing-backup");
    let marker = root.join(crate::inputs::MARKER_PATH);
    let listing: String = FOUR_INPUTS
        .iter()
        .map(|rel| format!("{rel} existed\n"))
        .collect();
    std::fs::write(
        &marker,
        format!("owner pid=1 started=0\nphase: publishing\n{listing}"),
    )
    .unwrap();
    for rel in &FOUR_INPUTS[1..] {
        std::fs::copy(root.join(rel), root.join(format!("{rel}.fetch-bak"))).unwrap();
    }
    let before = dir_state(&root);
    let error = crate::fetch::recover(&root).unwrap_err();
    assert!(error.contains("backup"), "{error}");
    assert_eq!(dir_state(&root), before, "recover must not change anything");
}
