#!/usr/bin/env python3
"""Builds the embedded tables of the Midway of Madness event (four-player co-op).

    python3 xtask/midway/build_midway.py fetch    --cache DIR --since UNIX --until UNIX [--sample 600]
    python3 xtask/midway/build_midway.py generate --cache DIR --game ".../dota 2 beta/game"

`fetch` only reads public OpenDota data: SQL aggregates of hero and pair win rates, plus the final
items and skill points of a random sample of won runs. No account identifier is kept in the output.
`generate` needs a local Dota 2 install for the names and icons of the items that only exist in the
event and of the recommended skills, and writes `src/midway/data.rs`, `assets/midway_item_atlas.bin` and
`assets/midway_skill_atlas.bin` in `crates/truesight-adapters`.
Requires Pillow, numpy and keyvalues3.
"""

import argparse
import collections
import datetime
import io
import json
import pathlib
import re
import struct
import subprocess
import time

ROOT = pathlib.Path(__file__).resolve().parents[2]
ADAPTERS = ROOT / "crates/truesight-adapters"
API = "https://api.opendota.com/api/"
ICON = (44, 32)
SKILL_ICON = (40, 40)
# Pseudo-games that shrink a pair towards what its two heroes explain on their own.
PAIR_SHRINK = 200
# Items whose texture has another name (`AbilityTextureName` in the event scripts).
ICON_NAMES = {"dc_arcanists_armor": "force_field", "dc_khanda": "angels_demise"}
ITEMS_PER_HERO = 8
MIN_ITEM_SHARE = 0.08
# The shop table keeps rarer items too: "almost nobody buys this" is also an answer.
MIN_SHOP_SHARE = 0.01
# Lineups this common that almost never win are unattended accounts, not teams.
JUNK_GAMES, JUNK_WIN_RATE = 100, 0.1


def get(path, *extra):
    out = subprocess.run(
        ["curl", "-sf", "--max-time", "90", API + path, *extra], capture_output=True, check=True
    )
    return json.loads(out.stdout)


def sql(query):
    answer = get("explorer", "-G", "--data-urlencode", "sql=" + query)
    if not answer.get("rows"):
        raise SystemExit(f"OpenDota returned no rows: {answer.get('err')}")
    return answer["rows"]


def fetch(args):
    cache = pathlib.Path(args.cache)
    (cache / "matches").mkdir(parents=True, exist_ok=True)
    where = (
        "game_mode = 19 and lobby_type = 12 "
        f"and start_time >= {args.since} and start_time < {args.until}"
    )
    base = (
        "with t as (select (select array_agg(e order by e) from unnest(radiant_team) e) team, "
        f"radiant_win::int w from public_matches where {where}), "
        f"junk as (select team from t group by 1 having count(*) >= {JUNK_GAMES} "
        f"and avg(w) < {JUNK_WIN_RATE}), "
        "runs as (select * from t where team not in (select team from junk) and not (0 = any(team))) "
    )
    data = {
        "since": args.since,
        "until": args.until,
        "total": sql(base + "select count(*) n, sum(w) w from runs")[0],
        "heroes": sql(
            base + "select h, count(*) n, sum(w) w "
            "from (select unnest(team) h, w from runs) x group by 1 order by 1"
        ),
        "pairs": sql(
            base + "select a.h a, b.h b, count(*) n, sum(w) w "
            "from runs, unnest(team) a(h), unnest(team) b(h) where a.h < b.h group by 1, 2 order by 1, 2"
        ),
    }
    (cache / "aggregates.json").write_text(json.dumps(data))
    ids_file = cache / "ids.txt"
    if not ids_file.exists():
        rows = sql(
            f"select match_id from public_matches where {where} and radiant_win "
            f"order by random() limit {args.sample}"
        )
        ids_file.write_text("".join(f"{row['match_id']}\n" for row in rows))
    for match_id in ids_file.read_text().split():
        target = cache / "matches" / f"{match_id}.json"
        if not target.exists():
            target.write_text(json.dumps(get(f"matches/{match_id}")))
            time.sleep(1)
    for name in ("item_ids", "ability_ids"):
        (cache / f"{name}.json").write_text(json.dumps(get(f"constants/{name}")))


