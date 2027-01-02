//! Fishing actor presentation: the rod model and the angler's fishing routines.
//!
//! [`FishingActorPresentationPlugin`] owns what a fishing character looks like. The fishing
//! HUD and fishing input are separate plugins and work without this one.
//!
//! Observable contract (`docs/fishing-rod-observations.json`):
//!
//! * A fishing rod is not a ranged-slot mesh. The ranged equipment table maps rod model ids to
//!   an empty stub, so an equipped rod draws nothing outside fishing.
//! * The rod is its own rigged model. Its file is the race's rod base
//!   ([`ffxi_dat::main_dll::MainDll::base_fishing_rod_index`]) plus the ranged slot's model id.
//! * While a character fishes, the rod is a second actor at the character's transform. The rod's
//!   own clips carry it from that origin into the hands, so nothing attaches to a hand joint.
//! * Each fishing phase plays the same `fsh<n>` routine on the character and on the rod. The
//!   character's routines live in its race fishing DAT; the rod DAT carries a copy of each name.
//! * In the fight, the side of the local player's fish arrow picks the routine
//!   ([`fight_routine`]). Only the local player has arrows.
//!
//! The phase comes from the server's fishing animation byte for every character. The local
//! character falls back to the local fishing machine before the server confirms the cast.

use std::collections::HashMap;

use bevy::prelude::*;
use kuluu_snapshot::{Entity as WireEntity, EntityLook, SceneSnapshot};

use crate::ffxi_actor_render::{ActorSubject, FfxiRenderActor, LoadActorRequest};
use crate::fishing_nudge::{fight_routine, FIGHT_ROUTINE, FIGHT_ROUTINES};
use crate::routine_timeline::{
    enqueue_routine, ActionTarget, ActiveScheduler, ActiveSchedulers, RoutineLookup,
};
use crate::scene::TrackedEntities;
use kuluu_render_core::components::{InGameEntity, WorldEntity};
use kuluu_render_core::frame_clock::ROUTINE_FPS;
use kuluu_render_core::snapshot::SceneState;

/// Marks the synthetic world id of a rod actor. Server ids for characters stay below it, and the
/// mount bit stays clear, so a rod id never reads as a server entity or a mount.
pub const FISHING_ROD_ACTOR_ID_BIT: u32 = 0x2000_0000;

/// The ranged look word keeps its model id in the low 12 bits; the slot sits above them.
const RANGED_MODEL_MASK: u16 = 0x0FFF;

/// Routine frames to wait for both models before a phase routine starts on whatever is loaded.
const MODEL_WAIT_FRAMES: f32 = 30.0;

/// Routine frames a lingering angler waits for its result routine to be queued.
const RESULT_START_WAIT_FRAMES: f32 = 60.0;

/// The looping routines that must stop when fishing ends: the cast wait and every fight routine.
/// The resolution routines (`fsh2`..`fsh6`) play out by themselves.
const LOOPING_ROUTINES: [[u8; 4]; 4] = [
    *b"fsh0",
    FIGHT_ROUTINES[0],
    FIGHT_ROUTINES[1],
    FIGHT_ROUTINES[2],
];

pub fn rod_actor_id(angler_id: u32) -> u32 {
    angler_id | FISHING_ROD_ACTOR_ID_BIT
}

/// The angler a [`rod_actor_id`] belongs to, or `None` for any other world id.
pub fn rod_angler(world_id: u32) -> Option<u32> {
    (world_id & FISHING_ROD_ACTOR_ID_BIT != 0 && world_id & crate::scene::MOUNT_ACTOR_ID_BIT == 0)
        .then_some(world_id & !FISHING_ROD_ACTOR_ID_BIT)
}

/// The routine name for a fishing phase: `fsh0` for the cast and wait, [`FIGHT_ROUTINE`]
/// (`fsh7`) for the fight, `fsh2`..`fsh6` for the results. The `fsh1` routine is not played.
pub fn phase_routine(phase: u8) -> Option<[u8; 4]> {
    match phase {
        1 => Some(FIGHT_ROUTINE),
        0 | 2..=6 => Some([b'f', b's', b'h', b'0' + phase]),
        _ => None,
    }
}

/// The fishing phase `entity` presents this frame, or `None` when it is not fishing.
///
/// The server's animation byte decides for every character. The local character has its own
/// status byte. While that byte is not a fishing byte, [`predicted_phase`] supplies the phase.
pub fn angler_phase(snapshot: &SceneSnapshot, entity: &WireEntity) -> Option<u8> {
    use ffxi_proto::decode::animation::fishing_phase;
    if snapshot.self_char_id == Some(entity.id) {
        fishing_phase(snapshot.self_server_status).or_else(|| predicted_phase(snapshot))
    } else {
        fishing_phase(entity.animation)
    }
}

