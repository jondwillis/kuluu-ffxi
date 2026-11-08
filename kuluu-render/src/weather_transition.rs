//! The weather transition contract shared by every weather-keyed sky layer.
//!
//! [`crate::weather::WeatherPlugin`] owns [`WeatherTransition`] and advances it in
//! [`WeatherTransitionSet`]. The environment sample (`sample_zone_weather`), the zone
//! cloud canopies and the celestial particle sets read per-weather weights from it.
//! Each consumer keeps the layers of every weather with a nonzero weight alive and
//! scales them by that weight. A layer whose weight reaches zero belongs to its consumer
//! to despawn.
//!
//! Observed reference behaviour (pinned executable feca21f, game 30261006_0, baseline
//! profile, Selbina, one 0x057 per burst): the incoming weather's weight is
//! `clamp(t / 60 s, 0, 1)` from packet arrival, and the outgoing weather's is `1 - w`.
//! Cloud and celestial alpha follow these weights linearly; the upper-sky colour blends
//! linearly over the same 60 s. Both weathers' layers draw together meanwhile.
//!
//! Not observed, and implemented as assumptions:
//! - A new weather during a transition starts from the current blended weights.
//! - Zone-in and zone changes show the new weather at once, with no transition.

use bevy::prelude::*;
use ffxi_dat::weather::WeatherTypeId;
use kuluu_snapshot::Weather;

/// Real seconds the reference takes to replace one weather's sky with the next.
///
/// Observed on the reference: incoming cloud and celestial alpha rise, and outgoing alpha
/// falls, linearly from packet arrival and settle at 60 s. The upper-sky colour settles
/// at the same time.
pub const WEATHER_TRANSITION_SECS: f32 = 60.0;

/// Advances [`WeatherTransition`] from the current weather and zone. Consumers of the
/// weights order themselves after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct WeatherTransitionSet;

/// The weathers that currently contribute to the sky, and how much each contributes.
///
/// Weights are keyed by the requested `weat/<type>` tag (the 0x057 weather mapped through
/// `ffxi_dat::weather::weather_type_id_or_default`), before any fallback to `suny`.
/// Consumers that resolve two tags to one container add their weights. The weights of
/// all live weathers sum to 1.
#[derive(Resource, Debug, Clone)]
pub struct WeatherTransition {
    /// Every weather with a share of the sky, with the weight it held when the current
    /// transition started. Always contains `to` once a weather is known.
    sources: Vec<(WeatherTypeId, f32)>,
    from: Option<WeatherTypeId>,
    to: Option<WeatherTypeId>,
    /// Real time the current transition started; `None` when the sky is settled.
    started: Option<f32>,
    duration: f32,
    now: f32,
    /// The (zone DAT, weather) the last [`Self::observe`] saw. A weather change counts as
    /// a transition only when the zone stays the same and both weathers are known.
    observed: Option<(Option<u32>, Option<Weather>)>,
}

impl Default for WeatherTransition {
    fn default() -> Self {
        Self {
            sources: Vec::new(),
            from: None,
            to: None,
            started: None,
            duration: WEATHER_TRANSITION_SECS,
            now: 0.0,
            observed: None,
        }
    }
}

impl WeatherTransition {
    /// The weather the sky is moving toward, or showing when settled.
    pub fn to(&self) -> Option<WeatherTypeId> {
        self.to
    }

    /// The weather that was the target when the current transition started; `None`
    /// when settled.
    pub fn from(&self) -> Option<WeatherTypeId> {
        self.from
    }

    /// Real time the current transition started, if one is running.
    pub fn started(&self) -> Option<f32> {
        self.started
    }

    pub fn duration(&self) -> f32 {
        self.duration
    }

    pub fn is_transitioning(&self) -> bool {
        self.started.is_some()
    }

    /// Transition progress: 0 at the weather change, 1 once settled.
    pub fn w(&self) -> f32 {
        match self.started {
            Some(started) if self.duration > 0.0 => {
                ((self.now - started) / self.duration).clamp(0.0, 1.0)
            }
            _ => 1.0,
        }
    }

