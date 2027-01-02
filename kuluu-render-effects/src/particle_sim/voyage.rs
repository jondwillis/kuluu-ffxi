// Attach mode 20 takes no actor: the generator's frame is the zone's voyage matrix, which
// carries the scenery past a ship that stays at the origin. The authored setup position is then
// an element offset inside that frame
// (docs/particle-voyage-attach-reference-implement-084c-w533-20261226.json). Mode 21 takes only the
// turn of that matrix, so the sky of a ship zone turns with the scenery but does not pass
// (docs/charts/effects-stages-and-commands-ignored.md, "Attach frames of the rare modes").

use super::*;
use ffxi_dat::particle_gen::attach_mode as mode;

/// Whether the generator takes the voyage matrix. A cloned child takes its parent's frame.
fn takes_voyage_frame(g: &LiveGenerator) -> bool {
    matches!(g.def.attach_mode, mode::VOYAGE_FRAME | mode::VOYAGE_TURN)
        && !g.actor_local
        && g.child_label.is_none()
}

/// Places the generator in the voyage frame on its first update. Setup opcode 0x11 then moves it,
/// and each element that kept a birth frame, toward the matrix on every update. Without 0x11 the
/// generator keeps the frame it started with.
pub(super) fn place(g: &mut LiveGenerator, voyage: Mat4, frames: f32) {
    if !takes_voyage_frame(g) {
        return;
    }
    let (_, rotation, translation) = voyage.to_scale_rotation_translation();
    let translation = if g.def.attach_mode == mode::VOYAGE_TURN {
        Vec3::ZERO
    } else {
        translation
    };
    if !g.voyage_placed {
        g.voyage_placed = true;
        g.setup_position = Vec3::from_array(g.def.base_position);
        g.origin = translation;
        g.frame_rot = rotation;
        return;
    }
    let Some(follow) = g
        .def
        .association
        .filter(|a| a.follow_position || a.follow_facing)
    else {
        return;
    };
    let blend = follow_blend(follow.rate(), frames);
    let moved = |origin: &mut Vec3, rot: &mut Quat| {
        if follow.follow_position {
            *origin = origin.lerp(translation, blend);
        }
        if follow.follow_facing {
            *rot = rot.slerp(rotation, blend);
        }
    };
    moved(&mut g.origin, &mut g.frame_rot);
    for birth in g.particles.iter_mut().filter_map(|p| p.birth.as_mut()) {
        moved(&mut birth.origin, &mut birth.rotation);
    }
}
