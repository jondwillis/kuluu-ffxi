//! Texture scroll and spin whose rate follows a life track
//! (docs/charts/effects-stages-and-commands-ignored.md, "Life tracks").

use super::*;
use ffxi_dat::particle_gen::{RateTracks, TrackRef};

/// The curves of [`RateTracks`]. A track that does not resolve adds nothing.
#[derive(Clone, Default)]
pub(super) struct RateCurves {
    pub(super) uv: [Option<KeyFrameTrack>; 2],
    pub(super) rotation: [Option<KeyFrameTrack>; 3],
}

impl RateCurves {
    pub(super) fn resolve(
        tracks: &RateTracks,
        curve: impl Fn(Option<TrackRef>) -> Option<KeyFrameTrack>,
    ) -> Self {
        RateCurves {
            uv: tracks.uv.map(&curve),
            rotation: tracks.rotation.map(&curve),
        }
    }

    /// Adds the scroll and the turn of an element that aged by `frames` to its present age.
    pub(super) fn advance(&self, p: &mut Particle, frames: f32) {
        let life = p.life_frames;
        let ages = (p.age_frames - frames)..p.age_frames;
        for (axis, track) in self.uv.iter().enumerate() {
            if let Some(track) = track {
                let change = change_over(ages.clone(), life, |progress| track.sample(progress));
                p.uv[axis] = (p.uv[axis] + change) % UV_OFFSET_WRAP;
            }
        }
        for (axis, track) in self.rotation.iter().enumerate() {
            if let Some(track) = track {
                p.rotation[axis] += change_over(ages.clone(), life, |progress| {
                    half_turns(track.sample(progress))
                });
            }
        }
    }
}

/// The sum of a per-frame `rate` over a span of element ages. The reference takes one sample in
/// each tick, at the life progress that the tick ends with. That sample stands for each part of
/// the tick here, so the sum does not depend on the frame rate.
fn change_over(ages: std::ops::Range<f32>, life: f32, rate: impl Fn(f32) -> f32) -> f32 {
    let first = (ages.start.max(0.0) / REFERENCE_TICK_FRAMES).floor() as u32;
    let end = (ages.end.max(0.0) / REFERENCE_TICK_FRAMES).ceil() as u32;
    (first..end)
        .map(|tick| {
            let tick_start = tick as f32 * REFERENCE_TICK_FRAMES;
            let tick_end = tick_start + REFERENCE_TICK_FRAMES;
            let shared = ages.end.min(tick_end) - ages.start.max(tick_start);
            rate((tick_end / life).min(1.0)) * shared
        })
        .sum()
}
