# The grace's guiding light as our guide — research

2026-12-11. Question: can the golden light the
game draws at a Site of Grace (the Guidance of Grace rays, the glow around
the grace) be started, pointed, moved and removed by us, so it leads along
our route? Short answer: **yes for the rays**, shown working in the game;
an experimental option is built behind the hidden `mist_trail` setting.

**Later** the option became the "Grace light" guide style: the `mist_trail` setting, `mist_lights`,
`mist_step` and the `mist` test spike named below are replaced by the
`style` setting, `codex_core::grace`, `Guide::grace_step` and the `grace`
and `walk` test phases. What this document says about the effect itself
still holds.

**Later still** a light can be several
instances on the same line: they pulse in step and their light adds up,
which is what makes the rays visible by day. Two things below are
corrected there: instances in view do cost frame time from about 50
(section 4 measured 200 at one place, out of the way), and the ids that
exist near 6400 are listed with what they draw.

Everything below was found on the worldwide executable 2.7.2.0 under
Proton. Analysis output, tools and screenshots are in the scratch folder
(`mist/`), not in the repository. Addresses are given as offsets from the
executable's base, for this version only; the code finds the functions by
their bytes.

## 1. What draws the rays

- **An effect, id 6400**, one of the game's ordinary particle effects
  (FXR, which its data calls "sfx"). Not a bullet, not a special effect,
  not part of the grace's model.
- **Event scripts start it.** The common event `90005100` (62 starts in
  the block scripts; its variant `90005102` 7, and two block events of
  their own: 70 graces in all, of 363) does this for a grace:
  1. wait until the grace is lit (its flag) and a global flag is off;
  2. attach effect 6400 to dummy point 100 of an invisible dummy asset
     (`AEG099_090`) that the map layout places at the grace (instruction
     2006:4, "create asset-following effect": asset, dummy point, effect);
  3. set one of ten flags (the guidance line on the world map);
  4. when the destination's flag is set (the grace or boss the rays lead
     to), remove the effect again (2006:5) and clear the flag.
- **The direction is the dummy asset's rotation in the map layout**, set
  by hand per grace: the rays leave along the asset's yaw + 180°. At the
  Church of Elleh the asset's yaw is −170.3°, the rays go 9.7° east of
  north (seen in the screenshots: north-north-east, up the road); at The
  First Step 166.2°, the rays go 13.9° west of north, and the Church of
  Elleh lies 11.8° west of north from there. Nothing computes a
  direction at run time; there is no target position in the data.
- **No param names the effect.** All 194 params were searched for 6400
  as a number: the hits are other things (animation and flag numbers).
  `BonfireWarpParam.no_ignition_sfx_id` (6410 in 228 rows, 6411 in 157,
  none in 37; dummy point 100) is the small light of a grace that was not
  lit yet, not the guidance.
- Underneath, the event instruction and every other effect in the world
  go through the effect system (`CSSfx`): it makes an effect instance,
  which is placed with a 4x4 matrix (rows: right, up, forward, position)
  in the physics world's coordinates. An instance runs through the states
  0 waiting, 1 running, 2 ending, 3 finished (then the system drops it);
  flag bit 1 asks it to fade out, bit 2 ends it at once.

### How it was found

1. `BonfireWarpParam` rows read from the params (dumped in scratch by
   stage 11): only 6410/6411, with a dummy point number, so effects hang
   on dummy points of something at the grace.
2. The map layout of the Church of Elleh block: at each grace an
   `AEG099_090` dummy asset with an entity id, beside the grace itself (a
   character, `c1000`).
3. The block's event script (read with stage 11's reader): the asset's
   entity id is an argument of common event 90005100, whose instructions
   contain the effect id 6400 and dummy point 100.
4. The executable (read only, never changed): its code is protected in
   places (the handler of the event instruction jumps into obfuscated
   code), but the effect system is plain. From the run-time type names
   (`CSSfxImp`, `CSFD4SingleSfxIns`) to the instance's constructor, to
   the one function that makes an instance (offset `0xd98890`), to its
   public wrapper (`0xd92d60`, 16 callers). One caller (`0x60bb00`) is a
   small event object that makes an effect from an id, a position and a
   yaw: it shows the whole use: create, keep the counted handle, build
   the matrix, place (`0xd8c660`), and at the start check and stop the
   old one. No disassembler project was needed: a script over the
   function table (`.pdata`), relative-call search and capstone.

