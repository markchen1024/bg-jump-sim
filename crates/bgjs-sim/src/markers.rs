//! Marked points and saved camera positions, kept in a TOML file one can edit by hand.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use bevy::prelude::*;
use serde::{Deserialize, Serialize, Serializer};

use benilla_assets::coords::{bevy_to_wow, wow_to_bevy};
use bgjs_collision::{normal, CollisionSet, FaceClass};

use crate::camera::{ViewCam, PITCH_LIMIT};
use crate::keys::{self, MarkerAction};
use crate::load::CollisionWorld;
use crate::pick::{Hit, Selection};

/// The one layout of the file this program reads and writes.
pub const MARKER_FILE_VERSION: u32 = 1;

/// The furthest from the origin a position in the file may lie, in yards: several times past
/// the edge of the largest map, and near enough for a camera sent there to still work.
const FURTHEST: f32 = 100_000.0;

/// How tall a marker stands, in yards.
const MARKER_HEIGHT: f32 = 2.0;

const HEADER: &str = "\
# bg-jump-sim: marked points and saved camera positions for one map.
# Positions are in the game's world yards: x north, y west, z up; yaw and pitch in radians.
# Edit freely, the names above all. F12 in the program reads this file again.
";

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct MarkerFile {
    pub version: u32,
    /// The `Map.dbc` id the positions belong to.
    pub map: u32,
    #[serde(default)]
    pub markers: Vec<Marker>,
    #[serde(default)]
    pub bookmarks: Vec<Bookmark>,
}

impl Default for MarkerFile {
    fn default() -> Self {
        MarkerFile {
            version: MARKER_FILE_VERSION,
            map: 0,
            markers: Vec::new(),
            bookmarks: Vec::new(),
        }
    }
}

/// A point marked on a face.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Marker {
    #[serde(default)]
    pub name: String,
    /// WoW world yards.
    #[serde(serialize_with = "tidy3")]
    pub pos: [f32; 3],
    /// The marked face's normal.
    #[serde(default = "straight_up", serialize_with = "tidy3")]
    pub normal: [f32; 3],
    /// `ground`, `visible`, `invisible` or `fence`.
    #[serde(default)]
    pub class: String,
    /// The model the face belongs to, or `terrain`.
    #[serde(default)]
    pub source: String,
}

/// A camera position to come back to.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Bookmark {
    #[serde(default)]
    pub name: String,
    /// WoW world yards.
    #[serde(serialize_with = "tidy3")]
    pub pos: [f32; 3],
    /// Radians; nought looks north.
    #[serde(default, serialize_with = "tidy1")]
    pub yaw: f32,
    /// Radians; nought looks level, negative down.
    #[serde(default, serialize_with = "tidy1")]
    pub pitch: f32,
}

fn straight_up() -> [f32; 3] {
    [0.0, 0.0, 1.0]
}

/// A number as one would type it: the shortest decimal that reads back as the same `f32`. The
/// file's writer knows only `f64`, and would spell out the one nearest in all its digits.
fn tidy(v: f32) -> f64 {
    v.to_string().parse().unwrap_or(f64::from(v))
}

fn tidy1<S: Serializer>(v: &f32, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_f64(tidy(*v))
}

fn tidy3<S: Serializer>(v: &[f32; 3], s: S) -> Result<S::Ok, S::Error> {
    v.map(tidy).serialize(s)
}

/// Rounds to `per_unit` steps a unit, and never to minus nought.
fn rounded(v: f32, per_unit: f32) -> f32 {
    (v * per_unit).round() / per_unit + 0.0
}

fn within_reach(p: &[f32; 3]) -> bool {
    p.iter().all(|c| c.is_finite() && c.abs() <= FURTHEST)
}

