//! A prop's collision hull: the coarse solid in an M2's header.
//!
//! That the mover takes a prop's faces from this hull is benilla-re's reading of the client and
//! is not confirmed, so every face from here is marked inferred by the caller.
//!
//! A model of today's client is read too, for a map taken from that client's files
//! ([`crate::today`]): the same hull, in a header laid out a little differently.

use anyhow::{bail, ensure};

use crate::face::Tri;

/// The archive name of a model as a placement writes it (`.mdx`, `.mdl` or `.m2`, any case):
/// lowercased with `.m2`, by benilla's own rule.
pub fn m2_path(raw: &str) -> String {
    benilla_formats::m2_file_name(raw).unwrap_or_else(|| raw.to_ascii_lowercase())
}

/// Whether a model draws anything. A hull under a model that draws nothing is an air wall.
#[derive(Clone, Debug, PartialEq)]
pub enum Drawn {
    Yes,
    /// The model has no skin profile, or one with no triangle in it.
    No,
    /// The drawn part could not be read, and why. Such a model counts as drawn, so that nothing
    /// is called an air wall on the strength of a parse error; the load statistics name it.
    Unread(String),
}

/// A model's collision hull in the model's own space.
#[derive(Clone, Debug, PartialEq)]
pub struct Hull {
    pub tris: Vec<Tri>,
    pub drawn: Drawn,
}

