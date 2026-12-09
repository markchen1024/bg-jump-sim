//! How the overlay looks: which faces are drawn, and in what colour.
//!
//! Colours are sRGB values in 0..1, the numbers benilla's world pass works in.

use bevy::prelude::Resource;

use bgjs_collision::{normal, Confidence, Face, FaceClass};

/// What a face's colour tells.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ColorMode {
    /// Its class: ground, visible, air wall, fence.
    Class,
    /// Whether it can be stood on.
    Slope,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Opacity {
    Light,
    Medium,
    /// Opaque, with the world itself not drawn: the collision faces alone.
    Solid,
}

impl Opacity {
    pub fn alpha(self) -> f32 {
        match self {
            Opacity::Light => 0.35,
            Opacity::Medium => 0.6,
            Opacity::Solid => 1.0,
        }
    }
}

#[derive(Resource, Clone, PartialEq, Debug)]
pub struct OverlayStyle {
    pub on: bool,
    /// Whether each class is drawn, by [`FaceClass`] discriminant.
    pub show: [bool; 4],
    pub mode: ColorMode,
    pub opacity: Opacity,
    /// The steepest slope shown as walkable, in degrees from level. The client's is 50.
    pub slope_limit_deg: f32,
    /// Draw only what stops a character without being seen: air walls and fences.
    pub only_invisible: bool,
    /// Dim every face whose rule is verified, leaving the inferred ones standing out.
    pub highlight_inferred: bool,
}

impl Default for OverlayStyle {
    fn default() -> Self {
        Self {
            on: true,
            show: [true; 4],
            mode: ColorMode::Class,
            opacity: Opacity::Light,
            slope_limit_deg: 50.0,
            only_invisible: false,
            highlight_inferred: false,
        }
    }
}

/// The slope limit's range in degrees.
pub const SLOPE_LIMIT_RANGE: (f32, f32) = (1.0, 89.0);

