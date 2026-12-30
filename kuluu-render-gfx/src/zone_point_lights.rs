#![cfg(not(target_arch = "wasm32"))]

use bevy::{app::PluginGroupBuilder, prelude::*};
use ffxi_dat::{
    chunk::{walk_tree, Chunk, ChunkNode},
    generator::{Generator, PointLightDef, PointLightFade, PointLightTrack},
    kind::ChunkKind,
    mzb,
    particle_gen::KeyFrameTrack,
    weather::{WeatherTypeId, WEATHER_TYPE_FALLBACK},
};
use kuluu_snapshot::Vec3 as WireVec3;

use kuluu_render_core::components::InGameEntity;
use kuluu_render_core::coords::mzb_to_bevy;
use kuluu_render_core::frame_clock::ROUTINE_FPS;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::view_camera::ZoneViewCamera;

mod lamp_shadow_schedule;

const FAITHFUL_LIGHT_INTENSITY: f32 = 25_000.0;

// The directory whose children hold a zone's generators of one weather each.
const WEAT_DIR: [u8; 4] = *b"weat";

// The reference does not draw an element whose alpha factor is below this, so its lamp is not
// written (docs/charts/world-render-zone-light-tracks.md).
const WEATHER_WEIGHT_GATE: f32 = 0.01;

// FFXiMain.dll retail-2026-09 RVA 0x178610 InitLight zeroes Attenuation0/1.
const SCENE_LIGHT_CONST_ATTEN: f32 = 0.0;

// Synthetic enhancement: this hand-tuned waveform has no validated reference
// counterpart. Keep it separate from authored light evaluation.
const LAMP_FLICKER_BASE: f32 = 0.90;
const LAMP_FLICKER_SLOW_AMP: f32 = 0.07;
const LAMP_FLICKER_SLOW_RATE: f32 = 7.3;
const LAMP_FLICKER_FAST_AMP: f32 = 0.03;
const LAMP_FLICKER_FAST_RATE: f32 = 23.3;
// De-syncs neighbouring lamps so a room full of lights doesn't pulse in unison.
const LAMP_FLICKER_PHASE_STRIDE: f32 = 1.7;

pub fn lamp_flicker(t: f32, seed: f32) -> f32 {
    LAMP_FLICKER_BASE
        + LAMP_FLICKER_SLOW_AMP * (t * LAMP_FLICKER_SLOW_RATE + seed).sin()
        + LAMP_FLICKER_FAST_AMP
            * (t * LAMP_FLICKER_FAST_RATE + seed * LAMP_FLICKER_PHASE_STRIDE).sin()
}

/// The stage in which an enhancement changes the evaluated lamp values. Every consumer of
/// [`ActiveSceneLights`] runs after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct LampModulation;

/// Flickers the evaluated lamp values while flicker is selected. Omission preserves steady
/// lamps, shadows, and stored preferences.
pub struct EnhancedLampFlickerPlugin;

impl Plugin for EnhancedLampFlickerPlugin {
    fn build(&self, app: &mut App) {
        crate::graphics::enhanced::register_owner(
            app,
            crate::graphics::enhanced::EnhancedLever::LampFlicker,
        );
        app.add_systems(
            Update,
            apply_lamp_flicker
                .in_set(LampModulation)
                .run_if(resource_exists::<ActiveSceneLights>),
        );
    }
}

/// [`build_active_scene_lights`] rewrites every value each frame, so the change never
/// accumulates.
fn apply_lamp_flicker(
    settings: crate::graphics::enhanced::GraphicsLevers,
    time: Res<bevy::time::Time>,
    mut active: ResMut<ActiveSceneLights>,
) {
    if !settings.lamp_flicker() || active.lights.is_empty() {
        return;
    }
    let seconds = time.elapsed_secs_wrapped();
    for (index, light) in active.lights.iter_mut().enumerate() {
        light.color *= lamp_flicker(seconds, index as f32);
    }
}

/// Point-light shadows of the Lamp Shadows row. Without this plugin the shared light
/// systems draw lamps without shadow maps, and the row reads N/A.
pub struct EnhancedPointShadowsPlugin;

impl Plugin for EnhancedPointShadowsPlugin {
    fn build(&self, app: &mut App) {
        crate::graphics::enhanced::register_owner(
            app,
            crate::graphics::enhanced::EnhancedLever::PointShadows,
        );
    }
}

/// The soft blend of the authored lamp glow sprites. The particle material reads the lever;
/// without this plugin the sprites keep their authored blend and the row reads N/A.
pub struct EnhancedSoftGlowPlugin;

impl Plugin for EnhancedSoftGlowPlugin {
    fn build(&self, app: &mut App) {
        crate::graphics::enhanced::register_owner(
            app,
            crate::graphics::enhanced::EnhancedLever::SoftLampGlow,
        );
    }
}

/// Existing lighting, CPU light clustering, the lamp shadow schedule, and the optional
/// enhancements. Disable an enhancement plugin on the builder to omit it.
pub struct ZoneLightingPlugins;

impl PluginGroup for ZoneLightingPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(ZonePointLightsPlugin)
            .add(crate::light_clustering::CpuLightClusteringPlugin)
            .add(lamp_shadow_schedule::LampShadowSchedulePlugin)
            .add(EnhancedLampFlickerPlugin)
            .add(EnhancedPointShadowsPlugin)
            .add(EnhancedSoftGlowPlugin)
    }
}
/// No Generator chunk defines this light, so no MZB chunk can bind it. Zone
/// FourCCs are never 0 (`LightID == 0` is retail's empty pool slot,
/// ZoneRenderer.cpp ZoneRenderer::GetOrAllocateLight).
pub const UNAUTHORED_LIGHT_ID: mzb::LightId = 0;

/// Theta, range, colour and position over the lives of the elements that carry a light, one element
/// after another (docs/zone-light-life-track-static-read-implement-d433-w336-20261228.json,
/// docs/zone-light-position-track-static-read-20261228.json).
#[derive(Debug, Clone)]
pub struct LightLife {
    theta: Option<std::sync::Arc<KeyFrameTrack>>,
    theta_multiplier: Option<std::sync::Arc<KeyFrameTrack>>,
    range: Option<std::sync::Arc<KeyFrameTrack>>,
    position: [Option<std::sync::Arc<KeyFrameTrack>>; 3],
    /// Red, green and blue.
    color: [Option<std::sync::Arc<KeyFrameTrack>>; 3],
    /// The authored colour bytes as fractions of 255, the scale of the colour tracks.
    base_color: [f32; 3],
    base_theta: f32,
    base_range: f32,
    range_multiplier: f32,
    frames: f32,
    repeat: Option<f32>,
}

impl LightLife {
    /// None for a light without a life, or whose theta track `find` does not know.
    pub fn new<'a>(
        def: &PointLightDef,
        find: impl Fn([u8; 4]) -> Option<&'a KeyFrameTrack>,
    ) -> Option<Self> {
        let life = def.life?;
        let bind = |track: PointLightTrack| {
            let mut keys = find(track.id)?.clone();
            keys.curve = track.curve;
            Some(std::sync::Arc::new(keys))
        };
        Some(Self {
            theta: match life.theta {
                Some(track) => Some(bind(track)?),
                None => None,
            },
            theta_multiplier: life.theta_multiplier.and_then(bind),
            range: life.range.and_then(bind),
            position: life.position.map(|track| track.and_then(bind)),
            color: life.color.map(|track| track.and_then(bind)),
            base_color: byte_fractions(def),
            base_theta: def.base_theta,
            base_range: def.base_range,
            range_multiplier: def.range_multiplier,
            frames: life.frames,
            repeat: life.repeat,
        })
    }

    /// Takes the authored values from `def`, for an element whose parent set them.
    pub fn rebase(&mut self, def: &PointLightDef) {
        self.base_color = byte_fractions(def);
        self.base_theta = def.base_theta;
        self.base_range = def.base_range;
    }

    /// Theta and range before their multipliers, `age` routine frames after the first element
    /// starts. None while no element lives. The authored value stands in for the first key of
    /// its track in every life.
    pub fn at(&self, age: f64) -> Option<(f32, f32)> {
        let fraction = self.fraction(age)?;
        let theta = self.theta.as_ref().map_or(self.base_theta, |track| {
            track.sample_from(fraction, Some(self.base_theta))
        });
        let range = self.range.as_ref().map_or(self.base_range, |track| {
            track.sample_from(fraction, Some(self.base_range))
        });
        Some((theta, range))
    }

    /// How far the living element is from the authored position, in Bevy axes. The first key
    /// of a position track reads as 0.
    pub fn offset(&self, age: f64) -> Vec3 {
        let [x, y, z] = self.dat_offset(age);
        mzb_to_bevy(WireVec3 { x, y, z })
    }

    /// [`Self::offset`] in DAT axes.
    pub fn dat_offset(&self, age: f64) -> [f32; 3] {
        let Some(fraction) = self.fraction(age) else {
            return [0.0; 3];
        };
        std::array::from_fn(|axis| {
            self.position[axis]
                .as_ref()
                .map_or(0.0, |track| track.sample_from(fraction, Some(0.0)))
        })
    }

    /// `age`, or the last whole frame of the element when its life is over.
    pub fn last_age(&self, age: f64) -> f64 {
        if self.ended(age) {
            f64::from((self.frames - 1.0).max(0.0))
        } else {
            age
        }
    }

    /// The multiplier of theta that a track sets, in place of the authored one. The first key
    /// keeps its value in the file. None without such a track, or while no element lives.
    pub fn theta_multiplier(&self, age: f64) -> Option<f32> {
        let fraction = self.fraction(age)?;
        Some(self.theta_multiplier.as_ref()?.sample(fraction))
    }

    /// Replaces the channels of `color` that a track drives, while an element lives. The authored
    /// channel stands in for the first key.
    pub fn tint(&self, age: f64, color: &mut Vec3) {
        let Some(fraction) = self.fraction(age) else {
            return;
        };
        for (channel, track) in self.color.iter().enumerate() {
            if let Some(track) = track {
                color[channel] = track_light_channel(
                    track.sample_from(fraction, Some(self.base_color[channel])),
                );
            }
        }
    }

    /// The part of its life that the living element has passed.
    fn fraction(&self, age: f64) -> Option<f32> {
        Some(self.element_age(age)? / self.frames)
    }

    /// Routine frames since the living element was born or renewed.
    pub fn element_age(&self, age: f64) -> Option<f32> {
        let age = self.repeat.map_or(age, |r| age.rem_euclid(f64::from(r))) as f32;
        (age < self.frames).then_some(age)
    }

    pub fn ended(&self, age: f64) -> bool {
        self.repeat.is_none() && age >= f64::from(self.frames)
    }
}

/// The authored colour bytes of `def` as fractions of 255.
fn byte_fractions(def: &PointLightDef) -> [f32; 3] {
    std::array::from_fn(|i| def.authored_color[i] * 128.0 / 255.0)
}

#[derive(Debug, Clone)]
pub struct ZonePointLight {
    /// FourCC of the Generator chunk that defines this light — the `LightID` an
    /// MZB chunk binding names; [`UNAUTHORED_LIGHT_ID`] for a light no zone
    /// authors.
    pub light_id: mzb::LightId,

    pub world_pos: Vec3,

    pub color: Vec3,

    pub range: f32,

    pub attenuation: f32,
    pub theta_track: Option<std::sync::Arc<ffxi_dat::particle_gen::KeyFrameTrack>>,
    pub theta_multiplier: f32,
    /// Time-of-day red, green and blue tracks; each replaces its channel of `color`.
    pub color_tracks: [Option<std::sync::Arc<ffxi_dat::particle_gen::KeyFrameTrack>>; 3],
    pub fade: PointLightFade,
    /// Replaces theta, the range and the colour, and moves a light that runs from the load of
    /// its file.
    pub life: Option<LightLife>,
    /// Set for a generator in a weather directory of its file. The light is in the scene only
    /// while a weather of the sky reads that set.
    pub weather: Option<LightWeather>,
    /// Read by the key-drive light census only.
    pub element: LightElement,
}

