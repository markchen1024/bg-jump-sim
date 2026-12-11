//! How the two keys of a wall jump were pressed. A body at rest that is to jump off at a run
//! needs forward and jump to go down in the same frame: forward a frame early and the body
//! moves first, which on a steep face is a slide; jump a frame early and it is a standing jump.
//! This watches the two keys and says how far apart they were, for the hands to learn it.

use bevy::prelude::*;

use crate::text::t;

/// Presses further apart than this are not one try, in seconds.
pub const APART: f32 = 0.25;

/// How long what a try came to stays on the screen, in seconds.
pub const SHOWN: f32 = 4.0;

/// What one try at the two keys came to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pressed {
    /// Both in one frame.
    Together,
    /// Forward went down first, by so many frames and seconds.
    ForwardFirst { frames: u32, seconds: f32 },
    /// Jump went down first, by so many frames and seconds.
    JumpFirst { frames: u32, seconds: f32 },
}

/// The two keys as the frames saw them.
#[derive(Resource, Default, Clone, PartialEq, Debug)]
pub struct Presses {
    frame: u64,
    /// The frame and the time forward last went down, while it may still be half of a try.
    forward: Option<(u64, f32)>,
    jump: Option<(u64, f32)>,
    /// The last try and when it was made.
    pub last: Option<(Pressed, f32)>,
    /// How many tries in a row, the last included, were together.
    pub streak: u32,
}

impl Presses {
    /// One frame at `now` seconds: whether forward went down in it, and whether jump did. A try
    /// is two presses within [`APART`] of one another, and is answered in the frame of its
    /// second: forward held long before the jump is a running jump and no try.
    pub fn frame(&mut self, now: f32, forward: bool, jump: bool) -> Option<Pressed> {
        self.frame += 1;
        let fresh = |press: &Option<(u64, f32)>| press.filter(|&(_, at)| now - at <= APART);
        self.forward = fresh(&self.forward);
        self.jump = fresh(&self.jump);
        if forward {
            self.forward = Some((self.frame, now));
        }
        if jump {
            self.jump = Some((self.frame, now));
        }
        let (Some((forward_frame, forward_at)), Some((jump_frame, jump_at))) =
            (self.forward, self.jump)
        else {
            return None;
        };
        (self.forward, self.jump) = (None, None);
        let frames = forward_frame.abs_diff(jump_frame) as u32;
        let seconds = (forward_at - jump_at).abs();
        let pressed = match forward_frame.cmp(&jump_frame) {
            std::cmp::Ordering::Equal => Pressed::Together,
            std::cmp::Ordering::Less => Pressed::ForwardFirst { frames, seconds },
            std::cmp::Ordering::Greater => Pressed::JumpFirst { frames, seconds },
        };
        self.streak = if pressed == Pressed::Together {
            self.streak + 1
        } else {
            0
        };
        self.last = Some((pressed, now));
        Some(pressed)
    }

    /// What the screen says of the last try: nothing once it is [`SHOWN`] seconds old.
    pub fn line(&self, cjk: bool, now: f32) -> String {
        match self.last {
            Some((pressed, at)) if now - at <= SHOWN => words(cjk, pressed, self.streak),
            _ => String::new(),
        }
    }
}

