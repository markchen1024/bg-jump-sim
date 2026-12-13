//! The jump tutorial on screen: the route of the jump spot one stands nearest to drawn in the
//! world, a word over each of its points, and beside them the steps and the reasons. A key
//! shows and hides all of it. Over the panel is a line on how forward and jump were last pressed
//! together ([`super::press`]).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;

use benilla_assets::coords::{bevy_to_wow, wow_to_bevy};
use benilla_world::schedule::WorldLive;
use benilla_world::view::WorldCamera;
use benilla_world::world_map::CurrentMap;

use super::explain::{arc, hops, panel, Page, PanelKeys};
use super::file::{read_for, Jump, JumpFile};
use super::press::{self, Presses};
use crate::character::{Character, Mode};
use crate::ingame::BannerCamera;
use crate::load::LoadInputs;
use crate::overlay::OverlayCamera;
use crate::text::{t, UiFont};

/// How far from a jump spot its route is still drawn and written about, in yards.
pub const IN_SIGHT: f32 = 150.0;

/// How far from a point its word is still written over it, in yards.
const WORDS_IN_SIGHT: f32 = 90.0;

/// The most words written over points at once.
const WORDS: usize = 24;

/// How often the jump file is looked at again for a change, in seconds.
const LOOK_AGAIN: f32 = 1.0;

/// The jump tutorial, for the viewer and for the full client alike.
pub struct JumpsPlugin {
    /// The folder `jumps-<map>.toml` is looked for in, unless `BGJS_JUMPS` names a file.
    pub dir: Option<PathBuf>,
    /// The key that shows and hides the tutorial, unless `BGJS_JUMP_KEYS` names another.
    pub toggle: KeyCode,
    /// The key that turns the panel's page (the steps, the reasons, the name alone), unless
    /// `BGJS_JUMP_KEYS` names another.
    pub page: KeyCode,
    /// The full client: the map is the one the player is on, and the words are drawn through
    /// the banner's camera, over the game's own screen.
    pub in_game: bool,
}

/// Where the player's character stands, in the game's yards, told by whoever knows: the viewer
/// its own character, the full client the player's. With nobody standing anywhere, the camera
/// is where things are measured from.
#[derive(Resource, Default, Clone, Copy, PartialEq, Debug)]
pub struct Standing(pub Option<[f32; 3]>);

/// The file to read for `map`: the one `named` (by `BGJS_JUMPS`), else `jumps-<map>.toml` in
/// `dir`.
pub fn jump_path(named: Option<OsString>, dir: Option<&Path>, map: u32) -> Option<PathBuf> {
    match named.filter(|name| !name.is_empty()) {
        Some(name) => Some(PathBuf::from(name)),
        None => dir.map(|dir| dir.join(format!("jumps-{map}.toml"))),
    }
}

/// The jump file for `map` as it is on disk now, looked for as [`jump_path`] says: none when
/// there is none, when it is another map's, and when it cannot be used.
pub fn on_disk(dir: Option<&Path>, map: u32) -> Option<JumpFile> {
    let path = jump_path(std::env::var_os("BGJS_JUMPS"), dir, map)?;
    read_for(&std::fs::read_to_string(path).ok()?, map).ok()?
}

fn gap(a: [f32; 3], b: [f32; 3]) -> f32 {
    Vec3::from(a).distance(Vec3::from(b))
}

/// The jump spot whose route comes nearest to `at`, within `within` yards, and how far its
/// start is.
pub fn nearest(jumps: &[Jump], at: [f32; 3], within: f32) -> Option<(usize, f32)> {
    let reach = |jump: &Jump| {
        jump.route
            .iter()
            .map(|p| gap(p.to, at))
            .fold(gap(jump.start, at), f32::min)
    };
    jumps
        .iter()
        .enumerate()
        .map(|(i, jump)| (i, reach(jump)))
        .filter(|(_, reach)| *reach <= within)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| (i, gap(jumps[i].start, at)))
}

