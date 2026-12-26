//! The footprint of a zone-projected element (`ParticleGeneratorDef::zone_projected`).
//!
//! The reference draws the element from 2 yalms above, at a quarter of its size, into a square
//! target with the scene camera's projection. It then lays that target over 10 by 10 yalms of
//! ground. The footprint therefore stretches with the scene camera's zoom and aspect: along world
//! x by the projection's x scale, and along world z by its y scale. The light lands on the floor,
//! not at the element's height: the Raise disc element floats at the target's waist.
//! docs/zone-projected-footprint-observations-20261222.json
//! Nothing outside the 10 by 10 yalm square around the element takes light
//! (docs/zone-projected-footprint-observations-20261222.json, `zone_pass`).
//! The ground takes the blend of `ParticleGeneratorDef::ground_blend`, additive or not.
//! docs/zone-projected-ground-blend-observations-implement-084c-w577-20261225.json

use super::*;
use kuluu_render_gfx::dat_mzb::MzbCollisionGeometry;

const PROJECTION_EYE_HEIGHT: f32 = 2.0;
const PROJECTION_ELEMENT_SCALE: f32 = 0.25;
const PROJECTION_GROUND_SPAN: f32 = 10.0;
/// Keeps a vertex at or above the eye finite.
const PROJECTION_NEAR: f32 = 0.1;

/// The footprint size over the element's own size along world x and z.
pub(super) fn footprint_spread(
    camera: Option<&Projection>,
    background: kuluu_render_core::view_camera::BackgroundAspectRatio,
) -> Vec2 {
    let Some(Projection::Perspective(p)) = camera else {
        return Vec2::ONE;
    };
    let y_scale = 1.0 / (p.fov * 0.5).tan();
    let x_scale = y_scale
        / kuluu_render_core::view_camera::reference_projection_aspect(
            background.scene_aspect(p.aspect_ratio),
        );
    Vec2::new(x_scale, y_scale) * PROJECTION_ELEMENT_SCALE / PROJECTION_EYE_HEIGHT
        * (PROJECTION_GROUND_SPAN * 0.5)
}

/// Floors further than this from the element take no light. The reference limit is not observed.
const FLOOR_REACH: f32 = 5.0;
/// Clears the zone surface that the light lies on.
const FLOOR_CLEARANCE: f32 = 0.02;
/// The steepest floor that a footprint follows, in height over distance. A step reads steeper.
const MAX_FLOOR_SLOPE: f32 = 1.0;

/// The floor under a footprint, as a world plane through `height` at the element centre.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Floor {
    centre: Vec2,
    height: f32,
    slope: Vec2,
}

impl Floor {
    fn under(world: Vec3, reach: Vec2, ground: &MzbCollisionGeometry) -> Option<Self> {
        let at = |offset: Vec2| {
            ground
                .ground_nearest(world.xz() + offset, world.y)
                .filter(|y| (y - world.y).abs() <= FLOOR_REACH)
        };
        let height = at(Vec2::ZERO)?;
        let slope = |step: Vec2| {
            let rise = at(step)? - at(-step)?;
            let slope = rise / (2.0 * step.length());
            (slope.abs() <= MAX_FLOOR_SLOPE).then_some(slope)
        };
        Some(Self {
            centre: world.xz(),
            height,
            slope: Vec2::new(
                slope(Vec2::X * reach.x).unwrap_or(0.0),
                slope(Vec2::Y * reach.y).unwrap_or(0.0),
            ),
        })
    }

