//! bg-jump-sim: benilla's world viewer, composed here from the engine's public pieces, with the
//! collision faces of the 1.12.1 client drawn over the world.

pub mod addon;
pub mod app;
pub mod camera;
pub mod character;
pub mod hud;
pub mod ingame;
pub mod jumps;
pub mod keys;
pub mod load;
pub mod markers;
pub mod master;
pub mod overlay;
pub mod pick;
pub mod pointing;
pub mod style;
pub mod text;

pub use app::run;
