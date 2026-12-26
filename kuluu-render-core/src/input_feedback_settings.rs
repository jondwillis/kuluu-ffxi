//! What the player feels and undergoes from hits and effects, apart from how they are drawn.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::graphics_settings::{toggle_label, BoolParity};

/// A menu row of [`InputFeedbackSettings`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackField {
    Vibration,
}

impl FeedbackField {
    pub const fn label(self) -> &'static str {
        match self {
            FeedbackField::Vibration => "Vibration",
        }
    }
}

#[derive(Resource, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct InputFeedbackSettings {
    /// Controller vibration from effects and party calls (kuluu-render-world/src/rumble.rs).
    /// The reference sets this outside the game (docs/controller-vibration-research-20261202.md
    /// section 4), so the Config row is Kuluu's. On by default.
    pub vibration: bool,
    /// The player character ignores knockback displacement: the flinch still plays and only
    /// the travel is dropped. The Debug menu Knockback row sets it. Without the
    /// `enhanced-ignore-knockback-self` feature the row is absent and this has no effect.
    pub ignore_knockback_self: bool,
}

impl Default for InputFeedbackSettings {
    fn default() -> Self {
        Self {
            vibration: true,
            ignore_knockback_self: false,
        }
    }
}

impl InputFeedbackSettings {
    pub fn value_label(&self, field: FeedbackField) -> String {
        match field {
            FeedbackField::Vibration => toggle_label(BoolParity::Neutral, self.vibration),
        }
    }

    pub fn cycle(&mut self, field: FeedbackField, delta: i32) {
        match field {
            FeedbackField::Vibration => {
                if delta != 0 {
                    self.vibration = !self.vibration;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vibration_defaults_on_and_a_zero_step_keeps_it() {
        let mut feedback = InputFeedbackSettings::default();
        assert_eq!(feedback.value_label(FeedbackField::Vibration), "On");
        feedback.cycle(FeedbackField::Vibration, 0);
        assert!(feedback.vibration);
        feedback.cycle(FeedbackField::Vibration, 1);
        assert_eq!(feedback.value_label(FeedbackField::Vibration), "Off");
    }
}