/// The words over a jump's points: the start, each point that jumps and where that jump comes
/// down or, its keys let go, clips onto a face, and the end.
pub fn words(cjk: bool, jump: &Jump) -> Vec<(String, [f32; 3])> {
    let mut out = vec![(t(cjk, "起点", "Start").to_string(), jump.start)];
    let mut jumps = 0;
    for (i, point) in jump.route.iter().enumerate() {
        let mut said = Vec::new();
        if i > 0 && jump.route[i - 1].hop {
            let how = if point.let_go {
                t(cjk, "卡", "C")
            } else {
                t(cjk, "落", "L")
            };
            said.push(format!("{how}{jumps}"));
        }
        if point.hop {
            jumps += 1;
            said.push(format!("{}{jumps}", t(cjk, "跳", "J")));
        }
        if i + 1 == jump.route.len() {
            said = vec![t(cjk, "终点", "End").to_string()];
        }
        if !said.is_empty() {
            out.push((said.join(" · "), point.to));
        }
    }
    out
}

/// Moves words apart that would be written over one another on the screen: each is put under any
/// earlier one it is within `width` of sideways and `height` of up or down.
pub fn spread(at: &mut [Vec2], width: f32, height: f32) {
    for i in 1..at.len() {
        // Each move is downward, past one earlier word: no more of them than there are words.
        for _ in 0..i {
            let over = (0..i)
                .find(|&j| (at[i].x - at[j].x).abs() < width && (at[i].y - at[j].y).abs() < height);
            match over {
                Some(j) => at[i].y = at[j].y + height,
                None => break,
            }
        }
    }
}

/// `BGJS_JUMP_KEYS=F9,F10`: the key that shows and hides the tutorial and the key that turns its
/// page, by the names [`crate::keys::parse_keys`] knows. Anything but two different keys leaves
/// `stock` as it is.
pub fn keys_from(spec: Option<&str>, stock: (KeyCode, KeyCode)) -> (KeyCode, KeyCode) {
    match spec.map(crate::keys::parse_keys).as_deref() {
        Some(&[toggle, page]) if toggle != page => (toggle, page),
        _ => stock,
    }
}

/// A key as one would say it: `F11`, `J`.
pub fn key_name(key: KeyCode) -> String {
    let name = format!("{key:?}");
    ["Key", "Digit"]
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix))
        .unwrap_or(&name)
        .to_string()
}

/// What the panel says when no jump spot is near: how many the map has, the nearest and how far.
pub fn far_line(cjk: bool, file: &JumpFile, at: [f32; 3], toggle: &str) -> String {
    let Some((index, away)) = nearest(&file.jumps, at, f32::INFINITY) else {
        return t(
            cjk,
            "跳点教程：这张地图的文件里没有跳点。",
            "Jump tutorial: the file has no jump spots for this map.",
        )
        .to_string();
    };
    let (count, number, name) = (file.jumps.len(), index + 1, file.jumps[index].name(cjk));
    if cjk {
        format!(
            "跳点教程：这张地图有 {count} 个跳点，最近的是 {number}「{name}」，{away:.0} 码外。\n\
             /jump {number} 去起点 · {toggle} 隐藏"
        )
    } else {
        format!(
            "Jump tutorial: {count} jump spots on this map; the nearest is {number} \"{name}\", \
             {away:.0} yd away.\n/jump {number} goes to the start · {toggle} hides"
        )
    }
}

#[derive(Resource)]
struct Setup {
    dir: Option<PathBuf>,
    toggle: KeyCode,
    page: KeyCode,
    in_game: bool,
}

/// What the tutorial holds at the moment.
#[derive(Resource, Default)]
struct Held {
    map: Option<u32>,
    path: Option<PathBuf>,
    /// The file's time of change at the last look: `None` before any look, `Some(None)` when
    /// there was no file to look at.
    seen: Option<Option<SystemTime>>,
    looked_at: f32,
    file: Option<JumpFile>,
    /// Why the file could not be used, when it could not.
    problem: Option<String>,
    hidden: bool,
    page: Page,
    /// Where things are measured from, and whether somebody stands there or it is the camera.
    eye: Option<([f32; 3], bool)>,
    /// The jump spot being shown, and how far its start is.
    current: Option<(usize, f32)>,
}

