//! Pointing at the overlay: which face is under the cursor, and how far two picked points are
//! apart.

use bevy::camera::visibility::RenderLayers;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use benilla_assets::coords::{bevy_to_wow, wow_to_bevy};
use benilla_world::view::WorldCamera;
use bgjs_collision::{CollisionSet, Face, Tri};

use crate::load::{CollisionWorld, LoadState};
use crate::overlay::OverlayCamera;
use crate::style::{face_shown, OverlayStyle};

/// How far along a ray a face must lie to count as hit, so a ray leaving a face does not hit it.
const NEAR: f32 = 1e-4;

/// Where a ray meets a face, as a multiple of `dir`, from either side. `None` when it runs along
/// the face, when the face is behind the origin, or when the face has no area.
pub fn ray_triangle(origin: [f32; 3], dir: [f32; 3], tri: &Tri) -> Option<f32> {
    let (o, d) = (Vec3::from(origin), Vec3::from(dir));
    let (a, b, c) = (Vec3::from(tri[0]), Vec3::from(tri[1]), Vec3::from(tri[2]));
    let (e1, e2) = (b - a, c - a);
    let p = d.cross(e2);
    let det = e1.dot(p);
    // Relative to the face's size, so a small face is not taken for one seen edge-on.
    if det.abs() <= 1e-7 * e1.length() * e2.length() * d.length() {
        return None;
    }
    let inv = 1.0 / det;
    let s = o - a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = d.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t > NEAR).then_some(t)
}

/// Bounding boxes over runs of consecutive faces. Faces come source by source, so a run is a
/// patch of ground or a piece of a building, and a ray that misses its box skips the whole run.
pub struct PickIndex {
    block: usize,
    boxes: Vec<[Vec3; 2]>,
}

impl PickIndex {
    pub fn new(set: &CollisionSet) -> Self {
        Self::with_block(set, 1024)
    }

    /// An index over runs of `block` faces; zero is taken as one.
    pub fn with_block(set: &CollisionSet, block: usize) -> Self {
        let block = block.max(1);
        let boxes = set
            .faces
            .chunks(block)
            .map(|run| {
                let mut lo = Vec3::splat(f32::MAX);
                let mut hi = Vec3::splat(f32::MIN);
                for corner in run.iter().flat_map(|f| f.v) {
                    lo = lo.min(Vec3::from(corner));
                    hi = hi.max(Vec3::from(corner));
                }
                // A little room, so a level patch is not a box with no height.
                [lo - Vec3::splat(1e-2), hi + Vec3::splat(1e-2)]
            })
            .collect();
        Self { block, boxes }
    }
}

/// Whether a ray reaches a box within `limit` along its unit direction.
fn ray_reaches_box(origin: Vec3, unit: Vec3, [lo, hi]: [Vec3; 2], limit: f32) -> bool {
    let (mut near, mut far) = (0.0f32, limit);
    for a in 0..3 {
        if unit[a].abs() < 1e-12 {
            if origin[a] < lo[a] || origin[a] > hi[a] {
                return false;
            }
            continue;
        }
        let (t0, t1) = ((lo[a] - origin[a]) / unit[a], (hi[a] - origin[a]) / unit[a]);
        near = near.max(t0.min(t1));
        far = far.min(t0.max(t1));
        if near > far {
            return false;
        }
    }
    true
}

/// A point picked on a face.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hit {
    /// Index into the set's faces.
    pub face: u32,
    /// WoW world yards.
    pub point: [f32; 3],
    /// Yards from the ray's origin.
    pub distance: f32,
}

