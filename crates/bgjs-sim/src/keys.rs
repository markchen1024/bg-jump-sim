//! Every key the simulator answers to, in one place.
//!
//! The simulator's own functions sit on F1–F12, the brackets, PageUp, PageDown, M and B, and for
//! the character on Enter, the number keys, minus, equals, T and R: clear of the keys a character
//! moves with (W, A, S, D, Space, the mouse) and of Q and E, which are left unbound.

use bevy::prelude::*;

use crate::load::LoadState;
use crate::style::{ColorMode, Opacity, OverlayStyle, SLOPE_LIMIT_RANGE};

/// One line of the key help.
pub struct KeyLine {
    pub keys: &'static str,
    pub zh: &'static str,
    pub en: &'static str,
}

const fn line(keys: &'static str, zh: &'static str, en: &'static str) -> KeyLine {
    KeyLine { keys, zh, en }
}

/// Every control, in the order the help shows them.
pub const ALL: &[KeyLine] = &[
    line(
        "F1",
        "显示 / 隐藏这张按键表",
        "show / hide this list of keys",
    ),
    line("W A S D", "飞行", "fly"),
    line("Space / C", "上升 / 下降", "up / down"),
    line(
        "Mouse drag",
        "按住左键或右键拖动：转镜头",
        "hold a button and drag: look",
    ),
    line("Ctrl", "加速", "fly faster"),
    line("Wheel", "调飞行速度", "flying speed"),
    line(
        "Click",
        "选中光标下的碰撞面",
        "select the face under the cursor",
    ),
    line(
        "Shift + Click",
        "再选一点，量两点之间的距离",
        "pick a second point and measure between the two",
    ),
    line("F2", "碰撞面 开/关", "collision faces on/off"),
    line(
        "F3",
        "按类别 / 按能否站立 上色",
        "colour by class / by slope",
    ),
    line(
        "F4",
        "不透明度：淡 → 中 → 只看碰撞面",
        "opacity: light, medium, faces only",
    ),
    line("F5", "地面 开/关", "ground on/off"),
    line("F6", "看得见的面 开/关", "visible faces on/off"),
    line("F7", "空气墙 开/关", "air walls on/off"),
    line("F8", "地块围墙 开/关", "chunk fences on/off"),
    line("F9", "只看空气墙和围墙", "air walls and fences only"),
    line("F10", "高亮依据是推断的面", "highlight inferred faces"),
    line(
        "[ / ]",
        "可站立坡度的上限 -1° / +1°",
        "walkable slope limit, a degree down / up",
    ),
    line(
        "M",
        "在选中的点上做标记（立刻存盘）",
        "mark the selected point (saved at once)",
    ),
    line(
        "B",
        "把当前镜头存成书签（立刻存盘）",
        "keep the camera as a bookmark (saved at once)",
    ),
    line(
        "PageDown / PageUp",
        "下一个 / 上一个镜头书签",
        "next / previous bookmark",
    ),
    line(
        "F11",
        "再存一次标记和书签",
        "save markers and bookmarks again",
    ),
    line(
        "F12",
        "重新读标记文件和效果文件",
        "read the marker file and the effects file again",
    ),
    line(
        "Enter",
        "在屏幕中心对着的地方放下角色；再按一次回到飞行",
        "put a character where the screen's centre points; again to fly",
    ),
    line(
        "[char] W S",
        "角色：前进 / 后退",
        "character: forward / back",
    ),
    line(
        "[char] A D",
        "角色：左转 / 右转；按住鼠标右键时是左右平移",
        "character: turn; strafe while the right button is held",
    ),
    line("[char] Space", "角色：跳", "character: jump"),
    line(
        "[char] Mouse",
        "角色：左键拖动转镜头，右键拖动转身，两键一起向前跑，滚轮调远近",
        "character: left drag looks, right drag turns, both buttons run, wheel zooms",
    ),
    line(
        "1 - 9",
        "角色：效果（火箭靴、降落伞、形态等），数值在 bgjs/effects.toml 里改",
        "character: effects (rocket boots, parachute, forms...), set in bgjs/effects.toml",
    ),
    line(
        "- / =",
        "角色：手动调跑速 -5% / +5%",
        "character: run speed by hand, 5% down / up",
    ),
    line("T", "角色：存点", "character: save this spot"),
    line(
        "R",
        "角色：回到存点（没存过就回到放下的地方）",
        "character: back to the saved spot, or to where it was put",
    ),
];

