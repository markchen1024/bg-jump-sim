//! Where the viewer opens and how its free camera flies.

use bevy::camera::{PerspectiveProjection, Projection};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::render::view::Hdr;
use bevy::window::{CursorGrabMode, PrimaryWindow};

use benilla_assets::coords::wow_to_bevy;
use benilla_world::terrain_stream::SPAWN_XY;
use benilla_world::view;

/// Warsong Gulch's `Map.dbc` id, the map this program opens when `WOW_MAP` names none.
pub const WARSONG_MAP: u32 = 489;

/// Midfield of Warsong Gulch in WoW world yards, between the two bases.
pub(crate) const WARSONG_MIDFIELD: [f32; 3] = [1227.0, 1457.0, 330.0];

/// The look-at height when a position names no `z`, as in benilla's viewer.
const OPEN_Z: f32 = 100.0;

/// How far up or down the camera may look, in radians: just short of straight.
pub const PITCH_LIMIT: f32 = 1.54;

/// How far above and behind the start point the camera opens, in yards.
const OPEN_OFFSET: f32 = 60.0;

/// How fast the camera flies when it opens, in yards a second.
const OPEN_SPEED: f32 = 60.0;

/// `x,y[,z]` in WoW world yards; a missing `z` is [`OPEN_Z`].
pub fn parse_at(s: &str) -> Option<[f32; 3]> {
    let parts: Vec<&str> = s.split(',').collect();
    let mut c = [0.0, 0.0, OPEN_Z];
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    for (slot, part) in c.iter_mut().zip(&parts) {
        *slot = part.trim().parse().ok()?;
    }
    Some(c)
}

/// Where the camera itself stands when the viewer opens and which way it looks (`BGJS_EYE`): for
/// a still taken from a place that is known, to set beside a recording of the same spot.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    /// In WoW world yards.
    pub at: [f32; 3],
    /// The way it looks, in degrees: 0 north, 90 west.
    pub heading: f32,
    /// Degrees above the level, below it when negative.
    pub pitch: f32,
}

/// `x,y,z,heading,pitch`: five numbers.
pub fn parse_eye(s: &str) -> Option<Eye> {
    let n: Vec<f32> = s
        .split(',')
        .map(|part| part.trim().parse().ok())
        .collect::<Option<_>>()?;
    let [x, y, z, heading, pitch] = n[..] else {
        return None;
    };
    Some(Eye {
        at: [x, y, z],
        heading,
        pitch,
    })
}

impl Eye {
    /// The camera's place in Bevy's axes and its state.
    fn pose(&self) -> (Vec3, ViewCam) {
        // A camera with no turn looks north, and its yaw turns it to the west as a heading does.
        let cam = ViewCam {
            yaw: self.heading.to_radians(),
            pitch: self.pitch.to_radians().clamp(-PITCH_LIMIT, PITCH_LIMIT),
            speed: OPEN_SPEED,
        };
        (wow_to_bevy(self.at), cam)
    }
}

/// The way a camera in that state is turned.
fn rotation(cam: &ViewCam) -> Quat {
    Quat::from_euler(EulerRot::YXZ, cam.yaw, cam.pitch, 0.0)
}

/// Where the viewer opens on `map` when nothing says otherwise: the demo scene on its practice
/// yard, a run-up south of the crate a character must jump onto, so that Enter and then W and
/// Space try a jump; Warsong Gulch at midfield; and any other map at benilla's own boot anchor.
pub fn default_start(map: u32, demo: bool) -> [f32; 3] {
    if demo {
        [-14.0, -30.5, 0.0]
    } else if map == WARSONG_MAP {
        WARSONG_MIDFIELD
    } else {
        [SPAWN_XY.0, SPAWN_XY.1, OPEN_Z]
    }
}

/// The point the viewer opens looking at, in WoW world yards.
#[derive(Resource, Clone, Copy, Debug)]
pub struct ViewStart(pub [f32; 3]);

/// The free camera's state: `yaw` and `pitch` are the truth, the transform's rotation follows.
#[derive(Component, Clone, Copy, Debug)]
pub struct ViewCam {
    pub yaw: f32,
    pub pitch: f32,
    pub speed: f32,
}

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<crate::character::Mode>()
        .add_systems(
            Startup,
            spawn_view_camera.after(benilla_assets::AssetSet::Open),
        )
        .add_systems(
            Update,
            // The free camera flies only while no character is being played.
            fly.in_set(benilla_world::schedule::WorldStage::Input)
                .run_if(|mode: Res<crate::character::Mode>| *mode == crate::character::Mode::Fly),
        );
}

/// The world camera, with the components benilla's viewer gives its own.
fn spawn_view_camera(
    mut commands: Commands,
    msaa: Res<view::MsaaSetting>,
    start: Res<ViewStart>,
    eye: Option<Res<Eye>>,
) {
    // Above and behind the start point, facing north and 45° down, which from that offset is
    // straight at it; or where and as an eye says.
    let (at, cam) = eye.map_or_else(
        || {
            let over = wow_to_bevy(start.0) + Vec3::new(0.0, OPEN_OFFSET, OPEN_OFFSET);
            let pitch = -std::f32::consts::FRAC_PI_4;
            (
                over,
                ViewCam {
                    yaw: 0.0,
                    pitch,
                    speed: OPEN_SPEED,
                },
            )
        },
        |eye| eye.pose(),
    );
    commands.spawn((
        Camera3d::default(),
        view::WorldCamera,
        msaa.level(),
        Projection::from(PerspectiveProjection {
            far: view::CAM_FAR,
            near: view::NEARCLIP_DEFAULT,
            fov: view::world_fovy(16.0 / 9.0),
            ..default()
        }),
        Hdr,
        Tonemapping::None,
        benilla_world::ffx_glow::FfxGlow::WORLD,
        Transform::from_translation(at).with_rotation(rotation(&cam)),
        cam,
    ));
}

