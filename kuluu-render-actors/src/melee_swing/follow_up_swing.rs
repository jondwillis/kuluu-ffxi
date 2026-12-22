//! The swings after the first of one attack round. A dual-wield round, or one with extra attacks,
//! carries several results in one 0x028. The reference plays one swing routine for each result.
//! Each later swing starts on the frame the swing before it ends, and the `atk0` voice routine
//! starts once per round (docs/dual-wield-follow-up-swing-timing-20261217-w76.json).
//!
//! Every swing of a round with more than one result, the first included, runs faster than its
//! authored clock: [`round_swing_speed`]. A swing routine ends [`SWING_END_LEAD_FRAMES`] before
//! its last delay is due (docs/dual-wield-swing-tempo-20261217-w78.json).
//!
//! [`release_follow_up_swings`] pushes each later result into the event log as its own basic-attack
//! `ActionStarted` when the swing before it ends. The melee dispatch and the pose pass then play it
//! as they play the first swing. Only
//! [`kuluu_render_effects::scheduler_runtime::dispatch_melee_action_started`] reads swing ends.

use bevy::prelude::*;
use kuluu_snapshot::{FollowUpSwing, ViewerEvent};
use std::collections::{HashMap, HashSet, VecDeque};

/// How long a queued swing waits for the swing before it to be armed. A swing that the melee
/// dispatch drops (an untracked actor, a model with no swing routine) never reports an end.
const ARM_TIMEOUT_SECS: f32 = 2.0;

/// The delay scale of each swing in a round of two or more swings. Reference routine traces show
/// every stage delay at 0.7 of its authored value and the swing clips at 1/0.7 of their rate, in
/// dual-wield and in double-attack rounds alike. A round of one swing keeps its authored clock.
const MULTI_SWING_DELAY_SCALE: f32 = 0.7;

/// How many routine frames before its last delay is due a swing routine ends, at either speed.
/// The reference ends a one-swing `ati2` (authored delays 98) at frame 88.
pub const SWING_END_LEAD_FRAMES: f32 = 10.0;

/// The routine clock speed of each swing in a round. `multi_swing` is whether the round's 0x028
/// carries more than one swing result.
pub fn round_swing_speed(multi_swing: bool) -> f32 {
    if multi_swing {
        1.0 / MULTI_SWING_DELAY_SCALE
    } else {
        1.0
    }
}

/// Seconds from a swing's start to its end, when the next swing of the round starts.
/// `authored_frames` is the routine's end frame on its authored clock.
pub fn swing_duration_secs(authored_frames: u32, speed: f32) -> f32 {
    (authored_frames as f32 / speed - SWING_END_LEAD_FRAMES).max(0.0)
        / kuluu_render_core::frame_clock::ROUTINE_FPS
}

/// The rest of each attacker's current round, and the log indices of the swings released from it.
#[derive(Resource, Default, Debug)]
pub struct FollowUpSwings {
    rounds: HashMap<u32, Round>,
    /// Swing ends armed before the actor's `FollowUpSwings` arrived. The session sends that
    /// event after the round's `ActionStarted`, and one frame's drain can hold only the first.
    unclaimed_ends: HashMap<u32, UnclaimedEnd>,
    released: HashSet<u64>,
}

#[derive(Debug)]
struct UnclaimedEnd {
    ends_at: f32,
    /// When the release pass first saw this end. It waits [`ARM_TIMEOUT_SECS`] from then.
    seen_at: Option<f32>,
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

    /// Whether the log entry at `event_index`, a basic attack of `actor_id`, swings in a round of
    /// more than one swing. Read after [`release_follow_up_swings`] has seen the entry.
    pub fn in_multi_swing_round(&self, actor_id: u32, event_index: u64) -> bool {
        self.is_follow_up(event_index) || self.rounds.contains_key(&actor_id)
    }

    /// Records when the swing that the melee dispatch armed for `actor_id` ends. With no round
    /// for the actor yet, the end waits for the actor's `FollowUpSwings`.
    pub fn swing_armed(&mut self, actor_id: u32, ends_at: f32) {
        match self.rounds.get_mut(&actor_id) {
            Some(round) => round.previous_ends_at = Some(ends_at),
            None => {
                self.unclaimed_ends.insert(
                    actor_id,
                    UnclaimedEnd {
                        ends_at,
                        seen_at: None,
                    },
                );
            }
        }
    }
}

