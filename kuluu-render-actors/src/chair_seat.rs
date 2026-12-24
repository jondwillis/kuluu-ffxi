//! The chair a `/sitchair` character sits on.
//!
//! [`ChairSeatPlugin`] owns the chair model. The seated pose itself is the actor's chair rest
//! ([`ffxi_actor::actor_state::RestKind::Chair`]), so omitting this plugin leaves a seated
//! character with no chair.
//!
//! Observable contract (`docs/action-shorthand-observations.json` rows /sitchair):
//!
//! * While the server reports a chair status, a second model stands at the character's place.
//!   Its file is [`CHAIR_FILE_BASE`] plus the chair number.
//! * The model's `init` routine fades the chair in.
//! * When the status ends, the model's `chi2` routine fades it out and it goes.

use std::collections::HashMap;

use bevy::prelude::*;
use kuluu_snapshot::SceneSnapshot;

use crate::ffxi_actor_render::{ActorSubject, FfxiRenderActor, LoadActorRequest};
use crate::routine_timeline::{enqueue_routine, ActionTarget, ActiveScheduler, RoutineLookup};
use crate::scene::TrackedEntities;
use kuluu_render_core::components::{InGameEntity, WorldEntity};
use kuluu_render_core::frame_clock::ROUTINE_FPS;
use kuluu_render_core::snapshot::SceneState;

/// Marks the synthetic world id of a chair actor. Server ids for characters stay below it, and
/// the mount and fishing-rod bits stay clear.
pub const CHAIR_ACTOR_ID_BIT: u32 = 0x1000_0000;

/// The first chair model file. Chair 0 is the plain chair; each later number is the next file.
const CHAIR_FILE_BASE: u32 = 100_507;

/// The last chair number with a model file on the retail-2026-11 install.
const LAST_CHAIR_MODEL: u8 = 12;

/// The routine that fades a chair out.
const FADE_OUT_ROUTINE: [u8; 4] = *b"chi2";

pub fn chair_actor_id(sitter_id: u32) -> u32 {
    sitter_id | CHAIR_ACTOR_ID_BIT
}

/// The sitter a [`chair_actor_id`] belongs to, or `None` for any other world id.
pub fn chair_sitter(world_id: u32) -> Option<u32> {
    (world_id & CHAIR_ACTOR_ID_BIT != 0
        && world_id
            & (crate::scene::MOUNT_ACTOR_ID_BIT | crate::fishing_rod::FISHING_ROD_ACTOR_ID_BIT)
            == 0)
        .then_some(world_id & !CHAIR_ACTOR_ID_BIT)
}

/// The chair model file for a chair number. A number past the models takes the plain chair.
pub fn chair_file_id(chair: u8) -> u32 {
    let chair = if chair <= LAST_CHAIR_MODEL { chair } else { 0 };
    CHAIR_FILE_BASE + u32::from(chair)
}

