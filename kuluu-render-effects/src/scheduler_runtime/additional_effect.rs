//! The additional-effect stage: an action routine that links the global `proc` routine plays the
//! effect of its first result's add-effect kind, such as a skillchain's Detonation ring and burst
//! (ffxi-dat [`ffxi_dat::scheduler::arm_additional_effect_routine`],
//! [`ffxi_vocab::action_anim::additional_effect_file_id`]).
//!
//! The pinned reference (FFXiMain.dll 30261102_0, handler VA 0x1005BAA0) reads the kind of the
//! first target's first result and plays the effect once, on that target. A kind on a further
//! target plays nothing. The effect's routine runs for a copy of the action, so an area weapon
//! skill shortens its time too (docs/action-result-loop-implement-d433-w218-20261227.json).

use bevy::prelude::*;
use ffxi_dat::scheduler::StageKind;
use std::collections::HashMap;

use super::{
    tick_active_schedulers, ActionDatCache, ActionResultFields, AreaRequest, CompletionExecutor,
    PendingActionDispatch, SchedulerStageEvent,
};

/// How long an add-effect kind waits on its caster for the routine's additional-effect stage.
/// Weapon-skill routines link `proc` about two seconds in (Gust Slash: frame 110). A routine
/// without the link never claims the kind, and it expires here.
const PENDING_TTL_SECS: f32 = 8.0;

/// The add-effect kind of each caster's latest effect-routine action, until that routine's
/// additional-effect stage plays it. The reference reads the kind off the action the routine
/// runs for, so a later melee swing must not replace it; only a later effect-routine action does.
#[derive(Resource, Default, Debug, PartialEq)]
pub struct PendingAdditionalEffects {
    by_actor: HashMap<u32, PendingAdditionalEffect>,
}

#[derive(Debug, Clone, PartialEq)]
struct PendingAdditionalEffect {
    target_id: u32,
    /// The entries of the action that carried the kind.
    area: AreaRequest,
    kind: u8,
    expires_at: f32,
}

/// Owns the additional-effect stage. Baseline profile: the reference plays the effect for every
/// routine that links `proc`. Omitting the plugin leaves the weapon-skill routine, damage, log
/// and HUD unchanged; only the chain effect goes.
pub struct SkillchainEffectPlugin;

impl Plugin for SkillchainEffectPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PendingAdditionalEffects>().add_systems(
            Update,
            (
                collect_additional_effects.before(tick_active_schedulers),
                // The deferred dispatch starts on the next frame's poll, which runs ahead of
                // the routine tick.
                dispatch_additional_effect_stages.after(tick_active_schedulers),
            ),
        );
    }
}

/// Whether an action of this category starts an effect routine that can link `proc`. Melee
/// swings and start categories do not, so they leave a pending kind alone.
fn starts_effect_routine(action_kind: u8) -> bool {
    use ffxi_proto::melee::{
        CATEGORY_ABILITY_FINISH, CATEGORY_ITEM_FINISH, CATEGORY_MAGIC_FINISH,
        CATEGORY_MOB_SKILL_FINISH, CATEGORY_PET_SKILL_FINISH, CATEGORY_SKILL_FINISH,
    };
    matches!(
        action_kind,
        CATEGORY_SKILL_FINISH
            | CATEGORY_MAGIC_FINISH
            | CATEGORY_ITEM_FINISH
            | CATEGORY_ABILITY_FINISH
            | CATEGORY_MOB_SKILL_FINISH
            | CATEGORY_PET_SKILL_FINISH
    )
}

/// Parks each `ViewerEvent::AdditionalEffect` on its caster. The session sends it right after
/// the same packet's `ActionStarted`, which clears the caster's previous kind first. A zone
/// change or a disconnect drops every pending kind.
fn collect_additional_effects(
    time: Res<Time>,
    events: Res<kuluu_render_core::snapshot::EventLog>,
    mut pending: ResMut<PendingAdditionalEffects>,
    mut last_seen: Local<u64>,
    mut entries: Local<HashMap<u32, Vec<kuluu_snapshot::ActionTargetResult>>>,
    mut areas: Local<HashMap<u32, AreaRequest>>,
) {
    let now = time.elapsed_secs();
    pending.by_actor.retain(|_, p| p.expires_at > now);

    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    for ev in events.recent.iter().rev().take(new_count).rev() {
        match *ev {
            kuluu_snapshot::ViewerEvent::ActionTargets {
                actor_id,
                ref targets,
            } => {
                entries.insert(actor_id, targets.clone());
            }
            kuluu_snapshot::ViewerEvent::ActionStarted {
                actor_id,
                action_kind,
                ..
            } => {
                match entries.remove(&actor_id) {
                    Some(targets) => {
                        areas.insert(actor_id, AreaRequest::new(action_kind, targets));
                    }
                    None => {
                        areas.remove(&actor_id);
                    }
                }
                if starts_effect_routine(action_kind) {
                    pending.by_actor.remove(&actor_id);
                }
            }
            kuluu_snapshot::ViewerEvent::AdditionalEffect {
                actor_id,
                target_id,
                kind,
            } => {
                pending.by_actor.insert(
                    actor_id,
                    PendingAdditionalEffect {
                        target_id,
                        area: areas.remove(&actor_id).unwrap_or_default(),
                        kind,
                        expires_at: now + PENDING_TTL_SECS,
                    },
                );
            }
            // The caster's routine does not survive a zone change or a disconnect, so its kind
            // never plays.
            kuluu_snapshot::ViewerEvent::ZoneChanged { .. }
            | kuluu_snapshot::ViewerEvent::Disconnected { .. } => {
                pending.by_actor.clear();
                entries.clear();
                areas.clear();
            }
            _ => {}
        }
    }
}

