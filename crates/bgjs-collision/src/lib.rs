//! bg-jump-sim's collision data: the faces the 1.12.1 client's mover tests a character against,
//! gathered from a map's own files by the rules benilla-re records, in WoW world yards (+X north,
//! +Y west, +Z up). Nothing here draws.

pub mod face;
pub mod terrain;

pub use face::{
    normal, slope_degrees, walkable, Confidence, Face, FaceClass, Source, SourceKind, Tri,
    WALKABLE_COS,
};

pub mod bsp;
pub mod wmo;

pub mod m2;
pub mod map;
pub mod set;
pub mod today;

pub use map::{map_dir, place, Scope, WHOLE_MAP_TILE_LIMIT};
pub use set::{CollisionSet, LoadStats, Part};
