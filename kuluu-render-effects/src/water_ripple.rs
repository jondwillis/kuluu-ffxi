//! The ripple ring around an actor that stands or wades in water.
//!
//! Observed baseline (pinned reference 4cb22de, game 30261102_0, baseline profile, Selbina
//! sea edge): two characters standing in the surf each show soft concentric rings at their
//! feet. A new ring starts about once a second, grows outward and fades, and two or three
//! rings are in flight at once. The rings stay for as long as the character stands there.
//!
//! The footstep routine of `FFXiMain.dll` (reference recomp `f_100d4bc0`) owns the ring.
//! Each frame it reads the terrain nibble of the floor under the actor:
//!
//! - On nibble 9, within 30 yalms of the camera, it starts the generator `i900` once. It finds
//!   `i900` in the zone DAT's footstep directory, the same `fses` directory that holds the
//!   step sounds, and attaches it to the actor. The generator then emits on its own.
//!   `i900` carries the birth-frame flag, so each ring stays where it was born and a runner
//!   leaves a trail (docs/water-ripple-trail-step-splash-20261224.json).
//! - On any other nibble it destroys that generator.
//!
//! The routine does not test motion, so the ring also runs while the actor moves through
//! the water.
//!
//! The start is tried once for each entry into water, and only within 30 yalms of the camera.
//! It fails when the actor's footstep effects are not loaded yet, and they load on the
//! actor's first frame within that range. So another actor that already stands in water when
//! first seen there gets no ring until it steps out and in
//! (docs/model-scale-water-ring-paired-check-implement-084c-w399-20261225.json). The own
//! character did get its ring in that observation; why is unread.
//!
//! The game data supplies the ring's look and cadence: `i900` emits the `asi1`
//! ring mesh every 30 frames, each element lives 90 frames, scales up and fades on its
//! alpha track, and the generator stops drawing beyond 20 yalms.
//!
//! [`ffxi_dat::mzb::TerrainType`] calls nibble 9 `DeepWater`, a name taken from XIM. The
//! reference spot is wadeable surf, so that name does not mean the water is too deep to
//! stand in.
//!
//! Config > Misc. 2 Footstep Effects gates the ring: with it OFF the reference starts no `i900`
//! (census of the Selbina pier, OFF then ON). The ring is the same standing or running.
//!
//! The model decides which actor gets a ring; its kind (player, Trust, pet, monster, NPC) does
//! not. A flying model gets none, and neither does a model that names no footstep material, such
//! as Trust Shantotto. An equipped look takes the material of its feet model
//! (docs/ripple-actor-gate-and-large-fade-radius-static-implement-084c-w382-20261225.json; only
//! the player and Shantotto rows of that record are observed). Kuluu reads no Info for a chocobo
//! and keeps its ring.
//!
//! While event opcode 0x61 holds the routine stopped, a ring neither starts nor stops
//! (docs/charts/npc-event-opcodes-stepped-over.md).
//!
//! Not reproduced: the wet `fser` directory that the routine selects in rain, squall and
//! thunder; and the server animations other than 0, 1, 4, 5, 28, 31 and 85, in which the routine
//! does not run, so a ring neither starts nor stops. Whether the destroyed generator's live rings
//! vanish at once or play out is unobserved; Kuluu removes them at once.
//!
//! `i900` attaches to reference point 53, the actor's water-surface point. The routine
//! casts down from above the feet and reads the terrain and the water height from the one
//! highest face ([`MzbCollisionGeometry::ripple_floor`]); a height of 0 is a surface at
//! height 0, so a river bed far under it shows no ring
//! (docs/ripple-shadow-river-reference-readings-implement-c399-w70-20261224.json). At
//! the Selbina spot that surface is 0.34 yalm above the floor, where the observed rings sit
//! around the ankles. The generic reference-point resolver in `particle_sim.rs` still maps
//! point 53 to the actor root, so this plugin runs the generator in the world and moves its
//! origin to that point each frame. At the feet the floor and the zone water plane hide part
//! of the ring. A hidden actor runs no ring.

