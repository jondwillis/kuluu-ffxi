//! The hold before a level-up battle message is presented.
//!
//! Specification: docs/level-up-presentation-reference-observations-20261207.md. The
//! reference queues battle message 9 and presents it only after a wait. The chat line,
//! the effect routine, and its cues then start together.
//!
//! The reference also drops the wait to 60 ticks when the leveller's state word reaches 2
//! or 3. A paired trial observed state 3, K.O., which matches the entity status. State 2 and
//! the engaged status are not observed, so only K.O. shortens the wait.

use crate::event_bus::EventSender;
use crate::state::AgentEvent;
use std::time::{Duration, Instant};

/// Battle message 9, "<player> attains level N!".
pub(crate) const LEVEL_UP_MESSAGE: u16 = 9;

/// The wait for a leveller that is present when the message arrives: 600 ticks at 60 Hz.
pub(crate) const PRESENT_HOLD: Duration = Duration::from_secs(10);

/// The entity status of a K.O. character.
pub(crate) const STATUS_KO: u8 = 3;

/// The wait for a leveller that is not present: 60 ticks at 60 Hz.
pub(crate) const ABSENT_HOLD: Duration = Duration::from_secs(1);

#[derive(Debug)]
struct Held {
    actor_id: u32,
    release_at: Instant,
    /// Only a leveller present on arrival ends the wait when it leaves.
    watch_actor: bool,
    events: Vec<AgentEvent>,
}

/// Level-up presentations waiting for release, in arrival order.
#[derive(Debug, Default)]
pub(crate) struct LevelUpHold {
    held: Vec<Held>,
}

impl LevelUpHold {
    /// Holds `events`, the chat lines and level-up event of one message from `actor_id`.
    pub(crate) fn hold(
        &mut self,
        now: Instant,
        actor_id: u32,
        actor_present: bool,
        events: Vec<AgentEvent>,
    ) {
        let wait = if actor_present {
            PRESENT_HOLD
        } else {
            ABSENT_HOLD
        };
        self.held.push(Held {
            actor_id,
            release_at: now + wait,
            watch_actor: actor_present,
            events,
        });
    }

    /// Records a status update for `actor_id`.
    ///
    /// A K.O. cuts the remaining wait of each entry for that leveller to one second from `now`.
    /// A wait that is already shorter stays.
    pub(crate) fn note_status(&mut self, now: Instant, actor_id: u32, status: u8) {
        if status != STATUS_KO {
            return;
        }
        for held in self
            .held
            .iter_mut()
            .filter(|held| held.actor_id == actor_id)
        {
            held.release_at = held.release_at.min(now + ABSENT_HOLD);
        }
    }