/// Where the element of a light comes from and how old it is.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LightElement {
    /// The directory of its generator, zeros for a light that no zone authors.
    pub directory: [u8; 4],
    /// Routine frames since the element was born or renewed. None for one without a life track.
    pub age: Option<f32>,
}

/// The weather directory that holds a light, and every weather directory of the same file.
#[derive(Debug, Clone)]
pub struct LightWeather {
    set: WeatherTypeId,
    file_sets: std::sync::Arc<[WeatherTypeId]>,
    /// What scales theta, 1 for a light that does not take the weather weight.
    weight: f32,
}

/// The newest weather of the sky that reads the set of a light.
#[derive(Debug, Clone, Copy, PartialEq)]
struct SetWeather {
    /// Its place among the weathers that the file of the light can read, 0 the newest.
    rank: usize,
    weight: f32,
}

impl LightWeather {
    /// None while no weather of `sky`, the target first, reads this light's set. A file takes no
    /// part in a change to a weather it cannot read, so its newest weather then stays at full.
    fn share(&self, sky: &[(WeatherTypeId, f32)]) -> Option<SetWeather> {
        if sky.is_empty() {
            return (read_set(&self.file_sets, WEATHER_TYPE_FALLBACK) == Some(self.set)).then_some(
                SetWeather {
                    rank: 0,
                    weight: 1.0,
                },
            );
        }
        let (rank, (place, weight)) = sky
            .iter()
            .enumerate()
            .filter_map(|(place, &(weather, weight))| {
                read_set(&self.file_sets, weather).map(|set| (set, place, weight))
            })
            .enumerate()
            .find_map(|(rank, (set, place, weight))| {
                (set == self.set).then_some((rank, (place, weight)))
            })?;
        let weight = if rank == 0 && place > 0 { 1.0 } else { weight };
        // An older weather without weight is gone.
        (rank == 0 || weight > 0.0).then_some(SetWeather { rank, weight })
    }
}

#[derive(Resource, Default)]
pub struct ZonePointLights {
    pub file_id: Option<u32>,
    pub sub_area_file_id: Option<u32>,
    pub lights: Vec<ZonePointLight>,
}

/// Per-frame feed of the faithful Generator lights the FFXI custom materials
/// (zone geometry + skinned actors) consume, in the shared shader convention;
/// each keeps its `light_id`, so a chunk's authored binding resolves against
/// this list.
#[derive(Resource, Default)]
pub struct ActiveSceneLights {
    pub lights: Vec<ZonePointLight>,
}

/// Zone lights that a running routine drives. Each replaces the static light of its
/// `light_id`, or adds one where the zone's static set holds none.
#[derive(Resource, Default)]
pub struct RoutineDrivenLights {
    pub lights: Vec<ZonePointLight>,
}

/// The host time at which the auto-run lights of a zone file started.
#[derive(Default)]
pub struct LightsStart {
    file_id: Option<u32>,
    secs: f64,
    /// When the generators of each weather set in the sky started.
    weather_secs: std::collections::HashMap<WeatherTypeId, f64>,
}

impl LightsStart {
    /// Routine frames since the lights of `file_id` started.
    fn age(&mut self, file_id: Option<u32>, now: f64) -> f64 {
        if self.file_id != file_id {
            *self = Self {
                file_id,
                secs: now,
                ..Self::default()
            };
        }
        (now - self.secs) * f64::from(ROUTINE_FPS)
    }

    /// Routine frames since the lights of `set` started. A set that stays in the sky keeps its
    /// running generators, also when a newer weather takes it over.
    fn weather_age(&mut self, set: WeatherTypeId, now: f64) -> f64 {
        (now - *self.weather_secs.entry(set).or_insert(now)) * f64::from(ROUTINE_FPS)
    }
}

/// The `weat` set a file reads for `weather`: its own, else the fallback set.
fn read_set(sets: &[WeatherTypeId], weather: WeatherTypeId) -> Option<WeatherTypeId> {
    [weather, WEATHER_TYPE_FALLBACK]
        .into_iter()
        .find(|set| sets.contains(set))
}

/// Theta of a weather light follows the fade of [`crate::weather_transition::WeatherTransition`]
/// when its generator takes the weight; otherwise its set stays at full until its weather is
/// gone. Two sets of one file name their lamps alike and the reference has one lamp for each
/// name. The newer set holds it here; which one writes it there is not observed.
pub fn build_active_scene_lights(
    (time, mut start, transition): (
        Option<Res<bevy::time::Time>>,
        Local<LightsStart>,
        Option<Res<crate::weather_transition::WeatherTransition>>,
    ),
    faithful: Res<ZonePointLights>,
    driven: Option<Res<RoutineDrivenLights>>,
    vana_clock: Res<kuluu_render_core::vana_time::VanaClock>,
    cameras: Query<&GlobalTransform, With<ZoneViewCamera>>,
    mut active: ResMut<ActiveSceneLights>,
) {
    let eye = cameras.iter().next().map(GlobalTransform::translation);
    let day = kuluu_render_core::vana_time::full_day_fraction(vana_clock.earth_unix_now());
    let now = time.map_or(0.0, |time| time.elapsed_secs_f64());
    let age = start.age(faithful.file_id, now);
    let sky: Vec<(WeatherTypeId, f32)> = transition.iter().flat_map(|t| t.weights()).collect();
    let source = faithful.lights.as_slice();
    let driven = driven.as_deref().map_or(&[][..], |d| d.lights.as_slice());
    // A zone can drive over a hundred lights, so each one is found by its id.
    let mut driven_by_id = std::collections::HashMap::with_capacity(driven.len());
    for light in driven {
        driven_by_id.entry(light.light_id).or_insert(light);
    }
    let mut sets_in_sky = std::collections::HashSet::new();
    // The newest weather rank that draws each weather lamp.
    let mut lamp_ranks = std::collections::HashMap::new();
    let mut in_scene: Vec<(&ZonePointLight, Option<SetWeather>)> = Vec::new();
    for light in source {
        let Some(weather) = &light.weather else {
            in_scene.push((light, None));
            continue;
        };
        let Some(mut share) = weather.share(&sky) else {
            continue;
        };
        sets_in_sky.insert(weather.set);
        if !light.fade.weather_weighted {
            share.weight = 1.0;
        } else if share.weight < WEATHER_WEIGHT_GATE {
            if share.rank == 0 {
                continue;
            }
            // An older lamp keeps its last values below the gate.
            share.weight = WEATHER_WEIGHT_GATE;
        }
        let rank = lamp_ranks.entry(light.light_id).or_insert(share.rank);
        *rank = share.rank.min(*rank);
        in_scene.push((light, Some(share)));
    }
    start
        .weather_secs
        .retain(|set, _| sets_in_sky.contains(set));
    in_scene.retain(|(light, share)| {
        share.is_none_or(|share| lamp_ranks.get(&light.light_id) == Some(&share.rank))
    });
    let mut authored = std::collections::HashSet::new();
    if !driven.is_empty() {
        authored.extend(in_scene.iter().map(|(light, _)| light.light_id));
    }
    let merged = in_scene
        .into_iter()
        .map(|(light, share)| match driven_by_id.get(&light.light_id) {
            Some(driven) => (*driven, None),
            None => (light, share),
        })
        .chain(
            driven
                .iter()
                .filter(|d| !authored.contains(&d.light_id))
                .map(|light| (light, None)),
        );
    let mut changed = false;
    {
        let target = &mut active.bypass_change_detection().lights;
        let mut count = 0;
        for (index, (light, share)) in merged.enumerate() {
            let age = light
                .weather
                .as_ref()
                .map_or(age, |weather| start.weather_age(weather.set, now));
            let mut evaluated = light.evaluate(day, age, eye);
            if let Some(share) = share {
                evaluated.weigh(share.weight);
            }
            if let Some(old) = target.get_mut(index) {
                changed |= old.light_id != evaluated.light_id
                    || old.world_pos != evaluated.world_pos
                    || old.color != evaluated.color
                    || old.range != evaluated.range
                    || old.attenuation != evaluated.attenuation
                    || old.weather_weight() != evaluated.weather_weight();
                *old = evaluated;
            } else {
                target.push(evaluated);
                changed = true;
            }
            count = index + 1;
        }
        changed |= target.len() != count;
        target.truncate(count);
    }
    if changed {
        active.set_changed();
    }
}

impl ZonePointLight {
    /// Scales theta by the weight of its weather. The colour and the range stay.
    fn weigh(&mut self, weight: f32) {
        if let Some(weather) = &mut self.weather {
            weather.weight = weight;
        }
        if self.color != Vec3::ZERO {
            self.attenuation /= weight;
        }
    }

    fn weather_weight(&self) -> f32 {
        self.weather.as_ref().map_or(1.0, |weather| weather.weight)
    }

    /// A light behind its camera fade holds still at its authored position, so its tracks
    /// touch no material.
    fn evaluate(&self, day: f32, age: f64, eye: Option<Vec3>) -> Self {
        let moved = self
            .life
            .as_ref()
            .map_or(self.world_pos, |life| self.world_pos + life.offset(age));
        if eye.is_some_and(|eye| self.fade.factor(eye.distance(moved)) <= 0.0) {
            let mut light = self.clone();
            light.set_theta(0.0);
            return light;
        }
        let mut light = self.at_time(day).at_age(age);
        light.world_pos = moved;
        if let Some(life) = &self.life {
            light.element.age = life.element_age(age);
        }
        light.seen_from(eye)
    }

    fn at_age(mut self, age: f64) -> Self {
        if let Some(life) = &self.life {
            let (theta, range) = life.at(age).unwrap_or_default();
            let range_multiplier = life.range_multiplier;
            let theta_multiplier = life.theta_multiplier(age).unwrap_or(self.theta_multiplier);
            // A light with a time-of-day theta keeps it over a life that drives other values, and
            // stays black at the hours when that theta is 0.
            if self.theta_track.is_none() {
                life.tint(age, &mut self.color);
                self.set_theta(theta * theta_multiplier);
            } else if self.color != Vec3::ZERO {
                life.tint(age, &mut self.color);
            }
            self.range = (range * range_multiplier).max(0.0);
        }
        self
    }

    fn set_theta(&mut self, theta: f32) {
        if theta > 0.0 {
            self.attenuation = theta.recip();
        } else {
            self.color = Vec3::ZERO;
            self.attenuation = 1.0;
        }
    }

    fn at_time(&self, day: f32) -> Self {
        let mut light = self.clone();
        for (channel, track) in self.color_tracks.iter().enumerate() {
            if let Some(track) = track {
                light.color[channel] = track_light_channel(track.sample(day));
            }
        }
        if let Some(track) = &self.theta_track {
            light.set_theta(track.sample(day).max(0.0) * self.theta_multiplier);
        }
        light
    }

    /// The light as its camera-distance fade leaves it. The fade scales theta, so the colour and
    /// the range stay until theta is 0.
    fn seen_from(mut self, eye: Option<Vec3>) -> Self {
        let Some(eye) = eye.filter(|_| self.color != Vec3::ZERO) else {
            return self;
        };
        let factor = self.fade.factor(eye.distance(self.world_pos));
        if factor > 0.0 {
            self.attenuation /= factor;
        } else {
            self.set_theta(0.0);
        }
        self
    }
}

// A track value is a fraction of the colour byte, truncated as the particle updater stores it.
// The light then reads that byte as byte / 128, like the static 0x16 colour.
fn track_light_channel(value: f32) -> f32 {
    (value.clamp(0.0, 1.0) * 255.0).floor() / 128.0
}

use crate::skinned_ffxi_material::MAX_POINT_LIGHTS;

pub type PointLightArrays = (
    [Vec4; MAX_POINT_LIGHTS],
    [Vec4; MAX_POINT_LIGHTS],
    [Vec4; MAX_POINT_LIGHTS],
);

