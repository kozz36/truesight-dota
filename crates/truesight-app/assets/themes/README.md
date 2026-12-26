# Theme assets

Original renders made for this project with Blender Cycles, inspired by the materials of Dota 2 items.
Surface textures and studio lighting come from ambientCG and Poly Haven (both CC0). No Valve artwork is
included.

| File | Use | Notes |
|------|-----|-------|
| `<theme>/card_bar.png`, `card_tall.png`, `card_wide.png` | Window cards, picked by aspect ratio | 256-colour RGBA, drawn as nine-slices |
| `<theme>/overlay_draft.png`, `overlay_build.png` | Compact overlay frames | Transparent reading area |
| `<theme>/jewel.png` | Centre jewel, top bar and overlay mark | |
| `thumbs.png` | Theme picker | One 80x64 cell per rendered theme, in `UiTheme::ALL` order |

`../fonts` holds the title and text fonts of each theme, cut by `build_fonts.py`, under the SIL Open Font
License (texts alongside). The Sober theme uses the default font.
