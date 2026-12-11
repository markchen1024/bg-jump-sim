//! Getting the collision set into the program: from the archives on a thread of its own, or the
//! built-in demo scene.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;

use bevy::prelude::*;

use bgjs_collision::today::Folder;
use bgjs_collision::{CollisionSet, Scope};

/// The collision faces of the map on screen.
#[derive(Resource, Clone)]
pub struct CollisionWorld(pub Arc<CollisionSet>);

/// Where the collision set stands.
#[derive(Resource, Clone, PartialEq, Debug, Default)]
pub enum LoadState {
    /// Nothing decided yet.
    #[default]
    Waiting,
    /// There is no `Data` folder to read.
    NoData,
    Loading,
    Ready,
    /// The load ended with this reason.
    Failed(String),
}

/// What the load goes by, set once by whoever builds the app.
#[derive(Resource, Clone, Debug)]
pub struct LoadInputs {
    /// Show the built-in scene instead of a map.
    pub demo: bool,
    /// The 1.12.1 client's `Data` folder.
    pub data: Option<PathBuf>,
    /// The `Map.dbc` id to load.
    pub map: Option<u32>,
    /// Where the viewer opens, in WoW world yards: a map too big to load whole loads around it.
    pub around: [f32; 2],
    /// Where folders of today's client's files are kept, a folder for each map: a map that has
    /// one takes its buildings and props from it ([`bgjs_collision::today`]).
    pub today: Option<PathBuf>,
}

/// The folder `BGJS_TODAY` names, if it names one.
pub fn today_folder() -> Option<PathBuf> {
    folder_named(std::env::var_os(bgjs_collision::today::ENV))
}

fn folder_named(var: Option<std::ffi::OsString>) -> Option<PathBuf> {
    var.filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// How many tiles each way a map too big to load whole is loaded around the start point.
const AROUND_RADIUS_TILES: u32 = 1;

/// What to do at startup.
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    Demo,
    NoData,
    Load { data: PathBuf, map: u32 },
}

/// The startup decision, or `None` while the map is not yet known.
pub fn plan(demo: bool, data: Option<PathBuf>, map: Option<u32>) -> Option<Plan> {
    if demo {
        return Some(Plan::Demo);
    }
    let Some(data) = data else {
        return Some(Plan::NoData);
    };
    Some(Plan::Load { data, map: map? })
}

pub struct LoadPlugin;

impl Plugin for LoadPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LoadState>()
            .add_systems(Update, drive_load);
    }
}

type Loaded = Result<CollisionSet, String>;

/// Reads a map's collision set on its own archive chain, so the engine's is never held up.
fn load_from_archives(data: PathBuf, map: u32, around: [f32; 2], today: Option<PathBuf>) -> Loaded {
    // A folder that is named and is not there is said before anything is read: the 1.12.1
    // buildings are never passed off as today's.
    if let Some(kept) = today.as_ref().filter(|kept| !kept.is_dir()) {
        return Err(format!(
            "{} names {}, which is no folder",
            bgjs_collision::today::ENV,
            kept.display()
        ));
    }
    let mut chain = benilla_formats::open_chain(&data)
        .map_err(|e| format!("opening {}: {e:#}", data.display()))?;
    let dir = bgjs_collision::map_dir(&mut chain, map).map_err(|e| format!("{e:#}"))?;
    let mut folder = match &today {
        Some(kept) => Folder::of_map(kept, &dir).map_err(|e| format!("{e:#}"))?,
        None => None,
    };
    CollisionSet::load_with(
        &mut chain,
        &dir,
        Scope::Auto {
            wow_xy: around,
            radius_tiles: AROUND_RADIUS_TILES,
        },
        folder.as_mut(),
    )
    .map_err(|e| format!("{e:#}"))
}

