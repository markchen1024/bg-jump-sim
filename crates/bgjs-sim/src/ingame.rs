//! The collision faces inside benilla's full client: the game plays as it is, on a server, and
//! the faces of the map the player stands on are drawn over it when asked for.
//!
//! The viewer (`crate::app`) knows its map before it opens. Here the server names it, and
//! names another at every port, so the set follows [`CurrentMap`]. It is read only once the
//! faces are switched on: a session that never asks for them reads nothing.

use bevy::camera::visibility::RenderLayers;
use bevy::camera::{CameraOutputMode, ClearColorConfig, MsaaWriteback};
use bevy::prelude::*;
use bevy::render::render_resource::BlendState;
use bevy::render::view::Msaa;

use benilla_assets::coords::bevy_to_wow;
use benilla_world::schedule::WorldLive;
use benilla_world::view::WorldCamera;
use benilla_world::world_map::CurrentMap;

use crate::load::{CollisionWorld, LoadInputs, LoadPlugin, LoadState};
use crate::overlay::{OverlayPart, OverlayPlugin};
use crate::style::OverlayStyle;
use crate::text::{self, t, UiFont};

/// The map whose set is to be read now, if any: the one the player is on, once the faces are
/// asked for in a live world and that map's set is not the one already asked for.
pub fn map_to_load(on: bool, live: bool, current: u32, held: Option<u32>) -> Option<u32> {
    (on && live && held != Some(current)).then_some(current)
}

/// Where the players' pixel clip stands in the full client: the rule that rests a body let go in
/// the air on a steep face, a guess from recordings ([`bgjs_move::Rules::pixel_clip`]).
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Clip {
    /// The body moves by benilla's rules alone.
    #[default]
    Off,
    On,
    /// On, and the body is at rest on a steep face by it now.
    Held,
}

impl Clip {
    /// From whether the rule is on and whether it holds the body now.
    pub fn of(on: bool, held: bool) -> Self {
        match (on, held) {
            (false, _) => Self::Off,
            (true, false) => Self::On,
            (true, true) => Self::Held,
        }
    }
}

/// The one line the full client carries on screen: that neither its rules nor its buildings are
/// today's game's, where the faces stand, and where the pixel clip does while it is on. The body here meets the 1.12.1 buildings and
/// props, whatever `BGJS_TODAY` names: in Warsong Gulch today's client has others
/// ([`bgjs_collision::today`]), air walls among them.
pub fn banner(cjk: bool, on: bool, state: &LoadState, clip: Clip) -> String {
    let faces = match state {
        _ if !on => t(cjk, "关", "off").to_string(),
        LoadState::Waiting | LoadState::Loading => t(cjk, "读取中…", "reading…").to_string(),
        LoadState::Ready => t(cjk, "开", "on").to_string(),
        LoadState::NoData => t(cjk, "没有游戏数据", "no game data").to_string(),
        LoadState::Failed(why) => format!("{}（{why}）", t(cjk, "失败", "failed")),
    };
    let clip = match clip {
        Clip::Off => "",
        Clip::On => t(
            cjk,
            " · 卡墙：开（推测的规则）",
            " · pixel clip: on (a guessed rule)",
        ),
        Clip::Held => t(
            cjk,
            " · 卡墙：卡住了（推测的规则）",
            " · pixel clip: stuck (a guessed rule)",
        ),
    };
    format!(
        "{} · {}{faces}{clip}",
        t(
            cjk,
            "bg-jump-sim · 未校准：跳跃规则和建筑碰撞都是 1.12.1 的，和现在的游戏不全一样",
            "bg-jump-sim · UNCALIBRATED: the jump rules and the buildings' collision are 1.12.1's, \
             not all as today's game has them",
        ),
        t(cjk, "F2 碰撞面：", "F2 faces: "),
    )
}

/// The overlay for benilla's full client, added through `benilla_app::run_with`.
pub struct InGamePlugin;

impl Plugin for InGamePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(LoadInputs {
            demo: false,
            data: benilla_formats::wow_data(),
            map: None,
            around: [0.0, 0.0],
            // The faces drawn here are the ones the body meets, and the engine builds those
            // from the 1.12.1 archives.
            today: None,
        })
        .add_plugins(LoadPlugin)
        .add_plugins(OverlayPlugin);
        // The game opens as the game: the faces are off until F2, unless the run names a style.
        if std::env::var_os("BGJS_STYLE").is_none() {
            app.insert_resource(OverlayStyle {
                on: false,
                ..default()
            });
        }
        app.init_resource::<Clip>()
            .add_systems(Startup, spawn_banner)
            .add_systems(Update, (follow_map, update_banner));
    }
}

