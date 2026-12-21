//! Start gate of positional scheduler and generator sounds.

use super::{sfx_mix, SfxEvent, SfxListeners};

/// Volume index a positional scheduler or generator sound has when it starts, before the
/// Sound Effects Volume setting. The reference starts such a sound only above 0.
///
/// A keep-audible element floors at 1. A 2D or unauthored-range cue has no start gate.
pub fn sfx_start_index(ev: &SfxEvent, listeners: &SfxListeners) -> Option<u8> {
    ev.emitter?;
    ev.range?;
    let index = sfx_mix(ev, listeners, 1.0).index;
    Some(if ev.keep_audible { index.max(1) } else { index })
}

/// Whether a looping sound registered silent may start: its index must rise above 0.
pub fn loop_may_start(index: u8) -> bool {
    index > 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::Vec3;

    #[test]
    fn a_positional_sound_starts_only_above_index_zero() {
        let listeners = SfxListeners {
            player: None,
            camera: None,
        };
        let far = SfxListeners {
            player: Some(Vec3::new(40.0, 0.0, 0.0)),
            ..listeners
        };
        let cue = SfxEvent::at_ranged(5017, Vec3::ZERO, 3.0, 30.0, 1.0);
        // Past far range: index 0, a one-shot is dropped and a loop stays silent.
        assert_eq!(sfx_start_index(&cue, &far), Some(0));
        assert!(!loop_may_start(0));
        let near = SfxListeners {
            player: Some(Vec3::new(10.0, 0.0, 0.0)),
            ..listeners
        };
        let index = sfx_start_index(&cue, &near).unwrap();
        assert!(index > 0 && loop_may_start(index));
        // Keep-audible floors at 1.
        let keep = SfxEvent {
            keep_audible: true,
            ..cue
        };
        assert_eq!(sfx_start_index(&keep, &far), Some(1));
        // A 2D cue has no gate.
        assert_eq!(sfx_start_index(&SfxEvent::new(1), &far), None);
    }
}
