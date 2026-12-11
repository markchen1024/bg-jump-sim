//! A map's buildings and props as today's client has them, read from files written out of that
//! client's storage into a folder (`bgjs-today` writes one). The game one plays is not the 1.12.1
//! client: its terrain may be the same to the last point while its buildings, their air walls
//! and the hulls of its props are not, and a jump is made on those.
//!
//! One folder holds one map. `BGJS_TODAY` names the folder they are kept in, each named as the
//! map's folder under `World\Maps` is, in lower case ([`Folder::of_map`]).
//!
//! The folder holds each file under its name, an `index.csv` of `file id;path` lines, and under
//! `tiles/` each terrain tile's file of placements. Today's files name a model by its file id
//! where 1.12's give a name, in a tile's placements and in a building's own props alike; the
//! index turns the id into the path. Everything else is read by the same code as 1.12's files.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::Context;
use benilla_formats::{modf_world_box, Doodad, WmoInstance, MAP_CENTER};

use crate::map::{Fetched, Files};

/// The environment variable that names where the folders of today's files are kept.
pub const ENV: &str = "BGJS_TODAY";

/// The index of a folder: which path each file id was written under.
pub const INDEX: &str = "index.csv";

/// What the folder was written from, in its first line: the client's product and version.
pub const NOTE: &str = "export.txt";

/// A placement names its model by file id (`MDDF`).
const DOODAD_BY_FILE_ID: u16 = 0x40;
/// A placement names its model by file id (`MODF`).
const BUILDING_BY_FILE_ID: u16 = 0x8;
/// A building's placement has a scale that is in use, in 1024ths; 1.12 has no word for one.
const BUILDING_SCALE_IN_USE: u16 = 0x4;
/// A terrain cell's header, ahead of its chunks.
const CELL_HEADER: usize = 0x80;
/// A terrain cell nobody may walk on.
const CELL_IMPASSABLE: u32 = 0x2;
/// A terrain cell whose holes are written square by square at `+0x14`, where the old 4 by 4
/// bitmap at `+0x3c` is not used.
const CELL_HOLES_BY_SQUARE: u32 = 0x10000;

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn f32s<const N: usize>(b: &[u8], at: usize) -> [f32; N] {
    std::array::from_fn(|i| f32::from_le_bytes([0, 1, 2, 3].map(|k| b[at + i * 4 + k])))
}

/// The body of the first chunk named `tag` as one reads it (`MDDF`; the file writes it backwards).
fn chunk<'a>(bytes: &'a [u8], tag: &[u8; 4]) -> Option<&'a [u8]> {
    let mut at = 0usize;
    while at + 8 <= bytes.len() {
        let end = (at + 8)
            .saturating_add(u32_at(bytes, at + 4) as usize)
            .min(bytes.len());
        if bytes[at..at + 4].iter().rev().eq(tag.iter()) {
            return Some(&bytes[at + 8..end]);
        }
        at = end;
    }
    None
}

/// The `file id;path` lines of an index. A line that is not one is passed over.
pub(crate) fn parse_index(text: &str) -> HashMap<u32, String> {
    text.lines()
        .filter_map(|line| {
            let (id, path) = line.trim().split_once(';')?;
            let path = path.trim();
            (!path.is_empty()).then_some((id.trim().parse().ok()?, path.to_ascii_lowercase()))
        })
        .collect()
}

/// What a tile's file of placements places.
#[derive(Default, Debug)]
pub(crate) struct Placed {
    pub doodads: Vec<Doodad>,
    pub wmos: Vec<WmoInstance>,
    /// File ids the folder has no file for, once each.
    pub unknown: Vec<u32>,
    /// Placements passed over: ones that name their model some other way than by file id, and
    /// buildings placed at another size than their own.
    pub passed_over: u32,
}

