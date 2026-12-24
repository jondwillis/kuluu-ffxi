//! The zone-arrival lifecycle state that presenters consume.
//!
//! The zone transition owner publishes [`ZoneArrivalState`]. The black overlay, the top streaming
//! banner, the compass and the actor arrival fade read it. None of them infers the phase from
//! its own timer. Without a publisher the phase stays [`ZoneArrivalPhase::Ready`].

use std::time::Duration;

use bevy::prelude::*;

/// How long the own character stays undrawn after the world first shows. The reference draws
/// the own nameplate first and the own model about 1.3 s (GM zone change,
/// `docs/trial-goldens/zone-arrival-gm-zone-100-implement-3b15-w1-20261212.json`) to 1.4 s
/// (walked zone line, kuluu-next-faa5 notes) after the first world frame.
pub const SELF_ARRIVAL_DELAY: Duration = Duration::from_millis(1350);

/// Where a zone arrival stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ZoneArrivalPhase {
    /// The black overlay covers the world. Arriving actors wait unseen.
    Loading,
    /// The world shows while data still streams in: top banner up, compass hidden, arriving
    /// actors fade in.
    Streaming,
    /// Normal play.
    #[default]
    Ready,
}

/// The phase of the current zone arrival. `generation` grows on each new arrival.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ZoneArrivalState {
    pub generation: u32,
    pub phase: ZoneArrivalPhase,
    /// Time spent in [`ZoneArrivalPhase::Streaming`] by this arrival. The publisher advances it
    /// with [`Self::advance_streaming`]; it is zero in the other phases.
    pub streamed: Duration,
    /// A zone-in event is queued or running and keeps the own character undrawn until it ends.
    event_hold: bool,
    /// Time since the zone-in event released the own character; `None` while held or when the
    /// arrival had no event.
    event_released: Option<Duration>,
    /// The running zone-in event showed the own character, so nothing withholds it again until
    /// the next event or arrival.
    shown_by_event: bool,
    /// That show ended a withholding: the event started before the own character was drawn.
    show_ended_a_withholding: bool,
}

impl ZoneArrivalState {
    /// Moves to `phase`. Entering [`ZoneArrivalPhase::Loading`] from another phase starts a new
    /// arrival and so drops any state of the previous one.
    pub fn publish(&mut self, phase: ZoneArrivalPhase) {
        if phase == self.phase {
            return;
        }
        if phase == ZoneArrivalPhase::Loading {
            self.generation = self.generation.wrapping_add(1);
        }
        self.phase = phase;
        self.streamed = Duration::ZERO;
        if phase == ZoneArrivalPhase::Loading {
            self.event_hold = false;
            self.event_released = None;
            self.shown_by_event = false;
            self.show_ended_a_withholding = false;
        }
    }

    /// Keeps the own character undrawn until the zone-in event ends. The reference draws the
    /// own model only after the Selbina ferry arrival cutscene, as a fade-in about one second
    /// after the cut to the beach
    /// (docs/trial-goldens/ferry-selbina-arrival-timeline-implement-6da8-w20-20261211.json).
    /// Ignored once the arrival is Ready, after the event showed the own character, and once
    /// the own character is drawn: an event that starts later in Streaming must not take it away
    /// (docs/event-self-visibility-and-door-reading-implement-084c-w57-20261224.json).
    pub fn hold_self_for_event(&mut self) {
        if self.phase != ZoneArrivalPhase::Ready && !self.shown_by_event && self.withholds_self() {
            self.event_hold = true;
            self.event_released = None;
        }
    }

    /// The running event showed the own character by name, so it draws at once, with no
    /// [`SELF_ARRIVAL_DELAY`]. The Mog House 2F unlock shows the player before its first shot
    /// (zone 230 event 3535); the Selbina ferry arrival never does (zone 248 event 202).
    pub fn show_self_for_event(&mut self) {
        self.show_ended_a_withholding |= self.withholds_self();
        self.event_hold = false;
        self.event_released = None;
        self.shown_by_event = true;
    }

