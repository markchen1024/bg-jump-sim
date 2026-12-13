//! The character: a body to run and jump with in the world the overlay shows. Enter puts it
//! down where the screen's centre points and takes it away again; while it is there the keys
//! and the mouse drive it the way they drive a character in the game, and the camera circles it.
//!
//! The rules it moves by are the 1.12.1 client's as benilla has them. They have not been checked
//! against today's game, and the screen says so for as long as a character is out.

pub mod effects;
pub mod input;
pub mod practice;
pub mod view;

use std::f32::consts::{PI, TAU};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use avian3d::prelude::Collider;
use bevy::camera::visibility::RenderLayers;
use bevy::input::mouse::{AccumulatedMouseMotion, MouseWheel};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use benilla_assets::coords::{bevy_to_wow, wow_to_bevy};
use benilla_world::collision::WorldCollision;
use benilla_world::schedule::WorldStage;
use bgjs_move::consts::{CAPSULE_HEIGHT, CAPSULE_RADIUS};
use bgjs_move::{pilot_step, Body, Outcome, Pilot, Rules, SetCollider, Speeds};

use crate::camera::ViewCam;
use crate::keys::{self, CharacterAction};
use crate::load::CollisionWorld;
use crate::pick::{self, PickIndexRes};

use effects::{Effects, Note};
use practice::{Recorder, SavePoint};
use view::Orbit;

/// Whether the free camera flies or a character is being played.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    #[default]
    Fly,
    Character,
}

/// Where the colliders a character is stopped by stand.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Colliders {
    /// There is no collision set to make them from.
    #[default]
    None,
    /// Being made, or made and not yet in the search trees.
    Building,
    Ready,
}

/// The simulated frames a second the mover steps at.
pub const SIM_FPS_DEFAULT: f32 = 60.0;
/// How far above the point it is put at the feet start, so the body settles onto the face.
const PLACE_LIFT: f32 = 0.1;
/// How far under the head the camera's pivot is.
const PIVOT_BELOW_HEAD: f32 = 0.3;
/// How far below the lowest face of the set a body is taken to have left the world.
const FELL_OUT_BELOW: f32 = 50.0;
/// The step of the run speed set by hand, in percent.
const MANUAL_STEP: f32 = 5.0;

/// The rules a character moves by, from what the run says of the pixel clip (`BGJS_PIXEL_CLIP`):
/// with it, unless the run says `0` or `off`. Without it none of the graveyard jumps can be
/// tried, and the screen says of a body it holds that the rule is a guess.
pub fn rules_for(setting: Option<&str>) -> Rules {
    match setting.map(str::trim) {
        Some("0" | "off") => Rules::default(),
        _ => Rules::pixel_clip(),
    }
}

/// The character and everything that goes with one.
#[derive(Resource)]
pub struct Character {
    pub pilot: Pilot,
    pub orbit: Orbit,
    pub effects: Effects,
    pub recorder: Recorder,
    /// The spot saved to come back to.
    pub save: Option<SavePoint>,
    /// Where the character was last put down.
    pub placed_at: SavePoint,
    /// What the last simulated step came to.
    pub outcome: Outcome,
    pub sim_fps: f32,
    /// What the effects file had to be told about.
    pub file_notes: Vec<Note>,
    /// What the last key did.
    pub message: Option<Note>,
    /// Where the camera sits this frame.
    eye: Vec3,
    /// The feet a step ago, to draw between steps.
    drawn_from: Vec3,
    carry: f32,
    /// A jump pressed in a frame that owed no step.
    jump_pending: bool,
    shape: Collider,
    /// What the camera sweeps from the head outward to see what is in its way.
    probe: Collider,
    /// The rules the body moves by, kept through every putting down.
    rules: Rules,
}

impl Character {
    fn new(effects: Effects, file_notes: Vec<Note>, rules: Rules) -> Self {
        let nowhere = SavePoint {
            pos: Vec3::ZERO,
            yaw: 0.0,
        };
        Self {
            pilot: Pilot::default(),
            orbit: Orbit::behind(0.0),
            effects,
            recorder: Recorder::default(),
            save: None,
            placed_at: nowhere,
            outcome: Outcome::default(),
            sim_fps: SIM_FPS_DEFAULT,
            file_notes,
            message: None,
            eye: Vec3::ZERO,
            drawn_from: Vec3::ZERO,
            carry: 0.0,
            jump_pending: false,
            shape: bgjs_move::body_shape(),
            probe: Collider::sphere(0.15),
            rules,
        }
    }