/// The tutorial's lines: a group of its own, so that their width and depth are not the game's.
#[derive(Default, Reflect, GizmoConfigGroup)]
struct JumpLines;

impl Plugin for JumpsPlugin {
    fn build(&self, app: &mut App) {
        let named = std::env::var("BGJS_JUMP_KEYS").ok();
        let (toggle_key, page_key) = keys_from(named.as_deref(), (self.toggle, self.page));
        app.insert_resource(Setup {
            dir: self.dir.clone(),
            toggle: toggle_key,
            page: page_key,
            in_game: self.in_game,
        })
        .init_resource::<Held>()
        .init_resource::<Standing>()
        .init_resource::<Presses>()
        .init_gizmo_group::<JumpLines>()
        .add_systems(Startup, set_lines)
        .add_systems(
            Update,
            (
                (follow_map, look_at_file, toggle, choose, draw, write).chain(),
                press::watch.before(write),
            ),
        );
        if !self.in_game {
            app.add_systems(Update, stand_with_the_character.before(choose));
        }
    }
}

impl Standing {
    /// Standing with the feet at `feet`, a place in Bevy's axes.
    pub fn at(feet: Vec3) -> Self {
        Self(Some(bevy_to_wow(feet)))
    }
}

/// The viewer's character is where the player stands, while one is being played.
fn stand_with_the_character(
    mode: Option<Res<Mode>>,
    character: Option<Res<Character>>,
    mut standing: ResMut<Standing>,
) {
    let now = match (mode, character) {
        (Some(mode), Some(character)) if *mode == Mode::Character => {
            Standing::at(character.pilot.body.pos)
        }
        _ => Standing(None),
    };
    if *standing != now {
        *standing = now;
    }
}

/// Lines wide enough to follow at a run, and a little in front of the ground they lie on.
fn set_lines(setup: Res<Setup>, mut store: ResMut<GizmoConfigStore>) {
    let (config, _) = store.config_mut::<JumpLines>();
    config.line.width = 3.0;
    config.depth_bias = -0.2;
    if !setup.in_game {
        // The viewer's faces-only view draws on a layer of its own.
        config.render_layers = RenderLayers::from_layers(&[0, 1]);
    }
}

/// Keeps the file asked for the one of the map being shown.
fn follow_map(
    setup: Res<Setup>,
    live: Option<Res<WorldLive>>,
    current: Option<Res<CurrentMap>>,
    inputs: Option<Res<LoadInputs>>,
    mut held: ResMut<Held>,
) {
    let map = if setup.in_game {
        match (live, current) {
            (Some(live), Some(current)) if live.0 => Some(current.0),
            _ => None,
        }
    } else {
        inputs.and_then(|inputs| inputs.map.filter(|_| !inputs.demo))
    };
    if map == held.map {
        return;
    }
    let named = std::env::var_os("BGJS_JUMPS");
    *held = Held {
        map,
        path: map.and_then(|map| jump_path(named, setup.dir.as_deref(), map)),
        hidden: held.hidden,
        page: held.page,
        looked_at: f32::NEG_INFINITY,
        ..default()
    };
}

