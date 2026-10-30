//! Logout and shutdown intent contract (kuluu-next-7m8.29).
//!
//! The command surface that sends a `/logout` or `/shutdown` start also writes
//! [`LogoutRequested`]. The native `LogoutFlowPlugin` owns the request and the
//! disconnect outcome; optional observers (the enhanced countdown banner) read
//! this message and the snapshot countdown and never send commands themselves.
use bevy::prelude::*;

/// A locally-sent `/logout` or `/shutdown` start. Cancels (`off`) do not write
/// one: the server drops the LeaveGame effect and the snapshot countdown clears.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogoutRequested {
    pub shutdown: bool,
}
