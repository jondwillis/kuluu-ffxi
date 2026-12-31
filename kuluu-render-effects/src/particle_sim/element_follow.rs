//! Elements that keep a frame of their own and still follow the attach point
//! (docs/charts/effects-stages-and-commands-ignored.md, "Elements that follow the actor").

use super::*;
use ffxi_dat::particle_gen::AssociationFollow;

/// Moves the frame of each live element of `g` toward `frame`, as the 0x11 `follow` moves the
/// frame of the generator. `blend` is the share of this update.
pub(super) fn apply(
    g: &mut LiveGenerator,
    follow: AssociationFollow,
    frame: &AttachFrame,
    blend: f32,
) {
    if !g.def.elements_follow {
        return;
    }
    for birth in g.particles.iter_mut().filter_map(|p| p.birth.as_mut()) {
        if follow.follow_position {
            birth.origin = birth.origin.lerp(frame.translation, blend);
        }
        if follow.follow_facing {
            birth.rotation = birth.rotation.slerp(frame.rotation, blend);
        }
    }
}
