//! The words on screen: what is loaded, what is selected, which keys do what, and how the
//! character is doing.

use bevy::camera::visibility::RenderLayers;
use bevy::camera::{CameraOutputMode, ClearColorConfig, MsaaWriteback};
use bevy::prelude::*;
use bevy::render::render_resource::BlendState;
use bevy::render::view::Msaa;

use benilla_assets::coords::bevy_to_wow;
use bgjs_collision::{
    normal, slope_degrees, walkable, CollisionSet, Confidence, Face, FaceClass, LoadStats, Part,
    Source, SourceKind, WALKABLE_COS,
};

use crate::camera::ViewCam;
use crate::character::effects::{Effects, Note};
use crate::character::practice::JumpStats;
use crate::character::{Character, Colliders, Mode};
use crate::keys;
use crate::load::{CollisionWorld, LoadState};
use crate::markers::Markers;
use crate::pick::{measure, Selection};
use crate::style::{ColorMode, Opacity, OverlayStyle};
use crate::text::{self, t, UiFont};

/// Everything the status text is made from.
pub struct HudModel<'a> {
    /// The font has Chinese in it, so the text is Chinese.
    pub cjk: bool,
    /// The built-in scene is shown, not a map.
    pub demo: bool,
    pub map: u32,
    pub load: &'a LoadState,
    pub stats: Option<&'a LoadStats>,
    /// The part of the map that was loaded, when it is not all of it.
    pub part: Option<&'a Part>,
    /// What the buildings and props were read from, when they are today's client's and not
    /// the 1.12.1 archives'.
    pub objects_of: Option<&'a str>,
    pub style: &'a OverlayStyle,
    /// WoW world yards.
    pub camera_wow: [f32; 3],
    pub marks: usize,
    pub bookmarks: usize,
    /// There are markers or bookmarks the file does not have.
    pub unsaved: bool,
    pub markers_message: Option<&'a str>,
    pub help_shown: bool,
}

const NO_DATA_ZH: &str = "\
没有找到魔兽世界 1.12.1 的数据，所以现在没有地图可看。
把环境变量 WOW_DATA 设成 1.12.1 客户端的 Data 文件夹（里面是 terrain.MPQ、wmo.MPQ 这些文件），再重新启动：
    $env:WOW_DATA = \"D:\\某处\\Data\"; cargo run -p bgjs-sim
这个文件夹只读不写。
想先看看界面：$env:BGJS_DEMO = \"1\" 打开内置的演示场景。";

const NO_DATA_EN: &str = "\
No World of Warcraft 1.12.1 data was found, so there is no map to show.
Set WOW_DATA to the Data folder of a 1.12.1 client (the one holding terrain.MPQ, wmo.MPQ and \
the like) and start again:
    $env:WOW_DATA = \"D:\\somewhere\\Data\"; cargo run -p bgjs-sim
The folder is only read, never written.
To look around first: $env:BGJS_DEMO = \"1\" opens a built-in demo scene.";

const FAILED_ZH: &str = "检查 WOW_DATA 指向的是不是 1.12.1 客户端的 Data 文件夹，\
                         WOW_MAP 是不是一张有地形的地图。";
const FAILED_EN: &str = "Check that WOW_DATA names the Data folder of a 1.12.1 client, and \
                         that WOW_MAP is a map with terrain.";

/// A number rounded to the places it is shown with, and never minus nought: `-0.04` to one
/// place would be written `-0.0`.
fn shown(v: f32, places: i32) -> f32 {
    let unit = 10f32.powi(places);
    (v * unit).round() / unit + 0.0
}

/// What separates the parts of a line.
fn sep(cjk: bool) -> &'static str {
    t(cjk, " · ", " | ")
}

/// A class of face, as the screen names it.
pub fn class_label(cjk: bool, class: FaceClass) -> &'static str {
    match class {
        FaceClass::Ground => t(cjk, "地面", "ground"),
        FaceClass::Visible => t(cjk, "看得见的面", "visible face"),
        FaceClass::Invisible => t(cjk, "空气墙", "invisible wall"),
        FaceClass::Fence => t(cjk, "地块围墙", "chunk fence"),
    }
}

/// The key that shows or hides each class, in [`FaceClass`] order.
const CLASS_KEYS: [&str; 4] = ["F5", "F6", "F7", "F8"];

fn overlay_lines(cjk: bool, style: &OverlayStyle, lines: &mut Vec<String>) {
    if !style.on {
        lines.push(
            t(
                cjk,
                "碰撞面叠加层：关（F2 打开）",
                "collision overlay: off (F2 turns it on)",
            )
            .to_string(),
        );
        return;
    }
    let mode = match style.mode {
        ColorMode::Class => t(cjk, "按类别上色", "coloured by class"),
        ColorMode::Slope => t(cjk, "按能否站立上色", "coloured by slope"),
    };
    let opacity = match style.opacity {
        Opacity::Light => t(cjk, "淡", "light"),
        Opacity::Medium => t(cjk, "中", "medium"),
        Opacity::Solid => t(cjk, "只看碰撞面", "faces only"),
    };
    let limit = if cjk {
        format!("可站立坡度 ≤ {:.0}°", style.slope_limit_deg)
    } else {
        format!("walkable up to {:.0} deg", style.slope_limit_deg)
    };
    let s = sep(cjk);
    let mut line = format!(
        "{}{mode}{s}{opacity}{s}{limit}",
        t(cjk, "叠加层：", "overlay: ")
    );
    if style.only_invisible {
        line += s;
        line += t(
            cjk,
            "只看空气墙和围墙 (F9)",
            "invisible walls and fences only (F9)",
        );
    }
    if style.highlight_inferred {
        line += s;
        line += t(cjk, "高亮推断的面 (F10)", "inferred faces lit (F10)");
    }
    lines.push(line);

    let hidden: Vec<String> = FaceClass::ALL
        .into_iter()
        .filter(|class| !style.show[*class as usize])
        .map(|class| {
            format!(
                "{} ({})",
                class_label(cjk, class),
                CLASS_KEYS[class as usize]
            )
        })
        .collect();
    if !hidden.is_empty() {
        lines.push(format!(
            "{}{}",
            t(cjk, "已隐藏：", "hidden: "),
            hidden.join(t(cjk, "、", ", "))
        ));
    }
}

