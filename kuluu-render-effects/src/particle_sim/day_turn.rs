//! Elements that turn with the fraction of the Vana'diel day
//! (docs/charts/effects-stages-and-commands-ignored.md, "Turn by the time of day").

use super::*;
use ffxi_dat::particle_gen::{DayTurnTracks, TrackRef};

/// The curves of [`DayTurnTracks`]. Unlike the day tracks of scale and colour, these cover the day
/// once, whatever repeat count the record holds.
#[derive(Clone, Default)]
pub(super) struct DayTurnCurves {
    /// `Some(None)` is a track that does not resolve, which holds the angle at 0.
    pub(super) rotation: [Option<Option<KeyFrameTrack>>; 3],
    pub(super) rate_x: Option<KeyFrameTrack>,
}

impl DayTurnCurves {
    pub(super) fn resolve(
        tracks: &DayTurnTracks,
        curve: impl Fn(Option<TrackRef>) -> Option<KeyFrameTrack>,
    ) -> Self {
        DayTurnCurves {
            rotation: tracks.rotation.map(|track| track.map(|t| curve(Some(t)))),
            rate_x: curve(tracks.rate_x),
        }
    }

    pub(super) fn advance(&self, p: &mut Particle, day_fraction: f32, frames: f32) {
        let angle = |track: &KeyFrameTrack| half_turns(track.sample(day_fraction));
        if let Some(track) = &self.rate_x {
            p.rotation.x += angle(track) * frames;
        }
        for (axis, track) in self.rotation.iter().enumerate() {
            if let Some(track) = track {
                p.rotation[axis] = track.as_ref().map_or(0.0, angle);
            }
        }
    }
}
