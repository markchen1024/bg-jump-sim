//! The mover, one [`step`] a simulated frame: ground classify, jump and fall, the slide, step-up
//! and step-down, over avian's `MoveAndSlide` with one-sided faces (a face blocks only the motion
//! its authored winding opposes, the reference's `0x632700`).
//!
//! Lifted from `benilla-app/src/player/mover.rs` at benilla commit 913e527, with its notes on
//! where the 1.12.1 client does each thing. What is cut is what a body on foot in a battleground
//! does not meet here: the hold after a teleport, roots, knockbacks, hover, water walking, the
//! transport a floor may belong to, and the traces. The caller's record of the flight
//! (`arc.rs`'s `airborne_since`) is folded into [`Body::airborne`]. The world-query gate of
//! `edge.rs` is not lifted: it holds a body while the terrain under it streams in, and the
//! collision set here is whole before a body is put in it.

use std::time::Duration;

use avian3d::prelude::*;
use benilla_world::collision::{BodyHit, WorldCollision};
use bevy::prelude::*;

use crate::body::{Body, Intent, Outcome};
use crate::consts::{
    CAPSULE_HEIGHT, CAPSULE_RADIUS, FEATHER_TERMINAL_VELOCITY, FOOT_CONE_HEIGHT, GRAVITY,
    GROUND_COS, GROUND_PROBE, JUMP_SPEED, LAND_PROBE, SKIN_WIDTH, STEP_SLOPE_RATIO,
    STEP_SNAP_SLACK, STEP_UP_ADVANCE_PER_YARD, STEP_UP_HEIGHT, TERMINAL_VELOCITY, WEDGE_MIN_FALL,
    WEDGE_STALL_RATIO, WEDGE_STILL_FRAMES,
};

/// The body every race gets for now: benilla's capsule of the client's placeholder size.
pub fn body_shape() -> Collider {
    Collider::capsule(CAPSULE_RADIUS, CAPSULE_HEIGHT - 2.0 * CAPSULE_RADIUS)
}

