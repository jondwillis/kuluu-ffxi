use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::task::Poll;

use bevy::light::FogVolume;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use ffxi_dat::mzb::{AreaResourceId, ZONE_LIT_AREA};
#[cfg(not(target_arch = "wasm32"))]
use ffxi_dat::weather::collect_zone_weather_sets;
use ffxi_dat::weather::{
    blend_weather_records, sample_weather_at, sample_zone_lit_area, weather_type_id_or_default,
    WeatherRecord, WeatherTypeId, ZoneLitActorSun, ZoneWeatherSets, WEATHER_TYPE_FALLBACK,
};
use kuluu_snapshot::Weather;

use crate::weather_transition::{
    reset_weather_table, track_weather_transition, WeatherTableSelection, WeatherTransition,
    WeatherTransitionSet,
};
use kuluu_render_core::graphics_settings::GraphicsSettings;
#[cfg(not(target_arch = "wasm32"))]
use kuluu_render_core::snapshot::SceneState;

#[derive(Resource, Default)]
pub struct ZoneWeather {
    // Grouped per-weather-type / indoor sets for the loaded zone. The active set
    // is selected into `records` by (weather type, indoor) each frame.
    pub sets: ZoneWeatherSets,

    // The active (weather-type, indoor)-selected record set, sorted by time.
    pub records: Vec<WeatherRecord>,

    // Cache: which (weather-type fourcc, indoor) `records` currently mirrors, so
    // we only re-select on change.
    selected: Option<(WeatherTypeId, bool)>,

    /// Area the player stands in, 0 for the zone-wide environment
    /// (`ffxi_dat::mzb::AreaResourceId`).
    pub area: AreaResourceId,

    // `records` for `area`. Identical to `records` while the player is in the
    // zone-wide environment or an area the DAT ships no container for.
    area_records: Vec<WeatherRecord>,
    area_selected: Option<(WeatherTypeId, bool, AreaResourceId)>,

    pub file_id: Option<u32>,

    /// The interior DAT whose area environments `sets.by_area` currently holds, and the
    /// areas it added.
    interior_file_id: Option<u32>,
    interior_areas: Vec<AreaResourceId>,

    // research/xim EnvironmentManager.kt computeInterpolatedEnvResource: one interpolated env source per
    // frame; skybox/lighting/sun_moon all read this instead of independently
    // re-sampling (was the skybox/lighting drift).
    pub current: Option<WeatherRecord>,

    /// The record retail draws the environment *under the player* from — its own
    /// area's, not the zone's. Distance fog (SkeletalMeshActor.cpp SkeletalMeshActor::AdjustLighting
    /// `FindAreaByFourCCAndGetFog(..., VirtActor88())`) and terrain lighting
    /// (ZoneRenderer.cpp ZoneRenderer::RenderChunk2, where `positionedBlock->Area` supplies
    /// `GetFog`, `GetWeatherDiffuseLights` and `GetAmbient(_, 0)` for every block
    /// it draws) both come off the area. The sky dome, the celestial arc and the
    /// far color stay zone-wide: those are set from the zone's weather condition
    /// (XiArea.cpp XiArea::ApplyWeatherCondition `ApplyWeatherCondition` -> `SetFarColor`), not from
    /// the block underfoot.
    pub area_current: Option<WeatherRecord>,

    /// Zone and area records of the weathers fading out of a
    /// [`WeatherTransition`], blended into `current` and `area_current`.
    outgoing: Vec<OutgoingRecords>,
    direct_scene_light: bool,

    /// The zone changed to `file_id` and its DAT is still being read, so `sets` is empty.
    pub(crate) awaiting_dat: bool,

    /// `sets` holds what the DAT of `file_id` ships, so a tag missing from it is unshipped.
    sets_known: bool,
}

/// A weather fading out of the sky: its zone-wide and area records, selected
/// the same way as the target's.
struct OutgoingRecords {
    weather: WeatherTypeId,
    area: AreaResourceId,
    records: Vec<WeatherRecord>,
    area_records: Vec<WeatherRecord>,
}

// Fallback shared by the 0x2F record selection and the celestial/particle consumers
// that resolve a weat/<type>/ subtree: not every zone authors every sky family.
// Retail does exactly one hop, straight to `suny`, when the requested container
// misses — research/XIClient/src/XIClient/source/World/Weather/
// WeatherTransition.cpp WeatherTransition::WeatherTransition.
pub(crate) fn weather_type_preference(want: WeatherTypeId) -> impl Iterator<Item = WeatherTypeId> {
    std::iter::once(want).chain(std::iter::once(WEATHER_TYPE_FALLBACK))
}

impl ZoneWeather {
    /// Weather that gives every area the one `record`, for tests of what reads an area.
    #[doc(hidden)]
    pub fn of_record(record: WeatherRecord) -> Self {
        Self {
            current: Some(record),
            direct_scene_light: true,
            ..Default::default()
        }
    }

    /// Swaps the interior's areas into `sets`. An area the zone DAT already ships stays the
    /// zone's.
    fn set_interior_areas(
        &mut self,
        interior_file_id: Option<u32>,
        areas: HashMap<AreaResourceId, ffxi_dat::weather::WeatherSetsByType>,
    ) {
        for area in self.interior_areas.drain(..) {
            self.sets.by_area.remove(&area);
        }
        for (area, sets) in areas {
            if let std::collections::hash_map::Entry::Vacant(slot) = self.sets.by_area.entry(area) {
                slot.insert(sets);
                self.interior_areas.push(area);
            }
        }
        self.interior_file_id = interior_file_id;
        self.area_selected = None;
    }

    pub fn sample_for_area(&self, area: AreaResourceId, minutes: u32) -> Option<WeatherRecord> {
        if self.direct_scene_light {
            return self.current;
        }
        let (want, indoor) = self.selected?;
        let none = [WeatherRecord::without_weather()];
        let keyframes = |area| area_records(&self.sets, want, indoor, area).unwrap_or(&none);
        sample_area_records(
            area,
            keyframes(area),
            keyframes(ZONE_WIDE_AREA),
            minutes as f32,
            self.file_id,
        )
    }

    /// The `weat/<type>` set the zone reads for `want`: its own, else the fallback. `None` when
    /// the zone ships neither. Before the zone's sets are known, every weather counts as shipped.
    pub fn shipped_set(&self, want: WeatherTypeId) -> Option<WeatherTypeId> {
        if self.sets.by_type.is_empty() && !self.sets_known {
            return Some(want);
        }
        weather_type_preference(want).find(|id| self.sets.by_type.contains_key(id))
    }

    // The weat/<type> subdirectory the zone's environment is actually being read from —
    // `selected` after the same fallback `select_records` applies, so a consumer walking the
    // DAT tree lands in the subtree whose records are live rather than one the zone omits.
    pub fn active_weather_type(&self) -> Option<WeatherTypeId> {
        Some(self.resolved_weather_type(self.selected?.0))
    }

    /// [`Self::shipped_set`], or `want` itself when the zone ships no set for it.
    pub fn resolved_weather_type(&self, want: WeatherTypeId) -> WeatherTypeId {
        self.shipped_set(want).unwrap_or(want)
    }

    /// The ambient beds for the live weather, resolved against the zone's own `weat`
    /// container rather than the area container `select_records` uses for the 0x2F records.
    ///
    /// WeatherTransition.cpp WeatherTransition::FindPrevSound `FindPrevSound` enumerates the beds from
    /// `this->WeatherFile` — the `weat/<tag>` resource — so the bed is a property of the
    /// zone's weather, not of the block the player stands on. The area containers ship no
    /// beds at all (`ffxi_dat::weather` harvests them only from `weat`), so routing this
    /// through the area map silences the bed inside every modelled interior.
    ///
    /// `place_code` is the zone's place code
    /// ([`kuluu_render_effects::audio::ZonePlaceCode`]), which picks the `indo` beds or the others.
    pub fn ambient_cues(&self, place_code: bool) -> &[ffxi_dat::weather::AmbientCue] {
        let Some((want, _)) = self.selected else {
            return &[];
        };
        weather_type_preference(want)
            .find_map(|id| self.sets.by_type.get(&id))
            .map(|set| set.ambient(place_code))
            .unwrap_or_default()
    }

