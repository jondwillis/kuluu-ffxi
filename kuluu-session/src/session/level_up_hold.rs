//! The hold before a level-up battle message, or one that shares its wait, is presented.
//!
//! Specification: docs/level-up-presentation-reference-observations-20261207.md. The
//! reference queues battle message 9 and presents it only after a wait. The chat line,
//! the effect routine, and its cues then start together on the leveller. Each message of
//! [`HELD_MESSAGES`] waits by the same rule.
//!
//! The wait follows the message target, not the leveller. After a kill the target is the
//! defeated monster, so its death cuts the wait to one second. After a server command the
//! target is the leveller, who stays alive, so the full wait runs.

use std::collections::HashSet;

use crate::event_bus::EventSender;
use crate::state::AgentEvent;
use std::time::{Duration, Instant};

/// Battle message 9, "<player> attains level N!".
pub(crate) const LEVEL_UP_MESSAGE: u16 = 9;

/// The battle messages whose presentation waits on the target (static reading; only
/// message 9 has been observed live).
pub(crate) const HELD_MESSAGES: [u16; 7] = [1, LEVEL_UP_MESSAGE, 11, 50, 719, 811, 813];

/// The wait for a target that is present when the message arrives: 600 ticks at 60 Hz.
pub(crate) const PRESENT_HOLD: Duration = Duration::from_secs(10);

/// The wait for a target that is not present, or that is defeated: 60 ticks at 60 Hz.
pub(crate) const ABSENT_HOLD: Duration = Duration::from_secs(1);

/// Whether a server status byte cuts the wait: 3 is a K.O. or a defeat, and the reference
/// treats 2 the same.
fn ends_wait(status: u8) -> bool {
    matches!(status, 2 | 3)
}

#[derive(Debug)]
struct Held {
    target_id: u32,
    release_at: Instant,
    /// Only the long wait ends when its target leaves. The one second wait just counts down.
    watch_target: bool,
    events: Vec<AgentEvent>,
}

/// Held presentations waiting for release, in arrival order.
#[derive(Debug, Default)]
pub(crate) struct LevelUpHold {
    held: Vec<Held>,
    /// Entities whose last server status was 2 or 3.
    ended: HashSet<u32>,
}

impl LevelUpHold {
    /// Holds `events`, the chat lines and level-up event of one message aimed at `target_id`.
    pub(crate) fn hold(
        &mut self,
        now: Instant,
        target_id: u32,
        target_present: bool,
        events: Vec<AgentEvent>,
    ) {
        let wait = if target_present && !self.ended.contains(&target_id) {
            PRESENT_HOLD
        } else {
            ABSENT_HOLD
        };
        self.held.push(Held {
            target_id,
            release_at: now + wait,
            watch_target: wait == PRESENT_HOLD,
            events,
        });
    }

    /// Records a server status update for `entity_id`.
    ///
    /// A status of 2 or 3 cuts the remaining wait of each entry aimed at that entity to one
    /// second from `now`. A wait that is already shorter stays.
    pub(crate) fn note_status(&mut self, now: Instant, entity_id: u32, status: u8) {
        if !ends_wait(status) {
            self.ended.remove(&entity_id);
            return;
        }
        self.ended.insert(entity_id);
        for held in self
            .held
            .iter_mut()
            .filter(|held| held.target_id == entity_id)
        {
            held.release_at = held.release_at.min(now + ABSENT_HOLD);
            held.watch_target = false;
        }
    }

