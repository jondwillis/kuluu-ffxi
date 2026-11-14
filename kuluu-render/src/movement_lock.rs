//! Which of the player's own status effects stop movement.
//!
//! Observed in the reference on 2026-11-14 (kuluu-next-f6s0.35.4, West
//! Ronfaure, effects applied with `!addeffect <id> 1 20`, W held for 1.5 s):
//! bind, petrification, stun and terror each held the player at 0.00 yalms.
//! Sleep and the turning rule were not observed, so they are not listed.

/// Status effect ids that hold the player in place.
const HOLDING_EFFECTS: [u16; 4] = [
    7,  // Petrification
    10, // Stun
    11, // Bind
    28, // Terror
];

/// Whether the player's own effects allow walking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovementLock {
    None,
    /// No step is taken and no moved position is sent.
    NoMove,
}

impl MovementLock {
    /// The lock for the player's active effect ids, as published in
    /// `SceneSnapshot::status_icons`.
    pub fn from_effects(effects: &[u16]) -> Self {
        if effects.iter().any(|id| HOLDING_EFFECTS.contains(id)) {
            Self::NoMove
        } else {
            Self::None
        }
    }

    pub fn holds_in_place(self) -> bool {
        self == Self::NoMove
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_observed_effect_holds_the_player() {
        for (id, name) in [
            (7, "petrification"),
            (10, "stun"),
            (11, "bind"),
            (28, "terror"),
        ] {
            assert_eq!(
                MovementLock::from_effects(&[id]),
                MovementLock::NoMove,
                "{name}"
            );
            assert_eq!(
                MovementLock::from_effects(&[40, id, 33]),
                MovementLock::NoMove,
                "{name}"
            );
        }
    }

    #[test]
    fn other_effects_leave_movement_free() {
        assert_eq!(MovementLock::from_effects(&[]), MovementLock::None);
        assert_eq!(
            MovementLock::from_effects(&[33, 40, 252]),
            MovementLock::None
        );
    }
}