fn stats_lines(cjk: bool, stats: &LoadStats, lines: &mut Vec<String>) {
    let s = sep(cjk);
    let faces: Vec<String> = FaceClass::ALL
        .into_iter()
        .map(|class| {
            format!(
                "{} {}",
                class_label(cjk, class),
                stats.faces_by_class[class as usize]
            )
        })
        .collect();
    lines.push(faces.join(s));
    lines.push(if cjk {
        format!(
            "地图块 {}{s}地块 {}（不可通行 {}）{s}建筑 {}{s}摆件 {}",
            stats.tiles,
            stats.chunks,
            stats.impassable_chunks,
            stats.wmo_instances,
            stats.map_doodads + stats.wmo_doodads
        )
    } else {
        format!(
            "tiles {}{s}chunks {} (impassable {}){s}buildings {}{s}props {}",
            stats.tiles,
            stats.chunks,
            stats.impassable_chunks,
            stats.wmo_instances,
            stats.map_doodads + stats.wmo_doodads
        )
    });
    lines.push(if cjk {
        format!(
            "按客户端的规则没算进来：碰撞树够不到的面 {}{s}细节面 {}",
            stats.wmo_unreachable, stats.wmo_detail_skipped
        )
    } else {
        format!(
            "left out as the client leaves them: beyond the collision tree {}{s}detail {}",
            stats.wmo_unreachable, stats.wmo_detail_skipped
        )
    });
    let mut trouble = if cjk {
        format!(
            "模型缺失 {}{s}读不出 {}",
            stats.missing.len(),
            stats.failed.len()
        )
    } else {
        format!(
            "models missing {}{s}unreadable {}",
            stats.missing.len(),
            stats.failed.len()
        )
    };
    if stats.malformed_bsp > 0 {
        trouble += &format!(
            "{s}{} {}",
            t(cjk, "碰撞树损坏", "broken collision trees"),
            stats.malformed_bsp
        );
    }
    if stats.non_finite_dropped > 0 {
        trouble += &format!(
            "{s}{} {}",
            t(cjk, "丢掉的坏面", "bad faces dropped"),
            stats.non_finite_dropped
        );
    }
    lines.push(trouble);
    // Props with a hull whose drawn part could not be read: they are coloured as visible, and
    // any of them may in truth be an air wall.
    if !stats.drawn_unread.is_empty() {
        let n = stats.drawn_unread.len();
        lines.push(if cjk {
            format!("不知道画不画的摆件 {n}（按看得见算）")
        } else {
            format!("props that may draw nothing {n} (shown as visible)")
        });
    }
}

/// Whose buildings and props the faces are: today's client's, with what the ground of the
/// archives came to when held against today's, or the archives' own, with how to have today's.
fn objects_lines(cjk: bool, objects_of: Option<&str>, stats: &LoadStats, lines: &mut Vec<String>) {
    let s = sep(cjk);
    let Some(of) = objects_of else {
        lines.push(
            t(
                cjk,
                "建筑和摆件：1.12.1 的，和现在的游戏不全一样（BGJS_TODAY 换成现在客户端的）",
                "buildings and props: 1.12.1's, not all as today's game has them (BGJS_TODAY \
                 takes today's client's)",
            )
            .to_string(),
        );
        return;
    };
    let mut line = if cjk {
        format!("建筑和摆件：现在的客户端（{of}）{s}地面：1.12.1 的，")
    } else {
        format!("buildings and props: today's client ({of}){s}ground: 1.12.1's, ")
    };
    line += &match (cjk, stats.ground_unlike) {
        (true, 0) => "和现在的一样".to_string(),
        (false, 0) => "the same as today's".to_string(),
        (true, n) => format!("有 {n} 个地块和现在的不一样"),
        (false, n) => format!("{n} chunks not as today's"),
    };
    if stats.ground_unchecked > 0 {
        let n = stats.ground_unchecked;
        line += &if cjk {
            format!("{s}{n} 个地图块没法核对")
        } else {
            format!("{s}{n} tiles could not be checked")
        };
    }
    if stats.placements_passed_over > 0 {
        line += &format!(
            "{s}{} {}",
            t(cjk, "没摆上的", "not placed"),
            stats.placements_passed_over
        );
    }
    lines.push(line);
}

/// A map too big to load whole: says how much of it there is, and when the camera has flown
/// off it, that what it looks at was never loaded and how to load it.
fn part_lines(cjk: bool, part: &Part, camera_wow: [f32; 3], lines: &mut Vec<String>) {
    let (n, of) = (part.tiles.len(), part.map_tiles);
    let [ax, ay] = part.around.map(|c| shown(c, 0));
    lines.push(if cjk {
        format!(
            "只载入了地图的一部分：{n} / {of} 个地图块，以 ({ax:.0}, {ay:.0}) 为中心；别处没有碰撞面"
        )
    } else {
        format!(
            "Only part of the map is loaded: {n} / {of} tiles, around ({ax:.0}, {ay:.0}); \
             there are no collision faces elsewhere"
        )
    });
    if !part.holds([camera_wow[0], camera_wow[1]]) {
        let [x, y] = [camera_wow[0], camera_wow[1]].map(|c| shown(c, 0));
        lines.push(if cjk {
            format!(
                "镜头在载入的范围之外：这里的碰撞面没有载入。要看这里，用 BGJS_AT={x:.0},{y:.0} 重新启动"
            )
        } else {
            format!(
                "The camera is outside the loaded part: nothing here was loaded. To see this \
                 place, start again with BGJS_AT={x:.0},{y:.0}"
            )
        });
    }
}

/// Top left: where the load stands, what it brought, how the overlay is set, where the camera
/// is, and how the markers stand.
pub fn status_text(m: &HudModel) -> String {
    let cjk = m.cjk;
    let s = sep(cjk);
    let mut lines: Vec<String> = Vec::new();
    match m.load {
        LoadState::Waiting => lines.push(t(cjk, "准备中…", "Starting...").to_string()),
        LoadState::NoData => lines.push(t(cjk, NO_DATA_ZH, NO_DATA_EN).to_string()),
        LoadState::Loading => lines.push(if cjk {
            format!("正在读地图 {} 的碰撞面…", m.map)
        } else {
            format!("Reading the collision faces of map {}...", m.map)
        }),
        LoadState::Failed(why) => {
            lines.push(format!(
                "{}{why}",
                t(
                    cjk,
                    "碰撞面没读出来：",
                    "The collision faces could not be read: "
                )
            ));
            lines.push(t(cjk, FAILED_ZH, FAILED_EN).to_string());
        }
        LoadState::Ready => {
            lines.push(if m.demo {
                t(
                    cjk,
                    "演示场景（内置，不需要游戏数据）",
                    "Demo scene (built in, needs no game data)",
                )
                .to_string()
            } else if cjk {
                format!("地图 {} 的碰撞面已载入", m.map)
            } else {
                format!("Map {}: collision faces loaded", m.map)
            });
            if let Some(part) = m.part {
                part_lines(cjk, part, m.camera_wow, &mut lines);
            }
            if let Some(stats) = m.stats {
                stats_lines(cjk, stats, &mut lines);
                if !m.demo {
                    objects_lines(cjk, m.objects_of, stats, &mut lines);
                }
            }
            overlay_lines(cjk, m.style, &mut lines);
        }
    }
    let [x, y, z] = m.camera_wow.map(|c| shown(c, 1));
    lines.push(format!(
        "{} x {x:.1}{s}y {y:.1}{s}z {z:.1}",
        t(cjk, "镜头", "camera")
    ));
    if m.marks + m.bookmarks > 0 || m.unsaved {
        let mut line = if cjk {
            format!("标记 {}{s}镜头 {}", m.marks, m.bookmarks)
        } else {
            format!("markers {}{s}bookmarks {}", m.marks, m.bookmarks)
        };
        if m.unsaved {
            line += s;
            line += t(
                cjk,
                "有改动没保存（F11 保存）",
                "unsaved changes (F11 saves)",
            );
        }
        lines.push(line);
    }
    if let Some(message) = m.markers_message {
        lines.push(message.to_string());
    }
    if !m.help_shown {
        lines.push(t(cjk, "F1 按键说明", "F1 shows the keys").to_string());
    }
    lines.join("\n")
}

