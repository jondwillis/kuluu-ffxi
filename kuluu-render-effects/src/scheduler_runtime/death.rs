use super::{
    actor_render_routines, combat_log_enabled, flush_active_scheduler_inserts,
    latch_dead_from_action, run_routine_on, ActiveScheduler, ActiveSchedulers, GlobalEffectDir,
};
use bevy::prelude::*;
use ffxi_actor::actor_state::SECOND_DEATH_ROUTINE;
use ffxi_dat::scheduler::StageKind;
use kuluu_render_core::components::WorldEntity;
use std::collections::{HashMap, HashSet};

/// Longest a spell kill waits for the caster's damage callback before the death starts anyway.
const SPELL_DEATH_HOLD_SECS: f32 = 10.0;

/// Battle messages of a spell result that takes HP from its target: damage, magic-burst damage,
/// the form for the other targets of an area spell, and an HP drain
/// (vendor/server/src/map/enums/msg_basic.h).
const SPELL_DAMAGE_MESSAGES: [u16; 4] = [2, 252, 264, 227];

/// The name a spell's completion routine runs under. A melee swing runs under its own name, so
/// its damage callback is not the spell's.
const COMPLETION_ROUTINE: [u8; 4] = *b"main";

/// A spell's lethal result is published with its finish packet, but the reference starts the
/// death routine when the spell effect lands at the caster's damage callback stage. The wait
/// covers the routine and, through [`kuluu_render_actors::defeat_latch::DeathHolds`], the pose.
/// Spell results carry no Defeated bit (vendor/server/src/map/action/action.cpp sets it for
/// physical damage only), so every target that a spell takes HP from waits.
struct SpellDeathHold {
    caster: Entity,
    expires: f32,
    /// Whether the target has read dead during this hold, so a later living read is a revival.
    seen_dead: bool,
}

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
    fn is_corpse(&self) -> bool {
        matches!(self.phase, Some(Phase::Dead | Phase::UnnotifiedCorpse))
    }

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
    spell_holds: HashMap<u32, SpellDeathHold>,
    /// Wire ids an update has shown as a player's pet. The server clears the owner before it
    /// sends the death byte, so the dismissing update no longer reads as a pet.
    pets: HashSet<u32>,
}

/// The targets a spell result can have killed. A Cure, an enfeeble and a miss kill nothing.
fn takes_hp(result: &kuluu_snapshot::CombatPopupResult) -> bool {
    let value = match result.text {
        kuluu_snapshot::CombatPopupText::Damage(value)
        | kuluu_snapshot::CombatPopupText::Recovery(value) => value,
        kuluu_snapshot::CombatPopupText::Miss => 0,
    };
    value > 0
        && result.battle.slot == kuluu_snapshot::BattleResultSlot::Main
        && SPELL_DAMAGE_MESSAGES.contains(&result.battle.message_id)
}

/// The category and target of an action whose Defeated bit reports a physical killing blow.
fn killing_blow(event: &kuluu_snapshot::ViewerEvent) -> Option<(u8, u32)> {
    use ffxi_proto::melee;
    let kuluu_snapshot::ViewerEvent::ActionStarted {
        action_kind,
        target_id: Some(target),
        outcome: Some((info, distortion, knockback)),
        ..
    } = event
    else {
        return None;
    };
    let physical = matches!(
        *action_kind,
        melee::CATEGORY_BASIC_ATTACK
            | melee::CATEGORY_RANGED_FINISH
            | melee::CATEGORY_SKILL_FINISH
            | melee::CATEGORY_MOB_SKILL_FINISH
            | melee::CATEGORY_PET_SKILL_FINISH
    );
    let defeated = melee::ResultOutcome::from_wire(*info, *distortion, *knockback).defeated();
    (physical && defeated).then_some((*action_kind, *target))
}

/// Starts a hold for every target the new spell results take HP from, oldest result first. A
/// later spell moves the hold to its caster, because only the last damage on a target can have
/// killed it, and leaves the time limit of the first.
fn hold_spell_targets(
    events: &kuluu_render_core::snapshot::EventLog,
    count: usize,
    q_world: &Query<(Entity, &WorldEntity)>,
    now: f32,
    holds: &mut HashMap<u32, SpellDeathHold>,
) {
    for (_, event) in events.recent_with_index().skip(events.recent.len() - count) {
        let kuluu_snapshot::ViewerEvent::CombatPopups {
            actor_id,
            action_kind: ffxi_proto::melee::CATEGORY_MAGIC_FINISH,
            results,
        } = event
        else {
            continue;
        };
        let Some((caster, _)) = q_world.iter().find(|(_, w)| w.id == *actor_id) else {
            continue;
        };
        for result in results.iter().filter(|result| takes_hp(result)) {
            holds
                .entry(result.target_id)
                .or_insert(SpellDeathHold {
                    caster,
                    expires: now + SPELL_DEATH_HOLD_SECS,
                    seen_dead: false,
                })
                .caster = caster;
        }
    }
}