/// Advance the body one simulated frame of `dt`, writing its position and velocities.
pub fn step(
    body: &mut Body,
    world: &WorldCollision<'_, '_>,
    shape: &Collider,
    intent: &Intent,
    dt: Duration,
) -> Outcome {
    let secs = dt.as_secs_f32();
    let dir = Vec3::new(intent.dir.x, 0.0, intent.dir.z).normalize_or_zero();
    let moving = dir != Vec3::ZERO;
    let input_horiz = dir * intent.speed;
    let half_h = Vec3::Y * (CAPSULE_HEIGHT * 0.5);
    let mut center = body.pos + half_h;
    let cast = |from: Vec3, disp: Vec3| world.cast_mover(shape, from, disp, SKIN_WIDTH);
    let probe_down = |c: Vec3, dist: f32| cast(c, Vec3::NEG_Y * dist);
    let terminal = if body.slow_fall {
        FEATHER_TERMINAL_VELOCITY
    } else {
        TERMINAL_VELOCITY
    };

    // No direction or fall bit (`0x200f`): the substep loop resolves nothing (`0x634100`), so a
    // body standing where its last step left it neither collides, classifies nor starts a fall.
    let idle = !moving && !intent.jump && !body.airborne;
    if idle && body.rest == Some(body.pos) {
        body.vel_y = 0.0;
        body.horiz_vel = Vec3::ZERO;
        return Outcome {
            grounded: true,
            jumped: false,
            air_nudged: false,
        };
    }
    body.rest = None;

    // Airborne, the ground reach tightens to [`LAND_PROBE`] so the arc ends where the slide meets
    // the floor.
    let ground_reach = if body.airborne {
        LAND_PROBE
    } else {
        GROUND_PROBE
    };
    // Walkable by the face's own normal, the world record the settle reads (`0x636ecf`), never the
    // contact: a body resting on a stair's nosing touches its edge.
    let on_walkable =
        probe_down(center, ground_reach).is_some_and(|h| h.face_normal.y >= GROUND_COS);
    // A body part-way up a foot cone stands: the straight-down probe sees only the riser it rides,
    // and the ride is re-certified every frame it continues.
    let on_floor = (on_walkable || body.steep_support) && body.vel_y <= 0.0;

    // The wedge rest holds until real ground takes over or its support goes; its reach stays
    // [`LAND_PROBE`].
    if body.wedged && (on_floor || probe_down(center, LAND_PROBE).is_none()) {
        body.wedged = false;
    }
    // The rest on a steep face lasts while nothing but a jump is asked: a movement key alone ends
    // it, and the body falls from where it stood.
    if moving && !intent.jump {
        body.perched = false;
    }
    let grounded = on_floor || body.wedged || body.perched;

    let mut jumped = false;
    if grounded {
        body.vel_y = 0.0;
        if intent.jump {
            body.vel_y = JUMP_SPEED;
            body.launch_vz = JUMP_SPEED;
            body.wedged = false;
            body.perched = false;
            body.steep_support = false;
            jumped = true;
            // A moving jump is locked to its momentum; a standing one may steer once.
            body.arc_dirs_set = moving;
        }
    } else if !body.airborne {
        // A step-off: `StartFalling(0)` launches at exactly 0; the nibble seeds from the keys.
        body.launch_vz = 0.0;
        body.arc_dirs_set = moving;
    }

    // The fall step runs on every airborne frame, the take-off's included: the reference evaluates
    // its arc in closed form from `t = 0` at `StartFalling`. Slow fall swaps only the terminal
    // speed (`0x7c5d20`). `vel_y` keeps the end-of-step speed the next frame reads; `fall_mean_vy`
    // is the exact rate to move at ([`fall_step`]).
    let mut fall_mean_vy = body.vel_y;
    if jumped || !grounded {
        let (end_vy, mean_vy) = fall_step(body.vel_y, secs, terminal);
        body.vel_y = end_vy;
        fall_mean_vy = mean_vy;
    }
    let mut air_nudged = false;
    if grounded {
        body.horiz_vel = input_horiz;
    } else if moving && !body.arc_dirs_set {
        // Air control: one nudge for a jump taken standing. The reference opens it only while the
        // direction nibble (`+0x40 & 0xf`) is clear (`0x7c6afc`, guarding the `arg = 1` openers of
        // `0x7c5a20`/`0x7c5c20`); `nudge_speed` is the live `min(walk, run)` (`0x7c4c90(1)`).
        body.horiz_vel = dir * intent.nudge_speed;
        air_nudged = true;
        // The press sets the nibble, so there is no second steer.
        body.arc_dirs_set = true;
    }

    let pre_move = center;
    if grounded && !jumped {
        let g = grounded_step(
            world,
            shape,
            center,
            body.horiz_vel,
            dt,
            Support {
                rise: STEP_UP_HEIGHT,
                steep: body.steep_support,
            },
        );
        // Only this mover has a fall to elect, so it spends the no-floor drop (`pos.z -= achieved`
        // at `0x636e52`) and a ledge's first fall frame starts lower.
        center = g.center - Vec3::Y * g.unsupported.unwrap_or(0.0);
        body.steep_support = g.steep_support;
    } else {
        let velocity = body.horiz_vel + Vec3::Y * fall_mean_vy;
        center = airborne_step(world, shape, center, velocity, dt);
        body.steep_support = false;
    }
    // The wedge rest: falling, yet achieving under [`WEDGE_STALL_RATIO`] of gravity's intent for
    // [`WEDGE_STILL_FRAMES`] frames, is a capsule pinched between steep faces with no way down
    // (a tree trunk's funnel), so it lands there.
    if !grounded
        && !jumped
        && body.vel_y < -WEDGE_MIN_FALL
        && (pre_move.y - center.y) < -body.vel_y * secs * WEDGE_STALL_RATIO
    {
        body.wedge_still += 1;
        if body.wedge_still >= WEDGE_STILL_FRAMES {
            body.wedged = true;
            body.wedge_still = 0;
            body.vel_y = 0.0;
        }
    } else {
        body.wedge_still = 0;
    }
    // The rest on a steep face ([`Rules::perch_cos`]), the players' pixel clip: a body in the air
    // with no movement key held, moving into a face no steeper than the limit, stops there,
    // whichever way it is going, up or down. Benilla lands a body only where it can walk; this
    // is read off players' recordings, where a body let go in the air stays on a steep bank, a
    // movement key drops it, and a jump from there needs forward pressed in the very same frame.
    if let Some(limit) = body.rules.perch_cos {
        if !grounded && !jumped && !moving {
            // Twice what a body held a skin's width off the steepest such face needs.
            let reach = LAND_PROBE.max(2.0 * SKIN_WIDTH / limit);
            let velocity = body.horiz_vel + Vec3::Y * body.vel_y;
            let met = probe_down(center, reach).is_some_and(|h| {
                (limit..GROUND_COS).contains(&h.face_normal.y) && velocity.dot(h.face_normal) < 0.0
            });
            if met {
                body.perched = true;
                body.vel_y = 0.0;
            }
        }
    }
    let grounded = grounded || body.wedged || body.perched;

    body.pos = center - half_h;
    // The airborne record: a launch frame counts though the body still stands, or the next frame
    // reads as a fresh step-off and re-seeds the arc.
    body.airborne = jumped || !grounded;
    if !body.airborne {
        // The reference's `StopFalling` edge: the arc's steer nibble goes with the flight.
        body.arc_dirs_set = false;
    }
    body.rest = (grounded && !jumped).then_some(body.pos);
    Outcome {
        grounded,
        jumped,
        air_nudged,
    }
}

/// The body facts [`grounded_step`] cannot work out for itself, passed in by its caller.
#[derive(Clone, Copy)]
struct Support {
    /// The rise budget, the reference's `H` (`0x617430`), which also scales the certify reach.
    rise: f32,
    /// The support entering the frame is a certified steep contact, the reference's `0x4000000`,
    /// which opens the step-down's deep reach.
    steep: bool,
}

/// What one [`grounded_step`] resolved.
struct GroundedStep {
    /// The resolved capsule centre.
    center: Vec3,
    /// On a certified steep contact, the reference's `0x4000000`: riding a cone up, or following a
    /// surface down off a ledge. The caller keeps it grounded until a walkable floor takes over.
    steep_support: bool,
    /// The no-floor drop, when the snap found nothing and no ride is in progress; not in
    /// [`Self::center`]. The reference drops by it, then elects a fall (`0x636e52`).
    unsupported: Option<f32>,
}

