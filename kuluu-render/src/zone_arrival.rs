//! The zone-arrival lifecycle state that presenters consume.
//!
//! The zone transition owner publishes [`ZoneArrivalState`]. The black overlay, the top streaming
//! banner, the compass and the actor arrival fade read it. None of them infers the phase from
//! its own timer. Without a publisher the phase stays [`ZoneArrivalPhase::Ready`].

use bevy::prelude::*;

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
    }

    pub fn is_streaming(&self) -> bool {
        self.phase == ZoneArrivalPhase::Streaming
    }

    pub fn is_loading(&self) -> bool {
        self.phase == ZoneArrivalPhase::Loading
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
