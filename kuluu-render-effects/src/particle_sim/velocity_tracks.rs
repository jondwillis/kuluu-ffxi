//! Life tracks that replace the velocity of an element per axis
//! (docs/charts/effects-stages-and-commands-ignored.md, "Velocity tracks").

use super::*;

/// The curve of each DAT axis of [`ParticleGeneratorDef::velocity_tracks`].
pub(super) type VelocityCurves = [Option<KeyFrameTrack>; 3];

/// Takes the velocity of the next update from the curves. The birth velocity and the acceleration
/// of a tracked axis are lost. The position step of this update comes first, as in every
/// installed generator.
pub(super) fn apply(curves: &VelocityCurves, vel_basis: Vec3, p: &mut Particle) {
    let progress = particle_progress(p);
    for (axis, curve) in curves.iter().enumerate() {
        if let Some(curve) = curve {
            let speed = curve.sample_curve(curve.curve, progress, Some(0.0));
            p.vel[axis] = speed * vel_basis[axis];
        }
    }
}