/// Reads the file when it is first asked for and again whenever it changes, so that a route
/// can be mended while the program runs.
fn look_at_file(time: Res<Time>, mut held: ResMut<Held>) {
    let (Some(map), Some(path)) = (held.map, held.path.clone()) else {
        return;
    };
    let now = time.elapsed_secs();
    if now - held.looked_at < LOOK_AGAIN {
        return;
    }
    held.looked_at = now;
    let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    if held.seen == Some(stamp) {
        return;
    }
    held.seen = Some(stamp);
    if stamp.is_none() {
        info!("bgjs: no jump file at {}", path.display());
        held.file = None;
        held.problem = None;
        return;
    }
    let read = std::fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|text| read_for(&text, map));
    match read {
        Ok(None) => {
            info!(
                "bgjs: the jump file {} is another map's, not map {map}'s",
                path.display()
            );
            held.file = None;
            held.problem = None;
        }
        Ok(Some(file)) => {
            info!(
                "bgjs: {} jump spots read from {}",
                file.jumps.len(),
                path.display()
            );
            held.file = Some(file);
            held.problem = None;
        }
        Err(why) => {
            warn!("bgjs: the jump file {} is not used: {why}", path.display());
            held.file = None;
            held.problem = Some(why);
        }
    }
}

fn toggle(setup: Res<Setup>, keys: Res<ButtonInput<KeyCode>>, mut held: ResMut<Held>) {
    if keys.just_pressed(setup.toggle) {
        held.hidden = !held.hidden;
    }
    if keys.just_pressed(setup.page) && !held.hidden {
        held.page = held.page.next();
    }
}

/// The camera that is drawing, of the world's and the viewer's faces-only one.
type Cameras<'w, 's> = Query<
    'w,
    's,
    (&'static Camera, &'static GlobalTransform),
    Or<(With<WorldCamera>, With<OverlayCamera>)>,
>;

/// The jump spot to show: the one nearest where the player stands, or the camera with nobody
/// standing anywhere.
fn choose(standing: Res<Standing>, cams: Cameras, mut held: ResMut<Held>) {
    let camera = cams
        .iter()
        .find(|(camera, _)| camera.is_active)
        .map(|(_, at)| bevy_to_wow(at.translation()));
    let eye = standing
        .0
        .map(|at| (at, true))
        .or(camera.map(|at| (at, false)));
    let current = match (&held.file, eye) {
        (Some(file), Some((at, _))) => nearest(&file.jumps, at, IN_SIGHT),
        _ => None,
    };
    if held.eye != eye {
        held.eye = eye;
    }
    if held.current != current {
        held.current = current;
    }
}

const GREEN: Color = Color::linear_rgb(0.2, 1.0, 0.3);
const PALE: Color = Color::linear_rgb(1.0, 0.95, 0.55);
const ORANGE: Color = Color::linear_rgb(1.0, 0.45, 0.03);
const CYAN: Color = Color::linear_rgb(0.15, 0.85, 1.0);
const BLUE: Color = Color::linear_rgb(0.35, 0.5, 1.0);

/// How far over the ground the lines are drawn, in yards.
const LIFT: f32 = 0.12;

fn ring(lines: &mut Gizmos<JumpLines>, at: Vec3, radius: f32, color: Color) {
    let flat = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    lines.circle(Isometry3d::new(at + Vec3::Y * LIFT, flat), radius, color);
}

fn post(lines: &mut Gizmos<JumpLines>, at: Vec3, height: f32, color: Color) {
    lines.line(at, at + Vec3::Y * height, color);
}

/// A jump spot in full: a line along the ground between its points, the arc of each jump, and a
/// ring on each point that matters.
fn draw_route(lines: &mut Gizmos<JumpLines>, jump: &Jump) {
    let lift = Vec3::Y * LIFT;
    let start = wow_to_bevy(jump.start);
    ring(lines, start, 0.6, GREEN);
    post(lines, start, 2.4, GREEN);

    let hops = hops(jump);
    let mut next_hop = hops.iter();
    let mut from = start;
    let mut jumping = false;
    let last = jump.route.len().saturating_sub(1);
    for (i, point) in jump.route.iter().enumerate() {
        let to = wow_to_bevy(point.to);
        if jumping {
            // The arc the numbers give, and what is left between its end and the landing.
            if let Some(hop) = next_hop.next() {
                let path: Vec<Vec3> = arc(hop, jump.speed, 16)
                    .into_iter()
                    .map(wow_to_bevy)
                    .collect();
                let end = *path.last().unwrap_or(&to);
                lines.linestrip(path, ORANGE);
                lines.line(end, to + lift, ORANGE.with_alpha(0.5));
            }
            ring(lines, to, 0.4, CYAN);
        } else {
            lines.line(from + lift, to + lift, PALE);
        }
        if point.hop {
            ring(lines, to, 0.4, ORANGE);
            post(lines, to, 1.0, ORANGE);
        }
        if i == last {
            ring(lines, to, 0.6, BLUE);
            post(lines, to, 2.4, BLUE);
        }
        jumping = point.hop;
        from = to;
    }
}

