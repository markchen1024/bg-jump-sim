//! What a character wears, drinks or shifts into that changes how it moves: rocket boots, a
//! parachute cloak, a druid's forms. Each is a name, a number key, a change to the run speed or
//! to the fall, and a time it lasts. They are kept in a file the player may edit; the numbers it
//! starts with are the 1.12 ones as generally known, not measured against today's game.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The limits of a change to the run speed, in percent.
const PERCENT_RANGE: (f32, f32) = (-90.0, 400.0);
/// The limits of how long a timed effect lasts, in seconds.
const SECONDS_RANGE: (f32, f32) = (0.1, 3600.0);
/// The number keys an effect may sit on.
const KEYS: std::ops::RangeInclusive<i64> = 1..=9;
/// The file's version.
const VERSION: i64 = 1;

/// What the file opens with.
const HEADER: &str = "\
# bg-jump-sim 的效果：角色模式里按数字键开关。可以改，改完在模拟器里按 F12 重新读。
# key 是数字键 1–9；speed_percent 是跑速加减的百分比（同时生效的加速只算最高的一个，
# 减速只算最狠的一个）；slow_fall = true 是缓落；seconds 是持续的秒数，不写就是按一下开、
# 再按一下关。这些数是 1.12 通行的说法，还没和现在的游戏对过。
# Effects for bg-jump-sim's character, switched by number keys. Edit freely; F12 reads it again.
";

/// A line for the screen, in both languages; the screen picks by the font it has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub zh: String,
    pub en: String,
}

impl Note {
    fn new(zh: String, en: String) -> Self {
        Self { zh, en }
    }

    pub fn pick(&self, cjk: bool) -> &str {
        if cjk {
            &self.zh
        } else {
            &self.en
        }
    }
}

/// One effect, as the file has it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Effect {
    pub name: String,
    /// The name in English, for a screen with no Chinese font.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub en: String,
    /// The number key, 1 to 9.
    pub key: u8,
    /// Added to the run speed, in percent; negative slows.
    #[serde(skip_serializing_if = "is_zero")]
    pub speed_percent: f32,
    #[serde(skip_serializing_if = "is_false")]
    pub slow_fall: bool,
    /// How long it lasts; none is a switch, on until pressed again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f32>,
}

fn is_zero(x: &f32) -> bool {
    *x == 0.0
}

fn is_false(x: &bool) -> bool {
    !*x
}

impl Effect {
    fn new(name: &str, en: &str, key: u8, speed_percent: f32, seconds: Option<f32>) -> Self {
        Self {
            name: name.to_string(),
            en: en.to_string(),
            key,
            speed_percent,
            slow_fall: false,
            seconds,
        }
    }

    /// The name to show.
    pub fn label(&self, cjk: bool) -> &str {
        if cjk || self.en.is_empty() {
            &self.name
        } else {
            &self.en
        }
    }
}

/// An effect as written, before its numbers are checked.
#[derive(Deserialize)]
struct RawEffect {
    #[serde(default)]
    name: String,
    #[serde(default)]
    en: String,
    #[serde(default)]
    key: i64,
    #[serde(default)]
    speed_percent: f64,
    #[serde(default)]
    slow_fall: bool,
    #[serde(default)]
    seconds: Option<f64>,
}

#[derive(Deserialize)]
struct RawFile {
    version: i64,
    #[serde(default)]
    effect: Vec<RawEffect>,
}

#[derive(Serialize)]
struct OutFile<'a> {
    version: i64,
    effect: &'a [Effect],
}

/// The effects there are and which of them are on.
#[derive(Clone, Debug, PartialEq)]
pub struct Effects {
    pub list: Vec<Effect>,
    /// A change to the run speed set by hand, in percent, on top of the effects.
    pub manual_percent: f32,
    /// For each effect, the seconds it has left; none is off, and a switch that is on has
    /// forever.
    left: Vec<Option<f32>>,
}

/// A number as short as it can be said: `20`, not `20.0`.
fn plain(x: f32) -> String {
    if x.fract() == 0.0 {
        format!("{x:.0}")
    } else {
        format!("{x:.1}")
    }
}