/// The props and buildings a tile's `_obj0` file places, in WoW world yards as benilla places
/// 1.12's (`load_tile_mesh`). `path_of` is the folder's index.
pub(crate) fn placed(obj0: &[u8], path_of: impl Fn(u32) -> Option<String>) -> Placed {
    let mut out = Placed::default();
    // The path of a placement's model, or nothing with the reason counted.
    let model = |out: &mut Placed, id: u32, by_file_id: bool| {
        if !by_file_id {
            out.passed_over += 1;
            return None;
        }
        let path = path_of(id);
        if path.is_none() && !out.unknown.contains(&id) {
            out.unknown.push(id);
        }
        path
    };
    // The file's (x, y, z) is (west from the map's corner, up, north from it).
    let world = |p: [f32; 3]| [MAP_CENTER - p[2], MAP_CENTER - p[0], p[1]];
    for e in chunk(obj0, b"MDDF").unwrap_or(&[]).as_chunks::<36>().0 {
        let Some(path) = model(
            &mut out,
            u32_at(e, 0),
            u16_at(e, 34) & DOODAD_BY_FILE_ID != 0,
        ) else {
            continue;
        };
        out.doodads.push(Doodad {
            model: path,
            position: world(f32s(e, 8)),
            rotation: f32s(e, 20),
            scale: f32::from(u16_at(e, 32)) / 1024.0,
            unique_id: u32_at(e, 4),
        });
    }
    for e in chunk(obj0, b"MODF").unwrap_or(&[]).as_chunks::<64>().0 {
        let flags = u16_at(e, 56);
        if flags & BUILDING_SCALE_IN_USE != 0 && u16_at(e, 62) != 1024 {
            out.passed_over += 1;
            continue;
        }
        let Some(path) = model(&mut out, u32_at(e, 0), flags & BUILDING_BY_FILE_ID != 0) else {
            continue;
        };
        let extents: [f32; 6] = f32s(e, 32);
        out.wmos.push(WmoInstance {
            model: path,
            position: world(f32s(e, 8)),
            rotation: f32s(e, 20),
            unique_id: u32_at(e, 4),
            doodad_set: u16_at(e, 58),
            name_set: u16_at(e, 60),
            bounds: modf_world_box(
                [
                    [extents[0], extents[1], extents[2]],
                    [extents[3], extents[4], extents[5]],
                ],
                MAP_CENTER,
            ),
        });
    }
    out
}

/// One terrain cell of today's file, as far as the ground's collision goes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ground {
    /// The cell's place in its tile, `(x, y)` of 16 by 16.
    pub index: (u32, u32),
    /// How high each of its 145 points stands, in world yards.
    pub heights: Vec<f32>,
    /// Its holes, a bit for each of its 8 by 8 squares.
    pub holes: u64,
    /// Nobody may walk on it.
    pub impassable: bool,
}

/// The holes of a cell written the old way, a bit for each of 4 by 4 pairs of squares, as a bit
/// for each of the 8 by 8.
pub(crate) fn holes_wide(low: u16) -> u64 {
    let mut wide = 0u64;
    for row in 0..8 {
        for col in 0..8 {
            if low >> ((row / 2) * 4 + col / 2) & 1 == 1 {
                wide |= 1 << (row * 8 + col);
            }
        }
    }
    wide
}

/// The terrain cells of a tile's own file (not its `_obj0`).
pub(crate) fn ground(root: &[u8]) -> Vec<Ground> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + 8 <= root.len() {
        let end = (at + 8)
            .saturating_add(u32_at(root, at + 4) as usize)
            .min(root.len());
        let cell = &root[at + 8..end];
        if &root[at..at + 4] == b"KNCM" && cell.len() >= CELL_HEADER {
            // The heights are counted from the cell's corner, the header's third number at +0x68.
            let base: [f32; 1] = f32s(cell, 0x70);
            let flags = u32_at(cell, 0);
            let heights = chunk(&cell[CELL_HEADER..], b"MCVT")
                .filter(|h| h.len() >= 145 * 4)
                .map(|h| (0..145).map(|i| base[0] + f32s::<1>(h, i * 4)[0]).collect());
            if let Some(heights) = heights {
                out.push(Ground {
                    index: (u32_at(cell, 4), u32_at(cell, 8)),
                    heights,
                    holes: if flags & CELL_HOLES_BY_SQUARE != 0 {
                        u64::from_le_bytes(std::array::from_fn(|k| cell[0x14 + k]))
                    } else {
                        holes_wide(u16_at(cell, 0x3c))
                    },
                    impassable: flags & CELL_IMPASSABLE != 0,
                });
            }
        }
        at = end;
    }
    out
}

/// Whether a cell of the archives, given as today's file would give it, is not the cell
/// `today` has at its place: a height apart by more than a thousandth of a yard, other holes,
/// another answer to whether it may be walked on, or no such cell.
pub(crate) fn ground_unlike(today: &[Ground], cell: &Ground) -> bool {
    let Some(theirs) = today.iter().find(|t| t.index == cell.index) else {
        return true;
    };
    theirs.holes != cell.holes
        || theirs.impassable != cell.impassable
        || theirs.heights.len() != cell.heights.len()
        || theirs
            .heights
            .iter()
            .zip(&cell.heights)
            .any(|(a, b)| (a - b).abs() > 1e-3)
}

