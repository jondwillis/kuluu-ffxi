//! Cloth simulation for skinned meshes that carry a cloth block, such as the Conquest Banner flag.
//!
//! The observable specification is on Bead kuluu-next-c739.1: a Verlet step once per drawn
//! frame, gravity and a shared gusting wind on the free particles, then four relaxation passes
//! over the adjacent and diagonal links, then collision with the skeleton spheres the block
//! lists. Kuluu steps it at [`RETAIL_FPS`] in the actor's own FFXI axes (y down), where the
//! published joint matrices place the bind pose. The wind blows along world -x, so the actor's
//! facing turns it before it reaches the particles. Reference observation: the Beaucedine banner
//! flag stays pushed toward a camera that looks along +x. Wind along the unturned actor x swung
//! it behind its pole instead.
//!
//! The gust timer counts sixtieths of a second, so each 30 FPS step takes two from it. The wind
//! push follows each particle's normal, which starts from +y before the face normals add to it.
//! Collision tests each link near a sphere as a segment, so a link cannot pass through the pole
//! even when both of its particles stay outside. Not covered: the share of the actor's own
//! displacement that the free particles keep. A moving actor carries its cloth rigidly.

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
/// A link joins a sphere when its first particle is within this many squared radii of the centre.
const SPHERE_REACH_SQ: f32 = 1.5;
/// A sphere counts as still when its squared travel, or the rest of its sweep, is at most this.
const SPHERE_STILL: f32 = 1e-6;
/// The closest point of a link must lie this far along it from the tested particle.
const SEGMENT_START_MARGIN: f32 = 1e-4;

/// Each particle normal starts from this before the face normals add to it, so a particle
/// normal leans toward +y (down in FFXI axes) and the wind push leans with it.
const NORMAL_SEED: Vec3 = Vec3::Y;

/// Gust timing in sixtieths of a second: a draw below this bound sets the next phase length.
const GUST_PHASE_RANGE: u32 = 60;
/// Sixtieths of a second that one step at [`RETAIL_FPS`] takes from the gust timer.
const GUST_TIMER_PER_STEP: f32 = 60.0 / RETAIL_FPS;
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
        self.timer -= GUST_TIMER_PER_STEP;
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
    spheres: Vec<ListedSphere>,
}

/// One entry of the sphere list in a cloth block. A repeated entry is tested again.
#[derive(Debug, Clone, Copy)]
struct ListedSphere {
    table_index: usize,
    sphere: CollisionSphere,
}

impl ClothTemplate {
    /// `None` for a buffer without cloth. `skeleton_spheres` is the actor skeleton's collision
    /// sphere table; the cloth keeps the ones its block lists, in list order.
    pub fn from_buffer(
        buffer: &MeshBuffer,
        joint_count: usize,
        skeleton_spheres: &[CollisionSphere],
    ) -> Option<Arc<Self>> {
        // The skin's matrix array holds MAX_JOINTS; a DAT skeleton can list up to 255 joints.
        let joint_count = joint_count.min(kuluu_render_gfx::skinned_ffxi_material::MAX_JOINTS);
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
        let spheres = cloth
            .spec
            .collision_spheres
            .iter()
            .map(|&i| usize::from(i))
            .filter_map(|table_index| {
                let sphere = *skeleton_spheres.get(table_index)?;
                (sphere.joint < joint_count.max(1) && sphere.radius > 0.0).then_some(ListedSphere {
                    table_index,
                    sphere,
                })
            })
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

    fn sphere_centre(&self, joints: &[Mat4], listed: &ListedSphere) -> Vec3 {
        joints[listed.sphere.joint].transform_point3(Vec3::from_array(listed.sphere.offset))
    }

    fn links(&self) -> impl Iterator<Item = &ClothLink> {
        self.spec.adjacent.iter().chain(&self.spec.diagonal)
    }
}

#[derive(Debug, Clone, Default)]
struct ClothState {
    position: Vec<Vec3>,
    previous: Vec<Vec3>,
    normal: Vec<Vec3>,
    /// Each listed sphere's centre after the last step.
    sphere_previous: Vec<Vec3>,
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
            sphere_previous: template
                .spheres
                .iter()
                .map(|listed| template.sphere_centre(joints, listed))
                .collect(),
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

