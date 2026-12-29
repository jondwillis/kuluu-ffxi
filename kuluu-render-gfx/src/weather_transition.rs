//! The weather transition contract shared by every weather-keyed layer.
//!
//! [`crate::weather::WeatherPlugin`] owns [`WeatherTransition`] and advances it in
//! [`WeatherTransitionSet`]. The environment sample (`sample_zone_weather`), the zone
//! cloud canopies, the celestial particle sets and the weather particles read per-weather
//! weights from it. Each consumer keeps the layers of every weather with a nonzero weight
//! alive and scales them by that weight. A layer whose weight reaches zero belongs to its
//! consumer to despawn.
//!
//! Reference behaviour (docs/weather-generator-transition-observations-20261129.json):
//! - A weather change (s2c 0x057) fades over its WeatherOffsetTime: offset x 3600 ticks of
//!   1/60 Vana'diel second, which is offset x 2.4 real seconds. The incoming weather's
//!   weight rises linearly from 0 to 1, and the weather before it holds 1 - that weight.
//! - A change during a fade adds a third weather without renormalising: the newest holds
//!   its own progress w, the one before it 1 - w, and an older one 1 - the progress of the
//!   weather after it. All older weathers are dropped together when the newest settles.
//! - A change to the tag the newest weather reads (its own, else the fallback) does
//!   nothing: after sunny -> rain in a zone without `rain`, rain -> sunny changes nothing.
//! - Any other change makes a new weather, even when it reads the set the newest one reads.
//!   That set then draws once, at the new weather's weight, so it restarts from zero
//!   (docs/weather-cloud-restart-reference-implement-084c-w507-20261225.json).
//! - A weather the zone ships neither as weat/<tag> nor as the fallback leaves the previous
//!   weather in place at full weight when the change fades. A change that shows at once drops
//!   the previous weather, and the scene then has none
//!   (docs/charts/world-render-weather-change.md#no-weather-directory). A fade that starts
//!   without a weather shows the new one at once.
//! - Zone-in shows the current weather at once.
//! - A weather table stage ([`WeatherTableSelection`]) moves the shown weather to the same
//!   weather of the other record-name table. Later weather changes read that table until the
//!   zone changes. Every reader of a `weat/<tag>` set follows the tag. An area or a weather
//!   without a suffixed set falls back to the plain `suny`.
//!
//! Kuluu assumption, not observed: a change back to a weather that is still fading out
//! replaces that older entry instead of adding a second one.

use std::collections::HashMap;

use bevy::prelude::*;
use ffxi_dat::weather::{weather_table_tag, WeatherTypeId};
use kuluu_snapshot::Weather;

/// Real seconds per Vana'diel minute, the unit of the 0x057 fade length.
pub const REAL_SECS_PER_VANA_MINUTE: f32 = 2.4;

/// Advances [`WeatherTransition`] from the current weather and zone. Consumers of the
/// weights order themselves after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct WeatherTransitionSet;

/// The record-name table the zone draws. Only a weather table stage writes it
/// (`ffxi_dat::scheduler::StageKind::WeatherTable`); [`reset_weather_table`] restores the plain
/// table.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub struct WeatherTableSelection {
    pub suffixed: bool,
    /// Real seconds the change to this table takes.
    pub blend_secs: f32,
}

/// Selects the plain table again on a zone change and on a disconnect, as a zone load does.
pub fn reset_weather_table(
    scene_state: Res<kuluu_render_core::snapshot::SceneState>,
    events: Option<Res<kuluu_render_core::snapshot::EventLog>>,
    mut table: ResMut<WeatherTableSelection>,
    mut zone: Local<Option<(Option<u16>, u64)>>,
    mut last_seen: Local<u64>,
) {
    let snapshot = &scene_state.snapshot;
    let current = Some((snapshot.zone_id, snapshot.zone_generation));
    let zone_changed = std::mem::replace(&mut *zone, current) != current;
    let disconnected = events.is_some_and(|events| {
        let new = events
            .pushed_total
            .saturating_sub(*last_seen)
            .min(events.recent.len() as u64) as usize;
        *last_seen = events.pushed_total;
        events
            .recent
            .iter()
            .rev()
            .take(new)
            .any(|event| matches!(event, kuluu_snapshot::ViewerEvent::Disconnected { .. }))
    });
    if zone_changed || disconnected {
        table.set_if_neq(WeatherTableSelection::default());
    }
}

