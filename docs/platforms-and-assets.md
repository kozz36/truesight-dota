# Supported Platforms, Installers, and Third-Party Asset Provenance

This document defines the tested OS support matrix, per-platform runtime dependencies, Windows/Linux release packaging, Dota 2 Game State Integration (GSI) setup, and third-party asset provenance for `truesight-dota`.

## 1. Platform Support Matrix

| Target / Mode | Status | Screen Capture Backend | Persisted Config & Cache | Verification Scope |
|---------------|--------|------------------------|--------------------------|--------------------|
| **Linux (`x86_64`) — X11 / XWayland** | **Supported** | `CAP: X11` (`xprop` + ImageMagick `import -silent`) | `$HOME/.config/truesight-dota/config.toml`, `$HOME/.local/share/truesight-dota/cache` | Tested in Ubuntu dual-feature CI (`--all-features` / `--no-default-features`) + live host X11/XWayland builds |
| **Linux (`x86_64`) — Native Wayland** | **Manual / GSI only** (`#13`) | `CAP: MANUAL` (Wayland Portal backend planned in `#13`) | Same as Linux X11 | Covered by capture-factory degradation tests |
| **Windows (`x86_64`) — Win32/GDI** | **Supported** | `CAP: WIN32` (`xcap` `PrintWindow`/GDI, Borderless Window or Windowed Dota 2 recommended) | `%APPDATA%\truesight-dota\config.toml`, `%LOCALAPPDATA%\truesight-dota\cache` | Tested in `windows-latest` CI (Clippy, unit tests, `--release` `--demo` smoke run, `.msi`/`.zip` packaging) and verified on live Windows desktop `dota2.exe` (`#12` closed) |
| **Headless CLI (`--no-default-features`)** | **Supported** | Manual hero commands (`--cli`, `--demo`, `--sync`) + GSI HTTP listener | Same per-OS config/cache paths | Verified cleanly in both Linux and Windows headless CI builds |
| **macOS / Other OS** | **Unsupported** | `CAP: MANUAL` fallback | `$HOME/.config` / `$HOME/.local/share` | Not built or shipped in release artifacts |

### Per-Platform Runtime Dependencies

- **Linux (`x86_64`)**:
  - **Live X11/XWayland capture**: `xprop` (`x11-utils` / `xorg-xprop`) and ImageMagick (`import`) on `PATH`. If missing, TrueSight Dota degrades cleanly to `CAP: MANUAL` while keeping manual hero entry and Dota 2 GSI active.
  - **Wayland & desktop icon integration**: The GUI sets `app_id = "truesight-dota"`, defaults to `1180x700` logical points (`min_inner_size = 640x440` logical points with automatic scrollable fallback below `960x680` logical points so `125%`–`150%` DPI scaling on `720p`/`768p` displays stays usable), and embeds the Gem of True Sight window icon directly from `hero_atlas.bin`. On Wayland/Linux desktop environments (including KDE Plasma `xdg-desktop-portal-kde` global shortcut persistence across launches), run `install-desktop.sh` (included in the release tarball and [`packaging/linux/`](../packaging/linux/)) to register `~/.local/share/applications/truesight-dota.desktop` (`StartupWMClass=truesight-dota`) and the Gem PNG icon (`packaging/icons/truesight-dota.png`). On Wayland, use the Options drawer's **Configure Global Shortcut** button at any time to open or re-bind the compositor global shortcut prompt without restarting, or customize the in-app hotkey (`Ctrl+Shift+T` default) in Options.
  - **Compact Always-On-Top Overlay on Linux (Native `zwlr_layer_shell_v1` + Fallbacks)**: On Wayland compositors advertising `zwlr_layer_shell_v1` (KDE Plasma `kwin_wayland`, Sway, Hyprland, River, Niri, COSMIC, Wayfire), TrueSight Dota now natively maps the overlay on `Layer::Overlay` via `wl_shm` (`overlay_backend.rs`, `overlay_raster.rs`, `wayland_layer.rs`) with `KeyboardInteractivity::None` (never steals Dota 2 keyboard focus), empty `wl_region` click-through (`PASS`), client-side grip drag / SE resize, and HiDPI buffer scaling. Compositors without `zwlr_layer_shell_v1` (GNOME/Mutter) and X11/XWayland sessions automatically fall back to the `eframe` secondary viewport (with optional diagnostic override `TRUESIGHT_OVERLAY_BACKEND=viewport|layer-shell`). Run Dota 2 in **Borderless Window** or **Windowed** mode.
  - **Overlay on Windows**: the app changes the size itself and the window has no sizing border or maximize button, so Windows does not offer to snap it when it is resized or moved to an edge of the screen.
  - **OpenDota / STRATZ sync**: `curl` on `PATH`.
  - **Building GUI from source**: `pkg-config`, `libxkbcommon-dev`, `libxcb-render0-dev`, `libxcb-shape0-dev`, `libxcb-xfixes0-dev`, `libwayland-dev`, `libgl1-mesa-dev`, `libegl1-mesa-dev`, `libgtk-3-dev` (not needed with `--no-default-features`).
