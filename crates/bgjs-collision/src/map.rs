//! A whole map's collision set, assembled from its tiles: terrain, fences, buildings and props,
//! each placed with the transform benilla draws it with.

use std::collections::{HashMap, HashSet};

use anyhow::{anyhow, bail, Context};
use bevy::prelude::{Transform, Vec3};

use benilla_assets::coords::{bevy_to_wow, placement_rotation, wmo_doodad_local, wow_to_bevy};
use benilla_formats::{
    load_map_catalog, load_tile_mesh, parse_wmo_root, Chain, Doodad, MapTiles, WmoInstance,
};

use crate::face::{Confidence, FaceClass, Source, SourceKind};
use crate::m2::{m2_hull, m2_path, Drawn, Hull};
use crate::set::{CollisionSet, LoadStats, Part};
use crate::terrain::{chunk_triangles, fence_triangles};
use crate::today::{self, Folder};
use crate::wmo::group_faces;

/// The most tiles a whole-map load takes. A battleground is a handful; a continent is hundreds.
pub const WHOLE_MAP_TILE_LIMIT: usize = 64;

/// How much of a map to load.
#[derive(Clone, Copy, Debug)]
pub enum Scope {
    /// Every tile, refused for a map of more than [`WHOLE_MAP_TILE_LIMIT`].
    WholeMap,
    /// The tiles within `radius_tiles` of a point in WoW world yards.
    Around { wow_xy: [f32; 2], radius_tiles: u32 },
    /// The whole map when it is small enough, else around the point.
    Auto { wow_xy: [f32; 2], radius_tiles: u32 },
}

/// The folder name of a map under `World\Maps`, from `Map.dbc`.
pub fn map_dir(chain: &mut Chain, map_id: u32) -> anyhow::Result<String> {
    let catalog = load_map_catalog(chain).context("reading Map.dbc")?;
    catalog
        .directory(map_id)
        .map(str::to_string)
        .ok_or_else(|| anyhow!("Map.dbc has no map {map_id}"))
}

/// A point in a model's own space (WoW axes) to WoW world yards, through the Bevy-space
/// transform benilla places that model with.
pub fn place(local: [f32; 3], world: &Transform) -> [f32; 3] {
    bevy_to_wow(world.transform_point(wow_to_bevy(local)))
}

/// What `scope` means for a map of `n_tiles`: never [`Scope::Auto`].
pub(crate) fn resolve_scope(n_tiles: usize, scope: Scope) -> anyhow::Result<Scope> {
    let fits = n_tiles <= WHOLE_MAP_TILE_LIMIT;
    match scope {
        Scope::WholeMap if fits => Ok(Scope::WholeMap),
        Scope::WholeMap => bail!(
            "the map has {n_tiles} terrain tiles, more than the {WHOLE_MAP_TILE_LIMIT} a \
             whole-map load takes; load around a point instead"
        ),
        Scope::Auto { .. } if fits => Ok(Scope::WholeMap),
        Scope::Auto {
            wow_xy,
            radius_tiles,
        } => Ok(Scope::Around {
            wow_xy,
            radius_tiles,
        }),
        around @ Scope::Around { .. } => Ok(around),
    }
}

/// A terrain tile's place on the 64 × 64 grid.
type Tile = (u32, u32);

/// The tiles a load takes out of a map's `all`, and the part of the map they are when they are
/// not all of it. `near` gives the map's tiles within so many tiles of a point.
pub(crate) fn choose_tiles(
    map_dir: &str,
    all: Vec<Tile>,
    near: impl FnOnce([f32; 2], u32) -> Vec<Tile>,
    scope: Scope,
) -> anyhow::Result<(Vec<Tile>, Option<Part>)> {
    let Scope::Around {
        wow_xy,
        radius_tiles,
    } = resolve_scope(all.len(), scope)?
    else {
        return Ok((all, None));
    };
    let tiles = near(wow_xy, radius_tiles);
    if tiles.is_empty() {
        bail!(
            "map {map_dir} has no terrain within {radius_tiles} tiles of ({}, {})",
            wow_xy[0],
            wow_xy[1]
        );
    }
    let part = (tiles.len() < all.len()).then(|| Part {
        around: wow_xy,
        tiles: tiles.clone(),
        map_tiles: all.len() as u32,
    });
    Ok((tiles, part))
}

/// Records a file that was not there (`Ok(false)`) or could not be used (`Err`), once each.
pub(crate) fn note_outcome(stats: &mut LoadStats, path: &str, outcome: Result<bool, String>) {
    match outcome {
        Ok(true) => {}
        Ok(false) => {
            if !stats.missing.iter().any(|m| m == path) {
                stats.missing.push(path.to_string());
            }
        }
        Err(why) => {
            let entry = format!("{path}: {why}");
            if !stats.failed.contains(&entry) {
                stats.failed.push(entry);
            }
        }
    }
}

