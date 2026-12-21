//! Cloth simulation for skinned meshes that carry a cloth block, such as the Conquest Banner flag.
//!
//! The observable specification is on Bead kuluu-next-c739.1: a Verlet step once per drawn
//! frame, gravity and a shared gusting wind on the free particles, then four relaxation passes
//! over the adjacent and diagonal links. Kuluu steps it at [`RETAIL_FPS`] in the actor's own
//! FFXI axes (y down), where the published joint matrices place the bind pose. The wind blows
//! along world -x, so the actor's facing turns it before it reaches the particles. Reference
//! observation: the Beaucedine banner flag stays pushed toward a camera that looks along +x.
//! Wind along the unturned actor x swung it behind its pole instead.
//!
//! Collision with the skeleton spheres the block lists is simplified: after relaxation a free
//! particle inside a sphere moves out to its surface. The reference instead tests the links
//! near each sphere against the sphere's sweep since the last step; that rule is not decoded.
//! Not covered: the share of the actor's own displacement that the free particles keep. A
//! moving actor carries its cloth rigidly.

use std::sync::Arc;

use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use ffxi_dat::skel::CollisionSphere;
use ffxi_dat::skel_mesh::{ClothLink, ClothSpec, MeshBuffer, MeshType};
use kuluu_render_core::coords::ffxi_to_bevy_basis;
use kuluu_render_core::frame_clock::RETAIL_FPS;
use kuluu_render_gfx::skinned_ffxi_material::{
    FfxiSkinRegistry, ATTR_JOINT_WEIGHT, ATTR_POSITION0, ATTR_POSITION1,
};

/// Relaxation passes over both link lists in each step.
const RELAX_PASSES: usize = 4;
/// Links shorter than this are left alone.
const MIN_LINK_LENGTH: f32 = 1e-4;
/// Gravity and wind are authored at ten times the distance they move a particle each step.
const FORCE_SCALE: f32 = 0.1;
/// Below this squared length the normal cancels the wind, and the wind takes the other side.
const WIND_CANCEL_SQ: f32 = 0.01;
/// The wind in FFXI world axes.
const WIND_DIRECTION: Vec3 = Vec3::NEG_X;
/// Steps run in one frame at most; a longer stall drops the rest.
const MAX_CATCHUP_STEPS: u32 = 4;

/// Gust timing in steps: a draw below this bound sets the next phase length.
const GUST_PHASE_RANGE: u32 = 60;
/// A gust phase lasts this much longer than the calm phase drawn with it.
const GUST_PHASE_STRETCH: f32 = 1.2;
/// Gust strength is `(draw % GUST_LEVELS + GUST_MIN_LEVEL) * GUST_LEVEL_STEP`, redrawn every step.
const GUST_LEVELS: u32 = 10;
const GUST_MIN_LEVEL: u32 = 4;
const GUST_LEVEL_STEP: f32 = 0.0025;
/// Strength lost each calm step.
const CALM_DECAY: f32 = 0.01;

/// The wind every cloth shares, and the fixed-step clock.
#[derive(Resource, Debug, Clone)]
pub struct ClothWind {
    strength: f32,
    gust: bool,
    timer: f32,
    seed: u32,
    carry: f32,
}

impl Default for ClothWind {
    fn default() -> Self {
        Self {
            strength: 0.0,
            gust: false,
            timer: 0.0,
            seed: 1,
            carry: 0.0,
        }
    }
}

impl ClothWind {
    /// A 15-bit draw from a linear congruential generator.
    fn draw(&mut self) -> u32 {
        self.seed = self.seed.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.seed >> 16) & 0x7fff
    }

    fn advance(&mut self) {
        self.timer -= 1.0;
        if self.timer <= 0.0 {
            let phase = (self.draw() % GUST_PHASE_RANGE) as f32;
            self.gust = !self.gust;
            self.timer = if self.gust {
                phase * GUST_PHASE_STRETCH
            } else {
                phase
            };
        }
        if self.gust {
            self.strength = ((self.draw() % GUST_LEVELS + GUST_MIN_LEVEL) as f32) * GUST_LEVEL_STEP;
        } else {
            self.strength = (self.strength - CALM_DECAY).max(0.0);
        }
    }

    fn take_steps(&mut self, elapsed_frames: f32) -> u32 {
        self.carry += elapsed_frames.max(0.0);
        let steps = self.carry.floor();
        self.carry -= steps;
        (steps as u32).min(MAX_CATCHUP_STEPS)
    }
}