- **Windows (`x86_64`, Windows 10 / Windows 11)**:
  - **Compact Always-On-Top Overlay (`PASS` / `Ctrl+Shift+T`)**: Win32 natively implements `HWND_TOPMOST` / `WS_EX_TOPMOST`, cursor click-through (`WS_EX_TRANSPARENT`), and customizable global `RegisterHotKey` (`Ctrl+Shift+T` default, configurable in Options) over **Borderless Window** or **Windowed** Dota 2 without compositor rules (verified against `winit` Win32 implementation and Windows CI smoke checks).
  - **Capture backend**: Built-in Win32/GDI (`xcap`), zero extra runtime downloads, no WGC yellow capture border. Run Dota 2 in **Borderless Window** (recommended) or **Windowed** mode; exclusive fullscreen may yield blank/unreadable `PrintWindow` frames and fall back to manual input.
  - **Process & HTTP sync**: Built-in Windows `System32\tasklist.exe` (resolved via `%SystemRoot%` / `%WINDIR%` to verify owning `dota2.exe` PID) and `curl.exe` (`System32\curl.exe` / `PATH`, invoked with `CREATE_NO_WINDOW`).
  - **Steam detection**: Reads `%ProgramFiles(x86)%\Steam\config\loginusers.vdf`, `%ProgramFiles%\Steam\config\loginusers.vdf`, `%LOCALAPPDATA%\Steam\config\loginusers.vdf`, and `HKCU\Software\Valve\Steam\SteamPath`.
  - **Dual Windows entrypoints (GUI & CLI)**: Release packages ship two binaries sharing the same application logic: `truesight-dota-gui.exe` (Windows GUI subsystem, console-free launcher targeted by the MSI Start Menu shortcut and intended for Explorer launches) and `truesight-dota.exe` (Windows console subsystem entrypoint preserving stdin/stdout/stderr and exit codes for `--cli`, `--demo`, and `--sync`).
  - **Windows SmartScreen / Unsigned Binaries**: Release `.exe` and `.msi` files are open-source community builds and are **not EV/Authenticode code-signed**. Windows SmartScreen may show *"Windows protected your PC"* on first run; verify integrity against the release `SHA256SUMS` file before choosing *More info -> Run anyway*.

---

## 2. Game State Integration (`gamestate_integration_truesight.cfg`)

TrueSight Dota listens on loopback `http://127.0.0.1:4001/` (`TRUESIGHT_GSI_ADDR` override, bounded 64 KiB JSON body limit). Every release archive includes [`packaging/gamestate_integration_truesight.cfg`](../packaging/gamestate_integration_truesight.cfg).