/// Pack the selected lights into the `(point_pos, point_color, point_atten)`
/// arrays of `FfxiLightingUniform`. `point_color.w` carries range (the shader
/// treats zero-range slots as empty); `point_atten` is
/// `(const, linear, quad, _)`. Excess beyond `MAX_POINT_LIGHTS` is dropped.
pub(crate) fn pack_point_light_arrays<'a>(
    selected: impl Iterator<Item = &'a ZonePointLight>,
) -> PointLightArrays {
    let mut point_pos = [Vec4::ZERO; MAX_POINT_LIGHTS];
    let mut point_color = [Vec4::ZERO; MAX_POINT_LIGHTS];
    let mut point_atten = [Vec4::ZERO; MAX_POINT_LIGHTS];
    for (slot, l) in selected.take(MAX_POINT_LIGHTS).enumerate() {
        point_pos[slot] = l.world_pos.extend(0.0);
        point_color[slot] = l.color.extend(l.range);
        point_atten[slot] = Vec4::new(SCENE_LIGHT_CONST_ATTEN, 0.0, l.attenuation, 0.0);
    }
    (point_pos, point_color, point_atten)
}

/// The chunk's authored light slots as indices into `lights`, in binding order.
///
/// Retail's chunk binding names a `LightID`, and a slot whose light the zone
/// never defines is left disabled (ZoneRenderer.cpp ZoneRenderer::UpdateBlockLightSettings `managedLight ==
/// nullptr`), so an unmatched FourCC drops out rather than shifting the rest.
/// Never yields more than [`mzb::LIGHT_REFERENCE_COUNT`] — retail's four D3D
/// slots — however many slots the shader uniform carries.
pub fn authored_point_light_indices(
    lights: &[ZonePointLight],
    authored: &[Option<mzb::LightId>; mzb::LIGHT_REFERENCE_COUNT],
) -> Vec<u32> {
    authored
        .iter()
        .flatten()
        .filter(|id| **id != UNAUTHORED_LIGHT_ID)
        .filter_map(|id| {
            lights
                .iter()
                .position(|l| l.light_id == *id)
                .map(|i| i as u32)
        })
        .collect()
}

// research/XIClient/src/XIClient/source/Rendering/ZoneRenderer.cpp UpdateBlockLightSettings.
pub fn terrain_point_light_indices(
    lights: &[ZonePointLight],
    authored: &[Option<mzb::LightId>; mzb::LIGHT_REFERENCE_COUNT],
) -> Vec<u32> {
    const ACTOR_ONLY_PREFIX: u8 = b'c';
    let eligible = authored.map(|id| id.filter(|id| id.to_le_bytes()[0] != ACTOR_ONLY_PREFIX));
    authored_point_light_indices(lights, &eligible)
}

/// Pick the `count` nearest in-range lights to `pos` (`count` clamped to
/// `MAX_POINT_LIGHTS`), as indices into `lights`. The fallback for zones that
/// ship no authored binding table, and for the `//lights` emitters no zone
/// authors; the caller may cache the selection while the light set and the actor
/// hold still, repacking live colors per frame via [`point_light_arrays_for`].
pub fn nearest_point_light_indices(pos: Vec3, lights: &[ZonePointLight], count: usize) -> Vec<u32> {
    let count = count.min(MAX_POINT_LIGHTS);
    let mut nearest = [(f32::INFINITY, 0u32); MAX_POINT_LIGHTS];
    let mut len = 0;
    for (i, l) in lights.iter().enumerate() {
        let d2 = pos.distance_squared(l.world_pos);
        if d2 > l.range * l.range {
            continue;
        }
        if len < count {
            nearest[len] = (d2, i as u32);
            len += 1;
        } else if count == 0 || d2 >= nearest[count - 1].0 {
            continue;
        } else {
            nearest[count - 1] = (d2, i as u32);
        }
        let mut slot = len - 1;
        while slot > 0 && nearest[slot].0 < nearest[slot - 1].0 {
            nearest.swap(slot, slot - 1);
            slot -= 1;
        }
    }
    nearest[..len].iter().map(|&(_, i)| i).collect()
}

pub fn point_light_arrays_for(lights: &[ZonePointLight], indices: &[u32]) -> PointLightArrays {
    pack_point_light_arrays(indices.iter().filter_map(|&i| lights.get(i as usize)))
}

/// The point light that lights an actor most, as the reference ranks them.
#[derive(Debug, Clone, Copy)]
pub struct StrongestPointLight<'a> {
    pub light: &'a ZonePointLight,
    /// Unit vector from the actor toward the light.
    pub direction: Vec3,
    /// One over the attenuated squared distance.
    pub strength: f32,
}

// FFXiMain.dll retail-2026-09 RVA 0xCB698 keeps one point light.
pub fn strongest_point_light<'a>(
    pos: Vec3,
    lights: &'a [ZonePointLight],
    indices: &[u32],
) -> Option<StrongestPointLight<'a>> {
    const MIN_ATTENUATION_DENOMINATOR: f32 = 0.0001;
    let mut strongest: Option<StrongestPointLight<'a>> = None;
    for &index in indices {
        let Some(light) = lights.get(index as usize) else {
            continue;
        };
        let offset = light.world_pos - pos;
        let distance_sq = offset.length_squared();
        if light.range <= 0.0 || distance_sq > light.range * light.range {
            continue;
        }
        let strength = (distance_sq * light.attenuation)
            .max(MIN_ATTENUATION_DENOMINATOR)
            .recip();
        if strongest.is_none_or(|best| strength > best.strength) {
            strongest = Some(StrongestPointLight {
                light,
                direction: offset.normalize_or_zero(),
                strength,
            });
        }
    }
    strongest
}

/// Positions of a floor's lamp list whose lamp can lay a ground shadow. The reference's shadow
/// selection (0x100CB4E0, game 30261102_0) holds the sun or moon light first and the four floor
/// lamps after it, then looks for the winner among the first four of those records only. A lamp in
/// the fourth floor position is not found, and the sun or moon light is taken.
const SHADOW_LAMP_POSITIONS: usize = 3;

/// Whether `lamp`, the strongest light over `floor`, can lay the ground shadow. It still lights
/// the body when it cannot, and no weaker lamp takes the shadow in its place.
pub fn floor_lamp_lays_shadow(
    floor: &[Option<mzb::LightId>; mzb::LIGHT_REFERENCE_COUNT],
    lamp: mzb::LightId,
) -> bool {
    floor[..SHADOW_LAMP_POSITIONS].contains(&Some(lamp))
}

// FFXiMain.dll retail-2026-09 RVA 0xCB845 converts the kept point light to directional.
pub fn actor_directional_point_light(
    pos: Vec3,
    lights: &[ZonePointLight],
    indices: &[u32],
) -> PointLightArrays {
    const DIRECTIONAL_RANGE_MARKER: f32 = -1.0;
    let mut positions = [Vec4::ZERO; MAX_POINT_LIGHTS];
    let mut colors = [Vec4::ZERO; MAX_POINT_LIGHTS];
    if let Some(best) = strongest_point_light(pos, lights, indices) {
        positions[0] = best.direction.extend(0.0);
        colors[0] = (best.light.color * best.strength).extend(DIRECTIONAL_RANGE_MARKER);
    }
    (positions, colors, [Vec4::ZERO; MAX_POINT_LIGHTS])
}

pub fn nearest_point_light_arrays(
    pos: Vec3,
    lights: &[ZonePointLight],
    count: usize,
) -> PointLightArrays {
    point_light_arrays_for(lights, &nearest_point_light_indices(pos, lights, count))
}

impl ZonePointLights {
    fn refresh(
        &mut self,
        main: Option<u32>,
        active_sub_area: Option<u32>,
        mut load: impl FnMut(u32) -> Vec<ZonePointLight>,
    ) {
        let interior = main.and(active_sub_area.map(ffxi_dat::sub_area::sub_area_file_id));
        if self.file_id == main && self.sub_area_file_id == interior {
            return;
        }
        self.file_id = main;
        self.sub_area_file_id = interior;
        self.lights.clear();
        for file_id in [main, interior].into_iter().flatten() {
            self.lights.extend(load(file_id));
        }
    }
}

type Tracks<'a> = std::collections::HashMap<
    ([u8; 4], [u8; 4]),
    std::sync::Arc<ffxi_dat::particle_gen::KeyFrameTrack>,
>;

// Directory-first track linking: a generator binds the first track of that name in its own
// directory, then the file's first.
fn point_lights_from_dat(bytes: &[u8]) -> Vec<ZonePointLight> {
    let tree = walk_tree(bytes);
    let mut by_dir = Tracks::new();
    let mut by_name = std::collections::HashMap::new();
    visit_chunks(&tree, &mut Vec::new(), &mut |path, chunk| {
        let dir = innermost(path);
        if chunk.kind == ChunkKind::KeyFrame as u8 {
            let track =
                std::sync::Arc::new(ffxi_dat::particle_gen::KeyFrameTrack::parse(chunk.data));
            by_dir.entry((dir, chunk.name)).or_insert(track.clone());
            by_name.entry(chunk.name).or_insert(track);
        }
    });
    let file_sets: std::sync::Arc<[WeatherTypeId]> = weather_sets(&tree).into();
    let mut lights = Vec::new();
    visit_chunks(&tree, &mut Vec::new(), &mut |path, chunk| {
        let dir = innermost(path);
        if ChunkKind::from_u8(chunk.kind) != Some(ChunkKind::Generator) {
            return;
        }
        let Ok(Some(pl)) = Generator::parse_point_light(chunk.data) else {
            return;
        };
        if pl.range <= 0.0 {
            return;
        }
        let track = |id: Option<[u8; 4]>| {
            id.and_then(|id| by_dir.get(&(dir, id)).or_else(|| by_name.get(&id)))
                .cloned()
        };
        let life = LightLife::new(&pl, |id| {
            by_dir
                .get(&(dir, id))
                .or_else(|| by_name.get(&id))
                .map(|track| &**track)
        });
        let world_pos = mzb_to_bevy(WireVec3 {
            x: pl.base_position[0],
            y: pl.base_position[1],
            z: pl.base_position[2],
        });
        lights.push(ZonePointLight {
            light_id: u32::from_le_bytes(chunk.name),
            world_pos,
            color: Vec3::new(pl.color[0], pl.color[1], pl.color[2]),
            range: pl.range,
            attenuation: pl.attenuation,
            theta_track: track(pl.theta_track),
            theta_multiplier: pl.theta_multiplier,
            color_tracks: pl.color_tracks.map(track),
            fade: pl.fade,
            life: life.filter(|_| pl.auto_run),
            weather: path
                .windows(2)
                .find(|pair| pair[0] == WEAT_DIR)
                .map(|pair| LightWeather {
                    set: pair[1],
                    file_sets: file_sets.clone(),
                    weight: 1.0,
                }),
            element: LightElement {
                directory: dir,
                age: None,
            },
        });
    });
    lights
}

/// The names of the weather directories of a zone file, those without a light too.
fn weather_sets(tree: &ChunkNode<'_>) -> Vec<WeatherTypeId> {
    let mut sets = Vec::new();
    visit_chunks(tree, &mut Vec::new(), &mut |path, chunk| {
        if chunk.kind == ChunkKind::Rmp as u8 && path.last() == Some(&WEAT_DIR) {
            sets.push(chunk.name);
        }
    });
    sets
}

/// The name of the directory a chunk sits in, zeros at the top of the file.
fn innermost(path: &[[u8; 4]]) -> [u8; 4] {
    path.last().copied().unwrap_or_default()
}

/// Calls `visit` with every chunk below `node` and the names of the directories that hold it,
/// outermost first.
fn visit_chunks<'a>(
    node: &ChunkNode<'a>,
    path: &mut Vec<[u8; 4]>,
    visit: &mut impl FnMut(&[[u8; 4]], &Chunk<'a>),
) {
    for child in &node.children {
        visit(path, &child.chunk);
        let is_dir = child.chunk.kind == ChunkKind::Rmp as u8;
        if is_dir {
            path.push(child.chunk.name);
        }
        visit_chunks(child, path, visit);
        if is_dir {
            path.pop();
        }
    }
}

