//! Footprint puffs that a runner leaves on snow, sand and path, and the splash of a step in
//! water.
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
//! Observed baseline on the South Gustaberg ground that the record calls sand
//! (`docs/footstep-dust-sand-paired-observation-20261212.md`): each step leaves one translucent pale tan puff at the planted foot that fades within about
//! 0.1 to 0.3 s. OFF draws none, and grass draws none.
//!
//! The footstep routine of `FFXiMain.dll` (reference recomp `f_100d4bc0`) names the step
//! generator from the terrain nibble under the actor: `0`, the nibble digit, then `00`.
//! It looks the name up in the zone DAT's footstep effect directory, so sand (nibble 3) runs
//! `0300` and a zone without that generator draws nothing. The South Gustaberg, Beaucedine
//! Glacier, West Ronfaure and Selbina zone DATs ship no grass `0200`, so grass stays bare.
//! The same routine starts `fmrk` only on nibbles 3, 4 and 8.
//!
//! The observed South Gustaberg spot is path (nibble 1) in Kuluu's collision mesh, so a step
//! there runs the zone's `0100`: a burst of 15 `hi11` elements living 60 ticks, with no `fmrk`.
//!
//! In water (nibble 9) each step runs the zone's `0900`, at the water surface, with the
//! droplet and ring generators `a901` to `a904` that it starts, for the local player and for
//! other players (docs/water-ripple-trail-step-splash-20261224.json).
//!
//! Another player's runner leaves the footmarks too
//! (docs/footmark-remote-runner-paired-survey-b64a-w98-20261227.json); its dust puff is the
//! same step's ground effect by the chart, not yet seen paired.
//!
//! A step draws only when it passes the handler's tests: the camera eye under 30 yalms, a
//! footstep group above 0, a loaded step directory and a movement type other than 3. A footmark
//! ages by the reference's mean frame time (docs/charts/effects-footmark-lifetime.md).
//!
//! In shallow water (nibble 8) a step leaves `fmrk` and runs the zone's `0800`, which starts
//! `a801` to `a804`.
//! The same handler puts `w` in place of the `0` while the actor's motion value is below 0.5
//! (docs/charts/movement-patrol-npc-gait.md, actor `+0x824`); Kuluu takes `w800` for every
//! step that is not a run.
//!
//! Not reproduced: the walking `w` variants of the other materials, an actor's own `fmrk`, the
//! wet directory, steps of non-player actors, and whether OFF removes marks already placed (Kuluu
//! lets them fade). `0900` carries a follow word and no
//! birth frame, so the reference likely moves its live ring with the actor (unobserved); Kuluu
//! leaves it where the step landed. The step cadence is the sound plugin's landing test. The
//! zone footstep assets come from [`crate::water_ripple`].

use bevy::prelude::*;
use ffxi_dat::mzb::TerrainType;

#[cfg(not(target_arch = "wasm32"))]
use crate::particle_sim::{spawn_zone_particle_generator, ParticleSimulator, ZoneGeneratorOptions};
#[cfg(not(target_arch = "wasm32"))]
use crate::scheduler_runtime::GlobalEffectDir;
use kuluu_render_core::config_values::{ConfigFieldValues, ConfigKey};

/// The Config > Misc. 2 Footstep Effects field.
pub const FOOTSTEP_EFFECTS: ConfigKey = ConfigKey::new("footstep_effects");
/// The Misc. 2 page opens on ON.
pub const FOOTSTEP_EFFECTS_INITIAL: u16 = 1;

/// The footprint generator in the global effect file's `fbib` directory.
pub const SNOW_GENERATOR: [u8; 4] = *b"fmrk";
const FOOTSTEP_EFFECT_DIR: [u8; 4] = *b"fbib";

/// The soft white puff generator in the `fefs` directory. The reference runs it on the walking
/// actor beside the footprint: one element every 20 ticks, living 60 ticks.
pub const SNOW_PUFF_GENERATOR: [u8; 4] = *b"0400";
const SNOW_PUFF_DIR: [u8; 4] = *b"fefs";

