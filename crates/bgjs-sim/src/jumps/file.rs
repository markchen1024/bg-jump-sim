//! The jump tutorial's file: the jump spots of one map, each a place to start, the points to run
//! through and where to jump, and the words that teach it. It is kept in TOML, to be written and
//! mended by hand, and holds points of a real map, so it lives beside the game's data and never
//! in the project.

use bevy::prelude::Vec3;
use serde::Deserialize;

use benilla_assets::coords::wow_to_bevy;
use bgjs_move::consts::RUN_SPEED;
use bgjs_move::{Flown, Leg, Route, Rules, Speeds};

/// The one layout of the file this program reads.
pub const JUMP_FILE_VERSION: u32 = 1;

/// The furthest from the origin a position in the file may lie, in yards.
const FURTHEST: f32 = 100_000.0;

/// The run speeds a jump may be written for, in yards a second: from a crawl to past anything
/// the game gives.
const SPEEDS: std::ops::RangeInclusive<f32> = 0.5..=50.0;

/// How far from a route's point, level and in height, a flown body may be when it gets there
/// and still be said to have got there, in yards.
pub const NEAR: f32 = 0.75;

/// The jump spots of one map.
#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct JumpFile {
    pub version: u32,
    /// The `Map.dbc` id the positions belong to.
    pub map: u32,
    /// Where the jumps were learnt from: a video's address, say.
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub jumps: Vec<Jump>,
}

/// One jump spot. Positions are the game's world yards: x north, y west, z up.
#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct Jump {
    pub name: String,
    #[serde(default)]
    pub name_en: String,
    /// Seconds into the source at which the jump is shown.
    #[serde(default)]
    pub video: Option<u32>,
    /// Whom the steps are written for: a race, a class, a form.
    #[serde(default)]
    pub who: String,
    #[serde(default)]
    pub who_en: String,
    /// The run speed the route is written for, in yards a second.
    #[serde(default = "stock_run")]
    pub speed: f32,
    /// Where to stand first.
    pub start: [f32; 3],
    /// The points to run through from there, in order.
    pub route: Vec<Point>,
    /// What to do, a step a line.
    #[serde(default)]
    pub steps: Vec<String>,
    #[serde(default)]
    pub steps_en: Vec<String>,
    /// Why it works, a reason a line.
    #[serde(default)]
    pub why: Vec<String>,
    #[serde(default)]
    pub why_en: Vec<String>,
    /// Whether the mover's rules take a body along the route. `flies = false` is for a line
    /// that is only marked from its source, the rules not getting a body along it: the screen
    /// says so, and the file's check wants it to go on failing.
    #[serde(default = "flown")]
    pub flies: bool,
}

/// A point of a jump's route.
#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Point {
    pub to: [f32; 3],
    /// Jump on getting here, toward the next point.
    #[serde(default)]
    pub hop: bool,
    /// The keys are let go a moment after the jump toward here, and the body is left to come to
    /// rest: on a steep face, the players' pixel clip. The point is where it should stop.
    #[serde(default)]
    pub let_go: bool,
}

fn stock_run() -> f32 {
    RUN_SPEED
}

fn flown() -> bool {
    true
}

fn within_reach(p: &[f32; 3]) -> bool {
    p.iter().all(|c| c.is_finite() && c.abs() <= FURTHEST)
}

/// Reads a jump file's text for the map being shown. A file of another layout or for another
/// map is refused, and so is one with a jump that cannot be run: the answer names the jump.
pub fn read(text: &str, map: u32) -> Result<JumpFile, String> {
    let file: JumpFile = toml::from_str(text).map_err(|e| e.to_string())?;
    if file.version != JUMP_FILE_VERSION {
        return Err(format!(
            "the file is of layout {}, and this program reads layout {JUMP_FILE_VERSION}",
            file.version
        ));
    }
    if file.map != map {
        return Err(format!(
            "the file is for map {}, and this is map {map}",
            file.map
        ));
    }
    for (i, jump) in file.jumps.iter().enumerate() {
        jump.problem().map_or(Ok(()), |why| {
            Err(format!("jump {} ({}): {why}", i + 1, jump.name))
        })?;
    }
    Ok(file)
}