/// Reads a marker file's text for the map being shown. A file of another version, for another
/// map, or with a number in it that is none, is refused whole.
pub fn parse(text: &str, map: u32) -> Result<MarkerFile> {
    let table: toml::Table = text.parse().map_err(|e: toml::de::Error| {
        let line = e
            .span()
            .map(|span| text[..span.start.min(text.len())].matches('\n').count() + 1);
        match line {
            Some(line) => anyhow!("line {line}: {}", e.message()),
            None => anyhow!("{}", e.message()),
        }
    })?;
    // The version first: a later layout need not even have the fields of this one.
    match table.get("version").and_then(toml::Value::as_integer) {
        Some(v) if v == i64::from(MARKER_FILE_VERSION) => {}
        Some(v) => bail!(
            "it is version {v} of the marker file, and this program reads version \
             {MARKER_FILE_VERSION}"
        ),
        None => bail!("it names no `version`, so it is no marker file"),
    }
    let file: MarkerFile = table.try_into().map_err(|e| anyhow!("{}", e.message()))?;
    if file.map != map {
        bail!("it is for map {}, and the map shown is {map}", file.map);
    }
    for m in &file.markers {
        if !within_reach(&m.pos) || !m.normal.iter().all(|c| c.is_finite()) {
            bail!(
                "marker `{}` has a number that is none, or lies off the map",
                m.name
            );
        }
    }
    for b in &file.bookmarks {
        if !within_reach(&b.pos) || !b.yaw.is_finite() || !b.pitch.is_finite() {
            bail!(
                "bookmark `{}` has a number that is none, or lies off the map",
                b.name
            );
        }
    }
    Ok(file)
}

fn try_text(file: &MarkerFile) -> Result<String> {
    Ok(format!("{HEADER}\n{}", toml::to_string(file)?))
}

/// The file's text, with a few lines on top saying what it is.
pub fn to_text(file: &MarkerFile) -> String {
    try_text(file).unwrap_or_else(|e| format!("# This marker file could not be written: {e}\n"))
}

/// The folder the simulator keeps its own files in: `bgjs` in the project folder, or beside
/// the program when it runs from no source tree.
fn folder() -> PathBuf {
    benilla_formats::project_folder()
        .map(Path::to_path_buf)
        .or_else(|| Some(std::env::current_exe().ok()?.parent()?.to_path_buf()))
        .unwrap_or_default()
        .join("bgjs")
}

/// Where a map's markers are kept.
pub fn path_for(map: u32) -> PathBuf {
    folder().join(format!("markers-{map}.toml"))
}

/// Where the demo scene's markers are kept, apart from those of any real map.
pub fn demo_path() -> PathBuf {
    folder().join("markers-demo.toml")
}

/// Writes the file whole or not at all: to a temporary file beside it, which then takes its
/// place.
pub fn save(path: &Path, file: &MarkerFile) -> Result<()> {
    let text = try_text(file)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()))?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text).with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, path)
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
        .with_context(|| format!("putting {} in place", path.display()))
}

/// Gives a file this program could not read another name beside it, the first free of
/// `<name>.unread-<n>.toml`, so that a save does not write over what someone typed.
fn set_aside(path: &Path) -> Result<PathBuf> {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    for n in 1..10_000 {
        let aside = path.with_file_name(format!("{stem}.unread-{n}.toml"));
        if !aside.exists() {
            std::fs::rename(path, &aside)
                .with_context(|| format!("renaming {} out of the way", path.display()))?;
            return Ok(aside);
        }
    }
    bail!("there is no free name left beside {}", path.display())
}

/// `<prefix> <n>`, with `n` one past the highest such number among the names taken.
pub fn next_name(prefix: &str, taken: &[&str]) -> String {
    let highest = taken
        .iter()
        .filter_map(|name| {
            name.strip_prefix(prefix)?
                .strip_prefix(' ')?
                .parse::<u32>()
                .ok()
        })
        .max()
        .unwrap_or(0);
    format!("{prefix} {}", highest.saturating_add(1))
}

/// A class as the file spells it.
pub fn class_name(class: FaceClass) -> &'static str {
    match class {
        FaceClass::Ground => "ground",
        FaceClass::Visible => "visible",
        FaceClass::Invisible => "invisible",
        FaceClass::Fence => "fence",
    }
}

/// A marker on the picked point, recording the face it lies on. `None` when the set has no such
/// face, as with a point picked in a set since replaced.
pub fn marker_at(set: &CollisionSet, hit: &Hit, name: String) -> Option<Marker> {
    let face = set.faces.get(hit.face as usize)?;
    let source = set.sources.get(face.source as usize)?;
    Some(Marker {
        name,
        pos: hit.point.map(|c| rounded(c, 1000.0)),
        normal: normal(&face.v).map(|c| rounded(c, 10_000.0)),
        class: class_name(face.class).to_string(),
        source: if source.model.is_empty() {
            "terrain".to_string()
        } else {
            source.model.clone()
        },
    })
}