/// The dust puff generator a sand step starts from the zone DAT's footstep directory.
pub const SAND_PUFF_GENERATOR: [u8; 4] = *b"0300";

/// The dust puff generator a path step starts from the zone DAT's footstep directory.
pub const PATH_PUFF_GENERATOR: [u8; 4] = *b"0100";

/// The splash generator a water step starts from the zone DAT's footstep directory.
pub const WATER_STEP_GENERATOR: [u8; 4] = *b"0900";

/// The splash generators a shallow water step starts from the zone DAT's footstep directory:
/// running, and walking or standing.
pub const SHALLOW_STEP_GENERATOR: [u8; 4] = *b"0800";
pub const SHALLOW_WALK_STEP_GENERATOR: [u8; 4] = *b"w800";

/// Where a landing generator's definition comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneratorSource {
    /// The global effect file.
    Global,
    /// The current zone DAT's footstep effect directory.
    Zone,
}

/// One generator a landing starts: its source, directory and name.
pub type LandingGenerator = (GeneratorSource, [u8; 4], [u8; 4]);

const SNOW_LANDING_GENERATORS: [LandingGenerator; 2] = [
    (GeneratorSource::Global, FOOTSTEP_EFFECT_DIR, SNOW_GENERATOR),
    (GeneratorSource::Global, SNOW_PUFF_DIR, SNOW_PUFF_GENERATOR),
];

const SAND_LANDING_GENERATORS: [LandingGenerator; 2] = [
    (GeneratorSource::Global, FOOTSTEP_EFFECT_DIR, SNOW_GENERATOR),
    (GeneratorSource::Zone, SNOW_PUFF_DIR, SAND_PUFF_GENERATOR),
];

const PATH_LANDING_GENERATORS: [LandingGenerator; 1] =
    [(GeneratorSource::Zone, SNOW_PUFF_DIR, PATH_PUFF_GENERATOR)];

const WATER_LANDING_GENERATORS: [LandingGenerator; 1] =
    [(GeneratorSource::Zone, SNOW_PUFF_DIR, WATER_STEP_GENERATOR)];

const SHALLOW_LANDING_GENERATORS: [LandingGenerator; 2] = [
    (GeneratorSource::Global, FOOTSTEP_EFFECT_DIR, SNOW_GENERATOR),
    (GeneratorSource::Zone, SNOW_PUFF_DIR, SHALLOW_STEP_GENERATOR),
];

const SHALLOW_WALK_LANDING_GENERATORS: [LandingGenerator; 2] = [
    (GeneratorSource::Global, FOOTSTEP_EFFECT_DIR, SNOW_GENERATOR),
    (
        GeneratorSource::Zone,
        SNOW_PUFF_DIR,
        SHALLOW_WALK_STEP_GENERATOR,
    ),
];

/// The generators a landing on `terrain` starts. Terrains Kuluu draws nothing for give none.
pub fn landing_generators(terrain: TerrainType, running: bool) -> &'static [LandingGenerator] {
    match terrain {
        TerrainType::Snow => &SNOW_LANDING_GENERATORS,
        TerrainType::Sand => &SAND_LANDING_GENERATORS,
        TerrainType::Path => &PATH_LANDING_GENERATORS,
        TerrainType::DeepWater => &WATER_LANDING_GENERATORS,
        TerrainType::ShallowWater if running => &SHALLOW_LANDING_GENERATORS,
        TerrainType::ShallowWater => &SHALLOW_WALK_LANDING_GENERATORS,
        _ => &[],
    }
}

/// Updates a puff generator may wait for its first particle before it stops. Its emission
/// interval is many frames, so a generator stopped on its first update would emit nothing.
const EMIT_UPDATES: u8 = 120;

