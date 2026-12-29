use bevy::platform::time::Instant;
use web_time::{SystemTime, UNIX_EPOCH};

use bevy::prelude::*;
use kuluu_snapshot::ViewerEvent;

pub use ffxi_vocab::vana_time::VANA_EPOCH_UNIX as EARTH_EPOCH_UNIX;

pub const EARTH_SECS_PER_VANA_HOUR: u64 = 144;

pub const EARTH_SECS_PER_VANA_DAY: u64 = EARTH_SECS_PER_VANA_HOUR * 24;

// vendor/server/src/common/vanadiel_clock.h vanadiel_clock week_ratio — week = 8 Vana days,
// month = 30, year = 360; vendor/server/src/common/vana_time.h get_month —
// get_year counts years since 886.
pub const VANA_DAYS_PER_WEEK: u64 = 8;
pub const VANA_DAYS_PER_MONTH: u64 = 30;
pub const VANA_DAYS_PER_YEAR: u64 = 360;
pub const VANA_BASE_YEAR: u64 = 886;

/// Vana'diel days in one full moon cycle, and the day offset of the cycle.
pub const MOON_CYCLE_VANA_DAYS: u64 = 84;
pub const MOON_PHASE_OFFSET: u64 =
    (VANA_BASE_YEAR * VANA_DAYS_PER_YEAR + 26) % MOON_CYCLE_VANA_DAYS;

/// The names the reference prints in the Current Time and `/clock` moon line,
/// each with the first cycle day it covers. Day 0 is the full moon, whose name
/// also covers the days before the first entry. The four quarters last 7 days
/// and the phases between them 14
/// (docs/moon-phase-names-reference-implement-3417-w20-20261223.json).
const MOON_PHASES: [(u64, &str); 8] = [
    (3, "Waning Gibbous"),
    (17, "Last Quarter Moon"),
    (24, "Waning Crescent"),
    (38, "New Moon"),
    (45, "Waxing Crescent"),
    (59, "First Quarter Moon"),
    (66, "Waxing Gibbous"),
    (80, FULL_MOON),
];
const FULL_MOON: &str = "Full Moon";

/// The moon phase name and illumination percent at an Earth Unix time, as the
/// reference Current Time and `/clock` lines print them.
pub fn moon_phase_label(earth_unix_secs: u64) -> (&'static str, u32) {
    let earth_since = earth_unix_secs.saturating_sub(EARTH_EPOCH_UNIX);
    let total_vana_days = earth_since.saturating_mul(25) / 86_400;
    let daysmod = (total_vana_days + MOON_PHASE_OFFSET) % MOON_CYCLE_VANA_DAYS;
    let illumination = if daysmod < 42 {
        1.0 - daysmod as f32 / 42.0
    } else {
        (daysmod as f32 - 42.0) / 42.0
    };
    (
        moon_phase_name(daysmod),
        (illumination * 100.0).round() as u32,
    )
}

/// The phase name on day `cycle_day` of the moon cycle, counted from full moon.
pub fn moon_phase_name(cycle_day: u64) -> &'static str {
    MOON_PHASES
        .iter()
        .rev()
        .find(|(first_day, _)| cycle_day >= *first_day)
        .map_or(FULL_MOON, |(_, name)| *name)
}

/// Host wall clock for the Earth time line. The default reads the system
/// clock; tests and headless runs pin one reading.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HostClock(Option<u64>);

impl HostClock {
    pub const fn pinned(unix_secs: u64) -> Self {
        Self(Some(unix_secs))
    }

