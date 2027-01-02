//! The strength of a screen distortion over the life of its element
//! (docs/charts/effects-stages-and-commands-ignored.md, "Strength of a distortion").

use super::*;
use ffxi_dat::particle_gen::TrackRef;

/// `Some(None)` is a track that does not resolve, which leaves no distortion.
#[derive(Clone, Default)]
pub(super) struct Curve(pub(super) Option<Option<KeyFrameTrack>>);

impl Curve {
    pub(super) fn resolve(
        track: Option<TrackRef>,
        curve: impl Fn(Option<TrackRef>) -> Option<KeyFrameTrack>,
    ) -> Self {
        Curve(track.map(|t| curve(Some(t))))
    }

    /// The offset of the picture behind `p`. The track replaces the `authored` value.
    pub(super) fn at(&self, p: &Particle, authored: f32) -> f32 {
        self.0.as_ref().map_or(authored, |track| {
            track
                .as_ref()
                .map_or(0.0, |track| track.sample(particle_progress(p)))
        })
    }
}
