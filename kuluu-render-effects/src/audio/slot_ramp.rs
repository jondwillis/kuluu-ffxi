//! The music-volume ramp of the playing stream (0x5D, 0x5C 0xA0, s2c 0x060). The pinned
//! reference logs the live stream volume in millibels (hundredths of a decibel) and moves it
//! in even steps: song 126 fell from -650 to -10000 over 1.73 s for `fade_frames` 100
//! (Port San d'Oria `!cs 17`). The ramp is linear in decibels, like the music-switch fade.

/// Event-script frames per second; `fade_frames` 100 gives 1.67 s against the 1.73 s observed.
pub const FADE_FRAMES_PER_SEC: f32 = 60.0;

/// The reference volume floor in millibels; a gain of zero logs as this value.
pub const SILENT_MILLIBEL: f32 = -10_000.0;

/// Millibels of an amplitude gain, floored at [`SILENT_MILLIBEL`].
pub fn gain_to_millibel(gain: f32) -> f32 {
    if gain <= 0.0 {
        return SILENT_MILLIBEL;
    }
    (2000.0 * gain.log10()).max(SILENT_MILLIBEL)
}

/// Amplitude gain of a millibel level; the floor is silence.
pub fn millibel_to_gain(millibel: f32) -> f32 {
    if millibel <= SILENT_MILLIBEL {
        return 0.0;
    }
    10f32.powf(millibel / 2000.0)
}

use super::*;

/// A slot's gain. The title track has no wire slot and plays at unity.
pub(super) fn slot_gain(slots: &BgmSlots, slot: u8) -> f32 {
    slots
        .slot_gain
        .get(usize::from(slot))
        .copied()
        .unwrap_or(UNITY_SLOT_GAIN)
}

/// Moves a running volume ramp and applies the playing stream's level. A change of a music
/// volume setting ends the event or server level: the stream returns to the player's volume.
/// A switch fade owns its stream's volume while it runs, so a faded entity is left alone.
pub fn drive_slot_gain_system(
    time: Res<Time>,
    mute: Res<AudioMuteState>,
    mut slots: ResMut<BgmSlots>,
    fades: Query<(), With<AudioFade>>,
    mut sinks: Query<&mut bevy::audio::AudioSink>,
    mut applied: Local<Option<(Entity, f32)>>,
    mut settings: Local<Option<(bool, f32, f32)>>,
) {
    let now = (mute.bgm, mute.master, mute.music);
    if settings.replace(now).is_some_and(|before| before != now) {
        slots.live_gain = UNITY_SLOT_GAIN;
        slots.live_ramp = None;
        *applied = None;
    }
    if let Some(mut ramp) = slots.live_ramp {
        let (gain, done) = ramp.step(time.delta_secs());
        slots.live_gain = gain;
        slots.live_ramp = (!done).then_some(ramp);
        let millibel = gain_to_millibel(gain * mute.bgm_gain()).round() as i32;
        info!(target: "audio::fade", millibel, "live stream volume ramp step");
    }
    let Some(entity) = slots.active_entity.filter(|e| fades.get(*e).is_err()) else {
        *applied = None;
        return;
    };
    let gain = slots.live_gain;
    if *applied == Some((entity, gain)) {
        return;
    }
    if let Ok(mut sink) = sinks.get_mut(entity) {
        sink.set_volume(bevy::audio::Volume::Linear(gain * mute.bgm_gain()));
        *applied = Some((entity, gain));
    }
}

/// Applies a music volume. On [`kuluu_snapshot::MUSIC_LIVE_STREAM_SLOT`] the playing stream
/// ramps over `fade_frames`, or changes at once for none. On a numbered slot it is the volume
/// that slot's next stream starts at.
pub(super) fn apply_music_volume(slots: &mut BgmSlots, slot: u8, volume: u8, fade_frames: u16) {
    let target = (f32::from(volume) / 127.0).clamp(0.0, 1.0);
    if slot == kuluu_snapshot::MUSIC_LIVE_STREAM_SLOT {
        slots.live_ramp = SlotRamp::new(slots.live_gain, target, fade_frames);
        if slots.live_ramp.is_none() {
            slots.live_gain = target;
        }
        return;
    }
    if let Some(gain) = slots.slot_gain.get_mut(usize::from(slot)) {
        *gain = target;
    }
}

/// A volume moving between two levels, linear in millibels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlotRamp {
    from_millibel: f32,
    to_millibel: f32,
    elapsed: f32,
    duration: f32,
}

impl SlotRamp {
    /// A ramp from `from` to `to` (amplitude gains) over `fade_frames`; `None` for no frames.
    pub fn new(from: f32, to: f32, fade_frames: u16) -> Option<Self> {
        if fade_frames == 0 {
            return None;
        }
        Some(Self {
            from_millibel: gain_to_millibel(from),
            to_millibel: gain_to_millibel(to),
            elapsed: 0.0,
            duration: f32::from(fade_frames) / FADE_FRAMES_PER_SEC,
        })
    }

