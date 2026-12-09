//! The collision overlay: the set's faces drawn over the world, or by themselves.

pub mod mesh;

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::camera::{ClearColorConfig, Projection};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;

use benilla_world::view::WorldCamera;

use bgjs_collision::FaceClass;

use crate::load::CollisionWorld;
use crate::style::{Opacity, OverlayStyle};

/// One tile's mesh of the overlay.
#[derive(Component)]
pub struct OverlayPart;

/// The camera that draws the collision faces alone, with the world's own camera switched off.
/// benilla draws its world only into cameras marked `WorldCamera`, so this one sees none of it.
#[derive(Component)]
pub struct OverlayCamera;

/// How far the overlay is pulled toward the camera in depth, in steps of the depth buffer, so a
/// face lying on the surface it came from is drawn in front of it. The ground asks for next to
/// nothing: its overlay goes through the same arithmetic as the ground. A building asks for
/// thousands of steps. benilla pulls each of a building's batches forward by its place in the
/// file, works its depth out relative to the camera where Bevy does not, and places its corners
/// on the graphics card where the overlay's are placed here. The test below sizes the number for
/// a camera a yard off a wall. The pull is a share of the distance, a fifth of a yard at a
/// hundred yards, so from far off a face just behind a surface shows through it.
///
/// Each class adds one more, in [`FaceClass`] order: Bevy draws see-through meshes back to front
/// by their bounds' centre plus this number, and the overlay's parts carry no bounds, so where
/// two classes overlap they blend ground first and fence last on every tile and from every side.
/// An air wall is never tinted by the ground behind it.
pub const OVERLAY_DEPTH_BIAS: f32 = 16384.0;

/// The render layer of the faces-only view; the world is on layer 0.
const FACES_ONLY_LAYER: usize = 1;

/// What is behind the faces when the world is not drawn.
const FACES_ONLY_BACKDROP: Color = Color::srgb(0.08, 0.08, 0.10);

#[derive(Resource)]
struct OverlayMaterials {
    /// By [`FaceClass`] discriminant.
    over_world: [Handle<StandardMaterial>; 4],
    faces_only: Handle<StandardMaterial>,
}

/// Whether the style asks for the collision faces alone, with the world not drawn.
pub fn faces_only(style: &OverlayStyle) -> bool {
    style.on && style.opacity == Opacity::Solid
}

/// A colour of the world pass's lane as the faces-only camera must be given it. The world
/// camera works in sRGB values and decodes once at the end of its frame; a plain camera takes
/// linear values, so the same number there would show brighter.
pub fn to_plain_lane(rgba: [f32; 4]) -> [f32; 4] {
    let c = Color::srgba(rgba[0], rgba[1], rgba[2], rgba[3]).to_linear();
    [c.red, c.green, c.blue, c.alpha]
}

pub struct OverlayPlugin;

impl Plugin for OverlayPlugin {
    fn build(&self, app: &mut App) {
        // `BGJS_STYLE` sets the style a run opens with, in `OverlayStyle::from_spec`'s terms.
        let style = std::env::var("BGJS_STYLE")
            .map(|spec| OverlayStyle::from_spec(&spec))
            .unwrap_or_default();
        app.insert_resource(style)
            .add_systems(Startup, setup)
            .add_systems(Update, (crate::keys::overlay_keys, rebuild_overlay).chain())
            .add_systems(
                PostUpdate,
                follow_world_camera.before(TransformSystems::Propagate),
            );
    }
}

fn setup(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    // Unlit and two-sided: a face is drawn the same from either side, in its own colour.
    let plain = StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        cull_mode: None,
        ..default()
    };
    commands.insert_resource(OverlayMaterials {
        over_world: FaceClass::ALL.map(|class| {
            materials.add(StandardMaterial {
                alpha_mode: AlphaMode::Blend,
                depth_bias: OVERLAY_DEPTH_BIAS + class as u8 as f32,
                ..plain.clone()
            })
        }),
        faces_only: materials.add(plain),
    });
    commands.spawn((
        Camera3d::default(),
        Camera {
            order: 1,
            is_active: false,
            clear_color: ClearColorConfig::Custom(FACES_ONLY_BACKDROP),
            ..default()
        },
        Tonemapping::None,
        RenderLayers::layer(FACES_ONLY_LAYER),
        OverlayCamera,
    ));
}