    /// Always false: no zone-indoor flag is sourced for the 0x2F records yet, so
    /// `WeatherSet::indoor` stays unreachable. The ambient beds take the place code
    /// instead ([`Self::ambient_cues`]) — kuluu-dldr.
    pub fn indoor(&self) -> bool {
        self.selected.map(|(_, indoor)| indoor).unwrap_or(false)
    }
}

// XiArea.cpp XiArea::GetFog bumps an end at or below the start one unit past it.
const FOG_END_PAST_START: f32 = 1.0;

/// XiArea.cpp XiArea::GetFog: FOGSTART is the terrain block's min fog distance and FOGEND
/// its max, both times the XiArea::GetAnotherSomething draw-distance multiplier
/// (`draw_scale`, 1.0 in an unpatched client); ZoneRenderer.cpp
/// ZoneRenderer::RenderChunk2 and CMoElem.cpp CMoElem::PrepDX draw terrain and elements
/// through that ramp as D3DFOG_LINEAR, independent of the fog colour.
pub fn zone_distance_fog(rec: &WeatherRecord, draw_scale: f32) -> DistanceFog {
    let [r, g, b, _] = rec.fog_landscape;
    let color = Color::srgb(r, g, b);
    let FogRange { start, end } = fog_range(rec, FogClass::Landscape, draw_scale);
    DistanceFog {
        color,
        directional_light_color: color,
        directional_light_exponent: 0.0,
        falloff: FogFalloff::Linear { start, end },
    }
}

/// The draw class a fog range is read for. The 0x2F record carries one range per class, and the
/// reference reads the class of each draw: terrain blocks and elements take the landscape
/// range, actors the entity range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FogClass {
    Landscape,
    Entity,
}

/// Linear fog distances in world units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FogRange {
    pub start: f32,
    pub end: f32,
}

impl FogRange {
    /// The `FfxiLightingUniform::fog_range` lane: start, end, two unused.
    pub fn uniform(self) -> Vec4 {
        Vec4::new(self.start, self.end, 0.0, 0.0)
    }
}

/// The fog distances of one draw class in one area record, scaled by `scale` (the draw
/// distance multiplier times the Clipping Plane factor). An end at or below the start moves
/// one unit past it, as in [`zone_distance_fog`].
pub fn fog_range(rec: &WeatherRecord, class: FogClass, scale: f32) -> FogRange {
    let (min, max) = match class {
        FogClass::Landscape => (rec.min_fog_dist_landscape, rec.max_fog_dist_landscape),
        FogClass::Entity => (rec.min_fog_dist_entity, rec.max_fog_dist_entity),
    };
    let start = min * scale;
    let mut end = max * scale;
    if end <= start {
        end = start + FOG_END_PAST_START;
    }
    FogRange { start, end }
}

// wire::Weather shares the LSB weather.h discriminant ordering, so the variant
// index is the LSB weather id consumed by ffxi_dat::weather::weather_type_id (the
// authoritative weather-id -> weat/<type> subdir table).
pub(crate) fn weather_type_fourcc(weather: Option<Weather>) -> WeatherTypeId {
    weather_type_id_or_default(weather.map(|w| w as u16))
}

/// The terrain fog colour of one area record, for the `FfxiLightingUniform::fog_color` lane.
/// The bytes stay as stored, because the zone shader mixes fog on stored bytes.
pub fn landscape_fog_color(rec: &WeatherRecord) -> Vec4 {
    let [r, g, b, _] = rec.fog_landscape;
    Vec4::new(r, g, b, 1.0)
}

/// The keyframes `area` ships for `want` or for the fallback; `None` when it ships neither.
fn area_records(
    sets: &ZoneWeatherSets,
    want: WeatherTypeId,
    indoor: bool,
    area: AreaResourceId,
) -> Option<&[WeatherRecord]> {
    let by_type = sets.area_by_type(area);
    let set = weather_type_preference(want).find_map(|id| by_type.get(&id))?;
    let records = if indoor && !set.indoor.is_empty() {
        &set.indoor
    } else {
        &set.outdoor
    };
    (!records.is_empty()).then_some(records.as_slice())
}

/// [`area_records`], or the one record that stands for no weather.
fn select_records(
    sets: &ZoneWeatherSets,
    want: WeatherTypeId,
    indoor: bool,
    area: AreaResourceId,
) -> Vec<WeatherRecord> {
    area_records(sets, want, indoor, area).map_or_else(
        || vec![WeatherRecord::without_weather()],
        <[WeatherRecord]>::to_vec,
    )
}

/// Samples the `own` keyframes of `area`, with the light that the `zone` keyframes add in
/// [`ZONE_LIT_AREA`]. `file_id` is the zone's model file.
fn sample_area_records(
    area: AreaResourceId,
    own: &[WeatherRecord],
    zone: &[WeatherRecord],
    minutes: f32,
    file_id: Option<u32>,
) -> Option<WeatherRecord> {
    if area == ZONE_LIT_AREA {
        sample_zone_lit_area(own, zone, minutes, ZoneLitActorSun::of_zone_file(file_id))
    } else {
        sample_weather_at(own, minutes)
    }
}

// Cross-plugin ordering anchor: sample_zone_weather populates ZoneWeather.current
// before any consumer (apply_zone_weather, skybox::update_skybox, sun_moon) reads it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct WeatherSampleSet;

// research/xim EnvironmentSection.kt getTerrainLightingParams: the 0x2F record carries two distinct
// LightConfig blocks — model(entity) lighting for actors and terrain(landscape)
// lighting for zone geometry. sun_moon_system derives this from ZoneWeather.current
// each frame so the actor-material and zone-material consumers read one source
// instead of re-deriving from the synthetic sun/moon DirectionalLights.
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct ZoneDirectionalLighting {
    pub valid: bool,
    pub indoors: bool,

    // The single model light: the direction and colour of sun_moon::SceneLight.
    pub model_dir: Vec3,
    pub model_color: Vec3,
    pub model_k: f32,
    pub ambient_entity: Vec3,

    // Terrain block feeds the zone material's sun(dir0)+moon(dir1) slots, resolved
    // from the area the player stands in (ZoneRenderer.cpp ZoneRenderer::RenderChunk2).
    pub sun_dir: Vec3,
    pub sun_color: Vec3,
    pub sun_k: f32,
    pub moon_dir: Vec3,
    pub moon_color: Vec3,
    pub moon_k: f32,
    pub ambient_landscape: Vec3,

    pub zone_sun_k: f32,

    // Toward the sun and the moon in the sky, for an area whose own record follows them while
    // the zone's record does not.
    pub sky_sun_dir: Vec3,
    pub sky_moon_dir: Vec3,

    /// The factor a generator with op 0x90 multiplies a new element's colour by, from the
    /// zone weather record. `None` without weather records, which leaves the colour unlit.
    pub environment_light: Option<Vec3>,
}

pub struct WeatherPlugin;

impl Plugin for WeatherPlugin {
    fn build(&self, app: &mut App) {
        // load_zone_weather is filesystem-backed (DatRoot), so it is native-only;
        // on wasm `sets` stays empty and sample_zone_weather leaves `current`
        // unset, which is every consumer's existing no-records fallback
        // (kuluu-ehye).
        #[cfg(not(target_arch = "wasm32"))]
        {
            crate::zone_dat::require_zone_dats(app);
            app.add_systems(
                Update,
                (load_zone_weather, load_interior_weather, resolve_zone_area)
                    .chain()
                    .after(crate::zone_dat::ZoneDatSet)
                    .before(WeatherSampleSet),
            );
            // A weather that changes in the frame the sets land is judged against those sets.
            app.configure_sets(Update, WeatherTransitionSet.after(load_zone_weather));
        }

        // The transition advances before the sample blends with it; the cloud and
        // celestial consumers order themselves after WeatherTransitionSet.
        app.init_resource::<WeatherTransition>()
            .init_resource::<WeatherTableSelection>()
            .add_systems(Update, reset_weather_table.before(WeatherTransitionSet))
            .configure_sets(Update, WeatherTransitionSet.before(WeatherSampleSet))
            .add_systems(
                Update,
                // The blend length reads the snapshot event weather, so the
                // scene weather it blends to must come from the same frame.
                track_weather_transition
                    .in_set(WeatherTransitionSet)
                    .after(crate::weather_fx::sync_current_weather_from_snapshot),
            );

        app.init_resource::<ZoneWeather>()
            .add_systems(Update, sample_zone_weather.in_set(WeatherSampleSet));
    }
}