    /// The share of the sky `weather` holds now. The target moves linearly from its
    /// starting weight to 1, and every other weather moves linearly to 0.
    pub fn weight_of(&self, weather: WeatherTypeId) -> f32 {
        let start = self
            .sources
            .iter()
            .find(|(id, _)| *id == weather)
            .map_or(0.0, |(_, w)| *w);
        let target = if self.to == Some(weather) { 1.0 } else { 0.0 };
        start + (target - start) * self.w()
    }

    /// Every weather with a share of the sky and its current weight, the target first.
    pub fn weights(&self) -> impl Iterator<Item = (WeatherTypeId, f32)> + '_ {
        self.sources
            .iter()
            .map(|(id, _)| (*id, self.weight_of(*id)))
    }

    /// Shows `weather` at once, ending any transition.
    pub fn snap(&mut self, weather: WeatherTypeId) {
        self.sources = vec![(weather, 1.0)];
        self.from = None;
        self.to = Some(weather);
        self.started = None;
    }

    /// Starts a transition to `weather` at real time `now`. A transition that is already
    /// running restarts from the current weights; this is an assumption, not observed
    /// reference behaviour.
    pub fn begin(&mut self, weather: WeatherTypeId, now: f32) {
        if self.to == Some(weather) {
            return;
        }
        if self.to.is_none() {
            self.snap(weather);
            return;
        }
        self.now = now;
        let mut sources: Vec<(WeatherTypeId, f32)> = Vec::with_capacity(self.sources.len() + 1);
        sources.push((weather, self.weight_of(weather)));
        sources.extend(self.weights().filter(|(id, w)| *id != weather && *w > 0.0));
        self.sources = sources;
        self.from = self.to;
        self.to = Some(weather);
        self.started = Some(now);
    }

    /// Moves the clock to real time `now`, and drops the outgoing weathers once settled.
    pub fn advance(&mut self, now: f32) {
        self.now = now;
        if self.started.is_some() && self.w() >= 1.0 {
            if let Some(to) = self.to {
                self.snap(to);
            }
        }
    }

    /// Feeds one frame's zone DAT and weather. A weather change within one zone, between
    /// two known weathers, starts a transition. Anything else (zone-in, a zone change, an
    /// unknown weather) snaps.
    pub fn observe(&mut self, zone: Option<u32>, weather: Option<Weather>, now: f32) {
        let want = crate::weather::weather_type_fourcc(weather);
        let continuous = weather.is_some()
            && matches!(self.observed, Some((prev_zone, Some(_))) if prev_zone == zone);
        self.observed = Some((zone, weather));
        if continuous {
            self.begin(want, now);
        } else if self.to != Some(want) || self.is_transitioning() {
            self.snap(want);
        }
        self.advance(now);
    }
}

/// Feeds [`WeatherTransition`] from the session weather and zone, on real time so a
/// paused or scaled virtual clock does not stretch the blend.
pub fn track_weather_transition(
    time: Res<Time<Real>>,
    current_weather: Res<crate::weather_fx::CurrentWeather>,
    scene_state: Res<crate::snapshot::SceneState>,
    mut transition: ResMut<WeatherTransition>,
) {
    let zone = crate::snapshot::effective_zone_file_id(&scene_state.snapshot);
    transition.observe(zone, current_weather.0, time.elapsed_secs());
}

#[cfg(test)]
mod tests {
    use super::*;

    const FINE: WeatherTypeId = *b"fine";
    const CLOD: WeatherTypeId = *b"clod";
    const RAIN: WeatherTypeId = *b"rain";
    const EPS: f32 = 1e-5;

    fn settled_on(weather: WeatherTypeId) -> WeatherTransition {
        let mut t = WeatherTransition::default();
        t.snap(weather);
        t
    }

