//! Baseline despawn sequence of a mob corpse, from its death to the server despawn.
//!
//! [`BaselineCorpseFadePlugin`] is the single owner of this sequence. It publishes the phase
//! as [`ActorDespawnSequence`] on the mob's wire entity. The body fade, the nameplate and the
//! model-attached effects read that phase instead of running their own timers.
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
//! * [`DespawnPhase::Gone`]: it stays invisible until the server ends the entity, about 1 to
//!   2 s later. The nameplate stays drawn through the hold, the fade and this phase
//!   (kuluu-next-ptu4.15).
//! * The server ends the entity in one of two ways. A despawn update removes the wire
//!   entity, the sequence and every child, the nameplate included, at once. Or a General
//!   update sets the dead mob's status to `DISAPPEAR` and no despawn follows. This is what
//!   a dynamic mob receives about 18.5 to 20.5 s after its death. The reference then draws
//!   neither the body nor the nameplate, but keeps the entity in its list
//!   (kuluu-next-w7r7.18). Kuluu presents this as [`DespawnPhase::Disappeared`].
//!
//! No server packet arrives between the death and the end of the entity, so the hold and
//! the fade are a client timer. The sequence starts when the death latch
//! ([`DeadFromAction`]) appears on the render root of a mob, or when a dead mob reports
//! `DISAPPEAR` first. The latch is on the root, and a new look publication replaces the
//! root, so the sequence keeps its time while the latch is briefly absent from a
//! replacement root. A raise reports the entity alive again; the sequence and its fade then
//! end, and the actor draws opaque again.
//!
//! The fade itself is a [`WholeActorFadeKind::Departure`] fade, drawn by
//! [`crate::actor_arrival::BaselineActorFadePlugin`]. Without that plugin, a corpse stays
//! opaque until the server ends it.
//!
//! Model-attached auto-run effects hide when the body stops drawing (see
//! `crate::particle_sim::AutoRunHold::Hidden`). That point is inferred: an effect attached
//! to an invisible body has nothing to draw on. Its reference timing is not observed. A
//! hidden effect keeps its started or stopped state, so a raise shows only the effects that
//! no stop stage ended.
//!
//! Unobserved branches: pets, player characters (they lie until a raise or a home point and
//! are not faded here), corpses already dead when they come into view, a despawn or a
//! `DISAPPEAR` that arrives during the hold or the fade (Kuluu then hides the body at once),
//! and a `DISAPPEAR` on a living mob (left to the actor visibility owners). The status value
//! of the late update is inferred from its timing and its effect; Kuluu logs it at the
//! `corpse` debug target.

use bevy::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use kuluu_snapshot::{status_type, EntityKind};

#[cfg(not(target_arch = "wasm32"))]
use crate::actor_arrival::{ActorArrivalSystems, WholeActorFade, WholeActorFadeKind};
#[cfg(not(target_arch = "wasm32"))]
use crate::components::WorldEntity;
#[cfg(not(target_arch = "wasm32"))]
use crate::entity_table::EntityTable;
#[cfg(not(target_arch = "wasm32"))]
use crate::ffxi_actor_render::FfxiRenderRoot;
#[cfg(not(target_arch = "wasm32"))]
use crate::scheduler_runtime::DeadFromAction;

/// Seconds that a corpse lies opaque, from the death latch to the start of its fade.
pub const CORPSE_HOLD_SECS: f32 = 15.5;

/// Seconds that a departure fade takes from opaque to invisible.
pub const CORPSE_FADE_SECS: f32 = 1.0;

/// Baseline corpse hold and fade for mobs.
#[cfg(not(target_arch = "wasm32"))]
pub struct BaselineCorpseFadePlugin;

#[cfg(not(target_arch = "wasm32"))]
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
    /// The corpse is invisible and waits for the server to end the entity. Its nameplate
    /// still draws.
    Gone,
    /// The server set the dead mob's status to `DISAPPEAR`. Neither the body, its nameplate
    /// nor its attached effects draw, but the entity stays until a despawn or zone change.
    Disappeared,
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

    /// Whether the body or its model-attached effects still draw.
    pub fn draws_body(self) -> bool {
        matches!(self, Self::Hold | Self::Fade)
    }

    /// Whether the overhead nameplate still draws.
    pub fn draws_nameplate(self) -> bool {
        self != Self::Disappeared
    }
}

/// The death facts of the wire entity with `id` in the entity table.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, Default)]
struct WireDeath {
    /// HP is 0.
    dead: bool,
    /// HP is 0 and the status is `DISAPPEAR`.
    disappeared: bool,
    status: u8,
}

