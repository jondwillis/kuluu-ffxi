//! Whether the Mog House Layout view is open, read by the target ring, the target cursor and the
//! target panel without depending on the camera that draws the view.

use bevy::prelude::*;

/// Whether the Layout view is open this frame, and the floor point it looks
/// down at.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct MogLayoutView {
    pub active: bool,
    /// Offset from the room centre. The placement cursor's owner moves it so
    /// the cursor stays at the frame centre, as the reference camera did.
    pub centre: Vec3,
}
