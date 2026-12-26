//! The chase camera's tuning, apart from the render settings.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// The leash is off by default: the camera focus follows the player at once.
pub const DEFAULT_CAMERA_LEASH_YALMS: f32 = 0.0;
pub const CAMERA_LEASH_STEP_YALMS: f32 = 0.1;
/// Wide enough for the slack that the locked chase camera shows.
pub const CAMERA_LEASH_MAX_YALMS: f32 = 4.0;

/// How the chase camera follows the player. The default is the one supported baseline
/// behavior, and every launch starts from it. `graphics.json` can hold other values from an
/// older build; the store keeps them in the file but never applies them.
#[derive(Resource, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct CameraPreferences {
    /// Eases the boom when a wall pulls the eye in. Off snaps it.
    #[serde(rename = "camera_spring")]
    pub spring: bool,
    /// Radius in yalms of the zone in which the player moves without the camera focus
    /// reacting. 0 turns it off. The Debug menu Camera_leash row sets it for one session.
    #[serde(rename = "camera_leash_yalms")]
    pub leash_yalms: f32,
}

impl Default for CameraPreferences {
    fn default() -> Self {
        Self {
            spring: true,
            leash_yalms: DEFAULT_CAMERA_LEASH_YALMS,
        }
    }
}

impl CameraPreferences {
    /// Moves the leash by `steps` menu steps, held to its range.
    pub fn step_leash(&mut self, steps: i32) {
        let units = (self.leash_yalms / CAMERA_LEASH_STEP_YALMS).round() as i32 + steps;
        self.leash_yalms =
            (units.max(0) as f32 * CAMERA_LEASH_STEP_YALMS).min(CAMERA_LEASH_MAX_YALMS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_leash_steps_within_its_range() {
        let mut camera = CameraPreferences::default();
        camera.step_leash(-1);
        assert_eq!(camera.leash_yalms, 0.0);
        camera.step_leash(1);
        assert!((camera.leash_yalms - CAMERA_LEASH_STEP_YALMS).abs() < 1e-6);
        camera.step_leash(1000);
        assert_eq!(camera.leash_yalms, CAMERA_LEASH_MAX_YALMS);
    }
}
