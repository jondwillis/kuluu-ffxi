//! The update command 0x53: the visible share of a box around the element sets its alpha
//! (docs/charts/effects-stages-and-commands-ignored.md, "Hidden share of a glow").

use super::*;
use kuluu_render_gfx::visible_share::{ShareBox, ShareKey, VisibleShares};

/// Sets the alpha factor of each element of `g`. An element without an answer takes the last
/// share of its generator, and a generator without one draws nothing.
pub(super) fn apply(g: &mut LiveGenerator, share_of: impl Fn(u64) -> Option<f32>) {
    let Some(rule) = g.def.occlusion_box else {
        return;
    };
    for p in &mut g.particles {
        let answer = share_of(p.birth_order);
        g.last_share = answer.or(g.last_share);
        p.occlusion_alpha = Some(rule.alpha(g.last_share.unwrap_or(0.0)));
    }
}

/// Draws the elements of `g` as if nothing hides them.
fn clear(g: &mut LiveGenerator) {
    if g.def.occlusion_box.is_some() {
        for p in &mut g.particles {
            p.occlusion_alpha = None;
        }
    }
}

/// The box of each element of `g`, where this frame draws it.
pub(super) fn boxes<'a>(
    g: &'a LiveGenerator,
    clock: &'a CelestialClock,
) -> impl Iterator<Item = (ShareKey, ShareBox)> + 'a {
    g.def.occlusion_box.into_iter().flat_map(move |rule| {
        g.drawn_elements().iter().map(move |p| {
            let centre = g
                .entity_world
                .transform_point(particle_draw(g, p, clock).world);
            (
                (g.entity, p.birth_order),
                ShareBox {
                    centre,
                    half_size: rule.half_size,
                },
            )
        })
    })
}

/// Runs before `sync_particle_meshes`, which draws with the factors.
pub fn apply_visible_shares(
    mut sim: ResMut<ParticleSimulator>,
    shares: Option<Res<VisibleShares>>,
) {
    let Some(shares) = shares else {
        return;
    };
    for g in &mut sim.generators {
        if shares.answering() {
            let entity = g.entity;
            apply(g, |number| shares.share((entity, number)));
        } else {
            clear(g);
        }
    }
}

/// Runs after `sync_particle_meshes`, which places the generators for this frame.
pub fn request_visible_shares(sim: Res<ParticleSimulator>, shares: Option<ResMut<VisibleShares>>) {
    if let Some(mut shares) = shares {
        shares.request(sim.generators.iter().flat_map(|g| boxes(g, &sim.clock)));
    }
}