    /// Stands the body at `at`, still, with whatever flight it was in forgotten.
    fn put(&mut self, at: SavePoint) {
        let mut body = Body::at(at.pos);
        body.rules = self.rules;
        self.pilot = Pilot { body, yaw: at.yaw };
        self.orbit.yaw = at.yaw;
        self.outcome = Outcome::default();
        self.recorder.reset();
        self.drawn_from = at.pos;
        self.eye = view::eye(&self.orbit, self.pivot(at.pos), None);
        self.carry = 0.0;
        self.jump_pending = false;
    }

    /// The point the camera circles, for feet at `feet`.
    fn pivot(&self, feet: Vec3) -> Vec3 {
        feet + Vec3::Y * (CAPSULE_HEIGHT - PIVOT_BELOW_HEAD)
    }

    /// Where the feet are drawn: between the last two steps, by how far into the next the
    /// frame is.
    pub fn drawn_feet(&self) -> Vec3 {
        let along = (self.carry * self.sim_fps).clamp(0.0, 1.0);
        self.drawn_from.lerp(self.pilot.body.pos, along)
    }

    /// Keeps where the body stands as the spot to come back to. A body in the air has no spot:
    /// one saved in a fall would be a place to fall from again.
    fn save_spot(&mut self) {
        if self.pilot.body.airborne {
            self.message = say("站稳了才能存点", "A spot can be saved only while standing");
            return;
        }
        self.save = Some(SavePoint {
            pos: self.pilot.body.pos,
            yaw: self.pilot.yaw,
        });
        self.message = say("存点了，按 R 回来", "Spot saved; R comes back to it");
    }

    /// Back to the saved spot, or with none saved to where the character was put down.
    fn come_back(&mut self) {
        self.put(self.save.unwrap_or(self.placed_at));
        self.message = if self.save.is_some() {
            say("回到存点", "Back at the saved spot")
        } else {
            say(
                "还没存过点，回到放下的地方",
                "No spot saved; back where it was put",
            )
        };
    }

    /// The run speed now, in yards a second.
    pub fn run_speed(&self) -> f32 {
        Speeds::with_run_scale(self.effects.run_scale()).run
    }
}