    /// Each step gives every link to the last listed sphere that its first particle is near.
    /// Each sphere then tests its links from each free end, and stores its centre for the next
    /// step.
    fn collide(&mut self, template: &ClothTemplate, joints: &[Mat4]) {
        if template.spheres.is_empty() {
            return;
        }
        let centres: Vec<Vec3> = template
            .spheres
            .iter()
            .map(|listed| template.sphere_centre(joints, listed))
            .collect();
        let owner: Vec<Option<usize>> = template
            .links()
            .map(|link| {
                let first = self.position[usize::from(link.a)];
                template
                    .spheres
                    .iter()
                    .zip(&centres)
                    .filter(|(listed, centre)| {
                        let radius = listed.sphere.radius;
                        first.distance_squared(**centre) <= SPHERE_REACH_SQ * radius * radius
                    })
                    .map(|(listed, _)| listed.table_index)
                    .next_back()
            })
            .collect();
        for (k, listed) in template.spheres.iter().enumerate() {
            let sphere = MovingSphere {
                centre: centres[k],
                radius: listed.sphere.radius,
            };
            let mut swept = self.sphere_previous[k];
            for (link, owner) in template.links().zip(&owner) {
                if *owner != Some(listed.table_index) {
                    continue;
                }
                let (a, b) = (usize::from(link.a), usize::from(link.b));
                if !link.a_fixed {
                    self.collide_link(a, b, link.b_fixed, &sphere, &mut swept);
                }
                if !link.b_fixed {
                    self.collide_link(b, a, link.a_fixed, &sphere, &mut swept);
                }
            }
            self.sphere_previous[k] = sphere.centre;
        }
    }

    /// Tests the link from free particle `moving` to `other` against `sphere`. `swept` is where
    /// the sphere was last tested this step; a hit moves it toward the centre one radius at a time.
    fn collide_link(
        &mut self,
        moving: usize,
        other: usize,
        other_fixed: bool,
        sphere: &MovingSphere,
        swept: &mut Vec3,
    ) {
        let other_previous = if other_fixed {
            self.position[other]
        } else {
            self.previous[other]
        };
        let forward = self.position[moving] - other_previous;
        let backward = self.position[other] - self.previous[moving];
        let (link_centre, link_reach) = if forward.length_squared() > backward.length_squared() {
            (
                other_previous + forward * 0.5,
                0.5 * forward.length_squared(),
            )
        } else {
            (
                self.previous[moving] + backward * 0.5,
                0.5 * backward.length_squared(),
            )
        };
        let travel = sphere.centre - *swept;
        let travel_sq = travel.length_squared();
        let mut sphere_reach = sphere.radius * sphere.radius;
        if travel_sq > SPHERE_STILL {
            sphere_reach += travel_sq;
        }
        let sphere_mid = *swept + travel * 0.5;
        if link_centre.distance_squared(sphere_mid) > link_reach + sphere_reach {
            return;
        }
        let direction = travel.normalize_or_zero();
        let mut remaining = travel_sq.sqrt();
        loop {
            let Some(contact) = segment_contact(
                *swept,
                sphere.radius,
                self.position[moving],
                self.position[other],
            ) else {
                return;
            };
            if contact.moves_other && !other_fixed {
                self.position[other] += contact.push;
            }
            if contact.moves_tested {
                self.position[moving] += contact.push;
            }
            remaining -= sphere.radius;
            if remaining > SPHERE_STILL {
                *swept += direction * sphere.radius;
            } else {
                *swept = sphere.centre;
            }
            if remaining <= 0.0 {
                return;
            }
        }
    }

