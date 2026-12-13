//! The program: benilla's world viewer, composed from the engine's public pieces the way
//! `benilla_world::worldview::run` composes its own, since that function takes no plugins.

use bevy::prelude::*;

use benilla_world::build_id::BuildId;
use benilla_world::{bgwin, boot};

use crate::camera::{self, ViewStart, WARSONG_MAP};
use crate::hud::HudPlugin;
use crate::jumps::JumpsPlugin;
use crate::keys;
use crate::load::{LoadInputs, LoadPlugin};
use crate::markers::MarkersPlugin;
use crate::overlay::OverlayPlugin;
use crate::pick::PickPlugin;

/// Builds and runs the simulator; `build` is the launcher shim's compile-time git stamp.
pub fn run(build: BuildId) -> AppExit {
    benilla_formats::set_project_folder(build.project_dir);

    // The engine reads `$WOW_MAP` at startup and falls back to Eastern Kingdoms; this program's
    // map is Warsong Gulch, so it names it before any thread is up to read the environment.
    if std::env::var_os("WOW_MAP").is_none() {
        std::env::set_var("WOW_MAP", WARSONG_MAP.to_string());
    }
    let map = std::env::var("WOW_MAP")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(WARSONG_MAP);
    let demo = demo_run();

    let mut app = App::new();
    app.insert_resource(build);
    let eye = view_eye();
    // An eye's own place is also the place the map is loaded around.
    let start = eye.map_or_else(|| view_start(map, demo), |eye| eye.at);
    app.insert_resource(ViewStart(start));
    if let Some(eye) = eye {
        app.insert_resource(eye);
    }
    // The collision set is read for the same map and from the same folder the engine draws.
    app.insert_resource(LoadInputs {
        demo,
        data: benilla_formats::wow_data(),
        map: Some(map),
        around: [start[0], start[1]],
        today: crate::load::today_folder(),
    });

    // `BGJS_CHECK[=seconds]`: run for a bounded time, name every ECS fault, exit non-zero on any.
    let check = check_seconds();
    if let Some(secs) = check {
        app.set_error_handler(record_fault);
        app.insert_resource(CheckDeadline(secs))
            .add_systems(Update, end_check);
    }

    // The `mpq://` source must be registered before `AssetPlugin` (in `DefaultPlugins`) builds.
    match benilla_formats::wow_data() {
        Some(data_dir) => {
            if let Err(e) = benilla_assets::register_mpq_source(&mut app, &data_dir) {
                eprintln!("bgjs: mpq:// source unavailable ({e:#})");
            }
        }
        None => eprintln!(
            "bgjs: no 1.12.1 Data folder found; set WOW_DATA to one. Looked in {:?}",
            benilla_formats::candidates()
        ),
    }

    // A run that ends by itself opens unfocused and below other windows, as benilla's probes do.
    let shot = std::env::var_os("BGJS_SHOT").is_some();
    let background = bgwin::background_run() || check.is_some() || shot;
    app.add_plugins(boot::tuned_default_plugins(Window {
        title: "bgjs".into(),
        resolution: std::env::var("WOW_WIN")
            .ok()
            .and_then(|v| {
                let (w, h) = v.split_once('x')?;
                Some(UVec2::new(w.parse().ok()?, h.parse().ok()?))
            })
            .unwrap_or(if check.is_some() && !shot {
                UVec2::new(640, 360)
            } else {
                UVec2::new(1600, 900)
            })
            .into(),
        focused: !background,
        window_level: if background {
            bevy::window::WindowLevel::AlwaysOnBottom
        } else {
            bevy::window::WindowLevel::Normal
        },
        ..default()
    }))
    .add_plugins(benilla_world::thread_qos::ThreadQosPlugin)
    .add_plugins(bgwin::BgWinPlugin)
    .add_plugins(benilla_world::mac_quit::MacQuitPlugin);

    // The engine's whole plugin group, and the one thing it needs told: there is a world.
    app.add_plugins(benilla_world::world_plugins::WorldPlugins);
    app.insert_resource(benilla_world::schedule::WorldLive(true));

    app.add_plugins(camera::plugin)
        .add_plugins(LoadPlugin)
        .add_plugins(OverlayPlugin)
        .add_plugins(PickPlugin)
        .add_plugins(crate::character::CharacterPlugin)
        .add_plugins(MarkersPlugin { map, demo })
        .add_plugins(HudPlugin { map, demo });
    if !demo {
        // The jump file is the one the full client reads, where its state folder is known.
        let dir = std::env::var_os("BENILLA_HOME")
            .filter(|home| !home.is_empty())
            .map_or_else(crate::markers::folder, std::path::PathBuf::from);
        app.add_plugins(JumpsPlugin {
            dir: Some(dir),
            toggle: KeyCode::KeyJ,
            page: KeyCode::KeyK,
            in_game: false,
        });
    }
    if std::env::var_os("BGJS_KEYS").is_some() {
        app.add_systems(
            PreUpdate,
            keys::scripted_keys.after(bevy::input::InputSystems),
        );
    }
    if shot {
        app.add_systems(Update, shoot_and_exit);
    }

    // After `AssetPlugin`: the loaders go into the live `AssetServer`.
    benilla_assets::register_asset_loaders(&mut app);

    let exit = app.run();
    match check {
        Some(_) => report_check(exit),
        None => exit,
    }
}