/// An angle brought within half a circle either way.
fn wrapped(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

/// The lowest height in the collision set, in Bevy's up: under it there is nothing to land on.
#[derive(Resource, Clone, Copy)]
struct WorldFloor(f32);

/// Scripted runs say where the character is as they go.
#[derive(Resource, Clone, Copy)]
struct Narrate(bool);

pub struct CharacterPlugin;

impl Plugin for CharacterPlugin {
    fn build(&self, app: &mut App) {
        let (effects, notes) = effects::load(&effects::path());
        for note in &notes {
            info!("bgjs: {}", note.en);
        }
        app.init_resource::<Mode>()
            .init_resource::<Colliders>()
            .insert_resource(Character::new(
                effects,
                notes,
                rules_for(std::env::var("BGJS_PIXEL_CLIP").ok().as_deref()),
            ))
            .insert_resource(WorldFloor(0.0))
            .insert_resource(Narrate(std::env::var_os("BGJS_KEYS").is_some()))
            .add_systems(Startup, spawn_stand_in)
            .add_systems(
                Update,
                (build_colliders, bgjs_move::exclude_engine_colliders),
            )
            .add_systems(
                Update,
                (
                    character_keys,
                    drive_character.run_if(playing),
                    seat_camera.run_if(playing),
                )
                    .chain()
                    .in_set(WorldStage::Input),
            )
            .add_systems(Update, (show_stand_in, draw_practice, narrate));
    }
}

fn playing(mode: Res<Mode>) -> bool {
    *mode == Mode::Character
}

type Built = (Vec<Collider>, f32);

/// A new collision set gets new colliders, made on a thread of their own: sorting a
/// battleground's faces into search trees takes seconds. Until they are in the trees no
/// character can be put down, and one that was out is taken away.
fn build_colliders(
    mut commands: Commands,
    world: Option<Res<CollisionWorld>>,
    old: Query<Entity, With<SetCollider>>,
    fixed: Res<Time<Fixed>>,
    mut state: ResMut<Colliders>,
    mut mode: ResMut<Mode>,
    mut floor: ResMut<WorldFloor>,
    mut pending: Local<Option<Receiver<Built>>>,
    mut spawned_at: Local<Option<Duration>>,
) {
    let Some(world) = world else { return };
    if world.is_changed() {
        for entity in &old {
            commands.entity(entity).despawn();
        }
        *mode = Mode::Fly;
        *spawned_at = None;
        let set = world.0.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let started = std::thread::Builder::new()
            .name("bgjs-colliders".into())
            .spawn(move || {
                let lowest = set
                    .faces
                    .iter()
                    .flat_map(|f| f.v)
                    .map(|corner| corner[2])
                    .fold(f32::MAX, f32::min);
                // The receiver is gone only when the app is, and then nobody wants this.
                let _ = tx.send((bgjs_move::colliders(&set), lowest));
            });
        match started {
            Ok(_) => {
                *pending = Some(rx);
                *state = Colliders::Building;
            }
            Err(e) => {
                error!("bgjs: the colliders' thread did not start: {e}");
                *state = Colliders::None;
            }
        }
        return;
    }
    if *state != Colliders::Building {
        return;
    }
    if let Some(rx) = pending.as_ref() {
        match rx.try_recv() {
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                error!("bgjs: the colliders' thread stopped without an answer");
                *pending = None;
                *state = Colliders::None;
            }
            Ok((colliders, lowest)) => {
                *pending = None;
                floor.0 = lowest;
                let count = bgjs_move::spawn_colliders(&mut commands, colliders);
                info!("bgjs: {count} colliders for the character, lowest face at {lowest:.1}");
                *spawned_at = Some(fixed.elapsed());
            }
        }
    } else if let Some(at) = *spawned_at {
        // The physics step that runs on the fixed clock takes new colliders into its search
        // trees; two of its ticks on, they answer a query.
        if fixed.elapsed() >= at + fixed.timestep() * 2 {
            *state = Colliders::Ready;
            info!("bgjs: the character's colliders are ready");
        }
    }
}

fn say(zh: impl Into<String>, en: impl Into<String>) -> Option<Note> {
    Some(Note {
        zh: zh.into(),
        en: en.into(),
    })
}

/// The character's keys that are not movement: put down and take away, effects, the run speed
/// by hand, the saved spot.
fn character_keys(
    keys: Res<ButtonInput<KeyCode>>,
    colliders: Res<Colliders>,
    world: Option<Res<CollisionWorld>>,
    index: Option<Res<PickIndexRes>>,
    cam: Query<(&Transform, &ViewCam)>,
    mut mode: ResMut<Mode>,
    mut character: ResMut<Character>,
) {
    let c = &mut *character;
    if keys.just_pressed(KeyCode::F12) {
        let path = effects::path();
        let (effects, notes) = effects::load(&path);
        c.effects = effects;
        c.file_notes = notes;
    }
    for action in keys
        .get_just_pressed()
        .filter_map(|k| keys::character_action(*k))
    {
        match (action, *mode) {
            (CharacterAction::Toggle, Mode::Character) => {
                *mode = Mode::Fly;
                c.message = None;
                info!("bgjs: back to flying");
            }
            (CharacterAction::Toggle, Mode::Fly) => {
                let (Colliders::Ready, Some(world), Ok((xf, view))) =
                    (*colliders, world.as_ref(), cam.single())
                else {
                    c.message = say(
                        "角色用的碰撞体还没准备好，稍等再按 Enter",
                        "The character's colliders are not ready yet; press Enter again shortly",
                    );
                    continue;
                };
                // The screen's centre looks along the camera's own forward.
                let hit = index.as_ref().and_then(|index| {
                    pick::pick(
                        &world.0,
                        &index.0,
                        &|_| true,
                        bevy_to_wow(xf.translation),
                        bevy_to_wow(*xf.forward()),
                    )
                });
                let pos = match hit {
                    Some(hit) => wow_to_bevy(hit.point) + Vec3::Y * PLACE_LIFT,
                    None => xf.translation,
                };
                let at = SavePoint { pos, yaw: view.yaw };
                c.orbit = Orbit::behind(view.yaw);
                c.put(at);
                c.placed_at = at;
                c.message = None;
                *mode = Mode::Character;
                let w = bevy_to_wow(pos);
                info!(
                    "bgjs: character put at wow ({:.2}, {:.2}, {:.2})",
                    w[0], w[1], w[2]
                );
            }
            (_, Mode::Fly) => {}
            (CharacterAction::Effect(key), Mode::Character) => {
                if let Some(note) = c.effects.press(key) {
                    info!("bgjs: effect: {}", note.en);
                    c.message = Some(note);
                }
            }
            (CharacterAction::ManualDown | CharacterAction::ManualUp, Mode::Character) => {
                let by = if action == CharacterAction::ManualUp {
                    MANUAL_STEP
                } else {
                    -MANUAL_STEP
                };
                c.effects.nudge_manual(by);
                let percent = c.effects.manual_percent;
                c.message = say(
                    format!("手动调跑速：{percent:+.0}%"),
                    format!("Run speed by hand: {percent:+.0}%"),
                );
            }
            (CharacterAction::Save, Mode::Character) => {
                c.save_spot();
                if let Some(note) = &c.message {
                    info!("bgjs: {}", note.en);
                }
            }
            (CharacterAction::Return, Mode::Character) => {
                c.come_back();
                info!("bgjs: character put back");
            }
        }
    }
}

