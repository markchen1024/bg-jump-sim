//! Which of a building group's faces the client's mover collides with, and which of those are
//! never drawn (benilla-re `systems/models/collisionquery.md`, `systems/models/model.md`).

use std::collections::BTreeSet;

use anyhow::{bail, Context};
use benilla_wmo::{parse_wmo, ParsedWmo};

use crate::bsp::{bsp_reachable, mogp_subchunk};
use crate::face::Tri;

/// The per-face flag the walking query rejects: its mask is `0x84`, and `0x80` is the query's
/// own visited mark, which no file carries.
pub const MOPY_DETAIL: u8 = 0x04;

/// The material id of a face with no material: it collides and is never drawn.
pub const NO_MATERIAL: u8 = 0xFF;

/// A face the mover tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picked {
    pub index: u32,
    /// The face has no material, so nothing shows where it stops you.
    pub invisible: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FaceSelection {
    pub picked: Vec<Picked>,
    /// Faces left out for carrying [`MOPY_DETAIL`].
    pub detail_skipped: u32,
    /// Faces that pass the flag test and that the tree never reaches. benilla collides with
    /// these; the client does not.
    pub unreachable: u32,
}

/// Of a group's faces, `(flags, material id)` each, those the mover tests: within the tree's
/// reach and clear of [`MOPY_DETAIL`]. No test of which way a face points is made here; the
/// mover applies its own when it sweeps.
pub fn select_faces(mopy: &[(u8, u8)], reach: &BTreeSet<u16>) -> FaceSelection {
    let mut out = FaceSelection::default();
    for (f, &(flags, material)) in mopy.iter().enumerate() {
        if flags & MOPY_DETAIL != 0 {
            out.detail_skipped += 1;
        } else if u16::try_from(f).is_ok_and(|f| reach.contains(&f)) {
            out.picked.push(Picked {
                index: f as u32,
                invisible: material == NO_MATERIAL,
            });
        } else {
            out.unreachable += 1;
        }
    }
    out
}

/// One group file's collision faces in the building's own space.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GroupFaces {
    /// `(face number, corners, invisible)`.
    pub faces: Vec<(u32, Tri, bool)>,
    pub detail_skipped: u32,
    pub unreachable: u32,
    /// Tree links and spans outside the data, plus faces naming a vertex the group lacks.
    pub malformed_bsp: usize,
}

