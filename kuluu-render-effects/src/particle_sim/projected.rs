//! The footprint of a zone-projected element (`ParticleGeneratorDef::zone_projected`).
//!
//! The reference draws the element from 2 yalms above, at a quarter of its size, into a square
//! target with the scene camera's projection. It then lays that target over 10 by 10 yalms of
//! ground. The footprint therefore stretches with the scene camera's zoom and aspect: along world
//! x by the projection's x scale, and along world z by its y scale.
//! docs/zone-projected-footprint-observations-20261222.json

use super::*;
use ffxi_dat::particle_gen::ParticleBlend;

const PROJECTION_EYE_HEIGHT: f32 = 2.0;
const PROJECTION_ELEMENT_SCALE: f32 = 0.25;
const PROJECTION_GROUND_SPAN: f32 = 10.0;
/// Keeps a vertex at or above the eye finite.
const PROJECTION_NEAR: f32 = 0.1;

/// The footprint size over the element's own size along world x and z.
pub(super) fn footprint_spread(camera: Option<&Projection>) -> Vec2 {
    let Some(Projection::Perspective(p)) = camera else {
        return Vec2::ONE;
    };
    let y_scale = 1.0 / (p.fov * 0.5).tan();
    let x_scale =
        y_scale / kuluu_render_core::view_camera::reference_projection_aspect(p.aspect_ratio);
    Vec2::new(x_scale, y_scale) * PROJECTION_ELEMENT_SCALE / PROJECTION_EYE_HEIGHT
        * (PROJECTION_GROUND_SPAN * 0.5)
}

/// Lays a vertex offset from its element centre flat and stretches it by `spread` on the world's
/// ground axes. Seen from above, an upright sheet keeps no width. `world_from_mesh` rotates the
/// offset's frame into the world.
pub(super) fn footprint_offset(offset: Vec3, spread: Vec2, world_from_mesh: Quat) -> Vec3 {
    let world = world_from_mesh * offset;
    let depth = PROJECTION_EYE_HEIGHT - PROJECTION_ELEMENT_SCALE * world.y;
    let near = PROJECTION_EYE_HEIGHT / depth.max(PROJECTION_NEAR);
    world_from_mesh.inverse() * Vec3::new(world.x * spread.x * near, 0.0, world.z * spread.y * near)
}

/// Draws `g`'s footprint for the current scene projection. A changed spread rebuilds the mesh.
pub(super) fn set_footprint_spread(g: &mut LiveGenerator, spread: Vec2) {
    if g.def.zone_projected
        && g.def.blend == ParticleBlend::Additive
        && g.footprint_spread != spread
    {
        g.footprint_spread = spread;
        g.built_key = MeshKey::Empty;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reference matrix at 1280x720 reads x 1.0814, y 1.8229 at focal 350 and x 1.5264,
    /// y 2.5729 at focal 494. The 1.44 yalm half size of the Stone puff then lands at 1.37 by 2.32.
    #[test]
    fn the_footprint_follows_the_scene_projection() {
        let spread = |focal: f32| {
            footprint_spread(Some(&Projection::Perspective(PerspectiveProjection {
                fov: 2.0 * (192.0 / focal).atan(),
                aspect_ratio: 1280.0 / 720.0,
                ..default()
            })))
        };
        assert!(spread(350.0).abs_diff_eq(Vec2::new(0.6759, 1.1393), 1e-3));
        assert!(spread(494.0).abs_diff_eq(Vec2::new(0.9540, 1.6081), 1e-3));
        assert_eq!(footprint_spread(None), Vec2::ONE);
    }

    #[test]
    fn an_actor_frame_stretches_on_world_axes() {
        let quarter = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let stretched = footprint_offset(Vec3::X, Vec2::new(0.5, 2.0), quarter);
        assert!(stretched.abs_diff_eq(Vec3::X * 2.0, 1e-6), "{stretched}");
    }

    /// A vertex 4 yalms up sits 1 yalm from the eye that is 2 above the centre.
    #[test]
    fn an_upright_sheet_lies_flat() {
        let foot = footprint_offset(Vec3::new(1.0, 4.0, 0.0), Vec2::ONE, Quat::IDENTITY);
        assert!(foot.abs_diff_eq(Vec3::X * 2.0, 1e-6), "{foot}");
    }
}