- **From the app (Windows and Linux)**: the quick guide and Options → *Connection with Dota 2* check the installed file, the launch option saved by Steam and whether data arrives. *Install file* / *Update file* copies this version's file into the Dota 2 folder, which is looked for in every Steam library (native, Flatpak and Snap Steam on Linux) or taken from the path you paste. The app never writes Steam's own files, so the launch option is added by hand. Steam saves it when it closes, so a recent change can still show as missing.
- **Windows automatic helper**: Run `install-gsi.ps1` (bundled inside both `truesight-dota-windows-x86_64.msi` and `truesight-dota-windows-x86_64.zip`). It queries `HKCU\Software\Valve\Steam\SteamPath` plus `libraryfolders.vdf` and copies `gamestate_integration_truesight.cfg` into `<SteamLibrary>\steamapps\common\dota 2 beta\game\dota\cfg\gamestate_integration\`.
- **Linux manual placement**: Copy `gamestate_integration_truesight.cfg` to `~/.local/share/Steam/steamapps/common/dota 2 beta/game/dota/cfg/gamestate_integration/gamestate_integration_truesight.cfg` (or `~/.steam/steam/...`).
- **Steam launch option**: In Steam -> Dota 2 -> *Properties* -> *General* -> *Launch Options*, add `-gamestateintegration`.
- **Upgrading from `<= v0.3.2`**: `"items" "1"` is enabled in `gamestate_integration_truesight.cfg` for local-player item build tracking. Existing users upgrading from `<= v0.3.2` should re-install `gamestate_integration_truesight.cfg` (run `install-gsi.ps1` on Windows or copy the updated file on Linux).
- **Updates inside the app** replace the program and, if they are beside it, this file and `install-gsi.ps1`. They do not touch the copy in the Dota 2 folder: the app says at the start when that copy is not the one of the running version, and *Update file* replaces it.
- **Upgrading from `<= v0.8.0-rc.1`**: the file also asks for `abilities`, `events` and `neutralitems`. Only the optional test data uses them, so installing it again matters if you agreed to send that data.

---

## 3. Release Packaging & Verification Procedure

Tagged `v*` builds in [`.github/workflows/release.yml`](../.github/workflows/release.yml) run full format/Clippy/test gates and release `--demo --no-color` smoke tests before publishing:

- `truesight-dota-linux-x86_64.tar.gz` (`truesight-dota`, `gamestate_integration_truesight.cfg`, `truesight-dota.desktop`, `install-desktop.sh`, `truesight-dota.png`, `LICENSE`, `README.md`)
- `truesight-dota-windows-x86_64.msi` (per-user WiX v4 MSI installer into `%LOCALAPPDATA%\Programs\TrueSight Dota` shipping `truesight-dota-gui.exe` and `truesight-dota.exe`, with Start Menu shortcut pointing to `truesight-dota-gui.exe` and Gem icon, no admin UAC required)
- `truesight-dota-windows-x86_64.zip` (portable archive including `truesight-dota-gui.exe`, `truesight-dota.exe`, `gamestate_integration_truesight.cfg`, `install-gsi.ps1`, `truesight-dota.ico`, `LICENSE`, `README.md`)
- `SHA256SUMS` (unified SHA-256 checksums for all artifacts in the release)

Verify checksums locally after download:
```bash
# Linux
sha256sum -c SHA256SUMS --ignore-missing
```
```powershell
# Windows PowerShell
Get-FileHash .\truesight-dota-windows-x86_64.msi -Algorithm SHA256
```

---

## 4. Third-Party Asset & Data Provenance

The repository's [Apache License 2.0](../LICENSE) covers **only the original source code, documentation, and packaging scripts authored in `truesight-dota`**. It does **not** grant or claim Apache-2.0 ownership or relicensing rights over third-party game artwork, names, schemas, or match datasets listed below:

| Asset / Data Source | Location in Repo | Provenance & Rights Notice | Redistribution / Replacement Considerations |
|---------------------|------------------|----------------------------|---------------------------------------------|
| **Base Hero & Gem Atlas + Derived Desktop Icons** (`128` hero `64x36` RGB portraits + Gem artwork) | [`crates/truesight-adapters/assets/hero_atlas.bin`](../crates/truesight-adapters/assets/hero_atlas.bin), [`packaging/icons/truesight-dota.png`](../packaging/icons/truesight-dota.png), [`packaging/windows/truesight-dota.ico`](../packaging/windows/truesight-dota.ico) | Extracted/derived from official **Dota 2** game assets (**Valve Corporation** IP, not Apache-2.0) | Embedded for offline visual matching and HUD/launcher display; redistribution permission / redistributable replacement tracked in `#20` |
| **Arcana / Persona Atlas** (`66` alternate `64x36` RGB portraits) | [`crates/truesight-adapters/assets/hero_alt_atlas.bin`](../crates/truesight-adapters/assets/hero_alt_atlas.bin) | Extracted from official **Dota 2** VPK assets (**Valve Corporation** IP, not Apache-2.0) | Enables visual top-bar recognition of equipped Arcana/Persona skins and of the base portraits Valve has since replaced; same Valve IP boundary applies |
| **Embedded Item Icon Atlas** (`199` `44x32` RGB item icons, `TSIA` header) | [`crates/truesight-adapters/assets/item_atlas.bin`](../crates/truesight-adapters/assets/item_atlas.bin) | Extracted from official **Dota 2** item icons (**Valve Corporation** IP, not Apache-2.0) | Enables offline desktop UI and Build overlay item icons (`SeededItemMetaRepository`); same Valve IP boundary applies |
| **Midway of Madness tables, item & ability icons** (event-only `44x32` items, `40x40` abilities, RGB, `TSIA` header) | [`crates/truesight-adapters/src/midway/data.rs`](../crates/truesight-adapters/src/midway/data.rs), [`crates/truesight-adapters/assets/midway_item_atlas.bin`](../crates/truesight-adapters/assets/midway_item_atlas.bin), [`crates/truesight-adapters/assets/midway_skill_atlas.bin`](../crates/truesight-adapters/assets/midway_skill_atlas.bin) | Win rates, final items and skill points aggregated from public **OpenDota** data (no account identifiers); icons and names from the official **Dota 2** event files (**Valve Corporation** IP, not Apache-2.0) | Rebuilt with [`xtask/midway/build_midway.py`](../xtask/midway/build_midway.py), which needs a local Dota 2 install; same Valve IP boundary applies |
| **Hero Identifiers & GSI Schema** (`npc_dota_hero_*`, `DOTA_GAMERULES_STATE_*`) | `truesight-core`, `truesight-adapters::gsi` | **Valve Corporation** Dota 2 identifiers and Game State Integration schema | Protocol interoperability identifiers only |
| **Embedded Statistical Snapshots & Live Sync** | `crates/truesight-adapters/src/snapshot_data.rs`, `snapshot_pairs.rs`, `item_catalog_data.rs`, `data/*.json`, `xtask/data/`, runtime sync | Derived from public **OpenDota** API (`/api/heroStats`, `/api/heroes/{id}/matchups`, `/api/constants/items`, `/api/constants/patch`; runtime sync adds `/api/players/{id}/heroes`, `/api/players/{id}/matches`, `/api/heroes/{id}/itemPopularity`, `/api/scenarios/itemTimings`); regenerated by `cargo xtask snapshots` (see section 4.1) | Public community API aggregated statistics; refreshed automatically into local cache (`24h` meta/item TTL / `1h` player TTL) |
| **Optional Synergy & Item Purchase Enrichment** | `crates/truesight-adapters/src/sync.rs` | Optional **STRATZ** GraphQL API (`heroStats.heroVsHeroMatchup`, `heroStats.itemStartingPurchase`, `heroStats.itemFullPurchase`) fetched only when user configures `STRATZ_API_TOKEN` (env or onboarding/Account modal) | User-supplied API token; never bundled in repository or releases |