/// Reads new rounds from the event log, and pushes each later swing whose previous swing has
/// ended. Runs before the pose pass and the melee dispatch, so both see a released swing on
/// the frame it is pushed.
pub fn release_follow_up_swings(
    time: Res<Time>,
    mut events: ResMut<kuluu_render_core::snapshot::EventLog>,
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
                follow_ups.unclaimed_ends.remove(actor_id);
            }
            ViewerEvent::FollowUpSwings {
                actor_id,
                target_id,
                swings,
            } => {
                let previous_ends_at = follow_ups
                    .unclaimed_ends
                    .remove(actor_id)
                    .map(|end| end.ends_at);
                follow_ups.rounds.insert(
                    *actor_id,
                    Round {
                        target_id: *target_id,
                        swings: swings.iter().copied().collect(),
                        previous_ends_at,
                        waiting_since: now,
                    },
                );
            }
            ViewerEvent::ZoneChanged { .. } | ViewerEvent::Disconnected { .. } => {
                follow_ups.rounds.clear();
                follow_ups.unclaimed_ends.clear();
            }
            _ => {}
        }
    }
    let first_kept = events
        .pushed_total
        .saturating_sub(kuluu_render_core::snapshot::EVENT_LOG_CAP as u64);
    follow_ups.released.retain(|index| *index >= first_kept);
    follow_ups.unclaimed_ends.retain(|_, end| {
        let seen_at = *end.seen_at.get_or_insert(now);
        now - seen_at < ARM_TIMEOUT_SECS
    });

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
            first_resolution: None,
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
            first_resolution: None,
        }
    }

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<FollowUpSwings>()
            .add_systems(Update, release_follow_up_swings);
        app
    }

    fn push(app: &mut App, event: ViewerEvent) {
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(event);
    }

    fn advance(app: &mut App, secs: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(secs));
        app.update();
    }

    fn last_event(app: &App) -> (u64, ViewerEvent) {
        let events = app
            .world()
            .resource::<kuluu_render_core::snapshot::EventLog>();
        let (index, event) = events.recent_with_index().last().expect("an event");
        (index, event.clone())
    }

    fn pushed(app: &App) -> u64 {
        app.world()
            .resource::<kuluu_render_core::snapshot::EventLog>()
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
                first_resolution: None,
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
                first_resolution: None,
                ..
            }
        ));
    }

    /// Hume male dagger routines on 30261102_0 against the reference trace end frames
    /// (docs/dual-wield-swing-tempo-20261217-w78.json): dual `ati2` (authored 110) ends at
    /// 68, `bti3` (68) at 38, and a one-swing `ati2` (98) at 88.
    #[test]
    fn a_swing_lasts_its_traced_length_at_the_round_speed() {
        let frames = |authored, multi| {
            swing_duration_secs(authored, round_swing_speed(multi))
                * kuluu_render_core::frame_clock::ROUTINE_FPS
        };
        assert!((frames(110, true) - 67.0).abs() < 0.01);
        assert!((frames(68, true) - 37.6).abs() < 0.01);
        assert!((frames(98, false) - 88.0).abs() < 0.01);
        assert!((round_swing_speed(true) - 1.4286).abs() < 0.001);
        assert_eq!(round_swing_speed(false), 1.0);
    }

    #[test]
    fn every_swing_of_a_round_with_follow_ups_is_multi_swing() {
        let mut app = app();
        push(&mut app, round_start());
        advance(&mut app, 0.0);
        let lone = pushed(&app) - 1;
        assert!(!app
            .world()
            .resource::<FollowUpSwings>()
            .in_multi_swing_round(ATTACKER, lone));

        push(&mut app, round_start());
        let first = pushed(&app) - 1;
        push(
            &mut app,
            ViewerEvent::FollowUpSwings {
                actor_id: ATTACKER,
                target_id: MOB,
                swings: vec![swing(1, 25)],
            },
        );
        advance(&mut app, 0.0);
        assert!(app
            .world()
            .resource::<FollowUpSwings>()
            .in_multi_swing_round(ATTACKER, first));
        app.world_mut()
            .resource_mut::<FollowUpSwings>()
            .swing_armed(ATTACKER, 0.5);
        advance(&mut app, 0.6);
        let (last, _) = last_event(&app);
        let follow_ups = app.world().resource::<FollowUpSwings>();
        assert!(follow_ups.is_follow_up(last));
        assert!(follow_ups.in_multi_swing_round(ATTACKER, last));
    }

    /// The bridge can drain the round's `ActionStarted` in one frame and its `FollowUpSwings`
    /// in the next. The end the melee dispatch armed in between still starts the next swing.
    #[test]
    fn a_swing_armed_before_its_follow_ups_arrive_still_releases_them() {
        let mut app = app();
        push(&mut app, round_start());
        advance(&mut app, 0.0);
        app.world_mut()
            .resource_mut::<FollowUpSwings>()
            .swing_armed(ATTACKER, 0.5);
        push(
            &mut app,
            ViewerEvent::FollowUpSwings {
                actor_id: ATTACKER,
                target_id: MOB,
                swings: vec![swing(1, 25)],
            },
        );
        advance(&mut app, 0.0);
        let after_follow_ups = pushed(&app);
        advance(&mut app, 0.4);
        assert_eq!(
            pushed(&app),
            after_follow_ups,
            "the first swing is still playing"
        );
        advance(&mut app, 0.2);
        let (index, event) = last_event(&app);
        assert!(app.world().resource::<FollowUpSwings>().is_follow_up(index));
        assert!(matches!(
            event,
            ViewerEvent::ActionStarted {
                first_value: Some(25),
                first_resolution: None,
                ..
            }
        ));
    }

    #[test]
    fn an_unclaimed_swing_end_expires() {
        let mut app = app();
        push(&mut app, round_start());
        advance(&mut app, 0.0);
        app.world_mut()
            .resource_mut::<FollowUpSwings>()
            .swing_armed(ATTACKER, 0.5);
        advance(&mut app, 0.0);
        advance(&mut app, ARM_TIMEOUT_SECS + 0.1);
        push(
            &mut app,
            ViewerEvent::FollowUpSwings {
                actor_id: ATTACKER,
                target_id: MOB,
                swings: vec![swing(1, 25)],
            },
        );
        let before = pushed(&app);
        advance(&mut app, 0.1);
        assert_eq!(pushed(&app), before, "the late round waits for its own arm");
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
