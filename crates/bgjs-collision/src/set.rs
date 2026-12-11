//! A map's collision faces with where each came from, and a small scene that needs no game data.

use crate::face::{Confidence, Face, FaceClass, Source, SourceKind, Tri};
use crate::terrain::{chunk_triangles, fence_triangles};

/// What a load found, and what it could not read.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct LoadStats {
    pub tiles: u32,
    pub chunks: u32,
    pub impassable_chunks: u32,
    /// Buildings placed, each once however many tiles name it.
    pub wmo_instances: u32,
    /// Building group files read.
    pub wmo_groups: u32,
    /// Props placed on the map that have a hull.
    pub map_doodads: u32,
    /// Props inside buildings that have a hull.
    pub wmo_doodads: u32,
    /// Faces by [`FaceClass`] discriminant.
    pub faces_by_class: [u32; 4],
    /// Building faces left out for the DETAIL flag.
    pub wmo_detail_skipped: u32,
    /// Building faces the collision tree never reaches: benilla collides with them, the client
    /// does not.
    pub wmo_unreachable: u32,
    pub malformed_bsp: u32,
    /// Faces dropped for a coordinate that is not a finite number.
    pub non_finite_dropped: u32,
    /// Terrain cells whose ground in the archives is not the ground of today's client: a
    /// height, a hole or the flag that forbids walking differs. The set holds the archives'.
    pub ground_unlike: u32,
    /// Terrain tiles whose ground could not be held against today's client, for want of the
    /// tile's own file in the folder.
    pub ground_unchecked: u32,
    /// Placements of today's client passed over: ones that name their model some other way
    /// than by file id, and buildings placed at another size than their own.
    pub placements_passed_over: u32,
    /// Files the archives do not hold.
    pub missing: Vec<String>,
    /// Files that were read and could not be parsed: `path: reason`.
    pub failed: Vec<String>,
    /// Props whose hull was read and whose drawn part could not be: `path: reason`. Their
    /// faces are in the set as visible ones, and may be air walls.
    pub drawn_unread: Vec<String>,
}

/// The part of a map a set holds, when the map was too big to take whole.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// The point the load was centred on, in WoW world yards.
    pub around: [f32; 2],
    /// The terrain tiles taken.
    pub tiles: Vec<(u32, u32)>,
    /// How many terrain tiles the map has.
    pub map_tiles: u32,
}

impl Part {
    /// Whether a point in WoW world yards lies on a tile that was taken. Elsewhere the set has
    /// no faces, whatever the map has there.
    pub fn holds(&self, wow_xy: [f32; 2]) -> bool {
        self.tiles
            .contains(&benilla_formats::world_to_tile(wow_xy[0], wow_xy[1]))
    }
}

/// Every face the mover would test on a map, in WoW world yards.
#[derive(Clone, Debug, Default)]
pub struct CollisionSet {
    /// The map's folder name under `World\Maps`.
    pub map_dir: String,
    pub faces: Vec<Face>,
    pub sources: Vec<Source>,
    pub stats: LoadStats,
    /// `None` when the set holds the whole map.
    pub part: Option<Part>,
    /// Whose buildings and props these are when they are not the archives' own: what the folder
    /// of today's files they were read from says it was written from ([`crate::today`]).
    pub objects_of: Option<String>,
}

impl CollisionSet {
    pub fn new(map_dir: &str) -> Self {
        Self {
            map_dir: map_dir.to_string(),
            ..Self::default()
        }
    }

    /// Adds one source's faces, `(number within the source, corners, class)` each. A source that
    /// brings no face is not kept, and a face with a coordinate that is not finite is dropped.
    pub fn push(
        &mut self,
        source: Source,
        confidence: Confidence,
        faces: impl IntoIterator<Item = (u32, Tri, FaceClass)>,
    ) {
        let id = self.sources.len() as u32;
        let before = self.faces.len();
        for (index, v, class) in faces {
            if !v.iter().flatten().all(|c| c.is_finite()) {
                self.stats.non_finite_dropped += 1;
                continue;
            }
            self.stats.faces_by_class[class as usize] += 1;
            self.faces.push(Face {
                v,
                class,
                confidence,
                source: id,
                index,
            });
        }
        if self.faces.len() > before {
            self.sources.push(source);
        }
    }

