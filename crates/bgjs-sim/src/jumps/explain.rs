//! Why a jump goes where it goes: the arc the mover's numbers give it, how each jump of a route
//! stands against that arc, and the words the screen puts beside a jump spot.

use bgjs_move::consts::{FOOT_CONE_HEIGHT, GRAVITY, JUMP_SPEED};

use super::file::Jump;
use crate::text::t;

/// How high a jump lifts the feet, in yards.
pub fn peak() -> f32 {
    JUMP_SPEED * JUMP_SPEED / (2.0 * GRAVITY)
}

/// How long a jump from level ground is in the air before it is back at that level, in seconds.
pub fn airtime() -> f32 {
    2.0 * JUMP_SPEED / GRAVITY
}

/// The feet's height above where they left the ground, `across` yards out, in a jump made at a
/// run of `speed` yards a second. The run's speed is kept the whole way: nothing steers or slows
/// a body in the air.
pub fn arc_height(across: f32, speed: f32) -> f32 {
    let t = across / speed;
    JUMP_SPEED * t - 0.5 * GRAVITY * t * t
}

/// One jump of a route: from the point that jumps to the point after it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hop {
    /// Its number among the route's jumps, from 1.
    pub number: usize,
    pub from: [f32; 3],
    pub to: [f32; 3],
    /// The level distance between the two.
    pub across: f32,
    /// How far above the take-off the landing is; negative when it is below.
    pub rise: f32,
    /// The arc's height above the take-off once it is `across` yards out.
    pub arc: f32,
}

/// How a jump's landing stands against its arc.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// The arc is over the landing when it gets there.
    Clear,
    /// The arc is under the landing's edge by less than the body's cone foot is tall, and the
    /// mover rides the foot up the edge. The rule is the 1.12.1 client's as benilla reads it,
    /// and the first thing to check against the game.
    Carried,
    /// The arc is further under than that.
    Short,
}

impl Hop {
    /// How far over the landing the arc is when it gets there; negative when under.
    pub fn spare(&self) -> f32 {
        self.arc - self.rise
    }

    pub fn reach(&self) -> Reach {
        let spare = self.spare();
        if spare >= 0.0 {
            Reach::Clear
        } else if -spare <= FOOT_CONE_HEIGHT {
            Reach::Carried
        } else {
            Reach::Short
        }
    }
}

/// The jumps of a route, in order.
pub fn hops(jump: &Jump) -> Vec<Hop> {
    jump.route
        .windows(2)
        .filter(|pair| pair[0].hop)
        .enumerate()
        .map(|(i, pair)| {
            let (from, to) = (pair[0].to, pair[1].to);
            let across = (to[0] - from[0]).hypot(to[1] - from[1]);
            Hop {
                number: i + 1,
                from,
                to,
                across,
                rise: to[2] - from[2],
                arc: arc_height(across, jump.speed),
            }
        })
        .collect()
}

/// The arc of `hop` at a run of `speed`, as `pieces + 1` points from the take-off to over (or
/// under) the landing, in the game's yards.
pub fn arc(hop: &Hop, speed: f32, pieces: usize) -> Vec<[f32; 3]> {
    let pieces = pieces.max(1);
    (0..=pieces)
        .map(|i| {
            let part = i as f32 / pieces as f32;
            [
                hop.from[0] + (hop.to[0] - hop.from[0]) * part,
                hop.from[1] + (hop.to[1] - hop.from[1]) * part,
                hop.from[2] + arc_height(hop.across * part, speed),
            ]
        })
        .collect()
}

/// Seconds as a video shows them: `1:15`.
pub fn clock(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// One line on one jump of a route: how far, how high, and how its arc stands against that.
pub fn hop_line(cjk: bool, hop: &Hop) -> String {
    let (n, across, rise) = (hop.number, hop.across, hop.rise);
    let off = hop.spare().abs();
    if cjk {
        let head = format!("跳{n}：平移 {across:.1} 码，高差 {rise:+.1} 码；弧线到那里");
        match hop.reach() {
            Reach::Clear => format!("{head}还高 {off:.1} 码。"),
            Reach::Carried => {
                format!("{head}低 {off:.1} 码，靠脚下的锥面蹭上台沿（未校准的规则）。")
            }
            Reach::Short => format!("{head}低 {off:.1} 码，按规则够不到。"),
        }
    } else {
        let head = format!("Jump {n}: {across:.1} yd across, {rise:+.1} yd in height; the arc is");
        match hop.reach() {
            Reach::Clear => format!("{head} {off:.1} yd above it there."),
            Reach::Carried => format!(
                "{head} {off:.1} yd below it there, and the body's cone foot rides up the edge \
                 (an uncalibrated rule)."
            ),
            Reach::Short => {
                format!("{head} {off:.1} yd below it there, out of reach by the rules.")
            }
        }
    }
}

/// What the panel beside a jump spot shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Page {
    /// What to do.
    #[default]
    Steps,
    /// Why it works, and a line on each jump.
    Why,
    /// The jump's name alone.
    Folded,
}

