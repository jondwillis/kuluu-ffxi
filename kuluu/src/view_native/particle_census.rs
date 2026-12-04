//! Answers the agent socket `particle_census` command from the live particle simulator.
//!
//! The socket decoder posts a request on the shared debug control and waits. This system
//! reads `ParticleSimulator` once per new request and posts the reply. It never changes
//! simulator state.

use bevy::diagnostic::FrameCount;
use bevy::prelude::*;
use kuluu_render::particle_sim::{GeneratorCensus, ParticleSimulator};
use kuluu_session::debug_control::{ParticleCensusReply, ParticleCensusRow};

fn chunk_text(id: [u8; 4]) -> String {
    String::from_utf8_lossy(&id).into_owned()
}

fn census_row(row: &GeneratorCensus) -> ParticleCensusRow {
    ParticleCensusRow {
        id: chunk_text(row.id),
        directory: (row.directory != [0; 4]).then(|| chunk_text(row.directory)),
        kind: row.kind.as_str().to_owned(),
        instances: row.instances,
        emitting: row.emitting,
        live_particles: row.live_particles,
        first_particle_world: row.first_particle_world.map(|v| v.to_array()),
        first_particle_local: row.first_particle_local.map(|v| v.to_array()),
        origin: row.first_origin.to_array(),
    }
}

pub(crate) fn answer_particle_census_from_socket(
    handle: Option<Res<super::DebugControlHandle>>,
    sim: Option<Res<ParticleSimulator>>,
    frame: Option<Res<FrameCount>>,
    mut last_seq: Local<u64>,
) {
    let Some(handle) = handle else {
        return;
    };
    let (seq, filter) = match handle.0.lock() {
        Ok(ctrl) => ctrl.particle_census_request(),
        Err(_) => return,
    };
    if seq == *last_seq {
        return;
    }
    *last_seq = seq;
    let generators = sim.map_or_else(Vec::new, |sim| {
        sim.generator_census(filter)
            .iter()
            .map(census_row)
            .collect()
    });
    let reply = ParticleCensusReply {
        seq,
        frame: frame.map_or(0, |f| f.0),
        generators,
    };
    let Ok(mut ctrl) = handle.0.lock() else {
        return;
    };
    ctrl.post_particle_census(reply);
}