use std::collections::HashMap;
use std::sync::Arc;
use std::task::Poll;

use bevy::prelude::*;
use ffxi_dat::archive::DatRoot;
use ffxi_dat::chunk::ChunkNode;
use ffxi_dat::cib::MovementType;
use ffxi_dat::main_dll::MainDll;
use ffxi_dat::mzb::TerrainType;
use ffxi_dat::ChunkKind;

use crate::audio::footstep::{actor_foot_info, EquippedFootInfo};
use crate::ffxi_particle_material::FfxiParticleMaterial;
use crate::particle_sim::{spawn_zone_particle_generator, ParticleSimulator, ZoneGeneratorOptions};
use crate::scheduler_runtime::{ActionAssets, ActionMainDll, GlobalEffectDir};
use kuluu_render_actors::ffxi_actor_render::FfxiRenderActor;
use kuluu_render_core::components::{IsSelf, LookComp};
use kuluu_render_core::dat_root::SharedDatRoot;
use kuluu_render_core::view_camera::OperatorCamera;
use kuluu_render_gfx::dat_mzb::MzbCollisionGeometry;
use kuluu_render_gfx::zone_dat::{require_zone_dats, MainThreadWork, ZoneDatSet, ZoneDats};

/// The terrain nibble that keeps the ring running.
pub const RIPPLE_TERRAIN: TerrainType = TerrainType::DeepWater;

/// The ring generator's name in the footstep effect directory.
pub const RIPPLE_GENERATOR: [u8; 4] = *b"i900";

/// The dry footstep directory of the zone DAT. Its effect subdirectory holds the generator.
const FOOTSTEP_DIR: [u8; 4] = ffxi_dat::footstep::DRY_TABLE;
const FOOTSTEP_EFFECT_DIR: [u8; 4] = *b"fefs";

/// The routine starts a ring only within 30 yalms of the camera. It compares squared
/// distances.
const START_RANGE_SQ: f32 = 30.0 * 30.0;

/// The footstep material bytes that name a material.
const FOOTSTEP_MATERIALS: std::ops::RangeInclusive<u8> = 1..=0x7F;

/// Whether an actor with this movement byte and footstep material can start a ring.
pub fn admits_ring(movement: MovementType, material: Option<u8>) -> bool {
    movement != MovementType::Flying && material.is_some_and(|m| FOOTSTEP_MATERIALS.contains(&m))
}

/// [`admits_ring`] of a drawn actor. A chocobo passes, because Kuluu reads no Info for it.
fn actor_admits_ring(
    actor: &FfxiRenderActor,
    look: Option<&LookComp>,
    dll: Option<&MainDll>,
    root: Option<&DatRoot>,
    equipped: &mut EquippedFootInfo,
) -> bool {
    actor.is_chocobo()
        || admits_ring(
            actor.movement_type(),
            actor_foot_info(look, Some(actor), dll, root, equipped).map(|foot| foot.material),
        )
}

/// What to do with one actor's ring this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RippleStep {
    Start,
    Stop,
    Keep,
}

/// What the footstep routine remembers of one actor between frames.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RippleMemory {
    /// An earlier frame within range loaded the actor's footstep effects.
    footsteps_loaded: bool,
    /// The start was tried since the actor last entered water.
    tried: bool,
}

impl RippleMemory {
    /// The own character, whose ring also starts when it is first seen in water.
    pub fn own_character() -> Self {
        Self {
            footsteps_loaded: true,
            tried: false,
        }
    }
}