/// Everything the character's text is made from.
pub struct CharacterModel<'a> {
    pub cjk: bool,
    /// A character is out; otherwise the free camera flies.
    pub playing: bool,
    pub colliders: Colliders,
    pub effects: &'a Effects,
    /// The level speed now, in yards a second.
    pub moving: f32,
    pub airborne: bool,
    /// At rest on a steep face by the pixel clip.
    pub clipped: bool,
    /// The feet, in WoW world yards.
    pub pos_wow: [f32; 3],
    pub last_jump: Option<&'a JumpStats>,
    /// A spot is saved to come back to.
    pub saved: bool,
    /// What the last key did.
    pub message: Option<&'a str>,
    /// What the effects file had wrong with it.
    pub file_notes: &'a [Note],
}

/// A percent with its sign, and no decimals it does not need.
fn signed_percent(p: f32) -> String {
    if p.fract().abs() < 0.05 {
        format!("{p:+.0}%")
    } else {
        format!("{p:+.1}%")
    }
}

/// One effect: its key, its name, what it does, and when it is on how long it has left.
fn effect_line(cjk: bool, effects: &Effects, i: usize) -> String {
    let e = &effects.list[i];
    let mut line = format!("{} {}", e.key, e.label(cjk));
    if e.speed_percent != 0.0 {
        line += &format!(" {}", signed_percent(e.speed_percent));
    }
    if e.slow_fall {
        line += t(cjk, " 缓落", " slow fall");
    }
    if effects.is_on(i) {
        line += &match (effects.remaining(i), cjk) {
            (Some(left), true) => format!(" · 开着，剩 {left:.1} 秒"),
            (Some(left), false) => format!(" - on, {left:.1} s left"),
            (None, true) => " · 开着".to_string(),
            (None, false) => " - on".to_string(),
        };
    }
    line
}

/// The character's part of the screen. While one is out: that its rules are not yet checked
/// against today's game, first of all; then its speed and what that is made of, the effects,
/// what it is doing, where it is, what its last jump came to, and whether a spot is saved.
/// While the camera flies: how to put a character down.
pub fn character_lines(m: &CharacterModel) -> Vec<String> {
    let cjk = m.cjk;
    let mut lines: Vec<String> = Vec::new();
    if !m.playing {
        match m.colliders {
            Colliders::None => {}
            Colliders::Building => lines.push(
                t(
                    cjk,
                    "正在准备角色用的碰撞体…好了才能按 Enter 放下角色",
                    "Making the character's colliders... Enter puts one down once they are ready",
                )
                .to_string(),
            ),
            Colliders::Ready => lines.push(
                t(
                    cjk,
                    "Enter：在屏幕中心对着的地方放下角色",
                    "Enter: put a character where the screen's centre points",
                )
                .to_string(),
            ),
        }
    } else {
        let s = sep(cjk);
        lines.push(
            t(
                cjk,
                "角色模式 · 未校准：规则来自 1.12.1，还没和现在的游戏对过",
                "Character mode - UNCALIBRATED: the rules are 1.12.1's, not yet checked against \
                 today's game",
            )
            .to_string(),
        );

        let scale = m.effects.run_scale();
        let base = bgjs_move::consts::RUN_SPEED;
        let mut made_of = if cjk {
            format!("{base:.2} × {:.0}%", scale * 100.0)
        } else {
            format!("{base:.2} x {:.0}%", scale * 100.0)
        };
        if m.effects.manual_percent != 0.0 {
            made_of += &format!(
                "{}{}",
                t(cjk, "，其中手动 ", ", by hand "),
                signed_percent(m.effects.manual_percent)
            );
        }
        lines.push(if cjk {
            format!(
                "跑速 {:.2} 码/秒（{made_of}）{s}现在 {:.2} 码/秒",
                base * scale,
                m.moving
            )
        } else {
            format!(
                "run {:.2} yd/s ({made_of}){s}now {:.2} yd/s",
                base * scale,
                m.moving
            )
        });

        for i in 0..m.effects.list.len() {
            lines.push(effect_line(cjk, m.effects, i));
        }

        let state = match (m.airborne, m.effects.slow_fall()) {
            _ if m.clipped => t(
                cjk,
                "卡在陡面上（卡墙是推测的规则）",
                "stuck on a steep face (the pixel clip, a guessed rule)",
            ),
            (false, _) => t(cjk, "站在地上", "standing"),
            (true, false) => t(cjk, "腾空", "in the air"),
            (true, true) => t(cjk, "腾空（缓落中）", "in the air (falling slowly)"),
        };
        let [x, y, z] = m.pos_wow.map(|c| shown(c, 1));
        lines.push(format!("{state}{s}x {x:.1}{s}y {y:.1}{s}z {z:.1}"));

        lines.push(match m.last_jump {
            None => t(cjk, "上一跳：还没跳过", "last jump: none yet").to_string(),
            Some(j) => {
                let landed = j.drop.abs();
                if cjk {
                    format!(
                        "上一跳：升 {:.2}{s}{} {landed:.2}{s}水平 {:.2} 码{s}滞空 {:.2} 秒{s}起跳速度 {:.2} 码/秒",
                        j.rise,
                        if j.drop >= 0.0 { "落点低" } else { "落点高" },
                        j.across,
                        j.seconds,
                        j.take_off_speed
                    )
                } else {
                    format!(
                        "last jump: up {:.2}{s}landed {landed:.2} {}{s}across {:.2} yd{s}{:.2} s in the air{s}took off at {:.2} yd/s",
                        j.rise,
                        if j.drop >= 0.0 { "lower" } else { "higher" },
                        j.across,
                        j.seconds,
                        j.take_off_speed
                    )
                }
            }
        });

        lines.push(
            match (m.saved, cjk) {
                (true, true) => "存点：有（R 回去，T 重存）",
                (true, false) => "saved spot: yes (R goes back, T saves again)",
                (false, true) => "存点：没有（站稳后按 T 存）",
                (false, false) => "saved spot: none (T saves one while standing)",
            }
            .to_string(),
        );
    }
    if let Some(message) = m.message {
        lines.push(message.to_string());
    }
    lines.extend(m.file_notes.iter().map(|n| n.pick(cjk).to_string()));
    lines
}