/// A scene scheduler can select weather by DAT name or supply a single lighting record directly.
#[derive(Resource, Clone, Copy, PartialEq)]
pub struct SceneWeather {
    pub scene: [u8; 4],
    pub target: Option<WeatherTypeId>,
    pub duration_ticks: u16,
    pub lighting: Option<ffxi_dat::weather::WeatherRecord>,
}

/// One weather with a share of the sky: when its fade started and how long it lasts.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Source {
    weather: WeatherTypeId,
    started: f32,
    duration: f32,
    /// Distinct for every weather that joins the sky.
    object: u32,
}

/// The newest weather that reads one `weat/<type>` set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SetShare {
    pub weight: f32,
    /// Changes when a newer weather takes the set over, which restarts its generators.
    pub object: u32,
}

/// One entry of [`WeatherTransition::objects`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherObject {
    pub weather: WeatherTypeId,
    /// Real seconds the fade to this weather lasts; zero when it was shown at once.
    pub duration_secs: f32,
    /// Real seconds of that fade still to run.
    pub remaining_secs: f32,
    pub weight: f32,
}

/// The weathers that currently contribute to the sky, and how much each contributes.
///
/// Weights are keyed by the requested `weat/<type>` tag (the 0x057 weather mapped through
/// `ffxi_dat::weather::weather_type_id_or_default`), before any fallback to `suny`.
/// Where two tags resolve to one container, cloud and celestial sets take the newest weather's
/// weight ([`Self::set_shares`]); the other consumers add the weights.
#[derive(Resource, Debug, Clone, Default)]
pub struct WeatherTransition {
    /// Newest first. The first entry is the target; the rest are fading out.
    sources: Vec<Source>,
    objects_made: u32,
    now: f32,
    /// The (zone DAT, weather) the last [`Self::observe`] saw. A weather change counts as
    /// a transition only when the zone stays the same and both weathers are known.
    observed: Option<(Option<u32>, Option<Weather>)>,
    /// The server's weather packet count at the last [`Self::note_requests`].
    requests: u32,
    /// A weather packet came since the last observation.
    requested: bool,
    /// The record-name table the tags of new weathers come from.
    suffixed: bool,
}

impl WeatherTransition {
    /// The weather the sky is moving toward, or showing when settled.
    pub fn to(&self) -> Option<WeatherTypeId> {
        self.sources.first().map(|s| s.weather)
    }

    /// Whether the weathers come from the suffixed record-name table.
    pub fn suffixed(&self) -> bool {
        self.suffixed
    }

    /// Takes the table `table` selects. The shown weather keeps its number and moves to the set
    /// of that table over its blend time, at once at zero. `resolve` is as in [`Self::observe`].
    pub fn select_table(
        &mut self,
        table: WeatherTableSelection,
        now: f32,
        resolve: impl Fn(WeatherTypeId) -> Option<WeatherTypeId>,
    ) {
        if std::mem::replace(&mut self.suffixed, table.suffixed) == table.suffixed {
            return;
        }
        let Some(target) = self.to() else {
            return;
        };
        // The number comes from the set on screen: a weather the zone lacks shows as `suny`.
        let shown = resolve(target);
        let next = weather_table_tag(shown.unwrap_or(target), table.suffixed);
        if resolve(next) != shown {
            self.push(next, now, table.blend_secs);
        }
    }

    /// The weather the target is replacing; `None` when settled.
    pub fn from(&self) -> Option<WeatherTypeId> {
        self.sources.get(1).map(|s| s.weather)
    }

    /// Real time the current transition started, if one is running.
    pub fn started(&self) -> Option<f32> {
        self.is_transitioning()
            .then(|| self.sources.first().map(|s| s.started))
            .flatten()
    }

    /// Real seconds the target's fade lasts.
    pub fn duration(&self) -> f32 {
        self.sources.first().map_or(0.0, |s| s.duration)
    }

    pub fn is_transitioning(&self) -> bool {
        self.sources.len() > 1
    }