/// The map a jump file says it is for, when it says.
pub fn map_of(text: &str) -> Option<u32> {
    let map = toml::from_str::<toml::Table>(text)
        .ok()?
        .get("map")?
        .as_integer()?;
    u32::try_from(map).ok()
}

/// Reads a jump file's text for the map being shown, as [`read`] does, but a file that is
/// plainly another map's is no file for this one, and nothing to complain of.
pub fn read_for(text: &str, map: u32) -> Result<Option<JumpFile>, String> {
    if map_of(text).is_some_and(|its| its != map) {
        return Ok(None);
    }
    read(text, map).map(Some)
}

impl Jump {
    /// Why the jump cannot be run as written, if it cannot.
    fn problem(&self) -> Option<&'static str> {
        if self.name.trim().is_empty() {
            return Some("it has no name");
        }
        if !SPEEDS.contains(&self.speed) {
            return Some("its speed is no run speed");
        }
        let Some(last) = self.route.last() else {
            return Some("its route has no points");
        };
        if last.hop {
            return Some("its last point jumps toward nothing");
        }
        let jumped_to = |i: usize| i > 0 && self.route[i - 1].hop;
        if (0..self.route.len()).any(|i| self.route[i].let_go && !jumped_to(i)) {
            return Some("its keys are let go at a point with no jump before it");
        }
        if !within_reach(&self.start) || !self.route.iter().all(|p| within_reach(&p.to)) {
            return Some("a position of it is not a place on any map");
        }
        None
    }

    /// The route in the mover's terms: Bevy's axes, the run at the jump's speed, and the
    /// players' pixel clip where a point of it is come to with the keys let go.
    pub fn route(&self) -> Route {
        Route {
            start: wow_to_bevy(self.start),
            legs: self
                .route
                .iter()
                .map(|p| Leg {
                    to: wow_to_bevy(p.to),
                    hop: p.hop,
                    let_go: p.let_go,
                })
                .collect(),
            speeds: Speeds::with_run_scale(self.speed / RUN_SPEED),
            rules: if self.clips() {
                Rules::pixel_clip()
            } else {
                Rules::default()
            },
        }
    }

    /// Whether the route needs the players' pixel clip: a rule read off their recordings and
    /// measured in no client, which the screen must say of such a jump.
    pub fn clips(&self) -> bool {
        self.route.iter().any(|p| p.let_go)
    }

    /// The way to face at the start, as the game counts it: radians from north, toward west
    /// positive. It is the way to the first point.
    pub fn facing(&self) -> f32 {
        let to = self.route.first().map_or(self.start, |p| p.to);
        (to[1] - self.start[1]).atan2(to[0] - self.start[0])
    }

    /// The name in the screen's language; the Chinese one where no English one is given.
    pub fn name(&self, cjk: bool) -> &str {
        pick(cjk, &self.name, &self.name_en)
    }

    /// Whom the steps are written for, in the screen's language.
    pub fn who(&self, cjk: bool) -> &str {
        pick(cjk, &self.who, &self.who_en)
    }

    /// The steps in the screen's language.
    pub fn steps(&self, cjk: bool) -> &[String] {
        pick_lines(cjk, &self.steps, &self.steps_en)
    }

    /// The reasons in the screen's language.
    pub fn why(&self, cjk: bool) -> &[String] {
        pick_lines(cjk, &self.why, &self.why_en)
    }
}

fn pick<'a>(cjk: bool, zh: &'a str, en: &'a str) -> &'a str {
    if cjk || en.trim().is_empty() {
        zh
    } else {
        en
    }
}

fn pick_lines<'a>(cjk: bool, zh: &'a [String], en: &'a [String]) -> &'a [String] {
    if cjk || en.is_empty() {
        zh
    } else {
        en
    }
}

