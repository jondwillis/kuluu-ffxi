//! Section-1 opcodes 0x12..0x14: keyframe tracks that turn the velocity a generator gives its
//! new elements
//! (docs/generator-velocity-tracks-static-read-implement-d433-w308-20261227.json).

use super::LiveGenerator;

/// Replaces each tracked component of the birth velocity with the track's value at the
/// generator's life progress before this update. Live elements keep the velocity they were born
/// with. A generator without a window stays at progress 0, and a named track that does not
/// resolve writes 0.
pub(super) fn apply(g: &mut LiveGenerator, pre_age: f32) {
    let progress = if g.emit_window_frames > 0.0 {
        (pre_age / g.emit_window_frames).min(1.0)
    } else {
        0.0
    };
    for (axis, id) in g.def.velocity_tracks.into_iter().enumerate() {
        if id.is_some() {
            g.def.init_velocity[axis] = g.tracks.velocity[axis]
                .as_ref()
                .map_or(0.0, |track| track.sample(progress));
        }
    }
}
