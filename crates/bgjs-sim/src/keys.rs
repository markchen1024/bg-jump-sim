//! Every key the simulator answers to, in one place.
//!
//! The simulator's own functions sit on F1–F12, the brackets, PageUp, PageDown, M and B, clear
//! of the keys a character will move with.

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
    line("F12", "重新读标记文件", "read the marker file again"),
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

/// One of the simulator's own keys by name, case aside: `F1`–`F12`, `M`, `B`, `PageUp`,
/// `PageDown`, `[`, `]`.
fn key_named(name: &str) -> Option<KeyCode> {
    let name = name.to_ascii_lowercase();
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<usize>().ok()) {
        return F_KEYS.get(n.checked_sub(1)?).copied();
    }
    Some(match name.as_str() {
        "m" => KeyCode::KeyM,
        "b" => KeyCode::KeyB,
        "pageup" => KeyCode::PageUp,
        "pagedown" => KeyCode::PageDown,
        "[" => KeyCode::BracketLeft,
        "]" => KeyCode::BracketRight,
        _ => return None,
    })
}

/// The keys a line like `M,B,F11` names; a name that is none of the simulator's is left out.
pub fn parse_keys(spec: &str) -> Vec<KeyCode> {
    spec.split(',')
        .filter_map(|name| key_named(name.trim()))
        .collect()
}

/// Where a run of scripted key presses has got to.
#[derive(Default)]
pub(crate) struct KeyScript {
    keys: Option<Vec<KeyCode>>,
    next: usize,
    ready_at: Option<f32>,
    held: Option<KeyCode>,
}

/// `BGJS_KEYS=M,B,F11`: once the set is on screen, and after any `BGJS_PICK`, presses the named
/// keys one after another, for a run with nobody at the keyboard. It runs after the frame's
/// real input is read, so a press is seen by that frame's systems like any other.
pub(crate) fn scripted_keys(
    time: Res<Time>,
    state: Res<LoadState>,
    mut input: ResMut<ButtonInput<KeyCode>>,
    mut script: Local<KeyScript>,
) {
    /// Seconds after the set is ready before the first key, and between keys.
    const START: f32 = 2.0;
    const APART: f32 = 0.3;

    if let Some(key) = script.held.take() {
        input.release(key);
        return;
    }
    if *state != LoadState::Ready {
        return;
    }
    let now = time.elapsed_secs();
    let since = *script.ready_at.get_or_insert(now);
    let next = script.next;
    let key = script
        .keys
        .get_or_insert_with(|| parse_keys(&std::env::var("BGJS_KEYS").unwrap_or_default()))
        .get(next)
        .copied();
    if let Some(key) = key {
        if now >= since + START + next as f32 * APART {
            info!("bgjs: scripted key {key:?}");
            input.press(key);
            script.held = Some(key);
            script.next += 1;
        }
    }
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
        // What names no key of the simulator's own is left out.
        assert_eq!(parse_keys("F13,W,,F0,F1"), [KeyCode::F1]);
        assert!(parse_keys("").is_empty());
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