/// The nearest face a ray meets among those `shown` accepts. `dir` need not be a unit vector.
pub fn pick(
    set: &CollisionSet,
    index: &PickIndex,
    shown: &dyn Fn(&Face) -> bool,
    origin: [f32; 3],
    dir: [f32; 3],
) -> Option<Hit> {
    let o = Vec3::from(origin);
    let unit = Vec3::from(dir).try_normalize()?;
    if !o.is_finite() {
        return None;
    }
    let mut best: Option<(u32, f32)> = None;
    for (b, bounds) in index.boxes.iter().enumerate() {
        let limit = best.map_or(f32::MAX, |(_, t)| t);
        if !ray_reaches_box(o, unit, *bounds, limit) {
            continue;
        }
        let start = b * index.block;
        let end = (start + index.block).min(set.faces.len());
        for (i, face) in set.faces[start..end].iter().enumerate() {
            if !shown(face) {
                continue;
            }
            if let Some(t) = ray_triangle(origin, unit.to_array(), &face.v) {
                if best.is_none_or(|(_, nearest)| t < nearest) {
                    best = Some(((start + i) as u32, t));
                }
            }
        }
    }
    best.map(|(face, t)| Hit {
        face,
        point: (o + unit * t).to_array(),
        distance: t,
    })
}

/// How two points lie to each other, in yards.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Measure {
    /// Across the ground, height left out.
    pub horizontal: f32,
    /// How much higher the second point is; negative when it is lower.
    pub rise: f32,
    pub straight: f32,
}

pub fn measure(a: [f32; 3], b: [f32; 3]) -> Measure {
    let (dx, dy, dz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    Measure {
        horizontal: dx.hypot(dy),
        rise: dz,
        straight: (dx * dx + dy * dy + dz * dz).sqrt(),
    }
}

/// What is picked: the point last clicked, and the one before it when measuring.
#[derive(Resource, Default, Clone, Copy, PartialEq, Debug)]
pub struct Selection {
    pub current: Option<Hit>,
    /// The point a measurement starts from.
    pub anchor: Option<Hit>,
}

impl Selection {
    /// A click that landed on `hit`. A plain click selects it and drops any measurement; with
    /// shift, the point selected before becomes the one to measure from, and a click on nothing
    /// changes nothing.
    pub fn click(&mut self, hit: Option<Hit>, shift: bool) {
        if !shift {
            *self = Selection {
                current: hit,
                anchor: None,
            };
        } else if hit.is_some() {
            self.anchor = self.current.or(self.anchor);
            self.current = hit;
        }
    }
}

/// How far the mouse may move between press and release for it to be a click, in pixels.
const CLICK_SLOP_PX: f32 = 4.0;

/// Whether a press that moved this far is a click; further, and it was a drag to turn the view.
pub fn is_click(dragged_px: f32) -> bool {
    dragged_px < CLICK_SLOP_PX
}

/// Window positions from a line like `800,450;700,500`; an entry that is no pair is left out.
pub fn parse_points(spec: &str) -> Vec<[f32; 2]> {
    spec.split(';')
        .filter_map(|pair| {
            let (x, y) = pair.split_once(',')?;
            Some([x.trim().parse().ok()?, y.trim().parse().ok()?])
        })
        .collect()
}

#[derive(Resource)]
pub(crate) struct PickIndexRes(pub(crate) PickIndex);

pub struct PickPlugin;

impl Plugin for PickPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Selection>()
            .add_systems(Startup, show_gizmos_in_both_views)
            .add_systems(
                Update,
                (refresh_index, click_to_pick, scripted_picks, draw_selection).chain(),
            );
    }
}

/// The selection's lines are drawn in the faces-only view as well, and in front of the faces.
fn show_gizmos_in_both_views(mut store: ResMut<GizmoConfigStore>) {
    let (config, _) = store.config_mut::<DefaultGizmoConfigGroup>();
    config.render_layers = RenderLayers::from_layers(&[0, 1]);
    config.depth_bias = -1.0;
}

/// A new collision set gets a new index, and whatever was selected in the old one is let go.
fn refresh_index(
    mut commands: Commands,
    world: Option<Res<CollisionWorld>>,
    mut selection: ResMut<Selection>,
) {
    let Some(world) = world else { return };
    if world.is_changed() {
        commands.insert_resource(PickIndexRes(PickIndex::new(&world.0)));
        *selection = Selection::default();
    }
}