/// What is wrong with a flight of `jump`'s route, if anything: nothing means the body got to
/// every point of it, at the height the file gives each, and stood at the last.
pub fn judge(jump: &Jump, flown: &Flown) -> Vec<String> {
    let mut wrong = Vec::new();
    for (i, (point, was)) in jump.route.iter().zip(&flown.passed).enumerate() {
        let want = wow_to_bevy(point.to);
        let level = Vec3::new(was.x - want.x, 0.0, was.z - want.z).length();
        let height = was.y - want.y;
        if level > NEAR || height.abs() > NEAR {
            wrong.push(format!(
                "point {}: the body was {level:.2} yd off it and {height:+.2} yd in height",
                i + 1
            ));
        }
    }
    if flown.reached < jump.route.len() {
        wrong.push(format!(
            "stopped short of point {} of {}",
            flown.reached + 1,
            jump.route.len()
        ));
    } else if !flown.standing {
        wrong.push("still in the air when the time ran out".to_string());
    } else if let Some(last) = jump.route.last() {
        let want = wow_to_bevy(last.to);
        if (flown.end - want).length() > 2.0 * NEAR {
            wrong.push(format!(
                "came to rest {:.2} yd from the last point",
                (flown.end - want).length()
            ));
        }
    }
    wrong
}

#[cfg(test)]
pub(crate) mod tests {
    use std::f32::consts::FRAC_PI_2;

    use super::*;

    pub(crate) const SAMPLE: &str = r#"
version = 1
map = 489
source = "a video"

[[jumps]]
name = "箱子"
name_en = "The crate"
video = 75
who = "牛头人德鲁伊 · 人形"
start = [10.0, 20.0, 5.0]
route = [
  { to = [10.0, 24.0, 5.0], hop = true },
  { to = [10.0, 27.0, 6.5] },
]
steps = ["跑到箱子前", "起跳"]
steps_en = ["Run up to the crate", "Jump"]
why = ["箱子比一步高，比一跳低"]

[[jumps]]
name = "第二个"
speed = 9.1
start = [0.0, 0.0, 0.0]
route = [{ to = [1.0, 0.0, 0.0] }]
"#;

    pub(crate) fn sample() -> JumpFile {
        read(SAMPLE, 489).unwrap()
    }

    #[test]
    fn a_file_is_read_with_its_jumps_in_order() {
        let file = sample();
        assert_eq!(
            (file.version, file.map, file.source.as_str()),
            (1, 489, "a video")
        );
        assert_eq!(file.jumps.len(), 2);
        let first = &file.jumps[0];
        assert_eq!(first.video, Some(75));
        assert_eq!(first.speed, RUN_SPEED, "the stock run where none is given");
        assert_eq!(first.start, [10.0, 20.0, 5.0]);
        assert_eq!(
            first.route,
            vec![
                Point {
                    to: [10.0, 24.0, 5.0],
                    hop: true,
                    let_go: false
                },
                Point {
                    to: [10.0, 27.0, 6.5],
                    hop: false,
                    let_go: false
                },
            ]
        );
        assert_eq!(file.jumps[1].speed, 9.1);
        assert_eq!(file.jumps[1].video, None);
    }

    #[test]
    fn a_route_flies_unless_the_file_says_it_is_only_marked() {
        let file = sample();
        assert!(file.jumps.iter().all(|jump| jump.flies));
        let marked = SAMPLE.replacen("speed = 9.1", "speed = 9.1\nflies = false", 1);
        assert_ne!(
            marked, SAMPLE,
            "the sample has the line this test writes after"
        );
        let file = read(&marked, 489).unwrap();
        assert!(file.jumps[0].flies);
        assert!(!file.jumps[1].flies);
    }

