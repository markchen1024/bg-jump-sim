//! Mouse movement that arrives as places on the screen.
//!
//! A mouse reports steps: so far right, so far down. A remote desktop, a tablet or a touch
//! screen reports places instead: where the pointer is, on a scale from 0 to 65535 across the
//! screen. The window library the game is built on hands both on as steps (winit 0.30,
//! `platform_impl/windows/event_loop.rs`: the test for a relative report is one that every
//! report passes). A place read as a step is a step of tens of thousands of pixels: the game's
//! camera is thrown to straight overhead and spun, at each report.
//!
//! [`Pointing`] makes the places into the steps between them. The library does not say which a
//! report is, so it is told by its size: no mouse moves [`NO_STEP`] counts in one report.

use bevy::math::Vec2;

/// The far edge of the screen, on the scale places are reported on.
pub const FULL: f32 = 65535.0;

/// A report this long on either axis is no step of a mouse: it is a place.
pub const NO_STEP: f32 = 6000.0;

/// A report within this of the last place, soon after it, is the next place: near the screen's
/// near corner a place is as small as a step.
pub const NEAR: f32 = 6000.0;

/// Seconds after which the last place is no longer where the pointer is taken to be.
pub const STALE: f32 = 0.5;

/// Which reports were places, and where the last one was.
#[derive(Debug, Default)]
pub struct Pointing {
    last: Option<(Vec2, f32)>,
}

impl Pointing {
    /// The step that `report`, made at `now` seconds, stands for on a screen of `screen`
    /// pixels: a mouse's step as it is, a place as the way to it from the place before. The
    /// first place after a pause is no step at all, there being none to measure from.
    ///
    /// A report with a part below zero is always a step. A mouse used beside a remote pointer
    /// is told from it only by that and by size: a small step down and to the right, made
    /// within [`STALE`] of a place in the screen's near corner, is taken for a place.
    pub fn step(&mut self, now: f32, report: Vec2, screen: Vec2) -> Vec2 {
        let before = self.last.filter(|&(_, at)| now - at <= STALE);
        let beside = before.is_some_and(|(was, _)| (report - was).length() <= NEAR);
        let place = report.min_element() >= 0.0 && (report.max_element() >= NO_STEP || beside);
        if !place {
            return report;
        }
        self.last = Some((report, now));
        before.map_or(Vec2::ZERO, |(was, _)| (report - was) * screen / FULL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Vec2 = Vec2::new(3440.0, 1440.0);

    fn close(a: Vec2, b: Vec2) -> bool {
        (a - b).length() < 0.01
    }

    #[test]
    fn a_mouse_is_left_alone() {
        let mut pointing = Pointing::default();
        for (n, step) in [
            (3.0, -2.0),
            (120.0, 40.0),
            (-5.0, 9.0),
            (12.0, 7.0),
            (0.0, 1.0),
        ]
        .into_iter()
        .enumerate()
        {
            let step = Vec2::new(step.0, step.1);
            assert_eq!(pointing.step(n as f32 * 0.001, step, SCREEN), step);
        }
    }

    #[test]
    fn places_become_the_steps_between_them() {
        let mut pointing = Pointing::default();
        // The first place has none before it.
        assert_eq!(
            pointing.step(0.00, Vec2::new(36444.0, 50000.0), SCREEN),
            Vec2::ZERO
        );
        // Up by 2000 of 65535, on a screen 1440 high.
        let up = pointing.step(0.03, Vec2::new(36444.0, 48000.0), SCREEN);
        assert!(close(up, Vec2::new(0.0, -43.95)), "{up}");
        // Right by 556 of 65535, on a screen 3440 wide.
        let right = pointing.step(0.06, Vec2::new(37000.0, 48000.0), SCREEN);
        assert!(close(right, Vec2::new(29.19, 0.0)), "{right}");
    }

    #[test]
    fn a_pointer_held_still_moves_nothing() {
        // What a session of the game showed with the cursor locked: the same place, over and
        // over, each one thrown at the camera as a step.
        let mut pointing = Pointing::default();
        for n in 0..5 {
            let step = pointing.step(n as f32 * 0.03, Vec2::new(36444.0, 35589.0), SCREEN);
            assert_eq!(step, Vec2::ZERO);
        }
    }

    #[test]
    fn a_place_in_the_near_corner_is_still_a_place() {
        let mut pointing = Pointing::default();
        pointing.step(0.00, Vec2::new(7000.0, 6500.0), SCREEN);
        // As small as a mouse's step, and yet the next place: 4000 of 65535 left and up.
        let step = pointing.step(0.03, Vec2::new(3000.0, 2500.0), SCREEN);
        assert!(close(step, Vec2::new(-209.96, -87.89)), "{step}");
    }

    #[test]
    fn the_first_place_after_a_pause_is_no_step() {
        let mut pointing = Pointing::default();
        pointing.step(0.0, Vec2::new(30000.0, 30000.0), SCREEN);
        // Two seconds on, the pointer may have been moved by anything.
        assert_eq!(
            pointing.step(2.0, Vec2::new(40000.0, 30000.0), SCREEN),
            Vec2::ZERO
        );
        let step = pointing.step(2.03, Vec2::new(40100.0, 30000.0), SCREEN);
        assert!(close(step, Vec2::new(5.25, 0.0)), "{step}");
    }

    #[test]
    fn a_mouse_beside_a_remote_pointer_keeps_its_steps() {
        let mut pointing = Pointing::default();
        pointing.step(0.00, Vec2::new(36000.0, 35000.0), SCREEN);
        // Down and to the right like a place, but nowhere near the last one, and small.
        let step = Vec2::new(5.0, 3.0);
        assert_eq!(pointing.step(0.01, step, SCREEN), step);
        // A step up and to the left is never a place.
        let step = Vec2::new(-40.0, -12.0);
        assert_eq!(pointing.step(0.02, step, SCREEN), step);
        // And the places go on from where they were.
        let step = pointing.step(0.03, Vec2::new(36100.0, 35000.0), SCREEN);
        assert!(close(step, Vec2::new(5.25, 0.0)), "{step}");
    }
}