/// The chair each character sits on this frame. The local character's own status byte decides
/// for it.
fn seated(snapshot: &SceneSnapshot) -> HashMap<u32, u8> {
    use ffxi_proto::decode::animation::chair_index;
    snapshot
        .entities
        .iter()
        .filter_map(|e| {
            let status = if snapshot.self_char_id == Some(e.id) {
                snapshot.self_server_status
            } else {
                e.animation
            };
            chair_index(status).map(|chair| (e.id, chair))
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Chair {
    file: u32,
    /// Routine frames left of the fade-out, once the sitter has risen.
    fading: Option<f32>,
}

/// Chairs that stand, keyed by the sitter's world id.
#[derive(Resource, Debug, Default)]
pub struct Chairs {
    by_sitter: HashMap<u32, Chair>,
}

/// What a snapshot asks of the chairs.
#[derive(Debug, Default, PartialEq)]
struct Changes {
    /// Sitters whose chair starts to fade out.
    fade: Vec<u32>,
    /// Sitters who sat again during the fade: their chair model starts over.
    reseated: Vec<u32>,
}

impl Chairs {
    fn observe(&mut self, seen: &HashMap<u32, u8>) -> Changes {
        let mut changes = Changes::default();
        for (&id, &chair) in seen {
            let file = chair_file_id(chair);
            let previous = self.by_sitter.insert(id, Chair { file, fading: None });
            if previous.is_some_and(|c| c.fading.is_some()) {
                changes.reseated.push(id);
            }
        }
        for (&id, chair) in self.by_sitter.iter_mut() {
            if chair.fading.is_none() && !seen.contains_key(&id) {
                // Replaced by the routine's own length when it is queued.
                chair.fading = Some(f32::MAX);
                changes.fade.push(id);
            }
        }
        changes
    }

    /// Advances the fades and returns the sitters whose chair is gone.
    fn retire(&mut self, dt_frames: f32, live: impl Fn(u32) -> bool) -> Vec<u32> {
        let mut gone = Vec::new();
        self.by_sitter.retain(|&id, chair| {
            let done = match chair.fading.as_mut() {
                Some(left) => {
                    *left -= dt_frames;
                    *left <= 0.0
                }
                None => false,
            };
            let keep = live(id) && !done;
            if !keep {
                gone.push(id);
            }
            keep
        });
        gone
    }
}

/// The model loaded on a chair actor.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChairModel(pub u32);

/// Draws the chair under a `/sitchair` character.
pub struct ChairSeatPlugin;

/// Systems of [`ChairSeatPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChairSeatSet {
    /// Spawns, fades and removes chair actors.
    Reconcile,
    /// Places each chair at its sitter. Runs after mounts are pinned.
    Pin,
}

impl Plugin for ChairSeatPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Chairs>()
            .configure_sets(
                Update,
                (
                    ChairSeatSet::Reconcile
                        .after(crate::scene::sync_entities_system)
                        .before(crate::ffxi_actor_render::tick_live_ffxi_actors),
                    ChairSeatSet::Pin.after(crate::scene::pin_mount_actors_system),
                ),
            )
            .add_systems(
                Update,
                (
                    reconcile_chairs.in_set(ChairSeatSet::Reconcile),
                    pin_chairs.in_set(ChairSeatSet::Pin),
                ),
            );
    }
}

/// The world the chair actors live in: tracked ids, spawned entities and model loads.
#[derive(bevy::ecs::system::SystemParam)]
struct ChairActors<'w, 's> {
    tracked: ResMut<'w, TrackedEntities>,
    models: Query<'w, 's, Option<&'static ChairModel>>,
    transforms: Query<'w, 's, &'static Transform, With<WorldEntity>>,
    actors: Query<'w, 's, (&'static FfxiRenderActor, &'static ChildOf)>,
    load_actor: MessageWriter<'w, LoadActorRequest>,
    commands: Commands<'w, 's>,
}

