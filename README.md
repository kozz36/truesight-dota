# TrueSight Dota

**A free, open-source draft and item-build companion for Dota 2.** TrueSight watches your draft, estimates each team's chance to win, suggests heroes for your role, and once picks are locked shows a match-tailored item build in a small overlay that sits on top of the game.

- **Live draft help**: allied and enemy picks are detected automatically from Dota 2's official Game State Integration (GSI) and the visible top-bar portraits. You can also type heroes in by hand.
- **Hero suggestions for your role**: each candidate shows its projected win chance, how it counters the enemy, how it fits your team and, for you, how comfortable you are on it.
- **Item builds after the draft**: starting items plus early, core and late items, adapted to the enemy lineup.
- **Your bracket, your games**: switch between the 8 medals (Herald to Immortal), and optionally link your Steam account so your own recent results count.
- **Languages**: English, Español, Русский, Português (Brasil).

## Resource Use

TrueSight is lightweight. It is a single native program, not a browser or Electron app, and it does not run inside Dota 2. Download size is about 20 MB.

| Measured on Linux (KDE Plasma, 16-thread CPU) | Idle, Dota 2 closed | During a match (two matches, ~90 min) |
|---|---|---|
| Memory (PSS) | ~65 MB | ~55 MB median, 62 MB max |
| of which private to TrueSight | ~32 MB | 20–36 MB, flat over the match |
| CPU (share of one core) | under 1% | ~8% (about 0.5% of the whole CPU) |

The rest of the memory is shared system libraries such as the graphics driver. During a match, about two thirds of that CPU time is the screen-capture helper that reads the top-bar portraits once per second.

## Safe to Use

TrueSight only reads what Dota 2 and the screen already show you:

- **No memory reading, no DLL injection, no graphics hooks, no packet sniffing.**
- **No input automation**: it never clicks, types, picks or buys for you.
- **No enemy scouting**: it never looks up enemy players' profiles or match history.
- It uses Valve's official GSI for your own player, the public top-bar hero portraits (in the co-op event view, also your own shop), and public hero statistics from OpenDota (and STRATZ if you connect it).
- **Nothing is sent about you without asking.** The app asks once whether it may send test data (your own GSI game data, without Steam ID, names, chat or match number; deleted after 30 days). It is off until you say yes, and Options has the switch. Details: [`SECURITY.md`](SECURITY.md).

Full policy: [`docs/compliance.md`](docs/compliance.md). Tournaments and leagues may ban third-party overlays; do not use TrueSight there unless the organizer allows it.

## Install