/// One frame of playing: the mouse and wheel move the camera, the keys drive the body through
/// as many simulated steps as the frame owes, and the camera finds its place.
fn drive_character(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    floor: Res<WorldFloor>,
    world: WorldCollision,
    mut wheel: MessageReader<MouseWheel>,
    mut window: Query<&mut CursorOptions, With<PrimaryWindow>>,
    mut character: ResMut<Character>,
) {
    let c = &mut *character;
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
        c.orbit.drag(motion.delta);
    }
    for ev in wheel.read() {
        c.orbit.distance = view::zoomed(c.orbit.distance, ev.y);
    }

    let mut controls = input::controls(&keys, &buttons);
    c.jump_pending |= controls.jump;
    let steps = input::steps_owed(&mut c.carry, time.delta_secs(), c.sim_fps);
    let dt = 1.0 / c.sim_fps;
    for _ in 0..steps {
        c.effects.tick(dt);
        c.pilot.body.slow_fall = c.effects.slow_fall();
        let speeds = Speeds::with_run_scale(c.effects.run_scale());
        controls.jump = std::mem::take(&mut c.jump_pending);
        // The right button turns the body to where the camera looks, as the game does.
        controls.mouse_yaw = if controls.steer_by_mouse {
            wrapped(c.orbit.yaw - c.pilot.yaw)
        } else {
            0.0
        };
        let (from, faced) = (c.pilot.body.pos, c.pilot.yaw);
        c.outcome = pilot_step(
            &mut c.pilot,
            &controls,
            &speeds,
            &world,
            &c.shape,
            Duration::from_secs_f32(dt),
        );
        c.drawn_from = from;
        if !controls.steer_by_mouse {
            // A turn by the keys carries the camera round with the body.
            c.orbit.yaw += wrapped(c.pilot.yaw - faced);
        }
        let body = &c.pilot.body;
        let had = c.recorder.trails.len();
        let before = c.recorder.last;
        c.recorder
            .feed(body.pos, body.horiz_vel.length(), !body.airborne, dt);
        if c.recorder.last != before || c.recorder.trails.len() != had {
            if let Some(j) = c.recorder.last {
                info!(
                    "bgjs: flight: rise {:.2} drop {:.2} across {:.2} in {:.2} s from {:.2} yd/s",
                    j.rise, j.drop, j.across, j.seconds, j.take_off_speed
                );
            }
        }
        if c.pilot.body.pos.y < floor.0 - FELL_OUT_BELOW {
            c.come_back();
            c.message = say("掉出了地图，放回原处", "Fell out of the world; put back");
            info!("bgjs: the character fell out of the world and was put back");
            break;
        }
    }
    c.orbit.yaw = wrapped(c.orbit.yaw);

    let pivot = c.pivot(c.drawn_feet());
    let out = view::outward(&c.orbit);
    let blocked = world
        .cast_mover(&c.probe, pivot, out * c.orbit.distance, 0.0)
        .map(|hit| hit.distance);
    c.eye = view::eye(&c.orbit, pivot, blocked);
}

