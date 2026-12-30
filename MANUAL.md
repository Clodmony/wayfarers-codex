# Wayfarer’s Codex: the manual

Everything the page, the in-game guide and the mod can do, in detail. To
install and start it, see the [README](README.md).

## On the page

The page has a header (the mod's version under its name, the map tabs, the
tracking status and **Logbook**), a rail of tools on the left (Route, Markers, Items, Places,
Quests, Guide, Position, Devices) with the open tool's panel beside it,
and the map. The panel's collapse button (top right of the panel) hides
it to give the map more room; any tool in the rail opens it again. The
page remembers which. The **Devices** tab names the version too. If the mod
is updated while a page stays open, that page says so: reload it. On phones and narrow windows (up to 780 px) the
tools are a bar at the bottom of the screen: a tool opens its panel as a
drawer over the map, under the header, and the arrow at its top right
closes it. The drawer starts closed on a phone and closes by itself
while you place waypoints or markers, open a popup, pick a map, or use
the map's own buttons; the page remembers a phone's choice apart from a
wide window's. The tools and the map tabs also work with the arrow keys
(up and down in the rail), Home and End. Escape inside the panel closes
it.

Rest the mouse on a button, switch or tab for a second (or reach it with
the keyboard) and a small box says what it does; it goes when you move
on, click, scroll or press Escape. On phones and tablets a long press on
the map's own buttons (zoom, locate, Route, Layers, the panel's close
button) shows it, without pressing the button.

