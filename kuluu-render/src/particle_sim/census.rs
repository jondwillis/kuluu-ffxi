//! A read-only count of the live particle generators, grouped by generator chunk id.
//!
//! This is harness support only. It reads the simulator state and changes nothing. The agent
//! socket `particle_census` command reports it so a paired trial can compare per-generator
//! element counts with the reference control-port census (`scripts/reference_particle_census.py`).

use bevy::prelude::*;

use super::{particle_world, LiveGenerator, ParticleSimulator};

/// How a generator was started. The census groups generators of different kinds separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GeneratorKind {
    /// A zone or weather generator spawned from a static chunk of the zone DAT.
    Zone,
    /// A generator that a routine Particle stage started.
    Routine,
    /// A generator that an actor auto-run start began.
    Actor,
    /// A generator with no recorded chunk id, for example a child generator.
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

fn label(g: &LiveGenerator) -> (GeneratorKind, [u8; 4], [u8; 4]) {
    if let Some(chunk) = g.chunk_label {
        (GeneratorKind::Zone, chunk.directory, chunk.name)
    } else if let Some(origin) = g.origin_routine {
        (GeneratorKind::Routine, [0; 4], origin.gen_id)
    } else if let Some((_, id)) = g.auto_owner {
        (GeneratorKind::Actor, [0; 4], id)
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
                    CensusElement {
                        instance,
                        index,
                        age_frames: p.age_frames,
                        remaining_frames: p.life_frames - p.age_frames,
                        world: ffxi_frame(world),
                        local: ffxi_frame(world - origin),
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