## 2. Starting, pointing, moving and removing it ourselves

Works, with three of the game's functions (`crates/codex-dll/src/fx.rs`):

| what | function (offset in 2.7.2.0) | arguments |
| --- | --- | --- |
| create | `0xd92d60` | effect system, out handle, &effect id, &group mask (`{8, 0}`, as the event code passes) |
| place / move | `0xd8c660` | handle, &matrix |
| release | `0x2a7e00` | handle (counted reference back) |
| fade out | flag bit 1 at instance `+0x14` | as the game's own stop helper does |

They are found by their code bytes at start-up (each must be there
exactly once; release has four identical copies, any will do); if one is
missing nothing is called and the page does not offer the option.

What was shown in the game (test runs, screenshots below):

- **Start at a position of our choosing:** yes. Effect 6400 made 8 m from
  the character, away from any grace, shows the same thin golden rays
  (`run2/guide_fx0_6400*.png`, `run1/guide_fx1_6400.png`). Every create
  call in the runs returned an instance (1, 20 and 200 at once).
- **Point it:** yes. The rays stream along the matrix's forward row, so a
  yaw (and a pitch: `run1/guide_fx2_6400.png`, rays rising at 30°) aims
  them anywhere. The rays are about 15 to 20 m long and pulse: they are
  not equally bright in every frame, which is how the game's own look.
- **Move it:** the place function can be called again on a live instance
  (the trail does so when the ground height under a light changes or the
  game moves its coordinate origin). Rays already in the air stay where
  they were emitted; new ones come from the new place.