On the map, top left, **Follow player** keeps the map centred on you. Top
right, **Layers**: **Show all** and **Hide all** switch everything the
map draws on or off at once, and the boxes below them switch items,
places, the quest NPCs, the spiritsprings, your markers, the route, the explored map's
shade, the guidance path and the block grid one by one (the categories
and kinds chosen in the Items and Places tabs stay). Its title folds the
box to a small **Layers** button and opens it again; it starts folded,
the page remembers your choice, and Escape or a click on the map folds
it. At the bottom, the bar with the next waypoint: its number ("Next
waypoint · 2/4"), its name and how far it is on foot, and the straight
distance and direction; the north arrow and the scale at the bottom
left; at the bottom right the zoom buttons, the **locate** button (back
to where you are: your map, centred on you, following again) and
**Route**, which starts a quick route (below). While a popup is open the
bar and the map's buttons step aside, and come back when it closes.
At the page's top right is the **time of day**, for playing full screen or
in the Steam overlay. It is your computer's own time, with 12 or 24 hours
as your browser's language has it; a click on it changes that for this
browser, and the logbook's times follow. On a phone it is left out: the
phone shows the time itself.

- **Quick route:** press **Route** on the map (it turns into **Done**) and
  click the map where you want to go: every click is a waypoint at once,
  at the end of the route you follow, or of a new "Quick route" when you
  follow none. No name, no dialog. Drag a waypoint to move it (one you
  put on the map; one on a place stays); click one
  for Make next, Earlier, Later and Remove (a waypoint on a place, a
  dungeon or an item opens that one's popup, with these buttons in it). Done (on the map or in the
  hint at the bottom) or Escape ends it. The Route tab keeps the rest:
  **Keep as…** gives a quick route a name of its own.
- **Go here:** every item, Site of Grace, place and boss has **Go here**
  (it becomes the next waypoint, now, before the one you were heading
  for) and **Add to route** (the last waypoint) in its popup. A
  right-click on the map (a long press on a phone) gives the same for
  that spot, and "Add a marker here". A right-click on a symbol opens its
  popup. With no route followed, either makes a quick route.
- **Back to where you died, and passed waypoints:** when you die, the
  place your runes lie (the game's own bloodstain; with no runes to drop,
  the place of death) becomes the next waypoint of the route you follow,
  or of a new quick route, so the guide leads back at once. This also
  works if you left the game while dead: after the respawn on the next
  start. There is one
  such waypoint: the next death replaces it, it goes once you are there,
  and you can remove it like any other. A waypoint you passed stays until
  you pass the next one, and a route walked to its end is no longer shown
  or followed. It is not deleted: choose it again and press **Walk
  again**. Add a waypoint to it and the page asks: **New route** or
  **Continue this route**. Both behaviours are on; switch them off on the
  Guide tab (**Lead back to where I died**, **Hide passed waypoints and
  finished routes**). **Delete** for the route you follow is at the top of
  the Route tab.
- **The explored map:** the mod records where your character has been, as
  squares of 64 m (a quarter of the game's map blocks, the block grid), each
  square you walked through and those within 40 m of your way, on every
  map. The rest of the map is drawn slightly darker; where you have been
  looks as before. Each character has its own (told apart by save slot
  and name; a new character starts dark, and one you played before this
  version starts from now). It is kept in the data folder (`explored/`)
  and grows live while you play, on every open page. **Explored** in the
  map's layers switches the shade; on the Position tab, "Record where I
  go" stops or resumes recording, and **Forget explored** (press twice)
  clears the current character's.
- **The logbook (what is recorded):** per character, while you play:
  what happened (items picked up, deaths and what killed you when the
  game shows a boss's health bar, bosses defeated, graces lit, waypoints
  reached, routes made, other maps and dungeons entered, fast travels,
  level ups, quest steps), the way you walked and rode (never across fast
  travel, load screens or falls), your level, attributes, runes, play
  time and equipment, deaths, boss tries, the normal enemies you killed
  (counted by kind and region, not one by one; bosses are not among
  them) and the time per region (as the game's list of Sites of Grace
  names them). Items, graces, bosses and
  quests are counted from your save, so a character you played before
  is counted in full; what happened before the mod saw it is not told as
  news. Recording, and the kill count alone, can be switched off per
  character, and the trail, the journey or all of it forgotten. Kept in the data folder (`logbook/`).

- **Logbook** (the button at the header's right; on a phone the
  book there; or the page's address with
  `#logbook`): everything about your character and the run on one page,
  per character, kept on your PC by the mod while you play. It covers
  the map below the header; Back to map ↗, the Logbook button, Escape or
  the browser's Back close it, and it opens again where you left it. The
  bar under the title jumps to a section; **Sections** hides whole
  sections or single figures (kept in this browser), **Settings** jumps
  to the settings. In order: **the character** (name, journey and NG
  cycle, level, runes held, a **picture of your gear** (the game's icons
  of what you wear, the weapons you hold marked, empty places outlined),
  the eight attributes, and the equipment as item chips: a click on an
  icon or a chip shows the item's details over the logbook, as the map's
  popups do); **at a glance** (play time, deaths recorded, bosses
  defeated, graces lit, items picked up, quests completed, distance on
  foot and on Torrent, how much of each map you have explored);
  **places you've been** (time, deaths, bosses, graces and items per
  region, sortable); **every attempt counts** (the bosses with their
  tries and deaths; those defeated before the logbook began say so);
  **in numbers** (level over time, deaths per hour, deaths by region,
  and where you died as a heat map over the map's own picture: point at
  a spot for what happened there, click to go there; every chart has
  its values as a table, times in your device's time zone); **the
  journey** (picked up, died, defeated, lit, reached, made a route,
  entered a map or a dungeon, fast travel, level up, quest steps, doors
  opened, lifts ridden), newest first, by day, with time, kind, region and cause, filtered by
  kind (kept in this browser), with **Show on map ↗**: the event's map,
  centred on it, with a popup and **Return to logbook** back to the same
  row; and **keep what matters** (the settings below). A dash means not
  read yet, never zero. Only what you did is recorded, so there is
  nothing to spoil. Bosses, graces, items and quests are counted from
  your save, so they include what you did before the logbook began.
  **On the map:** your trail (the gold line) reaches back over the whole
  journey on each map, from the logbook, and goes on as you move; the
  journey markers are small symbols, only when zoomed in. Both are
  switched in the map's Layers box ("Your trail", "Journey") and in the
  logbook, which also picks the kinds of markers (at first deaths,
  bosses, graces, dungeons, level ups and quest steps; "Deaths only" in
  one click). Point at the trail to see the height you were at.
  **Suggested ways** in the Layers box (off at first) draws the ways the
  mod showed you, red where one ended at something closed. There too: **Record this character's journey** (on or
  off; what was recorded stays) and **Forget trail…**, **Forget
  events…** and **Forget this character's logbook…**, each asking first
  and saying what goes and what stays.
- **The logbook beside the map, or in its own window:** in windows of
  1000 px and wider, the button right of **Logbook** puts it in a panel
  beside the map (split view). Drag the divider or use the arrow keys on
  it to resize, **Switch side** moves the panel, **Sections** chooses
  what it shows (its own choice; at first the character, at a glance,
  the bosses and the journey), **Full view** opens the whole logbook and
  **Close panel** ends the split. The browser remembers all of it. **Open
  in a new window** shows the logbook alone, for a second screen, live
  as the page is; its address (the page's with `#logbook-window`) can be
  bookmarked. It has no map, so no "Show on map" there.
- **Map tabs** (Overworld, Underground, Realm of Shadow): the page shows
  the map you are on and switches when you take the Siofra lift or enter
  the DLC; the tab with the dot is yours. Pick another tab to look around
  there: the page stays on it, and a bar says where you are, with a Show
  button back to your own map.
- **Route tab:** the active route on a banner (pick another one there),
  how many waypoints are reached, New, Import and Export. "Add waypoint"
  does what Route on the map does. New makes a named route and starts
  adding waypoints at once. In the list each waypoint shows its distance
  and direction (or its map), a target that centres the map on it, and a
  "⋯" menu with Make next, Up, Down and Remove; click its name to rename
  it, its number to tick it off by hand. Drag a waypoint by the dotted
  grip at its left to move it in the route (with the mouse or a finger;
  a line shows where it lands; the next waypoint and the progress go
  with it). On the map, a waypoint you picked on the map can be dragged
  to another spot at any time; one put on an item, a boss, a place or a
  Site of Grace stays there (its tooltip says so). **Best order** puts
  the waypoints still ahead in the order that walks the least (**Undo**
  brings the old one back), and when you have added, removed or moved
  waypoints (up to 150 ahead) and it would save 50 m or more, a line under "Waypoints" says
  so and leaves the route as it is until you press it. The top of the map
  names the area you are in ("Siofra River"): **Add all** beside it puts
  everything still to do there on a route in that order (what the Items tab's
  filters show, the Sites of Grace and the bosses; its caves and catacombs
  have their own). A route is ordered for 500 places at most (that many
  take about a quarter of a minute, big dungeons longer): in a larger
  area it offers the 500 nearest to you, as the crow flies.
  **Fit route** frames the route's waypoints on the map shown and stops
  following. The walking paths switch and the route's settings (name,
  reach distance, Delete) are below the list. A route can go across
  maps: switch the tab while adding waypoints. Each map shows its own
  waypoints. Choose the route to follow; the bar at the bottom shows the next
  waypoint, its distance and direction (or its map, when it is on another
  one), and waypoints tick off when you get within the reach distance on
  their map. A waypoint on what an enemy carries leads to the ground near
  that enemy, not up to its perch; once you are there the bar says
  "Dropped by an enemy here", and how far above or below you when it is on
  another floor: look for it. Ten Teardrop Scarabs are invisible until you
  hit them: the bar says so, and their glowing footprints show where they run.
  It ticks off when you pick the item up. A later waypoint's item right
  beside you is led to first, but never before the place you died or a
  waypoint you put first yourself ("Make next", or moved up in the list).
  Export a route as a file to share it; Import… loads one.
- **Walking path:** a helper, not a guarantee: paths and routes are worked
  out from the game's data and can be wrong in places, so look where you
  go. On your map, the page draws the path on foot to the
  next waypoint (calculated from the shape of the game's own map: where
  a character can walk, hop, drop and climb) and the bar gives its length
  ("612 m on foot", ladders and falls counted). It follows you and is found again when the next waypoint
  changes and when you leave it: as soon as you are more than 15 m off
  it, or after about 2.5 seconds more than 7 m off it without coming back
  (another way beside it, a turn it did not take; a step around an enemy
  or a tree does not count). It is searched again every 2 seconds at
  most, and stays as drawn when the new search leads straight back onto
  it. A waypoint reached early (within the reach distance) does not cut
  the path short: it goes on to the waypoint's place and round it to the
  next one, until you have passed that place. When the game knows both
  heights, you must also be within 4 m of the waypoint's elevation.
  A map click without a height keeps its usual reach distance.
  Does it lead you against something you cannot pass? Press "Wall here"
  in the bar: that stretch is closed, and the page looks for a way round
  ("Undo" opens it again). "Closed walls", in the bar and on the Guide
  tab, lists the stretches closed by you or by the guide, each with
  "Reopen".
  A path can lead over narrow ledges, small hops, drops and ground that
  hurts. The bar says what is ahead: "Walk slowly over the edge here",
  "Run straight on and jump at the edge", how deep a drop is, and from
  16 m on about how much of your health the fall costs (from 20 m it
  kills, and no path takes one while there is another way).
  It goes through the fog gates, seals, doors,
  ladders and lifts your game's map layouts mark (so into Stormveil past
  Margit's fog gate). With the game running it follows your world: a
  boss's fog wall stays shut until the boss is beaten (the way into its
  arena is open), a locked door, a seal or a Grand Lift until you hold its
  key or medallion, a door that opens from one side only from that side,
  the Shadow Keep's flooded Church District until it is drained. When
  such a way closes the route, the path leads to it and the bar says what
  opens it: the boss and where it stands (its name hidden in spoiler-free
  mode), the key, whether you hold it and where the nearest one lies, or
  the lever, the enemy or the quest step (the page names the people and
  the tower, not in spoiler-free mode). Where a door opens once an enemy
  is dead, the path leads to the enemy, then to the magic circle it has to
  be lured into, then through the door. Where something has to be done
  first (the wise beasts to hit, the flames and fire pillars to light), it
  leads to each of them in turn, the nearest first, as far as a way to
  them is known. A
  **hidden wall** keeps no place out of a route: the path leads to it and
  the bar says to hit it (in spoiler-free mode only that the way goes on
  there), and leads on once it is gone. It takes the **spiritsprings**, on
  all maps: up on the spectral steed to the ledges the jump reaches, and
  down into one from the ground beside the wind, so also off a high wall
  the jump itself does not reach ("ride the spiritspring up", "drop
  into the spiritspring"). Where you can walk around as well, the spring
  is taken when it saves 40 m or more. They are read from your game's
  map layouts (39 in the Lands Between, 18 in the Realm of Shadow, five
  of those sealed by a stone cairn); a few whose landing is not known are
  only marked. In the **Realm of Shadow** it takes
  the lifts, doors and kicked-down ladders of its castles and keeps
  (Belurat, Castle Ensis, the Shadow Keep and its Specimen Storehouse,
  Enir-Ilim, Midra's Manse), the Shadow Keep's stone coffin, and the
  way in from the cocoon in the Mohgwyn Palace: a route from the Lands
  Between to a waypoint in the Realm of Shadow shows its part on each
  map. A connection says what it needs (Mohg and Radahn beaten for the
  cocoon, Messmer's Kindling for the sealing tree, a spring's stone
  cairn broken, the Church District drained). Where a stretch is not
  on the path map, the line ends
  with a mark, "an unmapped stretch", and goes on where the stretch
  ends. Some places have no way back on foot (the Cerulean Coast, the
  Stone Coffin Fissure, the Abyssal Woods, the Recluses' River below the
  Castle Watering Hole): a route out of them says "no walking path". Where no walking path is known (a few
  places no way on foot is known to, or the paths still being built) the bar says "no
  walking path: find your own way", with the straight distance and the
  direction, and the map shows only a faint dashed line **as the crow
  flies**: where the waypoint lies, not a way to get there. A path that
  ends short of the waypoint is drawn as far as it goes and the rest as
  the crow flies, and the bar says so. In the game no way is drawn
  where there is no walking path (see "In-game guide"). **Path** in the
  header switches the walking path off. In the Route
  tab, "Walking paths between waypoints" (on unless you switch it off)
  draws the paths between the
  route's waypoints, on each map its part, with their length on foot.
  - **To the door, not the top of the wall:** a waypoint made from a
    Site of Grace, a place, a boss or an item ("Go here", "Add to route")
    keeps the height of that spot, and the path ends on the floor at that
    height: at the catacomb's door at the foot of the cliff, also when
    you stand on top of it. Where no way to that floor is known from
    where you are, the path ends on the ground over or under it and the
    bar says so ("ends 40 m above it"). A waypoint clicked on the bare
    map has no height: its path ends on the ground nearest the spot, and
    of floors lying over each other on the one nearest your own height.
  - **Lifts, sending gates and the underground:** where the way leads
    over a connection, the path leads to it and on behind it: a well's
    lift down to the underground (Siofra River, Ainsel River, the two
    deep wells), the Grand Lifts of Dectus and Rold, Leyndell's lifts
    (the main gate up from the plateau, the ways up its walls and across
    to the Forbidden Lands), a divine tower's bridge lift, a sending
    gate (also those on the surface), a stone coffin, the ways down
    into Nokron and from its cliffs onto Night's Sacred Ground. The bar says
    what to take and how far it is after it ("1.05 km to the lift, take
    the lift down to the Underground, then 430 m on foot"); each map
    shows its part of the path, the part behind a connection dashed, and
    a mark where the connection is entered and where it lets out (a
    click on one shows the other end). The in-game guide leads to the
    connection while the waypoint is on the other map. A connection that
    asks for something is marked in amber and the bar names it ("needs:
    Starscourge Radahn defeated", the Dectus Medallion, an Academy
    Glintstone Key, an Imbued Sword Key, Ranni's quest); the
    page does not know whether you have it. **A way that needs nothing
    is taken before one that does**, however much longer it is, and of
    two ways that both need something the one that needs less: from
    Limgrave to Leyndell the path goes over the Grand Lift of Dectus
    (the medallion), not through Nokron and Deeproot (Radahn, then
    Fia's champions). A way with a need is still shown when it is the
    only one. The lifts, gates and coffins
    are read from your game's files with the paths; a few ways down
    ledges between the underground's areas are known by their place.
    From Liurnia, Altus, Leyndell and the underground there is a way
    back to Limgrave (from Liurnia up the stairs behind Godrick's arena
    and out through Stormveil, or round Stormveil over the broken
    bridge, which is walked both ways now).
  - **The far regions of the Lands Between:** their ways are known by
    their place too, and the bar says how each is taken and what it
    needs. *The Consecrated Snowfield:* the Grand Lift of Rold's hidden
    stop and the Hidden Path to the Haligtree behind it ("go through
    it": the dungeon has no path of its own, the path goes on at its
    door in the Snowfield; needs the Haligtree Secret Medallion).
    *Mohgwyn Palace:* the Snowfield's sending gate, or the Pureblood
    Knight's Medal from the Rose Church (Varré's quest), whichever
    needs less from where you are. *The Mountaintops' east and the
    Forge of the Giants:* over the frozen lake and up the great chain
    to the Fire Giant. *Crumbling Farum Azula:* "rest at the Forge of
    the Giants and talk to Melina" (needs the Fire Giant defeated),
    then down through the Crumbling Beast Grave and the Dragon Temple
    to Maliketh, and off the great bridge's ruins to the ledge where
    lying down leads to Dragonlord Placidusax. *The Haligtree:* Ordina's
    gate (needs its seal broken), down the branches to Haligtree Town,
    the lifts and the ladder of Elphael, to Malenia. *Mt. Gelmir and
    Volcano Manor:* up the ladder from the Seethewater gorge to the
    road, the manor, its prison town and the Temple of Eiglay, the
    gate to Rykard, and the Abductor Virgin under Raya Lucaria's
    waterwheel as a way into the manor's cellars. A stretch the game's
    navigation data has no ground for (the chain, the roofs of Farum
    Azula, the Haligtree's branches) is drawn as a way down or up
    with its two ends: the path leads to its start and goes on at its
    end. From Farum Azula, the Haligtree and Mohgwyn Palace no way
    leads back on foot (the game has none but fast travel).
  - Evergaols and the Roundtable Hold are left out on purpose.
  - **"Older walking paths are used on: …":** the paths of this version
    are made for one state of the game's map. If a mod changes the map, or
    a game update did, they do not fit there, and the page says that older,
    less exact paths are used on that map.
  - **Into caves, catacombs and other small dungeons:** the path goes
    on through the entrance of a cave, catacomb, tunnel, hero's grave,
    gaol or forge and inside it, over its steps and drops and with its
    lifts. "Go here" on a dungeon's Site of Grace, its boss or one of
    its items (in the dungeon's list at its entrance) leads from where
    you are through the entrance to where that really is inside. Such
    a waypoint is ticked off only inside its dungeon, when you reach it
    on its own floor: not when you walk over it on the land above, and
    not when you come near the entrance outside (a grace just inside a
    cave's mouth). A waypoint put on a Site of Grace, in a dungeon or
    on the land, is also ticked off the moment you light that grace
    while it is the next waypoint. Waypoints made with version 0.4.2 or
    earlier do not know their dungeon or grace and are reached as before: add
    them again with "Go here" for the new rule. While you are inside, the bar
    says where and how far it is on foot ("In Stormfoot Catacombs: 120 m
    to 1/1 Erdtree Burial Watchdog on foot"; when the next waypoint is
    outside, also how far the way out is: "· 95 m to the way out"), the
    dungeon's floor plan shows the path (faint where it runs on another
    floor) with your dot, and the in-game guide leads along the path.
    Before the floor plans are built (and for a dungeon without one) a
    small drawing in the map's lower right corner shows the path ahead
    with your dot, the way out as a square, and which waypoint the
    distance is to ("95 m to the way out · 208 m to 2/6 Kukri"). Where no path
    is known from where you stand, the guide is hidden as before. A
    waypoint clicked on the bare map always means the land, never the
    cave under it. Not every dungeon is reached whole: ways the game
    opens with a lever or a jump, and some of the Realm of Shadow's, are
    not walked.
- **Maps of the small dungeons:** the game has no map of its caves,
  catacombs, tunnels, hero's graves, gaols and forges, nor of the Realm
  of Shadow's small dungeons. The mod draws a floor plan of each (60 in
  all) from its walkable floor in your game files, the same that gives
  the walking paths, once after the paths are built and again when the
  game files change (in the data folder's `dungeons/`; about 10 MB, a
  minute's work in the background). Where parts of a dungeon lie over
  each other, it is split into floors (1 is the highest), each its own
  picture: the ground seen from above, its height as colour (deep blue
  low, sand high), the walls light, the other floors faint underneath.
  When you go into a dungeon, the map shows its plan with your dot where
  you are, on the floor you stand on; the floor follows you up and down
  stairs, lifts and drops. The bar over the map names the dungeon and
  its floors (your floor has a small dot): pick another floor to look at
  it (PageUp and PageDown too; "Your floor" goes back), and "Land map" to
  close the plan. Marks on the plan: the ways up and down (with the floor
  they lead to; click one to see that floor: stairs, drops, lifts and
  ladders), doors, fog walls, the imp statues a Stonesword Key opens, and
  the way in (click it for the land). The dungeon's items,
  Sites of Grace and bosses stand where they really are, on their floor;
  the land's markers step aside. Leaving the dungeon brings the land map
  back. To look at a dungeon from outside, click its entrance (its items'
  mark or its map symbol, or one of its graces, bosses or items): "Map of
  this dungeon". Spoiler-free mode hides names on the plan as on the land.
  A way the game opens by its own script (a raising statue, a
  collapsing floor, a jump) is not on the plan: the ground beyond it
  shows, but no mark leads there.
- **Spiritsprings on the map:** every spiritspring is marked with a
  small swirl on its map (the game's own map has no symbol for them), a
  paler dashed one where a stone cairn seals it. Click one: it says how
  high the ground above lies and near which place, whether the spring
  takes you up, down or both, that it needs Torrent (he is thrown up by
  the wind, and only on him is the fall into it safe) and, for a sealed
  one, that its cairn must be broken first; **Go here** and **Add to
  route** as for any place. Spoiler-free mode keeps the marks and leaves
  out the name of a place you have not discovered. Switch them in the
  Layers box (**Spiritsprings**, on at first). They come with the walking
  paths, so they appear once those are built.
- **Markers tab:** "Add markers" and click the map; give them a label,
  colour and note. They belong to the map they were put on.
- **Items tab:** the items of the map shown, each with the game's own
  icon in a small frame in its category's colour; at low zoom the ones
  close together become one mark with their number and, nearer, the icons
  of its most common categories. Items in caves, catacombs and other small
  dungeons are counted at the dungeon's entrance ("2/7": 2 of 7 picked
  up), and stand at their real spots on the dungeon's floor plan. Click an item for its icon, name, the game's own summary and
  description, where it comes from (chest, corpse, ground, an enemy's
  one-time drop, the boss whose reward it is, an NPC's gift, a map
  fragment) and whether you picked it up, with a link to its page on the
  Elden Ring wiki (eldenring.wiki.gg; English only), "Go here" and "Add
  to route".
  - **The item's facts** are in small boxes under its picture, read from
    your running game's own tables and named in the game's words (your
    game's language) where its menus have them:
    weapons and shields show their type, attack power per damage type,
    critical, attribute scaling (the letters), the attributes required,
    weight, what they are upgraded with and how far (smithing stones to
    +25, somber ones to +10), passive effects and their skill with its FP
    cost and the game's text (and whether an Ash of War can replace it);
    shields also what they block and their guard boost. Armour shows its
    damage negation, resistances, weight and poise; talismans their
    weight under the game's effect line; sorceries and incantations FP
    and stamina cost, slots and requirements; spirit ashes their FP or HP
    cost; Ashes of War the affinity they give, what they fit on and
    their skill; consumables whether they are used up, how many you can
    hold and store, what they are crafted from; materials where the game
    says they are found and what they are crafted into. The numbers are
    the item's as it lies there (an upgraded weapon says "+3"), without
    your character's attributes. Long texts are folded: "more" opens
    them.
  - The items inside a dungeon are a list at its entrance: click one for
    the same full details, and "‹" at the top to go back to the list.
  Boss rewards have a gold ring, map fragments a teal one; a boss's reward
  is shown where the boss stands, an NPC's gift where the NPC gives it.
  Items you picked up are faded. The item list is built from your game
  files after the maps, in a few seconds, and the icons after it, in about
  two more; until they are there, and if your game's files cannot be read
  for them, every item is a dot in its category's colour.
  - **Search** by item, boss or NPC name looks on all maps and in every
    category, hidden or not. The results are a list with icon, name,
    category, map and a tick for what you have, not picked up first;
    click one to go to the item on its map and open it. Places whose
    name matches (graces, dungeons, bosses, landmarks) are listed after
    the items with their map symbol; a click shows the place. Merchants
    whose name matches, and every merchant that sells a matching item
    (with the price), are listed last.
  - **Hide picked up**, next to the search, takes the items you have off
    the map.
  - **Categories:** 27 of them in five groups that fold (equipment; magic
    and spirits; keys and progress; upgrades; materials and consumables),
    each with an icon and "picked up / on this map". Untick one to take
    it off the map; "show" and "hide" do so for a group, "show all" and
    "hide all" for everything. Crafting materials, arrows and bolts
    and multiplayer items are hidden at first. The choice is saved
    in `config.toml` (`[items] hidden`), so your phone shows the same.
    The source filter (treasures, enemy drops, boss rewards, NPC gifts,
    map fragments) and the counts per map work as before.
  - **Spoiler-free** (off at first): items not picked up yet all look alike
    (a "?" without icon or ring) and their names and descriptions, and the
    names of their bosses and NPCs, are hidden; the markers and counts
    stay, and search finds only the items you have.
  - **Merchants:** every merchant has a marker (a bag in a gold ring)
    where its character stands: Kalé, the Nomadic, Isolated and Hermit
    Merchants, the Twin Maiden Husks, Enia, Hewg, the sorcery and
    incantation teachers, the dragon communion altars, the Realm of
    Shadow's. Click one for its stock, read from the game's shop rows:
    each ware with its icon, the price (runes, or what it is traded for:
    a remembrance, dragon hearts, Lost Ashes of War), how many are in
    stock and a tick once it is sold out. The Twin Maiden Husks list their own
    stock and one folded stock per bell bearing, with whether you handed
    it in. A ware opens the item's full details (the same boxes as an
    item on the map), with the way back. A character that moves with its
    quest (Patches, Corhyn, Gostoc) has a marker at each place it can
    stand. The tab lists the merchants of the map shown with the place
    near each; "Show merchants on the map" takes them off. In
    spoiler-free mode a merchant keeps its marker and loses its name and
    wares until your save shows you dealt with it (something is sold out
    there, or its bell bearing is handed in); wares the game adds later
    and stocks behind a bell bearing you have not handed in stay hidden.
    Not listed: the tailoring menus (altering garments) and what you can
    sell.
  - **Legacy dungeons and other areas:** the tab counts the items of each
    area with a layout of its own on the map shown (Stormveil Castle,
    Raya Lucaria, Leyndell, the Haligtree, Volcano Manor, Farum Azula,
    the Realm of Shadow's, the underground's regions, the divine towers:
    "picked up / all", as the filters count). Click one for its items by
    category, each row opening the item's details where it lies. The
    same list is in the legacy dungeon's own popup (Places).
  - **Quest rewards without a place:** most rewards an NPC gives after a
    talk are placed where that NPC stands: the game's talk scripts and
    events tell which character sets the flag a reward waits for, and
    what a talk hands out itself (if the character moves with its quest,
    at each place it can stand). A few are left whose place the game
    files do not lead to (a boss that is in no map layout, a place on no
    map). They have no marker; the tab lists them under the map whose
    events give them (a few under no map), ticked when picked up, and
    they count like the rest. Spoiler-free mode hides their names too.
  - Picked up is what your character's save says, read live from the game:
    load another character and the map shows theirs. In New Game+ the game
    puts the items back and clears their marks, so the map counts the new
    journey from zero (as far as we know; tell us if a picked-up mark
    stays).
  - Three goods the game's lots still name but the game no longer has
    (no item row, no name) are left out.
    Mods are followed: what a spot gives, the names and texts and the
    items a mod moves or adds in the world (see [Mods](#mods)).
- **Places tab:** the places of the map shown, each with the game's own
  map symbol: Sites of Grace, bosses, legacy dungeons, catacombs, caves,
  tunnels, hero's graves, gaols, forges, evergaols, divine towers,
  colosseums, castles and forts, churches, ruins, villages, shacks, towers
  and rises, minor Erdtrees, lifts and other passages, the Realm of
  Shadow's Miquella's Crosses, the statues that point to a catacomb, and
  other landmarks. The places and their names (in your game's language)
  are read from your game files after the item list; the symbols are cut
  from the game's own menu pictures on your PC, in a few seconds. Nothing
  of them is part of the download.
  - A place you have not discovered yet is drawn grey; a Site of Grace
    you have lit, a boss you have defeated and a place the game's map
    shows you are drawn in colour. This is what your character's save
    says, read live from the game: touch a grace and its symbol lights up
    on the page.
  - Click a place for its symbol, name, kind, the region it lies in
    (as the game's map names it) and its state, "Go here" and "Add to
    route" (a route to a Site of Grace is one click). A dungeon's boss
    stands at the dungeon's entrance on the map. A place that is a
    waypoint already shows its own popup with "Waypoint 2 of your route"
    and the waypoint's buttons (Earlier, Later, Remove, In the list);
    Go here then makes that waypoint the next one.
  - **Travel here:** a Site of Grace you have lit also has "Travel here".
    Press it, then press again to confirm, and the game travels your
    character to that grace as if you had chosen it on the game's own
    map: the same fade, the same loading screen, the same save. The
    rules are the game's: the grace must be lit, and the button is
    disabled, with the reason, where the game's map would not let you
    travel (places and moments where the game allows none, multiplayer,
    after a trap chest until you rest), in the game's own words. The page is stricter than the game in a few things: it does
    not travel in co-op or any other session (Seamless Co-op included),
    while a menu, a dialogue or a cutscene is open in the game (the
    game's map may stay open, and resting at a grace is fine: you arrive
    standing, as from the grace's own map), while you are dead, and
    while an enemy's or a boss's health bar is on the screen (the game
    does not let you open its map while enemies fight you; the page goes
    by the health bar). Phones and tablets you paired can travel too. If
    you prefer the game's map, switch "Show “Travel here” on lit Sites
    of Grace" off on the Places tab. On a game version the mod does not
    know, the button is not shown.
  - On a phone the details open as a sheet over the map, from under
    Follow and Layers to the bottom of the screen (the drawer closes, the
    map's buttons step aside until it closes); the round × at its top
    right (or a tap on the map) closes it.
  - **A dungeon's popup** lists what is inside: its items (the categories
    the Items tab shows; picked up or not), its bosses (defeated or not)
    and its Sites of Grace (lit or not), each with a count. Every row
    opens that item's, boss's or grace's own details, with the way back.
    A legacy dungeon lists its items by category (they also lie on the
    map), then the bosses and graces of its region.
  - **A boss's popup** shows its health in the first playthrough, what
    it is weak to, resists and is immune to in plain words ("Weak to
    slash. Resists holy. Immune to sleep and madness."), with the
    numbers under "more", its rewards with their icons, and a link to
    its page on the Elden Ring wiki (English only). The game has no
    picture of a boss: the popup shows its remembrance's icon for the
    great bosses, the spirit ashes of its kind or an item named after
    it where the game has one, otherwise its reward's, and says which.
    Where a text of the game tells of the boss (its remembrance, a
    reward, spirit ashes of its kind, an item named after it, another
    item's description), that text is shown with the item it is from;
    31 bosses have none.
  - **A fight of several health bars** lists each: every phase (Rennala's
    two forms, Radagon and the Elden Beast, Messmer, Radahn in the Realm
    of Shadow) and every member of a duo or group (the Godskin Duo, the
    Valiant Gargoyles, Fia's champions, the Crucible Knight pairs) with
    its own name, health, weaknesses and resistances, read from the
    boss's event scripts and the characters' rows. A new name on the
    same character (Malenia, Goddess of Rot; Hoarah Loux) is listed
    without repeating its numbers. The search finds a boss by any name
    of its fight. A phase the game shows no new health bar for (Mohg's,
    Godrick's) has the same numbers and is not listed.
  - The tab has the kinds with their symbol and counts (discovered / all
    on the map shown), "Show all" and "Hide all", "Hide discovered", the
    counts per map, and a search by name over all three maps: click a
    result to jump to the place.
  - Zoomed out, only the larger kinds are drawn (legacy dungeons first,
    then graces, bosses and dungeons, then the rest), as on the game's
    own map.
  - **Spoiler-free** (off at first; the Items tab's switch counts too):
    places not discovered and bosses not defeated keep their symbol but
    their name is hidden, in the popup, the search and the route; so are
    a boss's picture, numbers and text, and the names, pictures and
    facts of items not picked up, also in a dungeon's list.
  - Bosses are the ones the item list knows by their reward (see above).
    Places in a part of the world the game ties to its map only from the
    other side (the Chapel of Anticipation, the Stone Platform, the
    Ancestor Spirits' grounds) are shown where the game's own map puts
    the player there. If a game version's symbols are not
    understood, the places are drawn as plain coloured shapes.
- **Quests tab:** a quest tracker. Every questline of the base game and
  Shadow of the Erdtree (Ranni, Blaidd, Millicent, Fia, Sellen, Alexander,
  the Volcano Manor, Leda's company and the others: 51 in all) with its
  NPC, its state (not met, in progress at step n, done, failed) and the
  current step. It follows your save as you play: nothing to tick off.
  - **Where the NPCs are now:** each NPC standing in the world is a round
    mark with a figure on the map (switch them with **Show quest NPCs on
    the map** or the Layers box's **Quest NPCs**). Click one for its
    state, its place, the next step, **Go here** and **Add to route**. An
    NPC in a dungeon is shown at the dungeon's entrance, one in the
    Roundtable Hold at the hold's mark on the map.
  - **The steps:** click a questline for its steps, in order: the done
    ones ticked, the next one highlighted with **Go here** (the place's
    height comes along, so the walking path leads to the right floor) and
    **Show on map**. Optional steps and points of no return (a choice that
    ends another quest, a boss that closes a step) are marked, the
    outcomes are listed below, and **More on the wiki** opens the NPC's
    page on eldenring.wiki.gg.
  - **Rewards:** under each questline a **Rewards** row shows what doing
    it gives, with the items' icons and names: the NPC's gifts, what a
    step or an outcome gives, what lies on the NPC's body if it dies,
    shop stock the line unlocks, and bell bearings (with how many wares
    each opens at the Twin Maiden Husks). An opened questline groups them
    by step and by outcome; an outcome's rewards are marked **Locked by**
    the other outcomes, and once one is reached the others' rewards are
    struck out. What you have picked up is ticked (a ware: once sold
    out); a click opens the item's details, with the way back to the
    questline. The rewards come from your game's item list; which step
    gives each is read from the steps' flags and texts, with a short list
    of our own where the game data cannot tell.
  - **Spoiler-free** (the tab's switch, or the one of the Items or Places
    tab): only NPCs you have met are listed and drawn, with their place
    and the steps up to the next one; later steps, outcomes and NPCs not
    met stay hidden. Of the rewards only those of the steps reached (and
    those picked up) are named; the others are counted ("3 more
    rewards").
  - Where the NPCs stand and the flags behind every step are read from
    your game files (the map layouts and event scripts) and your save;
    the order and the wording of the steps are Wayfarer’s Codex’s own. A
    step whose flag we are not sure of says so: it may tick a little early
    or late. A few characters whose script cannot be followed have no
    mark. The step texts are English; the
    names of NPCs, items and places in them are your game's.
- **Guide tab:** the way to the next waypoint shown inside the game (see
  below): on or off, the style (drawn guide, grace light or both), the
  grace light as a flow or as a line and how bright it is, which parts of
  the drawn guide, its colour,
  and for which walks a Site of Grace is suggested for fast travel.
- **Co-op partners (Seamless Co-op; experimental):** in the **Position**
  tab. It is new and has hardly been tried with real partners yet, so it is
  off until you switch on **Share with partners in my session**. When a
  partner in your session has this mod too (0.5.9 or newer) and has
  switched it on as well, you see each other on the map, each partner in a
  colour of their own:
  - their position with name and the way they look, and in the list their
    level and health;
  - the route they follow, the way to their next waypoint, and their trail
    (everything their logbook has recorded for that character);
  - **Layers** has **Partners**, **Partners’ routes** and **Partners’
    trails**, each of them can be switched off;
  - **Copy to my routes** makes a copy of their route among yours.

  **Follow one route together:** switch it on, and once your partner has
  done so too, you both have a route **Together with …**. Whoever switched
  it on first brings what is left of the route they follow. From then on
  each of you adds, moves, renames and removes waypoints as in any other
  route, and it is changed for both. The page tells you what your partner
  changed, with **Undo**. Each of you is guided your own way and ticks off
  your own waypoints; a “✓ name” shows what the other has reached. Your own
  routes are never touched. It is remembered for this partner. Deleting the
  route ends it on your side only.

  **What is sent, and to whom:** name, level, health, position, trail and
  route, from game to game through Steam, only to partners in your session
  who have the mod. Invaders and anyone the mod is not sure about get
  nothing. While **Share with partners in my session** is off, nothing is
  sent, and you don’t see them either.
- **Position tab:** the raw position values, and the explored map's
  settings (see above).
- **Follow** keeps the map centred on you (and brings you back to your own
  map); **Block grid** (in the Layers box) shows the game's map blocks.

## With a controller

The page works with a controller and with the arrow keys alone, so it can
be used in Steam's overlay browser while the game runs: open the overlay
(Shift+Tab or the Steam button), its web browser, and
`http://localhost:47811`. A bar at the bottom names the buttons for where
you are; it shows only while a controller or the arrow keys are in use.

| Controller | Keys | What it does |
|---|---|---|
| D-pad, left stick | arrows | Move to the nearest control that way; on the map, pan it |
| ✕ / A | Enter | Press; on the map, open what is under the cross |
| ○ / B | Escape | Back: close a list, dialog or popup, then the panel, then the logbook |
| □ / X | Space (on the map) | "Go here" for what is under the cross; in Select many, everything in view |
| △ / Y | | Between the map and the panel |
| right stick | | Pan the map; in the logbook or a long popup, scroll |
| hold △ / Y + stick | PgUp, PgDn (on the map) | Zoom |
| L1 R1 / LB RB | | The sidebar's tabs; in the logbook, its sections |
| L2 R2 / LT RT | | Overworld, Underground, Realm of Shadow |
| Options / Menu | | The logbook |
| Create / View | | Split view (windows of 1000 px and wider) |
| L3 | | Follow me: your map, centred on you |
| R3 | | Best order for the route you follow, from where you are (Undo is under the route) |

With the keys, go from the panel to the map with the right arrow. Drop-down
lists and the guide's colour open as a list on the page. To type in a
field, select it and open Steam's on-screen keyboard. The button names
follow the controller; if Steam presents yours as another kind, the
button at the bar's right end switches them. The Position tab says what
the browser sees of the controller, and has a switch to turn controller
support off. The page only answers a controller while it has the focus, so
a browser beside the game is left alone while you play.

## Report a problem

If a path leads somewhere it should not, open the Route tab there and then
and press "Report a problem" at its end. The page saves a text file with
where you are, the next waypoint, the path and the log of this session,
and says where the file is. User names in folders, addresses, device names
and Steam ids are taken out; "What the file says" shows all of it. Nothing
is sent by the mod: "Open the form on GitHub" opens the project's form with
the version and the place filled in, and you attach the file there. The
newest 20 reports are kept in `wayfarers_codex/reports`. Phones and tablets
do not show the button, as the log is on the PC.

## Share a walk

The logbook records where you walk with heights, the doors you open, the
lifts you ride and the ways the mod suggested. That shows where a route is
wrong or missing. To help, open the logbook on the PC the game runs on, go
to **Settings** and press **Share a walk…**: pick how much, look at what the
file says, save it, and add it to the form on GitHub. Your character's name,
your save and your Steam account are not in it, and nothing is sent by
itself. "Record heights, doors, lifts and suggested ways" switches the
recording off.

## Check for updates

When the game starts, the page asks GitHub for the number of the newest
version. If there is a newer one, "Update available" shows beside the
version at the top and opens its page with the changes and the download.
Nothing is downloaded or installed by itself: close the game and replace
`wayfarers_codex.dll`, as always.

At the end of the Route tab, "Check for updates" asks right away, and
"Check when the game starts" switches the check off (each browser keeps
its own choice). The mod in the game does not ask by itself: your browser does,
and GitHub sees what it sees of any visitor (your internet address and
browser), nothing about your game.

## In the game: the guide

While you follow a route, the game shows the way to the next waypoint, on
your screen only. It shows wherever a way is known, also in caves and
catacombs, and leads to the lift or gate when the waypoint is on another
map. It hides in loading screens and boss fights. The Guide tab switches it on or
off and chooses its style; a change shows in the game at once.

**Notices in the game** is on by default under **Guide**. During solo play,
the game's announcement banner says once when you can fast travel to a
Site of Grace on your way to the next stop, and nothing else. Notices are
at least 10 seconds apart. The bar above the map keeps the full directions.

**Drawn guide:** arrows on the ground a few metres ahead, and a trail of
short dashes, laid on the ground. The arrows and the trail follow the
walking path to the waypoint (see "Walking path" above). Where there is
none, the game shows nothing; the bar over the map and the Guide tab say
what to do. A path that ends
short of the waypoint is followed as far as it goes, no farther. It
is drawn with the game's own debug renderer and looks like simple lines
and shapes rather than game art. The Guide tab picks its parts and its
colour.

The tall light pillars of earlier versions are gone, in every style. An old
`pillar` line under `[guide]` in `config.toml` does nothing and can stay.

**Path shown ahead** sets how much of the path you see in the game.
Choose 5, 10, 20, 30, 40, 60, 80, 150, 300 or 500 m. **Style default** is
300 m for Flow and 60 m for Line and drawn dashes; more than
80 m is for Flow only, and its lights stand further apart in the distance.
The setting is saved under
`[guide]` as `path_ahead_m` in `config.toml`. A missing value or 0
keeps the style defaults. At short distances the lights can stand
closer together so you still see the way.

**Where the light goes.** It shows the way as far as **Path shown ahead**
says, also beyond a drop, a jump, a ladder or a lift. As a flow it is one
line without a break: it rises before a climb, bends over an edge and down
to where you land, goes over a jump, and up or down a ladder or a lift
shaft. Corners are round, and where a slope or a wall is inside the line
swings out instead of cutting them. The other
shapes end at the edge and go on where you land. No arrows or
crosses stand in the way; the bar over the map says what to do
there. It also stays on beside a fast travel suggestion and while a menu is
open. It ends at a door or gate that is still shut (or at the lever that
opens it) and where no way is known, and it is off during a boss fight.

**Grace light (the default; experimental):** follow a golden line along
the path, in the game's own light. On a game version where the mod cannot
find the game's light, the drawn guide is shown instead. Along the
walking path stands a point of gold every 3 m, the glow the game shows
for an item to pick up; their light runs together into one golden band
on the ground. The line follows the path through every bend and over
slopes and stairs, from where you stand as far as **Path shown ahead** says, to the
waypoint and on from waypoint to waypoint of the route: past the
waypoint it follows the walking path of the route's next leg (and the
ones after it), as the page draws them, once you are within 500 m of the
waypoint; at a leg without a walking path, or one whose waypoints lie
more than 3 km apart, the line ends. Without a walking path to the next
waypoint there is no grace light at all, and the bar over the map says "no walking path: find your own
way". Close around you the lights dip under the ground, so you walk in a
small gap of the line and not in its glare; behind you they stay for
about 25 m. Lights ahead come up out of the ground over two seconds and
those left behind sink the same way, so nothing appears or disappears
with a pop, on foot or on horseback. A waypoint counts as reached within
the route's radius (30 m by default), before you stand on it: the line
then stays as it was laid, on to the waypoint's place and round it along
the leg to the next one, and its lights stand on, until you have passed
that place (within a few metres of it, beyond it, or clearly on the way
on); the map's walking path does the same. When the next waypoint
changes in another way (skipped, or chosen with Go here), lights behind
you stay for their 25 m as usual and those that are no longer on the way
sink where they stand, over the same two seconds. It marks the way, not
the waypoint. The lights are the game's effect,
started by Wayfarer’s Codex in your game only (nothing is sent to other
players), and all of them are removed in loading screens and boss fights, when
you warp or die, and when the route or the style changes (another route,
not the next waypoint of the same one).

What the grace light is drawn as, you choose on the Guide tab:

- **Flow (the default):** golden light that runs along the way ahead of
  you, from a few steps in front of you to 300 m on by default, and leaves the
  ribbons and sparkles of a Site of Grace's guidance behind it: one
  glittering line that moves the way you should go. Far ahead the lights
  run faster and further apart. Subtle has fewer of them on the same way.
- **Line:** points of gold every few metres whose light runs together
  into one band on the ground (the default until 0.4.2).

The Rays of 0.5.9 and before are gone: whoever chose them gets Flow.

And how bright it is:

- **Brighter by day (the default):** clear while it is day in the game,
  subtle at night. It follows the game's clock and changes over dawn
  (05:30 to 06:30) and dusk (18:00 to 19:00), little by little.
- **Clear:** more lights, closer together: one every 8 m in Flow, every
  3 m in Line.
- **Subtle:** fewer lights: one every 11 m in Flow, every 6 m in Line,
  gentle by day.

**Grace light height** sets how high the light starts above the ground.
Choose **0.2, 0.5, 0.8 or 1.2 m** on the Guide tab. The default is **1.2 m**,
including after an update. A lower setting can help if nearby lights
block your view. The change takes effect while you play. The light follows steps more evenly and dips under low ceilings.

**Both:** the drawn guide with the golden light along it.

The grace light can be chosen only when the game's effect functions were
found in your game version; otherwise, and if it ever fails while you
play, the Guide tab says why and the drawn guide is shown. How it works
is in `docs/grace-mist-research.md`.

**Fast travel, then this way:** whenever travelling to a Site of Grace you
have discovered and walking on from it is shorter than walking from where
you are, the bar over the map says "Fast travel to <grace> (120 m from
it)", the map marks that grace and the game's banner says it once. The
travel itself counts as 100 m of walking (about 8 seconds from opening the
map to walking again), as it does for "Best order". The grace may be on
another map: for a part of the underground it can be one on the surface,
beside the lift that goes down there. A door still shut counts the same
on your own way and on the one from the grace. The way on foot stays
lit beside the suggestion. With a distance in "Suggest fast travel from" on the Guide tab, only walks longer
than that get the suggestion; empty, the default, means any. (Until 0.5.7
the default was 600 m; a 600 from then counts as not chosen, any other
distance stays.) Which graces you have
discovered is read from the game as you play; their names come from the
game's text in your language (read after the item list; until then the
bar shows the grace's number).

## Mods

The item list, the places and the popups show the game **as you run it**,
also with mods that change items:

| What | Where it is read | Mods followed |
|---|---|---|
| What a spot gives, item numbers, map points | the running game's parameters | regulation mods, item randomisers, overhauls |
| Names, descriptions, place names | the running game's own texts | any mod's texts and new items' names, however they are loaded |
| Where items lie (map layouts), boss and NPC rewards (event scripts) | the mods' files, then the game's archives | mods loaded as loose files by me3 or Mod Engine 2 |
| Item icons, map symbols | the mods' menu files, then the game's archives | the same |

- The mods' files are found through the mod loader that started the game:
  the package folders of your **me3** profile (`[[packages]]`), or the
  `mods` folders of **Mod Engine 2**'s `config_eldenring.toml`. A mod's
  file wins over the game's, and between mods the one the loader itself
  would take. Files a mod puts straight into the game folder, or loads in
  a way of its own, are not seen (the texts and parameters are, since they
  come from the running game).
- **A partial or older mod file is completed from the game's.** A mod
  made for an earlier game version (a button-prompt mod with the menu's
  picture layouts, say) lacks the entries of newer items. Every icon or
  map symbol the mod's menu files do not have is cut from the game's own
  files, and every name or text a mod's text file lacks comes from the
  game's text files. Wherever the mod has its own version, the mod's
  version is used, so a mod that repaints icons still shows. A mod that
  brings only the layouts, without pictures of its own, does not move
  item icons or map symbols: an older copy would point them at pictures
  the game has since moved (on game 2.7.2.0 the DLC icons were repacked).
  The log says how many pictures came from the mods and how many from
  the game.
- The lists are rebuilt by themselves when the mods change (another
  profile, a mod's update, a mod switched off): the first start after
  that takes a few seconds longer.
- Not followed: the **map pictures** and the **walking paths** are built
  from the game's own archives. A mod that redraws the world map or
  changes the terrain is shown with the unmodded map and paths.
- **Mods that change the shape of objects:** beside such an object the
  drops no longer count as checked. A route takes a way round if there is
  one; if not, it goes on over the drop and says that the step is not
  checked. Everywhere else nothing changes, and neither does it with a mod
  that only changes how objects look. The first start after the mod changed
  takes up to a minute longer until the routes are there.
- Switch: Items tab, **Follow mods**. Off reads the game's own files only
  (names from the text files in your Steam language), from the next start
  of the game on. Use it if a mod's files make the item list fail.

### With an overhaul (ELDEN RING Reforged, The Convergence, others)

Overhauls come with a launcher of their own, which starts the game through
a mod loader with the overhaul's files. Wayfarer’s Codex is one more DLL for
that loader, so it has to be named in the loader's configuration that the
launcher uses. We could not test the overhauls themselves (their downloads
need an account), only a mod package of our own, loaded the same way; the
steps below follow the loaders' rules.

- **An overhaul that uses me3** (current ELDEN RING Reforged): its folder
  holds a `.me3` profile that lists its package folder and DLLs. Make a
  copy of that profile next to it, add Wayfarer’s Codex to the copy and
  start the copy instead (`me3 launch -p <copy>.me3`, or double-click it
  on Windows):

  ```toml
  [[natives]]
  path = '<install folder>\wayfarers_codex.dll'
  ```

  (the full path of `wayfarers_codex.dll` in the folder you unpacked, such as
  `C:\Games\wayfarers-codex` or, on Linux,
  `<your home folder>/.local/share/wayfarers-codex`). The overhaul's own files stay as
  they are.
- **An overhaul that uses Mod Engine 2** (The Convergence, older ELDEN
  RING Reforged): its launcher (`launchmod_eldenring.bat` or the mod's own
  `.bat`) reads `config_eldenring.toml` next to it. Add the DLL to the
  list there, keeping what the list already has:

  ```toml
  [modengine]
  external_dlls = [ "<install folder>\\wayfarers_codex.dll" ]
  ```

  An update of the overhaul may replace that file; add the line again
  then.
- Wayfarer’s Codex works on the game version it was built for (see
  "Unsupported game version"). Overhauls keep to the current game version,
  so this is the same as without them.
- The page says in the Items tab how many mod folders it found. With 0 the
  loader's configuration was not found: the texts and parameters still
  follow the mod, the map layouts and icons are the game's own.

## Phones and tablets (LAN access)

Off by default: only this PC can open the map.

1. On the PC's page, open the **Devices** tab and tick "Phones and tablets
   on the home network".
2. Scan the QR code with the phone's camera (same Wi-Fi), or open the
   address shown and type the 6-digit code.
3. The phone shows the same map, routes and markers. It stays paired;
   remove it on the Devices tab when you no longer use it.

After 5 wrong codes, pairing pauses until you press "New code" on the PC.
The connection is plain HTTP: someone who can listen on your home network
could copy a paired device's access. Guest networks with client isolation,
VPN apps and "private DNS" on the phone can stop it from reaching the PC.

### Windows Defender Firewall

The first time you switch LAN access on, Windows asks whether **ELDEN
RING** (`eldenring.exe`, the program the mod runs in) may communicate on
networks. Allow it on **private networks** only, and make sure your home
network is set to private (Settings > Network & internet > your Wi-Fi or
Ethernet > Network profile type: Private). Public networks (cafés, hotels)
should stay blocked.

If you clicked Cancel, or the phone still cannot connect: Windows Security
> Firewall & network protection > Allow an app through firewall > Change
settings, find ELDEN RING (or eldenring.exe) and tick **Private**. Windows
may list it twice (once per rule it made); tick Private on both. The mod
never changes the firewall itself. Other security programs with their own
firewall need the same permission there.

### Firewall (Linux)

If the phone cannot connect at all, your PC's firewall probably blocks
TCP port **47811** from the home network. Opening it is your choice; for a
home network `192.168.1.0/24` (adjust to yours) it could be:

- **ufw:** `sudo ufw allow from 192.168.1.0/24 to any port 47811 proto tcp`
- **firewalld:** `sudo firewall-cmd --zone=home --add-port=47811/tcp` (add
  `--permanent` to keep it; make sure your Wi-Fi connection is in the
  `home` zone)
- **nftables:** add to your input chain
  `ip saddr 192.168.1.0/24 tcp dport 47811 accept`

Switch LAN access off when you do not need it; the mod then listens on
this PC only.

## The data folder

Next to the DLL: `wayfarers_codex` in the folder you unpacked, made by the
mod on its first start:

| File | What |
|---|---|
| `map/`, `map-underground/`, `map-dlc/` | The maps' tiles built from your game files (about 43, 14 and 19 MB; `map-dlc` only with Shadow of the Erdtree). Rebuilt by themselves after a game update. Never share them: they are made of the game's art. |
| `paths/` | The walking paths, built from your game's files after the maps and joined with the calculated ways that come with the mod (about 9 MB for the overworld and 4 MB for the Realm of Shadow, usually in a minute or two; with them `links.json`, the connections between the maps, and `springs.json`, the spiritsprings). Rebuilt by themselves after a game update. |
| `icons/` | The icons of the listed items, cut from your game's menu pictures after the item list (two sheets, 64 and 32 pixels an icon, about 11 MB, in about 2 seconds). Rebuilt by themselves after a game update. `icons/one/` holds the icons of other items the page showed (your equipment, for one), cut one at a time when first shown (a few KB each). Never share them: they are the game's art. |
| `routes/` | One file per route. |
| `markers.json` | Your markers. |
| `state.json` | The route you follow. |
| `config.toml` | Settings (`[lan] enabled`, `[coop] share = true` when you share with co-op partners, the item categories hidden on the map and `follow_mods = false` when mods are not followed under `[items]`, the guide's under `[guide]`, with `style = "drawn"`, `"grace"` or `"both"`, `brightness = "day"`, `"clear"` or `"subtle"`, and `height_m = 1.2`, `[explored] record = false` when the explored map is not recorded, and `[travel] button = false` when "Travel here" is hidden). |
| `explored/` | The explored map, one file per character (`slot<n>-<number>.json`: the save slot and a number made from the name; the name is inside, to show it), a few KB each. |
| `logbook/` | The logbook, one folder per character (named as the explored map's files): `events.jsonl` (what happened, a line each), `trail-<map>.bin` (where you went), `walk-<map>.bin` and `ways.jsonl` (the same with heights, and the ways the mod suggested), `totals.json` (the statistics) and `settings.json`. A whole playthrough stays a few MB. |
| `profile-mods/` | A copy of the mods you added to `wayfarers-codex.me3` and `wayfarers-codex-coop.me3` (their `[[packages]]` and `[[natives]]` entries), one text file for each profile, updated on every start. When a new release's zip has replaced a profile, the mod puts the entries back from here and the page asks for a restart. Edit the profile, not these files. Removed with the mod when you uninstall it. |
| `coop/` | The routes followed together with co-op partners, one file each. A partner’s Steam ID is not in it, only a number made from it. |
| `devices.json` | Paired phones and tablets (no passwords, only a fingerprint of each device's key). |
| `items.json` | The item list built from your game files, with names and descriptions in your game's language, and the merchants with their stock (about 1.9 MB). Rebuilt by itself after a game update, a language change or a change of the loaded mods. Do not share it: it is made of the game's data. |
| `details.json` | The facts in the popups (item numbers, skills, boss health and resistances), read from your running game, in your game's language (about 260 KB). Rebuilt by itself with the item list. Do not share it: it is made of the game's data. |
| `places.json` | The places built from your game files, in your game's language (about 120 KB). Rebuilt by itself with the item list. Do not share it: it is made of the game's data. |
| `quests.json` | The quest NPCs' places, the questlines' flags and their rewards, built from your game files after the places and the item list (about 230 KB, in about 10 seconds). Rebuilt by itself with the places or the item list. Do not share it: it is made of the game's data. |
| `symbols/` | The game's map symbols for the places, cut from your game files (about 1.5 MB). Rebuilt by themselves after a game update. Never share them: they are the game's art. |

The mod also writes `wayfarers_codex.log` next to the DLL. When it reaches
4 MB it becomes `wayfarers_codex.old.log` and a new one starts.