/// The local fishing machine's phase when it predicts the cast (0) or the fight (1), for
/// example before the server confirms a cast. A result phase comes only from the server, so
/// once the server clears its byte after a result the character is not fishing.
pub fn predicted_phase(snapshot: &SceneSnapshot) -> Option<u8> {
    snapshot.self_fishing.map(|f| f.phase).filter(|&p| p <= 1)
}

/// The look race and ranged word of a character that can hold a rod.
fn rod_look(entity: &WireEntity) -> Option<(u8, u16)> {
    match entity.look {
        Some(EntityLook::Equipped { race, ranged, .. }) => Some((race, ranged)),
        _ => None,
    }
}

/// The rod model file for a look race and ranged look word.
pub fn rod_file_id(dll: &ffxi_dat::main_dll::MainDll, race: u8, ranged: u16) -> Option<u32> {
    let base = dll.base_fishing_rod_index(race)?;
    Some(u32::from(base) + u32::from(ranged & RANGED_MODEL_MASK))
}

/// One fishing character.
#[derive(Debug, Clone, PartialEq)]
struct Angler {
    /// The last phase seen while fishing. It stays set while a result routine plays out.
    phase: u8,
    /// Whether the server still reports fishing. When false the angler is lingering.
    fishing: bool,
    rod_file: Option<u32>,
    /// The phase whose routine has been queued on the models.
    started: Option<u8>,
    /// Routine frames spent waiting for models since the phase changed.
    waited: f32,
    /// Routine frames left before a lingering angler's rod is removed.
    linger: f32,
    /// The fight routine last queued. Cleared when the phase changes.
    fight: Option<[u8; 4]>,
}

impl Angler {
    /// The fight routine to queue for `arrow_left`, or `None` while it is already queued.
    fn switch_fight_routine(&mut self, arrow_left: Option<bool>) -> Option<[u8; 4]> {
        let name = fight_routine(arrow_left);
        (self.fight.replace(name) != Some(name)).then_some(name)
    }
}

/// The side of the arrow that `angler_id` sees: `true` for left. Only the local player has one.
fn arrow_left(snapshot: &SceneSnapshot, angler_id: u32) -> Option<bool> {
    if snapshot.self_char_id != Some(angler_id) {
        return None;
    }
    snapshot.self_fishing?.arrow.map(|arrow| arrow.left)
}

/// Characters presenting a fishing pose, keyed by world id.
#[derive(Resource, Debug, Default)]
pub struct FishingAnglers {
    by_angler: HashMap<u32, Angler>,
}

impl FishingAnglers {
    /// The phase the angler's rod should hold once routines end, while its rod exists.
    pub fn rod_phase(&self, angler_id: u32) -> Option<u8> {
        self.by_angler.get(&angler_id).map(|a| a.phase)
    }

    /// The anglers that currently own a rod actor.
    pub fn anglers(&self) -> impl Iterator<Item = u32> + '_ {
        self.by_angler.keys().copied()
    }

    /// Records this snapshot's phases. Returns the anglers that just stopped fishing.
    fn observe(&mut self, seen: &HashMap<u32, (u8, Option<u32>)>) -> Vec<u32> {
        let mut ended = Vec::new();
        for (&id, &(phase, rod_file)) in seen {
            let angler = self.by_angler.entry(id).or_insert(Angler {
                phase,
                fishing: true,
                rod_file,
                started: None,
                waited: 0.0,
                linger: 0.0,
                fight: None,
            });
            if angler.started.is_none() && angler.waited == 0.0
                || angler.phase != phase
                || !angler.fishing
            {
                info!("fishing: angler={id} phase {phase}");
            }
            let phase_before = angler.phase;
            if angler.phase != phase || !angler.fishing {
                angler.phase = phase;
                angler.started = None;
                angler.waited = 0.0;
            }
            // A brief loss of the fishing byte does not end the fight. Only a phase change
            // does.
            if phase != phase_before {
                angler.fight = None;
            }
            angler.fishing = true;
            angler.rod_file = rod_file;
        }
        for (&id, angler) in self.by_angler.iter_mut() {
            if angler.fishing && !seen.contains_key(&id) {
                angler.fishing = false;
                ended.push(id);
            }
        }
        ended
    }

    /// Advances lingering anglers and drops those whose result routine has finished.
    fn retire(&mut self, dt_frames: f32, live: impl Fn(u32) -> bool) -> Vec<u32> {
        let mut gone = Vec::new();
        self.by_angler.retain(|&id, angler| {
            if !live(id) {
                gone.push(id);
                return false;
            }
            if angler.fishing {
                return true;
            }
            angler.linger -= dt_frames;
            if angler.linger > 0.0 {
                true
            } else {
                gone.push(id);
                false
            }
        });
        gone
    }
}

