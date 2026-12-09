//! A collision face and what is known about it.

/// Three corners in WoW world yards (+X north, +Y west, +Z up), wound as the file winds them.
pub type Tri = [[f32; 3]; 3];

/// What a face is to someone looking at the world. The discriminant indexes per-class arrays.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum FaceClass {
    /// Terrain.
    Ground = 0,
    /// A surface that is also drawn: a building face with a material, a prop that has a model.
    Visible = 1,
    /// A surface that collides and is not drawn: the air wall.
    Invisible = 2,
    /// The wall the client raises around a terrain chunk flagged impassable.
    Fence = 3,
}

impl FaceClass {
    pub const ALL: [FaceClass; 4] = [
        FaceClass::Ground,
        FaceClass::Visible,
        FaceClass::Invisible,
        FaceClass::Fence,
    ];
}

/// How sure the rule that produced a face is, in benilla-re's own terms.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Confidence {
    /// The rule is read off the client's code.
    Verified,
    /// The rule is benilla-re's best reading and is not confirmed.
    Inferred,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SourceKind {
    Terrain,
    Fence,
    WmoGroup,
    WmoDoodad,
    MapDoodad,
}

/// Where a face came from. Many faces share one source.
#[derive(Clone, PartialEq, Debug)]
pub struct Source {
    pub kind: SourceKind,
    /// The model's path; empty for terrain and fences.
    pub model: String,
    /// The placement's unique id (a building's props carry the building's); 0 for terrain.
    pub unique_id: u32,
    /// The ADT tile that placed it.
    pub tile: (u32, u32),
    /// Terrain and fence: `index_y * 16 + index_x`. Building group: the group number. A
    /// building's prop: its index in the building's prop list. A map prop: 0.
    pub part: u32,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Face {
    pub v: Tri,
    pub class: FaceClass,
    pub confidence: Confidence,
    /// Index into the set's sources.
    pub source: u32,
    /// The face's number within its source.
    pub index: u32,
}

/// The cosine of the steepest slope a character stands on, 50°. Standing needs a normal whose
/// `z` is strictly greater.
pub const WALKABLE_COS: f32 = 0.642_787_6;

/// The unit normal of a face by its winding, or zero for a face with no area.
pub fn normal(v: &Tri) -> [f32; 3] {
    let a = [v[1][0] - v[0][0], v[1][1] - v[0][1], v[1][2] - v[0][2]];
    let b = [v[2][0] - v[0][0], v[2][1] - v[0][1], v[2][2] - v[0][2]];
    let n = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if len > 0.0 && len.is_finite() {
        [n[0] / len, n[1] / len, n[2] / len]
    } else {
        [0.0, 0.0, 0.0]
    }
}

/// Whether a face with this normal `z` can be stood on, for a limit given as a cosine.
pub fn walkable(normal_z: f32, cos_limit: f32) -> bool {
    normal_z > cos_limit
}

/// The face's tilt from level in degrees: 0 is flat ground, 90 a wall, more an underside.
pub fn slope_degrees(normal_z: f32) -> f32 {
    normal_z.clamp(-1.0, 1.0).acos().to_degrees()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walkable_is_strict_at_fifty_degrees() {
        assert!(!walkable(WALKABLE_COS, WALKABLE_COS));
        assert!(walkable(WALKABLE_COS + 1e-6, WALKABLE_COS));
        assert!((slope_degrees(1.0)).abs() < 1e-3 && (slope_degrees(0.0) - 90.0).abs() < 1e-3);
    }

    #[test]
    fn a_degenerate_face_has_no_normal() {
        let line: Tri = [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [2.0, 2.0, 2.0]];
        assert_eq!(normal(&line), [0.0, 0.0, 0.0]);
    }
}