fn draw(held: Res<Held>, mut lines: Gizmos<JumpLines>) {
    if held.hidden {
        return;
    }
    let (Some(file), Some((eye, _))) = (&held.file, held.eye) else {
        return;
    };
    for (i, jump) in file.jumps.iter().enumerate() {
        if held.current.is_some_and(|(current, _)| current == i) {
            draw_route(&mut lines, jump);
        } else if gap(jump.start, eye) <= 2.0 * IN_SIGHT {
            // Another spot in the distance: where it starts.
            let start = wow_to_bevy(jump.start);
            ring(&mut lines, start, 0.6, GREEN.with_alpha(0.6));
            post(&mut lines, start, 2.4, GREEN.with_alpha(0.6));
        }
    }
}

/// The panel's words.
#[derive(Component)]
struct PanelText;

/// The panel's box.
#[derive(Component)]
struct PanelBox;

/// The `n`th word written over a point.
#[derive(Component)]
struct Word(usize);

/// The line on how forward and jump were last pressed together.
#[derive(Component)]
struct PressLine;

const PANEL_SIZE: f32 = 15.0;
const WORD_SIZE: f32 = 16.0;
/// The room a word over a point takes on the screen, in pixels: words nearer than this are
/// moved apart.
const WORD_WIDTH: f32 = 76.0;
const WORD_HEIGHT: f32 = 22.0;
const PANEL_COLOR: Color = Color::srgb(0.96, 0.95, 0.88);
const WORD_COLOR: Color = Color::srgb(1.0, 0.86, 0.35);
const SHADE: Color = Color::srgba(0.02, 0.02, 0.04, 0.72);

