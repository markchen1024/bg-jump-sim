//! A route run with nobody at the keys: a body goes through the route's points in order, straight
//! at each, and jumps at the ones that say so. What it comes to is what a player who ran and
//! jumped exactly so would get from the mover's rules: a way to ask whether a jump spot can be
//! done, and where a drawn route stops being true.

use std::time::Duration;

use avian3d::prelude::Collider;
use benilla_world::collision::WorldCollision;
use bevy::prelude::*;

use crate::body::{Body, Intent, Rules};
use crate::drive::Speeds;
use crate::mover::step;

/// One point of a route.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leg {
    /// Where to run to, in Bevy's axes. Only its place on the map steers; its height is for
    /// whoever compares the run with it.
    pub to: Vec3,
    /// Jump on getting there, toward the next point.
    pub hop: bool,
    /// The keys are let go on the way there, a moment after the jump toward it: the point is got
    /// to where the body next stands still, wherever that is.
    pub let_go: bool,
}

/// A place to start from and the points to go through.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub start: Vec3,
    pub legs: Vec<Leg>,
    pub speeds: Speeds,
    /// The rules the body moves by.
    pub rules: Rules,
}

/// What a run of a route came to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flown {
    /// The feet after every step, the settling at the start left out.
    pub path: Vec<Vec3>,
    /// Where each jump left the ground.
    pub took_off: Vec<Vec3>,
    /// Where the body first stood again after each of them.
    pub landed: Vec<Vec3>,
    /// How many of the route's points were got to, in order.
    pub reached: usize,
    /// Where the body was as it got to each of them. A point counts by its place on the map
    /// alone, so one run under or flown over counts too: the height here tells them apart.
    pub passed: Vec<Vec3>,
    /// Where the body was when the run ended.
    pub end: Vec3,
    /// Standing when the run ended, and not still falling when the time ran out.
    pub standing: bool,
    pub seconds: f32,
}

/// Steps a body is given to come to rest where it is put, before the route begins.
const SETTLE_STEPS: usize = 30;
/// Steps a body must stand after the last point for the run to count as ended there.
const REST_STEPS: usize = 6;
/// Steps the keys of a jump stay down before a hand lets them go, the take-off's among them:
/// players' recordings show two to five frames at 60 a second.
const HELD_STEPS: usize = 3;

