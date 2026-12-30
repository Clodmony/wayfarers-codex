# Logbook: the server's interface (stage 33)

The contract between the recording (stage 33a: the DLL and codex-core) and
the page (stage 33b). Both build against this; a change to it is made in
this file first and told to the other side.

Everything is per character (the character key of stage 17b's explored
map: save slot and a hash of the character's name), kept on the PC in the
data folder under `logbook/<key>/`. Only what the player has done is
recorded; nothing spoils.

## `GET /api/logbook`

The overview, small (a few KB), updated live (also pushed on the event
stream as `logbook` when it changes, at most once a second).

```json
{
  "format": 1,
  "character": {
    "key": "s2-3f9a1c",
    "name": "Wayfarer",
    "level": 42,
    "attributes": { "vigor": 30, "mind": 12, "endurance": 15, "strength": 18,
                    "dexterity": 25, "intelligence": 9, "faith": 9, "arcane": 7 },
    "runes_held": 12345,
    "ng_cycle": 0,
    "equipment": { "right": [3000000], "left": [], "armour": [], "talismans": [],
                   "armour_slots": [null, null, null, null],
                   "held_right": 3000000, "held_left": 110000 },
    "equipment_names": { "3000000": "Greatsword" },
    "equipment_icons": { "3000000": 10200 }
  },
  "since_unix_ms": 1797030000000,
  "totals": {
    "play_seconds": 123456,
    "walked_m": 84211.5,
    "ridden_m": 40210.0,
    "deaths": 57,
    "kills": 1432,
    "kills_near": 21,
    "critters": 87,
    "bosses_defeated": 18,
    "graces_lit": 64,
    "items_picked": 812,
    "quests_done": 3,
    "explored_pct": { "overworld": 23.4, "underground": 4.1, "dlc": 0.0 }
  },
  "regions": [
    { "region": "Limgrave", "play_seconds": 30000, "deaths": 12, "kills": 310,
      "critters": 41, "items_picked": 210, "bosses_defeated": 4, "graces_lit": 18 }
  ],
  "bosses": [
    { "boss": "b10001", "name": "Margit, the Fell Omen", "tries": 6,
      "defeated_unix_ms": 1797031000000, "deaths_to_it": 5 }
  ],
  "kills": [
    { "name": "Wandering Noble", "npc_name_id": null, "model": "c4300",
      "npc_param_ids": [43000010, 43000020], "count": 143, "near": 2,
      "regions": { "Limgrave": 120, "Stormhill": 23 }, "critter": false },
    { "name": "Springhare", "npc_name_id": null, "model": "c6100",
      "npc_param_ids": [61000010], "count": 41, "near": 0,
      "regions": { "Limgrave": 41 }, "critter": true },
    { "name": "Unknown enemy", "npc_name_id": null, "model": "c4620",
      "npc_param_ids": [46200010], "count": 2, "near": 0,
      "regions": { "Liurnia of the Lakes": 2 }, "critter": false },
    { "name": "Merchant Kalé", "npc_name_id": 180000, "model": "c3200",
      "npc_param_ids": [32000000], "count": 1, "near": 0,
      "regions": { "Limgrave": 1 }, "critter": false }
  ],
  "series": {
    "level": [[1797030000000, 9], [1797031000000, 30]],
    "deaths_per_hour": [[1797030000000, 2]]
  },
  "settings": { "record": true, "trail": true, "journey": true, "kills": true,
                "critters": true }
}
```

- `play_seconds` is the game's own play time when it can be read, else
  the time the mod saw the character in the world.
- `walked_m` / `ridden_m` count movement on foot / on Torrent between
  readings, without warps, load screens and falls.
- `regions` use the place names the game gives (PlaceName); a reading
  belongs to the region it is in.
- `bosses[].tries`: deaths in that boss's arena (or with its health bar
  shown) plus the win; `deaths_to_it` the deaths among them.
- `equipment` holds the equipped items' param ids (weapons with their
  upgrade and affinity), `equipment_names` their names as the game shows
  them (optional, added by stage 33b: the item list has no names for
  starting gear; without it the page looks the ids up in the item list
  and shows `#id` for the rest).
- `character` is `null` before a character was loaded.
- Unknown values are `null`, never invented.

