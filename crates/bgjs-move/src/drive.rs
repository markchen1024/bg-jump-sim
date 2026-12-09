//! From held keys to a step of the mover: which way the body faces, which way it goes and how
//! fast. The rules are those of benilla's player controller
//! (`benilla-app/src/player/controller.rs` at 913e527), which notes where the 1.12.1 client has
//! each of them.

use std::f32::consts::{PI, TAU};
use std::time::Duration;

use avian3d::prelude::Collider;
use benilla_world::collision::WorldCollision;
use bevy::prelude::*;

use crate::body::{Body, Intent, Outcome};
use crate::consts::{RUN_BACK_SPEED, RUN_SPEED, TURN_RATE, TURN_RATE_MOVING, WALK_SPEED};
use crate::mover::step;

/// What is held for one step. With `steer_by_mouse` (the right button down) `left` and `right`
/// strafe; without it they turn the body.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Controls {
    pub forward: bool,
    pub back: bool,
    pub left: bool,
    pub right: bool,
    pub steer_by_mouse: bool,
    /// Jump: true in the step the key went down, not while it stays down.
    pub jump: bool,
    /// How far the mouse turned the body in this step, in radians, leftward positive.
    pub mouse_yaw: f32,
}

/// The speeds a body moves at, in yards a second, and its keyboard turn rate in radians a second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speeds {
    pub run: f32,
    pub run_back: f32,
    pub walk: f32,
    pub turn_rate: f32,
}

impl Speeds {
    /// A player with nothing on it: run 7, backpedal 4.5, walk 2.5, half a circle a second.
    pub fn stock() -> Self {
        Self {
            run: RUN_SPEED,
            run_back: RUN_BACK_SPEED,
            walk: WALK_SPEED,
            turn_rate: TURN_RATE,
        }
    }

    /// [`Self::stock`] with the run alone scaled, as a speed effect scales it: the server sends
    /// each speed apart, and an effect on the run leaves the backpedal and the walk be.
    pub fn with_run_scale(scale: f32) -> Self {
        Self {
            run: RUN_SPEED * scale,
            ..Self::stock()
        }
    }
}

/// A body and the way it faces: `yaw` turns about +Y, leftward positive, 0 facing north (−Z).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pilot {
    pub body: Body,
    pub yaw: f32,
}

/// The facing after one step of `dt` seconds. The keys turn at the turn rate, three quarters of
/// it while `slowed`: translating or in the air (`flags & 0x200f`, `0x7c5c73`). The mouse turns
/// by what it moved, and while it steers the keys do not turn. Kept within half a circle either
/// way of north.
pub fn turned(yaw: f32, c: &Controls, s: &Speeds, slowed: bool, dt: f32) -> f32 {
    let mut turn = c.mouse_yaw;
    if !c.steer_by_mouse {
        let keys = f32::from(u8::from(c.left)) - f32::from(u8::from(c.right));
        let rate = s.turn_rate * if slowed { TURN_RATE_MOVING } else { 1.0 };
        turn += keys * rate * dt;
    }
    if turn == 0.0 {
        return yaw;
    }
    (yaw + turn + PI).rem_euclid(TAU) - PI
}

/// What the held keys ask of the mover, facing `yaw`. One step in each axis's sign, so a diagonal
/// is a direction and no faster. The speed is `CMovement::GetCurrentSpeed`'s (`0x7c4c90`): the
/// run, or backward the lesser of backpedal and run; the push in the air is the lesser of walk
/// and run.
pub fn intent(yaw: f32, c: &Controls, s: &Speeds) -> Intent {
    let facing = Quat::from_rotation_y(yaw);
    let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z).normalize_or_zero();
    let forward = flat(facing * Vec3::NEG_Z);
    let right = flat(facing * Vec3::X);
    let along = i32::from(c.forward) - i32::from(c.back);
    let aside = if c.steer_by_mouse {
        i32::from(c.right) - i32::from(c.left)
    } else {
        0
    };
    let dir = forward * along as f32 + right * aside as f32;
    Intent {
        dir,
        speed: if along < 0 {
            s.run_back.min(s.run)
        } else {
            s.run
        },
        jump: c.jump,
        nudge_speed: s.walk.min(s.run),
    }
}

