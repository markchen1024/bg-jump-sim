//! The collision set as what a body is stopped by: its faces made into colliders, and every other
//! collider in the app kept out of a body's way. So the faces the overlay draws are the faces
//! that block, and no others.

use std::collections::BTreeMap;

use avian3d::prelude::*;
use benilla_assets::coords::wow_to_bevy;
use benilla_world::collision::MoverTraceExclusions;
use bevy::prelude::*;
use bgjs_collision::CollisionSet;

/// Marks a collider made from the collision set: the only kind a body is stopped by.
#[derive(Component, Clone, Copy, Debug)]
pub struct SetCollider;

/// One tile's faces as a mesh: corners in Bevy's axes, and the triangles over them.
pub type TileMesh = (Vec<Vec3>, Vec<[u32; 3]>);

/// Twice a triangle's area, squared, under which it is no face: it has no side to block from.
const NO_AREA: f32 = 1.0e-12;

/// The set's faces as triangle meshes, one for each terrain tile a face's source stands in, in
/// the order of the tiles. Every class of face is there, for every class blocks. A triangle keeps
/// the winding the set gives it, which is the file's: the turn from WoW's axes to Bevy's is a
/// rotation, and a face blocks only the side its winding turns toward.
pub fn meshes(set: &CollisionSet) -> Vec<TileMesh> {
    let mut by_tile: BTreeMap<(u32, u32), TileMesh> = BTreeMap::new();
    for face in &set.faces {
        let [a, b, c] = face.v.map(wow_to_bevy);
        if (b - a).cross(c - a).length_squared() <= NO_AREA {
            continue;
        }
        let tile = set.sources[face.source as usize].tile;
        let (corners, triangles) = by_tile.entry(tile).or_default();
        let first = corners.len() as u32;
        corners.extend([a, b, c]);
        triangles.push([first, first + 1, first + 2]);
    }
    by_tile.into_values().collect()
}

/// [`meshes`] as colliders. Building one sorts its triangles into a search tree, which for a
/// whole battleground takes seconds: fit for a background thread.
pub fn colliders(set: &CollisionSet) -> Vec<Collider> {
    meshes(set)
        .into_iter()
        .map(|(corners, triangles)| Collider::trimesh(corners, triangles))
        .collect()
}

/// Puts built colliders in the world, fixed in place and marked as the set's; says how many.
pub fn spawn_colliders(commands: &mut Commands, colliders: Vec<Collider>) -> usize {
    let count = colliders.len();
    for collider in colliders {
        commands.spawn((
            RigidBody::Static,
            collider,
            Transform::default(),
            SetCollider,
        ));
    }
    count
}