/// The camera that is drawing, of the world's and the faces-only one.
type ActiveCamera<'w, 's> = Query<
    'w,
    's,
    (&'static Camera, &'static GlobalTransform),
    Or<(With<WorldCamera>, With<OverlayCamera>)>,
>;

/// The face under a window position, among those the overlay is showing.
fn pick_at(
    at: Vec2,
    cams: &ActiveCamera,
    set: &CollisionSet,
    index: &PickIndex,
    style: &OverlayStyle,
) -> Option<Hit> {
    let (camera, at_world) = cams.iter().find(|(camera, _)| camera.is_active)?;
    let ray = camera.viewport_to_world(at_world, at).ok()?;
    pick(
        set,
        index,
        &|face| face_shown(face, style),
        bevy_to_wow(ray.origin),
        bevy_to_wow(*ray.direction),
    )
}

/// A left press, until its release.
struct Press {
    at: Option<Vec2>,
    dragged_px: f32,
}

fn click_to_pick(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    motion: Res<AccumulatedMouseMotion>,
    window: Query<&Window, With<PrimaryWindow>>,
    cams: ActiveCamera,
    world: Option<Res<CollisionWorld>>,
    index: Option<Res<PickIndexRes>>,
    style: Res<OverlayStyle>,
    mut selection: ResMut<Selection>,
    mut press: Local<Option<Press>>,
) {
    if buttons.just_pressed(MouseButton::Left) {
        *press = Some(Press {
            at: window.single().ok().and_then(Window::cursor_position),
            dragged_px: 0.0,
        });
    }
    if let Some(press) = press.as_mut() {
        press.dragged_px += motion.delta.length();
    }
    if !buttons.just_released(MouseButton::Left) {
        return;
    }
    let Some(Press { at, dragged_px }) = press.take() else {
        return;
    };
    let (Some(at), Some(world), Some(index)) = (at, world, index) else {
        return;
    };
    if !is_click(dragged_px) {
        return;
    }
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    selection.click(pick_at(at, &cams, &world.0, &index.0, &style), shift);
}

/// `BGJS_PICK=x,y[;x,y…]`: once the set is on screen, click the first window position and
/// shift-click the rest, for a run with nobody at the mouse.
fn scripted_picks(
    time: Res<Time>,
    state: Res<LoadState>,
    cams: ActiveCamera,
    world: Option<Res<CollisionWorld>>,
    index: Option<Res<PickIndexRes>>,
    style: Res<OverlayStyle>,
    mut selection: ResMut<Selection>,
    mut ready_at: Local<Option<f32>>,
    mut done: Local<bool>,
) {
    if *done {
        return;
    }
    let Ok(spec) = std::env::var("BGJS_PICK") else {
        *done = true;
        return;
    };
    let (Some(world), Some(index)) = (world, index) else {
        return;
    };
    if *state != LoadState::Ready {
        return;
    }
    // A second for the camera to settle where it opens.
    let since = *ready_at.get_or_insert(time.elapsed_secs());
    if time.elapsed_secs() < since + 1.0 {
        return;
    }
    for (i, at) in parse_points(&spec).into_iter().enumerate() {
        let hit = pick_at(Vec2::from(at), &cams, &world.0, &index.0, &style);
        info!("bgjs: scripted pick at {at:?}: {hit:?}");
        selection.click(hit, i > 0);
    }
    *done = true;
}