    fn progress(&self, source: &Source) -> f32 {
        if source.duration > 0.0 {
            ((self.now - source.started) / source.duration).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }

    /// Transition progress: 0 at the weather change, 1 once settled.
    pub fn w(&self) -> f32 {
        match self.sources.first() {
            Some(target) if self.is_transitioning() => self.progress(target),
            _ => 1.0,
        }
    }

    fn source_weight(&self, index: usize) -> f32 {
        match index {
            0 => self.w(),
            _ => 1.0 - self.progress(&self.sources[index - 1]),
        }
    }

    /// The share of the sky `weather` holds now.
    pub fn weight_of(&self, weather: WeatherTypeId) -> f32 {
        self.weights()
            .filter(|(id, _)| *id == weather)
            .map(|(_, w)| w)
            .sum()
    }

    /// The share of each set `resolve` names, taken from the newest weather that reads it.
    /// Older weathers that read the same set add nothing.
    pub fn set_shares(
        &self,
        resolve: impl Fn(WeatherTypeId) -> Option<WeatherTypeId>,
    ) -> HashMap<WeatherTypeId, SetShare> {
        let mut shares = HashMap::new();
        for (index, source) in self.sources.iter().enumerate() {
            if let Some(set) = resolve(source.weather) {
                shares.entry(set).or_insert(SetShare {
                    weight: self.source_weight(index),
                    object: source.object,
                });
            }
        }
        shares
    }

    /// Every weather with a share of the sky, the target first, with its fade length,
    /// the fade time left and its current weight. A settled target keeps the length of
    /// the fade that brought it in.
    pub fn objects(&self) -> impl Iterator<Item = WeatherObject> + '_ {
        self.sources
            .iter()
            .enumerate()
            .map(|(index, s)| WeatherObject {
                weather: s.weather,
                duration_secs: s.duration,
                remaining_secs: (s.started + s.duration - self.now).clamp(0.0, s.duration),
                weight: self.source_weight(index),
            })
    }

    /// Every weather with a share of the sky and its current weight, the target first.
    pub fn weights(&self) -> impl Iterator<Item = (WeatherTypeId, f32)> + '_ {
        self.sources
            .iter()
            .enumerate()
            .map(|(index, s)| (s.weather, self.source_weight(index)))
    }

    /// Shows `weather` at once, ending any transition.
    pub fn snap(&mut self, weather: WeatherTypeId) {
        let source = self.source(weather, self.now, 0.0);
        self.sources = vec![source];
    }

    fn source(&mut self, weather: WeatherTypeId, started: f32, duration: f32) -> Source {
        self.objects_made = self.objects_made.wrapping_add(1);
        Source {
            weather,
            started,
            duration,
            object: self.objects_made,
        }
    }

    /// Starts a fade to `weather` at real time `now` that lasts `duration` real seconds.
    /// A zero duration, or an unknown sky, shows the weather at once.
    pub fn begin(&mut self, weather: WeatherTypeId, now: f32, duration: f32) {
        if self.to() != Some(weather) {
            self.push(weather, now, duration);
        }
    }

    fn push(&mut self, weather: WeatherTypeId, now: f32, duration: f32) {
        self.now = now;
        if self.sources.is_empty() || duration <= 0.0 {
            self.snap(weather);
            return;
        }
        // The newest entry stays even under the same tag: it holds 1 - w.
        let mut newest = true;
        self.sources
            .retain(|s| std::mem::take(&mut newest) || s.weather != weather);
        let source = self.source(weather, now, duration);
        self.sources.insert(0, source);
    }

    /// Moves the clock to real time `now`, and drops every older weather once the target
    /// settles.
    pub fn advance(&mut self, now: f32) {
        self.now = now;
        if self.is_transitioning() && self.w() >= 1.0 {
            self.sources.truncate(1);
        }
    }

    /// Notes the server's weather packet count. The next observation reads a new count as a
    /// request, also for the weather it saw last.
    pub fn note_requests(&mut self, requests: u32) {
        self.requested |= std::mem::replace(&mut self.requests, requests) != requests;
    }

    /// Feeds one frame's zone DAT, weather and fade length in Vana'diel minutes.
    ///
    /// A weather change within one zone, between two known weathers, starts a fade.
    /// `resolve` names the set the zone reads for a tag, or `None` when the zone ships
    /// neither the tag nor the fallback; the previous weather then stays through a fade. It
    /// also stays when the new tag is the set the newest weather reads. Anything else (zone-in,
    /// a zone change, an unknown weather) snaps.
    pub fn observe(
        &mut self,
        zone: Option<u32>,
        weather: Option<Weather>,
        transition_minutes: u16,
        now: f32,
        resolve: impl Fn(WeatherTypeId) -> Option<WeatherTypeId>,
    ) {
        let duration = f32::from(transition_minutes) * REAL_SECS_PER_VANA_MINUTE;
        self.observe_over(zone, weather, duration, now, resolve);
    }

    /// [`Self::observe`] with the blend length given in real seconds.
    pub fn observe_over(
        &mut self,
        zone: Option<u32>,
        weather: Option<Weather>,
        duration: f32,
        now: f32,
        resolve: impl Fn(WeatherTypeId) -> Option<WeatherTypeId>,
    ) {
        let plain = crate::weather::weather_type_fourcc(weather);
        let previous = match self.observed {
            Some((prev_zone, prev)) if prev_zone == zone => prev,
            _ => None,
        };
        let continuous = weather.is_some() && previous.is_some();
        let requested = std::mem::take(&mut self.requested);
        self.observed = Some((zone, weather));
        if continuous {
            // A repeat of a weather the zone lacks names a directory that differs from the one
            // drawn, so it starts that one again.
            let changed = requested || crate::weather::weather_type_fourcc(previous) != plain;
            let want = weather_table_tag(plain, self.suffixed);
            let shown = self.to().and_then(&resolve);
            if changed && resolve(want).is_none() {
                if duration <= 0.0 {
                    self.push(want, now, 0.0);
                }
            } else if changed && shown != Some(want) {
                let duration = shown.map_or(0.0, |_| duration);
                self.push(want, now, duration);
            }
        } else {
            // The stage comes after the zone's weather is up, so it reads the number of the set
            // on screen.
            let want = if self.suffixed {
                weather_table_tag(resolve(plain).unwrap_or(plain), true)
            } else {
                plain
            };
            if self.to() != Some(want) || self.is_transitioning() {
                self.now = now;
                self.snap(want);
            }
        }
        self.advance(now);
    }
}

