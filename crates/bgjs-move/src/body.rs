//! A body on foot: what the mover keeps of it between steps, what it is asked to do in a step,
//! and what the step came to.

use bevy::prelude::*;

/// The rules a body moves by where they are not benilla's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rules {
    /// The cosine of the steepest slope a body comes to rest on out of the air with no movement
    /// key held. `None`, as benilla has it: it rests only where it can walk.
    pub perch_cos: Option<f32>,
}

impl Rules {
    /// With the rest on steep faces that players call a pixel clip, so far as their recordings
    /// show it: a rule read off video and not measured in any client.
    pub fn pixel_clip() -> Self {
        Self {
            perch_cos: Some(crate::consts::PERCH_COS),
        }
    }
}

/// The mover's state. Two bodies that compare equal move alike from then on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Body {
    /// The feet, in Bevy's axes.
    pub pos: Vec3,
    /// The vertical speed at the end of the last step, up positive.
    pub vel_y: f32,
    /// The horizontal velocity: the keys' on the ground, the take-off's in the air.
    pub horiz_vel: Vec3,
    /// The vertical speed this flight began with: the jump's, or 0 for a step off an edge.
    pub launch_vz: f32,
    /// Slow fall: the body sinks no faster than [`crate::consts::FEATHER_TERMINAL_VELOCITY`].
    pub slow_fall: bool,
    /// The rules it moves by.
    pub rules: Rules,
    /// In the air after the last step, the step that took off included.
    pub airborne: bool,
    /// The flight's direction is set and the keys no longer steer it.
    pub(crate) arc_dirs_set: bool,
    /// At rest pinched between steep faces, which counts as landed.
    pub(crate) wedged: bool,
    pub(crate) wedge_still: u8,
    /// At rest on a face too steep to walk, come down on with no movement key held
    /// ([`Rules::perch_cos`]): it may jump from there, and a movement key alone ends the rest.
    pub(crate) perched: bool,
    /// Held up by a steep face it is climbing over or stepping down from.
    pub(crate) steep_support: bool,
    /// Where the last step left the body standing: a body still there with nothing asked of it
    /// is not moved, collided or dropped.
    pub(crate) rest: Option<Vec3>,
}

impl Body {
    /// At rest on a steep face by the pixel clip ([`Rules::perch_cos`]).
    pub fn perched(&self) -> bool {
        self.perched
    }

    /// A body standing still with its feet at `pos`.
    pub fn at(pos: Vec3) -> Self {
        Self {
            pos,
            ..Self::default()
        }
    }
}

/// What one step asks of the body.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Intent {
    /// The way to move, horizontal; zero for no movement. Its length does not matter.
    pub dir: Vec3,
    /// How fast, in yards a second.
    pub speed: f32,
    /// Jump, if the body stands.
    pub jump: bool,
    /// The speed of the one push a jump from standing may be given in the air.
    pub nudge_speed: f32,
}

/// What one step came to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outcome {
    /// Held up by the world and not rising.
    pub grounded: bool,
    /// A jump took off in this step.
    pub jumped: bool,
    /// The push in the air was given in this step.
    pub air_nudged: bool,
}