/// What asking for a file gave.
pub(crate) enum Fetched {
    Found(Vec<u8>),
    Missing,
    Failed(String),
}

/// Where model files come from: the archives, a folder of today's files, or a test's shelf.
pub(crate) trait Files {
    fn fetch(&mut self, path: &str) -> Fetched;

    /// The path of the file with this file id, where files are known by one
    /// ([`crate::today`]). The archives know none.
    fn path_of(&self, _id: u32) -> Option<String> {
        None
    }
}

impl Files for Chain {
    fn fetch(&mut self, path: &str) -> Fetched {
        if !self.contains(path) {
            return Fetched::Missing;
        }
        match self.read(path) {
            Ok(bytes) => Fetched::Found(bytes),
            Err(e) => Fetched::Failed(format!("{e:#}")),
        }
    }
}

/// A collision set being put together, with what it needs to take each placement once and
/// parse each model once.
pub(crate) struct Assembly {
    pub(crate) set: CollisionSet,
    /// Hulls by archive name; `None` for a model with no hull, or one that could not be had.
    hulls: HashMap<String, Option<Hull>>,
    seen_wmo: HashSet<u32>,
    seen_doodad: HashSet<u32>,
}

impl Assembly {
    pub(crate) fn new(map_dir: &str) -> Self {
        Self {
            set: CollisionSet::new(map_dir),
            hulls: HashMap::new(),
            seen_wmo: HashSet::new(),
            seen_doodad: HashSet::new(),
        }
    }

    /// One terrain chunk: its ground, and its fence when it is flagged impassable.
    pub(crate) fn add_chunk(
        &mut self,
        tile: (u32, u32),
        positions: &[[f32; 3]],
        holes: u16,
        impassable: bool,
        index_x: u32,
        index_y: u32,
    ) {
        let source = |kind| Source {
            kind,
            model: String::new(),
            unique_id: 0,
            tile,
            part: index_y * 16 + index_x,
        };
        self.set.stats.chunks += 1;
        self.set.push(
            source(SourceKind::Terrain),
            Confidence::Verified,
            chunk_triangles(positions, holes)
                .into_iter()
                .map(|(i, t)| (i, t, FaceClass::Ground)),
        );
        if impassable {
            self.set.stats.impassable_chunks += 1;
            self.set.push(
                source(SourceKind::Fence),
                Confidence::Verified,
                fence_triangles(positions)
                    .into_iter()
                    .enumerate()
                    .map(|(i, t)| (i as u32, t, FaceClass::Fence)),
            );
        }
    }

    /// Asks for a file, recording it when it is missing or unreadable.
    fn fetch(&mut self, files: &mut dyn Files, path: &str) -> Option<Vec<u8>> {
        match files.fetch(path) {
            Fetched::Found(bytes) => Some(bytes),
            Fetched::Missing => {
                note_outcome(&mut self.set.stats, path, Ok(false));
                None
            }
            Fetched::Failed(why) => {
                note_outcome(&mut self.set.stats, path, Err(why));
                None
            }
        }
    }