/// What one cloth draw buffer shares between every actor that shows it.
#[derive(Debug)]
pub struct ClothTemplate {
    spec: Arc<ClothSpec>,
    particle_of_vertex: Vec<u16>,
    triangles: Vec<[u16; 3]>,
    joint_count: usize,
    spheres: Vec<CollisionSphere>,
}

impl ClothTemplate {
    /// `None` for a buffer without cloth. `skeleton_spheres` is the actor skeleton's collision
    /// sphere table; the cloth keeps the ones its block lists, once each.
    pub fn from_buffer(
        buffer: &MeshBuffer,
        joint_count: usize,
        skeleton_spheres: &[CollisionSphere],
    ) -> Option<Arc<Self>> {
        let cloth = buffer.cloth.as_ref()?;
        let map = &cloth.particle_of_vertex;
        let corner = |k: usize| map[k];
        let triangles = match buffer.mesh_type {
            MeshType::Mesh => (0..map.len() / 3)
                .map(|t| [corner(3 * t), corner(3 * t + 1), corner(3 * t + 2)])
                .collect::<Vec<_>>(),
            // Odd strip triangles swap their first two corners to keep one winding.
            MeshType::Strip => (0..map.len().saturating_sub(2))
                .map(|k| {
                    if k % 2 == 0 {
                        [corner(k), corner(k + 1), corner(k + 2)]
                    } else {
                        [corner(k + 1), corner(k), corner(k + 2)]
                    }
                })
                .collect(),
        };
        let triangles = triangles
            .into_iter()
            .filter(|[a, b, c]| a != b && b != c && a != c)
            .collect();
        let mut listed: Vec<usize> = cloth
            .spec
            .collision_spheres
            .iter()
            .map(|&i| usize::from(i))
            .filter(|&i| i < skeleton_spheres.len())
            .collect();
        listed.sort_unstable();
        listed.dedup();
        let spheres = listed
            .into_iter()
            .map(|i| skeleton_spheres[i])
            .filter(|sphere| sphere.joint < joint_count.max(1) && sphere.radius > 0.0)
            .collect();
        Some(Arc::new(Self {
            spec: Arc::clone(&cloth.spec),
            particle_of_vertex: map.clone(),
            triangles,
            joint_count,
            spheres,
        }))
    }

    fn joint(&self, index: u16) -> usize {
        let i = usize::from(index);
        if i < self.joint_count {
            i
        } else {
            0
        }
    }

    fn skinned(&self, joints: &[Mat4], particle: usize) -> Vec3 {
        let p = &self.spec.particles[particle];
        let w = p.joint0_weight;
        let m0 = joints[self.joint(p.joint_index0)];
        let m1 = joints[self.joint(p.joint_index1)];
        (m0 * Vec4::new(p.p0[0], p.p0[1], p.p0[2], w)
            + m1 * Vec4::new(p.p1[0], p.p1[1], p.p1[2], 1.0 - w))
        .truncate()
    }
}

#[derive(Debug, Clone, Default)]
struct ClothState {
    position: Vec<Vec3>,
    previous: Vec<Vec3>,
    normal: Vec<Vec3>,
}

impl ClothState {
    fn at_bind(template: &ClothTemplate, joints: &[Mat4]) -> Self {
        let position: Vec<Vec3> = (0..template.spec.particles.len())
            .map(|i| template.skinned(joints, i))
            .collect();
        Self {
            previous: position.clone(),
            normal: vec![Vec3::ZERO; position.len()],
            position,
        }
    }

    /// `wind_direction` is the unit wind in the actor's FFXI axes.
    fn step(
        &mut self,
        template: &ClothTemplate,
        joints: &[Mat4],
        wind_direction: Vec3,
        wind_strength: f32,
    ) {
        let spec = &template.spec;
        let push = wind_strength * FORCE_SCALE;
        for (i, particle) in spec.particles.iter().enumerate() {
            if particle.locked {
                self.position[i] = template.skinned(joints, i);
                continue;
            }
            let velocity = (self.position[i] - self.previous[i]) * spec.damping;
            self.previous[i] = self.position[i];
            self.position[i] += velocity;
            self.position[i].y += spec.gravity * FORCE_SCALE;
            let mut wind = self.normal[i] + wind_direction;
            if wind.length_squared() < WIND_CANCEL_SQ {
                wind = wind_direction - self.normal[i];
            }
            self.position[i] += wind * push;
        }
        for _ in 0..RELAX_PASSES {
            self.relax(&spec.adjacent, spec.adjacent_spring);
            self.relax(&spec.diagonal, spec.diagonal_spring);
        }
        self.collide(template, joints);
        self.update_normals(&template.triangles);
    }

