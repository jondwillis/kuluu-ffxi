//! Text, colour and label rules of the objective HUD, free of Bevy state.

use bevy::color::{Alpha, Color};
use kuluu_snapshot::ObjectiveCountdown;

use crate::hud::style::theme;

/// How the remaining time is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountdownTone {
    /// Zero: grey, the box stays open.
    Expired,
    /// Below the warning threshold: red with a once-a-second pulse.
    Warning,
    Normal,
}

/// The box text: a space, then `m:ss` below an hour and `h:mm:ss` from an
/// hour. Minutes and hours are not zero-padded at the front.
pub fn countdown_text(remaining_secs: u64) -> String {
    let (hours, minutes, seconds) = (
        remaining_secs / 3600,
        remaining_secs / 60 % 60,
        remaining_secs % 60,
    );
    if hours == 0 {
        format!(" {minutes}:{seconds:02}")
    } else {
        format!(" {hours}:{minutes:02}:{seconds:02}")
    }
}

pub fn countdown_tone(remaining_secs: u64, warn_secs: u32) -> CountdownTone {
    if remaining_secs == 0 {
        CountdownTone::Expired
    } else if remaining_secs < u64::from(warn_secs) {
        CountdownTone::Warning
    } else {
        CountdownTone::Normal
    }
}

/// The warning pulse, in reference alpha steps, where [`PULSE_OPAQUE`] and more draw solid
/// (docs/charts/hud-animation-timing.md#time-limit-warning).
const PULSE_START: f32 = 255.0;
const PULSE_END: f32 = 32.0;
const PULSE_OPAQUE: f32 = 128.0;
const PULSE_STEPS_PER_SEC: f32 = 360.0;

/// Opacity of the warning `secs` after the shown second changed. It holds solid, fades to a
/// quarter, then starts again.
fn warning_alpha(secs: f32) -> f32 {
    let fallen = (secs * PULSE_STEPS_PER_SEC).rem_euclid(PULSE_START - PULSE_END);
    ((PULSE_START - fallen) / PULSE_OPAQUE).min(1.0)
}

/// The text colour at `now_unix_ms`. The warning pulse restarts when the
/// shown second changes.
pub fn countdown_color(countdown: &ObjectiveCountdown, now_unix_ms: u64) -> Color {
    let remaining = countdown.remaining_secs(now_unix_ms);
    match countdown_tone(remaining, countdown.warn_secs) {
        CountdownTone::Expired => theme::OBJECTIVE_EXPIRED,
        CountdownTone::Warning => {
            // The shown second covers remaining milliseconds (n - 1000, n].
            let left = (countdown.ends_unix_ms.saturating_sub(now_unix_ms) + 999) % 1000;
            let elapsed = (999 - left) as f32 / 1000.0;
            theme::OBJECTIVE_WARNING.with_alpha(warning_alpha(elapsed))
        }
        CountdownTone::Normal => Color::WHITE,
    }
}

/// The score line: two right-aligned two-character fields, "12 - 7" or " 3 -15".
pub fn score_line(marchland: i32, stronghold: i32) -> String {
    format!("{marchland:>2} -{stronghold:>2}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countdown_text_matches_the_recorded_examples() {
        for (secs, text) in [
            (899, " 14:59"),
            (59, " 0:59"),
            (0, " 0:00"),
            (3600, " 1:00:00"),
            (5025, " 1:23:45"),
        ] {
            assert_eq!(countdown_text(secs), text, "{secs} s");
        }
    }

    #[test]
    fn tone_is_grey_at_zero_and_red_below_the_threshold() {
        assert_eq!(countdown_tone(0, 60), CountdownTone::Expired);
        assert_eq!(countdown_tone(40, 60), CountdownTone::Warning);
        assert_eq!(countdown_tone(60, 60), CountdownTone::Normal);
    }

    #[test]
    fn the_warning_pulse_restarts_each_second() {
        let countdown = ObjectiveCountdown {
            ends_unix_ms: 100_000,
            warn_secs: 60,
        };
        let alpha = |now| countdown_color(&countdown, now).alpha();
        assert_eq!(alpha(60_000), 1.0);
        assert_eq!(alpha(60_350), 1.0, "solid for the first third");
        assert!(alpha(60_480) < 0.7);
        assert!(alpha(60_610) < 0.3);
        assert_eq!(
            alpha(60_640),
            1.0,
            "the fade starts again inside the second"
        );
        assert_eq!(alpha(60_900), 1.0);
        assert_eq!(alpha(61_000), 1.0);
        assert_eq!(countdown_color(&countdown, 100_500).alpha(), 1.0);
    }

    #[test]
    fn score_fields_are_two_characters_wide() {
        assert_eq!(score_line(12, 7), "12 - 7");
        assert_eq!(score_line(3, 15), " 3 -15");
    }
}