#[cfg(not(target_arch = "wasm32"))]
fn wire_death(table: Option<&EntityTable>, id: u32) -> WireDeath {
    table
        .and_then(|table| table.get(id))
        .map(|record| {
            let entity = &record.entity;
            let dead = entity.hp_pct == Some(0);
            WireDeath {
                dead,
                disappeared: dead && entity.status == status_type::DISAPPEAR,
                status: entity.status,
            }
        })
        .unwrap_or_default()
}

/// A wire entity with its render root, despawn sequence and whole-actor fade.
#[cfg(not(target_arch = "wasm32"))]
type WireActor = (
    Entity,
    &'static WorldEntity,
    Option<&'static FfxiRenderRoot>,
    Option<&'static mut ActorDespawnSequence>,
    Option<&'static WholeActorFade>,
);

#[cfg(not(target_arch = "wasm32"))]
fn tick_despawn_sequence(
    time: Res<Time>,
    table: Option<Res<EntityTable>>,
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
        let death = wire_death(table.as_deref(), world.id);
        let departure = fade.filter(|fade| fade.kind == WholeActorFadeKind::Departure);
        let Some(mut sequence) = sequence else {
            if latched || death.disappeared {
                let phase = if death.disappeared {
                    DespawnPhase::Disappeared
                } else {
                    DespawnPhase::Hold
                };
                tracing::debug!(
                    target: "corpse",
                    wire = world.id,
                    status = death.status,
                    ?phase,
                    "despawn sequence starts"
                );
                commands.entity(wire).insert(ActorDespawnSequence {
                    elapsed: 0.0,
                    phase,
                });
            }
            continue;
        };
        // A replacement root has no latch until the next snapshot pass latches it again.
        // The entity table still reports the entity dead then, so the sequence keeps its time.
        if !latched && !death.dead {
            tracing::debug!(target: "corpse", wire = world.id, "despawn sequence ends: raise");
            let mut wire = commands.entity(wire);
            wire.remove::<ActorDespawnSequence>();
            if departure.is_some() {
                wire.remove::<WholeActorFade>();
            }
            continue;
        }
        sequence.elapsed += time.delta_secs();
        // The server's `DISAPPEAR` ends the client timer, and nothing but a raise or the
        // entity's removal undoes it.
        let phase = if death.disappeared || sequence.phase == DespawnPhase::Disappeared {
            DespawnPhase::Disappeared
        } else {
            DespawnPhase::at(sequence.elapsed)
        };
        if phase != sequence.phase {
            tracing::debug!(
                target: "corpse",
                wire = world.id,
                elapsed = sequence.elapsed,
                status = death.status,
                ?phase,
                "despawn sequence phase"
            );
            sequence.phase = phase;
        }
        let Some(root) = root else {
            continue;
        };
        let ramp = sequence.elapsed - CORPSE_HOLD_SECS;
        let fade_elapsed = match phase {
            DespawnPhase::Hold => continue,
            DespawnPhase::Fade | DespawnPhase::Gone => ramp,
            DespawnPhase::Disappeared => ramp.max(CORPSE_FADE_SECS),
        };
        // A new look publication replaces the fade and its root, so the fade is started
        // again on the current root at the same point of its ramp. A `DISAPPEAR` during the
        // hold or the fade moves the ramp to its end.
        let current = departure.filter(|fade| fade.actor_root == root);
        if current.is_none_or(|fade| {
            phase == DespawnPhase::Disappeared && fade.elapsed < CORPSE_FADE_SECS
        }) {
            commands.entity(wire).insert(WholeActorFade {
                elapsed: fade_elapsed,
                actor_root: root,
                kind: WholeActorFadeKind::Departure,
            });
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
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

    /// Puts the wire entity `id` in the entity table as a dead mob.
    fn dead_on_snapshot(app: &mut App, id: u32) {
        mob_in_table(app, id, Some(0), 0);
    }

    /// Puts the wire entity `id` in the entity table as a mob with `hp_pct` and `status`.
    fn mob_in_table(app: &mut App, id: u32, hp_pct: Option<u8>, status: u8) {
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
            hp_pct,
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
            status,
            char_flags: Default::default(),
            monstrosity: false,
            name_vis: None,
        };
        app.world_mut()
            .get_resource_or_init::<EntityTable>()
            .upsert(&entity);
    }

    /// A normal mob's kill: the mob dies in the entity table, and the server despawn removes
    /// it after the corpse is gone. The model-attached effect is a child of the render root.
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

    fn phase(app: &App, wire: Entity) -> Option<DespawnPhase> {
        sequence(app, wire).map(|s| s.phase)
    }

    /// A dynamic mob's kill: no despawn follows, but about 19 s after the death the server
    /// sets the dead mob's status to `DISAPPEAR`. The body, nameplate and effects stop
    /// drawing; the wire entity and its children stay until a despawn or zone change.
    #[test]
    fn a_dead_mob_set_to_disappear_hides_everything_but_keeps_the_entity() {
        let mut app = app();
        let (wire, root, slot) = spawn_actor(&mut app, EntityKind::Mob);
        let effect = app.world_mut().spawn(ChildOf(root)).id();
        dead_on_snapshot(&mut app, 1);
        app.world_mut()
            .entity_mut(root)
            .insert(DeadFromAction::default());
        advance(&mut app, 17.5);
        assert_eq!(phase(&app, wire), Some(DespawnPhase::Gone));
        assert!(DespawnPhase::Gone.draws_nameplate());
        assert!(!DespawnPhase::Gone.draws_body());

        advance(&mut app, 1.5);
        mob_in_table(&mut app, 1, Some(0), status_type::DISAPPEAR);
        app.update();
        assert_eq!(phase(&app, wire), Some(DespawnPhase::Disappeared));
        assert!(!DespawnPhase::Disappeared.draws_nameplate());
        assert!(!DespawnPhase::Disappeared.draws_body());
        assert_eq!(gain(&mut app, slot), f32::MIN_POSITIVE);
        for kept in [wire, root, effect] {
            assert!(app.world().get_entity(kept).is_ok());
        }

        advance(&mut app, 10.0);
        assert_eq!(phase(&app, wire), Some(DespawnPhase::Disappeared));

        // A later spawn that reuses the id arrives alive; the raise clears the latch.
        mob_in_table(&mut app, 1, Some(100), 0);
        app.world_mut().entity_mut(root).remove::<DeadFromAction>();
        app.update();
        assert_eq!(sequence(&app, wire), None);
        assert_eq!(fade(&app, wire), None);
        assert_eq!(gain(&mut app, slot), 0.0, "the new spawn draws opaque");
    }

    /// The reference order of a `DISAPPEAR` before the corpse fade is not observed. Kuluu
    /// hides the body at once instead of finishing the hold.
    #[test]
    fn a_disappear_during_the_hold_hides_the_body_at_once() {
        let mut app = app();
        let (wire, root, slot) = spawn_actor(&mut app, EntityKind::Mob);
        dead_on_snapshot(&mut app, 1);
        app.world_mut()
            .entity_mut(root)
            .insert(DeadFromAction::default());
        advance(&mut app, 5.0);
        assert_eq!(gain(&mut app, slot), 0.0);

        mob_in_table(&mut app, 1, Some(0), status_type::DISAPPEAR);
        advance(&mut app, 0.2);
        assert_eq!(phase(&app, wire), Some(DespawnPhase::Disappeared));
        assert_eq!(gain(&mut app, slot), f32::MIN_POSITIVE);
        let fade = fade(&app, wire).expect("the body is held invisible");
        assert!(fade.elapsed >= CORPSE_FADE_SECS);
    }

    /// A dead mob whose render root never latched the death still ends on `DISAPPEAR`.
    #[test]
    fn a_dead_mob_that_disappears_without_the_latch_starts_disappeared() {
        let mut app = app();
        let (wire, _, slot) = spawn_actor(&mut app, EntityKind::Mob);
        mob_in_table(&mut app, 1, Some(0), status_type::DISAPPEAR);
        advance(&mut app, 0.2);
        assert_eq!(phase(&app, wire), Some(DespawnPhase::Disappeared));
        assert_eq!(gain(&mut app, slot), f32::MIN_POSITIVE);
    }

    /// `DISAPPEAR` on a living mob is not a despawn sequence.
    #[test]
    fn a_living_mob_in_disappear_starts_no_sequence() {
        let mut app = app();
        let (wire, _, slot) = spawn_actor(&mut app, EntityKind::Mob);
        mob_in_table(&mut app, 1, Some(100), status_type::DISAPPEAR);
        advance(&mut app, 0.5);
        assert_eq!(sequence(&app, wire), None);
        assert_eq!(gain(&mut app, slot), 0.0);
    }

    /// A look publication replaces the render root. The new root carries no latch until the
    /// next snapshot pass, but the entity table still reports the mob dead, so the sequence keeps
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
