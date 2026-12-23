//! Movement and facing restrictions from the player's active status effects.
//!
//! Observed in the pinned reference (pin 4cb22de, game 30261102_0, West Ronfaure):
//!
//! | Effect | Position | Body turn | Autorun and /follow |
//! | --- | --- | --- | --- |
//! | Sleep I (2), petrification (7), stun (10), Charm (14), terror (28) | held | held | kept; travel resumes after removal |
//! | Bind (11) | held | free | cleared when Bind lands |
//! | Sleep II (19) and all others | free | free | kept |
//!
//! Charm holds the player for the s02 charm-recheck holds in
//! `docs/solo-combat-paired-observations-20261128.json`.

/// Whether status effects allow player movement, body turning, and kept travel intent.
///
/// Travel intent is the autorun latch and the /follow goal. A lock that holds the player suspends
/// that travel; only a lock that also cancels it ends it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovementLock {
    holds_in_place: bool,
    allows_turning: bool,
    cancels_travel_intent: bool,
}

impl MovementLock {
    /// No restriction.
    pub const NONE: Self = Self {
        holds_in_place: false,
        allows_turning: true,
        cancels_travel_intent: false,
    };

    /// Derive restrictions from `SceneSnapshot::status_icons`.
    ///
    /// The strongest hold wins when effects overlap. Bind cancels travel intent even when a hard lock
    /// also holds the player.
    pub fn from_effects(effects: &[u16]) -> Self {
        let hard = effects.iter().any(|id| matches!(id, 2 | 7 | 10 | 14 | 28));
        let bound = effects.contains(&11);
        Self {
            holds_in_place: hard || bound,
            allows_turning: !hard,
            cancels_travel_intent: bound,
        }
    }

    /// Add the server's freeze flag (0x037 `Flags1.FreezeFlag`): the reference held position and
    /// facing while it was set. Whether it ends autorun or /follow is not observed, so travel
    /// intent is kept.
    pub fn with_server_freeze(self, frozen: bool) -> Self {
        if !frozen {
            return self;
        }
        Self {
            holds_in_place: true,
            allows_turning: false,
            cancels_travel_intent: self.cancels_travel_intent,
        }
    }

    pub fn holds_in_place(self) -> bool {
        self.holds_in_place
    }

    pub fn allows_turning(self) -> bool {
        self.allows_turning
    }

    /// Whether the lock ends autorun and /follow instead of suspending them.
    pub fn cancels_travel_intent(self) -> bool {
        self.cancels_travel_intent
    }

    /// Whether autorun and /follow survive this lock. Held travel waits for the lock to lift.
    pub fn keeps_travel_intent(self) -> bool {
        !self.cancels_travel_intent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hard_locks_hold_position_and_facing_but_keep_travel_intent() {
        for id in [2, 7, 10, 14, 28] {
            for effects in [vec![id], vec![id, 19, 33]] {
                let lock = MovementLock::from_effects(&effects);
                assert!(lock.holds_in_place(), "{effects:?}");
                assert!(!lock.allows_turning(), "{effects:?}");
                assert!(lock.keeps_travel_intent(), "{effects:?}");
            }
        }
    }

    #[test]
    fn hard_locks_override_bind_turning_in_either_order_and_bind_still_cancels() {
        for id in [2, 7, 10, 14, 28] {
            for effects in [vec![11, id, 19], vec![id, 11, 19]] {
                let lock = MovementLock::from_effects(&effects);
                assert!(lock.holds_in_place());
                assert!(!lock.allows_turning());
                assert!(lock.cancels_travel_intent(), "{effects:?}");
            }
        }
    }

    #[test]
    fn bind_holds_position_allows_turning_and_cancels_travel_intent() {
        let lock = MovementLock::from_effects(&[40, 11, 33]);
        assert!(lock.holds_in_place());
        assert!(lock.allows_turning());
        assert!(lock.cancels_travel_intent());
    }

    /// Charm (14) joins the hard locks, and its removal releases the lock (kuluu-next-n2df.13).
    #[test]
    fn charm_sets_the_lock_and_removal_releases_it() {
        let charmed = MovementLock::from_effects(&[14]);
        assert!(charmed.holds_in_place());
        assert!(!charmed.allows_turning());
        assert!(charmed.keeps_travel_intent());
        assert_eq!(MovementLock::from_effects(&[]), MovementLock::NONE);
    }

    #[test]
    fn the_server_freeze_holds_position_and_facing_and_keeps_travel_intent() {
        let lock = MovementLock::NONE.with_server_freeze(true);
        assert!(lock.holds_in_place());
        assert!(!lock.allows_turning());
        assert!(lock.keeps_travel_intent());
        assert_eq!(
            MovementLock::NONE.with_server_freeze(false),
            MovementLock::NONE
        );
    }

    #[test]
    fn other_effects_and_removal_leave_movement_free() {
        for effects in [&[][..], &[19, 33, 40, 252][..]] {
            let lock = MovementLock::from_effects(effects);
            assert_eq!(lock, MovementLock::NONE);
            assert!(!lock.holds_in_place());
            assert!(lock.allows_turning());
            assert!(lock.keeps_travel_intent());
        }
    }
}
