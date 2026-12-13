//! The `bgjs-play` launcher: benilla's full client, started as a crate on top of benilla starts
//! it (`benilla_app::run_with`), with the collision overlay added. The game itself is benilla's:
//! it logs in to a 1.12.1 server and plays there. Its one rule that is ours is the players'
//! pixel clip, switched on here (`benilla_app::bgjs_pixel_clip`) unless the run says not.

use benilla_app::{AppExit, BuildId, Interact, Objects};
use bevy::input::mouse::MouseMotion;
use bevy::prelude::*;
use bevy::window::{Monitor, PrimaryMonitor, PrimaryWindow};
use bgjs_sim::ingame::Clip;
use bgjs_sim::jumps::{JumpsPlugin, Standing};
use bgjs_sim::master::Selected;
use bgjs_sim::pointing::Pointing;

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
            // `/jump` goes to the jump spots of Warsong Gulch, as the jump file has them now.
            let jumps = bgjs_sim::jumps::show::on_disk(Some(&home), bgjs_sim::camera::WARSONG_MAP);
            let jumps = bgjs_sim::addon::jumps_lua(jumps.as_ref());
            if let Err(e) = bgjs_sim::addon::install(&home.join("AddOns"), &jumps) {
                eprintln!("bgjs-play: the BgJumpSim addon was not written ({e})");
            }
        }
        // The pixel clip, as the viewer's character has it: on unless `BGJS_PIXEL_CLIP=0`.
        let setting = std::env::var("BGJS_PIXEL_CLIP").ok();
        let rules = bgjs_sim::character::rules_for(setting.as_deref());
        benilla_app::bgjs_pixel_clip::set(rules.perch_cos);
        app.add_plugins(bgjs_sim::ingame::InGamePlugin)
            .add_plugins(JumpsPlugin {
                dir: benilla_app::config_dir(),
                toggle: KeyCode::F11,
                page: KeyCode::F12,
                in_game: true,
            })
            .add_systems(
                PreUpdate,
                steps_of_the_pointer.before(bevy::input::InputSystems),
            )
            .add_systems(
                Update,
                (
                    stand_with_the_player,
                    right_click_the_battlemaster,
                    say_where_the_pixel_clip_stands,
                ),
            );
    })
}

/// Tells the jump tutorial where the player stands: it shows the jump spot nearest there.
fn stand_with_the_player(
    objects: Objects,
    places: Query<&GlobalTransform>,
    mut standing: ResMut<Standing>,
    time: Res<Time>,
    mut said: Local<f32>,
) {
    let now = objects
        .player()
        .and_then(|me| places.get(me).ok())
        .map_or(Standing(None), |at| Standing::at(at.translation()));
    // `BGJS_SAY_PLACE=1` writes where the player stands to the log four times a second, for a
    // test run that has to tell where a jump went.
    *said += time.delta_secs();
    if *said >= 0.25 && std::env::var_os("BGJS_SAY_PLACE").is_some() {
        *said = 0.0;
        if let Standing(Some([x, y, z])) = now {
            info!("bgjs: the player is at {x:.2} {y:.2} {z:.2}");
        }
    }
    if *standing != now {
        *standing = now;
    }
}

/// Tells the screen's line whether the pixel clip is on, and whether it holds the body now.
fn say_where_the_pixel_clip_stands(mut clip: ResMut<Clip>) {
    let now = Clip::of(
        benilla_app::bgjs_pixel_clip::limit_cos().is_some(),
        benilla_app::bgjs_pixel_clip::held(),
    );
    if *clip != now {
        // In the log, so that a jump that did or did not stick can be read back afterwards.
        info!("bgjs: the pixel clip is {now:?}");
        *clip = now;
    }
}

/// Right-clicks a battlemaster the helper addon has selected, which opens its list of
/// battlegrounds: the addon can select a unit and has no call that right-clicks one.
fn right_click_the_battlemaster(
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    objects: Objects,
    mut selected: Local<Selected>,
    mut clicks: MessageWriter<Interact>,
) {
    let target = objects
        .player()
        .and_then(|me| objects.iter().find(|&(_, entity, _)| entity == me))
        .and_then(|(_, _, fields)| fields.unit_target());
    let clicked =
        mouse.get_just_pressed().next().is_some() || mouse.get_just_released().next().is_some();
    let master = selected.step(time.delta_secs(), clicked, target, |guid| {
        objects.object(guid).map(|unit| unit.unit_npc_flags())
    });
    if let Some(entity) = master.and_then(|guid| objects.entity(guid)) {
        info!("bgjs: the selected battlemaster is right-clicked for the addon");
        clicks.write(Interact(entity));
    }
}

/// A pointer that reaches the game as places on the screen, as a remote desktop's or a tablet's
/// does, is given its steps back before the game reads the mouse: the rule is
/// `bgjs_sim::pointing`. Left as they come, each place turns the camera by a screen or more.
/// The places are taken to be of the main screen, which is where the game's window is.
fn steps_of_the_pointer(
    time: Res<Time<Real>>,
    mut reports: MessageMutator<MouseMotion>,
    monitors: Query<&Monitor, With<PrimaryMonitor>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut pointing: Local<Pointing>,
    mut told: Local<bool>,
) {
    let screen = monitors
        .single()
        .map(|screen| UVec2::new(screen.physical_width, screen.physical_height))
        .or_else(|_| windows.single().map(Window::physical_size));
    let Ok(screen) = screen else {
        return;
    };
    let now = time.elapsed_secs();
    for report in reports.read() {
        let step = pointing.step(now, report.delta, screen.as_vec2());
        if step != report.delta && !*told {
            *told = true;
            info!("bgjs: the mouse arrives as places on the screen, not as steps (a remote desktop, a tablet): the game is given the steps between them");
        }
        report.delta = step;
    }
}