/// The additional-effect stage plays its caster's pending kind once: the kind's effect DAT
/// `main` runs on the caster with the action's target, as a completion effect does.
pub fn dispatch_additional_effect_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    q_id: Query<&kuluu_render_core::components::WorldEntity>,
    mut pending: ResMut<PendingAdditionalEffects>,
    mut cache: ResMut<ActionDatCache>,
) {
    for ev in events.read() {
        if ev.stage.stage.kind != StageKind::AdditionalEffect {
            continue;
        }
        let Ok(caster) = q_id.get(ev.actor) else {
            continue;
        };
        let Some(effect) = pending.by_actor.remove(&caster.id) else {
            continue;
        };
        let Some(file_id) = ffxi_vocab::action_anim::additional_effect_file_id(effect.kind) else {
            continue;
        };
        tracing::debug!(
            target: "combat",
            "ADDITIONAL EFFECT caster={} target={} kind={} file={file_id:#x}",
            caster.id,
            effect.target_id,
            effect.kind
        );
        cache.defer(
            file_id,
            PendingActionDispatch::Action {
                actor_id: caster.id,
                actor_entity: ev.actor,
                target_id: Some(effect.target_id),
                executor: CompletionExecutor::Flatten,
                action_result: ActionResultFields::default(),
                area: effect.area,
                blocks_swings: false,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    const CASTER: u32 = 0x0100_0001;
    const HARE: u32 = 0x0101_2345;
    const DETONATION: u8 = 13;

    fn action(actor_id: u32, action_kind: u8) -> kuluu_snapshot::ViewerEvent {
        kuluu_snapshot::ViewerEvent::ActionStarted {
            actor_id,
            action_id: 19,
            action_kind,
            target_id: Some(HARE),
            result: None,
            animation: Some(34),
            outcome: None,
            first_value: Some(591),
            first_resolution: None,
        }
    }

    fn runtime_app(with_chain_effects: bool) -> App {
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.set_error_handler(bevy::ecs::error::ignore);
        app.init_resource::<Time>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .add_plugins(super::super::SchedulerRuntimePlugin);
        if with_chain_effects {
            app.add_plugins(SkillchainEffectPlugin);
        }
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::AdditionalEffect {
                actor_id: CASTER,
                target_id: HARE,
                kind: DETONATION,
            });
        app.update();
        app
    }

    // The baseline composition parks the kind in the live schedule; without the plugin the
    // runtime still runs and nothing owns the stage.
    #[test]
    fn the_plugin_is_the_only_owner_of_chain_effects() {
        let with = runtime_app(true);
        assert_eq!(pending_kind(with.world(), CASTER), Some(DETONATION));
        let without = runtime_app(false);
        assert!(without
            .world()
            .get_resource::<PendingAdditionalEffects>()
            .is_none());
    }

    fn world() -> World {
        // Dispatching a stage starts its action DAT load on this pool.
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<kuluu_render_core::snapshot::EventLog>();
        world.init_resource::<PendingAdditionalEffects>();
        world.init_resource::<ActionDatCache>();
        world.init_resource::<Messages<SchedulerStageEvent>>();
        world
    }

    fn pending_kind(world: &World, actor: u32) -> Option<u8> {
        world
            .resource::<PendingAdditionalEffects>()
            .by_actor
            .get(&actor)
            .map(|p| p.kind)
    }

    #[test]
    fn a_weapon_skill_parks_its_kind_and_a_melee_swing_keeps_it() {
        let mut world = world();
        {
            let mut log = world.resource_mut::<kuluu_render_core::snapshot::EventLog>();
            log.push(action(CASTER, ffxi_proto::melee::CATEGORY_SKILL_FINISH));
            log.push(kuluu_snapshot::ViewerEvent::AdditionalEffect {
                actor_id: CASTER,
                target_id: HARE,
                kind: DETONATION,
            });
            log.push(action(CASTER, ffxi_proto::melee::CATEGORY_BASIC_ATTACK));
        }
        world.run_system_once(collect_additional_effects).unwrap();
        assert_eq!(pending_kind(&world, CASTER), Some(DETONATION));

        world
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(action(CASTER, ffxi_proto::melee::CATEGORY_MAGIC_FINISH));
        world.run_system_once(collect_additional_effects).unwrap();
        assert_eq!(pending_kind(&world, CASTER), None);
    }

    #[test]
    fn a_zone_change_drops_every_pending_kind() {
        let mut world = world();
        {
            let mut log = world.resource_mut::<kuluu_render_core::snapshot::EventLog>();
            log.push(kuluu_snapshot::ViewerEvent::AdditionalEffect {
                actor_id: CASTER,
                target_id: HARE,
                kind: DETONATION,
            });
            log.push(kuluu_snapshot::ViewerEvent::ZoneChanged {
                from: Some(100),
                to: 101,
            });
        }
        world.run_system_once(collect_additional_effects).unwrap();
        assert_eq!(pending_kind(&world, CASTER), None);
    }

    /// The effect takes the entries of the action that carried it, not of an earlier one.
    #[test]
    fn a_kind_keeps_the_entries_of_its_own_action() {
        use ffxi_proto::melee::CATEGORY_SKILL_FINISH;
        let mut world = world();
        let targets: Vec<_> = [HARE, HARE + 1]
            .map(|target_id| kuluu_snapshot::ActionTargetResult {
                target_id,
                ..Default::default()
            })
            .into();
        let list = kuluu_snapshot::ViewerEvent::ActionTargets {
            actor_id: CASTER,
            targets: targets.clone(),
        };
        let effect = kuluu_snapshot::ViewerEvent::AdditionalEffect {
            actor_id: CASTER,
            target_id: HARE,
            kind: DETONATION,
        };
        let finish = action(CASTER, CATEGORY_SKILL_FINISH);
        let area = AreaRequest::new(CATEGORY_SKILL_FINISH, targets);
        for (events, expected) in [
            (
                vec![list.clone(), finish.clone(), effect.clone()],
                Some(area),
            ),
            (vec![list, finish.clone()], None),
            (vec![finish, effect], Some(AreaRequest::default())),
        ] {
            let mut log = world.resource_mut::<kuluu_render_core::snapshot::EventLog>();
            events.into_iter().for_each(|event| log.push(event));
            world.run_system_cached(collect_additional_effects).unwrap();
            let pending = world.resource::<PendingAdditionalEffects>();
            let area = pending.by_actor.get(&CASTER).map(|p| &p.area);
            assert_eq!(area, expected.as_ref());
        }
    }

    // ROM/0/0.DAT `proc` as the client arms it: one 0x80 stage, then the end stage.
    fn additional_effect_stage(actor: Entity) -> SchedulerStageEvent {
        use ffxi_dat::scheduler::{
            Scheduler, ADDITIONAL_EFFECT_OPCODE, ADDITIONAL_EFFECT_ROUTINE, SCHEDULER_HEADER_LEN,
        };
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend_from_slice(&[ADDITIONAL_EFFECT_OPCODE, 0x02, 0, 0, 0, 0, 0, 0]);
        body.extend_from_slice(&[0, 0x02, 0, 0, 0, 0, 0, 0]);
        let proc = Scheduler::parse(ADDITIONAL_EFFECT_ROUTINE, &body).unwrap();
        assert_eq!(proc.stages[0].stage.kind, StageKind::AdditionalEffect);
        SchedulerStageEvent {
            identity: super::super::RoutineStageIdentity {
                routine_instance: 1,
                stage_slot: 0,
            },
            actor,
            target: None,
            stage: proc.stages[0],
            scheduler: *b"main",
        }
    }

    #[test]
    fn the_stage_plays_the_pending_kind_once_on_the_caster() {
        let mut world = world();
        world
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::AdditionalEffect {
                actor_id: CASTER,
                target_id: HARE,
                kind: DETONATION,
            });
        world.run_system_once(collect_additional_effects).unwrap();
        let caster = world
            .spawn(kuluu_render_core::components::WorldEntity {
                id: CASTER,
                act_index: 0,
                kind: kuluu_snapshot::EntityKind::Pc,
            })
            .id();
        for _ in 0..2 {
            world.write_message(additional_effect_stage(caster));
        }
        world
            .run_system_once(dispatch_additional_effect_stages)
            .unwrap();

        let cache = world.resource::<ActionDatCache>();
        let dispatched: Vec<_> = cache.pending.iter().collect();
        assert_eq!(dispatched.len(), 1, "one effect per pending kind");
        let (file_id, dispatch) = dispatched[0];
        assert_eq!(*file_id, 0xCC6);
        assert!(matches!(
            dispatch,
            PendingActionDispatch::Action {
                actor_id: CASTER,
                target_id: Some(HARE),
                executor: CompletionExecutor::Flatten,
                ..
            }
        ));
        assert_eq!(pending_kind(&world, CASTER), None);
    }
}
