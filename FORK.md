# bg-jump-sim

A jump-spot practice simulator for Warsong Gulch, built on top of
[benilla](https://github.com/samwhosung/benilla), a from-scratch World of Warcraft 1.12.1 client.
This fork adds the collision overlay and what it takes to practise in the real map: benilla's full
client, played on a 1.12.1 server that runs on this machine alone (`bgjs-play`, below). The viewer
that came first (`bgjs`) needs no server.

- Design: `docs/superpowers/specs/2026-12-09-bg-jump-sim-design.md`
- Plans: `docs/superpowers/plans/`

benilla is licensed MIT or Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`); its notices stay as they
are. This fork ships no Blizzard content. It reads a 1.12.1 client's `Data` folder that the user
supplies, read-only, and nothing from that folder is ever committed.

## Based on

benilla commit `913e527` (2026-12-08), with its whole history, from `upstream`.

## Playing: the full client on a server of your own

`bgjs-play` is benilla's whole client, started the way benilla lets a crate on top start it
(`benilla_app::run_with`), with two additions: the collision overlay, off until F2, and a small
addon. The character, its forms and items, the interface and the battleground are benilla's and
the server's. Nothing of benilla's is changed.

It needs a 1.12.1 server. The one used here is [vmangos](https://github.com/vmangos/core), run by
Docker Compose from [vmangos-deploy](https://github.com/mserajnik/vmangos-deploy), with its ports
bound to `127.0.0.1`. Running a server emulator is against Blizzard's terms of use; this one is
reachable from this machine only and talks to nothing of Blizzard's.

```powershell
powershell -ExecutionPolicy Bypass -File crates\bgjs-play\play.ps1
```

`play.ps1` starts Docker and the server if they are not up, adds the jump kit to the server if it
is not there (below), then starts the game, logged in and past the realm list. It stops at the
character screen, or goes straight into the world as the character named by `-Character` (or
`WOW_CHAR`). In the game:

| Typed in chat | Does |
|---|---|
| `/wsg` | into Warsong Gulch alone: turns solo matches on, goes to your side's battlemaster, takes the queue and the entry. Typed inside a battleground it starts the match. Done unasked when the game starts (below) |
| `/kit` | the jump kit put on: Gnomish Rocket Boots and the Parachute Cloak worn, Goblin Rocket Boots in the bags, and the Engineering they ask for. The server does it, from a premade gear template, and takes off whatever else is worn |
| `/cd` | every cooldown cleared: the thirty seconds after putting boots on, say |
| `/spot`, `/back` | remember where the character stands; return there |
| `/mid`, `/hbase`, `/abase` | inside the match: to the middle of the field, the Horde flag room, the Alliance flag room |
| `/jump`, `/jump 2` | the jump spots of the tutorial (below), listed; inside the match, to where the second one starts |

The items, the spells, the skills and the battleground are the server's own, as they come. What
practising alone asks for on top of them is kept on the server wherever the server has a place
for it, and the addon does not look after it:

- **Settings**, in `mangosd.conf` (the table further down).
- **The jump kit**, as premade gear templates of the server's own kind, one per class
  (`crates/bgjs-play/practice.sql`). The server's `.character premade gear` gives a character one,
  and with it the Engineering the items ask for, so no skill or item is set by hand. `play.ps1`
  adds the templates when the server has none; its world restarts for that, in ten seconds.
- **No cooldowns**, the server's own switch (`.cheat cooldown on <name>`), which the server holds
  for the character.

The addon does four things unasked, because this is for trying one jump many times:

- **Into Warsong Gulch at the start.** Two seconds after the world first comes up outside a
  battleground the addon does what `/wsg` does, once a session; after that `/wsg` goes back in.
  A battlemaster opens its list of battlegrounds to a right-click, and a 1.12 addon has no call
  that makes one. So the addon selects the battlemaster by name, and the launcher right-clicks a
  battlemaster that becomes the selection with no mouse click behind it
  (`crates/bgjs-sim/src/master.rs`). While the server holds no place for the character the addon
  lets the selection go and makes it again, four times in all; then it says so, and a right-click
  of your own does the same. The server's other way into a queue, the battleground's portal, was
  passed over: a character sent into the portal by `.go trigger` reports it in the instant of the
  teleport, and the server may judge the report against where the character stood before
  (benilla's `area_trigger.rs` says so).
- **The gates open by themselves.** The server holds a match shut for two minutes. Three seconds
  after the character stands on the battleground the addon starts the match (`.bg start`), and
  sends that again until the server's countdown shows it took. Sent any earlier it is lost: the
  server's first tick with the character on the map sets the two minutes again.
- **Cooldowns are switched off.** Each time the world comes up the addon asks the server for its
  switch, for the character by name; at login it also clears what was left running from before.
  Nothing used after that goes on cooldown. The switch does not cover the thirty seconds an item
  is held after being put on: `/cd` clears those.
- **`/cd` and `/kit` are aimed at the character.** Their two commands (`.cooldown clear`,
  `.character premade gear`) take no name and act on whatever is selected, so with something else
  selected the addon selects the character itself first, and the selection stays there. Every
  other command names the character or acts on it anyway, and leaves the selection alone.

`play.ps1` keeps the game's log of a session in `Logs\play.log` under the client's state folder
(`D:\bg-jump-sim-build\benilla-home` unless told otherwise), and the session before it beside it.

| Key | Does |
|---|---|
| F2 | the collision faces on and off. The first press on a map reads that map's faces |
| F3 to F10, `[` `]` | the overlay's style, as in the viewer's list below |
| F11 | the jump tutorial on and off |
| F12 | the tutorial's panel: the steps, the reasons, the name alone |

**Played over a remote desktop.** A remote desktop, a tablet or a touch screen gives Windows
the pointer as places on the screen, not as a mouse's steps, and the window library the game
is built on hands those places on as steps (winit 0.30: its test for a relative report is one
that every report passes). The game then took each for a step of tens of thousands of pixels:
the first drag threw the camera straight overhead, spun it, and held it there. The launcher
gives the game the steps between the places instead (`crates/bgjs-sim/src/pointing.rs`), so
both mouse buttons turn the view. A place is told from a step by its size, the library not
saying which is which. A remote pointer stops at the edge of the remote view: to turn
further, let go and drag again, or use the remote desktop's relative mouse mode if it has one.

**Uncalibrated.** The jump rules are benilla's rewrite of 1.12.1's and the server is 1.12.1's.
Neither has been checked against the game as it is played today, and the top of the screen says so.
In this client the character is stopped by benilla's own colliders, while the overlay draws the
faces this fork reads by the real client's rules. Where the two disagree is a thing to look into,
not a thing to trust.

### Setting the server up (once)

1. Clone vmangos-deploy outside this checkout and outside any synced folder. Copy
   `compose.yaml.example`, `config/mangosd.conf.example` and `config/realmd.conf.example` to their
   names without `.example`.
2. In `compose.yaml`, bind both published ports to this machine: `127.0.0.1:3724:3724` and
   `127.0.0.1:8085:8085`.
3. In `config/mangosd.conf`:

   | Setting | Value | Why |
   |---|---|---|
   | `mmap.enabled` | `0` | creature pathfinding data takes hours to extract, and a jump yard has no use for it |
   | `GM.StartLevel` | `60` | a new character of a GM account starts at 60 |
   | `BattleGround.PrematureFinishTimer` | `0` | a match with one player in it never ends by itself |
   | `Battleground.CastDeserter` | `0` | leaving a match costs nothing |
   | `AllowTwoSide.Accounts` | `1` | a Horde and an Alliance character on the one account |

4. Copy the client's `Data` folder into `storage/mangosd/client-data/` and extract what the
   server reads from it. vmangos-deploy's own `extract-client-data` also builds the pathfinding
   data; to skip that, run the first three extractors by hand in its container (`MapExtractor`,
   `VMapExtractor`, `VMapAssembler`, in a scratch folder with `Data` linked in) and move `maps`,
   `vmaps` and `dbc` to `storage/mangosd/extracted-data/` as its script does, with an empty
   `mmaps`. That takes ten minutes.
5. `docker compose up -d`, and wait for `World initialized.` in `docker compose logs mangosd`.
6. Make the account an administrator, which the solo-match switch needs. In the server's console
   (`docker compose attach mangosd`, or `python crates/bgjs-play/server_console.py "<line>" ...`):
   `account create <NAME> <password>`, then `account set gmlevel <NAME> 6`.
7. Create the character in the game and type `/kit`. `.learn all_myclass` teaches the class's
   spells and every one of its talents: more than a character of the real game has at once, and
   some of them change how fast it moves.

The server answers in the language of the client's game data, and so does the interface.

`crates/bgjs-sim/addon/check.sh` checks the addon without a server, in benilla's addon harness.

## The jump tutorial

A jump spot is taught where it is. Its route is drawn in the world, a word stands over each point
that matters, and a panel beside it gives the steps and the reasons. The spot shown is the one
nearest the character (nearest the camera, in the viewer with no character out); within 150 yd,
or the panel says which is nearest and how far.

| | Full client | Viewer |
|---|---|---|
| all of it on and off | F11 | J |
| the panel's page: the steps; the reasons and a line on each jump; the name alone | F12 | K |

In the world:

- a pale line along the ground, to run along;
- a green ring and post where the route starts, a blue ring and post where it ends;
- an orange ring and post where a jump is pressed (`跳1`, `J1` on an English screen), and a cyan
  ring where it comes down (`落1`, `L1`);
- each jump's arc in orange: the arc the mover's numbers give a jump made at the route's run
  speed, from the take-off toward the landing. Where it ends under the landing, a fainter line
  joins the two.

The reasons page works each jump out from those numbers: how far across, how much higher, and
whether the arc is over the landing when it gets there, under it by less than the body's cone foot
is tall, or out of reach. In the second case the mover rides the foot up the edge. That rule is
the first thing to compare with the game, and the page says which jumps lean on it.

**Uncalibrated**, and every page says so. A route in the file goes as written by the mover's
rules; nobody has made it in today's game because of that. The mover also gives every race one
body, a third of a yard in radius: whether a tauren's is wider in today's game is not known here.

**Forward and jump together.** A body standing still jumps off at a run only when forward and
jump go down in the same frame. Forward first, and the body moves first, which from a steep face
is a slide. Jump first, and it is a standing jump, given one push at a walk in the air. Players
call the jump from a rest on a steep face a wall jump, and its two keys the hard part. A line over
the panel says how the two last went down, when they were pressed within a quarter of a second of
one another: in the same frame, and how many times in a row, or which came first and by how many
frames. It watches the game's bindings from the start: W, the up arrow and both mouse buttons for
forward, Space and numpad 0 for jump; the same keys typed into chat count too. Each try is logged.

Coming to rest on a steep face is not taught. The mover has the rule that a body at rest with no
key down is not moved or dropped, but where a falling body comes to rest on a steep face is decided
where it touches an edge two faces share, and there the collision is benilla's own and not the
client's. A search of one bank by the players' way (the keys let go in the air, then forward and
jump together from where the body rests) met a single way up, and a take-off a ten-thousandth of a
yard off lost it.

### The jump file

Jump spots are points of a real map, so none are in this project. They are kept in
`jumps-<map>.toml` in the client's state folder (`BENILLA_HOME`;
`D:\bg-jump-sim-build\benilla-home` as `play.ps1` sets it). The viewer reads the same file when
`BENILLA_HOME` is set, and `bgjs/jumps-<map>.toml` beside the project otherwise.
`BGJS_JUMPS=<file>` names another. The file is read when the map comes up and again whenever it
changes, so a route can be mended with the game running; one that cannot be used says why on the
panel.

```toml
version = 1
map = 489
source = "where the jumps were learnt from"

[[jumps]]
name = "箱子"                    # on a Chinese screen
name_en = "The crate"           # on an English one, and in /jump's list
video = 75                      # seconds into the source
who = "牛头人德鲁伊 · 人形"       # whom the steps are written for
speed = 7.0                     # the run speed the route is written for, in yards a second
start = [10.0, 20.0, 5.0]       # world yards: x north, y west, z up
route = [
  { to = [10.0, 24.0, 5.0], hop = true },   # jump on getting here, toward the next point
  { to = [10.0, 27.0, 6.5] },
  # { to = [...], let_go = true }: the jump toward here is pressed and let go (the pixel clip, below)
]
steps = ["跑到箱子前", "起跳"]
why = ["箱子比一步高，比一跳低"]
# who_en, steps_en, why_en: the same in English
# flies = false: the route is only marked from its source; the mover's rules do not fly it
```

A route is one the mover's rules fly, start to end, unless it says `flies = false`. That is
for a jump the source shows and the rules do not reproduce: its line and words are drawn all
the same, and its panel says NOT FLOWN and that it counts once tried in the game. The file's
check below wants such a route to go on failing, so the mark comes off the day it flies.

### The pixel clip

Players get up the graveyard banks by what they call a pixel clip and a wall jump: jump at a
steep face and let go of the movement keys in the air, and the body stops on the face; a
movement key alone then drops it; forward and jump pressed in the very same frame take off from
there at the full run speed. Benilla's mover lands a body only where it can walk, so none of
that could be done here.

The rule added for it: **a body in the air with no movement key held, moving into a face
steeper than a walk (50°) and no steeper than 61.6°, stops there**, rising or falling. 61.6° is
the slope of the reference's foot cone. **The rule is a guess.** It was fitted to players'
recordings (the key overlay of one gives the presses to the frame), and is measured in no
client: it gets a body up the Horde graveyard's bank with the same four presses the recording
shows, and its flights there are shorter and higher than the recording's. Whatever it lets a
body do counts once tried in the game.

Where it is:

- **The jump file.** A point with `let_go = true` is come to with the keys let go: the jump
  toward it is pressed for three steps (the recordings show two to five frames) and the body is
  left to come to rest; the point is where that should be. A point that is both `let_go` and
  `hop` is a wall jump from that rest toward the next point. A jump with such a point is flown
  by the rule, its words over those points are 卡1, 卡2 (C1, C2), and its panel says on both
  pages that the pixel clip is a guess.
- **The viewer's character**, whose state line says so while the body is held.
- **The full client**, by an edit of benilla's mover (listed below). The line across the top of
  the screen says `卡墙：开（推测的规则）` while the rule is on and `卡住了` while it holds the
  body. Forward and jump must come in one frame of the game, and the key timing over the
  tutorial's panel says how many frames apart they were.

`BGJS_PIXEL_CLIP=0` runs the viewer or the full client without it, by benilla's rules alone.
The full client's log says when the rule takes hold of the body and when it lets go
(`bgjs: the pixel clip is Held`), and with `BGJS_SAY_PLACE=1` where the player stands, four
times a second: enough to read back afterwards where a jump went.

A file is flown against the map with no window:

```powershell
$env:WOW_DATA = "<path to the 1.12.1 client>\Data"
$env:BGJS_JUMPS = "<the jump file>"
cargo test -p bgjs-sim --test jumps -- --nocapture
```

Each route is run by the mover with nobody at the keys (`bgjs_move::fly`): it heads for each point
in turn and jumps at the ones that say so. The test fails, saying where the body was, unless the
body comes to every point at the height the file gives it and stands at the last. What it prints
is points of a real map, to read and not to commit.

`/jump` goes by the same file: the launcher writes the addon's list of spots from it each time the
game starts.

## The viewer (no server)

```powershell
$env:WOW_DATA = "<path to the 1.12.1 client>\Data"
cargo run -p bgjs-sim                     # the viewer; opens Warsong Gulch (map 489)
```

| Variable | Meaning |
|---|---|
| `WOW_DATA` | the 1.12.1 client's `Data` folder (read-only) |
| `WOW_MAP` | another `Map.dbc` id than 489 |
| `BGJS_AT=x,y[,z]` | where the camera opens, in WoW world yards. A map of more than 64 terrain tiles is loaded only for the 3 × 3 tiles around this point, and the screen says so |
| `BGJS_EYE=x,y,z,heading,pitch` | where the camera itself stands when the viewer opens and which way it looks: world yards, then degrees (heading 0 is north and 90 west; a pitch below zero looks down). With `BGJS_SHOT` it is a still from a known place, to set beside a recording of the same spot. The map is loaded around that place, as with `BGJS_AT` |
| `BGJS_DEMO=1` | a small built-in scene that needs no game data |
| `BGJS_STYLE=<spec>` | the overlay's style at startup, e.g. `mode=slope,opacity=solid,hide=ground` |
| `BGJS_PICK=x,y[;x,y…]` | click the first window position and shift-click the rest, once loaded |
| `BGJS_KEYS=M,B,F11` | press the named keys one after another, once loaded and after any `BGJS_PICK`. `W*1.5` holds a key a second and a half, `W~1.5` holds it while the keys after it are pressed, `wait*2` is two seconds of nothing |
| `BGJS_MARKERS=<file>` | keep markers and bookmarks in this file, not `bgjs/markers-<map>.toml` |
| `BGJS_JUMPS=<file>` | the jump tutorial's file (above), in the viewer and in the full client alike |
| `BGJS_TODAY=<folder>` | where folders of today's client's files are kept: a map that has one takes its buildings and props from it (below) |
| `BGJS_PIXEL_CLIP=0` | no pixel clip (above): the character moves by benilla's rules alone. The full client reads it too |
| `BGJS_JUMP_KEYS=<key>,<key>` | two other keys for the tutorial: the one that shows and hides it, then the one that turns its page |
| `BGJS_LANG=en` | the screen's text in English (it is Chinese when Windows has a Chinese font) |
| `BGJS_CHECK=<seconds>` | run that long, print `BGJS_CHECK ok`, exit |
| `BGJS_SHOT=<png>` | write one frame (at `BGJS_SHOT_AT` seconds, default 8) and exit |

### The buildings and props of today's client

The game one plays is not the 1.12.1 client. In Warsong Gulch its ground is the same to the last
height, hole and flag, and its buildings are not: both bases have other collision faces, air
walls among them, the four graveyard huts are other files, and a part of the props have other
hulls. A jump made on a building is therefore tried on the wrong model unless today's is
loaded.

`tools/bgjs-today` writes what a map's collision needs out of a game's own storage (CASC) into a
folder, and `BGJS_TODAY` names where such folders are kept:

```powershell
cd tools\bgjs-today
cargo run -- --game "<the game's folder>" --out "D:\somewhere\today" `
    --map pvpzone03 --names "<community-listfile.csv>"
$env:BGJS_TODAY = "D:\somewhere\today"; cargo run -p bgjs-sim
```

- `--map` is the map's folder name under `world/maps` (Warsong Gulch is `pvpzone03`); the folder
  written is `<out>\<map>`. `--names` is a list of `file id;path` lines, which finds the map's
  table of tiles and gives the files their names; `--wdt <file id>` gives the table outright.
- The game's folder is only read, and not while the game runs; nothing in it is run. What is
  written is the game's own files, so the tool refuses a folder inside a repository or on a
  synced drive. No network is used.
- The tool is a package of its own, outside the workspace: the crate that reads the storage
  ([casc-lib](https://crates.io/crates/casc-lib)) brings an HTTP stack, which the client does
  not take. It is handed an empty list of names so that it fetches none.
- With the folder loaded the panel says whose the buildings and props are, and how the 1.12.1
  ground compared with today's, cell by cell. The ground is always the archives'; a cell that
  differs is counted, not swapped. A folder that is named and is not there fails the load.
- What is read from today's files: a tile's placements by file id (`_obj0`), a building's
  groups and the models of its own props (`GFID`, `MODI`), and a model's hull from its
  `MD21`-wrapped header. A building placed at another size than its own is passed over and
  counted, as is a placement that names its model some other way.
- **The full client does not use it.** A body there meets the buildings the engine builds from
  the 1.12.1 archives, so its faces stay those and its banner says so. The jump file is judged
  on those too; with `BGJS_TODAY` set, `cargo test -p bgjs-sim --test jumps` also flies each
  route on today's buildings and prints what came of it.

### Keys

The same list is on screen; F1 shows and hides it.

| Key | Does |
|---|---|
| W A S D, Space / C | fly; up / down |
| mouse drag (either button) | look |
| Ctrl, wheel | fly faster; set the flying speed |
| click | select the collision face under the cursor |
| Shift + click | pick a second point and measure between the two |
| F2 | collision faces on / off |
| F3 | colour by class / by slope |
| F4 | opacity: light, medium, faces only |
| F5 F6 F7 F8 | ground, visible faces, air walls, chunk fences on / off |
| F9 | air walls and fences only |
| F10 | highlight the faces whose rule is inferred |
| [ / ] | walkable slope limit, a degree down / up |
| M | mark the selected point; written to the marker file at once |
| B | keep the camera as a bookmark; written at once |
| PageDown / PageUp | next / previous bookmark |
| F11 | save markers and bookmarks again, after a save that failed |
| F12 | read the marker file and the effects file again |
| J | the jump tutorial on and off |
| K | the tutorial's panel: the steps, the reasons, the name alone |
| Enter | put a character where the screen's centre points; again to go back to flying |

With a character out:

| Key | Does |
|---|---|
| W S | forward / back |
| A D | turn; strafe while the right mouse button is held |
| Space | jump |
| left drag / right drag | look around / turn the character; both buttons run forward |
| wheel | camera nearer / further |
| 1 – 9 | effects: rocket boots, parachute cloak, travel form, cat form, dash as shipped |
| - / = | run speed by hand, 5% down / up |
| T | save the spot the character stands on |
| R | back to the saved spot, or to where the character was put down |

The character moves by the 1.12.1 client's rules as benilla has worked them out. They have **not
been checked against today's game**, and the screen says so for as long as a character is out:
what a jump does here is a guess at what it does there until the two have been compared. One
case to compare first is pinned in `bgjs-move`'s tests: a jump that peaks against the side of a
ledge 1.9 yd tall ends on top of it, though the feet rise 1.64 yd.

Effects are a name, a number key, a percent of run speed, whether they slow a fall, and how long
they last. They live in `bgjs/effects.toml` beside the project, written with the shipped five
the first time the program runs; edit it and press F12.

The demo scene (`BGJS_DEMO=1`) has a yard east of its first ground to practise in: crates 0.9,
1.5, 1.9 and 2.4 yd tall, two decks with a 6-yd gap between them, and at its south end a tower 20 yd up that a
character is put on top of by pointing the camera at it and pressing Enter.

Markers and bookmarks live in `bgjs/markers-<map>.toml` beside the project, which can be edited
by hand while the program runs: it reads the file again before it adds to it. A file it cannot
read, or one edited while it held changes of its own, is never written over; it is kept beside
the new one as `markers-<map>.unread-<n>.toml`.

benilla's own viewer, unmodified, for comparison:
`$env:WOW_MAP = "489"; cargo run -p benilla-worldview`.

Build output goes to `D:\bg-jump-sim-build\target` (`.cargo/config.toml`).

## Changes to benilla's own files

Our code lives in new crates under `crates/` whose names start with `bgjs-`, and in
`tools/bgjs-today`, a package outside the workspace with a lock file of its own. Every edit to a
file that came from benilla is listed here, so a later merge from upstream knows what to keep.

| File | Change | Why |
|---|---|---|
| `rust-toolchain.toml` | channel names the MSVC host | this machine's rustup default host is GNU |
| `.cargo/config.toml` | `[build] target-dir` on `D:` | build output must stay out of OneDrive |
| `.gitignore` | `/bgjs/` ignored | markers hold points of a real map, and the effects file is each person's own |
| `crates/benilla-app/src/player/mover.rs` | the pixel clip: four marked places in `step` (the rest lasts until a movement key, a jump or a knockback clears it, and a body let go in the air is put to rest on a steep face), and four tests at the end of the file's tests | the full client's body is moved by this file alone; without the rule no graveyard jump can be tried in the game |
| `crates/benilla-app/src/player/state.rs` | two fields of `Player`: `pixel_clip`, `clipped` | the rule's limit and its state, a player's own so that tests do not share them |
| `crates/benilla-app/src/player/controller.rs` | two lines around the call of `mover::step` | the switch is copied in before the step, and whether the body is held is noted after it |
| `crates/benilla-app/src/lib.rs` | `pub mod bgjs_pixel_clip;` | the launcher turns the rule on and reads whether it holds the body |
| `crates/benilla-app/src/bgjs_pixel_clip.rs` | a new file, ours | the switch and the state, as two atomics: `Player` is private to benilla's crate |

Every line of those edits is marked `bg-jump-sim's (FORK.md)`. With the switch never set, which
is how benilla's own launchers run, the mover does what it did.

## Code lifted from benilla

Copies that live in our own crates, so benilla's files stay as they are. Each names its source
in its header; compare against that file when the base moves.

| Ours | From (at `913e527`) | What changed |
|---|---|---|
| `crates/bgjs-move/src/mover.rs` | `crates/benilla-app/src/player/mover.rs` | the body is our `Body`; the hold after a teleport, roots, knockbacks, hover, water walking, transports and traces are cut; the caller's airborne record is folded in; the terrain-streaming gate (`edge.rs`) is not taken |
| `crates/bgjs-move/src/consts.rs` | `crates/benilla-app/src/player/state.rs` | the mover's constants alone, plus the stock run, backpedal, walk and turn speeds |