/// By the number of each of a building's own props (`MODD`), the file id of its model (`MODI`).
/// Empty for a 1.12 building, which names them.
pub(crate) fn inner_model_ids(root: &[u8]) -> Vec<Option<u32>> {
    let Some(ids) = chunk(root, b"MODI") else {
        return Vec::new();
    };
    let ids = ids.as_chunks::<4>().0;
    chunk(root, b"MODD")
        .unwrap_or(&[])
        .as_chunks::<40>()
        .0
        .iter()
        .map(|e| {
            let index = (u32_at(e, 0) & 0x00ff_ffff) as usize;
            ids.get(index).map(|id| u32::from_le_bytes(*id))
        })
        .collect()
}

/// A folder of today's files.
#[derive(Clone, Debug)]
pub struct Folder {
    dir: PathBuf,
    by_id: HashMap<u32, String>,
    /// What the folder was written from, or the folder's own path when it does not say.
    pub note: String,
}

impl Folder {
    /// Opens a folder by its index.
    pub fn open(dir: &Path) -> anyhow::Result<Folder> {
        let index = dir.join(INDEX);
        let text = std::fs::read_to_string(&index)
            .with_context(|| format!("reading {}", index.display()))?;
        let note = std::fs::read_to_string(dir.join(NOTE))
            .ok()
            .and_then(|t| t.lines().next().map(str::trim).map(str::to_string))
            .filter(|l| !l.is_empty())
            .unwrap_or_else(|| dir.display().to_string());
        Ok(Folder {
            dir: dir.to_path_buf(),
            by_id: parse_index(&text),
            note,
        })
    }

    /// The folder of a map among the folders kept in `kept`, or `None` when none is kept for
    /// it: the map is then the archives' alone. `map_dir` is the map's folder name under
    /// `World\Maps`, in any case.
    pub fn of_map(kept: &Path, map_dir: &str) -> anyhow::Result<Option<Folder>> {
        anyhow::ensure!(
            kept.is_dir(),
            "{} names {}, which is no folder",
            ENV,
            kept.display()
        );
        let dir = kept.join(map_dir.to_ascii_lowercase());
        if !dir.is_dir() {
            return Ok(None);
        }
        Folder::open(&dir).map(Some)
    }

    /// The path under the folder of a tile's file of placements.
    pub fn tile_path(tx: u32, ty: u32) -> String {
        format!("tiles/{tx}_{ty}_obj0.adt")
    }

    /// The path under the folder of a tile's own file, which holds its ground.
    pub fn ground_path(tx: u32, ty: u32) -> String {
        format!("tiles/{tx}_{ty}.adt")
    }
}

impl Files for Folder {
    /// A file by its path under the folder, written 1.12's way or today's: `\` or `/`, any case.
    fn fetch(&mut self, path: &str) -> Fetched {
        let path = path.to_ascii_lowercase().replace('\\', "/");
        let inside = Path::new(&path)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)));
        if !inside {
            return Fetched::Failed("the path leads out of the folder".to_string());
        }
        match std::fs::read(self.dir.join(&path)) {
            Ok(bytes) => Fetched::Found(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Fetched::Missing,
            Err(e) => Fetched::Failed(e.to_string()),
        }
    }

    fn path_of(&self, id: u32) -> Option<String> {
        self.by_id.get(&id).cloned()
    }
}

#[cfg(test)]
pub(crate) mod testkit {
    /// One chunk as a file has it: the tag backwards, the size, the body.
    pub(crate) fn chunk(tag: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out: Vec<u8> = tag.iter().rev().copied().collect();
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(body);
        out
    }

    /// A prop's placement record.
    pub(crate) fn doodad(
        id: u32,
        unique: u32,
        pos: [f32; 3],
        rot: [f32; 3],
        scale: u16,
        flags: u16,
    ) -> Vec<u8> {
        let mut e = Vec::new();
        e.extend(id.to_le_bytes());
        e.extend(unique.to_le_bytes());
        e.extend(pos.iter().chain(&rot).flat_map(|f| f.to_le_bytes()));
        e.extend(scale.to_le_bytes());
        e.extend(flags.to_le_bytes());
        e
    }