    /// A small scene around the origin that needs no game data: level ground, a 30° and a 60°
    /// slope, a wall, an air wall, a fenced chunk to the north, and two props whose rule is
    /// inferred, one drawn and one not.
    pub fn demo() -> CollisionSet {
        let mut set = CollisionSet::new("demo");
        let tile = (32, 32);
        let source = |kind, model: &str, unique_id, part| Source {
            kind,
            model: model.to_string(),
            unique_id,
            tile,
            part,
        };
        let numbered = |tris: Vec<Tri>, class| {
            tris.into_iter()
                .enumerate()
                .map(move |(i, t)| (i as u32, t, class))
        };

        // Level ground in 5-yard cells: 40 yards square about the origin, and east of it 60
        // yards square for the yard to practise in.
        let mut ground = Vec::new();
        let mut cells = |south: f32, east: f32, n: usize| {
            for r in 0..n {
                for c in 0..n {
                    let (x0, y0) = (south + r as f32 * 5.0, east + c as f32 * 5.0);
                    ground.extend(level_quad([x0, y0], [x0 + 5.0, y0 + 5.0], 0.0));
                }
            }
        };
        cells(-20.0, -20.0, 8);
        cells(-20.0, -80.0, 12);
        set.push(
            source(SourceKind::Terrain, "", 0, 0),
            Confidence::Verified,
            numbered(ground, FaceClass::Ground),
        );

        // Two slopes rising to the north: one a character stands on, one it slides off.
        set.push(
            source(SourceKind::WmoGroup, "demo\\ramps.wmo", 1, 0),
            Confidence::Verified,
            numbered(
                ramp([2.0, -16.0], [10.0, -10.0], 30.0).to_vec(),
                FaceClass::Visible,
            ),
        );
        set.push(
            source(SourceKind::WmoGroup, "demo\\ramps.wmo", 1, 1),
            Confidence::Verified,
            numbered(
                ramp([2.0, -8.0], [6.0, -2.0], 60.0).to_vec(),
                FaceClass::Visible,
            ),
        );

        // A wall one sees, facing south, and an air wall along the west side, in one group.
        let wall = quad(
            [12.0, 14.0, 0.0],
            [12.0, 2.0, 0.0],
            [12.0, 2.0, 6.0],
            [12.0, 14.0, 6.0],
        );
        let air = quad(
            [-14.0, 16.0, 0.0],
            [10.0, 16.0, 0.0],
            [10.0, 16.0, 10.0],
            [-14.0, 16.0, 10.0],
        );
        set.push(
            source(SourceKind::WmoGroup, "demo\\wall.wmo", 2, 0),
            Confidence::Verified,
            numbered(wall.to_vec(), FaceClass::Visible)
                .chain(numbered(air.to_vec(), FaceClass::Invisible).map(|(i, t, c)| (i + 2, t, c))),
        );

        // A chunk flagged impassable, north of the rest: its ground, and the fence around it.
        let chunk = level_chunk([60.0, 100.0 / 6.0], 0.0);
        set.push(
            source(SourceKind::Terrain, "", 0, 1),
            Confidence::Verified,
            chunk_triangles(&chunk, 0)
                .into_iter()
                .map(|(i, t)| (i, t, FaceClass::Ground)),
        );
        set.push(
            source(SourceKind::Fence, "", 0, 1),
            Confidence::Verified,
            numbered(fence_triangles(&chunk), FaceClass::Fence),
        );

        // Two props: a crate one sees, and a blocker with nothing drawn.
        set.push(
            source(SourceKind::MapDoodad, "demo\\crate.m2", 3, 0),
            Confidence::Inferred,
            numbered(
                box_tris([-8.0, -12.0, 0.0], [-5.0, -9.0, 3.0]),
                FaceClass::Visible,
            ),
        );
        set.push(
            source(SourceKind::MapDoodad, "demo\\blocker.m2", 4, 0),
            Confidence::Inferred,
            numbered(
                box_tris([-8.0, 4.0, 0.0], [-6.0, 6.0, 5.0]),
                FaceClass::Invisible,
            ),
        );

        // The yard to practise in, east of the rest, laid out to be run at northwards. Four
        // crates in a row at x -8..-5, the lowest to the west: one a character walks onto, one
        // it must jump onto, one about as tall as a jump can be thought to reach, and one out
        // of reach.
        let crates = [(-27.0, 0.9), (-32.0, 1.5), (-37.0, 1.9), (-42.0, 2.4)];
        for (n, (y, height)) in crates.into_iter().enumerate() {
            set.push(
                source(
                    SourceKind::MapDoodad,
                    &format!("demo\\crate{height}.m2"),
                    10 + n as u32,
                    0,
                ),
                Confidence::Verified,
                numbered(
                    box_tris([-8.0, y, 0.0], [-5.0, y + 3.0, height]),
                    FaceClass::Visible,
                ),
            );
        }
        // Two decks two yards up with six yards of nothing between them, a little more than a
        // running jump covers at the stock speed, and a slope up onto the southern one.
        let deck_rise = 2.0 / 30f32.to_radians().tan();
        let decks = [
            box_tris([-13.0, -56.0, 0.0], [-3.0, -48.0, 2.0]),
            box_tris([3.0, -56.0, 0.0], [13.0, -48.0, 2.0]),
            ramp([-13.0 - deck_rise, -56.0], [-13.0, -48.0], 30.0).to_vec(),
        ];
        for (part, tris) in decks.into_iter().enumerate() {
            set.push(
                source(SourceKind::WmoGroup, "demo\\decks.wmo", 8, part as u32),
                Confidence::Verified,
                numbered(tris, FaceClass::Visible),
            );
        }
        // A tower twenty yards up at the yard's south end, to fall from, with fifty yards of
        // ground north of it to come down on. Nothing leads up it: a character is put on its
        // top.
        set.push(
            source(SourceKind::WmoGroup, "demo\\tower.wmo", 9, 0),
            Confidence::Verified,
            numbered(
                box_tris([-18.0, -70.0, 0.0], [-10.0, -62.0, 20.0]),
                FaceClass::Visible,
            ),
        );

        set.stats.chunks = 2;
        set.stats.impassable_chunks = 1;
        set.stats.wmo_instances = 4;
        set.stats.wmo_groups = 7;
        set.stats.map_doodads = 6;
        set
    }
}

