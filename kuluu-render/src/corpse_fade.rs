//! Baseline despawn sequence of a mob corpse, from its death to the server despawn.
//!
//! [`BaselineCorpseFadePlugin`] is the single owner of this sequence. It publishes the phase
//! as [`ActorDespawnSequence`] on the mob's wire entity, and other presentation reads that
//! phase instead of running its own timer.
//!
//! Observed reference rule (pinned reference 4cb22de, game 30261102_0, baseline profile;
//! the trial is recorded on Beads issue kuluu-next-ptu4.8):
//!
//! * The death motion comes from the model's own `dead` routine. That routine has no fade
//!   stage.
//! * [`DespawnPhase::Hold`]: the corpse lies fully textured and opaque until about
//!   [`CORPSE_HOLD_SECS`] after the death latch.
//! * [`DespawnPhase::Fade`]: it fades out by whole-actor alpha over about
//!   [`CORPSE_FADE_SECS`]. Its colours do not change. Over a brown floor a fading red body
//!   reads brown, as the bird trial on kuluu-next-w7r7.12 shows.
//! * [`DespawnPhase::Gone`]: it stays invisible until the server despawn removes the entity,
//!   about 1 to 2 s later.
//! * The nameplate stays drawn through all three phases and goes with the despawn
//!   (kuluu-next-ptu4.15). So the nameplate owner reads no phase.
//!
//! No server packet arrives between the death and the despawn, so the sequence is a client
//! timer. It starts when the death latch ([`DeadFromAction`]) appears on the render root of
//! a mob. The latch is on the root, and a new look publication replaces the root, so the
//! sequence keeps its time while the latch is briefly absent from a replacement root. A
//! raise reports the entity alive again; the sequence and its fade then end, and the actor
//! draws opaque again. A despawn or zone change removes the wire entity, the sequence and
//! every child, the nameplate included, at once.
//!
//! The fade itself is a [`WholeActorFadeKind::Departure`] fade, drawn by
//! [`crate::actor_arrival::BaselineActorFadePlugin`]. Without that plugin, a corpse stays
//! opaque until its despawn.
//!
//! Model-attached auto-run effects stop when the sequence reaches [`DespawnPhase::Gone`]
//! (see `crate::particle_sim::AutoRunSuspension`). That point is inferred: an effect attached
//! to an invisible body has nothing to draw on. Its reference timing is not observed.
//!
//! Unobserved branches: pets, player characters (they lie until a raise or a home point and
//! are not faded here), corpses already dead when they come into view, and a despawn that
//! arrives before the timer ends.

use bevy::prelude::*;
use kuluu_snapshot::EntityKind;

pub use crate::actor_arrival::CORPSE_FADE_SECS;
use crate::actor_arrival::{ActorArrivalSystems, WholeActorFade, WholeActorFadeKind};
use crate::components::WorldEntity;
use crate::ffxi_actor_render::FfxiRenderRoot;
use crate::scheduler_runtime::DeadFromAction;
use crate::snapshot::SceneState;

/// Seconds that a corpse lies opaque, from the death latch to the start of its fade.
pub const CORPSE_HOLD_SECS: f32 = 15.5;

/// Baseline corpse hold and fade for mobs.
pub struct BaselineCorpseFadePlugin;

impl Plugin for BaselineCorpseFadePlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(Update, DespawnSequenceSystems.after(ActorArrivalSystems))
            .add_systems(Update, tick_despawn_sequence.in_set(DespawnSequenceSystems));
    }
}

/// The system that advances [`ActorDespawnSequence`]. Readers of the phase order after it
/// to see the phase of the current frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct DespawnSequenceSystems;

/// The despawn sequence of a dead mob, on its wire entity.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ActorDespawnSequence {
    /// Seconds since the death latch.
    pub elapsed: f32,
    pub phase: DespawnPhase,
}

/// What a dead mob presents at one point of its despawn sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DespawnPhase {
    /// The corpse lies opaque.
    Hold,
    /// The corpse fades out by whole-actor alpha.
    Fade,
    /// The corpse is invisible and waits for the server despawn.
    Gone,
}

impl DespawnPhase {
    /// The phase `elapsed` seconds after the death latch.
    pub fn at(elapsed: f32) -> Self {
        if elapsed < CORPSE_HOLD_SECS {
            Self::Hold
        } else if elapsed < CORPSE_HOLD_SECS + CORPSE_FADE_SECS {
            Self::Fade
        } else {
            Self::Gone
        }
    }
}