    fn relax(&mut self, links: &[ClothLink], spring: f32) {
        for link in links {
            let (a, b) = (usize::from(link.a), usize::from(link.b));
            let delta = self.position[b] - self.position[a];
            let length = delta.length();
            if length <= MIN_LINK_LENGTH {
                continue;
            }
            let correction = delta * ((link.rest_length - length) * spring / length);
            if !link.a_fixed {
                self.position[a] -= correction;
            }
            if !link.b_fixed {
                self.position[b] += correction;
            }
        }
    }

    /// Moves each free particle inside a collision sphere out to its surface, along the line
    /// from the centre.
    fn collide(&mut self, template: &ClothTemplate, joints: &[Mat4]) {
        for sphere in &template.spheres {
            let centre = joints[sphere.joint].transform_point3(Vec3::from_array(sphere.offset));
            for (position, particle) in self.position.iter_mut().zip(&template.spec.particles) {
                if particle.locked {
                    continue;
                }
                let out = *position - centre;
                let distance = out.length();
                if distance < sphere.radius && distance > MIN_LINK_LENGTH {
                    *position = centre + out * (sphere.radius / distance);
                }
            }
        }
    }

    fn update_normals(&mut self, triangles: &[[u16; 3]]) {
        self.normal.fill(Vec3::ZERO);
        for &[a, b, c] in triangles {
            let (a, b, c) = (usize::from(a), usize::from(b), usize::from(c));
            let face =
                (self.position[c] - self.position[a]).cross(self.position[b] - self.position[a]);
            self.normal[a] += face;
            self.normal[b] += face;
            self.normal[c] += face;
        }
        for n in &mut self.normal {
            *n = n.normalize_or_zero();
        }
    }
}

/// A cloth draw buffer of one actor. Its first step gives it a mesh of its own.
#[derive(Component, Debug)]
pub struct ActorCloth {
    template: Arc<ClothTemplate>,
    skin_slot: u32,
    state: Option<ClothState>,
}

impl ActorCloth {
    pub fn new(template: Arc<ClothTemplate>, skin_slot: u32) -> Self {
        Self {
            template,
            skin_slot,
            state: None,
        }
    }
}

pub struct ActorClothPlugin;

impl Plugin for ActorClothPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ClothWind>().add_systems(
            Update,
            step_actor_cloth
                .after(crate::actor_motion::ActorMotionSystems::Pose)
                .after(crate::ffxi_actor_render::tick_live_ffxi_actors),
        );
    }
}

fn step_actor_cloth(
    time: Res<Time>,
    mut wind: ResMut<ClothWind>,
    registry: Res<FfxiSkinRegistry>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut cloths: Query<(&mut ActorCloth, &mut Mesh3d, &GlobalTransform)>,
) {
    let steps = wind.take_steps(time.delta_secs() * RETAIL_FPS);
    let strengths: Vec<f32> = (0..steps)
        .map(|_| {
            wind.advance();
            wind.strength
        })
        .collect();
    for (mut cloth, mut mesh3d, global) in &mut cloths {
        let cloth = &mut *cloth;
        let joints = &registry.skin(cloth.skin_slot).joints.matrices;
        let template = Arc::clone(&cloth.template);
        if cloth.state.is_none() {
            let Some(own) = own_cloth_mesh(&mut meshes, &mesh3d.0) else {
                continue;
            };
            mesh3d.0 = own;
            cloth.state = Some(ClothState::at_bind(&template, joints));
        }
        let Some(state) = cloth.state.as_mut() else {
            continue;
        };
        if strengths.is_empty() {
            continue;
        }
        let wind_direction = actor_wind_direction(global.rotation());
        for &strength in &strengths {
            state.step(&template, joints, wind_direction, strength);
        }
        if let Some(mut mesh) = meshes.get_mut(&mesh3d.0) {
            write_positions(&mut mesh, &template, state, joints);
        }
    }
}