/// One try in words: how the keys went down, and what the mover makes of a body at rest
/// pressed so.
pub fn words(cjk: bool, pressed: Pressed, streak: u32) -> String {
    let head = t(cjk, "前进+跳：", "Forward+jump: ");
    let ms = |seconds: f32| (seconds * 1000.0).round();
    let frames_en = |frames: u32| if frames == 1 { "frame" } else { "frames" };
    match (pressed, cjk) {
        (Pressed::Together, true) if streak > 1 => format!("{head}同一帧，连续 {streak} 次"),
        (Pressed::Together, true) => format!("{head}同一帧"),
        (Pressed::Together, false) if streak > 1 => {
            format!("{head}the same frame, {streak} in a row")
        }
        (Pressed::Together, false) => format!("{head}the same frame"),
        (Pressed::ForwardFirst { frames, seconds }, true) => format!(
            "{head}前进早了 {frames} 帧（{} 毫秒）：人先动了，卡在陡面上时这样会先滑下去",
            ms(seconds)
        ),
        (Pressed::ForwardFirst { frames, seconds }, false) => format!(
            "{head}forward {frames} {} early ({} ms): the body moves first, and from a steep \
             face that is a slide",
            frames_en(frames),
            ms(seconds)
        ),
        (Pressed::JumpFirst { frames, seconds }, true) => format!(
            "{head}跳早了 {frames} 帧（{} 毫秒）：成了原地跳，空中补的前进只有走路的速度",
            ms(seconds)
        ),
        (Pressed::JumpFirst { frames, seconds }, false) => format!(
            "{head}jump {frames} {} early ({} ms): a standing jump, with a walk's push in the air",
            frames_en(frames),
            ms(seconds)
        ),
    }
}

/// The keys that move forward as the game binds them from the start; both mouse buttons held
/// do too.
const FORWARD: [KeyCode; 2] = [KeyCode::KeyW, KeyCode::ArrowUp];

/// The keys that jump as the game binds them from the start.
const JUMP: [KeyCode; 2] = [KeyCode::Space, KeyCode::Numpad0];