    pub fn earth_unix_secs(&self) -> u64 {
        self.0.unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(EARTH_EPOCH_UNIX)
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VanaWeekday {
    Firesday,
    Earthsday,
    Watersday,
    Windsday,
    Iceday,
    Lightningday,
    Lightsday,
    Darksday,
}

impl VanaWeekday {
    const ORDER: [VanaWeekday; 8] = [
        Self::Firesday,
        Self::Earthsday,
        Self::Watersday,
        Self::Windsday,
        Self::Iceday,
        Self::Lightningday,
        Self::Lightsday,
        Self::Darksday,
    ];

    pub fn from_vana_day(total_vana_days: u64) -> Self {
        Self::ORDER[(total_vana_days % VANA_DAYS_PER_WEEK) as usize]
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Firesday => "Firesday",
            Self::Earthsday => "Earthsday",
            Self::Watersday => "Watersday",
            Self::Windsday => "Windsday",
            Self::Iceday => "Iceday",
            Self::Lightningday => "Lightningday",
            Self::Lightsday => "Lightsday",
            Self::Darksday => "Darksday",
        }
    }

    // Index of this day's element in the canonical FFXI element order
    // Fire, Ice, Wind, Earth, Lightning, Water, Light, Dark (ffxi-proto
    // decode.rs def_elem). The day-of-week orb sprite is
    // DAY_ORB_BASE_INDEX + this (research/xim/src/jsMain/kotlin/xim/poc/ui/Compass.kt drawClock dayOfWeekIndex).
    pub fn element_index(self) -> usize {
        match self {
            Self::Firesday => 0,
            Self::Iceday => 1,
            Self::Windsday => 2,
            Self::Earthsday => 3,
            Self::Lightningday => 4,
            Self::Watersday => 5,
            Self::Lightsday => 6,
            Self::Darksday => 7,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VanaDate {
    pub year: u64,
    pub month: u64,
    pub day: u64,
    pub weekday: VanaWeekday,
}

impl VanaDate {
    // vendor/server/src/common/vana_time.h get_hour calendar getters over the
    // vendor/server/src/common/vanadiel_clock.h vanadiel_clock millisecond_ratio ratios. LSB's
    // get_monthday/get_month ceil partial days/months (vana_time.h,126),
    // which transiently report the prior day/month during the exact boundary
    // second; floor+1 agrees at every other instant.
    pub fn from_earth_unix(earth_unix_secs: u64) -> Self {
        let total_days = earth_unix_secs.saturating_sub(EARTH_EPOCH_UNIX) / EARTH_SECS_PER_VANA_DAY;
        Self {
            year: VANA_BASE_YEAR + total_days / VANA_DAYS_PER_YEAR,
            month: (total_days % VANA_DAYS_PER_YEAR) / VANA_DAYS_PER_MONTH + 1,
            day: total_days % VANA_DAYS_PER_MONTH + 1,
            weekday: VanaWeekday::from_vana_day(total_days),
        }
    }
}

pub fn vana_minutes_since_epoch(earth_unix_secs: u64) -> u64 {
    let earth_since_vana = earth_unix_secs.saturating_sub(EARTH_EPOCH_UNIX);

    earth_since_vana.saturating_mul(25) / 60
}

const VANA_SECS_PER_EARTH_SEC: f64 = 25.0;
const VANA_SECS_PER_DAY: f64 = 86_400.0;
/// An Earth Unix time carries a few millionths of a Vana'diel second of `f64` rounding, which
/// must not floor a whole Vana'diel second down to the one before it.
const VANA_SECOND_ROUNDING: f64 = 1e-4;

/// The fraction of the Vana'diel day that time-of-day keyframe tracks are sampled at, in
/// [0, 1): whole Vana'diel seconds into the day / 86400
/// (docs/environment-audit-day-fraction-units-implement-5f9d-w60-20261228.json).
pub fn full_day_fraction(earth_unix_secs: f64) -> f32 {
    let vana_secs = (earth_unix_secs - EARTH_EPOCH_UNIX as f64).max(0.0) * VANA_SECS_PER_EARTH_SEC;
    let into_day = (vana_secs + VANA_SECOND_ROUNDING).floor() % VANA_SECS_PER_DAY;
    (into_day / VANA_SECS_PER_DAY) as f32
}

// research/XIClient/src/XIClient/source/World/XiDateTime.cpp XiDateTime::ConvertEarthSecondsToVanaHour
// ConvertEarthSecondsToVanaHour — `(seconds % EARTH_SECONDS_PER_GAME_DAY) /
// EARTH_SECONDS_PER_GAME_HOUR`, which is this same floor division.
pub fn vana_hour(earth_unix_secs: u64) -> u64 {
    (vana_minutes_since_epoch(earth_unix_secs) / 60) % 24
}

pub fn format_vana_time(earth_unix_secs: u64) -> String {
    let v_minute = vana_minutes_since_epoch(earth_unix_secs) % 60;
    let v_hour = vana_hour(earth_unix_secs);
    format!("{v_hour}:{v_minute:02}")
}

// Who last froze the clock. Stored and cleared together with `frozen_at_earth_unix`
// inside this module only, so a consumer that must attribute a hold (the debug menu's
// forced-time row) can derive from the clock itself instead of tracking it alongside.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClockHoldOrigin {
    /// An authored `ClockHold` cue through the cutscene drain
    /// (research/XiEvents/OpCodes/0x0077.md SetHour/SetMinute, 0x00A9.md).
    Cutscene,
    /// The animation test room's held lamp-scene hour.
    AnimationRoom,
    TitleScene,
    /// Debug menu row pinning the clock for lighting checks (hud "Force_18:00").
    DebugRow,
}

#[derive(Resource, Default, Debug, Clone, Copy)]
pub struct VanaClock {
    anchor_earth_unix: Option<u64>,

    anchor_instant: Option<Instant>,
    /// Fixed instant every reader sees while the game clock is held; cleared by [`Self::thaw`].
    frozen_at_earth_unix: Option<f64>,
    hold_origin: Option<ClockHoldOrigin>,
    title_at_earth_unix: Option<f64>,
}

impl VanaClock {
    pub fn is_synced(&self) -> bool {
        self.anchor_earth_unix.is_some()
    }

    pub fn is_frozen(&self) -> bool {
        self.title_at_earth_unix.is_some() || self.frozen_at_earth_unix.is_some()
    }

    /// Who holds the clock while [`Self::is_frozen`].
    pub fn hold_origin(&self) -> Option<ClockHoldOrigin> {
        self.title_at_earth_unix
            .map(|_| ClockHoldOrigin::TitleScene)
            .or(self.hold_origin)
    }

    /// The held Vana'diel time of day as `(hour, minute, ticks)` while [`Self::is_frozen`].
    /// `ticks` counts 1/60 Vana-second since midnight, the unit of the title scene clock
    /// ([`Self::set_title_time`]). `None` while the clock runs.
    pub fn held_time_of_day(&self) -> Option<(u32, u32, u64)> {
        let held = self.title_at_earth_unix.or(self.frozen_at_earth_unix)?;
        let into_day = (held - EARTH_EPOCH_UNIX as f64).rem_euclid(EARTH_SECS_PER_VANA_DAY as f64);
        let ticks = (into_day * 1500.0).round() as u64;
        let minutes = (into_day * 25.0 / 60.0) as u32;
        Some((minutes / 60 % 24, minutes % 60, ticks))
    }

    /// The derived state of the debug menu's forced-time row: on exactly while
    /// a debug-row hold is current, so any event that replaces or releases the
    /// hold turns the row off without a parallel flag.
    pub fn debug_hold_active(&self) -> bool {
        matches!(self.hold_origin(), Some(ClockHoldOrigin::DebugRow))
    }

    /// Hold every reader at the current instant until [`Self::thaw`].
    pub fn freeze(&mut self, origin: ClockHoldOrigin) {
        let now = self.earth_unix_now();
        self.freeze_at_earth_unix(now, origin);
    }

    /// Hold every reader at Vana'diel hour `hour`, minute `minute`, on the day
    /// they are in now (research/XiEvents/OpCodes/0x0077.md SetHour/SetMinute).
    pub fn freeze_at_hour_minute(&mut self, hour: u32, minute: u32, origin: ClockHoldOrigin) {
        let since_epoch = (self.earth_unix_now() - EARTH_EPOCH_UNIX as f64).max(0.0);
        let day_index = (since_epoch / EARTH_SECS_PER_VANA_DAY as f64).floor();
        self.freeze_at_earth_unix(
            EARTH_EPOCH_UNIX as f64
                + day_index * EARTH_SECS_PER_VANA_DAY as f64
                + hour.rem_euclid(24) as f64 * EARTH_SECS_PER_VANA_HOUR as f64
                + minute as f64 * EARTH_SECS_PER_VANA_HOUR as f64 / 60.0,
            origin,
        );
    }

    /// Applies the title scene's 1/60 Vana-second clock without changing the calendar day.
    pub fn set_title_time(&mut self, ticks: f64) {
        let now = self.earth_unix_now() - EARTH_EPOCH_UNIX as f64;
        let day_seconds = EARTH_SECS_PER_VANA_DAY as f64;
        let day_start = now - now.rem_euclid(day_seconds);
        let offset = (ticks / 1500.0).rem_euclid(day_seconds);
        self.title_at_earth_unix = Some(EARTH_EPOCH_UNIX as f64 + day_start + offset);
    }

    pub fn clear_title_time(&mut self) {
        self.title_at_earth_unix = None;
    }

    /// Hold every reader at Vana'diel day `day_from_epoch` (0-based from the
    /// calendar epoch) at hour `hour`, minute `minute`
    /// (research/XiEvents/OpCodes/0x00A9.md).
    pub fn freeze_at_day_hour_minute(
        &mut self,
        day_from_epoch: u32,
        hour: u32,
        minute: u32,
        origin: ClockHoldOrigin,
    ) {
        self.freeze_at_earth_unix(
            EARTH_EPOCH_UNIX as f64
                + day_from_epoch as f64 * EARTH_SECS_PER_VANA_DAY as f64
                + hour.rem_euclid(24) as f64 * EARTH_SECS_PER_VANA_HOUR as f64
                + minute as f64 * EARTH_SECS_PER_VANA_HOUR as f64 / 60.0,
            origin,
        );
    }

    fn freeze_at_earth_unix(&mut self, earth_unix: f64, origin: ClockHoldOrigin) {
        self.frozen_at_earth_unix = Some(earth_unix);
        self.hold_origin = Some(origin);
    }

    /// Release the hold so readers resume from the live clock (research/XiEvents/OpCodes/0x0078.md EnableGameTimer).
    pub fn thaw(&mut self) {
        self.frozen_at_earth_unix = None;
        self.hold_origin = None;
    }

    pub fn earth_unix_now(&self) -> f64 {
        if let Some(frozen) = self.title_at_earth_unix.or(self.frozen_at_earth_unix) {
            return frozen;
        }
        self.live_earth_unix_now()
    }

    /// The server clock with every hold ignored: the zone-in anchor plus the
    /// time since, or the system clock before the first anchor.
    pub fn live_earth_unix_now(&self) -> f64 {
        if let (Some(anchor), Some(instant)) = (self.anchor_earth_unix, self.anchor_instant) {
            anchor as f64 + instant.elapsed().as_secs_f64()
        } else {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs_f64())
                .unwrap_or(EARTH_EPOCH_UNIX as f64)
        }
    }

    pub fn earth_unix_secs_now(&self) -> u64 {
        self.earth_unix_now() as u64
    }

    /// When the last login set the server clock.
    pub fn synced_at(&self) -> Option<Instant> {
        self.anchor_instant
    }

    fn anchor(&mut self, game_time: u32) {
        self.anchor_earth_unix = Some(EARTH_EPOCH_UNIX + game_time as u64);
        self.anchor_instant = Some(Instant::now());
    }

    /// Hold every reader at one fixed Earth Unix second (headless renders and tests).
    pub fn frozen_at_unix(earth_unix_secs: u64, origin: ClockHoldOrigin) -> Self {
        let mut clock = Self::default();
        clock.freeze_at_earth_unix(earth_unix_secs as f64, origin);
        clock
    }

    // Pin the clock to a fixed Vana'diel hour (headless renders / tests).
    // `vana_sky_from_unix` maps game_time seconds at 25x: hour = game_time * 25 / 3600,
    // so one Vana hour is 144 anchor seconds.
    pub fn anchored_at_hour(hour: f32) -> Self {
        let game_time = (hour.rem_euclid(24.0) * 144.0) as u32;
        let mut clock = Self::default();
        clock.anchor(game_time);
        clock
    }
}

pub fn ingest_vana_time(
    events: Res<crate::snapshot::EventLog>,
    mut clock: ResMut<VanaClock>,
    mut next: Local<u64>,
) {
    for (i, ev) in events.recent_with_index() {
        if i < *next {
            continue;
        }
        if let ViewerEvent::VanaTimeSynced { game_time } = ev {
            clock.anchor(*game_time);
        }
    }
    *next = events.pushed_total;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The event log is a capped ring, so a sync that arrives after it has filled must still
    /// re-anchor the clock: every in-place re-zone carries one.
    #[test]
    fn a_sync_after_the_event_ring_fills_still_anchors() {
        let mut app = App::new();
        app.init_resource::<crate::snapshot::EventLog>()
            .init_resource::<VanaClock>()
            .add_systems(Update, ingest_vana_time);
        let push = |app: &mut App, ev: ViewerEvent| {
            app.world_mut()
                .resource_mut::<crate::snapshot::EventLog>()
                .push(ev)
        };
        for _ in 0..crate::snapshot::EVENT_LOG_CAP {
            push(&mut app, ViewerEvent::Reconnected { downtime_ms: 0 });
        }
        push(&mut app, ViewerEvent::VanaTimeSynced { game_time: 100 });
        app.update();
        push(&mut app, ViewerEvent::VanaTimeSynced { game_time: 5000 });
        app.update();

        let now = app.world().resource::<VanaClock>().earth_unix_now();
        let expected = (EARTH_EPOCH_UNIX + 5000) as f64;
        assert!((expected..expected + 1.0).contains(&now), "{now}");
    }

    #[test]
    fn unsynced_clock_falls_back_to_system_time() {
        let clock = VanaClock::default();
        assert!(!clock.is_synced());

        assert!(clock.earth_unix_now() > EARTH_EPOCH_UNIX as f64);
    }

    #[test]
    fn synced_clock_uses_server_anchor() {
        let mut clock = VanaClock::default();
        clock.anchor(12345);
        assert!(clock.is_synced());
        let expected = (EARTH_EPOCH_UNIX + 12345) as f64;

        let now = clock.earth_unix_now();
        assert!(now >= expected);
        assert!(now < expected + 1.0);
    }

    #[test]
    fn vana_epoch_renders_as_midnight() {
        assert_eq!(format_vana_time(EARTH_EPOCH_UNIX), "0:00");
    }

    #[test]
    fn one_vana_hour_after_epoch_is_1_00() {
        assert_eq!(
            format_vana_time(EARTH_EPOCH_UNIX + EARTH_SECS_PER_VANA_HOUR),
            "1:00"
        );
    }

    #[test]
    fn afternoon_hour_has_no_leading_zero_minute_does() {
        let five_vana_minutes = 5 * EARTH_SECS_PER_VANA_HOUR / 60;
        assert_eq!(
            format_vana_time(EARTH_EPOCH_UNIX + 13 * EARTH_SECS_PER_VANA_HOUR + five_vana_minutes),
            "13:05"
        );
    }

    #[test]
    fn hour_wraps_at_a_full_day() {
        assert_eq!(
            format_vana_time(EARTH_EPOCH_UNIX + EARTH_SECS_PER_VANA_DAY),
            "0:00"
        );
    }

    #[test]
    fn earth_time_before_vana_epoch_clamps_to_midnight() {
        assert_eq!(format_vana_time(0), "0:00");
    }

    #[test]
    fn full_day_fraction_spans_the_vana_day() {
        let at = |earth_secs: u64| full_day_fraction((EARTH_EPOCH_UNIX + earth_secs) as f64);
        assert_eq!(at(0), 0.0);
        // 12 Vana hours after epoch == midday == 0.5.
        assert_eq!(at(12 * EARTH_SECS_PER_VANA_HOUR), 0.5);
        // A full day later wraps back to 0.0.
        assert_eq!(at(EARTH_SECS_PER_VANA_DAY), 0.0);
        // Always strictly below 1.0.
        assert!(at(EARTH_SECS_PER_VANA_DAY - 1) < 1.0);
    }

    #[test]
    fn full_day_fraction_steps_in_whole_vana_seconds() {
        const DAY_SECS: f32 = 86_400.0;
        let at = |earth_secs: f64| full_day_fraction(EARTH_EPOCH_UNIX as f64 + earth_secs);
        assert_eq!(at(1.0), 25.0 / DAY_SECS);
        let noon_and_30 = (12 * 3600 + 30) as f64;
        assert_eq!(
            at(noon_and_30 / VANA_SECS_PER_EARTH_SEC),
            noon_and_30 as f32 / DAY_SECS
        );
        assert_eq!(at(1.02), at(1.0), "a part of a Vana second does not step");
    }

    #[test]
    fn vana_hour_matches_the_retail_floor_division() {
        // research/XIClient/src/XIClient/source/World/XiDateTime.cpp XiDateTime::ConvertEarthSecondsToVanaHour.
        for game_time in [0u64, 143, 144, 3455, 3456, 100_000, 1_234_567] {
            let retail = (game_time % EARTH_SECS_PER_VANA_DAY) / EARTH_SECS_PER_VANA_HOUR;
            assert_eq!(
                vana_hour(EARTH_EPOCH_UNIX + game_time),
                retail,
                "game_time {game_time}"
            );
        }
    }

    #[test]
    fn vana_minutes_since_epoch_matches_formatter() {
        assert_eq!(vana_minutes_since_epoch(EARTH_EPOCH_UNIX), 0);
        assert_eq!(
            vana_minutes_since_epoch(EARTH_EPOCH_UNIX + EARTH_SECS_PER_VANA_HOUR),
            60
        );

        assert_eq!(
            vana_minutes_since_epoch(EARTH_EPOCH_UNIX + EARTH_SECS_PER_VANA_DAY),
            1440
        );

        assert_eq!(vana_minutes_since_epoch(0), 0);
    }

    #[test]
    fn epoch_is_firesday_first_of_year_886() {
        assert_eq!(
            VanaDate::from_earth_unix(EARTH_EPOCH_UNIX),
            VanaDate {
                year: VANA_BASE_YEAR,
                month: 1,
                day: 1,
                weekday: VanaWeekday::Firesday,
            }
        );
        assert_eq!(format_vana_time(EARTH_EPOCH_UNIX), "0:00");
    }

    #[test]
    fn one_vana_day_advances_the_monthday() {
        assert_eq!(EARTH_SECS_PER_VANA_DAY, 3456);
        let date = VanaDate::from_earth_unix(EARTH_EPOCH_UNIX + EARTH_SECS_PER_VANA_DAY);
        assert_eq!((date.day, date.month, date.year), (2, 1, VANA_BASE_YEAR));
        assert_eq!(date.weekday, VanaWeekday::Earthsday);
    }

    #[test]
    fn one_vana_week_wraps_the_weekday() {
        let week_secs = VANA_DAYS_PER_WEEK * EARTH_SECS_PER_VANA_DAY;
        assert_eq!(week_secs, 27_648);
        assert_eq!(
            VanaDate::from_earth_unix(EARTH_EPOCH_UNIX + week_secs).weekday,
            VanaWeekday::Firesday
        );
    }

    #[test]
    fn month_rolls_at_day_30_and_year_at_day_360() {
        let day = EARTH_SECS_PER_VANA_DAY;
        let last_of_month =
            VanaDate::from_earth_unix(EARTH_EPOCH_UNIX + (VANA_DAYS_PER_MONTH - 1) * day);
        assert_eq!((last_of_month.day, last_of_month.month), (30, 1));

        let first_of_next = VanaDate::from_earth_unix(EARTH_EPOCH_UNIX + VANA_DAYS_PER_MONTH * day);
        assert_eq!((first_of_next.day, first_of_next.month), (1, 2));

        let last_of_year =
            VanaDate::from_earth_unix(EARTH_EPOCH_UNIX + (VANA_DAYS_PER_YEAR - 1) * day);
        assert_eq!(
            (last_of_year.day, last_of_year.month, last_of_year.year),
            (30, 12, VANA_BASE_YEAR)
        );

        let new_year = VanaDate::from_earth_unix(EARTH_EPOCH_UNIX + VANA_DAYS_PER_YEAR * day);
        assert_eq!(
            (new_year.day, new_year.month, new_year.year),
            (1, 1, VANA_BASE_YEAR + 1)
        );
    }
}