/// The rod model loaded on a rod actor.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct FishingRodModel(pub u32);

/// Draws the fishing rod and plays the fishing routines. Omit it to leave fishing characters in
/// their ordinary stance with no rod; the fishing HUD and input keep working.
pub struct FishingActorPresentationPlugin;

/// Systems of [`FishingActorPresentationPlugin`], in execution order.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FishingPresentationSet {
    /// Derives each character's phase and spawns, reloads or removes rod actors.
    Reconcile,
    /// Queues the phase routine on the character and its rod once both models exist.
    Start,
    /// Places each rod actor at its character. Runs after mounts are pinned.
    Pin,
}

impl Plugin for FishingActorPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FishingAnglers>()
            .configure_sets(
                Update,
                (
                    FishingPresentationSet::Reconcile
                        .after(crate::scene::sync_entities_system)
                        .before(crate::ffxi_actor_render::tick_live_ffxi_actors),
                    FishingPresentationSet::Start
                        .after(FishingPresentationSet::Reconcile)
                        .before(crate::ffxi_actor_render::tick_live_ffxi_actors),
                    FishingPresentationSet::Pin.after(crate::scene::pin_mount_actors_system),
                ),
            )
            .add_systems(
                Update,
                (
                    reconcile_fishing_anglers.in_set(FishingPresentationSet::Reconcile),
                    start_fishing_routines.in_set(FishingPresentationSet::Start),
                    pin_fishing_rods.in_set(FishingPresentationSet::Pin),
                ),
            );
    }
}

/// The world the rod actors live in: tracked ids, spawned entities and model loads.
#[derive(bevy::ecs::system::SystemParam)]
struct RodActors<'w, 's> {
    tracked: ResMut<'w, TrackedEntities>,
    /// Any live entity; a rod actor also reports its loaded model.
    existing: Query<'w, 's, Option<&'static FishingRodModel>>,
    transforms: Query<'w, 's, &'static Transform, With<WorldEntity>>,
    children: Query<'w, 's, &'static Children>,
    /// The render actors, each a child of its entity, which own the motions.
    renders: Query<'w, 's, &'static mut FfxiRenderActor>,
    load_actor: MessageWriter<'w, LoadActorRequest>,
    commands: Commands<'w, 's>,
}