- **Remove it:** yes, in two steps. The fade flag stops new rays and the
  ones in the air are gone within about 5 s, but the instance stays in
  state 1 (seen 3 s and 6 s after the stop): a faded guidance effect does
  not finish by itself. The end flag finishes it (state 3 within 3 s, the
  system's list no longer holds it), after which our reference is given
  back. `fx::Effect` does this: `stop()` to fade, drop to end and release;
  the trail fades a light for 7 s, then drops it.
- **The grace's glow and haze:** the same calls work for them, with less
  use. An effect census at the Church of Elleh (the system's instance
  lists, read in the test) shows at a lit grace: 6400 (rays, twice: Elleh
  has two guidance assets), 6410 (three: the unlit-grace light rows of
  graces in range), and 6100 and 6102, which no event script or param row
  of the grace names: most likely the grace character's own model effects
  (the standing glow and the ground haze). That is an inference from the
  census, not shown by spawning them.
  6410 and 6411 spawn through our calls too, but what they draw away from
  a grace is a faint small glimmer that the screenshots hardly show
  (`run2/guide_fx2_6410*.png`, `run3/guide_fx1_6410*.png`); stage 9's
  "nothing visible" was this, not a failed spawn. 6100 to 6102 were
  spawned once each in run 1 with no clear picture. None of them carries
  direction, so the rays are the part worth reusing; the glow could mark
  the waypoint itself in a later step.

Coordinates: the matrix position is in the same physics-world coordinates
as the debug drawing (`EzDraw`), so the trail uses the guide's existing
conversion from map position to drawing position.

## 3. Local or sent to other players

**Local, as far as the code path shows.** The create wrapper, the factory
behind it, the instance constructor and the place function were read in
full: they allocate, fill the instance, link it into the effect system's
list and hand it to the particle runtime. None of them calls into the
session or network code, and an instance has no network id. The game's own
guidance is not sent either: each player's game runs the event script and
makes its own effect from its own flags. An effect we make exists only in
our process.

Checked: the code path above, by reading; single-player runs. **Not
checked:** a second player in an online or Seamless Co-op session (the
test setup has one game; `run-test.sh` cannot combine `ERSC=1` with the
guide phases yet). Seamless Co-op does not need to know about the effect
for the claim to hold, but a run with it loaded and the trail on is the
missing proof that nothing in it reacts badly.

## 4. Cost

Frame time measured in the frame task over 6 s phases, at 60 fps (frame
cap), run 2:

| phase | mean | longest |
| --- | --- | --- |
| nothing of ours | 16.66 to 16.68 ms | 19.9 to 22.2 ms |
| 1 effect | 16.67 ms | 20.2 ms |
| 20 effects at one place | 16.67 ms | 20.4 ms |
| 200 effects at one place | 16.67 ms | 22.1 ms |
| trail (5 to 8 lights) | 16.67 to 16.70 ms | 19.5 to 29.4 ms |

No measurable cost up to 200 instances; all 200 were made (the system did
not refuse any) and all ended and were freed afterwards. The cap hides
small costs (the GPU side is not measured), and 200 at one spot is not
200 spread over the view. The trail uses at most 8 at a time plus those
fading. Creating a light is one allocation of about 1.2 kB for the
instance and 176 bytes for its place; the one 29 ms frame in the first
trail phase is the frame the lights were made in together with the path
search.

## 5. Recommendation

**Build it: the rays as an optional layer of the guide, beside the pillar
and arrows, not instead of them.** The effect is the game's own art, costs
nothing measurable, is local and can be removed cleanly. But on its own it
is too quiet to navigate by: the rays are thin, pulse, are hard to see in
bright daylight or from behind (looking along them), and say "this way"
rather than "here is the path". The pillar still has to mark the waypoint.

What is in this branch (experimental, off by default, hidden on the page
unless the functions were found):

- `crates/codex-dll/src/fx.rs`: the three functions by pattern, `Effect`
  (spawn, place, stop, end on drop), the instance census for tests.
- `codex_core::guide::mist_lights`: lights every 10 m along
  `GuideTarget.path` (or the straight line) for the next 76 m, at fixed
  distances from the waypoint so they stand still while the player walks,
  1.5 m beside the way on alternating sides (rays seen from the side show
  their length), each aimed along the way.
- `Guide::mist_step` in the DLL: every 10 frames, under the guide's
  `catch_unwind`; makes, re-places and fades lights; all are removed when
  the route, the waypoint, the map or the setting changes, in menus the
  guide hides in, and on a loading screen.
- Page: the "Golden rays along the way" box on the Guide tab (the
  existing `mist_trail` setting).

Next steps, in order:

1. Look at it while walking (a scripted walk along a path with
   screenshots every few metres, at day and night): tune spacing, side
   offset, height and a slight upward pitch; decide whether lights should
   stand denser near the player.
2. A co-op run: let `run-test.sh` combine `ERSC=1` with the guide phases
   and run the `mist` spike there; a second player if the owner can
   provide one.
3. Mark the waypoint with the grace's own glow (6100/6102) instead of or
   inside the debug pillar: needs a clear picture of each id first (spawn
   them at night, close to the camera).
4. Then show the option without "experimental".

Risks: the functions are found by code bytes, checked for 2.7.2.0; a
game update that changes them turns the option off (nothing is called
unless all three were found), it cannot crash. The instance offsets used
(`+0x10` state, `+0x14` flags) are from the same version and sit behind
the version gate.

## 6. A line instead of rays (stage 16)

The owner's verdict on the rays: "just duplicated, and they reach from
the sky to the ground". Wanted: one golden line near the ground along
the walking path, to follow like a route. What was tried, each in the
game with screenshots by day and night (Stormhill, 2.7.2.0):

| tried | what it looks like | verdict |
| --- | --- | --- |
| 6400 laid flat (pitch 0, -5, -15), one and a chain of six every 5 m | each a streak of 6 to 8 m that rises about 15 degrees from its start and pulses; a chain is a row of slanted, blinking dashes | no line |
| 6401 laid flat, the same | the same streak, fainter | no line |
| 6400, 6401 moved every frame along a straight line ("runners") | one thin continuous thread across 30 m: looked like the answer | only on a straight: see next |
| the same round a circle, and along a real path | the light is a ray that flies on along the effect's forward axis and rises: on a bend the streaks leave the path, on a walk they hang 5 to 10 m up in the air | no |
| 6411 moved at 30 m/s (3 to 12 runners) | a ribbon of golden sparkles on the ground that follows the path; pretty at night, faint at noon | runner-up; costs frame time (16.99 to 17.08 ms with 6 runners against 16.67, 17.83 ms with 12) |
| 6410 standing every 1.5 m, and moved | a field of sparkles, a dotted row when standing | too faint, no line |
| 302713 standing and moved | parallel slanted streaks | no |
| 302712, 6110, 6500 standing every 1.5 to 3 m | pale yellow-green or pale lights | faint, wrong colour |
| 302031, 302132, 300732 | a white floodlight; clouds of fire | no |
| 6100 to 6103, 6200, 6300, 6420, 6421, 300, 7001, 7101 | nothing to see standing alone | no |
| **7000 standing every 3 m** | **the glow of an item to pick up: a point of gold with a soft golden light on the ground around it. In a row the points are a dotted golden line and the light one band that follows every bend, by day and at night** | **chosen** |
| 7000 every 2 m, 5 m, 6 m | 2 m no better than 3 m; 5 to 6 m pools of light with darker ground between | 6 m is the subtle look |
| 7000 with 6411 runners over it | the band with sparkles flowing along it | good, but the runners' frame time |

Facts about 7000 found on the way:

- It is a looping effect (state 1 until ended), a visible point of gold
  with a point light. Its light reaches about 6 m and lights grass,
  rock, the character and anything else near it.
- **Scale does nothing** (matrix axes at 0.3 and 0.6: the same picture),
  so the band cannot be made narrower that way.
- **Depth does:** put under the ground, the point of gold is hidden and
  the light on the ground gets fainter the deeper it is (still a soft
  glow at 3 m). That is the fade: a new light is made 10 m under the
  ground and raised over about two seconds; one that goes is lowered the
  same way before it is given back. And it is the gap around the player:
  lights within 3 m of the player are 3 m under the ground and come up
  over the next 4 m, moved in every frame, so the character is not lit
  orange and no point of gold stands at its feet.
- **Cost:** none measured. 32 instances: 16.67 ms mean frame time, as
  with none (60 fps cap). The cap is 32.
- The game has the same effect for its own items; ending ours does not
  touch those (each instance is ended through its own reference, as with
  the rays).

So the line is lights that stand, not light that is drawn: `codex_core::
line` lays the way out as a smooth curve (centripetal Catmull-Rom through
the path's points, `codex_core::curve`) from the player through the next
waypoint and on through the route's following ones, and puts a light
every 3 m along it, counted from the waypoint so that each stays where
it is while the player walks. The rays stay as a second choice ("Rays").

Spike lines added for this (`guide_test.rs`): `fx` with roll, spacing and
row direction; `fxrun` (runners along a line or a circle, a single
pass); `walk` with `turn=`, `speed=` (a ride), `rays`, `every=`,
`ahead=`, `up=`, `gap=`, `effect=`, `then=x,y` (further waypoints).

## Spikes and screenshots

Spike lines for `GUIDE_SPIKES` (see the header of
`crates/codex-dll/src/guide_test.rs`), never on by default:

- `fx <id> [yaw] [ahead] [up] [count] [pitch] [right]`: make the effect
  relative to the camera; stopped at the phase's end, ended one phase
  later, given back the phase after; states are logged.
- `pause`: an empty phase (the picture without our effects).
- `fxlist`: the effect census at the start and middle of every phase.
- `mist`: three phases, `mist` (a waypoint 120 m ahead, the option on),
  `mist_turn` (another waypoint: the lights must follow), `mist_off` (the
  option off: no lights). The run's summary checks the counts.

Example: `GUIDE=1 GUIDE_CHECKS=0 GUIDE_SPIKES=$'fx 6400 90 8 0 1 0 -3\npause\nmist' scripts/game-slot.sh scripts/run-test.sh`.
Each phase has two screenshots (`guide_<phase>.png` and `_b`, a second
later, since the rays pulse).

In scratch, under `mist/`:

- `shots/run1/` (Church of Elleh): `guide_fx1_6400.png` a ray to the
  right of the player, `guide_fx2_6400.png` rays pitched up 30°.
- `shots/run2/` (a grace without guidance of its own, open field):
  `guide_fx0_6400*.png` one effect; `guide_pause2*.png` gone after the
  stop; `guide_fx5_6400*.png` 200 effects at one place;
  `guide_mist*.png` the first trail layout.
- `shots/run3/` (Church of Elleh): `guide_mist*.png`,
  `guide_mist_turn*.png` the trail beside the way with the pillar at the
  waypoint; `guide_mist_off*.png` fading after the option went off;
  `wayfarers_codex.log` with the census and state lines.
- `runs/run1.log` to `run3.log`: the runs' summaries. `py/`: the analysis
  scripts.

## 7. How the game makes the light flow (stage 32)

The owner's observation: at some graces the guidance does not stand as
rays in the air but flows over the grace, into it and out on the other
side, the way one should go (seen at Agheel Lake North, probably at
Gatefront). What the game's data says (2.7.2.0; archives read with a
scratch tool, nothing of the game in the repository):

### 7.1 The two graces

| grace | block | lit flag | grace character | guidance |
| --- | --- | --- | --- | --- |
| Gatefront | m60_42_37 | 76111 | `c1000_9002`, entity 1042370950, yaw -57.6° | common event 90005100 on the dummy asset `AEG099_090_9000` (entity 1042371980), which stands **on the grace itself** (the same x and z, 0.5 m higher), yaw 122.8°: effect 6400 at dummy point 100, leaving along -57.2° (north-west), until flag 71001 |
| Agheel Lake North | m60_43_37 | 76108 | `c1000_9002`, entity 1043370950, yaw -53.8° | **none in the data**: no guidance event names its flag or an asset near it (the block's `AEG099_090` assets are 100 m away and belong to other events); no event script anywhere names flag 76108 beside the grace's registration |

All 70 starts of 90005100 / 90005102 were listed again: Limgrave's are
Elleh, The First Step, Gatefront, Stormhill Shack, Agheel Lake South and
three on the Weeping Peninsula. What the owner saw at Agheel Lake North
is therefore not a script's guidance; it has to be looked at in the game
(what the effect census shows there).

Dead ends, so nobody walks them again:

- The grace characters carry a marker in the map layout (the enemy
  part's special-effect set, row 10000010 at Gatefront and Agheel Lake
  North, 10000020 at Elleh, Stormhill Shack, Seaside Ruins and Agheel
  Lake South, none elsewhere). The rows give special effects 9680 and
  9681, which are identical, last for ever and have no visual effect
  row: a marker for something else, not a light.
- The grace character's own files hold no effect: its model is one dummy
  point, its animation file four animations without effect events.
- Effects 6100 to 6103 are not the grace's: event scripts attach them to
  other assets (dummy point 90; common events 90005570 and 90005750).
- No param row names 6100 to 6103, 6400, 6420 or 6421.

### 7.2 What effect 6400 is

The effect files were read with a reader of our own (the format is the
FXR of the game's effect archive; field names from the public notes of
the community's FXR library). Effect 6400, in its own words:

- A node 0.5 m above the effect's origin starts a **head** every 2.67 s,
  at most 15 at a time; each head lives 10 s.
- **The head's way is a curve stored in the file**: a Bezier from
  (0, 0, -0.5) to (0, 5, 15) in the effect's own axes over its 10 s:
  it starts half a metre **behind** the origin, passes over it and
  leaves forward, 15 m out and 5 m up. That is the owner's "into the
  grace and out on the other side" when the effect sits on the grace
  (Gatefront: the asset is on the grace), and stage 16's "streak that
  rises from its start" when it is laid flat anywhere.
- What a head draws is what it leaves behind: three ribbons (tracers,
  texture 26041, 1 to 20 cm wide, each piece of ribbon living 4 s), a
  row of sparkles made per metre moved (one per 1.5 m and one per 3 m)
  and by time, and a soft glow (a billboard). The particles drift on
  with a part of the head's movement.
- 6401 is the same with a shorter curve (7 m out, 2.5 m up, 8 s). No
  event starts it (its common event 90005101 has no caller).

So **nothing can be told to 6400 at run time but its place and its
axes**: there is no target, direction, length or speed parameter, no
second dummy point and no attractor. The direction is the matrix; the
shape of the flow is fixed in the file. Stage 16's finding stands, and
this is why: moving 6400 along a path adds our movement to the head's
own curve, so the streaks leave the path and rise.

### 7.3 The same light without a way of its own: 6420 and 6421

Two neighbours hold **only the head**: the same ribbons (their pieces
living 10 s), the same sparkles and glow, all made **per distance
moved** (`EqualDistanceEmitter`: a glow per metre, a sparkle per 20 cm,
a larger one per 50 cm; 6421 twice as dense), and no translation at all.
They play at double speed and end by themselves (14 s of their own time).
Standing still they draw nothing, which is why stage 16 listed them
under "nothing to see standing alone" and never moved them.

This is the candidate for the flowing light along a route: an instance
of 6420 moved along the walking path should leave the guidance's own
ribbon and sparkles exactly where it went, round any bend. To be shown
in the game (the `fxrun` spike takes any id).

### 7.4 An effect of our own (the owner's plan B)

- **Format:** an effect file is a small tree (nodes, their actions,
  the actions' fields and keyframed properties) of plain numbers at
  fixed places; a copy can be changed in place without moving anything:
  the head's curve (flat, any length), its time, how often a head
  starts, how many at once, and whole parts can be switched off by their
  emitter's limit. Our reader finds each number by its node and action.
- **Loading:** the game keeps the effect definitions in a repository of
  its own (`CS::FfxRepositoryImp`, one `FfxResCap` per effect, filled
  from the effect archives' `FfxFileCap`s); an instance only carries the
  effect id and finds its definition when it starts. How a file gets
  in (2.7.2.0, offsets from the executable's base):
  1. `FfxFileCap` hands the file's name, bytes and length to the
     repository's add (`0xce6d50`), which makes the `FfxResCap` and
     calls its init (`0xce7340`);
  2. that calls the effect system's loader (`0xd93b00`: effect system,
     out id, name, bytes, length), which reads the id out of the name,
     asks the resource-list repository for a list of the same name, and
  3. calls **register** on the effect system's scene control
     (`CSSfx + 0x60`): `(scene control, id, bytes, length) -> made`
     (`0x1ca6450`, a jump through two objects to `0x1d41ff0`, which
     refuses an id that is registered already and otherwise reads the
     bytes into a definition of its own).
  Step 3 is the call we can make ourselves with bytes of our own under a
  free id: `fx::define` finds it by its call site in step 2 (the bytes of
  the argument set-up and the call, there exactly once) and passes what
  the loader passes. The textures a copy names are the common archive's,
  which is always loaded. Nothing of this needs a file served to the
  game, and nothing of the game's is changed: a second definition under
  another id beside the game's own. Whether the game takes it is for the
  game run (`fxdef` spike).
- **Where the copy comes from:** the player's own effect archive
  (`sfx/sfxbnd_commoneffects.ffxbnd.dcx`, 375 MB unpacked), read once at
  first start like the maps and icons, the one file taken out, its
  numbers changed, the result kept in the mod's data folder. Nothing of
  the game in the repository or the zips.
- The other ways (changing the numbers of a loaded definition in
  memory; letting the mod loader serve a changed archive, which other
  mods replace too) are not needed if the call works.

### 7.5 In the game (stage 32)

Screenshots: `grace-flow-shots/` in the project's scratch folder, with
`captions.txt`.

- **Gatefront.** Setting the grace's flag (76111) starts one more
  instance of 6400 (two before, three after). What is seen is what the
  file says: low ribbons with trails of sparkles that come in behind the
  grace, pass over it and leave to the other side, rising a little; by
  night and by day (shots 01, 02).
- **Agheel Lake North.** Setting its flag (76108) starts nothing: the
  count of 6400 stays at two. At night there are ribbons and sparkle
  trails some tens of metres from the grace, and they are there just the
  same with the grace not lit (shots 03 to 05), so they are another
  guidance's (or another light of the land), seen from this grace, not a
  guidance of its own. Which asset they belong to was not found: an
  instance's place is not read by the census, only its effect id.
- **6420 and 6421 moved.** An instance placed anew every frame along a
  line or a circle at 4 to 8 m/s draws the guidance's ribbon and
  sparkles behind it (shot 06): the head of 6400 with the way left to
  us. 6421 is the denser one. An instance ends by itself after about
  7 s (state 3 and up); a new one is started in its place.
- **Our own definitions.** The register call takes them: 96420 (a copy
  of 6420), 96421 and 96422 (its sparkles needing two and four times the
  way), 96400, 96401 (6400 laid flat, 15 m and 30 m) and 96402 (flat, a
  head every 5.3 s, four at most) were all registered and started by
  their new ids, and drew what the changed numbers say (shots 06, 07).
  The flat 6400 is a straight piece of 15 or 30 m: a path would need
  many of them end to end, each with up to 15 heads, where one moved
  6420 follows the path itself. So the moved 6420 is the flow, the
  game's own definition is enough, and the first-start step that would
  make a copy from the player's archive is not needed. `fx::define`
  stays for the spikes.
