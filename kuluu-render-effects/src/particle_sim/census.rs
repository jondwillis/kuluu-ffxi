//! A read-only count of the live particle generators, grouped by generator chunk id.
//!
//! This is harness support only. It reads the simulator state and changes nothing. The agent
//! socket `particle_census` command reports it so a paired trial can compare per-generator
//! element counts with the reference control-port census (`scripts/reference_particle_census.py`).

use bevy::prelude::*;
use ffxi_dat::particle_gen::ParticleBlend;

use super::{
    depth_scale, draw_basis_matrix, draw_distance_alpha, draw_distance_radius, drawn_alpha,
    element_orient, element_view, flipbook_template, is_axial_camera_billboard, particle_draw,
    particle_frame, particle_world, CelestialClock, LiveGenerator, ParticleSimulator,
};

/// How a generator was started. The census groups generators of different kinds separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GeneratorKind {
    /// A zone or weather generator spawned from a static chunk of the zone DAT.
    Zone,
    /// A generator that a routine Particle stage started.
    Routine,
    /// A generator that an actor auto-run start began.
    Actor,
    /// A child or expiry generator. It carries the id and directory of its def.
    Unlabelled,
}

impl GeneratorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Zone => "zone",
            Self::Routine => "routine",
            Self::Actor => "actor",
            Self::Unlabelled => "unlabelled",
        }
    }
}

/// The DAT chunk a zone generator was spawned from: its directory and its own four-char id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkLabel {
    pub directory: [u8; 4],
    pub name: [u8; 4],
}

/// One census row: every live generator that shares a kind, directory and id.
///
/// Positions are in the FFXI frame (Bevy `x`, `-y`, `-z`), so they compare directly with
/// reference coordinates and `!pos` values.
#[derive(Clone, Debug, PartialEq)]
pub struct GeneratorCensus {
    pub id: [u8; 4],
    /// The parent directory id, or `[0; 4]` when the spawn site does not record one.
    pub directory: [u8; 4],
    pub kind: GeneratorKind,
    pub instances: usize,
    /// Instances that can still emit: not stopped and not culled by camera distance.
    pub emitting: usize,
    pub live_particles: usize,
    /// The newest live particle (smallest age) of the first instance that has one, in world space.
    pub first_particle_world: Option<Vec3>,
    /// The same particle relative to its generator origin.
    pub first_particle_local: Option<Vec3>,
    /// The origin of the first instance.
    pub first_origin: Vec3,
    /// The yaw of the first instance's attachment frame, in radians about Bevy `+y`. It is the
    /// rotation a follow-facing generator takes from its actor.
    pub first_frame_yaw: f32,
    /// Every live particle of every instance, newest first.
    pub elements: Vec<CensusElement>,
}