/// One grounded walk step against the world: step-up, slide, then the step-down snap. The
/// reference reads a grounded mover's Z off the surface (`0x633840`, `0x6367b0`).
fn grounded_step(
    world: &WorldCollision<'_, '_>,
    shape: &Collider,
    center: Vec3,
    horiz_vel: Vec3,
    dt: Duration,
    support: Support,
) -> GroundedStep {
    let cast = |from: Vec3, disp: Vec3| world.cast_mover(shape, from, disp, SKIN_WIDTH);
    let speed = horiz_vel.length();
    let attempt = if speed > 1.0e-6 {
        let travel = speed * dt.as_secs_f32();
        let dir = horiz_vel / speed;
        // The look-ahead is this frame's travel; the advance is the body's certify reach,
        // `rise · tan 50°`, or the travel when a long frame covers more.
        let far = step_up(
            &cast,
            center,
            dir,
            travel,
            travel.max(support.rise * STEP_UP_ADVANCE_PER_YARD),
            support.rise,
        );
        // An edge inside the foot cone is the skirt's to ride, which needs no certification in
        // the reference (`0x635c00`); the far reach only stands in for it, and over a crest
        // narrower than that reach it lands back at the floor's height and nets zero, or on a
        // stair it settles on a steep cheek or riser beyond the first tread. Certify such an edge
        // again at the reference's short reach, `radius + 1/720` (`0x636147`).
        let low_edge = far
            .contact
            .is_some_and(|p| p.y - (center.y - CAPSULE_HEIGHT * 0.5) <= FOOT_CONE_HEIGHT);
        if low_edge && !matches!(far.verdict, StepVerdict::Commit { .. }) {
            let near = step_up(
                &cast,
                center,
                dir,
                travel,
                travel.max(CAPSULE_RADIUS + 1.0 / 720.0),
                support.rise,
            );
            if matches!(near.verdict, StepVerdict::Commit { .. }) {
                near
            } else {
                far
            }
        } else {
            far
        }
    } else {
        StepAttempt {
            contact: None,
            verdict: StepVerdict::NoFace,
        }
    };
    // The regime (`0x631be0`, `0x635c00`): the reference's solid is a cone below
    // [`FOOT_CONE_HEIGHT`] and a box above it, so a certified obstacle whose blocking edge sits
    // inside the cone is ridden up the 61.6° skirt, and one above it pops. The certification is
    // the gate, since a wall's capsule contact also sits in the band; and the edge is measured,
    // not the certified rise, which grows with the advance.
    let ride_to = match (attempt.verdict, attempt.contact) {
        (StepVerdict::Commit { landed, .. }, Some(p))
            if p.y - (center.y - CAPSULE_HEIGHT * 0.5) <= FOOT_CONE_HEIGHT =>
        {
            Some(landed.y)
        }
        _ => None,
    };
    // The pop is a rise in place, never a lunge: the reference's certify distance is only a sweep
    // length (`ebx` at `0x636193`, fed to `0x632ba0` alone), its walk resolver writes position
    // only relatively (`0x6367b0`-`0x637140`), and the certified arm rises `(0, 0, H)`
    // (`0x635d5b`) before `0x63694d` resumes the heading. The snap then reaches past the rise, as
    // the reference keeps `0x4000000` set until its settle has sized the probe (`0x636edf`).
    let popped = match attempt.verdict {
        StepVerdict::Commit { up, .. } if ride_to.is_none() => Some(up),
        _ => None,
    };
    let start = center + Vec3::Y * popped.unwrap_or(0.0);
    let mut rode = false;
    let out = world.slide_mover(
        shape,
        start,
        horiz_vel,
        dt,
        &MoveAndSlideConfig::default(),
        |hit| {
            if let Some(ride) = walkable_ride_velocity(**hit.normal, *hit.velocity) {
                *hit.velocity = ride;
                return MoveAndSlideHitResponse::Accept;
            }
            // The skirt, on a certified low edge only, up to the certification's landing height;
            // the snap takes back any overshoot.
            if ride_to.is_some_and(|ceiling| hit.position.y < ceiling) {
                if let Some(up) = foot_cone_ride(**hit.normal, *hit.velocity) {
                    *hit.velocity = up;
                    rode = true;
                    return MoveAndSlideHitResponse::Accept;
                }
            }
            if let Some(followed) = steep_contact_shear(**hit.normal, *hit.velocity) {
                *hit.velocity = followed;
            }
            MoveAndSlideHitResponse::Accept
        },
    );
    let mut slid = out.position;
    // The step-down snap, the reference's step-vs-fall election (`0x6367b0`): it reaches
    // `travel · slope + slack` below, plus `H` on a steep support (`0x636dfc`) or a pop, and
    // settles only onto a walkable floor. A deeper drop is a fall, and a body at rest reaches only
    // the slack, so it falls instead of being pulled down.
    let d = slid - start;
    let reach = d.x.hypot(d.z) * STEP_SLOPE_RATIO
        + STEP_SNAP_SLACK
        + if support.steep || popped.is_some() {
            support.rise
        } else {
            0.0
        };
    // The face's own normal classifies the floor, as the settle reads the record (`0x636ecf`).
    let floor = cast(slid, Vec3::NEG_Y * reach).map(|h| (h.distance, h.face_normal.y));
    let mut on_walkable = false;
    let mut steep_support = false;
    let mut unsupported = None;
    // A ride's height is earned. The reference's cone rests on the edge it climbs, but our capsule
    // hangs clear of a vertical riser and the snap would find the floor it is leaving, so mid-ride
    // only a floor above the ride's start may end it.
    let ride_rise = (slid.y - start.y).max(0.0);
    // The descent is capped at a cone's worth a frame, which the reference's finalize is not: it
    // descends the whole sweep before classifying (`0x636e45`-`0x636e52`), but its foot cone keeps
    // the skirt on the edge, so each sweep is short and the descent comes out at the cone's slope.
    // Our capsule hangs clear and would spend the whole drop at once; the cap ports the cone's
    // effect. A steep landing stays grounded with the steep bit set, as the reference's multipass
    // returns (`0x636f21`), and the deep reach keeps the ground in sight.
    let cone_reach = d.x.hypot(d.z) * STEP_SLOPE_RATIO + STEP_SNAP_SLACK;
    if let Some((distance, normal_y)) = floor {
        let drop = distance.max(0.0);
        let walkable = normal_y >= GROUND_COS;
        if !(rode && walkable && drop >= ride_rise) {
            slid.y -= drop.min(cone_reach);
            if drop > cone_reach {
                // Further down than a cone's worth but in sight: a step-down in progress, so stay
                // grounded with the deep reach open and finish it over the next frames.
                steep_support = true;
            } else if walkable {
                on_walkable = true;
            } else {
                // Support is earned by descending, not by touching: within reach alone would perch
                // a motionless body on a steep bank.
                steep_support = drop > STEP_SNAP_SLACK;
            }
        }
    } else if !rode {
        // Nothing in sight: the reference still descends the whole sweep, then elects a fall.
        // Measured here under the same cap; a ride is exempt, since mid-ride the body hangs clear
        // by design.
        unsupported = Some(reach.min(cone_reach));
    }
    GroundedStep {
        center: slid,
        // A ride or a pop that found no walkable floor is held up by the edge it climbs.
        steep_support: ((rode || popped.is_some()) && !on_walkable) || steep_support,
        unsupported,
    }
}