### 4.1 Refreshing the Embedded OpenDota Snapshots

`snapshot_data.rs`, `snapshot_pairs.rs` and `item_catalog_data.rs` are **generated files**; never edit them by hand. The generator is the `xtask` workspace member (a developer tool: neither `truesight-core` nor the release binary depends on it, and plain `cargo build` skips it).

```bash
cargo xtask snapshots all        # fetch fresh OpenDota data, then regenerate the three .rs tables
cargo xtask snapshots fetch      # only refresh data/*.json and xtask/data/{opendota_items,snapshot_meta}.json
cargo xtask snapshots generate   # only regenerate the .rs tables from the committed inputs
cargo xtask snapshots check      # fail if the committed tables differ from what `generate` would write
cargo xtask snapshots recover    # restore the previous inputs after an interrupted or failed `fetch` publication
```

Options: `--date YYYY-MM-DD` (recorded in the headers; default today UTC), `--delay-ms` (pause between requests, default `1000`), `--raw-dir <dir>` (keep every raw response; responses already present are reused, so an interrupted fetch can resume), `--root <dir>`.

**When.** After each balance patch, once OpenDota's per-rank aggregates have settled (about a week), and whenever `/api/constants/patch` lists a newer patch than the header of the generated files. Review the generator warnings, run the verification commands below, and commit `data/`, `xtask/data/` and the three tables together in one `data:` commit.