fn source_line(cjk: bool, face: &Face, source: &Source) -> String {
    let s = sep(cjk);
    let (tx, ty) = source.tile;
    let place = match source.kind {
        SourceKind::Terrain | SourceKind::Fence => {
            let what = match (source.kind, cjk) {
                (SourceKind::Terrain, true) => "地形",
                (SourceKind::Terrain, false) => "terrain",
                (_, true) => "不可通行地块的围墙",
                (_, false) => "fence of an impassable chunk",
            };
            if cjk {
                format!("{what}{s}地图块 ({tx},{ty}){s}地块 {}", source.part)
            } else {
                format!("{what}{s}tile ({tx},{ty}){s}chunk {}", source.part)
            }
        }
        SourceKind::WmoGroup => {
            if cjk {
                format!("建筑 {}{s}第 {} 组", source.model, source.part)
            } else {
                format!("building {}{s}group {}", source.model, source.part)
            }
        }
        SourceKind::WmoDoodad => {
            if cjk {
                format!("建筑里的摆件 {}{s}第 {} 个", source.model, source.part)
            } else {
                format!(
                    "prop inside a building {}{s}no. {}",
                    source.model, source.part
                )
            }
        }
        SourceKind::MapDoodad => format!("{} {}", t(cjk, "地图摆件", "map prop"), source.model),
    };
    format!(
        "{}{place}{s}{} #{}",
        t(cjk, "来源：", "from: "),
        t(cjk, "面", "face"),
        face.index
    )
}

fn slope_line(cjk: bool, normal_z: f32) -> String {
    let degrees = slope_degrees(normal_z);
    let limit = WALKABLE_COS.acos().to_degrees();
    let verdict = if normal_z < 0.0 {
        t(cjk, "朝下的面", "faces down").to_string()
    } else if walkable(normal_z, WALKABLE_COS) {
        if cjk {
            format!("不超过 {limit:.0}°，能走")
        } else {
            format!("within {limit:.0} deg, walkable")
        }
    } else if cjk {
        format!("超过 {limit:.0}°，走不上去")
    } else {
        format!("over {limit:.0} deg, cannot be walked up")
    };
    if cjk {
        format!("坡度 {degrees:.1}°（{verdict}）")
    } else {
        format!("slope {degrees:.1} deg ({verdict})")
    }
}

/// Top right: the selected face's class, source, slope and the picked point, and with a second
/// point, how the two lie to each other.
pub fn selection_text(cjk: bool, set: &CollisionSet, sel: &Selection) -> String {
    let picked = sel.current.and_then(|hit| {
        let face = set.faces.get(hit.face as usize)?;
        let source = set.sources.get(face.source as usize)?;
        Some((hit, face, source))
    });
    let Some((hit, face, source)) = picked else {
        return t(
            cjk,
            "点一下碰撞面：看它是哪一类、多陡\nShift + 点第二个点：量两点的距离",
            "Click a face for its class and slope\nShift + click a second point to measure",
        )
        .to_string();
    };
    let s = sep(cjk);
    let n = normal(&face.v);
    let confidence = match face.confidence {
        Confidence::Verified => t(cjk, "已核实", "verified"),
        Confidence::Inferred => t(cjk, "推断", "inferred"),
    };
    let mut lines = vec![
        if cjk {
            format!(
                "选中：{}（依据：{confidence}）",
                class_label(cjk, face.class)
            )
        } else {
            format!(
                "Selected: {} (rule: {confidence})",
                class_label(cjk, face.class)
            )
        },
        source_line(cjk, face, source),
        slope_line(cjk, n[2]),
        format!(
            "{} x {:.2}{s}y {:.2}{s}z {:.2}",
            t(cjk, "点", "point"),
            shown(hit.point[0], 2),
            shown(hit.point[1], 2),
            shown(hit.point[2], 2)
        ),
    ];
    if let Some(from) = sel.anchor {
        let m = measure(from.point, hit.point);
        lines.push(
            t(
                cjk,
                "从上一个点量到这一点（码）：",
                "From the point before to this one, in yards:",
            )
            .to_string(),
        );
        lines.push(if cjk {
            format!(
                "水平 {:.2}{s}高度差 {:+.2}{s}直线 {:.2}",
                m.horizontal,
                shown(m.rise, 2),
                m.straight
            )
        } else {
            format!(
                "flat {:.2}{s}rise {:+.2}{s}straight {:.2}",
                m.horizontal,
                shown(m.rise, 2),
                m.straight
            )
        });
    }
    lines.join("\n")
}

/// Bottom left: every key and what it does.
pub fn help_text(cjk: bool) -> String {
    let mut lines = vec![t(cjk, "按键", "Keys").to_string()];
    lines.extend(
        keys::ALL
            .iter()
            .map(|k| format!("{:<19}{}", k.keys, t(cjk, k.zh, k.en))),
    );
    lines.join("\n")
}

/// The camera the text is drawn by, above the world's and the faces-only one.
#[derive(Component)]
pub struct HudCamera;

/// Above every camera that draws the scene.
const HUD_CAMERA_ORDER: isize = 10;

/// The render layer of the text's camera: the world is on 0 and the faces-only view on 1.
const HUD_LAYER: usize = 2;

/// Which of the pieces of text an entity holds.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum HudText {
    Status,
    Selection,
    Help,
    Character,
}

/// The dark backing behind one of the pieces of text.
#[derive(Component, Clone, Copy)]
struct HudPanel(HudText);

/// Whether a piece of text and its backing are on screen: not with nothing to say, and the key
/// list only while it is asked for.
fn panel_shown(which: HudText, text: &str, help_shown: bool) -> bool {
    !text.is_empty() && (which != HudText::Help || help_shown)
}

/// What scene the text speaks of, and whether the key list is up.
#[derive(Resource)]
struct HudScene {
    map: u32,
    demo: bool,
    help_shown: bool,
}

/// The text on screen for `map`, or for the demo scene.
pub struct HudPlugin {
    pub map: u32,
    pub demo: bool,
}

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(HudScene {
            map: self.map,
            demo: self.demo,
            help_shown: true,
        })
        .init_resource::<LoadState>()
        .init_resource::<OverlayStyle>()
        .init_resource::<Selection>()
        .init_resource::<Markers>()
        .add_systems(Startup, spawn_hud)
        .add_systems(Update, update_hud);
    }
}

const TEXT_SIZE: f32 = 15.0;
const TEXT_COLOR: Color = Color::srgb(0.94, 0.94, 0.90);
const UNCALIBRATED_COLOR: Color = Color::srgb(1.0, 0.82, 0.30);
const EDGE: Val = Val::Px(10.0);