    /// Advances by `dt` seconds. Returns the gain now and whether the ramp reached its end.
    pub fn step(&mut self, dt: f32) -> (f32, bool) {
        self.elapsed = (self.elapsed + dt).min(self.duration);
        let t = self.elapsed / self.duration;
        let millibel = self.from_millibel + (self.to_millibel - self.from_millibel) * t;
        (millibel_to_gain(millibel), self.elapsed >= self.duration)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_core::snapshot::EventLog;

    #[test]
    fn a_hundred_frames_take_about_the_observed_1_73_seconds() {
        let r = SlotRamp::new(1.0, 0.0, 100).unwrap();
        assert!((r.duration - 1.73).abs() < 0.3, "{}", r.duration);
    }

    #[test]
    fn the_ramp_is_linear_in_millibels_down_to_silence() {
        let mut r = SlotRamp::new(10f32.powf(-650.0 / 2000.0), 0.0, 60).unwrap();
        let (g, done) = r.step(0.5);
        assert!(!done);
        let mb = gain_to_millibel(g);
        assert!(
            (mb - (-650.0 + (-10_000.0 + 650.0) * 0.5)).abs() < 1.0,
            "{mb}"
        );
        let (g, done) = r.step(0.5);
        assert!(done);
        assert_eq!(g, 0.0);
    }

    #[test]
    fn a_ramp_back_up_rises_in_millibels() {
        let mut r = SlotRamp::new(0.0, 1.0, 60).unwrap();
        let (g, _) = r.step(0.5);
        assert!((gain_to_millibel(g) - -5000.0).abs() < 1.0);
        assert_eq!(r.step(1.0), (1.0, true));
    }

    #[test]
    fn no_frames_means_no_ramp() {
        assert_eq!(SlotRamp::new(1.0, 0.0, 0), None);
    }

    #[test]
    fn millibel_and_gain_round_trip() {
        for mb in [-4595.0, -643.0, -1.0] {
            assert!((gain_to_millibel(millibel_to_gain(mb)) - mb).abs() < 0.5);
        }
        assert_eq!(gain_to_millibel(0.0), SILENT_MILLIBEL);
    }

    fn live_volume_app(volume: u8, fade_frames: u16) -> App {
        let mut app = App::new();
        app.init_resource::<EventLog>()
            .init_resource::<BgmSlots>()
            .add_systems(Update, drain_music_events_system);
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::MusicVolumeChanged {
                slot: kuluu_snapshot::MUSIC_LIVE_STREAM_SLOT,
                volume,
                fade_frames,
            });
        app.update();
        app
    }

    #[test]
    fn a_live_stream_volume_fades_over_the_given_frames() {
        let app = live_volume_app(32, 120);
        let slots = app.world().resource::<BgmSlots>();
        assert_eq!(slots.slot_gain, [UNITY_SLOT_GAIN; SLOT_COUNT]);
        assert_eq!(slots.live_gain, UNITY_SLOT_GAIN, "no jump at the event");
        let mut ramp = slots.live_ramp.expect("ramp started");
        let (mid, done) = ramp.step(1.0);
        assert!(!done && mid < 1.0 && mid > 32.0 / 127.0);
        let (end, done) = ramp.step(1.0);
        assert!(done);
        assert!((end - 32.0 / 127.0).abs() < 1e-3, "{end}");
    }

    #[test]
    fn a_live_stream_volume_with_no_time_steps_at_once() {
        let app = live_volume_app(0, 0);
        let slots = app.world().resource::<BgmSlots>();
        assert_eq!(slots.live_gain, 0.0);
        assert_eq!(slots.live_ramp, None);
        assert_eq!(slots.slot_gain, [UNITY_SLOT_GAIN; SLOT_COUNT]);
    }

    #[test]
    fn a_zone_in_restores_the_music_level_and_keeps_the_stream() {
        for (to, restored) in [(241, true), (kuluu_snapshot::ZONE_UNKNOWN, false)] {
            let mut app = App::new();
            app.init_resource::<EventLog>()
                .init_resource::<BgmSlots>()
                .add_systems(Update, drain_music_events_system);
            let stream = app.world_mut().spawn_empty().id();
            let ramp = SlotRamp::new(0.0, 0.5, 120);
            {
                let mut slots = app.world_mut().resource_mut::<BgmSlots>();
                slots.tracks[0] = Some(152);
                slots.active = Some((0, 152));
                slots.active_entity = Some(stream);
                slots.live_gain = 0.0;
                slots.live_ramp = ramp;
                slots.slot_gain[0] = 0.0;
            }
            {
                let mut events = app.world_mut().resource_mut::<EventLog>();
                events.push(ViewerEvent::ZoneChanged { from: None, to });
                events.push(ViewerEvent::MusicChanged {
                    slot: 0,
                    track_id: 152,
                });
            }
            app.update();

            let slots = app.world().resource::<BgmSlots>();
            let (gain, in_flight) = if restored {
                (UNITY_SLOT_GAIN, None)
            } else {
                (0.0, ramp)
            };
            assert_eq!(slots.live_gain, gain, "zone {to}");
            assert_eq!(slots.live_ramp, in_flight, "zone {to}");
            assert_eq!(slots.slot_gain[0], gain, "zone {to}");
            assert_eq!(slots.active, Some((0, 152)));
            assert_eq!(slots.active_entity, Some(stream));
        }
    }
}