impl OverlayStyle {
    /// A style from a line like `mode=slope,opacity=solid,only_invisible=1,inferred=1,slope=45,
    /// hide=ground+fence,off`. What it does not name keeps its default, and what it names
    /// wrongly is ignored.
    pub fn from_spec(spec: &str) -> OverlayStyle {
        let mut s = OverlayStyle::default();
        for item in spec.split(',').map(str::trim) {
            let (key, value) = item.split_once('=').unwrap_or((item, ""));
            let (key, value) = (key.trim(), value.trim());
            let flag = value == "1";
            match key {
                "off" => s.on = false,
                "mode" => match value {
                    "class" => s.mode = ColorMode::Class,
                    "slope" => s.mode = ColorMode::Slope,
                    _ => {}
                },
                "opacity" => match value {
                    "light" => s.opacity = Opacity::Light,
                    "medium" => s.opacity = Opacity::Medium,
                    "solid" => s.opacity = Opacity::Solid,
                    _ => {}
                },
                "only_invisible" => s.only_invisible = flag,
                "inferred" => s.highlight_inferred = flag,
                "slope" => {
                    if let Ok(deg) = value.parse::<f32>() {
                        if deg.is_finite() {
                            s.slope_limit_deg = deg.clamp(SLOPE_LIMIT_RANGE.0, SLOPE_LIMIT_RANGE.1);
                        }
                    }
                }
                "hide" => {
                    for class in value.split('+') {
                        let i = match class.trim() {
                            "ground" => FaceClass::Ground,
                            "visible" => FaceClass::Visible,
                            "invisible" => FaceClass::Invisible,
                            "fence" => FaceClass::Fence,
                            _ => continue,
                        };
                        s.show[i as usize] = false;
                    }
                }
                _ => {}
            }
        }
        s
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SlopeKind {
    /// A character stands on it.
    Walkable,
    /// It faces up and is too steep to stand on; a wall counts.
    Steep,
    /// It faces down.
    Under,
}

/// What a face is to stand on, from its normal's `z` and the limit's cosine. The limit itself
/// is too steep, as in the client.
pub fn slope_kind(normal_z: f32, cos_limit: f32) -> SlopeKind {
    if normal_z > cos_limit {
        SlopeKind::Walkable
    } else if normal_z >= 0.0 {
        SlopeKind::Steep
    } else {
        SlopeKind::Under
    }
}

pub const GROUND_RGB: [f32; 3] = [0.35, 0.75, 0.35];
pub const VISIBLE_RGB: [f32; 3] = [0.30, 0.55, 0.95];
pub const INVISIBLE_RGB: [f32; 3] = [1.00, 0.20, 0.85];
pub const FENCE_RGB: [f32; 3] = [1.00, 0.85, 0.10];
pub const WALKABLE_RGB: [f32; 3] = [0.30, 0.80, 0.35];
pub const STEEP_RGB: [f32; 3] = [0.95, 0.35, 0.25];
pub const UNDER_RGB: [f32; 3] = [0.55, 0.55, 0.70];

/// How much the verified faces keep of their colour while the inferred are highlighted.
const DIMMED: f32 = 0.35;

/// How much more opaque the faces nobody sees in the game are drawn.
const UNSEEN_ALPHA_BONUS: f32 = 0.15;

/// The overlay's own lighting, by a face's normal: enough to tell planes apart, and the same on
/// both sides of a face.
pub fn shade(normal: [f32; 3]) -> f32 {
    // A fixed light from above and a little to the north-west: normalize(0.3, 0.5, 0.8).
    const LIGHT: [f32; 3] = [0.303_045_8, 0.505_076_3, 0.808_122_04];
    let d = normal[0] * LIGHT[0] + normal[1] * LIGHT[1] + normal[2] * LIGHT[2];
    0.55 + 0.45 * d.abs().min(1.0)
}

/// Whether the style draws this face at all.
pub fn face_shown(face: &Face, style: &OverlayStyle) -> bool {
    let unseen = matches!(face.class, FaceClass::Invisible | FaceClass::Fence);
    style.on && style.show[face.class as usize] && (unseen || !style.only_invisible)
}

/// The colour a face is drawn in, shaded by its normal, or `None` when it is not drawn.
pub fn face_rgba(face: &Face, style: &OverlayStyle) -> Option<[f32; 4]> {
    if !face_shown(face, style) {
        return None;
    }
    let n = normal(&face.v);
    let base = match style.mode {
        ColorMode::Class => match face.class {
            FaceClass::Ground => GROUND_RGB,
            FaceClass::Visible => VISIBLE_RGB,
            FaceClass::Invisible => INVISIBLE_RGB,
            FaceClass::Fence => FENCE_RGB,
        },
        ColorMode::Slope => match slope_kind(n[2], style.slope_limit_deg.to_radians().cos()) {
            SlopeKind::Walkable => WALKABLE_RGB,
            SlopeKind::Steep => STEEP_RGB,
            SlopeKind::Under => UNDER_RGB,
        },
    };
    let dim = if style.highlight_inferred && face.confidence == Confidence::Verified {
        DIMMED
    } else {
        1.0
    };
    let k = shade(n) * dim;
    let unseen = matches!(face.class, FaceClass::Invisible | FaceClass::Fence);
    let alpha = if unseen {
        (style.opacity.alpha() + UNSEEN_ALPHA_BONUS).min(1.0)
    } else {
        style.opacity.alpha()
    };
    Some([base[0] * k, base[1] * k, base[2] * k, alpha])
}

#[cfg(test)]
mod tests {
    use super::*;
    use bgjs_collision::{normal, CollisionSet, Confidence};

    fn first(d: &CollisionSet, class: FaceClass, confidence: Confidence) -> &Face {
        d.faces
            .iter()
            .find(|f| f.class == class && f.confidence == confidence)
            .unwrap()
    }

    /// The demo's slope face tilted `degrees` from level.
    fn ramp(d: &CollisionSet, degrees: f32) -> &Face {
        let cos = degrees.to_radians().cos();
        d.faces
            .iter()
            .find(|f| (normal(&f.v)[2] - cos).abs() < 1e-3)
            .unwrap()
    }

    #[test]
    fn a_hidden_class_is_not_drawn() {
        let d = CollisionSet::demo();
        let ground = first(&d, FaceClass::Ground, Confidence::Verified);
        let mut s = OverlayStyle::default();
        assert!(face_rgba(ground, &s).is_some());
        s.show[FaceClass::Ground as usize] = false;
        assert!(face_rgba(ground, &s).is_none());
        s = OverlayStyle {
            only_invisible: true,
            ..Default::default()
        };
        assert!(face_rgba(ground, &s).is_none());
        let air = first(&d, FaceClass::Invisible, Confidence::Verified);
        let fence = first(&d, FaceClass::Fence, Confidence::Verified);
        assert!(face_rgba(air, &s).is_some() && face_rgba(fence, &s).is_some());
        s = OverlayStyle {
            on: false,
            ..Default::default()
        };
        assert!(face_rgba(ground, &s).is_none());
    }

    #[test]
    fn slope_kinds_split_strictly_at_the_limit() {
        let c = 50f32.to_radians().cos();
        assert_eq!(slope_kind(c, c), SlopeKind::Steep);
        assert_eq!(slope_kind(c + 1e-6, c), SlopeKind::Walkable);
        assert_eq!(slope_kind(0.0, c), SlopeKind::Steep);
        assert_eq!(slope_kind(-0.2, c), SlopeKind::Under);
    }

    #[test]
    fn the_demo_ramps_take_the_colours_of_their_slopes() {
        let d = CollisionSet::demo();
        let mut s = OverlayStyle {
            mode: ColorMode::Slope,
            ..Default::default()
        };
        let gentle = face_rgba(ramp(&d, 30.0), &s).unwrap();
        let steep = face_rgba(ramp(&d, 60.0), &s).unwrap();
        assert!(gentle[1] > gentle[0], "30° reads as walkable: {gentle:?}");
        assert!(steep[0] > steep[1], "60° reads as too steep: {steep:?}");
        // With the limit under 30°, that ramp is too steep as well.
        s.slope_limit_deg = 25.0;
        let gentle = face_rgba(ramp(&d, 30.0), &s).unwrap();
        assert!(gentle[0] > gentle[1]);
    }

    #[test]
    fn opacity_sets_alpha_and_air_walls_get_a_little_more() {
        let d = CollisionSet::demo();
        let ground = first(&d, FaceClass::Ground, Confidence::Verified);
        let air = first(&d, FaceClass::Invisible, Confidence::Verified);
        let mut s = OverlayStyle::default();
        assert_eq!(s.opacity, Opacity::Light);
        assert!((face_rgba(ground, &s).unwrap()[3] - 0.35).abs() < 1e-6);
        assert!((face_rgba(air, &s).unwrap()[3] - 0.50).abs() < 1e-6);
        s.opacity = Opacity::Solid;
        assert_eq!(face_rgba(ground, &s).unwrap()[3], 1.0);
        assert_eq!(face_rgba(air, &s).unwrap()[3], 1.0);
    }

    #[test]
    fn highlighting_inferred_dims_the_verified() {
        let d = CollisionSet::demo();
        let sure = first(&d, FaceClass::Visible, Confidence::Verified);
        let guess = first(&d, FaceClass::Visible, Confidence::Inferred);
        let plain = OverlayStyle::default();
        let lit = OverlayStyle {
            highlight_inferred: true,
            ..Default::default()
        };
        let (a, b) = (
            face_rgba(sure, &plain).unwrap(),
            face_rgba(sure, &lit).unwrap(),
        );
        for k in 0..3 {
            assert!((b[k] - a[k] * 0.35).abs() < 1e-6);
        }
        assert_eq!(b[3], a[3]);
        assert_eq!(face_rgba(guess, &plain), face_rgba(guess, &lit));
    }

    #[test]
    fn a_level_face_is_lit_more_than_a_wall_and_never_dark() {
        let (up, side) = (shade([0.0, 0.0, 1.0]), shade([1.0, 0.0, 0.0]));
        assert!(up > side);
        assert!((0.55..=1.0).contains(&up) && (0.55..=1.0).contains(&side));
        // Either side of a face is lit alike.
        assert_eq!(shade([0.0, 0.0, -1.0]), up);
    }

    #[test]
    fn the_spec_string_sets_what_it_names_and_ignores_the_rest() {
        let s = OverlayStyle::from_spec(
            "mode=slope, opacity=solid, slope=45, hide=ground+fence, banana=1",
        );
        assert_eq!(
            (s.mode, s.opacity, s.slope_limit_deg),
            (ColorMode::Slope, Opacity::Solid, 45.0)
        );
        assert_eq!(s.show, [false, true, true, false]);
        assert!(s.on && !s.only_invisible && !s.highlight_inferred);

        let s = OverlayStyle::from_spec("only_invisible=1,inferred=1,off,slope=500,opacity=medium");
        assert!(s.only_invisible && s.highlight_inferred && !s.on);
        assert_eq!((s.slope_limit_deg, s.opacity), (89.0, Opacity::Medium));

        assert_eq!(OverlayStyle::from_spec(""), OverlayStyle::default());
    }
}
