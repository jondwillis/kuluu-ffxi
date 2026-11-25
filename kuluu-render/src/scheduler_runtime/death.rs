use super::{
    actor_render_routines, combat_log_enabled, flush_active_scheduler_inserts,
    latch_dead_from_action, run_routine_on, ActiveScheduler, ActiveSchedulers, GlobalEffectDir,
};
use crate::components::WorldEntity;
use bevy::prelude::*;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Alive,
    AwaitingSnapshot,
    UnnotifiedCorpse,
    Dead,
}

#[derive(Default)]
struct Life {
    phase: Option<Phase>,
    pending: bool,
}

impl Life {
    fn observe(&mut self, dead: Option<bool>, defeated: bool) -> bool {
        let initial = self.phase.is_none();
        let revived = matches!(self.phase, Some(Phase::Dead | Phase::UnnotifiedCorpse))
            && dead == Some(false);
        match (self.phase, dead) {
            (None, Some(false)) | (Some(Phase::Dead | Phase::UnnotifiedCorpse), Some(false)) => {
                self.phase = Some(Phase::Alive);
                self.pending = false;
            }
            (None, Some(true)) => self.phase = Some(Phase::UnnotifiedCorpse),
            (Some(Phase::Alive), Some(true)) => {
                self.phase = Some(Phase::Dead);
                self.pending = true;
            }
            (Some(Phase::AwaitingSnapshot), Some(true)) => self.phase = Some(Phase::Dead),
            _ => {}
        }
        if defeated
            && (initial || matches!(self.phase, Some(Phase::Alive | Phase::UnnotifiedCorpse)))
        {
            self.phase = Some(if dead == Some(true) {
                Phase::Dead
            } else {
                Phase::AwaitingSnapshot
            });
            self.pending = true;
        }
        revived
    }
}

#[derive(Default)]
pub(super) struct DeathTransitions {
    lives: HashMap<Entity, Life>,
    last_seen: u64,
    pending_inserts: HashMap<Entity, Vec<ActiveScheduler>>,
}

/// Snapshot and action notifications share one admission decision for each observed life.
pub(super) fn dispatch_death_transitions(
    state: Res<crate::snapshot::SceneState>,
    events: Res<crate::snapshot::EventLog>,
    q_world: Query<(Entity, &WorldEntity)>,
    q_children: Query<&Children>,
    q_render: Query<&crate::ffxi_actor_render::FfxiRenderActor>,
    mut q_active: Query<&mut ActiveSchedulers>,
    mut cache: ResMut<super::ActionDatCache>,
    global: Option<Res<GlobalEffectDir>>,
    mut transitions: Local<DeathTransitions>,
    mut commands: Commands,
) {
    let count = (events.pushed_total.saturating_sub(transitions.last_seen))
        .min(events.recent.len() as u64) as usize;
    transitions.last_seen = events.pushed_total;
    let defeated: HashSet<_> = events
        .recent_with_index()
        .rev()
        .take(count)
        .filter_map(|(_, event)| match event {
            kuluu_snapshot::ViewerEvent::ActionStarted {
                action_kind,
                target_id: Some(target),
                outcome,
                ..
            } if *action_kind == ffxi_proto::melee::CATEGORY_BASIC_ATTACK
                && outcome.is_some_and(|(info, distortion, knockback)| {
                    ffxi_proto::melee::ResultOutcome::from_wire(info, distortion, knockback)
                        .defeated()
                }) =>
            {
                Some(*target)
            }
            _ => None,
        })
        .collect();
    let health: HashMap<_, _> = state
        .snapshot
        .entities
        .iter()
        .map(|entity| (entity.id, entity.hp_pct.map(|hp| hp == 0)))
        .collect();
    transitions
        .lives
        .retain(|entity, _| q_world.get(*entity).is_ok());
    for (entity, world) in &q_world {
        let dead = health.get(&world.id).copied().flatten();
        if dead == Some(true) || defeated.contains(&world.id) {
            cache.cancel_pending_item_actor(world.id);
        }
        let life = transitions.lives.entry(entity).or_default();
        if life.observe(dead, defeated.contains(&world.id)) {
            if let Ok(mut active) = q_active.get_mut(entity) {
                active.remove_routine_named(b"dead");
            }
        }
        if !life.pending || actor_render_routines(entity, &q_children, &q_render).is_none() {
            continue;
        }
        // Retain the request while loading; an available model without `dead` uses its existing pose fallback.
        life.pending = false;
        if combat_log_enabled() {
            tracing::debug!(target: "combat", "COMBAT_DEAD target={} snapshot={:?}", world.id, dead);
        }
        run_routine_on(
            entity,
            b"dead",
            None,
            &q_children,
            &q_render,
            &mut q_active,
            &mut transitions.pending_inserts,
            global.as_deref(),
            &mut commands,
        );
        latch_dead_from_action(Some(entity), &q_children, &q_render, &mut commands);
    }
    flush_active_scheduler_inserts(
        &mut transitions.pending_inserts,
        &mut q_active,
        &mut commands,
    );
}

