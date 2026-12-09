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
fn spawn_view_camera(mut commands: Commands, msaa: Res<view::MsaaSetting>, start: Res<ViewStart>) {
    let start = wow_to_bevy(start.0);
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
        Transform::from_translation(start + Vec3::new(0.0, OPEN_OFFSET, OPEN_OFFSET)),
        // Facing north and 45° down, which from that offset is straight at the start point.
        ViewCam {
            yaw: 0.0,
            pitch: -std::f32::consts::FRAC_PI_4,
            speed: 60.0,
        },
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
    xf.rotation = Quat::from_euler(EulerRot::YXZ, cam.yaw, cam.pitch, 0.0);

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
