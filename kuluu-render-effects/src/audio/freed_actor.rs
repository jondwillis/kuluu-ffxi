//! The generator voices of an actor that the client freed.

use bevy::prelude::*;

use super::{OneShotSfxId, SfxAimedAt, SfxSource};

/// The release of an event actor removes its marker, so the voices end before that system.
pub(super) fn register(app: &mut App) {
    app.add_systems(
        Update,
        stop_freed_actor_voices
            .after(kuluu_render_actors::cutscene_actor_state::release_cutscene_actors)
            .after(kuluu_render_actors::cutscene_actor_state::release_withheld_actors)
            .before(crate::particle_sim::release_effects_of_released_event_actors),
    );
}

/// Ends the generator voices of an actor that the client freed, as its source or its target.
///
/// The actor destructor walks both lists of tasks linked to the actor (FFXiMain.dll 30261102_0
/// VA 0x10082B10, called from VA 0x100C5C00). A generator answers either walk by destroying
/// itself with its live elements, the sound among them (VA 0x10054380 and 0x10054390 call
/// VA 0x100543A0). The actors that count as freed are those whose routine effects Kuluu ends
/// (crate::particle_sim). Death alone frees nothing: LSB interrupts the cast of a dying mob,
/// and the `sp??` routine dampens the sound.
fn stop_freed_actor_voices(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    mut cursor: Local<u64>,
    table: Option<Res<kuluu_render_core::entity_table::EntityTable>>,
    q_world: Query<(Entity, &kuluu_render_core::components::WorldEntity)>,
    q_alive: Query<()>,
    q_released: Query<
        (),
        Or<(
            With<kuluu_render_actors::ffxi_actor_render::LookChangeAbsent>,
            With<kuluu_render_actors::cutscene_actor_state::EventActorReleased>,
        )>,
    >,
    q_disappeared: Query<
        &kuluu_render_actors::corpse_fade::ActorDespawnSequence,
        (
            Changed<kuluu_render_actors::corpse_fade::ActorDespawnSequence>,
            With<kuluu_render_actors::despawn_sequence::SeenAlive>,
        ),
    >,
    voices: Query<(Entity, &SfxSource, &OneShotSfxId, Option<&SfxAimedAt>)>,
    mut commands: Commands,
) {
    let total = events.pushed_total;
    let first = total.saturating_sub(events.recent.len() as u64);
    let left_zone = ((*cursor).max(first)..total).any(|g| {
        matches!(
            events.recent[(g - first) as usize],
            kuluu_snapshot::ViewerEvent::ZoneChanged { .. }
                | kuluu_snapshot::ViewerEvent::Disconnected { .. }
        )
    });
    *cursor = total;
    // The local player's entity stays for the next zone.
    let self_id = table.and_then(|table| table.self_id());
    let player = q_world
        .iter()
        .find(|(_, world)| Some(world.id) == self_id)
        .map(|(entity, _)| entity);
    let freed = |actor: Entity| {
        !q_alive.contains(actor)
            || q_released.contains(actor)
            || q_disappeared.get(actor).is_ok_and(|sequence| {
                sequence.phase == kuluu_render_actors::corpse_fade::DespawnPhase::Disappeared
            })
            || (left_zone && Some(actor) != player)
    };
    for (entity, source, sound, aimed_at) in &voices {
        if freed(source.owner) || aimed_at.is_some_and(|a| freed(a.0)) {
            info!(target: "audio::sfx", se_id = sound.0, generator = ?source.generator, "sfx stopped");
            commands.entity(entity).try_despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_freed_actor_ends_the_voices_it_owns_or_is_aimed_at() {
        use kuluu_render_actors::corpse_fade::{ActorDespawnSequence, DespawnPhase};

        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .add_systems(Update, stop_freed_actor_voices);
        let [despawned, disappeared, bystander] =
            std::array::from_fn(|_| app.world_mut().spawn_empty().id());
        app.world_mut()
            .entity_mut(disappeared)
            .insert(kuluu_render_actors::despawn_sequence::SeenAlive);
        let source = |owner| SfxSource {
            owner,
            generator: *b"gn1s",
        };
        let [own, gone, kept] = [despawned, disappeared, bystander].map(|owner| {
            app.world_mut()
                .spawn((source(owner), OneShotSfxId(5015)))
                .id()
        });
        let aimed = app
            .world_mut()
            .spawn((source(bystander), SfxAimedAt(despawned), OneShotSfxId(5032)))
            .id();
        app.update();
        for voice in [own, gone, kept, aimed] {
            assert!(app.world().get_entity(voice).is_ok());
        }

        app.world_mut().despawn(despawned);
        app.world_mut()
            .entity_mut(disappeared)
            .insert(ActorDespawnSequence {
                elapsed: 0.0,
                phase: DespawnPhase::Disappeared,
            });
        app.update();

        for voice in [own, gone, aimed] {
            assert!(app.world().get_entity(voice).is_err());
        }
        assert!(app.world().get_entity(kept).is_ok());
    }

    #[test]
    fn a_zone_change_ends_the_generator_voices() {
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .add_systems(Update, stop_freed_actor_voices);
        let caster = app.world_mut().spawn_empty().id();
        let voice = app
            .world_mut()
            .spawn((
                SfxSource {
                    owner: caster,
                    generator: *b"gn1s",
                },
                OneShotSfxId(5015),
            ))
            .id();
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::ZoneChanged {
                from: Some(100),
                to: 101,
            });
        app.update();

        assert!(app.world().get_entity(voice).is_err());
    }
}
