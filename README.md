![Wayfarer’s Codex](docs/images/banner.png)

# Wayfarer’s Codex

[![Downloads on GitHub](https://img.shields.io/github/downloads/Clodmony/wayfarers-codex/total?label=downloads&color=ff8a50)](https://github.com/Clodmony/wayfarers-codex/releases)

A live map for Elden Ring in your browser. Open it on a second monitor, a
phone or a tablet while you play: your position on the world map, the
items still to find and those you picked up, routes you plan by clicking
waypoints, personal markers, the next waypoint with its distance, ticked
off as you reach it, and the map darker where your character has not been
yet.

## How it works

1. **Install** me3 and unpack the mod: [step by step](#install) for Windows,
   Linux and Steam Deck.
2. **Play:** start Elden Ring by opening the mod’s file `wayfarers-codex.me3`.
3. **Open** <http://localhost:47811> on any screen of that PC; for a phone or
   tablet, switch on [LAN access](MANUAL.md#phones-and-tablets-lan-access).
   It also opens in the Steam overlay’s browser (Shift+Tab or the Steam
   button) and works [with a controller](MANUAL.md#with-a-controller) there.

## Screenshots

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/images/route.webp" alt="The world map with a route of six stops, the walking paths between them, items around it and the route planner beside it">
<br><sub>A route in its best order, with the walking path to the next waypoint.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/images/add-all.webp" alt="The underground map at Siofra River: Add all offers the area's 73 items, 3 Sites of Grace and boss for a new route">
<br><sub>“Add all”: everything in the area you are in, as one route.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/images/item-details.webp" alt="A weapon's details over the map: attack power, attribute scaling and requirements, weight, upgrade and skill">
<br><sub>An item's details: a weapon's attack, scaling, requirements and skill.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/images/dungeon.webp" alt="The floor plan of Stormfoot Catacombs, floor 2 of 2, with the player and a route through all its items">
<br><sub>Inside a catacomb: its floor plan, floor by floor, and the way to everything in it.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/images/logbook.webp" alt="The logbook with the character card (equipment, level, attributes) and the totals: play time, deaths, bosses, graces">
<br><sub>The logbook: your character and your playthrough in numbers.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/images/logbook-split.webp" alt="Split view: the map on the left, the logbook with the character card on the right">
<br><sub>The logbook beside the map.</sub>
</td>
</tr>
<tr>
<td colspan="2" align="center" valign="top">
<img width="70%" src="docs/images/phone.webp" alt="Two phone screens: the map with the route and next waypoint, and the Items panel as a sheet over the map">
<br><sub>On a phone: the map, and the Items tab.</sub>
</td>
</tr>
</table>

The [manual](MANUAL.md) shows what else the page does. The character and
history in the pictures are made-up test data; map art, icons and game text
belong to the game’s owners.

Routes and walking paths are a helper, not a guarantee: they are worked out
from the game’s data and can be wrong in places, so look where you go.

## Features

- **Offline only, with Easy Anti-Cheat off.** Wayfarer’s Codex is loaded by
  the mod loader [me3](https://me3.help/), which starts the game without
  Easy Anti-Cheat and blocks online matchmaking. Never use it online.
  Works alongside Seamless Co-op.
- **Co-op partners (Seamless Co-op, experimental):** if both of you have
  this mod and switch it on, you see each other on the map with route and
  trail, and can follow and edit one route together.
- **No game files are shipped.** On the first start the mod builds the maps
  from your own game files, in a few seconds each.
- **Your data stays on your PC.** The page is served by the mod itself at
  `http://localhost:47811`; no account. Your browser asks GitHub when
  the game starts whether there is a newer version; you can switch that
  off. Only if you switch on sharing in co-op, partners with this mod get
  your name, level, health, position, trail and route through Steam.
- Linux (Steam with Proton) and Windows (Steam).
- **Not affiliated with or endorsed by FromSoftware or Bandai Namco.** No
  game files are included: everything the mod shows is read from your own
  copy of the game.
- Three maps: the overworld (the Lands Between, with the legacy dungeons),
  the underground (Siofra, Ainsel, Nokron, Deeproot, the Lake of Rot,
  Mohgwyn) and, if you own Shadow of the Erdtree, the Realm of Shadow with
  its legacy dungeons. The page follows you from one map to the other.
  Caves, catacombs, tunnels, hero's graves, gaols and forges have no map
  in the game: the mod draws its own floor plan of each from your game
  files, floor by floor, and shows it while you are inside (see **Maps of
  the small dungeons** in the [manual](MANUAL.md)).
- **Items:** about 4,000 items in chests, on corpses and on the ground,
  the one-time enemy drops, boss rewards, NPC gifts, map fragments and
  quest rewards, each with the game's own icon, name and description in
  your game's language, cut from your own game files. Items you pick up
  are marked live. Fine categories, a search over all maps and one switch
  to hide what you have. Spoiler-free mode hides names and icons until
  you find them. Plants and materials to gather and ore to mine are
  listed too.
- **Merchants:** every merchant on the map with what it sells, from the
  game's own shop rows: the price, how many, what is sold out, and the
  bell bearings' stocks at the Twin Maiden Husks. The search tells who
  sells an item.
- **Details:** click an item, a boss or a place for its picture and what
  the game itself says about it: a weapon's attack, scaling, requirements
  and skill, an armour piece's negation and poise, a spell's cost, what a
  material is crafted into, a boss's health and what it is weak to, a
  dungeon's items, boss and Site of Grace. All read from your running
  game, in its own words. Items the map does not list (your starting
  gear, things bought or crafted, an upgraded or infused weapon) are
  asked of the game when you open them, with the numbers of that exact
  weapon: a Heavy Longsword +10 shows its own attack and scaling.
- **Places:** Sites of Grace, dungeons, bosses and landmarks on all three
  maps with the game's own map symbols, lit or discovered as in your save,
  searchable, one click to go there.
- **Quests:** the Quests tab follows every questline of the base game and
  Shadow of the Erdtree from your save: its NPC, the current step, where
  the NPCs stand on the map and what the quest rewards. Spoiler-free mode
  shows only the NPCs you have met.
- **Travel here:** a Site of Grace you have lit has a “Travel here”
  button: press it twice and the game travels your character there, by the
  rules of its own map. Not in co-op (Seamless Co-op included) or other
  multiplayer.
- **Quick routes:** press Route on the map and click where you want to go;
  or "Go here" on any item, grace, place or boss, or a right-click
  anywhere on the map.
- **Best order:** puts up to 500 stops in the order that walks the least, on
  foot or with fast travel to a Site of Grace you have lit. **Add all** at the
  top of the map puts everything still to do in the area you are in on a route.
- **Routes know your world:** locked doors, seals, lifts and boss fog as they
  are in your game. The way leads to the lever, key, boss or person that opens
  them, and takes jumps and drops on Torrent where the game lets you ride.
- **The explored map:** where each of your characters has been, kept on
  your PC; the rest of the map is drawn slightly darker.
- **The logbook:** your playthrough on one page: the character, play
  time, distances, deaths, bosses with their tries, per region, charts of
  level and deaths over time, a heat map of where you died, and the
  timeline of what happened, filterable, one click to its place on the
  map. On the map: your whole trail and small journey markers.
- **Walking paths and an in-game guide:** the path on foot to the next
  waypoint, calculated from the shape of the game's own world, on the page and
  in the game: the grace light, one smooth line of the game's own golden
  light along your route (experimental), or arrows and a trail on the ground.

## Install

You need **Elden Ring on Steam** and **me3**, a free program that starts the
game with mods. Follow the steps for your system from top to bottom.

**Play offline only.** me3 starts the game without Easy Anti-Cheat; never use
mods online.

### Windows

1. **Install me3.** Open [me3's download page](https://github.com/garyttierney/me3/releases/latest),
   download `me3_installer.exe` (under "Assets") and run it. You do this only
   once.
2. **Download the mod:** `wayfarers-codex-<version>.zip` from
   [our releases page](https://github.com/Clodmony/wayfarers-codex/releases/latest)
   (under "Assets"; not "Source code") or from Nexus Mods ("Manual download").
3. **Unpack it.** Right-click the zip > **Extract All…**, type `C:\Games` and
   click Extract. You now have the folder `C:\Games\wayfarers-codex`.
   Another folder is fine too, but not the game's folder, not `Program Files`
   and not one that OneDrive syncs (often Desktop and Documents).
4. **Start Steam**, if it is not running.
5. **Start the game:** in `C:\Games\wayfarers-codex`, double-click
   **`wayfarers-codex.me3`** (Windows may show it as `wayfarers-codex`, next
   to `wayfarers-codex-coop`, which is only for Seamless Co-op).
   If Windows asks which program should open it, me3 is not installed: go back
   to step 1.
6. **Open the map:** type **<http://localhost:47811>** into a browser on the
   same PC and load your character. That is it.

### Linux and Steam Deck

On a Steam Deck, switch to Desktop Mode first. Type the commands into a
terminal (Konsole on the Deck).

1. **Install me3** (only once) with the command from
   [its install guide](https://github.com/garyttierney/me3/blob/main/docs/user-guide/installation.md):

   ```sh
   curl --proto '=https' --tlsv1.2 -sSfL https://github.com/garyttierney/me3/releases/latest/download/installer.sh | sh
   ```

   Then type `me3 info`. If the command is not found, add `~/.local/bin` to
   your `PATH`, or write `~/.local/bin/me3` instead of `me3` below.
2. **Download the mod:** `wayfarers-codex-<version>.zip` from
   [our releases page](https://github.com/Clodmony/wayfarers-codex/releases/latest)
   (under "Assets"; not "Source code") or from Nexus Mods ("Manual download").
3. **Unpack it** in the folder you downloaded it to. This makes the folder
   `~/.local/share/wayfarers-codex`:

   ```sh
   unzip wayfarers-codex-*.zip -d ~/.local/share/
   ```

   If it finds no such file, the download has another name (Nexus Mods changes
   it): put that name in quotes instead, `unzip "<file name>.zip" -d ~/.local/share/`.

4. **Start Steam**, if it is not running.
5. **Start the game:**

   ```sh
   me3 launch --auto-detect -p ~/.local/share/wayfarers-codex/wayfarers-codex.me3
   ```

6. **Open the map:** type **<http://localhost:47811>** into a browser on the
   same PC and load your character. That is it.

### Did it work?

The page says **Tracking** at the top and shows your position once your
character is loaded. On the first start it needs a moment to build the maps
from your game files.

| What you see | What to do |
|---|---|
| The page does not open | The game was started without the mod. Close it and start it with step 5: Steam's own **Play** button does not load the mod. |
| The game does not start | Is Steam running? On Linux, see also [Proton](#the-game-does-not-start-proton). |
| "Your routes and markers cannot be saved" | The mod is in a protected folder: move it, for example to `C:\Games`. |
| The game closes a second or two after it starts (Windows) | See [The game crashes at start](#the-game-crashes-at-start-windows). |
| Windows or the virus scanner warns | See [SmartScreen and Defender](#windows-smartscreen-and-defender). |

More under [Troubleshooting](#troubleshooting).

**You already play with other me3 mods?** Then add ours to your own profile
(your `.me3` file, open it with a text editor) and start that one as usual:

```toml
[[natives]]
path = 'C:\Games\wayfarers-codex\wayfarers_codex.dll'
```

(on Linux the full path, such as
`<your home folder>/.local/share/wayfarers-codex/wayfarers_codex.dll`). More under
[Mods](MANUAL.md#mods) in the manual.

### Update

Close the game and replace **`wayfarers_codex.dll`** in your folder with the
one from the new zip. That is all. Your data folder `wayfarers_codex` (routes,
markers, logbook, explored maps, settings, paired devices) stays as it is, and
so do your profiles. After an update the first start can take a little longer,
while the mod builds its lists again.

You can also unpack the whole zip over the old folder. That replaces the two
shipped profiles too. If you added mods to them, the first start puts those
mods back, and the map page asks you to restart the game once so they load.
(Coming from 0.5.5 or older, replace only the DLL: those versions kept no copy
of the mods you added.)

**If you used the installer of an older version:** the DLL to replace is in
`%LOCALAPPDATA%\WayfarersCodex` (Windows) or `~/.local/share/wayfarers-codex`
(Linux). The old `install.exe` or `install.sh` there is no longer needed; do
not run it again, it belongs to the old version.

### Seamless Co-op

It goes into the game folder as usual (`Game/SeamlessCoop/ersc.dll`), and our
profile needs one line edited. Copy `wayfarers-codex-coop.me3` to a name of
your own, such as `my-coop.me3`, in the same folder (updates then leave it
alone), and in the copy change `path = 'SeamlessCoop/ersc.dll'` to the full
path of your `ersc.dll`, for example:

```toml
path = 'C:\Program Files (x86)\Steam\steamapps\common\ELDEN RING\Game\SeamlessCoop\ersc.dll'
```

(on Linux `'<your Steam library>/steamapps/common/ELDEN RING/Game/SeamlessCoop/ersc.dll'`).
Then start that profile.

### Checking the download

Each release zip comes with a file of the same name ending in `.sha256`,
holding the zip's SHA-256 checksum. Download both into the same folder and
compare. Windows, in a command prompt (the long number must be the one in the
`.sha256` file):

```bat
certutil -hashfile wayfarers-codex-<version>.zip SHA256
```

Linux:

```sh
sha256sum -c wayfarers-codex-<version>.zip.sha256
```

## Play

Every time you play, offline and with Steam running:

1. Start the game with the mod: double-click **`wayfarers-codex.me3`** in your
   mod folder (Windows), or run

   ```sh
   me3 launch --auto-detect -p ~/.local/share/wayfarers-codex/wayfarers-codex.me3
   ```

   (Linux; double-clicking the file may work there too).
2. Open **<http://localhost:47811>** in a browser on the same PC, or in the
   Steam overlay.

With Seamless Co-op, start your co-op profile instead. To play without the
mod, start the game from Steam as usual.

### Steam's Play button on Linux

**With a controller, or to use Steam's Play button:** Steam Input (which turns
a PlayStation or other controller into one the game understands) only works
when Steam itself starts the game. Two scripts in this repository set that up;
they are not in the download. Get
[`steam-setup.sh`](dist/steam-setup.sh) and [`steam-launch.sh`](dist/steam-launch.sh)
of the same version, put both into your mod folder, and run there:

```sh
bash steam-setup.sh
```

It downloads me3's Windows programs from me3's own GitHub release (the version
of your me3; the archive of the tested version is checked against its checksum)
into the folder, and prints a line to paste into Steam: Elden Ring >
Properties > General > **Launch Options**. From then on **Play** in Steam
starts the game with the mod, through Proton and Steam Input as usual. Clear
the Launch Options to play without the mod.

## More

The [manual](MANUAL.md) explains everything in detail: the page
(maps, items, places, routes, the logbook, settings), playing with a
controller, the in-game guide, other mods and overhauls, phones and
tablets on your network (with the firewall settings), and the data folder.

## Uninstall

Delete the folder you unpacked. That removes your data with it; copy
`wayfarers_codex` in it elsewhere first to keep your routes and logbook. If
you set Elden Ring's Launch Options in Steam for the mod, clear them. Your
game, saves, Steam and me3 are never changed.

If you once used the installer of an older version, also delete its two
profiles, `wayfarers-codex.me3` and `wayfarers-codex-coop.me3`, from me3's
profile folder on Windows.

## Troubleshooting

### Windows: SmartScreen and Defender

`wayfarers_codex.dll` is not signed with a paid certificate, so Windows treats
it as unknown. To avoid a warning, right-click the downloaded zip >
Properties > tick **Unblock** > OK before you extract it. Check the zip against
the `.sha256` file published with the release if you want to be sure it is the
original (see [Checking the download](#checking-the-download)).

Microsoft Defender may also scan or, rarely, quarantine a mod DLL, since mods
load into another program. If `wayfarers_codex.dll` disappears from your
folder, look in Windows Security > Virus & threat protection > Protection
history; restore it there if you trust the download. Please do not turn
Defender off for this.

### "Your routes and markers cannot be saved"

The page says this when the mod's data folder cannot be written: the mod
is in a folder you cannot write to (under `Program Files`, the game
folder, a folder protected by Windows' Controlled Folder Access, or a
read-only one). The game and the live position keep working, but changes
are lost and the map cannot be built. Move the mod's folder into a folder of
your own, such as `C:\Games`, and start the game with the profile there. With Controlled Folder Access on, do not put the mod into
Documents or the Desktop.

### "Unsupported game version"

The page says this when the game is a version this release was not made
for, usually right after a game update. The mod then switches itself off
for that session: the game runs as without it, the page still serves your
routes and markers, but there is no live position. The page shows the
version found and the ones supported (these are the version numbers of
`eldenring.exe`). Look for a Wayfarer’s Codex release for the new game
version.

If the page says "The player's position cannot be read" on a supported
version, restart the game once; if it stays, please report it with
`wayfarers_codex.log`.

### The game crashes at start (Windows)

On some Windows PCs, Elden Ring crashes a second or two after me3 starts it,
even without any mod. Switching off Arxan, the game's built-in protection
against changes to its code, stops that crash. Open the `.me3` file you start
the game with in a text editor and look for this line near the top; if it is
missing, add it right below `profileVersion = "v1"`:

```toml
disable_arxan = true
```

Newer releases have it in both of their profiles. An update that replaces
only `wayfarers_codex.dll` does not add it to a profile you already have, and
your own profile with other mods needs it too. It must stand above the first
`[[...]]` line, or me3 ignores it. It changes only the running game, not the
game's files.

### The game does not start (Proton)

me3 starts the game with the Proton that Steam uses for Elden Ring. If you
never chose one for the game, me3 before 0.14.0 uses Proton 8.0 and fails if
that is not installed. Fix: update me3, or choose one: in Steam, Elden Ring >
Properties > Compatibility, tick "Force the use of a specific Steam Play
compatibility tool" and choose Proton Experimental (or another installed
Proton). Close Steam once so it saves the choice, and start it again.

### "The map could not be built from your game files"

The page shows the reason (each map is built on its own; a map tab with ⚠
could not be built). Usually a game update changed the files or a
file is damaged: in Steam, Elden Ring > Properties > Installed Files >
Verify integrity of game files, then start the game again. The position,
routes and markers work without the map picture (tick **Block grid** in the
map's **Layers** box for the block grid).

### "Walking paths could not be built from your game files"

The same as for the map above: verify the game files and start the game
again. Until then the map shows only where the next waypoint lies (a
dashed line as the crow flies) and the game draws no way to it; everything
else works.

### "The item list could not be built"

The Items tab shows the reason. The item list needs a supported game
version (see above) and the game files the maps are built from; verify the
game files as for the map. With mods loaded, switch **Follow mods** off in
the Items tab (or set `follow_mods = false` under `[items]` in
`config.toml`) and start the game again: the list is then built from the
game's own files. The map, routes and markers work without it.

### The page does not open (port in use)

The mod serves the page on port 47811. If another program uses that port,
the page cannot be served; `wayfarers_codex.log` then says "could not start
the server on port 47811" and the mod tries again every 5 seconds, so the
page opens as soon as the port is free; the game keeps running. Find and
close the other program: on Windows `netstat -ano | findstr :47811` in a
command prompt shows its process id (the last column; Task Manager >
Details shows which program that is), on Linux `ss -ltnp | grep 47811`.
If "Not reachable from the LAN" shows on the Devices tab, another program
holds the port on the network side; LAN access stays off until it is free
and you switch it off and on again (or restart the game).

### Nothing at all

Check `wayfarers_codex.log` next to the DLL, and me3's own log (`me3 info`
shows where its logs are).

## Building from source

Wayfarer’s Codex is a Rust workspace with a web page; the DLL is
cross-built on Linux for Windows. How to build it, run
the tests and find your way around the code is in
[CONTRIBUTING.md](CONTRIBUTING.md). Issues and pull requests are welcome:
<https://github.com/Clodmony/wayfarers-codex>.

## Credits

Thank you to the people behind these projects and pages. Naming them here
does not mean that they endorse or support this mod.

What the mod runs on, ships with or works beside:

- [me3](https://github.com/garyttierney/me3) (garyttierney): the mod loader
  that starts the game with the mod.
- [fromsoftware-rs](https://github.com/vswarte/fromsoftware-rs) (vswarte):
  Rust bindings to the game's structures, built into the DLL.
- [Leaflet](https://leafletjs.com): the map library of the page.
- [Seamless Co-op](https://www.nexusmods.com/eldenring/mods/510) (LukeYui):
  the mod works beside it; it is not included.
- [ModEngine 2](https://github.com/soulsmods/ModEngine2) (soulsmods): the mod
  also reads its configuration to find your other mods.
- Many Rust crates: `THIRD-PARTY-NOTICES.txt` in each release lists those
  linked into the mod, with their licences.

References used while building it; apart from the parts named above, their
code is not in the mod:

- [Map for Goblins DLL](https://github.com/VirusAlex/ERR-MapForGoblins-DLL)
  (VirusAlex, from Gacsam's
  [Goblin-ERR](https://github.com/Gacsam/Goblin-ERR)): how the game stores
  gathered pickups.
- [Smithbox](https://github.com/vawser/Smithbox) (vawser): which map assets
  are doors, ladders and lifts, and the layout of navigation files.
- [SoulsFormats](https://github.com/JKAnderson/SoulsFormats) (JKAnderson) and
  [SoulsFormatsNEXT](https://github.com/soulsmods/SoulsFormatsNEXT)
  (soulsmods): facts about the game's file formats.
- [Paramdex](https://github.com/soulsmods/Paramdex) (soulsmods): what fields
  of the game's parameter tables mean.
- [EMEDF](https://soulsmods.github.io/emedf/er-emedf.html) (soulsmods): what
  the instructions of the game's event scripts do.
- [fsvfs](https://github.com/Dasaav-dsv/fsvfs) (Dasaav-dsv) and
  [erdb](https://github.com/EldenRingDatabase/erdb) (EldenRingDatabase):
  finding the map tiles and other files in the game's archives.
- [ER-Save-Editor](https://github.com/ClayAmore/ER-Save-Editor) (ClayAmore)
  and the
  [Elden Ring Save Manager documentation](https://elden-ring-save-manager.readthedocs.io/en/main/):
  the layout of the save file.
- [fxr](https://github.com/EvenTorset/fxr) (EvenTorset): the field names of
  the game's effect files.
- [ER_Route_tracker](https://github.com/Sully-/ER_Route_tracker) (Sully-) and
  [fromsoft-formats](https://github.com/Kalmarv/fromsoft-formats) (Kalmarv):
  ideas.
- [Rodan's Juicy Elden Ring Doc](https://docs.google.com/spreadsheets/d/1evpDLAfi1b3cYfGilDtMWXDvynwyN_lbX1chnSSR7Uk/edit):
  a list of character model ids, for naming enemies.
- The wikis of [Elden Ring Reforged](https://err.fandom.com/wiki/ELDEN_RING_Reforged_Wiki)
  and the site of [The Convergence](https://www.convergencemod.com): how
  large mods are set up.
- Guides and wikis, for questlines, dungeons and enemy names: the
  [Elden Ring Wiki on wiki.gg](https://eldenring.wiki.gg) (the page also links
  to it), [Fextralife](https://eldenring.wiki.fextralife.com),
  [Game8](https://game8.co/games/Elden-Ring),
  [GamerGuides](https://www.gamerguides.com/elden-ring),
  [PC Gamer](https://www.pcgamer.com),
  [GamesRadar](https://www.gamesradar.com) and
  [Gamepressure](https://www.gamepressure.com/elden-ring/).
- [Map Genie](https://mapgenie.io/elden-ring): the model for how a game map
  should feel to use; nothing of it is copied.

## Licence

MIT OR Apache-2.0, at your option (`LICENSE-MIT`, `LICENSE-APACHE`).
Third-party parts keep their own licences, listed with their texts in
`THIRD-PARTY-NOTICES.txt` in the release; this includes Leaflet (BSD-2) and
fromsoftware-rs, whose repository adds terms on use for AI training.
Elden Ring is a trademark of its owners; this project is not affiliated
with them and ships none of their files.