/// The key that shows and hides the list of keys.
pub const HELP_KEY: KeyCode = KeyCode::F1;

/// The style after `key`, or `None` when the key is not the overlay's or changes nothing.
pub fn overlay_key(style: &OverlayStyle, key: KeyCode) -> Option<OverlayStyle> {
    let mut s = style.clone();
    match key {
        KeyCode::F2 => s.on = !s.on,
        KeyCode::F3 => {
            s.mode = match s.mode {
                ColorMode::Class => ColorMode::Slope,
                ColorMode::Slope => ColorMode::Class,
            }
        }
        KeyCode::F4 => {
            s.opacity = match s.opacity {
                Opacity::Light => Opacity::Medium,
                Opacity::Medium => Opacity::Solid,
                Opacity::Solid => Opacity::Light,
            }
        }
        KeyCode::F5 => s.show[0] = !s.show[0],
        KeyCode::F6 => s.show[1] = !s.show[1],
        KeyCode::F7 => s.show[2] = !s.show[2],
        KeyCode::F8 => s.show[3] = !s.show[3],
        KeyCode::F9 => s.only_invisible = !s.only_invisible,
        KeyCode::F10 => s.highlight_inferred = !s.highlight_inferred,
        KeyCode::BracketLeft => {
            s.slope_limit_deg = (s.slope_limit_deg - 1.0).max(SLOPE_LIMIT_RANGE.0);
        }
        KeyCode::BracketRight => {
            s.slope_limit_deg = (s.slope_limit_deg + 1.0).min(SLOPE_LIMIT_RANGE.1);
        }
        _ => return None,
    }
    (s != *style).then_some(s)
}

/// What a key asks of the markers and bookmarks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MarkerAction {
    AddMarker,
    AddBookmark,
    NextBookmark,
    PreviousBookmark,
    Save,
    Reload,
}

pub fn marker_action(key: KeyCode) -> Option<MarkerAction> {
    Some(match key {
        KeyCode::KeyM => MarkerAction::AddMarker,
        KeyCode::KeyB => MarkerAction::AddBookmark,
        KeyCode::PageDown => MarkerAction::NextBookmark,
        KeyCode::PageUp => MarkerAction::PreviousBookmark,
        KeyCode::F11 => MarkerAction::Save,
        KeyCode::F12 => MarkerAction::Reload,
        _ => return None,
    })
}

/// What a key asks of the character.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CharacterAction {
    /// Put a character down, or go back to flying.
    Toggle,
    /// The effect on a number key, 1 to 9.
    Effect(u8),
    ManualDown,
    ManualUp,
    Save,
    Return,
}

const DIGIT_KEYS: [KeyCode; 9] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

pub fn character_action(key: KeyCode) -> Option<CharacterAction> {
    if let Some(n) = DIGIT_KEYS.iter().position(|k| *k == key) {
        return Some(CharacterAction::Effect(n as u8 + 1));
    }
    Some(match key {
        KeyCode::Enter => CharacterAction::Toggle,
        KeyCode::Minus => CharacterAction::ManualDown,
        KeyCode::Equal => CharacterAction::ManualUp,
        KeyCode::KeyT => CharacterAction::Save,
        KeyCode::KeyR => CharacterAction::Return,
        _ => return None,
    })
}

const F_KEYS: [KeyCode; 12] = [
    KeyCode::F1,
    KeyCode::F2,
    KeyCode::F3,
    KeyCode::F4,
    KeyCode::F5,
    KeyCode::F6,
    KeyCode::F7,
    KeyCode::F8,
    KeyCode::F9,
    KeyCode::F10,
    KeyCode::F11,
    KeyCode::F12,
];