/// Watches the two keys, a frame at a time.
pub(super) fn watch(
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut presses: ResMut<Presses>,
    mut held: Local<bool>,
) {
    let forward = keys.any_pressed(FORWARD)
        || (mouse.pressed(MouseButton::Left) && mouse.pressed(MouseButton::Right));
    let went_down = forward && !*held;
    *held = forward;
    let jump = keys.any_just_pressed(JUMP);
    if let Some(pressed) = presses.frame(time.elapsed_secs(), went_down, jump) {
        info!("bgjs: {}", words(false, pressed, presses.streak));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1.0 / 60.0;

    /// Runs frames from time 0, a frame every sixtieth: `(forward, jump)` each.
    fn run(presses: &mut Presses, from: usize, frames: &[(bool, bool)]) -> Vec<Option<Pressed>> {
        frames
            .iter()
            .enumerate()
            .map(|(i, &(forward, jump))| presses.frame((from + i) as f32 * FRAME, forward, jump))
            .collect()
    }

    #[test]
    fn both_keys_in_one_frame_are_together_and_are_counted_in_a_row() {
        let mut presses = Presses::default();
        let said = run(&mut presses, 0, &[(false, false), (true, true)]);
        assert_eq!(said, [None, Some(Pressed::Together)]);
        assert_eq!(presses.streak, 1);
        let said = run(&mut presses, 60, &[(true, true)]);
        assert_eq!(said, [Some(Pressed::Together)]);
        assert_eq!(presses.streak, 2);
        assert_eq!(presses.last, Some((Pressed::Together, 1.0)));
    }

    #[test]
    fn forward_first_says_by_how_many_frames_and_ends_the_row() {
        let mut presses = Presses::default();
        run(&mut presses, 0, &[(true, true)]);
        assert_eq!(presses.streak, 1);
        let said = run(
            &mut presses,
            30,
            &[(true, false), (false, false), (false, true)],
        );
        let Some(Pressed::ForwardFirst { frames, seconds }) = said[2] else {
            panic!("{said:?}");
        };
        assert_eq!((said[0], said[1]), (None, None));
        assert_eq!(frames, 2);
        assert!((seconds - 2.0 * FRAME).abs() < 1e-5, "{seconds}");
        assert_eq!(presses.streak, 0);
    }

    #[test]
    fn jump_first_says_so() {
        let mut presses = Presses::default();
        let said = run(&mut presses, 0, &[(false, true), (true, false)]);
        let Some(Pressed::JumpFirst { frames, seconds }) = said[1] else {
            panic!("{said:?}");
        };
        assert_eq!(frames, 1);
        assert!((seconds - FRAME).abs() < 1e-5, "{seconds}");
    }

    #[test]
    fn a_jump_at_a_run_is_no_try() {
        // Forward went down half a second before the jump: running, then a jump.
        let mut presses = Presses::default();
        let mut frames = vec![(true, false)];
        frames.extend(std::iter::repeat_n((false, false), 29));
        frames.push((false, true));
        let said = run(&mut presses, 0, &frames);
        assert!(said.iter().all(Option::is_none), "{said:?}");
        assert_eq!(presses.last, None);
        // And that jump does not wait for a forward to come either, once it is old.
        let later = run(&mut presses, 100, &[(true, false)]);
        assert_eq!(later, [None]);
    }

    #[test]
    fn a_try_uses_its_presses_up() {
        let mut presses = Presses::default();
        let said = run(
            &mut presses,
            0,
            &[(true, true), (false, true), (true, false)],
        );
        // The second jump and the second forward are a try of their own, not one with the first.
        assert_eq!(said[0], Some(Pressed::Together));
        assert_eq!(said[1], None);
        assert!(matches!(
            said[2],
            Some(Pressed::JumpFirst { frames: 1, .. })
        ));
    }

    #[test]
    fn a_try_is_said_in_words_with_what_it_comes_to() {
        let zh = words(true, Pressed::Together, 3);
        assert!(zh.contains("同一帧") && zh.contains("连续 3 次"), "{zh}");
        let once = words(true, Pressed::Together, 1);
        assert!(once.contains("同一帧") && !once.contains("连续"), "{once}");
        let early = words(
            true,
            Pressed::ForwardFirst {
                frames: 2,
                seconds: 0.0333,
            },
            0,
        );
        assert!(
            early.contains("前进早了 2 帧") && early.contains("33 毫秒") && early.contains("滑"),
            "{early}"
        );
        let late = words(
            false,
            Pressed::JumpFirst {
                frames: 1,
                seconds: 0.0167,
            },
            0,
        );
        assert!(
            late.contains("jump 1 frame early")
                && late.contains("17 ms")
                && late.contains("standing jump"),
            "{late}"
        );
        let en = words(false, Pressed::Together, 2);
        assert!(
            en.contains("the same frame") && en.contains("2 in a row"),
            "{en}"
        );
    }

    #[test]
    fn the_keys_are_watched_a_frame_at_a_time() {
        let mut app = App::new();
        app.add_plugins(bevy::time::TimePlugin)
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<Presses>()
            .add_systems(Update, watch);
        // No input plugin here: the frame's presses are cleared by hand, as it would.
        let keys = |app: &mut App, f: &dyn Fn(&mut ButtonInput<KeyCode>)| {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.clear();
            f(&mut keys);
        };
        app.update();

        // W in one frame and Space in the next, W still held: forward a frame early.
        keys(&mut app, &|k| k.press(KeyCode::KeyW));
        app.update();
        keys(&mut app, &|k| k.press(KeyCode::Space));
        app.update();
        let last = app.world().resource::<Presses>().last;
        assert!(
            matches!(last, Some((Pressed::ForwardFirst { frames: 1, .. }, _))),
            "{last:?}"
        );

        // Everything let go; then both mouse buttons, which run forward, and the other jump key
        // in one frame.
        keys(&mut app, &|k| k.release_all());
        app.update();
        keys(&mut app, &|k| k.press(KeyCode::Numpad0));
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.press(MouseButton::Left);
        mouse.press(MouseButton::Right);
        app.update();
        let presses = app.world().resource::<Presses>();
        assert!(
            matches!(presses.last, Some((Pressed::Together, _))),
            "{:?}",
            presses.last
        );
        assert_eq!(presses.streak, 1);
    }

    #[test]
    fn the_last_try_is_on_the_screen_for_a_while_and_then_gone() {
        let mut presses = Presses::default();
        assert_eq!(presses.line(true, 0.0), "");
        presses.frame(10.0, true, true);
        assert!(presses.line(true, 10.5).contains("同一帧"));
        assert!(presses.line(true, 10.0 + SHOWN - 0.01).contains("同一帧"));
        assert_eq!(presses.line(true, 10.0 + SHOWN + 0.01), "");
    }
}
