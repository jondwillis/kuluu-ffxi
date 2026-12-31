//! The section 1 keyframe tracks that change a generator over its own life
//! (docs/charts/effects-stages-and-commands-ignored.md, "Life tracks").

use super::*;

/// The used share of a span that ends `length` frames after the generator's start.
fn share(age: f32, length: f32) -> f32 {
    if length > 0.0 {
        (age / length).min(1.0)
    } else {
        0.0
    }
}

/// Replaces each tracked creation value with its sample at the generator's age before this
/// update. Live elements keep the values they were born with. A generator without a window stays
/// at the first key, and a value whose creation command is absent has no effect.
pub(super) fn apply(g: &mut LiveGenerator, pre_age: f32) {
    let progress = share(pre_age, g.emit_window_frames);
    let now = g.tracks.generator.map(|track| track.sample(progress));
    if let (Some(speed), Some(value)) = (g.def.relative_velocity.as_mut(), now.speed) {
        *speed = value;
    }
    if let Some(ring) = g.def.spherical_full.as_mut() {
        for (field, value) in [
            (&mut ring.radius_variance, now.ring_radius_variance),
            (&mut ring.base_radius, now.ring_radius),
            (&mut ring.rotation_z, now.ring_rotation_z.map(half_turns)),
            (&mut ring.rotation_y, now.ring_rotation_y.map(half_turns)),
        ] {
            if let Some(value) = value {
                *field = value;
            }
        }
    }
    for (axis, value) in now.base_position.into_iter().enumerate() {
        if let Some(value) = value {
            // A start that folds the authored position into the origin leaves the setup position
            // at 0, so the setup position takes the change.
            g.setup_position[axis] += value - g.def.base_position[axis];
            g.def.base_position[axis] = value;
        }
    }
    for (axis, value) in now.velocity.into_iter().enumerate() {
        if let Some(value) = value {
            g.def.init_velocity[axis] = value;
        }
    }
}

/// The turn of the attach frame about the axes of the world, or `None` for a generator without
/// one. The turn runs over the window and the life of one element after it. The reference builds
/// the whole frame again for each turn, so the frame also stands at its actor.
pub(super) fn frame_turn(g: &LiveGenerator) -> Option<Quat> {
    let tracks = &g.tracks.generator.frame_turn;
    if tracks.iter().all(Option::is_none)
        || g.def.attach_mode == ffxi_dat::particle_gen::attach_mode::UNATTACHED
    {
        return None;
    }
    let span = g.emit_window_frames + g.def.max_life_frames.max(0.0);
    let progress = share(g.age_frames, span);
    let turn = Vec3::from_array(std::array::from_fn(|axis| {
        tracks[axis]
            .as_ref()
            .map_or(0.0, |track| half_turns(track.sample(progress)))
    }));
    let dat = Quat::from_rotation_z(turn.z)
        * Quat::from_rotation_y(turn.y)
        * Quat::from_rotation_x(turn.x);
    Some(dat_frame_rotation(dat, WORLD_PARTICLE_VEL_BASIS))
}

/// Turns `frame` about its own origin.
pub(super) fn turned(turn: Quat, frame: AttachFrame) -> AttachFrame {
    AttachFrame {
        rotation: turn * frame.rotation,
        ..frame
    }
}