/// Where a bookmark puts the camera: its place in Bevy's space, its yaw and its pitch.
pub fn camera_of(bookmark: &Bookmark) -> (Vec3, f32, f32) {
    (
        wow_to_bevy(bookmark.pos),
        bookmark.yaw,
        bookmark.pitch.clamp(-PITCH_LIMIT, PITCH_LIMIT),
    )
}

/// The bookmark after or before the current one, going round; with none current, the first or
/// the last.
pub fn step_bookmark(current: Option<usize>, len: usize, forward: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    Some(match (current.filter(|&i| i < len), forward) {
        (None, true) => 0,
        (None, false) => len - 1,
        (Some(i), true) => (i + 1) % len,
        (Some(i), false) => (i + len - 1) % len,
    })
}

/// Something to tell the person at the screen, in both languages the screen can speak.
#[derive(Clone, PartialEq, Debug)]
pub struct Note {
    pub zh: String,
    pub en: String,
}

fn note(zh: impl Into<String>, en: impl Into<String>) -> Option<Note> {
    Some(Note {
        zh: zh.into(),
        en: en.into(),
    })
}

/// The markers and bookmarks in memory, and how they stand to the file on disk.
#[derive(Resource, Default, Debug)]
pub struct Markers {
    pub file: MarkerFile,
    /// There are changes here that the file on disk does not have.
    pub dirty: bool,
    /// What the last thing done came to.
    pub message: Option<Note>,
    /// The file on disk is one this program could not read. A save gives it another name
    /// first.
    pub disk_unread: bool,
    /// The bookmark the camera was last sent to.
    pub at_bookmark: Option<usize>,
    /// A reread was asked for over unsaved changes, and waits to be asked for again.
    reload_asked: bool,
}

impl Markers {
    pub fn for_map(map: u32) -> Self {
        Markers {
            file: MarkerFile { map, ..default() },
            ..default()
        }
    }

    /// Takes a file's text in place of what is in memory. Text that cannot be read as this
    /// map's markers changes nothing but the message.
    pub fn reload_from(&mut self, text: &str, map: u32) {
        self.reload_asked = false;
        match parse(text, map) {
            Ok(file) => {
                let (m, b) = (file.markers.len(), file.bookmarks.len());
                self.file = file;
                self.dirty = false;
                self.disk_unread = false;
                self.at_bookmark = None;
                self.message = note(
                    format!("读入 {m} 个标记、{b} 个镜头"),
                    format!("read {m} markers and {b} bookmarks"),
                );
            }
            Err(e) => {
                self.disk_unread = true;
                self.message = note(
                    format!("标记文件读不了，内存里的没动：{e:#}"),
                    format!("the marker file could not be read, and nothing was changed: {e:#}"),
                );
            }
        }
    }