/// Paints the sample that [`WeatherPlugin`] publishes into the backdrop, fog and ambient
/// light.
pub struct ZoneWeatherScenePlugin;

impl Plugin for ZoneWeatherScenePlugin {
    fn build(&self, app: &mut App) {
        // kuluu-f1hk: remember the app's pre-weather backdrop so the fog
        // horizon painted by apply_zone_weather can be undone when no weather
        // record is active (weatherless zones, zone lines, volumetric off).
        app.init_resource::<DefaultClearColor>()
            .add_systems(PreStartup, capture_default_clear_color)
            .add_systems(
                Update,
                // research/xim EnvironmentManager.kt computeInterpolatedEnvResource: the 0x2F record is the
                // authoritative ambient base and weather modulates it. Run AFTER
                // apply_weather_to_ambient_and_fog (which recomputes ambient from the
                // hardcoded atmosphere seed) so the DAT base is the final word, not the
                // atmosphere.rs outdoor/indoor/cave clobber.
                apply_zone_weather
                    .after(WeatherSampleSet)
                    .after(crate::weather_fx::apply_weather_to_ambient_and_fog_system),
            );
    }
}

/// Samples the zone and area records for the current Vana time into
/// `ZoneWeather::current` and `area_current`.
///
/// During a [`WeatherTransition`] both records are the weight-blend of every live
/// weather's evaluated record. Without the transition resource the target weather
/// is sampled alone.
pub fn sample_zone_weather(
    mut zone_weather: ResMut<ZoneWeather>,
    current_weather: Res<crate::weather_fx::CurrentWeather>,
    vana_clock: Res<kuluu_render_core::vana_time::VanaClock>,
    transition: Option<Res<WeatherTransition>>,
    authored: Option<Res<crate::weather_transition::SceneWeather>>,
) {
    let direct_light = authored.as_ref().and_then(|w| w.lighting);
    zone_weather.direct_scene_light = direct_light.is_some();
    if let Some(record) = direct_light {
        zone_weather.current = Some(record);
        zone_weather.area_current = Some(record);
        return;
    }
    // The last light stays while the new zone's DAT is read, which takes a few frames.
    if zone_weather.awaiting_dat {
        return;
    }
    if zone_weather.sets.is_empty() && !zone_weather.sets_known {
        zone_weather.outgoing.clear();
        zone_weather.records.clear();
        zone_weather.selected = None;
        zone_weather.current = None;
        zone_weather.area_records.clear();
        zone_weather.area_selected = None;
        zone_weather.area_current = None;
        return;
    }

    // See ZoneWeather::indoor (kuluu-dldr).
    let indoor = false;
    // The `selected` cache re-runs select_records whenever `want` changes, so the
    // active set reloads on a weather change as well as zone change. The transition
    // target is the weather the sky shows: a change to a weather the zone does not ship
    // leaves the previous weather in place, so the raw server weather would select the
    // wrong records.
    let want = transition
        .as_deref()
        .and_then(WeatherTransition::to)
        .unwrap_or_else(|| weather_type_fourcc(current_weather.0));
    if zone_weather.selected != Some((want, indoor)) {
        zone_weather.records = select_records(&zone_weather.sets, want, indoor, ZONE_WIDE_AREA);
        zone_weather.selected = Some((want, indoor));
    }
    let area = zone_weather.area;
    if zone_weather.area_selected != Some((want, indoor, area)) {
        zone_weather.area_records = select_records(&zone_weather.sets, want, indoor, area);
        zone_weather.area_selected = Some((want, indoor, area));
    }

    let sky = crate::sun_moon::vana_sky_from_clock(&vana_clock);
    let time_minutes = (sky.hour * 60.0).rem_euclid(1440.0);
    zone_weather.current = sample_weather_at(&zone_weather.records, time_minutes);
    zone_weather.area_current = sample_area_records(
        area,
        &zone_weather.area_records,
        &zone_weather.records,
        time_minutes,
        zone_weather.file_id,
    )
    .or(zone_weather.current);

    match transition.as_deref().filter(|t| t.is_transitioning()) {
        Some(transition) => {
            blend_outgoing_weather(&mut zone_weather, transition, want, indoor, time_minutes)
        }
        None => zone_weather.outgoing.clear(),
    }
}

/// Blends the outgoing weathers' records into `current` and `area_current` by
/// their transition weights. The target's weight is `transition.weight_of(want)`.
fn blend_outgoing_weather(
    zone_weather: &mut ZoneWeather,
    transition: &WeatherTransition,
    want: WeatherTypeId,
    indoor: bool,
    time_minutes: f32,
) {
    let area = zone_weather.area;
    zone_weather
        .outgoing
        .retain(|o| o.area == area && o.weather != want && transition.weight_of(o.weather) > 0.0);
    for (weather, weight) in transition.weights() {
        if weather == want
            || weight <= 0.0
            || zone_weather.outgoing.iter().any(|o| o.weather == weather)
        {
            continue;
        }
        let records = select_records(&zone_weather.sets, weather, indoor, ZONE_WIDE_AREA);
        let area_records = select_records(&zone_weather.sets, weather, indoor, area);
        zone_weather.outgoing.push(OutgoingRecords {
            weather,
            area,
            records,
            area_records,
        });
    }

    let (Some(mut current), Some(mut area_current)) =
        (zone_weather.current, zone_weather.area_current)
    else {
        return;
    };
    let mut total = transition.weight_of(want);
    let mut area_total = total;
    for o in &zone_weather.outgoing {
        let weight = transition.weight_of(o.weather);
        let Some(rec) = sample_weather_at(&o.records, time_minutes) else {
            continue;
        };
        total += weight;
        current = blend_weather_records(&current, &rec, weight / total);
        let area_rec = sample_area_records(
            area,
            &o.area_records,
            &o.records,
            time_minutes,
            zone_weather.file_id,
        )
        .unwrap_or(rec);
        area_total += weight;
        area_current = blend_weather_records(&area_current, &area_rec, weight / area_total);
    }
    zone_weather.current = Some(current);
    zone_weather.area_current = Some(area_current);
}

/// `AreaResourceId` 0 — retail's "no area", which routes every environment
/// accessor to the zone's own `XiArea` (XiArea.cpp XiArea::FindAreaByFourCCAndGetAmbient, :434).
pub const ZONE_WIDE_AREA: AreaResourceId = 0;

/// Tracks the area the player is standing in, the way retail tracks it from the
/// ground query each frame (CollidableActor.cpp CollidableActor::UpdateGroundNormal). Consumed by the
/// distance fog, the terrain ambient and the terrain diffuse lights; see
/// [`ZoneWeather::area_current`].
#[cfg(not(target_arch = "wasm32"))]
pub fn resolve_zone_area(
    mut zone_weather: ResMut<ZoneWeather>,
    collision: Res<crate::dat_mzb::MzbCollisionGeometry>,
    self_q: Query<&GlobalTransform, With<kuluu_render_core::components::IsSelf>>,
) {
    let area = self_q
        .single()
        .ok()
        .and_then(|t| {
            collision
                .lighting_at(t.translation())
                .map(|lighting| lighting.area)
        })
        .unwrap_or(ZONE_WIDE_AREA);
    if area == zone_weather.area {
        return;
    }
    let label = crate::dat_mzb::area_id_label(&area);
    if area == ZONE_WIDE_AREA || zone_weather.sets.by_area.contains_key(&area) {
        debug!(
            area = label,
            "zone area changed; distance fog, terrain ambient and terrain diffuse lights follow it"
        );
    } else {
        info!(
            area = label,
            "placements name an area the zone DAT ships no environment for; \
             distance fog, terrain ambient and terrain diffuse lights stay on the \
             zone-wide records"
        );
    }
    zone_weather.area = area;
}