    /// Forgets an earlier [`Self::show_self_for_event`]: a new event decides again.
    pub fn begin_event(&mut self) {
        self.shown_by_event = false;
        self.show_ended_a_withholding = false;
    }

    /// Whether a running zone-in event may keep the black overlay: it started while the own
    /// character was still withheld.
    pub fn event_keeps_black(&self) -> bool {
        self.withholds_self() || self.show_ended_a_withholding
    }

    /// Ends the event hold. The own character then waits [`SELF_ARRIVAL_DELAY`] and fades in.
    pub fn release_self_event(&mut self) {
        if self.event_hold {
            self.event_hold = false;
            self.event_released = Some(Duration::ZERO);
        }
    }

    /// Adds `delta` to the time since the event released the own character.
    pub fn advance_event_release(&mut self, delta: Duration) {
        if let Some(waited) = self.event_released.as_mut() {
            *waited += delta;
        }
    }

    /// Adds `delta` to the Streaming time. Outside Streaming it does nothing.
    pub fn advance_streaming(&mut self, delta: Duration) {
        if self.is_streaming() {
            self.streamed += delta;
        }
    }

    pub fn is_streaming(&self) -> bool {
        self.phase == ZoneArrivalPhase::Streaming
    }

    pub fn is_loading(&self) -> bool {
        self.phase == ZoneArrivalPhase::Loading
    }

    /// Whether the own character must stay undrawn: during Loading, during the first
    /// [`SELF_ARRIVAL_DELAY`] of Streaming, while a zone-in event holds it, and for
    /// [`SELF_ARRIVAL_DELAY`] after that event. An event that showed the own character ends
    /// all of these.
    pub fn withholds_self(&self) -> bool {
        if self.shown_by_event {
            return false;
        }
        if self.event_hold {
            return true;
        }
        if self
            .event_released
            .is_some_and(|waited| waited < SELF_ARRIVAL_DELAY)
        {
            return true;
        }
        match self.phase {
            ZoneArrivalPhase::Loading => true,
            ZoneArrivalPhase::Streaming => self.streamed < SELF_ARRIVAL_DELAY,
            ZoneArrivalPhase::Ready => false,
        }
    }

