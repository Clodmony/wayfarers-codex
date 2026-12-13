# In-game guide and navigation — research and conclusion

2026-12-10. One research worker (D) looked at showing the way to the next
waypoint inside the game and at paths over the game's navmeshes. The full
report, tools and proof images stay in the scratch folder (`research/D`),
not in the repository. Nothing here was tried in a game run yet.

## Showing the direction in the game

Best first:

1. **The game's debug renderer (`CSEzDraw`)**: in the pinned
   fromsoftware-rs and shown working in the retail game by its example.
   Draws lines, an arrow, a pillar at the waypoint and a trail in the
   world, seen only by the local player, with no graphics hook. Looks like
   debug art. About half a stage.
2. **A mist trail of the game's own effects** (the owner's target look):
   spawning an asset at a position is mapped (`spawn_geometry`), but
   despawning and spawning an effect at a point are not; effects spawned
   as bullets are network-synced, so co-op partners might see them. The
   effect ids still have to be found. Spike first.
3. **A compass strip over the game** (hudhook + ImGui, MIT / MIT OR
   Apache-2.0): a scratch DX12 overlay builds with our MinGW toolchain and
   imports only system DLLs with a static libstdc++; the camera direction
   is in `CSCamera`. About one stage; the `Present` hook is the crash risk.
4. **The game's own beacons and map pins** (`CSMenuMarkersSaveData`,
   `CSMapMarkerSfxIns`, `WorldMapMarkerData` in the exe): not mapped in
   fromsoftware-rs, would need reverse engineering, write into the save's
   fixed block and take one of the player's 5 beacons. Spike only.

## Paths

- The game's navmeshes are Havok 2018 tagfiles, one per block: 997 files
  (630 MB compressed, 2.0 GB unpacked) for the overworld, the DLC, legacy
  dungeons, the underground and caves. They use the MSB block-local frame,
  so `coords.rs` applies unchanged. Worker D wrote its own reader from
  the files' type tables.
- Proof: the Church of Elleh block and its 4 neighbours line up with the
  stage 7 map tiles; blocks stitch across borders by matching edges (248
  links). A* from the grace: 309 m north (277 m straight), 426 m down into
  the Mistwood (372 m straight; needs the navmesh's user edges).
- Not covered yet: lifts, Spiritsprings, Torrent jumps, fast travel.

## Licences

Smithbox, SoulsFormats(NEXT) and HavokLib are GPL-3.0 and soulstruct has
no licence: facts only, no code. ER-Save-Editor (Apache-2.0) was read for
the save layout only.

## Plan

- **Stage 9, in-game guide:** EzDraw arrow, pillar and straight trail to
  the next waypoint; "fast travel to this grace, then this way" (nearest
  discovered grace); game-run spikes for the mist effect and the beacons.
- **Stage 10, walking paths:** navmesh reader and a coarse path graph
  built on first start; the path on the web map and handed to the
  in-game trail.
- **Later:** underground, caves, lifts, Spiritsprings and fast travel in
  the path; the mist trail once despawning and effect ids are solved; an
  optional compass strip.
- Whether co-op partners see effects or beacons needs two players.
