//! The right-click on a battlemaster, made for the helper addon: a 1.12 addon can select a unit
//! by name and has no call that right-clicks one, and a battlemaster opens its list of
//! battlegrounds to a right-click alone. The addon selects the battlemaster, and the launcher,
//! which can interact with a unit, right-clicks a battlemaster that becomes the selection.
//!
//! A selection the player makes with the mouse is the player's own, and is left alone.

/// A battlemaster's bit in a unit's NPC flags on a 1.12 server (`UNIT_NPC_FLAG_BATTLEMASTER`,
/// vmangos `UnitDefines.h`).
pub const BATTLEMASTER: u32 = 0x800;

/// Seconds after a mouse button last went down or came up in which a new selection is the
/// player's own. A button held all the while, to turn the camera, makes no selection.
pub const OWN_CLICK: f32 = 1.0;

/// What the character had selected a frame ago, and how long ago a mouse button last moved.
pub struct Selected {
    was: Option<u64>,
    since_mouse: f32,
}

impl Default for Selected {
    fn default() -> Self {
        Self {
            was: None,
            since_mouse: f32::INFINITY,
        }
    }
}

impl Selected {
    /// One frame of `dt` seconds: `mouse` is whether a mouse button went down or came up in it,
    /// `target` the unit the character has selected, and `npc_flags` a unit's NPC flags once
    /// the server has sent the unit. Returns the battlemaster to right-click, if one has just
    /// become the selection.
    pub fn step(
        &mut self,
        dt: f32,
        mouse: bool,
        target: Option<u64>,
        npc_flags: impl Fn(u64) -> Option<u32>,
    ) -> Option<u64> {
        if mouse {
            self.since_mouse = 0.0;
        } else {
            self.since_mouse += dt;
        }
        let Some(guid) = target else {
            self.was = None;
            return None;
        };
        if self.was == Some(guid) {
            return None;
        }
        // A unit the server has not sent yet is looked at again in the next frame.
        let flags = npc_flags(guid)?;
        self.was = Some(guid);
        (flags & BATTLEMASTER != 0 && self.since_mouse >= OWN_CLICK).then_some(guid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MASTER: u64 = 7;
    const GUARD: u64 = 8;

    /// The NPC flags of the two units of these tests: a battlemaster with a dialogue, and a
    /// unit with a dialogue alone. No other unit has been sent.
    fn flags(guid: u64) -> Option<u32> {
        match guid {
            MASTER => Some(BATTLEMASTER | 0x1),
            GUARD => Some(0x1),
            _ => None,
        }
    }

    #[test]
    fn a_battlemaster_that_becomes_the_selection_is_clicked_once() {
        let mut selected = Selected::default();
        assert_eq!(selected.step(0.1, false, None, flags), None);
        assert_eq!(selected.step(0.1, false, Some(MASTER), flags), Some(MASTER));
        assert_eq!(selected.step(0.1, false, Some(MASTER), flags), None);
    }

    #[test]
    fn a_selection_let_go_and_made_again_is_clicked_again() {
        let mut selected = Selected::default();
        assert_eq!(selected.step(0.1, false, Some(MASTER), flags), Some(MASTER));
        assert_eq!(selected.step(0.1, false, None, flags), None);
        assert_eq!(selected.step(0.1, false, Some(MASTER), flags), Some(MASTER));
    }

    #[test]
    fn a_selection_made_with_the_mouse_is_the_players_own() {
        let mut selected = Selected::default();
        assert_eq!(selected.step(0.1, true, None, flags), None);
        // The server's word of the selection comes a few frames after the click.
        assert_eq!(selected.step(0.3, false, Some(MASTER), flags), None);
        // It stays the player's own for as long as it is the selection.
        assert_eq!(selected.step(5.0, false, Some(MASTER), flags), None);
    }

    #[test]
    fn a_selection_long_after_the_mouse_is_clicked() {
        let mut selected = Selected::default();
        assert_eq!(selected.step(0.1, true, None, flags), None);
        assert_eq!(selected.step(OWN_CLICK, false, None, flags), None);
        assert_eq!(selected.step(0.1, false, Some(MASTER), flags), Some(MASTER));
    }

    #[test]
    fn a_unit_that_is_no_battlemaster_is_left_alone() {
        let mut selected = Selected::default();
        assert_eq!(selected.step(0.1, false, Some(GUARD), flags), None);
        assert_eq!(selected.step(0.1, false, Some(MASTER), flags), Some(MASTER));
    }

    #[test]
    fn a_selection_the_server_has_not_sent_yet_waits_for_it() {
        let mut selected = Selected::default();
        assert_eq!(selected.step(0.1, false, Some(MASTER), |_| None), None);
        assert_eq!(selected.step(0.1, false, Some(MASTER), flags), Some(MASTER));
    }
}