- `kills` (stage 35): normal enemies the player killed, counted, never
  single events (a playthrough stays small); `totals.kills` all of them,
  `regions[].kills` by region, `kills[]` by kind of enemy, the most killed
  first. Bosses are not counted here (they are in `bosses`). Harmless
  animals (stage 37: `critters`) are counted apart: `totals.critters`,
  `regions[].critters` and the `kills[]` entries with `critter: true`;
  `totals.kills`, `totals.kills_near` and `regions[].kills` leave them
  out. See "Normal enemy kills" below.

## `GET /api/logbook/events?kinds=death,pickup&from=<unix_ms>&limit=200`

The timeline, newest first, paged by `from` (exclusive).

```json
{ "events": [
  { "t": 1797031000000, "kind": "boss", "what": "Margit, the Fell Omen",
    "id": "b10001", "map": "overworld", "x": 3540.2, "y": 6801.7,
    "region": "Stormhill" }
], "more": true }
```

Kinds: `death` (with `by` when the game tells what killed), `pickup`
(`id` the item list entry's flag, `what` the item name), `boss`, `grace`
(lit), `waypoint` (reached; `route`), `route` (made; `route`), `map`
(entered another map), `dungeon` (entered a small or legacy dungeon),
`travel` (fast travel; from and to), `level` (level up; `level`),
`quest` (a quest step done; `quest`, `step`). `map`/`x`/`y` are the page's
coordinates (null where there is no map point).

## `GET /api/logbook/trail?map=overworld&since=<unix_ms>`

The walked trail on one map, thinned (a point when the player moved more
than about 5 m or 10 s passed), in pieces split at warps and load screens:

```json
{ "map": "overworld", "pieces": [ [[1797030000000, 3600.1, 7000.2], [1797030005000, 3604.0, 7003.9]] ] }
```

## `POST /api/logbook/settings`

`{ "record": bool, "trail": bool, "journey": bool, "kills": bool,
"critters": bool, "walk": bool }`: recording on or off, the trail and the journey
markers shown on the map (the page's layers control), the kill count on or
off, harmless animals counted or not (stage 37; on by default, an older
`settings.json` without it reads as on), the walk record kept or not (on by
default, too). Each is optional: what is left
out stays. Saved per character.

## `POST /api/logbook/forget`

`{ "what": "trail" | "journey" | "all" }`: forget the trail, the events, or
everything of this character's logbook (the totals start again).

## The walk record

Beside the trail, so that a walk can be checked against the route network
(`logbook/walk.rs`): `walk-<map>.bin` (24 bytes a point: ms, x, y, height,
marks; also in small dungeons) and `ways.jsonl` (the ways shown, and the
gates' flags as they change). The trail's files are as before, so an older
version reads them. Forgotten with the trail. Events of kind `door` (`what`:
"a door", `id`: the gate's) and `lift` (`what`: "up" or "down") belong to it.

- `GET /api/logbook/walk?map=&x=&y=&r=`: `{ "point": [t, x, y, height, marks] }`,
  the recorded point nearest within `r` metres (at least 5), or `null`.
- `GET /api/logbook/ways`: `{ "ways": [{ "t", "way": { "waypoint", "to",
  "from", "found", "reason", "m", "ends_short", "blocked", "shorter",
  "parts": [[map, [[x, y, height], …]], …] } }] }`, the newest 500.
- `GET /api/logbook/record?hours=<n>` (the PC only): the file to share, all
  of it without `hours`. No name, no save, times from the walk's start;
  404 when nothing was recorded. `POST` saves it in `reports/` and answers
  `{ "file", "version" }`.

## Storage and size

`logbook/<key>/events.jsonl` (one event a line, about 100 bytes),
`trail-<map>.bin` (thinned points), `totals.json` (counted as it goes, so
the overview needs no scan). A full playthrough stays a few MB.

## As built by the recording (stage 33a)

What the server does where the sections above leave room. The shapes
above are unchanged; these are additions and exact meanings.

- **No character yet:** `GET /api/logbook` answers `character: null`,
  `since_unix_ms: null`, `totals: null`, empty `regions`, `bosses` and
  `series`, and the default settings. The events and the trail are empty;
  `POST settings` and `forget` answer 409.
- **`character.equipment_names`** (optional, stage 33b's addition): each
  equipped id (as a string) to the name the game shows, from the names
  the item list is built with; absent until those names were read. A
  weapon's name carries its upgrade level as the game's menu shows it
  ("Heavy Longsword +10", stage 36).
- **`equipment.armour_slots`**, **`held_right`**, **`held_left`**
  (stage 52, for the character card): the armour by its place (head,
  chest, arms, legs; `null` where bare, since `armour` leaves those out),
  and the weapon held in each hand now, one of that hand's ids, or the
  bare hands' own id (110000) when unarmed. `null` when not read.
- **`character.equipment_icons`** (optional, stage 36): each equipped id
  (as a string) to its icon id (`iconId` of its param row), for
  `GET /api/icon?id=`; absent until the game's params and names were
  read, ids without an icon left out:
  `"equipment_icons": { "2000110": 10040, "1000": 4000 }`.
- **Counts from the save:** `bosses_defeated`, `graces_lit`,
  `items_picked`, `quests_done` and the regions' `items_picked`,
  `bosses_defeated`, `graces_lit` are counted from the save's flags (the
  places, the item list, the questlines' ends of kind `done`), so a
  character the mod meets late is counted in full. They are `null` until
  the flags were read, and `forget` does not reset them (they are the
  save's, not the logbook's). Everything else is counted as it goes:
  `play_seconds` (unless the game's own play time is read), `walked_m`,
  `ridden_m`, `deaths`, the regions' `play_seconds` and `deaths`, the
  boss tries, the series.
- **`bosses`:** first those tried or defeated while recorded, newest
  first; then those the save shows defeated from before, with `tries`,
  `deaths_to_it` and `defeated_unix_ms` `null`. A death counts as a try
  when the game showed that boss's health bar (then the death event has
  `by`), or, with no bar read, within 30 m of an undefeated boss.
- **`series.deaths_per_hour`:** `[hour start, deaths]` for every wall-clock
  hour the character was seen in the world (0 included).
- **`problem`** (optional) in the overview: a logbook file that could not
  be read or written.
- **Events, field by field:** every event has `t`, `kind`, `what`, `id`,
  `map`, `x`, `y`, `region` (null where unknown); `map`/`x`/`y` are where
  the page shows the player then (inside a cave: its mouth).
  - `death`: `id` the boss's place id when it was a try at one, `by` its
    name when its health bar was shown.
  - `pickup`: `id` the item list entry's flag (as text), `what` its items
    (`Kukri ×4, Rune Arc`). A boss's reward is not told as a pickup (the
    `boss` event tells it).
  - `boss`, `grace`: `id` the place id (`b60510`, `g100000`), `what` its
    name.
  - `waypoint`: `id` `<route id>/<waypoint id>`, `what` the waypoint's
    name, `route` the route's name; `t` is when it was reached.
  - `route`: `id` the route's id, `what` and `route` its name.
  - `map`: `id` `overworld`/`underground`/`dlc`, `what` the map's title.
  - `dungeon`: `id` the block (`m31_03` small, `m10_00` legacy), `what`
    its name.
  - `travel`: the event's own place is where the player landed, `what`
    and `id` the grace within 40 m of it (if any); `from` is
    `{map, x, y, region}` of where they were before. A load after a death
    (the respawn) and a reload at the same place are no travel.
  - `level`: `level` the new level, `what` `Level <n>`.
  - `quest`: `id` the questline's id, `quest` its name, `step` the step's
    number (from 1), `what` the step's text. Steps done before the logbook
    saw the character are never told.
  - The first flags of a character, and more than 40 flags set at once (a
    load), are the save's state: no events.
- **`/api/logbook/events`:** `kinds` comma-separated (`%2C` too), unknown
  kinds 400; `limit` 1 to 1000 (default 200); `from` exclusive.
- **`/api/logbook/trail`:** `map` required (400 otherwise), `since`
  optional. Points are `[t, x, y]` in the same map pixels as
  `/api/position`'s `map`; only live positions on a map (not inside caves).
- **`POST /api/logbook/settings`:** any of the three fields (the others
  stay); answers the settings. Unknown fields 400. `record: false` stops
  all recording for the character (the DLL stops reading its stats too);
  `trail` and `journey` only say what the page shows: the trail and the
  events are recorded either way.
- **`POST /api/logbook/forget`:** answers the overview. `all` keeps the
  settings.
- **The page's walked-trail line:** the line takes its past from `/api/logbook/trail` for the
  map shown and goes on with the live positions as before; the `trail`
  setting switches it.

## Normal enemy kills (stages 35 and 38)

What the server and the DLL do for `totals.kills`, `totals.kills_near`,
`regions[].kills`, `kills[]` and the `kills` setting.

- **Seen by the DLL:** four times a second it looks at every character the
  game has loaded (its own list of characters by distance: about 200 m
  around the player) and notes one that goes from alive to dead (hit
  points at nothing). A character counts once per death: it counts again
  only after it was seen alive again (a rest at a grace, a reload); one
  first seen dead (a corpse at a load) never counts.
- **Whose kill** (stage 38): the game itself names the killer. Its damage
  code writes the dead character's "last hit by" only at the killing blow
  and only with a character: the attacker, for a projectile (an arrow, a
  spell, a thrown pot) its owner, for poison, bleeding and the like the
  one who applied it; a kill made on a co-op partner's game arrives with
  the partner's handle. From that handle:
  - the player: **counted, at any distance** the game still has the enemy
    loaded and awake;
  - the player's own spirit summon (the game's summon manager says for
    every summon whether it was called here or by a partner) or the mount
    the player rides: **counted**;
  - another character (an enemy whose arrow or spell killed it, an NPC, a
    co-op partner, a partner's spirit summon): **never counted**, however
    near.
- **Where the game names nobody**, the radius rule of stage 35 decides,
  and the data says so (`near`): no killer at all (a fall, a trap or
  another projectile without a character behind it, a script): counted
  only within **15 m** (horizontally) of the player; a killer the game no
  longer knows (a summon that is gone, a mount whose rider cannot be
  told): counted within **50 m**. The rules are in `codex_core::kills`
  (unit tests).
- **`totals.kills_near`** and **`kills[].near`** (stage 38, additive):
  how many of `totals.kills` and of the entry's `count` were counted by
  the radius rule. The rest were attributed by the game to the player or
  their summon. A page can show the count alone, or mark the part that is
  an estimate.
- **Enemies only:** by the character's team (the NPC param's team type)
  and type: friendly NPCs, spirit summons, Torrent, the player, phantoms,
  co-op partners, invading players and summoned NPC helpers are left out.
  Critters count, apart from the enemies and only while the `critters`
  setting is on (stage 37, below). An NPC made hostile counts under its own name. Bosses (the
  places list's bosses, by their `NpcParam` rows) are not counted.
- **What cannot be told:** a fall the player caused (a push off a ledge)
  from one they did not: both have no killer, so the 15 m radius decides.
  An enemy far enough that the game no longer updates it cannot be hit at
  all (in the test: hit and killed at 118 m, not at 187 m). The co-op
  cases (a partner's kill, a partner's summon's kill) follow from the
  game's code and the summon manager's flag but were not seen with a real
  second player; the DLL log names the killer of the first kills that are
  not plainly the player's and of the deaths it does not count
  (`kills: ...`), for a game where someone plays.
- **`kills[]`:** one entry per kind: `name` the game's name (`NpcName` of
  the `NpcParam` row) where it has one, else a name from the mod's own
  name table (stage 37, below), else `Unknown enemy`, one entry per
  model: `model` (`c4300`) is set when all rows of the entry share one.
  `critter`: a harmless animal by the name table (never one the game
  names).
  Rows with the same game name are one entry (`npc_name_id`, else `null`),
  `npc_param_ids` the rows counted, `count`, `near` (those of `count`
  counted by the radius rule) and `regions` (region name to kills; a kill
  with no region is only in `count`). At most 500 entries.
- **Region:** the logbook's region of the player when the kill was seen.
- **Stored** in `totals.json` per `NpcParam` row (model, name id, name,
  count, the count by the radius rule, by region), so a better name later regroups the counts without
  losing them. `forget all` resets them; `trail` and `journey` do not.
- **Recorded** while `record` and `kills` are on (the DLL watches only
  then); kills while off are never counted later.

### The name table and critters (stage 37)

- **Names:** the game names very few normal enemies (merchants, named
  NPCs, invaders), so the mod has its own English table
  (`codex_core::kills::ENEMY_NAMES`, in `kills/names.rs`): the
  character's model, and where one model holds different enemies a range
  of its `NpcParam` rows (a row's fifth digit is its variant: scarabs by
  what they carry, sheep and rams, the Nox Monk and Swordstress, the
  Alabaster and Onyx Lord). Names as players know them (the community
  wiki's spelling). Each entry was checked against the game's data
  (where the map layouts place the model's rows, their hit points and
  runes, the boss rows' own names); entries the data does not settle are
  marked `not sure` in the table. The rest stay `Unknown enemy`: the
  game's invisible event characters and some special characters.
- **Coverage** of the enemy rows the map layouts place (game 2.7.2.0;
  21649 placed enemies, boss rows left out): 0.5 % named by the game,
  96.7 % by the table (35.1 % of all are critters), 2.8 % left unknown,
  of which 2.2 points are the invisible event characters (`c0100`–`c0130`,
  `c1000`). `cargo test -p codex-core --test enemy_names -- --nocapture`
  prints the report.
- **Critters:** animals that flee and never attack (birds, deer, sheep,
  springhares, turtles, baby crabs, scarabs). Rams, boars, bears, rats,
  wolves and dragonflies attack (some only when hit) and are enemies.
- **Counted apart:** `totals.critters`, `regions[].critters`,
  `kills[].critter`; `totals.kills` and `regions[].kills` are the
  enemies only. Worked out from the stored rows when the overview is
  asked, so a better table later regroups past kills without losing them.
- **`critters` setting:** on by default (counted, shown apart). Off: a
  critter killed meanwhile is never counted, the enemies still are; past
  critter counts stay and show again when it is on. The DLL watches the
  same either way (the setting is the recorder's).

## Any item's details and icon (stage 36)

The equipment (and any other item the page shows: quest rewards,
merchants' wares) can be something the item list does not name:
starting gear, things bought or crafted, an upgraded or infused weapon.
Its details and icon come from the game at request time.

### `GET /api/details/item?t=<type>&id=<id>`

`t`: `weapon` (arrows and bolts too), `protector` or `armour`,
`accessory` or `talisman`, `goods`, `gem` or `ash`, or the item list's
number for the type (`2`, `3`, `4`, `1`, `5`; `6` a weapon with a set Ash
of War). `id`: the param id as the equipment gives it (a weapon's with its
level and affinity: `2000110`).

The answer is one entry of `details.json` (the facts, flattened: `k`,
`type`, `level`, `atk`, `scl`, ... as there; absent when the params say
nothing) with the item's name, texts and icon, the skill the facts name,
and for a weapon which upgrade it is:

```json
{ "t": 2, "id": 2000110, "name": "Heavy Longsword +10",
  "info": "…", "caption": "…", "icon": 10040,
  "k": "weapon", "type": "Straight Sword", "level": 10, "wgt": 3.5,
  "atk": [158, 0, 0, 0, 0], "crit": 100, "scl": ["B", "", "", "", ""],
  "req": [10, 10, 0, 0, 0], "skill": 115, "aff": "Heavy",
  "skills": { "115": { "name": "Square Off", "text": "…", "fp": [0, 6, 8] } },
  "upgrade": { "row": 2000100, "base": 2000000, "level": 10, "max": 25,
               "affinity_id": 1, "affinity": "Heavy", "reinforce": 110 } }
```

- A weapon's numbers are those of that exact id: its row (the affinity's)
  times the rates of `ReinforceParamWeapon` row `reinforceTypeId + level`,
  as the game's menu shows them without a character's attributes (attack
  rounded down, scaling as letters). `upgrade.affinity` is `null` (left
  out) for a weapon that takes no affinity (a somber weapon), `Standard`
  for the plain row of one that does.
- The texts and names are the game's, in its language, from the names the
  item list was built with (the game's memory, mods included).
- Answers: 200; 404 when the game has no such item; 400 for an unknown
  type or an id that is no number; 503 until the game's params and names
  are read (before the item list is built, or with an unsupported game
  version).

### `GET /api/icon?id=<icon id>`

One item icon as a PNG, 128 px a side, cut from the game's menu atlas as
the icon sheets are (a mod's menu files win, as for the sheets), once:
kept in the data folder's `icons/one/` and cut anew after a game update
or another mod's menu files. 404 when the atlas has no such icon, 400 for
an id that is no icon id (1 to 65535), 503 until the item list is built
or while the atlas cannot be read. Cached by the browser for an hour.

The page uses the icon sheets for the item list's items and this for any
other; its details popup asks `/api/details/item` for any item the
details file does not know.
