//! The overlay's geometry: the drawn faces as plain triangle lists, one list per map tile and
//! class of face.

use std::collections::BTreeMap;

use benilla_assets::coords::wow_to_bevy;
use bgjs_collision::{CollisionSet, FaceClass};

use crate::style::{face_rgba, OverlayStyle};

/// One tile's faces of one class: three vertices a face, none shared, so each face keeps its
/// own flat colour.
#[derive(Clone, Debug, PartialEq)]
pub struct Bucket {
    /// The ADT tile the faces' middles lie in.
    pub tile: (u32, u32),
    pub class: FaceClass,
    /// Bevy space.
    pub positions: Vec<[f32; 3]>,
    /// sRGB values in 0..1 with alpha, one per vertex.
    pub colors: Vec<[f32; 4]>,
    /// For each triangle here, its index in the set's faces.
    pub faces: Vec<u32>,
}

/// The faces the style draws, bucketed by the tile under each face's middle and by class, in
/// tile order.
pub fn build_buckets(set: &CollisionSet, style: &OverlayStyle) -> Vec<Bucket> {
    let mut buckets: BTreeMap<((u32, u32), u8), Bucket> = BTreeMap::new();
    for (i, face) in set.faces.iter().enumerate() {
        let Some(rgba) = face_rgba(face, style) else {
            continue;
        };
        let v = &face.v;
        let tile = benilla_formats::world_to_tile(
            (v[0][0] + v[1][0] + v[2][0]) / 3.0,
            (v[0][1] + v[1][1] + v[2][1]) / 3.0,
        );
        let bucket = buckets
            .entry((tile, face.class as u8))
            .or_insert_with(|| Bucket {
                tile,
                class: face.class,
                positions: Vec::new(),
                colors: Vec::new(),
                faces: Vec::new(),
            });
        for corner in v {
            bucket.positions.push(wow_to_bevy(*corner).to_array());
            bucket.colors.push(rgba);
        }
        bucket.faces.push(i as u32);
    }
    buckets.into_values().collect()
}

#[cfg(test)]
mod tests {
    use benilla_assets::coords::wow_to_bevy;
    use bevy::math::Vec3;
    use bgjs_collision::CollisionSet;

    use super::*;

    #[test]
    fn buckets_hold_every_drawn_face_once_in_bevy_space() {
        let d = CollisionSet::demo();
        let s = OverlayStyle::default();
        let b = build_buckets(&d, &s);
        let n: usize = b.iter().map(|b| b.faces.len()).sum();
        assert_eq!(n, d.faces.len());
        let mut all: Vec<u32> = b.iter().flat_map(|b| b.faces.iter().copied()).collect();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), d.faces.len());
        for bk in &b {
            assert_eq!(bk.positions.len(), bk.faces.len() * 3);
            assert_eq!(bk.colors.len(), bk.positions.len());
        }
        let f0 = b[0].faces[0] as usize;
        assert_eq!(Vec3::from(b[0].positions[0]), wow_to_bevy(d.faces[f0].v[0]));
        assert_eq!(
            b[0].colors[0],
            crate::style::face_rgba(&d.faces[f0], &s).unwrap()
        );
    }

    #[test]
    fn only_the_faces_the_style_draws_are_in_the_buckets() {
        let d = CollisionSet::demo();
        let hidden = OverlayStyle {
            only_invisible: true,
            ..Default::default()
        };
        let m: usize = build_buckets(&d, &hidden)
            .iter()
            .map(|b| b.faces.len())
            .sum();
        assert_eq!(
            m as u32,
            d.stats.faces_by_class[2] + d.stats.faces_by_class[3]
        );
        let off = OverlayStyle {
            on: false,
            ..Default::default()
        };
        assert!(build_buckets(&d, &off).is_empty());
    }

    /// Each class is drawn as a layer of its own, so that where two classes overlap the order
    /// they blend in is the same on every tile.
    #[test]
    fn a_bucket_holds_faces_of_one_class() {
        let d = CollisionSet::demo();
        let b = build_buckets(&d, &OverlayStyle::default());
        for bk in &b {
            assert!(bk
                .faces
                .iter()
                .all(|&f| d.faces[f as usize].class == bk.class));
        }
        for class in bgjs_collision::FaceClass::ALL {
            assert!(b.iter().any(|bk| bk.class == class), "{class:?}");
        }
    }

    #[test]
    fn a_face_lies_in_the_bucket_of_the_tile_under_its_middle() {
        let d = CollisionSet::demo();
        let b = build_buckets(&d, &OverlayStyle::default());
        // The demo sits on the corner where four tiles meet.
        assert!(b.len() > 1);
        let mut keys: Vec<_> = b.iter().map(|b| (b.tile, b.class as u8)).collect();
        keys.dedup();
        assert_eq!(keys.len(), b.len());
        let mut tiles: Vec<_> = b.iter().map(|b| b.tile).collect();
        tiles.dedup();
        assert!(tiles.len() > 1);
        for bk in &b {
            for &f in &bk.faces {
                let v = d.faces[f as usize].v;
                let mid = [
                    (v[0][0] + v[1][0] + v[2][0]) / 3.0,
                    (v[0][1] + v[1][1] + v[2][1]) / 3.0,
                ];
                assert_eq!(benilla_formats::world_to_tile(mid[0], mid[1]), bk.tile);
            }
        }
    }
}