/// Decides the ring of one actor from its current state, its model ([`admits_ring`]), the terrain
/// under its feet, and its squared distance to the camera. The model and the distance gate only
/// the start: a running ring stays.
pub fn ripple_step(
    memory: &mut RippleMemory,
    active: bool,
    effects_on: bool,
    admitted: bool,
    terrain: Option<TerrainType>,
    camera_dist_sq: f32,
) -> RippleStep {
    let near = camera_dist_sq < START_RANGE_SQ;
    let step = if !(effects_on && terrain == Some(RIPPLE_TERRAIN)) {
        memory.tried = false;
        if active {
            RippleStep::Stop
        } else {
            RippleStep::Keep
        }
    } else if !active && !memory.tried && admitted && near {
        memory.tried = true;
        if memory.footsteps_loaded {
            RippleStep::Start
        } else {
            RippleStep::Keep
        }
    } else {
        RippleStep::Keep
    };
    // Nibble 0 loads nothing.
    if near && terrain.is_some_and(|t| t != TerrainType::Object) {
        memory.footsteps_loaded = true;
    }
    step
}

/// The footstep effect assets of the current zone DAT. `assets` is `None` while no zone is
/// loaded or when the zone ships no footstep directory; no ring starts then.
#[derive(Resource, Default)]
pub struct ZoneRippleAssets {
    file_id: Option<u32>,
    assets: Option<Arc<ActionAssets>>,
}

impl ZoneRippleAssets {
    /// The zone's footstep effect assets, once loaded.
    pub fn assets(&self) -> Option<&Arc<ActionAssets>> {
        self.assets.as_ref()
    }
}

/// One running ring. Its mesh is not a child of the actor: its elements are placed in the
/// world. `owner` is the world entity, which outlives a reload of the actor's model.
#[derive(Debug, Clone, Copy)]
struct Ripple {
    mesh: Entity,
    owner: Entity,
}

/// The actor roots whose ring runs, the [`RippleMemory`] of each world entity, and the zone
/// both belong to.
#[derive(Resource, Default)]
pub struct ActiveRipples {
    zone: Option<u32>,
    actors: HashMap<Entity, Ripple>,
    memory: HashMap<Entity, RippleMemory>,
}

/// How far above the feet the ring sits: up to the water surface of the floor's collision
/// object, or at the feet when that object has no water height.
pub fn ring_lift(feet_y: f32, water_surface: Option<f32>) -> f32 {
    water_surface.map_or(0.0, |surface| surface - feet_y)
}

/// Where an actor's water effects start: straight above its feet at the water surface.
pub fn water_point(feet: Vec3, water_surface: Option<f32>) -> Vec3 {
    feet + Vec3::Y * ring_lift(feet.y, water_surface)
}

/// The first footstep directory in the zone DAT tree, which is the one the routine reads.
fn footstep_dir<'n, 'a>(node: &'n ChunkNode<'a>) -> Option<&'n ChunkNode<'a>> {
    node.children.iter().find_map(|child| {
        if child.chunk.kind == ChunkKind::Rmp as u8 && child.chunk.name == FOOTSTEP_DIR {
            Some(child)
        } else {
            footstep_dir(child)
        }
    })
}

/// Parses the footstep directory of a zone DAT into effect assets. Chunk names repeat
/// between the dry and wet directories, so only the dry subtree is parsed.
pub fn footstep_effect_assets(zone_dat: &[u8]) -> Option<ActionAssets> {
    let tree = ffxi_dat::chunk::walk_tree(zone_dat);
    let dir = footstep_dir(&tree)?;
    let (_schedulers, assets, _cameras) = crate::scheduler_runtime::parse_action_tree(dir);
    Some(assets)
}

fn load_zone_ripple_assets(
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    dats: Res<ZoneDats>,
    mut zone: ResMut<ZoneRippleAssets>,
) {
    let current = kuluu_render_core::snapshot::effective_zone_file_id(&scene.snapshot);
    if current == zone.file_id {
        return;
    }
    let Poll::Ready(dat) = dats.poll(current) else {
        if zone.file_id.is_some() {
            zone.file_id = None;
            zone.assets = None;
        }
        return;
    };
    let _work = MainThreadWork::start("water_ripple", current);
    zone.file_id = current;
    zone.assets = dat
        .and_then(|dat| footstep_effect_assets(dat.bytes()))
        .map(Arc::new);
    let ring = zone
        .assets
        .as_ref()
        .and_then(|a| a.particle_def(FOOTSTEP_EFFECT_DIR, &RIPPLE_GENERATOR))
        .is_some();
    info!(target: "water_ripple", file_id = ?current, ring, "zone footstep effects loaded");
}