#[cfg(not(target_arch = "wasm32"))]
fn zone_weather_loaded_toast(
    file_id: u32,
    summary: &str,
) -> kuluu_render_core::snapshot::ToastEvent {
    kuluu_render_core::snapshot::ToastEvent::debug(format!(
        "⛅ Zone weather loaded: DAT {file_id} ({summary})"
    ))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_zone_weather(
    scene_state: Res<SceneState>,
    mut zone_weather: ResMut<ZoneWeather>,
    mut toasts: MessageWriter<kuluu_render_core::snapshot::ToastEvent>,
    dats: Res<crate::zone_dat::ZoneDats>,
) {
    let current = kuluu_render_core::snapshot::effective_zone_file_id(&scene_state.snapshot);
    if current == zone_weather.file_id && !zone_weather.awaiting_dat {
        return;
    }
    if current != zone_weather.file_id {
        zone_weather.file_id = current;
        zone_weather.sets = ZoneWeatherSets::default();
        zone_weather.records.clear();
        zone_weather.selected = None;
        zone_weather.area_records.clear();
        zone_weather.area_selected = None;
        zone_weather.area = ZONE_WIDE_AREA;
        zone_weather.outgoing.clear();
        zone_weather.interior_file_id = None;
        zone_weather.interior_areas.clear();
        zone_weather.sets_known = false;
        zone_weather.awaiting_dat = true;
    }

    let Poll::Ready(dat) = dats.poll(current) else {
        return;
    };
    zone_weather.awaiting_dat = false;
    let (Some(file_id), Some(dat)) = (current, dat) else {
        return;
    };
    let _work = crate::zone_dat::MainThreadWork::start("zone_weather", current);
    zone_weather.sets = collect_zone_weather_sets(dat.bytes());
    zone_weather.sets_known = true;

    if !zone_weather.sets.is_empty() {
        let types: Vec<String> = {
            let mut t: Vec<String> = zone_weather
                .sets
                .by_type
                .keys()
                .map(|k| k.iter().map(|&b| b as char).collect())
                .collect();
            t.sort();
            t
        };
        let summary = format!("types [{}]", types.join(", "));
        info!(file_id, "zone weather loaded: {}", summary);
        toasts.write(zone_weather_loaded_toast(file_id, &summary));
    }
}

/// Adds the swapped-in interior's area environments, which its own DAT ships and its
/// placements name (event 823's stable is `ev10` in sub-area 328). Without them the interior
/// draws in the outdoor light.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_interior_weather(
    mut zone_weather: ResMut<ZoneWeather>,
    activation: Option<Res<crate::sub_area_activation::SubAreaActivation>>,
    dat_root: Res<kuluu_render_core::dat_root::SharedDatRoot>,
) {
    let Some(root) = dat_root.get() else {
        return;
    };
    // The zone's own sets replace the whole table when they land.
    if zone_weather.awaiting_dat {
        return;
    }
    let interior = zone_weather
        .file_id
        .and(activation.and_then(|a| a.active()))
        .map(ffxi_dat::sub_area::sub_area_file_id);
    if interior == zone_weather.interior_file_id {
        return;
    }
    let areas = interior
        .and_then(|file_id| root.resolve(file_id).ok())
        .and_then(|location| fs::read(location.path_under(root)).ok())
        .map(|bytes| ffxi_dat::weather::collect_interior_area_sets(&bytes))
        .unwrap_or_default();
    zone_weather.set_interior_areas(interior, areas);
}

// FFXI's DAT fog is distance fog on zone geometry only — the sky dome is never
// fogged. Bevy's raymarch instead clamps each ray by scene depth, and the
// skybox sphere (radius 5500) writes depth beyond the volume, so sky pixels
// used to traverse the volume's full chord and drown in fog ("sky hidden").
// Approximate the client look with a height falloff: full density near the
// ground, exponential decay with altitude, so overhead sky clears while
// eye-level rays toward terrain still accumulate the DAT fog distance.
pub const FOG_VOLUME_CENTER_Y: f32 = 100.0;
pub const FOG_VOLUME_SCALE: Vec3 = Vec3::new(2000.0, 800.0, 2000.0);

