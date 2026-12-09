//! A building group's collision tree: which faces a query can ever be handed. The client tests
//! only the faces its descent reaches through the tree's leaves, so a face no leaf lists never
//! stops anyone (benilla-re `systems/models/collisionquery.md`).

use std::collections::BTreeSet;

/// The `MOGP` header's length: the group's sub-chunks start after it.
const MOGP_HEADER: usize = 0x44;

/// One tree node on disk: `u16 flags, i16 negChild, i16 posChild, u16 nFaces, u32 faceStart,
/// f32 planeDist`.
const NODE: usize = 0x10;

/// The node flag that marks a leaf.
const LEAF: u16 = 0x4;

/// A top-level chunk's payload, by its magic as stored on disk (reversed).
fn top_chunk<'a>(bytes: &'a [u8], magic_on_disk: &[u8; 4]) -> Option<&'a [u8]> {
    chunk_from(bytes, 0, magic_on_disk)
}

/// The payload of the first chunk named `magic_on_disk` in the chunk run starting at `off`.
fn chunk_from<'a>(bytes: &'a [u8], mut off: usize, magic_on_disk: &[u8; 4]) -> Option<&'a [u8]> {
    while off.checked_add(8)? <= bytes.len() {
        let size = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().ok()?) as usize;
        let start = off + 8;
        let end = start.checked_add(size)?;
        if end > bytes.len() {
            return None;
        }
        if &bytes[off..off + 4] == magic_on_disk {
            return Some(&bytes[start..end]);
        }
        off = end;
    }
    None
}

/// A sub-chunk of a group file's `MOGP`, by its magic as stored on disk: `b"NBOM"` for the
/// tree's nodes, `b"RBOM"` for the face references its leaves index.
pub fn mogp_subchunk<'a>(group_bytes: &'a [u8], magic_on_disk: &[u8; 4]) -> Option<&'a [u8]> {
    let mogp = top_chunk(group_bytes, b"PGOM")?;
    chunk_from(mogp, MOGP_HEADER, magic_on_disk)
}

/// What a descent from the tree's root can reach.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BspReach {
    /// Face numbers listed by a leaf the descent enters.
    pub faces: BTreeSet<u16>,
    /// Child links and leaf spans that point outside the data.
    pub malformed: usize,
}

/// The faces reachable from node 0 of `mobn` through the references in `mobr` (`u16` each).
/// Links that loop are followed once; links and spans outside the data are counted.
pub fn bsp_reachable(mobn: &[u8], mobr: &[u8]) -> BspReach {
    let n = mobn.len() / NODE;
    let n_refs = mobr.len() / 2;
    let mut reach = BspReach::default();
    let mut seen = vec![false; n];
    let mut stack: Vec<usize> = if n > 0 { vec![0] } else { Vec::new() };
    while let Some(i) = stack.pop() {
        if std::mem::replace(&mut seen[i], true) {
            continue;
        }
        let b = &mobn[i * NODE..(i + 1) * NODE];
        let flags = u16::from_le_bytes([b[0], b[1]]);
        if flags & LEAF != 0 {
            let count = u16::from_le_bytes([b[6], b[7]]) as usize;
            let start = u32::from_le_bytes([b[8], b[9], b[10], b[11]]) as usize;
            match start.checked_add(count).filter(|&end| end <= n_refs) {
                Some(end) => reach.faces.extend(
                    mobr[start * 2..end * 2]
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|r| u16::from_le_bytes(*r)),
                ),
                None => reach.malformed += 1,
            }
            continue;
        }
        for at in [2, 4] {
            let child = i16::from_le_bytes([b[at], b[at + 1]]);
            // A negative link is no child.
            let Ok(child) = usize::try_from(child) else {
                continue;
            };
            if child < n {
                stack.push(child);
            } else {
                reach.malformed += 1;
            }
        }
    }
    reach
}