    /// One placed building: every group's faces, and the props of its active sets.
    pub(crate) fn add_wmo(&mut self, files: &mut dyn Files, w: &WmoInstance, tile: (u32, u32)) {
        if !self.seen_wmo.insert(w.unique_id) {
            return;
        }
        let root_path = w.model.to_ascii_lowercase();
        let Some(root_bytes) = self.fetch(files, &root_path) else {
            return;
        };
        let root = match parse_wmo_root(&root_bytes) {
            Ok(root) => root,
            Err(e) => {
                note_outcome(&mut self.set.stats, &root_path, Err(format!("{e:#}")));
                return;
            }
        };
        self.set.stats.wmo_instances += 1;
        let world = Transform {
            translation: wow_to_bevy(w.position),
            rotation: placement_rotation(w.rotation),
            scale: Vec3::ONE,
        };

        let stem = root_path.strip_suffix(".wmo").unwrap_or(&root_path);
        for gi in 0..root.group_count() {
            let group_path = format!("{stem}_{gi:03}.wmo");
            let Some(group_bytes) = self.fetch(files, &group_path) else {
                continue;
            };
            let group = match group_faces(&group_bytes) {
                Ok(group) => group,
                Err(e) => {
                    note_outcome(&mut self.set.stats, &group_path, Err(format!("{e:#}")));
                    continue;
                }
            };
            let stats = &mut self.set.stats;
            stats.wmo_groups += 1;
            stats.wmo_detail_skipped += group.detail_skipped;
            stats.wmo_unreachable += group.unreachable;
            stats.malformed_bsp += group.malformed_bsp as u32;
            self.set.push(
                Source {
                    kind: SourceKind::WmoGroup,
                    model: root_path.clone(),
                    unique_id: w.unique_id,
                    tile,
                    part: gi,
                },
                Confidence::Verified,
                group.faces.into_iter().map(|(i, t, invisible)| {
                    let class = if invisible {
                        FaceClass::Invisible
                    } else {
                        FaceClass::Visible
                    };
                    (i, t.map(|v| place(v, &world)), class)
                }),
            );
        }

        // Today's buildings name a prop of their own by file id, where 1.12's give its name.
        let ids = today::inner_model_ids(&root_bytes);
        // Set 0 always shows; the placement names one more.
        let mut active = vec![0usize];
        if w.doodad_set != 0 {
            active.push(w.doodad_set as usize);
        }
        for set_index in active {
            let Some(set) = root.doodad_sets().get(set_index) else {
                continue;
            };
            for di in set.start..set.start.saturating_add(set.count) {
                let Some(d) = root.doodads().get(di as usize) else {
                    break;
                };
                let model = if !d.model.is_empty() {
                    d.model.clone()
                } else if let Some(id) = ids.get(di as usize).copied().flatten() {
                    let Some(path) = files.path_of(id) else {
                        note_outcome(&mut self.set.stats, &format!("file id {id}"), Ok(false));
                        continue;
                    };
                    path
                } else {
                    continue;
                };
                let prop =
                    world.mul_transform(wmo_doodad_local(d.position, d.orientation, d.scale));
                let source = Source {
                    kind: SourceKind::WmoDoodad,
                    model: m2_path(&model),
                    unique_id: w.unique_id,
                    tile,
                    part: di,
                };
                if self.add_hull(files, source, &prop) {
                    self.set.stats.wmo_doodads += 1;
                }
            }
        }
    }

    /// The buildings and props a tile of today's client places: its own file of placements,
    /// out of a folder of today's files ([`crate::today`]).
    pub(crate) fn add_tile_of_today(&mut self, files: &mut dyn Files, tile: (u32, u32)) {
        let Some(bytes) = self.fetch(files, &Folder::tile_path(tile.0, tile.1)) else {
            return;
        };
        let placed = today::placed(&bytes, |id| files.path_of(id));
        for id in &placed.unknown {
            note_outcome(&mut self.set.stats, &format!("file id {id}"), Ok(false));
        }
        self.set.stats.placements_passed_over += placed.passed_over;
        for w in &placed.wmos {
            self.add_wmo(files, w, tile);
        }
        for d in &placed.doodads {
            self.add_map_doodad(files, d, tile);
        }
    }

    /// Holds a tile's ground as the archives have it against the tile's own file of today's
    /// client, and counts the cells that are not the same. The set keeps the archives' ground.
    pub(crate) fn check_ground(
        &mut self,
        files: &mut dyn Files,
        tile: (u32, u32),
        cells: impl Iterator<Item = today::Ground>,
    ) {
        let Some(bytes) = self.fetch(files, &Folder::ground_path(tile.0, tile.1)) else {
            self.set.stats.ground_unchecked += 1;
            return;
        };
        let theirs = today::ground(&bytes);
        self.set.stats.ground_unlike += cells
            .filter(|cell| today::ground_unlike(&theirs, cell))
            .count() as u32;
    }

    /// One prop placed on the map.
    pub(crate) fn add_map_doodad(&mut self, files: &mut dyn Files, d: &Doodad, tile: (u32, u32)) {
        if !self.seen_doodad.insert(d.unique_id) {
            return;
        }
        let world = Transform {
            translation: wow_to_bevy(d.position),
            rotation: placement_rotation(d.rotation),
            scale: Vec3::splat(d.scale),
        };
        let source = Source {
            kind: SourceKind::MapDoodad,
            model: m2_path(&d.model),
            unique_id: d.unique_id,
            tile,
            part: 0,
        };
        if self.add_hull(files, source, &world) {
            self.set.stats.map_doodads += 1;
        }
    }