#[cfg(test)]
mod tests {
    use super::super::{ActionDatCache, CompletionExecutor, PendingActionDispatch};
    use super::*;

    fn wire_actor(id: u32, hp: u8) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id,
            act_index: id as u16,
            kind: kuluu_snapshot::EntityKind::Pc,
            name: None,
            pos: Default::default(),
            heading: 0,
            hp_pct: Some(hp),
            bt_target_id: 0,
            name_vis: None,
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
        }
    }

    #[test]
    fn death_clears_only_the_affected_pending_item_finish() {
        let mut app = App::new();
        app.init_resource::<crate::snapshot::SceneState>()
            .init_resource::<crate::snapshot::EventLog>()
            .init_resource::<ActionDatCache>()
            .add_systems(Update, dispatch_death_transitions);
        let actors: Vec<_> = (1..=2)
            .map(|id| {
                app.world_mut()
                    .spawn(WorldEntity {
                        id,
                        act_index: id as u16,
                        kind: kuluu_snapshot::EntityKind::Pc,
                    })
                    .id()
            })
            .collect();
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot
            .entities = vec![wire_actor(1, 0), wire_actor(2, 100)];
        for (id, actor, executor) in [
            (1, actors[0], CompletionExecutor::ItemTasks),
            (2, actors[1], CompletionExecutor::ItemTasks),
            (1, actors[0], CompletionExecutor::Flatten),
        ] {
            app.world_mut()
                .resource_mut::<ActionDatCache>()
                .pending
                .push((
                    4942,
                    PendingActionDispatch::Action {
                        actor_id: id,
                        actor_entity: actor,
                        target_id: None,
                        executor,
                    },
                ));
        }
        app.update();
        assert_eq!(app.world().resource::<ActionDatCache>().pending.len(), 2);
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot
            .entities[0]
            .hp_pct = Some(100);
        app.world_mut()
            .resource_mut::<ActionDatCache>()
            .pending
            .push((
                4942,
                PendingActionDispatch::Action {
                    actor_id: 1,
                    actor_entity: actors[0],
                    target_id: None,
                    executor: CompletionExecutor::ItemTasks,
                },
            ));
        app.update();
        assert_eq!(app.world().resource::<ActionDatCache>().pending.len(), 3);
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::ActionStarted {
                actor_id: 1,
                action_id: 0,
                action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
                target_id: Some(2),
                result: None,
                animation: None,
                outcome: Some((ffxi_proto::melee::INFO_DEFEATED, 0, 0)),
                first_value: None,
            });
        app.update();
        let cache = app.world().resource::<ActionDatCache>();
        assert_eq!(cache.pending.len(), 2);
        assert!(!cache.pending.iter().any(|(_, d)| matches!(
            d,
            PendingActionDispatch::Action {
                actor_id: 2,
                executor: CompletionExecutor::ItemTasks,
                ..
            }
        )));
    }

    #[test]
    fn action_and_snapshot_notifications_admit_once_in_either_order() {
        for action_first in [false, true] {
            let mut life = Life::default();
            life.observe(Some(false), false);
            life.observe(Some(!action_first), action_first);
            assert!(life.pending);
            life.pending = false;
            life.observe(Some(true), !action_first);
            assert!(!life.pending);
            life.observe(Some(true), true);
            assert!(!life.pending);
        }
    }

    #[test]
    fn requests_survive_late_models_but_not_revival() {
        let mut life = Life::default();
        life.observe(Some(false), false);
        life.observe(Some(true), false);
        for _ in 0..3 {
            life.observe(Some(true), false);
            assert!(life.pending);
        }
        assert!(life.observe(Some(false), false));
        assert!(!life.pending);
        life.observe(Some(true), false);
        assert!(life.pending);
    }

    #[test]
    fn initial_corpses_do_not_replay_death_without_an_explicit_notification() {
        let mut life = Life::default();
        life.observe(Some(true), false);
        assert!(!life.pending);
        life.observe(Some(true), true);
        assert!(life.pending);
        life.pending = false;
        life.observe(Some(true), true);
        assert!(!life.pending);
        let mut notified = Life::default();
        notified.observe(Some(true), true);
        assert!(notified.pending);
    }
}
