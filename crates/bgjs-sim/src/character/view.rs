//! The camera behind the character: it circles a point by the head, as far out as the wheel
//! says and no further than what stands in the way.

use bevy::prelude::*;

use crate::camera::PITCH_LIMIT;

/// How near and how far the wheel takes the camera, in yards.
pub const DISTANCE_RANGE: (f32, f32) = (2.0, 30.0);
/// How far out the camera starts.
pub const DISTANCE_DEFAULT: f32 = 10.0;
/// The nearest the camera comes to its pivot when something is in the way.
pub const DISTANCE_LEAST: f32 = 0.3;
/// How far short of what is in the way the camera stops.
pub const EYE_CLEARANCE: f32 = 0.2;
/// The downward look the camera starts with, in radians.
const PITCH_DEFAULT: f32 = -0.35;
/// Radians of turn for a pixel of drag, as the free camera's.
const LOOK: f32 = 0.003;
/// The share of the distance one notch of the wheel takes.
const ZOOM_STEP: f32 = 0.1;

/// Where the camera is about its pivot: the way it looks, and how far back it sits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit {
    /// About +Y, leftward positive, 0 looking north (−Z): the body's own convention.
    pub yaw: f32,
    /// Negative looks down.
    pub pitch: f32,
    pub distance: f32,
}

impl Orbit {
    /// Behind a body facing `yaw`, looking a little down on it.
    pub fn behind(yaw: f32) -> Self {
        Self {
            yaw,
            pitch: PITCH_DEFAULT,
            distance: DISTANCE_DEFAULT,
        }
    }

    /// A drag of the mouse by `pixels`.
    pub fn drag(&mut self, pixels: Vec2) {
        self.yaw -= pixels.x * LOOK;
        self.pitch = (self.pitch - pixels.y * LOOK).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }
}

/// The camera's rotation.
pub fn rotation(orbit: &Orbit) -> Quat {
    Quat::from_euler(EulerRot::YXZ, orbit.yaw, orbit.pitch, 0.0)
}

/// The way from the pivot out to the camera.
pub fn outward(orbit: &Orbit) -> Vec3 {
    rotation(orbit) * Vec3::Z
}

/// Where the camera sits: [`Orbit::distance`] out from `pivot`, or just short of `blocked_at`
/// when something stands that near along the way.
pub fn eye(orbit: &Orbit, pivot: Vec3, blocked_at: Option<f32>) -> Vec3 {
    let out = blocked_at
        .map_or(orbit.distance, |at| {
            (at - EYE_CLEARANCE).min(orbit.distance)
        })
        .max(DISTANCE_LEAST);
    pivot + outward(orbit) * out
}

/// The distance after `wheel` notches: forward comes nearer.
pub fn zoomed(distance: f32, wheel: f32) -> f32 {
    (distance * (1.0 - wheel * ZOOM_STEP)).clamp(DISTANCE_RANGE.0, DISTANCE_RANGE.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_eye_sits_behind_and_above_and_looks_at_the_pivot() {
        let orbit = Orbit::behind(0.0);
        assert_eq!(orbit.distance, DISTANCE_DEFAULT);
        let pivot = Vec3::new(3.0, 2.0, -4.0);
        let at = eye(&orbit, pivot, None);
        // Facing north (−Z), behind is south (+Z).
        assert!(at.z > pivot.z + 5.0 && at.y > pivot.y + 1.0 && (at.x - pivot.x).abs() < 1e-4);
        assert!(((at - pivot).length() - DISTANCE_DEFAULT).abs() < 1e-4);
        let looks = rotation(&orbit) * Vec3::NEG_Z;
        assert!((looks - (pivot - at).normalize()).length() < 1e-4);
    }

    #[test]
    fn the_eye_comes_in_when_something_is_in_the_way() {
        let orbit = Orbit::behind(1.0);
        let pivot = Vec3::ZERO;
        let open = (eye(&orbit, pivot, None) - pivot).length();
        let blocked = (eye(&orbit, pivot, Some(4.0)) - pivot).length();
        assert!((open - DISTANCE_DEFAULT).abs() < 1e-4);
        assert!((blocked - (4.0 - EYE_CLEARANCE)).abs() < 1e-4, "{blocked}");
        // Never through the pivot, and never further than asked.
        assert!((eye(&orbit, pivot, Some(0.0)) - pivot).length() >= DISTANCE_LEAST - 1e-4);
        assert!(
            ((eye(&orbit, pivot, Some(50.0)) - pivot).length() - DISTANCE_DEFAULT).abs() < 1e-4
        );
    }

    #[test]
    fn the_wheel_zooms_within_its_range() {
        let nearer = zoomed(10.0, 1.0);
        assert!(nearer < 10.0);
        assert!(zoomed(10.0, -1.0) > 10.0);
        assert_eq!((0..200).fold(10.0, |d, _| zoomed(d, 1.0)), DISTANCE_RANGE.0);
        assert_eq!(
            (0..200).fold(10.0, |d, _| zoomed(d, -1.0)),
            DISTANCE_RANGE.1
        );
    }

    #[test]
    fn a_drag_turns_the_view_and_stops_short_of_straight_up_or_down() {
        let mut orbit = Orbit::behind(0.0);
        orbit.drag(Vec2::new(100.0, 0.0));
        assert!(orbit.yaw < 0.0, "the mouse to the right looks to the right");
        orbit.drag(Vec2::new(0.0, 1.0e6));
        assert_eq!(orbit.pitch, -crate::camera::PITCH_LIMIT);
        orbit.drag(Vec2::new(0.0, -1.0e7));
        assert_eq!(orbit.pitch, crate::camera::PITCH_LIMIT);
    }
}