/// One live particle as the census sees it. Positions use the FFXI frame like [`GeneratorCensus`].
#[derive(Clone, Debug, PartialEq)]
pub struct CensusElement {
    /// The owning instance's position among the row's instances.
    pub instance: usize,
    /// The particle's slot in its generator's list, which is spawn order.
    pub index: usize,
    pub age_frames: f32,
    pub remaining_frames: f32,
    pub world: Vec3,
    pub local: Vec3,
    /// The sec3 0x2E distance fade the draw applies to this element's alpha, 1.0 for a
    /// generator with no 0x2E. `None` before the first draw frame has given a camera.
    pub distance_alpha: Option<f32>,
    /// False when the fade is zero and the draw skips the element. `None` without a camera.
    pub drawn: Option<bool>,
    /// The generator's 0x2E near and far distances, when it has them.
    pub fade_near_far: Option<(f32, f32)>,
    /// The bounding-radius term added to the camera distance: the linked resource's half
    /// extent after this element's scale. Zero for a generator with no linked mesh.
    pub fade_radius: f32,
    /// The sec3 0x27/0x28 UV-translate this element adds to its template UVs.
    pub uv: Vec2,
    /// The per-axis scale the mesh rebuild applies to the element's template: x and y from
    /// the element scale, z from the depth-axis rule, each times the generator's model fit.
    /// The reference counterpart is the element scale vector before the model fit.
    pub scale: Vec3,
    /// The scale of the transform the element's mesh inherits from its parent entity, such
    /// as an actor root. The drawn size is `scale` times this.
    pub parent_scale: Vec3,
    /// The texture-factor colour and drawn alpha of the element, before lighting.
    pub factor: Vec4,
    /// The columns of the element's final world matrix in the FFXI frame: the mesh-local x, y and
    /// z axes after scale, the billboard or spin rotation and the parent transform. A mesh-local
    /// axis is a DAT-frame template axis, like a reference draw-log world matrix column. The
    /// Bevy to FFXI map is `(x, -y, -z)`, a rotation, so it never flips handedness.
    pub world_axes: [Vec3; 3],
    /// The same axes in the camera view basis (x right, y up, z behind the view direction, the
    /// reference view-space convention). `None` before the first draw frame has given a camera.
    pub view_axes: Option<[Vec3; 3]>,
    /// The entity the starting routine ran on, such as a caster or a Luopan. `None` for a zone
    /// generator.
    pub owner: Option<Entity>,
    /// The generator's model fit, which `scale` already includes.
    pub model_fit: Vec3,
    /// The element draws as a ground projection (`ParticleGeneratorDef::zone_projected`).
    pub projected: bool,
    /// The blend that composites the element over the scene: the ground blend when projected.
    pub blend: ParticleBlend,
    /// The least and greatest vertex alpha of the drawn template, before lighting; 1.0 is the
    /// DAT byte 0x80. `None` for a template with no vertices.
    pub vertex_alpha: Option<(f32, f32)>,
}

/// The fade fields of one element, from the same computation the mesh rebuild uses.
fn distance_fade(
    g: &LiveGenerator,
    clock: &CelestialClock,
    p: &super::Particle,
    cam_pos: Option<Vec3>,
) -> (Option<f32>, f32) {
    let draw = particle_draw(g, p, clock);
    let world = g.entity_world.transform_point(draw.world);
    let alpha = cam_pos.map(|cam| draw_distance_alpha(g, &draw, world, cam));
    (alpha, draw_distance_radius(g, &draw))
}

/// The newest particle: the smallest age, with a later spawn slot winning a tie.
fn newest_index(g: &LiveGenerator) -> Option<usize> {
    g.particles
        .iter()
        .enumerate()
        .min_by(|(ia, a), (ib, b)| a.age_frames.total_cmp(&b.age_frames).then(ib.cmp(ia)))
        .map(|(i, _)| i)
}

fn ffxi_frame(v: Vec3) -> Vec3 {
    Vec3::new(v.x, -v.y, -v.z)
}

pub(super) fn label(g: &LiveGenerator) -> (GeneratorKind, [u8; 4], [u8; 4]) {
    if let Some(chunk) = g.chunk_label {
        (GeneratorKind::Zone, chunk.directory, chunk.name)
    } else if let Some(chunk) = g.child_label {
        (GeneratorKind::Unlabelled, chunk.directory, chunk.name)
    } else if let Some(origin) = g.origin_routine {
        (
            GeneratorKind::Routine,
            g.def_directory,
            g.linked_id.unwrap_or(origin.gen_id),
        )
    } else if let Some((_, id)) = g.auto_owner {
        (GeneratorKind::Actor, g.def_directory, id)
    } else {
        (GeneratorKind::Unlabelled, [0; 4], [0; 4])
    }
}

/// True when `filter` names the generator id or its directory.
fn matches(filter: Option<[u8; 4]>, directory: [u8; 4], id: [u8; 4]) -> bool {
    filter.is_none_or(|f| f == id || f == directory)
}