/// Starts and stops each actor's ring from the terrain under its root.
fn update_water_ripples(
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    values: Option<Res<kuluu_render_core::config_values::ConfigFieldValues>>,
    zone: Res<ZoneRippleAssets>,
    geometry: Option<Res<MzbCollisionGeometry>>,
    global: Option<Res<GlobalEffectDir>>,
    cam: Query<&GlobalTransform, With<OperatorCamera>>,
    actors: Query<(
        Entity,
        &GlobalTransform,
        Option<&InheritedVisibility>,
        &FfxiRenderActor,
        Option<&ChildOf>,
    )>,
    looks: Query<&LookComp>,
    (mut equipped, dll, dat_root, selves, entities): (
        ResMut<EquippedFootInfo>,
        Option<Res<ActionMainDll>>,
        Res<SharedDatRoot>,
        Query<(), With<IsSelf>>,
        Query<()>,
    ),
    mut active: ResMut<ActiveRipples>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<FfxiParticleMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut sim: ResMut<ParticleSimulator>,
    mut commands: Commands,
) {
    let current = kuluu_render_core::snapshot::effective_zone_file_id(&scene.snapshot);
    if active.zone != current {
        active.zone = current;
        active.memory.clear();
        for (_, ripple) in active.actors.drain() {
            sim.dampen_generator_drawn_by(ripple.mesh);
        }
    }
    let ActiveRipples {
        actors: running_rings,
        memory,
        ..
    } = &mut *active;
    running_rings.retain(|actor, ripple| {
        let alive = actors.contains(*actor);
        if !alive {
            sim.dampen_generator_drawn_by(ripple.mesh);
            // A reloaded model restarts the ring it was running.
            if let Some(memory) = memory.get_mut(&ripple.owner) {
                memory.tried = false;
            }
        }
        alive
    });
    memory.retain(|owner, _| entities.contains(*owner));

    let (Some(geometry), Some(eye)) = (geometry, cam.iter().next().map(|c| c.translation())) else {
        return;
    };
    // Without the ring assets no ring runs and no actor loads its footstep effects.
    let Some((assets, directory, def)) = zone.assets.as_deref().and_then(|assets| {
        let (dir, def) = assets.particle_def_scoped(FOOTSTEP_EFFECT_DIR, &RIPPLE_GENERATOR)?;
        Some((assets, dir, *def))
    }) else {
        return;
    };
    let effects_on = crate::footmark::footstep_effects_on(values.as_deref());
    let dll = dll.as_ref().and_then(|dll| dll.0.as_deref());
    let root: Option<&DatRoot> = dat_root.get().map(AsRef::as_ref);
    for (actor, xf, shown, render, parent) in &actors {
        let feet = xf.translation();
        let owner = parent.map_or(actor, ChildOf::parent);
        let floor = geometry.ripple_floor(feet, selves.contains(owner));
        let terrain = floor.terrain;
        let running = running_rings.get(&actor).map(|ripple| ripple.mesh);
        if scene
            .snapshot
            .event_actor_flags_of(render.world_id)
            .op_61_cleared
        {
            // A live generator still follows its actor.
            if let Some(mesh) = running {
                sim.set_origin_drawn_by(mesh, water_point(feet, floor.water_surface));
            }
            continue;
        }
        let memory = memory.entry(owner).or_insert_with(|| {
            if selves.contains(owner) {
                RippleMemory::own_character()
            } else {
                RippleMemory::default()
            }
        });
        let drawn = effects_on && shown.is_none_or(|shown| shown.get());
        let point = || water_point(feet, floor.water_surface);
        // An equipped look can read its feet DAT, so ask only where a ring could start.
        let admitted = running.is_none() && drawn && terrain == Some(RIPPLE_TERRAIN) && {
            let look = looks.get(owner).ok();
            actor_admits_ring(render, look, dll, root, &mut equipped)
        };
        match ripple_step(
            memory,
            running.is_some(),
            drawn,
            admitted,
            terrain,
            feet.distance_squared(eye),
        ) {
            RippleStep::Keep => {
                if let Some(mesh) = running {
                    sim.set_origin_drawn_by(mesh, point());
                }
            }
            RippleStep::Stop => {
                if let Some(ripple) = running_rings.remove(&actor) {
                    sim.dampen_generator_drawn_by(ripple.mesh);
                }
            }
            RippleStep::Start => {
                let spawned = spawn_zone_particle_generator(
                    def,
                    assets,
                    global.as_deref().map(|g| &g.assets),
                    point(),
                    ZoneGeneratorOptions {
                        directory,
                        name: Some(RIPPLE_GENERATOR),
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
                    running_rings.insert(actor, Ripple { mesh, owner });
                }
            }
        }
    }
}

/// Baseline water ripple ring. Omit it from the viewer composition to draw no ring.
pub struct WaterRipplePlugin;

impl Plugin for WaterRipplePlugin {
    fn build(&self, app: &mut App) {
        require_zone_dats(app);
        app.init_resource::<ZoneRippleAssets>()
            .init_resource::<ActiveRipples>()
            .init_resource::<EquippedFootInfo>()
            .add_systems(
                Update,
                (load_zone_ripple_assets, update_water_ripples)
                    .chain()
                    .run_if(kuluu_render_core::view_camera::in_game)
                    .after(ZoneDatSet)
                    .after(kuluu_render_actors::ffxi_actor_render::tick_live_ffxi_actors)
                    .before(crate::particle_sim::tick_particle_simulator),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::EntityLook;

    const NEAR: f32 = 10.0 * 10.0;
    const FAR: f32 = 31.0 * 31.0;

    /// [`ripple_step`] of an actor whose footstep effects are already loaded.
    fn step(
        active: bool,
        effects_on: bool,
        admitted: bool,
        terrain: Option<TerrainType>,
        camera_dist_sq: f32,
    ) -> RippleStep {
        let memory = &mut RippleMemory::own_character();
        ripple_step(
            memory,
            active,
            effects_on,
            admitted,
            terrain,
            camera_dist_sq,
        )
    }

    /// One frame of an actor with a ring model and Footstep Effects on.
    fn frame(memory: &mut RippleMemory, terrain: TerrainType, camera_dist_sq: f32) -> RippleStep {
        ripple_step(memory, false, true, true, Some(terrain), camera_dist_sq)
    }

    #[test]
    fn standing_in_water_at_first_sight_draws_no_ring_until_it_steps_out_and_in() {
        let memory = &mut RippleMemory::default();
        for _ in 0..3 {
            assert_eq!(frame(memory, RIPPLE_TERRAIN, NEAR), RippleStep::Keep);
        }
        assert_eq!(frame(memory, TerrainType::Sand, NEAR), RippleStep::Keep);
        assert_eq!(frame(memory, RIPPLE_TERRAIN, NEAR), RippleStep::Start);
    }

    #[test]
    fn an_actor_first_approached_in_the_water_draws_no_ring() {
        let memory = &mut RippleMemory::default();
        assert_eq!(frame(memory, TerrainType::Sand, FAR), RippleStep::Keep);
        assert_eq!(frame(memory, RIPPLE_TERRAIN, FAR), RippleStep::Keep);
        assert_eq!(frame(memory, RIPPLE_TERRAIN, NEAR), RippleStep::Keep);
        assert_eq!(frame(memory, RIPPLE_TERRAIN, NEAR), RippleStep::Keep);
    }

    #[test]
    fn an_actor_seen_dry_nearby_rings_when_approached_in_the_water() {
        let memory = &mut RippleMemory::default();
        assert_eq!(frame(memory, TerrainType::Sand, NEAR), RippleStep::Keep);
        assert_eq!(frame(memory, RIPPLE_TERRAIN, FAR), RippleStep::Keep);
        assert_eq!(frame(memory, RIPPLE_TERRAIN, NEAR), RippleStep::Start);
    }

    #[test]
    fn the_own_character_rings_at_first_sight() {
        let memory = &mut RippleMemory::own_character();
        assert_eq!(frame(memory, RIPPLE_TERRAIN, NEAR), RippleStep::Start);
    }

    #[test]
    fn water_under_the_feet_starts_one_ring() {
        assert_eq!(
            step(false, true, true, Some(RIPPLE_TERRAIN), NEAR),
            RippleStep::Start
        );
        assert_eq!(
            step(true, true, true, Some(RIPPLE_TERRAIN), NEAR),
            RippleStep::Keep
        );
    }

    #[test]
    fn footstep_effects_off_stops_and_blocks_the_ring() {
        assert_eq!(
            step(true, false, true, Some(RIPPLE_TERRAIN), NEAR),
            RippleStep::Stop
        );
        assert_eq!(
            step(false, false, true, Some(RIPPLE_TERRAIN), NEAR),
            RippleStep::Keep
        );
    }

    #[test]
    fn leaving_the_water_stops_the_ring() {
        assert_eq!(
            step(true, true, true, Some(TerrainType::Sand), NEAR),
            RippleStep::Stop
        );
        assert_eq!(step(true, true, true, None, NEAR), RippleStep::Stop);
        // The stop applies at any distance.
        assert_eq!(
            step(true, true, true, Some(TerrainType::Sand), FAR),
            RippleStep::Stop
        );
    }

    #[test]
    fn dry_ground_and_the_other_water_nibble_draw_no_ring() {
        for terrain in [
            Some(TerrainType::Sand),
            Some(TerrainType::ShallowWater),
            Some(TerrainType::Object),
            None,
        ] {
            assert_eq!(
                step(false, true, true, terrain, NEAR),
                RippleStep::Keep,
                "{terrain:?}"
            );
        }
    }

    #[test]
    fn a_far_actor_starts_no_ring_but_keeps_a_running_one() {
        assert_eq!(
            step(false, true, true, Some(RIPPLE_TERRAIN), FAR),
            RippleStep::Keep
        );
        assert_eq!(
            step(true, true, true, Some(RIPPLE_TERRAIN), FAR),
            RippleStep::Keep
        );
    }

    #[test]
    fn an_actor_without_a_ring_model_starts_none_and_keeps_a_running_one() {
        assert_eq!(
            step(false, true, false, Some(RIPPLE_TERRAIN), NEAR),
            RippleStep::Keep
        );
        assert_eq!(
            step(true, true, false, Some(RIPPLE_TERRAIN), NEAR),
            RippleStep::Keep
        );
        assert_eq!(
            step(true, true, false, Some(TerrainType::Sand), NEAR),
            RippleStep::Stop
        );
    }

    #[test]
    fn a_ring_needs_a_footstep_material_and_a_model_that_does_not_fly() {
        for movement in [
            MovementType::Walking,
            MovementType::Sliding,
            MovementType::Large,
            MovementType::Unset,
        ] {
            assert!(admits_ring(movement, Some(1)), "{movement}");
            assert!(admits_ring(movement, Some(127)), "{movement}");
            for none in [None, Some(0), Some(0x80), Some(0xFF)] {
                assert!(!admits_ring(movement, none), "{movement} {none:?}");
            }
        }
        assert!(!admits_ring(MovementType::Flying, Some(35)));
    }

    fn model_actor(root: &DatRoot, file_id: u32) -> FfxiRenderActor {
        let loaded = kuluu_render_actors::ffxi_actor_render::load_npc(root, file_id)
            .expect("NPC model loads");
        kuluu_render_actors::ffxi_actor_render::make_render_actor(
            &loaded,
            0,
            Vec::new(),
            1,
            0.0,
            1.0,
        )
    }

    fn equipped_look(face: u8, race: u8, feet: u16) -> LookComp {
        LookComp(EntityLook::Equipped {
            face,
            race,
            head: 0,
            body: 0,
            hands: 0,
            legs: 0,
            feet,
            main: 0,
            sub: 0,
            ranged: 0,
        })
    }

    // Retail-byte guard (skips without an install). The models and the expected rings are the
    // table of docs/ripple-actor-gate-and-large-fade-radius-static-implement-084c-w382-20261225.json.
    // The reference draws no ring for Shantotto; the other rows come from the code and DAT data.
    #[test]
    fn real_dat_the_model_of_an_actor_decides_its_ring() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        for (name, modelid, file_id, ring) in [
            ("Shantotto", 3000, 99_907, false),
            ("Kupipi", 3002, 99_909, true),
            ("Shantotto II, flying", 3110, 100_017, false),
            ("Carbuncle", 791, 2091, true),
            ("Ifrit, flying", 793, 2093, false),
        ] {
            let actor = model_actor(&root, file_id);
            let look = LookComp(EntityLook::Standard { modelid });
            assert_eq!(
                actor_admits_ring(
                    &actor,
                    Some(&look),
                    None,
                    None,
                    &mut EquippedFootInfo::default()
                ),
                ring,
                "{name}"
            );
        }
    }

    // Retail-byte guard (skips without an install). The feet model names the material of an
    // equipped look, whatever the race model says.
    #[test]
    fn real_dat_a_player_keeps_its_ring_from_the_feet_model() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Some(dll) = crate::scheduler_runtime::main_dll_for_root(root.root()) else {
            return;
        };
        const HUME_M: u8 = 1;
        let actor = kuluu_render_actors::ffxi_actor_render::render_actor_stub(1);
        assert_eq!(actor.primary_footstep(), None);
        // A look with race 0 draws the Hume male body.
        for race in [HUME_M, 0] {
            assert!(
                actor_admits_ring(
                    &actor,
                    Some(&equipped_look(1, race, 0)),
                    Some(dll.as_ref()),
                    Some(&root),
                    &mut EquippedFootInfo::default(),
                ),
                "race {race}"
            );
        }
        // Race 10 names no person: the look draws a monster model, whose own Info counts.
        assert!(actor_admits_ring(
            &model_actor(&root, 99_909),
            Some(&equipped_look(111, 10, 0)),
            Some(dll.as_ref()),
            Some(&root),
            &mut EquippedFootInfo::default(),
        ));
    }

    // Retail-byte guard (skips without an install). Kuluu reads no Info for a chocobo, so its
    // ring stays as it was.
    #[test]
    fn real_dat_a_chocobo_keeps_its_ring() {
        use kuluu_render_actors::ffxi_actor_render as render;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let race = render::chocobo_race_for_colour(kuluu_snapshot::ChocoboColour::Yellow);
        let loaded = render::load_mount_race(&root, race, render::RIDDEN_CHOCOBO_MODELS)
            .expect("the ridden chocobo loads");
        let actor = render::make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        assert!(actor_admits_ring(
            &actor,
            None,
            None,
            None,
            &mut EquippedFootInfo::default()
        ));
    }

    const SELBINA_ZONE: u16 = 248;

    // Retail-byte guard (skips without an install): Selbina's footstep directory holds the
    // ring generator with the cadence and attachment the observed rings show.
    #[test]
    fn real_dat_selbina_footstep_directory_holds_the_ring() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let file_id = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(SELBINA_ZONE).unwrap();
        let bytes = std::fs::read(root.resolve(file_id).unwrap().path_under(&root)).unwrap();
        let assets = footstep_effect_assets(&bytes).expect("Selbina ships footstep effects");
        let (dir, def) = assets
            .particle_def_scoped(FOOTSTEP_EFFECT_DIR, &RIPPLE_GENERATOR)
            .expect("i900 in fses/fefs");
        assert_eq!(dir, FOOTSTEP_EFFECT_DIR);
        assert_eq!(&def.mesh_id, b"asi1");
        assert_eq!(def.frames_per_emission, 30.0);
        assert_eq!(def.max_life_frames, 90.0);
        assert_eq!(def.attach_eid, 53, "the water-surface reference point");
        assert!(
            !def.auto_run,
            "the footstep routine starts it, not the zone load"
        );
    }

    // Retail-byte guard (skips without an install): the floor under the reference's standing
    // spot in the surf carries the ring nibble, and the dry sand it walked over does not.
    // Positions are the reference state readbacks (x, horizontal y, height z).
    #[test]
    fn real_dat_selbina_surf_is_ring_terrain_and_the_beach_is_not() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let file_id = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(SELBINA_ZONE).unwrap();
        let (submeshes, instances) =
            kuluu_render_gfx::dat_mzb::load_mzb_placed(&root, file_id, None).expect("MZB loads");
        let geom =
            MzbCollisionGeometry::from_block(kuluu_render_gfx::dat_mzb::build_collision_geometry(
                &submeshes,
                &instances,
                Some(file_id),
            ));
        let terrain = |x: f32, y: f32, z: f32| {
            let feet = kuluu_render_core::coords::ffxi_to_bevy(kuluu_snapshot::Vec3 { x, y, z });
            geom.terrain_nearest(feet.xz(), feet.y)
        };
        assert_eq!(terrain(46.0, -47.5, 1.04142), Some(RIPPLE_TERRAIN));
        assert_ne!(terrain(38.0, -33.5, -2.55858), Some(RIPPLE_TERRAIN));
        // The surf floor's collision object authors a water surface above the floor, which
        // is where the ring sits.
        let feet = kuluu_render_core::coords::ffxi_to_bevy(kuluu_snapshot::Vec3 {
            x: 46.0,
            y: -47.5,
            z: 1.04142,
        });
        let surface = geom
            .water_surface_nearest(feet.xz(), feet.y)
            .expect("the surf floor has a water height");
        let lift = ring_lift(feet.y, Some(surface));
        assert!((0.3..0.4).contains(&lift), "lift {lift}");
    }

    // !pos -200 5.7 459.3 106 stands on the shared edge of two objects with water heights 102
    // and 3; the Reisenjima river bed (zone 291) carries height 0.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_ripple_floor_at_the_falls_edge_and_the_river() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let surface = |zone: u16, x: f32, north: f32, height: f32| {
            let file_id = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(zone).unwrap();
            let (submeshes, instances) =
                kuluu_render_gfx::dat_mzb::load_mzb_placed(&root, file_id, None)
                    .expect("MZB loads");
            let geom = MzbCollisionGeometry::from_block(
                kuluu_render_gfx::dat_mzb::build_collision_geometry(
                    &submeshes,
                    &instances,
                    Some(file_id),
                ),
            );
            let feet = kuluu_render_core::coords::ffxi_to_bevy(kuluu_snapshot::Vec3 {
                x,
                y: north,
                z: height,
            });
            geom.ripple_floor(feet, true).water_surface
        };
        assert_eq!(surface(106, -200.0, 459.3, 4.9125), Some(-3.0));
        assert_eq!(surface(106, -200.05, 459.3, 4.9125), Some(-102.0));
        assert_eq!(surface(291, -577.31, -99.55, -40.2), Some(0.0));
    }

    #[test]
    fn the_emit_point_is_the_water_surface_above_the_feet() {
        let feet = Vec3::new(4.0, -1.0, 7.0);
        assert_eq!(water_point(feet, Some(-0.5)), Vec3::new(4.0, -0.5, 7.0));
        assert_eq!(water_point(feet, None), feet);
    }

    #[test]
    fn the_ring_rises_to_the_water_surface_or_stays_at_the_feet() {
        assert_eq!(ring_lift(-1.0, Some(-0.5)), 0.5);
        assert_eq!(ring_lift(-1.0, None), 0.0);
    }
}
