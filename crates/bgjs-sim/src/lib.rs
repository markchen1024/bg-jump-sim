//! bg-jump-sim: benilla's world viewer, composed here from the engine's public pieces, with the
//! collision faces of the 1.12.1 client drawn over the world.

pub mod app;
pub mod camera;
pub mod load;

pub use app::run;