    /// Reads the file at `path` in place of what is in memory.
    pub fn load(&mut self, path: &Path) {
        match std::fs::read_to_string(path) {
            Ok(text) => self.reload_from(&text, self.file.map),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.reload_asked = false;
                self.message = note(
                    format!("还没有标记文件（F11 保存后才有）：{}", path.display()),
                    format!(
                        "there is no marker file yet (F11 writes one): {}",
                        path.display()
                    ),
                );
            }
            Err(e) => {
                self.reload_asked = false;
                self.disk_unread = true;
                self.message = note(
                    format!("标记文件读不了，内存里的没动：{e}"),
                    format!("the marker file could not be read, and nothing was changed: {e}"),
                );
            }
        }
    }

    /// Writes what is in memory to `path`. A file there that could not be read is kept under
    /// another name.
    pub fn store(&mut self, path: &Path) {
        self.reload_asked = false;
        let aside = if self.disk_unread && path.exists() {
            match set_aside(path) {
                Ok(aside) => Some(aside),
                Err(e) => {
                    self.message = note(format!("没保存：{e:#}"), format!("not saved: {e:#}"));
                    return;
                }
            }
        } else {
            None
        };
        match save(path, &self.file) {
            Ok(()) => {
                self.dirty = false;
                self.disk_unread = false;
                self.message = match aside {
                    None => note(
                        format!("已保存：{}", path.display()),
                        format!("saved: {}", path.display()),
                    ),
                    Some(aside) => note(
                        format!(
                            "已保存：{}；原来读不了的文件改名为 {}",
                            path.display(),
                            aside.display()
                        ),
                        format!(
                            "saved: {}; the file that could not be read is now {}",
                            path.display(),
                            aside.display()
                        ),
                    ),
                };
            }
            Err(e) => {
                self.message = note(format!("没保存：{e:#}"), format!("not saved: {e:#}"));
            }
        }
    }

    /// Whether the file may be read again now. Over unsaved changes it asks first, and says
    /// yes when asked a second time running.
    pub fn may_reload(&mut self) -> bool {
        if !self.dirty || self.reload_asked {
            self.reload_asked = false;
            return true;
        }
        self.reload_asked = true;
        self.message = note(
            "有没保存的改动：再按一次 F12 丢掉它们、重读文件，或先按 F11 保存",
            "there are unsaved changes: F12 again drops them and rereads the file, F11 saves \
             them first",
        );
        false
    }

    /// Marks the selected point.
    pub fn add_marker(&mut self, set: &CollisionSet, selection: &Selection) {
        self.reload_asked = false;
        let Some(hit) = selection.current else {
            self.message = note(
                "先点选一个碰撞面，再按 M 做标记",
                "click a face first, then M marks the point",
            );
            return;
        };
        let taken: Vec<&str> = self.file.markers.iter().map(|m| m.name.as_str()).collect();
        let name = next_name("点", &taken);
        let Some(marker) = marker_at(set, &hit, name) else {
            self.message = note(
                "选中的面已经不在了，重新点选一个",
                "the selected face is gone; click one again",
            );
            return;
        };
        self.message = note(
            format!("标记了“{}”（F11 保存）", marker.name),
            format!("marked \"{}\" (F11 saves)", marker.name),
        );
        self.file.markers.push(marker);
        self.dirty = true;
    }

    /// Saves a camera, given by its place in Bevy's space, its yaw and its pitch.
    pub fn add_bookmark(&mut self, at: Vec3, yaw: f32, pitch: f32) {
        self.reload_asked = false;
        let taken: Vec<&str> = self
            .file
            .bookmarks
            .iter()
            .map(|b| b.name.as_str())
            .collect();
        let name = next_name("镜头", &taken);
        self.message = note(
            format!("存了“{name}”（F11 保存）"),
            format!("kept \"{name}\" (F11 saves)"),
        );
        self.file.bookmarks.push(Bookmark {
            name,
            pos: bevy_to_wow(at).map(|c| rounded(c, 1000.0)),
            yaw: rounded(yaw, 10_000.0),
            pitch: rounded(pitch, 10_000.0),
        });
        self.dirty = true;
    }

    /// The next or the previous bookmark, for the camera to go to.
    pub fn step(&mut self, forward: bool) -> Option<Bookmark> {
        self.reload_asked = false;
        let len = self.file.bookmarks.len();
        let Some(i) = step_bookmark(self.at_bookmark, len, forward) else {
            self.message = note(
                "还没有镜头书签，按 B 存一个",
                "there are no bookmarks yet; B keeps the camera as one",
            );
            return None;
        };
        self.at_bookmark = Some(i);
        let bookmark = self.file.bookmarks[i].clone();
        self.message = note(
            format!("镜头 {}/{len}：{}", i + 1, bookmark.name),
            format!("bookmark {}/{len}: {}", i + 1, bookmark.name),
        );
        Some(bookmark)
    }
}

/// Where this run keeps its markers.
#[derive(Resource, Debug)]
pub struct MarkerPath(pub PathBuf);

/// Markers and bookmarks for `map`, or for the demo scene, read at startup when their file is
/// there. `BGJS_MARKERS=<file>` names another file than the usual one.
pub struct MarkersPlugin {
    pub map: u32,
    pub demo: bool,
}