/// Two triangles over the corners `a b c d`, facing the side from which they run anticlockwise.
fn quad(a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]) -> [Tri; 2] {
    [[a, b, c], [a, c, d]]
}

/// A level rectangle at height `z`, facing up.
fn level_quad(lo: [f32; 2], hi: [f32; 2], z: f32) -> [Tri; 2] {
    quad(
        [lo[0], lo[1], z],
        [hi[0], lo[1], z],
        [hi[0], hi[1], z],
        [lo[0], hi[1], z],
    )
}

/// A rectangle rising to the north from the ground at `lo[0]`, at `degrees` from level.
fn ramp(lo: [f32; 2], hi: [f32; 2], degrees: f32) -> [Tri; 2] {
    let top = (hi[0] - lo[0]) * degrees.to_radians().tan();
    quad(
        [lo[0], lo[1], 0.0],
        [hi[0], lo[1], top],
        [hi[0], hi[1], top],
        [lo[0], hi[1], 0.0],
    )
}

/// A box's twelve triangles, facing out.
fn box_tris(lo: [f32; 3], hi: [f32; 3]) -> Vec<Tri> {
    let ([x0, y0, z0], [x1, y1, z1]) = (lo, hi);
    [
        quad([x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]),
        quad([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]),
        quad([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]),
        quad([x1, y1, z0], [x0, y1, z0], [x0, y1, z1], [x1, y1, z1]),
        quad([x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]),
        quad([x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]),
    ]
    .concat()
}