**What is fetched (public aggregates only, sequential, about 1 s apart, no account identifiers).** `/api/heroStats`, `/api/heroes/{id}/matchups` for every hero, `/api/constants/items` and `/api/constants/patch`. Raw heroStats and matchups are committed under `data/`; the items capture is trimmed to the fields the catalog needs (`xtask/data/opendota_items.json`); the patch name, release date and fetch date live in `xtask/data/snapshot_meta.json` and are stamped into every generated header.

**Fetch is staged, not incremental.** `fetch` downloads and validates the whole capture (heroStats, every hero's matchups, items, patch metadata) in memory with the same parsers `generate` uses, so a failed or invalid request never touches `data/` or `xtask/data/`. Publication starts by creating the marker `data/.snapshot-publish-incomplete` atomically (create-new, recording the owner pid and start time): it is the lock, taken before any shared staging path is touched, so a second `fetch` that finds it exits with an "in progress" error and changes nothing. The marker also records a phase (`staging`, `publishing`, `committed`), and every change of it replaces the file atomically (write a sibling, rename over it). The owner writes every file next to its target as `<name>.fetch-tmp`, copies each existing target to `<name>.fetch-bak`, lists the targets in the marker (`publishing`), and renames the temps over the published inputs (`snapshot_meta.json` last). Only when every rename succeeded does it record `committed`, and only then does it delete the backups and, last, the marker (only the owner removes the marker it created). If a step before the commit record fails, the files already replaced are restored from their backups and, when every restore worked, temps, backups and marker are removed and the error is returned, so the previous input set stays intact. If a restore fails, or the process is killed mid-publish, the marker and the backups stay on disk: `generate`, `check` and a new `fetch` refuse to run while the marker exists, and `cargo xtask snapshots recover` decides by phase. A `committed` marker keeps the new inputs and only deletes leftovers; any other phase restores every previous input from its backup (deleting files that did not exist before), and if an expected backup is missing it changes nothing, reports it and keeps the marker. `recover` is safe to run twice, but never run it while a `fetch` is still publishing, because it would remove that fetch's lock (`git checkout -- data xtask/data` is the manual equivalent).

**How each table is derived (deterministic: same inputs, same bytes).**

| Table | Derivation |
|-------|------------|
| `snapshot_data.rs` | Same smoothing as the live sync (`parse_hero_stats_json`): 7 rank-tier win rates with a 25-game 50% prior, an extrapolated Immortal slot, 7-day momentum. Attack type and `has_disable` / `has_initiation` come from the OpenDota `roles` tags. Ordered Pos 1-5 `primary_roles` are **curated** in `xtask/data/curated_hero_roles.json` (OpenDota has no such data); `role_offsets` follow from that order. Names come from `localized_name`, except the abbreviations listed in `display_name` (`xtask/src/heroes.rs`), such as `Bex` for Bex & Bogg. Personal comfort is always neutral (`0 / 0 / 0.0`). |
| `snapshot_pairs.rs` counters | Observed `wins/games` of hero A against B, shrunk toward the strength gap of the two heroes (120 pseudo-games, hero strength smoothed with 100), clamped to +-750 bp, computed once per unordered pair and mirrored with a sign flip, so antisymmetry is structural. Pairs OpenDota does not report stay at `0` bp with `vs_matches = 1`. 26 hand-set pairs (for example Axe vs Anti-Mage) are carried in `xtask/data/pair_priors.json` (`counter_overrides_bp`) and replace the model. |
| `snapshot_pairs.rs` synergy | **Not derivable from OpenDota** (its matchup endpoint is `vs` only), so the symmetric, zero-mean synergy prior is carried over verbatim in `xtask/data/pair_priors.json` (`synergy_bp`); unknown pairs stay `0`. Live STRATZ `with` synergy remains an optional runtime overlay. |
| `item_catalog_data.rs` | Every non-recipe item with a shop cost, minus the curated exclusions and plus the forced zero-cost items listed in `xtask/src/catalog.rs`; recipe scrolls are removed from components and upgrade levels without upstream components chain to the previous level. New patch items therefore enter automatically. |

**Invariants the generator and the tests enforce** (`AGENTS.md` section 2): `counter(A, B) = -counter(B, A)` and `counter(A, A)` absent, `synergy(A, B) = synergy(B, A)` with every row mean within 1.5 bp of zero, a row for every hero in `heroStats`, neutral personal comfort. `generate` refuses to write a table that breaks them, and `cargo test --workspace` fails when the committed tables stop matching `generate`.

**Reproduction proof (run on the 7.41-era inputs before the 7.42 refresh).** Feeding the previously committed `data/*.json` to the generator reproduced the previously committed tables: hero table and item catalog byte-identical apart from the new header, synergy and `vs_matches` identical for all 16,002 pairs, counters exact for 13,418 cells (83.9%), within 1 bp for 15,612 (97.6%), within 5 bp for 15,976, maximum difference 11 bp (almost all on pairs with very strong heroes such as Treant Protector; the original strength estimate cannot be recovered). The 26 curated override pairs are the cells where the older table had been hand-edited.

**Not covered by the generator.** `item_atlas.bin`, `hero_atlas.bin` and `hero_alt_atlas.bin` are extracted from Valve game assets (section 4 table) and have no reproducible, redistributable public source, so new item or hero icons must be added manually, outside this procedure. A base hero portrait is the 256x144 image of the official hero page reduced to 64x36 with a Lanczos filter, stored in hero id order; `vision/tests/hero_coverage.rs` fails while a snapshot hero has no portrait. After adding items to the catalog, check the atlas for the same ids (`item_atlas.bin` must contain every catalog id).

**Checks before committing a refresh.**

```bash
cargo xtask snapshots check
cargo fmt --all -- --check
cargo clippy --workspace --all-features --all-targets -- -D warnings
cargo test --workspace --all-features
cargo test --workspace --no-default-features
```

Tests that read `~/.config/truesight-dota` must run with isolated state: `HOME=$(mktemp -d) XDG_CACHE_HOME=$HOME/.cache XDG_CONFIG_HOME=$HOME/.config cargo test ...` (keep `RUSTUP_HOME` and `CARGO_HOME` pointing at your real toolchain).

### 4.2 Synthetic Match Simulator (`cargo xtask simulate`)

A developer-only GSI client that plays a scripted match against a running TrueSight, so the in-game workload (draft, local-hero identity, inventory changes, ticking clock) and its CPU and memory cost can be reproduced without opening Dota 2. It POSTs the same JSON shape the game sends (`provider`, `map`, `player`, `hero`, `items`, `draft`, plus the adapter's `truesight_pick` command for the picks) over plain `std::net::TcpStream` HTTP/1.1; it adds no dependency and never touches the release binary. The xtask binary does not depend on `truesight-adapters` (it regenerates that crate's sources); hero ids, slugs and item builds come from the committed generator inputs (`data/opendota_hero_stats.json`, `xtask/data/opendota_items.json`), and tests prove they equal the embedded tables.

```bash
# Terminal 1: the unmodified release binary (or `cargo run --release -p truesight-app`)
~/.local/bin/truesight-dota

# Terminal 2: a 30 in-game-minute match played at 10x, i.e. about 3 real minutes
cargo xtask simulate --duration 30m --speed 10
```

The script runs main menu, hero selection (4 bans, then 10 picks that appear one at a time for both teams), strategy time, `GAME_IN_PROGRESS` (clock advancing every tick, starting items followed by component and finished-item purchases every 45 in-game seconds), and an optional post-game. The local hero, team, draft and item builds are all derived from `--seed`, so a run is repeatable; hero ids and item slugs match the embedded snapshots. No Steam id is ever sent, so a run never links an account or syncs a player profile from OpenDota.

| Option | Default | Meaning |
|--------|---------|---------|
| `--addr <host:port>` | `127.0.0.1:4001` | GSI listener (match the target's `TRUESIGHT_GSI_ADDR`). |
| `--duration <time>` | `10m` | In-game length of the game phase (`90s`, `30m`, `1h30m`). |
| `--tick-ms <ms>` | `100` | Real time between POSTs, 1–60000 ms (the shipped `.cfg` throttles at 0.1 s). |
| `--speed <factor>` | `1` | In-game seconds per real second; the run takes about `duration / speed` real time. |
| `--seed <n>` | `1` | Selects hero, team, draft and builds. |
| `--no-post-game` | off | Stop after the game phase. |
| `--dry-run` | off | Print every payload without sending (CI-friendly, no network). |

**Make TrueSight believe Dota 2 is running.** The compact overlay, and with it the post-draft build view that dominated in-game CPU in #119, only shows while a process whose name is `dota2` is alive. Without one, a simulated match exercises GSI parsing and the main window but not the overlay. A stand-in process is enough:

```bash
cp /usr/bin/sleep /tmp/dota2 && /tmp/dota2 3600 &   # process name `dota2`, no game, no window
```

Use an isolated copy of the config (`HOME`/`XDG_*` pointing at a temporary directory with a copy of `~/.config/truesight-dota` and `~/.local/share/truesight-dota`) and a spare port (`TRUESIGHT_GSI_ADDR=127.0.0.1:4101`, `--addr 127.0.0.1:4101`) when another TrueSight is already open. To find what keeps a window repainting, log `ctx.repaint_causes()` from a temporary probe: it names the egui source line that requested the frame.

It prints each phase change and ends with `posts sent: N, failed: M`; it gives up after 5 consecutive failures (usually TrueSight is not running or listens elsewhere) and exits non-zero when any POST failed.

**Pairing it with measurements** (start the simulator, then sample the TrueSight process):

```bash
PID=$(pgrep -x truesight-dota)
# Resident memory (PSS) and CPU time every 5 s from /proc
while kill -0 "$PID" 2>/dev/null; do
  awk '/^Pss:/{pss=$2} END{printf "pss_kb=%s ", pss}' /proc/$PID/smaps_rollup
  awk '{printf "utime+stime_ticks=%d\n", $14+$15}' /proc/$PID/stat
  sleep 5
done

perf record -F 99 -g -p "$PID" -- sleep 120   # CPU profile of 2 simulated minutes; then `perf report` (needs kernel.perf_event_paranoid <= 1)
heaptrack -p "$PID"                           # allocation profile (attach, or launch the binary under `heaptrack` instead)
```

**Limits.** The payloads are synthetic: no account data, no screen capture and no vision pipeline (picks arrive through the GSI `truesight_pick` command, so the vision worker's CPU cost is not exercised), and the listener serves one request at a time exactly as in a real match. Replaying recorded captures is future work. Do not point it at a TrueSight you are using for a real game: the synthetic draft replaces the live one.