impl ParticleSimulator {
    /// Count the live generators, grouped by kind, directory and id, in first-seen order.
    ///
    /// Element fade fields use the camera of the last `sync_particle_meshes` frame.
    ///
    /// `filter` keeps only rows whose id or directory equals it, so `wata` selects every
    /// generator in the `effe/wata` directory and `wta4` selects one generator id.
    pub fn generator_census(&self, filter: Option<[u8; 4]>) -> Vec<GeneratorCensus> {
        let mut rows: Vec<GeneratorCensus> = Vec::new();
        for g in &self.generators {
            let (kind, directory, id) = label(g);
            if !matches(filter, directory, id) {
                continue;
            }
            let origin = g.entity_world.transform_point(g.origin);
            let idx = match rows
                .iter()
                .position(|r| r.kind == kind && r.directory == directory && r.id == id)
            {
                Some(i) => i,
                None => {
                    rows.push(GeneratorCensus {
                        id,
                        directory,
                        kind,
                        instances: 0,
                        emitting: 0,
                        live_particles: 0,
                        first_particle_world: None,
                        first_particle_local: None,
                        first_origin: ffxi_frame(origin),
                        first_frame_yaw: g.frame_rot.to_euler(EulerRot::YXZ).0,
                        elements: Vec::new(),
                    });
                    rows.len() - 1
                }
            };
            let row = &mut rows[idx];
            row.instances += 1;
            if !g.stopped && !g.emit_culled {
                row.emitting += 1;
            }
            row.live_particles += g.particles.len();
            if row.first_particle_world.is_none() {
                if let Some(p) = newest_index(g).map(|i| &g.particles[i]) {
                    let world = particle_world(g, p);
                    row.first_particle_world = Some(ffxi_frame(world));
                    row.first_particle_local = Some(ffxi_frame(world - origin));
                }
            }
            let instance = row.instances - 1;
            row.elements
                .extend(g.particles.iter().enumerate().map(|(index, p)| {
                    let world = particle_world(g, p);
                    let (distance_alpha, fade_radius) =
                        distance_fade(g, &self.clock, p, self.camera_pos);
                    let draw = particle_draw(g, p, &self.clock);
                    let axial = is_axial_camera_billboard(g);
                    let z = depth_scale(g, axial, &draw);
                    let scale = draw.scale.extend(z) * particle_frame(g, p).model_fit;
                    let cam = element_view(
                        g,
                        self.camera_rot.unwrap_or(Quat::IDENTITY),
                        self.camera_pos.unwrap_or(Vec3::ZERO),
                    );
                    let eye = if g.actor_local {
                        g.entity_world.affine().inverse().transform_point3(cam.pos)
                    } else {
                        cam.pos
                    };
                    let draw_basis = draw_basis_matrix(g, cam.rot);
                    let orient = element_orient(g, p, &draw, cam, eye, draw_basis, axial);
                    let bevy_axes = [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| {
                        g.entity_world
                            .affine()
                            .transform_vector3(orient.element(axis, scale))
                    });
                    let view_axes = self
                        .camera_rot
                        .map(|rot| bevy_axes.map(|a| rot.inverse() * a));
                    CensusElement {
                        instance,
                        index,
                        age_frames: p.age_frames,
                        remaining_frames: p.life_frames - p.age_frames,
                        world: ffxi_frame(world),
                        local: ffxi_frame(world - origin),
                        distance_alpha,
                        drawn: distance_alpha.map(|m| m != 0.0),
                        fade_near_far: g.def.draw_distance_near.zip(g.def.draw_distance_far),
                        fade_radius,
                        uv: p.uv,
                        scale,
                        parent_scale: g.entity_world.scale(),
                        factor: draw
                            .factor_rgb
                            .extend(drawn_alpha(&draw, distance_alpha.unwrap_or(1.0))),
                        world_axes: bevy_axes.map(ffxi_frame),
                        view_axes,
                        owner: g.origin_routine.map(|o| o.owner),
                        model_fit: g.model_fit,
                        projected: g.def.zone_projected,
                        blend: if g.def.zone_projected {
                            g.def.ground_blend()
                        } else {
                            g.def.blend
                        },
                        vertex_alpha: flipbook_template(g, draw.flipbook_frame)
                            .colors
                            .iter()
                            .map(|c| (c.w, c.w))
                            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))),
                    }
                }));
        }
        for row in &mut rows {
            row.elements.sort_by(|a, b| {
                a.age_frames
                    .total_cmp(&b.age_frames)
                    .then(b.index.cmp(&a.index))
            });
        }
        rows
    }
}