    #[test]
    fn the_words_are_the_screen_s_language_s_or_the_chinese_ones() {
        let file = sample();
        let (first, second) = (&file.jumps[0], &file.jumps[1]);
        assert_eq!(first.name(true), "箱子");
        assert_eq!(first.name(false), "The crate");
        assert_eq!(first.steps(false), ["Run up to the crate", "Jump"]);
        assert_eq!(first.steps(true), ["跑到箱子前", "起跳"]);
        // No English given: the Chinese stands in.
        assert_eq!(first.why(false), ["箱子比一步高，比一跳低"]);
        assert_eq!(first.who(false), "牛头人德鲁伊 · 人形");
        assert_eq!(second.name(false), "第二个");
    }

    #[test]
    fn a_file_of_another_layout_or_map_is_refused() {
        let other_map = read(SAMPLE, 30).unwrap_err();
        assert!(
            other_map.contains("map 489") && other_map.contains("map 30"),
            "{other_map}"
        );
        let newer = read(&SAMPLE.replace("version = 1", "version = 2"), 489).unwrap_err();
        assert!(newer.contains("layout 2"), "{newer}");
        assert!(read("version = ", 489).is_err());
    }

    #[test]
    fn a_file_says_which_map_it_is_for() {
        assert_eq!(map_of(SAMPLE), Some(489));
        assert_eq!(map_of("version = 1"), None);
        assert_eq!(map_of("map = -3"), None);
        assert_eq!(map_of("map = "), None);
    }

    #[test]
    fn a_file_for_another_map_is_no_file_for_this_one() {
        assert_eq!(read_for(SAMPLE, 489).unwrap().unwrap().jumps.len(), 2);
        assert_eq!(read_for(SAMPLE, 30), Ok(None));
        // A file for this map that cannot be used is still said to be so.
        assert!(read_for(&SAMPLE.replace("version = 1", "version = 2"), 489).is_err());
        assert!(read_for("version = ", 30).is_err());
    }

    #[test]
    fn a_jump_that_cannot_be_run_is_refused_by_name() {
        let refused = |from: &str, to: &str| read(&SAMPLE.replace(from, to), 489).unwrap_err();
        let no_points = refused("route = [{ to = [1.0, 0.0, 0.0] }]", "route = []");
        assert!(
            no_points.contains("jump 2 (第二个)") && no_points.contains("no points"),
            "{no_points}"
        );
        let hops_off = refused(
            "{ to = [10.0, 27.0, 6.5] }",
            "{ to = [10.0, 27.0, 6.5], hop = true }",
        );
        assert!(
            hops_off.contains("jump 1 (箱子)") && hops_off.contains("toward nothing"),
            "{hops_off}"
        );
        assert!(refused("speed = 9.1", "speed = 0.0").contains("no run speed"));
        assert!(
            refused("start = [0.0, 0.0, 0.0]", "start = [0.0, nan, 0.0]").contains("not a place")
        );
        assert!(refused("to = [1.0, 0.0, 0.0]", "to = [1.0e9, 0.0, 0.0]").contains("not a place"));
        assert!(refused("name = \"第二个\"", "name = \" \"").contains("no name"));
    }

    #[test]
    fn the_route_is_the_jump_s_points_in_bevy_s_axes_at_its_speed() {
        let file = sample();
        let route = file.jumps[0].route();
        assert_eq!(route.start, wow_to_bevy([10.0, 20.0, 5.0]));
        assert_eq!(route.legs.len(), 2);
        assert_eq!(
            route.legs[0],
            Leg {
                to: wow_to_bevy([10.0, 24.0, 5.0]),
                hop: true,
                let_go: false
            }
        );
        assert_eq!(route.rules, Rules::default());
        assert!(!route.legs[1].hop);
        assert_eq!(route.speeds, Speeds::stock());
        let faster = file.jumps[1].route().speeds;
        assert!((faster.run - 9.1).abs() < 1e-5);
        assert_eq!(
            faster.walk,
            Speeds::stock().walk,
            "the run alone is the jump's"
        );
    }

