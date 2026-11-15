//! Movement and facing restrictions from the player's active status effects.

/// Whether status effects allow player movement and body turning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovementLock {
    None,
    /// Position stays fixed, but movement input can change body facing.
    NoMove,
    /// Neither position nor body facing responds to movement input.
    NoMoveNoTurn,
}

impl MovementLock {
    /// Derive restrictions from `SceneSnapshot::status_icons`.
    /// The strongest active restriction wins when effects overlap.
    pub fn from_effects(effects: &[u16]) -> Self {
        if effects.iter().any(|id| matches!(id, 2 | 7 | 10 | 28)) {
            Self::NoMoveNoTurn
        } else if effects.iter().any(|id| *id == 11) {
            Self::NoMove
        } else {
            Self::None
        }
    }

    pub fn holds_in_place(self) -> bool {
        self != Self::None
    }

    pub fn allows_turning(self) -> bool {
        self != Self::NoMoveNoTurn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hard_locks_override_turnable_locks_in_either_order() {
        for id in [2, 7, 10, 28] {
            for effects in [vec![id], vec![11, id, 19], vec![id, 11, 19]] {
                let lock = MovementLock::from_effects(&effects);
                assert_eq!(lock, MovementLock::NoMoveNoTurn);
                assert!(lock.holds_in_place());
                assert!(!lock.allows_turning());
            }
        }
    }

    #[test]
    fn bind_holds_position_but_allows_turning() {
        let lock = MovementLock::from_effects(&[40, 11, 33]);
        assert_eq!(lock, MovementLock::NoMove);
        assert!(lock.holds_in_place());
        assert!(lock.allows_turning());
    }

    #[test]
    fn other_effects_and_removal_leave_movement_free() {
        for effects in [&[][..], &[19, 33, 40, 252][..]] {
            let lock = MovementLock::from_effects(effects);
            assert_eq!(lock, MovementLock::None);
            assert!(!lock.holds_in_place());
            assert!(lock.allows_turning());
        }
    }
}
