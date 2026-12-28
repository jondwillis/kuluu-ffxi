//! The sec3 0x60 screen flash: each live element of a generator that carries the updater adds
//! its colour to the frame's additive screen colour ([`ScreenAdd`]).
//!
//! Observable rule (FFXiMain.dll 30261102_0, element update 0x1004A980; reference drawlogs of
//! zone 31 cs 15 scene 134; docs/screen-flash-sec3-0x60-observations-20261220.json): the
//! element weight is 1 inside the inner
//! screen radius, falls linearly to 0 at the outer radius, and is multiplied by the
//! camera-distance falloff from `near` to `far`. Each channel adds `trunc(byte x weight)` with a
//! saturating add. Alpha does not change.

use bevy::prelude::*;
use ffxi_dat::particle_gen::ScreenFlash;
use kuluu_render_actors::routine_timeline::ActionTarget;
use kuluu_render_core::components::IsSelf;
use kuluu_render_core::view_camera::ZoneViewCamera;

use super::rumble_source::distance_falloff;
use super::{draw_distance_alpha, particle_draw, particle_progress, track_local};
use super::{LiveGenerator, ParticleSimulator};
use crate::cutscene_control::ScreenAdd;

/// The reference camera's default projection scale: virtual pixels per unit at depth 1.
pub const DEFAULT_PROJECTION_SCALE: f32 = 350.0;

/// Half the reference's virtual screen height, in the units the radii use.
const VIRTUAL_HALF_HEIGHT: f32 = 192.0;

/// The projection scale for a vertical field of view: the reference's default 350 at a
/// field of view of `2 * atan(192 / 350)`.
pub fn projection_scale(fov_y: f32) -> f32 {
    let half = (fov_y * 0.5).tan();
    if half > 0.0 {
        VIRTUAL_HALF_HEIGHT / half
    } else {
        DEFAULT_PROJECTION_SCALE
    }
}

/// The weight of one element, before the generator's [`ScreenFlash::weight`] multiplier.
///
/// `view` is the element position in camera space (-Z forward), `camera_distance` is its
/// distance from the camera eye.
pub fn element_weight(
    flash: &ScreenFlash,
    view: Vec3,
    camera_distance: f32,
    projection_scale: f32,
) -> f32 {
    let depth = -view.z;
    if !(0.0..=flash.far).contains(&depth) {
        return 0.0;
    }
    let depth = depth.max(1.0);
    let screen = view.truncate() * (projection_scale / depth);
    let r2 = screen.length_squared();
    let radial = if r2 < flash.inner_r2 {
        1.0
    } else if r2 > flash.outer_r2 {
        return 0.0;
    } else {
        1.0 - (r2 - flash.inner_r2) / (flash.outer_r2 - flash.inner_r2)
    };
    if camera_distance > flash.far {
        return 0.0;
    }
    radial * distance_falloff(camera_distance, flash.near, flash.far)
}

/// One element's colour bytes after its weight: `trunc(byte x weight)` per channel.
pub fn element_contribution(rgb: Vec3, weight: f32) -> [u8; 3] {
    let weight = weight.max(0.0);
    rgb.to_array()
        .map(|c| ((c.clamp(0.0, 1.0) * 255.0).round() * weight).min(255.0) as u8)
}

/// Adds `bytes` to `sum` per channel, saturating at 255.
pub fn saturating_add(sum: &mut [u8; 3], bytes: [u8; 3]) {
    for (s, b) in sum.iter_mut().zip(bytes) {
        *s = s.saturating_add(b);
    }
}

/// The element's camera-space position and its world position. A follow-camera element
/// (billboard bits 0x4) whose generator is not already re-anchored to the camera reads its
/// local position as camera space, so its base `(0, 0, 1)` sits on the screen centre.
fn element_view(
    g: &LiveGenerator,
    p: &super::Particle,
    world_in_frame: Vec3,
    camera: &GlobalTransform,
) -> (Vec3, Vec3) {
    if g.def.follow_camera && !g.camera_relative {
        let dat = track_local(g, p, particle_progress(p)) * g.vel_basis;
        let view = Vec3::new(dat.x, dat.y, -dat.z);
        (view, camera.transform_point(view))
    } else {
        let world = g.entity_world.transform_point(world_in_frame);
        let view = camera.affine().inverse().transform_point3(world);
        (view, world)
    }
}

/// The owner of a routine or actor auto-run generator.
fn generator_owner(g: &LiveGenerator) -> Option<Entity> {
    g.origin_routine
        .as_ref()
        .map(|o| o.owner)
        .or(g.auto_owner.map(|(owner, _)| owner))
}

/// The [`ScreenFlash::weight`] multiplier of `g`. Each pass of an area action weighs its own
/// target.
pub(super) fn relation_weight(
    g: &LiveGenerator,
    flash: &ScreenFlash,
    is_self: impl Fn(Option<Entity>) -> bool,
    target_of: impl Fn(Entity) -> Option<Entity>,
) -> f32 {
    let owner = generator_owner(g);
    let target = g.stage_target.or_else(|| target_of(owner?));
    flash.weight.base_value(is_self(owner), is_self(target))
}