/// Keeps the set asked for the one of the map the player is on.
pub fn follow_map(
    mut commands: Commands,
    style: Res<OverlayStyle>,
    live: Option<Res<WorldLive>>,
    map: Option<Res<CurrentMap>>,
    camera: Query<&Transform, With<WorldCamera>>,
    mut inputs: ResMut<LoadInputs>,
    mut state: ResMut<LoadState>,
    parts: Query<Entity, With<OverlayPart>>,
    mut held: Local<Option<u32>>,
) {
    let Some(current) = map.map(|m| m.0) else {
        return;
    };
    let live = live.is_some_and(|l| l.0);
    let Some(next) = map_to_load(style.on, live, current, *held) else {
        return;
    };
    *held = Some(next);
    // A map too big to read whole is read around where the player is now.
    if let Ok(at) = camera.single() {
        let at = bevy_to_wow(at.translation);
        inputs.around = [at[0], at[1]];
    }
    inputs.map = Some(next);
    *state = LoadState::Waiting;
    // What the map before left behind is another map's.
    commands.remove_resource::<CollisionWorld>();
    for part in &parts {
        commands.entity(part).despawn();
    }
}

/// The banner's words.
#[derive(Component)]
struct BannerText;

/// The camera the banner is drawn through, over everything the game drew.
#[derive(Component)]
pub(crate) struct BannerCamera;

/// Above the game's own cameras.
const BANNER_CAMERA_ORDER: isize = 10_000;

/// A layer nothing of the game's is on.
const BANNER_LAYER: usize = 29;

const BANNER_SIZE: f32 = 17.0;
const BANNER_COLOR: Color = Color::srgb(1.0, 0.82, 0.30);

fn spawn_banner(mut commands: Commands, mut fonts: Option<ResMut<Assets<Font>>>) {
    let font = text::choose_font(fonts.as_deref_mut());
    // A camera of its own, named as the banner's target: the game's default UI camera is left
    // to the game.
    let camera = commands
        .spawn((
            BannerCamera,
            Camera2d,
            Msaa::Off,
            RenderLayers::layer(BANNER_LAYER),
            Camera {
                order: BANNER_CAMERA_ORDER,
                clear_color: ClearColorConfig::Custom(Color::NONE),
                output_mode: CameraOutputMode::Write {
                    blend_state: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    clear_color: ClearColorConfig::None,
                },
                msaa_writeback: MsaaWriteback::Off,
                ..default()
            },
        ))
        .id();
    commands
        .spawn((
            UiTargetCamera(camera),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(2.0),
                left: Val::Px(0.0),
                width: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.02, 0.02, 0.04, 0.7)),
            ))
            .with_children(|strip| {
                strip.spawn((
                    BannerText,
                    Text::new(""),
                    TextFont {
                        font: font.handle.clone(),
                        font_size: BANNER_SIZE,
                        ..default()
                    },
                    TextColor(BANNER_COLOR),
                ));
            });
        });
    commands.insert_resource(font);
}

