//! What a jump came to, measured as it is flown: how high, how far, how long. And the place to
//! come back to for another try.

use std::collections::VecDeque;

use bevy::prelude::*;

/// How many finished flights' paths are kept to draw.
pub const TRAILS_KEPT: usize = 5;

/// The shortest time off the ground that counts as a flight, in seconds. A body leaves the
/// ground for a step or two when it bumps a slope too steep for it, and that is no jump to read
/// out in place of the last one.
pub const SHORTEST_FLIGHT: f32 = 0.1;

/// One flight, from the last place the body stood to the first place it stood again. Measured
/// step to step, so a sixtieth of a second and one step's run coarse at the usual rate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JumpStats {
    /// How far above the take-off point the feet got.
    pub rise: f32,
    /// How far below the take-off point the landing is; negative when it is above.
    pub drop: f32,
    /// The level distance from take-off to landing.
    pub across: f32,
    /// The time in the air.
    pub seconds: f32,
    /// The level speed the flight began with.
    pub take_off_speed: f32,
    pub from: Vec3,
    pub to: Vec3,
}

/// A place and facing to be put back at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SavePoint {
    pub pos: Vec3,
    pub yaw: f32,
}

/// Watches a body step by step and keeps what its flights came to.
#[derive(Clone, Debug, Default)]
pub struct Recorder {
    /// The last flight that ended.
    pub last: Option<JumpStats>,
    /// The flight in progress, the take-off point first; empty on the ground.
    pub trail: Vec<Vec3>,
    /// The paths of the last few flights that ended, the oldest first.
    pub trails: VecDeque<Vec<Vec3>>,
    /// Where the body last stood.
    stood: Option<Vec3>,
    top: f32,
    seconds: f32,
    speed: f32,
}

impl Recorder {
    /// One step's result: where the feet are, the level speed, and whether the body stands.
    pub fn feed(&mut self, pos: Vec3, horiz_speed: f32, grounded: bool, dt: f32) {
        if !grounded {
            if self.trail.is_empty() {
                let from = self.stood.unwrap_or(pos);
                self.trail.push(from);
                self.top = from.y;
                self.seconds = 0.0;
                self.speed = horiz_speed;
            }
            self.trail.push(pos);
            self.top = self.top.max(pos.y);
            self.seconds += dt;
        } else if !self.trail.is_empty() && self.seconds + dt < SHORTEST_FLIGHT {
            self.trail.clear();
        } else if !self.trail.is_empty() {
            let from = self.trail[0];
            self.trail.push(pos);
            self.last = Some(JumpStats {
                rise: (self.top - from.y).max(0.0),
                drop: from.y - pos.y,
                across: (pos - from).xz().length(),
                seconds: self.seconds + dt,
                take_off_speed: self.speed,
                from,
                to: pos,
            });
            self.trails.push_back(std::mem::take(&mut self.trail));
            while self.trails.len() > TRAILS_KEPT {
                self.trails.pop_front();
            }
        }
        if grounded {
            self.stood = Some(pos);
        }
    }