    /// A building's placement record, in doodad set 2 and name set 3.
    pub(crate) fn building(
        id: u32,
        unique: u32,
        pos: [f32; 3],
        rot: [f32; 3],
        flags: u16,
        scale: u16,
    ) -> Vec<u8> {
        let mut e = Vec::new();
        e.extend(id.to_le_bytes());
        e.extend(unique.to_le_bytes());
        e.extend(pos.iter().chain(&rot).flat_map(|f| f.to_le_bytes()));
        let extents: [f32; 6] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        e.extend(extents.iter().flat_map(|f| f.to_le_bytes()));
        e.extend(flags.to_le_bytes());
        e.extend(2u16.to_le_bytes());
        e.extend(3u16.to_le_bytes());
        e.extend(scale.to_le_bytes());
        e
    }

    /// One of a building's own props: the `index`th model of the building's list, at `pos`,
    /// unturned and at its own size.
    pub(crate) fn inner(index: u32, pos: [f32; 3]) -> Vec<u8> {
        let mut e = Vec::new();
        e.extend(index.to_le_bytes());
        e.extend(pos.iter().flat_map(|f| f.to_le_bytes()));
        e.extend([0.0f32, 0.0, 0.0, 1.0].iter().flat_map(|f| f.to_le_bytes()));
        e.extend(1.0f32.to_le_bytes());
        e.extend([255u8; 4]);
        e
    }

    /// A doodad set of `count` props from the `start`th.
    pub(crate) fn set(start: u32, count: u32) -> Vec<u8> {
        let mut e = vec![0u8; 20];
        e.extend(start.to_le_bytes());
        e.extend(count.to_le_bytes());
        e.extend(0u32.to_le_bytes());
        e
    }
}

#[cfg(test)]
mod tests {
    use super::testkit::{building, chunk as ch, doodad, inner};
    use super::*;

    #[test]
    fn an_index_gives_each_file_id_its_path() {
        let index = parse_index(
            "# file id;path\r\n189076;world/a/Tree01.m2\n\n12;world/wmo/hut.wmo\nnot a line\nx;y\n7;\n",
        );
        assert_eq!(index.len(), 2, "{index:?}");
        // Paths are kept in lower case, as the files are written.
        assert_eq!(index[&189076], "world/a/tree01.m2");
        assert_eq!(index[&12], "world/wmo/hut.wmo");
    }

    fn index(id: u32) -> Option<String> {
        match id {
            100 => Some("props/tree.m2".into()),
            200 => Some("wmo/hut.wmo".into()),
            _ => None,
        }
    }

    #[test]
    fn a_tile_places_its_props_and_buildings_by_file_id() {
        let mut file = ch(b"MVER", &18u32.to_le_bytes());
        file.extend(ch(
            b"MDDF",
            &[
                doodad(
                    100,
                    7,
                    [16000.0, 340.0, 15500.0],
                    [1.0, 90.0, 3.0],
                    1536,
                    0x40,
                ),
                // No file of this id in the folder.
                doodad(101, 8, [0.0; 3], [0.0; 3], 1024, 0x40),
                doodad(101, 9, [0.0; 3], [0.0; 3], 1024, 0x40),
                // Named by an index into a table of names, as 1.12 does: not today's way.
                doodad(0, 10, [0.0; 3], [0.0; 3], 1024, 0),
            ]
            .concat(),
        ));
        file.extend(ch(
            b"MODF",
            &[
                // Its scale is in use and is the building's own size, as Warsong Gulch's are.
                building(
                    200,
                    77,
                    [16100.0, 350.0, 15600.0],
                    [0.0, 209.5, 0.0],
                    0x8 | 0x4,
                    1024,
                ),
                // Placed at twice its size.
                building(200, 78, [0.0; 3], [0.0; 3], 0x8 | 0x4, 2048),
                // A scale that is not in use is not read.
                building(200, 79, [0.0; 3], [0.0; 3], 0x8, 0),
            ]
            .concat(),
        ));
        let placed = placed(&file, index);

        assert_eq!(placed.doodads.len(), 1);
        let d = &placed.doodads[0];
        assert_eq!(
            (d.model.as_str(), d.unique_id, d.scale),
            ("props/tree.m2", 7, 1.5)
        );
        // North is the map's middle less the file's third number, west the middle less its first.
        let want = [MAP_CENTER - 15500.0, MAP_CENTER - 16000.0, 340.0];
        assert!(
            d.position
                .iter()
                .zip(&want)
                .all(|(a, b)| (a - b).abs() < 1e-3),
            "{:?}",
            d.position
        );
        assert_eq!(d.rotation, [1.0, 90.0, 3.0]);

        assert_eq!(
            placed.wmos.iter().map(|w| w.unique_id).collect::<Vec<_>>(),
            vec![77, 79]
        );
        let w = &placed.wmos[0];
        assert_eq!((w.model.as_str(), w.unique_id), ("wmo/hut.wmo", 77));
        assert_eq!((w.doodad_set, w.name_set), (2, 3));
        let want = [MAP_CENTER - 15600.0, MAP_CENTER - 16100.0, 350.0];
        assert!(
            w.position
                .iter()
                .zip(&want)
                .all(|(a, b)| (a - b).abs() < 1e-3),
            "{:?}",
            w.position
        );
        assert_eq!(w.rotation, [0.0, 209.5, 0.0]);
        assert_eq!(
            w.bounds,
            modf_world_box([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]], MAP_CENTER)
        );