/// Builders for group files in tests.
#[cfg(test)]
pub(crate) mod testkit {
    /// A group file: `MVER`, then `MOGP` with a blank header and these sub-chunks, magics as on
    /// disk (reversed).
    pub(crate) fn fake_group(subchunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut mogp = vec![0u8; 0x44];
        for (magic, payload) in subchunks {
            mogp.extend_from_slice(*magic);
            mogp.extend((payload.len() as u32).to_le_bytes());
            mogp.extend_from_slice(payload);
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"REVM");
        out.extend(4u32.to_le_bytes());
        out.extend(17u32.to_le_bytes());
        out.extend_from_slice(b"PGOM");
        out.extend((mogp.len() as u32).to_le_bytes());
        out.extend(mogp);
        out
    }

    /// One tree node as it lies on disk.
    pub(crate) fn node(flags: u16, neg: i16, pos: i16, n: u16, start: u32) -> [u8; 16] {
        let mut b = [0u8; 16];
        b[0..2].copy_from_slice(&flags.to_le_bytes());
        b[2..4].copy_from_slice(&neg.to_le_bytes());
        b[4..6].copy_from_slice(&pos.to_le_bytes());
        b[6..8].copy_from_slice(&n.to_le_bytes());
        b[8..12].copy_from_slice(&start.to_le_bytes());
        b
    }

    /// A face-reference list as it lies on disk.
    pub(crate) fn refs(faces: &[u16]) -> Vec<u8> {
        faces.iter().flat_map(|f| f.to_le_bytes()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::testkit::*;
    use super::*;

    #[test]
    fn a_split_reaches_both_leaves_and_nothing_else() {
        // 0: a split into 1 and 2. 1: a leaf of [0, 1]. 2: a leaf of [2]. 3: a leaf nobody
        // points at, of [3].
        let mobn = [
            node(0, 1, 2, 0, 0),
            node(4, -1, -1, 2, 0),
            node(4, -1, -1, 1, 2),
            node(4, -1, -1, 1, 3),
        ]
        .concat();
        let r = bsp_reachable(&mobn, &refs(&[0, 1, 2, 3]));
        assert_eq!(r.faces.into_iter().collect::<Vec<_>>(), vec![0, 1, 2]);
        assert_eq!(r.malformed, 0);
    }

    #[test]
    fn bsp_survives_cycles_and_bad_refs() {
        // Two nodes pointing at each other.
        let cyc = [node(0, 1, 0, 0, 0), node(0, 0, 1, 0, 0)].concat();
        assert!(bsp_reachable(&cyc, &[]).faces.is_empty());
        // A child past the end.
        let bad = [node(0, 7, -1, 0, 0)].concat();
        assert_eq!(bsp_reachable(&bad, &[]).malformed, 1);
        // A leaf whose span runs past the reference list.
        let span = [node(4, -1, -1, 5, 0)].concat();
        let r = bsp_reachable(&span, &refs(&[0, 1]));
        assert_eq!(r.malformed, 1);
        assert!(r.faces.is_empty());
        // A span whose start alone overflows.
        let far = [node(4, -1, -1, 1, u32::MAX)].concat();
        assert_eq!(bsp_reachable(&far, &refs(&[0, 1])).malformed, 1);
        assert!(bsp_reachable(&[], &[]).faces.is_empty());
        // Less than one node.
        assert!(bsp_reachable(&[0u8; 7], &[]).faces.is_empty());
    }

    #[test]
    fn subchunks_are_found_past_the_mogp_header() {
        let bytes = fake_group(&[(b"YPOM", &[0u8, 1][..]), (b"NBOM", &[9u8; 16][..])]);
        assert_eq!(mogp_subchunk(&bytes, b"NBOM"), Some(&[9u8; 16][..]));
        assert_eq!(mogp_subchunk(&bytes, b"RBOM"), None);
        // A file cut short.
        assert_eq!(mogp_subchunk(&bytes[..10], b"NBOM"), None);
    }
}