/// The sum of this frame's sec3 0x60 element colours, in bytes.
fn flash_sum(
    sim: &ParticleSimulator,
    camera: &GlobalTransform,
    projection_scale: f32,
    is_self: impl Fn(Option<Entity>) -> bool,
    target_of: impl Fn(Entity) -> Option<Entity>,
) -> [u8; 3] {
    let clock = sim.clock();
    let cam_pos = camera.translation();
    let mut sum = [0u8; 3];
    for g in &sim.generators {
        let Some(flash) = g.def.screen_flash else {
            continue;
        };
        if g.particles.is_empty() {
            continue;
        }
        let weight = relation_weight(g, &flash, &is_self, &target_of);
        for p in g.drawn_elements() {
            let draw = particle_draw(g, p, &clock);
            let (view, world) = element_view(g, p, draw.world, camera);
            if draw_distance_alpha(g, &draw, world, cam_pos) <= 0.0 {
                continue;
            }
            let element = element_weight(&flash, view, cam_pos.distance(world), projection_scale);
            if element > 0.0 {
                saturating_add(
                    &mut sum,
                    element_contribution(draw.factor_rgb, element * weight),
                );
            }
        }
    }
    sum
}

/// Sets [`ScreenAdd`]'s element flash from the live sec3 0x60 elements. Runs after
/// `sync_particle_meshes`, which places the generators for this frame. A frame with none
/// sets zero, so the flash never outlives its elements.
pub fn accumulate_screen_flash(
    sim: Res<ParticleSimulator>,
    cam: Query<(&GlobalTransform, Option<&Projection>), With<ZoneViewCamera>>,
    q_relation: Query<(Has<IsSelf>, Option<&ActionTarget>)>,
    add: Option<ResMut<ScreenAdd>>,
) {
    let Some(mut add) = add else {
        return;
    };
    let rgb = match cam.iter().next() {
        Some((camera, projection)) => {
            let scale = match projection {
                Some(Projection::Perspective(p)) => projection_scale(p.fov),
                _ => DEFAULT_PROJECTION_SCALE,
            };
            let is_self =
                |e: Option<Entity>| e.is_some_and(|e| q_relation.get(e).is_ok_and(|(s, _)| s));
            let target_of = |e: Entity| q_relation.get(e).ok().and_then(|(_, t)| t?.0);
            flash_sum(&sim, camera, scale, is_self, target_of).map(|b| f32::from(b) / 255.0)
        }
        None => [0.0; 3],
    };
    if add.flash() != rgb {
        add.set_flash(rgb);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::particle_gen::RumbleScale;

    /// Bahamut's camera-attached fls2 (ROM3/9/4): near 700, far 1000, radii 64 and 256 px.
    fn fls2() -> ScreenFlash {
        ScreenFlash {
            near: 700.0,
            far: 1000.0,
            inner_r2: 4096.0,
            outer_r2: 65536.0,
            weight: RumbleScale {
                other_scale: 0.0,
                flags: 1,
            },
        }
    }

    #[test]
    fn default_projection_scale_is_the_reference_field_of_view() {
        let fov = 2.0 * (192.0f32 / 350.0).atan();
        assert!((projection_scale(fov) - DEFAULT_PROJECTION_SCALE).abs() < 1e-3);
    }

    #[test]
    fn screen_centre_gives_full_colour() {
        let w = element_weight(&fls2(), Vec3::new(0.0, 0.0, -1.0), 1.0, 350.0);
        assert_eq!(w, 1.0);
        assert_eq!(
            element_contribution(Vec3::new(0.471, 0.471, 0.471), w),
            [120, 120, 120]
        );
    }

    #[test]
    fn beyond_outer_radius_or_far_gives_nothing() {
        // 300 virtual pixels off centre at depth 1: r^2 90000 > 65536.
        let off = Vec3::new(300.0 / 350.0, 0.0, -1.0);
        assert_eq!(element_weight(&fls2(), off, 1.0, 350.0), 0.0);
        let centre = Vec3::new(0.0, 0.0, -1.0);
        assert_eq!(element_weight(&fls2(), centre, 1000.5, 350.0), 0.0);
        // Behind the camera and deeper than far.
        assert_eq!(
            element_weight(&fls2(), Vec3::new(0.0, 0.0, 1.0), 1.0, 350.0),
            0.0
        );
        assert_eq!(
            element_weight(&fls2(), Vec3::new(0.0, 0.0, -1001.0), 1.0, 350.0),
            0.0
        );
    }

    #[test]
    fn radius_and_distance_ramp_linearly() {
        // 160 px off centre: r^2 25600 lies between the inner and outer radii.
        let view = Vec3::new(160.0 / 350.0, 0.0, -1.0);
        let w = element_weight(&fls2(), view, 1.0, 350.0);
        let expected = 1.0 - (25600.0 - 4096.0) / (65536.0 - 4096.0);
        assert!((w - expected).abs() < 1e-4, "{w} vs {expected}");
        // Camera distance 850: half way from near 700 to far 1000.
        let w = element_weight(&fls2(), Vec3::new(0.0, 0.0, -1.0), 850.0, 350.0);
        assert!((w - 0.5).abs() < 1e-5, "{w}");
    }

    #[test]
    fn depth_below_one_is_clamped_to_one() {
        // At depth 0.5, 100 px off centre would be 200 px unclamped; clamped it stays 100 px,
        // inside the 256 px outer radius but outside the 64 px inner one.
        let view = Vec3::new(100.0 / 350.0, 0.0, -0.5);
        let w = element_weight(&fls2(), view, 1.0, 350.0);
        let expected = 1.0 - (10000.0 - 4096.0) / (65536.0 - 4096.0);
        assert!((w - expected).abs() < 1e-4, "{w} vs {expected}");
    }

    #[test]
    fn two_flashes_saturate_to_white() {
        let mut sum = [0u8; 3];
        saturating_add(&mut sum, [120, 120, 120]);
        saturating_add(&mut sum, [120, 120, 120]);
        assert_eq!(sum, [240, 240, 240]);
        saturating_add(&mut sum, [120, 0, 120]);
        assert_eq!(sum, [255, 240, 255]);
    }
}
