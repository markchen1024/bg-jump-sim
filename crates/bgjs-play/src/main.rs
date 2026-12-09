//! The `bgjs-play` launcher: benilla's full client, started as a crate on top of benilla starts
//! it (`benilla_app::run_with`), with the collision overlay added. The game itself is benilla's,
//! untouched: it logs in to a 1.12.1 server and plays there.

use benilla_app::{AppExit, BuildId};

fn main() -> AppExit {
    let build = BuildId {
        version: env!("CARGO_PKG_VERSION"),
        describe: env!("BENILLA_GIT_DESCRIBE"),
        sha: env!("BENILLA_GIT_SHA"),
        short: env!("BENILLA_GIT_SHORT"),
        date: env!("BENILLA_GIT_DATE"),
        profile: env!("BENILLA_PROFILE"),
        project_dir: env!("BENILLA_PROJECT_DIR"),
        ..Default::default()
    };
    benilla_app::run_with(build, |app| {
        // The addon goes where the client finds addons, before it looks for them. A run with
        // no state folder (a capture) has nowhere to put one and goes without.
        if let Some(home) = benilla_app::config_dir() {
            if let Err(e) = bgjs_sim::addon::install(&home.join("AddOns")) {
                eprintln!("bgjs-play: the BgJumpSim addon was not written ({e})");
            }
        }
        app.add_plugins(bgjs_sim::ingame::InGamePlugin);
    })
}
