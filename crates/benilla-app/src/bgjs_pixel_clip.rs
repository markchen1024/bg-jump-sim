//! bg-jump-sim's, not benilla's (see FORK.md): the switch of the players' pixel clip, and
//! whether the player's body is held by it now. The rule is in `player/mover.rs`, marked there:
//! a body let go in the air comes to rest on a steep face. It is a guess that fits players'
//! recordings and is measured in no client, so it is off unless the program that runs the game
//! turns it on, and that program says so on the screen.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

/// The rule's limit as the bits of an `f32`; no bits set is off.
static LIMIT_COS: AtomicU32 = AtomicU32::new(0);
static HELD: AtomicBool = AtomicBool::new(false);

/// Turns the pixel clip on, with the cosine of the steepest slope it rests a body on, or off.
pub fn set(limit_cos: Option<f32>) {
    let bits = limit_cos.filter(|c| *c > 0.0).map_or(0, f32::to_bits);
    LIMIT_COS.store(bits, Relaxed);
}

/// The rule's limit while it is on.
pub fn limit_cos() -> Option<f32> {
    let bits = LIMIT_COS.load(Relaxed);
    (bits != 0).then(|| f32::from_bits(bits))
}

/// Whether the player's body is at rest on a steep face by the pixel clip.
pub fn held() -> bool {
    HELD.load(Relaxed)
}

pub(crate) fn note_held(now: bool) {
    HELD.store(now, Relaxed);
}