fn reconcile_chairs(
    time: Res<Time>,
    state: Res<SceneState>,
    mut chairs: ResMut<Chairs>,
    world: ChairActors,
) {
    let ChairActors {
        mut tracked,
        models,
        transforms,
        actors,
        mut load_actor,
        mut commands,
    } = world;
    let snapshot = &state.snapshot;
    if state.dirty {
        let changes = chairs.observe(&seated(snapshot));
        for sitter in changes.reseated {
            if let Some(owner) = tracked.by_id.remove(&chair_actor_id(sitter)) {
                commands.entity(owner).try_despawn();
            }
        }
        for sitter in changes.fade {
            let chair_id = chair_actor_id(sitter);
            let frames = tracked
                .by_id
                .get(&chair_id)
                .and_then(|&owner| {
                    let (actor, _) = actors
                        .iter()
                        .find(|(a, p)| a.world_id == chair_id && p.parent() == owner)?;
                    let routine = ActiveScheduler::from_routine(
                        &RoutineLookup::new().with_actor(actor.routines()),
                        &FADE_OUT_ROUTINE,
                    )?;
                    let frames = routine.end_frame() as f32;
                    enqueue_routine(&mut commands, owner, routine.with_target(Some(owner)));
                    commands
                        .entity(owner)
                        .try_insert_if_new(actor.action_assets().clone())
                        .try_insert_if_new(ActionTarget(None));
                    Some(frames)
                })
                .unwrap_or(0.0);
            if let Some(chair) = chairs.by_sitter.get_mut(&sitter) {
                chair.fading = Some(frames);
            }
        }
    }

    let live: std::collections::HashSet<u32> = snapshot.entities.iter().map(|e| e.id).collect();
    for sitter in chairs.retire(time.delta_secs() * ROUTINE_FPS, |id| live.contains(&id)) {
        if let Some(owner) = tracked.by_id.remove(&chair_actor_id(sitter)) {
            commands.entity(owner).try_despawn();
        }
    }

    for (&sitter, chair) in &chairs.by_sitter {
        let chair_id = chair_actor_id(sitter);
        let Some(&sitter_e) = tracked.by_id.get(&sitter) else {
            continue;
        };
        let existing = tracked
            .by_id
            .get(&chair_id)
            .copied()
            .filter(|&e| models.get(e).is_ok());
        let chair_e = match existing {
            Some(e) => e,
            None => {
                let Some(wire) = snapshot.entities.iter().find(|e| e.id == sitter) else {
                    continue;
                };
                let e = commands
                    .spawn((
                        InGameEntity,
                        WorldEntity {
                            id: chair_id,
                            act_index: wire.act_index,
                            kind: wire.kind,
                        },
                        transforms.get(sitter_e).copied().unwrap_or_default(),
                        Visibility::default(),
                    ))
                    .id();
                tracked.by_id.insert(chair_id, e);
                e
            }
        };
        let current = existing.and_then(|e| models.get(e).ok().flatten().copied());
        if current != Some(ChairModel(chair.file)) {
            load_actor.write(LoadActorRequest {
                entity_id: chair_id,
                subject: ActorSubject::Npc {
                    file_id: chair.file,
                    graph_size: 0,
                    scale_percent: None,
                },
            });
            commands.entity(chair_e).try_insert(ChairModel(chair.file));
        }
    }
}

fn pin_chairs(
    chairs: Res<Chairs>,
    tracked: Res<TrackedEntities>,
    mut transforms: Query<&mut Transform, With<WorldEntity>>,
) {
    for &sitter in chairs.by_sitter.keys() {
        let (Some(&sitter_e), Some(&chair_e)) = (
            tracked.by_id.get(&sitter),
            tracked.by_id.get(&chair_actor_id(sitter)),
        ) else {
            continue;
        };
        let Ok(sitter_tf) = transforms.get(sitter_e).copied() else {
            continue;
        };
        if let Ok(mut chair_tf) = transforms.get_mut(chair_e) {
            *chair_tf = sitter_tf;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chair_ids_are_reversible_and_disjoint_from_rod_and_mount_ids() {
        let sitter = 0x0001_2345;
        let chair = chair_actor_id(sitter);
        assert_eq!(chair_sitter(chair), Some(sitter));
        assert_eq!(chair_sitter(sitter), None);
        assert_eq!(chair_sitter(crate::scene::mount_actor_id(sitter)), None);
        assert_eq!(crate::fishing_rod::rod_angler(chair), None);
    }

    #[test]
    fn chair_files_follow_the_number_and_fall_back_to_the_plain_chair() {
        assert_eq!(chair_file_id(0), CHAIR_FILE_BASE);
        assert_eq!(chair_file_id(9), CHAIR_FILE_BASE + 9);
        assert_eq!(chair_file_id(20), CHAIR_FILE_BASE);
    }

    #[test]
    fn a_risen_sitter_keeps_its_chair_for_the_fade_then_loses_it() {
        let mut chairs = Chairs::default();
        chairs.observe(&HashMap::from([(5, 0)]));
        let changes = chairs.observe(&HashMap::new());
        assert_eq!(changes.fade, vec![5]);
        chairs.by_sitter.get_mut(&5).unwrap().fading = Some(100.0);
        assert!(chairs.retire(60.0, |_| true).is_empty());
        assert!(chairs.observe(&HashMap::new()).fade.is_empty());
        assert_eq!(chairs.retire(60.0, |_| true), vec![5]);
    }

    #[test]
    fn a_departed_sitter_loses_the_chair_at_once() {
        let mut chairs = Chairs::default();
        chairs.observe(&HashMap::from([(5, 0)]));
        assert_eq!(chairs.retire(1.0, |_| false), vec![5]);
    }
}
