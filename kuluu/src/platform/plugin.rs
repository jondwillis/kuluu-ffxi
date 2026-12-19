use bevy::prelude::*;

use super::PlatformProfile;

/// Inserts the process's [`PlatformProfile`]. Add it before the launcher and
/// view plugins, which read the profile while they build.
pub struct PlatformPlugin {
    pub profile: PlatformProfile,
}

impl Default for PlatformPlugin {
    fn default() -> Self {
        PlatformPlugin {
            profile: PlatformProfile::current().clone(),
        }
    }
}

impl Plugin for PlatformPlugin {
    fn build(&self, app: &mut App) {
        tracing::info!(target: "platform", profile = ?self.profile, "platform profile");
        app.insert_resource(self.profile.clone());
    }
}