fn update_banner(
    font: Option<Res<UiFont>>,
    style: Res<OverlayStyle>,
    state: Res<LoadState>,
    clip: Res<Clip>,
    mut words: Query<&mut Text, With<BannerText>>,
) {
    let Some(font) = font else { return };
    let line = banner(font.cjk, style.on, &state, *clip);
    for mut text in &mut words {
        if text.0 != line {
            text.0.clone_from(&line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use benilla_assets::coords::wow_to_bevy;

    #[test]
    fn nothing_is_read_until_the_faces_are_asked_for_in_a_live_world() {
        // Off, or no world yet (the login screen): nothing.
        assert_eq!(map_to_load(false, true, 489, None), None);
        assert_eq!(map_to_load(true, false, 489, None), None);
        assert_eq!(map_to_load(true, true, 489, None), Some(489));
    }

    #[test]
    fn a_map_already_asked_for_is_left_alone_and_another_is_read() {
        assert_eq!(map_to_load(true, true, 489, Some(489)), None);
        assert_eq!(map_to_load(true, true, 1, Some(489)), Some(1));
        // Switching the faces off and porting away reads nothing until they are on again.
        assert_eq!(map_to_load(false, true, 1, Some(489)), None);
    }

    #[test]
    fn the_banner_always_says_the_rules_are_unchecked() {
        for on in [false, true] {
            for state in [
                LoadState::Waiting,
                LoadState::Loading,
                LoadState::Ready,
                LoadState::NoData,
                LoadState::Failed("x".into()),
            ] {
                assert!(
                    banner(true, on, &state, Clip::Off).contains("未校准")
                        && banner(true, on, &state, Clip::Off).contains("建筑碰撞"),
                    "{on} {state:?}"
                );
                assert!(
                    banner(false, on, &state, Clip::Off).contains("UNCALIBRATED")
                        && banner(false, on, &state, Clip::Off).contains("buildings"),
                    "{on} {state:?}"
                );
            }
        }
    }

    #[test]
    fn the_banner_says_the_pixel_clip_is_a_guess_while_it_is_on() {
        let off = banner(true, false, &LoadState::Ready, Clip::Off);
        assert!(!off.contains("卡墙"), "{off}");
        let on = banner(true, false, &LoadState::Ready, Clip::On);
        assert!(on.ends_with(" · 卡墙：开（推测的规则）"), "{on}");
        let held = banner(true, false, &LoadState::Ready, Clip::Held);
        assert!(held.ends_with(" · 卡墙：卡住了（推测的规则）"), "{held}");
        let en = banner(false, true, &LoadState::Ready, Clip::Held);
        assert!(
            en.ends_with(" · pixel clip: stuck (a guessed rule)"),
            "{en}"
        );
        let en = banner(false, true, &LoadState::Ready, Clip::On);
        assert!(en.ends_with(" · pixel clip: on (a guessed rule)"), "{en}");
    }

    #[test]
    fn the_pixel_clip_holds_a_body_only_while_it_is_on() {
        assert_eq!(Clip::of(false, false), Clip::Off);
        assert_eq!(Clip::of(false, true), Clip::Off);
        assert_eq!(Clip::of(true, false), Clip::On);
        assert_eq!(Clip::of(true, true), Clip::Held);
    }

    #[test]
    fn the_banner_says_where_the_faces_stand() {
        assert!(banner(true, false, &LoadState::Waiting, Clip::Off).contains("F2 碰撞面：关"));
        assert!(banner(true, true, &LoadState::Loading, Clip::Off).contains("F2 碰撞面：读取中"));
        assert!(banner(true, true, &LoadState::Ready, Clip::Off).contains("F2 碰撞面：开"));
        assert!(banner(true, true, &LoadState::NoData, Clip::Off).contains("没有游戏数据"));
        let failed = banner(
            true,
            true,
            &LoadState::Failed("no such map".into()),
            Clip::Off,
        );
        assert!(failed.contains("失败") && failed.contains("no such map"));
        // Off says off whatever was read before.
        assert!(banner(false, false, &LoadState::Ready, Clip::Off).contains("F2 faces: off"));
        assert!(banner(false, true, &LoadState::Ready, Clip::Off).contains("F2 faces: on"));
    }

    /// A data folder that is not there: a set that is asked for fails, and one that is not
    /// asked for leaves the load waiting.
    fn app(style: OverlayStyle) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(LoadInputs {
                demo: false,
                data: Some(std::env::temp_dir().join("bgjs-no-such-data-folder")),
                map: None,
                around: [0.0, 0.0],
                today: None,
            })
            .add_plugins(LoadPlugin)
            .insert_resource(style)
            .insert_resource(WorldLive(true))
            .insert_resource(CurrentMap(489))
            .add_systems(Update, follow_map);
        app
    }

    #[test]
    fn the_set_asked_for_is_the_one_of_the_map_the_player_is_on() {
        let mut app = app(OverlayStyle::default());
        let at = wow_to_bevy([1000.0, 1400.0, 350.0]);
        app.world_mut()
            .spawn((WorldCamera, Transform::from_translation(at)));
        app.update();
        app.update();
        let inputs = app.world().resource::<LoadInputs>().clone();
        assert_eq!(inputs.map, Some(489));
        assert!((inputs.around[0] - 1000.0).abs() < 0.01);
        assert!((inputs.around[1] - 1400.0).abs() < 0.01);
        // The load is under way, or has already found the folder missing.
        assert_ne!(*app.world().resource::<LoadState>(), LoadState::Waiting);
    }

    #[test]
    fn a_port_to_another_map_drops_the_old_faces_and_asks_for_the_new_ones() {
        let mut app = app(OverlayStyle::default());
        app.update();
        app.update();
        // What the old map left: its set and a drawn part.
        app.world_mut()
            .insert_resource(CollisionWorld(std::sync::Arc::new(
                bgjs_collision::CollisionSet::demo(),
            )));
        let part = app.world_mut().spawn(OverlayPart).id();

        app.world_mut().insert_resource(CurrentMap(1));
        app.update();
        app.update();
        assert_eq!(app.world().resource::<LoadInputs>().map, Some(1));
        assert!(app.world().get_resource::<CollisionWorld>().is_none());
        assert!(app.world().get_entity(part).is_err());
    }

    #[test]
    fn with_the_faces_off_nothing_is_asked_for() {
        let mut app = app(OverlayStyle {
            on: false,
            ..default()
        });
        app.update();
        app.update();
        assert_eq!(app.world().resource::<LoadInputs>().map, None);
        assert_eq!(*app.world().resource::<LoadState>(), LoadState::Waiting);
    }
}
