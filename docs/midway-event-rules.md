# Midway of Madness: rules the app relies on

Read from the game files installed on 2026-12-28 (`pak01_dir.vpk`): `scripts/dark_carnival_game_mode*.vdata_c` for the numbers and `resource/localization/dark_carnival_game_mode_english.txt` for the texts. Valve can change any of them; the field names are given to check them again.

## The run

- Four players, fourteen stages in three acts, and a second form of the last boss:

| Stages | What | Gold per player in its pool |
|---|---|---|
| 1 to 3 | Combat | 800, 1100, 1500 |
| 4 | Boss | 2000 |
| 5 | Sideshow (race, tight rope or globe) | what each one earns |
| 6 to 8 | Combat | 2000, 2250, 2500 |
| 9 | Boss | 3000 |
| 10 | Sideshow (brawl, cannon or boxes) | what each one earns |
| 11 to 13 | Combat | 3000, 3500, 4000 |
| 14, 15 | Cogliacci and his second form | none |

- Half of the gold of a stage comes at its end, a quarter from kills and a quarter from stars (`m_CombatGoldSplit`). No deaths adds 10%.
- Everybody starts with 2 respawns. A life costs 500 gold, plus 100 per difficulty, 800 at most. Deaths in sideshows do not count.
- From Insanity on, a run has a 25% chance of a hidden stage with another boss (`m_nHiddenRoundMinAscension`, `m_flHiddenRoundChance`).

## Difficulty

Beating Cogliacci opens the next one. Each keeps the rules of the ones before.

| Difficulty | Adds |
|---|---|
| Clown | Nothing |
| Joker | Cooldowns do not refresh between stages; shrines do not heal to full |
| Jester | Eldritch augments and souvenirs, which also have a drawback |
| Harlequin | Stronger Cogliacci; bosses get Eldritch modifiers at half health |
| Puppet King | Twice as many Eldritch enemies, with harder modifiers |
| Insanity | Every victory makes the next run harder, without an end |

## The shop

- It offers **three items** (four with an upgrade), one augment and one limited offer (20% off). One of the items is 20% off.
- Items come from a **list per hero** of regular items and antiques, and from their parts (`dark_carnival_game_mode_item_pool`). Antiques weigh a tenth of the others.
- It prefers what the player can afford, and items it showed without being bought come back less often.
- A pinned item is kept for the next shop. A reroll costs 50 gold in the first stages, 125 after the first boss and 200 after the second, and more each time.
- An item can be crafted once its parts are owned. A part with an augment costs more than the base price.

## What this means for the app

- 247 of the 248 recommended items are on the list of their hero or are parts of something on it. The exception is Ristul's Devotion on Dazzle.
- *Next purchase* leaves antiques for last unless they are started or are the favorite of the open shop.
- Prices are base prices: discounts, augments and Eldritch price increases are not known to the app.

## Not known

- The price of an item with an augment, and what selling returns.
- What the game reports about souvenirs, augments and the shop: GSI has shown none of it so far.
