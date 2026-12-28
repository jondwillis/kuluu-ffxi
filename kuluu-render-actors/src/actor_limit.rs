//! The optional limit on how many entities own an actor at once.
//!
//! The reference gives at most 50 entities an actor. The player, every door and ship, and every
//! participant of the running event always have one and use a place. The other entities take the
//! places that remain, nearest first on the ground plane. From [`EQUAL_RANK_YALMS`] on every
//! distance counts as equal, and the higher entity index goes first
//! (docs/actor-body-limit-paired-implement-084c-w776-20261226.json). A crowded zone or a finished
//! event can leave NPCs with no model until a zone reload
//! (docs/mog-garden-event-end-actor-budget-implement-084c-w370-20261225.json).
//!
//! Neither profile adds [`ActorLimitPlugin`]: Kuluu draws every entity. Without the plugin no
//! record is ever over the limit.
//!
//! Party members and the target precede other entities. That order is a static reading of the
//! reference and unobserved.

use std::cmp::Reverse;
use std::collections::HashSet;

use bevy::prelude::*;
use kuluu_snapshot::EntityLook;

use crate::cutscene_actor_state::release_actor_model;
use crate::event_other_pcs::EventOtherPcHide;
use crate::ffxi_actor_render::{ActorLoadInFlight, FfxiRenderRoot, ModelReadyStep};
use crate::scene::{sync_entities_system, TrackedEntities};
use kuluu_render_core::components::{EntityModel, IsSelf, LookComp};
use kuluu_render_core::coords::ffxi_to_bevy;
use kuluu_render_core::entity_table::{EntityRecord, EntityTable};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::target_state::Target;

/// The number of places the reference has.
pub const REFERENCE_ACTOR_PLACES: usize = 50;

/// The ground distance, in yalms, from which all entities rank as equally far. The reference gave
/// a body at 46.3 yalms and none at 43.6
/// (docs/actor-body-limit-paired-implement-084c-w776-20261226.json).
pub const EQUAL_RANK_YALMS: f32 = 40.0;

/// How many entities can own an actor at once.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorLimit {
    pub places: usize,
}

/// Leaves the entities beyond the nearest `places` with no actor. Their records, positions and
/// statuses stay.
pub struct ActorLimitPlugin {
    pub places: usize,
}

impl Default for ActorLimitPlugin {
    fn default() -> Self {
        Self {
            places: REFERENCE_ACTOR_PLACES,
        }
    }
}

impl Plugin for ActorLimitPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ActorLimit {
            places: self.places,
        })
        .add_systems(Update, apply_actor_limit.before(sync_entities_system));
    }
}

/// Whether the record has an actor whatever the limit. It uses a place even when hidden.
fn always_has_actor(
    table: &EntityTable,
    record: &EntityRecord,
    participates: &impl Fn(u32) -> bool,
) -> bool {
    let id = record.entity.id;
    table.is_self(id)
        || matches!(
            record.entity.look,
            Some(EntityLook::Door { .. } | EntityLook::Transport { .. })
        )
        || participates(id)
        || record.event_shown() == Some(true)
}

/// The ids that get no place, for a player at the Bevy position `own`.
fn ids_over_limit(
    table: &EntityTable,
    places: usize,
    own: Vec3,
    participates: impl Fn(u32) -> bool,
    precedes: impl Fn(u32) -> bool,
) -> HashSet<u32> {
    let mut used = 0;
    let mut others = Vec::new();
    for record in table.iter() {
        if always_has_actor(table, record, &participates) {
            used += 1;
        } else if !record.hidden_apart_from_actor_limit() {
            let id = record.entity.id;
            let yalms = ffxi_to_bevy(record.entity.pos).xz().distance(own.xz());
            others.push((
                !precedes(id),
                yalms.min(EQUAL_RANK_YALMS),
                Reverse(record.entity.act_index),
                id,
            ));
        }
    }
    others.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
    others
        .into_iter()
        .skip(places.saturating_sub(used))
        .map(|(.., id)| id)
        .collect()
}