/// The camera goes where the character's frame put it, and the free camera's own record of the
/// way it looks follows, so flying resumes from here.
fn seat_camera(character: Res<Character>, mut cam: Query<(&mut Transform, &mut ViewCam)>) {
    let Ok((mut xf, mut cam)) = cam.single_mut() else {
        return;
    };
    xf.translation = character.eye;
    xf.rotation = view::rotation(&character.orbit);
    cam.yaw = character.orbit.yaw;
    cam.pitch = character.orbit.pitch;
}

/// The body drawn in place of a character: the collision body's own size, see-through.
#[derive(Component)]
struct StandIn;

fn spawn_stand_in(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Colours in the world pass's own lane, as the overlay's are.
    let skin = |r: f32, g: f32, b: f32, a: f32| StandardMaterial {
        base_color: Color::linear_rgba(r, g, b, a),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    };
    let layers = RenderLayers::from_layers(&[0, 1]);
    let body = meshes.add(Capsule3d::new(
        CAPSULE_RADIUS,
        CAPSULE_HEIGHT - 2.0 * CAPSULE_RADIUS,
    ));
    // A block at the chest, out in front: which way the body faces.
    let nose = meshes.add(Cuboid::new(0.12, 0.12, 0.45));
    commands
        .spawn((
            StandIn,
            Mesh3d(body),
            // Orange: no class of face is drawn in it.
            MeshMaterial3d(materials.add(skin(1.0, 0.45, 0.1, 0.7))),
            layers.clone(),
            Transform::default(),
            Visibility::Hidden,
        ))
        .with_child((
            Mesh3d(nose),
            MeshMaterial3d(materials.add(skin(1.0, 1.0, 1.0, 0.95))),
            layers,
            Transform::from_xyz(0.0, CAPSULE_HEIGHT * 0.2, -(CAPSULE_RADIUS + 0.2)),
        ));
}