class Vpk:
    """Minimal reader of Valve's `pak01_dir.vpk` archives."""

    def __init__(self, path):
        self.path = path
        raw = path.read_bytes()
        version, tree = struct.unpack("<4x2I", raw[:12])
        header = 12 if version == 1 else 28
        tree_bytes, pos = raw[header : header + tree], 0
        self.data_start, self.files = header + tree, {}

        def text():
            nonlocal pos
            end = tree_bytes.index(b"\0", pos)
            value, pos = tree_bytes[pos:end].decode("utf8", "replace"), end + 1
            return value

        while ext := text():
            while folder := text():
                while name := text():
                    _, inline, archive, offset, length, _ = struct.unpack(
                        "<IHHIIH", tree_bytes[pos : pos + 18]
                    )
                    pos += 18
                    head = tree_bytes[pos : pos + inline]
                    pos += inline
                    self.files[f"{folder}/{name}.{ext}"] = (archive, offset, length, head)

    def read(self, name):
        archive, offset, length, head = self.files[name]
        if not length:
            return head
        own = archive == 0x7FFF
        path = self.path if own else self.path.with_name(f"pak01_{archive:03}.vpk")
        with path.open("rb") as file:
            file.seek(offset + (self.data_start if own else 0))
            return head + file.read(length)