    /// Whether other actors must stay undrawn: through Loading and Streaming. The reference
    /// draws zone NPCs when its streaming banner clears (kuluu-next-faa5), so the end of
    /// Streaming releases them. The banner clears on the arrival's conquest reply, which the
    /// server queues behind the zone's NPC packets
    /// (docs/zone-download-bar-end-condition-observations-20261224.md).
    pub fn withholds_others(&self) -> bool {
        self.phase != ZoneArrivalPhase::Ready
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_actors_wait_longer_than_the_own_character() {
        let mut state = ZoneArrivalState::default();
        state.publish(ZoneArrivalPhase::Streaming);
        state.advance_streaming(SELF_ARRIVAL_DELAY);
        assert!(!state.withholds_self());
        assert!(state.withholds_others());
        state.advance_streaming(Duration::from_secs(20));
        assert!(
            state.withholds_others(),
            "only the end of Streaming releases them"
        );
        state.publish(ZoneArrivalPhase::Ready);
        assert!(!state.withholds_others());
        state.publish(ZoneArrivalPhase::Loading);
        assert!(state.withholds_others());
    }

    #[test]
    fn a_new_loading_phase_starts_a_new_generation() {
        let mut state = ZoneArrivalState::default();
        assert_eq!(state.phase, ZoneArrivalPhase::Ready);
        state.publish(ZoneArrivalPhase::Loading);
        assert_eq!(state.generation, 1);
        state.publish(ZoneArrivalPhase::Loading);
        assert_eq!(state.generation, 1);
        state.publish(ZoneArrivalPhase::Streaming);
        // A second zone change during Streaming replaces the arrival.
        state.publish(ZoneArrivalPhase::Loading);
        assert_eq!(state.generation, 2);
        assert!(state.is_loading());
    }

    #[test]
    fn the_self_stays_withheld_until_the_delay_into_streaming() {
        let mut state = ZoneArrivalState::default();
        assert!(!state.withholds_self());
        state.publish(ZoneArrivalPhase::Loading);
        state.advance_streaming(Duration::from_secs(5));
        assert_eq!(
            state.streamed,
            Duration::ZERO,
            "Loading time is not streamed"
        );
        assert!(state.withholds_self());
        state.publish(ZoneArrivalPhase::Streaming);
        assert!(state.withholds_self());
        state.advance_streaming(SELF_ARRIVAL_DELAY - Duration::from_millis(10));
        assert!(state.withholds_self());
        state.advance_streaming(Duration::from_millis(10));
        assert!(!state.withholds_self());
        // A second zone change restarts the wait.
        state.publish(ZoneArrivalPhase::Loading);
        state.publish(ZoneArrivalPhase::Streaming);
        assert_eq!(state.streamed, Duration::ZERO);
        assert!(state.withholds_self());
        state.publish(ZoneArrivalPhase::Ready);
        assert!(!state.withholds_self());
    }

    #[test]
    fn a_zone_in_event_holds_the_self_until_it_ends_and_then_the_delay() {
        let mut state = ZoneArrivalState::default();
        state.publish(ZoneArrivalPhase::Loading);
        state.publish(ZoneArrivalPhase::Streaming);
        state.hold_self_for_event();
        state.advance_streaming(Duration::from_secs(10));
        assert!(
            state.withholds_self(),
            "the streaming delay does not release it"
        );
        state.publish(ZoneArrivalPhase::Ready);
        assert!(state.withholds_self(), "the event is still running");
        state.release_self_event();
        state.advance_event_release(SELF_ARRIVAL_DELAY - Duration::from_millis(10));
        assert!(state.withholds_self());
        state.advance_event_release(Duration::from_millis(10));
        assert!(!state.withholds_self());
    }

    #[test]
    fn an_event_after_the_self_is_drawn_does_not_withhold_it() {
        let mut state = ZoneArrivalState::default();
        state.publish(ZoneArrivalPhase::Loading);
        state.publish(ZoneArrivalPhase::Streaming);
        state.advance_streaming(SELF_ARRIVAL_DELAY);
        state.hold_self_for_event();
        assert!(!state.withholds_self());
        state.release_self_event();
        assert!(!state.withholds_self(), "no event release delay either");
    }

    #[test]
    fn a_show_by_the_event_releases_the_self_at_once_until_the_next_event() {
        let mut state = ZoneArrivalState::default();
        state.publish(ZoneArrivalPhase::Loading);
        state.publish(ZoneArrivalPhase::Streaming);
        state.hold_self_for_event();
        state.show_self_for_event();
        assert!(
            !state.withholds_self(),
            "the streaming delay does not apply"
        );
        state.hold_self_for_event();
        assert!(
            !state.withholds_self(),
            "the same event does not hide again"
        );
        state.release_self_event();
        assert!(!state.withholds_self(), "no delay after the event");
        state.begin_event();
        state.hold_self_for_event();
        assert!(state.withholds_self());
        state.show_self_for_event();
        state.publish(ZoneArrivalPhase::Loading);
        assert!(state.withholds_self(), "a new arrival withholds again");
    }

    #[test]
    fn an_event_hold_does_not_survive_a_new_arrival_or_a_ready_zone() {
        let mut state = ZoneArrivalState::default();
        state.hold_self_for_event();
        assert!(
            !state.withholds_self(),
            "a Ready zone has no arrival to hold"
        );
        state.publish(ZoneArrivalPhase::Loading);
        state.hold_self_for_event();
        state.publish(ZoneArrivalPhase::Ready);
        state.publish(ZoneArrivalPhase::Loading);
        state.publish(ZoneArrivalPhase::Streaming);
        state.advance_streaming(SELF_ARRIVAL_DELAY);
        assert!(!state.withholds_self());
    }
}