/// `BGJS_DEMO=1`: show the built-in demo scene, which needs no game data.
pub(crate) fn demo_run() -> bool {
    std::env::var("BGJS_DEMO").as_deref() == Ok("1")
}

/// `BGJS_AT=<x>,<y>[,<z>]` in WoW world yards, else the map's default start.
fn view_start(map: u32, demo: bool) -> [f32; 3] {
    match std::env::var("BGJS_AT") {
        Err(_) => camera::default_start(map, demo),
        Ok(v) => camera::parse_at(&v).unwrap_or_else(|| {
            warn!("bgjs: BGJS_AT wants `x,y[,z]`; opening at the default start");
            camera::default_start(map, demo)
        }),
    }
}

/// `BGJS_EYE=<x>,<y>,<z>,<heading>,<pitch>`: where the camera itself stands and how it looks.
fn view_eye() -> Option<camera::Eye> {
    let v = std::env::var("BGJS_EYE").ok()?;
    let eye = camera::parse_eye(&v);
    if eye.is_none() {
        warn!("bgjs: BGJS_EYE wants `x,y,z,heading,pitch`; opening as without it");
    }
    eye
}

/// `BGJS_CHECK` in seconds: unset is off, bare or unparseable is [`CHECK_SECS_DEFAULT`].
fn check_seconds() -> Option<f32> {
    let v = std::env::var("BGJS_CHECK").ok()?;
    Some(v.trim().parse().unwrap_or(CHECK_SECS_DEFAULT))
}

const CHECK_SECS_DEFAULT: f32 = 10.0;

/// Wall-clock seconds the check runs for.
#[derive(Resource)]
struct CheckDeadline(f32);

/// Every distinct fault the check saw. A `static` because Bevy's error handler is a bare `fn`.
static FAULTS: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

fn record_fault(error: bevy::ecs::error::BevyError, ctx: bevy::ecs::error::ErrorContext) {
    let entry = format!("{} `{}`: {error}", ctx.kind(), ctx.name());
    warn!("bgjs: {entry}");
    FAULTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(entry);
}

fn end_check(
    time: Res<Time<bevy::time::Real>>,
    deadline: Res<CheckDeadline>,
    mut exit: MessageWriter<AppExit>,
) {
    if time.elapsed_secs() >= deadline.0 {
        exit.write(AppExit::Success);
    }
}

/// Prints the check's verdict and makes it the process exit code.
fn report_check(exit: AppExit) -> AppExit {
    let faults = FAULTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if faults.is_empty() {
        println!("BGJS_CHECK ok");
        return exit;
    }
    for f in faults.iter() {
        println!("BGJS_CHECK fault {f}");
    }
    println!("BGJS_CHECK {} fault(s)", faults.len());
    AppExit::error()
}

/// `BGJS_SHOT=<png>` (at `BGJS_SHOT_AT` seconds, default 8) writes one frame and exits two
/// seconds later: the write is asynchronous, and an immediate exit loses the PNG.
fn shoot_and_exit(
    time: Res<Time>,
    mut commands: Commands,
    mut fired_at: Local<Option<f32>>,
    mut exit: MessageWriter<AppExit>,
) {
    let at = std::env::var("BGJS_SHOT_AT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8.0);
    match *fired_at {
        None if time.elapsed_secs() >= at => {
            let path = std::env::var("BGJS_SHOT").unwrap_or_default();
            info!("bgjs: writing {path}");
            commands
                .spawn(bevy::render::view::screenshot::Screenshot::primary_window())
                .observe(bevy::render::view::screenshot::save_to_disk(path));
            *fired_at = Some(time.elapsed_secs());
        }
        Some(t) if time.elapsed_secs() >= t + 2.0 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}
