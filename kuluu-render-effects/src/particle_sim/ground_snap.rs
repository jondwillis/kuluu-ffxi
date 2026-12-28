//! Section-2 opcode 0x42: an element is born on the zone surface under its birth position
//! (docs/final-exam-attach-height-static-read-implement-d433-w334-20261228.json).

use super::*;
use kuluu_render_gfx::dat_mzb::MzbCollisionGeometry;

/// The trace runs from this far above the birth position to `TRACE_DEPTH` below it.
const TRACE_ABOVE: f32 = 1.0;
const TRACE_DEPTH: f32 = 6.0;

impl LiveGenerator {
    /// Keeps the zone collision for a generator that reads it. The clone shares the blocks.
    pub(super) fn take_ground(&mut self, ground: Option<&MzbCollisionGeometry>) {
        self.ground = ground.filter(|_| self.def.ground_snap).cloned();
    }
}

/// Moves the newest element of `g` to the highest surface on the trace. An element whose trace
/// meets no surface stays where it was born. The element keeps this place in its frame, so it
/// still moves with an actor that its generator follows.
pub(super) fn settle_newborn(g: &mut LiveGenerator) {
    // The root transform of an actor-local generator is unknown until the first sync, and a
    // camera-space element has no place in the zone.
    if g.camera_space || (g.actor_local && g.view_depth_axis.is_none()) {
        return;
    }
    let (Some(ground), Some(p)) = (&g.ground, g.particles.last()) else {
        return;
    };
    // The 0x67 records follow 0x42 in the shipped data, so their displacement starts at the
    // surface.
    let travel = if g.def.reverse_displacement.is_some() {
        -p.vel * p.life_frames
    } else {
        Vec3::ZERO
    };
    // The reference traces through the frame alone. The position fit scales the settled offset
    // when the element is drawn.
    let rotation = particle_frame(g, p).rotation;
    let at = g
        .entity_world
        .transform_point(particle_origin(g, p) + rotation * (p.pos - travel));
    let Some(height) = ground.terrain_ground_probe(at, TRACE_ABOVE, TRACE_DEPTH) else {
        return;
    };
    let rise = Vec3::Y * (height - at.y);
    let to_root = g.entity_world.affine().inverse();
    let shift = rotation.inverse() * to_root.transform_vector3(rise);
    if let Some(p) = g.particles.last_mut() {
        p.pos += shift;
        p.spawn_pos += shift;
    }
}
