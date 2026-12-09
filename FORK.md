# bg-jump-sim

A jump-spot practice simulator for Warsong Gulch, built on top of
[benilla](https://github.com/samwhosung/benilla), a from-scratch World of Warcraft 1.12.1 client.
benilla draws the world; this fork adds the collision overlay, a character to run and jump with,
and practice aids. It runs with no server and no network.

- Design: `docs/superpowers/specs/2026-12-09-bg-jump-sim-design.md`
- Plans: `docs/superpowers/plans/`

benilla is licensed MIT or Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`); its notices stay as they
are. This fork ships no Blizzard content. It reads a 1.12.1 client's `Data` folder that the user
supplies, read-only, and nothing from that folder is ever committed.

## Based on

benilla commit `913e527` (2026-12-08), with its whole history, from `upstream`.

## Running

```powershell
$env:WOW_DATA = "<path to the 1.12.1 client>\Data"
cargo run -p bgjs-sim                     # the simulator; opens Warsong Gulch (map 489)
```

| Variable | Meaning |
|---|---|
| `WOW_DATA` | the 1.12.1 client's `Data` folder (read-only) |
| `WOW_MAP` | another `Map.dbc` id than 489 |
| `BGJS_AT=x,y[,z]` | where the camera opens, in WoW world yards. A map of more than 64 terrain tiles is loaded only for the 3 × 3 tiles around this point, and the screen says so |
| `BGJS_DEMO=1` | a small built-in scene that needs no game data |
| `BGJS_STYLE=<spec>` | the overlay's style at startup, e.g. `mode=slope,opacity=solid,hide=ground` |
| `BGJS_PICK=x,y[;x,y…]` | click the first window position and shift-click the rest, once loaded |
| `BGJS_KEYS=M,B,F11` | press the named keys one after another, once loaded and after any `BGJS_PICK` |
| `BGJS_MARKERS=<file>` | keep markers and bookmarks in this file, not `bgjs/markers-<map>.toml` |
| `BGJS_LANG=en` | the screen's text in English (it is Chinese when Windows has a Chinese font) |
| `BGJS_CHECK=<seconds>` | run that long, print `BGJS_CHECK ok`, exit |
| `BGJS_SHOT=<png>` | write one frame (at `BGJS_SHOT_AT` seconds, default 8) and exit |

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
| F12 | read the marker file again |

Markers and bookmarks live in `bgjs/markers-<map>.toml` beside the project, which can be edited
by hand while the program runs: it reads the file again before it adds to it. A file it cannot
read, or one edited while it held changes of its own, is never written over; it is kept beside
the new one as `markers-<map>.unread-<n>.toml`.

benilla's own viewer, unmodified, for comparison:
`$env:WOW_MAP = "489"; cargo run -p benilla-worldview`.

Build output goes to `D:\bg-jump-sim-build\target` (`.cargo/config.toml`).

## Changes to benilla's own files

Our code lives in new crates under `crates/` whose names start with `bgjs-`. Every edit to a file
that came from benilla is listed here, so a later merge from upstream knows what to keep.

| File | Change | Why |
|---|---|---|
| `rust-toolchain.toml` | channel names the MSVC host | this machine's rustup default host is GNU |
| `.cargo/config.toml` | `[build] target-dir` on `D:` | build output must stay out of OneDrive |

## Code lifted from benilla

Copies that live in our own crates, so benilla's files stay as they are. Each names its source
in its header; compare against that file when the base moves.

| Ours | From (at `913e527`) | What changed |
|---|---|---|
| `crates/bgjs-move/src/mover.rs` | `crates/benilla-app/src/player/mover.rs` | the body is our `Body`; the hold after a teleport, roots, knockbacks, hover, water walking, transports and traces are cut; the caller's airborne record is folded in; the terrain-streaming gate (`edge.rs`) is not taken |
| `crates/bgjs-move/src/consts.rs` | `crates/benilla-app/src/player/state.rs` | the mover's constants alone, plus the stock run, backpedal, walk and turn speeds |
