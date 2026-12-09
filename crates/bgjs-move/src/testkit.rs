//! A world with no window, for tests: triangles to collide with and a way to run a step in it.

use avian3d::prelude::*;
use benilla_world::collision::WorldCollision;
use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;

/// Three corners in Bevy's axes. A face blocks only the side its winding turns toward.
pub type Tri = [Vec3; 3];

/// A headless app holding `tris` as one static collider, its query trees already built.
pub fn world(tris: &[Tri]) -> App {
    let mut app = empty_world();
    spawn(&mut app, tris);
    app.update();
    app
}

/// A headless app with the physics the mover's queries need and nothing to collide with yet.
pub fn empty_world() -> App {
    let mut app = App::new();
    // `WorldCollision` reads the mover's trace exclusions, which benilla's world plugins insert.
    app.init_resource::<benilla_world::collision::MoverTraceExclusions>();
    // avian's collider backend reads `Assets<Mesh>` and `SceneSpawner` even without meshes.
    app.add_plugins((
        MinimalPlugins,
        bevy::transform::TransformPlugin,
        bevy::asset::AssetPlugin::default(),
        bevy::scene::ScenePlugin,
        PhysicsPlugins::new(bevy::app::PostUpdate),
    ));
    app.init_asset::<Mesh>();
    // What `App::run` does before its first frame, and `update` alone does not: the physics
    // plugins add resources of their own there, which a second frame's step reads.
    app.finish();
    app.cleanup();
    app
}

/// Adds `tris` as one static collider; the caller updates the app before querying.
pub fn spawn(app: &mut App, tris: &[Tri]) -> Entity {
    let verts: Vec<Vec3> = tris.iter().flatten().copied().collect();
    let indices: Vec<[u32; 3]> = (0..tris.len() as u32)
        .map(|i| [3 * i, 3 * i + 1, 3 * i + 2])
        .collect();
    app.world_mut()
        .spawn((
            RigidBody::Static,
            Collider::trimesh(verts, indices),
            Transform::default(),
        ))
        .id()
}

/// Runs `f` with the world's collision query.
pub fn run<T: Send + Sync + 'static>(
    app: &mut App,
    f: impl FnOnce(&WorldCollision<'_, '_>) -> T + Send + Sync + 'static,
) -> T {
    let mut f = Some(f);
    app.world_mut()
        .run_system_once(move |world: WorldCollision| (f.take().expect("run once"))(&world))
        .expect("the collision query's parameters are all in the test world")
}

/// A quad as two faces whose front is the side that sees `a, b, c, d` anticlockwise.
pub fn quad(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> [Tri; 2] {
    [[a, b, c], [a, c, d]]
}

/// Level ground at height 0, `half` yards each way from the origin, facing up.
pub fn flat(half: f32) -> Vec<Tri> {
    level(-half, half, -half, half, 0.0)
}

/// Level ground at height `y` over `x0..x1`, `z0..z1`, facing up.
pub fn level(x0: f32, x1: f32, z0: f32, z1: f32, y: f32) -> Vec<Tri> {
    quad(
        Vec3::new(x0, y, z0),
        Vec3::new(x0, y, z1),
        Vec3::new(x1, y, z1),
        Vec3::new(x1, y, z0),
    )
    .to_vec()
}

/// Ground south of `z = 0` (+Z), a riser at `z = 0` facing south, and ground `height` up north
/// of it. A body walking north (−Z) meets the riser's front.
pub fn ledge(height: f32) -> Vec<Tri> {
    const W: f32 = 10.0;
    let mut tris = level(-W, W, 0.0, 20.0, 0.0);
    tris.extend(quad(
        Vec3::new(-W, 0.0, 0.0),
        Vec3::new(W, 0.0, 0.0),
        Vec3::new(W, height, 0.0),
        Vec3::new(-W, height, 0.0),
    ));
    tris.extend(level(-W, W, -20.0, 0.0, height));
    tris
}

/// Ground south of `z = 0` and a slope of `degrees` rising 10 yards to the north from there.
pub fn ramp(degrees: f32) -> Vec<Tri> {
    const W: f32 = 10.0;
    const RISE: f32 = 10.0;
    let run = RISE / degrees.to_radians().tan();
    let mut tris = level(-W, W, 0.0, 20.0, 0.0);
    tris.extend(quad(
        Vec3::new(-W, 0.0, 0.0),
        Vec3::new(W, 0.0, 0.0),
        Vec3::new(W, RISE, -run),
        Vec3::new(-W, RISE, -run),
    ));
    tris
}