/// Feeds [`WeatherTransition`] from the session weather and zone, on real time so a
/// paused or scaled virtual clock does not stretch the blend.
pub fn track_weather_transition(
    time: Res<Time<Real>>,
    current_weather: Res<crate::weather_fx::CurrentWeather>,
    scene_state: Res<kuluu_render_core::snapshot::SceneState>,
    zone_weather: Res<crate::weather::ZoneWeather>,
    mut transition: ResMut<WeatherTransition>,
    authored: Option<Res<SceneWeather>>,
    table: Option<Res<WeatherTableSelection>>,
    mut previous_scene: Local<Option<[u8; 4]>>,
    mut previous_event: Local<bool>,
) {
    if let Some(authored) = authored {
        if *previous_scene != Some(authored.scene) {
            transition.snap(
                authored
                    .target
                    .unwrap_or(ffxi_dat::weather::WEATHER_TYPE_FALLBACK),
            );
            *previous_scene = Some(authored.scene);
        }
        if let Some(target) = authored.target {
            transition.begin(
                target,
                time.elapsed_secs(),
                f32::from(authored.duration_ticks) / 1500.0,
            );
        }
        transition.advance(time.elapsed_secs());
        transition.observed = None;
        return;
    }
    *previous_scene = None;
    let snapshot = &scene_state.snapshot;
    let zone = kuluu_render_core::snapshot::effective_zone_file_id(snapshot);
    let duration = blend_seconds(
        snapshot.event_weather,
        *previous_event,
        snapshot.weather_transition_minutes,
    );
    *previous_event = snapshot.event_weather.is_some();
    transition.note_requests(snapshot.weather_requests);
    let table = table.map(|table| *table).unwrap_or_default();
    transition.select_table(table, time.elapsed_secs(), |weather| {
        zone_weather.shipped_set(weather)
    });
    transition.observe_over(
        zone,
        current_weather.0,
        duration,
        time.elapsed_secs(),
        |weather| zone_weather.shipped_set(weather),
    );
    // Until the zone's sets land, every weather counts as shipped. Without an observation the
    // next frame snaps to the weather that is current then, as a zone-in does.
    if zone_weather.awaiting_dat {
        transition.observed = None;
    }
}