impl Effects {
    fn of(list: Vec<Effect>) -> Self {
        Self {
            left: vec![None; list.len()],
            list,
            manual_percent: 0.0,
        }
    }

    /// Rocket boots, a parachute cloak, a druid's travel and cat forms, and dash.
    pub fn defaults() -> Self {
        Self::of(vec![
            Effect::new("火箭靴", "Rocket Boots", 1, 70.0, Some(20.0)),
            Effect {
                slow_fall: true,
                ..Effect::new("降落伞披风", "Parachute Cloak", 2, 0.0, Some(10.0))
            },
            Effect::new("旅行形态", "Travel Form", 3, 40.0, None),
            Effect::new("猎豹形态", "Cat Form", 4, 30.0, None),
            Effect::new("急奔", "Dash", 5, 70.0, Some(15.0)),
        ])
    }

    /// The effects a file's text holds, all off, and what had to be said about the text: a
    /// number out of range is brought into range, an effect with no usable key is left out, and
    /// a text that cannot be read at all gives the defaults.
    pub fn from_toml(text: &str) -> (Self, Vec<Note>) {
        let fallback = |why: String| {
            let note = Note::new(
                format!("效果文件读不了，用了默认的效果：{why}"),
                format!("The effects file could not be read, so the defaults are in use: {why}"),
            );
            (Self::defaults(), vec![note])
        };
        let raw: RawFile = match toml::from_str(text) {
            Ok(raw) => raw,
            Err(e) => return fallback(e.message().to_string()),
        };
        if raw.version != VERSION {
            return fallback(format!("version = {}", raw.version));
        }
        let mut notes = Vec::new();
        let mut list: Vec<Effect> = Vec::new();
        for (n, r) in raw.effect.into_iter().enumerate() {
            let (name, en) = if r.name.is_empty() {
                (format!("效果 {}", n + 1), format!("Effect {}", n + 1))
            } else {
                (r.name, r.en)
            };
            if !KEYS.contains(&r.key) {
                notes.push(Note::new(
                    format!("「{name}」的键 {} 不在 1–9 里，没有收下", r.key),
                    format!(
                        "\"{name}\" has key {}, which is not 1–9, and is left out",
                        r.key
                    ),
                ));
                continue;
            }
            if let Some(first) = list.iter().find(|e| i64::from(e.key) == r.key) {
                notes.push(Note::new(
                    format!("「{name}」和「{}」都用键 {}，只留前一个", first.name, r.key),
                    format!(
                        "\"{name}\" and \"{}\" share key {}; the first is kept",
                        first.name, r.key
                    ),
                ));
                continue;
            }
            let asked = if r.speed_percent.is_finite() {
                r.speed_percent as f32
            } else {
                0.0
            };
            let speed_percent = asked.clamp(PERCENT_RANGE.0, PERCENT_RANGE.1);
            if speed_percent != asked || !r.speed_percent.is_finite() {
                notes.push(Note::new(
                    format!(
                        "「{name}」的 speed_percent 写的是 {}，按 {} 算",
                        r.speed_percent,
                        plain(speed_percent)
                    ),
                    format!(
                        "\"{name}\" has speed_percent {}; {} is used",
                        r.speed_percent,
                        plain(speed_percent)
                    ),
                ));
            }
            let seconds = r.seconds.map(|s| {
                let asked = if s.is_finite() { s as f32 } else { 0.0 };
                let seconds = asked.clamp(SECONDS_RANGE.0, SECONDS_RANGE.1);
                if seconds != asked || !s.is_finite() {
                    notes.push(Note::new(
                        format!("「{name}」的 seconds 写的是 {s}，按 {} 算", plain(seconds)),
                        format!("\"{name}\" has seconds {s}; {} is used", plain(seconds)),
                    ));
                }
                seconds
            });
            list.push(Effect {
                name,
                en,
                key: r.key as u8,
                speed_percent,
                slow_fall: r.slow_fall,
                seconds,
            });
        }
        (Self::of(list), notes)
    }

