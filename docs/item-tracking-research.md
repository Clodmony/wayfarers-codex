# Item tracking — research and conclusion

2026-12-10. Three research workers looked at item tracking for Wayfarer’s
Codex: the "Map for Goblins" mods (A), the game's own files (B) and the
online interactive maps (C). Their full reports, extractor and proof stay
in the scratch folder (`research/`), not in the repository.

## Conclusion

Build item tracking from the player's own game files, with the picked-up
state read live from the game. Take only ideas from other maps and mods.

## What the game's files give (B, verified with the player's files)

- **Locations:** the MSB files in the main and DLC archives hold about
  3,450 live map treasures (corpses, chests, items on the ground), each
  with a world position and an `ItemLotParam_map` row. With one-time
  enemy drops and event rewards (bosses, NPC gifts, map fragments) found
  in the event scripts, 3,904 of the 4,545 distinct pickup flags can be
  placed (86 %); the rest are quest, NPC and shop items with no fixed
  spot. Positions convert to map pixels with `coords.rs`.
- **Names:** from the msg FMGs, in the player's language (15 languages).
- **Picked up:** each lot's `getItemFlagId`, read live with
  `CSEventFlagMan.virtual_memory_flag.get_flag()`, which the pinned
  fromsoftware-rs exposes; about 4,000 lookups take well under 1 ms.
  Params are read live from `SoloParamRepository`, so no regulation key
  is needed.
- **Size:** overworld with legacy dungeons ≈ 2,050, Realm of Shadow
  ≈ 940, underground ≈ 385, caves and catacombs ≈ 525 (no map there:
  one marker per dungeon).
- **Pitfalls:** flags shared by alternate placements (614, e.g. Leyndell
  and the Ashen Capital) → one marker per flag; 109 treasures point to
  missing lot rows → skip; items that appear later are still shown;
  NG+ resets flags (inferred); me3 loose-file mods that move MSB
  treasures are not seen (README note); event-reward positions need a
  table of about 20 common events (phase B).
- **Gathered and mined pickups:**
  plants, gloveworts, ore veins and loose stones are assets with their
  own item lot (`AssetEnvironmentGeometryParam`), with no event flag.
  Their picked-up state is the game's geometry state: an 8-byte record per gone asset (type byte,
  the layout part's `InstanceID` in bits 15-31, the model id
  10,000,000 + group × 1000 + number in the high half), per tile
  (`area << 24 | x << 16 | z << 8 | index`). The save keeps it in `GEOF`
  sections; in memory the loaded tiles' assets are `CSWorldGeomMan`
  instances (+0x28 model, +0x48 part, gone when +0x263 bit 1 is clear or
  +0x26B bit 4 set) and the unloaded tiles' records sit in
  `GeomFlagSaveDataManager` (pairs of tile and block from +0x08; a block's
  count at +0x08, records from +0x10). The DLL reads both every few polls
  and counts the limited ones; those that grow back stay uncounted.

## Map for Goblins (A)

Two mods share the name: the original is about 6,900 hand-written
`WorldMapPointParam` rows in a replaced 1.16 `regulation.bin` (no source,
no licence found); a DLL rewrite generates about 7,400 markers from MSB
treasures, `ItemLotParam_map` and EMEVD, under MIT with the right to sell
removed, which does not fit our MIT OR Apache-2.0 code. Both hide a
marker when its flag is set. Lessons: flag-based items first, world-state
alternates, NG+, a spoiler-free mode, live flags beat save-file reading.

## Online maps (C)

None of the web maps (Fextralife, Map Genie, GamerGuides, wiki.gg and
others) has live position, routes or automatic pickup detection. Players
complain most about found-tracking that breaks or sits behind a paywall,
ads, accounts and no offline use. Fextralife, GamerGuides and RankedBoost
forbid extracting their data; plain links are fine, wiki.gg (CC BY-SA
4.0) is the default link target. First-version priorities: category
filters, found / hide-found, search, completion counts, a popup with a
wiki link.

## Plan

- **Stage 8 (phase A):** treasures and one-time enemy drops, live flags,
  all maps, dungeon markers, filters, hide or fade picked-up items,
  counts, search, wiki.gg links, spoiler-free option (off by default).
- **Stage 9 (phase B):** boss, NPC and map-fragment rewards with the
  common-event table.
- **Later, optional (phase C):** merchants and shops, reading the save
  with the game closed, "not available yet" from event conditions.
