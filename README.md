![Wayfarer’s Codex](docs/images/banner.png)

# Wayfarer’s Codex

A live map for Elden Ring in your browser. Open it on a second monitor, a
phone or a tablet while you play: your position on the world map, the
items still to find and those you picked up, routes you plan by clicking
waypoints, personal markers, the next waypoint with its distance, ticked
off as you reach it, and the map darker where your character has not been
yet.

## How it works

1. **Install:** unpack the release zip into a folder of your own
   ([Linux](#install-linux), [Windows](#install-windows)).
2. **Play:** start Elden Ring with me3 and the mod’s profile ([Play](#play)).
3. **Open** <http://localhost:47811> on any screen of that PC; for a phone or
   tablet, switch on [LAN access](MANUAL.md#phones-and-tablets-lan-access).
   It also opens in the Steam overlay’s browser (Shift+Tab or the Steam
   button) and works [with a controller](MANUAL.md#with-a-controller) there.

## Screenshots

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/images/route.webp" alt="The world map with a three-waypoint route, the walking path to the next waypoint, items around it and the route planner beside it">
<br><sub>A route you plan by clicking the map, with the walking path to the next waypoint.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/images/item-details.webp" alt="A weapon's details over the map: attack power, attribute scaling and requirements, weight, upgrade and skill">
<br><sub>An item's details: a weapon's attack, scaling, requirements and skill.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/images/dungeon.webp" alt="The floor plan of Stormfoot Catacombs, floor 2 of 2, with the player, items and the walking path to a waypoint">
<br><sub>Inside a catacomb: its floor plan, floor by floor, and the way on foot.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/images/logbook.webp" alt="The logbook with the character card (equipment, level, attributes) and the totals: play time, deaths, bosses, graces">
<br><sub>The logbook: your character and your playthrough in numbers.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/images/logbook-split.webp" alt="Split view: the map on the left, the logbook with the character card on the right">
<br><sub>The logbook beside the map.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/images/phone.webp" alt="Two phone screens: the map with the route and next waypoint, and the Items panel as a sheet over the map">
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
- **No game files are shipped.** On the first start the mod builds the maps
  from your own game files, in a few seconds each.
- **Your data stays on your PC.** The page is served by the mod itself at
  `http://localhost:47811`; no internet, no account.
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
- **The explored map:** where each of your characters has been, kept on
  your PC; the rest of the map is drawn slightly darker.
- **The logbook:** your playthrough on one page: the character, play
  time, distances, deaths, bosses with their tries, per region, charts of
  level and deaths over time, a heat map of where you died, and the
  timeline of what happened, filterable, one click to its place on the
  map. On the map: your whole trail and small journey markers.
- **Walking paths and an in-game guide:** the path on foot to the next
  waypoint, worked out from the game's own navigation data, on the page and
  in the game: a pillar of light and arrows on the ground, or the grace
  light, a line of the game's own golden light along your route
  (experimental).

## Install (Linux)

You need Steam with Elden Ring, and **me3**, the mod loader. No program or
script of ours has to run: the mod is one DLL, started by a me3 profile
beside it.

1. **Get me3** and install it as its documentation describes:
   <https://me3.help/> (on Linux, the installer script there, or the release
   archive's `install-user.sh`).
2. **Download** `wayfarers-codex-<version>-linux.zip` from the
   [releases page](https://github.com/Clodmony/wayfarers-codex/releases) (see
   [Checking the download](#checking-the-download)).
3. **Unpack** it into any folder you own, not the game's folder. It holds
   one folder, `wayfarers-codex`. This puts it where the rest of this page
   expects it:

   ```sh
   unzip wayfarers-codex-<version>-linux.zip -d ~/.local/share/
   ```

4. **Start** the game with the profile, with Steam running:

   ```sh
   me3 launch --auto-detect -p ~/.local/share/wayfarers-codex/wayfarers-codex.me3
   ```

   then open **<http://localhost:47811>**. If the game does not start, see
   [Proton](#the-game-does-not-start-proton).

**Seamless Co-op:** one line to edit. Copy `wayfarers-codex-coop.me3` to a
name of your own, such as `my-coop.me3`, in the same folder (updates then
leave it alone), and in the copy change `path = 'SeamlessCoop/ersc.dll'` to
where the `ersc.dll` in your game folder is, as a full path:

```toml
path = '<your Steam library>/steamapps/common/ELDEN RING/Game/SeamlessCoop/ersc.dll'
```

Then start that profile.

**Update:** close the game and unpack the new zip over the old one
(`unzip -o wayfarers-codex-<version>-linux.zip -d ~/.local/share/`). Your
data folder `wayfarers_codex/` (routes, markers, logbook, explored maps,
settings, paired devices, built maps) is kept: the zip holds none of it.
The zip replaces the two shipped profiles. If you added mods to them, the first
start of the new version puts those mods back, and the map page asks you to
restart the game once so they load. Keep other changes to a shipped profile
in a copy with a name of your own. Coming from 0.5.5 or older, which kept no
copy yet: use the installer for this update, or save the lines you added
before unpacking.

**Uninstall:** delete the folder. That removes your data with it; copy
`wayfarers_codex/` elsewhere first to keep your routes and logbook.

## Install (Windows)

You need Steam with Elden Ring, and **me3**, the mod loader. No program of
ours has to run: the mod is one DLL, started by a me3 profile beside it.

1. **Get me3:** download `me3_installer.exe` from its releases page (linked
   from <https://me3.help/>) and run it.
2. **Download** `wayfarers-codex-<version>-windows.zip` from the
   [releases page](https://github.com/Clodmony/wayfarers-codex/releases) (see
   [Checking the download](#checking-the-download)).
3. **Unpack** it (right-click > Extract All…) into a folder of your own,
   for example `C:\Games`: the zip holds one folder, so you get
   `C:\Games\wayfarers-codex`. Not the game's folder, not under
   `Program Files` (the mod could not write its data there), and better not
   in a folder OneDrive syncs (often Desktop and Documents).
4. **Start** the game with Steam running: double-click
   **`wayfarers-codex.me3`** in that folder (me3 opens `.me3` files), or from
   a command prompt:

   ```bat
   me3 launch --auto-detect -p C:\Games\wayfarers-codex\wayfarers-codex.me3
   ```

   then open **<http://localhost:47811>**.

**Seamless Co-op:** it goes into the game folder as usual
(`Game\SeamlessCoop\ersc.dll`), and our profile needs one line edited. Copy
`wayfarers-codex-coop.me3` to a name of your own, such as `my-coop.me3`, in
the same folder (updates then leave it alone), and in the copy change
`path = 'SeamlessCoop/ersc.dll'` to the full path, for example:

```toml
path = 'C:\Program Files (x86)\Steam\steamapps\common\ELDEN RING\Game\SeamlessCoop\ersc.dll'
```

Then double-click that profile.

**Update:** close the game, extract the new zip into the same place
(`C:\Games`) and let it replace the files. Your data folder
`wayfarers_codex\` (routes, markers, logbook, explored maps, settings,
paired devices, built maps) is kept: the zip holds none of it. The zip
replaces the two shipped profiles. If you added mods to them, the first
start of the new version puts those mods back, and the map page asks you to
restart the game once so they load. Keep other changes to a shipped profile
in a copy with a name of your own. Coming from 0.5.5 or older, which kept no
copy yet: use the installer for this update, or save the lines you added
before unpacking.

**Uninstall:** delete the folder. That removes your data with it; copy
`wayfarers_codex\` elsewhere first to keep your routes and logbook.

## Optional: the installer

Each zip also holds our installer (`install.sh` on Linux, `install.exe` on
Windows). You do not need it. What it adds:

- **checks** your setup and says what is missing and how to fix it: Elden
  Ring in your Steam library folders and its version, me3, on Linux the
  Proton Steam uses for the game;
- **Seamless Co-op:** fills in the co-op profile's `ersc.dll` path when
  Seamless Co-op is in the game folder;
- **updates:** run the new release's installer; your data stays, and the
  mods you added to the two shipped profiles are kept, with no restart
  needed;
- on Linux, sets up **Steam's Play button** (`--steam`, needed for
  controllers with Steam Input, see [Play](#play));
- on Windows, puts two profiles into me3's profile folder, so
  `me3 launch -p wayfarers-codex` works without a path.

It only reads Steam's files and changes nothing in Steam, the game folder or
me3's settings.

**Linux:** in the unpacked `wayfarers-codex` folder, run `./install.sh`. It
installs into `~/.local/share/wayfarers-codex`; if your folder is elsewhere
and you want to keep using it, run `./install.sh --dir .` there.
`./install.sh --uninstall` (with the same `--dir`) removes the mod and keeps
your data.

**Windows:** double-click `install.exe` in the unpacked folder. Windows may
warn first, see [SmartScreen and Defender](#windows-smartscreen-and-defender).
It installs into `%LOCALAPPDATA%\WayfarersCodex` (no admin rights needed,
not synced by OneDrive), a folder of its own: start the game from there
afterwards. To keep the folder you already use, and the data in it, run it
from a command prompt as `install.exe --dir C:\Games\wayfarers-codex`.
`install.exe --help` lists its options; `install.exe --uninstall` (with the
same `--dir`) removes the mod and keeps your data.

**Other mods in our profiles:** if you added mods of your own to
`wayfarers-codex.me3` or `wayfarers-codex-coop.me3` (`[[packages]]` or
`[[natives]]` entries), the installer keeps them on an update, as you wrote
them, after our entries. If a profile holds anything else of yours (inline
`packages = [...]` or `natives = [...]` lists, other settings, changes to our
own entries), the installer keeps the old profile beside it
(`wayfarers-codex.me3.before-update`) and tells you what to add again. This
works the same on Windows (`install.exe`), where the copies in the install
folder and in me3's profile folder each keep their own additions.

A copy of your added entries stays in the data folder
(`wayfarers_codex/profile-mods/`) and is updated every time the game starts
with the mod or the installer runs. If a new zip replaced a profile, the
installer or the next start puts the entries back from that copy, so it
does not matter whether you unpack first or run the installer first.
Entries you removed yourself stay removed.

## Checking the download

Each release zip comes with a file of the same name ending in `.sha256`,
holding the zip's SHA-256 checksum. Download both into the same folder and
compare. Linux:

```sh
sha256sum -c wayfarers-codex-<version>-linux.zip.sha256
```

Windows, in a command prompt (the long number must be the one in the
`.sha256` file):

```bat
certutil -hashfile wayfarers-codex-<version>-windows.zip SHA256
```

## Play

### Windows

Steam must be running; play offline. In the folder with the mod
(`C:\Games\wayfarers-codex` if you unpacked it there,
`%LOCALAPPDATA%\WayfarersCodex` after the installer), double-click
**`wayfarers-codex.me3`** (me3 opens `.me3` files), or your co-op profile
with Seamless Co-op. From a command prompt, give the profile's full path, or
after the installer just its name:

```bat
me3 launch --auto-detect -p wayfarers-codex
```

Then open **<http://localhost:47811>** in a browser on the same PC.

### Linux

Steam must be running. Start the game with the mod:

```sh
me3 launch --auto-detect -p ~/.local/share/wayfarers-codex/wayfarers-codex.me3
```

or, with Seamless Co-op:

```sh
me3 launch --auto-detect -p ~/.local/share/wayfarers-codex/wayfarers-codex-coop.me3
```

(Your co-op profile under its own name if you made a copy, and your folder
if it is another one. If me3 registered itself for `.me3` files, double-clicking a profile works
too.) Then open **<http://localhost:47811>** in a browser on the same PC.

**With a controller, or to use Steam's Play button:** Steam Input (which
turns a PlayStation or other controller into one the game understands) only
works when Steam itself starts the game. For this, run the
[installer](#optional-the-installer) with `--steam` (add `--dir <folder>` if
you keep the mod elsewhere):

```sh
./install.sh --steam
```

It downloads me3's Windows programs from me3's own GitHub release (the
version of your me3; the archive of the tested version is checked against
its checksum) into the install folder, and prints a line to paste into
Steam: Elden Ring > Properties > General > **Launch Options**:

```
"<the install folder>/steam-launch.sh" %command%
```

(the installer prints it with your install folder filled in)

From then on **Play** in Steam starts the game with the mod, through Proton
and Steam Input as usual (`steam-launch.sh` swaps the game's program at the
end of Steam's command for me3's). Clear the Launch Options to play
without the mod. Without internet, download `me3-linux-amd64.tar.gz` of
your me3 version yourself and run
`CODEX_ME3_ARCHIVE=<that file> ./install.sh --steam`.

## More

The [manual](MANUAL.md) explains everything in detail: the page
(maps, items, places, routes, the logbook, settings), playing with a
controller, the in-game guide, other mods and overhauls, phones and
tablets on your network (with the firewall settings), and the data folder.

## Uninstall

Without the installer, delete the folder you unpacked (see the Install
sections). With it:

Windows: run `install.exe --uninstall` from the unpacked release folder
(or from a command prompt:
`"%LOCALAPPDATA%\WayfarersCodex\install.exe" --uninstall`, then delete
that `install.exe`, which cannot delete itself while it runs). Add
`--dir <folder>` if you installed elsewhere. This removes the mod, the
built maps, walking paths, item list and icons and its two profiles in me3's profile folder.

Linux:

```sh
~/.local/share/wayfarers-codex/install.sh --uninstall
```

(add `--dir <folder>` if you installed elsewhere). This removes the mod,
the built maps, the walking paths, the item list and the icons. If you set
Elden Ring's Launch Options in Steam to `steam-launch.sh`, clear them.

Your routes, markers, logbook, explored maps, settings and paired devices
stay in the data folder;
delete `%LOCALAPPDATA%\WayfarersCodex` (Windows) or
`~/.local/share/wayfarers-codex` (Linux) to remove them too. Your game,
saves, Steam and me3 are never changed.

## Troubleshooting

### Windows: SmartScreen and Defender

`install.exe` and `wayfarers_codex.dll` are not signed with a paid
certificate, so Windows treats them as unknown. When you start
`install.exe`, SmartScreen may say "Windows protected your PC": click
**More info**, then **Run anyway**. To avoid it, right-click the
downloaded zip > Properties > tick **Unblock** > OK before you extract it.
Check the zip against the `.sha256` file published with the release if
you want to be sure it is the original (`certutil -hashfile
wayfarers-codex-<version>-windows.zip SHA256`).

Microsoft Defender may also scan or, rarely, quarantine a mod DLL, since
mods load into another program. If `wayfarers_codex.dll` disappears from
`%LOCALAPPDATA%\WayfarersCodex`, look in Windows Security > Virus &
threat protection > Protection history; restore it there if you trust
the download, and run `install.exe` again. Please do not turn Defender
off for this.

### "Your routes and markers cannot be saved"

The page says this when the mod's data folder cannot be written: the mod
is in a folder you cannot write to (under `Program Files`, the game
folder, a folder protected by Windows' Controlled Folder Access, or a
read-only one). The game and the live position keep working, but changes
are lost and the map cannot be built. Install with `install.exe` (or
`install.sh`), which uses a folder of your own, and start the game with
that profile. With Controlled Folder Access on, do not put the mod into
Documents or the Desktop.

### "Unsupported game version"

The page says this when the game is a version this release was not made
for, usually right after a game update. The mod then switches itself off
for that session: the game runs as without it, the page still serves your
routes and markers, but there is no live position. The page shows the
version found and the ones supported (these are the version numbers of
`eldenring.exe`). Look for a Wayfarer’s Codex release for the new game
version. `install.sh` also checks the version.

If the page says "The player's position cannot be read" on a supported
version, restart the game once; if it stays, please report it with
`wayfarers_codex.log`.

### The game does not start (Proton)

me3 starts the game with the Proton that Steam uses for Elden Ring. If you
never chose one for the game, me3 uses Proton 8.0 and fails if that is not
installed. Fix: in Steam, Elden Ring > Properties > Compatibility, tick
"Force the use of a specific Steam Play compatibility tool" and choose
Proton Experimental (or another installed Proton). Close Steam once so it
saves the choice, start it again, and run `./install.sh` again to check.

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
dashed line as the crow flies) and the game draws no way to it, only the
pillar; everything else works.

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
shows where its logs are). On Windows, run `install.exe` again: it says
what is missing.

## Building from source

Wayfarer’s Codex is a Rust workspace with a web page; the DLL and
`install.exe` are cross-built on Linux for Windows. How to build it, run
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