/// A foot landed on terrain at a world position, for an actor whose steps draw effects
/// ([`landing_is_drawn`]).
#[derive(Message, Debug, Clone, Copy)]
pub struct FootLanded {
    pub position: Vec3,
    pub terrain: TerrainType,
    /// Moving at the run pace.
    pub running: bool,
}

/// The camera eye distance from which an actor takes no step, in yalms
/// (docs/charts/audio-large-model-footsteps.md).
pub const STEP_EYE_RANGE_YALMS: f32 = 30.0;

/// What the reference footstep handler tests of a landing before it draws anything
/// (docs/charts/effects-footmark-lifetime.md).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepTests {
    /// Camera eye to actor, `None` without a camera.
    pub eye_yalms: Option<f32>,
    /// The footstep group of the actor's feet Info, 0 without one.
    pub footstep_group: u8,
    /// The zone's step directory is loaded.
    pub directory_loaded: bool,
    /// The actor's movement type is 3, which leaves no footmark and no ground effect
    /// (docs/charts/audio-large-model-footsteps.md).
    pub flying: bool,
}

impl StepTests {
    fn pass(self) -> bool {
        self.eye_yalms
            .is_some_and(|yalms| yalms < STEP_EYE_RANGE_YALMS)
            && self.footstep_group > 0
            && self.directory_loaded
            && !self.flying
    }
}

/// Whether an actor's landing reaches the footstep effects: a landing of a player, the local
/// one included, that passes `step`.
pub fn landing_is_drawn(player: bool, step: StepTests) -> bool {
    player && step.pass()
}

/// Where a landing's generators start: a water step on the water surface over the feet, any
/// other at the feet.
#[cfg(not(target_arch = "wasm32"))]
pub fn landing_origin(step: FootLanded, water_surface: Option<f32>) -> Vec3 {
    if step.terrain == TerrainType::DeepWater {
        crate::water_ripple::water_point(step.position, water_surface)
    } else {
        step.position
    }
}

/// Whether Footstep Effects is ON. An unset field shows its initial value, ON.
pub fn footstep_effects_on(values: Option<&ConfigFieldValues>) -> bool {
    values.is_none_or(|v| v.get_or(FOOTSTEP_EFFECTS, FOOTSTEP_EFFECTS_INITIAL) != 0)
}

/// Whether a landing on `terrain` leaves a puff.
pub fn leaves_mark(effects_on: bool, terrain: TerrainType) -> bool {
    effects_on && !landing_generators(terrain, true).is_empty()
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
    zone: Option<Res<crate::water_ripple::ZoneRippleAssets>>,
    geometry: Option<Res<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>>,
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
    let global = global.as_deref().map(|g| &g.assets);
    let zone = zone.as_deref().and_then(|z| z.assets()).map(|a| &**a);
    for step in landed.read() {
        if !leaves_mark(on, step.terrain) {
            continue;
        }
        let origin = landing_origin(
            *step,
            geometry.as_deref().and_then(|geometry| {
                geometry.water_surface_nearest(step.position.xz(), step.position.y)
            }),
        );
        for &(source, directory, name) in landing_generators(step.terrain, step.running) {
            let (assets, fallback) = match source {
                GeneratorSource::Global => (global, None),
                GeneratorSource::Zone => (zone, global),
            };
            let Some(assets) = assets else { continue };
            let Some(def) = assets.particle_def(directory, &name) else {
                continue;
            };
            let spawned = spawn_zone_particle_generator(
                *def,
                assets,
                fallback,
                origin,
                ZoneGeneratorOptions {
                    directory,
                    name: Some(name),
                    at_actor_feet: true,
                    ..default()
                },
                &mut meshes,
                &mut mats,
                &mut images,
                &mut sim,
                &mut commands,
            );
            if let Some(mesh) = spawned {
                if name == SNOW_GENERATOR {
                    sim.age_by_mean_frame_time(mesh);
                }
                live.emitting.push((mesh, EMIT_UPDATES));
            }
        }
    }
}