fn spawn_hud(mut commands: Commands, mut fonts: Option<ResMut<Assets<Font>>>) {
    let font = text::choose_font(fonts.as_deref_mut());

    // A camera of its own: the world's works in numbers that are not colours until the frame's
    // end, and is switched off in the faces-only view. Its picture is laid over what the
    // cameras before it left in the window.
    commands.spawn((
        HudCamera,
        Camera2d,
        Msaa::Off,
        IsDefaultUiCamera,
        // A layer nothing else is on: the selection's and the markers' lines are drawn for
        // every camera on theirs, and are no part of this picture.
        RenderLayers::layer(HUD_LAYER),
        Camera {
            order: HUD_CAMERA_ORDER,
            clear_color: ClearColorConfig::Custom(Color::NONE),
            // Drawn over transparent black, the text arrives with its colour already scaled by
            // its coverage.
            output_mode: CameraOutputMode::Write {
                blend_state: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                clear_color: ClearColorConfig::None,
            },
            msaa_writeback: MsaaWriteback::Off,
            ..default()
        },
    ));

    let panel = |which: HudText, place: Node| {
        (
            HudPanel(which),
            Node {
                position_type: PositionType::Absolute,
                padding: UiRect::all(Val::Px(8.0)),
                max_width: Val::Percent(47.0),
                ..place
            },
            BackgroundColor(Color::srgba(0.02, 0.02, 0.04, 0.85)),
            Visibility::Hidden,
        )
    };
    let words = |which: HudText| {
        (
            which,
            Text::new(""),
            TextFont {
                font: font.handle.clone(),
                font_size: TEXT_SIZE,
                ..default()
            },
            TextColor(TEXT_COLOR),
        )
    };
    let places = [
        (
            HudText::Status,
            Node {
                top: EDGE,
                left: EDGE,
                ..default()
            },
        ),
        (
            HudText::Selection,
            Node {
                top: EDGE,
                right: EDGE,
                ..default()
            },
        ),
        (
            HudText::Help,
            Node {
                bottom: EDGE,
                left: EDGE,
                ..default()
            },
        ),
        (
            HudText::Character,
            Node {
                bottom: EDGE,
                right: EDGE,
                ..default()
            },
        ),
    ];
    for (which, place) in places {
        commands.spawn(panel(which, place)).with_child(words(which));
    }

    commands.insert_resource(font);
}