fn load_zone_point_lights(
    scene_state: Res<SceneState>,
    activation: Option<Res<crate::sub_area_activation::SubAreaActivation>>,
    mut store: ResMut<ZonePointLights>,
    dats: Res<crate::zone_dat::ZoneDats>,
    dat_root: Res<kuluu_render_core::dat_root::SharedDatRoot>,
) {
    let Some(root) = dat_root.get() else {
        return;
    };
    let current = kuluu_render_core::snapshot::effective_zone_file_id(&scene_state.snapshot);
    let interior = activation.as_deref().and_then(|a| a.active());
    let interior_file = current.and(interior.map(ffxi_dat::sub_area::sub_area_file_id));
    if store.file_id == current && store.sub_area_file_id == interior_file {
        return;
    }
    let std::task::Poll::Ready(dat) = dats.poll(current) else {
        if store.file_id.is_some() || !store.lights.is_empty() {
            store.refresh(None, None, |_| Vec::new());
        }
        return;
    };
    let _work = crate::zone_dat::MainThreadWork::start("zone_point_lights", current);
    store.refresh(current, interior, |file_id| {
        let lights = if Some(file_id) == current {
            dat.as_ref()
                .map(|dat| point_lights_from_dat(dat.bytes()))
                .unwrap_or_default()
        } else {
            root.resolve(file_id)
                .ok()
                .and_then(|loc| std::fs::read(loc.path_under(root)).ok())
                .map(|bytes| point_lights_from_dat(&bytes))
                .unwrap_or_default()
        };
        info!(file_id, count = lights.len(), "loaded zone point lights");
        lights
    });
}

#[derive(Component)]
struct FaithfulZoneLight {
    index: usize,
}