fn reconcile_fishing_anglers(
    time: Res<Time>,
    state: Res<SceneState>,
    mut anglers: ResMut<FishingAnglers>,
    mut scheds: Query<&mut ActiveSchedulers>,
    actors: RodActors,
) {
    let RodActors {
        mut tracked,
        existing: rods,
        transforms,
        children,
        mut renders,
        mut load_actor,
        mut commands,
    } = actors;
    let snapshot = &state.snapshot;
    if state.dirty {
        let dll = kuluu_render_core::dat_root::main_dll_from_env();
        let mut seen = HashMap::new();
        for entity in &snapshot.entities {
            let Some(phase) = angler_phase(snapshot, entity) else {
                continue;
            };
            let rod_file = rod_look(entity).and_then(|(race, ranged)| {
                dll.as_deref()
                    .and_then(|dll| rod_file_id(dll, race, ranged))
            });
            seen.insert(entity.id, (phase, rod_file));
        }
        for angler_id in anglers.observe(&seen) {
            // The looping routines would hold the fishing stance after the server lets go, and so
            // would the clips their Motion stages loop.
            for id in [angler_id, rod_actor_id(angler_id)] {
                if let Some(&e) = tracked.by_id.get(&id) {
                    if let Ok(mut active) = scheds.get_mut(e) {
                        for name in &LOOPING_ROUTINES {
                            active.remove_routine_named(name);
                        }
                    }
                    for &child in children.get(e).into_iter().flatten() {
                        if let Ok(mut render) = renders.get_mut(child) {
                            render.release_routine_motion(&LOOPING_ROUTINES);
                        }
                    }
                }
            }
            let linger = anglers.by_angler.get(&angler_id).map_or(0.0, |a| {
                result_linger(a, || result_frames(&tracked, &scheds, angler_id))
            });
            if let Some(angler) = anglers.by_angler.get_mut(&angler_id) {
                angler.linger = linger;
                info!(
                    "fishing: angler={angler_id} left fishing at phase {}; rod lingers {linger:.0} frames",
                    angler.phase
                );
            }
        }
    }

    let live: std::collections::HashSet<u32> = snapshot.entities.iter().map(|e| e.id).collect();
    let dt_frames = time.delta_secs() * ROUTINE_FPS;
    for angler_id in anglers.retire(dt_frames, |id| live.contains(&id)) {
        if let Some(rod_e) = tracked.by_id.remove(&rod_actor_id(angler_id)) {
            commands.entity(rod_e).try_despawn();
            info!("fishing: angler={angler_id} rod removed");
        }
    }

    for (&angler_id, angler) in &anglers.by_angler {
        let rod_id = rod_actor_id(angler_id);
        let Some(&angler_e) = tracked.by_id.get(&angler_id) else {
            continue;
        };
        let existing = tracked
            .by_id
            .get(&rod_id)
            .copied()
            .filter(|&e| rods.get(e).is_ok());
        let rod_e = match existing {
            Some(e) => e,
            None => {
                let Some(wire) = snapshot.entities.iter().find(|e| e.id == angler_id) else {
                    continue;
                };
                let e = commands
                    .spawn((
                        InGameEntity,
                        WorldEntity {
                            id: rod_id,
                            act_index: wire.act_index,
                            kind: wire.kind,
                        },
                        transforms.get(angler_e).copied().unwrap_or_default(),
                        Visibility::default(),
                    ))
                    .id();
                tracked.by_id.insert(rod_id, e);
                e
            }
        };
        let current = existing.and_then(|e| rods.get(e).ok().flatten().copied());
        if let Some(file_id) = angler
            .rod_file
            .filter(|&f| current != Some(FishingRodModel(f)))
        {
            load_actor.write(LoadActorRequest {
                entity_id: rod_id,
                subject: ActorSubject::Npc {
                    file_id,
                    graph_size: 0,
                    scale_percent: None,
                },
            });
            commands.entity(rod_e).try_insert(FishingRodModel(file_id));
        }
    }
}

/// Routine frames before a lingering angler's rod is removed.
///
/// A result routine that has not been queued yet still gets its full length once it starts, so
/// it holds a generous wait here and [`start_fishing_routines`] replaces it.
fn result_linger(angler: &Angler, queued_frames: impl FnOnce() -> f32) -> f32 {
    if angler.phase < 2 {
        return 0.0;
    }
    if angler.started != Some(angler.phase) {
        return RESULT_START_WAIT_FRAMES;
    }
    queued_frames()
}

/// Frames the angler's longest queued result routine still needs.
fn result_frames(
    tracked: &TrackedEntities,
    scheds: &Query<&mut ActiveSchedulers>,
    angler_id: u32,
) -> f32 {
    let Some(active) = tracked
        .by_id
        .get(&angler_id)
        .and_then(|&e| scheds.get(e).ok())
    else {
        return 0.0;
    };
    (2..=6)
        .filter_map(phase_routine)
        .filter_map(|name| active.remaining_frames_named(&name))
        .fold(0.0, f32::max)
}