#[allow(clippy::too_many_arguments)]
fn update_hud(
    keys: Res<ButtonInput<KeyCode>>,
    font: Option<Res<UiFont>>,
    state: Res<LoadState>,
    world: Option<Res<CollisionWorld>>,
    style: Res<OverlayStyle>,
    selection: Res<Selection>,
    markers: Res<Markers>,
    cam: Query<&Transform, With<ViewCam>>,
    mode: Res<Mode>,
    colliders: Res<Colliders>,
    character: Res<Character>,
    mut scene: ResMut<HudScene>,
    mut texts: Query<(&HudText, &mut Text, &mut TextColor)>,
    mut panels: Query<(&HudPanel, &mut Visibility)>,
) {
    let Some(font) = font else { return };
    let cjk = font.cjk;
    if keys.just_pressed(keys::HELP_KEY) {
        scene.help_shown = !scene.help_shown;
    }

    let set = world.as_ref().map(|w| &*w.0);
    let note = markers.message.as_ref();
    let model = HudModel {
        cjk,
        demo: scene.demo,
        map: scene.map,
        load: &state,
        stats: set.map(|s| &s.stats),
        part: set.and_then(|s| s.part.as_ref()),
        objects_of: set.and_then(|s| s.objects_of.as_deref()),
        style: &style,
        camera_wow: cam
            .single()
            .map(|at| bevy_to_wow(at.translation))
            .unwrap_or_default(),
        marks: markers.file.markers.len(),
        bookmarks: markers.file.bookmarks.len(),
        unsaved: markers.dirty,
        markers_message: note.map(|n| if cjk { n.zh.as_str() } else { n.en.as_str() }),
        help_shown: scene.help_shown,
    };
    let playing = *mode == Mode::Character;
    let body = &character.pilot.body;
    let character_model = CharacterModel {
        cjk,
        playing,
        colliders: *colliders,
        effects: &character.effects,
        moving: body.horiz_vel.length(),
        airborne: body.airborne,
        clipped: body.perched(),
        pos_wow: bevy_to_wow(body.pos),
        last_jump: character.recorder.last.as_ref(),
        saved: character.save.is_some(),
        message: character.message.as_ref().map(|n| n.pick(cjk)),
        file_notes: &character.file_notes,
    };
    let now = |which: HudText| match which {
        HudText::Status => status_text(&model),
        HudText::Selection => match set {
            Some(set) => selection_text(cjk, set, &selection),
            None => String::new(),
        },
        HudText::Help => help_text(cjk),
        HudText::Character => character_lines(&character_model).join("\n"),
    };
    for (which, mut text, mut color) in &mut texts {
        let now = now(*which);
        if text.0 != now {
            text.0 = now;
        }
        // The character's text is amber while one is out: what it shows is not yet to be
        // trusted as the game's own.
        let want = if *which == HudText::Character && playing {
            UNCALIBRATED_COLOR
        } else {
            TEXT_COLOR
        };
        if color.0 != want {
            color.0 = want;
        }
    }
    for (panel, mut visibility) in &mut panels {
        let want = if panel_shown(panel.0, &now(panel.0), scene.help_shown) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
}

#[cfg(test)]
mod tests {
    use bgjs_collision::{normal, slope_degrees, CollisionSet, Confidence, LoadStats, Part};

    use super::*;
    use crate::character::effects::{Effects, Note};
    use crate::character::practice::JumpStats;
    use crate::character::Colliders;
    use crate::keys;
    use crate::pick::{Hit, Selection};
    use crate::style::{ColorMode, Opacity};
    use crate::text::t;

    fn model<'a>(
        cjk: bool,
        load: &'a LoadState,
        stats: Option<&'a LoadStats>,
        style: &'a OverlayStyle,
    ) -> HudModel<'a> {
        HudModel {
            cjk,
            demo: false,
            map: 489,
            load,
            stats,
            style,
            camera_wow: [1227.0, 1457.26, 390.0],
            marks: 0,
            bookmarks: 0,
            part: None,
            objects_of: None,
            unsaved: false,
            markers_message: None,
            help_shown: true,
        }
    }

    #[test]
    fn no_data_text_says_how_to_fix() {
        let style = OverlayStyle::default();
        let s = status_text(&model(true, &LoadState::NoData, None, &style));
        assert!(s.contains("WOW_DATA") && s.contains("1.12.1"), "{s}");
        assert!(s.contains("BGJS_DEMO"), "{s}");
        let e = status_text(&model(false, &LoadState::NoData, None, &style));
        assert!(e.contains("WOW_DATA") && e.contains("1.12.1"), "{e}");
        assert!(e.is_ascii(), "{e}");
    }

    #[test]
    fn a_failed_load_gives_its_reason() {
        let style = OverlayStyle::default();
        let failed = LoadState::Failed("opening D:\\x: no archives".into());
        for cjk in [true, false] {
            let s = status_text(&model(cjk, &failed, None, &style));
            assert!(s.contains("no archives") && s.contains("WOW_DATA"), "{s}");
        }
    }

    #[test]
    fn missing_and_failed_models_show_as_counts() {
        let style = OverlayStyle::default();
        let stats = LoadStats {
            missing: vec!["a.m2".into(), "b.m2".into()],
            failed: vec!["c.wmo: short".into()],
            faces_by_class: [800, 24, 14, 8],
            wmo_unreachable: 37,
            ..Default::default()
        };
        let s = status_text(&model(true, &LoadState::Ready, Some(&stats), &style));
        assert!(s.contains("缺失 2") && s.contains("读不出 1"), "{s}");
        assert!(
            s.contains("800") && s.contains("空气墙 14") && s.contains("37"),
            "{s}"
        );
        let e = status_text(&model(false, &LoadState::Ready, Some(&stats), &style));
        assert!(e.contains("missing 2") && e.contains("unreadable 1"), "{e}");
        assert!(e.is_ascii(), "{e}");
        // A load with nothing wrong says so, in the same place.
        let clean = LoadStats::default();
        let s = status_text(&model(true, &LoadState::Ready, Some(&clean), &style));
        assert!(s.contains("缺失 0") && s.contains("读不出 0"), "{s}");
    }

    #[test]
    fn props_that_may_be_air_walls_unknown_to_us_are_counted() {
        let style = OverlayStyle::default();
        let stats = LoadStats {
            drawn_unread: vec!["a.m2: short".into(), "b.m2: short".into()],
            ..Default::default()
        };
        let s = status_text(&model(true, &LoadState::Ready, Some(&stats), &style));
        assert!(s.contains("不知道画不画的摆件 2（按看得见算）"), "{s}");
        let e = status_text(&model(false, &LoadState::Ready, Some(&stats), &style));
        assert!(
            e.contains("props that may draw nothing 2 (shown as visible)") && e.is_ascii(),
            "{e}"
        );
        let clean = LoadStats::default();
        let s = status_text(&model(true, &LoadState::Ready, Some(&clean), &style));
        assert!(!s.contains("画不画"), "{s}");
    }

    #[test]
    fn a_map_loaded_in_part_says_so_and_warns_outside_the_part() {
        let style = OverlayStyle::default();
        let stats = LoadStats::default();
        let part = Part {
            around: [1227.0, 1457.0],
            tiles: vec![benilla_formats::world_to_tile(1227.0, 1457.26)],
            map_tiles: 612,
        };
        for cjk in [true, false] {
            let whole = model(cjk, &LoadState::Ready, Some(&stats), &style);
            let inside = HudModel {
                part: Some(&part),
                ..model(cjk, &LoadState::Ready, Some(&stats), &style)
            };
            let outside = HudModel {
                camera_wow: [-0.2, 3000.4, 50.0],
                ..model(cjk, &LoadState::Ready, Some(&stats), &style)
            };
            let outside = HudModel {
                part: Some(&part),
                ..outside
            };
            let (said, warned) = if cjk {
                ("只载入了地图的一部分", "范围之外")
            } else {
                ("Only part of the map is loaded", "outside the loaded part")
            };
            let s = status_text(&inside);
            assert!(s.contains(said) && s.contains("1 / 612"), "{s}");
            assert!(s.contains("(1227, 1457)") && !s.contains(warned), "{s}");
            let s = status_text(&outside);
            assert!(s.contains(warned) && s.contains("BGJS_AT=0,3000"), "{s}");
            assert!(cjk || s.is_ascii(), "{s}");
            let s = status_text(&whole);
            assert!(!s.contains(said) && !s.contains(warned), "{s}");
        }
    }

    #[test]
    fn the_status_names_the_scene_and_the_camera() {
        let style = OverlayStyle::default();
        let stats = LoadStats::default();
        let m = model(true, &LoadState::Ready, Some(&stats), &style);
        let s = status_text(&m);
        assert!(
            s.contains("489") && s.contains("1227.0") && s.contains("1457.3"),
            "{s}"
        );
        let demo = HudModel { demo: true, ..m };
        assert!(status_text(&demo).contains("演示"));
        assert!(!status_text(&demo).contains("489"));
    }

    #[test]
    fn the_panel_says_whose_buildings_and_props_the_faces_are() {
        let style = OverlayStyle::default();
        let stats = LoadStats::default();
        // The archives' own: said, with how to have today's.
        let old = status_text(&model(true, &LoadState::Ready, Some(&stats), &style));
        assert!(old.contains("建筑和摆件：1.12.1 的"), "{old}");
        assert!(old.contains("BGJS_TODAY"), "{old}");

        let of = |cjk, stats| {
            status_text(&HudModel {
                objects_of: Some("wowf 1.2.3"),
                ..model(cjk, &LoadState::Ready, Some(stats), &style)
            })
        };
        let today = of(true, &stats);
        assert!(
            today.contains("建筑和摆件：现在的客户端（wowf 1.2.3）"),
            "{today}"
        );
        assert!(today.contains("地面：1.12.1 的，和现在的一样"), "{today}");
        assert!(!today.contains("BGJS_TODAY"), "{today}");

        // Ground that is not today's is counted, and so is what could not be held against it
        // or placed.
        let unlike = LoadStats {
            ground_unlike: 3,
            ground_unchecked: 2,
            placements_passed_over: 4,
            ..LoadStats::default()
        };
        let s = of(true, &unlike);
        assert!(
            s.contains("地面：1.12.1 的，有 3 个地块和现在的不一样"),
            "{s}"
        );
        assert!(s.contains("2 个地图块没法核对"), "{s}");
        assert!(s.contains("没摆上的 4"), "{s}");
        let e = of(false, &unlike);
        assert!(e.is_ascii(), "{e}");
        assert!(
            e.contains("today's client (wowf 1.2.3)") && e.contains("3 chunks"),
            "{e}"
        );
        assert!(e.contains("2 tiles") && e.contains("not placed 4"), "{e}");

        // The demo scene is nobody's.
        let demo = status_text(&HudModel {
            demo: true,
            ..model(true, &LoadState::Ready, Some(&stats), &style)
        });
        assert!(!demo.contains("1.12.1"), "{demo}");
    }

    #[test]
    fn a_coordinate_is_never_written_as_minus_nought() {
        let style = OverlayStyle::default();
        let m = HudModel {
            camera_wow: [-60.0, -0.04, 0.049],
            ..model(true, &LoadState::Waiting, None, &style)
        };
        let s = status_text(&m);
        assert!(
            s.contains("x -60.0") && s.contains("y 0.0") && s.contains("z 0.0"),
            "{s}"
        );

        let d = CollisionSet::demo();
        let at = |point| {
            Some(Hit {
                face: 0,
                point,
                distance: 1.0,
            })
        };
        let sel = Selection {
            anchor: at([1.0, -0.004, 2.0]),
            current: at([1.0, -0.001, 1.999]),
        };
        let s = selection_text(true, &d, &sel);
        assert!(s.contains("y 0.00") && s.contains("z 2.00"), "{s}");
        assert!(!s.contains("-0.00"), "{s}");
    }

    #[test]
    fn a_panel_with_nothing_to_say_is_not_shown() {
        assert!(panel_shown(HudText::Status, "x", false));
        assert!(!panel_shown(HudText::Selection, "", true));
        assert!(panel_shown(HudText::Selection, "x", false));
        // The key list is up only while asked for.
        assert!(panel_shown(HudText::Help, "x", true));
        assert!(!panel_shown(HudText::Help, "x", false));
    }

    #[test]
    fn the_overlay_line_follows_the_style() {
        let stats = LoadStats::default();
        let line = |style: &OverlayStyle| {
            status_text(&model(true, &LoadState::Ready, Some(&stats), style))
        };
        let d = OverlayStyle::default();
        assert!(
            line(&d).contains("50°") && line(&d).contains("按类别"),
            "{}",
            line(&d)
        );
        let slope = OverlayStyle {
            mode: ColorMode::Slope,
            slope_limit_deg: 47.0,
            ..d.clone()
        };
        assert!(line(&slope).contains("47°") && line(&slope).contains("按能否站立"));
        let solid = OverlayStyle {
            opacity: Opacity::Solid,
            ..d.clone()
        };
        assert!(line(&solid).contains("只看碰撞面"));
        let off = OverlayStyle {
            on: false,
            ..d.clone()
        };
        assert!(line(&off).contains("F2"), "{}", line(&off));
        // A class switched off is named, or its absence looks like the map's.
        let no_air = OverlayStyle {
            show: [true, true, false, true],
            ..d
        };
        assert!(line(&no_air).contains("F7"), "{}", line(&no_air));
    }

    #[test]
    fn markers_show_their_count_and_whether_they_are_saved() {
        let style = OverlayStyle::default();
        let stats = LoadStats::default();
        let m = HudModel {
            marks: 3,
            bookmarks: 2,
            unsaved: true,
            markers_message: Some("标记了“点 3”"),
            ..model(true, &LoadState::Ready, Some(&stats), &style)
        };
        let s = status_text(&m);
        assert!(
            s.contains("标记 3") && s.contains("镜头 2") && s.contains("F11"),
            "{s}"
        );
        assert!(s.contains("标记了“点 3”"));
        let saved = HudModel {
            unsaved: false,
            markers_message: None,
            ..m
        };
        assert!(!status_text(&saved).contains("F11"));
    }

    #[test]
    fn the_help_is_pointed_to_when_it_is_hidden() {
        let style = OverlayStyle::default();
        let m = model(true, &LoadState::NoData, None, &style);
        assert!(!status_text(&m).contains("F1 "));
        let hidden = HudModel {
            help_shown: false,
            ..m
        };
        assert!(status_text(&hidden).contains("F1 "));
    }

    #[test]
    fn english_status_is_plain_ascii_in_every_state() {
        let stats = LoadStats::default();
        let styles = [
            OverlayStyle::default(),
            OverlayStyle {
                on: false,
                mode: ColorMode::Slope,
                opacity: Opacity::Solid,
                only_invisible: true,
                highlight_inferred: true,
                show: [false; 4],
                ..Default::default()
            },
        ];
        for load in [
            LoadState::Waiting,
            LoadState::NoData,
            LoadState::Loading,
            LoadState::Ready,
            LoadState::Failed("why".into()),
        ] {
            for style in &styles {
                for demo in [false, true] {
                    let m = HudModel {
                        demo,
                        unsaved: true,
                        help_shown: false,
                        ..model(false, &load, Some(&stats), style)
                    };
                    let e = status_text(&m);
                    assert!(e.is_ascii(), "{load:?}: {e}");
                }
            }
        }
    }

    /// A point on the demo scene's 60° ramp.
    fn on_the_steep_ramp(d: &CollisionSet) -> Hit {
        let (i, face) = d
            .faces
            .iter()
            .enumerate()
            .find(|(_, f)| (slope_degrees(normal(&f.v)[2]) - 60.0).abs() < 0.01)
            .expect("the demo has a 60° ramp");
        Hit {
            face: i as u32,
            point: face.v[0],
            distance: 1.0,
        }
    }

    #[test]
    fn a_selected_face_reads_out_its_class_slope_and_source() {
        let d = CollisionSet::demo();
        let sel = Selection {
            current: Some(on_the_steep_ramp(&d)),
            anchor: None,
        };
        let s = selection_text(true, &d, &sel);
        assert!(s.contains("60.0°"), "{s}");
        assert!(s.contains("看得见的面") && s.contains("已核实"), "{s}");
        assert!(s.contains("demo\\ramps.wmo"), "{s}");
        let e = selection_text(false, &d, &sel);
        assert!(
            e.contains("60.0") && e.contains("visible") && e.contains("verified"),
            "{e}"
        );
        assert!(e.is_ascii(), "{e}");

        // A face whose rule is a reading, not a finding, says so.
        let (i, face) = d
            .faces
            .iter()
            .enumerate()
            .find(|(_, f)| f.confidence == Confidence::Inferred)
            .expect("the demo has inferred faces");
        let sel = Selection {
            current: Some(Hit {
                face: i as u32,
                point: face.v[0],
                distance: 1.0,
            }),
            anchor: None,
        };
        assert!(selection_text(true, &d, &sel).contains("推断"));
        assert!(selection_text(false, &d, &sel).contains("inferred"));
    }

    #[test]
    fn two_points_read_out_the_three_distances() {
        let d = CollisionSet::demo();
        let at = |point| {
            Some(Hit {
                face: 0,
                point,
                distance: 1.0,
            })
        };
        let up = Selection {
            anchor: at([0.0, 0.0, 1.0]),
            current: at([3.0, 4.0, 13.0]),
        };
        for cjk in [true, false] {
            let s = selection_text(cjk, &d, &up);
            assert!(
                s.contains("5.00") && s.contains("+12.00") && s.contains("13.00"),
                "{s}"
            );
        }
        let down = Selection {
            anchor: at([3.0, 4.0, 13.0]),
            current: at([0.0, 0.0, 1.0]),
        };
        assert!(selection_text(true, &d, &down).contains("-12.00"));
        assert!(selection_text(false, &d, &down).is_ascii());
    }

    #[test]
    fn with_nothing_selected_it_says_how_to_select() {
        let d = CollisionSet::demo();
        let none = selection_text(true, &d, &Selection::default());
        assert!(none.contains("Shift"), "{none}");
        assert!(selection_text(false, &d, &Selection::default()).is_ascii());
        // A selection left over from a set since replaced reads as none.
        let stale = Selection {
            current: Some(Hit {
                face: u32::MAX,
                point: [0.0; 3],
                distance: 1.0,
            }),
            anchor: None,
        };
        assert_eq!(selection_text(true, &d, &stale), none);
    }

    fn playing<'a>(cjk: bool, effects: &'a Effects) -> CharacterModel<'a> {
        CharacterModel {
            cjk,
            playing: true,
            colliders: Colliders::Ready,
            effects,
            moving: 0.0,
            airborne: false,
            clipped: false,
            pos_wow: [1.0, -2.0, 3.0],
            last_jump: None,
            saved: false,
            message: None,
            file_notes: &[],
        }
    }

    #[test]
    fn the_character_panel_says_uncalibrated_first() {
        let effects = Effects::defaults();
        let zh = character_lines(&playing(true, &effects));
        assert!(
            zh[0].contains("角色模式") && zh[0].contains("未校准") && zh[0].contains("1.12.1"),
            "{}",
            zh[0]
        );
        let en = character_lines(&playing(false, &effects));
        assert!(en[0].contains("UNCALIBRATED"), "{}", en[0]);
        assert!(en.iter().all(|l| l.is_ascii()), "{en:?}");
    }

    #[test]
    fn an_effect_shows_its_number_and_its_time_left() {
        let mut effects = Effects::defaults();
        let off = character_lines(&playing(true, &effects)).join("\n");
        assert!(off.contains("1 火箭靴 +70%"), "{off}");
        assert!(off.contains("2 降落伞披风 缓落"), "{off}");
        assert!(!off.contains("开着"), "{off}");
        assert!(off.contains("跑速 7.00 码/秒"), "{off}");

        effects.press(1);
        effects.tick(1.5);
        effects.press(3);
        effects.nudge_manual(-5.0);
        let on = character_lines(&playing(true, &effects)).join("\n");
        assert!(on.contains("1 火箭靴 +70% · 开着，剩 18.5 秒"), "{on}");
        assert!(on.contains("3 旅行形态 +40% · 开着"), "{on}");
        assert!(!on.contains("旅行形态 +40% · 开着，剩"), "{on}");
        // What the speed is made of: the larger gain alone, and the hand-set percent on top.
        assert!(on.contains("跑速 11.31 码/秒"), "{on}");
        assert!(
            on.contains("7.00 × 162%") && on.contains("手动 -5%"),
            "{on}"
        );
        let en = character_lines(&playing(false, &effects));
        assert!(en.iter().all(|l| l.is_ascii()), "{en:?}");
        assert!(en
            .join("\n")
            .contains("1 Rocket Boots +70% - on, 18.5 s left"));
    }

    #[test]
    fn the_state_says_standing_in_the_air_or_falling_slowly() {
        let mut effects = Effects::defaults();
        let mut m = playing(true, &effects);
        assert!(character_lines(&m).join("\n").contains("站在地上"));
        m.airborne = true;
        m.moving = 11.9;
        let air = character_lines(&m).join("\n");
        assert!(air.contains("腾空") && !air.contains("缓落中"), "{air}");
        assert!(air.contains("现在 11.90 码/秒"), "{air}");
        assert!(air.contains("x 1.0") && air.contains("y -2.0") && air.contains("z 3.0"));
        effects.press(2);
        let mut m = playing(true, &effects);
        m.airborne = true;
        assert!(character_lines(&m).join("\n").contains("腾空（缓落中）"));
    }

    #[test]
    fn a_body_stuck_on_a_steep_face_is_said_to_be_so_by_a_guessed_rule() {
        let effects = Effects::defaults();
        let mut m = playing(true, &effects);
        m.clipped = true;
        let zh = character_lines(&m).join("\n");
        assert!(zh.contains("卡在陡面上（卡墙是推测的规则）"), "{zh}");
        assert!(!zh.contains("站在地上"), "{zh}");
        let mut m = playing(false, &effects);
        m.clipped = true;
        let en = character_lines(&m).join("\n");
        assert!(
            en.contains("stuck on a steep face (the pixel clip, a guessed rule)"),
            "{en}"
        );
    }

    #[test]
    fn the_last_jump_is_read_out() {
        let effects = Effects::defaults();
        let jump = JumpStats {
            rise: 1.64,
            drop: 0.5,
            across: 10.12,
            seconds: 0.85,
            take_off_speed: 11.9,
            from: Vec3::ZERO,
            to: Vec3::ZERO,
        };
        let mut m = playing(true, &effects);
        assert!(character_lines(&m).join("\n").contains("还没跳过"));
        m.last_jump = Some(&jump);
        let lines = character_lines(&m).join("\n");
        for part in [
            "升 1.64",
            "落点低 0.50",
            "水平 10.12 码",
            "滞空 0.85 秒",
            "起跳速度 11.90 码/秒",
        ] {
            assert!(lines.contains(part), "{part}: {lines}");
        }
        // A landing above the take-off is said that way round.
        let up = JumpStats { drop: -1.5, ..jump };
        m.last_jump = Some(&up);
        assert!(character_lines(&m).join("\n").contains("落点高 1.50"));
    }

    #[test]
    fn the_saved_spot_and_what_the_last_key_did_are_shown() {
        let effects = Effects::defaults();
        let mut m = playing(true, &effects);
        assert!(character_lines(&m).join("\n").contains("存点：没有"));
        m.saved = true;
        m.message = Some("回到存点");
        let notes = [Note {
            zh: "effects.toml 第 3 行读不懂".into(),
            en: "effects.toml: line 3 cannot be read".into(),
        }];
        m.file_notes = &notes;
        let lines = character_lines(&m);
        let all = lines.join("\n");
        assert!(all.contains("存点：有"), "{all}");
        assert!(lines.contains(&"回到存点".to_string()), "{all}");
        assert!(all.contains("第 3 行读不懂"), "{all}");
    }

    #[test]
    fn fly_mode_says_how_to_drop_a_character_and_waits_for_the_colliders() {
        let effects = Effects::defaults();
        let mut m = playing(true, &effects);
        m.playing = false;
        let ready = character_lines(&m);
        assert_eq!(ready.len(), 1, "{ready:?}");
        assert!(ready[0].contains("Enter") && ready[0].contains("放下角色"));
        assert!(!ready[0].contains("未校准"));
        m.colliders = Colliders::Building;
        assert!(character_lines(&m)[0].contains("正在准备角色用的碰撞体"));
        m.colliders = Colliders::None;
        assert!(character_lines(&m).is_empty());
        // A key that could not do its work still says why.
        m.message = Some("角色用的碰撞体还没准备好");
        assert_eq!(character_lines(&m), ["角色用的碰撞体还没准备好"]);
        m.playing = false;
        m.cjk = false;
        m.message = None;
        m.colliders = Colliders::Ready;
        assert!(character_lines(&m).iter().all(|l| l.is_ascii()));
    }

    #[test]
    fn every_key_in_keys_rs_is_in_the_help() {
        for cjk in [true, false] {
            let help = help_text(cjk);
            for k in keys::ALL {
                assert!(help.contains(k.keys), "{}", k.keys);
                assert!(help.contains(t(cjk, k.zh, k.en)), "{}", k.keys);
            }
        }
        assert!(help_text(false).is_ascii());
        // The key that shows the help is itself in it.
        assert!(keys::ALL.iter().any(|k| k.keys == "F1"));
    }
}