/// How many skin profiles a 1.12 model's header names (`+0x4c`). benilla reports a model with
/// none as an error like any other, and a model with none simply draws nothing.
fn skin_profiles(bytes: &[u8]) -> Option<u32> {
    let b = bytes.get(0x4c..0x50)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The first header version without the three arrays 1.12's has ahead of the hull (the playable
/// animation lookup, the views and the texture flipbooks): the hull moves from `+0xec` to `+0xd8`.
const VERSION_OF_TODAYS_HEADER: u32 = 264;

fn u32_at(bytes: &[u8], at: usize) -> anyhow::Result<u32> {
    let Some(b) = bytes.get(at..at + 4) else {
        bail!("the model ends before byte {at}");
    };
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The body of a model that today's client wraps in an `MD21` chunk; any other bytes as they are.
fn body(bytes: &[u8]) -> anyhow::Result<&[u8]> {
    if bytes.get(0..4) != Some(b"MD21") {
        return Ok(bytes);
    }
    let size = u32_at(bytes, 4)? as usize;
    bytes
        .get(8..8 + size)
        .ok_or_else(|| anyhow::anyhow!("the model's MD21 chunk runs past the end of the file"))
}

/// The hull of a body of version [`VERSION_OF_TODAYS_HEADER`] or later. Its skin profiles are in
/// files of their own, so it counts as drawn when its header names one.
fn hull_of_today(body: &[u8]) -> anyhow::Result<Option<Hull>> {
    let (n_indices, indices) = (u32_at(body, 0xd8)? as usize, u32_at(body, 0xdc)? as usize);
    let (n_corners, corners) = (u32_at(body, 0xe0)? as usize, u32_at(body, 0xe4)? as usize);
    if n_indices < 3 || n_corners == 0 {
        return Ok(None);
    }
    ensure!(
        indices + n_indices * 2 <= body.len() && corners + n_corners * 12 <= body.len(),
        "the model's hull lies outside it"
    );
    let f32_at =
        |at: usize| f32::from_le_bytes([body[at], body[at + 1], body[at + 2], body[at + 3]]);
    let corner = |i: usize| -> anyhow::Result<[f32; 3]> {
        let index = u16::from_le_bytes([body[indices + i * 2], body[indices + i * 2 + 1]]) as usize;
        ensure!(
            index < n_corners,
            "the model's hull names corner {index} of {n_corners}"
        );
        let at = corners + index * 12;
        Ok([f32_at(at), f32_at(at + 4), f32_at(at + 8)])
    };
    let tris = (0..n_indices / 3)
        .map(|t| Ok([corner(t * 3)?, corner(t * 3 + 1)?, corner(t * 3 + 2)?]))
        .collect::<anyhow::Result<Vec<Tri>>>()?;
    let drawn = if u32_at(body, 0x44)? == 0 {
        Drawn::No
    } else {
        Drawn::Yes
    };
    Ok(Some(Hull { tris, drawn }))
}

/// The hull of a model file, or `None` when the model has none and so collides with nothing.
pub fn m2_hull(bytes: &[u8]) -> anyhow::Result<Option<Hull>> {
    let bytes = body(bytes)?;
    if bytes.get(0..4) == Some(b"MD20") && u32_at(bytes, 4)? >= VERSION_OF_TODAYS_HEADER {
        return hull_of_today(bytes);
    }
    let mesh = benilla_formats::parse_m2_collision_hull(bytes)?;
    if mesh.is_empty() {
        return Ok(None);
    }
    let corner = |i: u32| mesh.positions.get(i as usize).copied();
    let tris: Vec<Tri> = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter_map(|i| Some([corner(i[0])?, corner(i[1])?, corner(i[2])?]))
        .collect();
    if tris.is_empty() {
        return Ok(None);
    }
    let drawn = if skin_profiles(bytes) == Some(0) {
        Drawn::No
    } else {
        match benilla_formats::parse_m2_render_submeshes(bytes, "", &[]) {
            Ok(submeshes) if submeshes.iter().any(|s| !s.indices.is_empty()) => Drawn::Yes,
            Ok(_) => Drawn::No,
            Err(e) => Drawn::Unread(format!("{e:#}")),
        }
    };
    Ok(Some(Hull { tris, drawn }))
}

/// Model files made by hand, for tests here and in the map assembly.
#[cfg(test)]
pub(crate) mod testkit {
    const HEADER_LEN: usize = 284;
    const OFS_VERTICES: usize = 68;
    const OFS_VIEWS: usize = 76;
    const OFS_HULL_TRIANGLES: usize = 236;
    const OFS_HULL_VERTICES: usize = 244;

    /// The hull every model here has: one triangle.
    pub(crate) const HULL: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];

    fn set_arr(b: &mut [u8], at: usize, count: u32, offset: usize) {
        b[at..at + 4].copy_from_slice(&count.to_le_bytes());
        b[at + 4..at + 8].copy_from_slice(&(offset as u32).to_le_bytes());
    }

    fn u16s(b: &mut Vec<u8>, values: &[u16]) -> usize {
        let at = b.len();
        b.extend(values.iter().flat_map(|v| v.to_le_bytes()));
        at
    }

    /// A 1.12 model with a hull and no skin profile at all: it collides and draws nothing.
    pub(crate) fn hull_only() -> Vec<u8> {
        let mut b = vec![0u8; HEADER_LEN];
        b[0..4].copy_from_slice(b"MD20");
        b[4..8].copy_from_slice(&256u32.to_le_bytes());
        let corners = b.len();
        b.extend(HULL.iter().flatten().flat_map(|c| c.to_le_bytes()));
        set_arr(&mut b, OFS_HULL_VERTICES, 3, corners);
        let triangles = u16s(&mut b, &[0, 1, 2]);
        set_arr(&mut b, OFS_HULL_TRIANGLES, 3, triangles);
        b
    }

    /// [`hull_only`] with one skin profile of `batches` batches over one three-cornered section.
    fn with_a_skin(batches: u32) -> Vec<u8> {
        let mut b = hull_only();
        let vertices = b.len();
        for corner in HULL {
            let mut v = [0u8; 48];
            for (k, c) in corner.iter().enumerate() {
                v[4 * k..4 * k + 4].copy_from_slice(&c.to_le_bytes());
            }
            b.extend(v);
        }
        set_arr(&mut b, OFS_VERTICES, 3, vertices);
        let view = b.len();
        b.extend([0u8; 44]);
        set_arr(&mut b, OFS_VIEWS, 1, view);
        let indices = u16s(&mut b, &[0, 1, 2]);
        let triangles = u16s(&mut b, &[0, 1, 2]);
        let sections = b.len();
        let mut section = [0u8; 32];
        section[10..12].copy_from_slice(&3u16.to_le_bytes()); // triangle count
        b.extend(section);
        let batch_at = b.len();
        let mut batch = [0u8; 24];
        batch[8..10].copy_from_slice(&u16::MAX.to_le_bytes()); // no colour track
        batch[0x0e..0x10].copy_from_slice(&1u16.to_le_bytes()); // one texture
        b.extend(batch);
        set_arr(&mut b, view, 3, indices);
        set_arr(&mut b, view + 8, 3, triangles);
        set_arr(&mut b, view + 24, 1, sections);
        set_arr(&mut b, view + 32, batches, batch_at);
        b
    }

    /// A model with a hull that draws one triangle.
    pub(crate) fn hull_and_a_drawn_triangle() -> Vec<u8> {
        with_a_skin(1)
    }

    /// A model with a hull whose skin profile has nothing in it to draw.
    pub(crate) fn hull_and_an_empty_skin() -> Vec<u8> {
        with_a_skin(0)
    }

    /// A model as today's client keeps it: an `MD21` chunk around a body of version 272, whose
    /// header has the hull at `+0xd8`, with `skins` skin profiles named (their triangles are in
    /// files of their own).
    pub(crate) fn of_today(skins: u32) -> Vec<u8> {
        let mut body = vec![0u8; 0x130];
        body[0..4].copy_from_slice(b"MD20");
        body[4..8].copy_from_slice(&272u32.to_le_bytes());
        body[0x44..0x48].copy_from_slice(&skins.to_le_bytes());
        let corners = body.len();
        body.extend(HULL.iter().flatten().flat_map(|c| c.to_le_bytes()));
        set_arr(&mut body, 0xe0, 3, corners);
        let triangles = u16s(&mut body, &[0, 1, 2]);
        set_arr(&mut body, 0xd8, 3, triangles);
        let mut b = b"MD21".to_vec();
        b.extend((body.len() as u32).to_le_bytes());
        b.extend(body);
        // A chunk after the body, as the files have.
        b.extend(b"SFID");
        b.extend(4u32.to_le_bytes());
        b.extend(7u32.to_le_bytes());
        b
    }

    /// A model with a hull whose skin profile lies past the end of the file.
    pub(crate) fn hull_and_an_unreadable_skin() -> Vec<u8> {
        let mut b = hull_only();
        let past = b.len() + 1000;
        set_arr(&mut b, OFS_VIEWS, 1, past);
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mdx_names_become_m2() {
        assert_eq!(
            m2_path("World\\Azeroth\\Elwynn\\Tree01.MDX"),
            "world\\azeroth\\elwynn\\tree01.m2"
        );
        assert_eq!(m2_path("a\\b.mdl"), "a\\b.m2");
        assert_eq!(m2_path("a\\b.m2"), "a\\b.m2");
    }

    fn hull_of(bytes: &[u8]) -> Hull {
        let hull = m2_hull(bytes).unwrap().expect("the model has a hull");
        assert_eq!(hull.tris, vec![testkit::HULL]);
        hull
    }

    #[test]
    fn a_hull_under_a_model_with_no_skin_draws_nothing() {
        assert_eq!(hull_of(&testkit::hull_only()).drawn, Drawn::No);
    }

    #[test]
    fn a_hull_under_a_skin_with_nothing_in_it_draws_nothing() {
        assert_eq!(hull_of(&testkit::hull_and_an_empty_skin()).drawn, Drawn::No);
    }

    #[test]
    fn a_hull_under_a_drawn_triangle_is_drawn() {
        assert_eq!(
            hull_of(&testkit::hull_and_a_drawn_triangle()).drawn,
            Drawn::Yes
        );
    }

    #[test]
    fn a_skin_that_cannot_be_read_is_not_taken_for_an_air_wall() {
        let drawn = hull_of(&testkit::hull_and_an_unreadable_skin()).drawn;
        assert!(
            matches!(&drawn, Drawn::Unread(why) if !why.is_empty()),
            "{drawn:?}"
        );
    }

    #[test]
    fn a_model_of_todays_client_gives_its_hull() {
        assert_eq!(hull_of(&testkit::of_today(1)).drawn, Drawn::Yes);
        // With no skin profile named it draws nothing, as in 1.12.
        assert_eq!(hull_of(&testkit::of_today(0)).drawn, Drawn::No);
    }

    #[test]
    fn a_model_of_todays_client_with_no_hull_has_none() {
        let mut bytes = testkit::of_today(1);
        // The triangle count, in the body eight bytes in.
        bytes[8 + 0xd8..8 + 0xdc].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(m2_hull(&bytes).unwrap(), None);
    }

    #[test]
    fn a_model_of_todays_client_whose_hull_lies_outside_it_is_an_error() {
        let mut bytes = testkit::of_today(1);
        bytes[8 + 0xdc..8 + 0xe0].copy_from_slice(&0x00ff_ffffu32.to_le_bytes());
        assert!(m2_hull(&bytes).is_err());
        let mut bytes = testkit::of_today(1);
        // A corner numbered past the corners there are.
        let at = bytes.len() - 12 - 6;
        bytes[at..at + 2].copy_from_slice(&9u16.to_le_bytes());
        assert!(m2_hull(&bytes).is_err());
        assert!(m2_hull(&testkit::of_today(1)[..0x60]).is_err());
    }

    #[test]
    fn bytes_that_are_no_model_are_an_error() {
        assert!(m2_hull(&[0u8; 16]).is_err());
        assert!(m2_hull(&[]).is_err());
    }
}