fn drive_load(
    mut commands: Commands,
    inputs: Res<LoadInputs>,
    mut state: ResMut<LoadState>,
    mut pending: Local<Option<Receiver<Loaded>>>,
) {
    match *state {
        LoadState::Waiting => match plan(inputs.demo, inputs.data.clone(), inputs.map) {
            None => {}
            Some(Plan::Demo) => {
                let set = CollisionSet::demo();
                info!("bgjs: the demo scene, {} faces", set.faces.len());
                commands.insert_resource(CollisionWorld(Arc::new(set)));
                *state = LoadState::Ready;
            }
            Some(Plan::NoData) => *state = LoadState::NoData,
            Some(Plan::Load { data, map }) => {
                let (tx, rx) = std::sync::mpsc::channel();
                let around = inputs.around;
                let today = inputs.today.clone();
                let spawned = std::thread::Builder::new()
                    .name("bgjs-collision-load".into())
                    .stack_size(8 << 20)
                    .spawn(move || {
                        // The receiver is gone only when the app is, and then nobody wants this.
                        let _ = tx.send(load_from_archives(data, map, around, today));
                    });
                match spawned {
                    Ok(_) => {
                        *pending = Some(rx);
                        *state = LoadState::Loading;
                    }
                    Err(e) => *state = LoadState::Failed(format!("starting the loader: {e}")),
                }
            }
        },
        LoadState::Loading => {
            let Some(rx) = pending.as_ref() else {
                *state = LoadState::Failed("the loader was lost".into());
                return;
            };
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    *pending = None;
                    *state = LoadState::Failed("the loader stopped without an answer".into());
                }
                Ok(Err(why)) => {
                    *pending = None;
                    error!("bgjs: collision load failed: {why}");
                    *state = LoadState::Failed(why);
                }
                Ok(Ok(set)) => {
                    *pending = None;
                    let s = &set.stats;
                    info!(
                        "bgjs: {} — buildings and props of {}; {} tiles, {} chunks ({} \
                         impassable), {} buildings, faces: ground {} visible {} invisible {} \
                         fence {}; tree-unreachable {}, missing files {}, unreadable {}; ground \
                         unlike today's in {} chunks, unchecked in {} tiles",
                        set.map_dir,
                        set.objects_of.as_deref().unwrap_or("the 1.12.1 archives"),
                        s.tiles,
                        s.chunks,
                        s.impassable_chunks,
                        s.wmo_instances,
                        s.faces_by_class[0],
                        s.faces_by_class[1],
                        s.faces_by_class[2],
                        s.faces_by_class[3],
                        s.wmo_unreachable,
                        s.missing.len(),
                        s.failed.len(),
                        s.ground_unlike,
                        s.ground_unchecked,
                    );
                    commands.insert_resource(CollisionWorld(Arc::new(set)));
                    *state = LoadState::Ready;
                }
            }
        }
        LoadState::NoData | LoadState::Ready | LoadState::Failed(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    fn app_with(inputs: LoadInputs) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(inputs)
            .add_plugins(LoadPlugin);
        app
    }

    fn inputs(demo: bool, data: Option<&str>) -> LoadInputs {
        LoadInputs {
            demo,
            data: data.map(Into::into),
            map: Some(489),
            around: [0.0, 0.0],
            today: None,
        }
    }

    #[test]
    fn the_folder_of_todays_files_is_the_one_the_variable_names() {
        assert_eq!(folder_named(None), None);
        assert_eq!(folder_named(Some("".into())), None);
        assert_eq!(
            folder_named(Some("D:/today".into())),
            Some("D:/today".into())
        );
    }

    #[test]
    fn a_folder_of_todays_files_that_is_not_there_fails_the_load() {
        // The 1.12.1 buildings are not passed off as today's: the load says what is wrong.
        let nowhere = std::env::temp_dir().join("bgjs-no-such-data-folder");
        let today = std::env::temp_dir().join("bgjs-no-such-folder-of-todays-files");
        let why = load_from_archives(nowhere, 489, [0.0, 0.0], Some(today)).unwrap_err();
        assert!(why.contains("BGJS_TODAY"), "{why}");
    }

    #[test]
    fn no_data_is_a_state_not_a_panic() {
        assert!(matches!(plan(false, None, Some(489)), Some(Plan::NoData)));
        // The demo waits for nothing.
        assert!(matches!(plan(true, None, None), Some(Plan::Demo)));
        // With data, the map must be known first.
        assert!(plan(false, Some("D:/x".into()), None).is_none());
        assert!(matches!(
            plan(false, Some("D:/x".into()), Some(489)),
            Some(Plan::Load { map: 489, .. })
        ));
    }

    #[test]
    fn the_demo_world_becomes_ready() {
        let mut app = app_with(inputs(true, None));
        app.update();
        app.update();
        assert_eq!(*app.world().resource::<LoadState>(), LoadState::Ready);
        assert!(!app.world().resource::<CollisionWorld>().0.faces.is_empty());
    }

    #[test]
    fn a_run_with_no_data_says_so_and_loads_nothing() {
        let mut app = app_with(inputs(false, None));
        app.update();
        app.update();
        assert_eq!(*app.world().resource::<LoadState>(), LoadState::NoData);
        assert!(app.world().get_resource::<CollisionWorld>().is_none());
    }

    #[test]
    fn a_data_folder_that_cannot_be_opened_is_a_failure_with_its_reason() {
        let nowhere = std::env::temp_dir().join("bgjs-no-such-data-folder");
        let mut app = app_with(inputs(false, Some(nowhere.to_str().unwrap())));
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            app.update();
            let state = app.world().resource::<LoadState>().clone();
            if !matches!(state, LoadState::Waiting | LoadState::Loading) {
                let LoadState::Failed(why) = state else {
                    panic!("wanted a failure, got {state:?}");
                };
                assert!(!why.is_empty());
                break;
            }
            assert!(Instant::now() < deadline, "the load never finished");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(app.world().get_resource::<CollisionWorld>().is_none());
    }
}