/// One step of a piloted body: turn, then move the way it now faces.
pub fn pilot_step(
    pilot: &mut Pilot,
    c: &Controls,
    s: &Speeds,
    world: &WorldCollision<'_, '_>,
    shape: &Collider,
    dt: Duration,
) -> Outcome {
    let translating = intent(pilot.yaw, c, s).dir != Vec3::ZERO;
    let slowed = translating || pilot.body.airborne;
    pilot.yaw = turned(pilot.yaw, c, s, slowed, dt.as_secs_f32());
    step(&mut pilot.body, world, shape, &intent(pilot.yaw, c, s), dt)
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};
    use std::time::Duration;

    use super::*;
    use crate::consts::{RUN_BACK_SPEED, RUN_SPEED, TURN_RATE_MOVING, WALK_SPEED};
    use crate::testkit::{self, flat, ledge};
    use crate::{body_shape, Body};

    const DT: f32 = 1.0 / 60.0;

    fn tick() -> Duration {
        Duration::from_secs_f32(DT)
    }

    fn held(set: impl Fn(&mut Controls)) -> Controls {
        let mut c = Controls::default();
        set(&mut c);
        c
    }

    /// A pilot settled on `tris` at `at`, facing north.
    fn fly(
        tris: Vec<testkit::Tri>,
        at: Vec3,
        speeds: Speeds,
        script: impl Fn(usize, &mut Pilot) -> Controls + Send + Sync + 'static,
        steps: usize,
    ) -> Vec<(Pilot, crate::Outcome)> {
        let mut app = testkit::world(&tris);
        testkit::run(&mut app, move |world| {
            let shape = body_shape();
            let mut pilot = Pilot {
                body: Body::at(at),
                yaw: 0.0,
            };
            for _ in 0..20 {
                pilot_step(
                    &mut pilot,
                    &Controls::default(),
                    &speeds,
                    world,
                    &shape,
                    tick(),
                );
            }
            (0..steps)
                .map(|i| {
                    let controls = script(i, &mut pilot);
                    let outcome = pilot_step(&mut pilot, &controls, &speeds, world, &shape, tick());
                    (pilot.clone(), outcome)
                })
                .collect()
        })
    }

    #[test]
    fn a_keyboard_turn_is_half_a_circle_a_second_and_slower_on_the_move() {
        let s = Speeds::stock();
        let left = held(|c| c.left = true);
        let right = held(|c| c.right = true);
        let after =
            |c: &Controls, slowed: bool| (0..30).fold(0.0, |yaw, _| turned(yaw, c, &s, slowed, DT));
        assert!((after(&left, false) - FRAC_PI_2).abs() < 1e-4);
        assert!((after(&right, false) + FRAC_PI_2).abs() < 1e-4);
        assert!((after(&left, true) - FRAC_PI_2 * TURN_RATE_MOVING).abs() < 1e-4);
    }

    #[test]
    fn the_facing_stays_within_half_a_circle_either_way() {
        let s = Speeds::stock();
        let left = held(|c| c.left = true);
        let yaw = (0..600).fold(0.0, |yaw, _| turned(yaw, &left, &s, false, DT));
        assert!((-PI..=PI).contains(&yaw), "{yaw}");
    }

    #[test]
    fn a_and_d_strafe_only_while_the_mouse_steers() {
        let s = Speeds::stock();
        let keys = held(|c| c.left = true);
        assert_eq!(intent(0.0, &keys, &s).dir, Vec3::ZERO);
        assert!(turned(0.0, &keys, &s, false, DT) > 0.0);

        let mouse = held(|c| {
            c.left = true;
            c.steer_by_mouse = true;
        });
        // Facing north, left is west.
        assert!((intent(0.0, &mouse, &s).dir - Vec3::NEG_X).length() < 1e-6);
        assert_eq!(turned(0.0, &mouse, &s, false, DT), 0.0);
        // And the mouse turns the body by what it moved, at once.
        let swung = held(|c| {
            c.steer_by_mouse = true;
            c.mouse_yaw = 0.3;
        });
        assert!((turned(0.0, &swung, &s, true, DT) - 0.3).abs() < 1e-6);
    }

    #[test]
    fn forward_is_the_way_the_body_faces() {
        let s = Speeds::stock();
        let forward = held(|c| c.forward = true);
        assert!((intent(0.0, &forward, &s).dir - Vec3::NEG_Z).length() < 1e-6);
        // A quarter turn to the left of north is west.
        assert!((intent(FRAC_PI_2, &forward, &s).dir - Vec3::NEG_X).length() < 1e-6);
    }

    #[test]
    fn backing_up_is_slower_and_a_speed_effect_does_not_help_it() {
        let fast = Speeds::with_run_scale(1.7);
        let forward = held(|c| c.forward = true);
        let back = held(|c| c.back = true);
        assert!((intent(0.0, &forward, &fast).speed - RUN_SPEED * 1.7).abs() < 1e-5);
        assert_eq!(intent(0.0, &back, &fast).speed, RUN_BACK_SPEED);
        assert!((intent(0.0, &back, &fast).dir - Vec3::Z).length() < 1e-6);
        // Slowed below the backpedal, backing up is no faster than running.
        let slow = Speeds::with_run_scale(0.1);
        assert!((intent(0.0, &back, &slow).speed - RUN_SPEED * 0.1).abs() < 1e-6);
        // The push a standing jump may be given is the walk's, or the run's when that is less.
        assert_eq!(intent(0.0, &forward, &fast).nudge_speed, WALK_SPEED);
        assert!((intent(0.0, &forward, &slow).nudge_speed - RUN_SPEED * 0.1).abs() < 1e-6);
    }

    #[test]
    fn opposite_keys_cancel() {
        let s = Speeds::stock();
        let both_ways = held(|c| {
            c.forward = true;
            c.back = true;
        });
        assert_eq!(intent(0.0, &both_ways, &s).dir, Vec3::ZERO);
        let both_turns = held(|c| {
            c.left = true;
            c.right = true;
        });
        assert_eq!(turned(0.4, &both_turns, &s, false, DT), 0.4);
        let both_strafes = held(|c| {
            c.left = true;
            c.right = true;
            c.steer_by_mouse = true;
        });
        assert_eq!(intent(0.0, &both_strafes, &s).dir, Vec3::ZERO);
    }

    #[test]
    fn a_diagonal_is_no_faster() {
        let diagonal = |_: usize, _: &mut Pilot| {
            held(|c| {
                c.forward = true;
                c.right = true;
                c.steer_by_mouse = true;
            })
        };
        let rows = fly(
            flat(40.0),
            Vec3::new(0.0, 0.05, 0.0),
            Speeds::stock(),
            diagonal,
            60,
        );
        let went = rows[59].0.body.pos.xz().length();
        assert!(
            (went - RUN_SPEED).abs() < 0.05,
            "went {went} yd in a second"
        );
        // North-east: equal parts north (−Z) and east (+X).
        let end = rows[59].0.body.pos;
        assert!(
            (end.x + end.z).abs() < 0.01 && end.x > 0.0,
            "ended at {end}"
        );
    }

    #[test]
    fn turning_in_the_air_does_not_bend_the_jump() {
        let script = |i: usize, _: &mut Pilot| {
            held(|c| {
                c.forward = true;
                c.jump = i == 20;
                // From the take-off on, the mouse swings the body a quarter turn left.
                if (21..51).contains(&i) {
                    c.steer_by_mouse = true;
                    c.mouse_yaw = FRAC_PI_2 / 30.0;
                }
            })
        };
        let rows = fly(
            flat(60.0),
            Vec3::new(0.0, 0.05, 30.0),
            Speeds::stock(),
            script,
            60,
        );
        let off = rows.iter().position(|(_, o)| o.jumped).expect("a take-off");
        let last_in_air = rows
            .iter()
            .rposition(|(p, _)| p.body.airborne)
            .expect("a flight");
        assert!(last_in_air > off + 30, "still flying when the turn is done");
        let aside = (rows[last_in_air].0.body.pos.x - rows[off].0.body.pos.x).abs();
        assert!(aside < 0.01, "the jump bent {aside} yd aside");
        assert!(
            (rows[last_in_air].0.yaw - FRAC_PI_2).abs() < 1e-3,
            "and the body did turn"
        );
    }

    #[test]
    fn a_keyboard_turn_is_slower_in_the_air() {
        let script = |i: usize, _: &mut Pilot| {
            held(|c| {
                c.jump = i == 0;
                c.left = (1..31).contains(&i);
            })
        };
        let rows = fly(
            flat(20.0),
            Vec3::new(0.0, 0.05, 0.0),
            Speeds::stock(),
            script,
            31,
        );
        assert!(rows[30].0.body.airborne);
        assert!((rows[30].0.yaw - FRAC_PI_2 * TURN_RATE_MOVING).abs() < 1e-3);
    }

    /// Ten seconds of everything: running, backing up, turns by key and by mouse, strafes, jumps,
    /// a ledge to climb and drop from, and slow fall switched on and off.
    fn medley(i: usize, pilot: &mut Pilot) -> Controls {
        pilot.body.slow_fall = (i / 150) % 2 == 1;
        let by_mouse = (i / 100) % 2 == 1;
        Controls {
            forward: i % 200 < 150,
            back: (300..330).contains(&i),
            left: i % 90 < 20,
            right: i % 130 > 110,
            steer_by_mouse: by_mouse,
            jump: i % 70 == 5,
            mouse_yaw: if by_mouse {
                0.01 * ((i % 7) as f32 - 3.0)
            } else {
                0.0
            },
        }
    }

    #[test]
    fn a_hundred_replays_agree() {
        let run = || {
            fly(
                ledge(0.9),
                Vec3::new(0.3, 0.05, 6.0),
                Speeds::stock(),
                medley,
                600,
            )
        };
        let first = run();
        // The medley does move the body about, or agreeing would say nothing.
        let moved = (first[599].0.body.pos - first[0].0.body.pos).length();
        assert!(
            moved > 3.0 && first.iter().any(|(_, o)| o.jumped),
            "moved {moved}"
        );
        for replay in 1..100 {
            assert!(run() == first, "replay {replay} differs");
        }
    }
}
