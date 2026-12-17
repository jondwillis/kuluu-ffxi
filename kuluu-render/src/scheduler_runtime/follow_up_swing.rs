//! The swings after the first of one attack round. A dual-wield round, or one with extra attacks,
//! carries several results in one 0x028. The reference plays one swing routine for each result.
//! Each later swing starts on the frame the swing before it ends, and the `atk0` voice routine
//! starts once per round (docs/dual-wield-follow-up-swing-timing-20261217-w76.json).
//!
//! [`release_follow_up_swings`] pushes each later result into the event log as its own basic-attack
//! `ActionStarted` when the swing before it ends. The melee dispatch and the pose pass then play it
//! as they play the first swing. Only [`super::dispatch_melee_action_started`] reads swing ends.

use bevy::prelude::*;
use kuluu_snapshot::{FollowUpSwing, ViewerEvent};
use std::collections::{HashMap, HashSet, VecDeque};

/// How long a queued swing waits for the swing before it to be armed. A swing that the melee
/// dispatch drops (an untracked actor, a model with no swing routine) never reports an end.
const ARM_TIMEOUT_SECS: f32 = 2.0;

/// The rest of each attacker's current round, and the log indices of the swings released from it.
#[derive(Resource, Default, Debug)]
pub struct FollowUpSwings {
    rounds: HashMap<u32, Round>,
    released: HashSet<u64>,
}

#[derive(Debug)]
struct Round {
    target_id: u32,
    swings: VecDeque<FollowUpSwing>,
    /// When the swing before the next one ends. `None` until the melee dispatch arms it.
    previous_ends_at: Option<f32>,
    waiting_since: f32,
}

impl FollowUpSwings {
    /// Whether the log entry at `event_index` is a later swing of a round, not the round's start.
    pub fn is_follow_up(&self, event_index: u64) -> bool {
        self.released.contains(&event_index)
    }

    /// Records when the swing that the melee dispatch armed for `actor_id` ends.
    pub fn swing_armed(&mut self, actor_id: u32, ends_at: f32) {
        if let Some(round) = self.rounds.get_mut(&actor_id) {
            round.previous_ends_at = Some(ends_at);
        }
    }
}

