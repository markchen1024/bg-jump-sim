//! bg-jump-sim's movement: how a character walks, jumps, falls and is stopped by the world.
//!
//! The rules are benilla's own player mover (`benilla-app/src/player/` at commit 913e527), lifted
//! out of the client it is tied into and cut down to a body on foot. benilla wrote them from the
//! 1.12.1 client's numbers and laws over a kinematic controller; where it departs from the client
//! its own comments say so, and they are kept. Nothing here draws.

pub mod body;
pub mod consts;
pub mod drive;
pub mod mover;
pub mod route;
pub mod world;

#[cfg(any(test, feature = "testkit"))]
pub mod testkit;

pub use body::{Body, Intent, Outcome, Rules};
pub use drive::{intent, pilot_step, turned, Controls, Pilot, Speeds};
pub use mover::{body_shape, fall_step, step};
pub use route::{fly, Flown, Leg, Route};
pub use world::{colliders, exclude_engine_colliders, meshes, spawn_colliders, SetCollider};