    fn y(&self, at: Vec2) -> f32 {
        self.height + self.slope.dot(at - self.centre) + FLOOR_CLEARANCE
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Footprint {
    spread: Vec2,
    floor: Option<Floor>,
}

impl Footprint {
    /// How far the footprint grows a vertex's distance from its element.
    pub(super) fn reach(&self) -> f32 {
        self.spread.max_element().max(1.0)
    }

    /// The mesh-frame move from an element centre to its footprint centre.
    pub(super) fn centre_drop(&self, mesh: &GlobalTransform, centre: Vec3) -> Vec3 {
        self.offset(mesh, centre, Vec3::ZERO)
    }

    /// Lays a vertex offset from its element centre on the floor and stretches it on the world's
    /// ground axes. Seen from above, an upright sheet keeps no width. Without a floor the footprint
    /// stays at the element's height. `centre` and `offset` are in the mesh frame.
    pub(super) fn offset(&self, mesh: &GlobalTransform, centre: Vec3, offset: Vec3) -> Vec3 {
        let turn = mesh.rotation();
        let flat = self.flat(turn, offset);
        let origin = mesh.transform_point(centre);
        let rise = self
            .floor
            .map_or(0.0, |floor| floor.y(origin.xz() + flat) - origin.y);
        turn.inverse() * Vec3::new(flat.x, rise, flat.y)
    }

    /// Where [`Self::offset`] puts a vertex in the element's ground square: -1 to 1 on world x
    /// and z inside it. The shader discards beyond that.
    pub(super) fn square(&self, mesh: &GlobalTransform, offset: Vec3) -> Vec2 {
        self.flat(mesh.rotation(), offset) / (PROJECTION_GROUND_SPAN * 0.5)
    }

    fn flat(&self, turn: Quat, offset: Vec3) -> Vec2 {
        let world = turn * offset;
        let depth = PROJECTION_EYE_HEIGHT - PROJECTION_ELEMENT_SCALE * world.y;
        let near = PROJECTION_EYE_HEIGHT / depth.max(PROJECTION_NEAR);
        Vec2::new(world.x, world.z) * self.spread * near
    }
}

/// The alpha of an element's colour. Its blend word can fix it, which replaces the keyframe,
/// weather and distance factors. The ground pass of a projected element draws with the same value.
pub(super) fn element_alpha(def: &ParticleGeneratorDef, drawn: f32) -> f32 {
    def.fixed_blend_alpha
        .map_or(drawn, |alpha| f32::from(alpha) / f32::from(u8::MAX))
}

/// Draws `g`'s footprint for the current scene projection and the floor under its first element.
/// A changed footprint rebuilds the mesh.
pub(super) fn set_footprint(
    g: &mut LiveGenerator,
    spread: Vec2,
    ground: Option<&MzbCollisionGeometry>,
    clock: &CelestialClock,
) {
    if !g.def.zone_projected {
        return;
    }
    let floor = ground.zip(g.particles.first()).and_then(|(ground, p)| {
        let world = g
            .entity_world
            .transform_point(particle_draw(g, p, clock).world);
        Floor::under(world, spread, ground)
    });
    let footprint = Some(Footprint { spread, floor });
    if g.footprint != footprint {
        g.footprint = footprint;
        g.built_key = MeshKey::Empty;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(spread: Vec2) -> Footprint {
        Footprint {
            spread,
            floor: None,
        }
    }

    /// The reference matrix at 1280x720 reads x 1.0814, y 1.8229 at focal 350 and x 1.5264,
    /// y 2.5729 at focal 494. The 1.44 yalm half size of the Stone puff then lands at 1.37 by 2.32.
    #[test]
    fn the_footprint_follows_the_scene_projection() {
        let spread = |focal: f32| {
            footprint_spread(
                Some(&Projection::Perspective(PerspectiveProjection {
                    fov: 2.0 * (192.0 / focal).atan(),
                    aspect_ratio: 1280.0 / 720.0,
                    ..default()
                })),
                Default::default(),
            )
        };
        assert!(spread(350.0).abs_diff_eq(Vec2::new(0.6759, 1.1393), 1e-3));
        assert!(spread(494.0).abs_diff_eq(Vec2::new(0.9540, 1.6081), 1e-3));
        assert_eq!(footprint_spread(None, Default::default()), Vec2::ONE);
    }

    #[test]
    fn an_actor_frame_stretches_on_world_axes() {
        let quarter = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let mesh = GlobalTransform::from(Transform::from_rotation(quarter));
        let stretched = flat(Vec2::new(0.5, 2.0)).offset(&mesh, Vec3::ZERO, Vec3::X);
        assert!(stretched.abs_diff_eq(Vec3::X * 2.0, 1e-6), "{stretched}");
    }

    #[test]
    fn a_vertex_past_the_ground_square_reads_outside_it() {
        let footprint = flat(Vec2::new(0.5, 2.0));
        let at = |offset| footprint.square(&GlobalTransform::IDENTITY, offset);
        assert_eq!(at(Vec3::new(5.0, 0.0, 1.25)), Vec2::new(0.5, 0.5));
        assert_eq!(at(Vec3::new(0.0, 0.0, -3.0)), Vec2::new(0.0, -1.2));
    }

    /// A vertex 4 yalms up sits 1 yalm from the eye that is 2 above the centre.
    #[test]
    fn an_upright_sheet_lies_flat() {
        let foot = flat(Vec2::ONE).offset(
            &GlobalTransform::IDENTITY,
            Vec3::ZERO,
            Vec3::new(1.0, 4.0, 0.0),
        );
        assert!(foot.abs_diff_eq(Vec3::X * 2.0, 1e-6), "{foot}");
    }

    /// Leviathan's `nam3` (ROM/118/61.DAT) has the mesh blend word 0x5068.
    #[test]
    fn a_fixed_alpha_word_replaces_the_element_alpha() {
        let def = |zone_projected| ParticleGeneratorDef {
            zone_projected,
            fixed_blend_alpha: Some(0xA0),
            ..default()
        };
        assert_eq!(element_alpha(&def(true), 0.1), 160.0 / 255.0);
        assert_eq!(element_alpha(&def(false), 0.1), 160.0 / 255.0);
        assert_eq!(element_alpha(&ParticleGeneratorDef::default(), 0.1), 0.1);
    }

    /// An element 1 yalm over a floor that rises 1 in 4 along x lights the floor.
    #[test]
    fn a_floating_element_lights_the_floor() {
        let footprint = Footprint {
            spread: Vec2::ONE,
            floor: Some(Floor {
                centre: Vec2::new(3.0, 0.0),
                height: 5.0,
                slope: Vec2::new(0.25, 0.0),
            }),
        };
        let mesh = GlobalTransform::from_translation(Vec3::new(3.0, 5.0, 0.0));
        let foot = mesh.transform_point(Vec3::Y + footprint.offset(&mesh, Vec3::Y, Vec3::X * 2.0));
        let lit = Vec3::new(5.0, 5.5 + FLOOR_CLEARANCE, 0.0);
        assert!(foot.abs_diff_eq(lit, 1e-5), "{foot}");
    }
}