impl Plugin for MarkersPlugin {
    fn build(&self, app: &mut App) {
        let path = match std::env::var_os("BGJS_MARKERS") {
            Some(path) if !path.is_empty() => PathBuf::from(path),
            _ if self.demo => demo_path(),
            _ => path_for(self.map),
        };
        let mut markers = Markers::for_map(self.map);
        if path.exists() {
            markers.load(&path);
        }
        app.insert_resource(markers)
            .insert_resource(MarkerPath(path))
            .init_resource::<Selection>()
            .add_systems(Update, (marker_keys, draw_markers).chain());
    }
}

fn marker_keys(
    keys: Res<ButtonInput<KeyCode>>,
    path: Res<MarkerPath>,
    selection: Res<Selection>,
    world: Option<Res<CollisionWorld>>,
    mut markers: ResMut<Markers>,
    mut cam: Query<(&mut Transform, &mut ViewCam)>,
) {
    for action in keys
        .get_just_pressed()
        .filter_map(|k| keys::marker_action(*k))
    {
        match action {
            MarkerAction::AddMarker => match &world {
                Some(world) => markers.add_marker(&world.0, &selection),
                None => {
                    markers.message = note(
                        "碰撞面还没载入，没有可标记的点",
                        "no collision faces are loaded yet, so there is no point to mark",
                    );
                }
            },
            MarkerAction::AddBookmark => {
                if let Ok((at, cam)) = cam.single() {
                    markers.add_bookmark(at.translation, cam.yaw, cam.pitch);
                }
            }
            MarkerAction::NextBookmark | MarkerAction::PreviousBookmark => {
                let Some(bookmark) = markers.step(action == MarkerAction::NextBookmark) else {
                    continue;
                };
                if let Ok((mut at, mut cam)) = cam.single_mut() {
                    let (place, yaw, pitch) = camera_of(&bookmark);
                    at.translation = place;
                    cam.yaw = yaw;
                    cam.pitch = pitch;
                }
            }
            MarkerAction::Save => markers.store(&path.0),
            MarkerAction::Reload => {
                if markers.may_reload() {
                    markers.load(&path.0);
                }
            }
        }
    }
}