    fn update_normals(&mut self, triangles: &[[u16; 3]]) {
        self.normal.fill(NORMAL_SEED);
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

#[derive(Debug, Clone, Copy)]
struct MovingSphere {
    centre: Vec3,
    radius: f32,
}

/// How a segment test moves a link out of a sphere.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Contact {
    push: Vec3,
    moves_tested: bool,
    moves_other: bool,
}

/// Tests the link from `tested` to `other` against the sphere at `centre`. A link with both ends
/// inside is left alone. A link with both ends outside is pushed as a whole when its closest
/// point to the centre lies between them and inside the sphere. A link with one end inside
/// pushes that end, so that the closest point on the link's line reaches the surface.
fn segment_contact(centre: Vec3, radius: f32, tested: Vec3, other: Vec3) -> Option<Contact> {
    let radius_sq = radius * radius;
    let tested_out = tested.distance_squared(centre) > radius_sq;
    let other_out = other.distance_squared(centre) > radius_sq;
    let out_of = |point: Vec3| {
        let offset = point - centre;
        offset.normalize_or_zero() * (radius - offset.length())
    };
    let closest = |from: Vec3, along: Vec3| from + along * (centre - from).dot(along);
    let along = (other - tested).normalize_or_zero();
    match (tested_out, other_out) {
        (false, false) => None,
        (true, true) => {
            let point = closest(tested, along);
            let past_tested =
                (point - tested).normalize_or_zero().dot(along) > SEGMENT_START_MARGIN;
            let past_other = (point - other).normalize_or_zero().dot(along) > 0.0;
            (past_tested && !past_other && point.distance_squared(centre) <= radius_sq).then(|| {
                Contact {
                    push: out_of(point),
                    moves_tested: true,
                    moves_other: true,
                }
            })
        }
        (false, true) => Some(Contact {
            push: one_end_push(tested, along, closest(tested, along), out_of),
            moves_tested: true,
            moves_other: false,
        }),
        (true, false) => Some(Contact {
            push: one_end_push(other, -along, closest(other, -along), out_of),
            moves_tested: false,
            moves_other: true,
        }),
    }
}

/// The push for the inside end `inside` of a link that leaves it along `along`. `point` is the
/// closest point to the centre on the link's line.
fn one_end_push(inside: Vec3, along: Vec3, point: Vec3, out_of: impl Fn(Vec3) -> Vec3) -> Vec3 {
    if (point - inside).normalize_or_zero().dot(along) > SEGMENT_START_MARGIN {
        out_of(point)
    } else {
        out_of(inside)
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
            let start = ClothState::at_bind(&template, joints);
            dump_step(&start, global, Vec3::ZERO, 0.0);
            if let Some(mut mesh) = meshes.get_mut(&mesh3d.0) {
                write_positions(&mut mesh, &template, &start, joints);
            }
            cloth.state = Some(start);
            // The reference draws a new cloth once at its bind pose. The global transform of an
            // entity spawned this frame also has no facing yet, which the wind needs.
            continue;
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
            dump_step(state, global, wind_direction, strength);
        }
        if let Some(mut mesh) = meshes.get_mut(&mesh3d.0) {
            write_positions(&mut mesh, &template, state, joints);
        }
    }
}

/// With `KULUU_CLOTH_DUMP=<path>`, appends one line per step: wall time, gust strength, the
/// model-frame wind, then each particle's FFXI world position and normal. A line with no wind and
/// zero normals gives the start pose of a new cloth. For comparing a cloth against a live
/// reference readback.
fn dump_step(state: &ClothState, global: &GlobalTransform, wind: Vec3, strength: f32) {
    use std::io::Write;
    static FILE: std::sync::OnceLock<Option<std::sync::Mutex<std::fs::File>>> =
        std::sync::OnceLock::new();
    let file = FILE.get_or_init(|| {
        let path = std::env::var_os("KULUU_CLOTH_DUMP")?;
        std::fs::File::create(path).ok().map(std::sync::Mutex::new)
    });
    let Some(file) = file else { return };
    let to_ffxi = ffxi_to_bevy_basis().inverse();
    let rotation = global.rotation();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64());
    let mut line = format!("{now:.4} {strength} {} {} {}", wind.x, wind.y, wind.z);
    for (p, n) in state.position.iter().zip(&state.normal) {
        let p = to_ffxi * global.affine().transform_point3(*p);
        let n = to_ffxi * (rotation * *n);
        line.push_str(&format!(" {} {} {} {} {} {}", p.x, p.y, p.z, n.x, n.y, n.z));
    }
    if let Ok(mut f) = file.lock() {
        let _ = writeln!(f, "{line}");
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
        assert_eq!(
            template.spheres.len(),
            2,
            "a repeated index is tested again"
        );
        let mut state = ClothState::at_bind(&template, &[Mat4::IDENTITY]);
        state.step(&template, &[Mat4::IDENTITY], WIND_DIRECTION, 0.0);
        let centre = Vec3::new(0.0, 1.2, 0.0);
        assert!(state.position[2].distance(centre) >= 0.5 - 1e-5);
        assert_eq!(state.position[0], Vec3::ZERO);
    }

    #[test]
    fn a_link_across_a_sphere_is_pushed_out_whole() {
        let centre = Vec3::new(0.5, 0.0, 0.1);
        let contact = segment_contact(centre, 0.3, Vec3::ZERO, Vec3::X).expect("link crosses");
        assert!(contact.moves_tested && contact.moves_other);
        assert!(contact.push.abs_diff_eq(Vec3::new(0.0, 0.0, -0.2), 1e-6));
    }

    #[test]
    fn a_link_with_both_ends_inside_or_beside_a_sphere_stays() {
        assert_eq!(
            segment_contact(Vec3::ZERO, 1.0, Vec3::X * 0.2, Vec3::Y * 0.2),
            None
        );
        let beyond = Vec3::new(2.0, 0.0, 0.1);
        assert_eq!(segment_contact(beyond, 0.3, Vec3::ZERO, Vec3::X), None);
    }