fn sync_faithful_zone_light_entities(
    mut commands: Commands,
    store: Res<ZonePointLights>,
    existing: Query<Entity, With<FaithfulZoneLight>>,
) {
    if !store.is_changed() {
        return;
    }
    for e in &existing {
        commands.entity(e).try_despawn();
    }
    for (index, l) in store.lights.iter().enumerate() {
        commands.spawn((
            FaithfulZoneLight { index },
            InGameEntity,
            PointLight {
                range: l.range,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(l.world_pos),
            Visibility::Hidden,
        ));
    }
}

fn animate_faithful_zone_lights(
    active: Res<ActiveSceneLights>,
    settings: crate::graphics::enhanced::GraphicsLevers,
    mut q: Query<(
        &FaithfulZoneLight,
        &mut PointLight,
        &mut Visibility,
        Option<&mut Transform>,
    )>,
) {
    let enhanced = settings.point_shadows();
    for (source, mut pl, mut vis, transform) in &mut q {
        let Some(light) = active.lights.get(source.index) else {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        };
        // The point shadow lookup matches this translation to the packed light position.
        if let Some(mut transform) = transform {
            if transform.translation != light.world_pos {
                transform.translation = light.world_pos;
            }
        }
        let peak = light.color.max_element();
        let hue = if peak > 0.0 {
            light.color / peak
        } else {
            Vec3::ZERO
        };
        let color = Color::linear_rgb(hue.x, hue.y, hue.z);
        let intensity = FAITHFUL_LIGHT_INTENSITY * peak * light.weather_weight();
        // A changed PointLight makes Bevy rebuild that light's shadow frusta.
        if pl.color != color || pl.intensity != intensity || pl.range != light.range {
            pl.color = color;
            pl.intensity = intensity;
            pl.range = light.range;
        }
        vis.set_if_neq(if enhanced && peak > 0.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

// Retail casts no shadow map at all (graphics/settings.rs `zone_shadow_cast`), so this is the
// Enhanced half of Lamp Shadows: the lit lights nearest the camera render Bevy cube shadow
// maps. A member keeps its map until an outsider is closer by this margin, so a lamp on the
// boundary does not flap six cube faces on and off as the camera drifts.
const SHADOW_HANDOVER_MARGIN: f32 = 1.5;

pub(crate) fn pick_shadowed(
    candidates: &mut [(Entity, f32, bool)],
    count: usize,
    margin: f32,
) -> Vec<Entity> {
    let key = |c: &(Entity, f32, bool)| c.1 - if c.2 { margin } else { 0.0 };
    candidates.sort_by(|a, b| key(a).total_cmp(&key(b)));
    candidates.iter().take(count).map(|c| c.0).collect()
}

/// The indices in [`ActiveSceneLights`] of the lamps that draw a shadow map.
#[derive(Resource, Debug, Default, PartialEq, Eq)]
pub struct ShadowedLamps(pub Vec<usize>);

fn select_shadowed_zone_lights(
    settings: crate::graphics::enhanced::GraphicsLevers,
    cam: Query<&GlobalTransform, With<kuluu_render_core::view_camera::OperatorCamera>>,
    mut q: Query<(
        Entity,
        &GlobalTransform,
        &Visibility,
        &mut PointLight,
        &FaithfulZoneLight,
    )>,
    mut shadowed: ResMut<ShadowedLamps>,
) {
    let count = if settings.point_shadows() {
        settings.shadowed_lights as usize
    } else {
        0
    };
    let mut candidates: Vec<(Entity, f32, bool)> = Vec::new();
    if let Some(cam_pos) = cam
        .iter()
        .next()
        .map(|c| c.translation())
        .filter(|_| count > 0)
    {
        for (e, gt, vis, pl, _) in &q {
            if *vis == Visibility::Hidden {
                continue;
            }
            candidates.push((
                e,
                gt.translation().distance(cam_pos),
                pl.shadow_maps_enabled,
            ));
        }
    }
    let chosen = pick_shadowed(&mut candidates, count, SHADOW_HANDOVER_MARGIN);
    let mut switched = 0usize;
    let mut lamps = Vec::new();
    for (e, _, _, mut pl, source) in &mut q {
        let want = chosen.contains(&e);
        if want {
            lamps.push(source.index);
        }
        if pl.shadow_maps_enabled != want {
            pl.shadow_maps_enabled = want;
            switched += 1;
        }
    }
    lamps.sort_unstable();
    if shadowed.0 != lamps {
        shadowed.0 = lamps;
    }
    if switched > 0 {
        info!(
            "zone_point_lights: {} of {} lit light(s) carry shadow maps",
            chosen.len(),
            candidates.len()
        );
    }
}

/// Owns authored feeds, light entities, intensity application, and shadows.
/// Synthetic modulation requires `EnhancedLampFlickerPlugin` separately.
pub struct ZonePointLightsPlugin;

impl Plugin for ZonePointLightsPlugin {
    fn build(&self, app: &mut App) {
        crate::zone_dat::require_zone_dats(app);
        app.add_systems(Update, select_shadowed_zone_lights);
        app.init_resource::<ZonePointLights>()
            .init_resource::<ActiveSceneLights>()
            .init_resource::<ShadowedLamps>()
            .init_resource::<RoutineDrivenLights>()
            .add_systems(
                Update,
                (
                    load_zone_point_lights
                        .after(crate::zone_dat::ZoneDatSet)
                        .after(crate::sub_area_activation::drive_sub_area_activation),
                    sync_faithful_zone_light_entities,
                    build_active_scene_lights
                        .after(crate::weather_transition::WeatherTransitionSet)
                        .before(LampModulation),
                    animate_faithful_zone_lights.after(LampModulation),
                )
                    .chain(),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_steady_faithful_light_is_not_rewritten() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<kuluu_render_core::graphics_settings::GraphicsSettings>()
            .insert_resource(ActiveSceneLights {
                lights: vec![light(Vec3::X, 10.0)],
            })
            .add_systems(Update, animate_faithful_zone_lights);
        let entity = app
            .world_mut()
            .spawn((
                FaithfulZoneLight { index: 0 },
                PointLight::default(),
                Visibility::Inherited,
            ))
            .id();
        let ticks = |app: &App| {
            let entity = app.world().entity(entity);
            (
                entity.get_ref::<PointLight>().unwrap().last_changed(),
                entity.get_ref::<Visibility>().unwrap().last_changed(),
            )
        };

        app.update();
        assert_eq!(app.world().get::<PointLight>(entity).unwrap().range, 10.0);
        let first = ticks(&app);
        app.update();
        assert_eq!(ticks(&app), first);
    }

    #[test]
    fn optional_flicker_preserves_light_feeds_shadows_and_cleanup() {
        use kuluu_render_core::graphics_settings::{DynamicLights, GraphicsSettings};

        for installed in [false, true] {
            for mode in [DynamicLights::Vanilla, DynamicLights::Enhanced] {
                for requested in [false, true] {
                    let mut app = App::new();
                    let mut time = Time::<()>::default();
                    time.advance_by(std::time::Duration::from_secs_f32(1.25));
                    app.insert_resource(time)
                        .init_resource::<SceneState>()
                        .init_resource::<kuluu_render_core::dat_root::SharedDatRoot>()
                        .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
                            22.0,
                        ))
                        .insert_resource(GraphicsSettings {
                            dynamic_lights: mode,
                            light_flicker: requested,
                            shadowed_lights: 1,
                            ..default()
                        });
                    let mut plugins = ZoneLightingPlugins.build();
                    if !installed {
                        plugins = plugins.disable::<EnhancedLampFlickerPlugin>();
                    }
                    app.add_plugins(plugins);
                    app.world_mut().spawn((
                        kuluu_render_core::view_camera::OperatorCamera,
                        GlobalTransform::default(),
                    ));
                    app.world_mut().resource_mut::<ZonePointLights>().lights =
                        vec![light(Vec3::X, 10.0)];
                    app.update();
                    app.update();

                    let factor = if installed && requested {
                        lamp_flicker(1.25, 0.0)
                    } else {
                        1.0
                    };
                    let mut expected = light(Vec3::X, 10.0);
                    expected.color *= factor;
                    let active = app.world().resource::<ActiveSceneLights>();
                    assert_eq!(active.lights.len(), 1);
                    assert_eq!(active.lights[0].color, expected.color);
                    assert_eq!(active.lights[0].attenuation, 0.25);
                    assert_eq!(
                        point_light_arrays_for(&active.lights, &[0]),
                        point_light_arrays_for(std::slice::from_ref(&expected), &[0]),
                    );
                    assert_eq!(
                        actor_directional_point_light(Vec3::ZERO, &active.lights, &[0]),
                        actor_directional_point_light(
                            Vec3::ZERO,
                            std::slice::from_ref(&expected),
                            &[0]
                        ),
                    );
                    let lights: Vec<_> = app
                        .world_mut()
                        .query_filtered::<(&PointLight, &Visibility), With<FaithfulZoneLight>>()
                        .iter(app.world())
                        .map(|(light, visibility)| {
                            (light.intensity, light.shadow_maps_enabled, *visibility)
                        })
                        .collect();
                    assert_eq!(lights.len(), 1, "one entity owner per authored light");
                    let (intensity, shadows, visibility) = lights[0];
                    assert_eq!(shadows, mode.point_shadows_enabled());
                    assert_eq!(
                        visibility == Visibility::Inherited,
                        mode.point_shadows_enabled()
                    );
                    assert_eq!(
                        intensity.to_bits(),
                        (FAITHFUL_LIGHT_INTENSITY * factor).to_bits()
                    );
                    assert_eq!(
                        app.world().resource::<GraphicsSettings>().light_flicker,
                        requested
                    );

                    app.world_mut()
                        .resource_mut::<ZonePointLights>()
                        .lights
                        .clear();
                    app.update();
                    assert!(app
                        .world()
                        .resource::<ActiveSceneLights>()
                        .lights
                        .is_empty());
                    assert_eq!(
                        app.world_mut()
                            .query_filtered::<Entity, With<FaithfulZoneLight>>()
                            .iter(app.world())
                            .count(),
                        0
                    );
                }
            }
        }
    }

    /// Every Reference quality level feeds the authored lamps, steady and without point
    /// shadows, with the enhancement plugins present.
    #[test]
    fn reference_cells_keep_steady_lamps() {
        use kuluu_render_core::graphics_settings::{FidelityMode, GraphicsSettings, QualityPreset};

        for preset in [
            QualityPreset::Minimum,
            QualityPreset::Low,
            QualityPreset::Medium,
            QualityPreset::High,
            QualityPreset::Ultra,
            QualityPreset::Maximum,
        ] {
            let mut app = App::new();
            app.init_resource::<Time>()
                .init_resource::<SceneState>()
                .init_resource::<kuluu_render_core::dat_root::SharedDatRoot>()
                .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
                    22.0,
                ))
                .insert_resource(GraphicsSettings::for_level(preset, FidelityMode::Reference))
                .add_plugins(ZoneLightingPlugins);
            app.world_mut().spawn((
                kuluu_render_core::view_camera::OperatorCamera,
                GlobalTransform::default(),
            ));
            app.world_mut().resource_mut::<ZonePointLights>().lights = vec![light(Vec3::X, 10.0)];
            app.update();
            app.update();

            assert_eq!(
                app.world().resource::<ActiveSceneLights>().lights.len(),
                1,
                "{preset:?}"
            );
            assert_eq!(
                app.world().resource::<ActiveSceneLights>().lights[0].color,
                Vec3::ONE,
                "{preset:?}"
            );
            let shadows: Vec<bool> = app
                .world_mut()
                .query_filtered::<&PointLight, With<FaithfulZoneLight>>()
                .iter(app.world())
                .map(|light| light.shadow_maps_enabled)
                .collect();
            assert_eq!(shadows, [false], "{preset:?}");
        }
    }

    #[test]
    fn enhancements_without_the_point_lights_base_spawn_no_light() {
        let mut app = App::new();
        app.add_plugins(
            ZoneLightingPlugins
                .build()
                .disable::<ZonePointLightsPlugin>(),
        );
        app.update();
        app.update();

        assert!(!app.world().contains_resource::<ZonePointLights>());
        assert!(!app.world().contains_resource::<ActiveSceneLights>());
        assert_eq!(
            app.world_mut()
                .query::<&PointLight>()
                .iter(app.world())
                .count(),
            0
        );
    }

    /// The enhancements add one system, the flicker, so omitting them leaves every weather,
    /// material and HUD reader and writer as it was.
    #[test]
    fn omitting_the_enhancements_drops_only_the_flicker_system() {
        use bevy::ecs::schedule::ScheduleLabel;

        fn systems(app: &mut App, label: impl ScheduleLabel) -> Vec<String> {
            let mut names = app
                .world_mut()
                .try_schedule_scope(label, |world, schedule| {
                    schedule.initialize(world).unwrap();
                    schedule
                        .systems()
                        .unwrap()
                        .map(|(_, system)| system.name().to_string())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            names.sort();
            names
        }

        let mut full = App::new();
        full.add_plugins(ZoneLightingPlugins);
        let mut omitted = App::new();
        omitted.add_plugins(
            ZoneLightingPlugins
                .build()
                .disable::<EnhancedLampFlickerPlugin>()
                .disable::<EnhancedPointShadowsPlugin>(),
        );

        assert!(!systems(&mut full, Update).is_empty());
        assert_eq!(systems(&mut full, Startup), systems(&mut omitted, Startup));
        assert_eq!(
            systems(&mut full, PreUpdate),
            systems(&mut omitted, PreUpdate)
        );
        let (steady, flicker): (Vec<_>, Vec<_>) = systems(&mut full, Update)
            .into_iter()
            .partition(|name| !name.ends_with("::apply_lamp_flicker"));
        assert_eq!(flicker.len(), 1);
        assert_eq!(steady, systems(&mut omitted, Update));
        assert_eq!(
            systems(&mut full, PostUpdate),
            systems(&mut omitted, PostUpdate)
        );
    }

    #[test]
    fn actor_samples_the_strongest_point_once_at_its_origin() {
        const RANGE: f32 = 10.0;
        const NEAR: f32 = 2.0;
        const FAR: f32 = 4.0;
        let make = |height| ZonePointLight {
            light_id: UNAUTHORED_LIGHT_ID,
            world_pos: Vec3::Y * height,
            color: Vec3::ONE,
            range: RANGE,
            attenuation: 1.0,
            theta_track: None,
            theta_multiplier: 1.0,
            color_tracks: Default::default(),
            fade: PointLightFade::default(),
            life: None,
            weather: None,
            element: Default::default(),
        };
        let lights = [make(FAR), make(NEAR)];
        let (positions, colors, attenuation) =
            actor_directional_point_light(Vec3::ZERO, &lights, &[0, 1]);
        assert_eq!(positions[0].truncate(), Vec3::Y);
        assert!(colors[0].w < 0.0);
        assert_eq!(colors[0].truncate(), Vec3::splat((NEAR * NEAR).recip()));
        assert!(colors[1..].iter().all(|color| *color == Vec4::ZERO));
        assert!(attenuation.iter().all(|value| *value == Vec4::ZERO));
        let (_, absent, _) =
            actor_directional_point_light(Vec3::X * (RANGE + FAR), &lights, &[0, 1]);
        assert!(absent.iter().all(|color| *color == Vec4::ZERO));
    }

    #[test]
    fn active_interior_lights_join_main_and_leave_on_deactivation_or_disconnect() {
        const MAIN_FILE: u32 = 348;
        const FERRY_SUB_AREA: u32 = 485;
        let interior_file = ffxi_dat::sub_area::sub_area_file_id(FERRY_SUB_AREA);
        let mut store = ZonePointLights::default();
        let source = |file_id| {
            vec![ZonePointLight {
                light_id: file_id,
                ..light(Vec3::ZERO, 10.0)
            }]
        };
        store.refresh(Some(MAIN_FILE), None, source);
        assert_eq!(store.lights.len(), 1);
        store.refresh(Some(MAIN_FILE), Some(FERRY_SUB_AREA), source);
        assert_eq!(
            store.lights.iter().map(|l| l.light_id).collect::<Vec<_>>(),
            [MAIN_FILE, interior_file]
        );
        store.refresh(Some(MAIN_FILE), Some(FERRY_SUB_AREA), |_| {
            panic!("unchanged active sources must not reload")
        });
        store.refresh(Some(MAIN_FILE), None, source);
        assert_eq!(store.sub_area_file_id, None);
        assert_eq!(store.lights.len(), 1);
        assert_eq!(store.lights[0].light_id, MAIN_FILE);
        store.refresh(Some(MAIN_FILE), Some(FERRY_SUB_AREA), source);
        store.refresh(None, Some(FERRY_SUB_AREA), |_| {
            panic!("a stale activation must not load an interior without a zone")
        });
        assert_eq!(store.file_id, None);
        assert_eq!(store.sub_area_file_id, None);
        assert!(store.lights.is_empty());
    }

    #[test]
    fn unchanged_sources_do_not_mark_lights_changed() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<ZonePointLights>()
            .insert_resource(kuluu_render_core::dat_root::SharedDatRoot(Some(
                std::sync::Arc::new(root),
            )))
            .add_systems(
                Update,
                load_zone_point_lights.after(crate::zone_dat::ZoneDatSet),
            );
        crate::zone_dat::require_zone_dats(&mut app);
        crate::zone_dat::update_until_settled(&mut app);
        app.world_mut().clear_trackers();
        app.update();
        assert!(!app.world().resource_ref::<ZonePointLights>().is_changed());
    }

    #[test]
    fn selbina_ferry_dat_supplies_interior_lamps() {
        const SELBINA_FILE: u32 = 348;
        const FERRY_SUB_AREA: u32 = 485;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let read =
            |file_id| std::fs::read(root.resolve(file_id).unwrap().path_under(&root)).unwrap();
        let main = point_lights_from_dat(&read(SELBINA_FILE));
        let interior =
            point_lights_from_dat(&read(ffxi_dat::sub_area::sub_area_file_id(FERRY_SUB_AREA)));
        let interior_ids = interior.iter().map(|l| l.light_id).collect::<Vec<_>>();
        assert_eq!(
            interior_ids,
            [u32::from_le_bytes(*b"l_01"), u32::from_le_bytes(*b"l_02")]
        );
        assert!(interior_ids
            .iter()
            .all(|id| main.iter().all(|l| l.light_id != *id)));
        assert!(interior
            .iter()
            .all(|l| l.range > 0.0 && l.color.max_element() > 0.0));
    }

    #[test]
    fn vanilla_feed_preserves_monument_light_and_uses_outdoor_clock_track() {
        const LOWER_JEUNO_DAT: u32 = 345;
        let Some(bytes) = kuluu_render_core::test_support::zone_dat(LOWER_JEUNO_DAT) else {
            return;
        };
        let lights = point_lights_from_dat(&bytes);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<ActiveSceneLights>()
            .init_resource::<kuluu_render_core::graphics_settings::GraphicsSettings>()
            .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
                12.0,
            ))
            .insert_resource(ZonePointLights {
                file_id: Some(LOWER_JEUNO_DAT),
                sub_area_file_id: None,
                lights,
            })
            .add_systems(Update, build_active_scene_lights);
        app.update();
        let active = app.world().resource::<ActiveSceneLights>();
        let indoor = active
            .lights
            .iter()
            .find(|l| l.light_id == u32::from_le_bytes(*b"c14\0"))
            .unwrap();
        assert_eq!(indoor.range, 18.0);
        assert_eq!(indoor.attenuation, 0.05);
        assert_eq!(indoor.color, Vec3::new(99.0, 74.0, 42.0) / 128.0);
        let outdoor = active
            .lights
            .iter()
            .find(|l| l.light_id == u32::from_le_bytes(*b"pl00"))
            .unwrap();
        assert_eq!(outdoor.color, Vec3::ZERO);
        let night = outdoor.at_time(0.0);
        assert_eq!(night.attenuation, 1.0 / 3.5);
        let (pos, colors, atten) =
            nearest_point_light_arrays(indoor.world_pos, std::slice::from_ref(indoor), 1);
        assert_eq!(colors[0].w, 18.0);
        assert_eq!(atten[0], Vec4::new(0.0, 0.0, 0.05, 0.0));
        assert_eq!(pos[0].xyz(), indoor.world_pos);
    }

    #[test]
    fn empyreal_paradox_lights_follow_their_time_of_day_colour_tracks() {
        const EMPYREAL_PARADOX_DAT: u32 = 136;
        // The day fraction at which the reference particle census read ARGB 800e3264.
        const CENSUS_DAY: f32 = 0.127;
        let Some(bytes) = kuluu_render_core::test_support::zone_dat(EMPYREAL_PARADOX_DAT) else {
            return;
        };
        let lights = point_lights_from_dat(&bytes);
        let light = lights
            .iter()
            .find(|l| l.light_id == u32::from_le_bytes(*b"c004"))
            .unwrap();
        assert!(light.color_tracks.iter().all(Option::is_some));
        assert_eq!(
            light.at_time(CENSUS_DAY).color,
            Vec3::new(14.0, 50.0, 100.0) / 128.0
        );
    }

    #[test]
    fn terrain_bindings_exclude_character_lights_and_unbound_neighbors() {
        let lights = [
            authored_light(b"pl00", Vec3::ZERO),
            authored_light(b"c14\0", Vec3::ZERO),
            authored_light(b"pl01", Vec3::ZERO),
        ];
        let bindings = [
            Some(lights[2].light_id),
            Some(lights[1].light_id),
            None,
            None,
        ];
        assert_eq!(terrain_point_light_indices(&lights, &bindings), [2]);
        assert_eq!(authored_point_light_indices(&lights, &bindings), [2, 1]);
        assert!(
            terrain_point_light_indices(&lights, &[None; mzb::LIGHT_REFERENCE_COUNT]).is_empty()
        );
    }

    fn light(pos: Vec3, range: f32) -> ZonePointLight {
        ZonePointLight {
            light_id: UNAUTHORED_LIGHT_ID,
            world_pos: pos,
            color: Vec3::splat(1.0),
            range,
            attenuation: 0.25,
            theta_track: None,
            theta_multiplier: 1.0,
            color_tracks: Default::default(),
            fade: PointLightFade::default(),
            life: None,
            weather: None,
            element: Default::default(),
        }
    }

    /// Theta 10 at the start and end of a life of 600 frames, and 14 at its middle.
    fn pulse(repeat: Option<f32>, range: Option<KeyFrameTrack>) -> LightLife {
        LightLife {
            theta: Some(std::sync::Arc::new(track(vec![
                (0.0, 0.0),
                (0.5, 14.0),
                (1.0, 10.0),
            ]))),
            theta_multiplier: None,
            range: range.map(std::sync::Arc::new),
            position: Default::default(),
            color: Default::default(),
            base_color: [0.0; 3],
            base_theta: 10.0,
            base_range: 8.0,
            range_multiplier: 1.0,
            frames: 600.0,
            repeat,
        }
    }

    fn track(points: Vec<(f32, f32)>) -> KeyFrameTrack {
        KeyFrameTrack {
            points,
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
        }
    }

    #[test]
    fn a_continuous_light_pulses_and_starts_again_at_the_end_of_its_life() {
        let life = pulse(Some(600.0), Some(track(vec![(0.0, 0.0), (1.0, 12.0)])));
        assert_eq!(life.at(0.0), Some((10.0, 8.0)));
        assert_eq!(life.at(300.0), Some((14.0, 10.0)));
        assert_eq!(life.at(600.0), life.at(0.0));
        assert_eq!(life.at(900.0), life.at(300.0));
        assert!(!life.ended(6000.0));
    }

    #[test]
    fn colour_tracks_replace_their_channels_over_the_life() {
        const BASE_COLOR: [f32; 3] = [38.0 / 255.0, 64.0 / 255.0, 128.0 / 255.0];
        let lamp = ZonePointLight {
            color: Vec3::new(38.0 / 128.0, 0.5, 1.0),
            life: Some(LightLife {
                color: [
                    Some(std::sync::Arc::new(track(vec![
                        (0.0, 0.0),
                        (0.5, 1.0),
                        (1.0, 0.0),
                    ]))),
                    None,
                    Some(std::sync::Arc::new(track(vec![(0.0, 0.0), (1.0, 0.0)]))),
                ],
                base_color: BASE_COLOR,
                ..pulse(Some(600.0), None)
            }),
            ..light(Vec3::ZERO, 8.0)
        };
        let peak = lamp.evaluate(0.0, 300.0, None).color;
        assert_eq!((peak.x, peak.y), (255.0 / 128.0, 0.5));
        assert!((peak.z - 0.5).abs() <= 1.0 / 128.0);
        let start = lamp.evaluate(0.0, 0.0, None).color;
        assert!((start.x - 38.0 / 128.0).abs() <= 1.0 / 128.0);
        assert!((start.z - 1.0).abs() <= 1.0 / 128.0);
    }

    #[test]
    fn a_time_of_day_colour_track_steps_within_one_vana_minute() {
        const TICKS_PER_VANA_SECOND: f64 = 60.0;
        // Rises from 0 to 1 over the first Vana minute of the day.
        const MINUTE_OF_DAY: f32 = 1.0 / 1440.0;
        let rise = track(vec![(0.0, 0.0), (MINUTE_OF_DAY, 1.0), (1.0, 1.0)]);
        let lamp = ZonePointLight {
            color_tracks: [Some(std::sync::Arc::new(rise)), None, None],
            ..light(Vec3::ZERO, 8.0)
        };
        let mut app = weather_app(vec![lamp], b"suny");
        let mut red_at = |vana_second: f64| {
            app.world_mut()
                .resource_mut::<kuluu_render_core::vana_time::VanaClock>()
                .set_title_time(vana_second * TICKS_PER_VANA_SECOND);
            app.update();
            app.world().resource::<ActiveSceneLights>().lights[0]
                .color
                .x
        };
        let early = red_at(10.5);
        let late = red_at(50.5);
        assert!(early < late, "{early} then {late}");
    }

    #[test]
    fn a_colour_track_alone_leaves_theta_and_the_range_as_authored() {
        let red = std::sync::Arc::new(track(vec![(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)]));
        let lamp = ZonePointLight {
            life: Some(LightLife {
                theta: None,
                color: [Some(red), None, None],
                ..pulse(Some(600.0), None)
            }),
            ..light(Vec3::ZERO, 8.0)
        };
        let peak = lamp.evaluate(0.0, 300.0, None);
        assert_eq!(peak.color, Vec3::new(255.0 / 128.0, 1.0, 1.0));
        assert!((peak.attenuation - 0.1).abs() < 1e-6);
        assert_eq!(peak.range, 8.0);

        let dark_hours = ZonePointLight {
            theta_track: Some(std::sync::Arc::new(track(vec![(0.0, 0.0), (1.0, 0.0)]))),
            ..lamp
        };
        assert_eq!(dark_hours.evaluate(0.5, 300.0, None).color, Vec3::ZERO);
    }

    #[test]
    fn a_multiplier_track_reads_its_first_key_from_the_file() {
        let lamp = ZonePointLight {
            life: Some(LightLife {
                theta: None,
                theta_multiplier: Some(std::sync::Arc::new(track(vec![(0.0, 0.0), (1.0, 1.0)]))),
                ..pulse(None, None)
            }),
            ..light(Vec3::ZERO, 8.0)
        };
        assert_eq!(lamp.evaluate(0.0, 0.0, None).color, Vec3::ZERO);
        assert!((lamp.evaluate(0.0, 300.0, None).attenuation - 0.2).abs() < 1e-6);
    }

    #[test]
    fn real_dat_a_light_that_waits_for_a_stage_is_dark_from_zone_load() {
        const STELLAR_FULCRUM_DAT: u32 = 279;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let path = root.resolve(STELLAR_FULCRUM_DAT).unwrap().path_under(&root);
        let lights = point_lights_from_dat(&std::fs::read(path).unwrap());
        let color = |id: &[u8; 4]| {
            let id = u32::from_le_bytes(*id);
            let light = lights.iter().find(|light| light.light_id == id).unwrap();
            light.evaluate(0.0, 100.0, None).color
        };
        for waiting in [b"p_e2", b"p_e4", b"p_tu"] {
            assert_eq!(color(waiting), Vec3::ZERO);
        }
        for steady in [b"p_a1", b"p_a2", b"p_a3", b"p_b1", b"p_w1"] {
            assert_ne!(color(steady), Vec3::ZERO);
        }
    }

    #[test]
    fn a_weather_reads_its_own_light_set_then_the_fallback() {
        let sets = [*b"aura", *b"rain", *b"suny"];
        assert_eq!(read_set(&sets, *b"rain"), Some(*b"rain"));
        assert_eq!(read_set(&sets, *b"thdr"), Some(*b"suny"));
        let bare = LightWeather {
            set: *b"aura",
            file_sets: [*b"aura"].into(),
            weight: 1.0,
        };
        let held = bare.share(&[(*b"thdr", 0.25), (*b"aura", 0.75)]);
        assert_eq!(
            held,
            Some(SetWeather {
                rank: 0,
                weight: 1.0
            })
        );
        assert_eq!(bare.share(&[]), None);
    }

    const FADE_SECS: f32 = 40.0;

    /// A light of `set` in a file with the sets `fine`, `suny` and `clod`, of theta 400.
    fn weather_lamp(id: &[u8; 4], set: &[u8; 4], range: f32, weighted: bool) -> ZonePointLight {
        ZonePointLight {
            light_id: u32::from_le_bytes(*id),
            attenuation: 1.0 / 400.0,
            fade: PointLightFade {
                weather_weighted: weighted,
                ..Default::default()
            },
            weather: Some(LightWeather {
                set: *set,
                file_sets: [*b"fine", *b"suny", *b"clod"].into(),
                weight: 1.0,
            }),
            ..light(Vec3::ZERO, range)
        }
    }

    fn weather_app(lights: Vec<ZonePointLight>, sky: &[u8; 4]) -> App {
        let mut transition = crate::weather_transition::WeatherTransition::default();
        transition.snap(*sky);
        let mut app = App::new();
        app.insert_resource(ZonePointLights {
            file_id: None,
            sub_area_file_id: None,
            lights,
        })
        .insert_resource(transition)
        .init_resource::<ActiveSceneLights>()
        .init_resource::<kuluu_render_core::graphics_settings::GraphicsSettings>()
        .insert_resource(kuluu_render_core::vana_time::VanaClock::default())
        .add_systems(Update, build_active_scene_lights);
        app
    }

    fn change(app: &mut App, to: &[u8; 4], now: f32, duration: f32) {
        app.world_mut()
            .resource_mut::<crate::weather_transition::WeatherTransition>()
            .begin(*to, now, duration);
    }

    /// Range and theta of every light of the scene at sky time `now`.
    fn thetas_at(app: &mut App, now: f32) -> Vec<(f32, f32)> {
        app.world_mut()
            .resource_mut::<crate::weather_transition::WeatherTransition>()
            .advance(now);
        app.update();
        app.world()
            .resource::<ActiveSceneLights>()
            .lights
            .iter()
            .map(|l| (l.range, l.attenuation.recip().round()))
            .collect()
    }

    fn two_sets(weighted: bool) -> Vec<ZonePointLight> {
        vec![
            weather_lamp(b"old1", b"fine", 4.0, weighted),
            weather_lamp(b"new1", b"suny", 6.0, weighted),
        ]
    }

    #[test]
    fn a_fade_lowers_the_old_light_set_and_raises_the_new_one_in_a_line() {
        let mut app = weather_app(two_sets(true), b"fine");
        assert_eq!(thetas_at(&mut app, 0.0), [(4.0, 400.0)], "zone entry");
        change(&mut app, b"suny", 0.0, FADE_SECS);
        assert_eq!(thetas_at(&mut app, 0.0), [(4.0, 400.0)]);
        assert_eq!(thetas_at(&mut app, 10.0), [(4.0, 300.0), (6.0, 100.0)]);
        assert_eq!(thetas_at(&mut app, 30.0), [(4.0, 100.0), (6.0, 300.0)]);
        assert_eq!(thetas_at(&mut app, FADE_SECS), [(6.0, 400.0)]);
    }

    #[test]
    fn a_change_without_a_fade_switches_the_light_sets_at_once() {
        let mut app = weather_app(two_sets(true), b"fine");
        thetas_at(&mut app, 0.0);
        change(&mut app, b"suny", 0.0, 0.0);
        assert_eq!(thetas_at(&mut app, 0.0), [(6.0, 400.0)]);
    }

    #[test]
    fn a_second_change_during_a_fade_keeps_the_first_one_running_under_it() {
        let mut lights = two_sets(true);
        lights.push(weather_lamp(b"thr1", b"clod", 8.0, true));
        let mut app = weather_app(lights, b"fine");
        thetas_at(&mut app, 0.0);
        change(&mut app, b"suny", 0.0, FADE_SECS);
        thetas_at(&mut app, 20.0);
        change(&mut app, b"clod", 20.0, FADE_SECS);
        assert_eq!(
            thetas_at(&mut app, 30.0),
            [(4.0, 100.0), (6.0, 300.0), (8.0, 100.0)]
        );
        assert_eq!(thetas_at(&mut app, 50.0), [(6.0, 100.0), (8.0, 300.0)]);
    }

    #[test]
    fn a_weather_without_lights_only_lets_the_old_set_fall() {
        let mut app = weather_app(two_sets(true), b"fine");
        thetas_at(&mut app, 0.0);
        change(&mut app, b"clod", 0.0, FADE_SECS);
        assert_eq!(thetas_at(&mut app, 10.0), [(4.0, 300.0)]);
        assert!(thetas_at(&mut app, FADE_SECS).is_empty());
    }

    #[test]
    fn a_light_without_the_weight_updater_holds_full_until_the_fade_ends() {
        let mut app = weather_app(two_sets(false), b"fine");
        thetas_at(&mut app, 0.0);
        change(&mut app, b"suny", 0.0, FADE_SECS);
        assert_eq!(thetas_at(&mut app, 10.0), [(4.0, 400.0), (6.0, 400.0)]);
        assert_eq!(thetas_at(&mut app, FADE_SECS), [(6.0, 400.0)]);
    }

    #[test]
    fn the_newer_set_holds_a_lamp_that_both_sets_name() {
        let lights = vec![
            weather_lamp(b"ki01", b"fine", 4.0, true),
            weather_lamp(b"ki01", b"suny", 6.0, true),
        ];
        let mut app = weather_app(lights, b"fine");
        thetas_at(&mut app, 0.0);
        change(&mut app, b"suny", 0.0, FADE_SECS);
        assert_eq!(thetas_at(&mut app, 0.0), [(4.0, 400.0)]);
        assert_eq!(thetas_at(&mut app, 10.0), [(6.0, 100.0)]);
    }

    #[test]
    fn only_the_light_set_of_the_sky_is_in_the_scene() {
        let file_sets: std::sync::Arc<[[u8; 4]]> = [*b"aura", *b"clod", *b"rain"].into();
        let lamp = |set: Option<[u8; 4]>, range| ZonePointLight {
            light_id: u32::from_le_bytes(*b"plt1"),
            weather: set.map(|set| LightWeather {
                set,
                file_sets: file_sets.clone(),
                weight: 1.0,
            }),
            ..light(Vec3::ZERO, range)
        };
        let mut transition = crate::weather_transition::WeatherTransition::default();
        transition.snap(*b"clod");
        let mut app = App::new();
        app.insert_resource(ZonePointLights {
            file_id: None,
            sub_area_file_id: None,
            lights: vec![
                lamp(Some(*b"aura"), 4.0),
                lamp(Some(*b"clod"), 6.0),
                lamp(None, 8.0),
            ],
        })
        .insert_resource(transition)
        .init_resource::<ActiveSceneLights>()
        .init_resource::<kuluu_render_core::graphics_settings::GraphicsSettings>()
        .insert_resource(kuluu_render_core::vana_time::VanaClock::default())
        .add_systems(Update, build_active_scene_lights);
        let ranges = |app: &App| {
            app.world()
                .resource::<ActiveSceneLights>()
                .lights
                .iter()
                .map(|l| l.range)
                .collect::<Vec<_>>()
        };
        app.update();
        assert_eq!(ranges(&app), [6.0, 8.0]);
        app.world_mut()
            .resource_mut::<crate::weather_transition::WeatherTransition>()
            .snap(*b"rain");
        app.update();
        assert_eq!(ranges(&app), [8.0]);
    }

    #[test]
    fn a_light_with_an_emission_period_is_dark_between_its_elements() {
        let life = pulse(Some(1000.0), None);
        assert!(life.at(599.0).is_some());
        assert_eq!(life.at(600.0), None);
        assert_eq!(life.at(1300.0), Some((14.0, 8.0)));
        let once = pulse(None, None);
        assert_eq!(once.at(1300.0), None);
        assert!(once.ended(600.0));
    }

    #[test]
    fn only_a_light_with_a_life_changes_with_its_age() {
        let lamp = ZonePointLight {
            life: Some(pulse(Some(600.0), None)),
            fade: PointLightFade {
                near_far: Some([30.0, 50.0]),
                band: None,
                ..Default::default()
            },
            ..light(Vec3::ZERO, 8.0)
        };
        let theta = |age: f64| lamp.evaluate(0.0, age, None).attenuation.recip();
        assert!((theta(0.0) - 10.0).abs() < 1e-4);
        assert!((theta(300.0) - 14.0).abs() < 1e-4);

        let far = |age: f64| {
            let light = lamp.evaluate(0.0, age, Some(Vec3::X * 60.0));
            (light.color, light.range, light.attenuation)
        };
        assert_eq!(far(0.0), (Vec3::ZERO, 8.0, 1.0));
        assert_eq!(far(300.0), far(0.0));

        let still = light(Vec3::ZERO, 8.0).evaluate(0.0, 300.0, None);
        assert_eq!((still.attenuation, still.range), (0.25, 8.0));
    }

    #[test]
    fn a_light_with_a_height_track_moves_from_its_authored_position() {
        const AUTHORED: Vec3 = Vec3::new(3.0, 6.5, -2.0);
        // DAT height is -Y up, and the first key is not read.
        let height = track(vec![(0.0, 9.0), (0.5, -1.5), (1.0, 0.0)]);
        let lamp = ZonePointLight {
            life: Some(LightLife {
                position: [None, Some(std::sync::Arc::new(height)), None],
                ..pulse(Some(600.0), None)
            }),
            fade: PointLightFade {
                near_far: Some([30.0, 50.0]),
                band: None,
                ..Default::default()
            },
            ..light(AUTHORED, 8.0)
        };
        let at = |age: f64| lamp.evaluate(0.0, age, None).world_pos;
        assert_eq!(at(0.0), AUTHORED);
        assert_eq!(at(150.0), AUTHORED + Vec3::Y * 0.75);
        assert_eq!(at(300.0), AUTHORED + Vec3::Y * 1.5);
        assert_eq!(at(900.0), at(300.0));

        let far = lamp.evaluate(0.0, 300.0, Some(AUTHORED + Vec3::X * 60.0));
        assert_eq!(far.world_pos, AUTHORED);
    }

    /// Limits read from the reference light table over two periods:
    /// docs/zone-light-life-track-paired-implement-2d89-20261228.json.
    #[test]
    fn real_dat_promyvion_dem_light_moves_as_far_as_the_reference_light() {
        const PROMYVION_DEM_DAT: u32 = 118;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let path = root.resolve(PROMYVION_DEM_DAT).unwrap().path_under(&root);
        let lights = point_lights_from_dat(&std::fs::read(path).unwrap());
        let light = lights
            .iter()
            .find(|light| light.light_id == u32::from_le_bytes(*b"se25"))
            .unwrap();
        let at = |age: u32| light.evaluate(0.0, f64::from(age), None).world_pos;
        let period = light.life.as_ref().unwrap().frames as u32;
        let (low, high) = (0..period).fold((Vec3::MAX, Vec3::MIN), |(low, high), age| {
            (low.min(at(age)), high.max(at(age)))
        });
        let near = |value: f32, reference: f32| (value - reference).abs() < 0.2;
        assert!(near(low.y, 6.50) && near(high.y, 7.82), "{low} {high}");
        assert!(near(low.x, 312.12) && near(high.x, 317.82), "{low} {high}");
    }

    #[test]
    fn a_light_with_no_authored_theta_is_dark_until_its_track_rises() {
        let lamp = ZonePointLight {
            life: Some(LightLife {
                base_theta: 0.0,
                theta: Some(std::sync::Arc::new(track(vec![
                    (0.0, 0.0),
                    (0.5, 0.0),
                    (1.0, 20.0),
                ]))),
                ..pulse(Some(600.0), None)
            }),
            ..light(Vec3::ZERO, 8.0)
        };
        assert_eq!(lamp.evaluate(0.0, 200.0, None).color, Vec3::ZERO);
        let lit = lamp.evaluate(0.0, 450.0, None);
        assert_eq!(lit.color, lamp.color);
        assert!((lit.attenuation - 0.1).abs() < 1e-6);
    }

    #[test]
    fn the_light_age_restarts_with_the_zone_file() {
        let mut start = LightsStart::default();
        assert_eq!(start.age(Some(1), 5.0), 0.0);
        assert_eq!(start.age(Some(1), 7.0), 120.0);
        assert_eq!(start.age(Some(2), 9.0), 0.0);
    }

    #[test]
    fn a_light_fades_with_the_camera_distance_and_goes_dark() {
        let lamp = ZonePointLight {
            fade: PointLightFade {
                near_far: Some([30.0, 50.0]),
                band: None,
                ..Default::default()
            },
            ..light(Vec3::ZERO, 6.0)
        };
        let from = |distance: f32| lamp.clone().seen_from(Some(Vec3::X * distance));
        assert_eq!(from(20.0).attenuation, lamp.attenuation);
        let half = from(40.0);
        assert_eq!(
            (half.color, half.range, half.attenuation),
            (lamp.color, lamp.range, lamp.attenuation * 2.0)
        );
        let dark = from(50.0);
        assert_eq!((dark.color, dark.attenuation), (Vec3::ZERO, 1.0));
        assert_eq!(lamp.clone().seen_from(None).color, lamp.color);
    }

    /// The lamp under the house, from the paired pose of
    /// docs/shadow-map-cell-light-fade-rules-static-read-implement-084c-w715-20261226.json,
    /// `point_light_fade`.
    #[test]
    fn the_selbina_house_lamp_is_dark_from_the_far_stair() {
        const SELBINA_DAT: u32 = 348;
        const EVENING_DAY: f32 = 0.846;
        let Some(bytes) = kuluu_render_core::test_support::zone_dat(SELBINA_DAT) else {
            return;
        };
        let lights = point_lights_from_dat(&bytes);
        let lamp = lights
            .iter()
            .find(|l| l.light_id == u32::from_le_bytes(*b"pl03"))
            .unwrap()
            .at_time(EVENING_DAY);
        assert!(lamp.color.max_element() > 0.0);
        let player = mzb_to_bevy(WireVec3 {
            x: 17.752,
            y: -14.5586,
            z: 59.993,
        });
        assert_eq!(lamp.clone().seen_from(Some(player)).color, Vec3::ZERO);
        let near = lamp.world_pos + Vec3::X * 10.0;
        assert_eq!(
            lamp.clone().seen_from(Some(near)).attenuation,
            lamp.attenuation
        );
    }

    /// The two lamps in range of a mob on the flat Cirdas floor
    /// (docs/actor-ground-shadow-paired-observations-implement-1462-w21-20261222.json).
    #[test]
    fn the_strongest_light_weighs_distance_and_attenuation() {
        let lamp = |offset, attenuation| ZonePointLight {
            attenuation,
            ..light(offset, 60.0)
        };
        let lamps = [
            lamp(Vec3::new(2.8, 4.35, -50.82), 0.1667),
            lamp(Vec3::new(-33.31, 5.74, 4.18), 0.0625),
        ];
        let best = strongest_point_light(Vec3::ZERO, &lamps, &[0, 1]).unwrap();
        assert_eq!(best.light.world_pos, lamps[1].world_pos);
        assert!((best.strength - 0.0138).abs() < 0.0005, "{}", best.strength);
        assert!((best.direction - lamps[1].world_pos.normalize()).length() < 1e-6);
        assert!(strongest_point_light(Vec3::ZERO, &lamps, &[]).is_none());
    }

    fn authored_light(id: &[u8; 4], pos: Vec3) -> ZonePointLight {
        ZonePointLight {
            light_id: u32::from_le_bytes(*id),
            ..light(pos, 10.0)
        }
    }

    fn slots(ids: &[Option<&[u8; 4]>]) -> [Option<mzb::LightId>; mzb::LIGHT_REFERENCE_COUNT] {
        let mut out = [None; mzb::LIGHT_REFERENCE_COUNT];
        for (slot, id) in ids.iter().enumerate() {
            out[slot] = id.map(|id| u32::from_le_bytes(*id));
        }
        out
    }

    // The binding is by LightID and static per chunk, so the far light stays in
    // and the near unbound one stays out — the property the distance pick cannot
    // have.
    #[test]
    fn authored_pick_takes_the_chunk_s_lights_not_the_nearest() {
        let lights = [
            authored_light(b"li12", Vec3::new(90.0, 0.0, 0.0)),
            authored_light(b"lt01", Vec3::new(1.0, 0.0, 0.0)),
            authored_light(b"l421", Vec3::new(40.0, 0.0, 0.0)),
        ];
        let picked = authored_point_light_indices(&lights, &slots(&[Some(b"l421"), Some(b"li12")]));
        assert_eq!(picked, vec![2, 0], "binding order, not distance order");
        assert_eq!(
            nearest_point_light_indices(Vec3::ZERO, &lights, 4),
            vec![1],
            "the distance pick would have taken the unbound lamp instead"
        );
    }

    /// The strongest lamp over the floor under `feet`, and whether it lays the ground shadow
    /// there, both read from the installed zone.
    fn shadow_lamp_at(file_id: u32, feet: Vec3) -> Option<([u8; 4], bool)> {
        let root = ffxi_dat::archive::open_test_install()?;
        bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let (meshes, instances) =
            crate::dat_mzb::load_mzb_placed(&root, file_id, None).expect("zone collision");
        let geometry = crate::dat_mzb::MzbCollisionGeometry::from_block(
            crate::dat_mzb::build_collision_geometry(&meshes, &instances, Some(file_id)),
        );
        let floor = geometry.lighting_at(feet).expect("a floor").lights;
        let lamps =
            point_lights_from_dat(&kuluu_render_core::test_support::zone_dat(file_id).unwrap());
        let indices = authored_point_light_indices(&lamps, &floor);
        let best = strongest_point_light(feet, &lamps, &indices).expect("a lamp in range");
        let lays = floor_lamp_lays_shadow(&floor, best.light.light_id);
        Some((best.light.light_id.to_le_bytes(), lays))
    }

    /// The offsets are the reference's own first shadow vector at these two points, in game axes
    /// (docs/charts/world-render-actor-shadow-direction.md, "San d'Oria lamps").
    #[test]
    fn the_san_doria_lamps_lay_the_shadow_where_the_reference_reads_a_lamp() {
        let points = [
            (
                331,
                Vec3::new(131.287, 0.199, 3.0),
                *b"pl15",
                Vec3::new(1.6803, -3.6816, 0.9755),
            ),
            (
                330,
                Vec3::new(159.5, 2.0, -160.736),
                *b"pl38",
                Vec3::new(0.8194, -2.3314, 3.7857),
            ),
        ];
        for (file_id, feet, name, game_offset) in points {
            let Some(chosen) = shadow_lamp_at(file_id, feet) else {
                return;
            };
            assert_eq!(chosen, (name, true), "zone file {file_id}");
            let lamp =
                point_lights_from_dat(&kuluu_render_core::test_support::zone_dat(file_id).unwrap())
                    .into_iter()
                    .find(|lamp| lamp.light_id == u32::from_le_bytes(name))
                    .expect("the chosen lamp");
            let offset = Vec3::new(game_offset.x, -game_offset.y, -game_offset.z);
            assert!(
                (lamp.world_pos - feet).distance(offset) < 0.05,
                "zone file {file_id}: {:?}",
                lamp.world_pos - feet
            );
        }
    }

    // Reference readings: at the Windurst Waters pose the shadow light is the sun or moon
    // (docs/charts/world-render-actor-shadow-direction.md), and in Cirdas Caverns it is the lamp
    // (docs/actor-ground-shadow-paired-observations-implement-1462-w21-20261222.json).
    #[test]
    fn a_lamp_in_the_fourth_floor_position_leaves_the_shadow_to_the_sun_or_moon() {
        const WINDURST_WATERS_DAT: u32 = 338;
        const CIRDAS_CAVERNS_DAT: u32 = 83_905;
        for (file_id, feet, expected) in [
            (
                WINDURST_WATERS_DAT,
                Vec3::new(-40.6, 5.0, -244.035),
                (*b"LT24", false),
            ),
            (
                CIRDAS_CAVERNS_DAT,
                Vec3::new(-180.0, -30.0, 314.0),
                (*b"b333", true),
            ),
        ] {
            let Some(found) = shadow_lamp_at(file_id, feet) else {
                return;
            };
            assert_eq!(found, expected, "file {file_id}");
        }
    }

    #[test]
    fn only_the_first_three_floor_positions_lay_a_lamp_shadow() {
        let floor = slots(&[Some(b"lt27"), None, Some(b"lt25"), Some(b"lt24")]);
        let lays = |id: &[u8; 4]| floor_lamp_lays_shadow(&floor, u32::from_le_bytes(*id));
        assert!(lays(b"lt27") && lays(b"lt25"));
        assert!(!lays(b"lt24"));
    }

    #[test]
    fn shadowed_pick_holds_a_member_until_an_outsider_beats_the_margin() {
        let mut world = World::new();
        let (a, b, c) = (
            world.spawn_empty().id(),
            world.spawn_empty().id(),
            world.spawn_empty().id(),
        );
        let margin = 1.5;
        let mut cands = [(a, 10.0, true), (b, 9.0, false), (c, 30.0, false)];
        assert_eq!(
            pick_shadowed(&mut cands, 1, margin),
            vec![a],
            "9 does not beat a member at 10 - 1.5"
        );
        let mut cands = [(a, 10.0, true), (b, 8.0, false), (c, 30.0, false)];
        assert_eq!(pick_shadowed(&mut cands, 1, margin), vec![b], "8 beats 8.5");
        assert_eq!(pick_shadowed(&mut cands, 0, margin), Vec::<Entity>::new());
        assert_eq!(
            pick_shadowed(&mut cands, 5, margin).len(),
            3,
            "the count clamps to the lit set"
        );
    }

    #[test]
    fn authored_slot_whose_light_the_zone_never_defines_drops_out() {
        let lights = [authored_light(b"lt01", Vec3::ZERO)];
        assert_eq!(
            authored_point_light_indices(&lights, &slots(&[Some(b"lt09"), Some(b"lt01")])),
            vec![0],
            "no Generator defines lt09, so retail leaves that slot disabled"
        );
        assert!(authored_point_light_indices(&lights, &slots(&[])).is_empty());
    }

    /// `//lights` emitters carry UNAUTHORED_LIGHT_ID; a chunk binding does not
    /// resolve onto one.
    #[test]
    fn emitters_are_never_bound_by_a_chunk() {
        let lights = [light(Vec3::ZERO, 10.0)];
        let mut all_slots = [Some(UNAUTHORED_LIGHT_ID); mzb::LIGHT_REFERENCE_COUNT];
        all_slots[0] = None;
        assert!(authored_point_light_indices(&lights, &all_slots).is_empty());
    }

    // kuluu-2dzl: the uniform carries MAX_POINT_LIGHTS slots, retail's chunk
    // binding four. The authored feed must fit without truncation.
    #[test]
    fn authored_slots_fit_the_shader_uniform() {
        const { assert!(mzb::LIGHT_REFERENCE_COUNT <= MAX_POINT_LIGHTS) };
        let lights: Vec<ZonePointLight> = [b"li12", b"lt01", b"l421", b"lmb0"]
            .iter()
            .map(|id| authored_light(id, Vec3::ZERO))
            .collect();
        let picked = authored_point_light_indices(
            &lights,
            &slots(&[Some(b"li12"), Some(b"lt01"), Some(b"l421"), Some(b"lmb0")]),
        );
        assert_eq!(picked.len(), mzb::LIGHT_REFERENCE_COUNT);
        let (_, color, _) = point_light_arrays_for(&lights, &picked);
        assert!(
            color[..mzb::LIGHT_REFERENCE_COUNT]
                .iter()
                .all(|c| c.w > 0.0),
            "every authored slot reaches the shader"
        );
    }

    /// point_shadow.wesl resolves a per-actor slot to its shadow map by matching the
    /// slot's position against the clustered light's, so the uniform pack and the
    /// PointLight entity carry the same f32s for the same light.
    #[test]
    fn packed_slot_position_is_the_spawned_light_s_translation() {
        const NIGHT_VANA_HOUR: f32 = 22.0;
        let pos = Vec3::new(123.456_79, -7.891_011, 0.123_456_79);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<ActiveSceneLights>()
            .init_resource::<kuluu_render_core::graphics_settings::GraphicsSettings>()
            .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
                NIGHT_VANA_HOUR,
            ))
            .insert_resource(ZonePointLights {
                file_id: None,
                sub_area_file_id: None,
                lights: vec![light(pos, 10.0)],
            })
            .add_systems(
                Update,
                (sync_faithful_zone_light_entities, build_active_scene_lights),
            );
        app.update();

        let spawned: Vec<[u32; 3]> = app
            .world_mut()
            .query_filtered::<&Transform, With<FaithfulZoneLight>>()
            .iter(app.world())
            .map(|t| t.translation.to_array().map(f32::to_bits))
            .collect();
        let active = app.world().resource::<ActiveSceneLights>();
        let (point_pos, _, _) = point_light_arrays_for(&active.lights, &[0]);
        assert_eq!(
            spawned,
            vec![point_pos[0].xyz().to_array().map(f32::to_bits)]
        );
    }

    #[test]
    fn lamp_flicker_bounded_and_never_dark() {
        for i in 0..400 {
            let t = i as f32 * 0.037;
            for seed in 0..8 {
                let f = lamp_flicker(t, seed as f32);
                assert!((0.7..=1.0 + 1e-5).contains(&f), "flicker {f} out of band");
            }
        }
    }

    // The per-actor feed caches the index selection and repacks live colors
    // each frame; the split must reproduce the one-shot picker exactly.
    #[test]
    fn cached_indices_repack_matches_one_shot_pick() {
        let lights = [
            light(Vec3::new(1.0, 0.0, 0.0), 10.0),
            light(Vec3::new(50.0, 0.0, 0.0), 10.0),
            light(Vec3::new(2.0, 0.0, 0.0), 10.0),
            light(Vec3::new(3.0, 0.0, 0.0), 10.0),
        ];
        let indices = nearest_point_light_indices(Vec3::ZERO, &lights, 2);
        assert_eq!(indices, vec![0, 2]);
        assert_eq!(
            point_light_arrays_for(&lights, &indices),
            nearest_point_light_arrays(Vec3::ZERO, &lights, 2)
        );
    }

    #[test]
    fn nearest_picks_four_closest_in_range() {
        let lights = [
            light(Vec3::new(1.0, 0.0, 0.0), 10.0),
            light(Vec3::new(5.0, 0.0, 0.0), 10.0),
            light(Vec3::new(2.0, 0.0, 0.0), 10.0),
            light(Vec3::new(9.0, 0.0, 0.0), 10.0),
            light(Vec3::new(3.0, 0.0, 0.0), 10.0),
        ];
        let (pos, color, atten) = nearest_point_light_arrays(Vec3::ZERO, &lights, 4);

        let xs: Vec<f32> = pos.iter().take(4).map(|p| p.x).collect();
        assert_eq!(
            xs,
            vec![1.0, 2.0, 3.0, 5.0],
            "four nearest, sorted by distance"
        );
        for slot in 0..4 {
            assert_eq!(color[slot].w, 10.0, "point_color.w carries range");
            assert_eq!(
                atten[slot].x, SCENE_LIGHT_CONST_ATTEN,
                "const attenuation term"
            );
            assert_eq!(
                atten[slot].z, 0.25,
                "quad attenuation term = light.attenuation"
            );
        }
    }

    // The bounded insertion pick must match the old collect-then-sort semantics:
    // with more in-range lights than slots, the MAX_POINT_LIGHTS nearest come
    // back in ascending distance order.
    #[test]
    fn overfull_zone_yields_the_nearest_max_in_ascending_order() {
        // Distances 1..=n in scrambled order, so the pick must both evict far
        // lights and insert mid-list.
        let n = MAX_POINT_LIGHTS + 9;
        let lights: Vec<ZonePointLight> = (0..n)
            .map(|i| {
                let d = (i * 7) % n + 1;
                let x = if i % 2 == 0 { d as f32 } else { -(d as f32) };
                light(Vec3::new(x, 0.0, 0.0), 1000.0)
            })
            .collect();
        let mut all: Vec<usize> = lights
            .iter()
            .map(|l| l.world_pos.x.abs() as usize)
            .collect();
        all.sort_unstable();
        assert_eq!(
            all,
            (1..=n).collect::<Vec<_>>(),
            "scramble is a permutation"
        );
        let picked = nearest_point_light_indices(Vec3::ZERO, &lights, MAX_POINT_LIGHTS);
        assert_eq!(picked.len(), MAX_POINT_LIGHTS);
        let dists: Vec<f32> = picked
            .iter()
            .map(|&i| lights[i as usize].world_pos.x.abs())
            .collect();
        let expected: Vec<f32> = (1..=MAX_POINT_LIGHTS as i32).map(|d| d as f32).collect();
        assert_eq!(dists, expected, "nearest MAX_POINT_LIGHTS, ascending");
    }

    #[test]
    fn out_of_range_lights_excluded() {
        let lights = [
            light(Vec3::new(20.0, 0.0, 0.0), 5.0),
            light(Vec3::new(2.0, 0.0, 0.0), 5.0),
        ];
        let (_, color, _) = nearest_point_light_arrays(Vec3::ZERO, &lights, 4);
        assert_eq!(color[0].w, 5.0, "the in-range light fills slot 0");
        assert_eq!(
            color[1].w, 0.0,
            "empty slot stays zero (shader skips range <= 0)"
        );
    }
}