    /// The sample with its first jump's landing come to with the keys let go.
    fn clipped() -> JumpFile {
        let text = SAMPLE.replacen(
            "{ to = [10.0, 27.0, 6.5] }",
            "{ to = [10.0, 27.0, 6.5], let_go = true }",
            1,
        );
        assert_ne!(text, SAMPLE, "the sample has the point this writes over");
        read(&text, 489).unwrap()
    }

    #[test]
    fn a_point_come_to_with_the_keys_let_go_flies_by_the_players_pixel_clip() {
        let file = clipped();
        let jump = &file.jumps[0];
        assert!(!jump.route[0].let_go && jump.route[1].let_go);
        assert!(jump.clips());
        let route = jump.route();
        assert!(!route.legs[0].let_go && route.legs[1].let_go);
        assert_eq!(route.rules, Rules::pixel_clip());
        // A jump with no such point is none of it.
        assert!(!sample().jumps[0].clips());
        assert!(!file.jumps[1].clips());
    }

    #[test]
    fn keys_are_let_go_only_after_a_jump() {
        let text = SAMPLE.replacen(
            "{ to = [10.0, 24.0, 5.0], hop = true }",
            "{ to = [10.0, 24.0, 5.0], hop = true, let_go = true }",
            1,
        );
        assert_ne!(text, SAMPLE, "the sample has the point this writes over");
        let why = read(&text, 489).unwrap_err();
        assert!(
            why.contains("jump 1") && why.contains("no jump before"),
            "{why}"
        );
    }

    #[test]
    fn a_jump_faces_its_first_point() {
        let file = sample();
        // West of the start: a quarter turn left of north.
        assert!((file.jumps[0].facing() - FRAC_PI_2).abs() < 1e-6);
        // North of it.
        assert!(file.jumps[1].facing().abs() < 1e-6);
    }

    fn flown_as_written(jump: &Jump) -> Flown {
        let passed: Vec<Vec3> = jump.route.iter().map(|p| wow_to_bevy(p.to)).collect();
        Flown {
            reached: passed.len(),
            end: *passed.last().unwrap(),
            passed,
            standing: true,
            ..Flown::default()
        }
    }

    #[test]
    fn a_flight_that_goes_as_written_has_nothing_wrong_with_it() {
        let file = sample();
        let jump = &file.jumps[0];
        assert_eq!(judge(jump, &flown_as_written(jump)), Vec::<String>::new());
        // A little off every point is still the route.
        let mut near = flown_as_written(jump);
        for p in &mut near.passed {
            *p += Vec3::new(0.3, -0.3, 0.3);
        }
        near.end = near.passed[1];
        assert_eq!(judge(jump, &near), Vec::<String>::new());
    }

    #[test]
    fn a_flight_that_goes_otherwise_says_where() {
        let file = sample();
        let jump = &file.jumps[0];

        // Stopped by the crate: one point of two.
        let mut short = flown_as_written(jump);
        short.reached = 1;
        short.passed.truncate(1);
        let wrong = judge(jump, &short);
        assert_eq!(wrong.len(), 1);
        assert!(wrong[0].contains("short of point 2 of 2"), "{wrong:?}");

        // Past the second point, but on the ground under it.
        let mut under = flown_as_written(jump);
        under.passed[1].y -= 1.2;
        under.end = under.passed[1];
        let wrong = judge(jump, &under);
        assert_eq!(wrong.len(), 1, "{wrong:?}");
        assert!(
            wrong[0].contains("point 2") && wrong[0].contains("-1.20 yd in height"),
            "{wrong:?}"
        );

        // Got to every point and never stood.
        let mut falling = flown_as_written(jump);
        falling.standing = false;
        assert!(judge(jump, &falling)[0].contains("in the air"));

        // Got to the last point and slid away from it.
        let mut slid = flown_as_written(jump);
        slid.end += Vec3::new(3.0, 0.0, 0.0);
        assert!(judge(jump, &slid)[0].contains("came to rest 3.00 yd"));
    }
}