/// The faces of one group file that the mover tests, wound as the file winds them.
pub fn group_faces(group_bytes: &[u8]) -> anyhow::Result<GroupFaces> {
    let parsed =
        parse_wmo(&mut std::io::Cursor::new(group_bytes)).context("not a readable WMO file")?;
    let ParsedWmo::Group(group) = parsed else {
        bail!("a WMO root file, where a group file was wanted");
    };
    let n_faces = group.vertex_indices.len() / 3;
    let mopy: Vec<(u8, u8)> = (0..n_faces)
        .map(|f| {
            group
                .material_info
                .get(f)
                .map_or((0, 0), |m| (m.flags, m.material_id))
        })
        .collect();
    let reach = bsp_reachable(
        mogp_subchunk(group_bytes, b"NBOM").unwrap_or(&[]),
        mogp_subchunk(group_bytes, b"RBOM").unwrap_or(&[]),
    );
    let selection = select_faces(&mopy, &reach.faces);
    let mut out = GroupFaces {
        faces: Vec::with_capacity(selection.picked.len()),
        detail_skipped: selection.detail_skipped,
        unreachable: selection.unreachable,
        // A leaf naming a face the group does not have is as broken as a link out of the tree.
        malformed_bsp: reach.malformed
            + reach
                .faces
                .iter()
                .filter(|&&f| f as usize >= n_faces)
                .count(),
    };
    for p in selection.picked {
        let corner = |k: usize| {
            let vi = *group.vertex_indices.get(p.index as usize * 3 + k)? as usize;
            let v = group.vertex_positions.get(vi)?;
            Some([v.x, v.y, v.z])
        };
        match (corner(0), corner(1), corner(2)) {
            (Some(a), Some(b), Some(c)) => out.faces.push((p.index, [a, b, c], p.invisible)),
            _ => out.malformed_bsp += 1,
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bsp::testkit::*;

    #[test]
    fn detail_and_unreachable_faces_are_left_out_and_counted() {
        let reach = [0u16, 1, 2].into_iter().collect();
        // Face 1 is DETAIL; face 3 is beyond the tree's reach.
        let mopy = [(0x00, 3), (0x04, 3), (0x08, 0xFF), (0x00, 3)];
        let s = select_faces(&mopy, &reach);
        assert_eq!(
            s.picked
                .iter()
                .map(|p| (p.index, p.invisible))
                .collect::<Vec<_>>(),
            vec![(0, false), (2, true)]
        );
        assert_eq!((s.detail_skipped, s.unreachable), (1, 1));
    }

    const V: [[f32; 3]; 4] = [
        [0.0, 0.0, 0.0],
        [4.0, 0.0, 0.0],
        [0.0, 4.0, 0.0],
        [0.0, 0.0, 4.0],
    ];

    fn floats(v: &[[f32; 3]]) -> Vec<u8> {
        v.iter().flatten().flat_map(|f| f.to_le_bytes()).collect()
    }

    /// Four faces over [`V`]: 0 drawn, 1 DETAIL, 2 with no material, 3 the tree never reaches.
    fn four_face_group(indices: &[u16]) -> Vec<u8> {
        fake_group(&[
            (b"YPOM", &[0x00, 5, 0x04, 5, 0x08, 0xFF, 0x00, 5][..]),
            (b"IVOM", &refs(indices)),
            (b"TVOM", &floats(&V)),
            (b"NBOM", &node(4, -1, -1, 3, 0)),
            (b"RBOM", &refs(&[0, 1, 2])),
        ])
    }

    #[test]
    fn a_group_file_gives_the_faces_the_mover_tests_in_file_winding() {
        let bytes = four_face_group(&[0, 1, 2, 0, 2, 3, 1, 2, 3, 0, 1, 3]);
        let g = group_faces(&bytes).unwrap();
        assert_eq!(
            g.faces,
            vec![
                (0, [V[0], V[1], V[2]], false),
                (2, [V[1], V[2], V[3]], true)
            ]
        );
        assert_eq!(
            (g.detail_skipped, g.unreachable, g.malformed_bsp),
            (1, 1, 0)
        );
    }

    #[test]
    fn a_face_naming_a_missing_vertex_is_counted_and_left_out() {
        let bytes = four_face_group(&[0, 1, 99, 0, 2, 3, 1, 2, 3, 0, 1, 3]);
        let g = group_faces(&bytes).unwrap();
        assert_eq!(g.faces, vec![(2, [V[1], V[2], V[3]], true)]);
        assert_eq!(g.malformed_bsp, 1);
    }

    #[test]
    fn a_group_with_no_tree_collides_nothing() {
        let bytes = fake_group(&[
            (b"YPOM", &[0x00, 5][..]),
            (b"IVOM", &refs(&[0, 1, 2])),
            (b"TVOM", &floats(&V)),
        ]);
        let g = group_faces(&bytes).unwrap();
        assert!(g.faces.is_empty());
        assert_eq!(g.unreachable, 1);
    }

    #[test]
    fn a_root_file_is_refused() {
        // MVER then MOHD: a root, which has no faces of its own.
        let mut root = Vec::new();
        root.extend_from_slice(b"REVM");
        root.extend(4u32.to_le_bytes());
        root.extend(17u32.to_le_bytes());
        root.extend_from_slice(b"DHOM");
        root.extend(8u32.to_le_bytes());
        root.extend([0u8; 8]);
        assert!(group_faces(&root).is_err());
    }
}
