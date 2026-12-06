# Development & Technical Reference

This page collects the technical material for contributors: architecture, statistical guarantees, the interactive CLI, and the test commands. Players can start from the [README](../README.md).

## Build & Test

```bash
cargo build --release                       # GUI + CLI binary at target/release/truesight-dota
cargo test --workspace --all-features       # GUI + CLI profile
cargo test --workspace --no-default-features # headless CLI profile
```

Both profiles must pass with zero warnings. Engineering rules, the five statistical invariants and the TDD policy live in [`AGENTS.md`](../AGENTS.md); local prerequisites and the PR checklist live in [`CONTRIBUTING.md`](../CONTRIBUTING.md).

## Developer Tools (`cargo xtask`)

`xtask` is a workspace member that never ships in the release binary (plain `cargo build` skips it).

```bash
cargo xtask snapshots all                          # refresh the embedded OpenDota tables after a patch
cargo xtask snapshots check                        # fail if the committed tables are stale
cargo xtask simulate --duration 30m --speed 10     # play a synthetic GSI match against a running TrueSight
```

Details: [snapshot generator](platforms-and-assets.md#41-refreshing-the-embedded-opendota-snapshots) and [match simulator](platforms-and-assets.md#42-synthetic-match-simulator-cargo-xtask-simulate), including how to measure CPU and memory without opening Dota 2.

## Command-Line Modes

```bash
truesight-dota                 # native desktop GUI
truesight-dota --sync          # refresh OpenDota data now (heroStats 24h TTL, linked account 1h TTL)
truesight-dota --sync --account-id <steam32_or_steam64|auto|none>
truesight-dota --demo          # scripted 5v5 draft in the terminal
truesight-dota --cli           # interactive terminal draft session (GSI on 127.0.0.1:4001)
```

### Interactive CLI Commands (`truesight-dota --cli`)

```text
ally <1..5> <hero>      # Assign hero to Ally slot A1..A5 (or 'none' to clear)
enemy <1..5> <hero>     # Assign hero to Enemy slot E1..E5 (or 'none' to clear)
ban <hero>              # Toggle hero ban
role <1..5>             # Set target recommendation role (Pos 1..5)
bracket <medal|auto>    # Switch medal (herald..immortal, persisted in config.toml) or `auto` to follow OpenDota rank_tier
faction <radiant|dire>  # Switch Allies team faction (draft math stays 50-50 neutral)
account <id|auto|none>  # Link explicit Steam32/Steam64 ID, switch to auto detection, or unlink
sync                    # Force live refresh from OpenDota API into ~/.local/share/truesight-dota/cache/
reset                   # Clear current draft
quit                    # Exit session
```

## Key Features & Statistical Guarantees

| Capability | Implementation |
|------------|----------------|
| **Hexagonal Core (`truesight-core`)** | Zero I/O, zero async, `#![forbid(unsafe_code)]`. Stack-allocated `DraftState` (`Copy`) and dense `MatchupMatrix` (`O(1)` lookup across all 127 heroes and 16,002 pairs). |
| **v4 Gem of Truesight Desktop HUD** | Native `eframe`/`egui` GUI embedding zero-dependency binary RGB atlases ([`hero_atlas.bin`](../crates/truesight-adapters/assets/hero_atlas.bin): Gem icon + 127 base `64x36` portraits; [`hero_alt_atlas.bin`](../crates/truesight-adapters/assets/hero_alt_atlas.bin): 49 Arcana & Persona `64x36` portraits across 30 heroes; [`item_atlas.bin`](../crates/truesight-adapters/assets/item_atlas.bin): 199 `44x32` item icons), Allies/Oracle/Enemies breakdown cards (`Meta · Cnt · Syn = NET/THREAT`), `Suggested Picks` with `Comfort` meter, **Enemy Scout** strip, 3-tab `COUNTER` / `SYNERGY` / `COMP` 5v5 matrix, live `RADIANT`/`DIRE` faction toggle, first-run onboarding with STRATZ token linking, and instant **ES / EN / RU / PT-BR** UI localization. |
| **Post-Draft Item Builds & Live Inventory** | Pure mathematical item-build engine (`truesight-core::item_math`) with `START` items, 3 timed progression phases (`EARLY > CORE > LATE`, `4-Late` target via `MAX_PRIMARY_BUILD_STEPS = 8`), mutually exclusive early-boots variants, late boot collapsing, support late-utility / Ghost Scepter awareness, informational direct-upgrade chips, role-filtered `Optional / Counters` driven by enemy `CounterTrait` coverage (patch `7.40`), partial-component progress (`x/y`), STRATZ role/bracket-specific item sync resilient to partial OpenDota errors, and live local-player GSI inventory tracking bound strictly to the confirmed hero across queue coalescing and overflow reconciliation. |
| **Compact Always-On-Top Overlay** | Independent persisted Picks (`280x160` min) & Build (`420x168` default, `220x104` min) geometries, icon-only Build overlay with inline `START`, 3 framed phase boxes, overlaid timings, and framed `OPT · CNT` bar, plus click-through `PASS` mode toggled globally via **`Ctrl+Shift+T`** (customizable in Options, with Wayland/KDE global portal re-bind button). |
| **8 Individual Dota 2 Medals** | Instant switching across `Herald`, `Guardian`, `Crusader`, `Archon`, `Legend`, `Ancient`, `Divine`, and `Immortal`, dynamically scaling meta winrates, counter sharpness ($\tau_b$), and pairwise synergies. |
| **Mathematical Invariants** | Strict counter antisymmetry ($\Delta C(A,B) = -\Delta C(B,A)$), zero-mean double-centered synergy ($\Delta S(A,B) = \Delta S(B,A)$), $\sqrt{N}$ variance normalization, and exact identity between `Projected Win%` and header `ALLIES WIN PROBABILITY`. |
| **Engine v2 & Comfort v3** | Incorporates **7-day patch momentum** (`pub_pick_trend`/`pub_win_trend`), **Personal Comfort v3** (per-match exponential recency decay $\tau = 75\text{d}$ over `/matches` + active volume mastery $\ln(1 + G_{\text{eff}})$), and **structural team composition balance** (`Melee`/`Ranged` ratio + `Disabler`/`Initiator` coverage). |
| **Auto-Sync & Account Linking** | 3-tier Steam32 resolver (`Explicit GUI/--account-id/config.toml` $\to$ `GSI player.steamid` $\to$ local Steam `loginusers.vdf`), isolating OpenDota player caches under `~/.local/share/truesight-dota/cache/players/{account_id}/` (`24h` Meta TTL, `1h` Player TTL) plus optional `STRATZ_API_TOKEN` GraphQL `with` synergy and a clickable **`[Sync DB]`** / Account modal in the GUI. |
| **Hands-Free Slot Picker & Vision Port** | Click any Ally (`A1..A5`) or Enemy (`E1..E5`) slot button once, type the hero name directly with auto-focus, and press `Enter` to assign. Includes `VisionCaptureAdapter` (`truesight-adapters::vision`) for 10-slot Radiant/Dire top-bar matching (base + Arcana/Persona skins) via X11/XWayland (`xprop` + ImageMagick `import`), calibrated badge-free `InGame` upper-core matching (`26.0` L1 cap) and occluded-border rejection for `1080p`/`1440p` Dota Plus badges, phase-aware GSI suppression, and `player.team_name` faction routing. |

## Documentation & Governance

- [`AGENTS.md`](../AGENTS.md) — Engineering, hexagonal architecture, statistical invariants, and Red-Green TDD testing policy.
- [`docs/compliance.md`](compliance.md) — Valve / Dota 2 compliance boundaries, 6 non-negotiable red lines, and tournament disclaimer.
- [`CONTRIBUTING.md`](../CONTRIBUTING.md) — Local build prerequisites, TDD guidelines, privacy rules, and PR verification matrix.
- [`SECURITY.md`](../SECURITY.md) — Security architecture (`#![forbid(unsafe_code)]`, loopback GSI bounds) and vulnerability reporting process.
- [`skills/truesight-dota-domain/SKILL.md`](../skills/truesight-dota-domain/SKILL.md) — Product domain skill and invariant reference for AI agents and contributors.
- [`docs/architecture.md`](architecture.md) — Hexagonal architecture, Engine v2 & Comfort v3 mathematical equations, and GSI / Vision / Account specifications.
- [`docs/platforms-and-assets.md`](platforms-and-assets.md) — Supported OS matrix, Windows/Linux installers, `gamestate_integration_truesight.cfg` setup, and third-party asset provenance.
- [`docs/roadmap-and-tasks.md`](roadmap-and-tasks.md) — Formal engineering task plan (`T1`–`T22` + Phase 3–5 `v0.4.0`–`v0.6.0`), TDD verification gates, and data sync schedule.
- [`.github/workflows/ci.yml`](../.github/workflows/ci.yml), [`.github/workflows/release.yml`](../.github/workflows/release.yml), and [`.github/dependabot.yml`](../.github/dependabot.yml) — Automated dual-feature CI, `v*` binary release packaging, and weekly dependency updates.