/// [`WIND_DIRECTION`] in the axes of a mesh whose global rotation is `mesh_rotation`. That
/// rotation takes the actor's FFXI axes, facing included, to Bevy world axes.
fn actor_wind_direction(mesh_rotation: Quat) -> Vec3 {
    let bevy_wind = ffxi_to_bevy_basis() * WIND_DIRECTION;
    (mesh_rotation.inverse() * bevy_wind).normalize_or(WIND_DIRECTION)
}

/// A copy of the shared mesh whose vertices each follow one joint, so a position written in that
/// joint's frame lands where the simulation put it.
fn own_cloth_mesh(meshes: &mut Assets<Mesh>, shared: &Handle<Mesh>) -> Option<Handle<Mesh>> {
    let mut mesh = meshes.get(shared)?.clone();
    let n = mesh.count_vertices();
    mesh.insert_attribute(ATTR_JOINT_WEIGHT, vec![1.0f32; n]);
    mesh.insert_attribute(ATTR_POSITION1, vec![[0.0f32; 3]; n]);
    Some(meshes.add(mesh))
}

fn write_positions(mesh: &mut Mesh, template: &ClothTemplate, state: &ClothState, joints: &[Mat4]) {
    let Some(VertexAttributeValues::Float32x3(positions)) = mesh.attribute_mut(ATTR_POSITION0)
    else {
        return;
    };
    let mut inverse: Vec<Option<Mat4>> = vec![None; template.joint_count.max(1)];
    for (out, &particle) in positions.iter_mut().zip(&template.particle_of_vertex) {
        let particle = usize::from(particle);
        let joint = template.joint(template.spec.particles[particle].joint_index0);
        let to_joint = *inverse[joint].get_or_insert_with(|| joints[joint].inverse());
        if !to_joint.is_finite() {
            continue;
        }
        *out = to_joint
            .transform_point3(state.position[particle])
            .to_array();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::skel_mesh::{BufferCloth, ClothParticle, RenderProperties, SkinVertex};

    fn particle(x: f32, y: f32, locked: bool) -> ClothParticle {
        ClothParticle {
            p0: [x, y, 0.0],
            p1: [0.0; 3],
            joint0_weight: 1.0,
            joint_index0: 0,
            joint_index1: 0,
            locked,
        }
    }

    fn link(a: u16, b: u16, a_fixed: bool) -> ClothLink {
        ClothLink {
            a,
            b,
            a_fixed,
            b_fixed: false,
            rest_length: 1.0,
        }
    }

    /// Two locked top corners and two free bottom corners, one unit apart.
    fn square() -> Arc<ClothTemplate> {
        square_with(&[])
    }

    /// [`square`] colliding with the first of `spheres`.
    fn square_with(spheres: &[CollisionSphere]) -> Arc<ClothTemplate> {
        let spec = Arc::new(ClothSpec {
            particles: vec![
                particle(0.0, 0.0, true),
                particle(1.0, 0.0, true),
                particle(0.0, 1.0, false),
                particle(1.0, 1.0, false),
            ],
            // Like the DAT, each link flags its locked endpoints.
            adjacent: vec![link(0, 2, true), link(1, 3, true), link(2, 3, false)],
            diagonal: vec![],
            adjacent_spring: 0.5,
            diagonal_spring: 0.5,
            damping: 0.9,
            gravity: 0.5,
            movement: 0.0,
            collision_spheres: vec![0, 0],
        });
        let vertex = SkinVertex {
            p0: [0.0; 3],
            p1: [0.0; 3],
            n0: [0.0; 3],
            n1: [0.0; 3],
            u: 0.0,
            v: 0.0,
            joint0_weight: 1.0,
            joint1_weight: 0.0,
            joint_index0: 0,
            joint_index1: 0,
            color: [0; 4],
        };
        let buffer = MeshBuffer {
            mesh_type: MeshType::Mesh,
            texture_name: String::new(),
            render_properties: RenderProperties::default(),
            has_vertex_color: false,
            vertices: vec![vertex; 6],
            cloth: Some(BufferCloth {
                spec,
                particle_of_vertex: vec![0, 2, 1, 1, 2, 3],
            }),
        };
        ClothTemplate::from_buffer(&buffer, 1, spheres).expect("cloth buffer")
    }

    #[test]
    fn free_particles_leave_a_collision_sphere_and_locked_ones_stay() {
        let sphere = CollisionSphere {
            joint: 0,
            radius: 0.5,
            offset: [0.0, 1.2, 0.0],
        };
        let template = square_with(&[sphere]);
        assert_eq!(template.spheres.len(), 1, "a repeated index is one sphere");
        let mut state = ClothState::at_bind(&template, &[Mat4::IDENTITY]);
        state.step(&template, &[Mat4::IDENTITY], WIND_DIRECTION, 0.0);
        let centre = Vec3::new(0.0, 1.2, 0.0);
        assert!(state.position[2].distance(centre) >= 0.5 - 1e-5);
        assert_eq!(state.position[0], Vec3::ZERO);
    }

    #[test]
    fn the_wind_turns_with_the_actor_facing() {
        let unturned = actor_wind_direction(ffxi_to_bevy_basis());
        assert!(unturned.abs_diff_eq(Vec3::NEG_X, 1e-6));
        let turned_back = actor_wind_direction(
            ffxi_to_bevy_basis() * Quat::from_rotation_y(std::f32::consts::PI),
        );
        assert!(turned_back.abs_diff_eq(Vec3::X, 1e-6));
    }

    #[test]
    fn locked_particles_follow_their_joint() {
        let template = square();
        let mut state = ClothState::at_bind(&template, &[Mat4::IDENTITY]);
        let moved = [Mat4::from_translation(Vec3::new(0.0, 0.0, 2.0))];
        state.step(&template, &moved, WIND_DIRECTION, 0.0);
        assert_eq!(state.position[0], Vec3::new(0.0, 0.0, 2.0));
        assert_eq!(state.position[1], Vec3::new(1.0, 0.0, 2.0));
    }

    #[test]
    fn free_particles_fall_and_links_pull_them_back() {
        let template = square();
        let mut state = ClothState::at_bind(&template, &[Mat4::IDENTITY]);
        state.step(&template, &[Mat4::IDENTITY], WIND_DIRECTION, 0.0);
        let drop = state.position[2].y - 1.0;
        assert!(drop > 0.0, "gravity moves a free particle down (+y)");
        assert!(drop < 0.5 * FORCE_SCALE, "links undo part of the fall");
        assert_eq!(state.position[0], Vec3::ZERO);
    }

    #[test]
    fn wind_pushes_free_particles_along_negative_x() {
        let template = square();
        let mut calm = ClothState::at_bind(&template, &[Mat4::IDENTITY]);
        let mut windy = calm.clone();
        calm.step(&template, &[Mat4::IDENTITY], WIND_DIRECTION, 0.0);
        windy.step(&template, &[Mat4::IDENTITY], WIND_DIRECTION, 0.03);
        assert!(windy.position[2].x < calm.position[2].x);
        assert!(windy.position[3].x < calm.position[3].x);
    }

    #[test]
    fn normals_face_one_side_of_the_square() {
        let template = square();
        let mut state = ClothState::at_bind(&template, &[Mat4::IDENTITY]);
        state.update_normals(&template.triangles);
        let z = state.normal[0].z;
        assert!(z.abs() > 0.99);
        assert!(state.normal.iter().all(|n| (n.z - z).abs() < 1e-5));
    }

    #[test]
    fn gusts_alternate_with_calm_that_decays_to_zero() {
        let mut wind = ClothWind::default();
        let mut gust_steps = 0;
        let mut calm_zero = false;
        for _ in 0..2_000 {
            wind.advance();
            if wind.gust {
                gust_steps += 1;
                assert!((0.01..=0.0325 + 1e-6).contains(&wind.strength));
            } else if wind.strength == 0.0 {
                calm_zero = true;
            }
        }
        assert!(gust_steps > 0 && calm_zero);
    }

    #[test]
    fn steps_follow_the_retail_frame_clock() {
        let mut wind = ClothWind::default();
        assert_eq!(wind.take_steps(0.5), 0);
        assert_eq!(wind.take_steps(0.5), 1);
        assert_eq!(wind.take_steps(20.0), MAX_CATCHUP_STEPS);
    }
}