/// WASD, Space and C fly, a right or left drag looks, Ctrl boosts, the wheel sets speed: the
/// controls of benilla's viewer.
fn fly(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    mut wheel: MessageReader<bevy::input::mouse::MouseWheel>,
    mut window: Query<&mut bevy::window::CursorOptions, With<PrimaryWindow>>,
    mut cam: Query<(&mut Transform, &mut ViewCam)>,
) {
    let Ok((mut xf, mut cam)) = cam.single_mut() else {
        return;
    };

    let looking = buttons.pressed(MouseButton::Right) || buttons.pressed(MouseButton::Left);
    if let Ok(mut cursor) = window.single_mut() {
        let want = if looking {
            CursorGrabMode::Locked
        } else {
            CursorGrabMode::None
        };
        if cursor.grab_mode != want {
            cursor.grab_mode = want;
            cursor.visible = !looking;
        }
    }
    if looking {
        const LOOK: f32 = 0.003;
        cam.yaw -= motion.delta.x * LOOK;
        cam.pitch = (cam.pitch - motion.delta.y * LOOK).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }
    xf.rotation = rotation(&cam);

    for ev in wheel.read() {
        cam.speed = (cam.speed * (1.0 + ev.y * 0.1)).clamp(1.0, 2000.0);
    }

    let mut dir = Vec3::ZERO;
    if keys.pressed(KeyCode::KeyW) {
        dir += *xf.forward();
    }
    if keys.pressed(KeyCode::KeyS) {
        dir += *xf.back();
    }
    if keys.pressed(KeyCode::KeyA) {
        dir += *xf.left();
    }
    if keys.pressed(KeyCode::KeyD) {
        dir += *xf.right();
    }
    if keys.pressed(KeyCode::Space) {
        dir += Vec3::Y;
    }
    if keys.pressed(KeyCode::KeyC) {
        dir -= Vec3::Y;
    }
    if dir != Vec3::ZERO {
        let boost = if keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight) {
            5.0
        } else {
            1.0
        };
        xf.translation += dir.normalize() * cam.speed * boost * time.delta_secs();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_eye_is_five_numbers_a_place_and_a_way_to_look() {
        let eye = parse_eye("1476, 1530, 352, 220, -20").unwrap();
        assert_eq!(
            eye,
            Eye {
                at: [1476.0, 1530.0, 352.0],
                heading: 220.0,
                pitch: -20.0
            }
        );
        assert_eq!(
            parse_eye("1476,1530,352"),
            None,
            "a place alone is BGJS_AT's"
        );
        assert_eq!(parse_eye("1,2,3,4,5,6"), None);
        assert_eq!(parse_eye("1,2,3,west,5"), None);
    }

    #[test]
    fn an_eye_stands_where_it_says_and_looks_along_its_heading() {
        use benilla_assets::coords::bevy_to_wow;
        let looks = |heading: f32, pitch: f32| {
            let (at, cam) = Eye {
                at: [10.0, 20.0, 30.0],
                heading,
                pitch,
            }
            .pose();
            assert_eq!(bevy_to_wow(at), [10.0, 20.0, 30.0]);
            bevy_to_wow(rotation(&cam) * Vec3::NEG_Z)
        };
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-4);
        assert!(
            near(looks(0.0, 0.0), [1.0, 0.0, 0.0]),
            "north: {:?}",
            looks(0.0, 0.0)
        );
        assert!(
            near(looks(90.0, 0.0), [0.0, 1.0, 0.0]),
            "west: {:?}",
            looks(90.0, 0.0)
        );
        assert!(
            near(looks(180.0, 0.0), [-1.0, 0.0, 0.0]),
            "south: {:?}",
            looks(180.0, 0.0)
        );
        let down = looks(0.0, -30.0);
        assert!(
            (down[2] + 0.5).abs() < 1e-4 && down[0] > 0.8,
            "30 degrees down: {down:?}"
        );
        // Straight up or down is held just short of it, as a drag of the mouse is.
        let (_, cam) = Eye {
            at: [0.0; 3],
            heading: 0.0,
            pitch: -90.0,
        }
        .pose();
        assert_eq!(cam.pitch, -PITCH_LIMIT);
    }

    #[test]
    fn parse_at_reads_two_or_three_numbers() {
        assert_eq!(parse_at("1227, 1457"), Some([1227.0, 1457.0, 100.0]));
        assert_eq!(parse_at("1,2,3"), Some([1.0, 2.0, 3.0]));
        assert_eq!(parse_at("nonsense"), None);
        assert_eq!(parse_at("1,2,3,4"), None);
    }

    #[test]
    fn warsong_opens_at_midfield() {
        assert_eq!(default_start(489, false), [1227.0, 1457.0, 330.0]);
        // The demo opens on the practice yard, a run-up south of the crate to jump onto.
        assert_eq!(default_start(489, true), [-14.0, -30.5, 0.0]);
    }
}
