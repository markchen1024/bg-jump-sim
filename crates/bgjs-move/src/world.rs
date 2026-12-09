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

    use avian3d::prelude::*;
    use benilla_assets::coords::{bevy_to_wow, wow_to_bevy};
    use benilla_world::collision::MoverTraceExclusions;
    use bevy::prelude::*;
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