    /// The body was put somewhere by hand: whatever flight was in progress is not a jump.
    pub fn reset(&mut self) {
        self.trail.clear();
        self.stood = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    /// Feeds a flight that leaves `from` at `speed` yd/s northward with `up` yd/s, over level
    /// ground, with a second on the ground either side of it.
    fn flown(recorder: &mut Recorder, from: Vec3, speed: f32, up: f32) {
        const G: f32 = 19.291_105;
        let run = |r: &mut Recorder, at: Vec3| {
            for _ in 0..60 {
                r.feed(at, speed, true, DT);
            }
        };
        run(recorder, from);
        let mut t = 0.0;
        loop {
            t += DT;
            let y = up * t - 0.5 * G * t * t;
            if y <= 0.0 && t > DT {
                let landed = from + Vec3::new(0.0, 0.0, -speed * t);
                recorder.feed(landed, speed, true, DT);
                run(recorder, landed);
                return;
            }
            recorder.feed(from + Vec3::new(0.0, y, -speed * t), speed, false, DT);
        }
    }

    #[test]
    fn a_flight_is_measured_from_take_off_to_landing() {
        let mut r = Recorder::default();
        assert!(r.last.is_none());
        flown(&mut r, Vec3::new(5.0, 2.0, 0.0), 7.0, 7.955_547);
        let j = r.last.expect("a jump on record");
        assert!((j.rise - 1.6404).abs() < 0.01, "rose {}", j.rise);
        assert!(j.drop.abs() < 1e-3, "landed level: {}", j.drop);
        assert!((j.seconds - 0.8248).abs() < 0.02, "{} s", j.seconds);
        assert!((j.across - 7.0 * j.seconds).abs() < 0.01, "{} yd", j.across);
        assert_eq!(j.take_off_speed, 7.0);
        assert_eq!(j.from, Vec3::new(5.0, 2.0, 0.0));
        assert!((j.to.z + j.across).abs() < 1e-4 && j.to.y == 2.0);
    }

    #[test]
    fn a_blip_off_the_ground_is_no_flight() {
        let mut r = Recorder::default();
        let at = Vec3::new(1.0, 0.0, 1.0);
        r.feed(at, 7.0, true, DT);
        // Two steps of leaving the ground, as a body does bumping a slope too steep for it.
        for _ in 0..2 {
            r.feed(at, 7.0, false, DT);
        }
        r.feed(at, 7.0, true, DT);
        assert_eq!(r.last, None);
        assert!(r.trails.is_empty() && r.trail.is_empty());
        // The flight before it stays the one read out.
        flown(&mut r, at, 7.0, 7.955_547);
        let jump = r.last;
        assert!(jump.is_some());
        for _ in 0..2 {
            r.feed(at, 7.0, false, DT);
        }
        r.feed(at, 7.0, true, DT);
        assert_eq!(r.last, jump);
        assert_eq!(r.trails.len(), 1);
    }

    #[test]
    fn walking_records_nothing() {
        let mut r = Recorder::default();
        for i in 0..300 {
            r.feed(Vec3::new(0.0, 0.0, -(i as f32) * 0.1), 7.0, true, DT);
        }
        assert!(r.last.is_none() && r.trails.is_empty() && r.trail.is_empty());
    }

    #[test]
    fn a_step_off_a_ledge_counts_as_a_flight_with_no_rise() {
        let mut r = Recorder::default();
        r.feed(Vec3::new(0.0, 10.0, 0.0), 7.0, true, DT);
        for i in 1..=30 {
            let t = i as f32 * DT;
            r.feed(Vec3::new(0.0, 10.0 - 9.6 * t * t, -7.0 * t), 7.0, false, DT);
        }
        r.feed(Vec3::new(0.0, 7.6, -3.6), 7.0, true, DT);
        let j = r.last.expect("the drop is on record");
        assert_eq!(j.rise, 0.0);
        assert!((j.drop - 2.4).abs() < 1e-4, "dropped {}", j.drop);
        assert!((j.across - 3.6).abs() < 1e-4);
    }

    #[test]
    fn the_flight_in_progress_can_be_read_as_it_goes() {
        let mut r = Recorder::default();
        r.feed(Vec3::ZERO, 7.0, true, DT);
        r.feed(Vec3::new(0.0, 0.5, -0.1), 7.0, false, DT);
        r.feed(Vec3::new(0.0, 0.9, -0.2), 7.0, false, DT);
        assert_eq!(r.trail.len(), 3, "the take-off point and two in the air");
        assert!(r.last.is_none(), "not landed yet");
    }

    #[test]
    fn only_the_last_five_trails_are_kept() {
        let mut r = Recorder::default();
        for n in 0..7 {
            flown(&mut r, Vec3::new(n as f32 * 10.0, 0.0, 0.0), 7.0, 7.955_547);
        }
        assert_eq!(r.trails.len(), 5);
        assert_eq!(r.trails[0][0].x, 20.0, "the oldest two are gone");
        assert_eq!(r.trails[4][0].x, 60.0);
        assert!(r.trail.is_empty(), "nothing in progress on the ground");
    }

    #[test]
    fn being_put_somewhere_else_ends_the_record_without_a_jump() {
        let mut r = Recorder::default();
        r.feed(Vec3::ZERO, 7.0, true, DT);
        r.feed(Vec3::new(0.0, 0.5, -0.1), 7.0, false, DT);
        r.reset();
        r.feed(Vec3::new(50.0, 0.0, 0.0), 0.0, true, DT);
        assert!(r.last.is_none() && r.trails.is_empty() && r.trail.is_empty());
    }
}
