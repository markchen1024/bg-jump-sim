//! What a map's collision needs from today's client, found by walking from the map's table of
//! tiles, and the folder it is written into (`bgjs_collision::today` reads it).
//!
//! The walk: the table (`.wdt`) names each tile's files by file id; a tile's file of placements
//! names the models and the buildings it places; a building names its group files and the
//! models of its own props. A model's hull is in the model's own file. Nothing else is taken:
//! no textures, no sounds, nothing that is drawn.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::BufRead;
use std::path::Path;

use anyhow::Context;

/// The index of a folder: `file id;path` lines.
pub const INDEX: &str = "index.csv";
/// What the folder was written from, in its first line.
pub const NOTE: &str = "export.txt";

/// A tile of a map, and the file ids of its two files that bear on collision.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub x: u32,
    pub y: u32,
    /// The tile's own file, which holds its ground.
    pub ground: u32,
    /// Its file of placements (`_obj0`).
    pub placements: u32,
}

/// A placement names its model by file id (`MDDF`).
const MODEL_BY_FILE_ID: u16 = 0x40;
/// A placement names its building by file id (`MODF`).
const BUILDING_BY_FILE_ID: u16 = 0x8;

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

/// The body of the first chunk named `tag` as one reads it (the file writes it backwards).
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

/// Each value once, in the order it first comes.
fn once(values: impl Iterator<Item = u32>) -> Vec<u32> {
    let mut seen = BTreeSet::new();
    values.filter(|v| seen.insert(*v)).collect()
}

/// The tiles a map's table names (`MAID`: for each of 64 rows of 64 tiles, eight file ids, the
/// tile's own file first and its file of placements second).
pub fn tiles(wdt: &[u8]) -> Vec<Tile> {
    let ids = chunk(wdt, b"MAID").unwrap_or(&[]);
    ids.as_chunks::<32>()
        .0
        .iter()
        .take(64 * 64)
        .enumerate()
        .filter(|(_, e)| u32_at(&e[..], 0) != 0)
        .map(|(i, e)| Tile {
            x: (i % 64) as u32,
            y: (i / 64) as u32,
            ground: u32_at(e, 0),
            placements: u32_at(e, 4),
        })
        .collect()
}

/// The file ids of the models and of the buildings a tile's file of placements places by file
/// id, each once, in the file's order.
pub fn placed(obj0: &[u8]) -> (Vec<u32>, Vec<u32>) {
    let models = chunk(obj0, b"MDDF")
        .unwrap_or(&[])
        .as_chunks::<36>()
        .0
        .iter();
    let buildings = chunk(obj0, b"MODF")
        .unwrap_or(&[])
        .as_chunks::<64>()
        .0
        .iter();
    (
        once(
            models
                .filter(|e| u16_at(&e[..], 34) & MODEL_BY_FILE_ID != 0)
                .map(|e| u32_at(e, 0)),
        ),
        once(
            buildings
                .filter(|e| u16_at(&e[..], 56) & BUILDING_BY_FILE_ID != 0)
                .map(|e| u32_at(e, 0)),
        ),
    )
}

/// The file ids of a building's group files, in the building's order, and of the models of its
/// own props. A group the building has no file for is 0.
pub fn parts(root: &[u8]) -> (Vec<u32>, Vec<u32>) {
    // The header's second number is how many groups the building has; the list of group files
    // (`GFID`) goes on with the same groups at coarser levels of detail, which nothing collides
    // with.
    let groups = chunk(root, b"MOHD")
        .filter(|h| h.len() >= 8)
        .map_or(0, |h| u32_at(h, 4) as usize);
    let ids = |tag| {
        chunk(root, tag)
            .unwrap_or(&[])
            .as_chunks::<4>()
            .0
            .iter()
            .map(|e| u32::from_le_bytes(*e))
    };
    (
        ids(b"GFID").take(groups).collect(),
        once(ids(b"MODI").filter(|id| *id != 0)),
    )
}

