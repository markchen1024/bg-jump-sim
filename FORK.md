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
$env:WOW_MAP = "489"                      # Warsong Gulch
cargo run -p benilla-worldview            # benilla's own viewer, unmodified
```

Build output goes to `D:\bg-jump-sim-build\target` (`.cargo/config.toml`).

## Changes to benilla's own files

Our code lives in new crates under `crates/` whose names start with `bgjs-`. Every edit to a file
that came from benilla is listed here, so a later merge from upstream knows what to keep.

| File | Change | Why |
|---|---|---|
| `rust-toolchain.toml` | channel names the MSVC host | this machine's rustup default host is GNU |
| `.cargo/config.toml` | `[build] target-dir` on `D:` | build output must stay out of OneDrive |
