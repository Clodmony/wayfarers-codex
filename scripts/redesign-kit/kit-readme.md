# Wayfarer’s Codex: the page, for a redesign

Wayfarer’s Codex is a mod for Elden Ring with a companion web page: a live map
of the game world that shows where the player is, the items and places of
the world, questlines, routes the player plans, and a logbook of the
playthrough. The mod serves the page from inside the game; players open it
in a browser on a second screen, a laptop or a phone beside the game.

This folder is the page as it is today, running on its own so it can be
redesigned: **open `index.html` in a browser** (Chrome, Edge, Firefox). No
server and no game are needed.

## What is the page, and what is only the demo

The page (redesign these):

| File | What it is |
| --- | --- |
| `index.html` | The whole layout: header, map, side panel with its tabs, the logbook view, dialogs |
| `style.css` | Colours (CSS variables in `:root`), type, header, panel, tabs, map controls, phone layout |
| `places.css`, `quests.css`, `details.css`, `merchants.css`, `logbook.css` | Each feature's own look |
| `app.js` | The map (Leaflet), the player's position, map tabs (overworld, underground, DLC) |
| `plan.js` | Routes and markers: the Route and Markers tabs, waypoints on the map |
| `items.js`, `details.js`, `merchants.js` | Items on the map and in the Items tab, their popups with the game's numbers and texts, merchants and their wares |
| `places.js` | Places (graces, caves, bosses...) on the map and the Places tab |
| `quests.js` | The Quests tab: questlines, their steps, rewards |
| `guide.js` | The Guide tab: settings for the in-game guide (a light the game shows to the next waypoint) |
| `devices.js` | The Devices tab: opening the page on a phone |
| `logbook.js`, `logbook-view.js` | The logbook: a full view over the map (character, totals, regions, bosses, kills, charts, timeline, settings) |
| `explored.js`, `paths.js`, `layers.js`, `tips.js`, `ui.js` | Explored areas, walking lines, the layers box, tips, small helpers |
| `vendor/leaflet.*` | The map library (Leaflet 1.9), not ours |

Only for the demo (leave these as they are):

| File | What it is |
| --- | --- |
| `demo-shim.js` | Stands in for the mod's server: answers the page's requests (`/api/...`) and replays a live event stream |
| `demo-data.js` | The recorded answers and events, with made-up progress |
| `map/`, `icons/`, `places/symbol/` | Map tiles, item icons and place symbols, cut from the game's files (for this redesign only: do not publish them) |

The page has no build step and no framework: plain HTML, CSS and
JavaScript, every element made with `el(...)` in the scripts (names and
texts always set as text, never as HTML). Keep it that way.

## What the demo shows

- A made-up character ("Demo Wayfarer") walks a small loop at the Church
  of Elleh in Limgrave and steps into a cave now and then (the status pill
  in the header changes; the dot turns pale while it is inside).
- One route ("Limgrave loop") with four waypoints, two markers.
- Items, merchants and places of central Limgrave, ten questlines, a
  logbook with three hours of made-up history.
- Changes work and last until the page is reloaded: make routes, add
  waypoints by clicking the map in the Route tab, tick them off, add
  markers, switch layers and settings.
- Only part of the game is in it: close up, the map has pictures only
  around Limgrave (the overworld as a whole, the underground and the DLC
  maps only zoomed out). Route lines are straight (the real page follows
  walking paths). The Devices tab cannot pair a phone.

## Who uses it, and how

- Players, during play: a glance at the map between fights, on a second
  screen or a phone (from 360 px wide). On phones the tools are a bar at
  the bottom of the screen, each opening a drawer over the map.
- Long sessions: dark theme, calm colours, the map first; nothing should
  blink or move unless the game changed.
- The game's own words: item and place names, descriptions and numbers
  come from the game's files, in the player's game language (English
  here). Lengths vary a lot.
- Spoiler-free mode (Items and Quests tabs): names and pictures of things
  not found yet are hidden. Any redesign needs a look for hidden entries.
- Keyboard and screen readers: tabs, dialogs and buttons are real
  buttons with labels; keep focus visible and the order sensible.

## Screenshots

`screenshots/` has the page as it looks today, at 1440 × 900 and on a
phone (390 px).
