//! The gains an event script's 0x69/0x6A set over the sound effect groups, under the player's
//! volume settings. Music is not one of them
//! (docs/event-music-research-20261202.md).

use bevy::prelude::*;
use ffxi_event::{
    SOUND_GAIN_UNITY_PERMILLE, SOUND_TYPE_EFFECT, SOUND_TYPE_MASTER, SOUND_TYPE_SYSTEM,
    SOUND_TYPE_ZONE,
};
use kuluu_render_core::snapshot::EventLog;
use kuluu_snapshot::ViewerEvent;

use super::se_mixer;

/// The frame rate the event cues count their ramp times in.
const RAMP_FPS: f32 = 60.0;

/// How long the event's end takes to bring the groups back. The 30 frames are Kuluu's choice:
/// no observation records the reference's event-end ramp. Kuluu restores every group, so a
/// skipped or cancelled event never leaves one low.
const RESTORE_FRAMES: u16 = 30;

/// Which sounds a gain reaches. The reference's channel names are untraced, so Kuluu's
/// assignment is: world one-shots are effects, sounds without an emitter are system, and the
/// zone's placed sounds and ambient bed are zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundGroup {
    Effects,
    System,
    Zone,
}

impl SoundGroup {
    const ALL: [Self; 3] = [Self::Effects, Self::System, Self::Zone];

