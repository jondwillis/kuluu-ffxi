//! The light that sec2 0x8F gives a new element: that of the area under its attached actor
//! (docs/charts/effects-stages-and-commands-ignored.md, "Light at the attached actor").

use super::*;
use bevy::ecs::system::SystemParam;
use kuluu_render_gfx::dat_mzb::MzbCollisionGeometry;
use kuluu_render_gfx::weather::ZoneWeather;

const MINUTES_PER_HOUR: f32 = 60.0;

/// The weather records of the zone's areas at the present Vana'diel time.
#[derive(SystemParam)]
pub struct AreaRecords<'w> {
    weather: Option<Res<'w, ZoneWeather>>,
    clock: Option<Res<'w, kuluu_render_core::vana_time::VanaClock>>,
}

impl AreaRecords<'_> {
    fn light(&self, area: u32) -> Option<Vec3> {
        let hour = kuluu_render_gfx::sun_moon::vana_sky_from_clock(self.clock.as_deref()?).hour;
        let record = self
            .weather
            .as_deref()?
            .sample_for_area(area, (hour * MINUTES_PER_HOUR) as u32)?;
        Some(Vec3::from_array(
            record.environment_light.term(record.indoors),
        ))
    }
}

/// Whether the generator or a child it can start reads the light.
fn reads_actor_light(def: &ParticleGeneratorDef, children: &[ChildFactory]) -> bool {
    def.actor_lit
        || children.iter().any(|child| {
            matches!(&child.payload, ChildPayload::Draw(draw)
                if reads_actor_light(&draw.def, &child.children))
        })
}

/// The actor that the generator at `index` is attached to, through its parents for a child.
fn attached_actor(generators: &[LiveGenerator], mut index: usize) -> Option<Entity> {
    loop {
        let g = generators.get(index)?;
        let own = g
            .origin_routine
            .or(g.expiry_origin)
            .map(|origin| origin.owner)
            .or(g.auto_owner.map(|(owner, _)| owner));
        if own.is_some() {
            return own;
        }
        index = g.parent?.0;
    }
}

/// Sets the light of each generator that reads it. `feet` gives the place of an actor and
/// `light_at` the light of the area under a place. A generator whose actor is gone keeps its
/// last light.
pub(super) fn sync(
    sim: &mut ParticleSimulator,
    feet: impl Fn(Entity) -> Option<Vec3>,
    light_at: impl Fn(Vec3) -> Option<Vec3>,
) {
    let current_area = sim.clock.environment_light;
    for index in 0..sim.generators.len() {
        let g = &sim.generators[index];
        if g.def.attach_mode == ffxi_dat::particle_gen::attach_mode::UNATTACHED
            || !reads_actor_light(&g.def, &g.child_factories)
        {
            continue;
        }
        let place = if g.at_actor_feet {
            Some(g.origin)
        } else {
            attached_actor(&sim.generators, index).and_then(&feet)
        };
        if let Some(place) = place {
            sim.generators[index].actor_light = light_at(place).or(current_area);
        }
    }
}

/// [`sync`] with the zone's own ground and weather.
pub(super) fn sync_from_zone(
    sim: &mut ParticleSimulator,
    attach: &AttachQueries,
    ground: Option<&MzbCollisionGeometry>,
    records: &AreaRecords,
) {
    sync(
        sim,
        |actor| attach.attach_caster(actor, None).map(|a| a.world),
        |feet| records.light(ground?.lighting_at(feet)?.area),
    );
}