/// The panel and the words, made once the font is known and, in the full client, the banner's
/// camera is there to draw them through.
fn spawn_words(commands: &mut Commands, font: &UiFont, through: Option<Entity>) {
    let text_font = |size: f32| TextFont {
        font: font.handle.clone(),
        font_size: size,
        ..default()
    };
    let mut panel = commands.spawn((
        PanelBox,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(8.0),
            top: Val::Percent(27.0),
            max_width: Val::Px(480.0),
            padding: UiRect::all(Val::Px(8.0)),
            ..default()
        },
        BackgroundColor(SHADE),
        Visibility::Hidden,
    ));
    panel.with_children(|panel| {
        panel.spawn((
            PanelText,
            Text::new(""),
            text_font(PANEL_SIZE),
            TextColor(PANEL_COLOR),
        ));
    });
    if let Some(camera) = through {
        panel.insert(UiTargetCamera(camera));
    }
    let mut pressed = commands.spawn((
        PressLine,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(8.0),
            top: Val::Percent(22.0),
            max_width: Val::Px(480.0),
            padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
            ..default()
        },
        BackgroundColor(SHADE),
        Visibility::Hidden,
        Text::new(""),
        text_font(PANEL_SIZE),
        TextColor(WORD_COLOR),
    ));
    if let Some(camera) = through {
        pressed.insert(UiTargetCamera(camera));
    }
    for n in 0..WORDS {
        let mut word = commands.spawn((
            Word(n),
            Node {
                position_type: PositionType::Absolute,
                padding: UiRect::axes(Val::Px(4.0), Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(SHADE),
            Visibility::Hidden,
            Text::new(""),
            text_font(WORD_SIZE),
            TextColor(WORD_COLOR),
        ));
        if let Some(camera) = through {
            word.insert(UiTargetCamera(camera));
        }
    }
}

/// The words of [`PressLine`], which is there to be written to only when they are not empty.
type PressWords<'w, 's> = Query<
    'w,
    's,
    (&'static mut Text, &'static mut Visibility),
    (
        With<PressLine>,
        Without<PanelBox>,
        Without<PanelText>,
        Without<Word>,
    ),
>;

/// What the line over the panel says now: how the two keys were last pressed, while that is
/// fresh and the tutorial is not hidden.
fn press_text(cjk: bool, hidden: bool, presses: &Presses, now: f32) -> String {
    if hidden {
        return String::new();
    }
    presses.line(cjk, now)
}

/// What the panel says now; nothing when there is nothing to say, or the tutorial is hidden.
fn panel_text(cjk: bool, held: &Held, keys: &PanelKeys) -> String {
    if held.hidden {
        return String::new();
    }
    if let Some(why) = &held.problem {
        return format!(
            "{}{why}",
            t(
                cjk,
                "跳点教程：文件用不了：",
                "Jump tutorial: the file is not used: "
            )
        );
    }
    let Some(file) = &held.file else {
        return String::new();
    };
    match (held.current, held.eye) {
        (Some((index, away)), Some((_, stands))) => panel(
            cjk,
            &file.jumps[index],
            index + 1,
            file.jumps.len(),
            stands.then_some(away),
            held.page,
            keys,
        ),
        (None, Some((at, _))) => far_line(cjk, file, at, keys.toggle),
        _ => String::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn write(
    mut commands: Commands,
    setup: Res<Setup>,
    held: Res<Held>,
    font: Option<Res<UiFont>>,
    banner: Query<Entity, With<BannerCamera>>,
    cams: Cameras,
    scale: Option<Res<UiScale>>,
    mut panel_box: Query<&mut Visibility, (With<PanelBox>, Without<Word>)>,
    mut panel_words: Query<&mut Text, (With<PanelText>, Without<Word>)>,
    mut words_on: Query<(&Word, &mut Node, &mut Text, &mut Visibility), Without<PanelBox>>,
    presses: Res<Presses>,
    clock: Res<Time<Real>>,
    mut press_words: PressWords,
    mut made: Local<bool>,
) {
    let Some(font) = font else { return };
    if !*made {
        let through = banner.iter().next();
        if setup.in_game && through.is_none() {
            return;
        }
        spawn_words(&mut commands, &font, through);
        *made = true;
        return;
    }

    let said = panel_text(
        font.cjk,
        &held,
        &PanelKeys {
            toggle: &key_name(setup.toggle),
            page: &key_name(setup.page),
        },
    );
    for mut visibility in &mut panel_box {
        let want = if said.is_empty() {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
        if *visibility != want {
            *visibility = want;
        }
    }
    for mut text in &mut panel_words {
        if text.0 != said {
            text.0.clone_from(&said);
        }
    }

    let pressed = press_text(font.cjk, held.hidden, &presses, clock.elapsed_secs());
    for (mut text, mut visibility) in &mut press_words {
        let want = if pressed.is_empty() {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
        if *visibility != want {
            *visibility = want;
        }
        if text.0 != pressed {
            text.0.clone_from(&pressed);
        }
    }

    // A word over each point of the spot being shown, where the camera sees the point.
    let over = match (&held.file, held.current, held.hidden) {
        (Some(file), Some((index, _)), false) => words(font.cjk, &file.jumps[index]),
        _ => Vec::new(),
    };
    let camera = cams.iter().find(|(camera, _)| camera.is_active);
    let scale = scale.map_or(1.0, |s| s.0).max(0.01);
    let mut seen: Vec<(usize, Vec2)> = over
        .iter()
        .enumerate()
        .filter_map(|(n, (_, at))| {
            let (camera, eye) = camera?;
            let at = wow_to_bevy(*at) + Vec3::Y * 0.9;
            if at.distance(eye.translation()) > WORDS_IN_SIGHT {
                return None;
            }
            let on_screen = camera.world_to_viewport(eye, at).ok()?;
            Some((n, on_screen / scale))
        })
        .collect();
    let mut places: Vec<Vec2> = seen.iter().map(|(_, at)| *at).collect();
    spread(&mut places, WORD_WIDTH, WORD_HEIGHT);
    for ((_, at), place) in seen.iter_mut().zip(places) {
        *at = place;
    }
    for (word, mut node, mut text, mut visibility) in &mut words_on {
        let placed = seen
            .iter()
            .find(|(n, _)| *n == word.0)
            .map(|(n, at)| (&over[*n].0, *at));
        match placed {
            Some((said, at)) => {
                node.left = Val::Px(at.x + 6.0);
                node.top = Val::Px(at.y - 12.0);
                if text.0 != *said {
                    text.0.clone_from(said);
                }
                if *visibility != Visibility::Visible {
                    *visibility = Visibility::Visible;
                }
            }
            None => {
                if *visibility != Visibility::Hidden {
                    *visibility = Visibility::Hidden;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jumps::file::tests::sample;

    #[test]
    fn the_file_is_the_one_named_or_the_map_s_in_the_folder() {
        let dir = Path::new("state");
        assert_eq!(
            jump_path(None, Some(dir), 489),
            Some(dir.join("jumps-489.toml"))
        );
        assert_eq!(
            jump_path(Some("D:/x/mine.toml".into()), Some(dir), 489),
            Some(PathBuf::from("D:/x/mine.toml"))
        );
        // An empty name names nothing.
        assert_eq!(
            jump_path(Some("".into()), Some(dir), 30),
            Some(dir.join("jumps-30.toml"))
        );
        assert_eq!(jump_path(None, None, 489), None);
    }

    #[test]
    fn the_nearest_jump_is_the_one_whose_route_comes_closest() {
        let file = sample();
        // By the first jump's last point, 7 yd from its start and 28 from the second jump.
        let (index, away) = nearest(&file.jumps, [10.0, 27.5, 6.5], 150.0).unwrap();
        assert_eq!(index, 0);
        assert!(
            (away - (7.5f32.powi(2) + 1.5f32.powi(2)).sqrt()).abs() < 1e-4,
            "{away}"
        );
        // At the second jump's start.
        assert_eq!(nearest(&file.jumps, [0.0, 0.0, 0.0], 150.0), Some((1, 0.0)));
        // Out of sight of both.
        assert_eq!(nearest(&file.jumps, [500.0, 0.0, 0.0], 150.0), None);
        assert_eq!(nearest(&[], [0.0; 3], 150.0), None);
    }

    #[test]
    fn a_jump_s_words_are_its_start_its_jumps_their_landings_and_its_end() {
        let file = sample();
        let mut longer = file.jumps[0].clone();
        longer.route.push(crate::jumps::file::Point {
            to: [10.0, 30.0, 6.5],
            hop: false,
            let_go: false,
        });
        assert_eq!(
            words(true, &longer),
            vec![
                ("起点".to_string(), [10.0, 20.0, 5.0]),
                ("跳1".to_string(), [10.0, 24.0, 5.0]),
                ("落1".to_string(), [10.0, 27.0, 6.5]),
                ("终点".to_string(), [10.0, 30.0, 6.5]),
            ]
        );
        // A landing that is the end is the end; in English.
        assert_eq!(
            words(false, &file.jumps[0]),
            vec![
                ("Start".to_string(), [10.0, 20.0, 5.0]),
                ("J1".to_string(), [10.0, 24.0, 5.0]),
                ("End".to_string(), [10.0, 27.0, 6.5]),
            ]
        );
        // Two jumps in a row: the first's landing is the second's take-off, and says so.
        let mut twice = longer.clone();
        twice.route[1].hop = true;
        let said: Vec<String> = words(true, &twice).into_iter().map(|w| w.0).collect();
        assert_eq!(said, ["起点", "跳1", "落1 · 跳2", "终点"]);
        // A landing come to with the keys let go is a clip on the face, and says so.
        twice.route[1].let_go = true;
        let said: Vec<String> = words(true, &twice).into_iter().map(|w| w.0).collect();
        assert_eq!(said, ["起点", "跳1", "卡1 · 跳2", "终点"]);
        let said: Vec<String> = words(false, &twice).into_iter().map(|w| w.0).collect();
        assert_eq!(said, ["Start", "J1", "C1 · J2", "End"]);
    }

    #[test]
    fn words_that_would_lie_over_one_another_are_moved_apart() {
        // Two at one place: the second goes under the first.
        let mut at = [Vec2::new(100.0, 50.0), Vec2::new(104.0, 55.0)];
        spread(&mut at, 60.0, 20.0);
        assert_eq!(at, [Vec2::new(100.0, 50.0), Vec2::new(104.0, 70.0)]);
        // Far enough sideways, or up and down: left alone.
        let mut apart = [
            Vec2::new(0.0, 0.0),
            Vec2::new(70.0, 5.0),
            Vec2::new(0.0, 25.0),
        ];
        let before = apart;
        spread(&mut apart, 60.0, 20.0);
        assert_eq!(apart, before);
        // Three in a heap become a ladder, in the order given.
        let mut heap = [
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(2.0, 2.0),
        ];
        spread(&mut heap, 60.0, 20.0);
        assert_eq!(heap.map(|p| p.y), [0.0, 20.0, 40.0]);
    }

    #[test]
    fn the_keys_can_be_named_two_at_a_time() {
        let stock = (KeyCode::F11, KeyCode::F12);
        assert_eq!(keys_from(None, stock), stock);
        assert_eq!(
            keys_from(Some("b, 1"), stock),
            (KeyCode::KeyB, KeyCode::Digit1)
        );
        // One key, one key twice, or a name that is no key: as they were.
        assert_eq!(keys_from(Some("B"), stock), stock);
        assert_eq!(keys_from(Some("B,B"), stock), stock);
        assert_eq!(keys_from(Some("B,Q"), stock), stock);
        assert_eq!(keys_from(Some(""), stock), stock);
    }

    #[test]
    fn the_line_on_the_two_keys_is_hidden_with_the_tutorial() {
        let mut presses = Presses::default();
        presses.frame(5.0, true, true);
        assert!(press_text(true, false, &presses, 5.5).contains("同一帧"));
        assert_eq!(press_text(true, true, &presses, 5.5), "");
        assert_eq!(press_text(true, false, &presses, 60.0), "");
    }

    #[test]
    fn keys_are_named_as_one_says_them() {
        assert_eq!(key_name(KeyCode::F11), "F11");
        assert_eq!(key_name(KeyCode::KeyJ), "J");
        assert_eq!(key_name(KeyCode::Digit7), "7");
    }

    #[test]
    fn with_no_jump_near_the_panel_points_at_the_nearest() {
        let file = sample();
        // South of both: the second jump starts 300 yd off, the first further.
        let zh = far_line(true, &file, [-300.0, 0.0, 0.0], "F11");
        assert!(zh.contains("这张地图有 2 个跳点"), "{zh}");
        assert!(zh.contains("最近的是 2「第二个」，300 码外"), "{zh}");
        assert!(
            zh.contains("/jump 2 去起点") && zh.contains("F11 隐藏"),
            "{zh}"
        );
        let en = far_line(false, &file, [-300.0, 0.0, 0.0], "F11");
        assert!(en.contains("2 jump spots on this map"), "{en}");
        assert!(en.contains("nearest is 2 \"第二个\", 300 yd away"), "{en}");
        // A file with none says only that.
        let mut none = file.clone();
        none.jumps.clear();
        assert!(far_line(true, &none, [0.0; 3], "F11").contains("没有跳点"));
    }
}