    fn bit(self) -> u8 {
        match self {
            Self::Effects => SOUND_TYPE_EFFECT,
            Self::System => SOUND_TYPE_SYSTEM,
            Self::Zone => SOUND_TYPE_ZONE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Ramp {
    from: f32,
    to: f32,
    elapsed: f32,
    duration: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Gain {
    current: f32,
    ramp: Option<Ramp>,
}

impl Default for Gain {
    fn default() -> Self {
        Self {
            current: 1.0,
            ramp: None,
        }
    }
}

/// The amplitude factor of a group gain on a sound at full voice volume.
///
/// The reference truncates voice volume times gain to a volume index, and the mixer's volume
/// curve turns that index into the level, so the factor is not the gain itself
/// (docs/event-zone-mute-paired-survey-b64a-w137-20261228.json). A sound that reaches the
/// mixer through [`se_mixer::volume_index`] follows the curve already and takes the plain gain.
fn level_factor(gain: f32) -> f32 {
    let full = f32::from(se_mixer::FULL_INDEX);
    let index = (full * gain).clamp(0.0, full).trunc() as u8;
    se_mixer::index_amplitude(index, se_mixer::CENTRE_PAN)
        / se_mixer::index_amplitude(se_mixer::FULL_INDEX, se_mixer::CENTRE_PAN)
}

/// A running ramp as a reader sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GainRamp {
    pub from: f32,
    pub to: f32,
    pub remaining_secs: f32,
}

/// The event script's gain over each [`SoundGroup`], unity outside an event.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct EventSoundGains {
    gains: [Gain; 3],
}

impl EventSoundGains {
    pub fn gain(&self, group: SoundGroup) -> f32 {
        self.gains[group as usize].current
    }

    /// The linear amplitude factor of `group`'s gain for a full-volume sound whose sink level
    /// is set directly, such as the zone ambient bed.
    pub fn amplitude_factor(&self, group: SoundGroup) -> f32 {
        level_factor(self.gain(group))
    }

    /// The ramp `group` is running, `None` at a steady gain.
    pub fn ramp(&self, group: SoundGroup) -> Option<GainRamp> {
        self.gains[group as usize].ramp.map(|ramp| GainRamp {
            from: ramp.from,
            to: ramp.to,
            remaining_secs: (ramp.duration - ramp.elapsed).max(0.0),
        })
    }

    /// Starts a group's fade. A running fade ends first, at its own target.
    fn set(&mut self, group: SoundGroup, to: f32, frames: u16) {
        let gain = &mut self.gains[group as usize];
        if let Some(ramp) = gain.ramp.take() {
            gain.current = ramp.to;
        }
        if frames == 0 {
            *gain = Gain {
                current: to,
                ramp: None,
            };
            return;
        }
        gain.ramp = Some(Ramp {
            from: gain.current,
            to,
            elapsed: 0.0,
            duration: f32::from(frames) / RAMP_FPS,
        });
    }

    /// Starts one fade for each group bit, then one for every group when the master bit is
    /// set, so a mask with both puts the named group at the target at once.
    fn apply(&mut self, mask: u8, permille: u16, frames: u16) {
        let to = f32::from(permille) / f32::from(SOUND_GAIN_UNITY_PERMILLE);
        for group in SoundGroup::ALL {
            if mask & group.bit() != 0 {
                self.set(group, to, frames);
            }
        }
        if mask & SOUND_TYPE_MASTER != 0 {
            for group in SoundGroup::ALL {
                self.set(group, to, frames);
            }
        }
    }

    fn restore(&mut self) {
        for group in SoundGroup::ALL {
            let gain = self.gains[group as usize];
            let target = gain.ramp.map_or(gain.current, |ramp| ramp.to);
            if target != 1.0 || gain.current != 1.0 {
                self.set(group, 1.0, RESTORE_FRAMES);
            }
        }
    }

    fn ramping(&self) -> bool {
        self.gains.iter().any(|gain| gain.ramp.is_some())
    }

    fn advance(&mut self, seconds: f32) {
        for gain in &mut self.gains {
            let Some(mut ramp) = gain.ramp else {
                continue;
            };
            ramp.elapsed += seconds;
            if ramp.elapsed >= ramp.duration {
                gain.current = ramp.to;
                gain.ramp = None;
            } else {
                gain.current = ramp.from + (ramp.to - ramp.from) * ramp.elapsed / ramp.duration;
                gain.ramp = Some(ramp);
            }
        }
    }
}

/// Applies this frame's event sound volume cues and restores, then steps the ramps. The
/// resource is written only when something changes, so change detection stays meaningful.
pub(super) fn drive_event_sound_gains(
    events: Option<Res<EventLog>>,
    time: Res<Time>,
    mut gains: ResMut<EventSoundGains>,
    mut cursor: Local<u64>,
) {
    // A ramp that starts this frame takes its first step on the next one.
    if gains.ramping() {
        gains.advance(time.delta_secs());
    }
    let Some(events) = events else {
        return;
    };
    for (index, event) in events.recent_with_index() {
        if index < *cursor {
            continue;
        }
        match *event {
            ViewerEvent::EventSoundVolume {
                mask,
                permille,
                fade_frames,
            } => gains.apply(mask, permille, fade_frames),
            ViewerEvent::CutsceneEnded if *gains != EventSoundGains::default() => gains.restore(),
            ViewerEvent::ZoneChanged { to, .. }
                if to != kuluu_snapshot::ZONE_UNKNOWN && *gains != EventSoundGains::default() =>
            {
                *gains = EventSoundGains::default();
            }
            _ => {}
        }
    }
    *cursor = events.pushed_total;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EventLog>()
            .init_resource::<EventSoundGains>()
            .add_systems(Update, drive_event_sound_gains);
        app
    }

    fn push(app: &mut App, event: ViewerEvent) {
        app.world_mut().resource_mut::<EventLog>().push(event);
    }

    fn step(app: &mut App, frames: u16) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(f32::from(frames) / RAMP_FPS));
        app.update();
    }

    fn gains(app: &App) -> [f32; 3] {
        SoundGroup::ALL.map(|group| app.world().resource::<EventSoundGains>().gain(group))
    }

    fn volume(mask: u8, permille: u16, fade_frames: u16) -> ViewerEvent {
        ViewerEvent::EventSoundVolume {
            mask,
            permille,
            fade_frames,
        }
    }

    #[test]
    fn each_mask_bit_reaches_its_group_and_master_reaches_all() {
        for (mask, want) in [
            (SOUND_TYPE_EFFECT, [0.0, 1.0, 1.0]),
            (SOUND_TYPE_SYSTEM, [1.0, 0.0, 1.0]),
            (SOUND_TYPE_ZONE, [1.0, 1.0, 0.0]),
            (SOUND_TYPE_MASTER, [0.0, 0.0, 0.0]),
        ] {
            let mut app = app();
            push(&mut app, volume(mask, 0, 0));
            step(&mut app, 0);
            assert_eq!(gains(&app), want, "mask {mask:#x}");
        }
    }

    #[test]
    fn a_master_bit_with_every_group_bit_steps_at_once() {
        let mut app = app();
        let every_bit = SOUND_TYPE_EFFECT | SOUND_TYPE_SYSTEM | SOUND_TYPE_ZONE | SOUND_TYPE_MASTER;
        push(&mut app, volume(every_bit, 0, 60));
        step(&mut app, 0);
        assert_eq!(gains(&app), [0.0; 3]);
    }

    #[test]
    fn group_bits_alone_and_the_master_bit_alone_ramp() {
        for (mask, want) in [
            (SOUND_TYPE_SYSTEM | SOUND_TYPE_ZONE, [1.0, 0.5, 0.5]),
            (SOUND_TYPE_MASTER, [0.5, 0.5, 0.5]),
        ] {
            let mut app = app();
            push(&mut app, volume(mask, 0, 60));
            step(&mut app, 0);
            step(&mut app, 30);
            for (gain, want) in gains(&app).into_iter().zip(want) {
                assert!(
                    (gain - want).abs() < 0.01,
                    "mask {mask:#x}: {:?}",
                    gains(&app)
                );
            }
            step(&mut app, 31);
            assert_eq!(gains(&app)[2], 0.0, "mask {mask:#x}");
        }
    }

    #[test]
    fn a_second_fade_starts_at_the_first_ones_target() {
        let mut app = app();
        push(&mut app, volume(SOUND_TYPE_ZONE, 0, 60));
        step(&mut app, 0);
        step(&mut app, 30);
        push(&mut app, volume(SOUND_TYPE_ZONE, 500, 60));
        step(&mut app, 0);
        let ramp = app
            .world()
            .resource::<EventSoundGains>()
            .ramp(SoundGroup::Zone)
            .expect("the second fade is running");
        assert_eq!((ramp.from, ramp.to), (0.0, 0.5));
        assert_eq!(gains(&app)[2], 0.0);
    }

    #[test]
    fn a_ramp_reaches_its_level_after_its_frames() {
        let mut app = app();
        push(&mut app, volume(SOUND_TYPE_ZONE, 0, 60));
        step(&mut app, 0);
        step(&mut app, 30);
        assert!((gains(&app)[2] - 0.5).abs() < 0.01, "{:?}", gains(&app));
        let ramp = app
            .world()
            .resource::<EventSoundGains>()
            .ramp(SoundGroup::Zone)
            .expect("half way through the ramp");
        assert_eq!((ramp.from, ramp.to), (1.0, 0.0));
        assert!((ramp.remaining_secs - 0.5).abs() < 0.01, "{ramp:?}");
        step(&mut app, 31);
        assert_eq!(gains(&app)[2], 0.0);
    }

    #[test]
    fn the_events_end_restores_every_group_it_lowered() {
        let mut app = app();
        push(&mut app, volume(SOUND_TYPE_MASTER, 0, 0));
        step(&mut app, 0);
        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 0);
        step(&mut app, RESTORE_FRAMES + 1);
        assert_eq!(gains(&app), [1.0; 3]);
    }

    #[test]
    fn an_event_end_during_a_mute_ramp_still_restores() {
        let mut app = app();
        push(&mut app, volume(SOUND_TYPE_EFFECT, 0, 120));
        step(&mut app, 0);
        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 0);
        step(&mut app, RESTORE_FRAMES + 1);
        assert_eq!(gains(&app), [1.0; 3]);
    }

    #[test]
    fn a_gain_lowers_a_full_volume_sound_along_the_mixer_curve() {
        assert_eq!(level_factor(0.0), 0.0);
        assert_eq!(level_factor(1.0), 1.0);
        for (gain, want_db) in [(0.1f32, -22.9f32), (0.5, -7.0), (0.999, -0.1)] {
            let db = 20.0 * level_factor(gain).log10();
            assert!((db - want_db).abs() < 0.05, "gain {gain}: {db} dB");
        }
    }

    #[test]
    fn a_zone_change_restores_at_once() {
        let mut app = app();
        push(&mut app, volume(SOUND_TYPE_ZONE, 0, 0));
        step(&mut app, 0);
        push(
            &mut app,
            ViewerEvent::ZoneChanged {
                from: Some(1),
                to: 2,
            },
        );
        step(&mut app, 0);
        assert_eq!(gains(&app), [1.0; 3]);
    }
}
