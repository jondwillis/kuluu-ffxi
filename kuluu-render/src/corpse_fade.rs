//! Baseline presentation of a mob corpse between its death and the server despawn.
//!
//! Observed reference rule (pinned reference 4cb22de, game 30261102_0, baseline profile;
//! the trial is recorded on Beads issue kuluu-next-ptu4.8):
//!
//! * The death motion comes from the model's own `dead` routine. That routine has no fade
//!   stage.
//! * The corpse then lies fully textured and opaque until about [`CORPSE_HOLD_SECS`] after
//!   the fall starts.
//! * It fades out by whole-actor alpha over about [`CORPSE_FADE_SECS`]. Its colours do not
//!   change.
//! * It stays invisible until the server despawn removes the entity, about 1 to 2 s later.
//!
//! No server packet arrives between the death and the despawn, so the hold is a client timer.
//! [`BaselineCorpseFadePlugin`] starts it when the death latch
//! ([`DeadFromAction`]) appears on the render root of a mob. A raise removes that latch,
//! and this owner then removes the fade, so the actor draws opaque again. A despawn or zone
//! change removes the wire entity and everything with it.
//!
//! The fade itself is a [`WholeActorFadeKind::Departure`] fade, drawn by
//! [`crate::actor_arrival::BaselineActorFadePlugin`]. Without that plugin, a corpse stays
//! opaque until its despawn.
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

/// Seconds that a corpse lies opaque, from the death latch to the start of its fade.
pub const CORPSE_HOLD_SECS: f32 = 15.5;

/// Baseline corpse hold and fade for mobs.
pub struct BaselineCorpseFadePlugin;

impl Plugin for BaselineCorpseFadePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, tick_corpse_hold.after(ActorArrivalSystems));
    }
}

/// Time since the death latch of a mob, on its wire entity.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct CorpseHold {
    pub elapsed: f32,
}

fn tick_corpse_hold(
    time: Res<Time>,
    mut commands: Commands,
    mut wires: Query<(
        Entity,
        &WorldEntity,
        Option<&FfxiRenderRoot>,
        Option<&mut CorpseHold>,
        Option<&WholeActorFade>,
    )>,
    dead: Query<(), With<DeadFromAction>>,
) {
    for (wire, world, root, hold, fade) in &mut wires {
        let corpse_root = root
            .map(|root| root.0)
            .filter(|&root| world.kind == EntityKind::Mob && dead.contains(root));
        let departure = fade.filter(|fade| fade.kind == WholeActorFadeKind::Departure);
        match (corpse_root, hold) {
            (None, None) => {}
            (None, Some(_)) => {
                let mut wire = commands.entity(wire);
                wire.remove::<CorpseHold>();
                if departure.is_some() {
                    wire.remove::<WholeActorFade>();
                }
            }
            (Some(_), None) => {
                commands.entity(wire).insert(CorpseHold { elapsed: 0.0 });
            }
            (Some(root), Some(mut hold)) => {
                hold.elapsed += time.delta_secs();
                let into_fade = hold.elapsed - CORPSE_HOLD_SECS;
                // A new look publication replaces the fade and its root, so the fade is
                // started again on the current root at the same point of its ramp.
                if into_fade >= 0.0 && departure.is_none_or(|fade| fade.actor_root != root) {
                    commands.entity(wire).insert(WholeActorFade {
                        elapsed: into_fade,
                        actor_root: root,
                        kind: WholeActorFadeKind::Departure,
                    });
                }
            }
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
        assert!(app.world().get::<CorpseHold>(wire).is_none());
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