/// The real-second blend toward the weather the scene shows now. An event
/// weather fades over its own Vana'diel seconds; the return to the server
/// weather after one is immediate (0x78); else the server 0x057 minutes apply.
fn blend_seconds(
    event: Option<kuluu_snapshot::EventWeather>,
    event_was_active: bool,
    server_minutes: u16,
) -> f32 {
    match event {
        Some(event) => event.fade_seconds as f32 * REAL_SECS_PER_VANA_MINUTE / 60.0,
        None if event_was_active => 0.0,
        None => f32::from(server_minutes) * REAL_SECS_PER_VANA_MINUTE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An event weather fades over its Vana'diel seconds, the return after
    /// it snaps, and the server weather keeps its 0x057 minutes.
    #[test]
    fn blend_length_follows_the_event_weather() {
        let event = kuluu_snapshot::EventWeather {
            weather: 2,
            fade_seconds: 30,
        };
        assert!((blend_seconds(Some(event), false, 5) - 1.2).abs() < EPS);
        assert_eq!(blend_seconds(None, true, 5), 0.0);
        assert!((blend_seconds(None, false, 5) - 5.0 * REAL_SECS_PER_VANA_MINUTE).abs() < EPS);
    }

    const SUN1: WeatherTypeId = *b"sun1";

    fn table(suffixed: bool, blend_secs: f32) -> WeatherTableSelection {
        WeatherTableSelection {
            suffixed,
            blend_secs,
        }
    }

    /// The sets of a door zone: `suny` and `clod` with their suffixed pairs, and no `fine`.
    fn door_zone_set(want: WeatherTypeId) -> Option<WeatherTypeId> {
        let shipped = [SUNY, SUN1, *b"clod", *b"clo1"];
        Some(if shipped.contains(&want) { want } else { SUNY })
    }

    #[test]
    fn a_weather_table_moves_the_shown_weather_and_later_changes_read_it() {
        use kuluu_snapshot::Weather;
        let sunshine = Some(Weather::Sunshine);
        let mut t = WeatherTransition::default();
        t.observe_over(Some(1), sunshine, 0.0, 0.0, door_zone_set);
        t.select_table(table(true, 0.0), 1.0, door_zone_set);
        t.observe_over(Some(1), sunshine, 0.0, 1.0, door_zone_set);
        assert_eq!((t.to(), t.is_transitioning()), (Some(SUN1), false));

        t.observe_over(Some(1), Some(Weather::Clouds), 0.0, 2.0, door_zone_set);
        assert_eq!(t.to(), Some(*b"clo1"));

        t.select_table(table(false, FADE), 3.0, door_zone_set);
        assert_eq!((t.to(), t.duration()), (Some(*b"clod"), FADE));
    }

    #[test]
    fn a_weather_the_zone_lacks_takes_the_number_of_the_set_on_screen() {
        use kuluu_snapshot::Weather;
        let none = Some(Weather::None);
        let mut t = WeatherTransition::default();
        t.observe_over(Some(1), none, 0.0, 0.0, door_zone_set);
        t.select_table(table(true, 0.0), 1.0, door_zone_set);
        assert_eq!(t.to(), Some(SUN1));

        // A zone-in observation with the table already selected takes the same set.
        let mut late = WeatherTransition::default();
        late.select_table(table(true, 0.0), 0.0, door_zone_set);
        late.observe_over(Some(1), none, 0.0, 0.0, door_zone_set);
        assert_eq!(late.to(), Some(SUN1));
    }

    #[test]
    fn the_weather_table_is_plain_again_after_a_zone_change_or_a_disconnect() {
        use kuluu_render_core::snapshot::{EventLog, SceneState};
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<EventLog>()
            .init_resource::<WeatherTableSelection>()
            .add_systems(Update, reset_weather_table);
        app.update();
        let select = |app: &mut App| {
            app.insert_resource(table(true, 0.0));
            app.update();
            assert!(app.world().resource::<WeatherTableSelection>().suffixed);
        };
        let suffixed = |app: &App| app.world().resource::<WeatherTableSelection>().suffixed;

        select(&mut app);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        app.update();
        assert!(!suffixed(&app), "zone change");

        select(&mut app);
        let mut events = app.world_mut().resource_mut::<EventLog>();
        events
            .recent
            .push_back(kuluu_snapshot::ViewerEvent::Disconnected {
                reason: String::new(),
            });
        events.pushed_total += 1;
        app.update();
        assert!(!suffixed(&app), "disconnect");
    }

    const FINE: WeatherTypeId = *b"fine";
    const CLOD: WeatherTypeId = *b"clod";
    const RAIN: WeatherTypeId = *b"rain";
    const FADE: f32 = 60.0;
    const EPS: f32 = 1e-5;

    /// Each object keeps its fade length and counts the time left down to zero.
    #[test]
    fn objects_report_fade_length_time_left_and_weight() {
        let mut t = WeatherTransition::default();
        t.snap(FINE);
        t.begin(CLOD, 0.0, FADE);
        t.advance(15.0);
        let objects: Vec<_> = t.objects().collect();
        assert_eq!(objects.len(), 2);
        assert_eq!((objects[0].weather, objects[0].duration_secs), (CLOD, FADE));
        assert!((objects[0].remaining_secs - 45.0).abs() < EPS);
        assert!((objects[0].weight - 0.25).abs() < EPS);
        assert_eq!((objects[1].weather, objects[1].duration_secs), (FINE, 0.0));
        assert_eq!(objects[1].remaining_secs, 0.0);
        assert!((objects[1].weight - 0.75).abs() < EPS);
        t.advance(FADE + 1.0);
        let settled: Vec<_> = t.objects().collect();
        assert_eq!(settled.len(), 1);
        assert_eq!(settled[0].remaining_secs, 0.0);
    }

    fn settled_on(weather: WeatherTypeId) -> WeatherTransition {
        let mut t = WeatherTransition::default();
        t.snap(weather);
        t
    }

    fn everywhere(weather: WeatherTypeId) -> Option<WeatherTypeId> {
        Some(weather)
    }

    const SUNY: WeatherTypeId = *b"suny";

    // A zone that ships no `rain` set.
    fn without_rain(weather: WeatherTypeId) -> Option<WeatherTypeId> {
        Some(if weather == RAIN { SUNY } else { weather })
    }

    // Offset 18 and the sample 20 s after the change are the recorded 1 -> 6 run.
    #[test]
    fn a_new_tag_on_the_same_set_restarts_it_from_the_new_weight() {
        let duration = 18.0 * REAL_SECS_PER_VANA_MINUTE;
        let mut t = WeatherTransition::default();
        t.observe(Some(248), Some(Weather::Sunshine), 0, 0.0, without_rain);
        let settled = t.set_shares(without_rain)[&SUNY];
        assert_eq!(settled.weight, 1.0);

        t.observe(Some(248), Some(Weather::Rain), 18, 10.0, without_rain);
        let restarted = t.set_shares(without_rain)[&SUNY];
        assert_eq!(restarted.weight, 0.0);
        assert_ne!(restarted.object, settled.object);

        t.observe(Some(248), Some(Weather::Rain), 18, 30.0, without_rain);
        let later = t.set_shares(without_rain)[&SUNY];
        assert!((later.weight - 20.0 / duration).abs() < EPS);
        assert_eq!(later.object, restarted.object);
    }

    #[test]
    fn a_change_to_the_set_the_newest_weather_reads_does_nothing() {
        let mut t = WeatherTransition::default();
        t.observe(Some(248), Some(Weather::Sunshine), 0, 0.0, without_rain);
        t.observe(Some(248), Some(Weather::Rain), 18, 1.0, without_rain);
        let before = t.set_shares(without_rain)[&SUNY];
        t.observe(Some(248), Some(Weather::Sunshine), 18, 1.0, without_rain);
        assert_eq!(t.to(), Some(RAIN));
        assert_eq!(t.set_shares(without_rain)[&SUNY], before);

        // Rain again is a tag the newest weather does not read, so it restarts, and the
        // rain weather before it stays in the sky.
        t.advance(90.0);
        t.observe(Some(248), Some(Weather::Rain), 18, 100.0, without_rain);
        assert_eq!(t.set_shares(without_rain)[&SUNY].weight, 0.0);
        assert!((t.weight_of(RAIN) - 1.0).abs() < EPS);
        assert_eq!(t.weights().count(), 2);
    }

    #[test]
    fn w_is_linear_over_the_fade_and_clamps() {
        let mut t = settled_on(FINE);
        assert_eq!(t.w(), 1.0, "a settled sky reports full progress");
        t.begin(CLOD, 100.0, FADE);
        for (secs, want) in [(0.0, 0.0), (15.0, 0.25), (30.0, 0.5), (59.0, 59.0 / 60.0)] {
            t.now = 100.0 + secs;
            assert!((t.w() - want).abs() < EPS, "t={secs}: {}", t.w());
        }
        t.now = 99.0;
        assert_eq!(t.w(), 0.0);
    }

    #[test]
    fn incoming_and_outgoing_weights_cross_and_sum_to_one() {
        let mut t = settled_on(FINE);
        t.begin(CLOD, 0.0, FADE);
        t.advance(12.0);
        assert!((t.weight_of(CLOD) - 0.2).abs() < EPS);
        assert!((t.weight_of(FINE) - 0.8).abs() < EPS);
        let sum: f32 = t.weights().map(|(_, w)| w).sum();
        assert!((sum - 1.0).abs() < EPS);
        assert_eq!(t.from(), Some(FINE));
        assert_eq!(t.to(), Some(CLOD));
    }

    #[test]
    fn the_outgoing_weather_is_dropped_once_settled() {
        let mut t = settled_on(FINE);
        t.begin(CLOD, 0.0, FADE);
        t.advance(59.9);
        assert_eq!(t.weights().count(), 2);
        t.advance(60.0);
        assert!(!t.is_transitioning());
        assert_eq!(t.weights().collect::<Vec<_>>(), vec![(CLOD, 1.0)]);
        assert_eq!(t.from(), None);
    }

    // The reference chain: the newest holds w_n, the previous 1 - w_n, the oldest
    // 1 - w_previous. The weights are not renormalised.
    #[test]
    fn a_mid_transition_change_chains_the_weights() {
        let mut t = settled_on(FINE);
        t.begin(CLOD, 0.0, FADE);
        t.advance(30.0);
        t.begin(RAIN, 30.0, FADE);
        assert_eq!(t.weight_of(RAIN), 0.0);
        assert!((t.weight_of(CLOD) - 1.0).abs() < EPS);
        assert!((t.weight_of(FINE) - 0.5).abs() < EPS);
        t.advance(60.0);
        assert!((t.weight_of(RAIN) - 0.5).abs() < EPS);
        assert!((t.weight_of(CLOD) - 0.5).abs() < EPS);
        assert!(t.weight_of(FINE).abs() < EPS);
        t.advance(90.0);
        assert_eq!(t.weights().collect::<Vec<_>>(), vec![(RAIN, 1.0)]);
    }

    #[test]
    fn a_change_to_the_current_weather_does_nothing() {
        let mut t = settled_on(FINE);
        t.begin(CLOD, 0.0, FADE);
        t.advance(30.0);
        t.begin(CLOD, 30.0, FADE);
        assert_eq!(t.started(), Some(0.0));
        assert!((t.w() - 0.5).abs() < EPS);
    }

    #[test]
    fn the_fade_lasts_the_packet_offset_in_vana_minutes() {
        let mut t = WeatherTransition::default();
        t.observe(Some(111), Some(Weather::Snow), 0, 0.0, everywhere);
        assert!(!t.is_transitioning(), "zone-in shows the weather at once");
        t.observe(Some(111), Some(Weather::Blizzards), 23, 5.0, everywhere);
        assert!(t.is_transitioning());
        assert!((t.duration() - 23.0 * REAL_SECS_PER_VANA_MINUTE).abs() < EPS);
        t.observe(
            Some(111),
            Some(Weather::Blizzards),
            23,
            5.0 + 27.6,
            everywhere,
        );
        assert!((t.w() - 0.5).abs() < EPS);
        t.observe(
            Some(111),
            Some(Weather::Blizzards),
            23,
            5.0 + 55.2,
            everywhere,
        );
        assert!(!t.is_transitioning());
    }

    #[test]
    fn a_zero_offset_change_shows_the_weather_at_once() {
        let mut t = WeatherTransition::default();
        t.observe(Some(248), Some(Weather::Sunshine), 0, 0.0, everywhere);
        t.observe(Some(248), Some(Weather::Clouds), 0, 1.0, everywhere);
        assert!(!t.is_transitioning());
        let clouds = crate::weather::weather_type_fourcc(Some(Weather::Clouds));
        assert_eq!(t.to(), Some(clouds));
    }

    #[test]
    fn a_weather_the_zone_does_not_ship_keeps_the_previous_one() {
        let blizzards = crate::weather::weather_type_fourcc(Some(Weather::Blizzards));
        let mut t = WeatherTransition::default();
        t.observe(Some(111), Some(Weather::Blizzards), 0, 0.0, everywhere);
        let ships = |weather: WeatherTypeId| (weather == blizzards).then_some(weather);
        t.observe(Some(111), Some(Weather::None), 9, 1.0, ships);
        t.observe(Some(111), Some(Weather::None), 9, 80.0, ships);
        assert_eq!(t.weights().collect::<Vec<_>>(), vec![(blizzards, 1.0)]);
    }

    #[test]
    fn a_zone_change_or_an_unknown_weather_snaps() {
        let clouds = crate::weather::weather_type_fourcc(Some(Weather::Clouds));
        let mut t = WeatherTransition::default();
        t.observe(Some(248), Some(Weather::Sunshine), 0, 0.0, everywhere);
        t.observe(Some(248), Some(Weather::Clouds), 25, 1.0, everywhere);
        assert!(t.is_transitioning());
        t.observe(Some(249), Some(Weather::Clouds), 25, 2.0, everywhere);
        assert!(!t.is_transitioning());
        assert_eq!(t.weights().collect::<Vec<_>>(), vec![(clouds, 1.0)]);

        // The session clears the weather on a zone change; the next zone's first
        // weather arrives into an unknown sky.
        t.observe(Some(250), None, 0, 3.0, everywhere);
        t.observe(Some(250), Some(Weather::Sunshine), 25, 4.0, everywhere);
        assert!(!t.is_transitioning());
    }

    /// A zone with only `clod`: a fade to a missing weather keeps `clod`, a change at once drops
    /// it, and the way back from no weather does not fade.
    #[test]
    fn a_weather_without_a_set_keeps_the_sky_only_through_a_fade() {
        let only_clod = |id: WeatherTypeId| (id == CLOD).then_some(id);
        let zone = Some(248);
        let (clouds, rain) = (Some(Weather::Clouds), Some(Weather::Rain));
        let mut t = WeatherTransition::default();
        t.observe(zone, clouds, 0, 0.0, only_clod);
        t.observe(zone, rain, 25, 1.0, only_clod);
        assert_eq!(t.to(), Some(CLOD));
        t.observe(zone, clouds, 25, 2.0, only_clod);
        t.observe(zone, rain, 0, 3.0, only_clod);
        assert_eq!(t.to(), Some(RAIN));
        t.observe(zone, clouds, 25, 4.0, only_clod);
        assert_eq!(t.to(), Some(CLOD));
        assert!(!t.is_transitioning());
    }

    #[test]
    fn a_repeated_request_for_a_missing_weather_makes_a_new_object() {
        let without_rain = |id: WeatherTypeId| Some(if id == RAIN { *b"suny" } else { id });
        let rain = Some(Weather::Rain);
        let newest = |t: &WeatherTransition| t.set_shares(without_rain)[b"suny"].object;
        let mut t = WeatherTransition::default();
        t.observe(Some(248), rain, 0, 0.0, without_rain);
        let first = newest(&t);
        t.observe(Some(248), rain, 0, 1.0, without_rain);
        assert_eq!(newest(&t), first, "no packet, no new weather");
        t.note_requests(1);
        t.observe(Some(248), rain, 0, 2.0, without_rain);
        assert_ne!(newest(&t), first);
    }

    #[test]
    fn a_repeated_request_for_a_shipped_weather_changes_nothing() {
        let rain = Some(Weather::Rain);
        let mut t = WeatherTransition::default();
        t.observe(Some(248), rain, 0, 0.0, Some);
        let first = t.set_shares(Some)[&RAIN].object;
        t.note_requests(1);
        t.observe(Some(248), rain, 18, 1.0, Some);
        assert_eq!(t.set_shares(Some)[&RAIN].object, first);
        assert!(!t.is_transitioning());
    }
}