/// One frame of the fall, exactly: the end-of-step vertical speed and the mean speed to move at,
/// whose `mean · dt` is the closed form `v₀·dt − ½g·dt²`. The reference evaluates its arc in closed
/// form from the launch every substep (`+0x7c − D(+0x78)`, `0x7c5e70`), so it cannot drift with
/// the frame rate, and nor can this. A step reaching terminal partway is split at `t_c`, since a
/// clamped mean would under-move it.
pub fn fall_step(v0: f32, dt: f32, terminal: f32) -> (f32, f32) {
    let unclamped = v0 - GRAVITY * dt;
    if unclamped >= -terminal {
        // Wholly inside the clamp: the mean of the endpoints, exact.
        return (unclamped, 0.5 * (v0 + unclamped));
    }
    if v0 <= -terminal {
        // At terminal for the whole step: constant velocity.
        return (-terminal, -terminal);
    }
    // The clamp engages partway: accelerate for `t_c`, then coast the remainder.
    let t_c = (v0 + terminal) / GRAVITY;
    let displacement = 0.5 * (v0 - terminal) * t_c - terminal * (dt - t_c);
    (-terminal, displacement / dt)
}

/// One airborne step against the world: the arc's slide alone, with steep faces sheared
/// ([`steep_contact_shear`]); gravity owns the height and the next ground probe the landing.
fn airborne_step(
    world: &WorldCollision<'_, '_>,
    shape: &Collider,
    center: Vec3,
    velocity: Vec3,
    dt: Duration,
) -> Vec3 {
    world
        .slide_mover(
            shape,
            center,
            velocity,
            dt,
            &MoveAndSlideConfig::default(),
            |hit| {
                if let Some(followed) = steep_contact_shear(**hit.normal, *hit.velocity) {
                    *hit.velocity = followed;
                }
                MoveAndSlideHitResponse::Accept
            },
        )
        .position
}

/// The overhang line, just below zero: an axis-aligned wall's normal has `y = ±0` by rounding, and
/// both signs must read as a wall.
const OVERHANG_EPS: f32 = -1.0e-4;

/// A face the mover meets side-on: too steep to stand on, not a ceiling.
fn is_steep_face(ny: f32) -> bool {
    (OVERHANG_EPS..GROUND_COS).contains(&ny)
}

/// The ride up a walkable slope: keep the horizontal velocity and set the vertical so the motion
/// lies in the plane. The reference's walk step is a horizontal distance (`0x6367b0`), so no
/// walkable slope slows or bends it, where a plane clip would cut it to `h·cos²θ`.
fn walkable_ride_velocity(n: Vec3, v: Vec3) -> Option<Vec3> {
    if n.y < GROUND_COS || v.dot(n) >= 0.0 {
        return None;
    }
    // `n.y ≥ cos 50°` keeps the division safe; a prior facet's vertical is replaced, not stacked.
    Some(Vec3::new(v.x, -(v.x * n.x + v.z * n.z) / n.y, v.z))
}

/// The foot cone's ride: the reference's solid is a box over a cone whose bevels rise
/// `radius · 1.8494` from the foot (`0x631440`), so a low edge meets the skirt and the slide runs
/// the body up it. The lift is `0x635c00`'s `1.8494 · cosθ · len`, the closing speed times the
/// slope, and it sets the vertical rather than adding to it. Whether the body may climb at all is
/// the caller's certification, since a tall wall's contact sits in the cone band too.
fn foot_cone_ride(n: Vec3, v: Vec3) -> Option<Vec3> {
    if !is_steep_face(n.y) {
        return None;
    }
    // Steepness bounds the horizontal part below by sin 50°, so the normalize is safe.
    let h = Vec3::new(n.x, 0.0, n.z).normalize();
    let into = -(v.x * h.x + v.z * h.z);
    if into <= 0.0 {
        return None;
    }
    Some(Vec3::new(v.x, into * STEP_SLOPE_RATIO, v.z))
}

/// The steep-contact response: a horizontal push-out, the descent untouched. The reference's
/// `0x635090` writes only an x/y push-out along the normal's horizontal part (the vertical is
/// zeroed at `0x635166`), which `0x635600` adds to `Δx`/`Δy` alone, so
/// `v' = v − (v·n)/|n_h|² · n_h`. No contact can add lift, and a fall along a steep face keeps its
/// full rate, sliding down it faster than an orthogonal clip would. [`is_steep_face`] bounds
/// `|n_h|` below by `sin 50°`, so the reference's degeneracy guard is not needed.
fn steep_contact_shear(n: Vec3, v: Vec3) -> Option<Vec3> {
    if !is_steep_face(n.y) {
        return None;
    }
    let vn = v.dot(n);
    // A contact the motion is leaving is not this response's business.
    if vn >= 0.0 {
        return None;
    }
    let h = Vec3::new(n.x, 0.0, n.z);
    Some(v - (vn / h.length_squared()) * h)
}