/// Each marker as an upright line with a cross at its foot.
fn draw_markers(mut gizmos: Gizmos, markers: Res<Markers>) {
    let color = Color::linear_rgb(1.0, 0.2, 0.1);
    for marker in &markers.file.markers {
        let foot = wow_to_bevy(marker.pos);
        gizmos.line(foot, foot + Vec3::Y * MARKER_HEIGHT, color);
        gizmos.line(foot - Vec3::X * 0.5, foot + Vec3::X * 0.5, color);
        gizmos.line(foot - Vec3::Z * 0.5, foot + Vec3::Z * 0.5, color);
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use bevy::prelude::Vec3;
    use bgjs_collision::{CollisionSet, FaceClass};

    use super::*;
    use crate::pick::{pick, Hit, PickIndex, Selection};

    fn marker(name: &str) -> Marker {
        Marker {
            name: name.into(),
            pos: [1227.123, 1457.5, 330.1],
            normal: [0.0, 0.0, 1.0],
            class: "ground".into(),
            source: "terrain".into(),
        }
    }

    fn sample() -> MarkerFile {
        MarkerFile {
            version: MARKER_FILE_VERSION,
            map: 489,
            markers: vec![
                marker("点 1"),
                Marker {
                    name: "屋顶 \"东\"".into(),
                    pos: [-0.1, 2.0e-3, 16_000.25],
                    normal: [0.6, 0.0, 0.8],
                    class: "invisible".into(),
                    source: "world\\wmo\\x.wmo".into(),
                },
            ],
            bookmarks: vec![Bookmark {
                name: "镜头 1".into(),
                pos: [1.5, -2.25, 3.0],
                yaw: 0.1,
                pitch: -0.731_25,
            }],
        }
    }

    /// A new, empty folder of this test's own under the system's temporary folder.
    fn scratch_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bgjs-markers-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    fn names_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_file_survives_a_round_trip() {
        let f = sample();
        assert_eq!(parse(&to_text(&f), f.map).unwrap(), f);
        let empty = MarkerFile {
            map: 489,
            ..Default::default()
        };
        assert_eq!(parse(&to_text(&empty), 489).unwrap(), empty);
    }

    #[test]
    fn numbers_are_written_as_one_would_type_them() {
        let text = to_text(&sample());
        for (want, not) in [
            ("1227.123", "1227.1230"),
            ("330.1", "330.10"),
            ("-0.1", "-0.10"),
        ] {
            assert!(text.contains(want) && !text.contains(not), "{want}: {text}");
        }
    }

    #[test]
    fn a_wrong_version_or_map_is_refused() {
        let wrong_version = parse("version = 2\nmap = 489\n", 489).unwrap_err();
        assert!(wrong_version.to_string().contains("version"));
        let wrong_map = parse("version = 1\nmap = 30\n", 489).unwrap_err();
        assert!(wrong_map.to_string().contains("map"));
        // With neither it is no marker file at all.
        assert!(parse("", 489).is_err());
        assert!(parse("map = 489\n", 489)
            .unwrap_err()
            .to_string()
            .contains("version"));
    }

    #[test]
    fn a_hand_written_entry_needs_only_a_position() {
        let text = "version = 1\nmap = 489\n\n[[markers]]\npos = [1, 2, 3]\n\n\
                    [[bookmarks]]\nname = \"门口\"\npos = [4.5, 5, 6]\nsomething_else = true\n";
        let f = parse(text, 489).unwrap();
        assert_eq!(f.markers.len(), 1);
        assert_eq!(f.markers[0].pos, [1.0, 2.0, 3.0]);
        assert_eq!(f.markers[0].normal, [0.0, 0.0, 1.0]);
        assert_eq!(
            (f.markers[0].name.as_str(), f.markers[0].class.as_str()),
            ("", "")
        );
        assert_eq!(f.bookmarks[0].name, "门口");
        assert_eq!((f.bookmarks[0].yaw, f.bookmarks[0].pitch), (0.0, 0.0));
    }

    #[test]
    fn a_position_that_is_no_number_is_refused() {
        let head = "version = 1\nmap = 489\n";
        let marker = format!("{head}[[markers]]\nname = \"歪的\"\npos = [nan, 0.0, 0.0]\n");
        assert!(parse(&marker, 489)
            .unwrap_err()
            .to_string()
            .contains("歪的"));
        let normal = format!("{head}[[markers]]\npos = [0, 0, 0]\nnormal = [0, inf, 0]\n");
        assert!(parse(&normal, 489).is_err());
        let bookmark = format!("{head}[[bookmarks]]\npos = [0.0, 0.0, 0.0]\nyaw = -inf\n");
        assert!(parse(&bookmark, 489).is_err());
        let far = format!("{head}[[bookmarks]]\npos = [0.0, 1e30, 0.0]\n");
        assert!(parse(&far, 489).is_err());
    }

    #[test]
    fn bad_file_keeps_what_is_in_memory() {
        let mut m = Markers::for_map(489);
        m.file.markers.push(marker("点 1"));
        for bad in [
            "this is not toml [[[",
            "version = 7\nmap = 489\n",
            "version = 1\nmap = 30\n",
            "version = 1\nmap = 489\nmarkers = 5\n",
            "version = 1\nmap = 489\n[[markers]]\nname = \"no position\"\n",
        ] {
            m.message = None;
            m.reload_from(bad, 489);
            assert_eq!(m.file.markers, [marker("点 1")], "{bad}");
            assert!(m.message.is_some(), "{bad}");
            assert!(m.disk_unread, "{bad}");
        }
        // A good file takes its place.
        m.dirty = true;
        m.reload_from(&to_text(&sample()), 489);
        assert_eq!(m.file, sample());
        assert!(!m.dirty && !m.disk_unread);
    }

    #[test]
    fn names_count_past_the_ones_taken() {
        assert_eq!(next_name("点", &[]), "点 1");
        assert_eq!(next_name("点", &["点 1", "点 2", "屋顶"]), "点 3");
        // A gap is not filled: a name once given is not given to another point.
        assert_eq!(next_name("点", &["点 5", "点 2"]), "点 6");
        assert_eq!(next_name("点", &["点 x", "镜头 9", "点9", "点 -3"]), "点 1");
    }

    #[test]
    fn saving_goes_through_a_temp_file() {
        let dir = scratch_dir("save");
        // The folder is made when it is not there.
        let path = dir.join("bgjs").join("markers-489.toml");
        save(&path, &sample()).unwrap();
        assert_eq!(parse(&read(&path), 489).unwrap(), sample());
        // Over the file that is there, too.
        let mut fewer = sample();
        fewer.markers.pop();
        save(&path, &fewer).unwrap();
        assert_eq!(parse(&read(&path), 489).unwrap(), fewer);
        assert_eq!(names_in(path.parent().unwrap()), ["markers-489.toml"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_file_is_named_for_its_map() {
        let path = path_for(489);
        assert_eq!(path.file_name().unwrap(), "markers-489.toml");
        assert_eq!(path.parent().unwrap().file_name().unwrap(), "bgjs");
        assert_eq!(demo_path().file_name().unwrap(), "markers-demo.toml");
        assert_eq!(demo_path().parent(), path.parent());
    }

    #[test]
    fn a_file_that_could_not_be_read_is_set_aside_not_written_over() {
        let dir = scratch_dir("aside");
        let path = dir.join("markers-489.toml");
        let slip = "version = 1\nmap = 489\n[[markers]\nname = \"an afternoon's work\"\n";
        std::fs::write(&path, slip).unwrap();

        let mut m = Markers::for_map(489);
        m.load(&path);
        assert!(m.disk_unread && m.message.is_some());
        m.file.markers.push(marker("点 1"));
        m.dirty = true;
        m.store(&path);
        assert!(!m.dirty && !m.disk_unread);
        assert_eq!(parse(&read(&path), 489).unwrap().markers, [marker("点 1")]);
        assert_eq!(read(&dir.join("markers-489.unread-1.toml")), slip);

        // The next file that cannot be read does not take the first one's place.
        std::fs::write(&path, "second slip [[[").unwrap();
        m.load(&path);
        m.store(&path);
        assert_eq!(
            names_in(&dir),
            [
                "markers-489.toml",
                "markers-489.unread-1.toml",
                "markers-489.unread-2.toml"
            ]
        );
        assert_eq!(read(&dir.join("markers-489.unread-1.toml")), slip);
        // A file that was read is simply written over.
        m.load(&path);
        m.store(&path);
        assert_eq!(names_in(&dir).len(), 3);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reading_a_file_that_is_not_there_changes_nothing() {
        let dir = scratch_dir("absent");
        let mut m = Markers::for_map(489);
        m.file.markers.push(marker("点 1"));
        m.dirty = true;
        m.load(&dir.join("markers-489.toml"));
        assert_eq!(m.file.markers.len(), 1);
        assert!(m.dirty && !m.disk_unread && m.message.is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_failed_save_keeps_the_changes_unsaved() {
        let dir = scratch_dir("blocked");
        // A file where the folder should be.
        std::fs::write(dir.join("bgjs"), "in the way").unwrap();
        let mut m = Markers::for_map(489);
        m.file.markers.push(marker("点 1"));
        m.dirty = true;
        m.store(&dir.join("bgjs").join("markers-489.toml"));
        assert!(m.dirty && m.message.is_some());
        assert_eq!(read(&dir.join("bgjs")), "in the way");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rereading_over_unsaved_changes_takes_a_second_press() {
        let mut m = Markers::for_map(489);
        // With nothing to lose it is read at once.
        assert!(m.may_reload());
        m.add_bookmark(Vec3::ZERO, 0.0, 0.0);
        assert!(m.dirty);
        m.message = None;
        assert!(!m.may_reload());
        assert!(m.message.is_some());
        assert!(m.may_reload());
        // Anything done in between withdraws the question.
        assert!(!m.may_reload());
        m.add_bookmark(Vec3::ZERO, 0.0, 0.0);
        assert!(!m.may_reload());
    }

    #[test]
    fn a_marker_records_the_face_it_was_put_on() {
        let d = CollisionSet::demo();
        let index = PickIndex::new(&d);
        let ground = pick(&d, &index, &|_| true, [-15.0, 0.0, 50.0], [0.0, 0.0, -1.0]).unwrap();
        let m = marker_at(&d, &ground, "点 1".into()).unwrap();
        assert_eq!(
            (m.name.as_str(), m.class.as_str(), m.source.as_str()),
            ("点 1", "ground", "terrain")
        );
        assert_eq!(m.pos, [-15.0, 0.0, 0.0]);
        // Not minus nought, which would be written out as such.
        assert!(m.pos.iter().all(|c| c.is_sign_positive() || *c != 0.0));
        assert!((m.normal[2].abs() - 1.0).abs() < 1e-4);

        let air_wall = pick(
            &d,
            &index,
            &|f| f.class == FaceClass::Invisible,
            [0.0, 0.0, 2.0],
            [0.0, 1.0, 0.0],
        )
        .unwrap();
        let m = marker_at(&d, &air_wall, "x".into()).unwrap();
        assert_eq!(
            (m.class.as_str(), m.source.as_str()),
            ("invisible", "demo\\wall.wmo")
        );
        assert!((m.pos[1] - 16.0).abs() < 1e-3);

        // A hit left over from another set.
        let stale = Hit {
            face: u32::MAX,
            ..ground
        };
        assert!(marker_at(&d, &stale, "x".into()).is_none());
    }

    #[test]
    fn marking_wants_a_selected_point_and_names_the_marks_in_turn() {
        let d = CollisionSet::demo();
        let index = PickIndex::new(&d);
        let mut m = Markers::for_map(489);
        m.add_marker(&d, &Selection::default());
        assert!(m.file.markers.is_empty() && !m.dirty && m.message.is_some());

        let hit = pick(&d, &index, &|_| true, [-15.0, 0.0, 50.0], [0.0, 0.0, -1.0]);
        let selection = Selection {
            current: hit,
            anchor: None,
        };
        m.add_marker(&d, &selection);
        m.add_marker(&d, &selection);
        let names: Vec<&str> = m.file.markers.iter().map(|k| k.name.as_str()).collect();
        assert_eq!(names, ["点 1", "点 2"]);
        assert!(m.dirty);
    }

    #[test]
    fn a_bookmark_keeps_the_camera_in_world_yards() {
        let mut m = Markers::for_map(489);
        m.add_bookmark(Vec3::new(-1457.0, 330.0, -1227.0), 0.5, -0.25);
        m.add_bookmark(Vec3::ZERO, 0.0, 0.0);
        let b = m.file.bookmarks[0].clone();
        assert_eq!(
            (b.name.as_str(), b.pos, b.yaw, b.pitch),
            ("镜头 1", [1227.0, 1457.0, 330.0], 0.5, -0.25)
        );
        assert_eq!(m.file.bookmarks[1].name, "镜头 2");
        assert!(m.dirty);
        assert_eq!(
            camera_of(&b),
            (Vec3::new(-1457.0, 330.0, -1227.0), 0.5, -0.25)
        );
        // A pitch typed into the file is kept short of straight up.
        let steep = Bookmark { pitch: 9.0, ..b };
        assert_eq!(camera_of(&steep).2, crate::camera::PITCH_LIMIT);
    }

    #[test]
    fn bookmarks_are_stepped_through_in_a_ring() {
        assert_eq!(step_bookmark(None, 3, true), Some(0));
        assert_eq!(step_bookmark(None, 3, false), Some(2));
        assert_eq!(step_bookmark(Some(0), 3, true), Some(1));
        assert_eq!(step_bookmark(Some(2), 3, true), Some(0));
        assert_eq!(step_bookmark(Some(0), 3, false), Some(2));
        // A place in a list that has since become shorter.
        assert_eq!(step_bookmark(Some(7), 3, true), Some(0));
        assert_eq!(step_bookmark(Some(1), 0, true), None);

        let mut m = Markers::for_map(489);
        assert!(m.step(true).is_none() && m.message.is_some());
        m.add_bookmark(Vec3::X, 0.0, 0.0);
        m.add_bookmark(Vec3::Y, 0.0, 0.0);
        assert_eq!(m.step(true).unwrap().name, "镜头 1");
        assert_eq!(m.step(true).unwrap().name, "镜头 2");
        assert_eq!(m.step(true).unwrap().name, "镜头 1");
        assert_eq!(m.step(false).unwrap().name, "镜头 2");
    }
}