    /// The file's text for these effects.
    pub fn to_toml(&self) -> String {
        let file = OutFile {
            version: VERSION,
            effect: &self.list,
        };
        match toml::to_string(&file) {
            Ok(body) => format!("{HEADER}\n{body}"),
            Err(e) => format!("# This effects file could not be written: {e}\n"),
        }
    }

    /// A number key was pressed: a timed effect starts, or starts over; a switch turns over.
    /// Says what happened, or nothing when no effect sits on the key.
    pub fn press(&mut self, key: u8) -> Option<Note> {
        let i = self.list.iter().position(|e| e.key == key)?;
        let e = &self.list[i];
        Some(match e.seconds {
            Some(seconds) => {
                self.left[i] = Some(seconds);
                Note::new(
                    format!("{}：{} 秒", e.name, plain(seconds)),
                    format!("{}: {} s", e.label(false), plain(seconds)),
                )
            }
            None if self.left[i].is_some() => {
                self.left[i] = None;
                Note::new(
                    format!("{}：关", e.name),
                    format!("{}: off", e.label(false)),
                )
            }
            None => {
                self.left[i] = Some(f32::INFINITY);
                Note::new(format!("{}：开", e.name), format!("{}: on", e.label(false)))
            }
        })
    }

    /// `dt` seconds pass; an effect whose time is up goes off.
    pub fn tick(&mut self, dt: f32) {
        for left in &mut self.left {
            if let Some(t) = left {
                *t -= dt;
                if *t <= 0.0 {
                    *left = None;
                }
            }
        }
    }

    /// Everything off and the hand-set percent back to nothing.
    pub fn clear(&mut self) {
        self.left.iter_mut().for_each(|l| *l = None);
        self.manual_percent = 0.0;
    }

    pub fn is_on(&self, i: usize) -> bool {
        self.left.get(i).is_some_and(Option::is_some)
    }

    /// The seconds a timed effect has left; none when it is off or is a switch.
    pub fn remaining(&self, i: usize) -> Option<f32> {
        self.left
            .get(i)
            .copied()
            .flatten()
            .filter(|t| t.is_finite())
    }

    /// What the run speed is multiplied by. Of the effects that are on, the largest gain counts
    /// and the rest do not add to it; the worst slow multiplies under it; the hand-set percent
    /// multiplies on top. This is how the 1.12 server puts a unit's speed together
    /// (vmangos `Unit::UpdateSpeed`).
    pub fn run_scale(&self) -> f32 {
        let on = || {
            self.list
                .iter()
                .zip(&self.left)
                .filter(|(_, left)| left.is_some())
                .map(|(e, _)| e.speed_percent)
        };
        let gain = on().fold(0.0, f32::max);
        let slow = on().fold(0.0, f32::min);
        (1.0 + gain / 100.0) * (1.0 + slow / 100.0) * (1.0 + self.manual_percent / 100.0)
    }

    /// Whether an effect that is on slows the fall.
    pub fn slow_fall(&self) -> bool {
        self.list
            .iter()
            .zip(&self.left)
            .any(|(e, left)| e.slow_fall && left.is_some())
    }

    /// Changes the hand-set percent by `by`, within its limits.
    pub fn nudge_manual(&mut self, by: f32) {
        self.manual_percent = (self.manual_percent + by).clamp(PERCENT_RANGE.0, PERCENT_RANGE.1);
    }
}

/// Where the effects are kept: beside the markers.
pub fn path() -> PathBuf {
    crate::markers::folder().join("effects.toml")
}

