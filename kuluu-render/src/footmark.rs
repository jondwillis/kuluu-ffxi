//! White footprint puffs that a runner leaves on snow.
//!
//! Observed baseline (pinned reference 4cb22de, game 30261102_0, baseline profile,
//! Beaucedine Glacier, 4.5 s run east): with Config > Misc. 2 Footstep Effects ON, small white
//! puffs appear on the snow behind the runner and fade. With it OFF there are none.
//!
//! The reference census shows the dark footprint decal as generator `fmrk` of directory `fbib` live while the runner
//! moves, one element every 20 ticks that lives 180 ticks. That generator is in the global
//! effect file (ROM/0/0.DAT), not in the zone DAT. The puff stays where the foot landed, so
//! Kuluu places it in the world rather than on the actor.
//!
//! The white puff is generator `0400` of directory `fefs`, one element every 20 ticks living 60.
//!
//! Not reproduced: terrains other than snow, the wet directory, steps of other actors, and
//! whether OFF removes marks already placed (Kuluu lets them fade). The step cadence is the
//! sound plugin's landing test, which covers the local player only.

use bevy::prelude::*;
use ffxi_dat::mzb::TerrainType;

use crate::hud::config_page::{ConfigFieldValues, ConfigKey};
#[cfg(not(target_arch = "wasm32"))]
use crate::particle_sim::{spawn_zone_particle_generator, ParticleSimulator, ZoneGeneratorOptions};
#[cfg(not(target_arch = "wasm32"))]
use crate::scheduler_runtime::GlobalEffectDir;

/// The Config > Misc. 2 Footstep Effects field.
pub const FOOTSTEP_EFFECTS: ConfigKey = ConfigKey::new("footstep_effects");

/// The footprint generator in the global effect file's `fbib` directory.
pub const SNOW_GENERATOR: [u8; 4] = *b"fmrk";
const FOOTSTEP_EFFECT_DIR: [u8; 4] = *b"fbib";

/// The soft white puff generator in the `fefs` directory. The reference runs it on the walking
/// actor beside the footprint: one element every 20 ticks, living 60 ticks.
pub const SNOW_PUFF_GENERATOR: [u8; 4] = *b"0400";
const SNOW_PUFF_DIR: [u8; 4] = *b"fefs";

/// The generators one snow landing starts: directory and name.
const SNOW_LANDING_GENERATORS: [([u8; 4], [u8; 4]); 2] = [
    (FOOTSTEP_EFFECT_DIR, SNOW_GENERATOR),
    (SNOW_PUFF_DIR, SNOW_PUFF_GENERATOR),
];

/// Updates a puff generator may wait for its first particle before it stops. Its emission
/// interval is many frames, so a generator stopped on its first update would emit nothing.
const EMIT_UPDATES: u8 = 120;

/// A foot of the local player landed on terrain at a world position.
#[derive(Message, Debug, Clone, Copy)]
pub struct FootLanded {
    pub position: Vec3,
    pub terrain: TerrainType,
}

/// Whether Footstep Effects is ON. An unset field shows its initial value, ON.
pub fn footstep_effects_on(values: Option<&ConfigFieldValues>) -> bool {
    values.is_none_or(|v| v.get(FOOTSTEP_EFFECTS) != 0)
}

/// Whether a landing on `terrain` leaves a puff.
pub fn leaves_mark(effects_on: bool, terrain: TerrainType) -> bool {
    effects_on && terrain == TerrainType::Snow
}

/// Puff generators still inside their emitting window, with the updates left.
#[derive(Resource, Default)]
pub struct LiveFootmarks {
    emitting: Vec<(Entity, u8)>,
}

#[cfg(not(target_arch = "wasm32"))]
fn place_footmarks(
    mut landed: MessageReader<FootLanded>,
    values: Option<Res<ConfigFieldValues>>,
    global: Option<Res<GlobalEffectDir>>,
    mut live: ResMut<LiveFootmarks>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<crate::ffxi_particle_material::FfxiParticleMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut sim: ResMut<ParticleSimulator>,
    mut commands: Commands,
) {
    live.emitting.retain_mut(|(mesh, left)| {
        *left = left.saturating_sub(1);
        if sim.generator_drawn_by_has_particles(*mesh) {
            *left = 0;
        }
        if *left == 0 {
            sim.stop_generator_drawn_by(*mesh);
        }
        *left > 0
    });
    let on = footstep_effects_on(values.as_deref());
    let assets = global.as_deref().map(|g| &g.assets);
    for step in landed.read() {
        if !leaves_mark(on, step.terrain) {
            continue;
        }
        let Some(assets) = assets else { continue };
        for (directory, name) in SNOW_LANDING_GENERATORS {
            let Some(def) = assets.particle_def(directory, &name) else {
                continue;
            };
            let spawned = spawn_zone_particle_generator(
                *def,
                assets,
                None,
                step.position,
                ZoneGeneratorOptions {
                    directory,
                    name: Some(name),
                    ..default()
                },
                &mut meshes,
                &mut mats,
                &mut images,
                &mut sim,
                &mut commands,
            );
            if let Some(mesh) = spawned {
                live.emitting.push((mesh, EMIT_UPDATES));
            }
        }
    }
}

/// Baseline footprint puffs on snow. Omit it from the viewer composition to draw none.
#[cfg(not(target_arch = "wasm32"))]
pub struct FootmarkPlugin;

#[cfg(not(target_arch = "wasm32"))]
impl Plugin for FootmarkPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<FootLanded>()
            .init_resource::<LiveFootmarks>()
            .add_systems(
                Update,
                place_footmarks
                    .run_if(crate::camera::in_game)
                    .after(crate::audio::footstep::emit_self_footsteps)
                    .before(crate::particle_sim::tick_particle_simulator),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_snow_with_the_setting_on_leaves_a_mark() {
        assert!(leaves_mark(true, TerrainType::Snow));
        assert!(!leaves_mark(false, TerrainType::Snow));
        assert!(!leaves_mark(true, TerrainType::Sand));
    }

    #[test]
    fn an_unset_field_is_on_and_zero_is_off() {
        assert!(footstep_effects_on(None));
        let mut v = ConfigFieldValues::default();
        assert!(footstep_effects_on(Some(&v)));
        v.set(FOOTSTEP_EFFECTS, 0);
        assert!(!footstep_effects_on(Some(&v)));
        v.set(FOOTSTEP_EFFECTS, 1);
        assert!(footstep_effects_on(Some(&v)));
    }

    #[test]
    fn a_snow_landing_starts_the_footprint_and_the_white_puff() {
        let names: Vec<_> = SNOW_LANDING_GENERATORS.iter().map(|(_, n)| *n).collect();
        assert_eq!(names, vec![*b"fmrk", *b"0400"]);
    }

    #[test]
    fn omitting_the_plugin_leaves_no_system() {
        let mut app = App::new();
        app.add_message::<FootLanded>();
        assert!(!app.world().contains_resource::<LiveFootmarks>());
    }
}