fn start_fishing_routines(
    time: Res<Time>,
    state: Res<SceneState>,
    mut anglers: ResMut<FishingAnglers>,
    tracked: Res<TrackedEntities>,
    actors: Query<(&FfxiRenderActor, &ChildOf)>,
    mut scheds: Query<&mut ActiveSchedulers>,
    mut commands: Commands,
) {
    let dt_frames = time.delta_secs() * ROUTINE_FPS;
    for (&angler_id, angler) in anglers.by_angler.iter_mut() {
        let find = |world_id: u32| {
            let owner = *tracked.by_id.get(&world_id)?;
            actors
                .iter()
                .find(|(a, parent)| a.world_id == world_id && parent.parent() == owner)
                .map(|(a, _)| (owner, a))
        };
        let angler_model = find(angler_id);
        let rod_model = find(rod_actor_id(angler_id));
        let models = [angler_model, rod_model];

        let arrow = arrow_left(&state.snapshot, angler_id);

        // The fight pose follows the arrow while the server reports the fight.
        if angler.phase == 1 && angler.fishing && angler.started == Some(1) {
            if let Some(name) = angler.switch_fight_routine(arrow) {
                queue_fight_routine(&name, models, &mut scheds, &mut commands);
                info!(
                    "fishing: angler={angler_id} queued {}",
                    String::from_utf8_lossy(&name)
                );
            }
        }

        // A result can arrive in the same snapshot that clears the server byte, so a lingering
        // angler still starts its result routine.
        if angler.started == Some(angler.phase) || (!angler.fishing && angler.phase < 2) {
            continue;
        }
        let Some(name) = phase_routine(angler.phase) else {
            continue;
        };
        angler.waited += dt_frames;
        let rod_pending = angler.rod_file.is_some() && rod_model.is_none();
        if angler_model.is_none() || (rod_pending && angler.waited < MODEL_WAIT_FRAMES) {
            continue;
        }
        let name = if angler.phase == 1 {
            fight_routine(arrow)
        } else {
            name
        };
        let end_frames = if angler.phase == 1 {
            angler.fight = Some(name);
            queue_fight_routine(&name, models, &mut scheds, &mut commands)
        } else {
            // A result routine does not stop the fight routines itself.
            stop_fight_routines(models, &mut scheds);
            queue_routine(&name, models, &mut commands)
        };
        angler.started = Some(angler.phase);
        if !angler.fishing {
            angler.linger = end_frames;
        }
        info!(
            "fishing: angler={angler_id} queued {} (rod model loaded: {})",
            String::from_utf8_lossy(&name),
            rod_model.is_some()
        );
    }
}

type ModelPair<'a> = [Option<(Entity, &'a FfxiRenderActor)>; 2];

/// Queues `name` on the angler and its rod. Returns the longest routine length in frames.
fn queue_routine(name: &[u8; 4], models: ModelPair, commands: &mut Commands) -> f32 {
    let mut end_frames: f32 = 0.0;
    for (owner, actor) in models.into_iter().flatten() {
        let Some(routine) =
            ActiveScheduler::from_routine(&RoutineLookup::new().with_actor(actor.routines()), name)
        else {
            continue;
        };
        end_frames = end_frames.max(routine.end_frame() as f32);
        // The reference fits one clip loop into each fishing Motion stage's duration, so the
        // fight clip `fhb?` loops every 40 frames instead of its natural 60.
        let routine = routine.with_target(Some(owner)).fitting_motion_loops();
        enqueue_routine(commands, owner, routine);
        commands
            .entity(owner)
            .try_insert_if_new(actor.action_assets().clone())
            .try_insert_if_new(ActionTarget(None));
    }
    end_frames
}

/// Queues one fight routine after ending the others, which would otherwise keep their loop.
/// A model without `name` keeps the pose it holds: not every fishing file has each routine.
fn queue_fight_routine(
    name: &[u8; 4],
    models: ModelPair,
    scheds: &mut Query<&mut ActiveSchedulers>,
    commands: &mut Commands,
) -> f32 {
    let models = models.map(|model| {
        model.filter(|(_, actor)| {
            RoutineLookup::new()
                .with_actor(actor.routines())
                .get(name)
                .is_some()
        })
    });
    stop_fight_routines(models, scheds);
    queue_routine(name, models, commands)
}

fn stop_fight_routines(models: ModelPair, scheds: &mut Query<&mut ActiveSchedulers>) {
    for (owner, _) in models.into_iter().flatten() {
        if let Ok(mut active) = scheds.get_mut(owner) {
            for name in &FIGHT_ROUTINES {
                active.remove_routine_named(name);
            }
        }
    }
}