/// Reads new rounds from the event log, and pushes each later swing whose previous swing has
/// ended. Runs before the pose pass and the melee dispatch, so both see a released swing on
/// the frame it is pushed.
pub fn release_follow_up_swings(
    time: Res<Time>,
    mut events: ResMut<crate::snapshot::EventLog>,
    mut follow_ups: ResMut<FollowUpSwings>,
    mut last_seen: Local<u64>,
) {
    let now = time.elapsed_secs();
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    for (event_index, event) in events.recent_with_index().rev().take(new_count).rev() {
        match event {
            ViewerEvent::ActionStarted {
                actor_id,
                action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
                ..
            } if !follow_ups.is_follow_up(event_index) => {
                follow_ups.rounds.remove(actor_id);
            }
            ViewerEvent::FollowUpSwings {
                actor_id,
                target_id,
                swings,
            } => {
                follow_ups.rounds.insert(
                    *actor_id,
                    Round {
                        target_id: *target_id,
                        swings: swings.iter().copied().collect(),
                        previous_ends_at: None,
                        waiting_since: now,
                    },
                );
            }
            ViewerEvent::ZoneChanged { .. } | ViewerEvent::Disconnected { .. } => {
                follow_ups.rounds.clear();
            }
            _ => {}
        }
    }
    let first_kept = events
        .pushed_total
        .saturating_sub(crate::snapshot::EVENT_LOG_CAP as u64);
    follow_ups.released.retain(|index| *index >= first_kept);

    let mut due = Vec::new();
    follow_ups
        .rounds
        .retain(|actor_id, round| match round.previous_ends_at {
            Some(ends_at) if now >= ends_at => {
                if let Some(swing) = round.swings.pop_front() {
                    due.push((*actor_id, round.target_id, swing));
                }
                round.previous_ends_at = None;
                round.waiting_since = now;
                !round.swings.is_empty()
            }
            Some(_) => true,
            None => now - round.waiting_since < ARM_TIMEOUT_SECS,
        });
    due.sort_by_key(|(actor_id, ..)| *actor_id);
    for (actor_id, target_id, swing) in due {
        follow_ups.released.insert(events.pushed_total);
        events.push(ViewerEvent::ActionStarted {
            actor_id,
            action_id: 0,
            action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
            target_id: Some(target_id),
            result: Some(swing.result),
            animation: Some(swing.result.1),
            outcome: Some(swing.outcome),
            first_value: Some(swing.value),
        });
    }
    *last_seen = events.pushed_total;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const ATTACKER: u32 = 0x0100_0001;
    const MOB: u32 = 0x0100_0002;

    fn swing(animation: u16, value: u32) -> FollowUpSwing {
        FollowUpSwing {
            result: (0, animation),
            outcome: (0, 1, 0),
            value,
        }
    }

    fn round_start() -> ViewerEvent {
        ViewerEvent::ActionStarted {
            actor_id: ATTACKER,
            action_id: 0,
            action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
            target_id: Some(MOB),
            result: Some((0, 0)),
            animation: Some(0),
            outcome: Some((0, 1, 0)),
            first_value: Some(30),
        }
    }

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<crate::snapshot::EventLog>()
            .init_resource::<FollowUpSwings>()
            .add_systems(Update, release_follow_up_swings);
        app
    }

    fn push(app: &mut App, event: ViewerEvent) {
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(event);
    }

    fn advance(app: &mut App, secs: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(secs));
        app.update();
    }

    fn last_event(app: &App) -> (u64, ViewerEvent) {
        let events = app.world().resource::<crate::snapshot::EventLog>();
        let (index, event) = events.recent_with_index().last().expect("an event");
        (index, event.clone())
    }

    fn pushed(app: &App) -> u64 {
        app.world()
            .resource::<crate::snapshot::EventLog>()
            .pushed_total
    }

    #[test]
    fn each_later_swing_starts_when_the_one_before_it_ends() {
        let mut app = app();
        push(&mut app, round_start());
        push(
            &mut app,
            ViewerEvent::FollowUpSwings {
                actor_id: ATTACKER,
                target_id: MOB,
                swings: vec![swing(1, 25), swing(0, 31)],
            },
        );
        advance(&mut app, 0.0);
        let after_start = pushed(&app);
        app.world_mut()
            .resource_mut::<FollowUpSwings>()
            .swing_armed(ATTACKER, 0.5);
        advance(&mut app, 0.4);
        assert_eq!(
            pushed(&app),
            after_start,
            "the first swing is still playing"
        );

        advance(&mut app, 0.2);
        let (index, event) = last_event(&app);
        assert!(app.world().resource::<FollowUpSwings>().is_follow_up(index));
        assert!(matches!(
            event,
            ViewerEvent::ActionStarted {
                actor_id: ATTACKER,
                action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
                target_id: Some(MOB),
                result: Some((0, 1)),
                outcome: Some((0, 1, 0)),
                first_value: Some(25),
                ..
            }
        ));

        advance(&mut app, 1.0);
        assert_eq!(
            pushed(&app),
            index + 1,
            "the third swing waits for the second to arm"
        );
        app.world_mut()
            .resource_mut::<FollowUpSwings>()
            .swing_armed(ATTACKER, 1.9);
        advance(&mut app, 0.4);
        let (index, event) = last_event(&app);
        assert!(app.world().resource::<FollowUpSwings>().is_follow_up(index));
        assert!(matches!(
            event,
            ViewerEvent::ActionStarted {
                result: Some((0, 0)),
                first_value: Some(31),
                ..
            }
        ));
    }

    #[test]
    fn a_new_round_drops_the_rest_of_the_last_one() {
        let mut app = app();
        push(&mut app, round_start());
        push(
            &mut app,
            ViewerEvent::FollowUpSwings {
                actor_id: ATTACKER,
                target_id: MOB,
                swings: vec![swing(1, 25)],
            },
        );
        advance(&mut app, 0.0);
        push(&mut app, round_start());
        advance(&mut app, 0.0);
        app.world_mut()
            .resource_mut::<FollowUpSwings>()
            .swing_armed(ATTACKER, 0.0);
        let before = pushed(&app);
        advance(&mut app, 1.0);
        assert_eq!(pushed(&app), before);
    }

    #[test]
    fn a_swing_that_never_arms_expires() {
        let mut app = app();
        push(
            &mut app,
            ViewerEvent::FollowUpSwings {
                actor_id: ATTACKER,
                target_id: MOB,
                swings: vec![swing(1, 25)],
            },
        );
        advance(&mut app, 0.0);
        advance(&mut app, ARM_TIMEOUT_SECS + 0.1);
        app.world_mut()
            .resource_mut::<FollowUpSwings>()
            .swing_armed(ATTACKER, 0.0);
        let before = pushed(&app);
        advance(&mut app, 0.1);
        assert_eq!(pushed(&app), before);
    }
}