/// Builds the 1×64×1 R8 vertical-falloff density texture sampled by the
/// volumetric fog raymarch (multiplies `density_factor` per step, volume-local
/// UVW with `v` up). Shared by the viewer (scene.rs) and the headless example.
pub fn height_fog_density_texture(images: &mut Assets<Image>) -> Handle<Image> {
    use bevy::asset::RenderAssetUsages;
    use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

    const N: usize = 64;
    // World-space falloff: full density below Y0, scale height H above it.
    const Y0: f32 = 40.0;
    const H: f32 = 110.0;
    let y_min = FOG_VOLUME_CENTER_Y - FOG_VOLUME_SCALE.y * 0.5;
    let data: Vec<u8> = (0..N)
        .map(|i| {
            let v = (i as f32 + 0.5) / N as f32;
            let y = y_min + v * FOG_VOLUME_SCALE.y;
            let d = if y <= Y0 { 1.0 } else { (-(y - Y0) / H).exp() };
            (d.clamp(0.0, 1.0) * 255.0).round() as u8
        })
        .collect();
    let mut image = Image::new(
        Extent3d {
            width: 1,
            height: N as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D3,
        data,
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        address_mode_w: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    images.add(image)
}

// kuluu-f1hk: the app's pre-weather backdrop, captured at startup so the
// fog horizon can be restored instead of leaking a stale zone's color once
// no weather record is active.
#[derive(Resource, Clone, Copy)]
pub struct DefaultClearColor(pub Color);

impl Default for DefaultClearColor {
    fn default() -> Self {
        Self(ClearColor::default().0)
    }
}

fn capture_default_clear_color(
    clear_color: Option<Res<ClearColor>>,
    mut default: ResMut<DefaultClearColor>,
) {
    if let Some(clear) = clear_color {
        default.0 = clear.0;
    }
}

// The backdrop is a pure function of the current weather state so it can be
// written unconditionally every frame (kuluu-f1hk: the old code only wrote it
// on the with-record path, so the painted horizon leaked across zone lines
// into weatherless zones).
//
// The band count alone selects the colour, indoors and outdoors: a drawn sky gives its first
// ring, and no sky gives the record's background colour
// (docs/charts/world-render-indoor-sky.md#indoor-background-colour). With no record
// (wasm, an unread zone DAT) the startup default is restored.
pub(crate) fn zone_clear_color(rec: Option<&WeatherRecord>, default: Color) -> Color {
    match rec {
        Some(rec) => {
            let [r, g, b, _] = if rec.draws_sky() {
                rec.skybox_colors[0]
            } else {
                rec.background_color
            };
            Color::srgb(r, g, b)
        }
        None => default,
    }
}

pub use kuluu_render_core::view_camera::ZoneViewCamera;

/// Applies the zone weather record to the scene: the backdrop clear color, the
/// ground-haze volume, the distance fog, and the ambient light. The Debug menu
/// Fog row gates the fog layers: with fog off, every fog layer is stripped so
/// scene-graphic errors can be isolated, and the strip runs even without a
/// weather record so stale DistanceFog/VolumetricFog from another zone or
/// weather does not survive the toggle in a weatherless zone (the weather
/// modifier's own fog is suppressed upstream in
/// apply_weather_to_ambient_and_fog_system). The volume follows the camera in
/// XZ so the ground haze does not end at a visible box edge, while Y stays
/// world-anchored so the height falloff (density texture) tracks true
/// altitude. The volume is a low-density lit ground haze, not the DAT distance
/// fog (DistanceFog owns that): bevy's raymarch attenuates directional
/// in-scatter by exp(-density * bounding_radius * (absorption + scattering))
/// (volumetric_fog.wesl), the same density*sigma product extinction needs, so
/// a volume dense enough to reproduce DAT fog distances would crush its own
/// lighting and render black instead of fog-colored; the density is capped so
/// the light term survives and the haze scales gently with the zone's DAT fog
/// range, and the in-scattered light is tinted with the zone fog palette so
/// the volume reads as the zone's atmosphere rather than a neutral gray wall.
/// DistanceFog is skipped entirely while the Fog row is off, and
/// VolumetricFog insert/remove (and step_count) is owned by
/// graphics::settings::apply_volumetric_fog_system — this system only steers
/// the ambient fields on the component it manages, with the ambient intensity
/// derived from the day/night curve because at night it is the only luminance
/// source in the raymarch (no sun contribution).
pub fn apply_zone_weather(
    zone_weather: Res<ZoneWeather>,
    active: Res<crate::weather_fx::ActiveWeatherModifier>,
    mut fog_q: Query<(&mut FogVolume, &mut Transform, Option<&mut Visibility>)>,
    cam_tf_q: Query<&GlobalTransform, With<ZoneViewCamera>>,
    mut ambient: ResMut<GlobalAmbientLight>,
    vana_clock: Res<kuluu_render_core::vana_time::VanaClock>,
    settings: Res<GraphicsSettings>,
    #[cfg(not(target_arch = "wasm32"))] clipping: Option<Res<crate::dat_mzb::ClippingPlane>>,
    panels: Res<kuluu_render_core::debug_panels::HudPanels>,
    mut cam_q: Query<
        (
            Entity,
            Option<&mut DistanceFog>,
            Option<&mut bevy::light::VolumetricFog>,
        ),
        With<ZoneViewCamera>,
    >,
    mut clear_color: ResMut<ClearColor>,
    default_clear: Res<DefaultClearColor>,
    mut commands: Commands,
) {
    let sky = crate::sun_moon::vana_sky_from_clock(&vana_clock);

    // Signed hours from the nearer horizon crossing: negative at night,
    // positive during the day. `daylight` ramps 0 (night) → 1 (day) across
    // the horizon band.
    let band = 3.0_f32;
    let horizon_hours = (sky.hour - 6.0).min(18.0 - sky.hour);
    let daylight = ((horizon_hours + band) / (2.0 * band)).clamp(0.0, 1.0);
    let daylight_smooth = daylight * daylight * (3.0 - 2.0 * daylight);

    // kuluu-f1hk: derive the backdrop every frame — BEFORE the no-record early
    // return — so crossing a zone line into a zone without a record restores the
    // startup default instead of leaking the previous zone's fog horizon.
    // Guarded write to keep change detection quiet when the color is already
    // correct.
    let want_clear = zone_clear_color(zone_weather.current.as_ref(), default_clear.0);
    if clear_color.0 != want_clear {
        clear_color.0 = want_clear;
    }

    if panels.fog_off {
        for (_vol, _tf, vis_slot) in fog_q.iter_mut() {
            if let Some(mut vis) = vis_slot {
                *vis = Visibility::Hidden;
            }
        }
        if let Ok((cam_entity, _, _)) = cam_q.single_mut() {
            commands
                .entity(cam_entity)
                .remove::<DistanceFog>()
                .remove::<bevy::light::VolumetricFog>();
        }
    }

    let Some(rec) = zone_weather.current else {
        return;
    };
    // SkeletalMeshActor.cpp SkeletalMeshActor::AdjustLighting — the fog an actor is drawn through comes from
    // the actor's own area; ZoneRenderer.cpp ZoneRenderer::RenderChunk2 reads the fog, the two
    // weather diffuse lights and the ambient of every block off that block's own
    // area too. Falls back to `rec` when the player is in the zone-wide
    // environment, so a zone with no areas is byte-identical.
    let area_rec = zone_weather.area_current.unwrap_or(rec);

    if !panels.fog_off {
        if let Some((mut fog, mut fog_tf, vis_slot)) = fog_q.iter_mut().next() {
            if let Some(mut vis) = vis_slot {
                *vis = Visibility::Inherited;
            }
            if let Ok(cam_tf) = cam_tf_q.single() {
                let c = cam_tf.translation();
                fog_tf.translation.x = c.x;
                fog_tf.translation.z = c.z;
            }
            let [r, g, b, _a] = area_rec.fog_landscape;
            fog.fog_color = Color::srgb(r, g, b);
            fog.light_tint = Color::srgb(0.5 + 0.5 * r, 0.5 + 0.5 * g, 0.5 + 0.5 * b);

            let dist = area_rec.max_fog_dist_landscape.max(50.0);
            fog.density_factor = (0.9 / dist).clamp(0.0008, 0.0018);
            fog.light_intensity = 3.0;
        }
    }

    // research/xim EnvironmentManager.kt computeInterpolatedEnvResource: ambient_landscape is the
    // authoritative base; the active weather modifier tints/scales it rather than
    // replacing it (apply_weather_to_ambient_and_fog already ran on the now-overridden
    // atmosphere seed, so this is the final ambient for the frame).
    // XiArea.cpp XiArea::GetAmbient `GetAmbient(_, 0)` answers the area's own env2 palette[2]
    // and XiArea.cpp XiArea::GetWeatherDiffuseLightScale takes the diffuse scale from the area's env2.field_18
    // (record offsets 52 and 68 in ffxi_dat::weather), so both read the block
    // underfoot rather than the zone.
    let [r, g, b, _a] = area_rec.ambient_landscape;
    let tint = active.modifier.ambient_tint.to_linear();
    ambient.color = Color::srgb(
        (r * tint.red).max(0.05),
        (g * tint.green).max(0.05),
        (b * tint.blue).max(0.05),
    );
    ambient.brightness = 500.0
        * area_rec.diffuse_mul_landscape.clamp(0.4, 1.5)
        * active.modifier.ambient_brightness_mul;

    // The ClearColor backdrop is written above by the unconditional
    // zone_clear_color pass (kuluu-f1hk) and stays on the *zone* record: retail's
    // far color is set by the weather condition (XiArea.cpp XiArea::ApplyWeatherCondition), not by the
    // block the actor stands on, so an interior's black fog must not paint the
    // horizon the player can still see out of the doorway.
    let [fr, fg, fb, _] = area_rec.fog_landscape;
    let fog_color = Color::srgb(fr, fg, fb);

    // DistanceFog is the authoritative DAT distance fog in BOTH modes. The
    // geometry materials sample it (zone_ffxi.wesl / skinned_ffxi.wesl call
    // apply_distance_fog under DISTANCE_FOG); the sky-dome material does not, so
    // like the client, fog swallows terrain but not the sky. The volumetric
    // layer can't take this role (the density cap in weather.rs) — it only
    // adds the lit ground haze on top.
    if !panels.fog_off {
        if let Ok((cam_entity, dist_slot, vol_slot)) = cam_q.single_mut() {
            #[cfg(not(target_arch = "wasm32"))]
            let clip_scale = clipping.map_or(1.0, |c| c.in_zone(Some(&area_rec)).world);
            #[cfg(target_arch = "wasm32")]
            let clip_scale = 1.0;
            let want = zone_distance_fog(&area_rec, settings.draw_distance_scale * clip_scale);
            match dist_slot {
                Some(mut existing) => *existing = want,
                None => {
                    commands.entity(cam_entity).insert(want);
                }
            }

            if settings.volumetric_fog {
                let ambient_intensity = 0.01 + 0.17 * daylight_smooth;
                if let Some(mut vol) = vol_slot {
                    vol.ambient_color = fog_color;
                    vol.ambient_intensity = ambient_intensity;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn zone_weather_loaded_toast_is_devhud_only() {
        let toast = zone_weather_loaded_toast(102, "types [rain]");
        assert_eq!(
            toast.line.text,
            "⛅ Zone weather loaded: DAT 102 (types [rain])"
        );
        assert!(!kuluu_render_core::snapshot::chat_line_visible(
            toast.line.channel,
            false
        ));
        assert!(kuluu_render_core::snapshot::chat_line_visible(
            toast.line.channel,
            true
        ));
    }

    const DEFAULT: Color = Color::srgb(0.1, 0.2, 0.3);

    fn rec_with_fog(fog_landscape: [f32; 4]) -> WeatherRecord {
        WeatherRecord {
            time_minutes: 0,
            indoors: false,
            overhead_light: false,
            sunlight_diffuse_entity: [0.0; 4],
            moonlight_diffuse_entity: [0.0; 4],
            environment_light: Default::default(),
            indoor_light_dir_entity: [0.0; 3],
            ambient_entity: [0.0; 4],
            fog_entity: [0.0; 4],
            max_fog_dist_entity: 0.0,
            min_fog_dist_entity: 0.0,
            diffuse_mul_entity: 0.0,
            sunlight_diffuse_landscape: [0.0; 4],
            moonlight_diffuse_landscape: [0.0; 4],
            indoor_light_dir_landscape: [0.0; 3],
            zone_light_dir_landscape: None,
            ambient_landscape: [0.0; 4],
            fog_landscape,
            max_fog_dist_landscape: 0.0,
            min_fog_dist_landscape: 0.0,
            diffuse_mul_landscape: 0.0,
            fog_offset: 0.0,
            max_far_clip: 0.0,
            sky_bands: 10,
            background_color: [0.0; 4],
            skybox_colors: [[0.0; 4]; 8],
            skybox_altitudes: [0.0; 8],
            stored: None,
        }
    }

    fn assert_color_close(got: Color, want: Color) {
        let (g, w) = (got.to_srgba(), want.to_srgba());
        for (a, b) in [(g.red, w.red), (g.green, w.green), (g.blue, w.blue)] {
            assert!((a - b).abs() < 1e-5, "got {g:?}, want {w:?}");
        }
    }

    #[test]
    fn zone_fog_is_a_linear_ramp_from_min_to_max_distance() {
        let mut rec = rec_with_fog([0.10, 0.11, 0.18, 1.0]);
        rec.min_fog_dist_landscape = 0.0;
        rec.max_fog_dist_landscape = 500.0;
        let fog = zone_distance_fog(&rec, ffxi_dat::mzb::RETAIL_DRAW_DISTANCE_SCALE);
        assert_color_close(fog.color, Color::srgb(0.10, 0.11, 0.18));
        match fog.falloff {
            FogFalloff::Linear { start, end } => {
                assert_eq!(start, 0.0);
                assert_eq!(end, 500.0);
            }
            other => panic!("expected a linear ramp, got {other:?}"),
        }
    }

    // XiArea.cpp XiArea::GetFog multiplies both ends of the ramp by the draw-distance
    // multiplier, so a raised setting pushes the fog out with the geometry.
    #[test]
    fn the_draw_scale_stretches_both_ends_of_the_fog_ramp() {
        let mut rec = rec_with_fog([0.5; 4]);
        rec.min_fog_dist_landscape = 100.0;
        rec.max_fog_dist_landscape = 400.0;
        match zone_distance_fog(&rec, 1.5).falloff {
            FogFalloff::Linear { start, end } => {
                assert_eq!(start, 150.0);
                assert_eq!(end, 600.0);
            }
            other => panic!("expected a linear ramp, got {other:?}"),
        }
    }

    #[test]
    fn zone_fog_end_is_bumped_past_a_start_that_meets_it() {
        let mut rec = rec_with_fog([0.5; 4]);
        rec.min_fog_dist_landscape = 300.0;
        rec.max_fog_dist_landscape = 300.0;
        match zone_distance_fog(&rec, ffxi_dat::mzb::RETAIL_DRAW_DISTANCE_SCALE).falloff {
            FogFalloff::Linear { start, end } => {
                assert_eq!(start, 300.0);
                assert_eq!(end, 300.0 + FOG_END_PAST_START);
            }
            other => panic!("expected a linear ramp, got {other:?}"),
        }
    }

    #[test]
    fn outdoor_record_paints_the_sky_horizon_not_the_fog_color() {
        // XiZone.cpp DrawSky — the outdoor backdrop is the interpolated horizon
        // slice, deliberately distinct from the (darker) authored fog color.
        let mut rec = rec_with_fog([0.5, 0.6, 0.7, 1.0]);
        rec.skybox_colors[0] = [0.8, 0.7, 0.6, 1.0];
        let got = zone_clear_color(Some(&rec), DEFAULT);
        assert_color_close(got, Color::srgb(0.8, 0.7, 0.6));
    }

    #[test]
    fn the_band_count_alone_selects_the_clear_color() {
        let background = [0.05, 0.04, 0.06];
        let ring = [0.8, 0.7, 0.6];
        for (indoors, sky_bands, want) in [
            (true, 10, ring),
            (true, 0, background),
            (false, 0, background),
        ] {
            let mut rec = rec_with_fog([0.5, 0.6, 0.7, 1.0]);
            rec.indoors = indoors;
            rec.sky_bands = sky_bands;
            rec.background_color = [0.05, 0.04, 0.06, 1.0];
            rec.skybox_colors[0] = [0.8, 0.7, 0.6, 1.0];
            let [r, g, b] = want;
            assert_color_close(zone_clear_color(Some(&rec), DEFAULT), Color::srgb(r, g, b));
        }
    }

    #[test]
    fn foggy_to_weatherless_transition_restores_default() {
        // Foggy zone paints a non-default horizon...
        let mut rec = rec_with_fog([0.5, 0.6, 0.7, 1.0]);
        rec.skybox_colors[0] = [0.8, 0.7, 0.6, 1.0];
        let painted = zone_clear_color(Some(&rec), DEFAULT);
        assert_ne!(painted, DEFAULT);
        // ...then a zone line drops the record: the backdrop must snap back to
        // the startup default rather than leaking the previous zone's color.
        assert_eq!(zone_clear_color(None, DEFAULT), DEFAULT);
    }

    #[test]
    fn default_clear_color_matches_bevy_stock_until_captured() {
        assert_eq!(DefaultClearColor::default().0, ClearColor::default().0);
    }

    fn set_with_fog_r(fog_r: f32) -> ffxi_dat::weather::WeatherSet {
        ffxi_dat::weather::WeatherSet {
            outdoor: vec![rec_with_fog([fog_r, 0.0, 0.0, 1.0])],
            ..Default::default()
        }
    }

    fn zone_and_area_sets() -> ZoneWeatherSets {
        const ZONE_FOG_R: f32 = 0.5;
        const AREA_FOG_R: f32 = 0.1;
        let mut sets = ZoneWeatherSets::default();
        sets.by_type.insert(*b"suny", set_with_fog_r(ZONE_FOG_R));
        sets.by_area.insert(
            ffxi_dat::mzb::area_resource_id_from_dir_name(b"ev01"),
            [(*b"suny", set_with_fog_r(AREA_FOG_R))]
                .into_iter()
                .collect(),
        );
        sets
    }

    // ZoneRenderer.cpp ZoneRenderer::RenderChunk2 — a block bound to an area is drawn with *that*
    // area's fog and lights, not the zone's; the interiors that carry one ship a
    // darker, sunless environment.
    #[test]
    fn area_records_replace_the_zone_environment() {
        let sets = zone_and_area_sets();
        let ev01 = ffxi_dat::mzb::area_resource_id_from_dir_name(b"ev01");

        let zone = select_records(&sets, *b"suny", false, ZONE_WIDE_AREA);
        let area = select_records(&sets, *b"suny", false, ev01);
        assert_eq!(zone[0].fog_landscape[0], 0.5);
        assert_eq!(area[0].fog_landscape[0], 0.1);
    }

    // XiArea.cpp XiArea::FindAreaByFourCC — FindAreaByFourCC answers the zone when nothing matches,
    // and zones do ship placements naming an area with no container (`ent4`).
    #[test]
    fn area_with_no_container_falls_back_to_the_zone_environment() {
        let sets = zone_and_area_sets();
        let missing = ffxi_dat::mzb::area_resource_id_from_dir_name(b"ent4");
        let got = select_records(&sets, *b"suny", false, missing);
        assert_eq!(got[0].fog_landscape[0], 0.5);
    }

    #[test]
    fn the_last_light_stays_until_the_new_sets_land() {
        use crate::zone_dat::{app_awaiting_a_dat, land_empty_dat, ZoneDatSet};
        let mut app = app_awaiting_a_dat();
        app.add_message::<kuluu_render_core::snapshot::ToastEvent>()
            .insert_resource(ZoneWeather {
                sets: zone_and_area_sets(),
                file_id: Some(1),
                current: Some(WeatherRecord::default()),
                ..Default::default()
            })
            .init_resource::<crate::weather_fx::CurrentWeather>()
            .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
                12.0,
            ))
            .add_systems(
                Update,
                (load_zone_weather, sample_zone_weather)
                    .chain()
                    .after(ZoneDatSet),
            );
        for _ in 0..3 {
            app.update();
        }
        let weather = app.world().resource::<ZoneWeather>();
        assert!(weather.awaiting_dat && weather.sets.is_empty() && weather.current.is_some());
        let file_id = land_empty_dat(&mut app);
        let weather = app.world().resource::<ZoneWeather>();
        assert_eq!(weather.file_id, Some(file_id));
        assert!(!weather.awaiting_dat);
        assert!(weather.current.is_some_and(|rec| rec.overhead_light));
    }

    /// A zone with neither the weather nor the fallback reads no other set, while an area of it
    /// that ships the fallback keeps its own light.
    #[test]
    fn an_unshipped_weather_takes_the_record_without_weather() {
        let mut sets = zone_and_area_sets();
        let area_sets = std::mem::take(&mut sets.by_type);
        sets.by_type
            .insert(*b"clod", area_sets.into_values().next().unwrap());
        let ev01 = ffxi_dat::mzb::area_resource_id_from_dir_name(b"ev01");
        let weather = ZoneWeather {
            sets,
            selected: Some((*b"fine", false)),
            ..Default::default()
        };
        let sample = |area| weather.sample_for_area(area, 0).unwrap();
        assert!(sample(ZONE_WIDE_AREA).overhead_light);
        assert!(!sample(ev01).overhead_light);
        assert_eq!(sample(ev01).fog_landscape[0], 0.1);
        assert_eq!(weather.shipped_set(*b"fine"), None);
        assert_eq!(weather.shipped_set(*b"clod"), Some(*b"clod"));
        assert!(weather.ambient_cues(false).is_empty());
    }

    #[test]
    fn only_the_zone_lit_area_mixes_in_the_zone_record() {
        let ev01 = ffxi_dat::mzb::area_resource_id_from_dir_name(b"ev01");
        let mut sets = zone_and_area_sets();
        let mut own = sets.by_area[&ev01].clone();
        for set in sets.by_type.values_mut().chain(own.values_mut()) {
            for record in &mut set.outdoor {
                record.indoors = true;
            }
        }
        sets.by_area.insert(ev01, own.clone());
        sets.by_area.insert(ZONE_LIT_AREA, own);
        let weather = ZoneWeather {
            sets,
            selected: Some((*b"suny", false)),
            ..Default::default()
        };
        let sample = |area| weather.sample_for_area(area, 0).unwrap();
        assert_eq!(sample(ZONE_LIT_AREA).fog_landscape[0], 0.5);
        assert!(sample(ZONE_LIT_AREA).zone_light_dir_landscape.is_some());
        assert_eq!(sample(ev01).fog_landscape[0], 0.1);
        assert_eq!(sample(ev01).zone_light_dir_landscape, None);
        assert_eq!(sample(ZONE_WIDE_AREA).zone_light_dir_landscape, None);
    }

    /// Pso'Xja ships neither `fine` nor `suny`; Tavnazian Safehold ships `suny`.
    #[test]
    fn real_dat_fine_weather_lights_psoxja_without_a_record_of_its_own() {
        const PSOXJA: u32 = 109;
        const TAVNAZIAN_SAFEHOLD: u32 = 126;
        let zone = |file_id: u32| {
            let bytes = kuluu_render_core::test_support::zone_dat(file_id)?;
            Some(collect_zone_weather_sets(&bytes))
        };
        let (Some(psoxja), Some(safehold)) = (zone(PSOXJA), zone(TAVNAZIAN_SAFEHOLD)) else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let fine = |sets: &ZoneWeatherSets| select_records(sets, *b"fine", false, ZONE_WIDE_AREA);
        assert_eq!(fine(&psoxja), [WeatherRecord::without_weather()]);
        assert_eq!(fine(&safehold), safehold.by_type[b"suny"].outdoor);
        let clouds = select_records(&psoxja, *b"clod", false, ZONE_WIDE_AREA);
        assert_eq!(clouds, psoxja.by_type[b"clod"].outdoor);
    }

    // WeatherTransition.cpp WeatherTransition::FindPrevSound reads the beds off the zone's own `weat` resource, and
    // ffxi_dat harvests them from nowhere else, so walking into a modelled sub-area must not
    // take the bed away with the fog.
    #[test]
    fn the_ambient_bed_survives_walking_into_an_area_container() {
        const BED_SE: u32 = 1005;
        let mut zone_weather = ZoneWeather {
            sets: zone_and_area_sets(),
            ..Default::default()
        };
        zone_weather
            .sets
            .by_type
            .get_mut(b"suny")
            .unwrap()
            .outdoor_ambient
            .push(ffxi_dat::weather::AmbientCue {
                time_minutes: 0,
                se_id: BED_SE,
                loops: true,
            });
        zone_weather.selected = Some((*b"suny", false));

        assert_eq!(zone_weather.ambient_cues(false)[0].se_id, BED_SE);
        zone_weather.area = ffxi_dat::mzb::area_resource_id_from_dir_name(b"ev01");
        assert_eq!(
            zone_weather.ambient_cues(false)[0].se_id,
            BED_SE,
            "the area container ships no beds; falling through to it silences the zone"
        );
    }

    // ZoneRenderer.cpp ZoneRenderer::RenderChunk2 — the ambient a block is drawn with is
    // `positionedBlock->Area->GetAmbient(_, 0)` (XiArea.cpp XiArea::GetAmbient, env2
    // ColorPalette[2]), and the diffuse scale it is lit against is that area's
    // env2.field_18 (XiArea.cpp XiArea::GetWeatherDiffuseLightScale). Walking into an area must therefore move
    // the ambient off the zone's values, not just the fog.
    #[test]
    fn ambient_follows_the_area_the_player_stands_in() {
        const ZONE_AMBIENT: [f32; 4] = [0.80, 0.78, 0.72, 1.0];
        const AREA_AMBIENT: [f32; 4] = [0.14, 0.11, 0.19, 1.0];
        const ZONE_DIFFUSE_MUL: f32 = 1.5;
        const AREA_DIFFUSE_MUL: f32 = 0.4;
        /// Pinned so the daylight-driven fog terms do not make the run
        /// wall-clock dependent.
        const NOON_VANA_HOUR: f32 = 12.0;

        let mut app = App::new();
        app.init_resource::<ZoneWeather>()
            .init_resource::<crate::weather_fx::ActiveWeatherModifier>()
            .init_resource::<GlobalAmbientLight>()
            .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
                NOON_VANA_HOUR,
            ))
            .init_resource::<GraphicsSettings>()
            .init_resource::<kuluu_render_core::debug_panels::HudPanels>()
            .init_resource::<ClearColor>()
            .init_resource::<DefaultClearColor>()
            .add_systems(Update, apply_zone_weather);

        let zone_rec = WeatherRecord {
            ambient_landscape: ZONE_AMBIENT,
            diffuse_mul_landscape: ZONE_DIFFUSE_MUL,
            ..Default::default()
        };
        app.world_mut().resource_mut::<ZoneWeather>().current = Some(zone_rec);
        app.update();

        let zone_brightness = app.world().resource::<GlobalAmbientLight>().brightness;
        assert_color_close(
            app.world().resource::<GlobalAmbientLight>().color,
            Color::srgb(ZONE_AMBIENT[0], ZONE_AMBIENT[1], ZONE_AMBIENT[2]),
        );

        let area_rec = WeatherRecord {
            ambient_landscape: AREA_AMBIENT,
            diffuse_mul_landscape: AREA_DIFFUSE_MUL,
            ..zone_rec
        };
        app.world_mut().resource_mut::<ZoneWeather>().area_current = Some(area_rec);
        app.update();

        assert_color_close(
            app.world().resource::<GlobalAmbientLight>().color,
            Color::srgb(AREA_AMBIENT[0], AREA_AMBIENT[1], AREA_AMBIENT[2]),
        );
        let area_brightness = app.world().resource::<GlobalAmbientLight>().brightness;
        assert!(
            area_brightness < zone_brightness,
            "area diffuse multiplier {AREA_DIFFUSE_MUL} must dim the ambient below the \
             zone's {ZONE_DIFFUSE_MUL} (got {area_brightness} vs {zone_brightness})"
        );

        app.world_mut().resource_mut::<ZoneWeather>().area_current = None;
        app.update();
        assert_color_close(
            app.world().resource::<GlobalAmbientLight>().color,
            Color::srgb(ZONE_AMBIENT[0], ZONE_AMBIENT[1], ZONE_AMBIENT[2]),
        );
    }

    // The weather-type ladder stays inside the resolved area: one XiArea owns one
    // WeatherCondition, so a type the area does not author must not silently
    // reach back into the zone's set.
    #[test]
    fn weather_type_fallback_stays_within_the_resolved_area() {
        let mut sets = zone_and_area_sets();
        let ev02 = ffxi_dat::mzb::area_resource_id_from_dir_name(b"ev02");
        sets.by_area.insert(
            ev02,
            [(*b"dark", set_with_fog_r(0.9))].into_iter().collect(),
        );
        let got = select_records(&sets, *b"suny", false, ev02);
        assert_eq!(got, [WeatherRecord::without_weather()]);
    }

    // Dome and environment colours lerp from the outgoing weather's evaluated record to
    // the incoming one's by w.
    // A change to a weather the zone does not ship keeps the previous weather in the
    // transition (docs/weather-generator-transition-observations-20261129.json), so the
    // environment keeps its records too instead of falling back to some other set.
    #[test]
    fn records_follow_the_transition_target_not_an_unshipped_server_weather() {
        use crate::weather_transition::WeatherTransition;
        let (snow, bliz) = (*b"snow", *b"bliz");
        let set = |colour: [f32; 4]| ffxi_dat::weather::WeatherSet {
            outdoor: vec![WeatherRecord {
                skybox_colors: [colour; 8],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut sets = ZoneWeatherSets::default();
        sets.by_type.insert(snow, set([0.9, 0.9, 0.9, 1.0]));
        sets.by_type.insert(bliz, set([0.3, 0.3, 0.4, 1.0]));
        let mut transition = WeatherTransition::default();
        transition.snap(bliz);

        let mut app = App::new();
        app.insert_resource(ZoneWeather {
            sets,
            ..Default::default()
        })
        .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
            12.0,
        ))
        .insert_resource(transition)
        .insert_resource(crate::weather_fx::CurrentWeather(None))
        .add_systems(Update, sample_zone_weather);
        app.update();
        let zone_weather = app.world().resource::<ZoneWeather>();
        assert_eq!(
            zone_weather.current.unwrap().skybox_colors[0],
            [0.3, 0.3, 0.4, 1.0]
        );
    }

    #[test]
    fn dome_colours_lerp_between_the_weathers_by_the_transition_weight() {
        use crate::weather_transition::WeatherTransition;
        const FADE_SECS: f32 = 60.0;
        use kuluu_snapshot::Weather;
        const NOON_VANA_HOUR: f32 = 12.0;
        let from = weather_type_fourcc(Some(Weather::Sunshine));
        let to = weather_type_fourcc(Some(Weather::Clouds));
        let set = |colour: [f32; 4]| ffxi_dat::weather::WeatherSet {
            outdoor: vec![WeatherRecord {
                skybox_colors: [colour; 8],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut sets = ZoneWeatherSets::default();
        sets.by_type.insert(from, set([0.2, 0.4, 0.6, 1.0]));
        sets.by_type.insert(to, set([0.6, 0.2, 0.2, 1.0]));

        let mut app = App::new();
        app.insert_resource(ZoneWeather {
            sets,
            ..Default::default()
        })
        .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
            NOON_VANA_HOUR,
        ))
        .init_resource::<WeatherTransition>()
        .add_systems(Update, sample_zone_weather);
        let mut dome_colour = |weather: Weather, transition: WeatherTransition| {
            app.insert_resource(crate::weather_fx::CurrentWeather(Some(weather)))
                .insert_resource(transition);
            app.update();
            let zone_weather = app.world().resource::<ZoneWeather>();
            Vec4::from_array(zone_weather.current.unwrap().skybox_colors[0])
        };

        let mut settled = WeatherTransition::default();
        settled.snap(from);
        let outgoing = dome_colour(Weather::Sunshine, settled.clone());
        settled.snap(to);
        let incoming = dome_colour(Weather::Clouds, settled);
        assert!(outgoing.distance(incoming) > 0.1);

        let mut midway = WeatherTransition::default();
        midway.snap(from);
        midway.begin(to, 0.0, FADE_SECS);
        midway.advance(FADE_SECS / 2.0);
        let blended = dome_colour(Weather::Clouds, midway);
        assert!(
            blended.distance(outgoing.lerp(incoming, 0.5)) < 1e-4,
            "{blended} is not midway between {outgoing} and {incoming}"
        );
    }

    /// Scheduler stage 0xAE: the sample comes from `weat/sun1` while the suffixed table is
    /// selected.
    #[test]
    fn the_sample_reads_the_set_of_the_selected_weather_table() {
        use crate::weather_transition::{WeatherTableSelection, WeatherTransition};
        use kuluu_snapshot::Weather;
        const PLAIN_R: f32 = 0.5;
        const SUFFIXED_R: f32 = 0.1;
        let mut sets = ZoneWeatherSets::default();
        sets.by_type.insert(*b"suny", set_with_fog_r(PLAIN_R));
        sets.by_type.insert(*b"sun1", set_with_fog_r(SUFFIXED_R));
        let mut app = App::new();
        app.insert_resource(ZoneWeather {
            sets,
            ..Default::default()
        })
        .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
            12.0,
        ))
        .insert_resource(crate::weather_fx::CurrentWeather(Some(Weather::Sunshine)))
        .init_resource::<WeatherTransition>()
        .add_systems(Update, sample_zone_weather);
        app.world_mut()
            .resource_mut::<WeatherTransition>()
            .snap(*b"suny");

        for (suffixed, fog_r) in [(true, SUFFIXED_R), (false, PLAIN_R)] {
            app.world_mut()
                .resource_mut::<WeatherTransition>()
                .select_table(
                    WeatherTableSelection {
                        suffixed,
                        blend_secs: 0.0,
                    },
                    0.0,
                    Some,
                );
            app.update();
            let current = app.world().resource::<ZoneWeather>().current.unwrap();
            assert_eq!(current.fog_landscape[0], fog_r);
        }
    }

    #[test]
    fn an_interior_adds_its_areas_until_it_is_swapped_out() {
        let area: AreaResourceId = 7;
        let shipped_by_zone: AreaResourceId = 8;
        let mut zone_weather = ZoneWeather::default();
        zone_weather
            .sets
            .by_area
            .insert(shipped_by_zone, Default::default());
        let interior = [
            (area, Default::default()),
            (shipped_by_zone, Default::default()),
        ];
        zone_weather.set_interior_areas(Some(428), interior.into_iter().collect());
        assert!(zone_weather.sets.by_area.contains_key(&area));
        zone_weather.set_interior_areas(None, Default::default());
        assert!(!zone_weather.sets.by_area.contains_key(&area));
        assert!(zone_weather.sets.by_area.contains_key(&shipped_by_zone));
    }
}