fn show_stand_in(
    mode: Res<Mode>,
    character: Res<Character>,
    mut stand_in: Query<(&mut Transform, &mut Visibility), With<StandIn>>,
) {
    let Ok((mut xf, mut visibility)) = stand_in.single_mut() else {
        return;
    };
    let want = if *mode == Mode::Character {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    if *visibility != want {
        *visibility = want;
    }
    if *mode == Mode::Character {
        xf.translation = character.drawn_feet() + Vec3::Y * (CAPSULE_HEIGHT * 0.5);
        xf.rotation = Quat::from_rotation_y(character.pilot.yaw);
    }
}

/// The paths of the last flights, the one in progress, and the saved spot.
fn draw_practice(mut gizmos: Gizmos, mode: Res<Mode>, character: Res<Character>) {
    if *mode != Mode::Character {
        return;
    }
    let past = Color::linear_rgb(0.55, 0.75, 1.0);
    let now = Color::linear_rgb(1.0, 1.0, 1.0);
    let saved = Color::linear_rgb(0.3, 1.0, 0.4);
    for trail in &character.recorder.trails {
        gizmos.linestrip(trail.iter().copied(), past);
    }
    gizmos.linestrip(character.recorder.trail.iter().copied(), now);
    if let Some(at) = character.save {
        for axis in [Vec3::X, Vec3::Z] {
            gizmos.line(at.pos - axis * 0.6, at.pos + axis * 0.6, saved);
        }
        gizmos.line(at.pos, at.pos + Vec3::Y * 2.0, saved);
    }
}

/// In a scripted run, a line a second on where the character is.
fn narrate(
    time: Res<Time>,
    on: Res<Narrate>,
    mode: Res<Mode>,
    character: Res<Character>,
    mut last: Local<f32>,
) {
    if !on.0 || *mode != Mode::Character || time.elapsed_secs() - *last < 1.0 {
        return;
    }
    *last = time.elapsed_secs();
    let w = bevy_to_wow(character.pilot.body.pos);
    info!(
        "bgjs: character at wow ({:.2}, {:.2}, {:.2}) yaw {:.2} {} run {:.2} yd/s",
        w[0],
        w[1],
        w[2],
        character.pilot.yaw,
        if character.pilot.body.airborne {
            "in the air"
        } else {
            "standing"
        },
        character.run_speed(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn character() -> Character {
        Character::new(Effects::defaults(), Vec::new(), Rules::default())
    }

    #[test]
    fn a_character_moves_by_the_pixel_clip_unless_the_run_says_not() {
        assert_eq!(rules_for(None), Rules::pixel_clip());
        assert_eq!(rules_for(Some("1")), Rules::pixel_clip());
        assert_eq!(rules_for(Some("0")), Rules::default());
        assert_eq!(rules_for(Some(" off ")), Rules::default());
    }

    #[test]
    fn a_character_put_down_keeps_the_rules_it_was_made_with() {
        let mut c = Character::new(Effects::defaults(), Vec::new(), Rules::pixel_clip());
        let placed = SavePoint {
            pos: Vec3::new(1.0, 0.0, 1.0),
            yaw: 0.0,
        };
        c.put(placed);
        c.placed_at = placed;
        assert_eq!(c.pilot.body.rules, Rules::pixel_clip());
        c.come_back();
        assert_eq!(c.pilot.body.rules, Rules::pixel_clip());
    }

    #[test]
    fn an_angle_is_brought_within_half_a_turn() {
        assert!((wrapped(TAU + 0.25) - 0.25).abs() < 1e-5);
        assert!((wrapped(-TAU - 0.25) + 0.25).abs() < 1e-5);
        assert!((wrapped(PI + 0.1) - (0.1 - PI)).abs() < 1e-5);
        assert_eq!(wrapped(0.5), 0.5);
    }

    #[test]
    fn a_spot_is_saved_only_while_standing() {
        let mut c = character();
        c.put(SavePoint {
            pos: Vec3::new(1.0, 2.0, 3.0),
            yaw: 0.5,
        });
        c.pilot.body.airborne = true;
        c.save_spot();
        assert_eq!(c.save, None, "a spot in the air is nowhere to come back to");
        assert!(c.message.is_some());

        c.pilot.body.airborne = false;
        c.save_spot();
        assert_eq!(
            c.save,
            Some(SavePoint {
                pos: Vec3::new(1.0, 2.0, 3.0),
                yaw: 0.5
            })
        );
    }

    #[test]
    fn coming_back_is_to_the_saved_spot_or_to_where_it_was_put() {
        let mut c = character();
        let placed = SavePoint {
            pos: Vec3::new(1.0, 0.0, 1.0),
            yaw: 0.0,
        };
        c.put(placed);
        c.placed_at = placed;
        c.pilot.body.pos = Vec3::new(9.0, 4.0, 9.0);
        c.pilot.body.vel_y = -30.0;
        c.pilot.body.airborne = true;
        c.come_back();
        assert_eq!(
            c.pilot.body,
            Body::at(placed.pos),
            "still, and on no flight"
        );

        let saved = SavePoint {
            pos: Vec3::new(5.0, 1.0, 5.0),
            yaw: 1.0,
        };
        c.save = Some(saved);
        c.come_back();
        assert_eq!(c.pilot.body.pos, saved.pos);
        assert_eq!(c.pilot.yaw, 1.0);
        assert_eq!(c.orbit.yaw, 1.0, "the camera comes round behind");
    }

    #[test]
    fn the_body_is_drawn_between_its_last_two_steps() {
        let mut c = character();
        c.put(SavePoint {
            pos: Vec3::ZERO,
            yaw: 0.0,
        });
        c.pilot.body.pos = Vec3::new(0.0, 0.0, -1.0);
        c.carry = 0.5 / c.sim_fps;
        assert!((c.drawn_feet().z + 0.5).abs() < 1e-4);
        c.carry = 0.0;
        assert_eq!(c.drawn_feet(), Vec3::ZERO);
    }
}