/// The path a file is written under: the name the list of names gives it, in lower case, when
/// that is a path that stays inside the folder and ends as the file's kind does; otherwise
/// `by-id/<file id>.<kind>`.
pub fn path_for(id: u32, name: Option<&str>, kind: &str) -> String {
    let path = name.map(|n| n.to_ascii_lowercase().replace('\\', "/"));
    let plain = |part: &str| {
        !part.is_empty()
            && part.trim() == part
            && !part.starts_with('.')
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || " _-.+()&',!#".contains(c))
    };
    match path {
        Some(path) if path.ends_with(&format!(".{kind}")) && path.split('/').all(plain) => path,
        _ => format!("by-id/{id}.{kind}"),
    }
}

/// One line of a list of names.
fn line_of(line: &str) -> Option<(u32, &str)> {
    let (id, path) = line.trim().split_once(';')?;
    Some((id.trim().parse().ok()?, path.trim())).filter(|(_, path)| !path.is_empty())
}

/// The file id a list of names (`file id;path` lines) gives a path, whatever its case.
pub fn id_of(list: impl BufRead, path: &str) -> anyhow::Result<Option<u32>> {
    for line in list.lines() {
        let line = line?;
        if let Some((id, name)) = line_of(&line) {
            if name.eq_ignore_ascii_case(path) {
                return Ok(Some(id));
            }
        }
    }
    Ok(None)
}

/// The names a list of names gives these file ids.
pub fn names_of(list: impl BufRead, ids: &BTreeSet<u32>) -> anyhow::Result<HashMap<u32, String>> {
    let mut names = HashMap::new();
    for line in list.lines() {
        let line = line?;
        if let Some((id, name)) = line_of(&line) {
            if ids.contains(&id) {
                names.insert(id, name.to_string());
            }
        }
    }
    Ok(names)
}

/// Gives a file of today's client by its file id.
pub type Read<'a> = &'a dyn Fn(u32) -> anyhow::Result<Vec<u8>>;
/// Gives the names a list of names has for a set of file ids.
pub type Names<'a> = &'a dyn Fn(&BTreeSet<u32>) -> anyhow::Result<HashMap<u32, String>>;

/// What an export wrote.
#[derive(Debug, Default, PartialEq)]
pub struct Summary {
    pub tiles: u32,
    pub buildings: u32,
    pub groups: u32,
    pub models: u32,
    /// Files by a name of their own, the rest being under `by-id/`.
    pub named: u32,
    /// Files the storage would not give: `what: why`.
    pub unread: Vec<String>,
}