/// Recomputes each frame, because the answer follows the player's own movement.
fn apply_actor_limit(
    limit: Res<ActorLimit>,
    mut table: ResMut<EntityTable>,
    mut state: ResMut<SceneState>,
    tracked: Res<TrackedEntities>,
    target: Option<Res<Target>>,
    event: Option<Res<EventOtherPcHide>>,
    q_self: Query<&Transform, With<IsSelf>>,
    mut q_looks: Query<&mut LookComp>,
    q_built: Query<(), Or<(With<FfxiRenderRoot>, With<EntityModel>)>>,
    q_models: Query<&FfxiRenderRoot>,
    q_stepped: Query<(), With<ModelReadyStep>>,
    mut in_flight: Option<ResMut<ActorLoadInFlight>>,
    mut commands: Commands,
) {
    let own = q_self.single().ok().map(|t| t.translation).or_else(|| {
        let record = table.get(table.self_id()?)?;
        Some(ffxi_to_bevy(record.entity.pos))
    });
    // With no own position there is no order, so every record keeps its actor.
    let over = own.map_or_else(HashSet::new, |own| {
        let target = target.as_deref().and_then(|target| target.id);
        let party = &state.snapshot.party;
        ids_over_limit(
            &table,
            limit.places,
            own,
            |id| event.as_deref().is_some_and(|event| event.participates(id)),
            |id| target == Some(id) || party.iter().any(|member| member.id == id),
        )
    });
    let changed = table.bypass_change_detection().set_over_actor_limit(&over);
    if !changed.is_empty() {
        table.set_changed();
        state.dirty = true;
    }
    for id in changed.iter().filter(|id| !over.contains(*id)) {
        let Some(&entity) = tracked.by_id.get(id) else {
            continue;
        };
        // The look dispatch runs again for a written look, whenever it runs next.
        if let Ok(mut look) = q_looks.get_mut(entity) {
            look.set_changed();
        }
    }
    for &id in &over {
        let Some(&entity) = tracked.by_id.get(&id) else {
            continue;
        };
        let loading = in_flight
            .as_ref()
            .is_some_and(|loads| loads.is_building(id));
        if loading || q_built.contains(entity) {
            release_actor_model(
                &mut commands,
                entity,
                id,
                in_flight.as_deref_mut(),
                &q_models,
                &q_stepped,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{status_type, Entity as WireEntity, EntityKind, Vec3 as WireVec3};

    const SELF_ID: u32 = 1;
    const SHIPS: std::ops::Range<u32> = 100..133;
    const DOORS: std::ops::Range<u32> = 200..220;
    const NPCS: std::ops::Range<u32> = 300..323;

    fn entity(id: u32, x: f32, look: Option<EntityLook>, status: u8) -> WireEntity {
        WireEntity {
            id,
            act_index: id as u16,
            kind: EntityKind::Npc,
            name: None,
            pos: WireVec3 { x, y: 0.0, z: 0.0 },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look,
            animation: 0,
            animationsub: 0,
            mount: None,
            status,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        }
    }

    /// The player, 33 ships and 23 NPCs, NPC `NPCS.start + n` at `n + 1` yalms.
    fn garden() -> EntityTable {
        let mut table = EntityTable::default();
        table.upsert(&entity(SELF_ID, 0.0, None, status_type::NORMAL));
        table.set_self_id(Some(SELF_ID));
        for id in SHIPS {
            let ship = EntityLook::Transport {
                size: 3,
                model_id: None,
                animation_start: None,
                travel_secs: None,
            };
            table.upsert(&entity(id, 500.0, Some(ship), status_type::NORMAL));
        }
        for (n, id) in NPCS.enumerate() {
            table.upsert(&entity(id, (n + 1) as f32, None, status_type::NORMAL));
        }
        table
    }

    fn add_doors(table: &mut EntityTable) {
        for id in DOORS {
            let door = EntityLook::Door {
                size: 2,
                door_id: None,
            };
            table.upsert(&entity(id, 500.0, Some(door), status_type::NORMAL));
        }
    }

    fn drawn_npcs(table: &EntityTable, participant: Option<u32>) -> Vec<u32> {
        let over = ids_over_limit(
            table,
            REFERENCE_ACTOR_PLACES,
            Vec3::ZERO,
            |id| participant == Some(id),
            |_| false,
        );
        NPCS.filter(|id| !over.contains(id)).collect()
    }

    #[test]
    fn the_nearest_npcs_take_the_places_the_exempt_entities_leave() {
        let mut table = garden();
        let nearest: Vec<u32> = NPCS.take(16).collect();
        assert_eq!(drawn_npcs(&table, None), nearest);

        add_doors(&mut table);
        assert!(drawn_npcs(&table, None).is_empty());
        let far = NPCS.end - 1;
        assert_eq!(drawn_npcs(&table, Some(far)), vec![far], "above the limit");

        for id in DOORS {
            table.remove(id);
        }
        assert_eq!(drawn_npcs(&table, None), nearest);
    }

    #[test]
    fn a_hidden_npc_uses_no_place() {
        let mut table = garden();
        table.upsert(&entity(NPCS.start, 1.0, None, status_type::INVISIBLE));
        let drawn = drawn_npcs(&table, None);
        assert_eq!(
            drawn.iter().filter(|&&id| id != NPCS.start).count(),
            16,
            "the next NPC takes its place"
        );
    }

    #[test]
    fn equal_distances_go_to_the_higher_index_and_party_members_come_first() {
        let mut table = garden();
        for id in NPCS {
            table.upsert(&entity(id, 5.0, None, status_type::NORMAL));
        }
        let highest: Vec<u32> = NPCS.skip(NPCS.count() - 16).collect();
        assert_eq!(drawn_npcs(&table, None), highest);

        let over = ids_over_limit(
            &table,
            REFERENCE_ACTOR_PLACES,
            Vec3::ZERO,
            |_| false,
            |id| id == NPCS.start,
        );
        assert!(!over.contains(&NPCS.start));
    }

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<TrackedEntities>()
            .insert_resource(garden())
            .add_plugins(ActorLimitPlugin {
                places: REFERENCE_ACTOR_PLACES,
            });
        app
    }

    fn over(app: &App, id: u32) -> bool {
        app.world()
            .resource::<EntityTable>()
            .get(id)
            .unwrap()
            .over_actor_limit()
    }

    #[test]
    fn the_order_follows_the_players_movement() {
        let mut app = app();
        let self_actor = app.world_mut().spawn((IsSelf, Transform::default())).id();
        app.update();
        let far = NPCS.end - 1;
        assert!(over(&app, far));
        assert!(!over(&app, NPCS.start));

        app.world_mut()
            .get_mut::<Transform>(self_actor)
            .unwrap()
            .translation = ffxi_to_bevy(WireVec3 {
            x: 30.0,
            y: 0.0,
            z: 0.0,
        });
        app.update();
        assert!(!over(&app, far));
        assert!(over(&app, NPCS.start));
    }

    #[test]
    fn an_actor_over_the_limit_loses_its_model_and_its_look_is_written_when_it_returns() {
        let mut app = app();
        add_doors(&mut app.world_mut().resource_mut::<EntityTable>());
        let root = app.world_mut().spawn_empty().id();
        let actor = app
            .world_mut()
            .spawn((
                FfxiRenderRoot(root),
                LookComp(EntityLook::Standard { modelid: 1 }),
            ))
            .id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(NPCS.start, actor);
        app.update();
        assert!(app.world().get_entity(root).is_err());
        assert!(app.world().get::<FfxiRenderRoot>(actor).is_none());

        let written = |app: &App| {
            let actor = app.world().entity(actor);
            actor.get_ref::<LookComp>().unwrap().last_changed()
        };
        let before = written(&app);
        let mut table = app.world_mut().resource_mut::<EntityTable>();
        for id in DOORS {
            table.remove(id);
        }
        app.update();
        assert!(!over(&app, NPCS.start));
        assert_ne!(written(&app), before);
    }

    /// A slot index, its ground distance in yalms, and whether the reference gave it a body.
    type Reading = (u16, f32, bool);

    const NEAR_BASE: u16 = 2000;
    const DOOR_BASE: u16 = 3000;

    /// Bodies that the reference held at one pose in Northern San d'Oria while NPCs were added
    /// near the player, and in Lower Jeuno
    /// (docs/actor-body-limit-paired-implement-084c-w776-20261226.json). `near` counts the player
    /// and the NPCs closer than the listed ones, `doors` the doors and lifts.
    #[test]
    fn the_places_match_the_reference_readings() {
        let readings: [(u16, u16, &[Reading]); 4] = [
            (
                12,
                1,
                &[
                    (1793, 40.0, true),
                    (1794, 40.0, true),
                    (1792, 40.1, true),
                    (1795, 40.1, true),
                    (6, 43.6, true),
                    (69, 43.8, true),
                    (113, 44.7, true),
                    (70, 46.3, true),
                    (9, 48.9, true),
                ],
            ),
            (
                40,
                1,
                &[
                    (5, 38.3, true),
                    (101, 39.9, true),
                    (1793, 40.0, true),
                    (1794, 40.0, true),
                    (1792, 40.1, true),
                    (1795, 40.1, true),
                    (6, 43.6, false),
                    (69, 43.8, true),
                    (113, 44.7, true),
                    (70, 46.3, true),
                    (9, 48.9, false),
                ],
            ),
            (
                49,
                1,
                &[(121, 29.2, false), (103, 32.1, false), (1793, 40.0, false)],
            ),
            (
                32,
                17,
                &[
                    (20, 35.4, true),
                    (50, 36.4, false),
                    (71, 37.6, false),
                    (62, 48.4, false),
                ],
            ),
        ];
        for (near, doors, far) in readings {
            let mut table = EntityTable::default();
            table.upsert(&entity(SELF_ID, 0.0, None, status_type::NORMAL));
            table.set_self_id(Some(SELF_ID));
            for index in NEAR_BASE..NEAR_BASE + near - 1 {
                table.upsert(&entity(u32::from(index), 10.0, None, status_type::NORMAL));
            }
            for index in DOOR_BASE..DOOR_BASE + doors {
                let door = EntityLook::Door {
                    size: 2,
                    door_id: None,
                };
                let id = u32::from(index);
                table.upsert(&entity(id, 45.0, Some(door), status_type::NORMAL));
            }
            for &(index, yalms, _) in far {
                table.upsert(&entity(u32::from(index), yalms, None, status_type::NORMAL));
            }
            let over = ids_over_limit(
                &table,
                REFERENCE_ACTOR_PLACES,
                Vec3::ZERO,
                |_| false,
                |_| false,
            );
            for &(index, yalms, body) in far {
                assert_eq!(
                    !over.contains(&u32::from(index)),
                    body,
                    "near {near} doors {doors}: slot {index} at {yalms}"
                );
            }
        }
    }
}