/// What one step-up attempt decided.
#[derive(Clone, Copy, Debug)]
enum StepVerdict {
    /// Nothing steep and opposing within the look-ahead: not a step-up frame.
    NoFace,
    /// The rise found no headroom above the capsule.
    NoHeadroom,
    /// The settle probe found no floor at all under the advanced point.
    NoFloor,
    /// The settle found a floor, but one too steep to stand on.
    SteepFloor,
    /// The maneuver gained no height (a graze, a too-tall wall, a pinch's gap floor): the plain
    /// slide keeps the frame.
    NetZero,
    /// Certified: the obstacle can be cleared, by a ride or a pop of `up` ([`grounded_step`]).
    /// `landed` is the settle's floor a full advance downrange.
    Commit { landed: Vec3, up: f32 },
}

/// One step-up attempt: the face that triggered it and the verdict.
struct StepAttempt {
    /// The face's contact point; `None` when there was nothing to step.
    contact: Option<Vec3>,
    verdict: StepVerdict,
}

/// The step-up certification, a standard kinematic-controller probe rather than the reference
/// resolver's: against a steep opposing face within `look`, rise by the free headroom (at most
/// `rise`), advance by `advance` along the input, and settle by the snap's reach onto a walkable
/// floor that is higher. A graze or a wall taller than `rise` lands no higher, and a pinch between
/// trunks only on steep faces, so none commits and the plain slide keeps the frame.
fn step_up(
    cast: &impl Fn(Vec3, Vec3) -> Option<BodyHit>,
    center: Vec3,
    dir_h: Vec3,
    look: f32,
    advance: f32,
    rise: f32,
) -> StepAttempt {
    let none = |verdict| StepAttempt {
        contact: None,
        verdict,
    };
    // A steep face opposing the motion within `look`. The reference has no incidence gate; a
    // graze nets zero in the settle.
    let Some(ahead) = cast(center, dir_h * look) else {
        return none(StepVerdict::NoFace);
    };
    // The face's own normal: `0x6334a0` classifies the hit's record (`0x6334e6`), not a contact.
    // With `0x4000000` clear it sends every non-walkable record to the step probe (`0x636b6e`), a
    // face leaning out over its foot included (`n.z < 0`, `0x63352b`), save one facing down by
    // more than 50° at the box's top (`0x63353c`-`0x633595`), where a level sweep meets one.
    let n = ahead.face_normal;
    if n.y >= GROUND_COS || n.y < -GROUND_COS || n.dot(dir_h) >= 0.0 {
        return none(StepVerdict::NoFace);
    }
    let at = |verdict| StepAttempt {
        contact: Some(ahead.point1),
        verdict,
    };

    // Rise: the free headroom, at most `rise`.
    let up = cast(center, Vec3::Y * rise).map_or(rise, |h| h.distance);
    if up < 1e-3 {
        return at(StepVerdict::NoHeadroom);
    }
    // Advance: along the input dir, swept at the raised height.
    let raised = center + Vec3::Y * up;
    let fwd = cast(raised, dir_h * advance).map_or(advance, |h| h.distance);
    let over = raised + dir_h * fwd;
    // Settle: the rise undone plus the snap's reach, onto a walkable floor only.
    let reach = up + advance * STEP_SLOPE_RATIO + STEP_SNAP_SLACK;
    let Some(down) = cast(over, Vec3::NEG_Y * reach) else {
        return at(StepVerdict::NoFloor);
    };
    // The floor's class is the face's own normal, as the probe reads the world record's `n.z`
    // (`0x636592`), never the contact: settling on a stair's nosing touches an edge, whose contact
    // normal is a steep slant though the face under it is a tread.
    if down.face_normal.y < GROUND_COS {
        return at(StepVerdict::SteepFloor);
    }
    let landed = over + Vec3::NEG_Y * down.distance;
    // Commit only a landing that gained height: a net-zero one belongs to the slide, whose
    // deflection is what sliding along a fence is.
    if landed.y - center.y <= 0.05 {
        return at(StepVerdict::NetZero);
    }
    at(StepVerdict::Commit { landed, up })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::prelude::*;

    use crate::consts::*;
    use crate::testkit::{self, flat, ledge, quad, ramp, Tri};
    use crate::{body_shape, step, Body, Intent, Outcome, Rules};

    const FPS: f32 = 60.0;
    const NORTH: Vec3 = Vec3::NEG_Z;

    fn tick() -> Duration {
        Duration::from_secs_f32(1.0 / FPS)
    }

    fn run_at(speed: f32) -> Intent {
        Intent {
            dir: NORTH,
            speed,
            jump: false,
            nudge_speed: WALK_SPEED,
        }
    }

    /// Steps a body from `start` through `intents` over `tris`, one row per step.
    fn fly(tris: Vec<Tri>, start: Body, intents: Vec<Intent>) -> Vec<(Body, Outcome)> {
        let mut app = testkit::world(&tris);
        testkit::run(&mut app, move |world| {
            let shape = body_shape();
            let mut body = start;
            intents
                .iter()
                .map(|intent| {
                    let outcome = step(&mut body, world, &shape, intent, tick());
                    (body.clone(), outcome)
                })
                .collect()
        })
    }

    /// `n` steps of standing still, to settle a body onto the ground it was put just above.
    fn settle(n: usize) -> Vec<Intent> {
        vec![Intent::default(); n]
    }

    /// The rows from the step that took off to the first one grounded again.
    fn flight(rows: &[(Body, Outcome)]) -> &[(Body, Outcome)] {
        let off = rows.iter().position(|(_, o)| o.jumped).expect("a take-off");
        let down = rows[off + 1..]
            .iter()
            .position(|(_, o)| o.grounded)
            .expect("a landing");
        &rows[off..=off + 1 + down]
    }

    #[test]
    fn a_standing_jump_rises_and_lands_by_the_book() {
        let mut intents = settle(20);
        intents.push(Intent {
            jump: true,
            ..Intent::default()
        });
        intents.extend(settle(90));
        let rows = fly(flat(20.0), Body::at(Vec3::new(0.0, 0.05, 0.0)), intents);
        let ground = rows[19].0.pos.y;
        assert!(
            rows[19].1.grounded && ground.abs() < 0.06,
            "settled at {ground}"
        );

        let air = flight(&rows);
        let top = air.iter().map(|(b, _)| b.pos.y).fold(f32::MIN, f32::max);
        let by_the_book = JUMP_SPEED * JUMP_SPEED / (2.0 * GRAVITY);
        assert!(
            (top - ground - by_the_book).abs() < 0.01,
            "rose {} of {by_the_book}",
            top - ground
        );
        let seconds = (air.len() - 1) as f32 / FPS;
        let book_seconds = 2.0 * JUMP_SPEED / GRAVITY;
        assert!(
            (seconds - book_seconds).abs() <= 1.0 / FPS + 1e-4,
            "{seconds} s in the air, the book says {book_seconds}"
        );
    }

    #[test]
    fn a_running_jump_carries_its_speed() {
        for speed in [RUN_SPEED, RUN_SPEED * 1.7] {
            let mut intents = settle(20);
            intents.extend(vec![run_at(speed); 20]);
            intents.push(Intent {
                jump: true,
                ..run_at(speed)
            });
            intents.extend(vec![run_at(speed); 90]);
            let rows = fly(flat(60.0), Body::at(Vec3::new(0.0, 0.05, 30.0)), intents);
            let air = flight(&rows);
            let across = (air[air.len() - 1].0.pos - air[0].0.pos).xz().length();
            // The take-off step is flown too, so the flight spans its rows.
            let book = speed * 2.0 * JUMP_SPEED / GRAVITY;
            assert!(
                (across - book).abs() < 0.15 * speed / RUN_SPEED,
                "at {speed} yd/s the jump went {across}, the book says {book}"
            );
        }
    }

    #[test]
    fn the_path_of_a_jump_is_fixed_at_take_off() {
        let mut intents = settle(20);
        intents.extend(vec![run_at(RUN_SPEED); 20]);
        intents.push(Intent {
            jump: true,
            ..run_at(RUN_SPEED)
        });
        // In the air the keys ask for west.
        intents.extend(vec![
            Intent {
                dir: Vec3::NEG_X,
                ..run_at(RUN_SPEED)
            };
            60
        ]);
        let rows = fly(flat(60.0), Body::at(Vec3::new(0.0, 0.05, 30.0)), intents);
        let air = flight(&rows);
        let aside = (air[air.len() - 2].0.pos.x - air[0].0.pos.x).abs();
        assert!(aside < 0.01, "the jump bent {aside} yd aside");
    }

    #[test]
    fn a_jump_from_standing_may_be_nudged_once() {
        let mut intents = settle(20);
        intents.push(Intent {
            jump: true,
            nudge_speed: WALK_SPEED,
            ..Intent::default()
        });
        intents.extend(settle(5));
        intents.extend(vec![run_at(RUN_SPEED); 5]);
        intents.extend(vec![
            Intent {
                dir: Vec3::NEG_X,
                ..run_at(RUN_SPEED)
            };
            5
        ]);
        let rows = fly(flat(20.0), Body::at(Vec3::new(0.0, 0.05, 0.0)), intents);
        let nudged = rows
            .iter()
            .position(|(_, o)| o.air_nudged)
            .expect("a nudge");
        let (body, _) = &rows[nudged];
        assert!((body.horiz_vel - NORTH * WALK_SPEED).length() < 1e-5);
        // Asking for another way afterwards changes nothing.
        let (later, outcome) = &rows[rows.len() - 1];
        assert!(!outcome.grounded, "still in the air");
        assert!((later.horiz_vel - NORTH * WALK_SPEED).length() < 1e-5);
        assert_eq!(rows.iter().filter(|(_, o)| o.air_nudged).count(), 1);
    }

    #[test]
    fn slow_fall_caps_the_drop() {
        let dt = 1.0 / FPS;
        // Slow fall from the start.
        let slow = Body {
            slow_fall: true,
            ..Body::at(Vec3::new(0.0, 30.0, 0.0))
        };
        let rows = fly(flat(20.0), slow, settle(120));
        for pair in rows.windows(2) {
            let drop = pair[0].0.pos.y - pair[1].0.pos.y;
            assert!(
                drop <= FEATHER_TERMINAL_VELOCITY * dt + 1e-4,
                "dropped {drop}"
            );
        }
        assert!(rows[119].0.pos.y < 20.0, "and it does fall");

        // Opened part-way down a fast fall: the very next step is at the slow rate.
        let mut app = testkit::world(&flat(20.0));
        let (before, after) = testkit::run(&mut app, move |world| {
            let shape = body_shape();
            let mut body = Body::at(Vec3::new(0.0, 60.0, 0.0));
            let mut last = 0.0;
            for _ in 0..60 {
                let y = body.pos.y;
                step(&mut body, world, &shape, &Intent::default(), tick());
                last = y - body.pos.y;
            }
            body.slow_fall = true;
            let y = body.pos.y;
            step(&mut body, world, &shape, &Intent::default(), tick());
            (last, y - body.pos.y)
        });
        assert!(before > 0.25, "falling fast first: {before} a step");
        assert!(
            (after - FEATHER_TERMINAL_VELOCITY * dt).abs() < 1e-4,
            "{after}"
        );
    }

    #[test]
    fn a_slope_under_fifty_degrees_is_walked_and_a_steeper_one_is_not() {
        let walk = |degrees: f32, steps: usize| {
            let mut intents = settle(20);
            intents.extend(vec![run_at(RUN_SPEED); steps]);
            let rows = fly(ramp(degrees), Body::at(Vec3::new(0.0, 0.05, 2.0)), intents);
            rows[rows.len() - 1].0.pos.y
        };
        let gentle = walk(30.0, 120);
        assert!(gentle > 1.0, "walked {gentle} yd up a 30° slope");
        let steep = walk(60.0, 120);
        assert!(steep < 0.7, "got {steep} yd up a 60° slope");
    }

    /// A body put on the flat a yard south of a ramp's foot, with the players' pixel clip.
    fn with_the_pixel_clip() -> Body {
        Body {
            rules: Rules::pixel_clip(),
            ..Body::at(Vec3::new(0.0, 0.05, 1.0))
        }
    }

    /// Forward and jump pressed in the same step and let go two steps on, then nothing.
    fn wall_jump(dir: Vec3, then_still: usize) -> Vec<Intent> {
        let pressed = Intent {
            dir,
            ..run_at(RUN_SPEED)
        };
        let mut intents = vec![
            Intent {
                jump: true,
                ..pressed
            },
            pressed,
            pressed,
        ];
        intents.extend(settle(then_still));
        intents
    }

    /// The rows of a body that settles, then jumps at the ramp to its north and lets go.
    fn jumped_at_a_ramp(degrees: f32, body: Body) -> Vec<(Body, Outcome)> {
        let mut intents = settle(20);
        intents.extend(wall_jump(NORTH, 150));
        fly(ramp(degrees), body, intents)
    }

    #[test]
    fn the_pixel_clip_s_limit_is_the_slope_of_the_foot_cone() {
        let cone = 1.0 / (1.0 + STEP_SLOPE_RATIO * STEP_SLOPE_RATIO).sqrt();
        assert!(
            (PERCH_COS - cone).abs() < 1e-5,
            "{PERCH_COS} against {cone}"
        );
        assert_eq!(Rules::pixel_clip().perch_cos, Some(PERCH_COS));
        assert_eq!(Rules::default().perch_cos, None);
    }

    #[test]
    fn a_body_let_go_in_the_air_rests_on_a_steep_face_it_comes_down_on() {
        let rows = jumped_at_a_ramp(55.0, with_the_pixel_clip());
        let (body, outcome) = &rows[rows.len() - 1];
        assert!(body.pos.y > 0.4, "came to rest {} yd up", body.pos.y);
        assert!(outcome.grounded && !body.airborne && body.perched());
        // It stays where it stopped: the last second of the run moves it nowhere.
        let before = &rows[rows.len() - 61].0;
        assert_eq!(before.pos, body.pos);
    }

    #[test]
    fn by_benillas_rules_the_same_jump_slides_back_to_the_foot() {
        let rows = jumped_at_a_ramp(55.0, Body::at(Vec3::new(0.0, 0.05, 1.0)));
        let body = &rows[rows.len() - 1].0;
        assert!(body.pos.y < 0.1, "ended {} yd up", body.pos.y);
        assert!(!body.perched(), "standing on the flat is no pixel clip");
    }

    #[test]
    fn a_face_past_the_limit_is_slid_down_as_before() {
        let rows = jumped_at_a_ramp(70.0, with_the_pixel_clip());
        let body = &rows[rows.len() - 1].0;
        assert!(body.pos.y < 0.1, "ended {} yd up", body.pos.y);
    }

    #[test]
    fn with_a_movement_key_held_the_rest_on_a_steep_face_is_not_had() {
        let held = |body: Body| {
            let mut intents = settle(20);
            intents.push(Intent {
                jump: true,
                ..run_at(RUN_SPEED)
            });
            intents.extend(vec![run_at(RUN_SPEED); 150]);
            let rows = fly(ramp(55.0), body, intents);
            rows[rows.len() - 1].0.pos
        };
        let today = held(with_the_pixel_clip());
        let benilla = held(Body::at(Vec3::new(0.0, 0.05, 1.0)));
        assert_eq!(today, benilla);
    }

    #[test]
    fn forward_and_jump_in_one_step_leave_a_rest_on_a_steep_face_at_the_run_s_speed() {
        // Aslant, a third of the run into the face: the take-off then rises faster than the face.
        let aslant = Vec3::new(60.0f32.to_radians().sin(), 0.0, -60.0f32.to_radians().cos());
        let mut intents = settle(20);
        intents.extend(wall_jump(NORTH, 100));
        intents.extend(wall_jump(aslant, 100));
        let rows = fly(ramp(55.0), with_the_pixel_clip(), intents);
        let first = rows[20 + 102].0.pos;
        let (off, took_off) = &rows[20 + 103];
        assert!(took_off.jumped, "no take-off from the rest");
        assert!((off.horiz_vel.length() - RUN_SPEED).abs() < 1e-3);
        let (second, outcome) = &rows[rows.len() - 1];
        assert!(outcome.grounded);
        assert!(
            second.pos.y - first.y > 1.0,
            "the second jump rose {} yd",
            second.pos.y - first.y
        );
    }

    #[test]
    fn a_body_going_away_from_a_steep_face_is_not_held_by_it_though_it_is_within_reach() {
        // 44 degrees off straight in, the body rises 7.8 yd/s and the face under it 7.2: the two
        // part by a hundredth of a yard a step, so the face is still within reach when the keys
        // are let go, and is met again only once gravity has brought the body back to it.
        let aslant = Vec3::new(44.0f32.to_radians().sin(), 0.0, -44.0f32.to_radians().cos());
        let mut intents = settle(20);
        intents.extend(wall_jump(NORTH, 100));
        intents.push(Intent {
            jump: true,
            dir: aslant,
            ..run_at(RUN_SPEED)
        });
        intents.extend(settle(100));
        let rows = fly(ramp(55.0), with_the_pixel_clip(), intents);
        let first = rows[20 + 102].0.pos.y;
        assert!(rows[20 + 103].1.jumped);
        let (after, outcome) = &rows[20 + 104];
        assert!(
            !outcome.grounded && after.vel_y > 0.0,
            "held in the step after the take-off, {} yd up from the rest",
            after.pos.y - first
        );
        let (second, outcome) = &rows[rows.len() - 1];
        assert!(outcome.grounded);
        assert!(
            second.pos.y - first > 0.3,
            "rose {} yd",
            second.pos.y - first
        );
    }

    #[test]
    fn a_movement_key_alone_ends_a_rest_on_a_steep_face() {
        let mut intents = settle(20);
        intents.extend(wall_jump(NORTH, 100));
        intents.extend(vec![run_at(RUN_SPEED); 40]);
        intents.extend(settle(60));
        let rows = fly(ramp(55.0), with_the_pixel_clip(), intents);
        let rest = rows[20 + 102].0.pos.y;
        let end = rows[rows.len() - 1].0.pos.y;
        assert!(end < rest - 0.3, "from {rest} yd up to {end}");
    }

    #[test]
    fn a_jump_alone_from_a_rest_on_a_steep_face_goes_straight_up_and_comes_back() {
        let mut intents = settle(20);
        intents.extend(wall_jump(NORTH, 100));
        intents.push(Intent {
            jump: true,
            ..Intent::default()
        });
        intents.extend(settle(100));
        let rows = fly(ramp(55.0), with_the_pixel_clip(), intents);
        let rest = rows[20 + 102].0.pos;
        assert!(rest.y > 0.4, "at rest {} yd up", rest.y);
        let (up, took_off) = &rows[20 + 103];
        assert!(took_off.jumped && up.horiz_vel == Vec3::ZERO);
        let top = rows[20 + 103..]
            .iter()
            .map(|(b, _)| b.pos.y)
            .fold(f32::MIN, f32::max);
        assert!(top - rest.y > 1.5, "rose {} yd", top - rest.y);
        let back = rows[rows.len() - 1].0.pos;
        assert!((back - rest).length() < 0.1, "from {rest} back to {back}");
    }

    #[test]
    fn a_ledge_of_a_yard_is_stepped_and_a_taller_one_is_not() {
        let walk = |height: f32| {
            let mut intents = settle(20);
            intents.extend(vec![run_at(RUN_SPEED); 120]);
            let rows = fly(ledge(height), Body::at(Vec3::new(0.0, 0.05, 3.0)), intents);
            rows[rows.len() - 1].0.pos
        };
        let low = walk(0.9);
        assert!((low.y - 0.9).abs() < 0.05 && low.z < -1.0, "ended at {low}");
        let tall = walk(1.3);
        assert!(tall.y < 0.2 && tall.z > 0.0, "ended at {tall}");
    }

    #[test]
    fn a_face_blocks_only_from_its_front() {
        // Ground, and a wall across it at z = 0 whose front is the south side.
        let mut tris = flat(20.0);
        tris.extend(quad(
            Vec3::new(-10.0, 0.0, 0.0),
            Vec3::new(10.0, 0.0, 0.0),
            Vec3::new(10.0, 5.0, 0.0),
            Vec3::new(-10.0, 5.0, 0.0),
        ));
        let walk = |from_z: f32, dir: Vec3| {
            let mut intents = settle(20);
            intents.extend(vec![
                Intent {
                    dir,
                    ..run_at(RUN_SPEED)
                };
                90
            ]);
            let rows = fly(
                tris.clone(),
                Body::at(Vec3::new(0.0, 0.05, from_z)),
                intents,
            );
            rows[rows.len() - 1].0.pos.z
        };
        let from_front = walk(3.0, NORTH);
        assert!(from_front > 0.2, "stopped at z = {from_front}");
        let from_behind = walk(-3.0, Vec3::Z);
        assert!(from_behind > 1.0, "came through to z = {from_behind}");
    }

    #[test]
    fn the_same_steps_give_the_same_bits() {
        let mut intents = settle(10);
        intents.extend(vec![run_at(RUN_SPEED); 30]);
        intents.push(Intent {
            jump: true,
            ..run_at(RUN_SPEED)
        });
        intents.extend(vec![run_at(RUN_SPEED * 1.7); 120]);
        let once = fly(
            ledge(0.9),
            Body::at(Vec3::new(0.3, 0.05, 6.0)),
            intents.clone(),
        );
        let again = fly(ledge(0.9), Body::at(Vec3::new(0.3, 0.05, 6.0)), intents);
        assert_eq!(once, again);
    }
}