fn pin_fishing_rods(
    anglers: Res<FishingAnglers>,
    tracked: Res<TrackedEntities>,
    mut transforms: Query<&mut Transform, With<WorldEntity>>,
) {
    for angler_id in anglers.anglers() {
        let (Some(&angler_e), Some(&rod_e)) = (
            tracked.by_id.get(&angler_id),
            tracked.by_id.get(&rod_actor_id(angler_id)),
        ) else {
            continue;
        };
        let Ok(angler_tf) = transforms.get(angler_e).copied() else {
            continue;
        };
        if let Ok(mut rod_tf) = transforms.get_mut(rod_e) {
            *rod_tf = angler_tf;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rod_ids_are_reversible_and_disjoint_from_mount_ids() {
        let angler = 0x0001_2345;
        let rod = rod_actor_id(angler);
        assert_eq!(rod_angler(rod), Some(angler));
        assert_eq!(rod_angler(angler), None);
        assert_eq!(rod_angler(crate::scene::mount_actor_id(angler)), None);
        assert_eq!(crate::scene::mount_actor_rider(rod), None);
    }

    #[test]
    fn phase_routines_play_fsh7_for_the_fight_and_never_fsh1() {
        assert_eq!(phase_routine(0), Some(*b"fsh0"));
        assert_eq!(phase_routine(1), Some(*b"fsh7"));
        assert_eq!(phase_routine(2), Some(*b"fsh2"));
        assert_eq!(phase_routine(6), Some(*b"fsh6"));
        assert_eq!(phase_routine(7), None);
    }

    #[test]
    fn fishing_ending_stops_the_cast_wait_and_every_fight_routine() {
        for name in [*b"fsh0", *b"fsh7", *b"fsh8", *b"fsh9"] {
            assert!(LOOPING_ROUTINES.contains(&name), "{name:?}");
        }
        assert!(!LOOPING_ROUTINES.contains(b"fsh1"));
        assert!(!LOOPING_ROUTINES.contains(b"fsh2"));
    }

    #[test]
    fn leaving_the_fight_phase_drops_its_routine() {
        let mut anglers = FishingAnglers::default();
        anglers.observe(&HashMap::from([(5, (1u8, None))]));
        let angler = anglers.by_angler.get_mut(&5).unwrap();
        angler.started = Some(1);
        angler.fight = Some(FIGHT_ROUTINE);
        anglers.observe(&HashMap::from([(5, (1u8, None))]));
        assert!(anglers.by_angler[&5].fight.is_some(), "same phase keeps it");
        anglers.observe(&HashMap::from([(5, (2u8, None))]));
        assert!(anglers.by_angler[&5].fight.is_none());
    }

    #[test]
    fn the_fight_routine_switches_with_the_arrow_and_only_then() {
        let mut anglers = FishingAnglers::default();
        anglers.observe(&HashMap::from([(5, (1u8, None))]));
        let angler = anglers.by_angler.get_mut(&5).unwrap();
        angler.fight = Some(FIGHT_ROUTINE);
        assert_eq!(angler.switch_fight_routine(None), None);
        assert_eq!(angler.switch_fight_routine(Some(false)), Some(*b"fsh9"));
        assert_eq!(angler.switch_fight_routine(Some(false)), None);
        assert_eq!(angler.switch_fight_routine(None), Some(*b"fsh7"));
        assert_eq!(angler.switch_fight_routine(Some(true)), Some(*b"fsh8"));
    }

    fn snapshot_with(entity: WireEntity, self_id: Option<u32>) -> SceneSnapshot {
        let mut snapshot = SceneSnapshot {
            self_char_id: self_id,
            ..Default::default()
        };
        snapshot.entities.push(entity);
        snapshot
    }

    fn pc(id: u32, animation: u8) -> WireEntity {
        WireEntity {
            id,
            act_index: 0,
            kind: kuluu_snapshot::EntityKind::Pc,
            name: None,
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: kuluu_snapshot::CharFlags::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    #[test]
    fn another_character_fishes_while_its_animation_byte_is_a_fishing_byte() {
        use ffxi_proto::decode::animation::{FISHING_FISH, FISHING_START, NONE};
        let s = snapshot_with(pc(5, FISHING_START), Some(1));
        assert_eq!(angler_phase(&s, &s.entities[0]), Some(0));
        let s = snapshot_with(pc(5, FISHING_FISH), Some(1));
        assert_eq!(angler_phase(&s, &s.entities[0]), Some(1));
        let s = snapshot_with(pc(5, NONE), Some(1));
        assert_eq!(angler_phase(&s, &s.entities[0]), None);
    }

    #[test]
    fn the_local_character_prefers_its_status_byte_then_the_local_machine() {
        use ffxi_proto::decode::animation::FISHING_CAUGHT;
        let mut s = snapshot_with(pc(1, 0), Some(1));
        assert_eq!(angler_phase(&s, &s.entities[0]), None);
        s.self_fishing = Some(kuluu_snapshot::SelfFishing {
            phase: 0,
            fish_max: 0,
            fish_hp: 0,
            arrow: None,
            size: None,
            fight_flags: None,
        });
        assert_eq!(angler_phase(&s, &s.entities[0]), Some(0));
        s.self_server_status = FISHING_CAUGHT;
        assert_eq!(angler_phase(&s, &s.entities[0]), Some(2));
    }

    #[test]
    fn a_result_left_on_the_local_machine_is_not_a_pose() {
        let mut s = snapshot_with(pc(1, 0), Some(1));
        for (phase, expected) in [(1, Some(1)), (3, None), (5, None)] {
            s.self_fishing = Some(kuluu_snapshot::SelfFishing {
                phase,
                fish_max: 0,
                fish_hp: 0,
                arrow: None,
                size: None,
                fight_flags: None,
            });
            assert_eq!(angler_phase(&s, &s.entities[0]), expected, "phase {phase}");
        }
    }

    #[test]
    fn a_phase_change_requeues_and_an_end_lingers_until_retired() {
        let mut anglers = FishingAnglers::default();
        let seen = HashMap::from([(5, (0u8, Some(39317u32)))]);
        assert!(anglers.observe(&seen).is_empty());
        anglers.by_angler.get_mut(&5).unwrap().started = Some(0);
        anglers.observe(&seen);
        assert_eq!(
            anglers.by_angler[&5].started,
            Some(0),
            "same phase keeps its routine"
        );
        anglers.observe(&HashMap::from([(5, (2u8, Some(39317u32)))]));
        assert_eq!(
            anglers.by_angler[&5].started, None,
            "a new phase queues its routine"
        );
        assert_eq!(anglers.observe(&HashMap::new()), vec![5]);
        assert_eq!(
            anglers.rod_phase(5),
            Some(2),
            "the rod keeps the result phase"
        );
        anglers.by_angler.get_mut(&5).unwrap().linger = 10.0;
        assert!(anglers.retire(4.0, |_| true).is_empty());
        assert_eq!(anglers.retire(8.0, |_| true), vec![5]);
        assert_eq!(anglers.rod_phase(5), None);
    }

    #[test]
    fn an_angler_that_leaves_the_scene_is_retired_at_once() {
        let mut anglers = FishingAnglers::default();
        anglers.observe(&HashMap::from([(5, (1u8, None))]));
        assert_eq!(anglers.retire(0.0, |_| false), vec![5]);
    }

    fn presentation_app(with_plugin: bool) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<SceneState>()
            .init_resource::<TrackedEntities>()
            .add_message::<LoadActorRequest>();
        if with_plugin {
            app.add_plugins(FishingActorPresentationPlugin);
        }
        app
    }

    /// Sets the observed angler's animation byte and marks the snapshot changed.
    fn publish(app: &mut App, animation: u8) {
        let mut state = app.world_mut().resource_mut::<SceneState>();
        state.snapshot.self_char_id = Some(1);
        state.snapshot.entities = vec![pc(5, animation)];
        state.dirty = true;
    }

    fn rod_entity(app: &App) -> Option<Entity> {
        app.world()
            .resource::<TrackedEntities>()
            .by_id
            .get(&rod_actor_id(5))
            .copied()
    }

    #[test]
    fn a_fishing_character_gains_a_rod_actor_that_leaves_with_its_phase() {
        use ffxi_proto::decode::animation::{FISHING_START, NONE};
        let mut app = presentation_app(true);
        let angler = app
            .world_mut()
            .spawn((
                Transform::default(),
                WorldEntity {
                    id: 5,
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
            ))
            .id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(5, angler);
        publish(&mut app, FISHING_START);
        app.update();
        app.update();
        let rod = rod_entity(&app).expect("a rod actor while fishing");
        assert_eq!(
            app.world().get::<WorldEntity>(rod).map(|w| w.id),
            Some(rod_actor_id(5))
        );
        assert_eq!(
            app.world().resource::<FishingAnglers>().rod_phase(5),
            Some(0)
        );

        publish(&mut app, NONE);
        app.update();
        app.update();
        assert_eq!(rod_entity(&app), None, "phase 0 has no result to play out");
        assert!(
            app.world().get_entity(rod).is_err(),
            "the rod actor is despawned"
        );
    }

    #[test]
    fn omitting_the_plugin_spawns_no_rod_actor() {
        let mut app = presentation_app(false);
        publish(&mut app, ffxi_proto::decode::animation::FISHING_START);
        app.update();
        assert_eq!(rod_entity(&app), None);
        assert!(app.world().get_resource::<FishingAnglers>().is_none());
    }

    /// The local angler 5 in a fight, with a model that has `names`.
    fn fight_app(names: &[[u8; 4]]) -> (App, Entity) {
        use crate::ffxi_actor_render::test_support::render_actor_with_routines_for_test;
        let routines = names
            .iter()
            .map(|&name| {
                let stages = Vec::new();
                let routine = ffxi_dat::scheduler::Scheduler { name, stages };
                (ffxi_dat::datid::DatId::from_name(&name), routine)
            })
            .collect();
        let mut app = presentation_app(true);
        let angler = app
            .world_mut()
            .spawn((
                Transform::default(),
                WorldEntity {
                    id: 5,
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
            ))
            .id();
        app.world_mut().spawn((
            render_actor_with_routines_for_test(5, routines),
            ChildOf(angler),
        ));
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(5, angler);
        publish(&mut app, ffxi_proto::decode::animation::FISHING_FISH);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(5);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_server_status = ffxi_proto::decode::animation::FISHING_FISH;
        (app, angler)
    }

    /// The fight routines queued on `angler` after the arrow becomes `left`.
    fn held_after_arrow(app: &mut App, angler: Entity, left: Option<bool>) -> Vec<[u8; 4]> {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_fishing = Some(kuluu_snapshot::SelfFishing {
            phase: 1,
            fish_max: 0,
            fish_hp: 0,
            arrow: left.map(|left| kuluu_snapshot::FishingArrow {
                left,
                golden: false,
            }),
            size: None,
            fight_flags: None,
        });
        app.update();
        app.update();
        let active = app.world().get::<ActiveSchedulers>(angler);
        FIGHT_ROUTINES
            .into_iter()
            .filter(|name| active.is_some_and(|a| a.remaining_frames_named(name).is_some()))
            .collect()
    }

    #[test]
    fn the_local_arrow_side_drives_the_fight_routine() {
        let (mut app, angler) = fight_app(&FIGHT_ROUTINES);
        assert_eq!(held_after_arrow(&mut app, angler, None), [*b"fsh7"]);
        assert_eq!(held_after_arrow(&mut app, angler, Some(false)), [*b"fsh9"]);
        assert_eq!(held_after_arrow(&mut app, angler, None), [*b"fsh7"]);
        assert_eq!(held_after_arrow(&mut app, angler, Some(true)), [*b"fsh8"]);
    }

    #[test]
    fn a_model_without_the_arrow_routines_keeps_its_fight_pose() {
        let (mut app, angler) = fight_app(&[FIGHT_ROUTINE]);
        for arrow in [None, Some(false), Some(true), None] {
            assert_eq!(
                held_after_arrow(&mut app, angler, arrow),
                [*b"fsh7"],
                "{arrow:?}"
            );
        }
    }

    #[test]
    fn a_result_waits_for_its_routine_and_a_wait_or_fight_does_not_linger() {
        let angler = |phase, started| Angler {
            phase,
            fishing: false,
            rod_file: None,
            started,
            waited: 0.0,
            linger: 0.0,
            fight: None,
        };
        assert_eq!(result_linger(&angler(1, Some(1)), || 99.0), 0.0);
        assert_eq!(result_linger(&angler(6, Some(6)), || 42.0), 42.0);
        assert_eq!(
            result_linger(&angler(6, None), || 42.0),
            RESULT_START_WAIT_FRAMES
        );
    }

    /// The rod table and the DAT layout are interoperability data read from the install.
    #[test]
    fn installed_rod_models_carry_the_phase_routines_and_their_clips() {
        use ffxi_dat::resource_dir::ResourceDir;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Some(dll) = kuluu_render_core::dat_root::main_dll_for_root(root.root()) else {
            return;
        };
        // Willow Fishing Rod's look word: ranged slot 8 over model 10.
        let file = rod_file_id(&dll, 1, 0x8000 | 10).expect("Hume male rod base");
        let loc = root.resolve(file).expect("rod file in the file table");
        let dir = ResourceDir::from_bytes(std::fs::read(loc.path_under(&root)).unwrap());
        let routines = dir.collect_schedulers();
        let clips: Vec<String> = dir
            .collect_animations()
            .iter()
            .map(|a| a.id.as_str().to_string())
            .collect();
        let names = (0..=6)
            .map(|phase| phase_routine(phase).unwrap())
            .chain(crate::fishing_nudge::ARROW_ROUTINES);
        for name in names {
            let routine = routines
                .iter()
                .find(|s| s.name == name)
                .unwrap_or_else(|| panic!("rod has no {}", String::from_utf8_lossy(&name)));
            for stage in routine
                .stages
                .iter()
                .filter(|t| t.stage.kind == ffxi_dat::scheduler::StageKind::Motion)
            {
                let stem = String::from_utf8_lossy(&stage.stage.id)
                    .trim_end_matches('?')
                    .to_string();
                assert!(
                    clips.iter().any(|c| c.starts_with(&stem)),
                    "rod clip {stem}? missing from {clips:?}"
                );
            }
        }
        let loaded = crate::ffxi_actor_render::load_npc(&root, file).expect("rod loads as a model");
        assert!(!loaded.skel_meshes.is_empty(), "rod has a skinned mesh");
    }
}
