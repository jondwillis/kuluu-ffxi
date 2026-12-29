//! The generator voices of an actor that the client freed.

use bevy::prelude::*;

use super::release::{end_voice, SfxRelease};
use super::{OneShotSfxId, SfxAimedAt, SfxSource};
use crate::scheduler_runtime::CastRoutine;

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
///
/// A cast voice ends with its cast: it also ends when the caster's status becomes `DISAPPEAR`.
/// The removal of the cast's target does not end it, because the server interrupts the cast
/// (docs/ranged-spark-sit-engage-target-despawn-paired-survey-b64a-w149-20261228.json).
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
    q_casting: Query<(), With<CastRoutine>>,
    voices: Query<(
        Entity,
        &SfxSource,
        &OneShotSfxId,
        Option<&SfxAimedAt>,
        Option<&SfxRelease>,
    )>,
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
    let self_id = table.as_ref().and_then(|table| table.self_id());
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
    let disappeared = |actor: Entity| {
        q_world.get(actor).is_ok_and(|(_, world)| {
            table
                .as_ref()
                .and_then(|table| table.get(world.id))
                .is_some_and(|record| {
                    record.entity.status == kuluu_snapshot::status_type::DISAPPEAR
                })
        })
    };
    for (entity, source, sound, aimed_at, release) in &voices {
        let casting = q_casting.contains(source.owner);
        if freed(source.owner)
            || (casting && disappeared(source.owner))
            || (!casting && aimed_at.is_some_and(|a| freed(a.0)))
        {
            end_voice(&mut commands, entity, sound.0, source.generator, release);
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
            target: None,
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

    fn ramped(app: &App, voice: Entity) -> bool {
        app.world()
            .get::<super::super::release::SfxReleasing>(voice)
            .is_some()
    }

    fn cast_voice(app: &mut App, owner: Entity, aimed_at: Entity) -> Entity {
        app.world_mut()
            .spawn((
                SfxSource {
                    owner,
                    generator: *b"gn1s",
                    target: None,
                },
                SfxAimedAt(aimed_at),
                OneShotSfxId(5015),
                SfxRelease {
                    frames: 30.0,
                    level: 0.5,
                    pan: super::super::se_mixer::CENTRE_PAN,
                },
            ))
            .id()
    }

    fn casting_app() -> App {
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .add_systems(Update, stop_freed_actor_voices);
        app
    }

    fn caster(app: &mut App) -> Entity {
        app.world_mut()
            .spawn(CastRoutine { routine: *b"cabk" })
            .id()
    }

    #[test]
    fn a_disappeared_caster_releases_its_cast_voice() {
        use kuluu_render_core::entity_table::EntityTable;

        const CASTER: u32 = 20;
        let mut app = casting_app();
        app.init_resource::<EntityTable>();
        let caster = caster(&mut app);
        app.world_mut()
            .entity_mut(caster)
            .insert(kuluu_render_core::components::WorldEntity {
                id: CASTER,
                act_index: 1,
                kind: kuluu_snapshot::EntityKind::Mob,
            });
        let target = app.world_mut().spawn_empty().id();
        let voice = cast_voice(&mut app, caster, target);
        let publish = |app: &mut App, status: u8| {
            app.world_mut()
                .resource_mut::<EntityTable>()
                .upsert(&kuluu_snapshot::Entity {
                    id: CASTER,
                    act_index: 1,
                    kind: kuluu_snapshot::EntityKind::Mob,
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
                    monster_name: None,
                    costume: None,
                    name_vis: None,
                });
            app.update();
        };
        publish(&mut app, 0);
        assert!(!ramped(&app, voice));

        publish(&mut app, kuluu_snapshot::status_type::DISAPPEAR);
        assert!(ramped(&app, voice));
    }

    #[test]
    fn a_removed_target_leaves_the_cast_voice_to_its_cast() {
        let mut app = casting_app();
        let caster = caster(&mut app);
        let target = app.world_mut().spawn_empty().id();
        let voice = cast_voice(&mut app, caster, target);
        app.world_mut().despawn(target);
        app.update();
        assert!(!ramped(&app, voice));

        app.world_mut().despawn(caster);
        app.update();
        assert!(ramped(&app, voice));
    }

    #[test]
    fn a_zone_change_releases_the_cast_voice_of_another_actor() {
        let mut app = casting_app();
        let caster = caster(&mut app);
        let voice = cast_voice(&mut app, caster, caster);
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::ZoneChanged {
                from: Some(100),
                to: 101,
            });
        app.update();
        assert!(ramped(&app, voice));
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
                    target: None,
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
