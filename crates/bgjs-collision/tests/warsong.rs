//! Warsong Gulch from a real 1.12.1 `Data` folder. Skipped when there is none. What these print
//! is Blizzard's data: read it, never commit it.

use std::collections::BTreeSet;

use bgjs_collision::{CollisionSet, Scope};

const WARSONG: u32 = 489;

#[test]
fn warsong_gulch_loads() {
    let data = benilla_formats::wow_data_or_skip!();
    let mut chain = benilla_formats::open_chain(&data).unwrap();
    let dir = bgjs_collision::map_dir(&mut chain, WARSONG).unwrap();
    let set = CollisionSet::load(&mut chain, &dir, Scope::WholeMap).unwrap();
    // Both bases at the least.
    assert!(set.stats.tiles >= 1 && set.stats.wmo_instances >= 2);
    assert!(set.stats.faces_by_class[0] > 0 && set.stats.faces_by_class[1] > 0);
    assert!(set
        .faces
        .iter()
        .all(|f| f.v.iter().flatten().all(|c| c.is_finite())));
    assert!(set.stats.failed.is_empty(), "{:?}", set.stats.failed);
    eprintln!("{:#?}", set.stats);
}

/// Warsong Gulch with the buildings and props of today's client, from a folder `bgjs-today`
/// wrote (`BGJS_TODAY`). Skipped when there is none.
#[test]
fn warsong_gulch_loads_with_todays_buildings_and_props() {
    let data = benilla_formats::wow_data_or_skip!();
    let Some(folder) = std::env::var_os("BGJS_TODAY").filter(|f| !f.is_empty()) else {
        eprintln!("skipped: BGJS_TODAY names no folder of today's files");
        return;
    };
    let mut chain = benilla_formats::open_chain(&data).unwrap();
    let dir = bgjs_collision::map_dir(&mut chain, WARSONG).unwrap();
    let mut folder = bgjs_collision::today::Folder::open(folder.as_ref()).unwrap();
    let set =
        CollisionSet::load_with(&mut chain, &dir, Scope::WholeMap, Some(&mut folder)).unwrap();
    let stats = &set.stats;
    assert_eq!(set.objects_of.as_deref(), Some(folder.note.as_str()));
    // Both bases at the least, with their groups, and props on the map and inside buildings.
    assert!(stats.wmo_instances >= 2 && stats.wmo_groups >= stats.wmo_instances);
    assert!(stats.map_doodads > 0 && stats.wmo_doodads > 0);
    // The folder has every file its own files ask for, and each of them is read.
    assert!(stats.missing.is_empty(), "{:?}", stats.missing);
    assert!(stats.failed.is_empty(), "{:?}", stats.failed);
    assert_eq!((stats.placements_passed_over, stats.malformed_bsp), (0, 0));
    // Each tile's ground was held against today's; what that found is printed, not asserted.
    assert_eq!(stats.ground_unchecked, 0);
    eprintln!("{stats:#?}");
}

/// Our terrain faces are the ones benilla draws: per chunk, the same triangles as its index
/// buffer, whatever the order.
#[test]
fn our_terrain_faces_are_the_ones_benilla_draws() {
    let data = benilla_formats::wow_data_or_skip!();
    let mut chain = benilla_formats::open_chain(&data).unwrap();
    let dir = bgjs_collision::map_dir(&mut chain, WARSONG).unwrap();
    let tiles = benilla_formats::MapTiles::load(&mut chain, &dir).unwrap();
    let (tx, ty) = tiles.existing_in_radius(0.0, 0.0, 64)[0];
    let tile = benilla_formats::load_tile_mesh(&mut chain, &dir, tx, ty).unwrap();
    let key = |t: [[f32; 3]; 3]| {
        let mut k = t.map(|v| v.map(f32::to_bits));
        k.sort();
        k
    };
    for chunk in &tile.chunks {
        let ours: BTreeSet<_> =
            bgjs_collision::terrain::chunk_triangles(&chunk.positions, chunk.holes)
                .into_iter()
                .map(|(_, t)| key(t))
                .collect();
        let theirs: BTreeSet<_> = chunk
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|i| key(i.map(|i| chunk.positions[i as usize])))
            .collect();
        assert_eq!(ours, theirs, "chunk {} {}", chunk.index_x, chunk.index_y);
    }
}