/// Rebuilds the overlay's meshes when the collision set arrives or the style changes.
fn rebuild_overlay(
    mut commands: Commands,
    world: Option<Res<CollisionWorld>>,
    style: Res<OverlayStyle>,
    materials: Option<Res<OverlayMaterials>>,
    mut meshes: ResMut<Assets<Mesh>>,
    parts: Query<Entity, With<OverlayPart>>,
) {
    let (Some(world), Some(materials)) = (world, materials) else {
        return;
    };
    if !(world.is_changed() || style.is_changed()) {
        return;
    }
    for part in &parts {
        commands.entity(part).despawn();
    }
    let alone = faces_only(&style);
    for bucket in mesh::build_buckets(&world.0, &style) {
        let colors: Vec<[f32; 4]> = if alone {
            bucket.colors.into_iter().map(to_plain_lane).collect()
        } else {
            bucket.colors
        };
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, bucket.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        let (material, layer) = if alone {
            (materials.faces_only.clone(), FACES_ONLY_LAYER)
        } else {
            (materials.over_world[bucket.class as usize].clone(), 0)
        };
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material),
            RenderLayers::layer(layer),
            // With no bounds of its own a mesh sorts by its origin, which every part shares, so
            // the per-class bias alone decides the order see-through parts blend in.
            NoFrustumCulling,
            OverlayPart,
        ));
    }
}

