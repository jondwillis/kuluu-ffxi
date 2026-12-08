use bevy::prelude::*;

/// Keeps macOS from napping the process while the client runs.
///
/// App Nap coalesces timers and throttles hidden or idle apps. A throttled
/// session keepalive lets the map server drop the session after 60 s of
/// silence. Other platforms need no opt-out, so the plugin does nothing there.
pub struct AppNapPlugin;

impl Plugin for AppNapPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(target_os = "macos")]
        app.insert_non_send(imp::begin());
        #[cfg(not(target_os = "macos"))]
        let _ = app;
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2_foundation::{NSActivityOptions, NSObjectProtocol, NSProcessInfo, NSString};

    /// Holds the activity token for the app lifetime.
    pub struct ActivityToken(#[allow(dead_code)] Retained<ProtocolObject<dyn NSObjectProtocol>>);

    pub fn begin() -> ActivityToken {
        let reason = NSString::from_str("Kuluu game session network keepalive");
        let token = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
            NSActivityOptions::UserInitiatedAllowingIdleSystemSleep
                | NSActivityOptions::LatencyCritical,
            &reason,
        );
        ActivityToken(token)
    }
}