def decode_icon(raw, icon_size=ICON):
    """RGB pixels of an icon: DXT5 in YCoCg, an embedded PNG, or plain BGRA."""
    import numpy as np
    from PIL import Image

    blocks = 8 + struct.unpack("<I", raw[8:12])[0]
    for index in range(struct.unpack("<I", raw[12:16])[0]):
        at = blocks + 12 * index
        if raw[at : at + 4] == b"DATA":
            data = at + 4 + struct.unpack("<I", raw[at + 4 : at + 8])[0]
    width, height = struct.unpack("<2H", raw[data + 20 : data + 24])
    pixel_format = raw[data + 26]
    if pixel_format in (16, 28):
        if pixel_format == 16:
            icon = Image.open(io.BytesIO(raw[raw.index(b"\x89PNG") :])).convert("RGBA")
        else:
            pixels = raw[-width * height * 4 :]
            icon = Image.frombytes("RGBA", (width, height), pixels, "raw", "BGRA")
        image = Image.new("RGBA", icon.size, (0, 0, 0, 255))
        image.alpha_composite(icon)
        image = image.convert("RGB")
    elif pixel_format == 2:
        # Blocks cover 4x4 pixels, so odd sizes are padded.
        full_w, full_h = -(-width // 4) * 4, -(-height // 4) * 4
        size = full_w * full_h
        dds = b"DDS " + struct.pack("<7I44x", 124, 0x1007, full_h, full_w, size, 0, 0)
        dds += struct.pack("<2I4s5I5I", 32, 4, b"DXT5", 0, 0, 0, 0, 0, 0x1000, 0, 0, 0, 0)
        px = np.asarray(Image.open(io.BytesIO(dds + raw[-size:])).convert("RGBA"), float)
        scale = px[..., 2] / 8 + 1
        orange, green, luma = (px[..., 0] - 128) / scale, (px[..., 1] - 128) / scale, px[..., 3]
        rgb = np.stack([luma + orange - green, luma + green, luma - orange - green], -1)
        image = Image.fromarray(np.clip(rgb, 0, 255).astype("uint8")).crop((0, 0, width, height))
    else:
        raise SystemExit(f"unsupported texture format {pixel_format}")
    return image.resize(icon_size, Image.Resampling.LANCZOS).tobytes()


def decode_text(raw):
    return raw.decode("utf-16" if raw[:2] == b"\xff\xfe" else "utf-8-sig", "replace")


def skill_order(players, names):
    """Most common order in which winners finish their basic abilities, and its share."""
    orders = collections.Counter()
    for player in players:
        points = collections.defaultdict(list)
        for index, ability in enumerate(player.get("ability_upgrades_arr") or []):
            if not names.get(ability, "special_bonus").startswith("special_bonus"):
                points[ability].append(index)
        most = max(map(len, points.values()), default=0)
        # The ultimate has fewer levels than the basic abilities.
        basics = [a for a, at in points.items() if len(at) == most]
        if most >= 4 and len(basics) >= 2:
            orders[tuple(sorted(basics, key=lambda a: points[a][-1])[:3])] += 1
    if not orders:
        return (), 0.0
    order, count = orders.most_common(1)[0]
    return order, count / sum(orders.values())


def event_recipes(text):
    """`{result slug: [component slugs]}` of the recipes in the event's item script."""
    recipes, result = {}, None
    for line in text.splitlines():
        if found := re.search(r'"ItemResult"\s+"item_(\w+)"', line):
            result = found[1]
        elif (found := re.search(r'"\d+"\s+"((?:item_\w+;?)+)\*?"', line)) and result:
            recipes.setdefault(result, [i.removeprefix("item_") for i in found[1].split(";") if i])
    return recipes


def event_antiques(text):
    """Slugs of the items the script marks as antiques, which the shop seldom offers."""
    antiques, name = set(), None
    for line in text.splitlines():
        if found := re.match(r'\t"item_(\w+)"', line):
            name = found[1]
        elif re.search(r'"IsAntique"\s+"1"', line) and name:
            antiques.add(name)
    return antiques


def hero_antiques(raw):
    """`{hero name: [item slug]}`: antiques the shop can offer to each hero."""
    import keyvalues3

    blocks = 8 + struct.unpack("<I", raw[8:12])[0]
    for index in range(struct.unpack("<I", raw[12:16])[0]):
        at = blocks + 12 * index
        if raw[at : at + 4] == b"DATA":
            offset, size = struct.unpack("<2I", raw[at + 4 : at + 12])
            data = raw[at + 4 + offset : at + 4 + offset + size]
    pools = keyvalues3.read(io.BytesIO(data)).value
    return {
        str(pool["m_sHeroName"]).removeprefix("npc_dota_hero_"): [
            str(item).removeprefix("item_") for item in pool["m_Antiques"]["m_vecItemNames"]
        ]
        for pool in pools.values()
        if isinstance(pool, dict)
    }


def event_costs(text):
    """`{slug: cost}` of the items in the event's script; a crafted item costs its whole price."""
    costs, name = {}, None
    for line in text.splitlines():
        if found := re.match(r'\t"item_(\w+)"', line):
            name = found[1]
        elif (found := re.search(r'"ItemCost"\s+"(\d+)"', line)) and name:
            costs.setdefault(name, int(found[1]))
    return costs


def generate(args):
    cache, game = pathlib.Path(args.cache), pathlib.Path(args.game)
    vpk = Vpk(game / "dota/pak01_dir.vpk")
    addon = "scripts/npc/dark_carnival_addon_copy/npc_ability_ids_dark_carnival_addon.txt"
    slugs = {int(i): n for n, i in re.findall(r'"([^"]+)"\s+"(\d+)"', decode_text(vpk.read(addon)))}
    for i, name in json.loads((cache / "item_ids.json").read_text()).items():
        slugs.setdefault(int(i), f"item_{name}")
    for i, name in json.loads((cache / "ability_ids.json").read_text()).items():
        if i.isdigit():
            slugs.setdefault(int(i), name)
    titles = {}
    for raw in (
        vpk.read("resource/localization/abilities_english.txt"),
        (game / "dota_addons/dark_carnival/resource/addon_english.txt").read_bytes(),
    ):
        for key, value in re.findall(
            r'"DOTA_Tooltip_ability_(\w+)"\s+"((?:[^"\\]|\\.)*)"', decode_text(raw), re.I
        ):
            titles[key.lower()] = value

    data = json.loads((cache / "aggregates.json").read_text())
    total = int(data["total"]["n"])
    mean = int(data["total"]["w"]) / total
    heroes = {r["h"]: (int(r["n"]), int(r["w"]) / int(r["n"])) for r in data["heroes"]}
    pairs = []
    for row in data["pairs"]:
        a, b, games, wins = row["a"], row["b"], int(row["n"]), int(row["w"])
        expected = heroes[a][1] + heroes[b][1] - mean
        delta = (wins + PAIR_SHRINK * expected) / (games + PAIR_SHRINK) - expected
        pairs.append((a, b, round(delta * 10_000)))

    winners = collections.defaultdict(list)
    for path in sorted((cache / "matches").glob("*.json")):
        match = json.loads(path.read_text())
        if match["radiant_win"]:
            for player in match["players"]:
                winners[player["hero_id"]].append(player)
    catalog = {
        int(i)
        for i in re.findall(r"item_row\w*\(\s*(\d+),", (ADAPTERS / "src/item_catalog_data.rs").read_text())
    }
    source = (ADAPTERS / "src/item_catalog_data.rs").read_text()
    parts = {
        int(i): {int(c) for c in re.findall(r"\d+", components)}
        for i, components in re.findall(r"_row\(\s*(\d+),[^;]*?&\[([^\]]*)\]", source)
    }
    ids = {slug.removeprefix("item_"): i for i, slug in slugs.items() if slug.startswith("item_")}
    script = game / "dota_addons/dark_carnival/scripts/npc/npc_items_custom.txt"
    script = decode_text(script.read_bytes())
    costs = event_costs(script)
    antiques = sorted(ids[slug] for slug in event_antiques(script) if slug in ids)
    recipes = {
        ids[result]: (costs[result], [ids[c] for c in components if c in ids])
        for result, components in event_recipes(script).items()
        if result in ids and costs.get(result)
    }
    crafted = {
        ids[result]: {ids[c] for c in components if c in ids}
        for result, components in event_recipes(script).items()
        if result in ids
    }
    parts.update(crafted)
    # Event items that are bought whole, as parts of others.
    for slug, cost in costs.items():
        if slug in ids and not slug.startswith("recipe_") and cost:
            recipes.setdefault(ids[slug], (cost, []))

    def with_parts(item):
        """The item and everything it is built from."""
        found, pending = set(), [item]
        while pending:
            if (one := pending.pop()) not in found:
                found.add(one)
                pending.extend(parts.get(one, ()))
        return found

    pools = hero_antiques(vpk.read("scripts/dark_carnival_game_mode_item_pool.vdata_c"))
    shop, secrets = [], []
    builds, used = [], set()
    for hero in sorted(heroes):
        players, counts = winners[hero], collections.Counter()
        for player in players:
            counts.update({player[f"item_{slot}"] for slot in range(6)} - {0})
        items = [
            (item, round(100 * n / len(players)))
            for item, n in sorted(counts.items(), key=lambda c: (-c[1], c[0]))
            if n / len(players) >= MIN_ITEM_SHARE
        ][:ITEMS_PER_HERO]
        paths = collections.Counter()
        for player in players:
            owned = {player[f"item_{slot}"] for slot in range(6)} - {0}
            paths.update(set().union(*map(with_parts, owned)))
        shop.append(
            (hero, [(i, round(100 * n / len(players))) for i, n in sorted(paths.items())
                    if n / len(players) >= MIN_SHOP_SHARE])
        )
        order, share = skill_order(players, slugs)
        used.update(item for item, _ in items)
        # The hero owns its skills, so their names say which pool is its own.
        pool = next(pools[name] for name in pools if slugs[order[0]].startswith(name))
        craft = [ids[slug] for slug in pool if slug in ids and recipes.get(ids[slug], (0, []))[1]]
        shares = {item: round(100 * counts[item] / len(players)) for item in craft}
        secrets.append((hero, sorted(shares.items(), key=lambda c: (-c[1], c[0]))))
        used.update(part for item in craft for part in recipes[item][1])
        skills = [(a, titles[slugs[a].lower()]) for a in order]
        builds.append((hero, len(players), items, skills, round(100 * share)))

    # The shop also offers event items that no sampled winner kept.
    used.update(item for item in crafted if slugs[item].lower() in titles)
    # Some parts have no name in the game texts.
    title = lambda slug: titles.get(slug.lower(), slug.removeprefix("item_").replace("_", " ").title())
    entries = []
    for item in sorted(used - catalog):
        slug = slugs[item].removeprefix("item_")
        folder = "panorama/images/items/"
        candidates = [
            f"{folder}{path}_png.vtex_c"
            for name in (ICON_NAMES.get(slug, slug), slug.removeprefix("dc_"), slug.removeprefix("dc_") + "_str")
            for path in (f"dark_carnival_game_mode/{name}", name)
        ]
        icon = next((c for c in candidates if c in vpk.files), None)
        if icon is None:
            print(f"warning: no icon for {slug} ({item})")
            continue
        entries.append(struct.pack("<H", item) + decode_icon(vpk.read(icon)))
    atlas = b"TSIA" + struct.pack("<3H", len(entries), *ICON) + b"".join(entries)
    (ADAPTERS / "assets/midway_item_atlas.bin").write_bytes(atlas)

    # Event versions of an ability reuse the texture of the original one.
    textures, name = {}, None
    for file in ("npc_abilities_override.txt", "npc_abilities_custom.txt"):
        text = decode_text((game / "dota_addons/dark_carnival/scripts/npc" / file).read_bytes())
        for line in text.splitlines():
            if top := re.match(r'\t"(\w+)"\s*(//.*)?$', line):
                name = top[1]
            elif texture := re.search(r'"AbilityTextureName"\s+"([^"]+)"', line):
                textures.setdefault(name, texture[1])
    skill_entries = []
    for skill in sorted({skill for build in builds for skill, _ in build[3]}):
        slug = slugs[skill]
        names = (textures.get(slug, slug), slug, re.sub(r"_dc(?=_|$)", "", slug))
        paths = [f"panorama/images/spellicons/{n}_png.vtex_c" for n in names]
        icon = next((p for p in paths if p in vpk.files), None)
        if icon is None:
            raise SystemExit(f"no icon for {slug} ({skill})")
        skill_entries.append(struct.pack("<H", skill) + decode_icon(vpk.read(icon), SKILL_ICON))
    atlas = b"TSIA" + struct.pack("<3H", len(skill_entries), *SKILL_ICON) + b"".join(skill_entries)
    (ADAPTERS / "assets/midway_skill_atlas.bin").write_bytes(atlas)

    day = lambda at: datetime.datetime.fromtimestamp(at, datetime.UTC).strftime("%Y-%m-%d %H:%M")
    quote = lambda text: json.dumps(text, ensure_ascii=False)
    sample = sum(len(p) for p in winners.values()) // 4
    out = [
        "// Generated by `xtask/midway/build_midway.py`; do not edit by hand.",
        f"// Source: OpenDota, {total} Midway of Madness runs from {day(data['since'])} to",
        f"// {day(data['until'])} UTC; items and skills from {sample} random won runs.",
        "",
        "/// `(runs, runs won)` of the whole event.",
        f"pub(crate) const TOTAL: (u32, u32) = ({total}, {int(data['total']['w'])});",
        "",
        "/// `(hero id, runs, runs won)`.",
        "#[rustfmt::skip]",
        "pub(crate) const HEROES: &[(u16, u32, u32)] = &[",
        *(f"    ({r['h']}, {int(r['n'])}, {int(r['w'])})," for r in data["heroes"]),
        "];",
        "",
        "/// `(lower hero id, higher hero id, extra win rate of the pair in basis points)`.",
        "#[rustfmt::skip]",
        "pub(crate) const PAIRS: &[(u16, u16, i16)] = &[",
        *(f"    ({a}, {b}, {bp})," for a, b, bp in pairs),
        "];",
        "",
        "/// `(hero id, sampled winners, [(item id, % of winners)], [(skill id, name)], % of winners with that order)`.",
        "#[rustfmt::skip]",
        "pub(crate) const BUILDS: &[super::RawBuild] = &[",
        *(
            f"    ({h}, {n}, &[{', '.join(f'({i}, {pct})' for i, pct in items)}], "
            f"&[{', '.join(f'({i}, {quote(n)})' for i, n in skills)}], {share}),"
            for h, n, items, skills, share in builds
        ),
        "];",
        "",
        "/// `(hero id, [(item id, % of winners that owned it or something built from it)])`, by item id.",
        "#[rustfmt::skip]",
        "pub(crate) const SHOP: &[(u16, &[(u16, u8)])] = &[",
        *(f"    ({h}, &[{', '.join(f'({i}, {pct})' for i, pct in items)}])," for h, items in shop),
        "];",
        "",
        "/// `(hero id, [(antique id, % of winners that ended with it)])`: antiques the hero can build, most",
        "/// common first.",
        "#[rustfmt::skip]",
        "pub(crate) const SECRETS: &[(u16, &[(u16, u8)])] = &[",
        *(f"    ({h}, &[{', '.join(f'({i}, {pct})' for i, pct in items)}])," for h, items in secrets),
        "];",
        "",
        "/// `(item id, slug, name)` of the event items that are not in the shop catalog.",
        "#[rustfmt::skip]",
        "pub(crate) const EVENT_ITEMS: &[(u16, &str, &str)] = &[",
        *(
            f"    ({i}, {quote(slugs[i].removeprefix('item_'))}, {quote(title(slugs[i]))}),"
            for i in sorted(used - catalog)
        ),
        "];",
        "",
        "/// `(item id, whole cost, [part ids])` of the items the event adds or changes, by item id.",
        "#[rustfmt::skip]",
        "pub(crate) const RECIPES: &[(u16, u32, &[u16])] = &[",
        *(f"    ({i}, {cost}, &{found})," for i, (cost, found) in sorted(recipes.items())),
        "];",
        "",
        "/// Antiques, by item id: the shop offers them a tenth as often as other items.",
        "#[rustfmt::skip]",
        f"pub(crate) const ANTIQUES: &[u16] = &{antiques};",
        "",
        "/// `(ability id, name the game reports)` of the recommended skills, by ability id.",
        "#[rustfmt::skip]",
        "pub(crate) const SKILLS: &[(u16, &str)] = &[",
        *(f"    ({i}, {quote(slugs[i])})," for i in sorted({i for b in builds for i, _ in b[3]})),
        "];",
        "",
    ]
    (ADAPTERS / "src/midway/data.rs").write_text("\n".join(out))
    print(f"{len(heroes)} heroes, {len(pairs)} pairs, {sample} sampled runs, {len(entries)} icons")
    for h, n, items, skills, share in builds:
        if n < 30 or len(skills) < 2 or len(items) < 5:
            print(f"warning: hero {h}: {n} winners, {len(items)} items, skills {skills}")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(required=True)
    cmd = commands.add_parser("fetch")
    cmd.add_argument("--cache", required=True)
    cmd.add_argument("--since", type=int, required=True)
    cmd.add_argument("--until", type=int, required=True)
    cmd.add_argument("--sample", type=int, default=600)
    cmd.set_defaults(run=fetch)
    cmd = commands.add_parser("generate")
    cmd.add_argument("--cache", required=True)
    cmd.add_argument("--game", required=True)
    cmd.set_defaults(run=generate)
    args = parser.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