/// A key the simulator answers to, by name, case aside: `F1`–`F12`, `M`, `B`, `J`, `K`, `PageUp`,
/// `PageDown`, `[`, `]`, and the character's `Enter`, `1`–`9`, `-`, `=`, `T`, `R`, `W`, `A`, `S`,
/// `D`, `Space`.
fn key_named(name: &str) -> Option<KeyCode> {
    let name = name.to_ascii_lowercase();
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<usize>().ok()) {
        return F_KEYS.get(n.checked_sub(1)?).copied();
    }
    if let Ok(n) = name.parse::<usize>() {
        return DIGIT_KEYS.get(n.checked_sub(1)?).copied();
    }
    Some(match name.as_str() {
        "enter" => KeyCode::Enter,
        "space" => KeyCode::Space,
        "-" => KeyCode::Minus,
        "=" => KeyCode::Equal,
        "t" => KeyCode::KeyT,
        "r" => KeyCode::KeyR,
        "w" => KeyCode::KeyW,
        "a" => KeyCode::KeyA,
        "s" => KeyCode::KeyS,
        "d" => KeyCode::KeyD,
        "m" => KeyCode::KeyM,
        "b" => KeyCode::KeyB,
        "j" => KeyCode::KeyJ,
        "k" => KeyCode::KeyK,
        "pageup" => KeyCode::PageUp,
        "pagedown" => KeyCode::PageDown,
        "[" => KeyCode::BracketLeft,
        "]" => KeyCode::BracketRight,
        _ => return None,
    })
}

/// The keys a line like `M,B,F11` names; a name that is none of the simulator's is left out.
pub fn parse_keys(spec: &str) -> Vec<KeyCode> {
    parse_script(spec)
        .into_iter()
        .filter_map(|k| k.key)
        .collect()
}

/// One entry of a scripted run of keys.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ScriptKey {
    /// The key to press; none is a pause.
    pub key: Option<KeyCode>,
    /// How long it is held, in seconds; nothing is a tap.
    pub hold: f32,
    /// Whether the script waits for the release before its next entry.
    pub wait: bool,
}

/// A scripted run of keys, entries apart by commas: `M` taps a key, `W*1.5` holds it a second
/// and a half and waits, `W~1.5` holds it that long while the script goes on, and `wait*2` is
/// two seconds of nothing. An entry that names no key, or no time where one is asked, is left out.
pub fn parse_script(spec: &str) -> Vec<ScriptKey> {
    spec.split(',')
        .filter_map(|entry| {
            let entry = entry.trim();
            let (name, time, wait) = match (entry.split_once('*'), entry.split_once('~')) {
                (Some((name, time)), _) => (name, Some(time), true),
                (None, Some((name, time))) => (name, Some(time), false),
                (None, None) => (entry, None, true),
            };
            let hold = match time {
                None => 0.0,
                Some(time) => time
                    .trim()
                    .parse::<f32>()
                    .ok()
                    .filter(|s| s.is_finite() && *s >= 0.0)?,
            };
            let name = name.trim();
            if name.eq_ignore_ascii_case("wait") {
                return time.is_some().then_some(ScriptKey {
                    key: None,
                    hold,
                    wait: true,
                });
            }
            Some(ScriptKey {
                key: Some(key_named(name)?),
                hold,
                wait,
            })
        })
        .collect()
}

/// Where a run of scripted key presses has got to.
#[derive(Default)]
pub(crate) struct KeyScript {
    keys: Option<Vec<ScriptKey>>,
    next: usize,
    /// When the next entry is due.
    next_at: Option<f32>,
    /// The keys held down, each with the time it is let go.
    held: Vec<(KeyCode, f32)>,
}

/// `BGJS_KEYS=M,B,F11`: once the set is on screen, and after any `BGJS_PICK`, presses the named
/// keys one after another ([`parse_script`]), for a run with nobody at the keyboard. It runs
/// after the frame's real input is read, so a press is seen by that frame's systems like any
/// other.
pub(crate) fn scripted_keys(
    time: Res<Time>,
    state: Res<LoadState>,
    mut input: ResMut<ButtonInput<KeyCode>>,
    mut script: Local<KeyScript>,
) {
    /// Seconds after the set is ready before the first key, and between keys.
    const START: f32 = 2.0;
    const APART: f32 = 0.3;

    let now = time.elapsed_secs();
    // A key pressed in an earlier frame is let go when its time is up: a tap, the frame after.
    let mut released = false;
    script.held.retain(|(key, until)| {
        let up = now >= *until;
        if up {
            input.release(*key);
            released = true;
        }
        !up
    });
    if released || *state != LoadState::Ready {
        return;
    }
    let due = *script.next_at.get_or_insert(now + START);
    let next = script.next;
    let entry = script
        .keys
        .get_or_insert_with(|| parse_script(&std::env::var("BGJS_KEYS").unwrap_or_default()))
        .get(next)
        .copied();
    let Some(entry) = entry else { return };
    if now < due {
        return;
    }
    if let Some(key) = entry.key {
        info!("bgjs: scripted key {key:?} for {} s", entry.hold);
        input.press(key);
        script.held.push((key, now + entry.hold));
    }
    script.next += 1;
    let after = if entry.wait { entry.hold } else { 0.0 };
    script.next_at = Some(now + after + if entry.key.is_some() { APART } else { 0.0 });
}