/// Whether the wire entity with `id` is dead on the current snapshot.
fn snapshot_dead(state: Option<&SceneState>, id: u32) -> bool {
    state.is_some_and(|state| {
        state
            .snapshot
            .entities
            .iter()
            .any(|entity| entity.id == id && entity.hp_pct == Some(0))
    })
}

/// A wire entity with its render root, despawn sequence and whole-actor fade.
type WireActor = (
    Entity,
    &'static WorldEntity,
    Option<&'static FfxiRenderRoot>,
    Option<&'static mut ActorDespawnSequence>,
    Option<&'static WholeActorFade>,
);

fn tick_despawn_sequence(
    time: Res<Time>,
    state: Option<Res<SceneState>>,
    mut commands: Commands,
    mut wires: Query<WireActor>,
    dead: Query<(), With<DeadFromAction>>,
) {
    for (wire, world, root, sequence, fade) in &mut wires {
        if world.kind != EntityKind::Mob {
            continue;
        }
        let root = root.map(|root| root.0);
        let latched = root.is_some_and(|root| dead.contains(root));
        let departure = fade.filter(|fade| fade.kind == WholeActorFadeKind::Departure);
        let Some(mut sequence) = sequence else {
            if latched {
                tracing::debug!(target: "corpse", wire = world.id, "despawn sequence starts");
                commands.entity(wire).insert(ActorDespawnSequence {
                    elapsed: 0.0,
                    phase: DespawnPhase::Hold,
                });
            }
            continue;
        };
        // A replacement root has no latch until the next snapshot pass latches it again.
        // The snapshot still reports the entity dead then, so the sequence keeps its time.
        if !latched && !snapshot_dead(state.as_deref(), world.id) {
            tracing::debug!(target: "corpse", wire = world.id, "despawn sequence ends: raise");
            let mut wire = commands.entity(wire);
            wire.remove::<ActorDespawnSequence>();
            if departure.is_some() {
                wire.remove::<WholeActorFade>();
            }
            continue;
        }
        sequence.elapsed += time.delta_secs();
        let phase = DespawnPhase::at(sequence.elapsed);
        if phase != sequence.phase {
            tracing::debug!(
                target: "corpse",
                wire = world.id,
                elapsed = sequence.elapsed,
                ?phase,
                "despawn sequence phase"
            );
            sequence.phase = phase;
        }
        let Some(root) = root else {
            continue;
        };
        // A new look publication replaces the fade and its root, so the fade is started
        // again on the current root at the same point of its ramp.
        if phase != DespawnPhase::Hold && departure.is_none_or(|fade| fade.actor_root != root) {
            commands.entity(wire).insert(WholeActorFade {
                elapsed: sequence.elapsed - CORPSE_HOLD_SECS,
                actor_root: root,
                kind: WholeActorFadeKind::Departure,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor_arrival::BaselineActorFadePlugin;
    use crate::ffxi_actor_render::FfxiActorMeshChild;
    use crate::skinned_ffxi_material::{
        FfxiInstance, FfxiInstanceSlot, FfxiSkinRegistry, FfxiSkinnedMaterial,
        FfxiSkinnedMaterialCache,
    };
    use bevy::mesh::MeshTag;
    use std::time::Duration;

    const STEP: Duration = Duration::from_millis(100);

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Assets<FfxiSkinnedMaterial>>()
            .init_resource::<FfxiSkinnedMaterialCache>()
            .init_resource::<FfxiSkinRegistry>()
            .init_resource::<Time>()
            .add_plugins((BaselineActorFadePlugin, BaselineCorpseFadePlugin));
        app
    }

    /// Spawns a wire entity of `kind` with a render root that has one opaque part.
    fn spawn_actor(app: &mut App, kind: EntityKind) -> (Entity, Entity, u32) {
        let world = app.world_mut();
        let opaque = world.resource_scope(|world, mut cache: Mut<FfxiSkinnedMaterialCache>| {
            cache.get_or_create(
                None,
                &mut world.resource_mut::<Assets<FfxiSkinnedMaterial>>(),
            )
        });
        let wire = world
            .spawn(WorldEntity {
                id: 1,
                act_index: 1,
                kind,
            })
            .id();
        let root = world.spawn((Transform::default(), ChildOf(wire))).id();
        let slot = world
            .resource_mut::<FfxiSkinRegistry>()
            .alloc_instance(FfxiInstance::default());
        world.spawn((
            Mesh3d(Handle::default()),
            MeshMaterial3d(opaque),
            MeshTag::new(slot),
            FfxiInstanceSlot(slot),
            FfxiActorMeshChild,
            ChildOf(root),
        ));
        world.entity_mut(wire).insert(FfxiRenderRoot(root));
        (wire, root, slot)
    }

    fn advance(app: &mut App, secs: f32) {
        let steps = (secs / STEP.as_secs_f32()).round() as u32;
        for _ in 0..steps {
            app.world_mut().resource_mut::<Time>().advance_by(STEP);
            app.update();
        }
    }

    fn gain(app: &mut App, slot: u32) -> f32 {
        app.world_mut()
            .resource_mut::<FfxiSkinRegistry>()
            .instance_mut(slot)
            .composite_gain
    }

    fn fade(app: &App, wire: Entity) -> Option<WholeActorFade> {
        app.world().get::<WholeActorFade>(wire).copied()
    }

    fn sequence(app: &App, wire: Entity) -> Option<ActorDespawnSequence> {
        app.world().get::<ActorDespawnSequence>(wire).copied()
    }

    /// Puts the wire entity `id` on the snapshot as a dead mob.
    fn dead_on_snapshot(app: &mut App, id: u32) {
        let entity = kuluu_snapshot::Entity {
            id,
            act_index: 1,
            kind: EntityKind::Mob,
            name: None,
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: Some(0),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            name_vis: None,
        };
        app.world_mut()
            .get_resource_or_init::<SceneState>()
            .snapshot
            .entities
            .push(entity);
    }

    /// A synmob-style kill: the mob dies on the snapshot, and the server despawn removes it
    /// after the corpse is gone. The model-attached effect is a child of the render root.
    #[test]
    fn a_mob_death_runs_hold_fade_gone_and_the_despawn_ends_everything() {
        let mut app = app();
        let (wire, root, slot) = spawn_actor(&mut app, EntityKind::Mob);
        let effect = app.world_mut().spawn(ChildOf(root)).id();
        dead_on_snapshot(&mut app, 1);
        app.world_mut()
            .entity_mut(root)
            .insert(DeadFromAction::default());
        app.update();
        assert_eq!(
            sequence(&app, wire).map(|s| s.phase),
            Some(DespawnPhase::Hold)
        );

        advance(&mut app, 15.0);
        assert_eq!(
            sequence(&app, wire).map(|s| s.phase),
            Some(DespawnPhase::Hold)
        );
        assert_eq!(gain(&mut app, slot), 0.0, "the held corpse is opaque");

        advance(&mut app, 1.0);
        assert_eq!(
            sequence(&app, wire).map(|s| s.phase),
            Some(DespawnPhase::Fade)
        );
        let fading = gain(&mut app, slot);
        assert!(
            fading > 0.0 && fading < 1.0,
            "the corpse fades, got {fading}"
        );

        advance(&mut app, 1.0);
        assert_eq!(
            sequence(&app, wire).map(|s| s.phase),
            Some(DespawnPhase::Gone)
        );
        assert_eq!(
            gain(&mut app, slot),
            f32::MIN_POSITIVE,
            "the corpse is invisible"
        );

        // The server despawn about 1.5 s later removes the wire entity and its children.
        advance(&mut app, 1.5);
        assert!(app.world().get_entity(effect).is_ok());
        app.world_mut().entity_mut(wire).despawn();
        app.update();
        for gone in [wire, root, effect] {
            assert!(app.world().get_entity(gone).is_err());
        }
    }

    /// A look publication replaces the render root. The new root carries no latch until the
    /// next snapshot pass, but the snapshot still reports the mob dead, so the sequence keeps
    /// its time and the fade starts on schedule on the new root.
    #[test]
    fn a_replacement_root_without_the_latch_keeps_the_sequence_time() {
        let mut app = app();
        let (wire, root, _) = spawn_actor(&mut app, EntityKind::Mob);
        dead_on_snapshot(&mut app, 1);
        app.world_mut()
            .entity_mut(root)
            .insert(DeadFromAction::default());
        advance(&mut app, 10.0);

        let new_root = app
            .world_mut()
            .spawn((Transform::default(), ChildOf(wire)))
            .id();
        app.world_mut()
            .entity_mut(wire)
            .insert(FfxiRenderRoot(new_root));
        app.world_mut().entity_mut(root).despawn();
        advance(&mut app, 0.2);
        let held = sequence(&app, wire).expect("the sequence survives the root swap");
        assert!(
            held.elapsed > 10.0,
            "the hold keeps its time, got {}",
            held.elapsed
        );

        app.world_mut()
            .entity_mut(new_root)
            .insert(DeadFromAction::default());
        advance(&mut app, CORPSE_HOLD_SECS - 10.0);
        let fade = fade(&app, wire).expect("the fade starts on schedule");
        assert_eq!(fade.actor_root, new_root);
    }

    #[test]
    fn a_mob_corpse_holds_opaque_then_fades_by_alpha_and_stays_invisible() {
        let mut app = app();
        let (wire, root, slot) = spawn_actor(&mut app, EntityKind::Mob);
        app.world_mut()
            .entity_mut(root)
            .insert(DeadFromAction::default());
        advance(&mut app, CORPSE_HOLD_SECS - 0.5);
        assert_eq!(
            fade(&app, wire),
            None,
            "the corpse lies opaque during the hold"
        );
        assert_eq!(gain(&mut app, slot), 0.0);

        advance(&mut app, 0.5 + CORPSE_FADE_SECS / 2.0);
        let half = gain(&mut app, slot);
        assert!(
            (0.4..=0.6).contains(&half),
            "half way through the fade the corpse is half transparent, got {half}"
        );

        advance(&mut app, CORPSE_FADE_SECS);
        let gone = gain(&mut app, slot);
        assert_eq!(gone, f32::MIN_POSITIVE);
        assert!(
            gone > 0.0 && gone < 1e-3,
            "the corpse is invisible, got {gone}"
        );
        assert_eq!(
            fade(&app, wire).map(|fade| fade.kind),
            Some(WholeActorFadeKind::Departure),
            "the faded corpse stays invisible until the despawn"
        );
        let depth_draws = app
            .world_mut()
            .query_filtered::<(), With<crate::actor_arrival::WholeActorFadeDepth>>()
            .iter(app.world())
            .count();
        assert_eq!(depth_draws, 0, "an invisible corpse writes no depth");
    }

    #[test]
    fn a_raise_cancels_the_fade_and_restores_the_opaque_actor() {
        let mut app = app();
        let (wire, root, slot) = spawn_actor(&mut app, EntityKind::Mob);
        app.world_mut()
            .entity_mut(root)
            .insert(DeadFromAction::default());
        advance(&mut app, CORPSE_HOLD_SECS + CORPSE_FADE_SECS / 2.0);
        assert!(fade(&app, wire).is_some());

        app.world_mut().entity_mut(root).remove::<DeadFromAction>();
        advance(&mut app, 0.2);
        assert_eq!(fade(&app, wire), None);
        assert!(app.world().get::<ActorDespawnSequence>(wire).is_none());
        assert_eq!(gain(&mut app, slot), 0.0, "the raised actor draws opaque");

        // A second death starts a new hold from zero.
        app.world_mut()
            .entity_mut(root)
            .insert(DeadFromAction::default());
        advance(&mut app, CORPSE_HOLD_SECS - 0.5);
        assert_eq!(fade(&app, wire), None);
    }

    #[test]
    fn player_corpses_are_not_faded() {
        let mut app = app();
        let (wire, root, slot) = spawn_actor(&mut app, EntityKind::Pc);
        app.world_mut()
            .entity_mut(root)
            .insert(DeadFromAction::default());
        advance(&mut app, CORPSE_HOLD_SECS + CORPSE_FADE_SECS + 1.0);
        assert_eq!(fade(&app, wire), None);
        assert_eq!(gain(&mut app, slot), 0.0);
    }

    #[test]
    fn a_new_root_during_the_fade_continues_the_fade_on_that_root() {
        let mut app = app();
        let (wire, root, _) = spawn_actor(&mut app, EntityKind::Mob);
        app.world_mut()
            .entity_mut(root)
            .insert(DeadFromAction::default());
        advance(&mut app, CORPSE_HOLD_SECS + 0.3);

        let new_root = app
            .world_mut()
            .spawn((
                Transform::default(),
                DeadFromAction::default(),
                ChildOf(wire),
            ))
            .id();
        app.world_mut()
            .entity_mut(wire)
            .insert(FfxiRenderRoot(new_root));
        app.world_mut().entity_mut(root).despawn();
        advance(&mut app, 0.1);
        let fade = fade(&app, wire).expect("the fade continues");
        assert_eq!(fade.actor_root, new_root);
        assert!(
            fade.elapsed >= 0.3,
            "the ramp keeps its progress, got {}",
            fade.elapsed
        );
    }
}
