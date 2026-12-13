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

/// How long other actors stay undrawn after the world first shows. In the paired GM zone change
/// (kuluu-next-faa5, West Ronfaure gate) the reference NPCs began their fade-in 7.3 to 7.5 s
/// after the first world frame and were solid by 7.9 s. The Streaming minimum
/// (`STREAMING_MIN_SECS` in the zone transition owner) ends the withhold when it comes first.
pub const OTHERS_ARRIVAL_DELAY: Duration = Duration::from_millis(7200);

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

    /// Whether the own character must stay undrawn: during Loading, and during the first
    /// [`SELF_ARRIVAL_DELAY`] of Streaming.
    pub fn withholds_self(&self) -> bool {
        match self.phase {
            ZoneArrivalPhase::Loading => true,
            ZoneArrivalPhase::Streaming => self.streamed < SELF_ARRIVAL_DELAY,
            ZoneArrivalPhase::Ready => false,
        }
    }

    /// Whether other actors must stay undrawn: during Loading, and during the first
    /// [`OTHERS_ARRIVAL_DELAY`] of Streaming.
    pub fn withholds_others(&self) -> bool {
        match self.phase {
            ZoneArrivalPhase::Loading => true,
            ZoneArrivalPhase::Streaming => self.streamed < OTHERS_ARRIVAL_DELAY,
            ZoneArrivalPhase::Ready => false,
        }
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
        state.advance_streaming(OTHERS_ARRIVAL_DELAY);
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
}
