//! `snapshot_pairs.rs`: strictly antisymmetric counters and zero-mean symmetric synergy per ordered
//! hero pair, in basis points.
//!
//! * Counter: the observed `wins/games` of hero A against B, shrunk toward the strength gap between
//!   the two heroes (`e_A - e_B`, each `e` a smoothed pooled win rate) and clamped to `+-750 bp`.
//!   The gap removes plain hero strength so the cell only keeps the *matchup* effect.
//! * Antisymmetry is enforced structurally: only `a < b` is computed (from whichever hero's capture
//!   has the pair) and `b -> a` is its negation, so independent API captures cannot disagree.
//! * Synergy has no public OpenDota source (`/matchups` is `vs` only), so it is carried over from the
//!   curated prior and mirrored symmetrically; unknown pairs stay neutral (`0`).

use crate::inputs::{Matchup, Meta, PairPriors};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

/// Pseudo-games shrinking a pair's observed win rate toward its expected value.
pub const PAIR_SHRINK: f64 = 120.0;
/// Pseudo-games shrinking a hero's pooled win rate toward 50% when estimating its strength.
pub const HERO_SHRINK: f64 = 100.0;
/// Largest model-derived counter magnitude, in basis points.
pub const COUNTER_CLAMP_BP: f64 = 750.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairRow {
    pub a: u16,
    pub b: u16,
    pub counter_bp: i16,
    pub synergy_bp: i16,
    pub vs_matches: u32,
}

#[derive(Debug, Default)]
pub struct PairReport {
    /// Ordered pairs with no matchup data in either direction (neutral counter, `vs_matches = 1`).
    pub missing_pairs: usize,
    /// Heroes without any synergy prior; their pairs stay at `0` bp.
    pub heroes_without_synergy: Vec<u16>,
    /// Pairs whose two captures disagree on the games played (the lower hero id wins).
    pub inconsistent_games: usize,
}

/// Smoothed pooled win-rate excess of each hero over 50%, as a fraction (not basis points).
pub fn hero_strengths(matchups: &BTreeMap<u16, Vec<Matchup>>) -> HashMap<u16, f64> {
    matchups
        .iter()
        .map(|(&hero, rows)| {
            let games: f64 = rows.iter().map(|m| f64::from(m.games)).sum();
            let wins: f64 = rows.iter().map(|m| f64::from(m.wins)).sum();
            (hero, (wins - 0.5 * games) / (games + HERO_SHRINK))
        })
        .collect()
}

/// Counter of `a` against `b` in basis points from `wins` of `games`, given both strengths.
pub fn counter_bp(wins: u32, games: u32, strength_a: f64, strength_b: f64) -> i16 {
    let g = f64::from(games);
    let expected = 0.5 + strength_a - strength_b;
    let raw = (f64::from(wins) - g * expected) / (g + PAIR_SHRINK) * 10_000.0;
    raw.clamp(-COUNTER_CLAMP_BP, COUNTER_CLAMP_BP).round() as i16
}

fn find(matchups: &BTreeMap<u16, Vec<Matchup>>, hero: u16, opponent: u16) -> Option<Matchup> {
    matchups
        .get(&hero)?
        .iter()
        .copied()
        .find(|m| m.opponent == opponent)
}

pub fn build_pairs(
    hero_ids: &[u16],
    matchups: &BTreeMap<u16, Vec<Matchup>>,
    priors: &PairPriors,
) -> (Vec<PairRow>, PairReport) {
    let strengths = hero_strengths(matchups);
    let strength = |h: u16| strengths.get(&h).copied().unwrap_or(0.0);
    let overrides: HashMap<(u16, u16), i16> = priors
        .counter_overrides
        .iter()
        .map(|&(a, b, c)| ((a, b), c))
        .collect();
    let synergy: HashMap<(u16, u16), i16> = priors
        .synergy
        .iter()
        .map(|&(a, b, s)| ((a, b), s))
        .collect();
    let mut report = PairReport {
        heroes_without_synergy: hero_ids
            .iter()
            .copied()
            .filter(|h| !priors.synergy.iter().any(|&(a, b, _)| a == *h || b == *h))
            .collect(),
        ..PairReport::default()
    };

    // Canonical (a < b) cell: (counter of a vs b, vs_matches).
    let mut canonical: HashMap<(u16, u16), (i16, u32)> = HashMap::new();
    for (i, &a) in hero_ids.iter().enumerate() {
        for &b in &hero_ids[i + 1..] {
            let (a, b) = if a < b { (a, b) } else { (b, a) };
            let from_a = find(matchups, a, b);
            let from_b = find(matchups, b, a);
            if let (Some(x), Some(y)) = (from_a, from_b)
                && x.games != y.games
            {
                report.inconsistent_games += 1;
            }
            let cell = match (from_a, from_b) {
                (Some(m), _) => (
                    counter_bp(m.wins, m.games, strength(a), strength(b)),
                    m.games,
                ),
                (None, Some(m)) => (
                    -counter_bp(m.wins, m.games, strength(b), strength(a)),
                    m.games,
                ),
                (None, None) => {
                    report.missing_pairs += 2;
                    (0, 1)
                }
            };
            let counter = overrides.get(&(a, b)).copied().unwrap_or(cell.0);
            canonical.insert((a, b), (counter, cell.1));
        }
    }

    let mut rows = Vec::with_capacity(hero_ids.len() * hero_ids.len().saturating_sub(1));
    for &a in hero_ids {
        for &b in hero_ids {
            if a == b {
                continue;
            }
            let key = (a.min(b), a.max(b));
            let (counter, vs) = canonical[&key];
            rows.push(PairRow {
                a,
                b,
                counter_bp: if a < b { counter } else { -counter },
                synergy_bp: synergy.get(&key).copied().unwrap_or(0),
                vs_matches: vs,
            });
        }
    }
    (rows, report)
}

pub fn render_file(rows: &[PairRow], heroes: usize, meta: &Meta) -> String {
    let mut out = format!(
        "// Generated by `cargo xtask snapshots generate`; do not edit by hand.\n\
         // Source: OpenDota /api/heroes/{{id}}/matchups ({heroes} heroes), patch {} (released {}), fetched {}.\n\
         // Strictly antisymmetric counter and zero-mean symmetric synergy table ({} ordered pairs).\n\
         // Format: (hero_a, hero_b, counter_delta_bp, synergy_delta_bp, vs_matches)\n\
         pub const OPENDOTA_CALIBRATED_PAIRS: &[(u16, u16, i16, i16, u32)] = &[\n",
        meta.patch,
        meta.patch_released,
        meta.fetched,
        rows.len(),
    );
    for r in rows {
        let _ = writeln!(
            out,
            "    ({}, {}, {}, {}, {}),",
            r.a, r.b, r.counter_bp, r.synergy_bp, r.vs_matches
        );
    }
    out.push_str("];\n");
    out
}