/// Applies this frame's key presses to the overlay's style.
pub(crate) fn overlay_keys(keys: Res<ButtonInput<KeyCode>>, mut style: ResMut<OverlayStyle>) {
    for key in keys.get_just_pressed() {
        if let Some(next) = overlay_key(&style, *key) {
            *style = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{ColorMode, Opacity};

    fn press(style: &OverlayStyle, key: KeyCode) -> OverlayStyle {
        overlay_key(style, key).expect("the key changes the style")
    }

    #[test]
    fn keys_change_the_style_they_name() {
        let d = OverlayStyle::default();
        assert!(!press(&d, KeyCode::F2).on);
        assert_eq!(press(&d, KeyCode::F3).mode, ColorMode::Slope);
        assert_eq!(
            press(&press(&d, KeyCode::F3), KeyCode::F3).mode,
            ColorMode::Class
        );
        assert_eq!(press(&d, KeyCode::F5).show, [false, true, true, true]);
        assert_eq!(press(&d, KeyCode::F6).show, [true, false, true, true]);
        assert_eq!(press(&d, KeyCode::F7).show, [true, true, false, true]);
        assert_eq!(press(&d, KeyCode::F8).show, [true, true, true, false]);
        assert!(press(&d, KeyCode::F9).only_invisible);
        assert!(press(&d, KeyCode::F10).highlight_inferred);
        assert_eq!(press(&d, KeyCode::BracketLeft).slope_limit_deg, 49.0);
        assert_eq!(press(&d, KeyCode::BracketRight).slope_limit_deg, 51.0);
    }

    #[test]
    fn opacity_goes_round_its_three_steps() {
        let mut s = OverlayStyle::default();
        let mut seen = vec![s.opacity];
        for _ in 0..3 {
            s = press(&s, KeyCode::F4);
            seen.push(s.opacity);
        }
        assert_eq!(
            seen,
            [
                Opacity::Light,
                Opacity::Medium,
                Opacity::Solid,
                Opacity::Light
            ]
        );
    }

    #[test]
    fn the_slope_limit_stays_between_one_and_eighty_nine_degrees() {
        let low = OverlayStyle {
            slope_limit_deg: 1.0,
            ..Default::default()
        };
        assert!(overlay_key(&low, KeyCode::BracketLeft).is_none());
        let high = OverlayStyle {
            slope_limit_deg: 89.0,
            ..Default::default()
        };
        assert!(overlay_key(&high, KeyCode::BracketRight).is_none());
    }

    #[test]
    fn other_keys_leave_the_style_alone() {
        let d = OverlayStyle::default();
        for key in [KeyCode::KeyW, KeyCode::Space, KeyCode::F1, KeyCode::KeyM] {
            assert!(overlay_key(&d, key).is_none());
        }
    }

    #[test]
    fn marker_keys_name_what_they_do() {
        for (key, action) in [
            (KeyCode::KeyM, MarkerAction::AddMarker),
            (KeyCode::KeyB, MarkerAction::AddBookmark),
            (KeyCode::PageDown, MarkerAction::NextBookmark),
            (KeyCode::PageUp, MarkerAction::PreviousBookmark),
            (KeyCode::F11, MarkerAction::Save),
            (KeyCode::F12, MarkerAction::Reload),
        ] {
            assert_eq!(marker_action(key), Some(action));
            // No key does two things.
            assert!(overlay_key(&OverlayStyle::default(), key).is_none());
        }
        for key in [KeyCode::F2, KeyCode::KeyW, KeyCode::KeyC, KeyCode::Space] {
            assert_eq!(marker_action(key), None);
        }
    }

    #[test]
    fn a_line_of_key_names_is_read_as_keys() {
        assert_eq!(
            parse_keys("M, f11,PageDown,[ ,] , b,F2,pageup"),
            [
                KeyCode::KeyM,
                KeyCode::F11,
                KeyCode::PageDown,
                KeyCode::BracketLeft,
                KeyCode::BracketRight,
                KeyCode::KeyB,
                KeyCode::F2,
                KeyCode::PageUp
            ]
        );
        // What names no key the simulator answers to is left out.
        assert_eq!(parse_keys("F13,Q,,F0,F1"), [KeyCode::F1]);
        assert!(parse_keys("").is_empty());
        // The viewer's keys for the jump tutorial.
        assert_eq!(parse_keys("j,K"), [KeyCode::KeyJ, KeyCode::KeyK]);
    }

    #[test]
    fn character_keys_name_what_they_do() {
        for (key, action) in [
            (KeyCode::Enter, CharacterAction::Toggle),
            (KeyCode::Digit1, CharacterAction::Effect(1)),
            (KeyCode::Digit5, CharacterAction::Effect(5)),
            (KeyCode::Digit9, CharacterAction::Effect(9)),
            (KeyCode::Minus, CharacterAction::ManualDown),
            (KeyCode::Equal, CharacterAction::ManualUp),
            (KeyCode::KeyT, CharacterAction::Save),
            (KeyCode::KeyR, CharacterAction::Return),
        ] {
            assert_eq!(character_action(key), Some(action));
            // No key does two things.
            assert!(overlay_key(&OverlayStyle::default(), key).is_none());
            assert!(marker_action(key).is_none());
        }
    }

    #[test]
    fn the_keys_a_character_moves_with_do_nothing_else() {
        for key in [
            KeyCode::KeyW,
            KeyCode::KeyA,
            KeyCode::KeyS,
            KeyCode::KeyD,
            KeyCode::Space,
            KeyCode::KeyQ,
            KeyCode::KeyE,
        ] {
            assert_eq!(character_action(key), None);
            assert!(marker_action(key).is_none());
            assert!(overlay_key(&OverlayStyle::default(), key).is_none());
        }
        assert_eq!(character_action(KeyCode::Digit0), None);
    }

    #[test]
    fn a_script_taps_holds_and_waits() {
        let tap = |key| ScriptKey {
            key: Some(key),
            hold: 0.0,
            wait: true,
        };
        assert_eq!(
            parse_script("Enter, W~2.5 ,space, wait*1, d*0.5, 3, -, =, t, R"),
            [
                tap(KeyCode::Enter),
                // Held for two and a half seconds while the script goes on.
                ScriptKey {
                    key: Some(KeyCode::KeyW),
                    hold: 2.5,
                    wait: false
                },
                tap(KeyCode::Space),
                // No key, a second of nothing.
                ScriptKey {
                    key: None,
                    hold: 1.0,
                    wait: true
                },
                // Held for half a second, and the script waits for it.
                ScriptKey {
                    key: Some(KeyCode::KeyD),
                    hold: 0.5,
                    wait: true
                },
                tap(KeyCode::Digit3),
                tap(KeyCode::Minus),
                tap(KeyCode::Equal),
                tap(KeyCode::KeyT),
                tap(KeyCode::KeyR),
            ]
        );
        // A time that is no time, a wait with none, and a name that is no key are left out.
        assert_eq!(
            parse_script("W*x,W*-1,wait,Q~1,A*inf,S"),
            [tap(KeyCode::KeyS)]
        );
    }

    /// The built-in font that stands in when no Chinese one loads has only ASCII in it.
    #[test]
    fn the_english_key_list_is_plain_ascii() {
        for k in ALL {
            assert!(k.keys.is_ascii() && k.en.is_ascii(), "{}: {}", k.keys, k.en);
            // A minus sign the Chinese fonts need not have.
            assert!(!k.zh.contains('\u{2212}'), "{}", k.zh);
        }
    }

    #[test]
    fn no_key_is_listed_twice() {
        let mut names: Vec<&str> = ALL.iter().map(|k| k.keys).collect();
        let n = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), n);
    }
}
