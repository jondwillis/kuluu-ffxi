//! The model-ready marks of reference actor +0x128, published for readbacks. Nothing behaves
//! differently on them.
//! docs/actor-128-high-bits-static-survey-8d0c-w118-20261209.json

use super::{ActorLoadInFlight, FfxiRenderRoot};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_render_core::components::WorldEntity;
use kuluu_snapshot::{EntityLook, SceneSnapshot};
use std::collections::{HashMap, HashSet};

/// Set once the status initial motion has run on a built model.
const MOTION_READY: u32 = 0x2000_0000;
/// Set once the weapon routines of a built model are evaluated. Kuluu has no separate weapon
/// step yet, so it follows the same model-ready step.
const WEAPON_READY: u32 = 0x8000_0000;

/// On an actor root whose model-ready step has run. It despawns with the root, so a rebuilt
/// model starts without it.
#[derive(Component)]
pub struct ModelReadyStep;

/// On a wire actor whose built model an event end took away without a rebuild. The reference
/// clears the marks only when it builds a model, and reads them on such an actor after the
/// event.
#[derive(Component)]
pub struct ModelReadyKept;

/// Whether the look is a door, lift or ship: reference actor kinds 3, 4 and 5.
pub(super) fn is_fixture_look(look: Option<&EntityLook>) -> bool {
    matches!(
        look,
        Some(EntityLook::Door { .. } | EntityLook::Transport { .. })
    )
}

impl ActorLoadInFlight {
    /// Whether a model build for this actor is between its request and its publication.
    pub(crate) fn is_building(&self, entity_id: u32) -> bool {
        self.tasks.contains_key(&entity_id)
            || self.queued.iter().any(|req| req.entity_id == entity_id)
            || self.uploads.iter().any(|up| up.entity_id == entity_id)
            || self.ready.iter().any(|spawn| spawn.entity_id == entity_id)
    }
}

/// Reads the marks from the drawn actor roots and the model loader.
#[derive(SystemParam)]
pub struct ModelReadyMarks<'w, 's> {
    actors: Query<
        'w,
        's,
        (
            &'static WorldEntity,
            Option<&'static FfxiRenderRoot>,
            Has<ModelReadyKept>,
        ),
    >,
    stepped: Query<'w, 's, (), With<ModelReadyStep>>,
    loads: Option<Res<'w, ActorLoadInFlight>>,
}

impl ModelReadyMarks<'_, '_> {
    /// The +0x128 marks by server id. An actor with neither mark is absent. A door, lift or
    /// ship has its motion mark at once and never the weapon mark.
    pub fn of(&self, snapshot: &SceneSnapshot) -> HashMap<u32, u32> {
        let stepped: HashSet<u32> = self
            .actors
            .iter()
            .filter(|(_, root, kept)| match root {
                Some(root) => self.stepped.contains(root.0),
                None => *kept,
            })
            .map(|(world, ..)| world.id)
            .collect();
        snapshot
            .entities
            .iter()
            .filter_map(|e| {
                if is_fixture_look(e.drawn_look().as_ref()) {
                    return Some((e.id, MOTION_READY));
                }
                let building = self
                    .loads
                    .as_deref()
                    .is_some_and(|loads| loads.is_building(e.id));
                (stepped.contains(&e.id) && !building)
                    .then_some((e.id, MOTION_READY | WEAPON_READY))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ActorSubject, LoadActorRequest};
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_snapshot::EntityKind;

    const NPC: u32 = 7;
    const DOOR: u32 = 8;

    fn wire(id: u32, look: EntityLook) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id,
            act_index: id as u16,
            kind: EntityKind::Npc,
            name: None,
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: Some(look),
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            costume: None,
            monster_name: None,
        }
    }

    fn read(In(snapshot): In<SceneSnapshot>, marks: ModelReadyMarks) -> HashMap<u32, u32> {
        marks.of(&snapshot)
    }

    fn word(world: &mut World, snapshot: &SceneSnapshot, id: u32) -> u32 {
        let marks = world
            .run_system_once_with(read, snapshot.clone())
            .expect("the marks read");
        marks.get(&id).copied().unwrap_or(0)
    }

    #[test]
    fn the_marks_follow_the_model_build_and_its_rebuild() {
        let snapshot = SceneSnapshot {
            entities: vec![wire(NPC, EntityLook::Standard { modelid: 1 })],
            ..Default::default()
        };
        let mut world = World::new();
        world.init_resource::<ActorLoadInFlight>();
        assert_eq!(word(&mut world, &snapshot, NPC), 0, "before the load");

        let root = world.spawn_empty().id();
        let actor = world
            .spawn((
                WorldEntity {
                    id: NPC,
                    act_index: NPC as u16,
                    kind: EntityKind::Npc,
                },
                FfxiRenderRoot(root),
            ))
            .id();
        assert_eq!(word(&mut world, &snapshot, NPC), 0, "built, step not run");
        world.entity_mut(root).insert(ModelReadyStep);
        assert_eq!(word(&mut world, &snapshot, NPC), 0xA000_0000, "after it");

        world
            .resource_mut::<ActorLoadInFlight>()
            .queued
            .push_back(LoadActorRequest {
                entity_id: NPC,
                subject: ActorSubject::Npc {
                    file_id: 1,
                    graph_size: 0,
                    scale_percent: None,
                },
            });
        assert_eq!(word(&mut world, &snapshot, NPC), 0, "during a rebuild");

        world.resource_mut::<ActorLoadInFlight>().queued.clear();
        let rebuilt = world.spawn_empty().id();
        world.entity_mut(actor).insert(FfxiRenderRoot(rebuilt));
        assert_eq!(word(&mut world, &snapshot, NPC), 0, "new root, step owed");
        world.entity_mut(rebuilt).insert(ModelReadyStep);
        assert_eq!(word(&mut world, &snapshot, NPC), 0xA000_0000, "again");
    }

    #[test]
    fn a_model_taken_without_a_rebuild_keeps_its_marks() {
        let snapshot = SceneSnapshot {
            entities: vec![wire(NPC, EntityLook::Standard { modelid: 1 })],
            ..Default::default()
        };
        let mut world = World::new();
        world.init_resource::<ActorLoadInFlight>();
        let actor = world
            .spawn((
                WorldEntity {
                    id: NPC,
                    act_index: NPC as u16,
                    kind: EntityKind::Npc,
                },
                ModelReadyKept,
            ))
            .id();
        assert_eq!(word(&mut world, &snapshot, NPC), 0xA000_0000);

        let rebuilt = world.spawn_empty().id();
        world.entity_mut(actor).insert(FfxiRenderRoot(rebuilt));
        assert_eq!(
            word(&mut world, &snapshot, NPC),
            0,
            "a new root owes its step"
        );
    }

    #[test]
    fn a_door_has_the_motion_mark_at_once_and_no_weapon_mark() {
        let snapshot = SceneSnapshot {
            entities: vec![wire(
                DOOR,
                EntityLook::Door {
                    size: 0,
                    door_id: None,
                },
            )],
            ..Default::default()
        };
        let mut world = World::new();
        assert_eq!(word(&mut world, &snapshot, DOOR), 0x2000_0000);
    }
}
