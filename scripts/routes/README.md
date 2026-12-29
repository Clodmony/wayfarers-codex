# Checks of the route network

`cargo test` and `scripts/stock-tests.sh` look at single places. These four look at every place and every gate.
Run them before a change of `exact_*.bin` or of the gates goes in:

    scripts/routes/run.sh <last accepted commit>

| Script | Question | Known differences |
|---|---|---|
| `shut.sh` | Each gate shut: does the mod still find every way the ground allows, and does it name the open one? | `shut/known.tsv` |
| `states.sh` | Doors as they really stand, alone, in pairs and in threes: is a place lost? | `states/known.json.gz`, `states/first-known.tsv` |
| `reach.sh` | Every place from the start and from the graces: lost, or a much longer way? Is a grace locked in? | `states/graces.json.gz` |
| `table.sh` | Do the tables hold what they must, and does the judge pass what is new in them? | `table/ends-moved.tsv`, `table/ends-none.tsv`, `table/judge-old.tsv` |

`states.sh` also counts as a first-time player: a lift that has to be switched on from its other stop stands still
until that stop is come to on foot. All other counts take these lifts as switched on. A second run starts with every
gate shut: a one-way door is opened from its front, a ladder let down from its top, a lever pulled where it stands,
and what an event opens only once the player has been where `states/first-deeds.tsv` says. With `WHY=1` the program
`state-count first` names the gates that hold places back, and `SEEN=<file>` writes which points were come to.

A door that is shut only while something runs (`during`: Redmane Castle's festival) counts as shut with that flag on
and its opening flags off.

Anything that is not in a list of known differences fails by name. A new line in a list needs a reason.

Known losses without the Spectral Steed Whistle: p13746 (Twinblade), p16279 (Unendurable Frenzy) and p17623 (Ancient Dragon Smithing Stone). The
only way there is on Torrent, and these jumps ask for the whistle since they are links of kind `Ride`. Who holds it
reaches all three. The same holds for the 52 places that only a spiritspring leads to (Jagged Peak, the Great
Turtle Shell and others): a spring lifts the steed, so it asks for the whistle too.
One of them, p22186 (Dragon's Calorbloom), is on the list of `states.sh` for the save without the whistle.

The shortcuts on Torrent (`torrent-s*` in `rides.tsv`) are there for whoever holds the whistle. Without it no way changes.
`THREADS` and `JOBS` (3 each) say how much one check may use; `run.sh` starts all four at once.

## What is not here

The data made from the game's own shapes is not in the repository. The scripts look for it in `ROUTE_DATA`
(`$CODEX_SCRATCH/route-data`) and say `SKIPPED` when it is missing:

- `points.json`: every place with its map, kind and position
- `paths/`: the maps' stock paths, as for the stock tests
- `net/overworld`, `net/underground`, `net/dlc`: the full net of walkable ground, for `shut.sh`;
  `net/burnt` (optional): the capital after the fire
- `judge/`: the program that walks a step on the game's shapes, for `table.sh`
- `full-save.flags` (optional): flags and items of a save with everything done, one more state for `states.sh`

Copies, builds and results go to `ROUTE_WORK` (`$CODEX_SCRATCH/route-checks`).
