//! Terrain as the client's mover gathers it: four triangles a cell, and four walls around a chunk
//! flagged impassable (benilla-re `systems/terrain/collide.md`).

use crate::face::Tri;

/// How far up an impassable chunk's walls rise from the chunk's lowest point, in yards.
pub const FENCE_HEIGHT: f32 = 32000.0;

/// Vertices in a chunk: nine rows of nine outer and eight rows of eight inner, interleaved.
const CHUNK_VERTS: usize = 145;

/// A chunk's 145 vertices (17 to a row: outer `(r, c)` at `r * 17 + c`, inner at
/// `r * 17 + 9 + c`) and its hole mask, as `(cell * 4 + k, triangle)` with `cell = r * 8 + c`.
/// A hole bit `(r >> 1) * 4 + (c >> 1)` leaves its four cells out.
pub fn chunk_triangles(positions: &[[f32; 3]], holes: u16) -> Vec<(u32, Tri)> {
    if positions.len() < CHUNK_VERTS {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(256);
    for r in 0..8usize {
        for c in 0..8usize {
            if holes & (1 << ((r >> 1) * 4 + (c >> 1))) != 0 {
                continue;
            }
            let v = r * 17 + c;
            let centre = v + 9;
            let cell = (r * 8 + c) as u32 * 4;
            let tris = [
                [v + 17, centre, v],
                [centre, v + 1, v],
                [centre, v + 17, v + 18],
                [centre, v + 18, v + 1],
            ];
            for (k, t) in tris.iter().enumerate() {
                out.push((
                    cell + k as u32,
                    [positions[t[0]], positions[t[1]], positions[t[2]]],
                ));
            }
        }
    }
    out
}

/// The walls around an impassable chunk: eight triangles, two a side in the order y-min, y-max,
/// x-min, x-max, each facing away from the chunk.
pub fn fence_triangles(positions: &[[f32; 3]]) -> Vec<Tri> {
    if positions.len() < CHUNK_VERTS {
        return Vec::new();
    }
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for p in &positions[..CHUNK_VERTS] {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    let (w, d) = (hi[0] - lo[0], hi[1] - lo[1]);
    let sides = [
        ([lo[0], lo[1], lo[2]], [w, 0.0, 0.0]),
        ([hi[0], hi[1], lo[2]], [-w, 0.0, 0.0]),
        ([lo[0], hi[1], lo[2]], [0.0, -d, 0.0]),
        ([hi[0], lo[1], lo[2]], [0.0, d, 0.0]),
    ];
    let mut out = Vec::with_capacity(8);
    for (p, e) in sides {
        let pe = [p[0] + e[0], p[1] + e[1], p[2]];
        let peu = [pe[0], pe[1], p[2] + FENCE_HEIGHT];
        let pu = [p[0], p[1], p[2] + FENCE_HEIGHT];
        out.push([p, pe, peu]);
        out.push([p, peu, pu]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::face::normal;

    /// A level chunk: its north-west corner at (100, 200), rows stepping south (−X), columns
    /// stepping east (−Y), in the file's 17-a-row interleaved layout.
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
    fn a_whole_chunk_is_256_faces_all_facing_up() {
        let t = chunk_triangles(&flat_chunk(5.0), 0);
        assert_eq!(t.len(), 256);
        assert!(t.iter().all(|(_, tri)| normal(tri)[2] > 0.999));
    }

    #[test]
    fn the_first_cell_follows_the_reference_winding() {
        let p = flat_chunk(0.0);
        let t = chunk_triangles(&p, 0);
        assert_eq!(t[0], (0, [p[17], p[9], p[0]]));
        assert_eq!(t[1], (1, [p[9], p[1], p[0]]));
        assert_eq!(t[2], (2, [p[9], p[17], p[18]]));
        assert_eq!(t[3], (3, [p[9], p[18], p[1]]));
    }

    #[test]
    fn a_hole_bit_drops_its_two_by_two_cells() {
        // Bit 0: rows 0-1, columns 0-1.
        let t = chunk_triangles(&flat_chunk(0.0), 0b1);
        assert_eq!(t.len(), 256 - 16);
        assert!(t.iter().all(|(i, _)| {
            let cell = i / 4;
            !(cell / 8 < 2 && cell % 8 < 2)
        }));
        // Bit 15: rows 6-7, columns 6-7.
        let t = chunk_triangles(&flat_chunk(0.0), 1 << 15);
        assert_eq!(t.len(), 256 - 16);
        assert!(t.iter().all(|(i, _)| {
            let cell = i / 4;
            !(cell / 8 >= 6 && cell % 8 >= 6)
        }));
    }

    #[test]
    fn short_input_gives_nothing() {
        assert!(chunk_triangles(&[[0.0; 3]; 10], 0).is_empty());
        assert!(fence_triangles(&[[0.0; 3]; 10]).is_empty());
    }

    #[test]
    fn the_fence_is_four_walls_facing_out_from_the_lowest_point() {
        let mut p = flat_chunk(7.0);
        p[40][2] = 3.0;
        let f = fence_triangles(&p);
        assert_eq!(f.len(), 8);
        // y-min, y-max, x-min, x-max: each faces away from the chunk.
        let want = [
            [0.0, -1.0, 0.0],
            [0.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
        ];
        for (side, n) in want.iter().enumerate() {
            for k in 0..2 {
                let got = normal(&f[side * 2 + k]);
                for a in 0..3 {
                    assert!(
                        (got[a] - n[a]).abs() < 1e-4,
                        "side {side} facet {k}: {got:?}"
                    );
                }
            }
        }
        let (lo, hi) = f
            .iter()
            .flatten()
            .fold((f32::MAX, f32::MIN), |(lo, hi), v| {
                (lo.min(v[2]), hi.max(v[2]))
            });
        assert_eq!(lo, 3.0);
        assert_eq!(hi, 3.0 + 32000.0);
    }

    #[test]
    fn each_wall_stands_on_its_own_edge_of_the_chunk() {
        let p = flat_chunk(0.0);
        let f = fence_triangles(&p);
        let s = 33.333_332_f32;
        // y-min is the east edge (y = 200 − size), x-max the north edge (x = 100).
        assert!(f[0].iter().all(|v| (v[1] - (200.0 - s)).abs() < 1e-3));
        assert!(f[2].iter().all(|v| (v[1] - 200.0).abs() < 1e-3));
        assert!(f[4].iter().all(|v| (v[0] - (100.0 - s)).abs() < 1e-3));
        assert!(f[6].iter().all(|v| (v[0] - 100.0).abs() < 1e-3));
    }
}