/// The picked face's outline, a mark on each picked point, and the line between the two.
fn draw_selection(
    mut gizmos: Gizmos,
    selection: Res<Selection>,
    world: Option<Res<CollisionWorld>>,
) {
    let Some(world) = world else { return };
    let white = Color::linear_rgb(1.0, 1.0, 1.0);
    let amber = Color::linear_rgb(1.0, 0.75, 0.1);
    let mark = |gizmos: &mut Gizmos, at: [f32; 3], color: Color| {
        let p = wow_to_bevy(at);
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            gizmos.line(p - axis * 0.5, p + axis * 0.5, color);
        }
    };
    if let Some(hit) = selection.current {
        if let Some(face) = world.0.faces.get(hit.face as usize) {
            let [a, b, c] = face.v.map(wow_to_bevy);
            gizmos.line(a, b, white);
            gizmos.line(b, c, white);
            gizmos.line(c, a, white);
        }
        mark(&mut gizmos, hit.point, white);
    }
    if let Some(from) = selection.anchor {
        mark(&mut gizmos, from.point, amber);
        if let Some(to) = selection.current {
            gizmos.line(wow_to_bevy(from.point), wow_to_bevy(to.point), amber);
        }
    }
}

#[cfg(test)]
mod tests {
    use bgjs_collision::{CollisionSet, FaceClass};

    use super::*;

    const DOWN: [f32; 3] = [0.0, 0.0, -1.0];