/// Runs `route` in `world`, a step every `tick`, for no longer than `limit` seconds. A body that
/// is stopped short of a point keeps pushing at it until the time is up, and the answer says how
/// many points it got to.
pub fn fly(
    route: &Route,
    world: &WorldCollision<'_, '_>,
    shape: &Collider,
    tick: Duration,
    limit: f32,
) -> Flown {
    let dt = tick.as_secs_f32();
    let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z);
    let mut body = Body {
        rules: route.rules,
        ..Body::at(route.start)
    };
    for _ in 0..SETTLE_STEPS {
        step(&mut body, world, shape, &Intent::default(), tick);
    }

    let mut flown = Flown::default();
    let mut jump_due = false;
    let mut in_flight = false;
    // Steps the keys have been down since the last take-off.
    let mut held = 0;
    let mut rested = 0;
    while flown.seconds < limit {
        let target = route.legs.get(flown.reached);
        // On the way to a point come to with the keys let go, they are down only to take off
        // and for the moment after.
        let hands_off =
            target.is_some_and(|leg| leg.let_go) && !jump_due && !(in_flight && held < HELD_STEPS);
        let intent = match target {
            Some(leg) if !hands_off => Intent {
                dir: flat(leg.to - body.pos),
                speed: route.speeds.run,
                jump: jump_due && !body.airborne,
                nudge_speed: route.speeds.walk.min(route.speeds.run),
            },
            _ => Intent::default(),
        };
        let from = body.pos;
        let was_due = jump_due;
        let outcome = step(&mut body, world, shape, &intent, tick);
        flown.seconds += dt;
        flown.path.push(body.pos);
        if outcome.jumped {
            jump_due = false;
            in_flight = true;
            held = 1;
            flown.took_off.push(from);
        } else if in_flight && outcome.grounded {
            in_flight = false;
            flown.landed.push(body.pos);
        } else if in_flight && !hands_off {
            held += 1;
        }

        let Some(leg) = target else {
            // Past the last point: the run ends once the body has stood a moment.
            rested = if outcome.grounded { rested + 1 } else { 0 };
            if rested >= REST_STEPS {
                break;
            }
            continue;
        };
        // A point is got to within a step's travel of it, on the map: a body carried past it in
        // the air turns back for it once it stands. One come to with the keys let go is got to
        // where the body stands once its jump is over, wherever that is.
        let got_there = if leg.let_go {
            !was_due && outcome.grounded
        } else {
            flat(leg.to - body.pos).length() <= route.speeds.run * dt
        };
        if got_there {
            flown.reached += 1;
            flown.passed.push(body.pos);
            jump_due = leg.hop;
        }
    }
    flown.end = body.pos;
    flown.standing = !body.airborne;
    flown
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body_shape;
    use crate::consts::{GRAVITY, JUMP_SPEED, RUN_SPEED};
    use crate::testkit::{self, flat, ledge, ramp};

    fn run(tris: Vec<testkit::Tri>, route: Route, limit: f32) -> Flown {
        let mut app = testkit::world(&tris);
        testkit::run(&mut app, move |world| {
            fly(
                &route,
                world,
                &body_shape(),
                Duration::from_secs_f32(1.0 / 60.0),
                limit,
            )
        })
    }

    fn to(x: f32, y: f32, z: f32) -> Leg {
        Leg {
            to: Vec3::new(x, y, z),
            hop: false,
            let_go: false,
        }
    }

    /// A point come to with the keys let go.
    fn rest(x: f32, y: f32, z: f32) -> Leg {
        Leg {
            let_go: true,
            ..to(x, y, z)
        }
    }

    /// From 3 yd south of a 55° ramp's foot: a jump a yard short of it, and the keys let go.
    fn at_the_ramp(more: Vec<Leg>, rules: Rules) -> Flown {
        let mut legs = vec![hop(0.0, 0.0, 1.0)];
        legs.extend(more);
        let route = Route {
            start: Vec3::new(0.0, 0.05, 3.0),
            legs,
            speeds: Speeds::stock(),
            rules,
        };
        run(ramp(55.0), route, 10.0)
    }

    fn hop(x: f32, y: f32, z: f32) -> Leg {
        Leg {
            hop: true,
            ..to(x, y, z)
        }
    }

    fn level_gap(a: Vec3, b: Vec3) -> f32 {
        Vec3::new(a.x - b.x, 0.0, a.z - b.z).length()
    }

    #[test]
    fn a_route_over_level_ground_ends_at_its_last_point() {
        let route = Route {
            start: Vec3::new(0.0, 0.05, 0.0),
            legs: vec![to(0.0, 0.0, -10.0), to(5.0, 0.0, -10.0)],
            speeds: Speeds::stock(),
            rules: Rules::default(),
        };
        let flown = run(flat(50.0), route, 10.0);
        assert_eq!(flown.reached, 2);
        assert!(flown.standing);
        assert!(
            level_gap(flown.end, Vec3::new(5.0, 0.0, -10.0)) < 0.15,
            "{:?}",
            flown.end
        );
        assert!(flown.took_off.is_empty() && flown.landed.is_empty());
        // 15 yards at the run's 7 a second, and the moment's rest at the end.
        assert!(
            (flown.seconds - 15.0 / RUN_SPEED).abs() < 0.25,
            "{}",
            flown.seconds
        );
    }

    #[test]
    fn a_hop_leaves_the_ground_at_its_point_and_carries_a_run_s_reach() {
        let route = Route {
            start: Vec3::new(0.0, 0.05, 0.0),
            legs: vec![hop(0.0, 0.0, -5.0), to(0.0, 0.0, -15.0)],
            speeds: Speeds::stock(),
            rules: Rules::default(),
        };
        let flown = run(flat(50.0), route, 10.0);
        assert_eq!(flown.reached, 2);
        assert_eq!((flown.took_off.len(), flown.landed.len()), (1, 1));
        assert!(level_gap(flown.took_off[0], Vec3::new(0.0, 0.0, -5.0)) < 0.15);
        // Up at the jump's speed and down under gravity, the run's speed kept all the while.
        let reach = RUN_SPEED * 2.0 * JUMP_SPEED / GRAVITY;
        let carried = level_gap(flown.landed[0], flown.took_off[0]);
        assert!((carried - reach).abs() < 0.25, "{carried} against {reach}");
    }

    #[test]
    fn a_ledge_too_tall_to_step_onto_is_got_onto_only_by_the_hop() {
        // 1.5 yd: more than a step's 1.0, less than a jump's 1.64. The riser stands at z = 0.
        let onto = |first: Leg| Route {
            start: Vec3::new(0.0, 0.05, 6.0),
            legs: vec![first, to(0.0, 1.5, -3.0)],
            speeds: Speeds::stock(),
            rules: Rules::default(),
        };
        let walked = run(ledge(1.5), onto(to(0.0, 0.0, 2.0)), 4.0);
        assert_eq!(walked.reached, 1, "stopped by the riser");
        assert!(walked.end.y < 0.1 && walked.end.z > 0.0, "{:?}", walked.end);

        let hopped = run(ledge(1.5), onto(hop(0.0, 0.0, 2.0)), 4.0);
        assert_eq!(hopped.reached, 2);
        assert!(hopped.standing);
        assert!((hopped.end.y - 1.5).abs() < 0.05, "{:?}", hopped.end);
        assert!(level_gap(hopped.end, Vec3::new(0.0, 0.0, -3.0)) < 0.15);
    }

    #[test]
    fn where_the_body_was_at_each_point_tells_a_point_stood_on_from_one_fallen_past() {
        // From the top of the ledge south over its edge, to a point drawn level with the top.
        let route = Route {
            start: Vec3::new(0.0, 1.55, -3.0),
            legs: vec![to(0.0, 1.5, -1.0), to(0.0, 1.5, 3.0)],
            speeds: Speeds::stock(),
            rules: Rules::default(),
        };
        let flown = run(ledge(1.5), route, 4.0);
        assert_eq!(flown.reached, 2);
        assert_eq!(flown.passed.len(), 2);
        assert!(
            (flown.passed[0].y - 1.5).abs() < 0.05,
            "{:?}",
            flown.passed[0]
        );
        assert!(flown.passed[1].y < 0.1, "{:?}", flown.passed[1]);
        assert!(level_gap(flown.passed[1], Vec3::new(0.0, 0.0, 3.0)) < 0.15);
    }

    #[test]
    fn a_point_the_body_is_carried_away_from_in_the_air_is_not_got_to() {
        // Off the ledge's edge to the south, and then a point back on top, behind the fall.
        let route = Route {
            start: Vec3::new(0.0, 1.55, -3.0),
            legs: vec![to(0.0, 1.5, 1.0), to(0.0, 1.5, -8.0)],
            speeds: Speeds::stock(),
            rules: Rules::default(),
        };
        let flown = run(ledge(1.5), route, 4.0);
        assert_eq!(flown.reached, 1, "{:?}", flown.passed);
        // Back at the foot of the riser, which it cannot step up.
        assert!(flown.end.y < 0.1 && flown.end.z > 0.0, "{:?}", flown.end);
    }

    #[test]
    fn a_point_come_to_with_the_keys_let_go_is_where_the_body_next_stands() {
        let flown = at_the_ramp(vec![rest(0.0, 1.5, -1.0)], Rules::pixel_clip());
        assert_eq!(flown.reached, 2);
        assert_eq!((flown.took_off.len(), flown.landed.len()), (1, 1));
        assert!(flown.standing);
        // Up on the face, and left there: the run ends where the jump came to rest.
        assert!(flown.passed[1].y > 1.0, "{:?}", flown.passed[1]);
        assert_eq!(flown.end, flown.passed[1]);
        assert_eq!(flown.end, flown.landed[0]);
    }

    #[test]
    fn by_benillas_rules_the_body_let_go_at_a_steep_face_stands_again_at_its_foot() {
        let flown = at_the_ramp(vec![rest(0.0, 1.5, -1.0)], Rules::default());
        assert_eq!(flown.reached, 2);
        assert!(flown.standing);
        assert!(flown.passed[1].y < 0.1, "{:?}", flown.passed[1]);
        assert!(flown.passed[1].z > -0.1, "{:?}", flown.passed[1]);
    }

    #[test]
    fn a_jump_from_a_rest_on_a_steep_face_goes_toward_the_next_point_and_rests_again() {
        // The second jump aslant, 60 degrees off straight into the face.
        let then = Leg {
            hop: true,
            ..rest(0.0, 1.5, -1.0)
        };
        let flown = at_the_ramp(vec![then, rest(4.3, 3.0, -3.5)], Rules::pixel_clip());
        assert_eq!(flown.reached, 3);
        assert_eq!((flown.took_off.len(), flown.landed.len()), (2, 2));
        assert!(flown.standing);
        let (first, second) = (flown.passed[1], flown.passed[2]);
        assert_eq!(flown.took_off[1], first);
        assert!(second.y - first.y > 1.0, "{first:?} to {second:?}");
        assert!(second.x - first.x > 1.0, "{first:?} to {second:?}");
    }

    #[test]
    fn the_keys_of_a_jump_stay_down_three_steps_before_they_are_let_go() {
        // The second jump straight into the face it rests on, which rises faster than the jump
        // does: the face holds the body in the first step its keys are up, the fourth of the
        // jump. Four steps of a jump's rise are 0.49 yd; three are 0.37 and five 0.60.
        let then = Leg {
            hop: true,
            ..rest(0.0, 1.5, -1.0)
        };
        let flown = at_the_ramp(vec![then, rest(0.0, 3.0, -5.0)], Rules::pixel_clip());
        assert_eq!(flown.reached, 3);
        let rose = flown.passed[2].y - flown.passed[1].y;
        assert!((0.45..0.55).contains(&rose), "rose {rose} yd");
    }

    #[test]
    fn a_route_with_no_points_is_a_body_put_down_and_left() {
        let route = Route {
            start: Vec3::new(1.0, 0.5, 1.0),
            legs: Vec::new(),
            speeds: Speeds::stock(),
            rules: Rules::default(),
        };
        let flown = run(flat(50.0), route, 5.0);
        assert_eq!(flown.reached, 0);
        assert!(
            flown.standing && flown.end.y.abs() < 0.05,
            "{:?}",
            flown.end
        );
        assert!(flown.seconds < 0.5);
    }
}