/// The world's own camera, apart from the faces-only one.
type WorldCameraQuery<'w, 's> = Query<
    'w,
    's,
    (&'static mut Camera, &'static Transform, &'static Projection),
    (With<WorldCamera>, Without<OverlayCamera>),
>;

/// Keeps the faces-only camera where the world camera is, and has exactly one of them draw.
fn follow_world_camera(
    style: Res<OverlayStyle>,
    mut world_cam: WorldCameraQuery,
    mut own: Query<(&mut Camera, &mut Transform, &mut Projection), With<OverlayCamera>>,
) {
    let (Ok((mut world_cam, world_at, world_lens)), Ok((mut own, mut at, mut lens))) =
        (world_cam.single_mut(), own.single_mut())
    else {
        return;
    };
    let alone = faces_only(&style);
    if world_cam.is_active == alone {
        world_cam.is_active = !alone;
    }
    if own.is_active != alone {
        own.is_active = alone;
    }
    if alone {
        *at = *world_at;
        *lens = world_lens.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use bevy::math::{Mat3, Mat4};

    #[test]
    fn the_world_is_left_out_only_for_solid_faces_that_are_on() {
        let solid = OverlayStyle {
            opacity: Opacity::Solid,
            ..Default::default()
        };
        assert!(faces_only(&solid));
        assert!(!faces_only(&OverlayStyle::default()));
        // With the overlay off there is nothing to show but the world.
        assert!(!faces_only(&OverlayStyle { on: false, ..solid }));
    }

    /// One step of the depth buffer at a depth, which is what one unit of a material's
    /// `depth_bias` moves a face by.
    fn depth_step(depth: f32) -> f32 {
        f32::from_bits(depth.to_bits() + 1) - depth
    }

    /// How deep Bevy draws a point of a plain mesh, as the overlay's are: `clip_from_world × p`.
    fn depth_of_the_overlay(clip_from_world: &Mat4, p: Vec3) -> f32 {
        let c = *clip_from_world * p.extend(1.0);
        c.z / c.w
    }

    /// How deep benilla draws the same point of a building (`wow_model.wgsl`, `static_gx.wgsl`):
    /// taken relative to the camera first, then pulled forward by one step for each batch before
    /// its own in the file.
    fn depth_of_a_building(
        view_from_world: &Mat4,
        clip_from_view: &Mat4,
        p: Vec3,
        cam: Vec3,
        batch: f32,
    ) -> f32 {
        let c = *clip_from_view * (Mat3::from_mat4(*view_from_world) * (p - cam)).extend(1.0);
        c.z * (1.0 + batch * f32::EPSILON) / c.w
    }

    #[test]
    fn a_face_lying_on_a_building_is_drawn_in_front_of_it() {
        // The camera is this far off the plane of a wall, and the wall is the last of this many
        // batches. The overlay's corners are worked out here and the building's on the graphics
        // card, so they may sit this many steps of a coordinate apart on each axis: the figure
        // benilla measured for its own marks on the ground (`Rung::DECAL_RASTER`).
        const CLOSEST: f32 = 1.0;
        const MOST_BATCHES: f32 = 256.0;
        const CORNER_STEPS_APART: f32 = 3.0;

        // A wall in Warsong Gulch that faces +X, in Bevy's axes.
        let on_wall = benilla_assets::coords::wow_to_bevy(crate::camera::WARSONG_MIDFIELD);
        let cam = on_wall + Vec3::X * CLOSEST;
        let lens = Mat4::perspective_infinite_reverse_rh(
            benilla_world::view::world_fovy(16.0 / 9.0),
            16.0 / 9.0,
            benilla_world::view::NEARCLIP_DEFAULT,
        );
        // Seen from the plane's own side the wall's depth differs by its offset over the
        // camera's distance from the plane, whichever way the camera looks along it.
        let apart = CORNER_STEPS_APART * depth_step(on_wall.x.abs()) / CLOSEST;

        let mut worst = f32::MIN;
        // Points of the wall from under the camera out to four hundred yards, the camera
        // turned to each in turn and to one side of it.
        for ring in 0..60 {
            let reach = 0.37 * 1.125_f32.powi(ring);
            for spoke in 0..16 {
                let turn = spoke as f32 * std::f32::consts::FRAC_PI_8 + ring as f32 * 0.11;
                let p = on_wall + Vec3::new(0.0, turn.sin(), turn.cos()) * reach;
                for aside in [0.0, 0.31, -0.27] {
                    let target = p + Vec3::new(0.0, turn.cos(), -turn.sin()) * reach * aside;
                    let view_from_world = Mat4::look_at_rh(cam, target, Vec3::Y);
                    let clip_from_world = lens * view_from_world;
                    let overlay = depth_of_the_overlay(&clip_from_world, p);
                    let building =
                        depth_of_a_building(&view_from_world, &lens, p, cam, MOST_BATCHES)
                            * (1.0 + apart);
                    worst = worst.max((building - overlay) / depth_step(overlay));
                }
            }
        }
        assert!(
            worst <= OVERLAY_DEPTH_BIAS,
            "a building's own face is drawn up to {worst:.0} steps in front of the overlay's, \
             which is pulled forward by only {OVERLAY_DEPTH_BIAS}"
        );
        // The pull is a share of the distance. Past a fifth of a yard at a hundred yards, a face
        // well behind a wall would show through it from across the map.
        let pull_at_100_yards = 100.0 * (OVERLAY_DEPTH_BIAS + 3.0) * f32::EPSILON;
        assert!(pull_at_100_yards <= 0.2, "{pull_at_100_yards} yd at 100 yd");
    }

    #[test]
    fn a_plain_camera_is_given_the_decoded_colour() {
        let c = to_plain_lane([0.0, 0.5, 1.0, 0.35]);
        assert_eq!((c[0], c[2], c[3]), (0.0, 1.0, 0.35));
        // sRGB one half is about 0.214 linear.
        assert!((c[1] - 0.214).abs() < 2e-3);
    }
}