    /// Sends every held presentation whose wait is over or whose leveller has left.
    ///
    /// `is_present` reports whether an entity id is still present in the zone.
    pub(crate) fn release(
        &mut self,
        now: Instant,
        is_present: impl Fn(u32) -> bool,
        tx: &EventSender,
    ) {
        if self.held.is_empty() {
            return;
        }
        let (due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.held)
            .into_iter()
            .partition(|held| {
                now >= held.release_at || (held.watch_actor && !is_present(held.actor_id))
            });
        self.held = waiting;
        for event in due.into_iter().flat_map(|held| held.events) {
            let _ = tx.send(event);
        }
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.held.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVELLER: u32 = 0x0100_0011;

    fn level_up(player_id: u32) -> Vec<AgentEvent> {
        vec![AgentEvent::LevelUp { player_id }]
    }

    fn drain(rx: &mut tokio::sync::broadcast::Receiver<AgentEvent>) -> Vec<AgentEvent> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    #[test]
    fn a_present_leveller_is_held_for_ten_seconds() {
        let (tx, mut rx) = EventSender::channel(8);
        let start = Instant::now();
        let mut hold = LevelUpHold::default();
        hold.hold(start, LEVELLER, true, level_up(LEVELLER));
        hold.release(start + Duration::from_millis(9_999), |_| true, &tx);
        assert!(drain(&mut rx).is_empty());
        hold.release(start + PRESENT_HOLD, |_| true, &tx);
        assert!(matches!(
            drain(&mut rx)[..],
            [AgentEvent::LevelUp {
                player_id: LEVELLER
            }]
        ));
        assert!(hold.is_empty());
        hold.release(start + PRESENT_HOLD * 2, |_| true, &tx);
        assert!(drain(&mut rx).is_empty(), "a release sends once");
    }

    #[test]
    fn an_absent_leveller_is_held_for_one_second() {
        let (tx, mut rx) = EventSender::channel(8);
        let start = Instant::now();
        let mut hold = LevelUpHold::default();
        hold.hold(start, LEVELLER, false, level_up(LEVELLER));
        hold.release(start + Duration::from_millis(999), |_| false, &tx);
        assert!(drain(&mut rx).is_empty());
        hold.release(start + ABSENT_HOLD, |_| false, &tx);
        assert_eq!(drain(&mut rx).len(), 1);
    }

    #[test]
    fn a_leveller_that_leaves_releases_at_once() {
        let (tx, mut rx) = EventSender::channel(8);
        let start = Instant::now();
        let mut hold = LevelUpHold::default();
        hold.hold(start, LEVELLER, true, level_up(LEVELLER));
        hold.release(start + Duration::from_millis(100), |_| true, &tx);
        assert!(drain(&mut rx).is_empty());
        hold.release(start + Duration::from_millis(200), |_| false, &tx);
        assert_eq!(drain(&mut rx).len(), 1);
    }

    #[test]
    fn a_ko_during_the_hold_cuts_the_wait_to_one_second_from_the_ko() {
        let (tx, mut rx) = EventSender::channel(8);
        let start = Instant::now();
        let ko = start + Duration::from_secs(4);
        let mut hold = LevelUpHold::default();
        hold.hold(start, LEVELLER, true, level_up(LEVELLER));
        hold.note_status(ko, LEVELLER, STATUS_KO);
        hold.release(ko + Duration::from_millis(999), |_| true, &tx);
        assert!(drain(&mut rx).is_empty());
        hold.release(ko + ABSENT_HOLD, |_| true, &tx);
        assert_eq!(drain(&mut rx).len(), 1);
    }

    #[test]
    fn other_statuses_and_other_actors_do_not_shorten_the_wait() {
        let (tx, mut rx) = EventSender::channel(8);
        let start = Instant::now();
        let mut hold = LevelUpHold::default();
        hold.hold(start, LEVELLER, true, level_up(LEVELLER));
        let at = start + Duration::from_secs(1);
        hold.note_status(at, LEVELLER, 0);
        hold.note_status(at, LEVELLER, 1);
        hold.note_status(at, LEVELLER + 1, STATUS_KO);
        hold.release(at + ABSENT_HOLD, |_| true, &tx);
        assert!(drain(&mut rx).is_empty());
        hold.release(start + PRESENT_HOLD, |_| true, &tx);
        assert_eq!(drain(&mut rx).len(), 1);
    }

    #[test]
    fn a_ko_late_in_the_hold_or_repeated_never_lengthens_the_wait() {
        let (tx, mut rx) = EventSender::channel(8);
        let start = Instant::now();
        let mut hold = LevelUpHold::default();
        hold.hold(start, LEVELLER, true, level_up(LEVELLER));
        let first = start + Duration::from_secs(2);
        hold.note_status(first, LEVELLER, STATUS_KO);
        hold.note_status(first + Duration::from_millis(500), LEVELLER, STATUS_KO);
        hold.release(first + ABSENT_HOLD, |_| true, &tx);
        assert_eq!(drain(&mut rx).len(), 1);
        hold.hold(start, LEVELLER, true, level_up(LEVELLER));
        hold.note_status(start + Duration::from_millis(9_800), LEVELLER, STATUS_KO);
        hold.release(start + PRESENT_HOLD, |_| true, &tx);
        assert_eq!(drain(&mut rx).len(), 1);
    }

    #[test]
    fn entries_wait_on_their_own_and_keep_their_event_order() {
        let (tx, mut rx) = EventSender::channel(8);
        let start = Instant::now();
        let other = LEVELLER + 1;
        let mut hold = LevelUpHold::default();
        hold.hold(start, LEVELLER, true, level_up(LEVELLER));
        hold.hold(
            start + Duration::from_millis(50),
            other,
            false,
            vec![
                AgentEvent::LevelUp { player_id: other },
                AgentEvent::LevelUp { player_id: 7 },
            ],
        );
        hold.release(start + Duration::from_secs(2), |_| true, &tx);
        let ids: Vec<_> = drain(&mut rx)
            .into_iter()
            .map(|event| match event {
                AgentEvent::LevelUp { player_id } => player_id,
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(ids, [other, 7]);
        hold.release(start + PRESENT_HOLD, |_| true, &tx);
        assert_eq!(drain(&mut rx).len(), 1);
    }
}