    /// The nearest hit by testing every face, with no index.
    fn brute(set: &CollisionSet, origin: [f32; 3], dir: [f32; 3]) -> Option<(u32, f32)> {
        set.faces
            .iter()
            .enumerate()
            .filter_map(|(i, f)| ray_triangle(origin, dir, &f.v).map(|t| (i as u32, t)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    #[test]
    fn a_ray_hits_a_triangle_from_either_side_and_misses_beside_it() {
        let tri: Tri = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]];
        assert!((ray_triangle([0.5, 0.5, 5.0], DOWN, &tri).unwrap() - 5.0).abs() < 1e-4);
        assert!(
            (ray_triangle([0.5, 0.5, -5.0], [0.0, 0.0, 1.0], &tri).unwrap() - 5.0).abs() < 1e-4
        );
        assert!(ray_triangle([3.0, 3.0, 5.0], DOWN, &tri).is_none());
        // Along the face.
        assert!(ray_triangle([0.5, 0.5, 5.0], [1.0, 0.0, 0.0], &tri).is_none());
        // The face is behind.
        assert!(ray_triangle([0.5, 0.5, 5.0], [0.0, 0.0, 1.0], &tri).is_none());
        // A face with no area.
        let line: Tri = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
        assert!(ray_triangle([0.5, 0.0, 5.0], DOWN, &line).is_none());
    }

    #[test]
    fn the_index_agrees_with_testing_every_face() {
        let d = CollisionSet::demo();
        // Small blocks, so the demo's few hundred faces fill many of them.
        let index = PickIndex::with_block(&d, 16);
        let all = |_: &Face| true;
        let mut hits = 0;
        for i in 0..20 {
            for j in 0..20 {
                let origin = [-22.0 + i as f32 * 2.3, -22.0 + j as f32 * 2.3, 50.0];
                for dir in [DOWN, [0.3, -0.2, -1.0], [-0.5, 0.4, -0.6]] {
                    let got = pick(&d, &index, &all, origin, dir);
                    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
                    let unit = dir.map(|c| c / len);
                    let want = brute(&d, origin, unit);
                    match (got, want) {
                        (None, None) => {}
                        (Some(hit), Some((_, t))) => {
                            // Two faces can share an edge; the distance is what must agree.
                            assert!((hit.distance - t).abs() < 1e-3, "{origin:?} {dir:?}");
                            for a in 0..3 {
                                assert!((hit.point[a] - (origin[a] + unit[a] * t)).abs() < 1e-2);
                            }
                            hits += 1;
                        }
                        other => panic!("{origin:?} {dir:?}: {other:?}"),
                    }
                }
            }
        }
        assert!(hits > 300, "the rays must mostly land: {hits}");
    }

    #[test]
    fn the_index_takes_any_block_size_and_an_empty_set() {
        let d = CollisionSet::demo();
        let all = |_: &Face| true;
        let origin = [0.0, 0.0, 50.0];
        let a = pick(&d, &PickIndex::new(&d), &all, origin, DOWN).unwrap();
        let b = pick(&d, &PickIndex::with_block(&d, 1), &all, origin, DOWN).unwrap();
        assert_eq!(a.distance, b.distance);
        // Zero is no block size; it is taken as one.
        let c = pick(&d, &PickIndex::with_block(&d, 0), &all, origin, DOWN).unwrap();
        assert_eq!(a.distance, c.distance);
        let empty = CollisionSet::new("empty");
        assert!(pick(&empty, &PickIndex::new(&empty), &all, origin, DOWN).is_none());
    }

    #[test]
    fn only_shown_faces_can_be_picked() {
        let d = CollisionSet::demo();
        let index = PickIndex::new(&d);
        // Over open ground, clear of everything else.
        let origin = [-15.0, 0.0, 50.0];
        let hit = pick(&d, &index, &|_| true, origin, DOWN).unwrap();
        assert_eq!(d.faces[hit.face as usize].class, FaceClass::Ground);
        assert!((hit.distance - 50.0).abs() < 1e-3);
        let no_ground = |f: &Face| f.class != FaceClass::Ground;
        assert!(pick(&d, &index, &no_ground, origin, DOWN).is_none());
    }

    #[test]
    fn a_ray_with_no_direction_hits_nothing() {
        let d = CollisionSet::demo();
        let index = PickIndex::new(&d);
        assert!(pick(&d, &index, &|_| true, [0.0, 0.0, 50.0], [0.0; 3]).is_none());
        assert!(pick(
            &d,
            &index,
            &|_| true,
            [0.0, 0.0, 50.0],
            [f32::NAN, 0.0, -1.0]
        )
        .is_none());
    }

    #[test]
    fn measuring_splits_flat_distance_from_rise() {
        let m = measure([0.0, 0.0, 1.0], [3.0, 4.0, 13.0]);
        assert_eq!((m.horizontal, m.rise, m.straight), (5.0, 12.0, 13.0));
        // Down is a negative rise.
        assert_eq!(measure([3.0, 4.0, 13.0], [0.0, 0.0, 1.0]).rise, -12.0);
    }

    fn hit(face: u32) -> Hit {
        Hit {
            face,
            point: [face as f32, 0.0, 0.0],
            distance: 1.0,
        }
    }

    #[test]
    fn a_click_selects_and_a_shift_click_keeps_the_last_point_to_measure_from() {
        let mut s = Selection::default();
        s.click(Some(hit(1)), false);
        assert_eq!((s.current, s.anchor), (Some(hit(1)), None));
        s.click(Some(hit(2)), true);
        assert_eq!((s.current, s.anchor), (Some(hit(2)), Some(hit(1))));
        // A further shift-click measures on from the point just picked.
        s.click(Some(hit(3)), true);
        assert_eq!((s.current, s.anchor), (Some(hit(3)), Some(hit(2))));
        // A shift-click on nothing leaves the measurement standing.
        s.click(None, true);
        assert_eq!((s.current, s.anchor), (Some(hit(3)), Some(hit(2))));
        // A plain click starts over.
        s.click(Some(hit(4)), false);
        assert_eq!((s.current, s.anchor), (Some(hit(4)), None));
        s.click(None, false);
        assert_eq!((s.current, s.anchor), (None, None));
    }

    #[test]
    fn a_press_that_moved_is_a_drag_not_a_click() {
        assert!(is_click(0.0) && is_click(3.9));
        assert!(!is_click(4.0) && !is_click(250.0));
    }

    #[test]
    fn pick_points_are_read_from_a_line_of_pairs() {
        assert_eq!(
            parse_points("800,450; 700 , 500"),
            vec![[800.0, 450.0], [700.0, 500.0]]
        );
        assert!(parse_points("").is_empty());
        assert_eq!(
            parse_points("1,2;nonsense;3,4"),
            vec![[1.0, 2.0], [3.0, 4.0]]
        );
    }
}