impl Page {
    /// The page the page key turns to.
    pub fn next(self) -> Self {
        match self {
            Page::Steps => Page::Why,
            Page::Why => Page::Folded,
            Page::Folded => Page::Steps,
        }
    }
}

/// The keys the panel names, as one says them.
pub struct PanelKeys<'a> {
    /// Shows and hides the tutorial.
    pub toggle: &'a str,
    /// Turns the panel's page.
    pub page: &'a str,
}

/// What the screen says beside a jump spot, a page at a time: which one it is and for whom and
/// the steps; or the reasons and a line on each jump of it; or its name alone. Every page says
/// that none of it is checked against the game, and of a route that is only marked, that the
/// mover's rules do not fly it. `away` is how far the player stands from the start.
pub fn panel(
    cjk: bool,
    jump: &Jump,
    number: usize,
    of: usize,
    away: Option<f32>,
    page: Page,
    keys: &PanelKeys,
) -> String {
    let (toggle, turn) = (keys.toggle, keys.page);
    let mut title = format!(
        "{} {number}/{of} · {}",
        t(cjk, "跳点教程", "Jump tutorial"),
        jump.name(cjk)
    );
    if page == Page::Folded {
        return if cjk {
            format!("{title} · {turn} 步骤 · {toggle} 隐藏")
        } else {
            format!("{title} · {turn} steps · {toggle} hides")
        };
    }
    if let Some(at) = jump.video {
        title += &if cjk {
            format!("（视频 {}）", clock(at))
        } else {
            format!(" (video {})", clock(at))
        };
    }
    let mut lines = vec![title];

    let mut facts = Vec::new();
    if !jump.who(cjk).trim().is_empty() {
        facts.push(jump.who(cjk).to_string());
    }
    facts.push(if cjk {
        format!("跑速 {:.1} 码/秒", jump.speed)
    } else {
        format!("run {:.1} yd/s", jump.speed)
    });
    if let Some(away) = away {
        facts.push(if cjk {
            format!("离起点 {away:.0} 码")
        } else {
            format!("{away:.0} yd from the start")
        });
    }
    facts.push(t(cjk, "未校准", "UNCALIBRATED").to_string());
    if jump.clips() {
        facts.push(t(cjk, "卡墙规则是推测", "PIXEL CLIP IS A GUESS").to_string());
    }
    if !jump.flies {
        facts.push(t(cjk, "模拟器走不通", "NOT FLOWN").to_string());
    }
    lines.push(facts.join(" · "));

    if page == Page::Steps {
        if !jump.steps(cjk).is_empty() {
            lines.push(t(cjk, "步骤", "Steps").to_string());
            for (i, step) in jump.steps(cjk).iter().enumerate() {
                lines.push(format!("{}. {step}", i + 1));
            }
        }
    } else {
        if !jump.why(cjk).is_empty() {
            lines.push(t(cjk, "原理", "Why").to_string());
            lines.extend(jump.why(cjk).iter().map(|why| format!("· {why}")));
        }
        let hops = hops(jump);
        if !hops.is_empty() {
            lines.push(t(cjk, "每一跳", "Each jump").to_string());
            lines.extend(hops.iter().map(|hop| hop_line(cjk, hop)));
        }
        let standing = if jump.flies && jump.clips() {
            t(
                cjk,
                "未校准：这条路线靠“卡墙”：跳向陡面后松开方向键，人就停在陡面上。\
                 这条规则是照玩家录像推出来的，没在任何客户端里量过；\
                 试飞通过只说明按这条推测走得通，先在游戏里实测。",
                "UNCALIBRATED: the route needs the pixel clip, a body let go in the air coming \
                 to rest on a steep face. That rule is a guess from players' recordings, \
                 measured in no client: the route flying shows only that the guess allows it. \
                 Try it in the game first.",
            )
        } else if jump.flies {
            t(
                cjk,
                "未校准：路线按 1.12.1 的移动规则试飞通过，还没和现在的游戏对过；\
                 写着“蹭上台沿”的跳最该先实测。",
                "UNCALIBRATED: the route flies by the 1.12.1 movement rules, unchecked against \
                 today's game; try the jumps that ride up an edge first.",
            )
        } else {
            t(
                cjk,
                "只是标记：这条线照来源标出，按 1.12.1 的移动规则模拟器走不通；\
                 在游戏里实测过才算数，别当成试飞过的路线。",
                "MARKED ONLY: the line is drawn from its source, and by the 1.12.1 movement \
                 rules the simulator's body does not get along it. It counts once tried in the \
                 game; do not take it for a route that was flown.",
            )
        };
        lines.push(standing.to_string());
    }

    let next = match (page, cjk) {
        (Page::Steps, true) => "原理",
        (Page::Steps, false) => "why",
        (_, true) => "收起",
        (_, false) => "folds",
    };
    lines.push(if cjk {
        format!("{turn} {next} · {toggle} 隐藏 · /jump {number} 去起点")
    } else {
        format!("{turn} {next} · {toggle} hides · /jump {number} goes to the start")
    });
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use bgjs_move::consts::RUN_SPEED;

    use super::*;
    use crate::jumps::file::tests::sample;

    #[test]
    fn a_jump_lifts_the_feet_1_64_yards_and_lasts_0_82_seconds() {
        assert!((peak() - 1.6405).abs() < 1e-3, "{}", peak());
        assert!((airtime() - 0.8248).abs() < 1e-3, "{}", airtime());
        assert_eq!(arc_height(0.0, RUN_SPEED), 0.0);
        // Back at the level it left, a run's 5.77 yd out.
        assert!(arc_height(RUN_SPEED * airtime(), RUN_SPEED).abs() < 1e-3);
        // Highest half way.
        let half = RUN_SPEED * airtime() / 2.0;
        assert!((arc_height(half, RUN_SPEED) - peak()).abs() < 1e-4);
        assert!((arc_height(3.0, RUN_SPEED) - 1.638).abs() < 2e-3);
        // A faster run is further out at the same height.
        assert!(arc_height(5.0, 9.1) > arc_height(5.0, RUN_SPEED) + 0.5);
    }

    #[test]
    fn a_route_s_jumps_are_its_points_that_jump_each_with_the_one_after() {
        let file = sample();
        let found = hops(&file.jumps[0]);
        assert_eq!(found.len(), 1);
        let hop = found[0];
        assert_eq!(hop.number, 1);
        assert_eq!((hop.from, hop.to), ([10.0, 24.0, 5.0], [10.0, 27.0, 6.5]));
        assert!((hop.across - 3.0).abs() < 1e-5 && (hop.rise - 1.5).abs() < 1e-5);
        assert!((hop.arc - arc_height(3.0, RUN_SPEED)).abs() < 1e-5);
        assert!((hop.spare() - 0.138).abs() < 2e-3, "{}", hop.spare());
        assert_eq!(hop.reach(), Reach::Clear);
        assert!(hops(&file.jumps[1]).is_empty());
    }

    #[test]
    fn a_landing_just_over_the_arc_is_carried_and_one_far_over_is_out_of_reach() {
        let hop = |rise: f32| Hop {
            number: 1,
            from: [0.0; 3],
            to: [3.0, 0.0, rise],
            across: 3.0,
            rise,
            arc: arc_height(3.0, RUN_SPEED),
        };
        assert_eq!(hop(1.0).reach(), Reach::Clear);
        assert_eq!(hop(1.9).reach(), Reach::Carried);
        assert_eq!(hop(2.5).reach(), Reach::Short);
        // A drop is over its landing all the more.
        assert_eq!(hop(-4.0).reach(), Reach::Clear);
    }

    #[test]
    fn the_arc_runs_from_the_take_off_to_over_the_landing() {
        let file = sample();
        let hop = hops(&file.jumps[0])[0];
        let line = arc(&hop, RUN_SPEED, 8);
        assert_eq!(line.len(), 9);
        assert_eq!(line[0], hop.from);
        let last = line[8];
        assert!((last[0] - 10.0).abs() < 1e-4 && (last[1] - 27.0).abs() < 1e-4);
        assert!((last[2] - (5.0 + hop.arc)).abs() < 1e-4);
        // Evenly out, and never higher than a jump goes.
        for (i, p) in line.iter().enumerate() {
            assert!((p[1] - (24.0 + 3.0 * i as f32 / 8.0)).abs() < 1e-4);
            assert!(p[2] <= 5.0 + peak() + 1e-4 && p[2] >= 5.0);
        }
    }

    #[test]
    fn seconds_read_as_a_video_shows_them() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(75), "1:15");
        assert_eq!(clock(909), "15:09");
    }

    #[test]
    fn a_jump_s_line_says_how_far_how_high_and_how_the_arc_stands() {
        let hop = |rise: f32| Hop {
            number: 2,
            from: [0.0; 3],
            to: [3.0, 0.0, rise],
            across: 3.0,
            rise,
            arc: arc_height(3.0, RUN_SPEED),
        };
        let clear = hop_line(true, &hop(1.0));
        assert!(
            clear.starts_with("跳2：平移 3.0 码，高差 +1.0 码"),
            "{clear}"
        );
        assert!(clear.contains("还高 0.6 码"), "{clear}");
        let carried = hop_line(true, &hop(1.9));
        assert!(
            carried.contains("低 0.3 码") && carried.contains("蹭上台沿（未校准的规则）"),
            "{carried}"
        );
        let short = hop_line(true, &hop(2.5));
        assert!(
            short.contains("低 0.9 码") && short.contains("够不到"),
            "{short}"
        );
        let drop = hop_line(false, &hop(-4.0));
        assert!(
            drop.starts_with("Jump 2: 3.0 yd across, -4.0 yd in height"),
            "{drop}"
        );
        assert!(drop.contains("5.6 yd above"), "{drop}");
        assert!(hop_line(false, &hop(1.9)).contains("rides up the edge (an uncalibrated rule)"));
        assert!(hop_line(false, &hop(2.5)).contains("out of reach"));
    }

    const KEYS: PanelKeys = PanelKeys {
        toggle: "F11",
        page: "F12",
    };

    #[test]
    fn the_steps_page_says_which_jump_for_whom_and_what_to_do() {
        let file = sample();
        let zh = panel(true, &file.jumps[0], 1, 2, Some(12.4), Page::Steps, &KEYS);
        assert_eq!(
            zh,
            "跳点教程 1/2 · 箱子（视频 1:15）\n\
             牛头人德鲁伊 · 人形 · 跑速 7.0 码/秒 · 离起点 12 码 · 未校准\n\
             步骤\n\
             1. 跑到箱子前\n\
             2. 起跳\n\
             F12 原理 · F11 隐藏 · /jump 1 去起点"
        );
        let en = panel(false, &file.jumps[0], 1, 2, None, Page::Steps, &KEYS);
        assert_eq!(
            en,
            "Jump tutorial 1/2 · The crate (video 1:15)\n\
             牛头人德鲁伊 · 人形 · run 7.0 yd/s · UNCALIBRATED\n\
             Steps\n\
             1. Run up to the crate\n\
             2. Jump\n\
             F12 why · F11 hides · /jump 1 goes to the start"
        );
    }

    #[test]
    fn a_route_that_is_only_marked_is_never_said_to_have_flown() {
        let mut file = sample();
        file.jumps[0].flies = false;
        let steps = panel(true, &file.jumps[0], 1, 2, Some(12.4), Page::Steps, &KEYS);
        assert!(
            steps.contains("离起点 12 码 · 未校准 · 模拟器走不通\n"),
            "{steps}"
        );
        let why = panel(true, &file.jumps[0], 1, 2, Some(12.4), Page::Why, &KEYS);
        assert!(
            why.contains("\n只是标记：这条线照来源标出，按 1.12.1 的移动规则模拟器走不通"),
            "{why}"
        );
        assert!(!why.contains("试飞通过"), "{why}");
        let en = panel(false, &file.jumps[0], 1, 2, None, Page::Why, &KEYS);
        assert!(en.contains("UNCALIBRATED · NOT FLOWN\n"), "{en}");
        assert!(
            en.contains("\nMARKED ONLY: the line is drawn from its source"),
            "{en}"
        );
        assert!(!en.contains("the route flies"), "{en}");
        // And one that flies says nothing of the kind.
        let flown = panel(true, &sample().jumps[0], 1, 2, Some(12.4), Page::Why, &KEYS);
        assert!(
            !flown.contains("走不通") && flown.contains("试飞通过"),
            "{flown}"
        );
    }

    #[test]
    fn a_route_that_needs_the_pixel_clip_says_the_rule_is_a_guess() {
        let mut file = sample();
        file.jumps[0].route[1].let_go = true;
        let steps = panel(true, &file.jumps[0], 1, 2, Some(12.4), Page::Steps, &KEYS);
        assert!(
            steps.contains("离起点 12 码 · 未校准 · 卡墙规则是推测\n"),
            "{steps}"
        );
        let why = panel(true, &file.jumps[0], 1, 2, Some(12.4), Page::Why, &KEYS);
        assert!(why.contains("\n未校准：这条路线靠“卡墙”"), "{why}");
        assert!(!why.contains("按 1.12.1 的移动规则试飞通过"), "{why}");
        let en = panel(false, &file.jumps[0], 1, 2, None, Page::Why, &KEYS);
        assert!(
            en.contains("UNCALIBRATED · PIXEL CLIP IS A GUESS\n"),
            "{en}"
        );
        assert!(
            en.contains("\nUNCALIBRATED: the route needs the pixel clip"),
            "{en}"
        );
        // One that needs none of it says none of it.
        let plain = panel(true, &sample().jumps[0], 1, 2, Some(12.4), Page::Why, &KEYS);
        assert!(!plain.contains("卡墙"), "{plain}");
    }

    #[test]
    fn the_why_page_gives_the_reasons_and_a_line_on_each_jump() {
        let file = sample();
        let zh = panel(true, &file.jumps[0], 1, 2, Some(12.4), Page::Why, &KEYS);
        for part in [
            "跳点教程 1/2 · 箱子（视频 1:15）\n",
            "原理\n· 箱子比一步高，比一跳低\n",
            "每一跳\n跳1：平移 3.0 码",
            "\n未校准：",
            "\nF12 收起 · F11 隐藏 · /jump 1 去起点",
        ] {
            assert!(zh.contains(part), "no {part:?} in:\n{zh}");
        }
        assert!(!zh.contains("步骤"), "{zh}");
        let en = panel(false, &file.jumps[0], 1, 2, None, Page::Why, &KEYS);
        for part in [
            "Why\n· 箱子比一步高，比一跳低\n",
            "Each jump\nJump 1: 3.0 yd across",
            "\nUNCALIBRATED: ",
            "\nF12 folds · F11 hides · /jump 1 goes to the start",
        ] {
            assert!(en.contains(part), "no {part:?} in:\n{en}");
        }
    }

    #[test]
    fn the_folded_page_is_one_line() {
        let file = sample();
        assert_eq!(
            panel(true, &file.jumps[0], 1, 2, Some(12.4), Page::Folded, &KEYS),
            "跳点教程 1/2 · 箱子 · F12 步骤 · F11 隐藏"
        );
        assert_eq!(
            panel(false, &file.jumps[0], 1, 2, None, Page::Folded, &KEYS),
            "Jump tutorial 1/2 · The crate · F12 steps · F11 hides"
        );
    }

    #[test]
    fn the_pages_go_round() {
        assert_eq!(Page::default(), Page::Steps);
        assert_eq!(Page::Steps.next(), Page::Why);
        assert_eq!(Page::Why.next(), Page::Folded);
        assert_eq!(Page::Folded.next(), Page::Steps);
    }

    #[test]
    fn a_jump_with_no_words_gets_no_empty_headings() {
        let file = sample();
        let keys = PanelKeys {
            toggle: "J",
            page: "K",
        };
        assert_eq!(
            panel(true, &file.jumps[1], 2, 2, Some(0.4), Page::Steps, &keys),
            "跳点教程 2/2 · 第二个\n\
             跑速 9.1 码/秒 · 离起点 0 码 · 未校准\n\
             K 原理 · J 隐藏 · /jump 2 去起点"
        );
        let why = panel(true, &file.jumps[1], 2, 2, Some(0.4), Page::Why, &keys);
        for heading in ["步骤", "原理\n", "每一跳", "视频"] {
            assert!(!why.contains(heading), "{heading} in:\n{why}");
        }
        assert!(why.contains("\n未校准："), "{why}");
    }
}
