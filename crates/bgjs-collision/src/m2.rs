//! A prop's collision hull: the coarse solid in an M2's header.
//!
//! That the mover takes a prop's faces from this hull is benilla-re's reading of the client and
//! is not confirmed, so every face from here is marked inferred by the caller.

use crate::face::Tri;

/// The archive name of a model as a placement writes it (`.mdx`, `.mdl` or `.m2`, any case):
/// lowercased with `.m2`, by benilla's own rule.
pub fn m2_path(raw: &str) -> String {
    benilla_formats::m2_file_name(raw).unwrap_or_else(|| raw.to_ascii_lowercase())
}

/// A model's collision hull in the model's own space.
#[derive(Clone, Debug, PartialEq)]
pub struct Hull {
    pub tris: Vec<Tri>,
    /// Whether the model draws anything. A hull under a model that draws nothing is an air
    /// wall. A model whose drawn part cannot be read counts as drawn, so that nothing is called
    /// an air wall on the strength of a parse error.
    pub has_render_geometry: bool,
}

/// The hull of a model file, or `None` when the model has none and so collides with nothing.
pub fn m2_hull(bytes: &[u8]) -> anyhow::Result<Option<Hull>> {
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
    let has_render_geometry = match benilla_formats::parse_m2_render_submeshes(bytes, "", &[]) {
        Ok(submeshes) => submeshes.iter().any(|s| !s.indices.is_empty()),
        Err(_) => true,
    };
    Ok(Some(Hull {
        tris,
        has_render_geometry,
    }))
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

    #[test]
    fn bytes_that_are_no_model_are_an_error() {
        assert!(m2_hull(&[0u8; 16]).is_err());
        assert!(m2_hull(&[]).is_err());
    }
}
