//! Every key the simulator answers to, in one place.
//!
//! The simulator's own functions sit on F1–F12, the brackets, PageUp, PageDown, M and B, clear
//! of the keys a character will move with.

use bevy::prelude::*;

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
        "opacity: light → medium → faces only",
    ),
    line("F5", "地面 开/关", "ground on/off"),
    line("F6", "看得见的面 开/关", "visible faces on/off"),
    line("F7", "空气墙 开/关", "air walls on/off"),
    line("F8", "地块围墙 开/关", "chunk fences on/off"),
    line("F9", "只看空气墙和围墙", "air walls and fences only"),
    line("F10", "高亮依据是推断的面", "highlight inferred faces"),
    line(
        "[ / ]",
        "能站立的坡度上限 −1° / +1°",
        "walkable slope limit −1° / +1°",
    ),
];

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
    fn no_key_is_listed_twice() {
        let mut names: Vec<&str> = ALL.iter().map(|k| k.keys).collect();
        let n = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), n);
    }
}
