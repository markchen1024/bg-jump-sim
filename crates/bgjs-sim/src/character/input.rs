//! From the keyboard and mouse to what a body is asked to do, and from a frame of the screen to
//! steps of the simulation.

use bevy::prelude::*;
use bgjs_move::Controls;

/// The most simulated steps one frame of the screen is caught up with. A frame longer than
/// that is a hitch, and the time over is dropped: the body does not leap to make it up.
pub const MOST_STEPS: u32 = 8;

/// What the keys and mouse buttons held this frame ask of the body. W and S go forward and
/// back; A and D turn, or strafe while the right button steers; both buttons together run
/// forward; Space jumps on the press. Q and E are not bound. The mouse's own turn is the
/// caller's to fill in.
pub fn controls(keys: &ButtonInput<KeyCode>, buttons: &ButtonInput<MouseButton>) -> Controls {
    let steer = buttons.pressed(MouseButton::Right);
    let look = buttons.pressed(MouseButton::Left);
    Controls {
        forward: keys.pressed(KeyCode::KeyW) || (steer && look),
        back: keys.pressed(KeyCode::KeyS),
        left: keys.pressed(KeyCode::KeyA),
        right: keys.pressed(KeyCode::KeyD),
        steer_by_mouse: steer,
        jump: keys.just_pressed(KeyCode::Space),
        mouse_yaw: 0.0,
    }
}

/// How many simulated steps of `1 / sim_fps` seconds a frame of `frame_dt` seconds owes, with
/// `carry` keeping the part of a step left over for the next frame.
pub fn steps_owed(carry: &mut f32, frame_dt: f32, sim_fps: f32) -> u32 {
    let sane = frame_dt.is_finite() && frame_dt >= 0.0 && sim_fps.is_finite() && sim_fps > 0.0;
    if !sane {
        return 0;
    }
    *carry += frame_dt;
    let owed = (*carry * sim_fps).floor();
    if owed > MOST_STEPS as f32 {
        *carry = 0.0;
        return MOST_STEPS;
    }
    *carry -= owed / sim_fps;
    owed as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(down: &[KeyCode]) -> ButtonInput<KeyCode> {
        let mut input = ButtonInput::default();
        for key in down {
            input.press(*key);
        }
        input
    }

    fn buttons(down: &[MouseButton]) -> ButtonInput<MouseButton> {
        let mut input = ButtonInput::default();
        for button in down {
            input.press(*button);
        }
        input
    }

    #[test]
    fn w_and_s_go_forward_and_back() {
        let c = controls(&keys(&[KeyCode::KeyW]), &buttons(&[]));
        assert!(c.forward && !c.back && !c.left && !c.right && !c.steer_by_mouse);
        assert!(controls(&keys(&[KeyCode::KeyS]), &buttons(&[])).back);
    }

    #[test]
    fn a_and_d_turn_until_the_right_button_is_held() {
        let turning = controls(&keys(&[KeyCode::KeyA]), &buttons(&[]));
        assert!(turning.left && !turning.steer_by_mouse);
        let strafing = controls(&keys(&[KeyCode::KeyD]), &buttons(&[MouseButton::Right]));
        assert!(strafing.right && strafing.steer_by_mouse);
        // The left button turns the camera alone, and A and D still turn the body.
        assert!(!controls(&keys(&[KeyCode::KeyA]), &buttons(&[MouseButton::Left])).steer_by_mouse);
    }

    #[test]
    fn both_buttons_run_forward() {
        let both = controls(
            &keys(&[]),
            &buttons(&[MouseButton::Left, MouseButton::Right]),
        );
        assert!(both.forward && both.steer_by_mouse);
        assert!(!controls(&keys(&[]), &buttons(&[MouseButton::Right])).forward);
        assert!(!controls(&keys(&[]), &buttons(&[MouseButton::Left])).forward);
    }

    #[test]
    fn space_is_a_jump_only_on_the_press() {
        let mut input = keys(&[KeyCode::Space]);
        assert!(controls(&input, &buttons(&[])).jump);
        // The next frame it is still down, and no longer a press.
        input.clear_just_pressed(KeyCode::Space);
        assert!(!controls(&input, &buttons(&[])).jump);
    }

    #[test]
    fn q_and_e_do_nothing() {
        let c = controls(&keys(&[KeyCode::KeyQ, KeyCode::KeyE]), &buttons(&[]));
        assert_eq!(c, Controls::default());
    }

    #[test]
    fn a_long_frame_owes_at_most_eight_steps_and_forgets_the_rest() {
        let mut carry = 0.0;
        assert_eq!(steps_owed(&mut carry, 0.5, 60.0), MOST_STEPS);
        assert_eq!(carry, 0.0, "the rest of the half second is dropped");
        assert_eq!(steps_owed(&mut carry, 1.0 / 60.0 + 1e-4, 60.0), 1);
    }

    #[test]
    fn steps_keep_the_simulated_rate_whatever_the_screen_does() {
        for screen_fps in [30.0, 59.0, 60.0, 144.0, 240.0] {
            let mut carry = 0.0;
            let frames = (screen_fps * 10.0) as u32;
            let steps: u32 = (0..frames)
                .map(|_| steps_owed(&mut carry, 1.0 / screen_fps, 60.0))
                .sum();
            assert!(
                (599..=600).contains(&steps),
                "{steps} steps in 10 s at {screen_fps} fps"
            );
        }
    }

    #[test]
    fn a_rate_that_is_no_rate_owes_nothing() {
        let mut carry = 0.0;
        assert_eq!(steps_owed(&mut carry, 0.1, 0.0), 0);
        assert_eq!(steps_owed(&mut carry, f32::NAN, 60.0), 0);
        assert_eq!(carry, 0.0);
    }
}
