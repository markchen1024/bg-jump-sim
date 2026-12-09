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

benilla commit `913e527` (2026-12-08), fetched shallow from `upstream`.

## Running

```powershell
$env:WOW_DATA = "<path to the 1.12.1 client>\Data"
cargo run -p bgjs-sim                     # the simulator; opens Warsong Gulch (map 489)
```

| Variable | Meaning |
|---|---|
| `WOW_DATA` | the 1.12.1 client's `Data` folder (read-only) |
| `WOW_MAP` | another `Map.dbc` id than 489 |
| `BGJS_AT=x,y[,z]` | where the camera opens, in WoW world yards |
| `BGJS_DEMO=1` | a small built-in scene that needs no game data |
| `BGJS_STYLE=<spec>` | the overlay's style at startup, e.g. `mode=slope,opacity=solid,hide=ground` |
| `BGJS_PICK=x,y[;x,y…]` | click the first window position and shift-click the rest, once loaded |
| `BGJS_KEYS=M,B,F11` | press the named keys one after another, once loaded and after any `BGJS_PICK` |
| `BGJS_MARKERS=<file>` | keep markers and bookmarks in this file, not `bgjs/markers-<map>.toml` |
| `BGJS_CHECK=<seconds>` | run that long, print `BGJS_CHECK ok`, exit |
| `BGJS_SHOT=<png>` | write one frame (at `BGJS_SHOT_AT` seconds, default 8) and exit |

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