    #[test]
    fn only_the_inside_end_of_a_link_moves() {
        let centre = Vec3::new(1.0, 0.0, 0.1);
        let contact = segment_contact(centre, 0.3, Vec3::ZERO, Vec3::X).expect("end inside");
        assert!(!contact.moves_tested && contact.moves_other);
        assert!(contact.push.abs_diff_eq(Vec3::new(0.0, 0.0, -0.2), 1e-6));
        let behind = Vec3::new(-0.1, 0.0, 0.0);
        let contact = segment_contact(behind, 0.3, Vec3::ZERO, Vec3::X).expect("end inside");
        assert!(contact.moves_tested && !contact.moves_other);
        assert!(contact.push.abs_diff_eq(Vec3::new(0.2, 0.0, 0.0), 1e-6));
    }

    #[test]
    fn collision_keeps_the_bottom_link_off_a_sphere_between_its_ends() {
        let sphere = CollisionSphere {
            joint: 0,
            radius: 0.45,
            offset: [0.5, 1.05, 0.05],
        };
        let template = square_with(&[sphere]);
        let mut state = ClothState::at_bind(&template, &[Mat4::IDENTITY]);
        state.collide(&template, &[Mat4::IDENTITY]);
        let (left, right) = (state.position[2], state.position[3]);
        let centre = Vec3::new(0.5, 1.05, 0.05);
        let along = (right - left).normalize();
        let closest = left + along * (centre - left).dot(along);
        assert!(closest.distance(centre) >= 0.45 - 1e-4);
        assert!(left.distance(centre) > 0.45 && right.distance(centre) > 0.45);
    }

    #[test]
    fn a_new_cloth_holds_its_bind_pose_for_its_first_frame() {
        use bevy::ecs::system::RunSystemOnce;
        let template = square();
        let mut world = World::new();
        world.init_resource::<ClothWind>();
        world.init_resource::<Assets<Mesh>>();
        let mut registry = FfxiSkinRegistry::default();
        let slot = registry.alloc_skin();
        registry.skin_mut(slot).joints.matrices[0] = Mat4::IDENTITY;
        world.insert_resource(registry);
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f32(2.5 / RETAIL_FPS));
        world.insert_resource(time);
        let shared = Mesh::new(
            bevy::mesh::PrimitiveTopology::TriangleList,
            bevy::asset::RenderAssetUsages::default(),
        );
        let shared = world.resource_mut::<Assets<Mesh>>().add(shared);
        let cloth = world
            .spawn((
                ActorCloth::new(Arc::clone(&template), slot),
                Mesh3d(shared),
                GlobalTransform::default(),
            ))
            .id();
        let mut lowest = || {
            world.run_system_once(step_actor_cloth).unwrap();
            let state = &world.get::<ActorCloth>(cloth).unwrap().state;
            state.as_ref().unwrap().position[2]
        };
        assert_eq!(lowest(), Vec3::Y);
        assert_ne!(lowest(), Vec3::Y);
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
        assert!(z.abs() > 0.7, "the faces outweigh the +y seed");
        assert!(state
            .normal
            .iter()
            .all(|n| n.z.signum() == z.signum() && n.z.abs() > 0.7));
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
    fn normals_start_from_plus_y_before_the_faces_add() {
        let template = square_with(&[]);
        let mut state = ClothState::at_bind(&template, &[Mat4::IDENTITY]);
        state.update_normals(&[]);
        assert!(state.normal.iter().all(|n| *n == Vec3::Y));
        state.update_normals(&template.triangles);
        let face = state.normal[3];
        assert!(
            face.y.abs() < 1.0 && face.y != 0.0,
            "the seed tilts a face normal: {face}"
        );
    }

    #[test]
    fn each_step_takes_two_sixtieths_from_the_gust_timer() {
        let mut wind = ClothWind {
            timer: 4.0,
            ..ClothWind::default()
        };
        wind.advance();
        assert!(!wind.gust && wind.timer == 2.0);
        wind.advance();
        assert!(wind.gust, "the timer ran out after two steps");
    }

    #[test]
    fn steps_follow_the_retail_frame_clock() {
        let mut wind = ClothWind::default();
        assert_eq!(wind.take_steps(0.5), 0);
        assert_eq!(wind.take_steps(0.5), 1);
        assert_eq!(wind.take_steps(20.0), MAX_CATCHUP_STEPS);
    }
}