    /// The hull of `source.model` placed by `world`; whether it brought any face.
    fn add_hull(&mut self, files: &mut dyn Files, source: Source, world: &Transform) -> bool {
        if !self.hulls.contains_key(&source.model) {
            let hull = self.fetch(files, &source.model).and_then(|bytes| {
                m2_hull(&bytes).unwrap_or_else(|e| {
                    note_outcome(&mut self.set.stats, &source.model, Err(format!("{e:#}")));
                    None
                })
            });
            if let Some(Hull {
                drawn: Drawn::Unread(why),
                ..
            }) = &hull
            {
                let entry = format!("{}: {why}", source.model);
                self.set.stats.drawn_unread.push(entry);
            }
            self.hulls.insert(source.model.clone(), hull);
        }
        let Some(Some(hull)) = self.hulls.get(&source.model) else {
            return false;
        };
        let class = match hull.drawn {
            Drawn::No => FaceClass::Invisible,
            Drawn::Yes | Drawn::Unread(_) => FaceClass::Visible,
        };
        let before = self.set.faces.len();
        self.set.push(
            source,
            Confidence::Inferred,
            hull.tris
                .iter()
                .enumerate()
                .map(|(i, t)| (i as u32, t.map(|v| place(v, world)), class)),
        );
        self.set.faces.len() > before
    }
}

impl CollisionSet {
    /// Gathers a map's collision faces from the archives.
    pub fn load(chain: &mut Chain, map_dir: &str, scope: Scope) -> anyhow::Result<CollisionSet> {
        Self::load_with(chain, map_dir, scope, None)
    }