/// A level terrain chunk in the file's layout, its north-west corner at `nw`.
fn level_chunk(nw: [f32; 2], z: f32) -> Vec<[f32; 3]> {
    let step = 100.0 / 3.0 / 8.0;
    let mut p = vec![[0.0; 3]; 145];
    for r in 0..9 {
        for c in 0..9 {
            p[r * 17 + c] = [nw[0] - r as f32 * step, nw[1] - c as f32 * step, z];
            if r < 8 && c < 8 {
                p[r * 17 + 9 + c] = [
                    nw[0] - (r as f32 + 0.5) * step,
                    nw[1] - (c as f32 + 0.5) * step,
                    z,
                ];
            }
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::face::{normal, Confidence, FaceClass, Source, SourceKind};

    #[test]
    fn a_part_of_a_map_knows_what_lies_outside_it() {
        let here = benilla_formats::world_to_tile(1227.0, 1457.0);
        let part = Part {
            around: [1227.0, 1457.0],
            tiles: vec![here],
            map_tiles: 612,
        };
        assert!(part.holds([1227.0, 1457.0]));
        // 100 yards on is the same tile; the far side of the world is not.
        assert!(part.holds([1300.0, 1500.0]));
        assert!(!part.holds([0.0, 0.0]));
        assert!(!part.holds([-9000.0, 300.0]));
        // A whole map, and the demo scene, have no part to be outside of.
        assert_eq!(CollisionSet::demo().part, None);
    }

    fn a_source() -> Source {
        Source {
            kind: SourceKind::Terrain,
            model: String::new(),
            unique_id: 0,
            tile: (0, 0),
            part: 0,
        }
    }

    const UP: crate::face::Tri = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];

    #[test]
    fn the_demo_scene_has_every_class_and_both_confidences() {
        let d = CollisionSet::demo();
        for c in 0..4 {
            assert!(d.stats.faces_by_class[c] > 0, "class {c}");
        }
        assert_eq!(
            d.stats.faces_by_class.iter().sum::<u32>() as usize,
            d.faces.len()
        );
        assert!(d.faces.iter().any(|f| f.confidence == Confidence::Inferred));
        assert!(d
            .faces
            .iter()
            .all(|f| (f.source as usize) < d.sources.len()));
        let cos30 = 30f32.to_radians().cos();
        let cos60 = 60f32.to_radians().cos();
        // A slope one can stand on, and one too steep.
        assert!(d
            .faces
            .iter()
            .any(|f| (normal(&f.v)[2] - cos30).abs() < 1e-3));
        assert!(d
            .faces
            .iter()
            .any(|f| (normal(&f.v)[2] - cos60).abs() < 1e-3));
    }

    /// The level faces of `d` that face up at height `z`, each as its span north and its span
    /// west.
    fn tops(d: &CollisionSet, z: f32) -> Vec<([f32; 2], [f32; 2])> {
        d.faces
            .iter()
            .filter(|f| normal(&f.v)[2] > 0.999 && f.v.iter().all(|c| (c[2] - z).abs() < 1e-4))
            .map(|f| {
                let span = |axis: usize| {
                    f.v.iter().fold([f32::MAX, f32::MIN], |[lo, hi], c| {
                        [lo.min(c[axis]), hi.max(c[axis])]
                    })
                };
                (span(0), span(1))
            })
            .collect()
    }

    #[test]
    fn the_demo_scene_has_a_yard_to_practise_in() {
        let d = CollisionSet::demo();
        // East of the first ground, level ground as far as y = -80, and north as far as x = 40.
        let ground = tops(&d, 0.0);
        assert!(ground.iter().any(|(_, y)| y[0] == -80.0));
        assert!(ground.iter().any(|(x, y)| x[1] == 40.0 && y[0] == -80.0));
        // Nothing of the yard stands inside the fence of the chunk that cannot be entered,
        // which lies north of x = 26.
        for height in [0.9, 1.5, 1.9, 2.4, 2.0, 20.0] {
            assert!(
                tops(&d, height)
                    .iter()
                    .all(|(x, y)| x[1] <= 20.0 && y[1] <= -20.0),
                "{height}"
            );
        }
        // Four crates in a row, from one to walk onto to one out of a jump's reach.
        for height in [0.9, 1.5, 1.9, 2.4] {
            let top = tops(&d, height);
            assert!(
                top.iter().all(|(x, _)| *x == [-8.0, -5.0]) && !top.is_empty(),
                "the crate {height} yd tall: {top:?}"
            );
        }
        // A tower twenty yards up, with fifty yards of the yard north of it to come down on.
        let tower = tops(&d, 20.0);
        assert!(tower.iter().all(|(x, _)| *x == [-18.0, -10.0]) && !tower.is_empty());
        // Two decks two yards up with six yards of nothing between them.
        let decks = tops(&d, 2.0);
        assert!(decks.iter().any(|(x, _)| *x == [-13.0, -3.0]), "{decks:?}");
        assert!(decks.iter().any(|(x, _)| *x == [3.0, 13.0]), "{decks:?}");
        assert!(decks.iter().all(|(x, _)| x[1] <= -3.0 || x[0] >= 3.0));
    }

    #[test]
    fn the_demo_ground_faces_up() {
        let d = CollisionSet::demo();
        assert!(d
            .faces
            .iter()
            .filter(|f| f.class == FaceClass::Ground)
            .all(|f| normal(&f.v)[2] > 0.999));
    }

    #[test]
    fn pushing_faces_counts_them_by_class_under_one_source() {
        let mut s = CollisionSet::new("Test");
        s.push(
            a_source(),
            Confidence::Verified,
            [(7, UP, FaceClass::Visible), (9, UP, FaceClass::Invisible)],
        );
        assert_eq!(s.sources.len(), 1);
        assert_eq!(s.stats.faces_by_class, [0, 1, 1, 0]);
        assert_eq!(
            s.faces
                .iter()
                .map(|f| (f.index, f.source))
                .collect::<Vec<_>>(),
            vec![(7, 0), (9, 0)]
        );
    }

    #[test]
    fn a_source_with_no_faces_is_not_kept() {
        let mut s = CollisionSet::new("Test");
        s.push(a_source(), Confidence::Verified, []);
        assert!(s.sources.is_empty() && s.faces.is_empty());
    }

    #[test]
    fn a_face_with_a_coordinate_that_is_no_number_is_dropped_and_counted() {
        let mut bad = UP;
        bad[1][2] = f32::NAN;
        let mut s = CollisionSet::new("Test");
        s.push(
            a_source(),
            Confidence::Verified,
            [(0, bad, FaceClass::Ground), (1, UP, FaceClass::Ground)],
        );
        assert_eq!(s.faces.len(), 1);
        assert_eq!(s.stats.non_finite_dropped, 1);
        assert_eq!(s.stats.faces_by_class[0], 1);
    }
}