/// Keeps every collider that is not the set's out of a body's way. The engine under the
/// simulator makes colliders of its own for the world it draws, by rules close to ours but not
/// the same; they stay, for the engine uses them, and go on the list of what a mover's trace
/// passes through.
pub fn exclude_engine_colliders(
    added: Query<Entity, (Added<Collider>, Without<SetCollider>)>,
    mut removed: RemovedComponents<Collider>,
    mut exclusions: ResMut<MoverTraceExclusions>,
) {
    if added.is_empty() && removed.is_empty() {
        return;
    }
    for entity in removed.read() {
        exclusions.0.remove(&entity);
    }
    for entity in &added {
        exclusions.0.insert(entity);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use benilla_assets::coords::{bevy_to_wow, wow_to_bevy};
    use bgjs_collision::{CollisionSet, Confidence, FaceClass, Source, SourceKind};

    use super::*;
    use crate::consts::{RUN_SPEED, WALK_SPEED};
    use crate::testkit;
    use crate::{body_shape, step, Body, Intent};

    /// A windowless world holding the demo scene's colliders.
    fn demo_world() -> App {
        let mut app = testkit::empty_world();
        let built = colliders(&CollisionSet::demo());
        let mut commands = app.world_mut().commands();
        let spawned = spawn_colliders(&mut commands, built);
        assert!(spawned > 0);
        app.world_mut().flush();
        app.update();
        app
    }

    /// Puts a body at `from` (WoW yards), lets it settle, runs it along `toward` (a WoW
    /// direction) for `steps` simulated frames at 60 a second, and says where it ends (WoW).
    fn walk(app: &mut App, from: [f32; 3], toward: [f32; 3], steps: usize) -> [f32; 3] {
        testkit::run(app, move |world| {
            let shape = body_shape();
            let tick = Duration::from_secs_f32(1.0 / 60.0);
            let mut body = Body::at(wow_to_bevy(from));
            for _ in 0..30 {
                step(&mut body, world, &shape, &Intent::default(), tick);
            }
            let run = Intent {
                dir: wow_to_bevy(toward),
                speed: RUN_SPEED,
                jump: false,
                nudge_speed: WALK_SPEED,
            };
            for _ in 0..steps {
                step(&mut body, world, &shape, &run, tick);
            }
            bevy_to_wow(body.pos)
        })
    }

    /// Puts a body at `from` (WoW yards), lets it settle, runs it north at `speed`, jumps once
    /// it is as far north as `jump_at`, and says where it is (WoW) a tenth of a second after it
    /// first stands again.
    fn run_north_and_jump(app: &mut App, from: [f32; 3], speed: f32, jump_at: f32) -> [f32; 3] {
        testkit::run(app, move |world| {
            let shape = body_shape();
            let tick = Duration::from_secs_f32(1.0 / 60.0);
            let mut body = Body::at(wow_to_bevy(from));
            for _ in 0..30 {
                step(&mut body, world, &shape, &Intent::default(), tick);
            }
            let mut run = Intent {
                dir: wow_to_bevy([1.0, 0.0, 0.0]),
                speed,
                jump: false,
                nudge_speed: WALK_SPEED,
            };
            let mut jumped = false;
            let mut after_landing = 6;
            for _ in 0..600 {
                run.jump = !jumped && bevy_to_wow(body.pos)[0] >= jump_at;
                let outcome = step(&mut body, world, &shape, &run, tick);
                jumped |= outcome.jumped;
                if jumped && outcome.grounded && !outcome.jumped {
                    after_landing -= 1;
                    if after_landing == 0 {
                        break;
                    }
                }
            }
            assert!(jumped, "never got as far north as {jump_at}");
            bevy_to_wow(body.pos)
        })
    }

    #[test]
    fn the_practice_crates_are_walked_onto_jumped_onto_or_out_of_reach() {
        let mut app = demo_world();
        // The crates stand at x -8..-5: 0.9 yd tall over y -27..-24, 1.5 over y -32..-29, 1.9
        // over y -37..-34, 2.4 over y -42..-39.
        let low = walk(&mut app, [-11.0, -25.5, 0.05], [1.0, 0.0, 0.0], 40);
        assert!(
            (low[2] - 0.9).abs() < 0.06,
            "walked onto the low one: {low:?}"
        );

        let middle = walk(&mut app, [-11.0, -30.5, 0.05], [1.0, 0.0, 0.0], 60);
        assert!(middle[0] < -8.0 && middle[2] < 0.06, "no step: {middle:?}");
        let middle = run_north_and_jump(&mut app, [-14.0, -30.5, 0.05], RUN_SPEED, -10.8);
        assert!((middle[2] - 1.5).abs() < 0.06, "jumped onto: {middle:?}");

        // Out of reach however the jump is timed: early, or so that it peaks against the side.
        for jump_at in [-11.6, -10.8, -9.8] {
            let tall = run_north_and_jump(&mut app, [-14.0, -40.5, 0.05], RUN_SPEED, jump_at);
            assert!(
                tall[0] < -8.0 && tall[2] < 0.06,
                "jumping at {jump_at}: {tall:?}"
            );
        }
    }

    /// What this kernel does today, which nobody has yet checked against the game: a jump that
    /// peaks against the side of a ledge 1.9 yd tall, a quarter of a yard above the 1.64 the
    /// feet rise, ends on top of it. The body's rounded foot finds the edge within reach at the
    /// peak, and stands, and steps up. A jump that peaks before the ledge does not.
    #[test]
    fn a_jump_peaking_against_a_ledge_a_little_too_tall_still_mounts_it_uncalibrated() {
        let mut app = demo_world();
        let peaking = run_north_and_jump(&mut app, [-14.0, -35.5, 0.05], RUN_SPEED, -10.8);
        assert!((peaking[2] - 1.9).abs() < 0.06, "at the side: {peaking:?}");
        let early = run_north_and_jump(&mut app, [-14.0, -35.5, 0.05], RUN_SPEED, -11.6);
        assert!(early[0] < -8.0 && early[2] < 0.06, "early: {early:?}");
    }

    #[test]
    fn the_practice_gap_is_crossed_with_rocket_boots_and_not_without() {
        let mut app = demo_world();
        // Two decks two yards up, x -13..-3 and 3..13 over y -56..-48.
        let short = run_north_and_jump(&mut app, [-11.0, -52.0, 2.05], RUN_SPEED, -4.0);
        assert!(short[2] < 0.06 && short[0] < 3.0, "into the gap: {short:?}");
        let over = run_north_and_jump(&mut app, [-11.0, -52.0, 2.05], RUN_SPEED * 1.7, -4.0);
        assert!(
            (over[2] - 2.0).abs() < 0.06 && over[0] > 3.0,
            "across: {over:?}"
        );
    }

    #[test]
    fn the_practice_tower_holds_a_body_twenty_yards_up() {
        let mut app = demo_world();
        // The tower stands over x -18..-10, y -70..-62.
        let end = walk(&mut app, [-14.0, -66.0, 20.5], [0.0; 3], 0);
        assert!((end[2] - 20.0).abs() < 0.06, "came to rest at {}", end[2]);
    }

    /// Runs a body north off the practice tower and says where it stands when it has come
    /// down (WoW), and how long the fall took in seconds.
    fn off_the_tower(app: &mut App, speed: f32, slow_fall: bool) -> ([f32; 3], f32) {
        testkit::run(app, move |world| {
            let shape = body_shape();
            let tick = Duration::from_secs_f32(1.0 / 60.0);
            let mut body = Body::at(wow_to_bevy([-14.0, -66.0, 20.05]));
            body.slow_fall = slow_fall;
            let run = Intent {
                dir: wow_to_bevy([1.0, 0.0, 0.0]),
                speed,
                jump: false,
                nudge_speed: WALK_SPEED,
            };
            let mut falling = 0;
            for _ in 0..1200 {
                let outcome = step(&mut body, world, &shape, &run, tick);
                if !outcome.grounded {
                    falling += 1;
                } else if falling > 0 {
                    break;
                }
            }
            (bevy_to_wow(body.pos), falling as f32 / 60.0)
        })
    }

    #[test]
    fn a_run_off_the_practice_tower_comes_down_in_the_yard() {
        let mut app = demo_world();
        // Twenty yards of free fall take 1.44 s; held to 7 yd/s it is about twice that.
        let (free, free_time) = off_the_tower(&mut app, RUN_SPEED, false);
        assert!(free[2].abs() < 0.06 && free[0] < 40.0, "free: {free:?}");
        assert!(
            (free_time - 1.44).abs() < 0.08,
            "free fall took {free_time}"
        );
        let (slow, slow_time) = off_the_tower(&mut app, RUN_SPEED, true);
        assert!(slow[2].abs() < 0.06 && slow[0] < 40.0, "slowed: {slow:?}");
        assert!(
            (slow_time - 3.04).abs() < 0.1,
            "slowed, it took {slow_time}"
        );
        // And with rocket boots on as well, the furthest the shipped effects carry a body.
        let (far, _) = off_the_tower(&mut app, RUN_SPEED * 1.7, true);
        assert!(
            far[2].abs() < 0.06 && far[0] < 40.0,
            "boots and cloak: {far:?}"
        );
    }

    #[test]
    fn the_demo_ground_holds_a_body() {
        let mut app = demo_world();
        let end = walk(&mut app, [0.0, 0.0, 1.0], [0.0; 3], 0);
        assert!(end[2].abs() < 0.06, "came to rest at height {}", end[2]);
    }

    #[test]
    fn the_demo_air_wall_and_crate_block_from_outside() {
        let mut app = demo_world();
        // The air wall stands at y = 16 and faces east; two seconds of running west from y = 12
        // would end at 26.
        let end = walk(&mut app, [0.0, 12.0, 0.05], [0.0, 1.0, 0.0], 120);
        assert!(end[1] < 16.0 && end[1] > 15.0, "ended at y = {}", end[1]);

        // The crate is [-8, -12, 0]..[-5, -9, 3]: three yards tall, so not a step.
        let from_south = walk(&mut app, [-11.0, -10.5, 0.05], [1.0, 0.0, 0.0], 120);
        assert!(
            from_south[0] < -8.0,
            "from the south: x = {}",
            from_south[0]
        );
        let from_north = walk(&mut app, [-2.0, -10.5, 0.05], [-1.0, 0.0, 0.0], 120);
        assert!(
            from_north[0] > -5.0,
            "from the north: x = {}",
            from_north[0]
        );
        let from_east = walk(&mut app, [-6.5, -15.0, 0.05], [0.0, 1.0, 0.0], 120);
        assert!(from_east[1] < -12.0, "from the east: y = {}", from_east[1]);
        let from_west = walk(&mut app, [-6.5, -6.0, 0.05], [0.0, -1.0, 0.0], 120);
        assert!(from_west[1] > -9.0, "from the west: y = {}", from_west[1]);
    }

    #[test]
    fn the_demo_gentle_slope_is_climbed_and_the_steep_one_is_not() {
        let mut app = demo_world();
        // The 30° slope rises north from x = 2 over y -16..-10; the 60° one over y -8..-2.
        let gentle = walk(&mut app, [0.0, -13.0, 0.05], [1.0, 0.0, 0.0], 60);
        assert!(gentle[2] > 1.5, "climbed to {}", gentle[2]);
        let steep = walk(&mut app, [0.0, -5.0, 0.05], [1.0, 0.0, 0.0], 60);
        assert!(steep[2] < 0.7, "got {} up the steep one", steep[2]);
    }

    #[test]
    fn a_face_without_area_makes_no_triangle() {
        let mut set = CollisionSet::new("test");
        let source = Source {
            kind: SourceKind::Terrain,
            model: String::new(),
            unique_id: 0,
            tile: (32, 32),
            part: 0,
        };
        let good = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let point = [[2.0, 2.0, 0.0]; 3];
        let line = [[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [2.0, 2.0, 0.0]];
        set.push(
            source,
            Confidence::Verified,
            [good, point, line]
                .into_iter()
                .enumerate()
                .map(|(i, t)| (i as u32, t, FaceClass::Ground)),
        );
        let built = meshes(&set);
        assert_eq!(built.len(), 1);
        assert_eq!(built[0].1.len(), 1, "one triangle with area");
        // And it is wound as the set winds it, in Bevy's axes.
        let [a, b, c] = built[0].1[0].map(|i| built[0].0[i as usize]);
        assert_eq!([a, b, c], good.map(wow_to_bevy));
    }

    #[test]
    fn faces_are_gathered_by_the_tile_they_came_from() {
        let mut set = CollisionSet::new("test");
        for (n, tile) in [(32, 32), (32, 33), (32, 32)].into_iter().enumerate() {
            let at = n as f32 * 10.0;
            set.push(
                Source {
                    kind: SourceKind::Terrain,
                    model: String::new(),
                    unique_id: n as u32,
                    tile,
                    part: 0,
                },
                Confidence::Verified,
                [(
                    0,
                    [[at, 0.0, 0.0], [at + 1.0, 0.0, 0.0], [at, 1.0, 0.0]],
                    FaceClass::Ground,
                )],
            );
        }
        let built = meshes(&set);
        let mut sizes: Vec<usize> = built.iter().map(|(_, tris)| tris.len()).collect();
        sizes.sort_unstable();
        assert_eq!(sizes, [1, 2]);
        assert_eq!(colliders(&set).len(), 2);
    }

    #[test]
    fn only_the_sets_colliders_stop_a_body() {
        let mut app = testkit::empty_world();
        app.add_systems(Update, exclude_engine_colliders);
        // A floor that is not the set's, as the engine under the simulator makes for itself.
        let engine = testkit::spawn(&mut app, &testkit::flat(20.0));
        app.update();
        let fell_to = walk(&mut app, [0.0, 0.0, 1.0], [0.0; 3], 60)[2];
        assert!(fell_to < -1.0, "fell through it to {fell_to}");

        // The set's own floor, a yard lower, does hold it.
        let lower: Vec<_> = testkit::level(-20.0, 20.0, -20.0, 20.0, -1.0);
        let ours = testkit::spawn(&mut app, &lower);
        app.world_mut().entity_mut(ours).insert(SetCollider);
        app.update();
        let rests_at = walk(&mut app, [0.0, 0.0, 1.0], [0.0; 3], 120)[2];
        assert!((rests_at + 1.0).abs() < 0.06, "rests at {rests_at}");
        let listed = |app: &App| app.world().resource::<MoverTraceExclusions>().0.clone();
        assert!(listed(&app).contains(&engine) && !listed(&app).contains(&ours));

        // An engine collider that goes away leaves the list.
        app.world_mut().entity_mut(engine).despawn();
        app.update();
        assert!(listed(&app).is_empty());
    }

    #[test]
    fn a_collider_made_from_the_set_is_static_and_marked() {
        let mut app = demo_world();
        let mut marked = app
            .world_mut()
            .query_filtered::<&RigidBody, (With<SetCollider>, With<Collider>)>();
        let bodies: Vec<_> = marked.iter(app.world()).collect();
        assert!(!bodies.is_empty());
        assert!(bodies.iter().all(|b| matches!(b, RigidBody::Static)));
    }
}