Download the latest release from [**Releases**](https://github.com/kozz36/truesight-dota/releases/latest). Each release includes a `SHA256SUMS` file to verify the download.

### Windows 10 / 11

1. Run `truesight-dota-windows-x86_64.msi` (no admin rights needed), or unzip `truesight-dota-windows-x86_64.zip`.
   The builds are not code-signed, so SmartScreen may warn on first run: choose *More info → Run anyway*.
2. Open TrueSight: the first step of the quick guide shows what is missing to connect it to Dota 2 and installs the data file with one click. (`install-gsi.ps1`, in the installer folder and the zip, does the same by hand.)
3. Start **TrueSight Dota** from the Start Menu.

### Linux (x86_64)

1. Extract `truesight-dota-linux-x86_64.tar.gz` and run `./install-desktop.sh` to add the app launcher and icon.
2. Copy `gamestate_integration_truesight.cfg` into
   `~/.local/share/Steam/steamapps/common/dota 2 beta/game/dota/cfg/gamestate_integration/` (create the folder if needed).
3. For automatic pick detection from the screen, install `xprop` and ImageMagick (`import`). Without them you can still enter picks by hand, and GSI keeps working.

### Both systems

- In Steam → Dota 2 → *Properties* → *Launch Options*, add `-gamestateintegration`.
- Play Dota 2 in **Borderless Window** or **Windowed** mode so the overlay can stay on top.

Details per platform (Wayland, KDE shortcuts, troubleshooting capture): [`docs/platforms-and-assets.md`](docs/platforms-and-assets.md).

## Reading the Screen

| What you see | What it means |
|---|---|
| **ALLIES WIN** / **ENEMIES WIN** | Estimated chance to win for each team with the current picks. |
| **NET** / **THREAT** on a hero card | How much that hero adds to its team: meta strength, counters and synergy combined. |
| **Suggested Picks** → **Projected Win** | Your team's chance to win if you pick that hero in the selected role. It matches the ALLIES WIN value after you pick it. |
| **Comfort** | How well you play that hero, from your own recent matches. It only counts for your own slot, while Dota 2 is running and GSI has confirmed your hero. When you simulate picks by hand, the estimate is team-only. |
| **Overlay** (`F8`) | A compact always-on-top window with picks or your item build. Drag the grip to move it, the corner to resize it. |
| **PASS** (`Ctrl+Shift+T`) | Makes the overlay click-through so it never blocks the game. Press again to unlock. The shortcut can be changed in Options. |
| **Theme** (Options → Appearance) | Gem of True Sight (default), Bloodstone, Octarine Core, Aghanim's Scepter, Ethereal Blade, Aether Lens or Sober. The overlay can follow the app or always stay Sober. Each rendered theme has its own ambient light, which flares up on a click (at most once every 10 seconds by default, adjustable from 5 to 60); it can be turned off, always pauses during a match and never runs in the overlay. |
| **Midway of Madness event view** (opens by itself with GSI, or in Options; experimental) | The overlay switches to the four-player event: it reads your team from the screen (you can also click heroes), shows who fits best next, the items and skill order winning players use, and which item path of your own shop they took most. With GSI, **Next purchase** numbers the next three items to work towards, the first one highlighted, with the parts you already have, the share of winners that had each one and the gold missing (the editor can switch it to a single item), and the skills mark the one to level. **Secret items** shows how to build the ones of your hero. The **pencil** in the overlay opens an editor over the whole screen: take sections out as loose pieces, join them side by side or stacked, resize or hide them, pick how the items are shown, and choose a normal, thin or no frame for each piece. Loose pieces always let clicks through to the game. Rates mix every difficulty. |
| **Updates** (Options) | Choose official versions only or test versions (RC) too, check with the button, and install with one more click. **Tell me about new versions** is on by default: the app asks GitHub at start and every 6 hours, and offers a new version in the main window without installing it. **Update automatically** is off by default; when on, new versions are installed while Dota 2 is closed. |

The in-app **Quick Guide** (the `i` button in the top bar) walks through the same steps.

## Troubleshooting

- **The overlay stays on picks during a match, or shows no items**: Dota 2 is not sending game data. Options shows it in red next to "GSI". Open Options → **Connection with Dota 2** to see which step is missing, and restart Dota 2.
- **Picks are not detected**: check the GSI file location and the `-gamestateintegration` launch option, then restart Dota 2. Exclusive fullscreen can block screen capture; use Borderless Window.
- **The overlay hides behind Dota 2 on Linux Wayland**: see the Wayland notes in [`docs/platforms-and-assets.md`](docs/platforms-and-assets.md).
- **Stats look out of date**: press **SYNC DB** in Options to refresh from OpenDota.

Found a bug or have an idea? [Open an issue](https://github.com/kozz36/truesight-dota/issues).

## For Developers

Architecture, statistical guarantees, the terminal CLI and test commands: [`docs/development.md`](docs/development.md). Contribution rules: [`CONTRIBUTING.md`](CONTRIBUTING.md) and [`AGENTS.md`](AGENTS.md). Security: [`SECURITY.md`](SECURITY.md).

## License

Source code is licensed under [Apache-2.0](LICENSE).

Hero portraits, item icons, the Gem artwork, and Dota 2 hero and item names are the property of **Valve Corporation** and are not covered by this license. Matchup and player statistics come from the public **OpenDota** API, and optionally from **STRATZ** when you connect a token. TrueSight Dota is an independent project and is not affiliated with or endorsed by Valve. Asset provenance: [`docs/platforms-and-assets.md`](docs/platforms-and-assets.md).