/// Reads the effects from `path`. A file that is not there is written with the defaults.
pub fn load(path: &Path) -> (Effects, Vec<Note>) {
    match std::fs::read_to_string(path) {
        Ok(text) => Effects::from_toml(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let effects = Effects::defaults();
            let made = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(path, effects.to_toml()));
            let note = match made {
                Ok(()) => Note::new(
                    format!("效果文件是新建的，可以改：{}", path.display()),
                    format!(
                        "A new effects file was written, to edit: {}",
                        path.display()
                    ),
                ),
                Err(e) => Note::new(
                    format!("效果文件写不出来，这次用默认的效果：{e}"),
                    format!("The effects file could not be written; the defaults are in use: {e}"),
                ),
            };
            (effects, vec![note])
        }
        Err(e) => (
            Effects::defaults(),
            vec![Note::new(
                format!("效果文件读不了，用了默认的效果：{e}"),
                format!("The effects file could not be read, so the defaults are in use: {e}"),
            )],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(effects: &mut Effects, key: u8) {
        assert!(effects.press(key).is_some(), "no effect on key {key}");
    }

    #[test]
    fn the_defaults_are_the_five() {
        let e = Effects::defaults();
        let row = |i: usize| {
            let x = &e.list[i];
            (x.key, x.speed_percent, x.slow_fall, x.seconds)
        };
        assert_eq!(e.list.len(), 5);
        assert_eq!(row(0), (1, 70.0, false, Some(20.0)), "rocket boots");
        assert_eq!(row(1), (2, 0.0, true, Some(10.0)), "parachute cloak");
        assert_eq!(row(2), (3, 40.0, false, None), "travel form");
        assert_eq!(row(3), (4, 30.0, false, None), "cat form");
        assert_eq!(row(4), (5, 70.0, false, Some(15.0)), "dash");
        assert_eq!(e.run_scale(), 1.0);
        assert!(!e.slow_fall());
    }

    #[test]
    fn the_fastest_running_effect_wins_and_they_do_not_add() {
        let mut e = Effects::defaults();
        on(&mut e, 3);
        assert!((e.run_scale() - 1.4).abs() < 1e-6);
        on(&mut e, 1);
        assert!((e.run_scale() - 1.7).abs() < 1e-6, "{}", e.run_scale());
        on(&mut e, 4);
        assert!((e.run_scale() - 1.7).abs() < 1e-6);
    }

    #[test]
    fn a_slow_multiplies_under_the_fastest_boost() {
        let (mut e, notes) = Effects::from_toml(
            "version = 1\n[[effect]]\nname = \"boots\"\nkey = 1\nspeed_percent = 70\nseconds = 20\n\
             [[effect]]\nname = \"hamstring\"\nkey = 2\nspeed_percent = -50\nseconds = 15\n\
             [[effect]]\nname = \"daze\"\nkey = 3\nspeed_percent = -30\nseconds = 5\n",
        );
        assert!(notes.is_empty(), "{notes:?}");
        on(&mut e, 2);
        on(&mut e, 3);
        assert!((e.run_scale() - 0.5).abs() < 1e-6, "the worse slow alone");
        on(&mut e, 1);
        assert!((e.run_scale() - 1.7 * 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_timed_effect_runs_out_and_a_toggle_stays() {
        let mut e = Effects::defaults();
        on(&mut e, 1);
        on(&mut e, 3);
        assert!(e.is_on(0) && e.is_on(2));
        assert_eq!(e.remaining(0), Some(20.0));
        assert_eq!(e.remaining(2), None, "a toggle has no clock");
        for _ in 0..(20 * 60) {
            e.tick(1.0 / 60.0);
        }
        e.tick(0.1);
        assert!(!e.is_on(0), "the boots ran out");
        assert!(e.is_on(2));
        assert!((e.run_scale() - 1.4).abs() < 1e-6);
        on(&mut e, 3);
        assert!(!e.is_on(2), "pressed again, the form is left");
        assert_eq!(e.run_scale(), 1.0);
    }

    #[test]
    fn pressing_a_running_timed_effect_starts_its_time_again() {
        let mut e = Effects::defaults();
        on(&mut e, 1);
        e.tick(12.0);
        assert!((e.remaining(0).unwrap() - 8.0).abs() < 1e-4);
        on(&mut e, 1);
        assert_eq!(e.remaining(0), Some(20.0));
    }

    #[test]
    fn the_manual_percent_multiplies_on_top_and_has_its_limits() {
        let mut e = Effects::defaults();
        e.nudge_manual(10.0);
        on(&mut e, 1);
        assert!((e.run_scale() - 1.7 * 1.1).abs() < 1e-6);
        for _ in 0..200 {
            e.nudge_manual(5.0);
        }
        assert_eq!(e.manual_percent, 400.0);
        for _ in 0..200 {
            e.nudge_manual(-5.0);
        }
        assert_eq!(e.manual_percent, -90.0);
    }

    #[test]
    fn the_parachute_is_slow_fall_for_ten_seconds() {
        let mut e = Effects::defaults();
        on(&mut e, 2);
        assert!(e.slow_fall());
        assert_eq!(e.run_scale(), 1.0, "it does not change the run");
        e.tick(9.9);
        assert!(e.slow_fall());
        e.tick(0.2);
        assert!(!e.slow_fall());
    }

    #[test]
    fn a_key_with_no_effect_does_nothing() {
        let mut e = Effects::defaults();
        assert!(e.press(9).is_none());
        assert!(e.press(0).is_none());
        assert_eq!(e, Effects::defaults());
    }

    #[test]
    fn a_press_says_what_it_did() {
        let mut e = Effects::defaults();
        let started = e.press(1).unwrap();
        assert!(
            started.zh.contains("火箭靴") && started.zh.contains("20"),
            "{}",
            started.zh
        );
        assert!(started.en.contains("Rocket Boots"), "{}", started.en);
        let shifted = e.press(3).unwrap();
        let left = e.press(3).unwrap();
        assert_ne!(shifted, left, "on and off read differently");
    }

    #[test]
    fn the_file_round_trips() {
        let (read, notes) = Effects::from_toml(&Effects::defaults().to_toml());
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(read, Effects::defaults());
    }

    #[test]
    fn a_broken_file_falls_back_and_says_so() {
        for text in [
            "this is = = not toml",
            "version = 7\n",
            "effect = 3\nversion = 1\n",
        ] {
            let (read, notes) = Effects::from_toml(text);
            assert_eq!(read, Effects::defaults(), "from {text:?}");
            assert_eq!(notes.len(), 1, "from {text:?}: {notes:?}");
        }
    }

    #[test]
    fn a_wild_number_is_clamped_and_said() {
        let (e, notes) = Effects::from_toml(
            "version = 1\n[[effect]]\nname = \"warp\"\nkey = 1\nspeed_percent = 5000\nseconds = -3\n\
             [[effect]]\nname = \"mud\"\nkey = 2\nspeed_percent = -500\n",
        );
        assert_eq!(e.list[0].speed_percent, 400.0);
        assert_eq!(e.list[0].seconds, Some(0.1));
        assert_eq!(e.list[1].speed_percent, -90.0);
        assert_eq!(notes.len(), 3, "{notes:?}");
        assert!(notes[0].zh.contains("warp"));
    }

    #[test]
    fn two_effects_on_one_key_keep_the_first_and_say_so() {
        let (e, notes) = Effects::from_toml(
            "version = 1\n[[effect]]\nname = \"a\"\nkey = 1\nspeed_percent = 10\n\
             [[effect]]\nname = \"b\"\nkey = 1\nspeed_percent = 20\n\
             [[effect]]\nname = \"c\"\nkey = 12\nspeed_percent = 20\n",
        );
        assert_eq!(e.list.len(), 1);
        assert_eq!(e.list[0].name, "a");
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(notes[0].zh.contains('b') && notes[1].zh.contains('c'));
    }

    #[test]
    fn a_file_with_no_effects_is_allowed() {
        let (e, notes) = Effects::from_toml("version = 1\n");
        assert!(e.list.is_empty() && notes.is_empty());
        assert_eq!(e.run_scale(), 1.0);
    }

    #[test]
    fn a_missing_file_is_written_with_the_defaults() {
        let dir = std::env::temp_dir().join(format!("bgjs-effects-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("bgjs").join("effects.toml");
        let (first, notes) = load(&path);
        assert_eq!(first, Effects::defaults());
        assert_eq!(notes.len(), 1, "it says the file was made: {notes:?}");
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(
            written.starts_with('#'),
            "with a line saying what the file is"
        );

        // An edit made in the file is what the next load gives.
        std::fs::write(
            &path,
            written.replace(
                "speed_percent = 70.0\nseconds = 20.0",
                "speed_percent = 60.0\nseconds = 20.0",
            ),
        )
        .unwrap();
        let (edited, notes) = load(&path);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(edited.list[0].speed_percent, 60.0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
