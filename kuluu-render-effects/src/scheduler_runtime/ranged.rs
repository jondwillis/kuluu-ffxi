//! The ranged actions' own routines: the ranged start (s2c 0x028 category 12, `calg`) and the
//! ranged finish (category 2, `shlg`). The pose selector plays their clips, so they run here for
//! their other stages.
//!
//! Both are in the race file. Their equipment-motion stage names `lc??` or `ls??`
//! ([`super::server_routine::dispatch_equipment_motion_stages`]), and those reach the rest
//! (docs/charts/combat-thrown-weapon.md, DATs of game 30261102_0). The weapon DAT routines
//! `lgin`, `kalg`, `chlg` and `lgot` play the shot sounds. A hit goes through `ls??` -> global
//! `ldad` -> `daml` -> the target's `ldam` -> the attacker's `lhit` -> weapon `eflg` (global
//! `sho1`) and `selg`.
//!
//! The same `ldad` runs `atpr` (the add-effect spark) 4 ticks before `daml`, and `crtl` (the
//! critical spark) after it, so both inline into the shot's timeline when its result answers
//! their conditions. The victim's flinch and hurt voice come from `ldam` alone: `ldad` has no
//! `dam0`, so no [`PendingHitReaction`] is armed for a shot.

use super::*;

/// The routine of a ranged start, which an interrupt ends.
const RANGED_START_ROUTINE: [u8; 4] = *b"calg";

fn is_ranged_interrupt(action_kind: u8, action_id: u32, animation: Option<u16>) -> bool {
    action_kind == ffxi_proto::melee::CATEGORY_RANGED_START
        && (animation == Some(ffxi_proto::melee::RANGED_INTERRUPT_ANIMATION)
            || ffxi_vocab::magic::magic_start_routine(action_id).is_some_and(|m| m.interrupt))
}

/// Starts `calg` or `shlg` on the shooter with its Motion stages suppressed. The routine carries
/// the action's target result, which the `daml` switch behind a shot's `ldad` reads. An
/// interrupted aim drops `calg` and the `lc??` routine it started.
pub fn dispatch_ranged_action_started(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    q_children: Query<&Children>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    global: Option<Res<GlobalEffectDir>>,
    mut sim: ResMut<crate::particle_sim::ParticleSimulator>,
    mut commands: Commands,
    mut last_seen: Local<u64>,
    // The add-effect kind of each actor's next action, from the event ahead of it.
    mut kinds: Local<HashMap<u32, u8>>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    for ev in events.recent.iter().rev().take(new_count).rev() {
        if let kuluu_snapshot::ViewerEvent::ResultReactions { actor_id, swings } = ev {
            if let Some(first) = swings.first() {
                kinds.insert(*actor_id, first.add_effect_kind);
            }
        }
        let kuluu_snapshot::ViewerEvent::ActionStarted {
            actor_id,
            action_id,
            action_kind,
            target_id,
            animation,
            outcome,
            first_value,
            first_resolution,
            ..
        } = *ev
        else {
            continue;
        };
        // Taken for every action, so kinds never outlive the action that carried them.
        let add_effect_kind = kinds.remove(&actor_id).unwrap_or_default();
        if !matches!(
            action_kind,
            ffxi_proto::melee::CATEGORY_RANGED_START | ffxi_proto::melee::CATEGORY_RANGED_FINISH
        ) {
            continue;
        }
        let Some(&actor_entity) = tracked.by_id.get(&actor_id) else {
            continue;
        };
        if is_ranged_interrupt(action_kind, action_id, animation) {
            end_cast_routine(
                actor_entity,
                RANGED_START_ROUTINE,
                &q_children,
                &q_render,
                &mut sim,
                &mut commands,
            );
            continue;
        }
        let Some((routine, _looping)) = kuluu_render_actors::ffxi_actor_render::action_routine(
            action_kind,
            action_id,
            None,
            animation,
        ) else {
            continue;
        };
        let Some(actor_routines) = actor_render_routines(actor_entity, &q_children, &q_render)
        else {
            continue;
        };
        let mut lookup = RoutineLookup::new().with_actor(actor_routines);
        if let Some(g) = global.as_ref() {
            lookup = lookup.with_dat(&g.schedulers);
        }
        let shot = action_kind == ffxi_proto::melee::CATEGORY_RANGED_FINISH;
        let result = ActionResultFields {
            info: outcome.map(|(info, _, _)| u32::from(info)),
            param: first_value,
            resolution: first_resolution.map(u32::from),
            hit_distortion: outcome.map(|(_, hit_distortion, _)| hit_distortion),
            add_effect_kind: shot.then_some(u32::from(add_effect_kind)),
            attacker_is_player: shot.then_some(
                kuluu_render_actors::routine_timeline::attacker_is_player_value(actor_id),
            ),
        };
        let Some(active) = ActiveScheduler::from_action_routine_with_motion(
            &lookup,
            &routine.0,
            MotionStages::Suppress,
            result,
        ) else {
            continue;
        };
        let target = target_id.and_then(|id| tracked.by_id.get(&id).copied());
        enqueue_routine(&mut commands, actor_entity, active.with_target(target));
        commands
            .entity(actor_entity)
            .try_insert(ActionTarget(target));
    }
}