    /// Sends every held presentation whose wait is over, or whose target has left during the
    /// long wait.
    ///
    /// `is_present` reports whether an entity id is still present in the zone.
    pub(crate) fn release(
        &mut self,
        now: Instant,
        is_present: impl Fn(u32) -> bool,
        tx: &EventSender,
    ) {
        self.ended.retain(|&id| is_present(id));
        if self.held.is_empty() {
            return;
        }
        let (due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.held)
            .into_iter()
            .partition(|held| {
                now >= held.release_at || (held.watch_target && !is_present(held.target_id))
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
    const KO: u8 = 3;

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
    fn a_target_that_leaves_during_the_short_wait_does_not_release_early() {
        let (tx, mut rx) = EventSender::channel(8);
        let start = Instant::now();
        let mut hold = LevelUpHold::default();
        hold.hold(start, DEFEATED_MOB, true, level_up(LEVELLER));
        hold.note_status(start, DEFEATED_MOB, KO);
        hold.release(start + Duration::from_millis(500), |_| false, &tx);
        assert!(drain(&mut rx).is_empty());
        hold.release(start + ABSENT_HOLD, |_| false, &tx);
        assert_eq!(drain(&mut rx).len(), 1);
    }

    #[test]
    fn a_ko_during_the_hold_cuts_the_wait_to_one_second_from_the_ko() {
        let (tx, mut rx) = EventSender::channel(8);
        let start = Instant::now();
        let ko = start + Duration::from_secs(4);
        let mut hold = LevelUpHold::default();
        hold.hold(start, LEVELLER, true, level_up(LEVELLER));
        hold.note_status(ko, LEVELLER, KO);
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
        hold.note_status(at, LEVELLER + 1, KO);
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
        hold.note_status(first, LEVELLER, KO);
        hold.note_status(first + Duration::from_millis(500), LEVELLER, KO);
        hold.release(first + ABSENT_HOLD, |_| true, &tx);
        assert_eq!(drain(&mut rx).len(), 1);
        hold.hold(start, LEVELLER, true, level_up(LEVELLER));
        hold.note_status(start + Duration::from_millis(9_800), LEVELLER, KO);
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

    const DEFEATED_MOB: u32 = 0x0100_0042;

    #[test]
    fn a_target_defeated_before_the_message_is_held_for_one_second() {
        let (tx, mut rx) = EventSender::channel(8);
        let start = Instant::now();
        let mut hold = LevelUpHold::default();
        hold.note_status(start, DEFEATED_MOB, KO);
        hold.hold(start, DEFEATED_MOB, true, level_up(LEVELLER));
        hold.release(start + Duration::from_millis(999), |_| true, &tx);
        assert!(drain(&mut rx).is_empty());
        hold.release(start + ABSENT_HOLD, |_| true, &tx);
        assert!(matches!(
            drain(&mut rx)[..],
            [AgentEvent::LevelUp {
                player_id: LEVELLER
            }]
        ));
    }

    #[test]
    fn status_two_also_cuts_the_wait() {
        let (tx, mut rx) = EventSender::channel(8);
        let start = Instant::now();
        let mut hold = LevelUpHold::default();
        hold.hold(start, DEFEATED_MOB, true, level_up(LEVELLER));
        hold.note_status(start, DEFEATED_MOB, 2);
        hold.release(start + ABSENT_HOLD, |_| true, &tx);
        assert_eq!(drain(&mut rx).len(), 1);
    }

    #[test]
    fn a_target_that_recovered_gets_the_full_wait_again() {
        let (tx, mut rx) = EventSender::channel(8);
        let start = Instant::now();
        let mut hold = LevelUpHold::default();
        hold.note_status(start, LEVELLER, KO);
        hold.note_status(start, LEVELLER, 0);
        hold.hold(start, LEVELLER, true, level_up(LEVELLER));
        hold.release(start + ABSENT_HOLD, |_| true, &tx);
        assert!(drain(&mut rx).is_empty());
        hold.release(start + PRESENT_HOLD, |_| true, &tx);
        assert_eq!(drain(&mut rx).len(), 1);
    }

    #[test]
    fn a_departed_entity_does_not_keep_its_defeat() {
        let (tx, _rx) = EventSender::channel(8);
        let start = Instant::now();
        let mut hold = LevelUpHold::default();
        hold.note_status(start, DEFEATED_MOB, KO);
        hold.release(start, |_| false, &tx);
        assert!(hold.ended.is_empty());
    }
}