/// Writes the folder for the map whose table is the file `wdt`. `read` gives a file of today's
/// client by its file id, `names` the names of a set of file ids, and `note` is the first line
/// of the folder's note: the product and version it is written from.
pub fn export(
    read: Read,
    wdt: u32,
    names: Names,
    out: &Path,
    note: &str,
) -> anyhow::Result<Summary> {
    let mut summary = Summary::default();
    let table = read(wdt).context("reading the map's table of tiles")?;
    let tiles = tiles(&table);
    anyhow::ensure!(
        !tiles.is_empty(),
        "file {wdt} names no tiles by file id: it is not the table of a map of today's client"
    );
    // A folder that is there and is not one of these is not written into.
    let taken = out
        .read_dir()
        .is_ok_and(|mut entries| entries.next().is_some());
    anyhow::ensure!(
        !taken || out.join(INDEX).is_file(),
        "{} holds something else: give a folder that is empty, or one written by this tool",
        out.display()
    );

    // What is written, by path; and the models and buildings, by file id.
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut models: BTreeSet<u32> = BTreeSet::new();
    let mut buildings: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
    let take = |summary: &mut Summary, what: String, id: u32| match read(id) {
        Ok(bytes) => Some(bytes),
        Err(why) => {
            summary.unread.push(format!("{what}: {why}"));
            None
        }
    };
    for tile in &tiles {
        let Tile { x, y, .. } = tile;
        if let Some(bytes) = take(&mut summary, format!("ground of tile {x}_{y}"), tile.ground) {
            files.insert(format!("tiles/{x}_{y}.adt"), bytes);
        }
        let what = format!("placements of tile {x}_{y}");
        let Some(bytes) = take(&mut summary, what, tile.placements) else {
            continue;
        };
        let (tile_models, tile_buildings) = placed(&bytes);
        files.insert(format!("tiles/{x}_{y}_obj0.adt"), bytes);
        summary.tiles += 1;
        models.extend(tile_models);
        for id in tile_buildings {
            if buildings.contains_key(&id) {
                continue;
            }
            if let Some(root) = take(&mut summary, format!("building {id}"), id) {
                models.extend(parts(&root).1);
                buildings.insert(id, root);
            }
        }
    }

    let asked: BTreeSet<u32> = models.iter().chain(buildings.keys()).copied().collect();
    let names = names(&asked)?;
    let mut index: BTreeMap<u32, String> = BTreeMap::new();
    // Two file ids are never written under one path: the later goes under its file id.
    let path = |files: &BTreeMap<String, Vec<u8>>, id: u32, kind: &str| {
        let named = path_for(id, names.get(&id).map(String::as_str), kind);
        if files.contains_key(&named) {
            path_for(id, None, kind)
        } else {
            named
        }
    };
    for (id, root) in buildings {
        let at = path(&files, id, "wmo");
        let stem = at.trim_end_matches(".wmo").to_string();
        for (number, group) in parts(&root).0.into_iter().enumerate() {
            let what = format!("group {number} of building {id}");
            if let Some(bytes) = take(&mut summary, what, group) {
                files.insert(format!("{stem}_{number:03}.wmo"), bytes);
                summary.groups += 1;
            }
        }
        summary.named += u32::from(!at.starts_with("by-id/"));
        summary.buildings += 1;
        files.insert(at.clone(), root);
        index.insert(id, at);
    }
    for id in models {
        if let Some(bytes) = take(&mut summary, format!("model {id}"), id) {
            let at = path(&files, id, "m2");
            summary.named += u32::from(!at.starts_with("by-id/"));
            summary.models += 1;
            files.insert(at.clone(), bytes);
            index.insert(id, at);
        }
    }

    let lines: String = index
        .iter()
        .map(|(id, at)| format!("{id};{at}\n"))
        .collect();
    files.insert(INDEX.to_string(), lines.into_bytes());
    let about = format!(
        "{note}\nmap table: file {wdt}\ntiles {}, buildings {} in {} group files, models {}\n\
         Written by bgjs-today out of a game's own storage. These are the game's files: keep \
         them out of any repository and off any shared drive.\n",
        summary.tiles, summary.buildings, summary.groups, summary.models
    );
    files.insert(NOTE.to_string(), about.into_bytes());
    for (at, bytes) in &files {
        let to = out.join(at);
        let dir = to.parent().unwrap_or(out);
        std::fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()))?;
        std::fs::write(&to, bytes).with_context(|| format!("writing {}", to.display()))?;
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One chunk as a file has it: the tag backwards, the size, the body.
    fn chunk(tag: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out: Vec<u8> = tag.iter().rev().copied().collect();
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(body);
        out
    }

    fn u32s(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    /// A table of tiles with one tile at `(x, y)`.
    fn table(x: usize, y: usize, ground: u32, placements: u32) -> Vec<u8> {
        let mut ids = vec![0u32; 64 * 64 * 8];
        let at = (y * 64 + x) * 8;
        ids[at] = ground;
        ids[at + 1] = placements;
        // The other six are files that bear on nothing here.
        ids[at + 2..at + 8].copy_from_slice(&[9, 9, 9, 9, 9, 9]);
        let mut wdt = chunk(b"MVER", &u32s(&[18]));
        wdt.extend(chunk(b"MAID", &u32s(&ids)));
        wdt
    }

    fn doodad(id: u32, flags: u16) -> Vec<u8> {
        let mut e = u32s(&[id, 1]);
        e.extend([0u8; 24]);
        e.extend(1024u16.to_le_bytes());
        e.extend(flags.to_le_bytes());
        e
    }

    fn building(id: u32, flags: u16) -> Vec<u8> {
        let mut e = u32s(&[id, 1]);
        e.extend([0u8; 48]);
        e.extend(flags.to_le_bytes());
        e.extend([0u8; 6]);
        e
    }

    /// A tile's file of placements: two models, one of them twice, one named the old way, and
    /// one building.
    fn placements() -> Vec<u8> {
        let mut obj0 = chunk(b"MVER", &u32s(&[18]));
        obj0.extend(chunk(
            b"MDDF",
            &[
                doodad(100, 0x40),
                doodad(101, 0x240),
                doodad(100, 0x40),
                doodad(3, 0),
            ]
            .concat(),
        ));
        obj0.extend(chunk(
            b"MODF",
            &[building(200, 0xc), building(4, 0)].concat(),
        ));
        obj0
    }

    /// A building of two groups, each at two levels of detail, with two props of its own.
    fn hut() -> Vec<u8> {
        let mut header = vec![0u8; 64];
        header[4..8].copy_from_slice(&2u32.to_le_bytes());
        let mut root = chunk(b"MVER", &u32s(&[17]));
        root.extend(chunk(b"MOHD", &header));
        root.extend(chunk(b"MODI", &u32s(&[500, 100, 500])));
        root.extend(chunk(b"GFID", &u32s(&[300, 301, 310, 311])));
        root
    }

    #[test]
    fn a_maps_table_names_its_tiles() {
        assert_eq!(
            tiles(&table(29, 30, 7001, 7002)),
            vec![Tile {
                x: 29,
                y: 30,
                ground: 7001,
                placements: 7002
            }]
        );
        // A table of 1.12, which names no file ids, names no tiles.
        assert!(tiles(&chunk(b"MAIN", &[1u8; 64 * 64 * 8])).is_empty());
    }

    #[test]
    fn a_tiles_placements_name_what_they_place_by_file_id() {
        assert_eq!(placed(&placements()), (vec![100, 101], vec![200]));
        assert_eq!(placed(&chunk(b"MVER", &u32s(&[18]))), (vec![], vec![]));
    }

    #[test]
    fn a_building_names_its_groups_and_the_models_of_its_props() {
        // The groups at the first level of detail, and each model once.
        assert_eq!(parts(&hut()), (vec![300, 301], vec![500, 100]));
        // A building of 1.12, which names neither, has neither.
        let mut old = chunk(b"MVER", &u32s(&[17]));
        old.extend(chunk(b"MOHD", &[0u8; 64]));
        assert_eq!(parts(&old), (vec![], vec![]));
    }

    #[test]
    fn a_file_goes_under_its_name_or_under_its_file_id() {
        assert_eq!(
            path_for(5, Some("World\\WMO\\Hut.wmo"), "wmo"),
            "world/wmo/hut.wmo"
        );
        assert_eq!(
            path_for(5, Some("world/a b/tree-01_x.m2"), "m2"),
            "world/a b/tree-01_x.m2"
        );
        assert_eq!(path_for(5, None, "m2"), "by-id/5.m2");
        // Not the kind of file it is.
        assert_eq!(path_for(5, Some("world/tree.mdx"), "m2"), "by-id/5.m2");
        // Names that would leave the folder, or that no folder takes.
        for name in [
            "../tree.m2",
            "world/../../tree.m2",
            "/tree.m2",
            "c:/tree.m2",
            "world//tree.m2",
            "./tree.m2",
            ".m2",
            "world/tr\"ee.m2",
            "world/tree.m2 ",
        ] {
            assert_eq!(path_for(5, Some(name), "m2"), "by-id/5.m2", "{name}");
        }
    }

    #[test]
    fn a_list_of_names_gives_ids_and_names() {
        let list = "1;world/maps/x/x.wdt\r\n2;World/Maps/Y/Y.wdt\nnot a line\n;\n9;a.m2\n10;b.m2\n";
        assert_eq!(
            id_of(list.as_bytes(), "world/maps/y/y.wdt").unwrap(),
            Some(2)
        );
        assert_eq!(id_of(list.as_bytes(), "world/maps/z/z.wdt").unwrap(), None);
        let names = names_of(list.as_bytes(), &BTreeSet::from([9, 2, 77])).unwrap();
        assert_eq!(names.len(), 2);
        assert_eq!(
            (names[&9].as_str(), names[&2].as_str()),
            ("a.m2", "World/Maps/Y/Y.wdt")
        );
    }

    #[test]
    fn an_export_writes_the_folder_the_simulator_reads() {
        let files: HashMap<u32, Vec<u8>> = HashMap::from([
            (1, table(29, 30, 7001, 7002)),
            (7001, b"ground".to_vec()),
            (7002, placements()),
            (100, b"tree".to_vec()),
            (101, b"rock".to_vec()),
            (200, hut()),
            (300, b"group 0".to_vec()),
            (301, b"group 1".to_vec()),
            // 500, a prop of the hut's, is not in the storage.
        ]);
        let read = |id: u32| {
            files
                .get(&id)
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("no file {id}"))
        };
        let names = |ids: &BTreeSet<u32>| {
            // Asked for the models and the buildings, and for nothing else.
            assert_eq!(
                ids.iter().copied().collect::<Vec<_>>(),
                vec![100, 101, 200, 500]
            );
            Ok(HashMap::from([
                (100, "World\\Trees\\Tree.m2".to_string()),
                (200, "world/wmo/hut.wmo".to_string()),
            ]))
        };
        let out = std::env::temp_dir().join(format!("bgjs-today-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        let summary = export(&read, 1, &names, &out, "wowf 1.2.3").unwrap();

        let text = |path: &str| std::fs::read_to_string(out.join(path)).unwrap();
        assert_eq!(
            std::fs::read(out.join("tiles/29_30.adt")).unwrap(),
            b"ground"
        );
        assert_eq!(
            std::fs::read(out.join("tiles/29_30_obj0.adt")).unwrap(),
            placements()
        );
        assert_eq!(text("world/trees/tree.m2"), "tree");
        assert_eq!(text("by-id/101.m2"), "rock");
        assert_eq!(std::fs::read(out.join("world/wmo/hut.wmo")).unwrap(), hut());
        assert_eq!(text("world/wmo/hut_000.wmo"), "group 0");
        assert_eq!(text("world/wmo/hut_001.wmo"), "group 1");
        // Each file that is asked for by file id, by its id.
        assert_eq!(
            text(INDEX),
            "100;world/trees/tree.m2\n101;by-id/101.m2\n200;world/wmo/hut.wmo\n"
        );
        assert_eq!(text(NOTE).lines().next(), Some("wowf 1.2.3"));
        assert_eq!(
            summary,
            Summary {
                tiles: 1,
                buildings: 1,
                groups: 2,
                models: 2,
                named: 2,
                unread: vec!["model 500: no file 500".to_string()],
            }
        );

        // A second export into the folder writes it again; a folder that is not one is left alone.
        assert!(export(&read, 1, &names, &out, "wowf 1.2.4").is_ok());
        assert_eq!(text(NOTE).lines().next(), Some("wowf 1.2.4"));
        let other = out.join("by-id");
        assert!(export(&read, 1, &names, &other, "x").is_err());
        // A table with no tiles is no map of today's client.
        let read_old = |_: u32| Ok(chunk(b"MAIN", &[0u8; 8]));
        let empty = out.join("empty");
        assert!(export(&read_old, 1, &names, &empty, "x").is_err());
        assert!(!empty.exists());
        let _ = std::fs::remove_dir_all(&out);
    }
}