    /// [`Self::load`], with the buildings and props of today's client in place of the archives'
    /// where a folder of its files is given ([`crate::today`]). The ground is the archives'
    /// either way.
    pub fn load_with(
        chain: &mut Chain,
        map_dir: &str,
        scope: Scope,
        mut today: Option<&mut Folder>,
    ) -> anyhow::Result<CollisionSet> {
        let index = MapTiles::load(chain, map_dir)
            .with_context(|| format!("reading the tile index of map {map_dir}"))?;
        // Radius 64 from anywhere covers the whole 64 × 64 grid.
        let all = index.existing_in_radius(0.0, 0.0, 64);
        if all.is_empty() {
            bail!(
                "map {map_dir} has no terrain tiles; a map that is one building with no terrain \
                 is not supported"
            );
        }
        let near = |xy: [f32; 2], radius: u32| index.existing_in_radius(xy[0], xy[1], radius);
        let (tiles, part) = choose_tiles(map_dir, all, near, scope)?;

        let mut assembly = Assembly::new(map_dir);
        assembly.set.part = part;
        assembly.set.objects_of = today.as_ref().map(|folder| folder.note.clone());
        for (tx, ty) in tiles {
            let tile = match load_tile_mesh(chain, map_dir, tx, ty) {
                Ok(tile) => tile,
                Err(e) => {
                    let path = format!("World\\Maps\\{map_dir}\\{map_dir}_{tx}_{ty}.adt");
                    note_outcome(&mut assembly.set.stats, &path, Err(format!("{e:#}")));
                    continue;
                }
            };
            assembly.set.stats.tiles += 1;
            for c in &tile.chunks {
                assembly.add_chunk(
                    (tx, ty),
                    &c.positions,
                    c.holes,
                    c.impassable,
                    c.index_x,
                    c.index_y,
                );
            }
            if let Some(folder) = today.as_deref_mut() {
                let cells = tile.chunks.iter().map(|c| today::Ground {
                    index: (c.index_x, c.index_y),
                    heights: c.positions.iter().map(|p| p[2]).collect(),
                    holes: today::holes_wide(c.holes),
                    impassable: c.impassable,
                });
                assembly.check_ground(folder, (tx, ty), cells);
                assembly.add_tile_of_today(folder, (tx, ty));
                continue;
            }
            for w in &tile.wmos {
                assembly.add_wmo(chain, w, (tx, ty));
            }
            for d in &tile.doodads {
                assembly.add_map_doodad(chain, d, (tx, ty));
            }
        }
        Ok(assembly.set)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use bevy::prelude::*;

    use benilla_assets::coords::wow_to_bevy;
    use benilla_formats::{Doodad, WmoInstance};

    use super::*;
    use crate::bsp::testkit::{fake_group, node, refs};
    use crate::face::{normal, FaceClass, SourceKind, Tri};
    use crate::set::LoadStats;

    /// Files held in memory, by path, and the paths some of them have by file id.
    #[derive(Default)]
    struct Shelf(HashMap<String, Vec<u8>>, HashMap<u32, String>);

    impl Files for Shelf {
        fn fetch(&mut self, path: &str) -> Fetched {
            match self.0.get(path) {
                Some(b) => Fetched::Found(b.clone()),
                None => Fetched::Missing,
            }
        }

        fn path_of(&self, id: u32) -> Option<String> {
            self.1.get(&id).cloned()
        }
    }

    /// A shelf of today's files: a hut of one group that has two props of its own by file id,
    /// one of them not on the shelf, and a tile that places the hut and a crate.
    fn shelf_of_today() -> Shelf {
        use crate::m2::testkit as model;
        use crate::today::testkit::{building as placed_building, chunk, doodad, inner, set};
        let mut root = fake_root(1);
        root.extend(chunk(b"MODS", &set(0, 2)));
        root.extend(chunk(
            b"MODI",
            &[500u32.to_le_bytes(), 501u32.to_le_bytes()].concat(),
        ));
        root.extend(chunk(
            b"MODD",
            &[inner(1, [0.0; 3]), inner(0, [0.0; 3])].concat(),
        ));
        let mut tile = chunk(b"MVER", &18u32.to_le_bytes());
        tile.extend(chunk(
            b"MDDF",
            &[
                doodad(501, 9, [16000.0, 340.0, 15500.0], [0.0; 3], 1024, 0x40),
                doodad(777, 10, [0.0; 3], [0.0; 3], 1024, 0x40),
                doodad(0, 11, [0.0; 3], [0.0; 3], 1024, 0),
            ]
            .concat(),
        ));
        tile.extend(chunk(
            b"MODF",
            &placed_building(200, 77, [16100.0, 350.0, 15600.0], [0.0; 3], 0x8, 1024),
        ));
        let mut shelf = Shelf::default();
        for (path, bytes) in [
            ("wmo/hut.wmo", root),
            ("wmo/hut_000.wmo", two_face_group()),
            ("props/crate.m2", model::of_today(1)),
            ("tiles/31_30_obj0.adt", tile),
        ] {
            shelf.0.insert(path.into(), bytes);
        }
        shelf.1.insert(501, "props/crate.m2".into());
        shelf.1.insert(200, "wmo/hut.wmo".into());
        shelf
    }

    #[test]
    fn a_building_of_today_brings_the_props_it_names_by_file_id() {
        let mut shelf = shelf_of_today();
        let mut a = Assembly::new("Test");
        let hut = WmoInstance {
            model: "wmo/hut.wmo".into(),
            ..building(5, [1000.0, 500.0, 300.0])
        };
        a.add_wmo(&mut shelf, &hut, (31, 30));
        assert_eq!((a.set.stats.wmo_groups, a.set.stats.wmo_doodads), (1, 1));
        let prop = a
            .set
            .sources
            .iter()
            .find(|s| s.kind == SourceKind::WmoDoodad)
            .unwrap();
        assert_eq!((prop.model.as_str(), prop.part), ("props/crate.m2", 0));
        // The prop whose file id has no file is named, and the building still stands.
        assert_eq!(a.set.stats.missing, vec!["file id 500"]);
    }

    #[test]
    fn a_tile_of_today_places_what_its_own_file_places() {
        let mut shelf = shelf_of_today();
        let mut a = Assembly::new("Test");
        a.add_tile_of_today(&mut shelf, (31, 30));
        let s = &a.set;
        assert_eq!(
            (
                s.stats.wmo_instances,
                s.stats.wmo_groups,
                s.stats.wmo_doodads,
                s.stats.map_doodads
            ),
            (1, 1, 1, 1)
        );
        // The crate on the map stands where the file puts it.
        let on_map = s
            .sources
            .iter()
            .position(|src| src.kind == SourceKind::MapDoodad)
            .unwrap();
        let face = s.faces.iter().find(|f| f.source == on_map as u32).unwrap();
        let want = [
            benilla_formats::MAP_CENTER - 15500.0,
            benilla_formats::MAP_CENTER - 16000.0,
            340.0,
        ];
        assert!(
            face.v
                .iter()
                .all(|v| (0..3).all(|k| (v[k] - want[k]).abs() < 2.0)),
            "{:?}",
            face.v
        );
        // What could not be placed is said: two file ids with no file, and one placement that
        // names its model the old way.
        let mut missing = s.stats.missing.clone();
        missing.sort();
        assert_eq!(missing, vec!["file id 500", "file id 777"]);
        assert_eq!(s.stats.placements_passed_over, 1);

        // The ground of the archives is held against the tile's own file.
        use crate::today::testkit::chunk;
        let mut cell = vec![0u8; 0x80];
        cell[4] = 3;
        cell[0x70..0x74].copy_from_slice(&300.0f32.to_le_bytes());
        cell.extend(chunk(b"MCVT", &[0u8; 145 * 4]));
        shelf
            .0
            .insert("tiles/31_30.adt".into(), chunk(b"MCNK", &cell));
        let ours = |z: f32, x: u32| crate::today::Ground {
            index: (x, 0),
            heights: vec![z; 145],
            holes: 0,
            impassable: false,
        };
        a.check_ground(
            &mut shelf,
            (31, 30),
            [ours(300.0, 3), ours(300.5, 3), ours(300.0, 4)].into_iter(),
        );
        assert_eq!(
            (a.set.stats.ground_unlike, a.set.stats.ground_unchecked),
            (2, 0)
        );
        a.check_ground(&mut shelf, (9, 9), [ours(300.0, 3)].into_iter());
        assert_eq!(
            (a.set.stats.ground_unlike, a.set.stats.ground_unchecked),
            (2, 1)
        );

        // A tile with no file of placements is named and places nothing.
        let mut a = Assembly::new("Test");
        a.add_tile_of_today(&mut shelf, (1, 2));
        assert_eq!(a.set.stats.missing, vec!["tiles/1_2_obj0.adt"]);
        assert!(a.set.faces.is_empty());
    }

    /// A WMO root naming `n_groups` group files and no props.
    fn fake_root(n_groups: u32) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"REVM");
        out.extend(4u32.to_le_bytes());
        out.extend(17u32.to_le_bytes());
        out.extend_from_slice(b"DHOM");
        out.extend(64u32.to_le_bytes());
        let mut mohd = [0u8; 64];
        mohd[4..8].copy_from_slice(&n_groups.to_le_bytes());
        out.extend(mohd);
        out
    }

    /// A group of two faces over one level square at z = 1: face 0 drawn, face 1 with no material.
    fn two_face_group() -> Vec<u8> {
        let v: [[f32; 3]; 4] = [
            [0.0, 0.0, 1.0],
            [2.0, 0.0, 1.0],
            [2.0, 2.0, 1.0],
            [0.0, 2.0, 1.0],
        ];
        let floats: Vec<u8> = v.iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
        fake_group(&[
            (b"YPOM", &[0x00, 5, 0x00, 0xFF][..]),
            (b"IVOM", &refs(&[0, 1, 2, 0, 2, 3])),
            (b"TVOM", &floats),
            (b"NBOM", &node(4, -1, -1, 2, 0)),
            (b"RBOM", &refs(&[0, 1])),
        ])
    }

    fn building(unique_id: u32, position: [f32; 3]) -> WmoInstance {
        WmoInstance {
            model: "World\\Wmo\\Test\\Hut.wmo".into(),
            position,
            rotation: [0.0, 0.0, 0.0],
            unique_id,
            doodad_set: 0,
            name_set: 0,
            bounds: [[0.0; 3]; 2],
        }
    }

    fn hut_shelf() -> Shelf {
        let mut shelf = Shelf::default();
        shelf
            .0
            .insert("world\\wmo\\test\\hut.wmo".into(), fake_root(2));
        shelf
            .0
            .insert("world\\wmo\\test\\hut_000.wmo".into(), two_face_group());
        shelf
    }

    fn flat_chunk(z: f32) -> Vec<[f32; 3]> {
        let s = 33.333_332 / 8.0;
        let mut p = vec![[0.0; 3]; 145];
        for r in 0..9 {
            for c in 0..9 {
                p[r * 17 + c] = [100.0 - r as f32 * s, 200.0 - c as f32 * s, z];
            }
        }
        for r in 0..8 {
            for c in 0..8 {
                p[r * 17 + 9 + c] = [
                    100.0 - (r as f32 + 0.5) * s,
                    200.0 - (c as f32 + 0.5) * s,
                    z,
                ];
            }
        }
        p
    }

    #[test]
    fn place_is_identity_then_translation_and_keeps_winding() {
        assert_eq!(
            place([1.0, 2.0, 3.0], &Transform::IDENTITY),
            [1.0, 2.0, 3.0]
        );
        let t = Transform::from_translation(wow_to_bevy([10.0, 20.0, 30.0]));
        let p = place([1.0, 2.0, 3.0], &t);
        for (a, want) in [11.0, 22.0, 33.0].iter().enumerate() {
            assert!((p[a] - want).abs() < 1e-4);
        }
        let up: Tri = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let moved = up.map(|v| place(v, &t));
        assert!(normal(&moved)[2] > 0.999);
    }

    #[test]
    fn whole_map_refuses_big_maps() {
        assert!(resolve_scope(65, Scope::WholeMap)
            .unwrap_err()
            .to_string()
            .contains("65"));
        let auto = Scope::Auto {
            wow_xy: [0.0, 0.0],
            radius_tiles: 1,
        };
        assert!(matches!(
            resolve_scope(65, auto).unwrap(),
            Scope::Around { .. }
        ));
        assert!(matches!(resolve_scope(9, auto).unwrap(), Scope::WholeMap));
        assert!(matches!(
            resolve_scope(64, Scope::WholeMap).unwrap(),
            Scope::WholeMap
        ));
    }

    #[test]
    fn a_map_too_big_to_take_whole_is_taken_in_part_and_the_part_is_kept() {
        let all: Vec<(u32, u32)> = (0..10).flat_map(|x| (0..10).map(move |y| (x, y))).collect();
        let nine: Vec<(u32, u32)> = all[..9].to_vec();
        let auto = Scope::Auto {
            wow_xy: [5.0, 6.0],
            radius_tiles: 1,
        };
        let near = |xy: [f32; 2], radius: u32| {
            assert_eq!((xy, radius), ([5.0, 6.0], 1));
            vec![(3, 3), (3, 4), (4, 4)]
        };
        let (tiles, part) = choose_tiles("Big", all.clone(), near, auto).unwrap();
        assert_eq!(tiles, [(3, 3), (3, 4), (4, 4)]);
        assert_eq!(
            part,
            Some(Part {
                around: [5.0, 6.0],
                tiles: vec![(3, 3), (3, 4), (4, 4)],
                map_tiles: 100,
            })
        );

        // A map that fits is taken whole, and is no part.
        let never = |_: [f32; 2], _: u32| -> Vec<(u32, u32)> { panic!("not asked") };
        assert_eq!(
            choose_tiles("Small", nine.clone(), never, auto).unwrap(),
            (nine.clone(), None)
        );
        // Asking for the neighbourhood of a point and getting every tile is the whole map too.
        let around = Scope::Around {
            wow_xy: [5.0, 6.0],
            radius_tiles: 9,
        };
        let every = nine.clone();
        assert_eq!(
            choose_tiles("Small", nine.clone(), move |_, _| every, around).unwrap(),
            (nine, None)
        );
        // Nothing near the point is an error that names the point.
        let nothing = |_: [f32; 2], _: u32| Vec::new();
        let why = choose_tiles("Big", all, nothing, auto).unwrap_err();
        assert!(why.to_string().contains("(5, 6)"), "{why}");
    }

    #[test]
    fn missing_models_are_counted_not_fatal() {
        let mut s = LoadStats::default();
        note_outcome(&mut s, "a.m2", Ok(false));
        note_outcome(&mut s, "b.m2", Err("bad".into()));
        note_outcome(&mut s, "c.m2", Ok(true));
        // The same file asked for again is one entry.
        note_outcome(&mut s, "a.m2", Ok(false));
        assert_eq!(s.missing, vec!["a.m2"]);
        assert_eq!(s.failed, vec!["b.m2: bad"]);
    }

    #[test]
    fn a_chunk_gives_ground_and_an_impassable_one_a_fence_too() {
        let mut a = Assembly::new("Test");
        a.add_chunk((30, 29), &flat_chunk(4.0), 0, false, 3, 2);
        assert_eq!(a.set.stats.faces_by_class, [256, 0, 0, 0]);
        a.add_chunk((30, 29), &flat_chunk(4.0), 0, true, 4, 2);
        assert_eq!(a.set.stats.faces_by_class, [512, 0, 0, 8]);
        assert_eq!((a.set.stats.chunks, a.set.stats.impassable_chunks), (2, 1));
        let fence = a
            .set
            .sources
            .iter()
            .find(|s| s.kind == SourceKind::Fence)
            .unwrap();
        assert_eq!((fence.tile, fence.part), ((30, 29), 2 * 16 + 4));
    }

    #[test]
    fn a_building_lands_where_it_is_placed_with_its_air_wall_marked() {
        let mut a = Assembly::new("Test");
        let mut shelf = hut_shelf();
        a.add_wmo(&mut shelf, &building(77, [1000.0, 500.0, 300.0]), (31, 30));
        let s = &a.set;
        assert_eq!(s.stats.faces_by_class, [0, 1, 1, 0]);
        assert_eq!((s.stats.wmo_instances, s.stats.wmo_groups), (1, 1));
        // Its second group file is not on the shelf: named, and the rest still loads.
        assert_eq!(s.stats.missing, vec!["world\\wmo\\test\\hut_001.wmo"]);
        let drawn = s
            .faces
            .iter()
            .find(|f| f.class == FaceClass::Visible)
            .unwrap();
        // Every corner keeps the group's height above the placement, whatever the heading.
        assert!(drawn.v.iter().all(|v| (v[2] - 301.0).abs() < 1e-3));
        assert!(drawn
            .v
            .iter()
            .all(|v| (v[0] - 1000.0).abs() < 3.0 && (v[1] - 500.0).abs() < 3.0));
        assert!(normal(&drawn.v)[2] > 0.999);
        let src = &s.sources[drawn.source as usize];
        assert_eq!(
            (src.kind, src.unique_id, src.part, src.model.as_str()),
            (SourceKind::WmoGroup, 77, 0, "world\\wmo\\test\\hut.wmo")
        );
    }

    #[test]
    fn a_building_two_tiles_place_is_taken_once() {
        let mut a = Assembly::new("Test");
        let mut shelf = hut_shelf();
        a.add_wmo(&mut shelf, &building(77, [0.0; 3]), (31, 30));
        a.add_wmo(&mut shelf, &building(77, [0.0; 3]), (32, 30));
        a.add_wmo(&mut shelf, &building(78, [50.0, 0.0, 0.0]), (32, 30));
        assert_eq!(a.set.stats.wmo_instances, 2);
        assert_eq!(a.set.faces.len(), 4);
    }

    #[test]
    fn a_building_whose_root_is_missing_is_named_and_adds_nothing() {
        let mut a = Assembly::new("Test");
        a.add_wmo(&mut Shelf::default(), &building(1, [0.0; 3]), (0, 0));
        assert_eq!(a.set.stats.missing, vec!["world\\wmo\\test\\hut.wmo"]);
        assert!(a.set.faces.is_empty());
        assert_eq!(a.set.stats.wmo_instances, 0);
    }

    #[test]
    fn a_prop_is_an_air_wall_only_when_it_is_known_to_draw_nothing() {
        use crate::face::Confidence;
        use crate::m2::testkit;
        let mut a = Assembly::new("Test");
        let mut shelf = Shelf::default();
        for (name, bytes) in [
            ("props\\unseen.m2", testkit::hull_only()),
            ("props\\crate.m2", testkit::hull_and_a_drawn_triangle()),
            ("props\\odd.m2", testkit::hull_and_an_unreadable_skin()),
        ] {
            shelf.0.insert(name.into(), bytes);
        }
        let prop = |unique_id, model: &str| Doodad {
            model: model.into(),
            position: [0.0; 3],
            rotation: [0.0; 3],
            scale: 1.0,
            unique_id,
        };
        a.add_map_doodad(&mut shelf, &prop(1, "Props\\Unseen.mdx"), (0, 0));
        a.add_map_doodad(&mut shelf, &prop(2, "Props\\Crate.mdx"), (0, 0));
        a.add_map_doodad(&mut shelf, &prop(3, "Props\\Odd.mdx"), (0, 0));
        a.add_map_doodad(&mut shelf, &prop(4, "Props\\Odd.mdx"), (0, 0));
        let classes: Vec<FaceClass> = a.set.faces.iter().map(|f| f.class).collect();
        assert_eq!(
            classes,
            [
                FaceClass::Invisible,
                FaceClass::Visible,
                FaceClass::Visible,
                FaceClass::Visible
            ]
        );
        assert!(a
            .set
            .faces
            .iter()
            .all(|f| f.confidence == Confidence::Inferred));
        // The model whose drawn part could not be read is named, once however often it is
        // placed, and is no failure to load: its hull is in the set.
        assert_eq!(a.set.stats.drawn_unread.len(), 1);
        assert!(a.set.stats.drawn_unread[0].starts_with("props\\odd.m2: "));
        assert!(a.set.stats.failed.is_empty() && a.set.stats.missing.is_empty());
        assert_eq!(a.set.stats.map_doodads, 4);
    }

    #[test]
    fn a_prop_whose_model_is_missing_or_unreadable_is_named_once() {
        let mut a = Assembly::new("Test");
        let mut shelf = Shelf::default();
        shelf.0.insert("props\\broken.m2".into(), vec![1, 2, 3]);
        let prop = |unique_id, model: &str| Doodad {
            model: model.into(),
            position: [0.0; 3],
            rotation: [0.0; 3],
            scale: 1.0,
            unique_id,
        };
        a.add_map_doodad(&mut shelf, &prop(1, "Props\\Gone.mdx"), (0, 0));
        a.add_map_doodad(&mut shelf, &prop(2, "Props\\Gone.mdx"), (0, 0));
        a.add_map_doodad(&mut shelf, &prop(3, "Props\\Broken.mdx"), (0, 0));
        assert_eq!(a.set.stats.missing, vec!["props\\gone.m2"]);
        assert_eq!(a.set.stats.failed.len(), 1);
        assert!(a.set.stats.failed[0].starts_with("props\\broken.m2: "));
        assert!(a.set.faces.is_empty());
    }
}