        assert_eq!(placed.unknown, vec![101]);
        assert_eq!(placed.passed_over, 2);
    }

    #[test]
    fn a_tile_with_no_placements_places_nothing() {
        let placed = placed(&ch(b"MVER", &18u32.to_le_bytes()), index);
        assert!(placed.doodads.is_empty() && placed.wmos.is_empty());
        assert_eq!((placed.unknown.len(), placed.passed_over), (0, 0));
        // A record cut short is not read past its end.
        let cut = ch(
            b"MDDF",
            &doodad(100, 7, [0.0; 3], [0.0; 3], 1024, 0x40)[..30],
        );
        assert!(super::placed(&cut, index).doodads.is_empty());
    }

    /// A terrain cell at `(3, 4)` whose corner stands at 300 yd, with its 145 heights counted
    /// up from there by hundredths.
    fn cell(flags: u32, holes_low: u16, holes_high: u64) -> Vec<u8> {
        let mut body = vec![0u8; 0x80];
        body[0..4].copy_from_slice(&flags.to_le_bytes());
        body[4..8].copy_from_slice(&3u32.to_le_bytes());
        body[8..12].copy_from_slice(&4u32.to_le_bytes());
        if flags & 0x10000 != 0 {
            body[0x14..0x1c].copy_from_slice(&holes_high.to_le_bytes());
        }
        body[0x3c..0x3e].copy_from_slice(&holes_low.to_le_bytes());
        body[0x70..0x74].copy_from_slice(&300.0f32.to_le_bytes());
        // Another chunk ahead of the heights, as today's files may have.
        body.extend(ch(b"MCCV", &[0u8; 8]));
        let heights: Vec<u8> = (0..145)
            .flat_map(|i| (i as f32 * 0.01).to_le_bytes())
            .collect();
        body.extend(ch(b"MCVT", &heights));
        ch(b"MCNK", &body)
    }

    #[test]
    fn holes_written_the_old_way_cover_two_squares_each_way() {
        assert_eq!(holes_wide(0), 0);
        // The first pair: squares (0,0), (1,0), (0,1), (1,1).
        assert_eq!(holes_wide(0x0001), 0x0303);
        // The last pair of the first row, and the first of the last row.
        assert_eq!(holes_wide(0x0008), 0xc0c0);
        assert_eq!(holes_wide(0x1000), 0x0303 << 48);
    }

    #[test]
    fn a_tiles_own_file_gives_its_ground() {
        let mut file = ch(b"MVER", &18u32.to_le_bytes());
        file.extend(cell(0x2, 0x0001, 0));
        let cells = ground(&file);
        assert_eq!(cells.len(), 1);
        let c = &cells[0];
        assert_eq!((c.index, c.impassable, c.holes), ((3, 4), true, 0x0303));
        assert_eq!(c.heights.len(), 145);
        assert!((c.heights[0] - 300.0).abs() < 1e-4 && (c.heights[144] - 301.44).abs() < 1e-4);

        // Holes written square by square are taken as they are, and the old ones are not read.
        let fine = ground(&cell(0x10000, 0xffff, 0x8000_0000_0000_0001));
        assert_eq!(
            (fine[0].holes, fine[0].impassable),
            (0x8000_0000_0000_0001, false)
        );
        // A cell with no heights is no cell.
        let mut bare = vec![0u8; 0x80];
        bare[4] = 3;
        assert!(ground(&ch(b"MCNK", &bare)).is_empty());
    }

    #[test]
    fn ground_is_unlike_when_a_height_a_hole_or_the_flag_differs() {
        let today = ground(&cell(0x2, 0x0001, 0));
        let same = today[0].clone();
        assert!(!ground_unlike(&today, &same));
        let mut higher = same.clone();
        higher.heights[77] += 0.01;
        assert!(ground_unlike(&today, &higher));
        let mut nearly = same.clone();
        nearly.heights[77] += 0.0002;
        assert!(!ground_unlike(&today, &nearly));
        assert!(ground_unlike(
            &today,
            &Ground {
                holes: 0,
                ..same.clone()
            }
        ));
        assert!(ground_unlike(
            &today,
            &Ground {
                impassable: false,
                ..same.clone()
            }
        ));
        // A cell today's file does not have at all.
        assert!(ground_unlike(
            &today,
            &Ground {
                index: (0, 0),
                ..same
            }
        ));
    }

    #[test]
    fn a_buildings_own_props_are_named_by_file_id() {
        let mut root = ch(b"MVER", &17u32.to_le_bytes());
        root.extend(ch(
            b"MODI",
            &[500u32.to_le_bytes(), 501u32.to_le_bytes()].concat(),
        ));
        root.extend(ch(
            b"MODD",
            &[
                inner(1, [0.0; 3]),
                // The top byte of the number holds flags, not part of it.
                inner(0x0100_0000, [0.0; 3]),
                // Past the building's list.
                inner(9, [0.0; 3]),
            ]
            .concat(),
        ));
        assert_eq!(inner_model_ids(&root), vec![Some(501), Some(500), None]);
        // A 1.12 building names its props, and has no such list.
        let mut old = ch(b"MVER", &17u32.to_le_bytes());
        old.extend(ch(b"MODN", b"a.mdx\0"));
        old.extend(ch(b"MODD", &inner(0, [0.0; 3])));
        assert_eq!(inner_model_ids(&old), Vec::<Option<u32>>::new());
    }

    #[test]
    fn a_folder_gives_its_files_by_path_and_by_file_id() {
        let dir = std::env::temp_dir().join(format!("bgjs-today-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            Folder::open(&dir).is_err(),
            "a folder with no index is no folder"
        );
        std::fs::create_dir_all(dir.join("props")).unwrap();
        std::fs::write(dir.join(INDEX), "100;props/tree.m2\n200;props/gone.m2\n").unwrap();
        std::fs::write(dir.join("props/tree.m2"), b"tree").unwrap();

        let mut folder = Folder::open(&dir).unwrap();
        assert_eq!(folder.note, dir.display().to_string());
        assert_eq!(folder.path_of(100).as_deref(), Some("props/tree.m2"));
        assert_eq!(folder.path_of(5), None);
        assert!(matches!(folder.fetch("props/tree.m2"), Fetched::Found(b) if b == b"tree"));
        // The same file by the name 1.12 would write, with `\` and capitals.
        assert!(matches!(folder.fetch("Props\\Tree.m2"), Fetched::Found(_)));
        assert!(matches!(folder.fetch("props/gone.m2"), Fetched::Missing));
        // Nothing outside the folder is read, whatever a file names.
        assert!(matches!(folder.fetch("../outside.m2"), Fetched::Failed(_)));

        // Kept under its map's name, it is found by the map; a map with no folder has none,
        // and a folder with no index is not passed off as a map with none.
        let kept = dir.join("kept");
        std::fs::create_dir_all(kept.join("pvpzone03")).unwrap();
        std::fs::create_dir_all(kept.join("azeroth")).unwrap();
        std::fs::write(kept.join("pvpzone03").join(INDEX), "100;props/tree.m2\n").unwrap();
        let found = Folder::of_map(&kept, "PVPZone03").unwrap().unwrap();
        assert_eq!(found.path_of(100).as_deref(), Some("props/tree.m2"));
        assert!(Folder::of_map(&kept, "Kalimdor").unwrap().is_none());
        assert!(Folder::of_map(&kept, "Azeroth").is_err());
        assert!(Folder::of_map(&dir.join("nowhere"), "PVPZone03").is_err());

        std::fs::write(dir.join(NOTE), "wowf 1.60.1\nmore\n").unwrap();
        assert_eq!(Folder::open(&dir).unwrap().note, "wowf 1.60.1");
        assert_eq!(Folder::tile_path(29, 30), "tiles/29_30_obj0.adt");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