/// Baseline footprint puffs on snow, sand and path, and the water step splash. Omit it from the viewer composition to draw none.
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
                    .run_if(kuluu_render_core::view_camera::in_game)
                    .after(crate::audio::footstep::emit_motion_footsteps)
                    .before(crate::particle_sim::tick_particle_simulator),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snow_sand_and_path_with_the_setting_on_leave_a_mark() {
        assert!(leaves_mark(true, TerrainType::Snow));
        assert!(leaves_mark(true, TerrainType::Sand));
        assert!(!leaves_mark(false, TerrainType::Snow));
        assert!(!leaves_mark(false, TerrainType::Sand));
        assert!(leaves_mark(true, TerrainType::Path));
        assert!(!leaves_mark(false, TerrainType::Path));
        for bare in [TerrainType::Grass, TerrainType::Stone, TerrainType::Object] {
            assert!(!leaves_mark(true, bare), "{bare:?}");
        }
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
        assert_eq!(
            landing_generators(TerrainType::Snow, true),
            &[
                (GeneratorSource::Global, *b"fbib", *b"fmrk"),
                (GeneratorSource::Global, *b"fefs", *b"0400"),
            ]
        );
    }

    #[test]
    fn a_sand_landing_starts_the_footprint_and_the_zone_dust_puff() {
        assert_eq!(
            landing_generators(TerrainType::Sand, true),
            &[
                (GeneratorSource::Global, *b"fbib", *b"fmrk"),
                (GeneratorSource::Zone, *b"fefs", *b"0300"),
            ]
        );
    }

    #[test]
    fn a_path_landing_starts_only_the_zone_dust_puff() {
        assert_eq!(
            landing_generators(TerrainType::Path, true),
            &[(GeneratorSource::Zone, *b"fefs", *b"0100")]
        );
    }

    #[test]
    fn a_water_landing_starts_only_the_zone_water_step() {
        assert_eq!(
            landing_generators(TerrainType::DeepWater, true),
            &[(GeneratorSource::Zone, *b"fefs", *b"0900")]
        );
        assert!(leaves_mark(true, TerrainType::DeepWater));
        assert!(!leaves_mark(false, TerrainType::DeepWater));
    }

    #[test]
    fn a_shallow_water_landing_starts_the_run_or_walk_splash() {
        assert_eq!(
            landing_generators(TerrainType::ShallowWater, true),
            &[
                (GeneratorSource::Global, *b"fbib", *b"fmrk"),
                (GeneratorSource::Zone, *b"fefs", *b"0800"),
            ]
        );
        assert_eq!(
            landing_generators(TerrainType::ShallowWater, false),
            &[
                (GeneratorSource::Global, *b"fbib", *b"fmrk"),
                (GeneratorSource::Zone, *b"fefs", *b"w800"),
            ]
        );
        assert!(leaves_mark(true, TerrainType::ShallowWater));
        assert!(!leaves_mark(false, TerrainType::ShallowWater));
    }

    #[test]
    fn a_water_step_starts_at_the_water_surface_and_a_dry_one_at_the_feet() {
        let position = Vec3::new(4.0, -1.0, 7.0);
        let water = FootLanded {
            position,
            terrain: TerrainType::DeepWater,
            running: true,
        };
        assert_eq!(landing_origin(water, Some(-0.5)), Vec3::new(4.0, -0.5, 7.0));
        assert_eq!(landing_origin(water, None), position);
        let sand = FootLanded {
            position,
            terrain: TerrainType::Sand,
            running: true,
        };
        assert_eq!(landing_origin(sand, Some(-0.5)), position);
    }

    const NEAR_STEP: StepTests = StepTests {
        eye_yalms: Some(8.0),
        footstep_group: 1,
        directory_loaded: true,
        flying: false,
    };

    #[test]
    fn a_players_step_draws_only_when_it_passes_the_handler_tests() {
        assert!(landing_is_drawn(true, NEAR_STEP));
        assert!(!landing_is_drawn(false, NEAR_STEP));
        for step in [
            StepTests {
                eye_yalms: Some(STEP_EYE_RANGE_YALMS),
                ..NEAR_STEP
            },
            StepTests {
                eye_yalms: None,
                ..NEAR_STEP
            },
            StepTests {
                footstep_group: 0,
                ..NEAR_STEP
            },
            StepTests {
                directory_loaded: false,
                ..NEAR_STEP
            },
            StepTests {
                flying: true,
                ..NEAR_STEP
            },
        ] {
            assert!(!landing_is_drawn(true, step), "{step:?}");
        }
    }

    const SELBINA_ZONE: u16 = 248;

    // Retail-byte guard (skips without an install): the water step generator of Selbina's
    // footstep directory with the generators it starts.
    #[test]
    fn real_dat_selbina_water_step_starts_its_droplets_and_rings() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let file_id = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(SELBINA_ZONE).unwrap();
        let bytes = std::fs::read(root.resolve(file_id).unwrap().path_under(&root)).unwrap();
        let assets = crate::water_ripple::footstep_effect_assets(&bytes).expect("footstep dir");
        let step = assets
            .particle_def(SNOW_PUFF_DIR, b"0900")
            .expect("0900 in fses/fefs");
        assert_eq!(&step.mesh_id, b"asi2");
        assert_eq!(step.attach_eid, 53, "the water-surface reference point");
        assert_eq!(step.max_life_frames, 20.0);
        assert_eq!(step.particles_per_emission, 0, "one element per emission");
        assert!(!step.auto_run, "the footstep routine starts it");
        assert_eq!(
            step.immediate_generators[..2],
            [Some(*b"a902"), Some(*b"a904")]
        );
        assert_eq!(step.child_generator, Some(*b"a901"));
        for name in [b"a901", b"a902", b"a903", b"a904"] {
            assert!(
                assets.particle_def(SNOW_PUFF_DIR, name).is_some(),
                "{name:?}"
            );
        }
    }

    const SOUTH_GUSTABERG_ZONE: u16 = 107;

    // Retail-byte guard (skips without an install): South Gustaberg's footstep directory holds
    // the sand and path puffs and no grass generator.
    #[test]
    fn real_dat_south_gustaberg_holds_the_sand_and_path_puffs_and_no_grass_puff() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let file_id = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(SOUTH_GUSTABERG_ZONE).unwrap();
        let bytes = std::fs::read(root.resolve(file_id).unwrap().path_under(&root)).unwrap();
        let assets = crate::water_ripple::footstep_effect_assets(&bytes).expect("footstep dir");
        let (dir, def) = assets
            .particle_def_scoped(SNOW_PUFF_DIR, &SAND_PUFF_GENERATOR)
            .expect("0300 in fses/fefs");
        assert_eq!(dir, SNOW_PUFF_DIR);
        assert_eq!(&def.mesh_id, b"hit7");
        assert_eq!(def.max_life_frames, 5.0);
        assert_eq!(def.particles_per_emission, 0, "one element per emission");
        assert!(!def.auto_run, "the footstep routine starts it");
        assert!(assets.particle_def_scoped(SNOW_PUFF_DIR, b"0200").is_none());
        let (_, path) = assets
            .particle_def_scoped(SNOW_PUFF_DIR, &PATH_PUFF_GENERATOR)
            .expect("0100 in fses/fefs");
        assert_eq!(&path.mesh_id, b"hi11");
        assert_eq!(path.max_life_frames, 60.0);
        assert_eq!(path.particles_per_emission, 14, "a burst of 15 elements");
        assert!(!path.auto_run, "the footstep routine starts it");
    }

    #[test]
    fn omitting_the_plugin_leaves_no_system() {
        let mut app = App::new();
        app.add_message::<FootLanded>();
        assert!(!app.world().contains_resource::<LiveFootmarks>());
    }
}
