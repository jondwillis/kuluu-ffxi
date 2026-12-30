//! The light directions of a lit element that an attach frame places.
//!
//! The reference draws in view space, so it carries each light of the landscape set through the
//! view rotation. For an element with an attach frame it then also turns the result a
//! three-quarter turn about Y and through the inverse of the frame matrix, translation included.
//! A few yalms from the zone origin the frame's position outweighs the unit light, so both
//! lights reach the element from almost one view-space direction, whatever the hour
//! (docs/attached-element-light-frame-static-read-implement-2d89-w271-20261230.json).

use super::*;
use ffxi_dat::particle_gen::{attach_mode, AttachType};

/// The turn about view Y between the view rotation and the inverse frame.
const LIGHT_TURN: f32 = 1.5 * std::f32::consts::PI;

/// The door pieces that the reference exempts from the turn, by directory and id. Its list names
/// zone files too: it also exempts `0b10` and `0b20` of `rot0` in files 83905 to 83908 but not in
/// 83895 to 83904. A generator does not know its file here, so those two take the turn everywhere.
const UNTURNED: [([u8; 4], &[[u8; 4]]); 2] = [
    (
        *b"rot0",
        &[*b"0b11", *b"0b12", *b"0b21", *b"0b22", *b"0b31", *b"0b32"],
    ),
    (*b"has0", &[*b"pb41"]),
];

fn exempt(g: &LiveGenerator) -> bool {
    let (_, directory, id) = census::label(g);
    UNTURNED
        .iter()
        .any(|(dir, ids)| *dir == directory && ids.contains(&id))
}

/// Whether the lights of the generator's elements go through its attach frame.
///
/// These keep the plain landscape directions, and their reference light is not reproduced: a
/// child, which reads the frame of its parent generator; an element with another draw basis than
/// the world-fixed or screen one; and a zone, Sun or Moon generator, whose frame here is not the
/// reference's matrix.
fn lights_follow_frame(g: &LiveGenerator) -> bool {
    g.def.attach_mode != attach_mode::UNATTACHED
        && !matches!(g.def.attach_type, AttachType::Sun | AttachType::Moon)
        && g.def.draw_basis == DrawBasis::World
        && !g.def.movement_streak
        && !g.camera_space
        && g.parent.is_none()
        && g.child_label.is_none()
        && (g.chunk_label.is_none() || g.voyage_placed)
        && !exempt(g)
}

/// The light set that shades element `p`, or `None` where it is `area` unchanged. The directions
/// stay in Bevy world space, as [`ElementLight::shade`] reads them.
pub(super) fn turned(g: &LiveGenerator, p: &Particle, area: &ElementLight) -> Option<ElementLight> {
    if !g.def.lit || !lights_follow_frame(g) {
        return None;
    }
    let frame = particle_frame(g, p);
    let origin = g.entity_world.transform_point(frame.origin) * WORLD_PARTICLE_VEL_BASIS;
    let to_frame = Mat3::from_diagonal(g.vel_basis)
        * Mat3::from_quat((g.entity_world.rotation() * frame.rotation).inverse())
        * Mat3::from_diagonal(WORLD_PARTICLE_VEL_BASIS);
    let camera = g.cam_view;
    let turn = Quat::from_rotation_y(LIGHT_TURN);
    Some(ElementLight {
        ambient: area.ambient,
        lights: area.lights.map(|(toward, diffuse)| {
            let seen = to_frame * (origin + turn * (camera.inverse() * toward));
            (camera * seen.normalize_or_zero(), diffuse)
        }),
    })
}