    #[test]
    fn w_is_linear_over_sixty_seconds_and_clamps() {
        let mut t = settled_on(FINE);
        assert_eq!(t.w(), 1.0, "a settled sky reports full progress");
        t.begin(CLOD, 100.0);
        for (secs, want) in [(0.0, 0.0), (15.0, 0.25), (30.0, 0.5), (60.0, 1.0)] {
            t.now = 100.0 + secs;
            assert!((t.w() - want).abs() < EPS, "t={secs}: {}", t.w());
        }
        t.now = 99.0;
        assert_eq!(t.w(), 0.0);
        t.now = 1000.0;
        assert_eq!(t.w(), 1.0);
    }

    #[test]
    fn incoming_and_outgoing_weights_cross_and_sum_to_one() {
        let mut t = settled_on(FINE);
        t.begin(CLOD, 0.0);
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
        t.begin(CLOD, 0.0);
        t.advance(59.9);
        assert_eq!(t.weights().count(), 2);
        t.advance(60.0);
        assert!(!t.is_transitioning());
        assert_eq!(t.weights().collect::<Vec<_>>(), vec![(CLOD, 1.0)]);
        assert_eq!(t.from(), None);
    }

    #[test]
    fn a_mid_transition_change_restarts_from_the_blended_weights() {
        let mut t = settled_on(FINE);
        t.begin(CLOD, 0.0);
        t.advance(30.0);
        t.begin(RAIN, 30.0);
        // No step at the restart.
        assert!((t.weight_of(FINE) - 0.5).abs() < EPS);
        assert!((t.weight_of(CLOD) - 0.5).abs() < EPS);
        assert_eq!(t.weight_of(RAIN), 0.0);
        t.advance(60.0);
        assert!((t.weight_of(FINE) - 0.25).abs() < EPS);
        assert!((t.weight_of(CLOD) - 0.25).abs() < EPS);
        assert!((t.weight_of(RAIN) - 0.5).abs() < EPS);
        t.advance(90.0);
        assert_eq!(t.weights().collect::<Vec<_>>(), vec![(RAIN, 1.0)]);
    }

    #[test]
    fn returning_to_an_outgoing_weather_continues_from_its_share() {
        let mut t = settled_on(FINE);
        t.begin(CLOD, 0.0);
        t.advance(45.0);
        t.begin(FINE, 45.0);
        assert!((t.weight_of(FINE) - 0.25).abs() < EPS);
        t.advance(75.0);
        assert!((t.weight_of(FINE) - 0.625).abs() < EPS);
        assert!((t.weight_of(CLOD) - 0.375).abs() < EPS);
    }

    #[test]
    fn a_weather_change_in_one_zone_transitions() {
        let mut t = WeatherTransition::default();
        t.observe(Some(248), Some(Weather::Sunshine), 0.0);
        assert!(!t.is_transitioning(), "zone-in shows the weather at once");
        t.observe(Some(248), Some(Weather::Clouds), 5.0);
        assert!(t.is_transitioning());
        assert_eq!(
            t.weight_of(crate::weather::weather_type_fourcc(Some(Weather::Clouds))),
            0.0
        );
        t.observe(Some(248), Some(Weather::Clouds), 35.0);
        assert!((t.w() - 0.5).abs() < EPS);
    }

    #[test]
    fn a_zone_change_or_an_unknown_weather_snaps() {
        let clouds = crate::weather::weather_type_fourcc(Some(Weather::Clouds));
        let mut t = WeatherTransition::default();
        t.observe(Some(248), Some(Weather::Sunshine), 0.0);
        t.observe(Some(248), Some(Weather::Clouds), 1.0);
        assert!(t.is_transitioning());
        t.observe(Some(249), Some(Weather::Clouds), 2.0);
        assert!(!t.is_transitioning());
        assert_eq!(t.weights().collect::<Vec<_>>(), vec![(clouds, 1.0)]);

        // The session clears the weather on a zone change; the next zone's first
        // weather arrives into an unknown sky.
        t.observe(Some(250), None, 3.0);
        t.observe(Some(250), Some(Weather::Sunshine), 4.0);
        assert!(!t.is_transitioning());
    }
}