/// Whether the server dismissed a pet that still has HP, as Release and Full Circle do: it sends
/// the death status byte with a nonzero HPP, so HP alone never admits this death. The model's
/// `dead` routine plays the departure of an avatar and stops the aura of a Luopan
/// (docs/avatar-release-departure-implement-084c-w595-20261225.json). Other actors that carry the
/// death byte with HP left are not observed, and stay on the HP rule.
fn dismissed_pet(entity: &kuluu_snapshot::Entity, pets: &HashSet<u32>) -> bool {
    entity.animation == ffxi_proto::decode::animation::DEATH
        && (pets.contains(&entity.id)
            || kuluu_render_core::nameplate_locator::model_is_luopan(entity.look.as_ref()))
}

/// Snapshot and action notifications share one admission decision for each observed life.
pub(super) fn dispatch_death_transitions(
    state: Res<kuluu_render_core::snapshot::SceneState>,
    events: Res<kuluu_render_core::snapshot::EventLog>,
    q_world: Query<(Entity, &WorldEntity)>,
    q_children: Query<&Children>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    mut q_active: Query<&mut ActiveSchedulers>,
    q_redirected: Query<(), With<kuluu_render_actors::look_resolver::RedirectedModel>>,
    q_second: Query<(), With<super::body_stage::SecondDeathRoutine>>,
    mut cache: ResMut<super::ActionDatCache>,
    mut held: ResMut<kuluu_render_actors::defeat_latch::DeathHolds>,
    global: Option<Res<GlobalEffectDir>>,
    mut transitions: Local<DeathTransitions>,
    mut stages: MessageReader<super::SchedulerStageEvent>,
    time: Res<Time>,
    mut commands: Commands,
) {
    let now = time.elapsed_secs();
    let landed: HashSet<Entity> = stages
        .read()
        .filter(|ev| {
            ev.stage.stage.kind == StageKind::DamageCallback && ev.scheduler == COMPLETION_ROUTINE
        })
        .map(|ev| ev.actor)
        .collect();
    let count = (events.pushed_total.saturating_sub(transitions.last_seen))
        .min(events.recent.len() as u64) as usize;
    transitions.last_seen = events.pushed_total;
    let blows: Vec<(u8, u32)> = events
        .recent_with_index()
        .rev()
        .take(count)
        .filter_map(|(_, event)| killing_blow(event))
        .collect();
    let defeated: HashSet<u32> = blows
        .iter()
        .filter(|(kind, _)| *kind == ffxi_proto::melee::CATEGORY_BASIC_ATTACK)
        .map(|(_, target)| *target)
        .collect();
    hold_spell_targets(&events, count, &q_world, now, &mut transitions.spell_holds);
    // Another source killed this target, so its death does not wait for the spell.
    for (_, target) in &blows {
        transitions.spell_holds.remove(target);
    }
    transitions.spell_holds.retain(|target, hold| {
        !landed.contains(&hold.caster)
            && hold.expires > now
            && q_world.get(hold.caster).is_ok()
            && q_world.iter().any(|(_, w)| w.id == *target)
    });
    held.0.clear();
    let present: HashSet<u32> = state.snapshot.entities.iter().map(|e| e.id).collect();
    transitions.pets.retain(|id| present.contains(id));
    transitions.pets.extend(
        state
            .snapshot
            .entities
            .iter()
            .filter(|e| e.kind == kuluu_snapshot::EntityKind::Pet)
            .map(|e| e.id),
    );
    let mut health: HashMap<_, _> = state
        .snapshot
        .entities
        .iter()
        .map(|entity| {
            let dead = if dismissed_pet(entity, &transitions.pets) {
                Some(true)
            } else {
                entity.hp_pct.map(|_| entity.is_dead())
            };
            (entity.id, dead)
        })
        .collect();
    // The local player's entity hp_pct can stay stale through a K.O., so its life follows
    // the published K.O. state that also drives its pose and the K.O. music. Without this a
    // K.O. with no Defeated action result, such as a GM `!hp 0`, would never start `dead`
    // and its `vded` death voice.
    if let Some(self_id) = state.snapshot.self_char_id {
        health.insert(
            self_id,
            Some(kuluu_render_core::snapshot::self_knocked_out(
                &state.snapshot,
            )),
        );
    }
    let status_bytes: HashMap<u32, u8> = state
        .snapshot
        .entities
        .iter()
        .filter(|entity| state.snapshot.self_char_id != Some(entity.id))
        .map(|entity| (entity.id, entity.animation))
        .collect();
    transitions
        .lives
        .retain(|entity, _| q_world.get(*entity).is_ok());
    for (entity, world) in &q_world {
        let corpse_held = status_bytes.get(&world.id).is_some_and(|&animation| {
            let was_dead = transitions.lives.get(&entity).is_some_and(Life::is_corpse);
            kuluu_render_core::snapshot::holds_corpse(was_dead, animation)
        });
        let dead = if corpse_held {
            Some(true)
        } else {
            health.get(&world.id).copied().flatten()
        };
        if dead == Some(true) || defeated.contains(&world.id) {
            cache.cancel_pending_item_actor(world.id);
        }
        // A hold defers only the death of a life still admitted as living. A death that was
        // admitted before the spell's packet arrived, and a corpse that a Raise targets, keep
        // their pose.
        let alive = transitions
            .lives
            .get(&entity)
            .is_some_and(|life| life.phase == Some(Phase::Alive));
        if let Some(hold) = transitions.spell_holds.get_mut(&world.id) {
            if alive && !(hold.seen_dead && dead == Some(false)) {
                if dead == Some(true) {
                    hold.seen_dead = true;
                    held.0.insert(world.id);
                }
                continue;
            }
            transitions.spell_holds.remove(&world.id);
        }
        let life = transitions.lives.entry(entity).or_default();
        if life.observe(dead, defeated.contains(&world.id)) {
            if let Ok(mut active) = q_active.get_mut(entity) {
                active.remove_routine_named(b"dead");
                active.remove_routine_named(&SECOND_DEATH_ROUTINE);
            }
        }
        if !life.pending || actor_render_routines(entity, &q_children, &q_render).is_none() {
            continue;
        }
        // Retain the request while loading; an available model without `dead` uses its existing pose fallback.
        life.pending = false;
        // A redirected model reloads at the death update, so its new actor is dead from birth
        // and starts no `dead` routine.
        if q_redirected.contains(entity) {
            continue;
        }
        if combat_log_enabled() {
            tracing::debug!(target: "combat", "COMBAT_DEAD target={} snapshot={:?}", world.id, dead);
        }
        run_routine_on(
            entity,
            if q_second.contains(entity) {
                &SECOND_DEATH_ROUTINE
            } else {
                b"dead"
            },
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
    use super::super::{
        ActionDatCache, ActionResultFields, CompletionExecutor, PendingActionDispatch,
    };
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
            monster_name: None,
            costume: None,
        }
    }

    #[test]
    fn death_clears_only_the_affected_pending_item_finish() {
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<ActionDatCache>()
            .init_resource::<kuluu_render_actors::defeat_latch::DeathHolds>()
            .init_resource::<Time>()
            .add_message::<super::super::SchedulerStageEvent>()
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
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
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
                        action_result: ActionResultFields::default(),
                        area: super::super::AreaRequest::default(),
                        blocks_swings: false,
                    },
                ));
        }
        app.update();
        assert_eq!(app.world().resource::<ActionDatCache>().pending.len(), 2);
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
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
                    action_result: ActionResultFields::default(),
                    area: super::super::AreaRequest::default(),
                    blocks_swings: false,
                },
            ));
        app.update();
        assert_eq!(app.world().resource::<ActionDatCache>().pending.len(), 3);
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::ActionStarted {
                actor_id: 1,
                action_id: 0,
                action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
                target_id: Some(2),
                result: None,
                animation: None,
                outcome: Some((ffxi_proto::melee::INFO_DEFEATED, 0, 0)),
                first_value: None,
                first_resolution: None,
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

    /// A script can give a dead monster HP while its status byte stays death. Its life does
    /// not revive until the byte clears.
    #[test]
    fn a_corpse_with_hp_again_stays_dead_until_the_status_byte_leaves_death() {
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<ActionDatCache>()
            .init_resource::<kuluu_render_actors::defeat_latch::DeathHolds>()
            .init_resource::<Time>()
            .add_message::<super::super::SchedulerStageEvent>()
            .add_systems(Update, dispatch_death_transitions);
        let actor = app
            .world_mut()
            .spawn(WorldEntity {
                id: 1,
                act_index: 1,
                kind: kuluu_snapshot::EntityKind::Mob,
            })
            .id();
        let pends_item_after = |app: &mut App, hp: u8, animation: u8| {
            let mut wire = wire_actor(1, hp);
            wire.kind = kuluu_snapshot::EntityKind::Mob;
            wire.animation = animation;
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
                .snapshot
                .entities = vec![wire];
            app.world_mut().resource_mut::<ActionDatCache>().pending = vec![(
                4942,
                PendingActionDispatch::Action {
                    actor_id: 1,
                    actor_entity: actor,
                    target_id: None,
                    executor: CompletionExecutor::ItemTasks,
                    action_result: ActionResultFields::default(),
                    area: super::super::AreaRequest::default(),
                    blocks_swings: false,
                },
            )];
            app.update();
            !app.world().resource::<ActionDatCache>().pending.is_empty()
        };
        let death = ffxi_proto::decode::animation::DEATH;
        assert!(pends_item_after(&mut app, 100, 0));
        assert!(
            pends_item_after(&mut app, 5, death),
            "the byte alone kills nobody"
        );
        assert!(!pends_item_after(&mut app, 0, death));
        assert!(!pends_item_after(&mut app, 100, death), "still a corpse");
        assert!(pends_item_after(&mut app, 100, 0));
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

    const SELF_ID: u32 = 10;
    /// The Hume male `vded` voices: ded1, ded2 and ded3 name se501014..se501016.
    const DEATH_VOICES: [([u8; 4], u32); 3] =
        [(*b"ded1", 501014), (*b"ded2", 501015), (*b"ded3", 501016)];
    const VOICE_FRAME: u32 = 1;
    const STEP_SECS: f32 = 1.0 / 30.0;

    fn stage(
        frame: u32,
        kind: ffxi_dat::scheduler::StageKind,
        raw_type: u8,
        id: [u8; 4],
    ) -> ffxi_dat::scheduler::TimedStage {
        ffxi_dat::scheduler::TimedStage {
            frame,
            stage: ffxi_dat::scheduler::SchedulerStage {
                clock_window: None,
                hand_off_to: None,
                routine_call: 0,
                animation_mode: None,
                hand: None,
                stage_words: ffxi_dat::scheduler::SYNTHESIZED_STAGE_WORDS,
                kind,
                raw_type,
                delay_frames: 0,
                duration_frames: 0,
                id,
                max_loops: 0,
                transition_in: 0,
                transition_out: 0,
                random_group: None,
                local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
                model_transform: None,
                follow_points: None,
                screen_color: None,
                afterimage: None,
                actor_fade: None,
                idle_transition_time: None,
                flinch_duration: None,
                flinch_blend: None,
                knockback: None,
                defend_pose: None,
                model_visibility: None,
                look: None,
                death_motion_file_scope: None,
                actor_rotation: None,
                turn_toward_step_degrees: None,
                overlay: None,
                spell_effect: None,
                light_multiplier: None,
                sound_range: None,
                control_flow: None,
                motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                random_gate_bit: None,
            },
        }
    }

    /// The shape of the PC skeleton DAT `dead` routine: it starts the face DAT's `vded` at frame
    /// 0 beside the collapse, and `vded` picks one voice from a random block on frame 1.
    fn self_death_routines(
        voice_frame: u32,
    ) -> HashMap<ffxi_dat::datid::DatId, ffxi_dat::scheduler::Scheduler> {
        use ffxi_dat::scheduler::{Scheduler, StageKind};
        let mut voices: Vec<_> = DEATH_VOICES
            .iter()
            .map(|(name, _)| {
                let mut voice = stage(voice_frame, StageKind::SoundOnCaster, 0x0A, *name);
                voice.stage.random_group = Some(0);
                voice
            })
            .collect();
        voices.push(stage(voice_frame, StageKind::Unknown, 0x00, [0; 4]));
        let dead = Scheduler {
            name: *b"dead",
            stages: vec![
                stage(0, StageKind::SubRoutine, 0x57, *b"vded"),
                stage(92, StageKind::FootstepSound, 0x78, [0; 4]),
                stage(118, StageKind::Unknown, 0x00, [0; 4]),
            ],
        };
        let vded = Scheduler {
            name: *b"vded",
            stages: voices,
        };
        [dead, vded]
            .into_iter()
            .map(|s| (ffxi_dat::datid::DatId::from_name(&s.name), s))
            .collect()
    }

    #[derive(Resource, Default)]
    struct Heard(Vec<(f32, u32)>);

    fn hear(
        time: Res<Time>,
        mut reader: MessageReader<crate::audio::SfxEvent>,
        mut heard: ResMut<Heard>,
    ) {
        let now = time.elapsed_secs();
        heard.0.extend(reader.read().map(|ev| (now, ev.se_id)));
    }

    /// The local player alive, with its render actor carrying the death routines and the face
    /// SEPs, plus the K.O. music owner beside the death admission.
    fn self_death_app() -> (App, Entity) {
        self_death_app_with_voice_at(VOICE_FRAME)
    }

    fn self_death_app_with_voice_at(voice_frame: u32) -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<ActionDatCache>()
            .init_resource::<kuluu_render_actors::defeat_latch::DeathHolds>()
            .init_resource::<Time>()
            .init_resource::<Heard>()
            .init_resource::<crate::audio::BgmPlaybackState>()
            .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
                12.0,
            ))
            .add_message::<super::super::SchedulerStageEvent>()
            .add_message::<super::super::CutsceneMotionDone>()
            .add_message::<crate::audio::SfxEvent>()
            .add_systems(
                Update,
                (
                    dispatch_death_transitions,
                    super::super::tick_active_schedulers,
                    super::super::dispatch_sound_stages,
                    hear,
                    crate::audio::derive_bgm_playback_state,
                )
                    .chain(),
            );
        let seps = DEATH_VOICES
            .iter()
            .map(|&(name, se_id)| {
                (
                    name,
                    ffxi_dat::sep::Sep {
                        name,
                        se_id,
                        flags: 0,
                    },
                )
            })
            .collect();
        let wire = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: SELF_ID,
                    act_index: SELF_ID as u16,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
                Transform::default(),
                super::super::ActionAssets {
                    seps,
                    ..Default::default()
                },
            ))
            .id();
        app.world_mut().spawn((
            ChildOf(wire),
            kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_routines_for_test(
                SELF_ID,
                self_death_routines(voice_frame),
            ),
        ));
        let snapshot = &mut app
            .world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot;
        snapshot.self_char_id = Some(SELF_ID);
        snapshot.entities = vec![wire_actor(SELF_ID, 100)];
        step(&mut app, 0.0);
        (app, wire)
    }

    fn step(app: &mut App, secs: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(secs));
        app.update();
    }

    fn publish_ko(app: &mut App, knocked_out: bool) {
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .death_homepoint_secs = knocked_out.then_some(3599);
    }

    fn voices_heard(app: &App) -> Vec<(f32, u32)> {
        app.world()
            .resource::<Heard>()
            .0
            .iter()
            .copied()
            .filter(|(_, se_id)| DEATH_VOICES.iter().any(|&(_, voice)| voice == *se_id))
            .collect()
    }

    /// A K.O. with no Defeated result (a GM `!hp 0`) leaves the self entity's hp_pct at 100;
    /// the published K.O. still starts `dead`, so one death voice plays on the next routine
    /// frame and the K.O. music follows its fixed wait. Each offset is measured from the
    /// K.O. state independently.
    #[test]
    fn a_published_self_ko_plays_one_death_voice_before_the_ko_music() {
        let (mut app, _) = self_death_app();
        let ko_at = app.world().resource::<Time>().elapsed_secs();
        publish_ko(&mut app, true);
        step(&mut app, 0.0);
        let mut music_at = None;
        for _ in 0..90 {
            step(&mut app, STEP_SECS);
            if music_at.is_none()
                && app
                    .world()
                    .resource::<crate::audio::BgmPlaybackState>()
                    .dead
            {
                music_at = Some(app.world().resource::<Time>().elapsed_secs());
            }
        }
        let voices = voices_heard(&app);
        assert_eq!(voices.len(), 1, "one voice for one K.O.: {voices:?}");
        let voice_offset = voices[0].0 - ko_at;
        assert!(
            voice_offset <= VOICE_FRAME as f32 / super::super::ROUTINE_FPS + STEP_SECS,
            "the voice lands with the K.O. state, not {voice_offset} s later"
        );
        let music_offset = music_at.expect("K.O. music") - ko_at;
        assert!(
            (0.0..=STEP_SECS + 1e-3).contains(&music_offset),
            "the K.O. music switch starts with the K.O. state: {music_offset} s"
        );
    }

    /// A revive or a despawn (zone change, disconnect) that lands before the voice frame stops
    /// the `dead` routine, so its voice never plays. The authored voice at `vded` frame 1 runs in
    /// the call frame (CALL_BIRTH_TICKS), so this case authors it later.
    #[test]
    fn a_revive_or_despawn_before_the_voice_frame_cancels_the_voice() {
        for despawn in [false, true] {
            let (mut app, wire) = self_death_app_with_voice_at(8);
            publish_ko(&mut app, true);
            step(&mut app, 0.0);
            assert!(
                app.world()
                    .get::<super::super::ActiveSchedulers>(wire)
                    .and_then(|s| s.remaining_frames_named(b"dead"))
                    .is_some(),
                "the K.O. starts `dead` on the self"
            );
            if despawn {
                app.world_mut().entity_mut(wire).despawn();
            } else {
                publish_ko(&mut app, false);
                step(&mut app, 0.0);
                assert!(app
                    .world()
                    .get::<super::super::ActiveSchedulers>(wire)
                    .and_then(|s| s.remaining_frames_named(b"dead"))
                    .is_none());
            }
            for _ in 0..30 {
                step(&mut app, STEP_SECS);
            }
            assert!(voices_heard(&app).is_empty(), "despawn={despawn}");
        }
    }

    /// A model with a 0x98 redirect reloads at the death update, so the new actor is dead from
    /// birth and no `dead` routine starts on it.
    #[test]
    fn a_redirected_model_starts_no_dead_routine_at_death() {
        for redirected in [false, true] {
            let (mut app, wire) = self_death_app();
            if redirected {
                app.world_mut()
                    .entity_mut(wire)
                    .insert(kuluu_render_actors::look_resolver::RedirectedModel);
            }
            publish_ko(&mut app, true);
            step(&mut app, 0.0);
            let started = app
                .world()
                .get::<super::super::ActiveSchedulers>(wire)
                .and_then(|s| s.remaining_frames_named(b"dead"))
                .is_some();
            assert_eq!(started, !redirected, "redirected={redirected}");
        }
    }

    const CASTER_ID: u32 = 20;

    /// A living player other than the local one, in [`SELF_ID`]'s wire entity, beside a caster.
    fn spell_target_app() -> (App, Entity, Entity) {
        let (mut app, target) = self_death_app();
        let caster = app
            .world_mut()
            .spawn(WorldEntity {
                id: CASTER_ID,
                act_index: CASTER_ID as u16,
                kind: kuluu_snapshot::EntityKind::Pc,
            })
            .id();
        let snapshot = &mut app
            .world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot;
        snapshot.self_char_id = None;
        snapshot.entities = vec![wire_actor(SELF_ID, 100), wire_actor(CASTER_ID, 100)];
        step(&mut app, 0.0);
        (app, target, caster)
    }

    fn publish_target_hp(app: &mut App, hp: u8) {
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .entities[0]
            .hp_pct = Some(hp);
    }

    const OTHER_ID: u32 = 30;
    /// "<caster> casts <spell>. <target> takes N points of damage."
    const DAMAGE_MESSAGE: u16 = 2;
    /// "<target> takes N points of damage.", another target of an area spell.
    const AREA_DAMAGE_MESSAGE: u16 = 264;
    /// "<caster> casts <spell>. <target> recovers N HP."
    const CURE_MESSAGE: u16 = 7;

    fn popup(
        target_id: u32,
        message_id: u16,
        text: kuluu_snapshot::CombatPopupText,
    ) -> kuluu_snapshot::CombatPopupResult {
        kuluu_snapshot::CombatPopupResult {
            target_id,
            text,
            skillchain: false,
            battle: kuluu_snapshot::BattleResultMeta {
                message_id,
                target_id,
                slot: kuluu_snapshot::BattleResultSlot::Main,
                ..Default::default()
            },
        }
    }

    fn publish_spell_results(
        app: &mut App,
        actor_id: u32,
        results: Vec<kuluu_snapshot::CombatPopupResult>,
    ) {
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CombatPopups {
                actor_id,
                action_kind: ffxi_proto::melee::CATEGORY_MAGIC_FINISH,
                results,
            });
    }

    fn damage_on_target() -> kuluu_snapshot::CombatPopupResult {
        popup(
            SELF_ID,
            DAMAGE_MESSAGE,
            kuluu_snapshot::CombatPopupText::Damage(155),
        )
    }

    fn publish_spell_finish(app: &mut App) {
        publish_spell_results(app, CASTER_ID, vec![damage_on_target()]);
    }

    fn publish_melee_kill(app: &mut App) {
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::ActionStarted {
                actor_id: OTHER_ID,
                action_id: 0,
                action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
                target_id: Some(SELF_ID),
                result: None,
                animation: None,
                outcome: Some((ffxi_proto::melee::INFO_DEFEATED, 0, 0)),
                first_value: None,
                first_resolution: None,
            });
    }

    fn publish_callback_of(app: &mut App, caster: Entity, scheduler: [u8; 4]) {
        app.world_mut()
            .write_message(super::super::SchedulerStageEvent {
                identity: Default::default(),
                actor: caster,
                target: None,
                stage: stage(0, StageKind::DamageCallback, 0x2B, *b"    "),
                scheduler,
            });
    }

    fn publish_damage_callback(app: &mut App, caster: Entity) {
        publish_callback_of(app, caster, COMPLETION_ROUTINE);
    }

    /// A second living actor with no model, listed after the caster.
    fn spawn_other(app: &mut App) {
        app.world_mut().spawn(WorldEntity {
            id: OTHER_ID,
            act_index: OTHER_ID as u16,
            kind: kuluu_snapshot::EntityKind::Pc,
        });
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .entities
            .push(wire_actor(OTHER_ID, 100));
        step(app, 0.0);
    }

    fn death_held(app: &App) -> bool {
        app.world()
            .resource::<kuluu_render_actors::defeat_latch::DeathHolds>()
            .0
            .contains(&SELF_ID)
    }

    fn dead_routine_running(app: &App, target: Entity) -> bool {
        app.world()
            .get::<super::super::ActiveSchedulers>(target)
            .and_then(|s| s.remaining_frames_named(b"dead"))
            .is_some()
    }

    fn run_frames(app: &mut App, frames: u32) {
        for _ in 0..frames {
            step(app, STEP_SECS);
        }
    }

    #[test]
    fn a_snapshot_death_during_a_spell_hold_starts_one_dead_routine_at_the_callback() {
        let (mut app, target, caster) = spell_target_app();
        publish_spell_finish(&mut app);
        step(&mut app, STEP_SECS);
        assert!(!death_held(&app), "a living target is not listed");
        publish_target_hp(&mut app, 0);
        run_frames(&mut app, 30);
        assert!(death_held(&app));
        assert!(!dead_routine_running(&app, target));
        publish_damage_callback(&mut app, caster);
        step(&mut app, STEP_SECS);
        assert!(!death_held(&app));
        assert!(dead_routine_running(&app, target));
        run_frames(&mut app, 150);
        assert_eq!(voices_heard(&app).len(), 1, "one `dead` for one life");
    }

    #[test]
    fn the_hold_limit_releases_a_death_with_no_callback() {
        let (mut app, target, _) = spell_target_app();
        publish_spell_finish(&mut app);
        publish_target_hp(&mut app, 0);
        step(&mut app, STEP_SECS);
        step(&mut app, SPELL_DEATH_HOLD_SECS - 1.0);
        assert!(death_held(&app));
        assert!(!dead_routine_running(&app, target));
        step(&mut app, 1.5);
        assert!(!death_held(&app));
        assert!(dead_routine_running(&app, target));
    }

    #[test]
    fn a_snapshot_death_without_a_hold_starts_at_once() {
        let (mut app, target, _) = spell_target_app();
        publish_target_hp(&mut app, 0);
        step(&mut app, STEP_SECS);
        assert!(!death_held(&app));
        assert!(dead_routine_running(&app, target));
    }

    #[test]
    fn a_cure_followed_by_a_melee_kill_collapses_at_once() {
        let (mut app, target, _) = spell_target_app();
        publish_spell_results(
            &mut app,
            CASTER_ID,
            vec![popup(
                SELF_ID,
                CURE_MESSAGE,
                kuluu_snapshot::CombatPopupText::Recovery(30),
            )],
        );
        step(&mut app, STEP_SECS);
        publish_melee_kill(&mut app);
        publish_target_hp(&mut app, 0);
        step(&mut app, STEP_SECS);
        assert!(!death_held(&app));
        assert!(dead_routine_running(&app, target));
    }

    #[test]
    fn a_melee_kill_ends_the_hold_of_a_spell_that_did_not_kill() {
        let (mut app, target, _) = spell_target_app();
        publish_spell_finish(&mut app);
        step(&mut app, STEP_SECS);
        publish_melee_kill(&mut app);
        publish_target_hp(&mut app, 0);
        step(&mut app, STEP_SECS);
        assert!(!death_held(&app));
        assert!(dead_routine_running(&app, target));
    }

    #[test]
    fn a_swing_callback_of_the_caster_keeps_the_hold() {
        let (mut app, target, caster) = spell_target_app();
        publish_spell_finish(&mut app);
        publish_target_hp(&mut app, 0);
        step(&mut app, STEP_SECS);
        publish_callback_of(&mut app, caster, *b"ati0");
        step(&mut app, STEP_SECS);
        assert!(death_held(&app));
        assert!(!dead_routine_running(&app, target));
    }

    #[test]
    fn a_second_spell_takes_the_hold_without_extending_it() {
        let (mut app, target, caster) = spell_target_app();
        spawn_other(&mut app);
        publish_spell_finish(&mut app);
        step(&mut app, STEP_SECS);
        step(&mut app, SPELL_DEATH_HOLD_SECS - 2.0);
        publish_spell_results(&mut app, OTHER_ID, vec![damage_on_target()]);
        publish_target_hp(&mut app, 0);
        step(&mut app, STEP_SECS);
        publish_damage_callback(&mut app, caster);
        step(&mut app, STEP_SECS);
        assert!(death_held(&app), "the first caster no longer ends the hold");
        step(&mut app, 2.5);
        assert!(!death_held(&app));
        assert!(dead_routine_running(&app, target));
    }

    #[test]
    fn every_damaged_target_of_an_area_spell_waits() {
        let (mut app, _, caster) = spell_target_app();
        spawn_other(&mut app);
        publish_spell_results(
            &mut app,
            CASTER_ID,
            vec![
                damage_on_target(),
                popup(
                    OTHER_ID,
                    AREA_DAMAGE_MESSAGE,
                    kuluu_snapshot::CombatPopupText::Damage(120),
                ),
            ],
        );
        publish_target_hp(&mut app, 0);
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .entities[2]
            .hp_pct = Some(0);
        step(&mut app, STEP_SECS);
        let held = |app: &App| {
            app.world()
                .resource::<kuluu_render_actors::defeat_latch::DeathHolds>()
                .0
                .clone()
        };
        assert_eq!(held(&app), HashSet::from([SELF_ID, OTHER_ID]));
        publish_damage_callback(&mut app, caster);
        step(&mut app, STEP_SECS);
        assert!(held(&app).is_empty());
    }

    /// The death status can arrive before the spell finish. The death is then already admitted,
    /// so the late packet holds nothing and starts no second routine.
    #[test]
    fn a_spell_finish_after_the_death_status_holds_nothing() {
        let (mut app, target, caster) = spell_target_app();
        publish_target_hp(&mut app, 0);
        step(&mut app, STEP_SECS);
        assert!(dead_routine_running(&app, target));
        publish_spell_finish(&mut app);
        step(&mut app, STEP_SECS);
        assert!(!death_held(&app));
        publish_damage_callback(&mut app, caster);
        run_frames(&mut app, 150);
        assert_eq!(voices_heard(&app).len(), 1);
    }

    /// A Raise is a spell finish on a corpse; the corpse must not be listed as living.
    #[test]
    fn a_spell_finish_on_a_corpse_does_not_stand_it_up() {
        let (mut app, _, _) = spell_target_app();
        publish_target_hp(&mut app, 0);
        step(&mut app, STEP_SECS);
        publish_spell_finish(&mut app);
        run_frames(&mut app, 3);
        assert!(!death_held(&app));
    }

    #[test]
    fn revival_and_despawn_clear_a_spell_hold() {
        let (mut app, target, _) = spell_target_app();
        publish_spell_finish(&mut app);
        publish_target_hp(&mut app, 0);
        step(&mut app, STEP_SECS);
        publish_target_hp(&mut app, 100);
        step(&mut app, STEP_SECS);
        assert!(!death_held(&app));
        publish_target_hp(&mut app, 0);
        step(&mut app, STEP_SECS);
        assert!(
            dead_routine_running(&app, target),
            "the next death does not wait for the revived life's spell"
        );

        let (mut app, target, _) = spell_target_app();
        publish_spell_finish(&mut app);
        publish_target_hp(&mut app, 0);
        step(&mut app, STEP_SECS);
        app.world_mut().entity_mut(target).despawn();
        step(&mut app, STEP_SECS);
        assert!(!death_held(&app));
    }

    const LUOPAN_MODEL: u16 = 2856;
    /// A monster model outside the Luopan range.
    const OTHER_MODEL: u16 = 2866;
    const LUOPAN_HPP: u8 = 80;
    /// The aura generator of the Luopan model DAT's `stop` routine.
    const AURA_GENERATOR: [u8; 4] = *b"sen1";

    fn wire_pet(id: u32, modelid: u16, animation: u8) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            kind: kuluu_snapshot::EntityKind::Mob,
            look: Some(kuluu_snapshot::EntityLook::Standard { modelid }),
            animation,
            ..wire_actor(id, LUOPAN_HPP)
        }
    }

    /// The shape of the Luopan model DAT: `dead` calls `stop`, which stops the aura generators.
    fn luopan_routines() -> HashMap<ffxi_dat::datid::DatId, ffxi_dat::scheduler::Scheduler> {
        use ffxi_dat::scheduler::{Scheduler, StageKind};
        let dead = Scheduler {
            name: *b"dead",
            stages: vec![
                stage(0, StageKind::SubRoutine, 0x57, *b"stop"),
                stage(0, StageKind::Unknown, 0x00, [0; 4]),
            ],
        };
        let stop = Scheduler {
            name: *b"stop",
            stages: vec![
                stage(0, StageKind::StopParticle, 0x2D, AURA_GENERATOR),
                stage(0, StageKind::Unknown, 0x00, [0; 4]),
            ],
        };
        [dead, stop]
            .into_iter()
            .map(|s| (ffxi_dat::datid::DatId::from_name(&s.name), s))
            .collect()
    }

    /// The actors that a stop stage named, in emission order.
    #[derive(Resource, Default)]
    struct Stopped(Vec<(Entity, [u8; 4])>);

    fn hear_stops(
        mut reader: MessageReader<super::super::SchedulerStageEvent>,
        mut stopped: ResMut<Stopped>,
    ) {
        stopped.0.extend(
            reader
                .read()
                .filter(|ev| ev.stage.stage.kind == StageKind::StopParticle)
                .map(|ev| (ev.actor, ev.stage.stage.id)),
        );
    }

    /// Two living actors with the Luopan routines: ids 1 and 2 with the given models.
    fn pet_app(models: [u16; 2]) -> (App, [Entity; 2]) {
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<ActionDatCache>()
            .init_resource::<kuluu_render_actors::defeat_latch::DeathHolds>()
            .init_resource::<Time>()
            .init_resource::<Stopped>()
            .add_message::<super::super::SchedulerStageEvent>()
            .add_message::<super::super::CutsceneMotionDone>()
            .add_systems(
                Update,
                (
                    dispatch_death_transitions,
                    super::super::tick_active_schedulers,
                    hear_stops,
                )
                    .chain(),
            );
        let actors = [1, 2].map(|id| {
            let wire = app
                .world_mut()
                .spawn((
                    WorldEntity {
                        id,
                        act_index: id as u16,
                        kind: kuluu_snapshot::EntityKind::Mob,
                    },
                    Transform::default(),
                ))
                .id();
            app.world_mut().spawn((
                ChildOf(wire),
                kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_routines_for_test(
                    id,
                    luopan_routines(),
                ),
            ));
            wire
        });
        publish_pets(&mut app, models, [0, 0]);
        (app, actors)
    }

    fn publish_pets(app: &mut App, models: [u16; 2], animations: [u8; 2]) {
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .entities = vec![
            wire_pet(1, models[0], animations[0]),
            wire_pet(2, models[1], animations[1]),
        ];
        for _ in 0..4 {
            step(app, STEP_SECS);
        }
    }

    /// Full Circle: the death status byte with HP left starts the Luopan's `dead`, whose `stop`
    /// ends its aura, once. The other Luopan keeps its aura.
    #[test]
    fn a_dismissed_luopan_stops_its_own_aura_and_no_other() {
        let models = [LUOPAN_MODEL, LUOPAN_MODEL];
        let (mut app, [first, _]) = pet_app(models);
        assert!(app.world().resource::<Stopped>().0.is_empty());
        let dismissed = [ffxi_proto::decode::animation::DEATH, 0];
        publish_pets(&mut app, models, dismissed);
        publish_pets(&mut app, models, dismissed);
        assert_eq!(
            app.world().resource::<Stopped>().0,
            vec![(first, AURA_GENERATOR)]
        );
    }

    /// Release: the update that carries the death byte reads as a mob, because the server has
    /// cleared the owner. An entity seen as a pet before it still starts its `dead`.
    #[test]
    fn a_released_pet_starts_dead_after_its_owner_is_cleared() {
        let models = [OTHER_MODEL, OTHER_MODEL];
        let (mut app, [first, _]) = pet_app(models);
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .entities[0]
            .kind = kuluu_snapshot::EntityKind::Pet;
        step(&mut app, STEP_SECS);
        publish_pets(&mut app, models, [ffxi_proto::decode::animation::DEATH, 0]);
        assert_eq!(
            app.world().resource::<Stopped>().0,
            vec![(first, AURA_GENERATOR)]
        );
    }

    /// An actor never seen as a pet takes this rule only with a Luopan model, and a despawn with
    /// no death byte starts no `dead`.
    #[test]
    fn the_death_byte_with_hp_left_or_a_despawn_starts_no_dead_elsewhere() {
        let models = [OTHER_MODEL, LUOPAN_MODEL];
        let (mut app, [_, luopan]) = pet_app(models);
        publish_pets(&mut app, models, [ffxi_proto::decode::animation::DEATH, 0]);
        app.world_mut().entity_mut(luopan).despawn();
        for _ in 0..4 {
            step(&mut app, STEP_SECS);
        }
        assert!(app.world().resource::<Stopped>().0.is_empty());
    }
}
